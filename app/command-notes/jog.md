<!-- SPDX-License-Identifier: MIT -->
# Jog (mitcad#7240)

`sheet.jog` (Sheet Parts, Create, after Fold; the model's
[`sheet_jog`](../../core/model-api/src/reference/sheet-metal.md#sheet_jog)),
in `app/commands/SheetCommands.cpp` (`sheetJogCommand`). Found with joggle,
offset bend, step and z-bend.

- **Face**, **Bend Line** and **Fixed Side** as Fold's; the Bend Line is one
  straight line.
- **Offset** with **Measured** under it (Outside, Inside, Overall) and a
  figure of where it is measured (`JogFigure.cpp`, a note row's figure:
  [Figures in panels](../COMMANDS.md#figures-in-panels-mitcad6571)). It follows Measured,
  not the values.
- **Angle**, **Flip**, **Keep Length** (on), then **Bend Position** (Fold's
  Position) and Fold's own radius and relief. **Own Allowance** gives both
  bends a K-factor, an allowance or a deduction in place of the rules'; one of
  another kind, set by a script, is listed only on the feature that has it and
  kept.
- **In the view** the Offset is an arrow and the Angle a ring with their
  values, drawn from the preview's `flange_sizes` as Flange's sizes are
  (`flangeSizeHandle`).
- **Too small an Offset** is refused with the least that fits, and the row
  under the field offers it: **Use 8 mm**. The preview's
  `flange_sizes.least_offset` is kept in the panel's state by
  `previewReported` (`keepLeastOffset`), which shows the row while it is there.
- **Disabled** while the part's sheet rules or material are for laser sheet,
  with the reason in the tooltip.
- **Logged**: `Added jog, offset 10 mm (outside), angle 90 deg, left side
  fixed`, `Jog: the least offset 8 mm taken`, `Panel Jog figure figure:
  inside: Offset`.
- **Tests**: ui-sheet-jog (Linux, Windows and macOS, Floating and Docked) and
  the unit test `jog_figure`.
