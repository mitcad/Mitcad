<!-- SPDX-License-Identifier: MIT -->
# Edit Study: bodies taken off a study (mitcad#7014)

A body that Edit Study takes off a study goes with the settings the study has
for that body: its study material, a mesh size on the whole body, its
plasticity, its law in a drop study, a beam or a shell, a thermal condition of
the whole body, a bolt, a kept body and an aircraft's part. OK is one undo step
that brings all of it back.

- **The note under Bodies** names them before OK: "OK also takes these settings
  off the study:", then a line for each body ("Lid: study material, mesh
  size"), six bodies at most and how many more. It is empty, and has no row,
  while no setting goes. It is asked at each change of Bodies with the query
  `simulation_bodies_off` (*Simulation studies: bodies taken off a study* in
  `core/model-api/src/reference/simulation.md`) for the bodies OK would give:
  with none picked, every shown body.
- **OK** sends the name and the bodies as before; the model takes the settings
  off (`core/model/src/simulation/bodies_off.rs`).
- Supports, loads, contacts and mesh sizes on faces, edges and vertices stay.
  They follow the design by their names, and Check says what a study no longer
  finds.
- **Log lines:** "Simulation study settings to go: none" or the note's lines
  joined with " | "; "Simulation study settings not read: …" when the query is
  refused, which leaves the note empty.
- **Tests:** app.ui-windows-simulate-bodies-off and
  app.ui-macos-simulate-bodies-off, on Linux
  `tools/ui-simulate-bodies-off-test.sh`, with the shared steps
  `tools/ui-scripts/simulate-bodies-off.mitcad-ui`;
  `simulation_bodies_off_7014_tests` and `bodies_off_tests` for the model.
