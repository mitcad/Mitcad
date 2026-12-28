<!-- SPDX-License-Identifier: MIT -->
# A sheet's zones and the zone in a view's label (mitcad#6959)

The model's side, with the rules of the fields:
[A sheet's zones](../../core/model-api/src/reference/drawing-views.md#a-sheets-zones).

- **Zones** (`titleBlockZones`) in Edit Title Block's panel, under **Frame**
  (`DrawingWorkspace::fillTitleBlockPanel`, `TitleBlockEditor::zones`): from
  the `drawing` query's `template.zones`; a change counts as a change of the
  block, and Done sends `zones` with it in the one `edit_drawing_title_block`.
  With Frame off the box is off and grayed and its tooltip says why; Frame on
  again brings back what was chosen. As with Frame, the sheet shows the change
  after Done. Save as Template… keeps it with the sheet's template.
- **Show Zone in Label** (`drawingViewShowZone`) in the panel of a section and
  a detail view, under **Label**, and in the view's menu: `edit_drawing_view`
  with `show_zone`, one undo step. The Label field shows the label without the
  zone, which the model adds as it draws the sheet, so that typing a label
  never keeps an old zone. A view on another sheet than its parent names the
  zone on the parent's sheet (mitcad#7114).
- **Logged**: `Title block zones: off` as the editor starts, `Title block
  option: zones on` on a change, `Drawing sheet zones: yes` when a sheet drawn
  has them and the one before had not, and with the UI tests' places `Drawing
  view 3 zone D3` for each label that names one.
- **Tests**: `tools/ui-drawing-zones-test.sh` (the script
  `tools/ui-scripts/drawing-zones.mitcad-ui`, Floating and Docked);
  `app/tests/title_block_editor.cpp`, `app/tests/drawing_tools.cpp`.
