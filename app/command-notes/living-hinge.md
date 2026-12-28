<!-- SPDX-License-Identifier: MIT -->
# Living Hinge (mitcad#7214)

`solid.living_hinge` (Solid, Modify, after Bend Again; the model's
[`living_hinge`](../../core/model-api/src/reference/build.md#living-hinge)),
in `app/commands/LivingHingeCommand.cpp`. No default shortcut; found by
lattice hinge, kerf, flex, slit, bend and laser too.

- **Three commands bend by cuts.** Living Hinge cuts the slits into the
  body itself, which stays flat: a component to print or to cut as it is.
  Kerf Bend (`sheet.kerf_bend`) bends a laser sheet's plate in the model and
  has its slits in the Flat Pattern only. Kerf Cuts (`solid.kerf_cuts`) cuts
  grooves part of the way into a board.
- **Profiles** (`profiles`): as Cell Grid's, the newest unused profile to
  start with; a loop inside one is kept clear.
- **Slit Length** 20 mm, **Slit Gap** 3 mm, **Row Pitch** 1.5 mm, **Slit
  Width** 0.2 mm (`slit_length`, `gap`, `pitch`, `slit_width`): Kerf Bend's
  names and first values.
- **Extent** (`extent`): Through All (both ways from the sketch) or
  Distance, which shows **Depth**, **Direction** and **Flip** as Cell Grid
  has them.
- **Angle** (`angle`): the slits' direction from the sketch's X axis. The
  panel sets it along the picked area's longer side, 0 or 90 deg, when the
  command starts and whenever the profiles change, until it is typed over
  (`suggestAngle`; the box of each region is the `profiles` query's `box`,
  with `measures`). It is stored as a value, so a later change of the sketch
  does not turn the slits. An edited feature keeps its own.
- **Anchor** (`anchor`): a point a slit's middle sits on; empty: centered on
  the area.
- **Edge Slits** (`edge_slits`): Run Out, Shortened or Whole.
- **Margin** (`margin`) 0 mm; **Bodies** (`targets`), empty: every body the
  slits reach.
- **The preview** is the slits' tool drawn see-through red
  (`cutPreview`), computed in a job as every feature's, so the panel stays
  usable while 1000 slits are cut. The message is the model's remarks: the
  number of slits, and in brackets the rows and how many slits are whole,
  shortened and run out (`60 slits (rows: 20, whole: 40, shortened: 0, run
  out: 20)`, `1 slit (…)` for one), and for a plate of one thickness the
  inside radius and the angle at which the slits close. A border left solid
  at the plate's edge (Shortened, Whole) and slits no longer than the gap
  are warnings.
- **Logged**: `Added living hinge (edge slits: run out) in 1 profile(s):
  slits 20 x 0.2, gap 3, pitch 2, through all`.
- **Tests**: ui-living-hinge (Linux, Floating and Docked),
  app.ui-windows-living-hinge, app.ui-macos-living-hinge, one shared script
  (`tools/ui-scripts/living-hinge.mitcad-ui`); the menu's entry in
  ui-solid-menus. Pictures of the panel and the plate in both layouts and
  themes: `tools/ui-living-hinge-look.sh <dir>`.
