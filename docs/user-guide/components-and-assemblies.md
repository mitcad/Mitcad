This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Components and assemblies

The Assemble group holds the commands that build an assembly. It is on
two tabs:

- On the **Solid** tab, after Modify, so that you can add a component or
  a joint while you model without changing tabs. New Component, Joint
  and Constraint are its buttons; the rest are in its menu. If you do
  not need it there, open **Customize Toolbar…** from the Solid tab
  (right-click the tab) and clear **Show Assemble group**; **Reset
  Toolbar** on Solid brings it back.
- On the **Assembly** tab (after Sheet Parts), laid out wider for
  assembly work: most of its commands are buttons. The tab's **Inspect**
  group after it checks the assembly: Measure and Motion Study are its
  buttons, and Interference, Minimum Distance, Tolerance Stack,
  Manufacturing Check, Section Analysis, Physical Properties, Center of
  Mass and Add To-do are in its menu. The **Insert** group after that
  puts components in: Insert from Library, Insert Component, Place
  Component, From an Open Design…, Component from Web… and Components in
  This Design….

Both are the same commands, with the same keys (J for Joint); the
command search (**S**) reaches them from any tab. Hiding the Assembly
tab leaves the Solid tab's group as it is. A toolbar layout you
customized in an earlier version keeps your changes of the group on both
tabs. Motion Study was in the Assemble group before; it is in the Inspect
group of both tabs now, and a button or a pin you gave it went there with
it. The commands of the Assemble group are:

- New Component
- Replace Component…
- Joint
- As-Built Joint
- Joint Origin
- Rigid Group
- Drive Joint
- Constraint
- Constraint Set
- Contact Set
- Motion Link
- Pose Component
- Let It Hang
- Animate Joint
- Explode

Insert Component and Insert from Library are in the Insert group of the
Solid tab and of the Assembly tab.

This chapter tells how components, joints, constraints, properties,
motion studies and motion links work. Refer to [Motion studies and
contact sets](#motion-studies-and-contact-sets) and [Motion
links](#motion-links) for the commands that move an assembly.

### Components

These commands make a component:

- New Component
- The New Component operation of an extrude or a primitive
- Create Components from Bodies
- Find Repeated Parts

**A new component in its own file.** New Component's Empty Component has
the check box **In Its Own File**. It is on by default in an Assembly
design and off in the other designs. With it, OK asks for the file of the
new component, as Save Component as Design does: the project and folder
in a project with versions, else the folder of the design, with the Name
(or the next free Component1, Component2, …) as the file's name. MitCad
then writes an empty design with the Component preset to that file and
places it in the active component as a linked component, in one step of
Undo. **Edit in Place** (on by default, in place of Activate) then starts
editing the new design inside this design; save the design first, as for
any Edit in Place. You can also open the new design with **Open Linked
Design** on its row. Undo takes the linked component back, but the file
stays on disk. Clear **In Its Own File** to make a component inside the
design as before. In a project whose enforced design policy does not
allow the Component preset, the new file gets the project's default
preset instead ([Design policy](#design-policy)).

Paste makes an occurrence. Paste New makes a new component. Activate a
component with its radio button. Then new features go into it.

Paste and Paste New put the copy in the active component. To paste into
another component or into Root, activate it first (**Activate
Component** on its row, or its radio button), then right-click its row
and choose Paste. Chosen on the row of a component that is not active,
Paste and Paste New make nothing, and the status says to activate that
component first.

You can also use the keys. Select a component or a body in the view or in
the browser and press Ctrl+C (Cmd+C on macOS), then Ctrl+V (Cmd+V).
Ctrl+V always does Paste, not Paste New, and always pastes into the
active component, whichever row is selected. Move/Copy opens on the copy,
as after Paste in the menu. A copied sketch is different: it goes into the
component of the original sketch ([Copy and Paste a
sketch](sketches.md#copy-and-paste-a-sketch)).

In the browser, the copy's row and the rows inside it are folded or open
as those of the component you copied are when you paste.

You can copy several components at once: select their rows (Ctrl+click
adds a row) or the components in the view, and choose **Copy** on one of
them or on the selection card's Component row, or press Ctrl+C. Paste
then places each of
them again as an occurrence of its component, and Paste New makes a new
component of each. They go into the active component where their
originals are, so they stay where they were relative to one another.
Move/Copy opens on all of them. **OK** keeps them where you moved them,
and **Cancel** takes the paste back. The paste and its move are one step
of Undo. A component inside another copied component goes with that one
and is not pasted twice.

**Copy bodies into another design.** You can copy bodies and components
from one open design and paste them into another, for example a screw
and its nut from your design of standard hardware. Select the body rows
and component rows in the browser (Ctrl+click adds a row), or the bodies
and components in the view. Then right-click one of them and choose
**Copy**, or press Ctrl+C. Open the other design, activate the component
that gets the copy, right-click its row and choose **Paste**. You can also
right-click empty space in the view and choose **Paste**, or press Ctrl+V.
With Paste, a component comes
in as its visible bodies. The pasted bodies are bodies of one base
feature: they have no link to the design you copied from and no history.
For a copy that follows the original, and for what each kind of copy
makes, see [Ways to copy a body](modify-features.md#ways-to-copy-a-body).
They have their names, materials and appearances, a wood grain direction
that you set ([Appearances](appearances-and-rendering.md)) and their [print
orientation](outputs.md#the-print-orientation), and a painted face that
prints in a filament material of its own keeps it. The bodies stay where
they were relative to one another. The coordinates of the copied design
become the coordinates of the active component. Move/Copy opens on the
bodies so that you can place them. **OK** keeps them where you moved them,
and **Cancel** takes the paste back. The paste and its move are one step
of Undo. After that you can use the bodies as any other body, for example
in **Combine** › **Cut** to cut a recess for the screw and the nut. The
design you copied from does not change. You can paste the same bodies
again, also after that design is closed. A wing that you copy together with
its ribs or spars stays only the outer shape for them, so the mass and the
Bill of Materials do not count it; a wing pasted without them is a body as
any other. The same goes for the copies of Move/Copy, Mirror and the patterns of
bodies: choose the wing and its ribs or spars together. Inside one design,
Paste of copied components (one or several, and nothing else) still makes an
occurrence of each, and Paste New makes a new component of each
([Components](#components)). If you copied bodies, or bodies together with
components, Paste brings in their bodies in the same way as in another
design. To bring in parts of a
design with their history instead, use Insert Component with **Copy** and
**Choose parts…** (Copy part of a design with its history, below), or Paste
New of copied components (next).

**Copy components into another design with their features.** Copy one or
more components, and nothing else, as above. In the other design, activate
the component that gets the copy (Root, for example), right-click its row in
the browser and choose one of these:

- **Paste New** makes new components. Each keeps the components inside it,
  their names and places, its features and its parameters, so you can go on
  editing it. A component that is placed several times stays one component.
- **Paste** brings in only the visible bodies, in one base feature.

The copy has no link to the design you copied from. It is as that design
was when you chose Copy, also with changes that you had not saved, and you
can paste it after that design is closed. Move/Copy opens on the new
components. **OK** keeps them where you moved them, and **Cancel** takes the
paste back. The paste and its move are one step of Undo. Ctrl+V does Paste.

Joints to components that you did not copy are left out, and so are joints
between two components that you copied side by side. The parts stay where
they were. To keep such joints, copy the component that holds both. If a feature needs geometry of something that you did not
copy, the component with that feature comes in as its bodies, and a message
names it. To keep its features, copy the other component too.

The features of a component made by Paste New keep their names in
Features and the Timeline: the names you gave them and the generated
ones, such as Extrude3, alike. The same is true for a component made
unique, and for a design inserted as a copy with its history. Features
of the copy and of the original can have the same name. Renaming a
feature of the copy does not rename the original's.

The bodies of such a copy keep the names that you gave them too, and a
name that follows a formula still follows it. A body with a generated
name, such as Body3, gets a generated name again. The pieces of a body
that a cut split keep their names and appearances. The images, decals,
annotations and measured masses on the component you copied, its
construction sets and its Timeline groups are copied with it.

A component made by Paste New keeps the Property Sets values of the
component you copied and of its bodies. This is true also for a linked
component and for one made with Create Components from Bodies, which are
copied as their bodies without a history. A bill of materials shows the
same values for the copy.

The copy of a linked component is not linked. The measured masses that the
linked design gives become its own, so the copy weighs the same, and it does
not follow later changes of that design. This is true for every copy: Paste
New, also into another design, and a design inserted with **Copy** that has
linked components. A mass that you entered in this design goes before the one
of the linked design. A part of a library or a part with options can come
without its components. A measured mass of one of these components that stands
for some of the part's bodies together is then left out of the copy, and a
message tells you so.

**Sketches of a component placed several times.** A component has one
set of sketches, and the view draws each of them on one of the
component's occurrences. A sketch that you make on a face of one
occurrence stays on that occurrence after Finish Sketch, so you can
select its areas there for Extrude, Revolve and the other commands. When
Isolate is on, the sketch is drawn on that occurrence if Isolate shows
it. Otherwise it is drawn on the first occurrence that is visible and
that Isolate shows, and if there is none, the sketch is not drawn. A
sketch is also drawn on another occurrence if you hide the occurrence
that it was made on. The occurrence that a sketch was made on is saved
with the design, so after you save, close and open the design again, the
sketch is still drawn on that occurrence. This is also true for a sketch
on an origin plane. A design saved with an earlier version does not have
this information: each of its sketches is drawn on the first visible
occurrence, unless its plane is on another component. When you edit a
sketch on another occurrence and change it, the sketch is then drawn on
that occurrence.

**The origin of the active component.** Every component has its own
origin: a point, the X, Y and Z axes and the XY, XZ and YZ planes, which
move and turn with the component wherever its occurrence places it.
While a component other than Root is active and its first occurrence
moves or turns it, the view draws that component's origin where that
occurrence places it, and Create Sketch, Offset Plane and the other
commands that take a plane, an axis or a point pick that origin. When
Isolate is on, the origin is drawn on the first visible occurrence of the
component that Isolate shows, so a sketch that you make on an origin
plane is edited on the occurrence where it is drawn after Finish Sketch. A
sketch on its XZ plane lies in the XZ plane that you clicked, also when
the component is moved or turned. The origin of Root stays in the view,
drawn pale, so that you can see where the design's origin is, but a
click does not pick it. To use the origin of Root, activate Root. The
rows of Root's Origin folder are gray and cannot be selected then. A
component at the design's origin, such as Component1 of a new design,
shares the design's origin: the view draws it once, as usual.

Each occurrence of a component has an **Origin** folder of its own in
the Browser, the first row under the occurrence, with the rows **O**,
**X**, **Y**, **Z**, **XY**, **XZ** and **YZ**. Click a row to pick that
component's datum where that occurrence places it, also for a component
that is not active. The view shows a component's origin while the
component is active, when the eye of Root's Origin folder is on. To see
the origin of a component that is not active, for example to position
parts in an assembly while Root is active, turn on the eye of that
occurrence's Origin folder: the view draws the component's origin pale
where that occurrence places it, in the style and size that you chose
for the origin planes. A click in the view does not pick that origin: it
picks what lies behind it. Click the rows of the folder to pick its
planes. The eye is off by default, belongs to that occurrence alone and
is saved with the design. Each click is one step that you can undo. The
origin is not drawn while View › Show › Origins is off, the eye of
Root's Origin folder is off, the component's origins are hidden (Hide
Origins on its row), the occurrence is hidden or Isolate leaves it out.
When the component is active, its origin is drawn as usual, whatever
this eye shows. The folder is gray while the view does not draw the
origin. Create Sketch
on the XZ row of another component asks whether to activate that
component, as for its other planes; when you keep the active component,
the sketch goes into the active component, linked to that plane. Joint,
As-Built Joint, Constraint and Constraint Set take another component's
origin from its Origin folder: their origins, directions and geometries
relate occurrences, so the YZ plane of **Bracket:1** can be aligned with
the YZ plane of **Plate:1**. While one of their selection fields takes
picks, the rows of Root's Origin folder can be selected also while
another component is active, so a side can be the assembly's own origin.
The panel names such a pick with its occurrence, such as **Origin YZ of
Bracket:1** (or the name you gave the plane in Preferences). The other
commands, Joint Origin among them, do not take the origin of a component
that is not active: the status bar says to activate that component first.

**Renaming a component.** The browser shows each occurrence as the
component's name and its number, such as **Bracket:2**. Rename (F2, or
the context menu) on that row edits the component's name alone: the
editor starts with **Bracket** selected. Type **Mount** and every
occurrence of the component is renamed: **Mount:1**, **Mount:2**. The
numbers stay as they are. If you keep the name as it was, or press Esc,
nothing changes.

**A component's body takes its name.** Make a new component named
**Bracket**, then sketch and extrude in it: its first body is named
**Bracket** too, not Body1. A component still named Component1 gives its
first body the next free name such as **Body1**; when you rename the
component later, its only body takes the new name with it. Renaming
**Bracket** to **Bracket2** renames its only body **Bracket** to
**Bracket2** as well, in the same undo step. A second body in the
component gets the next free **Body** name, and renaming a component with
two bodies, or a body you gave a name of your own, leaves the bodies as
they are. The body keeps its **Body** name when another body already has
the component's name, and in Root, in linked components
and library parts. Undo of the extrusion takes the body and its name
away together. Opening, recomputing, linking or pasting a design keeps
every body name it had.

**Names from formulas.** A component's or a body's name can follow your
parameters. While you rename the row, click **fx** at the end of the
name: the **Formula Editor** opens with the name as a text, such as
`'Panel'`. Make it a text formula, for example `'Panel ' & Width` or
`concat(Wood; ' top')`, and click **OK**: the row shows the value,
**Panel 600 mm**, and the occurrences show it with their numbers,
**Panel 600 mm:1**. When you change **Width** or apply another
configuration, the name changes with it, in the same undo step. MitCad
refuses a formula that cannot be computed, that gives an empty name, or a
name another component has (for a body: another body of the same
component); the Formula Editor stays open and says why. If a later change
makes the formula give such a name, the name stays as it was, and Rename
says why when you open it. Rename again and click **fx** to edit the
formula; type a name instead to name it without a formula again.

**Changing an extrusion's Operation later.** When you edit an extrusion
that joined a body and select New Component, the fillets and other
features that work only on its edges and faces go with it: they now
round the extrusion's own body, in the new component. With New Body they
stay in their component and round the extrusion's body. Select Join again
and they go back onto the body it joins. A feature that also uses the
other body's own edges stays where it is and shows which edge it no longer
finds. In the timeline, the extrusion and the features that went with it
are marked in the new component's color at once. Undo takes the edit and
the moves back in one step.

**Find Repeated Parts** is in the browser's menu of a body of an imported
file. Some files hold every copy of a part as a body of its own, already
moved into its place. Find Repeated Parts finds the bodies that are the
same part, only moved or turned. Each such part becomes one component,
with an occurrence where each copy was. The first copy keeps its name,
color and appearance, and the component is named after it. A mirror
image is not the same part. A body with another color stays apart too.
Bodies that copy nothing stay as they were. Undo takes it all back in
one step.

**Ground first component.** To keep the first component at the design
origin without grounding it by hand, check **Ground first component** on
the Design page of **Tools › Preferences**, under New designs (off by
default). A new design then starts with Component1 grounded, and when the
root holds no other component (all were deleted, or an Assembly design),
the first component you make in it with New Component or a feature's New
Component operation is grounded too, in the same undo step. With the
setting off, these start free. A component you insert does not need the
setting (see the next paragraph). Designs you open or import are not
changed. The commands of the Build tab do not follow this setting: a
profile placed on a plane or a face is held by its joint and follows that
plane or face. Unground frees it at any time.

The first component you insert into an empty assembly is grounded as
its base, with **Ground first component** on or off. This holds for
Insert Component, a design dropped in, a file
imported into the design, From an Open Design…, Insert from Library,
Place Component without a mount frame, Insert from Community and
Component from Web. "Empty" means the active component has no
components of its own yet: the top level of an Assembly design,
Component1 of a Hybrid design, or an empty sub-assembly. It stays where
the insert put it, and the message band says so, for example *Base:1 is
grounded as the base. To free it, choose Unground in the Browser.* Undo
takes back the insert and the grounding together. Later inserts are not
grounded, and neither are components placed by a mount frame. A component
you unground stays free, also when you insert more.

Ground fixes an occurrence: joints and drags do not move it. To be
reminded of it, turn on Tools › Preferences › Assembly › **Warn when
no component is grounded** (off by default): a design that places
components, none of them grounded at its top level, then shows a
warning in the message band when it opens, also when it opens
read-only. A design with bodies only and a new design show none. Ground
one of its components and the warning does not come back. Move/Copy
moves components as a timeline feature, a grounded one too, which stays
grounded at the new place. It is also in the context menu of a component's row and, for a
selected component, in the context menu of the view. A body (or a face)
of another component than the active one, clicked before Move/Copy or
in it, moves as that component: Move/Copy takes the occurrence and
selects *Move Object: Components*. A component picked by its row in the
Browser moves alone, also when it is deep inside a sub-assembly of the
active component: the move goes into the timeline of the component it is
placed in, and the active component stays active. When that component
is used more than once, the part moves in every place it is used, and
the panel says so; a point picked on the part where you picked it moves
the part to its target there. This also holds when both points are
picked on the top-level design: the part moves by them where you picked
it, and a target point on the top-level design is where the view shows
it. The distances of Free Move and Translate
go along the axes of the component the move is in, and their arrows
point that way, also when that component is turned. Components placed
in different components move in separate moves. With Point to Point, the Origin Point and the Target Point can
be on any component: a vertex, a sketch point, a construction point or
the center of a circle, picked where the view shows it. MitCad keeps the
occurrence that you picked it in, so the point is where that occurrence
places it, also on the second copy of a component placed twice. This
holds for the active component's own bodies too: with *Move Object:
Bodies* in a component placed twice, a vertex picked on the second copy
meets the Target Point where that copy shows it. So a plate imported as
a component goes against a body of another component either way: pick
its row under Objects with *Move Object: Components*, or activate it and
pick its body with *Move Object: Bodies*. When
that occurrence moves later, the move follows it. The Point of Point to
Position and the Axis of Rotate work the same way. Insert Component
inserts another design, linked or as a copy.

**What a copy brings.** With **Copy**, the design and its history become a
component of your design. The components, bodies, features and parameters
keep their names. A component or a parameter whose name is already used
gets a number. These come with the copy:

- materials, appearances, properties and drawings
- the pieces of split bodies, with their names
- the sketch blocks that its sketches use
- images, decals and annotations
- the pages of their [Notebook](notebook.md#notebook), with the to-dos on
  them, and their Named Places
- measured masses
- construction sets and Timeline groups
- the tolerance of the joins of an imported design

MitCad can join bodies of an imported design that are a few micrometres
apart. The features of the copy keep that tolerance, and the joins in the
rest of your design stay exact.

If an image, a decal, an annotation or a measured mass is on geometry that
is not in the copy, it is left out, and a message tells you so. This can
occur when you select **Choose parts…**.

These stay in the design that you inserted: named views, Display States,
explode views, selection sets, analyses, the to-dos of the To-dos page, motion and simulation
studies, saved Positions, CAM, print plates, the configuration table,
parameter groups and forms, symbols of the design and point clouds.
If the copy has linked components that an update changed through other linked
designs, the next update reads them again.
The entries that show when its components were made or pasted stay there
too: your Timeline gets one entry, for the insert.

The copy has the configuration or the preset that is active in the file of
the inserted design. Because the configuration table does not come with the
copy, you cannot select another configuration in it. To use another one,
insert the design with **Linked** and select its configuration, or change
the parameters of the copy. For a part of a library, select the size
before you insert it.

In a copy that you inserted with an earlier version, the bodies have
generated names. MitCad cannot find their names again: rename the bodies,
or insert the design again.

**Several designs at once.** In a project, Insert Component opens
**Insert from a Project**, which lists the designs of your projects.
The list shows at once the projects that MitCad read earlier in the
session, and MitCad reads them again in the background. To insert more
than one design, Ctrl+click or Shift+click more designs, then click
**Insert**. A double-click inserts only that design. MitCad asks
**Linked** or **Copy** once for all the designs. When some of them are
in other projects, it asks once whether to copy those into the project
and link them, or to insert them as copies. A design with configuration
rows still asks for its row. **Choose parts…** is only offered when you
insert one design. If one of the designs is the open design or links
it, MitCad skips it and the message band says why; the others go in.
The first design goes to the origin of the active component, and each
of the others goes beside the one before it. One progress window shows
the whole insert, and **Cancel** stops the designs not inserted yet. The
whole insert is one undo step, for example "Insert 3 components". You
can also select several designs in the Projects panel and drag them onto
the 3D view together. If MitCad still computes the open design when you
drop them, the message band says so, and they come in when it is done.

Each component that Insert Component, Insert from a Project, From an
Open Design…, Insert from Library or a drop from the Projects panel adds
comes into the Browser folded, so that a long list of inserted designs
stays short. The rows above it open, so that you see it under its
parent. Open its row as any other row; it stays open. New Component,
Create Components from Bodies and Paste keep their own folding: a pasted
copy opens and folds as the component you copied.

A design that keeps all its work in one component, as a new design does
in Component1, comes in as that component: one component named after the
design (its Component name, else its file's name), with Component1's
bodies, features and the components inside it, and no Component1 level
in between. It sits where you insert it, moved
as Component1 was in its own design, so joints and picks on it name its
parts directly (`bracket:1/Pin:1`). A design with bodies, sketches or
features in its root, or with two components or more, comes in with its
root as before. When such a linked design later gets a second component
or work in its root, the next update brings its whole structure in and
the message band says that its structure changed. Component1 then
appears inside the linked component, and the joints, sketches and other
picks of your design on its parts follow them there (`bracket:1/Pin:1`
becomes `bracket:1/Component1:1/Pin:1`), so they keep the same parts
and faces. Should one of them not be able to follow, the message names
it; pick that one again.

**Insert › From an Open Design…** lists the other designs open in this process,
whether they are tabs or separate windows. Choose a design and press **Insert**,
then choose **Linked** or **Copy** as with Insert Component. The insertion reads
that design's saved file. A design with unsaved changes, or one that has never
been saved, asks for **Save** first; **Cancel** leaves both designs unchanged.
Saving uses the source design's normal Save or Save As workflow. The destination
cannot select itself. Insertion and Undo affect the destination only.
MitCad reads a linked design again when you open the design that
holds it; the message band names each linked design it took again
("Electronics is updated from board.mitcad"), and warns about one it could
not read. It also takes changes in the designs that a linked design links in
turn.

**Work with a linked design.** A linked component changes only with its own
file. When you try to edit it (activate it, double-click its feature in
the timeline or the browser, or start a command on it), the message band
says "Electronics is linked from board.mitcad" with
**Open Linked Design**, which opens that design in a tab of its own; just
selecting the component shows nothing. Right-click a linked component's row
in the browser, or the component or one of its bodies in the view, for
**Open Linked Design**, **Update Link** (read that design's file, and those it
links in turn, again now) and **Update All Links** (every linked design's); the browser's menu has
the entries that belong to the link itself (Update Link, Update All
Links, Use Source Name, Choose Linked Parts…, Read Notebook…, the envelope's
entries and a board's Board Options…) in its **Link** submenu. Each update is one step
that Undo takes back. While the holder is open, MitCad watches the linked
files, also those inside linked subassemblies: when one changes on disk, or you save it in another tab, the
message band says "board.mitcad changed" with **Update**. Nothing is
updated on its own; the message stays until you press Update or close it.
When several linked files have changed, one message names them all, such as
"2 linked files changed: board.mitcad, case.mitcad", with **Update All
Links**. In the Docked layout the message and its button are in the status
bar.

**See which linked designs are out of date.** While a linked file is newer
than what your design shows, the component's row in the Browser has a
warning. Rest the pointer on the row to see which file changed. The warning
stays when you close the message, and goes when the component is updated. To take
the change:

- To update one component, right-click its row and choose **Link › Update
  Link**.
- To update them all in one step, right-click the top row of the Browser and
  choose **Update All Links**. The entry is there while a linked design is out
  of date.
- A component inside a linked subassembly is marked too when its own file
  changed, and so is the subassembly. Choose **Update Link** on the
  subassembly, or **Update All Links**, to take the change.

**Updates go through every level.** Suppose that a part is linked in a
subassembly, that another subassembly links that one, and that your assembly
links the second. Change the part and save it. When you open your assembly, or
choose **Update Link** or **Update All Links** in it, MitCad works out the
subassemblies again with the changed part and shows them in your assembly. In
an open assembly this is one step that Undo takes back. You do not have to open
and save the designs between, however many there are. The same holds for a
design with common dimensions that several parts link.

- MitCad uses the designs as they are saved. Save a design that is open in
  another tab before you update.
- The files of the designs between are not changed. The message
  names those that do not have the change yet. They take it when you next open
  or update them, and you can then save them.
- Save your assembly to keep the result.
- **Locate Missing File…** and **Choose Linked Parts…** read the linked design as
  it is saved. If a design inside it is newer, the component is then marked as
  out of date, and Update Link takes the change.
- If MitCad cannot read a design inside a linked design, or two designs link
  each other, the message names it. Its component stays as it was, and
  the others are updated.

A component linked from a version that is a milestone shows the name of the
milestone after its own name, also while its file is newer (refer to
*Milestones* in [Versions](files-and-projects.md#versions)).

In a design saved by an older version of MitCad, parts inside linked
subassemblies are checked from the next time you open it.

**Open Linked Design with a key.** **Open Linked Design** is also a command
of its own, in the command search and in Tools › Keyboard Shortcuts. It has
no key until you give it one there. Select a linked component or a body of
it, in the view or in the Browser, and run it: the linked design opens in a
tab of its own. For a component inside a linked subassembly, the
subassembly's design opens. When nothing linked is selected, or more than
one item, MitCad says what to select. It works outside sketches.

**A linked component is called what its design is called.** Give the
design a name in File › Design Properties…, **Component name**, or rename
its top row in the Browser. When you insert the design as a link, the
component gets that name; without one it gets the file's name. When you
change the Component name and save the design, the next update renames the
component in your assembly too, with all its occurrences.

A name you give in the assembly stays: rename the component there, or name
it by a formula, and updates leave it alone. To go back to the design's
name, right-click the component's row in the Browser and choose
**Link › Use Source Name**. The component gets the name the design has now
and follows it again. The entry is there only when the name does not follow
the design.

- Renaming or moving the file does not rename the component.
- If another component has the name already, the linked one gets a number,
  such as *Gearbox (1)*.
- If MitCad cannot read the design, the component keeps its last name.
- In an assembly last saved by an older version of MitCad, linked
  components keep their names. Choose Use Source Name for those that should
  follow their designs.

**Joints of a linked design keep the names they have there.** Rename a
joint, a rigid group, a constraint set or a motion link in the linked
design and save it: the next update gives it the new name in your design
too. One that you rename in your own design keeps your name. In a design
last saved by an older version of MitCad, the first update takes the linked
design's names and tells you each one that changed, so that you can rename
those you had chosen yourself. When that happens as you open the design, it
has unsaved changes at once (the `*` in the title): save it to keep the
names, or MitCad takes them and tells you again the next time.

**Joints on a linked design stay on their faces.** When the linked design
changes (a flange added to a bracket, a hole cut), its faces may come in
another order. Update Link finds each face that a joint, a sketch or
another feature of yours uses by where it is, so the joint stays on the
same face and the parts joined to it stay where they were, also when the
change makes that face larger or smaller. When the face is no longer in
the linked design, the joint is marked as broken on the timeline and the
update says so; pick another face for it. Until then the components stay
where they were, also when the update happens as you open the design.

**Changing sizes in a linked design keeps your dimensions and joints.**
When you make a linked board wider or move its holes in its own sketch,
its faces move. Update Link knows each face by how the linked design made
it (its feature and sketch line), so drawing dimensions and joints on
that face stay on it and show the new sizes. Only where the linked design
cannot tell (a body imported from a STEP file there, a face it no longer
makes) does MitCad look for the face where it was, as above. The holes of a
sheet metal part are found where they were too. When you delete one of the
holes that one cut made, a joint on another stays there, and a joint on the
deleted hole is marked as broken. When several holes of one cut move at the
same time, joints on them are marked as broken: pick the holes again.

This also holds when you replace the feature that made the body, for
example an Extrude Cut across a sheet metal part by a Sheet Cut: joints and
dimensions on its holes stay on the same holes. When two bodies have the
hole after the change, MitCad does not choose one for you: the joint is
marked as broken, and the update says that its geometry may be on another
body now.

**Before an update breaks something, you are asked.** When Update Link or
Update All Links would leave drawing dimensions, joints or other items
broken, a question lists them first: **Update** goes ahead, **Cancel**
leaves the design as it was, with nothing to undo.

**When a linked design's file is missing.** MitCad cannot find a linked
design whose file, or its folder, was renamed or moved outside MitCad, for
example in the system's file manager. (Rename or move it in the Projects
panel or on the Start page, and the links follow.) The component keeps the
bodies saved with your design, and its row in the browser has a warning
until the file is found, also after you save and open the design. Rest the
pointer on the row to read where the file is expected.

- **One component:** right-click its row in the browser, or the component
  in the view, and choose **Locate Missing File…**. The dialog's title
  names the file and the folder it was in. Choose the file where it is now;
  it may have another name. When other components of the design, or other
  designs of the project, link the same missing file, MitCad asks whether to
  repair them too: **Repair All** or **Only This One**.
- **All of them:** right-click the top row of the browser and choose
  **Resolve Missing Links…**, or type its name in the command search. Every
  component with a missing file is listed, with the file, its expected
  location and the designs that link it. Click **Locate…** on a row, or
  **Search a Folder…** to look for all the files by name in a folder and its
  subfolders. **Repair** gives the links the files that were found. Leave
  **Also repair the project's other designs that link these files** selected
  to repair closed designs too; the project gets one version for them.

Only the link changes: the component, its places, joints, patterns and
sketches stay, and nothing is added to the timeline. Undo takes the change
back in this design; the project's other designs keep theirs. If you choose
a file with a different design, MitCad reads it as Update Link does and asks
first when something would break. The file must be a MitCad design (for a
circuit board, a board) in the same project. Your own design, or one that
links it, cannot be chosen. To put a different design in the component's
place, use **Replace Component…**.

**When a piece of a placed part is missing.** A feature of a linked design
or a library part may fail while the rest of it is built, for example when
an option makes a head so small that its lobes no longer reach it. MitCad
places what is built and warns: the message band names each feature with
the reason, and the component's row in the browser and its feature in the
timeline show the warning until the part is whole again, also after you
save and open the design. Rest the pointer on the row to read what failed.
Change the part's values with **Edit Options…**, or correct its own design
and use **Update Link**.

From the command line, `mitcad-cli run` and `mitcad-cli info` open a
design as the application does, taking changed linked files at once. To
see what an update would do first, add `--keep-links`: the design opens
with its links as saved, the `link_update_preview` and `links` queries
(`--query`) show the pending update, and `update_link` with
`"hold_if_breaking": true` holds an update that would break items.
`--answers <file>` writes each script step's answer, such as whether the
update was held and what it would break.

**Re-attach.** Every annotation on a drawing's view (dimensions, notes,
balloons, weld, surface finish and datum symbols, feature control frames,
hole callouts, edge breaks, center marks, centerlines and edge
extensions), healthy or broken, has **Re-attach…** in its panel and its
right-click menu: click the edge, circle or corner it should use instead,
and it keeps its format, tolerance, texts and place. An annotation with
several picks asks for them in turn, starting with a lost one. Everything
it is attached to is highlighted in violet from the start; the pick asked
for has the wider highlight and the hint says which it is: click to
replace it, press Enter to keep it. The picks you have clicked or kept
turn orange and stay so until you finish or cancel; a pick you replace
loses its highlight. After the last, all are changed in one step
that Undo takes back; Esc stops with nothing changed. While it waits,
the edge, circle, arc or corner under the pointer is highlighted and
named as the Dimension tool does. A dimension's panel shows its **Type**,
which starts at **Auto**: as for a new dimension, the picks choose it, so
a linear dimension clicked on one circle becomes its diameter (an arc:
its radius), and one clicked on a single edge measures its length (click
the circle or edge, then click away from the view's lines to dimension
it alone, or click the middle mouse button; a corner waits for a second
pick). The Type lists the Dimension tool's types: with *Parallel to Edge*
or *Perpendicular to Edge* a third click takes the edge that sets the
direction, and *Tangent Near* and *Tangent Far* measure to the near or
far side of a round, as the tool does. Choose another Type to keep
the old one or make a particular one; the picks are then asked from the
start. A right click offers the same without starting again, as in the
Dimension tool: over a circle, an arc or a rounded face **Center**,
**Tangent Near** and **Tangent Far** (near and far once the other pick is
made), elsewhere on the view **Parallel to Edge** and **Perpendicular to
Edge**, which keep the picks made so far and ask for the edge last.
**Cancel** there, or a right click beside the view, cancels Re-attach.
The settings the new type has stay (format, tolerance, texts, the text's
place). The first click may be on
another view of the sheet: the annotation then moves to that view, and
its other picks are clicked there. A balloon moved to
another component shows that component's item number, and the status bar
says it. Tables, and lines, arcs, texts and hatches drawn on the sheet,
have no Re-attach. When the linked part has as many
faces as before and the one at the same place is of the same kind,
**Use Proposed** takes that one. For a broken joint, right-click it in
the browser or the timeline for **Re-attach…**: the proposed face is
highlighted, **Use Proposed** takes it, **Pick Again…** opens the joint
to pick its origin again; its offsets and limits stay. When no face is
proposed, **Re-attach…** opens the joint at once, as **Edit Feature** does.
The broken origin takes the next click: click the face or the edge it should
use, for example the edge of a hole, and then **OK**.

**Looks of a linked design.** The bodies of a linked component have the
materials and appearances that the linked design gives them. Its faces
look as they do in the linked design too: a face with an appearance of its
own, the faces of a feature with an appearance, and faces that show the
look of the body they came from (**Keep Appearances**). A face that prints
in a filament material of its own there does so here. The wood grain of a
body runs the way you set it in the linked design (**Grain** *Along an Edge
or Axis* in the Appearance tool), also when you move or turn the component.
Update Link brings changed and removed appearances, filament materials and
grain directions. A material, appearance, face appearance or grain
direction that you set on the linked component in this design stays as you
set it. A linked component saved by an earlier version takes the grain
directions of its design the next time you open this design, or at the next
Update Link. The mass properties that you entered by hand in the linked
design come along in the same way ([Physical Properties and Center of
Mass](modify-features.md#physical-properties-and-center-of-mass)). When an option of the component removes a body, for
example a gasket, the other bodies keep their looks, also those you set.
Names and measured masses that you gave them, selection sets and the
features that use them stay with them too. A feature that uses the removed
body shows an error until the option brings the body back.
A body that the linked design copies (Move/Copy
with Copy, a pattern, a mirror) and that shows the material or the
appearance of the body it was copied from there shows it here too.

When you insert, update or replace a component, its material is the same
material as one of this design only when the name, the density and all
other values agree, for example the yield strength and the S-N curve. If
a value is different, the design gets a second material with a number in
its name. For example, a thin component and a thick component of S355J2
have different yield strengths: the materials are then "S355J2" and
"S355J2 (2)", and each component keeps its own strength.

**Body names of a linked design.** The bodies of a linked component
show the names they have in the linked design in the Browser, also in
its components, in chosen parts and in a component inserted with options
or in a row of the design's table: when you change the options or the
row, the names follow. When two bodies of one component
would have the same name, the second gets a number, for example
"Louver (2)". Update Link and Update All Links bring renamed bodies; a
name that you give a linked body in this design stays. A linked
component saved by an earlier version whose bodies show names such as
"Body12" takes the linked design's names at the next Update Link.

**Materials of a linked design in an assembly.** When the root of the
design follows the **Assembly** policy (**Design Policy…**), the
materials of a linked design belong to that design. **Material** in the
context menu of the linked component, or of one of its bodies, on any
tab, shows the materials the linked design gives its bodies (checked,
not to be picked here) and offers **Edit in Place** and **Open Linked
Design**: change the material there, in the Material menu or the
Material tool of the linked design, and save it (**Save Source** when you
edit in place). For a part that a linked subassembly links in turn from a
file of its own, both open the part's file. The assembly takes the new
material with its normal refresh and **Update Link**, also when the design
is linked with options.
The Material tool says the same when you pick such a body. A material
that you set on a linked body here earlier stays, and the menu shows it
under **Set here instead** where it differs from what the linked design
gives. A linked design that you cannot open (a MitCad Cloud file without
access) shows its materials only. Under the Hybrid and Component
policies, and for library parts, you set a material on a linked body in
this design as before, and it stays through Update Link.

**Design presets.** When you make a new design, MitCad asks which preset
it starts with: Hybrid (selected), Assembly, Component or Drawing Only. Quick New, New
Design in the quick-access group, on the Start page and in the project
indicator, and New Design in the Projects panel ask; **File › New
Design…** always asks. Check **Remember my choice** to use that preset from
then on without the question. To be asked again, or to pick another
preset, set **Default design preset** on the Design page of **Tools ›
Preferences** (Ask every time, Hybrid, Assembly, Component or Drawing Only). Cancel makes
no design.

Hybrid starts with Root and an empty Component1, and allows every modeling
operation. Assembly starts
with a components-only root, and MitCad offers to enable sketches and
machining owned by that assembly when you first need them. Linked is
the default when inserting a design. Component keeps its geometry
directly in Root: there is no Component1, your first sketches, features
and bodies belong to Root, and Root takes no components. Its outgoing
associative references and first-sketch
attachments are disabled by default. You can change the policy using
**Design Policy**, which lists the existing exceptions to the proposed
settings. Component designs made with an earlier MitCad keep their
Component1 as they were saved.

**Drawing Only designs.** A Drawing Only design holds drawings, their 2D
drafting and purchased items, and no model geometry: use it for an
electrical or pneumatic schematic that belongs to an assembly. Sketches,
features, construction geometry, components and imports are refused in
it. Save it, then insert it into the assembly with **Insert Component**,
Linked, so that it stays with the assembly in the Browser; open it from
there. The crimps and ferrules you add to it with **Add Purchased Item…**
are counted on the assembly's Bill of Materials once for each placement,
while the schematic itself is not listed as a part. In the schematic's
drawing, **Insert Drawing View…** offers the saved assemblies of the
project that use it ("uses this design"): pick a view of one of their
drawings, and it shows here, read from the assembly as saved, without
linking the schematic back to it.

**See a design's preset.** The Projects panel, **File › Open from
Project…** and the Browser's Root row show each design's preset by its
icon: a page with one block for Component, with a block and a small one for
Hybrid, with three small blocks for Assembly, and a plain page for a design
whose policies you set yourself or whose file cannot be read. The lists
show the preset of the saved file; the Root row follows your changes at
once. Click the icon on the Root row to open **Design Policy** for Root.
A preset that does not fit what Root holds now is unavailable there, and
MitCad says why: a Hybrid design with components placed in Root cannot
become Component without moving them, so its structure stays as it is. A
Hybrid design whose geometry is all in Root can switch to Component, and
**Undo** switches it back.

**Edit a linked design in place.** Right-click a linked component and
choose **Edit in Place** to work on its shared source while seeing the
holding assembly. The timeline, browser, and Undo history belong to the
source. The assembly around it is faded, and geometry you pick from it
is captured at the current position. If the source is open in a tab,
that tab waits until you finish: its content is disabled, but the
document tabs still work, and its notice has **Show** with the
assembly's name to go back to the assembly with your edit as it was.
A subassembly or another component inside a design that is linked with its
components has **Edit in Place** too: MitCad opens that linked design's
own file with the subassembly active, and the whole linked design takes
the edit when you finish.
When the linked design links that component in turn from a file of its
own (a part linked into a subassembly that you linked into this
assembly), Edit in Place opens the part's own file, however many linked
designs are between, with this assembly around the part. Save Source
writes the part's file only. When you finish, this assembly shows the
change at once, as one undo step. The subassembly's file is not written:
it takes the change when you next open it, or with Update if it is open
in a tab. Other assemblies that link the subassembly take the change when you
open or update them, also while the subassembly's file does not have it. If a design on the way cannot be
followed (a library part, a design linked with options or shown by its
envelope, a missing file), MitCad says which file and why, and nothing is
opened.
While a design is edited in place, **Edit in Place** of another linked
component in it (also the one New Component makes with **In Its Own
File**) asks whether to finish the current edit first. **OK** saves the
pending changes to the current source, returns to the assembly and edits
the component in place there. **Cancel** keeps the current edit as it is;
a component just made stays, linked in the design. If the assembly shows
the current design without its components, MitCad says so and offers
**Open Linked Design** instead.
A linked component cannot be activated in the assembly. Its browser menu
has **Edit in Place** and then **Open Linked Design** where other rows
have **Activate Component**; a component inside a linked subassembly has
the same two commands for the design that owns it: the linked
subassembly's, where Edit in Place makes that component active, or the
file the subassembly links it from. The row's Activate radio button
is disabled, and its tooltip names the file the component is linked from
(for a component inside a linked subassembly, the subassembly that owns
it too) and the commands that edit it. When you try an edit that a linked
component refuses, such as activating it or opening one of its features,
the message says which file the component is linked from (for a component
inside a linked subassembly, which linked design it is part of) and offers
**Edit in Place** beside **Open Linked Design**. Edit in Place is not
offered in a design opened read-only, for library parts, or for a MitCad
Cloud file that you cannot open. MitCad reads the linked file only when
you choose one of these commands: selecting the row, clicking the
disabled radio button or showing the menu loads nothing. With
**Start Edit in Place from a linked component's row** in Preferences ›
Assembly (off by default), the row shows an **Edit in Place** button in
that place, also on the rows of components inside a linked subassembly,
and a double-click on the row in an Assembly design starts Edit in Place
too.

**Link projected geometry to the assembly.** While you edit a design in
place, **Project** shows **Link to Assembly** when you pick an edge, a
face or a vertex of the assembly, such as the edge of a hole in a
neighboring part or the corner of a plate.
It is off by default, so the projection is a fixed copy. Turn it on to
keep the projection linked to the assembly's file: the design stays a
file of its own and opens on its own with the projection where it was
last. The link remembers the placement of the design you edited in, so a
design placed twice, or used in other assemblies, keeps that placement as
its reference. A Component design needs its policy to allow references to
other components for this link. Geometry made from the design itself
cannot be linked: another placement of it in the assembly, a placement of
it inside a subassembly, or a part whose own projections come from this
design. That would be a circular reference, and Project says so.

When the assembly changes, choose **Update Assembly Projections** (in the
right-click menu of the view or of the projected curves, or by searching
for it) to move the projected curves to where their sources are now, as
one undo step. Features and constraints that use the curves stay on them.
If the assembly's file was moved or renamed, MitCad asks you to choose
it; a file that is not that assembly is refused. Until then, and when the
source is gone, the curves keep their last position and the status bar
says why.

To make the geometry a stable base again, select the projected curves in
the sketch, right-click and choose **Freeze Projection**. The curves stay
where they are, fixed, and no longer follow their source. This also
works for any other projection made with **Projection Link**. Undo links
them again.

**Save Source** names the source file and writes only that file.
**Save Source with Description** also records a project version with
your description. A source save can affect every assembly that links
that design. In a cloud project, editing takes the source's edit lock
and checks for a newer version. Save checks the source, its version,
write access, and the edit lock again. A refusal leaves your edits
available to continue or recover.

**Finish** and **Close** offer **Save Source**, **Discard**, and
**Continue Editing** when the source has pending edits. Discard takes
back edits since the last source save or since you entered the mode.
When Finish returns to the assembly, it can take the saved source
geometry as one undo step. Save in the assembly writes the assembly
only. Placement, joints, flexible positions, configuration choices,
option bindings, and cuts scoped to an occurrence belong to the
assembly. A local copy has independent modeling history.

While you edit in place, **Save As** (to a folder, a project or MitCad
Cloud) and **Save to Project** are not available for the source: the
source keeps its own file, and they say to finish Edit in Place first.
If the source's file changed elsewhere since you started editing (another
program wrote it, or a newer version of it was saved in the project), the
source save does not overwrite it: it says so, and your edits stay open
to continue, recover or discard. In a cloud project whose server has
newer versions, the source save asks you to take them with **Sync Now**
first. Saving the assembly, or a design that links the assembly, never
gives the source a new version; only an explicit source save does.

If an edit lock is handed over while there are still pending edits,
those edits remain available for recovery. Saving them requires an
explicit source save after write access and the lock have been checked.

**A linked design with components.** When you link a whole design that
has components, such as a key that slides on its base, the linked
component keeps them. The Browser shows its components under it, placed
as the design places them, with the design's joints, rigid groups and
grounding. Constraint sets that use points, axes and planes also come
along, as do motion links with numeric coupling sizes. Constraints that
depend on round geometry and motion links that use picked sizes or cam
profiles need the source geometry and are left out. A machined occurrence
in the source shows its component's plain bodies in the linked tree.
These relationships are read only, like the linked component. They change
only with the design's file. Right-click the linked component's row and
select **Flexible** to let its parts move in your assembly, as in a
[flexible subassembly](#flexible-subassemblies): drag the key along the
design's own slider, join it to a part of your assembly, or animate the
slider. Each flexible placement keeps its own joint values. Update Link
and Update All Links take the design's changes into its components and
joints and keep those values, within the joints' new limits. If the
design no longer has a joint, a placement's own value of it is dropped
and the message band says so ("Slider:1: its own value of Joint1 is
dropped, as slider.mitcad no longer has the joint"). If the design no
longer has a part that a joint of your assembly uses, the part stays
where it was ("Key:1 is no longer in slider.mitcad; it stays where it
was, as this design uses it"). A design without components, and a
design linked in an earlier version of MitCad, keep its bodies as one
component. Use **Choose Linked Parts…** on a linked tree to keep particular
parts and their relationships. The message band names joints dropped when
their parts are left out. A part used by a joint of your assembly stays
where it was when its existing placement can still be used. When
placements of a source component keep different nested parts, each
choice gets its own component definition. If that split would detach
a joint in your assembly, MitCad keeps the existing selection and names
the joint. **Whole Design** brings the tree back in one step.

**A linked design with components and options.** A design with
components and a configuration table, such as a drawer slide made in
three lengths, can be linked in one of its rows. In Insert Component,
choose the row; the slide comes in with that row's bodies, joint limits
and shown parts, and with its components, joints and motion links as
above. Its values can also follow a parameter of your assembly, such as
the drawer's depth. Each link reads the design as it rests: a drive or a
drag saved in the design's file does not move the link's parts; a
flexible placement still moves them. When a mechanism of the design
cannot hold with all its joints at rest (a closed linkage that does not
close there), that mechanism comes in as the file was saved, with a
message; give its joints rest values at which they hold together to
bring it in at rest. Rigid groups and joints added to the design, or
moved in its timeline, come in on Update Link in the design's order, so
a rigid group made before the joints it should hold for still holds
its parts together in the link. Inserting the same row again places
the same component again; another row makes another component, named
after the row (slide (L450)). **Edit Options…** changes the row or the
values in place: the joints keep their identity, so a flexible
placement keeps its own values within the new limits and joints of your
assembly on the slide's parts keep holding. If the new row or values
leave out a joint that a flexible placement has its own value of, the
value is dropped and the message band says so, as after Update Link;
the same happens when changing a parameter of your assembly moves the
slide to such a row. When a value of your
assembly gives the slide a length its table does not have, the change
goes through, the slide stays as it was, and its options name the rule
it breaks. Update Link reads the changed file in the same row and
values.

**Link part of a design.** You can link only some components or bodies
of a design, for example one bracket of a board. In Insert Component,
select **Linked**, then **Choose parts…** instead of **Whole design**,
and click **OK**. For a design outside the project, select **Choose
parts…** in the question that offers **Copy into the Project and Link**
(**Copy into the Parts Folder and Link** without a project).
The list shows the design's components as its browser
shows them and the bodies of its root, each with a check box. Tick what
you want. A ticked component comes with the components in it, where the
design places it. If the design places a component twice, tick the
occurrence that you want: only that one comes in. A component ticked
inside a component that is not ticked comes in alone, at its place in
the design. Update Link and Update All Links then take only the changes
of the ticked parts; a change elsewhere in the design changes nothing
here. If a flat link's design no longer has a ticked part, the component keeps the
part as it was saved, and the message band says so ("Bracket:1 is no
longer in board.mitcad; its saved shape is kept"). A linked tree reports a
missing selected part and removes it unless your assembly uses it. When
there are no selected bodies left, the update keeps the saved link.
To change the choice
later, right-click the linked component's row in the browser (**Link**
submenu), or the component in the view, and choose **Choose Linked
Parts…**; **Whole
Design** in that list links the whole design again. The change is one
step of Undo. A joint to a part that you untick keeps its place and shows
a warning. Show as Envelope… makes the envelope of the linked parts
only. A library part takes the whole design.

**Copy part of a design with its history.** In Insert Component, select
**Copy**, then **Choose parts…** instead of **Whole design**, and click
**OK** (for a design outside the project: tick **Choose parts…** in the
question, then click **Insert as a Copy**). Tick parts in the same list
as for a link. Only the ticked components and bodies of the root come in,
each with the features that make it, so you can edit them in your design.
The other components are left out of the copy. The bodies of the root that
you did not tick are taken out by a **Remove Bodies** step at the end of
the copy's timeline. The insert is one step of Undo. A copy has the
components inside it only once for all the places where the design puts
that component. So if the design places a component twice and you tick
different things inside it in each place, the insert is refused and the
message says to tick the component the same way in each place.

**Link part of a design in a preset.** When the design has presets (or
configuration rows), the dialog of **Choose parts…** shows a **Preset**
chooser under its list (**Configuration row** for a design with Only these rows). For a
chess set whose presets are White and Black, tick only the king and
choose **Black**: only the king comes in, black. The chooser starts at
the design's default preset and lists only the presets that change a
ticked part: its shape, appearance, visibility or place. A preset that
changes only parts you did not tick is not listed, and the default stays
listed even when no preset changes the ticked parts. With several parts
ticked, a preset is listed when it changes any of them; the ticked parts
come in together, each as the preset makes it. When a preset leaves a
ticked part out of the design, the note under the chooser says so and
**OK** stays off until you choose another preset or untick the part.
MitCad reads the design in each preset once, while you look at the list,
and keeps working out which presets to list as you tick: you can tick
and untick parts at once, a small spinning mark beside the chooser shows
while the presets are read, and **OK** waits until the presets for the
parts ticked now are there. **Cancel** stops the reading.
The design is read in the preset first, so whatever depends on its
values comes in as the preset makes it. Each insert makes a component of
its own: another insert of the same design, with other parts or in
another preset, never shares it. To change the preset later, right-click
the component and choose **Edit Options…**; **Choose Linked Parts…**
changes the ticked parts and keeps the preset. Update Link reads the
changed file in the same preset, and the linked bodies and components
keep their identities through all of these, so joints and features that
use them keep working.

**Link a skeleton design.** A design without bodies, with only
sketches, 3D sketches, Curve Through Points curves, construction planes,
axes and points, can drive the layout of several other designs (top-down
design with a "skeleton"). Save the
skeleton, then in each part or assembly design that uses it choose
**Insert Component**, or **From an Open Design…**, select **Linked**
and **Whole design**, and click **OK**. The skeleton comes in as a
read-only linked component without bodies: the browser and the view
show its sketches and 3D sketches with their curves and points, its
Curve Through Points curves, and its construction
planes, axes and points, with the names they have in the skeleton, where
the skeleton places them (in its one component's coordinates when its
root holds only that component). Use them as you use another
component's geometry: create a sketch on a linked plane, project linked
curves with **Projection Link** and build features on them, or
intersect with them. The [design policy](#design-policy) of both
components applies as for any other component. Link more skeletons in
the same way for other features. When the skeleton is saved again,
**Update Link**, **Update All Links** or opening the design brings the
change in, and the sketches and features that use the linked geometry
follow, also when the link is moved or turned, without picking it
again. If the skeleton no longer has a sketch, plane, axis or point that
your design uses, or no longer has a curve or point of a sketch that it
uses, the linked component keeps its last geometry so that your design
still builds, and the message band names the component and the sketch
or plane ("skeleton: Plane1 is not in skeleton.mitcad as this design
uses it; …") each time the links are read, until you give the features
other geometry or restore it in the skeleton. One that nothing uses
goes. If the skeleton's file cannot be read, the component keeps what it
has, with a message. No body is made for a skeleton. A skeleton inserted
as a **Copy** comes in with its history, as any copy.

**One set of values for every design.** The user parameters of a linked
skeleton come with it, so a skeleton can hold the main sizes of a whole
product. With `Width` and `Height` in the skeleton, type `Height / 2` in any
value field of the design that links it, in a sketch dimension, in your own
parameters or in the options of another component; `{param:Width}` works in
properties and drawing texts. **Edit Parameters** shows them in a group with
the linked component's name, and `from Common` beside each name. They are
changed in the skeleton only: change `Height` there and save, and **Update
Link**, **Update All Links** or opening the design brings the new value to
everything that uses it. One Undo takes the update back.

A parameter renamed in the skeleton is renamed in your design and its
formulas too. One deleted there that your design uses keeps its last value,
and the message band names it each time the links are read. When your design
or another skeleton has a parameter of the same name, the new one gets the
component's name before it (`Common_Width`), and the message band says so.
Delete the linked component, or replace it with a design that lacks the
parameter, and each parameter you use becomes your own with its last value.
The skeleton's file is not needed to open or build your design. A design
linked for its bodies only, with options or with chosen parts, brings no
parameters.

A skeleton can be laid out in 3D, for example the geometry of a
suspension: parametric points made with **Points from Coordinates**,
their X, Y and Z set from parameters, joined by the lines of a 3D sketch
drawn from point to point (each end snaps to a point as a **Linked
Point** and stays on it) or by **Curve Through Points** curves through
them. Linked, its points come in as construction points, its 3D sketch
with its lines and points where the skeleton puts them (keeping their
identities), and each Curve Through Points curve as the same curve
through fixed points, with its corner radii and end directions. Change a
parameter in the skeleton and save it: after **Update Link** the linked
points, lines and curves move together, the lines still ending on the
points. To build on them in your design, draw a 3D sketch whose points
snap to the linked points or to points of the linked 3D sketch and run a
**Pipe** or **Sweep** along its curves, run a **Pipe**, **Sweep**,
**Loft**, **Surface Sweep** or **Surface Loft** along a linked curve
itself (pick the curve or the linked 3D sketch's lines in the linked
skeleton as the path, a guide rail or a rail, so a pipe follows a smooth
skeleton curve exactly), project a linked
curve with **Projection Link**, or place a joint origin on a linked
point: all of them follow the skeleton, also when the link is moved or
turned. A 3D
sketch point or line or a curve that the skeleton no longer has but your
design uses is kept with its last geometry and a message, as for
sketches.

A skeleton may hold bodies too, such as named surfaces that parts are
cut or thickened from. Linked whole, its bodies come in under
**Bodies** with the names they have in the skeleton, and a rename in the
skeleton follows on **Update Link** (a name you gave a linked body in
your design stays). When the skeleton shows sketches or construction
geometry (a plane or a sketch whose light bulb is on), they come in as
well, as for a skeleton without bodies, and whether the skeleton already
had its bodies when you linked it or gained them later makes no
difference: the same named sketches, planes and bodies. A skeleton you
linked while it showed none of them brings them too once it shows one
(you turn a sketch's light bulb on or add a plane in it): **Update
Link**, **Update All Links** or opening your design brings the sketches
and construction geometry in, and its bodies keep their identities, the
names you gave them and what uses them, so the link ends up as if you
had inserted the skeleton again. So does a link made with an older MitCad
of a skeleton that already showed them, the next time you open your
design or update the link, even when the skeleton has not changed. A
component linked with chosen parts of such a skeleton that you set back
to the whole design (**Choose Linked Parts…**) brings its sketches and
construction geometry at once, the bodies chosen before keeping their
identities. If the skeleton's file cannot be read, or is no longer a
design, the message says that the linked bodies, sketches and
construction geometry could not be read and the component keeps those it
has. A sketch the skeleton hides because its features use it comes in
hidden.
A skeleton
with components, chosen parts, and a part whose sketches are all used
and hidden link their bodies only. A skeleton linked with its sketches
is linked whole and shown in full: to link only some of its bodies or
show it by its envelope, insert it again with those options. Each linked
body keeps its identity when the skeleton gains or loses another body:
a feature in your design that uses the second surface keeps using it
after the first one is deleted from the skeleton, and a feature that
used a deleted body reports it instead of taking another one.

**Link a subassembly in a configuration row.** When the design has
components and [configuration rows](configurations.md#configurations), Insert Component
shows **Configuration row** under **Whole design**, set to the design's
default row. Choose another row, for example the long version of a frame,
and click **OK**: the design comes in with its components, made in that
row. To change the row later, right-click the linked component's row in
the browser, or the component in the view, and choose **Edit Options…**
(or click the gear after its name in the browser). Choose the row in
**Preset** (**Row** when the design has **Only these
rows**) and click **OK**: the options take that row's
values, except those you bound to this design's parameters. The change is
one step of Undo. The tooltip of the component's row in the browser names
its row. If the design cannot be made in its row, the row shows as failed,
with the reason in its tooltip. A design linked with chosen parts takes no
row.

A design without components that has configuration rows, such as a bar
made in a few lengths, gets the same chooser (**Preset**, or
**Configuration row** when the design has **Only these rows**). It comes
in made in the row you choose, follows that row on Update Link, and
**Edit Options…** changes its row later, as for a subassembly. When you
copy a design from outside the project with **Copy into the Project and
Link**, Insert Component then asks only for the row, and the copy in the
project is linked in it.

When such a design shows sketches or construction geometry, they come in
with it in its row, as when you link it whole (see the skeleton with
bodies above): the same named sketches and planes, with the same light
bulbs, placed and sized as the row makes them. They follow the row: on
Update Link, when **Edit Options…** gives the component another row, and
when a value you bound to a parameter of your design changes. A sketch
in your design that is placed on one of them, or that projects one of
their curves, keeps following it. If the new row no longer has a sketch
that a feature of your design uses, that sketch keeps its last shape and
a message says so.

**Show a linked design by its envelope.** A linked design of many parts,
such as a machine in a production-line layout, can be heavy. Right-click
its row in the browser and choose **Link** › **Show as Envelope…**. Type a detail
size in millimeters, or leave the field empty for 1 % of the design's
diagonal (at least 5 mm), and click **OK**. The occurrence shows
the [envelope](more-features.md#envelope) of the design's bodies: one light body in the
shape of its outside, with openings larger than the detail size kept
open. For a flat link, only the envelope is kept in memory and in the
design's file while the component shows its envelope. When the linked
design changes, MitCad makes the envelope again. **Show in Full** on the
same row brings the design's bodies back. Both are one step of Undo. A
library part and a design linked with options cannot show an envelope.

For a design linked with its components, **Show as Envelope…** hides that
occurrence's detailed bodies and Browser rows behind the envelope. The
linked geometry and relationships stay in the document, including joints
that connect to a part under the envelope. **Show in Full** recovers the
same tree, its Flexible setting and its joint values.

Each occurrence chooses for itself. If a linked design is placed more
than once, **Show as Envelope…** changes only the occurrence whose row
you right-clicked: for example, the machine in front of a production line
in full and the others as envelopes. An occurrence of a flat link goes into a
component of its own that links the same file, such as **Machine
Envelope**, so its row is then **Machine Envelope:2**. It stays where it
is, with its joints. If you leave the detail size empty, the occurrence
takes the detail size that the other occurrences of the design are shown
at. **Show All as Envelope…** changes every occurrence of the component
at once. **Show in Full** brings that one occurrence back to the design's
bodies. A design linked with its components keeps the occurrence in
its original component while showing its envelope.

Joints to faces, edges and vertices of the linked design keep their
places while the design is shown by its envelope. MitCad finds the faces
where another occurrence shows the design in full, or uses the places
that the joints had when the design was last shown in full. Joints that
you make while the envelope is shown use the faces of the envelope.

A design that shows a linked design by its envelope needs this version
of MitCad or a later one: an earlier version does not open it. To open
the design in an earlier version, choose **Show in Full** for every
envelope first, and save.

**Save a component as a design.** Right-click a component's row in the
browser and choose **Save As › Save Component as Design…**. This writes
the component as a design file of its own. The row of the root and the
rows of linked and library components do not have it. The new design's root holds the component:
its features and timeline, its sketches and construction geometry, the
parameters that its expressions and the formulas of its equation curves
use, the components in it, and its
materials, appearances, property sets and design policy. Linked and
library components in it stay linked. A linked subassembly whose options
are bound to parameters of this design keeps those bindings: the
parameters come along, so the new design reads the subassembly with the
same values, and changing the parameter there changes the subassembly.
The component's drawings come along too, with the parameters and tables
that their texts, drawing sketches and dimensional constraints use. The same is true when you insert
a design as a **Copy**.

A copied equation curve keeps its size in a design with other units: the
numbers without a unit in its formulas stay in the units of the design
that it came from, also when you edit the formulas. An earlier version of
MitCad does not open a design with such a curve.

A component can refer to things outside it: a sketch on another
component's face, a projection of another component's edges, a body of
another component that a feature uses, a Pipe, Sweep or Loft that runs
along a curve, a 3D sketch or a sketch of another component (a linked
skeleton's curves). The new design cannot carry these references. The
dialog lists them before you save. In the new design, each one keeps its
current geometry, as a broken link keeps the geometry that it had: such a
path becomes fixed curves where the curves are now. A path whose curves
have no result is left out, and the dialog says why. A hub's shaft spline
or keyway that mates a shaft in another component gets the shaft's
standard, sizes and angle as its own, and no longer follows the shaft. Joints to other
components stay in this design. This design does not change.

Select **Replace with a link to the new file** (off by default) to make
the component in this design a linked component of the new file. Its
occurrences keep their places, joints and grounding, and its bodies keep
their names. The replacement is one step of Undo. A linked component
keeps no splines or keyways to mate with: if the shaft spline or the
keyway of a hub in another component mates with a shaft in this
component, MitCad names the hub's feature and changes
nothing. Give that feature its own sizes first. Click **Save…** to choose the file: the
project and folder as Save As asks, with the component's name as the
file's name.
MitCad does not write the component over the design's own file or over
a file that a component of the design is linked from, also when the name
differs only in case: choose another file.

MitCad follows a link only to a file in the design's project (without a
project: in the design's folder and the folders in it). If you select
**Replace with a link to the new file** and choose a file outside the
project, MitCad asks what to do before it saves. **Save into the Project
and Link** saves the file into the project's `parts` folder (a name that
is taken gets a number) and links that file, so that the link is followed
when the design opens again. If your design is in a folder without a
project, the button is **Save into the Parts Folder and Link**, and the
`parts` folder is beside the design. **Save There and Link** saves the file
where you chose; the link to it is not followed, and the component
keeps the bodies saved with this design. **Cancel** saves nothing.

**Save an assembly as a single body.** **Save as Single Body…** on the
root's row in the browser, or **Save As › Save as Single Body…** on a
component's row, writes the solids that the design or that occurrence
shows as one body of a new design file. Use it when an assembly is finished, to place it in a larger
assembly or to make drawings of it without its components, joints and
features. The new design's root holds one body and nothing else:

- The body holds every visible solid body of the occurrence and of the
  components in it, where they are placed now: in the pose that the
  joints have, also a pose that a motion study kept with **Keep
  Position**. A component that is placed more than once is in the body
  once for each placement. Hidden bodies and components are left out.
- The solids are not joined. Holes, gaps and solids that do not touch
  stay as they are, so the body can hold several solids that are apart.
- The body is in the occurrence's coordinates: its origin and axes. For
  the root, they are the design's.
- Surface and mesh bodies are left out, and MitCad tells you how many.
  When the occurrence shows no solid body, MitCad says so and writes no
  file.
- The new design does not follow this design. Later changes here, such
  as moving a component or editing a feature, do not change it.

The file dialog proposes the name with "Single Body" after the
component's name (for the root, the design's file name). As with Save
Component as Design, MitCad does not write over the design's own file
or a file that a component is linked from. **Cancel** saves nothing.
This design does not change. Insert the new design with Insert
Component: it comes in as one component with one body, which Create
Drawing… draws in base and section views as any body.

**Replace a component.** **Replace Component…** puts another design in
the place of a component: a new version of a part saved under another
name, or a part to try instead. Choose it in the Assemble group with the
component selected, or on the component's row in the browser, or on the
component in the view. The dialog's title names the component it
replaces. In the dialog:

- **Design file**: type the file's name, or click **Browse…**. Select
  **Linked to the file** (on by default) to link the design, as Insert
  Component does; clear it for a copy of the design with its history.
  The file can also be a STEP or IGES file (`.step`, `.stp`, `.iges`,
  `.igs`) or a circuit board's `.kicad_pcb`; **Browse…** offers each kind
  and all of them together. A STEP or IGES file comes in as Import brings
  it into a new component: as a copy, so **Linked to the file** is off
  and cannot be selected, and a STEP assembly as components or one base
  feature, as you choose when the dialog asks. A board comes in as Insert
  Board links it, so **Linked to the file** stays on: with the replaced
  board's Board Options when the component was a board, else with Insert
  Board's defaults. Replacing a board with its file in another folder
  links it to the file there: use it when a board's file was moved or
  renamed, or for another board.
- **Library part**: click **Choose…** and pick a part in the component
  browser, as Insert from Library does. The part comes in the row you
  chose, or with the options you set for a part whose table lets you
  choose them; the dialog shows them after the part's name.
- **Component of this design**: another component of the design takes
  its place.

A profile you placed with the Build tab stays one when you replace it with
a library's profile: it keeps its place and its length, and the Cut List
shows the new profile. See [Change a profile for
another](build-tab.md#change-a-profile-for-another). Where the replacement
goes:

- **Replace in**: **All occurrences** (every place of the component) or
  **This one** (the place you chose; the others keep the component).
- **Name**: the name the component has after the replacement, and
  **Use the replacement's name** where you can choose it (see below).

The view shows the replacement at once, and the dialog lists each joint,
constraint, bound length and motion link that was on the component, and
each other feature that used its geometry in the place replaced: a
sketch on its face or projecting its edges, a derived body, construction
geometry, a tool body, the axis, path or plane of a Circular Pattern, a
Pattern on Path or a Mirror of components. Each one stays on the
replacement's face, edge or point of the same name, as when a part was edited and saved under
another name, or else on the one at the same place: a plane in the same
plane, a hole on the same axis, a corner at the same point. A body, a
sketch and construction geometry stay on the replacement's of the same
name. A joint on a mount frame goes to the replacement's mount frame of
the same name, such as End B of a pipe fitting, also when that frame is on
a component inside the replacement. If the replacement has no
frame of that name, the joint goes to the next frame that is left, and the
dialog tells you to check that it is the right one. A construction plane or
a mirror on a mount frame goes the same way. A hub's shaft spline mates
with the replacement's shaft spline, and a hub's keyway with the
replacement's keyway. If the replacement has nothing to match it (a face,
a body, a sketch or a construction plane it does not have), the dialog
says so.
The feature is not deleted: it stays on the timeline, marked as broken,
until you edit it and pick new geometry. A joint origin aimed along an
edge, an axis or a round face of the component keeps its direction the
same way: the edge or axis is found on the replacement as the origin's
point is, and the dialog lists it as the origin's direction. If the
replacement has nothing to match it, the dialog says the direction is
lost, and the joint says so until you pick a new direction in Edit
Joint. A feature that uses the
component both in the place replaced and in a place that keeps it (This
one) has each pick handled where it was made: those in the place
replaced go to the replacement, the others stay. A derived body of the
component takes the replacement's body, and what you made on its faces
further down the timeline (a sketch on a face, a fillet of its edges)
follows it to the replacement's faces.

Components that follow a pattern of the old component (Follow Pattern,
such as a bolt in every hole of a plate) follow the replacement's
pattern of the same name or kind, and go to its holes. If the
replacement has no such pattern, the dialog says so, and the pattern of
components stays on the timeline, marked as broken and without its
copies, until you edit it and pick another pattern to follow.

A joint or constraint on a component inside the old one, such as a
footprint of a board or a component of a linked design, goes to the
replacement's component with the same reference or name (R1) or else
the one at the same place, and there to its face, edge or point as
above. So do a sketch placed on such a component's face and other
features' picks of it, and, with All occurrences, a drawing's views,
dimensions and annotations on its bodies. If the replacement has no such
component, the dialog lists them as not matched: a feature stays marked
as broken, and a drawing shows the dimension or annotation as not found
until you pick it again.

The replacement takes the places of the old component, with their
positions and grounding. With All occurrences the old component goes,
and the components inside the replacement keep the names that the old
ones had: a board's footprints stay R1 and J1, not R1 (1) and J1 (1).
A name that another component still uses keeps its number.

Which name the component has afterwards:

- **All occurrences, with a replacement of the same kind**: a linked
  design that replaces a linked design, a library part that replaces a
  library part, or a copied design that replaces a component of the
  design's own keeps the old component's name by default, as a new
  version of the same part does. The **Name** row says so ("Bracket,
  kept from the replaced component"). Select **Use the replacement's
  name** to give it the name it is inserted with instead, the file's or
  the part's name: every place then shows that name with its own number
  (Bracket_v2:1, Bracket_v2:2), also after you save and open the design
  again. The name is checked as an inserted component's is; a part that
  would get the old component's name anyway (a file of the same name
  from another folder, or a library part in the same row) has nothing to
  choose. A library part in another row offers its name with that row.
- **All occurrences, with a replacement of another kind** (a library
  part for a linked design, for example): the replacement's own name.
- **This one**: the replacement's own name; the other places keep the
  old component and its name.
- **Component of this design**: that component's name.

The bill of materials, the cut lists and the drawings of the old
component follow the replacement. Click **OK** to keep it; it is one step
of Undo, "Replace Bracket with Bracket_v2". **Cancel** takes it back.
MitCad does not replace a component inside a linked design. Where a
feature cannot keep a marked pick (a path along sketch curves of the
component that the replacement does not have), the dialog names the
feature, and you edit it first.

**The active component in the view.** While a component other than
the root is active, MitCad draws everything outside it as a ghost.
Outside it are the root's own bodies, the other components, their
sketches and their construction geometry. A ghost body is see-through
in its own color. Ghost lines and planes are pale. MitCad draws these
normally: the active component's sub-components, the sketch that you
edit and the origin's planes.

You can still pick (click) a ghost as a reference, with the usual
highlights. Examples are a face to sketch on, a face to project and a
measurement. A click takes the active component's own item under the
cursor first. This occurs also where a ghost lies in front of that
item. Thus, to pick a ghost, click where only the ghost lies. When you
activate the root, or undo the activation, MitCad draws everything
normally again.

Two settings of Tools › Preferences set each of these behaviors to off:
**Ghost inactive components** on the Browser and Timeline page and
**Pick the active component first** on the Design page. The rendered view and Render Image show
every body normally. Screenshots show the view as it is.

**How opaque the ghosts are.** You can set this for all inactive
components, and for one component on its own:

- **Global opacity** applies to every inactive component. It is in Tools ›
  Preferences, on the Browser and Timeline page, under Active component. It
  goes from 5 % (nearly invisible) to 95 % (nearly opaque), and is 20 % by
  default. **Restore Defaults** of the page sets it back to 20 %.
- **Individual Opacity…** gives one component an opacity of its own, for
  example to keep a component that you align to easy to see. Right-click
  the component in the Browser and choose it under **In the View**. It
  applies wherever the component is placed. The components in it are not
  changed: give them an opacity of their own. **Use Global** in the same
  dialog removes it.

While the component is active, or while **Ghost inactive components** is
off, MitCad draws it normally. Its own opacity comes back when it is
inactive again. An individual opacity makes no Undo step, and the design
does not save it: when you close the design, it is gone. **Edit in Place**
keeps it: after you finish, the components of the assembly have their own
opacity again. While you edit in place, the assembly around the design is
at 20 %, whatever Global opacity says. You can pick and measure ghosts at any opacity. The opacity
applies to bodies only.

**A sketch on another component's face.** A sketch of the active
component can lie on a face or a construction plane of another
component. Use Create Sketch on the face where an occurrence shows it.
The sketch stays linked to that face. It follows the face when the
face changes or when either component moves.

**Activate the component of a picked face.** Create Sketch and the
Construct commands ask a question when you pick a face, a plane or an
edge of a component that is not active. This includes a component that
is placed in the active component. An example is "The face belongs to
M6 rod bracket:1, but Corner brace:1 is active." A second line tells
what each answer does: "If you activate it, the sketch goes into M6 rod
bracket:1. If you keep Corner brace:1 active, the sketch goes into Corner
brace:1." (A Construct command names the plane, axis or point instead.)
The question opens beside the face that you picked, so that the face
stays in sight. Click **Activate M6 rod
bracket:1** (the default) to put the sketch or the construction feature
into that component. MitCad activates the component, and the command
continues with the same pick, at the occurrence that you picked. The activation is one
step of Undo, as the radio button makes. Click **Keep in Corner
brace:1** to put it into the active component, linked to the face, edge
or vertex. Select
**Don't ask again** to stop the question. To start it again, set **Ask
to activate the component of a picked face** on the Design page of
Tools › Preferences. MitCad does not ask for the faces and planes of the
active component, for its origin planes, or for a face that the design
policy does not let you sketch on. It asks for the origin plane of
another component, picked in that component's Origin folder in the
Browser.

**Fillet, Chamfer and other features on another component's body.** A
feature that changes a body goes into that body's own component. When the
first edge, face or body that you pick for Fillet, Chamfer, Shell, Draft,
Offset Face, Replace Face, Split Face, Split Body, Delete Face, Move Face,
Linear Dimension, Radial Dimension, Fillet Radius, Thread, Press Pull, Hole, Dogbone or
Combine's target belongs to a component that is not active, MitCad
activates that component without a question and the command continues with
the same pick. The panel says so: "Fillet goes into Lid (now active)." The
activation is one step of Undo of its own, before the feature: Undo takes back the feature first, then the
activation. Cancel keeps the activation. If you pick the bodies of two
components, the panel shows why the feature cannot be made and a button
**Activate Lid** under it. The button activates that component and keeps
only the picks on its bodies; the panel says how many other picks it
dropped. The setting **Ask to activate the component of a picked face**
does not apply to these features.

Project in such a sketch, or in any sketch, also takes edges, faces
and vertices of other components. These projections are linked when
Projection Link is on. Construction planes, axes and points take the
faces, edges, vertices, construction planes, axes and points, and sketch
curves and points of other components too, linked. Other features
work only on the bodies of their own component.

Extrude and Revolve are an exception for the object an extent ends at.
Extrude's To Object, on either side, and its Start: Object can take a face
or a body of another component. Revolve's To Object can too. Pick the
object where an occurrence shows it; the component of the object stays
inactive. The feature stays linked to that occurrence: it follows the
object when the object changes or when either component moves. When you
edit the feature, the panel shows the object where you picked it. Hole's
To Object takes only an object of the hole's own component. The panel
says so when you pick another component's face or body.

### Assembly cuts

A weldment of plates and beams is often welded first and then machined
as a whole: faces milled, holes drilled to size. An assembly cut does
this. You make the cut in the assembly, and it changes the parts that it
reaches there only. Each part's own design keeps its undersized hole.

1. Activate the assembly component, or keep the root active.
2. Start **Extrude** or **Revolve** with **Operation: Cut** from a sketch
   in the assembly, or **Hole**.
3. **Affected components** lists the parts that the tool reaches. A
   linked part, and a part that is placed more than once, start
   unchecked. Their rows say why.
4. Check the occurrences to machine. The row then says **Machined in
   this assembly; its own design stays as it is.** Uncheck a row to leave
   that occurrence out.
5. Click **OK**.

The cut is a feature of the assembly. It comes in the assembly's
timeline after the parts it cuts.

- **Only the occurrences that you checked change.** Two occurrences of
  one part can differ in this assembly. The linked design's file does
  not change, and neither do other assemblies that use the same part.
- **The removed material stays on the part.** MitCad keeps where the cut
  lies on each part. When the part moves later with its joints, with
  Drive Joint, in a motion study or when you drag it, the hole moves
  with it.
- **Mount Component's holes** in a linked part, or in one occurrence of a
  part, are assembly cuts too. They follow the mounted component: move it
  on the part, and the holes are cut where it is now.
- **The Browser** shows the occurrence as machined in the tooltip of its
  row. The selection card says so too.
- **Open Linked Design** opens the part's own design, without the cuts.
  The message band says so.
- **Update Link** reads the part's new design, and the cut is made again
  on it. When the cut no longer reaches the part, the part stays as it
  is and the cut shows a warning.
- **Drawings, exports and analyses** of the assembly show the machined
  parts: STEP, meshes and 3MF, mass properties, interference and contact
  sets. The Bill of Materials still counts each machined occurrence as
  its part, in one row per part.
- **Hole** shows **Affected components** in place of **Objects to Cut**
  when you make the hole in a component that has components in it. A
  hole that machines other components has a cosmetic thread only: with
  **Modeled** checked, or a tapering thread, the hole cuts the bodies of
  its own component, and the panel shows **Objects to Cut** again.
- **Copy and paste** of the assembly, and **Save Component as Design**,
  keep the cuts: the copy's cuts machine the copy's parts.

Features that you add later to the part's own definition, in the same
design, do not reach its machined occurrences. Add them before the cut
in the timeline.

### Design policy

A new design starts with an empty component, Component1. Component1 is
active, so the first sketch and feature go into it. Further new
components are Component2, Component3 and so on. A design made with an
earlier version keeps its first component's name, Part1. By default,
every component and the root can hold sketches, features and
components.
Also by default, sketches and features can use the faces and the
geometry of other components.

For a stricter design, Design Policy… sets what a component can hold
and link to. Find Design Policy… on a component's row in the
browser, or in the command search. Select a preset, or set each
setting on its own:

| Preset | A component can hold |
|---|---|
| **Component** | Sketches and features, no components |
| **Assembly** | Components, with construction planes, axes and points and patterns of components to lay them out |
| **Hybrid** (the default) | Everything |

In an Assembly design, New Component makes each new component in a file
of its own by default: an empty design with the Component preset, linked
into the assembly ([Components](#components), In Its Own File). Clear In
Its Own File for a component inside the assembly's own file.

A blocked setting shows how many existing objects break it. A policy
never changes or removes anything that exists. It only refuses new
work, and gives the reason. A design that you save with a policy keeps
the policy. On a low screen the settings scroll; **OK** and **Cancel**
stay in sight below them.

A linked component has the policy of its design. When you change the
policy there and save the design, Update Link brings the change, and so
does opening the design that holds the link. A policy that you set on the
linked component itself stays until its design changes.

**Movement.** Under Movement, **Components move** sets how the
component's own components may be moved:

- **Freely** (the default): Move/Copy, drags and poses.
- **Along joints only**: only along their joints, assembly constraints
  and rigid groups. A new Move/Copy of a component that is already
  placed, a change of an existing one, Capture Position and a drag that
  would place a component that nothing holds are refused. A component you
  have just inserted can still be placed before its first joint.
- **Posed only**: nothing that moves them is kept; they can only be posed
  for the session.

The component that holds the moved component decides: a subassembly with
its own policy limits the movement of its components, the design's
policy that of the components in the root. Existing Moves stay; Design
Policy… counts and lists them as with the other settings. The setting
also limits the window's Mode (see
[Mode: Play, Joints and Full](#mode-play-joints-and-full)). The presets
leave it as it is.

**An assembly's own layout.** An Assembly holds no modeled features, but
it can hold construction planes, axes and points, and patterns and
mirrors of its components. For example, make an axis on another
component's geometry and turn a Circular Pattern of bolts about it. A
construction plane, axis or point that uses another component's geometry
follows that component. To keep it where it is when that component
changes or is deleted, right-click it in the timeline or the Browser and
choose **Freeze in Place**. A design with the Assembly policy, or with a
subassembly that has it, can also be linked into an Assembly, with its
components or with only some of its parts.

A skeleton design is different: it is a design of sketches and
construction geometry that you link into several designs, so that they
share one layout and follow its file. An assembly's own construction
geometry is the layout of that one assembly. Use a skeleton when the
layout is shared or drives the shape of components, and the assembly's own
construction geometry when only the placements in this assembly need
it. Construction geometry made on a skeleton's planes can be frozen in
place too, when the skeleton should no longer move it.

**Presets of your own.** Design Policy… can keep any set of the
settings as a preset of your own. Set the settings, click **Save as
Preset…** and give it a name. Choose it later from **Own preset** in
Design Policy…, as Default design preset in Preferences › Design, and
in New Design's question. **Rename…** and **Delete** change your own
presets; the three built-in presets cannot be renamed or deleted. A
deleted preset changes no design: designs and components keep their
settings. Preferences › Export Settings and Import Settings carry your
presets to another computer.

**A preset named before a built-in preset took its name.** A preset of
your own saved as *Drawing* or *Drawing Only* before Drawing Only became
a built-in preset keeps its settings under a new name: *Drawing (own)*,
or *Drawing (own 2)* when that name is taken too. Your other presets stay
as they were. MitCad saves the new name at once; a Default design preset
that named the preset follows it, and the message band tells you once.
A project's stored preset of such a name is read the same way, and
Project Settings lists the new name among its problems until the
project's design policy is saved again. A new preset still cannot take a
built-in preset's name.

**A project's design policy.** Project Settings › Design policy sets one
policy for the designs of a project. Everyone who works on the project
gets it, and each change is saved as a version.

- **Default preset** is the preset that New Design and Quick New start
  the project's designs with. **None** leaves the choice to each person.
- Without **Enforce**, the default preset is only a template: New Design
  asks with the project's preset selected, and the design's policy can
  be changed later.
- With **Enforce**, the Root of each design keeps to the **Allowed
  presets**. The default preset is always allowed. A Root can be
  stricter than its preset, but a change that allows more is refused,
  with the reason. The components inside a design keep policies of their
  own. With one allowed preset, New Design asks nothing; with several, it
  offers only those.
- Designs that do not match an enforced policy stay as they are.
  Project Settings lists them. Open each one and choose an allowed preset
  for its Root in Design Policy…. Until then, only changes toward the
  policy are accepted in it.
- Undo and Redo keep to an enforced policy too. A step that would give
  the Root more than the allowed presets allow is not taken: a message
  says why, and the design stays as it is. Other steps undo and redo as
  before. A design that did not match the policy when it came under it
  can still be undone back to how it was.

A project that uses a preset of your own keeps that preset's settings
under its name, so everyone gets the same policy without having the
preset. A script or the assistant that makes a new component can give
it that preset by its name too.

### Moving features and bodies

**Modeled bodies in the root.** A design often starts with sketches
and features in the root. Components come later. When you make a
component in a root that has modeled bodies, MitCad asks first. This
occurs with New Component, Create Components from Bodies, the New
Component operation of a feature and Clone Body. The question has
three answers:

- **Move into a New Component** puts every modeled body of the root
  into one new component. The features, sketches, construction
  geometry and parameters that made the bodies go with them. The new
  component stays where the bodies are now, grounded, so nothing
  moves. As a result, the root holds only components. You can then
  edit the design and reuse it as a component.
- **Continue as Is** makes the component and keeps the root's features
  where they are.
- **Cancel** makes nothing.

For Create Components from Bodies, the move gives each selected body's
component the features that made that body. The answer to "Don't ask
again for this design" is saved with the design. If the feature that
you add uses what moved, the feature goes into the new component too.
An example is an extrude of a moved sketch.

**Later moves.** The same moves are available later:

- **Move Features into a Component**, on a component's row, moves all
  its modeled features.
- **Move to Component**, on a body, a sketch, a construction plane,
  axis or point, or a feature in the timeline, moves that one item. The
  features that go with it move too. On a body row that is selected
  with other body rows of the same component and occurrence, it moves
  all of these bodies to one destination. With **Create New**, they go
  into one new component.
- **Move the Features That Made It into the Component**, on a
  Component from Bodies step, gives that component its history. It
  then removes the step.

To move only a body, from the timeline marker on:

1. Open Move to Component on the body's row.
2. Check **Move only the bodies**.
3. Select a component that exists already.

A Body Transfer step in that component moves the body there. The body
stays where it is in the design. The features that made the body stay
in their component. The later features of the destination work on the
body. A move of the destination takes the body along.

The component that the body came from is now perhaps empty, but the
design still needs it, because its features make the body. Delete would
delete these features too. To take only the empty component out of the
browser, use **Remove Component** on its row (**Remove a component and
keep its history**, below).

To continue modeling in the component that receives the move, check
**Activate destination after move** before you click **Move**. After
the move, that component is active, and new features go into it. For
**Create New**, the new component becomes active. The check box is
clear each time that the dialog opens. If the component cannot be made
active, the move stays and MitCad tells you why.

Some features work on bodies that would end up in different
components. Examples are a combine, a cut through both bodies and a
sketch on a face of another body. Such a feature cannot go with only
one of the bodies. MitCad lists such features and offers to keep those
bodies together. Each move is one undo step.

**Construction planes in a component placed elsewhere.** A construction
plane that goes into a component that is moved or turned stays where it
is in the design. It keeps its definition: an Offset Plane is still an
Offset Plane with its distance, and it follows the plane or face that it
is made from when that changes. A sketch on the plane goes with it and
stays on it. Where the plane was made from the origin planes, axes or
point, it is now made from fixed geometry at the same place. Some planes
cannot keep their place in a component placed elsewhere, and Move to
Component tells you why:

- A Tangent Plane, which turns about the axis of a curved face
- A Plane Perpendicular to Face at Point, and a flange's wall plane
- A plane made from a face, a point on a face or a path, while a sketch
  or another feature is made on it: its axes in the plane would turn

In such a case, use Create New, or a component placed at the same place.
Construction axes and points move only into a component placed at the
same place.

**Move a component to another parent.** If a component is active when
you make a new component, the new one is inside it. You can move it
out. **Move to Component…** on its row in the browser lists the root
and the other components by their full paths. Select one. MitCad moves
the component, with everything in it, under the one that you selected.
This changes the structure only. To move the component in space, use
Move/Copy, which is also in the context menu of its row.

The component stays where it is in the design, also under turned
parents. Its history, parameters, name and grounding stay too.
Sketches, links, joints, cut scopes, section analyses, Isolate,
annotations, and the drawings' views, dimensions and balloons that refer
to it through its old place follow it.

Parents that the component cannot go into are listed grayed, with the
reason:

- Its current parent
- Itself, and what is placed in it
- A component placed more than once, because the move would change
  every copy of it
- A linked component

What the move cannot keep is named instead of changed:

- An occurrence placed by a Move, a captured position, a joint, a
  constraint or a rigid group in its parent
- A joint whose moved component would change
- A link across it, while the timeline moves a parent on the way
- Pattern at Points
- A drawing of a component that shows it, when it would leave that
  component

The move is one undo step. Cancel changes nothing.

**By a drag in the browser.** Drag the row of a component onto the row
of the component that is to be its new parent. On a component of the
same parent, use the middle of the row: its top and bottom edges change
the order instead. Drag it onto the root's row to move it to the root.
While you drag, the name of the row under the pointer is green when the
component can go there. Where it cannot go, the name and the frame are
red, and a note under the row tells you why, with the same reasons as in
Move to Component. Release there, and nothing changes. When the
component is in a rigid group with other components, MitCad asks
whether to move the rest of the group with it (**Move Together**) or
only the dragged component (**Move Alone**). The move is checked once
more before it is made, and it is one undo step. On the row of its
current parent, a component in a folder comes out of the folder.

Either way, the moved component's row in the browser stays folded or
open as it was, and so does every row inside it, also after Undo and
Redo.

**Move bodies, sketches and construction geometry by a drag.** Drag the
row of a body, a sketch, or a construction plane, axis or point onto the
row of a component, or onto the root's row. The rows of the same kind
that are selected with it, in the same place, go too. As for a
component, the name of the row under the pointer is green when they can
go there. Where they cannot go, the name is red, the pointer shows that
they cannot, and a note beside the row tells you why: the reasons are
those of Move to Component. Release there, and nothing changes. When
only what you dragged moves (for example, a plane that nothing uses, or
a body with the features that made it), the move is made at once. When
other items must go with it (the features made from a sketch or a plane,
or bodies that a feature connects), Move to Component opens on that
component and lists them: select **Move** to move them all, or Cancel.
The move is checked once more before it is made, and it is one undo
step.

**Remove a component and keep its history.** Remove Component takes a
component out of the design from the timeline marker on, and keeps
everything that was made before. Right-click the row of the component in
the browser and choose **Remove Component**, beside Delete. If you select
more component rows first, they go too.

The timeline gets a step for it, for example RemoveComponent1. From that step
on, the component and everything in it are not in the browser, in the view,
in the Bill of Materials, in the mass or in a file that you export of the
whole design, and you cannot select them. Show All
does not bring them back. The component's sketches, features and parameters
stay in the design. When you change one of its dimensions, the bodies that
you moved into another component follow.

| To | Do this |
|---|---|
| See the component again for a moment | Move the timeline marker to before the step |
| Turn the removal off and on | Suppress the step, and unsuppress it |
| Bring the component back | Delete the step, or use Undo |

Remove Component takes out only the occurrence that you chose. The other
occurrences of the same component stay, with everything in them. If you
remove a part inside one occurrence of an assembly, the other occurrences of
that assembly keep the part.

If you remove the active component and it has no other occurrence, Root
becomes active. You cannot remove Root, a part of a linked design, or a copy
that a pattern makes. For a copy, suppress it in the pattern, or use **Release
from Pattern** first.

Use **Delete** when you do not need the component any more: its last
occurrence takes its features with it, and what depends on them.

**Keep a move as the placement.** When you move or turn a component with
Move/Copy, the timeline gets a step for it, for example Move1. Deleting
that step puts the component back. To remove the step and keep the
component where it is, right-click the step in the timeline and choose
**Keep as Placement**. The place that the move gave the component becomes
its own placement, as if you had put it there from the start. A step that
moves several components keeps all of them in place. One Undo brings the
step back.

MitCad tells you why, and changes nothing, when it cannot do this:

- Another step places the component too: another move, a captured
  position or a pattern. The message names that step.
- An earlier step uses where the component is, and would change without
  the move: a joint, a constraint or a rigid group on it, a cut that can
  reach from one component into another, or geometry taken from another
  component. The message names these steps.
- The component is grounded, or it is part of a linked design.
- The component is posed. Reset its pose first.

A step that is suppressed or after the timeline marker does not have the
entry.

### Pocket Insert

**Assemble › Pocket Insert** seats a placed part and cuts a pocket and a
side opening in the target body. The command uses the solid geometry of
the part, such as a nut, a magnet, or an irregular part.

1. For **Target**, pick a hole's circular rim. To use a separate axis,
   pick it and then pick the target body’s planar **Offset Face**.
2. Pick the planar **Exit Face** on the side of the target body where
   the part slides in.
3. For **Part**, pick the seating face on the part’s occurrence. Pick
   the **Part Axis** on the same occurrence.
4. Set **Offset** to measure the seating depth from the rim or the
   offset face. Set **Angle** in the panel or in the ring's value box.
   Drag the ring to turn the part in the view.
   **Clearance** is the total allowance across the pocket, shared
   equally by both sides.
5. Under **Sweep From**, **Axis** opens a path from the seat’s axis
   to the exit. Choose **Back** to sweep the full width of the seated
   part to the exit, especially if the part extends behind the axis
   and the preview shows a warning.

The see-through red preview shows the material the tool removes. Select
**OK** to save the seat and the cut as one feature in the timeline.
Double-click that feature to change its picks or values. The part stays
linked to the feature, so a change to its solid geometry updates the cut.

### Joints and constraints

**Joint and As-Built Joint.** Joint has an origin A and an origin B.
As-Built Joint has a component A. When you pick origin A, or As-Built
Joint's component A, the component of A becomes see-through. It also
lets clicks through. Thus you can pick origin B behind it.

When you pick B, the preview shows A where the joint puts it. Click
the button of Origin A again to show A normally for another pick.

Origin B is never taken from the component of origin A. This also
applies when you pick B again after the preview. Where two components
lie on top of each other, for example two copies of one block at the
same place, a click on an edge or a corner takes the one of the other
component. Another copy of the same component, or another component in
the same sub-assembly, can be origin B.

**Aiming an origin on a corner.** An origin on a vertex, a sketch point
or a construction point is at that point, with the axes of its
component. To turn its Z axis, pick a **Direction A** or **Direction B**
once both origins are picked. Pick a straight edge, an axis, a round
face or a flat face of the same component, for example an edge that
leaves the corner. The Z axis then points along the edge or axis, or out
of the flat face, and **Reverse** turns it the other way. An origin on an
edge takes a direction too.

You can do both with one click on a flat face. Near one of the face's
corners the click picks the corner and aims it out of the face (its
**Corner**). Near the middle of one of its straight edges it picks the
edge's middle (**Edge midpoint**), and near a round edge that circle's
center (**Circle center**), each aimed out of the face. Direction A or B
then shows the face. Elsewhere on the face the click gives the **Face
center**, as before. So a box joined from the corner of its bottom face to
the corner of a plate's top face stands on the plate with its sides in
line with the plate's.
The origin stays at the point. The offsets, Angle and Flip work on the turned
axes as on any other origin. The joint keeps the edge or axis itself,
not its direction at that time. So when the corner moves or the edge
turns in a later change of the component, the joint follows, also on a
linked component. Clear the direction to give the origin its
component's axes again. Replace Component keeps the direction on the
replacement's matching edge or axis, and Update Link keeps it on the
linked design's changed edge (see Replace a component).

The same applies to As-Built Joint's component B, and to geometry 2
and the second face of Constraint and of each row of Constraint Set:
they are never taken from the component of the first pick. Every type
of constraint holds two different components, so this applies to each
type.

It also works the other way round. When you pick origin A, component A
or geometry 1 again after the second pick is set, it is never taken
from the component of the second pick. Where the two components lie on
top of each other, the click takes the other one. If you click only the
component of the second pick, the status bar says why nothing was taken.

**Seeing the origin before you click.** While you pick origin A or B, the
point under the pointer shows where a click puts the origin. A dashed ring
marks it, an arrow shows its Z axis, and a caption says what it is. On a
circular edge it is the **Circle center**, with the arrow along the axis.
On a flat face it is the **Face center**, with the arrow along the face's
normal. On a round face it is the **Axis point**, on a straight edge the
**Edge midpoint**, and on a corner the **Point**. On a flat face, near
one of its corners, the middle of a straight edge or the center of a round
edge, the marker jumps there (**Corner**, **Edge midpoint**, **Circle
center**), with the arrow out of the face. The click gives that same
origin. The marker goes when the pointer leaves the item and when you
click. The same marker shows for As-Built Joint's Motion Origin, which
also has a **Direction** under it. Joint Origin's Geometry shows only the
Face center on a flat face.

**Sliding a component across the joint.** A joint puts origin A on
origin B: an edge's origin is the middle of the edge, a face's the
middle of the face. **Z Offset** moves A along the joint's Z axis, for
example along the edge. **X Offset** and **Y Offset**, above Z Offset,
move it along the joint's X and Y axes, across Z. So a rail joined edge
to edge can sit flush with two faces of the other component: Y Offset
lifts it onto the top face, X Offset brings its front in line with the
front face, and Z Offset slides its end to the other's end. **Angle**
turns the joint about Z first, and X Offset and Y Offset follow that
turn. An arrow in the view drags each offset, and each takes an
expression. X Offset and Y Offset are 0 unless you set them, and a
joint of a design saved before they existed opens with both at 0, where
it was. The X Offset, Y Offset and Z Offset arrows are drawn in the colors
of the X, Y and Z axes, and the Angle ring in Z's.

**Keeping faces flush.** An offset can be measured from faces instead of
from the origins. Beside each offset's value, pick a face of each
component, or a point, a round edge or an axis. The value is then the
distance between the two along the joint's axis, and the offset keeps that
distance when a component's size changes: at 0 mm the two faces stay
flush when the plate or the box grows. The **×** beside the picks clears
them, and the offset becomes a plain value again, with the component where
it was. Dragging an offset's arrow does this too: where a face of the
moving component comes in line with a face of the other one, the arrow
snaps there and both faces light up. Let go there, and the row takes the
two faces as its reference at 0 mm. A row that already keeps two faces a
distance apart, say 5 mm, keeps that distance when you drag its arrow: the
arrow also snaps where another face of each component lies 5 mm apart,
and let go there, the row takes those two faces at 5 mm. Faces that are
not square to the offset's axis, or a round face, are refused with a
message that says why.

**Threaded parts and Gap.** Some components know that a connection point
is a threaded end: how long the thread is and where its shoulder or its rim
is. Pick the connection points of a plug and a socket, for example, and the
plug goes in until its shoulder stands at the socket's rim. The lengths of
the two threads do not matter, and the joint keeps this when you choose
another size of either component. **Gap**, below Z Offset, then says how far
the joint is left open: at 0 mm the shoulder stands against the rim, at 3 mm
the plug stays 3 mm out. Leave it empty to use the components' own default,
which the field shows, for example `Auto (1 mm)`. Gap takes an expression as
the other values do, and the component follows while you type. The field
shows only when both ends are threaded, or when Place Component put a
threaded end in a hole or on a pipe's end of any other body, and not while Z
Offset is measured between faces: the faces then say how deep the plug goes. A pipe without a
shoulder goes in by the smaller of the two thread lengths.

The joint tells you when something does not fit, and is made all the same:

- the gap is so large that the threads no longer meet;
- the end reaches the bottom of the inside thread or of the hole;
- the hole that the end was placed in has another diameter now, so that the
  thread does not fit in it;
- the two threads differ in size, pitch, hand or starts. A tapered or a
  parallel outside pipe thread (R or G) fits a parallel inside one (Rp) of
  the same size, and a tapered one (R) also fits an inside G thread.

When you select the joint, its card shows the Gap.

The offsets go along the joint's own axes, not the design's. On a round
face the joint's Z axis is the face's axis, so on a shaft that lies
along the design's X axis, Z Offset slides it along the shaft, and X
Offset and Y Offset move it across. Watch the arrows in the view: each
points the way its offset moves the component.

**An as-built slider along an edge.** Slide Along moves an As-Built
Joint's slider along the X, Y or Z axis of its Motion Origin, or of
component B when there is none. A component that sits at an angle, for
example a tilted rack, slides along none of them. Pick a **Slide
Direction** under Slide Along instead: a straight edge, a sketch line or
an axis of any component in the joint. An arrow on the line shows the
way the slide's value grows, and **Reverse** turns it the other way. The
slider then moves along that line. Its limits, its rest value and Drive
Joint stay those of the axis Slide Along names (Slide Y Limits, Slide Y
Rest), and the Motion Origin stays where the motion is measured from.
The joint keeps the edge or axis itself, so the slide follows it when
the edge turns in a later change, and after you save and open the
design again. If the edge is gone, for example because its component
was replaced without a matching edge, the joint fails and says so; pick
a new Slide Direction in its panel. Clear the Slide Direction to slide
along the Slide Along axis again. A circle, an arc or another curved
edge is not a Slide Direction: the panel does not take it, and the
status bar says why. If a straight edge you picked becomes curved in a
later change, the joint fails and says so.

**Seeing which way a slider moves.** Slide Along names an axis of the
joint's frame, not of the design. Origin B's Z axis is the normal of
its face or the direction of its edge or axis, so on a side face of an
upright post the joint's Z lies across the post and its Y points along
it. While Type is Slider, the preview shows a captioned arrow at the
joint's origin, **Slide X**, **Slide Y** or **Slide Z**, as the panel
names the motion. It points the way the moving component goes as the
slide's value grows, and it follows each change of Slide Along, the
origins, Angle and Flip, so you can pick the axis by looking at the
arrow. Angle and Flip turn component A, not the slide: while the
preview moves A, they leave the arrow where it is. When the preview
moves B's side instead, the arrow shows where B goes, and Angle turns
it. As-Built Joint shows the same arrow on its Motion Origin, or on
component B's axes when there is none; with a Slide Direction, its
arrow on the line takes its place. Other joint types show no such arrow.

**Where a joint goes.** A joint belongs to one component. It can move
only that component's own components. The joint goes into the active
component. Thus a joint that you make while a sub-assembly is active
cannot mount that sub-assembly in its parent. Made in the parent, the
same joint moves the sub-assembly as a whole. Its own joints and rigid
groups stay as they are.

When your picks lie under a component other than the active one,
MitCad asks where to make the joint, for example:

> The two picks are in Frame and in Shaft Roller. A joint made in Shaft
> Roller can move only Shaft Roller's own parts. Make it in Assembly,
> which holds both, so that Shaft Roller moves as a whole?

**Make it in Assembly** makes the joint in the component that holds both
picks. The active component stays active. The panel says where the
joint goes, and after OK the status bar says it too. **Keep Shaft
Roller** keeps the joint in the active component. **Don't ask again**
keeps your answer as a preference. To be asked again, set
**Preferences › Assembly › When the picks are in another component than
the active one** back to **Ask**. As-Built Joint, Rigid Group,
Constraint and Constraint Set ask the same way. When you select the
picks before you start the command, MitCad asks before the panel opens.

**What a joint in the parent moves.** Made in the parent, a joint moves
one of its sides: the first pick's side, unless that side cannot move.
When that pick lies inside a sub-assembly, the whole sub-assembly moves,
with its origin and every part inside it. The parts keep their places
in it. Nothing else moves: the other components, the top-level design's
own bodies and the copies of a pattern stay where they are. The preview
shows exactly what OK moves. Undo, or deleting the joint, puts it all
back. When you delete instead what the component is joined to, the joint
goes with it and the component stays where it is, with everything joined to
it. To keep the sub-assembly where it is, ground it before you make
the joint: the joint then moves the other side. Ground keeps a
component where it is from then on. It does not put back a component
that a joint has already moved.

A copy that a pattern of components places stays where its pattern puts
it, like a grounded component. A joint on a copy moves its other side,
and a copy cannot be dragged: edit the pattern to move the copies.

**When neither side can move.** A joint whose two sides cannot move
only holds where they are, or it fails. The message says what holds
each side, for example *Pin:1 is grounded*, *Seed:3 is a copy that its
pattern places*, *Plate:1 is joined rigidly
to Base:1, which cannot move*, or, for a slider at its position, *Plate:1
is held at its driven position by Joint1 on Base:1, which cannot move*.
Free a motion of that joint, or remove its position, to let the side
move. Two carriages that Build placed are the exception: a Rigid joint
or a Rigid Group between them makes them move together (see
"Carriages that move together" under Build).

**Rigid Group.** A Rigid Group holds its components where they are when
you make it, as one piece. It works wherever it is in the timeline, also
when the joints that place its components come before it. When you
drive, drag or animate such a joint, the other components of the group
follow the one the joint moves. When you move one component of the
group, the others move with it. In a Flexible subassembly the group
holds its components in each occurrence too: when you drive the
subassembly's joints for one Flexible occurrence, the group's other
components follow there. When the group cannot hold its
components together, for example when one of them is grounded and a
joint moves another, the group fails and the message says what holds
each component. Groups saved by earlier versions keep joining their
components as they are where the group comes in the timeline; make such
a group again to have it hold its components where they are.

**Constraint** holds one component against another, one constraint at a
time. Each constraint takes away only some motions. To add one:

1. Select the type, or keep Automatic. Automatic follows the picks, as
   in the table below.
2. Pick geometry 1 on the component that moves. While you pick geometry
   2, that component is see-through, so that you can pick what is
   behind it.
3. Pick geometry 2 on another component.
4. Set what the type needs: the offset of an align or an insert, the
   angle of an angle, the second face, the second moving face and
   Parallel of a center (see "Centering between two faces" below).
5. Set **Orientation**: **Facing** or **Same Way** for faces and
   circles, **Outside** or **Inside** for a tangent.

An origin plane is a constraint's geometry as a flat face is: pick the
XY, XZ or YZ row in an occurrence's Origin folder in the Browser, or in
Root's Origin folder for the assembly's own plane, and Automatic gives
an Align with Offset and Orientation.

The preview shows the components where the constraint puts them.
**OK** adds the constraint and closes the panel. **Shift-click on OK**
adds it and opens the panel again for the next one: the type and the
other settings stay as you left them, and so does the component chosen
to hold the picks; the picks start empty. OK's tooltip says so.
**Cancel** in the next one keeps what you already added. Each constraint
is a feature of its own in the timeline and one undo step. **Suppress** adds it
suppressed. When a constraint cannot hold, the panel says why. Point at
the message to see the places in the view.

To edit a constraint, double-click it in the timeline or select Edit in
its menu in the Joints folder. A constraint added with Constraint opens
in the Constraint panel. A set of several constraints, or one with
limits, opens in Constraint Set.

**Centering between two faces.** A Center constraint centers geometry 1
between geometry 2 and its **Second Face**, two parallel planar faces of
the other component, without midplanes. For a width, also pick the
**Second Moving Face**: the middle of geometry 1 and that face is
centered, for example both sides of an insert between the walls of a
slot. **Parallel** also holds geometry 1 parallel to the two faces: the
insert's sides along the walls, or a pin's axis (its round face or its
circular edge) along the faces. Parallel is off unless you select it;
without it the turns stay free, as before. The other motions stay free:
the insert still slides down the slot, and you can drag it there. To
center a box in a bigger box, add two such constraints at right angles,
one for each width. Both hold the turn about their common direction, and
MitCad counts that turn once, so the Joints folder does not report
conflicting joints. When the two moving faces are planar but not
parallel (with Parallel or without it), when Geometry 2 and the Second
Face lie in one plane, or when a point has no direction to hold
parallel, the panel says so at the field to change.

**Constraint Set** holds components against each other in rows. Each
row takes away only some motions. A row can also have limits and a rest
value. Pick geometry 1 on the component that
moves. Then pick geometry 2 on another component. When the row's type
is Automatic, the type follows the picks:

| Picks | Type |
|---|---|
| Two circles | Insert |
| A circle and a hole's face | Insert (Axis) |
| A cylinder or a sphere on a plane | Tangent |
| Other picks | Align |

You can also select the row's type:

- **Align**: faces flush or facing, points together, or axes
  concentric, with an offset or limits
- **Angle**
- **Center**: between two faces, also a width between two faces on each
  side, held parallel or not (see "Centering between two faces" above)
- **Tangent**
- **Insert**: a pin into a hole. Lock Rotation keeps its turn.
- **Insert (Axis)**: the depth stays free.

Add Constraint adds rows and does not close the panel. MitCad solves
the rows together with the joints. The set is one timeline feature.
Its rows are under it in the Joints folder.

**A Move after a constraint.** A constraint places the components where
it is in the timeline. A Move of a component, or a captured position,
later in the timeline is not followed by it: the Move keeps its effect,
and the other component stays where it is. When the Move takes a
component off a constraint, the constraint shows a warning in the
timeline and in the Joints folder, for example `row 1 (align) no longer
holds: Move2, later in the timeline, moves a component it constrains,
and a constraint does not follow the moves after it`. Point at the
message to see the moved component in the view. A Move along a
direction the constraint leaves free, a Move of the sub-assembly that
holds both components, and a copy of a component keep the constraint
healthy. To keep the constraint, drag the Move above it in the
timeline, so that the constraint places the components after it, or
edit the Move. The drag of a component in the view is not a Move: it
keeps its joints and constraints (see [Dragging
components](#dragging-components)).

**Animate in the panels.** The Joint and Constraint Set panels
have Animate. Thus you can watch a mechanism move while you make it,
before OK. Select the motion: a free motion of the joint's type, or a
row's offset or angle. Play plays it back and forth in the preview,
through its limits. Without limits, a turn goes once round, a slide
25 mm either way and an angle from 0 to 180 degrees. You can orbit, pan
and zoom the view while it plays. Esc, Play again or a change of an
input stops it. The panel then shows its preview again. Animate changes
nothing in the joint or the constraint. In Joint, each motion is a button
with a picture (a straight arrow for a slide, an arc for a turn), and its
tooltip names it. A Revolute or Slider joint has one motion, so Animate
shows only Play, whose tooltip says what it plays. Constraint Set lists
its rows' motions in a drop-down. Joint's and As-Built Joint's **Type**
and **Slide Along** are buttons with pictures too, the chosen one pressed.

**Type, Slide Along and Animate as drop-down lists.** If the pictures are
hard to tell apart, click the settings button (a gear) in the title row of
the Joint panel. Preferences opens at **Use drop-down lists for command
options** (on the Design page). Select it, then click OK. Type, Slide Along
and Animate are then lists of names: Rigid, Revolute, Slider and so on.
A joint with one motion still shows only Play in Animate.
The open panel changes at once and keeps its values. The setting applies to
every command panel and stays until you change it.

**Limits in the preview.** In the Joint, As-Built Joint and Constraint
Set panels, the preview shows the moving component at the limit you are
editing. Click in a motion's **Minimum**, **Maximum** or **Rest Value**,
then type a value or step it with the arrows or the wheel. The component
moves to that value as you change it. When the field loses the keyboard,
the component goes back to where the panel holds it: its rest value, the
position it keeps, or where it starts. This is only a preview. OK keeps
the limits and the rest value, but does not move the joint to the limit
you edited. A value the joint cannot have moves nothing; the panel says what is
wrong. A minimum greater than the maximum is such a value, and so is a
rest value outside the limits. When Play is running and you click in
one of these fields, Play stops.

**What a joint connects.** Select a joint: its row in a Joints folder,
or its cell in the timeline. The view then highlights what its two sides
are built on, where the components are. The faces, edges, vertices,
sketch geometry, planes, axes, points or joint origins of side A are
orange. Those of side B are green. Each side's frame shows as a small
triad: x red, y green, z in the side's color. The two components that
the joint joins show in a faint tint.

A side whose frame is given directly shows its frame only. That is a
frame override that moves or turns the side. A side that lies on a fixed
plane, axis or point also shows its frame only. A Build component's mount
frame shows the frame and the component. The selection card names the joint,
its kind and each side, for example "Joint1: revolute, a = Pin:1, face …
of Body2, b = Plate:1, face … of Body1". An as-built joint shows its two
components and its motion origin. A constraint set shows each row's
references. With the pointer over a joint's row, the view previews the
same highlight in lighter colors. When you select something else, the
highlight is replaced. When you clear the selection, the highlight is
cleared.

**Joints in the view.** A joint's row and an as-built joint's row have
an eye, and so does each Joints folder. Turn a joint's eye on and its
frames stay drawn in the view as small triads: x red, y green, z in the
side's color. They show through the parts, where the parts meet. Turn
the Joints folder's eye on and every joint in it is drawn. Turn it off
and none of them is. To hide one joint that the folder's eye shows,
click that joint's eye: the folder's eye goes off and the other joints
keep theirs. The eyes are off at first, so a design looks as before
until you turn one on. The design keeps them when you save it, and each
click is one step that Undo takes back. A drawn joint hides with its
component, and with Isolate, as the other items do.

With the pointer on a drawn joint in the view, its row in the Browser is
marked as a row under the pointer is. Click the drawn joint to select
it: its row is selected and the view highlights what it connects.
Constraint sets, rigid groups and motion links have no eye: they have no
frame of their own to draw. A joint origin keeps its own light bulb.

**Drive Joint** (Assemble) moves a joint's free motion to a value.
Select the joint and the motion, then type the Angle or Distance, or
drag the ring or the arrow on the joint. A motion with limits stops at
them. Drag the ring past a limit and the components stay at the limit,
and the field shows the limit, without an error. Drag back and they
move back at once. A motion with one limit stops only at that end, and
a motion without limits turns or slides freely. A value that you type
past a limit is still an error.

**Joint names by type.** A new joint is named Joint1, Joint2 and so on.
Check **Name new joints after their type** in Preferences › Assembly to
name it after its Type instead: Revolute1, Revolute2, Rigid1, PinSlot1.
Each type counts on its own. Check **Rename a joint when its type
changes** under it too, and when you change a joint's Type in its panel
the name follows: Revolute1 becomes Rigid1, or Rigid2 when Rigid1 is
taken. The rename is part of the edit, so one Undo takes back both. A
name you gave the joint yourself, such as Hinge, never changes, and a
joint that BUILD placed keeps its name after the parts it joins. The
second check box is available only while the first is checked. Both are
off by default; existing designs keep their names.

### Dragging components

A component that its joints and constraints leave free to move can be
dragged in the view with the left mouse button. The joints and
constraints hold while the component moves. The drag is one undo step.

The point where you grabbed the component follows the pointer wherever the
joints allow it, from any view angle. On a planar joint it stays under the
pointer on the plane it slides in. On a slider it goes to the place on its
line nearest the pointer. On a hinge it turns to the angle nearest the
pointer. Limits and contact sets still stop it.
Over such a body, the status bar says what a drag would move, for
example "Drag to move Pin:1 (Joint1: rz)". The pointer stays the one you
pick with: a click selects the highlighted edge, face or point. The move
cursor shows once you drag the component, until you release it or press
Esc.

**Return on Release.** A drag leaves a joint's motion where you drop
it. To make a motion spring back instead, like a spring-loaded plunger,
check its **Rest** in the Joint panel, set the **Rest Value**, and check
**Return on Release**. The motion then follows the drag within its
limits, and goes back to its rest value when you release the mouse
button. A position that Drive Joint or an earlier drag gave the motion
is taken away by the next drag that moves it. A drag that is canceled
puts everything back where it was before the drag, with or without the
option.

A drag on a body that cannot be dragged moves nothing. The status bar
says why. The reasons are:

- The component is grounded, or it is in a rigid group with a grounded
  component
- Its joints hold it fixed (a rigid joint)
- The body is one of several bodies of a component without joints.
  Create Components from Bodies makes a component of each body of a
  component.
- A pattern places the component, or it is part of a linked design
- Joints hold it and its Assembly Pose is off, so it shows where it is
  built
- The body belongs to the root component
- A command is open
- The window's Mode does not let it move that way (see
  [Mode: Play, Joints and Full](#mode-play-joints-and-full))

In a read-only window a drag keeps nothing: the Mode is Play, and a
component that joints hold is shown moved along its joints until the
design is shown again.

A drag starts where the components are shown. If a joint or an
alignment does not hold there, for example because a later alignment
pulled a component off an earlier slider, the components would jump at
the first move. The drag then moves nothing, and the status bar names
the joints and alignments that do not hold together. Edit or suppress
one of them to drag again. When you release the mouse button, the
components stay where the drag showed them. If the timeline would put
them elsewhere, the drag is not kept, and the message names what does
not hold. This includes components inside a flexible subassembly: a
component there that only an alignment holds goes back where it is
placed when the timeline is recomputed, so dragging it is not kept
either.

In a design with components, a drag that starts on a body drags the
component, or the status bar says why it does not. Thus a window
selection starts from empty space, or with Shift held.

**Several components at once.** Select components (Ctrl+click their rows
in the Browser, or pick them in the view), then drag a body of one of
them. All of them move together by the same distance, as poses (see
Assembly Pose below): nothing is added to the timeline. The status bar
names them, for example "Drag to pose Plate:1 and Cover:1 together". Esc
while you drag puts them all back. If joints or constraints hold one of
them, or it is grounded, a pattern places it or it is part of a linked
design, the drag moves nothing and the status bar names that component
and says why. To keep the new places in the design, use Move/Copy.

**A warning after a drag.** With *Tools › Preferences › Assembly ›
Warn after dragging a component* checked (off by default), every drag in
the view that moved components shows a warning in the message band (in
the Docked layout, the status line): how far the component moved from
where it was when the drag started, for example "Pin:1 moved 42.5 mm
from where it was", or for several "Plate:1 and Cover:1 moved 42.5 mm
from where they were". A turn on a hinge is said in degrees. The
message has a button that puts the components back exactly where they
were before the drag:

- **Undo** after a drag along joints takes that drag's undo step back.
  The button goes away once anything else changes the design after the
  drag (another edit, an undo or a pose).
- **Reset Pose** after a pose of components that were not posed before
  the drag shows them where they are built again, as **Reset Pose** in
  the Browser does.
- **Put Back** after a pose when a dragged component was already posed:
  that one goes back to its earlier pose, and one that was not posed
  shows where it is built again.

Reset Pose and Put Back go away once one of the posed components moves
again. You can undo a drag without this warning too: see
[Assembly Pose](#assembly-pose).

No warning comes after Move/Copy or its handles, Pose Component…, Drive
Joint, Animate Joint or a motion study, nor after a drag that is
canceled with Esc, that moves nothing (it is refused, or released where
it started), that springs back with Return on Release, or that only
shows components moved in Play. Grounded components do not drag.

### Mode: Play, Joints and Full

Each window has a **Mode** that says how its components move. Choose it
with the **Mode** button at the end of the Assemble group, on the Solid
and the Assembly tab:

| Mode | What it allows |
|---|---|
| **Play** | Drag components to try them out. The window keeps no change: a drag of a jointed component shows it moved along its joints, and a drag of a free one poses it. Commands that would change the design are not offered. |
| **Joints** | Changes are kept, but components move only along their joints, assembly constraints and rigid groups. Move/Copy of a component that is already placed, Capture Position, posing and a drag of a component that nothing holds are refused, and the message says why. |
| **Full** | Components move freely: Move/Copy, drags and poses, as without a Mode. A change that would move a component off an assembly constraint that holds now asks first (below). |

**Moving a component off an assembly constraint.** An assembly constraint
places its components where it is in the timeline; a later Move/Copy,
Capture Position or a parameter a Move uses can still move them off it.
Before such a change is kept, MitCad asks once, in a question that names
each constraint set, its row number and type and the component it would
move. **Cancel** (the default, also Esc or closing the question) keeps
nothing: the components, the constraints and Undo stay as they were, and
an open command panel stays open. **Continue** keeps the change as one
step that Undo takes back; the constraint then shows its warning in the
timeline. Nothing is asked for a move along a direction the constraint
leaves free, for moving both constrained components together, for a
copy, a pose, or a constraint that no longer held before the change. The
Joints and Play Modes and a design policy's Movement setting refuse such
moves first; the question never gets past them.

While the Mode is Play or Joints, the project indicator in the top bar
says it, for example "Mode: Joints". **Cycle Mode** goes on to the next
Mode the window allows; it has no shortcut by default, and Tools ›
Keyboard Shortcuts can give it one.

A Mode the window does not allow is grayed out, and its tooltip says why:

- A read-only window allows only Play. When you start editing, the window
  goes back to the Mode chosen before.
- A design policy can limit the movement (see
  [Design policy](#design-policy)): **Along joints only** leaves out
  Full, **Posed only** leaves out Joints and Full. When the policy allows
  more again, the window goes back to the Mode chosen before.

A new window starts with the highest Mode that it allows: Full for a
design you can edit, unless its policy limits it.

In Play, what a drag showed stays only until the design is shown again:
**Reset Pose** in the Browser, a change of the Mode, a recompute or an
undo puts the components back where they are built. A joint with Return
on Release springs back when you release the mouse button, as in the
other Modes.

### Assembly Pose

Move a component out of the way for a while, to see and pick the faces
and planes it hides, or to place it roughly before you add a Joint or a
Constraint. A pose is not part of the design: it adds nothing to the
timeline, and the design is not saved with it. When you open the design
again, every component is where it is built.

**Undo** (Ctrl+Z) and **Redo** take the drags that posed components back
and make them again, one drag at a time, in the order you made them in
among your edits of the design. Every drag since you opened the design
can be undone, and a drag of several components is undone at once. This
works in a read-only window and in the Mode Play too. A drag you cancel,
or release where it started, leaves nothing to undo. A new drag clears
the drags you could redo, but not an undone edit of the design; a new edit
clears both. Reset Pose, Pose Component… and the Assembly Pose entry are
not undone. A component you change with them, join or ground stays as it
is when you undo its earlier drags. In a sketch, in an open command and in a
drawing, Undo works on what you do there.

Each placed component's row in the Browser has an **Assembly Pose**
entry in its context menu's **Pose** submenu, with **Pose Component…**
and **Reset Pose** when they apply:

- A component that no joint, constraint or rigid group holds has its
  Assembly Pose off. It shows where it is built. Drag it in the view to
  pose it: it follows the pointer, stays where you release it, and its
  Assembly Pose turns on. This way you can pull components you inserted
  out of a pile at the origin, without Move/Copy. Esc while you drag puts
  it back. A drag on a body of a subassembly that no joint holds moves the
  whole subassembly. Inside the active component each component moves on
  its own: the components you insert into the Component1 of a new design
  drag one by one. To move Component1 with all of them, activate the root
  component first. With several such components selected, a drag on one
  of them poses all of them together.
- **Pose Component…** opens the Move/Copy panel with its arrows and
  rings for the component, to move or turn it exactly. OK poses it where
  the preview shows it, without a Move in the timeline. The command is
  also in the Assemble group.
- **Reset Pose** puts a posed component back where it is built.
- A component that joints or constraints hold has its Assembly Pose on.
  It shows where they place it, and a drag moves it along its joints as
  before. Turn its Assembly Pose off to see it where it is built; it does
  not drag then.

When you add a Joint or a Constraint to a component, its Assembly Pose
turns on. The joint places the component from its pose: a slide or a turn
that the joint leaves free stays where the pose put it, and the joint's
limits hold. After that, drag the component along its joint as any other.

A marker left of the eye shows a component whose Assembly Pose is not
the default: the move arrows while you can pose a component, and the
as-built mark while a joined component shows where it is built. Click
the arrows to turn the Assembly Pose off and show the component as built.
Its pose is kept: choose **Assembly Pose** in the **Pose** submenu to show
the pose again, or **Reset Pose** to clear it. Click the as-built mark to
turn the Assembly Pose on.

A pose moves a component without changing its shape. A hole or a cut
made through it from another component stays where it is on the part
and travels with it, and a cut you make while a component is posed lands
where it lands with the component where it is built. The same goes for
everything else built from a posed component, such as sketch lines
projected from it, a pattern of it or an envelope. Reset Pose and
exports give the same shapes. Joints and constraints still start from
the pose.

A grounded component and a component of a linked design are not posed.
To keep a component where it is, use Move/Copy or a joint: a pose is for
the session only.

Posing works in a read-only window too, as it changes nothing in the
design: the Browser offers the Assembly Pose entries there, and Pose
Component… is in the Assemble group. When the window's Mode is Joints,
components are not posed; choose Play or Full under Mode to pose them
(see [Mode: Play, Joints and Full](#mode-play-joints-and-full)).

### Flexible subassemblies

A subassembly is a component with components in it, such as a hinge
with its arm, or a gantry with a carriage and two joiners. Where it is
placed, it is rigid: its parts stay as the subassembly places them, and
a joint of the assembly moves the whole subassembly. When joints of the
assembly on two parts of a rigid placement work against each other, for
example rigid joints that hold two copies of a component in it to
different places, the message names the parts and the placement as
rigid and points to **Flexible** on its row.

Make one placement **Flexible** to let its parts move in the assembly.
Right-click its row in the Browser and select **Flexible**. The entry is
there when the component has components in it or joints of its own.
Select it again to make the placement rigid. A linked design that has
components can be flexible too: it keeps its components and joints,
read only (see "A linked design with components" under
[Components](#components)).

A new linked placement starts **Flexible** when its design can move: you
insert a design with components through **Insert Component** or **From
an Open Design…** with **Linked**, and at least one of its joints has
travel, such as a hinge that turns or a slider that slides within its
limits. You can then drag its parts and **Animate** its joints at once,
for that placement alone; the design file does not change. A design whose
joints are all rigid, held (limits with no travel, or joining parts
that are grounded or in one rigid group) or suppressed in the chosen
configuration row, and a design without joints, comes in rigid, as does
a copy. A placement nested in the design keeps the state the design gave
it; a flexible one counts as movement. To keep a new placement rigid,
select **Flexible** on its row; that choice stays when you save, reopen
the design or update the link. Undoing the insert removes the placement
with its Flexible state.

A component from a component library comes in rigid, also when it can
move. To turn the **Butt hinge** of MitCad's component library, select **Flexible**
on its row, then drag a leaf or drive its joint: it goes from folded to
flat.

In a flexible placement:

- Drag a part inside it in the view. The part moves along the
  subassembly's own joints, for example the arm turns on its hinge.
- A joint of the assembly can join a part inside it. The part then moves
  along the subassembly's joints so that both joints hold.
- A part that the subassembly's own joints, rigid groups and grounding
  do not place is free: a joint of the assembly places that part alone.
  For example, each joiner of a gantry with no joints of its own can be
  joined rigidly to its own rail carriage; the joiners move, the
  gantry's carriage stays. Parts in a rigid group of the subassembly
  move together. A **Rigid Group** of the assembly can join free parts
  inside one flexible placement too: pick them with the assembly active,
  and they move as one in that placement alone; its other placements do
  not change. A group can also hold a free part to a component of the
  assembly, or to a free part of another flexible placement: pick each
  where it is, and the group keeps them where they are to each other
  while joints move either one. A **Move** of either one takes the other
  along too: move the component of the assembly and the free part
  follows in that placement alone; move the placement, or the free part
  with a Move in the subassembly's timeline, and the component follows.
  Carriages on rails in such a group move together as in any rigid
  group. A free part with no joint of the assembly on it stays
  where the subassembly places it, and moves only through joints: drag
  it along a joint of the assembly. The degrees of freedom of the
  assembly list the free parts, so that loose parts show; tie them with
  a rigid group or joints where they belong together. When the joint of
  the assembly on a free part goes with what it is joined to (you delete
  that component, or the feature the joint is on with its dependents),
  the part stays where the joint left it, as a component of the
  assembly does. A Move in the subassembly's timeline that moves a free
  part moves it from there too: edit the Move and the part follows;
  suppress or delete it and the part goes back to where it was before
  the Move.
- Motion links and contact sets of the assembly reach the parts inside
  it.

To assemble the parts of a linked design in your design, for example
to join and animate the components of a design you linked whole, pick
them for a **Joint**, **As-Built Joint**, **Constraint**,
**Constraint Set** or **Rigid Group** with your design's component
active. A linked
design changes only in its own file, so MitCad never offers to make the
feature there. While its placement is rigid, MitCad asks whether to
make it **Flexible**: select **Make … Flexible**, and the feature stays
in the active component and places the parts for that placement alone.
Making it Flexible is a step of its own, which stays when you cancel the
command. The linked file does not change. Once the placement is
Flexible, nothing is asked. Components inside a part move with that
part. If you leave the placement rigid, the feature's message says that
both sides move as one and points to **Flexible** on its row.

When the linked design itself holds the parts together, Flexible does
not free them: for example its own rigid group or rigid joint joins
them, or both are grounded in it. In these
cases the question says why and offers **Edit in Place**, which edits
the linked design inside this one. **Pose Component** does not pose a
part of a linked design; its message names the placement to make
Flexible beside **Edit in Place**.

Placements made flexible in a design saved by MitCad 0.63.0 or earlier
keep their positions: there, a joint of the assembly on a part the
subassembly's joints do not place still moves the whole placement. Make
the placement rigid and flexible again to free its parts.

Each flexible placement keeps its own values of the subassembly's
joints. Other placements of the same component stay as they are, unless
they are flexible too. The component itself does not change. The
Browser's tooltip of a flexible placement says "flexible".

To see a joint of the subassembly move in one flexible placement,
right-click the placement's row in the Browser and select **Animate**
with the joint's name. The joint goes through its range there; the other
placements stay as they are.

Flexible placements can be inside each other: a flexible hinge in a
frame, and the frame flexible in the assembly. The hinge's arm then
moves in that frame's placement alone. Copies of a flexible placement
are flexible too, with the same joint values. A sketch or a
construction plane on a part inside a flexible placement follows the
part where the placement has it.

### Properties

Components, their occurrences and bodies carry typed properties in
named sets. Examples are `Identity / Mark = W-12` and
`Pset_WallCommon / FireRating = EI60`.

**Property Sets…** shows the properties in a window. Find it in
these places:

- The browser's menu of a body or a component
- The view's menu of a picked body or face
- The command search, for the selection

The window's title names what you opened it for, for example *Property
Sets of Bracket:1*. The window keeps showing it when you select something
else; choose **Property Sets…** on another object to show that one.

The window has one section per level: the body's own properties, the
occurrence's and the component's. The component's properties are the
definition that every occurrence shares. An occurrence shows its
component's values as *inherited*. A value set on the occurrence
overrides the component's value for that occurrence only. You can fold
each set.

Each value has a type and a source. The types are text, integer,
number, length, area, volume, mass, angle, yes/no and date. A design
can also have its own types. Types… defines an own type with a name,
a base type, its permitted values, a unit and a description. An
example is FireRating with the values EI30, EI60 and EI90.

The source says where the value came from: you, an import (`rvt`,
`ifc`, `ipt`, `f3d`), a library component, a linked design (`linked`)
or the design (`computed`).

To change a value in place, double-click it or press F2. MitCad reads
lengths and other quantities in the design's units, unless you type a
unit (`1.2 m`, `500 g`). For a value of an own type with permitted
values, or a yes/no value, select the value from a list. If you change
an imported value, MitCad keeps the value that the source gave. The
source column then says *edited*, and the tooltip shows the original.

Add… adds a property to one of the levels. Remove, the Delete key
(Backspace on macOS) and Remove in the row's right-click menu remove the
selected property. **Type…** in the same menu gives a property another
type; its value has to fit the type. Type a value as in the table, and a
date as `YYYY-MM-DD`. Each change is one undo step.

**Several properties at once.** Hold Ctrl (Cmd on macOS) and click to add
a row to the selection or take it out, or hold Shift and click to select
all the rows between two. Then one action reaches every selected
property, as one undo step:

- Remove takes away all the selected properties that are stored on their
  level. The others stay: calculated values, values inherited from the
  component, values from a library and empty rows. A line under the table
  says how many stay and why.
- Double-click the value of one of the selected rows, or press F2, and
  type a value or choose one: every selected property that you can set
  gets it. A unit that you type with the value goes with it. Press Enter
  on the value as it is to give it to the other rows.
- **Decimals…** and **Type…** in the right-click menu set the decimals or
  the type of all the selected properties that can have them.

If one of the properties cannot take the value or the type, none of them
changes, and the line under the table names the property and the reason.
The thousands separator needs no selection: the check box at the top of
the window applies to every value of the design.

**Decimals and the thousands separator.** At the top of Property Sets,
**Decimals** (Automatic or 0 to 6) sets how many decimals the masses,
areas and volumes have, stored or calculated, and every stored number,
length, angle and text whose own Decimals is Automatic (see below). It
is the design's setting, the same as Decimals in Physical Properties: a
change in one window shows in the other, in title blocks and in Bills of
Materials. **Thousands
separator** groups the digits of values of 1000 and more by three: with
3 decimals a mass of 1234.5 kg reads 1,234.500 kg, and 1.234,500 kg in
a drawing that uses a decimal comma. It is off until you turn it on.

A number or a quantity (number, length, area, volume, mass, angle, and
your own types based on them) can also have decimals of its own: choose
them under Decimals in Add…, or right-click the property's row and
choose **Decimals…**. They win over the design's Decimals for that
property, wherever its value is shown: a length of 12.46 mm with 1
decimal shows 12.5 mm in Property Sets, in the Bill of Materials of the
Build tab, in a drawing's Bill of Materials and where another value
refers to it with `{Key}`. **Automatic** takes them away again: the
property then follows the design's Decimals, and the choice says what
that gives, such as *Automatic (3)*. With the design's Decimals 3, a
length of 359.629258 mm on Automatic shows 359.629 mm; with 1 decimal of
its own, 359.6 mm. While the design's Decimals is Automatic too, the
value shows as many decimals as it has. Calculated volumes, areas and
masses take the design's Decimals; a calculated length or thickness
keeps its automatic text.

A text can have decimals too, in Add… or with **Decimals…**. They are
the decimals of every length, angle, area, volume or number that
`{param:Name}` fills into it (see *Values that refer to other values*
below): `Length: {param:total_length1}` with 2 decimals shows
`Length: 359.63 mm`, and with the thousands separator on, a parameter of
12345.6789 mm shows `Length: 12,345.68 mm`. On Automatic it follows the
design's Decimals, as a length does.

A number or a quantity can also be one parameter: type `{param:Name}`
as its value, and nothing else. It shows the parameter's value with the
property's own decimals and the thousands separator, as a number that
you typed would: a Length property `{param:total_length1}` with 3
decimals shows 12,345.679 mm while the parameter is 12345.6789 mm, in
Property Sets, in the Bills of Materials and on a drawing through
`{Key}`. It follows the parameter, and its new name when you rename the
parameter. The parameter has to fit the type: a length for a Length,
an area for an Area, a volume for a Volume, an angle for an Angle and a
number without a unit for a Number. A text parameter, or a length typed
into an Area, is refused with the reason. A Mass takes no parameter,
because parameters have no mass unit.

When you edit a value that is shown rounded or with separators, you edit
the value itself (`1234.5 kg`), and you type a value as before, with a
decimal point or comma and no separators. A parameter's value that
`{param:Name}` fills in is grouped too, in Property Sets, title blocks,
Bills of Materials and drawings' Texts and Notes: 12345.6789 mm reads
12,345.6789 mm. Whole numbers, texts and dates are never grouped. The
CSV of the Bill of Materials has no thousands separators,
so that a spreadsheet reads its numbers as numbers.

A component always has the rows **Part number** and **Description** in
the set `Identity`, empty until you type a value: double-click the value
or press F2, no key or level to choose. Nothing is saved while a row is
empty, and emptying a value removes it again. A Part number or
Description you added under another set shows in its own row instead.
These two rows fill a bill of materials' Part Number and Description
columns. A component's own Part number comes before the number its
library or Build entry gives; the *Library* row keeps showing the
library's number. The occurrence and body levels and the design's root
have no such rows.

The design calculates some values when they are shown: a body's volume,
area, mass and material, a component's volume, area and mass, and a
Build member's length. A component's volume, area and mass are totals:
its own bodies and the bodies of every component inserted in it, at
any depth, copied or linked, hidden ones too. A component placed twice
counts twice. So an assembly's values are the same totals that Physical
Properties shows for the whole design. A total has a mass only when
every body in it has a material. A sheet metal body has its **Thickness**, the
thickness of its Sheet Rules, and so does its component when all its
sheet metal bodies have the same thickness. The design and its bodies
have its **File name**: the name of the design file without its folder
and `.mitcad`, exactly as it is on disk, with its spaces, dots and
symbols (while the design was never saved, the name its window
shows). A linked component, its occurrences and its bodies have the
name of the linked file. A component that is kept in the design has no
File name, because it has no file of its own. The File name follows Save
As, a rename and a move of the file at once. Their source is *Computed*.
A library component's designation, supplier, part number and material
have the source *Library*. These values are never saved in the design
file, so they always follow the design. You cannot change a computed
value. A Bill of Materials can show any of them as a column, such as
`Thickness` or `File name`.

**Values that refer to other values.** A text value can name other
values in braces, as a title block field does:

- `{param:Name}` is the value of the parameter Name, a user parameter
  or a model parameter.
- `{Key}` or `{Set/Key}` is another property of the same component,
  occurrence or body. The computed values count too: `{Mass}`,
  `{Volume}`, `{Area}`, `{Thickness}` and `{File name}`. On an
  assembly, `{Mass}` is the total mass of its components. A property
  that you made yourself with the same name comes first;
  `{Computed/File name}` always names the computed one.

For example, Part number `{File name}` shows the design file's name, and
the new name right after Save As. In a design that you link into an
assembly, the same Part number shows the linked file's name in the
assembly's Bill of Materials.

For example, a property `Weight` with the value `{Mass}` shows the
component's mass, and `Gauge` with `{param:Thickness}` shows the user
parameter that you typed as the thickness in Edit Sheet Rules. The
value is saved as you wrote it. Wherever it is shown, MitCad fills it
in: in Property Sets, in the Bill of Materials of the Build tab and in
its CSV and PDF, in a drawing's Bill of Materials table, in title block
fields and in Find in Design. Masses, areas and volumes take the
Decimals that you chose in Physical Properties, and numbers take the
thousands separator when it is on. A parameter's number takes the
text's decimals: its own, else the design's Decimals; with neither, a
length, angle or number parameter keeps its own text (12345.6789 mm), as
before (see *Decimals and the thousands separator* above). A parameter
in a drawing's Text, Note or title block field that is not a property
keeps its own text as before. When the mass, the parameter or the other
property changes, the value follows it.

Property Sets shows the value filled in. Its tooltip shows the value as
you wrote it, and when you edit it (double-click or F2) you edit it as
written. A name that names nothing stays as written, such as
`{param:Finish}` when the design has no parameter Finish, and the value
shows a warning icon with the reason in its tooltip. A value cannot
refer back to itself: `A` with `{B}` while `B` has `{A}` is refused, and
the message says why. When you rename a parameter, the values that
refer to it follow the new name.

A copied component keeps its values. When you insert a design as a
**Copy** or save a component as a design, the parameters that the
properties name come along. If the design already has another parameter of
the name, the one that comes along gets a free name, such as `Length_1`,
and the copied values name that one. After Paste New, a value that names
a dimension of the component shows the copy's own dimension, so you can
change the copy without changing what the original shows.

The Sheet Rules' thickness is a parameter, not a property: type a user
parameter as the thickness in Edit Sheet Rules, and refer to the same
parameter in a property with `{param:Name}`. One parameter then drives
both the sheet and its documents. Properties never change the model.

**Linked designs.** A component inserted as Linked (Insert Component,
From an Open Design… or from a file) shows the properties of the design
it links: the properties of its root, or of its one component when the
design is a single component. Their source is *linked*. The Part number
and Description fill the Bill of Materials of the assembly and its
drawings. A value that refers to other values comes in filled in, as
the linked design shows it; one that refers to a computed value, such
as `{Mass}`, is filled in from the linked bodies. When you save a
change in the linked design, Update Link, Update All Links or opening
the assembly takes it. A value that you changed on the linked component
stays: the source column says *edited*, and the tooltip shows the
linked design's value. A value that the linked design no longer has
goes, unless you changed it. A component inserted as a copy keeps the
values it was copied with.

**Property forms.** When many components need the same data, such as a
material number, a supplier from a fixed list, a weight and a yes/no
value, define a form once and fill it in for each component. Click
**Property Forms…** in Property Sets:

1. Click **New…**, type a name and add the fields in the order you want
   them. Choose a property the component already has under
   **Property**, or *New property*, and click **Add Field**. For each
   field set its Set and Key, an optional Label, its Editor, the choices
   of a Choice field separated by commas, an optional Default and whether
   it is Required. Click **Save**. The Editor offers the same types as
   Add…: Text, Integer, Number, Length, Area, Volume, Mass, Angle,
   Yes/No, Date, Choice and your own types. A field makes a property of
   its type when the component has none: a Length field takes `359.6 mm`,
   a number in the design's length unit, or `{param:total_length1}` of a
   length parameter, and an Area field refuses a length parameter with
   the reason. A Number field on a property that is already a length
   still writes the length.
2. Choose the form under **Form** and the level under **Apply to**: the
   component, the occurrence or the body. The fields show the values it
   has, a text exactly as stored (leading zeros stay), or else the
   defaults.
3. Change the values and click **Apply**. MitCad checks every field
   first. If a required field is empty, or a number or a choice is not
   valid, nothing is set and the field shows what is wrong. Otherwise
   all the changed values are set together, as one undo step. Cancel
   changes nothing.

A design can have several forms; switch between them under **Form**.
Edit… changes a form and Remove removes it (the values it filled in
stay). **Export…** writes the design's forms to a file and **Import…**
reads such a file, so you can use the same forms in another design.
The values a form sets are ordinary properties: Property Sets shows
them, and a drawing's Bill of Materials table can show them as columns.

**Design Properties.** File › Design Properties… shows the design's
summary and statistics. You do not need to select anything first. The
**Summary** tab has the Component name, Title, Subject, Author, Keywords
and Comments of the design. Comments can have several lines. OK saves the
changes as one undo step.

The **Component name** is what assemblies that link the design call it
([Work with a linked design](#components)). It is the name of the design's
top row in the Browser, so Rename there changes it too. While it is empty,
assemblies use the file's name, which the empty field shows. The Title is
separate: neither changes the other. When the name follows a formula, the
field is read-only; change it with Rename.

MitCad keeps the rest of the summary as the root component's
property set `Summary`, so Property Sets… of the root shows it too. An
`.ipt` or `.iam` file's summary comes into the same set. Drawing title
blocks show the summary's title, author and comments where the sheet
and the component give none. The description of Save with Description
belongs to a version, not to the summary.

The **Statistics** tab shows when the design was created and last
saved, the user name of the last save and the MitCad version that made
it. Save writes them into the design file when the file changes. A
design saved by an earlier MitCad shows *unknown* for Created.

The same tab shows how long you have had the design open and how long
you have worked on it, for this session and in total:

- **Open time** runs from when you open or create the design until you
  close it.
- **Active time** runs while you work: commands, edits, selections, view
  changes, key presses and clicks in the design's window, its panels and
  its dialogs. Moving the mouse alone does not count, and neither do
  autosave and computations. If you do nothing for 10 minutes, Active
  time stops at the last thing you did and starts again with the next.
  To change the 10 minutes, set **Idle after** on the Files and Saving
  page of Preferences (1 to 120 minutes).

Only the design in the active window or tab gets Active time; the others
get Open time only. The totals are kept in the design file. Save adds the
time since the last save to them when the design has changes to save. If
you close the design without saving, the totals stay as they were.

Design Properties… also opens in a read-only window, while a command
is open and in a sketch: the summary then shows without editing, and
the window has only Close.

**Search by property.** In Find in Design, a search with a comparison
finds by property values instead of names: `FireRating = EI60`,
`Pset_WallCommon/FireRating = EI60`, `Mark != W-12`, `Mass > 10 kg`,
`Name ~ wall` (contains).

**Bill of Materials columns.** The Bill of Materials of the Build tab takes property
keys as columns. Type them in Property columns, separated by commas:
`Mark, FireRating, Mass`. The columns are also in its CSV and PDF.

**Imported properties.** Imports bring the properties that their files
hold:

- An `.rvt` element's identity, instance parameters and type
  parameters go on its bodies. Built-in parameters have their common
  names. Other parameters are named `Parameter <id>`.
- An IFC element's property sets and quantities go on its bodies and
  occurrences. Its type's sets go on the component of the type.
- An `.ipt` or `.iam` file's part number, description fields, author
  and user-defined properties go on the design. The parts of an
  assembly put theirs on their components.
- An `.f3d` dump's part numbers and descriptions go on its components.

In an `.rvt` file, lengths, areas, volumes, angles and masses are
imported as those quantities. MitCad shows them in the design's units.
A wall's width of 200 mm shows as 200 mm, not as the file's 0.656
feet. A number whose kind the file does not tell is marked `internal
units`, as the file keeps it.

### Motion studies and contact sets

A **contact set** names components whose bodies can touch but not pass
through each other while joints move. Make one with Assemble › Contact
Set. Pick two or more components in the browser, or bodies that they
place. These motions stop where two bodies of different components of
a set touch:

- A drag of a component
- Drive Joint
- Animate Joint, which turns back there
- The playback of a motion study

Touch means within 0.01 mm. The motion says so. Drive Joint's panel
says "stopped at contact: Pin (Pin:1) and Wall (Wall:1) in
Contact1". The others say it in the status bar.

While you drag a component, MitCad checks the contact sets in the
background. The view keeps answering, also when bodies with many faces
(gears, say) take long to check. When you let go, MitCad checks only the
way since the last position it showed. If that check takes long, a
progress dialog shows. Cancel there leaves the components where they
were before the drag.

When a joint is driven so and stops, it keeps the value where it
stopped. Bodies that already pass through each other where a motion
starts do not stop it. Thus you can move components apart. In the browser's
**Contact Sets** folder, you can suppress a set, edit it, rename it
and delete it. A suppressed set stops nothing. A design can have
several contact sets.

**Animate Joint** (Assemble) plays a joint's free motion back and forth
through its limits until you stop it. Thus you can look for binding and
clearances from several sides. Without limits, a turn goes once round
and back, and a slide 25 mm either way. It plays the joint selected in
the timeline, else the newest one. You can orbit, pan and zoom the view
while it plays. These stop it:

- Esc
- Animate Joint again
- Another command
- Another selection in the timeline
- A change of the design, Undo too

It changes nothing in the design. At a contact of a contact set, the
motion turns back. Thus you see the stop on every pass. The status bar
says where, once.

A **motion study** keys joints along a number of steps. Start one with
Inspect › Motion Study, or with Play on a study in the browser's
**Motion Studies** folder. For each joint and each free motion, the
study holds values at steps, in the joint's units. A cylindrical
joint's slide and turn are two motions. Between two keys the value
goes evenly. Before the first key and after the last key, the value
stays.

The study's panel has:

- The step slider (Alt+S gives it the keyboard: the arrow keys move one
  step, Page Up and Page Down ten, Home and End to the first and last)
- The keys of each joint motion, with the value at the current step.
  A joint motion has one row, which lists all its keys as step: value,
  in the order of their steps.
- Add Key, which keys the selected joint motion at the current step.
  It takes the typed value, else where the joint is in the design.
  A key at a step that has one changes its value. Playback pauses
  first, so the key goes to the step that the panel shows. The panel
  says how many keys the motion has now, or why the key could not be
  added. Selecting a row selects its joint motion for Add Key.
- The Joint box (Alt+J), which chooses the joint motion that Add Key
  keys. It lists the joints of the design. For each flexible occurrence
  it also lists the joints that move inside it, such as
  `Rod stroke tz in Cylinder:1`. Such a key moves the joint in that
  occurrence only, as Drive Joint does in a flexible occurrence. Its row
  names the occurrence (`Rod stroke in Cylinder:1`), and Remove Key
  removes its key only. This is how you key the joints of an inserted
  design, which is read only: make its occurrence Flexible, then key its
  joints in it. Their limits hold during playback.
- Remove Key
- Play and Pause
- Loop
- The speed

Playback moves the components through the joints, as Drive Joint
does. Constraints and other joints follow. Playback stops at a contact
of a contact set. It changes nothing in the design until **Keep
Position**. Keep Position drives the keyed joints to the shown step,
as one undo step. Studies and contact sets are saved in the design.
To find where bodies collide or come too close over a study's steps or a
joint's range, use Inspect › **Interference** with **Check** set to
**Motion** ([Check a motion](modify-features.md#check-a-motion)).
To save a study's motion as a video or as PNG images, use File › **Export
Turntable…** with Animate **Motion Study** ([Turntable
animation](appearances-and-rendering.md#turntable-animation)).

### Motion links

A **motion link** (Assemble › Motion Link) makes one joint's free
motion, the follower, follow another joint's free motion, the driver.
Then the two move together whenever either moves: in Drive Joint, in a
drag, in Animate Joint and in a motion study. A contact of a contact
set stops both.

To make a motion link:

1. Pick the driving joint, in the browser or in the timeline.
2. Pick the following joint.
3. For a joint with more than one free motion, select which motion of
   each joint the link uses.
4. Select the type.

The types are:

- **Gears**: two turning joints. The follower turns the driver gear's
  size divided by its own size as far as the driver, the other way.
  For an **Internal Gear** (a ring gear), the follower turns the same
  way. A size is a radius, or any two numbers in proportion, such as
  tooth counts. A size can also be the radius of a round face, edge or
  circle that you pick beside it. Then the size follows the design.
- **Rack and Pinion**: a turn and a slide, either one can drive. The
  rack travels the pinion's radius per radian.
- **Screw**: a turn and a slide. They are a cylindrical joint's own
  two motions, or a revolute joint and a slider. The slide advances
  the lead per turn.
- **Ratio**: the follower's value is the ratio times the driver's
  value, in mm or radians each.
- **Cam**: the cam turns on a revolute joint, the driver. Its follower
  slides on a slider or swings on a revolute joint. The follower
  stays on the profile, and comes from the side that it is on now.

For a cam, also pick:

1. The cam's profile: a flat face of the cam, or a curve of the
   sketch profile that the cam is made from.
2. The follower's shape: a knife edge, a roller with its radius, or a
   flat face for a sliding follower.
3. The follower's tip: the knife's point or the roller's center. A
   swinging follower must have a tip.

**Reverse** turns the follower the other way. **Keep Where They Are**
adds the offset that leaves both joints where they are. It is on by
default, except for a cam. If it is off, the offset is the follower's
value when the driver is at zero. A cam's follower moves to touch the
cam.

Once linked, either joint can be driven. A cam link can be driven only
by the cam. The motions linked to the driven joint let go of their own
positions. The links are in the component's **Motion Links** folder in
the browser and on the timeline. Edit, suppress or delete them there.

A new link is named MotionLink1, MotionLink2 and so on. With **Name new
motion links after their type** checked in Preferences › Assembly, it is
named after its Type instead: Gears1, RackPinion1, Screw1, Ratio1, Cam1.
With **Rename a motion link when its type changes** checked too, a
changed Type renames it in the same edit (Gears1 becomes Ratio1). A
name you gave stays.

### Positions

A **Position** is a saved state of an assembly: where its joints are, and
the values of parameters that you choose. A sketch can project another
component's edges, faces and vertices as a Position has them. Thus the
features of a chassis can follow a moving assembly at several points of
its motion at once: holes for a carriage at the two ends of its travel,
or clearances for a mechanism with five axes in each state you need. You
keep one assembly. MitCad makes no copy of a component for a Position.

To capture a Position:

1. Drive the joints to the state that you need, with Drive Joint, a drag,
   a motion study or the parameters that drive them.
2. Click **Capture Position** (Assemble). Type a **Name**, or leave it
   empty for Position1, Position2 and so on.
3. In **Parameters**, type the names of the parameters that the Position
   keeps, separated by commas. Leave it empty to keep the configuration's
   options. Click **OK**.

The Position keeps the value of each joint's free motion, except for these:

- A motion that a motion link couples to another motion. It follows that
  motion.
- A motion that an expression of other parameters drives. It follows
  those parameters. Keep the parameters in the Position.

In a flexible component (a subassembly whose joints move in its parent),
the Position also keeps where each of its joints is in that occurrence. A
subassembly placed several times can have its joints in a different place
in each occurrence, and the Position keeps each one. Show Position moves
the joints of each occurrence back there. If you make the occurrence rigid
again, the Position cannot be shown, and its projections show a warning
until you capture it again.

To project in a Position:

1. Edit a sketch of the chassis and click **Project** (or **Intersect**).
2. Pick the edges, faces or vertices of the moving component.
3. In **Position**, select the Position. **As Shown** projects the
   geometry where the design has it now, as before.
4. Click **OK**.

To see projected geometry in another Position, or as the design is now:

1. In the sketch, select the projected curves or points.
2. Click **Projection Position** (Modify, or right-click the geometry).
3. In **Position**, select the Position, or **As Shown** for the design as
   it is now. Click **OK**.

The projected geometry stays where the Position puts the source, also when
you move the joints, show another Position or play a motion study. Make
holes and other features from it as from any projected geometry. Project
the same edge in another Position for each place that you need.

The projections stay linked. When you change a dimension of the moving
component that the Position does not keep, such as the carriage's hole
diameter, the projection in each Position changes with it. A parameter
that the Position keeps has the Position's value there.

- **Show Position** (Assemble) moves the joints to a Position's values and
  sets its parameters, as one step to undo. Projections in Positions do
  not move.
- The browser lists the saved Positions in the **Positions** folder.
  Double-click a Position to show it. Right-click it for **Show**,
  **Capture Again** (where the joints are now), **Rename** and **Delete**.
  Right-click the folder for **Capture Position**.
- To capture a Position again where the joints are now, select it in
  Capture Position's **Position** and click **OK**. Its projections move
  there. Type a **Name** to rename it. A renamed Position keeps its
  projections.
- When you delete a Position, its projections stay where they are. If a
  Position cannot be used for another reason, its projections stay where
  the sketch kept them last (when you last edited the sketch, or captured
  or picked the Position), as other projected geometry that cannot follow
  its source does. The sketch shows a warning that says why: the Position was deleted,
  a joint or a parameter that it sets is gone or cannot take its value,
  or the component that the geometry comes from is gone.
- A design saves its Positions. When you open it again, the projections
  are where they were.

### Exploded views

An **exploded view** shows an assembly taken apart, for assembly
instructions, a picture or a drawing. It moves components apart in
steps and draws trail lines back to where they belong. It never changes
the design: the components stay where their joints and placements put
them, and the view is kept with the design.

Open **Assemble › Explode…**. The Explode panel opens beside the window:

1. Click **Auto Explode**. MitCad makes `Explode1` with a step for each
   component. Each moves out from the middle of the assembly by its own
   size times **Factor**: along the slide of a slider or cylindrical
   joint where it has one, else along the main direction (X, Y or Z) from
   the middle to the component. The outer components go first, the inner
   ones last. When the view already has steps, MitCad asks first:
   **Replace** puts the new steps in their place, **Add after Existing**
   keeps them and puts the new ones after them, and **Cancel** changes
   nothing.
2. Click **Add Step** for a step of your own. Pick the components in the
   browser or in the view. Drag the arrow to move them along
   **Direction**, or the ring to turn them about **Axis**, or type
   **Distance** and **Angle**. A direction or an axis is X, Y or Z of
   the assembly, or **Picked Geometry**: an edge, an axis, a face or a
   plane. A step keeps the picked geometry itself, so when you edit the
   design and the edge or face turns, the step moves along it where it
   is now. **Trail Lines** draws thin dashed lines back to where the step
   found the components; **Time** is the step's seconds in the
   animation. Click **OK**.
3. Edit a step with a double-click, move it with **Up** and **Down**, or
   remove it. Each step starts where the earlier ones left the
   components: a component moved in two steps ends at the sum of both.
   Distances and angles may be expressions of parameters (`2 * gap`).
   When you rename a parameter, the steps use the new name, and a
   parameter that a step uses cannot be deleted.
   When a component becomes a link or loses its history with **Flatten**, a
   step that moved one of its parts moves that part's body as before. So
   does a step that moved bodies you move into another component: what that
   component already had stays where the view showed it. The list then
   names the body with the component it is in.
   A step's **Note** is shown on its page in [assembly
   instructions](outputs.md#assembly-instructions).
4. **Play** runs the steps in order, from the design assembled to
   exploded; **Play Back** runs them back. **Previous Step** and **Next
   Step** go a step at a time, and the slider goes to any moment.
5. To save the animation as a video or as PNG images, use File › **Export
   Turntable…** with Animate **Exploded View** ([Turntable
   animation](appearances-and-rendering.md#turntable-animation)).
6. **Create Instructions…** makes a drawing with a page for each step
   ([Assembly instructions](outputs.md#assembly-instructions)).

The **Exploded Views** folder in the browser lists the views of a
component. Double-click a view to show the design exploded, and again
to show it assembled. The row is in bold while it is shown. While it is
shown, you can select components and give them appearances where they
are drawn, and **Measure** measures distances, angles and points
between the components where they are drawn: the view stays exploded
while Measure is open. Other commands work on the design as assembled,
and the design is shown exploded again after them. If you move a
component into another component (**Move to…**), the steps keep moving
it while it stays in the view's component; if you delete a component
that a view moves, or move it out of the view's component, the view no
longer moves it, and MitCad says so. If a step takes its direction or axis
from such a component, the step stays and says that its geometry is gone;
you can still rename the view and change its other steps.

**In drawings.** Choose an exploded view in **Exploded View** of a Base
View, or in the panel of a base view on the sheet. The view draws the
components where the exploded view puts them, with the trail lines as
thin phantom lines. Its projected, section and detail views show the
same. Balloons and bills of materials work as on an assembled view.

**Step**, under Exploded View, shows one step alone, as the design is put
together: 1 is the exploded view's last step, which is put in place first.
The view shows what is in place before the step in light shades with thin
lines, and what the step adds in its colors with wide lines, with arrows to
where it goes. What comes later is not shown. **All Steps** shows the whole
exploded view again. The view keeps its step when you add, move or remove
others.
