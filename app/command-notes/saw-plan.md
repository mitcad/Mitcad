<!-- SPDX-License-Identifier: MIT -->
# Saw plans and solids made sheet parts

Make › **Saw** (`MAKE_SAW`, after Laser) has the tools for plates cut with a
circular, table or panel saw: **Convert Solids to Sheet Parts…**
(`make.convert_sheet_parts`, also on Laser), **Saw Plan…** (`make.saw_plan`)
and the design's Cut List and Bill of Materials. A saw plan is a cut sheet
that the model lays out for straight cuts
([the API](../../core/model-api/src/reference/sheet-metal.md#saw-plans-plan_saw_cuts-saw_plan-and-search_saw_savings));
its tools are the Cut Sheet tab's **Saw Plan** group, **Edit Saw Plan…**
(`cut_sheet.saw_edit`), **Compute Again** (`cut_sheet.saw_compute`) and **Find
Savings…** (`cut_sheet.saw_savings`), its panel's buttons and the page's
context menu. Code: `app/saw/`, `app/drawings/SawPlanPanel.cpp`.

## Convert Solids to Sheet Parts

`saw::convertSolids`, the dialog `convertSolidsDialog`. The limits at the top
(`convertSolidsThinnest`, `convertSolidsThickest`, `convertSolidsRatio`) are
the query's, the list (`convertSolidsList`) its rows: the plates by material
and thickness, each group with one check for all of it, then **Uncertain**,
**Sheet parts already** and **Not plates** with why. Certain plates are
checked; imported and uncertain ones are not. With bodies selected before,
those alone are checked. A checked row stays so when the limits change. The
rows selected are highlighted in the view (`hoverNoticePlaces`, source `sheet
parts`). **Convert** is one undo step; bodies that could not be converted are
said in the status bar.

Logs: `Convert Solids to Sheet Parts dialog opened`, `Convert Solids lists <n>
solid(s): <m> convertible, <k> checked`, `Converted solids to sheet parts:
<n>, <f> failed`.

## Saw Plan

`saw::editPlan`, the dialog `sawPlanDialog`, for a new plan and an open one.
The parts (`sawPlanParts`) are grouped as they are sawn; a part unchecked is
made of other material: listed, not cut. **Count** 0 reads *As in the design*
and follows it. A part that is not a rectangle starts unchecked; checked, the
rectangle around it is sawn. When the design has plates that are no sheet
parts, the dialog says how many and has **Convert Solids to Sheet Parts…**
(`sawPlanConvert`). A refusal (a part larger than every sheet) is said in the
dialog, whose choices stay. The first sheet's size, the kerf and the edge trim
are kept for the next plan (`saw/sheetWidth`, `saw/sheetLength`, `saw/kerf`,
`saw/trim`).

The plan opens in the drawing workspace with a tab for each different sheet
and no Model tab; its pages are not edited by hand. The panel says for each
material the number of sheets and whether it is the fewest possible, how much
is used, the largest piece left over, and the warnings; when the design has
changed, what changed, with **Compute Again**. File › Print prints the pages
at their scale; Export has PDF… and SVG….

Logs: `Saw Plan dialog opened`, `Saw plan dialog lists <n> part(s), <m>
plate(s) to convert`, `Saw plan refused: …`, `Saw plan <name>: <n> sheet(s),
<w> warning(s)`.

## Find Savings

`saw::findSavings`, the dialog `sawSavingsDialog`: a length parameter with a
plain value (the user's own, and a dimension that is a side of the plan's
components; the side the most components have is chosen first), From, To and
Step; **Search** lists the sheets each value takes
and where the number changes, or how many values have no plan. **Use Value** sets the parameter and lays the
plan out again, one undo step. Logs `Saw plan Find Savings dialog opened`,
`Saw plan savings: 600: 8, 601: 8, …`.

## Tests

- `tools/ui-scripts/saw-plan.mitcad-ui` (`app.ui-windows-saw-plan`,
  `app.ui-macos-saw-plan`, `tools/ui-saw-plan-test.sh`): the plates of a small
  cabinet converted, a plan made, computed again after a change, exported.
- `cli.saw_plan` and `core/model-tests/sheet/src/sheet_parts_detected_tests.rs`
  for the model.
