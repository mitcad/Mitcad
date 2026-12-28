<!-- SPDX-License-Identifier: MIT -->
# Closed flat loops of a 3D sketch as profiles (mitcad#7383)

Cloud report #2612: a triangle of a 3D sketch that leans out of its sketch
plane could not be clicked in Extrude's Profiles, though the model takes such
a loop as a profile of curves since mitcad#4223. A click inside one now picks
it in Extrude, Revolve, Sweep and Loft ([the API
reference](../../core/model-api/src/reference/sketch-3d.md#profiles-out-of-the-sketch-plane)).

- **Which inputs.** `InputDef::withSpatialLoops()`: Extrude's Profiles and
  its Sketch (a click inside a loop stands for its sketch), Revolve's and
  Sweep's Profiles, Loft's Profiles and its tangent sections. While such an
  input takes the picks the window lists the `spatial_profiles` query's rows
  beside the `profiles` query's (`MainWindow::followSpatialLoops`,
  `showProfiles`; logged `Profiles out of their sketch planes: <n>`), so the
  loops are filled, hovered, picked and listed by the pick list as regions
  are. With no command, or in any other input, they are not there:
  `m_currentProfiles`, the automatic picks and the other profile commands
  know nothing of them.
- **Behind and in front.** The nearest of the profiles under the cursor is
  taken. Extrude's rule that the Sketch's regions go before another
  sketch's leaves the loops out both ways
  (`OcctViewer::setProfilesInOwnPlanes`): it is for areas that lie on each
  other, and a loop lies in front of an area or behind it.
- **The pick** is a `SelectKind::Profile` whose name is the row's `region`.
  `SketchCurvePicks.cpp` tells it from a region of the sketch plane
  (`spatialLoopOf`, one query for each state of the model, `SketchFacts::loops`),
  and `spatialLoopEntries` (`CommandSupport.cpp`) writes the picks as one
  `profile_curves` entry. It refuses in words loops in different planes, a
  loop beside a region of the sketch plane, loops that share a curve and a
  sketch of another component. `frameOf` and `profileNormal` use the loop's
  own plane, so the arrow and the manipulators stand on it.
- **Loft**: each loop is a section of its own (`loftSectionPicks`), also two
  loops of one sketch, in the order of the clicks. A section of curves may
  have holes now, which loft as a sketch profile's do.
- **Hidden with a loop**: Profile Offset and Taper Edges, which the model does
  not do for a profile of curves. An offset typed before stays in sight and
  is refused in words, and so is Wrap Onto. The panel looks at these rules
  while a preview computes too (a drag let go, a value box closed), when the
  model cannot be asked: `spatialLoopOf` then answers as it last read the
  sketch (`CommandContext::lastSpatialLoops`, `modelBusy`). A new rule for a
  row asks through it, never with a query of its own.
- **A curve of a loop** clicked instead says so: `This curve of 3DSketch1
  bounds a profile out of its sketch plane: click inside the profile.`
  (`profileCurveRefusal`). Curves of an open or nonplanar outline keep the
  refusal they had.
- **Editing**: `spatialLoopItems` asks the query which loops the saved
  `profile_curves` take; a profile it gives none for (curves of several
  sketches, a loop that no longer closes) is shown as before.
- **Tests**: `app/tests/sketch_curve_picks.cpp` (`spatialLoopTests`, `busyLoopTests`),
  ui-spatial-loop-profiles with app.ui-windows-spatial-loop-profiles and
  app.ui-macos-spatial-loop-profiles on the shared steps
  `tools/ui-scripts/spatial-loop-profiles.mitcad-ui` (the reported case:
  a leaning triangle in front of a shown sketch's, both layouts),
  `cli.spatial_loop_profiles`.
