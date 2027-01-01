This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Sketches

This chapter tells how you draw sketch geometry, how you constrain and
dimension it, and how you select it in sketch mode.

### Sketch mode

**Create Sketch** with nothing selected waits for a plane. A banner at
the top of the view says so. The banner stays until you select a plane,
a planar face, or a cylindrical or conical face, or until you press Esc.
While **Create Sketch** waits, other actions also say so.

The view always shows the origin planes for the pick, also when the eye
of the Origin folder in the Browser is off. The eye does not change:
when the pick ends, the view shows the origin as the eye says. While
the pick lasts, the view draws the origin planes **XY**, **XZ** and
**YZ** over the bodies, see-through, so you can see them also when they
lie inside the model. A click inside the square of an origin plane
selects that plane, also where a face is in front of it. A click on a
face outside the squares selects the face, as always. The plane under
the pointer is marked before you click. You can also click **XY**,
**XZ** or **YZ** in the Origin folder of the Browser. Your construction
planes lie behind the bodies for the pick: where a face is in front of
such a plane, a click selects the face. To pick a face under the square
of an origin plane, or a construction plane behind a face, press over it
and hold still until the pick list opens, then click its row, for
example `Origin: XY`. The sketch starts there, also when the body is
transparent. When the pick ends, the view draws the origin planes as
before.

A sketch with tens of thousands of curves, for example an inserted
drawing, takes a moment to open for editing. A window shows the progress
meanwhile. **Cancel** or Esc in it leaves the design, the selection and
the view as they were.

When a sketch starts, and when you edit one, the view turns to look
straight at the sketch's plane with the sketch's y axis up. With
**Smooth view transitions** on (the Navigation page's Mouse and Trackpad
tab in **Tools › Preferences**; on by default) the view glides there
from the view you had, so you can see which way the sketch's axes lie
on a tilted face or in a component before you draw; the sketch
palette's **Look At** glides back the same way. A click, a wheel notch,
a key or a move of the 3D mouse during the glide ends it at once at the
sketch's view, and
then works there. With the setting off the view jumps to the sketch's
view. Finishing or canceling the sketch puts back the view you had.

To keep other parts of the design in view while you draw, turn off
**Look at the sketch plane when a sketch opens** on the Sketch page of
**Tools › Preferences** (on by default). A 2D sketch you create or edit
then opens in the view you had, without turning or moving it; the
sketch tools still draw on the sketch's plane, seen at an angle, and
finishing or canceling the sketch leaves the view as it was when the
sketch opened. When you see the plane almost edge-on (within 10°), the
view still turns to it so that you can draw on it. The sketch palette's
**Look At** turns to the plane whenever you want it.

While you edit a sketch, the view hides the squares of the origin planes
**XY**, **XZ** and **YZ** and of your construction planes, also the plane
the sketch lies on, so they do not clutter the drawing. The origin's
axes and point, construction axes and points, and coordinate systems
stay as their eyes say, and the sketch draws its own origin and axes as
always. The eyes do not change: when you finish or cancel the sketch,
the planes show again as their eyes say. A 3D sketch keeps the planes,
because you can click a construction plane in it. To keep the planes in
2D sketches too, turn off **Hide planes while sketching** in **Tools ›
Preferences › Sketch**.

While you create or edit a sketch, the pointer in the view is your
system's arrow, also while a sketch tool is active. Beside the arrow,
above and to the right of its tip, a small badge shows the active tool's
icon, and a second badge shows when **Construction (X)** is on for the
tool's new geometry. Where the tool snaps, the snap marker shows it. With
**High-contrast pointer** in **Tools › Preferences › Appearance**, the arrow
is the high-contrast one.

Two preferences in the **Pointer** section of **Tools › Preferences ›
Sketch** change the pointer while you sketch. Both are off by
default:

- **Sketch pen pointer**: while you create or edit a sketch, the pointer
  is a small violet pen instead of the arrow, so you can see at a glance
  that you are sketching. Its tip is the point that picks. When you
  finish or cancel the sketch, the arrow comes back. With
  **High-contrast pointer**, the pen gets a wider, solid white edge.
  3D sketches show the pen too.
- **Sketch precision cross**: while a sketch tool is active, in 2D and
  3D sketches and while you calibrate an image, the pointer is a slim
  cross with the tool's icon (and the **Construction (X)** badge) below
  and to the right of it, and a small square in its middle when the pick
  snaps to a point. When the tool ends, the pen or the arrow comes back.

The hand and the move cursor stay as they are. A change applies to open
windows at once and is kept for the next start and the next designs you
open.

Before you click, the view shows what the click selects. The plane under
the pointer turns the hover color and gets a wide outline, so you can
see which of **XY**, **XZ** and **YZ** it is. Where a face takes the
click, the face is highlighted and no plane is. Where a face that cannot
take a sketch lies over a plane, nothing is highlighted, and a click
there tells you why the face cannot take the sketch. The highlight
follows the pointer and goes when the pick ends.

A cylindrical or conical face takes a sketch too: see [Sketches on
curved faces](#sketches-on-curved-faces). Some faces cannot take a
sketch: a sphere, a torus, a thread or another free-form surface, or a
face that the design policy leaves out. If you click such a face,
MitCad says why. Then select another face or a plane, or make a plane
with Construct.

**The sketch's origin.** A new sketch's origin is the origin of its
plane: on a face, the point of the face nearest to the design's origin.
To start the sketch somewhere else on the plane, select the plane or
planar face together with a vertex, a circular edge (its center), a
straight edge (its middle) or a construction point, and then select
**Create Sketch**. The sketch's origin is then at that point, projected
onto the plane. To put the origin at the center of a planar face,
right-click the face and select **Create Sketch at Face Center**. The
sketch keeps this choice: when the face or the point moves, the sketch
moves with it. Mirror about the sketch's axes and Circular Pattern use
this origin. To change the origin later, use [Redefine Sketch
Plane](#redefine-sketch-plane).

A new sketch opens with the view looking at its plane and the design's
Z axis pointing up on the screen. This holds on the XZ and YZ planes and
on every face that is not horizontal. On the XY plane and on horizontal
faces the design's Y axis points up. The sketch's own x and y axes
follow the screen: x points right and y points up. Thus a Horizontal
line is horizontal on the screen. You look at a sketch on XY from the
top, on YZ from the right and on XZ from the front (the faces TOP,
RIGHT and FRONT of the orientation cube), with the design's X axis
pointing right on XY and XZ.
You look at a sketch on a face from outside the face. An extrude of a
new sketch on XZ goes towards the front by default; type a negative
distance or turn on Flip to go towards the back. A sketch that you edit
again keeps the orientation it was made with, also a sketch on XZ made
in an earlier version, which opens from the back.
The view keeps its zoom when a sketch opens. To have it framed as **Fit**
frames it, turn on **Apply Fit on sketch creation** for new 2D sketches
and **Apply Fit on sketch edit** for sketches that you edit again, both in
**Tools › Preferences › Sketch**. Like Fit, they show the isolated bodies,
or everything shown when nothing is isolated. **Fit zoom** then zooms that
view about its center (100 % is the Fit view itself, less shows more
around it, more zooms in). **Finish Sketch** and **Cancel Sketch** put back
the view you had before the sketch opened.

A new sketch on a planar face of a body starts with the outline of the
face. MitCad projects the face's edges into it as **Project** does with
*Projection Link* on, so the outline follows the face when the body
changes. You can draw on the outline, constrain to it, or convert it
with **Convert to Unlinked Sketch Geometry** to edit it; it then no
longer follows the face. The outline is part of the step that makes the
sketch: one undo removes both. A sketch on an
origin plane, a construction plane or a curved face starts empty. To
start sketches on faces empty, turn off **Project the face's edges into
a sketch on a face** in the Sketch page of Tools › Preferences (MitCad ›
Settings on macOS), or the same box in **Project**'s panel. The face's
edges then still bound the sketch's profiles. To get the outline as
construction geometry, set **Geometry Type** to *Construction* in
Project's panel: the next sketch on a face then starts with a linked
construction outline, which follows the face but bounds no profile. **Redefine Sketch Plane** keeps the outline as a projection of
the old face.

The face's outline does not cut up what you draw: a circle across the
face's edge is one profile, and a shape you draw or offset around the
circles of bosses standing on the face is one profile without holes. To
leave such footprints out of a profile, select their circles of the
outline (a click on a circle selects it, also where a boss's edge lies
over it in the view: in a sketch you edit, its own curves and points are
picked before the bodies' edges and faces under the pointer) and use
**Profile Boundary** (Modify, or the context menu of the
curves): the selected outline curves then bound profiles like curves you
drew, so the circles make holes in the shape around them and are profiles
of their own, while they stay linked to the face's edges and follow the
body. Choose only some circles to leave only those footprints out. Use
Profile Boundary again on the same curves to turn it off. The choice is
saved with the design.

To make a wall around the face, select the whole outline loop and use
**Offset** to its outside: the loop then bounds profiles by itself, so the
band between the outline and its offset is a profile you can select in
**Extrude**, and the extruded wall stays open in the middle. The band's
inner edge stays linked to the face and follows it when the body changes.
Only that loop is chosen, as Profile Boundary would choose it; use Profile
Boundary on its curves to turn it off again.

While you edit a sketch, the timeline at the bottom shows the sketch's
own work steps instead, in the order you made them: one icon for each
time you used a tool. A Project of a chain of edges, a rectangle with its
lines, corners and constraints, a fillet with its arc, a constraint, a
dimension, a text, a Paste or an inserted drawing is one step each. A
Trim or an Extend is a step too, also when it only shortens or lengthens
a curve; that curve stays in the step that made it and also shows as
changed in the Trim's or Extend's list. A step that
made several items shows their number on its icon. Rest the pointer on a
step to see its name and a list of the items it made: a point, a line, a
Coincident and so on. The list opens right above the step, also over the
Browser when the step is beneath it, so you move the pointer straight up
into it; you may pause in the short gap between the step and its list,
and it stays. Away from that gap it closes after a moment, and another
step's icon opens that step's list. Rest the pointer on an item in that list to see it
in the view, and click it to select it. Click a step to select all its
items in the view (Ctrl or Shift adds them to the selection or takes
them out), press Delete to delete them, and double-click a dimension's
step to change its value. Double-click a pattern's step to open **Edit
Pattern** for that pattern, or right-click it for **Edit Pattern** and
**Free Pattern**: the step is where a pattern shows as one thing, even
when its copies are hard to tell apart in the view. Likewise,
double-click an Equal Spacing step to open **Edit Equal Spacing** for
that spacing (also when it has a Common Spacing Dimension), or
right-click it for **Edit Equal Spacing**. While **Constraints** is
off, rest the pointer on a constraint's step, or on a constraint's row in
a step's list, to see that one constraint's symbol in the view: it stays
for a moment after the pointer leaves, so you can move to it and click it,
and a selected one stays in sight until you select something else.
Right-click a step of one constraint, or a constraint's row in a step's
list, and choose **Delete** to delete just that constraint. A step whose item is in conflict, or is
already implied by the others, has the same mark as in the Sketch
Palette; the list of the step's items shows which item it is. A sketch
made with an earlier version of MitCad shows one step for each of its
items. The list has no marker: a sketch is solved as a whole, so you
cannot roll it back. When you finish the sketch, the timeline comes
back.

**Sketch steps above the timeline.** To see where the sketch stands in
the timeline while you edit it, set **Sketch steps** in Preferences ›
Browser and Timeline to **Above the timeline** (the default is **In place of the
timeline**). The timeline then stays where it is while you edit a sketch,
with the sketch's icon (or its row in the History list) highlighted, and
the sketch's work steps show above it: over the view right above the
strip, centered over the sketch's icon where there is room, or at the
top of the History list's panel or card. The timeline's panel or card
keeps its size, so the view keeps its size and scale. While the sketch is
open the timeline is for reading only: rest the pointer on an icon to see
its tooltip, but a click does not select or edit a feature, and the
marker and the playback buttons do not move. The steps work as above.
With this choice, the steps of a sketch you are not editing show too:
rest the pointer on a sketch's icon in the timeline (or its row in the
History list), or select it in the timeline, and a card with its steps
opens above its icon in the strip, or at the top of the History list,
right above the list's buttons, so that the card never covers the list's
rows. In a Timeline window of its own, the window grows upward to make
room for the card and shrinks back when the card closes; the rows stay
where they are. Rest the pointer on a step there to see its curves and
points in the view, if the sketch is shown; a click on a step does not
open the sketch. The card closes when the pointer has left both the icon
and the card, unless you selected the sketch (or clicked its icon) while
the card was open, and when you select something else. Every open window changes at once; **Restore Defaults**
for Browser and Timeline sets it back to **In place of the timeline**.

On a planar face, the face's edges also bound the sketch's profiles.
For example, draw an octagon inside a circular face: the area between
the circle and the octagon is a profile that you can pick in Extrude or
Revolve. A line across the face splits it into two profiles. These areas
shade and highlight like the sketch's other profiles. You do not need
Project to make the face's edge a profile boundary; Project is still
useful when you need a sketch curve to constrain or offset. Construction
curves do not bound profiles, and closed regions drawn outside the face
remain available. The whole face can still be selected as a face.

The face's edges, and the outline the sketch got when you created it,
never split what you drew. A shape you close yourself is one profile even
where it crosses the face's edge: a circle drawn across the edge is one
disc, and one click in Extrude takes the whole cylinder. A rectangle
reaching past the face is one profile with the circles inside it as its
holes, and a hole of the face inside your shape makes no hole in it.
Outside your shapes the face's edges bound profiles as before: the face
around your shapes, or an area your lines close against the face's edge.
An edge or a face you project yourself is your choice and splits
profiles as your other curves do; so does the outline once you free it
with Convert to Unlinked Sketch Geometry. Designs made with an earlier version keep their
bodies: a profile picked there that the face's edge cut off your shape
still means that piece.

This also works on a planar Patch made from sketch profiles. Its free
edges bound profiles without adding projected curves to the new sketch.
For example, a circle inside a square Patch gives a disc and the square
outside it. Extrude that outside region with New Body to make a solid;
the supporting Patch remains a surface body. Changes to the source
sketch's dimensions move the Patch's boundaries and update the regions.
The references survive saving and reopening the design. A boundary with
no usable source reference, or one made ambiguous by a later operation,
reports a warning and leaves the sketch's own regions available.

The boundaries follow changes to the body. Redefine Sketch Plane onto
another plane, or offset the sketch off the face, and only the sketch's
own regions remain. A feature using a lost face-bounded profile reports
the missing profile so that you can select a replacement.

The Sketch tab's main groups:

- Create: the sketch curve tools (refer to [Sketch curve tools](#sketch-curve-tools))
- Modify: fillet, chamfer, Trim, Extend, Offset, Move/Copy, Sketch
  Scale, construction, center line, Convert to Unlinked Sketch Geometry and Edit
  Parameters. Edit Pattern, Edit Offset and Edit Text are on the
  right-click menu of a pattern, an offset or a text and open with a
  double-click; Delete, Cut, Copy and Paste are on the right-click menu
  and their keys (refer to [Copy, Cut and Paste](#copy-cut-and-paste))
- Constraints: the constraint buttons (refer to
  [Constraints](#constraints))
- Inspect: Measure

A text (or a QR code) moves after you make it: select it as an object
of Move/Copy, drag it when it is selected (its anchor point snaps to
points and curves; hold Shift or Alt to drag freely), or type its
Position X and Y in Edit Text. A text in a frame moves with its frame.
A text on a path follows its curve: move the curve instead. A Position
X or Y that is a parameter or a formula keeps the text where the formula
puts it; the hint of a drag names the formula.

The sketch palette is on the right of the view. It shows the sketch's
name, its options, your most used sketch tools and the constraint
buttons; the degrees of freedom show on the badge in the corner of the
view. The options are in three sections:

- **Settings**: Construction (X) and Keep Selection, Project Body
  References as Construction, 3D Sketch, Flip Sketch and Look At. *Flip
  Sketch* turns the sketch over, so that you look at its plane from the
  other side (refer to [Redefine Sketch Plane](#redefine-sketch-plane)).
- **Show**: what the view draws while you edit the sketch. Each box is
  checked while what it names is shown: *Dimensions*, *Axes*,
  *Constraints* (with its filter), *Points*, *Profiles*, *Open Ends*,
  *Unconstrained*, *Bodies* and *Above Sketch*.
- **Snap to**: *Grid*, *Line Extensions* and *Point Alignment* (refer to
  [Snaps and auto constraints](#snaps-and-auto-constraints)).

The title row of the palette also has a field with the sketch's name.
Type another name there while you draw: **Finish Sketch** gives it to the
sketch, in the Browser and in the timeline, as part of the same undo step.
**Cancel Sketch** keeps the earlier name. If you empty the field, the
sketch gets its default name, such as *Sketch1*. Press Enter to go back to
the view with the name you typed, or Esc to put back the name that was
there. The 3D Sketch Palette has the same field.

The gear at the right end of the palette's title row opens
**Preferences › Sketch** (on macOS, **MitCad › Settings › Sketch**),
where the settings each sketch starts from are, among them *Dimension
text*, *Remember variants* and *Share variants with toolbar*. The 3D
Sketch Palette has the same gear. The tool that runs and how to end it
show on the hint line, not in the palette: each 2D tool's prompt ends
with "Esc ends the tool; Enter accepts typed values."

In the Floating layout the palette's section headings (Settings, Show,
Snap to, Create, Modify, Constraints and Auto constraint) fold: click a heading, or reach
it with Tab and press Space, to hide its section's rows, and again to
show them. The card gets shorter at once, so that the sections below
fit without scrolling where they can; a short window under the
orientation cube is where this helps most. MitCad remembers which
sections you folded for the next sketches and the next start; at first
every section is open. The 3D Sketch Palette's *Relations and
dimensions* and *Linked references* fold the same way. The Docked
layout keeps its framed groups, which do not fold.

The sketch tools are grouped as on the Sketch toolbar: **Create**, then
**Modify** (Sketch Fillet, Trim, Extend, Offset), then **Constraints**.
Lines, Rectangles, Circles and Arcs each have one button with a small
triangle in its lower right corner: rest the pointer on the triangle, or
click it, to open the list of that family's variants (for Lines: Line
and Midpoint Line). Choose a variant and the button takes its icon and
starts it from then on, until you choose another; starting other tools
or selecting does not change it. With the keyboard, press Tab to reach
the button, then Down (or F4) to open the list. Beside the families are
the tools you start most and the ones you pinned on the Sketch tab.

The last button of Create, Modify and Constraints, at the right end of
the section's last row (or alone on a new row when that row is full), is
**…** with the same small triangle: click it for a list of the Sketch
toolbar group's other commands, the ones the section has no button for
(for Create, for example, Ellipse, Conic Curve, Text and Project; for
Modify, Blend Curve, Break, Construction and Centerline; for Constraints,
Auto Constrain and Hide/Show Constraints and Dimensions). The variants of
Lines, Rectangles, Circles and Arcs are not repeated there: their own
buttons' triangles reach them. The list is in alphabetical order, in the
language MitCad is shown in. Click a command to start it, as from the
toolbar; Esc or a click elsewhere closes the list. With the keyboard,
press Tab to reach the **…** button, then Down, F4 or Enter. A command you
start often from the list gets a button of its own in the section the
next time you open a sketch. A section whose commands all have buttons
shows no **…** button.

Two options in **Preferences › Sketch** (the gear at the palette's top
right opens it) decide what happens to the chosen variants:

- *Remember variants* keeps them when you close MitCad, for every
  design you open or create. Turn it off and the next session starts
  with the toolbar's defaults again.
- *Share variants with toolbar* makes the Sketch toolbar's Lines,
  Rectangles, Circles and Arcs buttons show the same variants: choose
  Midpoint Line in the palette or from the toolbar's Lines arrow, and
  both buttons show it. Turned off, the toolbar keeps its own default
  whatever the palette shows.

While a variant runs, its family's toolbar button shows that variant,
whichever way you started it, and its usual variant again once the tool
ends.

To switch among a family's variants from the keyboard, give a key to
**Cycle Lines**, **Cycle Rectangles**, **Cycle Circles** or **Cycle
Arcs** in the Sketch section of Tools › Keyboard Shortcuts (they have no
keys of their own at first). Each press starts the next variant in the
order of the toolbar's menu, the last one followed by the first; when no
variant of the family runs, the press starts the first one, or the
variant you chose last when both *Remember variants* and *Share variants
with toolbar* are on. For example, to have R go through the five
rectangles, clear R from **2-Point Rectangle** and give it to **Cycle
Rectangles**: R starts 2-Point Rectangle, then 3-Point Rectangle, Center
Rectangle, 2-Point Rounded Rectangle, Center Rounded Rectangle and
2-Point Rectangle again. A variant started another way (its own key, the
palette, the toolbar, the command search) is where the next press goes
on from. Holding the key down starts one variant only. **Next Sketch
Tool** and **Previous Sketch Tool**, also without keys at first, step
forwards or backwards in the family of the tool that runs; they do
nothing while no line, rectangle, circle or arc tool runs. In a 3D
sketch the variants that do not draw in space are skipped. Recent
Commands lists the variant that started, not the cycle command.

*Construction (X)* does what X does. With sketch curves selected (and
no tool running), a click makes them construction geometry, or normal
geometry again when all of them already are, as one undo step; the box
shows their state: checked when all are construction, partly checked
when only some are. With nothing selected it sets whether new geometry
is construction geometry: all of it, a slot's whole outline too (its
center line or center arc is construction in any case), so that
construction geometry makes no profile.

*Keep Selection*, at the right of Construction (X), is checked by
default: the selected geometry stays selected after a constraint and
after Construction (X), for the next one. Clear it to have nothing
selected after each of them (refer to [Constraints](#constraints)). It is
the same setting as **Keep the selection after a constraint** in
Preferences › Sketch, and MitCad remembers it.

*Project Body References as Construction*, under Construction (X), is
off by default. MitCad projects a body's edge into the sketch by itself
when a drawing tool's point snaps to it (on the edge, at its midpoint or
at a round edge's center, or where the sketch plane cuts a face), when
Point is placed on it, when a pasted or dragged point is held on it, and
when Sketch Dimension or a constraint uses it. Normally such a curve is
normal sketch geometry: it can bound profiles and split a region in two,
so Extrude offers different regions. Check the box to have those new
curves added as construction geometry instead: they still follow the
body (linked) and still hold what you drew, but they bound no profile.
Corners stay points. A projection that the sketch already has is used
again as it is, whether it is construction geometry or not. Project and
Project with Options… keep their own Geometry Type, and the outline a new
sketch on a face gets keeps its own, so you can still project edges that
bound profiles there. The choice is saved at once and kept for the next
start; it is the same setting as **Project body references as
construction** in Preferences › Sketch. With **Add constraints while
drawing** off, a snap projects nothing either way.

While a drawing tool runs and new geometry is construction geometry,
the pointer shows a second badge beside the tool's icon (beside the
arrow, or at the cross with **Sketch precision cross**): a small broken
orange line, construction geometry's mark. It comes and goes at once
when you press X or click the box, so you can see before the next click
what it will make. Halfway through a shape the value fields have the
keyboard, so X goes into the field there; click the box instead. Tools whose
geometry is never construction geometry (Point, Text) do not show it,
and selecting curves does not change it: it shows the mode for new
geometry only.

*Points* draws the end points, center points and sketch points.
It is off by default, so that a dense sketch reads more easily: the
points on curves (the ends of lines and arcs, a spline's points) are then
not drawn, while a circle's, arc's or ellipse's center point keeps its
marker (unless you turn off Show center points, see below) and a sketch
point on no curve is drawn as a small cross, so that
you can still find it. The point under the pointer still shows,
the tools still snap to points, you can still drag and select them, and
selected points are drawn. It applies to every sketch: the one you edit,
the sketches shown in the design and 3D sketches. Turn it on and the
points are drawn in every sketch and every design window until you close
MitCad or turn it off again; the next start begins without them. To have
the points drawn from the start, turn on **Show sketch points** in
**Tools › Preferences › Sketch** (on macOS, **MitCad › Settings**):
*Points* then starts checked, and a change of the preference applies to
the open sketches at once. If the center points of many arcs, fillets or
circles crowd the sketch, turn off **Show center points** on the same
page: while *Points* is off, a circle's, arc's or ellipse's center
point is then not drawn either, like the other points on curves, and you
can still point at it, snap to it, drag it and select it; sketch points on
no curve keep their crosses. *Points* on draws every point, center
points included, whatever Show center points says. Show center points
applies to every sketch and every design window at once. Outside sketch
mode, while a command's selection takes sketch points (Hole's Place On
and Sketch Points, and the Place On of the other commands that place
something at a point), every point of the
sketches shown is drawn with its marker, as with *Show points* on, so
that you can see where to click; when the selection is done, the points
are drawn as these settings say again.

*Dimensions* in the palette applies to the sketch that is open. To
see a sketch's dimensions after you finish it, for example to check the
sizes of several components at a glance, right-click the sketch in the
browser (or in the timeline) and choose **Show Dimensions**. Its
dimensions are then drawn in the view as sketch mode draws them, facing
you and readable at any zoom, while the sketch is shown and not open.
They go with the sketch when you hide it or its component, and the
design keeps the setting when you save it. You can turn it on for as
many sketches as you like, in any components. Point at a dimension to
see its name and expression; double-click it to open the sketch and
change its value. These dimensions are only for reading: the model's
tools do not pick them and nothing snaps to them. While a command such
as Extrude or Revolve asks you to pick profiles, they are hidden so that
they do not cover the profiles; they come back when another pick of the
command takes over (such as Revolve's Axis), or when you finish or
cancel it. Typing a value, such as Extrude's distance, keeps them
hidden. The sketch keeps its setting. Each change is one
step in Undo. When you open the sketch, the palette's *Dimensions*
decides again; when you finish it, the sketch's own setting applies.
3D sketches do not have this setting.

*Constraints* draws the constraint symbols, the Fix symbols of
fixed points and curves among them. Each row of symbols stands beside
its point or curve, clear of the values, the other rows, the curves and
the points you can click (the centers of circles, arcs and ellipses,
points on no curve, and with *Points* on every point), so that a
click or a drag on a curve or point reaches it and not a symbol. Where
there is no room nearby, the row moves farther away and a dotted line
leads to it. In a dense sketch, **Filter** beside
it shows only the symbols that matter for what you edit. It lists the
types of constraint symbols that the sketch has, from A to Z by name.
Check the types to show (any of them, or none), or use **Select All** and
**Deselect All**, and clear **Projected geometry** to hide the projected
points and curves. Click **OK** to apply your choices, or **Cancel** to
leave the display as it was. While a filter is on, the button reads
**Filtered** and shows as on, and the hidden symbols and projected
geometry are not drawn and cannot be clicked or selected with a window.
Click **×** (Remove Filter) beside the button to show everything again.
**Filter** then offers your last choices, so you can apply them again.
The filter changes only what is shown: the sketch, its constraints and
projections, its solve and its profiles stay as they are.
*Constraints* still hides or shows all the symbols, and every sketch
opens without a filter.

To find the constraints and dimensions of one curve or point in a
crowded sketch, rest the pointer on it for half a second with no tool
running. Its constraint symbols and dimensions are then highlighted, the
constraints and dimensions it shares with other curves or points among
them, while the others keep their usual look. A curve also shows those
of its own end points and center (and a conic's shoulder point), such as
a Coincident that holds a line's end on a circle; a spline's other
points and the sketch origin's relations with other curves are left out.
A point shows only its own. If *Constraints* or
*Dimensions* is off, the curve's or point's own symbols and
dimensions are drawn anyway, and only those. Moving the pointer across
the sketch shows nothing, so the view does not flicker. You can move the
pointer from the curve or point to one of its symbols or values: they
stay while you do, also where a symbol lies over another curve or point,
and you can click them to select them (and press Delete to delete one)
or double-click a value to change it, as you would when they are shown.
Another curve or point takes over only when you rest the pointer on it
away from the shown symbols and values. A symbol is never drawn under a
value, also when *Dimensions* is off. They go about a
second after the pointer leaves both the curve or point and them, and at
once when you start a tool, drag geometry or finish the sketch. The two
check boxes in the palette stay as they are.

Where a curve or point has several constraint symbols and there is no
room for them beside it, for example on a small circle among other
geometry, only its first symbol is drawn, in a square frame. Rest the
pointer on the framed symbol to show all of them: they appear a little
further away, joined to the frame by a dotted line, and stay while you
move the pointer onto them, so you can click each one to select it. A
click on the framed symbol itself selects that first constraint. Where
there is room, the symbols are drawn side by side as usual.

The other way round, to see what one constraint holds, point at its
symbol with no tool running: the curves and points of that constraint
alone take the Hover color at once, while the pointer stays on the
symbol. A Tangent symbol shows both curves, a Vertical symbol its line,
a Coincident symbol its point and the curve the point is held on (not
the point's other constraints), a Fix symbol the fixed point or curve,
and the Coincident symbol where curves share an end point shows that
point and the curves that meet there. The same happens for a symbol
shown only while you rest on its curve, for each symbol of a framed row
once it is shown, and when the pointer is on a constraint's row in the
list of the sketch's steps or on a palette message about a constraint.
Nothing is selected or changed; the highlight goes when the pointer
leaves the symbol or the view. Projected geometry the palette's filter
hides stays hidden.

A Tangent between two curves always shows a symbol beside each of its
curves, also when a curve is tangent to several others: an arc tangent
to two lines shows two Tangent symbols, one for each line, and each line
shows its own. Each symbol belongs to its one pair: clicking it selects
that Tangent, pointing at it shows its two curves, and deleting it from
either curve removes only that pair. A printed sketch with its
constraints shows the same symbols.

Press **A** in a sketch (**Hide/Show Constraints and Dimensions**, also
in the Constraints menu) to step through what is shown: neither
constraints nor dimensions, only the dimensions, only the constraints,
then both, and round again. From both shown, the first press hides both.
The *Dimensions* and *Constraints* check boxes follow, and when you
change them yourself, A goes on from there. While you type in a value
field, A is a letter of the value. You can give the command another key in Tools › Keyboard Shortcuts (Sketch).

MitCad remembers *Dimensions* and *Constraints* for the next
start, however you change them: with the check boxes, with A, or when a
double-click on a dimension outside the sketch turns *Dimensions*
on. A change holds at once in every sketch and every design window. Until
you first turn them off, both are on. The design does not keep them.

*Profiles* shades the closed regions of the sketch, which Extrude
and Revolve take. A shape inside another, such as a hole in a plate, is
drawn as an outline without shading: the plate around it is shaded, not
the hole. You can still point at a hole and click it, for example to
extrude it on its own. When closed curves of the sketch cross each
other, all of its regions are shaded. The sketches shown in the design
are shaded the same way. Each sketch opens with it on. To have sketches open
with it off, turn off **Show profiles when a sketch opens** in
Preferences › Sketch. *Profiles* in the palette still turns the
shading on or off, for the sketch that is open only. The gear at the
right end of the palette's title row opens Preferences › Sketch.

*Profiles* is for the sketch you are editing. How strongly every
sketch's regions are shaded, the finished sketches shown in the design
included, is **Profile fill** in Preferences › Sketch: its color and its
**Opacity**, from 0 % (outlines only) to 60 % (40 % by default). Under a
lower opacity the pointer over a region shades it no more strongly than
the fill and outlines it in the hover color, and you can still click it.
Where a region's edge lies on a curve of the sketch, the curve draws the
edge in its own color and width, so a fully constrained curve keeps its
color all along at any view angle; the blue region outline shows only
where no shown curve draws the edge. While a command such as Extrude asks
for profiles, the regions on offer are drawn through the bodies with
their whole outlines.

*Open Ends*, on the row after *Points* and *Profiles*, finds the joins you
missed: it draws a hollow red square round each end of a sketch curve
that meets no other curve, and the same row says how many are left
(**Open ends: 6**, also 0). One such end keeps the curves round it from
closing a region, so Extrude, Revolve and the other features cannot take
it; a slot whose line stops short of its arc shows two squares there.
Join the ends (drag one onto the other, or add a Coincident constraint)
and the squares go, the count drops and the region is shaded. The count
and the squares follow every change, Undo and Redo too. The ends are
found as the regions are: an end that touches another curve, a line that
ends on the middle of another (a T) and, in a sketch on a face, a line
that ends on the face's edge are joined; a point, a construction curve
and a closed curve such as a circle have no ends to show. Should an
outline ever bound no region although all its ends meet, the joins where
it breaks are marked and counted too.

A hollow red circle marks an end that touches a curve but is not
attached: the two do not share a point, and no constraint such as
Coincident holds the end there. An arc drawn onto a line without its
Coincident looks like this. The region is closed and Extrude can take it,
so the circle is not counted in **Open ends: N**, but the next drag may
pull the end off. Add a Coincident constraint between the end and the
curve, or drag the end onto the curve with *Add constraints while drawing*
on, and the circle goes.

*Open Ends* works whatever *Points* and *Profiles* say, and changes
nothing in the sketch: joining is up to you. The box is off at first and
then stays as you last set it: for the next sketch you edit, in every open
design and after you restart MitCad.

For a curvature comb in a sketch, start Inspect › *Curvature Comb* while
you edit it: its panel opens over the sketch, and the kept comb follows
the curves as you drag them (refer to [Curvature
Comb](modify-features.md#curvature-comb)).

The *Create* section of the palette, above *Constraints*, has two rows
of buttons for the sketch tools that you use most, for drawing and for
modifying. Before you have used the tools, it shows Line, Rectangle,
Circle, Arc, Polygon, Slot, Spline, Point, Trim, Extend, Offset, Fillet,
Mirror and Sketch Dimension. MitCad counts each start of a tool in a
sketch, from the toolbar, the palette, a shortcut or the command search,
and keeps the counts in your local settings. The tools that you pinned
on the Sketch tab (refer to *Pinned commands* in
[Commands and shortcuts](commands-and-shortcuts.md#commands-and-shortcuts)) come
first, and the tools that you start most fill the rest. The buttons are
in the order of the toolbar: the Create tools, then the Modify tools.
MitCad chooses them again only when the palette opens for a sketch, so
the buttons do not move while you sketch. The button of the tool that
is on shows checked, as on the toolbar. The tooltips and shortcuts are
the same as on the toolbar. The constraint buttons are on two rows.
When the palette is longer than its panel, it scrolls, and *Finish
Sketch* and *Cancel Sketch* stay at the bottom of the panel, always in
sight.

**Finish Sketch** keeps what you did in the sketch and goes back to the
3D view. Everything you did in the sketch then becomes one undo step:
one Undo after Finish Sketch takes back the whole edit, or the whole
sketch when you made it with Create Sketch. While you are in the sketch,
Undo still takes back one step at a time.

**Cancel Sketch** leaves the sketch and takes back everything you did in
it since you opened it. Use it when you opened the wrong sketch or do not
want your changes. A sketch that you made with Create Sketch is removed.
The Timeline marker goes back to where it was. MitCad asks nothing: Redo
brings your changes back as Finish Sketch would have left them, with the
Timeline marker where it was before you opened the sketch. The message
that the sketch was canceled has a **Redo** button that does the same, as
long as the canceled work is still what Redo brings back: after another
change, an Undo further back or another design, the message and its
button go, and the button never redoes something else. Canceling a
sketch in which you changed nothing offers no Redo. Cancel Sketch is beside Finish Sketch under the
Sketch Palette (and the 3D Sketch Palette), in the toolbar, and in the
context menu of the sketch, with a little more room between the two
buttons than between other buttons, so that a click meant for Finish
Sketch does not cancel the sketch. It has no key: Esc never leaves a sketch that
you changed.

Clear *Above Sketch* (in Show) to cut the bodies at the sketch plane and
hide what is in front of it. Thus other
parts of a body do not hide a sketch on a face below them. You cannot
select the cut bodies while they are cut. MitCad draws the faces where
it cuts the bodies in a color of their own, with hatches, as in Section
Analysis. The bodies stay cut while the panel of a sketch command is
open and its preview is shown (Offset, Mirror, the patterns, Project,
sketch Fillet and others). The bodies stay cut in the next sketch too,
until you check *Above Sketch* again.

Clear *Bodies* (in Show, beside Unconstrained) to hide the bodies while
you edit the sketch, so that you see only what you draw; check it to
show them again. **V** (the
command **Hide/Show Bodies**, also in the command search and in Tools ›
Keyboard Shortcuts) does the same, with or without a selection: in the
sketch, while a drawing tool runs (the line you draw stays in progress),
and while the panel of a sketch command such as Offset or Project is
open (the panel and its input stay as they are). The value field that a
drawing tool shows beside the pointer, and the field that a command's
panel gives the keyboard by itself (Offset's distance once you picked
the curves), pass V on until you type into them or click them; then, as
any text field that has the keyboard, they take V as a letter.
The *Bodies* box follows the key at once.
Hidden are all the bodies the sketch would show: the body whose face
the sketch is on, the bodies on both sides of the sketch plane, the
bodies of components, and a flat pattern shown in place of its body,
with the faces a cleared *Above Sketch* cuts. You cannot pick or snap to them
while they are hidden. The sketch, its projections and the curves you
project stay. V again, or the check box, shows the bodies as before:
what is hidden in the Browser or isolated stays hidden, and transparent
bodies and the cut of a cleared *Above Sketch* are as they were. Nothing of it is an
Undo step, and the design does not change.

*Fade Bodies*, in the context menu of the sketch beside *Hide Bodies*
(*Show Bodies* while they are hidden), makes the same bodies faint
instead: see-through, with faint edges, in the shaded visual styles. You
still pick, project and snap to them as before. How see-through they are
is **Fade bodies** in Preferences › Sketch (90 % by default); a change
there shows at once. The bodies are hidden, faded or shown as usual: one
of the three at a time. Choose the entry again to show them as usual.
Finish Sketch and Cancel Sketch also show them as usual, and each sketch
opens with them as usual.

While you edit a sketch, also while the panel of a sketch command is
open, you see all of it through the bodies. What a body hides of the
sketch is drawn through the body, dimmed: its curves dashed and faint
in their own colors, its points faint, and its dimensions and
constraint symbols at about a third of their strength. Projected and
construction geometry show through the same way. What is in sight looks
as before. Thus you can turn the view and still see what you drew on
the other side of a body, for example on a plane through the middle of
a solid. You select the dimmed items as before. While you edit a sketch,
other sketches that the view shows stay hidden behind the bodies. A
cleared *Above Sketch* still cuts the bodies on the side the sketch
faces; from the other side the sketch shows through the bodies that are
left.

When no sketch is open, every sketch that the view shows is drawn
through the bodies the same way, and its profiles show as a faint fill.
Thus you can see a profile that lies partly inside a body. In Extrude
and the other commands that take profiles, click the profile where the
body hides it: the command takes the profile, not the face in front of
it, and the body stays shown. You can also hold the mouse button down
on the place and choose the profile from the list. To draw the sketches
as before, turn off **View › Sketches Through Bodies**; MitCad
remembers the setting. To turn the eyes of all sketches on or off at
once, right-click the top row of the Browser or a component and choose
**Sketches › Show All Sketches** or **Hide All Sketches** (also in the command
search). One undo step undoes it.

The sketch's X and Y axes run across the view through the sketch's
origin. The origin has a ring. The sketch always shows its origin and
axes, also when the eye of the Origin folder is off. To hide the two axis
lines, uncheck *Axes* in the Sketch Palette's Show section, beside
*Dimensions*: the ringed origin stays, the tools still snap onto the axes
and Sketch Dimension, the constraints and Mirror still pick them, and an
axis shows while the pointer is over it, a tool snaps onto it or it is
selected. The choice holds at once in every sketch, component and design
window, and MitCad remembers it for the next start; until you first
uncheck it, the axes are shown. The sketch does not
change the eye, so the Origin folder is as
before when you finish the sketch. The same holds when you edit a sketch
again. The tools snap to the sketch's origin and onto its axes, and
Sketch Dimension and the constraints can use its origin and axes (refer to
[Dimensions](#dimensions)). They belong to the sketch: you cannot select
them outside the sketch or as the geometry of a body.
A sketch can have an origin that is not the design's: a sketch on a
face or a construction plane, or in a component put elsewhere. Such a
sketch names the place of its origin in the design beside the origin.
It also marks the design origin as seen along the sketch's normal.

Above the status badge, the view shows the position of the pointer in
the sketch's coordinates. The position is in the design's length
unit. It is the point where a tool snaps the pointer.

To judge the scale before you draw, turn on **Show viewport size** in
**Tools › Preferences › Sketch**. The 2D sketch editor then shows the
width and height that the view spans, such as *view 120.00 × 80.00 mm*,
between the pointer's position and the status badge, in the design's
length unit. It follows each zoom, a resized window and a change of the
projection, and stays shown while the pointer is outside the view. In a
perspective view, near things look larger and far things smaller, so
the size holds only at one depth: the readout says *at the target
depth*, the depth of the point that the view looks at in its middle.

The colors of the geometry tell its state:

| Geometry | Color |
| --- | --- |
| Fully constrained geometry | Dark (light on a dark background) |
| Free geometry | Blue |
| Fully constrained construction curves | Dark (light on a dark background), dashed |
| Free construction geometry | Orange, dashed |
| Projected geometry | Purple |

MitCad draws fully constrained geometry dark, or light on a dark
background. This also applies to the sketches shown when you do not
edit a sketch. Thus one look tells you which sketches are fully
constrained. On a dark background, fully constrained curves and center
lines have a thin dark outline under their light lines, so that they stay
readable where they cross a light body's face. On a light background
their dark lines have no outline, except in a sketch on a dark face (the
face's appearance, or else its body's): there they have a thin light
outline.

To give fully constrained curves a look of your own, turn on **Custom
style for fully constrained curves** in Preferences › Sketch and choose
their **Constrained curve color** and **Constrained line width** (Thin,
as wide as the other curves, Normal or Thick). Fully constrained curves
then take that color and width on any background, in the sketch you
edit, in the sketches shown when you do not edit one and in their faint
copies through the bodies, and they have no outline. Fully constrained
center lines keep their dash-dots and construction curves keep their
dashes. Free and projected curves, the points, the dimensions and the
hover and selection keep their styles. A curve takes the custom style
as soon as it becomes fully
constrained and loses it when it no longer is. Turn the check box off
to return to the automatic look; the color and the width stay saved for
the next time you turn it on.

Construction curves (drawn with Construction (X)) are dashed and orange
by default, the color of the planes and axes too. To tell them apart,
choose a **Construction curve color** in Preferences › Sketch (the
button under Constrained curve color). Free construction curves then
take that color with their dashes in 2D and 3D sketches, in the sketch
you edit and in the sketches shown when you do not edit one; the
construction preview while you draw, the faint guide lines and the
construction mark beside the pointer follow it. Fully constrained
construction curves keep the constrained color (or your custom style),
and projected curves keep their purple. **Restore Defaults** of the
Sketch page gives the orange back.

When the construction curves of the sketches you have finished clutter
the view, turn on **Hide construction geometry of finished sketches** in
Preferences › Sketch (off by default). Every sketch shown that you do not
edit, 2D and 3D alike, then leaves its construction curves out of the
view: they are not drawn, not even as faint copies through the bodies,
and a click does not pick them. Points, ordinary curves, projected curves
and center lines stay. The sketch you edit shows all of its construction
geometry, and Finish Sketch hides it again. While a command's input takes
sketch curves (Revolve's Axis, a mirror line, Project's picks), the
construction curves of the shown sketches are drawn and can be picked
until the command ends. Turning the check box on or off redraws the open
designs at once; nothing is saved in the design and there is no undo
step.

Projected curves are drawn as wide as the other curves. When one lies on
the edge of the body it was projected from and is hard to see, choose a
wider **Projected line width** in Preferences › Sketch: Thin (the
default, as wide as the other curves), Normal or Thick. The projected
curves then take that width in the sketch you edit, in the sketches
shown when you do not edit one and in their faint copies through the
bodies, and keep their color. The hover and the selection over a
projected curve are never narrower than the curve.

The dashes of construction geometry and the dash-dots of center lines
belong to their curves: they stay where they are on the curve while you
pan and orbit, and a curve and its reversed copy have the same dashes,
with a dash in the middle of each line and over the start of a circle.
When you zoom, they are laid again at their size on the screen once it
has changed by about a third. The highlight of a hovered or selected
dashed curve has the same dashes, only wider and in the highlight's
color, so the curve reads as one clean line; the pointer picks the curve
in a gap between its dashes too.

For a quick look at the distance between two points of the sketch, click
the first point and Ctrl+click the second (Cmd+click on a Mac) while no
tool runs. The palette shows their **Distance** in a straight line, in the
unit of the design, for example *Distance: 5 mm* for two points 3 mm apart
across and 4 mm apart up. In a 3D sketch it is the distance in space. No
dimension is added, and the points stay selected for the next command. The
line follows your edits and Undo, and goes when you select something else
or start a tool.

In a busy sketch, **Show Unconstrained** finds what is still free. It
selects every curve and point that is not fully constrained, including
construction and projected geometry, so they show in the selection
color, and the status bar says how many there are. You can then delete
them, fix them or add constraints to them. Click the degrees of freedom
badge in the corner of the view. The badge is where the sketch's degrees of freedom
(or *fully constrained*) show; the Sketch Palette shows a status only
when the constraints conflict or the sketch does not solve. You can also
choose it in the sketch's context menu or in the Constraints menu of the
Sketch tab.

To keep an eye on what is free while you work, check *Unconstrained* in
the palette's Show section instead. The curves that are not fully
constrained then keep a teal halo, and their free points too while
*Points* is checked. Nothing is selected, so your clicks and selections
work as before. The halo follows each change: add a constraint or a
dimension and what it fixes loses its halo at once; Undo brings it
back. Each sketch opens with it cleared.

Construction lines do not need to be fully constrained. To check only
the curves that make the sketch's profiles, choose **Show Unconstrained
Profile Curves** beside **Show Unconstrained** in the Constraints menu
of the Sketch tab or in the sketch's context menu. It selects the curves
that are not construction geometry and are not fully constrained, open
curves too, and the status bar says how many. A profile curve counts as
free when it can still move, also when a free construction line moves
it through a shared point or a constraint. When none is free, the status
bar says that all profile curves are fully constrained, even though the
sketch's own status can still show degrees of freedom of its
construction geometry and points. When the sketch's constraints conflict
or the sketch does not solve, it never says that the profile curves are
fully constrained. A sketch with only construction geometry and points
has no profile curves to check.

When you drag a point or a curve, it moves as far as the constraints permit.
Dragging the rim of a circle changes its radius. Dragging the rim of an
ellipse or an elliptical arc moves it; where its center or the end of its
major axis is held, the radius that is still free follows the pointer
instead (the minor radius when you drag near the ends of the minor axis),
also past the other radius. A radius dimension keeps its value, and an
elliptical arc keeps its ends at the same places along it.
When you drag one of several selected curves or points, the whole
selection moves together and keeps its shape, as far as fixed geometry
and constraints to other geometry permit. A drag that starts on geometry that is not selected moves only
that geometry. The drag is one undo step.

The value of a dimension moves with its geometry: when a drag or
Move/Copy's Translate moves everything a dimension measures the same
way, its value moves as far as the geometry went and stays where you
put it beside the geometry, also after you dragged the value by hand.
Move/Copy's Rotate turns the value with the geometry it measures, about
the same center by the same angle, so it keeps its place beside the
turned geometry. A dimension to geometry that does not move, or to
geometry that changes shape, keeps its value where it is and still
measures between its own references. A linear diameter from a centerline
to a circle's center follows its arrows, which run from the center to its
mirror image across the centerline: when you move the circle along the
centerline, or the centerline and the circle follows it, the value
moves with the arrows; sliding the centerline along itself leaves the
arrows and the value where they are.

When you zoom in or pan so that part of an angle's arc is in the view
but the place you gave its value is not, the value is shown on the
visible part of the arc instead. There you can read it, click it to
select it, double-click it to change it, or press Delete to remove it.
The place you gave the value stays as it is: zoom out or pan until that
place is in the view and the value is shown there again. Dragging the
value from the arc gives it a new place.

When you drag a single point, such as the end of a line, it snaps to
points, curve ends, midpoints and curves as a point you draw does, and
the snap marker shows where. Drop it there and it stays joined: dropped
on a point it becomes coincident with it, dropped on a curve it stays on
that curve. So you can close an open chain of lines by dragging its last
end onto its first. The point also snaps to the corners and edges of a
visible body that lie in the sketch plane; dropped there, the corner or
edge is projected into the sketch and the point is joined to it. Undo
takes back the drag and the join in one step.
When the join would conflict with the sketch's other constraints, the
point is not joined, nothing is projected, and the status bar says why.
Hold Shift (or Alt,
where your desktop leaves Alt-drags to MitCad) to drag without
snapping; releasing that Alt does not open the menus.

While a tool is active, the pointer stays your system's arrow, with the
tool's icon in a small badge above and to the right of its tip, and the
snap marker shows where the point snaps. With **Sketch precision cross**
on the Sketch page of Tools › Preferences, the pointer is a slim cross
with the tool's icon instead, and a small square in the center gap of
the cross shows that the point snaps to geometry.

If the pointer is hard to find on your screen, turn on **High-contrast
pointer** on the Appearance page of Tools › Preferences. The pointer in the
3D view then becomes a compact blue arrow with a dark outline and a
white edge, also while you sketch, and the sketch cross (with **Sketch
precision cross**) gets the same blue, dark and white lines. It stays visible on light and dark backgrounds and over the
model. The point that a click picks does not change: it is the tip of
the arrow and the center of the cross, as before. The hand and the move
pointer, and the pointer outside the 3D view, stay as your system shows
them. **Restore Defaults** of the Appearance page turns it off.

You can type values while you draw. Fields show next to the cursor. Tab
moves between the fields. Enter accepts them. Typed values become
dimensions. This also applies to expressions.

**Undo** (Ctrl+Z) works in the middle of a drawing too: it drops the part
you have not finished, for example the next line of a chain, and takes the
last step back. The tool stays on. **Redo** brings the step back. After
you type into a value field, these keys undo and redo your typing in that
field instead.

The fields stay clear of the pointer, so a click always places the next
point where the pointer is. They also stay off the geometry that you
draw: when a field would lie over the lines or points of a small or turned
shape, it moves outward, away from what it measures, and a thin dashed
line leads from the field to its dimension. A field takes clicks of its own (also on its
**fx** button) after you type into it or move to it with Tab. Until then,
a click on it places the point there, as a click in the view does.

Some commands start with a selection, for example Offset, Fillet and
Extrude. As soon as you have made the necessary selections, such a
command gives the keyboard to its first value field, with its text
selected. Thus you can type the number without a click. Clicks in the
view continue to work. A field that you clicked into keeps the
keyboard. This also applies when the Command panel is floated as a
window of its own: the panel's window takes the keyboard, and when the
command ends, the view gets it back. If the system does not let the
panel's window take the keyboard, the field's text is not shown
selected, so that you can see that the keys still go to the view.

While the selection takes more items, for example Fillet's edges or the
profiles, the next click in the view adds the next item. In that case,
the labels of dimensions and values show only after you type in the
field or click it. Also, the view does not move when the preview shows a
design's first body.

In a sketch command's panel, for example Offset, a pick never shows the
labels, whatever the selection takes. They show after you type in the
field or click it.

Sketch mode has these limits:

- The curves of an offset of an ellipse or a spline take points only.
  With Coincident, you can put a point on one of these curves, on a
  round corner, or at an end of the offset. You can also start or end
  a line or another curve at an end of the offset: it gets a point of
  its own there. The point then stays on the offset when you change the
  source or the offset's distance. You cannot add other constraints or
  dimensions to these curves. Also, you cannot put a point at a corner
  where two curves of the offset are cut where they cross.
  Constraints and Sketch Dimension do take the end of a line or another
  curve that is held at an end of the offset: when you click there, or
  select the point first, they use the line's end, not the offset's. For
  example, Symmetry on both ends of a line from the offset to a circle
  keeps a point halfway between the two. Where the offset's end has no
  such point, MitCad says why it cannot add the constraint: draw a line
  from there, or put a point there with Coincident, and use that.

#### Printing a template at 1:1

File › Print… (Ctrl+P) prints the open sketch, for example a template to
cut or drill along. The sketch is printed as you see it square on: x to
the right, y up, in black. Construction lines are dashed.

The **Print Sketch** panel comes first:

- **1:1, tiled over pages** prints the sketch at its size. A sketch larger
  than the paper is printed on several pages. Each page overlaps the next
  by 10 mm and says its row and column (*Row 1, column 2*). Dashed lines
  mark both edges of each overlap, with crosses on them. Lay the next page
  over the previous one so that the crosses meet, and tape the pages
  together.
- **Fit to page** prints the sketch as large as it fits on one page.
- **Paper** and **Orientation**: the orientation follows the paper and
  the scale, the one with fewer pages at 1:1, until you choose it.
  MitCad remembers the paper.
- **Dimensions** and **Constraints** add the sketch's dimensions and its
  constraint symbols. Both are off by default.
- **Pages** says how many pages the print takes.

**Print…** opens the system's print dialog for the printer and the
copies. A page range there counts the pages the panel showed. If you
choose another paper in the print dialog, MitCad prints the pages of that
paper that hold the same parts of the sketch. Check the printer's
settings: a printer that scales to fit its
paper (*Fit to page* or *Shrink* in some print dialogs) does not print at
1:1. Measure a known line on the first page before you cut.

### Sketch curve tools

The Create menu of the Sketch tab groups the sketch curve tools:

| Entry | Tools |
| --- | --- |
| Lines | Line (lines end to end, with tangent and normal arcs) and Midpoint Line |
| Point | Point (a sketch point; an entry of its own, not a submenu) |
| Rectangles | 2-Point, 3-Point and Center Rectangle, 2-Point and Center Rounded Rectangle |
| Circles | Center Diameter, 2-Point, 3-Point, 2-Tangent and 3-Tangent Circle, Printable Circle |
| Arcs | 3-Point, Center Point and Tangent Arc |
| Other Geometry | Ellipse, Conic Curve, the polygons, the slots, the splines, Equation Curve and Airfoil |
| Text | Text, QR Code |
| Patterns | Rectangular Pattern, Circular Pattern and Mirror |
| Project / Intersect | Project, Project with Options…, Intersect, Intersect with Options…, Clean Up Projections, Clean Up Stale Projections, Project Again and Project Sketch Again (references from the bodies and earlier sketches), Trace Image (curves from an image) |
| Sketch Dimension | Sketch Dimension |

On the toolbar, Point and Sketch Dimension are buttons. Point has no
keyboard shortcut; the command search finds it. Lines, Rectangles,
Circles and Arcs are split buttons. The button starts the default tool.
The arrow of the button opens the other variants.

| Split button | Default tool |
| --- | --- |
| Lines | Line |
| Rectangles | 2-Point Rectangle |
| Circles | Center Diameter Circle |
| Arcs | 3-Point Arc |

The keyboard shortcuts and the command search reach every tool as
before.

Tangent Arc starts where you first click: at the end of a line, an arc
or a spline, or anywhere along a line, an arc, a circle or an ellipse.
Partway along a curve, the arc's start stays on that curve and the arc
stays tangent to it there; the curve is not split.

**Ending a chain or a tool.** The Line tool draws lines end to end until
you end the chain: double-click, press Enter or Esc, click the chain's
last point again, or right-click in the view. A right-click while a
sketch tool is on does what Esc does in that tool, without a menu: the
first right-click ends the chain or the shape in progress and keeps the
tool, so that the next click starts a new chain. A right-click with
nothing in progress ends the tool. A right-button drag is not a click:
when your navigation moves the view with the right button, the drag
orbits or pans the view as before and the chain goes on. With no tool
on, a right-click opens the sketch's context menu as before. With
**Middle click accepts** on (Tools › Preferences › Navigation), a still
middle click does what Enter does in the tool: it ends the chain or a Fit
Point Spline and keeps the sketch open (see
[View and navigation](the-window.md#view-and-navigation)).

**Repeat in a sketch.** Once you have used a sketch tool or a sketch
command with a panel (2-Point Circle, Line, Trim, Mirror, Offset and so
on), the sketch's context menu starts with **Repeat** and the command's
name, for example Repeat 2-Point Circle. Choose it to start that command
again on the sketch and the selection you have. The entry always names
the sketch command you started last, also in the next sketch you edit;
Finish Sketch, Undo and the other actions do not change it, and the
model's commands, such as Extrude, keep their own Repeat in the model's
context menu. The entry is there only while the command can be used: in
a 3D sketch only the tools that draw in a 3D sketch are offered, and
while a 3D sketch tool is on the menu has no Repeat. A key you give
Repeat in Tools › Keyboard Shortcuts (its Sketch row) starts the same
command, once the tool you used has ended.

**The menu of one line or one dimension.** Right-click a line of a 2D
sketch, with nothing else selected, and the menu holds only what applies
to that line: Delete, Construction, Fix/Unfix, Cut, Copy, Sketch
Dimension, Trim, the commands that take one line (Offset, Mirror, the
patterns, Extrude of a line that bounds no area and so on), and the
entries of a projected, patterned or offset line. Right-click a placed
dimension's value and the menu holds only that dimension's entries: Edit
Dimension, Delete, Activate or Deactivate, Make Driven or Make Driving,
Make Diameter or Make Radius, and its
parameter's entries and Where Used…. Repeat is there only when the
command applies to that line or dimension. The drawing tools, the
sketch's own entries (Finish Sketch, Hide Bodies and so on), the view's
entries, Command Search, Recent Commands and Show Warning History stay on
the menu you get elsewhere: right-click empty space, or select more than
one item.

**Typed length and angle of a line.** While you draw a line, type its
Length, or press Tab and type its Angle, and press Enter or click. Each
value that you type becomes a dimension of the line, so that the line
keeps it and you can change it later. The Angle of the first line of a
chain is measured from the sketch's x axis, counter-clockwise; it
becomes an angle dimension between the x axis and the line. That
dimension shows the angle on the side of the x axis where the line is:
a line typed at 30° shows 30°, and a line typed at 225° (below the axis)
shows 135°, measured from the x axis the other way round. An expression
that you type stays an expression, so that `-d2` makes the dimension
`d2` and the line follows d2. With only the Angle typed, the line keeps
its direction and its length stays free. A line typed at 0°, 90°, 180°
or 270° gets Horizontal or Vertical instead. The Angle of each next line
of the chain is measured from the line before it.

**Arcs from the Line tool.** Press on the last point of the chain, or,
to start a chain, on the end of a line or an arc, and drag: the Line
tool draws an arc instead of a line, and releases it where you release
the button. The way you drag from the point chooses the arc. Drag along
the curve (within 45 degrees of the way it leaves the point) for a
tangent arc, which continues the curve smoothly. Drag across the curve,
or back, for a normal arc, which leaves the point square to the curve on
the side you drag to. The choice is made once the pointer is a little
way from the point; to choose again, move back over the point and out
again. The preview shows the tangent or perpendicular symbol at the
point. From the end of a spline the arc is always tangent. While you
drag, type the Radius, or press Tab and type the Sweep: the arc keeps
that radius (it becomes the arc's radius dimension) or that sweep, and
the pointer places the rest. After the arc, the chain goes on from its
end. Press Esc during the drag to drop the arc and go on with lines. A
click on the end of a line or an arc, without a drag, starts a chain of
lines there as before.

**Midpoint Line.** Midpoint Line (in the Lines split button) draws one
line from its middle: click the midpoint, then one end. The line runs
as far on the other side, and the midpoint stays a sketch point at the
middle of the line (a Midpoint constraint), so the line stays symmetric
about it when you drag an end or change its length. Type the Length (of
the whole line) or the Angle (from the sketch's x axis) as for a line. A
line drawn level or plumb gets Horizontal or Vertical, and the points
that you click on geometry stay on it.

**Center Point Arc.** Click the center, then the start (or type the
Radius and press Enter), then the end (or type the Angle and press
Enter). The last click sets the direction of the end, and the radius
stays. When you click on a line or another curve and the end of the arc
lies on it, the end stays on it. A typed Radius becomes the arc's radius
dimension. A typed Angle becomes the arc's angle dimension, its sweep
from the start to the end, so that you can change it later, also to 180°
or more and back.

A polygon (Circumscribed, Inscribed or Edge Polygon) stays regular. Its
construction circles keep the sides equal and the corners evenly
spaced. Thus when you drag a corner, the whole polygon rotates, moves or
changes its size, and it does not skew. The same occurs when you rotate
the polygon with Move/Copy (Rotate). MitCad refuses a dimension that
would make the polygon irregular.

A typed Radius becomes a driving dimension and parameter on the
construction circle: the inner circle for Circumscribed Polygon, the
outer circle for Inscribed Polygon. A typed Length in Edge Polygon
dimensions the edge between the first two clicks. The polygon and its
dimension undo together. The Sides count does not add a dimension, and
a size placed only by clicking stays free.

The center and the orientation stay free until you constrain them, as
does a size you have not typed. Fix the center or set its place,
dimension a circle or a side, or make a side horizontal.

**Slots.** A typed Width becomes the diameter dimension of an end arc. A
typed Length of a straight slot becomes a dimension too: the center line
for Center to Center Slot, the distance from the center to an end's
center for Center Point Slot, and for Overall Slot the overall length
from one rounded end to the other, measured along the slot. Thus an
Overall Slot typed as 100 mm by 30 mm shows 100 and the diameter 30; when
you change the width later, the ends stay 100 mm apart and the end
centers move. The slot and its dimensions undo together.

When the second click of Center to Center Slot, Overall Slot or Center
Point Slot is nearly level or plumb with the first (within 6 pixels),
the slot tool shows the Horizontal or Vertical symbol at the middle of
the guide line, as the line tools do. The click then lands exactly level
or plumb, also with a typed Length, and the slot's center line gets
Horizontal or Vertical. With **Add constraints while drawing** off, the
symbol is not shown and no constraint is added.

**Rounded rectangles.** 2-Point Rounded Rectangle and Center Rounded
Rectangle draw a rectangle with rounded corners, as 2-Point Rectangle
and Center Rectangle do. After the first click, a third field, Corner
Radius, follows Width and Height (Tab moves to it). If you do not type a
radius, the tool uses the last radius that you used with it, at first
2 mm. The result is four lines and four arcs that are tangent to them.
The lines are horizontal and vertical, the arcs are Equal, and one
radius dimension sets all four. Change that dimension and all four
corners change. The sharp corners stay as points on the lines, so a
typed width or height measures the whole rectangle from corner to
corner. Thus a rounded rectangle is fully constrained by its width, its
height, its radius and its position. MitCad refuses a radius of half the
shorter side or more, and tells why.

**Printable Circle.** Printable Circle (the last tool in Circles) draws
the outline of a hole that you print lying down: a circle with a pointed
cap, so that the top of the hole needs no support. Place it as you place
Center Diameter Circle: click the center, then click a point on the
circle or type the Diameter. Press Tab to type the Cap Angle, the angle
between the two flanks at the tip of the cap. If you do not type one,
the tool uses the last one that you used with it, at first 90° (each
flank then overhangs 45°); 90° to 120° suits most printers. The result
is one arc and two lines that are tangent to it and meet at the tip,
with a construction line from the center to the tip. Both values become
driving dimensions: the arc's Diameter (Ø) and the angle between the
flanks. Change either and the shape stays closed, symmetric and tangent.
The construction line is vertical, so the tip points along the sketch's
+Y. Thus only the position stays free, as with a dimensioned circle.
To turn the cap while you place it, press Tab once more after the Cap
Angle and type the Rotation: the direction of the tip, counter-clockwise
from the sketch's +Y. For example, 90 points the tip left, -90 right
and 180 down. Each placement starts at 0. The preview turns the arc,
the flanks, the construction line and the tip about the center as you
type, and shows the Rotation as an angle at the center, measured from
the sketch's +Y. The rotation stays with the shape: a tip that points
straight up, down, left or right keeps a Vertical or Horizontal
construction line, and any other direction gets a driving angle
dimension from the sketch's y axis. When you change the Diameter or the
Cap Angle later, the tip keeps its direction. MitCad refuses a
diameter of 0 or less and a cap angle of 0° or less or of 180° or more,
and tells why. The outline is one profile, for example for an Extrude
cut. The tip must point up from the print bed: on a vertical plane, use
a sketch whose +Y points up (Create Sketch makes a new sketch on a
vertical plane upright: its +Y is the design's +Z), or type a Rotation
that turns the tip up.

**Closed splines.** Fit Point Spline draws a smooth curve through the
points that you click. Press Enter or double-click to end it (or
middle-click, with **Middle click accepts** on). To close
it, click its first point again (after at least three points). The
preview shows the closed curve and a ring on the first point when a
click there closes the spline.
A closed spline is one curve without ends. It is smooth where it closes,
with no corner. It is one profile, so you can extrude it. Offset makes a
closed curve around it, and Trim keeps the rest of it between the curves
that cross it.

**Tangent handles on a Fit Point Spline.** A click places a fit point
whose tangent the spline chooses itself (automatic). To set the tangent
of a point as you place it, press where the point goes and drag: the
point stays where you pressed, and the drag sets the direction and the
length of its tangent, which the preview shows with a handle while you
drag. A longer drag makes the curve follow that direction for longer.

- Select a Fit Point Spline (with no tool running) to show its tangent
  handles: a line from each fit point to a round tip on each side (an
  open spline's start and end have one). A solid line with a filled tip
  is a tangent of the point's own, a dashed line with a hollow tip an
  automatic one.
- Drag a tip to change the tangent of its point. The point does not
  move, the curve still goes through all its fit points, and it updates
  while you drag. The two sides of a point stay aligned, so the curve
  stays smooth there. One drag is one step that Undo takes back.
- Double-click a tip to make the point's tangent automatic again.
- Constraints keep acting. Where a Tangent constraint holds an end of
  the spline, the handle changes only the length of the tangent, not
  its direction. Where a Curvature (smooth) constraint holds an end, that
  end has no handle. Splines that you drew before keep their shape.
- Handles take dimensions and constraints too, so a spline can be fully
  constrained without construction lines. With Sketch Dimension, click
  a handle for its length, or a handle and a line, an axis or another
  handle for the angle between them. Horizontal/Vertical takes one
  handle; Parallel, Perpendicular and Collinear a handle and a line or
  another handle; Equal a handle and a line or another handle (their
  lengths); Tangent a handle and a circle or an arc. While these tools run,
  every Fit Point Spline shows its handles. A point's tangent then
  follows its dimensions: change a value and the curve updates, still
  through all its fit points, and a handle's length holds when a
  neighboring point moves. The two sides of a point share one tangent,
  so they cannot be constrained to each other. Where a Tangent
  constraint holds an end, its direction is already set, and only the
  length takes a dimension.
- The round tip of a handle also works as a point. Coincident puts it on
  a point, a midpoint, a line, a circle or another curve; click the tip
  and the other in either order. With Horizontal/Vertical, click a point
  first and then the tip to align the two (a handle that you click first
  becomes horizontal or vertical itself). With Sketch Dimension, click
  the tip and a point, a circle or an arc for the distance from it (from
  the center of a circle or an arc). For the distance of the tip from a
  line, click both, then right-click and choose **Distance** instead of
  **Angle**. The handle moves to the other geometry when it can, not the
  other geometry to the handle. Where a point lies on a tip, the first
  click of Coincident takes the point and the next one the tip. Where a
  tip lies on or beside its curve, click the round tip itself for the
  handle, and the curve beside it for the curve.
- A drag of a tip keeps to the handle's dimensions, as a drag of a
  point keeps to the point's. When a handle length holds the handle, the
  drag only turns it; when a handle angle (or Horizontal, Vertical,
  Parallel, Perpendicular or Collinear to a line, or Tangent) holds it,
  the drag only changes its length. When both its length and its
  direction are held, for example after Auto Constrain, or its tip is
  held on a point, the handle does not move, and the status line says
  why.
- An Equation Curve has no tangent handles: its formulas shape it, and a
  double-click on it opens Edit Equation Curve.
- An Airfoil has no tangent handles either: its values shape it, and a
  double-click on it opens Edit Airfoil.
- Converting the sketch to a 3D sketch keeps the tangents of the end
  points; 3D sketch splines have no tangents at their inner points, so
  those become automatic there.

**Degree and control polygon of a Control Point Spline.** Control Point
Spline draws a smooth curve that its control points pull into shape: it
starts at the first one and ends at the last one, and passes near the
others. Click the control points, then press Enter or double-click to end
it.

- **Degree**, the field beside the pointer, sets how smooth the curve is:
  1 makes straight lines between the points, 2 a quadratic curve, 3 a
  cubic (the default), up to 5 (a quintic). Press Tab to type in it. The
  next Control Point Spline starts with the degree that you chose last.
- A spline of degree *n* needs at least *n* + 1 control points. When you
  end it with fewer, the spline gets one degree less than the number of
  points (three points make a quadratic), and the status bar says so.
- While the sketch is edited, each Control Point Spline shows its control
  polygon: thin dashed lines from one control point to the next, in the
  curve's color but paler. Drag a control point, and the curve and the
  polygon follow. The polygon is a guide: the selection tool does not
  select it, and it is no edge of a profile. A projected edge that is such
  a spline shows one too: the thin dashed line close to the edge is its
  control polygon, and the thicker line is the projected edge itself.
- Each straight segment of the control polygon, from one control point to
  the next, can be dimensioned and constrained like a line: Sketch
  Dimension gives its length or its angle to a line or another segment
  (driving or driven), and Horizontal/Vertical, Parallel, Perpendicular,
  Equal and Collinear take it with a line or another segment. Coincident
  holds a point on it, and Midpoint holds a point at its middle. The
  drawing tools snap onto a segment and to its middle, as on a line, and
  what you draw there is held there. A driving value
  moves the two control points, so the curve changes shape. While a tool
  that takes segments is active, the segment under the pointer and the
  ones you picked are drawn solid. Where a segment lies on the curve (a
  spline of degree 1), the tool picks the segment when it does not take
  the curve; when it takes both, click the same place again to switch
  between the curve and the segment. Points are still picked first; a
  segment lying on the sketch's X or Y axis is picked rather than the
  axis.
- In a 3D sketch, click a segment to pick it (Ctrl or Shift adds more);
  where it lies on its spline, the first click selects the spline and the
  next one the segment. The palette's Length, Delta X, Y and Z, Angle,
  Parallel, Perpendicular, Equal and the axis alignments take it.
- When you insert or remove a control point so that a segment no longer
  exists, the dimensions and constraints on it are removed with it; Undo
  brings both back.
- The same Degree field is in the 3D sketch's Control Point Spline, in
  its palette with the Delta X, Y and Z fields; a 3D sketch also shows
  the control polygons.
- The degree of a spline that you drew does not change afterwards. Fit
  Point Spline has no Degree field: it is cubic.

**Conic Curve.** Conic Curve (Other Geometry, after Ellipse) draws a
smooth curve between two points that bends toward a third one, the
shoulder. Click the start, then the end, then the shoulder: the curve
leaves the start toward the shoulder and arrives at the end from the
shoulder, and dashed lines from both ends to the shoulder show this while
you move the pointer. **Rho** in the panel (0.5 by default) sets how far
the curve reaches toward the shoulder: its middle lies that fraction of
the way from the middle of the line between the ends to the shoulder.
Rho 0.5 gives a parabola, a smaller Rho a flatter piece of an ellipse,
a larger one a fuller piece of a hyperbola. Rho is a number between 0
and 1, or a parameter's name or an expression of parameters: the curve
then follows the parameter.

- The shoulder is an ordinary sketch point. Drag it, constrain it or
  dimension it, and the curve follows. A tangent constraint at an end
  keeps the line to the shoulder in that direction.
- To change Rho later, right-click the conic and choose **Edit Rho**,
  or double-click the conic. The same panel opens with its Rho. The copies
  a sketch pattern makes of a conic, and its mirror image, have the same
  Rho: change it on any of them and they all follow. To give a mirror
  image a Rho of its own, delete its Symmetry constraints first.
- Trim, Break, Split at Point and Extend keep a conic: the piece left is
  a conic on the same curve, with a shoulder and a Rho of its own (a
  number, no longer a parameter). Extend continues along the curve
  itself. Sketch Fillet rounds the corner where a conic ends together
  with a line, a circular arc or another conic: the conic is trimmed to
  the piece of the same conic left at the new arc, and joins it with
  Coincident and Tangent.
- MitCad refuses a Rho outside 0 to 1, two of the points at one place,
  and a shoulder on the line through the ends.

**Insert Point on a spline.** To add a point to a spline, right-click
the spline where the point must go and choose **Insert Point**. You can
also select the spline and then double-click it at that place. This is
one step that Undo takes back.

- A Fit Point Spline gets a new fit point at that place, between its two
  neighbors along the curve. The curve still goes through all its fit
  points. Between the neighbors of the new point, the curve can change
  its shape a little.
- A Control Point Spline gets a new control point, and its shape does
  not change. The control points next to the new one move a little to
  keep the shape. The shape changes only when you drag a point.
- Closed splines work the same way. The existing points keep their
  constraints and dimensions.

**Remove Point on a spline.** To take a point out of a spline and keep
the spline, right-click the point and choose **Remove Point**, or select
only that point and press Delete. This is one step that Undo takes back.

- A Fit Point Spline goes through the rest of its fit points. When you
  remove an end point of an open spline, the next point becomes the end.
- A Control Point Spline loses the control point and changes its shape
  only near it. A point that you inserted and then remove gives back the
  spline as it was.
- The constraints and dimensions of the removed point go with it, and so
  does a tangent at a removed end. The other constraints stay.
- MitCad refuses Remove Point when too few points would remain (two for
  an open Fit Point Spline, three for a closed one, the degree plus one
  for a Control Point Spline), when another curve uses the point too,
  for a projected spline and for a spline that an offset makes. The
  reason shows in the status bar. In these cases Delete deletes the
  point and its spline, as Delete does for any point.

**Equation Curve** (Create, after the splines) draws a curve from
formulas, such as an involute for a gear tooth, a spiral, a cam curve or
a parabola. The formulas use the design's parameters, so the curve
follows when a parameter changes. Choose the Mode:

- **Explicit: y(x)**: y as a formula of x, for x from Start to End.
- **Parametric: x(t), y(t)**: x and y as formulas of t, for t from Start
  to End.
- **Polar: r(t)**: the distance r from the sketch's origin as a formula
  of the angle t, for t from Start to End.

Type each formula in its field. Typing a name lists the parameters, and
the fx button opens Edit Formula, which colors the formula and shows its
value. Inside a formula, x and t are plain numbers: x is in the design's
length unit, and sin, cos and tan take t in radians. A formula gives a
length, or a plain number in the design's length unit. Start and End are
lengths for an explicit curve, angles for a polar curve and plain numbers
for a parametric curve; they can use parameters too.

**Variable** makes x or t a Length or an Angle instead of a Plain
number. Inside the formulas it then has its unit: with t a length,
`t^2 / (10 mm)` is a length, and `20 mm + t / 5` adds two lengths. Start
and End follow the variable: lengths for a length, angles for an angle.
An explicit curve's x can be a length, a polar curve's t an angle, and a
parametric curve's t either. A curve imported from a `.solidcraft` file
whose variable is a length keeps its formulas this way.

MitCad draws a smooth curve through points that it places on the
formulas, as many as keep the curve within the Tolerance (0.01 mm by
default), up to 200. If 200 points are not enough, MitCad makes the
curve and tells you how far it is from the formulas. A curve that ends
where it starts is closed and smooth there. The preview shows the curve
while the panel is open, and OK makes it.

The curve's points are fixed: you cannot drag the curve out of shape.
You can join other curves to its ends, for example lines that close a
profile. When a parameter changes, the curve moves to its new shape and
the joined lines follow. To change the formulas, the range or the
tolerance, double-click the curve, or right-click it and choose **Edit
Equation Curve**. Its ends keep their joins. If you trim or break the
curve, it becomes an ordinary spline without formulas. It also becomes one
when it goes into a [sketch block](#sketch-blocks).

MitCad refuses a formula that it cannot read, a parameter name that the
design does not have, a formula without a finite value somewhere in the
range (such as sqrt(x) for a negative x), and a range whose End is not
past its Start. A profile curve that crosses itself is refused, because it
cannot bound a profile; turn on Construction to make it anyway.

*Example: an involute.* Add the parameter `r = 10 mm` (the base
circle's radius). In Equation Curve choose Parametric, type
`r*(cos(t)+t*sin(t))` for x(t) and `r*(sin(t)-t*cos(t))` for y(t), and
set Start to 0 and End to 1.2. The curve starts on the base circle at
(10, 0) and unwinds from it. Change `r` and the involute follows.

*Example: a spiral.* Add the parameters `a = 2 mm` and `b = 1 mm`. In
Equation Curve choose Polar, type `a + b*t` for r(t), and set Start to
0° and End to 720°. The curve is a spiral of two turns that starts
2 mm from the origin and moves 2π mm outward on each turn.

**Airfoil** (Create, after Equation Curve) draws an airfoil section and
keeps it as one object: it follows its values, and you can open it again
and change them. The section is a standard one, or it comes from a file of
coordinates.

**Profile**

- **Designation** takes a NACA code, `NACA 2412` or only `2412`, and
  also those of [the other NACA families](#naca-airfoil-families), such as
  `23012` and `63-212`. It fills in the values below it. When you change one of
  them, the designation shows the code of the new values, or *Custom*.
- **Camber**, **Camber Position** and **Thickness** are in percent of the
  chord: type `12 %` or `0.12`. A value without the percent sign is the
  fraction, so 12 would be 1200 %. With a camber of 0 % the section is
  symmetric. The values can have decimals, such as `12.5 %`.
- A designation leaves the formulas that you typed in these fields. When
  one gives another value than the code, a line says so, and **Replace
  Formulas** puts the numbers of the code in their place.
- **Trailing Edge** is **Standard** (the thin blunt edge that the code
  defines, closed by a line), **Sharp** (the surfaces meet in a point) or
  **Custom Thickness**, whose **Edge Thickness** is a length.

**Position**

- **Chord Length** is the length from the leading to the trailing edge.
- **Incidence Angle** turns the section, and a positive angle raises the
  leading edge. **Pivot** is the point of the chord that stays in its place: 0 %
  the leading edge, 25 % the quarter chord, 100 % the trailing edge.
  **Position X** and **Position Y** are where that point is in the sketch.

The preview shows the section while the panel is open. OK makes it, and
Cancel leaves neither curves nor parameters. The upper surface, the lower
surface and the line of the trailing edge close one profile, ready for
Extrude, Loft and the other features. The chord is a construction line,
with points at the pivot and at the quarter chord. You can constrain and
dimension other geometry to the section's curves, to their ends and to
these points.

Every value is a parameter, also when you type a number. It takes a
formula, the name of another parameter, or `name = value` to give it a
name that you can use elsewhere.

To change the airfoil, double-click any of its curves, or right-click one
and choose **Edit Airfoil**. The curves stay the same curves, so the
features, the constraints and the dimensions made on them follow. The
values hold the airfoil: you cannot drag, move, scale, trim or fillet it,
and it cannot be in a pattern, a mirror or a block. A copy of it is
ordinary curves, and **Convert to Unlinked Sketch Geometry** makes the
airfoil itself ordinary curves. When you delete one of its curves, the
whole airfoil goes.

MitCad refuses values that give no section, such as a chord of 0, a
thickness of 0 %, or a camber and a thickness so large that the section
folds over itself, and says what is wrong. The airfoil that you had stays. When a formula or a parameter leads to such a value later, the
sketch shows the reason and keeps the airfoil's values, so you can correct
the parameter.

To take the section from a file of coordinates, set **Profile Type** to
**Airfoil File** ([An airfoil from a file](#an-airfoil-from-a-file)).

*Example: a wing section with named values.* In Airfoil type `Chord = 300
mm` for the chord length and `Thickness = 12 %` for the thickness, and click
OK. Extrude the profile. In another sketch give a dimension the value
`Chord * Thickness`: it is 36 mm, the greatest thickness of the section.
Change `Chord` to 400 mm in Edit Parameters. The section and the extrusion
follow, and the dimension is 48 mm.

*Example: a loft between two sections.* Make a construction plane 500 mm
from the plane of the first sketch and a new sketch on it. There start
Airfoil, type `0012` for the designation and `Chord / 2` for the chord
length, and click OK. Then select the two profiles in Loft: the body runs
from the first section to the symmetric one of half its chord, and both
follow `Chord`.

**Trim** (Modify) removes the piece of a curve that you click, up to
the curves that cross it and the sketch points that lie on it: a lone
point that you placed on the curve, or the end of another curve that
touches it. The curve's own points never cut it: its ends, its center,
or the fit points of a spline. The center of another curve does not cut
it either: a line through the center of a circle is cut where it
crosses the circle. As you move the pointer, the piece that
Trim removes is shown in red, and the click removes exactly that piece.
A curve with nothing that cuts it is removed completely. A circle, an
ellipse or a closed spline needs at least two cuts; with fewer, it is
removed completely. The new ends obey these rules:

- If a new end lies on the end of another curve, or on any existing
  point, the end joins it. Thus when you trim both curves at a crossing,
  one after the other, they end in one point. This also works where two
  curves touch (are tangent). A point that cuts the curve becomes its
  new end, and its coincident constraint on the curve is removed, as the
  end now holds it there.
- If a new end joins a curve that it meets tangentially, the two curves
  get a tangent constraint, as when you draw tangentially. A tangent that
  held the removed piece's end to a curve that no longer touches the
  trimmed curve is removed in its place. Thus when you trim a slot's arcs
  where they touch the sides of a second slot, the arcs stay tangent to
  the sides, and no stale tangent to the old top is left.
- If a new end lies in the middle of a curve, the end stays on that
  curve.
- A projected point holds the new end with a coincident constraint.
- If the curve has a copy that Mirror made (or a symmetric constraint
  holds it and another curve as whole curves), only the curve that you
  click changes, and the copy stays where it was. The symmetric
  constraint moves to a construction line or arc along the whole curve as
  it was before the trim, so the copy stays held and still follows when
  you change the original. A circle that becomes an arc keeps its center
  symmetric to the copy's center, and its radius equal to the copy's.

To remove several pieces at once, hold the left mouse button and drag
across them (press **T** or choose **Trim** first). While you drag, Trim
shows the path of the pointer and marks every piece that it crosses or
passes over. When you release the button, all the marked pieces are
removed, by the same rules as a click, and Undo takes them all back in
one step. A piece that you pass over more than once is removed once. A
press that does not move more than a few pixels is a click: it removes
only the piece where you pressed, when you release the button. The drag
can also start on a curve; nothing is removed before the release. Press
**Esc** before you release the button to cancel the drag: the marks go
away and the release removes nothing. When Trim is not active, a left
drag from empty space selects with a window as usual.

Trim also cuts the lines and arcs that Offset made. They stay linked to
their source until you change their shape: when you trim one of them,
all the copies of that offset first become ordinary sketch geometry, and
the status line tells you that *the offset is no longer linked to its
source*. The copies keep their shapes, the points they share and your
constraints, and where two copies ran smoothly into each other they get
a tangent constraint. The source does not change. After that, the copies
no longer follow the source, and MitCad does not make them again, so the
piece you trimmed stays away. Extend, Sketch Fillet and Chamfer on an
offset's copy do the same. Undo takes back the trim and the link in one
step.

**Extend** (Modify) extends a curve at one end. The extended end obeys
these rules:

- If the end reaches the end of another curve, or any existing point,
  the end joins it.
- If the end reaches the middle of a curve, the end stays on that
  curve.
- A projected point holds the extended end with a coincident
  constraint.
- The end keeps its point, its constraints and its dimensions. But the
  dimensions of its length do not stay. A distance to the end measures
  the new place.
- A curve that has a copy made by Mirror is extended alone, as with Trim:
  the copy stays where it was, held by a construction line or arc along
  the curve as it was before.

**Break** (Modify) splits a curve where the curves around your click
cross it and at the sketch points around your click that lie on it, as
Trim cuts it, and keeps every piece. A line crossed by two other lines
becomes three lines, a circle crossed by two lines becomes two arcs, and
a circle with two points on it becomes two arcs that end at those
points. As you move the pointer, the piece between the cuts is
highlighted and the split points are marked; Break splits at exactly
those points. **Split at Point** (Modify) splits a
curve at the point you click. It snaps to an existing point, the middle
of a curve or a crossing; an existing point becomes the shared end of
the two pieces. Both tools stay on for the next click; Esc ends them.

- The pieces share one point at each split. The pieces of a line stay
  on one line (collinear), the pieces of an arc stay on one circle, so
  the pieces move together when you drag one of them.
- A constraint or a dimension on an end of the curve stays on the piece
  with that end. A point on the curve stays on the piece it lies on, and
  a tangent stays on the piece that touches the other curve. A radius
  stays on the first piece, and the other pieces follow it.
- A midpoint constraint on the curve is removed, because no piece has
  the old middle. The length dimension of a line becomes a driven
  dimension of the distance between the old ends. The status line tells
  you what was removed or changed.
- A closed curve needs two cuts for Break (crossing curves or points on
  it); Split at Point does not open a closed curve. A projected curve must be freed with Convert to
  Unlinked Sketch Geometry first. An offset's or a pattern's curve
  becomes ordinary sketch geometry first, as with Trim.
- Split at Point at a point where curves meet (a joint) separates the
  curves there, as deleting the joint's Coincident symbol does (below).
  At the free end of a curve, where no other curve ends, Split at Point
  says that the curve already ends there and nothing is joined there.

A Coincident constraint between the ends of two curves makes the two
ends one point, as if you had drawn both curves from that point. Thus
Offset and chain selection see the corner as joined. If one end is
fixed, MitCad keeps that end. MitCad removes a distance between the two
ends. A point and a curve, a center, a lone point or a projected point
stay a coincident constraint.

Every point where the ends of two or more curves meet shows the
Coincident symbol, whatever joined the curves: a Coincident constraint,
drawing a curve from the end of another, Extend, Trim or Split at Point.
To separate the curves again, select that symbol and press Delete, or
right-click it and choose Delete, or click the point with Split at
Point. Each curve except the first then gets an end of its own at the
same place, in one undo step, so that you can drag a curve away alone.
The separated ends lie on top of each other: press close to the corner
on the side of the curve whose end you want to move, and that curve's
end is dragged; press farther along a curve to drag the whole curve.
Corners of designs saved by older versions, which showed no Coincident
symbol where two curves shared an end, show it now and separate the
same way.
A constraint or a dimension on the point goes with the end of the curve
that it names (for example a tangent between the second curve and
another curve); the others stay on the first curve's end. The status
line tells you what moved and what stayed. Where the ends are separate
points that a Coincident constraint holds together (older designs,
imports, projected points), delete that constraint, or use Split at
Point, which removes it. The points of projected geometry, of an offset
that follows its source, of a pattern or of a block show no such symbol:
free them first. A sketch with more than 500 such points (a drawing
inserted from a DXF file has one at nearly every corner) shows the symbol
only at the ends of the curves and points you select, so that the
symbols do not cover the drawing: select a curve to see and delete the
symbols at its ends.

**Sketch Fillet** (Modify) rounds corners of lines, circular arcs,
elliptical arcs and conics with arcs that are tangent to both curves.
Select what to round in Curves or Corners:

- Two lines: the corner where they meet.
- A line and an arc, two arcs, or a conic and a line, an arc or another
  conic: the corner where they end together.
- A line and an elliptical arc, for example the chord and the arc left
  when you trim an ellipse with a line: the corner where they end
  together. If they end together at both ends, select the corner point
  to round one corner, or the corner points or both curves to round both.
- More curves, for example a whole rectangle or a whole profile of
  lines and arcs (also selected with a window): every corner where two
  of the curves end together. Where a line runs smoothly into an arc
  (tangent), there is no corner to round.
- Corner points: the corner of the two lines or arcs that end at each
  point. If a line and an arc end together at both of their ends, as in
  a half circle, select the corner point.
- A corner where a curve's end is held on the other curve right next to
  that curve's own end, as Trim leaves corners, counts as a corner too,
  also between two lines. Select either end point or the two curves.

Each corner gets an arc on the side where the two curves enclose the
corner. One radius dimension sets them all, and the other arcs are
Equal to the first. Undo takes back all the corners in one step. The
sharp corner stays as a point on both curves, and a length dimension of
a line becomes the distance to that point, so the dimensions keep their
meaning. Midpoint constraints are kept too: a Midpoint on a rounded line,
the line's midpoint used by another constraint, and an Equal length with
another line move to a construction line along the whole side, from
corner point to corner point, so a point held at the middle of a side
stays where it was. An arc that is rounded keeps its center and radius, and an
elliptical arc keeps its ellipse (its center and axes). An arc that has a
copy made by Mirror (or a Symmetry with another arc) is rounded alone, as
with Trim: the copy stays where it was, held by a construction arc along
the arc as it was before, so you can round the copy's corners too. If the radius
does not fit on a curve, MitCad names the curve and the largest radius
that fits; nothing changes. Whole circles, whole ellipses and splines
cannot be rounded.

**Sketch Chamfer** bevels corners of lines with a straight line. Select
what to bevel in Lines or Corners, as for Sketch Fillet but lines only:

- Two lines: their corner, also where they would meet if extended. The
  first line you pick takes Distance.
- More lines, for example a whole rectangle (also selected with a
  window): every corner where two of the lines end together.
- Corner points: the corner of the two lines that end at each point,
  also a corner as Trim leaves it.

Choose the Chamfer Type: Equal Distance, Distance and Distance 2, or
Distance and Angle (the angle from the line that takes Distance). Except
with exactly two lines, Distance goes on the line from which you turn
counter-clockwise (seen from the front of the sketch) by less than half
a turn to reach the other line, for example the bottom line of a
rectangle's lower left corner. To swap the two sides of some corners,
pick their corner points in Flip Corners. The first corner gets the
dimensions; each other corner gets the same dimensions as expressions
naming the first corner's parameters (for example `d4`), so changing
the first changes them all, and each can still be edited on its own.
Undo takes back all the corners in one step. As with Sketch Fillet, the
sharp corner stays as a point on both lines, a length dimension becomes
the distance to it, and Midpoint constraints and Equal lengths of the
beveled lines are kept on a construction line along the whole side, so
nothing else in the sketch moves. MitCad checks every corner
before anything changes: a corner of a line and an arc, a point where
three lines end, parallel lines, or distances that take all of a line
(MitCad names the line's length) are refused, and nothing changes.

**Blend Curve** (Modify) joins the ends of two curves with a smooth
spline. Pick Curve 1 and Curve 2, each near the end to join: a marker
in the input's color, labeled End 1 or End 2, shows the end that is
taken as soon as that curve is picked, and a dashed ring shows the end a
click on the curve under the pointer would take. What to pick next is
written under the panel's title. Choose the Continuity:

- **Tangent** (the default): the blend leaves each curve in the curve's
  own direction, with no corner.
- **Curvature**: the blend also bends as much as the curve does where it
  joins, so the join looks even smoother.

The preview shows the blend while the panel is open, and OK makes it.
The blend ends at the curves' own end points and keeps a Tangent or
Curvature constraint at each end. When you later move a curve, change
its dimensions or edit the sketch, the blend stays joined and smooth.
If you delete a curve, its constraints with the blend go with it.

You can blend lines, arcs, elliptical arcs and open splines, also
projected ones; a projected end stays where it is. Pick the same curve
twice to close the gap between its two ends. Circles, ellipses and
closed splines have no end to blend, and MitCad says so, as it does when both
picks are at the same end or the ends already meet.

Curve 1 and Curve 2 also take an edge of a body: a straight or curved
edge of a solid, or an open edge of a surface body (an edge along the
border of a surface, such as the top edge of a surface extruded from a
single sketch line). Click the edge near the end to join. OK projects the
edge into the sketch, as Project does, and joins the blend to the end of
that projection nearer your click. The projection and the blend are one
undo step. The projection follows the edge when the design changes,
unless Preferences › Sketch › Link projected geometry by default is off.
An edge that you see end on projects to a point, which has no end to
join, and MitCad says so.

**Convert to Curve…** (Modify, after Blend Curve) replaces a path of
joined pieces with one smooth spline you can edit. Double-click a piece
to select the whole path (or select its pieces one by one), then start
Convert to Curve. A path is two or more joined lines, arcs, elliptical
arcs, open splines and conics in any mix, open or closed into a loop (a
slot of two lines and two half circles, for example), picked in any
order. The preview shows the spline while the panel is open, and the
panel shows how far the spline is from the path at most (the measured
deviation), the tolerance in use and the spline's control points; Cancel
leaves the pieces as they were, and OK makes the change as one step you
can undo.

- **Tolerance** is how far the spline may be from the path. Left empty
  it is Auto, 5% of the median length of the pieces. When no smooth
  curve stays that close, the pieces stay and MitCad says how far off the
  closest curve is: raise the tolerance or convert fewer pieces.
- **Maximum Control Points** (4 to 60) caps the spline's control points;
  left empty it is what the pieces need plus three. A higher value can
  meet a tighter tolerance, a lower one gives a simpler curve; when the
  fit under it misses the tolerance, MitCad says how far off it is.
- **Keep Originals** keeps the pieces as construction geometry, with
  their constraints and dimensions, beside the new spline, for reference.
  Other curves on the points between the pieces, constraints that tie
  them to other geometry and dimensions on them then no longer stop the
  conversion. The spline is fitted once: changing the originals later
  does not change it, unless it is Linked.
- **Linked** (with Keep Originals) makes the spline follow the kept
  pieces: change a dimension of a piece, drag or constrain it, and the
  spline is fitted again with the same settings, keeping its identity.
  Dragging or moving the spline moves its pieces. Its own points cannot
  be edited and it takes no constraints or dimensions of its own (edit
  the pieces, or unlink it); its end points are the pieces' and take
  constraints as before. Trim, Extend, Fillet, Chamfer and Split on the
  spline, and Delete, Trim, Split, Fillet or Chamfer on a piece, first
  unlink it, in the same undo step. Deleting the spline deletes the other
  splines made with it (Keep Sharp Corners). **Edit Convert to Curve**
  (double-click the spline, or its right-click menu) opens these settings
  again: OK fits the spline again with them; a change the fit cannot
  meet, or one that would split the pieces into other curves, keeps OK
  disabled and says why. **Convert to Unlinked Sketch Geometry** makes it
  an ordinary spline. When the spline cannot be fitted again after a
  change of the pieces (or Keep Sharp Corners would now split them
  elsewhere), the change stays, the spline keeps its last shape with its
  ends on the pieces, and the Sketch Palette warns that it no longer
  follows its original pieces, with Edit Convert to Curve and Convert to
  Unlinked Sketch Geometry under the warning; the next change that fits
  clears it.
- **Keep Sharp Corners** (open paths) keeps the joins where the path
  turns by more than **Corner Angle** (30° by default): each stretch of
  two or more pieces between corners becomes a spline of its own, leaving
  and arriving in the direction of its end pieces at the corner, and a
  single piece between two corners stays as it is.
- **Start** and **End** set separate conditions for an open path whose
  pieces share their end points. The path follows the first picked piece
  from its start to its end. **Position** puts the spline on the point.
  **Tangent** also keeps the direction of the end piece there. **Auto**
  chooses Tangent where the end piece is tangent to other geometry, and
  that Tangent constraint then holds the spline.
- **Show Curvature** draws the Curvature Comb of the previewed spline, so
  that you can see how evenly it bends; it changes neither the spline nor
  the numbers.
- The spline keeps the path's two end points, so curves and constraints
  attached there stay attached. A closed loop becomes a closed spline
  that stays smooth where it closes, and its profile can still be
  extruded.
- Without Keep Originals, the points between the pieces go. MitCad
  refuses, and changes nothing, when another curve meets the path at such
  a point, when a constraint or a dimension ties the path to other
  geometry, when a piece is fixed, projected or part of a pattern, an
  offset or a block, or when a later feature uses the path or a profile
  it bounds (the last also with Keep Originals). Delete what holds the
  path first, then convert, or keep the originals. Constraints between
  the pieces themselves, such as a Horizontal on one line, go with the
  pieces.
- One path at a time: pieces that fork or do not join are refused, as
  are a single piece, circles and closed splines.

**Simplify Spline…** (Modify, after Convert to Curve, or a spline's
right-click menu) removes the points a spline does not need to keep its
shape: splines from Insert DXF, Insert Points or many clicks often have
more points than their shape needs, which makes them hard to edit and can
put small wiggles into faces made from them. Select one spline, open or
closed, through fit points or by control points, and start Simplify
Spline. The spline stays the same curve in the sketch, with the same
kind and degree; only points go, one at a time, each time the one whose
removal changes the shape least, while the spline stays within the
tolerance of its original shape. The preview shows the simplified spline
with the original dashed behind it, and the panel shows the points
before and after and how far the result is from the original (the
measured deviation) beside the tolerance. Cancel leaves the spline as it
was; OK makes the change as one step you can undo.

- **Tolerance** (0.01 mm) is how far the simplified spline may be from
  the original. A larger tolerance removes more points.
- **Keep Constrained Points** (on) keeps points with a constraint or a
  dimension, fixed points and fit points with their own tangent. Turned
  off, they may go too, and the panel lists the constraints and
  dimensions that would go with them before you press OK.
- **Keep End Directions** (on) keeps the directions in which an open
  spline starts and ends; a spline through fit points then gets its own
  tangents at its ends.
- **Show Curvature** draws the Curvature Comb of the previewed spline.
- Always kept: the ends of an open spline, the point where a spline by
  control points closes, points other curves use, and the corners of a
  spline by control points with their directions.
- When nothing can go (the spline has the fewest points it can have,
  every point is kept, or no point can go within the tolerance), the
  panel says why and OK changes nothing.
- MitCad refuses, and changes nothing, for a projected spline, an
  offset's spline, an equation curve, an airfoil, a fixed spline and a tolerance of 0
  or less, and when the sketch, solved again, would hold the spline
  further from its original than the tolerance. A spline of a sketch
  pattern becomes plain sketch geometry, as with Remove Point.

**Extend to Meet** (Modify) extends or shortens two curves to the point
where they meet, so that they end in one shared corner: two lines, a
line and an arc, or two arcs. Click the first curve, then the second,
each on the part you want to keep. While the pointer is over the second
curve, the preview shows both curves as they will be and marks the
corner. The tool stays on for the next pair; Esc drops the first pick,
then ends the tool.

- The curves meet where their whole lines and circles meet, also beyond
  their ends: a line that is too short is extended, and a line that
  crosses the other curve is cut back to it. The part you clicked stays.
- A line and an arc, or two arcs, can meet at two points, and an arc can
  reach a point in its gap either way round. The preview first shows the
  result nearest your clicks; press Tab to see the next one and
  Shift+Tab to go back, then click the second curve to make the one
  shown.
- The two ends become one point. Constraints on the curves stay, and a
  length dimension takes the new length. A midpoint constraint on either
  curve is removed, because the middle moves. Where a line touches an
  arc's circle, the two are held tangent.
- Curves that never meet are refused: parallel lines, lines on one line,
  a line that misses an arc's circle, and arcs whose circles do not reach
  each other or share a center. A projected curve must be freed with
  Convert to Unlinked Sketch Geometry first; the message says whether it
  is the first or the second curve you clicked. A line you drew exactly
  over a projected line looks the same as it, and a click there may pick
  the projected one: select the projected curve, convert it, and run
  Extend to Meet again. An offset's or a pattern's curve becomes ordinary
  sketch geometry first, as with Trim.

**Offset** (Modify) copies a chain of curves at a distance. With Chain
Selection, a click on one curve also takes the curves that are joined
to it end to end. Linked curves projected from a sketch also join where
they share a source endpoint. Linked body edges join where they share a
vertex on the same body. The projections keep following their sources.
A curve you drew also joins a projected curve where a Coincident
constraint holds its end at the projected curve's end: the two ends stay
two points, but Offset, its preview and Chain Selection take them as one
corner, and the offset keeps following the projection. Two ends that only
lie at the same place, or whose Coincident is inactive, do not join.
Sometimes a curve lies on another curve, for example
the edge that two projected faces share, or an edge that an earlier
version of MitCad projected again after its face. Offset then uses the curve of the two that is joined to the other
curves, so that the whole outline is offset. If you select both curves,
Offset uses one of them, and the panel tells which. If the curves are
not one chain, the panel tells why: two ends at the same place that are
two points (a Coincident constraint joins them), two ends held by a
Coincident that is inactive (turn it on), or three curves that end at
one point. If an open chain stops where another curve ends on a
point of its own, the panel tells that too.

**Maintain Source Construction Mode**, at the top of the panel, makes the
copy of a construction curve a construction curve (dashed, outside the
profiles) and the copy of an ordinary curve an ordinary curve. Off (the
default), every copy is an ordinary curve. Where copies of two curves
become one (a round corner's arc, or two lines whose copies run on along
each other), that copy is construction only when both curves are. The
check stays as you left it on the last OK of a new offset, also in other
designs and after a new start; Cancel does not change it. For an offset
made with it on, when the offset is made again (Edit Offset, or a source change that makes a copy vanish
or come back), each copy that stays keeps its mode, also one you changed
with Construction (X); a copy that comes back takes its curve's mode
again. The copies on the other side of a Two Sides or Symmetric offset,
also those Edit Offset adds, follow the same choice. Changing a curve to
construction later does not change its copy.

**Corners** chooses how the copies meet where the chain turns away from
the offset, at the outside of a bend: **Sharp** (the copies meet where
they cross) or **Round**: an arc about the corner of the original, its
radius the distance, joins the two copies and touches both. This holds
where two lines, a line and an arc, or two arcs meet at an angle; where
they meet smoothly (tangent), the copies meet smoothly too.
A rounded outline at a distance round a triangle is one Offset with
Round. The arcs need no dimension of their own: they follow the distance
when you change it with Edit Offset, which shows the offset's Corners and
can change them. Corners at the inside of a bend stay sharp.

**Direction** chooses where the copies go. **One Side** (the default)
copies the chain to the side **Flip** picks. **Two Sides** copies it to
both sides at once: **Offset Distance** on the side Flip picks and
**Offset Distance 2** on the other side, each a distance or an expression
of its own. **Symmetric** copies it to both sides by one distance:
**Offset Distance** is the distance from the chain to each copy. The
preview shows both copies, OK makes them in one step and one Undo takes
both back. If one side cannot be made, for example a circle offset inward
by more than its radius, the panel says whether it is the first or the
second side, and nothing is made. Both copies follow the chain and use the
same Corners. **Edit Offset** on a curve of either copy opens the two
together: Offset Distance is the distance of the copy you picked and
Offset Distance 2 the other copy's, so changing one leaves the other as it
is; a Symmetric offset shows one distance and changes both. Edit Offset
can switch the two between Two Sides and Symmetric, and Flip swaps the
sides. Its Direction also offers One Side, which keeps the copy you picked
and removes the other, and on an offset to one side Two Sides or Symmetric
adds the copy on the other side with the same Corners; each switch is one
step that one Undo takes back. If the new copy cannot be made, the panel
says that the second side cannot be offset, and nothing changes. When one copy no longer follows the chain (Trim on it, or Convert to
Unlinked Sketch Geometry), the other stays an offset to one side.

**Constrain to Source** (on by default) keeps the copy at its distance
from the chain: it follows the chain, and Edit Offset changes it. Turn it
off when you want the copy only as a starting shape: OK makes the same
curves, but as ordinary sketch geometry you can drag and edit at once,
without the offset's dimensions, its construction lines across arcs or
the tangent constraints at its round corners. The curves of each copy
still share their corner points, and each arc gets a center of its own;
changing the chain or its dimensions afterwards leaves the copy where it
is. This is the same as Offset followed by Convert to Unlinked Sketch
Geometry, in one step and without the tangent constraints.

To delete a copy that follows the chain, select all of its curves (its
corner arcs too; its points may be selected with them) and choose
**Delete**, **Cut** or the context menu's **Delete**: the copy goes in one
step that one Undo takes back, and the chain and the rest of the sketch
stay. A copy of a chain with a spline or an ellipse, which MitCad makes
again from the chain after every change, does not let one of its curves
or points go alone: MitCad says that it follows an offset and asks you to
select all of the offset's curves, or to use **Convert to Unlinked Sketch
Geometry** first, after which its curves can be deleted one by one.

**Geometry Type** chooses what the copy is: **Normal** (the default)
curves, or **Construction** curves, which, like curves you set with
Construction (X), are never part of a profile. It applies to the whole
copy, its corner arcs and splines too, with Constrain to Source on or
off. A construction offset that follows the chain stays construction
when MitCad makes it again (the chain changes, or Edit Offset changes
its distance, Corners or Direction; a copy that Edit Offset adds on the
other side is construction too). An offset of a face's automatic outline
outward makes the band between the outline and the copy a profile; a
construction offset leaves the outline's profiles as they were.

An offset of lines, arcs and circles holds its distance with a dimension
at every curve: between each line and its copy, and along a construction
line across the gap at each arc or circle. The sketch shows one sketch
dimension label of them for each distance: one for One Side and
Symmetric, two for Two Sides (one per side). The label is on a line
where the chain has one, else across an arc or circle. It is drawn
in sketch mode, with Show Dimensions on the finished sketch and on the
printed sketch, and it is the label you click to use the distance in
another command's value field.
Double-click it to type a new distance: the whole offset follows, as
Offset Distance in Edit Offset changes it (both sides of a Symmetric
offset). The other dimensions of the offset stay in the sketch and keep
it solved; they are not drawn. Dimensions you add yourself are drawn
each with its own label, also when they use the same value or
parameter.

An offset of an ellipse, an elliptical arc or a spline, of a chain with
one of them, or of the copy of such an offset has the same labels: one
for One Side and Symmetric, two for Two Sides. MitCad computes its curves
from the source, so its label is not a dimension of the sketch. It stands
across the gap between the source and the copy and shows the offset's own
distance: an offset of 5 mm from a copy that is 7 mm outside an ellipse
shows 5, not 12. Double-click the label, or the Offset's step in the list
of work steps, to type a new distance; one Undo takes the change back. You
cannot move or delete this label, or make it driven. To delete the offset,
select all of its curves.

When the offset goes toward the inside of a bend, some curves of the
copy can vanish: an arc whose radius is smaller than the distance, or a
short curve whose neighbors' copies cross before they reach it. Offset
leaves those curves out and cuts or extends the copies on either side to
where they cross, so the copy is the clean outline on its side. For
example, a hexagon with 2 mm rounded corners offset 2 mm or more toward
the inside gives a hexagon with sharp corners. The preview shows the
result as you type the distance, and the panel names the curves that
vanish as a note, for example *corner arcs c4 and c7 vanish at this
distance*. An open chain keeps its ends. If the copies on either side do
not meet, for example the parallel sides of a slot offset inward past
the radius of its ends, the panel names the curve that vanishes and the
offset is not made.

If you offset a closed outline inward farther than fits, for example a
triangle past the radius of the largest circle inside it, nothing is left
of it. MitCad then makes no offset and says *nothing is left of the outline
at this distance*; point at the message to see the outline in the view. The
same message appears when you later type a larger distance, change a
parameter or make the source smaller. A design that was saved with such an
offset shows it as an error of the sketch: give the offset a smaller
distance with Edit Offset, or delete it.

When you later change the distance with Edit Offset, or change the
source curves, so that other curves vanish or come back, MitCad makes
the offset again. The copies that stay keep their names, so dimensions,
constraints and profiles that use them keep working. A copy that comes
back gets a new name. If you had put a constraint or dimension on a copy
that vanishes, MitCad removes it and tells you which. This also happens
when the distance is a parameter you change in the parameters table, or
when projected curves follow a changed body: the sketch shows the offset
made again, and the timeline's information names the curves that
vanish.

The copy of a chain with a spline or an ellipse is computed from its
source: it takes two constraints of its own. **Coincident** holds a point
of the sketch on one of its curves or at its end, and **Tangent** holds a
circle or an arc of the sketch tangent to one of its curves (not to a
round corner). The circle touches the copy on the side it is on, where it
is nearest the copy, within the part of the copy you picked, and stays
tangent when you change the source or the distance. If after a change
the circle could no longer touch that part of the copy, for example
because the circle is fixed, the change is refused and nothing moves. For
other constraints and dimensions, constrain the source.

You can offset such a copy again, for example an ellipse by 10 mm and the
copy by 5 mm more. The second copy follows the first one: it changes when
you change the first distance, the ellipse or the spline, and dragging it
moves them. If you remove the first offset but keep its curves, the second
copy follows those curves. When the first copy has a sharp point because
it went inward past the tight ends of an ellipse, the second offset cannot
go outward round that point: MitCad asks you to offset the original curve
instead.

The same holds for parts of the copy away from the corners: if the copies
of two walls of a narrow neck pass each other, the walls are left out and
the curves on either side meet. If a narrow notch in a straight side
closes, the two pieces of the side become one line. A closed outline
whose copy falls apart, for example across a waist narrower than twice
the distance, gives one offset with two separate outlines: a dog bone
offset inward past its waist gives two rectangles. The panel tells you
in a note. Each outline is fully constrained when its source is.

An open chain falls apart the same way: where the copies on either side
of what vanished do not meet, the copy ends on both sides and the offset
keeps both parts. If a narrow notch in a circle closes, the two arcs of
the circle become one, and a circle with one notch gives a whole circle.
If the copies of two walls cross each other inside a narrowing neck, for
example a dog bone whose waist is a trapezoid, the copy is split where
they cross and the part beyond is trimmed, so no copies cross. If a part
of the outline is too small to keep any copy of its own, for example a
lobe of a dog bone narrower than twice the distance, the offset leaves
it out, keeps the rest and tells you in a note, for example *the offset
leaves out c5, a part too small for this distance*.

If you offset the copy again, and the first offset later changes so that
some of its curves vanish or come back, MitCad makes the second offset
again from the first one's new curves.

A copy starts with its ends across from the source's ends. The ends of
an open chain's copy that nothing else holds (no corner of the offset,
no constraint, no dimension) are free: the sketch counts them among its
degrees of freedom, and you can drag them. A dragged end stays where you
leave it: on the copy of an arc it keeps its angle from the source's
end, on the copy of a line its distance along the line from the source's
end. When the source changes, for example its arc grows or shrinks with
a parameter or its projection follows a changed body, an end you did
not drag follows the source's end, and a dragged end keeps its angle or
distance from it. To hold an end for good, constrain it, for example
with a Coincident to an axis.

The copies stay linked to their source until you trim, extend, fillet or
chamfer one of them, convert one of them with Convert to Unlinked Sketch Geometry,
or delete the offset. Then all the copies of that offset become ordinary
sketch geometry: they keep their shapes, but they no longer follow the
source and MitCad does not make them again.

**Rectangular Pattern** (Create › Patterns) copies the curves and points
of Objects in rows and columns. The first direction is Direction: a line
of the sketch that you pick, or the sketch's x or y axis (click the axis
anywhere along the line drawn across the view; the field then names the
axis). When you pick nothing, Direction is the x axis. A sketch that has
only circles or points can thus copy them along y too. The second
direction is Direction 2, also a line or an axis, at any angle to
Direction but along it: a line at 60 degrees to Direction lays out a
honeycomb. When you pick nothing, it runs across Direction, at right
angles to it in the sketch (a quarter turn counterclockwise from
Direction, so the y axis when Direction is the x axis). Quantity and
Spacing set the copies along Direction, Quantity 2 and Spacing 2 those
along the second direction. Quantity 2
starts at 2, so the preview shows a grid at once; set it to 1 for a
single row. In the view, an arrow at the first copy along each direction
shows its spacing: drag an arrow to change Spacing or Spacing 2. The
arrows move in steps of the grid; hold Shift or Alt to drag freely.
While Quantity 2 is 1, the second arrow is not shown: there is no second
row to move. Flip and Flip 2 copy against a direction, and a
Symmetric Direction Type puts the copies on both sides of the originals
(an odd quantity). Edit Pattern changes the quantities, spacings and
the second direction later: turn off At Right Angles and pick a line or
an axis as Direction 2 (empty, it keeps the pattern's own), or turn At
Right Angles on to make the rows square to Direction again.

To make Spacing follow a dimension of the sketch, click into Spacing (or
type in it) and then click the dimension in the view: its name, for
example `d8`, goes into the field at the cursor, and the pattern follows
the dimension when it changes. The dimension under the pointer is
highlighted and its tooltip shows its name, so dimensions with equal
values can be told apart. This works in the value fields of every sketch
command with a panel (Circular Pattern, Offset, Move/Copy, Scale, Edit
Pattern and the others). The click does not select the dimension. A
driven dimension without a parameter puts nothing into the field. Nor
does a dimension of the command's own preview, such as the distance
Offset shows before OK: it is not in the sketch yet, and the status line
says so. While Size Dimension is the active input, a click on a dimension
picks it for Size Dimension instead.

A sketch Rectangular Pattern can follow a curve. Pick a line, circle or
arc as **Guide Curve** and the point of the objects that should lie on
it as **Guided Point**, and set Quantity 2 to 1. Each copy keeps the
spacing along Direction, and its guided point slides along Direction 2
until it meets the guide curve; the curves centered on that point move
with it, and the curves between them stretch. For a row of upright
slots whose lower ends follow an arc, pick the slots as Objects, the arc
as Guide Curve and the center of a slot's lower end as Guided Point: the
tops stay level, each slot keeps its width, and the lower end of each
slot lies on the arc. When you change the arc or the spacing, the slots
follow. A copy goes to the place on the guide curve nearest to where a
plain copy would be. The pattern is refused when the guide curve does
not cross Direction 2 through every copy, when it crosses it at two
places equally near, and when an edit would leave a copy past the end of
a guide line or arc. A guide curve that is construction geometry keeps
the slots as clean profiles for Extrude.

The copies can also change size. Pick a diameter or radius dimension of
a patterned circle as **Size Dimension** and set **Size Increment**:
each copy measures the dimension plus the increment once more than the
copy before it. A 12 mm circle with Quantity 5 and a Size Increment of
-2 mm gives circles of 12, 10, 8, 6 and 4 mm; a positive increment makes
them grow. The copies are counted along Direction first, row by row, and
in a Symmetric direction the copies before the originals count
backward. A size that would be zero or less is refused, also when you
change the dimension later. Edit Pattern shows both settings; clear the
Guide Curve or the Size Dimension there to make plain copies again.

Each direction of a sketch Rectangular Pattern has a **Distance Type**
(Distance Type 2 for the second direction):

- **Spacing** (the default): the distance from one copy to the next, as
  before.
- **Extent**: the distance from the first position to the last; the
  copies are spread evenly over it, the originals counted in Quantity.
  Quantity 5 and an Extent of 100 mm put the copies 25 mm apart, the
  last one 100 mm from the originals. In a Symmetric direction the
  Extent is between the two outer positions, 50 mm to each side.
- **Fit to Extent**: MitCad works out the quantity. It fits as many
  complete copies of the Objects as the Extent holds, measured from the
  near edge of the originals to the far edge of the last copy, with the
  **Minimum Gap** between neighboring copies (0 lets them touch). The
  Quantity row is hidden. A 12 mm circle with a Minimum Gap of 2 mm in a
  40 mm Extent gives 3 circles, the original included, 14 mm apart. A
  Symmetric direction keeps an odd quantity. In a grid whose Direction 2
  is at an angle, each direction is measured as the rows lie, so the
  copies do not overlap. When you change the Extent, the Minimum Gap or
  the size of the originals, also with a parameter, the quantity follows.
  Points alone have no width: give them a Minimum Gap greater than zero.
  The pattern is refused when the Objects are wider than the Extent, when
  no copy fits, and above 1000 copies. Fit to Extent does not work with a
  Guide Curve or a Size Increment, which change the size of each copy;
  use Extent with them.

Flip copies against the direction in each type. The arrow in the view
shows the Extent's length in the two extent types, and dragging it
changes the Extent; the hint in the status line names the value the drag
changes, Spacing or Extent. Edit Pattern shows and changes the Distance Types,
the Extents and the Minimum Gaps.

**Circular Pattern** (Create › Patterns) in a sketch copies the curves
and points of Objects around a center point, the sketch's origin when you
pick none. Quantity counts the copies with the originals, and Total Angle
is the angle they spread over: a full turn spaces them evenly, a smaller
angle puts the last copy at that angle, counterclockwise. Flip turns the
copies the other way, clockwise (a negative angle does the same).
Symmetric puts the originals in the middle and the copies on both sides,
half of the angle each way; it needs an odd quantity. Radial Quantity
adds rows outward from the center: each turned copy is repeated Radial
Spacing farther out along the line from the center through the middle of
the objects, and the copies keep the objects' size. With Quantity 3,
Total Angle 90 degrees, Radial Quantity 3 and Radial Spacing 5 mm, a
circle 20 mm from the center gives nine circles at 20, 25 and 30 mm in
three directions 45 degrees apart. The copies follow the objects and the
center when they move or change. Edit Pattern changes all of these later;
it shows a flipped pattern's angle as a negative angle with Flip off.

To leave one copy of a pattern out, select it and delete it: the
pattern no longer makes that copy, and Edit Pattern still works. Deleting
every copy removes the pattern itself, as the status line says: the
originals stay as plain sketch geometry, and the pattern's spacing or
angle parameters go from the Parameters dialog unless something else
uses them. Trim,
Extend, Sketch Fillet and Chamfer on a curve of a pattern first turn the
whole pattern into plain sketch geometry, as the status line says, so
that you can cut and round its curves like any others. To do that
without an edit, right-click a curve of the pattern and choose **Free
Pattern**: the originals and copies stay where they are, but the copies
no longer follow the originals.

**Mirror** (Create › Patterns) copies the curves and points of Objects
to the other side of the Mirror Line. Each copy gets a Symmetry
constraint, so it follows its original when you change the original.
Where the copied curves share points, as the sides and ends of a slot
do, Mirror holds each point once, so a mirror of a slot, an offset or
an earlier mirror's copies adds no Redundant warning. The copies share
the points that lie on the line, and those points stay on it. The
Mirror Line can
be a line of the sketch, also a construction line, or the sketch's x
or y axis: click the axis anywhere along the line drawn across the
view. If an axis is not yet in the sketch, MitCad adds it in the same
undo step. If Objects also contains the Mirror Line (for example after
a window selection), MitCad leaves the line out. When you select
objects before you click Mirror, Mirror Line is active at once.
Otherwise, click Mirror Line in the panel after you select the objects.

**Move/Copy** (Modify, **M**) moves or copies the selected curves and
points. Move Type has three choices:

- **Translate** moves them by X and Y Distance. X and Y Distance start
  at 0, so nothing moves when the panel opens; the selection moves as
  you type a distance. You can also drag the handle at the middle of the
  selection: drag an arrow to move along that axis, or the square
  between the arrows to move freely. The handle snaps as the drawing
  tools do: on a point or a curve, the middle of the selection goes
  there; on the grid, the distances go in grid steps. Hold Shift or Alt
  to drag without snaps.
- **Rotate** turns them about a Pivot Point by an Angle (default
  90°). If you do not pick a Pivot Point, they turn about their own
  middle. Horizontal and vertical constraints of the turned geometry
  turn with it: a quarter turn makes a horizontal line vertical. At
  other angles, the lines are held parallel or perpendicular to each
  other instead, and the panel says so.
- **Point to Point** moves them from the Origin Point to the Target
  Point. Pick each in the view: the pointer snaps to points, line ends,
  midpoints, centers, quadrants, intersections and the grid, as when you
  draw. To use a point of another sketch, project it first.

A move keeps the constraints; Create Copy leaves the originals where
they are. When the Target Point snaps to a point or a curve, the Origin
Point (or its copy) is held there with a constraint, as a point you draw
there would be; the same when you drop the handle on a point or a curve
and a point of the selection sits at the handle (a circle's center, a
single point). If you type another distance afterwards, that hold is
dropped.

**Sketch Scale** (Modify, after Move/Copy) makes the selected curves,
points and texts larger or smaller about a Base Point. Select them, then
pick the Base Point in the view (it snaps as Move/Copy's points do; if
you pick none, the sketch origin is the base point) and type the Scale
Factor: 2 doubles the size, 0.5 halves it. The selection grows or
shrinks as you type. Dimensions has two choices:

- **Scale with Geometry** multiplies the dimensions between the selected
  geometry (lengths, distances, radii and diameters; angles stay), so the
  shape stays the same. A dimension whose value comes from a parameter
  is not changed: MitCad refuses the scale and shows the dimension.
  Change the parameter instead, or choose Keep Values.
- **Keep Values** keeps those dimensions and fits the scaled geometry to
  them. If they fix the whole size of the selection (for example the
  width and the height of a rectangle), nothing can grow, and MitCad
  says so.

Constraints between the selected geometry stay. A constraint or a
dimension that ties the selection to the rest of the sketch stays when
it still holds after the scale (for example a coincident at the base
point); otherwise MitCad removes it, and the panel says how many it
removed. Nothing that you did not select moves. Create Copy scales a
copy and leaves the selection where it is. Projected geometry follows
its source and cannot be scaled.

To resize and turn the selection in one step, type an **Angle** as well
(0° at first; positive turns counter-clockwise). The selection turns
about the same Base Point, and the preview shows its new size and
direction together; OK makes one step that one undo takes back.
Horizontal and vertical constraints and dimensions in the selection turn
as they do with Move/Copy's Rotate: a quarter turn makes horizontal ones
vertical and vertical ones horizontal; another angle keeps the lines
parallel or perpendicular to each other instead and turns off what
cannot hold, and the panel says what changed. With Create Copy, the copy
is resized and turned and the selection stays where it is.

**Convert to Unlinked Sketch Geometry** is in Modify and in the context
menu of projected geometry, and the command search finds it. The sketch
item list shows the step with the same name. It removes the link to the
source: the selected projected curves and points become ordinary sketch
geometry that you can edit, and they no longer follow their source. When
the source changes later, the converted geometry stays as it is. It also
takes a profile: click inside a projected outline to select its profile,
then convert. MitCad converts the projected curves on the profile's
boundary, also those of its holes. A profile that the face of a sketch
on a face bounds converts too: MitCad projects the face's edges that
bound it and converts them in the same step. A profile of ordinary
sketch curves only has nothing to convert. Projected curves that you do
not convert can also use a corner of a converted curve. Such a corner
stays projected and linked, and the converted curve stays joined to it.
If you select a copy that Offset made, all the copies of that offset
become ordinary sketch geometry and no longer follow their source. One
undo brings the link back.

#### NACA airfoil families

**Profile Type** in [Airfoil](#sketch-curve-tools) and in
[Wing](create-features.md#wing) chooses the family of the section, and with it
the values that shape it. You can also type a code of any family in
**Designation**: it sets the Profile Type and the values.

| Profile Type | Codes | Values |
| --- | --- | --- |
| **NACA 4-Digit** | `2412`, `0012` | Camber, Camber Position, Thickness |
| **NACA 5-Digit** | `23012`; `23112` is reflexed | Design Lift Coefficient, Camber Position, Reflexed, Thickness |
| **NACA Modified 4-Digit** | `0012-64`, `2409-34` | those of the 4-digit, Leading Edge Index, Thickness Position |
| **NACA 6-Series** | `63-212`, `65-415 a=0.5` | Series, Design Lift Coefficient, Uniform Load, Thickness |
| **NACA 6A-Series** | `63A210` | Series, Design Lift Coefficient, Thickness |

Type a code with its leading zeros, its hyphen and its letter. *NACA*, spaces
and capitals make no difference. MitCad says why it does not take a code that
does not name one shape, or whose family it does not have, such as `23012-64`,
`0012-93`, `65,3-218` or a 7-series code.

- **Design Lift Coefficient** is a plain number from 0 to 2, not a percentage.
  With 0 the section is symmetric. The first digit of a 5-digit code stands for
  0.15 each (2 is 0.3), and the digit after the hyphen or the A of a 6-series
  or 6A-series code for a tenth (`63-212` has 0.2).
- **Camber Position** is 5 % to 25 % in a 5-digit section, 10 % to 25 % when it
  is reflexed. **Reflexed** turns the rear of the mean line up, which takes
  away most of the pitching moment.
- **Leading Edge Index**, 0.1 to 10, is how round the leading edge is: 6 is the
  4-digit section's, 3 has a quarter of its radius. **Thickness Position**, 20 %
  to 60 %, is where the section is thickest.
- **Series** is where the pressure is least at zero lift: 64 has it at 40 % of
  the chord. **Uniform Load** is the *a* of the code: how far back the load of
  the mean line is even, 0 % to 99 %, or 100 %, which a code without *a* means.
- **Thickness** is 1 % to 30 % in a 6-series and a 6A-series section.

**A change of family keeps what it can.** A value that both families have keeps
its number or its formula. A number outside the new family's range becomes a
usual one. A formula of a value that the new family does not have is left out,
and a line in the panel names it before you click OK, for example *NACA 5-Digit
does not use Camber: its formula Bend / 2 is left out.* Choose the first family
again while the panel is open, and the formula is back. The curves stay the same
curves, so the extrusions, the constraints and the dimensions made on them
follow.

**The trailing edges differ.** With **Trailing Edge** set to **Standard** a
6-series section ends in a point. A 6A-series section ends in an edge that is
0.42 % of its thickness: 0.13 mm for a 10 % section on a 300 mm chord. The edges
of the others are about five times as thick. To print or mill such a section,
choose **Custom Thickness**.

*Example.* In Airfoil type `NACA 63A210` for the designation, `Lift = 0.2` for
the design lift coefficient and `Chord = 300 mm` for the chord length, and click
OK. `Lift` and `Chord` are now parameters. Change `Lift` to 0.4 in Edit
Parameters: the section is a 63A410, and all that is made from it follows.

#### An airfoil from a file

In [Airfoil](#sketch-curve-tools) set **Profile Type** to **Airfoil File** and
type the path of the file in **File**, or click **Choose File…**. The file
is a text file of coordinates in the Selig or the Lednicer layout, `.dat`,
`.txt` or `.csv`, with x from 0 to 1. The same rows are in
[Wing](create-features.md#wing), for its root and its tip.

- The line below the button gives the section's name, the number of points,
  and how far the curves are from the points at the present chord length:
  in the design's unit and in percent of the chord. A warning names the
  lines that were skipped.
- The file has no values for the shape. When the airfoil has formulas for
  them, a line in the panel names each one that is left out, before you click
  OK. The chord length, the incidence angle, the pivot, the position and a
  custom trailing edge are parameters, as for a standard section. MitCad
  reads no NACA designation from the file's name.
- With **Trailing Edge** set to **Standard** the section ends as in the
  file: in a point, or in a line where the file's ends are apart.
- The design keeps the section, not the file. You can move or delete the
  file, and send the design without it.
- To use another file, open the airfoil and choose it. The preview shows the
  new section, and Cancel leaves the old one. OK is one undo step. The
  parameters, their names and the curves stay, so everything that uses them
  follows. Another Profile Type replaces the file with a standard section.
- MitCad refuses a file that gives no section and says why: points that are
  not in the order of an airfoil, too few points or decimals, surfaces that
  cross, a sharp leading edge, or a coordinate that no smooth curve follows.
  The airfoil that you had stays.

[Insert Points](import-and-export.md#insert-points) draws a file once
instead, as a spline that follows no values.

### Snaps and auto constraints

The cursor snaps to points, centers, the midpoints of lines and arcs,
quadrants, intersections, curves and the origin, and to the segments of a
Control Point Spline's control polygon and their middles. With the snap to grid
option, it also snaps to the grid. A snap adds a constraint: wherever
the snap marker shows, the point you place there is held there, also
when you drag a point, paste, use Move/Copy, drag a text's frame, or
end an arc on a point. The **Ellipse** tool holds each of its three
clicks: the center and the end of the major axis stay where they snapped,
also when the last click makes the other axis the longer one. When the
last click snaps to a point, a midpoint or another marked place, the
ellipse runs through that place and stays on it. When a
line is nearly horizontal, vertical, perpendicular, parallel or tangent,
it gets that constraint; so does the center line of a straight slot whose
second click is nearly level or plumb. Nearly means within 6 pixels of
where the pointer is, also zoomed out with the grid on: the end then goes
level (or plumb) and keeps to the grid along the line. To snap without
these constraints, turn off
**Add constraints while drawing**
([Drawing without constraints](#snaps-and-auto-constraints), at the end
of this section).

**The snap markers:** the marker is thin, so you still see what is under
it, and its shape tells what the cursor snaps to:

- a square around a point, the origin or a corner of a body;
- a small x on a curve, on a body's edge or on an alignment guide;
- an x inside the square where two curves or two guides cross;
- a circle with a small cross on a center, a triangle on a midpoint and
  a diamond on a quadrant.

**Constraints the drawing already satisfies:** a point that snaps to a
quadrant of a circle, an arc or an ellipse stays there. It is on the
curve, and level or plumb with the center. When the line tool comes
near the point where a line from its start touches a circle or an arc,
the end goes to that point, and the line is tangent there. When you end
a line on another line and the line tool shows that the new line is
horizontal, vertical, perpendicular or parallel, the end goes to where
that direction crosses the other line. A click there keeps both: the end
stays on the other line, and the new line gets the constraint the
symbol shows. When that direction does not cross the other line near
the pointer, the end stays where it snapped, and the line tool shows
the symbol only when the line already has that direction exactly. The
same holds when you end the line on an existing point or another marked
place: the end stays there, and a symbol shows only for a direction the
line has exactly.
When you finish a line, an arc, a rectangle or a slot, MitCad also adds the
constraints that the drawing already satisfies:

- Horizontal or vertical for a line that is exactly level or plumb, or
  that the line tool made so. A slot's center line gets this too.
- Tangent where the end of a line or an arc lies on a circle or an arc
  and runs along it there. An arc also gets a tangent to a line in the
  same way.
- Perpendicular or parallel, as the line tool shows them.

MitCad adds such a constraint only when it is safe: the other
constraints must not already give it, the sketch must still solve, and
no point may move. Otherwise MitCad leaves it out, without a message.
Thus the sketch gets no redundant or conflicting constraints, and the drawing does not change.
All of this is in the same undo step as the new entity. A point that
does not snap (a free click or the grid) gets no such constraint at its
end. The *Auto constraint* section of the palette works as before.

**A circle or an arc that touches another one:** draw a circle or an arc so
that it nearly touches another circle or arc of the sketch, from inside
or from outside. When the gap is no more than 6 pixels, the preview goes to
where the two touch, highlights the other curve and shows the Tangent
symbol at that place. A click makes the curve there and adds the
Tangent constraint, so the two stay in contact when you change either one
later. For example, draw a circle of diameter 100 at the origin and place
the center of a second one 10 above it. Move the pointer near the top of
the first circle: the second one goes to diameter 80.

- This works in **Center Diameter Circle**, **2-Point Circle**, **3-Point
  Circle**, **Center Point Arc**, **3-Point Arc** and **Tangent Arc**. The
  second click of a Center Point Arc gives it the radius that touches; the
  constraint comes when the arc then runs through the place of contact. A
  Tangent Arc also stays tangent to the curve it leaves.
- It also works when you drag the rim of one circle, or one arc, with no
  tool running. The symbol shows while they touch, and releasing there
  adds the constraint in the same undo step as the drag. Hold Shift or Alt
  to drag without this.
- Both curves must reach the place of contact: MitCad does not use the
  part an arc leaves out. Two circles that cross clearly, or share their
  center, get nothing. When several curves are equally near, move the pointer
  onto the one you mean.
- A typed diameter or radius goes first, and so does a point the pointer
  snaps to. With the snap to grid option, the size the grid gives stays,
  unless the pointer is nearer to where the two touch. While drawing, hold
  the key of *Pause alignment hints with*
  (Shift or Alt) to leave the Tangent out. With **Add constraints while
  drawing** off, the curves stay where you put them.

**Choosing the snaps for a point:** hold **Shift** and right-click in the
view while a drawing tool, or a command such as Move/Copy, asks for a point
in a sketch. The Object snap menu opens, the same as in the Drawing
workspace. The menu key of the keyboard opens it too. The points you
picked stay, and Esc closes only the menu.

- A check mark shows that a snap is on. Click a snap to turn it off when it
  gets in the way, for example **Midpoint** when you want a place near the
  middle of a line. The pointer then takes the next snap that is near. Click
  it again to turn it on. Your choices last until you finish the sketch;
  they are not saved and make no undo step.
- **Endpoint** is an end of a curve or a corner of a body, **Node** is a
  sketch point or a spline's fit point, and **Nearest** is any place along a
  curve, an axis or an edge. **Tangent**, **Perpendicular** and **Parallel**
  are the directions that a tool such as Line finds while you draw.
- A gray entry does not apply to the point you are placing. Rest the pointer
  on it to see why.
- **None** places only the next point without these snaps. The grid and the
  alignment guides still work.
- **Temporary Track Point**: click a point, and the next point can be level or
  plumb with it.
- **From**: click a base point, then click the next point, or type its offset
  from the base point (Tab goes to the next value) and press Enter. What you
  type for the tool itself, such as a block's name or its **Rotate** angle,
  stays.
- **Mid Between 2 Points**: click two points. The next point goes halfway
  between them.

These last four are for one point. After it, the checked snaps work as
before. Esc gives such a choice up, and the tool keeps its points. A point
that From or Mid Between 2 Points places gets no constraint to the points
you picked.

In a 3D sketch, the menu has the snaps that a 3D sketch knows; the others are
gray. A Temporary Track Point there guides along X, Y and Z, and From takes an
offset for each.

**On the axes:** every drawing tool also snaps onto the sketch's X and Y
axes, along their whole length across the view, with the marker of a
curve. Thus a circle's center placed on an axis stays on it. A click
there holds the point on the axis with a Coincident constraint, as on a
construction line. This is one undo step with the rest of the click.
While the pointer only hovers, MitCad adds nothing. The sketch's own
curves and points and the origin win when they are under the pointer
too. With the snap to grid option, the point keeps to the grid along
the axis. A line drawn along an axis gets only the constraints it needs:
a line from the origin along the X axis is horizontal, and its end stays
on the axis. Horizontal and vertical are the directions of the axes, so
the line tool needs no axis to infer them.

**On a line's extension:** while a drawing tool runs, rest the pointer
on a line of the sketch (a projected line too) for a moment, about
0.4 s, without moving it. MitCad acquires that line and marks its
middle with a small cross. The cursor then also snaps onto the line's
extension, beyond its ends, with the marker of a curve. A dashed guide
runs from the line's nearer end to the cursor. With two acquired lines,
the cursor also snaps to the point where their extensions meet, with
the marker of an intersection and both guides. It also snaps to where
an acquired line's extension crosses another curve near the cursor.
Parallel lines meet nowhere. A point you place on an extension is held
there with a Coincident constraint, also when the line moves later. At
the point where two extensions meet, the point is held on both lines.

At most two lines are acquired: a third one releases the oldest. Rest
the pointer on an acquired line again to release it. Esc, the end of
the tool and a point placed on an extension release all acquired lines.
The sketch's own points, curves, midpoints and intersections win when
they are under the pointer too. Hold Shift or Alt to acquire nothing and
to leave the extensions out (Preferences › Sketch › *Pause alignment
hints with* can leave this to one of the keys; see below). Uncheck *Line Extensions* in the
palette's Snap to section to turn all of this off; the other snaps stay
as they are.

**Line Extensions and Point Alignment** are two separate switches: *Line
Extensions* continues a line along its slope beyond its ends, and *Point
Alignment* follows a point horizontally or vertically. Either one can be
on alone, and with both on each guide snaps where it is nearest.

**Level or plumb with a point:** *Point Alignment*, under *Grid* in the
palette's Snap to section, is on by default. Uncheck it to turn this off;
MitCad remembers your choice. While a drawing tool runs, rest the
pointer on a point of the sketch (the end of a line, a center, a point,
a projected point or the origin) or on the middle of a line or an arc
(where the midpoint marker shows) for a moment, about 0.4 s, without
moving it. MitCad acquires that point and marks it with short level and
plumb strokes. Resting on a line's middle acquires its midpoint for
Point Alignment, not the line for Line Extensions; rest elsewhere on the
line for its extension. The cursor then also snaps onto the point's horizontal
and vertical lines when it comes as near to them as to a curve, and a
dashed guide runs from the point to the cursor. With two acquired
points, the cursor also snaps to where the horizontal line of one
crosses the vertical line of the other, with the marker of an
intersection and both guides. It also snaps to where a guide crosses a
curve near the cursor. With the snap to grid option, the point keeps
to the grid along a guide.

A point you place on a guide gets a Horizontal constraint with the
acquired point when the guide is level, or a Vertical constraint when
it is plumb; at a crossing of two guides it gets both. Where a guide
crosses a curve, the point is also held on the curve. A guide from a
midpoint holds the point to the midpoint itself: when the line or arc
moves or changes length later, the point follows its middle. For
example, with a line from (10, 10) to (30, 20) and a point at (50, 40),
rest on the line's middle and on the point, then click near (20, 40):
the corner lands exactly there, plumb with the midpoint and level with
the point. While **Add constraints while drawing** is off (Preferences ›
Sketch), the point still lands on the guide, without the constraints. As with the other
automatic constraints, MitCad adds them only when it is safe, in the
same undo step as the new entity. The new constraint's symbol is
highlighted for half a second, also when the palette does not show the
constraints, so that you see what was added. You can delete it alone
like any other constraint.

**A line that ends on a guide:** when the line tool shows that a line
ending on a guide is horizontal, vertical, perpendicular, parallel or
tangent, the end goes to where that direction crosses the guide. For
example, start a line to the left of a point and a little above it, rest
on the point, then follow its vertical guide up to the height of the
start. The Horizontal symbol shows, and a click gives the line its
Horizontal constraint and its end the Vertical constraint with the
point. The Length and Angle values and the pointer's place already show
that end before you click. Where two guides cross, or a guide crosses a
curve, the end stays at the crossing, and the symbol shows only when the
line has the direction exactly. A typed Length or Angle goes first: the
end then leaves the guide unless the typed value puts it there.

At most two points are acquired: a third one releases the oldest. Rest
the pointer on an acquired point again to release it. Esc, the end of
the tool, turning *Point Alignment* off and every point the tool takes
release all acquired points, on a guide or off them: in a tool of
several clicks, such as a rectangle, each corner starts afresh, and the
corner you placed on a guide keeps its constraints when the shape is
made. A click the tool does not take (on a point that is there already,
for the Point tool) keeps them. A point or curve you delete takes its
guides with it. The sketch's own points, curves, midpoints and
intersections, the line extensions and the axes win when they are under
the pointer too. Hold Shift or Alt to acquire nothing and to leave the
guides out.

**Guides without snapping:** **Preferences › Sketch › Snap to alignment
guides** is on by default. Turn it off to see Point Alignment's dashed
guides near an acquired point's horizontal and vertical lines and where
two of them cross, without the cursor going onto them: the tool shows
no snap marker for a guide, places the point where the other snaps put
it and adds no Horizontal or Vertical constraint from the guide. The
other snaps and Line Extensions are as before. MitCad remembers the
choice, and it takes effect at once.

**The key that pauses the hints:** line extensions and point alignment
are the alignment hints. By default both Shift and Alt pause them while
a drawing tool runs. **Preferences › Sketch › Pause alignment hints
with** chooses the key: *Alt or Shift* (the default), *Alt* or *Shift*.
With one key chosen, only that key pauses the hints, and the other key
is free for the view: in the **Move without a click** navigation (and
in a Custom navigation's Pointer move rows), the Pointer move gestures
without the chosen key pan, orbit or zoom while the tool runs. With
*Alt*, Shift + moving the pointer pans and Ctrl + Shift zooms; with
*Shift*, Alt + moving orbits. The line or shape you are drawing keeps
its first point and goes on when you release the keys. MitCad remembers
your choice, and it takes effect at once. Dragging a point with Shift
or Alt to place it freely, the 3D sketch tools and the drawing sheet
keep both keys as before.

**On a body:** every drawing tool (Line, Rectangle, Circle, Arc,
Polygon, Slot, Ellipse, Spline, Point and the others) also snaps to the
corners of visible bodies that lie in the sketch plane. It also snaps to
the middles of their edges in the plane (lines and arcs), and onto any
point along those edges. This includes the bodies of other components.
The marker is that of a point, a midpoint or a curve; the Point tool's
hint also says what a click does. When a body and the sketch's own
geometry are both under the pointer, the sketch's geometry wins, and so
does an axis that runs along a body edge. While the pointer only hovers,
MitCad adds nothing.

**The Point tool's preview:** while Point is active, a small square
under the pointer shows the point a click places, at the snapped place:
on the grid over an empty sketch plane, on a line, an edge or a corner
beside its marker. Where a click adds nothing, because a point is there
already, it shows none. It goes when the pointer leaves the view and
when the tool ends.

A click projects the corner or the edge into the sketch, linked, as
Project does it. Then the point that the tool places there is held on
the projected corner (Coincident), at the middle of the projected edge
(Midpoint) or on the projected edge (Coincident). Thus a line that you
start at a body corner starts on the corner, and a rectangle's corner
clicked on a body corner stays there. This is one undo step with the
rest of the click. Thus the point follows the body when the design
changes. If the sketch already has a projection of the same corner or
edge, MitCad uses that projection again. A Point tool click on a corner
that already has a point does nothing.

**Centers and sections of bodies:** the drawing tools also snap to the
center of every round edge of a visible body (a circle or an arc), also
when the edge is above or below the sketch plane: the snap is where the
center lies when you look straight at the sketch. Thus on a sketch
plane that cuts a cylinder parallel to its end faces, a line snaps to
the cylinder's axis. The tools also snap to where the sketch plane cuts
the visible bodies: onto the section curves, to their ends and to the
center of a round section (a sphere cut by the plane, for example).
MitCad draws a section curve only while the pointer is on it, dashed.
A click on a round edge's center projects the edge, linked; a click on
a section adds the section curves of that face, linked, as Intersect
does. The point is held on the center, the curve or its end
(Coincident), in the same undo step as the rest of the click, and
follows the body when the design changes. The sketch's own geometry,
then the corners and edges of a body in the plane, win when they are
under the pointer too. MitCad works out the sections in the background
when a drawing tool starts in a sketch, and again after the bodies
change; the section snaps are there as soon as that is done.

**Auto constraint:** when the line, circle or arc tool has drawn its
first entity, the palette shows an *Auto constraint* section. The
section constrains each next entity of the same tool to a reference
entity. *Link to first* uses the first entity that the tool drew. *Link
to last* uses the entity drawn just before. *Link to last* is the
default.

Circles and arcs offer these constraints:

- *Equal* (radius)
- *Horizontal/Vertical alignment* (the centers level or plumb, whichever
  they are nearer to)
- *Concentric*

Lines offer these constraints:

- *Equal* (length)
- *Parallel*
- *Perpendicular*

Thus *Equal* and *Perpendicular* with *Link to last* draw square corners
with equal sides. MitCad makes the new entity where the checked
constraints put it. The preview shows the entity, with the reference
highlighted. The preview also shows while the pointer is over the
section. The entity gets the constraints in the same undo step. The
choices apply only to the entities drawn next and last, until the tool
ends.

If the sketch refuses a constraint, a dialog opens that lists the
constraint. *Cancel* removes the entity. *Accept* keeps the entity
without that constraint. Tangent circles and tangent arcs take no auto
constraints.

**Drawing without constraints:** if you want to place points by snapping
but add every constraint yourself, turn off **Add constraints while
drawing** in **Tools › Preferences › Sketch** (it is on by default). The
pointer still snaps, and the point goes exactly where the snap marker
shows, but nothing holds it there: no Coincident, Midpoint or quadrant
constraint, no Horizontal, Vertical, Parallel, Perpendicular or Tangent
that the drawing satisfies, and the line tool does not show the symbol
of an inferred direction. This applies to every drawing tool, and also
when you drag a point, paste, use Move/Copy or drag a text's frame. A
snap to the origin gives a free point at the origin, not the sketch's
fixed origin point, so a line that starts at the origin can be dragged
like any other; the **Point** tool, too, gives a free point there when
the fixed origin point exists. A snap to a body's vertex or edge does not
project the body's geometry into the sketch. A snap to an existing point
of the sketch still uses that point, so lines drawn end to end stay
joined, and so do the shapes: a rectangle's corner (or a center
rectangle's center), a polygon's center or corner, a slot's end center or
middle and an ellipse's major axis end that you click on an existing
point are that point, so a rectangle drawn from a line's end closes the
profile with it. Some clicks are not a point of the shape, or give only
a direction, and share nothing: the corners of a rounded rectangle (its
outline is rounded off them, so they stay points of their own), the
middle of a side that you click for a circumscribed polygon, the far end
of an arc slot and the end of a center arc (both give a direction), the
ends of an overall slot, and the points a circle or a 3-point arc is
drawn through. An edge polygon shares one end of its edge: when both
ends are on points, the second end is a point of its own. A slot's end
centers are not on its outline, so a slot that shares one is joined to
the other curve there, but its outline is not. What you
choose still adds constraints: dimensions you type in the tool's
fields, **Sketch Dimension**, the constraint commands, **Auto
Constrain**, the *Auto constraint* section above, and the constraints
that make a shape what it is (the sides of a rectangle, a slot, a
polygon, a tangent arc).

### Dimensions

Sketch Dimension (D) makes a dimension of the selected geometry. The
value fields that show while you draw also make dimensions (refer to
[Sketch mode](#sketch-mode)). Near a panel over the view or the edge of the
view, a value field moves aside so that you see all of it. It also moves
aside from the marks and the dashed guides of *Point Alignment*, and a thin
dashed line then joins it to the place of its value. Where there is no room
to clear both, the mark of the acquired point stays visible.

**The second entity stays visible:** while you place a value, the point
or the curve under the pointer that your next click would select as the
second entity is highlighted above the lines of the dimension preview and
above the other dimensions. Refer also to *The value while you place it*
below.

**The first dimension scales the sketch:** you can draw a sketch at any
size and then give it its true size with one dimension. When you add
the first dimension to a sketch, MitCad first scales the whole sketch
about the sketch origin so that the dimension holds. Then it adds the
dimension. For example, draw a rectangle 10 × 5 and give its long side
100: the rectangle becomes 100 × 50. The sketch keeps its shape and its
constraints. Text heights scale too. The scale and the dimension are one
undo step. A message tells the scale factor.

The view moves with the sketch: the geometry that you dimension stays at
its place on the screen, and the zoom does not change. For example, a
circle that you drew far from the sketch origin (on a face whose origin
is far away) stays under the pointer when its first dimension scales the
sketch. The other geometry moves away from it or towards it by the scale
factor.

- This applies to a length, a distance, a radius, a diameter or an arc
  length. It does not apply to an angle, an arc angle or a driven
  dimension.
- MitCad scales only a sketch that has no other dimensions, offsets or
  rectangular patterns, no projected, intersected or linked geometry,
  and no fixed points other than the origin. In all other cases the
  dimension moves only the geometry that it controls.
- A value that you type while you draw makes the shape at that size.
  Thus it scales nothing unless the shape is not at that size.
- **Preferences › Sketch › Scale the sketch to its first dimension** sets
  this. It is on by default. Set it to off to keep the drawn size of the
  sketch.

**Angles:** Sketch Dimension (D) on two lines measures the angle on the
side where you put the value. The two lines, extended, make four angles
at their crossing. MitCad measures the angle that the pointer is in.
For a shape with the pointer inside it, that is the inner corner.

The arc and the value of an angle follow the pointer. Thus when you
move the pointer across a line, the dimension switches between the
angle and its supplement. The dimension keeps that side when its value
changes. When you move the value afterwards, only the text moves. A
value moved round the arc's circle past an arrow, or left where it was
while the lines turn, keeps its link to the arc: the arc runs on from
its nearer end to the value, as a length's dimension line runs on to a
value placed beyond its ends. The arc of an arc's angle and of an arc's
length do the same.

**The value while you place it:** after you select a line, a circle, an
arc, a handle or a control polygon segment, its value follows the
pointer. When the value would cover a point or a curve that your next
click would select as the second entity, the value moves a short
distance away from it and from the pointer. The value moves outward, away from what it measures, and a
thin dashed line joins it to the pointer. Thus you can see the point or
the curve, highlighted, before you click it. A click on that point or
curve selects it. A click elsewhere puts the value where it is shown,
also when it was moved. The pointer still sets the side and the kind of
the dimension (for example horizontal or vertical). Over empty space
the value stays on the pointer.

**Negative distances:** a horizontal or vertical distance measures from
the first point you select toward the side where the second point is
when you add it. MitCad shows its value as a size, without a sign. Type
a negative number, `-15`, and the second point goes to the other side
of the first; the value then reads 15. A value that becomes negative
later, such as `r * cos(a)` when `a` passes 90 degrees, also puts the
point on the other side; it is never refused for its sign. Thus a point
that you dimension from a center with `r * cos(a)` and `r * sin(a)`
follows `a` through all four quadrants.

An angle dimension takes any angle: MitCad uses what is left after whole
turns, and an angle over 180 degrees as the rest of the turn (270 holds
90, -60 holds 60).

**Center or tangent:** a circle or an arc normally counts by its center.
While Sketch Dimension selects, right-click a circle or an arc and
choose *Tangent Near* to measure from its nearest side instead,
*Tangent Far* to measure from its far side, or *Center* to measure from
its center. If the circle is not selected yet, the choice also selects
it. Between two circles by their near sides, the dimension is the gap
between them; when one circle is inside the other, it is the gap inside.
From one side to the center of another circle or to a point, it is the
gap from that side.

*Tangent Far* measures to the side away from the other selection: from a
line to the top of an arc above it, the dimension is the distance of the
arc's center from the line plus its radius. Between two circles by their
far sides, it is the overall width across both; with one near side and
one far side, it runs from the near side of the one to the far side of
the other.

*Tangent Near* from an arc or a circle to a line that cuts it measures
how deep the arc reaches across the line. For an arc whose ends sit on a
line, the dimension from that line to the arc's top sets the arc's
radius: with the ends 50 mm apart, a depth of 10 mm makes a radius of
36.25 mm. Change the depth and the radius follows, while the ends stay
on the line and the arc stays on its side. A circle keeps its side too:
a depth larger than its radius moves its center across the line, and it
stays there after you reopen the design. A driven dimension of this
kind in an older design measures a negative value; *Make Driving*, or a
value typed for it, turns it into the depth.

The same menu has *Driving* and *Driven*. A driven dimension only
measures: a click places it, without a value to type, and its value is
shown in parentheses. *Cancel* steps back, as Esc does. The menu comes
after you select the first line, circle, arc or point and before the
click that places the value; the prompt in the status bar reminds you.
A right-click with nothing selected ends the tool, as Esc does.

An existing dimension switches too: right-click it and choose *Make
Driven* to let it only measure, or *Make Driving* on a driven one to
make it drive the sketch at the value it measures. Each is one undo
step. If a driving dimension would over-constrain the sketch, it stays
driven and the status bar says why.

**Tolerances:** double-click a dimension and click *±* in its value field,
or press Ctrl+T (Cmd+T on macOS), to give it a tolerance. You can also
right-click it and choose *Tolerance…*. The tolerances are the same as for
an annotation: ±, deviations, limits or an ISO 286 fit code such as `h6`.
You type a length's tolerance in the design's length unit and an angle's in
degrees; an angle takes no fit code. A driven dimension can have one too.
The sketch shows the tolerance beside the value. A tolerance does not change
the size of the sketch. To remove it, choose *None*. The distance of an
offset takes no tolerance.

A drawing view that shows the sketch dimensions writes the tolerance too:

- Distances between points, lengths, radii and diameters are in the view
  with or without a tolerance.
- A diameter to a center line, the distance between two parallel lines and
  the distance of a point from a line are in the view only when they have a
  tolerance.
- Other dimensions are not in the view, also when they have a tolerance:
  angles, arc lengths, distances to the side of a circle (*Tangent Near* and
  *Tangent Far*), gaps between concentric circles, the radii of an ellipse,
  the spacing of an equal spacing constraint, and the dimensions of spline
  handles and control polygon segments. Add these on the drawing.

**Midpoints:** Sketch Dimension also measures from the midpoint of a
line or an arc, without a point there. Use it to position a slot by its
center or to give a slot its overall length:

- Rest the pointer on the middle of a construction line or arc, such as
  the dashed center line of a slot. The midpoint triangle shows, and a
  click selects the midpoint. Then click a point, a line, a sketch axis
  or the origin: the dimension is the distance between them.
- On a solid line or arc, a click at its middle selects the whole
  curve, as before, for its length, radius or diameter. To select its
  midpoint instead, right-click its middle and choose *Midpoint*. For
  example, right-click the tip of one rounded end of a slot, choose
  *Midpoint*, and then click the tip of the other end: the dimension is
  the overall length of the slot. After a midpoint, a click at the middle
  of another line or arc selects that midpoint.
- A point at the same place is selected first, such as the center point
  of a Center Point Slot.

The dimension follows the curve when you change it, driven or driving.
When you delete the curve, the dimensions from its midpoint go with it.
Trim, Extend, Break and Split remove them, because the middle of the
curve moves. Tangent Near, Tangent Far and the radius or diameter of an
end arc are still in the menu at the arc.

**Radius or diameter:** Sketch Dimension on one circle or arc by itself
makes a diameter for a circle and a radius for an arc. The end arc of a
slot is measured across the slot: it gets a diameter, which is the
slot's width. A slot end is an arc of half a turn that joins a tangent
curve at both ends, so this works for every kind of slot of the Slot
tool, and also for a slot you draw from lines and tangent arcs or
import. **Preferences › Sketch › Circle and arc dimensions** changes
this: *Radius* or *Diameter* gives every circle and arc that one, a slot
end too; *Auto* is the default. For one
dimension only, choose *Radius* or *Diameter* in the right-click menu
before you place it (this works for a driven dimension too), or click
*R* or *Ø* at the left of the value field while you type the value.
Ctrl+D (Cmd+D on macOS) switches from the keyboard. The next dimension
starts from the preference again.

**Arc length or arc angle:** for one arc by itself, the same right-click
menu also has *Arc Length* and *Arc Angle*. You do not need extra lines
or points. Select the arc first and press D, or click it after you start
Sketch Dimension. Then right-click and choose:

- *Arc Length* to measure the length along the curve of the arc. For
  example, an arc of radius 10 mm that turns through 90 degrees is
  15.71 mm long.
- *Arc Angle* to measure the angle that the arc turns through, from its
  start to its end. It can be more than 180 degrees: an arc that turns
  through 270 degrees gets 270, not 90.

The preview shows the dimension where you put the value. Choose *Driven*
in the same menu to only measure, or type the value of a driving
dimension. Change the value later and the arc follows it, also past
180 degrees in either direction. A full circle has no arc
length or arc angle. The choice is for this dimension only: the next one
starts from the radius or the diameter again.

A placed radius or diameter switches in place: right-click it and choose
*Make Diameter* or *Make Radius*, or double-click it and use the value
field's *R* and *Ø*, then press Enter (Esc keeps it as it was). The
dimension stays where it is, driving or driven, and the curve keeps its
size. A value of 10 becomes 20; an expression gets a factor in front:
`base + 2 mm` becomes `2 * (base + 2 mm)`, and switching back takes that
factor off again. Formulas that used the dimension keep their values:
when something else uses its parameter, the dimension gets a new one,
and the old one becomes half or twice of it and follows it. A user
parameter that the dimension uses by name never changes. Each switch is
one undo step.

**Dimensions to bodies:** Sketch Dimension (D) also selects the edges of
visible bodies that lie in the sketch plane: lines, arcs, circles,
ellipses and splines. It also selects their corners and the centers of
their circles and arcs. This includes the bodies of other components.
It also works while a cleared *Above Sketch* cuts the bodies. The edges and
corners highlight under the pointer as sketch geometry does. When both
are under the pointer, the sketch geometry wins.

MitCad adds nothing while you select. When it makes the dimension, it
projects the edge or corner into the sketch, linked, as Project does
it. The dimension attaches to the projection. This is one undo step. If
the sketch already has a projection of the same edge or corner, MitCad
uses that projection again.

Projected geometry is fixed. Thus a dimension to sketch geometry moves
that geometry, but a dimension between two projected edges is driven.

**Dimensions to bodies below or above the sketch:** Sketch Dimension (D)
also selects the edges and corners of visible bodies that are not in the
sketch plane. An example is the edge of a plate below a sketch on the top
of a cylinder. You select the edge where the view shows it. An edge
behind a face is not selected. The pointer
highlights the edge with a dashed line, and the curve or point that the
edge gives in the sketch plane. MitCad projects the edge onto the sketch
plane, linked, when it makes the dimension. The dimension attaches to the
projection, as for an edge in the plane:

- A line gives a line, and a circle parallel to the plane gives a circle.
- A corner gives a point.
- An edge that is perpendicular to the plane gives a point.

Edges and corners that you selected before you push D are used too. When
the same place in the view has an edge in the sketch plane and an edge
out of it, the edge in the plane wins. When the design changes, the
projection and the dimension follow the edge.

**The sketch's axes and origin:** Sketch Dimension (D) and the
constraint tools also select the sketch's x and y axes. They select an
axis anywhere along the line drawn across the view. They also select
the origin, also when nothing has been drawn there. Any sketch or body geometry under the
pointer wins.

| Selection | Dimension |
| --- | --- |
| A point and an axis | The point's distance from the axis (its y or x coordinate) |
| A line and an axis | The angle between them |
| The origin and a point | A horizontal, vertical or aligned distance, as between two points |

Constraints use the axes and the origin in these ways:

- Coincident puts a point on an axis or at the origin.
- Parallel, Perpendicular, Collinear and Tangent take an axis as a
  line.
- Symmetry mirrors about an axis, or about the origin as its center.
- Horizontal/Vertical and Midpoint take the origin as a point.

The Mirror Line of Mirror and the Direction of Rectangular Pattern also
take the x and y axes (refer to [Sketch curve tools](#sketch-curve-tools)).

You can also select an axis or the origin before you start a tool, as
you select construction geometry: click it, and Ctrl+click to add other
geometry. For example, select a point and the y axis, then push
Coincident: the point goes onto the axis. Select a point and the x axis,
then push D: the dimension is the point's distance from the axis. A
selected axis also becomes the Mirror Line of Mirror or the Direction of
Rectangular Pattern. Selecting an axis
or the origin adds nothing to the sketch. Delete, Copy, Cut and
Fix/Unfix ignore them, and you cannot drag them.

The first time something refers to an axis or the origin, MitCad adds
it to the sketch as fixed construction geometry. This occurs in the
same undo step. Afterwards MitCad uses it again. It never bounds a profile. It is not
drawn apart from the axes themselves.

A double-click on a dimension edits its value. You can drag a
dimension's text. Until you do, a circle's diameter or radius shows its
value outside the circle at the upper right, or on another side when
another value is already there, such as a concentric circle's
diameter. If a dimension would over-constrain the sketch,
MitCad adds it as driven, in parentheses. If a constraint would
over-constrain the sketch, MitCad refuses it with a message.

The value of a driven dimension is a read-only parameter (`d7`, kind
reference). You can rename it and use it in expressions of features
after the sketch. If you type a value into a driven dimension, it
becomes driving.

You can also use it in the sketch's own dimensions, for example
`(d7 - d2) / 2` for a hole that stays centered when the measured length
changes. This works when that dimension cannot change what `d7`
measures: the measured geometry is separate, or fully constrained by the
other constraints and dimensions. If the dimension would change what it
uses (a circular dependency), MitCad refuses it and names both
dimensions.

A pattern's spacing or angle can use it too: type `d7` into the
pattern's Spacing, or use it in an expression. The copies are then
placed by the measured value and follow it when the measured geometry
changes; the originals need not be fully constrained. If the copies
could change what `d7` measures (`d7` measures a copy, or a copy is
constrained or dimensioned to the measured geometry), MitCad refuses it
and names the pattern and the dimension. Offsets, texts and the sketch's
placement cannot use it; the message names the value that tried to.

**Dimension names:** when you hover a dimension, MitCad shows its
parameter (`d3 = d1 / 2 → 20 mm (Sketch1 distance)`). The value editor
shows the name before the field (`d3 =`). If you type `width = 40`,
MitCad renames the parameter as it sets it. A click on another
dimension while the editor is open inserts that dimension's name. The
*Dimension text* in Preferences › Sketch (the palette's gear opens it) shows each dimension's value, its
name, or both (`d3 = 20`).

**fx: before a value:** `fx: 20` tells that the value is not a number typed
for this dimension: it is a formula (`d1 / 2`), a parameter (`width`) or
another dimension (`d10`). When you give a dimension the name of another
dimension of the same sketch, the two share one value, and both show
*fx:*. The two dimensions of a chamfer with equal distances share their
value in the same way. A number that you typed has no *fx:*, also when you
gave it a name. A driven dimension has parentheses only. Point at a
dimension to see the name of its parameter.

A feature panel's value field shows the name of its own parameter after
the label (`Distance (d5)`). Its tooltip says what the parameter is, as
a dimension's tooltip does (`d5 = d1 / 2 → 20 mm (Extrude2 distance)`).
The field also takes `name = value`.

While a feature panel's value field has the keyboard, the view labels
the dimensions of the sketches it shows. It also labels the values of
the features before the one that the panel adds or edits
(`depth = 12 mm`). The labels are where the handles of those features
would be. The values of a fillet's or chamfer's sets are on the faces
that they made. A click on a label inserts its name at the field's
cursor.

**Imported designs:** a dimension that the file keeps driven gets the
file's own parameter of it as its read-only reference. Thus expressions
that use the parameter follow what the sketch measures.

### Constraints

The constraint buttons are in the Constraints group of the Sketch tab
and on the sketch palette. A constraint button applies to the selected
geometry. If nothing that fits is selected, the button lets you select
the geometry.

In a sketch, each constraint also has a key: Shift and a letter. The key
does what the button does.

| Constraint | Key | Constraint | Key |
|---|---|---|---|
| Horizontal/Vertical | Shift+V | Fix/Unfix | Shift+F |
| Coincident | Shift+C | Midpoint | Shift+M |
| Tangent | Shift+T | Concentric | Shift+O |
| Equal | Shift+E | Collinear | Shift+L |
| Parallel | Shift+P | Symmetry | Shift+S |
| Perpendicular | Shift+R | Curvature | Shift+G |

The keys work only in a sketch. In a value or text field, such as a
dimension's value, Shift and a letter types the capital letter. You can
change the keys in Keyboard Shortcuts, under Sketch. The tooltips of the
buttons and Help › Keyboard and Mouse Overview show them.

Equal, Parallel, Perpendicular, Collinear, Concentric, Tangent and
Coincident on more than two selected entities constrain the first
selected entity with each of the others. For example, you can make
several circles equal to a dimensioned one. Horizontal/Vertical on
several lines makes each line horizontal or vertical. The constraints
are one undo step.

Horizontal/Vertical makes a line horizontal or vertical, or two points
level or plumb, whichever they are nearer to. When that direction is
already given by other constraints, or cannot hold with them, and the
other direction can, it adds the other direction instead. For example,
a point whose height is held and a point on a fixed horizontal line are
made plumb, even when they are nearer to level. Before you click, the
symbol by the pointer shows the direction the click adds. When neither
direction can be added, MitCad says why.

Tangent also takes an ellipse or an elliptical arc with a circle or an
arc, in either order. When the arc already starts on the ellipse (its
end held there by Coincident, or an end it shares with an elliptical
arc), the two touch at that point and stay tangent there while you edit
the sketch. Otherwise they touch where they come nearest to touching,
and the point where they touch moves along both curves as the sketch
changes. An ellipse is not tangent to a spline or another ellipse. A
circle tangent to an ellipse from inside makes two areas you can pick:
the disc, and the ellipse's area with the disc as its hole.

Tangent also takes a line and a whole ellipse, in either order, with no
helper geometry. When an end of the line is already on the ellipse
(held there by Coincident), the line turns about that end to run along
the ellipse there, and it stays tangent at that end while you edit the
ellipse or drag the line: the end slides along the ellipse. Otherwise
the line comes to touch the ellipse on the side it is on, at the nearer
of the two places where the ellipse runs in the line's direction, and
it keeps to that side as you change the ellipse or drag the line. An
elliptical arc still takes a line only at one of its ends.

If the selection is only part of what the constraint takes, the button
uses it as the first selections and lets you select the rest. For
example, select two circles, click Symmetry and then click the line or
the sketch's axis to mirror about, or a point as the center.

**Midpoints.** Coincident, Horizontal/Vertical and Symmetry also take the
midpoint of a line or an arc as a point, without a point there. While
one of these constraints lets you select, rest the pointer on the
middle of a line or an arc: the triangle the drawing tools show at a
midpoint marks it, and a click selects it. For example, click the middle
of a line and then the sketch's y axis to center the line on the axis,
or the middle of an arc and a point to make them level. The constraint
follows the curve when you change it. A point at the same place is
selected first; elsewhere on the curve the click selects the whole curve
as before. At the middle the whole curve is selected instead where the
constraint takes the curve there but not a midpoint, or where the curve
alone completes it: a line clicked first with Horizontal/Vertical, even
at its middle, makes the line horizontal or vertical at once, and the
line to mirror about in Symmetry is the line. To make a line's midpoint
level with a point in Horizontal/Vertical, click the point first and then
the line's middle (the triangle shows). In Coincident a click at the
middle always selects the midpoint, also as the second selection: click
a line's end point and then another line's middle to put the end point
at that midpoint, or the middles of two lines to join their midpoints.
Click the line away from its middle to keep the point on the line
anywhere along it. When you delete the curve, the constraints on its midpoint go
with it; Trim, Extend, Break and Split remove them, as they remove a
Midpoint constraint, because the curve's middle moves.

**Midpoint.** Midpoint puts a point at the middle of a line or an arc:
select the point and the line or arc, in either order. The point can be
any point of the sketch, for example the end of an ellipse's major axis,
and the line can be construction geometry. Select two lines
or arcs, a line and an arc, or two arcs, and Midpoint joins their
midpoints, without a point at either middle; the sketch keeps it as a
Coincident of the two midpoints, and the status line says so. The
midpoints stay together when you drag or change either curve. Midpoint
does not take a circle, which has no middle, or the same curve twice.
Select two points and then a third, and Midpoint holds the third point
halfway between the first two, whether or not a line joins them or they
already lie on a line. The points can be sketch points, the ends of
curves or the sketch's origin. With three points selected before you
click Midpoint, the one nearest the middle of the other two is held
there. The sketch keeps it as a Symmetry of the two outer points about
the middle one, and the status line says so; the middle point stays
halfway between the others when you drag any of them.

The selected geometry stays selected after a constraint, so you can
apply several constraints and Construction to it without selecting it
again. For example, select a line, press Shift+V to make it vertical,
press X to make it construction geometry, then click Tangent and click
an arc: the line is tangent to the arc and is still selected. Several
selected lines stay selected in the order you selected them. When a
constraint joins two selected points into one, the point that remains
stays selected. After a constraint that used the selection, the
constraint tool ends. The same constraint chosen again right away does
not repeat on that selection: it clears it and lets you pick the next
geometry. Press Esc or click empty space in the sketch to clear the
selection.

To have nothing selected after each constraint instead, clear **Keep
selection** in the Sketch Palette's Settings, beside Construction (X), or
**Keep the selection after a constraint** in Preferences › Sketch: both
boxes are the same setting, on by default, and MitCad remembers it. While
it is off, a constraint applied to the selection (for example, two lines
selected and Shift+E) leaves nothing selected, a constraint tool that took
part of the selection does not select it again, and Construction (X) on
selected curves clears the selection after converting them. Your next
click starts a new selection.

If the sketch refuses some of the constraints, MitCad leaves them out
with a message. The sketch refuses a constraint that is already implied
or that conflicts. MitCad also refuses a constraint that would
over-constrain the sketch, with a message. When you click geometry that
a constraint tool does not take, the status line tells why. It also tells
why when the constraint does not take what you selected before you chose
it, for example a point and two lines for Midpoint: the selection stays
as it is, and the tool waits for your picks. The message goes away when you
pick something the tool takes, or end the tool.

The end of an offset of a spline or an ellipse follows its source, so only
Coincident can hold a point to it, and it takes no dimension. When the end
of a line, or another point of your sketch, lies on the offset's end,
Symmetry, Midpoint, Horizontal/Vertical, Fix/Unfix and Sketch Dimension take
your point there. For example, click Symmetry, then both ends of such a line
and a third point, to keep the third point at the line's middle.

**Conflicting constraints.** When a change cannot hold with the
constraints and dimensions the sketch has, MitCad refuses it and says
so, for example *the fillet can't hold with other constraints of the
sketch (in conflict: 1)*. When only projected or fixed geometry blocks
it, the message says *projected geometry* or *fixed geometry*. While the
message shows, the blocking constraints' symbols, the dimensions and the
curves they are on are drawn in red in the sketch. When you point at the
message in a command panel, they are drawn in the highlight color.
Delete or change the blocking constraint, or choose a value that fits.
When a single constraint or dimension blocks a new one, the message has
a **Replace** button: it deletes the blocking item and adds the new one
in one step, which one Undo takes back. A dimension that a single item
blocks is added as driven first, and its warning says whether a
constraint or another dimension blocks it (the item is drawn in red):
**Replace** deletes the item and makes the new dimension driving with
the value you typed. To replace at once, hold Shift at the click that
adds a constraint, or press Shift+Enter in a dimension's value. When
fixed geometry or several items block it, there is no button. Any other
click, Esc or another tool takes the button away.
If the sketch itself no longer solves, the Sketch Palette shows
*Conflicting constraints* as a link: click it to select the constraints
and dimensions that conflict.

Symmetry of two circles or arcs makes their radii equal. If dimensions
or an Equal constraint already fix both radii, Symmetry mirrors only
their positions. If another constraint on one of the circles then
becomes redundant, MitCad removes it and tells you, but it never removes
a dimension.

**Symmetry about a point.** The last selection of Symmetry is a line to
mirror about or a point to use as the center. About a point, the two
points or curves stay opposite each other and the same distance from
the center, as if one were the other turned half a turn about it. The
center can be the sketch's origin, any point of the sketch, the end of a
curve or the middle of a line or an arc. For example, to keep two lines
opposite each other about the origin, click Symmetry, click an end of
the first line, the matching end of the second line and the origin; then
do the same with the other two ends. No construction lines are needed.
You can also click the two lines and then the origin: each end of one
line is then opposite the nearer end of the other. Two circles about a
point also get equal radii, and two arcs keep their starts and ends
opposite. The Symmetry symbol shows at both points or curves and at the
center. A center point that is free to move keeps the two around it
when you drag it.

The center can also be a point of an ellipse or an elliptical arc: the
end of its major axis, or a point you have placed on it. For example, to
keep an ellipse halfway along a construction line, click Symmetry, the
line's two ends and then the point of the ellipse. The point moves to the
middle of the line and the ellipse changes its size to follow. If a
dimension holds the ellipse's size so that the point can't get there,
Symmetry is not added and the message names the dimension.

Perpendicular takes two lines, a line and a circle or arc, two
circles or arcs, or a line and a spline. A line perpendicular to a circle or arc passes through
its center. The line need not reach the arc: only its extension passes
through the center, as with two perpendicular lines. Two perpendicular
circles or arcs cross at right angles; for arcs the crossing may lie on
an arc's extension. The symbol is drawn where the curves meet. Circles
with the same center can't be perpendicular, so Perpendicular and
Concentric on the same two circles conflict.

A line perpendicular to a spline (a Fit Point Spline, a Control Point
Spline, or a curve that Offset makes from a spline, also from a projected
one) stands at right angles to the spline's direction where they meet.
When the line already meets the spline, at a point held on it with
Coincident (anywhere along it, also between fit points), at a fit point
or at an end, the right angle is kept there, and the line turns about that
point as you edit the spline. Otherwise the line is held where it crosses
the spline, and where you click the spline chooses the crossing: when the
line crosses the spline more than once, the right angle is kept at the
crossing nearest your click, and stays at that crossing as you edit the
spline or its offset and after you save and open the design. A line that
does not reach the spline at all (nor would it if extended) is moved to
the point of the spline nearest your click. When you pick the line and
the spline from a selection made before the tool, there is no click on
the spline, and the line is held at the crossing where it is nearest to
being at right angles already. Nothing else is added to the sketch: deleting the
Perpendicular leaves the Coincident and the rest as they were. A spline
can be perpendicular only to a line, not to a circle, an arc or another
spline.

A constraint that the others already hold only in part is kept when it
fixes something they leave free. For example, an arc tangent to two
lines at the same distance from a corner can slide along the corner's
middle line; a Coincident of its center with the corner fixes its
radius, although the tangents already keep the center on that middle
line. The Sketch Palette then warns in words what follows from what. A
constraint that fixes nothing new is refused, and the message says so.

A Distance between two lines is meant for parallel lines: it holds the
middle of one line at the distance from the other. If the lines are not
parallel, the Sketch Palette warns about it and the dimension is drawn in
the conflict color. Make the lines parallel again, or use an angle.

**Tangent at an end.** When the two curves share an end, or one of them
is a spline, Tangent and Curvature apply at the end where you pick each
curve. Pick each curve near the end where it should be tangent. While
you pick, the constraint's symbol shows that end. Thus a curve can be
tangent at both of its ends, to two curves or to the same curve twice.
When an end of a line or an arc already lies on a spline, held there with
Coincident anywhere along the spline or at a fit point, Tangent applies at
that end: the line or arc turns to follow the spline there, and the end
can still slide along the spline. This also works on a projected edge. A
circle and a spline that share a point are tangent at that point.
A line or a circle that shares no end with the other curve stays tangent
wherever the two curves touch. A spline whose two ends are at one point
becomes smooth there when you pick it twice for Tangent. A closed spline
is smooth where it closes already. Tangents of older designs keep their
meaning.

**Tangent when a dimension changes.** Tangent curves stay tangent, and
keep their side, when you change a dimension. For example, a slot whose
two arcs touch two splines moves along the splines and keeps its shape,
and an arc slot keeps its end arcs between its sides. A circle that moves
into a valley of a spline too tight for it goes on to touch the valley's
other side. A circle or an arc that touches a spline or an ellipse is
never taken to the other side of that curve: a value that only fits there
is refused, and the sketch stays as it was. To change the side, delete the
Tangent, move the circle or the arc across the curve and add the
Tangent again.

**Tangent from an end point.** Tangent also takes the end point of a
line, an arc or a spline and another curve, in either order: click the
end point and then the circle, for example. The end moves onto the other
curve, and its own curve becomes tangent to it at that end. Both
constraints are one step: one Undo takes back both. When Coincident
already holds the end on the curve, only Tangent is added. A point where
two curves join does not say which of the curves you mean: pick that
curve near the point instead. You can also select the end point and the
curve first and then click Tangent or press Shift+T. Curvature takes
curves only.

Coincident between the ends of two curves joins them to one point
(refer to [Sketch curve tools](#sketch-curve-tools)). Coincident between a
point and a circle, an arc or an ellipse moves the point to the place on
the curve nearest where it was, among the places its other constraints
let it reach. For example, the top end of a line held vertical goes to
the nearer of the two places where the line crosses the circle. The
curve, and the circles offset from it, keep their center and size. Only
if the point cannot reach the curve does the curve move. This is the same
whether you click the point and the curve or select them first; where
you click on the curve does not matter. The constraint tools also
take the sketch's axes and origin (refer to [Dimensions](#dimensions)).
Equal Spacing keeps intervals equal (refer to
[Equal Spacing](#equal-spacing)).

**Body edges and corners.** The constraint tools, except Fix/Unfix, also
take the edges and corners of bodies that lie in the sketch plane. You do
not have to project them first. For example, on a sketch on a cylinder's
end face, select Coincident, click a corner of a polygon and then the
face's outer edge: the corner goes onto the edge. MitCad projects the
edge into the sketch when it adds the constraint, linked to the body, and
the constraint holds the sketch geometry on the projection. The
projection and the constraint are one undo step. If the sketch has a
projection of the edge already, the constraint uses it. The projected
edge stays where the body has it, so the sketch's own geometry moves to
it. A constraint must have at least one point or curve of the sketch.
Selected body edges and corners in the sketch plane work in the same way.

Collinear also takes a straight body edge that is not in the sketch
plane, such as the edge of a lower body that you see past the face you
sketch on. Select a sketch line and the edge, before or after you start
Collinear (Shift+L). MitCad projects the edge onto the sketch plane,
linked to the body, and puts the line on the projection, in one undo
step. When the body changes, the line follows the edge. An edge that is
perpendicular to the sketch plane projects to a point, so Collinear
does not take it. Other edges that are not in the sketch plane can only
be dimensioned (refer to [Dimensions](#dimensions)).

**Inactive constraints and dimensions.** An inactive constraint or
dimension stays in the sketch, but it does not hold the geometry.
MitCad draws it pink, with dashed lines. Its tooltip tells why it is not
applied, for example "Not applied: not met in the imported file". An
import makes inactive the constraints and dimensions of a sketch that
the file's own geometry does not meet (refer to [.f3d
import](import-and-export.md#f3d-import)). An inactive dimension keeps its value and its
parameter.

Right-click a selected inactive constraint or dimension and select
**Activate** to apply it. If the sketch cannot solve with it, or if it
over-constrains the sketch, MitCad does not activate it and shows the
reason. Then change the geometry or delete the constraints that are in
conflict, and try again. **Deactivate** in the same menu makes an
active constraint or dimension inactive. **Delete** removes it. An
equal spacing and its spacing dimension go together: the dimension of an
inactive equal spacing is drawn inactive too, and **Activate** on it
activates both.

### Projections

**Project** (P, in Create › Project / Intersect) projects references from
the bodies into the sketch. Each body, face, edge, vertex, sketch curve, axis
or point that you click goes into the sketch at once, and Project stays
on for the next click. Click a source a second time to remove what that
click added; geometry that a later click uses stays. Each click is one
undo step. Esc, Close, a right-click in the view or another sketch tool
ends Project and keeps what it added. After that, select projected
geometry and press Delete to remove it.

The **▸** beside **Geometry** lists your picks. Point at a row to
highlight both its source and what it added to your sketch, which may
lie over the source. Click a row and then **✕** (*Remove highlighted row
from selection*) beside the list to remove that pick and what it added;
the ✕ is grayed out until you click a row.

Select a whole **body** to get its silhouette: the outline of everything
it covers, seen along the sketch normal. It does not matter how the view
is turned or whether the sketch plane cuts the body. An opening that goes
right through the body along the normal gives an inner outline. Steps and
blind pockets give no lines. A click on a body takes the face or edge
under the pointer first. To take the body, click it in the browser, hold
still over it in the view and choose it from the pick list, or empty the
*Body faces* row of the Selection Filter. With *Projection Link* on, the
silhouette follows the body when it changes or moves.

Double-click a curve of another sketch to project its whole profile, as
a double-click selects a profile in the sketch you edit: the smallest
closed loop the curve bounds in its sketch or, when it bounds none, the
open chain the curve is part of. Only curves of the same type as the
clicked one (normal or construction) are taken. The curve your first
click projected stays, the loop's other curves are added, and the
double-click is one undo step. Curves of the loop that are in the sketch
already are not projected again. Clicking one of the loop's curves once
more later removes that curve alone. In **Project with Options…** a
double-click puts the loop into the picks together.

Above its picks, Project's panel has two settings that MitCad keeps
until you change them, also after a restart:

- **Project the Face's Edges into a Sketch on a Face** is the same
  setting as *Project the face's edges into a sketch on a face* in the
  Sketch page of Preferences: checking or clearing it in either place
  changes both. It takes effect when you next create a sketch on a
  planar face. The settings button in the Project card's title row,
  beside Help, opens the setting in Preferences.
- **Geometry Type**, *Normal* or *Construction*, is the type of what
  your next clicks project. Construction curves guide and constrain
  your drawing but bound no profile. While the face's edges are
  projected into new sketches, the outline of the next sketch on a
  planar face gets this type too. Changing the type does not change
  what you projected before, and it is not an undo step. Project starts
  with the type you chose last, or with *Construction* when
  **Construction (X)** is on as Project starts. Pressing X while Project
  runs, with no curves of the sketch selected, switches the type for
  this run (the panel shows it) and turns Construction (X) on or off to
  match; with curves selected, X converts them as always.

Project also takes an open edge of a surface body: an edge along the
border of a surface, such as one of the four edges of a surface extruded
from a single sketch line. Click it as any other edge; Project takes
that one edge, not the whole border. Such an edge has no name of its
own, so MitCad keeps it by the border it lies on and a point on the
edge. When the surface changes, the projection follows the edge of that
border nearest that point.

Projected geometry is linked: it follows its source when the design
changes. To get fixed copies by default, turn off **Preferences › Sketch ›
Link projected geometry by default**. MitCad still remembers the source
of such copies. Right-click projected geometry and choose **Projection
Link** to turn its link off or on again. The check mark shows whether the
geometry follows its source now. When you turn the link on, the geometry
moves to where its source is now, and the constraints, dimensions and
profiles that use it stay. If the source is gone, or if MitCad did not
record a source (copies made in earlier versions), MitCad tells you why
and the geometry stays as it is.

**Project with Options…**, beside Project, shows the picks as a preview
first and adds them together with OK. Its options are *Projection Link*
for this time only, *Link to Assembly* when you edit a design in place,
and *Position* for a saved Position of the assembly.

When you edit a design in place, Project fixes what you click of the
assembly around it where it is now, as Project with Options… does with
*Link to Assembly* off. Such geometry does not follow the assembly and
has no source for Projection Link, because the design opens without the
assembly. To keep it linked to the assembly's file, use Project with
Options… and turn on *Link to Assembly*.

When the sketch's projections of other components are all seen in the
same saved Position, Project shows what you click of other components in
that Position too, as Project with Options… does with that Position
chosen. Such geometry is always linked. To use the design as it is now
instead, use Project with Options… and choose *As Shown*.

MitCad draws projected geometry purple. The drawing
tools snap to edges and corners in the sketch plane, to the centers of
round edges out of it and to where the plane cuts the bodies. Sketch Dimension
also takes edges and corners that are not in the plane. The drawing tools and
Sketch Dimension project corners and edges of bodies as Project does it
(refer to [Snaps and auto constraints](#snaps-and-auto-constraints) and
[Dimensions](#dimensions)).

Projected geometry obeys these rules:

- A curve that you draw from a projected point gets an end point of its
  own, held on the projected point by a coincident constraint. If you
  delete the projected point, the curve stays. In a design from an
  earlier version, a curve can use the projected point as its own end:
  when you delete the projected point, that end stays as an ordinary
  sketch point and the curve stays.
- Projected geometry is fixed. A dimension to sketch geometry moves
  that geometry. A dimension between two projected edges is driven.
- When the source of a projection moves, the sketch geometry that you
  dimensioned or constrained to the projection moves with it. That
  geometry stays on the side of the projection that it had when you last
  edited the sketch, also when the move is as large as the dimension or
  larger. This applies to distance dimensions, tangent distances, offsets
  and tangencies.
- If the sketch already has a projection of the same edge or corner,
  MitCad uses that projection again. This also applies to an edge of a
  face that you projected before, and to a face after one of its edges:
  the sketch gets no second curve on the edge, and the new curves end
  on the points that are already there. Thus the outline stays one
  chain for Offset. A face beside a face that you projected keeps its
  own line on the edge that they share, so that each outline stays one
  chain.
- Whether two projected curves or points are the same depends on the
  size of the projected geometry, not on its distance from the sketch
  origin. A body that lies far from the origin, such as one extruded
  from a DXF drawing at its own coordinates, projects the same as one
  at the origin: edges a few millimeters apart stay separate curves.
  The same holds for a body vertex or edge that you snap to or
  dimension in a sketch: a corner a few millimeters from one that you
  used before gets its own point.
- A face is projected as you see it along the sketch normal. A curved
  face gets its outline: the side of a cylinder on a plane parallel to
  its axis becomes a rectangle, a cone becomes a trapezoid, and a sphere
  becomes a circle. The seam of a round face, where its surface closes,
  is not projected when it is not on the outline. A cylinder seen along
  its axis gives only its circles. With *Projection Link* on, the outline
  follows the face, for example when you change the radius of the
  cylinder.
- The round rim of a hole comes in as a circle and a straight edge as a
  line, also on a sheet metal part that a Sheet Cut or another sheet
  command built again. A linked circle stays a circle, with its
  dimensions, when you add such a command before the sketch. A sketch
  that you saved with a spline for such a rim keeps the spline and what
  is on it.
- **Convert to Unlinked Sketch Geometry** makes projected geometry ordinary,
  editable sketch geometry that no longer follows its source, also the
  projected outline of a selected profile
  (refer to [Sketch curve tools](#sketch-curve-tools)).
- A new sketch on a planar face starts with the face's outline as a
  linked projection, unless you turn that off in the preferences (refer
  to [Sketch mode](#sketch-mode)). The outline lies on the face's edges
  that bound the sketch's profiles; the profiles are the same with it
  as without it.
- Project has selection rows of its own while it runs (refer to
  [Selection in sketch mode](#selection-in-sketch-mode)).
- In an assembly with saved Positions, Project with Options… and
  Intersect with Options… have a **Position** beside the picks: another
  component's geometry is projected where that Position puts it, and
  stays there when the assembly moves (refer to [Positions](components-and-assemblies.md#positions)).
  Project and Intersect use the Position that the sketch's other
  projections of other components are seen in.
- To bring the curves in as guides, turn on *Construction (X)* in the
  Sketch Palette with nothing selected, or press **X**, before or while
  Project runs. The projected curves are then construction geometry:
  they do not bound profiles. Projected points stay points. This works
  for every kind of geometry that Project takes, with *Projection Link*
  on or off; linked construction curves follow their source and stay
  construction geometry. Curves that are already in the sketch keep
  their kind: a construction projection over a normal projected curve
  adds a construction curve beside it.

Project also takes the curves and points of other sketches: lines,
arcs, circles, ellipses, splines and points, also construction and
projected geometry. Click them in the view while Project runs, or select
a whole sketch in the browser to get all its curves. The sketch must come
before the edited sketch in the timeline. If you select geometry of a
later sketch, the panel shows the reason and OK is not available. You can
also select the sketches of other components.

- With *Projection Link* on, the projected curves follow the other
  sketch: when you edit it or change its dimensions or parameters, they
  move with it. If you delete a curve there, its projection keeps its
  last place and the sketch shows a warning, as for a body edge that is
  gone. With *Projection Link* off, you get fixed copies.
- The sketches can be on any planes. On the same plane you get exact
  copies. On a parallel plane you get the same shapes. On a plane at an
  angle, MitCad flattens the curves along the sketch normal, as for
  body edges: a circle becomes an ellipse, and a line across the angle
  becomes shorter.

**Intersect** (Create › Project / Intersect) adds the curves where the sketch
plane cuts the bodies and faces that you select. It adds points where
the sketch plane crosses the edges that you select. For a body, MitCad
cuts every face of the body. For example, a sketch through a shaft gets
the section of the shaft as a circle. Project is different: it flattens
edges onto the sketch plane.

Each body, face, edge, curve, plane or axis that you click goes into the
sketch at once, and Intersect stays on for the next click. Click a source
a second time to remove what that click added; geometry that another
click uses stays. Each click is one undo step. Esc, Close, a right-click
in the view or another sketch tool ends Intersect and keeps what it
added.

- The curves and points follow the design when the design changes, as
  projected geometry does. To get fixed curves by default, turn off
  **Preferences › Sketch › Link projected geometry by default**.
- You can also select the faces, edges and bodies of other components.
- If the sketch plane does not cut a selection, MitCad tells you why and
  does not add it.
- Intersect is also in the context menu of a face or an edge, after
  Project. The command search also finds it with the word "section".

**Intersect with Options…**, beside Intersect, shows the picks as a
preview first and adds them together with OK. Its options are
*Projection Link* for this time only, and *Position* for a saved
Position of the assembly. If the sketch plane does not cut a selection,
the panel shows the reason and OK is not available.

Intersect also takes the curves and points of other sketches. It adds
a point at each place where the sketch plane crosses a curve that you
select. For example, a circle in a sketch on XY crosses a sketch on XZ
through its center at two points, which you can use for a rail of a
loft. Click the curves in the view while Intersect runs, or select a
whole sketch in the browser: MitCad then uses each curve that crosses
the plane. As for Project, the other sketch must come before the edited
sketch in the timeline, and the edited sketch's own geometry is not
available.

- With *Projection Link* on, the points follow the other sketch when
  you edit it or change its dimensions or parameters.
- If the sketch plane does not cross a curve that you select, MitCad tells
  you why and does not add it.
- Intersect has selection rows of its own while it runs, with a row for
  other sketches' curves and points (refer to
  [Selection in sketch mode](#selection-in-sketch-mode)).

#### Construction planes, axes and points as references

Project and Intersect also take the construction planes, axes and points
of the design, and the planes, axes and origin point of the Origin folder.
Click them in the view, or click their rows in the browser, while the
command runs. The construction feature must come before the edited
sketch in the timeline.

- **Project** of a construction point adds a projected point where the
  point falls on the sketch plane, straight along the sketch normal.
- **Project** of a construction axis adds a guide line along the axis, as
  you see it along the sketch normal. The line is 100 mm long, with its
  middle where the axis's origin falls on the plane. If the axis is
  normal to the sketch, you get a point where it crosses the plane.
- **Intersect** of a construction plane adds a guide line along the line
  where the plane crosses the sketch plane, 100 mm long, with its middle
  at the point of that line that is nearest the plane's origin. If the
  plane is parallel to the sketch plane, or is the sketch plane, there is
  no single line: the panel shows the reason and OK is not available.
- **Intersect** of a construction axis adds a point where the axis
  crosses the sketch plane.
- Guide lines are construction geometry: they do not bound profiles. Use
  them, and the points, for dimensions and constraints as you use other
  projected geometry.
- With *Projection Link* on, the guides and points follow the
  construction feature when you edit it or change its parameters, also
  after you save and open the design again. With *Projection Link* off,
  they stay where you made them.
- Project does not take a construction plane, and Intersect does not take
  a construction point: the panel says which command to use.

**Clean Up Projections** (Create › Project / Intersect) removes projected curves
that repeat another curve, and projected lines that lie on another
line. It keeps their constraints and dimensions on the curve that
stays. *Merge Overlapping Lines* also takes a projected line that lies
on a longer line, and unlinked lines that overlap. A merged line
follows one source only.

**Clean Up Stale Projections** is also a button on the sketch palette
while the sketch has stale projections. It removes the projected curves
that no longer match their source and that nothing uses. It trims the
projected curves that the profiles still use. It unlinks the
projections that cannot follow.

**Project Again** (Create › Project / Intersect) repairs a linked projection
that no longer follows its source, for example after the source face
changed its shape. It projects the source again and moves the
constraints and dimensions of the old curves to the new curves that
take their place, so that the geometry you drew around the projection
follows it. The sketch palette shows a *Project Again* button beside
*Clean Up Stale Projections* under the warning, and the context menu
of the sketch in the timeline and in the browser has *Project Again*
too.

- A constraint or a dimension moves only when its curves and points
  map clearly to new ones. One that does not stays on the old curve,
  which stays in the sketch as construction geometry, and the panel
  lists it. Check these and constrain the new curves as necessary.
- The new curves keep the names of the curves they replace, so that
  the profiles keep their names where their outline is the same. If a
  profile that a later feature uses changes its name, the panel says so.
- A projection that only moved or changed its size follows its source
  without Project Again.

#### A master sketch for several components

One sketch can hold the main dimensions of a design (the outline, the
hole positions, the place of a rib) and drive the components made from
it. Make the master sketch in the parent component. In each child
component, make a sketch of its own and project the whole master sketch
into it: start **Project** or **Project with Options…**, click the master
sketch's row in the Browser (or its step in the Timeline) and keep
**Projection Link** on. Each curve of the master sketch comes in as a
linked curve. Use the closed profiles of the child's sketch for a new
body, a join or a cut, and add the child's own curves (a side cut, for
example) beside them. A later child can project the master sketch and
a child's sketch in the same way.

- A feature that needs no sketch of its own in the child can also use
  the master sketch's profiles directly: pick them in the Extrude panel.
- A sketch can project only a sketch that is before it in the timeline.
  A later sketch is refused, because it does not exist yet at that step.
  Move the steps in the Timeline where what they use allows it.
- When you change a dimension of the master sketch or move its curves,
  the projected curves follow it. You do not have to do anything.
- When you **add a curve** to the master sketch (another hole, for
  example) or **delete one**, right-click the child's sketch in the
  Timeline or in the Browser, or right-click in the sketch while you edit
  it, and choose **Project Sketch Again**. The panel previews the
  result. It shows how many curves it adds, updates and takes out, and it
  warns about what you must check: constraints and dimensions that stay
  on old curves, curves that stay as construction geometry because
  something still uses them, and profiles of later features whose names
  change. **OK** keeps the result as one Undo step. **Cancel** leaves the
  sketch and the features as they were.
- The curves that did not change keep their names, and so do the
  constraints and the profiles that use them.
- **Replacement** follows another earlier sketch of the same component
  instead of the projected one. MitCad matches the curves of the new
  sketch to the projected curves by their shape and position. The
  matched curves keep their names and constraints. A curve that it
  cannot match with certainty is taken out and the panel tells you;
  project that curve separately if you need it. A sketch that is later
  in the timeline, the sketch itself, or a sketch that uses the
  edited sketch is refused, and the panel tells you why.
- When the child is placed more than once, or the sketch projects the
  master sketch through two occurrences, choose the one to update in
  **Projected Sketch**. MitCad does not change the other one.
- With Projection Link off, the projected curves stay where they are.
  Turn **Projection Link** on for them first to update them.
- Both ends of each such link show the chain in the Browser (refer to
  **See which components use each other's geometry**). Hold the pointer
  on it to see which sketch uses the master sketch, and where.

Other ways to share a sketch:

- **Move to Component** moves a sketch with what goes with it into
  another component, when the sketch itself belongs there.
- **Copy** and **Paste** make an independent copy of a sketch. The copy
  does not follow the original.
- To share one sketch among designs, save it in a design of its own,
  insert that design as a linked component, and use **Update Link** after
  you save a change to it.

**A snapshot of a face.** To use a face of another component as a fixed
2D reference, project the face with Projection Link off: its outline
stays where it is on the sketch's plane. Use **Convert to Unlinked
Sketch Geometry** to make those curves editable. When the faces and
edges themselves must stay selectable in 3D, use **Reference Geometry**
and, to keep their present shape, **Detach from Source** (refer to
**Reference Geometry and Reference Edges**).

### Equal Spacing

**Equal Spacing** (Constraints) keeps the intervals between three or
more independent objects equal. It does not copy the objects. The
objects can be points, circles and arcs (their centers) and lines
(their midpoints), mixed as necessary.

Select how MitCad measures the intervals:

| Measurement | Interval |
| --- | --- |
| Horizontal | Along x |
| Vertical | Along y |
| Along a Line | Along a line that you select |
| Point to Point | The distances, as a chain that can bend |

Only successive intervals count (A-B, B-C, C-D). Equal Spacing aligns
nothing, and it makes no size equal. For example, an arc spaced by its
center keeps its radius when the radius is dimensioned.

Horizontal, vertical and along spacings take the objects in their order
along the direction. When two objects are at the same place along the
direction, the panel names them. Then order the list and check Keep
Listed Order.

A point-to-point chain follows the order of the list. Objects selected
in the panel come in the order clicked. For a selection made before the
command, check Chain in Listed Order when the list is correct. The
preview draws the chain with the numbers 1, 2, 3.

Without a dimension, the intervals stay equal, but their size is free.
**Common Spacing Dimension** adds one dimension that sets every
interval. If you select three or more such objects and press Dimension
(D), Equal Spacing Dimension opens directly, with the current mean
interval. You can type over that value. When you edit that one value,
every interval changes. When you delete it, the intervals stay equal.

A double-click on the symbol of the equal spacing opens **Edit Equal
Spacing**. The command is also in the context menu of a right-clicked
symbol. It changes the objects, their order, the measurement and the
dimension. When you delete one of the objects, MitCad takes it out of
the chain. With fewer than three objects left, MitCad removes the
constraint.

Copies of a sketch pattern are spaced by the pattern. Change them with
Edit Pattern.

### Auto Constrain

**Auto Constrain** (Constraints) makes a sketch fully constrained in
one step. Use it on a sketch that has few constraints or none: an
imported DXF drawing, a sketch drawn without the auto constraints, or a
sketch whose constraints you deleted. It works on the selected curves
and points. When nothing is selected, it works on the whole sketch.

First, MitCad adds the relations that the geometry already has. Then it
adds dimensions for what is still free:

1. **Relations.** Curve ends at the same place are joined. MitCad then
   looks for points at the middle of a line or on a curve, smooth
   (tangent) joins of lines and arcs, equal radii, horizontal and
   vertical lines, collinear, perpendicular and parallel lines, equal
   lengths, concentric circles and arcs, points symmetric about a
   construction line or an axis, and points at the origin or on an axis.
2. **Dimensions.** The sizes come first: line lengths, radii and
   diameters, and the angle between two lines that meet at an angle
   that is not 90 degrees. Next, the tangent handles of a Fit Point
   Spline: a fit point whose handle has a handle constraint or a handle
   dimension gets the handle's length and its angle to the x axis, as
   far as they are still free. A handle that is horizontal or vertical
   gets only its length, and a handle with a length gets only its angle.
   The two handles of a fit point share one tangent, so one of them gets
   the dimensions.
   Then the positions: the horizontal and
   vertical distance of a point from the origin, and the angle of a line
   to the x axis when the shape can still turn. Last, every other fit
   point of a Fit Point Spline, with an automatic tangent or one of its
   own, gets a handle length and a handle angle too, so that no handle
   of the spline can be dragged afterwards. Where a Tangent constraint
   holds an end of the spline, that end gets only the length; where a
   Curvature constraint holds an end, it gets nothing. These do not
   change how many degrees of freedom are left. Each dimension has the
   value that the geometry has now, so nothing moves and a spline keeps
   its shape. The values are placed next to their curves.

The panel has two tolerances. **Length Tolerance** (0.01 mm) is how far
apart two places can be and still count as one place. It is also how far
MitCad can move a point to make a relation true. **Angle Tolerance**
(0.5 degrees) is how far from horizontal, vertical, perpendicular or
parallel a line can be. A relation that would move a point more than the
length tolerance is not added. MitCad also does not add a relation or a
dimension that the others already set, or one that conflicts with them.

Clear **Dimensions** to add only the relations, or clear **Relations**
to add only the dimensions. The panel tells you what the command adds
and how many degrees of freedom are left. OK adds it all as one step,
so one Undo removes it.

### Text, fonts and QR codes

Text letters are profiles: the letters are regions, and their openings
are holes. A font that draws a letter as overlapping strokes (a T as a
bar and a stem, an R as a stem, a bowl and a leg) gives the same: each
letter is one region with no edges inside it, and its openings are
holes, so one click picks the whole letter for Extrude or Emboss. Where
a font's curves cross again just beside a corner (the crotch of an h),
the letter ends where they cross. A
letter made of pieces apart (the dot of an i) has a region per piece.
Letters placed over each other stay separate letters. A feature saved
while such a letter was still in pieces finds the whole letter and warns
that it found the region again after a change. The copies of sketch
patterns follow their originals. Edit
Text, Edit Pattern and Edit Offset change texts, patterns and offsets
later.

**Placing a text:** a click with the **Text** tool places a text that
starts there. A drag draws a frame for the text. The Text tool's panel
then opens with the same settings as Edit Text: the font and its style,
the height, the angle, the alignment, the spacing and the rest. Type the
text in the field in the view or in **Text** in the panel, and the height
in the view or in **Height**: both show the same. The view shows the text
with the settings as you change them. **OK**, or Enter in the view, adds
the text, and one Undo takes it away with all of its settings. **Cancel**
or Esc adds nothing. The tool then waits for the next text; Esc ends it.
For a text with the default settings, type it in the view and press
Enter.

**Text in a frame:** a text in a frame breaks its lines
at spaces to fit the frame's width, so a long text that you type fits
the frame. A word wider than the frame stays whole on a line of its
own. The lines follow the height, the font, the alignment and the
frame: drag a corner of the frame and the text fits the new width. A
text that is taller than its frame keeps its top and runs on below the
frame. Nothing is cut off, and the text is made smaller only with
**Fit to Frame** (below).

In Edit Text, **Text** has several lines. Enter starts a new line, and
Ctrl+Enter (Cmd+Enter on macOS) or **OK** applies the change. Tab
moves to the next field. **Wrap in Frame** is shown for a text in a
frame. Turn it off to keep each line of the text on one line.

**Laying out labels and nameplates.** Edit Text also sets:

- **Line Spacing**: the distance from one line's baseline to the next.
  0 or an empty field uses the font's own spacing.
- **Width Scale (%)**: how wide the characters are. 80 makes each letter
  and the space it takes 80 % as wide, as high as before. The wrap, the
  alignment, **Fit on Path** and **Character Spacing (%)** use the
  narrower letters.
- **Frame Margin** (a text in a frame): the space kept free inside each
  of the frame's four sides. The lines wrap and align in the frame less
  the margin.
- **Fit to Frame** (a text in a frame): a text that is taller than the
  frame less its margin, or that has a line wider than it, is made
  smaller until it fits. Its height and its line spacing get smaller
  together, and it is never made larger than its **Height**. The panel
  says the height that it uses.

Line Spacing, Width Scale (%) and Frame Margin take a parameter or a
formula, as Height does.

**Angle** turns a text about its anchor. For a text in a frame it turns
the frame with the text, about the corner where the frame starts, and the
frame keeps its size and its square corners. An angle dimension on a side
of the frame holds the frame's direction: Angle then changes the value of
that dimension, also to a parameter or a formula. Without such a
dimension, a formula typed into the Angle of a text in a frame turns the
frame once and is not kept. If other constraints hold the frame, MitCad
says that it cannot turn and leaves it as it is.

**Text on a path:** pick a sketch curve in **Path** of Edit Text and the
text runs along it. **Vertical Alignment** then says which height of
the text is on the curve: **Baseline** (the text on the curve), **Top**
(it hangs from the curve), **Middle** (the curve runs through the middle
of the text, so a part number sits centered on a part's centerline) or
**Bottom**. The text follows the curve when the sketch changes, and an
Extrude of it is as it is drawn. **Fit on Path** spreads the text over
the whole curve, and **Flip Vertical** moves it to the curve's other
side; a Middle text stays centered.

A double-click on a text opens Edit Text, and so does **Edit Text** in
the context menu of a right-clicked text. Zoomed in, a click inside a
letter or inside a letter's opening (the hole of an "o") selects that
region, not the outline. Edit Text is there too: the double-click and
the context menu edit the text the region belongs to.

In **Profiles** of **Extrude** (Type Extrude) and **Emboss**, a click on
the outline of a text, from outside the letters, selects the whole text
as one profile: all its letters, without the openings of the letters.
The profile follows the text when you edit it, or when a parameter or a
configuration changes it (see "Sketch text from a parameter"). A click
inside a letter still selects that letter alone, or inside an opening
that opening alone, also close to the outline. A click
inside a letter of a text that Profiles hold as a whole removes that
letter; the other letters stay, each as a profile of its own. When you
select the last missing letter, Profiles hold the whole text again. A
frame around the text selects it without the openings of its letters.

**Fonts** (Edit Text, and the typed text of a V-Carve or a Trace): the font chooser lists the bundled
Droid Sans and Relief SingleLine CAD (single lines, for engraving: refer to the note below),
then the installed fonts (also the fonts installed for your user account
only), then the font files of the folders of
**Preferences › Fonts**. Each font has a preview ("Ag" in the font, in
the text color of the light or the dark theme). The closed chooser shows
the chosen font's name beside its preview; when the panel is narrow, the
chooser goes under its label, and a long name is shortened at its end
(the list and the chooser's tooltip show it whole). **File…** beside the
chooser selects any font file (`.ttf`, `.otf`, `.ttc`, `.woff`,
`.woff2`). A font installed while MitCad runs is in the list after a
restart. When the selected font is not installed, the text takes Droid
Sans and a warning says so.

A text in a font file keeps the file's outlines, its path and its
license note in the design. Thus the design looks the same on a
computer without the file. On such a computer, a new string or style
asks for the file again. MitCad finds a file of the same name in the
font folders by itself.

A font file is one face. Bold leaves it as it is: select the bold file.
Italic slants an upright font.

**Single-line fonts:** in Relief SingleLine CAD, and in a font file of the
same kind, each stroke of a letter is one line and has no width. A Trace
cuts it in one pass. Such a letter has no area to extrude or to V-carve,
except where its line goes all round, as in an o.

**Right-to-left and joined scripts:** Hebrew, Arabic and other scripts
join their letters or carry marks. MitCad shapes them as the font says,
with joined forms, ligatures and marks. They are read from right to
left. A line that mixes them with Latin text or numbers is ordered as
it is read. This works with font files and with installed fonts that
have the script. The bundled Droid Sans has neither Hebrew nor Arabic.
In it, an Arabic letter comes from the system's Arabic font where there
is one (on Windows and macOS), letter by letter and not joined. Select a
font with the script for joined text.

Joined letters overlap a little. Thus extrude the whole word.

**QR Code** (Create › Text) makes a QR code of a text or an address.
You set its module size, its error correction and its lower left
corner. The error correction is L, M, Q or H: about 7 to 30 % of the
code can be lost. The module size and the corner also take a parameter
or a formula; the code then follows it when the parameter changes, and
Edit QR Code shows the formula again. The dark modules are profiles. Extrude started next
takes all of the code at once. Thus it extrudes or engraves the code as
one.

A double-click on the code opens Edit QR Code (content, module size,
error correction). This also applies to a double-click inside a dark
module or a light square of the code, and to its context menu.

**Explode Text** (the context menu of a text or a QR code, or of a
region inside a letter) turns the text into ordinary sketch curves where
it is: a line for each straight piece of its outlines and a spline for
each curved piece. The letters stay closed and bound the same profiles.
After that, Trim, Offset and the other sketch tools take the curves, but
the text can no longer be edited as a text. A text that follows a text
parameter is exploded with its current text, and the parameter stays.
Explode Text is one step of Undo. Features made from the letters before
(an extrusion, a fillet on a letter's edge) keep working: MitCad gives
them the new curves. If it cannot find a piece that a feature uses, the
message says which feature to check.

A stencil for cutting needs bridges that hold the islands of letters
such as "O" and "A". A stencil font has them already, so its text needs
no change. With another font, draw lines across the letters where the
bridges go, explode the text and trim the pieces between the lines. The
bridges split the letters into separate profiles.

A sketch's **Export DXF** writes its texts and QR codes as their
outlines (lines and splines), so the file has the letters for a laser
or a router.

### Selection in sketch mode

While you edit a sketch, the **Selection Filter** button of the Select
group of the Sketch tab says what a click and a window select. Each row
cycles through three states when you click it:

- An empty square: the row cannot be selected
- A filled square: a click selects it
- A square with a cross: a click and a window select it, in both drag
  directions

Each sketch edit starts with these defaults:

| Row | Default |
| --- | --- |
| Sketch geometry, construction geometry, projected geometry | cross |
| Dimensions, constraints, profiles, visible body edges | square |
| Occluded body edges, body faces, body vertices, bodies, components, planes/axes/points | empty |

Thus a window selects the sketch's ordinary, construction and projected
geometry together, and nothing of the bodies. A click on a body edge in
sight selects it. A click on an edge behind faces does not. The view at
the moment decides if an edge is in sight. When you orbit, this
changes. For an edge that is partly hidden, the part that you click or
that is inside the window counts.

Dimensions and constraints have a row each, so that a window can select
only the one or the other. Set **Dimensions** to a cross to select all
the dimensions inside a window, or **Constraints** to select all the
constraints. The fix symbols of fixed points and curves count as
constraints. A click also follows each row: with Dimensions empty, a
click on a dimension does not select it, but a click on a constraint
does.

The rows only concern the edited sketch. You cannot select the geometry
of other sketches, except while Project or Intersect runs, and you cannot select
hidden bodies. *Reset to
Defaults* restores the rows. The Solid tab's filters are kept apart.
They apply again after the sketch.

**Shift+click** also selects what empty rows hold, for example an edge
behind a face. While Shift is down, the highlight under the pointer
shows this. When you release Shift, the highlight goes back.
Shift+click also adds an item to the selection, and a Shift+click on a
selected item removes it, as Ctrl+click (Command+click on macOS) does.
The other selected items stay, and a Shift+click on empty space keeps
the selection. Ctrl+Shift+click does the same. Shift with a window adds
to the selection, but it does not go beyond the filter.

Shift with the other mouse buttons and the wheel navigates as before. A
right click offers the commands for what Shift+click would select. Thus
a face still offers Project.

**Click adds to the selection in sketches** (Preferences › Sketch, off
by default) selects several items without Ctrl. While it is on, a click
with no tool running adds an item to the selection, and a click on a
selected item removes it, as Ctrl+click does. A click on empty space or
Esc clears the selection. Ctrl+click and Shift+click still add and
remove, and on empty space they keep the selection. A right click on an
item that is not selected adds it, and the menu offers the commands for
all that is selected. A window, and the picks of tools and commands such as Sketch Dimension,
the constraints, Project and Intersect, work as before. A double-click
is two clicks: on a line it adds the line and removes it again.

**Project** (P) has rows of its own while it runs, shown in the same
control:

| Row | Setting |
| --- | --- |
| Visible body edges | cross |
| Occluded edges | empty |
| Faces, vertices and bodies | square |
| Other sketches' curves and points, intersection curves | cross |
| Planes, axes and points | square |

You can change the rows while Project runs. Shift+click
reaches an edge behind faces. Project takes nothing but bodies and their
edges, faces and vertices, curves and points of other sketches, the
curves of Intersection Curves, and construction axes and points. OK and Cancel bring back the sketch's rows as they were. The
projected geometry then follows the projected geometry row.

**Intersect** has rows of its own too: the same as Project's, but without
the vertices. Other sketches' curves and points are a cross, as
for Project. Its *Planes, axes and points* row takes construction planes
and axes.

**While a command shows its preview** (Offset, Mirror, the patterns and
others), the curves, points and dimensions it is about to make are drawn
in the blue of the drawing tools' previews, construction curves in the
construction color. You cannot pick them yet: a click on one leaves the
command's selection as it is, and the status line says why. After OK they
have their usual colors and you can pick them as any others.

### Copy, Cut and Paste

You can copy sketch geometry from one sketch to another sketch, or to
another place in the same sketch. Select points, curves and texts, then
use **Copy** (Ctrl+C) or **Cut** (Ctrl+X). Cut also deletes the
selection. Open the sketch that gets the geometry and use **Paste**
(Ctrl+V). The three commands, and Delete, are in the Edit menu and in the
context menu.

Paste shows the geometry at the pointer. The pointer holds the base
point, shown as a dot: the first point of the item that you selected
first. Click where the base point goes, or type X and Y in the boxes and
press Enter. Esc cancels the paste. The coordinates are the sketch's
own, so a sketch on another plane gets the same 2D coordinates. You can
paste into a design that is open in another MitCad window too. Undo
names the steps Cut and Paste. When you click with the base point on a
point or a curve (the snap marker shows it), the base point is held
there with a constraint, as a point you draw there would be: a circle
pasted with its center on a point is coincident with that point and
follows it.

The constraints and dimensions come with the geometry when they
reference only copied geometry or the sketch's origin and axes. The
others are left out, and MitCad says how many. A copy that is
dimensioned to the origin or an axis keeps those distances in the new
sketch too, so a click cannot move it away from them: in that direction
the preview stays where the copy was, and only the other value box is
shown. A copy that is dimensioned to the origin in both directions is
pasted at once where it was. A dimension keeps its expression
when the design has all the parameters that the expression uses.
Otherwise it gets the value. Projected geometry becomes ordinary sketch
geometry. Construction lines, center lines, splines, arcs, ellipses,
points and texts stay what they are.

A 3D sketch's geometry is copied and pasted between 3D sketches, and a 2D
sketch's copy can be pasted into a 3D sketch, but a 3D sketch's copy
cannot be pasted into a 2D sketch (see *Copy, Cut and Paste in a 3D
sketch* under [3D sketches](#3d-sketches)).

In a text box, Ctrl+C, Ctrl+X and Ctrl+V copy, cut and paste the text as
usual.

### Sketch blocks

A sketch block is sketch geometry that you save once, with a name, and
use many times: a hole pattern of a standard part, a profile that you
draw again and again, a symbol. Each use is an *instance* of the block.
An instance moves and turns as one piece, and when you change the block,
every instance changes with it, in every sketch of the design.

**Create Block** (Sketch › Create › Blocks, Sketch › Modify, or the
context menu of a selection): select the points and curves of the
block, start Create Block, type a name (or leave it empty for
Block1, Block2, …), and click the base point or type its X and Y and
press Enter. The base point is the point that you place the block by.
The selection becomes an instance of the new block at the same place;
its own constraints and dimensions go into the block. Projected
geometry, texts and airfoils cannot go into a block. An Equation Curve
becomes an ordinary spline without its formulas, in the block and in the
sketch: it keeps the shape it has, and a changed parameter no longer changes
it. The same goes for one that you draw while a block is open, when you
choose **Finish Block**.

Copies of a pattern that you select become plain curves of the block, and
the pattern no longer makes them. An offset that you select together with
its source keeps its distance in the block as a dimension; without its
source it is no longer linked to it. MitCad says so when this ends a
pattern or unlinks an offset.

**Insert Block** (Sketch › Create › Blocks): when the design has more
than one block, a list shows them, each with a small picture; choose
one. The block follows the pointer by its base point and snaps as the
drawing tools do. Click to place it, or type X and Y and press Enter.
Type an angle in **Rotate**, press **Space**, or right-click and choose
**Rotate 90°**, to turn it; Space and Rotate 90° turn it a quarter.

An instance has a base point and a base direction (a construction line
from its base point). Constrain and dimension them, or any of its points
and curves, with the other geometry of the sketch: a coincident of its
base point with a corner, a distance, an angle of its base direction. An
instance keeps the shape of its block, so you cannot trim or extend its
curves or dimension it inside; MitCad says so. When you point at an
instance, all of it is highlighted, and a click selects all of it.
Delete deletes the whole instance. Its curves make profiles as any
curves do.

**Edit Block** changes the block. From an instance (select it, then
Sketch › Modify › Blocks › Edit Block, or its context menu) the block opens in
place: its geometry is free, with the block's constraints and
dimensions, and what you draw now becomes part of the block. The rest of
the sketch is drawn faint while the block is open, and a line at the top
of the view, *Editing block* with the block's name, stays until you
finish or cancel. From the Browser's **Sketch Blocks** folder
(right-click a block, Edit Block, or double-click it) the block opens in a
sketch of its own, with its base point at the origin. Finish Block or
Finish Sketch there ends the edit. When something in the sketch cannot go
into the block, such as a text, MitCad says so and the sketch stays open:
delete it, and choose Finish Block again.

**Finish Block** keeps the change and every instance follows; **Cancel
Block** leaves the block as it was and removes what you drew while it was
open. An [Airfoil](#sketch-curve-tools) that the sketch had before stays,
with the values that it has now. Both are in Sketch › Modify › Blocks.
While a block is open in place, they are also buttons on the toolbar
beside Finish Sketch and Cancel Sketch, and in the context menu of the
sketch. A constraint of a sketch on a point or curve that the change
removed goes, and the sketch warns about it and shows where it was.
If you drew an [Airfoil](#sketch-curve-tools) while the block was open,
Finish Block refuses it and the block stays open: delete the airfoil, or
make it ordinary curves with **Convert to Unlinked Sketch Geometry**, and
choose Finish Block again.

You can start or end a curve of the open block on a point of the sketch
that is not in the block. Finish Block then gives the block a point of
its own at that place. Your other geometry keeps its point, and a
Coincident constraint holds the instance to it. Delete that constraint
if you want to move the instance away.

You can also change the rest of the sketch while a block is open in place.
**Finish Block** and **Cancel Block** both keep such a change to a curve
that the sketch had before: a line that you trimmed stays trimmed, and both
pieces of a line that you trimmed in its middle stay in the sketch and do
not go into the block. A fillet or chamfer between two such lines stays in
the sketch too. **Cancel Block** removes the curves, patterns and
texts that you added while the block was open.

You can also use Create Block while another block is open. When the
selection has a curve that the sketch had before, the new instance stays in
the sketch with all of its curves, after Finish Block and after Cancel
Block. When you drew all of the selection in the open block, the instance
becomes part of that block.

A pattern or an offset that you make while the block is open goes into the
block as plain curves with **Finish Block**, and you can no longer edit it
as a pattern or an offset. An offset of a curve of the block keeps its
distance there as a dimension, also when the curve uses a point outside the
block, such as a circle about the end of a line of the sketch. An offset of
a spline or an ellipse becomes plain curves without a dimension.

**Explode Block** (context menu of an instance, or Sketch › Modify ›
Blocks) makes an instance plain sketch geometry with its block's
constraints and dimensions. It no longer follows the block.

The Browser's **Sketch Blocks** folder lists the design's blocks; point
at one to see how many instances it has. Right-click a block to edit,
rename or delete it. A block that has instances cannot be deleted:
explode or delete its instances first.

**Symbols.** A *symbol* is a block kept in a library, so that you can use
it in other designs and in drawings too. MitCad has electrical and
pneumatic symbols, and you can make your own (refer to
[Symbol Library](libraries.md#symbol-library)).

- **Add Symbol** (Sketch › Create › Blocks) opens the libraries in a card.
  Choose a library or a group, or type in **Search Symbols**, and click a
  symbol: it follows the pointer by its base point and snaps as the
  drawing tools do. Click to place it, or type X and Y and press Enter;
  the next one is ready. Type an angle in **Rotate**, or press **Space**
  for a quarter turn. Esc ends.
- Press **Y** for the quick search: a small field at the pointer. Type a
  word of the symbol (*relay coil*, *check valve*), press Enter, and the
  symbol is on the pointer. Esc closes it. You can change the key in
  Keyboard Shortcuts.
- **Export as Symbol…** in the right-click menu of selected geometry saves
  it as a symbol. What you drew stays as it is.
- **Update from Library** in the right-click menu of a placed symbol gives
  it the form that its library has now, and every other one of it in the
  design's sketches. Without it a placed symbol never changes by itself.

A sketch block holds points and curves only. When a symbol has texts,
hatches or attributes, they are left out in a sketch, and the status bar
says so.

When you copy a whole instance and paste it in the same design, it stays
an instance of the same block. Pasted into another design, it brings its
block with it; when that design has a different block of the same name,
the pasted block gets a new name, such as Slot (2).

### Redefine Sketch Plane

**Redefine Sketch Plane** moves a sketch to another plane or planar
face. You can also move the sketch on its plane. Right-click the sketch
in the Browser or the Timeline, or a curve or profile of it in the view,
and select **Redefine Sketch Plane**. While you edit a sketch, the same
command is in the sketch's context menu, and it always moves the sketch
that you edit.

The panel has these inputs:

- **Sketch**: the sketch to move (not shown while you edit a sketch)
- **Plane**: an origin plane, a construction plane, a planar face, or a
  cylindrical or conical face ([Sketches on curved
  faces](#sketches-on-curved-faces)). It starts as **Same Plane**: the
  sketch stays on its plane until you select another one. A face of
  another component is linked, as with Create Sketch. On a cylindrical
  or conical face, the panel does not show Offset, Flip, Move and
  Angle: the sketch lies on the face.
- **Offset**: the distance along the plane's normal. **Flip** beside it
  turns the sketch over, to the other side of the plane.
- **Move X** and **Move Y**: the distances along the sketch's x and y
  axes on the plane
- **Angle**: the angle about the plane's normal, from the sketch's x
  axis towards its y axis
- **Face Center** (on a planar face) and **Origin**: where the sketch's
  origin is on the plane. Check **Face Center** to put it at the center
  of the face, or select a vertex, a circular edge (its center), a
  straight edge (its middle) or a construction point for **Origin**. The
  point is projected onto the plane. Empty, Origin shows **Plane Origin**:
  the plane's own origin. Move X, Move Y and Angle then act from the
  chosen origin. When you select another plane, choose its origin again.

The values can be expressions with parameters, for example `Gap * 2`.
The sketch keeps them as its own parameters. Thus you can change them
again later in this panel or in the parameters table.

The preview shows the sketch and the features built on it in their new
places. The sketch geometry keeps its own coordinates. Extrudes,
revolves, holes and other features on the sketch follow it. Linked
projections and intersections are made again from the new plane. When
they cannot follow, the sketch palette says so. OK makes one undo step.
While you edit a sketch, the change is undone with the sketch edit.

To turn over the sketch that you edit, click **Flip Sketch** in the
Sketch Palette, beside *Look At*. It does the same as **Flip** in this
panel, and the view turns to the sketch from its new side. This is useful
when a new sketch looks away from the body, for example on a plane at the
end of a bar: after the click you see the end of the bar behind the
sketch. The sketch stays on its plane, with its offset, move and angle.
Curves that you drew keep their sketch coordinates. Thus they are
mirrored in the design, and the features built on the sketch follow
them. A second click turns the sketch back. Each click is one undo step.
A sketch on a cylindrical or conical face cannot be turned over: the
button is dimmed.

On a new plane, the sketch opens upright, as a new sketch does. The
plane must be made before the sketch in the Timeline. If you select a
construction plane or a face of a later feature, the panel tells why it
cannot be used. To use such a plane, move the sketch after it in the
Timeline first.

### Copy and Paste a sketch

You can make a copy of a sketch and then move the copy to another plane.
Right-click a sketch in the Browser or the Timeline and select **Copy**,
or select the sketch there and press Ctrl+C (Cmd+C on macOS). Then do one
of these:

- Right-click a sketch and select **Paste**.
- Right-click the Browser row of the component that the original sketch is
  in and select **Paste**.
- Right-click empty space in the view and select **Paste**.
- Press Ctrl+V (Cmd+V on macOS).

The copy always goes into the component of the original sketch, also when
another component is active. To put it into another component, right-click
the copy and select **Move to Component…**. If you copy a body or a
component after the sketch, Paste pastes that instead. To copy bodies, see
[Ways to copy a body](modify-features.md#ways-to-copy-a-body).

The copy is a new sketch at the end of the Timeline (at the Timeline
marker), on the same plane or face as the original. It has the same
placement, geometry, constraints and dimensions. Its dimensions are its
own parameters. Thus, when you change the copy, move it with **Redefine
Sketch Plane** or delete it, the original sketch and the features made
from it do not change. Because the copy comes after the other features,
it can go on any plane or face that is in the design. One undo removes
the paste.

The copy uses the same faces and edges as the original, for example the
face that the sketch is on. If one of them is not there any more at the
end of the Timeline, the copy shows an error or a warning in the
Timeline. Use **Redefine Sketch Plane** or **Edit Sketch** to correct
it.

Only a planar sketch can be copied in this way. To copy geometry from
one sketch into another, use [Copy, Cut and Paste](#copy-cut-and-paste)
while you edit a sketch.

### Sketches on curved faces

A sketch can lie on the side of a cylinder or a cone. Click **Create
Sketch** and select the cylindrical or conical face, or select the face
first. The face's context menu also has **Create Sketch**.

The sketch lies on the face as if the face were unrolled flat:

- On a cylinder, x is the length around the face, at its radius, and y
  is the distance along its axis. A line along y is a straight line on
  the face. A line along x is a circle or an arc around the axis. A
  slanted line is a helix.
- On a cone, the sketch is the cone unrolled flat about its apex. A line
  through the apex is a straight line on the cone, and an arc about the
  apex is a circle around it.

Lengths and angles in the sketch are lengths and angles on the face. The
sketch's origin is where you clicked the face, at the face's lower end
along its axis. Its y axis runs along the axis, and its x axis runs to
the right as you look at the face from outside the material (from the
axis for the wall of a bore).

The view looks at the face where the sketch's origin is. All sketch
tools, snaps, constraints and dimensions work as on a plane. The view
draws the sketch's curves, profiles and dimensions on the face. The
layout grid is not shown on a curved face, but **Snap to grid** still
snaps to its spacing. The pointer takes
points where it is over the face. Where the pointer is not over the
face, the tools take no point. The edges of the face and of other faces
project into the sketch as they lie on the unrolled face.

Constraints take the face's own edges and corners, as on a plane. For
example, to anchor a sketch point to an end of the face, select the
point and the circle at that end of the face, then click **Coincident**.
You can also click **Coincident** first and pick the point and the edge.
The same works with the straight edges along the face, for other
constraints and for **Sketch Dimension**, which measures on the face.
The edge is projected into the sketch, linked, when the constraint is
added; one undo removes both. When the body changes, for example the
cylinder's radius or length, the point stays on the edge. Edges that do
not lie on the sketch's face cannot be used by constraints.

When the body changes, for example when the cylinder gets a new radius
or length, the sketch stays on the face, as a sketch on a planar face
does.

What you can do with such a sketch:

- **Extrude** raises its profiles out of the face, or sinks them into
  it, along the face's normals. A positive **Distance** raises them, a
  negative one or **Flip** sinks them, and every **Operation** works:
  for example a rectangle on a pipe's side cut 14 mm into the wall with
  **Distance** -14 mm and **Operation** **Cut**. Such profiles go one
  distance from the face, so while they are selected the panel sets
  **Direction** to **One Side**, **Extent** to **Distance** and **Start**
  to **Profile Plane**, and hides those rows, **Type**, **Wrap Onto** and
  **Profile Offset**. **Taper Angle** tilts the walls from the face's
  normals, as Emboss's does: a positive angle widens the profiles away
  from the face.
- **Emboss** without a face of its own raises or sinks the profiles on
  the sketch's face. **Along Axis**, **Around** and **Rotation** move
  them on the face from where the sketch puts them, as on a wrap.
- **Split Face** splits the face along the sketch's curves.
- **Sweep**, **Pipe** and other paths take its curves as curves on the
  face.

Features that need a plane, such as **Revolve**, **Loft** or **Hole**,
cannot use such a sketch. A 3D sketch cannot lie on a curved face.
**Redefine Sketch Plane** can move a sketch onto a cylindrical or
conical face, or back onto a plane.

A sketch can also lie on other faces that unroll flat, faces of a body
or of a surface:

- A face made of straight lines that all meet in one point, such as a
  Surface Loft from an arc to a point. It unrolls like a cone, but its
  section need not be a circle.
- A face made of parallel straight lines, such as a Surface Extrude of
  an open curve. It unrolls like a cylinder, but its section need not be
  a circle.

As on a cylinder, lengths and angles in the sketch are lengths and
angles on the face. The sketch's origin is in the middle of the face,
its y axis runs along the face's straight lines (away from the point
where they meet, or along the lines), and its x axis runs across them.
**Extrude**, **Emboss**, **Split Face**, **Sweep** and **Pipe** use such
a sketch as they use a sketch on a cylinder, and a **Taper Angle** tilts
the walls from the face's normals there too. Emboss's offsets work in
the unrolled face:

- **Along Axis** moves the profiles along the face's straight lines (the
  sketch's y direction).
- **Around** turns them as on the cylinder or cone that fits the face
  best along the straight line through the sketch's origin: on a face
  whose lines meet in one point, about that point; on a face of parallel
  lines, across them by the angle times that cylinder's radius. When the
  face is flat along that line there is nothing to turn about, and
  MitCad says so.
- **Rotation** turns them on the face about their middle.

A decal can lie on such a face too: it wraps onto it as a sketch's
curves do, with its X and Y in the same coordinates as a sketch on the
face.

A face that bends in two directions, such as a sphere's or a torus's,
cannot be unrolled flat, and a sketch cannot lie on it. Neither can a
face of straight lines that twists along them. MitCad says so in words
when you pick such a face.

### 3D sketches

A 3D sketch holds points, lines, arcs and splines in space: a route can
leave the plane it starts on, for example for a bent tube. Its frame
follows the plane or face it starts on, as a sketch does, but its points
have a third coordinate along the plane's normal.

**Create a 3D sketch.** While **Create Sketch** waits for a plane, the
command card shows **Sketch type** with **2D** and **3D**. **2D** is the
default. Click **3D**, then select an origin plane, a construction plane
or a planar face of the active component. The banner over the view says
**Create 3D Sketch** while you choose. **Create 3D Sketch** in the
command search starts the same command with **3D** chosen, also on a
plane that you selected first. A face of another component is not
linked into a 3D sketch: activate that component first.

**Start with the curve.** To draw a curve in space without making the
sketch first, open **3D Curves** in one of the two Curves menus: the Solid
tab's Create › Curves › **3D Curves**, or the Surface tab's Curves ›
**3D Curves**. It lists **Line**, **3-Point Arc**, **Center Point Arc**,
**Tangent Arc**, **Fit Point Spline** and **Control Point Spline**, the
tools of a 3D sketch.

1. Choose the curve. **Line** starts at once, without a plane or a face: its
   3D sketch takes the XY plane of the active component for its coordinates,
   also when something is selected, and you click its points anywhere on the
   model or in space.
2. The other curves need a plane. If you selected a plane or a planar face
   first, the 3D sketch opens on it at once; otherwise click one. The banner
   over the view names the curve while MitCad waits.
3. Click the curve's first point: the tool is already on, and the **3D
   Sketch** palette shows its fields and where the next point goes (see
   *Draw in a 3D sketch* below).
4. Draw on with this tool or any other tool of the sketch, and click
   **Finish Sketch**. The result is an ordinary 3D sketch: edit it again
   with a double-click, or use it as the path of a Pipe or a Sweep.

Esc while MitCad waits for the plane ends the command. Esc before you have
drawn anything leaves the tool and the empty sketch with it, and nothing is
added to the design.

**Edit a 3D sketch.** A 3D sketch opens as a sketch does: double-click
it in the Browser or the Timeline, or select **Edit Sketch** in its
context menu. Editing a sketch earlier in the Timeline rolls the
Timeline back to it until you finish. While you edit a 3D sketch:

- The banner over the view says **3D Sketch** and the sketch's name.
- The view shows the sketch's frame at its origin: X red, Y green and Z
  blue. The camera does not turn to the sketch plane. Orbit, pan and
  zoom work as usual, so that you can see the route from every side.
- The view shows the sketch's points and curves where they are in space.
  A curve from outside the sketch, such as a body edge or a curve of
  another sketch that its points follow, is drawn as reference geometry.
  A control point spline shows its control polygon, dashed. A fit point
  spline shows a tangent handle at an end that is free or held tangent.
- Points and curves that are fully determined are drawn darker, as in a
  2D sketch.
- A sketch turned from a 2D sketch shows one **In plane** badge beside
  each shape whose relations and dimensions it kept from it (above the
  shape, clear of a text in it and of the other badges), and a square
  around each point that stays on the sketch plane.
- Click a point or a curve to select it. The **3D Sketch** palette
  describes what you select, under its relation and dimension buttons
  and scrolled into sight: a point's coordinates in the sketch, a
  curve's points, whether it is determined, and the source of a
  reference curve. The same description shows beside the pointer when
  you hover over a point or a curve.
- The **3D Sketch** palette shows the degrees of freedom, or **Fully
  constrained**, how many points and curves are determined, the
  redundant relations, the linked references and those that failed, and
  why the sketch does not solve.
- **Delete** removes the selected points and curves. A point that a
  curve still uses is not removed: MitCad says which curve uses it.
- **Point**, **Line**, the three arcs and the two splines of the SKETCH
  tab draw in space (see *Draw in a 3D sketch* below), the circles, the
  ellipse, the rectangles, the polygons and **Text** draw on a plane of
  the sketch (see *Draw a shape on a plane* below), and **Sketch
  Fillet** rounds corners of lines (see *Round the corners of a route*
  below). **Trim**, **Extend**, **Break**, **Split at Point** and
  **Offset** change its curves (see *Trim, extend, break and offset in a
  3D sketch* below). **Copy**, **Cut** and **Paste** work between 3D sketches, and
  bring a 2D sketch's geometry into a 3D sketch (see *Copy, Cut and Paste
  in a 3D sketch* below). **Mirror** and the patterns copy the selection
  in space (see *Mirror and patterns in a 3D sketch* below), and
  **Move/Copy** moves or turns it there (see *Move/Copy in a 3D sketch*
  below). The other 2D sketch tools are disabled. Closed
  loops in the sketch plane are profiles, as in a 2D sketch (see
  *Profiles of a 3D sketch* below).
- Esc clears the selection. It does not leave the sketch: **Finish
  Sketch** does. Undo and Redo work as in a 2D sketch.

**See a 3D sketch from four sides.** While you edit a 3D sketch, View ›
**Multiple Viewports** divides the view into four viewports: **Top View
(XY Plane)**, **Front View (XZ Plane)**, **Right View (YZ Plane)** and
**Isometric View (3D Perspective)**. The first three are orthographic. They
look along the design's axes, also when the sketch lies on a turned plane.
You start with one view each time you open a 3D sketch.

- All four show the same sketch. Draw, select, snap and drag in any of
  them: what you have started, a dragged point and each finished edit show
  in the other viewports at once. The palette, the selection and Undo and
  Redo are one for all of them.
- The viewport under the pointer is the active one; its title has the
  accent color. A drag stays in the viewport where it began, also when the
  pointer crosses into another. **Next Viewport** in the View menu makes
  the next viewport active without the pointer; give it a key in Tools ›
  Keyboard Shortcuts.
- You can start a line in one viewport and end it in another. Two points
  that lie behind each other in one viewport are apart in another: snap to
  the one you want there.
- **Plane** and **Place** stay as you set them in every viewport. Front
  View looks along the XY plane, for example, so choose **ZX** to draw
  there. Until you do, the tool keeps the last place and tells you why.
- Orbit, pan, zoom, the standard views and the camera commands change the
  active viewport only. The title of a viewport that you turned says
  **Turned View**. The camera setting of your other views stays as it was.
  The orientation cube is in the active viewport when there is room for it;
  in small viewports it is hidden, so that it covers nothing you draw.
- Select **Multiple Viewports** again to go back to one view. The view that
  you had before comes back, also when you finish the sketch.

**Draw in a 3D sketch.** Select **Point**, **Line** (L), **3-Point
Arc**, **Center Point Arc**, **Tangent Arc**, **Fit Point Spline** or
**Control Point Spline** on the SKETCH tab. A mouse click in the view
cannot tell how far away a point is, so the tool places each point on a
temporary plane or along an axis, which the view shows:

- **Plane** chooses **XY**, **YZ** or **ZX** of the sketch. The plane goes
  through the anchor: the sketch's origin at first, then the last point
  that you placed. A dotted line drops from the next point to the plane,
  so that you can see how high it is.
- **Place** chooses **On Plane**, an axis **X**, **Y** or **Z** through
  the anchor, or **Normal**: the point keeps its place in the plane and
  moves along the plane's normal, up or down.
- When you look along the plane or the axis, the pointer cannot place a
  point well. The tool keeps the last place and tells you so. Choose
  another plane, type the values or turn the view. You can orbit, pan
  and zoom at any time; what you have started stays.
- **Rotate the plane** to draw at any angle. Three rings around the
  anchor, one for each of the plane's axes, are the rotation handles:
  drag a ring and the plane, its axes and its normal turn about that
  axis, in whole degrees; the palette's **Rotate** field of that axis
  shows the angle while you drag. Or type an angle in **Rotate X**,
  **Y** or **Z** and press Enter: the plane turns about its own axis by
  that much (a positive angle turns counter-clockwise, seen from the
  axis' tip). **XY**, **YZ** and **ZX**, the axes and **Normal** then
  mean the rotated plane's. **Reset** brings back the sketch's own XY
  plane at the anchor. The rotation only guides where you click: it is
  not saved, it does not change the sketch's own axes, and the next time
  you open the sketch the plane is the sketch's XY again. The typed
  **Delta X**, **Y** and **Z**, **Axis and Length** and **Keep Axis** go
  along the rotated plane's axes, and the shapes on a plane (circles,
  ellipses, rectangles, polygons and text, below) lie on the rotated
  plane: what you draw keeps those directions. **Keep Plane** keeps an
  arc in a plane of the sketch's own axes.
- **Show** **Plane** and **Handles** draw the plane and the rings, or
  hide them when they are in the way; the plane works the same.
- **Keys** change the plane and the place while you draw, without the
  palette. While a drawing tool other than **Sketch Fillet** is active
  and no field has the keyboard, **Tab** moves to the next plane, XY →
  YZ → ZX, **Shift+Tab** to the previous one, and **Up Arrow** switches
  between **On Plane** and **Normal** (from an axis it goes to
  **Normal**). The hint line and the tooltips of the Plane and Place
  buttons name the keys. When a field has the keyboard, Tab and Shift+Tab
  move between the fields as usual. Without such a tool, Up turns the
  view as it always does. The keys are **Next Placement Plane**, **Previous Placement Plane** and
  **Placement Along Normal** under **3D Sketch Tool** in Tools › Keyboard
  Shortcuts, where you can change them.

A point snaps to what is under the pointer, and a badge names it:
**Point** (a point of the sketch: the curves share it), **Origin**,
**Linked Point** (a vertex or an edge end of a body, or a point of another
sketch, also in another component), **Center** of an arc, **Midpoint** of
an edge or a curve, **On Curve**, **On Edge** and **On Face** (a face of a
body under the pointer, also in another component). A linked point keeps
its own height and follows its source when the source changes. Points
win over places on curves, those win over the axes of the plane, and a
face comes last: aim at a face away from its edges to put the point on
it.

A point **On Face** lies on the face and can still slide on it: give it
two more values (two offsets, a length and an axis) to fix where. Flat,
cylindrical, conical, spherical and toroidal faces are followed exactly;
other curved faces too, through the face itself. When the face moves (you
change its feature or an earlier one), the point follows; if the face is
lost, the sketch shows the reference in red and keeps its definition
until you replace or detach it.

Type values in the palette instead of clicking. When the fields appear
(a Line's once its start is placed), the palette scrolls them into sight
if the card is too short to show them where they are. A field that you
leave empty shows the measured value in gray; a value that you type
becomes a dimension that drives the geometry, also a typed 0:

- **Offsets**: **Delta X**, **Delta Y** and **Delta Z** from the start of
  the segment. The coordinates that you do not type stay free.
- **Axis and Length** (Line): an axis, its sense (+ or -) and the length.
- **Start Extension** and **End Extension** (Line): see *Run a line on past
  its points* below.
- **Radius** and **Arc Length** (Center Point Arc and Tangent Arc).
- **Normal** (Center Point Arc): the arc lies square to the active
  plane's normal. Click **Pick**, then a line, a straight edge, an axis
  or a planar face: the arc's normal takes the line's direction or the
  face's normal. **Plane** goes back to the active plane. The picked
  direction is taken once; it does not follow the line or the face later.
- **Keep Axis** keeps a line along the axis that you place it on. **Keep
  Plane** keeps an arc in the active plane. **Construction** makes
  construction geometry.
- **Construction (X) on curves you select**: with no drawing tool
  running, select curves of the 3D sketch and press X (or choose
  **Construction** in the menu or the context menu): they become
  construction curves, dashed and orange, as one undo step, or ordinary
  curves again when all of them already are. Construction curves are no
  part of a Sweep's or a Pipe's path unless you pick them. *Keep
  selection* (Preferences › Sketch, **Keep the selection after a
  constraint**) decides whether they stay selected. With nothing
  selected, or while a drawing tool runs, X sets whether new geometry is
  construction geometry, and the status line says which.

Tab moves from field to field while a field has the keyboard (otherwise
it changes the plane, see **Keys** above). Enter commits the segment,
arc, point or spline. When the values contradict a snap, or a value is wrong, the
palette says why in red and nothing is made.

A line or an arc is made when you place its last point; the points
before it are only shown, so that Esc leaves nothing behind. Each line,
arc, spline or point is one undo step, with its dimensions and
relations. A line continues from its end: click the next end, or
double-click to stop. **Tangent Arc** starts at the end of a line, an
arc or a spline that you click. When the sketch has none yet, click the
start and the end of a line first: the arc continues that line. A spline
is made when you press Enter or double-click; a click on the first point
of a fit point spline closes it.

**Run a line on past its points.** A line between two places on the model
can start before the first and end after the second, for example for a rod
or a cut that has to come out on both sides:

1. Start **Line** and click the first point.
2. Type **Start Extension** and **End Extension** in the palette: how far
   the line runs on past the first and the second point. Both start at zero
   and cannot be negative. Press Enter to go back to the view.
3. Click the second point. The preview shows the whole line before you do.

The result is one line. The two points that you clicked stay on it and
follow what they snapped to, each at its own height, and the line follows
them. A length or an offset that you type is measured between the two
points, without the extensions. Each extension is an **Extension** dimension
in the palette's list: change it there later, also to 0. A line with an
extension ends the chain, so the next click starts a new line.

**Keep a line on one face.** Turn on **Limit to Face** in the palette of
**Line** and click the face. MitCad then makes a line only when all of it
lies on that face, with its extensions and also across holes and notches.
Otherwise the palette says what does not fit, and the point that you placed
stays: click another end, or shorten the extensions. Turn the box off to
draw freely again. MitCad checks this while you draw; the line is not tied to
the face afterwards, apart from points that snapped to it.

Esc goes back one step at a time: first the value in a field, then the
points that are not made yet, then the tool. Esc does not remove what
was made: Undo does. The hint under the tool's name in the 3D Sketch
Palette says what the next Esc does: with a line's chain going, Esc
ends the chain and the tool waits for a new start; the next Esc leaves
the tool, and clicks select the sketch's geometry again.

**Round the corners of a route.** **Sketch Fillet** on the SKETCH tab
rounds the corner where two lines meet with an arc, the bend of a tube:

- Type the **Radius** in the palette, then click a corner: it is rounded
  at once. Click the next corner to round it with the same radius.
- Without a typed radius, click a corner, then move the pointer into the
  corner: the arc follows it, and the **Radius** field shows its radius.
  Click to take it. You can also press on the corner and drag.
- To round a corner of construction lines, or one where more lines meet,
  click the two lines one after the other.

Both lines end where the arc touches them; they keep their names, their
direction and their other relations. The arc is tangent to both lines
and has a radius dimension: change it later in the palette's list, and
the arc follows. The corner point stays where the two lines would meet,
with its dimensions, so a typed length still measures to the corner.
Each corner is one undo step. MitCad refuses a radius that is too large
for one of the lines, and two lines that do not meet or that are in
line, and says why. A pipe or a sweep along the route goes through the
arcs. Esc first takes back the typed value, then the corner you
clicked, then ends the tool.

**Trim, extend, break and offset in a 3D sketch.** The SKETCH tab's
**Trim** (T), **Extend**, **Break**, **Split at Point** and **Offset** (O)
work on the lines, arcs, circles, ellipses and splines of a 3D sketch.
Before you click, the view shows what the click does. Each click or drag is
one undo step.

- **Trim** removes the piece under the pointer, shown in red, up to the
  nearest curves that cross it, or points on it. Drag across several pieces
  to remove them together. Curves cross only where they really meet in
  space, not where they only seem to cross in the view. A curve that nothing
  crosses is removed whole.
- **Extend** lengthens the end you click near. A line goes on straight, an
  arc along its circle, and a spline straight on from its end. **Extend To**
  in the palette chooses where: **Next Curve** is the next curve it meets.
  With **Plane or Face**, click the end, then a construction plane, a face
  or another sketch. The end then stays on that plane or face when it moves.
- **Break** splits a curve where the curves around your click cross it, and
  **Split at Point** where you click. All the pieces stay.
- **Offset** copies a chain of curves that lies in one plane, in that plane.
  Click the chain, move the pointer to the side you want and click, or type
  the **Distance** and press Enter. **Corners** makes the outer corners
  sharp or round. Turn **Chain Selection** off to copy only the curve you
  click. MitCad refuses curves that do not lie in one plane: for a curve on
  a face use **Offset Curve**. The copy does not follow its source.

A pipe, loft or boundary surface that uses a trimmed, extended or broken
curve goes on working with it. Relations and dimensions of a removed piece
go with it. Esc drops what you have picked, then ends the tool.

**Draw a shape on a plane.** In a 3D sketch the SKETCH tab's **Center
Diameter Circle** (C), **2-Point Circle**, **3-Point Circle**,
**Ellipse**, **2-Point Rectangle** (R), **Center Rectangle**, **3-Point
Rectangle**, **Circumscribed Polygon**, **Inscribed Polygon**, **Edge
Polygon** and **Text** draw as they do in a 2D sketch, on the plane you
choose in the palette (**XY**, **YZ** or **ZX**, rotated as you rotated
the plane):

- The first click (or the first point typed as Delta X, Y and Z from the
  anchor) places the shape's first point as any point of the sketch: it
  snaps to the sketch's points, the origin, vertices and edges. The shape
  lies in the chosen plane through that point; its other clicks stay in
  it.
- Type the sizes as in a 2D sketch: **Radius**, **Diameter**, **Major
  Radius** and **Minor Radius**, **Width** and **Height** (Tab moves
  between them), **Sides** of a polygon, the **Text** and its **Text
  Height**. A typed size becomes a dimension you can change later in the
  palette's list; a size you only click stays free.
- The shape gets the relations a 2D sketch gives it, in its own plane: a
  rectangle's sides stay along the plane's axes (or square to each other
  for a 3-Point Rectangle), a polygon's corners stay on its construction
  circle with equal sides, and its points stay in one plane (**Plane-Bound**
  in the palette's list). A circle and an ellipse stay in their plane; an
  ellipse's minor radius is solved like any size, so a point you put on
  it or a dimension changes it.
- A text starts where you click; drag to draw its frame instead. Type the
  text and press Enter.
- Each shape is one undo step. Esc first takes back a typed value, then
  the points you clicked, then ends the tool.

**Edit a 3D sketch.** With no drawing tool active, the **3D Sketch**
palette edits what you select:

- **Align lines along**, under Dimensions, right above what is
  selected: select lines (or arcs and circles whose normal is free),
  then click **X**, **Y** or
  **Z**. The **Sketch axes** row keeps them along the sketch's own axes,
  the ones the sketch's origin shows in the view. When the sketch is on a
  tilted or turned plane, a **Design axes** row keeps them along the
  design's X, Y or Z instead; when the two are the same, the one row says
  **Sketch and design axes**. While the pointer is over one of these
  buttons, the view draws a dashed guide in that axis' color through each
  selected line, named **Sketch X** or **Design X**, so you see which
  way the line would turn before you click. The relation keeps its frame:
  the list names it ("along the sketch's Y axis", "along the design's Z
  axis"). The SKETCH tab's **Horizontal/Vertical** is a 2D sketch's
  relation; in a 3D sketch it stays disabled and its tooltip points
  here.
- **Relations**: select points and curves, then click **Coincident**,
  **Point on Curve**, **Midpoint**, **Tangent**, **Equal**, **Fix**,
  **Unfix**, **On Sketch Plane**,
  **Release from Plane**, **Release Plane** or **Detach**. A button that
  does not fit the selection is disabled; its tooltip says what to
  select. Coincident, Tangent, Equal, Fix, Midpoint and Sketch Dimension
  of the SKETCH tab work on the selection too.
- **3D relations**: **Parallel** and **Perpendicular** take two lines, or
  a line and an arc or circle (its normal), anywhere in space: the lines
  need not meet. **Angle** holds the same two at the angle they have now;
  type another angle in its field. **Symmetric** mirrors two points
  across a plane: click it, then click a planar face, a construction
  plane or another sketch, or choose **XY**, **YZ** or **ZX** in the
  palette for a plane of the sketch itself. **On Plane** keeps points on
  such a plane. **Concentric** gives two arcs or circles one center and
  parallel planes, **Same Center** only the center. **Curvature** makes a
  spline continue a line, an arc or another spline smoothly at their
  shared end, its curvature included.
- **Dimensions**: **Length** of a line (its direction stays free),
  **Delta X**, **Delta Y** and **Delta Z** between two points or along a
  line, **Radius**, **Diameter**, **Arc Length**, **Spline Length**,
  **Angle** between two lines (in degrees) and **Tangent Magnitude** at a
  spline's start or end (select the spline and the end point; the end
  must be free or tangent). Each dimension's name and value are shown in
  the view beside what it measures, in the document's unit, as the list
  has them ("Length 1: 30.00 mm"); a driven one's value is in brackets
  and in the driven dimensions' color. The labels follow the geometry when you turn the view and
  change with the value; removing the dimension removes its label.
- **Relations and dimensions** lists them all. Type a value, an
  expression or a parameter's name in a dimension's field and press
  Enter. **Driven** makes a dimension only measure; **Remove** removes
  the relation or the dimension. A driven dimension's value is a
  parameter too (its name, like `d4`, is in the Parameters list), which
  the sketch's other dimensions may use: `d4 / 2` keeps a length half of
  what `d4` measures. A dimension that would change what it uses is
  refused.
- **Linked references** lists what the sketch follows: a vertex, an edge,
  a face, another sketch's point or curve, also in another component.
  **Replace** then a click on another source of the same kind points the
  reference there; **Detach** frees its points, which stay where they
  are. To attach a point, select it, click **Attach** and click the
  source: a vertex, an edge, a face, another sketch's point or curve, an
  Intersection Curve or the origin. If a
  source is lost (you deleted the edge), the reference turns red and the
  sketch keeps its definition until you replace or detach it.
- **Delete** of a point that curves still use asks first: the palette
  names those curves and **Delete with Dependents** deletes them all.

**Drag** a point, a curve or a spline's tangent handle to move it. Choose
the plane (**XY**, **YZ**, **ZX**) or the axis (**X**, **Y**, **Z**) it
moves on under **Drag on**. The relations and dimensions hold: when they
stop it short of the pointer, a dashed line shows how far. Releasing the
mouse button makes the change, one Undo step; Esc during the drag
cancels it. A spline's tangent handle sets the direction and the length
of the spline's end tangent.

**Copy, Cut and Paste in a 3D sketch.** Select points and curves, then
use **Copy** (Ctrl+C) or **Cut** (Ctrl+X) as in a 2D sketch (see [Copy,
Cut and Paste](#copy-cut-and-paste)); Cut also deletes the selection, one
undo step. Open the 3D sketch that gets the geometry and use **Paste**
(Ctrl+V): the geometry is pasted at once, one undo step, and stays
selected.

- A 3D sketch's copy goes where it was: the same coordinates and height
  in the sketch, also in a sketch on another plane.
- A 2D sketch's copy lies on the plane that the drawing tools chose last,
  **XY**, **YZ** or **ZX** of the sketch (a rotation of the plane does not
  apply), with its base point at the anchor. Its arcs, circles, ellipses
  and texts stay on that plane, and its constraints and dimensions hold
  in it.
- The relations and dimensions come with the geometry when they name only
  copied geometry. The others are left out, and MitCad says how many.
  Linked references (attached points, points on faces, reference curves)
  stay linked to the same sources when the sketch can use them. A source
  that it cannot use, such as a feature after the sketch in the Timeline,
  is left out with what used it, and MitCad says how many.
- A 3D sketch's copy cannot be pasted into a 2D sketch: MitCad says so
  and pastes nothing.

**Mirror and patterns in a 3D sketch.** **Mirror**, **Rectangular
Pattern** and **Circular Pattern** in the SKETCH tab's Patterns menu copy
points, lines, arcs, circles and splines of the 3D sketch in space. Select
the geometry first or pick it in the panel's **Objects**. The copies show
in the view while you change the panel, and **OK** keeps them as one
undo step. **Cancel** leaves the sketch as it was.

- **Mirror** copies across the **Mirror Plane**: an origin or
  construction plane, or a planar face. With none picked, **Sketch Plane**
  chooses the sketch's own **YZ**, **ZX** or **XY** plane.
- **Rectangular Pattern** copies along up to three directions. Each
  **Direction** is an axis, a straight edge or another sketch's line;
  with none picked, **Sketch Axis** chooses the sketch's X, Y or Z axis.
  Each direction has a **Quantity** (the original included; 1 makes no
  copies along it), a **Spacing** or an **Extent** (first copy to last),
  **Symmetric** (copies on both sides, an odd quantity) and **Flip**.
- **Circular Pattern** copies around an **Axis** (an axis, a straight or
  circular edge, another sketch's line or a cylindrical face; with none,
  the sketch's Z axis or the one chosen) with a **Quantity**, a **Total
  Angle**, **Symmetric** and **Flip**. **Quantity 2** above 1 turns the
  copies again about **Axis 2**, with **Total Angle 2** and **Symmetric
  2**.

The copies are points and curves of the sketch: you can dimension, relate
and use them as any others. They stay bound to their originals, so they
follow when you move or change an original, or a plane, edge or axis
that the pattern uses. A mirrored arc runs the other way round, and the
points that the originals share are shared in each copy too. Delete an
original and its copies go with it; delete a copy and the others stay.
The pattern does not make a deleted copy again, also when you edit it.
The pattern's distances and angles are parameters of the sketch, which
other values can use by name. A curve of the same 3D sketch cannot be
the plane, direction or axis: MitCad says so. Ellipses and elliptical
arcs are not copied.

To change a mirror or pattern, right-click one of its copies or
originals and choose **Edit Pattern**. The panel opens with the
pattern's plane, directions or axes, quantities, spacings and angles.
The copies follow your changes in the view. **OK** keeps them as one
undo step, and **Cancel** leaves the pattern as it was. **Reorient
Design** turns a 3D sketch with the design, and its patterns' copies stay
with their originals.

**Move/Copy in a 3D sketch.** **Move/Copy** (Modify, **M**) moves, turns
or copies points, lines, arcs, circles and splines of the 3D sketch in
space. Select the geometry first or pick it in the panel's **Objects**.
The view shows where it goes while you change the panel. **OK** keeps it
as one undo step, and **Cancel** leaves the sketch as it was. Move Type
has three choices:

- **Translate** moves by **X Distance**, **Y Distance** and **Z
  Distance** along the sketch's axes.
- **Rotate** turns by **Angle** around an **Axis**: an axis, a straight
  or circular edge, or a straight sketch line, also one of this 3D sketch
  that you do not turn. With no axis picked, **Sketch Axis** chooses the
  sketch's X, Y or Z axis.
- **Point to Point** moves from the **Origin Point** to the **Target
  Point**. The pointer snaps as it does when you draw in the 3D sketch.

A move keeps the relations, and relations between the moved geometry turn
with it. When a fixed point, a link, **On Sketch Plane** or a relation to
geometry that stays holds a point back, the panel says how far short the
move stops and what holds it. To turn geometry out of the sketch plane,
use **Release from Plane** first if On Sketch Plane keeps it there.
**Create Copy** leaves the originals where they are and gives the copy the
relations between the copied geometry, but not their dimensions. Ellipses,
elliptical arcs, texts and linked reference curves are not moved this way.

**Finish Sketch** ends the edit and leaves the view as you had it in the
3D sketch, also for a sketch that was a 2D sketch when you opened it. A
new 3D sketch that you leave empty is removed, as an empty 2D sketch is.
The Browser lists 3D sketches in the Sketches folder, with their eye and
their degrees of freedom.

**Turn a 2D sketch into a 3D sketch.** Start a sketch on a face as usual,
then check **3D Sketch** in the Sketch Palette: the sketch becomes a 3D
sketch in place, and you can go on drawing to points, edges and sketches
on other planes and in other components. **Convert to 3D Sketch** in the
Browser's or the timeline's menu of a 2D sketch opens it and does the
same. Finish or Escape the active tool first: the box is disabled while a
tool has input pending.

- The sketch keeps its name, its place in the timeline, its plane and its
  axes, and every point, curve, text, constraint and dimension with its
  value or expression. Its points stay in the sketch plane, so a fully
  constrained sketch stays fully constrained.
- Block instances, conics and equation curves that follow parameters or
  formulas, and splines that Convert to Curve keeps linked become plain
  curves in the shape they have now. A message tells you when the sketch
  had any; Undo brings them back.
- Its constraints and dimensions keep their 2D meaning: they work on the
  sketch seen along its normal, and the view marks each shape that has
  them with one **In plane** badge beside it.
  A dimension from the midpoint of a line or an arc, such as a slot's
  center or its overall length, keeps its value and stays driving or
  driven: it now measures from a point that a Midpoint relation holds at
  that midpoint. The sketch gets one such point for each curve, unless a
  point is already held there with Midpoint. When you turn the sketch back
  into 2D, these points stay, held at the midpoints.
  Relations and dimensions you add afterwards are 3D ones. To lift a point
  out of the plane, select it and click **Release from Plane** (points
  joined to it go with it); **Release Plane** frees an arc's or circle's
  plane.
- Circles, arcs, ellipses and texts stay in planes parallel to the sketch
  plane. A center line becomes a construction line.
- Linked projections keep following their sources. A Pipe or Sweep
  that runs along the sketch's curves keeps its path.
- A sketch on a face can put its points on that face with **Attach**:
  released from the plane, such a point stays on the face and follows it.
- An Extrude, a Revolve or a Sweep that uses the sketch's profiles keeps
  them: the closed loops of a 3D sketch in its sketch plane are profiles,
  as a 2D sketch's are. Patterns, offsets, the sketch's place on its
  plane, texts that follow text parameters, inactive constraints and
  dimensions, and projections of faces, sections and chains of edges all
  come along and keep working in the sketch plane.

**Turn a 3D sketch back into 2D.** While all of a 3D sketch lies in its
sketch plane, uncheck **3D Sketch** in the 3D Sketch Palette, or choose
**Convert to 2D Sketch** in the Browser's or the timeline's menu of the 3D
sketch: it becomes a 2D sketch in place, with every point, curve,
constraint and dimension. Pipes, sweeps, lofts, path patterns and
construction planes and points along its curves keep running the same
way along them. When something lies out of the plane, the box
is disabled and its tooltip names it; release or move it back first. It
is disabled too while a drawing tool runs: Escape the tool first.
The copies of a mirror or pattern stay where they are in the 2D sketch,
no longer bound to their originals; MitCad says so.
**Undo** takes either conversion back.

**Profiles of a 3D sketch.** Closed loops that a 3D sketch draws in its
sketch plane are profiles: **Extrude**, **Revolve** and the other profile
features take them as they take a 2D sketch's, and the 3D Sketch Palette
says how many there are.

A closed loop that lies flat in any other plane, such as a triangle that
leans up from the sketch plane, is a profile too in **Extrude**,
**Revolve**, **Sweep** and **Loft**. While **Profiles** takes your clicks,
such loops are filled in the view: click inside the loop.

- The solid uses the loop where it is, with its holes: Extrude goes at
  right angles to the loop, not to the sketch plane, and **Thin Extrude**
  builds the wall along its boundary.
- In Loft, each loop you click is a section of its own, in the order of
  your clicks, also when several loops belong to one 3D sketch.
- The commands never choose such a loop by themselves. Where areas lie one
  behind the other, the pointer finds the nearest one; hold the mouse
  button still to choose from a list.
- In Extrude, Revolve and Sweep, profiles selected together lie in one
  plane.
- **Profile Offset**, **Taper Edges** and **Wrap Onto** do not work with a
  loop out of the sketch plane, and the loop's sketch has to be in the
  active component.

The loop must close and be flat. Curves that leave a gap, that wind out of
one plane, or that need a construction or reference curve to close are no
profile. An open or bent route of curves is a path instead, as described
next.

**Pipe and Sweep along a 3D sketch.** A route of lines, arcs and splines
in a 3D sketch is a path for **Pipe** and **Sweep** (its Path and Guide
Rail) in the same component:

- With **Chain Selection** checked (the default), one click on any curve
  of the route takes the whole route: every curve joined to it end to
  end. The view draws the joined curves in the Path row's color beside
  the one you clicked, so you see the whole path the feature follows.
  Uncheck it and click the curves you want for a part of the route.
  A click on the 3D sketch's row in the Browser, or on its entry in the
  timeline, takes its route whole when the sketch has one route.
- A path that crosses or touches itself, or passes closer to itself than
  the profile or the pipe's section is wide, is refused in words, and the
  place is shown when you point at the message. For example, a spline
  drawn through the corners of lines that run between its ends: with
  Chain Selection the lines join the spline into a closed loop that
  touches itself at those corners, and the panel says that Chain Selection
  took the joined curves. Turn it off to sweep along the spline alone.
- The Path row lists the route as the feature will run along it, the
  curves in order and the points where it starts and ends, for example
  `c3, c11, c5 (p1 to p8)`. The route runs through the first curve you
  clicked, along the way that curve was drawn. **Reverse** (Pipe) runs it
  from its other end; Sweep has **Flip**.
- Curves join only where they share a point, or where their ends are made
  coincident. Ends that only lie close to each other do not join, and
  curves that cross do not meet there. When the clicked curves are not one
  route, the Path row says **Not one path** and the panel says why: where
  the route branches, which curve does not join the others, or that a
  closed curve was clicked with others.
- Closed routes are paths too: one click on a curve of a closed loop
  takes the whole loop, listed for example `c3, c5, c6 (closed, from p1)`,
  and a circle, an ellipse or a closed spline is a closed path by itself
  (`c11 (closed)`). A reference curve (geometry from outside the sketch)
  is not taken: the status bar says why when you click one. Construction
  curves are left out of a route unless you click them.
- Round a whole closed route that does not lie in one plane (a crown, a
  wavy ring), a Pipe with a **Square** or **Triangular** section keeps
  its angle to the axis the loop winds round: two of the square's faces
  face towards and away from that axis all the way round, the other two
  face along it as the route climbs and falls, every section is
  still at right angles to the route, and the sides meet themselves where
  the loop closes, hollow or not. This needs a route that is smooth where
  it closes and never runs nearly along that axis; a **Circular** section
  closes round any closed route. As anywhere, the section must fit inside
  the route's tightest bends.
- Draw the bends of a tube with arcs or the 3D sketch's **Fillet**: tangent
  joins give a smooth pipe. At a sharp corner, Pipe's **Corners** choose a
  mitered or a rounded joint; no bend is added for you.
- The profiles of a Sweep come from a 2D sketch, or from a 3D sketch's
  closed flat loops (see *Profiles of a 3D sketch* above).
- The other inputs that take a path take a 3D sketch's route the same
  way, by clicks in the view or its row in the Browser: a Loft's
  **Centerline** and **Rails**, **Pattern on Path**, **Plane Along Path**,
  **Plane Normal to Path at Point** and **Point Along Path**. A line of a
  3D sketch is an axis or a line wherever one is asked for (a construction
  axis through it, a plane at an angle to it, the axis of a revolve or a
  circular pattern), an arc or a circle gives the axis through its center,
  and a point of a 3D sketch is a point. **Intersection Curve** takes a 3D
  sketch's curves too, swept along the normal of its sketch plane. All of
  them follow the 3D sketch's edits.
- **Rib**, **Web**, **Thin Extrude** along curves and the curves of
  **Surface Extrude**, **Surface Revolve** and **Surface Sweep** grow from
  their sketch's plane. They take a 3D sketch's curves that lie in its
  sketch plane, as they take a 2D sketch's, and follow the 3D sketch's
  edits. A click on a curve that leaves the sketch plane is not taken,
  and the status bar says why; if a curve leaves the plane after an edit,
  the feature fails and names the sketch. Surface Sweep's **Path** takes
  a 3D sketch's route as Sweep's does.
- Edit the 3D sketch and the pipe or sweep follows: a new dimension value,
  a moved point, a changed body that the route is attached to. When the
  route no longer makes one path (you deleted a curve's joint, or added a
  branch), the Pipe or Sweep fails with the reason and the sketch stays
  editable. Editing the Pipe shows its route as you picked it; the 3D
  sketch stays shown while a pipe uses it.
