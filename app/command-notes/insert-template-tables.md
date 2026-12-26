<!-- SPDX-License-Identifier: MIT -->
# Insert Template's refused Hole Selection in the design's unit (mitcad#6650)

GitHub mitcad/Mitcad#1889, after [The remaining CNC sentences in the design's
unit](cnc-refusals-design-unit.md#the-remaining-cnc-sentences-in-the-designs-unit-mitcad6648):
**Insert Template…** says in its **Operations** table, under
**Geometry**, why an operation's Hole Selection cannot be used on this part
(`holes_error` of `cam_template_plan`).

- **The cell has the person's words**, in the interface language, with the
  depth in the design's length unit: `Hole Selection found a hole 0.25 in
  deep: …`. It has no coordinates in any design.
- **Logged:** the plan's line has the agents' text after the operation's
  picks, in mm with X and Y: `CAM Insert Template plan: <template>; tools: …;
  operations: Drilling 1 (holes: Hole Selection found a hole 6.35 mm deep at
  X45 Y30: …)`. Without a refusal the line is as before.
- **Code:** `CamTemplateDialog::fillOperations`, by `cam::camMessage` and
  `userText`.
- Test: the unit test `camTemplateDialogTests`.

## Insert Template's refused Hole Selection, all of it (mitcad#6652)

GitHub mitcad/Mitcad#1889, after *Insert Template's refused Hole Selection in
the design's unit*: the sentence under **Geometry** in the **Operations**
table of **Insert Template…** ends with what to do, and is longer than the
column is wide in a narrow dialog.

- **The row is as high as its wrapped text**, also after the dialog, or a
  column, is made wider or narrower.
- **The cell's tooltip is its text**, as in the **Tools** table's **Notes**.
- **Code:** `CamTemplateDialog` (`cam/CamTemplateDialog.cpp`): the rows are
  fitted when the table is filled and after each change of a column's width.
- Test: the unit test `camTemplateDialogTests`.

## Insert Template's notes on the tools, all of them (mitcad#6655)

GitHub mitcad/Mitcad#1889, after *Insert Template's refused Hole Selection,
all of it*: the **Notes** in the **Tools** table of **Insert Template…** say
how the machine's tool differs from the template's, up to several sentences.

- **Each row is as high as its wrapped note** when the dialog opens and after
  the dialog, or a column, is made wider or narrower; before, only when a
  note was written, so rows stayed too high or cut a note's end off.
- **The table scrolls by the pixel**, not by the row: a row higher than the
  table can be read to its end.
- **Code:** `CamTemplateDialog` (`cam/CamTemplateDialog.cpp`): the rows are
  fitted when the table is filled, when another tool is chosen and after each
  change of a column's width.
- Test: the unit test `camTemplateDialogTests`.

## Insert Template's notes beside long tool names (mitcad#6657)

GitHub mitcad/Mitcad#1889, after *Insert Template's notes on the tools, all
of them*: **Template's Tool** and **On This Machine** name a whole tool each,
and took the full width of their text; little was left for the **Notes**.

- **Notes has at least two fifths of the table's width**, at every width of
  the dialog. Where the tools' texts fit in the rest, their columns are as
  wide as the texts, as before.
- **A tool's text that does not fit its column** can be read in full:
  **Template's Tool** wraps, and it and the choice under **On This Machine**
  have their text as the tooltip. The choice's list opens as wide as its
  longest tool, and each entry has its text as the tooltip.
- **A column dragged to another width** keeps it until another template is
  chosen.
- **Code:** `CamTemplateDialog::fitToolColumns` (`cam/CamTemplateDialog.cpp`),
  when the table is filled and when its width changes.
- Test: the unit test `camTemplateDialogTests`.
