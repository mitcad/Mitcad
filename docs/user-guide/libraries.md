This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Libraries

This page is about libraries of components and, at its end, about the
[Symbol Library](#symbol-library) of 2D symbols.

Libraries give you standard components and the designs that other people
share. Component libraries are git repositories.
MitCad fetches them, when you ask or, for the sources that you choose,
when MitCad starts. Libraries from `https://` addresses need no git
program. This
chapter describes the component libraries, the component picker that shows
their components, and the Community library of MitCad Cloud.

### Component libraries

Fasteners and other standard components come from component libraries. A
component library is a git repository of designs. Each design has a
table of its sizes.

**Tools › Libraries** has four groups:

- **Insert from Library…** finds, gets and places a component: of the
  libraries you have, of the Community library of MitCad Cloud, or of
  your favorites.
- **Components in This Design…** shows the library components of the
  open design; **Publish to Library…** adds the design to a library of
  your own and sends the library to MitCad Cloud. Both are also in the Manage tab's **Libraries** group
  ([The Manage tab](commands-and-shortcuts.md#the-manage-tab)). **Library Manager…** puts your
  own libraries together (also in the Manage tab), and **Submit to
  Community Library…** sends one to the MitCad Cloud Community library
  for review ([The Library Manager](#the-library-manager)).
- **Material Library…**, **Printer Library…** and **Process Library…**
  open the Materials, Printers and Processes managers on My library,
  also with no design open (refer to [Where print items live](appearances-and-rendering.md#where-print-items-live)).
  **Machine Library…** and **Tool Library…** open the CNC Libraries window
  on its Machines and Tools tabs (refer to [Where CNC items live](appearances-and-rendering.md#where-cnc-items-live)).
- **Library Sources…** sets which component libraries MitCad uses, and
  fetches them.

MitCad's component library has these components:

- ISO metric screws and bolts (ISO 4762, ISO 4017, ISO 4014, ISO 10642),
  and set, button head, pan head, countersunk head, shoulder, tapping and
  thumb screws
- Hexagon flange screws (DIN 6921), smooth (M5 to M20) and with a serrated
  underside (M5 to M12). Build › Mount offers both under
  **Screws › Screw**, and the Bill of Materials names the serrated ones
  `serrated`
- Nuts (ISO 4032)
- Washers (ISO 7089)
- Inch hex cap screws (ASME B18.2.1), hex nuts (ASME B18.2.2) and plain
  washers (ASME B18.22.1)
- The slot profiles, connectors and other components of the Build tab

The Gridfinity bins and baseplates are in the Community library (refer to
[Gridfinity bins and baseplates](#gridfinity-bins-and-baseplates)).

The screws, nuts and washers have the sizes M1.6 to M24 (the
countersunk screws M3 to M20).

The inch screws, nuts and washers have the sizes 1/4 to 3/4 in. You choose
a screw by its thread and its length in inches: for example, Size
`1/4-20 UNC` and Length `2 in` give a screw 50.8 mm long. Every size has a
coarse (UNC) and a fine (UNF) thread, and a nut for each thread. A washer
has a narrow and a wide series (Series `Narrow`, `Wide`). The dimensions
are those of the standards in inches, 25.4 mm per inch. Like the metric
ones, these parts have mount frames: with a hole's rim or round face
selected, Insert from Library seats a screw in the hole, its head on the
face, and a nut or a washer on the hole's rim.

Up to its version
1.0.0, this library was the fastener library. Designs made with the
fastener library keep their components.

MitCad fetches libraries from `https://` addresses itself: you do not
have to install git. A library in a folder or at an SSH address
(`ssh://…`, `git@host:…`) needs the installed git program, and so does a
library that asks you to sign in. For components that are already in a
design, nothing has to be fetched.

**Tools › Libraries › Library Sources…** lists the libraries that MitCad
uses. At the start, the list has MitCad's component library. (Earlier
versions also listed a community index; MitCad removes it from the list
once. The Community library of MitCad Cloud takes its place.) In
**Library Sources…** you can:

- Add a library by its URL or by a folder. Another form of the URL of a
  library in the list (for example with `www.` or without `.git`) is the
  same library: MitCad selects its row and does not add it twice.
- Remove a library. Its components leave the pickers and the search;
  designs that use them keep them. Add it again, in any form of its URL,
  and its components and your stars come back once.
- Disable a library
- Select **Fetch** to get a library or its newer versions
- Select **Auto-update** for a library that MitCad must fetch when it
  starts
- Select **Use the installed git program** (an advanced setting, off at
  first) to fetch every library with git: for SSH addresses, or for a
  library that needs a sign-in, which git does with its SSH key or its
  credential helper

**Auto-update** is off at first. When it is on, MitCad fetches the
library in the background when it starts. No dialog opens, and you can
work at once. The status bar shows the new versions, for example
`Libraries updated: mitcad-parts v2.7.0`. If MitCad cannot reach a
library, it writes a short note in the status bar and goes on. The
library browser and the component picker show new versions when they are
open. The components in your designs keep their version. You choose a newer
version yourself.

If MitCad cannot fetch a library, it says why in plain words: the server
cannot be reached (check the network and the address), there is no
repository at that address, the server asks for a sign-in (turn on **Use
the installed git program**), or an SSH address needs the installed git
program. Git projects still need git; libraries from `https://` addresses
do not.

**Auto-update** has an effect only while the library is on. When you
switch the library off, the check box is gray. MitCad keeps its state.
Without **Auto-update**, MitCad fetches a library only when you ask for
it.

**Insert from Library** on the toolbar and **Tools › Libraries › Insert
from Library…** open the **Insert from Library** window. It holds
library components only: the designs that other people published to
MitCad Cloud are in **Insert from Community…**
([MitCad Cloud projects](files-and-projects.md#mitcad-cloud-projects)). The window shows the
components as pictures in the grid of the component picker (refer to
[Component picker](#component-picker)). It has no tabs. Select a group
in the tree on the left (**Favorites**, the components that you starred,
is one of the groups), and select where the components come from in
**Source**, one of the [filters](#component-picker):

- **All**: all of the components below
- **Installed**: the components of the libraries that you have
- **My own**: the components of your own libraries
- **Community**: the components of the Community library of MitCad Cloud,
  while MitCad Cloud is on (refer to [Community library](#community-library)).
  **Community Library…** in the command search opens the window with
  this source.

The window opens where you left it: on the group that it showed and the
component that you selected last time. It opens large, with room for the
pictures. When you change its size, it keeps that size for the next time.

To insert a component:

1. Select a group on the left, or search by name, standard or size
   (`M5x20`, `DIN 912`, `hinge`). The search runs when you pause typing, so
   typing stays quick also with many libraries; Return searches at once.
   You can also search for a supplier's article number.
2. Select the version. The newest version is first.
3. Select **Linked** or **Copy**. A linked component is read-only. A copy
   is editable and has its history.
4. Select **Insert**. **Place Component** opens.
5. In **Place Component**, select the size and the options, for example
   first **Size**, then **Length**. The view shows the component at once.
6. Press **Place** (Enter).

The window does not show sizes or options. If you search for a size or for
an article number that only one size has, or open a link with a size, the
window names that size and **Place Component** starts with it.

MitCad shows the license and the attribution before you insert the component.
The attribution names the library's homepage, or the web address you got
the library from. It never shows a folder on your computer. If a component
has no license, the details say so: its author has not said how it may be
used, so ask before you share a design that contains it.

The main button is **Insert**. While the library of the component, or the
version that you selected, is not on this computer, the same button is
**Download**. It downloads the library, and then you select **Insert**
(refer to [Community library](#community-library)).

**Library Sources…** in the window opens the same window as **Tools ›
Libraries › Library Sources…**.

#### Place Component

**Place Component** opens for every component that you insert from a
library. It shows the sizes and options of the component, the
**Standard** and **Supplier** filters, the designation of the size and its
supplier articles, as far as the component has them.

**A component without mount frames** shows at the origin. Select its size
and options, and press **Place** (Enter): the component goes to the origin
and the panel closes. The message band says `Inserted <name> at the origin:
no mount frame; join it with Joint.` Then join it to the model with
**Joint**. **Cancel** (Esc) inserts nothing.

**A component with mount frames** knows where it mounts. The
screws, nuts, washers and wood fasteners of the MitCad parts library have
one. A screw's frame is on its axis under the head (a countersunk screw's
at the top of its head). A nut's or a washer's frame is on the face that
bears on the part. To place such a component:

1. Select where it goes before **Insert from Library**, or click it in
   **Place Component**: for a screw, nut or washer the rim (the round
   edge) or the round face of a hole; for a component that lies on a
   face, a flat face or a plane, the origin's planes too (they show
   while the command runs). A Gridfinity bin goes on a baseplate's
   cells; on any other flat face or plane it stands on its bottom where
   you clicked. Until you click, the component shows at the origin,
   where Enter drops it in.
2. The component shows there at once: a screw in the hole, its head on
   the face.
3. Press **Place** (Enter). MitCad makes the component and a joint to
   the hole or the face. **Place Component** stays open for the next
   one. **Shift + click** places at once.
4. Press **Close** (Esc) when you are done.

**Several cells at once.** On a baseplate grid, such as a Gridfinity
baseplate or an openGrid board for snaps, you can place many components
in one go. Each click on a free cell adds that cell to the chosen cells,
and the preview shows the component there; a click on a chosen cell
takes it out again. While you move the pointer over the grid, the cells
under it are outlined where the next click would put the component, in
red where it does not fit. To choose a block of cells, press on one cell
and drag to another: the block between them, along the grid's rows and
columns, is shown on the grid while you drag, and when you let go every
free cell of it that the component fits on is added (**Esc** during the
drag chooses nothing). Or press **Fill Free Cells** to choose every free
cell of the grid that the component fits on (**Clear Cells** starts
again). Before your first click, the preview follows the pointer from
cell to cell, also across the holes and gaps of the grid, and stays where
it was when the pointer leaves the grid. The
panel lists the chosen cells, counted from 1, and tells you before you
press **Place** when chosen cells overlap one another (a component larger
than one cell, or turned with **Rotate**) or cover a cell that is taken.
**Place** then makes all of them in one step, which one **Undo** takes
back, and the panel stays open with no cells chosen. **Shift + click**
still places a single component at once, and one click followed by
**Place** places one, as before.

**Mount Frame** chooses the frame when the component has several,
**Rotate** turns the component about the frame, **Offset** leaves a gap
and **Flip** takes the other end of the hole. **Automatic**, the first
choice, takes the frame that fits what you click, as described next, or
places the component beside a wall board as described below.

**The end that fits.** A component with several ends, such as a fitting
with a press end and a threaded end, goes in by the end that fits the place
you click:

1. an end whose thread fits the thread there;
2. an end that fits there by its diameter, such as a press end on a pipe;
3. the first end of the right kind.

You do not have to hit the hole itself. A click on the outer edge or the
outside of a collar counts for its hole too, and a click on a pipe's end
for its outside, its thread and its bore. The view highlights the place the
component goes to. The component moves there when you click, not while you
move the pointer. The panel says which end it took and why, for example `By its frame End B, into a hole:
its thread fits G 1` or `By its frame End A, onto a shaft: its diameter
fits`.

To go in by another end, choose it in **Mount Frame**. It then stays,
whatever you click, until you choose **Automatic** again.

**Retaining rings and keys.** A ring or a key that is made for a
standard's groove goes into a groove made with **Shaft Groove** when you
click any face of the groove. It takes its size from the groove, and
follows it when the shaft changes
([Shaft grooves](more-features.md#shaft-grooves)).

**A pin in a hole.** A pin, an axle or a screw goes straight into the
hole of a component that is already in the design, for example a pin
into a clevis. Insert the pin and click the rim of the hole in **Place
Component**. The pin's axis goes on the hole's axis and the pin starts
at the hole's face. When the component with the hole has a mount frame
there, the pin goes on that frame, and the panel shows `In its hole`
with the frame's name in words, such as *End A* for `end_a`. **Offset** moves the pin along the axis and
**Flip** turns it over. The pin follows when you move the component with
the hole or choose another size of it.

**The size follows the hole.** When you click a hole, pins, screws and
threaded pipe ends take the size that the hole asks for, and the panel's
size field shows it. The other options, such as the length and the
material, stay as you chose them. The panel also says what chose the size:
`Size by the hole's thread: M8` or `Size by the hole's diameter: 8`.

- **Pins and axles** take the largest size that goes into the hole with at
  most 0.5 mm to spare.
- **Bolts and screws** take the size of the hole's thread, its pitch
  included. A plain hole is followed further: when there is a thread right
  behind it, in the same body or the next one, the screw takes the size of
  that thread, for example M6 through a 9 mm hole into an M6 nut. When there
  is no thread, the screw is the largest one that goes through.
- **Threaded pipe ends** take the size of the hole's thread. In a hole
  without a thread they take the size whose thread the hole is drilled or
  bored for. A socket, an elbow or a cap that goes onto a pipe takes its
  size from the pipe's end in the same way. An adapter from a thread to a
  press end also takes the pipe of the same nominal size (DN), for example
  the 28 mm pipe with a 1 inch thread. A pipe size that you chose stays.
- **Press ends** and other ends without a thread that go onto a pipe or a
  shaft take the smallest size that goes on, with at most 0.5 mm to spare.
  The panel then shows `Size by the round end's diameter: 22`. The size of
  the component's other end stays as it is.

Click another hole and the size follows. To keep a size, choose it in the
panel: it then stays, whatever hole you click. A size that came with the
component from **Insert from Library**, from a link, the search or the
size's picture, stays too. To let the hole choose again, open **Mount
Frame** and choose the frame with **By Diameter** after its name.

When no size fits the hole, the size stays as it is and the panel says why,
for example `No size of Pin fits the hole, which is 7 mm in diameter.` You
can still place the component. With **By Diameter** chosen, place it after
you have chosen a size or another hole. The size is chosen when you place
the component: if you change the hole's size later, change the component's
size too. Wood screws, nails, rivet nuts, nuts and washers keep the size
that you choose.

**Threaded components.** A component whose mount frame is a threaded end,
such as a pipe plug, goes into a threaded socket until its shoulder stands
at the socket's rim, or as far out as the component's own default says. It
does the same in a hole of any body, tapped or plain, and a socket goes the
same way onto a pipe's end. When a component has a threaded end and another
end, **Automatic** takes the threaded one for a thread, whichever of them
comes first. A thread that is only a shape, with no thread feature, is not
known as a thread: its diameter counts. The
panel tells you when the two threads do not fit. To leave the joint more or
less open afterwards, edit the joint and set its **Gap**: see [Joints and
constraints](components-and-assemblies.md#joints-and-constraints).

**Wall boards edge to edge.** Boards with a grid of cells, such as
openGrid boards, join edge to edge. Insert the next board and click the
side face of an edge of a board that is already in place. When both
boards have a grid of the same pitch and the clicked edge has an edge
frame, the new board goes beside the first: turned as the first, its
front flush with the first board's front (also between a thin and a
thick board), and its first cell along the edge on the cell that you
clicked. Before you click, the edge under the pointer shows its cells as
zones, and the board follows the pointer from cell to cell; the click
fixes the cell, and another click on the same edge moves it to the cell
clicked. The edge is highlighted, also when the origins are hidden, and
the panel shows the edge and the cell, such as `edge BottomEdge, cell 3
of 3`. **Place** joins
the boards rigidly, so a board on the right edge moves with it when the
first board gets more columns. Choose a frame in **Mount Frame**, or
turn or flip the board, to place it as on any other face instead.

**Origins of library components.** A component that you insert from a
library comes with its origin and mount frames hidden, so that the view
does not fill up with them; placing by them and **Joint** still work.
Check **Show Origins** in **Place Component** to show them, or later
choose **In the View › Show Origins** (or **Hide Origins**) on the
component's row in
the browser. The eye of a mount frame's row shows them too. In the 3D
view, select a mount frame and press **V** to hide that one, or use
**Hide** in its context menu to hide it or all the origins of its
component. The setting is the component's own and is saved with the
design, also in a project. A library component for which the design has
no such setting has its origins hidden, also one that comes with a design
that you link. It stays as it is when you change the component's size or other
options, also when a change makes a new component for only one
occurrence, and a library part that you put in the component's place with
**Replace Component…** takes it. It is not **View › Show › Origins**,
which shows or hides the origins of the whole design. In a design that
you saved in a project with an earlier version of MitCad, the origins of
library components can be hidden although you had shown them: show them
again once.

**Systems.** Grids of the same pitch can be made for different snaps.
A grid frame's **System** in **Joint Origin** names its system (such as
`openGrid Lite`), and a foot frame's **Systems** names the grid systems
that it fits. **Place Component** then refuses a snap made for another
system and says why: `This component is made for another grid system
than the grid it is placed on.` A grid or a foot without a
system fits as before. The **System** list of the component picker
shows these systems too: choose `openGrid Lite` to see the Lite boards,
the Lite snaps and everything else made for openGrid Lite.

The sizes and options of a component with mount frames are under the
placing fields: its form, or its option choosers. Change an option and the component in the view follows at once,
also before you have clicked a place: its shape, its mount frame and the
cells of a grid that it covers. In a narrow card a field whose label and
value do not both fit on one line has its label above it. The
place that you clicked stays. **Place** places the component with the
options shown, and the next one starts with them too.
A component that stands on a grid of cells, such as a bin on a
baseplate or a snap on a wall board, goes on the cells under the click.
While the pointer is over a baseplate or a board, its cells are drawn:
the cells the component would cover are outlined, taken cells are
crossed out, and when the component does not fit there (the cells are
taken, it is too large, or it is made for another system) the outline is
red and the panel says why before you click. The component follows the
pointer from cell to cell, and the click fixes it. You point at the cell
itself: a click through a hole, on a side face or on a part already
standing there takes the cell that you see. The panel counts the cells
from 1, for example `cells 3–4 of row 1`. A grid inside a case or a
drawer can have a ceiling: in **Joint Origin**, a grid's **Free Height**
is the room above its cells, up to the lid or the drawer above. Like
the pitch and the cells, it can be a parameter or an expression of the
design's parameters, such as `height_units * 7 mm`: the ceiling then
follows the parameter when you change it. Place
Component then refuses a component that reaches higher, and says why:
`Bin 2x1x9 is 63 mm tall; Case:1's grid has room for 42 mm`. The
component's height comes from its own size, in the size or options that
you insert it in. When its size gives a wrong height, for example a
handle that folds down, give its foot frame a **Height**.

Enter without a pick drops the component in at the origin. Then join it to
the model with **Joint**.

#### Standards and suppliers

One component can have the sizes of several standards. For example, the
hexagon socket head cap screw has the lengths of ISO 4762 and of DIN 912,
and some lengths that a supplier sells outside every standard. Each size
names its standards. When a library gives them, two filters show above
**Size**:

- **Standard** (Alt+D): **All**, or one standard. **Size** and
  **Length** then list only the sizes of that standard.
- **Supplier** (Alt+E): **All**, or one supplier. **Size** and
  **Length** then list only the sizes that the supplier sells.

The bearings, shafts, supports, guides, gears, belts and pulleys of MitCad's
library are drawn from the standards' dimensions, or from dimensions their
makers publish. Critical dimensions are best checked against the data of the
part you buy. The article numbers of the supplier Motedis are with their
sizes: choose **Motedis** in **Supplier** to see the components it sells.

The filters change no component and are not saved in the design. They
are in **Place Component**, **Components in This Design**, **Edit Options…**
and the Build tab's component picker. The **Supplier** filter of **Insert
from Library** shows only the components that the supplier sells, and
**Place Component** starts with the same supplier.

A component that is cut to length, such as a slot profile, a rail, a
shaft, a steel tube or a timber board of the parts library, has its
length **L** as an option in
**Place Component**, from its shortest to its longest. **Stock
length** above it lists the lengths the supplier sells: choosing one
sets the length, and it shows **Custom** for any other length. The
component is inserted at that length, and **Derived Component** (a
double-click on its feature in the timeline) changes the length later.
In the Build tab, the length comes from the member as before.

The name of the component follows the standard: with **DIN 912**, the
M6 x 10 screw is `DIN 912 M6x10`. With **All**, it gets its first
standard (`ISO 4762 M6x10`). A size of no standard is
`M6x6 (non-standard)`. The component keeps the name, also in the parts
list.

The metric screws, nuts and washers of MitCad's library have more
options:

- **Size** also lists the fine pitch sizes, named as you order them:
  `M8x1` after `M8`. The socket head cap screw then has the standard
  ISO 12474 (`ISO 12474 M8x1x20`), the hexagon head screw ISO 8676 and
  the nut ISO 8673.
- **Material**: the material, strength class and surface that the
  component is sold in, for example **Steel 8.8, zinc plated**,
  **Steel 12.9, plain** or **Stainless steel A2-70**. Each component
  lists only its own materials. The shape stays the same. The material
  sets:
  - The mass and the strength of the component. **Steel 12.9** has a
    yield strength of 1100 MPa and a tensile strength of 1220 MPa. A nut,
    a washer, a set screw or a tapping screw has no strength values,
    because its class is not a strength of the material. **Stainless steel
    18-8** has only a tensile strength of 482 MPa: it is weaker than
    **Stainless steel A2-70** (700 MPa).
  - The look in the view. Plain steel is black.
  - The name in the bill of materials: `ISO 4762 M6x20, 8.8 zinc plated`.
    The usual material of the component adds nothing to the name
    (`ISO 4762 M6x20` is steel 12.9).
  - The supplier articles. They are those of the chosen material only.
- **Drive**, for the pan head screw and the countersunk head screw:
  **Phillips**, **Slotted** or **Torx**. Each drive is a standard of its
  own, so the name follows it: `ISO 7045 M5x12`, `ISO 1580 M5x12` or
  `ISO 14583 M5x12` for the pan head, and `ISO 7046-1 M5x12`,
  `ISO 2009 M5x12` or `ISO 14581 M5x12` for the countersunk head.

The inch screws, nuts and washers have the option **Material** too:
**Steel Grade 5, zinc plated**, **Steel Grade 8, zinc yellow-chromate
plated** and **Stainless steel 18-8**. A Grade 5 screw has a yield strength
of 634 MPa and a tensile strength of 827 MPa, a Grade 8 screw 896 and
1034 MPa. Grade 5 adds nothing to the name.

Some sizes have a DIN standard in their name, for example `M5 DIN 85`.
The head of that DIN standard is different from the head of the ISO
standard.

For a bolt with a plain shank between the head and the thread, use
**Hexagon head bolt, partial thread** (ISO 4014, and ISO 8765 in the fine
pitch sizes). The hexagon head screw of ISO 4017 has its thread up to the
head.

The set screws go into a hole as a screw does. Click the rim of a
tapped hole, for example a Pulley's set screw hole, and the set screw
sits in the hole, flush with its entry.

Under the size, **Place Component** shows the designation of the
size. When the suppliers sell the size, **Place Component**,
**Components in This Design** and **Edit Options…** show a button
**Supplier Articles (n)…** (Alt+A), where n is the number of articles.
It opens a table with one line per article: the supplier (a link to its
site), the part number, the material, the finish, the date the article
was checked and the product page, as far as the library gives them.
Columns that no article fills are not shown.

- Click a column heading to sort by that column.
- **Copy as TSV** (Alt+T) copies the selected lines, or all lines, as
  tab-separated text that a spreadsheet takes.
- **Copy Part Number** (Alt+P) copies the part number of the current
  line. Ctrl+C copies the selected cells; one cell is copied alone.
- **Open Link** (Alt+L), a double click or Return on a link opens the
  supplier's site or the product page in the browser.

When the **Supplier** filter names a supplier, that supplier's articles
come first in the table. The bills of materials have the articles in the column
**Supplier part numbers** (also in CSV and PDF), for example
`Würth 0084 6 10 (8.8 zinc-plated)`.

The grid has its own **Supplier** filter (Alt+R) in **Filters**. It
hides the components that the supplier sells in no size. MitCad
remembers it. Its **Units** and **Standards** filters show metric or inch
components, and those of your region's standards
([Component picker](#component-picker)).

#### Your region and shops

Choose where you buy in **Tools › Preferences › Suppliers** (on macOS
**MitCad › Settings… › Suppliers**):

- **Region** (Alt+R): the country whose shops the part numbers link to.
  **None** makes no links. Until you choose, MitCad takes your system's
  country when it knows a shop there. MitCad knows Würth's shops in
  Australia, Austria, Denmark, Finland, Greece, Hungary, India, Ireland,
  Italy, Latvia, the Netherlands, New Zealand, Poland, Portugal, South
  Africa, Switzerland, Turkey, the United Arab Emirates and the United
  Kingdom, and McMaster-Carr's in the United States.
- **Shops you buy from** (Alt+S): the shops of that region, each with a
  check box.

The **Supplier** filters of the grid and of the size choosers then start
with the shops you checked instead of **All**; several shops are one
entry, **Your shops (…)**. Choose another supplier, or **All**, whenever
you like; MitCad remembers that until you change your shops. In
**Edit Options…** the filter starts with your shops only when they sell
the component's size, so a default never changes a component.

In the **Supplier Articles** table, a part number in the link color
opens the product in the region's shop (a double click, Return or
**Open Link**). The bills of materials get a column **Product Pages** with
the links of each part's articles, also in CSV and PDF; a double click on
it opens one (a menu when there are several). A supplier with no shop in
your region gets no links. In the United States, MitCad's library has
McMaster-Carr's articles for some of the common sizes of the socket head,
hexagon head and countersunk screws, the nuts and the washers, metric and
inch. A size without an article can still be sold there: the library lists
only the part numbers that were read on the supplier's pages. The libraries
keep only the part numbers:
MitCad makes the links from its own list of shops. A shop does not always
sell every article: the link then opens the shop's page that says so.

To order the parts of a design from one of the shops, use **Order List…**
in the Bill of Materials
([Ordering from a design](build-tab.md#ordering-from-a-design)).

#### My part numbers

Do you buy from a supplier that the libraries do not know? Keep that
supplier's part numbers in a list of your own. **Tools › Preferences ›
Suppliers** has the group **My Part Numbers** for it. The list belongs to
you, not to a design: every design uses it, and a design that you send to
someone does not carry it.

Fill the list from a CSV file, which any spreadsheet saves. The first line
names the columns, in any order:

```csv
Designation;Supplier;Part Number;Material;Pieces in Pack;Product Page
ISO 4762 M6x20;Screw Shop;0061 6 20;8.8;200;https://shop.example/0061-6-20
ISO 4762 M6x20, A2;Screw Shop;0062 6 20;A2;100;
ISO 4032 M6;Screw Shop;0317 6;;;
```

- **Designation** is the name of the size, exactly as the bill of
  materials shows it. The heading can also be **Component**: save a bill
  of materials as CSV, fill in **Supplier** and **Part Number**, and import
  that file.
- **Material**, **Pieces in Pack** and **Product Page** are optional. A
  product page is an https address.
- Commas, semicolons and tabs all work as the separator.
- Make the **Part Number** column a text column in the spreadsheet.
  Otherwise the spreadsheet can remove the zeros at the start of a number.

To import the list:

1. Fetch the libraries whose components you use (**Library Sources…**).
2. In **My Part Numbers**, click **Import…** and choose the file.
3. MitCad shows how many rows are new, changed, the same and not matched.
   It lists each row that it leaves out, with the reason. For example, no
   library has a size with that designation. MitCad does not guess from a
   name that is nearly the same.
4. Click **Import** to save the new and changed numbers.

You can import the same file again after you change it: rows that are the
same change nothing. **Export…** saves the whole list as a CSV file that
**Import…** reads. **Remove** removes all numbers of the supplier you
select; MitCad asks first.

Your suppliers are then in the **Supplier** filters, and you can check
them in **Shops you buy from**, whatever your region is. Your numbers are in
**Supplier Articles** and in the bill of materials' **Supplier Part
Numbers**, before the library's and marked as yours:
`Screw Shop 0061 6 20 (8.8, my number)`. A number with a product page links
to it.

#### Threads of library components

The screws, nuts and other threaded components of a library have their
threads as data. The view shows such a thread as rings, as it shows a
thread of your own that is not modeled. Drawings, the bill of materials and
**Interference** know its size. This keeps a design with many screws light.

To cut the grooves into the bodies, for example for a 3D print or a
picture:

- Select **Modeled Threads** in **Place Component** before you press
  **Place**. It is off at first. It shows only for a component that has a
  thread. The preview shows the grooves as soon as MitCad has made them.
- For a component that is in the design, select **Edit Options…** in its
  context menu, then **Modeled threads** and **OK**. This is one undo
  step. You can turn it off in the same way.

The choice belongs to the component in your design, not to the library. It
stays when you select another size or a newer version of the library. The
same size can be in one design with and without modeled threads: the bill
of materials counts both as the same part.

A thread gets the size, class, length and chamfers that the component gives
it. If MitCad cannot model a thread in a size, that thread stays as rings.
A warning below **Modeled Threads** tells you before you place the
component, and again when you select another size. You can place the
component all the same. A message then says it too. When you insert a **Copy**, the choice sets
*Modeled* in the copy's own thread features and holes. You can change them
later as your own.

Some components have the grooves in their shape already, for example a
trapezoidal nut from a supplier's file. They have no **Modeled threads**.

#### Components with options

Some components are configurable: they have **options** (for example
**Color** and **Length**) and **rules** that limit the combinations
(refer to [Configurations](configurations.md#configurations)). For such a
component, **Place Component** shows a chooser per option instead of
the size, in the options' order:

- A list of values is a drop-down list. It shows only the values that
  the rules allow with the options before it.
- A length or another number is a field. You can type any value between
  its smallest and largest allowed value, in its steps.

When you change an option, the options after it keep their values if the
rules allow them. Otherwise MitCad adjusts them to the nearest allowed
value, and a note under the choosers names the rule. For example, with
the rule *Black is short*, the choice **Black** adjusts **Length** from
1200 mm to 1000 mm, and the field then allows at most 1000 mm. A
combination that a rule forbids is not taken, and the note says why.

The component is inserted with the values that you chose. If the values
are the same as a named row of the component (for example **Standard**),
the component gets that row's designation and part number.

A component that allows only its listed rows (**Only these rows** in its
Configurations window) has only those combinations. You select it by its
sizes as before.

**Edit Options** changes the options of an inserted component later.
Click the gear after the component's name in the browser (it shows when
the pointer is over the row and on the selected row), or choose **Edit
Options…** in its context menu. The options open in a panel, as a
command's do, and the view shows each change at once: the component's
shape, where it stands and its mount frames. The options belong to the
component, so all its occurrences change. For each option you can:

- Select a value in its chooser.
- Type an expression of the design's parameters in its expression field,
  for example `Shelf_W - 2 * Wall`. The **fx** button opens the Formula
  Editor. The option then follows the parameters: when you change
  **Shelf_W** in **Edit Parameters**, the component changes too.

Select **OK** to keep the options. This is one undo step. **Cancel**
(Esc) puts the component back as it was.

**Designs with a form.** When a configurable design has a form (its
published parameters, refer to **The design's form** under Parameters),
**Place Component** and **Edit Options…** show that form instead of
the choosers: the **Preset** drop-down (with **Only these rows**, the row
the options choose, under the fields), the sections with their help, and a
control for each field, filtered by the rules. A change is tried on the
form at once (a note says which values the rules adjusted, a refused
change says why). Both show a change in the view at once. **Place
Component** changes the design when you press **Place**, and **Edit
Options** when you select **OK**:

- **Place Component** inserts the component with the values on the
  form. If the design already has a component of the same design and
  version with the same values, MitCad does not make another one: it
  places another occurrence of that component, and the status line says
  so.
- In **Edit Options…**, the **fx** button beside an option binds it to a
  formula of this design's parameters, such as `Shelf_W - 2 * Wall`: type
  the formula in the field, which then has the blue fx look. Click **fx**
  again to choose a value instead.
- When the component has more than one occurrence, **Apply to** chooses
  **All N occurrences** (the component changes) or **Only this
  occurrence**: the occurrence that you opened Edit Options on then uses
  a component with the new values, and the others stay as they are. A
  component that MitCad makes for it gets the properties you typed, such
  as **Part number**. When
  MitCad makes that component from a linked design file, its origins stay
  hidden or shown as they were.
- A field that the design keeps **per occurrence**, such as a label's
  text, changes only the occurrence that you opened Edit Options on. The
  panel names such fields under the form.

Some library components are made of several parts, for example a box and
its lid. **Insert from Library** inserts each part as a component of its
own, such as **Carry case Shell** and **Carry case Lid**. The parts share
their options: **Edit Options…** on one part changes all the parts that
you inserted together. The bill of materials shows each part on its own
row.

To insert only one part, choose it in the **Part** list under
**Version** before you select **Insert**. **All parts** inserts every
part. The list shows only for a component with parts, and only for
**Linked**: a copy always takes the whole design. When the part has
mount frames, you place it by one of its own frames. A copy that you
make with **Paste New** is a plain copy of the part's bodies. It has no
options, and **Edit Options…** on the other parts does not change it.

The Build tab's component picker shows the options of a configurable component
under the grid. Click the tile, then change the options. The component that
you place has these options.

On a new installation, the list of components is empty until you press
**Update**. **Update** fetches all enabled libraries, as **Fetch All** in
**Library Sources…** does, and searches again. It also downloads the newer
versions of the Community libraries that you have (refer to
[Community library](#community-library)). Press **Update**
later to get newer versions to select from. At the end, a report tells you
what was updated, and what was not and why. Components that are already in a
design keep their versions.

A library, or a newer version of it, can need a newer MitCad than yours.
MitCad then uses the newest version of the library that works in your
MitCad, and tells you that a newer version needs a newer MitCad. When no
version works, you see the components of the library and the text
"… needs MitCad … or newer.", and you cannot insert or download them.
**Version** marks such a version **(needs MitCad …)**. **Update** does not
change a version that works to one that does not. To use the newer version,
update MitCad.

Each linked component keeps the library version that you selected for it.
When you open the design, MitCad reads that version, also when the
library has newer versions. Thus the design always rebuilds in the same
way.

**Tools › Libraries › Components in This Design…** (also Manage ›
Libraries) shows the library components of this design with their versions and sizes. To change a component:

1. Select another version or size.
2. Select **Show Changes** to list what changes
   (`M5x16: dk 8.5 mm -> 8.7 mm`).
3. Select **Update**. MitCad applies the change as one undo step.

Joints, sketches and dimensions on the component stay on their faces and
edges, also when the new version or size moves them. If the new version or
size does not have a face, a message tells you which joint or feature used
it. The joint or feature stays, marked as broken, and the components stay
where they are. Edit it and select another face.

If MitCad cannot build the component in the new version or size, the joints on
it do not hold until it builds again, for example in a later version. They are
then on the same faces as before. A joint whose face MitCad cannot find is
marked as broken, and a message names it.

**Check for Newer Versions** first fetches the libraries. If MitCad cannot
check a library, a message names the library and gives the reason. For
example, the server cannot be reached, or the library is from the Community
library and MitCad Cloud is off.

To update many components, select **Choose Newest for All**. It selects the
newest version that your MitCad can use for every linked component, keeps
its configuration row, and lists the changes. If a newer version is in the
Community library and not on this computer, MitCad asks one time for all
such libraries before it gets them. If you select **No**, the components of
those libraries keep their versions. Nothing changes in the design until you
select **Update**, which applies all the changes as one undo step.

The list also names each component that stays as it is, and why:

- It is a copy, which does not follow the library.
- Its library or its version is not on this computer. Select **Get Missing
  Libraries** to get it.
- Its newer version needs a newer MitCad.
- The newest version does not have its configuration row. To update such a
  component, select the version and another row.

Library components carry their standard designation (`ISO 4762 M5x16`). The
**Bill of Materials** tab of **Components in This Design** lists every component with its
quantity, library, version and license. The license is empty for the
components of MitCad's libraries under the MitCad Part Library Licence, as
they ask nothing of your design. It copies the list as CSV. MitCad
records the license, the library, its URL and the version with each component
in the design, also with a copied component.

Some suppliers do not allow their parts to be printed as a service. Their
libraries mark such components **Not for print services**. The details in
**Insert from Library**, the Build tab's pickers and the component's
properties (the row **Print service** in the **Library** set) show it. The
mark goes with the component into the design, also when you open the
design without the library or copy the component. It applies only to the
bodies of that component, wherever it is placed. The rest of the design
stays printable. The mark is for print services only: your own export and
**Send to Slicer** work as before.

A design from another computer can use libraries, or versions of them, that
are not on this computer. Then the design keeps the saved bodies of its
components and says so. **Get Missing Libraries** in **Components in This Design** shows the
libraries and where they come from, then fetches them. It gets a library of
the Community library from MitCad Cloud, at the version the design uses. This
needs a MitCad Cloud account, and MitCad asks you to sign in. The other
libraries are fetched also when you do not sign in. If MitCad cannot get a
library, a message names the library and gives the reason.

MitCad and `mitcad-cli` share one default cache of fetched libraries:

| Platform | Default library cache |
|---|---|
| Windows | `%LOCALAPPDATA%\Mitcad\Mitcad\libraries` |
| macOS | `~/Library/Application Support/Mitcad/Mitcad/libraries` |
| Linux | `$XDG_DATA_HOME/Mitcad/Mitcad/libraries`, or `~/.local/share/Mitcad/Mitcad/libraries` |

Each URL has one clone. The environment variable `MITCAD_LIBRARIES_DIR`
sets a different folder for both, and the CLI's `--libraries` overrides it
for that command. Earlier CLI caches in the data folder's `mitcad/libraries`
remain readable with the default configuration; new fetches use the shared
cache. Explicit cache overrides read only the selected folder.
MitCad makes and
updates the clones (itself for `https://` addresses, with the git program
for folders, SSH addresses and when **Use the installed git program** is
on), and only when you ask with one of these commands:

- **Fetch** in **Library Sources…**
- **Update** in **Insert from Library**
- **Check for Newer Versions**, **Choose Newest for All** and **Get Missing
  Libraries** in **Components in This Design**
- **Download** of a Community library component in **Insert from Library**

An update adds branches and tags. It removes nothing. Git's automatic
garbage collection is off in these clones. Thus the versions that
designs use stay readable.

#### Gridfinity bins and baseplates

Gridfinity is an open storage system: bins stand on a baseplate in a grid
of 42 mm cells, and their heights are units of 7 mm. MitCad publishes its
configurable Gridfinity designs as a library in the Community library of
MitCad Cloud (refer to [Community library](#community-library)), in the
group **Workshop › Gridfinity**. They are not in MitCad's component
library. The designs are:

- **Gridfinity Bin**
- **Gridfinity Baseplate**
- **Gridfinity Drawer Baseplate**: a baseplate that fills a drawer
- **Gridfinity Lidded Bin**: a bin with a hinged lid and a latch, printed in
  one piece

They are configurable library designs: each has options in sections,
rules that keep the options together and rows of ready-made choices. You
choose them as for any component with options (refer to [Components with
options](#components-with-options)). Their dimensions come from the open
project gridfinity-rebuilt-openscad (MIT license).

**A drawer full of bins**

1. In **Insert from Library**, with **Source** set to **All** or
   **Community**, search `Gridfinity` and select **Gridfinity Drawer
   Baseplate**. The first time, MitCad gets its library (refer to
   [Community library](#community-library)). Select **Insert**. In **Place
   Component**, type the inside of the drawer in **Drawer width**,
   **Drawer depth** and **Drawer height**. **Cells across** and **Cells
   deep** show how many cells fit. **Leftover across** and **Leftover
   deep** show what the cells leave: the plate fills it as padding.
   **Padding** puts it on both sides, or the cells at the start or at the
   end. **Highest bin** shows how many height units a bin with a stacking
   lip can have.
2. Place the baseplate: click the drawer's floor and press **Place**,
   or press Enter without a click to put it at the origin. Its **Mount Frame** is
   **base**, the corner of its underside: the plate lies on the face the
   right way up, that corner at the click. It stays free on the face,
   so drag it into place, or join its corner with **Joint** later.
3. Insert **Gridfinity Bin**. In **Place Component**, choose its options,
   or a preset such as **2x1x6 Dividers**, and click a cell of
   the baseplate. The bin seats in the sockets of the cells under the
   click. **Rotate** turns it by quarter turns. A cell that another bin
   stands on is refused, with the bin that stands there.
4. Place more bins in the same way. A bin with other options is another
   component.

For a baseplate of its own size, use **Gridfinity Baseplate** with
**Width** and **Depth** in cells instead.

**The bin's options**

| Section | Option | What it does |
|---|---|---|
| Size | **Width**, **Depth** | The size in cells of 42 mm |
| Size | **Height** | Units of 7 mm, the feet included and the stacking lip not. **Inside height** and **Outside height** show what that gives |
| Base | **Base** | **Feet** seat in a baseplate's sockets. **Flat** gives a flat bottom: then **Baseplate** says that the bin does not fit a baseplate |
| Base | **Holes** | Magnet holes (6.5 x 2.4 mm), screw holes (M3) or both, in each cell's corners |
| Base | **Half grid** | Feet on half cells of 21 mm |
| Base | **Holes in the corners only** | Holes only in the bin's four outer corners |
| Walls | **Stacking lip** | **Standard**, **Flat top** or **None**: the rim another bin stands in |
| Walls | **Lip notches** | A notch at each inner grid line of the lip, so that a smaller bin stacked on top stays on its cells |
| Walls | **Wall thickness**, **Floor thickness**, **Divider thickness** | **By formula**: the wall from the height, the floor thick enough for the holes, the divider 1.2 mm |
| Interior | **Compartments across**, **Compartments deep** | A grid of compartments |
| Interior | **Custom compartments** | Compartments from the design's table **Compartments** instead |
| Interior | **Scoop**, **Label shelf** | A rounded scoop along the front wall, a shelf for a label along the back wall |

**By formula** options follow the other options: a higher bin gets a
thicker wall. Type a value to use your own, for example a wall of 2 mm.
The outside of the bin stays the same. Reset the option to get the
formula back.

Some options do not go together. MitCad then adjusts the other option or
refuses the change, and says why:

- **Half grid** with holes puts them in the corners only.
- A **Flat** base has no half grid.
- **Lip notches** need a stacking lip and more than one cell.
- The holes need a thick enough base: a floor thinner than the holes need
  is refused.
- A label shelf needs room: a bin too low for it is refused.

The bill of materials names each bin by its options, for example
`Gridfinity Bin 2x1x6`.

**A bin with a lid**

**Gridfinity Lidded Bin** has a lid of its own on a hinge at the back, and a
latch at the front that holds it closed. The bin, the hinge and the latch are
printed in one piece, and nothing is put together afterward. It has the size,
base, wall and compartment options of the Gridfinity Bin, and these:

| Section | Option | What it does |
|---|---|---|
| Size | **Height** | Units of 7 mm, the feet and the closed lid included. A closed bin is as high as a Gridfinity Bin of the same height |
| Size | **Room behind, lid open** | Shows how far the open lid reaches behind the bin |
| Size | **Height, lid upright** | Shows the height when it is printed |
| Lid | **Lid top** | **Flat**, or **Stackable**: a rim on the lid that another bin stands in |
| Lid | **Label place** | A flat, slightly sunk place on the lid for a label or for text of your own |
| Lid | **Shown** | **Closed**, **Open** or **For printing**: where the lid stands in the design |
| Lid | **Hinge clearance** | The gap in the hinge. Make it larger if the hinge prints stuck, smaller if it is loose |

To open the lid, push the latch in with your thumb and lift. Leave about 20 mm
free in front of the bin for the thumb. The lid opens past upright and stays
open. With a bin of the same height right behind it, it leans on that bin.
Behind a higher bin it opens only upright: lift the bin out to open it.

To turn the lid in your design, drag it, or use **Drive Joint** on **Lid
turns**. An inserted bin starts **Flexible** for this. If the whole bin moves
when you drag the lid, nothing holds the bin: right-click its row in the
Browser and choose **Ground**. A lid that you turned yourself stays where you
put it, and **Shown** does not move it anymore. To get it back to what
**Shown** says, right-click the bin's row in the Browser and clear
**Flexible**.

**To print it**

1. Set **Shown** to **For printing**. The lid stands upright. It needs no
   supports in this position. If you turned the lid yourself, look that it
   stands upright now.
2. Select the whole component, not its bodies, and send it to the slicer
   (refer to [Sending bodies to a
   slicer](outputs.md#sending-bodies-to-a-slicer)). The bin and the lid go as
   one object. An STL has a file for each body: use 3MF.
3. After the print, push the latch in and turn the lid a few times.

A bin that is shown closed is printed closed. The lid then sticks to the bin,
and MitCad does not warn about it.

A bin lower than 4 units has no room for the latch and is refused. So are
magnets or screws with a flat base, and more compartments deep than the hinge
at the back leaves room for.

**Custom compartments.** To give a bin compartments of different sizes,
insert it as a copy, open **Edit Parameters**, and edit the table
**Compartments** in the **Tables** tab: one row per compartment, **X** and
**Y** its first cell (from 0), **W** and **H** how many cells it takes.
Then switch on **Custom compartments**.

**The baseplate's options.** **Width** and **Depth** in cells, and
**Holes**: **None** gives open sockets 5 mm high; magnets or screws add a
floor under the sockets with the holes in each cell's corners.

#### Pneumatic cylinders

MitCad has configurable designs of the standard pneumatic cylinders,
published as a library in the Community library of MitCad Cloud (refer
to [Community library](#community-library)), in the groups **Pneumatics ›
Cylinders** and **Pneumatics › Cylinder mountings**. They are not in
MitCad's component library. The designs are:

- **ISO 15552 Cylinder**: bores 32 to 125 mm
- **ISO 6432 Cylinder**: round, bores 8 to 25 mm, with the nose nut and the
  rear clevis eye
- **ISO 21287 Compact Cylinder**: bores 20 to 100 mm
- For the ISO 15552 cylinder: **Foot Mounting**, **Flange Mounting** (front
  or rear), **Rear Clevis**, **Rod Clevis** and **Rod Eye**, sized by the
  cylinder's bore

Each cylinder has the options **Bore** and **Stroke** (any length). Its
interface dimensions are the standard's; the rest is a simplified shape.
The bill of materials names it by its options, for example `ISO 15552
cylinder 32x100`.

**The rod moves.** A cylinder's rod is a part of its own on a slider,
from 0 (retracted) to the stroke. An inserted cylinder starts
**Flexible**: drive the slider **Rod stroke** with **Drive Joint**, drag
the rod or animate it; the rod stops at 0 and at the stroke. A new
**Stroke** in **Edit Options** moves the limit.

**The materials.** Every body has a physical material, so that masses and
simulations take aluminum as aluminum and steel as steel: for example an
ISO 15552 cylinder's barrel is aluminum and its rod steel. They are typical
ones; the standards do not fix them. Set another material on a body where
your cylinder differs: it stays when the link is updated, and so does an
appearance you set. The ISO 6432 cylinder's barrel is one body of stainless
steel, also its aluminum ends, so it is heavier than a real one.

**Mounting.** A cylinder's **Mount Frames** are **front** and **rear**
(on the covers' faces; the ISO 6432 cylinder has **front** and the rear
clevis' **clevis**) and **rod**, on the rod end. Place a cylinder on a
face with **Place Component** by its **front** or **rear** frame. Join a
mounting's **cylinder** frame to a cover's frame, and a rod clevis's or
rod eye's **rod** frame to the cylinder's **rod** frame with **Joint**:
the clevis then moves with the rod.

### Component picker

The component picker shows the components of a library as a grid of pictures
(tiles). Each tile shows the name and the main sizes of a component.
**Insert from Library** uses the component picker. The Build commands that
select a component also use it: **Profile**, **Panel**, **Linear Component** and
**Connector**.

The groups are on the left of the grid:

- **Favorites**
- **In this design**: the library components that the open design uses, each
  with the number of times (`×4`). MitCad shows this group while the
  design has library components. A component with several sizes shows each size's
  own count, only on the sizes that the design uses.
- **All components**
- The groups of the libraries, as a tree

MitCad's library has these groups, each with its subgroups:

- **Wood**: timber, boards, sheets, wood fasteners, timber connectors
- **Slot profile**: profiles, connectors, panels, caps, accessories,
  and the nuts and screws made for the slot
- **Motion**
- **General fasteners**: the ISO screws, nuts and washers, and the inch
  ones. **Screws** has a subgroup for each head type: **Socket head**,
  **Hexagon head**, **Countersunk**, **Button head**, **Pan head**,
  **Set screws**, **Shoulder screws**, **Tapping screws** and **Thumb
  screws**
- **Hardware**
- **Workshop**

A click on a group shows the components of its subgroups too. A component can be
in several groups. It is the same component in each group, with one star and
one count. Fold a group with its arrow, or with Left and Right on the
keyboard. The picker remembers the fold. The libraries of others put
their groups beside these groups, or into the same groups by their
names.

Each group shows how many components it has, its subgroups included:
`Wood fasteners (12)`. The number counts only the components that the search
and the filters show. The numbers change as you type a search or change
a filter. While a search or a filter is on, the groups with no components
are not shown, and neither is a group whose subgroups are all empty.
The group that you selected stays, grayed with `(0)`, so that you can
change the search in it. It goes when you select another group.

**Search** (Alt+S) is above the grid. It searches by name, standard, size,
supplier or part number:

- Each word must match, so `torx M5` finds the M5 screws with a Torx drive,
  and `grub screw` the set screws.
- The words can also be of the language that MitCad is in: in Finnish
  `mutteri M8` finds the M8 nuts.
- A size finds the components that have it: `M5`, `M5x20` or `M5 x 20`.
  **Place Component** then starts with that size.
- You can write a standard in any way: `DIN912`, `DIN 912` or `din-912`.
- `hinge` and `hinges` find the same components.
- If no component has a word, MitCad searches for the nearest word that it
  knows, and says so: `Showing results for “screw”`.

The best match comes first: a component of that name, standard or size, then
those with your words in the name, and last those that only mention them.

**Filters** at the end of the search field opens a small panel. The number on
the button is the number of filters in use. The panel has only the filters
that the window needs:

| Filter | Function |
|---|---|
| **Units** | Shows metric components, inch components or all |
| **Standards** | Shows the components of one region's standards |
| **Supplier** | Shows only the components that one supplier sells |
| **System** | Shows the components for one slot system or grid system |
| **Source** | Shows the components from one place (**Insert from Library**) |
| **License** | Shows the components with one license, or with **No license** (**Insert from Library**) |

A change takes effect at once, and the panel stays open. Press Esc to close
it. **Show All** (Alt+H) sets every filter to **All**.

The line under the search shows each filter in use. Click its name to change
the filter, or **×** to take it off. After the filters, the line says how many
components of the group they hide, for example `6 hidden`. **Show All** is
there too. The slider at the end of the line sets the size of the pictures.

If the grid is empty, it says why and gives a button that helps. For example,
`Nothing in Wood. 12 in all components` has a button that shows those 12. If
the filters hide everything, **Show All** is there and not in the line.

**Units** (Alt+N) has **All**, **Metric only** and **Inch only**. Until you
choose, it follows **Default units for new designs** in **Tools › Preferences
› Design**: mm, cm and m show metric components only, in and ft inch
components only. MitCad remembers your choice, and
the default units do not change it any more.

**Standards** (Alt+A) has the regions that the listed components are made
for, and **All**:

| Choice | Shows components to these standards |
|---|---|
| **Europe** | EN, DIN, BS, NF, SFS, SS, UNI |
| **North America** | ASME, ANSI, ASTM, NEMA, AISC, SAE, AWWA, MSS, API |
| **Korea** | KS |
| **Japan** | JIS |
| **China** | GB, JB |
| **India** | IS |
| **All** | Every standard |

Each region also shows the components to the international ISO and IEC
standards. Until you choose, the filter follows the country of your
computer's language and region settings. In a country of none of these
regions it is on **All**. MitCad remembers your choice.

**Units** never hides these components:

- Components whose library does not say if they are metric or inch
- Components with sizes of both
- Pipes and fittings, because pipe sizes in inches such as G 1/2 are
  common in metric countries too

**Standards** never hides these components:

- Components to an ISO or IEC standard
- Components with no known standard, such as those of a supplier's own design

Neither filter hides the components in **Favorites** and **In this design**, or
the components already in your designs. A link from a web page also shows its
component, whatever its units and standards are. While MitCad reads the
Community library, it may not know yet how many of a group's components the
filters show. The group then has `(…)` in place of its number.

Some sizes have a name in several standards. With **Standards** on **North
America**, **Korea**, **Japan**, **China** or **India**, a component that you
place from **Insert from Library** gets the name of that region, if the size has
one. For example, with **Japan** a pin becomes `JIS B 1354` and not `ISO 2338`.
To use another name, choose it in the **Standard** filter of the size. The
components that you placed before keep their names.

The components that you place with the commands of the **Build** tab get their
names in the same way, also the screws and nuts that a connector or a mount
brings. The name is saved in the design: the bill of materials and the cut
list show it, on every computer. Another size of a component keeps the name's standard,
if the size has it. When you change a part to another component, it gets the
name of the region that **Standards** shows then.

Put the mouse pointer on a tile to see a larger picture. The larger
picture shows the supplier, the part number, the library and the
license.

Click the star in the corner of a tile, or press Ctrl+D, to mark a
component. Components with a star come first in every group. All of them
are in **Favorites**. Click the star of a group (Ctrl+Shift+D) to put
the group and its subgroups first. In **Favorites**, the components of that
group and its subgroups come first. A click on a star changes only the
star. The tiles and the groups stay where they are while you look at
that list. Thus you can star several sizes one after the other. The
starred components move to the front the next time MitCad makes the list
again. That occurs when the picker opens, or when the group, the search
or the system changes. Stars belong to you on this computer, not to the
design. Library updates
do not remove stars. If a component is not in the library any more, it is not
in **Favorites** any more. **Search** and the **System** filter also
work in **Favorites**. While you have no stars, **Favorites** tells you
how to star a component.

For a Build command, the picker is a floating window. It opens when you
click the **Component** or **Connector** tile of the command. You can move
the window, resize it or put it on another screen. It keeps its place
and size. At the same time, you can continue to use the view. The picker
shows only the components that the command can use. A component whose library
needs a newer MitCad is shown in gray, with the reason. The picker starts with the system of the
component that you selected last. A click on a tile selects the component, and the
command shows a preview at once. The window closes with the command
unless you **Pin** it. A pinned picker stays open for the next command
that selects components.

### Community library

The Community library of MitCad Cloud holds MitCad's own component
libraries and those that other people share. Curators review each version
before it is public.
While MitCad Cloud is on, **Insert from Library** lists its components
when **Source** is **All** or **Community**, in the same tree of
groups as your installed libraries, with the library's name. Each item
shows its license and the conditions of the license. The licenses are
CC0, CC-BY, CC-BY-SA, MIT, Apache, BSD and CERN-OHL. **License** in
**Filters** shows the items of one license only.

The word under the name of a component, and in its details, tells who made
its library:

- **MitCad**: the library is one of MitCad's own.
- **Community**: somebody else made the library and shares it.

**Verified** after the word means that the component has the verified mark
in MitCad Cloud. In **Source**, **Community** lists the components of all
these libraries, MitCad's own too.

The components come in parts, so in a large library more of them appear
while you look at the first ones. You can select a group, search or
insert a component at any time; MitCad reads the components of the
selected group before the others.
If MitCad Cloud cannot be reached, the components that came stay in the
window. Select **Update** to try again, or **Try Again** in an empty list.

When MitCad Cloud offers you its libraries for subscribers, **Filters**
has the check box **Show Pro and Enterprise libraries**. Select it to add
these libraries to the list and their groups to the tree. Clear it to
take them away, also the libraries that you downloaded. They stay on this
computer, and your designs do not change.

Before you get its library, a Community component shows its picture,
the library's version and its number of sizes. **Version** lists the
versions of the library, the newest first. Selecting a component fetches
nothing. To insert one:

1. Select the component and select **Download**. The tooltip of the button
   tells you what it downloads and its size. Downloading a library needs a
   MitCad Cloud account and counts against your daily download limit. If
   you are not signed in, MitCad asks you to sign in.
2. MitCad downloads the library and shows the progress. Nothing is
   inserted yet. A version that is already on this computer is not
   downloaded again.
3. The library is now one of the libraries that you have. The same
   component stays selected, in the same group, and the button is now
   **Insert**. Select it.
4. Select the size, or set the options, in **Place Component**, and press
   **Place** (refer to [Place Component](#place-component)).

You can also start on the web: a component's page in the Community
library of MitCad Cloud has buttons that insert it linked or as a copy.
Your browser hands the component to MitCad, and **Insert from Library**
opens on it, with the version and **Linked** or **Copy** that you
chose on the page. It names the size that you chose there, and **Place
Component** starts with that size. Without an open design, MitCad starts a new one. MitCad
downloads nothing until you select **Download**, and inserts nothing until
you press **Place**, as above. When the
Community library no longer has the component or its version, MitCad tells
you. These links open while MitCad Cloud is on; **Preferences › Links ›
Open MitCad Cloud links** turns them off.

You can insert its components linked or as copies, as of any library.
MitCad records the license and the source with every component in the
design, and the design keeps the library's version as it keeps the
version of every library component.

The curators of the Community library choose the groups of its components.
The components keep these groups when you have the library, also offline.
When the curators move a group, MitCad shows the components in the new
place the next time that you open **Insert from Library**, or when you
select **Update**. The star of the group moves with it. Your own libraries
and libraries from other sources keep their own groups.

When the curators approve a newer version of a library that you got,
**Version** lists it with the versions you have, marked
**(not downloaded)**, and MitCad selects the newest for a new insert.
Until you download it, the component shows the picture and details from the
Community library, in the list of components and in the details. Select
**Download** to download it as above, then **Insert** to place it. If you
select an older version that you have in **Version**, the button is
**Insert** at once.

**Update** in **Insert from Library** downloads the newest version of every
Community library that you have, when there is a newer one. It does not
download a library that you do not have, and it removes nothing: the older
versions stay on this computer. You see the progress, and you can select
**Cancel**: the versions downloaded before that stay. When you are not
signed in, MitCad asks you once to sign in.

At the end, a report tells you:

- which libraries were updated, and to which version
- which were not, and why: for example, the newer version needs a
  subscription
- which newer versions need a newer MitCad
- when your daily download limit is used up, which libraries are left and
  when you can download again

**Update** also gets the pictures that changed, and the list shows them at
once. Your selection and your place in the list stay. When MitCad cannot get
a picture, for example offline, the list keeps the picture of the version
on this computer.

In **Components in This Design**, **Check for Newer Versions** names a
newer version of a component's Community library in its **Status**; MitCad
gets it only when you select it in **Version** or agree to it after
**Choose Newest for All**, and the component changes to it only with
**Update**.
Components that are already in your designs keep their versions.

Under the details of a Community component you see its votes. Select the
thumb up when the component works as it should, or the thumb down when it
does not. Select the same thumb again to take your vote back. You have
one vote for each component. A vote needs a MitCad Cloud account with a
verified e-mail address, and a new account can vote after some days. You
cannot vote on the components of your own library.

To tell what is wrong with a component, select **Report…**:

1. In **What is wrong**, select the reason. For wrong dimensions, you can
   also give the size, the dimension, and its value in the standard and in
   the component.
2. In **Details**, describe the problem.
3. Without an account, give your e-mail address if you want to know the
   decision. A copyright notice needs your name and e-mail address.
4. Confirm that the report is accurate and complete, then select **Send
   Report**.

A person reads every report. While reports on a component are open, MitCad
shows their number under its votes. Votes and reports work also after you
got the component's library.

Some of MitCad's own libraries are for the subscribers of MitCad Cloud. To
get such a library, or a newer version of it, you need a Pro or an
Enterprise subscription. An Enterprise subscription includes the libraries
for Pro. Without the subscription, MitCad tells you which one the library
needs and gets nothing.

MitCad Cloud decides who sees these libraries in MitCad. When they are
available to you, **Insert from Library** has the check box **Show Pro and
Enterprise libraries**. Select it to list them with the other components.
MitCad remembers your choice. The picture of each of their components has
the badge **Pro** or **Enterprise** in its upper left corner, and the
details tell you what the library needs before you select **Download**.

- A version that is on your computer continues to work after your
  subscription ends, also when you are signed out or offline. You can
  insert its components, change their size and options, and insert them as
  copies. MitCad does not remove it.
- When you clear the check box, the list does not show the libraries on
  your computer that need a subscription. MitCad does not remove them:
  select the check box to see them again, with your stars. The components
  in your designs continue to work, and you can change their size and
  version in **Components in This Design**.
- **Version** shows a newer version as **(needs Pro or Enterprise)**.
  MitCad continues to use the version that you have until you select
  another.
- On a computer that does not have the library, a design shows the
  components as you saved them. To change their size, you must have the
  library on that computer.
- You can use the components in your designs with no conditions, and you
  can share, sell and publish those designs. The one exception is a design
  whose main purpose is to publish or pass on the components. The **Bill of
  Materials** shows no license for these components.

Every item must have a license. A library's components must have one of
these licenses. The table is not legal advice.

| SPDX | What you must know |
|---|---|
| CC0-1.0 | No conditions |
| CC-BY-4.0 | Credit the authors when you share designs that contain it |
| CC-BY-SA-4.0 | Credit the authors. A design that you share with it can need the same license |
| MIT, BSD-2-Clause, BSD-3-Clause | Keep the copyright and license notice |
| Apache-2.0 | Keep the copyright, license and notice files |
| CERN-OHL-P-2.0, -W-2.0, -S-2.0 | Permissive, weakly and strongly reciprocal hardware licenses |
| MitCad Part Library Licence 1.0 | Only in MitCad's own libraries. Use the components in your designs with no conditions. Do not pass on the library, or its components on their own |

**Tools › Libraries › Publish to Library…** (also Manage › Libraries)
adds the open design to a library of your own and sends the library to
the Community library of MitCad Cloud. A curator reviews it there before
it is public.

1. In **Library**, select one of your libraries, or **New library…**.
   For a new library, type its **Library name** and select its
   **License**. MitCad makes the id from the name and shows it under the
   name. MitCad also makes the library's folder, in the Libraries folder
   of your MitCad documents folder: you do not select a folder.
2. In **Component**, type the **Name** (at first, the design's name).
   MitCad makes the component's id from the name and shows it under the
   name. **Group** is the component's place in the tree of groups. Type a
   path of names (`Fasteners/Screws`), or select **Choose…** to select it
   in the tree (refer to [The Library Manager](#the-library-manager)).
   You can also give a standard and tags. Usually, an image of the view
   is the component's preview. Components placed so far away that Fit
   leaves them out are not in it.
3. If you want, type **Notes for the reviewers**.
4. Select **Publish**. MitCad adds the design to the library and sends
   the library to MitCad Cloud. The dialog then says that the version is
   in review, or what the Community library still needs. If you sent this
   library before, MitCad raises its version (for example from 0.1.0 to
   0.1.1) before it sends it.

MitCad sends the library's files and, for each component's page on MitCad
Cloud:

- A **3D view** of the component in its default size, with its appearances.
  Hidden bodies are not in it.
- Its **table of sizes**, if the component has more than one size: the
  options, sizes and dimensions that Insert from Library shows.

MitCad makes the 3D views before it sends the library, and the dialog shows
the progress. You can continue to use the window. To stop, select
**Cancel**: nothing is sent. The next time, MitCad makes only the views of
the components that changed. If MitCad cannot make a component's view, it
sends the library without that view, and the dialog tells you which
component and why.

If MitCad Cloud is off or you are not signed in, **Publish** turns MitCad
Cloud on and asks you to sign in first, as Publish Design to MitCad Cloud
does. If you cancel the sign-in, nothing is sent. To keep the component
in your library without an account, select **Save to Library Only**:
**Publish** sends the library later.

**Library Manager** opens the Library Manager on the library, where you
can change its details and the places of its components.

**Git library (advanced)** is for a library that you keep in a folder
that you select and share with git. It is closed each time the dialog
opens. Open it to select the **Library folder**, then select **Add to
Folder**. A new library in the folder takes the name and license that you
give for New library. **Push** pushes the library to the **Remote** that
you give.

### The Library Manager

**Manage › Libraries › Library Manager…** (also in **Tools ›
Libraries**) puts a library of your own together. With a design open, it
opens on the libraries of the design: the ones that you published the
design to, and those of its components that are yours. With no design
open, it shows all your libraries. **Add Library Folder…** adds a library
folder that you have to the list.

- The **Components** tab shows the library's components with their
  previews. For the selected component, you can change its name,
  description, standard, tags and license, and see the sizes of its
  configuration table.
- **Places** shows where the component is listed in the tree of groups.
  The first place is its home. **Add Place…** opens the group picker,
  **Make Home** makes the selected place the home, and **Remove Place**
  removes it.
- The **Library** tab has the library's name, description, license,
  homepage, version, authors and sources.
- MitCad writes each change to the library's manifest at once and checks
  the library again. **Check** lists what is missing, in words.

The group picker shows one tree: the groups of your libraries and of the
libraries that you have, together with the Community tree of MitCad
Cloud when MitCad Cloud is on. Type in the search field to find a group.
To make a new group, select the group above it and then **New Group…**.
While you type the name, MitCad shows similar groups that exist already;
select **Use Similar Group** when one fits. A new group is a proposal:
MitCad marks it as proposed until the curators approve it. When the
curators move a group, its earlier place still leads to it, and MitCad
does not mark that place as proposed.

#### Submit to Community Library

**Submit to Community Library…** (in the Library Manager and in **Tools ›
Libraries**) sends your library to the Community library of MitCad
Cloud. You send the whole library as a new version, not a single design.
Add designs to the library first with Publish to Library, which can also
send the library at once.

1. The dialog shows which components and connections of slot profiles are
   new, changed or removed since the last approved version, and what the Community library still needs, such as a
   version number or a place for each component. Fill these in the
   Library Manager.
2. If the curators moved groups of the last approved version, the dialog
   offers their groups. Keep **Use the curators' groups** selected, so
   that your library uses them and does not propose those groups again.
3. Write what changed, then select **Send for Review**. Sending needs a
   MitCad Cloud account. MitCad sends each component's 3D view and table of
   sizes too, as Publish to Library does, and **Cancel** stops it.

The version goes to review before it is public. Until a curator approves
it, only you see it. This is different from **Publish Design to MitCad
Cloud**, which makes one design a project of its own and public at once.

The Library Manager shows the state of the version that you sent last:

| State | What it means |
|---|---|
| In review | A curator has not answered yet. Nobody else sees the version |
| Approved | The version is listed in the Community library |
| Not approved | The curator's reason, and the reasons for single components when the curator gave them. Correct the library and send a new version |

The notices tell you the curator's answer.

After approval, **Insert from Library** lists the library's components
with the **Community** source (refer to [Community library](#community-library)).

The format of a library is in [libraries.md](../libraries.md).

### Symbol Library

A *symbol* is 2D geometry that you use many times in sketches and
drawings: a lamp in a circuit diagram, a valve, a mark of your own. It has
a name, a group, search words and a base point, the point that you place
it by. There are three libraries:

| Library | What it is |
|---|---|
| **This Design** | Kept in the design's file. Whoever opens the design has it |
| **My Library** | Kept on this computer, for all your designs |
| **MitCad** | Comes with MitCad: electrical symbols (after IEC 60617) and pneumatic symbols (after ISO 1219). You cannot change it, but you can copy its symbols |

**Make a symbol.** Select the geometry in a sketch, on a drawing's Model
tab or on a sheet, right-click it and choose **Export as Symbol…**. A card
shows the selection:

- **Name**: when the library has a symbol of that name, the card shows its
  group, search words and size, and MitCad asks before it replaces it.
- **Group** (optional): choose one or type a new one. A `/` makes a
  subgroup, such as `Hydraulic/Pumps`.
- **Search Words** (optional): other words to find it by.
- **Base Point**: click the point in the view; it snaps as the drawing
  tools do. Until you click, it is the middle of the selection.
- **Size**: **True Size** is the size you drew it at. **Paper Size** is
  the same size on paper at every scale, as the symbols of a diagram are.
- **Save To**: **This Design** or **My Library**.

Press **OK**. What you drew stays as it is. When you select one placed
block alone, the symbol is that block.

**Place a symbol.** Use **Add Symbol** or the quick search, in a sketch
([Sketch blocks](sketches.md)) or in a drawing
([2D drafting](outputs.md)). The symbols you used last are at the top of
the list.

**Look after your symbols.** **Tools › Libraries › Symbol Library…** shows
the three libraries with their groups and pictures. Select one or more
symbols, then:

- **Edit…** changes the name, the group and the search words. With several
  symbols selected it changes the group of all of them.
- **Delete** deletes them from their library. Undo brings back a symbol of
  This Design, but not one of My Library.
- **Copy to This Design** and **Copy to My Library** copy them. When a
  name is in use, MitCad asks: **Replace**, **Keep Both** or **Skip**.
- **Export Library…** writes the library of the selection as one
  `.mitcad-symbols` file, and **Import Library…** reads such a file.

**Symbols that you placed do not change by themselves.** When you replace,
rename or delete a symbol in a library, your drawings and sketches stay as
they are. To take the new form, right-click a placed symbol and choose
**Update from Library**: every one of it in the drawing, or in the
design's sketches, changes in one step of Undo.

**Another computer.** **Export Settings…** in Preferences takes My
Library's symbols and thread sizes along (refer to
[Preferences](preferences-and-diagnostics.md)).
