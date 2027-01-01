This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Browser, timeline and parameters

The Browser shows the structure of the design. The timeline shows its
features in the order of their construction. The parameters hold the
values that the sketches and features use. This chapter tells you how
to read and change each of them.

### Browser

The Browser is a tree. It shows these rows:

- Design Settings (the unit, [Export on Save](files-and-projects.md#export-on-save))
- Named Views
- Origin
- The root component
- Every occurrence with its bodies, sketches and construction geometry

**Opening and folding rows.** A row with rows under it (a component, a
folder, a feature with rows under it) has an arrow before its icon.
Click the arrow, or the space just before it, to open or fold the row:
when you point there, a light box shows how far the click reaches. You
can also right-click the row and choose **Expand** or **Collapse**: this
opens or folds only that row. With the keyboard, click a row in the
Browser and press the Right Arrow key or the plus key (+) to open it, and
the Left Arrow key or the minus key (-) to fold it; the plus and minus
keys of the number pad do the same. While you rename a row, + and - are
only characters of the name. A row without rows under it has no arrow.

MitCad remembers which rows you opened and folded in each saved design,
and which groups and mounts you folded or opened in the timeline. When
you open the design again, also after you restart MitCad, the rows, the
groups and the mounts are as you left them. If somebody changed the design meanwhile, new rows open in the
usual way. MitCad keeps this on your computer and not in the design's
file: a person you share the design with does not get your folded rows.

In the Floating layout, the arrow in the title of the Browser's card folds
the whole card to its title. MitCad remembers this too, for all designs.

**Finding a sketch.** Move the pointer over a sketch's row and the view
draws that sketch's curves and points in the hover color, seen through
the bodies, also when the sketch's light bulb is off. Sweep the pointer
down the Sketches folder to find a sketch without clicking each row. A
sketch inside an occurrence is drawn where that occurrence is; a sketch
that failed or is rolled back is not drawn. Nothing is selected or shown
for good: the drawing goes when the pointer leaves the row.

**Body icons.** The icon of a body's row shows what the body is made of:
a cube for a solid, a single curved sheet for a surface body (faces
without a closed solid: an extrusion with the surface option, the Surface
commands, an imported sheet) and a lump of triangles for a mesh body (an
STL or OBJ file, a scan). The pointer's tip over the row says "a surface
body" or "a mesh body" too. The icon follows the body as it is now: when
a Stitch closes a surface body into a solid, its row shows the cube; Undo
gives it the sheet again. The rows of bodies in a construction set or a
selection set have the same icons.

**Component colors.** A narrow colored bar at the left of a row shows
which component the row belongs to. It is the color that the
component's features have in the timeline, and the color of the
component in **View › Component Colors** and in the section caps. The
rows of the root component have the default orange. A component, each
of its occurrences and every row inside them (its bodies, sketches,
construction geometry and joints) have the same bar, so you can see at a
glance which component a body is in. A component that you placed
several times has the same color for each placement. The bars change at
once when you add, delete or rename a component or move an occurrence
into another component. Design Settings and Named Views have no bar.
With the component color palette **None** (below), no row has a bar.

**Choosing a component's color.** MitCad gives each component a color
automatically, by its place among the components. To give a component
another color, right-click it in the Browser and open **Color**: the
submenu shows the eight colors of the component color palette as
swatches, the automatic one marked *(automatic)* and the one chosen
checked. Pick one, and the component's Browser rows, its timeline band,
its rows in the History list and the timeline's search, its bodies in
**View › Component Colors** and its section caps all take it at once.
**Reset** gives the component its automatic color again. The choice is
saved in the design with the component: it stays when you rename the
component, close the design and open it again, and Undo takes it back.
A color chosen on a linked design or on a component inside it stays
through **Update Link** and **Update All Links**; only a component that
the update removes, because its file no longer has it, goes with its
color. All the variants of a component (one row in the Browser) share one
color. The root component keeps its orange.

**Component color palettes.** **Preferences › Appearance › Component
colors** chooses the palette the components' colors come from, for
every design and every window at once:

- **Default**: the colors components have always had.
- **Deuteranopia**, **Protanopia** and **Tritanopia**: eight colors that
  stay distinct with little or no green, red or blue sensitivity.
- **Monochrome**: eight colors that differ in lightness, so that they
  stay distinct without telling hues apart.
- **Custom**: eight colors of your own.
- **None**: no component colors in the Browser and the timeline. The
  Browser's rows have no colored bar, the timeline's features no colored
  band, and the History list and the timeline's search show no component
  color. **View › Component Colors** and the section caps still show
  the components in the Default colors. A color you chose for a
  component stays saved in the design and shows again when you choose
  another palette. The swatches are disabled while None is chosen.

The pre-made palettes have a darker value of each color on a light
theme and a lighter one on a dark theme (the 3D view follows its
background), so that every bar and band stays clearly visible. The eight
swatches beside the palette show its colors. Click a swatch to choose
another color for it: the palette becomes Custom, starting from the
colors shown. Custom keeps your colors when you choose another palette
and when MitCad starts again. A color chosen for a component is a place
in the palette (one of the eight), so it follows the palette you
choose. **Restore Defaults** chooses Default and keeps your Custom
colors.

The eye before the icon of a row shows and hides that row. You can undo
a change of the eye. A hidden row has a gray name and a faded icon, so
that it stands apart from the shown rows. In the Docked layout the gray
is much dimmer than a shown name; in the Floating layout it stays closer
to a shown name's color, so that it still reads on the card, which lets
the view show through. A rolled-back or suppressed feature's row looks
the same. A sketch hides by itself when a feature first uses
it. The sketch shows again when you delete the last feature that uses
it. The eye has priority over this automatic behavior until another
feature starts to use the sketch: if you show a used sketch with its eye
to pick more of it, it hides again when the next feature, such as a second
**Extrude** of another of its profiles, starts to use it (undo shows it
again with the feature undone). Changing a feature that already uses the
sketch keeps it shown. To keep a sketch
shown when a feature starts to use it, set **Hide a sketch when a
feature uses it** in **Preferences › Sketch** to **None**: the sketch
keeps its eye on until you hide it. Choose **Non-construction features**
to keep a sketch shown while only construction features use it, such as
**Helix Curve** or **Plane Along Path** (the features of the Browser's
Construction folder); the sketch hides when another feature, such as
**Extrude**, starts to use it. **All features**, the default, hides a
sketch at its first use. This changes what happens from then on only:
sketches that are already hidden stay hidden. A 3D sketch
stays shown when a Pipe or a Sweep uses it, so that you can see and edit
the route. A sketch that you project or intersect into another sketch
stays as it is, so that you can pick more of its curves in the same
**Project**. A planar sketch's menu also has **Show Dimensions**, a check
item that draws the sketch's dimensions in the view while the sketch is
shown and not open (refer to the sketch palette's options in
[Sketch mode](sketches.md#sketch-mode)).

**The eyes of the folders.** Each component's **Bodies**, **Sketches**
and **Construction** folder has an eye of its own. Turn it off to hide
everything in the folder: the rows turn gray, and their own eyes stay as
they are. Turn it on again, and each item shows by its own eye. So the
sketches that you hid one by one stay hidden when you show the Sketches
folder again. You can still click the eye of an item while its folder is
hidden: the change shows when you turn the folder on. A body that
follows **Show When** keeps its condition. Each click of a folder's eye
is one Undo step (**Hide Sketches**, **Show Sketches**). The design saves
the folders' eyes, as it saves **View › Show**: everyone who opens the
design sees the same, also in a project, where a change of them is a
change of the design that Save records as a version. A design saved
before keeps every folder on. To turn on or off the
eyes of all the items in a folder, right-click the folder and choose
**Show All** or **Hide All**; Show All also turns on the folder's eye.

**Hide All and Show All for the design.** Right-click the top row of the
Browser and choose **Hide All** to turn off the eyes of the design's own
bodies and of the components at the top level, in one undo step. The
eyes of what is inside a component stay as they are. So after Hide All
you can show a few items with one click each, and **Show All** brings
back the top level while the bodies and components that you hid inside
a component stay hidden. Show All also turns on the eye of the design's
Bodies folder. A body or a component that follows **Show When** keeps
its condition, and the status bar names it. A linked design is one
component here: it is shown or hidden as a whole. The origin,
construction geometry, sketches and joints are not changed; for
sketches, use **Sketches › Show All Sketches** or **Hide All Sketches** in
the same menu. To hide everything but a few items without changing their eyes,
select them and choose **Isolate**.

**Show everything, also inside components.** Right-click the top row of
the Browser and choose **Show All, Including Nested** to turn on the eyes
of every body and component in the design, however deep they are. In the
menu of a component's row, the same entry shows that component and
everything in it. If a component above it is hidden, that one is shown
too, but the other hidden items in it stay hidden. Hidden Bodies folders
are turned on as well. Each use is one undo step. Items that follow **Show
When** keep their condition, and the status bar names them. A linked
design is shown as a whole, and what is hidden inside it stays hidden,
whether you hid it here or in its own file; click its own eye to show
it. If a component is placed more than once, its bodies are shown in every
place. The command is also in the command search, for the whole
design, and you can give it a key in **Tools › Keyboard Shortcuts**.

**Invert Visibility.** To look at what you hid, use the command **Invert
Visibility** (in the command search, or with a key that you give it in
**Tools › Keyboard Shortcuts**). It works on the active component: its
own bodies and the components placed directly in it, as Hide All does
for the top level. The hidden ones are shown and the shown ones hidden,
in one undo step. Use it again, and every one of them gets back the eye
it had before, also an eye that you clicked in between. If some items
were isolated, the isolation ends while the hidden items are shown and
comes back with the second use. A body or a component that follows
**Show When** keeps its condition, and the status bar names it. If you
undo the inversion, the next use inverts again.

The **Annotations** folder has the same eye, and so has each annotation
under it ([how each is
shown](modify-features.md#inspect-measure-annotations-and-section-analysis)).
Turn the folder's eye off to hide all the
design's annotations in the view; they can then not be clicked or
dragged there. The annotations that you hid one by one
stay hidden when you turn the folder on again. The row turns gray while
the view shows no annotation. Each click is one Undo step (**Hide
Annotations**, **Show Annotations**), and the design saves it. Drawings
are not changed by it: they bring in the annotations that are shown in
the Annotations window. *View › Export Snapshot* is a picture of the
view, so it has no annotations while the folder is off.

An annotation is drawn only while the view shows the bodies it points
at. Hide a body, hide a component, or use **Isolate**, and the
annotations on the bodies that disappear disappear with them. They
come back when the bodies come back. A dimension between two bodies
needs both bodies. A note on one placement of a component follows that
placement. Annotations on the origin's planes and axes are always
drawn. While you edit a feature, the view shows only the annotations
on that feature, as they were when you started the edit, and the
annotations that are on no feature. The other annotations come back
when you click OK or Cancel. None of this changes the annotations' own
visibility in the Annotations window, or what drawings bring in.

While **Isolate** is on, the eyes of bodies and components show what
the view shows. A row that only Isolate hides has a dimmed, closed eye.
Click it to show that body or component as well: it joins the isolated
items. Click the eye of an item that you added this way to hide it
again. Neither click changes the item's own visibility, and each is one
undo step. Click the closed eye of an item that you hid yourself to
show it and add it to the isolated items in one step. **Unisolate**
shows every item again as its own visibility says.

The row of each component that you isolated yourself has a small filter
icon in the accent color just left of its eye (tooltip **Isolated
component**), also while its eye is off or a hidden component above it
hides it. Components that are shown only because they hold, or lie in,
what you isolated have none, and of two copies of a component only the
one you isolated is marked. The marker goes with **Unisolate** and
follows Undo and Redo.

Bodies are marked the same way (tooltip **Isolated body**): the row of
each body that you isolated yourself, with **Isolate** in the view's
context menu on one of its faces, edges or vertices, on its row, or with
the command or its key, alone or together with other bodies. In a
component placed more than once, only the row of the copy that you
isolated is marked. The bodies of a component that you isolated with
**Isolate Component** or on its row are not marked; the component's row
is. When an isolated body is also not selectable, its row shows both
markers: the filter next to the eye and the crossed pointer left of it.

**Selectable.** To keep a body or a sketch in sight as a reference
without picking it by mistake (while you trace over it in a sketch, for
example), right-click its row and turn off **Selectable**. The item stays
shown as its eye says, but the 3D view no longer picks anything of it:
not its faces, edges and vertices or the body itself, not its profiles,
curves and points. The pointer's highlight, clicks, window selections
and clicks with Shift go to what else is there, so at a place where it
covers another body the click takes the other body. Project, Intersect
and the other commands skip it too, and the sketch tools neither snap to
nor pick a body's edges while it is not selectable. The drawing tools of
a 3D sketch, which snap to the curves and points of other sketches, leave
those of a sketch that is not selectable out: you can trace over it, and
they still snap to the other sketches. The drawing tools of a 2D sketch
snap to their own sketch and to bodies only, never to another sketch's
curves. You can still select
it in the Browser. Its row has a small crossed pointer in the accent
color left of its eye (tooltip **Not selectable in the view**). Turn
**Selectable** on again in the same menu to pick it as before. Each
change is one Undo step, and the design keeps it. Only **Isolate** is
yours alone in a project. In a component placed more than once,
the row you use decides: the body or sketch is not selectable in that
copy only, and the other copies stay selectable. The sketch you are
editing can always be picked.

The row of a component has **Selectable** too, under **In the View** in
its menu. Turn it off to keep a
large part in sight without picking it, such as a housing or a building
around the parts that you work on: the view picks nothing that the
component holds in that place, also its components, and a click goes
through it to what lies behind it. Another place of the same component
stays selectable. A body or component inside it stays out of picking
until you turn the outer component's **Selectable** on again. The
component's **Selectable** is checked only while the view picks
everything in it: when you turn off a body, a sketch or a component
inside it, the component's row shows the crossed pointer too (tooltip
**Something in it is not selectable in the view**, also while the row is
collapsed) and its **Selectable** is unchecked. Turning it on makes
everything in it selectable again, also what you turned off inside it,
in one Undo step; turning it off leaves what you set inside it as it is.
Other places of the same component keep their own settings. The 3D
view's context menu has **Selectable** as well, after **Transparent**,
for the selected bodies and components: after you select an unselectable
body or component in the Browser, it turns it on again there too.

A hidden component hides everything in it: its bodies, sketches and the
components inside it, whatever their own eyes say. Their rows have the
same dimmed, closed eye, and its tooltip names the hidden component
(**Hidden with Fairlead:1**). Click such an eye to show the hidden
components above that row, in one undo step; the row's own visibility
stays as it is.

When you add something to a component that is hidden this way, MitCad
shows the hidden components above it so that you can see what you added:
an inserted design (**Insert Component**, **Insert from Library**,
**Component from Web**), a **New Component** or a new body. The status
bar says which components were hidden, for example "Fairlead:1 was
hidden; shown so the new component can be seen." This is part of the
same undo step: **Undo** hides them again with what you added. A
component that follows **Show When** keeps its condition.

The eyes also work while a command's panel or a sketch is open: the eyes
of bodies, components, sketches, construction geometry, a section
analysis in the Analysis folder and an image reference. The command does
not end. Its inputs, its selection and its preview stay, and the preview
is drawn again for what the view now shows. For example, open Thread on
the inside of a hole and turn on the eye of a section analysis: the
preview of the thread is cut open at the plane of the section. You can
also hide the body that the command works on; what you selected on it
stays selected. Each click of an eye is an undo step of its own, never
part of the step of the command: Cancel (Esc) keeps what you showed or
hid, and after OK the first Undo takes back the command and the next
Undo the eye. The eye of a flat pattern and the eyes of the Analysis
folder while the panel of Section Analysis, Print Analysis, Measure or
Interference is open still wait until the command ends.

**Isolate** and **Unisolate** in the Browser's context menu work the
same way while a command's panel is open. For example, open Extrude on a
profile, right-click its component and choose Isolate: the other
components leave the view, and you cannot pick them until you
Unisolate. The panel keeps its inputs and the preview is drawn again.
Unisolate shows every item as its own eye says, so what you hid before
you isolated stays hidden. After OK or Cancel, Isolate and Unisolate are
undo steps of their own. While the preview is still being computed, the
status bar says so and nothing changes: try again when it is done.

The eye of the Origin folder shows the design's origin in the view: its
point, its X, Y and Z axes and the XY, XZ and YZ planes. The design
saves the eye. A new design starts with it on, so you can find the
origin for your first sketch, and looks at the design from the default
view, from the front, the right and above, with the origin in the middle
of the view. It does so whatever view the design before was turned to,
so you can click any of the XY, XZ and YZ planes when Create Sketch asks
for a plane. Turn the view with the orientation cube when you want to
see the design from another side. A design that you open keeps the eye
as it was saved. It opens at its home view when it has one (**Set
Current View as Home**): the same direction, projection, zoom and
target that **Home** shows. A design without a home view opens in the
default view, fitted. Each design tab keeps its own view when you
switch between them.

The default view is also the home view of a design that has none of its
own (Home). It is a few degrees off the exact isometric view, so that
the edges of the origin planes do not lie on top of each other and the
three planes are easy to tell apart. View › Standard Views › Isometric
View (key 7) and the front right top corner of the orientation cube
still give the exact isometric view. You do not need the origin to start a sketch: Create
Sketch always shows the origin planes for the pick (refer to [Sketch mode](sketches.md#sketch-mode)), and every sketch
shows its own origin and axes, whatever the eye of the Origin folder
says.

**The size and style of the origin planes.** Preferences › 3D View ›
**Origin planes** sets how the view draws the origin:

- **Size**: **Screen** (the default) draws the origin planes about
  80 pixels wide at any zoom, so they never cover a small part and never
  get lost beside a large one. A part in front of them hides them; to
  use a hidden plane, click its row in the Origin folder of the Browser.
  While Create Sketch waits for a plane, the view draws them over the
  bodies, so you can click them there (refer to
  [Sketch mode](sketches.md#sketch-mode)). **Model** draws them in millimeters (enter
  the size beside it, 100 mm by default), so they zoom with the model.
- **Style**: **Corner** (the default) draws each plane from the origin
  into its positive quarter, with the X, Y and Z axes as red, green and
  blue lines a little longer than the planes. **Centered** draws each plane
  centered on the origin, with the axes through it.

You click the planes and axes in the same way in each setting, also in
Create Sketch.

**Names of your own for the origin planes.** Click **Names…** at the
end of the **Origin planes** row to give the XY, XZ and YZ planes names
that are familiar to you, for example *Top*, *Front* and *Right*. The
Browser's Origin folders (the design's and each component's), the
fields of a command that show a picked plane (for example Create Sketch)
and the view's list of the items under the pointer then show your names
instead of XY, XZ and YZ. Leave a field empty to keep the built-in
label. The names are kept on your computer and apply to every design,
new or opened; they are not saved in the design. Only the labels change:
the planes stay the same, so the sketches and features on them open and
rebuild as before when you change or clear a name.

**The color of the planes.** If the planes look too bright, for example
on a dark background, click the **Plane color** button on the 3D View
page of Tools › Preferences (on macOS, MitCad › Settings › 3D View) and
choose another color. The origin planes, the construction planes such as
Offset Plane's, a component's origin planes and the planes that Create
Sketch draws over the bodies all take that color, in every design and
every open window. Their edge is drawn in a stronger tone of the same
color, so that it stays visible on a light and on a dark background. The
planes stay as transparent as before, a plane of an inactive component
stays paler, and the hover and the selection still stand out from it.
Construction axes and points keep their orange. **Restore Defaults** of
the 3D View page gives the planes the default color again.

In the other commands the eye has priority. A command that takes a
plane, an axis or a point, for example Offset Plane, Revolve or the
Start Object of Extrude, does not show a hidden origin, so the origin
planes do not cover the faces that you want to select. To use an origin
plane, axis or point in such a command, click its row (**O**, **X**,
**Y**, **Z**, **XY**, **XZ** or **YZ**) in the Origin folder of the
Browser: the command takes it as it takes a click in the view. Or turn
on the eye of the Origin folder: then the view shows the origin, also
during the commands, and you click it there.

Point to an origin or construction plane, axis or point in the Browser
to preview it over the bodies. The preview works while a command is
open and when the item is hidden. It disappears when the pointer leaves
its row and keeps the item's visibility and selection as they are.

**Show or hide a kind in the whole design.** The **View › Show** menu
has an entry for each kind of item. Each entry shows or hides that kind
in all the components of the design, also in linked components:

- **Origins**: the origin of the design and the joint origins.
- **Construction**: the construction planes, axes, points and curves
  together.
- **Sketches**: the planar sketches and the 3D sketches together.
- **Planes**, **Axes**, **Points** and **Curves**: one kind of the
  construction geometry. Axes include the coordinate systems. Curves are
  the Intersection Curves, helices and the other curve features. For
  example, hide the planes and keep the axes of hinges and shafts.
- **Planar Sketches** and **3D Sketches**: one kind of sketch.
- **Surface Bodies** and **Mesh Bodies**: the bodies of that kind. The
  solids stay. **File › Export** with **Visible bodies** writes only the
  bodies that show.
- **Joints**: the frames of the joints.
- **Model Annotations**: the annotations of the design, the ones that
  the Annotations window lists.

**Construction** is checked when all its four kinds show, and
**Sketches** when both kinds of sketch show. Click a group that is
partly hidden to show all of it.

Use these entries in a large assembly, where it is slow to click the
eyes of each component. The eyes do not change, except the eye of the
Origin folder (see below). The Browser shows the
rows of a hidden kind in gray. When you turn the kind on again, the view
shows what the eyes show. The design saves the entries, also in a
project. Each change is an Undo step.

**Show or hide a kind in one subassembly.** Right-click a component in
the Browser and point to **Show in Subassembly**. The submenu has the
same kinds as **View › Show**, except Model Annotations. A kind that you turn
off there hides in that component and in all the components below it,
also in linked components. The other places of the same component do not
change, and no eye changes. A kind that the whole design or a
subassembly above hides is unavailable in the submenu: show it there.
On the root, the submenu is **Show in Whole Design**, which is the same
as **View › Show**.

**Display States.** A display state saves what shows under a name, in
the design: the kinds of **View › Show** and of each subassembly, the
eyes of the folders and of the bodies, components, sketches and
construction geometry, and Isolate. Right-click the root in the Browser
and click **Save Display State**. The state goes to the **Display
States** folder, under **Named Views**. Double-click a state to bring
its display back in one Undo step. Right-click a state for **Apply
Display State**, **Update with Current Display**, **Rename** and
**Delete**. Items that you add after you save a state keep their own
eyes. A state that hides a component's origins also hides those of the
component that a change of options or **Replace Component…** puts in its
place. The states are in the design file, so everyone who opens the
design has them, also in a project. To show a state with a named view,
right-click the named view and choose the state under **Display State**.
A render shot, a drawing view and an export of the visible bodies can
also show the bodies of a state without applying it: your own display
and the Undo history stay as they are.

- **Render shot**: in the **Frame** stage of the Render workspace, choose
  the shot, then its **Display State** under **Camera**. **Render** and
  **Render All Shots** show the bodies of that state. **None** shows the
  bodies that the design shows.
- **Drawing view**: select a base view and choose its **Display State**
  in its panel, above **Shows** (the row is there while the design has
  Display States). The view draws the bodies of the state,
  and **Shows** checks them. A check that you change in **Shows** leaves
  the state. **None** shows what the 3D view shows.
- **File › Export**: with **Visible bodies**, choose the state in the
  **Display State** row. Each state shows how many bodies it has.

Choosing a state for a shot or a view is an Undo step; rendering and
exporting are not. `mitcad-cli render --display-state <name>` or
`--shot <name>` renders a state from the command line. When you rename
the state, the shots and views follow it. When you delete it, they show
what the design shows: they keep its name, marked *(deleted)*, and a
warning triangle marks them in the Shots lists and in the **Drawings**
card until you choose another state or **None**.

The entries of **View › Show** also work while a command's panel or
a sketch is open. The sketch that you edit stays in the view, and so do
the sketches that a command shows for its inputs. Create Sketch also
shows the origin planes for the pick while Origins is off. You can find
the entries in the command search and give them keys in Keyboard
Shortcuts.

The origin of the design shows only when **Origins** and the eye of the
Origin folder are both on. So each of them turns the other on when it
shows the origin: **Origins** turns on the eye of the Origin folder, and
the eye turns on **Origins**, in one Undo step. **Origins** has a check
mark only while the view shows the origin of the design. To hide the
origin, turn either one off.

When you edit a feature, the view shows the sketches that the feature
uses, also hidden sketches. A hidden sketch is a little lighter. You can
select its profiles, curves and points for the inputs of the panel. When
you close the panel, the sketch hides again. To keep the sketch in the
view, click its eye while the panel is open. A new command, for example
Extrude, also shows the hidden sketch of the profile that it starts
with; it starts with a hidden sketch only when no shown sketch has
unused areas. When you choose another sketch in Extrude's Sketch row,
the view shows that sketch instead.

The radio button of a component activates that component. By default
it is right after the component's name, and each row's eye is before its
icon. To find them in the same place on every row, choose **Right** for
**Browser Activate button** or **Browser Show eye** in Preferences ›
Browser and Timeline: the radio buttons and the eyes then stand in a column at the
Browser's right edge, the eyes left of the radio buttons, whatever the
row's depth or the length of its name. A long name is cut short before
them. **Classic** puts them back. Press F2 to rename a row. After **New
Component** in the menu of a component's row, the row of the new
component is selected, so you can press F2 and type its name at once.

**Row spacing.** To see more rows in a short Browser, or to make the
rows easier to read and click, set **Browser row spacing** in
Preferences › Browser and Timeline (**Browser** section). **Compact** makes the rows
lower, but never so low that an icon, a name, an eye or a radio button is
cut. **Comfortable** makes them higher. **Standard**, the default, is the
usual height of each layout. The Browser changes at once in every window
and both layouts, and keeps its selection, its scroll position and its
open folders. MitCad keeps the choice for the next start; **Restore
Defaults** for Browser and Timeline sets it back to **Standard**.

**Highlight of the active component.** New features go into the active
component. To see at a glance which component that is, turn on
**Highlight the active component in the Browser** in Preferences ›
Browser and Timeline. The row of the active component then has a tint of its
component's color (the color of the bar at the left of the row): the
root's row, or the row of each occurrence of the active component. The
tint moves when you activate another component or make a new one with
New Component. When you select the row, it shows the usual selection
instead; when you select another row, the tint comes back. It shows in
the Docked and the Floating layout, with either Browser background. The
setting is off by default, MitCad keeps it for the next start, and
**Restore Defaults** for Browser and Timeline turns it off.

**Folding when you activate another component.** The Browser can fold
and open the rows of components for you when you activate another
component. Set **Component activation action** in Preferences ›
Assembly. *Previous* is the component that was active, *Target* is the
component that you activate:

- **None** (the default): the rows stay as they are.
- **Collapse previous, collapse target**: the rows of both components
  fold.
- **Collapse previous, expand target**: the rows of Previous fold, and
  the rows of Target open.
- **Collapse target**: the rows of Target fold.
- **Expand target**: the rows of Target open.

To collapse folds the component's row and all the rows under it. To
expand opens the component's row and all the rows under it. The rows
above Target open, so that you can see its row, and the Browser scrolls
to it. The root's own row always stays open. All other rows keep their
state.

- When Target is inside Previous, the rows between them stay open. Only
  the other rows of Previous fold, and Target's rows get Target's
  action.
- When Previous is inside Target and Target expands, the rows of
  Previous stay folded inside Target.
- For a component that is placed more than once, MitCad uses the
  occurrence that you clicked or picked. If it does not know which one
  (Undo or Redo), it uses the first row of the component that you can
  see, else its first row. A link in a selection set stands for the
  component's own row.

The action applies when you activate a component with its radio button
or **Activate Component**, when a pick in the 3D view activates a
component, and when Undo or Redo changes the active component. It does
not apply when you open a design, click the radio button of the active
component, when an activation fails, or when New Component or a delete
changes the active component. The change applies at the next switch.
MitCad keeps the setting for the next start, and **Restore Defaults** for
Assembly sets it back to **None**.

**Sketches under their features.** A sketch has a row in the Sketches
folder, and the features that use it are rows under it. You can also see
it the other way round: turn on **Show used sketches under their
features** in Preferences › Browser and Timeline. The Browser changes at once, in
every window:

- Each component has a **Features** folder after Bodies. It lists the
  features of the component in the order of the timeline.
- Under each feature are the sketches that it uses. Open the row of the
  feature to see them.
- A sketch that several features use is under each of these features.
  Its icon then has a small mark with two rings, and its tooltip tells how
  many features use it ("Used by 2 features").
- The Sketches folder keeps only the sketches that no feature uses.

The rows under the features are the sketches themselves. Their eye,
selection, rename and context menu (Edit Sketch) are those of the sketch,
so they work the same from each row. When you select one row of a
sketch, all its rows are selected. The context menu of a feature row is
the menu of the feature in the timeline. Turn the setting off to get the
Browser as before. The timeline does not change.

**What a sketch lies on.** Hold the pointer on a sketch's row: after its
name and how constrained it is, the tooltip says what the sketch lies
on, for example:

- **On: XY plane of Origin**: an origin plane of the root. A sketch of
  another component names that component's Origin ("XY plane of
  Bracket:1's Origin"). A name you gave the origin planes in Preferences ›
  3D View is used ("Top plane of Origin").
- **On: Plane1**: a construction plane, by its name.
- **On: a face of Body1**: a planar face of a body; **a curved face of
  Body1** for a sketch on a cylindrical or conical face. When the body is
  in another component, its place follows ("in Group:1 › Plate:1").
- After the plane, the offset, move, angle and flip that **Redefine
  Sketch Plane** gave the sketch, those that are not zero ("On: Plane1,
  offset 5 mm, flipped").
- **On: a face that is gone** (or **a plane that is gone**), in the
  warning color: the face or plane the sketch was on is no longer there.

A 3D sketch has no plane, so its tooltip has no such line. The same line
is in the timeline's and the History list's tooltip of the sketch, on
the selection card when the sketch is selected (under its name), and
beside the Sketch Palette's title while you edit the sketch (cut short with
"…" when the palette is narrow; the pointer on it shows it whole).

**Open a sketch from its feature's row.** With **Show used sketches
under their features** on, you can also turn on **Show sketch buttons on
feature rows** in Preferences › Browser and Timeline. A feature row then ends with a
small button for each sketch it uses, after a little gap, also while the
row is closed. Hold the pointer on a button to see the sketch's name.

- Double-click a button to open its sketch (Edit Sketch). If you prefer
  one click, set **Open a sketch from its button with** to **Single
  click**.
- Right-click a button for the sketch's own context menu.
- A click on a button does not select anything. Click the name of the
  feature to select the feature, as before.
- When the row is too narrow for a button for each sketch, it shows one
  button with a sketch icon and the number of sketches. Click it for the
  list of their names and choose one to open it, or right-click a name for
  its menu.
- With the keyboard, select the feature's row and press **Alt+Down**
  (Option+Down on a Mac) for the same list, then choose with the arrow
  keys and Return.
- To show or hide a sketch without opening the row, turn on **Show sketch
  eyes on feature rows** as well. Each button then has the sketch's eye after
  it, the same eye as on the sketch's own row: click it once to show or hide
  the sketch. Undo takes it back. The one button of a narrow row has no eye;
  there, right-click a name in its list and choose **Show** or **Hide**.

A feature that uses no sketch has no button. The buttons and the eyes are off
and the click is Double-click by default, and the timeline does not change.

**See which components use each other's geometry.** When a feature uses
geometry of another component directly, both ends show a small chain
after their names: for example a sketch of Plate that lies on a face of
Bracket's block, or that has an edge of Bracket projected into it, linked.
Hold the pointer on the chain to see the other end:

- On the sketch's row: **Uses Extrude1 in Bracket:1**, the feature that
  made the face or edge, and the occurrence where you picked it.
- On the row of Extrude1 under that occurrence: **Used by Sketch2 in
  Plate:1**.
- A row with several such links lists each of them on a line of its
  own. When a component is placed more than once, only the occurrence
  that was used is marked, and the text names the occurrence with its
  whole path from the top (`Frame:1/Bracket:2`), so that repeated names
  are told apart.
- When the feature has no row of its own in the Browser (a fillet, for
  example), the chain is on the row of the body the geometry is on, or on
  the component's row, and its text names the feature: **Fillet1 is used
  by Sketch2 in Plate:1**.

Only direct uses are marked: an extrude of that sketch does not get a
chain, and neither do references within one component. The chains
follow at once when you rename or redefine the sketch, and go from both
ends when the reference goes (Undo, deleting the sketch, another plane).
They show in the Docked and the Floating layout, with either sketch
arrangement.

**Find a part from its row.** Move the pointer over the row of a body
and the view highlights that body. Over the row of a component (below
the root), the view highlights all the bodies of that component, also
those of the components in it. The highlight shows through the other
bodies, a little fainter, so you also find a part that is hidden inside
the assembly. The selection, the eyes and the view do not change, and
the highlight goes when the pointer leaves the row. Move the pointer
down the rows to find the parts of a large assembly one after the other.

**Hide in the view.** In the view, the context menu of a face, an edge,
a vertex or a body has the entry **Hide**. It holds two entries. When
only the first one fits, **Hide Body** is in the menu itself. The
context menu of a joint origin, such as a mount frame, has **Hide** too:

- **Hide Body** hides the bodies of everything that is selected.
- **Hide Component** hides the occurrences that put these bodies in
  place. The bodies of the root have no such entry.
- **Hide Joint Origin** hides the joint origin that is selected.
- **Hide Origins of** and the name of a component hides the origin and
  all the joint origins of that component, as **In the View › Hide
  Origins** on its row in the Browser does.

When there are several bodies or components, the entries count them
("Hide 3 Bodies"). These entries do what the eyes do. One Undo step
undoes them.

**Hide/Show with a key.** Select bodies, components, sketches,
construction geometry or joint origins, in the view or in the Browser,
and press **V**
(the command **Hide/Show**, also in the command search). All of them are
hidden. Press V again with the same selection and they are shown again.
When the selection has hidden and shown items, the first one you
selected decides: if it is shown, V hides them all, else it shows them
all. A face, an edge or a vertex stands for its body, and a profile or a
sketch curve for its sketch. One Undo step undoes it. With one item, V
does what the eye of its row does. Every other row with an eye works too when you
select it in the Browser: the Origin folder, a joint, a section analysis, an image
reference, a decal, an annotation, a folder or a simulation study. A feature that
made a body, such as Extrude, stands for that body when you select it in the
timeline. A feature that only changes a body, such as Fillet, is a step in the
history and is not drawn by itself: V says so and hides nothing. **Hide** and **Show** in the context
menu of a Browser row do the same for all the rows that are selected
with it. Give the command another key in Tools › Keyboard Shortcuts.
V works outside sketches; in a sketch, Shift+V is Horizontal/Vertical.

**Swipe over the eyes.** To hide or show several rows at once, press the
eye of the first row, keep the mouse button down and move the pointer up
or down over the other rows' eyes. The first row changes as a click
changes it, and every row of the same type under the same parent that
the pointer passes takes the same state: if you start on a shown body
under **Bodies**, the other bodies you pass in that folder are hidden,
and the sketches, components and folders you pass stay as they are. Rows
that are already so stay as they are, and moving back over a row keeps
it as it is. This works for every row with an eye: bodies, components,
sketches, construction geometry, joints, annotations, CAM rows and
selection sets. A folder such as **Origin**, **Bodies** or **Sketches**
is a type of its own, so a swipe that starts on it changes that folder
alone. To hide or show rows of different types together, select them with
Ctrl+click and press V. The view shows each change as you pass the row. When you reach the top or the bottom edge of the
Browser, the rows scroll. Release the button to finish: one Undo step
takes the whole swipe back, also when MitCad was still computing as you
pressed. Press **Esc** before you release to put every row back as it
was; Redo then does not bring the swipe back. A swipe selects nothing. Rows dimmed by
Isolate, rows hidden because a component above them is hidden, and rows
that follow a **Show When** condition are left as they are; the status
bar says so. While a command's panel is open, the eyes show the change
as you pass them and the light bulbs change when you release the button.

**Isolate and Unisolate with a key.** **Isolate** and **Unisolate**
are also commands of their own, in the command search and in Tools ›
Keyboard Shortcuts. They have no key until you give them one there.
Select bodies or components, in the view or in the Browser, and run
Isolate: the view shows only them. A face, an edge or a vertex stands
for its body. Unisolate shows everything again as the eyes say. Each is
one Undo step, and neither changes the eyes of the items. They work
outside sketches, in both window layouts.

**Isolate in the view.** In the view, the context menu of a face, an
edge, a vertex or a body has the entry **Isolate**, after Hide and
Transparent. It isolates the bodies of everything that is selected; a
body in a component placed more than once is isolated in the placement
that you clicked. While something is isolated, the menu also has
**Unisolate**, also when you right-click empty space. Unisolate shows
everything again as the eyes say: a body that you hid with its eye
stays hidden.

**Isolate a component from the view.** When what you right-click (a
face, an edge, a vertex or a body) belongs to a component, the menu has
**Isolate Component** right after Isolate. It shows that placement of
the component alone, with all its bodies and the components in it, as
Isolate on its row in the Browser does; another placement of the same
component is hidden. A body of the top level, or a selection in more than
one placement, has no Isolate Component. Unisolate shows everything again.
Rest the pointer on either entry to see what it shows before you choose
it: Isolate keeps only the bodies you selected, Isolate Component the
whole placement that you clicked.

**See inside: Transparent.** The context menu of a body or a component
has the entry **Transparent**, in the view and in the Browser (on a
component's row under **In the View**). It
applies to all the bodies and components that are selected. On a
component it applies to all that the component holds, also its
components. The view shows a transparent body as a faint surface with
its edges, in the color of its appearance, and you see the other parts
behind it. Thus you look inside an assembly, and its housing stays in
sight. The entry has a check mark while all the selected bodies and
components are transparent. Click it again to make them opaque. The
appearance and the material do not change.

**Transparent with a key.** Select bodies or components, in the view or
in the Browser, and press **Ctrl+T** (Cmd+T on macOS; the command
**Transparent**, also in the command search). All of them become
transparent. When all of them are transparent already, they become opaque.
A face, an edge or a vertex stands for its body. The bodies and
components that you did not select stay as they are, and one Undo step
undoes it. It works outside sketches. Give the command another key in
Tools › Keyboard Shortcuts. If you had given Ctrl+T to another command,
that command keeps it, and Transparent has no key until you give it one.

About transparent bodies and components:

- The eye stays an eye with two states. A click on it shows or hides
  the row, as before. While a transparent body or component is shown,
  its eye is half open.
- A hidden transparent body stays transparent. When you show it again,
  it is transparent.
- A click in the view on an edge or a corner of a transparent body
  selects that edge or corner, also where another body lies behind it. A
  back edge that you see through the front face is selected the same way.
- Elsewhere, the click goes through the transparent body to the body
  behind it. Where there is no other body behind it, the click selects
  the face of the transparent body. To select a face of it in front of
  another body, hold the button still and choose the face in the list.
- In the wireframe styles, in the rendered view and in sketch mode, the
  edges and corners of a transparent body do not come first: the click
  goes through them also.
- In the Browser, a click on its row always selects it.
- The design saves the state, as it saves the eyes. Each change is one
  Undo step.
- In the rendered view a transparent body shows its appearance with
  less opacity. In the wireframe styles every body shows its edges only,
  so a transparent body looks as the others do.
- How faint a transparent body is in the shaded styles is your own
  setting: **Default transparency** on the 3D View page of Tools ›
  Preferences, from 5 % (nearly opaque) to 95 % (nearly invisible),
  75 % by default. It applies to every transparent body and component,
  also those that are transparent already, as soon as you apply it. It
  is kept for you, not in the design: the design keeps only which bodies
  and components are transparent. **Restore Defaults** of the 3D View
  page sets it back to 75 %.

**Look through a group for a while: Set All to Transparent.** In the
Browser, some rows have the checkbox **Set All to Transparent** in their
context menu (on a component's row under **In the View**). It is not checked at first. Check it to see through a group
of bodies; uncheck it, and each body looks as it did before.

- On the root row it applies to the whole design. The row has it when
  the design has more than one body at the top or a component in it.
- On a component's row it applies to the bodies of the component and to
  the components in it, where this row places the component. Another
  place of the same component stays as it was. The row has it when the
  component has more than one body or a component in it.
- On a body's row it applies to the other bodies of the same component,
  in the same place. The body itself stays as it was, so that you can
  look at it. The row has it when the component has another body.
- Open the menu again, and the checkbox is checked. Uncheck it, and the
  bodies that you made transparent with Transparent stay transparent,
  and the others are opaque again.
- It does not change the bodies' own Transparent, their appearance or
  their eyes. A hidden body stays hidden. It makes no Undo step, and the
  design does not save it. When you close the design, the checkboxes are
  unchecked again.

**Go through the bodies one at a time: Cycle Bodies.** Press **N** in the
3D view, and MitCad selects the first body that the view shows. Each
further N selects the next one, in the order of the Browser: the bodies of
the design first, then those of each component, the components in it
after them. A component that is placed twice has its bodies twice in the
cycle, once for each place. Hidden bodies and bodies that Isolate leaves
out are not in the cycle.

- The body in turn is selected: the view highlights it, and the Browser
  opens the folded rows above it and shows its row. When the cycle goes
  on, the rows that it opened for the body before are folded again, if
  the next body is not under them.
- Because the body is selected, **V** hides it and **Isolate** isolates
  it, as they do for any selection; Undo brings it back. Press N again,
  and the cycle goes on with the body after it.
- View › Body Cycle has the choice of what each step shows, and MitCad
  keeps your choice: **Highlight Only** (the first choice) changes nothing
  else. **Focused See-Through** makes the body in turn transparent.
  **Others See-Through** makes all the other bodies transparent and the
  body in turn opaque, also if it is transparent by itself or by its
  component.
- You can stop for a while: the next N goes on from the same place. If
  you hid or deleted bodies meanwhile, the cycle skips them.
- After the last body, the next N ends the cycle. **End Cycle**, in the
  context menu of the 3D view and in View › Body Cycle, also ends it. Then
  the body is no longer selected, the Browser's rows that the cycle opened
  are folded again, and each body has its own look again. What you
  changed meanwhile stays: hidden bodies stay hidden. The cycle makes no
  Undo step, and the design does not save it.
- Give it another key in Tools › Keyboard Shortcuts. N in a text field
  types the letter.

**See what is around a body: Show Surrounding Bodies.** Right-click a
body in the 3D view, or a face, an edge or a vertex of it, and choose
**Show Surrounding Bodies**. The view shows the hidden bodies around
that body: each body that is 1 mm or less from it, touching or
overlapping bodies included. The distance is the true shortest distance
between the bodies where the assembly places them, not between boxes
around them, so a long tilted part beside the body does not bring in
bodies far from it. Bodies that are already shown, and bodies farther
away, stay as they are. A body under a hidden component is shown alone,
not the other bodies of that component. With a component placed more
than once, the copy you right-clicked decides what is around it.

- Choose the entry again on the same body to hide again exactly the
  bodies it showed. The entry has a check mark while they are shown.
- Each body you right-click has its own entry. Showing the bodies around
  another body leaves the first body's as they are. A body that two of
  them show stays shown until you turn both off.
- Nothing in the design changes: the eyes in the Browser, Isolate and
  what the design saves stay as they are, and there is no Undo step.
  Over empty space the entry is not there.

**The context menu of a row.** The context menu of a Browser row has
these entries:

- Edit
- Move/Copy (for bodies and components: the rows that are selected
  with the row, or the row alone)
- Show/Hide
- Transparent (for bodies and components: the rows that are selected
  with the row, or the row alone)
- Set All to Transparent (for the root, a component and a body: the
  row's group, for a while; see "Look through a group for a while")
- In the View (for a component: Show When…, Transparent, Set All to
  Transparent, Individual Opacity… (see [How opaque the ghosts
  are](components-and-assemblies.md#components)), Selectable, and Hide
  Origins or Show Origins)
- Show All, Including Nested (for the root and a component)
- Isolate (for bodies and components: the body and component rows that
  are selected with the row, also rows of a selection set's items, or the
  row alone when it is not selected), and Unisolate while something is
  isolated
- New Component
- Move Features into a Component
- Copy
- Paste
- Paste New
- Move to Component… (for a component: another parent). The joints,
  constraints, rigid groups and moves that put the component in place
  go with it.
- Ground
- Create Components from Bodies (for a body: a component for each body
  that is selected with the row, or for the row alone)
- Find Repeated Parts (for bodies of an imported file)
- Move to Component (for bodies, sketches and construction geometry; for
  a body: with the bodies of the same component and occurrence that are
  selected with the row)
- Move to Folder and Remove from Folder (for bodies, components, sketches
  and construction geometry; refer to **Folders** below)
- Order: Move Up and Move Down (for components; refer to **The order of the
  components** below)
- Create Sketch
- Look At
- Rename
- Delete (for a body: **Delete Body**, or **Delete Bodies** for the
  bodies that are selected with the row)
- Remove Component (for components: out of the design from the timeline
  marker on, with its history kept; refer to [Moving features and
  bodies](components-and-assemblies.md#moving-features-and-bodies))
- Find in Timeline
- Create Selection Set (for bodies, components, sketches, construction
  geometry, joints and features; refer to **Selection sets** below)
- Export… and Save as Mesh… (for bodies and components)

**Delete Body** in the menu of a body's row deletes only that body. The
Delete key does the same on the selected rows of bodies. The other bodies
of the feature stay. For example, delete one body of an imported file,
and the other bodies of the import stay. MitCad adds a Remove Body
feature to the timeline, as **Delete › Delete Body** in the context menu
of the view does. One Undo step brings the bodies back. To delete the
feature that made the body, use the row of the feature in the timeline.
- Expand or Collapse (for a row with rows under it: only that row)
- Collapse All

**Collapse All** is the last entry of the menu of every row. It folds
the whole tree below the top row. The row that you clicked makes no
difference. Everything below the folded rows is folded too. The top row
(the root) stays open. Thus its children are in sight, and each of them
is folded.

Each row opens with its own arrow. Thus you open the tree again one
level at a time. The arrow of the top row still folds the top row.
Collapse All changes only what the Browser shows. It changes nothing in
the design, and no light bulb changes.

**Rows that you fold stay folded.** This is so for a row that you fold with
its arrow, the keys, Collapse or Collapse All. A change of the design, Undo,
or a pick in the view or in the timeline does not open it. If the row of
what you picked is under a folded row, it is selected there, and the Browser
scrolls to the folded row. **Find in Browser** opens the rows above an item.
A design that you open again with its rows as you left them keeps them
folded too. When MitCad itself folded the rows, because a long design did
not fit the Browser or because you inserted a component, a pick opens them.

**Folders.** Put bodies, components, sketches and construction geometry
into folders to keep the Browser in order, for example the profiles of a
frame by size, or the sketches of a wing. A folder is only a group in the
Browser. It changes no geometry, timeline, bill of materials, joint,
drawing or export.

1. Select the rows of the bodies, of the components, of the sketches or
   of the construction geometry.
2. Right-click one of them and choose **Move to New Folder**. When there are
   other folders already, choose **Move to Folder › New Folder**.
3. Type the name of the folder (MitCad proposes Folder1, Folder2, …) and
   press Enter.

**Move to Folder** also lists those folders.
**Remove from Folder** takes the rows out of their folder. You can also
drag the rows onto the row of a folder. To take them out, drag them onto
the **Bodies**, **Sketches** or **Construction** folder that they belong
to, or drag components onto the row of the component that holds them. While
you drag, a green frame shows the row that takes them, and a red frame a
row that does not.

The folders of bodies are in the Bodies folder of their component, the
folders of sketches in its Sketches folder, and the folders of planes,
axes, points and other construction geometry in its Construction folder.
Each of these has its own folders: a sketch cannot go into a folder of the
Construction folder. The folders of components are among the components of their parent. The
folders come first, then the rows in no folder. At first, the folders are
in the order of their first rows.

To change the order of the folders, drag the row of a folder onto the row
of another folder of the same list. Drop it on the upper half of that row
to put it before that folder, or on the lower half to put it after. A green
line shows where it goes. You can drag several selected folders of the same
list at a time. A folder cannot go into another list or among the rows in
no folder: a red frame and a note tell you so. You can also choose **Order
› Move Up** or **Order › Move Down** in the menu of a folder's row. At the
first or the last folder, the entry is not available, and its tooltip tells
you why. What is in the folders stays as it is. A folder that you rename
keeps its place, and a new folder goes after the folders that you
reordered.

A folder is closed when it first shows. Its eye is on while
something in it is shown. Click the eye to show or hide everything in the
folder. The menu of a folder's row also has **Rename** and **Dissolve
Folder**. **Dissolve Folder** removes the folder only: everything in it
stays in the design. Each change is one Undo step, and the design keeps
the folders. A component that you move into another component (**Move to
Component…**) comes out of its folder. A sketch or a construction item in
a construction set shows in the set. It shows in its folder again when it
leaves the set. A folder cannot be in another folder.

**Selection sets.** A selection set keeps a few items that you use often
at hand: bodies, components, sketches, construction geometry, joints and
features, also from different components. A set only links to its items.
The items stay where they are, and the set changes no geometry,
timeline, bill of materials or export.

1. Select the items, in the Browser or in the view.
2. Right-click one of them and choose **Create Selection Set**. In the
   view, the menu has the entry when everything that you selected can be
   in a set (not faces, edges or vertices).
3. Type the name of the set (MitCad proposes SelectionSet1,
   SelectionSet2, …) and press Enter.

The sets are in the **Selection Sets** folder, under **Named Views**. The
folder shows while the design has a set, and lists the sets by name.
Open the row of a set to see its items. The row of an item has the icon
of the item with a small link, and the current name of the item: when you
rename the item, the set shows the new name. The row is gray while the
item is suppressed or after the timeline marker.

- Click the row of a set to select all its items in the view and in the
  Browser.
- Click the eye of a set's row to hide or show its bodies, components,
  sketches and construction geometry at once; the selection stays as it
  is. The eye is open while all of them are shown. When some or all are
  hidden, the eye is closed and a click shows them all, also those that
  Isolate leaves out or that a hidden component hides. Features and joints
  have no eye and stay as they are, and a set without items that can be
  hidden has no eye. When a click changes several items, those that
  follow a Show When condition stay as the condition says. One Undo
  reverses the whole change.
- The menu of a set's row has these entries. A right click on the row
  does not select the items of the set: while the menu is open, the row
  is highlighted as a selected row, and the selection stays as it was, so
  that **Add Selection** and **Replace with Selection** can use it.
  - **Select** selects the items of the set, as a click on its row does.
  - **Isolate** shows only the bodies and components of the set in the
    view, in one undo step; the selection stays as it is. Sketches,
    features and joints in the set are not counted. When the set has no
    body or component, or is empty, the entry is not available and its
    tooltip says why.
  - **Unisolate** (while something is isolated) shows everything again as
    the eyes say, in one undo step.
  - **Find All in Browser** opens the folders of the Browser just enough
    to show the own row of each item, and selects those rows. Folders
    that are open stay open.
  - **Add Selection** adds the rows that you selected in the Browser to
    the set (when no row is selected, the items selected in the view).
    **Replace with Selection** puts them in place of the items of the
    set.
- Drag rows of the Browser onto the row of a set to add their items to
  the set: a body, a component, a sketch, construction geometry, a joint
  or a feature, or several selected rows at once (drag one of them).
  While you drag, the row of the set is framed and its name is colored:
  green when the set takes the rows, red when it has all their items
  already or cannot take them; a note under the row says why. The set
  keeps its items and gets the new ones after them, each item once. The
  items only get a link in the set and stay where they are in the
  design. One Undo removes the added items again. The rows of a set's
  items cannot be dragged into another set.
  - **Clear Selection Set** removes all items from the set and keeps the
    set, so that you can fill it again. For an empty set, this entry and
    **Find All in Browser** are not available.
  - **Rename Selection Set** renames the set (also F2).
  - **Remove Set** removes only that set, never its items, also when a
    click on the set's row selected them. When the set has items, MitCad
    asks first and tells you that the items stay in the design; an empty
    set is removed at once. Press Delete on the row of a set to remove
    the selected sets the same way. Undo brings the set back with its
    items.
- Click the row of an item to select the item. Its menu is the menu of
  the item's own row, with **Find in Browser** (selects the item's own
  row) and **Remove from Set**. For sketches and features, **Find in
  Timeline** selects the feature in the timeline. That menu has no
  **Delete**: to delete the item itself, use its own row.
- Press Delete on the row of an item in a set to remove it from the set,
  as **Remove from Set** does. The item stays in the design.
- The row of a component in a set has the same **Activate** radio button
  as the component's own row, in the place that **Browser Activate
  button** in Preferences › Browser and Timeline gives it. Click it to make the component the active one; you do not
  have to find the component's own row first. The radio button is on in
  the set, on the component's own row and in the other sets at the same
  time. A component that is no longer in the design has no radio button
  in the set.

When you delete an item, it leaves every set. When you move a feature or
a body into another component, or move a component into another one, its
sets follow it to the new place. Each change of a set is one Undo step,
and the design keeps its sets.

**Construction sets.** When you model with surfaces, you first make
curves and planes, then the surfaces through them. A construction set
keeps them together in the Browser as you make them: the sketches, the 3D
sketches for guide curves, the construction planes, axes and points, and
the surface bodies.

1. In the Surface tab, choose **Construct › New Construction Set**. You
   can also right-click the row of a component and choose **New
   Construction Set**.
2. Type the name of the set (MitCad proposes ConstructionSet1,
   ConstructionSet2, …) and press Enter.

The new set is the **active** set: its name is bold in the Browser. While
it is active, each new sketch, 3D sketch, construction plane, axis and
point of its component, and each new surface body, goes into the set. Its
row comes before the Bodies folder of the component, and its items are
under it, in the order you made them. They are no longer in the Bodies,
Sketches or Construction folder. A solid body stays in the Bodies folder.
The feature that makes a surface stays in the timeline, and its body goes
into the set.

A set changes only the Browser. Its items stay in their component and in
the timeline, and they use the same inputs. You edit them as before, and
their geometry updates as before. The eyes of the Bodies, Sketches and
Construction folders still hide the items of their kind in the sets.

- **Deactivate** in the menu of the set's row, or **Construct ›
  Deactivate Construction Set** in the Surface tab, ends the set. New
  items then go to their usual folders. The items in the set stay there.
- **Activate** in the menu of another set's row makes that set the active
  set. Only one set is active at a time. A new set is active at once.
- A set is active only in its component. When you activate another
  component, no set is active. **Activate** on the set also activates its
  component again.
- **Move to Construction Set** in the menu of a body, a sketch or a
  construction row puts it (with the rows of the same component that you
  selected with it) into another set. When there is only one other set, the
  entry names it: **Move to Guides**. **Remove from Construction Set**
  puts it back in its usual folder.
- **Rename** renames the set. **Dissolve Construction Set** removes the
  set only: its items stay in the design and go back to their usual
  folders.

When you undo the creation of an item, it also leaves its set, and Redo
puts it back. Each change of a set is one Undo step. The design keeps its
sets and which set is active. A design without sets shows the Browser as
before.

**The order of the components.** The components of a component are in
the order in which you made them. To change it, drag the row of a
component onto the row of another component of the same parent. Drop it
near the top edge of that row to put it before that component, or near
the bottom edge to put it after. A green line shows where it goes. The
middle of the row puts it into that component (see below). You can drag
several selected components of the same parent at a time. You can also
choose **Order › Move Up** or **Order › Move Down** in the menu of a
component's row. At
the first or the last component, the entry is not available, and its
tooltip tells you why. The order changes in a folder or among the
components in no folder. When you drop a component among the components of
a folder, it goes into that folder. The folders keep their own order, which you
change by their rows (see **Folders** above). The
order is one Undo step, and the design keeps it. It changes no position,
joint or timeline feature. To put a component into another component,
drag it onto the middle of that component's row, or use **Move to
Component…** (see "Move a component to another parent" in
[Moving features and bodies](components-and-assemblies.md#moving-features-and-bodies)).

In the floating layout (the default), the **Browser background**
setting in Preferences › Browser and Timeline selects between **Rows** (the
default) and the Browser's **Card**. Refer to [Layouts](the-window.md#layouts).

**When a design opens.** A design that opens from a file opens with
the component that was active when the design was saved. Thus, if you
worked in a component and saved, that component is active again when
you open the design, and a sketch on one of its faces does not ask you
to activate it again. This also applies to a version, a copy and a
recovered design. An import opens with its root active. This is not an
Undo step, and it does not mark the design as modified. A new design starts with its Component1
active, so its first sketch and feature go into Component1. This
applies to the untitled design at the start, to New, to the empty
design after Close, and to New Design in a project.

When the Browser tree is longer than the Browser, the design opens with
the root open. Every row under the root is folded. Thus the components
and folders of the root are in sight, and their arrows are closed. A
tree that fits in the Browser opens as it is. Later changes keep the
rows as you left them.

**Reorient Design.** **Reorient Design…** is in the root's menu and in
the command search. It turns the whole design by 90, 180 or 270 degrees
about the X, Y or Z axis of the origin. Or it turns the design so that
the XZ or YZ plane becomes XY. Use it for a design that was started on the
wrong origin plane.

Reorient Design is not a move of the bodies. The sketches, the
construction planes, axes and points, and every feature turn with the
design. MitCad rewrites their references to the origin planes and axes
to the turned ones. For example, a sketch on XY turned 90 degrees about
X lies on XZ. It faces the other way, and its geometry is turned, not
mirrored. Imported bodies get a Move after their base feature.
Components keep their places relative to the turned design. Named
views, section analyses and the lights put in the design turn too.

The design shows turned while the dialog is open. OK keeps the turn as
one undo step. Cancel takes it back. The names of faces and edges stay.
Thus everything built on them still finds them. Sometimes a feature
would fail, or a body would not land exactly where the turn takes it.
This occurs with a rule of the design axes that a feature cannot carry,
such as the direction in which a cylinder's axis is taken. Then the
dialog names the feature or the body, and OK stays off.

### Units

Each design has a length unit of its own: mm, cm, m, in or ft. The
Browser shows it in the row **Design Settings › Units**. A number that
you type without a unit is in this unit. For example, `1` in a design in
inches is 1 in (25.4 mm).

To change the unit of the open design, double-click the Units row, use
**Change Active Units**, or select **Manage › Design › Units…**. The
change is one undo step.

The same Units dialog has **Sketch length decimal places** beside
**Design length unit**: how many decimal places the sketch shows lengths
with, from 0 to 12. Each unit keeps its own choice: set 4 for mm and 5
for in, and switching the design to inches shows 5 places, back to mm 4
again. A unit without a choice shows 4, also in designs saved before.
Choose a unit in the dialog to see and set its places; changing only the
places takes effect with OK, and a new unit with new places is one undo
step. The choices are saved with the design.

The places apply to the numbers of the sketch: the value fields of the
sketch tools while you draw, the pointer's place, the dimension values in
the view and in the sketch's item list, their tooltips, the value that
Sketch Dimension offers and a driven dimension's value in Edit Dimension,
dimensions shown outside sketch editing, and the 3D sketch's fields,
labels and list. With four places, 12.3456 and 12.3457 read differently
and 12 reads 12.0000. Angles show four decimal places in degrees. Only
what is shown is rounded: the design keeps every digit. A line of
12.345678 shows 12.3457, and Sketch Dimension on it offers 12.3457; press
Enter without changing it and the dimension is 12.345678. Edit Dimension
shows a value as you typed it (20 mm, 12.345678 mm). A value that you
type is taken as you type it. Drawings keep their own decimals.

Below the places, **Trim trailing zeros from sketch lengths** shows
lengths with at most their places and without the zeros at the end: with
two places, 25 mm reads `25`, 12.5 mm `12.5`, 12.25 mm `12.25` and
12.256 mm `12.26`. It is one choice for every unit of the design, and
while it is on a unit has at least one place. **Sketch angle decimal
places** (0 to 12, 4 by default) and **Trim trailing zeros from sketch
angles** do the same for angles in degrees: with two places trimmed,
30.25° reads `30.25°` and 90° reads `90°`. A value that rounds to zero
never reads `-0`. All of these are one undo step together with the unit
and its places, and they are saved with the design. Designs saved before
show four fixed places for lengths and angles.

#### Sketch decimals for new designs

A new design starts with the decimals that you set in **Preferences**
(the **Settings** window on macOS). On the **Design** page, **Default
sketch length decimal places**, under **Default units for new designs**,
sets the places for each unit: the field shows the unit chosen above it,
and a value set for one unit stays with it while you choose another (for
example 2 for mm and 4 for in). A unit without a value starts with 4. On
the **Sketch** page, **Trim trailing zeros from sketch lengths**, **Sketch
angle decimal places** and **Trim trailing zeros from sketch angles** set
the rest. New, New Design in a project, each design preset and the
untitled design at the start take them as the design's own settings: no
undo step, and the design is not modified. After that, change them for
one design in **Manage › Design › Units…**. A change in Preferences leaves
the designs that are already open or saved as they are.

The same dialog has **Show lengths as**: **Decimals of the unit** (the
default), **Fractional inches** or **Feet and fractional inches**. With
a fractional choice, the values of sketch dimensions and the lengths and
distances of **Measure** are shown as `122 1/2"` or `10' 2 1/2"`,
rounded to the nearest 1/64 inch. A negative length has its sign in
front (`-1 5/8"`), and zero is `0"`. Areas, volumes and points stay
decimals of the unit. The choice is saved with the design, and it only
changes how lengths are shown: numbers that you type are still read in
the length unit of the design, and no size or expression changes. You
can type fractions in any design (see Fractional inches in
[Parameters and expressions](#parameters-and-expressions)). A fractional choice
takes the place of the decimal places in the values of sketch dimensions;
the other numbers of the sketch keep **Sketch length decimal places**.

Every length that you type is read in the unit of the design: the value
fields of the sketch tools (a rectangle's width, a circle's diameter), a
dimension's value, the values of a command panel and of Edit Parameters.
In a design in inches, a rectangle typed as 0.875 by 12.125 is 0.875 in
by 12.125 in (22.225 mm by 307.975 mm). The empty row of Edit
Parameters, **Add User Parameter**, and Add
Option and Add Column of Configurations, start with the unit of the
design. A dimension that was made while the design had another unit
takes the unit of the design when you type a new value into it: `0.25 *
2` is 0.5 in. Changing the unit does not change the sizes that the design
already has: a bar drawn as 0.875 mm stays 0.875 mm, now shown as 0.0344
(with four decimal places).
The chat's assistant is told the unit of the design with each message.

The values that a command starts with are in the unit of the design,
rounded to a usual size of that unit. In a design in inches, **Extrude**
starts at 0.5 in (10 mm in a design in mm), a sketch chamfer at 0.1 in and
**Sheet Rules** at a thickness of 0.05 in. In cm and m the value is the
same length (10 mm is 1 cm). Standard sizes keep their value in mm, for
example a thread's M10x1.5, a gear's module, a 608 bearing and the
filament diameter of Print Analysis. A simple **Hole** shows its
Diameter and the sizes of its counterbore, countersink or counterdrill in
the unit of the design at the same length as in mm, not rounded: in inches the 6 mm
Diameter is 0.2362204724 in. When a screw or thread size fills those
fields, they show the size's values in the unit of the design. A value
that a command remembers from your last OK, such as the Radius of
**Fillet**, starts at the same length in the unit of the design: a 2 mm
radius starts as 0.0787401575 in in a design in inches. The **Default
distance** of Preferences works the same way: 0.5 in starts as 12.7 mm in
a design in mm (see [Default distance](#default-distance)). The Browser's sheet rules row (for
example `SheetRules1 (0.05 in, R 0.1 in, K 0.44)`), **Measure** and the
selection card outside a command also show lengths, areas, volumes and
positions in the unit of the design. The
layout grid steps in inches in a design in in or ft, and Grid Settings
shows its fixed spacing in the unit of the design: refer to [View and
navigation](the-window.md#view-and-navigation).

A new design starts in the unit of **Preferences › Design › Default
units for new designs**. The default is mm. Set it to in, for example,
and every new design starts in inches: the untitled design when MitCad
starts, **New** and **New Design** in a project. The new design is not
modified and has no undo step for its unit.

An untitled design that has nothing in it yet, such as the one that
MitCad starts with, is still a new design: when you change the
preference, it starts again in the new unit. The Start page's New Design
card shows the unit. The preference does not change any other open
design: a design that has a sketch or a body, designs that you open and
files that you import keep their units. For such a design, use Change
Active Units.

### Default distance

**Preferences › Design › Default distance** sets one distance that new
commands start with, so that you do not have to type your usual size
each time. It is Off (0) by default: then each command starts with its
own distance. **Extrude**, **Press Pull**, **Offset Face**, **Surface
Extrude**, the surface and sheet **Extend** and Sheet Cut's **Distance**
start at 0, so that nothing covers or cuts a small component before you
choose a size. At 0 they show no preview and OK is off: type a distance,
or drag the arrow where there is one. Chamfer starts at the distance of
your last chamfer.

Type a distance, for example 5 mm, and the distance fields of new
**Extrude**, **Press Pull**, **Chamfer**, **Offset Face**, **Offset
Plane**, **Surface Extrude**, **Offset Surface**, the surface and sheet
**Extend** and the sheet cut start at it, in every design and after
MitCad starts again. The field shows the distance in the unit of
**Default units for new designs**, and MitCad keeps it with that unit, so
that it is the same length everywhere: 0.5 in starts as 12.7 mm in a
design in mm. In the panel it is an ordinary value: type over it or drag
its arrow.

The default distance comes before the value a command remembers from
your last OK. Editing a feature shows its saved values, and Repeat starts
with the settings of the last OK, as before. Offsets that start at 0,
sizes that the geometry or a standard gives (a hole's or thread's size,
a thickness), radii and angles keep their own starts, and so does a
field that cannot take the distance. Set the field back to 0 (Off), or
use Restore Defaults, to start every command as before.

### Settings behind a field

Some command cards start with values that settings of Preferences give
(on macOS, Settings). Such a card has a settings button (a gear) in its
title row, between Edit Parameters and Help:

- **Extrude**: Preferences › Extrude › **Extrude starts with**, the
  Operation a new extrusion starts with.
- Commands whose **Distance** starts with the
  [Default distance](#default-distance) (Press Pull, Chamfer, Offset
  Face, Offset Plane and others): Preferences › Design › **Default
  distance**.
- **Project** in a sketch: Preferences › Sketch › **Project the face's
  edges into a sketch on a face**.
- Commands with options shown as buttons with pictures, and none of the
  settings above (Joint, As-Built Joint, Gear, Hole, Measure, Move,
  the Build commands and others): Preferences › Design › **Use drop-down
  lists for command options**. When it is on, the buttons are drop-down
  lists of the options' names in every command panel. It is off by
  default. An open panel follows a change at once.
- The **Selection card** (the card of what you selected, outside
  commands): Preferences › **Selection card**, the lines the card shows.
  Its button is at the right end of the card's first row, after the
  Select Parent arrow. With the keyboard, press Tab in the 3D view, past
  the orientation cube's Home button and its handle, to reach it.

Point at the button to see which settings it opens and what they do: they
give the values a new feature or a sketch starts with, and a change in
the card acts on the open command or sketch only. Click the button to
open Preferences on that page with the setting highlighted and ready to
change, also when Settings is already open on another page. With the
keyboard, press Tab after the card's last field to reach the button, then
Space or Enter; Enter opens the settings then, not the card's OK. The card
shows the button while you edit a feature too. The open sketch or command
and the values you typed stay as they are; a changed setting applies from
the next sketch or command, as the setting itself says.

The Sketch Palette and the 3D Sketch Palette have one gear instead, at
the right end of their title row. It opens the whole Sketch page of
Preferences, where the settings a sketch starts from are (Show profiles
when a sketch opens, Dimension text, Remember variants, Share variants
with toolbar and the others).

### Timeline

The timeline shows the features as icons. Each icon has the color of
its component. A sketch's icon is the Create Sketch button's: a violet
pencil over a pale plane, so that sketches are easy to find among the blue
solid features; a 3D sketch's is a line rising out of the plane, drawn by
the same violet pencil. The History list and the Browser use the same
icons, and a fully constrained sketch's icon has a lock. A failed feature is red with the error's badge (a red
circle with "!"), and its tooltip says "Failed:" and the error. A
feature with a warning is yellow with the warning's badge (a yellow
triangle with "!"), and its tooltip says "Warning:" and the warning. A
feature with a warning has the same badge and word everywhere: in the
Browser, in the selection's card, in its command's panel (a yellow box
with the warning) and on the status line. A note of an import is
information (a blue "i" badge). Refer to [Reading an imported
timeline](import-and-export.md#reading-an-imported-timeline) and [Messages and their
levels](#messages-and-their-levels).

A warning you have seen can be acknowledged: **Acknowledge Warning** in
the feature's context menu in the timeline or the Browser, or in the
warnings badge's menu. The feature is then no longer yellow and the
badge no longer counts it, while its tooltip still tells the warning;
**Show Warning Again** brings it back, also in the badge's menu while
other warnings are left. While you edit a sketch, the
Sketch Palette offers the same for the sketch's own warnings: the
**Acknowledge Warning** button under them, or a right-click on one of
them, takes them all together; they then read "Acknowledged warning:"
in gray, still linked to what they are about, and the button and the menu
offer **Show Warning Again**. Warnings about redundant constraints are the
palette's own and stay as they are. Each is a step of the sketch edit:
Undo takes it back, Cancel Sketch takes it back with the edit. A warning
that changes, or a feature that fails, is shown again by itself.

When the features do not fit, a scroll bar shows under them. Turn the
mouse wheel over the timeline to scroll it: down moves to the newer
features on the right, up to the older ones on the left. A sideways
swipe on a trackpad scrolls it too.

The timeline keeps the newest work in view: when a command adds a
feature, the timeline scrolls so that the new feature and the timeline
marker show. Undo, Redo, the playback buttons and a drag of the marker
that ends out of view bring the marker into view too. A feature added
inside a folded group or hidden by the timeline filter brings the folded
group or the filter's mark into view. Editing, renaming, suppressing or
recoloring an older feature leaves the timeline where you scrolled it, so
you can look back at older features without the view jumping. The
History list does the same up and down.

Hover over a feature to preview its geometry in the hover color without changing
selection. A folded group's cell previews its active members. Dashed boundaries
remain visible through solid bodies, so enclosed details can be located. Leaving
the timeline clears the preview. A failed feature has no geometry to preview;
hovering over it highlights the places its error is about, such as the edges and
faces a fillet failed at. Selected features use the same indication
through solids and retain their usual blue shading on visible faces.

After a short pause, the tooltip shows the feature's kind, name, component and
main dimensions, using the same labels as its editor. A failed, suppressed or
rolled-back feature says **No geometry to show**. The tooltip shows just
above the feature's icon (below it when the screen has no room above), so
it never covers the icon: a click anywhere on the icon selects the feature
while the tooltip shows. A sketch whose steps show above the timeline has
its tooltip below the icon, out of the steps' way. The marker's tooltip
shows above the marker in the same way. The selection card names the
selected timeline features and their components and shows their main dimensions.

A selected or hovered Fillet or Chamfer also shows the edges it picked, as
blue lines where they were before the feature rounded or beveled them
away; the parts behind or inside the body are dashed. On a dark background
the lines are a lighter blue with a dark outline. Its own faces are then
shaded amber, so that they stand apart from the lines. The lines only show
where the edges were: they cannot be clicked, and nothing is rolled back or
rebuilt to show them. The selection card names how many edges the feature
picked and its size (for example, **12 edges; Radius: 2 mm**).

**Selection.** A click on a feature selects what the feature made:

- The bodies, the sketch or the construction geometry that the feature
  created
- For a feature that changes a body (fillet, chamfer, hole, shell and
  other such features), the faces that the feature made

Shift+click selects a run of features. Ctrl+click (Cmd+click on a Mac)
adds one feature to the selection or takes it out. These features
highlight nothing:

- A feature after the marker
- A suppressed feature
- A feature whose faces a later feature removed

A click on empty space in the view, or Esc, clears the selection in the
timeline too.

A double-click on a feature edits it, and so does **Edit Feature** in its
context menu: the panel that made it opens with its saved inputs. A Boolean
of solid bodies opens in **Combine**, one of meshes in **Combine Meshes**.
If MitCad cannot read the feature, or cannot open its panel, it says so and
leaves the design as it is. While another command or a sketch is open, finish
that first.

**Rename a feature.** Rename it as you rename a row of the Browser:
click the feature to select it, then click it again after a moment. The
name opens for editing: type the new name and press Enter, or press Esc
to keep the old name. A quick second click is a double-click and edits
the feature instead. A second click with Shift or Ctrl (Cmd on a Mac), a
drag, or a click while several features are selected renames nothing.
F2 and **Rename** in the feature's context menu rename it too. While a
command panel or a sketch is open, or the design is open read-only,
nothing can be renamed: the second click then says why in the message
band, as the menu's Rename does (beside the pointer too when Preferences
› Appearance › Warnings at cursor is on). The same holds for a Browser row.

You can also name a feature while you make or edit it. The title row of
its command panel has a field with the name, after the command's name. For
a new feature the field shows the name that MitCad will give, such as
*Extrude3*. Type another name there and click **OK**: the feature gets that
name, and one Undo takes back the feature with its name. **Cancel** keeps
the earlier name. If you empty the field, the feature gets the default name.
In a narrow panel the field is on a line of its own under the title. A
command that makes no feature, such as Measure, has no such field. While a
command makes several features at once, such as Points from Coordinates with
two points, the field is disabled and each feature gets its default name.
You name a sketch in the same way
in the Sketch Palette (refer to [Sketch mode](sketches.md#sketch-mode)).

**What you pick in the view.** When you click a face, an edge or a body
in the 3D view, the timeline marks the feature that made it with a
dashed ring, and the History list marks its row. For a wall of a sheet
metal body, this is the feature that made that wall: the curved wall at a
rounded corner marks its Corner Round, not the feature that made the
sheet. If the body is in a placed component, or you click an occurrence,
the timeline also marks the features that insert, move or join that
occurrence:

- The feature that made or linked its component, or the pattern that
  placed it
- Move/Copy and Capture Position of the occurrence, and Move/Copy of the
  body
- Joints with either side on the occurrence or on something inside it,
  as-built joints, and rigid groups that hold it

The features of another occurrence of the same component stay unmarked
when they place only that occurrence. Features in the component itself
(such as a Move/Copy of its body) are marked for every occurrence. For an
occurrence that you made empty, pasted or inserted as a copy, the timeline
marks its own entry (see **When components were made and copied**), and
not the entry of another copy. When you pick more than one item, the marks of
all of them show. The marks are not a selection: Delete, the menus and
editing act on what you selected. If no marked feature is in sight, the
timeline scrolls to the last one. A feature in a folded group marks the
group, and a feature that the timeline filter hides is not marked.

**When components were made and copied.** Some operations put a component
in the design without a feature of their own. The timeline and the History
list show an entry for each of them, between the features, where you did
it. The entry has the operation and the name that the Browser shows:

- **New Component** with an empty component: "New Component Bolt:1"
- **Paste** and **Paste New** of a component: "Paste Bolt:2". The entry of
  Paste New is just before the features that it copied. When you paste
  several components at once, each has an entry.
- **Move Features into a Component**, and **Move to Component** with a new
  component
- **Insert Component** as a copy, **Insert from Library** as a copy, and
  a component that the design has already and that you insert again

An operation that has a feature, such as a linked component, Component from
Bodies, a pattern or a mount, shows only that feature.

Use the entries to put a new feature before or after a copy, also between
two copies that you pasted one after the other:

1. Activate the component where the new feature goes.
2. Right-click the entry and select **Roll Timeline Marker Here**. The
   marker goes right after the entry. You can also drag the marker, or use
   the playback buttons: they stop on both sides of an entry.
3. Add the feature.
4. Move the marker to the end.

A click on an entry selects its occurrence in the Browser and in the view,
and a click on the row of the occurrence in the Browser selects the entry.
**Find in Browser** in the context menu shows the row. An entry follows the
name of its component and goes when you delete the occurrence. You cannot
drag, rename, suppress or delete the entry itself, and the numbers of
features do not count it. The timeline filter shows an entry with the
component that it placed and with the component that it is in. An entry
between the features of a timeline group is in the group, and folds with
it.

An entry only shows when the component came. With the marker before an
entry, the component stays in the design. A change to a component that is
placed more than once still changes all its occurrences. Designs that you
made with an earlier version have no entries for what was done before.

**Mounts made together.** Components that you mounted in one go with
Mount Component are one item, for example *Mount Bracket × 5*, with an
arrow before it. Click the arrow to show each mount's own icon under a
band, and click the arrow or the band to fold them again. The item shows
the worst state of its mounts. When the marker is between them, half of
its icon is dimmed, and the tooltip or the row says how many are rolled
back. To put the marker between two of them by dragging, open the item
first; the playback buttons step through them in any case. See
[Mount Component](build-tab.md#mount-component).

**The context menu of a feature.** The context menu of a feature has
these entries:

- Edit
- Auto Fix. This entry shows only for a feature with a warning that a
  sketch change caused, such as "a region found again after a change in
  Sketch9" ("2 edges found again …", "a region found as 2 regions …"),
  or an earlier change that joined or renumbered the pieces of a face
  ("a face found again after an earlier change joined its pieces").
  MitCad used what it found in place of the old reference, and the
  warning says so in its second sentence. While you edit such a feature,
  its panel marks the pick the warning is about with the warning icon,
  and the chip counts it ("19 selected, 1 with a warning"); hold the
  pointer over that row to see the pick in the view.
  Auto Fix writes that into the feature, so the warning goes and the
  bodies stay the same. Select several features, or open the menu of a
  timeline group, to fix them all. One Undo takes it back. A reference
  that is gone or that matches several faces is not fixed: the status bar
  tells you to pick it again. The tooltip of such a feature in the
  timeline and in the Browser says that Auto Fix can fix its warning, and
  a click on the warnings badge offers Auto Fix for all of them. A
  sketch saved with an older MitCad can warn that "a mirror's symmetries
  hold some points twice": its Mirror held the points the copied curves
  share once for each curve. Auto Fix rewrites those symmetries so that
  each point is held once; the sketch keeps its shape, and the copies
  still follow their originals. A design with a square or triangular coil
  saved with an older MitCad can warn that "it is not certain which of the
  faces was picked": Auto Fix keeps the face the feature uses now; edit the
  feature and pick another face when that is the wrong one.
- Rename
- Suppress. Select several features to suppress or unsuppress them all
  in one step, in the timeline or as feature and joint rows in the
  Browser. The menu of a selected feature acts on the whole selection;
  the menu of a feature that is not selected acts on that feature only.
  The feature whose menu you open sets the direction: features that are
  already in that state stay as they are. A joint's **Suppress** in the
  Browser works the same way. When other features use what you suppress, MitCad asks
  once and lists them: **Suppress All** suppresses them too, so none of
  them fails, **Suppress Only This** suppresses only what you selected
  (the features that use it then fail), and **Cancel** changes nothing. A
  feature that has a Suppress When… condition keeps following it.
  Unsuppress brings back only the features you selected; one Undo takes
  back a Suppress All.
- Delete. Select several features to delete them all in one step, with
  the Delete key or with this entry. MitCad asks you about the dependent
  features. Refer to **Delete features of a linked design** below.
- Move to Component. For a component made from bodies, the entry is
  **Move the Features That Made It into the Component**.
- Keep as Placement, for a move of components. It takes the move out of
  the timeline, and the components stay where the move put them
  ([Keep a move as the placement](components-and-assemblies.md#moving-features-and-bodies)).
- Roll Timeline Marker Here

**The context menu of several features.** When you right-click one of
several selected features in the timeline, the menu has no entries for one
feature only, such as Edit Sketch, Rename or Suppress When. It has:

- Auto Fix, Suppress Features, Delete and Acknowledge Warning, for all the
  selected features.
- Create Group, when the features are next to each other and in no group.
  When they are all in one group, the menu has Collapse Group and Ungroup.
- Discard History, when the features are all in one component.
- Roll Timeline Marker Here, which moves the marker to the feature that you
  right-clicked.

To edit or rename one feature, select it alone first. A right-click on a
feature that is not selected selects that feature alone and opens its own
menu.

**Delete features of a linked design.** A feature that belongs to a linked
design changes only in that design, so Delete leaves it in place. When you
select such features together with features of your own, MitCad shows one
question before it deletes anything. The question lists what will be
deleted, what will stay and why. A feature of your own also stays when a
feature of a linked design uses it. The question is the same when you select
a body of a linked design together with features of your own. Click
**Delete** to delete only what is listed to be deleted, or **Cancel** to
change nothing. One Undo brings back all that was deleted. When nothing in
the selection can be deleted, the message band says so and why. For a linked
design it also has **Edit in Place** and **Open Linked Design**, which open
the design that has the features.

**Feature names.** Features can have the same name. For example, you can
name a sketch and the extrude made from it both Holder. A name cannot be
empty. New features still get a name that is not in use, such as
Extrude3. Bodies, components and parameters must still have names of
their own. A script or an agent that gives a feature by a name that
several features have must give the feature's id (F2) instead. If only
one of these features is of the kind it needs, for example one sketch,
MitCad uses that feature.

**The marker and the features.** Drag the marker to roll the design
back. Drag a feature to move it. If you drag a feature to a place that
is not permitted, the place shows in red with the reason.

**Failed features and warnings.** The status bar shows "n failed". A
click on it lists the failed features and goes to them. The yellow "n
warnings" is beside it. It lists the features with warnings. The
fallbacks, partial items and placeholders of an import are among them.
It goes to these features in the same way. In the Floating layout,
both are in the header of the Browser ([Layouts](the-window.md#layouts)).

### The History list

The timeline can also show as a list with the name of each feature. In
Preferences › Browser and Timeline, set **Timeline** to **History list**
(**Timeline** section). The timeline then moves under the Browser, in the left
column, in both layouts. Set **Timeline** back to **Strip** to have the
icons at the bottom again. Every open window changes at once.

- Each item of the timeline is a row with its icon and its full name.
  The first feature is at the top.
- The rows have the same colors as the Browser's rows. A failed feature
  is red with the error's badge, a feature with a warning yellow with the
  warning's badge. A feature after the marker or a suppressed feature is
  gray; a suppressed feature is also struck through. A feature that the
  search finds has a tinted row.
- The marker is a bar between two rows, with a handle at its left end.
  Drag it up or down to roll the design back or forward. The playback
  buttons above the list step it as they step the strip's marker. In the
  Floating layout, the cards of the left column stay where they are while
  you drag the marker, also when the Browser gets rows or loses them. The
  marker then follows the pointer row by row. When you release the
  button, the cards fit their contents again.
- A timeline group is a folder row with its name. Its features are under
  it. Click the arrow of the group to fold it or open it. A double-click
  on the group's row does the same. The strip and the list fold the same
  groups.
- Mounts made together are one row, for example *Mount Bracket × 5*.
  Click its arrow for a row per mounted component (*Bracket:1*), and the
  arrow of a component for its joint, points, holes and fasteners.
- A sketch, a construction feature and a feature that made a body have an
  eye, as in the Browser. The eye of a sketch or a construction feature
  shows or hides it. The eye of a feature that made or last changed bodies
  shows or hides those bodies.
- The rows do everything that the strip's icons do: a click selects
  (Shift+click and Ctrl+click too), a double-click edits, the context menu
  has the same entries, F2 renames in the row (a second click on the
  name of the selected row after a moment does too), Delete deletes, and you
  can drag a feature to another place. The tooltip of a row is the
  tooltip of the icon.
- The filter button, the search (Ctrl+F, Cmd+F on a Mac) and its field
  are above the list.

Drag the boundary between the Browser and the list to share the column's
height. In the Docked layout, the list is the Timeline panel, under the
Browser's panel; MitCad keeps the arrangement as it keeps the other
panels. In the Floating layout, the list is a card under the Browser's
card; its chevron folds it, and MitCad remembers that for all designs and
keeps the column's split. While you
edit a sketch, the sketch's work steps show in the list's place
([Sketch mode](sketches.md#sketch-mode)), or at the top of the list's panel or card
when **Sketch steps** is **Above the timeline**. With that choice, the
steps of a sketch you rest the pointer on or select also show at the top
of the list, above its buttons, and not over its rows.

**Row spacing of the History list.** To see more rows in a short list, or
to make the rows easier to read and click, set **History list row
spacing** in Preferences › Browser and Timeline (**Timeline** section).
**Compact** makes the rows lower, but never so low that an icon, a name,
an eye, a group's arrow or a badge is cut. **Comfortable** makes them
higher. **Standard**, the default, is the usual height. The setting is
for the History list only: the Browser keeps its own **Browser row
spacing**. The marker, its handle and the playback buttons work as at
every height, and a drag of the marker still steps one row at a time.
The list changes at once in every window and both layouts. MitCad keeps
the choice for the next start; **Restore Defaults** for Browser and
Timeline sets it back to **Standard**.

### Timeline filter and search

**The timeline filter.** The filter button is after the playback
buttons. It shows the features of some components only. The filter has
these choices:

- All Components
- Active Component. The filter obeys the radio button in the Browser.
- A component that you select from the list.

Include Subcomponents adds the components that are put in the chosen
one.

A new window starts at Active Component with Include Subcomponents on.
While the root component is active, the timeline shows all features.
When you activate a component, the timeline shows only the features of
that component and of its subcomponents.

MitCad saves your choice of All Components or Active Component, with
Include Subcomponents. The next window and the next start use it. A
filter on one component that you select from the list applies only to
its window. MitCad does not save it.

The filter button is highlighted while the timeline hides features. Its
tooltip names the filter and tells how many features the timeline
shows. While features are hidden, the name of the filter also stands beside
the button, for example *Active Component (Base) with Subcomponents*. In
the History list it stands below the buttons. To see the full history,
click the filter button and choose All Components.

**Show in Timeline Only** on the Browser row of a component does the
same. The joints and rigid groups that put an occurrence of a shown
component in place stay in the timeline.

**Show in Timeline Only** on the Browser row of a body shows the history
of that body only, in the timeline and in the History list:

- The feature that made the body, and every later feature that can
  change it.
- The features that those features use, such as sketches, construction
  geometry and the other bodies they read, also when these are in other
  components.
- The step that put the body into a component of its own, and the joints
  that put that component in place.

For a body made with [Clone Body](modify-features.md#clone-body), the clone's view shows
the source's features up to the copy, the copy, the step that made the
clone's component and the clone's own later features. The source's view
shows the same shared features, the copy and the source's own later
features. The filter applies only to its window and MitCad does not save
it. The filter button's tooltip names the body. **Show All in Timeline**
shows all features again.

The other features take no room. A dotted mark stands for each run of
them. The marker still rolls back every later feature, shown or not.
Its tooltip says how many hidden features it rolled back. The playback
buttons step between the shown features only. A feature that you drag
lands directly before or after a shown neighbor. Find in Timeline on a
hidden feature shows all features again in that window.

**The timeline search.** The search opens a field on the timeline.
Open it in one of these ways:

- Click the magnifier after the filter button.
- Press Ctrl+F (Cmd+F on a Mac) while the timeline or the Browser has
  the keyboard focus.
- Select Edit › Search Timeline.

The search finds the features whose name or type contains every word
that you type. Examples are "fillet2", "rounded edge", "fillet" and
"construction plane". A "quoted phrase" is one word. The search looks
only at the features that the timeline filter shows.

The Browser and the timeline show the joint origin of a mount frame by
the frame's name in words, such as "End A" for `mount:end_a`. The search
finds it by both names. Rename starts with the stored name.

The matches are outlined in orange. They are also listed above the
field with the color and the name of their component. This is
necessary because imported designs repeat names across components.

Move between the matches in these ways:

- Enter or Down goes to the next match.
- Shift+Enter or Up goes to the previous match.
- A click on a listed match goes to that match.

MitCad scrolls the match into sight and selects it. The selection is
the same as the selection of a click on the feature.

You can type filters in the same field. The filter menu of the field
also gives them:

| Filter | Finds |
| --- | --- |
| `in:Part` | The features of the components whose name contains the text. For a name with spaces, type `in:"Two words"`. |
| `is:failed` | The failed features |
| `is:warning` | The features with warnings, as the yellow "n warnings" counts them |
| `is:note` | The features with a note of the import (information); also `is:info` |
| `is:suppressed` | The suppressed features |
| `is:rolled-back` | The rolled-back features |

Filters of one kind are alternatives: `is:failed is:warning` finds
either. Filters of different kinds all apply: `fillet in:Cover
is:warning` finds the fillets with a warning in the Cover components.

Press Esc to close the search. When you clear the search, MitCad brings
back the scroll position and the selection from before the search. But
if you selected something else in the meantime, MitCad keeps that
selection.

### Messages and their levels

Every message of MitCad has a level. A level looks the same everywhere:
on the status line, in the Browser, on the timeline, in the selection's
card and in a command's panel. A color never says the level alone: an
error and a warning also have their icon and their word.

| Level | When | Looks like |
| --- | --- | --- |
| Error | The result is missing: the work stopped. A feature that builds nothing, a file that was not written, conflicting constraints. | A red circle with "!", the word "Failed", red text. In a command's panel, a red box. |
| Warning | It ran, but something is wrong or left out. A fillet that lost some of its edges, a partial import, a broken annotation, redundant constraints. | A yellow triangle with "!", the word "Warning", yellow-brown text (yellow on a dark theme). In a command's panel, a yellow box. |
| Information | A fact that needs nothing from you. A note of an import, a done export. | Plain text; a blue "i" badge on the timeline. |
| Success | The answer to a check that you asked for, such as "up to date". | A green check mark. |

A hint (the next step of a command) and progress ("Computing
inspection…") are plain text. While a command's preview is computed for
longer than a moment, a small spinner turns just before OK and Cancel
(its tooltip: "Computing preview…"); it takes no room of its own, so the
panel keeps its size while you drag a handle. Cancel or Esc stops the
preview at once, also where the geometry kernel is still working on it,
and closes the command without changes. States such as suppressed, rolled back or hidden are no
level: MitCad draws them faint or struck through.

An error or a warning in a command's panel stays in its box until you
fix the value or change the selection. An import or an export with
warnings says so once on the status line, with their count and the
first one. The import's report and the log have them all.

### Find in Design

Find in Design is a window beside the Browser. It finds components and
bodies by name, and it acts on all the matches at the same time.
Designs with thousands of elements need this. Open it in one of these
ways:

- Click the magnifier on the title row of the Browser.
- Select Edit › Find in Design.
- Use the command search.

**The search text.** MitCad matches the text anywhere in a name. The
case of the letters makes no difference. `*` stands for any characters,
and `?` stands for one character. Examples are `bracket*left` and
`plat?`.

**The list.** Components and Bodies select what the list shows.
"Visible only" or "Hidden only" narrows the list. The list changes with
the text as you type, after a short pause. It also changes with the
design when the design changes. Each row shows the name, the kind and
the place in the assembly. The window also shows a count such as "238
bodies, 12 components".

The search looks at the names of the design, not at the rows of the
Browser. Thus it also finds the branches that are folded or that were
never opened. A component that is put in place twice gives one row for
each place for each of its bodies. But the body is one body. Thus,
when you hide it, it is hidden in every place.

**Selection in the list.** When you select rows, MitCad selects them in
the view and in the Browser. Select All and Select None select the
rows of the list. A double-click on a row shows the row in the
Browser.

**The buttons.** The buttons act on the selected rows. When no row is
selected, they act on all rows.

| Button | Effect |
| --- | --- |
| **Show** | Shows the rows, as the eyes of the Browser do. One Undo step undoes it. |
| **Hide** | Hides the rows, as the eyes of the Browser do. One Undo step undoes it. |
| **Appearance…** | Starts the Appearance tool with the bodies picked. The bodies of a component are picked for it. |
| **Select** | Makes the results the selection, for every command that takes a selection. |

The debug log records each action with its count, for example "hid 238
bodies".

### Parameters and expressions

A value that you type into a sketch dimension or a feature becomes a
parameter. For example, the width and the height of a rectangle become
the dimensions and the parameters `d1` and `d2`. The depth of an
extrude and the radius of a fillet are parameters too. The values of a
gear, for example its **Module**, **Teeth**, **Pressure Angle** and
**Face Width**, are also parameters. You can type expressions into
them, and you can change them later in the parameters.

**Edit Parameters.** Open **Edit Parameters** from the Manage tab,
from the Edit menu, or with its button at the end of the navigation bar
at the bottom of the view, which is there in every workspace and in
sketches (in a drawing, in the drawing's bar). It lists the user parameters and the model
parameters with their expressions and comments, each kind on a tab of
its own: **User Parameters** has your own parameters, their groups, the
**Published** parameters and the empty row for a new one; **Model
Parameters** has the dimensions and values of the sketches and features
under the feature that owns them. **Form** shows the design's form and
**Tables** its tables. On Windows and Linux, Alt+U, Alt+M, Alt+F and
Alt+T open the tabs. On macOS, Command+Shift+] and Command+Shift+[ (or
Control+Tab and Control+Shift+Tab) open the next and the previous tab.
Drag a tab to put the tabs in another order;
MitCad remembers the order the next time you open Edit Parameters.
The **Comment** column takes the room the other columns leave free; the
limits' columns are as wide as their headings and values. A comment too
long for its column ends in "…": point at it to read it whole.
In a narrow window the parameters' names stay whole: the **Slider**
column is hidden first and then **Min**, **Max**, **Step** and
**Strict**; make the window wider to see them again.
Edit Parameters opens where you last closed it, at the size you left
it, also in another design and after a restart, for example on a second
display. If that display is no longer connected, the window opens on a
connected one, wholly in view. The column widths you drag come back
too; the **Comment** column still takes the free room, and in a window
too narrow for them the columns get narrower as before, the slider and
the limits hidden first; shown again, they have the widths you dragged.
If you leave the Parameters window open, it also opens by itself for the
next design you create or open, and when you start MitCad with a design.
Close it, and it stays closed until you choose Edit Parameters again. It
does not open by itself for a design that is read-only.
A row under the window's title shows the design's name after a dot in
the color of its tab, as a floated Browser does. The row follows the
design when you save it under another name, rename it or choose another
**Tab Color**.
With several designs open in tabs, the window shows the design you
are looking at: when you open or choose another design, that design's
parameters take its place. Other windows of a design, such as
Configurations or Materials, also go with its tab and come back when you
choose the tab again.

**Compare the parameters of several designs.** Select **Keep visible**
beside the design's name (Alt+K on Windows and Linux) to keep that
design's Parameters window open when you choose another tab. The other
design's window opens beside it, or a little lower where the screen has no
room for both. Select **Keep visible** in each window that you want to
keep in view. You can read, scroll and search a kept window without
leaving the design you are looking at. When you change a value in it,
undo there, or choose **Find in Browser** or **Find in Timeline**, MitCad
first shows that design's tab, so you always see the design that changes.
If you choose another tab while the change waits for a computation, the tab
you chose stays.
Clear **Keep visible**, and the window goes with its tab again. It is off
each time you open Edit Parameters.

Import…, Export… and **Edit Formula…** (Alt+E) are on both parameter
tabs, and Edit Formula… works on the row you selected on the tab you
see. To change a value,
double-click it and type a number such as `50` or an expression such
as `d2 * 2`. MitCad computes the design again. A fillet stays on the
same edges. MitCad refuses a change that makes a cycle or has a wrong
unit. The refused change stays in the cell in red with the reason.
When you rename a parameter, MitCad updates the expressions that use
it.

To rename a user parameter, double-click its name. You can also rename
it as you rename a row of the browser: click its name to select the row, then click the name again
after a moment. A quick second click is a double-click and also opens
the name for editing.

**Add and delete user parameters.** The last row of **User
Parameters** is empty and says *New parameter*. Click **Add User
Parameter** above the table, beside **New Group…**, or click the empty
row: MitCad scrolls a long list down to the row, opens **User
Parameters** if you closed it, and puts the cursor in the name. If a
search or **Only limited** hides the row, the button clears them first
(its tooltip says so, and the line below the table tells you what it
cleared); what you typed in the row stays. Type a name,
press Tab, type the value or an expression, and press Enter. The row
becomes a user parameter, and a new empty row below it is ready for the
next one: type the name, Tab, the value, Enter, and so on. Tab goes from
the name to the expression, then to the comment and the unit;
Shift+Tab goes back. The unit starts with the unit of the design;
choose **Number** for a number without a unit or **Text** for a text.
If you click another row, the parameter is also made when it has a name
and an expression. If MitCad cannot make it, for example because the
name is taken, the row keeps what you typed, and the line below the
table tells you why. When you change what the row holds, for example
correct the name and press Tab, that reason goes away, and the value
you typed stays; press Enter to make the parameter, and MitCad checks
the row again. If you press Enter after a name without an expression,
the line below the table asks for the expression and the cursor is in
the row's expression, so you can type it at once and press Enter. Each
new parameter is one undo step. The empty row
stays last when you sort the table, and it is hidden while you search
or show only limited parameters. To delete a user parameter, click the
delete button at the end of its row, right-click the row and choose
**Delete**, or select one or more rows and press Delete (on a Mac also
the delete key above Return). The button and the menu's Delete are gray
while something uses the parameter; point at them to see what, and the
Delete key says it under the table. Undo brings the parameters back.
**Import…**, **Export…**, **Edit Formula…** and **OK** are in one
row at the bottom of the window.

**Undo and Redo in Edit Parameters.** While the table has the keyboard,
your Undo and Redo keys (Ctrl+Z and Ctrl+Y or Ctrl+Shift+Z, or what you
set in Keyboard Shortcuts; ⌘Z and ⌘Y or ⇧⌘Z on a Mac) take back and redo
the design's steps, as in the main window: the parameter and the shape it
drives change back together. While you type in a cell, the same keys
undo and redo your typing in that cell only.

**Where a parameter is used.** To see what a parameter controls before
you change it, right-click its row in Edit Parameters and choose **Where
Used…**. You can do the same on a dimension in a sketch, and in any
value field of a command or of a sketch dimension: right-click it and
choose **Where Used…**. The window lists every use of the parameter in
the design: the sketch dimensions and the fields of features that use
it, the formulas of other parameters, and other uses such as a
suppression condition, a body's appearance, the name of a component, an
Equation Curve, an option of a linked design, a CAM setup or a drawing.
**Reached**
says **Directly** when the dimension or field refers to the parameter
itself, or **Through depth** when it uses another parameter, here
`depth`, whose formula refers to it. Fields are named as their panels
name them: an Extrude to two sides lists **Distance** and **Distance 2**
as two uses. A use inside a component names the component with its
feature, for example **Sketch1 in Bracket**. When a value refers to several
parameters, for example `width + gap`, choose the parameter in
**Parameter** at the top; the dimension's or field's own parameter is
there too. A parameter that nothing uses shows an empty list. The window
only shows: the design, the selection and what you typed in an open
command stay as they are.

**What an object depends on, and what depends on it.** Right-click a
feature in the Timeline or the Browser, a body, a sketch, construction
geometry, a joint or a component in the Browser, or an item in the view
(in **Inspect** there), and choose **Dependencies…**. The window shows the
object in bold, what it is made from above it under **Made From**, and
what is made from it below it under **Used By**: sketches that project
it or lie on its faces, features that take its profiles, features in
other components, joints that place components on it, and the
parameters it uses. Each row says why, for example **Profile** or
**Sketch plane at Base:1** (another component's face, at the placement
you picked it in), and what is wrong: **Source is gone** for a projection
whose edge or face no longer exists, **Missing**, **Fails** with the
reason, **External** for a linked file or the assembly around a design you
edit in place, **Circular** where a path leads back to an object above
it. Open a row's arrow to follow the path further: from a failed fillet
you can go through its extrusion and sketch to the projection that lost
its edge and the master sketch. Choosing a row highlights what is used of
its object and moves the view to it: under a constraint, the face you gave
it on that component; under a fillet, the edges it rounds; under a sketch,
the face it lies on. A row that uses no single face or edge, such as a
whole body, and the object in bold highlight the whole object. When a row
has nothing to show in the view, a parameter or a sketch used as a profile
for example, the view stays where it is. The window stays open while you
work in the view: orbit, pan and zoom as usual. To see the row's whole
object, choose **Fit**, or press F6 (Cmd+0 on macOS) while the window has
the keyboard; Fit is off for a row whose object has nothing to show, such
as a parameter or a linked file. Rest the pointer on a button that is off
to read why. Choosing **Dependencies…** on another object shows it in the
same window. **Find in Browser**, **Find in Timeline** and **Edit** take you
to the object, and
**Show Dependencies** shows the chosen object's own. Under **What If**,
choose **Edit It** or **Delete It** to list everything that change may
affect and the components they are in, before you make it: **Loses an
input**, **May change** and **Fails now**. Whether they still build is
known only once the change is made; with a command open on the object,
its preview tells you which of them it built and which fail. The window
only shows: nothing in the design changes. When the design changes
while the window is open, for example with an Undo or a recompute, the
window lists the design as it is now: an object
that is gone has no row and no highlight. If the object the window shows
is gone itself, the window says so. The window's title names the object
you opened it for, also after you rename it.

The setups and operations of the CAM are listed too, for example **Pocket 1
in Setup 1** under **Used By** of the sketch it cuts. A setup is made from
its bodies, its stock, its fixtures and what its work zero and its toolpath
patterns are picked from; an operation from its setup, what you picked for it, the
parameters in its values and the earlier operations it goes by, such as the
roughing a rest machining follows. Click its row to select it in the
Browser, or right-click a setup or an operation there and choose
**Dependencies…**. When you delete a sketch or a feature that setups or
operations use, MitCad names them first: they stay, without what you picked
for them.

**Making a model parameter a user parameter.** A sketch dimension's or a
feature's value, such as the distance of an Extrude, is a model
parameter: it belongs to its sketch or feature. To keep it as one of your
own, right-click its row on the **Model Parameters** tab and choose
**Move depth to User Parameters** (with the parameter's name). It moves to
**User Parameters** with its name, formula and value, and the sketch or
feature goes on using it by its name: the shape stays as it is. Select
several model parameters to move them together. One Undo takes the move
back. A parameter that more than one value uses (two dimensions, or a
feature and another feature that refers to it) stays where it is, and
the message under the table says why. In a sketch, the dimension's own
context menu has the same entry. A model parameter has no ★: only user
parameters are published, so move it to User Parameters first; its ★
cell says so when you point at it.

**Long expressions.** While you edit an expression in its cell, the
editor grows with the text over the next columns, up to the width of
the table, so that you see the whole expression. An expression longer
than the table is wide shows whole, wrapped, under the editor. The
**fx** button in the cell opens **Edit Formula** with what you typed
in the cell so far, on every row. **OK** applies the formula, and its limits, as one
step that Undo takes back; **Cancel** leaves the parameter as it was.
In the empty row, **fx** (or **Edit Formula…** at the bottom of the
window) opens Edit Formula for the new parameter: **OK** makes the
parameter with the formula, as Enter does, and **Cancel** makes
nothing. If the row has no name yet, it keeps the formula and asks for
a name. **Edit Formula…** also takes what you typed in a cell that you
are editing. Typing part of a name in a cell lists the parameters that
match it; nothing opens when you only click into a cell.
While you type an expression in the empty row, the line below the table
tells you at once what is wrong with it, for example a name that no
parameter has.

**Sort the parameters.** Click a column's header to sort the rows by
that column. Click it again for the reverse order, and a third time to
go back to the order in which you made the parameters. The arrow in the
header shows the column and the order. The rows sort inside their
groups: Published, User Parameters and each feature of Model Parameters
stay where they are. Value, Min, Max and Step sort by their numbers, so
`1 in` comes after `20 mm`; lengths come first, then angles, then
numbers without a unit, then texts. Name, Unit, Expression and Comment
sort as text, with numbers in their order (`d2` before `d10`). ★,
Strict and Slider put the rows that have them on first. Empty cells
come last. When you change or add a parameter, its row moves to its
place in the sort and stays selected. Edit Parameters opens with the
sort that you chose last.

**Groups of parameters.** When a design has many user parameters, put
them in groups by what they belong to, for example **Table**,
**Cabinet** and **Material**. Click **New Group…**, type a name and click
OK. The group is a row under User Parameters, and you can open and close
it. To make a group inside another group, select the group first, or type
a path such as `Cabinet/Doors`. To put parameters in a group, select them
(hold Shift or Ctrl to select more than one) and drag them onto the
group's row, or right-click them and choose **Move to Group** and the
group. While you drag, the row under the pointer has a green frame where
the parameters can go and a red frame, with the no-entry pointer, where
they cannot, such as Model Parameters; letting go on a red row changes
nothing. **Move to Group › New Group…** makes a new group with the
selected parameters in it. To take parameters out of their group, drag
them onto **User Parameters** or choose **Move to Group › User
Parameters**. A parameter that you type in the empty row comes directly
under User Parameters; move it into a group in the same way. To type a
new parameter directly in a group, right-click the group's row and
choose **Add User Parameter**: an empty row opens at the top of the
group (the group opens if it was closed), ready for the name. Press
Enter, or leave the row, and the parameter is made in that group, where
the sort puts it, and stays selected; **Edit Formula…** makes it in the
group too. Undo takes back the parameter and its place in the group
together. What you typed in another group's empty row, or in the row at
the end of User Parameters, stays there until you finish it. To rename
a group, double-click its row or press F2. To delete a group,
right-click its row and choose **Delete**. The parameters of the group
are not deleted: they move up one level, into the parent group or back
under User Parameters. MitCad asks before it deletes a group that has
parameters. A published parameter shows both in Published and in its
group. The search field finds groups by their names too, with all their
parameters. Each change of the groups is one undo step, and the groups
are saved with the design. A design that was saved before groups existed
opens with all its parameters directly under User Parameters.

**See where parameters are used.** To follow a parameter through the
design, choose a grouping in the list at the top of Edit Parameters.
**Group by model location** lists each place that uses parameters as a
heading, for example `Sketch1 – Extrude1 – Body1 – Peg:1 – Assembly:1`:
the sketch, the feature, the body and the components, from the inside
out. The parameters that the place uses are under it. A parameter that
is used in several places is under each of them, and a component that
is placed twice has a heading for each placement. Other parameters'
formulas and other uses, such as the configurations, have headings of
their own, and **Not Used** at the end lists the parameters that nothing
uses. **Group by parameter name** turns it around: under each parameter
are the places that use it, or **No uses**. In the second list, choose
**User parameters** to group only your own parameters (the model's stay
under their features in Model Parameters) or **All parameters**. The
headings follow the direction of the sort. You edit the parameters in
the grouped rows as in the others: a parameter that shows in several
places is one parameter, and every row of it changes with it. You can
add a parameter in the empty row at the end. Right-click a name in a
heading, for example the body or a component, and choose **Find in
Browser** or **Find in Timeline** to find it there (a click beside the
names lists them all): a body is found in
the timeline by the feature that made it, and a component shows only its
features in the timeline. While a sketch is open, the groups change as
you change its dimensions. MitCad remembers the grouping of each design,
also after a restart. Choose **Standard view** to see your own groups
again; the grouped views do not change them. Standard view is the view
without a grouping: your saved groups on User Parameters and the model's
parameters under their features on Model Parameters. With **All
parameters**, each parameter tab groups its own parameters: User
Parameters your parameters and Model Parameters the model's.

**Search every tab.** The **Search** field at the end of the tab row is
there on every tab. It finds the parameters by their names, comments,
groups and uses on both parameter tabs (with **Only limited**, only the
limited ones), the labels, help and values of the fields on the Form
tab, and the names, comments, column headers and cells of the tables on
the Tables tab. Each tab with a match has its title in the search's
color. If the tab you see has a match, it stays; otherwise the first
tab with a match opens and shows its first match, and you can go on
typing. When nothing matches, the tab you see stays. Clear the field to
see every row and tab as before.

**Edit Parameters while you edit.** You do not have to finish a
sketch or close a feature panel to change the parameters. In a sketch,
open **Edit Parameters** from Sketch › Modify, from Manage ›
Parameters, from its Quick Access button or from the command search,
also while a sketch tool is active. The sketch stays open, and its dimensions and geometry follow
each change at once. Undo in the sketch takes a change back. In a
feature panel, click the **Edit Parameters** button at the right of
the panel title, or use the command search. The panel stays open
with your values, expressions and selections. MitCad calculates the
values in the panel and the preview again after each change. If you
rename a parameter, the expressions in the panel use the new name. A
change stays when you cancel the panel. When you click OK in the panel,
the change and the feature are two separate undo steps. You cannot
change the name or the expression of a value of the feature that you
edit in the parameter table. Change it in the panel. Click OK in the
parameter table to go back to the sketch or the panel.

**Use a parameter from the table in a sketch value.** While a sketch
value waits for you to type it, you can take a parameter from Edit
Parameters with one click. This works for the value of a dimension that
you place or edit, and for the values of a drawing tool such as the
diameter of a circle. Keep Edit Parameters open beside the sketch. Find
the parameter: scroll to it, open its group, or type in **Search**. Then
click its row once. MitCad puts the name of the parameter into the value,
in place of the selected text or at the cursor, and the value stays open.
Type an operator such as ` / ` and click more parameters if you need a
formula, then press Enter. The dimension or the geometry follows the
parameter after that. If the value cannot use the parameter, for example
an angle as the whole value of a length, the value does not change and
the line under the table tells you why. A double-click still edits the
cell. When no sketch value waits, a click only selects the row.

**Published Parameters.** Click the ★ of the parameters that you change
often, then click **Published Parameters** in the Manage tab's Parameters
group. Only user parameters have a ★: a model parameter is moved to User
Parameters first (see **Making a model parameter a user parameter**
above). The ★ publishes a parameter: it puts it on the design's form (see
**The design's form** below). Publishing stays in the design: another
design, also one of the same project, cannot use the parameter in its
expressions; to copy parameters into another design, use **Export…** and
**Import…** (see **Parameters as CSV files** below). A card opens in the left column, above the
Browser (in the Docked layout a panel of its own). It lists the published
parameters in the order of the Published group of Edit Parameters: the
name on the left, the value on the right, the expression
as it is saved (`1200 mm`, `4`). Type a new value and press Enter, or click
elsewhere: MitCad changes the parameter and computes the design again,
one undo step. A number without a unit gets the parameter's unit. Esc
puts the old value back in the field. When a parameter uses other
parameters, its formula is in the field and its value is in a small gray
line under it (`= 60 mm`). When a parameter has a minimum and a maximum,
a slider is under its name and value. While you drag the slider, the
field and a tip at the handle show the value. When you release the
handle, MitCad changes the parameter. The arrow keys move the slider one
step. When MitCad refuses a value, for example above a strict maximum,
the field keeps what you typed in a red frame with the reason under it,
and the parameter keeps its value. The card follows every change, also
from Edit Parameters, Undo or a configuration. Without published
parameters, the card tells how to publish them and has **Open
Parameters…**. The button in the card's title opens Edit Parameters, and
× hides the card. Click **Published Parameters** again to hide or show
the card. MitCad shows it again at the next start when you left it shown.
(Before, the card was called Favorite Parameters and the ★ marked
favorites.)

**The design's form.** A design that other people configure, such as a
shelf bracket with a width, a finish and optional holes, can give them a
form instead of the parameter table. The **Form** tab of Edit Parameters
shows the form as its user sees it: a section for each parameter group
that holds published parameters, with the group's icon, title and help,
and a control for each published parameter: a field for a number, a spin
box for a whole number, a check box for a yes or no, a drop-down or
pictures for a choice, a slider where you want one. Hold the pointer over
a field, or click its **?** mark, to read its help. When the design has
configuration rows, the **Preset** drop-down at the top sets all the
values of a preset at once; it says **Custom** while the values match no
preset. With **Only these rows**, choosing the options chooses the row:
there is no drop-down, and the row the options chose shows under the
fields, by its designation (or its name). A **Row** drop-down is there
only where the options cannot tell the rows apart. A change on the form
changes the design at once, one undo step for each change. When the
configuration's rules adjust other values, a line at the top of the form
says which; a refused change says why there.

**Change several parameters and update once.** When the design takes long
to compute, clear **Update on each change** at the bottom of the Form tab.
Your changes then wait: the form shows them and follows them (fields that show
or hide, allowed values, warnings), but MitCad does not compute the design
yet. A dot after a field's name marks a value that is not applied; hold the
pointer over the field to see the value the design has. The names of the
parameters you changed are also at the bottom, after *Not applied*.

- **Apply Changes** applies all the changes together. MitCad computes the
  design once, and one **Undo** takes them all back. If a rule refuses the
  values, the line at the top of the form says why, and your changes stay
  so that you can correct them.
- **Revert Changes** drops them all: the form shows the design's values
  again.

If you go to another tab, close Edit Parameters or start a command while
changes wait, MitCad asks whether to apply them. **Apply** applies them,
**Discard** drops them, and **Cancel** takes you back to the form with your
changes. A **Preset** sets all its values in one update, so it is applied as
soon as you choose it. MitCad remembers how you left **Update on each
change**. To keep whole sets of values and switch between them, save them as rows in
[Configurations](configurations.md).

Right-click a parameter or a group on a parameter tab, or a field or a
section on the Form tab, and click **Form Properties…** to choose how it
shows on the form:

- **Type** of a parameter: Automatic (from its unit and its limits), or
  Number, Integer, Boolean (a check box, 1 or 0), Choice (one of its
  allowed values) or Text.
- **Published**: on the form, not on it, or as its group is.
- **Label** and **Help**: the name the form shows instead of the
  parameter's or the group's own name, and a sentence or two of help.
- **Widget** of a parameter: Field, Slider (needs a minimum and a
  maximum), Check box, Drop-down or Pictures; Automatic picks the one for
  its type. For a choice, give each allowed value a label, and for
  Pictures a picture: an image file beside the design or the name of a
  MitCad icon.
- **Visible when**: a condition, such as `Holes`. The field or the
  section shows only while it is true. Click **fx** to write it in the
  Formula Editor.
- **Per occurrence** of a parameter: where the design is inserted into
  another design, each occurrence keeps its own value (for example a
  label's text) instead of one value for the component.
- **Formula** of a parameter: its default value as a formula, such as
  `if(Width > 4; 6 mm; 5 mm)`. A value typed on the form overrides it,
  and the field then has a reset button that puts the formula back. **By
  formula** is the same in the dialog: on, the value is the formula's;
  off, the parameter keeps the value it has now.
- **Icon** and **Starts collapsed** of a group, and the order of its
  parameters and subgroups on the form: drag them in their lists, or use
  **Move Up** and **Move Down**.

**Units in the table.** The **Unit** column tells the unit of each
parameter, so the **Value** column shows only the number in that unit:
`25.4` for a millimeter parameter of `1 in`. The **Expression** column
leaves out the unit of a single number in the parameter's own unit:
`10 mm` and `10` both show `10` in a millimeter parameter. An expression
in another unit (`1 in`), a formula (`d1 * 2 + 1 mm`) and a text keep
all their text. This changes only what the table shows: the expression
stays as you saved it, and when you edit the cell or open **Edit
Formula…**, you see the whole saved expression, for example `10 mm`.
When you change the unit of a parameter, a number without a unit, such
as `10`, takes the new unit. A number with the parameter's unit keeps
its size in a unit of the same kind: `10 mm` stays 10 mm in **cm** and
then shows its unit. In a unit of another kind, the number that the
**Expression** column shows stays: `0.2 mm` becomes `0.2` when you
choose **Number**, and `0.2 deg` when you choose **deg**. **Undo** brings
back the old expression and unit in one step. A formula, such as
`d1 / 3`, stays as it is; if it still gives a length, MitCad refuses the
new unit and tells you what to write instead, for example
`d1 / 3 mm`. Type that into the **Expression** cell first, then choose
the new unit. As a **Number**, the parameter can still give lengths: a
feature's length reads its number in millimeters, and a formula such as
`gap + 1 mm` in the unit of the parameter that has the formula. If
keeping the number would change another parameter or a feature, MitCad
refuses the new unit and says what would change, for example "rim would
change from 0.12 cm to 0.3 cm". A
parameter that a feature or a formula uses as a length cannot become an
angle: MitCad refuses the new unit and names the feature or the
parameter that needs a length.

**Aligned numbers.** In the **Expression** and **Value** columns, the
decimal separators of the numbers are on one vertical line. A whole
number such as `3` has its separator after the last digit. A unit that
an expression keeps, such as `in` of `0.5 in`, is in a column of its
own, so a unit of another length does not move the numbers. A formula
such as `d1 * 2` stays a text. MitCad does not change the value or the
expression for this: when you edit a cell, you see and change the whole
text. If a column is too narrow for its numbers, make it wider.

**Limits.** A parameter can have a minimum, a maximum and a step, so
that you do not need a formula such as `min(max(…))`. Type them into the
**Min**, **Max** and **Step** columns of Edit Parameters. The minimum
and the maximum are expressions in the unit of the parameter and can
use other parameters, for example `Wall * 2`. The step is a positive
value, for example `1` for whole numbers or `0.2 mm`. Clear a cell to
remove the limit.

The value of a parameter with limits is the result of its expression,
limited to the minimum and the maximum and rounded to the step. The
steps start at the minimum (at zero without a minimum). A result
exactly between two steps goes to the upper step. The expression stays
as you typed it. The **Value** cell shows the result and the limited
value with a mark, for example `372 → 300 ▲max` (also `▼min` and
`◆step`). Its tooltip tells which limit took effect and where the limit
comes from. While you type an expression, the message line below the
table tells you at once if the value will be limited. Select **Only
limited** to see only the parameters whose value a limit changed.

Select **Strict** if a value outside the limits is an error: MitCad
then refuses such a value, as it refuses a wrong unit, and tells you
why. A parameter with a minimum and a maximum has a slider in the
**Slider** column. Drag it, or click its handle and use the arrow keys,
Home or End. While you drag the handle, the row's expression and value
and a tip at the handle show the value; MitCad computes the design when
you release it. Each change is one undo step.

If a feature limits the value that a parameter gives it, for example
the quantity of a pattern (1 to 10000, whole), the Min, Max and Step
cells show these limits in gray until you give the parameter limits of
its own. A feature panel field shows the same mark when its parameter
has limits, and so does the tooltip of a sketch dimension. The limits
are saved with the design and stay when you apply a configuration.

**Expressions with units.** A value field takes an expression with
units, for example `20`, `2 in` or `d1 * 2`. The value or an error
shows below the field. An expression can use the parameters of the
design and functions such as `max`, `sin` and `cos`. For example, a
point dimensioned from a center with `r * cos(a)` and `r * sin(a)`
moves with `a` through all four quadrants.

**Decimal comma and decimal point.** A number takes a decimal comma or
a decimal point. `1,5 mm` is `1.5 mm`, and MitCad shows it as `1.5 mm`.
A comma directly between two digits is a decimal comma. Any other comma
separates the arguments of a function. A `;` always separates the
arguments. Thus `max(a, b)`, `max(1, 5)` and `max(1; 5)` have two
arguments, but `max(1,5)` is `max(1.5)`. There are no thousands
separators: `1,000` is 1, and `1 000` is an error.

**Inch and foot marks.** A `"` directly after a number means inches,
and a `'` means feet, with or without a space between: `.875"` is
0.875 in (22.225 mm, also in a design in mm), `2.5 "` is 2.5 in and `3'`
is 3 ft. Two single quotes, `2''`, are inches too. Feet and inches
together add up: `3' 6"` is 3 ft 6 in (42 in). The value below the
field shows the converted value. Only a number takes a mark; elsewhere
quotes enclose a text, as in `'Width'` or `VALUE(d1; "in")`.

**Fractional inches.** A whole number and a fraction with a space
between is one number: `1 5/8"` is 1.625 in, and `1 5/8` is 1.625 in a
design in inches. A fraction with the inch mark is one number too:
`5/8"` is 0.625 in. Feet and fractional inches add up: `10' 2 1/2"` is
122.5 in. You can use them in formulas: in a design in inches,
`1 5/8 - 7/8` and `(1 1/2)/2` are both 0.75 in. A fraction without the
inch mark is a division (`5/8` is 0.625, `1/2 in` is one divided by two
inches), and a hyphen subtracts: write `1 5/8"`, not `1-5/8"`, which is
`1 - 5/8"`. Only directly after a foot mark does a hyphen join feet and
inches, as in `10'-2 1/2"` (122.5 in) or `0'- 3/4"` (3/4 in); with a
space before it, `3' - 6"` is 3 ft minus 6 in. The design keeps the
expression as you typed it.
To also show lengths as fractions, see [Units](#units).

**Formulas like in a spreadsheet.** An expression can use the functions
and the syntax of spreadsheet formulas. All expressions that you wrote
before work as they did.

- The case of a function name does not matter: `FLOOR`, `Floor` and
  `floor` are the same function. `PI` and `pi` are the same too. The case
  of a parameter name and of a unit matters: `d1` and `D1` are two
  parameters, and `MM` is not a unit. A parameter cannot have the name of
  a function in any case, for example `Max` or `Sum`. When an older
  design or an imported file has such a parameter, MitCad gives it a new
  name, for example `Max_1`, tells you so, and changes the expressions
  that use it.
- Inside parentheses a single `=` compares, as in a spreadsheet:
  `IF(GridX = 6; a; b)`. `==` also compares. At the start of a field,
  `width = 40` still names the parameter of the field.
- Rounding: `ROUND(x; 2)` rounds to two decimals, `ROUNDUP`,
  `ROUNDDOWN` and `TRUNC` likewise, and `INT(x)` rounds down to a whole
  number. `FLOOR(d1; 0.5 mm)` and `CEILING(d1; 0.5 mm)` round down or up
  to a multiple of 0.5 mm, `MROUND(d1; 5 mm)` to the nearest multiple.
  The decimals count in the default unit, for example in millimeters.
  Floating point noise does not change the result:
  `ROUNDUP(0.1 + 0.2; 1)` is 0.3.
- Numbers: `MOD(a; b)` is the remainder with the sign of `b`, and `%`
  stays the remainder with the sign of `a`. `QUOTIENT(a; b)` is the whole
  part of `a / b`. `EVEN(x)` and `ODD(x)` round away from zero to an
  even or odd number.
- Many values: `SUM`, `AVERAGE`, `MEDIAN` and `PRODUCT` take any number
  of values, for example `SUM(a; b; 5 mm)`. `CLAMP(x; 2 mm; 8 mm)` keeps
  `x` between two limits.
- Choices: `IFS(x < 10; 1; x < 20; 2; 1; 3)` takes the value after the
  first true condition. `SWITCH(n; 1; 10 mm; 2; 20 mm; 30 mm)` takes the
  value after the first match. When nothing matches, it takes the last
  value, here `30 mm`, if the count of values leaves one over.
  `CHOOSE(2; a; b; c)` takes the second value. `IFERROR(a / b; 0)` gives
  0 when `a / b` is an error, for example a division by zero. An unknown
  name or a wrong unit stays an error.
- Names in a formula: `LET(r; d1 / 2; PI * r ^ 2)` gives `d1 / 2` the
  name `r` for the rest of the formula. Such a name is not a parameter,
  and it cannot be the name of a parameter.
- Units: `VALUE(d1; "mm")` is the number of millimeters in `d1`, without a
  unit: 15 for 15 mm. `RADIANS(30)` is the angle 30 degrees and
  `DEGREES(PI)` the angle 180 degrees, so `SIN(RADIANS(30))` is 0.5.
  `PI()` is `PI`.

The function names are in English in all languages.

**Text parameters.** A parameter with the unit `Text` has a text as its
value instead of a number, for example the label `6qt` on a lid. In
the empty row of Edit Parameters or **Add User Parameter**, choose the unit **Text**, or type a text
expression and leave the unit empty. Write a text in single or double
quotes: `'6qt'` or `"6qt"`. A name without quotes refers to another
parameter. To put a quote of the same kind into the
text, type it twice: `'It''s'`. A text can use other parameters:

- `&` joins texts and numbers: `"Box " & GridX & "x" & GridY` gives
  `Box 6x4`. A number with a unit shows its unit: `"W" & Width` gives
  `W15 mm`.
- `TEXT(x; "0.00")` writes a number with two decimals, `TEXT(Width;
  "0.0 in")` in inches. `TEXT(VALUE(Width; "mm"); "0")` gives the number
  without the unit.
- `CONCAT(a; b; …)` joins like `&`. `LEFT(t; 2)` and `RIGHT(t; 2)` take
  the first or the last two characters, and `LEN(t)` counts the
  characters.
- `IF`, `IFS`, `SWITCH` and `CHOOSE` can choose texts, for example
  `IF(GridX > 4; "large"; "small")`, and `=` compares texts.

A text is never a number: MitCad refuses a text parameter in a length,
an angle or a count, and a number as the value of a text parameter. Use
`&` or `TEXT(…)` to make a text from a number. A text parameter has no
limits and no slider. A parameter can still be named `Text`, `Left` or
`Len`: these names are functions only before `(`.

**Sketch text from a parameter.** In **Edit Text**, type a text
parameter, for example `Label`, or a text expression, for example
`'Box ' & GridX`, into **Text Parameter**. The text then shows the value
of the parameter and changes with it. An expression becomes a parameter
of the sketch. Clear **Text Parameter** to type the text yourself again.

To extrude or emboss such a text, click the outline of the text in
**Profiles** of **Extrude** or **Emboss**. Profiles then hold the whole
text as one entry, "Text of Sketch1". The extrusion or the emboss
follows the text: when the parameter or a configuration changes the
text, it takes every letter of the new text, and the openings of the
letters (the inside of an "O", the two of a "B") stay open.

You get the same entry when Profiles hold every letter of the text: when
Extrude or Emboss starts with the text, when you click its sketch in the
Browser, when you drag a frame around the text, or when you click the
letters one by one. This applies also to Revolve, Sweep, Helix, Patch,
Cell Grid, Living Hinge, Sheet Cut, a Face that joins a sheet, the Outline
of Perforate, Support Regions, and the Sketch Profiles boundary of Extract
Contours and Terrain Volume. A part of the letters stays those letters
only, and does not follow the text. To leave a letter out, click it. Click
it again to have the whole text back. A feature that you saved with single
letters keeps them.

**Sketch text size and place from parameters.** In **Edit Text**, a
parameter or an expression typed into **Height**, **Position X**,
**Position Y**, **Angle**, **Character Spacing (%)**, **Line Spacing**,
**Width Scale (%)** or **Frame Margin** stays there: the
field shows it again when you open Edit Text, and when the parameter
changes the text changes its size, place, angle or spacing, and so does
an emboss or an extrude of the text. The Text tool's panel, which has the
same settings, and Edit QR Code's **Module Size** and **Position** keep a
parameter the same way. The **Angle** of a text in a frame goes to the
angle dimension that holds the frame's direction, when there is one. A
plain number is the text's own, as before; type a number over a formula to
place the text freely again. A text whose Position follows a formula stays
where the formula puts it when you drag or move it.

**Driven dimensions.** The value of a driven dimension is a read-only
parameter (`d7`, of the kind reference). You can rename it, and you can
use it in the expressions of the features after the sketch. If you type
a value into a driven dimension, the dimension becomes driving.
A dimension of the same sketch can use it too (`(d7 - d2) / 2`) when it
cannot change what `d7` measures; MitCad refuses a circular dependency
and names the dimensions.

**The linked parameter beside a driven dimension.** When a driven dimension
measures a circle or an arc that *Project* with *Projection Link* brought in
from a sketch of a linked design (a design of common parameters linked
for its sketches), Edit Parameters shows the parameter that drives that
curve in the linked design beside the dimension's own name, dimmed:
`d1  from Tube_Diameter`. The tooltip names the linked component too. Only
the local name is renamed; the text beside it follows the linked design:
it changes when you open the design or use *Update Link* or *Update All
Links* after the parameter was renamed there. Nothing is shown when the
projection's source is gone, when Projection Link is off, or when the curve
in the linked design has no driving dimension of that kind, or more than
one.
The same text helps while you build a formula: the list that opens as you
type a name, the fx list, the completions of *Edit Formula…* and the
dimension labels in the view show `from Tube_Diameter` beside `d1`, so
that two dimensions of the same value are told apart by what drives them.
Choosing one puts only its own name (`d1`) into the formula. Point at a
name already in the formula (or select it) and its tooltip names the
linked parameter too; *Edit Formula…* shows it under the value of the part
at the caret.

**The parameters of a linked skeleton.** A design linked for its sketches
and construction geometry brings its user parameters
([Link a skeleton design](components-and-assemblies.md)). The **User
Parameters** tab has them in a group with the linked component's name, after
your own groups: `Width  from Common`. They have no ★, limits, slider or
delete button and are not edited here; change them in the linked design,
save it and use *Update Link*. Use them by name in any formula.

**Measured parameters.** *Make Parameter…* in Measure keeps a length,
total length, area, volume, diameter, radius, distance, angle, boundary
length, a point's X, Y or Z or a distance's Δx, Δy or Δz of the
model as a read-only parameter of the kind reference (`total_length1`),
set by a *Measured Parameter* at its place in the timeline
([Inspect: Measure](modify-features.md#inspect-measure-annotations-and-section-analysis)).
Use its name in the features after it; MitCad refuses a use by a feature
before it and names both. You can rename it and see where it is used as
for any other parameter. **Wing Parameter** keeps a value of a wing, such as
its span or the mass of its parts, the same way
([Wing Structure](create-features.md#wing-structure)).

**Parameter names.** A name starts with a letter or `_` and has only
letters, digits and `_`: `PatternExtent` or `pattern_extent`, not
`Pattern Extent`. Units (`mm`), functions (`max`) and constants (`PI`)
cannot be names, and two parameters cannot have the same name. If MitCad
cannot take a name you type, it says why. When you hold the pointer over a dimension, MitCad
shows its parameter, for example `d3 = d1 / 2 → 20 mm (Sketch1
distance)`. The value editor shows the name before the field (`d3 =`).
If you type `width = 40`, MitCad renames the parameter and sets its
value at the same time. While the editor is open, a click on another
dimension inserts the name of that dimension. *Dimension text* in
Preferences › Sketch shows the value of each dimension, its name, or
both (`d3 = 20`).

The value field of a feature panel shows the name of its own parameter
after the label (`Distance (d5)`). Its tooltip says what the parameter
is, as the tooltip of a dimension does (`d5 = d1 / 2 → 20 mm (Extrude2
distance)`). The field also takes `name = value`.

**Labels in the view.** When you click into the value field of a feature
panel or type in it, the view shows labels on the dimensions of the
sketches that the view shows. A click on a label inserts the name of the
label at the cursor of the field. Where a label covers a handle, such as
the arrow of a distance, the handle takes the click. The labels disappear
when you click a button or another control. When a panel opens, its first
value field has the keyboard focus, but the view shows no labels until you
click into the field or type. While you pick items in the view for a
selection that takes more picks, for example after a click on the
Profiles button of Extrude, the view shows no labels, so that they do
not cover what you pick; click into a value field or type in it to show
them again. In sketch mode, the sketch that you edit has no labels:
its own dimensions take the click instead. While a value field of a
sketch command's panel (for example Spacing of Rectangular Pattern) has
the keyboard, a click on a dimension of the sketch inserts its name at
the cursor of the field, under the same rules as the labels. The values
of other features have no
labels: type their names (for example `depth`), with the help of the
parameter suggestions below.

**Parameter suggestions.** When you type part of a parameter name into
a value field, a list shows the parameters that match. This applies to
feature panels, sketch dimensions, the value fields of sketch tools and
the expression cells of Edit Parameters. The list shows the user
parameters first, then the model parameters. Each row shows the name,
the value with its unit and the comment. Use Up and Down to move in the
list. Enter or a click puts the name into the field in place of what you
typed. The rest of the expression stays. Enter in the list does not
click OK. Esc closes only the list. If the field cannot use a
parameter, for example an angle as a length, the row is dimmed and the
list tells you why.

**The fx button.** Click **fx** at the right of a value field to see all
the parameters, also when the field is empty. Type to search the names
and the comments. The text in the field does not change until you choose
a parameter. When the field has only a number, for example `0 mm`, **fx**
selects it, and the parameter you choose replaces it. In an expression, the
parameter goes in at the cursor or replaces the text you selected.

**Name a value or make a parameter.** Type `name = value` to give the
field's own parameter a name, for example `width = 30 mm`. When you type
a name that no parameter has, the list offers **Add User Parameter**
first, in every value field, so Enter makes a new user parameter. It is
independent of the field's own parameter. Give its value or expression
and its unit. MitCad refuses a name that exists already, an invalid
name, a wrong unit or an expression that the design refuses. The editor
then stays open with the reason. The expression is checked while you
type it: what is wrong shows under the field in words, for example
"table_lenght is not a parameter. Did you mean table_length?", the
unknown name is underlined in the field, and Create (OK in Edit
Parameters' Add User Parameter) stays disabled until the expression is
right. The **fx** button of its Expression field opens **Edit Formula**
with what you typed; **OK** puts the formula back into the field, and
Create still makes the parameter. The Expression cells of Edit Parameters are checked the same way
while you edit them. When the cause of an error in the message band is
put right, for example the missing parameter added or the failed feature
computing again, the error goes from the band; the message history
keeps it, marked *(put right)*. So does a refused command when the same
command next succeeds on the same thing: a refused **Reorient Design**
goes when a later Reorient Design turns the design (Save or another
command leaves it). When the parameter is made, MitCad puts
its name into the field where you typed it. The new parameter is in
Edit Parameters and in the lists at once. In a sketch, Undo takes it
back. In a feature panel it stays when you cancel the panel. In a
feature panel or a sketch dimension, the row below Add User Parameter,
**Name this value**, gives the field's own parameter the typed name
instead: press Down, then Enter, and type the value. The right-click
menu of a value field has the same actions.

**Remove a name.** A sketch dimension whose parameter you named shows
the name in its value editor, for example `width = 20 mm`. Delete the
`width = ` part and press Enter, or choose **Remove Name** in the fx
list or the field's right-click menu, and the parameter gets its
automatic name back, such as `d1`. The right-click menu of the dimension
in the sketch offers **Remove Name width** too. Other dimensions and
parameters that use `width` change to the new name, in one step that
Undo takes back. Backspace is quicker: the first press deletes the
value, the next removes the whole `width = `, so you can type a new value
or another parameter's name and press Enter. Ctrl+Z in the field brings
the name back. The field's tooltip says so while it shows a name.

#### Tables

A table keeps data that formulas look up, for example the sizes of
screws from a standard. Each column has a name and a unit, and each row
is one size:

| Size | d (mm) | dk (mm) | k (mm) |
|---|---|---|---|
| M3 | 3 | 5.5 | 3 |
| M4 | 4 | 7 | 4 |
| M5 | 5 | 8.5 | 5 |

A formula names a column as `Table.Column`, for example `Screws.dk`, and
looks a value up with a function:

- `XLOOKUP(Size; Screws.Size; Screws.dk)` finds the row whose `Size` is
  the value of the parameter `Size` (for example the text `'M5'`) and
  gives its `dk`: 8.5 mm. A fourth value is used when no row matches,
  for example `XLOOKUP(Size; Screws.Size; Screws.dk; 6 mm)`. A fifth
  value `-1` takes the next smaller row when no row matches exactly, `1`
  the next larger one.
- `MATCH(Size; Screws.Size)` gives the number of the row, and
  `INDEX(Screws.k; 3)` the cell of row 3, so
  `INDEX(Screws.k; MATCH(Size; Screws.Size))` gives `k` of the size.
- `MIN`, `MAX`, `SUM`, `AVERAGE` and `MEDIAN` also take a column of
  numbers: `MAX(Screws.dk)`.

A match is exact by default, and a text matches only with the same
capital and small letters: `'m5'` does not find `M5`. When no row
matches, the formula is an error, unless you give the value for that
case or use `IFERROR`. A number in a table has the unit of its column, so
a value from an `in` column comes into a millimeter parameter in
millimeters.

**Make and edit tables.** In **Edit Parameters**, click the **Tables**
tab. The list at the left shows the tables of the design:

- **New** makes a table. Give it a name, for example `Screws`. A table
  cannot have the name of a parameter. The new table has a column `Key`
  for texts, a column `Value` for lengths and one empty row.
- In the header of the grid, each column has its name and a unit box.
  Type a new name and press Enter: the formulas that use the column
  follow. Open the unit box and choose a length, an angle, **no unit**
  or **Text**; the mouse wheel and the arrow keys do not change it. When
  you change from one length unit to another, the numbers change so that
  the values stay the same: 25.4 mm becomes 1 in. The status bar says
  so, and Undo brings the old numbers back.
- Click a cell and type. A cell of a number column takes a number in the
  unit of the column, or a number with another unit of its kind: `0.25 in`
  in a millimeter column is kept as 6.35. Enter keeps the cell, Enter
  again goes to the cell below, and Delete empties a cell. A cell
  that MitCad cannot take, for example a text in a column of numbers,
  stays in red with the reason, and the table does not change.
- **Add Row**, **Remove Row**, **Add Column**, **Remove Column** and the
  arrow buttons add, remove and move the rows and columns.
- A table is also in use when the formula of a name, an appearance, a
  material, a visibility or suppression condition, a purchased item, the
  form, an Equation Curve or an option of a linked design reads it:
  these formulas follow a new name, and MitCad does not delete the table
  and says what uses it.
- **Rename** renames the table; the formulas follow, also those in
  explode steps and in CAM setups and operations. **Delete** deletes
  it. MitCad does not delete a table, or remove a column, that a
  parameter, an explode step, a CAM value or a sketch in a drawing uses.
  The line **Used by** under the grid shows the parameters that use the
  table.

Each change is one step to undo. When you change a cell, the parameters
that use it and the design follow at once, also an Equation Curve or an
option of a linked design whose formula reads the table. MitCad refuses a
change that would make a formula fail, for example a row removed that a
formula looks up, and says which parameter would fail.

The dimensional constraints of a 2D drawing (`DCON`) can use a table too,
for example `INDEX(Sizes.Long; 1)`. The drawing follows the cells and the
new names of the table and its columns. MitCad does not delete a table, or
remove a column, that a drawing uses, and says which drawing it is.

**Tables as CSV files.** **Export CSV…** writes the selected table to a
CSV file. The header has the name of each column with its unit in
brackets, for example `Size [Text],d [mm],dk [mm]`; `[]` is a number
without a unit. **Import CSV…** reads a CSV file into a table, for
example one that you saved from a spreadsheet. Before anything changes,
the **Import Table** window shows the table's name (the file's name;
you can change it), the columns with their units, the rows, the cells
that MitCad cannot take, and the parameters whose values change. A table
of that name is made, or replaced whole. A column without a unit in
brackets is a column of texts, or of numbers when all its cells are
numbers. A cell such as `0.25 in` in a millimeter column is kept in
millimeters. MitCad does not import a file with a cell that it cannot
take, or a file that would make a formula fail. Click **Import** to
import, or **Cancel** to keep the design as it is. The import is one
step to undo.

**Type a table's columns.** When you type the name of a table in a value
field, the suggestions list it with the parameters. Choose it, and the
list goes on with its columns after `Screws.`. The Formula Editor does
the same as you type, and it lists XLOOKUP, MATCH and INDEX with the
other functions.

### Formula Editor

The **fx** list includes searchable functions with descriptions and examples,
as well as the design's parameters. Choosing a function inserts its name and
parentheses; the caret stays inside them. While typing a function call, a
signature such as `FLOOR(value; [step])` highlights the current argument.
Select a sub-expression, or pause the pointer over it, to inspect its value
and unit. Formula errors identify the part that failed.

Choose **Edit Formula…** in the fx list or a value field's context menu for a
larger, multiline editor. In **Edit Parameters**, select a parameter and
choose **Edit Formula…**, or click the **fx** button in an expression
cell. The function search includes names, descriptions
and examples. **Indent LET** adds whitespace to make a long formula easier
to read; it does not change the formula's meaning. As you type a name, the
editor lists the parameters (with their values), tables and functions
(with their arguments) that start with it, after a table's name and a
dot its columns, and after a number the units (`mm`, `deg`, …): Up and
Down choose, Enter or Tab puts the choice in, Esc closes the list.
Ctrl+Enter is the same as **OK**; line breaks are only spacing.

The editor colors the formula as you type: parameter names, functions,
`LET` and the constants, numbers, units, operators and texts each have
their own color, in the light and the dark theme. A name that no
parameter has is red with a wavy underline. The line with the caret is
shaded, and with the caret at a bracket the bracket and its partner are
highlighted.

Templates insert ordinary formula text: **How many fit** inserts
`FLOOR(length / pitch)`, **Spacing for N items** inserts `length / (count - 1)`,
and the count and rounding templates insert `EVEN`, `ODD` or `MROUND`.
Replace the example names with your parameter names and continue typing.
There is no separate builder state: the text remains the formula.

For an existing parameter, **Minimum**, **Maximum**, **Step** and the strict
option edit its actual parameter limits. **Keep within limits** takes you to
these controls rather than inserting a clamping formula. Limits are saved
with the formula as one parameter edit; **Cancel** changes neither. A new
feature value needs to become a saved parameter before it can have limits.
An open feature editor still owns its own parameters, as in Edit Parameters.

### Parameters as CSV files

You can save the parameters to a CSV file and read parameters from one,
for example to edit them in a spreadsheet or to use the same values in
another design.

**Export.** In **Edit Parameters**, click **Export…** and choose what to
export:

- **Export User Parameters…** writes only the user parameters. Use it to
  share common values with another design: the parameters of this
  design's features and dimensions stay out of the file. When some of the
  user parameters use a model or reference parameter (such as `d1`), the
  status line says how many: the other design may not have that parameter,
  or may have another one with the same name. It is gray when the design
  has no user parameters.
- **Export All Parameters…** writes every parameter: user, model and
  reference.

Then choose a file. MitCad writes one row for each parameter: `name`,
`kind` (user, model or reference), `unit` (empty for a number without a unit),
`expression`, `value` (a number in the unit of the parameter), `comment`,
`favorite` (`true` or `false`), and the limits of the parameter: `min`,
`max` and `step` as you typed them (empty when the parameter has none)
and `strict` (`true` or `false`). The file is UTF-8 text. Numbers have a
decimal point. A field with a comma is in quotes.

**Import.** Click **Import…** and choose a file. MitCad reads its own
CSV files and also the parameter table CSV of the `.f3d` application
(the header `Name,Unit,Expression,Value,Comments,Favorite`). Before
anything changes, the **Import Parameters** window shows each row of the
file and what the import does with it:

- **Add:** a new user parameter.
- **Change:** a parameter of the design with the same name gets the
  expression and the limits of the row. A user parameter also gets the
  unit, the comment and the star of the row. A parameter of a feature
  keeps its unit, its comment and its star; only its expression and its
  limits change. An empty `min`, `max` or `step` cell removes that limit.
  A file without these columns, such as the parameter table of the
  `.f3d` application, leaves the limits as they are.
- **Unchanged:** the parameter is already as the row has it.
- **Refused:** the row cannot be used, for example because its unit is
  unknown, its expression does not work and it has no value, a limit is
  wrong (for example a minimum above the maximum), or it changes the
  value of a driven dimension. The reason shows in the row.
- Rows with the unit `Text` are text parameters (see *Text parameters*
  under *Parameters and expressions*). When the expression of such a row
  does not work, the text in its `Value` column becomes the parameter's
  text.

The **Limits** column shows the limits of each parameter after the
import, and the **Value** column says when a limit changes the value.
A row can use a parameter of a later row. A name that MitCad cannot use,
such as `mil` (a unit), gets a new name such as `mil_1`, and the
expressions that use it follow. When an expression does not work (an
unknown name, a wrong unit, a circular reference), MitCad uses the number
in the `Value` column and says why. Click **Import** to import, or
**Cancel** to keep the design as it is. The import is one step to undo.
You cannot import while a sketch or a command panel is open.

### Values that follow parameters

A body's appearance and material, the appearance of a face, whether a
feature is suppressed, and whether a body or a component is shown can
follow parameters. One text parameter, for example `Color`, can then
switch the whole design between its variants: change it in Change
Parameters (or apply a configuration) and the looks, the materials and the
features follow.

- **fx** of the **Material** and **Appearance** tools (the button beside
  the picker button): a material or an appearance that follows a
  parameter. Turn it on and choose the parameter in **Varies With**: the
  options of the configuration and the parameters with a list of allowed
  values (with none, the line under it says to add one in
  Configurations…). A row per value appears, named by the value; the
  design's value now reads, for example, *Black (now)*. Each row starts
  as **As above**: such a value gets what the picker button above shows.
  Choose a material or an appearance for the rows that differ, then
  **OK**: the bodies (or faces) follow the parameter, in one Undo step.
  A body that already follows a parameter opens the tool with its rows
  shown, also one made before this tool existed; the panel says
  *varies with Color* for it. Turn **fx** off and press **OK** to set
  what the body shows now by hand. A component's default material does
  not follow parameters: pick its bodies. A name that no appearance or
  material has gives the body a warning (in its tooltip in the
  browser), and the body then has its default look. While a body follows
  a parameter, its **Appearance** or **Material** in the context menu
  is marked *fx*. An expression of another form, such as `if(Length > 1
  m; 'paint_red'; 'paint_white')`, is written in Edit Parameters'
  Formula Editor and stays as it is until the tool sets a table.
- **Suppress When…** (in the context menu of a feature in the timeline
  and the browser): a condition, for example `Holes == 'No'` or `Length <
  500 mm`. The feature is suppressed while it holds. The feature of a
  linked design takes a condition too; the linked file does not change.
  If a condition cannot be used, the dialog keeps your text and says why
  under the field.
- **Show When…** (in the context menu of a body; for a component, under
  **In the View** in the menu of its Browser row): the body
  or the component is shown while the condition holds.

A body, a component or a feature that follows parameters has a small
*fx* on its icon in the browser and the timeline, and its tooltip shows
the expression. Setting the value by hand (the Material and Appearance
tools without fx, Material ›, Hide, Suppress Features) ends it. **Remove
Condition** in the dialog ends it too and keeps the value it gave. Each change is one
step to undo. A parameter that is followed cannot be deleted; renaming it
changes the expressions.
