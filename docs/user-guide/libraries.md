This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Libraries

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
- **Library Sources…** sets which component libraries MitCad uses, and
  fetches them.

MitCad's component library has these components:

- ISO metric screws (ISO 4762, ISO 4017, ISO 10642)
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
**Source**:

- **All sources**: all of the components below
- **Installed**: the components of the libraries that you have
- **My own**: the components of your own libraries
- **Community**: the components of the Community library of MitCad Cloud,
  while MitCad Cloud is on (refer to [Community library](#community-library)).
  **Community Library…** in the command search opens the window with
  this source.

The window opens where you left it: on the group that it showed and the
component that you selected last time.

To insert a component:

1. Select a group on the left, or search by name, standard or tag
   (`4762`, `washer`). The search runs when you pause typing, so
   typing stays quick also with many libraries; Return searches at once.
2. Select the version. The newest version is first.
3. Select the size: first **Size**, then **Length**.
4. Insert the component **linked** or as a **copy**. A linked component is
   read-only. A copy is editable and has its history.

MitCad shows the license and the attribution before you insert the component.
The attribution names the library's homepage, or the web address you got
the library from. It never shows a folder on your computer.

The main button is **Insert**. When the component is in the Community
library and you do not have its library yet, **Insert** gets the
library first, and you choose the size before you insert it (refer to
[Community library](#community-library)).

**Library Sources…** in the window opens the same window as **Tools ›
Libraries › Library Sources…**.

#### Place Component

Some components know where they mount: they have **mount frames**. The
screws, nuts, washers and wood fasteners of the MitCad parts library have
one. A screw's frame is on its axis under the head (a countersunk screw's
at the top of its head). A nut's or a washer's frame is on the face that
bears on the part. When you insert such a component, **Place Component**
opens instead of the component going to the origin:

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
choice, places the component by its first frame, or beside a wall board
as described below.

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
choose **Show Origins** (or **Hide Origins**) on the component's row in
the browser. The setting is the component's own and is saved with the
design; it is not **View › Show › Origins**, which shows or hides the
origins of the whole design.

**Systems.** Grids of the same pitch can be made for different snaps.
A grid frame's **System** in **Joint Origin** names its system (such as
`openGrid Lite`), and a foot frame's **Systems** names the grid systems
that it fits. **Place Component** then refuses a snap made for another
system and says why: `This component is made for another grid system
than the grid it is placed on.` A grid or a foot without a
system fits as before. The **System** list of the component picker
shows these systems too: choose `openGrid Lite` to see the Lite boards,
the Lite snaps and everything else made for openGrid Lite.

A component with options shows them in **Place Component** too, under
the placing fields: its form (or its option choosers), starting with what
you chose in **Insert from Library**, so you do not have to choose there
first. Change an option and the component in the view follows at once,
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

Enter without a pick drops the component in at the origin. A component
without mount frames always goes to the origin: the message band says
`Inserted <name> at the origin: no mount frame; join it with Joint.`
Then join it to the model with **Joint**.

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

The filters change no component and are not saved in the design. They
are in **Insert from Library**, **Components in This Design**, **Edit Options…**
and the Build tab's component picker.

A component that is cut to length, such as a slot profile, a rail, a
shaft, a steel tube or a timber board of the parts library, has its
length **L** as an option in
**Insert from Library**, from its shortest to its longest. **Stock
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

Under the size, **Insert from Library** shows the designation of the
size. When the suppliers sell the size, **Insert from Library**,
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

The grid has its own **Supplier** filter (Alt+R) beside the search. It
hides the components that the supplier sells in no size. MitCad
remembers it.

#### Your region and shops

Choose where you buy in **Tools › Preferences › Suppliers** (on macOS
**MitCad › Settings… › Suppliers**):

- **Region** (Alt+R): the country whose shops the part numbers link to.
  **None** makes no links. Until you choose, MitCad takes your system's
  country when it knows a shop there.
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
your region gets no links. The libraries keep only the part numbers:
MitCad makes the links from its own list of shops.

#### Components with options

Some components are configurable: they have **options** (for example
**Color** and **Length**) and **rules** that limit the combinations
(refer to [Configurations](configurations.md#configurations)). For such a
component, **Insert from Library** shows a chooser per option instead of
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
**Insert from Library** and **Edit Options…** show that form instead of
the choosers: the **Preset** drop-down (with **Only these rows**, the row
the options choose, under the fields), the sections with their help, and a
control for each field, filtered by the rules. A change is tried on the
form at once (a note says which values the rules adjusted, a refused
change says why). **Insert from Library** changes the design only when
you select **Insert**; **Edit Options** shows a change in the view at
once and keeps it when you select **OK**:

- **Insert from Library** inserts the component with the values on the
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
  a component with the new values, and the others stay as they are.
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
**Update**. **Update** fetches all enabled libraries and searches again.
This is the same as **Fetch All** in **Library Sources…**. Press **Update**
later to get newer versions to select from. Components that are already in a
design keep their versions.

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

**Check for Newer Versions** first fetches the libraries.

Library components carry their standard designation (`ISO 4762 M5x16`). The
**Bill of Materials** tab of **Components in This Design** lists every component with its
quantity, library, version and license. It copies the list as CSV. MitCad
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

A design from another computer can use libraries that are not on this
computer. Then the design keeps the saved bodies of its components and says
so. **Get Missing Libraries** in **Components in This Design** shows the addresses of
the libraries, then fetches them.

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
- **Check for Newer Versions** in **Components in This Design**
- **Insert** of a Community library component in **Insert from Library**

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

They are configurable library designs: each has options in sections,
rules that keep the options together and rows of ready-made choices. You
choose them as for any component with options (refer to [Components with
options](#components-with-options)). Their dimensions come from the open
project gridfinity-rebuilt-openscad (MIT license).

**A drawer full of bins**

1. In **Insert from Library**, with **Source** set to **All sources** or
   **Community**, search `Gridfinity` and select **Gridfinity Drawer
   Baseplate**. The first time, MitCad gets its library (refer to
   [Community library](#community-library)). Type the inside of the drawer in **Drawer width**,
   **Drawer depth** and **Drawer height**. **Cells across** and **Cells
   deep** show how many cells fit. **Leftover across** and **Leftover
   deep** show what the cells leave: the plate fills it as padding.
   **Padding** puts it on both sides, or the cells at the start or at the
   end. **Highest bin** shows how many height units a bin with a stacking
   lip can have.
2. Insert the baseplate: click the drawer's floor in **Place Component**,
   or press Enter to put it at the origin. Its **Mount Frame** is
   **base**, the corner of its underside: the plate lies on the face the
   right way up, that corner at the click. It stays free on the face,
   so drag it into place, or join its corner with **Joint** later.
3. Select **Gridfinity Bin** and choose its options, or a preset such as
   **2x1x6 Dividers**. Insert it: in **Place Component**, click a cell of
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
  ones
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
and the filters (**Supplier**, **System**, and the license in **Insert
from Library**) show. The numbers change as you type a search or change
a filter. While a search or a filter is on, the groups with no components
are not shown, and neither is a group whose subgroups are all empty.
The group that you selected stays, grayed with `(0)`, so that you can
change the search in it. It goes when you select another group.

Above the grid are these controls:

| Control | Function |
|---|---|
| **Search** | Searches by name, standard, size, supplier or part number |
| **System** | Filters by the slot system of Build components |
| **Supplier** | Shows only the components that one supplier sells |
| **Tiles** | Sets the size of the pictures |

Put the mouse pointer on a tile to see a larger picture. The larger
picture shows the supplier, the part number, the library and the
license.

Click the star in the corner of a tile, or use **Star** (Ctrl+D), to
mark a component. Components with a star come first in every group. All of them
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
shows only the components that the command can use. Components that nearly fit are
shown in gray, with the reason. The picker starts with the system of the
component that you selected last. A click on a tile selects the component, and the
command shows a preview at once. The window closes with the command
unless you **Pin** it. A pinned picker stays open for the next command
that selects components.

### Community library

The Community library of MitCad Cloud holds component libraries that
other people share. Curators review each version before it is public.
While MitCad Cloud is on, **Insert from Library** lists its components
when **Source** is **All sources** or **Community**, in the same tree of
groups as your installed libraries, with the library's name and the
badges **Community** and **Verified**. Each item shows its license and
the conditions of the license. The licenses are CC0, CC-BY, CC-BY-SA,
MIT, Apache, BSD and CERN-OHL. MitCad hides items without a license
unless you ask for them.

Before you get its library, a Community component shows its picture,
the library's version and its number of sizes. **Version** lists the
versions of the library, the newest first. Selecting a component fetches
nothing. To insert one:

1. Select the component and select **Insert**. MitCad asks whether to
   get the library and tells you its size. Getting a library needs a
   MitCad Cloud account and counts against your daily download limit.
2. MitCad gets the library and shows the progress. A version that is
   already on this computer is not downloaded again.
3. The library is now one of the libraries that you have. The same
   component stays selected, with its versions and its sizes or options.
   Select the size, or set the options.
4. Select **Insert** again. MitCad places the component with the size
   or options that you selected, with **Place Component** when it has
   mount frames (refer to [Place Component](#place-component)).

You can insert its components linked or as copies, as of any library.
MitCad records the license and the source with every component in the
design, and the design keeps the library's version as it keeps the
version of every library component.

When the curators approve a newer version of a library that you got,
**Version** lists it with the versions you have, marked
**(not downloaded)**, and MitCad selects the newest for a new insert.
Until you get it, the component shows the picture and details from the
Community library. Select **Insert** to get it as above, then **Insert**
again to place it. **Update** in **Insert from Library** checks the
Community libraries that you have for newer versions and tells you which
have one; it downloads nothing. In **Components in This Design**,
**Check for Newer Versions** names a newer version of a component's
Community library in its **Status**; MitCad gets it only when you select
it in **Version**, and the component changes to it only with **Update**.
Components that are already in your designs keep their versions.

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
   is the component's preview.
3. If you want, type **Notes for the reviewers**.
4. Select **Publish**. MitCad adds the design to the library and sends
   the library to MitCad Cloud. The dialog then says that the version is
   in review, or what the Community library still needs. If you sent this
   library before, MitCad raises its version (for example from 0.1.0 to
   0.1.1) before it sends it.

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
MitCad marks it as proposed until the curators approve it.

#### Submit to Community Library

**Submit to Community Library…** (in the Library Manager and in **Tools ›
Libraries**) sends your library to the Community library of MitCad
Cloud. You send the whole library as a new version, not a single design.
Add designs to the library first with Publish to Library, which can also
send the library at once.

1. The dialog shows what is new or changed since the last approved
   version, and what the Community library still needs, such as a
   version number or a place for each component. Fill these in the
   Library Manager.
2. If the curators moved groups of the last approved version, the dialog
   offers their groups. Keep **Use the curators' groups** selected, so
   that your library uses them and does not propose those groups again.
3. Write what changed, then select **Send for Review**. Sending needs a
   MitCad Cloud account.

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
