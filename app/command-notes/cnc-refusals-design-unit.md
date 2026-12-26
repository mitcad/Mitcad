<!-- SPDX-License-Identifier: MIT -->
# Refusals and the machine position in the design's unit (mitcad#6495)

GitHub mitcad/Mitcad#1889, after [More CNC texts in the design's
unit](../COMMANDS.md#more-cnc-texts-in-the-designs-unit-mitcad6478): why an
operation or a setup cannot be computed, an operation's notes and Edit Setup's
machine position still had millimeters in an inch design. A millimeter design
reads as before, but for the coordinates below.

| Text | In an inch design |
|---|---|
| An operation's refusal and notes after Generate, in Simulate and in the Browser row's tooltip: Pocket's stepover, the chamfer mill's cone, V-Carve's text height, flat depth and ridges, Adaptive Clearing's Minimum Ramp Diameter, Turn Finishing's undercut | `the Minimum Ramp Diameter is 0.5 in, and at most 0.25 in fits here` |
| A lathe setup's bar, in New Setup, after OK, after Generate and in the Browser row's tooltip | `The bar (1.5 in) is thinner than the part (1.5748 in).` |
| The Drill panel's line under **Selection Mode** | `Hole Selection found a hole 0.25 in deep: …`, in the interface language |
| Edit Setup's **Machine X**, **Machine Y** and **Machine Z** | `28.548255075 in` |

- **Hole Selection's refusal names no coordinates** in any design: the hole is
  the refusal's place, painted in the view while the pointer is over
  Generate's message, and its work X and Y are in the detail that agents and
  the log read.
- **The machine position is kept exactly.** The fields show it to 1e-8 mm
  (`cam::machinePositionText`); one left as shown keeps the stored number
  itself, so OK never moves a work zero by a rounding.
- **Code:** the sentences are in `cam/CamMessages.cpp`; every place that shows
  an operation's or a setup's error takes it through `cam::camMessage`.
- The stored values, the log and the G-code are as before.
- Tests: the unit tests `camLengthTextsTests` (the sentences in both units and
  in every language), `camHolesTests`, `camUnitTextsTests` and
  `browserRolesTests` (the tooltips); `tools/ui-cam-inch-refusals-test.sh`
  generates, opens the Drill panel and edits both setups.

## The newer operations' notes and refusals in the design's unit (mitcad#6644)

GitHub mitcad/Mitcad#1889, after *Refusals and the machine position in the
design's unit*: the sentences of operations made since then still had
millimeters in an inch design. A millimeter design reads as before, but for
the coordinates below.

| Text | In an inch design |
|---|---|
| Adaptive Clearing's notes: what is left for a smaller tool, the Minimum Cutting Radius, a Predrill Position | `0.19995 in² of floor in all, the largest up to 0.5 in wide`; `at least 0.25 in wide and down to Z-0.1575 in` |
| Deburr's break too wide for the chamfer mill's cone or the ball | `too wide for a ball of 0.5 in` |
| Trace: the V-bit's flat tip and width, letters that run together, a trace deeper than the flutes | `Letters 0.2 in high run together with lines 0.05 in wide` |
| Thread Milling: the teeth's pitch, the thread's depth, the picked hole's or boss's diameter; a thread typed by its diameter and pitch too | `The picked hole is Ø1 in, 1 x 0.1 wants Ø0.9 in` |
| A lathe's drilling: a hole deeper than the tool sticks out, the drill behind the stock | `sticks out of its holder (2 in)` |
| A Contour's calculator: a Height of Cut taller than the flutes | `The Height of Cut 1 in is taller than the tool's 0.5 in flutes.` |
| **Insert Template…**, the notes on a machine's tool in the place of the template's; in the interface language too | `Its diameter is 0.5 in where the template's is 0.25 in` |

- **Two of Adaptive Clearing's notes are about a place** and name no X and Y
  in any design: where the tool goes straight down at a Predrill Position, and
  the largest area left for a smaller tool. The view paints the places while
  the pointer is over Generate's message, as it paints a refusal's; two
  positions with the same words are said once and both painted.
- **Logged:** `CAM note <operation>: …` in mm with X and Y as before, and
  `CAM generate note places: point 50.000,30.000,6.000`.
- **Code:** the sentences are in `cam/CamMessages.cpp`, an area as a message's
  `areas`; `CamTemplateDialog::Host::lengthUnit`.
- The stored values and the G-code are as before.
- Tests: the unit tests `camLengthTextsTests` (the sentences in both units and
  in every language) and `camTemplateDialogTests`; the UI test
  ui-cam-inch-refusals generates an Adaptive Clearing with a Predrill
  Position.

## The remaining CNC sentences in the design's unit (mitcad#6648)

GitHub mitcad/Mitcad#1889, after *The newer operations' notes and refusals in
the design's unit*: the last CNC sentences with a length, and those with a
height or a position in millimeters without a unit. A height has its unit
now, in a millimeter design too (`Z-8 mm`); a millimeter design reads as
before otherwise, but for the coordinates below.

| Text | In an inch design |
|---|---|
| Adaptive Clearing's areas left uncut, with the refusal's reason | `Left uncut: 1 area. The helix into this area cannot be made: the Minimum Ramp Diameter is 0.5 in, …` |
| Drilling: holes deeper than the flutes, where the Auto Top starts, a drilling in air only | `The holes go 2 in deep from Z-0.1 in, past the tool's 1 in flutes: …`; `Starts at Z-0.2 in, …` |
| **Suggest Tool from Holes**: a tap with flutes shorter than the thread | `T5's 0.5 in flutes are shorter than the 1 in thread: an M6x1 tap is made …`; the thread keeps its name |
| A tap, a reamer, a boring head or a thread mill where nothing was drilled | `the stock there is at Z0 in, it goes to Z-0.5 in. Drill Ø0.2 below Z-0.5 in first, …` |
| Thread Milling: a mill too wide for the hole | `The Ø0.5 thread mill does not go into the Ø0.25 hole` |
| The Clamp Height's two notes | `Its Clearance Height Z0.5 in is below the setup's Clamp Height: raised to Z1 in.` |
| A lathe's boring from a hole too shallow; a tapping's hole too narrow or too shallow | `its full diameter ends at Z -1 in` |
| **Insert Template…**, the tools' words in **Template's Tool** and **On This Machine**; in the interface language too | `T1 Ø0.5 flat end mill, 2 flutes, 1 in flutes, 1.5 in out` |

- **The sentences of mitcad#6616 too** (mitcad#6495): a rigid tap that starts
  too low, a shank wider than the cutter, floors between Adaptive Clearing's
  levels, a thread mill that just fits its hole or whose shank does not fit
  the thread.
- **Three of them are about a place** and name no X and Y in any design: the
  undrilled hole, a Predrill Position that is not used, and where the tool
  goes straight down for want of room for the helix (each such place). The
  view paints them while the pointer is over the message.
- **After an operation's name too:** Post Process and its warnings have the
  sentence as `Tapping 1: …`; its lengths are in the design's unit there as
  well.
- **Logged** as before, in mm, the heights without a unit and with X and Y:
  `CAM note <operation>: …`, `CAM finding <setup>: …`, `CAM post warnings: …`
  and `CAM Insert Template tool row <n>: …`. `CAM generate <setup>: …
  failed: …`, `CAM post refused: …` and the Browser's line of a setup's
  operations have a placed refusal's detail on the same line.
- **Code:** the sentences are in `cam/CamMessages.cpp`; the model gives the
  person's words and the log's apart (`notice::said`, `placed_note`,
  `CamError::detailed`).
- The stored values and the G-code are as before.
- Tests: the unit tests `camLengthTextsTests` (the sentences in both units,
  each language translated by its own file) and `camTemplateDialogTests`;
  the model's tests have the places and the details; the UI test
  ui-cam-inch-refusals generates an operation below the Clamp Height.

## V-Carve's limits in the design's unit (mitcad#6503)

GitHub mitcad/Mitcad#1889, after *Refusals and the machine position in the
design's unit*: two refusals of V-Carve had their length written into the
sentence, so they still showed millimeters in an inch design. A millimeter
design reads as before, but for the area's length: it is the limit the
program applies, 2000000 mm, where it said 2000 mm (mitcad#6504).

| Text | In an inch design |
|---|---|
| Generate's refusal of an area too large, also in Simulate and in the Browser row's tooltip | `An area of the V-Carve is too large to carve: at most 78740.1575 in across.` |
| The refusal of **Tolerance** at Finish, and at Generate of a value a parameter gives it | `The V-Carve's tolerance must be from 0.000003937 to 0.0394 in.` |

- **The model** (`core/cam/src/ops/vcarve.rs`) writes the limits as values of
  the sentences, the Tolerance's in one place for Finish and Generate
  (`tolerance_refusal`); `cam/CamMessages.cpp` has a line for each.
- **A length that four decimals would write as 0** has the decimals it needs,
  in every sentence of `cam::camMessage`.
- **A model command's refusal** in the message band and the status line goes
  through `cam::camMessage` too (`MainWindow::showFeatureStatus`): a Finish
  that the model refuses had its CNC lengths in millimeters.
- The stored values and the refusal in the log (`CAM operation refused: …`)
  stay in millimeters.
- Tests: the unit test `camLengthTextsTests` (both sentences in both units and
  in every language); `tools/ui-cam-inch-refusals-test.sh` types a Tolerance
  over its limit in both units.
