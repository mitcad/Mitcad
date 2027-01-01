<!-- SPDX-License-Identifier: MIT -->
# Slope Finishing (mitcad#6938)

`make.cam_slope_finish` (CNC › 3D Milling after Round Finishing, the icon
`cnc-slope`, labeled **Slope Finish** under it on the toolbar; also in New
Operation on a setup's Browser row) is a 3-axis operation's panel ([The CNC
group](../COMMANDS-3.md#the-cnc-group)) for the model's
[`slope_finish`](../../core/model-api/src/reference/manufacturing.md#cam-slope-finishing).
Its own inputs:

- **Surfaces to Cut** (`slope_areas`, the kind's `areas`): Steep and Shallow,
  Steep Only or Shallow Only.
- **Split Angle** (`slope`): empty 30°. **Overlap** (`overlap`): empty three
  stepovers.
- **Exclude Flat Areas** (`slope_exclude_flats`, `exclude_flats`), off.
- **Contact Only** (`slope_contact_only`, `contact_only`), on; off in an
  operation from before it.
- **Slope From** and **Slope To** (`slope_from`, `slope_to`): empty 0° and
  90°.
- **Avoid Faces** (`avoid_faces`), any number, and with some picked
  **Avoid Clearance** (`avoid_clearance`): empty 0 mm. The Retract Height
  must be over them.
- **Cusp Height** (`cusp`): empty 0.005 mm; **Stepover**, **Step Down** and
  **Overlap** show what it gives while they are empty.
- **Priority** (`slope_order`, the kind's `order`): Top First, Steep First
  or Shallow First; with both kinds of surface only.
- **Order by Depth** (`slope_by_depth`, `by_depth`) and **Steep: Spiral**
  (`slope_spiral_steep`, `spiral_steep`), on, not with Shallow Only.
- **Shallow Passes** (`slope_shallow`, `shallow`): Scallop or Parallel;
  **Shallow: Spiral** (`slope_spiral_shallow`, `spiral_shallow`) with the
  first, **Pass Angle** (`angle`) with the second.
- **Direction**: Climb, Conventional, or Both Ways (climb with the kind's
  `both_ways`).
- **No-Engagement Feedrate** (`no_engagement_feed`): empty "cutting feed".

It takes flat, ball and bull nose end mills, a ball end mill first.

Stock that stands in its way is a finding of the kind `stock`: Generate's
status says it before any other finding, and Post Process with the written
program. It holds nothing.

Tests: `tools/ui-cam-slope-test.sh`, `app.unit` (`cam_tool_fit.cpp`,
`command_layout.cpp`, `ribbon_label_fit.cpp`, `cam_length_texts.cpp`).
