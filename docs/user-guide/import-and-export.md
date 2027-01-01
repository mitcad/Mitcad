This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Import and export

MitCad reads and writes many CAD formats. This chapter lists the
formats, tells how you import and export files, and describes each
design import. A design import reads a file's history and replays it as
MitCad features.

### File formats

The table that follows lists the formats that MitCad reads and writes.
The column **Design history** tells what each import keeps of the
file's history.

| Format | Import | Export | Design history |
|---|---|---|---|
| MitCad design (`.mitcad`) | Open, Insert Component | Save | Yes |
| FreeCAD (`.FCStd`) | Open, Import | None | Features, sketches and parameters |
| `.f3d`, `.f3z` | Open, Import. Mesh bodies come in as mesh bodies, in their components | None | Features, sketches and parameters |
| `.ipt` (parts) | Open, Import | None | Features, sketches and parameters. A feature that MitCad cannot replay is imported as the bodies that the file stored after it |
| `.iam` (assemblies) | Open, Import. Parts become components with their history or with their bodies. Sub-assemblies become components | None | The parts' features, or their bodies |
| IFC (`.ifc`, `.ifczip`) | Open, Import. Storeys become components, elements become features, bodies and meshes | None | Swept solids and their cuts as features |
| `.rvt` (projects) | Open. Levels become components, elements become bodies and meshes | None | Walls, floors, roofs, ceilings, columns, beams and stair runs as features |
| SolidCraft (`.sc`, `.solidcraft`) | Open, Import (every file format version) | None | Features, sketches, parameters, components and joints. Sheet metal. Colors as appearances |
| DWG (`.dwg`, R13 to R2018) | Open, Import. 3D solids become bodies, 3D faces and meshes become mesh bodies, blocks become components with their occurrences | A drawing (R2000) | None. A drawing keeps no history |
| `.3dm` (format versions 5 to 8) | Open, Import. Polysurfaces, surfaces and extrusions become bodies, meshes become mesh bodies, blocks become components with their occurrences | None | SubD objects as editable Forms. Otherwise none: a `.3dm` model keeps no history |
| `.serp` (format versions 1 to 9) | Open, Import. Solids and surfaces become bodies, meshes become mesh bodies, layers become folders, blocks become components with their occurrences | None | None: a `.serp` file keeps no history MitCad reads |
| `.sldprt` (parts), `.sldasm` (assemblies) | Open, Import. A part's bodies with their colors; an assembly's parts and sub-assemblies become components with their occurrences, its mates joints | None | A part's sketches, extrusions, revolutions, sweeps, holes, fillets, chamfers, shells, drafts, ribs, split lines, mirrors, linear and circular patterns of features and sketch-driven patterns when it has no other features and the replayed history gives the bodies stored in the file. Otherwise the bodies only |
| XT (`.x_t` text, `.x_b` binary) | Open, Import. Exact bodies with their colors; an assembly's parts and sub-assemblies become components with their occurrences | None | None: an XT file keeps no history |
| `.par` (components), `.psm` (sheet metal), `.asm` (assemblies) | Open, Import. Exact bodies with their names and colors; an assembly's files become components with their occurrences | None | None: the bodies come in as they were last saved |
| STEP (`.step`, `.stp`) | Bodies with their colors as their appearances; faces of another color get appearances in it. An assembly: its parts become components, each placed by an occurrence per instance. The annotations of an AP242 file | Bodies (AP214 or AP242) with their colors and the colors of faces with appearances of their own. Components as an assembly. Annotations (AP242) | None |
| IGES (`.iges`, `.igs`) | Bodies with their colors as their appearances; faces of another color get appearances in it | Bodies with their colors and the colors of faces with appearances of their own | None |
| BRep (`.brep`, `.brp`) | Bodies | Bodies | None |
| STL | Meshes | Meshes | None |
| OBJ | Meshes | Meshes | None |
| DXF | Into a sketch | From a sketch. A drawing | None |
| SVG | Into a sketch: paths, shapes and texts, filled regions by their fill rule, strokes as bands | None | None |
| 3MF | Open, Import. Meshes become mesh bodies, a part placed more than once becomes a component with its occurrences, colors become appearances. Slicer projects too | For slicers | None |
| USDZ | None | For AR and 3D viewers: meshes with appearances, components kept | None |
| Web page (`.html`) | None | The design in one HTML file with its viewer, for any browser | None |
| glTF (`.glb`, `.gltf`) | Open, Import. Meshes become mesh bodies, nodes with children become components with their occurrences, materials become appearances | Meshes with appearances and textures, components kept, for the web and 3D viewers | None |
| Drawing (PDF, SVG, DXF, DWG) | None | Views with hidden lines removed, sizes, hole diameters, a hole table and a title block | None |

If a file does not import correctly, please
[open an issue](https://github.com/mitcad/Mitcad/issues).

### Import

**File › Import** brings a file into the open design. The Insert
group has the same commands. The file dialogs list the CAD formats
under one *CAD files* filter. The table in [File formats](#file-formats)
tells which formats MitCad reads and writes, and which keep their design
history.

Each format is imported in its own way:

- STEP, IGES and BRep are imported as a base feature ([Base
  features](#base-features)). A STEP assembly can keep its structure
  instead ([STEP assemblies](#step-assemblies)). When the design
  already has content, MitCad asks **Where to Import** (for a STEP
  assembly, after the assembly question). **New Component** (the default)
  puts what the file brings into a new component named after the file,
  *bracket* for *bracket.step*, so that you can move or hide the import
  at once. **Into the Active Component** puts the bodies or components
  straight into the active component. File › Open of a STEP file makes
  a new design of the file, without such a component, and a new design
  that still has nothing in it but its empty Component1 asks nothing
  either: the file goes into Component1.
- STL and OBJ are imported as mesh bodies. Insert Mesh asks for the
  unit, and whether to convert the mesh to a solid ([Convert
  Mesh](more-features.md#convert-mesh)).
- A mesh exported from another program often lies far from the origin.
  Select **Move to origin** in the Insert Mesh dialog to place it there:
  the mesh is moved so that its middle is at the origin and its bottom on
  the XY plane. The move is a Move in the timeline, which you can edit or
  delete, and one Undo takes back the insert and the move together. The
  parts of one file move together and keep their places. MitCad remembers
  the choice; the box is cleared at first.
- A mesh body is shaded with its sharp edges kept: where two neighboring
  triangles meet at 40° or more, the edge between them is drawn sharp,
  and flat faces are drawn flat. Below that angle the surface is shaded
  smoothly, so a curved wall cut into ten or more pieces per turn looks
  round; a wall of eight or fewer pieces per turn (45° or more between
  them) is shaded faceted, each piece flat, as the mesh really is. Faces
  in colors of their own, textures and the preview pictures an agent
  asks for shade the mesh the same way. Only the picture changes: the
  mesh keeps its triangles for measuring, export and Convert Mesh.
- 3MF is imported as mesh bodies too, also a project saved by a slicer.
  Each part of the file becomes a mesh body named after the part (a
  slicer's project names its objects in its settings, and MitCad takes
  those names). A part that the file places more than once becomes a
  component with an occurrence in each place. Each color becomes an
  appearance. The file says its unit, so Insert Mesh asks only whether
  to move the meshes to the origin and whether to convert them to
  solids; with **Move to origin**, all the parts move together, the
  components with them. A mesh that is not closed comes in as
  a mesh body, and a warning says so: Convert Mesh cannot make a solid
  of it. The print settings in a slicer's project are not imported here:
  Import from Slicer reads them ([Print settings](appearances-and-rendering.md#print-settings)).
- glTF (`.glb` and `.gltf`) is imported as mesh bodies and components:
  [glTF for the web and 3D viewers](outputs.md#gltf-for-the-web-and-3d-viewers).
  When the design already has content, MitCad asks **Where to Import**,
  as for STEP. Insert Mesh takes glTF files too, as Import does.
- `.serp` files are imported as bodies, their layers as folders and
  their blocks as components ([.serp import](#serp-import)). When the
  design already has content, MitCad asks **Where to Import**, as for
  STEP.
- DXF is imported into a new sketch on a plane that you select (Insert
  DXF). In sketch mode, MitCad imports it into the sketch that you
  edit. Block references are expanded: an array insert gives its
  block once per cell, at most 100 000 cells (its first rows), and at
  most a million entities and block references are placed in all,
  counting the contents of every reference. The import's warnings say
  what was left out. The unit the file is read in only sets the size of
  its geometry; the values that MitCad shows of it (the selection card,
  Measure, Physical Properties, Minimum Distance) are in the design's
  length unit, which you set with **Manage › Design › Units…**.
- To get each layer of a DXF drawing in a sketch of its own, select
  **One sketch per layer** under **Layers** in the Insert DXF dialog
  (File › Import… shows the same dialog). Each checked layer becomes a
  new sketch with the layer's name, on the plane that you select. All the
  sketches use the same unit and the same placement: **Lower left
  corner** and **Center** are found from all the checked layers together,
  so the layers stay where they are relative to each other. Entities that
  the file puts on no layer are on layer 0, and a layer without a name
  gets an ordinary sketch name, such as Sketch3. Two sketches can have
  the same name. One Undo removes all of them. If MitCad cannot insert a
  layer, for example because nothing on it can go into a sketch, the
  message names the layer and no sketch is made. The option is off when
  the dialog opens. Keep it off for a profile that spans several layers,
  such as a sheet metal blank whose outline and holes are on different
  layers: those layers must be in one sketch. In sketch mode the dialog
  does not show the option, and the drawing goes into the sketch that you
  edit.
- SVG is imported into a sketch in the same way (Insert SVG). Refer to
  the paragraph that follows.
- Another MitCad design is imported as a component, linked or as a
  copy (Insert Component). When a design opens, MitCad reads its linked
  files again only from the design's project (without a project: from
  the design's folder and the folders in it). A link to a file elsewhere
  is not followed: its component keeps the bodies saved with the design,
  and a message tells you so. Keep linked designs in the project.
- When you insert a design from outside the project of a saved design,
  Insert Component tells you before it inserts that a link to the file
  would not be followed, so changes to the file would not come in. Select
  **Copy into the Project and Link** (the default) to copy the file into
  the project's *parts* folder and link the copy. If your design is in a
  folder without a project, the button is **Copy into the Parts Folder and
  Link**, and the *parts* folder is beside the design. The designs that the file links from
  outside the project are copied too, and a name that is taken gets a
  number (*plate_2.mitcad*). The component keeps the file's name. The
  status line tells you where the copy is: in the project or in the parts
  folder. Later changes to the copy come in with Update Link. When the design has
  configuration rows, Insert Component then asks which row (or preset) to
  link the copy in. To link only some
  components or bodies of the copy, select **Choose parts…** before you
  click that button, then tick them in the list
  (see *Link part of a design*); **Cancel** in the list copies nothing.
  Select **Insert as a
  Copy** to make the design a component that you can edit here, or
  **Cancel**.
- If a linked component's file is outside the project already, the
  message at opening tells you what to do: move the file into the
  project, or make the folder that holds both a project (File ›
  New Project…), then use Update Link.

After you choose the file, Insert SVG opens a panel. The drawing is
shown where it goes: on the plane of the new sketch, or in the sketch
that you edit. Nothing is added to the sketch until you click **OK**.
The panel has these values:

- A scale, in sketch millimeters per millimeter of the drawing. The
  drawing's millimeter is its user unit, or the size that its width and
  height give.
- The point where the lower left corner of the drawing goes (**Lower
  left at X** and **Lower left at Y**).
- **Angle**, **Flip Horizontal** and **Flip Vertical**, to fit the drawing
  to the body without moving the body. The flips come first: they mirror
  the drawing left to right and top to bottom, in its own directions.
  Then the angle turns it; a positive angle turns it counterclockwise.
- If stroked paths become bands of their stroke width.

To size the drawing with the mouse, drag one of the four handles at the
corners of its box. The drawing keeps its aspect ratio, and the opposite
corner stays where it is. The scale and the lower left corner change
with the drag, and a value that you type moves the drawing and its
handles. Thus you can fit a logo to the geometry that is there already.
To move the drawing with the mouse, drag the square at the middle of its
box. The drawing follows the pointer in the sketch plane, and Lower left
at X and Y change with the drag. The scale stays as it is. Thus you can
line the drawing up with another sketch on the same plane by eye.

The flips and the angle act about the drawing's own lower left corner. That
corner stays at Lower left at X and Y, also when it is no longer at the
lower left of the drawing as you see it. For example, after Flip Horizontal
the drawing is to the left of that point. Thus you can put the corner on a
reference point first and then turn the drawing about it. The handles stay
at the corners and the middle of the turned drawing. A corner that you drag
keeps the opposite corner where it is, and the square moves the drawing
as it is turned. Texts come in flipped and turned too, and you can still
edit them.

**OK** inserts the drawing in one undo step. **Cancel** inserts nothing.

A damaged drawing can have a group that repeats itself without end. The
repetition is left out, and the import tells you so.

Curves are imported exactly. Texts are imported as sketch texts. The
regions that the drawing fills are selected after the import. Thus
Extrude makes a logo with its holes in one step.

#### Insert Points

Insert Points (Insert group, and in sketch mode the sketch's Insert
group) brings the x y coordinates of a `.csv`, `.txt` or `.dat` file
into a sketch, as one smooth spline or as points: measured curves, cam
profiles, airfoils.

- Each line that starts with two numbers is a point. The numbers are
  separated by spaces, tabs, commas or semicolons and use a decimal
  point. Other lines, such as a header or an airfoil's name, are
  skipped. A third column is ignored, and a warning tells you so.
- Up to 30 points become one Fit Point Spline through every point. More
  points become one spline that is fitted to them within a small
  tolerance (0.01 mm, or more for a file with few decimals), with at most
  60 control points. Such a spline is smooth: a spline forced through
  hundreds of rounded coordinates has small wiggles that show on the
  extruded surface, and it would have hundreds of points to drag.
- An airfoil file (x from 0 to 1, in the Selig or the Lednicer layout of
  the public airfoil databases) is found by its contents, and its name
  is shown. With **Airfoil** checked you give the **Chord length**
  (default 100 mm), the **Angle of attack** (turned about the leading
  edge; a positive angle raises the leading edge) and where the leading
  edge goes. The airfoil is one spline from the trailing edge round the
  leading edge back to the trailing edge, with the chord along the
  sketch's X axis. A blunt trailing edge is closed by a line (**Close
  trailing edge**), so the profile can be extruded at once; a sharp one
  ends in one point. A sketch point marks the leading edge. Clear
  **Airfoil** to read the file as plain points.
  The curve does not follow values later. For a section that does,
  standard or from such a file, use the sketch's
  [Airfoil](sketches.md#an-airfoil-from-a-file).
- Without **Airfoil**, **Scale** multiplies the file's numbers, which
  are in the design's length unit, and you give where the file's origin
  goes.

Outside sketch mode the points go into a new sketch on the plane that
you select, and a closed profile comes selected for Extrude. The insert
is one undo step, named after the file.

Design files open as new designs:

- FreeCAD documents, `.f3d` designs, `.ipt` parts and SolidCraft
  designs open as new designs with their history ([FreeCAD
  import](#freecad-import), [.f3d import](#f3d-import), [.ipt
  import](#ipt-import), [SolidCraft import](#solidcraft-import)).
- `.iam` assemblies open as new designs of the components of their
  parts, with the parts' history or with their bodies ([.iam
  import](#iam-import)).
- IFC building models and `.rvt` projects open as new designs of
  their storeys and elements ([IFC import](#ifc-import), [.rvt
  import](#rvt-import)).
- `.dwg` drawings open as new designs of their 3D solids, meshes and
  blocks ([DWG import](#dwg-import)), and of their 2D content as a
  drawing ([2D drafting: DWG drawings](outputs.md#2d-drafting-dwg-drawings)).
- `.3dm` models open as new designs of their polysurfaces,
  meshes and blocks ([.3dm import](#3dm-import)).
- `.sldprt` parts and `.sldasm` assemblies open as new designs of their
  bodies and components ([.sldprt and .sldasm
  import](#sldprt-and-sldasm-import)).
- XT files (`.x_t`, `.x_b`) open as new designs of their bodies and
  components ([XT import](#xt-import-x_t-x_b)).
- `.par` and `.psm` components and `.asm` assemblies open as new designs
  of their bodies and components ([.par, .psm and .asm
  import](#par-psm-and-asm-import)).

To build an assembly from `.ipt` parts, `.iam` assemblies, `.f3d`
designs, FreeCAD documents, `.par` or `.psm` components or `.asm`
assemblies, import them into the open design as components. You can select several files in the Import file dialog.
When the design already has content, or when you select more than one
file, MitCad asks **Where to Import**:

- **Into This Design** (the default) makes each file a component of the
  active component. Each part keeps its history, its material and the
  file's name, and an `.iam` assembly keeps its structure as a
  subassembly. The first file goes to the origin and each next file
  beside the ones before, so that they do not overlap. One progress
  dialog shows all the files, and one Undo takes the whole import back.
  The import report of each file follows.
- When the design is saved in a project with versions, the box
  **Linked: saved in the project as a design of its own** saves each
  imported part as a MitCad design next to the open design and links
  it. Several assemblies can then share the part, and changes to it come
  in with Update Link. Clear the box to insert copies that you edit
  here. The saved files stay in the project when you undo the import.
- **A New Design** opens each file as a new design in a tab of its own,
  as before.

An `.ipt`, `.iam`, `.f3d`, FreeCAD, `.par`, `.psm` or `.asm` file that
you drop on the 3D view of a design with content comes in as a component without a question:
the first one at the point of the face under the pointer, the others
beside it.

There are other ways to open or import a file:

- A file that you drop on the window opens or is imported. If a command
  is open, a STEP, IGES, BRep, glTF or mesh file comes in immediately
  beside Measure, Interference, Section Analysis or Print Analysis. While
  another command or a sketch is open, the file waits until you click OK
  or Cancel, and the message band tells you.
- Open opens any of these file types as a new design.
- On macOS, a double-click in Finder, Open With, a drop on the Dock
  icon and `open -a Mitcad file` do the same as Open.
- Open Recent remembers the ten latest files, and the projects you used
  last ([Open and Save As](files-and-projects.md#open-and-save-as)). The [Start
  tab](the-window.md#the-start-tab) shows the files as cards, each with the preview
  its last save made.

On macOS, the title bar shows the file's proxy icon. The close button
shows a dot while the design has unsaved changes.

Each kind of file dialog remembers the folder in which you last used
it, also after a restart. These are the kinds:

- Open, with Open Read-Only and Save As
- Export: every export, Save as PDF and a saved rendered image
- Import, with the Insert commands
- Texture images
- Programs: the slicer and git

If a remembered folder no longer exists, the dialog starts in the
design's folder, the project or Documents. Save Copy As of a version
starts in the design's own folder. Save As and Export can start in the
folder where the design was first saved instead: turn on [Follow the
initial folder](files-and-projects.md#open-and-save-as).

#### STEP assemblies

A STEP file can be an assembly: its products (parts and
sub-assemblies) are placed by instances, and a part that is used four
times is stored once. When you import or open such a file, MitCad asks
how it comes in:

- **Components (keep the assembly)**, the default: each distinct part
  becomes a component that holds its bodies once, in the part's own
  coordinates, and each instance becomes an occurrence of that
  component, placed as the file places it. A sub-assembly becomes a
  component whose occurrences are placed in it. The components take the
  names of the products. The bodies of a repeated part are one body:
  the design keeps its data once, in memory and in the design file, and
  the view meshes it once. Thus a machine with many repeated parts
  opens, saves and draws faster.
- **One base feature**: every placed part becomes a body of its own,
  where the file places it, as for a file without an assembly.

The question has a check box, **Find repeated parts**, off by default.
Turn it on to find the bodies that are the same part, only moved or
turned, and make each such part one component with an occurrence per
copy ([Find Repeated Parts](components-and-assemblies.md#components)). With One base feature it
looks at all the bodies; with Components, at the bodies inside each
part. For a file without an assembly, use Find Repeated Parts in the
browser after the import.

A file without an assembly, or with only one placed part, comes in as
one base feature without the question. IGES and BRep files always come
in as one base feature. MitCad's own STEP export writes components as
an assembly ([Export](#export)), so a design that you export and import
again keeps its repeated parts shared. The export writes the placed
parts in one assembly, so sub-assemblies come back as their parts
placed in the design.

The whole import is one undo step. The components go into the active
component, or into the new component named after the file ([Import](#import)).

#### Annotations in STEP files

A STEP AP242 file can hold the part's dimensions, tolerances, datums,
feature control frames and notes as data on its faces and edges. When you
import or open such a file, from MitCad or from another program, MitCad
asks **Import Annotations**:

- **Include Annotations**, the default: they become
  [annotations](modify-features.md#inspect-measure-annotations-and-section-analysis)
  of the design on the same faces and edges, in the same undo step as the
  bodies.
- **Bodies Only** leaves them out.

A value in the file that the geometry does not have stays as the file
gives it. MitCad does not correct it: the annotation is marked in the
Annotations window, and the Import Report tells both numbers. What the
design has no kind for (a hole's depth, a common datum A-B, a projected
tolerance zone) comes in as a note with its words. A datum letter the
design already has becomes the next free one, and the frames that refer
to it follow. The annotations of a part that the assembly places several
times stand at its first place.

When something came in otherwise than the file has it, or not at all, the
**Import Report** opens after the import. It lists each such annotation
with what became of it, and how many of the file's annotations are
pictures only: such a picture is lines without a meaning, so MitCad
counts it and does not draw it.

### Components from the web

**Insert › Component from Web…** opens a web browser in a window of its
own. Use it to get parts from the sites that you use: a supplier's
catalog, a model library or your own server. When you download a model
there, MitCad brings it into the open design as a component. The first
use downloads the browser ([The web browser
component](#the-web-browser-component)).

The window has these controls:

- **Back**, **Forward** and **Reload**.
- The address field. Type an address and press Enter. If you type no
  `http://` or `https://`, MitCad adds `https://`.
- **Sites**: the sites that you added. Click one to open it.

MitCad does not add sites for you. To add a site:

1. Type its address and press Enter.
2. Choose **Sites › Add This Page…**.
3. Change the name if necessary, then click OK.

**Sites › Edit Sites…** lists your sites. Double-click a name or an
address to change it. **Add** and **Remove** add and remove sites. When
no page is open, the window shows your sites as links.

When you download a file, MitCad does these steps:

1. It checks the type of the file. It accepts STEP, IGES, BRep, STL,
   OBJ and MitCad designs, and zip files that hold them. It refuses
   other files, and a note at the bottom of the window tells you the
   type. A PDF data sheet that the site shows in the window is not a
   download: you can read it in the window.
2. It downloads the file to a temporary folder of its own. You do not
   select a folder. A bar at the bottom of the window shows the
   progress.
3. It checks the contents of the file. If a site sends a web page (for
   example a sign-in page) in place of the model, MitCad refuses it.
4. It brings the model into the active component as a new component.
   The component's name is the file's name without its extension. If
   your design already has a component with that name, a number is added:
   the second one ends in `(2)`.
5. It sets the component's **Part number** property from the first part
   of the name, up to the first underscore or space, if that part has
   only letters and digits and at least one digit. For example,
   `6494K13_NO THREADS_Bearing.step` becomes the component
   `6494K13_NO THREADS_Bearing` with the part number `6494K13`. The
   Bill of Materials shows the part number, and lists the component as
   one part even when the file holds several bodies.
6. It starts **Move/Copy** with the new component selected. Drag the
   component to its place, then click OK. The component keeps that place
   as its own position: no Move is added to the timeline. If you click
   Cancel, the component stays where it came in.

The import and the placement are one undo step. You can rename the component and change its
part number later ([Properties](components-and-assemblies.md#properties)). A STEP assembly comes in
as one component with its parts as components in it. A design in
another format, for example an `.f3d` design, opens as a new design, as
**File › Open** opens it.

When you download a zip file, MitCad lists the files in it that it can
import, with their sizes. Select the files that you want, then click
**Import**. Each file becomes a component, as above. If the zip holds
only one such file, MitCad imports it immediately.

You do not have to close a command before you download. If **Measure**,
**Interference**, **Section Analysis** or **Print Analysis** is open,
the file comes in immediately and the command stays open: these commands
do not change the design, and they show their result again with the new
component. **Move/Copy** starts when you close the command. If a command
that changes the design is open (for example **Extrude**), or a sketch,
the file waits. The note under the page tells you, for example
`Bearing.step comes in when Extrude is finished or canceled.` When you
click OK or Cancel, the files that waited come in, in the order that you
downloaded them, and Move/Copy starts on the last one. MitCad keeps the
files until then. If you close the design first, the files do not come
in, and the note tells you.

Files that you drop on the window from your file manager follow the same
rule: while Measure or another of these commands is open, a STEP, IGES,
BRep, glTF or mesh file comes in immediately. While a command that
changes the design is open, the message band tells you that the file
comes in when the command is finished or canceled.

MitCad deletes the downloaded files when it has read them: the design
keeps its own copy of the component. If MitCad stops before it deletes
them, it deletes them the next time it starts.

The browser keeps its own cookies and sign-ins, apart from your other
web browsers. Thus a site where you signed in remembers you the next
time. **Sites › Clear Browsing Data…** removes the cookies, sign-ins and
cache. Your sites stay. Only one MitCad at a time can use the browser:
close it in the other MitCad first.

#### The web browser component

The browser is a separate download, the *web browser component* (the
Chromium Embedded Framework). The MitCad installer does not include it.
The first time that you use Component from Web…, MitCad tells you the
size of the download and asks if it can download the component. If you
click **Yes**, MitCad downloads it, makes sure that it is MitCad's own
(it checks the signature of the release), installs it for your user and
opens the browser. If you click **No**, nothing is downloaded; MitCad
asks again the next time.

MitCad updates the component by itself: when a newer one is available,
MitCad downloads it in the background and uses it from the next start.
If the installed component is too old to show tutorials safely, opening
a tutorial looks for a newer one at once. MitCad tells you its size and
asks if it can download it. After the download, MitCad asks if it can
restart; open the tutorial again after the restart. If no newer
component is available yet, or the download fails, MitCad tells you so,
and the tutorial does not open with the old component.
Each version of MitCad uses only the components made for it. If no
component for your version is available, MitCad tells you to update
MitCad.

### Image references

An image reference is a picture in the design that you model from: a
photo of a part, a scanned drawing or a plan. It lies on a plane or a
planar face, and it changes no geometry.

1. Choose **Insert › Image Reference**.
2. Click **Choose Image…**, or type the image file's path in **Image**.
   MitCad reads PNG, JPEG, BMP, WebP and HEIF (`.heic`, `.heif`)
   files. A HEIF photo is shown the right way up: MitCad turns, mirrors
   and crops it as the file says, and keeps it in the design as a PNG
   image, so the design opens on any computer.

   MitCad reads HEIF photos with the decoder your system already has; it
   does not include one. macOS always has it. On Windows it needs **HEIF
   Image Extensions** and **HEVC Video Extensions** from the Microsoft
   Store (some computers come with them). On Linux it needs your
   distribution's libheif with its HEVC plugin (for example the packages
   libheif1 and libheif-plugin-libde265). If you never open a HEIF file,
   you do not need any of this: MitCad says what to install only when you
   choose a HEIF file it cannot read.
3. Pick an origin plane, a construction plane or a planar face.
4. Set the other values if you need to, then click **OK**.

The image is centered on the plane or face you picked. Its size comes
from the file's resolution; when the file does not have one, MitCad uses
96 pixels to the inch. While the panel is open, the view shows the image
where its values put it, with its outline and its opacity; when you
change an image, it is shown only there, not where it was. You can also
place it with handles in the view:

- Drag the arrows at the image's center to move it along the plane's x
  or y axis (**X**, **Y**).
- Drag the ring around the image to turn it (**Angle**).
- Drag the arrow at a corner to scale the image (**Width**). The image
  keeps its proportions, and the opposite corner stays where it is.

While you point at a handle or drag it, a box beside it shows its value;
click the box to type the value instead. The panel's fields follow the handles.
These are the panel's values:

- **X** and **Y** move the image's center on its plane. They start at
  the middle of the plane or face you picked.
- **Angle** turns the image about the plane's normal.
- **Flip** mirrors the image from left to right.
- **Width** sets the image's width. Leave it empty to use the size from
  the file, or, when you change an image, to keep its size.
- **Opacity %** sets how much you can see through the image: 100 is
  solid and 0 is invisible. A new image is 50 % opaque.
- **Through Bodies** shows the image on top of the bodies. When it is
  off, bodies in front of the image hide it. A sketch on the image's plane
  is always drawn on top of the image, so you can trace it.

When images overlap in the view, the one closer to you covers the one
behind it, from whichever side you look. At 100 % opacity an image hides
what is behind it; at a lower opacity you see the image behind through it.
Of images on the same plane, the one inserted last is on top.

MitCad keeps a copy of the image in the design file, so the design does
not need the original file. The image stays on its face when the design
changes.

The image references are in the browser's **Images** folder. Each one
has a light bulb that shows or hides it. Double-click an image's row to
change its values in the same panel. You can also rename or delete an
image from its row's context menu.

If its face is gone, the image is not drawn and its row turns red (the
tooltip says why). This happens, for example, when a later feature
removes the face, or when you move the timeline marker back before the
feature that made it. Double-click the row and pick another plane.

You cannot select an image in the view, so it never gets in the way of
clicks on the geometry.

**Calibrate an image.** To set the image to its real size, measure
between two points on it:

1. Choose **Calibrate Image Reference** from the image row's context
   menu, or find it with the command search.
2. Click two points on the image whose distance you know, for example
   the two ends of a dimension line on a scanned drawing. After the first
   click, a line follows the pointer from the first point.
3. The dialog shows the distance between the points at the image's
   current size. Type the real distance over it. A number without a unit
   is in the design's length unit.

The image changes size about the first point, so that point stays where
it is. The image must be shown. Press Esc to stop before the second
click. Calibrating is the way to scale an image by a distance you know;
the corner handles in the panel scale it by eye.

**Trace an image into a sketch.** An image that lies on a sketch's plane
(or a plane parallel to it) can be turned into the sketch's own lines,
arcs, circles and splines: the outlines of a drawing's ink, the middle
lines of a pen drawing, or a photo's edges. Calibrate the image first, so
that the curves come out at their real size.

1. Open the sketch and choose **Trace Image** (Create › Project /
   Intersect), or find it with the command search. It is available when an
   image lies on the sketch's plane.
2. **Image** is the image to trace. When there are several, choose one
   here or click it in the view.
3. Choose the **Mode**:
   - **Whole Image** traces every outline (or line) of the image at once.
   - **Region** traces only what lies in a part of the image. With
     **Region** set to **Box**, drag a box over that part; with **Paint**,
     brush over it (Backspace takes back the last stroke). An outline
     that leaves the region is cut where it leaves.
   - **Magnetic** follows one edge of the image. Click where the path
     starts; as you move the pointer, a line runs from the last point
     along the strongest edge to the pointer. Click to fix it, and go on.
     Backspace takes back the last point. Double-click or press Enter to
     end the path, or click on its first point to close it.
   - **Brush Corridor** finds the one edge (or thin pen stroke) that runs
     inside a band you brush along it. Set the band's width in **Brush
     Width** and drag along the line you want.
4. The curves show in the sketch while you work, and the panel says what
   it made and how close the curves are to the image. Change the settings
   and the curves follow at once:
   - **Straightness**: how far the curves may run from the image. A small
     value follows the pixels closely; a large one gives long straight
     lines and wide arcs. Empty: one and a half of the image's pixels.
   - **Corner Angle**: a sharper turn than this stays a sharp corner.
   - **Curves**: **Lines and Arcs** only, or **With Splines**, where a
     free-form stretch becomes one spline.
   - **Least Size**: outlines and lines smaller than this are left out,
     such as specks and text. Empty: ten of the image's pixels.
   - **Edge Sensitivity** (Magnetic, Brush Corridor, and **Trace** set to
     **Edges**): higher finds fainter edges.
   - **Trace** (Whole Image and Region): **Outlines** of the ink,
     **Middle Lines** of thin strokes, the **Edges** of a photo, or
     **Automatic**; **Ink Level** sets the brightness where the ink ends
     (empty: worked out from the image).
5. Click **OK**.

Lines that are nearly horizontal or vertical are made so, and an arc that
joins the next curve smoothly is tangent to it. A closed outline is a
profile that you can extrude at once. The trace is one undo step and does
not change the image. When the image has nothing to trace where you
asked, the panel says so and OK stays off. An AI agent in the chat panel
can trace an image too (ask it to trace the image into the sketch).

### Decals

A decal is an image on a face of a body: a label, a logo or a warning
sign. Unlike an image reference, it is drawn on the body's surface, so
the body hides it where it is out of sight, and it shows in the Render
workspace and in rendered images. It changes no geometry.

1. Choose **Insert › Decal**.
2. Click **Choose Image…**, or type the image file's path in **Image**.
   MitCad reads PNG, JPEG, BMP, WebP and HEIF files; the transparent
   parts of a PNG image stay transparent on the face.
3. Pick a planar, cylindrical or conical face, or a face that unrolls
   flat as a cone or a cylinder does (straight lines through one point,
   or parallel ones; see [Sketches on curved faces](sketches.md#sketches-on-curved-faces)).
   The decal is centered where you clicked the face.
4. Set the other values if you need to, then click **OK**.

While the panel is open, the view shows the decal on the face where its
values put it. You can also place it with handles in the view: drag the
arrows at its center to move it (**X**, **Y**), the ring around it to
turn it (**Angle**) and the arrow at a corner to scale it (**Width**).
These are the panel's values:

- **X** and **Y** move the decal's center on the face. On a cylindrical
  or conical face, X goes around the face and Y along its axis.
- **Width** and **Height** set the decal's size. On a curved face the
  decal wraps around the face, and its width is measured along the face.
  Leave Width empty to use the size from the file, or, when you change a
  decal, to keep its size.
- **Lock Aspect** keeps the image's proportions: the width sets the
  height. Turn it off to set the height on its own.
- **Angle** turns the decal on the face.
- **Flip** mirrors the decal from left to right.
- **Opacity %** sets how much you can see through the decal: 100 is
  solid and 0 is invisible. A new decal is solid.

MitCad keeps a copy of the image in the design file. The decal stays on
its face when the design changes; on a flat face it keeps its place when
the face grows, and on a cylinder it keeps its width around the face when
the cylinder gets thicker.

The decals are in the browser's **Decals** folder. Each one has a light
bulb that shows or hides it. Double-click a decal's row to change it in
the same panel, or rename or delete it from its row's context menu.
Right-click a decal in the view for **Edit Decal**, **Hide Decal** and
**Delete Decal**; a left click on it selects its face.

If its face is gone, the decal is not drawn and its row turns red (the
tooltip says why). Double-click the row and pick another face.

A decal is cut at its face's edges: the part of it that lies past the
edge of the face, or over a hole in it, is not drawn, in the view, in
the Render workspace and in rendered images. It keeps its place and
size, so if the face grows under it, more of it shows.

A decal on a face of another kind, such as a sphere, is refused, and so
is an image larger than 32 MB. A decal can go at most once around a
cylinder or a cone; on a cone, the message gives the decal's width
around the face and the face's circumference at the decal's widest row.
USDZ and 3MF exports do not include decals; the export says which decals
it left out.

### Export

**File › Export** writes the bodies or the design to a file. To write a
STEP, an STL or a 3MF on each save of the design, turn on [Export on
Save](files-and-projects.md#export-on-save). These are the exports:

- STEP (AP214 or AP242), IGES, STL, OBJ, BRep, 3MF and USDZ of all
  bodies or of the selected bodies; STEP, STL and 3MF also of the
  visible bodies (see below). STL has a refinement and a binary
  or text format. USDZ: [USDZ for AR and 3D
  viewers](outputs.md#usdz-for-ar-and-3d-viewers).
- The design's annotations in a STEP AP242 file. **Include annotations**,
  on unless you clear it, writes the dimensions with their tolerances and
  fits, the datums, the feature control frames and the notes on the faces
  and edges they are about, so that a machine tool's, an inspection's or
  another design program can read them. The file also has a picture of
  each, for programs that only show them, and your named views with the
  annotations they show. **Include hidden annotations** writes the hidden
  ones too. An AP214 file has no place for annotations. Annotations on
  bodies you do not export, broken ones and those after the timeline
  marker are left out, and one between two components or to a plane of the
  origin is in the file as a picture only. The message after the export
  says so, by the annotation's name.
- A sketch as DXF. Export DXF… in the sketch's context menu opens this
  dialog on that sketch. The file holds the sketch's curves that make
  its profiles: construction curves and center lines are left out, so
  that a cutting program cuts only the part. Select **Include
  construction geometry** to write them too, on the layer
  *construction*. **Include points**, on unless you clear it, writes the
  sketch's points that stand alone (not the ends or centers of its
  curves), for example the hole positions a plasma table or a drill is
  to mark, as points on the layer *POINTS*. Insert DXF reads them back
  as sketch points.
- A sketch as IGES: choose **IGES**, then **Source** **Sketch** (the
  default, **Bodies**, writes the bodies), the sketch and the **Unit**.
  The file holds the same curves as the sketch's DXF as wire geometry,
  in the sketch's coordinates (its origin at the file's origin, z = 0),
  without the construction geometry, the points or the bodies.
  **Source** is shown when the design has sketches.
- The design as a web page that opens in any browser ([Web
  viewer](outputs.md#web-viewer)).
- glTF (`.glb` or `.gltf`) of all bodies or of the selected bodies, for
  the web, catalogs and 3D viewers ([glTF for the web and 3D
  viewers](outputs.md#gltf-for-the-web-and-3d-viewers)).

A slice through a whole body, as a wire path for wire EDM, laser
engraving or a cutting table: create a sketch on the plane that cuts the
body (an offset or tilted construction plane if needed), choose **Create
› Project / Intersect › Intersect**, pick the body in the browser and
click OK, then finish the sketch. The sketch now has every curve where
the plane cuts the body, the outline and the holes, without picking edge
by edge, and with Projection Link on it follows later changes of the
body. Write it with the sketch's **Export DXF…**, or with File › Export,
**IGES**, Source **Sketch**: both files get the same curves where the
sketch has them.

**Export…** in the context menu of a body or a component, in the browser
or in the view, opens this dialog with the bodies of what you
right-clicked (and of the rows selected with it) as **Selected bodies**.
A component means the bodies shown in it and in its subcomponents, as
in Save as Mesh: a hidden body or a hidden subcomponent is left out,
unless nothing in the component is shown; the root component means every
shown body. A selected component counts the same way
when you use File › Export. Only the copies you picked go into the file:
when a component is placed several times and you pick one of its
copies (its row in the browser, or a face of it in the view), MitCad
writes that copy, not the others. Pick several copies to write each of
them. When there is no body to export, the entry
is unavailable, and its tooltip tells why.

For a STEP file (AP214 or AP242), an STL file and a 3MF file without
plates, **Bodies** also offers **Visible bodies**, with their number:
only the bodies the view shows. To export a part of a design, hide the
rest, or isolate the part, and choose **Visible bodies**; you do not
have to select anything. A body inside a hidden component is not visible
either, and of a component placed several times only the copies that show
are written, each where the design has it. While **Isolate** is on, only
the bodies it shows count as visible, also after you save the design and
open it again. Choose **All bodies** to write the hidden bodies too, and
those Isolate leaves out. When nothing is shown, the dialog says that
there are no visible bodies to export and writes no file.

When the design has [display
states](browser-timeline-and-parameters.md#browser), the **Display
State** row under **Visible bodies** writes the bodies of a state
instead. The design keeps its display.

When nothing is selected, a STEP file starts with **All bodies**. STL
and 3MF start with **Visible bodies**, because a file for printing should
hold what you see: a hidden body that lies where the shown one is (an
earlier version of it, or the body before a cut) would otherwise be
printed with it, and a cut on the shown body would be lost in the print.
With a selection, every type starts with **Selected bodies**. A choice
you make in **Bodies** stays when you change the type, if the new type
offers it.

A 3MF file can carry the design's print plates, as Send to Slicer writes
them. When the design has plates, **Plates** offers all plates in one
file, a file per plate (named *file - plate.3mf*, beside the file you
give), one plate alone, or the bodies without plates. **Slicer** chooses
whose print settings go with the file; it starts with the design's
slicer when the design has plates. UltiMaker Cura has one build plate, so
it takes a file per plate. Without plates, **On the print bed** puts each
piece on its print bed face; **Center on plate** and **Drop to bed**
place the pieces on the plate.

The dialog starts with the type, the refinement, the STL format,
Include construction geometry and Include points of your last export, so repeated exports
for 3D printing keep 3MF and High.
When you edit a sketch, or a sketch is selected, it starts with DXF
instead; a sketch's DXF does not change the type remembered for the
bodies. The proposed file is in the folder of your last export. Its name
is the selected body's name for one body, the component's name for one
component, and the design's name otherwise, as in Save as Mesh.

MitCad writes the bodies where the design shows them, also the bodies
of moved components. A STEP file is then an assembly, with the parts
placed as the components are. When all the bodies are directly in the
root component (Root › Bodies), the STEP file is one part that holds
the solids directly, without an assembly level, each solid with its
body's name and color. Sheet bodies (open surfaces and single faces)
are included: they sit in that same part beside the solids, each with
its own name, color and position, and come back as open bodies when the
file is opened again. A body made of several solids or several separate
surfaces sits in that part too, each of its pieces with the body's name
and color, and comes back as one body. Two bodies with the same name
cannot share the part (they would come back as one body): the file then
holds a part per body. In a design with components, the
Coordinates row writes each body in its own component's coordinates
instead. When the design has coordinate systems (Construct › Coordinate
System), the Coordinates row also offers each of them: choose *In
CoordinateSystem1* to write the bodies in that frame, with its origin at
0, 0, 0 and its axes as the file's X, Y and Z. This works for STEP,
IGES, BRep, OBJ, STL and 3MF files, for example to give a CAM program or
an inspection program the part in the frame it is set up in.

The refinements Low, Medium and High apply to the mesh exports (STL,
OBJ, 3MF, USDZ, glTF, the web page). They keep each curved face in approximately 5 000,
20 000 and 50 000 triangles. A large doubly curved face, such as a
dome of meters, gets a little coarser mesh instead of millions of
triangles. Faces smaller than approximately 15 cm are not affected. A
custom deviation applies to every face.

An STL file of more than 2147 MB (approximately 43 million triangles) is
written, but slicers on Windows cannot read it and can say that it has no
geometry. MitCad shows a warning with the size of the file. Choose a
coarser refinement, or export fewer bodies.

**Send to Slicer** (3D Print › Slice) sends the selected bodies, or every
visible body, to a slicer ([3D printing](outputs.md#3d-printing)).

#### The unit of a DXF file

Every DXF file that MitCad writes is in the design's length unit, unless
you choose another: a sketch's DXF, Export Flat Pattern, Export Face as
DXF, a cut sheet and a drawing as DXF. An inch design writes inches, a
millimeter design millimeters. The Export dialog and Export Drawing have
a **DXF unit** row; the save dialogs of Export Flat Pattern, Export Face
as DXF and the Drawing tab's DXF… offer the units as file
types, such as *DXF drawing in inches (\*.dxf)*. The design's unit is the
first one and is selected.

The file names its unit in its header, so programs that read the header
(and MitCad's own Insert DXF) read the right size. A cutting program that
does not read the header takes the numbers in the unit it is set to:
choose that unit when you export. The log line of each export names the
unit written, for example `…, in in`.

A drawing's DXF file is the sheet in that unit of paper. In inches, an A3
sheet is 16.54 by 11.69, and a view at 1:1 measures the model in inches.
The texts are scaled with the sheet. DWG files stay in millimeters of
paper.

These DXF files are DXF R2000 files unless you choose R12 (a sketch's
DXF and `export_flat_pattern` take R12). Besides the geometry, an R2000
file carries the tables, the plot style of each layer and the objects
that the DXF reference describes, in the order it gives, so programs
that read DXF strictly open it as well as lenient ones (mitcad#2315).

#### Text fonts in DXF and DWG files

A DXF or DWG file holds its texts as Unicode and names the font each
text is drawn in. Latin texts are in the text style `Standard` with the
font `txt`, as before. A text with Hangul (Korean) is in the text style
`Korean`, which names the TrueType font Malgun Gothic (`malgun.ttf`), the
Korean font of Windows, so the program that opens the file draws its
syllables in that font or in the Korean font it puts in its place. A
text with kana and no Hangul is in the style `Japanese` (MS Gothic,
`msgothic.ttc`), one with Chinese characters alone in the style
`Chinese` (SimSun, `simsun.ttc`). These fonts have Latin letters and
numbers too, so a mixed text such as `M10 볼트` reads in one style. A
file without such texts has the style `Standard` alone.

#### Save as Mesh

**Save as Mesh…** in the context menu of a body or a component, in the
browser or in the view, saves its bodies as a mesh file. With several
bodies or components selected, it saves all of them. A component saves
the bodies shown in it and in its subcomponents: a hidden body, or the
bodies of a hidden subcomponent, stay out of the file, as in a file for
printing you get what you see. A body or a component that you pick
itself is saved even when it is hidden, and a component with nothing
shown in it saves all its bodies. Surface and empty bodies are
left out. When there is nothing else, the entry is unavailable, and its
tooltip tells why.

The dialog has these choices:

- **Format:** 3MF, STL (binary), STL (ASCII) or OBJ.
- **Unit:** mm, cm, m, in or ft. The bodies keep their size; only the
  numbers in the file change.
- **Structure:** one file, or one file per body (with several bodies).
- **Refinement:** Low, Medium or High, as in Export, or Custom: the
  surface deviation, the normal deviation (the angle between neighboring
  triangles) and the maximum edge length. Longer edges are split, which
  adds triangles but keeps the shape. None is no limit.
- **On its print bed face:** each piece lies on its body's print bed face
  and is centered on the plate, as Send to Slicer does ([The print bed
  face](outputs.md#the-print-bed-face)). One file is one piece; with one file per
  body each body lies on its own face, and a body without one on the
  face of [the automatic orientation](outputs.md#the-automatic-orientation). The
  box is unavailable when no body has a usable print bed face; its
  tooltip tells why.

OK asks for the file, or for the folder of the files. The proposed name
is the body's name for one body, the component's name for one
component, and the design's name for several. With one file per body
each file has its body's name, made unique when two bodies share a name.
Characters that a file name cannot hold are replaced. The design does
not change.

**Export Drawing** (by the command search) writes the selected bodies, or every visible
body, as a drawing for the workshop or a supplier. The drawing has
front, top and right views with sizes, hole diameters and a hole table.
The formats are PDF, SVG, DXF and DWG ([Drawings](outputs.md#drawings)).

#### Export Drawing Pack

**File › Project › Export Drawing Pack…** writes the deliverables of
several designs of the open project into one folder in one go: STEP and
3MF files of designs, components and bodies, the designs' drawings as
PDF, the outlines of planar faces as DXF, and the Flat Patterns of
sheet-metal bodies as DXF. Each file is the one its own export writes
(Export…, a drawing's Export, Export Face as DXF…, Export Flat
Pattern…).

1. Choose the **Folder**, and type a **Pack prefix** such as a pack
   number (DP-0042). **Add the date and time** puts the date and time the
   dialog opened after the prefix, the same for every file of the pack.
   **STEP schema** and **3MF refinement** are the files' options.
2. Check a design in the list. It is read as its saved file (a design
   open with unsaved changes is exported as it was last saved, and the
   dialog says so); in a project that keeps versions its **Version**
   column chooses a saved version instead. Its components and bodies
   appear under it. The design's STEP, its drawings, its Flat Patterns
   and the faces you picked are checked to start with; check the other
   files you want in the columns **STEP**, **3MF**, **Drawing PDFs**,
   **Face DXFs** and **Flat Pattern DXFs**. A dash means the row has none
   of that kind; its tooltip says why (no drawings, no sheet metal). A
   design that cannot be read has a warning with the reason.
3. The **Files** list shows every file's name before anything is
   written: the prefix, the date and time, then the part number of the
   design or component (Design Properties, or the component's Part
   number), or else its name. A body alone in its component, or a
   drawing alone in it, takes the component's name; one of several adds
   its own name. A face's outline adds "face", and a face checked under
  its body also its number.
4. A name that the pack has twice, or that the folder already holds,
   waits for your choice under **If Taken**: **Add a number**, **Skip**,
   or **Replace** (a file in the folder). **Export** stays off until each
   taken name has a choice.
5. **Export** writes the files design by design. Each file then says
   **Written**, or **Failed** with the reason; a failure does not stop the
   other files. **Retry Failed** writes the failed files again from the
   same reading of their designs; the written files are never written
   again.

Face DXFs can come from any design of the pack, open or not: each body
lists its planar faces under it, the largest first (**Face 1**,
**Face 2**, …, the tooltip giving the face's area); check the faces to
write in their **Face DXFs** column. The planar faces selected in the
window you open Export Drawing Pack… from are checked on its design's
row to start with; a face both selected and checked under its
body is written once. Nothing in the designs changes: no drawing is
added, no version is recorded.

`mitcad-cli pack <plan.json>` writes a pack without a window, from a
plan that names the designs, the rows and the kinds of file.

### Scripts and macros

A **script** is a text file (JSON) of steps that MitCad runs one after
the other: commands, comments and checks of the result. You can take a
design's timeline out as a script, record what you do as a macro, and
run either again.

**Export Timeline as Script…** (File › Export…, its type Timeline as a script) writes the design's timeline as a
script: the parameters, then each feature in timeline order with a
comment of its name, then checks of the bodies at the end (how many,
each body's volume and number of faces). Simulation studies are in the
script with their settings, without their results. Run on an empty design, the
script builds the design again and checks that it came out the same.
Things a script does not build again, such as appearances, image
references or a study that uses a material you made, are listed in the message after the export. A design that
cannot be written as a script is refused with the reason. The design
does not change. From the command line, `mitcad-cli export-script
<design> [out.json]` writes the same script.

**Tools › Macro › Record Macro** starts recording: from then on each
change you make to the design is kept, in order (sketches and their
curves, features, edits, parameters, Undo and Redo). What only looks,
such as selecting, measuring or a command's preview, is not kept, and
neither is a change the design refused. While recording, an indicator
**Recording macro: 3 steps** shows beside the project indicator (in the
status bar of the Docked layout on macOS); a click on it stops the
recording, as **Tools › Macro › Stop Recording** does.
**Tools › Macro › Save Macro…** writes what was recorded to a script
file. A new recording starts empty.

**Tools › Macro › Run Script…** runs a script file, a saved macro or an
exported timeline, in the open design. Everything the script does is one
undo step named after the file (**Run fillet-block**), so one Undo takes
it all back. When a step fails, the script stops there, nothing of it
stays in the design, and the message says which step failed and why
(**Step 3: …**).

A script names faces, edges and features as the design that wrote it
did (`F2` for the second feature). Run a macro on a design like the one
you recorded it on, or on an empty design; on another design its steps
may refer to something that is not there, and the script stops with
that step's message.

The commands and queries a script's steps are made of, with their fields,
an example and their results, are in the
[API reference](https://mitcad.org/docs/api/), made for each release.
`mitcad-cli` and AI assistants use the same commands.

### Base features

An imported file comes onto the timeline as a **base feature**. A base
feature holds bodies without a history. STEP and IGES bodies keep their
names and colors. STL and OBJ bring mesh bodies. Mesh bodies cannot
take part in boolean operations. Later features can still use an
imported body's faces and edges, for example a fillet.

A mesh body has triangles but no surfaces. Thus these features do not
offer it: Combine, the face tools, Fillet, Chamfer and Split Body. The
Join, Cut and Intersect of Extrude and the other features do not offer
it either. A feature that names a mesh body fails with a message that
names the body. An
extrusion that cuts or joins all bodies does not change mesh bodies.
You can still move, copy, pattern, mirror, measure, section and export
mesh bodies.

#### Discard History

When the steps that made a component's bodies are no longer needed (an
imported mesh cut by planes, its pieces combined and moved), right-click
the component's row in the Browser, or the design's own row at the top,
and choose **Discard History…**. A feature's menu in the Timeline offers it
too, for that feature's component. The bodies stay exactly as the
timeline leaves them, as bodies of one new base feature, with their names,
colors, appearances (single faces' too, and the faces an appearance
given to a Timeline feature paints: they keep it as their own), materials,
visibility, print orientations and properties. The pieces of a body that
was split for the print bed lie on the bed as before, too. With
**Flatten**, each placed copy's body keeps the properties of the body it
was placed from. The
sketches, the construction planes, axes and points and the modeling
features go. The parameters stay.

Before anything changes, the confirmation says what is lost: the number
of features, sketches and construction items that go, and how many of
them are suppressed or after the timeline marker, as that work is lost
with them. **Cancel** changes nothing. One **Undo** brings the whole
history back.

- An imported body that no later feature changed stays as it is, so a
  large mesh is not copied.
- What other components refer to follows the bodies: joints, rigid
  groups, sketches and construction geometry on their faces, annotations,
  comments, selection sets, decals and drawing views. The component's own
  joints, rigid groups, patterns of components and placements stay, and so
  do the construction planes and sketches a joint stands on.
- A body that came into the component from elsewhere in the design (Create
  Components from Bodies, or moved into it) is taken out there. A feature
  that used it before that, such as a Combine with Keep Tools, keeps its
  result. When the step that would have brought it in is suppressed or after
  the timeline marker, the body stays where it is. With **Flatten** the same
  is true of a body that a component inside took in.
- A body that another component made from one of the bodies (a derived
  copy, the result of a Combine) keeps what you set on its faces: their
  appearances and filament materials and its print bed face.
- A cut of another component or of the design leaves the new bodies alone
  as it left the old ones. A body that a **Combine** outside the component
  used up, with **Keep Tools** off, is kept for that Combine. Where this
  cannot be done, MitCad says why and changes nothing. So it does when a
  feature that stays, a Combine of the design for one, uses a body that a
  later feature of the component used up: that body is not there any more.
- A feature outside the component that uses a body without changing it, such
  as a **Combine** with **Keep Tools** on, a derived body or a sketch on its
  face, uses the new body from then on. When a later feature changed the body,
  that would change the result, so MitCad says so and keeps the history. A
  change elsewhere on the body does not matter to a sketch, a joint or
  construction geometry on a face that stayed as it was. To discard the
  history all the same, drag the feature that uses the body to a place after
  the change in the Timeline, if it may use the changed body. The same goes
  for the component's own joints and patterns of components on a face or an
  edge of its own body. **Flatten** removes those, so it can be chosen all the
  same.
- Left alone: a linked or library component (its history is its file's;
  the command is not offered on it), BUILD parts, with the sketches their
  lines and sections are drawn in, and sheet metal bodies, whose flat
  patterns are built from their features.

**Flatten** also takes in the components placed inside: the bodies of
every visible placement become the component's own bodies, where they
are now, and the placed components, their joints, rigid groups and
patterns go. Linked, library, BUILD and sheet metal components stay
placed where they are. A body keeps the material and the appearance it
showed, also when they came from the default material of the component it
was in. A joint between two of the components inside that belongs to a
component outside, such as a Mortise and Tenon of the design, stays in the
Timeline and works on the new bodies. A hidden component goes with its
bodies, but a body that something outside needs is kept, hidden: the tool of
a **Combine** with **Keep Tools** on, for one, a derived body, or a body that
such a joint connects. Flatten is not available while a cut across components
changes a component inside, when a cut machines one placement of a component
whose other placements are all inside (the cut would then change the
component itself), when a component inside was changed or moved after such a
joint or after another feature outside that uses its body, when a component
inside was changed or moved after a feature of a sheet metal body or a BUILD
part used it (a **Combine** with **Keep Tools** on that cuts the sheet with
it, for one), or when a component outside is the mirror image of one inside.
That holds for a component that stays placed too: its moves go, so a feature
or a cut that used it before a move would find it at its later place. To
flatten all the same, drag the feature that uses the component to a place
after the move in the Timeline, if it may use the component there. Each body
is named after its placement (*Bolt:3 Body1*); with **One body per
component**, each placement's bodies become one body named after it, so fewer
objects are drawn.
Flatten changes the structure, it does not make the design faster: a
component placed many times is stored and drawn once, and flattened it is
stored and drawn once per placement, so the design can get larger and
slower.

#### The import report

A CAD file that comes in with its history or its parts (`.f3d`, FreeCAD,
`.ipt`, `.iam`, IFC, `.rvt`, SolidCraft, `.dwg`, `.3dm`) ends with the
**Import Report**. Its first line is the verdict, with its symbol:
*Everything came in: all 11 features parametric, the body matches the
file.*, *Came in with 2 warnings.* or *1 feature could not be imported.*

Every row of its table starts with a symbol; hold the pointer over it to
read what it means:

- a green check: the row came in as it should: parametric, a valid body, a
  body that matches the file's, or an item the file itself leaves out
  (suppressed, rolled back, without geometry);
- a yellow warning: it came in, but check it: partly parametric, as a
  fixed body because its history could not be replayed, a result that
  differs from the file's, a body that differs from the file's;
- a red error: it did not come in: an item that could not be imported, a
  body that is missing or not valid, a file that was not found.

A body counts as the file's when its volume is within 0.01 % of the
file's and its bounding box within 0.01 mm; the note then says by how
much it differs, *matches the file's body (volume +0.0002 %)*. Click
**Status** in the table's header to put the errors and warnings first,
or **#** to go back to the report's order, and pick what **Show** lists:
**All rows**, **Warnings and errors** or **Errors**. The notes say what an
item's outcome means for you (*edges found from the file's fillet
history*, *2 curves snapped onto the face's edges*); the import's own
details stay in its log. **Warnings** lists the import's warnings, each
with its symbol, or says *No warnings.*

The report of a STEP file is about its annotations ([Annotations in STEP
files](#annotations-in-step-files)) and opens only when there is something
to tell.

A design replayed from its history also says what its replay came to:
*Replayed: the replay's own bodies match those stored in the file.* only
when the replay itself gave the file's bodies. Where it did not, MitCad
brings the file's stored bodies in for what differed, and the report says
so, naming the bodies and the items by their places: *Replayed, but the
file's stored bodies replace results that differed: at the end, stored
body 2 of 2 came in. The replay first deviates from the file at timeline
item 7.* Such a body's row is a warning (*came in as the file's stored
body: the replayed body differed*), though it matches the file's, and the
verdict starts with *The replay differed from the file*. An assembly's
report counts its components replayed with their stored bodies in place
of what differed apart from those replayed.

### .f3d import

An `.f3d` design file opens with its history. An `.f3z` package of
`.f3d` files opens in the same way. Use **File › Open** or Import, or
`mitcad-cli import-f3d`. The import replays the design's timeline as
MitCad features. You can undo the whole import as one step. Save the
result as a `.mitcad` design.

These items are replayed as MitCad features: parameters, sketches with
constraints and dimensions, and construction planes. Also extrudes,
revolves, sweeps, lofts, pipes, fillets, chamfers, holes, threads,
patterns, mirrors, splits and Combine. After every feature, MitCad
compares the bodies with the file's bodies. A feature that MitCad
cannot replay is imported as a base feature of the file's bodies at its
place. The timeline continues on those bodies. Thus the result always
has the file's geometry. Ribs and webs are always imported in this way.
This holds for **Preserve geometry**, the default of **File › Open** and
Import, and for `mitcad-cli import-f3d` without options. With **Preserve
parametric history** the features stay editable instead ([Preserve
geometry or Preserve parametric
history](#preserve-geometry-or-preserve-parametric-history)).
`--no-verify` and `--no-fallback` turn parts of it off
([Command line](command-line.md#command-line)).

Components and occurrences are imported at the file's placements.
Joints, as-built joints, joint origins, rigid groups, grounded
occurrences and captured positions are imported as MitCad's own. This
occurs where they hold at the positions in which the file puts the
parts. A joint that does not hold there is imported as an as-built
joint. Thus nothing moves. Components inserted from other designs, for
example fasteners, keep their joints and positions in the file, but not
their bodies. MitCad imports the bodies from the other design's own
file when it finds that file, and places them at the file's placements.
It looks for the file in this order:

- a file you chose for it before;
- the other designs of the same `.f3z` package;
- the folder next to the design that is named like it with `.refs` at
  the end (for example `Assembly v1.refs`), or the folder the design is
  in when that folder holds such a list of designs (`references.json`);
- a folder given with `mitcad-cli import-f3d --references`;
- last, the folder the design is in. A file there is taken only when it
  is the inserted design itself: its file must list the inserted
  design's identity, and it must not itself insert that design. The
  file name does not matter, but a file named for the version that the
  design uses (`Part v2.f3d` for version 2) comes before the others.
  The design's own file is never taken.

Thus an assembly and the designs it inserts can be in one ordinary
folder. When a file of another version is taken, the import report
says so. When no file is found, or two or more files in the design's
folder could be the inserted design, File › Open and Import ask for
the file with **Use** and **Skip**. After **Use**, the folder of the
chosen file is searched for the other missing designs too. A component
whose design you skip, or that the command line does not find, stays
empty. It is named after the item that inserted it, and the import
report lists its design as missing, skipped or failed, with the reason.

Mesh bodies of the design (scanned or inserted meshes) are imported as
MitCad mesh bodies, with the file's triangles at the file's placement.
They are in a base feature at the place of the item that made them, in
its component. A mesh that MitCad cannot read is left out, and the
report warns with the reason. A mesh body keeps the file's material and
appearance, as the other bodies do. `mitcad-cli import-f3d
--bodies-only` brings the mesh bodies in as well.

Form bodies (the design's subdivision surfaces) are imported as the
file's bodies. MitCad keeps the control cage that each body was made
from with the body. If that cage is a simple one (no extra control
points, all control points of the same weight, all edges of the same
knot spacing), it can be opened as an editable Form (the command
`form.create` with the primitive `kept_cage`, for scripts and agents;
see the commands reference, *Forms from imported cages*). The import report
says for each cage if it can be opened, and if it cannot, why. The
Form's surface is MitCad's own subdivision of the cage. It is the same
as the file's body on the regular parts of the cage, and close but not
the same near points where more or fewer than four faces meet. Thus the
imported body stays as it is beside the Form. Hide or delete it when the
Form is as you want it.

Bodies and faces keep the file's appearances. Each appearance that the
design uses becomes an appearance of the design. It keeps the file's
name, color, roughness, metal and transparency. MitCad gives it to the
bodies, and to the faces that the file painted on their own. An
occurrence's appearance goes to its bodies where its component is
placed once. A body's material becomes MitCad's material where MitCad
has the same one (steel, aluminum and others). The report lists every
material with its density.

An image of your own on an appearance (its color, roughness or normal
map, PNG or JPEG) is in the file and is imported with the appearance, in
the file's size and rotation. The images of the other application's
appearance library are not in the file. An appearance with such an image
is imported with its stored color, which is often white, and the import
report names the missing images.

A progress dialog shows which item MitCad replays. In the application
the import has no time limit. It runs to the end, however long it
takes. A crash of the geometry kernel does not close the window. MitCad
stops a geometry kernel operation that does not return in 90 seconds.
That item is imported as the file's bodies, and the report warns. The
dialog can end the import early:

- **Stop and Keep What Is Imported**: the items replayed so far stay.
  The remaining features are imported as the file's bodies, that is,
  base features. Sketches and construction geometry are still imported
  as such. The design is complete, but less of it is parametric. The
  stop takes a moment.
- **Cancel Import** (or Esc): MitCad discards the import.

When a feature does not build on the imported bodies, the import tries
it again on the bodies stored in the file. This second try can replace
bodies that were already imported correctly. A body is correct when it
matches the file's body in the import tolerance. In that case, a
dialog asks once per import:

- **Keep Imported Bodies** (the default): those bodies stay parametric.
  If the feature still fails, it is imported as the file's bodies.
- **Replace with Stored Bodies**: the stored bodies replace them, so
  that the feature can build on the stored bodies. The features before
  it then no longer shape the replaced bodies.

The import report lists, for each feature tried again, the bodies kept
and the bodies replaced.

The *Import tolerance* setting (Preferences › Design) is the distance
that replayed geometry can be from the file's geometry where it is not
exact. The default is 0.01 mm, and the allowed range is 0.001 mm to 1 mm.
Preferences shows and edits the value in the unit of *Default units for
new designs*. In inches, 0.01 mm shows as 0.000394 in, and 0.001 in is
0.0254 mm. A change of that unit changes only how the value shows, not
the distance. MitCad finds the edges and faces that the file names in this
tolerance. A feature's new faces must lie on the file's faces in this
tolerance.

A feature's own definition can build, but with a result that differs
from the file's result. An example is a fillet that removes 9 % more
volume than the file's fillet. Such a feature is also imported as the
file's bodies. After you close the import report, the dialog **Keep
Deviating Results?** lists such features, one row each. Each row tells
how far the feature deviates at that place:

- The volume it adds or removes, against the file's
- The difference in mm³ and percent
- How far its new faces lie from the file's faces
- How much of their area is farther than the import tolerance
- The volume of the bodies it changed, against the stored bodies

A fillet that does not build with all its edges can be listed as built
without some of them. The row says how many edges. Its tooltip says
which edges. When you select a row, MitCad selects the faces where the
feature deviates. Thus the view shows where. For each row, select one
of these:

- **Use stored** (the default): MitCad uses the file's geometry in the
  feature's place, as imported.
- **Keep parametric** (check the row, or Space): the feature stays
  parametric with its own result. The features after it are built on
  that result.

**Keep All Parametric** and **Use Stored for All** decide every row at
once. **Apply** runs the import again and keeps the checked rows
parametric. The dialog comes again for the features that still deviate
after them. A feature kept parametric carries a note on the timeline
(*Deviation from the file accepted at import: …*). The import report
lists it with its numbers.

On the command line, `mitcad-cli import-f3d --accept-deviations all`
accepts every deviation. A list of timeline indices, for example
`88,93`, accepts only the deviations at those indices. By default the
command keeps the file's geometry, and the report lists the deviations.

After the import, a report shows how each item was imported:

- As a parametric feature
- Partly, for example a sketch without its unsupported constraints
- As the file's bodies
- Not at all, for example assembly relationships

A sketch whose constraints and dimensions do not solve to the file's
geometry keeps them. MitCad finds the constraints and dimensions that
the file does not meet and makes only those inactive (refer to
[Constraints](sketches.md#constraints)). All the others stay active, and the
dimensions keep their parameters. The report names each inactive one,
for example "1 constraint inactive, not met in the file: coincident k7
(p3 on c5)". The sketch is then marked partial. One case is not
partial: when every inactive one ties the sketch only to projected
edges that MitCad found on the model, the file's own sketch does
not follow that geometry, for example a point kept at the middle of a
projected edge that got shorter afterwards. The sketch is then the
file's in full, with those inactive, and the report says so.

The report also tells how well the final bodies match the bodies stored
in the file. How well real designs import:
[core/import/README.md](../../core/import/README.md). How the timeline
shows what was imported in which way: [Reading an imported
timeline](#reading-an-imported-timeline).

### Preserve geometry or Preserve parametric history

**File › Open** and Import ask in the **Import Design** dialog what
becomes of the features that do not rebuild as in the file. The dialog
opens for a file that can have a feature history: `.f3d`, `.f3z`, `.ipt`,
`.sldprt`, `.FCStd`, `.sc` and `.solidcraft`. For an `.iam` assembly the
two choices are in the **Import Assembly** dialog, under **Components
with their design history**. When you import two or more files at once,
the dialog asks once for all of them.

- **Preserve geometry** (the default): a feature that does not rebuild as
  in the file is replaced by the body stored in the file. The shape is
  kept, but that feature can no longer be edited. This is what the
  sections on each format describe. A SolidCraft design stores no bodies:
  a feature that does not build is a placeholder.
- **Preserve parametric history**: the feature stays in the timeline, at
  its place, with its inputs, parameters and expressions. No stored body
  takes its place. The geometry may be incomplete until you repair the
  features.

With **Preserve parametric history**:

- A feature that does not build is red in the timeline, and its tooltip
  and the import report give the reason. The features after it stay too.
  Those that need its result fail until it builds. Features that do not
  need it are built.
- To repair a feature, right-click it and select **Edit Feature**. Change
  the input that does not work, for example a radius that is too large.
  The features after it are built again. **Recompute All** builds the
  whole timeline again.
- A feature that builds, but not to the file's result, stays with its own
  result and a note.
- An input that MitCad cannot find on the model is shown as missing.
  MitCad does not use another face or edge in its place. Pick the face or
  edge again in **Edit Feature**.
- A feature that MitCad cannot read is a placeholder with its name and
  the reason. So is a feature that the import did not get to, because you
  stopped the import or the geometry kernel did not return.
- Features suppressed or rolled back in the file stay so. Bodies that the
  file has without a history (base features, plain shapes) come in as
  they are.
- In an assembly, a part whose history cannot be replayed at all stays an
  empty component, and the report says why.

A design opened with `--open` or through MCP is imported with **Preserve
geometry**. On the command line, `--preserve-history` selects **Preserve
parametric history** ([Command line](command-line.md#command-line)).

### Reading an imported timeline

The `.f3d`, `.ipt` and FreeCAD imports leave marks on the timeline for
what their report says. Thus the design tells it also after you save
it and open it again. These notes are information: they are not
warnings. Their cells have the information badge (a blue circle with an
"i"), not the yellow of a warning. The import itself reports what it
left out once, as a warning on the status line with the count, and in
its report. These are the marks:

- **Information badge, a base feature:** a fallback. Its tooltip names the items
  of the file that it replaces, and why each one did not replay
  ("Stands in for Extrude5 (its result is not in the file's history)").
  A base feature can bring the bodies that differ from the file's,
  after an approximate item or at the end. Such a base feature says
  so. Bodies that the import made in 0.01 mm of the file's are never
  replaced.
- **Information badge, another feature:** the feature was imported partly. The
  tooltip says what was not imported ("Partly imported: left out: 3
  constraints …").
- **Struck through with an information badge:** a placeholder. It is named
  after an item that the file had suppressed, or that failed in the
  file ("Suppressed: Suppressed in the file"). It builds nothing. It
  shows where the file had the item. Items with no geometry
  (occurrences, groups) get no placeholder.
- **Struck through with an information badge, a real feature:** an `.f3d`
  item suppressed in the file, imported with its definition
  ("Suppressed: Suppressed in the file; not checked against the file's
  history"). Unsuppress it to build it, as in the original design. The
  file keeps no result for it, so the import could not compare it. If
  it uses suppressed items before it, unsuppress those items too. An
  example is a fillet of the edges of a suppressed extrusion. Where its
  definition was not imported, it is a placeholder that says why.
- **Rolled back, a real feature:** an `.f3d` item after the file's
  timeline marker, imported with its definition ("Rolled back in the
  file (after its timeline marker); not checked against the file's
  history"). The timeline marker is before it, as in the file. Move the
  marker past it to build it. Where its definition was not imported, it
  is a placeholder that says why.
- **Red:** a feature that failed in MitCad, as anywhere else. An import
  with [Preserve parametric
  history](#preserve-geometry-or-preserve-parametric-history) leaves the
  features that do not build yet so. Only these count in "n failed". The yellow "n warnings" beside it lists
  the features that built with warnings. A click on it goes to them.

If you edit such a feature so that it still builds, its note goes
away. You can edit its definition or one of its dimensions. Undo brings
the note back. On a long imported timeline, the [timeline
search](browser-timeline-and-parameters.md#timeline-filter-and-search) finds them:

- `is:note` (or `is:info`) finds the features with an import note
- `is:warning` finds the yellow ones
- `is:failed` finds the red ones
- `in:<component>` finds those of one component

### FreeCAD import

A FreeCAD document (`.FCStd`, FreeCAD 0.19 to 1.1) opens as a new
design with its history. Use File › Open or Import, or `mitcad-cli
import-fcstd`. The import does this:

- Each PartDesign Body and each final result of the Part workbench
  becomes a body named after its label. The bodies are in components
  for the document's parts (App::Part, Assembly) at their placements.
  Links (App::Link, also arrays and links to other documents next to
  it) are occurrences. Hidden objects stay hidden.
- Features are imported as MitCad features. Each one is compared with
  FreeCAD's stored result. These features are imported: pads and
  pockets, revolutions and grooves, fillets, chamfers, holes, mirrors,
  linear and polar patterns, and PartDesign booleans. Also drafts,
  thickness (shell), lofts, pipes (sweeps), helices, primitives, datum
  planes, lines and points. Also the Part workbench's primitives,
  extrusions of sketches (also into faces), of faces and of edges (for
  example a circle or a polygon: its edges are fixed curves in a sketch),
  faces of sketches, revolutions of sketches, cuts, unions, commons, fillets,
  chamfers and mirrorings. A feature that MitCad cannot rebuild, or
  whose result differs, is imported as FreeCAD's result. That is a base
  feature, `fallback` in the report. Later features continue on it. The
  report gives the reason and the kind of fallback: missing in MitCad,
  no parametric counterpart (a scripted object, for example a Draft
  shape), or other. If a Body's tip is before its last feature, the
  features after the tip are suppressed.
- Sketches are editable, with their constraints and dimensions, on the
  plane or face to which they were attached. A sketch can have a
  constraint that MitCad cannot express, for example a tangency to an
  ellipse, Snell's law, or a distance to a circle. Such a sketch is
  imported without that constraint and is marked partial. Constraints
  and dimensions that FreeCAD's solution does not meet are imported
  inactive, as in the .f3d import (refer to [.f3d import](#f3d-import)).
- A sketch's external geometry becomes linked projections where MitCad
  can follow it: edges, faces and vertices of the bodies, and curves and
  points of an earlier sketch, also through a shape binder of that sketch,
  also of another body that has a component of its own. These follow
  their sources when you change the design. Other external geometry is
  fixed in place, and the report says why.
- Shapes without a history (plain shapes, Draft objects, bodies of
  other documents) are base features.
- FreeCAD's colors come in as appearances of the design, on rebuilt
  bodies too: each body gets its color, and faces of another color get
  theirs. Each color is one appearance, named `FreeCAD colour` and its
  red, green and blue values, so you can change all the bodies and faces
  of one color in one place. Bodies in FreeCAD's default gray keep
  MitCad's look. Materials are not imported.
- A fillet or chamfer that rounds all edges in FreeCAD rounds all edges
  of the body in MitCad too, also edges that you add later by editing a
  sketch. Fillets on edges that FreeCAD merged follow the faces along the
  edge, so they stay on that edge when you change a sketch dimension.
- Spreadsheet cells, VarSets and named constraints become parameters.
  Expressions that drive imported values become MitCad expressions.
  Assembly joints are not imported.

The import report says:

- How many features were replayed, imported as FreeCAD's results, or
  skipped
- Which parameters and expressions were imported, and why some kept
  FreeCAD's values
- What each object became, or why it was not imported
- Which sketch binders were carried through linked projections or direct
  use of the bound sketch. These are information naming the binder and
  the way its sketch was carried; a binder whose geometry was lost still
  gives a skip warning.

On the timeline, FreeCAD's results are yellow base features. Partial
sketches and features are yellow. Features suppressed in FreeCAD are
placeholders ([Reading an imported
timeline](#reading-an-imported-timeline)).

### .ipt import

An `.ipt` part file opens as a new design with its history. Use File
› Open or Import, or `mitcad-cli import-ipt`. The import brings in:

- The parameters with their expressions. Edit Parameters lists them.
- The sketches with their constraints and dimensions
- Offset work planes
- The extrusions, revolutions, holes, fillets, chamfers, patterns and
  mirrors, as MitCad features
- Ribs as MitCad's Rib, and boundary patches of sketch regions or of a
  closed boundary of sketch curves as MitCad's Patch
- The straight teeth of a generated spur gear, as the sketch of the gap
  between two teeth, its cut and a Circular Pattern of the cut. The
  sketch follows the gear's parameters: the number of teeth and the tip
  and root diameters. Helical teeth come in as the stored bodies.

Each feature is compared with the bodies that the file stored after it.
Some features cannot be replayed: a face draft, a shell, sheet metal,
or a mirror that MitCad does not reproduce. Such a feature is imported
as the bodies that the file stored after it, a base feature. Thus the
final bodies are always the file's. This holds for **Preserve geometry**, the
default ([Preserve geometry or Preserve parametric
history](#preserve-geometry-or-preserve-parametric-history)).

When such a base feature stands in for a sheet-metal feature, the
body after it is often no longer sheet metal: the stored body adds a
flange's wall and bend, which MitCad cannot read as a change of the
sheet. The Flat Pattern row then says that the import could not rebuild
that feature, why (the reason in the feature's note in the timeline, for
example two walls that pass through each other), and that it took the
body the file stores. To unfold the finished part,
select its body and use Convert to Sheet Metal on one of its large flat
faces with the part's sheet rules: the bends the body has formed become
the sheet's bends. A Flat Pattern the body already had then develops the
new sheet, from its first flat face. A bend whose two flat faces end at
different places along it (the corners of a tray whose walls run past
its base) keeps those ends, and an edge folded back flat on itself (a
hem) becomes a bend of 180 degrees. A hole drilled into a bend (through
it or not) is cut through the bend square to the sheet, and the Flat
Pattern shows it developed; ends cut a few degrees off square (up to 5
degrees) are cut square along the edges of the side you picked. In both
cases the feature converts with a warning that says what changed. A
countersunk hole through the sheet becomes a round hole at the diameter
the conversion's **Countersinks** chooses, hardware and formed features
on the sheet are set aside, and walls joined at a corner are ripped
apart there, each with a warning ([Sheet metal](more-features.md#sheet-metal)). A body
that no sheet can be is refused saying why: an edge, a hole or a rounded
corner cut at a steeper slant instead of square to the sheet. That
includes an end sawn across a bent part on one plane, through its flanges
and the bend between them, more than 5 degrees off square: the edges of
a MitCad sheet are always square to its faces, so the sheet could not
be the part there, and its Flat Pattern could not lay that end flat.

Sketches and work planes are shown or hidden as the file shows them.
In an `.iam` import, each part's sketches and work planes are shown or
hidden in its component in the same way. If MitCad cannot find the face
that a sketch lies on, it puts the sketch on a fixed plane named after the
sketch (for example `Sketch3 plane`). The file has no such plane, so the
plane comes in hidden. Turn on its light bulb to show it. The Import
Report counts how many sketches and work planes are shown, compared with
how many the file shows.

The design takes the part's length unit. The bodies take the part's
material when MitCad's material library has a material of the same
name. The part's properties (part number, material, title, author, the
user's own) become the design's properties ([Properties](components-and-assemblies.md#properties)).

The import report lists:

- Each feature and sketch, with how it was imported
- The parameters and expressions
- The bodies: solid or sheet, valid, faces
- The part number, material, units and the release that saved the file

The import runs in a process of its own, as the other design imports
do. Cancel Import ends it. `mitcad-cli import-ipt --bodies-only` imports
only the stored bodies, each as a base feature. Files of older releases
whose bodies are not stored in the ASM format are not read. The import
reads no other file: a part derived from another part comes in as the
bodies that its own file stores, so no file of it can be missing. The
timeline shows the fallbacks, partial items and suppressed features as
it does for an `.f3d` import ([Reading an imported
timeline](#reading-an-imported-timeline)).

### .iam import

An `.iam` assembly file opens as a new design. Use File › Open or
Import, or `mitcad-cli import-iam`. Each part file that the assembly
places becomes a component. Each placement of that part file becomes an
occurrence of the component, where the file places it. Sub-assemblies
become components of their own. MitCad finds the referenced files where
the assembly saved them, relative to the assembly. Or it finds them by
name in the assembly's folder tree, and then in the folders that you
searched for missing files before. A missing file leaves an empty
component. Its occurrences are placed.

When File › Open or Import does not find some referenced files, the
**Missing Files** dialog opens before the import builds the design. It
has a row for each file: its name, the path that the assembly saved, the
occurrences that use it, and its status. For each row:

- **Browse…** chooses the file to use. The file can have another name.
  The import report says so.
- **Skip** imports the assembly without the file. Its occurrences are an
  empty component, as before.

**Search Folder…** looks in a folder and its subfolders for every file
that has no file yet, by name, and fills the rows that it finds.
**Import** imports the assembly with the files chosen and found, and
**Cancel** cancels the import. When a file that you choose is a
sub-assembly whose own files are missing, the dialog opens again for
them. MitCad remembers the folders where Search Folder… found files.
The next imports search them first after the assembly's own folders,
also with `--open`. Preferences › Assembly lists them under **Folders
searched for missing files**; **Remove** takes the selected folders off
the list. `--open`, MCP and `mitcad-cli` do not ask: the import goes on
and the report names the missing files. `mitcad-cli import-iam` takes
`--search <folder>` (searched in order), `--file <saved>=<file>` (a file
for a referenced file, by its saved path or its name) and
`--list-files` (only the list of files and how each is found).

An empty component of a missing file can be filled later. Right-click
its row in the Browser and select **Locate Missing File…**. Choose the
file: MitCad imports it into the component, as the import would have
imported it, and all occurrences keep their placements. Undo takes the
whole step back. `mitcad-cli import-iam` does the same with
`--locate <saved>=<file>`.

Before the import starts, the **Import Assembly** dialog asks how the
parts come in. **Components with their design history** is on by default.
With the option on, each part is imported as the [.ipt
import](#ipt-import) imports a part. MitCad replays its parameters,
sketches and features into its component. Thus the part's timeline and
parameters are there when you activate the component or open it for
edit. With the option off, each part is imported as the bodies that its
file stores, one base feature per part. This is much faster for large
assemblies. MitCad remembers the selection for the next assembly.
`--open` and the other ways that do not ask use the last selection.
With the option on, the dialog also asks what becomes of the features
that do not rebuild ([Preserve geometry or Preserve parametric
history](#preserve-geometry-or-preserve-parametric-history)).

With the history, the progress dialog shows the part that MitCad
imports (component 3 of 7) and the timeline item that it replays. The replay
of a part can fail. It can also hang in the geometry kernel each time
that the import tries it again. Such a part is imported as its stored
bodies. A part without a design history is imported as its stored
bodies too. If a single feature hangs, the replay of the part takes the
file's bodies for that feature. File › Open and Import take the kernel
to hang after 90 seconds without progress. `mitcad-cli import-iam
--history` waits without a limit unless you give it one with
`--hang-limit <seconds>`.

If the assembly needs more memory than the computer has left, the import
stops with a message, and your design stays as it was before the import.
This is also true for **Locate Missing File…**. Close the designs and
the applications that you do not need, then import the file again.

The import report lists every file and how MitCad found it: as saved
(or relative to the assembly, or by the saved path's end), by name in
the assembly's folder tree, as chosen, in a searched folder, or missing.
For each
part, the report tells if the part was replayed or if it was imported
as its stored bodies, and why. For a replayed part, it lists the items,
how they came in, how many of them were checked against the file's
history, and the parameters. The report also checks each placement
against the placement that the file shows. It checks each part's bodies
against the range box that the file stores.

### IFC import

An IFC file (`.ifc` or `.ifczip`) opens as a new design. IFC is the
open exchange format of building models. MitCad reads IFC2X3, IFC4 and
IFC4X3. Use File › Open or Import, or `mitcad-cli import-ifc`. The
import runs in a process of its own. Cancel Import ends it.

The structure of the building becomes components:

- Each site, building and storey becomes a component, placed where the
  file places it.
- A storey's elevation becomes a construction plane in its component.
- A grid's axes become construction axes.

Each element (wall, slab, beam, column, door, window, furniture and
others) goes into its storey's component. Its bodies are named by its
name and GlobalId, and colored as the file colors them. The shape of
an element is imported by its kind:

- Walls, slabs, beams and other swept shapes become sketches and
  extrusions, or revolutions, sweeps and pipes, with their clippings
  and boolean cuts. You can edit these like any feature.
- Breps become the bodies that the file describes.
- Tessellated shapes become mesh bodies.

Openings are cut from their walls and slabs. When a type gives one
shape to many elements (doors, windows, columns, furniture), the shape
is one component, and each element is an occurrence of it. Spaces are
not imported. Each element's property sets and quantities, and those of
its type, become its properties ([Properties](components-and-assemblies.md#properties)).

The import report has a line for every element of the file. The line
says how the element was imported, or why it was not. The report
compares the bodies' volumes with the volumes that the file states for
its elements. What did not build stays on the timeline as a note
([Reading an imported timeline](#reading-an-imported-timeline)).

### .rvt import

An `.rvt` building project opens as a new design of reference
geometry. Use File › Open, or `mitcad-cli import-rvt`. The design has
one component per level, named as the level. In it is a body for each
building element: walls, floors, roofs, columns, beams, doors, windows,
furniture, fixtures, ducts, pipes and others. Each body is named
`Family:Type:Id`, as the project names the element.

Walls, floors, roofs, ceilings, columns, beams and stair runs are
rebuilt as features. Every other element (doors, windows, furniture,
curtain panels and mullions, railings and others) is a mesh of the
shape that the file keeps of it. A stair repeated up a multistory stair
is imported on every storey on which it is repeated. Its runs,
landings, supports, rails and their supports are copied. Each copy is
named after its level (`… (on L4)`).

An IFC export of the project next to it, of the same name
(`project.ifc`), is used to compare the elements. It also replaces an
element whose shape the file does not keep. Without an IFC export, each
element built as features is compared with the shape that the file
keeps of it. An element that differs is imported as that shape's mesh.
Linked models are found next to the project, in a folder of the
project's folder (such as `Links`), or where the project stores them.

Only an element of which nothing is kept is imported as its box. Such a
box is hidden unless the element is structural (a wall, floor, roof,
ceiling, stair run, column or beam). To see it, show its body in the
browser. Annotations, rooms, levels, grids, types and group definitions
that are placed nowhere are not imported. The timeline's yellow badge
notes how many bodies are meshes and boxes. An `.rfa` family file opens
with its metadata only. Its forms are not imported yet.

The import report:

- Counts the items that are not imported
- Lists the bodies per level and category
- Says for each box why
- Names the release that saved the file

Each element's bodies carry its identity (element id, GlobalId,
category, family, type, level), its instance parameters and its type's
parameters as properties ([Properties](components-and-assemblies.md#properties)).

### SolidCraft import

A SolidCraft design (`.sc` or `.solidcraft`) opens as a new design with
its history. The file is plain JSON or SolidCraft's container. MitCad
reads designs of every file format version up to 102, the one of
SolidCraft 0.73.0. A design of a newer version opens with a warning.
Older designs are upgraded as SolidCraft upgrades them. Use File › Open or Import, drag the file
onto the window, `mitcad-cli import-solidcraft`, or the MCP server's
`document_open`. The file keeps the design's definitions, not its
bodies. Thus MitCad builds every feature itself.

Other programs save `.sc` files too. Thus MitCad opens a `.sc` file only
when its content says that it is a SolidCraft design (its format key).
It refuses any other `.sc` file with "Not a SolidCraft design" and the
reason, and imports nothing.

The import does this:

- Parameters keep their names and expressions. A sketch dimension and
  a feature's input keep the parameter name that the design gave them
  (`d3`). Thus Edit Parameters lists the same names, and a change
  rebuilds the design.
- Positions that the design gives by formulas keep following their
  parameters. These are, for example, the corner of a box, the point of a
  hole or the origin of a plane. Thus a plate that is drawn about its
  center stays centered when you change its size. Holes and cylinders
  placed by distances from edges keep the edges and the distances. A
  position that cannot follow stays where it is, and a note says so.
- Sketches are editable, with their constraints and dimensions, on the
  plane or face on which the design put them. Curves projected from a
  face, an edge or a vertex of a body, and the section of a face, are
  imported as linked projections: they follow the face or edge where it
  is now, also when the design kept them where it was before a later
  edit, and the curves that depend on them follow too. Other projected
  curves, and those whose face or edge MitCad does not find, are
  imported fixed where they are. A text is imported as the
  outlines of its letters, fixed where they are. A feature that uses
  every profile of the sketch takes the letters with their holes (the
  inside of an o or a P) left open. A few constraints have no
  MitCad counterpart, for example a distance to a circle measured along
  one axis. These are not imported, and the sketch is marked partial.
- A sketch offset of lines, arcs or a circle is imported as a MitCad
  sketch offset of the same curves, on the same side, at the same
  distance: it follows when you change its source curves or its distance
  in **Edit Offset** or the parameter table. A closed outline offset
  around a shape is imported the same way, and a feature that picks the
  region inside the offset outline picks the same region in MitCad.
  When the design's offset distance is set by other dimensions, the
  offset curve keeps to its source and a driven dimension shows the
  distance. An offset of a spline is not imported as an offset: its
  curves stay where they are, and the sketch is marked partial.
- These items are imported as MitCad features: extrusions,
  revolutions, fillets, chamfers, holes, threads, patterns, mirrors,
  shells, drafts, lofts, sweeps, pipes and coils. Also ribs, embosses,
  primitives, combines, boundary fills ([Boundary
  Fill](more-features.md#boundary-fill)), moves, scales, splits and face features.
  Also patches, stitches, thickened surfaces, construction planes, axes
  and points, imported STEP bodies and meshes. Conversions of meshes are
  imported as [Convert Mesh](more-features.md#convert-mesh). Faces and edges are found
  by the names that the design gave them and the points at which they
  were picked (clicked). After that, MitCad's own names identify them.
  Bodies keep the design's names. A box, cylinder or other primitive
  that joins or cuts changes only the bodies that the design names for
  it.
- Components and their occurrences are imported at their placements.
  Joints are imported as MitCad joints where they hold at the positions
  in which the design puts the parts. Other joints are imported as
  as-built joints.
- The colors that the design gives bodies, faces and components are
  imported as appearances of the design, one for each color and
  opacity, with the design's names for them. A body without a color of
  its own takes its component's color. A body that has no color in the
  design keeps MitCad's look. Physical materials are not imported.
- Sheet metal rules, base flanges, contour flanges, edge flanges, hems,
  folds, unfolds, refolds, conversions to sheet metal and perforations
  are imported as MitCad's sheet metal features. A conversion's
  thickness is the one that the design takes from the body.
  An edge flange whose outline is drawn in a sketch follows that sketch.
  A corner that the design closes between two edge flanges is imported as
  a Corner Seam. This includes the corners that SolidCraft closes by itself
  and those of a path flange with one line.
  When MitCad would give such a corner another shape, the corner stays open
  and a note on the flange says why. A step that closes a corner in a way
  that MitCad cannot is a placeholder with a note. Hems on two edges that
  meet at a corner are mitered there with the design's gap.
- A sketch's 3D curves are imported as a 3D sketch: the sketch itself
  when it holds nothing else, else a 3D sketch named `<name> 3D` right
  after it. Curves that meet share their end point. The 3D relations and
  dimensions of newer designs are imported with it, and a dimension keeps
  its parameter; older designs have none, so their points are fixed.
- Frame members are imported as one Pipe per line for a round bar or
  tube whose line runs through its center, and otherwise as one Sweep per
  line of the profile, sketched on a plane at the start of the line. Each
  member follows its line when the line changes and keeps the body name
  that the design gives it. End caps are not imported.
- Bounding solids are imported as MitCad's own ([Bounding
  Solid](more-features.md#bounding-solid)), around the same bodies by the same margin,
  with the names that the design gives their boxes.
- Bosses, lips, grooves, snap fits and rests are imported as MitCad's
  [plastic part features](more-features.md#plastic-part-features). The plastic rule
  that applies to their body is imported as a plastic rule, from which
  they take their draft and clearance. That rule is the one assigned to
  the body, else the design's active rule.
- Features with no MitCad counterpart (for example a jog, a dome or a
  round between two surfaces) keep their place on the timeline as
  suppressed placeholders with a note that says why. The timeline
  continues after them.
- Contact sets and motion studies are imported as MitCad's own ([Motion
  studies and contact sets](components-and-assemblies.md#motion-studies-and-contact-sets)). If
  contact is off in the design, its sets are imported suppressed. "All
  contact" becomes a set of every component. A study's keys of a joint
  that was imported as an as-built joint, or not at all, are not
  imported, with a note. Exploded views are imported as explode views.
- Motion links (gears, racks and pinions, screws, cams) are imported as
  MitCad's own ([Motion links](components-and-assemblies.md#motion-links)). Sizes picked on round
  faces stay picked. The links keep the parts where the design puts
  them. A link whose joints were not imported is not imported, with a
  note.

The import report lists every feature, joint and motion link with how
it was imported. The ways are: parametric, partial with what was not
imported, without a MitCad counterpart, or failed with the reason. The
report also lists the kinds without a counterpart, the sketches'
constraint counts, and the bodies' volumes and boxes ([Reading an
imported timeline](#reading-an-imported-timeline)).

### DWG import

A `.dwg` drawing (R13 to R2018) opens as a new design with its 3D
content. Use File › Open or Import, or `mitcad-cli import-dwg`. A
drawing keeps no history. Thus everything is imported as bodies:

- 3D solids become bodies, built from the B-rep that the drawing
  stores. Bodies, regions and surfaces that keep a B-rep become bodies
  too.
- 3D faces become mesh bodies. The 3D faces of one block on one layer
  in one color become one mesh body. Polyface, polygon and subdivision
  meshes become a mesh body each. A subdivision mesh becomes its
  control mesh, unsmoothed.
- Each named block with 3D content becomes a component, named as the
  block. An occurrence places it for every insert of it. An array
  insert gives one occurrence per cell. Blocks inside blocks keep their
  nesting. Thus a truss segment inserted many times is one component
  with many occurrences. Occurrences only move and turn. Thus an insert
  that scales or mirrors its block, and an anonymous block, are copied
  into the component that inserts them instead.
- At most a million bodies and occurrences are placed, counting the
  contents of every occurrence. A drawing that places more, for example
  through very large or nested array inserts, imports the first million;
  the report says that the rest were left out.
- The bodies of a component on one layer are one base feature named
  after the layer (`Layer Tubes`, in a component `Segment layer
  Tubes`). The bodies take the entities' colors: their own, their
  layer's, or the block's that inserts them.
- What the drawing does not show comes in hidden: the content of layers
  that are off or frozen, and invisible entities. The import report gives
  the number of the hidden bodies and occurrences. Show them in the
  browser.
- The content of a block on layer `0` takes the color and the state of the
  layer that the block is inserted on. An insert on a layer that is off
  comes in as a hidden occurrence. If the block also has content on layers
  that are on, that content stays shown. Such an insert then gets a
  component of its own, for example `Frame (1)`.
- One component has one set of colors. A block inserted on layers of
  different colors takes the color of its first insert that is shown.
- The drawing's units (`$INSUNITS`) become the design's units. A
  drawing without units is read as millimeters.

Lines, arcs, text, dimensions, hatches and the other 2D entities, and
paper space, are not made into bodies: File › Open brings them in as a
drawing ([2D drafting: DWG drawings](outputs.md#2d-drafting-dwg-drawings)). DXF files go into sketches
([Import](#import)). Drawings saved with a password cannot be read. The
import runs in a process of its own.

The import report:

- Counts the entities taken by type
- Names every type not imported, with the count and why
- Lists the components with their occurrences
- Makes sure that every body built and is valid
- Makes sure that the bodies lie in the drawing's extents (`$EXTMIN`,
  `$EXTMAX`)

### .3dm import

A `.3dm` model (format versions 5 to 8) opens as a new design. Use
File › Open or Import, or `mitcad-cli import-3dm`. A `.3dm` model keeps
no history. Thus everything is imported as bodies:

- Polysurfaces and surfaces become bodies. A closed polysurface becomes
  a solid. An open one becomes a surface body.
- Extrusions (boxes, cylinders and extruded curves saved as extrusions)
  become bodies too.
- Meshes become mesh bodies.
- If a polysurface cannot be built, the mesh saved with it in the file
  comes in instead. The import report says so.
- Each block becomes a component, named as the block. An occurrence
  places it for every instance of it. Blocks inside blocks keep their
  nesting. Occurrences only move and turn. Thus an instance that scales
  or mirrors its block is copied into the component that holds it
  instead. A block placed inside itself is placed once.
- The bodies of a component on one layer are one base feature named
  after the layer, with its parent layers (`Layer Parts::Bracket`). A
  body takes its object's name and display color. Black, the file's
  default color, keeps MitCad's color.
- The model's units become the design's units: millimeters,
  centimeters, meters, inches or feet. Bodies in other units are
  converted to millimeters.
- SubD objects become Form features that you can edit. Each Form is
  named after its object. Its control cage is the SubD's control net:
  its vertices, faces, creased edges with their sharpness, and corners.
  The body of the Form is the smooth surface of the cage, a solid when
  the cage is closed. An edge whose sharpness changes along it gets the
  mean of its two ends, and the report says so. The SubD's symmetry,
  and the colors and materials of single faces, are not imported. The
  surface follows MitCad's subdivision. Thus near creases and corners
  it can differ a little from the surface in the file.

Curves, points, text, dimensions and hatches are not imported. Hidden
objects and objects on hidden layers are not imported either. Blocks
are read from files of format version 6 and later.
A damaged object is left out, and the rest of the file comes in. The
import runs in a process of its own.

The import report:

- Counts the objects taken by kind
- Names every kind not imported, with the count and why
- Lists the components with their occurrences
- Makes sure that every body built and is valid

### .serp import

A `.serp` file (format versions 1 to 9) is the native file of an
open-source NURBS modeler. Use File › Open or Import. Into a design
that already has content, MitCad asks **Where to Import**, as for STEP.
The file keeps the shapes, not how they were made. Thus everything is
imported as bodies:

- Solids and surfaces become bodies, as exact as the file keeps them.
- Meshes become mesh bodies.
- A body takes its object's name and color, or its layer's color.
- When the bodies lie on more than one layer, each body goes into a
  folder of the Bodies folder named after its layer, with its parent
  layers (`Parts::Bolts`).
- Hidden objects, and objects on hidden layers, come in hidden.
- Each block becomes a component, named as the block. An occurrence
  places it for every placed block. The file does not keep where a
  block is placed, so MitCad finds it by comparing the shapes. A placed
  block that was scaled, mirrored or changed after it was placed comes
  in as a body where the file has it, and a warning says so.
- The file's units become the design's units when the design has no
  features yet: millimeters, centimeters, meters, inches or feet. Bodies
  in other units are converted to millimeters.
- Point clouds come in as point clouds of the design, in the **Point
  Clouds** folder ([Point clouds and Point Cloud
  Deviation](modify-features.md#point-clouds-and-point-cloud-deviation)), with their colors.

Curves, points, text, dimensions, hatches, pictures, point clouds whose
points the file does not hold, scan paths, layouts and history records
are not imported. One warning counts
them by kind. An object that cannot be read is left out with a warning
that names it, and the rest of the file comes in. A file made by a newer
version of its program than MitCad knows is refused, and the message
says so: save it again from that program as `.3dm` or STEP, which MitCad
also opens.

### .sldprt and .sldasm import

A `.sldprt` part or a `.sldasm` assembly opens as a new design. Use
File › Open or Import, or `mitcad-cli import-sldprt`. Both the older
files (saved until 2014) and the newer ones are read. What comes in is
the geometry and the assembly's structure, and the feature history of
the parts that MitCad can rebuild:

- A part opened or imported on its own whose features are only
  sketches, extrusions, revolutions, sweeps, lofts, holes made with the hole
  wizard, fillets, chamfers, shells, drafts, ribs, split lines (a
  sketch's curves splitting faces, flat or round), moved faces, moved,
  copied, joined and deleted bodies, scales, surface offsets, extruded,
  trimmed, extended and boundary surfaces, surface cuts, mirrors of features or
  bodies and linear and circular patterns of features (or of some of a
  hole's faces), and sketch-driven patterns (a Pattern at Points at the
  places of the copies stored in the file), possibly starting
  from an imported body, comes in with its history (an assembly's parts
  come in as their bodies): the sketches with their lines, arcs, circles
  and ellipses, and each extrusion (blind, mid-plane, through all one way or both ways, up to the next face, up to a face, flat or curved, or short of a face by an offset,
  with another end and a taper on its second side, starting on its sketch or
  off it, square to the sketch or along another direction; also a
  thin wall along a profile, on one side of it, centered on it or on
  both sides), revolution, sweep (along a sketch, a 3D sketch, a helix or a composite
  curve; a round one without a profile sketch as a Pipe), loft (through sketches, with guide curves), hole (simple, counterbore, countersink; a slot as a cut of its outline; a tapped hole as its
  drilled hole; one that ends in a bore across it To Next; to either side of its sketch's plane), fillet and chamfer (on straight edges between flat
  faces, and on circular edges where a cylinder meets a flat face; a
  fillet also on the edges where two cylinders cross, and with a radius
  that changes along its edges; a
  chamfer of one distance, two distances or a distance and an angle),
  shell (removing flat faces), draft (about a neutral
  plane), rib (from an open sketch, evenly about the sketch's plane or on
  one side of it), split
  line (as Split Face), Move Face (faces offset, moved or turned), body
  move or copy (as Move), body deletion (the bodies leave the design),
  scale (about a construction point at the body's center of mass), surface
  cut (as Split Body by the surface, with only the pieces that stay),
  surface extrusion, trimmed surface (as Trim), extended surface (as
  Extend, along the surface's own shape, when the file extends all of its
  edges), boundary surface (as a loft, when it runs freely between two
  sketches with no curves across them; the file does not keep the surface of
  any other), sheet metal (a base flange, an edge flange, and a
  flat base flange's bend along a sketched line, which comes in as a Fold),
  mirror (of features or bodies), and Rectangular Pattern or
  Circular Pattern (of the features it copies, with its counts, spacings
  and directions or axis) or Pattern at Points (a sketch-driven pattern)
  as a feature you can edit; an imported body
  comes in as the history's base feature. A feature suppressed in the
  file comes in suppressed; so does a hole whose holes the stored bodies
  do not have (it failed in the file), and a pattern of it. MitCad keeps
  the history only when the features it rebuilt give the bodies stored
  in the file. The sketches come in with the dimensions the file keeps
  for them (distances between points and lines, circles' diameters and
  radii, and angles between two lines; in parts saved since 2007 also
  diameters across a revolution's axis; each where the sketch's geometry
  measures it) and with the horizontal, vertical and coincident relations
  those need, so that you can change a sketch's size after the import and
  the part rebuilds. The names the designer gave dimensions, the part's
  global variables and its equations come in as parameters and expressions
  (an equation where it gives the value the file keeps; otherwise the value
  stays). Where a cut of chosen bodies follows open lines and takes
  everything on one side of them, its sketch gets a few lines more, far
  outside the part, that close its profile there. A plane's or axis's line that the sketch shows comes
  in as a construction line that stays where the plane is, with the
  dimensions to it (in parts saved since 2007). A dimension to an edge of
  the body is left out. The import report lists
  every feature with how it came in (parametric, partial, fallback or
  skipped), as the `.ipt` import does.
- A part that keeps no body and whose history holds sketches only (a
  layout part) comes in as its sketches; the import report says that it
  makes no body, and its keeping none is not counted as a fault.
- Any other part comes in as the bodies it keeps, one base feature named
  after the file. With [Preserve parametric
  history](#preserve-geometry-or-preserve-parametric-history) its features
  come in instead, those that MitCad does not read as placeholders, when
  the file's feature tree can be read. The import report says why its feature history was
  not used, in its summary and as a warning: the file keeps no feature
  tree for the configuration, the feature tree of parts of its version
  is not read yet, the history has no feature that makes a body, some
  features are not imported as features yet, or the rebuilt features did
  not give the stored bodies. It lists the features read
  by kind (how many of each came in as features) and up to ten of those
  that did not, each with why. Parts saved with the default feature
  names of a Russian, Spanish, French or Japanese installation are read
  as English ones are. The bodies are those of the configuration that was active
  when the file was saved (`mitcad-cli import-sldprt --configuration
  <name>` takes another one). A part made from imported geometry comes
  in as that geometry.
- Bodies keep their colors. Faces of another color than their body get
  appearances of their own.
- An assembly's parts and sub-assemblies become components. Each part
  file in each configuration it is used in is one component with its
  bodies. Each placement of it is an occurrence where the assembly puts
  it. Suppressed components are left out. Hidden ones are hidden.
- The assembly's mates become joints: one joint between two components
  for all the mates between them, of the kind the mates leave them free
  to move (coincident faces a planar joint, a concentric and a
  coincident mate a revolute joint, and so on). The joints hold where
  the file places the components, so nothing moves. Where MitCad finds
  the faces the mates were made on, the joint is attached to them and
  follows later changes of those faces; a distance between two faces
  becomes the joint's offset. Mates that do not hold there, that MitCad
  has no joint for (tangent, slot) or that leave a motion no joint has
  are listed in the import report.
- The assembly's parts are found where the assembly saved them, in the
  folders as they were relative to it, beside it, or by name in its
  folders and in the folders you searched before. If the search by name
  finds several files with the same name, MitCad takes the file whose
  folders are most like the saved path. The import report then shows a
  warning: check that the part is the correct one. When some are not
  found, the **Missing Files** dialog opens before the import, as for an
  `.iam` assembly ([.iam import](#iam-import)). A part still missing is
  an empty component. Fill it later with **Locate Missing File…**.

The import report:

- For a part: its configuration, each body with its face count and
  whether it is a valid solid, and what became of its feature history:
  kept (the features read by kind), or why not
- For an assembly: each part file, how it was found and how it came in;
  how many of the parts lie within the boxes the assembly stores for
  them; how many mates became joints, and why the others did not
- Geometry that could not be read, in words

A body whose geometry the geometry kernel cannot build within its time
limit (five minutes) is given up with a message, and the rest of the
file comes in. The import runs in a process of its own.

### XT import (.x_t, .x_b)

An XT file opens as a new design: the text form (`.x_t`) or the binary
form (`.x_b`), the files many suppliers send their models in. Use File ›
Open or Import, or `mitcad-cli import-xt`. What comes in is the
geometry and the assembly's structure (an XT file keeps no feature
history):

- The bodies as exact solids and surfaces (not meshes), in one base
  feature named after the file, with their colors. Faces of another
  color than their body get appearances of their own.
- An assembly's parts become components: each part once, with its body,
  and each placement of it an occurrence where the file puts it.
  Sub-assemblies become components with their own occurrences.
- Parts and bodies take the names the file gives them; otherwise the
  file's name, numbered when there are several.

The import report lists each body with its face count and whether it is
a valid solid, each component and occurrence, and in its warnings the
geometry that could not be read (foreign geometry, meshes, blends of
varying radius) and the bodies that could not be built or are not valid.
A file that cannot be read says why, for example one saved in the
machine-dependent binary form (save it as text or as neutral binary
instead). The import runs in a process of its own.

### .par, .psm and .asm import

A `.par` component, a `.psm` sheet metal component or an `.asm` assembly
opens as a new design. Use File › Open or Import, drop the file on the
window, or use `mitcad-cli import-par`. When the design already has
content, File › Import asks **Where to Import**: into this design as a
component, or as a new design.

What comes in is the geometry as it was last saved, and the assembly's
structure:

- The bodies as exact solids and surfaces (not meshes), in one base
  feature named after the file, with their names and colors. Faces of
  another color than their body get appearances of their own. Bodies that
  are hidden in the file are hidden.
- The material, when the file names one that MitCad has. The import
  report tells when it names another one.
- Sheet metal as it is folded. The flat pattern does not come in.
- An assembly's files become components. Each file is one component with
  its bodies, and each placement of it is an occurrence where the
  assembly puts it. Sub-assemblies become components with their own
  occurrences. Hidden components are hidden. Suppressed ones are left
  out.

What does not come in:

- The feature history. You cannot edit the file's sketches and features.
- The relationships that hold an assembly's components in place. The
  components come in where the assembly has them.
- Features of the assembly itself, such as a cut through several
  components. The components come in as their own files have them.
- Transparency. A see-through body comes in opaque.
- A family of assemblies in one `.asm` file. Save the member that you
  need as an assembly of its own.

The assembly's files are found where the assembly saved them, in the
folders as they were relative to it, beside it, or by name in its folders
and in the folders you searched before. When some are not found, the
**Missing Files** dialog opens before the import, as for an `.iam`
assembly ([.iam import](#iam-import)). A file that is still missing is an
empty component. Fill it later with **Locate Missing File…**.

The import report lists each body with its face count and whether it is a
valid solid, or each of the assembly's files with how it came in. It says
once what did not come in, and names each body and file that could not be
read. The import has been tested with files of version 219. Files of
other versions open when their data can be read. Otherwise a message says
which version the file is of. Other programs use the ending `.asm` for
other kinds of files, such as assembler source. MitCad tells you so and
opens nothing.

### Circuit boards (.kicad_pcb)

A printed circuit board's `.kicad_pcb` file comes in as a linked board,
so that an enclosure can be designed around it. Use **Insert › Insert
Board…**, File › Import or drop the file on the design. File › Open makes
a new design that holds the board. MitCad asks **Insert Board**:

- **Holes:** *All holes* drills every pad's and via's hole. *Mounting
  holes only* drills the holes without copper and those of mounting
  holes. *No holes* drills none.
- **Copper as thin bodies:** the pads, tracks, vias, filled zones and
  texts of the top and bottom layers, 0.035 mm thick on the board's
  faces. A filled zone keeps its clearances around pads, vias and tracks
  as holes. If a layer cannot be built, the board comes in without that
  layer, and the status bar and the log say which layer is left out.
- **Silkscreen as thin bodies:** the silkscreen's lines, curves, shapes
  and texts, and the artwork drawn on the solder mask of each side, such
  as a logo or a text: openings in the mask. The artwork is a thin body
  of its own on the board's face, gold like the plating it shows, under
  the white silkscreen. The pads' own openings in the mask are not
  artwork and do not come in.
- **Stand-ins for parts without a 3D model** (on at first): a part whose
  3D model cannot be read comes in as a body 1 mm high of its outline.
  Turn it off to insert the board with only the parts that have real
  models.
- **Parts left out of the BOM** (off at first): the parts the board
  leaves out of its bill of materials, such as a capacitor fitted by
  hand, come in with their 3D models, so that the enclosure leaves room
  for them. They are not counted in the Bill of Materials (their BOM
  Structure is Reference). Such a part whose model cannot be read stays
  out, also with stand-ins on.

Texts come in where the board places them, as large as the board
program draws them, with the same line spacing, turned, aligned and
mirrored as the board has them, with the references and values of the
parts filled in. Knockout texts come in as a filled box with the letters
cut out of it. Text boxes come in with their border, when the box shows
one, and their text inside, broken into lines to fit the box.

Texts can name variables. MitCad fills in the parts' fields, the board's
own variables and its title block, and the text variables of the
project file beside the board (the file of the same name ending in
`.kicad_pro`). When you change a variable in the project file, MitCad
notices it as a changed board.

The board program draws its texts in its own font, which MitCad does
not have: MitCad draws them in its default font, or in the font the
board names. When the board file carries that font with it (the board
program can embed the fonts a board uses), MitCad uses that copy, so the
text looks the same on every computer; otherwise it uses the font when
this computer has it. So the letters of the board program's own font
look a little different, and a text box may break its lines at other
words. The log says what is not drawn as the board has it: a variable
that neither the board nor its project file gives (the text shows it as
written), the font of a text when neither the board file nor this
computer has it, and a font the board file carries that cannot be read
(its texts then take this computer's font or the default one).

Hidden texts, such as the references the board hides, stay hidden; a
reference shown on the silkscreen comes in with the silkscreen. Texts on
the bottom read correctly when you look at the board from below.

The holes chosen go through the copper and the silkscreen too. Each
side's copper and silkscreen is one body. When pads or tracks of a side
could not be built, the log says how many are missing.

MitCad remembers the choices. The board comes in as a component named
after the file:

- The board's body is its outline extruded by its thickness, with its
  cutouts and the holes chosen. It lies in the file's coordinates, from
  the board's place origin when the file sets one.
- Each part of the board's bill of materials is a component named by its
  reference (R1, J1), placed where the board has it. A part on the
  bottom is turned over below the board. Mounting holes, logos and other
  footprints that are not parts do not become components. Neither does a
  footprint that only draws on the board, such as a logo on the solder
  mask with no pads, no 3D model and no courtyard: its artwork comes in
  with the silkscreen.
- A part's body is its 3D model's STEP file. When the board names a VRML
  model, MitCad reads the STEP file of the same name beside it. A model
  in the 3D library is found in the library installed on the computer,
  also when the board names the library of an older version and only a
  newer one is installed. A part whose model cannot be read is a
  stand-in 1 mm high, and the log says why for each such part. The
  stand-in has the shape of the part's courtyard; without a courtyard
  that closes, of its fabrication outline, then of its silkscreen
  outline; without any of them, it covers the part's pads as their size
  and rotation place them (a 4 × 1.5 mm slot gives a 4 × 1.5 mm
  stand-in).
- A model path may name its folder by a variable, such as a third-party
  library's. MitCad takes the folders you gave the variables in the board
  editor's own settings, so you do not have to set them again. To point a
  variable at another folder in MitCad, or to give one the board editor
  does not know, open Preferences › Assembly and use **Circuit boards' 3D
  model folders**: **Add…** chooses a folder, then type the variable's
  name (`KICAD9_3DMODEL_DIR` or your own) in its row. A variable set in
  the environment is taken as it is. MitCad's folder comes before the
  board editor's settings; a model that folder does not have is still
  looked for in the board editor's folder and in the installed library.
  Update Link reads the board again with the new folders.
- A part keeps the colors of its STEP file, on the whole body and on
  faces colored on their own, as when the STEP file is opened by
  itself.
- Each part's reference, value, footprint, side and other properties are
  its properties (Property Sets), and its description and part number
  are what the Bill of Materials lists.

The board is linked: it is read only, and when the board file or a 3D
model changes, MitCad notices it as for other linked designs. Update Link
reads the board again, and so does opening the design. The board stays
where you placed it, keeps the options it was inserted with, and joints
to its parts stay. Keep the board file in the design's project so that
the link is followed. If a copper or silkscreen layer cannot be built
when the board is read again (by Update Link, on opening the design or
with Board Options…), the board takes the changes without that layer,
and the status bar and the log say which layer is left out and why, as
when the board was inserted.

To change the holes, the copper, the silkscreen, the stand-ins or the
parts left out of the BOM of a board you have inserted, right-click the board in the Browser (**Link** submenu) or in the view and
choose **Board Options…**. The dialog shows the options the board is
read with. OK reads the board again with the new ones; its parts and
their places stay. One Undo takes the change back. Save the design
first: as with Update Link, MitCad reads the board file again only for
a saved design.

If the board file was moved or renamed, or to put another board in its
place, right-click the board and choose **Replace Component…**, then
choose the board file with **Browse…**. The board is read again from
there with its Board Options, the link follows the new file, and joints
on the board stay on its faces (see Replace a component).
