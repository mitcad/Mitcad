<!-- SPDX-License-Identifier: MIT -->
# The axes' letters in the 3D view, text or pictures (mitcad#7300)

GitHub mitcad/Mitcad#2024. MitCad 0.97.0 ended with an access violation
inside `ig75icd64.dll`, Intel's OpenGL 4.3 driver for Windows (Intel HD
Graphics 4600, `4.3.0 - Build 20.19.15.5171`), as a recent design was opened
with others open.

**What was being drawn.** The report's addresses, read with the release's own
symbols, name the draw: `OcctViewer::paintView`, its `FlushViewEvents`, the
view's redraw, its immediate layers, a structure, and in it OCCT's
`OpenGl_Text::drawText` at its `glDrawArrays`. The only text OCCT draws in
MitCad's 3D view is the letters X, Y and Z at the orientation cube's axes and
at the CAM setups' work zeros. The cube's face names, the sketch points and
the notes in the view are pictures. Why the driver faults in that draw is not
known: the report has no minidump.

**What MitCad does** (`app/view/AxisLetters.hpp`):

- On Windows with an Intel driver whose `GL_VERSION` starts with `4.3.` and
  has `- Build`, the letters are pictures drawn at a point, as the sketch
  points' markers are: the same height, color and place, so no text of OCCT's
  is left in the view. The color is the picture's own: OCCT's unlit shader
  shows a colored marker picture as it is and leaves the marker's color out,
  so white pictures would stay white. That version is the HD Graphics 4200 to 5000 and Iris
  5100 and 5200 family's; later Intel drivers give 4.4 and more.
- Everywhere else the letters stay OCCT's text, as before.
- The view chooses at its first attach, before its first frame
  (`OcctViewer::applyAxisLetters`).
- `MITCAD_VIEWPORT_AXIS_LETTERS` (`text`, `pictures`) decides on any driver.

**What the log says:**

- `View axis letters drawn as pictures on Intel's OpenGL 4.3 driver
  (mitcad#7300); …`, once, where the driver or the variable decides.
- `3D view 2: first frame after it was shown: drawn in the view's context,
  framebuffer 3 complete, no GL errors, axis letters as pictures`: the first
  frame after a design is opened or its tab is chosen, drawn to its end.
- A crash report's recent actions have `3D view 2 first frame` before that
  frame is drawn. A report with it whose log has no such line for that view
  after it ended in that frame.

**Test step:** `expect-axis-letters X|Y|Z …`
(`app/framework/TestDriverViewPixels.cpp`): each of these letters of the
orientation cube is drawn in its axis' color where it is written.

**Tests:** app.unit `axisLettersTests` (the choice by driver; no text of
OCCT's in the cube or a work zero's arrows with pictures, each picture upright
and in its axis' color) and
`viewGlStateTests`. The UI test `ui-recent-designs-redraw` opens recent
designs beside an edited one and goes back and forth, Floating with pictures;
its Docked twin draws text. Both draw in software and say nothing of the
driver.

**On the reported graphics** (a Windows computer whose log names Intel(R) HD
Graphics 4200 to 5000 or Iris 5100 or 5200 and OpenGL 4.3), recorded in the
ticket apart from the tests above:

1. Make `redraw-a.mitcad` to `redraw-e.mitcad` in a folder, each a Box on the
   XY plane from 0, 0, 20 x 10 mm, 10, 30, 50, 70 and 90 mm high. Set
   `MITCAD_TEST_WORK` to that folder and `MITCAD_TEST_INPUT` to
   `tools/ui-scripts/recent-designs-redraw.mitcad-ui`.
2. Start `mitcad.exe --no-mcp --no-recovery --no-native-dialogs
   --chrome=floating --open <folder>/redraw-a.mitcad`, then again with
   `--chrome=docked`. Each run ends by itself, with `TestDriver: quit` in the
   log.
3. The same with `MITCAD_VIEWPORT_AXIS_LETTERS=text` shows whether the text
   still ends MitCad there.
4. Record the log's `OpenGL renderer:`, `View axis letters` and `first frame
   after it was shown` lines, and any crash report.
