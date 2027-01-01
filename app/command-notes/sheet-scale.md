<!-- SPDX-License-Identifier: MIT -->
# Views at the sheet's scale (mitcad#6965)

A drawing view's Scale can be **The Sheet's (1:2)**: the sheet's first base
view's scale, followed as it changes. The model's side is in
[Views at the sheet's scale](../../core/model-api/src/reference/drawing-views.md#views-at-the-sheets-scale).

- **The entry** stands second in every Scale list, after Fit or Its Parent's,
  with the scale it gives (`sheetScaleLabel`, value `sheet`): `scaleChoices`
  (`app/drawings/DrawingTools.cpp`) for the view panel (`fillViewPanel`) and
  the panel of several views (`fillSelectionRows`, when every one can take
  it), `viewportScaleChoices` (`app/drawings/ViewportPlacing.cpp`) for a model
  space view's panel, Model Space View and Plot to Sheet. A list leaves it
  out for the view whose scale it is and on a sheet without a view to follow
  or a scale of its own (the query's `sheet_scale_text` is null,
  `sheetScaleView` is empty).
- **The sheet's own scale** (mitcad#8198) is the Scale of the dialog of
  **Sheet…** (`askSheet`, field `drawingSheetScale`): Fit the Sheet or a
  ratio on a sheet without views, the ratio of the view that gives the
  sheet's scale on another. It is sent only when it was changed. A text that
  is no scale keeps the dialog open and says so under the field.
- **Adding a sheet.** **+**, the blank sheet's **Add Sheet…** and a sheet
  row's **Add Sheet…** show the same dialog, titled Add Sheet, from the last
  sheet's setup (`askNewSheet`). Cancel sends nothing, and a title block
  being edited stays as it is; logged `Drawing sheet dialog cancelled`. A new
  sheet of Plot to Sheet is added without it.
- **The tools' start.** Base View and Flat Pattern View start at it each time
  they start on a sheet that has a base view or a scale of its own, and go over to it after placing
  the sheet's first one (`settleScaleOption`, logged `Drawing option scale
  starts at the sheet's`); until then they start at Fit the Sheet. A Flat
  Pattern placed without the tool (`placeFlatPattern`) does the same. Model
  Space View starts at it on such a sheet too. Plot to Sheet offers it and
  keeps *Fit to the Sheet* as its start.
- **On the command line** the Scale step of Model Space View and Plot to Sheet
  has the option *Sheet's Scale* (`sheetscale`), beside *Fit*.
- **While a scale redraws** (`showScaling`) the first base view's change shows
  at once on the views that follow it and on the views made from them.
- **Display Locked.** A locked model space view at the sheet's scale still
  changes with it; its panel's note says so.
- **The labels** (`SCALE 1:2`, `SECTION A-A (1:2)`) are the model's
  (`DrawingSheet::label`). Lists of views name them without a scale
  (`DrawingSheet::named_label`).

Tests: `tools/ui-drawing-sheet-scale-test.sh` (both layouts), the unit tests
`app/tests/drawing_tools.cpp` and `app/tests/viewport_placing.cpp`.
