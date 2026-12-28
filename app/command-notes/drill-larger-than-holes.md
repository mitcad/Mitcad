<!-- SPDX-License-Identifier: MIT -->
# A drill larger than its holes, in the Browser and after Generate (mitcad#7220)

A drilling whose drill is over its holes' diameter, or over a tapped hole's
tap drill, used to be told only after Post Process. A design saved with the
19.5 mm drill that Make Hole Operations once picked for 1/2-14 NPT (tap drill
17.473 mm) now says so when it is opened:

- **The Browser:** the operation's row (`cam_setups` gives it a `warning`) is
  in the warning's color, with the warning under the state in its tooltip. A
  failed row stays in the error's color and a suppressed one dimmed.
- **Generate's message:** the warnings after the first sentence, the message a
  warning (`cam_generate`'s setups have `warnings`).
- The operation is not changed. **Accept Oversize** in the drilling, or
  another tool, ends the warning in all three places.

The lengths are in the design's unit (`cam::camMessage`), in the log in mm.

Log lines (for UI tests):

- `Browser CAM drill warnings: Setup 1/Drill 1 (Drill 1: the Ø19.5 drill is
  over the tap drill Ø17.473 of its 1/2-14 NPT holes: the thread would be
  shallow.)`, once there are some, and `none` when the last one goes;
- `CAM generate warning Setup 1: Drill 1: the Ø19.5 drill is over …`.

Code: `app/browser/BrowserPanel.cpp` (the CAM rows),
`app/cam/MainWindowCam.cpp` (`generateCam`); the model:
[Manufacturing](../../core/model-api/src/reference/manufacturing.md), "A drill
larger than its holes". Tests: `core.model.cam` (`tap_drill_7220_tests.rs`),
the unit test `browserRolesTests`, `tools/ui-cam-inch-entry-test.sh`.
