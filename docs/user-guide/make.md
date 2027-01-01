This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Make

Everything about making a design is in the **Make** workspace, one tab
for each manufacturing method: **3D Print**, **Laser**, **Saw** and **CNC**. Each
tab starts with its method's groups and ends with the same **Materials**,
**Annotate** and **Inspect** groups, so that the materials and the
annotations a workshop reads are at hand whichever way the part is made.
Choose **Make** in the workspace selector: the toolbar panel's in the
Floating layout of Windows and Linux, the one at the left of the tab row
in the Docked layout ([Layouts](the-window.md#layouts)); its entry reads *3D Print ·
Laser · Saw · CNC*. It opens on 3D Print, or on the Make tab you used last;
**Design** goes back to modeling. Work through a tab from left to right:
prepare the part, choose its material, annotate, then send it to the
machine.

### The Make tabs

| Tab | Groups and commands |
|---|---|
| **3D Print** | **Slice**: **Send to Slicer** ([Sending bodies to a slicer](outputs.md#sending-bodies-to-a-slicer)), first on the tab. **Printers**: **Printers…**, **Processes…** ([Print settings](appearances-and-rendering.md#print-settings)) and **Plates…** ([Print plates](outputs.md#print-plates)). **Prepare**: **Print Analysis** ([Print Analysis](outputs.md#print-analysis)), **Print Appearance** ([Print Appearance](outputs.md#print-appearance-textures-as-relief-in-the-print)). Every one a button of its own |
| **Laser** | **Convert**: **Convert Solids to Sheet Parts…** ([Sawing plates](#sawing-plates)). **Export**: **Export Flat Pattern…**, **Export Bend Table…** ([Sheet metal](more-features.md#sheet-metal)) and **Export Face as DXF…** ([Laser cutting](#laser-cutting)), each a button |
| **Saw** | **Convert**: **Convert Solids to Sheet Parts…**. **Saw Plan**: **Saw Plan…** ([Sawing plates](#sawing-plates)). **Output**: **Cut List**, **Bill of Materials** |
| **CNC** | **Setup**: **New Setup**, **Machines and Tools…**, **Send to JLCCNC…** ([Sending parts to a machining service](#sending-parts-to-a-machining-service)). **2D Milling**: **Facing**, **Contour**, **Trace**, **Pocket**, **Adaptive Clearing**, **Rest Machining**, **Drill**, **Helical Bore**, **Thread Milling**. **3D Milling**: **3D Adaptive Clearing**, **3D Roughing**, **Raster Finishing**, **Waterline Finishing**, **Horizontal Finishing**, **Round Finishing**, **Slope Finishing**, **Deburr**. **Turning**: **Turn Facing**, **Turn Roughing**, **Turn Finishing**, **Turn Drill**, **Grooving**, **Parting Off**, **Threading**, **Points Profile**. **Toolpath**: **Generate**, **Simulate**, **Post Process…** ([CNC machining](#cnc-machining)) |

On every Make tab, after the method's groups:

| Group | Commands |
|---|---|
| **Materials** | **Material**: the Material tool, as in Solid › Modify ([Materials](appearances-and-rendering.md#materials)) |
| **Annotate** | **Dimension**, **Add Annotation…**, **Datum Label**, **Feature Control Frame**, **Hole Callout**, **Material Note**, **Process Note**, then **Annotations…** ([Annotate](#annotate)) |
| **Inspect** | the Solid tab's Inspect group: **Measure**, **Interference**, **Tolerance Stack**, **Manufacturing Check**, **Section Analysis**, **Physical Properties**, **Center of Mass**, **Add To-do** |

A group's caption opens a menu of all its commands, the ones without a
button too. Print Analysis is also in the Solid tab's Inspect group, and
Export Flat Pattern on the Sheet Parts tab; Edit Materials is on the
Manage tab.
*Send to Slicer* is the command that was called *3D Print*. Keyboard
shortcuts are the same wherever a command shows, and the command search
finds them all. Render Image is in the Render workspace (its Output
stage); the Solid tab has no Render group.

Right-click a body or a face: the context menu's **Make** submenu has the
Make tabs' commands that take it.

### Annotate

The Annotate group keeps annotations in the design, drawn in the view as
on a drawing and listed in the Annotations window ([Inspect: Measure,
Annotations and Section
Analysis](modify-features.md#inspect-measure-annotations-and-section-analysis)). Each
command opens a panel: pick, fill in what it asks, and click **Add**
(or press Enter). Each annotation is one undo step.

- **Dimension**: pick one or two faces, edges, vertices or construction
  planes, axes or points. MitCad keeps the value they have: the
  diameter of a round face, the distance, offset, axis distance or angle
  of two picks.
- **Add Annotation…** (*Add* under its icon): adds a note. Pick
  where the arrow points and type the **Text**. The Text box takes
  several lines: Enter starts a new line, and Ctrl+Enter (Cmd+Enter on
  macOS) or **Add** adds the note, which shows its lines as typed. Until
  there is text the panel asks for it and **Add** stays off; the pick
  is kept. The Annotations window lists the note with the kind *Note*.
  On a face without a point of its own to point at (a
  free-form face), the arrow points where you clicked it, also when you
  right-click the face and choose **Make › Add Annotation…**. A shown
  sketch's curve or point can carry the note too, construction geometry
  included: the arrow stays where you clicked along the curve when the
  sketch's dimensions or parameters change it, and the note hides with
  the sketch. In an open sketch, 2D or 3D, right-click one selected curve
  or point and choose **Add Annotation…**: the panel opens over the
  sketch, which stays open. The note adds nothing to the sketch: no
  constraint and no profile. If the curve or point is deleted, the note
  is *broken*. To move the arrow,
  click the picked face (or curve) again where it should point: the pick and the
  text stay. This works the same in every annotation with an arrow
  (Datum Label, Feature Control Frame, Hole Callout, Material Note and
  Process Note); **✕** in **Pick** clears the pick.
- **Datum Label**: pick a face, an edge, an axis or a plane. *Letter*
  empty takes the next free letter.
- **Feature Control Frame**: pick a face or an edge, then click
  **Tolerance…** for the characteristic, the tolerance and the datums.
- **Hole Callout**: pick a hole's wall or rim; the text comes from the
  hole.
- **Material**: pick a body (a face of it). The note shows the body's
  material and changes when the material changes.
- **Process Note**: pick a body. The note shows the printer and the
  process the body prints with and every print value set on the body,
  its occurrence or its component (`Printer: Bench / Process: Standard /
  Walls: 5`). It follows the print settings.

A material or process note whose body is deleted becomes *broken*, as
any annotation whose pick is gone.

### Laser cutting

**Export Face as DXF…** writes the outline of a flat part for a laser,
waterjet or plasma cutter. Select a planar face of the body and choose the
command on the Laser tab (or right-click the face and choose it there):
its panel opens with the face in **Face**. With no face selected, the
panel opens empty: click the face there. (A cylindrical or conical face
selected first is written at once, laid flat:
[Curved faces](#curved-faces-cylinders-and-cones).) For a flat face the
panel's **Outline** says what is written:

- **Body along the face** (where each run starts): MitCad looks at the
  whole body square to that face from outside and writes its outline, the
  shape a flat part cut from a sheet has. A face smaller than the body
  seen along it (a cut-off corner, a bevel, a step) gives the body's
  outline, not the face's.
  For a body that **Flatten** made
  ([Patch, Stitch and Thicken](more-features.md#patch-stitch-and-thicken)),
  the file also has its fold lines, on the layers `BEND_UP` and
  `BEND_DOWN`.
- **This face only**: just the edges of the face itself, with its holes,
  seen square on from outside; a cut-off corner's triangle is written as
  that triangle. Lines, arcs and circles stay lines, arcs and circles.

Choose **Export** and save the file. The outline is written at 1:1 in the
design's length unit, or in the unit you choose as the file type ([The
unit of a DXF file](import-and-export.md#the-unit-of-a-dxf-file)): the outer outline on the
layer `CUT_OUTER`, the holes on `CUT_INNER`, the lower left corner of the
outline at the origin; the message after it says which outline was
written. The design does not change. A face whose edges do not close into
outlines is refused with a message before anything is written. For a
sheet-metal part, **Export Flat Pattern…** writes its unfolded flat
pattern with its bend lines, for the same cutters. To lay several parts out on a sheet of
material, make a cut sheet ([Drawings](outputs.md#drawings)); **Nest Flat Patterns…**
on the same tab lays sheet-metal parts out on one and leads to their plasma
cutting program ([Cut sheets](outputs.md#cut-sheets)).

#### Curved faces: cylinders and cones

A cylindrical or conical face can be cut flat too, in two ways:

- **The face at its own size**: select the face (the outside of a tube,
  the wall of a hole, a cone's side, also of an imported body) and choose
  **Export Face as DXF…** as for a flat face. A cone whose top circle is
  off its base circle's axis (an oblique cone, such as a loft between two
  circles that do not share an axis) is taken too. MitCad lays the
  face flat without stretching it: a cylinder's face becomes a strip as
  wide as the face runs round the axis (a whole tube 2πR wide), a cone's
  face a
  sector of a ring whose arcs are as long as the cone's circles. Its
  outline and holes are written as for a flat face, on `CUT_OUTER` and
  `CUT_INNER` at 1:1 from the origin, lines and arcs as lines and arcs, as
  the face is seen from outside the body. A face that goes all the way
  round opens at its own seam, the same place every time; a hole across
  the seam becomes a notch on each side. Nothing is added for the
  material's thickness: this is the template of the face itself, for
  wrapping a label, a sleeve or a template round the part. A face that is
  curved two ways (a sphere's, a torus's) cannot be laid flat and is
  refused before anything is written; so is a face that is curved one way
  only but not as a cylinder or a cone is (an extruded free-form curve),
  and the message says which of the two it is.
- **A rolled sheet's blank**: for a part rolled from sheet metal, choose
  **Convert to Sheet Metal** (Sheet Parts tab, Create group), pick the
  curved face as *Face* and leave *Bend Edges* empty. MitCad then treats
  the body as a rolled sheet of its rules' thickness: its Flat Pattern is
  laid flat at the sheet's neutral surface (where the metal neither
  stretches nor shrinks as it is rolled), with a gap where a whole tube
  opens (the sheet's thickness, or *Corner Gap* with *Own Corner Gap*).
  **Export Flat Pattern…** on the Laser tab writes that blank. Use this
  for the piece to cut before rolling; use **Export Face as DXF…** for
  the face's own size.

### Sawing plates

The **Saw** tab is for plywood, board and other plates cut with a circular,
table or panel saw.

1. **Convert Solids to Sheet Parts…** goes through the whole design and lists
   its solids. A plate is a solid between two flat parallel faces, with
   straight edges and holes only straight through, 1–50 mm thick; change the
   limits at the top. The plates are checked, grouped by material and
   thickness; those of imported bodies and the uncertain ones are not. Choose
   a row to see its body in the view. **Convert** makes the checked ones sheet
   parts in one undo step. They keep their names and places, follow the
   parameter their thickness was made with, and show on the Bill of
   Materials' Sheet Parts tab.
2. **Saw Plan…** lays the sheet parts out for straight cuts from edge to edge.
   Give the sheets you have, the saw's kerf and the edge trim, and for each
   part how many and how the grain runs. The grain runs along a sheet's longer
   side. Uncheck a part you make of other material.
3. The plan opens with a page for each different sheet: the parts with their
   sizes, the waste, what is left over, and the cuts in order. Its panel says
   how many sheets it takes and whether fewer are possible. **Export PDF…**
   writes the pages for the workshop, **File › Print** prints them.

When the design changes, the plan says so: **Compute Again** lays it out
again. A strip left over that is narrower than *Warn below* is warned about:
the sheets must then be exactly their size.

**Find Savings…** tries the values of a length parameter, such as a cabinet's
depth, and lists how many sheets each takes. The lengths that are a side of
the plan's components come first in its list. Nothing changes until you choose
a value and **Use Value**.

### Sheet parts by material and process

A sheet part's **process** says what it is made of and how it is made;
choose it in **Sheet Rules** with the rest of its rules. **From Material**
(the default) lets the part's material decide: a wood or a plastic is
Laser Sheet, anything else Metal unless the material names its own
process.

- **Metal** folds with a bend allowance. Give it as a **K-Factor**, as
  the **Bend Allowance** or **Bend Deduction** you measured on a 90° test
  bend, as a **Bend Table** or as an **Equation** ([Unfold
  methods](#unfold-methods-k-factor-bend-table-or-equation)).
- **Board** (cardboard, corrugated board, folding carton, fluted
  plastic sheet such as corrugated polypropylene) folds at creases. Give
  the **Crease Table** (the flute and the measured deduction of a 90°
  crease), or a measured **Bend Deduction**: a nearly sharp crease can
  have a deduction close to 0, which no K-factor gives. To calibrate,
  fold a sample, measure it and enter what you measured.
- **Laser Sheet** (plywood, MDF, acrylic) is not folded: make each plate
  a body of the sheet's thickness and join them with **Finger Joint**,
  **T-Nut Slot** or **Mortise and Tenon**. **Kerf** is the width the
  laser's beam takes away.

The Sheet Parts tab offers the commands of the part's process and dims
the others; hover over a dimmed command to read why.

**Finger Joint** joins plates that meet at an edge with alternating
fingers: select the plates (two, or all the plates of a box), give the
finger width (about 2 to 3 times the thickness) and the clearance each
finger has in its slot. Draw each plate to the outside of its edges, so
that two plates overlap at a corner, or let one plate's end touch the
other's face. **T-Nut Slot** cuts a slot with a pocket for the nut from a
plate's end face and the screw's hole in the plate it meets. A cut sheet
can compensate for the laser's kerf (its **Kerf**: outer outlines move out,
holes in, by half of it) and can lay its components out by itself (nesting).

**Kerf Bend** makes a living hinge in laser sheet: draw a line across the
plate, choose the slit lattice (slit length, the gap between slits, the
distance between rows, the slit width, which is the laser's kerf) and the
angle. MitCad bends the plate with its neutral surface in the middle and
at least the radius the lattice allows, and its Flat Pattern carries the
slits to cut across the bend. For a plate that stays flat in the model with
the slits in it, such as one to 3D print, use [Living
Hinge](modify-features.md#living-hinge).

**Flat Pack** turns a box into a laser-cut box: pick the box, give the
sheet's thickness and the finger width, and MitCad makes its six plates
with finger joints at every edge and lays them out on a cut sheet, ready
to export for the laser.

For board, **Standard Box** makes a box of a standard style (FEFCO 0201
slotted box, ECMA A20 reverse tuck end, FEFCO 0203 full overlap slotted
box, FEFCO 0206 with full overlap side flaps over meeting end flaps, and
the folders with a hinged lid: FEFCO 0421 and 0427 with double end walls
locked by tabs, 0427 with ears on the lid and its front flap, 0426 with a
double front wall, 0470 and 0471 with the end walls on the back wall,
0471 with a front flap) from its inside size and the
board, folded with its creases and glue flap. For the tuck end carton and
the folders, **Tuck** sets how deep the tuck (or a folder's front flap)
reaches down from the lid, and for the folders **Tabs** sets the number of
locking tabs on each turned over wall; left empty, both take the style's
usual value. **Export Die Line…**
writes its blank for a cutting table (DXF with cut and crease layers) or
as a PDF. It suggests the design's file name followed by the body's
name, such as Carton - Box.dxf, as Export Flat Pattern does. **Glue Flap** adds a flap along a board sheet's edge. A fold
whose inside is on the board's back is a reverse crease; the die line
draws it on a layer of its own.

To engrave or score lines on a laser-cut part or a die line, draw them in a
sketch on the part's face and give that sketch to the cut sheet's part (or
the die line) as an engrave or score mark. A material can say which
process its sheet parts use (board for cardboard or fluted plastic), so
new sheet rules in a component of that material take it. A standard box
keeps its options: double-click its rules in the timeline to change its
size, board, tuck or number of tabs, and the box follows: its blank and
creases are made again, and its Face and Folds with them, as one undo step
(another style is a different box: make the box again). When the box
cannot be made as asked, the panel says why in its own message and stays
open. Double-click a Flat Pack to change its
thickness or fingers. Glue Flap tapers the flap's ends.

#### Unfold methods: K-factor, bend table or equation

How long a fold is when it is flat (its bend allowance) decides the size
of the flat pattern. Choose the method under **Allowance** in **Sheet
Rules**; the rules row in the browser names it ("K 0.44", "bend table",
"unfold equation"), and the Flat Pattern, its DXF, **Export Bend
Table…** and a drawing's flat pattern view all use it.

- **K-Factor**: where the neutral surface lies in the thickness, from the
  inside (0 to 1). One number for every thickness, radius and angle: good
  for a first part, for rolled faces, and when your shop or supplier gives
  you a K-factor.
- **Bend Table**: the allowance by the sheet's thickness, the inside
  radius and the bend angle, as a press brake shop measures it. A fold
  whose thickness, radius and angle are a row of the table gets that row's
  allowance exactly; between rows MitCad interpolates linearly (the
  thickness first, then the radius, then the angle). A fold outside the
  table is refused with a message saying which range it misses, on the
  rules and on the feature that folds it. Under **Table**, choose a table
  MitCad ships (**Steel**, **Stainless Steel**, **Aluminum**), or **CSV
  File…** to read your own; **Export CSV…** writes the table to a file,
  to edit it in a spreadsheet and read it back. The shipped tables are
  starting values worked out by the DIN 6935 correction factor for the
  thicknesses and radii usual for each material, at 5°, 90° and 180°:
  replace them with measurements from your own tools when the parts must
  fit closely. Use a table when the shop gives you one, or when the
  K-factor of your parts changes with thickness and radius.
- **Equation**: the allowance as an expression of `thickness`, `radius`
  and `angle`, in the language of parameters (`angle * (radius + 0.44 *
  thickness)` is the K-factor 0.44; an angle times a length is the length
  of that arc). Use it for a formula your shop or a standard gives. A
  wrong equation (another name, a result that is not a length) is
  refused when you enter it.

A bend table's CSV file has a header naming its columns (`thickness_mm`,
`radius_mm`, `angle_deg` and `allowance_mm` or `deduction_mm`, in any
order) and a line per row; commas, semicolons or tabs separate the cells,
and with semicolons or tabs a decimal comma is read too. A table of
deductions gives each fold the allowance `2 (r + t) tan(angle / 2)` less
its deduction, for folds of less than 180°. Bend tables and equations
apply to folds; a rolled (curved) face needs a K-factor.

### CNC machining

The **CNC** tab turns bodies and sketches into toolpaths for a CNC
router or mill and writes them as G-code for the machine's controller
(grbl, grblHAL, RepRapFirmware, MillenniumOS, Mach3, Mach4,
LinuxCNC, Makera's Carvera and Carvera Air, Estlcam, Haas mills on the classic control, MASSO G3, RichAuto DSP, the TwoTrees TTC6050, and Centroid CNC12); on a lathe it turns bodies and writes the lathe's G-code
([Turning on a lathe](#turning-on-a-lathe)). The setups and operations
are kept with the design, not on the timeline: changing a toolpath
recomputes nothing of the model, and a change of the model marks the
toolpaths that used it out of date until you generate them again.

**CAM is highly experimental: treat its machine code with caution.** A
wrong toolpath can break the tool, the stock or the machine, or hurt
you. Before a program runs on a machine, check every toolpath in a
simulator (**Simulate**, and the controller's own or another G-code
simulator), then run it first without stock, at a low feed, with a hand
on the emergency stop. **Post Process…** says this before it writes the
file, and every program starts with the same notice as comments.

1. **Machines and Tools…** first: the design needs a machine with its
   tools. **Import from Library…** copies one with its tools and zones
   from your library or the project's. **New Machine…** adds a milling machine
   (its controller, travel, spindle speeds and nose, fastest feed and
   rapid rate, who changes the tools) or a lathe
   ([Turning on a lathe](#turning-on-a-lathe)). A milling machine's
   **Acceleration** (empty: 600 mm/s²) and **Corner Tolerance** (how far the
   controller may round a corner to keep its speed, G64 P in LinuxCNC;
   empty: 0.01 mm) make the times MitCad shows the machine's own: corners
   and arcs slow it down. When the Z axis is slower than X and Y, give its
   **Maximum Z feed per minute**: a router that cuts at 5000 mm/min may go
   down at 400 only. Calculated plunge feeds and drilling then stay within
   it while cuts across keep the higher feed, and Generate, **Simulate** and
   **Post Process…** tell you when a feed you typed, or a tool's own, takes
   the tool up or down faster, on a ramp or a helix too. **Z acceleration**
   counts in the times only. Leave both empty for a Z axis like X and Y. For the machine
   selected, **Add Tool…** and **Edit Tool…** set a tool's number, name, shape (flat, ball or bull
   nose end mill, drill, chamfer mill, engraving cutter, router bit), diameter, shank
   diameter, flute length, stick-out, holder and the speeds and feeds the
   operations use unless they set their own. Sizes and feeds are shown
   and typed in the design's length unit: in a design in inches **Feed
   (in/min)** takes 30 as 30 inches per minute. **Save to Library** writes
   the machine with its tools and zones to your library or the project's,
   so other designs can import it. The design keeps its own copy.
   **Default for new setups** saves the selected machine to your library
   as it is now and makes it the machine every new setup starts with:
   **New Setup** in a design without a copy of it first copies it in with
   its tools (its own undo step) and chooses it, and in a design that has
   a copy it chooses that copy, even when the design has other machines.
   A machine of the design with the same id stays as it is; the copy then
   gets a free id (lathe-2). Editing a setup keeps its own machine. When
   the default is no longer in your library, New Setup says so and opens
   without it. Clear the box to have no default: New Setup then chooses
   the design's first machine, as without one.
   In **Edit Machine…** › **Keep-Out Zones**, add, edit or remove named
   areas the tool should keep clear of. Enter minimum and maximum
   coordinates as lengths or expressions in machine coordinates. A mill
   uses X, Y and Z. A lathe uses X as a radius from the spindle axis and
   Z along the spindle. Use **OK** in **Edit Machine** to save the
   changes.
   The window is **CNC Libraries**, on its **Machines** tab. Its list has
   the design's machines under *This design* and the libraries' under
   *This project*, *My library* and *Built-in* (refer to
   [Where CNC items live](appearances-and-rendering.md#where-cnc-items-live)).
   Select a library's machine to edit it and its tools there: changes are
   written to the library's files at once and cannot be undone, so
   deleting asks first. Designs that copied a machine keep their own copy
   with its tools and zones. **Copy to ▾** copies the machine to another
   place, *This design* too; in your library **Default for new setups**
   makes the entry itself the default. **Tools › Libraries › Machine
   Library…** opens the window on your library, also with no design open.
   The tool table finds and sorts tools in a long
   list. Type in **Search tools** (Ctrl+F) to show only the tools with
   all those words in their number, name, shape, sizes or holder, or pick
   one shape beside it. Click a column heading to sort by it (diameters
   and lengths by value); right-click a heading to choose the columns.
   Select several tools with Shift or Ctrl (Ctrl+A for all shown) to
   work on them together: **Edit Tools…** changes what you tick
   (stick-out, flute length, flutes, holder, speeds and feeds) in all of
   them, **Delete Tools** removes them. The **Tools** button and the
   right-click menu have **Duplicate** (Ctrl+D), **Copy** (Ctrl+C),
   **Paste** (Ctrl+V), **Copy to Machine** and **Move to Machine** (to
   another machine here, in the design or in a library; when there is only
   one, the entry names it: **Copy to Router 2 (grbl)**), **Renumber…**
   (a first number and a step, with a preview that refuses a number
   another tool has) and **Select All**. You can also drag tools onto a
   machine in the list to copy them there; hold Shift to move them. A
   tool keeps its number where it goes when that number is free, else it
   takes the next free one, and you are told which. The machine there
   checks each tool: lathe tools do not go onto a milling machine,
   milling tools onto a lathe only when it has live tools, and a lathe's
   tools take its turret's stations. Copied tools paste into a
   spreadsheet as a table, too. In a design, moving tools between two of
   its machines, renumbering and editing several tools are one undo
   step each; a move into a library writes the library first, so a
   refusal there leaves the tools where they were, and the window says
   exactly what took effect.
   Operations name their tool by its number. Before a tool that an
   operation uses is deleted, moved away or renumbered, the window lists
   those operations and asks; **No** changes nothing. A renumbered tool
   takes its operations along to its new number. An operation whose tool
   was deleted keeps waiting for that number: no copied, pasted or
   imported tool takes it, **Add Tool…** offers another number, and
   giving a tool that number asks first.
   **Export** writes the selected tools (or all shown) to a CSV
   spreadsheet (millimeters, degrees, rpm and mm/min, as the headings
   say) or to a MitCad tools file, or the whole machine with its tools
   and zones to a file, for a backup or another computer. **Import** ›
   **Tools from File…** adds the tools of such a file to the machine, or
   the milling tools of a tool library exported as JSON or a `.tools`
   file (flat, ball and bull nose end mills, chamfer mills, drills; the
   records MitCad cannot use, such as holders, lathe tools and tapered
   mills with a corner radius, are listed with the reason). **Machine from File…** adds the
   machine; when one of the same id is there already it asks whether to
   replace it or add the file's as a copy. **Save to Library** asks the
   same when the library has another machine of that id.
2. **New Setup**: one clamping of the stock. Pick the **Bodies** it
   machines (none: every body). The **Stock** is a box around them with
   margins on the sides, above and below, a box of a **Fixed size**, a
   **Round bar** or a body of the design. **Round bar** is on a mill: give
   the **Diameter** and **Length** of the bar you saw off, and its **Axis**:
   **Along X** or **Along Y** for a bar lying in the vise, **Along Z
   (upright)** for one standing in a chuck. They start as the smallest bar
   that holds your bodies. **Top Offset** is how far the bodies' top is
   under the top of the bar; a flat-topped part in a lying bar needs some.
   When the part does not fit, the setup says which size it needs. To mill from a sketch alone, without a body, choose
   **Fixed size** and type the stock's size: the sketch curves your
   operations pick lie in its middle, on its top (**Top Offset** puts them
   below it, **X Offset** and **Y Offset** move the stock), and you type
   how deep each operation cuts in its **Bottom**. The
   **Work Zero** is a corner or the middle of the stock's top or bottom,
   or a point you pick; **Z Axis** (a planar face, a plane or an axis)
   and **X Axis** (a straight edge or an axis) turn the work coordinates.
   On a mill, **Orientation** under **Work Axes** says which two axes you
   give: **Z axis and X axis** (the usual), **Z axis and Y axis** or
   **X axis and Y axis**; the third follows from them. Pick each given
   axis, or leave it empty for the design's own; **Y Axis** takes a
   straight edge or an axis. **Flip Z**, **Flip X** and **Flip Y** turn
   a given axis the other way, and the axis that follows turns with it,
   so the axes stay right-handed: Flip Z turns the part upside down,
   Flip X turns it half round Z. The stock corners of the Work Zero
   follow the axes: with Flip X, the stock's top front left corner is
   the design's corner at the highest X and Y.
   On a mill, **Stock Material** says what the stock is made of; the
   operations take their speeds, feeds and step downs for it. It starts **From
   Body**: the material you gave the body in the design, with its name
   beside it, and it follows the body when you change that. The line under
   it says whose material it is and, when that has another name, what it is
   cut as (*Steel from Body1, cut as Steel 1040*). When the bodies have no
   material, or not all the same, the setup asks you to choose one; until
   you do, the operations run at the tools' plain speeds. Click the field to
   pick another material, for example stock of another alloy: your shop's
   materials for the machine come first, then the rest of the design's and
   your libraries'. **Not given**, at the top of the list, leaves the setup
   without a material. The setup warns when it differs from the body's;
   **From Body** under the warning goes back. For a material without cutting
   values, **Set Cutting Values…** opens it in Material Library
   ([Machining](appearances-and-rendering.md#mechanical-and-thermal-properties)).
   When you change the material, only the operations whose speeds or step
   down change have to be generated again.
   Leave **Step Down**, **Spindle Speed**, **Feed per Minute** and **Plunge
   Feed per Minute** empty in a roughing operation (Facing, Pocket, Contour,
   Trace, Rest Machining, Adaptive Clearing, 3D Roughing, V-Carve Clearance)
   and they follow the setup by themselves: conservative values for the
   stock's material, the tool, and the machine's **Rigidity**, speed limits
   and **Spindle Power**. A 1/4" end mill goes 1.5 mm deep at a time in
   hardwood on a router, not its whole diameter. Move the job to a weaker
   machine, and Generate cuts lighter; you need not click **Calculate…**. A
   value you type stays, and the empty ones fit it; clear it and it is Auto
   again. The tool's **Cutting Data** for the material is the most the empty
   speeds and feeds take. When your own step down and feed ask for more than
   the spindle gives, Generate says so. Without a stock material the tool's
   own speeds and a step as deep as its diameter or flutes are used. Your
   shop's cutting data counts in **Calculate…** only, so that a saved
   program is the same on every computer.
   Choose the **Work Offset** (G54 to G59), the **Safe Height**, the
   **Machine**, the **Controller** (the machine's by default) and the
   **Program Units** (millimeters or inches). A new setup starts with
   the units of the last setup; when that setup has none chosen (or there
   is no setup yet), with the design's length unit: Inches in a design in
   inches or feet, Millimeters otherwise. You can change it for each
   setup, and the setup keeps your choice. To start new setups with a
   controller or units of your own, right-click **Controller** or
   **Program Units** and click **Make Default**; what the last setup has
   chosen still comes first. The default machine for new setups is set in
   **Machines and Tools…**. For a mill, turn on
   **Set the Work Zero's Machine Position** to enter **Machine X**,
   **Machine Y** and **Machine Z**, in the design's length unit. To clear the
   machine position, use the setup's **Edit** action in the Browser and turn
   the option off.
   **Work Zero** sets the origin in the design. With MillenniumOS,
   **Probe the Work Zero First** starts the program by probing it.
   **Notes** (folded while empty) holds your words for the operator:
   they head the setup sheet and are written as comment lines after the
   setup's name at the start of a milling program. The view
   shows the setup's stock before any cut, see-through round the part
   with its outline: a mill setup's block in its work coordinates, a
   lathe setup's bar (a tube when it has a bore) on the spindle axis. It
   follows the setup as you change its margins, stock or work zero.
   The setup's work zero is marked with labeled arrows: X, Y and Z on a
   mill, X and Z on a lathe. They are drawn over the part and the stock
   at the same size at any zoom, and clicks go through them to the
   model. While New Setup is open they move with its inputs; when the
   inputs are incomplete or would be refused, the setup shows none
   until they are right again. A setup whose eye is off shows no arrows.
   The setup's, a milling operation's and a pattern's settings are on tabs
   down the side of the panel. A red dot marks a tab with a value to put
   right, and the main values stay in sight under every tab. **Tabs** in the
   panel's title row shows everything in one list instead, and back. By
   keyboard, Tab goes from Name to the tab shown and the arrow keys go to
   the others.
3. An operation: **Facing** (the stock's top, or faces and profiles you
   pick), **Contour** (along faces, sketch profiles, edges or sketch
   curves: outside, inside or on the line; on the line an engraving
   cutter or a chamfer mill engraves with its tip), **Pocket** and **Adaptive
   Clearing** (the areas of planar faces and sketch profiles, with their
   islands; raised shapes that overlap, such as the strokes of a letter,
   count as one island, and a Pocket whose passes would still cut into an
   island is not generated: its message says so and the view shows the
   place), **Rest Machining** (what earlier cutting left, below), **Drill**
   (points, vertices, round edges or holes' faces) and **Helical Bore**
   (holes milled to size with an end mill, below); **Router Edge Milling**
   runs a Router Edge's cut with its own router bit and picks nothing
   ([Router Edge](modify-features.md#router-edge)). Pick in the view or
   select before the command. To pick a whole outline of Contour, 2D
   Chamfer, Pocket or Adaptive Clearing from one of its edges (a slot, a
   hole, the part's outside, a pocket's floor), right-click the edge and
   choose **Select Chain**: every edge round the flat face beside it that
   is level with the setup's work plane is added (on a floor edge, the
   floor's outline at the floor's height), only the loop
   that holds the edge, and what you picked before stays. **Select Path to
   Here** in the same menu adds the edges between your picks and this one.
   For Pocket and Adaptive Clearing it is enough to click the larger edges
   one after another: the smaller ones between them are added by
   themselves, in a lighter color, the last corners with the last of
   them. A click still picks or drops one edge;
   dropping an edge drops the ones it brought. While these picks are open, an edge wins up
   to 12 pixels from the pointer (6 elsewhere), so a click near an edge
   on a face takes the edge; the face is picked where no edge is near.
   The picked edges are drawn bolder and brighter than elsewhere, over a
   darker rim, and the edge under the pointer as wide. An edge beside no level face (a vertical
   edge) is refused in the status bar. With Side Outside or Inside, Contour shows
   an arrow halfway along each outline (an open one when its part side can be told), pointing to the side the
   tool runs on: click an arrow to cut that outline on the other side
   (a block's outside and a hole in it inside, in one operation). The
   flipped outlines' numbers are in **Flipped Outlines**, where you can
   also type them; they stay on their outlines when you add, remove or
   reorder picks. On the Line has no arrows. A sketch text is not an outline: Contour
   does not take it and says so. Use **Explode Text** in the text's
   context menu in its sketch first, then pick the curves it makes.
   **2D Chamfer** breaks the top edge of walls with a chamfer mill, its
   picks taken as Contour's, each edge at its own height. It also
   follows edges whose height changes along them, such as a wall's edge
   up a ramp (pick the edges along the slope): the chamfer mill runs
   beside them at every point at that point's height, and the chamfer
   is as wide across the edge as you asked. An edge that rises as steeply
   as the chamfer mill's cone, or a part beside the edge that the cone
   would cut into, is refused in words with the place shown. Contour and
   the other operations still need edges level with the work plane.
   **V-Carve** carves lettering, logos and other closed areas (faces,
   sketch profiles, or a whole sketch text picked once) with an
   engraving cutter or a chamfer mill: its tip runs along the middle of
   each stroke, as deep as the stroke is wide, and rises into sharp tips.
   **Start Depth** lowers where it starts, **Flat Depth** limits how deep
   it goes (wider parts get a flat floor, cleared by rings **Flat
   Stepover** apart; a pointed tip leaves ridges there and says how
   high), **Sharp Corner Angle** (160°) leaves flatter corners out,
   **Tolerance** (0.01 mm) is how far the fitted path may stray, and
   **Maximum Stepdown** cuts it in passes. Change the text's words, font
   or height and the V-Carve follows. It also takes sketch curves, such
   as an inserted SVG or DXF: an outline that crosses itself, an open
   chain, or overlapping outlines with a counter that could belong to
   either are left out with a note that says which repair to use (Merge
   Regions, Join Open Ends), and the other areas are carved; overlapping
   strokes are carved each within its own outline. Strokes narrower than
   the tip are left uncut and said so, a letter by its name and the
   text's height. Pick a sketch in the
   Browser to carve every closed area of it (holes and islands taken in
   turn), also what you draw in it later; for one layer of a DXF drawing,
   insert it with **One sketch per layer** and pick that sketch. Or type
   the words in the V-Carve's **Text** row (with **Font**, **Text Height**,
   **Text Angle**, **Alignment**) and pick **Place At**: a point, a
   planar face (its middle) or a straight or round edge the text runs
   along, read left to right. **Font** is the same font chooser as in
   Edit Text: it lists Droid Sans, the installed fonts and the font files
   of **Preferences › Fonts**, each with a preview, and **File…** selects
   any font file. Refer to
   [Text, fonts and QR codes](sketches.md#text-fonts-and-qr-codes). The
   design keeps the letters of a font file, so the V-Carve stays the same
   on a computer without the file; only new words ask for the file.
   **Edit as Sketch** turns the saved typed
   text into a sketch of its own and opens it; the V-Carve then follows
   that sketch.
   A wide flat floor is cleared faster and flat by end mills: each is a
   **V-Carve Clearance** operation of its own before the V-Carve (largest
   first, each with its own tool, feeds, tool change and **Stock to
   Leave** as its Allowance on the walls); the first pockets the floor,
   each later one only what the ones before it left, and the V-bit then
   finishes only what they left. **Corner Sharpen** runs the V-bit from
   the floor into each corner the round end mills left and up into the
   outline's corner. The V-Carve panel's **Clearance Tools** list the
   flat end mills of the setup's machine, largest first: tick the ones
   that should clear the floor, and **Finish** adds, keeps or deletes the
   V-Carve Clearances before the V-Carve to match, in one undo step (the
   ones that stay keep their feeds and Allowance). For a pointed V-bit
   with a Flat Depth the note about the ridges under **Flat Depth**
   offers an end mill of the machine (the largest flat end mill not wider
   than the V-bit): its **Use** button ticks it. Double-click a V-Carve
   Clearance in the Browser to edit it in its own panel: the **V-Carve**
   it clears for, **Tool** (flat end mills), **Stepover**, **Allowance**,
   **Maximum Stepdown**, the **Ramp** entry, heights and feeds; it has no
   picks, Top or Bottom (it cuts the V-Carve's areas from its Start Depth
   down to its Flat Depth). The fitted path uses arcs as well as lines
   where they stay within the Tolerance.
   **Inlay** cuts both halves of an inlay from the same areas. Add it in one
   setup with **Half** on **Pocket** for the base, and in another setup, with
   the same areas and lengths, on **Piece**. The piece is cut mirrored: turn
   it over left to right, as a page of a book, glue it into the pocket and
   saw or plane the rest off. **Pocket Depth** is how deep the pocket is,
   **Bottom Gap** (0.5 mm) the room for glue under the piece, **Surface Gap**
   (2 mm) the room for the saw between the two surfaces, and **Border
   Width** (10 mm) how far round the areas the piece's surroundings are
   cleared; saw off material beyond the border before you put the halves
   together. The piece is cut from solid material, so it needs a **Maximum
   Stepdown**. The V-bit has to reach the whole depth: the Pocket Depth, or
   for the piece the Pocket Depth less the Bottom Gap plus the Surface Gap;
   one that is too short is refused with the length it needs. **Clearance
   Tools** work as in V-Carve. With **Walls** on **Straight** a flat end
   mill cuts both halves: their corners are rounded to its radius, and the
   piece is smaller by the **Side Clearance** (0.1 mm) on each side. Use an
   end mill of the same diameter for both.
   **Texture…** scoops an area into many short strokes, as if carved by
   hand, with a ball end mill or a V-bit. Pick faces, sketch profiles, closed
   curves or a sketch in the Browser, or nothing for the stock's whole
   outline; islands are left out. Each stroke is
   between **Min** and **Max Cut Depth** (0.5 to 1.5 mm) deep and between
   **Min** and **Max Cut Length** (10 to 30 mm) long; **Stepover** is the
   distance between the rows, **Max Overlap** how much of a stroke may lie
   over the one before, and **Variation** how much that differs. The same
   **Seed** always gives the same strokes; type another number for another
   pattern. The cut stays inside the area, by the **Boundary Offset** if you
   give one, and strokes at the edge are made smaller to fit. Set
   **Strokes** to **Picked Curves** to cut one long stroke along each curve
   instead, for flutes. **Follow Surface** measures the depths from the
   body's surface, curved ones too, and **Skip Strokes in Air** leaves out
   strokes where earlier operations left no material.
   **Helical Bore** mills round holes and round pockets that no drill
   fits: pick holes' faces, round edges or sketch circles, or let
   **Selection Mode** find them by diameter, as in Drill. One operation
   takes holes of several sizes, each cut as wide as its pick and, with
   **Bottom** empty, to its own bottom (a sketch circle needs Bottom).
   The tool goes down each hole in a helix: **Pitch** is the most a turn
   goes down and **Ramping Angle** the steepest it goes; leave both empty
   for 3°. A hole much wider than the tool is cleared from the middle
   out, and **Finishing Pass** runs one more helix at the wall with its
   own stock and feed. The tool must be narrower than every hole. In a
   setup's **Make Hole Operations…** choose an end mill for holes no drill
   fits, and they are milled this way.
   For tapped holes **Make Hole Operations…** and the Drill panel choose
   the tap drill of the thread: for a straight thread its diameter less its
   pitch, for a tapered pipe thread (NPT, Rc) the drill the Hole panel
   fills in, such as 17.47 mm for 1/2-14 NPT. When a Drill operation's
   drill is too large for its holes, its row in the Browser is in the
   warning color and says so in its tooltip, and **Generate** and **Post
   Process** tell you. The operation stays as you made it: choose another
   tool, or tick **Accept Oversize** when the size is meant.
   **Trace** runs the tool along lines, open or closed: engraved lines,
   text, narrow slots. Pick sketch curves, edges, a sketch text or a whole
   sketch, or type a **Text**: it starts in a single-line font, one cut a
   stroke. With an engraving cutter or a chamfer mill set the **Line
   Width**, which says how deep the tip goes; with an end mill the **Axial
   Offset** or **Bottom**. **Sideways Compensation** cuts beside the line
   instead of on it. For flutes and engraved lines that taper away, set
   **Fade In** and **Fade Out**: over these lengths an open line slopes down
   from Top at its start and up again at its end, as you drew it, at one
   slope or, with **Fade Shape** Smooth, along an arc.
   **Thread Milling** cuts threads in drilled holes or on round bosses with
   a thread mill. Pick the holes' or bosses' faces: a hole or a boss with a
   thread in the model (made with **Hole** or **Thread**, here or in a
   linked design or library part) brings its own thread, for others choose
   the **Thread** and its **Size**, or give a diameter and a pitch. When you
   choose another thread than the model has, the panel says so, and **Use
   the Model's Thread** takes the model's. The depth comes from the
   thread and the insert's **Tip Radius**, as in Turn Threading. Drill the
   holes in an operation before it, or tick **Already Drilled**.
   **Deburr** breaks the part's sharp edges with a chamfer mill or a ball
   end mill, along level edges and up and down ramps in one cut. A ball
   breaks edges of any angle, also across a ridge and down steep slopes,
   and leaves the break slightly hollow. It needs no picks: every
   sharp edge the tool reaches from above is taken. Pick **Edges** to break
   only those, or all but those. Under **Edges to Break**, **Outside Edges
   Only** leaves holes and pockets, and **Hole Edges Only** takes the rims of
   round holes alone, also where they come out on a slope; **Exclude
   Circular Holes** leaves round holes by diameter. **Break
   Width** (0.5 mm) is how wide the break is seen from above. It keeps clear
   of the part beside an edge, of the setup's fixtures and of the holder,
   and Generate says which edges it left and why: upright corners, for one,
   and a slope too steep for the tool's angle, with the angle that would do.
   With a **lollipop mill** or a **dovetail mill** as its Tool it breaks the
   edges **underneath** instead, without turning the part over: the tool goes
   down the middle of a through hole, out under the edge, once round and up
   again, or down beside the part. Give the tool its **Neck** in the tool
   library, drill the holes to size in an operation before it (or pick the
   finished part as the Stock; stock left on a wall is in the head's way), and
   keep the table and the vise clear below the part: Generate says how far
   down the tool goes.
   Choose the **Tool** of the setup's machine: it offers the cutters the
   operation takes (flat and bull nose end mills; for Facing also face
   mills, such as a fly cutter; on a contour's line
   also engraving cutters and chamfer mills; for the finishing also ball
   end mills; any tool for Drill) and says what to add or choose when
   there is none or the chosen one does not fit. Rest Machining also
   needs its **Bigger Tool**, the larger tool that cleared the area
   before (usually the pocket's): it offers only tools larger than the
   Tool, starts with none chosen, and the operation is added only once
   one is chosen.
   A **face mill** does not cut at its center, so it must come down beside
   the stock: leave Facing's **Area** empty to face the whole stock, or pick
   an area that reaches the stock's edges. Where the cutter would come down
   into the stock, or into that of another copy of a toolpath pattern, the
   Facing is not generated and its message says what to change.
   The depths, heights, feeds and speeds left empty come from the stock,
   the setup and the tool, and on a mill each empty field shows the value
   it will take in gray, such as *Auto (−4 mm)* or *Auto (18000)*;
   hold the pointer over it to see where the value comes from. A field
   that cannot be worked out yet, such as Bottom before anything is
   picked, says *Auto*. Values take units: a feed of `40 in` is 40
   inches per minute, a depth of `-0.125 in` an eighth of an inch down.
   The heights are planes in the view, each with its name: drag the name
   to move the height, or click it to type the value (seen from straight
   above, only the click). The **Clearance Height** must be above the top
   of the setup's stock, also after a Facing has taken that top off.
   **Stepover** spaces the rows of Facing and the loops of Pocket.
   Adaptive Clearing has **Maximum Engagement** instead: the largest arc
   of the tool's edge in the material (empty: 45°). When a pocket cannot
   be cleared within it, a larger angle lets the tool take more at a
   time. **Optimal Load** sets the same as a width of cut instead (10 %
   of the diameter is 37°, 20 % is 53°). **Minimum Cutting Radius** keeps
   the tool from turning tightly in inside corners; their material is
   left for Rest Machining. **Transition Type** Smooth joins the cuts in
   arcs instead of sharp turns. **No-Engagement Feedrate** and **Lift
   Height** apply only to the moves between cuts that cut nothing: a
   faster feed, and the tool lifted off the floor. Adaptive Clearing
   also takes **Stock Contours** as a Pocket does, coming in from
   outside the stock; where the tool would have to come down onto uncut
   stock, the operation is refused and the place shown. Its
   **Direction** also offers **Both Ways**: climb, but where a cut back
   the other way saves going back over cleared ground, the tool cuts it
   back while staying down (with a Lift Height it keeps to one way).
   Rest Machining follows the walls and has no stepover.
   Pocket, Adaptive Clearing and 3D Roughing go down as their **Ramp**
   section says: **Ramp Type** Plunge, Zig-Zag or Helix, the **Ramping
   Angle**, and for a helix its **Helical Ramp Diameter** (empty: half
   the tool's diameter; a design that saved a helix radius shows it
   doubled, and OK saves it as that diameter). Adaptive Clearing adds
   **Minimum Ramp Diameter** (empty: a fifth of the tool's; an area too
   tight for a helix that size is left uncut and the operation's notes say
   so, instead of being plunged into), **Maximum
   Ramp Stepdown** (the most the helix goes down in one turn), **Ramp
   Clearance Height** (the helix or zig-zag starts that far above each
   level's top, at most at the Retract Height) and **Predrill Positions**
   (holes or points where the tool goes straight down instead).
   With **Rest Machining** ticked, Adaptive Clearing cuts only what the
   earlier operations, or a chosen one, left: for a smaller tool after a
   bigger one.
   On the Contour and Rest Machining **Entry** goes down by a plunge, a
   ramp or a helix; a contour can have
   **Lead In and Out** arcs and **Holding Tabs**; drilling can peck and
   use the controller's canned cycle. **Tab Layout** spreads the tabs
   **By Count** or **By Spacing**, or puts them **At Positions**: click
   under **Tab Positions** on the outline where each tab goes, and on a
   tab to take it out. An outline you do not click gets no tabs, and tabs
   that overlap or have no room are refused, not moved. **Tab Shape**
   **Flat** lifts the tool straight over each tab; **Triangular** ramps
   it up to the tab's middle and down again, which leaves less to cut
   off. A contour also cuts an open chain
   of edges (a curved end, one side of a part): **Outside** puts the tool
   on the side away from the part, **Inside** on the part's side, and
   **Tangential Extension** runs it on past both ends so that it starts
   and ends clear of the part. Beside an open chain every depth is cut
   the same way, back to the start through the air between depths; lead
   arcs and an extension that would run into the part (its bodies at the
   cut's depths, beside a chain cut Outside) are refused (Generate's
   message says so in words; with the pointer over the message the view
   marks the point where the tool would first cut in), and it goes
   down by a
   ramp or a plunge (not a helix). When the part's side cannot be told
   (a sketch line away from the part), cut it **On the Line**. Under
   **Passes** a contour can take the wall in several light passes:
   **Multiple Finishing Passes** with their **Number of Finishing Passes**
   and **Stepover** cuts that many passes beside the outline, the
   outermost first and the last at the wall; **Finish Feedrate** is the
   feed of that last pass alone (empty: the cutting feed); **Repeat
   Finishing Pass** runs it round a closed outline a second time, and
   **Finishing Overlap** runs it on past its start so the start leaves no
   mark. Left empty, they change nothing.

   A Pocket on a picked face cuts straight over the holes in that face
   and goes round what stands up on it. When a clamping screw or anything
   else stands in a hole, pick a sketch profile that leaves the hole out
   instead of the face; a screw that is a body among the setup's fixtures
   is found by the check before **Post Process**.

   A Pocket has the same **Passes**: with **Multiple Finishing Passes**
   the walls are cut with the side of the tool in passes of their own
   after the roughing, the last at the wall. **Order by Step** cuts the
   roughing at every depth first, then each finishing pass down through
   every depth; unticked, each depth is roughed and finished before the
   next. **Order by Depth** cuts several picked pockets level by level,
   every pocket at a depth before going deeper; unticked, each pocket is
   cut to its bottom before the next. A Contour and a Pocket also take
   **Finishing Stepdowns**: that many depths at the bottom are cut at the
   finer **Finishing Stepdown**, the depths above them evenly at the Step
   Down (empty: none). A Pocket's **Stock Contours** clears the picked
   area out to the stock where the part drops away: round bosses (pick
   the floor round them) and into open pockets, coming in from outside
   the stock. Its **Extension Method** says how an open pocket's open
   side runs out past the stock: **Tangent** along the walls' ends,
   **Closest boundary** straight to the nearest side of the stock, or
   **Parallel** square to the open side.

   A Contour and a Pocket can slow down where the tool is buried. Under
   **Feeds and speeds** give a **Slot Feedrate** beside the Feed per Minute:
   the feed where the tool cuts at its full width, as in a slot or the first
   cut of a pocket. **Feed Reduction** says where it applies: **Slots only**
   slows just those cuts, **By engagement** also slows corners and other heavy
   cuts, the more the deeper the tool is in material. Light cuts, plunges,
   ramps and finishing passes keep their feeds, and an empty Slot Feedrate
   changes nothing. MitCad knows the setup's stock and what this operation
   has cut; material that an earlier operation took away still counts as there,
   so after a roughing leave it empty. To see the slow spots before cutting,
   run **Simulate** and tick **Color by Feed** under **Display**: the cuts are
   colored by their feed, with the scale under the readouts.

   A contour's **Ramp Down the Contour** cuts each outline in one long
   ramp instead of passes at set depths, so that the tool never plunges
   or stops in the cut: it goes round and round a closed outline going
   down steadily (an open one back and forth, an even number of times),
   never steeper than the **Ramping Angle** and never more than the
   **Maximum Ramp Stepdown** a lap (empty: the Step Down), then once
   along it at the bottom to leave the floor flat. Beside an open chain
   (Outside or Inside) it goes down along the chain itself: the
   **Tangential Extension** and the lead arcs run level at the cutting
   feed, before the chain at the top and after it at the bottom. **Ramp Feedrate** is
   the feed of the laps going down (empty: the cutting feed), on the last
   finishing pass too; the **Finish Feedrate** is then the feed of that
   pass's lap at the bottom, which cuts the whole wall. It takes
   the place of Entry, which the panel hides while it is ticked, and it
   cannot have holding tabs. The view draws moves that go down along the
   way (ramps and helices) in their own color, apart from the plunges.

   Rest Machining cleans up after a roughing with a smaller tool. Its
   **Rest From** says what left the material: **Previous Operations**
   (the default: the material the earlier operations of the setup left,
   as the stock simulation cuts it), **Chosen Operation** (one earlier
   operation of the setup, its areas picked for you when you have none;
   a rest left without areas cuts the chosen operation's, and an empty
   **Bottom** shows their floor as its Auto value)
   or **Bigger Tool** (a tool assumed to have cleared all it could reach
   in the areas; what rest machinings made before this choice keep).
   From operations, it cuts only where material is left within its areas
   and down to its bottom: corners, a smaller or shallower roughing,
   material away from the walls; what was cleared is not cut again. It
   is marked out of date when an operation it follows changes or moves,
   and it fails with a message when that operation is suppressed,
   deleted, placed after it, in another setup, or fails itself.

   For freeform parts, these operations machine the bodies' surfaces
   (pick **Bodies**, none: the setup's, and a **Boundary** of edges,
   faces or sketch profiles the tool stays within, seen from above, none:
   the stock; click the larger edges round the area, and the smaller ones
   between them are added in a lighter color; **Close Boundary** adds what
   is still missing. A note says when the area is closed by edges you did not
   pick, and warns when they run down a wall and straight across a bay; point
   at it to see them. Right-click an edge and choose **Select Chain** for
   all the edges round it; set with **Tool Containment** whether the whole
   tool stays inside the boundary, its center goes up to it or the tool
   goes past it): **3D Roughing** clears the stock level by level with a flat or
   bull nose end mill, leaving the **Radial (wall) Stock to Leave** on
   the walls and the **Axial (floor) Stock to Leave** on the floors
   (empty: as much as on the walls; **Adaptive Clearing** keeps the
   tool's engagement even). **3D Adaptive Clearing** is the same operation
   set up for that: it cuts deep first, then with **Fine Stepdown** back up
   in small steps where slopes left material, and with **Wide Where
   Shallow** takes half the tool's width where a level is under a tenth of
   the tool deep. Areas too narrow for the tool are left for a smaller one,
   and the operation's notes say so;
   **Raster Finishing** runs parallel passes at the **Pass Angle** with
   the tool resting on the surfaces, and **Waterline Finishing** runs
   round the bodies at levels, a **Step Down** apart. A ball end mill
   suits the finishing. For fine relief carving, Raster, Waterline and Round
   Finishing and 3D Roughing also cut with a tapered mill whose **Tip** is a
   ball: its sides stay off steep walls as its ball does, and an empty
   **Stepover** goes by the tip's diameter. Give Raster Finishing a **Steepest Slope** and
   Waterline Finishing the same angle as its **Shallowest Slope** to
   finish the flatter areas by passes and the steep walls by waterlines.
   **Slope Finishing** does both in one operation: level passes round the
   surfaces steeper than the **Split Angle** (30° when empty), and on the
   flatter ones loops that follow their outline (**Shallow Passes**:
   **Scallop**) or straight passes (**Parallel**). The **Cusp Height**,
   how high the ridges between the passes may be, gives both spacings.
   **Overlap** is how far the passes run on past the border between steep
   and shallow (three stepovers when empty). At the top of a wall only the
   shallow passes run on, so that the ends of the level ones leave no marks
   there; with **Steep Only** the level passes run on there too. The
   tool stays down between passes where it can, and lifts no higher
   than it has to over ground it has already cut. Where the part is round
   the program has arcs (G2 and G3) in place of many short lines.
   **Exclude Flat Areas**
   leaves the level floors to Horizontal Finishing, and **Contact Only**
   leaves out the passes that would only roll over a sharp edge. **Surfaces to
   Cut** takes only the steep or only the shallow ones, **Slope From** and
   **Slope To** only the slopes between them, and **Priority** says
   what comes first. **Avoid Faces** are faces the tool stays away
   from, by the **Avoid Clearance**; the Retract Height must be above
   them, and of a clamp pick the top and the sides, as only the picked
   faces are avoided. It cuts everywhere, whatever the
   roughing before it left: Generate and Post Process say when more
   stock than half the tool's diameter stands in its way, and where the
   most is. Rough again there (in a pattern, with a roughing in the same
   pattern), and watch it in Simulate first. **Steep: Spiral** goes down
   round the walls in one spiral instead of level by level.
   Waterline Finishing's **Descent** says how it goes down the walls:
   **Constant Z** (the default) cuts one level after another, and
   **Ramp** goes round and round each wall going down steadily, so that
   no marks are left where levels start. The ramp is never steeper than
   the **Ramping Angle** and never goes down more than the **Maximum Ramp
   Stepdown** in a lap (empty: the Step Down); **Ramp Feedrate** is its
   feed (empty: the cutting feed). The tool goes down beside the wall,
   moves in to it, and runs once round level where the ramp ends. Where a
   wall splits in two or walls join on the way down, and at a ledge, the
   ramp ends, the tool lifts, and each wall below gets a ramp of its own.
   With a Shallowest Slope or a Boundary the tool lifts over the
   stretches it leaves out.
   To finish only one part of a body, such as a bowl cut into a block,
   pick its faces as the Boundary: curved and sloped faces are taken as
   the area they cover seen from above, so no sketch needs to be drawn
   round them. Faces that meet make one area, machined in one run; a
   vertical wall covers nothing seen from above.

   **Horizontal Finishing** finishes the flat floors, shelves and tops of
   the part, each at its own height, with a flat or bull nose end mill;
   use it after 3D Roughing, as it cuts what is left over each floor in
   one pass. It finds the level areas by itself. Under **Areas**, pick
   level faces to finish only those, or a sketch profile to keep the
   tool's center inside it. The tool keeps the **Radial (wall) Stock to
   Leave** off the walls, stops where a fillet at a floor's edge begins,
   and runs out over an edge where the floor ends at a drop. The **Axial
   (floor) Stock to Leave** leaves something on the floors too (empty:
   none). A floor too narrow for the tool is left as it is, and the
   operation says so.

   For round shapes (domes, bowls, bosses, lenses, wheels) use **Round
   Finishing**. Its **Pattern** is a **Spiral**, one continuous pass
   without the turns and lifts of parallel passes, or **Radial**, passes
   along radii that thin out near the center. The passes run round the
   Boundary's center; to use another one, pick a point, a vertex or a
   round edge as the **Center**. **Pass Order** runs from the center out
   or from the edge in, and **Direction** chooses climb or conventional
   milling. The **Stepover** is the distance between the spiral's turns.
   With Radial it is the distance between the passes at the outer edge, or
   at the **Stepover Radius** when you give one. Pick the dome's or bowl's
   faces as the Boundary: the spiral then ends with a full turn along
   their edge. A Radial finishing lifts the tool between passes, as each
   one is cut in the same direction.
4. **Generate** computes the toolpaths. When that takes a while, a small
   card beside the operation in the Browser says which one is computed and
   for how long, with **Cancel** (or Esc). The view turns, pans and zooms
   meanwhile; anything else waits until it is done. The view draws them: rapids
   dashed, cuts solid, the moves down into the material in their own
   color, an operation out of date dotted and gray. The operation
   selected in the Browser, or edited in its panel, is drawn thicker in
   the selection's color. When the machine cannot do something (a speed
   or feed beyond its limits, the tool running into a clamp), the status
   line says so. For a mill, an assigned machine enables the speed and feed
   checks. Generate tells you when travel and keep-out checks were skipped
   because the work zero's machine position is missing.
5. **Simulate** plays a setup's toolpaths back: drag the slider or click
   **Play**; the tool is drawn where it is. It plays the setup selected in
   the Browser. In a design with several setups it asks which **Setup** to
   play when none, or more than one, is selected. While it shows the stock
   as cut, the uncut stock steps aside; it comes back when Simulate closes.
   When the playback takes a while to prepare, the same card as for
   **Generate** shows, and the view stays free.
   Simulate belongs to its design: opening another design in the same
   window, or closing the design, closes it, and the next design opens
   without it.
   - Simulate warns when a mill cuts a piece all the way round and
     through with nothing holding it, with the piece's size, its place and
     the operation that frees it. It checks the whole setup, so it also
     finds tabs that a later operation cuts away. Add **Holding Tabs**, or
     leave a thin skin under the piece. You can go on without either when
     a vacuum table, tape or screws hold it. A tab narrower than the
     simulated stock's detail can be missed: choose a finer **Stock
     Detail** under **Display**.
   - **Next Move** takes the tool to the end of the move it is on, or of
     the next move when it is at an end. It pauses Play, goes on into
     the next operation and stops at the last move. An arc is one move,
     also on a lathe, where the toolpath draws it as short lines.
   - Under the slider, **Work offset** (G54 to G59; after a hand-over
     to the sub-spindle the hand-over's), **Tool tip** (the tool tip in
     that work offset's coordinates and the program's units; on a lathe
     X as a diameter), **Spindle speed** (on a lathe at constant surface
     speed the speed at the tool's diameter there) and **Feed** (per
     minute, or per revolution on a lathe; *Rapid* on a rapid) follow
     the slider, Play and Next Move.
   - **Estimated run time** adds up the time of the setup's moves at
     their feeds and the machine's rapid rate. It leaves out
     acceleration, tool changes and the controller's own time; when an
     operation could not be simulated it says the estimate is partial.
   - **Playback speed** sets how fast Play goes, from 0.1× to 10×; 1× is
     the pace Simulate always had. A change takes effect while playing.
   - **Show** turns the **Tool**, the **Holder and spindle** (a mill's
     spindle nose from its machine, a lathe's turret and sub-spindle),
     the **Machine zones** and the **Stock** on and off, also while
     playing. With **Stock** off neither the stock as cut nor the uncut
     stock is drawn, so the tool can be compared with the design's
     bodies and sketches, which keep the visibility the Browser gives
     them.
6. **Post Process…** asks for the setup, the controller and the units
   (the setup's by default) and the file to write; its type is the
   controller's (`.nc`, `.gcode`, `.tap`, `.ngc`, `.cnc`). The dialog repeats that
   CAM is highly experimental; check the program before it cuts.
   To post only some operations (a finish run again after measuring, one
   new operation), right-click an operation in the Browser (with others
   of its setup selected, all of them) and choose **Post Process…**: the
   program has only those, each with the same moves as in the whole
   program and its own tool change and spindle start. Those moves follow
   what the setup's earlier operations cut, so run those first: the
   dialog warns when earlier operations are left out, and the program's
   name says so (`SETUP 1: TURN FINISHING 1 ONLY (AFTER 2 EARLIER
   OPERATIONS)`). A lathe finish posted without its roughing is written
   as moves. A lathe setup that hands the part over to the sub-spindle is
   posted whole.
   To get a program of its own for each tool, tick **Split output by
   tool**: for a machine that cannot go on after a stop for a tool change,
   or when you set the Z zero for each tool yourself. You choose the folder
   and one name; MitCad adds the number and the tool, so *Part* becomes
   `Part_01_T10.nc`, `Part_02_T15.nc` and so on. Run the files in the order
   of their numbers: change the tool, set its Z zero, keep X and Y, start
   the next one. Each is a whole program with the same work offset and the
   start and end of your controller's post, and its first lines name its
   operations. The files follow the order in which the setup first uses each
   tool. A tool that is used again later has all its operations in its one
   file, and a file moves behind another one when it needs what that one
   cuts, by the rules of **Sort by Tool**. When no order works, MitCad names
   the operations in conflict and writes nothing. All programs are checked
   before the first is written. Manual G-code at the start of the setup is
   at the start of every file. The files have no setup sheet (right-click
   the setup for one), and a lathe setup is not split.

**The setup sheet.** Right-click a setup in the Browser and choose
**Setup Sheet…** for a page to print for the operator; **Setup Sheet (All
Setups)…** on the CAM folder's right-click makes one of the whole job, and
**Post Process…** writes it beside the program while **Write the Setup
Sheet** is ticked. The sheet is in the setup's **Program Units** and says
so at its top, so its numbers are the ones on the control; a tool named
in the other unit keeps its name. It names the part by what you have
written in its **Property Sets** and the design's properties: part number,
revision, description, quantity, project and author, whatever of them there
is, with the material the setup cuts. When that is another than the part's
own material, the sheet says so. A setup of several components, or a
nest's sheet, lists each part with its number and how many of it there
are. Every page has the design's version, or **Design not saved**, beside
the program's code: save the design first and an old print is easy to tell
from a new one.

**Sanity Check.** Before you post, right-click a setup and choose **Sanity
Check** (or open the setup and click it under **Before Posting**). One
report opens, and nothing in the design changes. At its top is what needs a
look: toolpaths that are out of date, failed or were never generated, an
operation with another coolant than the rest, a coolant that does not go
with the material, plunges into solid stock, stock left on the part and
pieces that come loose. **Not checked** means just that: MitCad could not
judge it, so look yourself. Below are the stock and its work zero, the
heights the tool travels at, each operation from the top and the front, the
tool changes and the time. **Save…** keeps the report as one web page you
can send or print.

Run **Sanity Check** again after **Post Process…**: it reads the file you
saved and shows every line that is not as in the program you checked, for
example after a changed feed, other units or an edit by hand. MitCad
remembers the checked program until you close the design. The same lines do
not mean that the program is safe: simulate it and run it with care, as
always.

**A post of your own.** A MitCad update can change what a controller's
post writes. To keep a post you have proven on your machine, choose its
controller in **Post Process…** and click **Save as My Post…** (or click
it beside **Controller** in **Machines and Tools…** › **Edit Machine…**,
which then makes it the machine's controller): MitCad copies the post of
any controller, MillenniumOS and Estlcam included, and you can change its
header, tool change, the move to the tool change position (G28, G30 or a
rapid to a machine position; on a lathe the lathe's own G30 or a rapid),
the spindle and coolant codes (leave a code empty when your controller
has no such command), the dwell for the spindle's spin-up, the tool
numbers the tool change takes, the end of the program, comments, line
numbers and how many decimals the numbers get. A copy of MillenniumOS
keeps its tool table and the probing of the work zero (written where the
header says `{tool_table}` and `{probe}`); a copy of Estlcam keeps its one
work zero and the notices that say which units to set; a copy of RichAuto
DSP keeps what its controller does not take (**Programs in millimeters
only**, **No stop for a tool change by hand**, **Helix turns as short
lines**), and so does a copy of the TwoTrees TTC6050's (**No tool
changer**, **No dwell**, **End above the work zero**). A copy of Centroid
CNC12 keeps its tapping cycles, its dwell limits, its **Work offset per
copy** for patterns and its rise to the machine's **Tool Change Height**,
written `{change_z}`. When MitCad has no
post for your controller, choose **Generic G-code** in **Start from** at the
top of the window, a plain post to fill in from your controller's manual.

On a mill you can also change the file extension, how comments are written,
whether arcs and full circles are written as arcs, and how your controller
drills: **Drilling cycles** is **None** (every move written out), **Modal**
(one cycle for all holes with G98 or G99, ended by G80) or **Per hole** (a
whole line at each hole), and below it stands the line of each cycle. A
second line there is what a modal cycle writes at each later hole; a
drilling cycle without one writes the hole's X and Y. **Tap (G84)**
and the rows after it hold the tapping lines, for a floating holder and for
**Rigid Tapping**; a post without a line for a tap refuses to post it, as
a tap written as plain moves would break. **Operation start** and
**Operation end** are written around every operation, with values such as
`{operation}` (its name), `{tool}` and `{rpm}`; they may not move the tool.
Rest the pointer on a row to see the values it takes. Check a new or changed
post in the air before you cut with it.

To share a post, choose it in **Controller** and click **Export Post…**.
**Import Post…** adds one from such a file and chooses it; a file from a
newer MitCad, or for the other kind of machine, is refused and nothing
changes.

On a mill,
**First move up** is the move before the first tool change (empty: up to
the safe height); tick **Disabled** beside it when your controller's tool
change brings the spindle up by itself and the program should move
nothing before it. **Tool length offset** holds the offset's lines; when
your offset block also moves Z to a clearance (`G43 H{tool}
Z{clearance}`), type that height in millimeters in **Length offset
height**: the first tool then goes across to its first cut at that height
and only then down, without stopping at the safe height first. **Save** keeps it
in the design (and in your machine library); it is then listed as
*Name (My Post)* in **Controller**, here and in **Machines and Tools…** ›
**Edit Machine…**, where a machine can take it as its controller. Later
updates never change what your post writes. If an update can no longer
write it, or the design does not have it, MitCad says so and writes
nothing; the machine keeps it as its controller.

**When a program comes out different.** MitCad remembers the program
you last wrote for each setup, in the design. When you post the setup
again with the same toolpaths, controller, units and settings but the
program comes out different (a MitCad update changed the post), **Post
Process…** shows the changed lines first: **Write Anyway…** goes on to
save the file, **Cancel** writes nothing. A first post or the same
program writes at once; when the toolpaths or your choices changed,
the program is written and the status line says what changed. Only a
file written becomes the program the next post is compared with.

On Makera's **Carvera**, `M6` changes the tool from the machine's tool
changer and measures it, so the tools are numbered 1 to 6 as the
changer's slots. On the **Carvera Air** the same command stops at the
change position for you to change the tool, then measures it; the
program says which tool comes next before each change. Both machines
blow air (choose **Air Blast** as the **Coolant**) and have no flood or mist
coolant, and their spindle turns clockwise only. A program ends at the
machine's clearance position. The optional 4th axis is not written.

For **Estlcam**, choose Estlcam as the machine's **Controller** (or in
**Post Process…**) and open the `.nc` file in Estlcam's CNC controller.
Estlcam takes the units from its own settings, so the program starts with
a note of its units (millimeters and mm per minute, or inches and inches
per minute): set Estlcam to the same before you run it. Estlcam has one
work zero, set in its controller, so the setup's **Work Offset** must be
G54; the program ends at the safe height. Estlcam names the first
tool and changes each later one with its own tool change, which goes to
its tool change position, waits for you and measures the new tool when a
tool length sensor is set up. Set the spindle's start delay in Estlcam's
settings: the program does not wait for the spindle itself. The spindle
turns clockwise only, and Estlcam's first output is the coolant: choose
**Flood** or **Off** as the **Coolant**.

For a **Haas mill on the classic control** (the one before Haas's Next
Generation Control), choose **Haas pre-NGC** as the **Controller**. To
start from MitCad's example Haas Mini Mill, open **Machines and Tools…**,
click **Import from Library…** and choose *Haas Mini Mill (pre-NGC)
(haas_pre_ngc), MitCad example, version 1*: the design gets its own copy, which you
edit like any machine and can save into your library. Before you cut,
check it against your mill: the travel, the spindle's speeds, the fastest
cutting feed, the tools in the carousel with their numbers (the length
offset H is the tool's number), your vise and clamps as zones, and the
control's Setting 9 (Dimensioning), which must match the program's units.
The program is numbered `O1000` (rename it on the control if another
program has that number), every number has its decimal point, and a move
across in X and Y together is written as a straight `G1` at the machine's
fastest cutting feed, because the control's rapids do not move in a
straight line; so the fastest cutting feed must not be more than your
mill's. Use **Flood** or **Off** as the **Coolant**.

For a mill or router on a **MASSO G3** or **G3 Touch** controller, choose
**MASSO G3** as the **Controller** (or in **Post Process…**) and load the
`.nc` file on the controller. Each tool change is `T M6`: MASSO stops for
you to change the tool by hand, or changes it with its tool changer, and
takes the tool's length from its tool table or measures it with its tool
setter, so the program writes no length offset. Number the tools 1 to
100, as in MASSO's tool table. Dwells are in milliseconds, as MASSO reads
them. Use **Flood**, **Mist** or **Off** as the **Coolant**: MASSO has no
command for air blast. A drilling that uses the controller's canned
cycle is written as MASSO's `G81`, `G82`, `G83` or `G73`.

For a mill or router on **Centroid CNC12** (an Acorn, AcornSix, AllIn1DC,
Oak or Hickory board), choose **Centroid CNC12 (Acorn)** as the
**Controller** (or in **Post Process…**) and load the `.nc` file on the
control.

- Home the machine first. Before each tool change and at the end the program
  goes up to the machine's **Tool Change Height (machine Z)**, zero when
  empty.
- Each tool change is `T M6`: the control asks you for the tool, or runs its
  changer. The program then takes the tool's length from the control's
  library, so number the tools 1 to 200 as they are there and measure them.
- Leave bit 0 of the control's parameter 2 clear, its default: arc centers
  count from the arc's start.
- Tick **Rigid Tapping** only when rigid tapping is set up on the control (it
  needs a spindle encoder). Untick it for a floating tap holder.
- A spin-up time or a **Dwelling Period** is 0.01 to 327.67 seconds.
- Use **Flood**, **Mist** or **Off** as the **Coolant**: there is no command
  for air blast.

For a router with a **RichAuto DSP** hand controller (A11, A15, A18, B11,
B15, B51, B55, B57 or B58), choose **RichAuto DSP** as the **Controller**
(or in **Post Process…**) and copy the `.cnc` file to the controller's USB
stick. First set the controller, in *Auto Pro Setup*, *G Code Setup*: as
delivered it ignores the program's feeds, speeds, tools and work offset.
Set *F Read*, *S Read*, *T Read* and *Read G54* to read them, and leave
*AbsCntr* Off. Each program starts with a reminder.

- Keep **Program Units** at **Millimeters**; the design may be in inches.
- If you change tools by hand, post a program per tool: the controller
  cannot stop a program for you to change the tool. Select the operations
  of one tool in the Browser, right-click them and choose **Post
  Process…**. Set the Z origin again after each change. With a tool
  changer or several spindles, choose **The controller's** as the machine's
  **Tool Changer**: then one program changes the tools by number.
- Use **Flood** or **Off** as the **Coolant**.
- Drilling is written as moves, and the program ends at the safe height,
  not at the machine's park position.

For a **TwoTrees TTC6050** with its own controller, open **Machines and
Tools…**, click **Import from Library…** and choose *TwoTrees TTC6050*: the
design gets its own copy, with **TwoTrees TTC6050 GRBL_ESP32** as its
**Controller**. Check its values against your machine and add your tools.

- Post a program per tool: the touch screen cannot go on after a stop for a
  tool change. Select the operations of one tool in the Browser, right-click
  them and choose **Post Process…**; a program that needs a second tool is
  refused.
- Set X, Y and Z zero in G54 for the first program. Each program ends above
  X0 Y0 at the setup's **Safe Height**, so for the next one you change the
  tool, set only Z again and start it. Keep the setup's **Work Offset** at
  G54.
- The way back to X0 Y0 must be clear of the stock and the fixtures at the
  Safe Height, or the program is refused. Set the work zero's machine
  position in the setup to have the machine's travel checked too.
- The program never waits: this controller ends a program at a dwell. Leave
  a drilling's **Dwelling Period** at 0, and check that the spindle reaches
  its speed before the first cut, with a program run above the work.
- Use **Flood** or **Off** as the **Coolant**, and tools that turn clockwise.
- MitCad has not run this post on the machine itself. Run each new program
  without a cutter first.

In the Browser, the **CAM** folder lists the setups with their
operations in order. An operation's icon shows its state, its tooltip
says it in words: up to date, out of date, not generated or suppressed.
An operation that Generate could not compute is shown in red, its
tooltip says why (a tool no longer in the machine's library, nothing to
cut); the mark goes when you change what it depends on or generate it
again successfully, and the status line says how many failed. A setup
that cannot be computed at all is shown in red too, its tooltip says
why: its work zero or stock cannot be found, or it has no machine to
take its tools from (choose one in its panel).
Double-click a setup or an operation to edit it in its panel. Choose
another **Setup** in an operation's panel and it goes there, last, with
your other changes, in one undo step; **Tool** then lists the tools of
that setup's machine. The right-click menu has **Edit**, **Generate**,
**Suppress**, **Move Up**, **Move Down** and **Delete** (a setup also
**Simulate** and **Post Process…**); drag an operation onto another to put it there, or onto a
setup to move it to the end of that setup. An operation's menu also has
**Duplicate**: a copy with the same tool, inputs and values comes right
below it, named with " (2)" (" (3)" when that name is taken), ready to
change; it is not generated until you generate the setup, and one Undo
takes it away. A setup's eye shows and hides
its toolpaths and its stock; the design keeps it, and Undo takes it back.

Faces, profiles, edges and points picked inside a placed component are
machined where that placement puts them. A component placed twice is
picked in the placement you want: the same face picked in each placement
is two outlines.

#### Several parts from one program

A **toolpath pattern** cuts operations again at more places: clamp several
blanks, and one program makes a part from each. The toolpaths are generated
once; change an operation and every copy changes.

1. Select the operations in the Browser, right-click and choose **Add to New
   Pattern** (or **New Pattern** on the CNC tab). They must be of one milling
   setup and stand together in it. Operations outside the pattern cut the
   first part only.
2. Choose the **Placement**:
   - **Directions**: a row of copies along **Direction 1**, the setup's work X
     or Y or a **Picked Direction**: a straight edge, a sketch line, an axis,
     or a flat face, whose normal it goes along. **Flip** turns it round. Give
     the **Quantity** and the **Spacing**; an empty spacing is the stock's size
     plus 10 mm. **Second Direction** makes a grid.
   - **Axis**: copies round a round edge, a cylinder's face, an axis or a
     point. Give the **Quantity** and the **Total Angle**, 360° for a full
     circle. With **Rotate Copies** each copy is turned about the axis; without
     it the copies only move, for blanks all clamped the same way round.
3. The view shows every copy with its stock's outline while you change the
   values. A warning says when the stocks overlap. Click **OK**.

The operations as they are count as the first copy. Copies follow the model:
when the picked edge turns or the picked axis moves, they go along, and only
the program is out of date, not the toolpaths. When the picked geometry is
gone, the pattern says so and its operations are not generated until you pick
again. A direction lies across the work Z and an axis along it; a slanted one
is refused.

A quantity takes a parameter or an expression as a spacing does, such as
`plates` or `plates / 2`; it must come to a whole number. On the **Order**
tab, under **More** in the one list,
**Skipped Copies** leaves copies out by their numbers, such as `3, 5` where a
clamp stands, **Operation Order** says whether each operation is cut on every
copy before the next one, and **Work Offset per Copy** gives each copy a work
offset of its own, for copies that are not turned.

**Simulate** shows every copy cut, **Post Process…** writes them all or the
ones you choose. Double-click the pattern in the Browser to change it;
**Delete** takes the pattern away and leaves its operations, cut once.

#### Turning on a lathe

A setup whose machine is a lathe turns its bodies about the spindle
axis: the setup's **Z Axis** (a cylindrical face or an axis; without
one, the design's Z through the middle of the bodies).

1. **Machines and Tools…** › **New Machine…**: choose **Lathe** as the
   **Kind**. The lathe starts on a turning controller with a 12-station
   turret and a 160 mm chuck, and **Edit Machine…** opens on it. Its
   travel is in the lathe's axes: **Travel X** is how far the tool moves
   away from the spindle axis (a radius), **Travel Z** how far it moves
   along it. Set the **Turret Stations**, the **Chuck Diameter** and the
   **Chuck Length** (how far the jaws reach out along the spindle).
   Tick **Tool change position by G30** when the lathe's controller has
   its own tool change position (its G30 position, set at the machine).
   The program then goes there by G30 before each tool change and at
   the end, instead of moving to the setup's tool change position. MitCad
   does not know where the G30 position is: it still checks and draws
   the setup's tool change position, so set that near the G30 position.
   At the machine, make sure the G30 position is clear of the chuck and
   the part for every tool, and that the tool can get there from where
   each operation ends.
2. **Add Tool…** on the lathe offers the lathe's tools: **Turning tool**,
   **Boring bar**, **Grooving tool**, **Parting tool** and **Threading
   tool**. The **Turret Station** is the tool's number, and its offset
   number on the controller unless you give the tool an **Offset Number**
   of its own beside it (1 to 99; **Same as station** leaves it out):
   station 3 with offset 13 is written `T0313`. Give the
   **Nose Radius** of the insert, the **Width** of a grooving insert or
   a parting blade, the **Thread Angle** of a threading insert (with the
   **Tip Radius** of a partial-profile insert; empty for a full-profile
   one), and
   **Cuts in a bore** for grooving and threading inside. **Holder Size**
   (a boring bar's **Bar Diameter**), **Depth of Cut** and **Overhang**
   left empty take the usual values. **Save to Library** keeps the lathe
   with its turret, chuck and tools for other designs.
   A turning tool or boring bar also has its **Insert and holder**, beside
   the other fields: the **Insert Code** (an ISO insert code such as
   `CNMG 120408`, giving the insert's shape, size and corner radius), the
   **Holder Code** (an ISO holder code such as `PCLNR 2525 M12`, or a
   boring bar's such as `S25S-PCLNR 12`), and the **Insert Angle**,
   **Approach Angle** and **Hand** for a tool without codes or to change
   what the codes give. An empty field takes the code's value, which it
   shows as a hint; so does an empty **Nose Radius**, which then follows
   the insert code's corner radius, while a nose radius you type stays
   when the code changes. **Back Angle** (180° less the approach and insert angles) is
   the steepest wall falling towards the chuck that the tool can follow
   down, and the picture shows the insert on its holder from the
   controlled point, a boring bar on the bore's side and a left-hand tool
   facing the other way. A holder that does not take the insert's shape,
   or a code MitCad cannot read, is named in words. **Use Code Values**
   clears what you typed over the codes. Tools without an insert work as
   before.
3. **New Setup** on the lathe: the stock is a bar, its **Side Margin**
   on the radius, the **Top Margin** in front of the part's face and the
   **Bottom Margin** behind its back. To use a bar of a catalog size,
   give its **Bar Diameter** and **Bar Length** instead: the diameter
   takes the place of the side margin, and the length runs from the bar's
   face (the top margin in front of the part's face) towards the chuck in
   place of the bottom margin. Either may be left empty to keep its
   margin, and both can be parameters or values with units. The bar keeps
   its size when the part changes; a bar thinner or shorter than the part
   is named in words. While New Setup or Edit Setup is open, a setup that
   cannot be machined as typed (a bar too thin or too short, no spindle
   axis found, a stock that does not reach the spindle axis) shows a
   warning under the inputs saying why ("This setup cannot be machined
   yet: …"); it follows the inputs and goes when the problem is fixed.
   **OK** still keeps the setup, so you can fix it later: its row in the
   Browser is then red, its tooltip says why, and the message band says
   the same with the setup's name. With **A body** as the stock, the
   body's own size counts. **Stock Bore** makes the stock a tube; under **Lathe**, the
   **Program Number**. **Work Zero** on a lathe is where Z is zero along
   the spindle axis (X is zero on the axis): **Front of the part** (the
   default), **Front of the stock** (the bar's face, the Top Margin in
   front of the part), **Back of the part** (its end towards the chuck),
   or **A point or face picked**: a vertex, a point, a circular edge's
   center, or a flat face or plane across the spindle axis. **Origin Z**
   is the Z that place has, as you would set it at the machine: 0 makes
   it Z 0; Z grows away from the chuck, so -50 puts Z 0 50 mm in front
   of it. The stock, the toolpaths, the simulation and the program all
   follow the work zero.
   For a second operation, with the part turned round
   in the chuck, tick **Reverse Z** under **Z Axis**: Z then points the
   other way along the spindle axis, so the part is turned from its other
   end. That end becomes the part's front: the work zero goes there
   unless you pick one, the **Top Margin** is in front of it and the
   **Bottom Margin** behind the other end. The toolpaths, the program and
   Simulate all follow it.
4. The **Turning** operations: **Turn Facing**, **Turn Roughing**, **Turn
   Finishing**, **Turn Drill**, **Grooving**, **Parting Off** and
   **Threading**, each
   with the lathe's tool its kind and **Side** need. **Generate**,
   **Simulate** and **Post Process…** work as for milling; the toolpaths
   are drawn in the plane through the spindle axis, and Simulate shows
   the turned stock. **Surface Speed** is in meters per minute, and in a
   design in inches in feet per minute.
   **Turn Drill** drills a hole on center with the drill standing still
   and the part turning; the drill must be set so that X0 is on center.
   Its **Depth** is the full diameter's, the point goes deeper, unless
   **Depth to** says **Tip**. **Generate** and **Post Process…** say it
   when the spindle turns counterclockwise, which only a left-hand drill
   cuts with, and when the drill comes out behind the stock: look then
   that nothing in the chuck's bore is in its way. A solid bar can be drilled and then bored:
   **Turn Roughing** and **Turn Finishing** on the **Bore** side start in
   the drilled hole.
   In a milling setup **Drill** and **Make Hole Operations…** know the
   threads of the model's holes, also in linked designs, library parts,
   mirrored parts and scaled copies, and tap them. **Same Thread** in Drill
   takes every hole with the picked one's thread. A design saved with an
   earlier version may find more holes that way: the operation then says how
   many it finds now and found before, so check them before you generate.
   With **Cycle** on **Tapping** (or a tap chosen as the tool) it taps
   the drilled hole: type the **Depth** of the tap's end and, if you
   like, the **Spindle Speed**; the feed and the way the spindle turns
   come from the tap. Generate warns when no hole was drilled before it,
   or one too narrow or not deep enough, and makes it all the same. For a
   hole with a tapered pipe thread (NPT, Rc) on the part's axis it goes by
   the drill the Hole panel fills in, such as 17.47 mm for 1/2-14 NPT,
   unless the tap has a **Tap Drill** of its own. Leave
   room below the thread: the spindle, and the tap with it, runs on a
   little as it stops. Tapping is written for LinuxCNC lathes (`G33.1`),
   which need a spindle encoder with an index; other lathe controllers
   refuse it. Run the first one in the air in front of the part.
   In **Threading**, pick the threaded face to fill **Z Start**, **Z
   End** and **X1 Start Diameter** from it, and choose a **Standard** and
   a **Size** under **Thread** to fill **Pitch** and **X1** from the
   thread table; either order works, each keeps what the other filled,
   and every value can still be changed before OK. A face with a thread in
   the model fills the thread too: **Standard**, **Size**, **Pitch**,
   **Side** and the **Spindle** direction for a right- or left-hand thread;
   what you typed before the pick stays. When the operation's thread is not
   the model's, the panel and the operation in the Browser warn you, and
   **Use the Model's Thread** takes the model's. If the thread changes in
   the model later, the operation is out of date. Right-click
   **Standard** and click **Make Default** to start each new Threading
   with it, at its first **Size** or the **Size** you make default the
   same way, with **Pitch** and **X1** filled. **X2 End Diameter**
   left empty is X1 for a straight thread, and for a taper pipe thread
   (NPT, R, Rc) 1:16 larger towards the chuck (smaller into a bore) over
   the Z span; type a value to cut another taper. **Insert Tip Radius**,
   above Thread Depth, is the threading insert's tip radius for this
   operation: a partial-profile insert's small tip cuts deeper for the
   same thread. Left empty it is the tool's (a full-profile insert when
   the tool has none); a typed value applies to this operation only and
   leaves the tool library as it is. **Thread Depth** left
   empty is the standard thread's depth (else the pitch's) for its form
   and the insert's tip radius; the empty fields show what will be used.
5. **Manual G-code** for what no operation computes, such as pulling the
   bar forward after **Parting Off**: in the setup (**Edit** on it),
   **Add Manual G-code** under **Manual G-code** adds a block; give it a
   **Name**, choose the operation it comes **After** (or **Program
   start**) and type the lines into **G-code**. A setup has as many blocks
   as it needs: ▲ and ▼ change their order, ✕ removes one. The Browser
   lists each block under its setup after the operation it follows;
   double-click it to edit, select it and press Delete (or **Delete** in
   its menu) to remove it, or drag it to another place among its setup's
   operations: a line shows where it goes, and it then follows the
   operation above that line (dropped on the setup's row, it comes first,
   at the program's start). A block stays in its own setup. The setup
   keeps the blocks, so the program can be posted again without editing
   the file.
   **Post Process…** writes them as they are between `(MANUAL CODE
   BEGIN: …)` and `(MANUAL CODE END)` comments. Before them the program
   stops the coolant and the spindle and takes the tool to its change
   position, with the last operation's tool still indexed; after them it
   sets the modes and the work offset again and stops the coolant and the
   spindle, and the next operation starts with its tool change, its
   spindle and its coolant. Simulate does not show what the lines do, and
   the check that reads the written program back passes over them. Lines
   the control would not run as a part of the program are refused with
   their number: the program's end (M2, M30), a tape mark (`%`), N words
   (the program numbers its lines itself), and on a Fanuc control O words,
   M99 and lower case letters. Not between the hand-over to the
   sub-spindle and its first operation, while both spindles hold the
   part.
6. **Plunge** on **Turn Finishing** says how the finish goes into
   undercuts, walls that fall towards the chuck (a neck, a recess in a
   bore). **Don't plunge**, the default, bridges them as roughing does.
   **Tool geometry** goes down walls as steep as the tool's back angle
   (from its insert and holder) less 2 degrees, so the edge behind the
   nose clears the wall; a steeper wall is left under a line at that
   angle. It needs the tool's insert and holder and says so. **Free**
   goes down every wall: you make sure the tool and its holder reach.
   The finish takes the undercut in one pass, so an undercut deeper than
   the insert's **Depth of Cut** is refused, saying how deep it is and
   by how much it is too deep, unless a roughing before it takes it
   down first (below). Simulate
   shows what is left and where the edge behind the nose cuts into the
   part.

   **Plunge** on **Turn Roughing** takes the same choices. With **Tool
   geometry** or **Free** the roughing goes into the undercuts: it cuts
   in levels one **Depth of Cut** apart, pocket by pocket, each to its
   bottom before the next, going into a pocket down its wall and
   travelling only over what it has already cut, then once along the
   contour. It leaves the larger of **Stock to Leave** and **Stock to
   Leave along Z** all round, on the walls of the pockets too. Such a
   roughing is written move by move (a G71 cycle cannot go into an
   undercut); a roughing with **Don't plunge** stays a G71 where the
   post writes cycles. A **Turn Finishing** that plunges after it, on the
   same side and spindle, may then take an undercut deeper than its
   insert cuts, as long as what the roughing leaves there is within the
   insert's **Depth of Cut**; if it leaves more, the finish says how much
   is left. Change, suppress or move the roughing and the finish is out
   of date until you generate again.
7. **Limits** on **Turn Roughing** and **Turn Finishing** turn one
   stretch of the profile: **Limit Z+** at its end towards the face (the
   Z+ side), **Limit Z-** at its end towards the chuck (the Z- side), in
   the work's Z, whichever way the cut runs and with **Reverse Z** too
   (empty: from the face, to the part's end). The stock beyond the limits
   is left as it is, and the tool's nose never goes past them. At **Limit
   Z-** the tool stops as at a shoulder and goes straight out. At
   **Limit Z+** it goes down into the stock: as steeply as **Plunge**
   allows, or with **Don't plunge** as steeply as the insert's back angle
   less 2 degrees; what lies under that line is left. A tool without its
   insert and holder is not sent straight down there with **Don't
   plunge**: the operation is refused in words, and you give the tool its
   insert in **Machines and Tools** or choose **Plunge Free**. A roughing that goes down
   so is written move by move, leaving the larger stock to leave all
   round; one limited only towards the chuck stays a G71. Limits that
   leave nothing between them, or the wrong way round, are refused in
   words.

   **Limit X** (a diameter; empty: no limit) keeps a diameter for later,
   for another insert, a groove tool, a second setup or a thread. Turn
   Roughing and Turn Finishing do not cut past it into the part: on the
   outside not below it, in a bore not above it. Where the part goes past
   it the tool runs along it, so that diameter is left whole; the
   roughing stays a G71. It works together with the limits along Z and
   with **Plunge**, and a finish after such a roughing is checked against
   what it really leaves. On **Turn Facing**, under its own **Limits**,
   it is where the passes stop, short of the center, for a center drill,
   a bore or a tailstock center: each pass goes out along the face, clear
   of the small ridge the nose leaves at the limit, before it comes away.
   A limit that leaves nothing to cut, or a negative one, is refused in
   words.
8. **Spun Target** under **Lathe** in the setup turns the part to the
   bodies spun about the spindle axis: the outside at every Z as far out
   as any feature reaches at any spindle angle, the bore as near the axis
   as any reaches into it. A boss, a flat or a lug off the plane through
   the axis is then left whole for the live tools (or a later milling)
   rather than turned away, and the stock is sized round it. The
   operations of the live tools still read the bodies themselves. A
   turned part with nothing off that plane keeps its profile exactly;
   where the bodies reach beyond it, the target is read from their mesh
   and stands up to 0.005 mm proud of them.
9. **Points Profile** (in the **Turning** group) types a contour as a
   lathe drawing gives it, for a part with no model or for a contour the
   model does not have (an intermediate shape, a spigot left for a second
   operation). Choose the lathe **Setup**, **New profile** or one of its
   profiles to change, and give it a **Name**. **Points** is a table with
   a line per point: **X ⌀** the diameter, **Z** from the work zero
   (minus towards the chuck), **Angle** and **Corner**. Leave X or Z
   empty and give the **Angle** of the line from the point before
   instead (180° along the axis towards the chuck, 90° straight out,
   270° straight in): the empty one is where that line meets the one
   given. **Corner** is `R2` (or `2`) for a radius or `C1` for a chamfer
   at that point. Values are in the design's unit; expressions and
   parameters work as in any field. An empty cell shows in gray what it
   works out to, and the contour is drawn in the view while you type, so
   a typo shows before it is a toolpath. Tab moves across, Up and Down
   move between the rows, Enter goes to the next row (adding one at the
   end), and Enter on an empty last row is OK. A row that cannot be made
   says why with its number, and OK waits. **Remove This Profile** takes
   it out of the setup, unless an operation follows it.

   **Geometry** on **Turn Roughing** and **Turn Finishing** is **From
   model**, or one of the setup's profiles (**Points:** and its name):
   the operation follows the profile on its side, with the setup's stock
   and its own limits, stock to leave and plunge. A profile that starts
   behind the part's face leaves the stock in front of its start: its
   start is the operation's **Limit Z+** (or the limit you give, if
   that is nearer the chuck), and the tool comes in there as at any
   limit. A finish counts only the roughings that follow the same
   geometry. Changing a profile puts the operations that follow it out
   of date. The profiles are each setup's own: choose another **Setup** in
   the panel and **Geometry** goes back to **From model**, to pick one of
   that setup's profiles. **OK** on an operation you edit moves it into the
   **Setup** chosen, last there, with your other changes; one **Undo**
   brings it back.

   **Without a model**: in a design with no bodies, the setup turns the
   bar alone. Give the bar's **Bar Diameter** and **Bar Length** (its
   face the **Top Margin** in front of the work zero), and if needed the
   work zero (**A point picked**) and the spindle axis; by default the
   axis is the design's Z through its origin, where the work zero is.
   Turn Roughing and Turn Finishing then follow points profiles, and
   Turn Facing cuts the stock in front of the work zero. A **Stock
   Bore** makes the bar a tube: facing stops inside the bore, and a
   boring bar follows a bore profile. **Simulate** compares what is left
   with the profiles followed, in the section and in the 3D stock it
   draws. The **Bar Length** must be longer than the **Top Margin**.

   **Editing a profile from the operation**: while **Geometry** shows a
   profile, **Edit…** beside it confirms the operation as **OK** does,
   so nothing you typed is lost, and opens **Points Profile** on that
   profile. When you close it, with **OK** or **Cancel**, the operation
   opens again. If the operation cannot be confirmed yet, its panel
   stays open and says why. **Edit…** is unavailable on **From model**.

   **Copying a profile**: open an existing profile in **Points
   Profile**, change what you need, tick **Save as a New Profile** and
   press **OK**. The rows are saved as a new profile, named after the
   original with "copy" unless you typed another name. The original and
   the operations that follow it stay as they were, and their toolpaths
   stay up to date.

   **In the Browser and the view**: each profile is a row under its
   setup, after the operations. Its eye draws the profile on the stock
   as a thin dash-dot line, like a center line, while its setup is
   shown, also before any toolpath exists. The eye is kept in the
   design and only changes what is drawn: no toolpath goes out of date.
   Double-click the row, or choose **Edit** in its menu, to open
   **Points Profile** on it.

   **Deleting a profile**: select its row and press Delete, or choose
   **Delete** in its menu. **Undo** brings it back, eye and all. A
   profile that a Turn Roughing or Turn Finishing follows is not
   deleted: the message names the profile and every operation that
   follows it. Change their **Geometry** first, or delete those
   operations in the same selection. Deleting a profile no operation
   follows leaves the toolpaths up to date. Profiles and blocks of
   manual G-code selected together are deleted together, in one undo
   step.

#### Live tools on a lathe

A lathe whose spindle is also a C axis and whose turret has driven tools
mills and drills the turned part: holes and pockets on its face, cross
holes and wrapped slots on its diameter.

1. **Edit Machine…** of the lathe: tick **C axis and live tools**, give
   the **Highest Live Tool Speed (rpm)** and check the codes your lathe's
   builder gives the C axis and the live tools (**C Axis On**, **C Axis
   Off**, the clamp, **Live Tool Forward**, **Reverse** and **Stop**,
   `{rpm}` standing for the speed). The defaults are one common set:
   compare them with your lathe's manual.
2. **Add Tool…** then also offers the milling tools and drills; each is
   a live tool in an **Axial** holder (it cuts the face) or a **Radial**
   one (it cuts the diameter).
3. **Facing**, **Contour**, **Pocket**, **Adaptive Clearing** and
   **Drill** on a setup on this lathe cut with a live tool. **Live Tool**
   says where: **On the Face** (pick as on a mill) or **On the Diameter**
   (pick the faces round the spindle axis to mill, or the holes). On the
   diameter, **Top**, **Bottom** and the heights are diameters.
4. **Post Process…** writes the C axis: holes with the C axis turned to
   each hole and clamped, other paths in polar interpolation on the face
   and cylindrical interpolation on the diameter. **Simulate** sums up
   what the live tools leave and whether they cut into the part.

#### The Y axis, the B head and the sub-spindle

A mill-turn lathe may also move its turret in Y, tilt a milling head
(a B axis) and hand the part over to a sub-spindle.

1. **Edit Machine…** of the lathe: under **C axis and live tools** tick
   **Y axis** (give **Travel Y**, as far each way from the spindle
   axis) and **B head**; tick **Sub-spindle** when the lathe has one.
   A live tool may sit in the **B head**.
2. **On a Plane** under **Live Tool** mills with the Y axis: pick a flat
   face (a flat along the axis, a face off its center) or a hole, or give
   the **C Angle** and the **B Angle** (0 on the face, 90 across the
   axis, between them with the B head). **Top** and **Bottom** are then
   measured along the tool.
3. **On the Diameter** a contour or a pocket also takes a sketch drawn on
   a plane along the spindle axis: it is wrapped onto the diameter (give
   its **Bottom** diameter).
4. **New Setup**: tick **Hand Over to the Sub-Spindle**; a turning
   operation with **On the Sub-Spindle** ticked turns the part's back
   after the part-off. A live tool's operation (Facing, Contour, Pocket,
   Adaptive Clearing, Drill) with **On the Sub-Spindle** ticked cuts the
   part's back there too, with the sub-spindle's C axis: on its face, its
   diameter or a plane, picked and measured on the part as it is.
5. **Simulate** draws the whole program cut out of the bar in 3D;
   **Post Process…** writes the planes, the tilted plane and the
   hand-over with your lathe's codes (compare the defaults with its
   manual).
6. **Edit Machine…** sets those codes: **B Head Clamp** and **B Head
   Unclamp** with the B head, and on the **Sub-Spindle** page (with the
   sub-spindle) its axis letter, its codes (synchronize, separate, the
   chucks, forward, reverse, stop, and its C axis with the live tools),
   its speeds, its **Travel From Z** and **Travel To Z** (the machine Z of
   its jaws' face) and its **Chuck Diameter**. With the setup's work zero
   on the machine, **Generate** then says in words when the sub-spindle
   cannot reach the part or a tool runs into its chuck.
7. The same page also takes the sub-spindle's body: its **Chuck Length**
   and its **Housing Diameter** and **Housing Length** behind the chuck,
   and where it **Waits at Z** while the main spindle cuts (empty: the end
   of its travel). The **Sub-Spindle Zones** page lists boxes that move
   with it (Z measured from its jaws' face). **Generate** and
   **Simulate** say in words which moves run into its chuck, its housing
   or such a zone. Tick **The control mirrors only Z** when your lathe's
   control keeps X, Y and C in the main spindle's directions on the
   sub-spindle: **Post Process…** then writes the live tools' Y and C
   there that way.
8. The sub-spindle's operations come after the main spindle's. An
   operation on the main spindle placed after them shows red in the
   browser, its panel warns, and **Generate** refuses it until you drag
   it before them.
9. For a sub-spindle whose body is more than a chuck and a housing, type
   its **Body Profile** on the same page: points of a Z from its jaws'
   face and a diameter, such as `0, 80; 40, 80; 40, 160; 300, 160`.
   **Simulate** draws the sub-spindle where it is as each operation
   cuts: where it waits while the main spindle cuts (when the setup knows
   where its work zero is on the machine), then holding the part.
10. On the **Turret** page of any lathe the **Turret Body** rows give the
    turret's size round the tool (X and Z from the tool's point), and
    **Station Bodies** a size of its own for single stations, such as
    `3: 0, 120, -30, 25` (the station, then X from, X to, Z from, Z to;
    more separated by `;`). **Generate** and **Simulate** then also say
    where the turret itself runs into the chuck, a keep-out zone, the
    sub-spindle or a zone moving with it. On a lathe with a Y axis the
    keep-out zones and the zones moving with the sub-spindle have a Y as
    well; leave both Y fields empty for a zone that reaches across every
    Y. **Simulate** draws the zones where they are as each operation cuts
    and the turret's body round the tool, in the same thin lines as the
    sub-spindle.

#### Nesting parts on stock sheets

For panels cut from sheets on a router, **Nest Parts…** in the CNC tab's
Setup group lays components out on stock sheets and makes a setup for each
sheet. Collect the components of a job in one design first (**Insert
Component**, **Choose Linked Parts…**).

1. Select the components (or none for all) and choose **Nest Parts…**. For
   each component set how many copies and its grain: **As set on the component**
   keeps a BUILD panel's grain (its own, else along its longer side) and
   leaves other bodies free to turn; **Along its length** or **Along its
   width** fixes it; **None: free to turn** frees a panel.
2. Give the stock sheets, in the design's length unit: a row per size
   with its width, its height, how many there are (**As needed** or a count) and which way its grain
   runs. **Offcut** takes a closed sketch profile drawn round an offcut:
   it is filled before new sheets. Set the **Spacing** (at least the
   cutter's diameter) and the **Edge clearance**; **Thickness** is the
   components' most common unless you give one. These lengths take expressions of
   your parameters too. **Copy setup from** gives
   each new sheet's setup the machine and operations of a setup you made.
3. **Nest**. Each component lies on its largest flat face with its outline
   packed; pockets and blind holes are machined later. Components of another
   thickness, components without a flat top and underside and components larger
   than every stock are listed and left out. Each sheet (`S01`, `S02`, …)
   has a setup named by the nest and the sheet, such as **Nest 1 S03**.
4. Add operations to a sheet's setup by picking faces, edges or sketches
   on the components where the design has them, or on their copies, which the
   view shows on the sheet of each setup whose eye is on: each operation
   machines every copy of that component on the sheet. Hide the components to pick
   on the copies alone: what you select is then highlighted on the copies
   only. The copies stay on their sheets while a joint, a motion study or
   an explode view moves the components. **Router Edge milling**
   cuts its Router Edge on every copy of its component there. Then
   **Generate**, **Simulate** and **Post Process…** as for any setup; the
   work zero is the sheet's top front left corner.
5. When a parameter or a component changes later, the nest's setups turn to the
   warning color in the Browser: right-click one and choose **Nest Again**, or
   **Edit Nest…** to change the components and the stock. Nothing moves by itself.
6. **Export Nest PDF…** writes the job as one PDF, a page per sheet: the
   components where they lie with their key (`S03-7`), name and cut size, and
   a list of every key on the page, so that the machinist can tell copies
   of one name and small components apart.

#### Sending parts to a machining service

To have a part made by JLCCNC, MitCad packs the files its online quote
asks for and opens the quote page. You upload the files there yourself;
MitCad sends nothing.

1. Select the bodies to order, or a face of each. With one body in the
   design you need not select it.
2. Choose **Send to JLCCNC…** in the CNC tab's **Setup** menu. For sheet
   metal, choose **Send to JLCCNC Sheet Metal…** in Sheet Parts ›
   **Modify**.
3. Choose where to save the Zip file. MitCad suggests the design's folder.
4. Your browser opens the quote page and your file manager shows the Zip.
   Drop the Zip on the page's upload area, then choose the material, the
   finish and the quantity there.

The Zip has:

- a STEP file of each body in millimeters, named after the body. A body
  that is in the design many times is there once: give the quantity on the
  quote page;
- a PDF of each body's drawing, where the design has one. Only drawing
  sheets that show nothing but the bodies you send go along, so an assembly
  drawing stays with you;
- for sheet metal, a DXF of each Flat Pattern.

MitCad tells you when the service cannot take a body: an open surface
(thicken it or stitch it closed), a mesh (convert it to a solid), or for the
sheet metal quote a body that is not sheet metal. The service takes files
under 100 MB; send fewer bodies at a time if the Zip would be larger.

### The selected body on the Make tabs

On the Make tabs, select one body (or a face of it): the card on the right
shows its **Make** section under the selection, where the other tabs show
the Create row. Its rows go from the widest choice to the body's own:

- **Printer**: the printer of the whole design, for every body. Click it
  to open a list of the printers, grouped by vendor, from this design and
  from your libraries (This project, My library, Built-in). Type a part
  of a name to find one and press Enter. The design then prints with it,
  and the Process list puts that printer's processes first. A printer
  from a library is copied into the design. Without one, the row says
  *Slicer default*. The last row, **Printers…**, opens the Printers
  manager on the design's printer.
- **Process**: the process profile the body prints with. Its list works
  the same way: the processes of the design's printer first, then the
  others under their printers, and those for any printer last. The one
  you choose is set for the body; a process from a library is copied into
  the design. **Processes…** opens the Processes manager.
- **Material**: the body's material. Click it to open the Material
  Picker, the same one as in Send to Slicer's material rows: the
  materials with their color swatches, the 3D printing filaments first,
  grouped by where they are (This design, the 3MF files they were
  imported from, This project, My library, Built-in), the body's own
  marked *Current*. Type a part of a name to find one and press Enter:
  the body gets it at once. A material from This project or My library is
  copied into the design in the same undo step. If you gave the body an
  appearance by hand that the material does not offer, MitCad asks
  whether to replace it. While the body has no material of its own, the
  row shows the design's default, for example *Default (Steel)*. The last
  row, **Edit materials…**, opens the Materials window on the body's
  material.
- The print values that differ from the profiles, each with the icon of
  where it is set: the body, the occurrence or the component. Each has
  the same field as in the Processes window: a list for a choice, with the
  patterns drawn beside their names, **Yes** or **No**, a number with its
  unit, a button for a color. Choose a value, or type one and press Enter,
  to set it on the body.
- **Add Print Value…** adds a setting of the body's own, for example the
  number of walls. It opens a list of the process and printer settings,
  grouped as the Properties window groups them, with the value the body
  prints with now. Type a part of the name to find a setting (point at
  it to see its key), then press Enter or double-click it. The setting
  is set on the body at that value and its field is ready for a new one.
  A setting the profiles do not set (the slicer's default) gets a field
  that says *Slicer default*: it is set when you type or choose a value,
  and a list opens by itself. The settings the body already
  sets are not in the list. Filament settings belong to the material:
  edit them in Edit Materials….
- The **×** after a value set on the body removes it from the body. The
  body then prints with the value it inherits: the row shows the
  occurrence's or the component's value, or goes away when the profile's
  value applies again.
- **100 % infill** prints only in some patterns: Rectilinear, Aligned
  rectilinear, Concentric, Hilbert curve, Archimedean chords and Octagram
  spiral. A slicer may refuse the print with another. When you set
  *Sparse infill density* to 100 % and the body's pattern is not one of
  them, or is the slicer's default, MitCad sets *Sparse infill pattern* to
  Rectilinear in the same undo step and tells you. While a body prints
  100 % infill the card always shows its pattern, wherever the 100 % is
  set, and grays the patterns that do not work. A design that already has
  100 % with another pattern is not changed: the row says what to do, and
  Send to Slicer and the 3MF export warn with the body's name. The same
  goes for a body with an Infill Zone of 100 %. The Processes window and
  the own settings of a plate or a component follow the same rule. So does
  **Property Sets…**: its pencils beside Process and Own settings open
  those windows, 100 % given with **Add…** brings Rectilinear with it, and
  under **Print settings** the pattern's row warns and says what to do.
  UltiMaker Cura has no such limit.
- **On the bed**: how the body lies on the print bed
  ([The print orientation](outputs.md#the-print-orientation)). *Automatic* lets
  Send to Slicer choose a flat face. *Top down*, *Bottom down*, *Front
  down*, *Back down*, *Left side down* and *Right side down* print the
  body with that side on the bed, as the body's own axes name the sides.
  While the body lies on a face you picked, the row says *Face picked
  with Lay Flat*.
- **Lay Flat**: select a flat face of the body, then click **Lay Flat**:
  the body prints lying on that face. The button is grayed while no flat
  face of the body is selected.
- **Print Appearance**, on a body that has one, shows how deep its relief
  is. Click it to open
  [Print Appearance](outputs.md#print-appearance-textures-as-relief-in-the-print)
  on the body.
- **Send to Slicer**, the last row, opens Send to Slicer
  ([Sending bodies to a slicer](outputs.md#sending-bodies-to-a-slicer)) with only
  this body in **Bodies**, whatever else the view shows. The rest of the
  panel is the same as from the toolbar, and you can still add or remove
  bodies there before you press Send. The button is grayed when Send to
  Slicer cannot start.

When the body has no values of its own, the section says so and points
at Add Print Value…. Each change is one undo step. The values added here
are the same as those the Properties window sets on the body: Send to
Slicer and the 3MF export use them, and the Browser's dot marks the
body. The Properties window
([Properties](components-and-assemblies.md#properties)) shows all the print settings and edits them
on any level.

In the Browser, on the Make tabs, a small dot after a body's name marks a
body whose material or print settings differ from its component's: a
material of its own, or print values set on the body. Point at the dot
to see what differs. The other tabs do not show the dots.
