This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Create features

The Create group of the Solid tab makes features from sketches and from
other geometry. The sections that follow give the options of these
features.

**Arrows and rings in the 3D View.** Many commands show an arrow for a
length and a ring for an angle on their preview (Extrude's Distance,
Revolve's Angle, a fillet's Radius, Move/Copy's axes). Drag one to change
its value. While you drag, a box next to the arrow or ring shows the
value as it changes, so you need not look at the panel. When you release
it, the matching field of the command panel
has the keyboard with its whole value selected: type a new value at once
to replace what you dragged to. What you type appears in a box beside
the arrow or ring (see below).
Each arrow gives its own field the keyboard, so Extrude's start offset
arrow goes to **Offset** and the second arrow of Two Sides goes to
**Distance 2**. If you click another field or a dialog opens before the
value arrives, the keyboard stays there.

Click an arrow or a ring without dragging it to edit its value in a box
next to it in the 3D View. The box shows the field's text, an expression
or a parameter too, and the panel's label of that value (for example
**Distance (d4)**) is highlighted while the box is open. Type a value
with or without its unit, an expression, or a parameter's name (the
parameters are listed as you type; **fx** lists them all and **Add User
Parameter…** makes a new one). Enter keeps the value, and so does a click
in the 3D View outside the box. That click does nothing else, not even
select anything. Esc puts the old value back. In both cases the panel's
field takes the keyboard. A text that is not a value stays in the box,
marked as an error, until you correct it or press Esc. You can still drag
the arrow or the ring while the box is open: the box stays open and shows
the value as you drag. When you release, the box still has the keyboard
with the dragged value selected, so you can type over it: for example,
click a fillet's Radius arrow, type 5, drag the arrow to about the size
you want, then type 6 and press Enter to set 6 mm. Esc then puts back the
value from before you opened the box. Dragging another arrow or ring
closes the box and keeps what you typed.

You do not have to click the arrow to open that box. When a field gets
the keyboard by itself (as the panel opens, once the command has its
picks, or after you release a drag) and its value has an arrow or a ring
in the 3D View, just start typing: the first digit, sign, decimal
separator or letter opens the box at the arrow or ring with what you
typed, so your eyes stay on the model. For example, start Extrude, pick a
profile and type `25`: the box beside the Distance arrow shows 25, and
Enter sets Distance to 25 mm. Press Enter again to finish the command.
Nothing opens before you type: your first click in the 3D View still
selects. If you click a field in the panel or reach it with Tab from
another field of the panel, what you type stays in the panel's field. A value without an arrow or a ring is
typed in its field as before.

Tab and Shift+Tab in that box work as in the panel: the box keeps what
you typed, as Enter does, and the next field in the panel's order (the
previous one with Shift+Tab) gets the keyboard. When that field's value
has a box in the view, its box opens there; otherwise the field in the
panel gets the keyboard with its text selected, and you can type its
value right away: when it has an arrow or a ring, the box opens there
with what you typed. For example, in **Points from Coordinates** type
`10`, press Tab, type `20`, press Tab, type `30` and press Enter: the
row's X, Y and Z are 10, 20 and 30 mm. Hidden and disabled fields are
skipped, and Tab never presses OK or Cancel.

### Extrude

**Extrude** (E) extrudes profiles. You can start it directly from sketch
mode. In the panel you set the profiles, the Operation, the start, the
direction, the extent, the taper and a thin wall. The thin wall is the
Thin Extrude type ([Thin Extrude](#thin-extrude)). The **Wrap Onto**
option of the Extrude panel wraps profiles onto a cylindrical or conical
face ([Emboss and Wrap Onto](#emboss-and-wrap-onto)). For an Extrude with
**Operation: Cut** in an assembly, refer to [Cutting across
components](modify-features.md#cutting-across-components).

**Operation right below Profiles.** The row **Operation** (New Body, New
Bodies, Join, Cut, Intersect, New Component, New Components) is right below
**Profiles**, so you
see it when the panel opens and can set Cut without scrolling. In a
design with sheet metal, **Sheet Walls** of a cut is right below it. The
lists **Local Bodies** and **Affected components** stay at the end of the
panel, below the extent. The **Revolve** panel has the same order:
Profiles, Operation, then Axis and the extent.

**A body or a component of each area.** Four of the operations make new
bodies:
- **New Body** joins areas that touch: they make one body.
- **New Bodies** makes a body of each area that you selected. Areas that
  touch stay apart, each with its own walls.
- **New Component** puts all the bodies into one new component.
- **New Components** makes a new component of each area, with its body in
  it.

For example, draw the parts of a box, its sides, bottom and lid, as
rectangles in one sketch. Start Extrude, click the sketch in the Browser,
type the thickness of the sheet and set Operation to **New Components**.
Click OK. Each part is now a component that you can name, move and join to
the others. All of them come from one Extrude: change its Distance, and all
the parts get the new thickness. One Undo removes all of them.

An area with holes is one area, and so is a sketch text: New Components
makes one component for the whole text. When you edit the Extrude and add an
area, it makes a new body or component. When you take an area out, its body
or component goes, and the others keep their names, materials and joints.
MitCad does not take out an area while its component has features of its
own: delete these first. You can also change the Operation later. The
features that work on the bodies then go with them.

**Revolve** has New Bodies and New Components too. It turns each area by
itself about the one axis. When the profile is a face of a body, the two
operations are not in the list, because a face is one area.

**Edges of a body as the profile.** Profiles also take edges of one body,
without a sketch: for example the top circle of a countersink. Edges that
close in one plane make a solid of the area they bound (a closed loop
inside another is a hole in it). Revolve takes such edges in the same
way. Edges that do not close, or that do not lie in one plane, make a
surface only: use **Surface Extrude** or **Surface Revolve**. For edges
that do not lie in one plane, pick in **Along** of Surface Extrude a
straight edge, an axis or a plane that sets the direction. The edges are
found again when the body changes.

**Cut a surface body.** Extrude with **Operation: Cut** also trims surface
bodies, without a separate body to trim with. Draw a closed profile, start
Extrude, set Operation to **Cut** and let the extrusion go through the
surface. The part of the surface inside the extruded solid goes, and
everything outside it stays a surface: the cut adds no walls and no
thickness, and its boundary edges can be picked like the others. For
example, a rectangle extruded across an open cylinder makes an opening in
each wall that it goes through. Change the distance so that the solid ends
inside the cylinder, and only the near wall is open.
- **Local Bodies** or **Affected components** sets which bodies are cut, as
  for solids. One Cut can go through solids and surface bodies together.
  Uncheck a body to leave it as it is.
- When the cut divides a surface body, every part outside the solid stays.
  The parts become bodies of their own.
- A solid that only touches the surface, or does not reach it, cuts
  nothing, and the panel says so. A surface that lies wholly inside the
  solid is taken away, like a solid body.
- To choose yourself which pieces stay, use **Trim**
  ([Surface modeling](more-features.md#surface-modeling)).

**Type, Extent, Direction and Start as icon buttons.** These rows of the
Extrude panel are rows of small icon buttons instead of drop-down lists.
The pressed button is the option that is used. Hold the pointer over a
button to see its option's name in the tooltip:
- **Type**: *Extrude* (a solid of the profiles) and *Thin Extrude* (walls
  along their curves, [Thin Extrude](#thin-extrude)).
- **Extent**: *Distance* (as long as you type), *To Object* (up to a
  face, plane or point that you pick), *All* (through all the bodies
  ahead) and *To Next* (up to the first face ahead, without a pick). With
  Direction *Two Sides*, **Extent 2** has the same buttons for the second
  side. With *All* on both sides, it does not matter when the bodies lie
  on one side only.
- **Direction**: *One Side*, *Two Sides* (each side its own length) and
  *Symmetric* (the same length on both sides).
- **Start**: *Profile Plane* (on the profile's plane), *Offset* (away
  from it by Offset) and *Object* (at a face, plane or point that you
  pick). When the profile is a face of a body or body edges, Start
  offers only Profile Plane and Offset, and the Object button is not
  shown. If Object was chosen, Start goes back to Profile Plane. For a
  sketch profile, all three buttons are shown again.

**Extrude to a face that you click.** To extrude a sketch profile up to a
face, click the profile, then click the face. While you point at a face,
its tooltip says **Extrude to this face**. The click sets **Extent** to
*To Object* with that face as **Object** and shows the preview. Click
another face to end there instead. A click on an area of the sketch still
adds it to Profiles or takes it out. The extrusion follows the face when
the body changes.
- To take the click back, press Ctrl+Z (Cmd+Z on macOS) while the panel is
  open: Extent is *Distance* again, with the distance from before, and
  Object is empty.
- If the extrusion cannot end at the face, the status bar says why and
  nothing changes. For example, it cannot end at a face that it runs along.
- This works in a new Extrude with Type *Extrude*, Direction *One Side* and
  Extent *Distance*, as long as the distance is 0. A distance that you
  typed or dragged, or that comes from **Default distance**, stays: set
  Extent to *To Object* yourself, then click the face. An Extrude that you
  edit also keeps its extent.
- When Profiles is empty, a click on a flat face selects the face as the
  profile.

In a narrow panel, the buttons go on in a second line under the first
one. To make the pressed option the default for new extrusions,
right-click the row and click **Make Default**.

**Type, Extent, Direction and Start as drop-down lists.** If you prefer to
read the options' names, select **Use drop-down lists for command
options** in Preferences › Design (MitCad › Settings… › Design on
macOS). It is off by default, and it applies to every command panel
whose options are buttons with pictures (see [Settings behind a
field](browser-timeline-and-parameters.md#settings-behind-a-field)).
When it is on, Extrude's Type, Start, Direction,
Extent and Extent 2 are drop-down lists that show the chosen option's name. They
have the same options as the buttons, and Start offers the same options
for a body face. Press Tab to go to a list, and use the Up and Down
arrow keys to choose an option, or Alt+Down to open the list. A panel
that is open when you change the setting follows at once and keeps its
values. The setting changes only how the options are shown: the
values that are saved and the extrusion are the same.

**The profiles it starts with.** When you start Extrude or Revolve with
no profile selected, the Profiles of the newest shown sketch that has
unused areas are already filled with its outline: the outer shapes less the
shapes inside them. A plate drawn with round holes extrudes as the plate
with the holes; a small square drawn inside a hole is added, as an
island; separate shapes are all taken; areas side by side, such as a
rectangle split by a line, are taken together, so the whole rectangle.
On a sketch on a face, the face's area around what you drew is not part
of it: a circle drawn inside the face starts as the circle alone, so Cut
through the body makes a hole and Intersect keeps the cylinder. A sketch
with only the face's outline, or with lines drawn across it, starts with
the face's areas. The letters of a text start as one profile that follows
the text (see *Sketch text from a parameter* in
[Parameters](browser-timeline-and-parameters.md#parameters-and-expressions)).
On a face of a sheet metal body, a **Cut** starts with the cutouts: when
you draw the material to keep, such as a rectangle, and the cutouts
inside it, Extrude with **Operation** Cut takes the cutouts, not the
material around them, which would leave each cutout as a loose piece.
Another **Operation** takes the outline again. Areas that you clicked
yourself stay as they are.
Click an area to take it out or add it, as usual. When the plate is
used already, the next Extrude starts with one hole's area, so that you
can extrude it on its own, for example as a boss. If closed curves of
the sketch cross each other (two overlapping circles), it is not clear
which areas you mean: Extrude starts with one area and the panel says
that the sketch's closed curves cross, so click the areas you want. To
take a whole sketch, click it in the Browser or in the timeline, before
you start Extrude or Revolve or while the panel is open: its outline
goes into Profiles, without the areas that you used already. A sketch
whose closed curves cross adds nothing, and the panel says why.
A sketch that you hid with its light bulb is passed over, also when it
is newer: Extrude starts with the newest sketch that the view shows. Only
when no shown sketch has unused areas does it start with a hidden one,
which it then shows, a little lighter, until you close the panel. This
matters when two sketches lie on top of each other, for example two
sketches made of the projections of a third one's curves: the one you
keep shown is the one Extrude takes. Revolve, Sweep and the other
commands that start with a profile choose the same way.

**Only sketches of the active component.** Extrude, Revolve and the
other commands that start with a profile take it only from a sketch of
the active component. A newer sketch in another component is passed
over. When the active component has no sketch with unused areas,
Profiles start empty, and you click the areas you want. An area of
another component that you click is still taken, and the feature uses
it where you clicked it.

**Sketch and Manual Profile Selection.** The first row of the Extrude
panel, **Sketch**, shows the sketch whose areas are in Profiles. It is
empty when Extrude started without one. To use another sketch, click
the Sketch row, then click the sketch in the view (one of its areas or
curves) or in the Browser. Profiles then take the new sketch's outline,
and the areas of the sketch before are taken out. The view follows the
Sketch: a hidden sketch that you choose shows, a little lighter, while
the panel is open, and a hidden sketch that was shown only for the panel
hides again when you choose another one, so you cannot click its areas
by mistake. Where the areas of two shown sketches lie on top of each
other, a click takes the area of the sketch in Sketch. If Profiles
still hold areas of two sketches, the panel names both sketches: take
out the areas of one of them. Below it,
**Manual Profile Selection** is off at first. Turn it on to leave the
sketch's areas unselected, and click only the areas you want. Off,
Profiles take the sketch's whole outline as described above. Extrude
keeps the setting for the next new extrusion when you click OK. An
Extrude that you edit keeps its own profiles.

**A profile drawn in several sketches.** When the curves that close a
shape are in different sketches on one plane, click the curves
themselves instead of an area. The first curve sets Type to Thin
Extrude, as for any open curve; a curve of another sketch sets it back
to Extrude, and the curves make one profile. MitCad joins them end to
end. Where a curve ends on another curve, the profile goes up to that
point, and the rest of the longer curve stays outside. The result is
the same as for the shape drawn in one sketch. If the curves do not
close, Extrude says so. While Profiles hold such curves, the distance
arrow stands in their middle, as for an area.

**Revolve, Sweep and Loft take such curves too.** In Revolve and Sweep,
click the curves in **Profiles** instead of an area. The curves can be
in one sketch or in several sketches on one plane. The first curve that
you click takes the area that the command chose by itself out of
Profiles; an area that you click later takes the curves out. Where a
curve runs across an area, such as a sweep's path through its profile, a
click there takes the area: click a curve where no area lies under it. Revolve
then turns, and Sweep sweeps, the shape that the curves close, as for
the same shape drawn in one sketch. Profile Offset does not apply to
curves, so Revolve hides it. Curves that you select before you start the
command go where they went before: a line becomes Revolve's Axis, and
curves become Sweep's Path. In Loft, curves that you click one after
another on one plane make one section. A curve on another plane starts
the next section, so pick the curves of each section together, in the
order of the sections. If the curves do not close, the command says so.

**It starts at zero.** A new Extrude starts with **Distance** 0, in the
design's units, so that no preview of a made-up size dwarfs a small part
or hides in a large one. The distance arrow is there at once: type a
distance, or drag the arrow up or down from the profile. Until then the
panel says "Type a distance or drag the arrow." and OK waits. The first
distance makes the preview, and the Operation is selected from where
that solid lies, as described below. With **Direction: Two Sides** both
distances start at 0, and either arrow can be dragged from there.
At zero an arrow is drawn a little beyond the profile, so that a click
on the profile still picks the profile; the arrow moves from where you
grab it, and comes back to its distance as you drag away. With **Start:
Offset** the start offset's arrow is drawn just off the profile and the
distance arrow beyond it, so that you can grab either one.
Editing an extrusion shows its saved distance, and Repeat starts with
the distance of the last OK.
When **Preferences › Design › Default distance** is set, a new Extrude
starts at that distance instead of 0, and the preview comes with the
first profile (see [Default distance](browser-timeline-and-parameters.md#default-distance)).

While you make a new extrusion, MitCad selects the Operation from where
the solid lies: Join where it touches a body, Cut where it goes into one,
New Body where it touches none, until you select one yourself. The solid
goes into a body when it starts inside it: a profile on a body's face
extruded into the body is a Cut, also when you drag the distance arrow
on through the body and out of its far side, and dragged back out of the
face it is a Join again. With Two Sides or Symmetric, Cut is selected
when either side starts inside a body. When you
edit an extrusion, its Operation stays as it was saved, also when Flip,
Start or a distance moves the solid into a body or out of it; select
another Operation yourself to change it.

**Hidden bodies stay out of a Join and an Intersect.** When you select
Join or Intersect and pick nothing under **Local Bodies**, the extrusion
works on the bodies that were shown when you opened the panel. It leaves out
a body whose light bulb is off, a body of a hidden component and a body that
Isolate leaves out. Local Bodies then says `All shown bodies`. For example,
hide a housing and add a side to its cover with Join: the housing stays a
body of its own. The feature keeps these bodies, so its result does not
change when you show or hide bodies later. To join a hidden body, pick it
under Local Bodies, for example in the Browser. If all bodies are hidden,
the panel asks you to show or pick one: click the light bulb of a body in the
Browser, and the panel goes on with it. The other commands with a Join or an
Intersect, such as Revolve, Sweep and the primitives, do the same with their
**Objects**. When a pick activates another component, for example the face
under a gear's **Place On**, the command works on the shown bodies of that
component. An extrusion that you edit keeps the bodies that it was saved
with.

If you want each new extrusion to start as a new body, set
**Preferences › Extrude › Extrude starts with** to **New Body**. A new
Extrude then always starts with New Body, also on a body's face, outward
and inward, and MitCad does not select another Operation for you. Select
another Operation yourself when you need one. The
default, **Operation from the bodies it touches**, selects the Operation
as described above. The setting applies from the next Extrude. When you
edit an extrusion it keeps its saved Operation, and Repeat keeps an
Operation that you selected yourself before the last OK. The settings
button in the Extrude card's title row, beside Help, opens this setting (see
[Settings behind a field](browser-timeline-and-parameters.md#settings-behind-a-field)).

**Flipping into a body or out of it.** While you make a new extrusion,
also after you selected the Operation yourself and with the New Body
setting, a flip of its direction can change the Operation. A flip is
Flip, or the direction arrow dragged through the start to a negative
distance. If the flipped extrusion fails with your Operation, MitCad
tries the other one: Cut when the solid now goes into a body (from Join
or New Body), Join when it now comes out of one (from Cut). If that
works, Operation and Objects in the panel change to it. If it fails too,
your Operation stays and the panel shows its failure. A flip whose
result works keeps your Operation, so New Body pointed into a body stays
New Body. When you edit an extrusion, a flip never changes its
Operation.

The other way round, choosing Cut or Join yourself can flip the
direction. With One Side, if the extrusion fails with the Operation you
chose and works in the other direction, MitCad checks (or unchecks) Flip
for you, once: a Cut drawn up out of a body's face then goes down into
the body, and a Join that reaches no body goes toward it. Uncheck Flip
again if you want your direction back. If the other direction fails too,
the direction stays as it was and the panel shows the failure; your
Operation never changes in this case. An extrusion that works is never
flipped, so a profile inside a body cuts the way you chose, and Symmetric,
Two Sides, Intersect and the operations that make new bodies are never
flipped. When
you edit an extrusion, choosing its Operation never flips it. If you
choose Cut or Join while the distance is still 0, the first distance you
give is your direction, and the same check happens then.

**Changing Extent after a negative distance.** With One Side, a negative
Distance (the arrow dragged through the start) points the extrusion the
other way. All and To Next have no distance, so when you change Extent
from such a distance to All or To Next, MitCad checks (or unchecks) Flip
and makes Distance positive: the extrusion keeps going the way it went,
and a Cut stays a Cut. A Distance linked to a parameter keeps its link,
with its sign reversed (`depth` becomes `-depth`). Going back to Distance
keeps the same side. To Object, Two Sides and Symmetric keep the
distance as it is.

**Join that makes a body of its own.** A part of the solid that touches
the bodies only along an edge or at a point (two cylinders side by
side, a block standing on an edge of another) cannot be one solid with
them, and a profile that lies away from the bodies has nothing to join.
Join still makes such a part, as a body of its own, and warns in the
panel and on the feature in the timeline: "a part of the joined shape
touches the bodies at most along an edge or at a point, so it became a
body of its own". The pointer over the warning shows where that part
lies. To make one body of it, move the part so that it overlaps the
body or meets it on a face. If the solid overlaps the body and
MitCad still cannot join the two, the feature fails and says so instead of
leaving a second body: move, turn or resize the solid a little and try
again. A solid that lies wholly inside the body, also right at its side,
goes into it and leaves the body as it is. The joins of other features (Revolve, Sweep, primitives, patterns)
warn in the same way.

**Two Sides and Start: Offset.** With **Direction: Two Sides**,
**Distance** goes along the sketch normal from the start and **Distance
2** the other way. A negative distance ends on the other side, so the
solid lies on one side of the sketch without touching it: **Distance**
50 mm and **Distance 2** −30 mm give a solid from 30 mm to 50 mm along
the sketch normal. You can also drag an arrow across the sketch plane to
get a negative distance. The two ends must not meet or cross: 50 mm and
−50 mm is refused. A taper still widens or narrows the solid as measured
from the sketch plane. Join, Cut and Intersect work with such a solid
too. **Start: Offset** is another way to get a solid that does not touch
the sketch. The extrusion then starts at that offset from the sketch
plane, and its distances are measured from there. Extrusions saved
before this change, and imported ones, keep their solids: a negative
distance there goes its own way by its size.

**Symmetric with a negative distance.** With **Direction: Symmetric** a
negative **Distance** gives the same solid as the positive one: the
extrusion goes both ways by the distance's size. A formula such as
`-CoverThickness / 2` in an imported design so builds as the design does.
Only zero is refused.

**Measurement is remembered.** With **Direction: Symmetric** and
**Extent: Distance**, **Measurement** says what the distance measures:
**Half Length** (the default) goes that far to each side, **Whole
Length** is the solid's length from end to end. MitCad remembers the
Measurement you chose when you click OK on a new symmetric extrusion, and
the next new Extrude starts with it. Editing an extrusion shows its own
Measurement; editing and Cancel do not change what is remembered.

**Flip Start Offset.** With **Start: Offset** or **Start: Object**, the
flip button beside **Offset** (*Flip Start Offset*) moves the start to
the other side of its start plane: it reverses the sign of Offset, so
−10 mm becomes 10 mm, and a second click gives −10 mm back. Only the
start moves; the **Flip** further down still turns the direction the
extrusion goes from there, for Extrude and Thin Extrude alike. A formula
keeps its parameters: `2 * depth` becomes `-(2 * depth)` and back, and
`depth` becomes `-depth`. An Offset of 0 has no other side and stays.
Typing a negative Offset or dragging the start offset's arrow across the
plane does the same as before.

**Which way Start: Object's Offset goes.** With **Start: Object**,
**Offset** moves the start face's plane along the sketch normal, the way
**Start: Offset** moves the profile, whichever way the extrusion then
runs (Flip, or **Extent: To Object** with its object behind the start).
A negative Offset moves it against the sketch normal. For example, with
a sketch whose normal points out of a flange's face, an Offset of −8 mm
starts the extrusion 8 mm inside the flange, and 8 mm starts it 8 mm in
front of the face; click *Flip Start Offset* to change between the two.

**Taper on curves.** A taper works on profiles of any curves: splines,
ellipses and offset curves as well as lines and arcs. The walls of such
a profile lean so that the far end is the profile offset by the
distance times the tangent of the angle, and each curve keeps one wall.
Holes in the profile lean the other way.

**Walls that meet.** A taper may lean walls of the profile into each
other partway. A widening taper fills a slot or a gap from the height
where its walls meet, closes a hole it shrinks, and joins separate
profiles that grow into each other. A narrowing taper ends a narrow part
where its walls meet, and the rest of the profile goes on to the end.
A short edge that the walls beside it squeeze out on the way up (an arc
between two circles that cut into the profile) ends where it vanishes,
and so does the material between a hole and the outline where their
walls meet (a ring's thin side ends there, and its thicker side goes
on); the preview of such a taper takes seconds. So does a neck between
two arcs that a narrowing taper closes, and a slot or a hole that a
widening taper closes. So do the sharp tips of notches: a notch's tip
moves into the material faster than its walls as a narrowing taper
leans them, and the profile parts in two where it reaches the tip of a
notch across from it or the wall it points at.
A circle, a convex polygon, or a profile of lines and arcs that bulges
outward everywhere and lies inside each of its arcs' whole circles (a
circle cut off by a line, a lens of two arcs) that a narrowing taper
closes before the end ends in a point or a ridge where it closes.
Only when a narrowing taper closes the whole of any other profile before
the end does the extrusion fail, with the message "The taper closes the whole profile
before the end of the extrusion; make the angle or the distance
smaller"; the profile is shown in the view while the pointer is over the
message. A widening taper never closes the profile, so it never gives
this message.
When the geometry kernel cannot build where the walls meet, the
extrusion fails with a message that says the taper failed and how far
from the sketch plane the profile changes its shape; it never keeps the
walls straight in place of the taper.

**Taper Edges.** Beside the Taper Angle, **Taper Edges** chooses which
walls lean. **All Edges** (the default) leans every wall, as above.
**Selected Edges** leans only the walls of the edges you pick under
**Tapered Edges**: curves of the profiles' sketch, or edges of the
extruded face when the profile is a body face. Each set leans its edges
by the Taper Angle while its **Angle** is empty; type an Angle in a set
to give its edges an angle of their own, with the same sign as the
Taper Angle (positive leans the wall away from the material). **Add
Set** adds another set, so one edge can lean outward and another inward.
Every edge you do not pick keeps a straight wall. With **Two Sides**
each side has its own Taper Edges; a **Symmetric** extrusion leans the
same edges by the same angles on both sides. Thin Extrude leans the
walls on both sides of a picked curve or edge, whether the walls go
around sketch profiles or a body face, or follow sketch curves or body
edges: pick the face's edges, or the curves or edges the walls follow.
With a **Profile Offset** the picks lean the walls of the offset
profile. A Cut takes the walls it leans the same way. You pick the
edges in the view: click a set's **Edges** field, then the edges. Selected Edges leans walls of lines, arcs and
circles; for an ellipse or a spline use All Edges. A picked edge that is
no longer part of the profile, or angles whose walls would cross the
straight walls beside them, fail the extrusion with a message; the picks
stay stored, so you can fix them in the panel.

**To Object goes toward the object.** A one-sided extrusion up to an
object goes the way the object lies, whichever way Flip points: a cut
sketched on the top face of a plate goes down to the plate's bottom face
although the sketch's normal points up, out of the plate. A positive
**Offset** always makes the extrusion longer, past the object, also when
it is longer than the way to the object. Flip matters only for an object
that lies on both sides of the profile. An object in the profile's own
plane is not reached either way, and the panel says so.

Before MitCad 0.97 an extrusion whose **Offset** was longer than the way
to the object could go away from the object instead. The extrusions of a
design saved then keep the direction they had, also after you edit them,
and Flip turns such an extrusion. A new extrusion goes toward the object.

**Symmetric up to an object.** With **Direction: Symmetric** and
**Extent: To Object** the extrusion goes up to the object and as far on
the other side of its start. You pick one object. It can lie on either
side of the start and can also belong to another component. For example,
a sketch 40 mm below a face of another component gives a solid that goes
40 mm up to that face and 40 mm down. If the object slants or is curved,
the other end is its mirror image. **Offset** counts on both sides: an
Offset of 5 mm ends the solid 5 mm past the object and makes the other
side 5 mm longer too, and a negative Offset makes both sides shorter.
When the object moves, both sides follow it. Such an extrusion cannot
start from a curved face, and the panel says so: with **Start: Object**,
pick a plane or a planar face as the start.

**To Object in another component.** The object of To Object or of
Start: Object can be a face or a body of another component, picked
where an occurrence shows it. The extrusion then follows that object
and both occurrences ([Components](components-and-assemblies.md#components)).

**Profiles of another component's sketch.** **Profiles** also takes the
closed regions of a sketch of another component, picked where an
occurrence shows them, or that whole sketch. The feature and the bodies
it makes stay in the active component, and the sketch stays where it
is. The feature uses the regions in the plane and at the place where
you picked them, and follows them when you edit the sketch or move
either occurrence. Editing the feature or opening the design again
keeps the occurrence you picked. If that occurrence is deleted, the
feature fails and says so; it does not take another occurrence of the
component instead. The design policy decides whether the active
component may use another component's geometry, as for the other
references. Revolve, Sweep, the sections of Loft, Patch, Emboss, Helix,
Cell Grid, Sheet Parts' **Face**, **Sheet Cut** and the outline of
**Perforate** take such regions too. A sketch on a curved face gives its
profiles to features of its own component only. A projection with
**Projection Link** in a sketch of the active component is still the
way to copy the profile into it ([Projections](sketches.md#projections)).

**To Object at a point.** The object of To Object, and of Start:
Object, can also be a point: a sketch point, a vertex of a body or a
construction point. The extrusion then ends (or starts) on the plane
through the point parallel to the sketch. A design laid out in two
sketches at right angles to each other is so extruded without a
construction plane: extrude a profile of one sketch up to a point of the
other. **Offset** moves that plane as it moves any other object. The
extrusion keeps the point by its name and follows it when the point
moves. A point that is gone fails the extrusion, as a plane that is gone
does. A straight line works too: a sketch line, a straight edge or an
axis that is parallel to the sketch plane (at right angles to the
extrusion). The extrusion ends (or starts) on the plane through the
line parallel to the sketch. A line that is not parallel to the sketch
plane is refused, and the panel says how many degrees off it is. Hole's
To Object takes a point or a line too: the hole ends on the plane
through it at right angles to the hole, and a line must lie in such a
plane. The point or line must be in the extrusion's own component.
Revolve's To Object takes neither a point nor a line.

**A Revolve profile that reaches past the axis.** A profile, or a face
of a body, may touch Revolve's axis. If it reaches past the axis, for
example a split face whose outline leans a little past the edge you
turn it about, Revolve parts it at the axis and turns each part on its
own side. This works for an angle of less than half a turn and for To
Object, where each part turns up to the object; a plane through the
axis is reached by both parts after the same angle. For half a turn or
more, a full turn, or an object that a part reaches only after half a
turn or more, the parts would overlap. The panel then says how far the
profile reaches past the axis, so that you can find a small overhang in
the sketch and correct it. An axis at right angles to the profile or to
the face is refused: the turn would stay flat and make no solid.

**To Next stops at the next face.** Set Extent (or Extent 2) to To Next
and the extrusion ends at the first face of the bodies it meets, without
picking that face. Each part of the profile stops at its own first face:
a rectangle over a low block and a higher plate beside it steps down onto
the block and stops on the plate. Only bodies ahead of the profile count,
in the direction Flip gives; the body the sketch lies on stays behind
when the extrusion goes out of it, and To Next never turns round as To
Object does. A Join or Cut ends at its Local Bodies when you choose them.
The faces are found again on every recompute, so when a body changes the
extrusion follows. If a part of the profile meets no face, the extrusion
fails with "To Next finds no face ahead of a part of the profile": flip
it, leave that part out of the profiles or choose another extent.
Symmetric and Start: Object do not take To Next; choose To Object
instead to stop at a face of your choice.

**A profile that reaches past the object.** With To Object and
a face, the extrusion stops only at that face (Extend: To Selected Face
continues its surface; To Adjacent Faces takes the face and the faces
next to it). A part of the profile that meets none of them fails the
extrusion, and the message says which kind of part it is: one that runs
into the body at other faces (for example a profile that reaches over a
wall onto the rim of a bowl, where the wall's other faces come first),
or one that passes beside the target. Point at the message and the start
of that part is shown in the view. Choose the body as the object to end
each part at the first face of the body it meets, or leave that part
out of the profile.

**Start: Object on a curved face.** Start: Object also takes a curved
face: the side of a cylinder or a cone, a sphere, a torus or any other
surface. The profiles are projected onto the face along the extrusion's
direction, and the extrusion runs from there by its distance. Every
point of the profiles goes the same distance, so the solid follows the
face's shape. This is how you engrave text into a round part: put the
text on a plane parallel to the part's axis, set Start to Object, click
the curved face, and cut 0.1 mm. The floor of every letter then lies
0.1 mm below the face. Raised text works the same way with Join and the
distance out of the part. **Offset** moves the face along the sketch
normal before the extrusion starts. Join, Cut, New Body and two sides
work as from a plane. A taper does not, and neither does Symmetric with
**Extent: To Object**. The face must lie under all of the profiles: if a
letter reaches past the face's edge, the extrusion fails and says so, and
the face is painted when you point at the message. Imported `.f3d`
designs that start an extrusion on a curved face now come in as an
editable extrusion.

**A planar face as the profile.** Extrude also takes a planar face of a
body as its profile, with no sketch. Select the face and press **E**.
Or right-click the face and select Solid › Extrude. Or select the face
in Profiles. The face's whole area goes along the face's own normal,
holes included. This also applies to a slanted face. A positive
distance goes out of the material, and MitCad selects Join for you. A
negative distance, or Flip, goes into the material (Cut). New Body is
also available. Two sides, symmetric distances, tapers and a start
offset from the face work as for profiles. To Object and All work too.
To Object ends the extrusion at a plane, a face, a body, a point or a
line, also of the same body. For example, to make a stepped block level,
select the lower step's top face, set Extent to To Object, click the
higher step's top face and keep Extend at To Selected Face. With Join,
the block becomes one level body. An Offset ends it beyond the object
(a negative one ends it before). An object behind the face turns the
extrusion round: it goes into the material up to the object, whichever
way Flip points, and MitCad selects Cut for you. In a design saved
before MitCad 0.97, an extrusion of a face that has an Offset keeps the
direction it had instead, and Flip turns it. All goes through all bodies, for
example to cut the face's shape through the whole part with Flip. The
Start offers Profile Plane and Offset only, because the extrusion of a
face starts at the face.

This works on any body, also on a body imported without its history.
The extrusion keeps its reference to the face. When an earlier feature
moves or resizes the face, the extrusion follows. If the face is gone,
the extrusion fails and says so. It does not take another profile. If
the selected face is not planar, or if it is a face of a mesh body, the
panel refuses it.

A face goes into Profiles alone. While Profiles holds sketch profiles, a
click on a face does not go in, and the status bar says what to do: to
start the extrusion at that face, click Start Object first, then the
face; to extrude the face itself, clear Profiles first.

**Extruding along another direction.** By default the profiles travel
along the sketch normal, square to the sketch. To make a slanted solid,
for example a round peg that leans, without tilting the sketch, click
**Along** (right above **Direction**) and pick a straight edge, an axis,
a sketch line (of a 2D or a 3D sketch) or a plane. A plane or planar
face gives its normal. While nothing is picked, Along says *Sketch
normal*. The profiles stay in their plane, so the caps are parallel to
the sketch and keep the profile's shape and size; the sides lean along
the direction. Distance is measured along the direction: a circle on XY
extruded 10 mm along a line that goes 3 up and 4 forward per 5 mm ends
6 mm forward and 8 mm up.
- The arrows, the preview and the result follow the direction. Flip and
  a negative distance turn it to the other side; *Two Sides* and
  *Symmetric* go both ways along it. **Start: Offset** still moves the
  start along the sketch normal.
- MitCad reads the direction when you pick it and saves it in the
  extrusion as a fixed direction. It does not follow the picked line
  when that line moves later. A line points the way of the sketch
  normal's side, whichever way it was drawn; use Flip for the other
  side.
- When you edit the extrusion, Along says *Saved direction*, and the
  arrow shows it. This is also shown for an imported extrusion that has a
  direction of its own. Other changes keep the direction. Pick another
  item to replace it, or click ✕ on the Along row to clear it: the
  extrusion goes along the sketch normal again.
- Along is offered for a solid extrusion of sketch profiles on a plane.
  It is not offered for Thin Extrude, a face or edges of a body,
  profiles of a sketch on a curved face, **Start: Object** or **Wrap
  Onto**. If Along holds a direction and you choose one of those, the
  panel says at Along what to change. A direction that lies in the
  sketch plane is refused, because the profiles would not leave the
  plane.

### Thin Extrude

**Thin Extrude** makes walls along the curves of the profiles. It also
takes sketch curves instead of profiles. Open chains and closed chains
are permitted. To choose it, click the **Thin Extrude** button, the
second of the two icon buttons in the **Type** row of the Extrude panel.
To use sketch curves, set the type to Thin Extrude and
select the curves in Profiles. An open curve (a line, an arc or a spline
that bounds no area, or a curve of an open chain) also starts a Thin
Extrude by itself while Profiles is empty: click it in Extrude while the
type is Extrude, and the type changes to Thin Extrude (its button is then
pressed) and Profiles takes the curve. The same happens when you select
open curves before you start Extrude; a profile or a face selected with
them is then left out, because the walls follow either curves or profiles.
When Profiles already holds areas or a face, a click on an open curve
changes nothing: a click beside an area does not lose your selection. A
note below Profiles says that the line does not close an area, and **Use
Thin Extrude** in the note changes the type and takes the line alone. When
the line has an open end, the note says so. To find the gap, edit the
sketch and select **Open Ends** in the Sketch Palette ([Sketch
mode](sketches.md#sketch-mode)). When you set the type back to Extrude,
the areas or the face that a curve left out come back to Profiles, and the
curve goes. A curve that bounds an area is not taken while
the type is Extrude: click inside the area for a solid, or set the type
to Thin Extrude first for walls along the curve. With the type set to
Thin Extrude first, the first curve that you click also leaves out the
profile that Extrude selected by itself. A profile that you click after
a curve stays.

Every kind of sketch curve takes a wall: lines, arcs, circles, splines
through points or by control points, ellipses and elliptical arcs,
conics, equation curves, offset curves, the sides of slots and polygons,
projected curves and construction curves (a construction curve gets a
wall when you select it, but chain selection does not add it). An open
curve or an open chain of curves gets a wall along it. At a sharp
corner of the chain, the wall has a sharp corner on the outside too:
lines run on until they meet, an arc follows its circle, and any other
curve, such as a spline or an ellipse, runs on straight along its
direction at the corner. On the inside, the wall ends where its two
sides cross. The wall is square at its ends. Side 1 is on the outside of the bend of
the chain, and Side 2 is on the inside. For a straight chain, Side 1 is
on the right of the first selected curve, in the direction in which you
drew the curve. Center puts half of the wall on each side. A closed
chain gets walls in the same way as the outline of a profile.

Thin Extrude also follows the geometry of a body directly, without a
sketch:

- **A planar face.** Select the face in **Profiles**. The walls go
  around the outline of the face and around each hole in it, in the same
  way as around a sketch profile: Side 1 is outside the face and inside
  the holes, Side 2 is on the face. The walls rise from the face along
  its outward direction; Flip or a negative Distance turns them into the
  body. A face that you selected with the type Extrude stays in Profiles
  when you change the type to Thin Extrude. For example, select the top
  face of a rounded oblong plate, set the type to Thin Extrude, Distance
  to 2 mm, Wall Location to Side 1, Wall Thickness to 1 mm and Operation
  to Join: a 1 mm rim 2 mm high goes around the top face.
- **Edges of one body.** With the type set to Thin Extrude, click edges
  of one body in **Profiles**. The edges must lie in one plane and are
  joined end to end: an open run gets a wall along it, and a closed run
  gets a continuous wall, as sketch curves do. When the edges lie on a
  planar face of the body, such as the edges around a top face, the walls
  rise from that face. Edges go alone in Profiles, without profiles,
  sketch curves or a face.

The face and the edges are followed when you change the body before the
extrusion, and they stay when you save and open the design again. When
the face or an edge is no longer there, the extrusion fails and says so;
it does not take other geometry instead. A face that is not planar, or
edges that do not lie in one plane, are refused with a message. These
walls start at the face or at the plane of the edges, or at an offset
from it, and cut only bodies of their own component. To follow other
curves of a body, you can also project them into a sketch
([Projections](sketches.md#projections)).

### Profile Offset

**Profile Offset** in the Extrude and Revolve panels makes the solid
from the selected profiles made larger or smaller in their sketch plane,
without changing the sketch. Type the distance, and select **Offset
Direction**: **Outward** makes the profiles larger and their holes
smaller, **Inward** makes the profiles smaller and their holes larger.
For example, a 60 × 40 mm plate with a 20 mm hole and a Profile Offset
of 2 mm Outward extrudes as a 64 × 44 mm plate with a 16 mm hole.
Corners stay sharp. A rounded corner smaller than the distance becomes a
sharp corner on the inside, and a hole that an outward offset closes is
filled. The preview shows the offset solid, and you can edit the offset
later in the feature, like its other values. Other features that use the
same sketch still use its profiles at their drawn size. At 0 mm, the
default, the feature uses the profiles as they are.

Profile Offset is for solids. In Extrude it also works when the profile
is a planar face of a body: the face is made larger or smaller in its
plane before it is extruded, and the body keeps its face. For example,
select the top of a block, enter a negative **Distance** so that Extrude
cuts into the block, and enter a Profile Offset **Inward**: the cut
leaves a rim as wide as the offset all around. On the round top of a
cylinder, a Profile Offset **Outward** with **Join** builds a wider shaft
on it, and **Inward** a narrower one. Holes in the face get smaller
Outward and larger Inward, as in a sketch profile. An extent that runs up
to a face, a body or **To Next** ends where the larger or smaller face
meets it. If you change the body later, the extrusion follows its face.
Thin Extrude, Wrap Onto, and Revolve of a face do not have Profile
Offset.

The panel tells you
when the offset cannot be made: an inward offset larger than the profile
allows, one that splits a profile into separate pieces, one that grows a
hole until it reaches the outline (with the size where that starts, when
it can be told), or, for Revolve,
an offset that moves a profile across the axis. A profile drawn up to
the axis can be offset inward, which leaves a hole along the axis.

### Emboss and Wrap Onto

**Emboss** raises sketch profiles from a face by a depth, or sinks them
into the face. The letters of a text are profiles too, and all of them
together are one profile that follows the text. On a planar face
the profiles go straight out of the material or into it. If you select
no face, they go straight out from the sketch plane or into it.
Emboss raises areas only. If you click an open curve, such as a spline,
the status bar says so. For a wall along a curve, use Thin Extrude or
Web.

On a cylindrical face, Emboss wraps the profiles round the cylinder. It
lays them out by their length along the cylinder, and does not project
them. Thus the letters keep their widths, and their walls stand square
to the face. A sketch on a plane parallel to the axis of the cylinder
wraps onto the side that faces the sketch. For a plane through the axis,
the profiles wrap onto the side to which the normal of the plane points.
The wall of a bore also takes profiles. Emboss then raises them into
the hole. The profiles must stay in one turn.

On a conical face (a cone or a countersink), Emboss lays the profiles
onto the development of the cone. Thus lengths, angles and areas on the
cone are those of the sketch. Emboss raises the profiles along the
normals of the cone. The sketch can lie on one of two kinds of plane:

- A plane parallel to the axis of the cone.
- A plane that touches the cone along a straight line, for example a
  construction plane of the type Tangent to the face. This is the
  natural plane for a text on a sloped face. Emboss rolls the cone onto
  the plane along that line. Lengths along the line and across it stay
  the same on the face.

A sketch on any other plane stops the feature, and the message says
which planes work.

When Emboss wraps the profiles, you can move them on the face without
moving the sketch. **Along Axis** moves them along the axis of the
face. A positive value moves them towards +Z, or towards +Y or +X when
the axis lies flat. **Around** turns them about the axis. **Rotation** turns them on
the face about their center. Each value is 0 at first, which keeps the
profiles where the sketch puts them. Each value takes a parameter or an
expression, as other values do. Each value also has a handle in the
view: an arrow along the axis, a ring about the axis, and a ring at the
profiles. Drag a handle to change its value. The preview follows.

On any other face (a sphere, a torus, a free-form face), Emboss projects
the profiles onto the face. It moves each point of a profile along the
normal of the sketch until it meets the face. Then it raises the
projected profile along the normals of the face, or sinks it into the
face, so that the top follows the curve of the face. Select a
**Direction** to project along it instead of along the normal of the
sketch: an axis, a straight edge or a sketch line, or a plane or a
planar face (its normal). If the line of projection meets the face
twice (as on a ball), Emboss uses the side that is nearest in front of
the sketch, else the nearest side behind it. Each profile must fall
fully on the picked faces. A profile that falls partly off the picked
faces, or past the rim that the direction sees, stops the feature, and
the message names that profile.

A curved surface is often made of several faces, for example a body
that you revolve from a spline of several pieces. To emboss across the
edges between such faces, select all of them in **Face**. The faces
must belong to one body. Emboss then projects the profiles onto the
faces together, so a profile can cross the edges between them. The top
follows the normals of each face, and the result is one solid. With
several faces, Emboss always projects: Wrap and the planar case take
one face only.

On a cylindrical or conical face, **Method** selects between the two.
Use **Wrap** when the letters must keep their widths round the face, as
for a label round a rod. Use **Projection** when the profiles must look
as they do in the sketch from the direction of the projection, as for a
logo seen from the front on a curved panel. On a planar face, select a
Direction to project the profiles along it. Without a Direction they go
straight out of the face.

**Taper Angle** tilts the walls of every emboss. At 0 the walls stand
along the normals of the face, so on a cylinder they spread out as the
emboss rises. A positive angle widens the profiles as they rise, as the
Taper Angle of Extrude does. A negative angle narrows them, so the top
is smaller than the foot. For Sink, a negative angle narrows the pocket
towards its floor. On a cylinder or a cone the top moves by the depth
times the tangent of the angle along the face. For a projection the
move is measured as the direction sees the profiles. On a cylinder, a
cone or a plane, walls that meet partway are joined as Extrude joins
them: a slot that a widening angle closes fills from where its walls
meet, and a narrow part that a narrowing angle eats away ends there. If
the walls cannot be joined, the feature stops and the message says so;
the profile is shown in the view while the pointer is over the message.
Drag the ring in the view to change the angle.

The angle never changes the height: the top always lies the **Depth**
above the face, as an extrusion's end lies its distance from the
sketch. A narrowing angle moves the walls in by the depth times the
tangent of the angle on each side, so it can close a small profile
before that height, the same way Extrude's taper closes it: the walls of
a triangle with 15 mm sides leaning in by 45 degrees meet about 4.3 mm
above a plane, and about 4.5 mm above a cylinder of 100 mm diameter,
whose top is wider around the axis. Then nothing of the profile is left
to reach the Depth, and the feature stops with a message that asks for a
smaller Depth or a Taper Angle closer to zero (-30 degrees lets the same
triangle rise about 8 mm on that cylinder).

**Raise or Sink** has four choices. **Raise** joins the raised profiles
to the body, and **Sink** cuts them from it. **New Body** raises the
profiles in the same way, but makes the raised shape a body of its own
on the faces. The body of the face does not change. **New Component**
does the same and puts the new body in a new component, for example a
label that you print or make separately. Objects is hidden for New
Body and New Component, because they join and cut nothing.

The **Wrap Onto** option of Extrude does the same from the Extrude
panel. Select a cylindrical or conical face. Extrude wraps the profiles
(a text, an inserted SVG logo) onto the face and grows them by the
distance out of the material. With Flip and Cut, Extrude engraves them
into the material. The text stays a sketch text. Thus you can still edit
its string. On a conical face, the sketch planes that Emboss takes work
here too.

### Helix

**Helix** turns sketch profiles about an axis while they rise along the
axis, as a screw moves. Examples are the profile of a thread and a
twisted ridge. Give one of these pairs of values:

- The revolutions and the pitch
- The revolutions and the height
- The height and the pitch

The helix is right-handed or left-handed. A Growth moves the profiles
out from the axis by that distance on each turn. A negative Growth
moves them in. Thus Growth widens the helix into a cone or a spiral.

A helix can have flat ends, as the ends of a ground spring have. The
panel has four angles for them, all 0 by default:

- **Flat Start**: how far the profiles turn without rising at the start.
- **Start Transition**: how far they turn after the flat start while the
  pitch grows from zero to the full pitch.
- **End Transition**: how far they turn at the end while the pitch falls
  from the full pitch to zero.
- **Flat End**: how far they turn without rising after that.

These turns come in addition to the Revolutions, which are the turns at
the full pitch. For example, 2 revolutions with a Flat Start of 180° and
a Start Transition of 90° turn the profiles two and three quarter turns
in all. When you edit a helix, its flat ends stay as they were unless
you change them.

**Surface Helix** (the Surface tab) moves sketch curves the same way
and makes surfaces. The curves can be open, for example a line, an arc
or a chain of curves. A line that starts at the axis makes a helicoid, a
helical surface such as the face of a screw conveyor. Select the curves
and the axis, then give the same pairs of values as for Helix: the
Revolutions and the Pitch, the Revolutions and the Height, or the Height
and the Pitch. A Growth moves the curves out from the axis on each turn,
as it does for Helix: a line then makes a conical helicoid. The result
is a new surface body.

A surface helix can also have flat ends, where the curves turn without
rising, so that a helicoid ends in a flat piece. Its panel has the same
Flat Start, Start Transition, End Transition and Flat End as Helix.

A **Coil** can have flat ends too, for a spring whose end turns lie
flat. Its panel has the same four angles, all 0 by default, for every
Type except Spiral (a spiral has no flat ends). A Flat Start turns the
section on the plane where the coil starts, without rising; a Flat End
turns it without rising at the top. Choose a start, an end or both; an
end you leave at 0 rises at the full pitch to its tip, as before. The
Revolutions, Height and Pitch are those of the turns at the full pitch:
the flat parts and the transitions add their turns to them. A flat part
adds no height, and each transition adds half the pitch for each turn it
takes. For example, 3 revolutions of pitch 10 mm with a Flat Start of
90° and a Start Transition of 90° turn three and a half times and rise
31.25 mm, not 30 mm, from the plane to the center of the top. A cone's
Angle widens the coil only as it rises, so its flat parts keep their
diameter. A flat part must be less than a full turn. When a flat turn
comes so close to the next turn that they touch, the two are joined into
one solid, as on a closed spring. A coil whose section would reach its
axis with the added rise is refused.

For a spring wound closed, make the *Section Size* of a circular section the
same as the pitch: the turns then touch. A larger size is refused, because the
turns would overlap, and so is the same size with a square or triangular
section or with flat ends.

**Start Setback** and **End Setback** leave out a part of the coil at its
start and at its end, for example to make room for the bend into a hook or a
loop. The turns between stay exactly where they are. Choose for each end how
to measure what is left out: by *Angle*, by *Arc Length* along the coil, by
*Ratio* (0.1 is a tenth of the whole length) or by *Axial Distance*. Both are 0
at first. A Spiral does not rise, so it takes no Axial Distance. **Helix Curve**
has the same two setbacks.

### Sweep

The profile of a **Sweep** can also be sketch curves that close a shape,
from one sketch or several sketches on one plane ([A profile drawn in
several sketches](#extrude)).

**Sweep** starts where the path meets the profile. *Distance 1* is
the part of the path beyond the profile that the sweep covers, from 0
to 1 (1 is all of it). If the profile lies inside the path, or at its
far end, the path also runs on before the profile. *Distance 2* then
shows: the part of the path before the profile, also from 0 to 1. Both
are 1 for a new sweep, so it covers the whole path both ways from the
profile. Set Distance 2 to 0 to sweep only forwards from the profile.
On a closed path the sweep goes once round; Distance 1 less than 1
covers that part of it. **Pipe** has Distance 1 only: its section is at
the start of the path.

A **Guide Rail** can end where the path ends, for example at the tip of a
wing. Draw the airfoil. Then draw a straight line from one end of the
airfoil to the tip, and a curve from the other end to the same tip. Select
the line as the *Path* and the curve as the *Guide Rail*. Turn off *Chain
Selection*, because the two curves meet. Keep *Rail Point* on Square to
Path and *Profile Scaling* on Scale. The airfoil then stays parallel to
itself and becomes smaller towards the tip, and its two ends follow the
line and the curve. With *Distance 1* at 1 the wing ends in a sharp tip.
With a smaller value it ends in a small flat face. The curve must not run
back on its way to the tip, and must not cross the line.

A point can be a profile too, to make the sweep end in a sharp tip. In
*Profiles*, select a profile (or curves that close) and then a point at
an end of the path: a sketch point, a vertex or a construction point. The
point must lie on the end of the path (within 0.01 mm). The sweep then
covers the whole path on that side and narrows evenly from the profile
to the point. A point at each end of the path makes a tip at both ends,
like a leaf or a spindle. The Distance of a side with a point is hidden,
since that side always runs to its point. The sweep keeps its
*Orientation* and *Twist Angle*. A point elsewhere on the path, a point
at the end where the profile lies, or points without a profile are
refused, and so are a taper, an end scale and guide rails or surfaces
with a point (the point sizes the profile). The profile must have no
holes. Where a sketch point lies over a profile in the view, such as a
circle's center or a point of the path drawn across a small profile, a
click there selects the profile, as a click in the middle of a circle
should; to select such a point, turn the view until it lies clear of the
profile. A point that lies clear of every profile, such as a tip at the
end of the path, is selected where you click it.

**Taper Angle** leans the sweep's walls as Extrude's taper leans an
extrusion's: the profile grows (a positive angle) or shrinks (a negative
one) by the angle's tangent for every millimeter along the path, away
from the profile both ways when it lies inside the path. It works along
any path with the Perpendicular orientation: one line, smooth runs of
lines and arcs, and lines meeting at corners, where the taper carries on
round the corner as the path's length does and the corner is mitered like
a sweep without a taper. A narrowing angle that closes the profile before
the end of the path is refused with how far along the path from the
profile it closes (a circle of radius 5 closes 57.15 mm along at -5
degrees): make the angle closer to zero, or the path shorter. The Taper
Angle is not taken with the Parallel orientation or round a whole closed
path.

**Twist Angle** turns the profile about the path as it is swept, by up to
1000 turns (360000 degrees) either way. Round a
whole closed path it works when it turns the profile onto itself, so that
the end of the sweep meets its start and makes a twisted ring. A
multiple of 360 degrees does that for any profile. A profile that looks the
same after a smaller turn about the path also closes at that angle, for
example 180 degrees for a rectangle with its center on the path. Another
angle is refused, and the message names the angles that close the ring. A
closed path that does not lie in one plane turns the profile a little by
itself; the message then names the nearest angle that makes up for that. The
path must run on smoothly at the profile, without a corner. *Taper Angle*,
*End Scale* and guide rails do not work round a whole closed path, because
the end of the sweep would not match its start. To use them, or any other
twist, make *Distance 1* less than 1. **Surface Sweep** follows the same rule.
Open curves, such as a line that makes a twisted strip, close at multiples of
360 degrees only.

The *Path* is curves of one sketch joined end to end, edges of one body,
or one curve feature. The *Path* of a **Sweep** also takes connected curves from
different sources directly: select the sketch curves, edges and curve features
one after the other, for example a sketch arc, a Blend Curve and a Helix Curve
for a spring. They are joined as [Composite Curve](#composite-curve) joins them,
and the first one you select sets the start. If they do not make one path, the
message says where they branch or where the gap is. The open edges of a surface body count as its edges:
**Pipe**'s *Path*, **Sweep**'s *Path*, *Guide Rail* and *Second Rail* and a
loft's *Centerline* take them. With **Chain Selection** on, a click on an
open edge takes the whole loop of open edges it belongs to; turn it off to
take that edge alone, also beside other edges of the body. Everywhere else,
curves from different sources are joined first with **[Composite
Curve](#composite-curve)** (the Solid tab's Create › Curves); then pick that one
curve. Picked together, they are refused whichever you click first: the panel
says to join them with Composite Curve and keeps them in the field, where a click
on one takes it out again. This holds for *Guide Rail* and *Second Rail*, **Pipe**, a loft's rails and center line, **Offset
Curve**, **Surface Sweep**, **Surface Loft**'s rails, **Pattern on Path**
and a plane or point along a path. Inputs that take only sketch curves
(**Intersection Curve**'s curves, a surface's profiles, **Router Edge**)
ask for curves of one sketch; Surface Extrude's and Surface Revolve's
*Profiles* take one curve feature instead (see
[Curve on Face](#curve-on-face)).

With **Chain Selection** on, the path of a **Sweep** also takes the curves
joined to the one you select. It leaves out a curve that only runs across
the profile, in the profile's plane, such as a projected line of the end
face that meets an arc at the rim: a profile cannot be swept along its own
plane. If a Sweep with *Operation* Join touches no body, the message says
why where MitCad can tell: the path ends in the profile's plane, or how far
away the nearest body is.

When the path of a **Pipe** has sharp corners, *Corners* shows. *Mitered*
(the default) runs the sides on until they meet in the corner. *Rounded*
turns the section about the corner, so the outside of the corner is
round. The choice holds for every corner. For a bend of a given radius,
or a bevel, or a different joint at one corner, use *Sketch Fillet* or
*Sketch Chamfer* on that corner of the path in its sketch.

A pipe folds through itself where its path bends more tightly than its
section reaches from the path: a fillet in the sketch whose radius is
less than half the pipe's size, for example. A short straight piece
between two mitered corners, such as a small chamfer, folds the same way
when the two miters overlap, and so does a short arc between two
mitered corners. MitCad builds such a pipe in pieces, cut where it
folds, and joins them into one solid, so that the material the pieces
share counts once, as in a tube bent that tightly; a path that crosses
itself or comes back close to itself is joined the same way. This works
along a path in one plane, along a path of lines and arcs in no plane,
and for a round pipe along any path; a round pipe along a tight bend of
an ellipse or a spline in one plane, or of a helix between straight
legs, is built from the tube its rim sweeps, up to where that tube meets
itself. The pipe's details then note the curve and the numbers. Where it
cannot do that (for example a tight bend of a curve that bends tightest
at more than one point), **Pipe** warns instead,
naming the curve of the path and the numbers: the radius it bends with
and the smallest that works, or the piece's length and the length its
miters need. Make the fillet larger or the pipe smaller, lengthen the
chamfer, or choose *Rounded* corners. Where the pipe cannot be built, and
for a round pipe along open edges of a surface body also where it would
pass through itself, the message says so and names the *Section Size* to
stay below. Only a pipe along its whole path
is checked. **Sweep** builds a profile that passes through itself in
pieces the same way.

The profile of a **Sweep**, or the section of a **Pipe**, may end exactly
at the center of an arc of the path, with a straight edge on the arc's
axis for example. The edge then stays where it is while the rest of the
profile turns about it, as in **Revolve**. If a Sweep or Pipe cannot be
built because its profile reaches the center of a bend, the message says
how far the profile reaches and the radius of the bend. Point at the
message to see the bend. Make the arc's radius larger or the profile
smaller on that side. With an *End Scale* above 1 the profile grows along
the path, so it can reach the center of a bend that it clears at the start.
A *Twist Angle* can turn a long side of it into the bend, and a *Taper Angle*
can widen it. Once the profile reaches past the center of a bend, a Sweep
with any of these passes through itself. If it still makes a sound solid, the
body stays and the Sweep warns, so that a saved design keeps its body;
otherwise it is not built, and the message says the same. Lower the value, or
make the arc's radius larger. The same goes for a sharp corner of the path
when the profile is too wide to turn there; round the corner with *Sketch
Fillet*.
Where the path crosses itself, the parts are joined into one solid.
The same warning or message comes for a Sweep that cannot be built in pieces:

- along *guide surfaces* or with a frame of its own that turns the profile out
  of the plane of the path, past the center of a bend;
- past the center of a tight bend of a spline or an ellipse, unless the profile
  is a circle about the path;
- along a helix, when the profile lies in a plane through the helix's axis and
  reaches past that axis;
- when the profile leans to the path instead of standing square to it. Such a
  profile folds sooner, before it reaches the center of the bend.

Make the profile smaller towards the bend's center. For a profile that leans,
you can also put its sketch on a plane square to the path.

A **Pipe** along a helix whose turns lie closer to each other than the
section is wide is refused at once: its turns would pass through each
other, and joined they would make a ribbed sleeve round the helix's axis
rather than a pipe along the helix. The message says how far apart the
turns lie and the largest section that fits between them; the pointer
over it shows where the turns come that close. Make the section smaller
or the helix's pitch larger. (**Coil** refuses the same.)

**Sweep** can obey a *Guide Rail* as well as the path. *Rail Point* says
where the rail meets the profile. This is on the plane square to the
path. Or it is at the same fraction of the length of the rail as of
the path. An optional *Second Rail* (sketch curves or edges)
turns and sizes the profile with the line between the two rails.

### Wing

**Wing** (Create, after Pipe) makes a solid wing, a fin, a rudder or a
strut: one straight panel with an airfoil at its root and one at its tip, or
[several panels](#several-sections), with a [wingtip](#wingtips) and with
[one half or both](#both-halves-and-separate-bodies). You need no sketch, no
plane and no loft for it. Every value is a parameter: you can name it, write
a formula in it and use it in other features. Ribs and spars for it come
from [Wing Structure](#wing-structure).

![A wing panel from the tip, from above and from the front, with its axes, sizes and angles](../images/wing/axes-and-signs.svg)

**Place it.** Select in **Place On** where the wing goes ([Placing a
feature](more-features.md#placing-a-feature)). The quarter chord of the
root, a quarter of the way from the leading edge, lies there. The chord
runs along the placement's x axis (on a face, Reference 1; on an origin
plane, the plane's own X axis), and the span runs along its normal.
**Angle**, **Align to** and **Flip** under **More** turn it. For a wing
that spans along Y with its upper surface up, select the origin plane XZ
and set **Flip**: the leading edge then faces −X, the wing spans towards
−Y, and with a negative Span towards +Y.

**Size**

- **Span** goes from the root to the tip square to the root. It is the
  projected span: Sweep Angle and Dihedral Angle do not change it. A
  negative Span goes the other way and makes the same panel for the other
  hand.
- **Root Chord** and **Tip Chord** are the lengths from the leading to the
  trailing edge. A formula such as `RootChord * 0.6` in Tip Chord keeps the
  taper when the root changes.
- **Trailing Edge** is **Standard** (as the airfoil's definition gives it),
  **Sharp**, or **Custom Thickness** with an **Edge Thickness** that is the
  same along the whole span.

**Angles**

- **Sweep Angle** is the angle of the line through the quarter chords, not
  of the leading edge. Positive moves the tip towards the trailing edge.
- **Dihedral Angle** raises the tip when it is positive.
- **Incidence Angle** raises the leading edge of the root when it is
  positive.
- **Twist Angle** is how much more incidence the tip has than the root. It
  grows evenly along the span. A negative twist (washout) lowers the tip's
  leading edge.
- **Twist Axis** is the point of each chord that the incidence and the
  twist turn it about: 0 % is the leading edge, 25 % the quarter chord, 100 %
  the trailing edge.

**Root profile and Tip profile**

Type a **Designation**, for example *NACA 2412*, or the values themselves:
**Camber**, **Camber Position** and **Thickness**, in percent of the chord.
**Profile Type** has [the other NACA
families](sketches.md#naca-airfoil-families), each with its own values, and a
code of one of them, such as *23012* or *63A210*, chooses it.
A designation sets the values and leaves your formulas as they are. With
**Shape** under Tip profile set to **Same as Root**, the tip follows every change of the
root's profile. **Own Profile** gives the tip values of its own; the
surfaces blend evenly from one to the other.

The root and the tip can be of different families. To let the tip follow the
root all the same, type formulas: with *Lift = 0.3* and *Thick = 12 %* at the
root, `Lift - 0.1` and `Thick * 0.8` at the tip. When you change the family of an
end, the values that both families have keep their formulas, and the panel names
the formulas that it leaves out.

The families end differently in the **Standard** trailing edge. A NACA 6-series
profile ends in a point, so with another family at the other end choose
**Sharp** or **Custom Thickness**. A 6A-series profile has a very thin edge,
0.42 % of its thickness. On ordinary wings that is enough: a tip chord of 80 mm
with a 6 % profile has an edge of 0.02 mm, and a wing with a span of 3 m needs
0.006 mm. Only on a panel that is some hundred chords long, or with a profile of
1 to 2 %, MitCad can say that the trailing edge is too thin for the wing. Choose
**Custom Thickness** there, such as 0.5 mm, or **Sharp**.

With **Profile Type** set to **Airfoil File** the root or the tip takes the
section of a coordinate file ([An airfoil from a
file](sketches.md#an-airfoil-from-a-file)). A file at one end goes with a
standard profile, or with another file, at the other. Both ends need the
same kind of trailing edge. Where a file ends in a point and the other
profile has a thin blunt edge, MitCad says so: set **Trailing Edge** to
**Sharp** or to **Custom Thickness**, which then holds for both ends. The
same helps when the two ends of a file are almost, but not quite, one point
and the edge between them is too thin for the size of the wing.

**An example.** Add three user parameters in [**Edit
Parameters**](browser-timeline-and-parameters.md#parameters-and-expressions):
*Span* 800 mm, *RootChord* 300 mm and *Thick* 0.12 (no unit). Place a wing
on XZ with Flip, and type:

| Value | Type | Result |
| --- | --- | --- |
| **Span** | `Span` | 800 mm |
| **Root Chord** | `RootChord` | 300 mm |
| **Tip Chord** | `RootChord * 0.6` | 180 mm |
| **Sweep Angle** | `12 deg` | the tip's quarter chord 170.05 mm aft |
| **Dihedral Angle** | `5 deg` | and 69.99 mm up |
| **Incidence Angle** | `2 deg` | |
| **Twist Angle** | `-3 deg` | the tip at −1° |
| **Designation** (root) | `NACA 2412` | |
| **Thickness** (root) | `Thick` | 12 %: 36 mm at the root |

Now use the names in other features: `RootChord * Thick` is the thickness
of the root, 36 mm. Change *RootChord* to 400 mm, and the wing, its taper
and that dimension (48 mm) follow. For the other wing half, set **Halves** to
**Both Halves**.

#### Several sections

**Add Section** adds a panel outside the first one. The panel of the command
then has a **Sections** table, from the root outwards. A section is one panel
of the wing and the **station** at its outer end; the table names it by its
panel. The fields under the table are those of the selected section. Click a
line of the table to select one, or click its dot in the 3D View, before the
leading edge of its outer end, which shows the number under **Mark**.

![A wing of three panels from above and from the front: the stations with their chords and profiles, the spans, the angles and the wingtip](../images/wing/sections-and-measures.svg)

The buttons under the table change the list:

- **Add Section** adds one outside the last.
- **Add Section Before** adds a station in the middle of the selected
  section, and **Split** at **Split At** percent of its span. Both leave the wing's shape
  as it is, and a formula in **Span** stays a formula.
- **Duplicate Section** adds a copy outside the selected one, with values of
  its own.
- **Remove Section** takes the section out, and those outside it move in.
  They keep their own size and profile.
- **Move Section Towards the Root** and **Move Section Towards the Tip**
  change the order.

| Value | What it is, and along what it is measured |
| --- | --- |
| **Name**, **Station Name** | the panel's and its outer end's; left empty (*Automatic*), Panel 1 and Station 1 |
| **Span** | the section's length square to the root, not along the sweep or the dihedral. All spans have the same sign |
| **Outer Chord** | the outer station's, from the leading to the trailing edge. **Same Chord as Before** keeps the chord of the station before |
| **Chord Distribution** | how the chord goes from one end of the section to the other: **Linear**, evenly, or **Elliptical**, along an ellipse, as below |
| **To Next Section** | what is at the station between this section and the next: **Break**, an edge; **Tangent**, the next section starts in this one's direction; **Smooth**, both sections bend and there is no edge and no jump in the curvature. The last section has none |
| **Sweep Angle** | seen from above, from the line square to the root. **Sweep Of** says which line has the angle: **Quarter Chord**, **Leading Edge**, **Trailing Edge**, or with **Custom Share** the one at **Share of Chord** |
| **Dihedral Angle** | of this section, seen from the front, from the line square to the root, not from the section before |
| **Angle Driven By** | **Twist**: **Twist Angle** is the outer station's incidence less the inner one's. **Incidence**: **Station Incidence** is the outer station's own angle to the root's plane, whatever the stations before it have |
| **Twist Axis** | the point of the outer chord that the angle turns it about; left empty, the root's |
| **Own Trailing Edge** | an edge for the outer station other than the wing's |
| **Selected profile** | the outer station's: **Same as Previous Station**, **Same as Root** or **Own Profile**. **Copy Profile From** takes another station's values once; later changes there do not follow |

With an **Elliptical** chord a section that narrows keeps nearly its whole
chord at first and narrows ever faster towards its outer end. Both end chords,
the span and the angles stay as they are typed, and so does the straight line
that **Sweep Of** names: the leading and the trailing edge bend round it. A
wing of one panel has the same choice under Tip Chord. An elliptical section
that you **Split** gives two that keep the shape together. Each then shows
**Arc at Inner End** and **Arc at Outer End**, the part of the ellipse that it
has: 0 % is where the ellipse is widest, 100 % where it is narrowest. Choose
**Linear** and then **Elliptical** to give a section an ellipse of its own
again. The last section's chord never goes down to zero: for a wing that ends
in a point, add an Elliptical wingtip.

**Tangent** and **Smooth** keep the stations where they are, with their chords
and profiles, and bend the surface between them. Sections beside such a
station need a **Linear** chord. To split a section that bends, set it to
**Break** first.

![A panel with an elliptical chord beside the same one with a linear chord, and an elliptical wingtip that ends on two lines of its panel](../images/wing/chord-and-alignment.svg)

The root has its own chord, incidence, twist axis and profile under **Root
profile**. Every station is parallel to the root, so two panels share one
section and meet without a gap at any dihedral.

#### Wingtips

**Shape** under **Wingtip** chooses how the wing ends outside its last
station: **Flat**, **Beveled**, **Rounded**, **Elliptical**, **Raked**,
**Pointed**, **Guided** or **Winglet**. A Rounded tip goes from the upper to the lower surface in a half
ellipse at every point of the chord, an Elliptical one shrinks to a point, and
a Raked one is a small swept panel to a smaller end.

**Extension** is how far the tip goes past the last station, square to the
root. **It is added to the span:** a half span of 1000 mm with an Extension of
20 mm is 1020 mm long. Every value of the tip that you leave empty shows in
gray what is used, and a Rounded tip without an Extension is a half circle
where the section is thickest. The panel shows the **Half span** (the
sections'), the **Half span with the tip** and the **Overall wingspan**.

**When a tip has too little room.** An Elliptical, Rounded or Beveled tip goes
on from the last section as steeply as the section narrows at its end. With an
**Elliptical** chord that can be so steep that the chord runs out before the
tip ends, and MitCad refuses the tip. An example is a section that narrows from
240 mm to 24 mm over 400 mm: its chord runs out 4 mm past the last station, and
an Elliptical tip is 6 mm long there when you leave **Extension** empty. Type a
shorter **Extension**, such as 3 mm, make the **Outer Chord** larger, or choose
a **Pointed** or **Raked** tip, which do not go on along the section.

**Tip Alignment** puts the end of an Elliptical, Raked or Pointed tip on a line
of the last section that goes on past it, seen from above: the **Leading
Edge**, the **Quarter Chord**, the **Mid Chord**, the **Trailing Edge**, or with
**Custom** the one at **Share of Chord**, which can be a formula. The view shows
the line and the tip's end. The tip follows when you change the section.
With **None** you place the end yourself, at **Tip Point** percent of the
chord. With an alignment that value is not needed, and **Aft Offset** and
**Height** move the end from the line. For a Raked tip the same share of its
end chord lies on the line, and **Tip Sweep** is measured from the line: left
empty it is 0° with an alignment, and 45° without.

#### Guided wingtips and winglets

**Guided** ends the wing between two curves that you draw. Pick the **Leading
Guide**, which starts at the leading edge of the last station, and the
**Trailing Guide**, which starts at its trailing edge, halfway up its
thickness. Lines, arcs and splines of a sketch, 3D sketch curves and edges all
do. The curves run outwards and never cross. Where they meet in a point, the
tip closes there. Otherwise they end equally far out, and **End Profile**
chooses the airfoil at the end.

**Winglet** bends the end of the wing up or down.

| Value | What it is | Left empty |
| --- | --- | --- |
| **Height** | the length along the winglet, its bend with it | the last chord |
| **Cant Angle** | 0° goes straight on, 90° up, a negative one down | 90° |
| **Winglet Sweep** | how far the winglet leans aft | 30° |
| **Toe Angle** | its incidence above the bend; positive turns the leading edge to the wing's upper side | 0° |
| **Winglet Tip Chord** | the length of its end | half the last chord |
| **Winglet Twist** | the end's incidence less the Toe Angle | 0° |
| **Junction Radius** | the smallest radius of the bend | 15 % of the last chord |

**End Profile** is **Same as Last Station**, **Same as Root**, **Own Profile**
or **Sketch Profile**, a closed airfoil in a sketch parallel to the root that
is scaled to fit.

The **Overall wingspan** is measured straight across. With a winglet the panel
also shows the **Wingspan along the wing** and the **Winglet's rise**. When
the bend does not fit, MitCad says so: use a smaller **Junction Radius** or a
greater **Height**.

A Wing Structure's ribs and spars end at the last station: they do not go into
a guided tip or a winglet.

#### Both halves and separate bodies

**Halves** under **Symmetry** is **Half Wing**, **Mirrored Half** (the same
half on the other side of the root's plane) or **Both Halves**. The spans are
always those of one half: with Both Halves the overall wingspan is twice the
half span with the tip.

**Bodies** makes **One Body**, a **Body per Half** or a **Body per Panel**,
which have flat ends that fit each other. They are named after the wing and
the section, such as *Wing1 Panel 2* and *Wing1 Panel 2 (mirrored)*, and are
in a folder with the wing's name in the Browser.
**Separate Body** under Wingtip does the same for the tip. Both need the
operation New Body or New Component.

#### Example: a wing of three panels

This is the wing in the picture above. Set the root to a **Root Chord** of
300 mm, an **Incidence Angle** of 2° and *NACA 2415*, and choose **Add
Section** twice. Then select each section and type its values, with **Angle
Driven By** at **Incidence** and **Shape** under Selected profile at **Own
Profile**:

| | Panel 1 | Panel 2 | Panel 3 |
| --- | --- | --- | --- |
| **Span** | 400 mm | 350 mm | 250 mm |
| **Outer Chord** | 260 mm | 200 mm | 150 mm |
| **Sweep Angle** | 0° | 10° | 25° |
| **Dihedral Angle** | 2° | 5° | 12° |
| **Station Incidence** | 2° | 0° | −2° |
| **Designation** | NACA 2412 | NACA 2410 | NACA 0010 |

Set **Halves** to **Both Halves**. The half span is 1000 mm and the overall
wingspan 2000 mm. The quarter chord at the end of Panel 3 is 178.3 mm aft of
the root's and 97.7 mm above it. Now choose a **Rounded** wingtip with an
**Extension** of 20 mm: the overall wingspan is 2040 mm, and the sections stay
as they were.

#### Faces and accuracy

**What stands on a wing stays.** The upper and lower surface, the trailing
edge, the root and the tip keep their identity when you change a size, an
angle or a profile. A hole in the tip or a plane on the root follows. Only
the change between a sharp and another trailing edge adds or takes away the
trailing edge's face.

The surfaces are exact to 0.000 002 of the longer chord (0.0006 mm for
300 mm). MitCad refuses, and says why, a span of 0, a chord of 0 or less, an
angle of 90° or more, a twist too large for a very short span, and an **Edge
Thickness** too thin for the size of the wing (under about 0.002 mm on a wing
of 1 m). The model's definition is in
[reference/solid-features.md](../../core/model-api/src/reference/solid-features.md#wing-a-solid-panel-from-two-airfoils).

### Wing Structure

**Wing Structure** (Create, after Wing) makes the ribs and spars inside a
[Wing](#wing), with the openings for the spars in the ribs. It follows the
wing: change a chord, a profile or a span, and every rib and spar changes with
it.

![A half wing from above with eleven ribs and two spars, and its fourth rib with the holes for both spars](../images/wing/ribs-and-spars.svg)

Pick the wing in **Source Wing**: its body, a face of it or its item in the
timeline. The only wing of a design is taken by itself. **Panels** chooses
the sections of the wing that get a structure, and **Sides** the half, when
the wing has both. The panel starts with one group of ribs. The **View** under
**Preview** chooses what you see while the panel is open, such as **Structure
Only**, **Selected Rib** or **Interference**. It changes nothing that OK makes.

**Show Wing** says whether the wing's own body stays shown after OK. It is off
for a new structure, so that the wing does not cover the ribs. When you edit a
structure, the box shows how the wing is now. The light bulb of the wing's body
in the Browser does the same at any time. Hiding the wing changes nothing in
the mass: that is what **Wing Is** decides, below.

**The checks are of fit, not of strength.** MitCad tells whether the ribs and
spars fit in the wing and in each other. It does not calculate whether the wing
carries its load.

#### Ribs

Ribs come in groups, listed in the **Rib Groups** table. **Add Rib Group**
adds one with a spacing, a thickness, a material and panels of its own. Click
a group in the table, or its mark (*R1*) in the 3D View, to select it.

| **Distribution** | Ribs in each panel |
| --- | --- |
| **Maximum Spacing** | even spaces, none wider than **Spacing** |
| **Exact Spacing** | at that distance from the inner end; the last space is what is left |
| **Number of Ribs** | that many, the ones at the panel's two ends among them |
| **Chosen Places** | only at the places in the list, measured along all the group's panels |

**Spacing**, the offsets and every place are measured along the span, square
to the root, like the wing's own spans. **Thickness** is square to the rib,
half of it on either side of the rib's place. The ribs at the root and at the
tip lie wholly inside the wing. With both halves there is one rib at the root,
in the middle of the wing, unless it is doubled.

- **Rib ends and boundaries** has **Rib at Root**, **Rib at Tip** and **Ribs
  Between Panels**. With the last one off, the ribs are divided over the
  panels together. **Start Offset** and **End Offset** move the first and the
  last rib in from the root and the tip.
- **Doubled ribs** puts two ribs side by side where the wing comes apart, with
  the **Gap in Pair** between them.
- **Rib shape** has the **Shape**. **Flat** is a plate of even thickness, to
  be cut from a sheet. On a tapered wing one edge of it stands a little out of
  the wing's inside, ready to be sanded. **Conforming** follows the wing across
  the rib's thickness, for printing or milling. **Orientation** turns the ribs:
  **Parallel to Root**, **Square to Span**, **Square to Spar** or **Own
  Angle**. **Chord Start** and **Chord End** make half ribs.
- **Extra ribs** adds a rib at a place of its own. **Left out ribs** leaves out
  one of the evenly placed ones.

#### Single ribs

**Add Single Rib** under **Single ribs** gives one rib values of its own: a
thickness, a material, a shape, or in **Own cutouts** another cutout for a
spar. What you leave empty is the group's.

The values stay with the place in the panel, not with the rib's number. The
rib in the middle of a panel with 6 spaces is its third. With 8 spaces it is
the fourth, and that one gets the values. With 7 spaces no rib is in the
middle. MitCad then gives the values to no other rib by itself: the feature
shows a warning in the timeline, and its panel tells which rib is gone, with a
warning sign in the table. Under **Check**, choose the rib that gets them in
**Values Go To**, or choose **Remove Values**. If you leave it, the values are used again when the rib comes back. The same happens
when you remove the panel, the group or the extra rib that the values belong
to, when you split the panel, and when you turn **Ribs Between Panels** on or
off: the rib's place is then in another part of the wing.

A rib in **Left out ribs** stays with its place in the same way. When no rib is
there any more, no other one is left out for it. The feature shows a warning,
and you choose again which ribs are left out.

#### Spars

**Add Spar** adds a spar from the root to the tip at 30 % of the chord.
**Section** is its shape: **Round Rod**, **Round Tube**, **Rectangular Bar**,
**Square Tube**, **Rectangular Tube**, **Upper Cap** or **Lower Cap** (a flat
strip against the inside of the skin) or **Web** (a plate between the
surfaces).

- **Start Panel** and **Start** say where along the span the spar starts, and
  **Start on Chord** where on the chord, from the leading edge. The end has the
  same values. Each is a share or a distance.
- **Path** is **Straight** (one line from the start to the end, which stays
  straight and can leave a swept wing), **One per Panel** (a straight piece in
  every panel, each its own body), **Follow the Wing** (one body, bent at the
  stations) or **Sketch or Edges** (curves of yours).
- **Height From** and **Height Offset** place it between the surfaces.
  **Middle** is halfway.

**Openings.** **Cutout** is what the spar cuts in the ribs: a **Hole**, a
**Slot from Above** or **Slot from Below**, an **Upper Recess** or **Lower
Recess**, or **None**. **Cutout Clearance** is the room on every side: a tube
of 12 mm with 0.15 mm gets a hole of 12.3 mm. The spar keeps its size. In a
flat rib the opening is large enough through the whole thickness, also when
the spar goes through at an angle.

#### Skin allowance

**Upper Skin** and **Lower Skin** leave room for a skin between the wing's
surface and the ribs. The wing stays the outer shape, and the ribs and spars
move in.

![The allowance square to a leaning surface, and the larger distance in the plane of a rib](../images/wing/skin-allowance.svg)

The allowance is the skin's thickness: a distance in space, square to the
wing's surface. An outline that is moved in by the same distance in the rib's
own plane is right only where the surface is square to the rib. With dihedral,
taper or a rib that stands at an angle the surface leans, and the skin
takes more of the rib's height: 2 mm of skin on a surface that leans 12°
takes 2.04 mm. MitCad works with the distance in space, so a skin of even
thickness lies on every rib. Do not add anything for the lean yourself, and do
not scale the ribs down.

A group or a single rib can have an **Upper Allowance** and a **Lower
Allowance** of its own. **Clearance** under Rib shape is more room all round,
on top of them.

#### The check

**Findings** after **Check** lists what does not fit, each line with its rib
and spars first (*Rib 4, S1*): a spar that leaves the
wing, a hole that breaks through a rib's edge, two openings or two spars that
run into each other, a rib cut in two, a rib past the wing's end, or less than
**Minimum Material** left beside an opening. For a spar with **One per Panel**
it also tells when the spar passes a panel that the structure leaves out, and
when the wing's twist turns its pieces against each other where two panels
meet. Point at a line to see its place
in the 3D View. These are warnings: OK makes the structure all the same, and
its item in the timeline shows the warning.

Values that make no rib or spar at all are errors, such as a tube's wall thicker than
its radius, or a skin that leaves nothing of a rib.

#### Bodies, components and the wing itself

**Make** under **Output** is **Bodies**, **Components** (one for each rib and
spar, which come and go with them) or **Joined** (what touches becomes one
body; a spar with clearance touches nothing). The ribs are named *Rib 1*,
*Rib 2* and so on from the root, and the spars by their name, with the
section's when there is one per panel. Rename a body, and it keeps your name.
In the browser they are in folders of their own, one for the ribs and one for
the spars.

**Wing Is** says what the source wing is from now on:

- **Reference**: only the shape that the structure is made to. The structure
  takes its place, so the wing's own solid is left out of the design's mass,
  of the Bill of Materials and of exports of all bodies, whether you show or
  hide it. Whenever MitCad writes a file without the wing, it says so. Name it
  to get it all the same: select the wing's body and export the selected
  bodies.
- **Physical Body**: a part like any other, for a solid foam wing with a spar
  in it, for example. Its volume is then counted beside the ribs in it.

#### Edge stock, skins, openings, joints and control surfaces

Below the spars the panel has five more lists. Each starts empty and folded.
Open one, choose its add button, such as **Add Skin**, and set the values of
the new entry under the table. **Duplicate** and **Remove** work on the
selected entry. A structure without them is as it was.

- **Edge stock** is the wood along the leading or the trailing edge.
  **Section** *Fitted to the Wing* makes the wing's own front or rear part.
  *Triangular* is for a trailing edge. *Rectangular*, *Round* and *Sketch
  Profile* set a bar into the ribs. The ribs get shorter or are notched for
  it. If a rib has a setback of its own, the larger of the two counts.
- **Skins** cover the ribs. *Sheeting* is a sheet on one or both surfaces.
  **Front Limit** and **Rear Limit** say where on the chord it starts and
  ends; with *At a Spar* it follows that spar, for a D-box, for example.
  *Hollow Shell* is one closed body for printing. The ribs and spars move in
  by the skin's thickness, and the wing stays the outer shape.
- **Lightening openings** are holes in the ribs between the spars. **Edge
  Width** and **Web Width** are the least material that stays round them. An
  opening that would get smaller than **Minimum Size** is left out, and the
  check says so. Under **Single ribs** a rib can have values of its own in
  **Own openings**.
- **Joints** are where the wing comes apart: at the root or where two panels
  meet. A joiner goes into both sides, straight or *Angled* along the
  dihedral, with **Sleeves** and pins when you want them. The spars, the edge
  stock and the skins end at the joint, and there is a rib on each side of it.
- **Control surfaces** are ailerons and flaps cut from the wing. **Hinge
  Line** is where on the chord they turn, **Gap** the room in front of it.
  **Bevel Angle** gives the front the room to turn by **Travel Up** and
  **Travel Down**. In a panel with dihedral the surface moves a little to the
  side as it turns; **End Clearance** is the room for that. **Flat Hinges**
  adds hinges with their recesses.

The check tells what does not fit, such as a joiner that meets a spar or an
aileron that touches the wing on its way. It checks how the structure fits,
not how strong the wing is. The view **Without Skins** shows what is under a
skin while the panel is open.

#### Example: eleven ribs and two spars

This is the structure in the picture at the start.

1. Make a **Wing** with a **Root Chord** of 300 mm and *NACA 2412*, and two
   sections: Panel 1 with a **Span** of 600 mm and an **Outer Chord** of
   240 mm, Panel 2 with 400 mm, 150 mm and *NACA 0012*.
2. Choose **Wing Structure**. In the rib group set **Distribution** to
   **Maximum Spacing**, **Spacing** to 100 mm, **Thickness** to 2 mm and
   **Material** to Wood - Balsa. Panel 1 gets 6 spaces and Panel 2 gets 4:
   eleven ribs with those at the ends and between the panels.
3. Choose **Add Single Rib** with the rib at the root. Give it a **Thickness**
   of 3 mm and the material Plywood - birch.
4. Choose **Add Spar**. Name it *Main Spar*: a **Round Tube** with a
   **Diameter** of 12 mm and a **Wall** of 1 mm in Carbon Fiber, at 30 % on the
   chord at both ends, **Path** **One per Panel**, **Cutout Clearance**
   0.15 mm.
5. Add a second one, *Rear Spar*: a **Rectangular Bar** 3 mm wide and 6 mm high
   in Wood - Spruce, at 65 % at both ends, **One per Panel**, with a clearance
   of 0.1 mm.

**Check** says that everything fits, and OK makes 15 bodies: eleven ribs and
two pieces of each spar. *Rib 4* is 300 mm from the root. Its chord is
270 mm, and it has a hole of 12.3 mm for the tube and one of 3.2 × 6.2 mm
for the bar. Now edit the feature and set **Spacing** to 75 mm. Panel 1 has 8
spaces and Panel 2 has 6, fifteen ribs in all, and every opening is there.

#### Example: an outer wing that comes off, with an aileron

Edit the structure of the example above.

1. Under **Edge stock** choose **Add Edge Stock**. Leave **Edge** at **Leading
   Edge** and **Section** at *Fitted to the Wing*, with a **Width** of 10 mm
   and the material Wood - Balsa. The ribs now end behind it.
2. Under **Joints** choose **Add Joint**, with **Place** at *End of Panel 1*,
   where the two panels meet. Make the **Joiner** a round rod of 6 mm at 45 %
   on the chord, between the two spars, with an **Inner Depth** and an **Outer
   Depth** of 60 mm. Panel 1 and Panel 2 now have a rib each at the joint.
3. Under **Control surfaces** choose **Add Control Surface**. It is an aileron
   in the outer panel. Set **Hinge Line** to 75 %, behind the rear spar, and
   turn on **Flat Hinges**.
4. Look at **Findings**, and choose OK. The aileron is a body of its own, with
   its leaves and pins beside it.

#### Making the parts

**Wing Parts…** (Create, after Wing Structure) lists what the structure is cut
from: each part with its mark, material, stock, length, grain and mass, and
below them the sheets and bars to buy. A part without a material has no mass
in the list.

Choose a **Folder** and then **Export**. Flat parts are written as DXF, the
others as STEP, and the list as a CSV file. MitCad warns before it replaces
files, as Undo does not bring them back. Files of parts that the wing no longer has stay in the folder, and
MitCad names them.

**Nest…** lays the flat parts out on sheets of the size you give, a nest for
each material, thickness and grain. The sheets' grain runs along their width.
One **Undo** takes the nests back.

You can also make the parts one by one:

- **Laser or knife.** Select a flat side of a flat rib and choose **Export
  Face as DXF…** ([Laser cutting](make.md#laser-cutting)): the file has the
  rib's outline and its openings at 1:1. For many ribs on one sheet make a
  [cut sheet](outputs.md#cut-sheets), one for each material and thickness.
- **Router.** **Nest Parts…** on the CNC tab lays the ribs out on stock
  sheets ([Nesting parts on stock
  sheets](make.md#nesting-parts-on-stock-sheets)). One nest has parts of one
  thickness: in the example the ribs of 2 mm, then the root rib of 3 mm.
- **3D print.** Select the ribs and choose **Send to Slicer** with the format
  3MF ([Sending bodies to a slicer](outputs.md#sending-bodies-to-a-slicer)).
  Here **Conforming** ribs need no sanding.
- **STEP.** **File › Export** writes the ribs and spars as solids
  ([Export](import-and-export.md#export)). With **Make** at **Components** each
  part is a component of its own in the file.
- **Bill of Materials.** Every rib and spar has a row, as a body or as a
  component, and a **Material** column shows what it is made of. **Group
  identical parts** puts the two halves' equal ribs on one row ([Bill of
  Materials](build-tab.md#output)).

#### A wing's values in formulas

**Wing Parameter** (Inspect) keeps a value of a wing in a read-only parameter,
which the features after it use by name. Choose the Wing or the Wing
Structure, the **Value** and a **Name**.

| **Value** | What it counts |
| --- | --- |
| **Span** | from end to end with the wingtips; of a half wing, the half |
| **Planform area** | seen from above, without the wingtips; of a half wing, the half |
| **Aspect ratio** | of the whole wing, also when only one half is modeled |
| **Mean aerodynamic chord** | without the wingtips |
| **Number of ribs**, **Total spar length** | of the halves that have the structure |
| **Structure volume**, **Structure mass** | of the ribs, spars and other parts, each once; the mass in kilograms, as a plain number |
| **Center of gravity X**, **Y**, **Z** | of the same parts, in the component's coordinates |

The last three rows need a Wing Structure. The parameter follows the wing and
the parts' materials. The wing itself, and everything else before the
parameter in the timeline, cannot use it: MitCad says which feature it is.

The model's definition is in
[reference/solid-features.md](../../core/model-api/src/reference/solid-features.md#wing-structure-ribs-and-spars).

### Propeller

**Propeller** (Create, after Wing Structure) makes a hub and equal blades
from one definition. You give the blade's section at a few stations along the radius;
MitCad makes the surfaces between them, turns the blade by its pitch and
closes its tip. You need no sketch, no plane and no loft. Every value is a
parameter: you can name it, write a formula in it and use it in other
features.

![A propeller from behind and from the side, with its round root, broad middle and narrow tip, and its sections at their blade angles](../images/propeller/stations-and-rotation.svg)

**Place it.** Select in **Place On** where the propeller goes ([Placing a
feature](more-features.md#placing-a-feature)). The middle of the hub lies
there, and the propeller pulls along the placement's normal. **Flip** under
**More** turns it round. The first blade runs along the placement's x axis;
**Angle**, **Align to** or **Start Angle** turn it.

**The preview shows the directions.** The arrow **Pulls** is the way the
propeller pulls, the arrow **Rotation** the way the first blade moves, and
**Leading edge** marks the edge ahead. The circle is the one the tips sweep,
the two smaller ones are the hub's ends, and the selected station is
highlighted.

**Type** chooses between a **Propeller** and a **Wind Turbine**. A wind
turbine's blades have their camber turned over, so that they bulge away from
the wind, and the arrow **Wind** stands in place of **Pulls**: the wind comes
from where the placement's normal points to and blows against it. **Rotation** is
then as you see it from behind the rotor, looking into the wind. Blade angles
and **Constant Pitch** are given in the same way, with the leading edge turned
into the wind; a small turbine's angles are small, near 0° at the tip. When you
change the type, every station, chord, profile and named parameter stays. A
[wind turbine study](simulation.md#wind-turbine-studies-power-from-the-wind)
estimates the power it gives.

**Size**

- **Diameter** is the circle the blades sweep, their tips included.
- **Blades** is how many there are, equally spaced.
- **Rotation** is **Clockwise** or **Counterclockwise** as you see it from
  behind, looking the way the propeller pulls. The other rotation mirrors
  the blades, and the propeller still pulls the same way.
- **Hub Diameter** and **Hub Length** are the hub's. Half its length lies on
  either side of the plane of rotation.
- **Shaft Bore** makes a hole of **Bore Diameter** through the hub.

**Blade profile.** The rows are [a wing's](#wing): a designation such as
*NACA 4412*, the values, another family or an airfoil file. Every airfoil
station uses this profile until you give it one of its own. **Trailing
Edge** holds for the whole blade. **Least Thickness** keeps the blade from
getting thinner than its **Thickness** anywhere, its trailing edge and its
tip included: a printer cannot make the thin edge of an airfoil.

**Twist**

- **Constant Pitch** takes one **Pitch**: how far the propeller would go
  ahead in one turn without slip. At the radius *r* the blade angle is then
  atan(pitch / (2 π *r*)), steep near the hub and flat at the tip.
- **Blade Angles** asks for an angle at each station instead. When you
  choose it, the stations start with the angles the blade has.
- **Twist Axis** is the point of each airfoil that lies on the blade's axis,
  from the leading edge.

A blade angle is always the angle from the plane of rotation to the chord,
with the leading edge ahead when it is positive.

**Stations** go from the hub outward. Each has

- a **Section**: **Circle** for a round shank, **Ellipse** for the way from
  the shank to the airfoil, **Airfoil**, or **Curved Plate**, a sheet as
  thick all along with its own **Camber** and **Camber Position**. Circles
  come first, and the last station is an airfoil or a plate;
- its **Distance** from the shaft's axis;
- its **Diameter** or **Chord**, for an ellipse and a plate its
  **Thickness**, and with Blade Angles its **Blade Angle**.

The longest chord can be at any station, with narrower ones outside it.

**Selected station** chooses one of them. Its row then also shows

- **Position**: **Distance** keeps the station where it is, and **Share of
  Radius** moves it when you change the diameter;
- **Sweep**: how far the section lies back from the blade's straight axis,
  against the way the blade moves. A negative one lies ahead;
- **Lean**: how far it lies along the shaft, the way the propeller pulls;
- **Profile**: **Same as Propeller** or **Own Profile**, whose values are in
  the section Station profile;
- **Name**, which the panel and messages use.

Below it you read where the station is and what the blade has there.
**Insert After** puts a new station halfway to the next one with the size the
blade has there, so that the blade keeps its shape until you change a value.
**Duplicate** puts one there with the selected station's own size and
profile. The **✕** of a row takes the station out. The other stations keep
their values, names and formulas.

**Tip.** **Shape** is **Flat**, **Cylindrical**, **Rounded**,
**Elliptical**, **Raked** or **Pointed**, the last four over the last
**Length** of the blade. A cylindrical tip follows the round wall of a duct,
so that the gap to it is the same everywhere. The tip is inside the
diameter: a longer one starts farther in, and the diameter does not change.
**Chord Reference** is the point of the chord that stays in place while the
chord gets shorter: its middle, its quarter chord or a **Custom Position**.

**Hub and blades**

- **Bodies** makes a **Joined Solid**, the **Hub and Blades** as bodies of
  their own, or a **Single Blade** without a hub, for example to print it.
- **Hub Transition** lets the blade grow towards the hub: **Size at Hub** is
  the section there, in percent of what it would be, and **Transition
  Length** how far out that reaches.
- **Hub Blend** rounds the edges between the hub and the blades of a joined
  solid with a **Blend Radius**.

**An example.** This is the propeller of the picture, and nearly what the
panel starts with. The hub is 40 mm in diameter and 32 mm long, the pitch
150 mm, the diameter 300 mm:

| Station | Section | Distance | Chord or diameter | Blade angle by the pitch |
| --- | --- | --- | --- | --- |
| 1 | Circle | 22 mm | 14 mm | |
| 2 | Circle | 30 mm | 14 mm | |
| 3 | Ellipse, 11 mm thick | 28 % (42 mm) | 20 mm | 29.6° |
| 4 | Airfoil *NACA 4412* | 50 % (75 mm) | 34 mm | 17.7° |
| 5 | Airfoil *NACA 4412* | 90 % (135 mm) | 18 mm | 10.0° |

The tip is **Elliptical**, 12 mm long. The two circles make a round shank,
the ellipse leads it over into the airfoil, station 4 is the broad middle,
and station 5 narrows the blade towards its tip. Type
`MiddleChord = 34 mm` as the chord of station 4: another feature can then use
*MiddleChord*, and a change of it changes both.

**What stands on a propeller stays.** The hub, the blades and their faces
keep their identity when you change a size, the pitch, a profile, the tip or
the stations. With another number of blades the first ones stay the same.

MitCad refuses, and says why, a bore too large for the hub, stations out of
order, blades that run into each other, a hub too short for the blade's root,
and a blend the hub has no room for. It does not check thrust, noise or
strength. To estimate thrust and shaft power, make a [propeller
study](simulation.md#propeller-studies-thrust-torque-and-power) with the
bodies: it reads the blades from the solids and shows what it found, so you
can compare the number of blades, the diameter, the rotation, the chords and
the angles with your values. Near a broad part of the blade its chords can
differ by a few percent, because it cuts the blade with cylinders around the
shaft. The model's definition is in
[reference/solid-features.md](../../core/model-api/src/reference/solid-features.md#propeller-a-hub-and-equal-blades).


### Fan

**Fan** (Create, after Propeller) makes a fan with what it turns in: an axial
fan in a square frame as in a computer, a ducted fan as in a model aircraft,
or a blower with a spiral housing. Choose a type and a size, and the fan is
there with values that fit each other; then change what you want to be
different. Every value is a parameter: you can name it, write a formula in it
and use it in other features.

**Place it.** Choose the **Type** first, then select in **Place On** where the
fan goes ([Placing a feature](more-features.md#placing-a-feature)). The middle
of the hub lies there, of a blower the wheel's back. The placement's normal
points to where the air comes from, the front of the fan. In the view, **Air
Flow** is the way the air leaves, and **Rotation** the way the first blade
moves.

**Size fills in the rest.** When you change the frame's size, or the rotor's
diameter of the other types, the other values follow. A value you have given
yourself stays. If a fan of the new size has no room for it, the panel says
which value and why, and puts one in that fits; yours comes back with a size
that has room for it. **Hub** and a blower's **Curved** fill in values in the
same way.

**For all types**

- **Blades** is how many there are, and **Rotation** is **Clockwise** or
  **Counterclockwise** as you see it from behind, looking to where the air
  comes from.
- **Hub** is **Plain**, a cylinder; a **Motor Cup**, which goes over the motor
  and is **Open To** the back or the front; or a **Spinner**, a cylinder with
  a nose. **Shaft Bore** makes a hole for the shaft, with **D-Shaft Flat** for
  one with a flat side, and **Screw Holes** a circle of holes round it.
- **Bodies**: the rotor, the housing and a blower's lid are bodies of their
  own, *Rotor*, *Housing* and *Lid*. A [fan
  study](simulation.md#fan-studies-pressure-flow-and-thrust) estimates from them
  what the fan does. You can leave any of them out, for
  example to use a motor's own housing.

#### An axial fan

![An axial fan from the front, with its rotor in a square frame, and cut along the shaft, with the motor cup, the tip gap and the motor mount behind the rotor](../images/fan/axial.svg)

This is what the panel starts with: a frame of 120 mm, 25 mm deep, with screw
holes 105 mm apart. **Frame Size** has the usual sizes with their hole
spacings, and **Custom Size** takes any other:

| Frame | Hole spacing |
| --- | --- |
| 40 mm | 32 mm |
| 60 mm | 50 mm |
| 80 mm | 71.5 mm |
| 92 mm | 82.5 mm |
| 120 mm | 105 mm |
| 140 mm | 124.5 mm |

- **Tip Gap** is between the blades and the opening of the frame. The opening
  follows the **Rotor Diameter** and keeps the gap.
- **Motor Mount** is the disk for the motor, held by **Struts** that can lean
  (**Strut Lean**), at the back or the front.
- Without **Frame** you get the rotor alone, and its diameter is the size.
- **Uneven Spacing** moves the blades from their even places, so that the tone
  spreads over several pitches. The panel shows the angles. The rotor stays
  balanced: its center of mass lies on the shaft.

The blades have the rows of a [propeller](#propeller): stations with a
section, a chord and an angle each, twist and tip. An axial fan starts with
curved plates. The tip is **Cylindrical**, so that the gap is the same along
the whole tip. **Tip Ring** joins the tips by a ring that turns with them, and
**Hub Blend** rounds the edges at the hub.

#### A ducted fan

![A ducted fan cut along the shaft: the inlet lip, the rotor with its spinner, the stator blades that hold the motor housing with its tail cone, and the outlet nozzle](../images/fan/ducted.svg)

The panel starts with a rotor of 70 mm with six blades.

- **Duct Wall**, **Duct in Front** and **Duct Length** are the duct's.
  **Inlet Lip** rounds its front edge; with a **Lip Radius** larger than the
  wall it turns outward.
- **Outlet Nozzle** narrows the duct's end. **Outlet Area** is the free area
  there, in percent of the area the blades sweep.
- **Stator** stands behind the rotor, takes the twist out of the air and holds
  the motor housing with its **Tail Cone**. **Room for Motor** is open to the
  rotor. **Wire Gap** is an opening for the motor's wires.
- When the numbers of rotor and stator blades have a common factor, for
  example 6 and 9, the panel says that several blades pass stator blades at
  the same moment, which makes the tone louder. Six and five are quieter.

#### A blower

![A blower from the front without its lid, the wheel in the spiral housing that grows from the tongue to the outlet, and cut along the shaft with the lid](../images/fan/blower.svg)

The panel starts with a wheel of 80 mm.

- **Curved** says how the blades leave the wheel: **Backward**, against the
  rotation, as in the picture; **Straight**; or **Forward**, which has many
  short blades. The **Outlet Angle** is under 90°, 90° or over it.
- **Front Shroud** covers the blades' front edges, and **Splitter Blades** puts
  a shorter blade between every two.
- **Spiral Housing** begins at the tongue, **Tongue Gap** outside the wheel,
  and is **Spiral Growth** farther out after one turn. **Outlet Direction**
  turns it about the shaft. **Inlet in Back Too** lets the air in from both
  sides. **Mounting Ears** have a screw hole each and go through the lid.

**What stands on a fan stays.** The bodies and their faces keep their identity
when you change a size, the number of blades or a part. So a hole in the
housing, or a sketch on the hub, stays where it was made.

MitCad refuses, and says why, a bore too large for the hub, blades that run
into each other, a rotor that touches its housing, a motor that does not fit,
walls and gaps of zero or less, and a spiral that closes on itself. It does
not check noise or strength. The model's definition is in
[reference/solid-features.md](../../core/model-api/src/reference/solid-features.md#fan-axial-ducted-and-blower).
### Intersection Curve

**Intersection Curve** (Create, after Pipe) makes a 3D curve from two
sketches on planes at an angle to each other, for example a sketch on XZ
and a sketch on XY. Seen along the normal of each sketch, the curve looks
like the curves of that sketch. Select the *First Curves* in one sketch
and the *Second Curves* in the other. MitCad moves each set of curves
along the normal of its own sketch, and the curve is where the two
surfaces that they make meet.

- The curve follows both sketches. When you edit a sketch or change its
  dimensions or parameters, the curve and the features that use it
  change too.
- The curve is a path. Select it in the view or in the timeline for the
  path of Sweep or Pipe, for the rails or the centerline of Loft, for
  Pattern on Path, or for a construction plane or point along a path.
  A point or a plane along the curve is exactly where the given length
  along the curve ends.
- If the curve lies in one plane, Rib and Web can grow from it: select it
  as their *Curves*.
- In a later sketch, **Project** and **Intersect** take the curve. Select
  it in the view, in the Browser or in the timeline. Project adds the
  curve and its ends to the sketch. Intersect adds the points where the
  sketch plane crosses the curve. A sketch that you click in the timeline
  or the Browser still goes in as the whole sketch.
- It shows in the Browser in the Construction folder, with a light bulb.
- With no command running, the curve lights up when you point at it in
  the view, and a click selects it, as long as *Construction Geometry* is
  on in the Selection Filters. The same applies to Helix Curve and
  Isoparametric Curve.
- If the curve cannot be made, the panel shows the reason: the planes
  of the sketches are parallel, the curves do not meet, or the result
  divides into branches.
- The result can be in several separate runs. For example, a tube through
  a tube gives two closed loops, and a plane along the axis of a tube gives
  two lines. The curve keeps all of them. Project, Intersect, Trim, Split
  Face, Surface Extrude and Surface Revolve use every run.
- Sweep, Pipe, the rails, the centerline and the sections of Loft, Pattern
  on Path, a construction plane or point along a path, Boundary Surface,
  Composite Curve, Rib and Web need one continuous curve. They refuse a
  curve in several runs and say so. To use one run, click the *Keep Point*
  row of the curve, and then click in the view near the run that you want.
  Only the run nearest to that point stays. Without a keep point the curve
  has every run.
- First Curves and Second Curves can also be faces, surface bodies or
  solid bodies. Select faces in the view, or bodies in the Browser. Then
  the curve is where the faces or bodies meet, as they are. For example,
  a helical surface and a cylinder about the same axis meet in a helix on
  the cylinder. Select sketch curves for both inputs, or faces and bodies
  for both. Sketch curves in one input and faces or bodies in the other
  make a projected curve, which [Projected Curve](#projected-curve) makes
  with more choices.
- One input can instead be an origin plane or a construction plane, by
  itself. The curve is then where the plane cuts the faces or bodies of
  the other input: a section curve of its own in the model, which follows
  the plane and the bodies. To put a section into a sketch, use the
  sketch's **Intersect** as before.
- While you edit a 2D sketch, Intersection Curve is also in the Sketch
  tab: **Create › Project / Intersect › Intersection Curve**. It finishes
  the sketch first, as Extrude from a sketch does, and then opens the
  same panel. The result is the same 3D curve as from the Solid tab, a
  feature of its own in the timeline, not curves in the sketch. To use it
  in a later sketch, use Project or Intersect there. If you cancel the
  computation that finishing the sketch starts, the sketch stays open
  and the panel does not open.

### Projected Curve

**Projected Curve** (Create › Curves, after Intersection Curve; also in
the Surface tab's Curves group) puts curves onto faces as a 3D curve:
where the curves fall on the faces when they are moved along a direction,
as a shadow falls, or where the faces are nearest to them.

- *Curves*: curves of one sketch or 3D sketch. With *Chain Selection* on,
  the curves joined to the selected ones come too. Or select one curve
  feature, such as a Blend Curve or a Composite Curve, in the view or the
  Browser.
- *Faces*: the faces or bodies to project onto. Select faces in the view,
  or bodies in the Browser.
- *Projection*: **Along Direction** moves all of the curves the same way.
  **Normal to Faces** moves each point to the nearest point of the faces.
  Use it on a strongly curved face, where one direction stretches the curve
  as the face turns away, and for a curve that lies slightly off a face. The
  result is one curve, and the rows below do not show.
- *Direction*: by default the sketch's normal. Select an axis, a straight
  edge, a sketch line, or a plane or planar face (its normal) to project
  along that instead. A curve feature has no sketch, so select a direction
  for it. A direction in the sketch's own plane is refused.
- *Both Sides*: off, the curves move only along the direction (*Flip*
  turns it the other way); on, they move both ways.
- *Keep Point*: where the direction meets the faces twice (both sides of a
  cylinder, for example), the result is in several separate runs, and the
  curve keeps all of them. To use the curve as a path, keep one run: click
  this row, and then click in the view near that run. You can also project
  one way only, or select only the faces that the curve must lie on. The
  features that need one continuous curve are listed under
  [Intersection Curve](#intersection-curve).
- If the curves miss the faces, or the result divides into branches, the
  panel says so. With Normal to Faces it also says so when a part of the
  curves lies past the faces' edges, when the nearest point jumps from one
  place on the faces to another, and when the curve would fold back over
  itself.
- A curve in one run is a path, as Intersection Curve's is: Sweep, Pipe,
  Loft, Pattern on Path, construction along a path, and Project and
  Intersect in a later sketch take it. It follows the curves, the faces and
  the direction, and it shows in the Browser's Construction folder.
- Its default name is ProjectedCurve1, ProjectedCurve2, and so on.
  Double-click it in the timeline to edit it with the same panel.
- It is not the sketch's **Project**, which takes geometry into a
  sketch's plane; Projected Curve makes a curve in space, on the faces.

### Helix Curve

**Helix Curve** (Create, after Projected Curve) makes a helical 3D
curve about an axis. Use it as the path of a Sweep or a Pipe, for
example for a thread or a spring on a shaft.

- *Axis*: an origin or construction axis, a straight edge, a sketch
  line, or a cylindrical or conical face.
- On a cylindrical or conical face, the curve starts at the end of the
  face. *Radius from Face* (on by default) takes the radius of the face,
  so the curve lies on the face. On a cone the curve widens or narrows
  with the cone. Turn it off to give a *Radius* of your own.
- Give one of these pairs of values, as for Helix: the revolutions and
  the pitch, the revolutions and the height, or the height and the pitch.
- *Start Angle* turns the start of the curve about the axis.
- *Growth* moves the curve out from the axis by that distance on each
  turn, a conical helix. A negative Growth moves it in.
- The curve is right-handed or left-handed. *Flip* makes it rise the
  other way along the axis.
- *Start Setback* and *End Setback* leave out a part at the start and at the
  end, measured by Angle, Arc Length, Ratio or Axial Distance, as for a Coil. The
  rest of the curve stays where it is.

The curve is a path in the same way as the curve of an Intersection
Curve. Select it in the view or in the timeline for Sweep, Pipe, Loft,
Pattern on Path, or a construction plane or point along a path. Project
and Intersect take it in a later sketch. It shows in the Browser in the
Construction folder, with a light bulb. Click its row to select it: the
view highlights the curve as a selected edge, also in a moved
component, and a command started then takes it as its path. The same
goes for Intersection Curve and Isoparametric Curve.

### 3D Equation Curve

**3D Equation Curve** (Create, Curves, after Helix Curve) makes a 3D
curve from three formulas, x(t), y(t) and z(t), without a sketch. Use it
for a curve that is easier to write than to draw: a spring with flat
ends, a helix whose pitch changes, a wire routed through a crowded space. It is a path, like a Helix Curve: select it for Sweep, Pipe, Loft,
Pattern on Path or a construction plane along a path.

1. Start **3D Equation Curve**.
2. Type the formulas *x(t)*, *y(t)* and *z(t)*. They can use the design's
   parameters and every function of a parameter's expression, such as
   `sin`, `cos`, `if` and `min`. Each formula gives a length: a plain
   number is in the design's length unit.
3. Choose what *t* is with *Variable*: a **Plain number** (the default; a
   plain number given to `sin` or `cos` is in radians), a **Length** or an
   **Angle**.
4. Give the *Start* and *End* of t. The end must be greater than the
   start.
5. Optionally pick a *Frame*: an origin or construction plane, a
   Coordinate System or a planar face. x, y and z are measured along its X
   and Y axes and its normal from its origin. With no frame, the curve is
   placed at the origin of the design.

The preview follows the formulas as you type. *Tolerance* (0.01 mm by
default) is how far the curve may be from its formulas: the curve gets
more points where it bends.

The curve follows the parameters: change a parameter that a formula uses
and the curve is made again, with the features that use it. A renamed
parameter is renamed in the formulas, and a parameter that a formula
uses cannot be deleted.

For example, a spring with flat ends, with the parameters `r` (the
radius), `p` (the pitch) and `n` (the turns), and t counting the turns
from 0 to `n`:

- x(t): `r*cos(2*PI*t)`
- y(t): `r*sin(2*PI*t)`
- z(t): `p*if(t < 1, t/2 - sin(PI*t)/(2*PI), if(t > n - 1, n - 1 - ((n - t)/2 - sin(PI*(n - t))/(2*PI)), t - 1/2))`

The pitch rises smoothly from 0 to `p` over the first turn and falls back
to 0 over the last. Sweep a circle along it with Pipe to make the spring;
change `p` and the spring follows.

The panel says what is wrong when the curve cannot be made: a formula
that does not give a length, a range whose end is not past its start, a
name that is not a parameter, or formulas that give the same point twice
in a row. A curve that crosses or touches itself is made with a warning,
and pointing at the warning shows where. It can still be used as
construction geometry or for an Intersection Curve, but a Sweep or Pipe
along it, or a Loft that uses it as a rail or center line, refuses it,
because the solid would cross itself there: change the formulas or the
range so that the curve does not cross itself. The same holds for a
moved copy of the curve made with Move and for a sketch curve projected
from it. A Pipe also refuses a curve that comes closer to itself than
the pipe's section is wide, even where it does not cross: the message
says how close it comes and the largest section that fits, and pointing
at it shows the two places. A Pipe along only part of the path refuses
it only when both places lie in that part. A Sweep with the
Perpendicular orientation refuses such a curve the same way when its
profile, around the point where the path passes through it, is wider
than the curve comes to itself (without a guide rail and without
narrowing the profile along the path).

### Isoparametric Curve

**Isoparametric Curve** (Create, Curves, after Helix Curve) makes a 3D
curve that runs across a face along one of the face's two directions:
the curve along which one of the face's surface parameters, u or v, stays
the same. On a cylindrical face the u curve is a straight line along the
axis and the v curve a circle round it. On a freeform face the curve
follows the face's own shape. Use it as a path, as a guide for a loft or
a sketch, or to mark a line on a face.

1. Start **Isoparametric Curve** and click the *Face*.
2. Choose the *Direction*: **U Direction** or **V Direction**.
3. Choose the *Place*:
   - **At Point** (the default): the curve runs through the point where
     you clicked the face.
   - **At Position**: give a *Position* from 0 to 1 across the face. 0 is
     at one edge of the face, 1 at the opposite edge, 0.5 halfway.
   - **Evenly Spaced**: give a *Count*. The curves divide the face into
     equal strips; none of them lies on the face's edges.
4. Click **OK**.

- The curve follows the face. When you change the body, its dimensions
  or parameters, the curve moves and stretches with the face.
- The face can belong to another component than the active one. The
  curve goes into the active component and stays linked to the face: it
  runs through the place you clicked, also when you move or turn either
  component.
- Reorient Design turns the clicked place with the design. An **At
  Point** curve still runs through the same place on the face.
- The curve stays inside the face. Where the face has a hole or a notch,
  the curve stops at it and goes on after it, in pieces.
- One curve in one piece is a path in the same way as the curve of an
  Intersection Curve: select it for Sweep, Pipe, Loft, Pattern on Path,
  or a construction plane or point along a path. Project and Intersect
  take all its curves in a later sketch.
- It shows in the Browser in the Construction folder, with a light bulb.

### Blend Curve between sketch curves

**Blend Curve** (Create, Curves, after Isoparametric Curve) makes a
smooth 3D curve that joins an end of one sketch curve to an end of
another. The two curves can be in different sketches, planar sketches or
3D sketches, and they need not lie in one plane: two lines of two 3D
sketches that pass each other at a distance are joined through space.
The Sketch tab has a Blend Curve of its own, which joins two curves
inside one sketch, or a curve of the sketch and a model edge that it
projects into the sketch.

An end can also be an end of a model edge: a straight or curved edge of
a solid or a surface body, also of a component placed in the design. Two
edge ends of two solids joined this way give, for example, a rail for a
loft between the solids that meets them smoothly. The open edges of a
surface body count too: the edges along the border of a surface, such
as the four edges of a surface extruded from a single sketch line. Click
one as any other edge, or select it before you start Blend Curve.

An end can also be an end of a curve feature: a Helix Curve, an
Intersection Curve, a 3D Equation Curve, a Composite Curve, a Curve
Through Points, another Blend Curve or a curve moved by Move/Copy. Click
it in the view near the end to join, or pick it in the Browser or the
timeline. A spring with a pigtail end, for example: a sketch arc for the
pigtail's center line, a Helix Curve for the coils, and a Blend Curve from
the arc's end to the helix's start; a Composite Curve then joins the
three into one path for a Pipe. A Helix Curve with Growth is joined at the
very start or end of its whole curve.

Such a curve can be in several separate parts: where a plane cuts a tube
lengthwise, an Intersection Curve is two lines. Each end of each open part
can be joined, also two ends of the same Intersection Curve: point at the
part near the end you want, and the dashed ring shows which one a click
takes. A closed part has no end to join. If the curve changes so much that
the part you picked can no longer be found, the blend shows a message on it
in the timeline: edit it and pick the end again.

1. Start **Blend Curve** and click *Curve 1* near the end to join: a
   line, an arc or an open spline of a sketch or a 3D sketch, an edge of
   a body, an open edge of a surface too, or a curve feature. A marker labeled *End 1* shows the end that is taken as
   soon as you click, before *Curve 2* is picked. While the pointer is
   over a curve or edge that can be picked, a dashed ring marks the end a
   click there would take; it moves to the other end as the pointer
   passes the curve's middle. What to pick next is written under the
   panel's title.
2. Choose *Continuity 1* for that end:
   - **Tangent** (the default): the curve leaves the line or arc in its
     own direction, with no corner.
   - **Curvature**: it also bends as much as the line or arc does where it
     joins (a line does not bend), so the join looks even smoother.
3. Click *Curve 2* near its end to join, and choose *Continuity 2*: its
   end gets the *End 2* marker.
4. Click **OK**.

Each marker is a dot in its input's color, the color of the swatch
beside *Curve 1* or *Curve 2* in the panel, with its label beside it, so
that the two ends are told apart also without the colors. A curve
selected before you start Blend Curve is marked at the end nearer where
you clicked it, and editing the curve from the timeline marks the ends
it joins. Clearing a pick takes its marker away.

- The preview shows the curve while the panel is open. It leaves the
  first curve's end in that curve's direction and runs into the second
  curve's end in its direction.
- Each end has its own choice: Tangent at one end and Curvature at the
  other is fine.
- The curve follows the sketches. When you move or change a line or an
  arc it joins, the curve moves with its end.
- At an edge's end the curve leaves the edge in the edge's own direction
  (and with Curvature bends as much as the edge does there). It follows
  the body: when you change a dimension of the solid, the curve moves
  with the edge's end and stays tangent to it. A loft that uses the curve
  as a rail between the two solids meets their faces smoothly where the
  rail meets them.
- To change the ends or the continuity, edit the curve in the timeline:
  the panel opens with both picks and both choices.
- Pick the same curve twice, near its two ends, to close the gap between
  them.
- If a curve it joins is deleted from its sketch, an edge it joins is no
  longer on its body (a fillet rounded it away, for example), or the two
  ends touch, the curve shows a message on it in the timeline. Circles,
  ellipses, closed splines and closed edges have no end to join.
- At a curve feature's end the curve follows that feature: change a Helix
  Curve's pitch or radius and the blend stays on its start. If the
  feature is suppressed or deleted, the blend shows a message on it in
  the timeline; a closed curve feature (a Composite Curve that closes on
  itself, for example) has no end to join. To join coils that start above
  the pigtail, move the Helix Curve up with Move/Copy first and pick the
  moved curve.
- The curve is a path in the same way as the curve of an Intersection
  Curve: select it for Sweep, Pipe, a loft rail, Pattern on Path, or a
  construction plane or point along a path. Project and Intersect take it
  in a later sketch.
- A curve with a Curvature end, or one joining a line, runs straight
  where it starts or ends. Sweep with Orientation Perpendicular and Pipe
  still keep the profile square to it there: at End Scale 1 the profile
  keeps its exact size all along, and it turns along the curve without
  twisting, as it does with any other End Scale. The same holds for any
  smooth path in space that runs straight at a point, such as a spline
  whose first control points lie in a line.
- It shows in the Browser in the Construction folder, with a light bulb.

### Composite Curve

**Composite Curve** (Create, Curves, after Blend Curve) joins curves that
already exist into one curve that other features can use as a path. The
pieces can come from different places: lines, arcs and splines of
sketches and 3D sketches, edges of one or several bodies (also free
edges of surface bodies), and whole curve features such as an
Intersection Curve, a Helix Curve, a Blend Curve, an Isoparametric
Curve, a 3D Equation Curve or another Composite Curve. A sketch line, a
Blend Curve that leaves it, and an edge of a body where the blend ends
become one path for a Sweep, for example; so do a run in a sketch on the
top plane and one in a sketch on a side plane, or a Helix Curve and a
straight leg drawn from its end.

1. Start **Composite Curve** and click the curves, edges and curve
   features in *Curves*. They must meet end to end, but you can click
   them in any order. The first one you click decides where the curve
   starts and which way it runs.
2. Turn on *Chain Selection* to also take what joins each pick in its own
   sketch, 3D sketch or body: the curves of a sketch joined to it end to
   end, the edges of a body that continue it where only one edge goes on,
   or the whole open boundary of a surface body's free edge. It never
   reaches into another sketch or body.
3. Turn on *Reverse* to run the curve the other way.
4. Click **OK**.

- The preview draws the curve, marks *Start* and *End* (a closed curve
  only *Start*) and shows the *Direction* it runs with an arrow at the
  start. Under the inputs the panel reads the curve's whole length in
  the document's unit and whether it is open or closed.
- The curve starts at the free end of the first piece you clicked when
  that piece ends the chain. When it lies inside the chain, the curve
  runs the way that piece runs; a closed curve starts at that piece's
  start, and Reverse keeps that start.
- A whole curve feature counts with all its pieces, in its own order;
  its first piece is the one that decides when you click it first.
- Ends join where they meet within the paths' small tolerance. Sharp
  corners stay sharp; nothing is smoothed, trimmed, bridged or stretched,
  and each piece keeps its own shape.
- The pieces must make one chain. A gap between ends, three or more ends
  at one point, pieces lying over each other, the same curve twice (also
  inside a nested Composite Curve), ends so close together that it cannot
  tell which join, or a circle among other pieces each refuse the curve
  with the reason, and the place is marked in the view. Two pieces that
  cross away from their ends do not join there; whether a crossing is
  acceptable is up to the feature that uses the curve.
- The curve follows its sources: move a sketch line or change a body, and
  the curve and everything built on it update; Chain Selection looks for
  joined curves again each time. If a picked curve is deleted from its
  sketch, an edge is no longer on its body, or the pieces no longer make
  one chain, the curve shows the reason on it in the timeline.
- Select the curve for Sweep (Path, Guide Rail, Second Rail), Pipe, a
  loft's rails and center line, Pattern on Path, a construction plane or
  point along a path, or the other features that take a curve feature.
  Those inputs do not join pieces of different sources themselves: picked
  there together, the panel says to join them with Composite Curve
  ([Sweep](#sweep)).
  Project and Intersect take all of its pieces in a later sketch.
- It shows in the Browser in the Construction folder, with a light bulb.
  To change its picks or options, edit it in the timeline.

### Curve Through Points

**Curve Through Points** (Create, Curves, after Composite Curve) makes a
curve through points that you pick in order, with no sketch: a rail for
a surface, or the route of a pipe or a cable. Make the points first, for
example with **Points from Coordinates** or **Point Offset from Plane or
Face**; sketch points and corners of bodies can be picked too.

1. Start **Curve Through Points** and choose the *Type*:
   - **Spline**: one smooth curve through every point, as a spline drawn
     through the same points in a sketch.
   - **Straight**: straight lines from point to point, with a rounded
     corner wherever you give a radius.
2. Click the points in *Points* in the order the curve runs through them.
   The list shows them in that order; move or remove a point there.
3. For a spline, choose how each end runs in *Start* and *End*:
   - **Free**: the curve just ends there.
   - **Perpendicular**: the curve leaves the end square to a plane or
     face that you pick in *Start Support* (or *End Support*).
   - **Tangent**: the curve leaves the end along a plane or face. The end
     point must lie on it; the curve leaves towards the next point, laid
     flat onto the plane or face.
4. For a straight curve, give a *Radius* in each row of *Corner Radii*.
   There is a row for every point between the first and the last, in
   order: the first row is the corner at the second point. 0 leaves the
   corner sharp.
5. Click **OK**.

- The preview draws the curve, marks *Start* and *End* and shows the
  *Direction* it leaves the start in. Under the inputs the panel reads
  the curve's length.
- When the points change, each corner keeps its radius; a new corner
  starts at 0.
- A radius too large for a corner, two corners whose rounds together
  need more than the straight line between them, a tangent end whose
  point is not on its plane or face, or two points one after the other
  at the same place each refuse the curve with the reason, and the place
  is marked in the view.
- The curve follows its points: move a point, its plane or face, or
  change a radius, and the curve and everything built on it update.
- Select the curve for Sweep, Pipe, a loft's rails, Surface Sweep,
  Surface Loft or the other features that take a curve feature.
- It shows in the Browser in the Construction folder, with a light bulb.
  To change its points or options, edit it in the timeline.

### Curve on Face

**Curve on Face** (Surface tab, Curves) draws a free curve on one face,
or on several faces that meet, through points that you click on it. The curve lies on the face all
along, also between the points, and bends with the face: on a curved or
freeform face it is not a straight line between the points but follows
the face's shape.

1. Start **Curve on Face** and click the *Face* where the curve starts.
   This click only selects the face; it places no point. A face that you
   selected before you started the command is taken as the *Face* at once.
2. Click the face where the curve should start, then where it should run
   through next, and so on to its end. The panel counts the points.
3. Click **OK** when the preview shows the curve you want.

- The points are marked on the face with their numbers. Drag a point to
  move it: it slides along the face and the preview follows.
- A click on the curve between two points inserts a point there; a click
  on a point that is already there takes it out again; a click elsewhere
  on the face adds a point at the end. A click on a face of another body
  starts again: it selects that face, without a point.
- The curve can run over several faces of one body: click a neighboring
  face of the same body and it is added to *Face* along with the point
  you clicked (the panel counts the faces and the points). The faces must
  meet at edges, each sharing an edge with another of them, like the flat
  top of a part and the rounded ends beside it; then pick points on any
  of them, in the order the curve runs. Where the next point lies on
  another face, the curve crosses the edge between them by itself: you do
  not pick where. It goes on smoothly over the edge, in one direction and
  with one bend along the faces; on faces that meet at a sharp edge it
  folds over the edge. If two points one after the other lie on faces
  that do not share an edge, the preview says so: add a point on the face
  between them. Faces that do not meet at all are refused the same way.
  Dragging a point moves it over any of the curve's faces. To choose the
  faces again, clear *Face* with its ✕ and click the faces you want; the
  points stay. The first of these clicks only selects its face; a click on
  a further face also adds a point there.
- **Undo** (Ctrl+Z) while the panel is open takes back the last change of
  the points: a click, a drag or an inserted point, one at a time. The
  click that selected the face is a step of its own: after Undo of the
  first point the face is still selected.
- To change the points later, edit the curve from the timeline: the
  panel opens with its points, and you drag, insert and take out points
  as before. This works the same way in a component, whether the face is
  the component's own or another component's: the points are marked on
  the face where you see it. When the component is placed more than once,
  they are marked on one of its placements (normally the first one); drag
  them there.
- **Start** and **End** say how each end meets another curve:
  - *Free* (the default): the end is where its point is.
  - *Coincident*: the end goes to the end of the curve or edge you pick
    as its *Start Target* or *End Target* (the end nearer this curve's
    end), or to the sketch point or vertex you pick.
  - If the curve you pick is in several separate parts, as an Intersection
    Curve can be, the end meets the part you click, at its end nearer to
    the click.
  - *Tangent*: also leaves (or arrives) along that curve's direction, as
    a smooth continuation of it.
  - *Curvature*: also bends as that curve does where they meet.

  With Tangent and Curvature, **Flip Start** or **Flip End** takes the
  other direction. The end stays linked: when the other curve changes,
  the curve follows it. The other curve's direction is laid along the face
  where they meet; if the other curve's end is not on the face, or it
  runs straight into the face, the preview says so and no curve is made.
  Click the *Face* row again to go on dragging and clicking points.
- While an end is held, its point (*1*, or the last number) is marked
  where the curve really starts or ends: at the end of the other curve,
  or at the point, it meets. You cannot drag it away from there or take
  it out with a click. Your own click only chose which end of the other
  curve to meet; set the end back to *Free* and the point shows where you
  clicked again.
- You can also put an end on another curve first and choose how it meets
  afterwards: drag the first or the last point onto the end of a curve or
  an edge, or onto a sketch point or a vertex. When the pointer is near
  enough, a dashed ring marks where the point will go; let go there and
  the point snaps on: that end becomes *Coincident* with what you dropped
  it on, which fills *Start Target* or *End Target*. Then choose
  *Tangent* or *Curvature* in **Start** or **End**, with **Flip** as
  usual. **Undo** takes a snap back, the end's setting with it.
- The curve follows the face. When you change the body or its
  parameters, each point goes to the place on the face nearest to where it
  was, and the curve runs through them again.
- The face can belong to another component than the active one. The
  curve goes into the active component and stays linked to the face: it
  runs through the places you clicked, also when you move or turn either
  component. Dragging, inserting and taking out points work there as on
  a face of the active component.
- The curve, edge or point an end meets can also belong to another
  component. It stays linked: when that curve changes, or its component
  is moved or turned, the end follows it.
- The curve has to stay on the face. If it would cross a hole, a notch or
  the edge of a trimmed face between two points, the preview says so and
  no curve is made: move or add points so that it goes round.
- The curve is a path, as an Intersection Curve's is: for Surface Sweep,
  Sweep and Pipe, for the rails of Surface Loft and Loft, and for Pattern
  on Path. Project and Intersect take it in a later sketch.
- **Surface Extrude**, **Surface Revolve** and **Surface Loft** make
  surfaces of it, as of every curve feature (an Intersection Curve, a
  Helix Curve, a Composite Curve and the rest): click the curve in the
  view or its row in the Browser into *Profiles* (Surface Loft:
  *Sections*). The curve lies in no sketch plane, so Surface Extrude then
  shows *Along*: click a straight edge, an axis, a sketch line or a plane
  (its normal) to extrude it along. Surface Revolve turns it about its
  *Axis*; in Surface Loft it is a section of its own among sketch curves
  and edges. The surface follows the curve when you change it. A solid
  Extrude, Revolve or Loft does not take a curve feature as a profile:
  the status bar says to use the Surface command or to draw the profile
  in a sketch.
- For a curve along the face's own u or v direction, use
  [Isoparametric Curve](#isoparametric-curve).
- It shows in the Browser in the Construction folder, with a light bulb.

### Offset Curve

**Offset Curve** (Surface tab, Curves) makes a curve at a distance from
another curve, measured along a face it lies on: on a cylinder, an offset
of a circle round it is another circle higher up or lower down; on a
freeform face the distance is measured over the face, not straight
through space. For an offset in the plane of a sketch, use the sketch's
**Offset**.

1. Start **Offset Curve** and select the *Source Curve*: an edge of the
   face, sketch curves, or the curve of a curve feature such as
   Isoparametric Curve or Curve on Face. With *Chain Selection* on, the
   curves joined to it come too.
2. Click the *Face* the source lies on.
3. Give the *Distance*. A positive distance goes to the left of the
   source's direction seen from outside the face, a negative one to the
   right; **Flip** takes the other side.
4. Click **OK**.

- The curve follows the source, the face and the distance. Edit it from
  the timeline to pick another source or face, change the distance or
  flip the side.
- A source with corners, such as two edges of a face that meet at an
  angle or a closed outline, is offset in one go. On the side the source
  turns to, the offset sides are cut where they meet; on the other side
  they are joined by a round arc at the distance round the corner. The
  curve then has several pieces, one after the other, and is still one
  path.
- If the face cannot hold the curve, the preview says why: the offset
  runs off the face or into a hole at that distance, the source does not
  lie on the face, the offset folds over itself where the source bends
  more tightly than the distance, or the parts of the source at a corner
  are too short for the distance, so that the offset sides never meet.
- The curve is a path, as a Curve on Face's is, and shows in the Browser
  in the Construction folder, with a light bulb.

### Silhouette Curve

**Silhouette Curve** (Surface tab, Curves) finds the curves where the faces
of a body turn away from a direction: the outline of the body seen along
that direction, lying on its faces. Use it as the parting line of a part to
be moulded, or with an angle to see and mark where the faces have a certain
draft.

1. Start **Silhouette Curve** and select the *Faces/Bodies*. A body stands
   for all its faces.
2. Click the *Direction*, the way the mould opens: an axis, a straight edge,
   a sketch line, or a plane or flat face (the direction square to it).
3. Leave the *Draft Angle* at 0 for the silhouette. With another angle the
   curves run where the faces have that draft along the direction. **Flip**
   measures the draft the other way.
4. Click **OK**.

- To split a body at its parting line, use **Split Face** with the curve as
  the *Splitting Tool*. The edges it makes can be the *Parting Line* of a
  **Draft**.
- To make a parting surface, use **Surface Extrude** (Surface tab) with the
  curve under *Profiles*. Under *Along* pick the way the surface runs out of
  the part, square to the way the mold opens: an axis, a straight edge, a
  sketch line or a plane. Where the curve goes around the part, one straight
  direction does not lead away from it on every side.
- [Draft Analysis](modify-features.md#draft-analysis) can open this command with
  its bodies and its pull direction.
- The curves follow the body when you change it. Edit them from the timeline
  to pick other faces, another direction or another angle.
- Curves that lie apart, such as the inner and the outer outline of a ring,
  are drawn apart in one feature. A single curve is also a path for Pipe or
  Sweep.
- Flat faces have no such curve, and neither has a cylinder or a cone that
  stands along the direction. A sharp edge where faces lean to opposite
  sides is part of the parting line, but not of this curve: select that edge
  itself in **Draft**, or as a profile of **Surface Extrude**. On a part with
  flat faces only, such as a plate with straight slots, the parting line is
  made of such edges alone and the command finds no curve.
- The curve shows in the Browser in the Construction folder, with a light
  bulb.

### Flex

**Flex** (Create, after Envelope) lays a flexible item through the model:
a wire, a cable, a hose, a flat cable, an LED or sealing strip. You click
where it goes, and MitCad finds the route between the clicks: the
shortest one that passes through no body and bends no more tightly than
the item allows. On faces the item lies on the surface and goes over the
edges between them.

1. Start **Flex**. The panel opens with a *Type*: a ready-made item from
   the library with its size, wall and bend radius. Choose another type,
   or change the values under it. You do not need to change anything to
   start.
2. Click where the item starts. Move the pointer over a pipe or another
   Flex item, and a ring with an arrow marks each of its ends. A click on
   such an end starts the item at its middle, and the item leaves the way
   the arrow points. It follows the pipe when the pipe changes. A click
   on a face, an edge or a point starts the item there. A click beside
   the model starts it free in space.
   Such a click lands on a plane through the last node. MitCad chooses
   the plane by the view. To choose it yourself, set *Free Nodes On* to
   the XY, YZ or ZX plane, or press Tab to step through them.
3. Click where the item goes next. Each click is a *node*. A node on a
   face stays on that face, and the item rests on the face there. While
   you move the pointer, the item is drawn along the route to it with its
   length. The preview shows the solid item after each click.
4. End the item: press Enter, double-click the last node, or click an end
   of a pipe or of another item. The item then ends at that end.

Backspace takes the last node back. Esc cancels the command.

- **Bend Radius** is the smallest radius that the item bends to. A flat
  item has a second value, *Bend Radius on Edge*, for bending over its
  edge. Leave a field of a flat item empty when the item does not bend
  that way.
- **Twist** shows for an item that is not round. It turns the section
  about the route at the node that you placed last. Type `180` for half a
  turn of a flat cable, or drag the ring in the view. To set the twist of
  an earlier node, click that node: *Twist* is then that node's.
- **Hollow** with a *Wall Thickness* makes a hose or a tube.
- **Save as Type** keeps the values of the panel in your library under a
  name. The type is then in the *Type* list of every design.

When no clean route exists (a gap too narrow for the bend radius, for
example), MitCad still makes the item on the nearest route and shows a
warning. Move the pointer over the warning, and the view shows where the
item passes through a body or bends too tightly.

An item keeps a copy of its type. A later change of the type in the
library does not change the items in your designs.

**Let It Hang** (Assemble, or right-click a Flex item) lets a cable or
hose hang under gravity. Its panel sets the way gravity pulls (*Direction
From*: click a planar face or a plane, and gravity pulls against it; or an
axis or a straight edge, and gravity pulls along it; *Reverse* turns it
round), the item's *Length*, the *Damping* (how quickly it stops swinging)
and whether its ends stay where they are. The nodes you placed on a face,
an edge, a point or a port stay where they are too, as clips; only the
nodes placed freely in space hang free. The item falls at once, lies on
what is below it and wraps round what it meets. Drag it by any point in
the view, or click a node to pin it or let it go. Change the direction
while it hangs, and it settles again the new way. **Drop Again** puts the
item back on its route and lets it fall once more. OK keeps the shape it
rests in; Cancel puts it back. A design that has no direction of gravity
yet asks for one in the panel. **Clear Gravity** takes the direction away.
The small *g* marker in the corner of the view shows the way gravity pulls
while the panel is open.

### Loft

A section of a **Loft** can also be sketch curves that close a shape,
from one sketch or several sketches on one plane: click them one after
another in **Profiles**. Curves on one plane make one section, and a
curve on another plane starts the next one ([A profile drawn in several
sketches](#extrude)).

Each end of a **Loft** has a *Start Condition* or an *End Condition*.
The condition is one of these:

- Free
- For a profile: a Direction. MitCad measures the *Takeoff Angle* from
  the normal of the profile. A positive angle points outwards
- For a face: Tangent or Smooth to the faces next to it
- For a profile or a face: **Perpendicular to Face**. The loft leaves the
  section at right angles to a face that the section lies on
- For a point: a sharp tip, or a rounded (tangent) tip

With Perpendicular to Face, select the face in **Face**, for example the
wall of a cylinder whose top edge is the section. The section must lie
on that face. If you do not select a face, MitCad uses the face or the
plane of the section itself. Then the loft leaves a profile straight out
of its plane, as a Direction of 0°. The loft meets the face at a right
angle all along the section. With rails, each rail must leave the
section at a right angle to the face. Then the loft meets the face at a
right angle between the rails too, and it leaves the section as fast as
the rails do, so Takeoff Weight has no effect. This includes a side
between two points that the sections share, as at a trailing edge that is
curved on one profile and straight on the next. If a rail leaves the
section at another angle, MitCad does not make the loft and tells you
which rail it is.

*Takeoff Weight* sets how far the loft goes in the direction of the
condition before it turns towards the next section.

A face with holes lofts from its outer edges. The loft is solid across
the holes.

To loft between two faces that each have one opening and keep the
opening, tick **Keep Opening** below **Profiles**. For example, split a
square tube in two, turn one half about an outer edge of the cut, and
loft from one cut face to the other: with Keep Opening the loft bridges
the bend with walls all round and a passage all the way through, and
along the edge that the two faces share the walls simply meet. The panel
offers Keep Opening for two planar faces, with **Guide Type** None,
**Closed** cleared, and free ends or a **Tangent** end at one of them.
With a Tangent end, both the outer walls and the walls of the opening
continue smoothly from the walls next to that face. If a face no longer
has one opening after an earlier change, the loft fails and the message
tells you which section it is. Clear Keep Opening to fill the loft again.

To make a hollow loft, such as a tapered tube, draw each end's outline and
its opening in one sketch (two circles one inside the other, or a square
inside a square) and pick the ring between them in each of the two
sketches. The outside follows the outer outlines, and the opening runs
through from one end to the other along the inner outlines. The gap between
the outlines may differ at the two ends. A hollow loft has two sections
with one opening each, free ends and no rails or centerline. When a ring
is paired with a profile without an opening (for example a mesh section
with a stray loop inside its outline), with a face, or a profile has two
or more openings, or the loft is a surface, the loft follows the outer
outlines (a solid loft is solid across the openings), and a warning tells
which section's opening is not lofted.

**Tangent Edges** says what the loft does with the edges of a profile
that meet smoothly, such as the lines and arcs of a slot:

- **Merge** (the default for a new loft): those edges become one smooth
  edge, so the side between two such profiles is one smooth face, without
  edges or creases where the lines met the arcs. Edges that meet at a
  corner, such as a rectangle's, still make a face each. A merged loft
  shells and thickens as a kept one does, Inside, Outside and Both.
- **Keep**: every edge of a profile makes a face of its own. A loft made
  before this choice existed keeps its edges, so it looks as it did.

A loft imported from an `.f3d` design takes **Merge** where the design
merged its tangent edges, as the lofts of `.f3d` designs normally do;
where the design does not tell it, the loft keeps its edges.

Surface Loft has the same choice.

**Rails** are curves that the side of the loft passes through. Between
the sections, each section's shape is stretched from rail to rail. A
straight side through a rail moves as the rail does, so a rail at the
widest point of the sections stays the side's outermost line. Through
three or more sections, the shape between two neighboring sections is
a blend of those two alone, so the side does not bulge past a rail
between them; it still runs on smoothly through each inner section. With
two rails the side stays smooth along them; with three or more it can
turn along a rail, except where the sections run on smoothly through the
rail (closed splines through three or more sections, each meeting four
rails, as a fuselage drawn with top, bottom and side rails): there the
side stays smooth along every rail, between the sections too, so Shell,
Thicken and Offset Face meet no creases along the rails. Where all the
sections share an edge or a point, as a wingtip whose tip profile stands
on the airfoil's trailing edge, the loft stays there and one rail bends
only the rest of it. Where only some neighboring sections share it, as
when a third profile stands further out, the loft stays there between
those sections and moves on with the rail after the last of them. Where the
sections share only an edge's two ends, as when the trailing edge is curved
on one profile and straight on the next, the side between the ends runs
smoothly through the profiles in the middle. A rail
can be a chain of curves, such as a spline that goes on as a straight
line. Where the curves of a rail meet with one tangent, the side stays
smooth; where they meet at a corner, the side has a crease there, as
the rail has. If the loft cannot follow a rail, the message says which
rail and where, for example *the loft could not be bent to follow the
second rail about halfway from the first profile to the second
profile*, and the place is shown in the view while the pointer is over
the message.

**Editing a saved loft.** Double-click a loft in the timeline's strip or
in its History list, or choose **Edit Feature**: a solid loft opens in
**Loft**, a surface loft in **Surface Loft**, with its **Profiles** (or
**Sections**), **Start Condition** and **End Condition**, **Guide Type**,
**Rails** or **Centerline** as they were saved. Add, remove, replace or
reorder profiles and rails there, change the end conditions (**Tangent**
and **Smooth** at a face section), and the preview shows the change
before **OK** applies it to the same timeline feature; **Cancel** leaves
the loft as it was, and **Undo** brings the previous loft back. Rails
that were saved chained differently keep each their own way until you
change them or **Chain Selection**, and two sections of curves that lie
on one plane stay two sections. A surface loft saved with a center line
shows its **Centerline**, which you can replace or clear. A closed or a
ruled loft takes no start or end condition: the panel says so before
**OK**.

An input that the panel cannot pick, such as a rail of fixed geometry (a
line, a helix or fixed curves stored in the loft), a point section given
as coordinates, or a profile of curves with portions, is listed in its
control as a kept row, for example **Rail 2** with *Fixed path, kept as
saved*. Leave it there and **OK** writes it unchanged; remove it with
**✕** (or remove its row); or pick new geometry in its place, and the
picks replace it. The panel never drops such an input without you
removing it.

**Surface Loft** has the same **Guide Type** as Loft: **None**,
**Rails**, or **Centerline**. With Centerline, select the center line
the loft of profiles or faces runs along, for a new surface loft too.

Two circles joined along a center line stay round between them, wherever
their sketches start them: two of the same size make a tube of that size.

A solid loft along a center line warns when a section, or the loft between
two sections, reaches past the center of a bend of the line, for example in a
bend between sections on the straight parts beside it. The warning says how
far the section reaches and the radius of the bend. The body passes through
itself there: make the sections smaller on that side, or the bend's radius
larger. Where no sound body can be made, the loft fails with the same reason.

Without rails and matching points, a loft finds for itself which points of
its profiles meet. The profiles do not need the same number of edges, nor
sketches with the same axes. Thin curved strips, such as a piece of a rim,
meet corner to corner. If two profiles cannot be matched, the panel names
them: add matching points, or choose profiles of a more similar shape.

**Matching Points** say which point of one section meets which point of
the next. Click **Add Match**, then pick one point on each section in
the sections' order (a sketch point, a vertex or a construction point);
the loft runs along one line through the picked points. Use matches to
untwist a loft, or to join a circle's point to a square's corner.

A round rim has few points to pick. Make more before you start the loft,
for example to untwist a **Surface Loft** between the openings of two tubes:

1. Start **Point Along Path** (Surface tab, Curves; also in Create, Curves
   and in Construct) and click the first rim. Set **Distance**, or drag the
   arrow, to put the point where the loft is to start, and click **OK**.
2. Make a second point in the same way on the other rim, at the position
   that is to meet the first.
3. Start **Surface Loft** and pick the two rims in **Sections**.
4. Click **Add Match**. Pick the point on the rim that is first in
   **Sections**, then the point on the second rim.

To pair more positions, make a point on each rim for every pair and add a
match for each. The matches must follow each other in the same order round
both rims.

Matching points are not used with rails or along a centerline. In a
hollow loft, pick the points of one match all on the outer outlines or
all on the openings. A match saved with points given as coordinates is a
kept row.

Matching points work between open sections too, such as two curves or
two chains of edges in a **Surface Loft**. Two matches, or one match at
the ends, say which end of a section meets which end of the next. With
one match between the ends, MitCad pairs the ends as it does without
matching points, and **Reverse Edge Pairing** turns them round. Pick an
end together with an end, not with a point between the ends.

**Tangent Sections** (not with a Centerline or Ruled) are inner sections
that the loft runs through at right angles to their plane, as a loft that
meets a bulkhead straight on. Pick an inner section; the first and the
last take their **Start Condition** and **End Condition** instead. With
rails, every rail must cross the section at right angles: the loft
follows its rails, so MitCad names a rail that does not.

While the loft is previewed, its **connection lines** from section to
section are drawn over the view, so you see how the sections are joined
before **OK**.

**Section Sketches** lists the sketches of the sections. Click the
button with a sketch's name, such as **Edit Sketch2**, to open that sketch without leaving the loft; when you finish
the sketch, the loft panel comes back with its inputs and its preview
follows the changed sketch.

### Rib

A **Rib** is a thin wall that grows from an open chain of sketch curves:
a stiffener or a gusset between faces of a body. It grows in the sketch
plane, either up to the faces it reaches (**To Next**) or by a
**Depth**. Its **Thickness** goes across the sketch plane. The rib joins
the bodies it reaches.

![A rib between two bosses of different heights, grown straight down to the base](../images/rib-web/rib.png)

**Draw the curves.** Make a sketch on a plane that cuts through the
body where the rib is to stand, for example a construction plane through
the middle of the body. The sketch plane is the middle of the rib (with
the Thickness Side Symmetric). Draw the outer edge of the rib in it: a
line, an arc, a spline or an open chain of them, joined end to end. The
rib fills the space between these curves and the faces in the way it
grows. A closed chain (a rectangle, a circle) is not a rib; for walls
along a closed outline, use Thin Extrude ([Thin
Extrude](#thin-extrude)). One rib takes one chain: for two separate
chains, make two ribs, or use a Web.

The panel has these inputs, in this order:

- **Curves**: the sketch curves, all of one sketch. A rib also takes the
  curve of an Intersection Curve that lies in one plane ([Intersection
  Curve](#intersection-curve)), and the curves of a 3D sketch that lie in
  its sketch plane ([3D sketches](sketches.md#3d-sketches)).
- **Chain Selection**: when checked, a click on one curve takes every
  curve joined to it end to end.
- **Thickness Side**: **Symmetric** (the default) puts half of the
  thickness on each side of the sketch plane. **Side 1** puts all of it on
  the side to which the sketch normal points, **Side 2** on the other
  side.
- **Thickness**: the thickness of the wall (2 mm at first), measured at
  the curves.
- **Draft Angle**: leans both sides of the wall, for a molded part (below).
  0° (the default) is no draft.
- **Depth Type**: **To Next** (the default) grows the rib until faces of
  the bodies close it off. **Depth** grows it by the **Depth** that you
  give, measured from the curves.
- **Direction**, **Direction Line** and **Corners**: the way the rib grows
  (below); Corners only with Normal to Curves.
- **Flip**: turns the way the rib grows round.
- **Extend Ends** and **End Offset**: continue the ends of the curves to
  the faces (below).
- **Objects**: the bodies that the rib joins and stops at. Leave it empty
  for all the bodies. Select bodies here when the rib must not stop at
  another body in its way. A rib that reaches none of these bodies
  fails and says so: a rib always joins a body.

**Direction** sets the way the rib grows in the sketch plane:

- **Perpendicular to Chord** (the default): at right angles to the line
  from the start of the curves to their end.
- **Sketch X** or **Sketch Y**: along an axis of the sketch.
- **Along Line**: along a straight line, edge or axis that you pick in
  **Direction Line**. It must lie in the sketch plane or be parallel to
  it.
- **Normal to Curves** (with Depth Type Depth): at right angles to the
  curves at each of their points, so that the rib is equally wide all
  along them (below).

With Perpendicular to Chord, the chord is the straight line from the
first point of the chain to its last. Look at the sketch with its normal
towards you and go along the chord from the first point to the last: the
rib grows to the left. With Flip it grows to the right. Because the chord
joins the two ends, a curve added to the chain (for example a line along
a wall) also turns the rib. Set Direction instead: it keeps the curves as
they are. A straight chain cannot grow along itself, so a Direction along
the chord of a straight chain is refused.

**Normal to Curves** makes a rib of one width along a chain that bends,
for example a line, a slanted line and a line again along the outline of
a part. With the other directions the whole rib grows one way, so a
slanted curve's part of the rib is narrower than the rest, and the rib can
reach past the part beside it. With Normal to Curves the rib's far side is
the chain offset by the **Depth**, as **Offset** in a sketch would draw it
([Sketch curve tools](sketches.md#sketch-curve-tools)): every curve's copy lies the Depth away from it.
The rib grows to the left of the curves (looking along them from the first
curve, the sketch normal towards you); **Flip** puts it on the right. At a
corner where the curves turn away from the rib's side, **Corners** says
how the copies meet: **Sharp** (the default) runs them on until they meet,
**Round** joins them by an arc about the corner whose radius is the
Depth, so that the far side is the Depth from the curves everywhere. At a
corner where the curves turn toward the rib's side the copies meet where
they cross either way. As with Offset, a chain with an ellipse or a
spline gets round corners, and a curve too short for the Depth vanishes
from the far side; if the far side falls apart at that Depth, the rib
fails and says so: give it a smaller Depth.

Thickness, Thickness Side, Extend Ends and End Offset work as with the
other directions; a continued end is as wide as the rib at that end. A
Draft Angle leans the rib's sides with the distance from the curves, so
the rib is thicker towards its far side. With a draft, the curves must
be lines and arcs, each arc's copy must run its whole length (it may meet
the next curve at a round corner or smoothly), and no curve may vanish;
otherwise the rib says which curve stands in the way.

Normal to Curves needs Depth Type **Depth**: To Next grows a rib to the
faces it meets, which has no fixed far side. With To Next, a rib set to
Normal to Curves grows as with Perpendicular to Chord, and the panel says
so under Direction.

**Flip** turns the direction round. For example, draw a slanted line
between the tops of two bosses of different heights. Set Direction to
the sketch axis that points down. The rib then grows straight down to the
base, and with Extend Ends it meets both bosses.

**Extend Ends** is on for a new rib. It continues each open end of the
curves along its direction, until the rib meets the faces of the bodies.
The rib then fills up to a curved or slanted face with no gap. So you
don't have to draw the line into the material, which is awkward against
a thin wall. If the faces stop only part of an end, for example when the
line starts on the top edge of a boss and its continuation passes over
the top, the rib fills the part the faces stop, up to the wall and up to
the level of the top face, so that it meets the top face along the edge
with no step, and nothing above or beside the body. If an end meets no face, it stays where
it is drawn, and the rib shows a warning. Point to the warning to see
that end in the view. If an end lies past a wall that the curves cross,
outside the body, the rib is cut back to that wall instead, and the piece
outside goes.

**End Offset** (with Extend Ends) moves each end further along its
direction, into the face it meets. Use it to sink a rib into a thin wall.
A negative End Offset stops the ends short of the faces. It never makes
the drawn curves shorter.

A rib made before Extend Ends opens with it off, so it keeps its ends as
drawn.

**Draft Angle** gives the rib the draft that a molded part needs to come
out of its mold. A positive angle makes the rib thicker where it meets the
body: it is as thick as Thickness at its curves and widens towards the
faces it grows to, both sides leaning out by the angle. For example, a rib
2 mm thick and 10 mm deep with a draft of 1° is about 2.35 mm thick
where it meets the body. A negative angle makes it narrower there instead.
The draft is part of the rib as it is made, so To Next, Extend Ends and End
Offset work with the leaning sides. If the sides would meet before the rib
reaches its depth or the faces, the rib fails and says so: use a smaller
angle, a thicker rib or a smaller depth. You can also draft a rib
afterwards with Draft, but the Draft Angle here is simpler: you don't need
to pick the faces, and the rib's sides don't need to meet the body's
other faces cleanly.

When the depth is To Next, the rib must end at faces of the
bodies across its whole width: faces in the way it grows that close it
off, from one end of the curves to the other. Where the rib would run out
past an edge of a body into open space, nothing closes it off, and the
rib fails. Flip it if it grows away from the body, or set Depth Type to
Depth. With Extend Ends, the ends of the curves need not touch the faces;
without it, draw the ends onto the faces or into the material.

**When a rib fails.** The panel and the timeline say why in words. The
usual causes are:

- *The curves are closed*, or *do not join*: a rib takes one open chain.
  Remove a curve from a closed chain. Join the ends of the curves with a
  Coincident constraint, or draw them from the same point.
- *The curves are in two chains*: make two ribs, or use a Web.
- *The rib does not end at faces of the bodies*: To Next found nothing
  that closes it off. Flip it, or give it a depth.
- *There are no bodies for the rib to reach*: To Next needs a body. Check
  Objects, or use Depth.
- *The rib lies inside the bodies*: the curves and the space between them
  and the faces are all in the material. Move the sketch or the curves to
  where the rib is to stand.
- *The direction does not lie in the sketch plane*, or *runs along the
  chord*: pick another Direction Line, or another Direction.
- *An end meets no face* (a warning): Extend Ends found no face along
  any part of that end. The rib is made, with that end as drawn.
- *The draft angle closes the rib*: with a negative Draft Angle the sides
  meet before the rib reaches its depth or the faces. Make the angle
  smaller, the rib thicker or the depth smaller.
- *A curve leaves the sketch plane* (a 3D sketch), or *an intersection
  curve is straight or not flat*: a rib grows only in one plane.

### Web

A **Web** makes thin walls along sketch curves, all grown out of the
sketch plane along its normal. Each curve gets a wall of its own, and
where the walls cross or meet they join into one body with the bodies
they reach. The **Thickness** of a wall is in the sketch plane, across
its curve.

![A grid of webs on a plate](../images/rib-web/web.png)

**Draw the curves.** Make a sketch on the face that the walls stand on,
or on a plane at the height where they start. Draw the walls as seen
from above, one curve for each wall, for example a grid of lines across a
plate. Any sketch curve makes a wall: lines and arcs, circles, ellipses
and elliptical arcs, splines, conics, offset curves and projected edges.
A closed curve, such as a circle, an ellipse or a closed spline, makes a
ring: a round boss wall, a hexagonal cell drawn with the Polygon tool, or
a grid of circles. Curves may meet end to end: an L, a zigzag or the
outline of a room drawn as separate lines. Where a spline has a sharp
corner, its wall is mitered there, as at the corner of two lines.

The panel has the inputs of the Rib panel, without Direction:

- **Curves** and **Chain Selection**, as for a rib. A web also takes a
  flat Intersection Curve, and the curves of a 3D sketch that lie in its
  sketch plane.
- **Thickness Side**: **Symmetric** (the default) puts half of each wall
  on each side of its curve. **Side 1** puts the wall on the left of the
  curve, as seen with the sketch normal towards you and along the way
  the curve was drawn. **Side 2** puts it on the right. For a circle drawn
  counterclockwise, Side 1 is inside it.
- **Thickness**: the thickness of each wall (2 mm at first), measured at
  the curves.
- **Draft Angle**: leans both sides of each wall, as for a rib (below).
- **Depth Type**: **To Next** (the default) grows the walls along the
  sketch normal until faces of the bodies close them off, for example
  from the floor of a box up to its lid. **Depth** grows them by the
  **Depth** that you give, from the sketch plane.
- **Flip**: grows the walls against the sketch normal.
- **Extend Ends** and **End Offset**: continue the free ends of the curves
  to the faces (below).
- **Objects**: the bodies that the walls join and stop at; none: all of
  them.

**Corners.** Where two curves meet end to end, their walls meet in a
mitered corner, like the corner of a picture frame, at any angle and with
any Thickness Side. There is no notch on the outside of the corner. At a
very sharp angle the point of the miter would run far out, so it is cut
off a little past the walls. Curves joined end to end keep their walls on
one side: with Side 1 or Side 2, the first curve you pick decides the
side, even if you drew a later curve the other way round. Where three or
more curves meet at one point (a Y), their walls are joined there into
one piece. A curve that ends on another curve between its ends (the stem
of a T) ends there as drawn.

**Extend Ends** is on for a new web. A free end is one that touches no
other curve of the web: not a corner, and not the stem of a T where it
meets the bar. A ring has no free ends. Each free end of a line, an arc, a
spline, an elliptical arc or a conic is continued straight on, along the
direction of its curve at that end, until its wall
meets the faces of the bodies, so you don't have to draw the lines all the
way to the walls of a box. If a free end lies past a wall that its curve
crosses, outside the box, the wall is cut back to that wall instead, and
the piece outside goes. A free end that meets no face stays where it is
drawn, and the web shows a warning. **End Offset** moves the free ends
further into the faces, as for a rib. A web made before Extend Ends opens
with it off, so it keeps its ends as drawn.

**Draft Angle** makes each wall thicker where it meets the body, as for a
rib. Walls drawn on the face that they stand on (a grid on a plate) are
thickest at that face and narrower towards their tops. Walls drawn away
from the body and grown onto its faces (from a lid down to the floor of a
box) are thickest at those faces and narrowest at the curves. Corners
stay mitered and the walls stay joined; a free end stays square to its
curve while its sides lean. A negative angle does the opposite.

**In a pattern** (with Adjust, the default), each copy of a web or a rib
is built again where it lands: To Next finds the faces there, and Extend
Ends continues or cuts back the ends to the walls there. So a row of walls
patterned toward the narrow end of a box gets shorter with the box, and a
row under a sloped lid or over a sloped floor gets taller or lower with
it.

**Rib or Web?** Use a **Rib** for one wall whose outline you draw from
the side: a gusset with a slanted edge, a stiffener whose height changes
along it. Its sketch stands across the body, and the rib grows in that
plane. Use a **Web** for walls of the same height along curves that you
draw from above: a grid, a row of stiffeners or curved walls on a plate,
the walls inside a box. Its sketch lies on the face, and the walls stand
up from it.

**When a web fails.** The usual causes are:

- *A point is not a curve*: a sketch point was picked with the curves.
  Pick only curves.
- *The web is thicker than an arc allows*: a wall on the inside of an
  arc would reach past the center of the arc. Make the arc larger, the
  wall thinner, or put the wall on the outside with Thickness Side.
- *The web is thicker than one of its curves allows where it bends most*:
  an ellipse, a spline or another curve bends more tightly than the wall
  is thick on that side, so the wall would fold over itself there. Hold
  the pointer over the message to see the place. Make the bend gentler,
  the wall thinner, or move the wall to the other side with Thickness
  Side.
- *The web does not end at faces of the bodies*: with To Next, faces
  must close off every wall. Flip it, or give it a depth.
- *There are no bodies for the web to reach*: To Next needs a body.
  Check Objects, or use Depth.
- *A web curve is too short for the walls that meet at its ends*: the
  miters at both ends of a short curve overlap. Make the curve longer or
  the walls thinner.
- *Two curves of the web run back along each other from a corner*: the
  curves meet at an angle of zero. Remove one of them.
- *An end meets no face* (a warning): Extend Ends found no face ahead of
  that free end. The web is made, with that end as drawn.
- *The draft angle closes the web*: the walls' sides meet before they
  reach their depth or the faces. Make the angle smaller, the walls
  thicker or the depth smaller.

### Hole

**Hole** (H) makes holes. **By Pick**, the hole goes where **Place On**
puts it (see [Placing a feature](more-features.md#placing-a-feature)): click a face, and set
its distances from two edges of the face; or select a point, or a shaft
or a hole to drill along its axis. **From Sketch**, the holes are at
sketch points. While Place On or Sketch Points takes your clicks, the
points of the sketches shown are drawn with their markers, the end
points of lines and arcs too, also with **Show sketch points** off, so
that you can find a corner of a sketch and click it, also where the
sketch lies on a face of a body. A hole is one of these types: simple, counterbore,
countersink, counterdrill, taper or thread. For printed parts, it can also
make a nut pocket or a press fit (below).

**Flip**, next to the placement, turns the hole round.

**Tolerance of the diameter.** Click **±** beside **Diameter** to give the
hole a tolerance: ±, deviations, limits or an ISO 286 fit code such as `H7`.
You type it in the design's length unit. The panel shows it under the
diameter, and the hole callouts write it after the diameter, on the model
and in drawings. The hole is still cut at its diameter. A tapped hole, a
press fit and a nut pocket in a hole that is there already take none.

**Holes at the points of a sketch.** With **From Sketch**, click as many
points of one sketch as you need: each click on a point adds a hole to
the same Hole, without Ctrl, and a click on a picked point takes it out.
Click them as fast as you like: the points light up and are counted at
once, and the preview shows all the holes when you pause. **OK** or Enter
right after the last click makes a hole at every point you picked.
**Start** says where the holes start. **Sketch Plane** starts them on the
sketch. **Object** starts them on a flat face or a plane: click it for
**Start Object**. MitCad carries every point straight out of its sketch
onto that face, and the holes go into the face from there, so the sketch
can lie below the body or away from it. The face also says which body
the holes go into: its body is put in **Objects to Cut**, where you can
choose others.

To drill two bodies of different heights from one sketch, make one Hole
for each: pick the points under the first body and its top face, press
OK, then do the same for the second body. The sketch hides when the first
Hole uses it: click its eye in the Browser to show it again. When you
move a point in the sketch, its hole moves too. If MitCad says that the
start stands square to the sketch, the points can never reach that face:
pick one that lies across the sketch's direction.

**Several holes on one face.** After the first click on a face of a
body, **Ctrl + click** (**Cmd + click** on macOS) on the same face adds
another hole there, all in the same Hole. While you hold Ctrl over the
face, a marker under the pointer shows where the next hole goes; over
another face or another body it turns red and says that further holes go
on the same face, and a Ctrl + click there keeps the holes you placed.
Ctrl + click on a hole you placed takes it out again. Every hole shows
its two distances from the face's edges as dimensions in the view: click
a distance's value or drag its arrow to move that hole alone, and OK
keeps the distances you gave as the sketch's dimensions. The holes
placed before the last are marked *Hole 1*, *Hole 2* and so on; the one
you clicked last has its distances in the panel too. A plain click
places one hole again, where you
click. **Shift + click** adds the last hole where you click and makes
the Hole at once. With two holes or more, OK makes a sketch on the face
with a point at each hole, each with its two distances from the face's
edges as dimensions to those edges projected into the sketch, and a Hole
on every point of that sketch. Both are one step of Undo; Cancel leaves
nothing behind. Later, **Edit Hole Positions** in the hole's
right-click menu (in the view, the Browser and the Timeline) opens that
sketch: change a dimension to move a hole, add a point to add a hole,
delete a point to take its hole away. Lines you draw there to place the
points, construction points and projected points add no holes. The
sketch hides once the Hole uses it, as a profile's sketch does, and the
Browser lists it with its Hole: the Hole under the sketch, or the sketch
under the Hole with *Show used sketches under their features* on.
Editing the Hole shows its placement as **Placement Sketch**; choose
By Pick or From Sketch there to place it otherwise. One click and OK
still makes one hole at distances from two edges, as before.

**How deep the hole goes.** **Extents** says where it ends. **Distance**
goes as deep as **Depth**. **To** goes up to an object, **All** through
every body the hole reaches. **To Next** goes through the first wall only
and ends in the space behind it: in a bore that crosses the hole, or
between two flanges, whose far one it leaves alone. A To Next hole has no
depth, so it still ends in the bore when you move the bore.

**Typing the sizes.** Tab moves from one field of the panel to the next,
in the order the panel shows them: from *Distance 2* on to *Diameter*,
and so on down the panel; Shift+Tab goes back. Fields that are hidden or
disabled are skipped, and Tab never presses OK or Cancel. The
distances from the edges and the depth are also dimensions in the view.
Click a dimension's value (it turns blue under the mouse) and type a new
one there: Enter keeps it, Esc puts the old value back, and Tab keeps
it and goes on to the next field in the panel's order: from *Distance 1*
to *Distance 2*'s box in the view, and from *Distance 2* on to
*Diameter*'s field in the panel. Shift+Tab goes back. You can type the same as in the panel's field,
such as `25`, `1 in` or `d1 * 2`; the panel shows the value too, and the
preview follows. A text that is not a value turns the box's border red,
and Enter does nothing until you correct it or press Esc. Enter in a
dimension's box never makes the hole: press Enter again, or click OK,
when you are done.

A hole made on a face in an earlier version opens on its face. If you do
not move it, it is saved as it was. If it has several positions,
**Earlier Positions** keeps them until you choose By Pick.

An imported hole can be placed at distances from two edges of its face,
on a plane, or along a shaft. It opens with that placement: **From Two
Edges** (with *Edge Offset 1* and *Edge Offset 2*), **On a Plane**, or
**Along a Shaft** (with *Offset*, from the face it is measured from).
Change the distances there, or choose By Pick to place it again.

A counterdrilled hole has a counterbore whose floor is a cone down to
the hole. A tapered hole has a Taper Angle. The wall leans in as the
hole goes deeper.

**Nut Pocket.** Choose **Nut Pocket** for **Hole Type** and select a hex
nut (ISO 4032) or a thin nut (ISO 4035). **Screw Size** and **Fit** fill
the bore diameter and the nut pocket dimensions. Set **Nut Clearance**
to the total amount added to the nut's width across flats and its height.
You can override the suggested pocket width and depth. **At Start**
opens the pocket on the entry face. **Inside** moves it in by **Pocket
Offset**. Turn on **Insertion Slot** to slide a nut in from the side.
Set its angle and distance or pick **Up to Face** and choose the exit
face or plane. For several holes, each slot reaches the selected face
from its own position.

To add the pocket and slot to an existing hole, use **By Pick** and
select the hole's circular rim. The bore keeps its diameter and **Pocket
Offset** is measured from that rim.

A hole tapped with a taper pipe thread (NPT, or ISO 7-1 *Rc*) is
*Tapered* by default. It then keeps its *Diameter*: that is the tap
drill, which the size fills in. The thread tapers the bore from the
hole's mouth, 1:16 on the diameter, from its minor diameter at the
mouth until it meets the drilled bore. This happens also when the
thread is cosmetic. A hole saved by an earlier version stays as it was
(not tapered, its bore the size's minor diameter) until you check
*Tapered*.

A tapped hole has a *Direction*, right hand or left hand, and can take a
custom thread with a number of starts, as Thread does (below). Its bore
is the thread's minor diameter.

A hole with *Hole Tap Type* **Tapped** takes the same *Thread Type*,
*Size* and *Designation* as Thread, M36x1 and the other ISO metric fine pitches included. When the
pitch you need is not listed, for example a large hole at a fine pitch,
set *Thread Type* to **Custom** and type the thread's *Major Diameter*
and *Pitch*, such as 45 mm and 0.75 mm. Check *Modeled* to cut the thread
into the wall; without it the thread is cosmetic, drawn and listed but
not cut.

A tapped hole's thread runs along the whole wall by default (*Full
Wall*). Uncheck *Full Wall* to give it a *Thread Depth* of its own: the
hole keeps its *Depth*, which is the drill's, and the thread stops at
its depth. *Thread Depth* is measured from where the bore's wall
starts: the hole's start, or the bottom of its counterbore, countersink
or counterdrill. For example, an M6 hole drilled 15 mm deep can have a
thread 10 mm deep, and its hole callout gives both depths. A hole whose
thread starts below the wall's start (as some imported holes do) also
shows *Thread Offset*, how far below; it keeps its depth and offset when
you edit the hole.

A modeled tapped hole with a *Thread Depth* can *Fade Out*: past the
thread's depth the grooves taper out to the wall, from their full depth
to nothing, over the *Fade Length* along the axis. *Fade Size* **From
Pitch** makes the fade 2.5 pitches long (2.5 mm for M6x1) and follows
the size; **Custom** takes a length of your own. The wall must go on at
least the fade's length past the thread; otherwise the hole says that
the fade runs past the end of the wall.

A tapped hole can have a thread *Undercut*: a recess past the thread,
wider than the thread's major diameter, so that a tap can cut full
threads up to there. **Normal** and **Short** are the two forms of the
table for blind tapped holes (forms C and D of the Indian Standard IS
1369 Part 3:1995, Table 1, which is freely available from
Public.Resource.Org). Use Short only where the normal recess does not
fit. With *Undercut Size* **From Thread Size**, the recess's width,
diameter and corner radius come from the table's row for the thread's
pitch, and they follow the size when you change it. For M10 the normal
recess is 7.8 mm wide and 10.5 mm across. With **Custom**, *Undercut
Width*, *Undercut Diameter*, *Undercut Radius* and *Undercut Angle*
start at those values. Values you change are kept when you change the
size. A thread with a *Thread Depth* gets the recess past its depth,
and the wall must go on at least the recess's width past it. A thread
over the whole wall gets the recess at the wall's end. The recess is
cut into the hole whether the thread is modeled or cosmetic. The
cosmetic thread and the thread in drawings end where the recess begins.
A modeled thread's grooves run into the recess as they do into a
shaft's undercut (see Thread): no flat wall at the thread's end, and
the recess's rounded corner and the hole's floor stay whole.

When you mirror or pattern a hole with a cosmetic thread, or the body it
is in, each copy of the hole has the thread too. The same applies to the
holes in these copies:

- a body that **Move/Copy** copies with **Create Copy** checked
- a derived body: a copy of another component's body that follows it
- the bodies of a mirrored component, which **Mirror** of Components
  makes (Bracket Mirrored)

A copy of such a copy has the thread too. Each copy's thread has the
same size, class, direction and length as the original, measured from
the copy's own mouth. If a pattern scales a copy with **Size per Step
(%)**, the copy takes the thread size that suits its scaled size (M10 at
90 % becomes M9). Change the thread on the original hole and every copy
follows.

When you join the body of a tapped hole to another one with **Combine**,
the joined body has the thread, at the depth it had in the hole. The part
of a cosmetic thread that the other body closes is left out, of a tapered
pipe thread too: its diameters are then those where it starts now.

**Clearance holes.** With *Hole Tap Type* **Clearance** the hole is for
a screw that passes through it: no thread is cut. Choose the *Screw
Standard*, **Metric** (the default) or **Inch**, then the *Screw Size*
and the *Fit*. For a metric screw the sizes are M1.6 to M24 and the fits
Fine, Normal or Coarse (the series of ISO 273; Normal by default). The
size fills in the fields:

| Field | What the size gives | M6, Fit Normal |
|---|---|---|
| Diameter | the clearance hole of ISO 273 for the fit | 6.6 mm (Fine 6.4, Coarse 7) |
| Counterbore Diameter and Depth | the counterbore for the socket head of an ISO 4762 screw (DIN 974-1), deep enough to put the head just below the face | 11 mm, 6.4 mm |
| Countersink Diameter and Angle | the countersink for the 90° head of an ISO 10642 screw (or ISO 15065's, where that is larger), so that the head is at the face | 13.44 mm, 90° |
| Counterdrill Diameter, Depth and Angle | as the counterbore, with a 90° cone | 11 mm, 6.4 mm, 90° |

M24 has no countersink in the tables, so a countersink keeps its
values. A tapped hole's countersink is filled in too: just over the
thread's major diameter, at 90° (6.6 mm for M6x1).

**Inch screws.** With *Screw Standard* **Inch** the sizes are the
Unified screw sizes #0 to 1 1/2 (#10, 1/4, 3/8, 1 1/8 and so on; a size
is the same for the coarse and the fine thread, so 1/4 is for a 1/4-20
and a 1/4-28 screw), 1/4 at first. The socket head counterbores have no
1 1/8 and 1 3/8, so for those two sizes the counterbore fields stay
empty and marked. A hole whose size was written with its thread pitch
(for example `1/4-20` in a script or an imported design) opens as Inch,
1/4, and keeps `1/4-20` when you click OK without changing the size. The fits are **Close**, **Normal** and
**Loose**, the fits of ASME B18.2.8 (Normal by default). The recesses
are for these heads:

| Field | What the size gives | 1/4, Fit Normal |
|---|---|---|
| Diameter | the clearance hole of ASME B18.2.8 for the fit | 0.281 in (Close 0.266, Loose 0.297) |
| Counterbore Diameter and Depth | the counterbore for a socket head cap screw (ASME B18.3), as deep as the head is tall, so that the head is flush with the face | 7/16 in, 1/4 in |
| Countersink Diameter and Angle | the countersink for an 82° flat countersunk head (ASME B18.3), so that the head is flush with the face | 0.531 in, 82° |
| Counterdrill Diameter, Depth and Angle | as the counterbore, with a 90° cone | 7/16 in, 1/4 in, 90° |

In a design in inches the fields show these values in inches; in a
design in millimeters they show them in millimeters (0.281 in is
7.1374 mm). Changing the *Screw Standard* chooses its first size, M6 or
1/4. A tapped hole with a Unified thread takes its counterbore and
counterdrill from the inch screw of its size, as a metric tapped hole
takes the metric screw's (up to 2 in: the 1 3/4 and 2 socket heads
have counterbores but no clearance holes); its countersink stays just
over the thread at 90°, a chamfer against burrs rather than a seat for a
head.

A field the size fills keeps following the size, the fit and the hole
type until you type a value in it. Your value then stays when the size
changes, and so does an expression (`d1 + 2`). Choosing a *Hole Tap
Type* fills in every field again, except expressions. When you edit a
clearance hole, it opens with its screw standard, size and fit, and the values you
typed stay as they are. The hole keeps its values as numbers, so a
change to the tables in a later version does not change it. Holes made
in earlier versions open as they were.

**Press fits for printed parts.** A printed round hole cannot hold a pin
or a bearing firmly: a printed surface is only good to about ±0.1 mm.
With *Hole Tap Type* **Press Fit** the hole grips the part that goes in.
*Diameter* is the diameter of that pin or bearing, and *Press Fit Shape*
is one of these:

| Shape | What grips | Use it for |
|---|---|---|
| Hex | the six flats of a hexagon | pins; the corners leave room for the plastic the pin pushes aside |
| Square | the four flats of a square | small pins |
| Crush Ribs | small ribs round a slightly larger bore | pins and bearings in parts you assemble once; the ribs deform as the part goes in |

*Interference* is how much smaller than *Diameter* the flats or the
ribs' tips are, on the diameter. A new hole suggests the printed fit
`press_fit_interference` (0.1 mm, see [Tuning printed
fits](outputs.md#tuning-printed-fits)), so that you tune it once for your printer.
Crush ribs also have *Ribs* (3 by default) and *Rib Height* (0.3 mm): the
bore is the ribs' tips plus twice the height, so the pin touches only
the ribs. A rib must stand out more than half the interference.
*Rotation* turns the shape about the hole's axis; at 0° the first flat
or rib faces the x axis.

A press-fit hole is a simple hole with a flat bottom, so the panel hides
*Hole Type*, *Drill Point* and *Taper Angle*. It can go to a depth,
through all or up to an object. It has no hole callout in drawings,
because it is not round: dimension its flats or its ribs instead.

**Heat-set inserts for printed parts.** With *Hole Tap Type*
**Heat-Set Insert** the hole is for a threaded brass insert that you
melt into a printed part with a soldering iron. Choose the *Screw
Standard*, the *Screw Size* and the *Fit*; the size fills in *Diameter*
and *Depth*. The hole is a simple hole, so the panel hides *Hole Type*.

| Screw Size | Diameter (Fit Normal) | Depth |
|---|---|---|
| M2 | 3.2 mm | 5 mm |
| M2.5, M3 | 4 mm | 6.7 mm |
| M4 | 5.6 mm | 9.1 mm |
| M5 | 6.4 mm | 10.5 mm |
| M6 | 8 mm | 13.7 mm |
| M8 | 9.6 mm | 13.7 mm |
| M10 | 12 mm | 13.7 mm |
| 1/4 (Inch, for a 1/4-20 insert) | 8 mm (0.315 in) | 13.7 mm (0.539 in) |
| 3/8 (Inch, for a 3/8-16 insert) | 11.9 mm (0.469 in) | 13.7 mm (0.539 in) |

The diameters are the hole sizes a common insert maker publishes for
its standard inserts, and the depth is the insert's length plus 1 mm for
the plastic the insert pushes aside. *Fit* **Normal** is the published
hole; **Fine** (**Close** for an inch insert) is 0.1 mm smaller, for a
firmer grip in a soft material or on a printer whose holes come out
true; **Coarse** (**Loose**) is 0.1 mm larger, for a stiff material or a
printer whose holes come out small. Both fields stay editable: type the
values your own inserts need, and they stay when you change the size.
The hole keeps the values it was made with, so holes made in earlier
versions open as they were.

**Blind rivet nuts.** With *Hole Tap Type* **Rivet Nut** the hole is the
mounting hole for a blind rivet nut: a threaded sleeve that you set from
one side into sheet metal or a tube wall, so that a screw has a thread
there. Choose the *Screw Size* (M4 to M10); the size fills in
*Diameter* with the rivet nut's mounting hole. The hole is a simple
hole, so the panel hides *Hole Type*; let it go *Through All* or as deep
as the wall.

| Screw Size | Diameter | Walls the rivet nut grips |
|---|---|---|
| M4 | 6 mm | 0.5 to 4.5 mm |
| M5 | 7 mm | 0.5 to 5.5 mm |
| M6 | 9 mm | 0.5 to 5.5 mm |
| M8 | 11 mm | 0.5 to 5.5 mm |
| M10 | 13 mm | 1 to 6 mm |

The diameters are those rivet nut makers commonly publish for open-end
rivet nuts with a round body; the hole may be up to 0.1 mm larger. The
*Diameter* stays editable: type the hole your own rivet nuts need, and it
stays when you change the size. The rivet nuts themselves are in MitCad's
component library under *General fasteners › Rivet nuts*, with a flat or
a reduced head, in steel or aluminum, one row per size and wall range
(*Grip*): insert one with its mount frame *seat* into the hole, and the
screw into its frame *screw*.

**User presets.** The *User Preset* row at the top of the Hole panel
keeps the settings you use often under a name of your own, on this
computer, for every design. Set up the panel (for example a Heat-Set
Insert M3 with a Coarse fit and a flat drill point) and click the
**Save Preset…** button (the disk) under *User Preset*; give the preset a
name; the list shows it under that name exactly as you typed it, in
every interface language. Choosing a preset in *User Preset* later, in this or another
design, fills the panel with its hole type, sizes and values; where the
hole goes and the bodies it cuts stay as you picked them, and nothing is
made until you click OK. With a preset chosen, **Rename Preset…** (the
pencil) renames it and **Delete Preset** (the bin) deletes it. A preset
keeps its lengths as lengths, so a preset saved in a design in
millimeters fills a design in inches with the same lengths in inches. A
hole made from a preset keeps its own values: renaming, changing or
deleting the preset does not change it.

A round hole printed lying on its side has a roof with nothing under
it: the roof sags, and the hole comes out out of round and too small.
The Hole panel offers *Print Shape* for such holes, whether or not a
body of the design has a print bed face (**Set as Print Bed Face**):

| Print Shape | The hole's top |
|---|---|
| Round | round, as drawn |
| Teardrop | two sides at 45° that meet at a point, which print without support |
| Flat Roof | the teardrop's sides cut short by a flat roof that bridges the hole, *Roof Sag* above the circle |

The roof points away from the print bed face; without one, the design's
−Z is down and the roof points to +Z, as the field's tooltip says. To
print the body another way, right-click the face it lies on and choose
**Set as Print Bed Face**. Holes whose axis is not parallel to the bed
stay round. The
lower part of the hole keeps its circle, and the hole keeps its
diameter in drawings and callouts: only the solid gets the roof. A new
flat roof's *Roof Sag* suggests the printed fit `hole_roof_sag` (0.4 mm,
see [Tuning printed fits](outputs.md#tuning-printed-fits)), which you tune to how
far your printer's bridges sag. A counterbore lying on its side gets a
roof of its own. Print shapes do not go with a press fit, a taper or a
modeled or tapered thread: the panel does not offer *Print Shape* for
them. Changing the print bed face turns the roofs with it.

### Cell Grid

**Cell Grid** (Solid › Create, after Hole) fills closed profiles of a
sketch with cells of one shape and cuts them from bodies in one step:
vents, speaker grilles, honeycomb lightening. Draw the field's outline in
a sketch on the face; a loop inside it (a circle around a screw boss, a
label's box) stays solid, and a loop inside that is filled again.

- *Profiles*: the field, profiles of one sketch. Several outlines and
  loops inside them can be picked together.
- *Keep-Out Profiles*: areas kept clear as you drew them, such as a
  label area or an opening that crosses the field's edge. Pick them in
  the field's sketch or in another sketch in the same plane. One Cell
  Grid then fills the whole plate, so you need no second feature for the
  areas to keep clear.
- *Shape*: Hexagon, Square, Triangle, Circle or Polygon (with *Sides*,
  3 to 64). Circles and polygons lie in *Rows* that are Staggered (as
  hexagons stack) or Square.
- *Size* is a cell's inscribed diameter (across the flats of a hexagon),
  *Web* the wall between neighboring cells.
- *Extent*: a *Depth*, or Through All. *Direction*: One Side (into the
  face the sketch lies on; *Flip* cuts along the sketch's normal instead)
  or Symmetric (the depth to each side).
- *Angle* turns the grid, and *Anchor* (a point, a vertex or a sketch
  point; the sketch's origin when empty) is where a cell's center sits.
  Two grids with the same anchor, angle, size and web line up, also on
  two parts.
- *Edge Cells* says what happens where an edge crosses a cell: Whole
  leaves such cells out, Snapped cuts them along their own lines into
  halves and corner pieces that fit, Trimmed cuts them off at the edge.
  *Keep-Out Edge Cells* does the same at the edges of the keep-out
  profiles and of the loops inside the field. As Edge Cells, the
  default, follows *Edge Cells*. For example, choose Snapped for the
  plate's outline and Whole for the keep-outs.
  *Margin* keeps whole and snapped cells that far from every edge that
  does not trim.
- *Bodies*: the bodies to cut; when empty, every body the cells reach.

The panel's message gives the number of cells and their open area as
you change the values. One grid cuts at most 1000 cells, so a plate of
about 700 hexagons is one feature. When the panel says there are more,
make the cells larger or the field smaller. Each
cell keeps its name when the plate or the field changes, so a fillet on a
cell's edge stays.

### Thread

**Thread** makes a thread that is cosmetic or modeled. The options
below apply to it.

The first cylindrical face suggests the size, whether you select it
before Thread (for example from the view's context menu) or pick it in
the panel. A shaft gets the ISO metric size nearest to its diameter, at
its coarse pitch: a 60 mm shaft gets M60x5.5. A hole gets the size whose
tap drill it is: a 5 mm hole gets M6x1. A size without a coarse pitch,
such as M65 or M135, is suggested only when it fits the face and the
nearest other size does not. The class stays when it is one
of the face's side, else it becomes 6g on a shaft and 6H in a hole. When
the size in the panel already fits the face, it stays. Once the faces
are known, *Class* offers only the classes of their side, and a new size
or designation keeps the class on that side. So does *Designation* for the
ISO taper pipe threads, whose name tells the side: *R* on a shaft, *Rc* in
a hole.

The face suggests nothing once you have chosen the size: after you
change *Size*, *Designation* or *Class* (or a custom thread's *Major
Diameter*), picking a face keeps your choice, and the panel warns if the
face does not fit it. When you edit a thread, picking its face again
keeps the thread's size.

Choosing another *Thread Type*, here or in a tapped **Hole**, starts at
*Size* 1/4, for example 1/4-20 UNC, 1/4-18 NPT or Rp 1/4. A type without
a 1/4 size starts at its first one, such as Tr8 of the trapezoidal
threads. **ISO Metric profile** starts at M10 in Thread and at M6 in a
hole. **ISO Taper Pipe Threads (R, Rc)** starts at Rc 1/4 in a hole and
at R 1/4 on a shaft.

When you thread several holes of the same size one after the other, the
next Thread starts from the settings of your last thread. If the first
cylindrical face has the same diameter (within 0.001 mm) and the same
side (hole or shaft) as the last thread you made with OK, all of that
thread's settings come back: the type, size, class, direction,
*Modeled*, starts, *Tapered*, rounded crests and roots, clearances,
*Full Length*, length, offset,
location, end chamfers and fade. A setting that you change before you pick
the face keeps your value. On a face of another size, Thread suggests
the size as before, and the other settings start from their defaults.
Editing a thread and Cancel do not change what is kept. MitCad keeps
these settings on this computer, not in the design.

*Thread Location* selects the end from which the thread is measured.
**High End** is the end to which the axis of the cylinder points. It is
the default. **Low End** is the opposite end. If the preview shows a
chamfer at the wrong end, select the other one. *Thread Location* does
two things:

- It is the start for *Ends*, *Undercut Ends* and *Fade Ends*. This is
  also so with *Full Length* on. For example, to chamfer only one end of a
  shaft, check *Chamfer Ends*, set *Ends* to **Start** and select the end
  with *Thread Location*. Do the same in the hole that the shaft goes into.
- With *Full Length* off, *Offset* and *Length* are measured from that
  end. On a face 30 mm long, a *Length* of 10 mm and an *Offset* of 2 mm
  give a thread from 2 mm to 12 mm from the low end with **Low End**, and
  from 18 mm to 28 mm from the low end with **High End**.

*Thread Location* does not change the hand of the thread, which is
*Direction*.

*Thread Type* **ANSI Taper Pipe Threads (NPT)** has the sizes 1/16 to 12
of ASME B1.20.1 and its large sizes 14, 16, 18, 20 and 24, which threaded
flanges use. The standard calls these 14 OD to 24 OD, because they are
named by the pipe's outside diameter in inches: *Size* 14 is 14-8 NPT, on
a pipe 14 in (355.6 mm) across.

A taper pipe thread (*Thread Type* NPT, or ISO Taper Pipe Threads with
*R* sizes for shafts and *Rc* sizes for holes) is *Tapered* by default:
1:16 on the diameter. It starts at the free end of the face: the mouth
of a hole, or the end of a shaft. If both ends or neither is free, it
starts at the end that *Thread Location* names. Its size sets the
diameters there. From there they shrink into a hole and grow along a
shaft. Even a cosmetic tapered thread changes the geometry: it tapers
the bore, or the shaft's end, to the thread's cone. Its rings in the view
lie on that cone, where a modeled thread would be, and so do those of
its mirrored and patterned copies. A drawing view draws its lines over
the cone, from the end where it starts. MitCad can model
tapered NPT and ISO 7-1 threads. Tapered threads
have no end chamfers, so the panel does not offer *Chamfer Ends*. A
thread saved by an earlier version stays as it was, straight, until you
check *Tapered*.

If you **Scale** the body after the thread, by at most 5 % smaller or
larger, the thread keeps its size: a body made 2 % larger for a plastic that
shrinks still has its M6. After any other scale it has the size that a
pattern's scaled copy has: an M6 at 150 % is an M9. Callouts,
**Thread Milling** on the CNC tab, a setup's **Make Hole Operations…**,
**Interference** and the parts you place in the hole all go by that size. A
hole that a scale leaves oval has no thread.

*Thread Type* **ISO Metric profile** lists the pitches of the ISO 261
general purpose series for each *Size*, up to 300 mm. The sizes 58, 62,
65, 70, 75, 78, 82, 135, 145 and the other in-between ones up to 295 have
no coarse pitch in the standard. Bearing lock nuts use many of them, for
example M65x2, M75x2 and M155x3. From 125 mm up, the 8 mm
pitch, for example M200x8, is the last *Designation* of its *Size*. Some
sizes also list the fine
pitches that lens mounts, camera adapters and filter threads use, after
the ISO 261 ones: M42x1 and M42x0.75 at *Size* 42, and M48x0.75,
M50x0.75, M52x0.75 and M55x0.75. *Size* 36 also lists M36x1, a large
diameter at a fine pitch. Many sizes also list the finer pitches that
ISO 261 allows where its own are not fine enough: 0.5 mm up to M22,
0.75 mm up to M33, 1 mm up to M76, 1.5 mm up to M150 and 2 mm up to
M200, for example M10x0.5, M12x0.5, M50x1 and M160x2. They all have
the same 60-degree basic profile and the same classes as the other ISO
metric sizes, in
**Thread** and in a tapped **Hole**. The classes are labels: MitCad
checks no tolerance or fit, so check the mating part's drawing for
those. A suggested size is still the coarse pitch, the first
*Designation* of its *Size*. For a diameter and pitch that the list does
not have, use **Custom**; the *Designation* tooltip says so too.

*Thread Type* **Custom** makes a thread of your own size, for example a
longer pitch than any standard has for a 3D-printed part, or a large
diameter at a fine pitch that the ISO metric list does not have, such as
36 mm at 0.75 mm or 100 mm at 1 mm. Type its *Major Diameter* and
*Pitch*; a shaft you pick fills in its diameter. Check *Modeled* to cut
the thread into the face. Both can be expressions, so the thread
follows your parameters. It is cosmetic or modeled like a standard
size, with the same clearances and end chamfers. The pitch must leave
the thread a core, unless you give the profile's diameters yourself.

A modeled custom thread shows **Profile diameters**, the diameters that
the thread is cut to. They are apart from *Major Diameter* and *Pitch*,
which are the thread's size:

- *Profile Size* **From Thread Size** calculates them from the size and
  follows it. This is the default.
- **Custom** shows *Profile Major Diameter*, *Pitch Diameter* and *Minor
  Diameter*, each a number or an expression. They start at the calculated
  values. Where the pitch leaves the calculated profile no core, type
  *Pitch Diameter* and *Minor Diameter* yourself.

For example, one turn of a thread with a 30 mm pitch on a rod 20 mm across
and 30 mm long can have a profile major diameter of 20 mm, a pitch
diameter of 15 mm and a minor diameter of 10 mm. The diameters must grow
from the minor to the pitch to the major one, and the flanks must reach
both ends of the profile before they meet. *Pitch* is the distance along
the axis from one tooth to the next; *Pitch Diameter* is the diameter
where the teeth and the gaps between them are equally wide.

*Based On* chooses the standard whose profile a custom thread takes:
**ISO Metric profile** (the default, the 60-degree profile as before),
**ANSI Unified Screw Threads**, **British Standard Whitworth** (the
55-degree profile; a modeled one offers *Rounded Crests and Roots* in
Thread, off by default, as a Whitworth size does) or **ISO Metric
Trapezoidal Threads** (the 30-degree profile with the standard's
clearance at the roots). The thread is always made from its *Major
Diameter* and *Pitch*: for example the RMS thread of microscope
objectives, 0.8 in at 36 threads per inch, is a custom Whitworth thread
of 20.32 mm and 25.4/36 mm.

*Designation* names the size, for example `M10x0.5`, `1-32 UN` or `RMS
0.8 in - 36`, without the class, the hand or the starts, which are set
apart. It is only a name: MitCad never reads a size from it, so a
custom thread named `M10x1` with a pitch of 0.5 mm is cut at 0.5 mm.
Spaces at its ends are removed; it is one line of at most 128
characters. *Suggest* (Use Suggested Designation) fills it in once from
the values on the ISO metric (`M10x0.5`) and the trapezoidal (`Tr12x3`)
basis; it does not follow later changes. Left empty, the thread is
named by its values, `10x0.5`, as before.

*Class* is optional: one of the basis's classes for the face's side
(6g or 6H, 2A or 2B), a label like a standard size's. A hole callout
writes the designation, then the class, `LH` and the starts:
`M10x0.5 - 6H LH`; without a designation `10x0.5 - 6H`. Custom threads
made by an earlier version keep the ISO metric profile, no designation
and no class, and look and read as before. A tapped hole takes the same
basis, designation and class; its bore is the basis's basic minor
diameter.

A modeled custom thread can have several *Starts*, as threaded rods and
jar lids do. The grooves are evenly spaced round the axis, a pitch
apart, and each one rises by the lead, the starts times the pitch, in a
turn. A two-start thread of pitch 1.5 mm advances 3 mm a turn. A
trapezoidal size with a lead, such as `Tr10x4(P2)`, has its starts in
its designation (2 here) and is modeled with them.

**Thread sizes of your own.** **Tools › Libraries › Thread Library…**
keeps thread sizes of your own in *My library* (on this computer) and
*This project* (in the project's folder), in lists. A size has a basis
(ISO Metric, Unified, Whitworth or trapezoidal), a designation, a major
diameter in mm or inches and a pitch in mm, inches or threads per inch.
The Thread and Hole panels offer these sizes under the standard of their
basis without Custom: *Size* gets the diameters the built-in table lacks
(an RMS objective thread's 0.8 in under Whitworth), and *Designation*
lists the library's sizes after the built-in ones, marked with their
place (and their list when a designation appears twice). A chosen size
is copied into the design as a named custom thread with where it came
from: the design never reads the library again, so it opens the same on
a computer without it. Editing the thread shows the saved designation,
values and origin; a new pitch, diameter, basis or designation detaches
it from the library (the panel says so; Undo takes it back), while the
class, the hand, the starts or the same values in other units do not.
*Save as Size…* under a custom thread keeps its values in a library. A
tapped hole of a library size is bored at the size's basic minor
diameter, as for a built-in straight thread, so the Hole panel has no
*Diameter* (tap drill) to fill in: that field shows only for a tapered
pipe thread, and a library size is always straight.

In the Thread Library window, *New List*, *New Size*, *Duplicate* (also
of a straight, single-start built-in size, such as M10x1), *Edit*,
*Delete* and *Copy to Other Place* change the lists; a change of a size's
values raises its version. *Export List…* writes a list to a file and
*Import List…* reads one into My library or This project, the whole file
checked first: sizes whose id the place has with other values are kept,
replaced (with a newer version) or kept both, by one choice for the file.
*Show Folder* opens the place's folder of thread lists; a list copied
there by hand is read on *Refresh*. A list that cannot be read is listed
with its file and record and adds no sizes; the others load. When a
library size used by the design has a newer version, the window lists
the threads: *Update* or *Update All* takes it (as one undo step, and
only when every chosen thread can take it), *Keep These* keeps the
design's values and does not offer that version again. A size whose id
and version were seen with other values is marked conflicting and cannot
be chosen until its id or version is corrected.

*Thread Type* **ISO Metric Trapezoidal Threads** has the sizes Tr8 to
Tr300 of ISO 2904, each with its preferred pitch first, for example
Tr100x12, Tr100x4 and Tr100x20. It also has the threads of large bearing
lock nuts and sleeves: Tr210x4 to Tr300x4, last in their sizes, and
Tr320x5 to Tr500x5.

Trapezoidal threads (ISO 2904, the lead screws of linear drives) can be
modeled. MitCad cuts the 30-degree profile of ISO 2901 with its flat
crests and roots, and the standard's clearance at the roots: the
screw's root is a little deeper than the nut's crest, and the nut's root
a little wider than the screw's crest, so the two clear each other.

Every *Thread Type* can be modeled. ISO metric, Unified, NPT, tyre
valve, forming screw and custom threads have the 60-degree profile.
Whitworth threads (BSW, BSF and the G pipe threads) and ISO 7-1
pipe threads (*R*, *Rc*, *Rp*) have the 55-degree profile. Their crests and
roots are flat, a sixth of the pitch wide. The standard rounds them,
but the flat profile still fits standard nuts, bolts and pipe fittings.
A modeled NPT, *R* or *Rc* thread must be *Tapered*.

*Thread Type* **ISO Parallel Pipe Threads (Rp)** has the parallel inside
threads of ISO 7-1, *Rp 1/16* to *Rp 6*, for **Thread** on a hole's wall
and for a tapped **Hole**. Use *Rp* for a socket or a fitting with a
parallel thread, as threaded pipe fittings of EN 10242 have, and *Rc*
where the inside thread itself has to taper; the outside thread *R* fits
both. An *Rp* thread is for holes only, so Thread does not offer it once
you pick a shaft: use *R* there. In a drawing, a hole callout writes it
as `Rp 1/2`.

The G pipe threads are the sizes of ISO 228-1, with G 1 3/8, G 3 1/4
and G 3 3/4 of the older British Standard Pipe series. G 2 3/8 is also
offered, although no standard defines it: its 11 threads per inch and
its largest minor diameter (67.080 mm) come from a pipe fitting
supplier's chart, and its other diameters follow from them by the
standard's profile (major diameter 69.397 mm).

A straight Whitworth thread of one start can also have the standard's
rounded crests and roots: check *Rounded Crests and Roots*, which the
panel shows with *Modeled* for a Whitworth size only. A rounded thread
takes no *Extra clearance*: while the box is checked, the clearance
fields are hidden and the thread has none. Clear the box to get them
back with their values. A
design imported from a `.f3d` file gets rounded crests and roots on its
modeled Whitworth threads, because the file's bodies have them. When you
edit such a thread, the box is checked and the thread stays rounded
unless you clear it.

A modeled thread runs out as a tap or a die does. Where its face ends
in a cone that opens away from the thread, such as a countersink above
a tapped hole or a chamfer at a shaft's end, the grooves go on into the
cone by a pitch and fade out of it. No flat, unthreaded ring is left at
the cone's root. A floor, a shoulder, or a hole or shaft that goes on
stops the thread flat at the end. Where a relief groove (an undercut)
lies between the thread and a floor or a shoulder, the grooves run out
into the relief and end just short of the floor or the shoulder, which
stays whole, also when the relief is narrower than a pitch.

*Chamfer Ends* cuts a cone at the free ends through which the thread
runs out. Examples are the tip of a shaft and the mouth of a hole. Thus
the first turn starts on the cone, without a knife edge. MitCad
chamfers an external thread to below its minor diameter. It
countersinks an internal thread past its major diameter. Ends against
more material get no chamfer, and neither does an end that runs out
into a cone: that cone is its chamfer already. *Ends* selects both
ends, the start or the end. The start is the end that *Thread Location*
names. By default it is the high end.

When a modeled thread is shorter than its face, an end inside the face
with *Chamfer Ends* gets a run-out instead. The grooves go on past the
end inside a cone at the chamfer's angle. In a hole the cone narrows
from the major diameter to the hole's diameter; on a shaft it widens
from the minor diameter to the shaft's diameter. So the grooves fade
out of the face, without a flat wall. Without a chamfer there, the
thread ends flat.

A modeled thread that is shorter than its face can also *Fade Out* at
an end inside the face, over a length you choose. Past that end the
grooves taper out to the face, from their full depth to nothing, over
the *Fade Length* along the axis. *Fade Ends* selects the end (the
default), the start or both, as *Ends* does for the chamfers. *Fade
Size* **From Pitch** makes the fade 2.5 pitches long and follows the
size; **Custom** takes a length of your own. A fade takes the place of
the chamfer's run-out at its end. The face must go on at least the
fade's length past the thread; a thread that reaches the end of its
face cannot fade out there. Tapered threads do not fade out. Threads
saved by an earlier version have no fade.

A thread can have an *Undercut*: a groove at its end, before a shoulder,
so that a die can cut full threads up to there. On a shaft the groove
is the one form of ISO 4755 (thread undercuts for external metric
threads). Its dimensions come from the copy of the standard's table in
the Indian Standard IS 1369 Part 2:1993, which is freely available from
Public.Resource.Org. In a hole, **Normal** and **Short** are the forms
for blind tapped holes (see Hole). With *Undercut Size* **From Thread
Size**, the groove's width, bottom diameter and corner radius come from
the table's row for the thread's pitch, and they follow the size. For
M6x1 the groove is 3 mm wide and 4.4 mm across, with a 0.6 mm radius.
Its transition on the thread's side is at 30 degrees to the axis. With
**Custom**, *Undercut Width*, *Undercut Diameter*, *Undercut Radius*
and *Undercut Angle* start at those values, and values you change are
kept when you change the size. *Undercut Ends* selects the end (the
default), the start or both. If the thread runs to the end of its face,
for example up to a screw's head, the groove takes the last part of the
face there. If the thread ends inside the face, the groove lies just
past the thread's end, and the face must go on at least the groove's
width. A groove that does not fit is refused with a message that says
why. The groove is cut into the body whether the thread is modeled or
cosmetic, so drawings show it. The cosmetic thread and the thread in
drawings end where the groove begins. It is only for metric threads. An
end cannot have both a fade and an undercut.

A modeled thread's grooves flow into the undercut, as a die cuts them.
If the thread ends inside the face, the grooves go on past its end into
the groove's sloped side and fade out where that side reaches the
thread's root, so no flat wall is left at the thread's end. The grooves
never cut into the groove's rounded corner. If the thread runs up to a
shoulder or a hole's floor, they stop before the corner, so the corner
and the shoulder or floor stay whole. An undercut in a design saved by
an earlier version keeps the grooves as they were cut, also when you
edit the thread.

A modeled thread in a design saved by an earlier version keeps the flat
ends it had, so that chamfers and fillets on its ends stay as they
were, and an imported thread can have flat ends where the program it
comes from made them so. Editing such a thread keeps them. To give it
the run-outs, clear *Modeled* and click OK, then edit the thread again
and check *Modeled*. The modeled thread of a tapped hole keeps its flat
lip under a countersink until you edit the hole.
Earlier versions cannot open a design saved with this version that has
a modeled thread.

An edit keeps what the thread was saved with, also what the panel does
not show: the profile diameters that an imported thread or its tolerance
class has, its rotation about the axis, and the diameters where a taper
pipe thread starts. When a change cannot go with them, for example
another *Designation* or a cleared *Modeled*, OK is off and the panel
says why. Take the change back to keep the values, or click **Clear
Profile Diameters**, **Clear Rotation** or **Clear Diameters and
Rotation** to go on without them.

The size of the chamfer comes from the thread size. The cone is at 45
degrees to the axis. It goes a tenth of a pitch inside the minor
diameter of a shaft, or a tenth of a pitch outside the major diameter
of a hole. This size obeys a change of the thread size. Or you give the
size as an angle and a diameter.

The *Extra clearance* of a modeled thread makes it fit looser. Its
size, its class and its pitch stay. There are two clearances:

- *Radial clearance* is per side, along the radius. It moves the whole
  profile away from the material. Thus it enlarges an internal thread
  and shrinks an external one. It is not a diameter: 0.2 mm changes each
  diameter by 0.4 mm.
- *Flank clearance* is on each flank. MitCad measures it perpendicular
  to the flank, not along the axis, and it is not a scale factor. MitCad
  applies it after the radial clearance. It thins the teeth of an
  external thread or widens the groove of an internal thread. The pitch
  and the flank angle stay.

A fine pitch has small teeth, so it takes less flank clearance. The
crest must stay at least a fiftieth of the pitch wide. An internal M6x1
takes at most 0.0996 mm, an external M6x1 at most 0.0455 mm. A
trapezoidal thread's steeper flanks leave wider crests: an external
Tr10x2 takes up to 0.334 mm. The panel's
default, the parameter `thread_flank_clearance` (0.1 mm), is a fit for
your printer and serves threads of every size: where a thread's pitch is
too fine for it, MitCad uses the largest flank clearance that the thread
takes, and the parameter keeps its value. A number that you type is
used as it is. If it is too large, the thread fails, and the message
says the largest value that fits.

Clearances on both mating bodies add up. MitCad does not change the
other body.

MitCad makes the thread even when it does not suit its face, and the
panel's message (and the thread's warning in the timeline) says what
happened:

- The size is far from the face. A shaft should be about as wide as the
  thread's major diameter, and a hole about as wide as its minor
  diameter, within the class's tolerance and 0.5 mm. For
  example, "M80x2 (Ø80 mm) on face F45:side(c21) (Ø87.1 mm): the face's
  diameter is 7.1 mm larger than the thread's major diameter". Pick a
  size near the face, or change the face.
- A modeled thread cut through the wall behind its face. A thread cuts
  from the face down to its root. If the material behind the face is
  thinner than that, for example a ring whose bore lies inside the
  thread's root, the thread takes the wall with it, and the threaded
  part of the ring is gone: "… the thread cut through the 3.5 mm wall
  behind the face". A hole's wall to the outside is checked the same
  way.

When you mirror or pattern a cosmetic thread together with the feature
that makes its face, or mirror or pattern the body after the thread,
each copy of the face has the thread too, drawn where the copy is. The
same applies to these copies made after the thread:

- a body that **Move/Copy** copies with **Create Copy** checked
- a derived body: a copy of another component's body that follows it
- the bodies of a mirrored component, which **Mirror** of Components
  makes (Bracket Mirrored)

A copy of such a copy has the thread too. Each copy's thread has the
same size, class, direction, length and offset as the original, measured
from the copy's own end. Change the thread and every copy follows.

When you join the threaded body to another one with **Combine**, the joined
body has the thread. A cosmetic thread is then as long as what the join left
of its face: the part that the other body closes has none. With *Full
Length* off the thread stays where it was, also on a copy of the body. The
same applies when an **Extrude** joins material over the end of the face or
cuts a piece off it. A tapered pipe thread is as long as what is left of its
cone, with *Full Length* on or off; its diameters are those where it starts
now.

A copy of the face made without the thread is a plain cylinder: the boss
mirrored on its own, or the body mirrored, copied or derived before the
thread. If you put a Thread on a copy, the copy has that thread only,
and so have the copies that you make of it afterwards.

#### Threads modeled in an imported part

A part imported from a supplier's STEP file often has its threads
modeled as real grooves: a drawing view then draws every groove instead
of the thread symbol. Right-click the imported body in the Browser and
choose **Recognize Threads…**. MitCad finds the threads modeled in the
body, measures each one (its axis, length, pitch, diameters, flank angle
and whether it is in a hole or on a shaft) and matches it to a size of
the thread table:

- A thread with one size that fits is listed with that size (M6x1
  internal thread, 9.8 mm long) and starts checked. Lengths are written
  in the design's length unit (0.3858 in in a design in inches); the
  size keeps its own name.
- A thread that several sizes fit about as well (a quarter inch, 20
  threads per inch, whose flanks could not be measured) says so: choose
  its size in the **Size** list.
- A thread that no size fits, or that cannot be converted as it is (less
  than one full turn modeled, not all the way round, tapering), says
  why and cannot be checked.

The current row's faces are selected in the view, so you see which
grooves it is. **Convert** turns the checked threads into cosmetic
threads in one step: each thread's grooves are replaced by the plain
hole (at the size's minor diameter) or shaft (at its major diameter), a
Thread Conversion feature in the timeline, and a cosmetic Thread of the
size goes on that face. A cross hole the thread runs into, a chamfer it
starts from and every other face stay as they were. Where the bore or
shaft runs on, plain, past the thread, that plain stretch is not part of
the thread, however short: only the grooved part is replaced, and the
cosmetic thread covers the thread's own length, not the plain stretch.
With Thread Symbols
on, the drawing views then draw the thread by the convention. Undo, or
delete the two features, to have the grooves back: the imported body
itself is never changed. **Cancel** changes nothing. When the grooves
cannot be replaced safely, nothing is converted and the message says
why. A component placed several times is converted once, for every
placement.

Plain bores and annular grooves (rings without a helix) are not threads
and are not listed.

### Patterns

The pattern commands are Rectangular Pattern, Circular Pattern, Pattern
on Path, Pattern at Points (Solid tab, Create › Pattern) and Mirror
(Create, after the Pattern submenu).

All of them repeat **Bodies**, **Features**, **Faces** (not Pattern at
Points) or **Components**. Pattern Type **Faces** copies the faces of a
pocket or a boss: select all the walls and the floor of a cut, or the
sides and the top of a raised part, which the body's faces around them
close. A cut along the edge between two faces is closed by those two
faces as the body had them, also where they are tangent to each other,
such as a flat face and a rounding or a swept face. Faces of the body's
outside bound no pocket and no boss, and neither do faces whose
surrounding faces cannot be extended to meet over them; the pattern then
fails and its message says so. To copy such a
part of a body's shape, use Pattern Type Features with the features that
made it, or Pattern Type Bodies (Mirror and the patterns join the
copies with Operation Join). With Pattern Type Components, select placed
components in the Browser or by a body they place; each copy is then
another occurrence of the same component, not a copy of its bodies, so
that a change of the component changes every copy. The copies are
placed in the active component.
So the component you copy cannot be the active component, or one that
contains it: a copy cannot sit inside what it copies. The panel then
says so and OK stays off; choose Activate Component on the parent
component (or the root), then run the pattern or mirror again. This
holds for Rectangular, Circular and Path Pattern, Mirror and Pattern at
Points.
Directions, axes, paths and mirror planes can be picked on other
components: for example, a pattern of brackets along an edge of a rail
placed elsewhere in the assembly. The copies follow when that component
moves or turns. A path on another component must be lines and arcs of
one of its sketches. Copies of components keep their identity when you
change the quantities, suppress an instance, save and reopen: what you
attach to a copy stays attached to the same copy. If a component that
the pattern repeats, or an object that it uses, is no longer in the
design, the pattern fails and its message says so, and the copies are
gone until you repair the pattern. Copies of components are not scaled
or joined.

**Release from Pattern.** Right-click a copy that a pattern of
components made, in the Browser, and choose **Release from Pattern**.
The copy stays where it is, but it is now an ordinary placement of the
component: you can move it, joint it, delete it, make it unique or move
it into another component. The pattern no longer makes that copy, also
when you change its quantities or spacing later, and the copy stays
where you put it. This works for Rectangular Pattern, Circular Pattern,
Pattern on Path, Mirror and Pattern at Points. It is one undo step:
**Undo** gives the copy back to the pattern. A joint can also move a
copy that the pattern still makes, because the joint comes after the
pattern in the timeline; release the copy when it must stay apart from
the pattern for good, or to delete it.

**Increments, Boundary and Overrides.** Rectangular Pattern, Circular
Pattern and Pattern on Path can change their copies step by step, in
the Increments section at the end of the panel, one set per direction.
**Distance Step** (with Distance Type Spacing; Circular Pattern's
**Angle Step**) is added to the spacing at each step after the first:
with Spacing 50 mm and Distance Step -2.5 mm the gaps are 50, 47.5 and
45 mm. **Size per Step (%)** makes each copy that share of the size of
the one before it: 90 gives 100, 90, 81 and 72.9 %, 120 gives 100, 120,
144 and 172.8 %; 100 keeps every copy the same, and 0 or less makes no
copy (the pattern says so). A pattern of features scales each copy about
where the feature starts on its face, so a smaller hole or cut still
opens the face and a smaller boss still stands on it; a hole's copy
keeps its depth (a hole through the plate stays through) and only its
diameters change. A tapped hole's copy takes the thread size of the
same series at or below its scaled size (M10 at 90 % becomes M9), and
is left out, with a message, where no size is that small. A Thread picked
with the hole or shaft it is on is cut at that size too; where no size is
that small, the copy stays without the thread and the pattern says so. A press fit
keeps its interference, and a nut pocket keeps its depth while its
width across the flats changes. A copy of a cut that would lie wholly inside the body
is left out, and the pattern says so. Both fields take any number or expression,
of either sign. Rectangular Pattern's **Scale Across the Pattern Only**
(shown with a Direction 2) makes the Size per Step change the copies
only in the plane of Directions 1 and 2: each copy keeps its depth or
height, so a graded field of holes cut 3 mm deep through a 3 mm plate
(a speaker grille, a perforated panel) stays through at every size,
whatever the cut's extent. **Parameter Steps** (Pattern Type Features) build each
copy with a parameter changed by its step: a diameter 3 mm smaller per
copy, a height 5 mm taller along Direction 2. A copy whose stepped size
would reach zero is left out, and the pattern names it. When the stepped
parameter places the feature itself, set **Spacing** to 0 (Circular
Pattern: **Total Angle** 0) and leave the Distance Step (Angle Step) at
0: each copy then lies exactly where its stepped value puts it. A slot
12 mm from the plate's left edge, its lower end held on an arc of the
sketch, with its distance stepped +10 mm and Spacing 0, gives slots at
12, 22, 32 … mm whose lower ends follow the arc; a Spacing of 3 mm would
move each copy a further 3 mm per step. Where a curve of the sketch cuts
the profile in two and both pieces are picked, every copy keeps both,
also where the curve crosses the profile the other way. A Pipe along a
sketch's curves is built again along each copy's solved curves, so
parallel arches whose feet the sketch holds on a base circle change span
copy by copy. Rectangular
Pattern's **Boundary**, a planar face or a sketch profile, keeps only the
copies whose place lies inside it, such as a grid of pegs inside a tray
with rounded corners; the view shows no dot where it leaves a copy out.
A pattern or mirror of such a pattern repeats the copies it made, each
with its own sizes, and none it left out. **Overrides** place single copies by hand: Add
Override, click the copy's dot in the view, and give it its own Offset
and Angle; it keeps them when the quantities or the increments change,
and takes no increment.

**Patterns of components or spacing sets.** Identical copies of one
component are a pattern of components, in any design: a change of the
component changes every copy. Members that can differ from place to
place, such as studs cut to a slope or the last deck board ripped to
fit, are a spacing set on the BUILD tab instead: each member is a
component of its own. BUILD never makes patterns of components. To space
components evenly in a plain assembly, use a pattern of components with
Distance Type Extent over the length to fill.

**Patterns of surface features.** With Pattern Type Features, a pattern
or a mirror of a surface feature, such as a Surface Loft, makes each
copy a surface body of its own, with Compute Option Adjust and with
Identical. Copies that cross each other stay separate surfaces. If the
copies of a feature that makes a new body hold no material, the pattern
fails and its message says so; it never ends without copies and without
a word.

A Patch or a Boundary Surface picked as a feature is copied the same way
in Mirror, Rectangular, Circular and Path patterns, Pattern at Points and
Table Pattern: each copy repeats every surface body the feature made, so
a Patch of two sketch regions gives two surface bodies at each copy.
Adjust and Identical give the same copies of these. A Patch with
**Stitch** sews itself onto the body it fills, which a copy of the
feature cannot repeat: the command says so and points to Bodies. To copy
such a finished body, or any surface body as it is now, choose Bodies as
the type and select the body.

Rectangular Pattern, Circular Pattern and Pattern on Path of Components
have a **Placement**: **Directions**, **Axis** or **Path** (the
default) places the copies by the rows of the command, as for bodies.
**Follow Pattern** places them at the instances of a pattern that is
already in the design, for example a pattern of holes in a plate. This
is how you put a fastener set into every hole:

1. Place the bolt, the washers and the nut at the original hole of the
   hole pattern (the hole that the pattern copies).
2. Start Rectangular Pattern, set Pattern Type to Components and select
   the bolt, the washers and the nut.
3. Set Placement to Follow Pattern, and pick the hole pattern in the
   timeline, or click a face of one of its copied holes.

The set goes to every other hole of the pattern, at the same place
relative to its hole as the original set has relative to the original
hole. The hole pattern can be a Rectangular, Circular or Path Pattern
or a Pattern at Points, also of a component that is placed elsewhere in
the assembly. The sets follow the hole pattern: if you change its
spacing or quantity, the sets move, or sets are added or removed; a
suppressed hole loses its set; if you move or turn the plate, the sets
go with their holes (the original set moves as you place it, for
example with a joint to its hole). No set is put on the original set.
If you delete the hole pattern, the pattern of the sets fails, says so,
and leaves no copies.

**Rectangular Pattern** and **Pattern on Path** have a Distance Type
and a Direction Type:

- Distance Type Spacing: the length is the distance from one copy to
  the next. Distance Type Extent: the length is the distance from the
  first copy to the last. The length row shows Spacing or Extent.
- Direction Type One Direction: the copies go along the direction.
  Direction Type Symmetric: the copies go to the two sides of the
  original. Rectangular Pattern hides Flip for a symmetric direction.

Rectangular Pattern has up to three directions. Direction 2 makes rows
and columns. Direction 3 makes layers: pick a third axis, edge or sketch
line, and one pattern makes a 3D grid of copies. The rows of Direction 2
and Direction 3 show when you pick their direction. The number of copies
is the product of the three quantities (the original is included).

When you pick Direction 2, a **Layout** row shows. **Grid** (the
default) makes the rows and columns described above. **Two Sides** makes
two runs that both start at the original: the copies of Direction 1,
then the copies of Direction 2, each with its own Quantity and Spacing.
There are no copies between the two runs. Use it for copies that go one
way at one spacing and the other way at another: pick the same axis or
edge for both directions, turn on Flip 2, set Quantity to 3 and Spacing
to 25 mm, and set Quantity 2 to 3 and Spacing 2 to 30 mm. The copies are then 25 and 50 mm
to one side of the original and 30 and 60 mm to the other side. As a
grid, the same values also put copies at the sums of the two spacings
(5 mm from the original, for example), where they overlap. Each quantity
counts the original. With Two Sides, Direction Type and Direction 3 are
hidden: each run goes one way. The Suppressed numbers count the copies
of Direction 1 first, then those of Direction 2. Patterns that you made
before stay grids.

Rectangular Pattern has a third Distance Type, **To Object**: the copies
go up to an object, also when the design changes. Each direction then
shows three rows instead of its Spacing or Extent and Flip:

- **From**: a face, an edge or a point of the original, for example the
  side face of a boss. A face must be flat.
- **To Object**: the face, construction plane, edge, vertex, sketch point
  or construction point that the last copy reaches. A face or a plane
  must be at right angles to the direction. An edge counts by its middle
  (a circle or an arc by its center).
- **Offset** (0 mm by default): how far before the object the last copy
  stops. A negative offset goes past the object.

MitCad measures the distance along the direction from From to To Object
and spreads the Quantity evenly over it, so that the From of the last
copy lands on the object. For example, pattern a 10 mm boss from its side
face to the far side face of a 100 mm plate with Quantity 5: the last copy
is flush with the far side. If you make the plate 150 mm long, the copies
move to stay evenly spread up to the far side. With Direction Type
Symmetric, the outermost copies on both sides are at that distance (with
an even quantity, the side with one copy more reaches it). Direction 2
and Direction 3 have their own From, To Object and Offset. If the object
is no longer in the design, or a face is not at right angles to the
direction, the pattern fails and its message says which object it is.
Pattern on Path keeps Spacing and Extent.

To Object works for components too: set Pattern Type to Components, pick
From on the component that you repeat, and pick To Object on any
component of the assembly, for example a construction plane of a rail.
The copies are spaced again when the object or its component moves, when
you change the Quantity, and when the repeated component gets wider or
you replace it with another one.

**Compute Option Optimized** (Rectangular Pattern, Circular Pattern and
Pattern on Path of Features) leaves out a copy that does not fit. MitCad
copies each separate part of a cut or a boss on its own: an extrusion of
two slots is two parts. A copy of a part does not fit when it would leave
a face that the original part does not leave. For example, the original
slot goes through a 3 mm plate and leaves no floor, but its copy reaches
over the edge of a wall below the plate: there it would leave a floor on
top of the wall. MitCad leaves that copy out and keeps the copy of the
other slot at the same place. A copy also does not fit when it meets
other faces of the body than the original part does. For example, the
original slot meets only the top and bottom of the plate, but its copy
runs over the edge of the plate and also meets its side. A copy that only
overlaps another copy still fits. If no copy of a feature fits, the pattern leaves the body as
it is. With Identical and Adjust, every copy is made.

Circular Pattern has Symmetric. With Symmetric, the total angle is
centered on the original. A full turn does not change. When you edit a
pattern, its panel shows the options that the pattern has, also for an
imported pattern.

A Circular Pattern about the axis of a revolved body can put a copy
across the seam of the revolved face, the line where that face closes on
itself (where the profile was before it was revolved). For example, four
embosses with their roundings around a vase, one of them on the side of
the vase's profile. The copy across the seam builds as the others do,
with every Compute Option: MitCad moves the seam of that face to a place
that no copy and no other feature on the face reaches. Only the line
where the face closes moves, so the body keeps its shape and the names of
its faces.

Rectangular Pattern, Circular Pattern, Pattern on Path, Pattern at
Points and Table Pattern of Bodies have an **Operation**, as Mirror has.
**New Body** (the default) makes each copy a body of its own. **Join**
joins the copies to their original where they touch, so that sections
turned about an axis become one body: for example four quarters of a
part that meet face to face, or a row of copies along a direction that
each touch the next. The join is part of the pattern: when the Quantity,
the Spacing, the points or the table's rows change, the copies are one
body again without another Combine. A copy that does not touch the
original or another joined copy stays a body of its own. For a sheet metal body, Join makes
one sheet with one Flat Pattern; MitCad refuses the join when the copies
do not touch or overlap, and the panel says why. The Operation row is
shown only when the Pattern Type is Bodies.

A pattern of Features or Faces that you make with Rectangular Pattern,
Circular Pattern or Pattern on Path names each copy by its place in the
grid: its steps along the directions or around the axes. So what you
build on one copy stays on that copy when you change the quantities. For
example, cut a pocket into the copy in the third column of the second
row of a 3 × 2 grid of sockets, and then make the grid 4 × 3: the pocket
stays in the same socket. A pattern of an older design, or one that came
from an imported design, keeps the names of its copies when you edit it.

A Draft can be among the Features of a pattern or a mirror, with the
feature whose faces it drafts: a boss with drafted sides, mirrored,
gets drafted sides too. Each copy leans by the draft's angle about the
draft's plane or face moved to the copy, so a mirrored boss narrows away
from the face it stands on just as the original does. Change the draft's
angle and every copy follows. A Draft patterned without the feature that
makes its faces finds nothing to draft at the copies, and the pattern
says so.

**Pattern on Path** repeats its objects along a path. The path is a
sketch line, an arc or a circle, or lines and arcs of one sketch that
are joined end to end. MitCad goes along the path from the free end of
the first curve. A spline, an ellipse or another curve of a sketch is
not taken, and the status bar says so: to follow such a curve, use it in
a 3D sketch, or select a body edge that runs along it.

The path can also be edges of a body, for example the bottom outline
of a box: select the edges one by one, and MitCad joins them end to end,
open or closed. With **Tangent Chain** (on by default, as in Fillet) one
edge also brings the edges that continue it smoothly, so one click takes
the rounded outline of a box with rounded corners; the chain stops at a
sharp corner, where you select the next edge yourself. The pattern
follows the body when it changes. When an edge of the path is gone, the
pattern says so and shows where the edge was.

The original stays where it is. **Start Point** (0 at the start of the
path, 1 at its end) sets the point on the path that stands for the
original, and every copy is the original carried as that point moves
along the path: with Orientation **Path Direction** the copies also turn
as the path turns. A path of edges starts at the start of the first
edge you select, and runs the way that edge runs. The preview marks the
**Start Point** on the path with an arrow the way the copies go (Flip
turns it), the **End of run** at the last copy's place on the path, and
the path's **First bend** after the Start Point. If the End of run lies
before the First bend, the copies stand in a straight row beside the
path, as far from the path as the original is. Change Start Point,
Flip, Quantity or Spacing until the run reaches the bend. To start the
run at the original, select first the edge on which the original
stands, or set Start Point to the original's place on the path.

**Pattern at Points** repeats Features, Bodies or Components at sketch
points, construction points or vertices. To make the pattern:

1. Select the source objects.
2. Select the Target Points.

Every target receives one more copy with the orientation of the source.
The originals stay. The targets stay linked to their geometry. Thus, if
you move a point, MitCad updates its copy. Components stay occurrences of
the same definition. Features replay their operations. To repeat a hole
and its finishing features as one group, select them together. Then
MitCad repeats the group and does not copy the resulting body. For
Bodies and Features, first activate the component that owns the
sources. Use Components to repeat placed occurrences from other
components.

The preview marks the shared **Automatic anchor**. The anchor goes to
each target. The rules for the anchor are these:

- Components: the center of the bounding box of their origins
- A feature group that contains holes: the center of the bounding box
  of all hole placement points, on their start surface. Finishing
  features do not change it
- Other feature groups: the bounding box of their tools
- A group that contains only finishing features: the modified bodies
- Bodies: the bounding box of all selected bodies

These group rules do not depend on the order of selection. Under
**Additional options**, set Anchor to **Selected point** to select a
different anchor. Set Anchor to **Automatic** to go back to the rules. A
group keeps its relative positions. You cannot select a repeated target
reference twice. Coincident targets, and targets at the anchor, cause
an error. MitCad does not silently omit a copy. Edit the timeline
feature to change the sources, the targets or the anchor.

**Mirror** of Components places the mirror image of each selected
component. When the component's contents (its bodies and the bodies of
the components in it) are symmetric about one of its own planes through
their center, the image is one more occurrence of the same component,
turned about that plane: it is the exact mirror image on any mirror
plane. Lettering extruded from a sketch is symmetric about its middle
plane, so its mirrored copy reads as a Mirror of its Bodies would.

A component that is symmetric about none of its planes, such as a
left-hand bracket rounded on one side only, cannot be its own mirror
image. For it, the mirror makes a new component named after it with
"Mirrored" (Bracket Mirrored): the right-hand bracket. Its bodies are the
bodies of the selected component, mirrored, and the occurrence of the new
component stands where the mirror image is. Messages say which component
got a mirrored component, and the preview of the Mirror panel shows the
mirror image before you click OK. The new component's bodies follow the
selected component: when you change a fillet or a size of it, the mirror
image changes too. A component with components in it is mirrored as an
assembly: the new component holds a mirrored component of each of them,
where their mirror images are. When you move or turn a component inside
the selected component, its mirrored component moves to its new mirror
image too.

If you do not want the mirrored component, select its copy in the
browser (Bracket Mirrored:1) and delete it. The new component and its
features are deleted, and the copy is again a copy of the selected
component, turned as in earlier versions of MitCad: it is not the exact
mirror image. The mirrored component stays deleted when you recompute,
edit the mirror or open the design again, and Messages say why the copy
is turned. Undo brings the mirrored component back.

When the contents of the component change, the copy follows. The mirror
plane can be a plane of another component, as for the patterns. Undo of
the mirror removes the new component in the same step, and deleting the
mirror deletes it too. A Mirror of Components in a design that you saved
with an earlier version of MitCad keeps its copy where it was until you
edit the mirror: a copy turned about the component's origin, or a copy of
a component symmetric about none of its planes turned instead of
mirrored.

**Mirror** of Features has the Compute Option of the patterns. With
**Adjust** (the default), MitCad builds an extrusion again on the other
side of the mirror plane when its end depends on the bodies: To Next, up
to an object, or Through All. Thus the mirrored copy of a boss extruded
to the next face ends on the face on its own side, also when that face
is lower or higher than on the original's side. MitCad builds a rib or
a web again in the same way when it runs To Next or has Extend Ends:
the mirrored rib grows to its next faces on its own side, its thickness
on the side of the original's mirror image. **Identical** mirrors
the finished result of the feature: the copy has the same length as the
original. An extent up to an object keeps its object: if the copy must
end at the mirror image of that object, use Identical. A mirror
in a design that you saved with an earlier version of MitCad keeps its
result until you edit it. A pattern with **Adjust** of such a mirror
builds the mirrored extrusion again at each copy, so that each copy ends
on the faces at its own place.

To mirror across two or more planes, one after another, use
**Shift-click on OK** in Mirror. It adds the mirror as OK does and then
opens Mirror again: the Pattern Type, Operation and Compute Option as
you left them, Objects and Mirror Plane empty. Pick the original and the
copy that you just made, then the next plane. For example, a body
mirrored across the YZ plane and then, together with its copy, across
the XZ plane gives four bodies. Each mirror is a feature of its own with
one plane, which you can edit, and each is its own undo step. OK's
tooltip says so. Cancel in the next Mirror keeps the mirrors you already
added. Enter and a plain click on OK end the command; a disabled OK does
nothing. If the mirror cannot be added, the panel stays open with your
picks. When you edit a mirror, its OK only saves the edit.
