<!-- SPDX-License-Identifier: MIT -->
# Simulate: a result along a path, and an external flow's streamline look and section chart (mitcad#8145)

The panels are **External Flow Results** (`simulate.airflow_results`,
[COMMANDS.md](../COMMANDS.md#the-simulate-workspace-external-flow-mitcad6076-mitcad7164))
and, for the path, **Results** (`simulate.results`) of the static, nonlinear,
thermal, thermal stress, modal and buckling studies too; the queries are in
[the API reference](../../core/model-api/src/reference/simulation.md), "Simulation:
curves around a section and along a path".

## Rows

| Row | Id | Does |
|---|---|---|
| Thickness | `thickness` | the streamlines' width, 0.5 to 6 on the slider, 1.5 at first; the screen's pixels, as the view's other lines |
| Opacity % | `opacity` | 100 at first |
| Arrows | `arrows` | arrowheads along the lines, off at first |
| Path | `path` | edges and sketch curves that meet end to end; under the probes, as the panel's first selection row takes the clicks when it opens |
| Pressure around the section | `section_curve` | the chart while Section is on |
| Along the path | `path_curve` | the chart while Path has a pick |

The first three are shown while Streamlines is on; Results has the last row and
its chart only. All of them are in the study's
display (`MainWindow::m_simulationDisplays`), the path as the query's items, so
the panel opens again with them, and the study's eye, a tab change and Undo draw
the same picture.

## The lines and their arrowheads

- `simulate::airflowLineLook` (`simulate/AirflowCurves.cpp`) makes
  `FlowScene::look` from the display. Other flow studies keep the usual look.
- **Heads are made for the camera at rest** (`OcctViewer::placeFlowHeads`,
  `view/FlowSceneOverlay.cpp`), called for a new scene and from `logCamera`.
  While the camera moves they go with the scene. `simulate::flowHeads` places
  them by pixels: `flowHeadSize(width).spacing` apart on a line, one in the middle
  of a shorter line, and never nearer than half of it to another line's head. So
  their number is bounded by the view, not by the number of lines.
- **See-through lines** are blended in OCCT's opaque pass (`view/BlendInPlace.hpp`)
  with the opacity in each vertex' color, so that the hue stays the legend's.
  Where the view draws wide lines as quads (a core profile, OCCT patch 1840), each
  piece reaches half its width beyond its ends and would be blended twice there:
  `simulate::flowPieces` lays the pieces short by as much, also for the camera at
  rest.
- Logs: "Simulation scene: ExternalFlow1 1 arrows [Flow 1 m/s], 40 lines, 1
  marks [Start], width 3, opacity 40 %, arrowheads, path of 24 points" (only what
  is not usual) and "Simulation arrowheads: ExternalFlow1 120, 94 px apart".

## The two charts

- `MainWindow::airflowCurveAnswers` asks the queries by the display;
  `showAirflow` keeps the answers of the picture it shows
  (`m_airflowCurves`), and the panel's two notes read them. What a query refuses
  (curves that do not meet) stands in the chart's place as a warning; the picture
  is drawn all the same.
- They stand under the shared chart and right over the warnings
  (`FlowResults::charts`), so "Not checked at this speed and size" is under them.
- `simulate::airflowSectionCurve`: negative values on top (`NoteChart::yTurned`,
  the axis has the true values), two curves a body, at most three bodies; the
  note says when there are more. `simulate::airflowPathCurve`: in the design's
  units. Both break where there is no value (`NoteChart::gaps`).
- A note that reads the model is drawn again when only its chart changed
  (`CommandSession::refreshRowNotes` compares the chart's log line too).
- **Report**: `MainWindow::simulationReportCharts` puts the charts after the study's
  pictures, by its display, as images drawn by the panel's own chart
  (`noteChartImage`, `framework/NoteRow.hpp`) in the light colors. Logs
  "Simulation report chart of ExternalFlow1: …".

## The path in every study's results

- **One of each**: the query `simulation_path_curve`, the row
  (`simulate::pathInput`, `PickedProbes.cpp`), the chart (`simulate::pathCurve`)
  and the mark (`simulate::markPath`, both in `PathCurve.cpp`). The two panels
  only name the result and its unit, `simulate::airflowPathCurve` for the flow
  and `MainWindow::simulationPathChart` for the others.
- `MainWindow::simulationFieldMesh` asks for the path of the picture it makes
  (`simulationPathCurve`, kept in `m_simulationPath`), so that the study's eye, a
  tab change and the mesh's edges have it too. The display holds it as `path`,
  which is no field of `simulation_field`: whoever asks that query with a display
  takes it out first.
- **The values are the probes'**: the model reads both with the same code
  (`simulation.rs`, `FieldQuery::along`), so they cannot differ.
- **Unavailable** for a contact's quantities and a member's diagram
  (`hasPathValues`): the row is off with the reason in its tooltip, the pick
  stays, and the chart is back with the next result that has values.
- **Moving**: the answer's `drawn` points are the path at the drawn scale, its
  `points` at rest (`FlowScene::pathAtRest`). `ModeAnimation::frame` moves the
  path and its start between them (`FlowScene::movePath`). Animate Steps has each
  step's own; Animate over Time does not deform. The chart stays the chosen load
  step's or time's while they run.

## Tests

`simulation::airflow_tests` (core.model), `simulation_path_8145_tests`
(core/model-tests/analysis), `cli.simulation_airflow`,
`cli.simulation_glyphs_sections`, `flow_study`, `simulation_results` and
`mode_shapes` (app.unit), `tools/ui-simulate-airflow-test.sh` and
`tools/ui-simulate-overlays-test.sh`.
