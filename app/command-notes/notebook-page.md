<!-- SPDX-License-Identifier: MIT -->
# Notebook Page on a drawing (mitcad#8137)

The last tool of the DRAWING tab's Text group. What a page on a sheet is,
how it is drawn and what the commands take is in
[the API reference](../../core/model-api/src/reference/drawing-annotations.md#pages-of-the-notebook-on-drawings).

- **`drawing.notebook_page`** (Notebook Page, `SheetPick::Point`): the panel
  has **Page** (the Notebook's pages, a page's folder beside its name where
  two have the same) and **Section** (*Whole Page*, or a heading that is on
  the page once). One click places the frame's upper left corner, snapped as
  Text is; the tool ends with the page selected. Without a page in the
  Notebook the click says how to add one.
- **Its caption** under the icon is *Page* (`kShortLabels`).
- **The panel of a page on the sheet** (`fillNotebookPagePanel`): what is
  wrong with it, **Page**, **Section**, **Open Page**, **Style**, **Frame
  Width** and **Frame Height** in the drawing's Paper Units, then the rows
  every text has. Open Page is in the right-click menu too, and a
  double-click does it.
- **Resized** while selected alone by its right edge, its lower edge or
  their corner (`Drag::PageFrame`), each with a handle; the upper left corner
  stays. The drag shows the frame, the words follow when it is dropped.
- **Marked** on the screen when its text does not fit or it shows something
  that is gone: a dashed frame in the warning's color with ⚠ and why under
  it (`paintAnnotations`), which no print or export has.
- **Kept from AI assistants:** the sheet view names the pages' areas
  (`agent::kPrivateAreas`), which every picture for an agent leaves out,
  approved or not, as it does the comments. Section and what names a heading
  in the panel are marked private, and no log line has a heading.
- **Logged:** `Drawing page <id>: frame 90.0 x 60.0 mm`, with `, does not
  fit` and `, marked`; `Drawing page <id> frame right at x,y lower at x,y
  corner at x,y` while it is selected alone; `Drawing page <id> frame dragged
  to 120.0 x 80.0 mm`; `Drawing panel page: whole, frame …`.
- **Tests:** `drawing_tools`, `sheet_drawn_picks`, `drawing_sheet_view`
  (`pageFrameTests`).
