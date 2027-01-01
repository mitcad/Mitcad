<!-- SPDX-License-Identifier: MIT -->
# Simulate: results shown and hidden, the standing color bar and steady panels (mitcad#8158)

GitHub mitcad/Mitcad#2162. The eyes and the results that follow the current
study are in [COMMANDS.md](../COMMANDS.md#simulation-results-a-show-eye-on-each-study-mitcad5924).

## The commands of the Results group

| Command | Id | Does |
|---|---|---|
| **Show Results** / **Hide Results** | `simulate.hide_results` | the current study's eye as a command, named by what it does now; no default key |
| **Mesh Edges**, checked | `simulate.mesh_edges` | Results' Mesh Edges on the results in the view; not for a member's diagram, a flow study's picture or Show Mesh |
| **Supports and Loads**, checked | `simulate.supports_loads` | the study's supports and loads: over the results as Results' own row does, over Show Mesh's mesh, or alone; disabled for a study without any, as a thermal one, whose conditions have no symbols |

- The id is from when the command only hid the results: a key a user gave it
  stays. `MainWindow::toggleSimulationResults` runs `simulationStudyEye` or
  `hideSimulationResults`.
- `MainWindow::syncSimulationResultActions`, called by `updateActions` and after
  each change, sets the name, the icon and the check marks, so that the toolbar,
  the view's context menu, the command search and a key agree. A study row's
  menu in the Browser has Show Results / Hide Results as its eye, and **Results**
  for the panel.
- Show Results is enabled when the eye has something to show
  (`SimulationNeed::ResultsToShow`): results, load steps so far, or a mesh.
- **Hiding takes the symbols too.** Hide Results and an eye turned off hide the
  study's supports and loads with its results
  (`m_simulationSymbolsHidden`). Show Results, the eye and Supports and Loads
  bring them back; a support's or a load's open panel draws them meanwhile. Hide
  Mesh takes only the mesh. What the study showed last is kept
  (`m_simulationDisplays`) and shown again.
- All of it is view state of the session: no model command, no undo step.

## Results opened again

- A value that the model was too busy to read stays unread
  (`CommandSession::m_unanswered`) and is read before the preview, not marked as a
  mistake: Bands said so with a valid 0 or 8 in it.
- **Bands** takes 0 to 64 (`simulate/ColorBands.hpp`). Another number is an error
  in the panel; -1 used to be taken as 0 without a word. Its arrows stop at 0.

## The standing color bar

- Its card says the result, the load case and the study under each other
  (`LegendText::heading`), the footer and the notice wrapped (`tallText` in
  `simulate/ReportPicture.cpp`). *Load case: Load case 1* is the case of a study
  that has none set up; *Study:* names the study. The bar that lies is as before.
- A left drag moves it (`SimulationLegend`, as the measurement readout's card).
  It is kept off the other cards and in the view (`nearestPlace`,
  `view/ViewLabelPlace.*`) and keeps its place until the window is closed. When
  the free room changes, the bar is fitted again.

## Cards that stay

The cards at the view's upper right are laid out as if the message band's row
were taken (`FloatingLayout::layoutCards`), so that a message that comes or goes
changes neither their height nor their place. Beside the cube or below it is
decided with a margin (`cardBesideCube` in `framework/CubeNest.hpp`): a line that
a preview adds or takes away does not move the card. The Browser's column and the
navigation bar still use the row while it is free (mitcad#3203).

## The report's tables

- The model's page has the mesh in two tables, **Mesh size** and **Mesh quality**,
  each with the body. Only a cell with a word of more than 20 letters may be
  parted anywhere (`.long`).
- `ReportPages::fitTables` lays tables out by whole words: a column is as wide as
  its widest value, a decimal point is no place for a line's end. A table that is
  then too wide gets its long names parted and smaller letters; words are broken
  only when nothing else keeps a column on the paper.

Logged: `Simulation results command: Hide Results`, `Simulation supports and loads
of Static1: on`, `Simulation legend dragged to 420,180`, `Simulation color bar at
480,330` (the window's place, for the UI tests).

Tests: `cubeNestTests`, `viewLabelPlaceTests`, `reportPictureTests`,
`reportPagesTests` (app.unit); `tools/ui-simulate-overlays-test.sh`,
`tools/ui-simulate-result-eyes-test.sh`, `tools/ui-hide-show-key-test.sh`.
