This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Build tab

The **Build** tab is beside Solid. It builds frames of aluminum slot
profiles with their connectors, panels and Linear Component components. Select a component
and click where it goes. Its length, joints, miters and connectors follow
from the clicks.

The result is ordinary design content. Each placed item is a component
of its own. It has its occurrence, its features and its joint on the
timeline. You can edit it with the Solid tab's commands, for example a
hole sketched on a profile, or a cut. MitCad saves it in the design and
opens it again as it was.

A placed part is named after its designation, for example *Profile 30x30
B8 L=1000*; a second one of the same length is *Profile 30x30 B8 L=1000
(1)*. While the name is this automatic one, it follows the part: when its
length changes (typed, bound to a face that moves, along an edge whose
offsets change, or a formula whose parameter changes) or you choose
another row, the name takes the new designation in the same step. One
Undo takes back both. A name you give the part stays as you gave it.
Renaming a part does not change its length; change the length with
Length or Derived Component.

The components come from MitCad's component library. To get the library, add it
and fetch it in Tools › Libraries, or use Update in Insert from Library.
Each component lists its supplier and part number. A component placed once stays in
the design. Thus you need no library to place more of it.

You do not need to activate a component first. The Build tab puts its components into
the active component when it can hold components. If it cannot, the Build tab
puts them into the nearest component above it that can. In a new design
that is Component1 itself. Component1 is active and holds components.
The panel shows where (*Adds to: Component1*).

### Profile

**Profile** (Place group) places one profile. At first the panel shows only
the **Component**, its **Length** and its **Direction**. The Length is the
profile's stock length, or 500 mm. The Component is a tile. It shows the
selected profile's picture, its name, and its supplier and part number.

To select a profile by its picture, click the **Component** tile. When the
tile has the keyboard, Enter or Space also opens it. The
[component picker](libraries.md#component-picker) opens. In the picker you can:

- Search by name, size, system, slots, supplier or part number
- Narrow the list to one system (`B8 30` is B-type slot 8 on a 30 mm
  grid)
- Find your favorites first
- Find the profiles this design already uses in *In this design*

The picker opens with the system of the profile you selected last. Click
a picture. MitCad selects that profile, and the preview shows it at
once. The view stays yours to click in. The picker closes with the
command unless you pin it. A pinned picker stays open. It shows the components
of the next Build command that selects one (Panel, Linear Component,
Connector). Panel and Linear Component have the same tile.

To use a section of your own, such as an angle with unequal legs, draw
it in a sketch. Close its outline, then turn on **Custom Sketch
Profile**, right below the Component. No library is needed. Click the
closed region in the view: it fills **Section**. A region with holes
keeps them, so a tube's section stays hollow. While Custom Sketch
Profile is on, the Component stays in the panel but is off: one source
at a time. The Length starts at 1000 mm.

The section is centered on the profile's axis: the middle of the
region's bounding box is on the axis. The sketch's own x and y
directions are the profile's, so Rotate 0 is the section as you drew
it. Offset, Rotate, Flip and the other controls work as for a library
profile. **Method** stays: By clicks, or Along sketch lines with the
same section on each line.

The profiles keep following the sketch. Change the region, for example a
leg's length, and every profile of that section changes. Their lengths,
places and ends stay. Profiles along sketch lines keep meeting at their
corners: a miter's outer corners, a butt and a profile that ends at
another one's side follow the new size, in the same step. Edit a
profile's Length, Placement or Ends as for any profile. The Cut List lists each section apart, even at the same
length. It gives no mass and no supplier: the sketch has no material. An
open outline has no region to click. If you delete the sketch or open
the region's outline, its profiles show an error until you undo it or
select a section again.

The first profile goes on a plane or a face. The view says *Click a
plane or a face, or press Enter*. Or press Enter to place it at the
origin.

- On a face, one click places it there. On a flat face it snaps to the
  middle of the face, and its sides line up with the face's longest
  straight edge. **Direction** becomes **Face normal**: the profile runs
  out of the face, square to it. On the bottom face of a machine's leg,
  it runs down and continues the leg. The preview shows where it goes
  before you place it.
- On a plane, two clicks: the first one selects the plane. Click the
  icon of one of the origin's planes or of a construction plane, or its
  row in the Browser (**XY**, **XZ** or **YZ** in the Origin folder).
  Then the preview follows the mouse on that plane, wherever the mouse
  is in the view. The next click places the profile there. Thus the
  first profile can go anywhere on the plane, for example in the middle
  of a table whose corner is at the origin. Before that click, Enter
  places it at the plane's origin, and Esc deselects the plane. Other
  planes and faces take no click until then.

On a plane or a face, **Offset** moves the profile off it, square to
it. A positive offset goes to the side the face faces, a negative one
into it. A standing profile then starts that far from the face, and a
lying one is lifted off it. **Rotate** turns the profile about its own
axis, at any angle. On a flat face it stays centered, its sides turned
from the face's longest edge. The preview shows both. Enter at the
origin has neither. Later, **Placement** (Modify) changes both.

A profile on a plane or a face goes with it. Edit a construction
plane's distance or turn the plane, and the profile moves and turns
with the plane. Change the height of the body whose face it is on, and
the profile moves with the face. A face that gets wider or longer does
not move a profile placed on it. In a design saved with an earlier
version, the profile stays where it is until you change its Offset,
Rotate or Flip in **Placement** once. From then on it goes with the
plane or the face.

The view shows the origin's planes when the eye of the Origin folder is
on; else use the Origin folder's rows in the Browser.
The X, Y and Z buttons select the axis it runs along (Z: standing), and
the -X, -Y and -Z buttons the other way along it (-Z: hanging down from
the plane or face). Face normal is there while a face is picked. Drag
the handle at its free end, or type a length. The length also shows in a
box at the cursor.

The next profiles go on a profile you click. Only the profiles' faces
highlight. The planes are hidden until you close the panel. Until that
click the panel only says what to click next. This is a hint, not an
error, and **Place** stays off until the click.

On a side: a click near an end, on a profile's side, puts the new
profile along that slot. In one profile width of an end, it sits flush
with that end. Near the middle or a grid point of the profile system, it
snaps there, and the preview marks the snap. The new profile never sticks
out past an end. Snaps keep a size on the screen. Thus they also work in
a zoomed-out view.

The click fills **Offset** and **From** (End A, End B, Middle or Middle
of Gap):

- Flush with End B is From End B, Offset 0
- On the middle is From Middle, Offset 0
- On the middle of a gap is From Middle of Gap, Offset 0
- Elsewhere it is the nearer end and the distance from it

A gap is the free stretch of the side between the profiles that touch it,
or between one of them and an end of the side. The crossbar of a corner
counts too: the gap starts at its face, not at the end of the side it
covers. A profile that does not touch the side does not count.

The preview marks the middle of each gap. For example, on a frame side
with a cross member in the middle, click near the middle of either half.
The new cross member goes in the middle of that half. It stays there when
the middle member moves or the side gets longer. When you delete one of
the profiles around it, the profile stays where it is. It is then bound to
the nearer end of the side.

A design from an older version opens with its profiles where they were.
There a profile in a gap beside a corner can be off its middle. Select
**Placement**, click the profile, type 0 in **Offset** and click **OK**: the
profile moves to the middle of the gap.

The new profile also snaps in line with the other profiles of the
frame: a post beside the profile you click, a member above or below it,
one crossing it or one on another member. Near such a profile's line,
its center lines up with that profile's center. Near one of its faces,
its face comes flush with that face. The preview marks these snaps with
the profile's name, such as "in line with Profile 3" or "flush with
Profile 3". The click fills **Offset** and **From** as elsewhere: the
nearer end and the distance from it. Type an offset to place it
elsewhere.

Across a side with two or more slots, such as the long side of a
30x60, where you click across the side decides how the new profile
stands. Click near the side's center line, between the slots: the new
profile stands centered on the side. Two profiles of the same section
then have flush side faces, and their center planes line up. Click near
a slot: the new profile stands on that slot. The preview says which
("centered on the side" or "on a slot"), next to the snap along the
side, such as "flush B". The snaps along the side work the same either
way. A centered profile stays centered when the profile it is on
becomes longer or gets another section size. Only a profile stands
centered; a slider, a nut or a bracket goes in a slot.

The profile stays bound to that place. When the profile it is on becomes
longer, one flush with End B stays flush with End B. One on the middle
stays on the middle. When you type an offset, MitCad moves the profile
from the same reference. From End A the reference is its near face. From
End B it is its far face, and from the middle or the middle of a gap it
is its center. When you
change **From**, the profile stays where it is, and the panel shows its
offset from the new reference. A new click replaces both.

**Tilt** leans the profile along the profile it stands on. A positive
value leans it towards that profile's End B, a negative value towards
End A. The limit is 80 degrees. 0 stands square. MitCad cuts its foot to
lie on the side. An automatic length ends flush on the face it meets.

On an end: a click on a profile's end face puts the new profile on that
end. The click decides the direction. In the middle of the end face, the
new profile continues straight on. Near an edge, it turns towards that
edge (a corner), in the profile's own axes. With the mouse over an end
face, the preview shows which before you click. MitCad marks the face's
zones (*straight*, *turn +X*, …). **Direction** changes it afterwards.
The options are Straight, or one of the four sides. When the profile
turns, its side is named by the axis it runs along (+X, -Y, …).

A corner lies in the profile's plane with its outer faces flush. By
default (Miter *Auto (none)*) the new profile sits on the end face. Its
end is flush with the outer side, and both ends are square. With Miter
*Shared*, MitCad cuts both profiles on the bisector, and their outer
corners meet. The corner's **Offset** moves the new profile's end from
that outer side towards the turn. A shared miter meets only at 0. Thus at
any other offset, Shared is not offered. **Miter** can also cut only the
existing profile or only the new one.

**Rotate** turns the profile about its axis in 90 degree steps. **Flip**
puts its other end first.

**Placement** has five buttons. They show once there is a profile to go
on:

- *Automatic*: where the click is (the default)
- *On a profile's side*
- *On a profile's end*
- *On a plane*: to place a profile as the first one again
- *Parallel*: along a profile, long faces in contact

**Parallel** places a profile along another one, for a reinforcement or
a stacked frame member. Their length axes are parallel, and a long face
of the new profile rests on the side you click. Click the top side to
place it on top, the bottom side to hang it below, or a side face to
place it beside. It rests on the side's outer plane, across the slot
opening. The side you click stays highlighted, and the preview shows the
new profile before you click **Place**.

- **Across** centers the new profile on the side (the default). On a side
  with two or more slots, *On the slot nearest the click* puts the new
  profile's center on that slot instead.
- **Rotate** turns the new profile about its length in 90 degree steps.
  The face that then faces the side rests on it. A 20x40 profile rests on
  its 40 mm face at 0°, and on its 20 mm face at 90°.
- **Length** is *Match target* by default: the new profile is as long as
  the profile it lies along, and stays so when that profile changes
  length. *Typed length* takes the length you type, or drag the handle at
  the free end.
- **From** (End A, End B or Middle) and **Offset** place it along the
  profile. End A and 0 are the default: with a matched length both ends
  are flush. A longer profile may stick out past the ends. For example, a
  600 mm profile on a 400 mm crossmember from End A at 0 is flush with
  End A and sticks out 200 mm past End B.

The new profile stays attached to the one it lies on. It moves and turns
with it. A matched length follows its length, and a profile placed from
End B or the Middle keeps that place when it gets longer. Afterwards,
**Placement** (Modify) changes its Offset, From, Across and Rotate, and
**Length** switches between *Match target* and a typed length.

**Connection**, below the placement, joins the profile to the profile it
meets, with the parts and the holes of a real connector. The row shows when
you place a profile on another profile's side or end. It is *None* at first:
the profiles are not joined.

1. Click a profile's side where the new profile goes.
2. Click the **Connection** tile. The component picker opens with the ways
   of joining that your component libraries have for these two profiles, and
   *None*. It lists only the ones that fit there. When none fits, the picker
   and the tile say so. When MitCad cannot read a library, they say why.
3. Click a picture. The preview shows the connector, its screws and the
   outlines of the holes in both profiles.
4. Click **Place**. The profile, the connector, its screws and the holes are
   one undo step.

- When the profile's other end meets a profile too, such as a crossbar
  between two posts, **Both Ends** shows. It is on: both ends get the
  connection. Turn it off to join only the end you clicked.
- **Flip Connection** shows for a connector in a hole across the profile. It
  puts the hole on the other side. When two core bores lie in line with the
  hole, each gets its own hole from the side nearer to it, and Flip Connection
  changes nothing.
- **Delivered Mounted** shows for a connector that the supplier also sells
  mounted in the profile. The Cut List then gives the supplier's code for
  it, and the connector is not ordered a second time.
- If the place does not take the connection, the panel says why. **Place**
  still places the profile, without it.
- The panel warns when a hex key cannot get to a screw, when two connections'
  screws or holes meet inside a profile, and when a screw's head does not fit
  in the slot. Rest the pointer on the warning to see the place.

MitCad remembers the connection you chose for these slot systems and offers
it again for the next profile. The holes belong to the connection. They
follow when you move, turn or lengthen a profile, and they go when you remove
the connection. To join profiles that are placed already, or to change how
they are joined, use [Connector](#connect).

Many profiles have a core bore that is already as wide as the drill for the
screw's thread. MitCad then drills nothing. It puts the thread on the bore's
own wall, as deep as the connection needs, and the bore keeps its diameter.
The timeline shows a Thread instead of a Hole. The Cut List names the thread
in the same way for both.

**Along sketch lines** makes a whole frame from a sketch. Draw the
frame's lines in a sketch (a planar sketch or a 3D sketch). In Profile,
set **Method** to *Along sketch lines*. Then click the sketch lines, or
select the sketch in the Browser for all its lines. Turn on **Chain** to
add the lines joined to the ones you click, end to end. Each straight
line gets one profile of the selected component, cut to the line's
length. **Place** places them all as one step.

- Each profile follows its line. When you move a line or change its
  length in the sketch, its profile moves and changes length with it.
- The sketch can be in another component, for example one that holds only
  the layout. The profiles go into the component the panel names after
  *Adds to* and follow the sketch where you clicked it, also when you move
  the sketch's component. Pick all the lines of one step in the same
  component.
- **Align** sets how the section sits on the line: centered (the
  default), on top of the sketch's plane or under it, or with a corner
  on the line. **Rotate** turns each profile about its line in 90
  degree steps. **Flip** runs each one from the line's other end.
- You can also choose **Align** in the view. The preview shows seven
  points on the section of the first profile: its middle, the middles of
  its top and bottom sides, and its corners. Click the point to put on the
  line. All the profiles move to match, and the list shows the same
  choice. The larger blue point is the chosen one. Rest the pointer on a
  point to see its name. When points lie behind one another, a click takes
  the nearest one. To choose another, press and hold the mouse button,
  then click its name in the list.
- **Corners** sets how the profiles meet where two lines meet at their
  ends (an L). Its buttons:
  - *Miter* (the default): both profiles get a shared miter, and their
    outer corners meet.
  - *Butt*: the profile of the line you picked first runs on to the
    outer corner, and the other one stops square at its side. Lines that
    Chain adds come after the ones you picked, in the order of the chain.
    The preview marks the profile that runs through at each corner.
  - *Square*: every end stays where its line ends.

  Where a line ends on another line (a T), the profile on it stops at
  the other profile's side, unless you choose *Square*. Where three or
  more lines meet at one point, the profile of the line you picked first
  runs on to the outer corner, and the others stop at its side. Two of
  them that would still overlap stay square, and MitCad says so.

  The preview shows each profile as **Place** will make it: its miters,
  the profile that runs through at a butt, and a T's profile stopping at
  the other one's side, with the lengths in the panel to match.
- **Include Existing Profiles** makes Corners join the new profiles to the
  ones you placed earlier on the same sketch. Use it to build a frame in
  parts, for example a rail first and then its uprights with another
  alignment, one at a time or several at once. It is off at first, because
  a shared miter also cuts the existing profile.
  - With *Butt*, the existing profile runs through and the new one stops at
    its side. A new profile that ends on an existing one's side stops there,
    and the existing one stays as it is.
  - The preview shows the existing profiles that change as they will be. The
    panel lists them with their new lengths, apart from the new profiles.
  - An existing profile stays as it is when its end already has a joint, when
    you moved or cut that end yourself, when several profiles meet there,
    when its center line passes beside the new one's, or when the corner
    would make it longer or shorter than its component is made. The panel
    says why. Hold the pointer over the reason to highlight the profiles it
    is about in the view. To change a joint that is there, use **Ends**
    (below).
  - A rail that has its longest length already cannot run on to an outer
    corner past its end. Give the profile at that end an **Align** that
    keeps it within the rail's length, and the two join.
  - Lines that already have a profile get no second one when you select the
    whole sketch or use Chain.
  - When the sketch is in a component placed more than once, only profiles
    placed along the same one of its places are joined.
  - The sketch hides each time you place profiles on it. To click more
    of its lines, turn on its eye in the Browser. You can do this while
    Profile is open.
  - The new profiles are a frame of their own, and the existing ones stay in
    theirs. One undo takes back both the new profiles and the change to the
    existing ones.
- MitCad keeps each corner's treatment with the corner. When you move a
  line in the sketch, the ends at its corners follow it, and a miter's
  cuts turn with the corner, so the two profiles still meet on its
  bisector. When you give a profile another size, the profiles that end
  at its side stop at its new side, in the same step. When you delete a
  profile, the ends that met it become square, in the same step. Change a
  corner's treatment afterwards with **Ends** (below). To end a profile
  at a face instead, use **Length** with *To a face you pick*.
- Construction lines are left out when you select a whole sketch.
  MitCad places profiles along straight lines only: a selection with an
  arc, a circle or a spline is refused, and the panel says why.
- **Connection** joins the profiles at every joint of the frame where one's
  end meets another's side. A joint that cannot take it, for example one
  with a mitered end, is named in a warning.
- The sketch hides once profiles use its lines. To keep it in view while
  you place more, set **Hide a sketch when a feature uses it** in
  **Preferences › Sketch** to **None** before you place them. A sketch
  that is shown then stays shown, also after you close the panel, until
  you hide it with its eye in the Browser.

The profiles you place along sketch lines in one step are one frame,
named *Frame 1*, *Frame 2*, and so on. The Browser shows the frame as
one component with its profiles in it, and the timeline shows the
frame's features as one folded group named after it. Open the group
with its arrow, or with **Expand Group** in its menu, to see each
profile's features. The cut list groups the profiles by frame.

To give every profile of a frame another size, or to make them of
another component (a square tube for a rectangular one), use **Profile
Frame** (Modify). Select one of the frame's profiles, or choose **Edit
Frame** in the menu of the frame's group in the timeline. Choose the
**Component** (click it to open the component picker) and its **Size**.
The preview shows the profiles as they will be. **Change** changes all of
them in one step. Each profile stays on its line, with its alignment,
turn and corners: a miter still meets at the outer corner, and a
profile that ends at another one's side stops at its new side. A
component that no profile uses any more is removed from the design. To
change one profile only, edit it on its own (**Row** in its Derived
Component panel). Profiles placed along sketch lines in an earlier
version of MitCad stay as they were, each one on its own.

To give the frame a section you drew, turn on **Custom Sketch Profile**,
right below the Component, and click a closed region of a sketch. It
fills **Section**, as in Profile. The Component is then off, and the
panel shows no Size. A frame that has such a section opens with Custom
Sketch Profile on and its region in Section. To change it, click
Section, then another region. You can draw the new section after the
frame: MitCad moves its sketch to before the frame in the timeline. It
cannot do that for a sketch that needs a body made or changed after the
frame, and says so. To make the profiles of a library component instead,
turn Custom Sketch Profile off and choose the Component.

Profile Frame's **Corners** buttons are Profile's: *Miter*, *Butt* and
*Square*. The pressed one is how the frame's corners are now. Choose
another one to treat every corner of the frame again, as Profile would
place it, with or without another size. The preview shows the new cut
ends, and **Change** makes them in one step. When you changed some
corners one by one with **Ends**, no button is pressed, and those
corners stay as they are until you choose one. **Cancel** leaves the
frame as it was. A corner that cannot be made as chosen (two profiles
that would still overlap where three or more ends meet, or two that do
not meet in a corner) is left square, and the panel says so in a
warning before you press **Change**, and the status bar again after it,
as Profile does when it places them. A corner with a profile of another frame
is not the frame's own: it stays as it is, and you change it with **Ends**.

**Connection** shows how the frame's joints are joined, and *Different
connections* when they are not all joined the same way. Click it to choose
another one for all the joints, or *None* to take the connections away with
their holes. The connections change with the frame in one step. A joint that
cannot take the connection is named in a warning. It stays without one.

To delete a whole frame, choose **Delete Frame** in the menu of its
group in the timeline, or select the group in the timeline or the
frame's component in the Browser and press Delete. Its profiles, their corners and features,
the group and the frame's component go in one step, and the sketch
stays. **Undo** brings the whole frame back. Deleting one profile
leaves the rest of the frame. The Build tab's
[Delete](#delete-components-and-build-operations) takes the frame as one
operation too.

The profile's length runs to the profile in its way and stays bound to
it. When that profile moves, the length follows. The preview highlights
that profile's face. It shows the length at the free end and in a box at
the cursor. The **Length** buttons select one of these:

- To the face it meets
- To its center
- Through it
- A typed length
- To a face you pick, plus an offset

**Tab** steps through the first three. The last one ends the profile at a
face that is not in its way, for example the top of another upright
beside it. Pick that face (or a plane, or a profile's end) in **To
Face**. The profile ends where its axis meets the face's plane, plus the
**Face Offset** (a negative offset ends it short). Uprights on bases of
different heights can thus end level with the first one's top. The length
stays bound: when the first upright gets longer or moves, the others
follow. This mode is also there for the first profile on a plane or a
face. MitCad refuses a face whose plane runs along the profile, or that
is behind the profile's start. When you type a length in the box
at the cursor or in the panel, the length becomes a plain number. When
you drag its handle, the length also becomes a plain number. **Place**
(Enter) places the profile, and the panel stays open for the next one.
After **Place**, nothing is previewed until your next click. When you
place **On a plane** again, the next profile waits for a click on a
plane or a face. It does not show at the origin on top of the profile
placed there. **Close** (Esc) ends the command and keeps what you
placed.

### Panel and Linear Component

**Panel** fills a frame or puts a sheet on a face. Click the inner face
of a frame's profile. The panel fills the frame in its slots, sized to
the frame. A sheet sold in fixed widths keeps its width. It says when it
does not fit. Click an outer face. The panel goes on the face, held by
clamps. On a timber member's face, Panel puts a sheet on that face. A
generic panel takes any thickness.

**Linear Component** places these components:

- Rails, cut to length, with their hole pitch kept from End A
- Carriages. A carriage on its rail slides along it: drag it, or use
  Animate Joint. It stops where it is flush with the rail's ends. To let
  it travel less, type **Min** and **Max**, measured from the rail's end
  A. Leave them empty for the rail's ends; they then follow the rail's
  length
- Slot-mounted carriage mounts
- Bearings. A bearing on its shaft slides along it as a carriage does
  along its rail, within **Min** and **Max** measured from the shaft's
  End A (empty: flush with the shaft's ends)
- Motor plates

### Gear Drive

**Gear Drive** places gears that turn together. Choose the **Type**:

- **Planetary**: a sun, planets round it and a ring outside them, the
  planets on a carrier. Type the sun's teeth, the planets' teeth and how
  many planets. The ring's teeth follow. **Fixed** says which part stays
  still: the ring, the sun or the carrier
- **Gear Train**: gears in a row. Type their teeth in order, such as *20,
  40, 30*. With **Compound Stages** the teeth go in pairs: the driven
  gear of one stage and the driving gear of the next share a shaft
- **Rack and Pinion**: a pinion with a rack below it. The rack has as
  many teeth as the pinion unless you type **Rack Teeth**
- **Bevel Pair**: two bevel gears at the **Shaft Angle**
- **Worm Drive**: a worm turning a wheel at right angles. Type the
  worm's **Starts** and the **Wheel Teeth**. The worm turns as many
  times as the wheel has teeth per start for one turn of the wheel.
  **Lead Angle** and **Worm Length** can stay empty. **Left-handed**
  makes the worm and the wheel left-handed. The face width is the
  wheel's
- **Crown Drive**: a pinion on a crown gear, their shafts at right
  angles. Type the **Pinion Teeth** and the **Crown Teeth**. The crown
  gear needs more teeth than the pinion. The pinion turns as many times
  as the crown gear has teeth per tooth of its own for one turn of the
  crown gear. The face width is how far the crown gear's teeth reach
  along its radius. The teeth narrow outwards, so the panel says how
  long they can be at most

Type the **Module** and the **Face Width**. Under **Profile** you can
choose the pressure angle, helical teeth and a backlash. The panel sets
the helix hands so that every mesh works. **Bores** are empty by
default. A planet bore also puts pins on the carrier.

Click **Place On** and pick where the drive goes. Pick a shaft's round
face or edge, and the first gear turns about the shaft's axis. Pick a
plane or a face, and type the distances. **More** turns the drive about
its axis or moves it along it.

The panel shows the ratios. A planetary set shows its ring's teeth and
the ratio with each part fixed. A gear train shows its total ratio and
which way the last gear turns. When the gears cannot fit, the panel says
why, for example when the planets cannot be spaced evenly or touch each
other. The preview shows the whole drive. **OK** makes it in one step.

The drive is a component of its own. Each gear and the carrier is a
component in it, on a joint, with motion links between the gears. Drive
one joint, or use **Animate Joint**, and the whole drive turns with its
teeth in mesh. Check **Contact Set** to stop a motion where teeth would
touch.

Check **Housing** to put the drive in a closed casing. The casing stays
clear of every gear and has a bore at each shaft. **Wall Thickness**
and **Clearance** can stay empty. A rack's casing is open at both ends,
so the rack can slide through.

The **Cut List** and the **Bill of Materials** list each gear and the
housing with the drive it belongs to, in the **Gear Drive** column.

To change a drive, select one of its gears and click **Gear Drive**.
The panel opens with the drive's values. Change them and click **OK**.
The drive changes where it is. Its gears, joints and links stay the
same parts, so a hole or a sketch on a gear follows the change. Parts
the change leaves out are deleted, unless something else uses them.
A drive you have turned stays turned: each joint keeps its value, and
the gears linked to it follow the new ratios. When the part you drove
is now fixed or left out, the driven end of the drive stays where it
was and the driving end turns to match it.

### Mount Component

**Mount Component** (Place group, after Gear Drive) puts any component
on a profile or on any other flat face of a solid body: a bracket, a
motor, a plate, or a model that you inserted with Insert › Component from
Web. MitCad cuts the component's holes into what it goes on and can put
screws in them. The result is an ordinary assembly. You can also edit it
with the assembly tools.

1. Click the component to mount. To bring one in first, click one of the
   **Source** buttons: **From Library…** opens the component browser of
   Insert from Library and inserts the part you choose as a copy, which
   becomes the Component. **From Web…** closes the panel and opens
   Component from Web. When your download comes in, Mount Component opens
   again with it. A component brought in this way stands in the middle of
   the view, without its planes and points. While a component has no mount
   setup, everything else is hidden until you have picked its face and
   holes, and a message tells you so. Then your profiles come back.
2. The first time, give the component its **mount setup**: click the
   component's own flat face to mount it by (**Mount Face**). To make that
   easy, the view turns to the component's largest flat face, seen at an
   angle, and zooms until the component fills most of the free view. A
   component without a flat face, such as a round shaft, is seen at an angle
   to its length. If the face you want is on another side, orbit to it as
   usual. When you have clicked the face, the view goes back to exactly
   where it was, and also when you cancel. MitCad picks the
   holes of the most common size on that face for you (**Mount Holes**).
   To choose others, click a hole, its rim or its wall: MitCad then picks
   every hole of that size. A slot (an oblong hole) is one hole at its
   center: click any of its edges. The component keeps its setup as mount
   frames, which stay hidden, so you set it up once. Publish to Library
   writes them with the component. A library part that has its mount face
   and holes already, such as the foot and the flange for ISO 15552
   cylinders, needs no setup: it lies on the face that has the holes. A
   component that turns, such as the library's **Butt hinge**, is mounted by
   one of its leaves and the holes in it.
3. Click a long side of a profile, or a flat face of any other body
   (**Place On**). The component goes there by the click, and the view
   numbers its holes. Shift+click mounts at once.
4. Set where it goes. For a flat face, see **On a flat face** below. On a
   profile's side, set where it goes along the profile: **From** End A, End B or the
   Middle, and the **Offset** from there. The view marks the profile's
   two ends *End A* and *End B*. Your click on the side sets
   From to the end nearest the click. The Offset stays 0 unless you type
   one. **Across**
   moves it across the side from its middle. **Rotate** turns it in quarter turns. **Flip** turns it end
   for end along the profile.
5. Choose what is made at each hole with the **Hole**
   buttons (hold the pointer over a button to see its name):
   - **Drill**: a hole of the screw's ISO 273 clearance. A component hole
     of 5.5 mm is for M5 and gets a 5.5 mm hole.
   - **Tapped**: a thread of that size. Its bore is the thread's minor
     diameter, as the Hole command cuts it.
   - **Slot nut**: no hole, a slot nut in the slot under the hole. With
     Screws, MitCad takes the slot nut of the profile's system in the
     screw's size from your component libraries, as connectors do. When
     none is there, the panel says so and the holes get the screws alone.
   - **Rivet nut**: for a profile without a slot under the holes, such as
     a square or rectangular tube. MitCad drills the rivet nut's mounting
     hole through the profile's first wall (7 mm for M5), measures the
     wall under the hole, and sets a blind rivet nut whose grip holds that
     wall in each hole. The size comes from the component's hole (5.5 mm
     is M5). Choose its **Head** (a flat head or a thin reduced head) and
     its **Material** (steel or aluminum). The component lies on the rivet
     nuts' heads. A wall that no rivet nut of that size grips (thinner or
     thicker than its grips) is refused with the wall's thickness and the
     walls the rivet nut grips; choose another size, or a drilled or
     tapped hole. The panel offers Rivet nut only when no slot lies under
     the holes.
   - **None**: nothing.
   - **Auto** (the default): nothing where a matching hole is there
     already, a slot nut where the hole lies over a slot, else a drilled
     hole.

   The **Depth** buttons choose the first wall, the whole body, or a
   distance. A solid block is one wall: First wall goes through it. A rivet nut's hole always goes through the first wall. In a
   tube, the first wall is the near wall only.

   **Size** is Auto by default: the size whose clearance hole the
   component's hole is (a 13.5 mm hole is M12). Choose a size, M3 to M24,
   for a smaller or larger thread: the holes and the screws then have that
   size. Without screws it sizes the holes alone.
6. Optionally turn on **Screws**. The rows for the screws then appear:
   **Screw**, **Washer**, **Nut** and **Screw Length**. While Screws is off
   they are hidden and the mount gets no screws; turn it on again and they
   have the values they had. Under **Screw**, choose socket head ISO 4762, hexagon head ISO
   4017 or countersunk ISO 10642, or a screw from your component
   libraries. Click **…** beside Screw to choose one in the component
   picker, by its picture. MitCad takes a library screw in its size and
   length when the library has them as rows (such as M5x16). Choose a
   **Washer** under each head and a **Nut** behind a drilled hole. MitCad chooses the length: the
   component's thickness at the hole, the washer, and the thread's
   engagement (1.5 times the diameter in a tapped hole, the nut's height in
   a slot nut, the profile's wall and the nut behind a drilled hole, the
   rivet nut's head and body in a rivet nut), then the next standard
   length up. A bracket 4 mm thick on M5 rivet nuts in a 2 mm wall gets
   M5 screws 20 mm long. A screw in a tapped tube wall ends at least 1 mm
   short of the tube's far wall. A **Screw Length** that you type wins.
7. **Mount** mounts it and closes the panel. The points that the
   holes stand on are hidden. MitCad puts the screws in after
   the component is mounted. If it cannot put them in, the component
   stays mounted and the status bar says why the screws were left out.
   To mount the same component again, **Shift+click Mount**: the panel
   stays open with the same settings, and your next click on a side or a
   face mounts the next one.

**On a flat face.** The component goes on any flat face of a solid body: a
plate, a block, an imported STEP part, a part of a subassembly.

- **Where it goes.** The two distances go from two edges of the face
  (**Reference 1** and **Reference 2**, first the two nearest your click)
  to the middle of the component's mount holes. Type **Distance 1** and
  **Distance 2** in the panel or in the view, or drag their arrows. Click
  another straight edge of the face to measure from it. Click near the
  middle of the face and the component goes into the middle, and stays
  there when the face changes its size. On a round face the distances go
  from its center. **Angle** turns the component; 0 lines it up with the
  face's longest straight edge.
- **On holes that are there.** When the face has holes that all of the
  component's mount holes fit, a click near them puts the component on
  them. No new holes are cut, and the screws go into the holes that are
  there. A threaded hole takes a screw of its thread. The panel names each
  hole, for example *Hole 1: existing hole, M5 thread*. When the component
  fits in several places, choose one in **Position**. When only some of
  the holes are there, MitCad drills the others. Choose Drill, Tapped or
  Rivet nut yourself to cut new holes there anyway. When you move the
  holes, the component moves with them.
- **What does not fit.** The component may reach over the edge of the
  face. A mount hole may not: when one lies past the edge or over an
  opening, **Mount** is not available and the panel says why. Rest the
  pointer on the message to see the hole. With Hole **None** it is only a
  warning.
- **Linked components.** The holes belong to your assembly, and the linked
  file does not change. The panel says *Machined in this assembly; its own
  design stays as it is.*
- **Components placed more than once.** Choose in **Holes In** whether
  **This Occurrence Only** (the default) or **All Occurrences** get the
  holes. You can change this when you edit the mount.
- The component follows the face when the face moves, and its holes follow
  with it.

**Edit a mount later.** Double-click any hole that the mount cut into
the profile, the joint that places the component (in the Timeline or the
Browser), or the mounted component itself in the view. Mount Component
opens with the mount's settings: the side, From, Offset, Across, Rotate,
Flip, Hole, Depth, Size and the screws, or on a flat face its references,
distances and angle. Change what you want and
click **Mount**: MitCad mounts the component again in one step that one
Undo takes back. The holes keep their places in the timeline, and screws
that you turn off are taken out. Click another side of a profile, or
another flat face, to move the component there.

**Copy a mount to another profile.** Open the mount as for an edit and
**Shift+click Mount**. The mount stays as it is, also when you had
changed values in the panel, and the panel goes on as a new mount of the
same component: it asks for **Place On** and keeps Offset, Across,
Rotate, Flip, Angle, the hole settings and the screws as the panel shows
them. Click a side of another profile, another side of the same one, or a
flat face: the view shows the copy there beside the original. From, or the
distances on a flat face, are set by your click as for any new mount.
**Mount** makes the copy and closes the panel;
Shift+click Mount makes it and asks for the next side. A set made with
Count and Spacing is copied whole, with its count, spacing and screws.
Until you mount the copy nothing changes, and Cancel leaves the design as
it was. A shaft mounted in a hole has no such copy: there Shift+click
Mount does what Mount does.

**The mount in the Timeline.** The Timeline shows a mount as one cell,
*Mount Bracket* with Mount Component's icon, where its joint is (one row
in the History list): it stands for the joint, the points, the holes and
the screws' parts and joints, and also holds the component's mount setup
and, when the mount made a copy (Shift+Mount), the copy's own features;
none of them have cells of their own. Click it to edit the mount. Rest
the pointer on it and a list above it shows what the mount contains: the
joint, the points, the holes, the component with its mount setup and a
copy's features, and the fasteners. Each row starts with the color of its
component, as the Timeline shows it, so you can tell what is in the
profile from what is in the mounted component. The pointer on a row
marks that item in the view. Click
the component's row to edit the mount. Click a row of the mount setup or
of a copy's features to edit that feature; the mount stays as it is.
Click any other row to edit that item on its own: MitCad warns you first, every time, because the mount
then becomes separate features that Mount Component no longer edits.
**Continue** opens the item's own panel; OK keeps your edit, and one
Undo takes back both the edit and the separation. Cancel in the panel
leaves the mount as it was. **Delete** on the cell (right-click it, or
select it and press Delete) removes the mount: its joint, points, holes
and screws go, the profile loses the holes, and the component stays where
it is, no longer mounted, with its mount setup (a copy with its own
features too), which show in the Timeline again. One Undo brings the
mount back.

**Several mounts in one cell.** What you mount in one go is one cell in
the Timeline and one row in the History list, *Mount Bracket × 5*: the
copies of Count, the copies of a pattern or a mirror with the mount they
copy, and everything you mount from one panel with Shift+click on Mount.
Rest the pointer on the cell, and the view marks all its components and
the list above it names them (*Bracket:1*, *Bracket:2* and so on). Point
at one to mark only that one. Click its arrow to see its joint, points,
holes and fasteners in the list, and click the component's row to edit
that mount.

- **Click the cell.** For a Count set, Mount Component opens on the whole
  set. Copies of a pattern and mounts made with Shift+click each have
  their own settings, so the click shows each mount's cell instead. Click
  the one you want to edit.
- **The arrow before the cell** shows each mount's cell under a band.
  Click the arrow again, or the band, to fold them. In the History list,
  the row's arrow opens the list of components, and each component's
  arrow opens what its mount contains.
- **Take Out of Set** makes one mount a mount of its own: its place,
  holes and fasteners stay as they are, and Mount Component edits it
  alone. If the mount was between the first and the last of a Count set,
  the others are no longer evenly spaced. MitCad tells you first: they
  stay in one cell, but each then has its own place instead of Count and
  Spacing.
- **Separate into Features** turns the mount into separate features that
  you edit one by one; Mount Component no longer edits them. On the cell
  it does this to all its mounts. MitCad asks first, because only Undo
  puts them together again.
- **Delete** on the cell removes all its mounts, and on one mount's row or
  cell only that one. The components stay where they are. The Build tab's
  [Delete](#delete-components-and-build-operations) removes mounts together
  with other things.

Take Out of Set, Separate into Features and Delete are in the right-click
menus of the cell and of each mount's row. The first two are also in the
menu of a mounted component in the Browser and in the view. Each is one
step that one Undo takes back. Designs from an earlier MitCad show their
Count sets and patterns as one cell too; mounts made there with
Shift+click keep a cell each.

The holes follow the component. Move it with Build's Placement, by
editing the mount, or by dragging it, and its holes move along. A step
that you add later in the timeline (a new joint, a Move) is not seen by
the holes: they stay where the component was before that step. The
Browser then shows the component's row in the warning color, says why in
its tooltip, and its right-click menu offers **Bring the Holes Along**,
which moves the holes after that step in one click. The mount's cell in
the Timeline shows the same warning, and its right-click menu offers
Bring the Holes Along too. On a cell of several mounts it brings the
holes of all of them along that need it.

**Several along the side.** Mount Component's **Count** is how many to
mount along the same side, this one first, and **Spacing** the distance
from one to the next, away from the end that From names (from End B
they go towards End A). On a flat face the copies go along Reference 1.
The view shows every copy where it goes, and the
panel says how many copies follow. When a copy's hole lies past an end
of the profile, the panel says which copy it is, and OK stays off: choose
a lower Count, a smaller Spacing or another Offset. Each copy is its own
component with its own joint, holes and screws; the whole set is one cell
in the Timeline (*Mount Bracket × 3*). To change the count or the spacing,
click that cell, or the cell of any of its mounts: Mount Component opens on the
set, with the first mount's settings, its Count and its Spacing. More
copies are made, the others move, and those no longer counted go with
their holes and screws. Count 1 leaves the first mount alone. With the
set's cell opened by its arrow, rest the pointer on a copy's cell: its
list says which set it is in, how many mounts the set has and how far
apart they are.

**Patterns of a mount.** **Rectangular Pattern**, **Circular Pattern**,
**Pattern on Path** and **Mirror** with the Pattern Type Components
mount a copy of a mounted component wherever the pattern puts one: pick
the mounted component in the view or in the Browser, or click its mount
cell in the Timeline. Each copy is its own component, mounted on the
profile side it lands on with its own joint, holes and screws. The copies
and the mount they copy are one cell in the Timeline. The view shows the
copies where they land before you click OK. On a flat face the copies land
on a flat face of the same component. A copy that lands on no such face
and on no side of a profile is refused: the panel says which copy, and OK
stays off. Copies that all lie along the
component's own side, evenly spaced, become a set as Count and Spacing
make it (a Rectangular Pattern or a Pattern on Path along the profile).
A Circular Pattern about the profile's axis puts one on each side, and a
Mirror across a plane through its axis one on the opposite side; these
copies are edited one by one: a click on their cell shows each mount's
own.

On a profile, the component's holes are in the Cut List as its machining.
When you delete the component, its holes and screws go with it. Replace
with another bracket keeps the holes when the hole pattern is the same,
changes their size in place when the holes are bigger or smaller, and
chooses the screws again. When the replacement has no mount setup, OK in
Replace Component shows it in place and opens **Mount Setup**: click its
mount face and its mount holes, and **Replace** replaces it and cuts the
holes again in one step. The view turns to the new component for the face
and goes back, as in Mount Component. Cancel keeps the old component. Replacing a
connector keeps its holes and fasteners with the new connector.

**A shaft into a hole.** For a rod, a pin or an axle, click its round
face as the **Mount Face**. Mount Component then mounts it as a shaft
into a hole of any body: a profile's, a plate's, or the bore of a bearing
that you imported. The other rows of a mount (Mount Holes, Place On, From,
Offset, Hole, Depth, the screws, Washer and Nut) are hidden, and the
shaft's rows show:

- **Hole**: click a hole's round wall or its rim to choose it. The shaft
  stays where it is until you click. The shaft goes in from
  the side where the hole opens: a blind hole from its open end, a hole
  that is open at both ends from the end nearer your click.
- **Depth**: 0 puts the end of the shaft that goes in flush with the
  hole's mouth. A positive Depth takes it further in, a negative one
  leaves it that far out.
- **Joint**: **Turns freely** (the default) lets the shaft turn about its
  axis. **Rigid** fixes it at the **Angle** that you give.
- **Flip**: the round face's other end goes into the hole.
- **Clearance**: how much smaller than the hole the shaft may be. The
  panel warns, in words, when the shaft is larger than the hole or
  smaller by more than the clearance (0.5 mm by default), and when it
  goes deeper than a blind hole. These are warnings: Mount still mounts
  it.

A shaft mount is one joint between the shaft and the hole. Nothing is
cut, and the part with the hole is not changed. The Timeline shows it as
one mount cell, which you click to edit it, and which Delete removes, as
any mount.

To mount several shafts, **Shift+click Mount**: the panel stays open.
Click **Component** in the panel, then the next shaft, its round face and
its hole. All that you mount from the panel, shafts and components on a
profile, is one cell in the Timeline. Shift+click Mount again without
another component changes the last shaft's mount; it makes no copy.

A mesh (STL, OBJ, glTF, 3MF) has no faces and holes to mount by. Mount
Component needs a model with a solid: a STEP, IGES or BRep file, or a
MitCad design. You can pick the face and the holes on any body of a STEP
assembly. The assembly is mounted as one component.

### Connect

**Connector** places a connector at a junction. With the mouse over a
profile, MitCad marks the places where it meets other profiles (L, T,
cross, inline). Connected junctions say so. *Show All Junctions* marks
every one. Click a profile near a junction, or select the junction in
the list. A connected junction can be selected too (below).

The panel lists the connectors that fit the junction's systems and the
room in the corner. Each shows its picture, supplier and part number.
Connectors that do not fit are not listed. When none fits, the panel says
so. The preview shows the selected connector in place with its nuts and screws.
When you select another one in the list, the preview shows that one.

The **Connector** tile shows the connector's picture, name, supplier and
part number. Click it to show the connectors in the component picker. The
picker lists only the connectors that fit the junction, the best fit first.
When none fits, it says so. When none is listed and MitCad cannot read a
library, it says which library and why instead. The panel says that also when
connectors of other libraries fit. A connector that fits but whose library needs a newer MitCad is grayed
with that reason. A click on a picture previews that
connector. The picker follows the junction you move on to.

The list has the libraries' connections too: a connector with its screws and
the holes that both profiles need, or a screw alone. They are the same as in
Profile's [Connection](#profile). **Flip** and **Delivered Mounted** work as
there. A connection always brings its own screws and holes, so *With Nuts and
Screws* and *With End Machining* do not show for it.

**To change how profiles are joined**, select a connected junction. The
**Connector** tile then shows what joins the profiles now. Choose another
connector or connection, and **Connect** puts it in place of the old one in
one undo step. Choose **None** in the component picker to take the connection
away. MitCad removes only the parts and the holes that this connection
brought. A hole that another connection also needs stays. To take several
connections away at once, use the Build tab's
[Delete](#delete-components-and-build-operations).

In a design from an older version of MitCad, the hole for the thread can
stand as failed in the timeline, because the profile's core bore was already
wide enough. Recomputing the design does not repair it. Choose the connection
again: choose **None** in the component picker and click **Connect**, then
choose the connection and click **Connect**. For a thread that you made with
**Ends**, set *End Machining* again.

**All Similar Junctions** connects every junction of the same kind between
profiles of the same two slot systems that is joined as this one is now. The
number after its name says how many there are. The preview shows them all, and
they are one undo step.

**Connect** places the selected connector with its nuts and screws and
the end machining it needs, for example a bore in the profile's end.
Then it moves on to the next junction. When you remove a connector,
MitCad removes what it added.

A nut and a screw go into each hole of the connector that lies over a
slot. A bracket with two holes in a leg gets two of each in that leg. A
hole over no slot stays empty, for example a hole over the profile's
end or a plate's hole for a device. On a side with two slots, a
connector as wide as the side stands centered across it, so that its
holes lie over both slots. In a small bracket the screw heads can meet in
the corner. MitCad then moves the screws outward in elongated holes until
the heads are clear. When the holes leave no room for that, the panel
warns that the heads touch. Rest the pointer on the warning to see them.
Flip, Fasteners and Swap Fastener keep the screws clear in the same way,
and warn in the message band when they touch. A connector placed with an older library
version has one nut and screw in the middle of each leg. After you
update its library part to a version that lists its holes, MitCad puts
them into the holes when the design opens, as one step that you can
undo. If they touch there, MitCad says so after opening.

At a timber junction the connector is a wood fastener or a joint. A wood
fastener has a count of screws or nails in a row along the contact, and
a size. The fastener's *Auto* size takes the diameter from the thinner
member. It takes the length through the first member and well into the
other.

**Fasteners** changes a connector's nuts and screws. You can set them to
another size, remove them, or add them again.

#### Wood joints

**Wood Joint** (Connect group) joins two wooden parts: panels, timber
members or any solid bodies. You choose the parts and the **Type**, and
one feature cuts both parts to fit. Change a size later and both parts
follow. The parts keep their names.

1. Choose the **Type**:
   - **Dado**: the end of a part sits in a housing across the other
     part, for example a shelf in a bookshelf's side.
   - **Rabbet**: the same at the end of the other part, where the
     housing is open.
   - **Tongue and Groove**: a tongue along the whole end goes into a
     groove.
   - **Bridle**: the same tongue goes through the other part, into an
     open slot.
   - **Box Joint**: the end is cut into fingers that go through the
     other part, for example at the corners of a box.
   - **Loose Tenon** and **Dowel**: separate pieces go into holes in
     both parts. Each piece is a body of its own.
   - **Through Dovetail** and **Half-Blind Dovetail**: tails that widen
     towards their ends go through the other part, or Depth into it, at
     a corner as a box joint's fingers do.
   - **Sliding Dovetail**: a dovetail-shaped tongue along the whole end
     slides into a groove of the same shape, for example a shelf into a
     side.
   - **Half Lap**: half of the end goes through the other part, which
     loses that half.
   - **Cross Lap**: two parts that cross each other are each cut to half
     the height where they cross. Pick a side of the first part as its
     **Side Face**; the parts must cross at right angles.
   - **Biscuit**: lens-shaped plates go into slots in both parts.
   - **Miter Spline** and **Miter Key**: at a miter, pick one part's
     **Miter Face**. A spline is a strip in grooves along the miter; keys
     go across the miter's outer corner, cut to the parts' shape. Each
     spline or key is a body of its own.
   - **Pocket Hole**: an angled hole from the part's side out of its end,
     with the pilot for the screw going on into the other part.
   - **Scarf**: two members end to end join on a long slope. Depth is the
     length of the slope.
   - **Mortise and Tenon** and **Dogbone** are the commands of the same
     names in the Solid tab (see [Mortise and Tenon](more-features.md#mortise-and-tenon)).
2. Click the **End Face**: the flat end of the part that goes into the
   other one, for example the end of a shelf. For a dado, rabbet, tongue
   and groove, bridle or box joint the end face must be a rectangle.
3. Select the **Other Part**: the part that the joint is cut into.
   The part with the end face gets what grows out of its end (the end
   in a dado, a tongue, the fingers or tails); the other part loses the
   housing, groove, slot or sockets they go into.
4. Set the sizes. **Depth** is how far the joint goes into the other
   part. The part with the end face gets longer by it, so a shelf in a
   dado is as long as it must be, with the part in the housing.
   - **Thickness** is the thickness of a tongue or a loose tenon, and
     **Width** the width of a loose tenon along the end.
   - **Fingers** is the number of fingers of a box joint, both parts'
     together. At 0, MitCad takes an odd number that makes the fingers
     about as wide as the parts are thick. **Flip** gives the end fingers
     to the other part.
   - **Count** spaces several loose tenons, dowels, biscuits or pocket
     holes along the end, from **Start Offset** to **End Offset** (miter
     keys across the miter face). **Back Depth** is how far loose pieces
     go into the part with the end face (at 0, as far as Depth).
   - **Tails**, **Tail Width** and **Dovetail Angle** shape dovetails. At
     0 MitCad chooses: about one tail for each three times the part's
     thickness, half the spacing wide, widening 1 in 8.
   - A pocket hole's **Bore Diameter**, **Pilot Diameter**, **Pilot
     Length** and **Pocket Angle** follow the usual pocket-hole jig.
   - **Flip** turns a half lap, cross lap, miter key, pocket hole or
     scarf the other way round.
   - **Clearance** is the gap on each side, 0.1 mm unless you change it:
     each hole or housing is that much larger than what goes into it.

MitCad says in words when a joint cannot be made, for example when a
tongue is thicker than the end face, or when the joint does not reach
the other part.

The two parts can be bodies of one component, or members that **Timber**
and the other Build commands placed: each member is a component of its
own, and you pick the end face on one member and the other member where
you see them. The joint goes into the component that holds both members
(the design itself when you placed them there), and each member keeps its
own component and place. Both members change with one Wood Joint, and
one Undo takes it back. A member must be placed only once and not be
linked from another design: a joint would change every place it shows.
The same holds for **Mortise and
Tenon**: the tenon grows on the member whose end face you pick, the
mortise goes into the Mortise Body.

**Panels of the Build tab** are components of their own too. A **Dado**,
**Rabbet** or **Tongue and Groove** from a panel's edge works differently:
it grows the panel into the other part, for example
a shelf placed with Panel whose edge stands on a side's face:

1. Click the shelf's edge as the **End Face**, and select the side as the
   **Other Part**.
2. Set the **Depth** (and for a tongue its **Thickness**), and click
   **OK**.

The side gets its dado or groove. The shelf's size grows by the depth,
so its width or height in the cut list and the bill of materials is the
size to cut, the part in the joint included. A tongue is part of that
size. The shelf's other edges stay where they are. A second joint at the
shelf's other end grows it again. The joint is made where the parts are:
when you move a part later, make the joint again. A rabbet must be at the
side's edge, with the shelf's face flush with it.

**Grain and edge banding of a panel.** Double-click a panel's feature in
the timeline (or right-click it and choose Edit) to open its panel:

- **Grain** turns the wood grain: *Along the Longer Side* (the default),
  *Along the Width* or *Along the Height*. The view shows the wood's
  texture running that way on the panel's faces and on the edges along
  the grain; the edges across it show the texture's other way, as end
  grain. The rendered view, Render Image and the web and USDZ exports
  show it the same way, and the cut list lists it.
- **Edge Banding** bands the edges you check: *Width Edge 1* and *2* are
  the two edges along the panel's width, *Height Edge 1* and *2* the two
  along its height. **Band Thickness** is the band's thickness, 1 mm
  unless you change it (at most 10 mm, a solid wood lipping). The panel
  as you placed it is its finished size, the bands included; the cut
  list gives the size to cut before banding and how much band you need.
  Clear every check to take the banding off.

One Undo takes back the change.

#### Casework

**Casework** (Place group, beside Panel) makes a whole cabinet, box or
drawer of wooden panels in one step, with the joints between the panels
already cut. Each panel is a body named after the part, such as Left
Side, Shelf 1, Back or Lid, and each joint is a Wood Joint you can open
and change. The sizes you type become parameters of the casework, in a
group of their own: for a cabinet `Cabinet1_Width`, `Cabinet1_Thickness`
and the others.
Change one in the Parameters list, and every panel and joint follows: a
wider cabinet gets longer shelves, a longer bottom and a longer back, all
still in their dados and rabbets. One Undo takes the whole casework back.

1. Choose the **Type**: **Cabinet**, **Box** or **Drawer**.
2. Type the outside **Width**, **Depth** (front to back) and **Height**.
3. Leave **Thickness** empty for the type's usual panels (18 mm for a
   cabinet, 10 mm for a box, 12 mm for a drawer), or type your own.
   **Joint Depth** is how deep the dados, rabbets and grooves are; empty
   takes a third of the thickness.
4. Choose the **Material**, for example Birch Plywood or Oak.
5. Set the type's options, then click **OK**. With **As a Component** on
   (the default), the casework is a component of its own.

A **cabinet** has two sides, a bottom and a top in rabbets at the sides'
ends, **Shelves** spaced evenly between them, a **Back** in rabbets along
the sides' back edges (or none), and **Doors** over the front (none, one
or two, with the **Door Gap** round each). With **Shelf Joint** Dado the
shelves are fixed, each end in a dado. With Shelf Pins they are loose
and rest on pins: each side gets two rows of 5 mm holes, 32 mm apart, 37
mm from the front and from the back (the System 32 layout), so you can
move the shelves later.

Set **Drawers** to fill the cabinet with drawers instead of shelves and
doors. The drawers are stacked evenly between the bottom and the top,
drawer 1 at the bottom. Each is a drawer box (12 mm sides, front and
back in box joints, a bottom in a groove) as wide as the opening less
the **Slide Clearance** on each side, a little lower than its share of
the height and a little shallower than the inside, with a face over the
cabinet's front and the **Door Gap** round each face. The drawers follow
the cabinet: make it wider or higher and every drawer box and face is
sized again. Choose **Drawer Slides** to put a slide on each side of each
drawer (see *Hinges and drawer slides* below).

A **box** has two sides, a front and a back joined at the corners by the
**Corner Joint** (Box Joint, Through Dovetail, Half-Blind Dovetail,
Rabbet, or Butt for plain corners), and a **Bottom** in a groove round
the inside or in a rabbet round the bottom edge. Its **Lid** is none, a
Lift-Off or Hinged panel on top, or **Sliding**: the lid runs in grooves
of the sides and the back, and the front is lower, so the lid slides out
over it.

A **drawer** is a box without a lid, with a **Drawer Front** that reaches
**Front Overlay** past it on each side. **Slide Clearance** is the room
for a drawer slide on each side: two construction planes show where the
slides' outer faces are, so the opening must be the drawer's width plus
twice the clearance. **Drawer Slides** puts a slide on each plane.

**Hinges and drawer slides.** With doors, **Hinges** offers the hinges
of your component libraries (Tools › Libraries), for example the
library's 35 mm concealed cup hinge in full overlay, half overlay or
inset; **Drawer Slides** offers its drawer slides in their lengths.
Choose one, and MitCad places it on the casework: two hinges on each door
up to 900 mm high (three up to 1500 mm, four above), the cup 22.5 mm in
from the door's hinged edge and 100 mm from its top and bottom; a slide on
each side of each drawer, at the front and halfway up the drawer. Each
is a component of its own, joined to the casework where it goes, so it
follows when you change the casework's size. A cabinet with one door
hinges it on the left; with two, each door on its outer side. The part
goes by its mount frame (a library part says where it mounts); the
choice is **None** when your libraries have no hinge or slide.

MitCad says in words when the sizes do not hold the panels, for example
when the cabinet is too low for its shelves or the joints are as deep as
the panels are thick, and then makes nothing.

**Example: a bookshelf.** Choose Casework, Type Cabinet, and type 800 ×
300 × 1200 mm. Leave Thickness empty (18 mm) and choose Birch Plywood.
Set Shelves to 3 with Shelf Joint Dado, and keep the Back in a rabbet
(6 mm). Click OK. Each shelf sits in a 6 mm dado in both sides and is 6
mm longer at each end than the space between the sides, so its size is
the size to cut. To make the bookshelf wider, set `Cabinet1_Width` to 1000
mm in the Parameters list: the shelves, the bottom, the top and the back
grow, and the dados and rabbets follow.

**Example: a box with a sliding lid.** Choose Casework, Type Box, and
type 200 × 120 × 80 mm with a Thickness of 10 mm. Set the Corner Joint to
Box Joint, keep the Bottom in a groove, and set the Lid to Sliding.
Click OK. The corners get their fingers, the bottom sits in a groove
round the inside, and the lid slides out over the lower front.

#### Woodworking from start to finish

The woodworking commands work together without a tab of their own:

1. **Make the parts.** Casework (Place group) makes a bookshelf, box or
   drawer with its joints cut; Panel and Timber place single boards,
   sheets and members. See [Casework](#casework).
2. **Join them.** Wood Joint (Connect group) cuts dados, rabbets, box
   joints, dovetails and the other joints between any two parts, and a
   Build panel grows into the joint so that its size is the size to cut.
   See [Wood joints](#wood-joints).
3. **Shape the edges.** Router Edge (Solid tab, Modify group) rounds,
   chamfers or profiles edges with a router bit, or routes a groove such
   as a sliding dovetail along a sketch line. See
   [Router Edge](modify-features.md#router-edge).
4. **Choose the wood.** Give the parts a material such as Oak or Birch
   Plywood; the view shows its grain. On a Build panel, turn the
   **Grain** and add **Edge Banding** in its own panel (double-click its
   feature).
5. **List and make them.** The Cut List (Output group) lists each panel
   at its size as cut, with its joints, grain, edge banding, size before
   banding, volume, board feet and mass, and rough sizes and costs when
   you ask for them ([Output](#output)). Its **Shop Drawings** makes a
   sheet with views and notes for each part. Nest Parts (CNC tab) lays
   the panels out on stock sheets, and the cut list then says which
   sheet each one is on. Router Edge Milling (CNC tab) cuts a Router Edge
   on a CNC router with the same bit.
6. **Fit the hardware.** Choose a hinge and a drawer slide in Casework's **Hinges** and
   **Drawer Slides**: MitCad places them from your component libraries.

For example, the bookshelf of [Casework](#casework) with dados for its
shelves, the box with box joints and a sliding lid beside it, and the
sliding dovetail groove of [Router Edge](modify-features.md#router-edge) routed in a board
to take a shelf with Wood Joint's Sliding Dovetail.

#### Frame Plate

**Frame Plate** (Connect group) adds the plates of a steel frame. Choose
the **Type**, then click near the ends or corners where the plates go,
several at once. The view shows the plates before you click OK.

- **Base Plate**: a plate under a free end, for example a post's foot.
- **End Plate**: a plate on an end that stands against another component.
  It is bolted through the other component's wall. Where two ends meet in
  line, both get a plate. The components are shortened by the plates.
- **Splice Plate**: a plate over the joint of two components in line, on
  the side you click, or with **Both Sides** on the opposite side too.
  Without holes it is a plate to weld.
- **Gusset**: a plate in the corner of two components, at any angle.
  Click one of them near the corner. **Leg 1** and **Leg 2** run along
  the components, **Inner Corner Cut** makes room for their weld, and
  **Two Gussets** makes a pair.

**Size By** gives a base or end plate's size: an *Overhang* past the
component, the same on every side or **Each Side on Its Own**, or a
*Width and Depth*. **Corner** can be sharp, chamfered or round.

**Holes** are 0, 2, 4, 6 or 8 in even rows, **Edge Distance** from the
edges. Choose the **Bolt Size** and the **Fit** for its clearance holes,
or *Custom* and a **Diameter**. **Slots** makes them slots. For an end
plate or a splice plate, **Bolts** puts bolts, washers and nuts from the
library in the holes, long enough for what they hold together. Change or
remove them later with **Fasteners**.

A base plate goes *Outward*, past the end, or *Inward*: the component is
cut back and the frame keeps its height. When the component leans,
**Level** keeps the plate square to the design's up direction, or
parallel to a plane or face you pick, and cuts the end to it.

The panel warns when a hole is nearer to an edge than 1.2 times its
diameter, when a bolt's head does not lie flat, and when a hole meets the
component's wall. Point at the warning to see the place in the view. A
plate that does not fit is refused in words, for example one inside
another component or a gusset longer than its component.

Each plate is a component of its own, named after its component (*Post
Base Plate*), in the same material. It follows the components when they
move or change size. To change a plate, click its place or the plate
itself again: the panel shows its values. To remove it, choose **Delete
Component** from its context menu. The Bill of Materials lists the plates
and the bolts. The Cut List has a table of the plates with their size,
thickness, holes, material and mass, equal plates on one row. A plate can
go on a cut sheet, where its holes are cut too, and a drawing can note
its holes.

#### Welds

**Weld** (Connect group) welds two parts together in the 3D model: two
plates, a frame's members, or any solid bodies. The weld is a feature of
the design. When the parts change or move, the weld follows them.

1. Choose the **Type**. The figure under it shows the weld's section and
   which size each field sets.
   - **Fillet**: a triangular bead in the corner where one part meets
     the other, for example a plate standing on a plate (a T joint) or a
     tube's end on another tube's side.
   - **Groove**: two parts end to end (a butt joint). The groove is a V,
     opened at its root by a gap on each side of the joint (**Root Gap
     g1** and **Root Gap g2**). A solid groove weld cuts the V out of both
     parts and fills it with the bead. The parts may stand apart by a gap:
     the bead fills it too. A groove also welds one part's own seam, see
     *A pipe's seam* below.
   - **Spot**: resistance spot welds where one sheet lies on another (a
     lap joint), spaced along the joint by **Spot Pitch** (at 0, four
     diameters apart).
   - **Stake**: a weld through one part into the other, for example a
     stiffener welded through a plate from the plate's far side.
2. Select the **Part**: the part whose edges are welded, for example the
   standing plate or the tube's end.
3. Select the **Other Part**: the part it is welded to. It can be a second
   copy of the same component. For a seam of one part, select the same part
   again.
4. Leave **Joint Edges** empty to weld the whole joint: MitCad finds the
   edges of the part that lie on the other part. A fillet then goes all
   round the joint, also round its corners, but not into a tube's bore.
   Click edges of the part to weld only those. A joint edge may be
   straight, round or any other curve, such as a spline: the bead follows
   the edge's curve. On curved faces, such as a branch pipe welded round
   its seam on a main pipe, the fillet's legs lie on the faces and its
   section turns with the corner between them all round the seam.
5. Set the sizes:
   - **Fillet**: **Leg z1** goes up the part and **Leg z2** along the
     other part. **Penetration s** is how far the bead reaches under the
     part from the joint edge (0 unless you change it); a solid bead takes
     that much out of the part. **Root Gap** is for parts that do not touch,
     for example a flange whose bore is wider than its pipe: the bead then
     goes across an even gap that is not wider than this value. With 0, the
     bead goes only where the parts touch. You cannot use a root gap and a
     penetration together.

     With a penetration you can also set how the part is prepared. **Bevel
     Height c** is where the bevel ends on the part's side, measured from the
     other part. Leave it empty to take the bevel up to the top of z1. At 0
     the part gets no bevel, and nothing is cut out of it. **Gap g** and **Gap
     Depth t** make a narrow gap under the part: g is its height, and t is how far
     it goes under the part from the joint edge. The gap needs a t larger
     than s, and g cannot be higher than c.
   - **Groove**: **Depth s**, and a bevel angle for each side: **Bevel
     Angle Beta1** in the part and **Bevel Angle Beta2** in the other part
     (30° each unless you change them). Different angles make an uneven V;
     0 leaves that side square. **Root Gap g1** goes from the joint to the
     groove's root in the part and **Root Gap g2** in the other part (0
     unless you change them): the root is as wide as both together. With
     all four at 0 the bead fills the gap between the parts as it is, and
     follows it when the gap changes. **Gap Depth t** takes the root deeper
     than s, as wide as it is there. It is measured from the surface, and 0
     means no deeper than s. It needs a root gap or a gap between the
     parts, and you cannot use it with both sides.
   - **Fill Gap** (fillet and groove): on, the bead fills the gap down to t.
     Off, the gap stays empty, but it is still cut out of the parts.
   - **Contour** (fillet and groove) is the shape of the bead's face.
     *Flush* is straight. *Convex* bulges out by **Contour Height h**, and
     *Concave*, for a fillet only, is hollow by h. A convex groove weld has a
     cap that stands h above the surface. **Cap Overlap c** is how far the
     cap lies on the parts beyond each edge of the groove.
   - **Spot**: the **Diameter**. **Stake**: the **Width**.

   Under the sizes MitCad shows what follows from them, for reading only: a
   fillet's angles **Alpha** and **Beta** and its **Throat a**, a groove's
   whole **Groove Angle**, how far it opens into each part at the surface
   (**n1** and **n2**, each with its root gap) and the **Bead Width e** at
   the surface with the cap, and the contour. They change as you type.

More options:

- **Intermittent** welds pieces of the **Weld Length**, their middles
  **Pitch** apart, along each joint edge.
- **Side** welds the edges you clicked (Arrow Side), the edges on the
  other side of the part (Other Side), or both. A groove on both sides is
  a double V.
- **Process** is the welding process, for example 135 (MAG) or 141
  (TIG). It goes into the weld symbol's tail on drawings.
- **Bead**: *Solid* makes the bead a body of its own, named WeldBody with
  the bodies' next number, which you can rename. *Cosmetic* only
  draws the weld's runs as lines: no body, and the parts stay as they
  are.

**A pipe's seam.** A pipe rolled of one sheet meets itself along a seam.
To weld it, choose Type *Groove* and select the pipe as both the **Part**
and the **Other Part**. Leave **Joint Edges** empty, and MitCad finds the
part's longest seam and welds it from the outside. Or click the seam's
edges, on one side of the gap or on both; edges in the bore weld it from
the inside. The seam may be closed or open. In an open seam the V is cut
into both edges, and the bead fills the V and the gap down to the
**Depth**: set it to the sheet's thickness to fill the seam right through,
or set **Gap Depth t** to fill the gap deeper than the V.
The groove's root is as wide as the gap; **Root Gap g1** and **Root Gap g2**
make it wider when they are more than the gap together. A gap wider than
10 mm and wider than three times the depth is welded only when both root gaps
together are at least as wide. The other types need two
parts.

A frame's members are separate components. You can weld them in the
assembly that holds the frame: pick the members where you see them, and
the bead is a body of the assembly. When you move a member, the weld
follows it.

**A pipe that touches the other pipe's side.** When a branch pipe is set far
to the side of the main pipe, their surfaces run into each other almost
flat where they touch. No corner is left there for a fillet. MitCad welds
the rest of the joint and stops the bead before and after that place. The
panel then says that the weld is not complete, before you click OK. Hold
the pointer over the message to see each gap in the view. The gaps are
not in the weld's length or volume, and its symbol on a drawing is not all
around. Shorter legs can make a gap smaller. If no corner is left anywhere
along the joint, the weld is refused.

**All the welds of a frame at once.** Set **Joints** to *Whole Frame*.
Pick one member to weld the whole frame it is in, or several members to
weld only the places those meet. MitCad welds every place two members
meet, and also their base plates, end plates, splice plates, gussets and
end caps:

- A corner gets a fillet weld. Ends that lie flush get a groove weld,
  drawn as lines.
- **Size** *From the Wall* takes 0.7 times the thinner wall of each
  joint, rounded to the nearest 0.5 mm and at least 2 mm. *Custom* uses
  one **Weld Size** for all.
- **Bead**, **Process** and **Intermittent** apply to all of them.
- The two sides of a bolted joint get no weld, and a joint you welded
  before stays as it is.
- A joint that cannot be welded, for example one with a gap, is left out.
  The panel names it with the reason and makes the others.

The panel shows how many welds OK makes and how many joints it leaves
alone. The welds are ordinary welds that you can edit one by one. They
are in one folded group in the timeline, and one Undo takes them all
back.

MitCad says in words when a weld does not fit, for example "the other
part's face does not reach under the weld's toe; a fillet weld needs a
corner between the parts", or when the groove is deeper than the parts. A
contour height that is too large for the bead is refused too.

Welds made before these fields existed keep their shape. When you edit one,
its single leg stands in both leg fields, half of its groove angle in each
bevel angle, and half of its root gap in g1 and in g2. Its contour is flush
and it has no gap under the part.

**Welds** (Output group) lists the design's welds: their type, parts,
size, the number of welds or spots, the total length, the filler metal's
volume and mass, the process, and why a weld is not built. The last row
and the line under the table give the totals. The mass is the filler's:
the bead's volume times the density of the welded part's material (steel
when it has none). Spot and stake welds add no filler. You can copy,
save and print the list as the other lists. The **Cut List** and the
**Bill of Materials** carry the same table of welds after their own when
you copy, save or print them.

On a drawing, **Propose Welds** with **From the Model** checked adds the
weld symbols of the model's welds: click the welded parts on a view, then
beside them. Each weld's symbol shows its type, size (a fillet's two legs,
such as `z6×4`, where they differ), intermittent lengths, side, all around
and process. A view shows a solid bead as any
other body, and draws a cosmetic bead's outline: its edges along the
joint and its ends, dashed where the parts hide it if the view shows
hidden lines.

### Modify

**Length** sets a component's length. The length can be bound to a face: to
it, to the profile's center, or through it. It can also be bound to a face
or a plane anywhere, plus an offset. Or it can be detached as a number.

**Ends** sets an end's miter angle and which way the cut leans. While the
panel is open, the ends of the profiles show *A* and *B* in the view.
Click a profile near the end you want to cut: that end is chosen. The
profile's ends then show *End A* and *End B*, the chosen one with a *>*
before it. **About** says which way the cut leans.
For an end that meets another profile, the choices are *Towards the
component it meets*, *Away from the component it meets* and *Across the
corner*, one way or the other. An arrow from the end shows the lean. For
an end that meets nothing, the choices are the profile's own axes that the
cut turns about: *+X*, *-X*, *+Y* and *-Y*. *-X* is the same turn as *+X*
the other way. *End
Machining* sets a bore in the end, or none. The bore has a diameter, a
depth and a thread, for a screw or an automatic connector. When the
profile's core bore is already as wide as the thread's drill, MitCad puts the
thread on the bore's wall and the bore keeps its diameter. The other
end's machining stays as it is.

**Mitering two profiles.** Where two profiles meet in a corner, the
easiest way is to place the second one on the first one's end. Click
near an edge of the end face to turn the corner, and choose Miter
*Shared*. MitCad cuts both on the bisector, and the outer corners meet.
The view's hint says so while you pick the end.

For profiles you placed apart, use **Ends**. Pick one profile near the
corner and check *Also the Component It Meets*. It is offered when the
other profile's end touches this end, overlaps it or comes within 5 mm.
MitCad then makes the same shared miter as a corner placement. Both ends
are cut on the bisector, and each profile runs on to the outer corner. A
profile that stands on the other one's side moves through it to its
outer side, and its far end stays where it is. When the choice is not
offered, the panel says why: no end is near, the profiles are on one
axis, a length is bound to another profile, or a profile is tilted.

A length can be bound only to a profile placed before it. So you cannot
run the first profile on to the second one's face when the second was
placed later. MitCad refuses it and says to miter the corner in one of
the two ways above.

**Corners of profiles along sketch lines.** For profiles placed *Along
sketch lines*, **Ends** shows and changes the treatment of the corner an
end is in. Pick a profile near the end. The panel says what the corner
is and how it is treated now. Choose the new treatment with the
**Joint** buttons:

- At an L (two ends that meet): *Miter*, *Butt* or *Square*. With
  *Butt*, **Runs Through** chooses the profile that runs on to the outer
  corner: this one or the one it meets. *As it is* keeps the one that
  runs through now, else the one placed first.
- At a T (an end at another profile's side, touching it, into it or up
  to 5 mm short of it): *Near Side* stops the end at the side that faces
  it, *Far Side* runs it through to the other side, and *Square* leaves
  it where its line ends.

- **Cope** cuts the end to the outer surface of the component it meets,
  for example a round tube that ends on another round tube. It is offered
  at a T and at an L, also when the tubes are drawn at an angle or beside
  each other's middle.
  **Gap** leaves the same room all round for the weld (0 to start with).
  Both components can be round or square tubes, or both open sections,
  such as two beams. An end that cannot be
  coped is refused in words, for example one that does not reach the
  other component.

A coped end follows both components when they move, turn or change size.
When several ends are coped at one point, each is cut to the ones placed
before it too. The **Cut List** gives the length to saw before coping,
the longest side, and says *Coped* with the angle between the two. To
mark the cut on a round or square tube, print its template: open a cut
sheet, choose **Add Components…** and the component's *template of coped
end*. It is the outside of the tube unrolled at 1:1, with the cut as its
upper edge, a straight line along the tube at the longest side and the
component's name. Print it, or export it as DXF or SVG, and wrap it round
the tube ([Cut sheets](outputs.md#cut-sheets)).

OK changes both profiles in one step. MitCad keeps the treatment with
the corner, so the ends follow when either line moves, and a miter's
angle follows the corner's angle. A cut you set yourself with Angle and
About stays as you set it. If you move a line so far that the other
profile now lies on the other side of the miter, the panel says so:
choose *Miter* again. The order in
which the profiles were placed does not matter. The Joint choice stays
for the next end you pick, and the panel stays open. **Shift + click**
on a profile picks the end and applies the panel's choice at once.
*As it is* leaves the corner's treatment alone; then OK cuts the end as
Angle and About say.

**Trim/Extend** ends several profiles at one face. The button says *Trim*.
Click the **Tool** first: a flat face of a component, or a plane. Then click
each **Frame Member**. A profile that passes the face gets shorter, one that
ends before it gets longer, and its other end stays where it is. You type no
angle: MitCad cuts each end parallel to the face, also that of a slanted
brace. The profiles may come from both sides of the face.

- The view shows each new end and how much longer or shorter the profile
  gets (*+80 mm*, *-12.5 mm*). The panel lists the new lengths and angles.
  Click a profile again to leave it out.
- **End** chooses which end is cut: *Nearer to the Face*, or *Nearer to the
  Click*, the end you clicked near.
- **Gap** leaves that much room between the ends and the face, square to the
  face, for example for a weld. 0 mm puts the ends flush on it.

When one of the profiles cannot be cut, the panel says why, highlights it,
and OK stays off until you leave it out. Examples are a profile that runs
along the face, one that would have nothing left, and an end with an end cap.
OK cuts all of them in one step, and one undo takes them all back.

The ends stay on the face afterwards. When the face or a profile's sketch
line moves, the lengths, the angles and the **Cut List** follow. To free an
end, set its angle or its joint with **Ends**; for a profile that is not
along a sketch line, a length typed in **Length** does it too. **Delete** in
the Build tab lists the cut as *Trimmed End* and makes the end square again.
A profile placed on another one is cut at its free end only.

**End Cap** closes the open ends of tubes and profiles with plates. While
the panel is open, the ends show *A* and *B* in the view. Click a
component near each end you want to close; you can pick several ends,
and both ends of one component. Click near a chosen end again to leave
it out. Each plate is the component's outer section. What each kind of
section gets:

- A tube of any shape (a closed section) gets its own outer outline: a
  square tube's plate is its outside square with the tube's corner
  rounds, a round tube's is a disc, and an oval, elliptical, hexagonal
  or octagonal tube gets the outline of its outside. So does a tube
  whose outline turns inward, such as an L-, T- or star-shaped tube or
  a tube with a notch: MitCad counts a hollow section as a tube when its
  one inner outline follows the outer one a wall apart.
- A solid bar gets its own outline when that outline is convex (round,
  square, hexagonal, or a member swept from a convex section you
  sketched).
- An angle, a channel, a beam or a slot profile (an open section) gets
  the rectangle round its section. So does a solid section whose outline
  turns inward: by its shape it cannot be told from an angle.

Set the plate's
**Thickness**, an **Inset** to set it in from the edge (0 is flush; the
outline moves inwards all round, and an inner corner of an L or a notch
gets a round as big as the inset; an inset that would split the outline
into two parts is refused) and a **Chamfer** for its corners (0 is
none; a chamfer cuts every corner that points outward, between two
straight sides, a straight side and an arc or two curves, and must be at
least the corners' round; an inner corner stays as it is; a round, oval
or elliptical section has no corners to chamfer). **Direction**
puts the plate *Outward*, past the end, or *Inward*: the component is
cut back by the plate's thickness and the plate takes its place, so the
frame keeps its size and the cut list lists the component shorter. The
view shows the plates before you click OK. When an end cannot have a
cap, the panel says why and the component is highlighted: a mitered end
(square it with **Ends** first), an end with another component placed
on it, or an inset or a chamfer that does not fit. For a slot profile,
a cap of its slot system from the library comes first (place it with
**Profile** on the end); End Cap makes a plate for it too.

Each cap is a component of its own, named after its component (*Post
End Cap*), in the component's material. It follows the component when
it moves, when its size changes and when its length changes. The Bill
of Materials lists it as a plate with its size (*Plate 40 x 40 x 5*),
and the Cut List has a table of the end cap plates with their size,
thickness, area, material and mass. To change a cap, pick its end again
with new values; to remove it, select it and choose **Delete Member** or
**Delete Component** from the context menu, or pick it in the Build tab's
[Delete](#delete-components-and-build-operations). Removing a
component removes its caps too. For a plate larger than the section, with
bolt holes, use [Frame Plate](#frame-plate).

**Flip** and **Rotate 90°** apply to the components you select. Enter turns
them again. To put a flipped component back, use Flip on it again. This
also works for a connector in its slots.

**Placement** moves a component without placing it again. Pick it. On a
profile's side or a rail, it shows its **Offset** and **From**, and the
view marks *End A* and *End B* of the profile or the rail it is on. On a
plane or a face, it shows its **Offset** off it and its **Rotate**.
Change them, and OK moves the component in one step. A component placed
otherwise has its place in its joint: edit that with **Joint**. For a
carriage, Placement also shows **Min** and **Max**, how far it may slide
along its rail, measured from its End A. Empty means flush with the
rail's end; an empty Max follows the rail's length.

A drag does not move a component BUILD placed. The frame stays where you
placed it, and the status bar says to use Placement. The components
placed on a profile follow it when Placement moves it. A carriage is the
exception: drag it along its rail, and the rail stays where it is.

**Carriages that move together.** Two carriages or bearings, on one rail
or shaft or on two, move as one when you join them with a Rigid joint or
a Rigid Group. Make the Rigid joint at their distance, or use a Rigid
Group, which keeps them where they are. The carriage of origin B (in a
Rigid Group, every carriage after the first) follows the other: the
joint moves it, and its Placement Offset follows where it is. Drag
either carriage, or change either one's Offset in Placement, and both
move. Each stays within its own Min and Max: a drag stops both where
the first of them reaches its limit, and Placement refuses an Offset
that would take the other one past its limit.

If the following carriage's Offset is a parameter's name, that parameter
takes its new Offset, as long as nothing else uses the parameter and its
value is a plain number. Any other expression stays as you wrote it, and
a move that would change it is refused with a message saying why: type a
number, or a parameter only that carriage uses, as its Offset to let it
follow.

Each joint BUILD makes is named after the two components it joins, such
as *Carriage on Rail*. The name follows the components' names until you
rename the joint.

**Move/Copy** (Solid tab, **M**) moves a placed component. Click it in the
view, then start Move/Copy, or click it in Move/Copy. Each placed
component is a component of its own. Thus Move/Copy takes its occurrence
and selects *Move Object: Components*, and the whole component moves.
The same applies to a body of any other component than the active one.
With *Create Copy* checked, Move/Copy copies bodies of the active
component only: a click on a body of another component is not taken,
*Move Object* stays *Bodies*, and the status bar says why. To copy such
a body, activate its component first (*Activate Component*); to move
the whole component, turn *Create Copy* off. A component linked from
another file changes only in that file.
A first profile that is not on a plane of the component it is in is
grounded instead: one placed with Enter and no plane, or on the root's
plane while a new design's Component1 holds the profiles. Move/Copy
moves it too, and it stays grounded at the new place. The panel says
*Grounded: it stays grounded at the new place.* The profiles placed on
it before the move stay where they are, as with any move of a
component.

**Convert to Features** turns a placed component (a profile, a timber
member, a library part with options) into ordinary features, so that you
can edit its section. Right-click its row in the browser, its feature in
the timeline, or the component in the view, and choose *Convert to
Features*. Its section becomes a sketch and an extrusion in its own
component, with the same length: a length bound to another component
still follows it. Mitered ends become a plane at the miter's angle and a
cut beyond it, and its frames become joint origins with the same names.
Everything placed on it stays where it is: its joints, assembly
constraints, sketches on its faces and the components on its sides are
moved to the new features' faces and frames, and nothing moves. Its
bodies keep their names (also those given by a formula), their overridden
mass properties and their places in selection sets. Exploded
views move the new body as they moved the component's, and a body that you
isolated, or whose Selectable you turned off, stays that way. The
question says first what changes. The component no longer follows its
library: library updates and configuration rows no longer change it, and
the Build tools that need a member (spacing, fitting fasteners by
section, Timber Frame membership) no longer treat it as one. The Cut List and
the Bill of Materials list it as before, with its material, grade,
section and length, which its properties keep too. The Cut List also
counts a copy of it made with Paste New. A component
whose library design has no section to extrude (an imported part, a
primitive) becomes a plain body. Your saved Display States, construction
sets and selection sets hold the new bodies and features in place of the
component's, and an appearance you gave to the component's feature stays on
the faces it painted. When something placed on the component uses a face or frame that
the new features would not make, nothing is converted, and the message
says what. Undo takes the conversion back in one step.

#### Change a profile for another

To try a frame in another profile, you do not have to build it again.
Choose **Replace Component…** on a placed profile, in the browser or in the
view, then **Library part** and **Choose…**, and pick the other profile.

- The profile keeps its place, its length and what the length is bound to,
  its turn, end cuts and holes. A name you gave it stays; an automatic name
  follows the new profile. A profile placed by two points between others is
  cut to fit between them again, unless you typed its length.
- The new profile can have another section. What was flush with an end
  stays flush, what was in the middle stays in the middle, a corner still
  closes, and a profile lying on a plane rests on it again. Components
  placed on the profile move to its new sides.
- The Cut List, the supplier and the part number are the new profile's at
  once.
- A connector or a nut for another slot stays where it is, and the status
  bar names it. Swap or remove it yourself.

If you put in something that is not a library's profile cut to length, such
as a component of your own, it is an ordinary component from then on. The
status bar says that it is not in the Cut List any more.

An AI assistant can change many profiles at once, in one undo step: ask it,
for example, to change every profile of the frame to another one from a
library you have installed.

### Output

**Cut List** lists the components to cut. Components that are the same are grouped.
Each group shows its quantity, length, end angles, machining, supplier,
part number and mass. A component with text options, such as a beam with
a size and a steel grade, is named by them, and each size and grade has
its own row and its own stock. The list also shows the stock lengths the parts
come from, with the kerf (the saw cut's width), and the other components.

**Holes and the supplier's codes.** **Machining** lists every hole of a Build
profile, also one you made with Hole: its thread, size and depth, *through*,
the counterbore, the side it starts on and its distance from the nearer end.
For example, *Ø4.5 mm through from its +X side, 10.0 mm from End A*. The side
is named by the profile's own X or Y axis: the +X side is the one that the
profile's X axis points out of, whichever way the profile lies in the design.
The eye of the component's own Origin folder in the Browser shows these axes.
End A and End B are the ends that Build marks in the view. A hole in an end
reads *M5 Ø4.2 × 15.0 mm at End A*. The sizes are in the design's unit.
**Ends** and **Connector** write holes the same way.

**Mitered ends and joinery.** The **End A** and **End B** columns say
*square* or give the cut's angle and the profile's axis it turns about, for
example *45° about +X*; *-X* is the same turn the other way. A cut made for
timber joinery is in **Machining** by its name and size, such as *Half-lap
148.0 × 24.0 × 148.0 mm*.

When the profile's library lists the supplier's machining codes, **Code at
End A** and **Code at End B** say how to order each end, such as `M5` for a
thread in the core or `D5,5V` for a vertical hole. V is worked out from the
way the hole runs in the section. Holes that no code covers follow as *own
work* with their sizes: you make these yourself. MitCad never puts a nearly
right code in their place. A connector that is delivered mounted has the code for the hole and
the connector together, such as `D9 SSV mounted`, and is then not in the list
of components to buy.

With timber in the design, the **Stock** table tells two lengths apart.
**Maximum Stock Length** is the longest length the timber is sold in; a
longer component is listed under **Too Long for the Stock**. **Stock
Lengths Used** is what to buy: MitCad fits the components into pieces of
the maximum length and then takes, for each piece, the shortest length
that holds its components, in cutting order. **Offcut** is what is left of
all those pieces together. Every saw cut takes the **Kerf**, also the cut
that separates the offcut. Components that fill a piece exactly need no
such cut. For example, one component of 1200 mm from timber sold in 2700
to 5400 mm has a Maximum Stock Length of 5400 mm and uses a 2700 mm piece.
With a Kerf of 6 mm its Offcut is 2700 − 1200 − 6 = 1494 mm. Were the
timber sold only in 5400 mm, the Offcut would be 4194 mm.

Panels have a table of their own, **Panels**. Each panel shows its width,
height and thickness as cut: a tongue, or the edge that goes into a dado
or groove, is part of its size. It also shows which way the grain runs,
its material, the dados, rabbets and grooves cut into it and the cuts
beside a tongue (*Tongue*), its area, its
volume in cubic meters (cubic feet in an inch or foot design) and board
feet, and its mass. The grain runs along
the panel's longer side unless you turn it (Grain in the panel's own
panel). A panel with edge banding shows its banded edges, the band's
thickness and the length of band its quantity needs, in meters (feet in
an inch or foot design), under
**Edge Banding**, and the size to cut before banding (its width and
height less the band on the edges across them) under **Size Before
Banding**. When you have laid the panels out on stock sheets with **Nest
Parts** (CNC tab; [CNC machining](make.md#cnc-machining)), **Nested** says where
each one lies: the nest, the sheet and the part's key on the sheet's
page, for example *Nest 1: S01-3*.

**Units.** The lists show lengths in the design's length unit (**Manage ›
Design › Units…**), with the unit in each column heading, for example
**Length (in)**: lengths, stock lengths and offcuts, sections, machining,
panel, plate and sheet part sizes, and weld sizes and lengths. They are
shown as the design shows lengths: to about 0.1 mm in the unit (`96`,
`1.5` in an inch design), or as fractions (`96"`, `1 1/2"`) or feet and
inches (`8' 0"`) when the design shows them. A design in mm shows the
lists as before, with one decimal. In an inch or foot design (or one
shown in fractional inches) the other quantities are in imperial units
too: masses in lb, the timber's running length in feet (**Running Feet
(ft)**) and its volume in board feet, covered and panel areas in ft², a
panel's volume in ft³, plate and sheet part areas in in², and weld
volumes in in³. A metric design keeps kg, m, m², m³, mm² and mm³. The
**Kerf** is in the design's unit too (1/8 in, 0.125 in, to start with in
an inch design); you can also type it with a unit, for example `3 mm`.
**Copy as CSV**, **Save as CSV…**, the text and the PDF use the units the
tables show. When you change the design's units while the window is open,
the lists change to the new unit.

**Shop Drawings** (below the Panels table) makes a drawing for the
workshop with a sheet for each wooden part: every Build panel, every part
a Wood Joint joins, and every body made of a wood or a wood-based panel,
such as the panels of a Casework. Each sheet is named after its part and
shows it looking at its largest face, with the views from its side and
from above, where the dados, grooves, tongues and fingers show on its
edges, and dimensions. Notes at the lower left list the part's size (a
Build panel's size as cut), its material, its grain and edge banding,
and each joint it is in, for example *dado into Left Side*. One Undo
takes the drawing back; it is an ordinary drawing that you can change.
**Copy as CSV** puts the tables on the clipboard for a spreadsheet.
**Save as CSV…** writes the tables currently shown to a UTF-8 CSV file.
**Copy as Text** puts them on the clipboard as plain text with the
columns lined up, ready to paste into an email. **Save as Text…** writes
the same text to a `.txt` file. Each column is as wide as its widest
entry, and numbers are right-aligned. A blank line separates the tables.
**Save as PDF…** writes them with the design's name and the date. A
table that goes on to the next page repeats its title there, marked
"(continued)", with its column headings under it. A component name too
long for the page continues on a second line; only a name longer than two
lines is shortened with "…".
The CSV and text lines end the way Windows and email programs expect
(CR LF), on every system.

**Bill of Materials** lists components with their quantities, suppliers and part
numbers. A single-body component has one component row. Bodies in the root,
and the bodies of an unstructured component with several bodies, have their
own rows instead; they are not also counted as a component row. Feature-created,
linked and library parts keep their component row, even when made of several
bodies, and purchased items keep their own rows. A component with a part
number of its own (its **Part number** property) is one part too, whatever
its number of bodies: a bearing of nine bodies from Component from Web is one
row, not nine. Remove the part number to list its bodies apart.
Things you buy but do not model, such as grease, paint or hydraulic fluid,
are **purchased items**: **Add Purchased Item…** below the list adds one,
and they are listed after the components
([Purchased items](#purchased-items)).

**Library parts in one row.** Equal parts from a library are one row with
their total quantity, whether you copied the part or inserted it again.
This also holds for a part that moves, such as a valve with a handle: an
open and a closed valve are one row with the quantity 2, and each keeps
its own position. Parts are equal when they come from the same version of
the library, in the same size and with the same designation. An option, or
a dimension you typed that the size leaves free, makes a row of its own only
when the designation names it. A part also gets a row of its own when you give it another
**Part number**, **Supplier**, **Description**, **BOM Structure** or
material, or cut it to another length. Every view of the list, its CSV
file and PDF, and a drawing's Bill of Materials with its balloons follow
the same rule. Profiles and other parts placed with the Build tab keep
their own rows; **Group identical parts** combines them.

**Changed library parts.** A size in a library also sets dimensions that are
not options, such as the head height `k` of a screw. When you give such a
dimension another value, the part is no longer the standard one. Its row is
named after what it was, for example *modified from ISO 4017 M5x20*, and has
no part number, supplier page or supplier part numbers from the library. A
**Part number** you typed stays. Parts with the same changes are one row;
others have their own, also with **Group identical parts** on, and a project
gives them their own part numbers. Set the dimension back to the size's
value, or remove your value, and the standard designation and part numbers
return. A dimension that follows a parameter of the design counts as changed
only while its value differs. Another option, another length of a part cut to
length and **Modeled Threads** are no such change. The same holds for a part
inserted as a copy; MitCad does not compare copies inserted before it kept
the size's dimensions.

Switch on **Group identical parts** to combine separate components and bodies
with equal volume, local-frame bounding-box dimensions and face count, and the
same material. Measurements within 0.000 001 match; a mirrored equal part can
match too. An unsupported measurement leaves the part separate. Hover over a
row to see the names combined into it. The quantity is their total, and the
first part supplies the row's descriptive columns. The option is remembered
for your user and changes only the report: the bodies, occurrences and undo
history stay as they were. Switch it off to see the individual rows again.
Clipboard, CSV file and PDF all use the list as currently shown.
A **Material** property column shows each row's physical material in its actual
placement, including inherited defaults; **Computed/Material** does the same.
A qualified custom field such as **Identity/Material** keeps its own text.

**Kind and BOM Structure.** Type `Kind, BOM Structure` in **Property
columns** to see what each component is and how it enters the Bill of
Materials. **Kind** is worked out from the component's own bodies:
*Sheet part* (a body of the Sheet Parts tab; *Sheet metal* in older
designs and scripts reads the same), *Build profile* (a profile of the
Build tab, cut to length), *Library part*, *Imported* (a body from an
imported file, with no history), *Solid*, *Mixed* (bodies of different
kinds) or *Assembly* (no bodies of its own). The **Kind** and **BOM
Structure** lists above the table show only the components of one kind
or one structure. A drawing's Bill of Materials takes them as columns too, and
sorts by them.

**BOM Structure** is *Purchased* for a library part that is not cut to
length and *Normal* for everything else; choose another in the
component's **Properties…** (the **Bill of Materials** set), and your
choice stays with the design:

- *Normal*: listed, numbered and counted.
- *Purchased*: one line item, bought as a whole: what it holds is not
  listed.
- *Phantom*: a grouping only. It is not listed; what it holds moves up
  to its place, as many times more as it is placed.
- *Reference*: shown for information, without an item number, and left
  out of the quantities, the mass and the volume.
- *Inseparable*: made as one piece (a weldment, say): one item among the
  parts, while the structured view still shows what it holds.

**Manufacturing Method** says how a component is made: *Sheet Metal*,
*Milling*, *Turning*, *3D Printing*, *Injection Molding*, *Cut to Length*
or *Other*. Type `Manufacturing Method` in **Property columns** to see it;
sort, filter and print it as the other columns, and show it in a drawing's
Bill of Materials. *Automatic*, the default, takes what the design already
knows and shows it as *Milling (automatic)*: a sheet metal part, a profile
of the Build tab, a part in a CNC setup, one set up for 3D printing, or one
with a Plastic Rule or a plastic part feature. When nothing tells, or
several things do, the cell is empty. Choose a method in the component's
**Properties…** (the **Bill of Materials** set), type it in the cell, or
choose it in [Manufacturing
Check](modify-features.md#manufacturing-check); it goes with the component
into other designs. A purchased or reference component has none.

**View** chooses how the list shows them: **Every component** as above,
**Structured** (each component under the one that holds it, numbered
`2`, `2.1`, with how many its parent holds) or **Parts only** (each part
once, with how many the whole design needs). Both views add the item
number and each row's mass, an assembly's with what it holds.
**Group identical parts** works in both views too: in **Parts only** equal
parts are one row across the whole design (twenty profiles of the library
in three lengths are three rows, and a bar you made yourself to the same
size and material joins its length's row); in **Structured** equal
components under the same parent are one row, and what an assembly holds
is shown once below it. Rows of different BOM Structures stay apart, and
a Reference never joins a counted row. The item numbers, quantities and
totals follow the grouped rows. A drawing's
Bill of Materials follows the structures too, at **First Level** and at
**Components Only**: a Phantom's components are listed and numbered at
its level, Purchased and Inseparable components are one item among the
parts, and a Reference has no number (`REF` as its quantity) and no
balloon.

**Sorting and filtering.** Click a column's heading to sort the Bill of
Materials by it: the first click sorts A-Z, the second Z-A, and the third
shows the list in its own order again; an arrow in the heading shows the
sort, and only one column sorts at a time. Quantities and masses sort by
their values (Ref after the numbers), item numbers by each of their parts
(`2.9` before `2.10`), and other columns, property columns too, as text
without regard to case, with the numbers in it by their values (`Part 2`
before `Part 10`). Rows that are equal keep their order, and empty cells
come last both ways. In **Structured** the rows under one parent are
sorted among themselves, and each keeps what it holds under it. The
button with a funnel at the right end of each heading (or Ctrl+F in the
table, for the current cell's column) opens a quick filter for that
column: the rows show while you type, as **Find in Design** matches names:
the text anywhere in the cell, upper or lower case alike, with `*` for
any characters and `?` for one. Filters of several columns apply
together: a row shows when it matches all of them. A filtered column's
button is highlighted, and **Showing … of … rows** with **Clear Filters**
beside the lists above the table says how many rows are left. In
**Structured** a row that matches keeps the rows above it, in gray, so
that you can see where it is. The sort and the filters stay while the
list changes (**Kind**, **BOM Structure**, **Group identical parts**, a
cell you set); a column that goes away takes its sort or filter with it.
They change only what the window shows: item numbers, quantities and the
design stay as they are. **Copy as CSV**, **Save as CSV…**, the text, the
PDF and **Print…** take the rows shown, in their order; the Welds table
after it is not filtered. Editing a cell, opening a product page and
**Assign Missing Part Numbers** work on the part the row shows, whatever
its place; **Assign Missing Part Numbers** still numbers every part the
list has, also those a filter hides.

**Editing in the list.** Double-click a **Part Number**, **Supplier** or
property column's cell (or select it and start typing) to set it: the
value goes into the part's **Property Sets…**, as if typed there, one
undo step in the design. A component's value is shared by every place it
is used; a body listed on its own has its own **Part number** in its
Property Sets. A component's own Supplier comes before its library's: the
library's stays in its **Library** set and the **Supplier Part Numbers**
column. A property of a type refuses a value of another type, and the
note below the table says why. Values worked out (Mass, Volume, Kind)
and a library's own data cannot be set; their tooltips say so. A row
that combines several parts cannot be set either: switch **Group identical
parts** off to set them one by one, or, for equal library parts, set the
value in the **Property Sets…** of each. The drawing's
Bill of Materials shows the same numbers; its balloons keep the item
numbers.

**Project scope.** For a design in a project, **Scope** offers
**Project**: the parts of every design of the project in one list, with
a **Design** column first, also of the designs not open. A cell set there
goes into the design that owns the part: in its window when it is open
(undo there, saved with it), else into its file, which is saved as a
version under its edit lock. A design someone else edits, that you can
only read in MitCad Cloud, or whose file is read-only, is listed but cannot
be set; the note below the table names
it. If its save is refused, the design stays as it was and the note says
which design.

**Part numbers.** Turn on **Number parts automatically** under **Part
numbering** in **Project Settings…**, with a **Prefix** (the project's
code, say), a **Suffix** (a version or release) and the **Digits** of the
number: `ACME-0012-A`. Each new part then gets the project's next number
when its design is saved. **Assign Missing Part Numbers** below the Bill
of Materials gives one to every listed part that has none (in the Project
scope, across the project); parts that have a number keep it. A number
typed in a cell or in Property Sets… replaces the one given.

Equal library parts of a design have one number, so they stay one row
([Library parts in one row](#output)): a valve inserted after its equal
was numbered gets the same number when the design is saved, and **Assign
Missing Part Numbers** gives a row of several equal parts one number for
all of them. If equal parts already have different numbers, a part
without one takes the number that most of them have. MitCad does not
change a number you typed. To keep one of the parts in a row of its own,
type another number in its **Property Sets…** after the others have
theirs.

While the project numbers its parts, a number another part of the
project already has is refused, and numbers given to more than one part
are named in the note and shown bold. Changing the rules leaves the
numbers given as they are; the sequence goes on from where it was. Each
assignment is recorded as a version of the project, so two people never
get the same number: a second assignment made elsewhere at the same time
meets a conflict when it syncs, which Sync reports.

**Sheet Parts** (the tab after Bill of Materials) lists every sheet
part with its quantity, thickness and material, and its flat blank: the
width and height of the Flat Pattern's outline, its area and how many
bends it has. A part whose Flat Pattern cannot be made says why in the
last column. Copy, save and print it as the other tabs. **Add All to Cut
Sheet** puts the Flat Pattern of every part, as many as the design has,
on a new cut sheet or on the one chosen in **Cut sheet**, in one undo
step ([Cut sheets](outputs.md#cut-sheets)).

**Print…** (or Ctrl+P) in either window prints the tab shown as its PDF
lays it out: the same rows on each page and the same column widths, on any
printer. The system's print dialog chooses the printer, the paper
and the copies.

### Piping

**Piping** (Piping group) builds a line of pipes and fittings from your
component libraries, end by end. The Build tab has this group when a
library for it is on your computer or when MitCad Cloud lets you download
one.

You choose how the line is made, and then you click the ends. MitCad takes
the size, the depth and the length from what you click.

#### Build a line

1. Select **Piping**. The panel opens, and the view marks the free ends of
   the pipes and fittings that are in the design.
2. Select the **Material**, the **Joint** and the **Shape**. The panel shows
   only what your libraries have: the joints that they have in the material,
   and the shapes that they have with the joint. On an end that you clicked,
   it shows only what goes there. Hold the pointer over an
   icon to see its name.
3. Click where the component goes: a free pipe end, a round end or a hole of
   any body, or a flat face. The component shows in its place, in the size of
   that end. If you click nothing, the component goes to the origin.
   On a pipe that comes from no library, such as one of an imported model,
   click its side or any part of its end.
4. Press Enter, or click **Place**. MitCad selects the next free end. After
   a tee, this is the end of its run.
5. Select the next shape and press Enter again, or click a different end.
   Shift+click an end to place the component at once.
6. Press Esc when the line is complete.

Each component is an ordinary library component with a joint to the end that
you clicked. One Undo removes it.

When you start on an end before you choose, the panel takes the material and
the joint from that end. What you select yourself stays. If the libraries
have nothing for a combination, the panel goes to the nearest choices that
are possible and shows them.

#### The choices

- **Joint**: **Threaded**, **Press**, **Welded** and **Flanged**, and other
  joints when your libraries have them. It is the joint of the end that
  connects. On an end that you clicked, you can also select the joint that
  the line continues with: **Press** on a threaded end shows the fittings
  that have a thread and a press end.
- **Other End**: **Inside** or **Outside**, two icons. **Inside**: the other
  end takes the next component inside it, as an internal thread or a socket
  does. **Outside**: it goes into the next component, as an external thread
  does. The panel shows it only when there are both. A reducing nipple is
  under **Reducer** with **Outside**, and also under **Nipple**.
- **Size**: the size of the end that you clicked, or else the size that you
  used last. A size that you select stays.
- **Component**, **Supplier** and **Standard**: shown when more than one
  component fits. The button beside **Component** opens the
  [component picker](libraries.md#component-picker). A component that you
  select stays until you place it or select another material, joint or shape
  that it does not have. If it does not fit the end that you click,
  MitCad does not put another one in its place: the panel tells you why, for
  example that the threads do not go together, and **Place** is off. Select
  another component, or click a different end.
- **Connected End**: the end of the component that goes to the end that you
  clicked. For a component with two ends, the button turns it round. With
  more ends, select one from the list. **F** with the pointer over the view
  does the same. A reducer shows its sizes in both directions, and turns
  round when the size that you select needs it.
  With a tee, the line can thus go on from its branch. Another component
  starts from its own first end that fits.
- The other options of the component, for example its wall, the form of a
  flange's face or the second size of a reducer. They are in the order in
  which they decide one another. The panel does not ask for a value that
  follows from the others, for example the insertion depth of a reducer's
  small end.

A component that you weld to a pipe takes the wall of the pipe: an elbow on a
pipe with a wall of 6.3 mm also has a wall of 6.3 mm. A wall that you select
yourself stays for this component.

Two ends fit when their joint, size and sides agree. If they do not, the
panel tells you why and **Place** is off. Welded ends of the same outside
diameter with different walls fit, with a warning. You see the warning when
you select a different wall or when no library has the wall of the pipe.

#### Angle, depth and length

- **Rotate** turns the component about the line. The arrows of the field, the
  mouse wheel in the field and the ring in the view turn it in steps of
  45°. Hold Ctrl (Option on macOS) for steps of 5°. You can also type an
  angle. Between two flanges, a step is one bolt hole, so that the holes
  always meet.
- The depth has the name that the joint gives it: **Gap** for a thread,
  **Insertion Depth** for press, solder, compression and push-fit joints and
  for sockets, **Root Gap** for a butt weld, and **Gasket** (the thickness)
  between flanges. Leave the field empty for the value of the component.
- **Length** is the length of a pipe from end to end. Type it, or drag the
  arrow at the pipe's free end. **To Next**, the button after the field, makes
  the pipe go to the next free pipe end or flat face on its axis.
- **To** makes a pipe go to a different free end or to a flat face. Click
  **To**, and then click the end or the face. An end must point at the pipe.
  MitCad calculates the length, with the depth in that end included. When the
  end or the face moves, the length follows.
- **Allowed Angle** shows when **To** is an end. The end can be a little off
  the pipe's axis: the pipe goes straight to it and stands at a small angle
  in its two joints. The other components do not move. The panel shows the
  result, for example *6 mm aside, 0.3° in the joints*. The limit is 1° in
  each joint, and 0° for welds and flanges. Type a different limit up to 10°,
  or 0 to accept only an end on the axis. If the end is too far aside, the
  panel tells you how far and in which direction. If the end moves later, the
  length and the angle follow, and the joint shows a warning when the angle
  is more than the limit.

#### Flanges and welds

- **Matching Flange, Gasket and Bolts** places the second flange, the gasket
  between the flanges, and a bolt and a nut in each hole, with a washer under
  the nut if a library has one. The bolts, the nuts and the washers come from
  the component libraries on your computer, for metric flanges and for inch
  flanges. If no library has the bolts or the nuts, MitCad places the others
  and tells you what is missing. A loose flange, which turns on its collar,
  gets the same. A flange without a free face for another flange gets
  nothing, and MitCad tells you so.
- **Weld Seam** makes the weld at a welded joint as a
  [weld](#welds) of the design. A butt weld fills the root gap, so with a
  root gap of 0 there is no weld seam. The seam also joins two equal
  components, for example two elbows one after the other. A flange or a
  socket that a pipe goes into gets a fillet weld round the pipe, also when
  its bore is wider than the pipe.

Both are off until you select them. MitCad remembers your choice.

#### Threads

**Modeled Threads** shows for a component that has threads. Select it to cut
the grooves of the threads into the body, for example for 3D printing. When it
is off, a thread is shown as rings. The choice stays for the next components
of the line, and you can change it later with **Edit Piping…**.

#### Change a pipe or a fitting

Double-click a pipe or a fitting in the view, or select **Edit Piping…** in
its menu. The panel opens with its choices. Change the size, the shape, the
angle, the depth or the length, and click **OK**. The components at its other
ends stay joined and move with it. If an end does not fit after the change,
MitCad names the component there and leaves it joined.

The weld seams follow the change. A seam fills the new root gap, and it is as
thick as the thinner wall. If you change the size of a weld yourself, your
size stays. With a root gap of 0 there is nothing to fill: the seam shows an
error, and MitCad tells you its name. Type a larger root gap and the seam is
there again.

The bolts of a flange do not change with the size of the flange. Replace them
yourself.

In the **Bill of Materials**, each pipe has its size, its material and its
length. The **Cut List** has a row for the pipes of each size and length.

In the timeline, each pipe or fitting is one icon, *Piping Press elbow*, with
its joint, its length to an end, its welds and the bolts in its holes. Click
or double-click the icon to change the component in the panel. Delete on the
icon removes the component with all of these.

#### Valves and other components

**Piping Component** (Piping group) places what the **Shape** row does not
have, such as a valve or a pump.

1. Select **Piping Component**. The library window opens and lists the
   components that have a pipe end. To see all components, clear **Only
   components for pipes**.
2. Select the component and click **Insert**.
3. Click the pipe end where it goes, choose its size and options, and click
   **Place**.
4. Select **Piping** and click the free end of the component to continue the
   line.

#### Libraries for piping

Some of the libraries are for the subscribers of MitCad Cloud (see
[libraries](libraries.md)). If a component's library is not on your computer,
MitCad asks you before it downloads the library when you place the component.
A library that is on your computer continues to work after a subscription
ends. A design with these components opens on every computer, and you can
edit it with the other commands.

### Delete components and Build operations

**Delete** is the last button of the Build tab. It deletes several things in
one step: components, bodies, and what the Build tools made.

1. Click **Delete**. What you have selected is picked at once.
2. Choose what your clicks take in **Pick**:
   - **Components**: a component with its bodies. A profile or a panel of the
     Build tab takes its screws, nuts, holes and end caps with it. What was
     placed on it or joined to it stays where it is, with everything joined
     to that.
   - **Bodies**: one body. Its component stays.
   - **Build Operations**: what a Build tool made. What it was made on stays
     as it was before.
3. Click what you want to delete. The view marks the whole thing that a click
   takes. Click a picked thing again to leave it out. You can change **Pick**
   at any time, because what you have picked stays picked. Clicks in the
   Browser and in the timeline pick too.
4. Click **OK**. Everything goes in one step, and one **Undo** brings it all
   back. **Cancel** or Esc leaves the design as it was. Shift+click **OK** to
   delete and to keep the panel open for more.

MitCad draws what goes in full red with a strong outline, whatever its own
color is. A mount without holes and screws has nothing
of its own to color, so red lines through the mounted component show it. The
component itself stays. The panel lists your picks, each body with its
component. To leave one out, click its row and then **✕**. Point at a row to
mark it in the view.

Under the picks, **Also Deleted** lists what goes with them, for example the
screws of a connection or a feature that uses a deleted body. **Stays** lists
what stays and changes, for example a profile whose length followed a deleted
one. It also lists what you cannot delete here, with the reason. A component
inside a linked design is one of these.

**Build Operations** takes these:

| Click | What goes | What stays |
|---|---|---|
| A connector, its screw or its hole | The connection with its connector, screws, nuts, holes and end machining | The profiles, and a hole that another connection needs |
| A screw that **Fasteners** put on a connector | The connector's screws and nuts | The connector |
| A mounted component | The mount with its holes and screws | The component, where it is |
| An end cut to a miter or to another component, or coped | The cut | The profiles, with square ends |
| An end cap, a weld or a wood joint | The cap, the weld, or the joint with its cuts | The components |
| A frame plate or one of its bolts | The plate with its bolts and holes | The profiles, as long as before |
| A component of a frame, wall, floor, spacing set, cabinet, gear drive or pipe line | All of it | The sketch, and what it stands on |

When several operations meet where you click, the click takes the smallest
one. A whole frame comes last. To choose another one, press and hold the mouse
button: a list shows all the operations there by name. To take away one mount
of several, choose it in that list, or show the cell's mounts in the timeline
and click one.

A plain profile is not an operation. Choose **Components** to delete it.

### Purchased items

Some things a design needs cannot be modeled: grease, paint, hydraulic
fluid, a tube of glue, cable ties. A **purchased item** is a row of the
Bill of Materials for such a thing, with a designation, a quantity, a
supplier and a part number, and no geometry.

**Add Purchased Item…** adds one. Find it with Command Search (type
*purchased*, *grease* or *paint*), or use the button below the Bill of
Materials, the menu of a row of that list, or the menu of the Browser's
**Purchased Items** folder. The dialog has:

- **Designation**: what the row names. A mass or a volume goes here too,
  such as *Grease EP2, 400 g cartridge*: the quantity is always a count.
- **Quantity**: how many, a number without a unit, or an expression of the
  design's parameters (`Cells * 4`, `if(Magnets; 8; 0)`). A quantity of 0
  leaves the row out of the list.
- **Length** (optional): the length each piece is cut to, for a pin or a
  rod; the row then reads *Hinge pin, 98 mm*.
- **Supplier**, **Part Number** and **Product Page** (a web page, opened
  from the Bill of Materials).

**Add** adds the item as one step of Undo. When the design cannot take it,
for example a quantity with a unit or a designation it has already, the
dialog says why and stays open.

The items are listed after the components in the **Bill of Materials**
window (as *Purchased* in BOM Structure), in a drawing's Bill of Materials
table, and in Copy as CSV, Save as Text… and Save as PDF…. In the window you
can type a new designation, quantity, supplier or part number into an
item's cell; the row's menu has **Edit Purchased Item…** and **Remove
Purchased Item**. The items a component brings from the design it was
inserted from are shown too, but are changed in that design: their cells
cannot be typed in, and their tooltip says where they come from. A copy
of such a component made with Paste New lists the same items.

The Browser lists the design's items in its **Purchased Items** folder, the
last row under the design, apart from the modeled parts and in a dimmer
text color, each with its quantity when it is more than 1. Double-click an
item to edit it, or select it and press Delete to remove it. The folder is
not there while the design has no purchased items.

### Ordering from a design

**Order List…** in the **Bill of Materials** window makes an order for one
supplier from the parts the window shows. The filters, the view and the
**Scope** apply: with **Project** the parts of every design of the project
are ordered together.

1. Choose the country and the shops you buy from in **Preferences ›
   Suppliers** ([Your region and shops](libraries.md#your-region-and-shops)).
   The product pages are your region's.
2. Open the **Bill of Materials** and select **Order List…**.
3. Choose the **Supplier**. The list starts with your shop, or with the
   supplier that sells the most of the parts when you have checked none.
4. Choose an article for each part that shows **Choose…**. If the list has
   a **Packs** column, type how many packs to order of each article whose
   field is empty.
5. Select **Copy** or **Save as CSV…**.

The list has one line for each article: its part number as the supplier's
shop writes it, the designation, the material, the pieces and the product
page (double-click to open it). The pieces are what the whole design needs,
also when several components use the same article. Screws of one size in
two materials are two articles, so two lines.

**A supplier that sells by the pack.** With some suppliers a part number
means a pack, not a piece. A line above the list then says so, and the list
has a **Packs** column beside the pieces you need.

- If **Pieces in Pack** of the article is in your
  [My Part Numbers](libraries.md#my-part-numbers), MitCad fills in the
  packs: 25 pieces in packs of 10 are 3 packs. You can type another number
  over it.
- If not, the field is empty. Look up on the product page how many pieces a
  pack has, and type the number of packs.

An article without packs is not ordered, and the text under the list counts
them; MitCad never orders the number of pieces as packs. If you clear a
field, its article is not ordered. MitCad fills the field in again from My
Part Numbers when the list is read again: when you choose another supplier
or an article, or open the window again.

The packs you type stay while the window is open. If the number of pieces
changes, they are not used, and the field is filled in from My Part Numbers
or is empty again. McMaster-Carr sells this way.

**A part with several articles** of the supplier comes first in the list
with **Choose…** in place of its part number. It is not ordered until you
choose. The choice is one step of Undo and is saved with the design, in the
component's Property Sets (**Order Articles**); **Choose Again** at the end
of the same drop-down takes it back.

**A component of your own** is in the list when you give it the
**Supplier** and the **Part number** in its Property Sets or in the Bill of
Materials. They come before the library's articles. A part number without
a supplier is taken as your own numbering, not as an article. Purchased
items with a supplier are in the list too.

**Parts not ordered.** Purchased parts that the supplier does not sell are
listed below with the reason, so that none is forgotten. Choose another
supplier to make a list for them. Build profiles are there too: they are
cut to length, so their pieces are not a number of articles; order them by
the stock lengths of the **Cut List**. When their ends have the supplier's
machining codes, the text under the list says which and how many, and so do
the copied text and the CSV file.

The copied text and the CSV file have a heading row and the columns Part
Number, Pieces (**Packs** for a supplier that sells by the pack) and
Designation; the last rows say how many parts and articles were left out.
The part numbers keep their leading zeros and double spaces. If a
spreadsheet drops the zeros, import the file with the part number column
as text.

When a supplier's web shop reads a file whose form MitCad knows, the
window also has **Save for Upload…**, which writes that form, in several
files when the list is longer than the shop accepts in one. No supplier's
form is offered yet: before you upload a list made by hand, check whether
the shop counts pieces or packs.

### Timber

The **Timber** group has three tools, split by what they build:

- **Timber** for loose members
- **Wall** for wall frames ([Timber frames](#timber-frames))
- **Floor / Roof** for floors, ceilings and roofs ([Timber
  frames](#timber-frames))

Each tool places members of the timber selected in its Component tile. The
component and the fastener that you selected last carry over from one tool
to the next. Each tool keeps its own other selections.

The standard parts library has metric timber (sawn, planed and
dimensioned, named thickness by width in mm: 48x98) and US dimensional
lumber in nominal inch sizes (**Dimensional lumber (inch)**, 1x2 to 6x6).
Type a nominal size such as `2x4` in the picker's search to find it. A
nominal size is a name: the member is made at its actual surfaced size,
so a 2x4 is 1-1/2 x 3-1/2 in (38.1 x 88.9 mm) in an inch design and in a
metric one. You choose its length as for other timber, typed or from
its stock lengths (8 to 20 ft). The cut list shows the nominal size
(`2x4`) in its Nominal column and the actual size beside it in the
design's length unit: `1.5 × 3.5` under **Actual (in)** in an inch design
(`1 1/2" × 3 1/2"` when the design shows fractional inches), `38.1 × 88.9`
under **Actual (mm)** in a mm design.
The lumber comes with version 2.13.0 of the parts library. If the
picker lists only metric timber, select **Tools › Libraries › Library
Sources…** and click **Fetch**. Then the pickers read the newest
version.

The **Timber** tool's **Mode** buttons select how it places a member:

- **On a member** (the default): on a member's side or end, or on a
  plane
- **Spacing**: a row of members
- **Two points**: a member between a start and an end
- **Along an edge**: a member along a straight edge, on the face beside
  it

In **On a member** mode, Timber places a member as Profile places a
profile, with the length you typed last.

In **Spacing** mode, Timber makes a row of members. *Spacing On* sets
where the row goes:

- *Between two members* (studs, joists): the row goes on one member's
  side, and each member reaches the other
- *Over the supporting faces* (deck boards, battens): the row runs along
  the **Supporting Faces** you select, such as the joists' top faces,
  and each member goes across all of them

**Spacing** is a center distance or a gap between boards. A center
distance is for studs, joists and rafters (400 mm). A gap is for a deck,
a fence or cladding (5 mm). With a gap, **Last Board** sets the result:
MitCad cuts the last board to what is left, or spreads the gaps evenly.

In **Two points** mode, **Start** is a plane or a face the member lies
on, or another member. Another member's ends, sides and center lines
snap. **End** is where the member ends. MitCad moves the end onto the
start's plane. Shift+click places the member.

In **Along an edge** mode, the member runs along a straight edge and
lies on the face beside it, such as a batten along a plate's edge. Select
the **Edge** and the **Face**. The face sets which side of the edge the
member is on. If you select the face first, MitCad selects its straight
edge nearest to where you clicked. The member runs the whole edge, and
its side is flush with the edge. Four values move it, and each can be an
expression:

- **Inset**: across the face, away from the edge. 0 is flush; a negative
  value moves it out over the edge.
- **Start** and **End**: along the edge at each end. A positive value
  makes the member shorter; a negative value makes it run past the end.
- **Lift**: up from the face. 0 puts it on the face.

The preview shows the member as soon as the edge and the face are
selected. The member follows the part: when the part's length, width or
thickness changes, the member moves and changes its length, and it keeps
its offsets. MitCad refuses a curved edge. To change a placed member,
double-click its feature: its panel changes the edge, the face, the four
values and Lie in one step.

Until you click what a mode needs, such as the start, the end, the edge
or the faces, the panel only says what to click next. This is a hint, not
an error, and **Place** stays off until the click.

**Lie** lays a member placed by two points, along an edge, over faces or
on the ground. *Flat* puts its thinner side across the plane it lies on.
*On edge* puts the wider side across it. Tab turns it.

**Spacing Set** (Modify) changes a row afterwards. Select one of its
members. Change its distance, count or the members' size. MitCad lays
the members out again.

Until you pick a member, the panel only says what to pick. This is a
hint, not an error, and **OK** stays off until the pick. Timber Frame,
Fasteners, Swap Fastener, Length, Ends, Rotate 90°, Flip and Placement
wait for their first pick the same way. Only a pick the command cannot
use, such as a member of no set, shows an error.

### Timber frames

**Wall** and **Floor / Roof** make a whole frame in one step. The frame
uses the timber selected in their Component tile. Each tool shows only the
inputs of what it builds. Floor / Roof selects between a floor and a
roof with its **Kind** buttons at the top. It starts with the kind that
you used last.

A **Wall** starts and ends where you click. Click where the wall's center
line starts and ends. For the first wall, you can press Enter instead.
Then the wall runs from the origin, with **Length** along **Direction**.
After **Place**, the panel keeps its values. But it shows no wall until
you click where the next wall starts. Until then the panel only says
where to click, as a hint and not as an error, and **Place** stays off.
Give the wall's **Height** and the
studs' **Spacing** (600 mm). The wall gets a bottom plate and a top
plate. If you select it, it gets two top plates. It gets studs at the
spacing from its start, and one stud at each end.

**Openings** opens the Openings window beside the panel. The window is
described below. Each opening gets king studs, a header, a window's sill
and cripple studs.

A wall can join another wall frame. Click the wall's start or end on a
member of the other wall frame. At that wall's end, the junction is a
corner. Along that wall, it is a T-junction. The other wall runs through
and gets the extra studs. This wall stops at its face.

A wall that you start with a click on another wall's side runs square
to that wall. A click near that wall's end snaps the new wall flush with
the end, a clean corner. A click near the middle centers the new wall.
**From** (End A, End B or Middle) and **Offset** show where the wall
went, and the view marks *End A* and *End B* of the wall you clicked.
When you type them, the wall moves. Offset 0 is flush with that
end, or centered. Without an End click, **Length** *Auto: to the wall it
meets* ends the wall at the first wall frame or other face that its run
reaches. The wall then butts against it. An End that you click has
priority. When you type a Length, Length changes to *Typed length*. The
panel shows what the run met and the length of the wall. It also shows
them when MitCad cannot make the wall.

A plate that is longer than the longest timber is made of pieces. The
pieces are butted end to end, and each joint is over a stud. Where no
stud is near, MitCad adds a backing stud. With two top plates, the
joints are one stud spacing apart. The panel lists the joints, and the
cut list shows the pieces.

A **Floor / Roof** frame of Kind **Floor or ceiling** fills a rectangle.
Click two opposite corners, or give Length and Width. The frame gets rim
joists all round and joists at the spacing (400 mm). It gets a row of
**Blocking** if you want it. MitCad frames stair **Openings** (in the
Openings window) with doubled trimmers and headers.

A **Floor / Roof** frame of Kind **Roof** goes on two walls. Click a
member of each of two parallel wall frames. Select **Gable** or
**Mono-pitch**, the **Pitch** and the **Overhang**. The roof gets
rafters at the spacing (600 mm). The rafters are plumb cut at their
ends. MitCad notches them with a birdsmouth over each wall's top plate.
A gable roof also gets a ridge board.

**The Openings window.** The **Openings** window lists a wall's windows
and doors as rows. Each row has these fields:

- **Kind**: Window or Door
- **From**: End A, the wall's start, or End B, its end
- **Offset**: to the opening's near side
- **Width**
- **Height**
- **Sill**: a window's height above the wall's base

A floor's openings have **Offset Along** and **Offset Across** (from the
floor's first corner), **Width** and **Length**. **Add Window** and
**Add Door** add one opening after the last one. **Remove** takes the
selected opening away. The preview follows each change. Enter or Tab commits a
field. The selected opening is marked in the view. Some rows cannot be
framed: an opening outside the wall, one that overlaps another one, one
too near the wall's end studs, or one whose header is above the top
plate. Such a row says why on the row.

At the top of the window, **Non-load-bearing (partition)** is the
default for a new wall. It frames each opening with one header that lies
flat between its king studs, and no trimmer studs. **Load-bearing** adds
trimmer studs beside the king studs. The trimmer studs carry a header on
edge. A wall made before this selection existed stays load-bearing.
Timber Frame (Modify) opens the same window for a wall or a floor that
is already placed.

**The right-click menu.** The view's right-click menu offers the Timber
tools under **Build**. On a member's face, it offers Timber (the member
goes on that face) and Wall (the wall starts there). With members of
two wall frames selected, it offers Floor / Roof first. Floor / Roof
then starts as a roof on those walls.

With **Fasteners** checked, wood screws or nails go into each junction
of the frame. These options set them:

- **Fastener**: its picture opens the component picker with the library's
  wood screws, ring nails and structural screws
- **Size**: *Auto* sizes them from the members, or select a size such
  as 5.0x90 or a nail's 3.1x90
- **Count**: the count at each junction (2)

The first time, the fasteners are two of the library's countersunk wood
screw. They are sized from the members and driven flush with the wood.
The pan-head connector screw is for metal connectors: it fixes them. The
Timber tools remember your selection. Timber's **Spacing** has the same
**Fasteners** row. It is off at first. When it is on,
MitCad fastens each member of the row to the members it stands on,
reaches or crosses.

**Swap Fastener** (Build, Connect) changes the fasteners you selected
into another fastener or size, where they are, in one undo step. It is
also in the view's right-click menu under Build when fasteners are
selected. Wood screws and nails become another wood fastener. A
connector's nuts and screws become another of their slot system. The
status bar shows the warnings for the new size (too short, too near an
edge or an end).

The preview shows the members and counts them. It shows any warning, for
example a ridge board too shallow, or a birdsmouth too deep. Every member
is an ordinary Build component. It shows in the cut list with the other
timber, grouped by size.

**Timber Frame** (Modify) changes a frame afterwards. Select one of its
members. Change what Wall or Floor / Roof showed for it: its length,
height, spacing, openings, or a roof's pitch. Or change the members'
size. MitCad lays the frame out again in one step. An undo takes it
back. A roof on a wall follows the wall.

The Build commands work through live MCP as the other panels do
([docs/mcp.md](../mcp.md)). The model's commands behind them are in
[reference/build.md](../../core/model-api/src/reference/build.md), *Build: profile
assemblies*.
