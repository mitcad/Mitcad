# The Simulate workspace

The Simulate workspace's UI on the simulation line: its tabs, the color
roles of its results and glyphs, the charts in its panels and its Browser
rows. These details were written into the UI conventions on the simulation
line before the shared UI standard (`docs/ui-conventions.md`, `docs/ui/`,
`docs/ui-reference/`) replaced that page; they are kept here, as the
product's own description, until the line's merge into dev brings them to
the standard by an owner-approved standards change. The standard governs
where it speaks; this page names the Simulate workspace's choices within it.
The user's description is the User Guide's
[Simulation](../../docs/user-guide/simulation.md) chapter; the commands are in
[the API reference](../../core/model-api/src/reference/simulation.md).

## The workspace and its study type tabs

The workspace of analysis (mitcad#1335; its own workspace, right after
Design in the workspace selector's list, since mitcad#5712, a Simulate tab
in the Design workspace before). Its entry in the selector's list reads
"Static · Modal · Buckling · Thermal · Thermal Stress · Nonlinear ·
Fatigue · Drop Test · Vibration · Topology · Print Strength · Aircraft ·
Propeller · Wind Turbine · Fan · Pump · External Flow" (and "· Loudspeaker" with `--experimental`);
it opens on Static, or on the study type used last.

- **A tab per study type**: **Static**, **Modal**, **Buckling**,
  **Thermal**, **Thermal Stress**, **Nonlinear**, **Topology**, **Print
  Strength** (mitcad#5986), named as the study types are
  (`SIMULATE_STATIC` … `SIMULATE_TOPOLOGY`, `SIMULATE_PRINT_STRENGTH` in
  `app/resources/layout/default.json`, `MainWindowSimulate.cpp`). New
  Study makes a study of the shown tab's type, offering its next free
  name (mitcad#5947).
- **Each tab holds everything its type needs from start to end**:
  **Study** (New Study makes a study of the tab's type), **Materials**,
  the conditions its type takes (Static and the others: **Supports**,
  **Loads**; Thermal: **Thermal**), **Contacts**, **Mesh**, **Solve**,
  **Results** with the report.
- **The flow studies' tabs** (mitcad#6074): **Aircraft**,
  **Propeller**, **Wind Turbine** (mitcad#8139,
  [its notes](../command-notes/simulate-wind-turbine.md)), **Fan** (mitcad#8138,
  [its notes](../command-notes/simulate-fan.md)), **Pump**, **External Flow** (`SIMULATE_AERODYNAMICS` …
  `SIMULATE_AIRFLOW`), after the strength types. Three groups: **Study**
  (New Study, the type's settings, Design Parameters), **Solve** (Check,
  Solve, Parameter Range) and **Results** (the type's Results, Keep Result,
  Compare Results, the report). No Materials, Supports, Loads, Contacts or
  Mesh: they have none.
- **The loudspeaker study's tab** (mitcad#7998), only with `--experimental`
  ([experimental.md](../../docs/experimental.md)): **Loudspeaker**
  (`SIMULATE_LOUDSPEAKER`), the last one. **Study** (New Study, Drivers, Box,
  Loudspeaker Settings, Design Parameters), **Crossover** (Crossover, Fit to
  Target), **Solve** (Check, Solve, Parameter Range) and **Results**
  (Loudspeaker Results, Keep Result, Compare Results, Save Response, the
  report). No Materials, Contacts or Mesh: the walls take their bodies' own
  materials and count as glued, and the study meshes by itself. Its Box
  Response needs no solve
  ([its notes](../command-notes/simulate-loudspeaker.md)).
- **The fatigue study's tab** (mitcad#6150): **Fatigue**
  (`SIMULATE_FATIGUE`), after Nonlinear. **Study** (New Study, Load Cycles,
  Fatigue Settings), **Solve** and **Results**: the study repeats a static
  study's loads and has no bodies, supports, loads or mesh of its own.
- **The drop study's tab** (mitcad#7011, decided 26.12.2026): **Drop
  Test** (`SIMULATE_DROP`), after Fatigue. **Study** (New Study, Drop Test),
  **Materials**, **Supports**, **Contacts**, **Mesh**, **Solve** and
  **Results** (Drop Test Results); no Loads, which it does not take. One
  panel, **Drop Test**, sets a fall or a knock. What was picked hits first, and a
  direction is the alternative. After Solve the highest stress of the whole
  time is in the view. The charts of the forces and the decelerations are in
  Drop Test Results, the energies folded under them, and a slider with **Play**
  under the view plays the motion
  ([its notes](../command-notes/drop.md)).
- **The vibration study's tab** (mitcad#6852): **Vibration**
  (`SIMULATE_VIBRATION`), after Drop Test. A whole tab, as Modal's: **Study** has
  Shaking and Frequencies and Damping beside New Study, and **Loads** only those
  that can swing.
- **Second places**: a command on several of these tabs has its home on
  the first (Static's) and second places (repeats) on the others.
- **The Browser**: a study's conditions are its rows in the Browser's
  **Simulation Studies** folder; selecting a study there shows its type's
  tab. The study's glyphs are drawn while the workspace is shown.

## Color roles

The roles are in the role table (`app/framework/Theme.cpp`), light / dark
where they differ.

| Roles | Values | Use |
|---|---|---|
| `SimulationLow`, `SimulationMid`, `SimulationHigh` | #2b4fa8 / #6f8fe0, #2aa7a7 / #4fc9c9, #8e24aa / #ce6fdd | Simulation results (mitcad#1335): a continuous scale from the lowest value (blue) through teal to the highest (violet), by the view's background, with the legend in the Results panel; none of the status hues, so a high stress never reads as an error. Show Mesh colors elements by their quality on the same scale (blue poor, violet regular) with the element edges in the bodies' `Edge`; the markers of the lowest and highest values are dots in `SimulationLow` and `SimulationHigh` (the worst elements' in `SimulationHigh`) with a label each (mitcad#3352). The surface shows the scale's colors as the legend has them, unlit, so that a place can be read off the legend; its sharp edges are drawn in `Edge` to keep its shape seen (mitcad#6074). What is not on the scale (an external flow's bodies with Flow speed, a topology study's shape) is lit. |
| `SimulationSupport`, `SimulationLoad`, `SimulationContactA`, `SimulationContactB` | #3949ab / #8c9eff, #e8590c / #ff9a5c, #00838f / #4dd0e1, #7b1fa2 / #ce93d8 | A study's glyphs in the Simulate workspace (mitcad#3881, mitcad#5712): the supports' symbols (small cones standing on the surface, a fixed support's with a bar across its base) and their edges in indigo; the loads' arrows (scaled to their values, a moment's with two heads, a rotation's turning about its axis) and a pressure's faces hatched in orange; a contact's first side tinted cyan and its second purple. By the view's background, lighter on a dark one; none of the status hues and apart from the results' scale, which hides the glyphs while it is shown, unless Supports and Loads (Results' row or the command) draws the supports and loads over it (mitcad#6728, mitcad#8158). With Preferences' Simulation Glyphs on Shaded they are lit cones and arrows in the same roles. |
| `SimulationGreen`, `SimulationYellow`, `SimulationOrange`, `SimulationRed` | #2f9e44, #f2cc2e, #f08a24, #d42a2a | Results' **Traffic Palette** (mitcad#6728, key `green_to_red`), from the lowest value to the highest, the same on either background; from red to green for a quantity whose low values are the bad ones, so that red is always the end to mind (mitcad#6725, `simulate::lowIsWorse`: a safety factor, a life, the lift left before the stall). Everything drawn on the scale takes its colors from `ResultsMesh::scaleColors`. An exception to the rule that the status hues say a status: the user chooses this palette, the legend with its values is always beside it, and no other part of the interface uses the roles. The default palette stays off the status hues. |
| `SimulationThermal0` to `SimulationThermal4` | #1c1050, #7a1a8c, #d6404f, #f79a24, #fff2b3 | Results' Palette **Thermal** (mitcad#6728), as a thermal camera shows heat: lighter at every step from the lowest value to the highest, so that it reads without its hues. Its red and orange are an exception to the status hues' rule, as the Traffic Palette's are. |
| `SimulationRainbow0` to `SimulationRainbow4` | #2447d6, #22c1dc, #2fb344, #f2d22e, #d92b2b | Results' **Rainbow Palette** (mitcad#7830, key `rainbow`): blue, cyan, green, yellow, red from the lowest value to the highest, the same on either background. The same exception to the status hues' rule. |
| `SimulationViridis0` to `SimulationViridis4` | #440154, #3b528b, #21918c, #5ec962, #fde725 | Results' **Purple to Yellow Palette** (mitcad#7830, key `viridis`), the published Viridis colors: lighter at every step, so that it reads without its hues; the same on either background. |
| `SimulationMember` | #455a64 / #b0bec5 | A study's beams and shells among its glyphs (mitcad#4809): a beam's line between its ends and a shell's outline on its mid-surface, drawn wide in a blue gray over the body it stands for. Gray enough to read as none of the glyphs' hues nor a status hue; lighter on a dark view background; hidden with the other glyphs while results are shown. |

**A flow study's picture** (mitcad#6074; `FlowScene.hpp`,
`view/FlowSceneOverlay.cpp`) uses no roles of its own: arrows and marked
points in `SimulationLoad`; a direction an arrow is compared with as a dashed
line without a head in `Edge`; lines in `SimulationMember`, or on the results'
scale when they carry a value; all unlit. They are drawn over the bodies, and
end where the rows at the top of the view and the cards along its bottom
begin, as an external flow's section does. The captions and the legend card say in
words what each arrow is, so that none is told by its color.

An external flow study's picture (mitcad#6076) uses the same roles: the flow's arrow
and the moving dots in `SimulationLoad`; the ground's grid, the
plain streamlines and the plain vortices in `SimulationMember`; with Flow speed
the streamlines, the see-through vortices and a section on the results' scale
while the bodies are drawn in `Body`. One quantity has the colors at a time, and
the one legend is its. Arrowheads on the streamlines have their line's color and
opacity.

A path that a chart is read along, in the results of any study, is a wider line in
`SimulationLoad` with a ring at its start (mitcad#8145,
[its notes](../command-notes/simulate-airflow-curves.md)). It moves with the
deformed bodies.

## Labels and the legend

A label in the view (mitcad#6074; `view/ViewLabels.*`: the lowest and the
highest value, a probe, the reading under the pointer
([its notes](../command-notes/simulate-results-reading.md)), the caption of an
arrow or a marked point) is a small
card in the application's font and theme colors, over the bodies and the
arrows, beside the point it names. `view/ViewLabelPlace.*` chooses its side:
beyond the end of its arrow, or right of a point; another side where it would
cover an earlier label or the legend or leave the free part of the view, and
where labels crowd at one point, over or under those beside it. The
sides are chosen again where the camera comes to rest; while it moves the
labels go with their points. An arrow whose head is on a body has its caption
at the tail (`FlowArrow::captionAtTail`). Do not write text into the view with
OCCT's own text: it has another font and is hidden by what is before it.

The point a label names has its mark with it (`ViewLabel::mark`): a flat dot at
the lowest and the highest value, a worst element, a center of gravity and a
section's nose; a ring at a probe and at a place compared with a dot. Each has
a thin edge in the window's color, so that it is told from a surface of its own
color, and is drawn whole over the bodies, as its label is. A mark on the far
side of a body is therefore seen through it. Do not draw one with OCCT's own
markers: the surface it lies on cuts them in half, and the small ones are hollow.
The dots that move along an external flow's lines are the same flat dots, smaller, but
hidden behind the bodies, as the lines are.

The legend card (`view/SimulationResultsOverlay.cpp`) is in the view's lower
left corner, right of the Browser's rows where they reach down to it, and above
the navigation bar where that is there. A bar that stands says the result, the load
case and the study under each other and can be dragged; it stays clear of the cards
and in the view (mitcad#8158,
[its notes](../command-notes/simulate-results-shown.md)).

A report's picture and its PDF and SVG (mitcad#6974, `ReportPicture.*`) draw the
same cards and marks over the shape, the legend's with values between its ends,
in the corner, at the size and in the orientation the user chose
([the note](../command-notes/simulate-report-pictures.md)).

## Tables in panels

A table in a panel (mitcad#6123: a flow study's numbers, its kept results
side by side) is a note row's table (`InputNote::table`,
`app/framework/NoteTable.hpp`), under the note's text and notice and over
its chart.

- **Read only**: the line's name at the left, always in sight, then a cell
  for each column; more columns than the panel is wide scroll sideways,
  the names staying.
- **Colors are the chrome's own**, those of any list in a panel: none for a
  value that is high, low or best.
- **A line to mind** (a setting that differs between the results) has its
  name in bold and says why in its tooltip; the note's notice above the
  table names it too. The log line has "≠" before it.
- **Decimals** (mitcad#6998): where each column holds numbers of one unit,
  named in its heading (`NoteTable::decimalAxis`: the force over the
  movement), they stand on the column's decimal axis in tabular digits, each
  with its own decimals, and the column is as wide as that takes
  (`browser/DecimalAlignDelegate`). A column whose unit changes by line has no
  such axis: its cells end at the column's right edge.
- **Size**: as high as its lines, at most fourteen in sight.
- **A line that is about something in the view** (a support of the
  reactions, mitcad#6149) highlights it while the pointer or the arrow keys
  are on the line (`InputNote::lineHover`); the other lines highlight
  nothing. While a job computes the model it waits for the job's end, and
  only the line under the pointer then is highlighted (mitcad#8087).
- **For the screen readers** the table's accessible text is its log line,
  "Result 1 | Now; Pitch: 150 mm | 120 mm; …".

## The ground of a flight

A test flight and a flight mode (mitcad#6077, `app/view/FlightView.cpp`) take
no color role of their own: the ground's lines, the horizon and the aircraft's
shadow are the view background's own color mixed toward white on a dark
background and toward black on a light one, as the layout grid's lines are,
the wider grids and the horizon a little stronger. They are drawn in the
layout grid's layer, behind every body.

## Charts in panels

A chart of values in a panel (mitcad#3354: the Simulate workspace's
Load–Displacement curve) is a note row's chart (`InputNote::chart`,
`app/framework/NoteChart.hpp`), drawn under the note's text in the chrome,
not in the 3D view, and never in place of the values: the note's lines
list them too, for reading and for the screen readers (the chart's
accessible name is its log line).

- **Colors are the chrome's neutral roles:** the grid in `Line`, the axes,
  their numbers and their titles in `TextSecondary`, the curve and its
  points in `Text`. No status hue (a high value is no error), not the
  accent (the curve is data, not what is chosen), no color of its own; it
  follows the light and dark palettes as the panel does.
- **Axes:** both start at zero (or below it, for negative values) and end
  at a round tick past the highest value; at most six ticks each, in steps
  of 1, 2 or 5 times a power of ten, their numbers with as few decimals as
  the step needs. Each axis' title names its quantity and its unit in the
  design's units (`Displacement (mm)`, `Load (%)`): the y axis' over the
  plot at the left, the x axis' under its numbers at the right.
- **The curve:** its points in order, joined by straight lines (1.5 px,
  round joins) and each marked by a filled dot, so that the steps read
  apart from the lines between them.
- **Several curves** (mitcad#6123: kept results beside the present one,
  `NoteChart::series`): told apart by their dashes, not by color, each named
  in a legend under the plot; without dots, but a ring at the point the
  numbers are of. At most six; the note says when there are more. The
  probes of a thermal study over time (mitcad#6152) are curves of the same
  kind, over a table of every kept time.
- **A named point** (mitcad#6852: a vibration's peaks, each by its mode,
  `NoteChartSeries::markNames`): the name beside its ring in the text's color,
  over it when there is room, else beside or under it; left out where it would
  cover another ring or name. The table under the chart names them all.
- **A turned axis and gaps** (mitcad#8145): a pressure coefficient's axis has its
  lowest value on top (`NoteChart::yTurned`), as is usual for a wing's section;
  its numbers are the true ones. A curve breaks where there is no value
  (`NoteChart::gaps`).
- **Measured points** (mitcad#6862: a rubber's tensile test under the law
  fitted to it): a curve with marks and no line, drawn as rings, its legend
  sample a ring.
- **Size:** the row's width and a fixed height (170 px at the default
  sizes, growing with Text size and Icon size); never wider than the panel.

## A study's rows in the Browser

**A simulation study's eye** (mitcad#5924): each row under Simulation
Studies has the Browser's Show eye, in the place every eye has, drawn as
the others. It says whether the study's results are in the view, not
whether the study is shown: at most one study's eye is on (the view shows
one study's results at a time), an eye turned on turns the one that was on
off, and the eyes follow what the view shows whatever put it there
(Results, Show Mesh, a tab change). A study without results shows its mesh,
and a nonlinear one that is being solved its last kept load step
(mitcad#6969, `app/command-notes/simulation-steps-so-far.md`). A study whose eye is off is not a
hidden row: its name keeps `Text` and its icon stays whole. Its tooltip is
"Show the study's results" or "Hide the study's results". Study rows take
no part in an eye swipe: a swipe neither starts from nor passes over them.

**A study's material rows** (mitcad#5925): under each study a row per
body, "Body1: Steel", with the material icon, names the material the study
uses for it. A material the study sets instead of the body's own (an
override) is marked in words in the row's name, "Body1: Aluminum (study's
own)", not by a color or a badge: the override is no problem and no
warning, and a word reads the same in both themes and to a screen reader.
The row's tooltip says it whole ("Body1 uses Aluminum in this study only;
its own material, Steel, stays"). The rows have no eye; **Edit** opens
Study Material on the body, **Use Body's Own Material** removes the
override. A flow study has no material rows: it uses none.

**A flow study's kept results** (mitcad#6123): under the study a row for
each, by its name, with the Keep Result icon and no eye (a kept result has
numbers and curves, no picture). A double-click opens Compare Results on it;
its menu has Compare Results, Use These Values and Delete.

**A study's load cases** (mitcad#6149): after the loads a row for each, by its
name with its loads and their factors ("Limit: Force1 × 1.5"), a factor of 1
left out, with the Load Cases icon and no eye. A double-click or **Edit** opens
Load Cases on it, **Delete** takes it out of the study; its loads stay.

## Elastic supports, point masses, liquids and areas

mitcad#6151; the commands are in [`app/COMMANDS.md`](../COMMANDS.md), "The
Simulate workspace: elastic supports, point masses, liquids and areas".

- **Menu rows, not buttons**: Elastic Support and Point Mass are used less
  than the supports and loads with buttons, and every Simulate tab keeps its
  labels in a window 1024 pixels wide.
- **A liquid and an area are rows of the panels that exist**, not commands
  of their own: a liquid is a pressure, an area a place a force acts.
- **Glyphs** keep the roles of supports and loads: an elastic support is a
  spring in the supports' color; a point mass, its lines and an area's
  hatching are in the loads'.
