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
- **The turntables** (mitcad#7100): View › Turntable and Export Turntable
  (its axis, its Preview and Framing: Follow the parts) take
  `OcctViewer::framedBodiesBox`: where the bodies are in several groups, the
  box of the shown bodies of the group Fit frames, else of all shown bodies as
  before. That holds from every direction, also along the line to the far
  parts, where Fit shows both groups: the turn leaves that direction. A
  turntable started while the view shows a far part turns about the same
  group as Fit frames, not about that part. An exported frame is drawn about
  the group its own camera looks at (`OcctViewer::snapshotFrom`), whatever the
  view shows meanwhile.
- **Pictures of the design** (mitcad#7847): the standard views and the default
  Home view of Render All Shots, a library component's preview
  (`OcctViewer::libraryPreview`) and MCP's `ui_camera` with `frame: "shown"`
  frame the same box, whatever the view shows.
- **The renderer** is in single precision, too: an orthographic camera behind
  a part 26 000 km away cannot tell the near parts apart, and a ground under
  all of them is far below. So where the bodies are in several groups, the
  worker's view names a box (`bounds`, `ViewData::bounds`), and the worker
  places the camera and the ground by the bodies that reach into it. For a
  fitted shot it is the box it frames. For any other camera (mitcad#7852:
  View › Rendered, Render Image of The View, shots and named views, every view
  of `mitcad-cli render`) it is the group the camera looks at, as the layers
  follow it, with any other group in sight that lies within 1 km
  (`renderedGroup`, `view/FarGroups.hpp`); so it is for Export Turntable's
  rendered frames and the ray-traced `model_render` (mitcad#7853). A far part
  in line with the near ones is then behind the camera and not in the image. An orthographic view
  fitted along that line looks at a point halfway to the far part: its eye and
  target are moved along the axis to the group, which leaves the picture as it
  is.
- **The place a render is made about** (mitcad#7853, `render::Origin`): what is
  rendered more than 1 km from the design's origin (`farOrigin`,
  `view/FarOrigin.hpp`, as for the layers) is rendered about its middle, that
  of the view's `bounds`, or of all bodies where the design is one group
  (`render::originOf`). The worker knows nothing of it: bodies
  (`sceneCommand`, `writeSceneFile`), camera (`viewAbout`), ground and lights
  (`environmentAbout`) are moved by it in double precision before they are
  sent. Near the origin it is zero and everything is sent as it is. A shape
  modeled that far from its own origin is meshed about its middle
  (`render::meshOf`), which its placement puts back. View › Rendered sends the
  bodies it sent last again, without their meshes, when the camera comes to
  look at another group (`RenderMode::moveOrigin`). A turntable or Render All
  Shots writes one scene file for each place its cameras need, nearly always
  one.
- **`model_render`** (mitcad#7853): all bodies, `fit` left out or `"all"`, are
  those of the group Fit frames, from every direction, by the bodies drawn and
  the picture's size (`core/model/src/preview/far.rs`). A body named in `fit`
  is framed wherever it is. The fast mode draws in double precision, but its
  depths are in single: an orthographic picture spreads them over the group
  the camera looks at (`Mesh::apart` leaves the others out). Line art leaves
  bodies apart from that group out altogether.
- **Scenes made from the model** (`mitcad-cli render`, a shot's Display State)
  take the groups of their own bodies (`render::sceneGroups`), by the same rule
  over `view/ShownBoxes.hpp`. `mitcad-cli render --view` fits a standard view to
  the first group, whatever the direction.

Log lines: `View: the fit leaves out <n> group(s) far away, the rest would be
<p> px`, `View: drawn about a group far away`, `View: drawn about the origin`,
`Render scene about a group far away`, `Render scene about the origin`.

Tests: the cargo tests of `far_groups`, `iam_far`, `preview::far` and
mitcad-preview, app.unit `farGroupsTests` and `renderStandardViewsTests`,
`cli.import_iam_far_part`, `cli.render_framing`, `cli.mcp_raytrace`,
`tools/ui-fit-far-parts-test.sh` (the view, the turntables, the library
preview, `ui_camera`, and in a second script beside it View › Rendered, rendered
turntable frames and Render All Shots).
