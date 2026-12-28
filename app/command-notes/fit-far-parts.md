# Fit and parts absurdly far away (mitcad#7093)

An assembly may place a few parts thousands of kilometers from the rest, as
its file has them. A view of everything then draws the rest smaller than a
pixel. `view.fit` with nothing selected, the fit of a design's first bodies,
and the fits of standard views and cube turns frame everything shown, unless
that draws the largest group of near bodies under 10 pixels; then they frame
that group. Fit on a selection and on isolated bodies is as before, also for
a far part.

- **The rule** is the model's, `mitcad_model::far_groups`
  (`core/model-base/src/far_groups.rs`): boxes and the view's size in, groups
  out. Two groups are one when a view that frames both draws the larger one
  at least 10 pixels tall. So where anything would be seen in a view of
  everything, a sketch as well as a body, everything is one group and framed
  as always. The largest group is the one of the most bodies. The view asks
  it over `mitcad_bridge/view_groups.h` (`OcctViewer::shownGroups`), the
  `.iam` import for its warning (`mitcad_import::iam_far`).
- **The fit** (`OcctViewer::fitShown`) is made of everything first; the
  group is framed only when that camera draws it too small. An orthographic
  view exactly along the line to the far parts shows both and stays.
- **The depth range** (`BodyStencilView::ZFitAllBounds`,
  `view/FarGroups.hpp`) follows the group the camera looks at while no other
  one is in sight, at every redraw: also zoomed and orbited. Zoomed out until
  the group is under 10 pixels, it reaches everything again.
- **The place the layers are drawn about** (`OcctViewer::followViewGroup`):
  the renderer takes single precision places, whose steps are 2 m at
  26 000 km. While the view looks at a group more than 1 km from the origin,
  and only in a design of several groups, every layer has that group's middle
  as its origin.

Log lines: `View: the fit leaves out <n> group(s) far away, the rest would be
<p> px`, `View: drawn about a group far away`, `View: drawn about the origin`.

Tests: the cargo tests of `far_groups` and `iam_far`, app.unit `farGroupsTests`,
`cli.import_iam_far_part`, `tools/ui-fit-far-parts-test.sh`.
