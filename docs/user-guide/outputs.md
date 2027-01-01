This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Outputs

This chapter tells how to get a design out of MitCad for other uses.
The outputs are files for a slicer, a USDZ package for AR and 3D
viewers, a drawing on a sheet, and web pages for people without MitCad.

### 3D printing

#### Tuning printed fits

New Thread, Gear, Pulley and Bearing panels suggest parameter names in
their clearance fields, and a new Hole suggests one in its press fit's
*Interference*. The ordinary user parameters are created when
you accept a feature that uses them. Cancel leaves the parameter list
unchanged, and one Undo removes both a new feature and its new parameters.

Open **Edit Parameters** to tune fits for your printer. Use
`thread_radial_clearance` (0.1 mm) for dimensional accuracy and
`thread_flank_clearance` (0.1 mm) for overhang quality;
`shaft_bore_clearance` (0.2 mm) for gears and pulleys seated on shafts;
and `gear_backlash` (0.2 mm) for the space between mating gear teeth.
Printable bearings use `bearing_radial_clearance` (0.4 mm),
`bearing_axial_clearance` (0.4 mm), `bearing_element_gap` (0.6 mm) and
`bearing_fit_clearance` (0.5 mm). Press-fit holes use
`press_fit_interference` (0.1 mm): how much smaller than the pin a hex's
or square's flats or the crush ribs' tips are. Flat-roofed holes use
`hole_roof_sag` (0.4 mm): how far above the circle the roof's bridge is
printed. Their comments explain which printer
quality affects each fit; bearing gaps are especially sensitive to circle
accuracy and ringing.

Changing one parameter updates the features that use it. A parameter
already in the design keeps its value, unit and comment. You can replace
any suggested name with a number or another expression in the panel.
Existing features and imported numeric values keep their stored values.

#### Sending bodies to a slicer

**Send to Slicer** (3D Print › Slice, the tab's first button; once called 3D Print) sends bodies to a slicer. The slicer can be Bambu Studio,
OrcaSlicer, QIDI Studio, PrusaSlicer, UltiMaker Cura, Creality Print or
any program that opens files given on its command line.

The panel starts with the selected bodies in **Bodies**. A selected
face, edge or vertex stands for its body. A component's occurrence
selected in the browser stands for the bodies shown in it. If nothing
is selected, the panel starts with every visible solid body and mesh
body. While **Isolate** is on, both mean only what the view shows: with
nothing selected the panel starts with the isolated bodies, and a body
that the design places more than once is sent only where you isolated
or selected it. When the design has print plates, a selection or
Isolate also starts the panel with **Send the Design's Plates** off
([Print plates](#print-plates)). On the Make tabs, **Send to Slicer** in the selected body's card
([The selected body on the Make tabs](make.md#the-selected-body-on-the-make-tabs))
starts it with that body alone. MitCad highlights the bodies that it will send. While the panel
is open, click a body in the view to add it or to remove it. A window
selection adds several bodies.

MitCad cannot print surface bodies or empty bodies, and you cannot
select them. If such bodies were selected, MitCad leaves them out.

The panel also has these options:

- **Bed Face:** the face that will lie on the print bed. MitCad fills it
  when you choose the bodies: the body's print bed face when it has one
  (*Plate: print bed face*), else a face that MitCad chooses itself
  (*Plate: automatic*, see [The automatic orientation](#the-automatic-orientation)).
  The face is highlighted in green while the panel is open; the bodies
  sent stay highlighted in blue. To use another face, click the
  **Bed Face** row and then a flat face of a body you send: it becomes
  the body's print bed face (one undo step), so the next send uses it
  too. The row keeps showing the face in use while it takes picks, and a
  message confirms the pick or says the face was already set.
  When the bodies have no flat face to lie on, the row says
  *As designed, −Z down*. In a large design MitCad may take a moment to
  work the face out: the row says *Planning…* meanwhile, and the panel
  stays usable. If you press **Send** or Enter before it is done, MitCad
  sends as soon as the face is known.
- **Center on Plate** and **Drop to Bed:** both on until you change them,
  and MitCad remembers them for each design. Center on Plate puts the
  middle of the piece over the middle of the plate; Drop to Bed puts its
  lowest point on the bed. They apply to every piece, also to bodies
  without a print bed face and to bodies kept as they are assembled.
  Turn both off to send the bodies where the design has them.
- **Format:** *3MF* (the first time) or *STL*; MitCad remembers your
  choice.
  - With *STL*, MitCad writes one file for each
    body. A body can be shown more than once, in a component placed
    several times. Then each occurrence that you selected gets a file
    of its own, for example `Pin (Arm_2).stl`.
  - With *3MF*, MitCad writes one file. In the
    file, the bodies are the parts of one object, with their names and
    their appearance colors. Each material and appearance is a filament
    of the slicer (see
    [A filament's color is its appearance](appearances-and-rendering.md#a-filaments-color-is-its-appearance)).

  Both formats turn the bodies onto the bed face and put them on the
  plate as Center on Plate and Drop to Bed say (see [The print bed
  face](#the-print-bed-face)). 3MF is the reliable way to get one object of several parts in the
  slicer. UltiMaker Cura loads the parts as a group.
- **Merge into One Part:** shown when you send two or more bodies; off
  until you turn it on, and MitCad remembers your choice. On, the bodies
  you send become one part: with 3MF one object with one part, with STL
  one file (for example `Design.stl`). MitCad joins the solid bodies as
  **Combine** with **Join** would, but only in the file it sends: your
  design does not change. Bodies that do not touch stay apart in the
  mesh but are still the one part. Mesh bodies, and solid bodies that
  MitCad cannot join, go into the part as they are; **Send Details**
  names each of them. The part is one piece on the bed: it lies on a
  print bed face as a component sent whole does (MitCad asks which one
  when the bodies have several), else on the face of the automatic
  orientation, and Center on Plate and Drop to Bed apply to it. The
  colors of the bodies and their faces stay as they are shown. A part
  prints with one material, so with 3MF the box is unavailable when the
  bodies have different materials; its tooltip says so. It is also unavailable
  while **Send the Design's Plates** is on, as each plate keeps its own
  pieces. The status line says *Sent 3 bodies to Bambu Studio as one
  part.*
- **Import from Slicer…**, **Printer**, **Process**, **Own settings**
  and **Materials** (3MF only, grayed out with STL): Import from
  slicer… first, above the design's printer and process, then the
  bodies' own process settings (whatever the process, None too: the
  slicer gets them all the same) and the bodies' materials (see
  [Print settings](appearances-and-rendering.md#print-settings) and [Geometry only or a print
  project](#geometry-only-or-a-print-project)).
- **Refinement:** Low, Medium, High (the default) or Custom. The
  refinement sets how far the triangles can lie from the surface (mm)
  and the angle between neighboring triangles.
- **Open in:** *Folder only* (MitCad opens the folder of the files), or
  the slicer of Preferences (3D Print, **Open in**). MitCad finds it
  automatically where possible. You can also select another program,
  for example an AppImage or, on macOS, an application in the
  Applications folder. MitCad remembers what you sent to, also *Folder
  only*: the panel opens on it the next time.
- **Use the Open Slicer Window:** on until you turn it off; MitCad
  remembers your choice. When MitCad already started the slicer for
  this design and its window is still open, Send uses that window
  instead of opening another one. PrusaSlicer and UltiMaker Cura get the
  new file in their open window. Bambu Studio, OrcaSlicer and QIDI
  Studio get it too when their own preference to keep only one instance
  is on. Otherwise MitCad brings the slicer's window to the front and
  says that the file was updated: open it there again. This is the usual
  case with Creality Print, whose preferences do not show such an option.
  MitCad only uses slicer windows that it started itself, never a window
  you opened. Turn the option off to get a new slicer window on every
  send.

**Send** (Enter) writes the files into `mitcad-print/<design>` in the
temporary folder. MitCad empties that folder before each send. Then
MitCad gives the files to the slicer. If there is no slicer, or if the
slicer does not start, MitCad opens the folder instead. MitCad
remembers your choices.

The slicer starts with the same settings it has when you start it
yourself. MitCad's **Interface size** and its own display settings do
not reach it, so the slicer's window has the size of text and buttons
that it always has.

MitCad finds slicers in these places:

| Platform | Where MitCad finds slicers                                 |
|----------|-----------------------------------------------------------|
| Windows  | The usual install folders and the list of installed programs |
| macOS    | The Applications folders. An application gets the files through `open -a`. |
| Linux    | `PATH`, Flatpaks and desktop files                        |

To use a slicer that MitCad did not find, choose **Other program…** in
**Open in** or in the Print Settings and pick the program. On macOS, you
can pick an application bundle (`Name.app`). An application bundle that
you pick also gets the files through `open -a`. On Linux, you can pick
the launcher of a slicer's Flatpak (in `exports/bin` of the Flatpak
installation). MitCad then starts the Flatpak so that it can read the
files in the temporary folder, as it does for a Flatpak that it finds.

#### Geometry only or a print project

A 3MF for a slicer is sent in one of two ways. What you choose in the
panel decides which; there is no separate switch.

- **Geometry only.** When no body has a material, and no printer and no
  process are chosen, MitCad sends the bodies, where they lie and their
  colors, and nothing else. The slicer keeps the printer, process and
  filaments that are chosen in it. Every body goes to the slicer's first
  filament slot, also a body whose faces have colors of their own.
  Bambu Studio and QIDI Studio then say, when they open the file, that it
  comes from an old version and that they load only the geometry. This is
  expected: the file is complete, and your own printer, process and
  filaments stay in use. The line under the material rows says so before
  you send. OrcaSlicer 2.4 and later opens the file without a notice.
- **A print project.** As soon as something is chosen, MitCad sends the
  printer, the process and the materials with the settings you changed.
  The slicer then takes the project's settings, not the ones chosen in
  it. A setting that the project does not carry comes from the slicer's
  defaults, not from its current selection: when no printer or no
  process is chosen, or the printer has only MitCad's own settings, the
  line under the material rows says so before you send.

Bambu Studio, OrcaSlicer and QIDI Studio keep some settings once for the
whole project, for example the first layer's height, the travel speed and
the skirt; Bambu Studio and QIDI Studio also every acceleration and jerk.
When the bodies you send print with different values of such a setting, the
project gets the first body's value, and MitCad warns with the settings'
names. To keep each body's own value, put the bodies on separate print
plates and choose a file per plate in **File › Export**.

The material rows list every body that you send, each with its own
material. A body whose component has a material shows it; a body
without one shows **None (slicer's own)**. In a print project every body
needs a material: the slicer's project format has one list of filaments
for the whole project, so it cannot leave one body to the slicer's
filament while it sends materials for the others. That is why:

- when every body is None and you choose a material for one body, every
  body gets it; after that a choice changes only its own body;
- you cannot set one body back to None while other bodies have a
  material; MitCad says so;
- with two or more bodies, **All bodies** above the rows shows the
  material all bodies have, or **Mixed**. Choose a material there and
  click **Set to all** to give it to every body. Choose **None (slicer's
  own)** and click **Set to all** to send the geometry only again.

Printer and Process show **None (slicer's own)** when nothing is chosen.
Choosing a material in the rows gives it to the bodies in the design
(one undo step); None and Set to all only change what is sent.

A process that you import from a slicer can hold settings that MitCad
does not have. MitCad keeps them and sends them back to that slicer, once
for the whole project. When the bodies you send have processes that differ
in such settings, the project gets the first body's values, and MitCad
warns you. To keep each body's own values, put the bodies on separate
print plates and choose a file per plate in **File › Export**, or set the
other values in the slicer.

**UltiMaker Cura** takes no print project from MitCad. MitCad sends the
bodies, each body's extruder number and its own process settings; Cura
prints with the printer and materials chosen in Cura. With Cura in
**Open in**, the Printer row and the material rows are grayed out, and
the line under them says what Cura does not take.

#### The print bed face

A body can have a face that lies on the print bed. Right-click a planar
face of a body and choose **Set as Print Bed Face**. A body has one
print bed face: a new one replaces the old one. Right-click the print
bed face and choose **Clear Print Bed Face** to remove it. Each is one
undo step.

The print bed face belongs to the body. Thus it applies to every
occurrence of the body, it is saved in the design, and it stays the
same face when you edit the body. While the context menu of another
face of the body is open, the print bed face is highlighted in green.
The tooltip of the body in the browser names the face, for example
`Print bed face: end face of Extrude1`.

**Send to Slicer** uses the print bed face. The design itself does not move:

- A body sent alone, or bodies of which only one has a print bed face:
  MitCad turns them so that the face lies on the bed, puts the lowest
  point on the bed, and centers them on the plate. The plate is the bed
  of the design's printer (see [Print settings](appearances-and-rendering.md#print-settings)), else
  a 256 × 256 mm plate. A component that is placed several times, only
  moved, turns the same way in every place.
- Several bodies that each have a print bed face, or a body placed
  several times, each turned differently (a nut in an assembly): with
  3MF, each body in each place is an object of its own, turned onto its
  print bed face and set beside the others on the plate. Bodies without
  a print bed face stay as they are assembled, turned as a whole by the
  automatic orientation.
- A component you selected before **Send to Slicer** is sent whole: its bodies
  stay as they are assembled, one object, turned onto the print bed face
  when one of them has one and every place turns it alike.
- When such a piece has two or more print bed faces (counted in each
  place: a nut placed twice, turned differently, has two), **Send** asks
  which one before it writes any file. The print bed faces of the piece
  are highlighted in green, in every place, and the panel and the status
  bar say what is asked, for example *Not sent yet: Pair:1 has 2 print
  bed faces. Click the green one to put on the bed.* **Send** is
  disabled until you choose. Point at a green face to see its body in the
  status bar (*Tall: print bed face*), and click it: MitCad turns the
  whole piece so that this face lies on the bed, the bodies staying
  where they are to each other, and sends it. A click on another face
  does nothing but say *Not one of the print bed faces: click a green
  face.* With the keyboard, Tab picks the green faces in turn (the one
  picked in blue, named in **Bed face**) and Enter sends on it. Click
  **Send as assembled** beside **Bed face** to send the piece as it is
  assembled. Esc ends the question without sending anything, and the
  panel stays open; a second Esc closes it, as everywhere. Changing
  **Format** or **Bodies** while it asks ends the question too. When two pieces each have several print bed
  faces, they are asked about one after the other, each by its name.
  The choice holds until the panel closes, so a second **Send** does not
  ask again. You can also choose before **Send**: pick one of the faces
  in the **Bed Face** row. With one print bed face, or none, nothing is
  asked.
- Only the places you picked are sent: select one occurrence of the nut,
  and Send to Slicer sends that nut alone, on its print bed face. With nothing
  picked of a body, every place where it is shown is sent.
- With STL, each file is turned onto the print bed face of its body.

The status line says how many bodies lie on their print bed faces, for
example `Sent 3 bodies to Bambu Studio. 3 bodies on their print bed
faces.`, and names a face you chose: `Sent 2 bodies to Bambu Studio.
Pair:1 on Tall's print bed face.`

If the print bed face is gone after an edit, or is no longer planar,
MitCad turns the body by the automatic orientation instead. The status
line counts it among the send's warnings, and **Send Details** tells
which body, for example `Body1: the print bed face is gone`.
The tooltip in the browser says *gone* or
*not planar*, or another reason, for example when the face was renamed
by an edit and MitCad cannot find its plane. Then **Clear Print Bed
Face** is in the context menu of every face of the body, or choose a new
print bed face.

Surface bodies have no print bed face. MitCad does not print them:
**Send to Slicer** leaves them out. If a body with a print bed face becomes a
surface body, for example after **Unstitch**, the body keeps the face,
but MitCad does not use it. The tooltip in the browser says *not used, a
surface body is not printed*. The context menu of a face of the surface
body then offers only **Clear Print Bed Face**.

#### The print orientation

The print bed face is one way to say how a body lies on the bed. The
other is a side of the body: on the Make tab, select the body and choose
a side in **On the bed** on its card, for example *Top down* for a lid
that prints best upside down. A side is a direction of the body's own
axes, not a face, so it stays right when the body changes. This is what
a design for the library should use when its options change the body's
shape (a box whose size is an option): every size the options make
prints with the same side down. When you turn the body with Move/Copy,
Align or Reorient Design, the side turns with it: the same side of the
body stays down, and the card shows the name of the side where it is
then.

A body has one print orientation: a print bed face or a side. Choosing
one replaces the other; *Automatic* removes it. **Lay Flat** on the card
sets the selected flat face as the print bed face. The orientation is
saved in the design and comes along when the design is inserted from the
library, and when you copy the body and paste it into another design.

Everything that prints the body uses it: **Send to Slicer**, the print
plates, the 3MF, STL and OBJ files written on the bed, print-shaped
holes, filament changes, and **Print Analysis**. Print Analysis prints
along the side when it analyses a body with a side and no **Bed face**
is chosen. The tooltip of the body in the browser says *Printed with a
chosen side down*.

#### The automatic orientation

When the bodies you send have no usable print bed face, **Send to
Slicer** chooses the face to lie on itself, as slicers do. It looks at
the bodies of a piece together:

- Only flat faces that the whole piece can stand on count: the piece
  lies on the face without anything going below it.
- Of those, MitCad weighs three things: the area left hanging over
  (faces that face down more steeply than 45 degrees from the vertical,
  which need support) counts most, a large contact with the bed half as
  much, and a low piece a little. A tube with a flat flange stands on
  the flange; a block lies on its largest face.
- When faces are equally good, the face that already faces down in the
  design wins, so a body that lies well stays as it is.
- When no flat face can carry the piece (a sphere, a mesh body), MitCad
  sends it as the design has it, with −Z down.

MitCad does not store this choice: it chooses again on every send, so a
print bed face that you set later always wins. The **Bed Face** row and
the log say *automatic* for such a face.

#### Print plates

A design can carry its print plates, so that the slicer gets them laid
out and ready to print, every time you send. **Plates…** (3D Print ›
Printers) opens a panel of the design's plates:

1. **Add Plate** adds a plate (*Plate 1*, *Plate 2*, …) and chooses it in
   **Plate**. The chosen plate is drawn beside the design: its bed's
   outline and its bodies where they will lie.
2. Pick bodies in the view (or a component in the Browser) to put them on
   the chosen plate. A component brings all its bodies as they are
   assembled. **Count** sets how many of the chosen item the plate
   prints ("4 of this on Plate 2"); **Take Off Plate** takes it off
   again. A body or component is on one plate at most: putting it on
   another moves it. Whatever no plate names prints on the first plate.
3. **Spiral Vase** prints the plate in vase mode. **Plate Settings…**
   opens the plate's own settings in the same form as the processes:
   layer height, walls, infill and every other process setting. On a
   printer of several nozzles, **Nozzle assignments** at the top of the
   window sets the nozzle each filament prints with (below).

Each change is a step of its own in the undo history; **Close** keeps
them. MitCad lays each plate out by itself: every piece on its print bed
face (or the automatic orientation's), side by side, centered on the plate.
With **Center on Plate** off, the pieces stay where the design has them,
but the copies of an item with a count still lie side by side, starting
where the design has the first.

Neighboring pieces lie 5 mm apart beyond their brims, so that the
slicer's brims do not run into each other. MitCad reads each piece's
brim from the settings it prints with (the plate's included): its
**Brim width** and **Brim gap**, unless **Brim type** is *None* or
*Inner only* (*Auto* counts, as the slicer adds a brim to tall, narrow
pieces), or its own skirt when **Skirt per object** is on. Two pieces
with an 8 mm brim lie 8 + 5 + 8 = 21 mm apart. When the pieces and their
brims no longer fit on the bed, MitCad warns, and you can move some to
another plate.

**Settings order.** A plate's values come after the design's printer and
process and before everything else: the design's process < the plate <
a component < an occurrence < a body. So a plate in vase mode prints every
body on it in vase mode, but a body that sets its own layer height keeps
it.

**Nozzle assignments.** On a printer of several nozzles the slicer chooses
the nozzle of each filament, unless you assign the nozzles yourself, for
example to keep one free. **Plate Settings…** then starts with **Nozzle
assignments**, a row for each filament the plate prints with:

- The first box is the filament's nozzle: **Not assigned**, **Nozzle 1**,
  **Nozzle 2** and so on.
- The second box is the flow of the nozzle fitted there, **Standard** or
  **High flow**. You can set it once the filament has a nozzle.
- A filament that has a nozzle but that nothing on the plate prints with
  is marked *(not printed)*.
- **Clear** takes all the plate's assignments away, and the slicer
  chooses the nozzles again.

Each change is one Undo step. The **Settings** row in **Plates…** names the
nozzles in use, for example "Nozzle assignments: nozzles 1, 2".

A design without plates can have nozzle assignments too. On a printer of
several nozzles, **Plates…** shows the **Settings** row before you add a
plate, and its **Plate Settings…** has the nozzle assignments alone: the
other settings are those of the design's process. The first plate you add
takes these assignments over.

Only a Bambu Studio project keeps the nozzle assignments. When you send to
another slicer, MitCad leaves them out and warns. When some filaments
of a plate have a nozzle and others do not, the others are sent to
nozzle 1, with a warning. **Import from Slicer…** brings in the
nozzles assigned in a Bambu Studio project ([Print
settings](appearances-and-rendering.md#print-settings)).

**Sending plates.** With plates in the design, **Send to Slicer** has
**Send the Design's Plates** on: it sends the plates instead of the bodies
chosen. When you selected bodies or faces before opening it, or a
component is isolated, the box starts off and only what you selected or
isolated is sent; tick it to send the plates. Bambu Studio, OrcaSlicer, QIDI Studio and PrusaSlicer 2.9 or later
get one 3MF with every plate, each plate with its own settings where the
slicer keeps them per plate (the Bambu family's spiral vase and print
sequence); UltiMaker Cura and older PrusaSlicer versions get a 3MF per
plate. PrusaSlicer keeps spiral vase for the whole project, so a plate's
spiral vase reaches it only in a file of its own (MitCad warns).

A connected AI assistant ([Connect an AI assistant](connect-an-ai-assistant.md#connect-an-ai-assistant))
can write the same files: it exports the design's plates for the slicer
you name into a folder for designs, one file of every plate or a file
per plate. It never writes over a file that is already there.

#### Print Analysis

**Print Analysis** (3D Print › Prepare) shows where a body will print badly before
you send it to a slicer. It also estimates the weight, the filament and
the cost. It changes no body, no feature and no export.

The panel starts with the selected bodies, or with every visible solid
body and mesh body. While **Isolate** is on, it starts with the bodies
that the view shows, as **Send to Slicer** does. These are the options:

- **Bed face:** optional. Select a planar face of a body. The face lies
  on the bed, so it sets the print direction. The body does not move.
  A new analysis starts with the print bed face of the bodies, if
  exactly one of them has one (see [The print bed face](#the-print-bed-face)). Without a bed
  face, down is the -Z direction of the design.
- **Overhangs** and **Angle** (45 degrees from the vertical): faces that
  face down more steeply than the angle need support. Faces on the bed
  are not overhangs.
- **Thin Walls** and **Minimum wall** (0.8 mm): walls thinner than the
  printer can make.
- **Narrow Gaps** and **Minimum gap** (0.3 mm): bodies printed in place,
  such as a hinge and its pin, fuse when they are closer than this. With
  two bodies or more, the analysis lists each pair that is closer than
  the gap somewhere they do not touch. Bodies may touch elsewhere: a
  wheel lying on a plate with its peg in the plate's hole is listed when
  the peg is too close to the hole's wall. Where bodies touch or overlap
  is not a gap: use Interference for it. If the design has the user parameter
  `print_in_place_gap`, the field shows its name and the analysis uses
  its value.
- **Estimate:** the material (the material of the bodies, else PLA), the
  line width, the walls, the layer height, the top and bottom layers,
  the infill, the filament diameter and the price per kg. If the price
  is empty, MitCad shows no cost.

The panel shows the overhang area for each body, and its share of the
area. It shows the thinnest wall and the number of thin regions. Click
the thinnest wall to zoom to it. The thinnest wall is measured on the exact
faces of the body, also when they are round, and a wall that is exactly as
thick as **Minimum wall** is not thin. The estimate looks like
`41.5 g · 13.9 m · 1.04 €`. It is only an estimate: the slicer decides.
The narrow gaps show the two bodies and their distance; click the
distance to zoom to the gap.

In the view, the overhangs are violet, the thin walls magenta and the
narrow gaps teal, lighter on a dark view background. A teal line joins
the closest points of each narrow gap, and a marker shows the smallest
gap. Only the thin part is colored: a thin rim at the
edge of a large flat face shows as a band along the rim, not across the
face. A marker shows the thinnest point. A legend in
the lower left corner shows the colors, the angle and the minimum wall.

**OK** keeps the analysis in the **Analysis** folder of the browser as
`Print1`. MitCad remembers the numbers for the next analysis. Use the
light bulb to show or hide the analysis. Double-click it to edit it. You
can rename and delete it like a section analysis. If a body or the bed
face is gone, the analysis is red and its tooltip tells why.

#### Split for Print Bed

**Split for Print Bed** (3D Print tab, Prepare group, the **Split**
button) cuts a body into pieces that you print one by one and join with
connectors. Its **Type** has two choices:

- **Fit to Bed** (the default) cuts a body that is too large for the
  printer's bed into pieces that fit it. A body that already fits stays
  whole.
- **By Plane** cuts the body once at a **Plane** that you pick: an origin
  plane, a construction plane or a planar face, also an oblique one. Both
  pieces stay, also when the body fits the bed. Use it to print an
  overhang without supports or to print two parts of a body in different
  materials. Each piece is a body of its own, so you can put the pieces
  on different print plates and turn each one on the bed as it prints
  best.

With By Plane, pick the **Connector Points**: one connector is made at
each point, laid onto the plane. Pick as many points as you need, for
example vertices or points of a sketch on the plane. Choose the
**Connector** (**Pins**, **Dovetail** or **None**) and its size; the
pins are 5 mm and a dovetail 6 mm deep when you leave the size empty.
The view numbers the points (*Connector 1*, *Connector 2*, …) in the
color of the Connector Points field and shows the connectors' direction
as an arrow. **Flip** turns the direction round: the pieces are numbered
along it, and a dovetail's tenon grows from piece 1 into piece 2.
Dovetails run through the body across the line of the points, so that
the pieces slide together. Pins are parts of their own that sit half in
each piece.

A connector needs material around it on both sides of the plane. MitCad
does not move a point that you picked: when a point is near the edge of
the cut face or off it, that connector is left out and the warning marks
the point in the view. Move the point or make the connectors smaller.

#### Print Regions: colors and pieces

**Print Regions** (3D Print › Prepare, after Split for Print Bed) picks
areas of a solid or a mesh body for printing in several colors, or for
splitting the body into pieces you print on their own. Pick the body,
then paint its regions:

- **Region** chooses the region your picks go to. Its list also has
  **New Region**, **Merge with Previous** (the region's picks join the
  one before it) and **Delete Region**. **Color** is the region's color.
- **Paint With** chooses how a pick takes an area. **Angle**: click on
  the body, and the area grows from there up to edges sharper than the
  **Angle** (a flat or smoothly curved face up to its edges). **Height**:
  the band between **From** and **To**, heights along Z; the mark in
  **To** keeps the band and starts another. **Lasso**: click round an
  area, and click its first point again to close it; the triangles
  facing you inside it are taken. **Brush**: each click takes the
  triangles within the **Brush Radius**.
- **Mode** says whether a pick adds to the region or takes out of it.
  A later region paints over an earlier one where they overlap. Backspace
  takes back the last lasso point, or the region's last pick.
- **Result**: **Colors** makes one mesh body with a face per region in
  its color. **Split into Pieces** makes a closed mesh body of each piece:
  each region and the rest of the body are cut apart along the regions'
  borders and each cut is closed by a flat cap, so the pieces fit
  together. Each border must lie in one plane: a height band always
  splits; an area grown up to edges that lie in one plane splits too.
  When a piece cannot be closed, the panel says why: a border that does
  not lie in one plane, a flat area with nothing inside it, a border that
  touches itself, a cap that would cross the piece, or a body that is not
  closed (Repair Mesh closes a mesh first).

Nothing is written to the design until **OK**. The feature hides the body
it was made from, as the mesh tools do, and you can edit it later; the
colors are appearances of the new body's faces (or of the pieces), which
an edit of the feature sets again. A solid is meshed as a 3MF export's
Medium refinement meshes it.

The colors go to the files: a 3MF export writes each region's color on
its triangles, an OBJ export writes each color as a material of its own
(and an OBJ file of several materials reads back with them as faces in
their colors), and STEP writes the faces' colors. Each split piece is a
body of its own, written as an object of its own.

**Colors in the slicer without splitting.** Send to Slicer to Bambu
Studio, OrcaSlicer, QIDI Studio or PrusaSlicer paints the **Colors**
result in the slicer's own multi-color painting, so one body prints in
several filaments. Give the body a material: each region's color then
becomes a filament of its own, the body's material in that color, after
the body's own filament, and each region's triangles are painted with
it. The rest of the body prints with the body's filament. A body without
a material goes to the slicer as geometry only: its colors are in the
file, but it prints in one filament, and MitCad says that a material
makes a print project with its colors. UltiMaker Cura takes no painting;
use **Split into Pieces** for it. The same holds for faces that you gave
an appearance of their own.

**Faces in a filament of their own.** A face with an appearance of its
own can also print in a filament material of its own, for example a
translucent face on a body printed in a sparkly PLA. An agent sets it
through MitCad's model commands, together with the face's appearance; the
design file keeps it with the face. The slicer's project then prints that
face in that material, with the material's own print values, in the face's
color. Faces in the same material and color share one filament, also with
another body of that material and color; two faces of one color in two
materials get two filaments. A face without a material of its own prints in
the body's material.

#### Support Regions: support enforcers and blockers

**Support Regions** (3D Print › Prepare, after Print Regions) marks areas
of a solid or a mesh body where the slicer must add supports (an
**enforcer**: a pillar under a long overhang, a brace on the side that
faces down while the part prints upright) or must add none (a
**blocker**). The body itself does not change.

- **Mark As**: **Enforcer** or **Blocker**.
- **Faces**: whole faces to mark. To mark only part of a face, split it
  first with **Split Face** (a circle sketched on it splits a round area
  off), then pick that area.
- **Profiles**: sketch profiles projected onto the body along the
  sketch's normal. A profile marks the surface its sketch plane sees
  through it: a circle sketched on the downward face of a part, or on a
  plane below it, marks the area of that face under the circle and
  nothing behind it. With faces picked as well, the profiles mark only
  those faces.
- **Body**: the body the profiles mark, when no face is picked.

While the panel is open the view outlines the areas that will be marked;
later, select the feature on the timeline to see them again. The marks
follow the design: a face keeps its mark when the design changes, and a
profile's marks move when you change its sketch. Make one Support Regions
feature for the enforcers and another for the blockers; a later one wins
where they overlap.

The marks go to the slicer in the 3MF that **Send to Slicer** writes
(**Format** 3MF) for Bambu Studio, OrcaSlicer, QIDI Studio or PrusaSlicer:
each marked triangle carries the slicer's own support painting, so the
slicer opens the file with the enforcers and blockers painted, as if you
had painted them there. Turn on supports in the slicer's settings (or in
the design's print settings) for enforcers to have an effect. A 3MF
written for no slicer, one for UltiMaker Cura, STL and OBJ do not carry
them.

#### Infill Zones: different infill in one body

**Infill Zones** are places inside a body that print with an infill density
of their own: dense where the part carries load, light elsewhere. A Print
Strength study makes them: **Optimize Infill**, **Solve**, then **Use in
Print Settings**
([Optimize Infill](simulation.md#optimize-infill-more-infill-where-the-loads-need-it)).
A 3MF file from a slicer brings its own in when you import it.

- They are a row under their body in the Browser and a mark on the
  timeline. Select it to see the zones' outlines in the view.
- Double-click it to change a zone's density. The zones' shapes stay as
  they were found.
- Delete or suppress it to print the body with its own infill again.
- **Print Analysis** counts the zones in its mass and filament.
- A zone of 100 % needs a pattern of the body that works at 100 %, such as
  Rectilinear. With another, Send to Slicer and the 3MF export warn, and
  the body's card on the 3D Print tab says what to do
  ([The selected body](make.md#the-selected-body-on-the-make-tabs)).

The zones go to the slicer in the 3MF that **Send to Slicer** or **File ›
Export** writes for Bambu Studio, OrcaSlicer, QIDI Studio, PrusaSlicer or
UltiMaker Cura, as that slicer's own modifier volumes: open the file and
you find them under the part. A 3MF written for no slicer does not carry
them, and MitCad says so; STL and OBJ do not either.

The zones do not follow the design. After you change the body or its
loads, solve the study again and use the new result. In every slicer
listed but PrusaSlicer, a zone also changes another part of the same object
where it overlaps one.

#### Print Appearance: textures as relief in the print

**Print Appearance** (3D Print › Prepare, after Support Regions) prints
the surface of an appearance: the wood grain, the brushed metal or your own
pattern stands on the body's faces as relief. It uses the appearance's
**Displacement** image, a gray height image
([Appearances](appearances-and-rendering.md#appearances)). The body itself
does not change: its volume, the drawings and **File › Export** stay as
they are.

- **Faces**: click faces to add or remove them. Double-click a face, or
  click a body in the Browser, for all faces of the body; then click the
  faces that you want smooth. Bodies of several components can be there at
  once. All faces of a body also means the faces that the body gets later.
- **Appearance**: the one that the faces have. Click it to choose another;
  **OK** then sets it on the faces, as Edit Appearances does. If an
  appearance has no height image, the card says so. **Get Height Image**
  fetches the image of a library texture, and **Edit Appearances…** opens
  the window where you give an appearance of your own its **Displacement**
  image.
- **Depth**: how high the relief stands. MitCad offers the appearance's
  **Displacement amount**. The darkest place of the image lies on the
  face and its brightest place stands the depth above it. 0 takes the
  relief away.
- **Detail**: the longest edge of the triangles on faces with relief, 0.4 mm
  at first. The line below it says how many triangles the print gets. With
  more than 2 million on one body, slicers get slow: use a larger Detail.
- **Exclude**: the kinds of faces that stay smooth, so that parts still fit.
  **Holes**, **Threads**, **Machine Elements** (gears, pulleys, bearings),
  **Fits and Joints** (snap fits, lips and grooves, finger joints, mortises
  and tenons, T-nut slots) and **Print Bed Face** are on at first,
  **Fillets and Chamfers** and **Emboss** are off. The number beside a name
  says how many of the picked faces are of that kind. Holes also means
  round openings that you cut with a sketch or that came with an imported
  body. A hole that you add later stays smooth too. Threads leaves out a
  modeled thread's crests too, and the plain part of the shaft keeps its
  relief. The copies of a pattern or mirror stay smooth where the original
  does. An excluded face keeps its color.
  A face of the body that a thread, a lip or a gear ends flush with, such as
  the plate's top round a threaded boss, keeps its relief.

Only flat and cylindrical faces get relief; cones, spheres and free-form
faces stay smooth, and the card says how many there are. Mesh bodies cannot
have a print appearance. On a full cylinder MitCad adjusts the size of the
image a little, so that it closes without a seam. The edges between a face
with relief and a smooth face stay exactly where they are.

While the card is open, the view shows the relief, and in gray the picked
faces that stay smooth. MitCad makes the relief in the background; a large
one is shown coarser than it prints. **OK** is off while the card says
**Making the relief…**; press **Enter** meanwhile, and MitCad does OK as soon
as the relief is ready. If the relief cannot be made, for example because it
is so deep that it would run into itself in a hole, **OK** stays off and the
card says why: choose a smaller Depth or leave out the faces.

**OK** keeps the setting with the body, as its print orientation: it is one
step of **Undo** and no feature on the timeline. It is saved in the design,
goes with a copy of the body, and comes with a linked design or a library
part. Open Print Appearance on the body again to change it. The body's card
on the Make tabs shows the depth; a click on it opens the tool.

**Send to Slicer** writes the relief in 3MF and STL, also with print plates
and in a print project. **Print Textures** in its panel is on at first; turn
it off to send the bodies smooth this time. MitCad shows it only when a body
that it sends has a print appearance. Colors and Support Regions are written
on the relief. Bodies that **Merge into One Part** joins are sent smooth;
**Send Details** names each of them that has a print appearance. If a relief cannot be made well (it would be open or cut
itself), MitCad sends nothing and says which body it is: choose a smaller
Depth or leave out the narrow faces. On the command line,
`mitcad-cli export plate.mitcad plate.3mf --print-textures` writes the
relief.

### USDZ for AR and 3D viewers

File › Export with the type *USDZ for AR and 3D viewers* writes a
Universal Scene Description package. A file name that ends in `.usdz`
selects the same type. The package is one file. AR viewers on phones
and tablets, web viewers, renderers and other 3D programs open it with
the design's look.

**What goes in.** MitCad writes the visible bodies, where the view
shows them. With *Selected bodies*, MitCad writes the selected bodies.
MitCad leaves out hidden bodies and hidden component occurrences.
Components stay a hierarchy. Each occurrence is a group with its
placement, and the group holds its bodies. Thus a viewer can move the
components apart. If Coordinates is set to the components'
coordinates, MitCad writes each body once, as its component has it.

**How it looks.** Each body's appearance becomes a material. The
material has the color, metal or not, roughness, clear coat, emission
and see-through for glass. A body without an appearance keeps its
color or the default gray. Faces with appearances of their own keep
them. A texture's image goes into the file with the projection that
the rendered view uses. A mesh imported with texture coordinates, such
as a glTF file's, keeps its own coordinates in the file when its
appearance's Projection is **Texture coordinates**. If MitCad cannot find an image, it writes the
base color, and the log says so. Curved faces are smooth and edges
are sharp. Refinement sets how finely MitCad divides the faces into
triangles.

**Size and orientation.** The file is in millimeters and says so. The
file stands Y up, as viewers expect. Thus the design shows in AR at
its real size and upright.

MitCad writes the file with its own code. It is not necessary to
install anything else. The command line writes the same file:

```
mitcad-cli export design.mitcad design.usdz
```

### glTF for the web and 3D viewers

glTF is the common file format of 3D on the web: viewers in browsers,
product catalogs and many 3D programs read it.

**Export.** File › Export with the type *glTF binary* or *glTF* writes
the design as a glTF file. A file name that ends in `.glb` or `.gltf`
selects the type. A `.glb` file is one file that holds everything. A
`.gltf` file is text, with the triangles in a `.bin` file and the
texture images as image files beside it. Keep these files together.

- **What goes in.** MitCad writes the visible bodies, or the selected
  bodies with *Selected bodies*. The components go in as a tree: each
  placed component is a group named after the component, with its
  placement, and it holds its bodies, named after the bodies. A
  component placed several times has one set of triangles in the file:
  each copy is a group with its own placement that uses the same
  triangles, so the file does not grow with every copy. Hidden bodies
  and hidden components stay out, and so does what **Isolate** leaves
  out while it is on.
- **How it looks.** Each appearance becomes a material with its name,
  color, metal or not, roughness, emission and see-through. Faces with
  appearances of their own keep them. Textures go into the file with the
  projection that the rendered view uses. MitCad scales large images
  down to 2048 pixels a side. If MitCad cannot find an image, the
  material keeps its color, and the log says so.
- **Size and orientation.** The file is in meters and stands Y up, as
  glTF requires. The viewer shows the design at its real size and
  upright.
- **Refinement** sets how finely MitCad divides curved faces into
  triangles, as for STL.

The web page export ([Web viewer](#web-viewer)) uses the same file
inside its page. The command line writes the same file as File ›
Export, for scripts ([Command line](command-line.md#command-line)):

```
mitcad-cli export design.mitcad design.glb
mitcad-cli export design.mitcad design.gltf --refinement high
```

**Import.** File › Open and File › Import read `.glb` and `.gltf`
files, also those whose data and images are in other files beside them.

- Each mesh becomes a mesh body named after its node. A mesh of several
  materials becomes a body per material.
- Each node that holds other nodes becomes a component named after the
  node, placed where the file places it. Nodes that are the same (as
  MitCad writes a component that is placed twice) become one component
  with an occurrence each. A node that scales or mirrors what it holds
  cannot be a component: its meshes come in where the file shows them.
- A file whose one top node holds everything is the design itself: its
  contents come in without a component for that node.
- Each material becomes an appearance with its name, color, metal,
  roughness, emission and see-through. Its color image, normal map,
  occlusion image and the image of metal and roughness go into the
  appearance as a texture. The file's metal and roughness values scale
  that image, as glTF scales it, so the body looks as the file means it.
- A mesh keeps the file's texture coordinates, so its image lies on the
  body as the file lays it: the appearance's Projection is **Texture
  coordinates**. A mesh without them gets the image as MitCad projects
  every texture, and the import's report says so. Move, Scale and Mirror
  keep the coordinates, also a scale that differs along the axes. A
  design with such an appearance, or with an image of metal and
  roughness, does not open in MitCad versions from before them.
- Meters become millimeters, and Y up becomes Z up.
- The import's report tells in words what MitCad did not take:
  animations, skins, morph targets, points and lines, compressed meshes,
  and extensions of the file that MitCad does not read.

A file comes back from MitCad as it went: the same components and
bodies with their names, placements and appearances. The bodies are
mesh bodies; use Convert Mesh to make solids of them.

### URDF robot for ROS 2

File › Export with the type *URDF robot for ROS 2* writes the design's
mechanism as a robot description for ROS 2 simulations. A file name that
ends in `.urdf` selects the same type. MitCad writes a package folder
beside the file, named after it: the URDF file in `urdf/`, a mesh of each
body in `meshes/`, and the `package.xml` and `CMakeLists.txt` that a
ROS 2 workspace builds as they are.

Each group of components that moves as one is a link: the grounded
components and the design's own bodies are the base, and rigid joints and
rigid groups join components into one link. Each joint becomes a URDF
joint with its axis and limits: a revolute joint without limits turns
freely, a slider without limits gets ±1 m, and cylindrical, pin-slot,
planar and ball joints become chains of single-axis joints. A link's mass
and inertia come from its bodies' materials, as Physical Properties shows
them. URDF holds a tree, so a joint that closes a loop is left out; the
status bar names it. The file is in meters, radians and kilograms.

### Drawings

A drawing shows the design on sheets of paper: views of it from the
front, the top, the side or a corner, sections and details. A
workshop, a supplier or a printed order needs such sheets. MitCad
keeps each drawing in the design itself, not in a file of its own.

#### Drawings in the design

**Where they are.** Drawings are in a **Drawings** folder in the
browser. The root's folder and a component's folder appear once they
have a drawing. A drawing in the root's folder shows the whole design.
A drawing in a component's folder shows that component. The
component's drawings go with the component: insert the component into
another design, or paste a new copy of it, and its drawings come too.
Delete the component, and its drawings go too.

**Creating one.** Use one of these:

- Create Drawing… in the drawing's Sheet group, or the Drawing workspace: a drawing of the whole design.
  With bodies or components selected, in the browser or the 3D view, a
  drawing of them (below).
- The context menu of a component in the browser: Create Drawing.
- The context menu of a Drawings folder: Create Drawing.

**A drawing of a few parts.** To draw one part of a large design (a
shop drawing of a single bracket, say), select it first: click the
component (Bracket:3) or the body in the browser or the 3D view, Ctrl+click
to add more, then choose Create Drawing… (the drawing's Sheet group, or
its button). The
drawing still goes into the design's Drawings folder, but it is named for
what you selected (Bracket:3 Drawing; Plate and Rail Drawing for two
items, Plate and 2 More Drawing for more) and its first **Base View**
shows only that: **Shows** is set to the component or the body selected,
or, for several items, to **The Selection** with the number of bodies
they hold (a component's bodies with those of the components inside it).
You can choose something else under Shows before you click, and rename
the drawing as any other. With nothing selected, Create Drawing makes a
drawing of the whole design, as before; a component's own Create Drawing
in the browser always draws that component.

A dialog asks for the first sheet's **Template** (refer to
[Templates and revisions](#templates-and-revisions)), its size, its
orientation, the projection method and the dimensioning **Standard**. A
template brings its sheet size, its projection method and its standard:
ISO starts on A3 in first-angle projection with ISO dimensioning, ANSI on
ANSI B in third-angle projection with ASME dimensioning. MitCad names the drawing
Drawing1, Drawing2 and so on, opens it and starts **Base View**: click
where the first view goes.

The dialog opens with the template, size, orientation, projection
method and standard that you chose last, so that you set them only once. At first,
or when the template you chose last is not offered (a template of
another project), it opens with ISO.

**Opening one.** Double-click the drawing in the browser. The drawing
takes the whole workspace: the sheet fills the area of the 3D view from
edge to edge, and the toolbar shows the **Drawing** tab with the
drawing's tools instead of Solid and Build. Above the sheet, one row
shows the drawing's name, its sheets as tabs, **+**, **Sheet…**,
**Add Revision…** and **Edit Parameters…**, which opens the design's
parameter table over the drawing; the drawing follows each change. In
the Floating layout the **Drawings** card takes the place of the
browser while the drawing is open: it lists the drawings of the design,
each with its sheets under it. The open drawing is in bold and the
sheet that you see is selected. Click a drawing to open it, or a sheet
to show it. A right-click on a drawing has Open, Rename, Delete and
Create Drawing…; **+ Drawing** under the list creates a drawing. The
other cards (the timeline, the Projects card, the Command card) are
hidden while the drawing is open, and the browser comes back when you
close it. In the Docked layout the browser and the Chat panel stay, so
you can open another drawing from the browser; the Command panel, the
Timeline, the Projects panel and the Configuration panel are hidden while
the drawing is open and come back as they were when you close it (one
you had hidden yourself stays hidden). The workspace selector's
**Drawing** opens the design's drawing in both layouts.
**Close Drawing**, the first button of the Drawing tab, shows the 3D
view again, with Solid and Build back and the tab you opened the drawing
from shown. **Home** in the title row closes the drawing too and shows
the Start page; a click on the design's tab then shows the 3D view.
If you are editing the sheet's title block and have not chosen Done,
MitCad asks before it leaves the drawing with changes: **Keep Editing**
goes back to the title block, **Discard Changes** leaves without its
changes, and Undo does not bring them back. MitCad asks the same before
it opens another drawing, starts Create Drawing…, closes or replaces the
design, or exits. Esc
ends the active tool, then clears the selection, and leaves the
drawing open. A right-click on the sheet while a drawing tool is on does
what Esc does in that tool, without a menu, as in a sketch: the first
right-click drops what is in progress (a line's first end, the edges a
dimension picked so far) and keeps the tool, and a right-click with
nothing in progress ends the tool. A right-button drag is not a click.
With no tool on, a right-click opens the menu of what is under the
pointer, or the sheet's menu, as before. A command chosen on the toolbar also leads back to the
3D view, but the single-key shortcuts of its commands (E for
Extrude, H for Hole and the others) do nothing while the sheet or its
panel has the keyboard, so a stray key does not leave the drawing. Nor
does a shortcut of several keys that you gave such a command, G, L for
example. Undo, Redo and Save keep their shortcuts.

**Fitting the sheet.** Use **Fit** on the drawing's bar or in the
**View** menu, press F6 (Cmd+0 or F6 on macOS), or double-click the
middle mouse button anywhere on the sheet. Home also fits the sheet.
The wheel zooms and a middle-button drag pans. To set a different key,
search for **Fit** in **Tools › Keyboard Shortcuts** and change its
**3D View** shortcut.

While a drawing is open, Delete deletes the selected views and
annotations of the drawing. It never deletes the bodies or features
selected in the design behind it.

**What is on a sheet.** In the Drawings card (in the Docked layout, the
**Drawings** panel under the browser, shown while a drawing is open),
each sheet lists what it holds: its **Frame**, its **Title Block**, its
views (a projected, section or detail view under the view it comes
from) and each view's dimensions and other annotations under it. After
the views come the items placed on the sheet itself: texts, surface
finish symbols, custom tables, drawn lines, arcs, circles and
rectangles, and the dimensions of what is drawn. Lines, texts and
hatches drawn in a view are listed under that view. Click
a view, an annotation or an item to select it on the sheet and see its
properties beside the sheet; the drawing opens and the sheet is shown
first when needed. Select something on the sheet, and its row is
selected in the list. Use Ctrl+click or Shift+click (Command+click on
macOS) to select several rows and edit them together beside the sheet.
Press Delete, or right-click and choose **Delete**, to delete what the
selected rows stand for; Undo brings it all back in one step. Click Frame or Title Block to edit the title
block on that sheet: its **Frame** and **Title block** options draw them
or leave them out (gray rows in the list).

**Managing sheets from the list.** Right-click a sheet in the Drawings
card for the same menu as its tab above the sheet, plus Add Sheet…:
**Rename…** renames that sheet, **Renumber Sheets** numbers the
drawing's default sheet names in their order, **Duplicate Sheet** adds a
copy of that sheet after it, **Delete Sheet** deletes that sheet and
what is on it (not for a drawing's only sheet; Undo brings it back),
**Edit Title Block** edits its title block, **Save as Template…** saves
its template, and **Add Sheet…** asks for a new sheet's size,
orientation and scale (*Sheets* below) and adds it after that one. They act on that
sheet alone, also in a drawing that is not open: the drawing open stays
open with its sheet shown, and when the sheet shown is deleted, the next
one shows (the one before when it was the last). Renaming or deleting a
whole drawing is on the drawing's row.

**Putting the sheets in order.** Drag a sheet's tab above the sheet left
or right along the other tabs and let go where the sheet belongs: the
whole sheet moves there with its views, annotations and title block, and
stays shown. The Drawings card lists the sheets in the new order, the
title blocks number them by it, and exporting all the sheets (a PDF's
pages) follows it. A click on a tab still only shows its sheet. Undo puts
the sheet back where it was, and the order is saved with the design.

**Renumbering the sheets.** After you put the sheets in order, the
default names no longer count up (Sheet3, Sheet1, Sheet2). Right-click a
sheet's tab, or a sheet in the Drawings card, and choose **Renumber
Sheets**: every sheet with a default name (Sheet and a number) takes the
number of its place, from Sheet1 on the left. A name of your own stays
as it is, and its place still counts, so the sheet after a custom-named
second sheet becomes Sheet3. Only the names change: the order, what is
on the sheets and the title blocks' sheet numbers stay. Undo puts the
old names back in one step. When the names already match, nothing
changes and the status bar says so. It works on a drawing that is not
open too.

**Duplicating a sheet.** Right-click a sheet's tab, or a sheet in the
Drawings card, and choose **Duplicate Sheet**: a copy of the sheet comes
right after it, with the same size, orientation, projection, template and
title block, and copies of its views, dimensions, annotations, text
notes and lines at the same places. The copy is shown when its drawing is
open. Everything on it is its own: edit, move or delete it, and the
sheet it came from stays as it was. A copied section or detail view
takes the next free letter, and a copied datum label the next free datum
letter, with the frames copied with it referring to the new letter. A
default name gives the copy the next free one (Sheet3); a name of your
own gives "Parts Copy". Undo takes the copy away in one step. A cut
sheet keeps its one sheet.

**Moving views to another sheet.** Drag a view's row in the Drawings card
onto another sheet of the same drawing, or right-click the view, on the
sheet or in the card. When the drawing has one other sheet, the menu names it:
**Move to Sheet2**. When it has several, choose **Move to Sheet** and the
sheet. The view goes there with everything on it: its dimensions, notes, inspection
balloons, sketches, lines, breaks and label. Select several rows with Ctrl+click or Shift+click
(Command+click on macOS) to move them together. A view keeps its place on
the sheet where it is free, and goes beside the other views where it is
not. A view at *The Sheet's* scale takes the scale of the sheet it goes to;
any other keeps its own. Undo puts it all back in one step.

The views made from a view stay on their sheet unless you move them too, and
they keep following it. A section, detail or auxiliary view on another sheet
than its parent keeps its letter, and its cutting line, circle or arrow stays
on the parent's sheet. Each names the other's sheet: *(SHEET 2)* in an ISO
drawing, *SEE SHEET 2* in an ASME drawing. A label you typed yourself stays
as you typed it. While the two are on different sheets the view is not kept
in line with its parent and does not take its breaks. Deleting the parent,
or its sheet, deletes the views made from it on the other sheets too; MitCad
says how many. A leader or an offset between a moved view and one that stays
is removed, and MitCad says so. A revolved cross-section lies on its parent
view and moves only with it.

**A sheet tab's menu.** Right-click a sheet's tab above the sheet, the
sheet shown or another, for that sheet's menu alone: **Rename…**,
**Renumber Sheets**, **Duplicate Sheet**, **Delete Sheet**, **Edit Title Block** and
**Save as Template…**. The
right-click does not show the sheet. A right-click elsewhere on the bar
(the drawing's name, the tabs' scroll arrows when the tabs do not fit,
empty space) opens no menu; the 3D view's menu never comes up while a
drawing is open.

**Hiding a view or a dimension.** The eye on a view's or an annotation's
row hides it on the sheet; click it again to show it as it was. A
right-click on the row has Hide or Show, and the sheet's menu has **Hide
View** on a view and **Hide** on a dimension or another annotation of a
view. A hidden item stays in the drawing with everything that refers to
it: it is only not drawn, so it is not printed or exported either, and
it stays hidden when you save and open the design again. Hiding is one
step for Undo. A hidden view takes its dimensions and other annotations
off the sheet with it, and the section lines and detail circles drawn on
it; the projected, section and detail views made from it stay, as they
show their own lines. A hidden section or detail takes its line or circle
off its parent view. Its row is gray (its annotations too); select it in
the list and its properties show **Show on Sheet**.

**Converting a view.** You can change how two views belong together
without placing them again. Everything on the converted view stays: its
dimensions, center marks, notes, breaks and the views made from it. Both
choices are in the view's right-click menu on the sheet and in the menu
of its row in the list, and each is one step for Undo.

- **Convert to Base View** on a projected view makes it a view of its
  own. It looks the same and stays where it is, at the same scale and in
  the same style. You can then move or delete the view it came from
  without losing it.
- **Convert to Projected View…** on a base view makes it a projected view
  of another view: click that view on the sheet, or press Esc to cancel.
  The view moves in line with the one you clicked and from then on moves
  with it. This works only when the view already looks as a view projected
  from that one would, for example a Right view and a Front view, and when
  both show the same bodies. If not, the status bar tells what differs
  and nothing changes.

The drawing stores only how its views are set up. MitCad draws the
lines from the design each time. When you change the design, the views
change with it. Undo and redo work for drawings too.

A view of bodies with only flat, cylindrical, conical, spherical and
toroidal faces is drawn from their exact edges. Exact edges are slow on
free-form faces, such as a modeled thread's, and on bodies with many
curved edges where such faces meet, such as a part read from a STEP
file with hundreds of cross holes, and where many such curved edges lie
on top of each other in the view, such as a railing seen along its
posts, its handrail's notches all drawn on the posts' circles: MitCad then draws the
view from a fine triangulation of the bodies, within a 2000th of their
size (0.06 mm on a 120 mm assembly), and draws its edges as straight
lines and arcs wherever they follow them, as polylines elsewhere.
Moving a view, or changing its scale or label, projects nothing again.

**Lines.** MitCad draws the lines of ISO 128's lighter set: visible
edges 0.35 mm wide; dimensions, tangent edges and thread roots
0.18 mm; hidden edges 0.18 mm dashed; hatching 0.13 mm; the frame
0.5 mm. A line or an arc drawn by hand can also be extra thick, 0.7 mm
(ISO 128's extra wide line: narrow, wide and extra wide at 1:2:4); a
DXF or DWG file has such lines on a layer of their own, `EXTRA_THICK`.
Its width and its pattern combine: a thick or extra thick line drawn by
hand can be dashed or a center line too, on a layer of its own in a DXF
or DWG file (`HIDDEN_THICK`, `HIDDEN_EXTRA_THICK`, `SECTION_LINE_THICK`,
`SECTION_LINE_EXTRA_THICK`).
The sheet on the screen, the PDF and the SVG file use the same widths.
On the screen a line is never narrower than a pixel; a dashed line
widened so keeps its dashes where the paper has them, the same length
and spacing at every zoom, as File › Print, the PDF and the SVG file
draw them: hidden edges 3 mm dashes 1 mm apart, a dashed circle's
dashes starting at the same point. Lines closer together than twice the visible line's width
(0.7 mm on the sheet) would run into a blot, so a view leaves out what
is smaller than that at its scale. A fillet or chamfer smaller than
0.7 mm on the sheet is drawn as a sharp corner: the edges on either
side meet, and its arc is left out. Its tangent edges are left out where
the view looks along them; where they run on along the view, such as
along a rounded tube seen from an angle, they are drawn as one thin line
along the corner that starts at the sharp corner. A tangent edge that runs that close to another edge
all along is left out too, and so is an edge shorter than the line is
wide. A tangent edge that comes that
close only in part, such as one running into the outline, is drawn
whole, and a hidden edge behind a seen tangent edge never takes its
place. Short pieces that together make a longer line, such as the
outline where it runs onto a fillet, are drawn. At a larger scale, or in a detail
view, the fillet shows again. Hidden edges that fall on one another,
such as a hollow part's inner edges at its front and at its back in a
front view, are drawn as one dashed line from end to end, and hidden
arcs on one circle as one arc, so that their dashes do not fill each
other's gaps and the line keeps reading as hidden. This holds for curved
hidden edges too, and for the edges of a view drawn from a
triangulation. Where a hidden edge falls on a visible one, such as an
inner rounded corner's edge behind the outer corner's tangent edge, only
the visible line is drawn: a visible line comes before a hidden one.

**Hidden edges in isometric views.** An isometric view, from above or
below, and a view projected from a corner of its parent draw their
hidden edges dashed, as the other views do, when their own *Hidden
Edges* is on. A new isometric view starts with it off, even when its
parent shows hidden edges, so turn it on in the view's panel or its
menu. In a view of an explode view the hidden edges of each part are
drawn where the explode view puts it, and the trail lines keep their
own thin long dash double dotted line. File › Print and the PDF, SVG,
DXF and DWG exports draw them as the sheet does. A section view never
draws hidden edges. An isometric view in a design saved with an earlier
version of MitCad draws no hidden edges, as before: its *Hidden Edges*
is off until you turn it on.

**Threads.** A thread is drawn by ISO 6410, not as its geometry,
whether it is modeled or cosmetic, in every view whose *Show Thread
Symbols* is on; a new isometric or shaded view starts with it off and
shows the hole or shaft as its edges show it (a modeled thread's real
geometry). Views of a design saved with an earlier version of MitCad
have it on, so they look as before. Hole Callout and dimensions of a
thread name it in either case. File › Print and the PDF, SVG, DXF and
DWG exports draw each view's threads as the sheet does. Seen from the side, the crests are
a visible line (a bolt's major diameter, a tapped hole's minor
diameter), the roots a thin line, and a visible line across marks
where the thread ends. Seen end on, the crest is a full circle and the
root a thin three-quarter circle. Where something hides the thread, a
nut or a wall, its lines are hidden like other edges: dashed when the
view shows hidden edges, otherwise left out. Other parts, such as the
nut itself, keep all their lines, and so does whatever else lies within
the thread on the same body: a cross hole through it, a socket in its
end, a flat or a keyway on it, a narrower bore below a tapped hole. Only
the thread's own lines are replaced: the edges of the faces that end the
thread stay, such as a tapped hole's mouth in a section view through it,
so the part's outline runs on to the hole. An isometric view draws
the thread the same way on its cylinder: the crests' outlines, the
roots' outlines as thin lines, and the visible half of the crest circle
where the thread ends. A tapered pipe thread's lines follow its taper.
The crests and the line across the thread's end take the width and
pattern a view's line style gives the part's lines (an extra wide part
draws them extra wide too); the roots stay thin. To dimension a thread,
click its thin root line (or its three-quarter circle seen end on) with
the Dimension tool's *Type: Auto*: the dimension spans the major
diameter and reads the thread's designation, `M40x3`, without Ø.
Clicking both thin lines gives the same one dimension. To dimension the
thread's length, click the line across the thread's end (*End Line of
Thread M40x3 of …* under the pointer; drawn where the thread ends inside
a bore or short of a shaft's end, not where a face ends it) and a
parallel line, such as the top face's line in a section, with *Type:
Linear*: the dimension follows the thread's length when it changes. Edit Line with
*This Edge* on a hole's edge seen end on draws the thread's crest
circle on it with that edge's line too. On a
tapered pipe thread it spans the major diameter at the thread's gauge
plane (at a tapped hole's opening; along a tapered shaft thread, the
gauge length from its small end), its extension lines from the end the
thread starts at. To
show only `M40`, type it in *Replace Value*: the dimension keeps
measuring the thread and follows a change of its size.

A cosmetic thread is drawn on the lines of the face it is on, so the
face has to fit the thread: a tapped hole's bore at the thread's minor
diameter, a shaft at its major diameter. When it does not, for example
an M40x3 (minor diameter 36.75) on a bore of 36, the view draws the
bore as it is, without the thread's lines, and its panel and the
message band say *thread M40x3 not drawn: the hole's Ø36 does not match
the thread's minor diameter Ø36.75*. Change the hole's diameter or the
thread's size so they fit. A thread that is hidden, outside a detail's
circle or in a cross-section (Section Type **Cross-Section**) gives no
such message.

#### Views

On a sheet the toolbar has two tabs: **Drawing**, shown when you open a
drawing, with the tools that work with the views, and **Drafting** beside
it, with the 2D tools that draw on the sheet's paper (see *2D drafting: the
Drafting tab on a sheet*). The tab you choose stays while you go from sheet
to sheet.

The Drawing tab has the drawing's tools in groups, after Close
Drawing: **Create** (the views' tools below), **Geometry** (center
marks, centerlines, lines and arcs, center patterns, edge extensions and
*Drawing sketches* below), **Dimensions**, **Text**, **Symbols** (datum
labels, feature control frames, surface finish symbols, weld symbols,
edge break symbols), **Tables** and **Export**. Each group shows buttons
for its main tools, and its name opens a menu of all its tools, as on
the other tabs; the active tool's button shows pressed. **Pin to
Toolbar** in a tool's row menu gives it a button of its own.

| Tool | What it makes |
|---|---|
| Base View | A view of the design: front, top, right, back, bottom, left, an isometric view from above or below, *Current View*: the direction the 3D view looks at the design now, with its up, or one of the design's named views by its name (its direction and up; a view saved in Perspective still gives a flat drawing view). Click where it goes. |
| Flat Pattern View | The flat blank of a sheet metal body, with its bend lines (see *Flat Pattern views* below). Click where it goes. |
| Projected View | A view seen from one side of another view. Drag it out of the view, or click where it goes. |
| Auxiliary View | A view seen square to a straight edge of another view, so that a face seen edge on there shows its true shape and size. Click the edge on a view, then where the auxiliary view goes (see *Auxiliary views* below). |
| Section View | A view of the design cut along a line. Click the line's two ends on a view, then where the section view goes. |
| Detail View | A circle of a view at a larger scale. Click the circle's middle on a view, then its edge, then where the detail view goes. It works on a model space view too (see *2D drafting: putting the model space on a sheet* below); Projected View, Auxiliary View and Section View do not. |
| Break | A view made shorter: a band of it is taken out. Click the band's two sides on a view. |

The hint over the sheet says what the active tool waits for. While you
place a view with Base View, Flat Pattern View, Projected View,
Auxiliary View, Section View or Detail View, the view itself follows the
pointer where a click puts it: its lines and its dashed box at the scale
it gets (a fitted base view's too), along the direction and with the
options you chose, on the grid and in line with the view it comes from
as the click places it (a view projected beside another moves along it
only, an auxiliary view along its projection line). The first time a
view is shown it may take a moment to work out; until then a dashed box
about its size follows the pointer. The outline is worked out once and
then only moved, so the pointer stays quick even for a large assembly,
and the view placed afterwards takes the same lines without working them
out again. If your computer is slow with large designs, turn off
*Preview drawing views while placing* in Preferences › Drawings: the tools
then show only the dashed box (Plot to Sheet and Model Space View only
their frame). The panel beside the sheet
shows the tool's options. A base view's *Shows* list names what it can
show: the whole design (in a component's drawing, the component) by
its name, each occurrence in it (`Arm:1`, `Arm:1/Pin:2`), each of
its own bodies, and, after a separator, the Flat Pattern of each of its
sheet metal bodies (`Plate Flat Pattern`) and of each one in the
components inside it, at any depth (`Bracket:1/Plate Flat Pattern`, see
*Flat Pattern views* below). A base view
also has its orientation, its scale
(*The Sheet's* on a sheet that has a base view or a scale of its own,
*Fit the Sheet* on another, unless you choose one), and whether it shows hidden
edges, tangent edges and shaded faces. On a sheet metal body, the short
edges across the thickness where a cut crosses a bend's tangent line count
as tangent edges: they are left out with *Tangent Edges* off and drawn as
thin tangent lines with it on. *Shaded* paints each body in the
color the 3D view shows it in (a body without an appearance in a neutral
gray), lit smoothly across curved faces with the edges between faces
kept sharp, under the view's lines; the sheet, its PDF and SVG and the
printout show the same colors. Each point of the view shows the face
nearest to you there: a hole's wall or a part behind a fillet stays
hidden behind it. A new appearance shows on the sheet when
the drawing is drawn again. *Edges*, beside *Shaded* and on unless you
turn it off, draws the view's lines over its shaded faces; off, a shaded
view shows its faces alone, without outlines, hole rims or the hidden
and tangent edges it would draw, on the sheet, in its PDF and SVG and
in the printout. The view keeps its size, and its dimensions and other
annotations stay attached; a DXF or DWG file, which holds no shading,
keeps the view's lines, also for a view of a linked design's drawing
placed on the sheet. Each view has its own Edges, saved with the
drawing; a view's panel and its menu offer Edges while the view is
shaded, and Base View's Edges is grayed while its Shaded is off.
*Thread Symbols*, below *Shaded* (and *Edges*) in
the view's panel and in its right-click menu, draws the view's threads
by the drawing convention (see *Threads* under Drawings in the design);
it is there when the view shows a thread.
A new view starts with it on, except an isometric view (a base view
from a corner or a view projected at a corner) and a shaded view, which
start with it off: they draw a thread as its faces' edges show it, a
cosmetic thread's hole or shaft with its own outline and a modeled
thread's real geometry, without the symbol's lines. Each view keeps its
own choice: turning it on or off changes neither the view it comes
from nor the views made from it, and turning *Shaded* on or off or
changing the orientation later leaves it as you chose it. When you
place a base view,
Projected View starts at once: each click beside the base view places
a view seen from that side. In third-angle projection, a click to the
right of the front view places the view from the right. In
first-angle projection, the view from the left goes there. A click at
a corner places an isometric view. Esc ends the tool.

**Auxiliary views.** An auxiliary view shows a face that is inclined to
the standard views in its true shape and size: a sheet metal flange bent
at an angle, a chamfer, a slanted boss. Find a view that sees the face
edge on, as a straight line, for example the front view of a part with a
chamfer along its top edge. Then:

1. Click **Auxiliary View** in the Drawing tab's **Create** group (after
   Projected View), or *Auxiliary View* in the view's right-click menu.
2. Click the face's edge on that view: a straight edge, or a planar face
   seen edge on. The straight edge under the pointer is highlighted
   before you click, as the Dimension tool highlights what it would pick.
   A curved edge, or an edge the view sees as a point, is not taken: the
   status bar says *Click a straight edge*, and the tool waits for
   another click.
3. Click where the view goes. A dashed box about its size follows the
   pointer along the line square to the edge, its projection line.

The new view looks square to the edge, along the view's plane, from the
side where you place it (in third-angle projection; in first-angle
projection, from the other side, as for projected views). It takes the
scale of the view it comes from unless you choose one, and it has the
usual options: Hidden Edges, Tangent Edges, Shaded, Edges, Thread
Symbols, Rotation, its label, breaks and line styles. The view it comes
from shows a viewing arrow at the edge, pointing along the direction of
sight, with a letter beside it, and the new view's label says `VIEW A`.
Its letters come from the same sequence as section and detail letters;
you can change it in the view's panel. Drag the letter, or, with the
view selected, the arrow's ring along its line, as you do a section's
letter and arrows; *Reset Label Position* puts the letter back.

An auxiliary view stays in line with the view it comes from: dragging it
slides it along its projection line, and moving the view it comes from
takes it along. Turning the view it comes from turns the projection line
and the auxiliary view with it. Its own Rotation frees it from the line,
as for a projected view; *In Line with Its Parent* in its panel turns
the alignment off and on. *Look the Other Way* in its panel looks at
the edge from the other side. The view follows changes of the design as
other views do. Dimensions, center marks, notes, detail views, section
views, local sections and projected views work on an auxiliary view as
on any other view; a dimension along the face measures its true length.

For a face that is inclined to every standard view, make an auxiliary
view of an auxiliary view (a secondary auxiliary view): first an
auxiliary view in which the face is seen edge on, then one square to
the face's edge there, which shows the face in its true shape. A Flat
Pattern view takes no auxiliary view, as it takes no projected or
section view.

**Flat Pattern views.** A Flat Pattern view draws a sheet metal body's
flat blank, so that you can dimension the blank on the drawing sheet.
There are two ways to make one:

- On an open drawing, **Flat Pattern View** in the Drawing tab's
  **Create** group (after Base View). Its *Shows* lists only the Flat
  Patterns: those of the design's own sheet metal bodies (in a
  component's drawing, the component's own), then those of the bodies in
  the components inside it. With one sheet metal body it is chosen at
  once, with several the first is, and you can choose another. Choose a
  scale (it starts at *The Sheet's* on a sheet that has a base view or a
  scale of its own, at *Fit the Sheet* on another) and click where the view
  goes. Without a sheet metal body the command is disabled, and its
  tooltip says why.
- From the model, **Create Drawing of Flat Pattern…** in the menu of the
  Flat Pattern row under the body in the browser, in the body's own
  menu, and on the Sheet Parts tab beside Export Flat Pattern. It asks
  for the new drawing's sheet as Create Drawing does, names the drawing
  for the Flat Pattern (`Plate Flat Pattern Drawing`) and places the
  Flat Pattern on it at *Fit the Sheet*.

Command Search finds both by "flat", "unfold", "blank" or
"development". You can also choose a Flat Pattern in a Base View's
*Shows*.

So one drawing of an assembly can hold the whole set: the assembly on its
first sheet, each part on a sheet of its own (its occurrence chosen in
*Shows*) and the Flat Patterns of the sheet metal parts on others. A
component's Flat Pattern is listed once, however many times the component
is placed, by the first place that shows it: `Bracket:1/Plate Flat
Pattern`. Its view does not depend on where the component lies: moving or
turning the component in the assembly leaves it and what you put on it as
they are.

The view uses the body's own Flat Pattern settings (its fixed
panel, x axis and Seen From side) and looks straight at the blank from
that side, so it shows the same picture as the cut sheet and the Flat
Pattern's DXF file; its orientation follows the Flat Pattern and cannot
be chosen. The view draws the outline, the holes and cut-outs, and the
bend lines as thin lines: up bends long dash dotted, down bends long
dash double dotted. Each bend line has a note with the bend's number in
the bend order, its direction, angle and inside radius (`1: UP 90° R3`),
the values of the bend table; clear *Bend Notes* in the view's panel to
leave the notes out. A **Bend Table** on the view lists the bends in the
bend order ([Tables and balloons](#tables-and-balloons)).
With *Tangent Edges* checked in the view's panel (or chosen for the body),
the view also draws each bend's two tangent lines, where the bend meets
the flat regions beside it, as thin lines: a contour roll's arcs, of its
profile and of its path, too. Each line is drawn once and only on the
material, not over holes or along the outline. Clear *Tangent Edges* and
they are left out; the bend lines and their notes stay as they are.
Check *Flip* in the view's panel to show the blank from the other side
of the body's Seen From, for that view alone: for a left-hand and a
right-hand part, or to give the shop the face that lies up on the laser
or the press brake. The flipped view is the Flat Pattern the body would
have seen from that side: the outline, holes and cut-outs mirrored, up
bends become down bends and the other way round, in the bend lines'
line styles, their notes and the view's Bend Table. Each bend keeps its
number, angle and radius, and dimensions on the view's bend lines stay
attached. Two views of the same body can show both sides at
once. Clear *Flip* and the view follows the body's Seen From again; when
you change Seen From in Edit Flat Pattern, a flipped view keeps showing
the side opposite it. Whenever a Flat Pattern view turns to the other
side (by *Flip*, or by a change of the body's Seen From), what you put on
it turns with the blank: dimensions, notes and other annotations on its
edges, holes and bend lines keep their edges and values, their texts and
dimension lines move to the mirrored places on the same features, and
detail views keep enlarging what they enlarged; lines, arcs, texts and
hatches drawn on the view and its local sections are mirrored onto the
same features (a text still reads from left to right, about the mirrored
place); tables stay where they are on the sheet. A Seen From change does
this for every Flat Pattern view of the body in the same undo step. When
you pick another Fixed Face in Edit Flat Pattern, the blank turns and
moves in its views, and what you put on them (details, breaks,
annotations, drawn lines, arcs, texts and hatches, local sections) moves
with it in the same undo step; a view with breaks refuses a Fixed Face
that would turn its blank by other than a quarter turn (remove its breaks
first). A Flat Pattern view has no projected, auxiliary or section views, only
details. Seen From names the surface you look at, and the blank is seen
from outside the sheet at that surface whichever face is fixed: a Face's
front (the side on its sketch, the material behind it) is seen from
below the sketch, so seen from the front the blank is the mirror image of
the sketch as you drew it, and seen from the back it is the sketch as
drawn; up bends rise towards you. A Flat Pattern made before MitCad
worked this way keeps its picture (in drawings, DXF files and cut sheets)
until you edit it: OK in Edit Flat Pattern gives it the side Seen From
names, which may mirror the blank in its views, and what you put on them
is mirrored with it onto the same features in the same undo step. To
place a view flipped from the
start, check *Flip* in **Flat Pattern View**'s panel before you click;
**Create Drawing of Flat Pattern…** places the view following Seen From,
and you check *Flip* in its panel afterwards. Flip changes neither the body's Flat Pattern
settings, its bend order, the cut sheets nor Export Flat Pattern and
Export Bend Table, and it is saved with the drawing and undone like any
other change. Drawings made before Flip existed open as they were.
Dimensions, notes, center marks and a hole table work on the view as on
any other, and a click on a bend line picks it as a line, for example to
dimension its length or its distance from an edge. On a Flat Pattern
view and on the views of the folded body alike, a hole's edge gives its
diameter, a rounded slot's end and a bend seen end on their radius, and
two straight flange edges the angle between them, measured on the
model's own circles and lines; an edge that is truly curved but no arc
is not taken for a straight edge by an angle. Its scale, rotation,
label, breaks and line styles work as on any base view, and you can draw
details of it, but no projected, auxiliary or section views. When you change the
body, the view follows. If the body's Flat Pattern can no longer be made
(the body is no longer sheet metal, for example), the view stays on the
sheet with the reason, and it comes back when the Flat Pattern can be
made again.

A section view takes its letters (A, B and so on) and hatches the cut
faces. *Look the Other Way* turns the view round. The section line
with its arrows and letters shows on the view you drew it on. A section
cuts the whole part through the plane of its line, and its line then
runs across the whole view, however short you drew it. Where it runs
along a visible line of the view, such as the tangent line where a flat
face meets a rounding, that line shows through its gaps and the two
read as one continuous line there; draw it a little off such a line to
keep its pattern readable. Check *Only Along
the Line* to cut only along the line you drew: the part is cut and
hatched there, the rest stays whole and is drawn as seen from outside,
and the section line shows just that stretch. A flange cut along one
radius, for example, shows that side's profile hatched and the other
side's outline. A detail
view is twice the scale of its view. Its circle and letter show on
that view.

**Half sections.** For a half section of a symmetric part, choose Drawing
› Create › Section View and check **Half Section** in its panel: click an
outside edge of the view, then the part's symmetry axis, then where the
section view goes. The cut goes only along that line, as *Only Along the
Line* does, so the section view shows the inside of one half beside the
outside of the other. To make every new section cut only along its line,
check **New Sections Only Along the Line** in the drawing settings (see
[Dimensions and notes](#dimensions-and-notes)); the full section stays the
default otherwise.

**Offset and angled sections.** To cut through features that do not lie
on one straight line, choose Drawing › Create › Section View and set
**Cut** in its panel. **Offset Section** cuts in steps: click the corners
of the line on a view, along the features and across between them, then
the last corner again, then where the section view goes. Each leg along
the line cuts at its own depth, and the section view shows every leg's
cut together, seen the same way; the steps across draw no line through
the cut. **Angled Section** cuts along legs that meet at an angle, at one
bend or more: click the line's start, its bends and its end, then the end
again, then where the section view goes. The view looks
square to the first leg, and what each further leg cuts is turned about the
bends into the first leg's plane, so that a hole on any leg shows
at its true distance and size. The section line on the parent is drawn
through its corners, thick at its ends and where it turns. A straight
section stays the default (**Straight**). *Only Along the Line* limits an
offset or angled section to the line you drew as it does a straight one.

**A section line square to an inclined edge.** Start the section line on a
straight edge of the view, or pass the pointer over one, and move away:
within a few degrees of the edge's direction, or of square to it, the line
turns exactly along it or square to it, and the angle shows beside the
pointer. The next corners of an angled section and a placed section's end
you drag turn the same way. A point of the view still wins, and Shift or
Alt places the corner freely.

**Section Depth.** A section view shows everything behind its cut. To leave
out what lies farther back, type **Section Depth (mm)** in Section View's
panel or in a placed section view's: the view then shows only what lies
within that distance behind the cut, and the cut faces stay the same. With
the section view selected, a dashed line on its parent shows where the
depth ends; drag the square in its middle to change it. An offset or angled
section has such a line behind each leg. Empty the field to show everything
again. The dashed line is never printed or exported, and a dimension on an
edge that the depth leaves out is marked broken. A cross-section shows
nothing behind its plane, so its field is grayed.

**Changing a placed section.** Click a section view (or one of its
letters) to select it: its line on the parent view shows handles. Drag a
straight or angled section's corner to move it; it snaps to the view's
points and, while [Snap to Grid](#dimensions-and-notes) is on, to the
grid, as Section View's clicks do (hold Shift to place it freely). An
offset section's ends slide along their legs, and dragging the middle of a
leg moves that leg across, its steps following. The section view updates
in place: it keeps its letter, its dimensions and notes (any that pick an
edge the new cut no longer shows are marked broken), its details, and it
keeps looking the way it looked. Drag one of the section line's arrows
(the round handle at each end) to move it away from the view or closer,
along its end of the line; its letter goes with it, and the cut does not
change. *Look the Other Way* in the view's panel turns the view and its
arrows round at any time, and each letter can still be dragged on its own
(*Reset Label Position* in its menu puts it back behind its arrow).

**Cross-sections.** A section view shows what the cut plane goes through
and, beyond it, the rest of the part as seen from the cut. A
cross-section shows only what lies in the plane: the cut faces, hatched,
and their outlines, nothing behind them, so it is smaller and quicker to
read (a shaft's or a rib's profile, for example). Choose **Section Type**
in the Section View tool's panel: **Section View** (the default) or
**Cross-Section**. A cross-section's **Placement** is **Removed** (a view
of its own beside the view, with its letters and *SECTION A-A*, placed
with a third click as a section view is) or **Revolved**: turned a
quarter about its line onto the view you drew it on and drawn there, over
its line, at that view's scale, with no letters or caption; two clicks
make it. A revolved section follows its view when the view moves, turns
or changes scale. Select a section to change its **Section Type** or
**Placement** in its panel: the view stays the same view, with its letter
and line, and it follows the model as before. Drawings made before keep
their sections as section views, unchanged. Cross-sections print and
export (PDF, DXF, SVG) as shown. A removed cross-section may also be cut
along an offset or angled **Cut**: it shows the cut faces of each leg of
the line, side by side as a section view along that line shows them, with
no line where the cut moves from one leg to the next, also on a body that
is Not Sectioned, which shows only its outlines there. A revolved
cross-section is turned about a straight line, so **Placement** offers
**Revolved** only while **Cut** is **Straight**: choosing **Offset Section**
or **Angled Section** sets it back to **Removed**, and a selected section
along such a line offers only **Removed** in its panel. A revolved section is drawn with narrow lines, so that it does not
read as an edge of the view it lies on.

**Local sections.** To show something inside a part in the view itself,
without a section view of its own, choose Drawing › Create › Section
View, check **Local Section** in its panel and set **Local Section Depth
(mm)**. Click the corners of a boundary around what you want to see, the
first one on a base or projected view, and click the first corner again to
close it. Inside the boundary the part is cut away to that depth from its
front (the side nearest you), and the faces cut there are hatched; the rest
of the view keeps its outline. A depth deeper than the part cuts through
it. Select the view to change a local section's depth in its panel, or to
remove its local sections. A view can have several local sections as long
as their boundaries do not overlap. They move, scale and turn with the
view, show in its detail views, and print and export as shown; the views
projected from it show the part whole.

The boundary is drawn on the view as a thin line, and the part is cut
exactly along it. **Local Section Boundary** in the panel says how it
runs: **Freehand** (the default) draws a thin wavy line through your
clicks, as drawings show the edge of a local section by hand; **Spline**
draws a smooth curve through them; **Straight** joins them with straight
lines. With **Sketched**, first draw a closed outline in the view with
the Line and Arc tools (lines and arcs that meet end to end, or a single
circle), then click one of its lines: the outline becomes the boundary.
The lines you drew stay on the view, and the local section follows them:
drag or edit a line or arc of the outline and the local section changes
with it. While you move a corner one line at a time, the local section
keeps its last shape until the lines meet again. To delete a line of the
outline, remove the local section first.

The depth can also be picked where you can see it: set **Local Section
Depth From** to **Picked on a View**, draw the boundary, then click an
edge, an axis or the center of a hole on a view beside it (one projected
from the same view, looking across it). The cut runs through what you
clicked, square to the view, and moves with it when the model changes.
An edge has to lie across the view (a step's edge seen from the side),
not run toward you. If the edge or the view you picked on goes away, the
view says so and cuts at the depth value until you pick again. Select
the view to change a local section later: **Local Section Depth From**
switches between the value and a pick, **Pick Depth Again** takes a new
pick, and **Draw Boundary Again** lets you draw its boundary anew on the
view while it keeps its depth.

**A section's letters.** The two letters beside a section line's arrows
can each be dragged on the sheet, anywhere around their arrow; the other
letter, the line and the arrows stay. A letter keeps its place from its
own arrow when the view moves or the section looks the other way, and
prints and exports where it is shown. Right-click a dragged letter and
choose **Reset Label Position** to put it back behind its arrow. The
section view's own label (*SECTION A-A*) moves on its own, as the next
paragraph says. How far the letters stand behind their arrows by default
is the drawing's **Section Letter Gap**.

**The scale under a view.** A view drawn at another scale than the
sheet's says so in its label: *SCALE 1:2* under a base, projected, Flat
Pattern or model space view, and *SECTION A-A (1:2)* or *VIEW A (1:2)*
after a section's or an auxiliary view's name. The scale goes away when
the view and the sheet have the same one again. A detail view's label
always has its scale, and a label you type yourself stays as you typed
it. Prints and exported PDF, SVG, DXF and DWG files show the same labels.

**A view's label.** The label under a section or detail view
(*SECTION A-A*, *DETAIL B (2:1)*) is dragged on the sheet with the
selection tool like any other item: press on its letters and move it
anywhere around the view, above, below or beside it, for example off a
dimension's extension lines. The view stays where it is, and the label
keeps its place from the view when the view moves. Right-click the view
and choose **Reset Label Position** to put the label back under the
middle of the view. How high its letters are is the drawing's **View
Label Height** (5 mm unless you set one, in the Drawing settings below);
the letters beside a section line's arrows and a detail circle's letter
are as high, so that they match the label.

On a sheet with zones (see *Zones* under
[Templates and revisions](#templates-and-revisions)), the label can also
say where the view was taken from. Select a section or detail view and
check **Show Zone in Label**, or choose it in the view's menu:
*DETAIL A (4:1)* becomes *DETAIL A (4:1) (SHEET 1 A2)*, the sheet and the
zone of the detail's circle, or of the middle of the section line. It
follows when you move the circle, the line or the view they are on. While
the sheet has no zones, the label stays as it was. A view on another sheet
than the one it was taken from names that sheet and the zone there:
*(SHEET 1 A2)*, or *SEE SHEET 1 A2* in an ASME drawing.

**Changing a view.** Click a view to select it. Drag it to move it. A
view projected from another, and a section, stay in line with that
view: they move only along it. A view projected from a detail lines up
with the detail's middle. A view that moves takes the views made from
it along. A break shortens its own view, and the projected views beside,
above or below it that have **Inherit Break** on: these take its breaks
across the axis they share with it, with the same gap, so that both
views stay in line when you add, change or remove the parent's breaks.
A projected view you add has Inherit Break on; a view of a drawing made
before has it off and keeps its full length until you turn it on. With
it on, the view's own breaks run only the other way; turning it off, or
adding a Break of its own across the axis it shares, keeps the parent's breaks
as the view's own, which you can then change
on their own. A section, a detail and a view turned on its own keep
their full length. When you click a break's sides on a view in line
with a broken parent, a click near a side of the parent's band (where
this view shows that place, or near the parent's break line) snaps to
it, and a break whose two sides are those of the parent's band takes
its gap; then the view's corners and edges snap as usual, and, while
**Snap to Grid** is on, the grid. Hold Shift or Alt to place a side
exactly where you click. The panel lists each of the view's own breaks
with its **Break Start (mm)** and **Break End (mm)**, model millimeters
along the break's direction from the view's origin (the same numbers
in views in line with each other); type a value to move that side. A
break that would overlap another is refused. The panel shows the selected view's
properties. When they are more than the screen or the window has room
for, they scroll in the panel. When bodies or occurrences that a view
shows have been deleted from the design, the panel says so in amber
above the properties, each warning once with how many times it applies,
such as *an occurrence is gone (49 times)*:

- A base view: its orientation (*Current View* takes the 3D view's
  direction again, a named view's name takes that view's direction; the
  view keeps that direction when the named view is changed or deleted
  later, and its orientation then reads *Given*), and what it shows (*Shows*, the same list as the
  tool's). The heading *Shows* says how many of the bodies the view
  draws; click its arrow to open the list under it, and again to fold
  it. The open list takes the room the panel has beside the other
  settings and scrolls when there are more rows, so a large assembly
  never covers them. Each box you check or clear redraws the view, and
  the list stays open, unfolded and scrolled where it was, so you can
  clear one body after another. A Flat Pattern view names the Flat
  Pattern it shows and has *Bend Notes* and *Flip* instead.
  Beside each row, the *Hidden* and *Tangent* boxes say whether the view
  draws that body's hidden and tangent edges. A row you have not changed
  follows the view's *Hidden Edges* and *Tangent Edges*; check or clear its
  box to choose for that body alone, so an assembly drawing can show the
  hidden edges of two ribs and of nothing else. A component's row checks
  or clears the boxes of all its bodies; a body's own choice wins over its
  component's. The chosen body's edges are drawn dashed where any other
  body (or the body itself) covers them. Right-click a row and
  choose *Use View Style* to make it follow the view again. Views
  projected from the base view, and its sections and details, draw the
  same choices unless they have a style of their own.
  From the keyboard, click a row's name (or move to it with the arrow
  keys): Space checks or clears its visibility box. Right moves to its
  *Hidden* box and on to its *Tangent* box, Left back to the name, and
  Space checks or clears the box you are on; Up and Down keep to that
  column. On an occurrence's name Right unfolds it, or goes to its first
  row when it is open; reach an occurrence's boxes with Up or Down from a
  body's box beside it. While the list is open, the panel is at least as wide as the
  longest name needs beside the two columns, so no name is cut; folded,
  the panel has the width you gave it again.
- A projected view: the side of its view it is on.
- A section: its letter, its *Section Type* and *Placement*, its hatching,
  *Only Along the Line* and *Look the Other Way*.
- A detail: its letter, its circle's radius and its circle's center
  (*Center X* and *Center Y*, in millimeters on the sheet). While the
  detail is selected, its circle shows in blue on its view: drag the
  circle to move it.
- Every view: its scale, its edges, its label and *In Line with Its
  Parent*. A base view's scale can *Fit the Sheet*: the largest standard
  scale that leaves room for more views beside it. When the view fits the
  room above the title block at no standard scale, MitCad says so.
  Another view takes its view's scale (a detail twice it) unless it has
  its own; the list shows the scale that gives. Besides the standard scales in the list,
  you can type any ratio of two positive numbers, such as `2:3` or
  `1:1.5`, and press Enter. A text that is not a ratio shows a red
  border and changes nothing. Drawings write a scale as 1:X or X:1
  (ISO 5455), so after Enter the field shows 2:3 as 1:1.5, and so does
  a detail's label. The tools' *Scale* option takes a typed ratio the
  same way. On a sheet whose Units are inches or feet the list also
  offers the architectural scales after the ratios, `3" = 1'` down to
  `1/16" = 1'`, and you can type one of your own as inches to feet:
  `5/8" = 1'`, `1 1/2" = 1'-0"` or `1" = 10'` (fractions, mixed numbers
  and decimals for the inches). The view is drawn at that ratio
  (`3/4" = 1'` is 1:16, `5/8" = 1'` is 1:19.2) and keeps the notation:
  the field, a detail's label and the title block's SCALE write
  `5/8" = 1'-0"`, not 1:19.2. Choosing a ratio again writes the ratio.
  *The Sheet's* keeps the view at the sheet's scale: the first base
  view's, which the title block's SCALE gives. Change that view's scale,
  or the Scale in **Sheet…**, and every view at The Sheet's is drawn again at the new one. The first
  base view does not offer it, because the scale is its own; if you
  delete that view, a base view at The Sheet's that takes its place keeps
  the scale it had.
  A view of a linked design's drawing (Insert Drawing View…) takes them
  the same way and keeps the notation in its Scale field; at Its Own
  Drawing's scale it writes that view's scale as its drawing does.
- Every view but a detail: its **Rotation** in degrees,
  counter-clockwise. The view turns on the sheet about the middle of its
  box. The views made from it turn with it, and so do its dimensions,
  notes and symbols, the lines and texts drawn in it, and the circles of
  its details: they keep showing what they showed. A horizontal
  dimension turned a quarter becomes a vertical one; turned another
  angle, it keeps measuring along the same direction of the design. A
  view with breaks turns by quarter turns only. A detail turns with its
  view. The view's menu also has *Rotate 90° Left* and *Rotate 90°
  Right*.

You can turn a view to another direction while sections or details
are drawn on it or on the views made from it: a base view's
orientation, a projected view's side, *Look the Other Way* of a
section, or the projection method of the sheet. The views made from it
follow. A section line stays where you drew it on its view and cuts
what that view shows there now; a detail keeps its circle where it is
on its view. Dimensions and notes on them follow the edges they picked;
one whose edge the turned view no longer shows is marked broken, as when
the design changes. Delete removes the view and the views made from it.

**Several at once.** Ctrl+click or Shift+click a view or an annotation
(a dimension, a note, a symbol, a table, a text or a line drawn on the
sheet) to add it to the selection, or to take it out. A drag with Shift
still moves the item it starts on, and places a dimension freely.
Delete deletes everything selected, and a drag of one of them moves
them all, each as one undo step.

**Selecting with a box.** Drag on the blank sheet to select with a box,
as in the 3D view: from left to right it selects what lies inside the
box, from right to left also what the box crosses. Hold Ctrl or Shift
to add to what is selected. Delete then deletes everything selected in
one step, and one Undo brings it all back.

**Editing several at once.** With several items selected, the panel
shows, besides *Color* and *Delete*, the rows of the single item's panel
that every selected item has, under the same names:

- views: *Scale*, *Rotation (°)* (not with a detail view selected: it
  turns with its parent), *Hidden Edges*, *Tangent Edges*, *Shaded* and
  *Center Marks*;
- dimensions: *Prefix* (lengths, radii and diameters), *Tolerance* (all
  angles or none), *Inspection outline*, *Decimals*, *Text Before*, *Text After*, *Arrows*
  (lengths, diameters and angles) and *Text Height (mm)*;
- notes, texts and balloons: *Text Height (mm)*;
- datum symbols: *Terminator* and *Text Height (mm)*;
- surface finish symbols: *Surface*, *Requirement*, *Rotation (°)* and
  *Text Height (mm)*;
- weld symbols: the *Weld Symbol* fields and *Text Height (mm)*.

A row shows the value the items share. Where they differ it is blank
(*Varies*), and a check box is partly checked; it changes nothing until
you choose or type a value. The value is then set on every selected item,
the other fields of each kept (a weld symbol keeps its other fields), as
one undo step. An item that cannot take the value stays as it was, and
the status line says how many were not changed. A view's rows show only
when only views are selected; with items of several kinds the panel
shows the rows they all have (a note and a dimension: *Text Height* and
*Color*). On the menu of one of several selected views, *Hidden Edges*,
*Tangent Edges*, *Shaded* and *Center Marks* act on all the selected
views: checked when it is on in all of them, a click turns it on in all,
or off when it was on in all. A section view draws no hidden edges and is
left out of *Hidden Edges*.

**Copy and Paste.** Copy (Ctrl+C, Command+C on macOS, or **Copy** on the
menu of what is selected) copies the selected views, with everything on
them, and the selected annotations, text notes and lines. (To move a view to
another sheet rather than copy it, use **Move to Sheet2**, or **Move to
Sheet** when the drawing has several other sheets.) Paste (Ctrl+V,
or **Paste** on the blank sheet's menu) pastes the copies on the sheet
shown: at the pointer, or where the menu was opened; from the keyboard
with the pointer off the sheet, a little beside the originals on their
sheet, in their places on another. The copies are new items, selected
after the paste, and the paste is one undo step. A projected, section or
detail view needs its parent view, and an annotation its view: copy them
together, or paste onto the sheet where the parent or the view is;
otherwise MitCad says so and pastes nothing. Views of linked designs'
drawings are copied and pasted as the other views are.

Copies also paste onto another sheet and into another drawing of the
same design: open that sheet or drawing and paste. The copies keep
their links to the design's bodies and edges, so their views and
dimensions show the same geometry. In another drawing a view's parent
view, and an annotation's view, must be copied with it. Into a drawing
of another design only text notes and lines that are not attached to
the model are pasted; when the copies hold views, or annotations and
lines attached to the model, MitCad says that they belong to the design
they were copied from and pastes nothing.

**The sheet's menu.** Right-click a view for its menu: Projected View,
Section View, Detail View and Break start from it; Hidden Edges, Tangent
Edges, Shaded, Edges (a shaded view's), Center Marks (and a section's Hatching) switch as in its
panel; Convert to Base View or Convert to Projected View…, Hide View and
Delete View. Right-click an annotation for Edit Text… (a note or
a text), Tolerance… (a dimension or a frame) and Delete; the sheet
itself for Sheet…, Add Revision… and Add Sheet…. Copy ends the menu of
what is selected, Paste the blank sheet's. Double-click a note or a text
to change its text.

**A line of its own.** Right-click an edge of a view and choose *Edit
Line…* to draw that edge with another *Width* (Thin, Thick, Extra Thick)
and *Pattern* (Continuous, Dashed, Center Line, Long Dash Double Dot) in
that view. *Applies To* chooses This Edge, Its Body (every line of the
body, for example an adjacent part drawn long dash double dotted as
ISO 128-3 shows it) or Its Component (every body of the component). An
edge's own choice wins over its body's, and a body's over its
component's; hidden lines stay dashed. The choice follows the edge when
the design changes, and the PDF, SVG and DXF exports and print draw it
too (DXF with line types and line weights). *Reset to View Style* draws
the lines as the view draws its others again.

*Color* draws the lines in red, yellow, green, cyan, blue, magenta or
gray (*Auto* is the sheet's black), on the sheet, in print and in the
exports (DXF and DWG on a layer of their own). Clear *Show line* to leave
the lines out of the view altogether, for example a few of the many lines
of a knurled area; a body's or a component's hidden lines go with them.
To change several edges at once, Ctrl+click them in the view (a second
Ctrl+click lets one go), then right-click one of them: *Applies To* is
*Picked Edges* and one OK changes them all, undone in one step. A line
left out cannot be clicked, so the view's panel shows *Show All Lines*
with how many choices leave lines out; *Reset to View Style* of Its Body
or Its Component brings their lines back too.

**Hiding one edge.** Right-click an edge of a view and choose *Hide Edge*
to leave it out of that view; your other views still draw it. To hide
several at once, Ctrl+click them first, then right-click one of them and
choose *Hide Edges*. A hidden edge stays hidden when the design changes and
after *Update from Model*. To bring one back, select the view and click
*Show Edge (1)…* in its panel, or *Show Edges (3)…* when three are hidden:
the list names each edge by its length or radius and its body, and marks it
on the sheet as you point at it. Choose the edge, or *Show All*. This is
separate from the view's *Hidden Edges* check box, which draws the edges
that lie behind the part as dashed lines.

**Hiding one center mark.** Right-click an automatic center mark or
centerline of a view and choose *Hide* to leave just that one out, as you
hide an added annotation; it stays hidden when the design changes and
when *Center Marks* is cleared and checked again. *Show All Center Marks*
in the view's panel brings the hidden ones back.

**Hiding a body or component in a view.** Right-click a body in a view and
choose *Hide Body* or *Hide Component*, then *In This View*, *In All Views*
or *In All Other Views*. *All* means every view of the drawing, on all its
sheets. To hide several at once, Ctrl+click an edge of each body and
right-click one of the edges. The view keeps its place and scale, and views
made from it still show what you hid. The Bill of Materials still lists a
hidden component; dimensions and balloons on it come back when you show it
again. To bring something back, right-click the view and choose it by name
in *Show Hidden*, or *Show All*. A component stays hidden when bodies are
added to it, and the 3D view does not change.

**Hatching of each body.** A section hatches each body's cut faces in a
pattern of its own: bodies whose cut faces touch get different
directions (45° or 135°) or spacings, and one body keeps its pattern in
every section, detail and broken view of the sheet. Library parts that
are drawn whole in sections, such as screws, nuts, washers, shafts, pins
and keys, are not cut: they show their outline without hatching, while
the parts around them are cut. A bearing is cut as a whole; to draw its
balls whole while its rings stay cut, set each ball the section cuts to
Not Sectioned as below. Right-click a cut face (or an edge of a body) in a
section or a detail and choose *Edit Hatching…* to change it for the
sheet. *Applies To* chooses Its Body or Its Component. *Section* chooses
Automatic, Cut or Not Sectioned (a ball or a pin drawn whole, with its weld
beads, weld symbols and the model's annotations on both sides of the cut).
*Angle*
(Automatic, 45°, 135°) and *Spacing* (Automatic, or millimeters on the
paper) fix its pattern; the bodies beside it keep clear of it. *Reset to
Sheet Hatching* gives it back to the sheet. The choices are saved with
the drawing, and the PDF, SVG, DXF and DWG files and print draw them.
The view's Hatching switch still turns all hatching of the view off.

A view shows the visible bodies of the design or of its component. A
view whose bodies are gone keeps a red box where it was, with the
reason, and the status bar says it too. Select the box to delete the
view, or undo to bring the bodies back.

#### Dimensions and notes

The Geometry, Dimensions, Text and Symbols groups have the annotations'
tools, as icons:

| Tool | What it makes |
|---|---|
| Dimension | A dimension; what you click chooses which (*Type: Auto*). Click one circle for its diameter, one arc for its radius, or one straight edge for its length, then where the dimension goes. An edge that looks like an arc in the view without being stored as one, such as a bend's edge where a Sheet Cut across the bend meets it, seen along the bend, is an arc too: its radius is the bend's (R9 for a bend of radius 9), not the straight distance between its ends. Click two edges, circles or corners for the distance between them: where you place it chooses horizontal, vertical or aligned. A corner can also be where a rounded end or a turned part seen from the side ends, drawn as a straight line: click close to it (*Corner of …* under the pointer), and farther along the line for the circle or the round face. Two edges that are not parallel give their angle: of the four corners their lines make, the one you place it in, inside the part between the edges or outside it, from one edge's line run on past the corner (a chamfer's 45° from the line of a bore); the preview shows which as you move, and switches to the other angle as you cross a line. To measure the other corner of a placed angle, right-click it and choose *Flip to Supplementary Angle*; dragging its value never changes the corner. With *Type: Angle*, an Edge Extension's line and a Line drawn in the view that starts or ends on the part (so it follows the part) can be one of the angle's two lines (*Line of Edge Extension*, *Line in View* under the pointer). A Circle or an Arc drawn in the view that follows the part can be dimensioned as the part's own circles: click a circle for its diameter or an arc for its radius (*Circle in View*, *Arc in View* under the pointer), or its center (*Center of Circle in View*) and an edge, a corner or another center for the distance between them; *Type* Radius, Diameter, Tangent Near and Tangent Far take it too. The dimension follows the circle when the part changes; type `PCD` into *Text After* for a pitch circle's `Ø60 PCD`. The two lines of a bore or a shaft seen from the side or cut in a section give its diameter, written with Ø; *Type: Linear* keeps the plain distance. On a threaded bore or shaft, a click on the thread's thin root line, on a crest line, or seen end on on the thin three-quarter circle or the crest circle (*Thread M40x3 of …* under the pointer), or on the bore's or shaft's own lines, gives the thread's dimension: it spans the major diameter (a tapped bore's root lines, a bolt's crest lines) and reads the thread's designation as the thread table writes it, `M40x3`, without Ø. *Text Before*, *Text After* (`-6H`), *Replace Value* (`M40`) and *Tolerance…* work on it as on any dimension; it follows a change of the thread's size, and is marked broken when the thread is removed. *Type: Diameter* keeps the bore's or shaft's own Ø. To dimension to the sharp corner of a rounded or chamfered corner, draw an Edge Extension on its two edges and click where its lines cross (*Intersection of Edge Extension*). To start a dimension's extension line clear of the part, click the outer end of a center mark's line (*End of Center Mark*) or an end of a centerline (*End of Centerline*): the extension line starts just beyond it, and the dimension follows the center line's length and the model. A click elsewhere on a center mark's line still picks the circle's center. *Type* can force Linear (horizontal or vertical, after the picks), Aligned, Angle, Radius, Parallel to Edge, Perpendicular to Edge, Tangent Near, Tangent Far or Diameter (**D** starts the tool while a drawing is open). *Parallel to Edge* and *Perpendicular to Edge* measure on a tilted part without an auxiliary view: click the two edges, circles or corners to dimension, then a third click on a straight edge of the same view (the hint says *Click the edge that sets the direction*), then where the dimension goes. The value is the distance between the first two clicks along that edge, or square to it, and the dimension is drawn that way; it follows the edge when the part changes or the view is turned, and is marked broken, with the reason, when the edge is gone. In a placed one's panel, *Direction* switches between the two and keeps the edge; *Horizontal*, *Vertical* or *Aligned* drop it. With *Auto*, *Linear* or *Aligned*, you can also choose the direction after the two clicks: right-click, choose *Parallel to Edge* or *Perpendicular to Edge*, click the edge, then where the dimension goes; *Cancel* drops the clicks as Esc does. *Tangent Near* and *Tangent Far* measure from a straight edge or a corner to the near or far side of a circle, an arc or a round face: click the two in either order. To choose a side for each of two circles or arcs, right-click them (*Between two radii* below). |
| Ordinate | A point's distance from an origin along the view's x or y, with its sign. Click the origin, the point, then where the value goes. The origin stays: click the next point and place its value, as many as you like. *Direction* chooses the axis (Horizontal: the view's x, Vertical: its y) for the values placed after it; where you place a value never changes its axis. **Esc** drops the origin, so the next click is a new one: for a vertical series, choose *Vertical* and click its origin. Another tool or sheet drops it too. |
| Baseline | Several dimensions at once: from the first point to each of the others (Baseline) or from each to the next (Chain). Click the points, then a free place. |
| Center Mark | Center lines across a circle, or the centerline of a hole or a shaft seen from the side. Click the circle or the round face. |
| Centerline | A centerline through two circles, or between two edges. Click the two sides of a curved slot for its center arc, through the centers of its ends. A circle seen edge on (a turned part's rim seen from the side or in a section, drawn as a straight line; *Edge-on circle of …* under the pointer) counts as a straight edge: two such rims, or a rim and a parallel edge or a section's cut line, give the centerline halfway between their lines, square to the axis and as long as the longer line, for example across the middle of a turned part between its two end faces. It follows the design when the part changes, and *Start Offset* and *End Offset* move its ends. Two circles drawn on one line, circles seen end on, and circles seen at an angle (drawn as ellipses, for example on an isometric view; *Circle of …* under the pointer) give the line through their centers. |
| Line | A line drawn by hand, outside the design. Click its two ends. On a view a click snaps to the end or the middle of an edge (also of the straight line a rounded end or a turned part shows from the side), to the center of a circle or an arc, or to a circle's or an arc's quadrant (its point to the right, left, top or bottom of its center, as the view lies), near it (the point shows under the pointer; hold **Alt** to click freely). A point that snapped follows the design: the line moves with the corner, the middle, the center or the quadrant when the design changes. *Drawn: In the View Clicked* keeps it in the view under the first click, so that it moves, scales and turns with the view; *On the Sheet* keeps it on the paper. *Width* (Thin, Thick, Extra Thick: 0.7 mm) and *Pattern* (Continuous, Dashed, Center Line, Long Dash Double Dot) combine freely, a thick dashed line for example; the line's panel changes either later. |
| Arc | An arc drawn by hand: click its center, its start, then its end, counter-clockwise. Its clicks snap as a line's do, so an arc can run from one center to another. In a view or on the sheet, as a line. |
| Circle | A circle drawn by hand: click its center, then a point on it; the circle follows the pointer after the first click. Its clicks snap as a line's do, and its *Drawn*, *Width* and *Pattern* are a line's. For a pitch circle, click the center of the pattern (a hole or a shaft there) and then the center of one of its holes: when the pattern's radius changes, the circle follows the holes, and so does a **Dimension** of its diameter. Its panel is an arc's. Selected, a circle shows a grip on its center and on each quadrant: drag the center to move the circle, a quadrant to change its radius. A grip snaps as a line's end does (to a point of the view, else to the grid with Snap to Grid on; hold **Alt** or **Shift** to place it freely), and each drag is one **Undo** step. |
| Rectangle | A rectangle drawn by hand: click two opposite corners; its sides run along the sheet. Its four sides are added in one step (one **Undo** takes them all away), each with the tool's *Width* and *Pattern*. Its clicks snap as a line's do: a corner that snapped follows the design, and so do the ends of the two sides that meet there. The pointer over a side marks the whole rectangle, and a click there selects it, with a handle on each corner: drag a corner to resize it (the opposite corner stays, the sides stay joined and along the sheet; the corner snaps as a line's end does), or drag a side to move it whole, each one **Undo** step. To work on one side alone, select it with a box: giving that side new ends makes it a line of its own, and the other three stay separate lines from then on. A rectangle drawn before MitCad kept its sides together stays four separate lines. |
| Hatch | Hatch lines in a closed area of a view: click inside it. The area is what the view's edges and the lines and arcs drawn in that view close around the click, its holes left out, so a line or two drawn across a part close an area of their own. *Angle* (45°, 135°) and *Spacing* (mm of paper) start as a section's hatching (45°, 2.5 mm); the hatch's panel changes them later. |
| Center Pattern | Center marks on every hole of a pattern in one step. Click one hole seen end on: MitCad finds the holes of the same size of that body the view shows. On a bolt circle it draws the circle through their centers (an arc when they stand on a part of it) and a line through each; in a row, the line through them; else a center mark on each. |
| Edge Extension | Thin lines that run straight edges on: two edges to where their lines meet (a corner rounded or chamfered away), or one edge beyond both its ends (*Edges: One, Both Ways*; how far, in millimeters of paper, is its *Length* in the panel: 10 unless set). Where the lines of two edges cross is the sharp corner the rounding or chamfer took away: the Dimension tool picks it as a point (*Intersection of Edge Extension* under the pointer), so you can dimension from it to a corner, a hole's center, an edge or another such crossing; the dimension follows the model. |
| Text | Text on the sheet, or in the view clicked (*Drawn*). Click where it goes. |
| Note | Text on a leader. Click the edge or point it points at, then where the text goes. |
| Hole Callout | A hole's sizes on a leader: its count (with a pattern's copies), Ø or thread, THRU or depth, and its counterbore or countersink (`4x Ø6.6 ↧ 20`, `⌴ Ø11 ↧ 6.8`). Click the hole's rim where the view looks into it, or its wall seen from the side, then where the text goes. The lines follow the hole when you change it. See *Hole callouts* below. |
| Notebook Page | A page of the Notebook, or one section of it, in a frame on the sheet. Click where its upper left corner goes. See *A page of the Notebook on a sheet* under [Tables and balloons](#tables-and-balloons). |
| Datum Label | A datum label (A, B, …) on a face or an axis. The letters of the design's datum labels and the drawings' are one set: a new label takes the first letter no other has. |
| Feature Control Frame | A geometric tolerance on a face or an axis. A dialog asks for it; its datums are the letters of the design's and the drawings' datum labels. |
| Surface Finish | A surface finish symbol on a face, with its requirement (`Ra 1.6`), square to its edge; or, clicked on the sheet away from the views, a general symbol of the sheet. On a round face seen from the side (a bore in a section) it sits on the outline you click, and it stays on that outline when the design changes. A datum label, a feature control frame and a weld symbol point at that outline too, wherever their label goes. |
| Weld Symbol | A weld symbol on an edge, a corner or a joint: choose the arrow side's symbol from the icons (fillet, square, V, bevel, Y, bevel with broad root face with its chamfer on the left or on the right, U, J, flare V, flare bevel, plug or slot, spot, seam, back weld, backing, surfacing), then its size and the rest, click the edge, then where the reference line starts. See *Weld symbols* below. |
| Propose Welds | For a drawing of a BUILD design: click the members whose joints are welded, then beside them. Each of their joints the view shows gets a fillet weld symbol on an edge of the joint, all around where the joint closes round the member's section. See *Weld symbols* below. |
| Edge Break Symbol | ISO 13715's requirement on an edge of undefined shape: how far an external edge may keep a burr or must be deburred, or how far an internal corner may stay rounded or must be relieved, without a fillet or a chamfer in the design. Choose *Edge* and the sizes, click the edge or corner, then where the reference line starts. See *Edge break symbols* below. |

**Lines and arcs that follow the design.** A Line or an Arc drawn in a
view keeps what its clicks snapped to: an edge's end, a straight edge's
middle, a circle's or an arc's center. When the design changes, its
ends go where the view now shows those points, so a construction line
from a corner to a hole's center, or an arc about it, stays on them; an
end you clicked freely keeps its place in the view. If a point it
followed is gone from the view (its edge deleted), the line stays where
it was drawn and shows as broken, with the reason in its panel, as a
dimension does. Changing its width or pattern keeps what it follows;
giving an end a new place, or moving the whole line, lets that end go.
**Dimension** takes a line, a circle or an arc drawn in the view while at
least one of its points follows the design; one with every point clicked
freely is not picked. A dimension of a circle or an arc that is deleted,
or that no longer follows the design, shows as broken with the reason.

A click picks an edge, a circle, a corner or a round face of the design
as the view shows it; before you click, what the click would pick shows
light blue under the pointer, and what it picked turns orange. Both are
a little wider than the line they mark at any zoom, and the line shows
through them. While
you place a dimension, its lines follow the pointer as it will be made;
a note, a symbol or a balloon shows its leader. A click takes only what
the view draws: its lines and their corners, its circles and arcs, and
its center marks and center lines. A corner, or a center the view marks,
near the click wins over an edge, and a circle or an arc shows its center
when you point at it. A click on a circle or an arc picks it, also with a
corner close by; where a hole's circle is seen from the side, as a
straight line (in a section, for example), a click close to either end of
the line picks the corner there. A dimension to a circle or an arc
measures to its center, so click the circle, or its center mark, to dimension to a hole's
center; where the view draws no center mark (a curved slot's center in
the open, for example), click the arc. A click never takes a point the
view does not draw, such as a point on a hole's rim beside its center or
where the hole's seam meets its rim. A circle or an arc seen at an angle,
drawn as an ellipse (on an isometric view, or on an inclined face), is
clicked anywhere on that ellipse, which is highlighted under the pointer;
its diameter or radius is the true one.

**Extension lines from a hole's center.** An extension line keeps the
drawing's **Extension Line Gap** (1 mm unless you set one in Drawing
settings) off the edge or corner it starts from. From a hole's center
that the view's center marks or a Center Mark you added marks, an
extension line that runs along one of the mark's arms starts past that
arm's tip instead, with the same gap, so it never runs over the center
mark (the arm's own offsets and the drawing's Center Line Reach count).
The dimension still measures to the center. An extension line across the
arms, or from a center without a mark, starts the gap off the center;
where the dimension line lies within the arm and its gap, no extension
line is drawn.

**Edges and corners on top of each other.** Where the lines of two
bodies lie on or close to each other, a click takes the one nearest the
eye. To take another one, press and hold the mouse button still for half
a second: a list beside the pointer names each edge, corner, circle or
round face within reach that the tool can take there, by its kind and
its body (*Edge of Body2*, *Corner of Body1*), the one a click takes
first. Point at a row to see its edge or corner marked on the view, then
click the row: it is picked as a click on it would be, also as the
second pick while a dimension follows the pointer. You can release the
button first; the list stays open until you click a row. Esc, or a click
elsewhere, closes it without picking. A short click picks as before, and
a hold over one edge only picks it when you release.

**Points the view does not draw.** The same held press also lists the
points a click never takes because the view does not draw them, named so
that you can tell them apart: *Center of Hole1* (a hole's center without a
center mark), *Rim point of Hole1* (the top, bottom, left or right of a
hole's rim, and with a first pick the points of the rim on the line from
it), *Seam point of Hole1*. Choose one to dimension to it. Where nothing
the view draws is near, a hold over one such point lists it alone. The
dimensions you have already made keep what they picked.

**Where two edges cross.** To dimension to the point where two drawn
edges meet, such as where a frame's side meets a pipe's rim, press and
hold the mouse button on that point with the Dimension tool (Auto,
Linear, Aligned, Baseline, Chain or Ordinate). The list names it by both
edges: *Intersection of edge and circle of Body5* when both are of one
body, *Intersection of edge of Body4 and circle of Body5* when they are
of two. Two straight edges, a straight edge and a circle or an arc, and
two circles or arcs all work, also where a straight edge only touches a
circle. Point at the row to see the point and both edges marked: a
straight edge crosses a circle twice, and each crossing is a row of its
own. Only the parts of the edges the view draws count: no point is listed
where an edge is hidden, cut away or outside a detail's circle, nor where
two edges run along each other. The dimension follows both edges when the
design changes. If the edges no longer meet at that point, the dimension
is marked broken and says so; it never moves to the other crossing.

**To the near or far side of a radius.** To dimension the overall size
of a slot or a part with rounded ends to the tangent of a radius rather
than to its center, click a straight edge first. Then the points of a
circle, an arc or a round face straight across from that edge (its
center plus or minus its radius, square to the edge) can be picked,
named *Tangent near point of Fillet1* and *Tangent far point of Fillet1*:
an arc's or a round face's by a click there, a hole's circle's (points the
view does not draw) from the held press's list. Or right-click the circle
or arc: a menu offers **Center**, **Tangent Near** and
**Tangent Far**, as in a sketch, and **Cancel**. Near and far are taken
against the other pick, whichever you click first: from a straight edge,
square to it; from a corner, along the line from it. An arc that does not reach that side (a short rounding turned
away from the edge) gives its end nearest it. The dimension measures square to the straight edge wherever you place it. It follows the design
when the radius changes. Elsewhere a right click still drops your picks,
or ends the tool when nothing is picked. The tool's *Type: Tangent Near*
and *Type: Tangent Far* take the same points by a plain click: click the
straight edge or the corner and the circle, arc or round face, in either
order.

**Between two radii.** Choose **Center**, **Tangent Near** or **Tangent
Far** separately for two circles, arcs or round faces, to dimension from the
top of one arc to the top of another, a wall between two concentric circles,
the clearance between two holes or the overall height over both. Right-click
the first one and choose, right-click the second one and choose, then place
the dimension. Near is the side toward the other center, far the side away
from it, both along the direction of the dimension. From the top of an arc
to the top of the one above it is therefore *Tangent Near* on the lower arc
and *Tangent Far* on the upper one. Both points are marked and the value is
shown before you place it.

Where the centers lie on one point, or level with each other across the
direction, near is the side you clicked and far the side opposite. For the
wall between concentric circles of radius 10 and 6, right-click both on the
same side and choose *Tangent Near* twice: 4. With *Tangent Far* on one of
them the dimension runs across to the opposite side: 16.

Where you place the dimension chooses horizontal, vertical or aligned, as
between two corners; for concentric circles, beside them is vertical and
above or below them horizontal. To choose it yourself, right-click after the
second circle: **Horizontal**, **Vertical**, **Parallel to Edge** or
**Perpendicular to Edge** (click the edge next). The points move with the
direction, also when you change *Direction* in the panel later, when the
edge turns or when a radius changes. For a point that stays at the top,
bottom, left or right whatever the direction, hold the mouse button on the
circle and choose *Rim point of …* or *Extreme point of …* from the list.

Hidden edges and tangent edges work the same way: a click or the hover
takes them, and their end points, only when the view shows them (its
**Hidden Edges** or **Tangent Edges** turned on). Otherwise a held press
lists them as *Hidden edge of Plate*, *Hidden point of Plate*, *Tangent
edge of Plate* or *Tangent edge point of Plate*. A tangent edge that the
part also hides is drawn only with both turned on; the list names it by
what is still off: a tangent edge while **Tangent Edges** is off, a
hidden edge when only **Hidden Edges** is off.

A round face seen from the side (a rounding, a hole across the part) is
taken by a click on its axis or its outline only when the view draws
it: its outline is one of the lines you see, or **Hidden Edges** is
turned on for one the part hides. A rounding inside a pocket that the
part hides is not taken in a view without hidden edges, even though its
axis lies under its tangent edge; a held press lists it as *Hidden
round face of Fillet2*. Where the view draws an edge along a round
face's axis (a rounding's tangent edge with **Tangent Edges** on), a
click there takes that edge; the round face is still in the held
press's list, and the **Dimension** tool with its **Type** set to
**Radius** or **Diameter** takes it there.

**Placing a dimension.** After one circle, arc or straight edge, the
dimension follows the pointer at once; a click on another edge, circle
or corner instead makes it a dimension between the two, and a click
elsewhere places it (hold **Alt** to place it anywhere). Between two
picks, place the dimension above or below them for the horizontal
distance, beside them for the vertical one, and between them, or
diagonally beyond them, for the distance straight from one to the
other (from an edge: square to it). A radius has one arrow, on the arc
at the end of its leader, pointing along the leader: with its value
outside the circle, the leader comes in from the value; on the hollow
side of an arc, such as a fillet in an inside corner with its value
beyond the fillet's center, the leader runs through the center to the
arc; elsewhere off the arc's ends, it bends to come in square to the
nearer end. Clicking the same edge or circle
twice counts once: it never makes a dimension of 0. The annotation keeps
what it picked, not a place on the paper: when you change the design, the
dimension changes with it. A tool stays on for the next annotation; Esc,
or a right-click on the sheet, drops the picks so far, then ends the tool.

**Dimension spacing:** a new dimension snaps to the spacing of the
dimension you placed before it in the drawing, and to two, three or
more times that spacing. So dimensions stacked beside a view lie evenly
apart, and you need no grid. Place the first dimension at the distance
you want from the view. A linear or ordinate dimension then snaps by
its distance beyond the view's box, an angle by its arc's radius, and a
radius or a diameter on a leader by how far its text is from the
circle. For three dimensions stacked on one side, the spacing is the
step between them, not the distance of the outermost one. While you
place a dimension, its preview jumps to the snapped place and shows the
spacing beside it, such as *12 mm × 2*. It snaps only within about 4 mm
of paper of such a place; elsewhere it goes where you click. A dimension
that you drag snaps in the same way. Hold **Alt** (Option on macOS)
while you click or drop to place it exactly at the pointer.

A view picks what it shows. A section view picks what lies behind its
cut, and the edges of the cut faces: such an edge stands for the face
it cuts. Where a section runs along a hole's axis (a cross hole of a
turned part), the two lines it cuts the hole along stand for the hole:
Dimension on one of them, or on both, gives the hole's diameter (Ø). A
hole seen from the side is picked also when its ends are no circles (a
cross hole meeting a round outside or a bore), for a Diameter, a Center
Mark or a Centerline. Where a section runs through a turned part's
axis, a fillet round the part (a rounded face between a bore and a
shoulder, for example) is cut along an arc of its radius on each side of
the axis, and a sphere is cut along a circle: each such arc of the cut
is picked whole, and by its ends. **Dimension** with the Type **Radius**
on it gives the fillet's radius (R), **Diameter** twice that, and
**Auto** a radius; the dimension follows the fillet when it changes.
With the Type Radius or Diameter, the hint reads *Click a circle, an arc
or a rounded face*, and a click on nothing round says so. A detail view and a broken view pick an edge where they show
it, also when its middle lies outside the detail's circle or in a
break. On a detail view an edge the circle cuts is the piece the view
draws: a dimension's extension line starts at the end you see, with the
usual gap, not at the edge's end outside the circle. Dimensioning one
such edge alone gives the length of the piece you see, between the
circle's cuts. Where the circle
cuts an edge is a point you can click, as an edge's end is (the pick
list calls it *Detail boundary point of Body1*), and a dimension to it
follows the circle when you move or resize it. Where two edges lie on one another, the one the view draws as a
visible line wins, then the one nearer to you. An arc is picked where
it is, not on the rest of its circle.

On an isometric view, lengths along the paper's x and y and angles
would come out shorter than they are: MitCad refuses horizontal,
vertical and ordinate dimensions and angles there. A dimension on such
a view is aligned and shows the true distance between its two points.

Values are written as the annotations in the 3D view write them: Ø and R
before diameters and radii, the decimals you choose, text before and
after, and a tolerance (±, deviations, limits, or a fit code such as H7).
Deviations and limits are written in smaller letters, the upper value
above the lower one with a gap between them, the pair centered on the
value's letters; a fit code's deviations shown in brackets get brackets
as tall as the pair. Under ISO the dimension line and a radius's or a
diameter's shoulder keep the text gap below the lower value.
Click an annotation to select it. Drag it to move its line or its text.
You can click and drag a text or a note anywhere in its block of text, also
between its lines and beside a short one, and a table anywhere in its cells,
also an empty one. What lies over a table or a text is still selected on its
own lines and texts.
A dimension's text moves along its line as you drag along it, also past
either extension line, the line running on to it; a drag across the line
moves the line. This holds for a radius or a diameter of a hole or a
circle seen from the side too.
Its panel shows its value and has *Tolerance…* and *Decimals…* (the
same dialogs as in the 3D view), a length's, radius's or diameter's
*Prefix* (*Auto*, the kind's own sign: Ø for a diameter, R for a
radius, none for a length; *Ø*, for example for a length across a bore
in a section; *None*; or type another), its text before and after, a note's
text, a datum's letter, a frame's tolerance or a finish's requirement,
its **Text Height**, a line's or an arc's pen, and *Delete*. Delete
deletes it too.

**Bold, Italic and Underline.** A Text's or a Note's **Style** in its
panel (and the Text and Note tools' options before you place one) makes
its text **Bold**, **Italic** or **Underline**, any of the three
together; with none it is Normal. The style shows the same on the
sheet, on paper and in PDF, SVG, DXF and DWG files: bold and italic are
the font's own faces, underline a thin line under each line of the
text. A title block field's label and text have styles of their own
(see *Templates and revisions*).

**A dimension's own units.** A length's panel (linear, radius,
diameter, ordinate) also has **Length Display**: *Drawing's* (the
default: the drawing's Length Display on an inch or foot sheet,
decimals elsewhere), *Decimals* (of the sheet's unit), *Fractional
Inches*, *Feet and Fractional Inches*, or one of mm, cm, m, in and ft
for decimals in that unit. A dimension set to mm on a fractional inch
sheet writes `12` while the others stay fractional. **Fraction
Precision**, shown while the dimension writes a fraction, rounds its
fractions to 1/2 to 1/64 inch (*Drawing's* by default). **Alternate
Units** writes the length a second time after its own: *Drawing's* (the
default) follows the drawing's **Display alternate units** (see *Drawing
settings* below), *Off* shows one value whatever the drawing shows, and a
unit or fractional display is this dimension's own:
`12 mm / .47 in` (the alternate value with up to
two decimals; under ASME an inch value drops its leading zero) or
`12 mm / 1/2"` at 1/2 precision. Both values then name their unit. A
value replaced by your own text (*Replace Value*) and a thread's
designation have no alternate value, and neither has an angle.

**A note's box.** A note you added with a leader is as wide as its text
until you give it a **Width** in its panel, or drag the outer edge of its
text on the sheet (select the note first). Its lines then break between
words to fit, your own line breaks stay, and the text grows upward; the
arrow and where it points do not move. Empty the field to make the note as
wide as its text again. **Alignment** sets the lines to the *Left*,
*Center* or *Right* of the box; *Auto* starts them at the leader's side.
The sheet, print, PDF, SVG, DXF and DWG show the same lines.

**Dimension text on several lines.** A dimension's *Text Before*, *Text
After* and *Replace Value* are boxes of a few lines: press **Enter** to
start a line, and leave the box (**Tab**) to apply it. A line break at
the start of *Text After* puts that text on a line of its own below the
value (`2x Ø.500`, then `THRU ALL` below it); one at the end of *Text
Before* puts that text above the value. The value and its tolerance
still follow the model while *Replace Value* is empty. On an ISO sheet
the lines stack away from the dimension line, the arc or the shoulder,
the last line where a single line would be; on an ASME sheet the lines
are centered where the value is, and the dimension line or arc leaves a
gap around all of them; a diameter's or radius's callout keeps its first
line beside its shoulder and the others below it. The selection outline,
clicking and dragging take every line, and PDF, SVG, DXF and DWG exports
write the lines as the sheet shows them. *Shows* lists the lines with
` / ` between them.

**Arrows inside or outside.** A dimension's arrows go inside its
extension lines, pointing out, where there is room for both (7 mm of
paper). On a shorter line they go outside, pointing in, with the
dimension line run on past each arrow. A diameter of a small circle seen
end on does the same: on a Ø13 hole at 1:2 (6.5 mm on the paper) the
arrows sit outside the circle, pointing in, and the line runs on to the
value's leader. The *Arrows* row of a linear, aligned, diameter or angle
dimension's panel chooses: *Auto* (by the room, as above), *Inside* or
*Outside*. An angle's arrows outside sit beyond the ends of its arc,
which runs on past them. An angle's value dragged beyond the ends of its
arc gets the arc run on from the nearer end to the value. The choice is one undo step, is kept in the
design, and the PDF, SVG, DXF and DWG exports draw the arrows as the
sheet shows them.

**One end of a dimension.** In a detail view or a half section, the
other side of a diameter often lies outside the view. The *Ends* row of
a linear, aligned or diameter dimension's panel, and of a radius seen
from the side, chooses which ends have an arrow and an extension line:
*Both*, or one end alone, named by where it lies on the sheet (*Top* or
*Bottom* on a vertical dimension, *Left* or *Right* on a horizontal one,
*First* or *Second* otherwise). The dimension line then runs from the
arrow shown to the value and 2 mm past it, and the value is still the
whole size (Ø80, not 40). Right-click the dimension for the same
choices under *Ends*. The choice is one undo step, is kept in the
design, and prints and exports as the sheet shows it.

**An outline for inspection.** Check *Inspection outline*, below
*Tolerance* in a dimension's panel, to draw a rounded outline around its
value, its tolerance and its own texts: the mark of a dimension to
inspect. It is off until you check it, and any linear, aligned, angle,
radius, diameter or ordinate dimension takes it. The dimension line, the
arrows and the extension lines keep clear of it: on a short dimension,
or where you drag the value onto one of them, the value moves to the
nearest clear place. The outline numbers nothing and has no row in the
inspection table; for that place an *Inspection Balloon*. It is one undo
step, is kept in the design, and the PDF, SVG, DXF and DWG exports draw
it as the sheet shows it.

**A radius seen from the side.** A radius of a circle seen edge on, or of
a round face's outline, runs from the axis to the rim on the side of the
axis where you place it: place it above the axis for the upper rim,
below for the lower one. Drag its value across the axis to move it to
the other side. An arc seen from the side keeps its radius on a side the
arc reaches.

**Tolerances in the sheet's unit.** On a drawing, the *Tolerance…*
dialog of a linear, radius, diameter or ordinate dimension takes the
Value, Upper deviation and Lower deviation in the sheet's **Units** (the
design's length unit when Units is The Design's): on an inch sheet you
type ±0.005 in, and the dialog offers 0.005 in when you open it again.
The size is kept, not the number: change the sheet's Units and the same
tolerance shows in the new unit. Opening the dialog and pressing OK
without a change keeps the tolerance exactly as it was. Angles are
typed in degrees. A tolerance of an annotation in the 3D view is typed in
the design's length unit.

**The drawing's decimals and text height.** With nothing selected, the
panel shows the sheet with the drawing's **Decimals** and **Text
Height** (mm). They are for every dimension, note, symbol, table and
text of the drawing that has none of its own: change them once and the
whole drawing follows. A dimension's own decimals and an annotation's
own text height win over them; clear an annotation's text height to
take the drawing's again (the empty field shows it, *Drawing's (3.5)*). *Automatic* decimals write as many as the
value needs, up to three; the text height is 3.5 mm unless you set one.
The dimensions a view retrieves from the sketches take the drawing's
decimals too.

**Drawing settings.** These options sit under the heading *Drawing
settings* in the sheet's panel (nothing selected; click the heading's
arrow to fold them). They apply to every sheet of the drawing, are saved
with it, and print and export as shown:

- **Paper Units**: the unit the lengths below are shown and typed in
  (Text Height, Center Line Reach, Extension Line Gap, Section Letter
  Gap, View Label Height and the Grid's steps), on every sheet of the
  drawing. *The Sheet's* (the default) follows the shown sheet's
  **Units** (Edit Sheet…), which follows the design's length unit unless
  you chose one there; the choice in brackets is the unit it gives now.
  Choose a unit to show these lengths in it on every sheet of this
  drawing; choose *The Sheet's* again to go back. The field labels name
  the unit: in an inch design they read *Text Height (in)* and so on,
  and you can type a bare number in that unit or a number with another
  unit (`2 mm`). Only how the lengths are shown changes: each keeps its
  size on the paper, so a 5 mm grid shows as 0.19685 in, and the drawing
  prints and exports exactly as before. The sheet's Units still decide
  the dimension and table values on that sheet.
- **Decimals**, **Text Height** and **Standard**, as above. To show two
  decimals instead of three on the whole drawing, choose 2 in Decimals;
  to give one dimension other decimals, select it and use its
  *Decimals…*; *Automatic* there takes the drawing's again.
- **Display alternate units** and **Alternate Units**: write every length
  on the drawing a second time in another unit, `25.4 mm / 1 in`: linear,
  aligned, ordinate, radius and diameter dimensions, the ones you have and
  new ones, on every sheet. Fractions use the drawing's **Fraction
  Precision**. Off unless you turn it on. A dimension can have its own
  **Alternate Units** or *Off*; choose *Drawing's* there to follow the
  drawing again.
- **Center Line Pattern**: the pattern of the center marks and
  centerlines you add, unless they have their own.
- **Center Line Reach (mm)**: how much further every end of those center
  marks and centerlines reaches (negative: shorter), added to each one's
  own offsets.
- **Extension Line Gap (mm)**: how far every extension line of the
  drawing's dimensions (linear, aligned, ordinate and angular), edge
  extensions and datum labels stands off the edge or corner it starts
  from, 0 to 10 mm (1 mm unless you set one; leave it empty for 1 mm).
  From a marked hole's center the gap counts from the tip of the arm the
  line runs along (see *Extension lines from a hole's center* above).
- **Section Letter Gap (mm)**: how far a section's letters stand behind
  their arrows (1.5 mm unless you set one).
- **View Label Height (mm)**: how high the letters of every view's label
  are (*SECTION A-A*, *DETAIL B (2:1)*), and those beside a section
  line's arrows and a detail circle; 5 mm unless you set one, from 1.8 to
  20 mm. Clear the field for 5 mm again. A taller label stands further
  under its view so that it does not touch it; a label you dragged keeps
  its place. The drawing's **Text Height** stays for dimensions, notes
  and tables, and the title block keeps its own.
- **New Sections Only Along the Line**: new section views cut only along
  their line.
- **Show Dimension Drag Box**: while you drag a dimension, MitCad shows the
  dimension itself where it will go, snapped or free (Shift or Alt), and
  its spacing hint; with this on, its whole box shows too.
- **Decimal Separator**: **Point** (12.5, the default) or **Comma**
  (12,5, as many ISO drawings want it). With Comma every number the
  drawing writes takes a decimal comma: dimension values and their
  tolerances, hole callouts, the numbers MitCad works out in its tables
  (a Bill of Materials' mass and material values, a hole table's sizes
  and positions, a Bend Table's angles and radii), a detail view's
  scale, the limits of edge break symbols and the sizes and lengths of
  weld symbols, and the values filled into notes, texts and the title
  block (parameters, a mass, the scale, a property's number). Text you
  typed stays as you typed it, also a text property and a weld symbol's
  tail; the setting belongs to the drawing, so it prints and exports the
  same on every computer. The 3D view's dimensions and measurements, the
  Parameters table and number input do not change: you can still type a
  comma or a point anywhere.
- **Length Display**: how lengths read on the drawing's sheets whose
  Units are inches or feet: **Decimals** (the default, and what drawings
  made before keep), **Fractional Inches** (`122 1/2"`) or **Feet and
  Fractional Inches** (`10' 2 1/2"`). Dimension values (linear, radius,
  diameter, ordinate and arc length), hole callouts, Limits sizes and
  the lengths in hole tables follow, on the sheet, in print and in the
  PDF, SVG, DXF and DWG files. A sheet in millimeters, centimeters or
  meters stays decimal. Tolerance deviations stay decimals of the sheet's
  unit (`1 5/8" ±0.005`), and angles stay in degrees.
- **Fraction Precision**: the smallest fraction those lengths are rounded
  to, **1/2** to **1/64** inch (1/64 unless you choose another, as the
  design's own display). At 1/16 a 1.6 in length reads `1 5/8"`, at 1/2
  `1 1/2"`.
- **Grid** and **Snap to Grid**: the grid's step (5 mm unless you choose
  another; shown in the Paper Units, the steps keep their sizes) and
  whether what you place or drag on the sheet snaps to it. Pick 1, 2, 5 or
  10 mm from the Grid's list, or type any step from 0.1 to 100 mm (with a
  decimal point or comma, in the Paper Units or with a unit after it, such
  as `0.5` or `2.5 mm`) and press Enter or leave the field. A step outside
  that range, or text that is not a length, gives the field an error border
  and a message on the status line, and the grid keeps its step. A typed step stays in the field as you set
  it (for example `0.25 mm`). The sheet shows the grid's points only where
  they are far enough apart on the screen, so a fine step does not cover
  the sheet; zoom in to see them. *Snap to Grid* is also in the toolbar's **Sheet**
  group of the Drawing tab (on the drawing's own bar when the window has
  no toolbar) and in the menu of a right click on the blank sheet, to
  switch it while you work.
- **Center Dimension Text**: while Snap to Grid is on, a linear dimension
  you place, drag or re-attach keeps its value in the middle between its
  extension lines, and the middle of its dimension line goes to the grid: a
  horizontal dimension's line lies on a row of the grid, a vertical one's on
  a column, and slanted ones placed one outside the other are evenly spaced.
  Off (the default), the value goes to the grid along its line instead. A
  value you drag past an extension line stays where you drop it, and Shift
  or Alt places the dimension freely. Dimensions already on the sheet stay
  as they are until you move, re-attach or center them. **Center Text** in
  a linear dimension's panel puts its value back in the middle at any time,
  also with Snap to Grid off; with several linear dimensions selected it
  does so for all of them, in one **Undo** step.
- **Line Widths**: how wide the drawing's thin, thick and extra thick
  lines are. **ISO 128** (the default, and what drawings made before
  keep) draws thin lines 0.18 mm, thick lines 0.35 mm and extra thick
  lines 0.7 mm; **ASME Y14.2** 0.3, 0.6 and 1.2 mm (the standard gives
  the thin and thick widths; it has no extra-thick width, so MitCad
  draws extra thick lines twice the thick ones); **Custom** shows
  *Thin Line Width (mm)*, *Thick Line Width (mm)* and *Extra Thick Line
  Width (mm)* to type your own, 0.05 to 2 mm each (an empty field is
  ISO 128's). Every line of a width follows, dashed, center and phantom
  lines too: the views' edges, hidden edges and thread roots, the
  dimensions and annotations, the lines you draw, on the sheet, in print
  and in the PDF, SVG, DXF and DWG files (DXF and DWG take the nearest
  standard line weight). Hatching (0.13 mm) and the frame (0.5 mm) keep
  theirs. The drawing's **Standard** does not change the widths: an ASME
  drawing keeps ISO 128's until you choose ASME Y14.2 here. The choice is
  saved with the drawing and undone in one step.
- **New Dimension Color**: the color the dimensions you add from now on
  start with: *Auto* (the sheet's black, the default) or one of Red,
  Yellow, Green, Cyan, Blue, Magenta and Gray. The value, the dimension
  line, the extension lines and the arrows all take it. Dimensions
  already on the sheets keep their color, and you can still give any
  dimension its own *Color* and *Text Color* in its panel. Hole callouts,
  notes, symbols, balloons, center marks and tables start in *Auto* as
  before. To start every new drawing with the color, choose it here and
  save the sheet with **Save as Template…**: drawings you create with that
  template have it set.

**Snap to Grid.** While Snap to Grid is on, the sheet shows the grid's
points (where they are far enough apart to see; they never print or
export), and:

- a base, projected, section, detail or inserted drawing view you place,
  and any view you drag, lands with its place on a grid point (the point
  the view is placed by: the component's origin as the view sees it, a
  detail's center). A projected or section view that stays in line with
  its parent only moves along its parent, so only that coordinate snaps.
  While you place a new view (Base View, Flat Pattern View, Projected
  View, Auxiliary View, and Section View's and Detail View's last click),
  its outline shows where the click puts it, with a small cross on that
  grid point; a projected or auxiliary view's outline stays in line with
  its parent;
- a section's arrow, or an auxiliary view's viewing arrow, you drag along
  its line moves in whole grid steps;
- several selected items dragged together snap as the one you grab does,
  and all move by as much;
- a text or a table (Bill of Materials, hole table, bend table) lands on
  the sheet's grid;
- a point you click for a drafting command on the sheet, and a placed symbol
  you drag by its insertion point, lands on the sheet's grid unless it snaps
  to a point of the drawing;
- a dimension's line and text, a note's text, a balloon, a weld symbol, a
  surface finish symbol, a datum label's square and a feature control
  frame snap to **their view's grid**: a grid of the same step through
  the view's place, so they keep their place on it when the view moves.
  Place a view on the sheet's grid and the two grids are the same. A new
  linear dimension's value goes to the grid point on its line nearest the
  middle between its extension lines (it stays in the middle when that
  point would be past an extension line, and when you hold Alt). An
  angle's arc takes a radius of whole steps. Instead of the spacing of the
  dimension before, a dimension then snaps to the grid; a note's leader
  still snaps to 45 degrees, its text slid along the leader to the grid;
- a view's label (SECTION A-A, DETAIL B) and each letter of a section's
  cutting line or of a detail's circle you drag lands with its text's
  place on the sheet's grid (a label by the middle of its text's
  baseline, a detail's letter by its start), each letter on its own;
- the clicks of **Line**, **Arc**, **Circle** and **Rectangle** land on a
  grid point unless they are near a point of the view they snap to,
  which still wins: the grid of the view you click first when the item is
  drawn *In the View Clicked*, the sheet's grid when it is drawn *On the
  Sheet*. A small cross shows where the next click lands, and the circle
  or rectangle being drawn follows it. A line's end, a rectangle's corner
  or a circle's grip you drag lands on the grid the same way. An arc keeps the radius of its
  center and start: its end click sets how far it sweeps, and the sheet
  draws the arc's end where it will be, on the circle in the direction of
  the click;
- **Break** in the Drawing tab's Create group puts each side of the band
  on the sheet's grid along its Direction (Horizontal or Vertical), before
  the nearby points of the view. When both sides would be at the same
  place, the second click is turned down and you click the other side
  elsewhere;
- **Detail View** in the Create group puts the circle's middle and its
  edge on the sheet's grid, so its radius is whole steps; an edge on the
  middle is turned down, click it elsewhere. The enlarged view is then
  placed on the grid as any view;
- **Section View's** clicks put the ends and corners of the section line on
  the sheet's grid unless they are near a point of the view, which still
  wins. A line within a few degrees of horizontal, vertical or 45 degrees
  still turns onto it, and then only its length goes to the grid. The
  corner or leg of a placed section's line you drag lands the same way: an
  offset section's end stays on its leg, and a leg moves across to the
  next grid line. A next point on the same place as the one before is
  turned down, click it elsewhere.

A detail's letter beside its circle can be dragged on its own like a
section's letters, with Snap to Grid on or off; right-click it and choose
**Reset Label Position** to put it back beside the circle.

Hold Alt (or Shift) while you click or drop to place freely, as with the
other drawing snaps. With Snap to Grid off, everything is placed as
before.

**A center line's length and pattern.** Select a center mark or a
centerline you added. Its panel has its ends: a cross has **Left
Offset**, **Right Offset**, **Top Offset** and **Bottom Offset**, a line
or a curved slot's arc **Start Offset** and **End Offset**, each in
millimeters on the paper. A positive offset runs that end on further, a
negative one makes it shorter, and 0 (or an empty field) ends it where it
always ended. To lengthen only the lower end of a centerline, type a
value in that end's offset; check **Link Ends** first to move the
opposite end of the same line by as much. **Pattern** gives it its own
line type (*Auto* is the drawing's **Center Line Pattern**), and its
Color still applies. **Use Drawing Settings** sets both back. The line
stays tied to what it was added on, and dimensions and clicks on it use
its new length. An end that would pass the other end, or an arm that
would pass the center, is refused with a message saying so.

**The drawing's dimensioning standard.** Beside them, **Standard** says
how the drawing's dimensions are written; change it and every dimension
of the drawing follows, in one undo step. It is the drawing's only: the
annotations in the 3D view keep ISO.

- **ISO** (ISO 129-1): a value is written along its dimension line,
  above it, read from below or from the right, so a vertical dimension's
  value stands on end. A length in a unit other than millimeters has the
  unit after it (`2.375 in`).
- **ASME** (ASME Y14.5): linear, aligned, angular and ordinate values are
  written horizontal, read from the bottom of the sheet, in a break of
  the dimension line (an angle's arc is broken the same way). When the
  value fits between the extension lines but leaves the arrows no room
  beside it, it stays in the line and the arrows go outside, pointing
  in. A value that does not fit between the extension lines goes beyond
  the end of the line, still horizontal; on a short vertical dimension it
  goes on an elbow instead: the line runs on past its upper end (or its
  lower one, when you drag the value below it) to a short horizontal
  shoulder, and the value sits beside the shoulder's end, on the side
  away from the part. Set the text offset's across value (positive: left,
  negative: right) to put it on the other side. Dragged along the line,
  the value takes the break with it; a value beyond the end of the line
  stays where it is when the drag starts and follows the pointer from
  there. In inches the values have no unit
  after them (the title block's units field names it) and no zero before
  the decimal point: `.44`, a deviation `-.005`. Millimeter values keep
  their zero.

Radius and diameter values and leader notes are horizontal on a shoulder
under both. Under ISO the value stands on the shoulder; under ASME a
radius's, a diameter's or a hole callout's leader ends in a short shoulder and the value
sits beside its end, its first line centered on it and further lines
below. Drag the value across the circle's center to put it on the other
side. The exports (PDF, SVG, DXF, DWG) write the dimensions as the sheet
shows them.

**Moving where an arrow points.** Drag the arrowhead of a note or a
balloon to move where it points: the arrow slides along the edge it
points at, to the edge's point nearest the pointer and no further than
the edge's ends, while the note's text or the balloon's circle stays
where it is. A balloon keeps its component and its number, also one the
Bill of Materials placed. The arrow keeps its place along the edge when
you change the design, and Undo takes the drag back. Drag the text or
the circle to move it alone. A datum label's triangle and a feature
control frame's arrow slide the same way, but the square or the frame
goes with them. This works on isometric and other angled views too.
When the arrow cannot move (it points at a corner or the end of a line,
or it already sits at the edge's end), the sheet's hint says why.

**Symbols off the part.** A datum label's triangle, a feature control
frame's arrow, a weld symbol's arrow and a surface finish symbol's root
(where its legs meet) can be dragged along a straight edge past its
end: the symbol then stands on the edge's line, clear of the part and
of a section's hatching, with a thin extension line of its own from
just off the edge's end, where a dimension's extension line runs. It
stays the edge's symbol: when the edge gets longer or shorter it keeps
its place along it. The frame stays level.

**Surface finish symbols.** A surface finish symbol stands square to
the edge it is on, on the side away from the material (an inclined or
upright edge too), and its requirement reads from the bottom or the
right of the sheet. *Rotation (°)* in its panel turns it to any angle
instead; empty is *Auto*. For a general requirement or a legend, click
the sheet away from the views with Surface Finish: the symbol stands
there on its own, without a leader; drag it to move it. Symbols of
drawings made before stand upright as they did until you edit them.

**Hole callouts.** On a hole the view looks into, a hole callout's
leader points at the hole's center, as a diameter's does: its arrow
sits where the leader meets the rim, on the side of the hole its text
is on. Place the text left of the hole and the arrow is on the left;
drag the text round the hole and the arrow goes round with it (the
leader snaps to 45° unless you hold **Alt**). On a hole seen from the
side, the arrow stays on the wall where you clicked. On an ASME sheet
(the drawing's *Standard*) the leader ends in a short 3 mm shoulder, as a
diameter's does, and the lines sit beside its end: the first line
centered on it, the others below it. On an ISO sheet the lines stand on
a shoulder as wide as the text.

The count is of the holes on that body: the hole feature's own and every
copy a pattern or a mirror made of them, but not copies you left out of
the pattern or copies of another size. A callout on a copy that a pattern
made in another size (*Size per Step*, a stepped parameter, a row of a
*Table Pattern*) writes that
copy's own diameters, depth and thread.

Select the callout for its panel:

- *Pitch Circle* adds a line with the diameter of the circle the holes
  lie on: `@ Ø190 PCD`, on an ASME sheet `Ø190 B.C.`. *Angular Spacing*
  adds how they are spaced: `EQSP` for holes spaced evenly all the way
  round, the angle between them (`30°`) on a part of the circle. Both
  follow the pattern: change its radius and the diameter changes. They
  are off to start with, and unavailable unless three or more holes lie
  on one circle. Holes with a modeled thread count too, with or without
  a radial clearance. Only a thread with *Rounded Crests and Roots* may
  leave no round face to find the circle by; such holes are still counted.
- *Text Before* goes in front of the first line, *Text After* after the
  last, a space between (`TYP 4x Ø6.6 ↧ 20`). Each is a box of a few
  lines: press **Enter** to start a line. A line break at the end of
  *Text Before* puts its text on lines of its own above the hole's
  lines (`TYP`, then `4x Ø6.6 ↧ 20` below it); one at the start of *Text
  After* puts its text below the last line. Leaving the box (**Tab**)
  applies it.
- *Replace Value* writes your own lines in place of the hole's; *Text
  Before* and *Text After* stay. Words you type do not follow the hole,
  but placeholders among them do: MitCad fills each from the holes
  whenever it draws the sheet and keeps your wording and line breaks.

  | Placeholder | Becomes |
  |---|---|
  | `<quantity>` | How many holes there are: `4` |
  | `<hole_specification>` | The hole's lines without the count: `Ø17 THRU` |
  | `<pcd>` | The diameter of the circle they lie on: `Ø190` |
  | `<angle>` | The angle between evenly spaced holes: `90°` |

  Type `<quantity> Nos × <hole_specification>` on one line and `@ <pcd>
  PCD` on the next to get `4 Nos × Ø17 THRU` over `@ Ø190 PCD`. A
  placeholder MitCad does not know, or one the holes have no value for,
  stays as you typed it, and the panel names it. *Measured* under the box
  shows the hole's own lines as they are now. Clear the box to write
  those again.

**Weld symbols.** A weld symbol is drawn by the drawing's *Standard*
(the sheet's panel): under ISO by ISO 2553, under ASME by AWS A2.4.
Its arrow points at the weld; the reference line starts where you
clicked and runs away from the arrow; sizes stand left of the symbol and
lengths right of it, read from below whichever way the line runs.

- *Arrow Side* and *Other Side* each take a symbol from the icons (*No
  Weld* for none). Under ISO the arrow side's weld stands on the
  continuous line and the other side's hangs from the dashed line under
  it; a weld of one kind on both sides (a double V) has no dashed line.
  Under ASME the arrow side's weld is below the line and the other
  side's above it.
- *Bevel Butt with Broad Root Face (Left Chamfer)* and *(Right Chamfer)*
  draw a full-height upright with its sloping branch leaving it partway
  up, the branch on the left or on the right of the upright as you read
  the sheet; the right chamfer is the form ISO 2553 draws. The branch
  stays on its hand on either side of the line and whichever way the
  line runs. The same hand on both sides is one kind of weld (no dashed
  line under ISO); opposite hands are two kinds.
- *Size* is a fillet's throat or leg (*Fillet Size*: ISO writes `a5` or
  `z7`, AWS the leg bare), a groove's depth, a spot's or a plug's
  diameter. *Second Leg* is a fillet's other leg where the two differ:
  ISO writes `z6×4`, AWS `6×4`. *Penetration* goes with it (`s8` under ISO, `10 (8)` under
  AWS). *Count*, *Length* and *Pitch* (from one weld's middle to the
  next) make an intermittent weld: ISO writes `4×50 (100)`, the gap
  between the welds in brackets, AWS `50-150`; they go to the other
  side too while it has none of its own. *Staggered* (welds on both
  sides) staggers them: ISO draws its staggered mark, a `Z` through the
  reference line between the welds' `4×50` and their `(100)`, AWS
  offsets the other side's symbol along the line.
- *Contour* (flush, convex, concave), *Finish* (its letter: ground G,
  machined M, …) and *Toes Blended* are drawn beyond the symbol.
- *All Around* draws a circle and *Field Weld* a flag where the arrow
  meets the line; *Tail* writes a process number or a note in the fork
  at the line's other end.

Select a weld symbol for the same fields in its panel; drag it to move
its reference line. It follows its edge as the design changes and is
printed and exported (PDF, SVG, DXF, DWG) as drawn.

*Propose Welds* reads the BUILD joints of the members you click: each
joint the view shows gets a fillet weld symbol on an edge where the
members meet, all around when the meeting member's section closes round
its end (a tube's end on another's side). Members crossing side by
side, which share no edge, get the fillet where they touch, all around
when the edges along the contact close round it. A frame's plates count
too: click a base plate or a gusset, or its member, for the welds between
them; a joint that a plate's bolts hold gets none. A joint that gets no
weld is named in the answer with the reason (its members touch along no
edge, or the view shows none of its edges). *Size* and *Tail* go to every
new one. Use it again after the frame changes: the welds you edited
stay, new joints get one, and those of joints no longer there go. Each
proposal is an ordinary weld symbol, to edit or delete.

**Edge break symbols.** *Edge Break Symbol* (the Symbols group) puts ISO
13715's symbol on an edge or a corner of a view: the arrow on the edge,
the reference line where you click, and on it the symbol, a short line
with an upright line at its left, the type of the edge and its size in
its corner. It is drawn by ISO 13715 whatever the drawing's *Standard*,
and the design keeps its nominal shape: no fillet or chamfer is added.

- *Edge*: *Undercut (-)* (material must be removed: a deburred, rounded
  or chamfered external edge, a relief in an internal corner), *Passing
  (+)* (material may be left: a burr on an external edge, a rounding in
  an internal corner) or *Passing or Undercut (±)* (either).
- *Size* in the drawing's length unit: `-0.5` allows an undercut of up
  to 0.5, `+1` a passing of up to 1. Without a size the sign stands
  alone; *Passing or Undercut* needs one: `±0.05`.
- *Second Size* makes a range: the two limits stand one above the other,
  each with its sign, the upper limit above (`-0.1` over `-0.5`: an
  undercut of 0.1 to 0.5, so a deburred edge is neither sharp nor
  heavily rounded). For *Passing or Undercut*, *Size* is the passing's
  and *Second Size* the undercut's (`+0.3` over `-0.1`).

On an O-ring groove with dovetail walls, pick the groove's internal
corner in a section view and give it *Passing (+)* with the largest
rounding the seal allows: the machinist chooses any cutter whose corner
radius stays within it, rather than one that matches a prescribed
fillet. Select a symbol for the same fields in its panel; drag it to
move its reference line. It follows its edge as the design changes, is
broken when the edge is gone, and is printed and exported (PDF, SVG,
DXF, DWG) as drawn.

**Colors.** Every annotation can have a color of its own: a dimension,
a hole callout, a center mark, a centerline, a leader note, a datum
label, a feature control frame, a surface finish, weld or edge break
symbol, a balloon, an edge extension and a hole table, bill of
materials or bend table, and a text, a surface finish symbol or a table you placed on
the sheet; for example to tell inspection dimensions from reference
ones. Lines and arcs you drew keep their pen in black. Select it and
choose *Color* in its panel: *Auto* (the sheet's black, the default) or
one of Red, Yellow, Green, Cyan, Blue, Magenta and Gray. Its lines,
leader, arrows and text are all drawn in that color on the sheet, in the
print and in PDF and SVG files; a table's grid and its cells' texts, a
balloon's circle, leader and number. *Text Color*, under *Color*, gives
the texts a color apart from the lines: *Same as Color* (the default),
*Auto* (black) or a color; a red dimension with a black value is *Color*
Red and *Text Color* Auto, and a table's *Text Color* colors its cells'
texts while *Color* colors its grid. Center marks, centerlines and edge
extensions have no text and no *Text Color*. With several annotations
selected (Ctrl+click), the panel's *Color* and *Text Color* set the
color of every one that takes it, or set them back, as one undo step;
they show no color when the annotations have different ones. The colors
are saved with the drawing and stay when the
model or the view changes. In DXF and DWG files a colored annotation is
on layers of its own named after its kind, its color and its line
(`DIMENSION_RED_THIN`, `DIMENSION_RED_TEXT`, `CENTER_MARK_BLUE_SECTION_LINE`,
`HOLE_CALLOUT_GREEN_TEXT`), each layer in the color's standard color index
(Red 1, Yellow 2, Green 3, Cyan 4, Blue 5, Magenta 6, Gray 8); its lines
and texts take their color from the layer. Its texts follow its *Text
Color*: on `<kind>_<TEXT COLOR>_TEXT` (`NOTE_BLUE_TEXT`), or on the usual
`TEXT` layer when the *Text Color* is *Auto*. In *Auto* an annotation stays
on the usual layers, as before. The center marks and centerlines a view
draws by itself, and the annotations a view brings in from the model,
stay in *Auto*.

An annotation whose edge or face is gone (the feature deleted or
suppressed, the body no longer in the view) is not drawn. A small red
box beside its view marks it; select it to see why, and delete it or
bring the geometry back.

A view also shows center marks on its holes (half holes too) and
centerlines on its round faces by itself (*Center Marks* in its panel):
on those it draws, so a hole hidden inside the part (a cross hole seen
from the side) gets a centerline only when the view shows hidden lines.
Round faces on one axis (the steps of a shaft, its bore and counterbore)
share one centerline, from the first to the last of them and a little
past, with one long-dash dotted pattern along it; axes beside one another
keep their own. Each centerline starts and ends on a long dash, its dashes
made shorter to fit its length, so that even a short one shows its gaps
and dots. Center marks are fitted the same way: the two lines of a cross
cross on a short dash at the center, with a gap and a dot on each side
of it and long dashes on to past the rim, so a hole of any size shows its
gaps; a hole smaller than 8 mm across on the paper keeps a continuous
thin cross. A center mark or a centerline you add, a center pattern's
lines, and a Dashed or Phantom pattern you give them are fitted the same
way; Continuous stays one line. The sheet, printing and the PDF, SVG and
DXF/DWG files draw the same dashes. And on request the dimensions of the sketches it sees square on
(*Sketch Dimensions*): those of the sketches that shape the bodies it
shows, where it shows them. Exports draw all of them.

With *Model Annotations* in its panel, a view also shows the
annotations you made on the model (dimensions, notes, datum labels,
feature control frames, material notes and hole callouts) whose plane it
sees square on; a hole callout goes to the view that looks into its
hole. They are drawn as the drawing's own dimensions are and follow the
model: change the part and the values change. An annotation you hid in
the model is not brought in, and each one (like each sketch dimension) is
drawn only once on a sheet, in the first view that sees it.

**Model Items** (Dimensions group) does this for several views at once:
select the views (or none for all the sheet's views), choose *Sketch
Dimensions*, *Model Annotations* or both, and click *Apply*. One Undo
takes it back. To move or edit one of the model's annotations on the
drawing, select its view and click *Keep Model Annotations*: they become
the drawing's own annotations, and the model stays as it is.

Click an annotation on its lines or its text to select it; a click
between its lines picks the view under it.

**Annotations on what is drawn on the sheet.** Lines, arcs, circles and
rectangles drawn on the sheet (outside any view) are geometry the sheet's
tools work with, as a view's edges are:

- *Snaps.* Every tool that takes points (Line, Arc, Circle, Rectangle,
  and the ends of a drawn line dragged) snaps to what is drawn on the
  sheet: its ends and corners, the middle of a line, the center and the
  quadrants of a circle or an arc, where two drawn lines or curves cross,
  where they cross a view's edge, and else the nearest point on a line or
  a curve. The snap mark and the hint are a view's; a snap of the sheet
  comes before the grid, and the nearer of a view's point and the
  sheet's is taken. Hold **Shift** (or **Alt**) for a free click.
  **Text** and **Custom Table**, and the Hole Table, Bill of Materials
  and Bend Table once their view is clicked, snap their place to the
  same points: the pointer marks and names the point before you click,
  and the text or the table's upper left corner goes there.
- *Picks.* **Dimension** takes a drawn line by a click anywhere on it:
  its length, horizontal, vertical or along the line, as you place it. A
  click on a drawn circle gives its diameter, on an arc its radius, and
  two drawn lines give the angle between them. Two corners or ends (or a
  corner and a line) give the distance between them. With *Type* set,
  Radius, Diameter and Angle take only what they measure. **Center
  Mark** on a drawn circle or arc marks its center; **Centerline** takes
  two drawn lines that are parallel, or two circles. **Note** and
  **Balloon** point their arrow at a drawn corner, end, line, arc or
  circle: click it, then where the text or the balloon goes. Such a
  balloon has no component to take its number from: it gets the sheet's
  next number (one more than the Bill of Materials' last row and the
  other balloons on drawn geometry).
  The pointer over a line, an arc or a circle drawn on the sheet marks it
  and names it before you click (*Line on Sheet*, *Circle on Sheet*,
  *End of Line on Sheet*…). A click on the sheet near nothing drawn says
  so in the hint.
- *They follow.* Such a dimension is the sheet's: it is saved with what
  it measures and follows it when that is edited, moved or dragged (a
  rectangle's corner dragged changes the dimensions of its sides). Its
  panel has the value's format, tolerance, text height, color and place,
  as a view's dimension's. Deleting the geometry deletes the annotations
  on it; copying or cutting a dimension copies it only with what it
  measures. A note's or a balloon's arrow follows its corner or slides
  along its line when you drag it.
- *Dragged.* A dimension on drawn geometry dragged snaps as a view's
  does: to the spacing of the dimension placed before it (and its
  multiples), or to the grid while *Snap to Grid* is on; a note's leader
  to 45 degrees. **Shift** or **Alt**: where you drop it.

One annotation's picks are either all on the sheet or all in one view: a
dimension from a view's edge to a line drawn on the sheet is not made,
because it could not follow both the design and the drawn line when
either changes. A click on drawn geometry after a pick on a view says so
in the hint; press **Esc** and start again on the sheet, or click the
view.

#### Drawing sketches

A drawing sketch is a sketch inside a view, with constraints and
dimensions of its own. Use it to add geometry that the design does not
have, or to give single edges of a view another line type. It belongs to
its view and moves, scales and turns with it. Nothing in it changes the
design. For a quick line without constraints, **Line** in the Drawing
tab's **Geometry** group is enough.

**Opening one.** Choose **Drawing Sketch** in the Geometry group and click
the view to start a new sketch. To edit one you have, double-click it in
the Drawings card, where a view's sketches are listed under the view, or
right-click it and choose **Edit Sketch**. Either way the sketch opens on
the sheet with the same tools as a sketch of the design, and the status
bar names it:

- The toolbar shows the **Sketch** tab alone. The Drawing and Drafting
  tabs come back when the sketch closes.
- The Sketch Palette is beside the sheet, at its right, with **Finish
  Sketch** and **Cancel Sketch** under it.

**Drawing in it.** Choose a tool on the Sketch tab or in the palette and
click on the sheet. The tool's button shows pressed while it runs, and the
tool stays on until you choose another one or press **Esc**. A drawing
sketch takes:

- lines, points, rectangles, circles, arcs, polygons and slots;
- the constraints and **Sketch Dimension**;
- **Trim**, **Extend**, **Extend to Meet**, **Break**, **Construction**
  and **Delete**.

They work as in a sketch of the design (refer to
[Sketches](sketches.md#sketches)). Rounded rectangles, ellipses, conic
curves, splines and texts are not available, because a drawing sketch
keeps only points, lines, circles and arcs.

**Keys.** While the sheet has the keyboard (click it once), the sketch
commands answer to their usual keys. They come before the drawing's own
keys while a sketch is open: **D** is then Sketch Dimension.

| Key | Command |
|---|---|
| L, R, C | Line, 2-Point Rectangle, Center Diameter Circle |
| D | Sketch Dimension |
| T | Trim |
| O | Offset |
| M | Move/Copy |
| P | Project |
| X | Construction |
| A | Hide/Show Constraints and Dimensions |
| Delete | Deletes what is selected |
| Ctrl+Enter | Finish Sketch |

The constraints have their keys too (refer to
[Constraints](sketches.md#constraints)).

**Commands with a panel.** The panel opens in the palette's place beside
the sheet. Click its picks on the sheet. **Enter** is OK and **Esc** is
Cancel. These work in a drawing sketch:

- **Offset**, **Mirror**, **Sketch Fillet**, **Sketch Chamfer**,
  **Move/Copy** and **Sketch Scale**. The curves that Offset makes do not
  follow their source afterwards.
- **Project**, which brings one more edge of the view into the sketch,
  linked to it. On a model space view it takes a drafted line, arc or
  circle instead (refer to *Projected lines* below). Each one you click is
  projected at once; Esc closes the panel and keeps them.
- **Equal Spacing** and **Auto Constrain**.
- **Check Sketch**, **Clean Up** and the commands that repair an outline,
  such as **Join Open Ends** and **Remove Duplicates**.

The patterns, the commands for splines and conic curves, texts, QR codes,
blocks and images, and the commands that project or intersect the design's
bodies are not available there.

**True size.** You draw and dimension in the part's real size, whatever
the view's scale. A line dimensioned 10 mm prints 20 mm long in a 2:1
view and 5 mm long in a 1:2 view. On a model space view the real size is
the drafting's: a dimension on a drafted line reads the length the line has
on the Model tab, at every scale of the view. Line widths and hatch spacing
are sizes on the paper.

**What you see while editing.** The open sketch shows its dimension
values, its constraint symbols and its points on the sheet, and its hidden
lines dotted. They are for editing only and are never printed or exported.
With no tool running:

- Drag a point to move it. The curves on it and those its constraints
  hold follow. A projected point follows its edge and cannot be dragged.
- Double-click a dimension's value to type a new one. It can use the
  design's parameters, for example `width / 2`, and follows them, also
  when you rename one.
- Click a line, a point, a constraint symbol or a value to select it, with
  **Ctrl** or **Shift** to add to the selection, then press **Delete** to
  remove it. **Esc** clears the selection.

**Broken views.** In a view with a *Break* the sketch is broken as the
view's own lines are. A line across the break is drawn in two pieces, and
what lies in the part taken out is not drawn. You draw and select where
you see the lines, and the sizes stay true across the break. A click in
the gap does nothing.

A value can use the design's parameters and tables, for example
`width / 2`. MitCad does not delete a parameter, a table or a column that
a sketch in a drawing uses, and says which drawing it is.

**Projected lines.** A new sketch already has the lines, circles and arcs
that the view shows, linked to the view's edges. A circle or an arc
seen edge on comes in as the straight line the view draws. If the view shows more
than 400 of them, the sketch starts without any: bring in the ones you
need with **Project**. You can constrain and dimension to projected lines,
but not move them: they follow the design when it changes. If an edge is
gone from the view, its projected line stays where it was.

**Projected lines on a model space view.** A
[model space view](#2d-drafting-putting-the-model-space-on-a-sheet) shows
the 2D drafting, so a sketch on it has the drafted lines instead of edges:

- Lines, arcs, circles and the segments of polylines are projected, also
  those inside blocks. Texts, hatches, dimensions, ellipses and splines
  are not.
- The projected lines follow the drafting when you change it on the Model
  tab. They also follow the view when you change its scale or the area it
  shows.
- A projected line stays where it was when its drafted line is deleted, is
  on a layer that the view does not show, or lies wholly outside the view's
  frame. The sheet's warnings say so. When the view shows the drafted line
  again, the projected line follows it again.

Nothing in the sketch changes the drafting.

**Line types, hidden lines and hatches.** Four more tools are for how the
sketch looks on the sheet. They are at the end of the **Modify** group's
menu on the **Sketch** tab, only while a drawing sketch is open: open the
menu and choose the tool. **Pin to Toolbar** in a tool's row menu gives it
a button of its own. Its options are in the panel beside the sheet. Then
click on the sheet, as many times as you need. **Esc** or another tool of
the Sketch tab ends it.

| Tool | What it does |
|---|---|
| Line Type | Changes the line you click: its *Width* (Thin, Thick, Extra Thick) and its *Pattern* (Continuous, Dashed, Center Line, Long Dash Double Dot, Dotted, Dash Dot). Choose at least one of them first; *Unchanged* leaves that one as it is. On a projected line it changes the edge's look in this view only. On a model space view it is refused on a projected line: change the drafted line's line type on the Model tab. |
| Hide | Leaves a line of the sketch off the sheet. The line still holds its constraints and bounds hatches. Click it again to show it. Projected lines cannot be hidden this way. |
| Hatch Fill | Hatches the closed area you click in. The view's edges and the sketch's lines bound it, hidden ones too. Set its *Angle* and *Spacing* first. The hatch follows when its lines change. |
| Delete Sketch Item | Deletes the line, point or hatch you click. For a hatch, click inside its area, away from lines and points: a line or point near the click is deleted first. |

**Finishing.** **Finish Sketch** closes the sketch and keeps its changes;
one **Undo** takes back everything you did since you opened it. **Cancel
Sketch** closes the sketch and puts it back as it was when you opened it;
a sketch you just started stays, with its projected lines only. The two
stand apart, so that a click meant for one does not land on the other.

**Leaving the sheet.** The open sketch is finished for you, as with Finish
Sketch, when you:

- choose, add or duplicate a sheet, or delete the one shown;
- open another drawing or the Model tab;
- close the drawing.

A command whose panel is still open is canceled first: click its OK before
you leave, if you want its result.

**Using the drawing's other tools.** You can choose a tool that is not the
sketch's while a sketch is open: Base View, Section View, Center Mark,
Dimension, Text or any other that places something on the sheet. The
Drawing tab is not shown then, so choose the tool in one of these places:

- the command search: type the tool's name;
- a view's right-click menu, for the views made from it, such as **Section
  View** and **Detail View**;
- the tool's key, if you gave it one in Keyboard Shortcuts. A key that the
  sketch uses too is the sketch's: **D** is Sketch Dimension.

The sketch is then finished first, as with **Finish Sketch**, and the tool
starts. What you make with it is not part of the sketch, so **Cancel
Sketch** never takes it back. While a sketch command's panel is open
(Offset, for example), these tools are not available: close the panel
first.

**Changing something else in the drawing.** Any other change to the
drawing finishes an open sketch first too: a revision you add, a change
in **Sheet…**, **Snap to Grid**, or a view you turn, hide a body in or
delete from its right-click menu or its panel. The change is an **Undo**
step of its own, so **Cancel Sketch** never takes it back. Open the
sketch again to go on with it. A sketch open in one design stays open
while you work in another design's window.

**Showing and hiding.** The eye beside a sketch in the Drawings card hides
the whole sketch on the sheet or shows it again. Prints and exported PDF,
SVG, DXF and DWG files have the sketches that the sheet shows.

**Deleting one.** Right-click the sketch in the Drawings card and choose
**Delete**, or click it there and press Delete. Its view stays, and **Undo**
brings the sketch back. With Ctrl+click or Shift+click (Command+click on
macOS) you can select it with views, annotations and other sketches and
delete them together in one step. The sketch you are editing cannot be
deleted: choose **Finish Sketch** or **Cancel Sketch** first.

#### Tables and balloons

The Tables group has the tables' tools:

| Tool | What it makes |
|---|---|
| Hole Table | A table of the holes a view sees end on. Click the view, then where the table goes. Each hole gets a tag in the view: A1, A2, … for the holes of one size, B1 for the next size (or 1, 2, 3 with *Tags: Numbers*). The table lists each tag with the hole's X and Y from the view's lower left corner (or from the component's origin), its size, depth and thread. |
| Bill of Materials | A numbered list of the components a view shows, with how many of each it shows, their names, descriptions and materials. Click the view, then where the list goes. *Rows: Components Only* lists the components with bodies inside subassemblies instead of the first level. With *Balloons* (on unless you switch it off) a balloon goes on each listed item in the view, as the Balloon tool would place it. |
| Bend Table | The bends of a sheet's Flat Pattern, one row each in the sheet's bend order ([Bend Order](more-features.md#sheet-metal)): its number, direction (UP or DOWN), angle and inside radius, as the view's bend notes give them. Click a Flat Pattern view, then where the table goes. A view that shows no Flat Pattern takes no bend table. |
| Balloon | A component's number from the bill of materials, in a circle on a leader. Click an edge of the component on a view, then where the balloon goes. |
| Inspection Balloon | An item number in a hexagon beside a dimension or another annotation, for an inspection report. See *Inspection balloons and the inspection table* below. |
| Inspection Table | A table of the drawing's inspection balloons with their values and tolerances and cells to fill in. |
| Parameter Table | A table of the design's parameters with their values. Click where its upper left corner goes. See *A table of the design's parameters* below. |
| Fiducial | An inspection item's number in a triangle, wherever you click. |
| Custom Table | A table you fill in yourself. Click where its upper left corner goes: it starts with 2 x 2 empty cells. See *Custom tables* below. |

A table follows the design: add a component, delete an occurrence or a
hole, and its rows change; the balloons keep their numbers in step. A
bend table follows the sheet's bends and their order. A
balloon whose component is gone, or that no bill of materials on its sheet
lists, is marked broken. Drag a table or a balloon to move it; a
balloon stays where it is relative to its component. While you drag a
balloon, MitCad shows it where it will go, with its number and its
leader from the component; Esc before you release the button puts it
back and changes nothing. Esc does the same during any drag on the
sheet: a view, its label, a dimension, a note or a selection box.

A row the design gains later gets no balloon by itself. Right-click the
bill of materials and choose **Add Missing Balloons**: each of its rows
that has no balloon on its view gets one, placed as the *Balloons* option
places them and clear of the balloons already there. The balloons you
placed stay where they are, a hidden balloon counts for its row, and
Undo takes the new balloons away in one step. The status bar says how
many were added and names the item numbers that got none: a row whose
components show no straight edge in the view, or whose balloon would
show the number of another bill of materials on the same view.

Select a table to change it in the panel: its **Columns** (a bill of materials
can also show any property of the components: type the property's name
under *More Columns*, such as `Vendor`), **Sort By** and
**Descending**, a hole table's **Origin** and **Tags**, a bill of materials's
**Rows** and **Group identical parts**, and its **Title**. The numbers of a
bill of materials follow its sort. **Title** shows the title the sheet
draws over the table (BILL OF MATERIALS, HOLES (mm) or BENDS (mm) until
you type your own); clear it for a table without a title: its grid stays
where it is on the sheet. Type the table's own title again to get it back.

Format a table to fit its sheet and your company's standard in the same
panel (any table: bill of materials, hole table, bend table, inspection
table, parameter table):

- **Column Order** lists the shown columns in their order on the sheet.
  Select one and click **Move Up** or **Move Down**. Switching a column
  off under Columns keeps the order of the others; a column you switch on
  again, or a property you add under More Columns, comes last.
- The selected column's **Column Header** replaces its heading with your
  own text, as typed, accents included (`CÓDIGO`, `DESCRIÇÃO`, `QTD`);
  clear it for the column's own heading. Sorting and the column's other
  settings stay with the column whatever you call it.
- **Column Width (mm)** gives the selected column a width of its own;
  leave it blank for Auto (as wide as its widest text). In a column with
  a width, long texts wrap between words, and a long unbroken text such as
  a part number wraps between its letters; the row grows so that all of
  it shows. A width too narrow for a letter and the cell's padding is
  refused and the status bar says the least width. You can also drag the
  selected column's right border on the sheet (the table's right side for
  its last column) while the table is selected: the pointer shows the
  resize arrows over it. Dragging anywhere else on the table moves it.
- **Alignment** puts the selected column's heading and cells at the
  **Left** (the default), in the **Center** or at the **Right**: center
  item numbers and right-align quantities while descriptions stay at the
  left.
- **Row Height (mm)** sets the least height of the table's rows (not its
  heading); blank is Auto. Rows with more lines of text are taller.
- **Header Row** puts the row of column headings at the **Top** (the
  default) or at the **Bottom**. With Bottom the headings are the lowest
  row, item 1 sits right above them and the table grows upward as rows
  are added, so a bill of materials can stand directly on the title
  block. Switching keeps the table's lower left corner where it is; the
  title stays above the table.
- **Header Style** letters every column heading **Bold**, **Italic** or
  **Underline**, alone or together. A column whose width is Auto widens
  to fit its bold heading.
- **Split After Rows** splits a long table into blocks side by side: type
  how many rows each block holds, and the rows after that continue in a
  new block beside it, so that a long bill of materials stays on the
  sheet. Blank (the default) keeps one block. While it is set:
  - **Repeat Header** (on by default) gives every block the header row;
    off, only the first block has it.
  - **Split Direction** puts each next block to the **Left** (the
    default, for a table at the sheet's right side) or to the **Right**
    of the block before it.
  - **Split Gap (mm)** is the space between the blocks; blank or 0 (the
    default) lets them share their border line.

  The first block stays where the table is placed, the others hang from
  its top (or stand on its bottom with Header Row at the Bottom), every
  block with the same column widths. The title stays over the first
  block; item numbers, the sort and the balloons do not change. Dragging
  a column's border in any block sets that column's width in all of them.

Widths and row heights are lengths on the paper: **Text Height (mm)**
does not change them, and a column too narrow for a larger text height is
drawn as wide as that text needs. Each change is one Undo step, is saved
with the drawing, and the print and the PDF, SVG, DXF and DWG exports
show the table as the sheet does. A table you have not formatted looks as
it always did.

**Docking a table to the frame or the title block.** Drag a Bill of
Materials, a Hole Table, a Bend Table, an Inspection Table or a Parameter
Table near the drawing frame or the title block and it snaps flush onto it once its edge comes within 3 mm:
onto the frame's corners and sides (inside the frame; under a revision
table in the frame's upper right corner), or onto the title
block's top edge (above the room kept for the revision table, so a later
revision covers nothing), its left edge, its upper left corner, the
corner where its top meets the frame's right edge, or the corner where
its left edge meets the frame's bottom. A hint beside the pointer names
the snap, for example *Frame, upper right corner* or *Title block, top
edge*. Drop the table there and it stays docked: when rows or columns are
added (a component added to the assembly, a column shown) it stays flush,
a table on the frame's upper right corner widening to the left and one on
the title block growing upward, and it follows a change of the sheet's
size or template. Drag it away from every snap to set it free again; hold
Shift (or Alt) while dragging to place it anywhere, also near the frame.
The snap to the frame and the title block goes before Snap to Grid.

**A table's format in the sheet's template.** Once a Bill of Materials
(or a Hole Table, a Bend Table, an Inspection Table, a Parameter Table) looks the way your drawings want it
(your own column headers, for example in Portuguese, the columns' order
and widths, their alignment, Row Height, Header Row, Header Style, the
split, the text height, and its dock when it is docked), right-click it
and choose **Save Format to Template**: the sheet's template keeps that
format for its kind, in one undo step. Every new table of that kind on
the sheet starts with it, its rows from its own view; a column of a
property the design does not have shows empty cells. Choose **Save as
Template…** in the sheet tab's menu to keep the format in your library
or the project's: a drawing of another design made with that template
gives its Bill of Materials the same format with that design's
components, on the sheet and in print, PDF, SVG, DXF and DWG. What you
change in the tool's options (Rows, Group identical parts, Origin,
Tags) goes before the format; a free table's place is not kept, a new
table goes where you click. **Apply Template Format** in a table's
context menu gives a table placed before the template's format (one
undo step; it stays where it is unless the format is docked). It is
disabled, its tooltip saying why, while the sheet's template keeps no
format for that kind of table. Choosing another template in Sheet…
changes no table already placed. A Custom Table holds cells, not a
format, and has none in the template.

The columns of a bill of materials:

| Column | What it shows |
|---|---|
| Name | A library part's designation, else the component's name. |
| Part Number | The component's own Part number; without one, the number its library or Build entry gives. |
| Description | The component's Description. |
| Material | The material of the component's bodies. |

Set Part number and Description in the component's **Property Sets…**
(its browser menu): they are standing rows there (see Properties). While
a shown Part Number or Description cell is empty, the table's panel says
so under Columns.

**Custom tables.** Custom Table, in the Tables group, places a
table of your own: a click puts its upper left corner there, with two
rows and two columns of empty cells (columns 40 mm wide, rows 8 mm
high). Fill it in on the sheet or in its panel:

- **Double-click a cell** to type its text in place; Enter or a click
  elsewhere keeps it, Esc drops it.
- **Click a cell** of the selected table to show it in the panel: its
  **Text**, its **Style** (**Bold**, **Italic**, **Underline**) and its
  **Alignment** (*Column's*, or **Left**, **Center** or **Right** of its
  own), its column's **Column Alignment** and **Column Width (mm)**, and
  its row's **Row Height (mm)**.
- **Insert Row Above**, **Insert Row Below**, **Insert Column Left** and
  **Insert Column Right** add an empty row or column beside that cell;
  **Delete Row** and **Delete Column** delete its row or column (a table
  keeps one of each).
- **Drag a border**: while the table is selected, the chosen cell's
  column's right border and its row's lower border show the resize
  arrows; drag them to set the width or the height. Dragging anywhere
  else on the table moves it, on the grid when Snap to Grid is on.

Lines of text in a cell are written one under another, centered in the
cell's height; a text wider than its cell is not shrunk. Each change is
one Undo step and is saved with the drawing; the print and the PDF, SVG,
DXF and DWG exports show the table as the sheet does, with thin lines.

**A page of the Notebook on a sheet.** Notebook Page, in the Text group,
shows what you wrote in the design's Notebook on the sheet: general notes, a
test's results, how to assemble. Choose the **Page** and the **Section** (the
whole page, or one heading with what is under it), then click where the upper
left corner goes.

- **It follows the page.** Change the text in the Notebook and the sheet
  changes too; a value on the page is always the one of now. Double-click the
  frame, or **Open Page**, opens the page.
- **It looks like the drawing.** The text has the drawing's font and height.
  Links are written as their names and to-dos have boxes; tables, pictures
  and code blocks are drawn.
- **Its frame** is resized by its right edge, its lower edge or the corner
  between them, or by **Frame Width** and **Frame Height**. Dragging anywhere
  else moves it.
- **When the text does not fit,** the frame is dashed on the screen with a
  warning under it. Make the frame larger, choose a section, or make the
  text smaller. Prints and exports have no such mark, and leave out what does
  not fit.

You can place a page on an Assembly Instructions drawing too.

**A table of the design's parameters.** **Parameter Table** lists
parameters of the design with their values, for example the main sizes of a
part made in several sizes. Click where its upper left corner goes; no view
is needed. **Rows**, in the tool's options and in the panel of a table on
the sheet, says which parameters it lists:

- **User Parameters** (the default): the ones you made in Edit Parameters.
- **Published**: the ones with a star in Edit Parameters.
- **All Parameters**: the model's own dimensions too, such as `d1`.
- **Chosen**: the ones you check in the list under Rows.

The table follows the design: change a parameter and its value changes on
the sheet, rename it and the table shows the new name, delete it and its
row goes. Its columns are Name, Value and Comment; switch on **Expression**
and **Unit** under Columns if you need them. It is sorted by name until you
choose another column under **Sort By**, and its title is PARAMETERS until
you type another or clear it. Everything else is as in every table: column
order, headers and widths, the split, docking and Save Format to Template,
which keeps the table's look but not which parameters it lists.

**Inspection balloons and the inspection table.** For an inspection
report, number the dimensions and notes to check, list them in a table with
cells to fill in, and mark where to measure. All of it is saved with the
drawing.

- **Inspection Balloon** puts an item number in a hexagon beside a
  dimension or any other annotation. Select the annotations first and start
  the tool to number them all at once, in the order you selected them, or
  start it and click them one by one, on any sheet; Esc ends it. The numbers
  run through the whole drawing. Drag a balloon to move it; it follows its
  annotation, and is marked broken when the annotation is deleted. An
  annotation of the model that a view shows with *Model Annotations* is not
  the drawing's own: to number it, first select its view and click *Keep
  Model Annotations*.
- **Renumber Inspection Balloons** (in the Tables group, and in the
  right-click menu of a balloon or an inspection table) takes away the
  balloons of deleted annotations and numbers the rest again without gaps,
  in one undo step.
- **Inspection Table** lists every inspection balloon of the drawing,
  whatever sheet it is on: click where its upper left corner goes. For a
  sheet of its own, add a sheet and place the table there.
- **Fiducial** puts an item's number in a triangle anywhere on a view or a
  sheet, for example where to measure. Click the item's balloon or its row in
  the table (or choose it under **Item** in the panel), then where the mark
  goes, also on another sheet. A mark on a view moves with the view. A
  fiducial is no datum.

The columns of an inspection table:

| Column | What it shows |
|---|---|
| Item Number | The balloon's number. |
| Name | What you type for the item, in the table or in its balloon's panel. |
| Dimension | The dimension's value as the sheet writes it, a hole callout, or a note's text. For another annotation, type it. |
| Tolerance | The dimension's or the feature control frame's tolerance as the sheet writes it, for example `±0.05` or `H7`. Without one, the cell is blank and you can type in it. |
| Fiducial | The sheet and the zone of the item's fiducials, for example `Sheet1 B2`. The zone is the one marked on the sheet's frame (see *Zones* under [Templates and revisions](#templates-and-revisions)). A sheet without zones is divided the same way for its size: on an A size letters run from the top down and numbers from the left, on an ANSI size letters run from the bottom up and numbers from the right. |
| Inspected Value, Inspection Date, Inspector | Blank, to fill in by hand. |

**Double-click a cell** of the Name column, or of a column of your own, to
type in it. What you type stays with its item, however the table is sorted.
Change a value or a tolerance on the sheet and its row follows; a deleted
dimension's row shows `?` until you renumber.

The table's panel has what every table's has (columns, sort, headers,
widths, header row, split, title, docking, Save Format to Template), and
also:

- **More Columns** adds columns of your own: type their names with commas
  between them, for example `Gauge, Method`.
- **Final Sign-off Row** (on by default) is a last row to sign, with cells
  labeled Serial Number, Purchase Order, Company Name, Signatory, Date-Time
  and Signature.

**Filling in the PDF.** In a PDF file the table's blank cells and its
sign-off row are fields to fill in with a PDF reader, and Signature is an
empty signature field. To write a plain PDF, switch **Fillable Inspection
Fields** off in the Export… menu before you export. The print and the SVG,
DXF and DWG files show the cells empty.

#### Sheets

The tabs over the sheet are the drawing's sheets: click a tab to show
its sheet. **+** adds a sheet at the end, and so does **Add Sheet…** in the
blank sheet's menu. Both first ask for the new sheet's setup, the same
fields as Sheet…, which start as the last sheet has them; Cancel adds
nothing. The context menu of a tab renames or
deletes it. **Sheet…**, above the sheet and in the panel beside it while
nothing is selected, sets the sheet's template, size (A4 to A0, ANSI
A to E, or **Custom**: a width and a height of your own in millimeters,
10 to 10 000 each; such a sheet lies as you give it, so its orientation
is off), landscape or portrait, its scale, the projection method, the units of its
dimensions and tables (the design's, or millimeters, inches and others),
and the title block's title, drawing number, author and date. Without a drawing number, the title block names the bodies.
Without a date, it shows the date of the day.

**Scale** is a ratio from the list or one you type, such as 2:3. A sheet
without views keeps it, its title block says it, and the first base view
or Flat Pattern view you place starts at it. With *Fit the Sheet* the
sheet has none, and its first view takes a scale that fits. On a sheet with
views, Scale is that of the first base view: change it, and that view and
the views at *The Sheet's* scale are drawn at the new one, while a view with
a scale of its own keeps it.

The Drawing tab's **Export** menu writes the drawing as PDF (all sheets), SVG, DXF or DWG (a file
per sheet). In a saved design the file name it suggests is the design's,
such as ABC-0003.pdf for ABC-0003.mitcad. When the design has more
than one drawing and cut sheet in all, the drawing's name follows:
ABC-0003 - Drawing2.pdf; a drawing named as the design gives the name
once (ABC-0003.pdf). A cut sheet's Export is named the same way. A design that is not saved yet suggests the drawing's name. You can change
the name before you save. File › Print gives the printer the same name. In a DXF or DWG file each kind of line has a layer of its own
with the line's width as its line weight and its dashes as its line type,
and line weight display is on, so the file opens and prints with the
widths the sheet shows. The command line writes a drawing of the design too, all
its sheets or one (`--sheet 2`: the second):

```
mitcad-cli export-drawing design.mitcad design.pdf --drawing Drawing1
mitcad-cli export-drawing design.mitcad sheet2.svg --drawing Drawing1 --sheet 2
```

The drawing is written as it is: the options that lay out a new
drawing (`--views`, `--scale` and the others) are refused with
`--drawing`.

#### Templates and revisions

A sheet's **template** gives it its frame, its title block and its
revision table, and the format new tables start with when one was kept
with Save Format to Template (see *A table's format in the sheet's
template* under Tables and balloons). Create Drawing and Sheet… offer:

- **ISO** (A sizes) and **ANSI** (ANSI sizes), built in;
- **Blank**, built in: no border and no title block, so the views can
  use the whole sheet within its 10 mm margins. Sheet… then hides the
  title, drawing number, author and date; they are kept and show again
  when you choose a template with a title block;
- your own templates, kept in your library beside your materials and
  print profiles;
- the templates of the project the design is in, kept in the project;
- **Simple Title Block**: the block Export Drawing draws.

Choosing a template in Create Drawing or Sheet… also sets its sheet
size and its projection method (ISO first angle, ANSI third angle; a
template you save keeps its sheet's); in Create Drawing it also sets the
dimensioning standard (ISO for ISO, ASME for ANSI). Sheet… keeps the sheet's
projection method while sections or details are drawn on its projected
views, and says so. A sheet keeps a copy of its
template, so the drawing looks the same wherever the design goes.

The title block's fields come from the design and follow it: the title
(the component's property `Title`, which for the root is the Title of
File › Design Properties…, else the design's or the component's name),
the drawing number (else the part number), the part number, the
description (the property `Description`, else the summary's Comments),
the material (the property `Material`,
else the materials of the bodies the drawing's views show, each once:
`PLA, Aluminum` for a component of mixed bodies; a body with no material
adds none), the mass (the property `Mass`, else worked
out from the bodies and their materials), who drew it
(else the property `Author`, else the summary's Author), the date, the
scale, the sheet (`1/2`) and the latest revision. Sheet… sets the title, drawing number, author and
date of the sheet over the design's. A template's field can show any
property of the component, written in braces: `{Customer}`,
`{Identity/Customer}`.

These are all the names a field fills in by itself (write them in
braces, `{part_number}`; Insert Property… in the menu of a field's Text
in Edit Title Block lists them):

| Name | Shows | When it has nothing |
|---|---|---|
| `title` | the sheet's Title (Sheet…) | the property `Title` (for the whole design: Title in File › Design Properties…), else the design's or the component's name |
| `name` | the design's or the component's name | |
| `drawing` | the drawing's name | |
| `number` | the sheet's Drawing Number (Sheet…) | the property `Part number`, else empty |
| `part_number` | the property `Part number` | empty |
| `part_name` | the name of the component this sheet's views show (see *The component on the sheet* below) | empty |
| `sheet_part_number` | the property `Part number` of the component this sheet's views show | empty |
| `description` | the property `Description` | the Comments of File › Design Properties…, else empty |
| `author` | the sheet's Drawn By (Sheet…) | the property `Author`, else the Author of File › Design Properties…, else empty |
| `date` | the sheet's Date (Sheet…) | today's date |
| `scale` | the sheet's scale (`1:2`) | |
| `sheet` | the sheet and the number of sheets (`1/2`) | |
| `sheet_number` | the sheet's number (`1`) | |
| `sheets` | the number of sheets (`2`) | |
| `size` | the sheet's size (`A3`) | |
| `units` | the unit of the sheet's dimensions (`mm`) | |
| `projection` | `FIRST ANGLE` or `THIRD ANGLE` | |
| `revision` | the latest revision's letter | `-` before the first revision |
| `release` | the name of the release the design is (see *Releases* under Version History) | empty when the design has changed since a release |
| `material` | the property `Material` | the materials of the bodies the drawing's views show |
| `mass` | the property `Mass` | worked out from the bodies and their materials |
| `param:Name` | the value of the design's parameter `Name` | `{param:Name}` as written when the design has no such parameter |
| any other name | the sheet's value of the template's own property of that name (Sheet…) | the property's default in the template, else the component's property of that name, else empty |

**The component on the sheet.** In a drawing of an assembly with a sheet
for each component, `{title}`, `{name}` and `{part_number}` show the
assembly's on every sheet. Write `{part_name}` and `{sheet_part_number}` in the
title block's fields instead, and each sheet shows the name and the Part
number of the component on it, without typing a title per sheet:

- views of one component, also several of them, of more than one of its
  occurrences, their projected, section and detail views, or its Flat
  Pattern: that component;
- a view of the whole assembly, or of several components together: the
  assembly;
- views of different components on one sheet, a view that cannot be drawn,
  a view placed from a linked design's drawing, or no view: both are empty.
  Hidden views do not count.

A component without a Part number leaves `{sheet_part_number}` empty;
MitCad never puts the assembly's in its place. When your template, the
sheet or the drawing's component already has a property of its own called
`part_name` or `sheet_part_number`, the field keeps showing that one.

`{File name}` works as any property: the computed **File name** of the
drawing's component, the design file's name without `.mitcad` (a linked
component's drawings are made in its own file, so they show that file's
name). See *Properties* under
[Components and assemblies](components-and-assemblies.md#properties).
It follows Save As and a rename at once. `{name}` stays the design's or
the component's name.

A template can have **properties of its own**, such as `Checked By` or
`Customer`, so that you do not make them again in every design: add them
under Properties in Edit Title Block, each with a default if you want
one, and write them in a field's Text in braces (`{Checked By}`).
Sheet… then lists them under the sheet's date to fill in for each sheet;
a field shows the sheet's value, else the template's default, else the
component's property of that name. Save as Template… keeps them in the
template.

The MATERIAL field of the ISO and ANSI templates, and `{material}` in a
template of your own, need no typing: give the component's bodies their
material (Material in the component's context menu, see
[Materials](appearances-and-rendering.md#materials)) and the field shows it, and it follows every
later change, also a change saved in a linked design and brought in by
Update Link. Set the component's `Material` property only when the
drawing should say something else (a catalog grade): it then takes the
field's place until you remove it. The Blank template has no title block.

**Save as Template…** in a sheet tab's menu saves the sheet's template
under a name to your library or the project's, with its size (a custom
size too), its title block's images, and the drawing's **Standard** and
**New Dimension Color**, which drawings made with it start with. A template is a small JSON file
in the folder `drawing-templates`, so it can be written by hand too.

**Edit Title Block** in a sheet tab's menu or the sheet's context menu
edits the sheet's title block on the sheet, for example to make your
company's block with its logo:

1. Choose Edit Title Block. The panel shows the block's tools; the
   drawing's own tools wait until you are done.
2. **Line**: click the two ends of a line. **Line Width** (Thin, Thick or
   Extra Thick), **Line Pattern** (Continuous, Dashed, Center Line or
   Long Dash Double Dot) and **Pattern Scale** in the panel set how the
   Line tool draws its next lines, and, with a line selected, how that
   line is drawn: for example thick lines for the block's main
   divisions and thin ones inside them. Pattern Scale makes a pattern's
   dashes and gaps longer (2: twice as long) or shorter (0.5); a
   continuous line has none, so the field is off for it. The lines show
   so on the sheet, in PDF, SVG and DXF files and on paper. **Field**: click two
   opposite corners of its cell, then type its **Label** (written small
   in the corner) and its **Text**, where names in braces are filled in
   from the design: `{material}`, `{mass}`, `{Customer}`, a parameter's
   value `{param:Length}` (see *Parameters in texts* below), the design's
   release `{release}` (see *Releases* under Version History); **Insert
   Property…** in the Text's menu (right-click it) puts in a name from
   the list above; **Text Height (mm)** sets its letters' height (3.5
   when empty), **Label Height (mm)** its label's (2 when empty), and
   **Align** puts both the label and the text at the cell's **Left**,
   **Center** or **Right**. **Label Style** and **Text Style** make the
   label or the text **Bold**, **Italic** or **Underline** (any of the
   three; none is Normal). These show the same on the sheet, in PDF,
   SVG, DXF and DWG files and on paper.
3. **Image…**: choose a PNG, JPEG or SVG file (a logo, 4 MB at most),
   then click two opposite corners of its box. The image is drawn whole
   in the box, keeping its proportions.
4. **Select**: click a line, field or image to select it, drag it to move
   it (Esc while you still hold the button puts it back where it was),
   Delete deletes it. A selected item shows orange squares: drag a
   field's or an image's corner or the middle of an edge to resize it, a
   line's end to move that end. The panel shows the selected item's
   place and size in millimeters from the block's lower left corner
   (**Cell X**, **Cell Y**, **Cell Width** and **Cell Height**; an
   image's the same; a line's **Start X**, **Start Y**, **End X** and
   **End Y**): type a value to place it exactly. Every click, move and
   resize snaps to the **Grid** (1 mm at first; choose a step from its
   list or type any step from 0.1 to 100 mm, such as 0.25 or 3; **Off**
   for none) and
   stays inside the block. Near another item, a click also snaps to a
   line's end, a cell's or an image's corner, or the line of a cell's
   edge or of an upright or level line, so new lines and fields meet a
   block brought in with Import Template… exactly, even where its lines
   are not on the grid; a moved item's edge snaps onto such a line the
   same way. **Width** and **Height**
   size the block, which stays in the frame's lower right corner.
   Clear **Frame** or **Title block** to leave the sheet's border or its
   title block (with its revision table) out; the block keeps its
   layout, so checking the box again brings it back as it was.
   **Zones**, under Frame, marks the frame with zones (see *Zones*
   below); it needs the frame.
   **Revision table** adds a table of the drawing's revisions, above the
   title block at first, also to a template that had none, such as one
   brought in with Import Template…; clear it to remove the table. While
   it is on, the box beside it, **Revision Rows**, sets how many of the
   latest revisions it shows (1 to 50), and **Columns…** sets your
   company's headings and widths: a heading and a width for the revision's letter,
   its description, its date and who made it (REV 12 mm, DESCRIPTION,
   DATE 24 mm and BY 28 mm at first). The description's width **Rest**
   fills what the other columns leave of the title block's width; give
   it a width and the table is as wide as its columns, its right edge on
   the title block's. A heading too long for its column is written
   smaller. **Place** sets where the table is drawn: **Above Title
   Block**, or **Top Right of Frame**, the frame's upper right corner,
   for a title block that leaves no room above it, such as one as high as
   the frame. A table that does not fit in the frame above the title
   block, or that covers something the title block draws in the corner, is
   refused, and the editor stays open with the reason and with what would
   fit: how high the title block may be, or how many rows the table may
   show.
   **Properties**: **Add Property** adds a property of the template's
   own (see above); type its name and its default beside it, **Remove**
   removes it. Renaming one renames it in the fields' texts too.
5. **Done** keeps the block in the sheet, one step to undo; **Cancel**
   leaves it as it was. If you leave the drawing with changes before Done
   (Home, Close Drawing, another workspace, a command of the 3D view,
   another drawing or Create Drawing…), or close the design or MitCad,
   MitCad asks whether to keep editing or to discard them. If you go to
   another sheet of the drawing, add or duplicate a sheet, or choose a
   view or an annotation in the Drawings card, MitCad keeps the changes as
   Done does, and Undo takes them back. If you delete the sheet you are
   editing, or its drawing, Undo brings it back with the changes. If Undo
   or Redo would take the sheet or its drawing away, MitCad asks first. A
   title block that does not fit its sheet cannot be kept: the sheet stays
   shown with the reason, until you correct the block or choose Cancel.

A sheet with the simple title block starts from the ISO template's
block. Then save the sheet with Save as Template…, and choose the
template in Create Drawing for your next drawings. The images are drawn
in PDF and SVG files. An SVG logo goes into PDF, DXF and DWG files as
its paths in their colors (in DXF and DWG as lines on a layer per
color), its text as the outlines of its letters in the font the logo
names. A font your computer does not have is replaced by the bundled
Droid Sans, and the export says so; text in Droid Sans, or in a generic
font such as sans-serif, looks the same on every computer. DXF and DWG
files hold no PNG or JPEG images, so they get such an image's outline,
and the export says so: use an SVG logo for DXF and DWG files.

**Zones.** Letters along the sheet's sides and numbers along its top and
bottom divide a sheet into fields, so that a note, a Bill of Materials or an
inspection report can point to a place on it: sheet 2, A1. Check **Zones**
in Edit Title Block and choose Done to mark them on the sheet's frame. The
sheet's size decides the fields:

- on an A size, or a size of your own, they are 50 mm long from the middle
  of the sheet (ISO 5457): A3 has 1 to 8 from the left and A to F from the
  top. A4 has its marks at the top and on the right only;
- on an ANSI size they are equal parts of the sheet (ASME Y14.1): ANSI B
  has 1 to 4 from the right and A and B from the bottom, so the title
  block is in A1.

The letters I and O are not used. The marks are outside the frame, so your
views keep their room, and they are the same on the sheet, on paper and in
PDF, SVG, DXF and DWG files. Margins under 2 mm have no room for them, and
MitCad then says so. The built-in templates have no zones: check the box
once and use Save as Template… to start your next drawings with them. A
section's or a detail's label can name the zone to look in (see *A view's
label* above).

**Import Template…** in a sheet tab's menu brings a template you already
have from another program: a DWG or DXF drawing of the template's sheet,
or a template file (`.f2t`) that holds such a drawing. When MitCad
cannot read a template file, open the template in the program that made
it, export it as a DWG or DXF drawing and import that. MitCad finds in
the drawing the sheet's edge and size (a size of your own too), the
frame, the title block in the frame's lower right corner with its lines,
and the revision table above it. Each text of the block becomes a field
of its cell: a text in brackets such as `<Title>`, `[Part Number]` or
`<Drawn By>` shows the design's title, part number or author, a name
MitCad does not know (`<Checked By>`) shows the component's property of
that name, and a label such as SCALE alone in its cell shows the scale
under it. Other texts, such as your company's name, stay as written.
The revision table keeps its rows and, when lines divide its header
into four columns (REV, DESCRIPTION, then the date and who made it), its
own headings and column widths; MitCad then draws the revisions in it.
Before it saves the template, the dialog lists what it does not keep:
arcs and circles of the block, images such as a logo, notes and zone
marks outside the block. Give the template a name and a library and
choose **Import**. Leave **Use it on this sheet and edit its title
block** on to put the template on the sheet and finish it in the title
block editor (add the logo, move a field), then Save as Template… again.
A file MitCad cannot read is refused with the reason, and your templates
stay as they were. A second import of the same name is saved beside the
first, and never replaces it.

**Add Revision…** adds a row to the drawing's revision table: its letter
(A, B, … in turn), a description, the date (today's when left empty)
and who made it. The revision table is drawn above the title block once
the drawing has a revision, the latest on top, and the title block
shows the latest letter. A template whose revision table has the
**Place** Top Right of Frame draws it in the frame's upper right corner
instead, its headings on top and the latest revision at the bottom; new
views and the hole table keep clear of it. On a sheet whose template
draws no revision table (the simple title block, or a template without
one) the revision is added all the same, and the status bar says so: check **Revision
table** in Edit Title Block to draw it, then Save as Template… to keep
the table in your template. The sheet's panel lists the revisions: a click
on one edits or deletes it.

**Parameters in texts.** A Text, a Note and a title block field can show
the value of one of the design's parameters, so that you keep values such
as a length, a customer or a finish in Edit Parameters and every drawing
that shows them follows. Right-click the text you are typing (the Text
and Note tools' Text, a note's Edit Text…, a title block field's Text),
or press the Menu key, and choose **Insert Parameter…**: pick a parameter
in the list (type part of its name to filter it) and it goes in at the
cursor as `{param:Length}`. You can type the same by hand and mix it
with other words: `L={param:Length} BY {param:Maker}` shows `L=120 mm BY
ACME`, a number with its unit and a text parameter's text. An area or a
volume takes the Decimals of Physical Properties and Property Sets, in a
Text and a Note as in a title block field, and with the thousands
separator on a number of 1000 and more is grouped (12,345.6789 mm, or
12.345,6789 mm on a drawing with a decimal comma). Change the
parameter in Edit Parameters and the sheet, its PDF, SVG, DXF and DWG
files and its printout show the new value; rename it and the texts
follow. Each drawing shows the parameters its own texts name. A template
saved with Save as Template… keeps the references; in a design that has
no such parameter the sheet shows the reference as written, and the
editor says under the text which parameter is missing.

**Properties in texts.** A Text and a Note can also show a component's
properties, as a title block field does: `Mass: {Mass}` shows the mass,
and `{Volume}`, `{Area}`, `{Thickness}`, `{Part number}` or a property
of your own (`{Customer}`, `{Identity/Customer}`) work the same. On an
assembly, `{Mass}`, `{Volume}` and `{Area}` are the totals with the
components below it, the same values with the same unit and decimals as
a title block field `{Mass}` shows. Which component they belong to:

- a Text or a Note on the sheet: the drawing's component, the whole
  design for a drawing of the design, as the title block;
- a Text in a view and a Note attached to a view: what the view shows.
  A view of one occurrence shows that component's values; a view of the
  whole design the design's.

The sheet's own values work the same: every name a title block field
takes shows in a Text or a Note what the field shows. `Checked:
{Checked By}` shows the value you gave Checked By in Sheet…, else the
template's default for it; `{drawing}`, `{sheet}`, `{scale}`,
`{revision}`, `{date}`, `{title}` and the other names of the title
block's table show the drawing's. In a view of one occurrence that
component's own properties come first, and the sheet's values after
them. A property with an empty value shows empty, as in the title
block.

**Insert Property…** in the same menu as Insert Parameter… lists the
values worked out, then the names the title block fills in and the
template's own properties, and puts the one you pick in at the cursor
in braces; any other property you can type by hand. The values follow
the design and the sheet whenever the sheet is drawn, exported or
printed. A name that names nothing, or a value there is none of (a mass
while a body has no material), stays as written on the sheet, as
`{Customer}`.

#### Cut sheets

A cut sheet lays flat components out at 1:1 on a sheet of material and writes
their outlines as a DXF or SVG file for a laser, water-jet or plasma
cutter: the ribs and formers of a model aircraft, brackets, panels.
It keeps no title block, frame, dimensions or hidden lines: only the
edges to cut. MitCad keeps it in the Drawings folder with the drawings,
and it follows the design: change a component, and its outline changes.

**Creating one.** Select the bodies to cut in the browser or the 3D view
(or none), then Create Drawing… (or Create Drawing in a Drawings
folder's menu). In the dialog, set **Kind** to **Cut Sheet** and type
the material's **Width** and **Height** (600 × 300 mm unless changed).
MitCad names it CutSheet1, CutSheet2 and so on, adds the selected bodies
as components and opens it.

**Components.** While a cut sheet is open the toolbar shows its **Cut Sheet** tab: Close Drawing, **Add Components…** and Export. **Add Components…** lists the bodies: choose one or several
(Ctrl+click) and a **Count** (2 for two components of each body). Each component is
its body seen square on to its largest flat face: the outer boundary of
the whole body and the holes and cut-outs that go right through it. A
blind hole or a pocket is not cut. On the design's own cut sheets the list
also has the plates of steel frames and the templates of coped ends
([Build tab](build-tab.md#modify)): a coped end unrolled, to print and wrap
round the tube. MitCad places new components in free room
from the top left of the sheet; **Nest Components…** on the Cut Sheet tab
lays them all out again (below).

- Drag a component to move it.
- Turn it from its menu (Rotate 90° Left, Rotate 90° Right) or type an
  angle in the panel's **Rotation**.
- **Face** in the panel chooses another flat face to lay it on.
- **Add Copy** adds one more of the same component; Delete removes one.

A component that overlaps another or reaches past the material's edge is
named in the panel and in the status bar. A component whose body is deleted
keeps a red box on the sheet until it is deleted or the body comes back.

**Flat Patterns.** A sheet metal part can go on a cut sheet as its Flat
Pattern: the flat blank, seen from the side its Flat Pattern is set to,
with its outline to cut and its bend lines on the layers `BEND_UP` and
`BEND_DOWN`, as the Flat Pattern's own DXF has them. The Sheet Metal tab
of the Build tab's Bill of Materials window adds them (**Add All to Cut
Sheet**). A part whose Flat Pattern can no longer be made stays on the
sheet with a warning, as a part whose body is deleted does.

**Writing the file.** The Cut Sheet tab's **Export** › **DXF…** or **SVG…** writes the
components at 1:1: an SVG file in millimeters, a DXF file in the
design's length unit or the unit you choose ([The unit of a DXF
file](import-and-export.md#the-unit-of-a-dxf-file)). Outer boundaries are on the layer
`CUT_OUTER` and holes on `CUT_INNER`, as the sheet-metal Flat Pattern's
DXF names them; arcs and circles stay arcs and circles, and curved
edges (splines) stay splines with their own control points (in SVG,
Bézier curves). Check **Component
Names on the LABEL Layer** in the same menu to write each component's name
as text on a layer `LABEL` (for engraving, or to tell the components apart).

**Nesting sheet metal from Make.** Make › Laser › **Nest Flat Patterns…**
lists the design's sheet-metal components: tick those to cut (the ones
selected in the design are ticked first, else all) and set their
**Copies** (as many as the design has of each). Choose **New Cut Sheet**
or one of the design's cut sheets, and give the sheet:

- **Width** and **Height** (2500 × 1250 mm at first), how many **Sheets**
  there are (**As needed** or a count) and which way its **Grain** runs;
- **Offcut**: a closed sketch profile drawn round an offcut, which is filled
  before whole sheets;
- **Spacing**, the material left between two cuts, and **Edge clearance**, the
  room from the sheet's edges;
- **Kerf**, the width the cut takes away. **From Rules** cuts each component
  with the kerf of its own Sheet Rules; **Own Value** is one kerf for all.
  When the rules set none MitCad says so and offers the value you used last.

Every length is shown in the design's unit and takes an expression of your
parameters too (`Stock_W`, `Bit + 1 mm`).

**Nest** packs the Flat Patterns by their outlines, the largest first, also in
the holes of others where they fit, turning each by quarter turns or, when it
has a **Grain**, only along the sheet's. Components that do not fit go on to
further cut sheets of the same size (CutSheet2, CutSheet3 and so on), all one
undo step, and MitCad tells how many sheets there are and how much of each is
used. A component larger than the sheet is refused. A large job shows its
progress, with **Cancel**. A component whose Flat Pattern cannot be made is
listed with the reason and cannot be ticked.

The cut sheet then opens. Move and turn the components there as you like;
**Nest Components…** lays them all out again. The panel shows the **Kerf** (when
the sheet's own is not the one in the rules, **Use the Rules' Kerf** takes
theirs) and how much of the sheet is **Used**. When a parameter, a component's
size or a kerf changes after the nesting, the panel says that the layout is out
of date and **Nest Again** nests it; nothing moves by itself. A cut sheet from
an older design keeps its kerf and its layout.

**Cutting with a plasma torch.** The Cut Sheet tab's **Show Cutting Paths**
draws over the sheet what the torch does: each outline's cutting path,
moved half the kerf off the component so that the component comes out at
its size, the lead-in from the pierce point (a small circle, numbered in
the cutting order) and, dashed, the moves between cuts. Each component's
holes are cut before its outer outline, and a component lying in another's
hole before that hole, so nothing falls out before it is cut; each outline
is cut with the component on the torch's right, and the lead-in starts in
the scrap. Bend lines and engraved or scored marks are not cut. While
something keeps the sheet from being cut, the status bar and the panel say
what: components that overlap or lie closer together than the kerf, a
component past the sheet's edge, a hole or notch narrower than the kerf, a
component whose body is gone. **Cutting Program…** shows the torch's
settings (**Kerf**, **Feed**, **Pierce height**, **Pierce delay**, **Cut
height**, **Travel height**, **Lead-in** and **Units**), says whether the
sheet can be cut with them, keeps them with the cut sheet and saves the
program (**Save Program…**) as a G-code file (`.nc`) for a plasma table on
a grbl 1.1 controller: the torch switched on with `M3` and off with `M5`,
its height on Z, the work zero at the sheet's lower left corner on its top
surface. Round holes, rounded corners and other arcs are cut as arcs
(`G2` and `G3`), so the table follows them smoothly; other curves are cut
as short straight moves (`G1`). MitCad CAM is highly experimental: check the program in a
simulator and run it first without the torch firing.

#### Export Drawing

Export Drawing (by the command search) writes the bodies as a drawing on a sheet. The
drawing has one of these formats:

| Format | Use                         |
|--------|-----------------------------|
| PDF    | To print or to send         |
| SVG    | For documents and web pages |
| DXF    | For other drawing programs, in the unit of the DXF unit row ([The unit of a DXF file](import-and-export.md#the-unit-of-a-dxf-file)) |
| DWG    | For other drawing programs: version R2000, with what the DXF file holds |

**Bodies.** MitCad draws the selected bodies or every visible body,
where the design shows them. A selected face, edge or vertex stands
for its body.

**Views.** The drawing has a front view, a top view and a right view.
MitCad removes the edges behind faces. An isometric view and a section
view are available on request. Third-angle projection puts the top
view above the front view and the right view to its right. First-angle
projection puts them the other way round. *Hidden Edges* draws
the edges behind faces as dashed lines. A section view never draws them:
there *Hidden Edges* is off and unavailable, in the view's panel and in
its menu, and its tooltip says why. The isometric view starts without
them; turn on its own *Hidden Edges* in its panel or its menu to draw
them dashed too. *Tangent Edges* draws the
edges where faces meet smoothly, such as the edges of fillets, as thin
lines; without it they are left out, however the body was made. The
seam of a round face is never drawn. The lines, small
fillets and threads are drawn as in a drawing in the design (see
*Lines* and *Threads* under Drawings in the design).

A section view cuts where a Section Analysis of the design cuts.
Select the Section Analysis under *Section view*. MitCad hatches the
cut faces. The view that sees the cutting plane edge on shows the
plane with its arrows and letters (SECTION A-A).

**Dimensions.** MitCad gives the width and the height of each view.
MitCad gives the diameter of each size of round hole once, with the
count of such holes (`4x Ø6.6 THRU`). MitCad also gives the
counterbore or countersink, and a tapped hole's thread. A thread with
a *Thread Depth* of its own gives its depth, and the drill's size and
depth on the line below (`M6x1 10`, then `Ø4.92 15`); a *Full Wall*
thread gives the drill's depth (`M6x1 15`). *Sketch
dimensions* adds the dimensions of the sketches that a view sees
square on. Values are in the design's unit.

**Hole table.** Each hole seen end on gets a tag. The tags are A1, A2
and so on in the first view, and B1 and so on in the next view. The
table at the top right lists each hole's position, size, depth and
thread. The position is from the view's lower left corner. A small
cross marks that corner. The depth is THRU for a hole through the
body.

**Sheet.** The sheet is A4 to A0 or ANSI A to E, landscape or
portrait. The sheet has a frame and a title block. The title block
shows the design's name, the bodies, the scale, the units, the date,
the sheet and the projection method. *Fit the Sheet* takes the largest
standard scale at which the views fit. When the hole callouts,
dimensions and hole table leave no room for the views, it takes the
largest standard scale at which the views alone fit, and MitCad says
that the views do not fit. Choose a larger sheet, or leave out the hole
table or the dimensions. The standard scales are 1:1,
1:2, 1:5 and so on, or 2:1, 5:1 and so on. You can also type a scale,
for example 1:3.

*Fillable inspection fields* (on by default) writes the blank cells of a
drawing's inspection table as fields to fill in the PDF file
([Tables and balloons](#tables-and-balloons)).

*One sheet per body* draws each body on a sheet of its own. For a PDF,
the sheets are the pages of one file. For SVG and DXF, MitCad writes
numbered files.

The dialog remembers its choices for the next drawing. MitCad keeps
the drawing it lays out in the root's Drawings folder. Open it to
change it, and export it again with Export… after a change of the
model. *Drawing* says which drawing the dialog writes: the one it laid
out last (the first choice), another of the design's drawings, or *New
Drawing*. A drawing of the design is written as it is: it follows the
model already, and what you made on it (annotations, tables, moved
views, more sheets, its template) stays. The dialog's view, sheet and
scale settings are for a new drawing only and are off while a drawing
of the design is chosen; change that drawing in its own workspace. So
exporting again does not add a new drawing each time. When the design cannot change at the moment (it is read-only,
or a command's panel is open), MitCad writes the file without keeping
a drawing. When the file cannot be written, the drawing is not kept
either. The command line writes the same file without keeping a
drawing:

```
mitcad-cli export-drawing design.mitcad design.pdf --sheet A3
```

It draws each shown body at every place the design shows it: a
component placed 100 times is drawn 100 times, and a hidden occurrence
is left out. The line it prints counts both, for example `Exported
design.pdf: drawing, 3 views, 12 bodies in 140 placements, A3, 1:10`.
The views it lays out show the bodies: an imported item MitCad has no
counterpart for (a placeholder in the timeline, such as a frame member)
has no body and draws nothing.

#### Printing

File › Print… (Ctrl+P) prints what is open:

- **A drawing** (in its workspace): each sheet on a page of its own size,
  at the sheet's scale, with what its PDF shows. The print dialog's page
  range chooses sheets. Choose a paper of the sheet's size: a sheet keeps
  its scale on paper of its size in either orientation (a landscape sheet
  on the same paper in portrait prints turned a quarter, as a landscape
  page does) and on a larger paper (centered). When the paper chosen is
  smaller than a sheet, a question shows the scale each such sheet would
  print at (*Page 2 at 77% of its size*) before anything is printed:
  **Change Paper…** (the default) opens the print dialog again, **Fit to
  Paper** prints those sheets scaled down to fit, and **Cancel** prints
  nothing. A printer prints every page on the paper of its first page;
  printing to a PDF file gives each page its sheet's size.
- **A cut sheet**: the components at 1:1, tiled over pages, or fitted to
  one page, in the **Print Cut Sheet** panel, as a sketch is printed
  ([Printing a template at 1:1](sketches.md#printing-a-template-at-11)).
- **The open sketch** once something is drawn in it ([Printing a template
  at 1:1](sketches.md#printing-a-template-at-11)).
- **The Cut List or Bill of Materials window** of the Build tab: its
  **Print…** button or Ctrl+P prints the tab shown.

With nothing of these open, Print is not available. The system's print
dialog chooses the printer, the paper and the copies.

#### Drawing book

A drawing book prints a set of existing drawings as one job: drawings of
the main design and of the designs it links, in an order you choose,
with a cover page if you want one. The book is saved with the main
design, so the same set prints again later.

1. Open the main design and choose File › Drawing Book….
2. The list groups the drawings by design: **This design**, then each
   linked design by its file name. A design linked several times is
   listed once. Check the drawings to print. Two designs' drawings with
   the same name are separate rows.
3. Put them in order with **Move Up** and **Move Down**: a drawing moves
   within its design, and a design row moves with all its drawings. The
   book prints in the order of the list.
4. Type a **Title**, and check **Cover page** for a first page with the
   title and the list of drawings. The cover is off by default.
5. **Print…** saves the book and opens the print dialog. **Save** keeps the
   book without printing it. Saving the book is one step that Undo takes
   back.

Every sheet of each checked drawing is printed, each on a page of its
own size, as File › Print… prints a drawing; when the paper chosen is
smaller than some of the pages, the same question lists those pages with
the scale each would print at. The linked designs are read
from their files as they are saved now, so a change you saved to a
source drawing is in the next print. Printing changes no design.

A checked drawing that is gone, or whose design is no longer linked or
cannot be read, is marked with a warning, and the dialog says why.
**Print…** is not available until you uncheck it or correct its design.

#### Assembly instructions

Assembly instructions are a picture manual of an [exploded
view](components-and-assemblies.md#exploded-views): a cover, a page with the
parts needed and a page for each step, for the person who puts the thing
together.

1. Make an exploded view of the assembly. Its last step is put in place
   first, so the instructions go through its steps from the last to the
   first. Give a step a **Note** for what its picture does not tell, such as
   *Tighten by hand first*.
2. Choose File › **Create Drawing…** and set **Kind** to **Assembly
   Instructions**, or click **Create Instructions…** in the Explode panel.
   Without an exploded view the dialog offers **Auto Explode**.
3. Choose the **Exploded view**, the **Size** and **Orientation** of the
   pages and the **Steps per page** (1, 2, 4 or 6), and whether to make the
   **Parts page** and the **Cover**. The dialog keeps your choices for the
   next time. Click **OK**.

The drawing *<component> Instructions* opens. It is an ordinary drawing in
the Drawings folder: move and edit its views, add notes and dimensions, and
print or export it as any drawing. Its pages have no title block and no
dimensions, only a page number at the foot. Making it is one step of Undo.

- **The cover** shows the design assembled, and its name.
- **The parts page** shows each different component once, with its picture,
  name, number and count. The numbers and counts are the Bill of
  Materials'. Fasteners from a library are drawn at 1:1, and the page says
  so: lay a screw on the page to tell it from the others. When the
  components do not fit on one page, more follow.
- **A step's page** shows the step's number, a picture, the step's note,
  and a box with what the step adds. What is in place already is light with
  thin lines; what the step adds is in its colors with wide lines, at its
  exploded place, with arrows to where it goes. All pictures have the same
  direction and scale. When the step's own components would be very small on
  paper, a detail view beside the picture shows them larger.

**When a step cannot be seen.** When what a step adds is hidden behind what
is in place, MitCad tells you so with the step's name when it makes the
drawing. Select the view on the step's page and choose another
**Orientation**: only that picture turns.

**The instructions follow the design.** When you change a size, a count, a
name or a note, the pages change too. A step you add gets its page in its
place, and the numbers after it move on. A step you remove takes its page
with it. Your own notes, dimensions and views on the other pages stay, and
so does a view or a text you moved. If you added something to the page of a
step you remove, the page stays and is marked: its source is gone. A
component you add later that no step moves is shown in place from the
start, and MitCad says so: add a step for it.

To put one step on any other drawing, see [Exploded
views](components-and-assemblies.md#exploded-views), *In drawings*.

#### KS drawings and Korean text

**Korean text on a sheet.** Notes, title block fields, tables, balloons
and dimension texts take Hangul, also mixed with Latin letters and
numbers (`M10 볼트`). A Hangul syllable is one em wide, so a title block
field writes a long Korean title smaller until it fits, as it does a long
Latin one. Where the sheet's font has no Hangul, the sheet, File › Print
and the SVG file take the letters from a font of the system that has
them. In the PDF file, Latin text is in Helvetica and Hangul in the
Korean font of the PDF reader (Adobe's Korean character collection, not
embedded): a reader with Asian font support shows it, such as a browser's
PDF viewer or a desktop reader with its Asian fonts installed. Japanese
kana and Chinese characters are written the same way, in the reader's
Japanese or Simplified Chinese font. The PDF keeps a Korean design name as
its title. A DXF or DWG file holds the texts as Unicode, and a text with
Hangul names the TrueType font Malgun Gothic (`malgun.ttf`, text style
`Korean`), so the program that opens the file draws it in that font or
in the Korean font it puts in its place; Latin texts keep the style
`Standard` with the font `txt` (see
[Text fonts in DXF and DWG files](import-and-export.md#text-fonts-in-dxf-and-dwg-files)).

**KS (Korean Industrial Standards) drawings.** The KS drafting standards
for mechanical drawings take the ISO rules that MitCad draws by, with
third-angle projection as their principle. To draw to them, start the
drawing with the ISO template, set the projection to third angle, and keep
the **Standard** ISO. The table maps the KS designations, with the
revision the national standards catalog lists (December 2026), to what
MitCad does:

| Subject | KS designation (revision) | In MitCad |
|---------|---------------------------|-----------|
| General drawing rules: lines, sheets, scales, projection | `KS A 0005` (2024) | The ISO line widths and types, the A0 to A4 sheets, the scales `1:2`, `2:1` and the others |
| Mechanical drawing | `KS B 0001` (2018) | The ISO template in third-angle projection |
| Sheet sizes | `KS A 0005`: the A series, A0 to A4 | A0 to A4, landscape or portrait |
| Projection | `KS A 0005`, `KS B 0001`: third angle as the principle, first angle allowed | Either projection method, with its symbol in the title block |
| Dimensioning | `KS B ISO 129-1` (2025) | **Standard** ISO: values along their dimension lines |
| Geometrical tolerancing | `KS A ISO 1101` (2021) | Feature control frames and datum labels by ISO 1101 |

The drawing tests check these points on representative sheets: the A0
to A4 sizes, the third-angle symbol in an ISO title block filled in
Hangul, every Korean value inside its field, and Hangul in the PDF, SVG
and DXF files. A test of the Korean interface types mixed Latin and
Hangul into a drawing's note, its title block's title and author, a 3D
note and a sketch text in a design whose folder and file are named in
Hangul, Docked in a small window and Floating at Text size 150 % with an
application font that has no Hangul; it reopens the design, finds what
it typed, and exports the drawing to PDF, SVG and DXF with the Hangul
kept. MitCad has no KS choice under **Standard**: no difference
from the ISO behavior above is known. Welding, surface texture and
thread symbols follow their ISO standards, as under Standard ISO; their KS
counterparts are not mapped yet.

#### 2D drafting: model space and paper space

Every drawing has a **model space** of its own for 2D drafting: lines,
arcs, circles, texts, hatches and the other 2D entities, drawn at full
size and with no 3D model behind them, so a drawing need not show any
view of a part. Each sheet has a **paper space** too: the lines and arcs
you draw on a sheet are kept there, and a design made by an earlier
version keeps showing its sheet lines and arcs as before, moved into the
paper space when it opens.

A view of the model space (a viewport) shows a window of it on a sheet at
a scale, with layers frozen in that view only. It draws the model space's
curves as they are, cut at the window's edges, without hiding lines.

In a project, the drafting is kept in files of its own under
`.mitcad/drafting`, one per part of a space, and saving writes only the
files whose content changed, so a large drawing saves quickly. The
version history takes these files with the design, as it takes the
B-rep files.

Opening the design from its project reads these files again. When some
of them are missing or damaged, or the design was opened outside its
project, the opening's warning names the drawing that cannot be changed,
and the drawing keeps what it had: put the project's files back (or open
the design from its project's folder) and open the design again, or open
a saved version of the design from Version History. Copying the design
into another project, Remove Project and Help › Send Feedback's design
take the drafting along, and say so when files are missing.

The 2D drafting commands are in the model API (`drafting_add`,
`drafting_modify`, `drafting_erase`, `drafting_pick` and
`drafting_query`); drawing in the model space with the mouse comes with
the drafting tools.

#### 2D drafting: the command line

The 2D drafting commands of a drawing (mitcad#4729) run through a command
line: type a command's name or alias (the line completes it as you type),
then answer its prompts one by one, by typing or by clicking in the
drawing. Each prompt says what it asks for, shows its default in `<…>`
(`Next point <10,5>`), and has its options as links, taken with a click
or by typing their name or its first letters. On the Model tab you can
type with the pointer in the drawing area too: what you type goes to the
command line, also a letter that is a key of a command elsewhere (`rec`
starts Rectangle, not Recent Commands, whose key is R). Keys with Ctrl
(Cmd on macOS), such as Ctrl+Z, keep their commands. With text typed in
the line, Ctrl+Z, Ctrl+Y, Delete and Backspace edit that text instead.

- Points: `x,y` in the drawing; `@dx,dy` from the last point; `@10<30` for
  10 units at 30° from the last point (counter-clockwise from the x
  axis, unless the drawing's angles say otherwise); `10<30` from the
  origin; a length alone for a point that far along the direction the
  pointer shows. `#` before coordinates marks them absolute, `*` in the
  world's coordinates.
- Distances and angles: a length or an angle, or a point clicked or
  typed, measured from the prompt's base point.
- Enter or Space takes what you typed, the default when you typed
  nothing, or ends the command where it can end (in a text Space is a
  space). With no command running, Enter or Space starts the last command
  again.
- Esc ends the command and keeps what it has drawn. `U`, or Backspace in
  an empty field, takes back the last value (one polyline segment).
  Each command is one step of Undo; Ctrl+Z while a command runs ends it
  and takes it back whole.
- Aliases: `L` Line, `PL` Polyline, `C` Circle, `A` Arc, `M` Move, `CO`
  Copy, `RO` Rotate, `TR` Trim, `EX` Extend, `O` Offset, `F` Fillet and
  the other classic ones; you can change them and add your own in an
  alias file, a line `alias, command` each.
- Zoom, pan and settings run during another command: type their name, or
  `'` before it (`'zoom`); the command goes on afterwards.
- At a point prompt, type an object snap for the next point only: `END`
  (endpoint), `MID` (midpoint), `INT` (intersection), `CEN` (center),
  `QUA` (quadrant), `TAN` (tangent), `PER` (perpendicular), `NEA`
  (nearest), `ORI` (origin), `NON` (none) and the others. `FROM` takes a base point and
  then an offset from it (`@5,0`); `M2P` takes two points and gives the
  middle between them.
- Up and Down in the field bring back what you typed before in this
  session, newest first: commands and answers, to run again with Enter or
  to edit first. Down past the newest brings back what you were typing.
- With no command running, `U` undoes the last command, as Undo does;
  `Undo` takes a number of commands to undo, or *Mark* to set a mark and
  *Back* to undo back to it; `Redo` redoes what was undone last.
- `LT` (Line Type): *?* lists the drawing's line types, *Load* loads line
  types from MitCad's library by name (`*` and `?` as wildcards, several
  with commas), *Set* makes one current for what you draw next
  (`ByLayer` again for the layer's).
- `MA` (Match Properties): pick the object to copy from, then select the
  objects that take its properties; *Settings* turns each property on or
  off for this run: layer, color, line type, line weight, line type
  scale, transparency, plot style, and a text's, dimension's, hatch's,
  polyline's, viewport's, table's or multileader's own.
- `UN` (Units): the length format and precision, the angle format and
  precision, the direction of angle 0, the direction angles are measured
  in and the insertion unit, each with the drawing's own as its default.
- A drawing variable's name typed alone, or `SET` and the name, shows its
  value and takes a new one (`LTSCALE`, `PDMODE`, `INSUNITS`, `CLAYER`,
  `ANGBASE` and the others MitCad uses), checked as its own command checks
  it; a variable of a file that MitCad keeps but does not use is shown
  only. `SET` then `?` lists them, with wildcards (`LT*`).
- The line keeps the session's prompts and answers, the last 1 000 lines,
  as its command history. **F2**, or the small button at the end of the
  line, opens it over the drawing: select text with the mouse or with
  Shift and the arrows and copy it with Ctrl+C (Cmd+C on macOS), Ctrl+A
  selects it all. It stays open while you draw, new lines coming at its
  end, and what you type in it goes to the command line. F2, Esc or the
  button closes it. On a Mac keyboard, press Fn with F2 when the system
  keeps the function keys for itself.

#### 2D drafting: drawing units

A drafting drawing has a unit of its own: millimeters, inches, feet,
meters and the others, or none. Its lengths are kept in that unit as they
are, so an inch drawing read from a DXF file keeps its values when it is
saved, opened and written again. The drawing's length format (decimal,
architectural, engineering, fractional or scientific) and angle format
(degrees, degrees, minutes and seconds, grads, radians or surveyor's
bearings) say how the command line shows lengths and angles and how it
reads them: in an inch drawing `12'6"` is 150 inches and `3 1/2` is 3.5.
A DXF file's header gives a drawing read from it its unit, its formats
and its line type scales; the other settings of the file are kept for
writing it back.

A metric drawing gets the ISO line types (`CENTER`, `HIDDEN`, `DASHED`,
`PHANTOM` and ISO 128's), an imperial one the imperial line types, in
its unit. Line weights are the standard ones, from 0.05 mm to 2.11 mm.
A view of an inch drawing's model space on a sheet is drawn in
millimeters at its scale, as a millimeter drawing's is.

#### 2D drafting: snaps and tracking

While a drafting command asks for a point, the sheet (or the Model tab's
drawing area) shows where a click will land: a small marker at the snapped point, with a hint beside it.

- **Object snaps**: ends, middles, centers, quadrants, intersections
  (also where two curves would meet if they went on), extensions,
  insertion points, nodes, perpendicular and tangent points from the last
  point, the nearest point, parallel, and the **origin**: the origin of
  the current UCS (where `0,0` typed lands), and the world's origin too
  when the UCS is moved, whether or not something is drawn there; on a
  sheet, the sheet's own. The origin is marked with the same square as
  an end. A drawing has its running snaps (ends, centers, intersections,
  extensions and the origin at first; a drawing saved with snaps of its
  own keeps them); a snap typed at the prompt (`END`, `INT`, `ORI`, …)
  holds alone for the next click, and the click after it uses the running
  snaps again.
- **Choosing the snaps as you draw**: hold Shift and right-click while a
  command asks for a point, on a sheet or on the Model tab. The menu lists
  the object snaps, the running ones checked. Check **Midpoint** and every
  middle snaps beside the other checked kinds, for each click and command
  that follows, on both the sheets and the Model tab. **Node** is for point
  entities. The choice is for this drawing while it is open: it is not saved
  and is no step of Undo, and the drawing opens again with its own running
  snaps. Below the line, **None**, **Temporary Track Point**, **From** and
  **Mid Between 2 Points** are for the next point only, as `NON`, `TT`,
  `FROM` and `M2P` typed at the prompt. Esc closes the menu and the command
  goes on. The keyboard's menu key opens the menu too. A right-click without
  Shift works as before: on a sheet it ends the command.
- **On a sheet** a point also snaps to what the views show: edges' ends,
  straight edges' middles, and centers and quadrants of circles and arcs,
  also of a kind that is not checked; one you uncheck in the menu is left
  out there too.
  While the drawing's **Snap to Grid** is on, any other point lands on the
  sheet's grid. Hold Shift or Alt to place a point freely.
- **Tracking**: rest the pointer on a snap point for a moment and it is
  acquired (a small cross); dotted lines then run from it horizontally
  and vertically, and the pointer snaps where they cross each other or
  the polar lines. Rest on it again to release it. `TT` and a point at a
  point prompt gives a tracking point for the next click.
- **Polar** turns the line from the last point onto steps of the polar
  angle (90° at first), the hint giving the distance and the angle;
  **ortho** keeps it horizontal or vertical; **grid snap** rounds a free
  point to the grid.
- **Turning them on and off**: **F3** turns the running snaps on or off,
  **F8** ortho, **F10** polar tracking and **F11** tracking, while the
  sheet, the Model tab's drawing area or the command line has the keys
  (there F11 does not switch to Full Screen). The buttons **Snaps**,
  **Ortho**, **Polar** and **Tracking** under the command line do the
  same and show which are on. You can turn one while a command runs; the
  command goes on. On a Mac keyboard, press Fn with the key when the
  system keeps the function keys for itself.
- The snap settings are the drawing's and are saved with it; each toggle
  is a step of Undo. The kinds saved as running, the polar angle and grid
  snap are changed through the model API (`drafting_snap_settings`) for
  now.

#### 2D drafting: live previews

While a drafting command runs, the drawing area shows what the next click
would do before you click, following the pointer (and the snap it lands
on):

- **The rubber band**: where the step measures from a point (a line's last
  point, Move's base point, a circle's center), a thin dashed line runs
  from that point to the pointer.
- **What the click makes**: the line, circle, dimension, text or copy the
  click would add is drawn in the preview's blue where it would go; what a
  command changes (Move, Rotate, Scale, Stretch, a grip, Trim, Extend,
  Fillet) is drawn in its new form, and its present form, like anything the
  click would remove, is dimmed into the background.
- At a step that asks for one entity (Trim's object, Fillet's second
  line), the preview shows the result for the entity under the pointer.
- Nothing of a preview stays: moving the pointer away, Esc or another
  step clears it, and only the click (or what you type) changes the
  drawing. Commands that work outside the drawing (Plot, Write Block,
  Open, the clipboard) show no preview, and a step that would refuse the
  pointer shows only the rubber band.

#### 2D drafting: layers, line types and properties

Each drafting entity is on a layer, and its color, line type and line
weight are its own or **ByLayer** (its layer's). An entity of a block
can take them **ByBlock**, from the block reference it is drawn through.

With nothing selected, the sheet panel's **Layers** section lists the
drawing's layers: Name, Current, On, Freeze, Lock, Color, Line Type,
Line Weight, Transparency and Plot. Click a check box's cell to turn it, or Current to
draw on that layer from now on; double-click a name (or press F2) to
rename it (layer 0 keeps its name).

- **On**: an off layer is not drawn. **Freeze**: not drawn and not
  regenerated; the current layer cannot be frozen. **Lock**: drawn
  faded, its entities snap but cannot be changed. **Plot**: printed.
- **New Layer** adds a layer (white, continuous, the default weight);
  **Make Current** draws on the selected layer; **Isolate Layer** turns
  every other layer off and locks it, **Unisolate** gives them back their
  states; **Thaw All**, **Turn All On** and **Unlock All** do so for
  every layer; **Layer Previous** takes back the last change of the
  layers' states.
- **Delete Layer** deletes the selected layer. A layer with entities
  asks first, saying how many: **Move and Delete** moves them to the
  layer you choose (layer 0 unless you choose another), **Erase and
  Delete** erases them with it. Layer 0, Defpoints, the current layer and
  the layers an external reference brings cannot be deleted. **Merge
  Layers…** moves the entities of the layers you tick, in the model space,
  on every sheet and in blocks, to the layer you choose **Into**, and
  deletes them. Undo takes either back.
- Below the list, the selected layer's **Color** (the index colors by
  name, *Index Color…* for any of the 255, *True Color…* for any color),
  **Line Type**, **Line Weight**, **Transparency** (a percent from 0,
  opaque, to 90) and **Description**.
- **Load Line Type** brings a line type of the library into the drawing,
  **Line Type Scale** scales every line type's dashes, and **Show Line
  Weights** draws the lines in their weights on the screen.

Select a view of the model space (a viewport) and its panel lists the
layers with **VP Freeze**: a layer frozen there is hidden in that view
only and stays in the others.

**Layer states** keep the layers' settings under a name to bring them
back later. Type `LA` (Layer) in the command line, then **State**:
**Save** asks for a name and a description and keeps every layer's on,
frozen, locked, plot, color, line type, line weight and transparency
(typed in a viewport, also the layers frozen there); **Restore** gives
them back (Layer Previous takes a restore back); **Rename**, **Delete**,
**List**, and **Import** brings the states of another drawing file
(`.dxf` or `.dwg`, a path relative to the design's folder). A drawing's
states are saved in its DXF or DWG file in the format's own form, and a
file's own states are read when you open it.

The **Layer** command does in the command line what the panel does,
one option after another until you press Enter: `?` lists layers, Make
(a new layer made current), Set, New, Rename, On, Off, Color, Line
Type, Line Weight, Transparency, Plot, Freeze, Thaw, Lock, Unlock and
Description. Layers are typed by name, with `*` and `?` as wildcards and
several separated by commas (`Unlock`, `*` unlocks every layer). The
layer tools work on the layers of the entities you select: `LAYOFF`
(off), `LAYFRZ` (frozen; typed in a viewport, frozen in that viewport
only), `LAYLCK` (locked), `LAYULK` (unlocks the layer of the entity you
pick), `LAYDEL` (deletes the layers and erases their entities, after
Yes), `LAYMRG` (merges them into the layer of an entity you pick, after
Yes) and `LAYCUR` (moves the entities to the current layer). `LAYTHW`
thaws and `LAYON` turns on every layer at once.

Select drafting entities on a sheet and the panel's **Properties**
section shows their **Layer**, **Color**, **Line Type**, **Line Weight**
and **Line Type Scale**; a property they do not share shows nothing
chosen. Choose another to change it for all of them, as one step of
Undo. For one entity it shows its own geometry too, a line's start and
end, a circle's center and radius, a text's contents and height: type a
new value to change it. **Make Its Layer Current** and **Isolate Its
Layers** work on the selection's layers; with several entities, **Match
Properties From** and **Match Layer From** copy one entity's properties
(layer, color, line type, line weight, line type scale and
transparency), or only its layer, onto the others. Entities on a locked layer are not
changed.

Entities selected in the **Model** tab show the same **Properties** in
the drawing panel: click one, drag a window round several, or use Quick
Select, and the panel follows; press Esc to clear it. (While a command
asks you for a point or a value the panel stays as it is.) Besides the
rows above there are **Transparency** (ByLayer, ByBlock, or type a
percent from 0 to 90) and, in a drawing that plots with named plot
styles, **Plot Style**.

Select entities of one kind and their own values follow:

- a text's Style, Justify, Width Factor and Obliquing; a hatch's Pattern
  Name, Scale, Angle (or a user-defined pattern's Spacing and Double),
  Island Detection and Associative, or a gradient's colors and angle; a
  dimension's Dim Style, Text Override, Measurement and its own Text
  Height, Arrow Size, extension lines and Precision; a leader's or
  multileader's style, arrowhead and landing; a table's style and its
  cells' texts; an image's place, size, Fade, Brightness and Contrast; a
  spline's Fit Tolerance (for a spline drawn through fit points: how far
  it may pass from them; it is fitted again); a wipeout's Position,
  Rotation and Scale (its outline moves, turns and grows with it) and
  Show Clipped (No hides the wipeout's whole rectangle, not only inside
  its outline); a viewport's scale and Display Locked; an attribute
  definition's Tag, Prompt and Default;
- a block reference's Name, place, rotation and scales, the **value of
  each of its attributes** (as Edit Attributes sets it), and for a
  dynamic block its **dynamic properties** by the block's own names
  (a door's width from its list, its visibility state, a flip).

A value they do not share shows nothing chosen; type or choose one to
give it to all of them, as one step of Undo. Several kinds together show
only the common rows.

#### 2D drafting: the Model tab

The **Model** tab, the first tab of the sheet tabs, shows the drawing's
model space where the sheet is; a sheet's tab shows the sheet again. The
Model tab always stays first. The model
space opens on the view the file was saved with, or showing everything in
it when the file has none. Turn the wheel to zoom about the
pointer, drag with the middle button to pan, and press Home to show
everything again. While Snap to Grid is on, the drawing's grid shows
there too, along the current UCS's axes, and the pointer's coordinates show at the lower left in the
drawing's units and precision.

Commands typed in the command line while the Model tab is shown draw in
the model space; on a sheet they draw in its paper space. Click in the
drawing area to give a command the point it asks for, or the entity it
asks you to select. `Z` (Zoom) shows a window you click or type, the
extents (`E`), the view before (`P`), or zooms in (`I`) and out (`O`);
`P` (Pan) moves the view from a base point to a second point. Both also
work on a sheet and during another command.

The toolbar shows the **Drafting** tab alone here: the 2D tools with
**Sketch Mode** and, under Output, **Plot to Sheet**. A sheet's tab brings the
sheet's two tabs back, with the one you used there in front.

**Named views** keep a window of the model space or of a sheet under a
name. Type `V` (View) and choose *Save* to keep what is shown, *Window*
to click or type the window's corners, *Restore* to show a view again,
*?* to list them or *Delete*. A restored view shows on its own tab: a
sheet's view switches to its sheet, a model space view to the Model tab,
and Zoom's *Previous* goes back to the view before. With nothing
selected, the panel lists the views under *Named views*, by the Model tab
and by sheet; click one to show it. The views are saved with the
drawing and written to DXF files, and the views of a DXF or DWG file
you open are listed there. Export DXF writes the view the Model tab
shows as the file's starting view.

Even a drawing of hundreds of thousands of entities pans and zooms
smoothly: only what the window shows is drawn, at the screen's
resolution, and an edit redraws only the part of the drawing it changed.
Dashed lines follow the drawing's line type scales, in a viewport also
the viewport's scale (when the drawing's setting for it is on); points
follow the drawing's point style and size, and line weights show when
the drawing shows them.

The Model tab's background follows the theme, and a sheet's paper is
white. To draw on other colors, choose them in Preferences › Drawings:
**Model space background** and **Around the sheet** (what a sheet lies
on) are *Follow the theme* or *Custom*, **Sheet paper** is *White* or
*Custom*; with *Custom*, click the color button beside it to pick the
color. Every open drawing changes at once, as it does when you change the
theme. Lines without a color of their
own (and those of color 7) are drawn black on a light background and
white on a dark one, and the selection, grips, snap marker, constraint
marks, grid and UCS icon take colors that show on it. Plots and exports
always keep white paper and black lines.

#### 2D drafting: the Drafting tab on a sheet

The **Drafting** tab beside the Drawing tab has the 2D tools of the Model
tab in the same groups: **Close Drawing**, **Draw**, **Modify**,
**Annotate**, **Layers** and **Blocks**. On a sheet they draw on its paper,
in the paper's millimeters. Sketch Mode and Plot to Sheet work on the Model tab
only, so they are not there.

Both tabs have a Line, an Arc, a Circle and a Rectangle:

- the **Drawing** tab's can be drawn in a view, and then follow it when it
  moves or changes its scale;
- the **Drafting** tab's are drawn on the paper and stay where you put
  them. The tooltips say which is which.

Type what a Drafting command asks for right after you click on the sheet:
the characters go to the command line, as on the Model tab. **Text** in the
Draw group, for example, takes the click for its start point, then the
height, the rotation and the text you type, each with Enter. The Drawing
tab's **Text** is a note of the sheet's: it can belong to a view, and be
bold, italic or underlined.

**Dimension** is the same tool on both tabs: click an edge in a view, and
the dimension says the part's true size at any view scale (100 for a 100 mm
edge in a 1:2 view). The dimension commands you type (`DLI`, `DAL` and the
others) measure the paper.

The **Modify** tools change what is drawn on the paper. Click a line that a
view shows from the 3D model, and the status bar says that it comes from the
model; nothing changes.

While you edit a drawing's sketch, the toolbar shows only the sketch's
tools (see *Drawing sketches*, which also says how to choose the drawing's
other tools then). **Finish Sketch** or **Cancel Sketch** brings back the
tab you had.

#### 2D drafting: selecting and grips

In the Model tab's drawing area, click an entity to select it. Drag from
left to right to select what lies wholly inside the window (drawn with a
solid line); drag from right to left to select also what the window
touches (a crossing, drawn dashed). Where entities overlap, click once
and press Tab to take the next of them instead. Entities on a layer that
is off, frozen or locked are not selected.

A click replaces the selection, as in the 3D view: Ctrl + click (Cmd on
macOS) or Shift + click adds an entity or takes a selected one out, and a
click on empty space or Esc clears the selection. If you are used to
other drafting programs, turn on **Classic drafting selection** in
Preferences › Drawings: a click then adds, Shift + click takes out, and
Esc clears.

Select first and then type a command such as Move or Erase, and the
command takes the selected entities at once. Or type the command first:
at its *Select objects* prompt each click or window adds to the
selection (Shift takes out), the prompt shows how many are selected, and
Enter gives them to the command. Type `ALL` for everything in the space,
`P` for the entities the last command took, `W` or `C` to give a
window's or a crossing's corners.

On a sheet, click a placed symbol, a polyline, a hatch or another drafting
entity to select it in the same way; the one under the pointer is
highlighted. Drag it to move the selection: its insertion point (or the grip
nearest to where you press) snaps as a command's point does. The lines, arcs,
circles and texts you draw on a sheet are selected as its annotations are,
and a box selects only those and the views.

Press Delete or Backspace to erase the selected entities, as Erase does;
Undo brings them back. While a command runs, Delete erases nothing.

Selected entities show their **grips**, small squares at their ends,
middles, centers, vertices and insertion points (for up to 100
entities). Click a grip to stretch the entity there: move the pointer and
click where the grip goes, or type a distance and press Enter to move it
that far towards the pointer, or type coordinates. Press Enter before
that to move, rotate, scale or mirror the selected entities about the
grip instead; the prompt's options do the same. The entities stay
selected afterwards, and Undo takes the whole edit back.

To select by what entities are rather than where they are, open **Quick
Select…**: in the Drafting tab's Modify menu, with the Quick Select
button at the top of the drawing panel's Properties, from the drawing
area's right-click menu, or by typing `QSELECT`. In its dialog choose
what it applies to (*Entire drawing*, or *Current selection* when
something is selected), the *Object type* (Multiple for every type), a
property in the *Properties* list (Layer, Color, Line Type, Line
Weight, Line Type Scale, Transparency, a block reference's Name, a
text's Style, or the type's own values such as a circle's Radius), the
*Operator* (`=`, `<>`, `>`, `<`, `*` for a wildcard match such as
`Wall*`; *Select All* takes every entity of the type) and the *Value*:
chosen from the drawing's layers, line types, line weights, colors,
blocks or styles where the property has such a list, typed otherwise.
*Include in new selection* selects what matches, *Exclude from new
selection* what does not; *Append to current selection* adds it to what
is selected. OK selects and closes, and the status bar says how many it
found. For example, *Entire drawing, Circle, Radius, `> Greater Than`, 5*
selects every circle larger than 5. Type `-QSELECT` to answer the same
questions on the command line instead (then **Include**, **Exclude** or
**Append** at the end). **Select Similar**
(`SELECTSIMILAR`) selects every entity like the ones selected: of the
same type, on the same layer and, for block references, hatches and
images, of the same block, pattern or image; its **Settings** option
chooses what is compared (color, layer, line type, line type scale, line
weight, plot style, object style, name). Both work in the Model tab and
on a sheet, leave out entities on layers that are off, frozen or locked,
and leave what they found selected for the next command; typed at a
command's *Select objects* prompt, they give that command its selection.

#### 2D drafting: the draw commands

Besides Line, the command line draws with these commands (mitcad#4740).
Type the name or alias, answer the prompts, and take an option by typing
its first letters. Each command is one step of Undo; Esc keeps what it
has drawn.

- **Polyline** (`PL`): one polyline from point to point. **Arc** switches
  to arcs that leave in the direction the last segment ended (**Second
  point** for an arc through a point instead), **Line** back to lines;
  **Width** and **Halfwidth** set the next segment's start and end width;
  **Length** goes on along the last segment; **Close** returns to the
  first point.
- **Circle** (`C`): a center and a radius (**Diameter** for a diameter),
  **3P** through three points, **2P** by the ends of a diameter, **Ttr**
  tangent to two lines, arcs or circles you click, with a radius.
- **Arc** (`A`): three points, or a start point and **Center** or
  **End**, then the end point, an included **Angle**, a **Chord length**,
  a **Direction** at the start or a **Radius**; **Center** at the first
  prompt starts from the center. A negative angle runs clockwise.
- **Rectangle** (`REC`): two corners; **Chamfer**, **Fillet** and
  **Width** before the first corner, **Dimensions** and **Rotation**
  before the second.
- **Polygon** (`POL`): the number of sides, a center, **Inscribed in
  circle** or **Circumscribed about circle**, and the radius; or **Edge**
  and the ends of one side.
- **Ellipse** (`EL`): the ends of one axis and the distance to the
  other (**Rotation** instead tilts a circle about the first axis);
  **Center** starts from the center; **Arc** draws an elliptical arc
  between a start and an end angle.
- **Spline** (`SPL`): points until Enter, the curve through them;
  **Method** **CV** makes the points its control points instead.
- **Point** (`PO`) draws a point; **Construction Line** (`XL`) lines
  without ends through a point (**Horizontal**, **Vertical**, **Angle**,
  **Bisect**); **Ray** lines from a start point on.
- **Donut** (`DO`): an inside and an outside diameter, then a center for
  each ring (inside 0 for a filled dot).
- **Revision Cloud**: a cloud of arcs round two corners, or with
  **Polygonal** round points you give; **Arc length** sets the arcs' size.
- **Wipeout**: points round an area that hides what lies under it.

#### 2D drafting: moving, copying and arranging

The modify commands change drafting entities you select. Type the
command, then click each entity to select it and press Enter to go on,
or select first and then type the command. Each command is one step of
Undo.

- **Erase** (`E`) removes the selection.
- **Move** (`M`) and **Copy** (`CO`): give a base point and a second
  point; the selection moves, or a copy lands, by the distance between
  them. Copy goes on making copies at each second point until you press
  Enter. Press Enter at the second point to move by the base point's
  coordinates, or choose **Displacement** and type it.
- **Rotate** (`RO`): a base point and an angle, typed or shown by a
  click. **Copy** keeps the selection and turns a copy; **Reference**
  turns from an angle you give (typed, or by two points) to a new one,
  for example from an edge's slope to level.
- **Scale** (`SC`): a base point and a factor. **Copy** and
  **Reference** work as in Rotate: scale a length you know to the length
  it must have.
- **Mirror** (`MI`): two points of the mirror line, then whether to erase
  the source (No keeps it and adds the mirrored copy). Texts stay
  readable unless the drawing mirrors text (its `MIRRTEXT` setting, read
  from a DXF file).
- **Stretch** (`S`): click two corners of a window across the entities'
  ends, then a base point and a second point. What lies wholly in the
  window moves; of what it crosses, only the ends and corners inside
  move, so a line gets longer and an arc keeps its bulge.
- **Align** (`AL`): pairs of source and destination points. One pair
  moves the selection; two pairs also turn it so that the line between
  the sources lies along the line between the destinations, and scale it
  to that length when you answer Yes.
- **Array** (`AR`): **Rectangular** copies in rows and columns at the
  distances you give; **Polar** round a center over a whole turn or the
  angle you give, the copies turned with it or not; **Path** along a
  line, arc, polyline or other curve, evenly from its start to its end,
  turned with the curve or not. An array of more than 100 000 entities
  is refused.
- **Draw Order** (`DR`): bring the selection to the front, send it to
  the back, or put it just above or under an entity you click; it keeps
  its own order.

Arcs, ellipses, splines, texts, block references, hatches, dimensions
and the entities MitCad only keeps from a DXF file move exactly; a
region and a viewport of a sheet are left as they are, with the reason
in the command line.

#### 2D drafting: modify commands

Type a modify command's name or alias in the command line, or click its
button in the Drafting tab's **Modify** group, on the Model tab or on a
sheet. They change what is drawn there, not the lines a view shows from the
3D model. Where it asks
for an object, click the object; where you click it matters: Trim takes
the piece you click, Extend and Lengthen move the end nearer the click,
and Fillet and Chamfer keep the sides you click. Press Enter to end a
command that repeats.

- **Offset** (`O`): type the distance (or `T` for Through), click the
  object, then click or type a point on the side to copy it to (or the
  point it passes through). A polyline's copy keeps its arcs and widths.
- **Trim** (`TR`) and **Extend** (`EX`): select the cutting or boundary
  edges, or press Enter for every object, then click each object to trim
  or extend.
- **Fillet** (`F`) and **Chamfer** (`CHA`): `R` sets the radius, `D` the
  two chamfer distances; click two objects. `P` rounds or cuts every
  corner of a polyline; a radius of 0 makes two lines meet at a sharp
  corner.
- **Break** (`BR`): click the object and give the second point (`F` to
  give the first point again); the stretch between is taken away.
  **Break at Point** splits an object in two at one point.
- **Join** (`J`): select lines, arcs and polylines that meet end to end;
  they become one line, one arc or one polyline.
- **Explode** (`X`): a polyline becomes its lines and arcs, a block
  reference the objects of its block.
- **Lengthen** (`LEN`): type the length to add (negative to shorten),
  `P` for a percent or `T` for the total length, then click each end to
  change.
- **Edit Spline** (`SPE`): select a spline, then choose what to change.
  **Fit data** (for a spline drawn through points) adds, deletes and
  moves its fit points, puts a corner at a point (**Kink**), sets the
  directions at its ends (**Tangents**) and how near it must pass its
  points (**Tolerance**); after each change the spline runs through its
  points again. **Purge** keeps the shape and drops the fit points.
  **Edit vertex** adds, deletes, moves and weights its control points
  and raises its order (**Elevate order**); adding a control point or
  raising the order keeps the shape. **Method** switches between fit
  points and control points without changing the shape. **Close** or
  **Open**, **Join** (lines, arcs, polylines and splines that meet its
  ends become part of it), **Reverse** and **Convert to polyline** (type
  how many segments each span gets) work on the whole spline, and
  **Undo** takes back its last change. Press Enter to end it. A selected
  spline drawn through points shows its fit points as grips: drag one and
  the spline runs through the new place.
- **Edit Polyline** (`PE`): click a polyline (a line or an arc becomes
  one when you answer Yes), or type `M` for Multiple and select several.
  Then choose options until you press Enter: `C` Close or `O` Open, `J`
  Join (lines, arcs and polylines meeting its ends; with Multiple, a
  fuzz distance closes gaps up to it, extending the ends or adding a
  segment as Jointype says), `W` Width of every segment, `F` Fit (arcs
  through the vertices), `S` Spline (a smooth curve the vertices pull
  on, with the drawing's spline type and segments: type `SPLINETYPE` and
  5 for a quadratic curve or 6 for a cubic one, the default, and
  `SPLINESEGS` and the points on each segment, 8 by default), `D` Decurve (the
  vertices back with straight segments), `L` Ltype gen (the line type's
  pattern runs on over the vertices), `R` Reverse, and `U` Undo for the
  last edit. `E` Edit vertex marks a vertex in the hover color: Enter or
  `N` goes to the next one, `P` to the previous; `I` inserts a vertex
  after it, `M` moves it, `W` gives the segment after it a start and an
  end width, `T` sets its tangent for Fit, `S` Straighten and `B` Break
  take the segments to the vertex you go to with Next and do it with
  `G`; `X` goes back.
- **Polyline grips**: select a polyline and click a grip: a vertex grip
  moves its vertex, the middle grip of a segment moves a straight
  segment or bends an arc through the point. With the grip hot, the
  command line offers Add Vertex and Remove Vertex on a vertex, Add
  Vertex and Convert to Arc or Convert to Line on a segment's middle.
  A fitted polyline shows the grips of the vertices it was fitted
  through, and is fitted again when you move one.

Each command is one step of Undo. The offset distance, the fillet radius
and the chamfer distances are kept with the drawing for the next time.

#### 2D drafting: texts, leaders and tables

Type `DT` (Text) for single-line texts: click or type the start point,
give the height and the rotation, then type a line and press Enter for
the next; Enter on an empty line ends it. Justify sets where the point
lies on the text (Center, Right, Middle, Align, Fit). Type `T` (Multiline
Text) and click two corners of the box its lines wrap in: a text field
opens on the drawing. Type the text, press Enter for a new line and
Ctrl+Enter (Cmd+Return on a Mac) to place it, or Esc to leave it.

`MLD` (Multileader) draws an arrow from a point to a landing with a text
typed in the same field; `LE` (Leader) draws an arrow through the points
you click, then an optional text. `TB` (Table) asks for the corner, the
number of columns and rows and then each cell's text. To change a text,
double-click it (in a table: the cell), or type `ED` (Edit Text) and
select it.

A **text style** gives texts their font, width, slant and, when you set
one, a fixed height. Type `ST` (Text Style) and a style's name (a new
name makes a new style), then choose Font, Height, Width factor or
Oblique angle to change it and Current to write new texts in it. A font
is one of your installed fonts, or a font file in the folders of
Preferences › Fonts. A text is picked and selected by the box its
letters are drawn in, in its style's font, width and slant. Drawings opened from DXF files show their
multileaders and tables too.

Before the corners of a multiline text, its options set how it is laid
out: **Height**; **Justify**, where the text's point lies on its box (Top
left to Bottom right); **Line spacing**, *At least* (taller letters make
their line taller) or *Exactly*, and the factor; **Rotation**;
**Style**; **Width**, the box's width instead of the opposite corner;
and **Columns**: *Static* columns (how many, the gutter between them and
their height, or *Auto height* to share the lines evenly) or *Dynamic*
ones (the gutter and each column's height: the text flows into a new
column when one is full). When you edit a multiline text, the field
shows it as it is drawn: its lists, indents, tab stops, fonts, bold and
italic letters, colors and fractions. What you type takes the look of
the letters where the cursor is.

Above the field stands a **formatting toolbar**. Select letters and set
their **Font**, **Letter Height** (a share of the text's height) or
**Letter Color**, or make them **Bold** (Ctrl+B), **Italic** (Ctrl+I) or
**Underline** (Ctrl+U; Cmd instead of Ctrl on a Mac), **Overline** or
**Strikethrough**; with nothing selected, a control sets what you type
next. To make a fraction, select `1/2` and click **Stack**: `/` puts one
part over the other with a bar, `#` makes a diagonal fraction and `^` a
tolerance such as `+0.1^-0.2`. Click **Stack** on a fraction to make it
plain letters again.

The next buttons change the paragraphs you select, or the one the cursor
is in: **Align Left**, **Align Center** and **Align Right**, **List** with
bullets, numbers or letters, and **Line Spacing**. In a list, Enter starts
the next item and Enter on an empty item ends the list. If you add an item
in the middle, select the list and choose **Numbers** again to number it
anew. **Symbol** inserts a sign such as °, ± or Ø.

Formatting can also be typed as codes, which stay as you
type them: `\P` a new paragraph, `{\fArial|b1;bold}` a font and bold,
`{\H2x;big}` twice the height, `\C1;` red, `\L…\l` underlined,
`\S1/2;` a fraction over a bar, `\S1#2;` a diagonal fraction,
`\S+0.1^-0.2;` a tolerance, `^I` a tab, `\N` the next column. A
paragraph's layout is `\px` and its settings in text heights: for a
numbered list, `\pxi-3,l3,t3;1.^IFirst` puts the number at the left and
the item 3 heights in, its next lines there too; `b` and `a` add space
before and after the paragraph, `t` sets tab stops (`c` centered, `r`
right, `d` on the decimal point).

To put a **background mask** behind a multiline text (it hides what lies
under the text, as a wipeout does), select the text and set
**Background Mask** in the Properties palette: *Background* fills it with
the drawing's background, a color name (`Red`, `Color 30`, `#ffcc00`)
with that color, *Off* removes it; **Mask Offset** sets how far it
reaches past the text (1 fits the text, 1.5 half a line height more).
The palette also sets the **Line Spacing Style** and **Factor** and the
**Columns** of a text that is already drawn.

A DXF file keeps these as the version you save in can: R2007 and later
keep columns as they are; R2000 and R2004 have no columns, so each column
is saved as a text of its own, and R2000 has no background masks; the
export's notes say how many. In R2007 to R2013 a text that fills more
than one column is saved as those versions keep it: the text holds its
first column and each further column is a linked text of its own. When
you open such a file, MitCad reads the linked texts back into the first
one, a column break before each, so it is one text in columns again. A
DWG file keeps them the same way, and an R2018 DWG file keeps a text in
columns as one text in columns too.

#### 2D drafting: hatches

Type `H` (Hatch) and click inside an area closed by lines, arcs,
circles, polylines, ellipses or splines: the area is hatched, and areas
closed inside it stay open as islands. Click more areas to add them to
the same hatch, then press Enter. **Select objects** hatches the area the
objects you select close instead. **Pattern** takes a pattern's name
(`ANSI31` to `ANSI38`, the ISO patterns `ISO02W100` to `ISO15W100`,
`NET`, `BRICK` and others), `SOLID` for a solid fill, `USER` for
parallel lines of a spacing you type (crossed with **Double**), or a
gradient's name; **Scale** and **Angle** size and turn the pattern;
**Islands** fills the islands' islands (normal), only the outer area
(outer) or everything (ignore). `GD` (Gradient) is the same command
starting with a gradient from blue to yellow.

A hatch is associative: when you stretch or move the lines around it,
it follows them. If you erase one of them, the hatch stays as it is and
no longer follows. Hatches in DXF files open with their boundaries,
patterns and gradients. Zoomed out so far that a pattern's lines run
together, a hatch shows as a solid area; zoom in to see its lines.

Your own patterns go in a pattern file `drafting-patterns.pat` in MitCad's
settings folder, beside the alias file, in the usual `.pat` form: a line
`*NAME, description` and then the pattern's lines, `angle, x, y, dx, dy`
and their dashes, in millimeters. MitCad reads it when a drawing opens;
**Pattern** then takes your patterns by name, before MitCad's own of the
same name. A line of the file that cannot be read is said in the status
bar and left out.

#### 2D drafting: blocks

A **block** is a named group of entities, kept once in the drawing, with
a base point; a **block reference** shows it anywhere, scaled, turned or
as a rectangular array. However many references there are, the drawing
keeps the block once, and a change of the block shows in all of them.
Type the commands in the command line:

- **Block** (`B`): a name, the base point, then the entities: select
  them, or type `window` and give two corners, and press Enter. Then choose what becomes
  of them: **Convert** (a reference of the new block where they were),
  **Keep** or **Delete**.
- **Attribute Definition** (`ATT`): a value a block's references fill
  in, such as a door's number: its tag, the prompt it is asked with, its
  default value, where it starts and its height. **Invisible** keeps the
  value without drawing it; **Constant** gives every reference the same
  value. Put attribute definitions into a block with its other entities.
- **Insert** (`I`): the block's name, the insertion point, the scale and
  the rotation (Enter takes 1 and 0), then each attribute's value (Enter
  takes the default). **Insert Array** (`minsert`) also asks for the
  columns, the rows and their spacings. The name is found in any case
  and with spaces around it. Instead of a name you can type a `.dxf`,
  `.dwg` or `.mitcad` file (a path from the design's folder): Insert then
  asks the design's drawing, when more than one of its drawings has
  blocks, and the block's name in the file. The block is copied into
  your drawing with the blocks it holds and the layers, line types and
  styles they use (those your drawing has of a name stay yours), and the
  file is not changed or linked. A block whose name your drawing has
  already is your drawing's own: the command line says so.
- **Insert** in the Drafting tab's Blocks group opens **Insert Block**:
  your drawing's blocks with their descriptions and a filter field above
  them. Double-click one, or choose it and click **Insert**, and the
  command line asks where to place it. **From File…** lists the blocks
  of a `.dxf`, `.dwg` or `.mitcad` file instead (a design's under each
  of its drawings), the file dialog starting in the design's project
  folder. Esc or **Cancel** closes it without changing anything.
- **Edit Attributes** (`ATE`): click a reference, then type each new
  value (Enter keeps it).
- **Explode** (`X`): the references selected become their block's
  entities where they were, in their place in the draw order, looking
  the same: what the block draws on
  layer 0 or by block takes the reference's layer and properties, and the
  attribute values become texts.
- **Edit Block** (`BE`): click a reference to edit its block where that
  reference shows it, or type `name` and a block's name to edit it at its
  own place. The block's entities can then be changed with every command,
  and what you draw meanwhile belongs to the block; the rest of the
  drawing is faded, on a sheet also the model space its views show.
  The sheet's own lines and texts fade too.
  **Close Block** (`BC`) saves the changes into the
  block, and every reference shows them, or discards them.

**Symbols.** A *symbol* is a block kept in a library, found by its name,
its group and its search words (refer to
[Symbol Library](libraries.md#symbol-library)). They work on the Model tab
and on a sheet.

- **Add Symbol** (in the menu of the Drafting tab's Blocks group and of
  the Drawing tab's Create group) opens the libraries in a card. Click a
  symbol and it follows the pointer; click, or type a point, to place it.
  **Space** or a typed angle turns the next ones. A symbol with attributes
  asks their values after each point, as Insert does. Enter or Esc ends,
  on a sheet a right-click too; the symbols placed so far stay.
- On a sheet, a symbol's point snaps to the ends, the middles of straight
  edges and the centers of what the views show, and to the grid while
  **Snap to Grid** is on. Hold Shift or Alt to place it freely.
- Click a placed symbol on a sheet to select it: drag it to move it, change
  it in the panel's **Properties**, or press Delete (refer to
  *2D drafting: selecting and grips*).
- **SY** on the command line opens the quick search at the pointer: type a
  word of the symbol, press Enter and place it.
- **Export as Symbol…** in the right-click menu of the selected entities
  saves them as a symbol. On a sheet it takes what you drew there, not the
  edges of a view.
- **Update from Library** in the right-click menu of a placed symbol gives
  it the form that its library has now, and every other one of it in the
  drawing, in one step of Undo.

A **True Size** symbol is drawn at its real size, so it follows the scale
of the view that shows it. Placed on a sheet beside a view, it is drawn at
the scale of that view, and the command line says so. A **Paper Size**
symbol is the same size on paper at every scale; MitCad's own symbols are
Paper Size.

A block can hold references of other blocks, but not of itself. A
block's entities that are **ByBlock** take the reference's color, line
type and line weight, and those on layer 0 the reference's layer; a
reference on a locked layer is drawn faded. Snaps find the ends,
middles, centers and intersections of the entities a reference shows.

**Write Block** (`W`) writes a block, some objects or the whole model
space as a DXF drawing of its own, to use in other drawings. Type `W`, or
choose **Write Block…** in the DRAWING tab's Export group, then choose
the source:

- **Block**: a block by its name; its base point becomes the new
  drawing's origin.
- **Objects** (the default): the base point that becomes the origin,
  then the objects (those you selected before are taken), then what
  becomes of them: **Retain** them as they are (the default), **Convert
  to block** (they become a block named after the file, a reference of
  it where they were) or **Delete from drawing**.
- **Entire drawing**: the model space as it is; the sheets stay behind.

Then type the file's name (relative to the design's folder; `.dxf` is
added) or, from the DRAWING tab, choose it in the save dialog; a file
that is there is replaced only after you say Yes. Last, the DXF version:
the drawing's own, or R2000 to R2018. The file takes only the layers,
line types, styles and blocks (nested ones too) its objects use, so it
stays small; an external reference keeps a path relative to the new
file where it can. Write Block writes DXF files only.

#### 2D drafting: measure, list and the clipboard

Type `DI` (Distance) and click or type two points to see the distance
between them, its angle and how far apart they are in x and y. `MEA`
(Measure) measures one thing after another until you press Enter or Esc:
a distance, the radius of an arc or a circle (`R`), an angle (`AN`)
between two lines, of an arc, or from a vertex and two points, and an
area (`AR`) from corners you click or of a circle, a polyline, a spline
or a hatch you pick (`O`). `AA` (Area) measures an area alone. `LI`
(List) shows what you select: each entity's kind, layer, color, line
type and its sizes. The values show over the command line in the
drawing's units and formats; right-click one to copy it. Measuring
changes nothing in the drawing.

`CopyClip` copies the entities you select, `CopyBase` first asks for
the point to hold them by. `PasteClip` asks where that point goes and
pastes them there, in this drawing, another drawing or a drawing of
another design. The layers, line types, styles and blocks they use come
with them; where the drawing already has one of the same name, its own
is used. A drawing in other units gets the entities at their true size.

#### 2D drafting: annotation scaling

Annotative text, dimensions, leaders, hatches and block references print
at the same size on the paper in every viewport. Such an object keeps one
version for each annotation scale it has (1:50, 1:5, …): a viewport shows
the version of its own scale, and the Model tab the version of the
current annotation scale. An object without the viewport's scale shows
its first one. A dimension that is not annotative is drawn at its style's
overall scale.

Type the commands in the command line, each by its full name:

- `cannoscale` (Annotation Scale) sets the current annotation scale, a
  scale of the drawing's scale list (also during another command).
  New objects of an annotative style or block get it.
- `objectscale` (Object Scale) adds scales to the selected objects or
  deletes scales from them; `aiobjectscaleadd` and
  `aiobjectscaleremove` add or delete the current scale.
- `annoreset` (Reset Annotation Positions) moves every version of the
  selected objects back to the place of their first one.
- `scalelistedit` (Scale List) adds scales (type `1:25` or
  `3/8" = 1'-0"`), deletes them or resets the list to the standard
  metric or imperial one.

A DXF file's annotative objects open with their scales. Moved, turned,
scaled, mirrored or copied, each scale's own place and size go with them
into the DXF file you save. What an object you erase carried in the file
(its scales' data and other programs' data attached to it) is not saved
with the drawing's DXF; undo the erase and it is saved again.

#### 2D drafting: user coordinate systems

A user coordinate system (UCS) moves and turns the coordinates you type,
so that you can draw along a wall at an angle as if it were horizontal.
The model space, each sheet's paper space and each model space viewport
have their own UCS; at first it is the world's. Points typed as `x,y`,
`@dx,dy` and `d<angle` are read in the current UCS, and so are ortho,
polar tracking and the grid; put `*` before a point (`*10,5`) to type it
in the world's coordinates. The pointer's coordinates at the lower left
show the UCS's.

Type `UCS` in the command line:

- Click or type a point for the new origin, then a point on the new x
  axis, or press Enter to keep the axes as they were.
- **Entity** lines the UCS up with an entity you click: a line along it
  from its nearer end, an arc or a circle from its center, a polyline
  along its first segment, a text or block reference by its insertion
  point and rotation.
- **View** keeps the origin and lines the axes up with the view.
- **World** (Enter) goes back to the world's coordinates; **Previous**
  goes back to the UCS before.
- **Rotate** turns the axes about the origin by an angle.
- **Named** saves the current UCS under a name, restores one or deletes
  one. Named UCSs are saved with the drawing and read from DXF files.

The **UCS icon** shows the axes at the UCS's origin, or in the lower left
corner when the origin is out of view; a small square where the axes meet
means the world's coordinates. `UCSICON` turns it on or off and puts it
at the origin or in the corner. On a sheet the icon shows only while the
paper space's UCS is not the world's.

#### 2D drafting: shape fonts

Texts of a drafting drawing are drawn with the shape fonts its text
styles name (`.shx` files, and their `.shp` sources), as wide and as
high as each font makes them. MitCad does not come with other makers'
fonts: put the fonts your drawings use in the `fonts` folder of MitCad's
settings folder. Asian texts take the style's big font.

A font that is not there is drawn with another one, the first of these:

1. the one your font map names: a file `drafting-fonts.txt` in the
   settings folder, a line `missing.shx;replacement.shx` each;
2. a font of the same family that is there (`romans.shx` for
   `simplex.shx` and the other way round, `isocp.shx` for `isoct.shx`);
3. `simplex.shx` when it is there, else MitCad's own font, MitCad
   Lines.

A big font that is not there, and its Asian characters, are not drawn.
When a drawing opens, one warning says how many of its fonts were
substituted or not found; its row in the message history (View ›
Message History) opens Font Substitutions, which lists each font with
what it is drawn with and why.

Complex line types draw their shapes and texts along the line, in each
gap or dash the line type puts them: a shape from the shape file the
line type names (put it in the `fonts` folder too; a shape file that is
not there draws no shapes), a text in its text style's font. They turn
with the line, or stay at their own angle where the line type says so,
and grow with the line type scales as the dashes do.

#### 2D drafting: dimensions

These are the Model tab's dimensions, on its Drafting tab under
**Dimensions**. To dimension a part in a sheet's view, use **Dimension** on
the sheet's Drawing or Drafting tab, which gives the part's true size;
typed on a sheet, the commands below measure the paper.

Type `DLI` (Linear) and click two points, then where the dimension line
goes: placed above or below the points it measures horizontally, beside
them vertically. Or click the line itself: a click on a line, an arc or
a side of a box or polyline away from its ends (and from any other snap
point) takes it and dimensions its ends, and the dimension follows the
pointer at once to where you place it. The line under the pointer is
highlighted before you click, so you see that the click takes it; hold
Shift to click a plain point there instead. Pressing Enter (or
**Object**) instead of the first point picks a line or an arc too. **Horizontal**, **Vertical** and
**Rotated** fix the direction; **Text** gives your own text (`<>` stands
for the value). The other dimensions work the same way:

- `DAL` (Aligned): along the two points.
- `DAN` (Angular): two lines, an arc, or a circle and a second point;
  Enter to click a vertex and two points. Where you place the arc
  chooses which angle is measured.
- `DRA` (Radius) and `DDI` (Diameter): click an arc, a circle or an arc
  segment of a polyline, then where the text goes.
- `DOR` (Ordinate): click a feature, then the leader's end; it measures
  x or y from the origin, whichever way you drew the leader.
- `DBA` (Baseline) and `DCO` (Continue): click a linear, aligned or
  ordinate dimension, then each next point; Baseline measures each from
  the first one's start, a step further out, Continue chains them on one
  line.
- `DAR` (Arc Length): click an arc or an arc segment of a polyline,
  then where the dimension goes.

Dimensions are drawn in the current dimension style: `D` (Dimension
Style) makes another style current by its name, or saves the current
one under a new name with **Save**. `DOV` (Dimension Override) changes
one variable of the dimensions you select, for example `DIMDEC` (the
decimals), `DIMTXT` (the text height) or `DIMSCALE` (the size of
everything); **Clear** takes their own changes off again.

A dimension follows what you dimensioned: move or stretch the line, or
drag its end, and the dimension measures it again. Points snapped to an
end, a middle, a center or a vertex tie the dimension to it. A selected
dimension has grips on its points, its dimension line and its text: drag
the text to place it yourself.

Dimensions are drawn the way a sheet's dimensions are, so that a
dimension in a drawing at DIMSCALE 1 looks the same as one on a sheet's
1:1 view; at DIMSCALE 50, as one on a 1:50 view. Dimensions in DXF
files open with the lines and the text their file drew; once you change
one, MitCad draws it again.

To change the current dimension style itself, type `D`, then
**Variable** and a variable's name, for example `DIMTXT`, and its value
(the style's own is shown as the default). Every dimension in the
style is drawn again with it, except those you gave their own value of
that variable with `DOV`. Tolerances work the same way: `DIMTOL` 1 with
`DIMTP` and `DIMTM` (the deviation above and below) writes `40 ±0.1`
when both are equal and the two stacked after the value when they are
not; `DIMLIM` 1 writes the largest and smallest size stacked instead of
the value; `DIMTDEC` gives the deviations' decimals. The style keeps its
new values when the drawing is saved or written as DXF.

#### 2D drafting: DXF files with their layouts

A DXF file opened in MitCad brings its layouts too: each layout becomes
a sheet of the drawing, with the same name and in the same order, and
holds what the layout holds. Each viewport of a layout that looks
straight down at the model space becomes a model space viewport of the
sheet, showing the same part of the drawing at the same scale. A
viewport turned by 90, 180 or 270 degrees becomes a view turned the same
way. One turned by another angle or looking at the model from the side
stays on the sheet as the file had it.

To write a drawing back as DXF for editing in another program, open the
drawing and choose **DXF with Model and Layouts…** in the DRAWING tab's
Export group (or the drawing bar's **Export…**). The file has the
drawing's model space and each sheet as a layout with its viewports.
What MitCad read from a DXF file and does not change goes back as it
was: the file's layers, styles and other tables, other programs' data,
and the objects MitCad does not use. **DXF…** writes the sheets as they
are drawn instead, as before.

**DWG with Model and Layouts…** beside it writes the same as a `.dwg` file,
in the drawing's own version. **DWG…** writes the sheet as it is drawn.

The save dialog's file types are the DXF versions the file can be
written in, from **DXF R2018** to **DXF R2000**; the drawing's own
version comes first and is chosen. Choose an older one for a program
that reads only older files. What that version cannot hold is written
the way it can or left out: an older file has no multileaders (before
R2007), so each is written as a leader with its arrowhead and hook line
and the text or block it points from, linked to it; it has no tables
(before R2004), so these are left out; before R2004 a true color becomes
the nearest indexed color and a gradient a solid fill, and before R2010
transparency is left out. A `.dwg` of R2000 or R2004 writes multileaders
the same way; a `.dwg` of R2007 holds multileaders and tables, and one of
another version leaves its tables, and from R2010 on its multileaders,
out. Regions are in a `.dwg` of every version. The status line says how many items were left out or
written otherwise. The drawing itself keeps its own version.
On the command line, `mitcad-cli convert design.mitcad plan.dxf
--version r2000` writes the same.

#### 2D drafting: DWG drawings

File › Open of a `.dwg` drawing opens its 2D content as a drawing, as a
DXF file opens. A drawing with only 2D content opens as a new design
with that drawing; one with 3D and 2D content opens as the 3D import
([DWG import](import-and-export.md#dwg-import)) with the drawing beside it, in the Browser's
Drawings; one with only 3D content opens as before. The import's
warnings say what was drawn otherwise. Its multileaders, arc length
dimensions and their styles, tables and table styles become MitCad's
own; its fields (texts and table cells that show a value, from the 2004
format on) show the text the file stored for them: MitCad does not
evaluate fields, and writes them back with that text.

An agent or a script can bring a `.dwg` drawing's 2D content into a
drawing of the design (the model command `drafting_import_dwg`), the way
a DXF file opens: its model space, each layout as a sheet with its
paper and viewports, its blocks, layers, line types and styles. A
viewport that looks at the model from the side becomes a view of the
design's 3D bodies seen the same way. What the drawing cannot show as
2D is counted in the answer: 3D items are left to the 3D import, items
raised off the drawing's plane are drawn flat, and items of other
programs' kinds are shown by the graphics the file stores for them (their
lines, circles and arcs) and cannot be edited. An item of such a kind
that stores no graphics is drawn by nothing; the notes name its kind.

A drawing's named views and viewport configurations (the model space
split into several viewports, and configurations saved by name) are
kept as the file has them and written back when the drawing is exported
as DWG or DXF, in every version.

#### 2D drafting: plotting

A sheet with drafting prints and exports its viewports as the drawing
shows them: each viewport at its scale, with its line types, line
weights, hatches and texts, annotative objects at the viewport's
annotation scale, and without the layers it freezes or that are set not
to plot. **Export Drawing** to PDF or SVG and **File › Print…** use the
sheet's plot settings:

- a plot style table: `monochrome.ctb` prints every color black,
  `grayscale.ctb` in grays; a drawing can carry its own `.ctb` (by
  color) or `.stb` (named styles) tables, loaded from files;
- line weights printed or not, and scaled with a fitted sheet or not;
- the paper, the sheet turned on it by quarter turns, and fitted to it
  or printed at 1:1.

A gradient hatch prints as the drawing shows it, its colors blending
over its area in PDF and SVG; the plot style table changes its colors as
it does a solid fill's, so `monochrome.ctb` prints it solid black.

A DXF file's page setups come with it, and a sheet can take one by
name. The drawing keeps the settings.

**Setting them in the sheet's panel.** With nothing selected on a
sheet, its panel shows the plot settings below Template:

- **Page Setup** (when the DXF file had page setups): take one of the
  file's page setups by its name.
- **Plot Style Table**: *None*, the drawing's own tables,
  `monochrome.ctb` and `grayscale.ctb`; *Load…* reads a `.ctb` or
  `.stb` file into the drawing and plots the sheet with it; *Edit…*
  opens the tables for editing (below).
- **Plot with Plot Styles**, **Plot Line Weights** and **Scale Line
  Weights** switch the table, the line weights and their scaling with a
  fitted sheet on or off.
- **Display Plot Styles** shows the sheet on the screen as it plots:
  with `monochrome.ctb`, every line black.

Each change is one step that Undo takes back.

**Named plot styles.** A drawing plots either by color (a
color-dependent `.ctb` table gives each color its pen) or by named
plot styles (a named `.stb` table's styles, such as *Normal* or
*Thick*, given to layers and objects). A new drawing plots by color;
a DXF file keeps its own mode. Type `convertpstyles` (Convert Plot
Styles) on the command line to convert the drawing: from colors, choose
the color-dependent table whose colors become named styles (each layer
and each object of a color of its own gets the style of its color, and
the sheets plot with the named table made of it); back to colors,
answer Yes, and the style names are dropped. In a drawing of named
plot styles the layer list has a **Plot Style** column, the selected
layer's **Plot Style** below the list chooses its style, and the
sheet's panel has **Current Plot Style**, the style new objects take
(ByLayer by default).

**Editing plot style tables.** Choose *Edit…* at the end of a sheet's
**Plot Style Table** choices, or **Plot Style Tables…** in the toolbar's
**Sheet** group. Choose the table at the top, or make one with **New
Table…**: a color-dependent one (`.ctb`) or a named one (`.stb`). The
table's plot styles are listed on the left, by color or by name, and the
chosen style's settings are on the right:

- **Color**, **Dither**, **Convert to grayscale** and **Screening** (how
  much ink the color gets, 100 % full)
- **Line type**, **Line weight**, **Line end style**, **Line join style**
  and **Fill style**, each of which can stay the object's own
- **Pen** and **Virtual pen** for a pen plotter, and a **Description**

**Add Style…**, **Rename…** and **Delete Style** change a named table's
styles; its *Normal* style stays. A color-dependent table always has one
style for each of the 255 colors. When you change `monochrome.ctb` or
`grayscale.ctb`, the drawing keeps its own changed copy. A new table is
used by a sheet once you choose it as the sheet's **Plot Style Table**.

Each change is kept at once and is one step for Undo after you close the
window. **Save As…** writes the table as a file that other drawings and
programs read.

#### 2D drafting from the command line and agents

`mitcad-cli convert drawing.dxf drawing.mitcad` makes a design of a DXF
file without the user interface: one drawing whose model space holds the
file's 2D content, as opening the file in MitCad does. `--name` names the
drawing (its file's name by default). It prints the drawing's unit and
how many entities of each type were read and not read; the file's
problems go to standard error. `--json` prints the same in JSON.

`mitcad-cli run script.json --open drawing.mitcad` then draws on it and
checks it: a script's `drafting_command_line` steps type on the drawing's
command line as you do (`line`, `10,20`, `@40,0`, Enter), and a
`drafting_query` expectation checks what a window holds
([reference/drafting.md](../../core/model-api/src/reference/drafting.md), "2D drafting").

An AI assistant connected to MitCad ([Connect an AI
assistant](connect-an-ai-assistant.md#connect-an-ai-assistant)) draws the same way, one command
line entry at a time, and reads a drawing back a page of entities at a
time; its guide is `drafting-2d`.

`mitcad-cli convert drawing.mitcad drawing.dxf` writes the design's
drawing as a DXF file, as Export does: its model space, and each sheet
as a layout with its viewports. `--drawing` names the drawing when the
design has several; `--block` writes one of its blocks as a drawing of
its own; `--version r2000` (to `r2018`) writes that DXF version, as the
save dialog's file types do.

`mitcad-cli plot drawing.mitcad drawing.pdf` plots the drawing's sheets
to PDF (or SVG) as Export Drawing does: each viewport at its scale, with
the sheets' plot style tables and line weights. `--sheet 2` plots one
sheet; `--style-table monochrome.ctb` (or a `.ctb` or `.stb` file),
`--paper A4 --portrait`, `--fit` and `--no-lineweights` change the plot
settings for this plot only. A DXF file plots the same way, `mitcad-cli
plot drawing.dxf drawing.pdf` or `mitcad-cli convert drawing.dxf
drawing.pdf`: a file drawn only in its model space is shown whole on its
sheet.

#### 2D drafting: a layout's paper size

A DXF file's layout opens as a sheet of the layout's paper size: an A1
layout as an A1 sheet, a layout turned on its paper as a portrait sheet,
an inch drawing's layouts as ANSI sizes. A size that is no standard one
becomes a sheet of its own size. A layout that names no paper takes the
size of its limits, and one that gives neither opens on the default
sheet. The layout's margins and the rest of its page setup stay with
the drawing, for plotting.

When the drawing is written back as DXF, each sheet's layout has the
sheet's size as its paper. A layout that came from the file keeps its
own page setup as it was, unless the sheet's size was changed in
MitCad: then its paper size changes, and its printer, margins and
rotation stay.

#### 2D drafting: empty layouts

A DXF file's layout opens as a sheet also when nothing is drawn on it,
with its name, paper size and place in the order of the file's layouts.
Plotted from the command line (`mitcad-cli plot drawing.dxf
drawing.pdf`), each such sheet shows the whole model space. Written
back as DXF, the drawing has the file's layouts and no others, in their
order; a sheet added in MitCad comes in its place among them.

#### 2D drafting: deleted and moved sheets in DXF

A drawing written back as DXF has the layouts of its sheets as they are
in MitCad. A sheet deleted is gone from the file: its layout, with what
was drawn on it, is not written, and the file opened again has no such
sheet. When the deleted sheet was the file's first layout, the first
sheet left takes its place in the file. Sheets moved are written in
their new order, and another program shows the layout tabs in that
order. What else a layout of the file has (its page setup, its
viewports) stays as it was.

#### 2D drafting: constraints

Constraints are optional in a drawing, as in a sketch: put them only
where you want lines to stay joined, level or a given size. Type `GCON`
(Geometric Constraint), choose the kind (Coincident, Collinear,
Concentric, Fix, Parallel, Perpendicular, Horizontal, Vertical, Tangent,
Symmetric, Equal) and click the objects; where a point is asked, click
near the end, middle or center you mean. The line moves to meet the
constraint, and the command line says how many degrees of freedom its
group has left. A constraint that cannot hold with the others, or that
they already hold, is refused and the click is asked again.

Type `DCON` (Dimensional Constraint) for a size: Aligned, Horizontal or
Vertical between two points (or Object for a line), Angular between two
lines, Radius or Diameter of a circle or an arc. Press Enter to keep the
size as drawn, or type a value or an expression of the design's
parameters, such as `width/2`; it is named `d1`, `ang1`, `rad1` or
`dia1`, and other dimensional constraints can use that name. When the
parameter changes, the drawing follows. An expression can also read a
table of the design, such as `INDEX(Sizes.Width; 1)`; the drawing then
follows when you change the table. MitCad does not delete a
parameter that a dimensional constraint uses, and says which drawing it
is. Convert (in `DCON`) turns associative dimensions into dimensional
constraints.

When you move, stretch or grip-edit a constrained line, the objects
joined to it follow, and a fixed one stays where it is. Erasing an object
takes its constraints along, and the command line says how many went.
`DELCON` (Delete Constraints) frees the objects you select. Constraints
are saved with the drawing. A DXF export writes them in a form of
MitCad's own: other programs ignore them, and MitCad reads them back
when you open the file. If another program erased or changed an object a
constraint holds, MitCad leaves that constraint out, and the import's
message says how many were left out.

A DXF or DWG file may have constraints and parameters of its own. When
you open a DWG drawing saved in the 2010 format, MitCad reads the
constraints of its model and layouts as its own where it has them: on
lines, arcs, circles and polyline segments (a constraint on a segment
holds that segment, and its ends are the polyline's vertices), the
geometric constraints and the horizontal, vertical, radius and diameter
dimensional constraints, with the file's names and expressions (an
expression MitCad cannot read becomes its value). The import's message
says how many it read. The other constraints (those in blocks, on a
polyline segment's middle or an arc segment's center, kinds MitCad does
not have, and all of a DXF file's) MitCad keeps as they are and writes back
unchanged when you export the drawing to DXF; the import's message says
how many there are. Once you move, resize or erase a line, arc, circle
or polyline segment such kept constraints hold, or move a block
reference they hold or change its block, the export leaves them out with
the dimensions that showed them, so that the file never carries
constraints that no longer match, and its message says so.

The drawing shows its constraints as a sketch does: a small symbol beside
each object a geometric constraint holds, and each dimensional constraint
as a dimension with its name and value, such as `d1=80`. Fully
constrained objects take the sketch's fully constrained color; when an
edit or a parameter change leaves constraints that no longer hold, they
turn red and the status line says so. Click a symbol or a value to pick
its constraint and press Delete to delete it; double-click a value to
type a new value or expression. These marks keep their size as you zoom
and are not printed. `CBAR` (Constraint Bar) hides or shows the symbols,
`DCDISPLAY` (Dynamic Constraint Display) the values. A dimensional
constraint made annotational (by Convert, or its form) is drawn with its
dimension style and is printed with the sheet.

#### 2D drafting: Sketch Mode

If you know the Design workspace's sketch tools, you can draw on the
Model tab with them: click **Sketch Mode** (Drafting tab › Draw). The
Sketch Mode tab takes the Drafting tab's place, with Line, Rectangle,
Circle, Arc and Dimension, Trim and Offset, and the constraints
(Coincident, Horizontal, Vertical, Tangent, Equal, Parallel,
Perpendicular, and more in the group's menu). Each tool asks for its
clicks on the command line with the drafting snaps, as the Drafting
tab's commands do; press Esc to stop one. **Finish Sketch** brings the
Drafting tab back; so does going to a sheet.

**Dimension** works as in a sketch: click a line for its length, a
circle for its diameter, an arc for its radius, or a line and then a
second line for the angle between them (*Points* measures between two
points); click where the dimension goes, then type the value or an
expression such as `2*6`, or press Enter to keep the size as drawn. The
geometry changes to match, and the dimension is drawn with the current
dimension style. Unlike `DCON`'s values, which are only shown on the
screen, a Sketch Mode dimension is printed: Plot to Sheet and Model
Space View show it once in each view, with its true value at the view's
scale (a 40 mm line at 1:2 is 20 mm long on the paper and still says
40). Double-click its label to type a new value; the views follow.

What you draw in Sketch Mode is the drawing's own lines, arcs and
circles: no separate sketch is made, the Drafting tab's commands move
and change them (the constraints keep them joined), and Sketch Mode
opened again edits the same ones. Undo, Redo and saving work as for any
drafting command.

#### 2D drafting: sketch curves in a drawing and back

To use a sketch's curves in a drawing, select them in the sketch and
press **Copy** (Ctrl+C). Then open the drawing and type `PasteClip` on
its command line: it asks where the copy's base point goes, as for
entities copied in a drawing. Lines, circles, arcs, ellipses and splines
come as the entities of their shape, at their true size in the
drawing's units. Construction geometry and center lines go on a layer
named `construction`, the rest on layer `0`; a sketch's texts come as
their outlines.

The other way, copy entities in a drawing with `CopyClip` or `CopyBase`,
open a sketch and press **Paste** (Ctrl+V): the copy follows the pointer
by its base point until you click where it goes or type its X and Y.
Lines, arcs, circles, polylines, ellipses, splines, points and texts come
into the sketch, block references as the geometry they show. Hatches,
dimensions, leaders and construction lines without an end have no place
in a sketch: they are left out, and the paste tells you how many.

A sketch's construction geometry and center lines remember what they
are: copied into a drawing and from there back into a sketch, they come
back as construction geometry and center lines, and the preview shows
them so before you click. Only geometry that came from a sketch does
this; lines you draw in the drawing on a layer you named `construction`
come into a sketch as ordinary profile geometry.

What you paste is plain geometry, as from a DXF file: add the
constraints and dimensions it needs in the sketch, or in the drawing.
Each paste is one step of Undo. The clipboard holds whichever you copied
last, a sketch's curves or a drawing's entities.

#### 2D drafting: external references and dynamic blocks

An external reference shows another drawing file (`.dxf` or `.dwg`) in
this drawing, as a block whose content comes from that file. Agents and
scripts attach one with `drafting_attach_xref`; the reference's name is
the file's name. MitCad stores the file's path relative to the design's
folder when it can, so a project folder can move as a whole.

The other drawing's layers, line types and styles come along with the
reference's name in front of them, for example `site|Walls`, so they
never mix with this drawing's own. Its lengths are scaled to this
drawing's unit.

- **Reload** (`drafting_reload_xref`) reads the file again after it has
  changed.
- **Bind** (`drafting_bind_xref`) makes the reference an ordinary block
  of this drawing. Bind keeps its entries apart as `site$0$Walls`;
  Insert merges them into this drawing's entries of the same names.
- **Detach** (`drafting_detach_xref`) removes the reference, its
  placements and the layers and styles that only it used.

A DXF file MitCad writes keeps each reference's path but not its
content; the other program loads it from the file, as such files do.

On the command line, type `XATTACH` (or `XA`), the file's path (relative
to the design's folder), then the reference type, insertion point, scale
and rotation, as for Insert. `XREF` (or `XR`) offers Attach, Reload, Bind
and Detach. A design that is not saved yet takes only full paths.

A drawing opened from a DWG or DXF file keeps its dynamic blocks as the
file has them. `drafting_dynamic_blocks` lists their parameters, actions
and visibility states, and which state each placed block shows. To show
another state, type `visibility_state`, click the block, and choose the
state. The block keeps its other dynamic values (a stretched length, a
flip); see the next section for setting those.

#### 2D drafting: plotting to a printer

Type `plot` (or `print`) on a drawing's command line to print its sheets
on a printer. It asks *Sheets to plot*: press Enter for the sheet you
are on (Current), or type `a` for All, every sheet of the drawing; on
the Model tab it plots All, the model space through the sheets'
viewports. Your system's print dialog then opens, where you choose the
printer, the number of copies and the pages; it starts on the first
sheet's paper. Each sheet prints as its page setup plots it (see
"2D drafting: plotting" above): its plot style table, line weights,
paper and turns. A sheet set to fit its paper is fitted inside the area
the printer can print, so its edges are not cut off; a sheet at 1:1
prints at its true size. **File › Print…** prints a drawing's sheets the
same way. The status bar says how many pages were printed, and what the
plot could not do, such as a plot style table the drawing does not have.
Press Esc at the question to plot nothing.

#### 2D drafting: purge, audit and overkill

`PU` (Purge) removes what nothing in the drawing uses. Press Enter for
All, or pick one kind: layers, line types, text, dimension, multiline,
multileader or table styles, blocks, or empty groups; then type the
names to purge (`Old*`, several separated by commas) or press Enter for
every name. A block used only by another unused block goes as well, and
so do the layers and styles only its contents used. Layer 0,
`Defpoints`, `Continuous`, the `Standard` styles, the current layer and
styles, external references and the layers a sheet's view freezes are
never purged. Zero-Length Geometry and Empty Texts erase lines and
circles of no size and texts with nothing in them, only when you pick
them.

`AUDIT` checks the whole drawing for what is wrong: objects on a layer
or with a line type, style or block that no longer exists, invalid
geometry, blocks that hold themselves, constraints on objects that are
gone. Press Enter to only see what it finds, or answer Yes to fix it:
objects move to layer 0, take the current style or their layer's line
type, and what cannot be drawn is erased.

`OVERKILL` removes duplicates among the objects you select: the same
object drawn twice (a line drawn the other way round too) keeps only its
first copy, a line lying on another is erased, and overlapping lines or
arcs on one circle become one. Before pressing Enter you can set the
Tolerance, properties to ignore (color, layer, line type and others),
whether overlapping objects are combined, and whether lines meeting end
to end are joined. Objects a hatch, a dimension or a constraint depends
on are never changed. Each of the three shows what it did over the
command line and is undone in one step.

**Recover** reads a damaged DXF or DWG file, one that File › Open
cannot open, as far as it can be read. When File › Open refuses a `.dxf`
or `.dwg` file, MitCad says why and offers **Recover**; you can also type
`recover` on a drawing's command line and give the file's path (a path
relative to the design's folder works). In a DXF file, lines that are no
data are skipped, a section, table or block definition that breaks off
is closed where it breaks, the entry the end of the file cuts short is
left out, and a missing header, tables section or end of the file is
made. In a DWG file, a page whose checksum fails or whose data ends
early is read as far as it decodes, the parts of the object map that do
not decode are skipped (the objects they lost are found again where
their data is whole), and a file cut short is read up to its end. Audit
then runs and fixes what it finds. The file opens as a new design, as
File › Open makes one; the damaged file is never written over, and
saving the recovered design is yours to do. The status line says what
was recovered: the entities read, each kind of repair with its count and
what Audit fixed. A file in which nothing of a drawing can be found is
refused with the reason. With `mitcad-cli convert <file.dxf|file.dwg>
<out.mitcad> --recover` the same is done without a window.

Autosave keeps a drawing's 2D drafting with the rest of the design: after
MitCad stopped, the recovered design opens with its drawings' entities,
the objects kept from their files and their constraints, including the
changes made since the last save.

#### 2D drafting: dynamic block values

A dynamic block from a DWG or DXF file can be changed per placement:
a door made wider, its hinge flipped, a size chosen from its table.
Type `dynamic_value`, click the placed block, pick the value to change
by the name the block gives it (*Door Size*, *Hinge*), then give the new
value: one of the block's listed sizes (the current one is offered), any
distance when the block has no list, or one of a flip's, a table's or a
visibility parameter's options. A two-way size asks for its width, then
its height. The placed block is redrawn at once, its other values stay
as they were, and one undo takes the change back.

The placed block's own grips do the same with the mouse. Click the
placed block: besides its insertion point it shows a grip for each
value you can change. Two small arrows change a size: press them and
click where the size should end; the size snaps to the nearest one the
block lists. One arrow flips the block at once. A triangle offers the
block's table rows or visibility states on the command line; pick one.
Each change is one undo step.

MitCad redraws what the block's moves, stretches (whatever the shape
of the stretch frame), flips and scales do. A value the block's own
constraints work out is solved by MitCad's constraint solver. A value
the block does not list, a value its constraints cannot reach, and a
value whose changes MitCad cannot redraw (rotations, polar stretches
and arrays) are refused with a message that says why. So is a value
the block's constraints set through an aligned, linear, angular,
radial or diametric dimension: MitCad does not read those yet, and the
message names the value. Blocks from
files of every DWG version since 2004 work the same. The values are saved with the drawing
and written to DXF, so other programs show the same placement. Agents
and scripts read the values with `drafting_dynamic_blocks` and set one
with `drafting_set_dynamic_value`.

#### 2D drafting: external references when a file opens

When you open a DXF or DWG file, MitCad loads each of its external
references from the reference's own file, found as the file names it
(a relative path from the opened file's folder). A reference whose file
is not there stays empty, and the status line tells you how many were
not found, for example *1 external reference of the drawing not
found.* Put the file where the drawing expects it and reload the
reference (`XREF`, Reload).

A reference is placed by its drawing's base point (the point the other
program's `BASE` command sets), not always by its origin.

#### 2D drafting: regions and boundaries

A region is a flat area with holes, bounded by lines, arcs, ellipses and
splines. MitCad draws the regions of DWG and DXF files, and you can make
your own:

- `BO` (Boundary) asks you to pick a point inside an area closed by
  lines, arcs, circles, polylines, ellipses or splines, as Hatch does.
  It draws a closed polyline around the area, and one around each
  island bordering it. Choose *Object type* › *Region* to get regions
  instead, and *Islands* › *Ignore* to leave the islands out. Pick more
  points, then press Enter. A point outside every closed area is
  refused. An elliptical or spline edge becomes arcs of the polyline,
  no more than 0.01 mm from it; a region keeps it as it is.
- `REG` (Region) turns the closed objects you select into regions:
  closed polylines, circles, ellipses, closed splines, and lines and
  arcs meeting end to end. The objects are erased; the command line
  says how many objects form no closed loop.
- `UNI` (Union), `SU` (Subtract) and `IN` (Intersect) combine regions,
  also regions that only touch along an edge. Subtract asks first for
  the regions to keep, then for those to take away. The result takes
  the place of the first region you selected; a result with no area
  left is refused with a message.

The made objects go on the current layer. A region is snapped to,
selected, moved, turned, scaled and mirrored like any object; `X`
(Explode) turns it back into its lines, arcs and splines, and `AA`
(Area, Object) and `LI` (List) give its area and perimeter. Hatch
takes a region as a boundary. Each command is undone in one step.

A region's shape is saved in DXF files of every version, R2000 to
R2018. A region of a file keeps the shape the file gave it until you
change it. A region of a file whose shape MitCad cannot read is kept as
the file has it and not drawn.
Agents and scripts use `drafting_boundary`, `drafting_region` and
`drafting_region_boolean`.

A drawing you attach brings its own attachments along as nested
references, each loaded from its file; the drawings it only overlays do
not come along. Their layers keep their own reference's name, for
example `door|Leaf`. A drawing that refers back to itself through its
references is refused, as it would never end. Multiline, multileader and
table styles and images come with the reference's name in front of them
too, and go when you detach it.

#### 2D drafting: images and PDF underlays

A drawing can show pictures (PNG, JPEG, BMP, TIFF or GIF files) and
pages of PDF files under its own lines, for example a site photo or a
plan someone sent you. Type the commands on the drawing's command line:

- `IAT` (Attach Image): type the file's path (relative to the design's
  folder, for example `site.png`), then the insertion point (its lower
  left corner), the scale and the rotation; Enter takes 0,0, 1 and 0.
  At scale 1 the picture is as large as its resolution says. The same
  file attached again shares its picture.
- `pdfattach` (Attach PDF): the same, with the page's number after the
  file. The page is drawn as lines and fills, so it stays sharp at any
  zoom, with its texts, pictures, color gradients, clipping and dashed
  lines. A text whose font the PDF file includes is drawn in that font's
  letter shapes; another in a font your computer has, at its size and
  place. When something of the page cannot be drawn (a picture stored as
  JPEG 2000, for example), the command says how much and why.
  `ulayers` turns the page's own layers off and on.
- `ICL` (Image Clip) or `pdfclip`: pick the picture or page, press Enter
  for *New boundary*, then Enter for *Rectangular* and give two corners,
  or type `p` for *Polygonal* and give points until Enter. *Invert Clip*
  before the boundary keeps what is outside it instead. *Off* shows the
  whole picture again and keeps the boundary; *On* applies it again;
  *Delete* takes it away.
- **Image Adjust…**: select pictures, then choose Image Adjust… from the
  drawing area's right-click menu or the Properties panel, or type
  `imageadjust`. Drag the Brightness, Contrast and Fade sliders or type
  their numbers (0 to 100; fade 80 makes a picture pale so that your
  lines stand out): the drawing shows each change at once. **Reset**
  gives the values a picture has when attached, **OK** keeps them as one
  step that Undo takes back, **Cancel** puts the picture back as it was.
  For selected PDF pages **PDF Adjust…** (or `pdfadjust`) offers Fade (0
  to 80), Contrast (20 to 100) and Monochrome the same way. Typed with
  nothing selected, or with a dash (`-imageadjust`, `-pdfadjust`), they
  ask their values on the command line. `transparency` leaves a
  picture's background out.
- **Convert PDF…**: select one PDF page, then choose Convert PDF… beside
  PDF Adjust… in the right-click menu or the Properties panel. The page
  becomes lines, polylines, solid fills and texts you can edit, in the same
  place, size and rotation. MitCad first says how many there will be and
  what is left out; **Cancel** leaves the PDF as it is, and Undo brings it
  back later. Hidden layers and what is clipped away are not converted.
  Other copies of the page in the drawing stay, and the PDF file does not
  change. The new objects are kept in the drawing and written to DXF and
  DWG without the PDF.
  - Pictures are left out, and a scanned page has nothing to convert: MitCad
    does not trace pictures.
  - Curves become polylines, and each dash of a dashed line becomes a line.
  - A text becomes a text when the file names its letters; otherwise it
    stays as outlines. Bold and italic are not kept.
  - In a page you attached with an older MitCad, texts drawn in the PDF's
    own fonts stay as outlines. Attach the page again to get them as texts.
- `imageframe`: 0 hides the pictures' frames, 1 shows and plots them, 2
  shows them but does not plot them. `pdfosnap` 1 lets the object snaps
  find the ends, middles and centers of a page's lines, and the
  insertion points of its texts and the nearest points on them.
- `XREF`, Detach, with the picture's or page's name (as the file's,
  without its extension) takes it out of the drawing.

Pictures and pages show on the Model tab, through a sheet's viewports
and on the sheets, and they are plotted: PNG, JPEG, BMP, TIFF and GIF
pictures in PDF and SVG plots and on the printer with their clip, fade,
brightness, contrast and transparency. An animated GIF plots its first
picture. In a PDF plot, a fax-compressed TIFF (Group 3 or 4) is plotted
whether the file keeps it in one strip, in several or in tiles, and so
is a TIFF compressed as JPEG, in gray, RGB or CMYK colors; one of the
older JPEG compression is plotted as its frame. When you
open a drawing, its pictures are found beside it (as the drawing names
them, or by their file name in its folder); a picture whose file is not
there is drawn as its frame with the file's path inside, and the
status line says how many were not found. Pictures and pages are kept
when you save the drawing as DXF, so other programs show them too.

#### 2D drafting: clipping, opening and editing external references

**Clip a reference.** Type `XCLIP` (or `XC`) and select block
references or external references. *New boundary* asks for the
boundary: *Rectangular* (two corners, the default), *Polygonal* (points,
closed with Enter) or *Select Polyline* (a closed polyline you drew).
Choose *Invert Clip* first to keep what lies outside the boundary
instead. The reference then shows only its part within the boundary:
lines, hatches and texts are cut at the boundary, on the screen, in the
sheets' viewports and when you plot. Snaps and selection see only that
part too. The boundary belongs to the reference: move, rotate, scale or
copy the reference and the boundary goes with it. `XCLIP` again offers
*On* and *Off* (the whole reference shown, the boundary kept), *Delete*
and *Generate Polyline* (draws the boundary as a polyline).

**Clip frame.** `XCLIPFRAME` sets whether the boundaries are drawn: 0
not at all, 1 on the screen and when you plot, 2 on the screen only (a
new drawing's). The frame takes the reference's layer. DXF and DWG files
keep the clips and the setting, both ways.

**Open a reference's drawing.** `XOPEN` and a click on a reference opens
its drawing file in a tab of its own, as File › Open does; on a
reference within a reference you choose which one. External References
(`XREF`) › *Open* opens one by its name. Change it there, save it, and
External References › *Reload* in your drawing shows the change.

**Edit a reference in place.** `REFEDIT` and a click on a reference
opens it for editing where it shows. Every command now works on the
reference's entities; what you draw becomes part of it. The rest of your
drawing is faded and locked: you can snap to it, but not select, change
or erase it, and the commands that change references or blocks wait.
`REFCLOSE` › *Save* (the default) writes the changes into the
reference's own file, in its format and version, and loads the reference
again everywhere it is used; *Discard* writes nothing. The layers and
styles of the reference get their own names back in its file
(`site|Walls` is `Walls` there), and a layer of your drawing that a new
entity uses is added to the file.

MitCad keeps the file's previous content beside it as `<name>.bak`
(`site.bak` for `site.dxf`). Undo after a save reopens the edit in your
drawing but does not change the file back: copy the `.bak` over the file
if you need the old content.

MitCad refuses to open the edit, and says why, when the reference's file
is not found, is read-only, is in a folder it cannot write to, has
changed since the reference was loaded (reload it first), or is open in
another tab with changes you have not saved. Edit Block (`BE`) does
not take an external reference: use `REFEDIT`.

#### 2D drafting: putting the model space on a sheet

What you draw on the Model tab is printed through a **model space view**
on a sheet: a frame that shows an area of the model space at a scale.
There are two ways to make one.

**Plot to Sheet** (Drafting tab › Output, or `PTS` on the command line)
starts on the Model tab:

1. The area: press Enter for the whole drawing (the default, *Extents*),
   or click two corners round the area to show on the Model tab (the
   panel's Area *Pick on the Model Tab*), or choose *View* for a named
   view.
2. Choose the sheet: Enter takes the sheet shown, *New Sheet* adds one
   of the size you choose.
3. The sheet opens with the view's frame and the model in it following
   the pointer. Type a scale (`1:10`, `2:1`) or pick it in the panel's
   Scale while you place it; *Fit to the Sheet* fits the area into the
   sheet within its border.
4. Click where the view's center goes (Enter places a fitted view where
   Fit puts it).

The panel tells the step you are at. If you go to a sheet's tab (or
choose a sheet in the panel) before picking an area, the whole drawing
is taken and you can place it at once. A scale never cuts the area: the
frame is as large as the area at that scale.

**Model Space View** (Drawing tab › Create, or `MSV`) works on a sheet:
click two corners of the frame, and the whole drawing is fitted into it.
With a scale chosen, the whole drawing is shown at that scale in a frame
of its size, centered between the two corners; to show only part of it,
drag the frame's handles afterwards. On a sheet that has a base
view or a scale of its own the command starts at *The Sheet's* scale, which the view then
follows; choose *Fit to the Frame* to fill the frame instead.

Either way the view is one undo step, and Esc before the last click
changes nothing (a new sheet added for it goes too).

**Changing a model space view.** Select it: its panel's **Scale** changes
the scale (the frame grows or shrinks about its middle; *Fit to the
Frame* fits the whole model into the frame; *The Sheet's* follows the
sheet's scale until you choose another one or zoom inside the view). Drag the frame to move it,
or one of its eight handles to resize it: the model stays where it is
and the frame shows more or less of it. **Double-click inside the frame**
to work inside the view: the wheel zooms and a drag pans the model in
it; Esc or a click outside the frame ends it. **Show Frame** in the
panel draws the view's frame: clear it to leave the frame out of the
sheet, prints and PDF and SVG files (a DXF file has the frame on the
layer *Defpoints*, which is not printed). While the view is selected or
the pointer is over it, the hidden frame still shows, so you can find,
move and resize the view; Undo brings the frame back. A view whose frame has
*Display Locked* set keeps its scale and the model in it: unlock it in
the frame's Properties first. Its panel says so while it is locked.
**Rotate 90° Left** and **Rotate 90° Right** in the view's right-click
menu turn the view about the middle of its frame: the frame, the
drafting in it, and the dimensions, notes and drawing sketches on the
view turn together. A model space view turns by quarter turns only.

**Enlarging a part of a model space view.** **Detail View** (Drawing tab ›
Create) works on a model space view as on a view of the design: click the
circle's middle on the view, then its edge, then where the detail goes.
The view gets the circle and its letter, and the detail shows what is
inside the circle at twice the view's scale, cut to the circle, with its
label, such as `DETAIL A (2:1)`. Choose another scale or letter in the
detail's panel, and drag the detail to move it. It follows what you
change on the Model tab, and layers frozen in the view (VP Freeze) are
frozen in the detail too. When you pan, zoom or resize the view, the
circle stays on the same place of the drafting. Turn the view, and the
detail turns with it. Prints and PDF, SVG, DXF and DWG files cut the
detail to its circle.

Section View, Projected View and Auxiliary View need a view of the
design: a click on a model space view is turned down with a hint, and
the tool goes on waiting for another view. For another area or scale of
the drafting, use Plot to Sheet.

**Placing a symbol or a plan against the design's views.** A drafted
symbol often has to sit on a point of a part, or a plan has to keep a
part's view at a given distance:

- **By a point.** At Plot to Sheet's last step choose *Base Point* and
  click the point of the drafting that matters (a symbol's connection
  point, a block's insertion point) on the Model tab; back on the sheet
  that point follows the pointer, and on a view it snaps to the view's
  points, centers and centerlines. **Place by Point** (Drawing tab ›
  Create, or `PBP`) does the same with a model space view already on the
  sheet. Before you click, the view is drawn where it will stand, with a
  mark on the point it snaps to. Either places once: you can still drag
  the view afterwards.
- **Linked Leader** (`LLE`): click the point the arrow goes to (a
  fitting on a view), then the other end on the symbol, then type its
  text or press Enter for none. Both ends follow when either view moves.
- **View Offset** (`VOF`): click the fixed point (on a view, on a plan or
  on the sheet), then a point of the view that should move, choose
  *Horizontal* or *Vertical*, and type the distance (Enter keeps the one
  there is now, shown after the prompt). The distance is in the fixed
  point's units and format: a plan's drafting units (on a plan at 1:10,
  1000 mm is 100 mm on paper), the design's units on a design view, the
  drawing's Paper Units on the sheet. Feet and inches such as `12'6"` are
  taken everywhere; a distance to the left or down is negative. The view
  moves to keep it whenever
  the drawing changes; a second offset the other way holds it in place.
  A projected view kept in line with its parent can only be held along
  the other direction.
- **Edit Link** (`ELK`): click near a leader's or an offset's point to
  change its text or distance, or to remove it. The new distance is typed
  the same way; Enter keeps the present one.

A link whose view or drafted item is deleted stays in the drawing and is
listed in the sheet's warnings; nothing jumps to another item.

**Editing what a view shows.** Double-click inside the frame once more
while you work inside it, or click **Edit on the Model Tab** in the
view's panel: the Model tab opens with the Drafting tab, showing the
area of the view. Draw or change the drafting there, then click the
sheet's tab: the view shows the change. A zoom or pan you made inside
the view is kept first. Layers that only this view freezes (VP Freeze)
show on the Model tab. *Edit on the Model Tab* works for a view with
*Display Locked* too.

**Adding something on one sheet only.** What you draw on the Model tab
shows in every view of that area. To add lines or hatches on one sheet
only, and leave the drafting as it is, make a drawing sketch on that
sheet's view: choose **Drawing Sketch** (Drawing tab › Geometry) and click
the view. You can constrain and dimension the sketch's lines to the drafted
ones, and they then follow them (refer to
[Drawing sketches](#drawing-sketches)).

### Web viewer

MitCad's web viewer shows a design in any web browser. It does not
need MitCad, a server or the internet. Each page is one HTML file. The
file holds the viewer, its libraries and the design. Open the page
with a double click (`file://`) or from any static web host. The page
works on a computer, a tablet or a phone.

#### Exporting a page

File › Export with the type *Web page* writes the design as one web
page. A file name that ends in `.html` selects the same type. The page
is a single file that holds the viewer and the design together. You
can send the file, put it on a USB stick or put it on any web server.
A double click opens it in the browser.

**What goes in.** MitCad writes every visible body, where the design
shows it, with its appearance. While **Isolate** is on, only the bodies
it shows go in. The appearance includes colors, metal,
roughness, see-through glass and textures. Faces with appearances of
their own keep them. The components go in as a tree. In the viewer,
you can show and hide the parts of the tree. The named views and a
Home view go in.

The design's units go in too. Thus distances that you measure in the
viewer are in the design's units. A person who walks through a
building model has their real size.

**Refinement** (Low, Medium, High) sets how finely MitCad divides
curved faces into triangles, as for STL and OBJ. Low makes the
smallest file. The smallest file loads fastest on a phone.

**Size.** When MitCad has written the page, the status bar shows the
size of the file. Textures go into the file too. MitCad scales large
images down to 2048 pixels a side. If MitCad cannot find a texture's
image, the texture keeps its color, and the log says so.

The page works offline. Everything it needs is inside it. The page
opens in current versions of the common browsers.

#### In the viewer

The toolbar at the top has **Home**, **Views** (the design's named
views), **Components**, **Person**, **Measure** and **?**. The **?**
button shows the keys and controls. The H key shows them too.

**Look around.** The mouse and the keys move the camera:

| Action                                | Mouse or key             |
|---------------------------------------|--------------------------|
| Orbit                                 | Left drag                |
| Pan                                   | Middle drag or right drag |
| Zoom at the cursor                    | Wheel                    |
| Fly forward, left, back and right     | W A S D                  |
| Fly down and up                       | Q and E                  |
| Fly four times as fast                | Shift                    |
| Return to the design's home view      | Home (the key or the button) |

Views goes to a named view. If the named view is orthographic, the
viewer shows it orthographic.

**Names and components.** Click a body. The viewer shows the body's
component and name at the bottom, and outlines the body. Components
opens the component tree. The boxes in the tree show and hide a
component with everything under it. Click a name to show its bodies.

**Walk as a person.** Click Person, then click a floor. The viewer
puts a person there, and the view is the person's eyes. Eye height is
in the toolbar. It is 1.65 m at first. Move the mouse to look around.
The page takes the mouse pointer. W A S D walk, and Shift runs.

The person stays on the floor below. The person climbs steps of up to
0.25 m (stairs). The person falls down from an edge. Walls stop the
person. **If you hold the right mouse button, the person walks through
walls.** Gravity is off while you hold the button, so the person can
pass through floors too. The person then moves where they look, and Q
and E move the person down and up. A hint on the screen says so.

Press Esc to give the mouse pointer back. A click takes the pointer
again. Press Esc again to return to the free camera where you were.
Lengths obey the design's units. Thus you walk through a building
drawn in millimeters at its real size. Hidden components are not
shown, and the person does not walk into them.

**Measure distances.** Click Measure, then click two points. The
viewer shows the distance between them in the design's units, with
its X, Y and Z parts. A point snaps to a corner or an edge near the
cursor. The color of the point shows the snap:

| Color | Snap               |
|--------|--------------------|
| Orange | A corner           |
| Blue   | An edge            |
| Gray   | A point on a face  |

Press Esc to clear the measurement. Press Esc a second time to stop
the measurement.

**Touch.** On a touch screen, the viewer has these controls:

| Gesture                 | Effect                      |
|-------------------------|-----------------------------|
| One finger              | Orbit                       |
| Two fingers             | Pan, and pinch to zoom      |
| Tap                     | Show the name of the item   |

As a person, the stick at the bottom left walks. A drag elsewhere
looks around. Hold Through walls to pass through walls and floors.

#### A project's viewer

People without MitCad can look at a project's designs in a web
browser. **File › Share › Web Viewer** enables the project's web
viewer. MitCad then writes a folder `web` into the project. The folder
holds:

- `web/index.html`: the project's name and a card for each design.
  The card shows the design's thumbnail, name and folder, and who
  saved it last and when. Open the file from the disk in any browser.
  It needs no server and no internet. Or let a static web host serve
  the project's repository.
- A page for each design, for example `web/parts--bracket.html` for
  `parts/bracket.mitcad`. The page shows the design's newest version
  in the viewer. The page is one file that also opens on its own.
- The design's thumbnail. This is the preview of the version that
  Version History shows. A design not yet saved, opened or restored in
  MitCad has no thumbnail until its next Save.
- `web/designs.json`: the same list for other programs.

The folder is part of the project's versions. Web Viewer records the
folder as a version, with the setting. Thus others get the folder with
the project, and a Git project sends it to the repository. From then
on, each Save that records a version also writes that design's page
and the index again, in the same version.

**Project Settings › Web viewer › Update the web viewer on each Save**
disables that, or enables it again, for everyone in the project. When
it is off, **File › Share › Update Web Viewer** writes every page and
the index when you want. Update Web Viewer also removes the pages of
designs that were deleted or renamed. Both commands work in projects
that keep versions.

When MitCad writes every page, it computes each design. A progress
dialog shows this. Its Cancel stops between designs. Then MitCad
records nothing.

If two people save different designs at the same time, both change
the index. Then Sync asks which index to keep. Either is fine. Update
Web Viewer writes the index again from all designs.
