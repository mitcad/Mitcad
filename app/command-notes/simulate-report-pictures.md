<!-- SPDX-License-Identifier: MIT -->
# Simulate: the report's pictures and the results' display from the view (mitcad#6974)

Add View to Report, Save Report… and Clear Report Views are described in
[COMMANDS-2.md](../COMMANDS-2.md#the-simulate-workspace-the-reports-views-mitcad5179);
the report's page in [the API reference](../../core/model-api/src/reference/simulation.md).

## What a picture has

**Add View to Report** (`simulate.add_report_view`) opens a panel
(`MainWindow::simulationAddReportViewCommand`,
`simulate/MainWindowSimulateReport.cpp`); OK takes the picture.

| Row (section Include) | Id | Does |
|---|---|---|
| Mesh Edges | `mesh_edges` | the edges of the mesh's elements, whether the view draws them or not; not offered for a member's diagram or a flow study |
| Color Bar | `color_bar` | the legend's card with values between its ends |
| Corner | `bar_corner` | the picture's corner it stands in, Lower Left at first; shown with Color Bar |
| Size (%) | `bar_size` | 50 to 300, 100 as in the view; shown with Color Bar |
| Min and Max | `min_max` | the marks of the lowest and highest values, or Show Mesh's worst elements |
| Value Table | `value_table` | under the picture in the report, not in it |

- **Kept** in the settings (`simulate/report/`, on this computer) with OK, only
  the rows that were offered (`simulate::keepReportInclude`). A choice never
  made is as the view is, with the color bar and without the table. Save Report…
  and Print Report… with no view chosen follow the same choices.
- **Values on the color bar**: one per band, at its middle, or five evenly
  spaced over smooth colors (`simulate::scaleTicks`). The bar grows for them, and
  where many bands still leave no room every second or third number is written.
  The legend card in the view has none.
- **Value table**: the lowest and highest values, those inside the bodies or
  behind a section that the picture does not show, and the probes'
  (`simulate::reportValues`; `simulation_report`'s `values` of a picture).
- **How it is made** (`simulate/ReportPicture.*`,
  `OcctViewer::simulationReportPicture`): the view is rendered at 1200 × 800
  without its legend and labels, once with the lines and once without; both are
  drawn over it by one routine, for the report's picture and for the files. A
  moving shape is taken where it is, or fully deformed when Mesh Edges has to be
  added to it.

## A view as a PDF and an SVG

Save Report… has two more file types, **Web page, and each view as PDF and SVG**
and **PDF document, and each view as PDF and SVG**. They write
`<report>-view-1.pdf` and `.svg` and so on beside the report, the size of the
picture and nothing around it. The shaded surface is an image at the picture's
resolution; the lines, the marks, the labels and the color bar are drawings and
texts. Files of those names that are there are replaced only after a question.
The lines are those the shape does not hide (`simulate::visibleLines`: each is
compared pixel by pixel with the nearest surface). A flow study's arrows and
lines, supports and loads, iso-surfaces and the undeformed outline are part of
the image.

## The view's context menu

While results are shown and no command runs, the 3D view's context menu has
**Hide Results** (`simulate.hide_results`) and, for results of a solid mesh,
**Mesh Edges**, checked while they are drawn
(`MainWindow::addSimulationResultEntries`, `toggleSimulationMeshEdges`). It
changes what the study shows, as Results' own row does: the panel and the
study's eye bring the same back, and a moving shape keeps moving. Without
results the menu has neither.

Logged: `Simulation report view panel: Static1, color bar lower_left 100%, min
and max`, `Simulation report picture of Static1: mesh edges, color bar
upper_right 150%, min and max, value table; 812 line(s) seen, 3 label(s), 5
value(s) on the color bar, 3 in the table` (or `the shape alone`), `Simulation
report views saved: 2 as PDF and SVG`, `Simulation mesh edges of Static1: on`.

Tests: `reportPictureTests` (app.unit); `tools/ui-simulate-test.sh` and the
Windows and macOS runs of `tools/ui-scripts/simulate.mitcad-ui`; the page's
table in `core/model-api/src/simulation_report.rs`.
