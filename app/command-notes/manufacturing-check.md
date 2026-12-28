<!-- SPDX-License-Identifier: MIT -->
# Manufacturing Check (mitcad#7292)

`inspect.manufacturing_check`, after Interference in every Inspect group
that has it: whether each component can be made by its Manufacturing
Method. The model's part is the
[`manufacturing_check` query](../../core/model-api/src/reference/construction-measure.md#manufacturing-check);
here it is asked and shown.

- **The command** (`commands/ManufacturingCheckCommand.cpp`): an inspection
  that keeps an analysis not drawn (`keepsAnalysis`, as Interference). Its
  `inspect` asks for the list first (`"check": false`: methods, limits, what
  is known), then for one component at a time as a model job
  (`CommandHost::jobQuery`), and hands each step to
  `CommandHost::showManufacturingCheck`. A Cancel leaves the results there
  are, the others *Not checked: the check was canceled*. The list is sorted
  by findings once all are known, so that no row moves under the pointer
  meanwhile.
- **Limits**: one value input a limit (`manufacturingLimits()` in
  `commands/ManufacturingCheck.cpp`, the query's keys), shown while a
  component listed has it (`CommandDef::inspected` returns true: the rows,
  their placeholders and notes are read again after each answer, and after a
  cancel). Empty is the default, its value the placeholder and its source
  the row's note; ↺ is the field's mark (`withMark`). The placeholder shows
  whole, under its label where it does not fit beside it (mitcad#7516,
  [the shared field](../COMMANDS-3.md#signed-values-in-a-command-panels-form-mitcad2759)).
- **The list** (`commands/ManufacturingCheckView`, a section of the panel):
  a component's block is built again only when its answer changed. Rows take
  the keyboard by Tab; Space or Enter does what a click does. The words are
  `commands/ManufacturingCheck.cpp`'s, the findings' the model's messages.
- **The window** (`MainWindowManufacturingCheck.cpp`): a method chosen is
  `set_property`, run as a light bulb is (`CommandSession::runVisibility`:
  outside the panel's undo range, one undo step). A row pointed at is a
  notice's places (`hoverNoticePlaces`), a click `frameBox`. After each
  refresh `followManufacturingCheck` compares the document's revision with
  the one last listed and has the session inspect again
  (`designChangedBeside`), so any change of the design is followed.
- **Another method's check** needs its limits in
  `core/model-leaves/src/manufacturing/limits.rs` and in
  `manufacturingLimits()`, a module beside
  `core/model-api/src/manufacturing_check/milling.rs`, and nothing in the
  panel. A finding's title of one word is named in `manufacturingKinds()`:
  the model's message templates have two words or more.
- **Logged**: `Manufacturing component Bracket: Sheet Metal (automatic): 1
  problems, 0 warnings` (or `checking`, `waiting`, `choose_method`,
  `not_checked`, `canceled`, `failed`), `Manufacturing findings
  Bracket/hole_to_bend: problem: 1`, `Manufacturing method of Block chosen:
  Milling`, `Manufacturing finding Bracket/hole_to_bend/1 clicked`,
  `Manufacturing Check: shows box:…`, `Manufacturing limit hole_to_bend back
  to its default`, `Inspect Manufacturing Check: 3 components, 1 problems, 0
  warnings, 1 without a method, 0 left out, 2 worked out`; with the panel's
  places `Manufacturing method Block at x,y`, `Manufacturing kind
  Block/sharp_corner at x,y (folded)`, `Manufacturing finding
  Block/sharp_corner/2 at x,y`.
- **Tests**: ui-manufacturing-check with one shared script on Linux,
  Windows and macOS, ui-manufacturing-check-look (both layouts and themes,
  the check at work by the driver's `screenshot-now`),
  `app.manufacturing_check_cancel`, and `manufacturingCheckTests` in
  app.unit.
