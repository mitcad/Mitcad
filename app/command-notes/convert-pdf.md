<!-- SPDX-License-Identifier: MIT -->
# Convert PDF, and a drawing's model and layouts as DWG (mitcad#8119)

**Convert PDF…** replaces the selected PDF underlay of a drawing's 2D
drafting with the lines, polylines, fills and texts it shows. It stands
under **PDF Adjust…** in both of that command's places: the drawing area's
right-click menu on the Model tab, and the selection's Properties, there also
for a PDF on a sheet (`draftConvertPdf`). Both layouts have them.

- One underlay is converted at a time. With more selected the status bar
  says to select one.
- The model is asked first (`drafting_pdf_conversion`), then a question says
  how many objects of each kind the PDF becomes and, in a warning, what is
  left out or stays as outlines. **Convert** runs `drafting_convert_pdf`, one
  undo step; **Cancel** and Esc change nothing.
- A page with nothing to convert, such as a scan, a page that was not read
  and an underlay on a locked layer ask nothing: the status bar says why.
- What is converted and its limits:
  [the reference](../../core/model-api/src/reference/drafting.md#drafting_convert_pdf-drafting_pdf_conversion).

**DWG with Model and Layouts…** (`drawing.export_drafting_dwg`; the DRAWING
tab's Export group after **DXF with Model and Layouts…**, the drawing bar's
**Export…**, and File › Export's other types) asks for a `.dwg` file and
writes the drawing with `drafting_export_dwg`, in the drawing's own version.
The status bar and the log say the same as for the DXF file, with `DWG` for
`DXF`.

**Logs.** `Convert PDF asks: <the query's answer>`, `Convert PDF cancelled`,
`Convert PDF refused: <why>`, `Convert PDF made <n> objects`; `Drafting DWG
export: <path>`, `Exported <path>: DWG version <version>`.

Code: `app/drawings/DrawingWorkspaceSelectDialogs.cpp` (`convertDraftPdf`),
`app/drawings/DrawingWorkspace.cpp` (`exportDrafting`). Tests: the model's,
`core/model-tests/api/src/drafting_convert_pdf_8119_tests.rs`.
