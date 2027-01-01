# CAM: toolpaths for CNC milling

MitCad's CAM (mitcad#1013) turns bodies and sketches into toolpaths and
writes them as G-code for the controller of a CNC router or mill, and
turns parts on a 2-axis lathe ([Turning](#turning)), with live tools on
its C axis ([Live tools on the C axis](#live-tools-on-the-c-axis)). This
page is the design: the libraries it uses, the controllers it writes for,
the scope by phases, the data model, the machine model with its
collision zones and tool changers, the post-processors, simulation, the
API and the UI. The first round (the crate `core/cam`, see
[Implemented](#implemented)) is on its own branch and is not merged into
features yet.

Contents: [Libraries and controllers](#libraries-and-controllers) ·
[Decisions](#decisions) · [Phases](#phases) ·
[Data model](#data-model) · [Tools](#tools) ·
[Machine model](#machine-model) · [Tool changers](#tool-changers) ·
[Spindle assembly](#spindle-assembly) ·
[Operations](#operations) · [Post-processors](#post-processors) ·
[Simulation and checks](#simulation-and-checks) · [Turning](#turning) ·
[Sheet cutting](#sheet-cutting) · [API](#api) ·
[UI](#ui) · [Crates](#crates) · [Implemented](#implemented) ·
[Open questions](#open-questions) · [Next steps](#next-steps)

## Libraries and controllers

Only projects under MIT, Apache, BSD or BSL licences may be used as code
(the [licence policy](development.md#licence-policy)); GPL and LGPL
projects are read for ideas and behaviour only, never copied or ported.

Two libraries are used. **cavalier_contours** (MIT OR Apache-2.0, pure
Rust) offsets polylines of lines and arcs, arcs kept as arcs, with islands
(shape offsets), and does their booleans; it serves the tool radius
compensation and offset pocketing. **boostvoronoi** (BSL-1.0) is
Boost.Polygon's segment Voronoi diagram ported to Rust, Fortune's sweep
for points and segments on integer coordinates with exact predicates; it
serves V-Carve's medial axis (mitcad#5828, [V-Carve](#v-carve)).

The controllers: grbl 1.1 (GPL-3.0)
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
their firmware is built on Smoothieware) change and measure the tool with
`M6 T<n>` (the Carvera
from its six-slot changer, the Air at a manual change position), turn
the spindle with `M3 S` only (`M4` is not wired), blow air with
`M7`/`M9`, dwell with `G4 P` in seconds, pause with `M600`, go to their
clearance position with `G28` (not a homing move there), have no canned
drilling cycles, and take `.cnc` files; Estlcam's CNC controller
(mitcad#2625) reads only G0 to G3 (one G code
a line, the motion on every move line, arcs by I and J in the XY plane,
helices but no whole turns), absolute coordinates in its one work zero,
and the M codes `M00`, `M01`, `M03`, `M05`, `M06`, `M08` to `M11`; it
skips every other code without a message, takes its units from its own
settings, has no dwell and no end command, and opens `.nc` files; Haas
mills on the classic control, the one before Haas's Next Generation
Control (pre-NGC; mitcad#2901) take a program between `%`
lines with an `O` program number, read a number without a decimal point
in their least increments (a feed with Setting 77 off) and `G4 P` without
one in milliseconds, move each axis at its own full rate in a rapid (so
a G0 of X and Y together is not a straight line), bring Z up to machine
zero themselves for `T M6`, and take one M code a line; the MASSO G3
controller (MASSO G3 and G3 Touch, for mills and routers; mitcad#5414)
skips every line it cannot run without stopping,
changes the tool with `T M6` (the T word first) and takes the tool's
length from its tool table or its tool setter at that change (no `G43`
or `G49` in its list), reads `G4 P` and `G82 P` in milliseconds, has
`G73`, `G81`, `G82` and `G83` with `G98`, `G99` and `G80`, `M7` mist,
`M8` flood and `M9` (no air blast command), comments in parentheses
that may not nest, `G53` on the move's own line, work offsets `G54` to
`G59`, tools 1 to 100 in its spindle, and prefers `.nc` files;
RichAuto's DSP hand controllers (AutoNow A1X, B1X and B5X; mitcad#6457)
ignore `F`, `S`,
`T` and `G54` until their settings say otherwise, change the tool with
the T word, have no code that waits for the operator, take arcs with I
and J from the start and `G04` in milliseconds, and are run in
millimeters.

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
   only in the written program (G20) when asked, and in what the
   application shows: its dialogs are in the design's length unit, the
   player's coordinates and feeds in the setup's Program Units
   (mitcad#6456, `app/COMMANDS.md` "CNC dialogs in the design's unit"), its
   other texts in the design's (mitcad#6458, "The other CNC texts in the
   design's unit"; mitcad#6478, "More CNC texts in the design's unit";
   mitcad#6495, mitcad#6644, mitcad#6648 and mitcad#6503,
   `app/command-notes/cnc-refusals-design-unit.md`; mitcad#6650,
   `app/command-notes/insert-template-tables.md`),
   turning's Surface Speed in ft/min in an inch design.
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
11. **CAM uses the design's own things** (mitcad#7215): its bodies,
    sketches, materials, parameters, units and libraries. It keeps no second
    list of something the design has. What only CAM needs is a value of the
    design's own thing (what a material cuts like) or CAM's own (a tool, a
    machine). See [The stock's material](#the-stocks-material).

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
   outside diameters and bores, drilling on center, grooving, parting
   off and threading from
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
  date ([below](#what-puts-a-toolpath-out-of-date)).
- **Program:** the setup's operations in order with their tools,
  spindle and coolant (`Program`), what a post-processor writes.

### What puts a toolpath out of date

Generate records with each operation a fingerprint of all its toolpath is
made from. While it is the same the toolpath is up to date, and Generate,
Simulate and Post Process take the one kept; when anything in it changes the
operation shows as out of date and is computed again. It takes in:

- **The operation:** its kind and settings, picks, tool and every value
  typed in it. Not its name, its notes, its eye, Generate in Background, or
  a Contour's Width and Height of Cut, which are the calculator's.
- **The setup:** its machine and all that is set in it, as its work
  coordinates, stock and heights, with their values. Not
  its name or its eye. Where its toolpath patterns put the copies counts
  only for an operation that looks for room round it at every copy
  ([Toolpath patterns](#toolpath-patterns)). Its fixtures count for a drilling, a Deburr, a
  Trace and a Texture, and for all when the setup names no bodies. Of a lathe's points profiles only
  the one the operation follows counts.
- **The values the stock's material gives,** not the material (mitcad#7215):
  the spindle speed, feed, plunge feed and step down an operation leaves
  empty ([The empty fields of an operation](#the-empty-fields-of-an-operation)),
  and the share of its mill a Thread Milling's passes go by.
  Another material on the body puts out of date exactly the operations whose
  values change; a new name, density or look, or another material that is
  cut alike, puts out none.
- **Values as they evaluate.** A value counts as the number its expression
  gives now, so a parameter that changes puts out of date what uses it,
  and one that is only renamed does not. The values are listed once, field
  by field, in `core/model/src/cam/values.rs`. The same list renames a
  parameter or a table in them, refuses to delete one they use and refuses
  an expression that means nothing. A new field does not compile until the
  list says whether it is a value.
- **What it picks:** the bodies and sketches of its picks and where their
  occurrences place them.
- **The setup's bodies,** picked or not, where the toolpath is made from
  them (`core/model-cam/src/document/cam/bodies_read.rs`):

  | Operation | Counts the setup's bodies |
  |---|---|
  | 3-axis operations | when it picks no body of its own |
  | Turning, and live tools on a lathe | always |
  | 2D Chamfer, Helical Bore, Thread Milling, Deburr, Adaptive Clearing, Texture | always |
  | Pocket | with Stock Contours |
  | Contour | outside or inside, when edges or sketch curves are picked: these can be an open outline, and the bodies tell which side of it the part is on. Not for faces, sketch profiles and whole sketches, which are closed |
  | Facing, Drill, Rest Machining, Router Edge milling, V-Carve and its clearances, Trace | no |

- **Earlier operations,** where it goes by what they cut: Rest Machining, a
  drilling with an Auto Top or a tool that cannot cut from solid, a V-Carve
  Clearance, a Deburr, a Texture with Skip Strokes in Air, turning into undercuts and bores.

Since mitcad#6617 the Feed Height, the Ramp Feedrate, the leads' lines, the
Lead-Out's radius, a typed text's height and angle and a pattern's spacings
count as values, and the bodies as in the table. Operations of older designs
that use one of these show as out of date once: those with such a value, an
Adaptive Clearing, a Pocket with Stock Contours, and a Contour outside or
inside that picks edges or sketch curves, or that has a lead or a tangential
extension on closed picks. Generate brings them up to date.

Since mitcad#6938 the 3-axis operations, Deburr and the operations that start
from a stock body mesh the bodies to their own surfaces, within 0.01 mm: on
some curved faces the mesh stood farther off before, and the path changes
there. Those of older designs show as out of date once.

Since mitcad#8008 the calculator gives the empty Step Down, speed and feeds of
the roughing operations. Those of older designs whose values are others now
show as out of date once; the rest stay up to date.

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
Library lists them by the place they are in, This design, This project
and My library, before the common holders. Code:
`core/cam/src/holder.rs` (`holder_from_mesh`),
`core/model-cam/src/document/cam/part_holders.rs`.

### More milling kinds

Besides flat, ball, bull nose, drill, chamfer mill and engraving cutter, a
milling tool may be one of the other tool types tool library files bring (model `ToolKind`,
`core/model/src/cam/mod.rs`; fields with their defaults):

| Kind | Fields | The tool's diameter |
|---|---|---|
| `spot_drill` | `point_angle` (90) | its body |
| `countersink` | `angle` (90), `tip_diameter` (0) | its largest |
| `tapered` | `taper_angle` a side (3), `tip` `flat`/`ball`, `tip_diameter` | at the top of the flutes, at least the taper's width there (with a ball tip no more than the shank's) |
| `face_mill` | `corner_radius` (0) | cutting |
| `slot_mill` (T-slot, keyseat) | `corner_radius` (0); the flute length is the head's height | the head |
| `dovetail_mill` | `angle` between end and side (60); flute length = head height | its largest (at the end) |
| `lollipop` | | the ball |
| `tap` | `pitch`, `left_hand`, `forming`, `tap_drill` (a hint) | nominal |
| `thread_mill` | `angle` (60), `pitch` (several rows of one pitch over the flute length; none: single-form), `tip_radius` (partial-profile; none: full), `left_hand` | cutting |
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
a flat tip, as a V-bit). A tapered mill with a ball tip is the engine's
`tapered_ball_end_mill` (`ToolShape::TaperedBall`: the ball, then the cone
tangent to it), as wide as the cone is at the top of the flutes or as the
shank, the smaller (`CamTool::engine_tool`; some catalogs list a taper that
would pass the shank). Raster, Waterline and Round Finishing and 3D Roughing
cut with it; what needs a flat end (Pocket, Horizontal Finishing) and Slope
Finishing refuse it in words. The stock simulation, the player, the collision
check and the comparison with the part have its sides as well as its ball
(`stock::Cutter`). A Deburr alone cuts with a lollipop and a dovetail
mill, from below. Every operation refuses the others in words
("Tool 3 is a tap: no milling operation uses taps yet.", "Tool 5 is a
probe, which never cuts.") until the operation that uses them comes. `CamTool::profile`
(`tool_profile.rs`) gives each milling tool's revolved outline (cutting
end, neck, shank) for drawing it; the simulation and the collision check
do not read it yet.

**A Facing cuts with a face mill** (a fly cutter is one, by its cutting
diameter; mitcad#8001): the engine's tool is a flat end mill of that
diameter, or a bull nose one with its corner radius
(`CamTool::engine_for`), for the toolpath, the automatic stepover and
speeds, and the simulation. A face mill does not cut at its center, so
`ops::check_ways_down` follows the finished toolpath, of rows and of
adaptive loops: wherever the tool goes down, or travels at the rapid rate
below the stock's top, the whole cutter and what is above it must be clear
of the box round the stock as it began, and of the stock at every copy of
the setup's toolpath patterns. Otherwise the Facing is refused in words
with its place: for an Area that ends more than 1 mm inside the stock's
edges, for one. A live tool's Facing goes through the same check on the
face and on a plane; on the diameter, where the stock goes round, a face
mill is refused. Every other operation refuses face mills.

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
without a tool, or one edited into another setup without one, takes the
first such bit). A bearingless CNC bit can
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

`core/model/src/cam/tool_library.rs`, `core/model-cam/src/document/cam/tool_libraries.rs`.

- A **standard library** holds tools without numbers: `cam/tools/<id>.json` beside the machine
  files, in the user's library folder (which may be a folder the shop shares) or a project's
  `cam-library`. Several may exist (a shop library, router bits, a vendor's). Each tool has an
  `id` (`t-` and 12 hexadecimal digits, made once) and a `version` counting its edits. Milling
  and lathe tools alike: a lathe tool goes onto lathes only. A
  drill, spot drill, countersink, reamer or tap goes onto any lathe (`ToolKind::cuts_on_centre`):
  without live tools it sits in a static holder on the spindle's axis (no operation cuts with
  it there yet).
- A **tool crib** is a library machine's numbered tools, as before. An entry added from a
  standard library (`cam_crib_add`) names it in `source` (library, file, tool id, version) and
  may keep fields as its own (`own`: `name`, `shape`, `diameter`, `shank_diameter`,
  `flute_length`, `flutes`, `neck`, `tool_material`, `catalog`, `holder`, `length`, `cutting`,
  `cutting_data`, `insert`).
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
- The **Tools** tab of the CNC Libraries window (Tool Library…; [below](#where-cnc-items-live))
  shows all three: make libraries and their tools, add them to a crib (menu or drag, with a
  number), see each crib tool's status, and update a crib from its library or a design from its
  crib after seeing every changed value. Under the table are the chosen tool's picture, as in
  Edit Tool (a lathe tool's insert on its holder), and its values. What a crib's
  tool keeps as its own, or a design's tool has other than its crib, is marked as a print item's
  copy is (mitcad#7111): the tool's name bold with its `*`, each such value's name bold with an
  arrow back to the library's value, the number of changes with **Reset All**, and **Changed
  only**. The rules are the ones above: an arrow is `cam_crib_back_to_library` with its field in
  a crib and `cam_design_tool_update` with its field in a design. The size columns and the values
  are named for the tools listed, as Edit Tool names them: Diameter, Flutes, Flute Length and
  Stick-Out; Holder Size (boring bars alone: Bar Diameter), Depth of Cut and Overhang of lathe
  tools; Size, Flutes, Depth of Cut and Stick-Out where both are listed. An operation's From Tool
  Library… names them the same way.
- In the Browser a setup is in the warning's color when a tool its operations cut with has other
  values in the machine's crib now (and those operations too, the tool in their tooltips); its
  menu's **Update Tools from Crib…** shows the changes and updates the design when agreed. Nothing
  cuts differently until then.
- **Build from Cribs…** makes library tools of your machines' tools: the same tool of the same
  name in several machines becomes one library tool (never two tools of one machine: an up-cut
  and a down-cut bit look alike), each machine's tool linked with its values unchanged and the
  fields where it differs (stick-out, a name) kept as its own; a holder or speeds the machines do
  not share stay each machine's. **Import Tools…** adds a file's tools (a tool
  library, `.tools`, a tools or machine file) to the library shown.
- Its **Add Tool / Edit Tool** (also Machines and Tools…') has tabs: Cutter, Insert (a
  turning tool or boring bar: ISO insert and holder codes, angles, hand, back angle), Shaft,
  Holder, Cutting Data and Info, with a live picture (a router bit's profile, a lathe tool's
  insert on its holder); a machine's tool has its number, offset and live holder above the
  tabs. A crib entry's own values are named and Library Value puts the library's back. A
  field left as shown keeps the stored number exactly (a thread's 60 degrees, an insert's
  angles), and insert angles or a hand that the codes do not give are kept as typed.
- A grooving, parting or threading tool has a **Code** in Edit Tool (`turning::codes`, query
  `cam_lathe_code`): the holder's, the insert's, or both with a semicolon between them. What it
  says is filled in as it is typed, and picks the kind: MGEHR 2020-3 (3 mm wide, 20 mm shank,
  outside, right hand), MGIVR 2520-3 (smallest bore 25, bar 20, 3 mm wide), SPB26-3, SER
  2020K16, SNR0016Q16, MGMN300, 16ER AG60, 16ER 1.5 ISO. What it does not say stays as it was.
  A parting insert's number is a size, not its width: SP200 is 2.2 mm wide, SP300 3.1 and SP400
  4.1. For another size, or the blade alone (SPB26-3), no width is filled in: measure it, as the
  part would come out too short by the difference.
  The code is kept as the part number.

The **Machines** tab of the CNC Libraries window (Machines and Tools…,
Machine Library…) works on a design's machines and on your library's and
the project's (mitcad#2839, GitHub mitcad/Mitcad#902): a library's
machines are edited in place
(`cam_library_put`, `cam_library_delete`, `cam_library_tool_put`,
`cam_library_tool_delete`; a new version of the machine's file each,
nothing of a design changes), and designs that copied a machine keep
their copy. Where tools go is the model's (`core/model-cam/src/cam/tool_files.rs`,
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
named, and with what is to be checked: a thread mill's record does not say
which way it cuts, so the import asks to look at its Left Hand
(`cam_tools_read`).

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
- `max_feed_z` (Maximum Z feed per minute, mm/min; empty: `max_feed`), on
  a mill or a router only: the fastest it feeds straight up or down. The
  calculator holds plunge and hole feeds to it, and the check below finds
  what goes up or down faster. The ways MitCad itself adds at a feed for
  going across (a tab's rise, a lift of Adaptive Clearing or Slope
  Finishing and the way down onto floor already cut) are slowed to it on
  the same path (`Toolpath::hold_vertical`);
- `zones`: boxes in machine coordinates the tool and the nose must not
  touch: clamps, a vise, the tool rack, a dust shoe's brackets, a 4th
  axis, the gantry's sides. A zone is a box for now; meshes of a
  modelled machine (a design of the machine itself, its bodies placed by
  its joints at the axes' positions) come with the simulation phase;
- `tool_changer` (below) and `park`, where the spindle goes at the end;
- `tool_change_z` (Tool Change Height, machine Z; empty: 0): where
  LinuxCNC, Mach3, Mach4 and Centroid CNC12 go straight up to (`G53 G0 Z`) before every
  tool change and at the end (Post-processors). A little under machine
  zero, as -2 mm, keeps the spindle off the Z home switch;
- `acceleration` (Acceleration, mm/s²; empty: 600) and `corner_tolerance`
  (Corner Tolerance, mm; empty: 0.01, the G64 P the LinuxCNC post
  writes), typed by the user (never read from a controller's files): the
  **machine time**. Every milling time MitCad
  shows (`cam_generate`'s and `cam_toolpaths`' `duration`, the timeline)
  is the time the machine takes, not the length at the feed: each move at
  its feed or the rapid, an arc held to `sqrt(a r / 2)`, each corner to
  `sqrt(a R / 2)` for the blend arc `R` the tolerance allows, the speed
  rising and falling at the acceleration (`Toolpath::machine_duration`).
  With 600 mm/s² and G64 P0.01 it times programs within
  about 2 % of the LinuxCNC timing sim, where the length at the feed was
  30-45 % short. Adaptive Clearing picks by it whether a long pocket is
  started from its middle or its end. Lathe times are as before.
- `acceleration_z` (Z acceleration, mm/s²; empty: `acceleration`), on a
  mill or a router only, for the machine time alone: straight up or down
  the speed changes at it, across at `acceleration`, on a slope between
  them (`1 / sqrt((h / a)² + (v / a_z)²)` for the shares `h` across and
  `v` up or down). It moves no path and is written into no program.

The setup's optional **placement** gives the machine coordinates of
work zero as the operator sets it up. The work coordinate system places
that same zero in the design.

The **check** for an assigned milling machine reports spindle speeds
outside its range and feeds above its maximum. With a `max_feed_z` it also
reports a move that goes up or down faster than that: of a ramp or a helix
the part of its feed that goes down (the feed times its height over its
length, `toolpath::vertical_feed`). A typed or inherited feed is reported and
never changed, a tap's too. When the setup has a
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
block here; Post Process does ([The post gate](#the-post-gate)).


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
(`t-mm-em4-6`) never change, so cribs stay linked. Tools MitCad adds to
a default library later, and a tool it changes (its `version` counted
up), reach such a copy when asked: **Add Default Tools…** under the
libraries, shown while there are any (`cam_default_tools`), lists them
with what changed, and those left ticked are put in
(`cam_default_tools_add`). A tool changed in the copy has a later version
of its own and is not offered until MitCad's is later still; then it comes
unticked with "(you changed this tool)", as MitCad's would replace the
changes (`edited`). It counts as changed unless its version and its values
are those of one of the forms the default tool has had, which are kept in
`resources/cam/tools/earlier` (the scripts below add to them). One deleted
there is offered too, to untick. Made from
`tools/cam-default-libraries` (`make_tables.py` writes the CSVs,
`libraries.py` the files with the speeds). `MITCAD_DEFAULT_TOOL_LIBRARIES=0`
copies nothing (the UI tests).

**Turning (metric)**: 86 lathe tools copied the same way
(`mitcad-turning-metric.json`): outside turning (PCLN, MWLN, MTJN, PDJN,
SVJB, SCLC, SDJC), boring bars from a 6 mm bore, outside and inside grooving
2 and 3 mm, parting blades and outside and inside threading, on 16 and
25 mm shanks, right and left hand. The insert and holder are ISO codes,
which MitCad reads for the angles and the nose radius; bars have their
smallest bore. The shanks, inserts, corner and tip radii,
smallest bores, grooving depths and drills are compared with makers'
catalogues, named in the table's `check` column; where none was found (the
parting blades' reach, three pairs of boring bars and the generic solid
carbide ones) the tool's notes say to check its sizes. The overhang and
the deepest cut in turning are typical ones to set for the job. A library
already copied keeps the sizes it was copied with, until **Add Default
Tools…** puts the newer ones in. No speeds: a turning operation has its own. Four 2 x D
U-drills (16 to 32 mm) and two centre drills go in static holders. Made
from `turning-metric.csv` by `tools/cam-default-libraries/turning.py`.
### The machine's table

A milling machine or router can have a `table` (optional; FX1), drawn
under the stock in Simulate. It is a picture: no toolpath or posted program
depends on it, and adding or changing it leaves the operations up to date.
One thing is checked against it, where its place is known: the tool of a
Deburr from below, which goes under the part on purpose
([Deburr](#deburr)). A lathe has none (refused).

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
  not block here; Post Process does ([The post gate](#the-post-gate)).
- **Gone is refused.** A setup whose fixture is no longer in the design
  is not computed until the fixture is taken out of the setup.
- **Copies of a toolpath pattern** are checked against the fixtures where
  they are in the design; the fixtures are not copied with them.

The work zero can be a point of a fixture (Work Zero's point), such as a
dowel's center. A lathe setup has no fixtures. The query `cam_fixtures`
gives them with their meshes.

### The fixture library

Fixtures of your own (FX2) are **ordinary design files** in the folder
`cam/fixtures` of the user's or the project's CAM library
([below](#where-cnc-items-live)), each named as its file: open
one to change it, or put any design there.

- **Save as Fixture…** (a body's, several bodies' or a component's menu,
  in the view and the Browser, where a component's row has it in
  **Save As**; `cam_fixture_save`) writes the solid and mesh
  bodies there under a name, as they are and without their features.
  The design is unchanged; a fixture of that name is replaced only when
  asked.
- **Where it sits** is its file's origin. Bodies saved out of a setup
  that has them as fixtures keep their place to its stock: the origin is
  the middle of the stock's underside and the axes are the setup's. Other
  bodies keep their component's coordinates, so a vise modeled in a file
  of its own has its origin best where the stock sits, Z up.
- **Insert Fixture…** (a setup's menu; CNC Libraries › **Fixtures**;
  `cam_fixture_insert`) copies it into the design as a component of its
  own, with its origin on the middle of the underside of the setup's
  stock and its axes along the setup's, and adds its bodies to the
  setup's Fixtures: one undo step. A copy, not a link: changing the
  library changes no job. Move it as any component; the jaws are not
  closed onto the stock. A setup that names no bodies machines every body
  that is not its own fixture, so another setup's new fixture too: the
  insert says which setups those are.

The query `cam_fixture_library` lists them, with the size and the meshes
of one. Code: `core/model-cam/src/document/cam/fixture_library.rs`,
`core/model/src/cam/library.rs`, `app/cam/CamLibrariesDialog.cpp`.

### Templates

A template (idea C1) keeps operations, or a whole setup with everything
in it, to put into the next job in one go: "the same six operations on
every plate". Each is a file `cam/templates/<id>.json` of the user's or
the project's CAM library ([below](#where-cnc-items-live)), beside the
tool libraries, so a library folder the shop shares shares the templates
too.

- **Save as Template…** (`cam_template_save`): some operations of one
  setup, in their order there, or a whole setup (its machine, stock,
  work zero choice, heights, Clamp Height, post settings, patterns and
  manual code). Nothing of the part goes into it: no bodies, faces,
  edges or sketches. The design is unchanged. A name the library has is
  refused unless the template is replaced, and a replace refuses when
  someone saved the template since it was read.
- **Picks.** The stock is kept, and a drilling's Hole Selection finds its
  holes again. Same Diameter and Same Thread keep what the picked holes
  were (diameter, thread, depth), and on insert a hole like each on the
  new part is picked. Any other pick (faces, edges, sketch profiles,
  points) is never guessed on another part: the operation comes in
  without it, and Generate asks for the geometry.
- **Tools.** Each tool is kept whole: kind, sizes, holder, stick-out,
  cutting data and its library tool. On insert a machine's tool that is
  the same cutter in the same holder with the same stick-out is used.
  For any other MitCad never chooses: the user makes the template's tool
  on the machine as it is (the safe answer; its number, or the next free
  one when that is taken), uses one of the machine's tools (the closest
  first, each difference shown, and a warning where it may crash or cut
  otherwise: shorter flutes or stick-out, another holder, diameter or
  kind), or leaves the operations that cut with it out, and a Rest
  operation after it (from no larger tool it would rest after the
  setup's operations, another cut). A tool made once
  is the same tool for the next one. Feeds stay as the template has them
  until Calculate.
- **Insert** (`cam_template_insert`, one undo step) puts the operations
  into a setup, after the operation chosen or last, or makes a whole
  setup's template a new setup; its machine comes along with its tools
  when the design keeps none of its id. A name the job has already
  becomes the next free one, as Duplicate gives ("Facing 1 (2)",
  "Setup 2"). Patterns belong to a setup: only a setup's template keeps
  them. Inserted operations are ordinary operations: Generate, every
  check and the post gate as always.
- A rest machining after a chosen operation follows that operation's copy,
  and a V-Carve Clearance clears for its V-Carve's; where the template has
  not got it, it is chosen again (`needs_picks`; `needs_operation` in the
  plan). Entry Positions,
  Predrill Positions, a Round Finishing's center and holding tabs at picked
  positions are picked again too.
- **G-code somebody typed** is shown in the Insert dialog before anything is
  put in: a setup's template's manual G-code, each block after which
  operation, and, when its machine comes along, the lines of the machine's
  own tool changer. An operation with **Already Drilled** ticked is marked.
- `cam_template_plan` says what an insert would do (per tool: the same
  one, or the closest with the differences; per operation: what it
  picks), and `cam_templates` lists them. Not on a lathe yet. Code:
  `core/model-cam/src/cam/templates.rs`,
  `core/model-cam/src/document/cam/templates.rs`.

### Where CNC items live

Tool libraries, machines with their tool cribs, posts, holders, fixtures,
templates and cutting data are files of a CAM library (mitcad#7226), with
the same folders and forms in both places:

| Place | Folder | Read by |
|---|---|---|
| **My library** (`user`) | `cam` in the user's CAM library folder, which the shop may share | every design of the user's |
| **This project** (`project`) | `cam-library/cam` in the project's folder | every design of the project; versioned, shared and locked as the project's other files, in a MitCad Cloud project too |

- **One reading** (`core/model/src/cam/places.rs`): the libraries a design
  reads are its project's, then the user's. The design finds its project
  from its own file; a request's `project` names another. Commands,
  queries, the pickers, the simulation, the collision checks and the
  calculator all read through it.
- **The same name in both**: a design of the project uses the project's (a
  machine, a tool library, a post and a template are known by their id, a
  holder and a fixture by their name, case and spaces aside). The pickers
  show where each is from and leave out the user's one that the project's
  hides; the window lists both and says so.
- **A design keeps copies** of the machine, the holders and the post it
  uses, and an inserted fixture or template is a copy: nothing in a library
  changes a design by itself.
- **What a project's item needs comes along**: a machine or a tool library
  put into the project's library brings the holders of the user's own its
  tools name and the post of the user's own it writes with
  (`bring_cam_items`), unless the project has them. A colleague who opens
  the project has them all.
- **A save names what it read**: the `version` of a machine, a tool
  library, a template or the cutting data, the `revision` (the start of the
  file's SHA-256) of a holder or a fixture. When another save came in
  between, it is refused in words and nothing is written.
- A command that names no `library` writes to the user's, as before the
  project had these; the files' forms are unchanged, so an older MitCad
  beside a new one reads and writes the same folder.

**The CNC Libraries window** (`app/cam/CamLibrariesDialog.cpp`) has the tabs
Tools, Machines, Holders, Fixtures, Templates and Cutting Data, each with
one list by place (This design, This project, My library, Built-in) and
the print managers' own list, marks and words
(`app/print/LibraryPlaceList.cpp`, `LibraryChangesBar.cpp`,
`PrintLibrary.cpp`): search in all places, Copy to ▾, Duplicate, Delete
with who uses the item, Hide for the built-in ones. Tool Library…, Machine
Library…, Machines and Tools… and Insert Fixture… open it on their tab.
Without a design it works on My library, and on the project when one is
open.

**The tool of a design command.** Router Edge, Kerf Cuts, Dogbone and
Mortise and Tenon ask for a cutter's sizes. Their **Tool** choice offers
the tools that suit them (`CutterFor::takes`,
`core/model-cam/src/document/cam/cutters.rs`): Router Edge router bits,
Kerf Cuts end mills and V-bits, Dogbone and Mortise and Tenon flat end
mills and straight router bits. The feature copies the sizes and keeps
which tool they are from (`cutter`) for its panel alone: the geometry never
reads it, so a library that changes, or is not there, changes no body.

Code: `core/model-cam/src/document/cam/library_items.rs` (copy, rename,
delete, who uses it). Tests:
`core/model-tests/cam/src/cnc_places_7226_tests.rs`,
`tools/ui-cam-libraries-test.sh`,
`tools/ui-cam-libraries-no-design-test.sh`, `tools/ui-cutter-choice-test.sh`
and their Windows and macOS twins.

### Speeds and feeds calculator

The calculator gives a beginner conservative starting values for wet
cutting (flood or mist): spindle speed, feed, plunge feed and, for an
operation, its stepover and step down (engine
`core/cam/src/cutting_data.rs`, model
`core/model-cam/src/document/cam/cutting_calc.rs`, query
`cam_cutting_calculate`). Calculate… and a tool's row never change anything
themselves: what the user accepts is written into the tool or the operation.
What an operation's empty fields take is worked out by it too
([The empty fields of an operation](#the-empty-fields-of-an-operation)).

- **Stock Material** on the setup (`stock_material`): a material of the
  design, the body's by itself or one picked
  ([The stock's material](#the-stocks-material)). It is worked out by its
  cutting group ([What a material cuts like](#what-a-material-cuts-like)).
  **Default Stock Material** (user 2026-12-14): right-click New Setup's
  Stock Material › Make Default and a new setup starts with it where neither
  the bodies nor an earlier setup of them give a material; Back to Built-in
  Default clears it. Setups made before are not changed. Make Hole
  Operations makes a tool's speeds for it when the setup has no material,
  and says so.
- **A tool's speeds per cutting group** (`cutting_data`: group, rpm, feed,
  plunge feed): the row of the stock's group is the most an operation's empty
  speeds take ([below](#the-empty-fields-of-an-operation)); the operations
  that are not calculated take the row itself, else the tool's plain
  `cutting`. A row holds
  only values safe in a full-width cut (the table's chip load, never
  raised for a light stepover): every operation with the tool uses it. An
  edit that does not send the rows keeps them. In a crib a row is a value
  like the others: own, and updated from the library.
- **The machine's Spindle Power** (`spindle.power_kw`) and **Rigidity**
  (`rigidity`: router, small for Tormach-size and BT30 mills, medium for a
  Haas VF-size machine, heavy for BT50): the power check and the size of
  the suggested cuts. Not the speed: rpm and feed always come from the
  machine's own top speed, fastest feed and maximum Z feed.

The sums: rpm = Vc x 1000 / (pi D) from the table's cutting speed for the
material and the tool's material (HSS, cobalt as HSS x 1.15, carbide,
insert as carbide; carbide when not given, said), never above the
machine's top speed (the feed follows the capped speed, said in words: "1,500
rpm is the machine's top speed: this 10 mm tool runs at 47 m/min instead
of 120; the feed follows."). Feed = fz x flutes x rpm, the feed per tooth
scaled by diameter (thinner chips on small tools; wood by its own curve),
raised for a stepover under half the diameter by
1 / (2 sqrt(ae/D - (ae/D)^2)) (at most x2), never above the machine's
fastest feed. Plunge feed 30 % of the feed (50 % in wood), never above the
machine's maximum Z feed, which holds a hole's feed too. The stepdown
and stepover by rigidity and cut (slot, pocket, adaptive, facing; 70 % of
the stepover in 4140, stainless and titanium), never deeper than the
flutes; with a
known spindle power the stepdown is cut back to 80 % of it (the feed,
when the step down is the operation's own); with none given, a cut past
1.5 kW is said in the notes (user 2026-12-15). Drills: carbide at 70 % of
the milling speed, HSS and HSS-Co at their own drilling speed (30 m/min
in soft steel, 23 in 4140, 20 in gray cast iron, 10 in stainless, 8 in
titanium, 40 in everything else); a
feed per turn by material and diameter, a peck by material.
Taps: a slow speed and the feed exactly the pitch times the speed
(refused when the machine can't run that slowly, or feed that fast along
Z: the pitch is never changed). Reamers:
half the drilling speed, 2.5 times its feed per turn. Spot drills: the
drilling speed, half its feed per turn. A Contour is worked
out as a slot (stock round the part may meet the full width) unless its
Width of Cut says otherwise: a share of the tool's diameter or a
distance narrower than the tool makes it a side cut that wide, with the
feed raised for the thinner chip. Its Height of Cut (a share of the
diameter or a distance) is the cut's height in place of the step down,
which it leaves as it is: the power check then cuts the feed back
rather than the height, and a height past the flutes is refused. Both
are for the calculator only (`width_of_cut`, `height_of_cut`): the
toolpath never reads them and changing them keeps it up to date. Rest
Machining and 3D Roughing as a pocket, finishing as a light pass. Not
worked out (said): slot, dovetail and lollipop mills, thread mills,
counterbores, boring heads, probes, lathe tools and turning.

The table is MitCad's own conservative numbers; steels with carbide at
the shop's own 150 m/min (1040) and 130 m/min (4140), stainless 100 and
85 m/min, gray cast iron 120, titanium 40
([The numbers for titanium and gray cast iron](#the-numbers-for-titanium-and-gray-cast-iron)).

### The empty fields of an operation

In Facing, Pocket, Contour, Trace, Texture, Rest Machining, Adaptive Clearing, 3D
Roughing and V-Carve Clearance an empty **Step Down**, **Spindle Speed**,
**Feed** and **Plunge Feed** take the calculator's values for the setup's
stock and machine (mitcad#8008). One function answers for the panel's Auto
values, Generate, the fingerprint and the setup sheet
(`cam_auto_cutting` in
`core/model-cam/src/document/cam/cutting_calc.rs`), and nothing is written
into the fields. In this order:

1. **A value typed** stays, a number or an expression, each field by itself.
   The others are worked out for it: a typed speed carries its feed, a typed
   step down or feed counts in the power check.
2. **The tool's row for the stock's material** is a ceiling: no empty speed or
   feed goes over it. Its plain speeds, which are for no material, are not.
3. **The calculator's value:** by material, tool, coolant, rigidity and the
   machine's limits, for the width the toolpath cuts: the Stepover, typed or
   Auto (which stays the tool's), or the load of an Adaptive Clearing. A
   load wider than a pocket's stepover goes no deeper than a pocket. A
   Contour and a Texture are a full slot; a Contour's Width and Height of Cut are for Calculate…
   alone. A tapered mill is as wide as its ball tip.
4. **Over 80 % of the Spindle Power** an empty step down comes down first, to
   no less than 0.1 mm, then an empty feed (a face mill's feed first). When
   both are typed they stay, and Generate says in the operation's notes that
   the cut takes too much. Without a power given nothing is held to it.

**The tool's own values,** as before, stay where the calculator has no answer:
no stock material, a material without cutting values, a tool it does not know
or a value typed that it cannot work with (Generate refuses that one in its
own words). The step down is then the flutes or the diameter, the shorter;
the field's tooltip says why. All other operations (drilling, finishing, 2D
Chamfer, V-Carve, Helical Bore, Thread Milling, Deburr, Router Edge milling,
turning and live tools) keep their own rules and the tool's speeds.

**A saved program does not change by itself.** Only what the design holds
counts: a material's own numbers, never the shop's cutting data of this
computer or the project, which Calculate… does use. So the two can differ
where the shop has numbers. The values are in the operation's fingerprint: a
change of the table, the machine or the material shows the operation as out
of date.

Tests: `core/model-tests/cam/src/cutting_calculator_tests.rs`.

## Tool changers

Three kinds (`ToolChanger`):

- **Manual:** the operator changes the tool. The dialect writes its own
  manual change: grbl stops with M0 and a comment (and the operator sets
  the new tool's Z zero); grblHAL, Mach3, Mach4, LinuxCNC and Centroid
  CNC12 write `T M6`, which their manual change handles (grblHAL's `$341`
  modes, the M6 macros, LinuxCNC's manual change dialog, CNC12's prompt); RepRapFirmware shows a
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
one (`G43 H` on Mach3, Mach4, LinuxCNC and Centroid CNC12 by default; grbl's and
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
operations keep clear of them.

**What is checked** (mitcad#6620). On a machine with a macro changer the
check before Post Process ([The post gate](#the-post-gate)) and Simulate
read the changer's own moves back from the posted program and sweep the
tool, its holder and the spindle along them and along the travel after
each change, against the setup's fixtures, the machine's keep-out zones
(but, on the changer's lines, those a slot is in: the rack) and the whole
stock ([Simulation and checks](#simulation-and-checks)). A contact is a
problem of the operation the change is for, at its start. **Not checked:**

- anything while the setup does not give its work zero's machine position:
  the changer's lines are in machine coordinates. The answer says so
  (`spatial_checks_skipped`, and `tool_changes_not_checked` in words), and
  so do Post Process and Simulate; the program is not held for it;
- a program with a line the reader does not follow (a parameter, an
  expression, `G10`): `tool_changes_not_checked` says why, and none of its
  changes count as checked. Manual G-code is passed over, not read;
- a move of the changer's from where the position is not known
  (mitcad#6865): the first change's way to the rack, before the program
  names X and Y; the way to the rack after manual G-code; and what a line
  of the changer's that homes, probes, changes the tool or calls a
  subprogram (M97, M98) does, with the moves after it until X, Y and Z are
  named again. **T alone** (mitcad#6883) is such a line where the
  controller changes the tool on it, which each dialect says of its own
  (`PostProcessor::tool_word`): RepRapFirmware and MillenniumOS, whose
  tool change macros it runs, and RichAuto DSP. On RepRapFirmware and
  MillenniumOS the forms that run no macro are not: a P that picks none
  (`T1 P0`), and T without a number, which only reports the tool. On the
  other controllers T names the next tool and moves nothing. A post of
  your own does as the dialect it was copied from, and else changes the
  tool on T when its own tool change is a T word without M6. The rest of
  the change is checked, and its contacts hold the program as any. `tool_changes_not_checked` then says before which
  operations and why, a line for each reason ("Not all of the tool
  changer's moves before Facing 1 were checked: where the spindle is at the
  start of the program is not known."), and so do Simulate and the status
  after Post Process; the program is not held for it. Simulate says "The
  tool changer's moves are clear." only when every one of them was checked;
- what a manual or a controller's changer does: the program does not
  hold those moves, and nothing is said of them;
- `cam_generate`'s findings, which have no tool changes, and a program
  posted without the check (scripts, the command line).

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
  tool's tip at the origin, the flutes, the neck and the shank from the
  tool's definition, each as wide as it is (a drill's point and a V-bit's cone as cones, other ends at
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
  still there for it. Arcs are cut out of it in chords a quarter of the
  map's step off at most, and 0.005 mm where the operation's shank goes
  below the top of the stock (`ARC_CLOSE`): farther off they leave a skin in
  a round hole that a shank as wide as the cutter would be said to hit.
  The check asks for a Cancel every 64 moves. The flutes may be in the
  stock at a feed; at a rapid they cut it when the simulation takes more
  than 0.001 mm off it.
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
  60 % of the diameter by default. It alone also takes a face mill, whose
  ways down are checked against the stock
  (see [More milling kinds](#more-milling-kinds)).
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
  `core/cam/src/ops/chamfer_slope_tests.rs` (a rebuilt ramp: the tip along
  the slope, the width the cone sweeps in the stock simulation, the ramp as
  its own chamfer, a wall, a rib, a block past the end and a floor refused,
  the steep
  refusals, level and sloped edges together),
  `core/model-tests/cam/src/chamfer_2d_tests.rs` (a sloped chain through the
  API on the mock kernel; Contour still refusing it).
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
  the floor round "Nyvtio" (Order by Depth too) against the letters as the
  font draws them, the floor's round opening cut over, the posted program against the preview, Simulate, the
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
- **Tapping (H2b):** a drilling with a tap (Cycle Type Tapping; Auto
  and an old drilling with no cycle tap with a tap too) goes down to the
  bottom and back out at the spindle speed times the tap's pitch, the
  spindle clockwise for a right-hand tap, counter-clockwise for a
  left-hand one. **Rigid Tapping** (on by default) locks the feed to the
  spindle; off, a floating holder, with the Dwelling Period at the
  bottom. A rigid tap starts three of its pitches above the hole when its
  Retract Height is Auto, as on a lathe, to get in step with the spindle in
  the air; a note tells of a lower one. A tap is never written as plain moves (without the spindle
  reversing they break it): LinuxCNC rigid `G33.1 Z K` at each hole (its
  spindle needs an encoder), floating `G84` / `G74` (LinuxCNC 2.10 on);
  Haas `G84` / `G74`; Mach4 floating `G84` / `G74`, rigid not written;
  Centroid CNC12 `G84` / `G74`, a rigid tap with its pitch in `Q`;
  every other post refuses a tapping in words. Tapping cycles are written
  with the setup's Canned Cycles off too. `G33.1` runs on past its Z until
  the spindle has stopped and turned back, a length of the machine's own:
  a rigid tapping on LinuxCNC that ends inside the stock carries a note
  that says so (mitcad#6477), on a mill and on a lathe's axis. The tap is simulated as a
  cylinder of its tap drill (Tap Drill, else the diameter less the pitch,
  less half the pitch for a forming tap; a cutting tap in a hole tapped
  with a taper pipe thread of its size: that thread's tap drill,
  mitcad#7220, on a lathe's axis too, mitcad#7230).
- **Reaming and boring (H2c):** Reaming - Feed Out goes in and out at
  the drilling feed (`G85`); Boring - Dwell and Feed Out waits the
  Dwelling Period at the bottom first (`G89`, `G85` without one); Stop
  Boring - Rapid Out, Spindle Turning comes out fast, and the operation
  notes that the spindle turns (mitcad#6477). Auto (and no
  cycle) reams with a reamer and bores with a boring head; any other
  drilling tool may ream or bore too. LinuxCNC and Haas write `G85` and
  `G89`; every other post, and Canned Cycles off, the same moves (the
  dwell as `G4`). Stop Boring is always written as its moves, never
  `G86` (user 2026-12-15): it comes out with the spindle turning, which
  may mark the bore's wall. A reamer or a boring head is used in a
  drilling only, simulated as a cylinder of its diameter, and is not
  checked for a drilled hole (user 2026-12-15).
- **Deeper than the flutes:** a drilling whose holes go deeper (from its
  Top) than the tool's flutes is generated with a note, not refused
  (user 2026-12-15).
- **Where a drilling starts (user 2026-12-15):** a drilling on a mill
  whose Top and Retract Height are both Auto starts where the setup's
  earlier operations cut the stock down about its holes (simulated as the
  drilled-first check does, over the tool's or its shank's width and 1 mm
  more; nothing assumed cut before them), its Retract 2 mm above, and says
  so in a note. Only when the tool's stick-out keeps the holder above the
  stock's top all the way down, and only by more than 0.5 mm; otherwise,
  or when an earlier operation fails, at the stock's top as before. Its
  toolpath then follows the earlier operations (they are in its
  fingerprint). The moves between holes still keep over the uncut stock.
  In a toolpath pattern only the pattern's own operations count, as the
  others cut the first copy alone (mitcad#6477).
- **Drilled first (H3):** Generate refuses a tapping unless the earlier
  operations of its setup have taken the stock down to the tap's bottom
  inside the tap drill, less 0.2 mm at its edge, at every hole (nothing is assumed
  cut before them, an earlier setup's holes neither), naming the hole,
  the height in the way and the drill to use. **Already Drilled** (on a
  tapping, off by default) skips the check for holes drilled elsewhere
  (another setup, by hand): the user takes the risk. In a toolpath
  pattern the pattern's own operations must drill the holes: a tap whose
  drilling is outside it is refused, as nothing drilled the other copies'
  holes (mitcad#6477).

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
as faint planes the size of the stock, each moved by its name beside it
(below; the field takes the dragged value; an empty field's plane is at
the automatic value). The plane of the field being typed in is drawn
darker. Beside each height a **Pick** box: ticked, the next click
in the view on a vertex, a sketch point, an edge level with the work
plane or a flat face level with it gives that height its Z from the work
zero (query `cam_height_of`), and the box unticks; anything sloped or
upright is refused in a note under the heights, which otherwise says how
to pick. Lathe setups have neither.

**The planes named (user 2026-12-15):** each height plane carries its
name and Z ("Clearance Z15", "Retract Z2", "Feed Height", "Top",
"Bottom") in a small box at its corner furthest right on screen, the boxes
moved apart where planes lie close together. With a Clamp Height set, the
operations' dialogs also draw its plane ("Clamp Height Z40", the warning
colour), and so does the setup's dialog while Clamp Height is ticked.

**The names drag:**
a height's name is its handle, with a small arrow up and down in it: a
drag of it moves the height along the work's Z, its plane strong
meanwhile; a click on it types the value there. A thin line ties a name
to its plane, and the names stay in the view and out of the panels
(`Manipulator::byName`, `ViewZone::key`). A drag keeps the heights in
order, Clearance, Retract, Feed Height, Top, Bottom, and the Clearance at
least 1 mm above the stock: it stops there (`camHeightRange`). An Auto
height that follows another one does not hold it. Seen within some 10
degrees of straight above, where a few pixels would be many millimeters,
a name has no small arrows and only types (`nameDrags`).

**Clamp Height (user 2026-12-15):** a mill setup's option for quick jobs
with clamps, screws or anything else on the table that is not modelled,
wherever it stands (beside the part or on top of it), the cuts assumed to
keep off it. **Clamp Height** ticked with a work Z (empty until typed;
unticked, the program as before): every move across that is not a cut goes
at or above it, at the cost of longer rapids.

- Each operation's toolpath, as made, has its rapids lifted
  (`engine::clamp::lift_to_clamp`): a run of rapids that goes across lower
  than the Clamp Height (across at the higher end of each rapid, as the
  posts write them) becomes up to it, across, and down to where the run
  ended: over the start of the next cut, rapid down to the Feed Height (or
  the Retract) as before, from higher up. A run goes across no lower than
  it did. A toolpath that ends below it rises to it.
- The cuts stay as they are: lines and arcs at a feed, plunges, ramps,
  helices, leads, and the ways an Adaptive keeps the tool down within the
  area it clears.
- The Safe Height and every operation's Clearance Height are raised to it
  when lower; a Clearance Height typed lower is raised with a note, and its
  Auto value says "Raised to the setup's Clamp Height".
- A drilling hops between holes at its Clearance Height (no low hops, B1),
  each hole fed from its own Retract (the R plane) as before; with canned
  cycles always G98.
- An operation whose rapids were lifted says so in a note ("Clamp Height:
  4 moves across lifted to Z40 mm."). The Clamp Height is in every
  operation's fingerprint only when set. Lathe setups have none.
- **A version of MitCad from before the Clamp Height does not know it:**
  it opens the design, shows the toolpaths as out of date and posts them
  without the height, so its moves across may go through the clamps, and
  saving the design there loses the height. Post such a setup only with a
  version that shows Clamp Height in the setup's dialog.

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
mm, never deeper; shown in the design's length unit). The drilling has one
Bottom: its through holes are then drilled to it too; for both depths, two
drillings or Only Same Hole Depth.
Heights (every milling operation): the panel checks its own heights, typed
or automatic, and names a conflict under the heights with its fix: a
Retract under the Top (**Use Retract** at the Top), a Clearance under the
Retract or the Top (**Use Clearance** there) or not above the stock
(**Use Clearance Auto**, the setup's Safe Height), a Feed Height over the Retract
(**Clear Feed Height**, which then follows the Retract) or under the Top
(**Use Feed Height** at the Top). The conflict is said once, in the row with
its button, or in the panel's message while Depths is folded. Finish waits
until the heights are right. A
Clearance under the setup's Clamp Height counts as raised to it, as the
toolpath has it (`camClearanceNow`). The model refuses the toolpath of a
Clearance at or below the stock's top (a mill's, not a lathe's): the tool
travels at it. That is the setup's stock as it began, also after a Facing.
Patterns: a Spacing typed closer than the stock is wide (the copies' stock
overlaps) gets **Use Automatic Spacing**, which clears it to the automatic
spacing, the stock's size plus 10 mm; copies round an axis whose stock
overlaps get a warning that says what helps.

**Post some copies of a pattern (idea B3, 2026-12-13):** Post Process has
a **Pattern Copies** field when the setup has a toolpath pattern (empty:
all). "3" posts copy 3 only, "3, 4" those two, numbered as Skipped Copies
counts them (to cut one part again after a broken tool). The other copies
are skipped for that post alone, the setup is unchanged, and the program's
name says so ("Setup 1 - copy 3 only"). The post gate still checks the
whole setup, but a rack changer's moves as the posted copies have them.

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

**Tabs:** the panels of the milling operations, New Setup, New Pattern and
Router Edge show these sections on tabs (`cam/CamPanelTabs.cpp` says which
input is on which; `CommandDef::tabs`; app/COMMANDS-3.md, "Tabs of the CAM
panels"). A new input's section puts it on a tab. Turning panels have none.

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

The project's CAM library may have a file of its own (mitcad#7226). Each
number is the project's when it has one, else the user's, else MitCad's:
one number typed in the project leaves the others as they were. The lists
of materials are the project's when it has a file, else the user's.

The **Cutting Data** tab of the CNC Libraries window (the last tab) edits
the files: *Milling* and *Router* of This project and of My library, one
row per material on that list, a column per number; *MitCad's Numbers*
under Built-in are to read. A number of the file shown is bold, one the
project takes from My library is in italics and MitCad's is grey; the line
under the table says of the chosen number from where it is. Typing a
number makes it the file's own; emptying a cell or Reset to My Library's
Numbers, Reset to MitCad's Numbers (the row's menu) takes the one below
again. Copy to ▾ puts a list with its numbers into the other place. Add
Material… puts another group on
the list, Remove from List takes one off. Save writes the file (refused
in words when another save came in since it was opened). The numbers are the
shop's for a cutting group: every material that cuts like it uses them, and
the tab says so; a material's own numbers are in Material Library
([What a material cuts like](#what-a-material-cuts-like)). The Stock
Material pickers (New Setup, the operation's Feeds and speeds) offer the
materials of the list of the setup's machine first (the router list on a
machine whose rigidity is Router), then the design's other machined ones.
Calculate… ends its line with "(shop numbers)" when one was used, the
project's or yours.
The table is metric in every design (m/min, millimeters, a 10 mm tool); in a
design in another unit the tab says so (mitcad#6458).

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
bodies), work zero box point, orientation and flips, safe
height, program units, controller and probing; not what belongs to the
part or the station (name, bodies, fixtures, picked points and axes, the
machine position, the work offset, manual G-code), nor a lathe's own
settings. Its stock material is the body's (mitcad#7215); an earlier
setup's only when that is one of the same bodies and they have none.
Everything can be changed before OK. Program units: the last
setup's units carry over when it chose them, Millimeters as well as
Inches (mitcad#5152: in a design in inches, a setup set to Millimeters is
followed by a new setup in Millimeters). A setup records the choice:
`post.units` is stored, and reported by `cam_setups`, only when it was
given (the panel always gives it; a `cam_setup_add` without it does not),
and a setup without it posts in millimetres. When the last setup chose
none, the new setup takes the units the design's length unit gives
(mitcad#3314: Inches in a design in inches or feet). Files of earlier
versions wrote the units of every setup, so theirs read as chosen.
**Default Controller and Program Units** (mitcad#6328): right-click ›
Make Default on either, and a new setup starts with it when the last
setup has none of its own or there is no setup yet, ahead of the
machine's controller and the design's unit. A mill's controller is not
used on a lathe, nor a lathe's on a mill.

**Copy and Paste of operations (idea C2, 2026-12-13).** An operation row's
**Copy** keeps the operations chosen (selected with it in its setup, else
it alone); a setup row's **Paste Operations** puts copies of them last in
that setup, an operation row's **Paste After** right after it. Each copy
keeps its values and picks and gets the next free name; copies into
another setup are checked as a move there is (the tool on that setup's
machine). One undo step for the whole paste (`cam_operations_paste`).
Operations pasted together keep following each other: a rest machining
after a chosen operation follows that operation's copy, a V-Carve Clearance
clears for its V-Carve's copy. Pasted alone in the same setup, a copy
follows the same operation as its original; where the followed operation
did not come along, it follows none, and the message names the operations
to choose one for. A Turn Roughing or Turn Finishing that follows a points
profile leaves it behind when it is pasted or moved into another setup
(mitcad#6638, `CamOperation::leave_profile`): the profiles' numbers are
each setup's own, so the same number there is another contour. The message
names it as one whose geometry is to be picked. Paste Setup copies the
profiles too, and the copies keep following them.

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
last one takes its fixed size too. In a setup without bodies
(mitcad#8005: 2D milling from a sketch alone) the box of the outlines its
operations pick (sketch regions, sketches, sketch curves and typed texts,
the suppressed operations' too) stands for the bodies': the stock is
centred on it across, moved by X Offset and Y Offset, its top the Top
Offset over the highest outline (0: the sketch lies on the stock's top),
and a pick outside it moves the stock. Outlines that reach past the stock
are not refused. Before the first pick the picked work zero, else the
design's origin, stands there, so the setup is valid as soon as it is
made. Nothing is then checked against a part; the fixtures and the Clamp
Height are checked as always. Around the bodies without bodies stays
refused and says to choose Fixed size; a Work Zero on the model box is
refused too, as it needs bodies
(`core/model-cam/src/document/cam/sketch_stock.rs`). A lathe's stock stays a bar.

**Round bar stock (GitHub #2061, 2026-12-30).** New Setup's Stock has
**Round bar** on a mill, between Fixed size and A body: **Diameter**,
**Length**, **Axis** (**Along X**, the default, and **Along Y** lying,
**Along Z (upright)**; the work axes) and **Top Offset**, how far the
bodies' top is under the bar's highest point (0: flush). The bodies' box is
centred on the bar's axis across and along it; up and down its place is the
Top Offset's, upright too.

- **The start.** Choosing it fills Diameter, Length and Top Offset with the
  smallest bar, to 0.01 mm, that holds the bodies' box along the Axis:
  upright flush, lying with the box's edges on the bar, so that its flat top
  is under the bar's round one. Another Axis fills them again until one of
  them is typed (`cam::smallestRoundBar`).
- **Whether the bodies fit** is asked of the bodies, not of their box: a
  round part as wide as the bar fits flush. When their box is in the bar
  they are; else their meshes (0.01 mm) are looked at, so what sticks out by
  less than that may go unseen. A bar they do not fit in is refused in words
  with the Diameter or the Length they need, or, when it is large enough but
  lies too low or too high about them, with the Top Offset
  (`core/model-cam/src/document/cam/round_stock.rs`).
- **The stock's box** (`stock_min`, `stock_max`) is the box round the bar:
  the heights, Facing, Stock Contours, the work zero's points and the
  operations' defaults take it as any stock's, so a Facing also goes over
  the corners an upright bar does not have. `work.stock_bar` tells the bar
  in it.
- **The round shape** counts for the simulation, the collision checks, the
  room for a drilling's hops, a rack changer's moves and a Deburr's tool
  from below, and for the stock drawn. Upright bars in a toolpath pattern
  overlap when the bars do, not their boxes.
- Without bodies the picked outlines stand for them, as for Fixed size. A
  lathe refuses it: its stock is a bar with its own fields.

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
within 1 mm of the stock." The shank gets no clearance: it is drawn as wide
as the cutter, so one flags every cut near the flutes' full length. It may
rub: up to **0.02 mm** into the side of the
stock is not said (`SHANK_RUB`), as a shank as wide as the cutter follows it
down a deep wall and arcs leave one level that much wider than another at
the most. That goes for the stock alone; a clamp is no wall the cutter has
just made. Engine `CollisionOptions.shank_clearance` / `holder_clearance` /
`shank_rub` (mm; 0 by default). Fixed for now, not per tool.

**Same Thread (idea C6, 2026-12-14).** Drill's Selection Mode has **Same
Thread**: every hole tapped like a picked hole (the thread the design has on
it, `M6x1 - 6H`), whatever its drawn bore, so a plain hole of the same
diameter is left out. Refused when no picked hole has a thread. Kind drill
`holes.mode` `same_thread`.

**The threads are the design's (mitcad#7221).** CAM reads the threads of a
setup's bodies from the resolver that the interference check, the `threads`
query and the callouts use (`Document::threads_on_bodies`,
`core/model/src/document/cosmetic_threads.rs`), by the body and the face:
a Hole feature's, a Thread feature's, a linked design's and a library
part's, cosmetic and modelled, also on the copies that patterns and mirrors
made, on machined occurrences and in bodies scaled or joined to another after
the thread (mitcad#7416, a linked or library part's mitcad#7418). A copy at
another size has the size of its thread's series that suits it, or none, and
its row in Make Hole Operations says why. No hole and no thread is looked up by a feature's number: the faces
of a linked or library part are named after its own design, whose numbers
mean other features here. (Before, such a part had no thread, or that of
the Hole feature with the same number in the open design.) What else a hole
is (its steps, end, countersink and depth) is measured on the body.
`core/model-cam/src/document/cam/model_threads.rs` asks once for each
revision of the design and keeps the answer for every setup.

- **Another thread in an operation than in the model** is told in words, in
  the panel of a Threading or a Thread Milling, on the operation's Browser
  row and by Post Process: "The thread is M20x2 in the operation and
  M20x1.5 in the model." The operation keeps its thread; **Use the Model's
  Thread** in the panel takes the model's.
- **A changed thread**, on a hole or a Thread feature here or on one of a
  linked design read again, puts the operations that read it out of date.
- **A Same Thread saved before** may find more holes, fewer, or others. The
  operation stays as it is and says so once, until it is generated: "Same
  Thread now finds 6 holes, 4 before: check them before you generate.", or
  "Same Thread now finds 1 hole, 2 before: check it before you generate."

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
(they are the other part's), holding tabs at picked positions with them;
the stock, picked as such, stays. The message names the operations whose
geometry is to be picked and those that need an operation to follow. An
operation on a Router Edge is left out (said so).

**Copy and Paste of a whole setup (C2b, user 2026-12-14).** A setup's
right-click has **Copy**; **Paste Setup** (on a setup's or the CAM
folder's right-click) makes it a new setup, "Setup 2 (copy)". In the same
design it is the whole setup with copies of its operations, patterns and
manual code (`cam_setup_paste`), all naming each other's copies. In another
open design its bodies, fixtures and work zero stay behind (they are the
other part's): its panel opens to choose them; its machine comes with it
when that design has none of its id, else the operations' tools are found
or added as for operations. Its patterns and manual code come along for
the operations that did. In the Browser, **Ctrl+C** and **Ctrl+V**
on a CAM row do what its right-click's Copy and Paste do (the menus show
the keys).

**A Rest Machining's Bigger Tool in another design (mitcad#6637).** Pasted
with its operation or its setup into another open design, a Rest Machining
after a bigger tool names the same cutter as before: the Bigger Tool is
found on the setup's machine there, or added to it, as the operation's own
tool is, whatever its number is there. Where the machine it was copied from
did not have that tool, the copy names none, and the message names the
operation: "Choose the Bigger Tool in: Rest 1."

**The drill for the holes (hole recognition HR1a, user 2026-12-14).**
`cam_holes` with `tool_search` (`smaller`, `larger`, `skip`) answers
`tool`: the drill the drilling's holes call for, from this setup's tools,
the machine's others, its crib and the user's tool libraries (`skip`
names the places left out: `setup`, `machine`, `crib`, `user/<file>`).
A drill from the holes' diameter less Smaller by up to (0.1 mm) to the
diameter wins, the largest; else one up to Larger by up to (0.5 mm)
larger, the smallest, as `oversize`; never larger for tapped holes,
whose drill is the tap drill ([its rule](#make-hole-operations)), up to
0.1 mm over: an M8 gets 6.8. Its flutes reach the deepest hole with the
point and the Break-Through Depth. Several: the setup's, the machine's, the crib's,
the libraries' in order, then the shortest. An in-range pick names the
larger drill there is (`also`); in-range drills too short come as
`short`; none: `make` (the diameter and flute length needed). Holes of
several diameters get none.

**Accept Oversize (HR1b).** A drilling whose drill is larger than its
holes (a plain hole's diameter; a tapped hole's tap drill and 0.1 mm)
comes with a warning in `cam_post`'s `warnings`: the program is written
as before and the app says it after writing; it never holds the post.
Generate says it too, and the Browser shows the drilling in the warning's
color with the warning in its tooltip, also in a design just opened
(mitcad#7220); the drilling itself is never changed. The drilling's
**Accept Oversize** (`oversize_ok`) says it is meant (clearance holes) and
ends the warning.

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
drill HR1's rule picks for it (a tapped group its tap drill) and a tick. A
group is tapped when the design has a thread on its
holes, whichever feature or design gave it (above, "The threads are the
design's"). Partial holes, holes not open from the setup's side
and holes larger than any drill (past 20 mm and the largest drill
searched: "use a Pocket or a Helical Bore") are listed, not ticked. A
group's drill can be any of the machine's drills instead.

**The tap drill** of a thread is the thread table's, one rule for the Hole
panel, the plan, the suggested drill and the warning of a drill too large
(`ThreadData::tap_drill`, mitcad#7220): a straight thread's major diameter
less its pitch (M8x1.25: 6.75 mm; a custom thread's too), a taper pipe
thread's (NPT, Rc) minor diameter at the end of its effective thread
length, as the Hole panel fills it in (1/2-14 NPT: 17.473 mm, not the
19.52 mm the straight rule would give).

Where no drill fits a group without a thread, the machine's end mills
narrower than its holes are offered beside the drills: chosen, the group
is milled with a **Helical Bore** (below, "Helical Bore") instead of
drilled. Holes larger than any drill are planned so by themselves when an
end mill of the setup or the machine reaches their floor. A bored group
gets no Spot; its Helical Bore has a finishing pass and takes each hole to
its own bottom.

**Make Operations** adds, in one undo step: the tools not in the machine
(the crib's or a library's as they are; with none fitting, one made to
the holes, named "(made, check)"; a tool without speeds gets the
calculator's for the setup's Stock Material, or the default Stock
Material, none without either), one **Spot** for the ticked
holes at each top (Spot Drill First, on; the cone to the Spot Diameter,
typed in the design's length unit, the smallest drill's by default, so no
hole gets a chamfer: chamfers are cut with the part's other chamfers; a spot drill at hand first, then a
chamfer mill at hand, then the libraries'), then one **Drill** a group
in tool order. Each Drill keeps its group by its Hole Selection (Same
Diameter, or Same Thread when tapped, with Only Same Hole Depth and Only
Same Z Top), so a model change updates it; groups its rule cannot tell
apart (a counterbored hole and a plain one of its drill) are one Drill;
a group like a ticked one but unticked makes that Drill take its holes
as picked. Its Bottom is the holes' wall bottom; through holes and holes
ending in a drill point get Drill Tip Through Bottom, a flat blind hole
is drilled to its floor. After every Drill, with **Tap Threaded Holes**
(on), one **Tap** a tapped group (H7a, 2026-12-15): Cycle Type Tapping
on the same holes (the same Hole Selection), to the thread's depth (the
whole wall when it has none), and in a hole the drill's point ends in no
lower than where the drill is still its whole width; **Tap Clear of Blind
Bottom** keeps it that much higher in blind holes; left empty, the tap
stops at least three pitches above the last of the hole's full width
(`TAP_CLEAR_PITCHES`, a start until the machine is measured; mitcad#6477),
as a rigid tap runs on past its Bottom, and the group's row says so. 0 is
a value: down to that width. Through holes are tapped to their bottom. Its tap: a cutting
tap of the thread's size, pitch and hand with flutes long enough, at
hand first, then the libraries' (a forming tap is never taken: it
wants a bigger drill); with none, one made to the thread, its tap drill
the Drill's, named "(made, check)". A tap the calculator gives no
speeds (a spindle too fast for it) is said in the message. A taper pipe
thread is drilled, not tapped; with a cosmetic one its cone counts as the
drilled wall (mitcad#7229), so the Spot starts at the hole's face and the
Drill goes to its bottom, also in a plate thinner than the taper. Then the setup is generated; the
drilled-first check (H3) runs on every Tap as on a hand-made one.
Counterbores come later. The `cam_hole_plan` query (`setup`,
`min`, `max`, `tool_search`, `spot`, `spot_diameter`, `skip_groups`,
`tools` [{group, tool}], `spot_tool`, `tap`, `tap_clearance`) gives `rows`, `spot`, `tools` and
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
setup, in the export folder) and opens it in the browser to print.
**Setup Sheet (All Setups)…** on the CAM folder's right-click does the
same for the whole job: a **job summary** first (each setup's machine,
program units, work offset, program code, cycle time and post status, the
total cycle time, and every tool with the setups it cuts in), then each
setup on a page of its own. **Post Process** writes the whole job's sheet beside
the program, named after it (`Op1.ngc` and `Op1 - setup sheet.html`),
the setup just posted marked **This program**, while **Write the Setup
Sheet** is ticked (on at first, remembered; off for a few operations'
program); a sheet that cannot be made never holds the program, the
status line says why. A sheet of that name that is there already is
replaced only when you say so.

The `cam_setup_sheet` query takes `setup` (one), `setups` (a list, in
its order, a setup given twice once) or `all: true` (every setup), and
`design`, `version` (`{number, date}`, the design's version), `labels`,
`pictures` and `current` (the setup marked This program, its page in the
units it was posted in); it gives `{setups, title, html, codes}` (`codes`: each milling
program's code by its setup's id), and with one setup also `setup` and
`code`. Each setup's part:

- **The unit** (mitcad#7224): the setup's Program Units, said under the
  title ("All lengths in inches, feeds in in/min"). Every length,
  position, depth and feed of the page is in it, the tools' pictures too,
  as the program has them on the control: inches with up to four
  decimals, millimetres with up to three. What has a unit in its own name
  keeps it: a tool named "6 mm end mill", the notes, a manual block's
  comments. Setups of one job in different units are each in their own.
- **The design's version** beside the program's code: its number and day
  ("Design version 4, 2026-12-20"), its day alone for a file saved without
  a version ("Design saved on 2026-12-20"), or "Design not saved" when it
  has changes that are saved nowhere. It is on every page, the job
  summary too, and at the foot of every printed sheet where the browser
  prints page footers of a style (`@page`). The application gives it
  (`savedVersion`, `app/files/MainWindowVersions.cpp`); a query without
  `version` has the day the design was last saved, when nothing changed
  since.
- **The part** the setup machines: its name, part number, revision,
  description, material, quantity, project and author, as a drawing's
  title block and the Bill of Materials read them from Property Sets (own,
  computed, linked and a configuration's values: `Document::title_text`).
  Only what the design has is shown, and a design that says nothing of its
  part has no such block. A setup of one component has that component's
  values, or the design's when the component has none of its own; a setup
  of several, or a nest's sheet, has a row for each part with how many of
  it the setup machines. The quantity is the property's, else the Bill of
  Materials' count of the component.
- **The material** in that block is the one the setup cuts. When a part's
  own material is another the sheet says so ("The setup cuts another
  material than the part's own: …"); when it cannot be told whether it is
  (a material of your own), the part's own is named beside it. A setup
  without a stock material shows the parts' own.
- **Setup notes:** the setup's Notes (setup panel, `notes` of
  `cam_setup_add` / `cam_setup_edit`, "" clears them, trailing blank
  lines dropped) in a box under the title, as written; a milling
  program writes each line that is not blank as a comment after the
  setup's name (with comments on). No notes: the program as before.
- **The setup:** the machine, the work offset and work zero, the stock
  and its top, the material, the Safe Height and Clamp Height (milling),
  that the program probes the work zero first, the fixtures by name, the
  program's lowest point and its range in X, Y and Z (all its moves,
  arcs counted, in work coordinates: a quick check that nothing goes
  where it should not), the cycle time and tool changes.
- **Pictures of the setup** (with `pictures`, the application's): the
  stock before any cut, see-through, its fixtures, the bodies and the
  work zero's arrows, without toolpaths, seen from the front right above
  and from the top, beside the setup's facts. The query leaves a place
  for each (`<img data-mitcad-picture="iso-1">`, `"top-1"` for setup 1,
  between `<!--mitcad pictures 1-->` and `<!--/mitcad pictures 1-->`);
  the application renders the 3D view offscreen and puts each picture in
  as a PNG in the page. Pictures that cannot be made (Simulate open, no
  stock) are left out and the status line says why; a lathe setup has
  none.
- **The program's code** (`code`): six letters and digits, printed big
  beside the title and as one comment line near the start of the milling
  program, `(MitCad program code 7KQ2MX)`, written also with comments off.
  It is made from the program, the post and the units, so the operator
  can see the sheet and the program on the control belong together: the
  same program posts with the same code, any change to it gives another.
  A post of your own writes it as the post it was copied from; lathe
  programs have none.
- **Whether it was posted:** the file the program was last written to,
  the day and MitCad's version, or "Not posted yet"; when the program
  posts differently now (its code, or for a post recorded before the code
  its program, differs), Post status says "The toolpaths changed after that
  post: post again before running it" (the file on disk is the old
  program), else "Up to date".
- **The tools** in the order they are loaded: diameter (and corner radius
  of a bull nose), flutes, stick-out, flute length, the deepest point it
  cuts (marked when that is deeper below the stock's top than its flutes
  are long), holder, vendor and part number, the operations it cuts, its
  time.
- **Tool assemblies:** a side view of each milling tool in its holder
  (the holder library's or your own, as the simulation draws it; without
  one the tool alone, "Holder not known"), drawn in black lines with the
  holder light grey: the stick-out and the gauge length (tip to the
  holder's gauge line) dimensioned, the flutes' end marked, and a dashed
  line where the stock's top is when the tool is at its deepest cut. All
  to one scale, the longest 45 mm tall on paper, unless the shortest
  would be under 14 mm: then each to its own (the sheet says so).
- **The operations** in the program's order: under the name the threads a
  tap, a Thread Milling or a Threading cuts (`M6x1 - 6H`), tool, spindle
  speed, cutting and plunge feed, coolant, lowest point, range in X and Y,
  stock to leave on walls and floors and step down where the operation sets
  them, time, notes. A
  manual G-code block shows as a row where it is written, with its name,
  "The program stops here (M0)" or "Optional stop (M1)" when it does, and
  its comments (not its G-code).
- **Pattern copies:** each copy of a toolpath pattern with its work offset,
  its shift from copy 1 and, round an axis, how far it is turned.

It is built from the setup's program and timeline, so it says what the
posted program does; a setup that does not post gives the post's message
instead. Its words are English; `labels` maps them to the shown text (the
`cam_setup_sheet_labels` query lists them, each a message the
application translates as it does the model's), the rest stays English.

### Sanity Check

**Sanity Check** on a setup's right-click, beside **Setup Sheet…**, and
under **Before Posting** in the setup's panel (mitcad#8011) opens one
read-only report of the setup before it is posted. It needs no Simulate
session, generates no toolpath, changes nothing in the design and neither
holds nor lets a program through: the post gate stays **Post Process**'s.
In the panel it checks the setup as the design has it, without the changes
not yet kept with OK. **Save…** writes the report as one HTML file with its
pictures in it.

What it found comes first, the gravest at the top, each with a sign and
words (**Did not pass**, **Look at this**, **Not checked**, **Check
passed**):

- **The toolpaths:** each active operation passes when its toolpath is up to
  date, and does not when it is out of date, was never generated or failed
  (with the error). Suppressed operations are listed apart.
- **The program:** whether the whole setup posts, and what the post gate
  would hold. It is judged only while every active operation is up to date;
  else it, the plunges, the leftover stock and the loose pieces are **Not
  checked**, never passed. The coolants are always judged.
- **Same coolant:** an operation whose coolant differs from the most common
  one is named; when no coolant is the most common, the tie is told.
- **Coolant for the material:** by the rules below, with the reason. A pair
  without a rule, a stock without a material and a material the rules do
  not know are **Not checked**.
- **Plunges into stock:** straight down moves at the plunge feed that cut
  solid stock, with their depth and place. Drilling and plunges into stock
  cleared before are counted apart.
- **Leftover stock:** what stays on the part above Simulate's starting
  **Leftover Stock**, by the distance Simulate's comparison colors by. The
  waste beside the part and tabs are not counted. Where operations leave
  stock on purpose, up to the largest amount they leave is **Look at this**.
- **Loose pieces:** those Simulate finds cut free (mitcad#7308).

| Stock | Coolant | |
|---|---|---|
| Wood, plywood, MDF | flood, mist | does not go: it swells and the chips clog |
| Wood, plywood, MDF | none, air | goes |
| Titanium 6Al-4V | none | does not go: the heat stays at the cutting edge |
| Titanium 6Al-4V, Steel 1040 and 4140, Stainless 304 and 316, Aluminum 6061 and 7075, brass, copper | flood | goes |
| Gray cast iron | none, air | goes |
| any other pair | | not checked |

After them come the stock with the work zero drawn on it, the heights the
tool travels at in work coordinates with a sentence that says which of them
the rapids use (stock top Z 5, Safe Height 15 and a clamp that needs Z 25:
the tool travels at Z 25, 20 mm above the stock), each operation with its
values, time and toolpath from the top and the front, the tool changes in
the program's order and the total time. A turning setup has the toolpath,
program and coolant checks only; the report says what is not checked.

**After posting.** When every active operation is up to date and the program
has nothing the post gate holds, the report's program is kept as the
reviewed one, for each setup, while the design stays open: in the
application's memory, not in the design and apart from the post history.
**Post Process** then notes the file it wrote. The next Sanity Check reads
that file as it is on disk and compares it with the program reviewed before,
line by line, with the post processor, the units, the operations and the
copies it was posted with: a changed feed, other units, some operations only
or a line edited by hand all show. The same lines mean only that: not that
the program is safe to run. Nothing is compared, and the report says why,
when nothing was posted, no program was reviewed before, the file cannot be
read, or **Split output by tool** wrote several files. A check that is
cancelled, fails or does not pass keeps the program reviewed before it.

The model's part is the query `cam_sanity_check`
([API reference](../core/model-api/src/reference/manufacturing.md#cam-the-sanity-check)).

### New Operation on a setup's row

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
  takes, but at least the tool's radius long: a shallow level is ramped
  at less than `angle`) or `helix` (round a circle of the tool center's
  `radius` beside the cut's start, tangent to it, at most `angle`
  degrees, then once round at the depth). A helix that does not fit (it
  would cut a wall, an island or the part) falls back to the ramp, a ramp
  along a cut shorter than the tool's radius to the plunge. The
  operation's notes say so (Contour, Pocket, Rest Machining, 3D Roughing,
  3D Adaptive Clearing, V-Carve Clearance, and Adaptive Clearing with a
  ramp; its helix has a note of its own), each such place painted in the
  view (`plunged`); not where the middle of the tool meets no material
  (beside the stock, or where this or an earlier cut it follows went as
  deep). The tool comes down to the level above in a straight line first
  (that is air), at the plunge feed.
- **Ramp Feed per Minute** (the operation's `cutting.ramp_feed`, the
  engine's `Cutting.ramp_feed`): the feed of a ramp's legs and a helix's
  turns going down into the material; a plunge, and the straight way down
  to the level above, stay at the plunge feed. Empty, 70 % of the feed
  (the usual rule of thumb), following the feed when it changes; shown
  greyed in the panel (Feeds & Speeds, where the entry is a ramp or a
  helix). On a steep ramp or helix it is less: only as much as takes the
  tool down no faster than the plunge feed (the plunge feed over the sine
  of the angle; mitcad#6477); a typed value is taken as it is. Operations made before it (no `cutting.ramp_from_feed` in the
  file) ramp at the plunge feed as they did, so their programs post the
  same; typing a value gives them one. A Contour's Ramp Down the Contour
  keeps its own Ramp Feedrate.
- **Holding Tabs** (`Tabs`, contours): `layout` by `count` per outline or
  one about every `spacing` mm, `width` of the material left and `height`
  above the bottom. Only the passes below the tabs' top rise over them:
  the tool goes straight up at the feed before a tab, runs over it for
  its width plus the tool's diameter, and comes straight down at the
  plunge feed after it; a ramp stops short of the first tab. Tabs that do
  not fit along an outline are refused. The design model's operation
  keeps them as `tabs` `{count | spacing | positions, width, height,
  shape}` and sends the engine the `layout` of the one it has (`count`,
  `spacing` as a length value evaluated in mm, GitHub #1770, or
  `positions` as points of the work plane); the Contour panel's Tab
  Layout chooses between them.
- **Tabs at positions** (`TabLayout::Positions`, mitcad#6197, GitHub
  #1870): one tab for each point, on the loop whose outline is nearest it,
  its middle at the loop's place nearest the point (a point at a corner:
  the middle of the way round it), the same on every pass. An outline
  without a point has none. A tab is never moved: two that overlap (each
  takes its width plus the tool's diameter along the loop), one past an
  open outline's end, one longer than its loop and one where the tool does
  not run along the outline are refused with the place. The rest of the
  cut makes way instead: a start chosen by the program that would lie
  under a tab goes to right after it, and leads take a place where they
  keep clear of the bridges. An Entry Position stays where it was picked,
  so a tab over it, or a lead there through a tab, is refused. On a nest's
  sheet every copy of the part gets the tab
  (`core/model-cam/src/document/cam/placed_tabs.rs`).
- **Triangular tabs** (`Tabs::shape`, `TabShape::Triangular`, mitcad#6197):
  over the same length as a flat tab the tool climbs along the outline to
  the tabs' top at the middle and down again, at the cutting feed, with no
  move straight up or down; round an arc the climb is an arc with Z. A
  pass between the bottom and the tabs' top climbs only the part of the
  triangle above its own depth. They go with every layout, and a ramp and
  the Finishing Overlap stop short of the first tab as with flat ones. The
  height is the tool's: a flat end mill cuts with its edge a radius beside
  its middle, so the bridge it leaves is `width` wide at the bottom and
  `height * width / (width + diameter)` high at its middle (a 4 mm wide,
  2.5 mm high tab cut with a 6 mm end mill: 1 mm).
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
- **Slot feed** (contours and a pocket's offset loops, Stock Contours too,
  mitcad#8014; `ops/slot_feed.rs`): `slot_feed` `{feed, mode, stock}`, the
  model's `slot_feedrate` and `feed_reduction` with the setup's stock. The
  operation marks its ordinary moves as it makes them (cuts and links at the
  cutting feed; no entry, ramp or explicit finish, whatever its feed), and the
  finished path is gone through once in cutting order. At each place the
  engagement is the angle of the cutter's leading half in material, 0 to
  180°, worked out exactly from the sweeps before it with the tip as deep or
  deeper, the stock's box and, of a stock that is no box, its height map;
  nothing is averaged behind the tool, so a short heavy cut and the first cut
  after a lift count. `slots_only` gives the slot feed from 179° on.
  `by_engagement` also falls from the cutting feed at the stepover's
  engagement (a contour's: 40 % of the diameter) to the slot feed in eight
  levels, rounded down. A stretch shorter than the tool's diameter between two
  at the slot feed stays at it: after a corner of a slot the tool has less in
  front of it for its radius. A move is split only where its level changes, an
  arc on its own circle; the changes are found to a sixty-fourth of the
  radius. A bull nose and a V-bit count with their radius at the least depth
  of cut. Left out, or not below the cutting feed, the path is as it was.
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
  on Contour, Pocket, Adaptive Clearing and Rest Machining; on 3D
  Roughing and Horizontal Finishing each floor's, [3-axis
  machining](#3-axis-machining)): the bottom
  is raised by it before the engine sees it; refused below 0 and when it
  reaches the top. The wall's stock to leave keeps its name
  `stock_to_leave` (the panel's Radial (wall) Stock to Leave).
- **Holes cut over** (a Pocket without Stock Contours, on a picked face):
  as Adaptive Clearing does, an inner loop of the face stays an island
  only where the part stands above the bottom on it (a boss) or inside
  it (a pin in a counterbore); a through hole, a blind hole or a
  counterbore going down is cleared over, not gone round. The part must
  be seen to go down inside the loop: one with the part level with the
  floor inside it stays an island. An older design's Pocket on a picked
  face posts different G-code where the face has holes, so it opens out
  of date once (a word in its fingerprint, `pocket_over_holes`), and
  Generate gives the note.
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
  the limit; the next ring may then grow by half again (0.9 times and a
  tenth in a pocket measured in larger cells, below). A front that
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
- **Walked pockets** (`ops/adaptive/walk.rs`): after the opening, each
  part is also cleared by walking: a cleared area grown step by step on
  MitCad's grid, each step's direction found by measuring the area it
  cuts. The tool goes through
  the material in short steps (an eighth of its radius, a quarter where
  the way has been steady), each step's turn searched so that it removes
  what a straight cut at 0.95 of the limit's depth would, and every
  stretch of one radius is kept within the limit (with an allowance of
  10 % of its depth, `ALLOWANCE`: a 45° limit may measure 47.3°). A pass runs along the
  edge of the material with it on the climb side, turns in and out along
  short arcs through cleared ground, and ends where it has gone a radius
  cutting nothing; the next starts where the cleared ground meets the
  material, at the beginning of a front, reached at the feed through
  cleared ground (within the limit) or else lifted. Material behind a
  neck narrower than a pass is entered by a new helix at its far end, or
  else cleared by the rings from the ground the walk cleared. With Stock
  Contours the tool comes down only where it cannot meet the stock the
  Stock Offset allows for, and feeds in from there. Which of the two
  plans a pocket gets goes by its size, not by timing them (`little_wider`):
  the rings where it is closed and nowhere wider than 2.2 times the tool,
  where the walk wanders, else the walk; the other one only where that
  cannot keep to the engagement. Both Ways is planned by the rings alone
  for now, and so is an area measured in larger cells (below).
- **Smooth reversals** (Transition Type Smooth, walked): each cut comes
  in tangent to its first step (the lead-in's arc aimed at the way the
  cut turns into the material, not along its edge), and the tool goes
  from the end of a cut to the next in tangent arcs and straight lines:
  from the cut's own end where the arcs have room (the lead-out left
  out), else from the lead-out's end; where a pass ends against the wall
  with no room to turn, straight off it and in a tangent arc into the
  next lead-in. The arcs are a quarter of the tool's radius at most,
  smaller where there is less room; a way round (back along the cut, or
  through the cleared ground) is pulled straight where it can be and its
  corners rounded. Every such way keeps the tool's center clear of the
  walls (its lines as the walk's ways are; its arcs along chords they
  bulge past by 0.1 µm at most, the chords that much farther from the
  walls) and within the limit, else the way is the straight one. On the
  bench (Smooth on every job, against Smooth's rings): 71 %
  fewer turns over 45° at the floor where the walk is kept, a quarter
  less machine time (acceleration and corners counted) and a third fewer
  lifts, the engagement held; with Straight line the walk is as before.
- **Arcs out** (every walked pass): a pass's points become arcs
  and lines, from each point the piece that reaches farthest. An arc goes
  through every point it stands for within a fifth of the Stock to Leave
  (0.01 mm with none; at most 0.02 mm and the lines' own tolerance),
  turns one way by half a turn at most, bulges past none of the walk's
  steps by more than the lines' tolerance (as far as a line leaves out a
  point), turns at a join no more than the points did there or about
  11 degrees, and keeps the tool's center clear of the walls (checked as
  the links' arcs are); else lines as before. The walk's replay measures
  the arcs as they are cut. On the bench: 45 % fewer moves,
  the time and the engagement as before; fewer blocks for controllers
  with a short look-ahead.
- **From the air, down outside again:** a walked pocket the tool comes
  into from outside the stock (Stock Contours, or an open side on the
  stock's edge) that lifts on its way comes down again outside the stock
  (the tool clear of it by its radius) and goes in at the floor from
  there, never onto the stock's edge; with no such way in, the walk
  leaves that start to the fronts. (Found when the arcs moved one walk a
  few microns: it lifted and came down 0.16 mm over the stock's edge.)
- **Facing:** loops round the stock from the outside in, each a step
  deeper, the corners rounded about the material's corners (a corner
  loads the tool less than a side); it comes down beside the stock and
  into each loop slantwise.
- The measure is a grid of a fortieth of the tool's radius
  (`ops::engagement`); the whole path is measured again at the end and
  made again with a smaller step (0.7 times; a pocket up to seven times,
  a facing up to three) where a stretch is still over the limit; a
  pocket that cannot be kept within it is refused in words. The grid has at
  most six million cells (about 97 mm square with a 3.175 mm tool, 184 mm
  with a 6 mm one). A larger pocket, 2D or a level of 3D Roughing, is planned
  and measured in larger cells, as many as there may be, as long as they are
  no larger than a twentieth of the tool's radius and a sixth of the cut's
  depth at the load set (`measure_cells`; twice as wide a pocket, less with a
  light load; the facing keeps to the finest cells). Such a pocket is planned
  by the rings alone and never walked (`Ground::coarse`, mitcad#8018): in the
  larger cells the walk was reported to take 34.8 minutes for a plain 120 mm
  pocket that the rings of 0.98.0 cleared in 11.2. One still larger is
  planned by the step alone and not measured: neither its load, nor where
  the tool goes straight down, nor what is left. The operation's notes say
  so, once however many of its levels are such (`too_large_to_measure`,
  `Told::unmeasured`). Its fronts are ordered as a measured one's
  (`schedule_unmeasured`), but the tool stays down only on ways over ground
  cut just as far as the plan had it there, and comes down where it has cut;
  Both Ways cuts fronts back on such ways, not with a Lift Height. 3D
  Adaptive Clearing measures in cells of any size (mitcad#7840). A stretch of
  the measure never spans a lift: the end of one cut and the start of the next after the tool went
  up are measured apart. The opening spiral after a plunge or a ramp is
  measured as the fronts are and made again, growing slower, while it is
  over the limit.

Since 0.86.0 Adaptive clears with round rings and starts a pocket from
its middle, on purpose: an Adaptive Clearing operation of a design saved
by an older version posts different G-code once Generate has made its
toolpath again. The other operations post as before. An adaptive clearing
generated before the walk, 2D or 3D, shows "out of date", so that it is
looked at again: without Stock Contours an open pocket is now cleared from
outside the stock, and a picked face's holes are cleared over. The notes
tell both, for the jaws and clamping screws there. In the same way,
since the walk (after 0.91.0) an Adaptive Clearing pocket that is walked
posts different (mostly shorter) G-code; one cleared by the rings posts
as before. A Smooth one is walked too (after 0.93.0) and posts
different G-code then; a Straight line one posts as before. Every walked
pass is written in arcs where they fit (G2/G3 in place of runs of short
lines), so every Adaptive Clearing operation whose walk is kept posts
different G-code. Since mitcad#7840 an area of more than six million of the
finest cells, 2D or in 3D Roughing, has its fronts cut one side after the
other: it posts different, mostly shorter, G-code once
Generate has made its toolpath again. Areas below that post as before.

The Adaptive Clearing operation's further settings (GitHub #1110; each
left out of the file when unset, so an older design cuts as before):

- **Optimal Load** (`optimal_load`, mm): the engagement given as the
  width of a straight cut, `acos(1 - 2 load / D)` for a tool of diameter
  `D`; more than 0 and less than `D`, and not together with Maximum
  Engagement.
- **Transition Type** (`transition_type`): `smooth` joins the cuts where
  the tool stays down in arcs tangent to both (where such a way keeps
  clear of the walls within the limit; walked, see Smooth reversals
  above), `straight_line` (left out: what older designs cut) in a
  straight line. The panel offers Smooth for a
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
  the stock (all the offset allows for counts as material, cut within the
  load), so every depth starts in the air outside it (no helix; the
  entry a plunge there whatever the operation's entry says). The room
  outside the stock grows with the grid, so a large engagement does not
  swallow it. A way down beside the stock is clear of it: where the
  tool's edge would be over the stock by up to a fifth of its radius, it
  goes down further out and in at the feed (`down_beside_the_stock`).
  Where the tool goes up between fronts it comes down on ground already
  cut at that depth; a way down that would land on a thin sliver the
  fronts left is moved beside it onto cut ground and feeds in. The
  finished path is replayed and a way down onto uncut stock is refused
  in words, the place shown.
- **Open sides on the stock's edge** (without Stock Contours): a
  picked area whose outline has open stretches (the part drops away just
  outside them) that lie on a side of the stock's box is also planned
  from the air past them in, as Stock Contours would, with only those
  stretches run straight out (Parallel) past the stock: the material is
  the same (nothing is added inside the stock's box, nothing of the part
  stands in what is added). That plan is made only where every part of
  the tool's room reaches the air (`adaptive_open_sides`; else a part
  would need a way down of its own), and that plan is kept wherever it
  plans (outside wins); where the plan from a helix is refused
  (the tool does not fit the pocket, no helix of the Minimum Ramp Diameter fits) the one from
  the air is taken. The part is meshed once per operation, only when a
  stretch lies on the stock's edge. An older design's Adaptive Clearing
  of such an area may post different (quicker) G-code once generated
  again.
- **Open pockets** (without Stock Contours): a picked area with walls
  and open stretches is run out to the stock by the Extension Method
  (shown on Adaptive Clearing whether Stock Contours is ticked or not, as
  the Stock Offset is, which is kept to)
  and cleared from outside the stock in, every depth starting in the
  air, as Stock Contours clears it; an open chain of edges or sketch
  curves is cleared so too. **Outside wins:** whatever can be reached
  from outside the stock is. The run-out is kept wherever it plans; else
  the plan from the open sides on the stock's edge; the plan from a
  helix inside is made only where neither plans (a closed pocket). Their times
  are not compared: the plans inside clear less (out to the part's edge
  less half the tool, where the run-out goes past it), and ramping into
  the material wears the tool, about halving its life. Where the run-out
  would take in some of the part, or cannot be made, it is not made.
- **Holes cut over** (without Stock Contours, as with it): on a picked
  face, an inner loop stays an island only where the part stands above
  the bottom on it (a boss) or inside it (a pin in a counterbore); a
  through hole, a blind hole or a counterbore going down is cleared
  over, not gone round.
- **Bosses found** (without Stock Contours): inside a closed chain of
  the model's own edges or a sketch profile, each boss of the part
  standing above the bottom is gone round as an island: its footprint
  seen from above (drafts and overhangs taken in, not a section at one
  height). Where the part still stands inside the outline (a boss joined
  to the pocket's wall, or an outline drawn across the part), a chain of
  edges is refused in words with the place shown: pick the floor's face,
  or the boss's edges too; a sketch profile is then cleared with the
  bosses it found (a sketched pocket is often not modelled). An older
  design's Adaptive Clearing of such an area may post different G-code
  once generated again.
- **No-Engagement Feedrate** (`no_engagement_feed`, a feed) and **Lift
  Height** (`lift_height`, mm): only on the ways from one cut to the next
  where the tool stays down and that cut nothing. The first level is
  emitted with each way marked and replayed on the material at the
  simulation's grid; a way that removes anything keeps the cutting feed
  and stays at the floor. On a way that cuts nothing the tool lifts by
  the Lift Height, goes over at the No-Engagement Feedrate (the
  machine's maximum feed when unset, never less than the cutting feed;
  older versions the cutting feed, so an
  older design's Adaptive Clearing posts quicker G-code once generated
  again) and comes down at the plunge feed.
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
  room) is left uncut and the others are cleared (`pocket_leaving`); the
  operation's notes say so, with the required and the largest available
  diameter: "Left uncut: 1 area. The helix into this area cannot be made:
  …". Refused in those words, its place given with the refusal, where the
  operation has nothing else to clear. Left empty, it is a fifth of the
  tool's diameter, at most the helix itself (the model's; the engine alone
  shrinks the helix and goes straight down where none fits, which the notes
  say with each such place painted in the view, `straight_down`).
  Stock Contours areas are entered from outside the stock and
  are not checked. A helix asked for smaller than the minimum is
  refused as such.
- **Predrill Positions** (the operation's `predrill_positions`, picked
  points, a hole by its edge; the engine's `predrill`): where holes are
  drilled for the tool. A closed area with one in it is gone down into
  there, whatever the entry: a rapid to the approach height only, then
  straight down at the plunge feed on every level, and cleared from there
  out (`Link::Drilled`); of several in one area the one with the most room
  round it. The pick is trusted: whether a hole was drilled there, and how
  wide, is not checked, so nothing goes down fast. The notes say of each one
  used that the tool goes straight down there, and how wide and deep a hole
  it needs; the position is the note's place, painted in the view, and its
  X and Y are in the detail for agents and the log (`placed_note`,
  mitcad#6644). One that is not used is told with the reason: outside the
  areas, too close to a wall for the tool, or the area is entered from
  outside the stock; the position is that note's place too (mitcad#6648).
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

**Adaptive Clearing's Rest Machining**: a tick in the
panel of Adaptive Clearing (`rest` in its kind: a source as above,
Previous Operations or a Chosen Operation; a bigger tool is Rest
Machining's own and refused), for the smaller tool after a bigger one. It
clears only what was left, at the operation's own load, where Rest
Machining runs along the walls and into what it finds at full width.

- What was cut is taken from the earlier operations' toolpaths themselves
  (`EarlierCut`, `Rest` in `ops/adaptive.rs`): at each level every place a
  tool's end went at or below it, as wide as that tool cuts there. Their
  kept toolpaths are used, not made again.
- `pocket_after` plans each level on that ground: the tool comes down
  where the floor is cut already or outside the stock, else by the
  operation's entry (an area nothing reached), and the wall loops run only
  where stock is left. `open_sides_after` does so from an open side. Levels
  with the same left are planned once. A plan that would come down onto
  what was left is refused.
- What is left thinner than a tenth of the tool's radius is no work to go
  to: it is the finishing's.
- With no operation before it (Previous Operations) the whole area is
  cleared, with a note; where nothing is left it has no moves, with a
  note. Neither is an error. A chosen operation that is missing,
  suppressed or after it is refused as Rest Machining's is, as is a lathe
  setup.
- An earlier operation in a toolpath pattern this one is not in counts at
  every copy of the pattern, for Rest Machining (the operation) too.
- An Adaptive Clearing that leaves places too tight for its tool says so
  after Generate, with what to do: `Left for a smaller tool: … To clear
  it, add an Adaptive Clearing with a smaller tool and tick Rest
  Machining.` (`left_for_smaller_tool`, `left_after`; only what is inside
  the stock counts). A channel is told of down to a tenth of the tool's
  radius wide, when it goes on for more than twice its width; what a round
  tool leaves in a corner is not. The largest one told is the note's place
  (the engine's `PlacedNote`, mitcad#6644), its X and Y in the detail only.

### 3-axis machining

Phase 3 (`core/cam/src/ops/surface.rs`, `zlevel.rs`, `roughing.rs`,
`raster.rs`, `waterline.rs`, `horizontal.rs`): freeform bodies machined from their
triangle meshes in the work coordinates (the model meshes each body
within 0.005 mm, placed by its occurrence; no OCCT in the crate), with
flat, ball and bull nose end mills and tapered mills with a ball tip.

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
  end mill, golden section for a bull nose). A chamfer mill or an engraving
  cutter is a cone (`SurfaceCutter::cone`, its flat tip and the angle of its
  flank): on a slope steeper than the flank it rests on the flank's upper
  rim, and along an edge its highest point is in closed form too. The
  finishing operations here still refuse it (`SurfaceCutter::of_tool`). A
  tapered mill with a ball tip is that cone tangent to its ball (the corner
  radius that of the tip, the flank's own tip 0): beside a steep wall its side
  rests on the wall's top edge before the ball comes down, along an edge by
  golden section. Its paths are sampled for the tip
  (`SurfaceCutter::end_radius`). A flat end mill rests on a
  sloping edge with the very end of the chord its disc cuts, so the
  distance there is held to the radius: a contact lost to rounding is a
  hole in the wall (mitcad#6226). Each contact gives the
  surface's normal there, for the slope split. The triangles are binned
  in XY. Stock to leave is the cutter grown by it all round and raised by
  it.
- **A shank wider than the cutter** (`Tool::wide_shank`,
  `SurfaceCutter::under_shank_of`) comes down with it, 0.2 mm larger: every
  finishing here and 3D Roughing keep it off the bodies, the tool resting
  higher or farther out where the shank would touch. A note tells along how
  much of the cut (`held_by_shank`).
- **Raster finishing** (`RasterOp`): passes at an angle back and forth
  across a boundary (where the tool's center goes; the box round the
  bodies, the stock's outline in the model), spread evenly at most the
  stepover apart (a tenth of the diameter by default, of a tapered mill's
  ball tip: `Tool::end_diameter`, Round Finishing's too); along a pass the
  tool is dropped at most a quarter of its radius (the tip's) apart and again between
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
- **Waterline finishing's Ramp** (`WaterlineOp::ramp`, a `ContourRamp`;
  `ops/waterline/ramp.rs`, mitcad#6016): in place of the levels one after
  another (Constant Z) the tool goes down round each wall all the way,
  never steeper than `angle` and never more than `max_stepdown` (the step
  down when left out) a lap.
  - *The same wall:* the loops of the levels and of the top are found as
    for Constant Z. A loop goes down to a loop of the next level when the
    band of grid nodes free at the one and blocked at the other joins
    just those two (a vertical wall has no band: its loops cross the same
    grid edges). Where loops split or merge the ramp ends on its level
    and each loop below starts a ramp of its own.
  - *Between two levels* the points of the two loops are paired in order
    round them. The blocked end of an upper point stays blocked at every
    height below it and a lower point is free at every height above it,
    so between the two the bisection with the drop-cutter finds the wall
    at the very height the tool is at; no point is interpolated.
  - *The fall* to the next point is at most the angle's over the way there
    and the pair's share of a lap's stepdown (of 98.5 %, less three
    points' share, as loops of two levels do not share a lap out alike).
  - *Gouge:* the way between two points is checked with the drop-cutter
    of a cutter half the tolerance smaller, and points on the wall are put
    in where it is blocked; thinning the points out takes the other half.
    A way that cannot be cleared is not cut: the tool lifts over it.
  - *A ledge* (the wall jumps out across a floor between two levels) ends
    the ramp just above it; the lower wall starts from the level above.
  - *Ends:* each ramp ends with a lap round level at the cutting feed. One
    that starts below the top comes down round its first loop from the
    level above, beside the wall until it meets it.
  - *In and out:* the plunge is beside the wall (a half, a quarter or an
    eighth of the radius off it, where that is free and inside the
    boundary), then a level move in; the same out before the lift. Only
    where there is no such room (a slot as wide as the tool) the tool
    goes down on the wall.
  - `min_slope` and the boundary leave out stretches of the laps, the
    tool lifted over them. More than 10 000 laps down one wall are
    refused in words.
- **Slope split:** raster finishing with `max_slope` cuts only where the
  surface it rests on is at most that steep, waterline finishing with
  `min_slope` only where it is at least that steep; the same angle on
  both splits a part between them (the shallow areas by raster passes,
  the steep walls by waterlines).
- **Roughing by levels** (`Roughing3dOp`): the stock cleared level by
  level from the top down, the levels at most the step down apart and at
  each floor of the bodies raised by the stock to leave (flat floors keep
  exactly that). 3D Adaptive also has levels down a wide floor with a
  little fall (`Surface::falling_floors`: up to 3 degrees, four times the
  tool's area or more), so that at most a twelfth of the tool's diameter
  is left on it over the stock to leave. Where all levels together would be
  more than 500 those are farther apart (`with_falling`), and a note says how
  much stays. The floors may have a stock to leave of their own
  (`floor_stock`, the model's `axial_stock_to_leave`): the levels and the
  cylinder's end are then raised by it, the walls keep theirs. At a level
  the tool's center may be where the cylinder of its radius grown by the
  stock to leave, its end raised by it, rests no higher than the level, inside the boundary: those edges are found like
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
  leaves its floor ridges to the finishing. A tapered mill with a ball tip
  keeps off the bodies as the cylinder of its widest radius, which holds it
  and leaves more stock beside walls, and clears a level as a flat end mill as
  wide as its tip would (`clearing` in `roughing.rs`): stepover, load and
  helix go by the tip, and a stepover wider than it is refused. Passes spaced
  for the top of the taper would leave walls between them.
- **Horizontal finishing** (`HorizontalOp`, `horizontal.rs`, mitcad#6015):
  the level areas of the bodies finished each at its own height, after 3D
  roughing. An area is the mesh's level triangles facing up that share
  edges (`Surface::level_areas`); a level strip within 0.006 mm of a curve
  that goes on into its neighbours (the top of a round) is a piece of a
  curved face and left out. The tool's center may be where the tool, grown
  to the sides by the walls' stock to leave, rests no higher than the area
  (the exact drop-cutter, so a bull nose goes as far into a fillet as its
  corner has room), inside the boundary, and where the flat of its end
  reaches the area: every place where it cuts some of the floor, so a
  floor with an open edge is run over by the tool's radius and a shelf
  narrower than the tool beside a wall is finished from over its edge.
  The edges of that are found as a roughing level's; the passes are a
  pocket's loops in it, spaced for the tool's flat, one and a half
  tolerances inside its edges, at the area's height raised by the floors'
  stock to leave. From loop to loop the tool goes straight at the floor
  where that way stays inside, however far, else over the retract height
  and down at the plunge feed, as the other finishing operations do. It
  takes no account of what is left over a floor: it cuts it in one pass,
  so it follows a roughing. Picked faces say which floors, sketch profiles
  where the center goes; an area that only touches the boundary from
  outside is not brushed. An area without room for the tool is left and
  said in the operation's notes. Flat and bull nose end mills.
- **Round finishing** (`RoundOp`, `round.rs`, mitcad#6017): passes round a
  center (picked, else the middle of the box round the boundary) for
  domes, bowls, bosses and wheels, the tool dropped as in raster
  finishing, whose boundary, slope limit, stock to leave and joins it
  shares (`Probe` and `Linker` in `raster.rs`).
  - **Spiral:** one Archimedean spiral, its turns evenly at most the
    stepover apart. A boundary that is a circle round the center (within a
    tenth of the stepover) ends it with one turn along the edge, an island
    that is one starts it so; any other boundary cuts it into stretches,
    clipped where it crosses the outline. It is written as lines within
    the tolerance in space of the spiral on the surfaces: its height
    changes all along, so there are no arcs to keep.
  - **Radial:** passes along radii, all the same way (the tool goes back
    over the retract height), at most the stepover apart at the boundary's
    farthest point or at the Stepover Radius. Toward the center every
    other one ends where it would come closer than 0.4 of the stepover to
    its neighbours, again and again, down to 4 to 7 that end round a
    circle narrower than the stepover. The gap left by a halving is twice
    that spacing, within the stepover, so the surface is covered
    everywhere. Halving needs their number to be 4 to 7 times a power of
    two: up to a quarter more than the stepover alone asks for.
  - **Direction:** climb keeps the material not finished yet on the right
    of the travel: a spiral turns counter-clockwise on the way out and
    clockwise on the way in; radii cut outward follow each other
    clockwise, inward counter-clockwise. Conventional is the other way.
- **Slope finishing** (`SlopeOp`, `slope.rs`): loops or parallel rows on
  the shallow ground and level passes round the steep walls in one
  operation, for a ball or bull nose end mill (a flat one with both
  spacings set; a tapered mill is refused: the split does not yet know where
  a cone's side touches). The loops are `slope/scallop.rs`, the rows raster
  finishing's (`Probe`), the levels waterline finishing's (`free_chains`),
  linked in `slope/walls.rs`.
  - **Split:** the tool is dropped once on a grid; a node is shallow or
    steep by what it rests on, 30 degrees between them by default. A face
    within a degree of the split goes one way as a whole, to the side it
    borders clearly more, else steep, so the mesh's rounding never cuts it
    twice or in patches. Where the ground turns through the split, the slope
    of a node is the mean round it, up to the tool's radius each way: the
    border, and the loops that follow it, do not go from triangle to
    triangle. The panel's **Surfaces to Cut** (`areas`) takes one
    kind alone.
  - **Spacing:** one cusp height `h` (0.005 mm by default) with the
    corner's radius `r` gives `s = 2 √(2 r h - h²)` along the surface: the
    loops are `s` apart along it, the rows `s cos(split)` seen from above
    and the levels `s sin(60)` down (`s sin(split)` with a steeper split):
    the steepest rows and the walls of 60 degrees leave just `h`, steeper
    walls less, the ground from the split up to 60 degrees more, `3 h` at
    30. A hollow hardly larger than the ball leaves more. Either can be set
    instead.
  - **Loops:** the distance from the outline of the shallow ground is
    marched over the tool's own heights (`slope/field.rs`); loop `k` runs
    `k s` from it. Where loops from two sides meet, the middle gets a loop
    of its own when it is more than half a spacing from them. Where two
    sides nearly meet, up to a stepover past the overlap or over an edge
    just too steep, they run on through the strip between. From loop to
    loop the tool swings over within a few spacings, or all the way round
    (`spiral_shallow`).
  - **Overlap:** the passes run on over the border, three stepovers by
    default, measured along the surface. At the top of a wall only the loops
    or rows do (`Ground::find_tops`): the ends of the levels would mark the
    shallow ground there. With Steep Only the levels run on at the top too.
    A pass is carried through where it would only stop for a short way.
  - **Sharp edges:** a contact on an edge that no face lies along (7
    degrees or more from all of them) is no ground: passes go round a
    sharp edge by the overlap only. With **Contact Only** (`contact_only`)
    they end at an edge with nothing to cut behind it (the boundary runs
    along it, or the face behind is left out): a pass goes on over it only
    where the edge would else stand higher than the cusps. A step lower than the tool's radius (a
    raised letter) has no wall the levels could cut: the loops go over its
    edge, and where it is steep under the tool a pass at the height of the
    floor goes along its foot. Between two edges the tool lies in a groove
    too narrow for it, and the shallow passes cut as deep as it goes.
  - **Level floors** (`floors`) are left to Horizontal finishing unless
    asked for; a floor's height gets a level of its own round the walls.
  - **Order:** walls and shallow areas by their highest points, or one
    kind first. A pass waits for all passes higher up within a diameter of
    it, so walls far apart are cut one after another and close ones side
    by side (`by_depth`: all level by level).
  - **Links:** arcs of a tenth of the diameter lead in and out. A loop
    round a wall steps down along the wall to the loop below, or goes down
    all the way round (`spiral_steep`). Beside a wall steeper than some 80
    degrees it may go into the wall by 0.02 mm (twice the tolerance, as the
    loops themselves are drawn within it): it would jump to the wall's top
    and off again from one point to the next (`Ground::rest_by_wall`). The tool
    stays down to the next pass where the way over ground already cut is
    short. Open passes are cut one way, going back 0.5 mm over the pass
    just cut when that is quicker than lifting, or both ways. A way down
    steeper than 45 degrees runs at the plunge feed.
  - **Arcs** (`slope/arcs.rs`): when the path is whole, one arc (G2, G3, a
    helix going down) stands for three or more lines at one feed no faster
    than the cutting feed. It is at most half a turn, of a radius up to
    1000 mm, passes within 0.005 mm of all their ends in the plane and in
    height, and bulges past none of them by more than 0.01 mm. Every 0.1 mm
    along it the tool must be off the part (within the tolerance, as for the
    lines) and off the faces to avoid; else the lines stay.
  - **Low lifts** (`slope/been.rs`): from cut to cut farther away the tool
    goes up to 2 mm over the part and over what may still stand, and
    across at a feed (the No-Engagement Feedrate, else the machine's
    most). What stands is known from this path alone, on a height map of
    where it has been: over any other ground, and under a Clamp Height, it
    goes at the retract height with rapids, as before. The strip of one
    stepover beside the last pass is gone over at the cutting feed. Down
    again it is quick to 2 mm above, where nothing can stand. A low way
    that would come too near to the faces to avoid, or leave the Boundary,
    goes at the retract height too: the map says nothing of a clamp that
    stands in that strip.
  - **Cancel and limits:** the planning asks for a Cancel at every row,
    loop, level and arc, in the threads `spread` starts too. More than 20,000
    levels, more than 25 loops from one node of the grid to the next, and
    loops through more than 40 million of its cells (about 2 GB) are
    refused in words.
  - **Faces to avoid**: wherever the tool grown by the clearance would
    touch one of them is ground of neither kind. The passes end at that
    line, without an overlap, and no link goes over it. The rapids across
    go over them: with the clearance they must be under the retract
    height, else the operation is refused. Only the picked faces count,
    not the rest of their body.
  - **What the roughing left** is not looked at (whoever programs the part
    sees to it): it cuts everywhere, like the other finishing operations,
    and stays up to date when the roughing changes. It is only said, by
    Generate (a finding, `stock`, before any other) and with the written
    program (`warnings`), when more than half the tool's diameter of stock
    stands in its way: nothing roughed it, or a roughing stopped too high.
    No toolpath depends on it and no program is held for it. For that the
    stock as the operations before it left it is compared with the surface
    under a layer that thick (`leftover.rs`,
    `core/model-cam/src/document/cam/not_roughed.rs`): on a steep wall an
    even allowance counts by its thickness, and specks count for nothing
    unless they are more than twice as thick as allowed (a thin post).
  - Tests: `core/cam/src/ops/slope_tests.rs`, `leftover.rs`,
    `core/model-tests/cam/src/slope_finish_tests.rs`,
    `boundary_edges_tests.rs`, `tools/ui-cam-slope-test.sh`.

### 3D adaptive clearing, deepest first

The **3D Adaptive Clearing** button makes a `roughing_3d` with `adaptive`,
Stock Contours, Fine Stepdown, `deep_first` and `wide_where_shallow` on; the 3D Roughing panel shows the same
settings with its Adaptive Clearing tick. Older operations have none of the
new settings and cut as they did.

A new one starts from its tool (`startAdaptive3d` in
`app/cam/MainWindowCam.cpp`): Optimal Load 40 % of the diameter, Minimum
Cutting Radius 10 %, a helix of 2 degrees and 95 % across, 0.5 mm Stock to
Leave, a Lift Height of 0.3 mm. Another tool picked in the panel changes
those not typed over; an operation being edited keeps its own.

- **Order** (`deep_steps`, `up_from` in `ops/roughing.rs`): the stock is
  taken in slabs of at most the step down. In each the deepest level is
  cut first, over the tool's full depth, then the levels above it, at the
  bodies' floors and at most the fine stepdown apart, only where the deeper
  cuts left material. Where the slabs end is chosen for the least time, the
  helixes into closed areas counted. A floor smaller than a tenth of the
  tool's area gets no level of its own. With Fine Stepdown off
  (`deep_first` alone) the way up stops only at the floors, and the
  operation's notes say how much metal stays on such a small floor where it
  is more than a quarter of the step down (`Told::floors`).
- **Wide where shallow** (`wide_where_shallow`, `adaptive_at`): a level that
  cuts no deeper than a tenth of the tool's diameter is planned with half
  the tool's width where the Optimal Load is less: little metal over a large
  area, the skin on top of a part above all.
- **In rounds** (`better_rounds`, `where_it_cuts`): what the deeper cuts left
  of a level is planned on what stands alone. Where that comes down three
  times or more, the level is also planned as if whole, from the outside in,
  and only the stretches that meet material are cut. The quicker one is
  taken, a way down counted as a second more.
- **A start against the material** (`near_way`, `Coarse::open_beside`): the
  ways between cuts keep a little off what stands, and a long cut may start
  nearer than that. The way then ends at the nearest open place beside the
  start, and goes straight in from there.
- **Settings of the walk** no operation has a field for are fixed for 3D
  adaptive clearing, as real parts did best with (`SETTLED` in
  `ops/adaptive/settled.rs`); 2D Adaptive Clearing and 3D Roughing keep
  their own. They go with the thread an operation is planned on, and every
  thread started for it takes them over (`carried`).
- **Even passes** (`even` in `ops/adaptive/walk.rs`, `ops/adaptive/walk/even_line.rs`;
  mitcad#7317, GitHub mitcad/Mitcad#2023): each pass follows the level line
  of the live distance to what stands, a depth in from its edge. Round a
  corner of a plain box that line was tighter than a pass turns (0.15 of the
  tool's radius at an Optimal Load of 40 %, against 0.5; at half the tool's
  width, on the skin of a part, there was no line at all): each pass ran past
  the corner and came back slowly along the next side, and every lap repeated
  the bulge of the one before. Besides, the line was as coarse as the grid it
  was read from (a tenth of the radius) and lay deeper than a step may cut,
  so that steps turned off it again and again, on a straight side too. Now
  the line itself is one a pass can keep to: round the material no tighter
  than 0.55 of the tool's radius (the material opened by a disk of that
  size), measured on the simulated stock's fine cells, and a little less deep
  than a step may cut. A pass steers for where the line is half a step on,
  and sees its own cut in it only some three tool diameters later, not just
  after the corner it has come round. What each step may take, and the
  measure of the whole path, are as before. The step in from one lap to the
  next is still on the side where the lap began, and the corner that leads
  into it is cut less than the others, less so with every lap.
  3D Adaptive Clearing keeps the live walk as its only plan (`LIVE` and
  `ONLYWAVE` in `SETTLED`): it was the line, not the walk along it, that made
  the passes uneven. The test `the_even_line_costs_no_time` holds its machine
  time against the passes before and against the walk by the load alone.
  A 3D Adaptive Clearing posts different G-code once Generate has made its
  toolpath again; 2D Adaptive Clearing and every other operation post as
  before.
- **Straight along walls** (`close_clear` in `ops/adaptive.rs`,
  `Edges::way_clear` in `ops/path.rs`; mitcad#8080): a 3D level's tool center
  may go up to a hair off the edge of its area, nearer than the places a step
  was looked at were apart. Those places kept half their distance off the
  wall, so a pass beside one turned off it and back again and again. The
  distance from the whole step to the wall's lines and arcs is now measured
  exactly. 3D Roughing with Adaptive Clearing, with or without the fine
  stepdown, posts different G-code once Generate has made its toolpath
  again; 2D Adaptive Clearing keeps its tool's radius off the walls, more
  than the places are apart, and posts as before.
- **What is left** is known from the path itself (`Rest`, as Adaptive
  Clearing's Rest Machining). No thicker than the load, it is taken in one
  lap along the wall (`wall_laps`), else cleared adaptively. A lap is
  measured with its way on and off: one that would take more than the load
  begins a little farther along, or is not made.
- **Ways:** cuts on both sides of what stands in the middle are taken in
  turn, over it at the retract height, where that is shorter; two that
  sweep the same floor never change their order (`in_turn`). A straight way
  down over floor the path has cut goes at the no-engagement feed to
  0.25 mm above it, over what stands to 1 mm above that (`quick_down`, by a
  height map of the path so far). They are feeds, not rapids. Beside the
  stock, where a jaw may stand, it goes down at the plunge feed until it has
  cut there.
- **Stock to leave** is square to the surface: as thick on a slope as on a
  wall.
- **Too narrow for the tool:** an area with no room for a helix of the
  Minimum Ramp Diameter (a fifth of the tool's diameter when empty, at most
  the helix itself) or for the Minimum Cutting Radius is left uncut, and so
  is a wall lap where the tool would be buried past its load (`Left`,
  `only_landed`, `refuse_tight`). The tool never goes straight down into
  material. The program's notes say how many areas were left, and at how many
  places a lap was (`roughing_told`): those where the plan taken leaves
  metal at least 0.6 of the tool's radius wide under the tool, not the strip
  in a corner. A smaller tool clears them. The levels are looked at on a grid
  (`grid_step`: 0.45 mm for a 10 mm tool at the default tolerance): a slot
  with less than that to spare may fall between its lines, and is then left
  without a word, as one narrower than the tool is. A slot too narrow for
  the fronts of a plan's first try (0.2 mm to spare for a 10 mm tool at 45
  degrees) stays left when the plan is tried again with smaller steps for
  another place. The slabs below
  an area are looked at again on what then stands: a pocket that would run
  into it is left too (`not_under_left`).
- **Short bites:** the load of a cut is measured over one tool radius of
  its way. A turn at the end of a narrow channel is shorter than that, so
  the last quarter of a radius is looked at too: there a cut may take half
  as much again as the load, not more (`BRIEF`).
- **Over the load:** where no plan of a pocket keeps to the load (one tight
  spot in a long one), the plan least over it is taken if that is at most
  30 % (`Left::MOST_OVER`), and the notes say how much. Over that, and
  where a wide Minimum Cutting Radius is what stands in the way, the pocket
  is planned again with half the radius, twice at most (`with_radius`), and
  the notes give the radius used. All the other levels are then cut with
  that one too (`with_one_radius`): a level cut farther into the corners
  than those over it would run the tool's side into what they left. Then it
  is refused.
- **Rest Machining** (`rest`, off when left out; the sources, notes and
  refusals of Adaptive Clearing's above): what the operations before it cut
  is taken off first, from their toolpaths (`roughing_after`), so a smaller
  tool clears only what a bigger one left. It comes down in a feed only
  over floor they cut, else by the entry; without the fine stepdown each
  level is a step of its own. What they left is looked at as thick as it
  is: nothing is assumed cleared.
- **Side by side:** slabs, and the pockets of a level, are made side by
  side, at most a third as many as the computer has threads. So are the
  levels of a slab above its deepest: each first on a guess, that the levels
  between cut all the tool reaches (`Rest::guess`), and looked at again on
  what they really left (`holds`): with more to cut than guessed, a way down
  onto material or a cut over the load it is made anew. A level does not
  wait for a guess that turned out wrong (`no_more_left`), nor for those of
  the levels above it (`Ahead`), and one turn is kept free for the levels
  that are waited for. The path does not depend on the number of threads.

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
Mach3, Mach4 and Centroid CNC12: to machine zero, `G53 G0 Z0`, as no tool's length offset is on yet, so the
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

**Tool changes on LinuxCNC, Mach3, Mach4 and Centroid CNC12 (2026-12-13):**
before every tool change (not only the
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

| | grbl | grblHAL | RepRapFirmware | MillenniumOS | Mach3, Mach4 | LinuxCNC | Carvera, Carvera Air | Estlcam | Haas pre-NGC | MASSO G3 | RichAuto DSP | TwoTrees TTC6050 | Centroid CNC12 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Header | `G90 G94 G17`, `G21`, `G54` | as grbl | `G90`, `G21`, `G17`, `G54` | `G90 G21 G94`, `M4000` per tool, `G28`, `G6600 W` when asked, `G54` | `G90 G94 G91.1 G40 G49 G17`, `G21`, `G54`, then `G53 G0 Z0` | `%`, `G17 G90 G94 G40 G80`, `G21`, `G64 P<tol>`, `G54`, then `G53 G0 Z0` (no `G49`; before the first `T M6` when the tool length offset is off) | `G90 G94`, `G17`, `G21`, `G54` | `G21` (skipped by Estlcam; a notice says which units to set) | `%`, `O1000`, `G0 G17 G40 G49 G80 G90`, `G21`, `G54` (no feed mode code); no move before the first `M6` | as grbl (no `G49`: not a MASSO code) | `G90 G17`, `G21`, `G54`; a notice says how to set the controller | `G17 G90`, `G21`, `G54` (no other work offset) | `G90 G94 G17 G40 G49 G80`, `G21`, `G54`, then `G53 G0 Z0` |
| Tool change | M0 pause (manual), `T M6` (controller) | `T M6` | `M291` box (manual), `T` | `T` | `T M6` | `T M6`; by the controller's changer then the next tool's `T` alone | `M6 T` (1 to 6 on the Carvera; the Air: a comment, then `M6 T`) | a comment, then `M06` (the first manual tool: a comment) | `T M6` (the carousel; Z up by itself) | `T M6`, manual or by its changer (tools 1 to 100) | `T` alone (its changer); by hand only the first tool, a comment | none; only the first tool, a comment | `T M6`, manual or by its changer (tools 1 to 200) |
| Length offset | `G43.1 Z` when asked | `G43.1 Z` when asked | with the tool | with the tool | `G43 H` | `G43 H` | measured by `M6` | measured by `M06` (length sensor) | `G43 H` | with `M6` (its tool table or tool setter); none written | with `T` (kept by the controller); none written | none written; a comment when asked | `G43 H` |
| Spindle | `S M3` | `S M3` | `M3 S` | `M3.9 S` (waits), `M5.9` | `S M3` | `S M3` | `M3 S` (no `M4`) | `M03 S` (no `M04`), `M05` | `S M3` | `S M3`, `S M4`, `M5` | `M03 S`, `M04 S`, `M05` | `M3 S` (no `M4`), `M5` | `S M3`, `S M4`, `M5` |
| Coolant | M8, M9 (no M7 in its standard build) | M7, M8, M9 | M7, M8, M9 | M7, M7.1 air, M8, M9 | M7, M8, M9 | M7, M8, M9 | M7 air, M9 (no flood, no mist) | `M08` flood, `M09` (no mist, no air) | M8, M9 (no mist, no air) | M7, M8, M9 (no air) | `M08`, `M09` (no mist, no air) | M8, M9 (no mist, no air) | M7, M8, M9 (no air) |
| Dwell | `G4 P` s | `G4 P` s | `G4 S` s | (none needed) | `G4 P` s | `G4 P` s | `G4 P` s | (none: its own spindle start delay) | `G4 P` s with its decimal point (`P2.`) | `G4 P` ms (`P2000`) | `G04 P` ms (`P2000`) | none: an operation with one is refused | `G4 P` s, 0.01 to 327.67 |
| Rapid across in X and Y | `G0` | `G0` | `G0` | `G0` | `G0` | `G0` | `G0` | `G0` | `G1` at the machine's fastest feed | `G0` | `G0` | `G0` | `G0` |
| Canned drilling | none | `G98 G81/G83/G73`, `G80` | none | `G81/G83/G73` per hole | `G98 G81/G83/G73`, `G80` | `G98 G81/G83/G73`, `G80` | none | none | `G98 G81/G83/G73`, `G80`; a hole across in X and Y after a `G1` | `G98 G81/G83/G73`, `G80`; `G82 P` in ms | none | none | `G98 G81/G82/G83/G73`, `G80`; tapping `G84`, `G74` |
| Comments | `( )` | `( )` | `;` | `;` | `( )` | `( )` | `( )` | `( )` | `( )` | `( )` | `( )` | `( )` | `;` |
| End | `M30` | `M30` | `M0` | `G27`, `M0` | `M30` | `M2`, `%` | `G28` (clearance position), `M30` | (none) | `M30`, `%` | `M30` | `M30` | `G0 X0 Y0` at the safe height, `M30` | `M30` |
| File | `.nc` | `.nc` | `.gcode` | `.gcode` | `.tap` | `.ngc` | `.cnc` | `.nc` | `.nc` | `.nc` | `.cnc` | `.nc` | `.nc` |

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

**I and J as the controller reads them:** a controller works an arc's
centre out from the start as written (rounded to the program's digits) and
I and J, and refuses the arc where that centre's distance to the written
end differs from its distance to the start (LinuxCNC and Grbl: by more
than 0.005 mm and 0.1 % of the radius). The posts take I and J from the
written start, and of the values within a digit of the true centre's they
write those that make the two distances agree best (worst on small arcs
0.001 mm in millimetres, 0.0023 mm in inches). Where even those differ by
more than 0.003 mm and 0.05 % of the radius (a post of the user's own with
fewer digits, a very small arc), the arc is written as lines within the
arc tolerance instead.

**Short arcs:** an arc with I and J whose end equals its start is a whole
turn to every controller. An arc of less than half a turn whose end
rounds to its start at the program's digits (3 decimals of a millimetre,
4 of an inch) is therefore written as the line between its ends, or not
at all when Z does not change either; a meant whole turn (a helix turn)
stays one arc, except for a controller that takes no whole turn
(`PostProcessor::full_circles`, Estlcam and RichAuto DSP): there it is two
half turns, the first to the point halfway round and halfway down a helix.
A controller whose arcs are not known to move Z
(`PostProcessor::helical_arcs`, RichAuto DSP) gets an arc that does as
short lines within the arc tolerance; its other arcs stay arcs. The
toolpaths keep such arcs out of the outlines they cut
in the first place: an outline's arc with a chord under 0.01 mm is cut
as a line (`PathBuilder::segment`, used by the offset pocket, 3D
roughing and every cut along a path).

**Canned drilling cycles:** a drilling toolpath records its holes as one
`DrillCycle` (G81 in one go, G83 pecks out of the hole, G73 pecks that
break the chip; Q is the peck depth, R the retract height) beside its
moves, which stay for the checks and the simulation. With
`canned_cycles` on, grblHAL, Mach3, Mach4, LinuxCNC, Haas pre-NGC,
MASSO G3 and Centroid CNC12 write it modally (`G98` and the first hole, the other holes by X and Y,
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
(`post_with_lines`). grbl, RepRapFirmware, the Carvera
machines, Estlcam and RichAuto DSP get the moves. The controller pecks from the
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
outside 1 to 100; on RichAuto DSP inches, a tool changed by hand after
the program's start, mist coolant and air blast, tool 0, another work
offset within a program and manual G-code).

**Makera Carvera and Carvera Air** (mitcad#2349, `post/carvera.rs`):
two dialects with the same G-code but for the tool change. `M6 T<n>`
is the controller's whole change, the tool's length measurement and its
offset included: on the Carvera from the changer's six slots (another
number is refused), on the Air a stop at the change position for the
operator, announced by a comment with the tool's number and name. A tool
a program-driven changer has no slot for waits with `M600`. The end
writes `G28`, the machine's clearance position, in place of the
machine's park position. Inches are written with `G20`, one of the
controller's codes; the community firmware has a known problem with it, so
millimetres are the safer choice on that firmware.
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
before the Next Generation Control (NGC). An NGC mill is not this
dialect's. What it writes and why:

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
  full rate, so a G0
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
  control written from the control's documented rules, not from MitCad's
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
  at its own rapid rate, and reports a rapid whose path leaves its straight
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
(the G3 and the G3 Touch) on a mill or a router. Milling only; a MASSO
lathe or plasma post is not
this dialect's. What it writes and why:

- The controller skips a line it cannot run (a code not in its list,
  wrong syntax) and goes on, so a code it does not have would be lost
  without a word. The dialect writes only codes of its list: the header
  `G90 G94 G17`, `G21` or `G20` and the work offset (`G54` to `G59`, and
  a pattern's work offset per copy), no `G49`.
- `T M6` with the T word first, as the controller asks, for a manual
  change and its changer alike, with `M5` before it (the spindle has to be
  stopped before `M06`). MASSO takes the tool's length at that change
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
- Checked against the controller's documented codes only; no program has been
  run on a MASSO controller for this dialect.

**RichAuto DSP** (mitcad#6457, `post/richauto.rs`): RichAuto's hand
controllers on a mill or a router: the A1X (A11, A15, A18), A11plus, B11,
B15 and B5X (B51, B55, B57, B58). As documented in December 2026, the first
four share one list of G codes, headed for the A1X, B1X, A5X and B5X; for
the B5X itself only the settings and the tool change are described. Which
firmware the list starts with is not known (an example of *Version View* is
*A1.1936*). Milling in X, Y and Z only: the A axis of an A18 or a B58 is
not written, nor is the plasma cutting of an A12. What it writes and why:

- Only codes of the list: at a code it does not know the controller stops,
  or it may pass over it; both are described.
  `G53`, `G91.1`, `G94`, `M0`, `M2` and `M7` are not in the list.
- **The controller's settings.** What it reads of a program is set in
  *Auto Pro Setup*, *G Code Setup*. As delivered it ignores `F` (it cuts
  at its own work speed), `S`, `T` and `G54`, and *AbsCntr* is Off: an
  arc's I and J count from the arc's start, as MitCad writes them. Every
  program says so in a notice before its header, also with comments off:
  "Set the controller's G Code Setup to read F, S, T and G54, with AbsCntr
  Off, before running this program."
- The header `G90 G17`, `G21` and the work offset, `G54` to `G59`. While
  the controller ignores `G54` it cuts in the work coordinates chosen on
  it, so the work offset is not changed within a program: a pattern with a
  work offset per copy is refused in words.
- **Millimeters only.** The list has `G20`, but programs for machines with
  these controllers are also said to have to be metric. A controller that
  passes over `G20` would read a safe height of 0.6 in as 0.6 mm, so a
  program in inches is refused; the design may be in inches.
- **Tool changes:** the T word alone. The B5X changes the tool when it
  reads the T word, and programs for several spindles write `T1`, `M03` to
  `M05`, then `T2`. The controller keeps each tool's length and offsets, so
  neither `M06` nor `G43` is written, even when the setup asks for a
  length offset. No code of the list waits for the operator, so a program
  whose second tool is changed by hand is refused, as is a tool that a
  rack driven by the program has no slot for: post the operations of each
  tool as a program of their own (Post Process… on their Browser rows).
  The first tool of a manual change is in the spindle when the program
  starts and is only named. Tools are numbered from 1.
- `M03 S`, `M04 S`, `M05`; `M08` flood, `M09` off. `G04 P` in whole
  milliseconds, for the machine's spin-up and a drilling's dwell. The list
  gives `G04` and its unit but not its word; `P` is the usual one. The
  controller also has a spindle delay of its own.
- `G2` and `G3` in the XY plane. A whole turn is two half turns, and an
  arc that also moves Z is short lines within the arc tolerance: neither is
  described as an arc.
- Drilling is moves, also with canned cycles on: the list names `G73`,
  `G81`, `G82` and `G83` without the words they take.
- The program ends at the safe height with `M30`. The machine's park
  position is not written (there is no `G53`), which a comment says; the
  controller's own *Stop Status* moves it after a program.
- `.cnc` files.
- Checked against the controllers' documented codes and settings, and
  against programs for a B11 (metric, `M03S18000`, `G2` with I and J from
  the start,
  comments in parentheses, `M05`, `M30`). No program has been run on a
  RichAuto controller for this dialect.

**TwoTrees TTC6050 GRBL_ESP32** (mitcad#8002, `post/twotrees.rs`): the
TwoTrees TTC6050 router with its own TT_CNC_KIT board, its GRBL_ESP32
firmware and the 500 W spindle. Written from its operator's report: three
programs (a facing with T10, two bores with T15, a contour with T1) run one
after the other from the touch screen without a cutter. What it writes and
why:

- The header `G17 G90`, the units (`G21` or `G20`; the operator's programs
  were metric) and `G54`. X and Y stay set between the programs and only Z
  is set again for each tool, so a setup with another work offset than G54
  is refused, never written as G54, and so is a pattern with a work offset
  per copy.
- **No `G4`.** `G4 P3` ended the program and sent the touch screen back to
  its start. No dwell is written for the spindle's spin-up, whatever the
  machine's **Spin-Up Time** says, also where the speed changes within a program.
  An operation that waits (a drilling's **Dwelling Period**) is refused, as
  leaving the wait out would cut something else than asked.
- **One tool per program.** The touch screen does not go on after `M0`, and
  the machine has no tool changer: no `T`, `M6` or `M0` is written. A second
  tool and a machine whose **Tool Changer** is not *By hand* are refused:
  post the operations of each tool as a program of their own (Post Process…
  on their Browser rows). The tool is named in a comment.
- No tool length offset, also when the setup asks for one, which a comment
  says: Z is set with each tool, so an offset would count its length twice.
- `M3 S` and `M5`. Of `M4` there is only a picture of the operator's post, not a
  run, so a counter-clockwise spindle is refused. `M8` and `M9` were in the
  bores' program, one of those run: that shows that the controller takes
  them, not that something is connected. Mist and air
  blast are refused.
- **The end:** the spindle and the coolant off, up to the setup's safe
  height, across to X0 Y0, `M30`. The tool stays at the safe height that the
  program was checked with. A machine with a park position is refused (it
  would be a second end), and manual G-code is not written.
- `cam_post` checks the way back (`document/cam/work_zero_end.rs`), as no
  operation has it and Simulate does not play it: the last tool, its holder
  and the spindle against the whole stock and the fixtures, and with the
  setup's place on the machine its travel and keep-out zones. A way that is
  not clear is refused, also when the program would be written anyway.
  Without the place on the machine, a program that with X0 Y0 is longer than
  the travel is refused, and any other is written with a warning that the
  travel was not checked.
- Drilling is moves and arcs are arcs, helices too, as on grbl; `?`, `~` and
  `!` are kept out of comments and names.
- **Not tried on the machine by MitCad**: no program of this dialect has run
  on a TTC6050 yet. Run one without a cutter first, with a hand on the
  emergency stop, and check the spindle's speed before cutting: nothing in
  the program waits for it.

**Centroid CNC12 (Acorn)** (GitHub mitcad/Mitcad#1976 and #2027,
`post/centroid.rs`): Centroid's CNC12 control on a mill or a router, with
the Acorn, AcornSix, AllIn1DC, Oak and Hickory boards. One post for all of
them, begun from the milling post a user contributed and cut a part with on
an Acorn mill, and from the codes the owner of an Acorn router asked for.
What it writes and why:

- The header `G90 G94 G17 G40 G49 G80`, `G21` or `G20` and the work offset
  (`G54` to `G59`, and a pattern's work offset per copy).
- **Arcs** by I and J from the arc's start. The control reads them so while
  bit 0 of its **parameter 2** is clear, the default; with the bit set it
  would read them as absolute. `G91.1` is not one of its codes and is not
  written.
- **Homing:** before every tool change and at the end the program goes to
  the machine's Tool Change Height by `G53 G0 Z` (empty: machine zero), so
  the machine must be homed with its Z0 at the top. `G53` holds for its own
  line and needs `G90`. `G28 G91 Z0`, `G90` would go to the same place for
  a height of zero only.
- `T M6`, by hand and by a changer alike: `M6` takes Z home, stops the
  spindle and the coolant, and asks the operator for the tool or runs the
  changer. Then `G43 H` with the tool's number (not with the tool length
  offset off), across in X and Y, and down. Tools are numbered 1 to 200, as
  the control's library; another number is refused in words, also where a
  rack driven by the program loads the tool.
- `S M3`, `S M4`, `M5`; `M7` mist, `M8` flood, `M9` off; air blast has no
  command and is refused.
- **Dwells in seconds,** 0.01 to 327.67 in `G4 P`, which is what the control
  takes. A shorter or a longer spin-up or Dwelling Period is refused in
  words, and the same limits are kept for the cycles' `P`.
- Drilling cycles `G98 G81`, `G82 P`, `G83 Q` and `G73 Q`, then `G80`; how
  far `G73` backs off is the control's own setting. The `P` of a dwell is
  described for `G74`, `G82`, `G84` and `G89`, not for `G83`; a drilling
  with pecks has no Dwelling Period in MitCad, so none is lost there.
- **Tapping** `G84` and, left-hand, `G74`, with the feed the speed times the
  pitch. With **Rigid Tapping** on, `Q` is the pitch. The control does not
  keep `Q` from one line to the next then, so every hole's line has it:
  `G98 G84 X10 Y0 Z-12 R2 Q1.25 F375`, `X30 Y0 Q1.25`, `G80`. Rigid tapping
  must be set up on the control (parameter 36, a spindle encoder), which
  ignores a dwell then. With Rigid Tapping off there is no `Q`, and `P` is
  the dwell.
- **Comments** after a semicolon, which may stand anywhere on a line. The
  contributed post wrote them in parentheses, which its author's Acorn
  took; whether every one of these controls takes those is not known.
- `M0` stops for the operator; `M30` ends the program; `.nc` files.
- Not written: `G64` smoothing profiles, probing, a rotary axis, a stop to
  check the tool's height, `G85` and `G89` (reaming and boring are moves).
- **What it was checked against:** the documented G codes of the older
  M-Series control (2012), and for CNC12 v4.12 to v4.20 a part of the
  milling codes only (the pitch in `Q` and that it is not modal). Neither
  v4.20 for mills nor the router version was checked whole. No program of
  this version of the post
  has been run on a control: run one without a cutter first.

**The example TwoTrees TTC6050**
(`resources/cam/machines/twotrees-ttc6050.json`, `twotrees-ttc6050`) has the
values its operator runs it with: 600 x 500 x 100 mm of travel (X and Y from
0, Z down from 0), 3000-12000 rpm, no spin-up, a spindle nose 52 mm wide and
50 mm long, 0.5 kW, 5000 mm/min fastest feed, 3000 mm/min rapids,
500 mm/s², a corner tolerance of 0.01 mm, Rigidity Router, tools changed by
hand, no park position and no tools. Check them against your own machine.

**The example Tormach 1100M** (`resources/cam/machines/tormach-1100m.json`)
is the second built-in example: a small R8 mill on LinuxCNC (PathPilot)
with its listed values: 457 x 279 x 413 mm of travel, 70-7500 rpm, 1.49 kW
(2 hp), 2794 mm/min (110 in/min) in X and Y, tools changed by hand, with
Rigidity Small and its spindle power for the speeds and feeds
calculator (whose power check keeps its cuts small). Its Z feeds only
90 in/min: the fastest feed is the X and Y one.

**The example Haas Mini Mill (pre-NGC)** is MitCad's built-in example
machine (`resources/cam/machines/haas-mini-mill-pre-ngc.json`, listed by
`cam_library` with `library` `examples`): Import from Library in
Machines and Tools… copies it into the design, where it is edited like
any machine and can be saved into your library. It is the Mini Mill of
the classic control's years with its documented values: 406 x 305 x 254 mm of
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
that cuts when its operation runs on its own, a rack changer's own moves
into a fixture, a zone or the stock (mitcad#6620, [Tool
changers](#tool-changers): read from the program as it is posted, in the
dialect, the units and the copies asked). Held, nothing is written: the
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
check. Stock that stands in a Slope Finishing's way holds no program: it is
said in the answer's `warnings`, checked or not.
Lathe programs are not checked yet. Code:
`core/model-cam/src/document/cam/post_gate.rs`,
`core/model-cam/src/document/cam/tool_changes.rs`, `core/cam/src/post/mod.rs`
(`checks_notice`). Tests: `core/model-tests/cam/src/post_gate_h8_tests.rs`,
`core/model-tests/cam/src/rack_changer_6620_tests.rs`,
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
  range 1 to 100 and its dwell `G4 P{milliseconds}`, mitcad#5414,
  RichAuto DSP with what it does not take, mitcad#6457, below, the TwoTrees
  TTC6050's, mitcad#8002, Centroid CNC12, below) but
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
  without its header line is refused in words. A copy of RichAuto DSP
  (mitcad#6457) also holds three settings, each left out of the file when
  off: **programs in millimeters only** (`millimeters_only`: a program in
  inches is refused), **no stop for a tool change by hand**
  (`no_manual_change`: a program that needs another tool put in by hand is
  refused) and **helix turns as short lines** (`flat_arcs`: an arc that
  also moves Z as lines within the arc tolerance). A copy of the TwoTrees
  TTC6050's post (mitcad#8002) holds three more, left out when off: **no
  tool changer** (`no_tool_changer`: a machine with one is refused), **no
  dwell** (`no_dwell`: none for the spin-up, and an operation that waits is
  refused) and **end above the work zero** (`work_zero_end`: across to X0
  Y0 at the safe height before the program's end, checked as the dialect's;
  a machine with a park position is refused). A copy of Centroid CNC12
  holds `{change_z}` in its first move up (`G53 G0 Z{change_z}`: the
  machine's Tool Change Height, only on a line that starts with `G53`; the
  copies of LinuxCNC and Mach keep the height their line gives) and its
  tapping lines (`tapping`, below: `G84` and `G74`, a rigid tap's pitch in
  `Q` on every hole's line) and three
  more, left out when not used: **dwell limits** (`dwell_limits`: a shorter or
  longer wait is refused), the **length offset within the tool numbers**
  (`offset_in_tool_numbers`: also after a change by a rack's own lines) and the
  **work offset per copy** (`work_offset_per_copy`: a pattern's copies in work
  offsets of their own; a post without it refuses such a pattern). A copy of LinuxCNC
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
  work zero (mitcad#2880), what the controller does not take
  (mitcad#6457), the next tool (mitcad#3014), the file's extension, the
  comment style, arcs, full circles, the drilling, tapping and operation
  lines (GitHub mitcad/Mitcad#1977, below), and the first move up
  (`first_retract`: `G53 G0 Z0` in a new copy of LinuxCNC, Mach3 or Mach4, `G53 G0 Z{change_z}` in one of Centroid CNC12; empty, as in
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
`the_first_move_up_choices_are_kept_and_refused_when_they_do_not_hold_together`).
The controller itself was not run: the
order of the lines is checked as text.

**Cycle lines, operation lines, the generic post and post files** (GitHub
mitcad/Mitcad#1977). A milling post of revision 2 (`POST_REVISION`) also
holds:

- **Drilling cycles** (`drilling`: `drill` G81, `dwell` G82, `peck` G83,
  `chip_break` G73, `ream` G85, `bore` G89), each up to two lines: the
  cycle at a hole, with `{x}`, `{y}`, `{z}` (the bottom), `{retract}`,
  `{feed}` and `{peck}` or `{dwell}` where the cycle has one, and what a
  modal cycle writes at each later hole (none: its X and Y). MitCad writes
  `G98` or `G99` before the first and `G80` after the last hole of a modal
  cycle, or on a post with cycles per hole the whole line at each hole and
  the moves between; the lines name none of the three words. A cycle
  without lines is written out as its moves. A post of revision 1 has no
  `drilling` key: it writes MitCad's words, as it did.
- **Tapping** (`tapping`: `right` G84 and `left` G74 for a floating
  holder, `rigid_right` and `rigid_left` for the operation's Rigid
  Tapping), with `{x}`, `{y}`, `{depth}` (the Z of the bottom),
  `{retract}`, `{pitch}`, `{dwell}`, `{feed}` and `{rpm}`; the word with
  `{dwell}` (`P{dwell}`, `P[{dwell} * 1000]`) is left out where the tapping
  does not wait, also when the line's words are written together. They follow the
  post's drilling cycle style, a post without drilling cycles writes a
  whole line per hole; the setup's Canned Cycles does not matter. Without
  lines for the tap's hand and holder the program is refused: never the
  other's lines, nor the moves. `synchronised` is LinuxCNC's own `G33.1`
  for rigid taps in place of rigid lines (its new copy has it).
  `tapping_cycles` (G84 and G74 in MitCad's words) is still read; a new
  copy has the lines.
- **Lines around each operation** (`operation_start` before its first move,
  after its tool change, spindle and coolant; `operation_end` after its last
  move), with `{operation}` (its name; `{operation_q}` for a quoted text),
  `{rpm}` and a tool change's values; empty in a new copy. They may not move
  the tool: a line with an X, Y or Z word, `G28`, `G30` or `G53` is refused,
  as MitCad would not know where the tool is. After code there the next move
  writes all its words again.

A line that would cut a hole wrong is refused when the post is put: a
drilling line without `{z}` or `{feed}`, a peck without `{peck}`, a dwell
without `{dwell}`, a tapping line without `{depth}` or without `{feed}` and
`{pitch}`, one that joins `{dwell}` to another value or code
(`G84{dwell}`), and any cycle line with `G80`, `G98` or `G99`, also written
together with other words (`G98G81`). A tapping that waits at the bottom is
refused when the post's first line for it has no `{dwell}`. The feed counts as known after a cycle only
where the line says `F{feed}`; else the next cut writes it again.

`MyPost::from_builtin("generic")` is **Generic G-code**, what the milling
dialects share (`defaults`), for a controller MitCad does not ship: the
editor's *Start from* offers it beside the chosen controller's post. It has
no tapping and writes drilling as moves until the user says otherwise.

The editor opens a post of revision 1 as `MyPost::completed` gives it: with
the words it writes its cycles with as lines, writing what it wrote. Saved
unchanged it stays as it was; changed, it becomes a post of revision 2. One
difference: a post with `tapping_cycles` whose drilling cycles are not modal
wrote its taps as one modal cycle, and once changed writes a whole line per
hole, as such a post's tapping lines are written. The motion is the same.
Turning posts have not changed and stay at revision 1.

**Import Post…** and **Export Post…** (Post Process and Edit Machine, under
Save as My Post…) read and write a post file as the libraries keep it
(`cam_my_post_read`, `cam_my_post_export`). An imported post takes its
file's name as its id, or the next free one where the design or a library
has another post of that id, and is kept as Save as My Post keeps one.

A script in a post (conditions, options of its own asked in Post Process)
is not there: it needs a script engine, and a way to run a post that
somebody else wrote safely.

**The program last posted.** Post Process keeps the program it wrote to
a file for each setup in the design (`cam.posted`): its text (up to
2 MB; a longer one by its fingerprint), the day, the MitCad that wrote
it, and the fingerprints of the computed program (the toolpaths with
their tools, speeds and the setup's program data) and of the posting
choices (the controller, the units, the setup's post settings, the
machine and a post of your own as kept), and, for a milling post, the
program's code and the file's name (the setup sheet shows
them). A repeat post compares with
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
  length and time (`Toolpath::bounds`, `cut_length`,
  `machine_duration`).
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
  on a loaded machine, mitcad#2773, and its message has the last status
  reports, what the stream waited for, the free planner blocks and the
  stepper's restarts; the end is read when the machine is
  idle, its planner empty and its stepper at the planner's last target:
  a simulated stepper that ran dry on a loaded host and left the last
  segments in its buffer, which grblHAL's cycle start does not run
  without a planner block, is started with a jog of one step and back,
  mitcad#2931; its time follows the length of the cuts, so the plate of
  many ways (adaptive facing, a helix, rest machining, a ramp, tabs) has
  smaller areas there, with the same codes, and the dwell, the rack and
  the length offset are posted from the short program; at its full size
  the plate of many ways runs twice a day: ctest
  `core.cam_grblhal_long_sim`, mitcad#6058): every
  line accepted, no alarm, no realtime character, a hold per manual change on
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
  selected before the next motion, none after the last change), and a
  contour
  with Multiple Finishing Passes (mitcad#3109: three passes 0.5 mm apart
  round a block, Finish Feedrate 300 mm/min, Repeat Finishing Pass and a
  Finishing Overlap; every block accepted, each level cut at the bottom
  on its pass, the outer two at the cutting feed, the wall pass last, at
  the Finish Feedrate, twice round and on past its start).
- **The classic Haas control's rules** (mitcad#2960): its code is not
  open, so the Haas pre-NGC post's programs run through a validator
  written from the control's documented rules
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
  tool's, as the placement means it). After G27, G28, G30, a probing move,
  a tool change or a subprogram's call (M97, M98; its lines are not read)
  the position is not known until the axes are named again. What it does not follow is refused in words with its line (work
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
  checked, and manual G-code is not read: the position is not known after
  it. The report's `unchecked` lists those moves of a macro changer
  (mitcad#6865): the operation, the step, the line and why
  (`program_start`, `manual_code`, or `command`: a changer's line that
  homes, probes, changes the tool or calls a subprogram). When the lines
  leave the spindle at a place not known, the travel is checked from the
  park position, as after a change by hand, and listed too.
  `check_tool_changes_per_operation` takes a spindle model for each
  operation (its tool's holder). Simulate and the post gate run it for a
  macro changer (`core/model-cam/src/document/cam/tool_changes.rs`,
  mitcad#6620).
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
- **Time model**: the machine time (Machine, `acceleration` and
  `corner_tolerance`): each operation timed from a stop at its first
  point, the link on its own; a tool change takes no time (counted in `tool_changes`,
  the by-hand ones in `operator_stops`). After a tool change the tool is
  taken as above the operation's first point at the safe height, as the
  stock simulation takes it, so the link is the way down from there; the
  retract before the first tool takes none (its place is not known); the
  retracts and the park at the rapid rate. A tool change time comes later
  (simulation plan S7).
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
  end, `leftover` (S6, below), `material` (the setup's Stock Material
  with its appearance, `{id, name, look: {color, metalness, roughness}}`,
  null when there is none: the player draws the stock in its look, S6-4,
  [The stock's look in Simulate](#the-stocks-look-in-simulate)),
  `rapid_cuts`, `operations` (`first` move index, `moves`),
  `keyframes` and `heights` at the place. Then, with `session`, only the
  nodes changed since its last answer (`runs`, as `cam_simulate`'s
  frames). A milling setup's `heights` and `runs` are in micrometres, or
  in `per_mm` units a millimetre when asked: the player asks 100000, as a
  micrometre's rounding between nodes a few hundredths apart turns the
  surface's normal by a degree and more, grain on a shiny stock. The
  stock follows the player from place to place: the model marks the tiles
  of 32 x 32 nodes a move may have touched (`stock::tiles`), and an answer
  looks for changes, and compares with the part, in those alone. Any change to the design makes a new session (a whole answer
  again). Building it reports its progress to the document's job and
  stops when the job is cancelled; nothing is kept then.
- **Problems on the timeline** (simulation S5; milling setups). The first
  answer's `problems`, in the program's order, each with `kind`,
  `message` in words, `operation` (id), `move` (in its operation),
  `index` and `last` (the program's moves it spans), `at` (work
  coordinates, when known) and `depth` (mm, rapids and gouges):
  `rapid` (each of `rapid_cuts`); `gouge`, the move that first takes a
  node of the part more than the tolerance below the part's lowest height
  round it (the rule of `remaining`'s gouge: the same nodes and depths;
  not as deep as the operation is meant to cut into the part, a Trace its
  lines when its center runs on them, a V-Carve and its clearances their areas, a 2D Chamfer and a
  Deburr their breaks, a Texture its strokes inside its areas or beside its curves only: `GougeCheck::meant`, which leaves out the part
  higher than what they work on, such as a boss beside a V-Carve or the
  wall between areas at two heights, each area and line being looked at by
  itself, and a V-Carve or a Trace without a typed Bottom that goes through the stock),
  found while the build's threads cut (`Playback::build_checked` with a
  `GougeCheck` of `stock::gouge_heights`: after each move, the nodes it
  lowered, each node once; the deepest of a move, first by row and column
  on a tie, whatever the threads), runs of an operation's gouging moves
  at most 10 moves apart as one problem at the deepest; and the machine
  check's findings at their moves (`machine::check_with_moves`:
  `spindle` at the operation's first move, `feed` at the first move too
  fast, `travel` and `zone` at the move of the sample; the findings
  themselves and `cam_generate`'s are unchanged); `fixture` (FX2): the
  first hit of each part of the tool in each fixture ("Fixtures"); `table`:
  a Deburr from below that goes into the machine's table ("Deburr"); and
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
  `rapid` problem; and `tool_change` (mitcad#6620), on a machine with a
  macro changer: the first contact of each part of the tool, its holder
  and the spindle with each fixture, zone and the stock in the change
  before an operation, at the operation's first move, with `change`: the
  changer's line (`{step: unload | load, line}`) or `{step: travel}`. The
  answer then has `spatial_checks_skipped` too, and
  `tool_changes_not_checked` when they, or some of them, were not checked
  ([Tool changers](#tool-changers)). A lathe setup's answer has none yet.
- **Pieces cut free** (mitcad#7308; milling setups). The first answer's
  `loose_pieces` ([Stock simulation](#stock-simulation)), each with
  `index`, the last move of the operation that frees it. They are apart
  from `problems`, which hold the post; the player shows them among its
  problems (`cam::withLoosePieces`). With some operations chosen, the
  outline is that of the whole stock, not of what the earlier operations
  left, and a piece those already freed names no operation. The stock
  after each operation is sought only when the end has a loose piece.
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
  are measured again. Cancel stops the measuring between its pieces: the
  answer is refused, nothing of it is kept, and the session's next answer
  is whole. `point` (a work point on the stock's top, the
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
- **Section view** (I8, app only): the player's **Section** row cuts the
  view at a plane square to the setup's work X, Y or Z, the stock's cut
  face drawn from the heights the player holds (the stock's and the
  part's): the material over the part, the part, and the part cut into
  in three colours; pointing at it reads the stock's top, the part's
  top, what is left there and the material's width at that height (a
  thin wall's thickness). The tool and the toolpaths stay whole. View
  only: no query, nothing saved (app/COMMANDS-3.md).
- **Places** are `done` (moves of the program cut, in operation order)
  and `fraction` of the next; the answer's `tip` is the tool's tip there
  (work coordinates). The app turns a time into a place with
  `cam_timeline`, whose moves are the same ones in the same order. It
  asks both in one job, with its progress and Cancel, and what it needs
  of the toolpaths before (errors, tools, the work frame) from
  `cam_toolpaths` with `"moves": false`: the program's moves come over
  once, not on the window's thread.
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
  insert in a 95° holder; a grooving, parting or threading tool's the same
  way from its own values.
  The player's **Display** menu, kept per user: **Show Tool**, **Show
  Holder** (off: the cutter alone, a lathe tool's insert alone),
  **See-Through Tool**, **Programmed Point** (a cross at the point the
  program moves), **Show Table** ("The machine's table"), **Color by Feed**
  (off at first, a milling setup's: the cuts colored by the feeds their moves
  have, with the scale in Program Units).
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
  (its highest surface over each node). A round bar (`stock::bar`, GitHub
  #2061) is exact over each node: upright, a node outside its circle holds
  nothing; lying, a node holds the bar's top surface. **The limit of a lying
  bar:** a node is a column down to the stock's bottom, so the bar's lower
  side, which turns in under its axis, counts as stock: Simulate draws it
  straight down there, the material removed and left beside the part counts
  it, and a cut under the axis goes through it as through stock. The
  collision checks do not report it as a crash of its own: a tool and its
  holder come from above, and what comes over a node inside the bar's width
  meets the bar's true upper side there first; beside the bar there is no
  node. The grid spans the stock's box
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
- **Pieces cut free** (`stock::loose`, mitcad#7308): after the last
  operation, the material nodes (more than 0.02 mm above the stock's
  bottom) next to each other along X or Y are grouped into pieces. A piece
  is held when it reaches the outline of the stock before the cut: a node
  of the stock on the grid's edge or next to a node without material, so
  the edge of a stock body and of each copy in a pattern counts too. An
  outline node cut away still holds the material a step inside it, so a
  tool along a part as wide as its stock cuts nothing free. Every other
  piece of at least 25 mm² is told with its size and its middle in work
  coordinates (both within a step of the grid, to the millimetre in the
  message) and the operation that frees it, the first after which nothing
  held it (`CutAway`): "Contour 1 cuts free a piece of 50 × 60 mm at X65
  Y90 with nothing holding it. Add tabs, or leave a thin skin." It is a
  warning: a vacuum table, tape or screws can hold a loose part, so
  neither the simulation nor the post is refused for it. Known limits:
  - a tab narrower than the grid's step can be missed, which gives a false
    warning, and so can a slot narrower than the step, which gives none;
  - the height map cannot see undercuts;
  - a piece that reaches the stock's edge, a hole's edge in a stock body
    included, is not told, even if it is loose;
  - fixtures are not looked at: a piece under a clamp is told;
  - lathe setups are not covered.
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
`core/model-cam/src/document/cam/turning.rs`, the API in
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
  collision check of the holder are later work. Grooving, parting and
  threading tools have an outline for the picture too
  (`turning::outline`): the insert's width and corners, or the thread's
  angle and tip, the depth of cut and the holder's size are the tool's,
  the rest has usual proportions. They keep no hand: the picture is right
  hand unless the part number (without one, the name) starts with a
  left-hand holder's or insert's code (MGEHL, SEL, SNL, 16EL).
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
- **An operation edited into another setup** (turning: mitcad#6641;
  milling and Router Edge milling: mitcad#6642): the
  panel's **Setup** goes to the model with the changes
  (`cam_operation_edit`'s `setup`), which checks the operation once, as it
  will be in that setup. A move and an edit one after the other would check
  the old tool on the new machine, or the new tool and points profile in
  the old setup, and refuse them.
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
  contour), drilling on center (the drill at X0 in a holder that stands
  still, the part turning at a constant speed; down in one go, with chip
  breaking or with full retracts, written as plain moves; the boring
  after it starts in its hole), grooving (plunges at most 80 % of the insert's width apart,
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
  the depth stays the 60-degree rule of the pitch. A face the model has a
  thread on fills Threading's panel with it (mitcad#7221): the standard, the
  size, the pitch, the side, X1 and the thread's own length, not the face's,
  and the spindle's way, which is the thread's hand as the tool runs towards
  the chuck. What was typed or chosen before stays.
- **The spindle:** a constant surface speed (G96, m/min) under a limit
  (G50), or a constant speed (G97); threading and drilling always at a
  constant speed. Feeds are per revolution (G99).
- **Tapping on center** (`turning::drill::tap`, a Turn Drill with a tap):
  the tap stands still in a holder at X0, comes to the axis in front of
  the stock, goes in to the thread's end and out again in step with the
  spindle (`TurnMove::Tap`, always two: in, and straight back to where it
  started), and moves along X only with the tap out. It starts at least 3
  pitches in front of the stock, so that its feed is in step with the
  spindle before it cuts. Its pitch and hand are the tap's: the hand sets
  which way the spindle turns, whatever the operation says. Never plain
  moves: a post without a synchronised tapping block refuses it in words,
  as does the program (`drill::check_tapping`) at a constant surface
  speed, off the axis, at another pitch, without its way out or on the
  sub-spindle. The hole comes first: a drilling, a boring or the stock's
  own bore before it in the setup. None, one narrower than the tap drill
  or one not deep enough is a finding of `cam_generate` (`kind`: `hole`)
  and a warning of `cam_post`, never a refusal. The tap drill is the
  tap's Tap Drill, else its diameter less the pitch (less half the pitch
  for a forming tap); for a cutting tap without a Tap Drill that reaches
  a hole on the axis whose Hole feature has a taper pipe thread of its
  size (NPT, Rc), it is that thread's (1/2-14 NPT: 17.47 mm, not 19.52),
  in the warning and in the simulated hole (`turn_tap_in_hole`,
  mitcad#7230). The spindle runs on for a
  moment as it stops at the thread's end and the tap with it: how much
  depends on the lathe, and the depth is written as it was given.
- **Smallest bore** (`min_bore` of a boring bar, an inside grooving or
  threading tool; a diameter): what the insert and its bar go into
  together, wider than the bar. An operation that takes the tool into a
  narrower bore is a finding of `cam_generate` (`kind`: `hole`) and a
  warning of `cam_post`, never a refusal. The bore is the one the
  operations before it leave (`turning::bores_entered`: the stock's own,
  drilled, bored), at its narrowest from the face to 1 mm short of where
  the tool ends. Without a smallest bore an inside grooving or threading
  tool is held to its bar's size; a boring bar too thick for the bore is
  refused as before. Operations on the sub-spindle are not looked at.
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
| Tapping on center | refused in words | `G33.1 Z K`: in along Z to the thread's end, the spindle reversed, back out to where it started, in one block; K the pitch |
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
  and only with the spindle turning, G33.1 with Z and K alone, only with
  the spindle turning and never at a constant surface speed (LinuxCNC
  takes that without a word, and the tap breaks), M6 stopping the spindle, G43, G49,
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
  section), a tap its tap drill's hole. It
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
  number of its own) read back move for move, inches with line numbers and a
  remapped M6 (a tapping in its one block and what refuses it:
  `tap_tests.rs`), a tapered thread's K, the refusals, the reading refusing
  a Fanuc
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
`core/model-cam/src/document/cam/live.rs`, the API in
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
  the peck, the holes after the first by their place, `G80` after. Only
  a drilling is a cycle here: a reaming or boring is written as its moves
  (out at the feed), and a tap is refused in words at Generate and by the
  post (mitcad#6477), as these posts reverse no live tool.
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
  back; G83 and G87; the program check's refusals; the lathe check; the live
  cuts simulated.
  `core/model-tests/cam/src/live_tests.rs` (the api) and the UI test
  `tools/ui-cam-mill-turn-test.sh`.

### The Y axis, the B head and the sub-spindle

The rest of GitHub mitcad/Mitcad#346's mill-turn (mitcad#2319): Rust in
`core/cam/src/turning/` (`live.rs`, `post.rs`, `check.rs`, `stock.rs`,
`solid.rs`), the document's side in `core/model-cam/src/document/cam/live.rs`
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
  back; the program check's refusals; the
  lathe check; the turned stock following the part to the sub-spindle;
  the stock cut in 3D (its volumes, the flat's
  material gone, a closed surface). `core/model-tests/cam/src/axes_tests.rs`
  (the api: a flat, a tilted hole, a wrapped sketch and the hand-over on
  the mock kernel).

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
  read back; the codes'
  and data's refusals; the lathe check of its travel, speeds and chuck
  and of the turret's travel where it holds the part; the stock in 3D.
  `core/model-tests/cam/src/sub_live_tests.rs` (the api: a
  hole and a flat on the sub-spindle, the program, the toolpaths, the
  simulation) and
  the UI test `tools/ui-cam-mill-turn-sub-test.sh`.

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
  `tools/ui-cam-mill-turn-sub-test.sh`.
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
  `core/model-tests/cam/src/sub_turret_tests.rs` and the UI test
  `tools/ui-cam-mill-turn-sub-test.sh`.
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
  `core/model-tests/cam/src/turret_tests.rs` and the UI test
  `tools/ui-cam-mill-turn-sub-test.sh`.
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
- **Tests:** `core/cam/src/turning/manual_tests.rs` (the exact Fanuc program
  with an operation after the block, LinuxCNC, the sub-spindle, the
  refusals, the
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
- **The kerf** is each part's own Sheet Rules' (From Rules, the default of a
  new cut sheet) or one of the cut sheet's own for every part
  (mitcad#7222; `cut_sheets/kerf.rs` is the one place it comes from). Parts
  with different kerfs are each compensated by their own, and the program's
  notes give the range; a part whose rules set none, or that has no rules,
  refuses the program until the sheet has a value of its own.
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

**The layout** is nested by Nest Parts' engine ([below](#nest-parts)) on the
paths of the cuts, so that the spacing is the material left between two cuts:
true outlines, parts in the holes of others (their holes are cut before the
outline round them), grain, an offcut first, and further cut sheets of the
same size for what does not fit. What it was nested with is kept with the cut
sheet; a length, a part or a kerf that is another since marks it out of date,
and Nest Again nests it (reference/sheet-metal.md, *nest_cut_sheet*).

**Units.** The dialogs, the lists and the PDF show and take every length and
feed in the design's length unit; the settings are kept in mm and mm/min, and
the program is written in its own **Units**.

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
| `cam_operation_add`, `cam_operation_edit`, `cam_operation_delete`, `cam_operation_move`, `cam_operation_duplicate` (a copy right after it, mitcad#3019), `cam_operations_paste` (copies of several, here or from another design) | An operation of a setup: kind (facing, contour, pocket, drill, adaptive, rest; 3D roughing, raster, waterline, horizontal and round finishing), inputs (the stock, faces, sketch profiles, edges, sketch curves, points; bodies for the 3D kinds), tool number, depths, heights, speeds and feeds (from the tool unless set), stepover, stock to leave, direction, entry, tabs, lead, suppressed. |
| `cam_generate` | Computes the toolpaths and records each operation's input fingerprint; gives per operation its state, cut length, time and error, per setup the machine check. Cancel stops the planning itself, at the next pass, ring, level or try of an operation (`core/cam/src/stop.rs`): the command is canceled, no operation is kept as failed, and those computed before it cost nothing the next time. |
| `cam_machine_put`, `cam_machine_delete`, `cam_tool_put`, `cam_tool_delete` | The design's machines with their tool libraries. |
| `cam_machine_from_library`, `cam_machine_to_library` | Copies between the design and the user's or the project's machine library. |
| `cam_library_put`, `cam_library_delete`, `cam_library_tool_put`, `cam_library_tool_delete`, `cam_library_machine` (query) | A library's machines and tools edited in place (mitcad#2839, [Tool tables and files](#tool-tables-and-files)). |
| `cam_machines_put` | Several of the design's machines in one undo step, the operations following renumbered tools. |
| `cam_tool_uses`, `cam_tools_place`, `cam_tools_read`, `cam_tools_export` (queries) | The operations a machine's tools have, tools placed on a machine, a tool file read, the texts of tool and machine files. |
| `cam_setups`, `cam_operations` (queries) | The setups with their work frames and the operations' states (up to date, out of date, not generated, suppressed, failed with its error while the last Generate's failure holds for its inputs, mitcad#2841); a setup that cannot be computed (its work, or no machine while it has an operation to compute) with its own `error` (mitcad#2891). |
| `cam_toolpaths` (query) | A setup's toolpaths computed now, in work coordinates, with the machine check; with `"moves": false` the number of moves in place of each list, without the check. |
| `cam_post` (query) | A setup's G-code with its dialect and units (or others), with the file extension. |
| `cam_machines`, `cam_dialects`, `cam_library` (queries) | The design's machines, the dialects, the library's machines. |
| `cam_simulate` (query) | A setup's program cut out of its stock on a height map, up to a move or to the end, with snapshots along the way (runs to the micrometre); the material left over the setup's bodies (thickness, gouges, the thickest places); rapids that cut; pieces cut free with nothing holding them ([Stock simulation](#stock-simulation)). |

Values are millimetres (mm/min, rpm, degrees) as JSON numbers, or
expressions with units that the design's parameters evaluate (`"0.25
in"`), so inch users enter inches; the program is written in inches with
`post.units`. A parameter's rename rewrites the expressions that name it,
and a parameter they use is not deleted (mitcad#1830); so too the
quantities, spacings and angles of toolpath patterns, whose toolpaths stay
up to date (mitcad#6686, mitcad#7227). The rename of a
table or a column they read rewrites them too, and a table or a column
they read is not deleted (mitcad#6682). Errors follow the
api's rules: a message in words.

## UI

- The **CNC** tab of the **Make** workspace ([UI
  conventions](ui-reference/surfaces.md#ui-surfaces)): Setup (*New Setup*,
  *Machines and Tools…*), 2D Milling (*Facing*, *Contour*, *Pocket*,
  *Adaptive Clearing*, *Rest Machining*, *Drill*, *Helical Bore*), 3D Milling
  (*3D Roughing*, *Raster Finishing*, *Waterline Finishing*, *Horizontal Finishing*,
  *Round Finishing*), Turning and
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
  (mitcad#2901), MASSO G3, RichAuto DSP, TwoTrees TTC6050 and Centroid
  CNC12 with golden G-code per dialect.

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
  diameter, stick-out, holder), `library` (machine files in the
  user's and the project's folder).
- `core/model-cam/src/cam/` (the crate of CAM's commands above the model,
  mitcad#6409): `outline` (the kernel's curves and the
  sketch's segments as outlines of lines and arcs in the work plane,
  chained, each end to the nearest other end within 0.001 mm so that a
  curve sampled in pieces shorter than that is followed piece by piece,
  and nested into regions).
- `core/model-cam/src/document/cam.rs`: the commands (one undo step each,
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
- `core/model-cam/src/cam/simulate.rs` (the query's options) and
  `core/model-cam/src/document/cam/simulate.rs`: `cam_simulate`
  (reference/manufacturing.md, "CAM: stock simulation").
- The app: Simulate draws the stock as cut and, at the end, the material
  left (`app/cam/CamStock.*`, `app/cam/MainWindowCamStock.cpp`,
  `app/view/CamStockOverlay.cpp`; the colour roles `CamStock`,
  `CamLeftThin`, `CamLeftThick`, `CamGouge`).
- Tests: `core/cam/src/stock/tests.rs` (a flat end mill's pocket floor at
  its depth, a ball's groove of its profile, a V-bit's cone, a rapid
  through the stock, a faced stock leaving nothing, a gouge),
  `core/cam/src/stock/loose_tests.rs` and `core/model-tests/cam`
  (`loose_pieces_7308_tests.rs`) (a piece cut free, held by tabs or a
  skin, freed by a later operation, copies of the stock, a stock body),
  `tools/ui-cam-loose-piece-test.sh`,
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
mesh), a chamfer mill's cone against planes, a block's edge and triangles
in any position, a raster over a hemisphere leaving the two balls' scallop, a
waterline round a cylinder at its radius and the tool's, a stepped block
roughed with its stock to leave; the waterline's Ramp down a cone, two
bosses that join and a ledge
(`waterline/ramp_tests.rs`); the area faces cover seen from above
(`covered_tests.rs`: overlaps, touching corners, a ring's hole, a bowl and
its halves) and a bowl's face as
the Boundary in the model (`boundary_faces_5415_tests`).

## Open questions

For the owner; the defaults above hold until answered.

1. **Where CAM lives:** setups and operations kept with the design (like
   drawings), not on the timeline: agreed?
2. **The reporter's controllers first:** grblHAL and RepRapFirmware /
   MillenniumOS are the reference dialects for testing with the
   reporter; should their output be sent to the reporter for a dry run
   (air cutting) before phase 2 is merged?
3. **MillenniumOS's start:** the header homes (`G28`)
   and does not probe the work zero (`G6600`); should probing be a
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
- [x] A macro changer's contacts in Simulate and before Post Process
      (mitcad#6620), beside the holder and fixture checks the model runs.
- [ ] The tool changes' contacts in `cam_generate`, and the travel after a
      manual or a controller's change in the model's checks.
- [x] 3-axis roughing by levels and raster and waterline finishing on
      meshes (ball and bull cutters).
- [x] Horizontal finishing of the level areas, each at its own height,
      and the floors' own stock to leave on 3D roughing (mitcad#6015).
- [ ] Scallop finishing (constant stepover along the surface) and pencil
      passes in the corners the finishing tools leave.

## Nest Parts

mitcad#3362 (GitHub mitcad/Mitcad#1127): parts of the design laid out on
stock sheets for a CNC router, a milling setup per sheet, and one PDF of
the job with a page per sheet. The commands are in
`core/model-api/src/reference/manufacturing.md`, "Nest Parts"; the application's
**Nest Parts…** and **Export Nest PDF…** in
`app/command-notes/sheet-cutting.md` and `app/COMMANDS-3.md`.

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
stock ran out are listed.

This is the one packing engine (mitcad#7222): a cut sheet's nesting uses it
too, with each part's cut path as its outline, half the kerf as its margin and
its holes open to smaller parts. A nest for the router does not put parts into
holes: the sheet's operations cut in no set order, and a part in a hole
already cut would be loose.

**The lengths** (stock sizes, spacing, edge clearance, thickness) are numbers
or expressions of the design's parameters, listed in Where Used like the other
CAM values. A thickness left out is the parts' own, also when they change. A
changed length or part moves nothing: the nest's sheets are marked out of date
in the Browser, and **Nest Again** lays the components out anew.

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

## V-Carve

V-Carve (mitcad#5828, CNC › 2D Milling after 2D Chamfer, the model's
`v_carve`) carves closed outlines (lettering, logos, sketch regions,
planar faces) with an engraving cutter or a chamfer mill: the tip runs
along the outlines' centre line, at each point as deep as they are wide
there, so that the cone cuts every wall at the top and rises smoothly into
sharp tips. 2D Chamfer stays the operation for breaking edges (Contour's
On the Line follows a single line); V-Carve is for areas.

**The centre line** (`core/cam/src/ops/vcarve.rs`). Each area (an outer
outline with its holes and islands, even-odd) gets its own exact segment
Voronoi diagram from boostvoronoi
(Boost.Polygon's voronoi, BSL-1.0): lines are kept whole, arcs become
even chords within a quarter of the Tolerance, the coordinates go on a
1 µm integer grid round the area's middle, and everything after is double
precision. An area is at most 2000000 mm (2 km) across in X and in Y, the
most the grid takes; a larger one is refused with that length
(mitcad#6504). An area whose outlines cross or
overlap after rounding is refused in words (the diagram needs segments
that meet only at their ends); beside other areas it is left out with a
note and the others are carved (mitcad#5917). Overlapping areas are
carved one by one, each within its own outlines. The diagram's edges inside the area are kept
with the radius of the largest circle inscribed at each of their points
(parabolic edges sampled within the same chord error, straight ones from
a point site divided so that the radius stays within it). An edge whose
two nearest walls are seen at less than `180° − Sharp Corner Angle` is a
spoke into a flat corner or between an arc's chords and is pruned (160°
by default: a 150-degree corner is followed, at 120° it is not); an area
left without edges, a round dot, is one plunge at its deepest point.

**The depth.** For the inscribed radius *r*, the tip's diameter *t* and
the included angle *α* the tip goes `(r − t/2) / tan(α/2)` below Start
Depth, the cone of `core/cam/src/stock.rs` `Cutter::of`, never beyond the
cone's height, the flutes or the Flat Depth (no extrapolation past the
cone). A 2 mm stroke takes a pointed 90-degree bit 1 mm deep, a 0.2 mm
tip 0.9 mm; where a stroke is narrower than the tip nothing is cut there,
and the operation's notes say so. The notes also tell of a V-Carve that
goes through the stock (wide strokes in a thin plate), and the check before
Post Process asks about it: a Flat Depth ends it over the stock's bottom.

**Trails and fitting.** The edges are joined into trails from the free
end nearest where the last one ended, on along the straightest unused
edge at each branch, so that the bit lifts as seldom as the branches
allow; areas go nearest first, or in the order picked with Preserve
Order. Between trails of an area the bit lifts to the retract height (the
area's own stock), between areas to the clearance height. Each trail is
fitted to fewer lines: a point is dropped only where the line between the
kept ones stays within the Tolerance of the exact path in XY, is never
deeper than it and at most the Tolerance shallower (the ramps simplified
only upward), and its cone, widened by how far it strays, stays within
half the Tolerance of the inscribed radius. Every fitted move is then
checked against the original outlines (arcs exact) at steps of the
Tolerance along it: inside the area, and the cone's radius at the top
within the distance to the nearest wall plus the Tolerance; where it is
not, the move is held up just enough there, and the notes say the path
was lifted. The engine's `VCarveStats` give the moves of the exact path
and of the fitted one and the largest distance in XY between them (the
tests measure them; no reduction is promised).

**Flat Depth** (VC2). Where the outlines are wider than the cone at the
Flat Depth *d* (or where the cone or the flutes end), the floor is cut
flat there by offset rings of the V-bit itself: the wall's at
`d tan(α/2) + t/2` inside the outlines, then inwards by the **Flat
Stepover** (40 % of the width at *d* unless given; with a flat tip at
most its width, so that the floor is flat), the innermost first. With a
flat tip a ring halfway between two is added where an inner ring's convex
corner would leave floor beyond the tip's reach on its bisector (a ridge
more than a tenth of the Tolerance high; mitcad#5844), and inside the
innermost ring when the floor there is beyond the tip's reach from it. A
pointed
tip leaves ridges between the rings; their height,
`(stepover − t) / (2 tan(α/2))`, is in the notes when it is more than the
Tolerance, with the advice to clear the floor with an end mill (a V-Carve
Clearance) or use a flat tip.

**Clearance tools** (VC4, mitcad#5834). Each end mill that clears the
floor is an operation of its own, a **V-Carve Clearance**
(`v_carve_clearance`, its `v_carve` the V-Carve's id), before the V-Carve
in the setup, largest first, with its own tool, feeds, tool change and
simulation (`core/cam/src/ops/vcarve.rs` `vcarve_clearance`). Its areas,
Start Depth and Flat Depth are the V-Carve's; its walls are the floor's
edge, the V-bit's width at the Flat Depth `d tan(α/2) + t/2` inside the
outlines, plus its own Stock to Leave as the radial **Allowance**. The
first pockets each floor wide enough for it (`pocket`); each later one
cuts only what the ones before it left, on the setup's stock as they cut
it in the stock simulation (`rest_from_stock`, as Rest Machining from
earlier operations); a floor too narrow for a tool is left to the later
tools and the V-bit, and a tool too large for every floor is refused in
words. The V-Carve then knows them (`cleared_by`: each one's radius and
Allowance): its rings are cut whole from the wall's ring to the least
Allowance, at most a Flat Stepover apart (so that the band the end mills
left is cut as the floor would be), and on inwards only where the end
mills left floor within the V-bit's reach (the stretches of each ring
outside what each reached, its centre kept the wall's width, its
Allowance and its radius inside the outlines, less the flat tip's radius,
or a Flat Stepover for a pointed V-bit, so that no sliver stays on a
corner's bisector between the rings' last corner and the end mill's arc;
each stretch run on a Flat Stepover into the cleared floor at both ends):
the corners and the parts too narrow for them. The ridges note
is not given then. Maximum Stepdown passes keep the same rule at their
depth. A V-Carve with a Flat Depth, a pointed V-bit and no clearance yet
is offered the largest flat end mill of the machine not wider than the
V-bit (`cam_operation_auto`'s `vcarve_clearance_tool`). Tests compare the
walls (the cone's, as deep as the outline is near) and the floors (flat
at the Flat Depth, nothing deeper, nothing outside, no rapid through the
stock) in the stock simulation with no, one and two clearance tools, a
channel only the smaller one fits and an Allowance
(`core/cam/src/ops/vcarve_5834_tests.rs`), and run the program of two
clearance tools and the V-bit through LinuxCNC's `rs274`
(`core/cam/tests/sim/linuxcnc_vcarve_sim.rs`).

**Corner Sharpen** (VC5, `corner_sharpen`). With clearance tools the
floor's corners are where their round ends could not reach. Corner
Sharpen finds each corner of the floor's edge (the wall's ring at the
Flat Depth) whose round tools left more than the Allowance band, and runs
the V-bit along the corner's bisector from where they cleared into the
floor's corner at the Flat Depth, then on outwards, rising as deep as the
outlines are wide, up into the outlines' corner; it is trimmed, fitted
and checked as every centre line (also into corners the Sharp Corner
Angle leaves out of the centre line). Without clearance tools the rings
already make the floor's corners sharp, and it changes nothing.

**Arcs in the fitted path** (mitcad#5834). After the lines, runs of the
kept points are joined into XY arcs, Z even along each (a helix where it
rises), through the point halfway along, at most half a turn: every point
between within the Tolerance of the arc in XY (the arc's bow between
points counted), the arc never deeper than the exact path by more than
the exact path's own error (the outlines' arcs as chords within a quarter
of the Tolerance and the diagram's 1 µm grid) and at most the Tolerance
shallower, and its cone within half the Tolerance of the inscribed
radius; the check against the original outlines then samples the arcs
along their length, and a span it lifts becomes lines. `VCarveStats`
give the moves of the exact path (`raw_moves`), of the lines-only fit
(`line_moves`) and of the fitted path (`moves`, `arcs` of them): a ring
of 96-sided polygons is a few arcs instead of 96 lines.

**Maximum Stepdown** (VC3, the depths' `step_down`, one pass when empty).
The passes are [`Depths::levels`] from Start Depth down: each pass cuts
only the spans of the trails deeper than the pass before, held up at its
level, and the floor's rings at its own depth; the last pass is the full
path.

**Text.** A whole sketch text picked in Geometry is the region of all its
letters (`r{t<n>}`, mitcad#4339): editing its words, font or height
changes what is carved without picking again, also after a save and
reopen. A glyph's own profile picks that letter alone.

**Whole sketches, typed text and letters** (mitcad#5836,
`core/model-cam/src/document/cam/typed_text.rs`). A sketch picked in the
Browser is every closed area of it (`{"kind": "sketch"}`): its outline
set, holes and islands even-odd, as the sketch is at each evaluation, so
that curves and texts drawn or edited later are carved without picking
again; a sketch whose closed curves cross is refused in words. A DXF
layer is picked this way: Insert DXF keeps no layer on a sketch's curves,
but its One sketch per layer puts each layer in a sketch of its own. The
panel's typed text (Text, Font, Text Height, Text Angle, Alignment,
Vertical Alignment, Place At; Font is Edit Text's font chooser, and a font
file's letters are kept with the text, mitcad#6177) keeps a text with the
operation
(`{"kind": "text"}`), laid out as a sketch text is (the same layout, the
design's fonts) at a point, at the middle of a planar face, or along one
straight or round edge or sketch curve (read left to right: along a line
from its left end, over the top of an arc from its other end so that the
letters stand upright, under the bottom as drawn). **Edit as Sketch**
(`cam_operation_text_to_sketch`) makes the saved typed text a sketch of
its own on the work plane at the text's height (a text along an edge along
a fixed construction copy of it) and opens it; the V-Carve then carves
that sketch's whole text, the same cuts, and one Undo takes it back. The
letters of a whole sketch text and of a typed text are carved in the
text's order, left to right, and a letter whose strokes are narrower than
the V-bit's flat tip is named in the notes with the text's height; the
way into a corner or a sharp tip, which no flat tip reaches, is no narrow
stroke.

**Tools.** The panel offers engraving cutters and chamfer mills (an
engraving cutter first); a countersink is refused. The tool's angle,
diameter, tip diameter, flute length (cutting length), stick-out (the
deepest cut it allows, as `check_cutter`) and flutes come from the tool
library. The speeds and feeds calculator works a V-Carve out as a slot as
wide as the mean of the tip's width and the widest it cuts.

**In the CNC panel** (mitcad#5844, app/COMMANDS.md "V-Carve Clearance in
the CNC panel"): the V-Carve panel's Clearance Tools tick the machine's
flat end mills (largest first) and its Finish adds, keeps or deletes the
V-Carve Clearances before the V-Carve to match, in one undo step; the
note about the ridges under Flat Depth offers `vcarve_clearance_tool`;
a V-Carve Clearance opens in its own panel (`make.cam_v_carve_clearance`).

**Not yet** (follow-ups of mitcad#5828 and mitcad#5834): the sketch repair commands for imported outlines (Join
Open Ends, Close with a Line, Remove Duplicates, Merge Regions, Fit to
Lines and Arcs, Check Sketch, Clean Up; mitcad#5835).

## Inlay

Inlay (mitcad#8015, CNC › 2D Milling after V-Carve, the model's `inlay`)
cuts the two halves of an inlay from the same picked areas: the **Pocket**
in the base, and the **Piece** that is turned over into it, glued and sawn
or planed off level. Each half is an operation in a setup of its own, with
the same areas, Pocket Depth, Bottom Gap and V-bit.

**The lengths.** *P* is the Pocket Depth (needed), *B* the Bottom Gap
(0.5 mm unless given), *A* the Surface Gap (2 mm) and the Border Width
10 mm.

| | Pocket | Piece |
|---|---|---|
| Areas | the outlines | everything round the mirrored outlines, within the border |
| Start Depth | 0 | *S = P − B* |
| Flat Depth, from there | *P* | *A* |
| Whole depth | *P* | *C = S + A* |

The piece is exactly as large as the outlines at Start Depth. Turned over,
its walls meet the pocket's at the base's surface, its face stands *B*
over the pocket's floor (the room for the glue), and its cleared floor *A*
over the base (the room for the saw). The outlines are never offset: a
constant offset would lose strokes narrower than it, where the V-bit leaves
a lower ridge that still fits.

**Which way it is turned.** The piece's outlines are mirrored left to right
(X, in the setup's plane) about the middle of the bounds of all the areas
together, so a text keeps its order. Turn the piece over about its vertical
(Y) middle line, as a page of a book, and it reads as the pocket does.

**The border** is those bounds widened by the Border Width on every side.
Only the material within it is cleared, with sloping walls that reach up to
`S tan(α/2)` farther out at the surface. Material beyond it stands as high
as the piece's face: cut the blank to the border, or make the border wide
enough for the whole blank, before the halves are put together.

**The path** is a V-Carve's (above) with four differences
(`core/cam/src/ops/inlay.rs`, `InlayFit`; `vcarve.rs`):

- The material above Start Depth is solid. The trails, the floor's rings,
  the first clearance tool's pocket and the later ones' rest cuts step down
  from the surface, each at its own tool's Maximum Stepdown. The V-bit's is
  needed for a piece ("An inlay piece is cut from solid material: set its
  Maximum Stepdown.").
- A V-bit whose cone or flutes are shorter than the whole depth (*P* or
  *C*) is refused with both lengths. An ordinary V-Carve cuts less deep
  then; a half cut less deep does not fit the other.
- With a flat tip the pocket's strokes end higher by what the tip leaves,
  so the piece's ridges are lowered as much along the outlines' own centre
  line, and corners narrower than the tip are cut at Start Depth. Gaps
  between outlines narrower than the tip are refused.
- The Flat Stepover keeps a pointed tip's ridges below half the gap over
  that floor, and the Sharp Corner Angle is 170° unless given, as both
  halves have to meet in flat corners too.

Outlines that cross, overlap or share an edge are refused for both halves
alike, areas at different heights for a piece without a Top. A refused half
gives no program, also not its clearance tools' alone.

**Clearance Tools** are V-Carve Clearances as a V-Carve's. The stock
simulation and the check of the cut (`cam_v_carve_meant`) take the same
areas and depths as the path (`cam_carve_shape`).

**Straight walls** (**Walls**) are cut by a flat end mill in place of the
V-bit (`inlay_straight`). The outlines' corners, outside and inside ones,
are rounded to the tool's radius in both halves alike, and the piece is
smaller than the pocket by the **Side Clearance** on each side (0.1 mm).
Use the same end mill diameter for both halves: another radius rounds the
corners differently, and they no longer fit. Strokes and gaps narrower than
the end mill are left out of both halves, with a note. *P*, *B* and *A* are
as above, the Maximum Stepdown is the calculator's when empty, and clearance
tools leave the walls to the operation's own tool.

**Not yet**: one command for both halves at once (each is added in its own
setup, with the areas picked and the lengths typed again).

## Texture

Texture (GitHub #2036, CNC › 2D Milling after V-Carve and Inlay, the model's
`texture`) scoops an area into many short strokes of a ball end mill or a
V-bit, their depths and lengths drawn from a **Seed**. The path is made in
`core/cam/src/ops/texture.rs`, what it is made from in
`core/model-cam/src/document/cam/texture.rs`, and the panel's rows in
`app/cam/CamTexturePanel`.

**A stroke** of the length *L* and the depth *d* is an arc in the upright
plane along it, with the radius *ρ = (L²/4 + d²) / 2d*: *u* from its middle
the tip is *d − (ρ − √(ρ² − u²))* below the surface. *L* is the tip's way
from surface to surface. A ball of the radius *r* cuts *2 √(d (2r − d))*
wide and a little longer than *L* at both ends; a V-bit of the angle *α*
with a flat tip *t* cuts *t + 2d tan(α/2)* wide. For a 6 mm ball:

| *L* × *d* | Width of the cut | Length of the cut |
|---|---|---|
| 10 × 0.5 mm | 3.32 mm | 10.58 mm |
| 10 × 1.5 mm | 5.20 mm | 11.66 mm |
| 20 × 1 mm | 4.47 mm | 20.59 mm |
| 30 × 1.5 mm | 5.20 mm | 30.59 mm |

The arc is written as lines, each within 0.01 mm of it. A line that goes
down is slowed so that the tool sinks no faster than the Plunge Feedrate.

**Rows** run at the **Angle**, the **Stepover** apart (40 % of the diameter
when empty, 2.4 mm for a 6 mm ball), every other one the other way round.
Outlines and islands split a row. Each stretch starts at a random place of
its first stroke, so the rows are staggered. A stroke runs over the one
before it by a share of the shorter of the two: at most the **Max Overlap**
*O*, at least *O (1 − V/100)* with the **Variation** *V*. Equal limits with
the Variation 0 give strokes all alike and evenly spaced.

**Repeatable.** The same operation gives the same moves on every platform.

- The numbers come from SplitMix64 (64-bit integers), a stream of its own
  for each row of each area and for each picked curve. A stroke takes three
  in this order: length, depth, overlap. A row's strokes are drawn before
  any is left out, so what is left out moves no other stroke of the row.
- The layout uses only additions, multiplications, divisions, square roots
  and a sine series of its own: never the platform's sine.
- Outlines are rounded to 0.000001 mm before, the moves after.
- Changing the generator, the order it is asked in or this arithmetic
  changes saved textures. `texture_tests.rs` pins the first numbers.

**The edge of the cut**, not of the tool, stays inside the area by the
**Boundary Offset**, at the strokes' ends too. A stroke that does not fit is
made smaller, its length and depth by one factor, so its angle of entry
stays; what is left on either side of it may take a smaller one. Under a
tenth of its size it is left out. The ranges hold for whole strokes, the
smaller ones are below them.

**All along a stroke** the edges, walls and fixtures are kept off, not only
at places of it, so a pin thinner than the tool is seen under a stroke of any
length (`Maker::clear`). The stroke is taken in pieces of at most two
diameters (half a radius, at most 2 mm, on a surface). An outline must be as
far from the whole piece as its deepest place needs. For walls the tool stands
in the piece's middle at its lowest height, grown by *√(r² + h²) − r* for a
piece *2h* long, which covers all that it sweeps. A piece that is not clear is
halved, down to half the tolerance (0.005 mm); one that is not clear then
bars the stroke. With Follow Surface the height and slope between the places
asked are taken from those places.

**The areas** are level faces, sketch profiles, closed edges and sketch
curves, sketch texts and whole sketches, islands left out; with nothing
picked the stock's outline. Open chains and outlines that cross or overlap
are left out with a note.

**What stands higher** than the Top, a body's wall, a boss or a fixture, is
kept clear of by the whole tool with its shank and holder. With the Top
under the stock's top and no bodies in the setup, the stock is taken to
stand all round the picked areas, and a note says so.

**Between strokes** the tool goes at the Feed Height, else at the Retract
Height, when the way is shown to be clear of the stock, the bodies and the
fixtures at every copy of the toolpath patterns (as a drilling's low moves,
`HopCheck`), else at the Clearance Height. When something stands in the way
there too, Generate refuses with the place.

**Picked Curves** (**Strokes**) makes each picked curve one stroke: down
along the first half of a scoop, on at its depth, and up along the other
half, for flutes. A curve shorter than the scoop is a smaller scoop, a
closed one is cut to its depth all round. The curves are cut nearest first.
Boundary Offset, Stepover, Angle, Max Overlap and Variation do not apply.
A curve that a wall bars is refused with the place, never cut in part.

**Follow Surface** takes each stroke's depth off the height the tool rests
at on the bodies there (`Surface::drop_cutter`), curved ones too; the Top is
not used. Rows leave out strokes off the bodies and on slopes over 45°
(less for a wide V-bit); a picked curve there is refused.

**Skip Strokes in Air** leaves out the strokes under which the setup's
earlier operations left nothing to cut, by the simulated stock. The others
stay where they are. Without it a note says when the Top, or with Follow
Surface the bodies' surface under a stroke, is under the stock's top, as the
tool then goes down through what stands over it.

**One pass.** The Max Cut Depth must not exceed the Step Down (typed, or the
calculator's for a slot), the flutes, or half the Min Cut Length. A stroke
through the stock's bottom is refused, and more than 100000 strokes or
2000000 moves. So are flat, bull nose and tapered mills, countersinks and a
setup on a lathe.

**Simulate** takes a cut into the part as meant only down to the Max Cut
Depth and only inside the areas or beside the curves
(`GougeCheck::within`): a cut as deep across an island is a gouge.

**Its size.** 300 × 300 mm at the defaults with a 6 mm ball (0.01 mm): 123
rows, 2776 strokes, 37845 moves (32292 lines and 5553 rapids), 58.0 m of
cutting and 16.9 m between the strokes.

Tests: `core/cam/src/ops/texture_tests.rs`,
`core/model-tests/cam/src/texture_2036_tests.rs`,
`tools/ui-cam-texture-test.sh`.

## Picked sketch curves that do not make areas (mitcad#5835)

A Pocket, an Adaptive Clearing and a Contour beside its curves (`inputs`
of kind `curves`) read the picked curves' closed outlines one by one
(`Outlines` in `core/model-cam/src/document/cam.rs`). An outline that crosses
itself, and outlines that cross each other, are left out together with
every outline nested in or round them (a counter cannot be told from an
island once its outline is in doubt); each kind is named once in the
operation's notes, in words, with the sketch repair that mends it (Merge
Regions, Check Sketch). The other outlines are cut as before. An open chain
beside closed outlines, without Stock Contours, is left out with a note
offering Join Open Ends; alone it still asks for Stock Contours. With no
valid outline left the operation fails with the first reason. Picks of
regions and faces are not affected.

**V-Carve's picked sketch curves** (mitcad#5917). A V-Carve takes sketch
curves too, and treats them the same way with one difference: outlines
that cross each other but not themselves (a font's overlapping strokes,
the overlap Check Sketch's V-Carve Overlaps tolerates) are carved, each
within its own outline, when their nesting is clear: an even number of
outlines round them, and every outline inside them inside one of them
only. Otherwise (a counter inside two overlapping strokes could be a
hole or an area) the overlapping set is left out together with the
outlines nested with it, with a note offering Merge Regions, so that an
invalid counter cannot become a cut. An outline crossing itself is left
out with the outlines nested with it (Merge Regions, Check Sketch); an
open chain is left out with a note offering Join Open Ends. The closed
outlines left are nested even-odd, a letter's counter a hole in it, and
carved. The engine itself leaves out an area whose outlines still cross
after rounding when there are others to carve.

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

## Trace

**Trace** (an operation among the 2D milling ones, CNC › 2D Milling after
Contour; engine `core/cam/src/ops/trace.rs`, model
`core/model-cam/src/document/cam/trace.rs`, the panel's own rows
`app/cam/CamTracePanel.cpp`) runs the tool along lines, open or closed:
engraved lines, single-line text, narrow slots as wide as the tool. A
Contour cuts round outlines, a V-Carve carves areas; a Trace follows what is
drawn.

- **The lines** are sketch curves, model edges, the outlines of faces and
  profiles, a whole sketch (all its curves that are not construction, open
  ones too, and its texts), whole sketch texts, and a text typed in the
  operation (as a V-Carve's). Each lies at its own height; a line that is
  not level is refused in words.
- **Sideways Compensation.** Off: the tool's center on the line. Left or
  Right: beside it by the tool's radius, seen the way the line is drawn
  (Left cuts climb with a right-hand cutter), with a flat or bull nose end
  mill only. Another cutter has no one radius to stand off by. Beside a
  line a cut into the part is asked about before Post Process, as a
  Contour's is: on the wrong side of an outline it would spoil the part.
- **How deep.** The tip goes to **Bottom**, one depth for every line; else
  below each line's own height by the **Line Width** or the **Axial
  Offset** (below the line when less than 0). With a V-bit of the included
  angle *α* and the tip's width *t*, a Line Width *w* takes the tip
  `(w − t) / 2 / tan(α/2)` down; a width the tip or the cutter's diameter
  does not allow is refused, and so is a Line Width beside a Bottom. With
  nothing given, a line on the stock's or the part's top and every text is
  cut 0.2 mm deep, by a V-bit as deep as a 0.3 mm wide line needs (0.1 mm
  more than its flat tip when that is wider); any other line is cut with
  the tip on it, as a line drawn at the bottom of a slot is meant.
- **The passes.** **Step Down** divides the depth from Top (left out, the
  tool's diameter, or its flutes when they are shorter). An open line is cut back and
  forth, the tool feeding down at its ends; with **Both Ways** off, or
  beside the line, every pass runs the same way with a lift between them: to
  the clearance height, or beside the line to the retract height where that
  is over all the stock, as a Contour beside an open outline.
  **Repeat Passes** cuts each line up to 20 times more at its full depth.
  **Order by Depth** cuts every line at one depth before the next.
  **Preserve Order** keeps the order of the picks, a text's letters as they
  read; off, the nearest line is next, an open one from its nearer end.
  **Pass Extension** runs on past both ends of an open line.
- **Fade In and Fade Out** slope an open line's ends for flutes and tapered
  engraving: over the length *L* the tip goes from Top down to the full depth
  *d* (Top less the line's bottom), and up again at the other end. Fade In is
  at the start the line is drawn from and Fade Out at its end, whichever way
  and in whatever order it is cut; 0 or empty is none. *L* is measured along
  the tool's way, from its end after Pass Extension and beside the line.
  **Fade Shape** Linear is `d · s / L` deep at *s* from the end; Smooth is an
  arc of the radius `ρ = (L² + d²) / (2d)`, level at the full depth:
  `d − ρ + √(ρ² − (L − s)²)`, cut in lines within 0.01 mm of it and of a
  fiftieth of the depth. A Smooth fade shorter than the line is deep is
  refused, as its arc would start below Top.
  - Fades longer than the line together are made shorter by one factor and
    meet at the full depth, which a note tells with their lengths. Closed
    lines have no ends: they are cut at their full depth, with a note.
  - Every pass runs at the deeper of its own level and the profile
    (`core/cam/src/ops/trace/fade.rs`), from where the profile leaves the
    depth before to where it comes back to it, so that no pass takes more than
    the Step Down and none cuts air. Repeat Passes run along the whole
    profile.
  - A faded start is its own way in: the tool feeds down to the profile and
    follows it. An unfaded one keeps its plunge or ramp, the ramp only as far
    as the other end's fade leaves it room; with none it goes straight down,
    which a note tells. On every way down the feed is held so that the tool
    goes down no faster than the Plunge Feedrate.
  - Simulate's check for cuts into the part takes a faded Trace's cut as meant
    only as deep as the tool goes at that place (`GougeCheck::floors`), not as
    deep as the line's middle, and as wide as it goes there and the tolerance
    that the grid's arcs are cut with (`Grid::chord_tolerance`).
- **Down into the material** by a plunge at the plunge feed or a ramp along
  the line at its Ramp Angle; a helix is refused, for it would cut wider
  than the line.
- **Between lines** the tool travels at the clearance height. Only from
  letter to letter of one text does it hop lower, at the retract height, and
  there only where the fixtures leave room for the tool and its holder (a
  drilling's check between holes, `HopCheck`).
- **Single-line fonts.** Words typed in the panel start in the bundled
  Relief SingleLine CAD. A TrueType file can hold closed outlines only, so a
  single-line font draws each stroke out and back along itself, or leaves
  it open and the model closes it so (`core/sketch/src/fonts.rs`).
  `single_strokes` finds such an outline (every piece has its way back
  within 0.2 % of the letters' height), keeps each stroke once and joins
  them at a branch along the straightest pair: a T is its bar and its stem.
  A text of an outline font is cut round both sides of its strokes, and a
  note says so.
- **Notes**, never a refusal, tell of letters whose lines run together
  (wider than a sixth of the letters' height), of lines at or over Top,
  which are not cut, of a cut deeper than the flutes, and, without a typed
  Bottom, of one through the stock in a setup with no part to check the cut
  against (lines drawn at the stock's foot).
- **Refused:** drills, taps and lathe tools, a lathe setup, stock to leave
  and a stepover, tabs and leads.

Tests: `core/cam/src/ops/trace_tests.rs`,
`core/cam/src/ops/trace/fade_tests.rs`,
`core/model-tests/cam/src/trace_tests.rs`, `cli.cam_trace`
(`tools/cli/tests/cam_trace.json`, on the geometry kernel),
`tools/ui-cam-trace-test.sh`.

## Deburr

**Deburr** (an operation of its own among the 3D milling ones; engine
`core/cam/src/ops/deburr.rs` with `deburr/edges.rs` and `deburr/trimmed.rs`,
model `core/model-cam/src/document/cam/deburr.rs`, the panel's own rows
`app/cam/CamDeburrPanel.cpp`) breaks the sharp edges of the bodies with a
chamfer mill or a ball end mill, without picks: all it reaches from above.
A lollipop or a dovetail mill does the same from below.
In a setup without Bodies whose stock is the design's only body, that body
is the part (a finished part as its own stock); a 3D operation says there
that the part is to be picked in Bodies.

- **The edges** are found on the bodies' mesh: where two faces turn outward
  by at least the **Minimum Edge Angle** (40 degrees; the bend at the top of
  a shallow ramp is none). Picked edges are the only ones broken, or with
  **Break All but These** the only ones left. **Edges to Break** keeps to a
  kind of them: **Outside Edges Only** leaves every rim the tool would run
  inside of, **Hole Edges Only** takes the rims of round holes and nothing
  else. **Exclude Circular Holes** leaves round rims by diameter. A round
  rim is a loop of sharp edges that is a circle seen from above with nothing
  inside, level or not: a hole that comes out on a slope or across a round
  bar has one too.
- **Which a tool can break.** A cone of half angle *a* that runs along an
  edge leaves the plane through the edge's direction that rises by *a* seen
  across it. It breaks the edge when that plane lies between the two faces,
  at least 5 degrees off each. On a level square edge it is the tool's own
  chamfer. Up a ramp the plane turns with the slope; where it no longer
  lies between the faces the edge is left, and the note names the tool angle
  that would do.
- **A ball** touches a plane of any angle, so it breaks an edge of any two
  faces that let it in from above. The break lies as a 90 degree cone's
  would, square to the edge, where that is within 25 degrees of the middle
  between the faces; else in the middle, in steps of 5 degrees so that edges
  that turn little by little stay one cut. The ball lies on both sides of
  the break, which is as wide as asked and hollow between them: by its width
  across squared over eight radii (0.02 mm for 0.5 mm with a 6 mm ball). A
  break wider across than the ball's radius is refused. It has no Tip
  Offset.
- **The Break Width** is seen from above, across the edge, and the same on a
  level edge and up a ramp: a 2D Chamfer's Chamfer Width. The tip runs
  **Tip Offset** below the break.
- **Joined edges in one cut.** Level, up, level again: the tool follows the
  whole chain. Where edges meet, at a ramp's foot or an inside corner, one
  height would cut into the next edge's face. So the breaks are taken off a
  copy of the mesh first, each by the wedge its plane cuts, and the cone is
  dropped onto that copy along the chain (the drop-cutter of the 3D
  finishing, with the cone). It never cuts deeper than the
  breaks asked for, on this edge or any other. Where the copy holds it up
  by more than nine tenths of the break the piece is left out, and told;
  by more than half of it, over more than 1 mm, it is broken and told as
  narrower than asked.
- **Fixtures and the holder.** The same check runs against the setup's
  fixtures, **Fixture Clearance** (1 mm) farther out, and with the holder's
  cylinders over the tool's stick-out, or the spindle nose without one. A
  shank wider than the cutter is kept off the part too, 0.2 mm, and off the
  fixtures as the cutter is. The
  chain is split round what is in the way. In a pattern the fixtures are
  kept clear of at every copy. With bodies picked, the setup's others are in
  the way as the picked ones are, and their edges are left.
- **Stock over the edges.** The tool is fed for a thin break. The stock as
  the setup's operations before this one leave it (a pattern's own, in a
  pattern) is looked at along the path: a note says over how much of it
  stock stands higher than the break is deep, more than 0.3 mm beside the
  part or on top of it. The Deburr is out of date when one of them changes.
- **In and out** from the side the edge falls away to, 1 mm clear of it, at
  the plunge feed down and the cutting feed in. Travel is at the clearance
  height. **Number of Passes** widens the break step by step.
- **Told, not refused:** what is left, by reason, with its length
  (`cam_generate`'s `notes`). Edges round the underside are not named: turn
  the part over.
- **From below** (`deburr/below.rs`, `core/model-cam/src/document/cam/deburr/below.rs`):
  a lollipop or a dovetail mill breaks the edges underneath. Turned upside
  down, the upper half of a lollipop's ball is a ball end mill and a
  dovetail's side a chamfer mill's cone, so the part is turned over and all
  of the above finds the edges and the cuts. The neck, the shank and the
  holder go up through the part, each checked as wide as it is; the head is
  checked against the fixtures under it.
  - *The way in* is down at the plunge feed where the head has room from the
    top to under the edge, 0.2 mm all round: a hole's middle, or beside the
    part. A round hole's rim is cut in arcs: out on a half circle, once round
    and 1 mm more, back on a half circle, up the middle. Both half circles
    are looked at. The feed is the rim's, as Thread Milling's.
  - *The stock.* Nothing is assumed cut. An edge with stock under it before
    anything is cut is left: nothing cuts that from above. Each way (`Way`,
    from the clearance height to the clearance height) is run on the stock as
    the setup's earlier operations leave it, and one that would lower it
    anywhere is left out. The head is held against that stock too, wherever
    it passes with nothing of the part over it (`stock/under.rs`): 3 mm left
    on a window's wall is not met by a thin neck, but by the ball under it. A
    wall's last 0.15 mm count as the part. A finished part picked as the
    Stock is open.
  - *The neck* comes from the tool (a shank narrower than the head is one);
    without either the tool is refused. One too short is told with the
    length it needs.
  - *Seen from above.* The stock is a height map, which cannot hold a cut from
    below: at a feed, a node the head stays under all along is left as it
    is, but for the neck and the shank; at a rapid the head counts whole
    (`stock.rs`, `Cutter::undercut`). So Simulate shows the tool and not the
    break, and the gouge check allows for none.
  - The notes say how far the tip goes below the part, and warn when that is
    into the machine's table where its place is known. Simulate lists it as a
    problem of kind `table`, and Post Process holds the program for it: looked
    at anew each time (`table::dives`), as the table is moved without putting
    the operation out of date.

Tests: `core/cam/src/ops/deburr/tests.rs`, `below_tests.rs` beside it,
`core/model-tests/cam/src/deburr_tests.rs`, `deburr_below_tests.rs` beside
it, `cli.cam_deburr`, `cli.cam_deburr_below`
(`tools/cli/tests/cam_deburr.json`, on the geometry kernel),
`tools/ui-cam-deburr-test.sh`.

## Helical Bore

**Helical Bore** (mitcad#6014, an operation of its own among the 2D
milling ones; engine `core/cam/src/ops/helical_bore.rs`, model
`core/model-cam/src/document/cam/bore.rs`) mills round holes and round
pockets to size with a flat or bull nose end mill.

- **The path.** In each hole the tool feeds down over the start of a
  helix to the top, goes round and round down to the bottom, once round
  level there (which takes off the slope the last turn left), leaves the
  wall in a half circle to the hole's middle and lifts. Nothing goes
  straight down in the material. Every turn goes down the same depth, at
  most the **Pitch** and at most the **Ramping Angle** (3 degrees when
  neither is given), and no faster than the plunge feed. The pitch must
  fit the flutes, the hole's depth the tool's stick-out.
- **A wide hole's core.** One helix of radius *r* clears the middle while
  *r* is less than half the width *f* the tool's end cuts flat. The first
  helix has at most 0.45 *f*, each next one is at most the **Stepover**
  (0.4 *f* by default) wider, and each goes from the top to the bottom
  with its level turn: no post is left in a blind hole.
- **The finishing pass** (on or off) is one more helix at the wall after
  the roughing, at its own feed. The roughing leaves its stock: 0.1 mm by
  default, at most a quarter of the room beside the tool, so that a hole
  1.05 times the tool still has a roughing. Radial and axial Stock to
  Leave stay after it.
- **The holes** come from walls, round edges and sketch circles, each as
  wide as its pick, and by the Hole Selection of Drill (Same Diameter,
  Diameter Range, Same Thread). Unlike a Drill, one operation takes holes
  of several sizes and depths: with Bottom empty each goes to its own
  bottom (a blind hole's floor, the stock's bottom for a through hole). A
  sketch circle needs Bottom. The holes are cut the nearest next, the tool
  crossing between them at the clearance height.
- **What the bodies say.** Straight down in each hole, in its middle and
  just inside its wall, the setup's bodies are looked at: material over
  the hole's floor (a covered hole, a boss in the circle) is refused in
  words with its place.
- **Refused:** a tool as wide as a hole or wider, a pitch longer than the
  flutes, a stock that takes all the room beside the tool, a lathe setup.
- **The programs** have the helix as arcs with Z, one line a turn, on
  every milling post; as short lines with the post's Arcs off.

Tests: `core/cam/src/ops/helical_bore_tests.rs` (simulated against the
part: nothing left and no gouge), `core/model-tests/cam/src/helical_bore_6014_tests.rs`,
`cli.cam_helical_bore` (`tools/cli/tests/cam_helical_bore.json`, on the
geometry kernel).

## Thread Milling

**Thread Milling** (an operation of its own among the 2D milling ones;
engine `core/cam/src/ops/thread_mill.rs`, model
`core/model-cam/src/document/cam/thread_mill.rs`) cuts a thread in a drilled
hole or on a round boss with a thread mill going round on the thread's own
helix.

- **The thread** is the picks' own when the design has one on them: a Hole
  feature's or a Thread feature's, in a hole or on a boss, modelled or
  cosmetic, of this design or of the one a linked or library part comes from:
  its size, hand, start and depth. Of a modelled one a crest or a groove can
  be picked. Or it is chosen from the thread table
  (every straight standard: metric, inch, Whitworth and G pipe, trapezoidal
  with its starts), or typed as a diameter and a pitch. All holes of one
  operation have one thread; different ones are refused by name.
- **Its depth is Turn Threading's.** `ThreadCut`, `auto_depth` and
  `effective_tip` of `core/model-cam/src/cam/threading.rs` are called, so a
  thread milled and one turned come out alike: from the crest (the minor
  diameter inside, the major outside), the form's depth for a full-profile
  cutter, corrected for the tip radius of a partial-profile one. The tip
  radius is the thread mill's (**Tip Radius**) or the operation's (**Insert
  Tip Radius**). M10x1.5 inside with a 0.05 mm tip goes 0.924 mm deep.
- **Which way it winds.** Climb milling round a hole is counter-clockwise
  with a right-hand cutter; a right-hand thread is then cut from the bottom
  up. A left-hand thread, conventional milling, a boss and a left-hand
  cutter each turn it round. The spindle turns the cutter's way.
- **The passes** go round on the same helix, each deeper. Their number by
  default is the depth over a share of the mill's diameter: 0.08 for
  aluminium and other soft stock, 0.04 for steel (also when the setup has
  no material) and gray cast iron, 0.035 for stainless and titanium. Equal or decreasing in depth, with
  **Spring Passes** at the end. The **Allowance** stays on the depth; below
  zero it cuts a looser thread.
- **Rows of teeth.** A thread mill with a Pitch has rows of teeth that far
  apart over its flute length. It cuts as many threads as it has rows in
  one turn and goes on by them; without a Pitch it has one row and goes
  round along the whole thread, any pitch. A mill of another pitch is
  refused.
- **In and out.** In a hole the tool goes down the middle, where the drill
  was, and reaches the wall in a half circle whose height follows the
  helix, so no mark is left at the start. Beside a boss it comes down at
  least 1 mm clear of it and rolls on in a half circle. The feed is the
  cutting edge's: in a hole the tool's middle goes round slower.
- **The ends.** The thread starts at the picked wall's top (a counterbore's
  floor when it is under one), or where the design's thread starts, and ends
  as deep as that thread goes, or with the wall. No tooth goes below it. A through hole's thread
  goes on by the **Break-Through Depth**, a pitch by default. A round edge
  or a sketch circle does not tell its depth: set Bottom.
- **Drilled first.** The stock as the setup's operations before it leave it
  is looked at in each hole: over solid it is refused with the drill's size
  and depth, as a tap is; a hole at most 0.2 mm too small on the radius
  passes, but never one narrower than the thread mill. In a pattern the drilling must be
  in the pattern too. Round a boss the room the tool needs must be cut.
  **Already Drilled** says it is there. A mill as wide as the hole is always
  refused, and so is a thread deeper than the tool sticks out, or deeper than
  its teeth and neck when the shank above them is as wide as the hole or
  wider than the thread mill, which it goes round with.
- **Notes**, never a refusal, tell of a cutter whose angle is not the
  thread's, a hole or boss whose size is far from the thread's, a mill with
  at most 0.2 mm to spare across in its hole, and a shank that would rub.
- **In Simulate** the tool is its core without the teeth: the hole is cut to
  its size, the thread itself is not shown, as a tap's is not. Against the
  fixtures it is as wide as it is, with its teeth.
- **Not yet:** taper pipe threads (NPT, R, Rc), which are refused.

Tests: `core/cam/src/ops/thread_mill_tests.rs`,
`core/model-tests/cam/src/thread_mill_tests.rs`, `cli.cam_thread_mill`
(`tools/cli/tests/cam_thread_mill.json`, on the geometry kernel),
`tools/ui-cam-thread-mill-test.sh`.

## In the design's services

Setups, operations and toolpath patterns are known to what the design does
for its features (mitcad#7223).

- **Comparing versions** (`core/model-diff/src/cam.rs`; the answer's `cam`,
  [reference/documents.md](../core/model-api/src/reference/documents.md)).
  Everything the user sets is compared by the ids: the setups with their
  operations and patterns, the machines with their tools, the nests, the
  posts and the holders the design keeps. The values are those of
  `CamSetup::values` and `CamOperation::values`, so a new value of an
  operation is compared, with its unit, as soon as it is listed there; a
  new field needs a line in `core/model-diff/src/cam/words.rs` for the name
  its panel gives it. New toolpaths and a posted program are no changes.
  A setup's Stock Material is told by the material's name, and a cutting
  group's word of before as the material it means.
  The Version History window lists them under **CNC**, and a click on one
  selects its row in the Browser.
- **Dependencies** (`core/model-commands/src/document/dependencies/cam.rs`;
  [reference/core.md](../core/model-api/src/reference/core.md)). A setup is
  a child of its bodies, its stock, its fixtures and what its work zero
  and its toolpath patterns' directions and axes are picked from, an
  operation of its setup and of what it picks, a nest of its components, and each of the parameters in its values. What they pick
  is `sources()` of `core/model/src/cam/uses.rs`, which reads the lists of
  `references.rs`; the operations an operation goes by are those its
  fingerprint takes (`core/model/src/cam/earlier.rs`, one place for both).
  Deleting a feature tells the operations and setups that pick it.
- **Comments** (`core/model/src/document/comments_cam.rs`;
  [reference/app-and-agents.md](../core/model-api/src/reference/app-and-agents.md)).
  A comment can be on a setup, an operation or a toolpath pattern, a pattern
  by one of its operations, which follows it as its operations change. The
  comment of a deleted one keeps its last name; a copy has none. **Add
  Comment…** is in their context menus, a commented row has the comment's
  mark, and a click on the comment selects the row.

## The stock's material

A setup's Stock Material is a material of the design (mitcad#7215). CAM kept
a list of its own before, 13 words such as `steel_1040`, and nothing compared
it with the body: an aluminum body could be cut with the speeds for steel
without a word. The list is now the *cutting groups*, which stay inside
([What a material cuts like](#what-a-material-cuts-like)); every panel, sheet
and message names the material.

- **From Body** (`{"from": "body"}`, a new setup's start): the Stock Body's
  material when the stock is a body that has one, else the one material of
  the bodies the setup machines, each resolved as the `body_material` query
  does: the body's own, its component's, the root's, a linked design's, an fx
  binding's. It follows them live. The setup's fixtures and its stock body do
  not count among the bodies.
- **No material, or several.** Nothing is guessed, neither steel nor the
  majority. The setup warns, "The body has no material. Choose the stock's
  material.", and Generate goes on with the tools' plain speeds, as without a
  stock material. Bodies of two different materials warn also when both are
  cut alike.
- **Picked by hand** (`{"material": "<id>"}`): a material of the design or a
  built-in one. When it is cut otherwise than the bodies', the setup warns
  with both names and offers From Body; stock of another alloy on purpose
  stays possible. A material of a library is copied into the design in the
  same undo step. A material deleted from the design leaves From Body behind.
- **A material that does not cut like any group** warns too and offers to set
  its values.
- **Not given** (`null`), the first of the list in New Setup and Edit Setup,
  clears the material: the operations cut with the tools' plain speeds and
  nothing warns, until another is picked. A design from before without a stock
  material has it too. A new setup never starts with it. A lathe's setups have
  no Stock Material.
- **A new setup** whose bodies have no material starts with the material of
  the newest earlier setup of the same bodies, else with the made default,
  shown as picked by hand.
- **Copies.** A setup pasted into another design, or saved as a template,
  keeps a built-in material; a material of its own design becomes From Body
  there.

The speeds an operation leaves empty come from the calculator, held to the
tool's row for the material's cutting group
([The empty fields of an operation](#the-empty-fields-of-an-operation)); in
the operations that are not calculated, from that row, else the tool's plain
ones. A material with numbers of its own does not take the group's row, which
was worked out for other numbers: it takes the tool's row for that material
(`design_cutting_data`, by its id). Such rows are the design's. They are never written into a tool library, a
machine's file or a template, and saving a machine or a tool in a library
says so. A tool taken back from its library, whole or one field, keeps them.

**Designs from before.** `stock_material` was a word. It is read as the
choice it means: From Body when that gives a material of that very group
without numbers of its own, else the word's material picked by hand
(`steel_1040` Steel 1040, `steel_4140` Alloy Steel 4140, `stainless_304`
Stainless Steel, `stainless_316` Stainless Steel 316, `aluminium_6061`
Aluminum, `aluminium_7075` Aluminum 7075, `brass_c360` Brass, `copper_c110`
Copper, `plastic` POM, `softwood` Wood - Pine, `hardwood` Wood - Oak, `mdf`
MDF - raw, `plywood` Plywood - birch). Either way the group is the word's, so
the speeds, the toolpaths and the programs are the same. Bodies of several
materials that are all of the word's group are no From Body, which would warn
and give no speeds: the word's material is picked. The word is written
down as the choice by the design's next edit, in its undo step; a design only
opened and saved keeps it. The setup then keeps the word as `cut_as`, hidden:
an operation's fingerprint has the word at its old place and the speeds only
when they are no longer the word's, so no toolpath is out of date because of
the conversion. A material of the design that took a built-in's place and is
cut otherwise does not count: that setup keeps the word, with the built-in's
name and speeds.

**What an older MitCad does with the new values.** It reads the CAM section
whole. One that meets a setup's new `stock_material` opens the design without
its CAM, warns of it, and asks before saving over the design. A design with a
material that has `machining` is refused, as for any newer field of a
material. A design from before that is opened and saved without an edit is
written as it was.

Commands, templates and the made default may still give a word: it means the
material of the list above. The tool libraries and `cam/cutting-data.json`
keep their form, with the two new groups.

Code: `core/model/src/cam/stock_material.rs` (the choice, how it is cut),
`core/model/src/document/stock_words.rs` (what it means now, the words of
before), `core/model-cam/src/document/cam/stock_material.rs` (what the setup
says of it), `app/cam/CamStockMaterials.cpp` (the picker's list and the line
under it). Tests: `core/model-tests/cam/src/stock_material_7215_tests.rs`,
`cli.cam_stock_material`, `app/tests/cam_stock_materials.cpp`,
`tools/ui-cam-stock-material-test.sh`; pictures:
`tools/ui-cam-stock-material-look.sh`.

### What a material cuts like

A material's `machining` is the counterpart of its print settings
(`core/model-leaves/src/material_machining.rs`): the `group` whose row of the
calculator's table it takes, and `numbers` of its own, the same nine as the
shop's (cutting speeds in m/min, a mill's chip load and a drill's feed at 10
mm). A number applies in this order: the material's own, the shop's for its
group, MitCad's table.

Which group each built-in material and each entry of the bundled dataset has
is data, `core/model-leaves/data/machining.json`, by its alloy. An entry has a
group only when the table has its alloy or one of the same machinability (the
ratings in % of AISI B1112: 1040 64,
1020 and 4130 72, 4140 66, 302, 304 and 316 45, 410 and 430 54, 15-5PH and
17-4PH 48). The others are listed there with the reason, and a test fails on
a metal, a plastic or a wood that is in neither list. Glass, water and resins
have none. A material the user makes has none until it is chosen; a copy
keeps its source's.

The European grades go by the same rule. 42CrMo4, 1.4301, 1.4307, 1.4401,
1.4404, Cu-ETP and EN AW-7075 are the table's alloys under another number,
EN-GJL-200 and EN-GJL-250 are gray irons, and C24 and GL24h are softwood.
CuZn39Pb3 cuts like C360: one data sheet rates C360 at 90 % of it, another
rates it at 90 % of C360. The unfilled plastics whose makers'
guides allow the row's 250 m/min are Plastic. S355J2 and the other structural
steels, C45, EN AW-6082, 1.4571, PA66-GF30 and PTFE are among those without a
group; the reasons are in the file.

### The numbers for titanium and gray cast iron

Two groups were added to the table with mitcad#7215, `titanium_6al4v` and
`cast_iron_gray`. The numbers are MitCad's own, at the low side of the
published ranges for wet cutting; no table is copied. Speeds in m/min,
chip loads in mm per tooth and drill feeds in mm per turn at 10 mm. Each
number stands beside the ranges that it was compared with, some of them
converted from inches or ft/min:

| | Titanium 6Al-4V | Compared with | Gray cast iron | Compared with |
|---|---|---|---|---|
| Carbide end mill, speed | 40 | 30-50; 24-46; 30-55; 46; 45-90 | 120 | 120-180; 91-152; 61; 120-275 |
| Carbide end mill, chip load | 0.035 | 0.025-0.05; 0.025-0.13 | 0.05 | 0.05-0.10; 0.06-0.12 for mills of 10 to 12 mm |
| HSS end mill, speed | 8 | 6-9; 11; 8-14 | 20 | 30-40 with cobalt; 18-27; 18; 21-37; 15-25 for mills of 10 to 12 mm |
| HSS end mill, chip load | 0.025 | 0.025 at 6 mm and 0.038 at 13 mm; 0.018 to 9.5 mm and 0.025 from 11 mm | 0.04 | 0.04-0.08 for mills of 10 to 12 mm; 0.033 to 9.5 mm and 0.064 from 11 mm |
| Carbide drill, speed | 28 | 30-50; 24-30; 25-30 | 84 | 60-100 for drills of 6 to 10 mm; 80-120 |
| Carbide drill, feed | 0.08 | 0.05-0.10; 0.05-0.10 | 0.20 | 0.18-0.32; 0.16-0.32 |
| HSS drill, speed | 8 | 6-12 with cobalt; 9-11; 8-16 for drills of 6 to 12 mm | 20 | 18-25; 20-30 for drills of 6 to 10 mm; 18-30 for drills of 6 to 12 mm |
| HSS drill, feed | 0.06 | 0.04-0.08; 0.05-0.10 for drills of 6 to 12 mm; 0.07-0.13 in pure titanium, cobalt drills of 10 mm; 0.10-0.25 for drills of 6 to 25 mm | 0.15 | 0.15-0.25; 0.15-0.25 for drills of 6 to 10 mm; 0.08-0.18 for drills of 6 to 12 mm; 0.08-0.14 hard and 0.16-0.22 soft, cobalt drills of 10 mm |
| Tap, speed | 3 | 3-5; 3-4 (10-13 ft/min); 3-8 (10-25 ft/min, alpha-beta titanium) | 8 | 7-11; 8-20 by hardness; 11-18 (35-60 ft/min, as cast) |
| Peck, share of the diameter | 0.5 | 1, then 0.5, then 0.25; 0.5 for holes 5 to 8 diameters deep; 0.3 | 1.0 | 2; 1-3 |
| Specific cutting force, N/mm² | 2100 | 2110; 1370-1940 (arXiv 2209.04197) | 1300 | 1150-1350; 1100 |

A carbide drill's speed is not a number of its own: it is 70 % of the carbide
end mill's, as in the other groups.

Every number was compared with at least two such values (mitcad#7380), and
none had to change: each is inside them or at their careful side. They do
not all agree. One for cobalt and HSS end mills is 0.005-0.025 mm per tooth
from 6 to 13 mm for every metal, below the 0.04 in cast iron, and the
0.10-0.25 for HSS drills in titanium is a heavier feed than
the 0.06 here, as a drill that rubs hardens it. Titanium counts as tough, as
4140 and stainless do (70 % of the stepover). The shipped tool libraries have
rows for both groups, made with `tools/cam-default-libraries`; a library
copied before gets them with **Add Default Tools…**.

### The stock's look in Simulate

The player draws the stock in its material's own appearance
(`stockLookOf` in `app/cam/CamStock.cpp`; the model gives it in the first
answer's `material`): the appearance's color, how metallic and how rough it
is. Before, seven looks were known by the words of before and everything else
was drawn as aluminum, titanium and cast iron too. Without a material, or
with one without an appearance, the look is aluminum's as before.

The colors that say something (the leftover stock, a gouge, the comparison's
and the section's) stay as they are, so the look keeps apart from them: its
lightness is held between limits, and moved until it is far enough from every
one of them in the theme shown (`stockLookColor`, `app/tests/cam_stock.cpp`).
A white plastic or a red look is therefore drawn a little darker or lighter
than on the body.

## Toolpath patterns

A toolpath pattern cuts a run of a mill setup's operations again at more
places: several parts from one program (the crate's `pattern`, the model's
`CamPattern`; the commands in
[the API reference](../core/model-api/src/reference/manufacturing.md#toolpath-patterns)).

- **Where the copies are.** Along one direction or two, or round an axis
  (mitcad#7227). A direction is the setup's work X or Y, or one picked in the
  design: a straight edge, a sketch line, an axis, or a flat face's normal.
  The axis is a round edge's, a cylinder's (also a hole's whose modelled
  thread took its whole wall), a picked axis, or goes through a picked point.
  Both are kept as references, as a work zero's pick is, so the copies follow
  the model. A direction lies across the work Z and an axis stands along it;
  one that leans (by more than a hundred-thousandth) is refused in words.
- **Round an axis** the copies spread over the angle as the design's Circular
  Pattern spreads them: a full circle evenly, less than that with the last
  copy at the angle. With **Rotate Copies** each copy is turned about the
  axis; without, it is only moved, the middle of the stock going round, for
  parts clamped the same way round.
- **A turned copy is the toolpath turned, not another toolpath.** Every move
  keeps its form: an arc is an arc with its radius, the same way round, so
  climb milling stays climb milling; helixes, ramps, leads, dwells and drilling
  and tapping cycles stay what they are. Nothing is generated again. A turn
  is about the work Z only, so an arc stays in the plane the program is
  written in.
- **Quantities** are whole numbers or expressions, as spacings and the angle
  are. One that does not come to a whole number of 1 or more is refused, or,
  after a parameter's change, said on the pattern.
- **What goes out of date.** A copy's place belongs to the program: a changed
  quantity, spacing, angle or direction makes another program, not another
  toolpath, and the operations stay up to date. The exceptions look for room
  round them at every copy, so the copies' places count for them: a
  drilling's low moves between holes beside fixtures or over a stock body, a
  Trace's between letters beside fixtures, a Texture's between strokes, a Deburr's clearance to
  fixtures, and the ways down of a Facing with a face mill. Toolpaths generated before this are still known as up to date.
- **A pick that is gone** is said on the pattern, and Generate fails the
  pattern's operations with those words until it is picked again; the others
  generate.
- **Overlap** is a warning, by the stock's outline turned with each copy.
- **Work Offset per Copy** is for copies that are only moved: a work offset
  does not turn a program.
- Everything that reads a program reads every copy: the post (all or some
  copies), Simulate and the player with the stock at every copy, the machine,
  fixture and run-alone checks, operations that go by earlier ones, the setup
  sheet.
- **Copied.** A setup copied in its design keeps the picks. In another design
  and in a setup's template, where the picked geometry is not, a direction and
  an axis come as the numbers they were (**As Set** in the panel). One that was
  not found has no numbers: the direction goes along the work X or Y again, a
  pattern round the axis is left out, and Paste and Save Setup as Template name
  the pattern. (A nest's sheet has no toolpath patterns: a setup with one is
  refused as its template.)

Tests: `core/cam/src/pattern_tests.rs`, `pattern_turn_tests.rs`,
`core/cam/tests/sim/controller_sim.rs` (a circle on grbl and grblHAL),
`core/model-tests/cam/src/pattern_directions_7227_tests.rs`,
`modelled_thread_holes_7234_tests.rs` (round a hole whose modelled thread took
its wall),
`tools/ui-cam-pattern-axis-test.sh`.
