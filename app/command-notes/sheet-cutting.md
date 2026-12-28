<!-- SPDX-License-Identifier: MIT -->
# Sheet cutting: one set of fields (mitcad#7222)

Nest Flat Patterns, Nest Parts and the cut sheet's own dialogs and panel use
the same words and the same controls for the same things. The commands and
their windows are described in [COMMANDS-3.md](../COMMANDS-3.md) ("Nest Flat
Patterns and the cutting program", "Nest Parts", "Cut sheets"), the model's
side in [the API reference](../../core/model-api/src/reference/sheet-metal.md#nest_cut_sheet).

## The shared fields

`framework/SheetStockFields` (namespace `mitcad::sheetstock`) has the words
and makes the controls; each window gives its widgets' names.

| Row | Control | Nest Flat Patterns | Nest Parts | Cut sheet |
|---|---|---|---|---|
| **Width**, **Height** | `LengthField` | `nestWidth`, `nestHeight` | `nestPartsStockWidth<n>`, `nestPartsStockHeight<n>` | `cutSheetWidth`, `cutSheetHeight`; Create Drawing's `drawingCutWidth`, `drawingCutHeight` |
| **Sheets** | a spin box, 0 is As needed | `nestSheets` | `nestPartsStockCount<n>` | `cutSheetNestSheets` |
| **Grain** of the sheet | Along the width, Along the height | `nestGrain` | `nestPartsStockGrain<n>`, `nestPartsOffcutGrain` | `cutSheetGrain` |
| **Grain** of a component | As set on the component, Along its length, Along its width, None: free to turn | `nestGrain<n>` | `nestPartsGrain<n>` | `cutPartGrain` (the panel of a component) |
| **Offcut** | None or a closed sketch profile | `nestOffcut` | `nestPartsOffcut` | `cutSheetOffcut` |
| **Spacing**, **Edge clearance** | `LengthField` | `nestGap`, `nestEdge` | `nestPartsSpacing`, `nestPartsEdge` | `cutSheetNestGap`, `cutSheetNestEdge` |
| **Kerf** | `KerfField`: From Rules or Own Value (`<name>Source`) and the value (`<name>`) | `nestKerf` | none: a router's cutter is its operations' | `cutSheetKerf` (the panel), `cutKerf` (Cutting Program) |

- **`LengthField`** (`framework/LengthField`) is a line edit for a length kept
  in mm or as an expression: the design's unit shown and typed, the design's
  parameters suggested, a plain value stepped (`ParameterField`). A length left
  as shown stays exactly the one it was set to. Its property `value` is the
  number in the design's unit, for the UI tests. Nest Parts' **Thickness**
  (`nestPartsThickness`) may be empty: The components' most common.
- What is wrong with a field is said under the fields (`nestProblem`,
  `nestPartsProblem`, `cutSheetProblem`, `cutSheetNestProblem`,
  `drawingCutProblem`), and the window's button is off meanwhile.
- The value typed last is offered the next time (settings, in mm); an
  expression belongs to its design and is not. The kerf last used
  (`drawings/nestKerf`) stands in the field but is taken only when Own Value
  is chosen.

## The kerf

Nest Flat Patterns says under the kerf what the checked components' Sheet
Rules give (`nestKerfNote`): the kerf, that they differ, or that none is set.
The cut sheet's panel shows the same for its components: `cutSheetRulesKerf`
(the rules' value), a `cutSheetKerfNote` for each of the query's `kerf_notes`,
and **Use the Rules' Kerf** (`cutSheetUseRulesKerf`) when the sheet's own value
is not theirs. A sheet saved without a kerf shows Own Value 0.

## Out of date

A changed parameter, part or kerf moves nothing.

- A cut sheet's panel says why its layout is out of date (`cutSheetOutOfDate`)
  and has **Nest Again** (`cutSheetNestAgain`): `nest_cut_sheet` with what the
  sheet has. Logged `Cut sheet nested: <n> sheet(s), <w> warning(s)`.
- A nest's sheets are setups in the Browser: their rows are in the warning
  color with the reasons in the tooltip, logged `Browser CAM nest out of date:
  Nest 1 S01` (or `none`). The menu of such a setup has **Edit Nest…** (the
  Nest Parts dialog with the nest's parts, stock and lengths) and **Nest
  Again** (`runCamAction` `edit_nest`, `nest_again`), each `nest_parts` with
  the `nest`.

A nesting runs as a model command on the worker: one that takes long shows its
progress with Cancel, and a canceled one leaves no message.

## Tests

- `tools/ui-sheet-cutting-test.sh` (`app.ui-windows-sheet-cutting`,
  `app.ui-macos-sheet-cutting`; the script
  `tools/ui-scripts/sheet-cutting.mitcad-ui`): the three windows, in
  millimeters and in inches, Floating and Docked.
- `tools/ui-sheet-cutting-look.sh <dir>` saves their pictures, light and dark.
- `tools/ui-nest-flat-patterns-test.sh`, `tools/ui-nest-parts-test.sh` and
  `tools/ui-scripts/cam-inch-units.mitcad-ui` for the rest of the windows.
- The model: `core/model-tests/sheet/src/cut_sheet_system_7222_tests.rs`,
  `core/model-tests/cam/src/nest_lengths_7222_tests.rs` and
  `cli.nest_flat_patterns_job`.
