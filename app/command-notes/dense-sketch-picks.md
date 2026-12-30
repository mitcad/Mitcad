<!-- SPDX-License-Identifier: MIT -->
# A dense sketch's picks built once (mitcad#6402)

A command with a whole dense sketch picked (271 profiles of 14 000 curves)
does the same work once, not per typed character, preview or refresh. What
the user sees and its order stay.

While the command is open:

- **Picked profiles' faces** (`framework/ItemProfileFaces.hpp`, asked by
  `MainWindow::itemShape`): kept by region while its geometry and the
  sketch's surface stay, as many as the design has profiles; a profile the
  view shows gives the face it is shown with. The command's arrow, its
  highlights and Cut Targets then share one face, with its mesh.
- **Picked regions' highlights** (`view/RegionHighlights.hpp`,
  `OcctViewer::showHighlights`): those that a new list has again stay as
  they are drawn, up to the first that differs, so that their order in their
  layer stays too. Only while an input takes profiles: a region's highlight
  is then drawn from its shape, its colors, the fill's light and the edge
  width, in the regions' own layer, and reads nothing of a body, so a body
  changed under it changes nothing of it. Any of those changed, or the
  view's own (its lights, widths, section), and they are drawn again; so are
  the highlights of faces, edges and bodies always, which do depend on the
  body. The timing log's `View highlights kept: 271 of 272`.
- **Objects to Cut** (`CutTargetsPanel::highlightChanged`): given when the
  hovered row's bodies change, not each time the list turns stale, which
  every typed character does.
- **The profiles' component** (`commands/FeatureComponent.hpp`): read with
  the `feature` query's `brief`, without the sketch's curves. The log's
  `Timing sketch definition read` is a whole definition read on the
  window's thread; a profile command makes none for its component.
- **Previews without stand-ins** (`previewTier`,
  `framework/DisplayMeshes.hpp`): where a preview has 5000 faces or more to
  mesh, those it takes from the bodies shown not counted, its job meshes them
  in the final tier, and the view draws them once with no refinement after.
  A face is given up after 5 s, as in a stand-in. A body with a face given
  up, or left at a cancel, stays unmarked, drawn through a stand-in with
  the meshes made: the refinement or OK, whichever comes first, meshes
  that face within the final tier's time (mitcad#7825).
- **The preview's tool** is made once by the model for all the evaluations
  of a preview, and the operation it suggests is not looked for again by the
  preview that takes it
  ([architecture.md](../../docs/architecture.md), "Extrude's automatic
  operation").

When a feature's edit opens and ends (`OcctViewerSketchesAside.cpp`; from
how many entities, regions and faces on: `view/DenseSketch.hpp`):

- **A sketch the edit shows is set aside, not taken apart.** As it hides, its
  entities, its regions and the picked regions' highlights are erased and
  their picks switched off; they keep their presentations, batches and pick
  entities. The next edit that asks for the same ones shows them again
  (`View sketch entities shown again as set aside: 56338`, `Timing display
  profiles: …, 0 new, 458 shown again`). The same means: each entity's
  signature, each region's face (`MainWindow` keeps the hidden sketch's faces,
  `m_profileFacesAside`), each highlight's item, face, colors and look. What
  is set aside is let go when others are asked for, at a change of the look
  it is drawn in, as another design opens and after eight changes of the
  bodies, the entities in slices of 5 ms.
- **Picks come late.** Entities shown again get theirs before the next frame
  or click (`settleEntityPicks`), so a command that takes no curves gives them
  none.
- **Copies and outlines come late.** While a command starts
  (`setProfilesAwaited`), a dense sketch's regions get no copies through the
  bodies and no outlines on the curves: its profile input takes both away in
  the same turn. Without such an input `settleProfiles` makes them before the
  next frame.
- **A feature's faces wait for a second click.** A timeline cell's hover and
  click highlight the feature's faces; 5000 or more are drawn only once the
  double-click's time has passed (`OcctViewer::setHighlights`), and never
  when the double-click opens the edit.
- **A large body's picks** (`partPicksOnAllCores`, `view/ViewEdges.hpp`): its
  faces', edges' and vertices', from 5000 edges on, are made on all cores,
  the same ones in the same order.
- **The picked regions listed once** (`uniqueProfiles`): found by name, not
  each compared with all before it.

When it ends and its sketch is hidden:

- **The regions' copies through the bodies and their outlines**
  (`OcctViewer::settleProfiles`) are made again before the next frame, not
  as the input ends: a region the refresh takes away gets none.
- **What is taken off the view** (`view/LateRelease.hpp`): the sketch's
  entities, their lists and the regions are out of the view and its picks at
  once; their memory is freed in slices of 5 ms between events, once the
  change shows. What one change took off waits at most: the next one (a
  drag's steps) frees it at once.
- **The Browser's curve rows** (`browser/DeleteRows.hpp`) go in one step.

**Tests**, each counting the work, not the time: `app.unit`
(`item_profile_faces.cpp`, `region_highlights.cpp`,
`cut_targets_highlight.cpp`, `feature_component.cpp`, `late_release.cpp`,
`delete_rows.cpp`; `uniqueProfiles` in `test_app.cpp`), `app.view_edges`
(a large body's picks), `app.sketch_entity_batch`,
`tools/ui-sketch-set-aside-test.sh` (a small sketch set aside and shown
again and a double-clicked feature's highlight, with
`MITCAD_TEST_DENSE_LEAST=1`), `app.dense_preview_meshes`,
`core/model-tests/features-patterns/src/previewed_tool_6402_tests.rs`.
