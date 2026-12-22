# CAM: toolpaths for CNC milling

MitCad's CAM (mitcad#1013) turns bodies and sketches into toolpaths and
writes them as G-code for the controller of a CNC router or mill, and
turns parts on a 2-axis lathe ([Turning](#turning)), with live tools on
its C axis ([Live tools on the C axis](#live-tools-on-the-c-axis)). This
page is the design: what was learnt from the open-source CAM projects,
the scope by phases, the data model, the machine model with its
collision zones and tool changers, the post-processors, simulation, the
API and the UI. The first round (the crate `core/cam`, see
[Implemented](#implemented)) is on its own branch and is not merged into
features yet.

Contents: [Open-source CAM](#open-source-cam) ·
[Decisions](#decisions) · [Phases](#phases) ·
[Data model](#data-model) · [Tools](#tools) ·
[Machine model](#machine-model) · [Tool changers](#tool-changers) ·
[Spindle assembly](#spindle-assembly) ·
[Operations](#operations) · [Post-processors](#post-processors) ·
[Simulation and checks](#simulation-and-checks) · [Turning](#turning) ·
[Sheet cutting](#sheet-cutting) · [API](#api) ·
[UI](#ui) · [Crates](#crates) · [Implemented](#implemented) ·
[Open questions](#open-questions) · [Next steps](#next-steps)

## Open-source CAM

What the main open-source projects do, which algorithms they use and
how they describe tools, machines and post-processors. Only projects
under MIT, Apache, BSD or BSL licences may be used as code (the
[licence policy](development.md#licence-policy)); GPL and LGPL projects
are read for ideas and behaviour only, never copied or ported.

| Project | Licence | What it does well | Taken as an idea |
|---|---|---|---|
| FreeCAD's CAM workbench (Path) | LGPL-2.1+ | The broadest open-source milling set: profile, pocket, adaptive clearing, facing, helix, drilling and tapping, engraving and V-carving, slot, deburr, thread milling, 3D surface and waterline, probing. A *Job* holds the model, the stock, the setup and the *tool controllers* (a tool bit with speeds and feeds); *dressups* change a finished path (dogbones, holding tags, ramps, lead in and out, boundary). Tool bits are shape files plus JSON bits and libraries. Post-processors are one script per controller (grbl, LinuxCNC, Mach3/Mach4, Smoothie, Centroid, Fanuc, a RepRapFirmware one and many more), lately moved to classes over a shared base. | The job → setup → operations structure; tool controllers; dressups as path modifiers; a shared post base with thin per-controller parts. |
| FreeCAD's adaptive clearing (in its copy of libarea, `Adaptive.cpp`) | LGPL-2.1+ | Constant-engagement roughing: each step searches the direction whose cut area matches the target, on Clipper's polygon booleans; helix entry found by shrinking the region to its middle. | The engagement-area search as the model for our own adaptive clearing (written from the published idea, not from the file). |
| Kiri:Moto (grid-apps) | MIT | Browser CAM for routers and lasers: roughing, outline, contour, pocket, trace, drill, register and flip, lathe; a *device* has its travel, maximum spindle and G-code macros for the header, footer, tool change, dwell and spindle. | Machine profiles with text macros at fixed points (our tool changer lines). |
| OpenCAMLib | LGPL-2.1 | 3D: drop-cutter and push-cutter (waterline) for flat, ball, bull, cone and composite cutters on triangle meshes. | The cutter shapes and the drop-cutter / waterline split for the 3D phase, written in Rust on the kernel's meshes. |
| PyCAM | GPL-3.0 | Early 3-axis CAM from meshes (drop-cutter, push-cutter, contour). | Ideas only. |
| BlenderCAM | GPL-3.0 | 3-axis and 4-axis strategies, simulation as a height map. | Height-map simulation for 3-axis stock. |
| cavalier_contours | MIT OR Apache-2.0 | Offsets of polylines of lines and arcs, arcs kept as arcs, with islands (shape offsets) and booleans; pure Rust. | **Used** for the tool radius compensation and offset pocketing. |
| Clipper2 | BSL-1.0 | Robust polygon booleans and offsets (lines only); the base of most adaptive clearing code. | A candidate for adaptive clearing's area booleans (or cavalier_contours' booleans). |
| OpenVoronoi | LGPL-2.1 | Voronoi diagrams and medial axes of polygons (V-carving). | Medial axis for V-carving, written in Rust when that phase comes. |

The controllers (all read for their G-code only): grbl 1.1 (GPL-3.0)
has no tool change, its M6 is an unsupported command, so a manual change
is a pause (M0) or the sender's job; grblHAL changes tools itself (M6
through its tool change modes `$341`, an ATC driver or a macro) and has a
dynamic tool length offset (G43.1); RepRapFirmware selects a tool with
`T`, which runs the tool change macros (`tfree`, `tpre`, `tpost`), takes
dwell seconds in `S` and comments after `;`; MillenniumOS (GPL-3.0, macros
for RepRapFirmware) defines tools with `M4000 P R S`, starts and stops the
spindle with `M3.9`, `M5.9` (waiting for the speed), has air blast `M7.1`,
probing cycles (G6500 to G6520, G6600) and parks with G27; Mach3 and
Mach4 run `T M6` through their M6 macros and take the tool length from
the tool table with `G43 H`; LinuxCNC likewise, with `%` around the
program, path blending `G64 P`, and a DIY changer remapped to M6 in the
machine's configuration; Makera's Carvera and Carvera Air (mitcad#2349;
their firmware is built on Smoothieware, read from Makera's G-code and
M-code lists and the output of Makera's published post-processors, no
code taken) change and measure the tool with `M6 T<n>` (the Carvera
from its six-slot changer, the Air at a manual change position), turn
the spindle with `M3 S` only (`M4` is not wired), blow air with
`M7`/`M9`, dwell with `G4 P` in seconds, pause with `M600`, go to their
clearance position with `G28` (not a homing move there), have no canned
drilling cycles, and take `.cnc` files; Estlcam's CNC controller
(mitcad#2625; read from Estlcam's published requirements for programs
from other CAM programs, no code taken) reads only G0 to G3 (one G code
a line, the motion on every move line, arcs by I and J in the XY plane,
helices but no whole turns), absolute coordinates in its one work zero,
and the M codes `M00`, `M01`, `M03`, `M05`, `M06`, `M08` to `M11`; it
skips every other code without a message, takes its units from its own
settings, has no dwell and no end command, and opens `.nc` files; Haas
mills on the classic control, the one before Haas's Next Generation
Control (pre-NGC; mitcad#2901, read from the classic control's mill
operator's manual, 96-8000, and checked against the post-processor files
attached to the request, no code taken) take a program between `%`
lines with an `O` program number, read a number without a decimal point
in their least increments (a feed with Setting 77 off) and `G4 P` without
one in milliseconds, move each axis at its own full rate in a rapid (so
a G0 of X and Y together is not a straight line), bring Z up to machine
zero themselves for `T M6`, and take one M code a line; the MASSO G3
controller (MASSO G3 and G3 Touch, for mills and routers; mitcad#5414,
read from MASSO's published reference of its supported G codes and M
codes, no code taken) skips every line it cannot run without stopping,
changes the tool with `T M6` (the T word first) and takes the tool's
length from its tool table or its tool setter at that change (no `G43`
or `G49` in its list), reads `G4 P` and `G82 P` in milliseconds, has
`G73`, `G81`, `G82` and `G83` with `G98`, `G99` and `G80`, `M7` mist,
`M8` flood and `M9` (no air blast command), comments in parentheses
that may not nest, `G53` on the move's own line, work offsets `G54` to
`G59`, tools 1 to 100 in its spindle, and prefers `.nc` files.

Sources: [FreeCAD's CAM operations](https://github.com/FreeCAD/FreeCAD/tree/main/src/Mod/CAM/Path/Op),
[its post-processors](https://github.com/FreeCAD/FreeCAD/tree/main/src/Mod/CAM/Path/Post/scripts),
[its adaptive clearing](https://github.com/FreeCAD/FreeCAD/blob/main/src/Mod/CAM/libarea/Adaptive.cpp),
[Kiri:Moto](https://github.com/GridSpace/grid-apps) and
[its machine setup](https://docs.grid.space/kiri-moto/CAM/machines),
[OpenCAMLib](https://github.com/aewallin/opencamlib),
[cavalier_contours](https://github.com/jbuckmccready/cavalier_contours),
[Clipper2](https://github.com/AngusJohnson/Clipper2),
[grbl 1.1 commands](https://github.com/gnea/grbl/wiki/Grbl-v1.1-Commands),
[grblHAL tool change](https://github.com/grblHAL/core/wiki/Manual,-semi-automatic-and-automatic-tool-change),
[MillenniumOS](https://github.com/MillenniumMachines/MillenniumOS) and
[its G-code reference](https://github.com/MillenniumMachines/MillenniumOS/blob/main/GCODE.md),
[LinuxCNC G-code](https://linuxcnc.org/docs/html/gcode/overview.html),
[Makera's supported codes](https://wiki.makera.com/en/supported-codes),
[the Carvera firmware's G-codes](https://carvera-community.gitbook.io/docs/firmware/supported-commands/gcodes)
and [M-codes](https://carvera-community.gitbook.io/docs/firmware/supported-commands/mcodes),
[Makera's post-processors](https://github.com/MakeraInc/CarveraProfiles),
[Estlcam's requirements for CNC programs](https://www.estlcam.de/steuerung_cnc_programme_en.php),
[Haas's mill operator's manual for the classic control (96-8000 Rev Y, December 2009)](https://www.haascnc.com/content/dam/haascnc/en/service/manual/operator/english---mill-operator%27s-manual---2009.pdf),
[Haas's Mini Mill series flyer](https://www.haascnc.com/content/dam/haascnc/assets/seriesflyers/20.01_minimill_4pager%20copy.pdf),
[MASSO's supported G-codes](https://docs.masso.com.au/supported-g-codes),
[its supported M-codes](https://docs.masso.com.au/supported-m-codes),
[its M06 tool change](https://docs.masso.com.au/supported-m-codes/m06-tool-change),
[its G04 dwell](https://docs.masso.com.au/supported-g-codes/g04-dwell),
[its invalid G-codes](https://docs.masso.com.au/supported-g-codes/invalid-gcodes),
[its manual tool changer](https://docs.masso.com.au/wiring-and-setup/tool-changers/mill-tool-changers/manual-tool-changer),
[its loading of G-code files](https://docs.masso.com.au/getting-started-guides/machining-with-masso/loading-and-running-g-code).

## Decisions

Defaults chosen for this design; those that are the owner's to change
are listed again under [Open questions](#open-questions).

1. **Rust, in a crate of its own below the model.** `core/cam`
   (`mitcad-cam`) knows no document and no OCCT: it takes planar outlines
   of lines and arcs in the work coordinates and gives toolpaths, findings
   and G-code. The model and the api give it its inputs from faces,
   sketches and the stock, and keep its operations. 3D operations later
   take the kernel's triangle meshes, as the print analysis does.
2. **CAM is not on the timeline.** Operations live in a CAM *setup* kept
   with the design (like drawings and print plates), not as timeline
   features: changing a toolpath must not recompute the model, and the
   model's recompute must not recompute toolpaths until asked. They
   follow the model through topological names (a pocket on
   `F7:top`), as drawings do, and are marked out of date when the bodies
   they use change. Toolpaths are computed only by Generate (S4b): OK on
   an operation, opening a file, undo and the eyes compute none. The view
   draws what Generate made (an out-of-date operation muted, as it was
   last generated; after opening a file nothing until Generate), and Post
   Process and Simulate name out-of-date or not generated operations they
   would use and offer Generate first, so a program is only ever written
   from generated toolpaths. Generate computes only the operations that
   changed: computed toolpaths are kept by their fingerprints (what calls
   an operation up to date), so editing one leaves the others kept.
3. **The toolpath is the tool center's.** Tool radius compensation is
   done in our code (G40 in the program), so every controller cuts the
   same, the checks see the real path and no controller's G41/G42 quirks
   matter.
4. **Arcs stay arcs.** Offsets keep lines and arcs (cavalier_contours),
   and the posts write G2/G3 with I and J relative to the start in the XY
   plane; a setting (or a dialect without arcs) writes short lines within
   a tolerance instead.
5. **One post driver, thin dialects.** One walk over the program for
   every controller; a dialect (`PostProcessor`) writes only what differs:
   header, footer, tool change, spindle, coolant, pause, dwell, park and
   comments. Every move line names its motion (G0 to G3), which every
   controller reads alike; unchanged axes and feeds are left out.
6. **Metric first.** Millimetres and mm/min everywhere inside; inches
   only in the written program (G20) when asked.
7. **Z zero on the stock's top, X and Y zero at a corner of the stock**
   by default (the usual router setup), work offset G54.
8. **Rapids never move down and across at once**: up first when rising,
   across first when sinking.
9. **The first tool is in the spindle when the program starts** (it was
   used to set the work zero): on a controller with no tool change (grbl)
   no stop is written for it.
10. **Messages say what is wrong in words** (no names, ids or
    coordinates, [UI conventions](ui-conventions.md)); the place goes into
    the finding's `at` and `operation` for the view and agents.

## Phases

1. **2.5-axis milling (this round and the next):** facing, contour
   (outside, inside, on the line), offset pocketing with islands,
   drilling with pecks; the machine model with its zones and tool
   changers; seven dialects; the program check.
2. **The model and the app:** setups, the tool library and machines in
   the design and the project, operations from faces, sketches and the
   stock through the api, toolpaths drawn in the 3D view, the CNC group
   on the Make tab (the CNC tab since 18.11.2026), posting to a file.
3. **Better 2.5-axis:** ramps and helix entries, lead in and out, holding
   tabs, rest machining (what a bigger tool left), adaptive (constant
   engagement) clearing, chamfers and V-carving, engraving of text,
   thread milling, canned drilling cycles where a dialect has them.
4. **Simulation:** removing the tool's sweep from the stock (a height map
   for 3-axis), comparing it with the part (left material, gouges), the
   machine with its zones and the tool changer's moves animated.
5. **3-axis:** roughing by levels (pockets of the sections), finishing by
   raster (drop-cutter), waterline and scallop on the bodies' meshes;
   ball and bull cutters.
6. **Later:** 4th axis (indexed, then wrapped), probing cycles, tool
   wear and breakage checks, a feeds and speeds calculator.
7. **Turning (mitcad#1869, GitHub mitcad/Mitcad#346):** 2-axis (X-Z)
   lathes: the lathe machine model, facing, roughing and finishing of
   outside diameters and bores, grooving, parting off and threading from
   the bodies' revolved profile, constant surface speed under a spindle
   limit, the Fanuc turning dialect with G71, G70 and G76 and the
   LinuxCNC one longhand (mitcad#2425, GitHub mitcad/Mitcad#669), the
   program check and the simulation of the turned section
   ([Turning](#turning)).
   Then live tools on the C axis (mitcad#2067: milling and drilling on
   the face and the diameter, the C axis indexed and clamped, G12.1
   polar and G7.1 cylindrical interpolation, the C-axis mode and brake
   codes; [Live tools on the C axis](#live-tools-on-the-c-axis)). Then
   (mitcad#2319, GitHub mitcad/Mitcad#346's phases 2 to 4) Y-axis
   milling on planes, a tilting B head, the sub-spindle's hand-over, the
   multi-axis stock in 3D and sketches wrapped onto the diameter
   ([The Y axis, the B head and the sub-spindle](#the-y-axis-the-b-head-and-the-sub-spindle)).

## Data model

```
design
└── CAM setups
    └── setup "Top side"           stock, work offset, placement, machine
        ├── operation "Face"         tool 1, area: the stock
        ├── operation "Pocket 1"     tool 2, faces F7:top, F7:side(...)
        ├── operation "Contour 1"    tool 2, outside of the body's outline
        └── operation "Drill"        tool 5, holes picked by their faces
```

- **Setup:** one clamping of the stock: the bodies it machines, the
  stock (a box round them with margins, or a body), the work coordinate
  system (origin and axes picked on the stock: a corner and its top, the
  middle of the top, a vertex), the work offset (G54 to G59), the safe
  height, the machine and the post settings. A part machined from two
  sides is two setups. Its eye in the Browser (its toolpaths and its
  uncut stock drawn) is kept with it (`visible`).
- **Operation:** each has its own eye in the Browser too (its toolpath
  drawn, `visible`, display state: no toolpath goes out of date and a
  hidden operation still posts and simulates; Suppress leaves one out).
  Its kind and inputs (faces, edges, sketch profiles,
  points; by topological names and sketch references, each with the
  occurrence it was picked in: the outline is placed where that
  occurrence places its component, so a component placed twice gives an
  outline per placement picked), the tool by its
  number, speeds and feeds (from the tool unless set), heights (top,
  bottom, clearance, retract, step down), side and direction, stock to
  leave, and whether it is suppressed. Inputs become planar outlines in
  the work coordinates: a planar face's loops, a sketch region's
  outline, a silhouette as the cut sheets make it (outside contours of a
  flat part), the section of the bodies at a height (pockets of a 3D
  part's levels, `Kernel::section_curves`).
- **Toolpath:** the computed moves of an operation (`Toolpath`, lines,
  arcs and rapids of the tool tip in the work coordinates). Computed
  data, kept in a cache with the inputs' fingerprint and not saved in the
  design file, like display meshes; *generate* computes what is out of
  date.
- **Program:** the setup's operations in order with their tools,
  spindle and coolant (`Program`), what a post-processor writes.

## Tools

A tool (`Tool`) has a number (`T`, its place in a changer), a name, a
shape (flat, ball, bull nose with a corner radius, drill with a point
angle, V-bit with an angle and tip; the model's tools have more kinds,
see *More milling kinds*), the cutting diameter, the flute
length (the deepest pass), the stick-out from the holder (the length for
the checks and the tool length offset), the number of flutes and default
speeds and feeds (`Cutting`: spindle rpm, feed, plunge feed). A
**tool library** (`ToolLibrary`) is a list of tools by number, kept as
JSON: one per machine (the tools in its rack or drawer) and the project
copies the tools its setups use, so a design machines the same after the
library changes. A tool's **holder** is named: a holder of the **holder
library** (below) by its name, or any other holder in words (the spindle's
nose in the machine model stands for it).

### The holder library

A holder turns with the spindle, so the room it sweeps is its largest
radius at each height: a **revolved outline** (`[r, h]` from the holder's
nose, where the stick-out is measured, up to the gauge line) is its true
shape for the simulation's picture and the holder collision check. The
library makes holders from a **spindle taper** (BT30, BT40, BT50,
Tormach TTS) and a **nose system** (ER11, ER16, ER20, ER25, ER32, ER40,
ER50 collet chucks, a DC16 slim collet chuck, APU13 and APU16 drill
chucks) at a **gauge length** in millimetres: the name `BT40-ER32-70`
gives one (any spelling: `bt40 er32 70mm`, `BT 40 ER 32`; without the
gauge length the common one), any gauge length from the shortest its
parts fit in up to 400 mm. The common holders are listed (Edit Tool's
Holder › Library). The outlines are envelopes from the standards' and
catalogues' sizes, never smaller than the steel: nut or sleeve at its
outside diameter, the body as wide as it, 45° up to the flange, the
flange whole up to the gauge line. Check them against your own holders.
A name written so that the library
cannot make it (ER50 on BT30, a gauge length too short) is refused in
words; any other name is a holder named in words, kept as before. A
shank the collet or chuck does not grip is said in Edit Tool, not
refused. The holder changes no G-code. Code: `core/cam/src/holder.rs`,
`CamTool::library_holder` (`core/model/src/cam/tool_profile.rs`); plan
and numbers: MitCad notes `designs/MitCad holder library - plan.md`.

**Holders of your own** (TL6b): model the holder as a body, as it sits
in the spindle: its axis on Z, the gauge line on the XY plane, the holder
down along −Z (a holder drawn standing nose up on XY is turned over). A
body's **Save as Holder…** (the view's and the Browser's menu) saves it
into the user's CAM library (`cam/holders/<id>.json`, format
`mitcad-cam-holder`) under a name: its revolved outline below the gauge
line (the largest radius at each height, for the checks) and the body's
mesh for the picture (meshed at 0.01 mm, coarser up to 0.2 mm while it
has more than 20,000 triangles; at most 100,000; packed as base64
binary, as a point cloud's points), both up from the nose's face; the
part above the gauge line is kept in the picture only. A body that is
not round about Z or has nothing below the gauge line is refused in
words. A tool whose holder names it (case and spaces free) uses it
before the library's generated holders, and the design keeps a copy
(`cam.holders`) from then on, so it simulates the same on another
computer; the simulation never opens the design it was saved from. Edit Tool's Holder ›
Library lists them under **My Holders**. Code:
`core/cam/src/holder.rs` (`holder_from_mesh`),
`core/model/src/document/cam/part_holders.rs`.

### More milling kinds

Besides flat, ball, bull nose, drill, chamfer mill and engraving cutter, a
milling tool may be one of the other tool types tool library files bring (model `ToolKind`,
`core/model/src/cam/mod.rs`; fields with their defaults):

| Kind | Fields | The tool's diameter |
|---|---|---|
| `spot_drill` | `point_angle` (90) | its body |
| `countersink` | `angle` (90), `tip_diameter` (0) | its largest |
| `tapered` | `taper_angle` a side (3), `tip` `flat`/`ball`, `tip_diameter` | at the top of the flutes, at least the taper's width there |
| `face_mill` | `corner_radius` (0) | cutting |
| `slot_mill` (T-slot, keyseat) | `corner_radius` (0); the flute length is the head's height | the head |
| `dovetail_mill` | `angle` between end and side (60); flute length = head height | its largest (at the end) |
| `lollipop` | | the ball |
| `tap` | `pitch`, `left_hand`, `forming`, `tap_drill` (a hint) | nominal |
| `thread_mill` | `angle` (60), `pitch` (several rows of one pitch; none: single-form) | cutting |
| `reamer` | | the finished bore |
| `counterbore` | `pilot_diameter`, `pilot_length` | cutting |
| `boring_head` | `min_diameter`, `max_diameter` | its setting, within them |
| `probe` | (the flute length is the stylus) | the ball |

Every milling tool may also have a `neck` (`diameter`, `length`: narrower,
above the cutting end, within the stick-out), a `tool_material` (`hss`,
`cobalt`, `carbide`, `insert`) and a `catalog` (`vendor`, `part_number`,
`notes`); left out, a tool saves as before.

Only the kinds the engine has an exact shape for are cut with: a spot
drill (a drill), a countersink and a flat-tipped tapered mill (a cone with
a flat tip, as a V-bit). Every operation refuses the others in words
("Tool 3 is a tap: no milling operation uses taps yet.", "Tool 5 is a
probe, which never cuts.") until the operation that uses them comes; a
face mill waits for the centre-cutting rule. `CamTool::profile`
(`tool_profile.rs`) gives each milling tool's revolved outline (cutting
end, neck, shank) for drawing it; the simulation and the collision check
do not read it yet.

A tool library file brings face, slot and lollipop mills, spot drills,
taps (with their pitch, `TP`), thread mills, reamers, tapered mills (whose
diameter in the file is the tip's) and probes in as these kinds, not as end
mills or drills; a counterbore (no pilot in the file), a tap without its
pitch and a tapered mill with a corner radius are left out in words.

### Router bits

Woodworking router bits (mitcad#2604, `core/cam/src/router.rs`,
`RouterBit`) are tools of the kind `router` with a profile: straight,
dovetail, chamfer, roundover, cove, ogee, bead, or a custom profile of
points. A bit is a body of revolution: its cutting edge is a half profile
in (r, h) from the cutter's lowest point up, and a bearing (by its
diameter) turns below the cutter without cutting. The same bit describes
the cut of the model's Router Edge feature (reference/manufacturing.md, *Router Edge and
router bits*), which sweeps the cutting edge along edges (less the
bearing's radius) or the whole bit along a path, so the model shows what
the bit cuts. A straight router bit is a flat end mill to the milling
operations; the shaped profiles are the tools of Router Edge milling only
(below, *Router Edge milling*), which runs Router Edge's edges and paths
with the same bit. To the engine a shaped bit is the tool shape `router`:
its cutter seen from below, the lowest height of its cutting edge at 32
radii from the axis out to the cutting radius (`RouterBit::heights_below`),
which is what the stock simulation's height grid sees of it.

### Router Edge milling

Router Edge milling (mitcad#2604, step 7; `core/cam/src/ops/router.rs`,
the operation kind `router_edge`, reference/manufacturing.md *Router Edge milling*) runs
a Router Edge feature's cut with the same router bit, so that nothing is
chosen twice: the operation names the Router Edge, and its edges or path,
its depth and its bit come from it. The tool must be a router bit of the
setup's machine with the same cutting profile and sizes (a new operation
without a tool takes the first such bit). A bearingless CNC bit can
follow the same cut.
For chamfer, roundover, cove, ogee and bead bits, enter the cutting **Tip
Diameter** at the bottom of the profile. A matching tip follows the
modelled centre lines, including inside corners. A narrower cutting
profile or a guide bearing wider than the modelled one cannot run the cut.
The Router Edge's last build gives the bit's centre lines: along edges the edges moved out by the
bearing's radius, rolling on the bearing round outside corners and
stopping where the bearing touches the next side at inside corners; along
a path the path itself. Free ends that run out run on until the bit is
clear of the work. The bit plunges at each line's start (above it to the
retract height, then at the plunge feed), cuts along at the feed and
comes up at its end, in passes of the step down from the face to the
Router Edge's depth (by default one pass: the step down is the bit's
cutting length). A bit that narrows going up, such as a dovetail, cuts in
one pass at its full depth: a pass above it would cut wider than the
groove. The face the router sits on must face up the setup's Z.

### Standard tool libraries and tool cribs

`core/model/src/cam/tool_library.rs`, `core/model/src/document/cam/tool_libraries.rs`.

- A **standard library** holds tools without numbers: `cam/tools/<id>.json` beside the machine
  files, in the user's library folder (which may be a folder the shop shares) or a project's
  `cam-library`. Several may exist (a shop library, router bits, a vendor's). Each tool has an
  `id` (`t-` and 12 hexadecimal digits, made once) and a `version` counting its edits; lathe
  tools are not kept there.
- A **tool crib** is a library machine's numbered tools, as before. An entry added from a
  standard library (`cam_crib_add`) names it in `source` (library, file, tool id, version) and
  may keep fields as its own (`own`: `name`, `shape`, `diameter`, `shank_diameter`,
  `flute_length`, `flutes`, `neck`, `tool_material`, `catalog`, `holder`, `length`, `cutting`).
  Editing an entry (`cam_library_tool_put`) makes the fields the edit changed its own, unless
  they then have the library tool's value; `cam_crib_back_to_library` gives one back. A tool
  without `source` is the machine's only, as every tool was before.
- **Library changed**: an entry whose library tool differs in a field it does not keep as its
  own (`cam_crib_changes`, with each field's value now and after an update). Nothing follows
  by itself: `cam_crib_update` copies those fields (the number and own fields stay) when asked.
  A library tool without a holder or speeds and feeds leaves the crib's (they are machine values
  a crib usually has its own of): no change is shown and an update keeps them.
  An entry whose library or tool is gone works on (`library_tool_gone`).
- **The design's copy** of a machine is compared with the crib it came from
  (`cam_design_tool_changes`: `same`, `crib_changed`, `not_in_crib`, with the operations that
  cut with each tool) and updated when asked (`cam_design_tool_update`, one undo step); only
  then do its toolpaths and programs change.
- Every save of a library or crib file may name the version it read (`expected_version`); a
  save made elsewhere in between refuses it in words, for a library folder the shop shares.
- **Tool Library…** (CNC › Setup, Tools › Libraries) shows all three: make libraries and
  their tools, add them to a crib (menu or drag, with a number), see each crib tool's status
  and own values, update a crib from its library or a design from its crib after seeing every
  changed value, and give an own value back to the library. Machines and Tools… still edits
  the cribs' tools as before.
- In the Browser a setup is in the warning's color when a tool its operations cut with has other
  values in the machine's crib now (and those operations too, the tool in their tooltips); its
  menu's **Update Tools from Crib…** shows the changes and updates the design when agreed. Nothing
  cuts differently until then.
- **Build from Cribs…** makes library tools of your machines' tools: the same tool of the same
  name in several machines becomes one library tool (never two tools of one machine: an up-cut
  and a down-cut bit look alike), each machine's tool linked with its values unchanged and the
  fields where it differs (stick-out, a name) kept as its own; a holder or speeds the machines do
  not share stay each machine's. **Import Tools…** adds a file's milling tools (a tool
  library, `.tools`, a tools or machine file) to the library shown.
- Its **Add Tool / Edit Tool** (also Machines and Tools…') has tabs: Cutter, Insert (a
  turning tool or boring bar: ISO insert and holder codes, angles, hand, back angle), Shaft,
  Holder, Cutting Data and Info, with a live picture (a router bit's profile, a lathe tool's
  insert on its holder); a machine's tool has its number, offset and live holder above the
  tabs. A crib entry's own values are named and Library Value puts the library's back. A
  field left as shown keeps the stored number exactly (a thread's 60 degrees, an insert's
  angles), and insert angles or a hand that the codes do not give are kept as typed.


Machines and Tools… works on a design's machines or, as *Machine
Library*, on your library's or the project's (mitcad#2839, GitHub
mitcad/Mitcad#902): a library's machines are edited in place
(`cam_library_put`, `cam_library_delete`, `cam_library_tool_put`,
`cam_library_tool_delete`; a new version of the machine's file each,
nothing of a design changes), and designs that copied a machine keep
their copy. Where tools go is the model's (`core/model/src/cam/tool_files.rs`,
`place_tools`): a tool keeps its number when it is free on the machine
and within its slots (a lathe's turret stations, else 1 to 999), else
it takes the next free one above; lathe tools go onto lathes, milling
tools onto mills and onto lathes with live tools, a live holder is
dropped on a mill. Operations name their tool by number, so a number an
operation still uses after its tool went away (`cam_tool_uses`'
`missing`) is never given to another tool by a copy, a paste or an
import; a renumber in a design takes the operations along
(`cam_machines_put`'s `renumbered`, one undo step with the tools) and is
refused where an operation that does not follow uses the new number,
unless the user agreed (`take_waiting`). Files: MitCad's tools file
(`{"format": "mitcad-cam-tools", "version": 1, "machine", "lathe",
"tools"}`, also the clipboard's), a machine file as a library keeps one
with the machine's `id`, a CSV table in millimetres, degrees, rpm and
mm/min, and the milling-tool records of a tool library exported as JSON
(a `data` array) or a `.tools` zip of it, read with what is not read
named (`cam_tools_read`).

## Machine model

A machine (`Machine`) is JSON, kept in the user's machine library and
copied into the project with the setups that use it:

- `controller`: the dialect's id (below);
- `travel`: where the controlled point can go, in machine coordinates.
  The controlled point is the spindle's gauge line (where tool lengths are
  measured from), so a tool's tip is its length below it;
- `spindle`: minimum and maximum rpm, the spin-up wait (seconds, written
  as a dwell where the spindle command does not wait), and the nose (the
  collet nut, holder and spindle body as one cylinder: diameter and
  length up from the gauge line);
- `max_feed` and `rapid_feed` (mm/min);
- `zones`: boxes in machine coordinates the tool and the nose must not
  touch: clamps, a vise, the tool rack, a dust shoe's brackets, a 4th
  axis, the gantry's sides. A zone is a box for now; meshes of a
  modelled machine (a design of the machine itself, its bodies placed by
  its joints at the axes' positions) come with the simulation phase;
- `tool_changer` (below) and `park`, where the spindle goes at the end;
- `tool_change_z` (Tool Change Height, machine Z; empty: 0): where
  LinuxCNC, Mach3 and Mach4 go straight up to (`G53 G0 Z`) before every
  tool change and at the end (Post-processors). A little under machine
  zero, as -2 mm, keeps the spindle off the Z home switch.

The setup's optional **placement** gives the machine coordinates of
work zero as the operator sets it up. The work coordinate system places
that same zero in the design.

The **check** for an assigned milling machine reports spindle speeds
outside its range and feeds above its maximum. When the setup has a
placement, it also checks if the gauge line goes beyond its travel or if
the tool (a cylinder of its radius and length) or the nose (a cylinder
above it) enters a keep-out zone. Generate and the toolpath query report
when travel and keep-out checks are skipped because placement is
missing. Moves are sampled at most a quarter of the tool's radius apart
(1 mm at most). A rapid between operations that use the same tool
follows the posted path, up first on a rise and across first on a
descent. The check reports it on the operation that the rapid enters. At
the start and after a tool change, the first move is checked at its known
endpoint. Each finding describes the problem in words
(`"Contour 1: the tool runs into the front clamp."`) and identifies the
operation. Spatial findings also give the point for the view.

**Run alone (LK0).** Any program may be posted and run on its own, so
Generate also checks each milling operation as if it were the program's
only one: cut alone out of the setup's uncut stock (on the tools' grid,
at most 250 000 nodes; `stock::rapid_cuts_alone`, the operations on
threads), from above its first point at the safe height. A rapid that
takes the cutter into that stock is a finding of `kind` `alone`, the
first one per operation (`"Pocket 2: run on its own from uncut stock, a
rapid move takes the cutter into the stock."`, with its `move` and
`at`). It catches a retract height that is clear only after the earlier
operations, for example an operation's Top set below the stock top
(Retract Height is measured from the Top). Only Generate runs it (not
`cam_toolpaths`); `cam_simulate` with `alone` gives every such rapid
(`rapid_cuts_alone`); Simulate shows them as problems. Posting does not
block yet (the post gate will).


**MitCad's default tool libraries** (user 2026-12-14): **Milling
(metric)**, 94 tools (end mills 3F aluminium and 4F general 2-20 mm,
micro 0.5-1.5, bull nose, ball, spot drills, taps M3-M12 spiral point,
spiral flute and forming, H7 reamers, countersinks, counterbores M3-M10,
thread mills, a boring head, chamfer mills, face and shoulder mills,
T-slot cutters, engravers, a probe), and **Drills (metric)**, 57
(HSS-Co 135° 1-13 mm by 0.5 with every tap drill and clearance size,
carbide 140° 3-10). Budget-series sizes (D x flute x shank x OAL),
stick-out 4 x D (flute + 2 when longer), no holder, no brand. Each tool
has the calculator's speeds for the eight milling materials and Mild
steel 1040's as its plain speeds, for a 10,000 rpm, 7.5 kW 40-taper
machine (its notes say to recalculate for yours); counterbores, thread
mills, the boring head, T-slot cutters and the probe have none (the
calculator gives none). At start MitCad copies each into the user's
library folder once (`cam/tools/mitcad-milling-metric.json`,
`mitcad-drills-metric.json`, listed in `cam/tools/.mitcad-default-libraries`):
from then on they are the user's to change, rename or delete, never
overwritten, and a deleted one is not copied again. Tool ids
(`t-mm-em4-6`) never change, so cribs stay linked. Made from
`tools/cam-default-libraries` (`make_tables.py` writes the CSVs,
`libraries.py` the files with the speeds). `MITCAD_DEFAULT_TOOL_LIBRARIES=0`
copies nothing (the UI tests).
### The machine's table

A milling machine or router can have a `table` (optional; FX1), drawn
under the stock in Simulate. It is a picture only: no toolpath, check or
posted program depends on it, and adding or changing it leaves the
operations up to date. A lathe has none (refused).

- **Kind** (`kind`): `t_slot` (`slots` along X in the middle of the
  table, `pitch` between them, `width` of the opening), `grid_plate`
  (`pitch` of the holes, `first` the first hole from the front left
  corner, `hole_diameter`, optional `counterbore` `[diameter, depth]`),
  `bed` (a flat router bed) or `part` (the shape of a part file, FX2).
- **From a part file** (`cam_table_from_file`): a MitCad design's visible
  bodies, or a STEP, IGES, BRep, STL or OBJ file, with the axis that is
  up in the file (Z, Y or X). The table's top is the height with the most
  flat area facing up, so stops or a vise left on the table stand above
  it; its front left corner is the origin and its size is read from it.
  The shape (`file` its name, `mesh` packed as base64 binary) is kept
  with the machine, so the file is not needed again and the machine
  brings it to other designs and libraries. It is meshed for a picture:
  at most 60,000 triangles, as coarse as 1 mm while it has more than
  6,000; a part with more detail is refused.
- **Size** (`size`): length in X, width in Y, thickness.
- **Holes' names:** a letter for the column from the left and a number
  for the row from the front: A1 is the front left hole, C3 the third
  along and the third back; after Z comes AA.
- **Position** (`position`, optional): the top's front left corner in
  machine coordinates. With it and the setup's machine position
  (`placement`) the table is drawn where it is; without either it is
  centered under the stock, touching its bottom.

The query `cam_table` gives it in the setup's work coordinates. In the
app: **Edit Machine… ▸ Table**, and the player's **Display ▸ Show Table**.

### Fixtures

A milling setup can name bodies of the design as its `fixtures`
(optional; FX2): a vise, clamps, a plate with dowels, modeled for the job
or brought in from a file. They are steel:

- **Never machined.** A setup that names no bodies machines every body
  but the stock body and the fixtures; a body cannot be both.
- **Checked.** Generate and Simulate check the cutter, the shank, the
  holder (or the machine's spindle nose) against them along every move,
  rapids and cuts alike, between operations of one tool too
  (`collision::fixtures`, the exact distance of the collision check asked
  only for the triangles near each move). The first hit of each part in
  each fixture is told per operation: "Contour 1: the cutter runs into
  the fixture Vise:1." The tool is taken 0.01 mm smaller all round, so a
  cut that ends exactly on a fixture's face only touches it: facing level
  with the jaws is no hit. Ball and bull-nose ends are taken as full
  cylinders, on the safe side.
- **Only checked.** No toolpath goes round them, and adding or moving one
  leaves the toolpaths up to date and the program as it was. Posting does
  not block yet (the post gate will).
- **Gone is refused.** A setup whose fixture is no longer in the design
  is not computed until the fixture is taken out of the setup.
- **Copies of a toolpath pattern** are checked against the fixtures where
  they are in the design; the fixtures are not copied with them.

The work zero can be a point of a fixture (Work Zero's point), such as a
dowel's center. A lathe setup has no fixtures. The query `cam_fixtures`
gives them with their meshes.

### The fixture library

Fixtures of your own (FX2) are **ordinary design files** in the folder
`cam/fixtures` of the user's CAM library, each named as its file: open
one to change it, or put any design there.

- **Save as Fixture…** (a body's, several bodies' or a component's menu,
  in the view and the Browser; `cam_fixture_save`) writes the solid and
  mesh bodies there under a name, as they are and without their features.
  The design is unchanged; a fixture of that name is replaced only when
  asked.
- **Where it sits** is its file's origin. Bodies saved out of a setup
  that has them as fixtures keep their place to its stock: the origin is
  the middle of the stock's underside and the axes are the setup's. Other
  bodies keep their component's coordinates, so a vise modeled in a file
  of its own has its origin best where the stock sits, Z up.
- **Insert Fixture…** (a setup's menu; Libraries › **Fixtures**;
  `cam_fixture_insert`) copies it into the design as a component of its
  own, with its origin on the middle of the underside of the setup's
  stock and its axes along the setup's, and adds its bodies to the
  setup's Fixtures: one undo step. A copy, not a link: changing the
  library changes no job. Move it as any component; the jaws are not
  closed onto the stock. A setup that names no bodies machines every body
  that is not its own fixture, so another setup's new fixture too: the
  insert says which setups those are.

The query `cam_fixture_library` lists them, with the size and the meshes
of one. Code: `core/model/src/document/cam/fixture_library.rs`,
`core/model/src/cam/library.rs`, `app/cam/CamLibrariesDialog.cpp`.

### Speeds and feeds calculator

The calculator gives a beginner conservative starting values for wet
cutting (flood or mist): spindle speed, feed, plunge feed and, for an
operation, its stepover and step down (engine
`core/cam/src/cutting_data.rs`, model
`core/model/src/document/cam/cutting_calc.rs`, query
`cam_cutting_calculate`). It never changes anything itself: what the user
accepts is written into the tool or the operation, so a program does not
change when the table does.

- **Stock Material** on the setup (`stock_material`): Mild steel 1040,
  Alloy steel 4140, Stainless 304 and 316, Aluminium 6061 and 7075,
  Plastic (POM, nylon, PE), Softwood, Hardwood, MDF, Plywood. Left out,
  everything is as before.
  **Default Stock Material** (user 2026-12-14): right-click New Setup's
  Stock Material › Make Default (e.g. Mild steel 1040) and a new setup
  starts with it, unless the last setup has a material of its own (then
  that, as before); Back to Built-in Default clears it. Setups made
  before are not changed. Make Hole Operations makes a tool's speeds for
  it when the setup has no material, and says so.
- **A tool's speeds per material** (`cutting_data`: material, rpm, feed,
  plunge feed): an operation of a setup of that stock material takes the
  row for its empty speeds, else the tool's plain `cutting`. A row holds
  only values safe in a full-width cut (the table's chip load, never
  raised for a light stepover): every operation with the tool uses it. An
  edit that does not send the rows keeps them. In a crib a row is a value
  like the others: own, and updated from the library.
- **The machine's Spindle Power** (`spindle.power_kw`) and **Rigidity**
  (`rigidity`: router, small for Tormach-size and BT30 mills, medium for a
  Haas VF-size machine, heavy for BT50): the power check and the size of
  the suggested cuts. Not the speed: rpm and feed always come from the
  machine's own top speed and fastest feed.

The sums: rpm = Vc x 1000 / (pi D) from the table's cutting speed for the
material and the tool's material (HSS, cobalt as HSS x 1.15, carbide,
insert as carbide; carbide when not given, said), never above the
machine's top speed (the feed follows the capped speed, said in words: "1,500
rpm is the machine's top speed: this 10 mm tool runs at 47 m/min instead
of 120; the feed follows."). Feed = fz x flutes x rpm, the feed per tooth
scaled by diameter (thinner chips on small tools; wood by its own curve),
raised for a stepover under half the diameter by
1 / (2 sqrt(ae/D - (ae/D)^2)) (at most x2), never above the machine's
fastest feed. Plunge feed 30 % of the feed (50 % in wood). The stepdown
and stepover by rigidity and cut (slot, pocket, adaptive, facing; 70 % of
the stepover in 4140 and stainless), never deeper than the flutes; with a
known spindle power the stepdown is cut back to 80 % of it (the feed,
when the step down is the operation's own). Drills: carbide at 70 % of
the milling speed, HSS and HSS-Co at their own drilling speed (30 m/min
in soft steel, 23 in 4140, 10 in stainless, 40 in everything else); a
feed per turn by material and diameter, a peck by material.
Taps: a slow speed and the feed exactly the pitch times the speed
(refused when the machine can't run that slowly or that fast). Reamers:
half the drilling speed, 2.5 times its feed per turn. Spot drills: the
drilling speed, half its feed per turn. A Contour is worked
out as a slot (stock round the part may meet the full width), Rest
Machining and 3D Roughing as a pocket, finishing as a light pass. Not
worked out (said): slot, dovetail and lollipop mills, thread mills,
counterbores, boring heads, probes, lathe tools and turning.

The table is MitCad's own conservative numbers; steels with carbide at
the shop's own 150 m/min (1040) and 130 m/min (4140), stainless 100 and
85 m/min.

## Tool changers

Three kinds (`ToolChanger`):

- **Manual:** the operator changes the tool. The dialect writes its own
  manual change: grbl stops with M0 and a comment (and the operator sets
  the new tool's Z zero); grblHAL, Mach3, Mach4 and LinuxCNC write
  `T M6`, which their manual change handles (grblHAL's `$341` modes,
  the M6 macros, LinuxCNC's manual change dialog); RepRapFirmware shows a
  message box (`M291 … S2`) and selects the tool; MillenniumOS selects the
  tool and asks the operator itself; the Carvera and the Carvera Air
  write `M6 T`, which is the controller's own change either way (the
  Carvera's changer, the Air's stop at its change position, announced
  with a comment), followed by the controller's measurement of the tool;
  Estlcam names the first tool in a comment (it is in the spindle when
  the program starts) and changes every later one with `M06` after a
  comment naming it: Estlcam goes to its change position, waits for the
  operator and measures the tool when a length sensor is set up.
- **Controller:** the controller's own changer: the dialect's tool
  change command alone (`T M6`, or `T` on RepRapFirmware). A **DIY
  changer configured in the controller** is this kind: a grblHAL tool
  change macro or ATC plugin, RepRapFirmware's `tpre`/`tpost` macros,
  Mach3's or Mach4's M6 macro, a LinuxCNC M6 remap. On grbl, `T M6` is
  for a sender that handles M6.
- **Macro:** a **DIY changer driven by the program**, for controllers
  without macros (grbl) or when the program should carry the moves: a
  rack of slots (the gauge line's machine position for each tool), the
  machine Z for the moves to the rack, and two lists of G-code lines,
  `unload` (put the tool in the spindle away) and `load` (take the next).
  In the lines, `{tool}`, `{name}`, `{x}`, `{y}`, `{z}` (the slot) and
  `{safe_z}` are filled in, lengths in the program's units; an unknown
  name in braces is refused. A tool without a slot is changed by hand
  (the dialect's pause). Example for a pneumatic drawbar on an output:

  ```
  unload: G53 G0 Z{safe_z} / G53 G0 X{x} Y{y} / G53 G1 Z{z} F500 /
          M64 P0 / G4 P1 / G53 G0 Z{safe_z}
  load:   G53 G0 X{x} Y{y} / G53 G1 Z{z} F500 / M65 P0 / G4 P1 /
          G53 G0 Z{safe_z}
  ```

After any change the tool length offset follows where the dialect uses
one (`G43 H` on Mach3, Mach4 and LinuxCNC by default; grbl's and
grblHAL's `G43.1 Z` from the tool's length when the setting asks for it;
RepRapFirmware and MillenniumOS apply the tool's offsets with the tool;
the Carvera and the Carvera Air measure the tool in `M6` and set its
offset themselves, so none is written even when asked for; so does
Estlcam's `M06` with a tool length sensor, and it has no offset command).
On LinuxCNC a change by the controller's changer is followed, after its
length offset, by the **next tool selected ahead** (mitcad#3014): the
next different tool of the program in the posted order, its T word on a
line of its own (`T2 M6`, `G43 H2`, `T3`), so that a carousel gets it
ready while this one cuts; none after the last tool's change, none at a
manual change or where the program's macro loads the tools. The setup's
`post.preload_next_tool` (`false`) leaves it out; the other dialects
have no such command and refuse `true` in words.
The rack's slots and the rack itself belong in the zones, so that
operations keep clear of them; the changer's own moves are read back
from the posted program and checked, the rack's zones (those a slot is
in) excepted for them ([Simulation and checks](#simulation-and-checks)).

## Spindle assembly

The modelled machine, first phase (owner, 12.11.2026): the spindle and
what it carries, as a MitCad design, checked for collisions with the
stock, the fixtures and the keep-out zones along the toolpath
(`core/cam/src/spindle.rs`, `core/cam/src/collision/`).

- **The parts** (`SpindlePart`): the tool's flutes (the only part that
  cuts), its shank, the collet, the collet nut or a tool holder, the
  spindle's body and nose, its mount, a tool changer's moving parts on
  the spindle, any other part. Each is a solid of revolution about the
  spindle's axis where it is one (slices of cylinders and cones,
  `Frustum`), else its triangles; a part read from a mesh carries the
  mesh's deviation as a margin the check counts against it.
- **The spindle model** (`SpindleModel`) is the spindle without a tool,
  in its gauge line's frame: the axis along +Z, `z = 0` at the face a
  tool's stick-out is measured from. A machine without a modelled
  spindle has its nose as one cylinder (`SpindleModel::from_nose`). The
  **assembly** (`SpindleAssembly`) puts an operation's tool in it: the
  tool's tip at the origin, the flutes and the shank from the tool's
  definition (a drill's point and a V-bit's cone as cones, other ends at
  the full diameter, which holds a ball), the spindle raised by the
  stick-out.
- **The design:** `resources/cam/router-spindle.json` is a router
  spindle that ships with MitCad (an 80 mm body on a 40 mm nose, an ER20
  collet nut of 35 mm, a clamp mount, and a 6 mm end mill for the
  picture), built of MitCad's own features with its sizes as parameters.
  A spindle design names its components by what they are: a name with
  *nut*, *collet*, *holder*, *changer*, *mount* (or *bracket*, *clamp*),
  *spindle* (or *body*, *motor*) is that part; *tool* (or *cutter*,
  *bit*, *mill*) is the picture's tool, left out, since each operation's
  tool comes from its definition; any other name is another part on the
  spindle. `mitcad_model_api::cam_spindle::spindle_model` reads a
  design's bodies through the kernel's triangle meshes into the model; a
  body round about the axis (its box centred on the axis and reaching
  its largest radius on all four sides) becomes slices that hold its
  mesh (between two heights of the mesh, each triangle's largest radius
  stays under the line between its values there), the others keep their
  triangles.
- **Obstacles** (`Obstacle`) in the work coordinates: the stock (a box,
  or a body's mesh), fixtures (meshes: clamps, a vise, screws) and the
  machine's keep-out zones (`Obstacle::zones`, moved by the setup's
  placement).
- **The check** (`check_collisions`) sweeps every part of each
  operation's assembly along its moves: lines, arcs and helices at a
  feed, and rapids as the posts write them (up first when rising, across
  first when sinking); an operation starts above its first point at the
  safe height after a tool change (the change itself and the travel to
  there are `check_tool_changes`', below, against the stock whole), or
  where the last one ended with the same tool. The stock is taken as the
  program has cut it so far
  (`StockModel::AsCut`, the default since phase 3; [Stock
  simulation](#stock-simulation)): each move is checked against the
  stock's height map as the moves before it left it, then cuts it; the
  material over a node is a vertical column there. A part as wide as the
  cutter or wider (the shank, a nut, a holder) comes over any place
  before the cutter does, so the material the move itself cuts away is
  still there for it. The flutes may be in the stock at a feed; at a
  rapid they cut it when the simulation takes more than 0.001 mm off it.
  Conservatively (`StockModel::BeforeCut`, an option) the stock is taken
  as it is before the cut: the flutes may be in it at a feed, never at a
  rapid, except straight up (through the column the tool fills) or back
  down along a plunge the operation already cut (a drill's pecks), and
  every other part touching the stock is a collision. Every part touching
  a fixture or a zone at any speed is a collision. Touching counts.
- **The method:** the distance between a part and an obstacle as the tip
  moves is the distance from the tip to a convex set, so it changes no
  faster than the tip; the sweep of a convex piece along a line is
  convex, and its distance to a convex piece of an obstacle is found by
  Gilbert, Johnson and Keerthi's algorithm on their support functions:
  within 1e-10 of the true distance relative to it, never above it, no
  sampling. An arc is held by the triangles of its end tangents (prisms
  for a helix), refined where it comes near an obstacle until each piece
  is within the arc tolerance (0.001 mm by default) of the arc: the
  clearance on arcs is at most that below the true one, never above. A
  closed mesh's inside is found by a ray's crossings where an operation
  starts; after that, a part can only get inside through its surface.
  Boxes round the pieces skip what is farther than the smallest
  clearance found so far.
- **The result** (`CollisionReport`): the first contact of each part
  with each obstacle in an operation, in the program's order, with a
  message in words (`"Pocket 1: the collet nut runs into the stock."`,
  `"Pocket 1: a rapid move takes the cutter into the stock."`), the
  operation's and the move's index, the move's line in the posted program
  (`post_with_lines` gives each move's lines; `set_lines` fills them in),
  the part, the obstacle's index and the tip's position; and the
  smallest clearance of the program (0 with a collision) with its place.

## Operations

All operations work in the work coordinates, Z up, from planar outlines
(`Contour`: vertices with bulges, lines and arcs; `Region`: an outline
with islands); 2D Chamfer also along a sloped edge chain, an outline with
a height at each vertex (below). Heights: `top` and `bottom` of the cut, `step_down`
(passes of equal depth, at most the step, the last exactly at the bottom;
a depth within the position tolerance, 0.000001 mm, over a whole number
of steps is that many passes, not one more, mitcad#3011), `clearance` (rapids between
features) and `retract` (rapids end here before a plunge). Flat-bottomed
tools only (flat, bull nose) for the wall operations, but for Contour on
the line, which also takes a V-bit (an engraving cutter or a chamfer
mill: its tip traces the outline, mitcad#2589; outside and inside refuse
it); the step down must fit the flutes and the depth the stick-out.

- **Facing:** rows back and forth along X across a rectangle, edge to
  edge with the tool's center on each edge, turning outside it; stepover
  60 % of the diameter by default.
- **Contour:** outside or inside closed outlines, or on the line (open
  outlines too, cut back and forth). An open outline cut outside or
  inside runs beside it (mitcad#3016): outside away from the part, inside
  on its side, whichever way it was picked, the same direction at every
  depth, optionally run on past its ends by the Tangential Extension.
  Cut outside, the extension's straight runs and the lead arcs are
  checked against the part itself (mitcad#3079): the setup's bodies cut
  level just above the top and each depth of the cut, the tool's radius
  plus the stock to leave kept from their outlines at the depth it runs
  at and above (0.01 mm allowed), and against the operation's outlines as
  before. One that would cut into the part fails Generate in words ("The
  tangential extension runs into the part; make it shorter.", "A lead in
  or out runs into the part; make its radius or length smaller."), the
  place where it would first cut in given as the error's place (a
  point), which the view paints while the pointer is over Generate's or
  Simulate's message (mitcad#3273; a turning finish refused at an
  undercut too deep likewise). Cut
  inside (on the part's side, through the bodies by choice) only the
  operation's outlines are checked.
  Outside outlines are offset together
  as one shape, so parts closer than the tool's diameter are not gouged
  (their offsets merge). Climb milling by default for an M3 spindle
  (outside clockwise, inside counter-clockwise); conventional reverses.
  Stock to leave for a finishing pass. Each closed outline can be cut on
  its own side (mitcad#3018): a flipped outline is cut on the other side
  of its line from the operation's Side, so one Contour cuts a part's
  exterior outside and an opening in it inside. The outlines cut outside
  still grow together as one shape, each one cut inside shrinks on its
  own; leads and helix entries keep to each outline's own waste. An open
  outline cut beside the line is flipped the same way (mitcad#3045): two
  open edges of one Contour are cut one away from the part and the other
  on its side, each with its leads and extension on its own cut side,
  and the panel's arrow on each says so. A flip follows its outline, not
  its number, when the picks change.
- **2D Chamfer:** a chamfer mill (or an engraving cutter: a V-bit) breaks
  the top edge of walls in one pass, its cone lying on the chamfer face.
  The picks are Contour's (edges, faces, sketch profiles and curves),
  cut Outside (a boss) or Inside (a hole), each outline flipped to its
  other side as a Contour's, each at its own height (the edge's), with
  Contour's leads and Tangential Extension. With the tool's half angle
  *a* (a 90-degree tool cuts a 45-degree chamfer), its tip's radius
  *rt*, the **Chamfer Width** *w* (across, from the edge; 0.5 mm when
  left out) and the **Chamfer Tip Offset** *t* (how far the tip goes
  below the chamfer, so that a sharp tip does not cut it; 0.5 mm when
  left out with a sharp tip, 0 with a flat one), the tip runs
  `w / tan(a) + t` below the edge and the tool's center `rt + t tan(a)`
  from it on the waste side. A chamfer wider than the cone takes (with
  that offset), deeper than the flutes, or with a tool that is no V-bit
  is refused in words. Before anything is cut the cone and the shank
  are checked against the setup's bodies, cut level at heights from just
  above the tip up as far as the tool sticks out: below the edge the
  part may touch the cone only where the chamfer itself takes it off
  (the wall and, within the chamfer's reach, the part's own side of it:
  the corners at an open edge's ends, a wall thinner than the chamfer),
  everything else, and all of the part above the edge, is kept the
  cone's radius at that height plus the **Chamfer Clearance** away (0
  when left out), and the tip may not stand in material; else Generate
  fails in words ("The chamfer mill would cut into the part beside the
  chamfer. ...", "The tip of the chamfer mill would go into the part
  below the chamfer. ...") with the place. It has no Bottom, Stepdown,
  Stock to Leave or ramp entry: it comes down beside the edge at the
  plunge feed.

  **Along a sloped edge chain** (mitcad#4157): picked edges that chain
  into an outline whose height varies along it (a wall's top edge up a
  ramp, a line and an ellipse rising from Z14 to Z20) are chamfered too,
  each such chain on its own after the level outlines; Contour and the
  other operations still refuse edges that are not level with the work
  plane, and edges that meet in plan at different heights are refused
  ("Edges of the operation meet at different heights: ..."). The model
  passes the chain's height at each of its vertices (`ChamferEdge`'s
  `heights`, the height varying linearly along each segment, `top` the
  highest), and finds its part side halfway along its longest segment at
  that height. The tool's center runs beside the chain in plan as on a
  level edge (Contour's offset, leads and extension), and its tip follows
  the edge's height at the edge's point nearest it, less the chamfer's
  depth there: the planar path's cut is lifted onto the slope as lines at
  most 0.1 mm apart, straight runs joined again within 0.1 µm. Along a
  slope the cone, coming from lower down the edge, sweeps wider across
  the edge than its radius at the edge's height: with the edge rising
  *s* per millimetre of plan and `k = s tan(a)`, the cones swept along a
  straight edge reach `1 / sqrt(1 - k^2)` times their radius across it.
  So the cone's radius at the edge is made `(rt + t tan(a) + w) sqrt(1 -
  k^2)` and the tip that much higher, and the chamfer is *w* wide across
  the edge on a face level across it (down the wall it is a few hundredths
  shallower than on a level edge: about 0.97 *w* / tan(*a*) at a slope of
  1 in 4 with a 90-degree tool). *k* is the edge's slope at each point
  (the mean of the pieces beside it), so a chain that curves up to level
  (the ellipse) gets the full depth where it levels out. An edge rising as
  steeply as the cone's flank or more ("The edge rises as steeply as the
  chamfer mill's cone or more: ...") or so steeply that the cone's radius
  at the edge falls to the center's offset ("The edge rises too steeply
  for so narrow a chamfer: ...") is refused with the place. The cone is
  checked as on a level edge, at heights from below the chain's lowest
  tip up through its highest point at most a quarter of the chamfer's
  depth apart (at most 160 of them), up the shank as far as the tool
  sticks out from the lowest tip, each tool position with its own tip's
  height, the part's outlines looked at only near the path. What the
  chamfer itself may take off is measured from the edge's point nearest
  each point of the part: below that point's height as on a level edge
  (the cone's reach widened by the slope); a face beside the edge rising
  across it under the line of the cone's flank through the edge, within
  twice the chamfer's width of the edge; and past an open chain's end,
  not on its waste side, where the chamfer runs out (a wall going on
  level past the chain's top: the cone at the end reaches along it as far
  as `sqrt(r^2 - offset^2)`). "Not on its waste side" allows 15 degrees
  toward it from the chain's way at its end: a chain's last piece may be
  a chord of a curve read as points (the reported design's ellipse along a
  rounding of radius 2 ends a few degrees off its own way, so the wall
  going on straight past it looked 0.012 mm into the waste side 0.19 mm
  past the end, more than the 0.01 mm tolerance), and a wall may go on
  round a rounding past the end. Everything else is kept the cone's radius
  (plus the Chamfer Clearance where it lies above the edge or on the waste
  side) away, and the tip may not stand in material. Level outlines are
  checked as before. The panel's arrow of a sloped chain stands at its
  height halfway along its longest segment. Tests:
  `core/cam/src/ops/chamfer_slope_tests.rs` (a rebuilt ramp: the tip
  along the slope, the width the cone sweeps in the path and in the stock
  simulation, the ramp as its own chamfer and the run-out past its end,
  a wall, a rib, a block past the end and a floor refused, the steep
  refusals, level and sloped edges together, the JSON),
  `core/model-tests/cam/src/chamfer_2d_tests.rs` (a sloped chain through
  the API on the mock kernel; the part above a sinking edge refused;
  Contour still refusing it) and `cli.cam_sloped_chamfer_reported` (the
  reporter's design of MitCad Cloud report #1463: the chain's 0.5 mm
  toolpath and the simulation cutting the part only at the chamfer).
- **Pocket (offset):** loops at equal offsets from the walls and
  islands, from the middle outwards, each cutting at most the stepover;
  the last loop is the wall's. A pocket that falls into parts (a waist
  narrower than the tool) is cleared part by part. Loops are joined by a
  feed move at the floor when the link is short (two stepovers) and
  stays inside the pocket; otherwise the tool goes up to the retract
  height (nothing inside the pocket stands above the top) and over. It
  comes in and leaves at the clearance height. Coverage
  (mitcad#2591): loops a stepover apart leave a flat floor while the
  stepover is at most the width the tool's end cuts flat (`flat_width`:
  a flat end mill's diameter, a bull nose's diameter less twice its corner
  radius; wider loops leave ridges up to the corner radius high), and at a
  corner of angle *a* they are `stepover / sin(a/2)` apart along its
  bisector, so the default stepover (40 % of that width) clears corners
  down to about 47 degrees; when no further loop fits, loops at a quarter
  of that width follow until the middle is reached. A stepover wider than
  the flat is refused in words that give the width, and a bull nose whose
  corner radius is its whole radius is refused like a ball end mill (for
  adaptive clearing too). The walls and islands keep the tool's outside
  radius and the stock to leave. The entry is the operation's (below).
  Islands that overlap (mitcad#5747: raised lettering whose strokes come
  as outlines of their own, the arm of a y laid over its stem) are made
  one before the offsets (`ops/pocket_islands.rs`, `offset_shape`): the
  offsets grow each island by itself, so the loops round one stroke ran
  on through the other. Islands whose outlines cross become the outline
  of the area they cover together, an island inside another's outline is
  part of it, and the floor such islands close in between them (a counter
  of overlapping strokes) stays an area to clear, an island standing on it
  an island there. Regions are nested by whole outlines
  (`outline::regions`, `Contour::encloses`): an outline is inside another
  only when all of it is, so an overlapping stroke stays an island
  whichever of its points lies in its neighbour. The finished offset
  toolpath (Order by Depth too; not adaptive clearing nor Stock Contours,
  which keep their own checks) is then checked as the tool will cut it
  (`check_clearance`): below the pocket's top every point of its lines,
  arcs and links stays inside the region and the tool's radius plus the
  stock to leave (less 0.01 mm) from every wall and island as given, and
  no rapid move runs sideways below the top or down into it. A toolpath
  that does not keep to that is refused in words at the first such
  place, which the view shows; no toolpath is issued, so the preview,
  Simulate and the post never get it.
  MitCad's own Text gives no such islands (mitcad#5770): the sketch
  merges a glyph's overlapping strokes into the outline the font fills
  (mitcad#3465), so each letter is one outline at every stage, the font's
  contour, the sketch's region, the extruded letter's edges on the floor
  (`face_boundary`) and the CAM outlines (`outline::chains`,
  `outline::regions`); in the default font (the bundled Droid Sans) the y
  is one contour, its fork and curved tail included. Overlapping islands
  come from outlines drawn or imported as overlapping strokes. The CLI
  test `cli.cam_pocket_text_plaque_5770`
  (`tools/cli/cam-pocket-text-plaque-test.py`) follows a y of the default
  font through these stages on the geometry kernel, and checks Pockets of
  the floor round "Lyziko" (Order by Depth too) against the letters as the
  font draws them, the posted program against the preview, Simulate, the
  post with the gate on, and a refused Pocket (an end mill too large for
  the o's counter) that leaves no program to post; the engine's
  `ops::pocket::font_y_5770_tests` pocket round that y's one outline at
  text heights of 8 to 20 mm with end mills of 1 to 6 mm, every one to
  be made; a refusal lists each pocket refused and what the offsets made
  of the y and its neighbours at the rings cut. That engine test found
  pockets refused where the ring of the letter beside the y ran on into
  it. The letter's curves reach the offsets sampled into pieces a few
  micrometres long, thousands of them bending inward by a hair each;
  where such a curve bends about as sharply as a ring is far from it, the
  offset of each piece comes back on itself by less than the offsets'
  position tolerance, which can lose a stretch of the y's own ring. The
  offsets now take such runs of straight
  pieces in as few pieces as keep every point within 1 µm (a tenth of the
  clearance check's tolerance, which still measures against the outlines
  as given); arcs, and outlines with nothing to leave out, are taken as
  they are. A pass round such a curve may so come up to 1 µm nearer the
  outline as given than the tool's radius: where a curve bulges outward,
  the fewer pieces cut across inside it. With that, pockets were still
  refused where a ring's distance from the y came just past the tightest
  bend of the upper curve of its tail (168 font units, 0.66 mm at 8 mm
  text): there the offset of the curve folds back on itself by a hair,
  and the offsets' own step left out every stretch of the ring holding
  such a fold, here the y's whole ring, so the rings of the L and the z
  ran on through it. Pocket's rings now cut each outline's offset where
  it crosses itself, folds included, and keep every stretch whose points
  are all the ring's distance from the outline (within the offsets' own
  distance tolerance, 0.1 µm) and that does not cross it; a fold too
  small to be cut off stays inside its stretch, less than that from the
  ring. Beside a fold the offset's pieces are a few micrometres long, and
  two such pieces crossing at a small angle count as parallel for the
  offsets' own intersection, and two side by side a micrometre apart as
  overlapping: the crossing that closes the fold off was not found, false
  cuts ended the ring's stretches inside the fold, and the ring was left
  out with it (the y's tail; the
  counter of an o at 16 mm text with a 3 mm end mill, where pieces of
  uneven length fold the offset by a micrometre). The ring step finds
  where two straight pieces cross by which side of each other their ends
  lie on, whatever their length. The stretches kept are joined into loops: a fold within that
  tolerance keeps stretches of its own, so a stretch that ends where
  nothing goes on is left out first, and a fold's own small loop is
  taken out of the ring and dropped. An outline
  whose offset does not fold is offset as before.
- **Drilling:** points, nearest first, in one go, in pecks back to the
  retract height or in pecks that back off 0.5 mm to break the chip,
  written out as moves and recorded as one drilling cycle that a post
  writes as a canned cycle when asked (below).

For new milling operations, **Bottom** set to Auto follows a common
selected floor in Contour or a common identifiable blind-hole depth in
Drill. An Outside Contour of the stock outline or a body's exterior top
outline cuts to stock bottom. An Inside or Outside Contour on picked
edges only takes the depth of the opening beside them (mitcad#3015):
just beside each edge one side is open (a slot, a hole, the waste round
the part) and the other is the part; straight down from the open side
the tool meets a level floor (its height) or nothing (a cut through
the part: the stock bottom). An edge with the part on both sides lies
on a floor itself, so the lower edges of a pocket or slot give its
depth too. The edges are looked at in several places along their
length, on every picked body; all must give the same depth. Edges at
different depths, a floor that steps or slopes under them, a fillet at
the foot of the wall, or an opening on the side the contour does not
cut are refused in words. When the picks do not establish a depth,
enter a **Bottom** to generate or post the operation. An entered value
takes precedence, including for a through-cut. Older saved Contour and
Drill operations keep their stock-bottom behavior. Edit the operation
and select **Use Picks to Resolve Bottom** to switch to the new Auto
behavior. While **Bottom** is empty, the panel shows the depth the
operation will cut to, such as `Auto (-4 mm)` for a pocket's floor or
`Auto (-10 mm)` for a cut-out (a saved operation's stock bottom until it
is switched), and `Auto` alone when the picks give no depth.

The other empty fields show their values the same way (mitcad#2813, the
query `cam_operation_auto`, which also gives Bottom for every milling
operation): *Auto (−4 mm)*, *Auto (2.4 mm)*, *Auto (18000)*,
in the design's unit, with where the value comes from as the field's
tooltip (*Auto: the picked floor*, *Auto: 40 % of the width the tool's
end cuts flat*). The values come from the code the toolpath is computed
with and follow the setup, the tool, the picks and the values typed;
a field that cannot be worked out yet (Bottom with nothing picked) says
plain *Auto*. A pocket whose regions lie at different depths shows their
range (*Auto (−8 mm to −4 mm by region)*): each region is cut to its own
floor.

**Notes (B4):** every milling operation's dialog ends with *Notes*, a
few lines of the machinist's own ("check the clamp before this", "deburr
by hand after"). They are kept with the operation (`notes`, left out of
the file when empty), written in the program as one comment line each
after the operation's name (empty lines skipped; nothing where the post's
comments are off), and changing them does not make the toolpath out of
date. Turning operations have none yet (lathe programs stay as they
were).

**Heights in the view (2026-12-12):** while a milling operation's dialog
is open, its Clearance, Retract, Feed Height, Top and Bottom are drawn
as faint planes the size of the stock, each with an arrow handle that
drags it (the field takes the dragged value; an empty field's handle
sits at the automatic value). The plane of the field being typed in is
drawn darker. Beside each height a **Pick** box: ticked, the next click
in the view on a vertex, a sketch point, an edge level with the work
plane or a flat face level with it gives that height its Z from the work
zero (query `cam_height_of`), and the box unticks; anything sloped or
upright is refused in a note under the heights, which otherwise says how
to pick. Lathe setups have neither.

**The holes lit in the view (2026-12-13):** while a Drill dialog is open
on a milling setup, every hole `cam_holes` finds that a tool reaches from
the setup's side (not a boss, not one under a ledge) is drawn as a disc
at its top, as wide as its widest step (a counterbore's), in one colour
per group of alike holes (the eight colours of the components' palette,
repeated past eight groups). The
holes this drilling drills, picked or added by its Hole Selection, are
filled strongly; the others faintly, so Same Diameter or a Diameter
Range shows at a glance what it takes and what it leaves. A hole whose
top the kernel cannot test (`open` null) is drawn faint, never added.
Nothing is changed: a picture only. Lathe setups have none.

**Fix buttons (idea A1, 2026-12-13):** where a refusal has one sure fix,
the panel offers it as a button under the refusal, and nothing changes
until it is clicked. Drill: Hole Selection that finds a blind hole too
shallow for the Bottom offers **Use Bottom -5 mm**, the deepest Bottom
that keeps the drill's tip in every found blind hole (rounded up to 0.01
mm, never deeper). The drilling has one Bottom: its through holes are then
drilled to it too; for both depths, two drillings or Only Same Hole Depth.
Heights (every milling operation): the panel checks its own heights, typed
or automatic, and names a conflict under the heights with its fix: a
Retract under the Top (**Use Retract** at the Top), a Clearance under the
Retract (**Use Clearance** at the Retract), a Feed Height over the Retract
(**Clear Feed Height**, which then follows the Retract) or under the Top
(**Use Feed Height** at the Top).
Patterns: a Spacing typed closer than the stock is wide (the copies' stock
overlaps) gets **Use Automatic Spacing**, which clears it to the automatic
spacing, the stock's size plus 10 mm.

**Post some copies of a pattern (idea B3, 2026-12-13):** Post Process has
a **Pattern Copies** field when the setup has a toolpath pattern (empty:
all). "3" posts copy 3 only, "3, 4" those two, numbered as Skipped Copies
counts them (to cut one part again after a broken tool). The other copies
are skipped for that post alone, the setup is unchanged, and the program's
name says so ("Setup 1 - copy 3 only"). The post gate still checks the
whole setup.

**Sort by Tool says the time it saves (idea A4, 2026-12-13):** besides the
tool changes before and after, the status line says how much shorter the
program's moves are ("About 1 min 14 s less per run"), from the timeline
before and after (every pattern copy counted). Tool changes count 0 s
until a machine gives their time, so the line says "moves only".
`cam_setup_sort_by_tool` gives `seconds_before` and `seconds_after`.

**Finish and Generate (idea C3, 2026-12-13):** a milling or turning
operation's dialog has **Generate**, **Finish** and **Cancel**. Finish
(Enter) saves and closes, as OK did: the operation stays out of date until
it is generated. Generate saves, computes this operation's toolpath now
(with every earlier operation of the setup, which it may follow; kept
toolpaths cost nothing) and closes; on a lathe setup the whole setup. An
operation row's **Generate** in the Browser computes that operation (or
the selected ones of that setup) the same way; the setup's row and the
ribbon still generate whole setups. The later operations are not computed:
those that follow the changed one go out of date. The checks of such a
Generate see that part of the program only; Simulate and Post Process
check the whole setup.

**Operation panel sections (2026-12-13):** a milling operation's dialog is
in sections, in the order an operation is set up: (setup and name),
**Geometry**, **Tool**, **Feeds and speeds**, **Depths**, **Passes**,
**Drilling**, **Tabs**, **Entry**, **Heights**, **Linking**, **Spindle and
coolant**, **More**. Feeds and speeds, Entry, Heights (not on Drill),
Linking, Spindle and coolant and More start folded, each with a line of
what it holds ("6000 rpm · 900 mm/min · plunge 300 mm/min (from the
tool)", "Clearance 15 mm · Retract 5 mm"); Tabs is folded while Holding
Tabs is off. A section opened or folded by a click stays so the next time
(the user's settings; Tabs is never remembered); an error under a folded
section's field opens it. A heading shows while any row of its section
shows. Only the order and folding changed: the same fields, values and
defaults.

**The tool in the operation tree (2026-12-12):** under each operation in
the browser a row with its tool, `T3 6 mm flat end mill` (from
`cam_setups`' operation `tool_name`), so the tools are seen without
opening the operations; a double-click opens the operation; the warning
colour where the machine has no such tool or its crib changed.

**Shop numbers and coolant (calculator C1, 2026-12-13).** The shop's own
numbers live in one file shared by every machine, `cam/cutting-data.json`
in the user's CAM library folder (`cam_cutting_data`,
`cam_cutting_data_put`): per material, end mill speed and chip load at 10
mm (carbide and HSS), drill speed and feed per revolution at a 10 mm
drill (carbide and HSS/HSS-Co), tap speed. Each number given replaces the
table's; the answer says `shop` when one was used. The file also keeps the
materials offered on mills (8 by default) and on routers (6). An
operation's own Coolant slows steel and stainless: Mist 0.9 of the speed,
Air or no coolant 0.8 (said in a note); flood is the table's. A tool's row
is worked out with flood.

The **Cutting Data** tab of the Libraries window (the last tab) edits the
file: Materials for Milling or Router, one row per material on that list,
a column per number. A grey number is MitCad's; typing a number makes it
the shop's (bold); emptying a cell or Reset to MitCad's Numbers (the
row's menu) takes MitCad's again. Add Material… puts another material on
the list, Remove from List takes one off. Save writes the file (refused
in words when another save came in since it was opened). The Stock
Material pickers (New Setup, the operation's Feeds and speeds) offer the
list of the setup's machine (the router list on a machine whose rigidity
is Router), and a material already chosen even when it is not on the list.
Calculate… ends its line with "(shop numbers)" when one was used.

**Feed per Rev on Drill (calculator S3b).** A drilling drills at its
Plunge Feed per Minute, so on a milling setup its panel shows **Feed per
Rev** beside it (the plunge feed over the spindle speed) and hides Feed
per Minute (it plays no part in drilling; its value is kept). Typing a
feed per rev sets the plunge feed from the spindle speed, rounded down to
a whole mm/min, and a new spindle speed keeps the feed per rev; only the
feed per minute is stored, so programs are as before. A feed per rev over
5 mm (a slip such as "0.15 m") sets nothing.

**New Setup like the last one (idea C5, 2026-12-13).** A new setup starts
with the last setup's machine, stock margins (when its stock is around the
bodies), stock material, work zero box point, orientation and flips, safe
height, program units, controller and probing; not what belongs to the
part or the station (name, bodies, fixtures, picked points and axes, the
machine position, the work offset, manual G-code), nor a lathe's own
settings. Everything can be changed before OK. Program units: the last
setup's units carry over when it chose them, Millimeters as well as
Inches (mitcad#5152: in a design in inches, a setup set to Millimeters is
followed by a new setup in Millimeters). A setup records the choice:
`post.units` is stored, and reported by `cam_setups`, only when it was
given (the panel always gives it; a `cam_setup_add` without it does not),
and a setup without it posts in millimetres. When the last setup chose
none, the new setup takes the units the design's length unit gives
(mitcad#3314: Inches in a design in inches or feet). Files of earlier
versions wrote the units of every setup, so theirs read as chosen.

**Copy and Paste of operations (idea C2, 2026-12-13).** An operation row's
**Copy** keeps the operations chosen (selected with it in its setup, else
it alone); a setup row's **Paste Operations** puts copies of them last in
that setup, an operation row's **Paste After** right after it. Each copy
keeps its values and picks and gets the next free name; copies into
another setup are checked as a move there is (the tool on that setup's
machine). One undo step for the whole paste. Within one design; between
designs comes with templates (C1), which match the tools.

**New Operation After (idea C9, 2026-12-13).** A milling operation row's
**New Operation After ▸** (Facing, Contour, Pocket, Adaptive Clearing,
Rest Machining, Drill, 2D Chamfer) opens that kind's panel with the
operation's setup, its tool where the new kind takes it, and its picks
with their Top and Bottom where they are the same kind of thing (a
drilling's points to a drilling; outlines, edges and faces between the
others). Finish puts the new operation right after it.

**Copy Settings From (idea C10, 2026-12-13).** In the More section of a
milling operation's dialog, **Copy Settings From** (another operation of
the setup) and **Copy** take that operation's feeds and speeds, heights,
spindle direction and coolant as its fields have them: a number, an
expression, or empty (Auto). No picks, tool or depths. A drilling's
hidden Feed per Minute is left as it is.

**Fixed-size stock (idea I6a, 2026-12-14).** New Setup's Stock has
**Fixed size** on a mill: the bought size (Size X, Y, Z along the work
axes) and a **Top Offset**, how far the bodies' top is under the stock's
top (0: flush). The bodies are centred across. A stock the bodies do not
fit in is refused in words, with the size it needs. A new setup like the
last one takes its fixed size too. A lathe's stock stays a bar. Round bar
stock (upright and lying) comes later.

**Facing options (idea I2, 2026-12-14).** Facing's **Rows** run **Along
X** (as before), **Along Y**, or **Along the Long Side** of the area faced
(fewer turns). **One Way** cuts every row the same way: after each row
the tool rises to the retract height, goes back above the faced area and
comes down again beside it. With neither set, programs are as before.
Adaptive facing (loops) ignores both. Not yet: rows at any angle, a picked
area, a finish pass.

**Chamfer Diameter on Drill (idea I7, 2026-12-14).** A drilling with a
spot drill, chamfer mill or countersink shows **Chamfer Diameter** under
Depths: how wide the chamfer is at the Top. Once typed (Tab or Enter) it
sets the Bottom from the tool's included angle and tip: depth = (chamfer -
tip) / 2 / tan(angle / 2). A chamfer no wider than the tip, or wider than
the tool, is refused under the field and sets nothing. Feed per Rev (S3b)
too now takes effect once typed in full.
A drilling (every cycle) drills at its Plunge Feed: with no Feed per
Minute of its own or its tool's (hidden on a mill's drilling) it takes
the plunge feed, where it used to refuse "Set the operation's feed"
(user's bug 2026-12-14); what posted before posts the same.
The field is not saved (the drilling keeps its Bottom): left empty it
shows the chamfer the Bottom cuts now, "Auto (2 mm)", and Finish takes it
(user's bug 2026-12-14: an edited Spot's empty field refused Finish).

**Hole Order (idea I14, 2026-12-14).** A drilling on a mill drills its
holes **Nearest First** (from the work zero, as always), **In Rows**
(along X from the lowest Y, each row the other way; holes within 0.5 mm
in Y are one row) or **As Picked**. Kind drill `order` (`rows`, `picked`;
left out: nearest). The moves between holes are checked as before (B1).

**Holder clearance (idea HA1, 2026-12-14).** Simulate's check of the
shank, the holder and the spindle against the stock as cut (S5-2), and so
Post Process's gate, counts the holder (or the spindle nose) coming
within **1 mm** of the stock as a problem: "Pocket 1: the collet nut comes
within 1 mm of the stock." The shank is held to a touch only, as before:
it is drawn as wide as the cutter, so a clearance flags every cut near the
flutes' full length. Engine `CollisionOptions.shank_clearance` /
`holder_clearance` (mm; 0 by default). Fixed for now, not per tool.

**Same Thread (idea C6, 2026-12-14).** Drill's Selection Mode has **Same
Thread**: every hole tapped like a picked hole (its Hole feature's thread,
`M6x1 - 6H`), whatever its drawn bore, so a plain hole of the same
diameter is left out. Refused when no picked hole has a thread. Kind drill
`holes.mode` `same_thread`.

**The setup's tools first (idea C7, 2026-12-14).** An operation panel's
Tool list shows the tools the setup's operations already cut with first,
then a line, then the machine's other tools that fit.

**User's morning list (2026-12-14).** A new milling operation's Coolant
starts at **Flood**, and Coolant is the first row of Feeds and speeds,
over Calculate…, so the calculator takes it (saved operations keep
theirs). A **Fixed size** stock has **X Offset** and **Y Offset** (the
stock's centre moved from the bodies' centre; refused when the bodies then
stick out), and starts from the box Around the bodies gives when chosen.
Calculate… on a Drill no longer leaves the hidden Feed per Minute
unreadable ("check the value"). The holes of a setup are found once per
revision, so a drilling's panel with many holes picked stays quick.

**Paste into another open design (idea C2, user 2026-12-14).** Copied
operations paste into a setup of another open design too: each keeps its
settings; its tool is the same cutter of that setup's machine (shape,
diameter, flutes' length; one in the same holder first, another holder
said so), else the tool is copied into that machine, with
a new number when its own is taken there (said so). The picks stay behind
(they are the other part's): pick the geometry of the pasted operations.

**Copy and Paste of a whole setup (C2b, user 2026-12-14).** A setup's
right-click has **Copy**; **Paste Setup** (on a setup's or the CAM
folder's right-click) makes it a new setup, "Setup 2 (copy)". In the same
design it is the whole setup with copies of its operations. In another
open design its bodies, fixtures and work zero stay behind (they are the
other part's): its panel opens to choose them; its machine comes with it
when that design has none of its id, else the operations' tools are found
or added as for operations. Patterns and manual code are not copied (they
name the operations; said so). In the Browser, **Ctrl+C** and **Ctrl+V**
on a CAM row do what its right-click's Copy and Paste do (the menus show
the keys).

**The drill for the holes (hole recognition HR1a, user 2026-12-14).**
`cam_holes` with `tool_search` (`smaller`, `larger`, `skip`) answers
`tool`: the drill the drilling's holes call for, from this setup's tools,
the machine's others, its crib and the user's tool libraries (`skip`
names the places left out: `setup`, `machine`, `crib`, `user/<file>`).
A drill from the holes' diameter less Smaller by up to (0.1 mm) to the
diameter wins, the largest; else one up to Larger by up to (0.5 mm)
larger, the smallest, as `oversize`; never larger for tapped holes,
whose drill is the tap drill (major less pitch, up to 0.1 mm over: an
M8 gets 6.8). Its flutes reach the deepest hole with the point and the
Break-Through Depth. Several: the setup's, the machine's, the crib's,
the libraries' in order, then the shortest. An in-range pick names the
larger drill there is (`also`); in-range drills too short come as
`short`; none: `make` (the diameter and flute length needed). Holes of
several diameters get none.

**Accept Oversize (HR1b).** A drilling whose drill is larger than its
holes (a plain hole's diameter; a tapped hole's tap drill and 0.1 mm)
comes with a warning in `cam_post`'s `warnings`: the program is written
as before and the app says it after writing; it never holds the post.
The drilling's **Accept Oversize** (`oversize_ok`) says it is meant
(clearance holes) and ends the warning.

**The Drill panel's suggested tool (HR1c).** Under the Tool, a line
says the drill the holes call for ("Suggested: T6 Ø6.8 drill for the 2
M8x1.25 - 6H holes (tap drill Ø6.75)"), with **Use T6**, **Add the
Crib's T7** or **Add from <library>…** (the library's tools of that
diameter), and **Search…** (the places looked in, ticked; kept for every
design). Without a fitting drill: **Make This Tool** puts a drill of the
holes' diameter with long enough flutes in the machine (its lengths and
holder to check), or **Pick a Tool…**. A drill larger than plain holes
of one diameter is a warning there, with **Accept Oversize**. A new
drilling takes the suggested drill while its tool is still the one put
in, and only from the setup or the machine; a saved drilling's tool is
never changed. More: **Suggest Tool from Holes** (on; the off switch),
**Smaller by up to** (0.1 mm) and **Larger by up to** (0.5 mm).

### Make Hole Operations

**Make Hole Operations…** (hole recognition HR2, user 2026-12-14) on a
mill setup's right-click, and on a Drill panel whose holes have several
sizes (with its Diameter Range), lists the setup's holes in groups (as
`cam_holes`' `groups`: size or thread, depth, end, top), each with the
drill HR1's rule picks for it (a tapped group its tap drill, major less
pitch) and a tick. Partial holes, holes not open from the setup's side
and holes larger than any drill (past 20 mm and the largest drill
searched: "use a Pocket or a Bore") are listed, not ticked. A group's
drill can be any of the machine's drills instead.

**Make Operations** adds, in one undo step: the tools not in the machine
(the crib's or a library's as they are; with none fitting, one made to
the holes, named "(made, check)"; a tool without speeds gets the
calculator's for the setup's Stock Material, or the default Stock
Material, none without either), one **Spot** for the ticked
holes at each top (Spot Drill First, on; the cone to the Spot Diameter,
the smallest drill's by default, so no hole gets a chamfer: chamfers are
cut with the part's other chamfers; a spot drill at hand first, then a
chamfer mill at hand, then the libraries'), then one **Drill** a group
in tool order. Each Drill keeps its group by its Hole Selection (Same
Diameter, or Same Thread when tapped, with Only Same Hole Depth and Only
Same Z Top), so a model change updates it; groups its rule cannot tell
apart (a counterbored hole and a plain one of its drill) are one Drill;
a group like a ticked one but unticked makes that Drill take its holes
as picked. Its Bottom is the holes' wall bottom; through holes and holes
ending in a drill point get Drill Tip Through Bottom, a flat blind hole
is drilled to its floor. Then the setup is generated. Tapping and
counterbores come later (H3, H7). The `cam_hole_plan` query (`setup`,
`min`, `max`, `tool_search`, `spot`, `spot_diameter`, `skip_groups`,
`tools` [{group, tool}], `spot_tool`) gives `rows`, `spot`, `tools` and
`operations` ready for `cam_tool_put` and `cam_operation_add`.

The tools' flutes reach from the stock top (mitcad#5406): the Spot and
the Drills set no Top, so Generate measures their depth from the stock
top, and where the holes' top is under it (stock left on top, not faced
yet) the flutes need that much more. A drill whose flutes reach only from
the holes' top is passed over for one that reaches, or one is made; so
is a spot drill, and the summary names it ("T4 has 3 mm of flute, the
spot needs 3.5 mm from the stock top, 1 mm over the holes' top"). A Spot
Tool chosen too short leaves the Spot out and says so, rather than a Spot
that fails Generate. The Spot Diameter and the spot's depth stay as they
are.

### Setup sheet

**Setup Sheet…** on a setup's right-click (idea A9) saves the setup's
sheet for the operator as one HTML page (named for the design and the
setup, in the export folder) and opens it in the browser to print. The
`cam_setup_sheet` query (`setup`, `design`) gives `{title, html}`: the
machine, the work offset and work zero, the stock and its top, the
material, the cycle time and tool changes; the tools in the order they
are loaded with diameter, stick-out, flute length, holder, the
operations they cut and their time; the operations with tool, speed,
time and notes (as text). It is built from the setup's timeline, so it
says what the posted program does; a setup that does not post gives
the post's message instead.

**New Operation on a setup's row (HR0, user 2026-12-14).** A setup's
right-click has **New Operation ▸** the ribbon's operations (milling ones
on a mill setup, turning ones on a lathe setup), with their names and
icons: the new operation goes into that setup, last, whichever setup was
current. An operation's **New Operation After ▸** lists the same milling
operations (now with the 3D ones), Router Edge apart.

### Entries, tabs and leads

- **Entry** (`Entry`, contours, pockets, adaptive clearing, rest
  clean-up): `plunge` (straight down, a center-cutting end mill), `ramp`
  (down along the cut, back and forth, no steeper than `angle` degrees;
  the legs at most half the length the angle needs, as many as the depth
  takes) or `helix` (round a circle of the tool center's `radius` beside
  the cut's start, tangent to it, at most `angle` degrees, then once round
  at the depth). A helix that does not fit (it would cut a wall, an
  island or the part) falls back to the ramp, a ramp with less than the
  tool's radius to run along to the plunge. The tool comes down to the
  level above in a straight line first (that is air).
- **Holding Tabs** (`Tabs`, contours): `layout` by `count` per outline or
  one about every `spacing` mm, `width` of the material left and `height`
  above the bottom. Only the passes below the tabs' top rise over them:
  the tool goes straight up at the feed before a tab, runs over it for
  its width plus the tool's diameter, and comes straight down at the
  plunge feed after it; a ramp stops short of the first tab. Tabs that do
  not fit along an outline are refused. The design model's operation
  keeps them as `tabs` `{count | spacing, width, height}` and sends the
  engine the `layout` of the one it has (`count`, or `spacing` as a
  length value evaluated in mm; GitHub #1770); the Contour panel's Tab
  Layout chooses between them.
- **Leads** (`Lead`, closed contours outside or inside): a straight line
  of `length` square to the outline, then a quarter circle of `radius`
  tangent into the cut on the waste side; the same out of it. The loop
  starts where the tool is nearest, or else at the middle of its longest
  side where the leads fit; a lead that runs into the part everywhere is
  refused. Between passes the tool goes up to the retract height and
  back to the start of the lead in.
- **Lead kinds and Lead-Out** (LK5a): a lead's `kind` is `arc` (the
  above, the default), `perpendicular` (one straight line of `length`
  square to the outline, from the waste side) or `straight` (one line of
  `length` in line with the outline where the cut starts or ends, coming
  along its direction); the two straight kinds need a `length` above 0.
  `lead_out` gives the lead out its own kind and size; none: the same as
  the lead in (Same as Lead-In). The model keeps a lead as `{radius,
  linear (Linear Lead-In / Lead-Out Distance), kind}`. 2D Chamfer has
  them too.
- **Entry Positions** (LK5a, `entry_points`; the model's
  `entry_positions`, picked points): each point belongs to the outline
  (as drawn) it is nearest; that closed outline's cut starts at the place
  of each pass's loop nearest the point (every depth and finishing pass,
  the ramp down the contour, the tabs laid out from there), the lead in
  coming in to it from the waste side. Where the leads do not fit there
  the operation is refused in words with the place ("A lead at the entry
  position runs into the part; …"), never moved; two points nearest one
  outline are refused. A point nearest an open outline (it starts at its
  end), or with the tool on the line, is not used: Generate gives the
  operation's `notes` ("Entry position not used: an open outline starts
  at its end."). Outlines without a point start as before, so old files
  post the same.
- **Finishing passes** (contours; the panel's Passes heading, mitcad#3020):
  `finishing` `{passes, stepover}` (Multiple Finishing Passes) cuts
  `passes` loops in all beside each outline (1 to 100), each `stepover`
  further into the waste than the next, outermost first, the last at the
  wall (the tool's radius plus the stock to leave); each pass goes down
  through all depths before the next. Inside an outline that has no room
  for a pass, that pass is left out for that outline alone; the wall pass
  must fit, as without finishing passes. One pass is the contour without
  them; more than one is refused on the line and with holding tabs.
  `finish_feed` (Finish Feedrate) is the feed of the wall pass alone (its
  leads too); the passes before it run at the cutting feed.
  `repeat_finishing` (Repeat Finishing Pass) runs the wall pass round a
  closed outline twice, `finishing_overlap` (Finishing Overlap) on past
  its start by that length, stopping short of the first holding tab. A
  cut that ends away from its start goes up to the retract height and
  back over the start before the next depth; an open outline is cut back
  and forth as before and ignores the repeat and the overlap. Each
  outline keeps its own side (`sides`, mitcad#3018): the outer passes of
  the outlines cut outside grow together, those cut inside shrink each on
  its own. With a ramp down the contour each pass ramps down along its
  loop; the laps going down take the depth at the ramp's feed (else the
  cutting feed) on every pass, the wall pass's too (mitcad#3109), and the
  wall pass's level lap at the bottom, which cuts the whole wall, with
  its repeat and its overlap, and its leads at the Finish Feedrate. Left out, the toolpath
  is the one made without them.
- **Ramp Down the Contour** (`ContourRamp`, contours, mitcad#3017; the
  model's `contour_ramp`): in place of the passes at set depths and of
  the entry. The tool comes down to the top at the plunge feed (that is
  air), runs the lead in there, then goes along the outline going down
  all the way: laps of the same depth each, as few as `angle` (degrees,
  more than 0 and less than 90) and `max_stepdown` (the most a lap; the
  step down when left out) let, the last ending exactly at the bottom.
  A closed outline is gone round and round (its arcs become helices,
  G2/G3 with Z); an open one is cut back and forth an even number of
  laps (one more when the count is odd), so that the tool is back at its
  start at the bottom. Then it runs once along the whole outline at the
  bottom in the cut's own direction (a level floor) and out along the
  lead out. Beside an open outline (Outside or Inside, mitcad#3045) the
  laps run along the outline itself: the tangential extension before it
  runs level at the top after the lead in, the one after it ends the
  level lap at the bottom, and the angle and the laps count over the
  outline's own length; its leads and extension are checked against the
  part as without the ramp (the lead in at the top, the lead out at the
  bottom). Z never rises while it cuts. The laps going down run at
  `feed` (the cutting feed when left out, on a wall pass with a Finish
  Feedrate too, mitcad#3109); the level lap and the leads
  at the cutting feed (the Finish Feedrate on a wall pass that has one,
  mitcad#3020). Refused: holding tabs with it (they need passes
  at set depths), an angle or a stepdown or feed out of range, a
  `max_stepdown` longer than the flutes, and an outline so short that it
  would need more than 10 000 laps at the angle.
- **Finishing stepdowns** (contours and pockets, GitHub #1109):
  `finishing_stepdowns` `{count, stepdown}` (Finishing Stepdowns and
  Finishing Stepdown) cuts the last `count` depths (0 to 100) `stepdown`
  apart, the depths above them evenly at the step down; not deeper than
  the cut. A contour's `finish_at_final_depth` (Finish Only at Final
  Depth, two or more finishing passes) runs the wall pass once, at the
  bottom, the passes before it at every depth; its `order_by_depth`
  (Order by Depth) cuts every pass at one depth before the next depth.
  Refused with the ramp down the contour (it has no set depths).
- **A pocket's finishing** (`PocketFinishing`, GitHub #1109): the same
  `finishing`, `finish_feed`, `repeat_finishing` and `finishing_overlap`
  as a contour's, but `passes` loops round the walls after the roughing,
  which stops `passes × stepover` short of the wall; the wall's loop at
  the finish feed, twice round with the repeat, on past its start by the
  overlap. `order_by_step` (Order by Step) roughs every depth before each
  finishing pass, the outermost first, goes down through them; off, each
  depth is roughed and finished before the next. A Pocket's Order by
  Depth is the model's: several picked pockets of one operation are cut
  level by level (`pockets_by_depth`), each from its own depth above.
- **Axial (floor) Stock to Leave** (the model's `axial_stock_to_leave`
  on Contour, Pocket, Adaptive Clearing and Rest Machining): the bottom
  is raised by it before the engine sees it; refused below 0 and when it
  reaches the top. The wall's stock to leave keeps its name
  `stock_to_leave` (the panel's Radial (wall) Stock to Leave).
- **Stock Contours** (a pocket's `stock_contours`, the stock's box in the
  work plane; `pocket_outside`, GitHub #1109): the region is cleared from
  outside the stock in. The model reads each picked area against the
  setup's part: a stretch of its outline the part rises beside is a wall,
  one where the part drops away is open. An area open all round is the
  floor round bosses (the islands the part stands in; a hole going down
  is cut over), all such areas one region out to a far box round the
  stock; an area with walls and open stretches is an open pocket, each
  open run replaced by its ends run out to the far box by the Extension
  Method (`tangent` along the walls' ends, `closest_boundary` straight to
  the nearest side of the stock, `parallel` square to the open side) and
  the box between them; one with no open stretch is an ordinary pocket.
  The loops are the offsets from the walls and islands, the farthest
  first, cut off a millimetre and the tool's radius outside the stock.
  The tool never comes down onto uncut stock: every way down is a
  plunge in the air outside the stock (the operation's entry is not used),
  between loops it stays down on a way through what is already cut at
  that depth (straight, round the box's edge outside the stock, or round
  the islands on a grid of their distance); a loop wholly inside the
  stock that has no such way from where the tool is is reached by coming
  down outside the stock and going in at the depth, and when there is no
  way in at all (a hollow behind an opening narrower than the tool) the
  operation is refused in words. The walls are cut last, with the
  finishing passes, finish feed and order by step as a pocket's.
  Refused besides: no boss nor wall at all, boss areas at different
  heights without a bottom, the part standing above the bottom inside
  an open area but its islands (that place shown; a wall's point counts
  only farther inside than the outline's and the mesh's tolerances, as a
  curved wall's lines may stand that far off it), an extension that
  runs back into the pocket (turned back across the open side and
  entering it: from an end on the stock's edge, `closest_boundary` runs
  straight out whichever way the open side faces), crosses its walls or
  the other end's.
  Adaptive clearing clears the same areas from outside the stock in by
  its fronts (see "Adaptive clearing" below, GitHub #1110).

### Adaptive clearing

`Adaptive { max_engagement }` (degrees, 45 by default) on a pocket or a
facing replaces its loops or rows by a path that keeps the tool's load
even. The engagement is measured as the material each stretch of one
tool radius removes against a straight cut at that engagement
(`acos(1 - e / r)` for a cut `e` deep), so a short sharp turn does not
count as much as a whole stretch of it. The model's Adaptive Clearing
operation sets it with its kind's `max_engagement` (the panel's Maximum
Engagement, empty: 45; mitcad#2824); it has no stepover, nor has Rest
Machining, and a stepover an older design saved with them is not used.

- **Pockets:** a helix opens the middle of each part (the point farthest
  from its walls); with a plunge or a ramp entry (or a helix that does
  not fit there), a spiral at the floor out from the plunge does, as far
  as half the tool's radius, each turn out by `e rho / (rho + r)` (`rho`
  its distance from the middle, `e` the front's depth), so that the
  tool's sweep takes no more per length than a straight cut `e` deep;
  rings straight round the plunge's hole would each take the tool's
  radius per length. Fronts of equal distance from it *inside the pocket*
  (a distance field on a grid finer than the step, so that they go round
  islands and into side arms) clear outwards. Small rings round the
  middle grow by the step that keeps their larger outer sweep within the
  limit; farther out each front cuts at most 90 % of the limit's depth.
  Each front cuts only what the one before left (its new stretches along
  the walls too); a closed one is entered a diameter along from where the
  tool is, so that the way in comes slantwise. Each ring of fronts is
  measured on the material the cuts before it left, and made again
  closer to the last (0.6 times the step) while a stretch of it is over
  the limit; the next ring may then grow by half again. A front that
  ends at a wall or an island also takes the strip beyond its end, and
  in a channel narrower than the tool the material across is wider than
  the way the center can go: there the fronts come closer together. The
  fronts keep off the walls only what the grid needs (`0.3 h + h²/8r`
  for a grid step `h`: the simplified level line's error and the bow of a
  straight piece between nodes round a curve), so a slot a little wider
  than the tool is cleared at any engagement; loops of the exact offsets
  then finish the walls, each no deeper than a front and measured the
  same way (a loop over the limit, at a corner or where the fronts left
  more, gets another halfway before it). The rings are planned in their
  order and then cut side by side: once the fronts split round an
  island, each side is cut ring after ring instead of the tool crossing
  to the other side at every ring. A front waits only for the fronts
  planned before it that come within the tool's diameter of it (the
  material it cuts depends on them); of the fronts that may come next
  the nearest one the tool can reach at the feed within the limit is
  taken, measured as it is cut. Between cuts the tool stays down at the
  feed where the straight way runs through what is cleared and keeps
  clear of the walls, or else back along the last cut (which is clear)
  and then straight; it goes up to the retract height only where neither
  way is clear (in the island pocket of the tests, 7 times in 245 cuts,
  where the two sides meet again).
- **Facing:** loops round the stock from the outside in, each a step
  deeper, the corners rounded about the material's corners (a corner
  loads the tool less than a side); it comes down beside the stock and
  into each loop slantwise.
- The measure is a grid of a fortieth of the tool's radius
  (`ops::engagement`); the whole path is measured again at the end and
  made again with a smaller step (0.7 times; a pocket up to seven times,
  a facing up to three) where a stretch is still over the limit; a
  pocket that cannot be kept within it is refused in words. Pockets too
  large to measure finely (above six million cells) are planned by the
  step alone and not measured. A stretch of the measure never spans a
  lift: the end of one cut and the start of the next after the tool went
  up are measured apart. The opening spiral after a plunge or a ramp is
  measured as the fronts are and made again, growing slower, while it is
  over the limit.

Since 0.86.0 Adaptive clears with round rings and starts a pocket from
its middle, on purpose: an Adaptive Clearing operation of a design saved
by an older version posts different G-code once Generate has made its
toolpath again. The other operations post as before.

The Adaptive Clearing operation's further settings (GitHub #1110; each
left out of the file when unset, so an older design cuts as before):

- **Optimal Load** (`optimal_load`, mm): the engagement given as the
  width of a straight cut, `acos(1 - 2 load / D)` for a tool of diameter
  `D`; more than 0 and less than `D`, and not together with Maximum
  Engagement.
- **Transition Type** (`transition_type`): `smooth` joins the cuts where
  the tool stays down in arcs tangent to both (where such a way keeps
  clear of the walls within the limit), `straight_line` (left out: what
  older designs cut) in a straight line. The panel offers Smooth for a
  new operation and shows Straight line for one saved without it.
- **Minimum Cutting Radius** (`min_cutting_radius`, mm): every inside
  corner of the fronts' area and of the wall loops becomes an arc of at
  least this radius for the tool's center; the corners' material is left
  for Rest Machining, which finds it. Refused when no corner of that
  radius fits the pocket.
- **Stock Contours** with **Extension Method** and **Stock Offset**, and
  open pockets picked as chains of edges or sketch curves, as on a
  Pocket (above): the material is the area inside the stock box, the
  tool's center may go out to a millimetre and its radius past it (plus
  the Stock Offset), and the fronts grow from where the tool is clear of
  the stock, so every depth starts in the air outside it (no helix; the
  entry a plunge there whatever the operation's entry says). The room
  outside the stock grows with the grid, so a large engagement does not
  swallow it. Where the tool goes up between fronts it comes down on
  ground already cut at that depth; a way down that would land on a thin
  sliver the fronts left is moved beside it onto cut ground and feeds
  in. The finished path is replayed and a way down onto uncut stock is
  refused in words, the place shown.
- **No-Engagement Feedrate** (`no_engagement_feed`, a feed) and **Lift
  Height** (`lift_height`, mm): only on the ways from one cut to the next
  where the tool stays down and that cut nothing. The first level is
  emitted with each way marked and replayed on the material at the
  simulation's grid; a way that removes anything keeps the cutting feed
  and stays at the floor. On a way that cuts nothing the tool lifts by
  the Lift Height, goes over at the No-Engagement Feedrate (the cutting
  feed when unset) and comes down at the plunge feed.
- **Both Ways** (`both_ways: true` in the kind, the operation's
  `direction` saved as `climb`; GitHub #1254): an open front that runs
  from wall to wall is cut back the other way when its end is more than
  a tool diameter nearer the tool than its start, so the link to it is
  shorter; the link stays at the floor, and link and cut are simulated
  within the Maximum Engagement like any other. Closed rings, the wall
  loops and an area's first front (also the one after its helix) keep
  the operation's direction. With a Lift Height a front is reversed only
  where its link removes material (so it stays down); were a reversed
  front's link to cut nothing, the level is planned again one way.
- **Minimum Ramp Diameter** (`min_ramp_diameter`, mm, more than 0; with
  a helix entry): a closed area whose helix would have to be made
  smaller than this to fit (or would plunge, or ramp, for want of any
  room) is refused in words with the required and the largest
  available diameter, its place given with the refusal (never in the
  words). Stock Contours areas are entered from outside the stock and
  are not checked. A helix asked for smaller than the minimum is
  refused as such.
- **Maximum Ramp Stepdown** (`max_ramp_stepdown`, mm, more than 0; with
  a helix entry): the helix's angle is lowered so that one turn at its
  fitted radius goes down no more than this.
- **Ramp Clearance Height** (`ramp_clearance`, mm, 0 or more; with a
  helix or a zig-zag ramp): the entry starts this far above each level's
  top, at most at the retract height.

The helix entry's size is `entry.diameter` (the panel's Helical Ramp
Diameter on Pocket, Adaptive Clearing and 3D Roughing) or, as older
designs save it, `entry.radius`; a diameter wins when both are given.

### Rest clean-up

`RestOp` with the bigger tool's `previous_diameter` (and the stock it
left): the smaller tool runs along its own wall loops only where its
center is farther than `R - r` from where the bigger tool's center could
go, that is in the corners the bigger tool rounded and round whole parts
it never entered. Each stretch is lengthened a radius at both ends into
what is cleared. A part the bigger tool missed that is wider than twice
the smaller tool's diameter keeps its middle: clear it with a pocket of
its own.

**From earlier operations** (mitcad#2821): the bigger tool's reach is an
assumption; Rest Machining can instead follow what was actually cut.
Its source (`source` of the `rest` kind) is **Bigger Tool** (the above;
the default, what older files have, written without a source),
**Previous Operations** (every earlier operation of its setup that is
not suppressed, in order) or **Chosen Operation** (one earlier operation
of its setup, by its id). For the last two the model computes those
operations' toolpaths, cuts them into the setup's stock with the stock
simulation's height map (`stock::simulate`, a grid an eighth of the
smallest of their tools' and this tool's diameters apart, at most a
million nodes), and the engine's `rest_from_stock` (`RestStockOp`) cuts
the region's pocket loops for the smaller tool at each level only along
the stretches where the tool meets material the stock still has above
that level (more than 0.01 mm, `REST_TOLERANCE`) inside the region, less
the stock to leave and half the grid's step along its outlines. Each
stretch is lengthened a radius at both ends, nearest first, with the
operation's entry. So corners, a smaller or shallower roughing and
material away from the walls are cut, and what was cleared is not cut
again; with nothing left the operation has no moves.

- Its areas and depths stay its own (the cleanup limits); a Chosen
  Operation's areas are the rest's when it has none (the panel picks them
  when the operation is chosen); its panel's Auto Bottom is then the
  floor of those areas, the depth the toolpath cuts to (mitcad#2915,
  `cam_operation_auto`'s `followed_picks`).
- Refused in words, with no clearance assumed instead: no operation
  chosen, the chosen one suppressed, deleted, after the rest, in another
  setup or the rest itself; no earlier operation (Previous Operations);
  an operation followed that fails; a lathe (prior setups and lathes are
  outside these sources).
- Out of date: the fingerprint takes the followed operations' own
  fingerprints in order with their ids (editing, moving, suppressing or
  deleting one, or its model changing), the source's refusal, and the
  stock body's version and placement.

### 3-axis machining

Phase 3 (`core/cam/src/ops/surface.rs`, `zlevel.rs`, `roughing.rs`,
`raster.rs`, `waterline.rs`): freeform bodies machined from their
triangle meshes in the work coordinates (the model meshes each body
within 0.005 mm, placed by its occurrence; no OCCT in the crate), with
flat, ball and bull nose end mills.

- **The drop-cutter** (`Surface::drop_cutter`): how low a cutter comes
  down its axis at a place before it touches the mesh, exact for the
  triangles. A cutter is a cylinder whose bottom edge is rounded by its
  corner radius (`SurfaceCutter`: 0 for a flat end mill, the radius for a ball);
  it rests on the highest of its contacts with each triangle's corners
  (the end's height at the corner's distance), insides (the point of the
  corner circle toward the uphill side, down the triangle's normal by the
  corner radius, when it is inside the triangle; closed form) and edges
  (the tip's height along an edge is concave in the edge's parameter, so
  its highest point is the only one: closed form for a ball and a flat
  end mill, golden section for a bull nose). Each contact gives the
  surface's normal there, for the slope split. The triangles are binned
  in XY. Stock to leave is the cutter grown by it all round and raised by
  it.
- **Raster finishing** (`RasterOp`): passes at an angle back and forth
  across a boundary (where the tool's center goes; the box round the
  bodies, the stock's outline in the model), spread evenly at most the
  stepover apart (a tenth of the diameter by default); along a pass the
  tool is dropped at most a quarter of its radius apart and again between
  two points while the middle is off the line between them by more than
  the tolerance (0.01 mm); the points within the tolerance of a line are
  left out. Where nothing is under it the tool runs at the bottom. The
  end of a pass joins the next along the surface when it is near and
  inside the boundary; else the tool goes up to the retract height.
- **The boundary of faces** (mitcad#5415, `covered.rs`, the model's
  `document/cam/covered_faces.rs`): a 3-axis operation's Boundary takes
  faces of any shape. Planar faces level with the work plane give their
  outlines; once one face is curved, sloped or freeform, every face of
  the operation gives the area it covers seen down the tool axis
  (`covered_regions`): its triangles (the kernel's face meshes within
  0.005 mm, placed in their occurrence and nest copy) laid flat, points
  within 0.1 µm made one so that the edges inside a face and between
  faces that meet cancel out, the edges left split where they cross, and
  a piece kept where its right side has winding number 0 (nothing
  covers it); the pieces joined into loops turning as far left as they
  can where outlines touch at a point, islands put into the smallest
  outline round them. Faces that meet or overlap make one region (one
  run, no pass twice), a face's underside counts as its top, a wall seen
  edge-on covers nothing. The tool's center stays within the area, as
  within a sketch profile; Steepest and Shallowest Slope apply inside it.
  Chosen over cutting only where the cutter touches the picked faces,
  which would need the drop-cutter to tell faces apart.
- **Waterline finishing** (`WaterlineOp`): at each level (a tenth of the
  diameter apart by default in the model) the loops where the tool just
  touches the surfaces with its tip at that height: the cutter is dropped
  once at the nodes of a grid round the bodies, and at a level the edges
  between free and blocked nodes (marching squares) cross each grid edge
  where the test flips, found by bisection (each point free); the grid is
  fine enough that a chord between two points of a loop as curved as the
  cutter stays within the tolerance. Climb milling runs round the bodies
  clockwise (the part on the right).
- **Slope split:** raster finishing with `max_slope` cuts only where the
  surface it rests on is at most that steep, waterline finishing with
  `min_slope` only where it is at least that steep; the same angle on
  both splits a part between them (the shallow areas by raster passes,
  the steep walls by waterlines).
- **Roughing by levels** (`Roughing3dOp`): the stock cleared level by
  level from the top down, the levels at most the step down apart and at
  each floor of the bodies raised by the stock to leave (flat floors keep
  exactly that). At a level the tool's center may be where the cylinder of
  its radius grown by the stock to leave, its end raised by it, rests no
  higher than the level, inside the boundary: those edges are found like
  waterlines (the boundary's corners put back between two points on it),
  and the area is cleared by the offset pocket (or adaptive clearing)
  with the tool's center kept inside it, one and a half tolerances from
  its edges, so that the tool stays the stock to leave off the bodies to
  the side and below and its center inside the boundary, off islands
  narrower than the tool and out of its inward corners too.
  Each level's pocket comes down from the level above, whose area holds
  it. Flat and bull nose end mills (a bull nose lies inside its
  cylinder); the levels' loops are spaced for the diameter (40 % of it by
  default), not for a bull nose's flat as a pocket's are, so a bull nose
  leaves its floor ridges to the finishing.

## Post-processors

`post(program, dialect, settings, machine)` writes the program; the
dialect is `dialect(id)`. The driver writes: after a tape mark, the
notice that CAM is highly experimental (`EXPERIMENTAL_NOTICE`, four
comment lines, written even when comments are off; the owner's order of
13.11.2026: treat the machine code with caution, check every toolpath in a
simulator, run it first without stock, at a low feed, with a hand on the
emergency stop; plain ASCII without grbl's realtime characters `?`, `~`,
`!`, without parentheses and without a word LinuxCNC reads as a command);
the comments (the program's name, its tools), the dialect's header, a rapid to the safe height (LinuxCNC,
Mach3 and Mach4: to machine zero, `G53 G0 Z0`, as no tool's length offset is on yet, so the
machine must be homed with its Z0 at the top, as for the tool change itself; grbl-type posts keep
their `G0 Z` start, as many of those machines have no homing, GitHub mitcad/Mitcad#1480); per
operation its name as a comment, at a new tool the spindle and coolant
off, up to the safe height, the tool change (by the changer's kind) and
the length offset, up to the safe height again; the spindle (with the
spin-up dwell), the coolant and the moves; at the end the spindle and
coolant off, the safe height, the park position and the dialect's
footer.

For the program-start and CAM changes in reports #1480 and #1481,
the contributor checked the generated Mach3, Mach4, Haas and grbl programs
by reading the posted text. They ran no controller tests on these systems.

**Tool changes on LinuxCNC, Mach3 and Mach4 (2026-12-13):** the order
of the big CAM systems' posts. Before every tool change (not only the
first) and at the end the spindle goes straight up in machine
coordinates, `G53 G0 Z<tool change height>`: the machine's **Tool Change
Height (machine Z)** (`tool_change_z`; empty: 0, machine zero; -2 keeps
the spindle off the Z home switch). After the change and its `G43 H` the
tool stays up there: it moves across in X and Y first, then straight down
to the operation's clearance, its feed height, and feeds. It never goes
down at the place where the tool was changed, where a clamp may stand
(the old order, `G0 Z<safe height>` right after `G43`, did; found on a
customer job with 45 mm clamps). A machine's park ends the program with
its own rise. A changer driven by the program (a rack) goes down to the
safe height after its load as before, the load's own place being the
rack's. A copy of these posts (Posts of your own) does the same where
its first move up is a `G53` move, with its own lines. The other
controllers are as they were.

| | grbl | grblHAL | RepRapFirmware | MillenniumOS | Mach3, Mach4 | LinuxCNC | Carvera, Carvera Air | Estlcam | Haas pre-NGC | MASSO G3 |
|---|---|---|---|---|---|---|---|---|---|---|
| Header | `G90 G94 G17`, `G21`, `G54` | as grbl | `G90`, `G21`, `G17`, `G54` | `G90 G21 G94`, `M4000` per tool, `G28`, `G6600 W` when asked, `G54` | `G90 G94 G91.1 G40 G49 G17`, `G21`, `G54`, then `G53 G0 Z0` | `%`, `G17 G90 G94 G40 G80`, `G21`, `G64 P<tol>`, `G54`, then `G53 G0 Z0` (no `G49`; before the first `T M6` when the tool length offset is off) | `G90 G94`, `G17`, `G21`, `G54` | `G21` (skipped by Estlcam; a notice says which units to set) | `%`, `O1000`, `G0 G17 G40 G49 G80 G90`, `G21`, `G54` (no feed mode code); no move before the first `M6` | as grbl (no `G49`: not a MASSO code) |
| Tool change | M0 pause (manual), `T M6` (controller) | `T M6` | `M291` box (manual), `T` | `T` | `T M6` | `T M6`; by the controller's changer then the next tool's `T` alone | `M6 T` (1 to 6 on the Carvera; the Air: a comment, then `M6 T`) | a comment, then `M06` (the first manual tool: a comment) | `T M6` (the carousel; Z up by itself) | `T M6`, manual or by its changer (tools 1 to 100) |
| Length offset | `G43.1 Z` when asked | `G43.1 Z` when asked | with the tool | with the tool | `G43 H` | `G43 H` | measured by `M6` | measured by `M06` (length sensor) | `G43 H` | with `M6` (its tool table or tool setter); none written |
| Spindle | `S M3` | `S M3` | `M3 S` | `M3.9 S` (waits), `M5.9` | `S M3` | `S M3` | `M3 S` (no `M4`) | `M03 S` (no `M04`), `M05` | `S M3` | `S M3`, `S M4`, `M5` |
| Coolant | M8, M9 (no M7 in its standard build) | M7, M8, M9 | M7, M8, M9 | M7, M7.1 air, M8, M9 | M7, M8, M9 | M7, M8, M9 | M7 air, M9 (no flood, no mist) | `M08` flood, `M09` (no mist, no air) | M8, M9 (no mist, no air) | M7, M8, M9 (no air) |
| Dwell | `G4 P` s | `G4 P` s | `G4 S` s | (none needed) | `G4 P` s | `G4 P` s | `G4 P` s | (none: its own spindle start delay) | `G4 P` s with its decimal point (`P2.`) | `G4 P` ms (`P2000`) |
| Rapid across in X and Y | `G0` | `G0` | `G0` | `G0` | `G0` | `G0` | `G0` | `G0` | `G1` at the machine's fastest feed | `G0` |
| Canned drilling | none | `G98 G81/G83/G73`, `G80` | none | `G81/G83/G73` per hole | `G98 G81/G83/G73`, `G80` | `G98 G81/G83/G73`, `G80` | none | none | `G98 G81/G83/G73`, `G80`; a hole across in X and Y after a `G1` | `G98 G81/G83/G73`, `G80`; `G82 P` in ms |
| Comments | `( )` | `( )` | `;` | `;` | `( )` | `( )` | `( )` | `( )` | `( )` | `( )` |
| End | `M30` | `M30` | `M0` | `G27`, `M0` | `M30` | `M2`, `%` | `G28` (clearance position), `M30` | (none) | `M30`, `%` | `M30` |
| File | `.nc` | `.nc` | `.gcode` | `.gcode` | `.tap` | `.ngc` | `.cnc` | `.nc` | `.nc` | `.nc` |

Settings (`PostSettings`): units (millimetres or inches), arcs on or off
with a tolerance, line numbers (N10, N20, …), comments on or off, the
tool length offset on or off against the dialect's default, canned
drilling cycles (`canned_cycles`, off by default), probing the work
zero (`probe_work_zero`) and the next tool selected ahead of its change
(`preload_next_tool`, mitcad#3014: the dialect's default when left out,
on for LinuxCNC; see [Tool changers](#tool-changers)).

**Inches** (G20) convert every length (axes, I and J, the safe height,
G43.1 Z, M4000 R, G64 P, cycle Z, R and Q, the tool changer's lines and
the park position) and every feed; spindle speeds, dwells and the
tools' names in the comments stay as they are. Golden files of every
dialect in inches are in `core/cam/src/post/golden/`.

**Short arcs:** an arc with I and J whose end equals its start is a whole
turn to every controller. An arc of less than half a turn whose end
rounds to its start at the program's digits (3 decimals of a millimetre,
4 of an inch) is therefore written as the line between its ends, or not
at all when Z does not change either; a meant whole turn (a helix turn)
stays one arc, except for a controller that takes no whole turn
(`PostProcessor::full_circles`, Estlcam): there it is two half turns, the
first to the point halfway round and halfway down a helix. The toolpaths keep such arcs out of the outlines they cut
in the first place: an outline's arc with a chord under 0.01 mm is cut
as a line (`PathBuilder::segment`, used by the offset pocket, 3D
roughing and every cut along a path).

**Canned drilling cycles:** a drilling toolpath records its holes as one
`DrillCycle` (G81 in one go, G83 pecks out of the hole, G73 pecks that
break the chip; Q is the peck depth, R the retract height) beside its
moves, which stay for the checks and the simulation. With
`canned_cycles` on, grblHAL, Mach3, Mach4, LinuxCNC, Haas pre-NGC and
MASSO G3 write it modally (`G98` and the first hole, the other holes by X and Y,
`G80`; G98 takes the tool back to the clearance height between holes,
G99 only to R where the way is clear ("Hops between holes" below);
on Haas pre-NGC a hole across in X and Y together from the one before is
reached by a `G1` at the clearance height, which ends the cycle, and the
cycle is given again there) and MillenniumOS one
whole cycle line per hole followed by `G0 Z` to the clearance height (its
cycles end at the retract height). MillenniumOS's cycle macros first go
down to R where the tool is and only then across to the cycle's X and Y,
so before each hole after the first the move across is written out at
the clearance height (`G0 X Y`), and the cycle goes down at its own hole
(mitcad#2808):

```
G81 X15 Y20 Z-5 R2 F150   ; the first hole, from above it at the clearance height
G0 Z15                    ; up to the clearance height
G0 X40 Y10                ; across at the clearance height
G81 X40 Y10 Z-5 R2 F150   ; down to R at this hole, drill, back to R
G0 Z15
```

**Hops between holes (B1):** on a mill the tool goes from one hole to
the next along the retract height instead of up to the clearance height
when the way is clear (`ops::drill_with` with a `HopCheck`, built by
`document/cam/drill_hops.rs`). Clear means: nothing taller than the
retract height less 1 mm (`HOP_MARGIN`) comes within 1 mm of the parts
of the tool that reach down to its top (the drill, its shank, the
holder from the tool's stick-out up, or the spindle nose; a holder
nobody described is taken 25 mm round from the gauge line up). What is
checked: the setup's stock as it is before anything is cut (a box's top
or the stock body; the drilling may run on its own and stock only loses
material), at every copy of the setup's patterns, and the setup's
fixtures; a drilling in a pattern is checked as seen from each of its
copies. After the last hole the tool goes up to the clearance height as
before. Where the check can't be made (a fixture that can't be meshed),
every hop goes up as before; lathes are unchanged. The fixtures, the
stock body's place and the tool's holder are in a drilling's
fingerprint, so a fixture added or moved makes it out of date. Written
out, the hop is a `G0` along the retract height. With modal canned
cycles the controllers differ: Fanuc-like ones (Haas, Mach) go across
at the height the last hole left the tool at, and G98/G99 only say where
a hole goes back up to; LinuxCNC goes across at the higher of that and
the next hole's own return height (checked with `rs274`: a `G98 X30 Y0`
after a G99 hole climbs to the clearance height on the way there). Both
follow the toolpath when the holes are `G98` until the hole before the
first hop along the retract height, `G99` from there on (switched on the
hole's own line, `G99 X30 Y0`), every later hop along it too, and the
tool goes up after `G80` by its own `G0 Z`. A drilling whose hops go
along and then up and over again can't be said so the same everywhere:
it is written as moves. Where a `G1` carries the tool across (Haas
pre-NGC, a hole across in X and Y together) the cycles start again from
the height it feeds at; from the retract height every later hole is G99
anyway. MillenniumOS's per-hole cycles take the hops as moves.

The cycle's line stands for the toolpath's move down to the retract
height above its hole, `G0 Z` for the move up after the hole and `G0 X Y`
for the move across, in the lines of the moves the checks report
(`post_with_lines`). grbl, RepRapFirmware and the Carvera
machines have none and get the moves. The controller pecks from the
retract height by its own
rules, so its pecks are not exactly the written-out ones; the hole, its
depth and the heights are the same. Every move of the cycle still goes
through `Output::motion`, which writes the cycle's lines with the moves
they stand for. Golden files of peck drilling per dialect are in
`core/cam/src/post/golden/`.

**Probing the work zero** (MillenniumOS only, owner 12.11.2026): with
`probe_work_zero` the header writes `G6600 W<n>` (the program's work
offset, 1 for G54) after homing, so that the operator probes the work
zero before the program runs; the other dialects refuse the setting in
words.

**Dwell on Mach3 and Mach4** is in seconds (owner 12.11.2026): the
controller's setting that reads `G4 P` as milliseconds must be off. Numbers have
three decimals in millimetres and four in inches, feeds one and two,
without trailing zeros. Comments lose what the controller cannot read
(parentheses inside become brackets, other than ASCII becomes `?`); on
grbl and grblHAL, which act on `?`, `~` and `!` wherever they are in the
stream (a status report, a cycle start, a feed hold), those become `_`,
in comments and in a tool's name filled into a changer's line. A
command the controller does not have is refused in words (air blast and
mist on grbl; a counter-clockwise spindle on MillenniumOS and the
Carvera machines; flood and mist coolant on the Carvera machines; tool 0,
their probe, on both and a tool number above 6 on the Carvera, whose
changer has six slots; on Estlcam a counter-clockwise spindle, mist
coolant and air blast and a work offset other than G54; on Haas pre-NGC
mist coolant and air blast; on MASSO G3 air blast and a tool number
outside 1 to 100).

**Makera Carvera and Carvera Air** (mitcad#2349, `post/carvera.rs`):
two dialects with the same G-code but for the tool change. `M6 T<n>`
is the controller's whole change, the tool's length measurement and its
offset included: on the Carvera from the changer's six slots (another
number is refused), on the Air a stop at the change position for the
operator, announced by a comment with the tool's number and name. A tool
a program-driven changer has no slot for waits with `M600`. The end
writes `G28`, the machine's clearance position, in place of the
machine's park position. Inches are written with `G20` as Makera's own
list has it; the community firmware's list marks `G20` as a known
problem there, so millimetres are the safer choice on that firmware.
The optional 4th axis is not written: besides the A word its moves need
the controller's `G92.4` to bring the axis back to 0 to 360 degrees, and
the milling here is 2.5-axis.

**Estlcam** (mitcad#2625, GitHub mitcad/Mitcad#751, `post/estlcam.rs`):
the CNC controller program of Estlcam, which drives the machine through
Estlcam's controller board and runs G-code files from other CAM
programs. Its interpreter skips every code it does not know without a
message, so the dialect writes only what it reads and refuses the rest
in words. The moves are written as for every dialect (G0 to G3 with the
motion on every line, one G code a line, I and J from the start point);
a whole turn is two half turns, as Estlcam takes none. There are no
work offsets and no machine coordinates: a setup with a work offset
other than G54 is refused, and a machine's park position is not written
(the program ends at the safe height, and a comment says so). The
units are Estlcam's own setting: `G21` or `G20` is written for
simulators (Estlcam skips it) and a notice, written even when comments
are off, says which length and feed units Estlcam must be set to. The
first tool of a manual change is named in a comment; every later change
(and every change of a controller changer) is a comment with the tool's
number and name, then `M06`, Estlcam's change at its change position
with the measurement of the tool when a length sensor is set up, so no
length offset is written. A tool a program-driven changer has no slot
for waits with `M00`. The spindle is `M03 S` and `M05`; Estlcam has no
`M04`, so a counter-clockwise spindle is refused. `M08` and `M09`
switch Estlcam's first output, written for flood coolant; mist and air
blast are refused. `G4` is skipped, so no spin-up dwell is written:
Estlcam's own spindle start delay is set in its controller settings.
Drilling is written as moves; there is no end command (`M30` is skipped).

**Haas pre-NGC** (mitcad#2901, GitHub mitcad/Mitcad#814,
`post/haas.rs`): Haas mills on the classic Haas control, the generation
before the Next Generation Control (NGC), as the
classic control's mill operator's manual (96-8000 Rev Y, December 2009)
describes it. An NGC mill is not this dialect's. What it writes and why:

- `%`, then the program number `O1000` (four digits, which every classic
  control takes, outside the numbers the control keeps for its own
  programs), the program, `M30` and `%`: the control takes a program
  sent to it only between `%` lines with a program number. Rename it on
  the control when another program there has that number.
- Every length, feed and dwell with its decimal point (`X10.`, `F150.`,
  `G4 P2.`): without one the control reads a feed in its least
  increments (Setting 77 off) and a dwell in milliseconds.
- The safe start `G0 G17 G40 G49 G80 G90`, then `G21` or `G20`, which the
  control checks against Setting 9 (Dimensioning), and the work offset.
  **Feeds per minute throughout**: no G93, G94 or G95 is written, at the
  start or after drilling. The control is in feed per minute after a
  reset, the canned cycles take their F per minute, and on the classic
  control G94 is an option that can stop a program with an alarm. After
  `G80` the cycle's F stays in force until the next cut gives its own,
  as for every dialect.
- **Rapids:** the classic control moves each axis of a G0 at its own
  full rate ("rapid motion will not be in a straight line"), so a G0
  that changes X and Y together leaves the straight line the toolpath
  and the checks follow. Such a move is written as a `G1` at the
  machine's fastest cutting feed (the smaller of `max_feed` and
  `rapid_feed`; 5000 mm/min when posted without a machine), with which
  all axes arrive together on the straight line; a feed above the
  machine's fastest stops the control with an alarm, so `max_feed` must
  not be more than the mill's. A rapid of one axis stays `G0`, and a
  rapid is never down and across at once (as for every dialect).
  Between the holes of a canned cycle, a hole across in X and Y together
  is reached by a `G1` at the clearance height, which ends the cycle,
  and the cycle is given again at the hole; a hole along X or Y only is
  the cycle's own `X Y` line. The park position is written one axis at a
  time in machine coordinates (`G53 G0 Z`, then X, then Y).
- `T M6` changes the tool with the carousel: the control brings Z up to
  machine zero itself and stops the spindle and the coolant, so nothing
  moves Z before the first tool's length offset `G43 H` is in force (a
  `G0 Z` with `G49` in force would go to the work offset's height of the
  spindle itself). One M code a line, as the control takes it.
- `M8`, `M9` for flood coolant; the shower coolant (`M7`) and the air gun
  (`M83`) are options of their own and are not written, so mist coolant
  and air blast are refused in words. Canned cycles `G98 G81`, `G83` and
  `G73` with `Q` the peck depth (`G73`'s back-off is the control's
  Setting 22), then `G80`.
- Not written: tapping and boring cycles, through-spindle coolant,
  tool preloading, fourth and fifth axes. It cannot be copied into a post
  of your own: its rapids across in X and Y as `G1` and its dwell's
  decimal point are more than a post of your own holds.
- **Validated against** (mitcad#2960): a validator of the classic
  control written from the same operator's manual, not from MitCad's
  writer (`core/cam/tests/sim/haas_classic.rs`, run by `core.cam`). It
  reads a program block by block with the control's modal state: the
  `%` lines and the program number; `G20` or `G21` against Setting 9;
  the decimal point of every length, feed and dwell; one M code a line;
  feed per minute after a reset, `G93` and `G95` changing it until
  `G94`, an F in force for every feed and cycle, the cycles' F per
  minute and `G80` leaving the feed mode and the F as they are; each
  axis's share of a feed within its fastest feed; the length offset
  (`G43` with a non-zero H after each `M6`) before any Z move in work
  coordinates and any cycle; the canned cycles with their Z, R and F,
  cancelled by `G80`, `G0` or `G1`, `G98` back to the Z before the
  cycle. It traces the path the tool really takes, each axis of a rapid
  at its own rapid rate (the manual's "rapid motion will not be in a
  straight line"), and reports a rapid whose path leaves its straight
  line, a rapid of several axes from a position the program never set,
  and, with clamps and fixtures given, a path that runs into one. The
  golden files and the post's representative programs (millimetres and
  inches, line numbers, tool changes, arcs, dwells, `G81`, `G83` and
  `G73` holes across in X and Y, the park, and a program over a clamp
  that a rapid's dog-leg would hit) pass it, and a hand-made
  counter-example of each rule is rejected. No program verified on a
  classic control was found in an openly licensed source; programs
  contributed later are compared with the post's output the same way.

**MASSO G3** (mitcad#5414, `post/masso.rs`): the MASSO G3 controller
(the G3 and the G3 Touch) on a mill or a router, as MASSO's published
reference of its supported G codes and M codes describes it (read for
its G-code only). Milling only; a MASSO lathe or plasma post is not
this dialect's. What it writes and why:

- The controller skips a line it cannot run (a code not in its list,
  wrong syntax) and goes on, so a code it does not have would be lost
  without a word. The dialect writes only codes of its list: the header
  `G90 G94 G17`, `G21` or `G20` and the work offset (`G54` to `G59`, and
  a pattern's work offset per copy), no `G49`.
- `T M6` with the T word first, as MASSO's reference asks, for a manual
  change and its changer alike, with `M5` before it (the reference: stop
  the spindle before `M06`). MASSO takes the tool's length at that change
  from its tool table, or measures it with its tool setter (Auto Tool
  Zero); `G43` and `G49` are not in its list, so no length offset is
  written, even when the setup asks for one. The length is in force for
  the tool in the spindle at all times, so the program goes up to the
  safe height in the work offset before its first change (no `G53` move
  is needed). Tools are numbered 1 to 100 (tool 0 is the laser pointer
  for dry runs, 101 and up the heads of a multi-head machine); another
  number is refused in words.
- `S M3`, `S M4`, `M5`; `M7` mist, `M8` flood, `M9` both off; air blast
  has no command and is refused in words. `M0` pauses until Cycle Start;
  `M30` ends the program.
- **Dwells in milliseconds:** `G4 P2000` is two seconds, and a drilling
  cycle's `G82 P` likewise (`P500` for half a second). The spin-up dwell
  of the machine is written so after `S M3`.
- Canned cycles `G98 G81`, `G82`, `G83` and `G73` with `Q` the peck depth
  (MASSO's `G73` backs off by its own fixed amount), `G99` for the hops
  along the retract height, then `G80`.
- Comments in parentheses (a parenthesis in a text becomes a bracket, as
  MASSO takes no nested comments); the park is `G53 G0 Z`, then `G53 G0
  X Y`, the machine coordinates on the move's own line as MASSO's `G53`
  takes them. MASSO prefers `.nc` files.
- Not written: MASSO's own probing cycles, the rotary and the chuck
  clamp (`M10`, `M11`), its outputs (`M62` to `M66`), sub-programs.
- Checked against MASSO's published reference only; no program has been
  run on a MASSO controller for this dialect.

**The example Tormach 1100M** (`resources/cam/machines/tormach-1100m.json`)
is the second built-in example: a small R8 mill on LinuxCNC (PathPilot)
as Tormach lists it, 457 x 279 x 413 mm of travel, 70-7500 rpm, 1.49 kW
(2 hp), 2794 mm/min (110 in/min) in X and Y, tools changed by hand, with
Rigidity Small and its spindle power for the speeds and feeds
calculator (whose power check keeps its cuts small). Its Z feeds only
90 in/min: the fastest feed is the X and Y one.

**The example Haas Mini Mill (pre-NGC)** is MitCad's built-in example
machine (`resources/cam/machines/haas-mini-mill-pre-ngc.json`, listed by
`cam_library` with `library` `examples`): Import from Library in
Machines and Tools… copies it into the design, where it is edited like
any machine and can be saved into your library. It is the Mini Mill of
the classic control's years as Haas documents it: 406 x 305 x 254 mm of
travel (16 x 12 x 10 in) in machine coordinates from machine zero at the
top of each axis (so all negative), a 6000 rpm 40-taper spindle, the
10-pocket carousel (the controller's changer), 12.7 m/min fastest
cutting feed (500 in/min) and 15.2 m/min rapids (600 in/min), a 2 s
spin-up dwell, no zones, no park position and no tools. **Check against
your own mill** before cutting: the travel and where machine zero is,
the spindle's speeds and its nose (100 mm wide and long here, a guess
for the holder and the spindle housing), the fastest cutting feed (the
reposition feed must not exceed it), whether the spindle waits for its
speed (else keep the dwell), the tools in the carousel with their
numbers and length offsets (H = T), your vise and clamps as zones,
Setting 9 against the program's units, and whether your control has the
options the program uses (canned cycles are standard).

A new dialect is a struct implementing `PostProcessor` in
`core/cam/src/post/`, listed in `dialects()`, with a golden test of the
shared two-operation program in `post/tests.rs`. A dialect that changes
what it writes updates its copy in `my_post::mill::template_of` (or
`turn::template_of`) in the same change: the test
`every_copy_writes_as_its_dialect` (`every_turning_copy_writes_as_its_dialect`)
fails until it does, and posts of your own saved before keep what they
wrote.

### The post gate

Post Process checks a milling program before it writes it (hole-making
plan H8): `cam_post` with `check` runs the problems Simulate finds
(simulation S5, "Simulation playback") on the program as posted, some
operations from the stock the earlier ones leave, on the grid Simulate's
Stock Detail asks (`resolution`, `max_nodes`). Every problem holds it: a
rapid move into the stock, a cut into the part, the shank, holder or
spindle into the stock, the tool into a fixture, a move past the travel or
into a keep-out zone, a spindle speed or feed beyond the machine, a rapid
that cuts when its operation runs on its own. Held, nothing is written: the
answer is `{blocked: true, message, checks}` (the problems as
`cam_playback` gives them), no `text`. Post Process lists them with **Show
in Simulate** (the player at the first problem), **Write Anyway…** (asked a
second time) and Cancel.

`write_anyway` writes it all the same (and checks it, `check` or not): the
answer has `checks`, and the program lists them after the experimental
notice, written even when comments are off (`checks_notice`):

```
(WARNING: written although these safety checks failed.)
(Find each in Simulate before running this program.)
(- Facing 1: the tool cuts into the part, 1.50 mm deep, moves 18 to
  30.)
```

each check after a dash, wrapped at 60 characters, at most 24 lines with
the count of those left out, without `;`, `%` or grbl's realtime
characters. A program without problems is written as before, to the byte.
Without `check` (scripts, the command line), written as before without the
check. Lathe programs are not checked yet. Code:
`core/model/src/document/cam/post_gate.rs`, `core/cam/src/post/mod.rs`
(`checks_notice`). Tests: `core/model-tests/cam/src/post_gate_h8_tests.rs`,
`core/cam/src/post/tests.rs`, `tools/ui-cam-post-gate-test.sh`.

### Posts of your own

mitcad#2838 (GitHub mitcad/Mitcad#895): a post the user trusts stays as
it is whatever later releases change in the built-in dialects, and a
repeat post that comes out different says so before it writes.

- **Save as My Post…** (Post Process, and Edit Machine's Controller since
  mitcad#2880) copies the chosen controller's post
  into data (`mitcad_cam::my_post::MyPost`): every line the dialect writes
  of its own as G-code with values in braces, filled in as the program is
  written. A milling post holds its start, header, tool change blocks
  (the controller's changer, a manual change's first tool and every later
  one), the move to the tool change position (none, `G28`, `G30` or a
  rapid to a machine position, Z first), the tool length offset, the
  pause, the spindle, coolant and dwell commands, the park, the program's
  end and a footer, its comment style, the drilling cycles it writes,
  comments and line numbers on or off whatever the setup says, the first
  line number and the step, and the decimals of lengths and feeds with an
  optional decimal point in every number. A turning post holds its start
  (`O{number} ({name})`), modes, header, the tool change block (the
  station and the offset number, in two digits as `{station2}`), the
  length offset, how the tool list names a tool, the move to the change
  position (as the lathe says, by its G30 block, or a rapid), the spindle,
  coolant and feed codes, the end, comments, line numbers and the
  decimals; the control it writes for (a Fanuc lathe control or LinuxCNC)
  brings its cycles, live tools, threads and sub-spindle as revision 1 of
  the posts wrote them, and the program is read back as that control
  reads it. A line in parentheses is a comment, left out with comments
  off (so is a comment inside a line); `%` alone is a tape mark.
- The copy is written by `my_post`'s own code from its data, never by the
  dialect it was copied from, so a later revision of the built-in
  dialect does not change it. The parts every post shares stay MitCad's:
  the moves and their modal words, the notice that CAM is highly
  experimental (written whatever the post says), the checks. A post file
  has a `revision` (what its data means and how the frozen parts write,
  `POST_REVISION`); a later MitCad that changes either writes a higher
  revision and keeps writing the earlier ones.
- The design keeps the posts its machines use (`cam.posts`, as their
  files hold them) and a machine's controller names one as `my:<id>`; the
  user's and the project's libraries keep them as files,
  `cam/posts/<id>.json`, and a machine taken from a library brings the
  post it names. Each save that changes a post counts its `version` up.
- Refused in words before anything is written, the machine's controller
  kept as it is: a post the design does not keep, one a newer MitCad
  saved or with settings this MitCad does not know, one of the other kind
  of machine, a value in braces its part does not have, a line with a
  character a controller does not read or a tape mark inside it, and what
  the post has no command for (mist coolant on a post without one). The
  setup's and the machine's other checks stay as they are.
- Copied today: every milling dialect (grbl, grblHAL, RepRapFirmware,
  MillenniumOS, Mach3, Mach4, LinuxCNC, the Carvera and the Carvera Air
  with their tool number range, Estlcam, MASSO G3 with its tool number
  range 1 to 100 and its dwell `G4 P{milliseconds}`, mitcad#5414) but
  Haas pre-NGC (mitcad#2901: its rapids across in X and Y as `G1` and its
  dwell's decimal point) and the four lathe dialects. A milling post's
  dwell names `{seconds}` or `{milliseconds}` (mitcad#5414, the length
  in whole milliseconds); where it names `{milliseconds}`, a drilling
  cycle's dwell word (`G82 P`) is in milliseconds too, else in seconds.
  For MillenniumOS and Estlcam (mitcad#2880) a milling post also holds,
  each left out of its file when not used so that the other copies stay
  as an earlier MitCad reads them: a **tool table** (`tool_table`, written
  once per tool of the program where a header line is `{tool_table}`,
  with `{tool}`, `{name}`, `{name_q}`, `{length}`, `{diameter}` and
  `{radius}`: MillenniumOS' `M4000 P{tool} R{radius} S"{name_q}"`), the
  **probing of the work zero** (`probe`, written where a header line is
  `{probe}` when the setup asks for it, with `{work_offset}` and
  `{work_offset_number}`: `G6600 W{work_offset_number}`; a post without
  these lines refuses a setup that asks, and `cam_dialects` marks the
  posts that probe so that the setup's *Probe the Work Zero First* shows
  for them), **one work zero** (`one_work_zero`: a setup with another
  work offset than G54 is refused in words, as Estlcam's controller has
  one) and **notices by the units** (`notices_mm`, `notices_inch`:
  comment texts before the header, written even with comments off, such
  as which units Estlcam must be set to). A tool table or probing
  without its header line is refused in words. A copy of LinuxCNC
  (mitcad#3014) also holds the **next tool** (`preload`: `T{tool}`, with
  a tool change's values of the next tool), written after a change by
  the controller's changer unless the setup's `preload_next_tool` is
  `false`; a post without it (the other copies, and LinuxCNC copies saved
  before) writes none and refuses a setup that asks for it in words. The
  equivalence test (`every_copy_writes_as_its_dialect`) posts both copies
  against their dialects over the changers, units, options, coolants,
  probing, the next tool off and asked for, and another work offset.
- **The post editor** (*Save as My Post*) shows every part of a post:
  besides the header, the tool change blocks, the change position, the
  end, comments, line numbers and the number format (mitcad#2838), the
  spindle codes (clockwise and counter-clockwise, empty when the post has
  none, the stop, and on a mill whether the spindle command waits for the
  speed; on a lathe the constant speed and surface speed blocks and the
  spindle's limit), the coolant codes (off, flood, mist, air blast; empty:
  none), and on a mill the dwell, the tool number range (from, to; *No
  limit*), the tool table, the probing, the notices by the units and one
  work zero (mitcad#2880), the next tool (mitcad#3014), and the first move up
  (`first_retract`: `G53 G0 Z0` in a new copy of LinuxCNC, Mach3 or Mach4; empty, as in
  copies saved before: the safe height; a `G53` move there is also written before every
  later tool change and at the end, the tool moving across first after a change) with its *Disabled* box, the tool
  length offset and the length offset height (mitcad#4319, below). Save as My Post is in Post Process and beside
  Edit Machine's Controller, where the post kept is chosen as the
  machine's controller (a machine library's window writes it to that
  library too).

**The start of a milling post of your own** (mitcad#4319, follow-up of
mitcad#4261, GitHub mitcad/Mitcad#1480). Three settings decide what a
program writes before its first cut:

| | Before the first tool change | After the first tool's length offset |
|---|---|---|
| `first_retract` empty, not disabled (copies saved before mitcad#4261, the copies of grbl and the others) | `G0 Z<safe height>` | `G0 Z<safe height>`, then across, then down |
| `first_retract` lines (`G53 G0 Z0` in a new copy of LinuxCNC, Mach3 or Mach4) | the lines | `G0 Z<safe height>`, then across, then down |
| `first_retract_disabled` (*Disabled*) | nothing | `G0 Z<safe height>`, then across, then down |
| `offset_clearance` set, with any of the above | as above | nothing: across at the clearance, then down to the entry height |

- `first_retract_disabled` (`true`, left out of the file when off) is
  kept apart from empty lines: empty lines go up to the safe height. A
  post with both is refused in words ("The post's first move up is
  disabled but has lines: …"); the editor's *Disabled* box makes the
  lines unavailable and saves none.
- `offset_clearance` (mm, in the work offset; left out when none) is the
  height the tool length offset block takes the tool to, written in its
  lines as `{clearance}` in the program's units (`G43 H{tool}
  Z{clearance}`: `Z50.8` in millimeters, `Z2` in inches for 50.8 mm). The
  post is refused in words when its length offset names `{clearance}`
  without a height, or has a height but no code line naming it, and
  every other part refuses `{clearance}`. The program believes the tool
  is at that height after the first tool's length offset, so the first
  operation's first rapid goes across first and then down to the
  operation's entry height (a rapid rises before it goes across, as
  always, when the entry is above the clearance).
- Only the program's first tool change: at every later one (also the first
  change after a manual G-code block, mitcad#4262) the program goes up to
  the safe height after the length offset as before, whatever the
  block's Z. Without a length offset (the setup's or the post's Tool
  Length Offset off) nothing moves Z to the clearance, so the first tool
  goes up to the safe height after its change.
- The built-in dialects write no length offset height
  (`PostProcessor::length_offset_height`: `None`), so their programs and
  the copies saved before are unchanged.

Code: `core/cam/src/my_post/mill.rs` (`MillTemplate::first_retract_disabled`,
`offset_clearance`, `validate`), `core/cam/src/post/mod.rs`
(`PostProcessor::length_offset_height`, `Output::assume_z`, `write`),
`app/cam/MainWindowCam.cpp` (`editMyPost`). Tests:
`core/cam/src/my_post/tests.rs`
(`a_disabled_first_move_up_keeps_the_first_tool_s_clearance_to_its_entry`:
the reporter's metric start line by line, the two `G0 Z15` of before
gone, later changes, inches, no length offset, each setting alone;
`the_first_move_up_choices_are_kept_and_refused_when_they_do_not_hold_together`;
`no_built_in_dialect_keeps_a_length_offset_height`) and
`core/model-tests/cam/src/my_post_4319_tests.rs` (through the JSON api,
kept in a reopened design). The controller itself was not run: the
order of the lines is checked as text.

**The program last posted.** Post Process keeps the program it wrote to
a file for each setup in the design (`cam.posted`): its text (up to
2 MB; a longer one by its fingerprint), the day, the MitCad that wrote
it, and the fingerprints of the computed program (the toolpaths with
their tools, speeds and the setup's program data) and of the posting
choices (the controller, the units, the setup's post settings, the
machine and a post of your own as kept). A repeat post compares with
it: the same text writes at once; the same program and choices with
another text (a post that writes differently, after an update) shows the
changed lines first, with *Write Anyway…* and *Cancel*; other toolpaths
or other choices write at once and say so. The record is advanced only
after a file is written: Cancel, a canceled file dialog and a failed
write leave the file and the record as they were. It is no input of the
toolpaths: recording leaves them up to date.

Tests of the comparison: `core/model-tests/cam/src/my_post_2838_tests.rs`
(the model's states) and the Linux UI test
`tools/ui-cam-post-compare-test.sh` (mitcad#2880): a post of your own
made from Edit Machine and posted once, the stored program then replaced
by one the test controls with the computed program's and choices'
fingerprints (`cam_post_record`; editing the post itself changes the
choices), the dialog's changed lines, Cancel writing nothing and keeping
the stored program, Write Anyway… writing it and advancing the record.

## Simulation and checks

- **Now:** the machine check above, and the toolpath's bounds, cut
  length and time (`Toolpath::bounds`, `cut_length`, `duration`).
- **The output through the controllers' own code** (verified before it
  ships, no outside dry run): `core/cam/tests/sim/controller_sim.rs`
  posts the post tests' program and a plate (facing, outline, pocket
  with an island, pecked holes, three tools) in millimetres and inches,
  with arcs and without, with line numbers, the length offset, a
  spin-up dwell, a rack changer and a park, and runs it through grbl 1.1
  (its parser, arcs and planner on the host, ctest `core.cam_grbl_sim`,
  `MITCAD_GRBL_SIM`) and grblHAL's simulator (streamed as a sender
  does, ctest `core.cam_grblhal_sim`, `MITCAD_GRBLHAL_SIM`; a run fails
  when the simulator makes no progress for a minute, not for its length
  on a loaded machine, mitcad#2773; the end is read when the machine is
  idle, its planner empty and its stepper at the planner's last target:
  a simulated stepper that ran dry on a loaded host and left the last
  segments in its buffer, which grblHAL's cycle start does not run
  without a planner block, is started with a jog of one step and back,
  mitcad#2931): every line
  accepted, no alarm, no realtime character, a hold per manual change on
  grbl, and the path's end and extents within the G-code's rounding, the
  controllers' arc chords and their resolution (32-bit floats; 1000
  steps per mm). The other dialects run on grbl but for their own
  commands, which the test lists (`T M6`, `G43 H`, `G64 P`, `%`, `M291`,
  MillenniumOS's `M4000`, `M3.9`, `M5.9`, `G27`). The simulators are GPL
  programs run apart, never linked, and the tests are skipped without
  them. The LinuxCNC turning dialect's programs run through LinuxCNC's
  own interpreter the same way (ctest `core.cam_linuxcnc_sim`,
  `MITCAD_LINUXCNC_SIM`, mitcad#2425; [Turning](#turning)), and so does
  the LinuxCNC milling post's next tool selected ahead (mitcad#3014,
  `core/cam/tests/sim/linuxcnc_mill_sim.rs`: tools 1, 1 and 2 by the
  controller's changer; tool 1 changed, its offset applied, tool 2
  selected before the next motion, none after the last change; the same
  without length offsets, and none with the setting off), and a contour
  with Multiple Finishing Passes (mitcad#3109: three passes 0.5 mm apart
  round a block, Finish Feedrate 300 mm/min, Repeat Finishing Pass and a
  Finishing Overlap; every block accepted, each level cut at the bottom
  on its pass, the outer two at the cutting feed, the wall pass last, at
  the Finish Feedrate, twice round and on past its start).
- **The classic Haas control's rules** (mitcad#2960): its code is not
  open, so the Haas pre-NGC post's programs run through a validator
  written from the control's operator's manual
  (`core/cam/tests/sim/haas_classic.rs`, in `core.cam`, no simulator
  needed): its feed mode, its rapids traced axis by axis, decimal
  points, one M code a line, the length offset before Z moves, canned
  cycles and clamps (the Haas pre-NGC dialect's "Validated against").
- **Stock removal** on a height map (phase 3, [Stock
  simulation](#stock-simulation)): what is left against the part (left
  material, gouges into the part beyond a tolerance), shown in the view
  with the toolpath played back; the collision check with the stock as
  cut.
- **The G-code reader** (`core/cam/src/gcode.rs`, `GcodeReader`): our
  own reader of the subset the posts write and a changer's lines use,
  turning a program back into the moves of the spindle's gauge line in
  machine coordinates (`GMove`): G0 to G3 (arcs by I, J, K or R in the
  planes G17 to G19, helices), G20 and G21, G53, G54 to G59 (each work
  offset's machine position given; one not given is refused), G90 and
  G91, G90.1 and G91.1, the canned cycles G73, G81, G82, G83 with G98,
  G99 and G80 (pecks read as one feed to the bottom, which the
  controller's pecks stay within), T and M6 (the tool's length then
  counts; T alone where the controller changes on it), F, comments, quoted
  texts, line numbers, `%` and checksums. A work move puts the tool's tip
  at the offset's position plus the coordinates, the gauge line the
  tool's length above it; G53 places the gauge line. The words without a
  move are read past (the length offset words too: the length is the
  tool's, as the placement means it). After G27, G28, G30, a probing move
  or a tool change the position is not known until the axes are named
  again. What it does not follow is refused in words with its line (work
  offsets set by G10 or G92, inverse time feeds, parameters and
  expressions, other axes, unknown commands). **Round trip:** every
  dialect's program (manual, controller and rack changers; millimetres
  and inches; arcs and lines; line numbers and the length offset) read
  back gives the program's moves within the dialect's rounding (half the
  last digit; an arc's center twice that), the arcs with their direction
  and the feeds, and no cut but the changer's own in machine
  coordinates.
- **The tool changes** (`check_tool_changes`, `core/cam/src/collision/changer.rs`;
  `check_with_tool_changes` runs it with `check_collisions` and orders the
  contacts as the program runs): the posted program
  (`post_with_lines`, whose `changes` give each change's `unload` and
  `load` lines) is read back, and the spindle assembly is swept along a
  macro changer's own moves, with the tool before the change on the
  `unload` lines and the operation's tool on the `load` lines (on the
  trip to the rack the spindle may be empty; taking the tool along is the
  safe side), against the stock, the fixtures and the zones, every part
  the cutter included; the zones a slot is in (its X and Y inside the
  box) are the rack, where the changer docks, and are not checked on its
  lines. Then **the travel after the change**, as rapids: from where a
  macro changer's lines leave the spindle, or after a change the program
  does not drive (the operator's, the controller's own) from the
  machine's park position, or without one from the top of the Z travel
  above where the spindle was, down or up to the safe height, then across
  above the operation's first point (the first operation of a program
  whose first tool is in the spindle has none). Each contact says what in
  words (`"The tool change before Drill: the cutter runs into the dust
  extractor."`, `"The rapid move to Drill after the tool change: the
  collet nut runs into the dust extractor."`), with the posted program's
  line and `change`: the changer's line (`unload` or `load`, 1-based in
  its list) or `travel`. A move from where the reader does not know the
  position (a program's first change, before its first X and Y) is not
  checked.
- **Later:** the machine model's bodies moved with the axes and checked
  against the zones.

### Simulation timeline

`core/cam/src/timeline.rs`, query `cam_timeline` (`setup`, optional
`operations`): a milling setup's program as the playback runs it, in
machine time. Every move has its start and duration in seconds, its kind
(`rapid`, `line`, `plunge` = straight down, `arc` = arc or helix), its
feed (a rapid's: the machine's rapid rate) and its end in work
coordinates; machine coordinates are those plus `machine_origin` (the
setup's work zero machine position; null when not set). Between the
operations it has what the post writes: the **retract** to the safe
height before a tool change and at the end, the **tool change** (`change`:
`manual` = an operator stop, `controller`, or `program` for a rack the
program drives), the spindle's **spin-up** (the machine's spin-up time,
also on controllers that wait by themselves: the machine waits either
way) and the **park** at the end (timed only with the work zero machine
position). An operation's first move, the rapid from where the tool is,
is its **link**; its other moves are its `duration`, equal to
`cam_generate`'s `duration` (minutes there, seconds here).
- **Time model** for now: length at feed, rapids at the rapid rate, no
  acceleration; a tool change takes no time (counted in `tool_changes`,
  the by-hand ones in `operator_stops`). After a tool change the tool is
  taken as above the operation's first point at the safe height, as the
  stock simulation takes it, so the link is the way down from there; the
  retract before the first tool takes none (its place is not known). The
  machine's acceleration and a tool change time come later (simulation
  plan S7).
- **Totals**: `total` (everything), per operation (`start`, `link`,
  `duration`) and per tool (`duration`, `operations`). With `operations`
  the timeline of that selection as Post Process writes it
  (`earlier_left_out` says how many earlier operations it leaves out).
- **Lathe setups** (`core/cam/src/turning/timeline.rs`, `turning: true`,
  two axes for now: a live tool or the sub-spindle is refused in words
  until mill-turn plays): moves end at `[x, 0, z]` (x a radius; the app
  shows it as the diameter the program writes); kinds `rapid`, `line`,
  `arc` and `thread`. A feed is per revolution: a move takes its length
  at the feed times the spindle's speed at its mean radius (a constant
  surface speed under its limit), as `cam_generate`'s `duration`; each
  feed move's row adds that speed and the feed per revolution (a
  thread's lead), null for a rapid. Between the operations: the
  **reposition**, the rapid to the tool change position (`to`) before a
  tool change and at the end; the turret's **tool change**
  (`controller`); the **spin-up** when the spindle's speed changes.
  `machine_origin` is null for now.

### Simulation playback

`core/cam/src/playback.rs`, query `cam_playback`: the stock of a setup's
program at any place, forwards and backwards, for Simulate's player. The
engine is the same for every kind of stock (`Cuts`: how a move cuts it,
where the tip is, a keyframe of it); a milling setup's is the height
map, a lathe setup's the turned section (below), a mill-turn's to come.
- **Keyframes.** The program is cut once to its end; the stock is kept
  every 32 moves, without loss, within 256 MB. When that is full they are
  kept twice as far apart and every other one dropped. A place is reached
  from the nearest keyframe at or before it, or from where the last one
  was when that is nearer, cutting the moves in between: the stock is
  bit for bit what a straight run of the player's cut to that place gives
  (the same start of each operation as `stock::simulate`; the cut as
  below, S4d). The move in flight is cut to its share (`fraction`)
  on a copy: a line or an arc to the point that far along it, a rapid
  along its legs as the posts write them.
- **Session.** The model keeps one per document (a side cache) for the
  document's revision, the setup and the grid asked. Its first answer
  (`full: true`) is whole: grid, `initial`, `part`, `remaining` at the
  end, `leftover` (S6, below), `material` (the setup's Stock Material,
  null when not set: the player draws the stock in its colour, S6-4),
  `rapid_cuts`, `operations` (`first` move index, `moves`),
  `keyframes` and `heights` at the place. Then, with `session`, only the
  nodes changed since its last answer (`runs`, as `cam_simulate`'s
  frames). Any change to the design makes a new session (a whole answer
  again). Building it reports its progress to the document's job and
  stops when the job is cancelled; nothing is kept then.
- **Problems on the timeline** (simulation S5; milling setups). The first
  answer's `problems`, in the program's order, each with `kind`,
  `message` in words, `operation` (id), `move` (in its operation),
  `index` and `last` (the program's moves it spans), `at` (work
  coordinates, when known) and `depth` (mm, rapids and gouges):
  `rapid` (each of `rapid_cuts`); `gouge`, the move that first takes a
  node of the part more than the tolerance below the part's lowest height
  round it (the rule of `remaining`'s gouge: the same nodes and depths),
  found while the build's threads cut (`Playback::build_checked` with a
  `GougeCheck` of `stock::gouge_heights`: after each move, the nodes it
  lowered, each node once; the deepest of a move, first by row and column
  on a tie, whatever the threads), runs of an operation's gouging moves
  at most 10 moves apart as one problem at the deepest; and the machine
  check's findings at their moves (`machine::check_with_moves`:
  `spindle` at the operation's first move, `feed` at the first move too
  fast, `travel` and `zone` at the move of the sample; the findings
  themselves and `cam_generate`'s are unchanged); `fixture` (FX2): the
  first hit of each part of the tool in each fixture ("Fixtures"); and
  `holder` (S5-2):
  the first contact in an operation of each part of the tool that does
  not cut (the shank, the holder of the holder library or the user's own
  its holder text names, else the machine's spindle nose, as the player
  draws them: `SpindleModel::from_holder` of the holder's outline) with
  the stock as cut, by the exact check `check_collisions_per_operation`
  (a spindle model per operation, the stock as cut from a height map
  given: the setup's stock on the tools' grid with the earlier
  operations of a selection cut out of it first); the cutter's own
  contacts are the rapids above; and `alone` (LK0): each rapid that
  takes the cutter into the uncut stock when its operation runs on its
  own ("Run alone" under the machine check), except one already a
  `rapid` problem. A lathe setup's answer has none yet.
- **Compare with the part** (S6; milling setups; `core/cam/src/stock/compare.rs`).
  With `compare` (`leftover`, `tolerance`, `point`, all optional) an
  answer has `compare`: the class of every node at the place, whole
  (`classes`, runs of `class` and `count`) or, within the session with
  the same leftover and tolerance, only the classes changed since those it
  last gave (`runs`, `0` and `-count` for the unchanged); and `report`.
  The reading of a node is the **shortest distance** from the stock's top
  there to the part's surface (its mesh, binned over X and Y), below zero
  into the part, so stock left on a wall or a slope reads its true
  thickness, not the wall's height or one over the slope's cosine more
  (`remaining`, which stays as it is, reads up and down). A gouge reads as
  deep as the stock's top or the middle of the part cut away above it,
  whichever is deeper (a column cut through the part is no "within" on
  its underside; a wall's foot is no gouge). Readings farther than the
  reach (10 mm, or twice the leftover and more) are the reach. Classes:
  `0` no material (cut to the stock's bottom beside the part), `1` left
  (more than the leftover plus the tolerance), `2` within, `3` over (more
  removed than the leftover, not into the part), `4` gouge (into the part
  beyond the tolerance), `5` not judged: the part has an undercut there (a
  face looking down above the part's lowest point: under an overhang, a
  hole inside it, a recess in its underside), which cannot be seen from
  above, so its stock is neither left nor clean. `leftover` defaults to
  the first answer's `leftover.value`: the simulated operations' Stock to
  Leave when they all leave the same on walls and floors (`agreed`;
  drilling and chamfering not asked; Facing and the 3D operations leave
  theirs all round), else 0; `tolerance` to 0.05 mm. `report`:
  `worst_left`, `worst_gouge` (a depth), `worst_over`, each with `at`
  (work), `model` and `value`, or null; `left_beyond_reach`, `reach`, and
  the `area` of each class (mm²). `accuracy` is half the grid's step: the
  stock is its nodes (and the part its mesh, within the mesh's
  deviation). Only the nodes whose stock changed since the last answer
  are measured again. `point` (a work point on the stock's top, the
  player's mouse) adds `stock_to_model`: `distance` there, exactly (not
  the nodes'), null where there is no material, `judged`, `beyond_reach`.
  `sim_bench` times it: on a million nodes the whole comparison takes
  0.1-0.6 s, a frame of play 6-13 ms.
  In the player: **Display ▸ Stock Color ▸ Comparison** (the default;
  Thickness is the material left at the end as before, Plain one colour)
  colours the stock by these classes at every place, live while it
  plays (a wall in the class of the column it is the side of), with
  **Leftover Stock** and **Tolerance** in the dock, the legend and the
  report in words (app/COMMANDS.md).
- **Places** are `done` (moves of the program cut, in operation order)
  and `fraction` of the next; the answer's `tip` is the tool's tip there
  (work coordinates). The app turns a time into a place with
  `cam_timeline`, whose moves are the same ones in the same order.
- **Some operations** (`operations`, ids, as `cam_post` and
  `cam_timeline` take them; a session of their own): the moves are the
  selection's, as Post writes it, and its start (`start`) is `earlier`
  (the default): the stock as the setup's operations left out before the
  last one chosen leave it (not suppressed, computed in the whole setup:
  what Post takes as cut, those between the chosen ones too), cut
  quietly first; or `raw`, the raw stock. The stock only loses material,
  so cutting the left-out operations first and the chosen ones after
  leaves what the whole setup leaves when nothing comes after the last
  one chosen. The first answer's `selection` says so (`operations`,
  `start`, `earlier` ids, `earlier_cut`). In the app: an operation's
  Browser row, **Simulate** or **Simulate from Raw Stock**, with the
  other operations of its setup selected.
- **The tool as solids** (S4a, query `cam_tool_bodies`): each
  operation's tool drawn as lit solids, built once per tool in its own
  frame and only moved as it plays (no cost to the stock's cutting or to
  the toolpaths). A milling tool: its revolved outline, the flutes in the
  handles' color and the neck and shank in steel; above its stick-out
  its holder of the holder library ("The holder library"), a holder of
  your own drawn from its part's mesh, or, without one, the machine's
  spindle nose. A turning tool or boring bar: its
  insert (gold, the insert's thickness) and its holder (the holder's
  size) from the outline Edit Tool draws, the insert codes' or an 80°
  insert in a 95° holder. Other lathe tools are drawn as lines as before.
  The player's **Display** menu, kept per user: **Show Tool**, **Show
  Holder** (off: the cutter alone, a lathe tool's insert alone),
  **See-Through Tool**, **Programmed Point** (a cross at the point the
  program moves), **Show Table** ("The machine's table").
- **The stock's detail** (S4c): Simulate's player asks for a finer grid
  than the tools' (an eighth of the smallest tool): **Display ▸ Stock
  Detail**, kept per user and read when Simulate begins: Coarse (the
  tools' grid, at most 150,000 nodes, as before), Normal (the default:
  down to 0.05 mm, at most a million nodes; 0.13 mm on a 150 x 100 mm
  stock) or Fine (down to 0.02 mm, at most four million). Only the
  player's grid changes: rest machining, the collision check and Post
  Process keep the tools' grid, so no toolpath or program changes. The
  surface is drawn with sharp walls: a node's normal does not lean into a
  step beside it, and a triangle rising more than four of the grid's
  steps across it is a wall with level normals of its own (turning
  smoothly round a curved wall, from the heights round each node), so a
  wall stands straight with crisp edges at its top and foot; cells split
  along the diagonal nearer in height. It is drawn in tiles of 64 x 64
  cells, built on the processor's cores side by side; a frame draws again
  only the tiles its cut touched (and those whose normals it turned).
- **Speed** (S4d; `cargo run --release -p mitcad-cam --example
  sim_bench` measures it: a first picture, the whole build within 5 s, a
  frame within 10 ms). The player's playback is built on the processor's
  cores: the grid's bands of four rows are shared out among threads (at
  most 16; `MITCAD_SIM_WORKERS` sets them, for measuring), each cutting
  its own rows of every move from start to end without waiting for the
  others, so the stock is the same whatever the threads. A keyframe is
  kept in tiles of 4 x 256 nodes; a tile no move lowered since the
  keyframe before is shared with it, not copied, so keyframes stay 32
  moves apart for most programs. A node the tool cannot lower (the move's
  lower end plus the end's height where it passes nearest is above the
  node) is not searched; that skips nothing that would change. The
  player finds the lowest the end reaches over a node directly for a
  ball or a cone (V-bit, chamfer) end: where the node's vertical meets
  the swept ball, or where the cone's side turns; within 1e-9 mm of the
  search, which Simulate's report, rest machining, the collision check
  and Post Process keep (`Search::Exact`), so no toolpath or program
  changes. A frame's changes are found by comparing the heights' bits
  first. On a 150 x 100 mm stock at 0.13 mm (a million nodes): a 3D
  finish of 527,000 moves with a 6 mm ball builds in about 3.5 s (it
  took 10 minutes) and plays at about 6 ms a frame; 2.5D programs build
  in a fraction of a second. The view draws the toolpath lines again only
  when they change; a frame moves the tool alone. The toolpaths computed
  are kept while the design stays at the same revision (the setup, the
  operation and its fingerprint too; failures are computed again), so
  Simulate's timeline and playback, the toolpaths drawn and Post Process
  compute an operation once between two changes, not once each.
  The stock's surface draws flat areas (cells of one height, level, of
  one shade) as large rectangles, each a fan through the nodes on its
  edges where the triangles beside it meet it, so the surface stays
  closed; an uncut 150 x 100 mm stock is about 70,000 triangles instead
  of 2 million and draws in about 17 ms. A wall's normals come from the
  heights 3 nodes round it, weighted by distance, and its triangles face
  the way their normals do, so a curved wall on the grid's steps is lit
  evenly instead of streaked.
- **Lathe setups** (`core/cam/src/turning/playback.rs`, `turning: true`,
  two axes for now as the timeline): the turned section, cut as
  `cam_simulate` cuts it (nodes 0.05 mm apart along Z by default, the
  same places along each move, each operation's first move not cut), so
  the stock at the end is that simulation's to the bit. The first answer
  has `section` (the nodes' Z), `initial` and `heights` as `inner` and
  `outer` radii (runs, micrometres), `left`, `left_at` and `gouges`
  against the part, `rapid_cuts`, and the turret and zones per operation
  as `cam_simulate` draws them; later answers' `runs` have `inner` and
  `outer`. The program starts at the tool change position and goes back
  to it at each tool change, as the post writes it.

### Stock simulation

`core/cam/src/stock.rs` (mitcad#1013, phase 3), Rust, no OCCT:

- **The stock** is a height map (dexels): a Z per node of a grid in the
  work plane, standing on the stock's bottom (a node at the bottom holds
  nothing). A box stock is flat; a stock body is its mesh seen from above
  (its highest surface over each node). The grid spans the stock's box
  with nodes on its edges, an eighth of the smallest tool's diameter
  apart and no closer than 0.01 mm, coarser until it has at most a
  million nodes (or what the caller asks). What lies between two nodes is
  not seen: a wall thinner than a step may be missed, and a sloped
  surface is within a step of its true height.
- **The tool** is its cutting end as a height above the tip at each
  distance from its axis (`Cutter`): flat, a ball, a bull nose's corner,
  a drill's point and a V-bit's cone with its flat tip. Each profile is
  convex and rises outwards, so the lowest the end reaches over a node
  along a straight move is found exactly: at an end of the stretch where
  the node is under the tool (flat ends), at the move's point nearest the
  node (level moves), else by a golden section search of the height along
  the stretch (convex there). Arcs are cut as chords within a quarter of
  the grid's step; long moves in pieces, so that only the nodes near them
  are looked at.
- **Rapids** move as the posts write them (up first when rising, across
  first when sinking); one that takes more than 0.001 mm off the stock is
  reported (`RapidCut`: "Pocket 1: a rapid move takes the cutter into the
  stock.", its operation, move, line of the move, depth and the place it
  first cuts).
- **The part** (the setup's bodies) is meshed and seen from above on the
  same grid. **What is left** (`remaining`): over the part, the thickness
  of the stock above it at each node (its maximum, mean, volume, the area
  with more than the tolerance, 0.01 mm by default, and the thickest
  places, apart by the smallest tool's diameter); a **gouge** where the
  stock is below the part's lowest height round the node (so that a node
  on a wall the tool runs along is none; on the grid's edge, beyond which
  the part is not, the stock's bottom counts as round it, so that a tool
  along a part as wide as its stock touches no part); beside the part, the material
  the stock keeps where the part is not.
- **Heights out** (`cam_simulate`) go as runs to the micrometre: pairs of
  a height and a count of nodes, a snapshot as its changes from the one
  before (`0, -n` for `n` nodes unchanged), so that Simulate reads the
  whole playback once.
- **In the collision check** (`StockModel::AsCut`) the same height map
  is cut move by move; the parts are checked against its columns found
  through a pyramid of the highest node per block, nearest first, and
  the flutes' contacts at a rapid come from the simulation.

## Turning

Turning on a 2-axis (X-Z) lathe (mitcad#1869): Rust in
`core/cam/src/turning/`, the document's side in
`core/model/src/document/cam/turning.rs`, the API in
[reference/manufacturing.md](../core/model-api/src/reference/manufacturing.md), "CAM: turning on a
lathe".

- **The lathe** is a machine with lathe data (`turning::Lathe`): the
  turret's stations (a tool's number is its station), the chuck's
  diameter and jaw length, and the axes it has beyond X and Z (a C axis,
  live tools, Y, a tilting B, a sub-spindle; used by the live tools and
  the hand-over, mitcad#2067 and mitcad#2319). The machine's travel,
  spindle limits, feeds, zones and park keep their meaning in the
  lathe's axes: X is the controlled point's distance from the spindle
  axis (a radius), Z runs along the spindle, positive away from the
  chuck. The turret is the tool changer.
- **Coordinates:** everything is in the plane through the spindle axis,
  `[x, z]` with x a radius; the work zero is on the axis at the part's
  face. Drawn with Z to the right and X up (the upper half, the usual
  programming view), a clockwise arc is G2. The post writes X as a
  diameter. **Reverse Z** (mitcad#2763, `LatheSetup::reverse_z`) turns
  the spindle axis's direction round where the setup's frame is built
  (`turn_frame`), before the part's box, the section, the work zero and
  the stock are derived from it: the part is turned from its other end
  (a second operation), whose front, default work zero and top margin
  are then at what was its back. The paths, the program, the lathe check
  and the simulation read the same frame, so they cannot disagree.
- **The work zero along the axis** (mitcad#2761): a lathe setup's Work
  Zero is the front of the part (the default; a stock corner of a mill
  setup means this too on a lathe, so older designs keep their zero),
  the front of the stock (the part's front plus the stock in front of
  it), the back of the part (its end towards the chuck), or a point or
  a flat face (or plane) across the spindle axis picked; a slanted face
  is refused in words. **Origin Z** is the Z that place has, as the
  operator sets it at the machine by touching the face and calling it Z
  0 or Z 5: Z grows away from the chuck, so with Origin Z 0 the place is
  Z 0, with 5 the place is Z 5 and Z 0 lies 5 mm behind it (towards the
  chuck), with -50 Z 0 lies 50 mm in front of it; the back of the part
  with Origin Z minus the part's length puts Z 0 back at its front. X 0
  stays on the spindle axis. The profile, the stock (bar or stock body),
  the spun target, the toolpaths, the program, the simulation and the
  checks are all in these coordinates, so the stock MitCad checks moves
  with the numbers in the program. The front and back of the part and
  the front of the stock are refused in words on a mill.
- **Tools** (`TurningTool`): a turning insert, a boring bar (its bar's
  diameter must fit the stock's bore), a grooving insert (outside or
  inside, its width), a parting blade (its width), a threading insert
  (its angle, outside or inside); each with its nose radius and the
  deepest it cuts. The **controlled point** is the insert's imaginary
  tip, where the operator touches off; the nose radius is compensated in
  our code (G40), as Decision 3 has it for milling. A grooving or
  parting insert is controlled at its corner towards the chuck.
  A turning tool or boring bar may keep its insert and holder
  (`turning::insert`, mitcad#2502): ISO insert, holder and boring bar
  codes, the tip and approach angles and the hand worked out from them,
  what was typed over them, the **back angle** (180° − approach − tip, the
  steepest wall falling towards the chuck the tool can follow down) and
  an outline for the tool editor's picture. Undercut toolpaths and the
  collision check of the holder are later work.
- **The profile** (`TurnPart`): the setup's bodies cut by the plane
  through the axis, its half on the work X side: the outside from the
  face to the back and the bore from its mouth, chains of lines and arcs.
  The section is read with the radius right and Z up, the profile drawn
  with Z right and X up, so every arc's bulge changes sign on the way:
  a concave fillet stays concave, a convex round convex (GitHub
  mitcad/Mitcad#668). A tool cutting towards the chuck follows the **envelope**: grooves are
  bridged at their higher side (grooving cuts them), a wall that leans
  back towards the face becomes a shoulder. The tool's path is the
  envelope offset by the nose radius (cavalier_contours, arcs kept), moved
  to the imaginary tip; a contour that ends along Z goes on by the nose
  radius so that the nose clears the part's end. Turn Finishing may go
  into undercuts (`turning::plunge`, mitcad#2503): with *Tool geometry*
  down walls falling towards the chuck as steep as the tool's back angle
  less 2 degrees (where a wall is steeper, along a line at that angle
  until it meets the part again, the rest left), with *Free* down every
  wall; one walk from the face keeps only the last point's line, so the
  contour is found in one pass. The finish takes the undercut in one
  go: the depth under the bridged contour, measured along X at every
  point (between an arc's vertices too), must not pass the insert's
  depth of cut. Turn Roughing may plunge too (mitcad#2549): the contour
  at its angle offset all round by the larger stock to leave (a true
  offset, `finish_contour`'s offset: a bigger nose moved back to the real
  nose's tip), levels a depth of cut apart down to its deepest point,
  each cutting along Z where the contour is below it (`spans_below`),
  visited depth first (`Pockets::visit`: a pocket's passes nest in the
  pass above, entered by a feed in X where the contour falls through the
  level, left at 45 degrees no further than half the pass), then once
  along the contour; written as moves, no G71. A plunging finish after
  roughings of its side and spindle may then go deeper than its insert
  cuts when what they leave fits it (`too_deep_after`: the depth under
  the roughing's own contour, plus its larger stock to leave, plus how
  much bigger its nose is; the least of the roughings), and its
  fingerprint holds theirs.
- **Limits along Z** (mitcad#2629, `TurnLimits`, `rough_within`,
  `finish_within`): Turn Roughing and Turn Finishing may turn one stretch
  of the side. `window` cuts the side's raw chain at the limits (the last
  point at the one towards the face, the first at the one towards the
  chuck) before the envelope or the plunge contour is made, so what lies
  in front of the stretch does not bridge it. The stock beyond the limits
  is taken as untouched, so the nose stays behind both: at the limit
  towards the chuck the contour ends as at a shoulder and goes straight
  out (no run-on by the nose radius); at the one towards the face it
  starts on the stock's surface and goes down no steeper than the entry
  angle (`plunge::reach` again, with the plunge angle, else the tool's
  back angle less 2 degrees, else 90), coming in along Z at a rapid clear
  of the stock. A roughing that goes down so is a plunging roughing
  (`rough_pockets`, moves); one limited only towards the chuck stays a
  G71. `too_deep_after_within` reads a limited roughing as leaving the
  stock's surface beyond its limits (`roughed_contour`).
- **The spun target** (mitcad#2629, `turning::spun`,
  `LatheSetup::spun_target`): the section sees one plane through the
  axis, so a feature off it (a boss, a flat, a lug a live tool mills)
  would be turned away. With the spun target the profile is the bodies
  spun about the axis: their meshes (in work coordinates, 0.005 mm) are
  read per triangle at its corners' Z, the section's corners' Z (and just
  either side) and every 0.25 mm between, the farthest from the axis (the
  ends of the slice; the distance is convex, so the line between two
  readings bounds the triangle from outside) and the nearest (the slice's
  point nearest the axis). Triangles reaching more than twice the
  deviation beyond the section add their readings, moved out (in, in the
  bore) by the deviation, to the section's lines (arcs as chords within a
  tenth of the deviation); the outside is the upper envelope over Z
  (`upper`: a sweep over the readings' Z, the highest line between two of
  them, where another overtakes it, and straight across at a jump), the
  bore the lower one within its Z. Nothing beyond: the section's profile
  is kept exactly. The stock is sized round the spun outside; the live
  tools read the bodies themselves (`live_compute_operation`), so the
  features stay theirs to mill.
- **The stock** (mitcad#2550): around the bodies, a bar of the part's
  radius plus the side margin, from the top margin in front of the
  part's face to the bottom margin behind its back; or a bar of a given
  size (`LatheSetup::stock_diameter`, `stock_length`): the diameter in
  place of the side margin, the length from the stock's face towards the
  chuck in place of the bottom margin, each margin where its size is left
  out. The turning frame (`turn_frame`) works them out once, so the
  stock the view draws, the toolpaths and the simulation use the same
  bar, and a part edit keeps a given size. A bar thinner than the part,
  or shorter than the part and the stock in front of its face, is
  refused in words; the bore is checked against the bar by the stock's
  own check (`TurnPart::validate`). A stock body keeps its own size.
- **Points profiles** (mitcad#2766, `turning::points`,
  `LatheSetup::profiles`, `TurningInput::profile`): a table of rows,
  each a point (X a diameter, Z) or one coordinate and the angle of the
  line from the row before, with a radius or chamfer at its corner.
  `resolve_points` works out the missing coordinates (never guessing:
  a row that cannot be made is refused with its number), `points_chain`
  builds the chain with the corners as tangent arcs (bulge
  `tan(turn/4)`) or chamfers, each checked to fit on its lines. A
  roughing or finishing naming a profile gets a copy of the part with
  that side's chain in place of the section's (`turn_profiled_part`); a
  chain starting behind the part's face gets the stock's surface in
  front of it, and its start is passed as the limit towards the face
  (`turn_from_start`), so the limits' entry logic above takes over. A
  finish into undercuts counts only the roughings that follow the same
  geometry, each within its own limits. A setup **without bodies**
  turns the bar alone (`turn_frame_bar_only`, `TurnFrame::bar_only`):
  the axis and the work zero as given (the design's Z and origin when
  left out), the bar's diameter and length required; its roughings and
  finishes need a profile, and the simulation compares with the last
  finish's profile of each side (`turn_target_part`; a bore profile
  continued by the tube's own bore to the part's back), in 3D too: with
  no part mesh the cubes are compared with that section revolved
  (`SolidTarget::Section`, `Voxels::section_masks`, mitcad#2816), a cube
  within half a cube of its surface counting neither as left nor as a
  gouge. A bar no longer than its top margin, or a work zero at the
  part's back, is refused saying what to change. The query
  `cam_points_path` gives the panel's drawing (reference/manufacturing.md, "CAM: Points
  profiles for turning").
- **Points profiles edited, copied and shown** (mitcad#2767,
  `PointsProfile::visible`): an operation's fingerprint counts only the
  rows of the profile it follows, not its name or its eye, so a copy, a
  rename, the eye or another profile's edit leaves the toolpaths up to
  date. The eye is display state, written only when off; the app draws
  the shown profiles of the shown setups through `cam_points_path` in
  the setup's work frame (reference/manufacturing.md, "CAM: Points profiles edited,
  copied and shown").
- **Points profiles deleted** (mitcad#2817, `check_profiles_kept`): a
  setup edit that takes out a profile operations of the setup follow is
  refused before anything changes, naming the profile and every such
  operation. The Browser's Delete takes profiles and blocks of manual
  G-code of one setup out by one edit of the setup (reference/manufacturing.md, "CAM:
  Points profiles deleted").
- **Operations:** facing (passes along X from outside the stock to the
  centre), roughing (passes along Z at most the depth of cut deep,
  backing off at 45 degrees, then once along the contour leaving the
  stock to leave in X and Z: what G71 does), finishing (once along the
  contour), grooving (plunges at most 80 % of the insert's width apart,
  with pecks), parting off (a plunge to the axis with pecks), threading
  (passes the square root of their number deep, none shallower than the
  smallest, then the finishing passes, as G76 takes them; radial infeed
  in the written-out moves). A tapered thread (X2 at Z End not X1,
  mitcad#2782) follows its cone in every pass, the run-in too, written as
  moves, the tool coming away along X clear of the larger end before it
  goes back along Z. A standard thread of the thread table sets the depth
  left out by its form (60-degree, Whitworth, NPT, trapezoidal) with a
  partial-profile insert's tip correction, and a taper pipe thread's X2
  left out (1:16 from the X1 in use over the Z span in use); without one
  the depth stays the 60-degree rule of the pitch.
- **The spindle:** a constant surface speed (G96, m/min) under a limit
  (G50), or a constant speed (G97); threading always at a constant
  speed. Feeds are per revolution (G99).
- **The post** (`turning::post`): one driver and a thin dialect per
  controller (`TurningPost`), as Decision 5 has it. The driver writes the
  tape marks, the program number, the experimental notice, the tools,
  the dialect's header, per operation the tool change at the change
  position, the spindle (the limit when it changes), the coolant and the
  moves; X a diameter, arcs with I (a radius) and K from the start to the
  centre, unchanged words left out, every length with its decimal point.
  With `canned_cycles` a roughing toolpath is written as G71 with the
  finished contour as its blocks (the first in X alone, the finishing
  feed on them), a finishing of the same contour as G70 over those blocks
  and threading as the two-block G76 (when the insert's angle is one the
  control takes); otherwise the moves (G32 for threads).

| | Fanuc (turning) | LinuxCNC (turning) |
|---|---|---|
| Id | `fanuc_turning` (Series 0i-TF, 31i-B, G-code system A) | `linuxcnc_turning` (its interpreter as in 2.9, mitcad#2425) |
| Header | `%`, `O1000 (NAME)`, `G21 G18 G40 G99`, `G54` | `%` (no program number: an O word calls a subroutine there), `G21 G18 G7 G90 G91.1 G40 G80 G95`, `G64 P` (the arc tolerance), `G54` |
| X | a diameter | a diameter in diameter mode (G7); I stays a radius |
| Tool change | `G0 X Z` (the change position; `G30 U0. W0.` with `change_g30`), `T0101` (station and offset) | `G0 X Z` (`G30` with `change_g30`), `T1 M6 G43` (the tool table's X and Z offsets of the station's tool), `T1 M6 G43 H11` for a tool with an offset number of its own, `T1 M6` alone without the tool length offset in the settings (an M6 remapped to apply the offset itself); M6 stops the spindle there, so it starts again after each change |
| Spindle | `G50 S` limit, `G96 S M3` (m/min) or `G97 S M3` (rpm) | `G96 D S M3` (the limit in its block, m/min or ft/min) or `G97 S M3` |
| Feeds | per revolution `G99` (per minute `G98` for live tools) | per revolution `G95` |
| Coolant | `M8`, `M9` | `M8`, mist `M7`, `M9` |
| Cycles | `G71 U R` / `G71 P Q U W F`, `G70 P Q`, `G76 P(m)(r)(a) Q R` / `G76 X Z P Q F` | none: every operation longhand, also with `canned_cycles` (the program says so in a comment) |
| Threads | `G32 Z F` (or G76) | `G33 Z K` passes, K the lead along the move in every block, no F |
| End | `M9`, the change position (or G30), `M5`, `M30`, `%` | `M9`, the change position (or G30), `M5`, `G97` (the program itself leaves the spindle at a constant speed rather than relying on what M2 resets, mitcad#2803), `M2`, `%` |
| File | `.nc` | `.ngc` |
| Not written | | live tools on a C axis, the sub-spindle's hand-over, air blast, probing the work zero: refused in words |

The LinuxCNC dialect writes longhand on purpose: its controls read
programs of any length, and a program of moves is what LinuxCNC lathe
users asked for (GitHub mitcad/Mitcad#669); its own G71, G70 and G76
take other words than a Fanuc control's and are not written. The work
zero's X is on the spindle axis (the constant surface speed counts from
it), and the change position is reached with the tool's offset still
active from the program before: the program does not cancel it (G49) at
its start.

A lathe can go to the controller's own tool change position instead
(`lathe` `change_g30`, Edit Machine's *Tool change position by G30*,
mitcad#2765). The program then writes G30 in place of each rapid to the
change position: before each tool change, before manual code and at the
end. It is `G30 U0. W0.` on a Fanuc control (straight to the second
reference point) and `G30` alone on LinuxCNC (every axis to the G30
position). The machine's G30 position is the authority: it is set at the
machine and kept with the lathe, not per setup. The next turning move
writes both X and Z, as the tool is somewhere the program did not move
it. The program check reads only a G30 that goes straight to the
position. MitCad's own checks still take the setup's change position as
where the tool changes, so that position should be set near the G30
position, and the operator checks at the machine that the G30 position
and the way to it from the last cut are clear for every tool
([reference/manufacturing.md](../core/model-api/src/reference/manufacturing.md), "CAM: a lathe's tool
change position by G30"). The LinuxCNC simulation runs a program with
G30 with the position in the interpreter's parameters, with G43 and with
a remapped M6.

A LinuxCNC lathe whose **T word is remapped** to load the tool and apply
its geometry and wear offsets, as lathe controls do, has two controllers
of its own (mitcad#2804, GitHub mitcad/Mitcad#869), chosen in Edit
Machine and never set for you: **LinuxCNC (turning, T remap: station,
offset)** (`linuxcnc_turning_t_station_offset`) writes station 3 on
offset number 13 as `T0313`, and **LinuxCNC (turning, T remap:
offset, station)** (`linuxcnc_turning_t_offset_station`) as `T1303`,
the order LinuxCNC's own `lathe-fanucy` sample configuration reads (its
wear row from the T number divided by 100, the tool from what is left
over). Both write two digits each; a station or offset number outside 1
to 99 is refused before anything is written. A tool without an offset
number of its own takes its station's (`T0303`); a lathe tool's
**Offset Number** in Machines and Tools (Edit Tool…, 1 to 99, mitcad#2828)
gives it one, written by every turning dialect: `T0313` on Fanuc,
`T3 M6 G43 H13` on LinuxCNC, `T0313` or `T1303` with the remap. The program is the LinuxCNC dialect's in every other line
(motion, G33 threads, `G30` with `change_g30`, the spindle restarted
after each change); the tool list names the tools by the same word; no
G43 follows, whatever the tool length offset setting says, because the
remap applies the offsets and a G43 after it would put back the geometry
alone. No M6 follows either: as on a Fanuc lathe the T word is the whole
change, and an M6 after the remap's change would be a second change, which
such a lathe's tool change may refuse. Without the remap, a stock LinuxCNC lathe
keeps **LinuxCNC (turning)**: a bare T word there is a tool number, and
`T0313` would ask for tool 313.

The controller is expected to be configured like this (the INI's
`[RS274NGC]` and `[PYTHON]` sections, the remap's G-code in a folder on
`SUBROUTINE_PATH`, the prolog in `remap.py` imported by `toplevel.py`;
the tool table holds each station's geometry offsets under its number
and the wear offsets in rows 10000 + the offset number):

```
[RS274NGC]
SUBROUTINE_PATH = <the folder of toolchange.ngc>
REMAP = T prolog=t_number ngc=toolchange

[PYTHON]
PATH_PREPEND = <the folder of remap.py>
TOPLEVEL = <that folder>/toplevel.py
```

```
# remap.py (toplevel.py holds the line: import remap)
from interpreter import INTERP_OK, INTERP_ERROR

def t_number(self, **words):
    block = self.blocks[self.remap_level]
    if not block.t_flag:
        self.set_errormsg("T needs a number")
        return INTERP_ERROR
    self.params["t_word"] = block.t_number
    return INTERP_OK
```

```
o<toolchange> sub
(station first: T0313; a bare station below 100 has no wear row)
o100 if [#<t_word> GE 100]
  #<station> = FIX[#<t_word> / 100]
  #<wear> = [10000 + [#<t_word> MOD 100]]
o100 else
  #<station> = #<t_word>
  #<wear> = 10000
o100 endif
M6 T#<station>
G43 H#<station>
o101 if [#<wear> GT 10000]
  G43.2 H#<wear>
o101 endif
o<toolchange> endsub [0]
```

For the offset first (`T1303`) the two assignments are
`#<station> = [#<t_word> MOD 100]` and
`#<wear> = [10000 + FIX[#<t_word> / 100]]` without the `if`; the
`lathe-fanucy` sample's own files do the same. The LinuxCNC simulation
(`core.cam_linuxcnc_sim`) runs the shaft on these files in both
orders, with G30 too, and on the installed `lathe-fanucy` sample where
the interpreter's installation has it: each T word is one change (a
second change after it fails the run) and loads the station's
tool with its geometry and the offset number's wear added once, the
threading tool's station and offset number differing; a program of one
order on the other order's remap loads another tool.

- **The program check** (`check_program`): the written program read back
  as a Fanuc lathe control reads it: every length with its decimal point
  (else the control reads it in its smallest steps), G99 before a feed,
  a G50 spindle limit before G96, no threading at a constant surface
  speed, the cycles' blocks there and (for G71) running one way in X with
  the first in X alone, its side taken from the contour against where
  the cycle starts (so `U0.` inside reads back, mitcad#2527) and U not on
  the other side, no word it does not know; the moves read back (X
  halved) and the cycles with their lines. `cam_post` refuses a program
  it does not pass. A LinuxCNC program is read as LinuxCNC reads it
  (`check_program_as` with `Control::LinuxCnc`, mitcad#2425): X a
  diameter only after G7 (G8 refused), G95 before a feed (G98 and G99,
  its cycles' return levels, refused), D with G96, G33 with K and no F
  and only with the spindle turning, M6 stopping the spindle, G43, G49,
  G61, G64 and G91.1 taken, and no G32, G50, G70, G71, G76, G28, G83,
  G87, O word, C, Y or other axis. G30 is read on both (mitcad#2765) only
  as it goes straight to the tool change position: `G30 U0. W0.` on a
  Fanuc control, `G30` alone on LinuxCNC, nothing else in its block. After
  it a turning move names both X and Z.
- **The lathe check** (`check_lathe`): the station on the turret, the
  spindle's speed or limit within the spindle's, a feed (per revolution
  times the speed where the tool is) within the machine's, the travel, the
  zones and the chuck (no tool behind its jaws' face), one finding per
  operation and kind, in words.
- **The simulation** (`simulate_turning`): the stock's section through
  the axis on a row of nodes along Z, each the ring between an inner and
  an outer radius; each tool takes away what its insert covers (the
  nose's circle and its edge behind it, flat or, with the tool's back
  angle, rising at it tangent to the nose so that a wall steeper than
  the tool follows shows as a gouge, mitcad#2503; a grooving or parting
  insert's width), threads take nothing (the crest stays in any
  section). It
  gives the material left over the part, the places a tool cut into it
  and the rapids that cut. *Simulate* draws the section as the program
  leaves it revolved about the spindle axis (a band between the nodes
  where a radius changes, rings where the material starts and ends) with
  the summary in words.
- **Tests** (`core/cam/src/turning/`): the exact Fanuc program of a pin
  (facing, G71, G70), a shaft with shoulders, a relief groove, an M20
  thread and a bore through every operation, posted with and without
  cycles and with line numbers, the program check (and the moves read
  back within the program's digits), the lathe check (a chuck the
  parting blade runs into) and the simulation (no rapid into the stock,
  no cut into the part). The LinuxCNC dialect (`linuxcnc_tests.rs`): the
  exact program of a reference part (facing, a roughing pass, finishing
  with a corner radius, a thread in two G33 passes, a tool on an offset
  number of its own) read back move for move, inches with line numbers
  and a remapped M6, canned cycles asked for and written as moves, a
  tapered thread's K, the refusals, the reading refusing a Fanuc
  control's codes, and a program whose last operation runs at a constant
  surface speed ending with the spindle stop, G97 and M2 (mitcad#2803).
- **LinuxCNC's own interpreter** (`core/cam/tests/sim/linuxcnc_lathe_sim.rs`,
  ctest `core.cam_linuxcnc_sim`, `MITCAD_LINUXCNC_SIM`, mitcad#2425):
  LinuxCNC's stand-alone interpreter `rs274` (its rs274ngc interpreter
  with the canon layer of `src/emc/sai`: `bin/rs274` of a `uspace` build
  of LinuxCNC's source, or `rs274` of its `linuxcnc-uspace` package; a
  GPL program run apart, never linked) runs the shaft above posted in
  millimetres, and in inches with line numbers, canned cycles asked for
  and a remapped M6, with a tool table whose tools have X and Z offsets
  of their own. Every block must be taken, and its canonical calls must
  match the program: each motion (rapid, feed, arc with its centre and
  sense, spindle-synchronised feed with its K) in order, X a radius and
  Z within the G-code's digits, at each cut feeds per revolution with
  the operation's feed, the spindle turning in its sense at its surface
  speed and limit or its speed, the coolant, the ZX plane and path
  blending within the arc tolerance; each tool change's tool and G43's
  offsets of that tool or of its offset number; the end at the change
  position; after the last operation (parting off at a constant surface
  speed) the spindle stopped, then the constant speed mode set by the
  program's own G97 before `PROGRAM_END` (with line numbers, the call of
  the G97 block itself, apart from the reset at M2; mitcad#2803). A
  program the interpreter refuses fails the test. Skipped without the
  variable.

### Live tools on the C axis

A lathe whose spindle is also a C axis and whose turret has driven
tools mills and drills on the turned part (mitcad#2067, the first of
GitHub mitcad/Mitcad#346's mill-turn phases): Rust in
`core/cam/src/turning/live.rs`, the document's side in
`core/model/src/document/cam/live.rs`, the API in
[reference/manufacturing.md](../core/model-api/src/reference/manufacturing.md), "CAM: live tools on a
lathe's C axis".

- **The machine:** the lathe's `axes` `c` and `live_tools`, and its
  `MillTurn` data: the live spindle's speeds and the codes its builder
  gives the C axis and the live tools (C axis on and off, the clamp, the
  live tool forward, reverse and stop with `{rpm}`). Builders differ
  here, so the codes are the lathe's; the defaults are one common set
  (`M154` with `G28 H0.`, `M155`, `M14`, `M15`, `M133 P{rpm}`, `M134
  P{rpm}`, `M135`).
- **The tools:** on such a lathe the milling tools and drills are live
  tools on its stations, each in an axial holder (cutting the face) or a
  radial one (cutting the diameter).
- **The operations are the milling ones** (facing, contours, pockets,
  adaptive clearing, drilling) and compute with the milling engine; only
  their frame differs. **On the face** it is the lathe setup's work
  coordinates (the zero on the spindle axis at the part's face, Z along
  the spindle away from the chuck), which is a mill's frame with Z up:
  the inputs are a mill's. **On the diameter** it is the cylinder of a
  radius about the spindle axis unrolled: x the length round it (the
  angle times the radius, from the work X towards the work Y), y the
  work Z, z the distance from the axis, the tool pointing at the axis.
  Walls are offset exactly on that cylinder, the floor of what is milled
  (the radius of the faces picked, all round the axis at one radius,
  unrolled from the widest gap round it); holes are placed on the bar's
  cylinder.
- **C** is the angle about the spindle axis of the point under the tool,
  from the work X towards the work Y, in degrees.
- **The post** (the Fanuc dialect): before the first live operation the
  main spindle stops, the C axis goes on, feeds go per minute (G98) and
  the live tool starts. A path whose cuts all run along the tool
  (drilling) is written with the C axis indexed: `G0 X C` (face) or `G0
  Z C` (diameter) to each hole, the clamp before its cut and free before
  the next index; with `canned_cycles` as `G83` (face) and `G87`
  (diameter) with `R` the retract's distance from the clearance and `Q`
  the peck, the holes after the first by their place, `G80` after.
  Other paths: on the face in polar coordinate interpolation (`G17`,
  `G12.1` … `G13.1`, `G18`; X a diameter and C the length across the
  face, arcs with I and J), entered from C at zero at the start's radius;
  on the diameter in cylindrical interpolation (`G19`, `G7.1 C` with the
  cylinder's radius … `G7.1 C0.`, `G18`; Z and C in degrees, arcs with R,
  at most a third of a turn a block). Neither mode takes G0, so the
  path's rapids are G1 at the machine's fastest feed there, along the
  tool first when rising, across first when sinking. Before the next
  turning operation and at the end the live tool stops, the C axis goes
  off and feeds go per revolution again.
- **The program check** reads it back: C (an angle, a length in polar
  interpolation), the modes and the cycles, and refuses a G0 or a tool
  change in interpolation, polar interpolation outside G17 or
  cylindrical outside G19, a cut while the main spindle stands at feeds
  per revolution (or turns at feeds per minute), a drilling cycle
  without its words, a program that ends in interpolation.
- **The lathe check:** a lathe without the C axis and live tools, a live
  speed beyond the live spindle's, a feed beyond the machine's, and the
  travel, the zones and the chuck at each point's distance from the axis
  and Z.
- **The simulation:** the live operations of a side (the face, and each
  cylinder of the diameter) on a height map of their frame, the stock as
  the turning before the first of them left it (the face: the highest Z
  with material at each node's radius; the diameter: the outer radius at
  each node's Z), cut with the milling simulation; the material left and
  the gouges against the setup's bodies seen the same way (on the
  diameter the bodies' mesh unrolled, the triangles across the seam left
  out), and the rapids that cut. *Simulate* sums up the live tools' cuts
  in words and draws the stock cut in 3D (the next section).
- **Not yet:** tool radius compensation in the control (the path is the
  tool centre's, as Decision 3 has it).
- **Tests:** `core/cam/src/turning/live_tests.rs`: the exact Fanuc
  program of a flange (two holes on the face indexed and clamped, a slot
  on the face in polar interpolation, a cross hole on the diameter, a
  wrapped slot in cylindrical interpolation, then a finishing cut) read
  back; G83 and G87; the program check's refusals; the lathe check; the
  turned stock's maps and the live cuts simulated.
  `core/model-tests/cam/src/live_tests.rs` (the api) and the UI test
  `tools/ui-cam-mill-turn-test.sh` with its Windows and macOS twins.

### The Y axis, the B head and the sub-spindle

The rest of GitHub mitcad/Mitcad#346's mill-turn (mitcad#2319): Rust in
`core/cam/src/turning/` (`live.rs`, `post.rs`, `check.rs`, `stock.rs`,
`solid.rs`), the document's side in `core/model/src/document/cam/live.rs`
and `turning.rs`, the API in
[reference/manufacturing.md](../core/model-api/src/reference/manufacturing.md), "CAM: the Y axis, the B
head and the sub-spindle".

- **The machine:** the lathe's `axes` `y` (the turret moves in Y; the
  travel's Y is the Y axis's then, as far each way from the spindle
  axis), `b` (a milling head that tilts about Y) and `sub_spindle`; a Y
  axis and a B head need the C axis and live tools. Their codes are the
  lathe's `MillTurn` as the C axis's are, the defaults one common set:
  the B head's clamp `M107` and `M108`; the sub-spindle's axis along Z
  `A` (or `B` without a B head, or `E`), the spindles synchronised
  `M213` and apart `M212`, its chuck closed `M78` and open `M79`, the
  main chuck open `M69`, the sub-spindle forward `M203`, reverse `M204`,
  stop `M205`. A live tool sits in an axial or radial holder or in the
  B head.
- **Phase 2, the Y axis: on a plane** (`LiveSide::Plane { c, b }`): the
  C axis indexed and clamped at `c`, the tool tilted `b` degrees from the
  spindle axis towards the machine's X. The plane's frame is the work
  frame turned by B about the machine's Y and by C about the spindle
  axis: at B 0 it is the face's (x and y on the face, off the axis by the
  Y axis: keyways, off-center pockets and holes not on a circle about the
  axis), at B 90 a flat along the axis (x towards the chuck, y the Y axis,
  z the distance from the axis: flats, keyways with flat floors, cross
  holes off the axis). The operations are the milling ones computed in
  that frame, its values (top, bottom, heights) along its z; the angles
  are the operation's, else from its first input: a planar face's normal
  or a hole's axis, turned away from the part's middle. The post writes
  `G0 C` with the clamp, then `G17` (B 0: X a diameter, Y, Z; arcs with I
  and J) or `G19` (B 90: Y, Z along the axis, X the depth as a diameter;
  arcs with J and K) and G0 to G3 as a mill's, `G18` after; drilling as
  `G83 X Y Z` (`G87 Z Y X` across) with `canned_cycles`.
- **Phase 3, the B head: a tilted plane** (B neither 0 nor 90, the tool
  in the B head): `G68.2 X0. Y0. Z0. I90. J{b} K-90.` (the tilted
  working plane: B about the machine's Y as Euler angles about Z, X, Z),
  `G53.1` turning the head to it between its clamp codes, the path in the
  plane's frame (X, Y and Z lengths, arcs with I and J, `G83` for holes
  along the tool), `G69` and `G18` after; its first move goes along the
  tool to the start's height, then across. A tool in the B head on the
  face, the diameter or a plane at B 0 or 90 tilts the head there first
  (`G0 B` between the clamp codes).
- **Phase 3, the sub-spindle's hand-over** (`TurningProgram::hand_over`,
  the setup's `lathe.hand_over`): before the main spindle's last parting
  off (or before the first operation on the sub-spindle when nothing
  parts it off) the turret goes to its change position, the main spindle
  turns at the synchronised speed (`G97 S M3`), the spindles are
  synchronised, the sub-spindle comes up with its chuck open (`G0 A` to
  the grip plus the pull-back, `G98 G1 A` to the grip, `G99`) and grips;
  the part-off runs; then (without a part-off the main chuck opens) the
  sub-spindle pulls the part back, the spindles go apart and stop, and
  the sub-spindle's work offset (`G55` by default) follows. The
  operations after it are turning operations on the sub-spindle
  (`sub_spindle`): the part turned round about the work X at its back,
  the zero there, Z away from the sub-spindle's chuck, the stock from
  where the part-off cut it; their spindle starts with the sub-spindle's
  codes (`G96 S M203`). The grip is written in the main spindle's work Z
  of the sub-spindle's jaws' face; live tools cut there too
  ([Live tools on the sub-spindle](#live-tools-on-the-sub-spindle)).
- **Phase 4, the multi-axis stock** (`turning::solid`): the bar as cubes
  of one size (a sixth of the smallest live tool, at most 400 000 of
  them), cut by the whole program in its order: a turning operation
  keeps what the turned section after it keeps revolved (turning only
  takes material away), a live tool takes what its cutter's shape (flat,
  bull, ball, drill point, V) covers at points half a cube apart along
  its moves, its axis the side's; the sub-spindle's turning cuts the
  stock turned round, and the remnant the part-off leaves behind goes.
  `cam_simulate` gives its surface (the cubes' faces towards no material)
  as a mesh in the design with its volumes (the bar's, what is left,
  what the live tools took, the material over the part and the part's
  cubes cut away) and the rapids that cut; *Simulate* draws it in place
  of the revolved section. The live tools' height maps of a plane are
  the turned stock seen along its tool.
- **Phase 4, sketches wrapped onto the diameter:** on the diameter a
  contour or a pocket takes a sketch's profiles or curves on a plane
  along the spindle axis as well as the faces round it: its lengths
  across the axis become lengths round the cylinder it wraps on (the
  plane's distance from the axis, or the bar's radius for a plane through
  the axis), unrolled as the faces are, arcs kept; its bottom diameter is
  the operation's. The post writes it in cylindrical interpolation on
  that cylinder.
- **The checks:** the program check reads Y, the B head's B, the
  sub-spindle's axis (each alone in its block), `G68.2` (all six words),
  `G53.1` and `G69`, moves on a plane (X halved) or in the tilted plane
  (in its frame), and refuses a Y move while the main spindle turns, a
  cut from an unknown place, `G53.1` without a tilted plane and a tool
  change or the end in one; a spindle started with `G96`/`G97 S` and a
  code of its own (the sub-spindle) turns. The lathe check wants the Y
  axis for a plane, the B head for a tilted one or a tool in the head,
  the Y travel, and a sub-spindle for its operations (its speeds, travel
  and chuck: [Live tools on the sub-spindle](#live-tools-on-the-sub-spindle)).
- **Tests:** `core/cam/src/turning/axes_tests.rs`: the exact Fanuc
  program of a flat at C 30 with the Y axis, an off-center hole on the
  face with Y and a hole on a plane tilted 45 degrees by the B head, read
  back; G83 with X and Y; the exact program of a pin parted off into the
  sub-spindle and faced on its back; the program check's refusals; the
  lathe check; the turned stock following the part to the sub-spindle;
  the planes' height maps; the stock cut in 3D (its volumes, the flat's
  material gone, a closed surface). `core/model-tests/cam/src/axes_tests.rs`
  (the api: a flat, a tilted hole, a wrapped sketch and the hand-over on
  the mock kernel), `app/tests/cam_solid_stock.cpp` and the UI test
  `tools/ui-cam-mill-turn-axes-test.sh` with its Windows and macOS twins.

### Live tools on the sub-spindle

What mitcad#2319 left out (mitcad#2375): live tools on the part's back
while the sub-spindle holds it, the B head's and the sub-spindle's codes
in the Machines dialog, and the sub-spindle's travel and chuck in the
lathe check. The API in [reference/manufacturing.md](../core/model-api/src/reference/manufacturing.md),
"Live tools on the sub-spindle".

- **The machine:** the sub-spindle has a C axis of its own, switched on
  and off and clamped with its own codes in the lathe's `MillTurn`
  (defaults `M254` with `G28 H0.`, `M255`, `M114`, `M115`; one common
  set, to compare with the lathe's manual as the other codes), and its
  own data (`turning::SubSpindle`): its speeds (none: the main
  spindle's), its travel (the machine Z of its jaws' face, lowest to
  highest; none: not checked) and its chuck's diameter. The Machines
  dialog edits all the codes: the B head's clamp on the Machine page with
  the B head, the sub-spindle's codes, speeds, travel and chuck on a
  Sub-Spindle page with the sub-spindle (its C axis's rows with the live
  tools).
- **The operations:** every live operation (facing, contours, pockets,
  adaptive clearing, drilling; on the face, the diameter, a plane with
  the Y axis or a plane tilted by the B head) may be on the sub-spindle
  after the hand-over, as a turning operation may. It is computed as on
  the main spindle in the sub-spindle's work coordinates: the setup's
  turned round about its work X at the part's back (X as on the main
  spindle, Y and Z turned round, the zero on the axis at the part's
  back), the inputs read there, C the angle there from its X towards its
  Y. The sub-spindle's operations, turning and live, follow the main
  spindle's.
- **The post:** before the first live operation on the sub-spindle the
  sub-spindle stops (its stop code), its C axis goes on with its codes
  and feeds go per minute; the moves are written as on the main spindle
  (the C axis indexed and clamped with the sub-spindle's clamp, the
  drilling cycles, polar and cylindrical interpolation, the planes), in
  the sub-spindle's work offset; the C axis goes off before the next
  turning operation and at the end. The program check reads it with the
  lathe's codes: the sub-spindle's stop stops the spindle that holds the
  part, as `M5` does (`check_program_with`).
- **The lathe check:** the hand-over's jaws' face where it grips and
  where it pulls the part back to within the sub-spindle's travel, the
  synchronized speed within both spindles'; the sub-spindle's turning at
  its speeds, and the main spindle's part-off it grips before at both
  spindles' (it turns with the main spindle through it, mitcad#2527);
  its operations' tools, turning and live, where the
  sub-spindle holds the part (pulled back by the hand-over's withdrawal:
  a point at `z` of its work coordinates is at `back + withdraw - z` of
  the main spindle's work Z, Y turned round) within the turret's travel,
  clear of the zones, the main chuck and the sub-spindle's chuck (no tool
  behind its jaws' face within its diameter). Each finding in words, its
  place where the view draws the move (on the part where it was).
- **The simulation:** the sub-spindle's live operations are groups of
  their own on maps of the stock as the sub-spindle holds it (the remnant
  the part-off leaves on the main spindle gone, turned round into its
  coordinates), compared with the bodies turned the same way; the stock
  in 3D takes their cuts where their coordinates are in the main
  spindle's, the remnant gone at the hand-over. *Simulate* sums them up
  as the live tools on the sub-spindle; the toolpaths are drawn on the
  part where it was.
- **Done since** (mitcad#2392): the sub-spindle's own body and the zones
  moving with it, a control that mirrors only Z for the sub-spindle, and
  the main spindle's operations after the sub-spindle's refused at
  Generate ([The sub-spindle's body, its moving zones and a Z-only
  control](#the-sub-spindles-body-its-moving-zones-and-a-z-only-control)).
- **Tests:** `core/cam/src/turning/sub_live_tests.rs`: the exact Fanuc
  program of a pin parted off into the sub-spindle, its back faced, a
  hole drilled with its C axis indexed and a flat milled with the Y axis,
  read back; G83; the sub-spindle's own stop code in the check; the codes'
  and data's refusals; the lathe check of its travel, speeds and chuck
  and of the turret's travel where it holds the part; its maps and the
  stock in 3D. `core/model-tests/cam/src/sub_live_tests.rs` (the api: a
  hole and a flat on the sub-spindle, the program, the toolpaths, the
  simulation, the travel's finding, the data kept with the machine) and
  the UI test `tools/ui-cam-mill-turn-sub-test.sh` with its Windows and
  macOS twins (`app.ui-windows-cam-mill-turn-sub`,
  `app.ui-macos-cam-mill-turn-sub`).

### The sub-spindle's body, its moving zones and a Z-only control

What mitcad#2375 left out (mitcad#2392). The API in
[reference/manufacturing.md](../core/model-api/src/reference/manufacturing.md), "CAM: the sub-spindle's
body, its moving zones and a Z-only control".

- **The body** (`turning::SubSpindle`): its chuck, `chuck_diameter`
  across, reaching `chuck_length` back from its jaws' face (zero: without
  end, as mitcad#2375 checked it), then its housing, a cylinder of
  `housing_diameter` from the chuck's back, `housing_length` long (zero:
  without end): a solid of revolution about the spindle axis behind the
  jaws' face, which itself is free (the part is gripped there).
  `SubSpindle::body_at` says which part a point is in.
- **The zones moving with it** (`SubSpindle::zones`): boxes as the
  machine's zones, X the machine's (a radius), Z measured from its jaws'
  face (positive away from the main spindle); like a lathe's zones they
  are entered and checked in X and Z, their Y kept (on a lathe with a Y
  axis their Y too since mitcad#2412).
- **Where it is as each operation cuts** (`check::sub_face_at`): for its
  own operations where the hand-over left it (its jaws' face at the grip
  plus the withdrawal), for the parting off it holds the part through
  where it grips, for the main spindle's operations where it waits:
  `park` (the machine Z of its jaws' face), else the far end of its
  travel; with neither (or without the setup's work zero on the machine)
  those operations are not checked against it.
- **The lathe check** (`check::sub_spindle_hits`, in `check_lathe`): each
  operation's tool, its points at most half a millimetre apart along its
  moves (turning and live; the sub-spindle's operations where it holds the
  part, turned round about X), in the chuck, the housing or a moving
  zone: one finding per operation and part in words ("Drill 1: the tool
  runs into the sub-spindle's housing.", "Turn Facing 2: the tool runs
  into Sub guard, which moves with the sub-spindle."), its place where
  the view draws the move. The check's findings come by operation.
- **The simulation:** `cam_simulate` gives the same hits
  (`sub_spindle_hits`); *Simulate* counts them in its summary and shows
  the first as its warning.
- **A control that mirrors only Z** (`MillTurn::sub_mirror_z_only`, the
  Machines dialog's *The control mirrors only Z*): there X, Y and C keep
  the main spindle's senses on the sub-spindle, so its work coordinates
  are the setup's mirrored in Z rather than turned round about X: they
  differ from MitCad's sub-spindle coordinates by Y turned round. The
  post writes the live operation mirrored in Y (`LiveOp::mirrored_y`):
  on the face and on a plane the path's y (and the plane's C), on the
  diameter the length round it; arcs across them the other way, the
  drilling cycles' places too. The tool's tilt (B) is the same, as a turn
  about Y is unchanged by Y turned round; turning moves (X and Z) and the
  hand-over are as they were.
- **The main spindle after the sub-spindle:** an operation on the main
  spindle after the first (not suppressed) one on the sub-spindle cannot
  be written (the part is no longer on the main spindle). Generate
  refuses it in words and computes the others; the setups' data
  (`cam_setups`) names its `problem`, which the browser shows in red with
  the words in its row's tooltip and the operation panels show as a
  warning when the operation would land there (a new one is added last).
- **Tests:** `core/cam/src/turning/sub_body_tests.rs`,
  `core/model-tests/cam/src/sub_body_tests.rs`,
  `app/tests/cam_sub_order.cpp` and the UI test
  `tools/ui-cam-mill-turn-sub-test.sh` with its Windows and macOS twins.
- **Done since** (mitcad#2405): a revolved profile of its own, the
  turret's body against its body and zones, and drawing it in *Simulate*
  ([The sub-spindle drawn, the turret's body and the sub-spindle's
  profile](#the-sub-spindle-drawn-the-turrets-body-and-the-sub-spindles-profile)).

### The sub-spindle drawn, the turret's body and the sub-spindle's profile

What mitcad#2392 left out (mitcad#2405). The API in
[reference/manufacturing.md](../core/model-api/src/reference/manufacturing.md), "CAM: the sub-spindle
drawn in Simulate, the turret's body against it, its own profile".

- **Its own profile** (`SubSpindle::profile`): `[z, diameter]` points, z
  from its jaws' face (negative for a nose in front of it), in order
  along z, two points at one z a step; the body is what the profile
  encloses about the spindle axis from its first z to its last, a third
  part beside the chuck and the housing (`SubBody::Profile`, "the
  sub-spindle's body"). Unlike theirs its part in front of the face is
  checked too.
- **The turret's body** (`Lathe::turret_body`, `TurretBody`): a box round
  the tool's controlled point, X from it along the machine's X (a radius,
  positive away from the spindle axis) and Z along the machine's Z
  (positive away from the main spindle), in X and Z only as a lathe's
  zones are. At each of the tool's points along its moves (half a
  millimetre apart, where the sub-spindle is as the operation cuts) the
  box is checked against the chuck, the housing and the profile (its
  least distance from the spindle axis, with the machine's Y where a live
  tool is off the axis, against their largest radius over its length:
  `SubSpindle::body_across`) and against the moving zones (boxes
  overlapping in X and Z); one finding per operation and part after the
  tool's ("Turn Facing 2: the turret runs into the sub-spindle's
  chuck."), its place the tool's where the view draws it. Without a
  turret body only the tool's point is checked, as before.
- **Drawn in Simulate:** `cam_simulate` gives the sub-spindle's outline
  (`SubSpindle::outline`: each part as `[behind, radius]` points, a part
  without end as long as its diameter, at least 20 mm) and per operation
  where its jaws' face is drawn (`check::sub_face_shown`): the view keeps
  the part where it was before the hand-over, so for the sub-spindle's
  operations that is the grip (where it holds the part, less the
  withdrawal it and the part moved together), for the parting off the
  grip, for the main spindle's where it waits (not known without the
  setup's work zero on the machine). *Simulate* draws the outline
  revolved about the spindle axis in the edges' color at the slider's
  operation, so it moves from where it waits to the grip through the
  hand-over.
- **Tests:** `core/cam/src/turning/sub_turret_tests.rs`,
  `core/model-tests/cam/src/sub_turret_tests.rs`,
  `app/tests/cam_sub_drawn.cpp` and the UI test
  `tools/ui-cam-mill-turn-sub-test.sh` with its Windows and macOS twins.
- **Done since** (mitcad#2412): the zones and the turret drawn in
  *Simulate*, the turret's body against the main chuck and the fixed
  zones, a body per station, the zones' Y on a lathe with a Y axis
  ([The zones and the turret drawn, the turret against the main chuck and
  the fixed zones](#the-zones-and-the-turret-drawn-the-turret-against-the-main-chuck-and-the-fixed-zones)).

### The zones and the turret drawn, the turret against the main chuck and the fixed zones

What mitcad#2405 left out (mitcad#2412). The API in
[reference/manufacturing.md](../core/model-api/src/reference/manufacturing.md), "CAM: the zones and the
turret drawn in Simulate, the turret against the main chuck and the fixed
zones".

- **The turret's body against the main chuck and the fixed zones**
  (`turning::turret_hits`, in `check_lathe`): at each of the tool's points
  along its moves (half a millimetre apart; the sub-spindle's operations
  where it holds the part, pulled back), the box round the tool against
  the main chuck (no part of it behind the chuck's jaws' face, the
  setup's `chuck_gap`, within the chuck's diameter: its least distance
  from the spindle axis, with the machine's Y of a live tool off the
  axis) and against the machine's fixed zones (the box's X and Z
  overlapping the zone's, the machine's Z the work zero's machine place
  on); one finding per operation and part in words, after the tool's
  ("Turn Facing 1: the turret runs into the chuck.", "Turn Facing 1: the
  turret runs into Tailstock."), its place the tool's where the view draws
  it. `cam_simulate` gives the same as `turret_hits` (with the setup's
  work zero on the machine), which *Simulate* counts in its summary and
  shows as its warning when nothing else is found first.
- **A body per station** (`Lathe::station_bodies`, `StationBody`): a
  station's own box in place of `turret_body` for the tools at it
  (`Lathe::turret_body_at`), each station on the turret and once; checked
  against everything the turret's body is.
- **The zones' Y on a lathe with a Y axis**: the fixed zones and those
  moving with the sub-spindle are checked in Y too, by the tool's point
  and by the turret's body, at the machine's Y (the live tools' Y axis,
  turned round where the sub-spindle holds the part; turning at Y 0). A
  zone whose Y bounds are equal is not limited in Y: that is how a lathe's
  zones were entered before they had a Y, and how the zone dialog keeps
  one whose Y is left empty. On a lathe without a Y axis Y is not checked,
  as before.
- **Drawn in Simulate:** `cam_simulate` gives per operation the zones as
  the view draws them (`turning::zones_shown`: the fixed ones in the main
  spindle's work coordinates with the work zero's machine place, none
  without it; those moving with the sub-spindle at its jaws' face as
  `sub_face_shown` has it; for the sub-spindle's operations, which the
  view draws on the part where it was, both as far nearer the main spindle
  as the hand-over pulled the part back; Y on a lathe with a Y axis, else
  0) and the turret's body (`turning::turret_shown`: the tool's station's
  box, X along the machine's X in the view, Z along the spindle axis).
  *Simulate* draws them with the sub-spindle in the edges' color at the
  slider's operation: a zone as a box (a rectangle in the turret's plane
  when it has no depth in Y), the turret's body as a rectangle round the
  tool's point, along the view's X for turning, along the plane's C for a
  live tool on a plane, away from the spindle axis through the tool for
  one on the face or the diameter.
- **Tests:** `core/cam/src/turning/turret_tests.rs`,
  `core/model-tests/cam/src/turret_tests.rs`,
  `app/tests/cam_machine_drawn.cpp` and the UI test
  `tools/ui-cam-mill-turn-sub-test.sh` with its Windows and macOS twins.
- **Not yet:** the turret's body is a box in X and Z at the tool's Y (no
  depth in Y, not the turret's real shape); *Simulate* draws the zones
  where they are with the C axis at 0: for a live tool at another C the
  view, which keeps the part still, does not turn them round the spindle
  axis (the turret's body round the tool is turned).

### Manual G-code

Stock handling that no operation computes (mitcad#2506, GitHub
mitcad/Mitcad#713): on a single-spindle lathe, the bar pulled forward
after parting off (the spindle stopped, the parting blade gripping the
bar, the chuck opened, the bar pulled, the chuck closed), a bar feeder's
codes, a pause. The programmer writes it once into the setup, and the
program is posted again without editing the file. The API in
[reference/manufacturing.md](../core/model-api/src/reference/manufacturing.md), "CAM: manual G-code in
a lathe setup".

On a mill (PT4) the same blocks are the setup's own `manual_code`: a stop
to move a clamp or turn the part over, a probing macro, a pallet or
air-blast code. The post writes each before its place with the spindle
and the coolant off and the tool up at the safe height, fenced by the
same comments; after it the header's modes and the work offset again,
and the next operation from its tool change. The LinuxCNC, Haas, Mach,
grbl, grblHAL, Carvera and RepRapFirmware posts write them; Estlcam,
MillenniumOS and posts of your own refuse a program with blocks in
words. A setup without blocks posts byte-identical.

- **Kept with the setup:** `lathe.manual_code`, blocks of `name`, `after`
  (the operation's id; the program's start when left out) and `text`. A
  block goes with its operation when the operation is moved within the
  setup; deleted or moved into another setup, the operation leaves its
  blocks after the operation before it (or at the start). A suppressed
  operation's blocks stay where it would be.
- **The boundary** (`turning::post::manual_block`): before the block the
  coolant off, the live tool and the C axis off, the tool at the tool
  change position with the last tool and offset still indexed, the
  spindle holding the part stopped (the sub-spindle's stop code after the
  hand-over). The lines follow as they are (blank ones left out,
  numbered with the others when the program numbers its lines), between
  the comments `(MANUAL CODE BEGIN: <name>, NOT SIMULATED OR READ BACK)`
  and `(MANUAL CODE END)`, written even with comments off. After it
  nothing the block did is assumed: the dialect's modes (`modes`: Fanuc
  `G21 G18 G40 G99`; LinuxCNC `G21 G18 G7 G90 G91.1 G40 G80 G95` and
  `G64 P`) and the work offset (the sub-spindle's after the hand-over),
  `M9` and the spindle's stop; the next operation writes its tool change
  (the change position's rapid with both axes, the turret indexed even
  when its tool was the last one), its spindle with its limit, its
  coolant, its first move with both axes. After the last operation the
  block comes before the shutdown's rapid to the change position and the
  program's end. A setup without blocks writes the program as before.
- **Refused in words** (`turning::manual_refusal`, by the dialect's
  control, when the program is written): characters other than printable
  ASCII, a comment that is not closed, a tape mark, an N word, the
  program's end (M2, M30), the fencing comments' text; on a Fanuc control
  an O word, M99 and lower case letters outside comments; on LinuxCNC an
  O word other than a subroutine call (`o<name> call`). Runs of letters
  are a macro's words (`GOTO`, `SIN`), not addresses. A block between the
  hand-over's grip and its release (the parting off before the first
  operation on the sub-spindle, while both spindles hold the part) is
  refused, as is one after an operation the setup does not have.
- **Outside the checks:** the read-back (`check_program_as`) passes over
  the fenced lines and lists them (`ProgramCheck::manual`, `cam_post`'s
  `manual`); after the closing comment it knows nothing but what the
  program says again: the units, the modes, diameter mode on LinuxCNC,
  the spindle stopped, no limit, where the tool is. A move after a block
  before the units are stated again is refused. The simulation and the
  lathe check do not see the block's moves.
- **Tests:** `core/cam/src/turning/manual_tests.rs` (the exact Fanuc
  program with Parting Off last and with an operation after it, line
  numbers and comments off, LinuxCNC, the sub-spindle, the refusals, the
  read-back across a block), `core/model-tests/cam/src/manual_tests.rs`
  (posted, saved and read back, moved along when its operation is
  deleted, the simulation unchanged, a setup without it as before).
- **In the app:** the setup panel lists every block of the setup in its
  order (*Manual G-code*: *Name*, *After*, *G-code* per row, *Add Manual
  G-code*, each row moved up and down and removed:
  `cam/CamManualCode.cpp`, the framework's `InputDef::orderedRows` and
  `CommandState::moveRow`); the Browser lists each block under its setup
  after the operation it follows (`BrowserNode::Type::CamManualCode`,
  the program's icon, its tooltip saying it is manual code, neither
  simulated nor read back), its menu's *Edit* opening the setup's panel,
  its *Delete* and the Delete key taking it out of the setup (one undo
  step with the rest of the selection, mitcad#2532), and a drag within
  its setup moving it before or after an operation's or another block's
  row, or to the program's start on the setup's row
  (`cam::manualCodeMoved`, mitcad#2532). Tests:
  `app/tests/cam_manual_code.cpp`, `app/tests/browser_order.cpp`,
  `tools/ui-cam-manual-code-test.sh`.
- **Not yet:** what the block's own lines do is not checked; a block is
  not dragged into another setup (its operations are not the block's).

## Sheet cutting

mitcad#2553 (GitHub mitcad/Mitcad#732): sheet-metal Flat Patterns nested
on a cut sheet and cut out of the sheet, from the Make workspace's Laser
tab and the cut sheet's own tab (app/COMMANDS.md, *Nest Flat Patterns and
the cutting program*; the model's side in reference/manufacturing.md, *Cutting a cut
sheet with a plasma torch*). A cut sheet is not a milling setup: it has
no stock body, no tool library and no machine, so it has a post of its
own, `core/cam/src/sheet_cut.rs`, beside the milling posts and sharing
their writer (`Output`), number format and notice.

**The cutter and controller of the first release** (decided here, as the
ticket asked for one): a **plasma torch on a grbl 1.1 controller**.
Plasma is what cuts sheet metal on the hobby and small-shop tables the
request comes from, and grbl is the controller the CAM posts already run
through its own code (the ctest `core.cam_grbl_sim`), so the program is
checked by the controller's parser and planner before it ships. The
process's choices:

- **The torch** is switched by grbl's spindle output: `M3 S1000` fires it
  (the enable pin drives the torch's relay; S1000, grbl's default top
  speed `$30`, sets the PWM output full on too), `M5` puts it out. grbl's
  laser mode (`$32`) must be off, so that the torch stays on through the
  moves of a cut.
- **The heights** are on Z, measured from the sheet's top: across at the
  travel height, down to the pierce height, the torch on, the pierce
  delay (`G4 P`, seconds), down to the cut height at the feed, the cut,
  the torch off, up to the travel height. A torch height controller of
  the table's own keeps the cut height while it cuts; the program does not
  drive one.
- **The work zero** (`G54`) is the sheet's lower left corner on its top
  surface, the cut sheet's own origin.
- **Kerf compensation is in the path**, once: the model moves each loop
  half the kerf away from the material (`cut_sheet::kerf_compensated`,
  the same as the DXF and SVG exports) and the post writes the path as it
  is. grbl has no cutter compensation (`G41`, `G42`), and none is written,
  so it cannot be applied twice. The offset keeps lines as lines and arcs
  as arcs (mitcad#2570): an arc keeps its centre and its radius grows or
  shrinks by half the kerf; at a corner where an arc meets another piece
  the path turns about the corner on an arc of half the kerf outside it,
  or both pieces end where they cross inside it; two lines meet mitred as
  before. Every point of the path lies exactly half the kerf from the
  part, which the check for holes and notches narrower than the kerf
  measures against the part's own lines and arcs.
- **Order**: a loop only after every loop that lies inside it, so a
  part's holes are cut before its outer boundary and a part nested in
  another's hole before that hole (once a loop is cut, what it holds may
  drop or tilt); then the nearest loop, the part being cut first.
- **Direction**: the part on the torch's right (outer boundaries
  clockwise, holes counter-clockwise), the square side of the usual
  clockwise swirl.
- **Lead-ins**: straight, from a pierce point in the scrap off the middle
  of the loop's edge nearest the torch (an arc's middle, a whole circle's
  point opposite its start), along the edge's normal; at most
  `lead_in`, and at most half the way to the next path or the sheet's
  edge, so a small hole is pierced in its middle and a pierce never lands
  in a neighbour or off the sheet. No lead-out, no overcut.
- **Bend lines and marks** (engrave, score) are never cut; a Flat
  Pattern with a kerf bend's slits is refused (a laser cuts those, from
  the DXF).
- **Arcs as arcs** (mitcad#2570): the arcs and circles of a Flat Pattern
  (round holes, rounded corners, reliefs) are written as `G2` (clockwise:
  an outer boundary's) and `G3` (counter-clockwise: a hole's) with their
  centre as `I` and `J` from the arc's start, a whole circle as two
  halves from the point where the lead-in meets it. Other curves
  (B-splines, polylines, an arc curving into the part tighter than half
  the kerf) come as the lines of their points and are written as `G1`, as
  is an arc whose chord is under 0.01 mm (its end could round to its
  start, which grbl would cut as a whole turn).
- The program starts with the experimental notice, the cut sheet's name
  and notes (the sheet, the work zero, the kerf, the counts), `G90 G94
  G17`, `G21` or `G20`, `G54`, `M5`, the travel height, a comment per
  loop (`Part 3, hole`), and ends with `M5`, the work zero at the travel
  height and `M30`. Comments lose grbl's realtime characters.

**Checks**: the layout (overlaps, parts closer than the kerf, off the
sheet, holes or notches narrower than the kerf, parts not worked out) is
checked before the program is written, and the program is refused while
one fails. Tests: `core/cam/src/sheet_cut.rs` (holes and parts in holes
before what holds them; the part on the right and the pierce point in the
scrap; lead-ins kept on the sheet and off a neighbour 2 mm away; the
program read back by the G-code reader, every point on the plan, cuts at
the cut height and the feed, moves across at the travel height, the torch
on and off per loop, in inches too; settings refused in words; a plate
with rounded corners and a round hole cut as four G2 and two G3 arcs
about their centres, read back on their circles; an arc too short to
tell from a point cut as a line),
`core/model-drawing/src/cut_sheet.rs` (`kerf_tests`: arcs moved as arcs
about their centres, the corners where an arc meets a line turned round
outside and cut back inside, every point of the path exactly half the
kerf from the part) and `core/cam/tests/sim/sheet_cut_sim.rs` (four
parts, round holes as circles, a hole given as lines, a part in a hole
and a plate with rounded corners, posted in millimetres and in inches
with line numbers and run through grbl 1.1's own parser, arcs and
planner: every line taken, no alarm, no hold, eight G3 and four G2
lines, every point reached in order, every point of grbl's path on the
program's, the extents with the arcs' extremes and the end within the
rounding; ctest `core.cam_grbl_sim`). The dialogs:
`tools/ui-nest-flat-patterns-test.sh` (app/COMMANDS.md, *Nest Flat
Patterns and the cutting program*).

## API

Commands and queries of `core/model-api` (`api/cam.rs`), documented in
[reference/manufacturing.md](../core/model-api/src/reference/manufacturing.md), "CAM: setups,
operations and machines":

| Command or query | What it does |
|---|---|
| `cam_setup_add`, `cam_setup_edit`, `cam_setup_delete`, `cam_setup_move` | A setup: bodies, stock (margins round the bodies, or a body), work coordinates (origin at a point of the stock or the model, Z and X from faces, planes or axes), work offset, safe height, machine, dialect, post settings (units), probing the work zero, the work zero's machine position. |
| `cam_operation_add`, `cam_operation_edit`, `cam_operation_delete`, `cam_operation_move`, `cam_operation_duplicate` (a copy right after it, mitcad#3019) | An operation of a setup: kind (facing, contour, pocket, drill, adaptive, rest; 3D roughing, raster and waterline finishing), inputs (the stock, faces, sketch profiles, edges, sketch curves, points; bodies for the 3D kinds), tool number, depths, heights, speeds and feeds (from the tool unless set), stepover, stock to leave, direction, entry, tabs, lead, suppressed. |
| `cam_generate` | Computes the toolpaths and records each operation's input fingerprint; gives per operation its state, cut length, time and error, per setup the machine check. |
| `cam_machine_put`, `cam_machine_delete`, `cam_tool_put`, `cam_tool_delete` | The design's machines with their tool libraries. |
| `cam_machine_from_library`, `cam_machine_to_library` | Copies between the design and the user's or the project's machine library. |
| `cam_library_put`, `cam_library_delete`, `cam_library_tool_put`, `cam_library_tool_delete`, `cam_library_machine` (query) | A library's machines and tools edited in place (mitcad#2839, [Tool tables and files](#tool-tables-and-files)). |
| `cam_machines_put` | Several of the design's machines in one undo step, the operations following renumbered tools. |
| `cam_tool_uses`, `cam_tools_place`, `cam_tools_read`, `cam_tools_export` (queries) | The operations a machine's tools have, tools placed on a machine, a tool file read, the texts of tool and machine files. |
| `cam_setups`, `cam_operations` (queries) | The setups with their work frames and the operations' states (up to date, out of date, not generated, suppressed, failed with its error while the last Generate's failure holds for its inputs, mitcad#2841); a setup that cannot be computed (its work, or no machine while it has an operation to compute) with its own `error` (mitcad#2891). |
| `cam_toolpaths` (query) | A setup's toolpaths computed now, in work coordinates, with the machine check. |
| `cam_post` (query) | A setup's G-code with its dialect and units (or others), with the file extension. |
| `cam_machines`, `cam_dialects`, `cam_library` (queries) | The design's machines, the dialects, the library's machines. |
| `cam_simulate` (query) | A setup's program cut out of its stock on a height map, up to a move or to the end, with snapshots along the way (runs to the micrometre); the material left over the setup's bodies (thickness, gouges, the thickest places); rapids that cut ([Stock simulation](#stock-simulation)). |

Values are millimetres (mm/min, rpm, degrees) as JSON numbers, or
expressions with units that the design's parameters evaluate (`"0.25
in"`), so inch users enter inches; the program is written in inches with
`post.units`. A parameter's rename rewrites the expressions that name it,
and a parameter they use is not deleted (mitcad#1830). Errors follow the
api's rules: a message in words.

## UI

- The **CNC** tab of the **Make** workspace ([UI
  conventions](ui-reference/surfaces.md#ui-surfaces)): Setup (*New Setup*,
  *Machines and Tools…*), 2D Milling (*Facing*, *Contour*, *Pocket*,
  *Adaptive Clearing*, *Rest Machining*, *Drill*), 3D Milling (*3D
  Roughing*, *Raster Finishing*, *Waterline Finishing*), Turning and
  Toolpath (*Generate*, *Simulate*, *Post Process…*) (app/COMMANDS.md,
  "The CNC group").
- The **browser** shows a *CAM* folder with the setups and their
  operations (state: up to date, out of date, failed, suppressed); a
  double click edits the operation in its command panel. An operation's
  right-click *Duplicate* puts a copy of it right below it, named with
  " (2)" (the next free number) and not generated yet (mitcad#3019).
- A setup that cannot be machined (its `work`'s `error`: a bar too short
  or too thin, no spindle axis, a stock that misses the axis's plane)
  is said in the model's words while *New Setup* or its edit is open (a
  warning under the inputs from `cam_setup_work`, OK still enabled) and
  after OK in the message band with the setup's name, besides its red
  Browser row (mitcad#2837; `tools/ui-cam-setup-warning-test.sh`).
- Command panels pick faces, edges and sketch regions in the view, with
  the tool from the library (only the cutters the operation's generator
  takes, mitcad#2590: `app/cam/CamToolFit.hpp`) and the values of the
  operation; the toolpath previews while editing.
- The **3D view** draws toolpaths: cuts in one color, plunges in
  another, the moves going down along the way (ramps, helices, a ramp
  down the contour) in a third on a milling setup, rapids dashed, the tool at a chosen move; the machine's zones
  when the check finds something. Each shown setup's stock before any
  cut is drawn see-through round the part with its outline (mitcad#2552:
  a mill's box in the work frame, a lathe's bar or tube on the spindle
  axis, from the setup's `work`), also before Generate, and set aside
  while Simulate shows the stock as cut.
- *Simulate* plays the toolpaths back with the tool and the stock as cut
  at the slider's place (`cam_simulate` read once with snapshots); at the
  end the stock is shaded by the material it leaves over the part (grey
  nothing, teal to violet more, pink a cut into the part) with the
  material left in words and the legend under the slider. *Next Move*
  takes the slider to the end of the move (mitcad#3629: the source move,
  a lathe's arc and a live tool's unrolled move one however many lines
  draw them, `cam_toolpaths`' `source_moves`); the readouts say the work
  offset (`work_offset`: the hand-over's on the sub-spindle), the tool
  tip in the program's coordinates (`work_toolpath` on the
  sub-spindle), the spindle speed (constant surface speed at the tool's
  radius) and the feed; *Estimated run time* is the sum of the
  operations' `duration`, partial when one failed; *Playback speed*
  0.1× to 10×; *Show* the tool, the holder and spindle (a mill's
  `spindle_nose`), the zones and the stock.
- *Post Process…* asks for the setup's dialect (from its machine) and
  the file name, and writes the file; the dialect's settings are in the
  setup. On an operation's Browser row it posts that operation, or the
  operations of its setup selected with it (`cam_post`'s `operations`,
  mitcad#2806): each computed as in the whole setup, so with the moves it
  has in the whole program, its own tool change and spindle start, the
  program named for them and for the earlier operations left out (which
  must run first). A lathe finish without its roughing in the program
  is written as moves, not as a G70; manual G-code goes with the
  operation it follows; a setup with a sub-spindle hand-over is posted
  whole.

## Crates

| Crate | Holds |
|---|---|
| `core/cam` (`mitcad-cam`) | Tools, the tool library, outlines, toolpaths, operations, the machine model and check, the post-processors; turning (`turning/`). No model, no OCCT. |
| `core/model` | The setups and operations in the design file, their references, out-of-date marks (phase 2). |
| `core/model-api` | The commands and queries above (phase 2). |
| `app/` | The CNC group, the panels, the toolpath display (phase 2). |

## Implemented

The first round (branch `feature-1013-cam`, crate `core/cam`, ctest
`core.cam`, 55 unit tests, one of them the whole way from outlines to every dialect's G-code):

- `geom`: `Contour` (lines and arcs by bulge, rectangle, circle,
  polygon, area, orientation, reverse, start nearest a point,
  containment, segments with arc centers, validation in words),
  `Region` (an outline with islands).
- `tool`: `Tool`, `ToolShape`, `Cutting`, `ToolLibrary`.
- `toolpath`: `Move` (rapid, line, arc or helix), `Toolpath` (bounds,
  cut length, time), arc sweeps and sampling, `PathBuilder`.
- `ops`: `face`, `contour` (outside, inside, on; merged outside offsets),
  `pocket` (offset loops with islands, parts, links, middle clearing),
  `drill` (pecks); `Depths`, `Heights`, `Direction`.
- `machine`: `Machine`, `Zone`, `Spindle`, `ToolChanger` (manual,
  controller, macro with a rack), `Placement`, `check`.
- `program`: `Program`, `ProgramOp`, spindle direction, coolant.
- `post`: the `PostProcessor` trait, `Output` (modal writer, units,
  arcs or lines, line numbers, comments), the driver `post`, and the
  dialects grbl, grblHAL, RepRapFirmware, MillenniumOS, Mach3, Mach4,
  LinuxCNC, Makera Carvera and Carvera Air, Estlcam, Haas pre-NGC
  (mitcad#2901) with golden G-code per dialect.

The offsets use cavalier_contours 0.9 (MIT OR Apache-2.0) with
static_aabb2d_index and ahash (MIT OR Apache-2.0) and zerocopy (BSD-2,
Apache-2.0 or MIT), checked by cargo-deny. Its debug checks of slice
views are off in the dev profile (`core/Cargo.toml`): they fire on an
outline offset exactly to a point, which it handles without them. When
the crate is linked into the application, the third-party notices name
these crates.

### Phase 2: the model, the file and the API

- `core/model/src/cam/`: `CamState` (the design file's `cam` section:
  machines and setups, read tolerantly: a machine's controller or a
  setup's dialect MitCad does not write for, from another build, is kept
  and only the post refuses it, mitcad#2531; a section that still cannot
  be read, a value this build does not take or two operations with one
  id, leaves the design opening without its CAM with a warning, and the
  application asks before a save over the file drops it, mitcad#2581),
  `CamSetup`, `CamOperation`
  (kinds, inputs, values as `CamValue`: numbers or expressions with
  units), `CamMachine` (a machine with its `CamToolLibrary`; `CamTool`
  with its kind: flat, ball, bull, drill, chamfer, engraver; shank
  diameter, stick-out, holder), `outline` (the kernel's curves and the
  sketch's segments as outlines of lines and arcs in the work plane,
  chained, each end to the nearest other end within 0.001 mm so that a
  curve sampled in pieces shorter than that is followed piece by piece,
  and nested into regions), `library` (machine files in the
  user's and the project's folder).
- `core/model/src/document/cam.rs`: the commands (one undo step each,
  no recompute), the work frame and stock, the operations' outlines and
  toolpaths through `mitcad-cam`, fingerprints and out-of-date states,
  the program, the machine check and the post.
- Tests: `core/model-tests/cam` (ctest `core.model.cam`) on the mock
  kernel, and `cam/outline.rs`'s own.

The spindle assembly and its collision check (phase 2, on this
branch): `spindle` (`SpindleModel`, `SpindleAssembly`, `SpindlePart`,
`PartKind`, `Frustum`, reading a design's bodies), `collision`
(`Obstacle`, `check_collisions`, `CollisionReport`, the convex distance
in `collision/gjk.rs`), `post::post_with_lines` (the lines of each move),
the router spindle's design `resources/cam/router-spindle.json` and its
reader `mitcad_model_api::cam_spindle`.

Phase 2, operations and posts: `ops::entry` (plunge,
ramp, helix with their fallbacks), tabs and leads on contours,
`ops::adaptive` (adaptive pockets and facing, `engagement`), `ops::rest`
(rest clean-up after a bigger tool), chip-breaking pecks and
`DrillCycle` on drilling toolpaths, canned cycles and probing the work
zero in the posts, golden files of every dialect in inches and of peck
drilling in `core/cam/src/post/golden/`.

### Phase 3: the stock simulation

- `core/cam/src/stock.rs`: `Grid`, `HeightMap` (a box, a mesh seen from
  above, `cut_line`, `cut_move`, runs), `Cutter` (the ends' profiles),
  `simulate` (with `RapidCut`), `remaining` (`Remaining`, `Thickness`);
  the collision check's `StockModel` (as cut by default, before the cut
  as an option) in `collision/`.
- `core/model/src/cam/simulate.rs` (the query's options) and
  `core/model/src/document/cam/simulate.rs`: `cam_simulate`
  (reference/manufacturing.md, "CAM: stock simulation").
- The app: Simulate draws the stock as cut and, at the end, the material
  left (`app/cam/CamStock.*`, `app/cam/MainWindowCamStock.cpp`,
  `app/view/CamStockOverlay.cpp`; the colour roles `CamStock`,
  `CamLeftThin`, `CamLeftThick`, `CamGouge`).
- Tests: `core/cam/src/stock/tests.rs` (a flat end mill's pocket floor at
  its depth, a ball's groove of its profile, a V-bit's cone, a rapid
  through the stock, a faced stock leaving nothing, a gouge),
  `core/cam/src/collision/tests.rs` (a nut through material already cut
  away, as cut and before the cut), `core/model-tests/cam`
  (`simulate_tests.rs`), `app/tests/cam_stock.cpp` and the CAM UI test.

Phase 3, the tool changes: `gcode` (`GcodeReader`, `GMove`, the round
trip of every dialect's program), `post::ChangeLines` (each change's
lines in `Posted::changes`), `collision::check_tool_changes` and
`check_with_tool_changes` (a macro changer's moves and the travel after
each change, `Collision::change`).

### Phase 3: 3-axis machining

`ops::surface` (`Surface`, `SurfaceCutter`, `Contact`: the drop-cutter on
triangle meshes), `ops::zlevel` (the grid's contours, polylines within a
tolerance), `ops::roughing` (`Roughing3dOp`), `ops::raster` (`RasterOp`)
and `ops::waterline` (`WaterlineOp`) ([3-axis machining](#3-axis-machining));
in the model the operation kinds `roughing_3d`, `raster_finish` and
`waterline_finish` with body inputs and a boundary (reference/manufacturing.md, "CAM:
3-axis operations"), and the CNC group's 3D Roughing, Raster Finishing and
Waterline Finishing. Tests: the drop-cutter against planes, points, edges
and a sphere's mesh (within 1e-6 mm where it rests on a corner of the
mesh), a raster over a hemisphere leaving the two balls' scallop, a
waterline round a cylinder at its radius and the tool's, a stepped block
roughed with its stock to leave; the area faces cover seen from above
(`covered_tests.rs`: overlaps, touching corners, a ring's hole, a bowl
and its halves, a whole sphere folded over itself) and a bowl's face as
the Boundary in the model (`boundary_faces_5415_tests`).

## Open questions

For the owner; the defaults above hold until answered.

1. **Where CAM lives:** setups and operations kept with the design (like
   drawings), not on the timeline: agreed?
2. **The reporter's controllers first:** grblHAL and RepRapFirmware /
   MillenniumOS are the reference dialects for testing with the
   reporter; should their output be sent to the reporter for a dry run
   (air cutting) before phase 2 is merged?
3. **MillenniumOS's start:** the header homes (`G28`) as its example post
   does, and does not probe the work zero (`G6600`); should probing be a
   setup option?
4. **Mach3 and Mach4 dwell units:** written in seconds; Mach3 has a
   setting that reads `G4 P` as milliseconds. Keep seconds?
5. **The modelled machine:** zones as boxes now; should the machine be a
   MitCad design of its own (bodies and joints for the axes) in phase 4,
   or a simpler box model with named parts?
6. **Tool library location:** per machine in the user's settings with a
   copy in the project (proposed), or per project only?
7. **Imperial users:** inches only in the output (proposed), or tool
   libraries and feeds entered in inches too?

## Next steps

Phase 1 left on this branch, then phase 2:

- [x] Ramp and helix entries for pockets and closed contours (no straight
      plunge for non-center-cutting tools).
- [x] Holding tabs for outside contours; lead in and out arcs.
- [x] Adaptive (constant engagement) clearing on cavalier_contours'
      booleans.
- [x] Rest clean-up at the corners for a smaller tool after a bigger one.
- [x] Rest machining from the stock as earlier operations of the setup,
      or a chosen one, cut it (mitcad#2821).
- [ ] Rest material between pocket loops at sharp corners (a check that
      reports what the stepover leaves, then corner clean-up moves).
- [x] Canned drilling cycles (G81, G83) where the dialect has them, as a
      setting.
- [x] Setups, operations and the tool library in the model and the
      design file; operations' inputs from faces, sketch regions, edges,
      sketch curves, points and the stock; out-of-date marks (sections
      of the bodies at a height are left for the 3-axis phase).
- [x] The API commands and queries above, documented in reference/manufacturing.md.
- [x] The CNC group, command panels, the browser's CAM folder, toolpath
      display, Simulate, Post Process… writing a file, Machines and
      Tools… (app/COMMANDS.md, "The CNC group").
- [ ] Third-party notices for cavalier_contours and its dependencies
      when the app links the crate.
- [x] Height-map stock simulation and the comparison with the part
      (phase 3: `stock.rs`, `cam_simulate`, Simulate's stock; the
      collision check with the stock as cut).
- [x] The macro changer's lines checked against the zones (a small
      G-code reader), and the travel after each tool change.
- [ ] The tool changes' contacts in `cam_generate` and the view (the
      model and the api do not run the collision check yet).
- [x] 3-axis roughing by levels and raster and waterline finishing on
      meshes (ball and bull cutters).
- [ ] Scallop finishing (constant stepover along the surface) and pencil
      passes in the corners the finishing tools leave.

## Nest Parts

mitcad#3362 (GitHub mitcad/Mitcad#1127): parts of the design laid out on
stock sheets for a CNC router, a milling setup per sheet, and one PDF of
the job with a page per sheet. The commands are in
`core/model-api/src/reference/manufacturing.md`, "Nest Parts"; the application's
**Nest Parts…** and **Export Nest PDF…** in `app/COMMANDS.md`.

**One job design.** Parts from several designs are collected in one job
design first with Insert Component or Choose Linked Parts…; a part is a
body as an occurrence places it, a component placed twice gives two
parts (or one part with two copies).

**Each part** lies on a planar face (its largest unless one is chosen),
machined from above. What is packed is its outer outline seen along the
face's normal, as a cut sheet's part has it (`cut_sheet::silhouette`);
pockets and blind holes stay machining of the blank. Its thickness is
its extent along the normal; it has a single nominal thickness when a
flat face faces up at its top and one faces down at its bottom (within
the import's 0.01 mm). The job has one thickness (given, else the parts'
most common); a part of another thickness, and a part without a nominal
thickness, is listed and not placed.

**Grain.** A part's grain runs along its length or its width (its
outline's longer or shorter side), is free, or is left as the part has
it: a BUILD panel's own grain (its record's, else along its longer
side, as the Cut List has it, `wood_list::grain_of`), an ordinary body
free. A stock sheet's grain runs along its width (the default) or its
height. A part with grain is turned only so that its grain runs along
its sheet's (two turns, half a turn apart); a free part takes any
quarter turn.

**The stock** is rectangles of several sizes (as many as needed, or a
count) and offcuts, each a closed sketch profile without holes, concave
ones too. All have the job's thickness.

**The packing** (`core/model-drawing/src/nesting.rs`) is bottom-left
fill on the true outlines: the parts largest first, each on the first
sheet in use where it fits, at its lowest, then leftmost valid place
among those where its box touches the edge clearance or the spacing of a
part there, slid down and left while it stays valid. Valid: its outline
inside the stock's contour, at least `edge` from the contour, at least
`spacing` from every other part (exact distances between the polygons,
the outlines' arcs flattened to 2°). Offcuts are in use from the start,
so they fill before a new sheet is taken; a new sheet is, of the sizes
left on which the part fits, the one the next parts fill best (the share
of its area they cover on an empty sheet, the smaller of two as good).
Stocks of both grains are packed one grain at a time, the offcuts'
first. A part larger than every stock and a part left when a counted
stock ran out are listed. A part's holes are not used for smaller parts.

**The layout is kept** with the design's CAM (`mitcad_model::cam::nest`):
the sheets with stable ids (`S01`, `S02`, …) in the order taken, each
with its stock's contour and its place in the design (side by side right
of the design, the undersides at Z 0); each copy with its source (body
and occurrence), its key (`S03-7`: the sheet's id and its number there in
reading order), its name (its component's, `Component/Body` when the
component has several bodies, a root body's own), its cut size and its
placement. Reopening the design gives the same layout; the model is not
nested again until Nest Parts runs again.

**A setup per sheet.** Each sheet has a milling setup named by the nest
and the sheet's id. Its bodies are the copies on the sheet where the
layout places them (machined face up), its stock the sheet's box as
thick as the job, its work zero by default the stock's top corner at
the lowest X and Y. An operation's face, edges, sketch or point is
picked on the part's source in the design and machines every copy of
that source on the sheet (each moved from the source to the copy:
`document/cam/nest.rs`, `cam_nest_moves`); a source with no copy on the
sheet adds nothing there, so that one operation suits every sheet, and
the sheets' setups can copy a template setup's operations. Router Edge
milling runs its Router Edge's centre lines on every copy of the
feature's body on the sheet, each moved as the picks are; a sheet
without such a copy refuses it in words (mitcad#3698). The view draws
the copies of the visible nest setups' sheets, and a face, edge or
vertex clicked on a copy is its source's, with the source's occurrence
(`app/COMMANDS.md`, "Nest Parts"), so the inputs can be picked on the
sheet as well; a selection of a hidden source is highlighted on its
copies only, and the copies stay on their sheets while a joint's drag or
animation, a motion study or an explode view's playback moves their
sources (mitcad#3758). Parts linked from designs of other projects (Insert
Component with chosen parts, copied into the job's project) nest as the
design's own, each copy keeping its linked source. Generate,
Simulate and Post Process… then write each sheet's program for its own
work zero. Nested again, a sheet whose id stays keeps its setup and its
operations; the setups of sheets no longer there are deleted. A nest's
sheets are not machined on a lathe.

**The PDF** (`nesting::pdf_pages`): one page per sheet (A3 landscape) in
the sheets' order, titled by the nest and the sheet's id with the page's
number, the stock's size, thickness and grain; the stock's contour and
the parts to scale; inside each part its key, name and cut size (in the
design's length unit) when they fit, else its key alone; and the list of
every key on the page with its part's name and cut size, so that copies
of one name and small parts are told apart.

## Picked sketch curves that do not make areas (mitcad#5835)

A Pocket, an Adaptive Clearing and a Contour beside its curves (`inputs`
of kind `curves`) read the picked curves' closed outlines one by one
(`Outlines` in `core/model/src/document/cam.rs`). An outline that crosses
itself, and outlines that cross each other, are left out together with
every outline nested in or round them (a counter cannot be told from an
island once its outline is in doubt); each kind is named once in the
operation's notes, in words, with the sketch repair that mends it (Merge
Regions, Check Sketch). The other outlines are cut as before. An open chain
beside closed outlines, without Stock Contours, is left out with a note
offering Join Open Ends; alone it still asks for Stock Contours. With no
valid outline left the operation fails with the first reason. Picks of
regions and faces are not affected; V-Carve's own picks follow when its
curve input is in.

## Micrometre crossings in every operation's offsets (mitcad#5918)

Pocket's rings find where two pieces of an offset cross by which side of
each other their ends lie on, whatever their length (mitcad#5770, under
Pocket above). The same test now finds every crossing the offsets cut at
(`core/cam/src/ops/pocket_islands.rs`):

- where an outline's own offset crosses itself, for arcs as for straight
  pieces: a line crosses an arc, and two arcs cross, where the line meets
  the arc's circle, or the circles meet, on the side of each arc's chord
  that its arc lies on. The joining arcs at the corners of a ring round
  finely sampled curves are shorter still than its straight pieces. A line
  that only touches a circle, circles that only touch or share a center,
  and arcs too flat to give their circle exactly (radius over 10 m) still
  go to the offsets' own intersection;
- where the loops of different outlines cross (an outline and an island,
  two islands). The offsets' own step takes two pieces a few micrometres
  long meeting at a small angle as parallel there too, so the rings of two
  outlines that meet so could be kept or left out whole (`loop_crossings`).
  The pieces of the loops between the crossings are then kept when they
  are the offset's distance from every other outline, tried also halfway
  along each piece (`valid_slices`): the offsets' own step tries a piece
  only a stretch or two past the crossing, and where the stretches are a
  few micrometres long that point is still within the distance tolerance
  of the other ring, so the piece that runs on inside it was kept;
- where an outline's own offset crosses itself when the outline is drawn
  in straight pieces that the offsets' own intersection takes as parallel
  where they turn (a curve sampled every few hundredths of a millimetre):
  its raw offset is then cut and kept as a folded one is, even where it
  does not fold. Where such an outline has only straight pieces, its raw
  offset is made with each inner join trimmed where the two offset lines
  meet (`straight_raw_offset`, also for open outlines). The offsets' own
  raw offset joins two such pieces as lying on one line and keeps the
  first one's untrimmed end, d (1 - cos θ) nearer the outline than the
  ring. In the counter of the o at 16 mm text in 150 steps a curve, its
  ring 1.5 mm in, that is 0.13 µm, more than the offsets' distance
  tolerance, so the ring was left out and Contour inside found that the
  tool did not fit. Where the next piece is shorter than that end lies
  past its start, the ring also zigzagged round the bend;
- where an open outline's offset crosses itself, the offset to its other
  side, and the circles of the offset's radius round its two ends
  (`open_offset`). Each stretch between two crossings is kept when every
  point of it is the offset's distance from the outline. The stretches
  kept are joined in their order along the offset, and a fold's own loop
  too small for a tool is dropped. An open outline whose offset does not
  fold is offset as before.

Every operation that offsets outlines takes its offsets from there
(`ops::pocket::shape_offset` for closed outlines, `ops::pocket::open_offset`
for open ones): Pocket, Contour (closed outlines on either side and open
ones), Adaptive Clearing (its walls and its Minimum Cutting Radius),
Rest Machining (the room the bigger tool reached and the walls), 3D
Roughing (the room at each level and the material grown from it), Stock
Contours, and the turning profile's nose offset. `ops/path.rs` offsets
nothing itself: it only reads the areas the offsets make. A shape whose
offsets have no such crossings is offset as before.

The engine tests `ops::pocket::offsets_5918_tests` run each operation on
the cases that broke Pocket: the default font's "Lyz" at 8 to 20 mm and
the counter of its o at 16 mm, with end mills of 1 to 6 mm, the outlines as
given and as Pocket takes them. They also run each operation round two
round islands, drawn as thousands of arcs, whose rings meet at a fifth of
a radian in arcs a few micrometres long, and a turned groove drawn in
pieces of 10 and 1 µm by turns. Each test checks that every pass keeps the
tool's radius off the outlines (less 1.5 µm), and that the passes come
within 0.02 mm of every place where the tool touches an outline from its
side. Rest Machining is checked in the L's inside corner, where the tool
fits touching both its edges, and where the two islands' rings meet, the
places the bigger tool left. Stock Contours runs round each letter in a
stock of its own: with all three in one, the rings round the L and the y
close the L's inside corner off from outside the stock, which Stock
Contours refuses by design. When Contour or Adaptive Clearing fails on
the letters, the test's message gives each outline's own offset steps and
loops and the region's loops.

Where the rings of islands meet all round a space the tool fits in, the
offsets keep that space as a ring of its own inside the hole the
islands' rings make. At 16 mm text with a 3.175 mm tool, the y's left
arm, its tail and the L's foot close in such a space, about 0.6 mm² for
the tool's center. The areas the operations read from the offsets
(`ops::path::Area`) took a point as inside when it was inside an outer
ring and in no hole, so they left that space out. They now count the
outer rings round the point against the holes round it. Adaptive Clearing
planned no front there, and only its wall loops went round the space. Each
plunged into it, and a ring round a plunge's hole takes far more than the
maximum engagement, so the pocket was refused at every smaller step. It
now opens the space as any other part, from its middle. Rest Machining,
3D Roughing, Raster and Waterline read the same areas; they change only
where an outer ring lies inside a hole. An engine test checks Adaptive
Clearing in a pocket closed in by four islands whose rings meet across
gaps narrower than the tool. 3D Roughing keeps
the tool's center off the letters (mitcad#1829). In 3D Roughing the rings
of two islands cannot meet: its pocket runs on the material grown by the
tool's radius, so the islands shrink by the radius before the rings grow
them back.
