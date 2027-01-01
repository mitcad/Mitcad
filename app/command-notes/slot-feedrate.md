<!-- SPDX-License-Identifier: MIT -->
# Slot Feedrate (mitcad#8014)

In the panels of Contour and Pocket (CNC › 2D Milling), under **Feeds and
speeds** right after **Feed per Minute**:

- **Slot Feedrate** (`slot_feedrate`, a length per minute): empty shows the
  cutting feed and changes nothing.
- **Feed Reduction** (`feed_reduction`), shown while there is a slot feedrate:
  Slots only (at first; not saved) or By engagement.

**Copy Settings From** takes both from another Contour or Pocket. What they do:
[docs/cam.md](../../docs/cam.md#entries-tabs-and-leads), the model's fields:
[Slot Feedrate](../../core/model-api/src/reference/manufacturing.md#cam-slot-feedrate).

**Color by Feed** in Simulate, off at first, colors the cuts of the operations
it plays by their feed, plunges and ramps too, from `SimulationLow` (the
slowest) through `SimulationMid` to `SimulationHigh` (`cam/CamFeedColor.hpp`):

- the player: **Display ▸ Color by Feed** (`camPlayerColorByFeed`, kept under
  `camPlayer/colorByFeed`), on a milling setup; the scale under the readouts
  (`camPlayerFeedScale`);
- Simulate's window of a mill-turn setup: **Color by feed**
  (`camSimulateColorByFeed`), its live tools' operations only (a turning
  tool's feed is per revolution); the scale is `camSimulateFeedScale`.

The scale names each feed in the setup's Program Units, written as the feed's
readout; with more than twelve different ones, twelve evenly from the slowest
to the fastest. Rapids and toolpaths out of date keep their look. Logged "CAM
colors by feed: 300 mm/min #2b4fa8; 1000 mm/min #8e24aa", or "none", its
numbers without digit groups in every locale.

Tests: `core/cam/src/ops/slot_feed_tests.rs`,
`core/model-tests/cam/src/slot_feed_8014_tests.rs`, `app.unit`
(`cam_toolpaths.cpp`), `tools/ui-scripts/cam-simulate-setup.mitcad-ui`.
