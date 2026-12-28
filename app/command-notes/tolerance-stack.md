<!-- SPDX-License-Identifier: MIT -->
# Tolerance Stack (mitcad#7237)

Inspect › Tolerance Stack (`inspect.tolerance_stack`,
`app/commands/ToleranceStack.cpp`), after Interference; the model's side:
[Tolerance stack](../../core/model-api/src/reference/construction-measure.md#tolerance-stack).
The panel makes the definition (`toleranceStackDefinition`), the model's
`tolerance_stack` query calculates it, and
`app/commands/ToleranceStackResult.cpp` turns the answer into the panel's
rows, the arrows and the tables, with no view and no document, so that the
unit test shares it.

- **The inputs:** a note (one direction only), `gap` (two picks, optional),
  the list `rows`, `direction` (one pick, optional; after the rows, so that
  the clicks after Gap's two are the first dimension's), `general` with
  `general_value`, `least`, `largest`, and under Statistics, folded while
  they are as they start, `cpk`, `tries` and `by_row`. A row's inputs are
  `rows.<n>.<input>`: `from` (`picks`, `annotation`, `dimension`, `value`,
  `coating`) and what each takes, `name`, `sign`, `tolerance` (`default`,
  `symmetric`, `deviations`, `fit`) and what each takes, and `distribution`
  while `by_row` is on.
- **A row's tolerance** is `default` until it has its own: an annotation's
  is then the annotation's, any other row takes the General Tolerance and is
  marked *(general)* in the result. With none chosen the stack is not
  calculated and a warning names the rows.
- **OK waits for an answer** (`CommandDef::okNeedsAnswer`): it is off while
  an input is missing or a pick is gone, so that typed rows are never lost
  with a panel closed half done. A stack that is calculated and does not
  pass, does not add up or lacks tolerances is kept.
- **What is missing** is said for the dimension it is about: *Dimension 3:
  select its two ends, faces, edges or axes.* (`InputDef::missingText` of a
  row's picks, which gives the definition's own words). Such a panel asks the
  model nothing, so no `Inspect Tolerance Stack: …` is logged; the message is
  (`Panel Tolerance Stack message: hint: …`).
- **An empty limit** reads *No limit*: a value with `autoText` (it may be
  empty) and a `placeholder` shows the placeholder, not *Auto*.
- **Not passed when it does not add up:** the model says `passed: false` by
  every method; the panel's rows say why, and a warning says by how much.
- **Short values:** the panel cuts a value wider than itself (about 190 px at
  its default width, logged as `cut:`), so why a method does not pass is in
  rows of its own, *Too small*, *Too large* or *Reason*, as is each
  assumption. The tables have the whole sentence.
- **Kept** in the Analysis folder as `ToleranceStack1`, not drawn
  (`analysisDrawn`): no light bulb. Its context menu has Edit Tolerance
  Stack, Duplicate (`duplicate_analysis`), Rename and Delete.
- **A pick that is gone:** a row's two picks and the gap's are marked in
  their input (`setMissingItems`); an annotation deleted since is an option
  of its own, *Name (gone)*, whose value no annotation of that name has, and
  a deleted dimension leaves its field empty, and the message names it. The
  row stays broken until it is picked again.
- **The arrows:** a measurement wire (`Inspection::measurementWire`), each
  row's arrow in a lane of its own beside the gap, its name at its middle.
  The row under the pointer is drawn wider in the hover color:
  `OcctViewer::setPreviewEmphasis`, which did this for an interference's
  overlaps only, does it for a measurement wire too.
- **The table:** Copy as CSV, Save as CSV… and Print… after the inputs, as
  the lists of Build have them (`build/ListTables.hpp`,
  `build/ListPages.hpp`): the dimensions with their shares, the gap by each
  method and what it was calculated from, in the design's unit. The row
  (`table`) has a heading of its own, Table: an input without one belongs to
  the section before it, here Statistics, and is hidden while that is folded.
- **Logged**, lengths in mm whatever the design's unit: `Inspect Tolerance
  Stack: nominal 0.3; model 0.3 adds up; worst case -0.1 to 0.7 fails, under
  0.15, over 0.1; statistical 0.1 to 0.5 passes; simulated …; outside 0.0092
  %; matters most Housing 37.5 %, …; arrows 5` (or `not calculated`);
  `Tolerance stack copied as CSV: 21 line(s)`, `Tolerance stack saved as CSV:
  <file>`, `Printed tolerance stack: 1 page(s)`; `View wire emphasis: on` and
  `none`; `Tolerance Stack: OK refused: not complete`.
- **Tests:** `app.unit` (`app/tests/tolerance_stack.cpp`: the rows, arrows,
  warnings and tables of given answers), `cli.tolerance_stack` (the user
  guide's shaft and housing with the real kernel), and the UI tests
  `ui-tolerance-stack`, `app.ui-windows-tolerance-stack` and
  `app.ui-macos-tolerance-stack` of one script. The model's are named in the
  reference.
