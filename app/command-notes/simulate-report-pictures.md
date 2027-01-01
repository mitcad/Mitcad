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
| Orientation | `orientation` | Horizontal or Vertical, the view's at first; shown with Color Bar (mitcad#7830) |
| Separate Color Bar | `separate_bar` | off at first: a view's own PDF and SVG have the model without its bar, and the bar has files of its own; shown with Color Bar (mitcad#7830) |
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
- **A bar that stands** (mitcad#7830, `simulate::fitLegend`, `roundTicks`): its
  high end at the top, both ends' values, and between them round values at their
  true places (`ScaleSpan`), as many as fit without touching. A range so small
  that its ends would read alike has more digits; one value alone is written
  once. The view's card has the values too, and is at most 60 % of the view's
  free height (`view/SimulationResultsOverlay.cpp`). In the view it can be dragged,
  and its texts are under each other
  ([the note](simulate-results-shown.md#the-standing-color-bar)).
- **The palette's name** is not on the bar: the caption under the picture has it
  when it is not the default (`LegendText::palette`, `legendWords`).
- **Value table**: the lowest and highest values, those inside the bodies or
  behind a section that the picture does not show, and the probes'
  (`simulate::reportValues`; `simulation_report`'s `values` of a picture).
- **How it is made** (`simulate/ReportPicture.*`,
  `OcctViewer::simulationReportPicture`): the view is rendered in its own
  proportions, 1200 pixels on the longer side (`reportPictureSize`; a fixed 3:2
  cut a wide view's sides), without its legend and labels: whole for the web
  page, and without what a page draws for the rest. One routine draws the rest
  over it (`drawPicture`), for the report's picture, the report's pages and the files. A
  moving shape is taken where it is, or fully deformed when Mesh Edges has to be
  added to it.

## A view as a PDF and an SVG

Save Report… has two more file types, **Web page, and each view as PDF and SVG**
and **PDF document, and each view as PDF and SVG**. They write
`<report>-view-1.pdf` and `.svg` and so on beside the report, the size of the
picture and nothing around it. The colored faces, the lines, the marks, the
labels and the color bar are drawings and texts. With Separate Color Bar the two
have the model alone, and `<report>-view-1-color-bar.pdf` and `.svg` the bar
(`writeBarPdf`, `writeBarSvg`), in its orientation and size. Files of those
names that are there, the bars' too, are counted in one question and replaced only
after Yes; No writes none of them.
The lines are those the shape does not hide (`simulate::visibleLines`: each is
compared pixel by pixel with the nearest surface).

**The faces** (`simulate::visibleFaces`, mitcad#7830): the triangles that pixels
of the depth picture see, drawn from the back to the front, with those that go
through each other cut. Each is parted into flat strips along its colors'
change, a step of the palette too small to see (`kColorStep`), which gives bands
their straight borders; a line of 1.5 pixels in a patch's own color closes the
seam to the next, where the background would show as faint lines (`kSeam`; a
body's outline is 0.75 pixels wider for it). Their colors are the view's (`ResultsMesh::surfaceColors`).

**What stays an image** in these files and in the PDF report: the scene behind
the bodies (`ReportPicture::surface`); before them what is drawn over the
results, supports and loads, iso-surfaces, the undeformed outline and a flow's
arrows and lines (`ReportPicture::before`, clear elsewhere); and bodies that are lit
rather than colored by value (a topology study's, an external flow's with Flow
speed). The web page has each picture whole as a PNG.

## The report's pages

`simulate::ReportPages` (`simulate/ReportPages.*`, mitcad#7830) lays the model's
HTML page out for a paper: Save Report…'s PDF (`writeReportPdf`, A4 with 15 mm
margins) and Print Report… (the printer's paper, laid out again after the dialog).

- A picture is a drawing in the text (`ReportFigures`), as large as the page's
  width and height allow with its caption, in its own proportions; its smallest
  text stays legible.
- A table's lines end between words, never inside a word of a heading or a value
  (mitcad#8158, [the note](simulate-results-shown.md#the-reports-tables)). One wider
  than the page has its long names parted, and only when that is not enough
  smaller letters. Its headings (`<thead>`) stand again on each page it
  goes on to. A value and its unit are joined by a no-break space in the model's
  page (`keep_units`, `core/model-api/src/simulation_report.rs`).
- A heading, a picture and its caption do not part over a page's end.

## The view's context menu

While results are shown or the Simulate workspace is, and no command runs, the 3D
view's context menu has those of **Show Results** or **Hide Results**
(`simulate.hide_results`), **Mesh Edges** (`simulate.mesh_edges`) and **Supports and
Loads** (`simulate.supports_loads`) that can run, the last two checked while they
are drawn (`MainWindow::addSimulationResultEntries`, `toggleSimulationOverlay`;
[the note](simulate-results-shown.md)). They
change what the study shows, as Results' own rows do: the panel and the
study's eye bring the same back, and a moving shape keeps moving.

Logged: `Simulation report view panel: Static1, color bar lower_left 100%, min
and max`, `Simulation report picture of Static1: mesh edges, color bar
upper_right 150%, min and max, value table; 812 line(s) seen, 3 label(s), 5
value(s) on the color bar, 3 in the table` (or `the shape alone`; `color bar
lower_left 100% vertical, separate color bar`), `Simulation report picture of
Static1 as drawings: 1200 x 743, 5120 color patch(es), with an image over them`,
`Simulation report pages: 3`, `Simulation report views saved: 2 as PDF and SVG`,
`Simulation report color bars saved: 1 as PDF and SVG`, `Simulation report views
not saved: 4 file(s) kept`, `Simulation mesh edges of Static1: on`.

Tests: `reportPictureTests` and `reportPagesTests` (app.unit; the second reads its
PDF pages back); `tools/ui-simulate-overlays-test.sh` (supports and loads over
the faces, a separate bar, No to replacing, printed); `tools/ui-simulate-test.sh` and the
Windows and macOS runs of `tools/ui-scripts/simulate.mitcad-ui`; the page's
table in `core/model-api/src/simulation_report.rs`.
