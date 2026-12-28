# mitcad-model-drawing

The drawing layout and writers of the MitCad model, a crate of its own
above `mitcad-model` (mitcad#777): a drawing's views laid out on a sheet
with their dimensions, annotations, hole tables, parts lists, frame and
title block, and the sheet written as PDF, SVG, DXF or DWG. No geometry
library: the kernel projects the views (`Kernel::project_view`) and the
JSON api (`mitcad-model-api`, its `drawing*.rs`) asks this crate to lay
them out.

| Module | What it does |
|---|---|
| `compose` | The layout of a sheet: views in their places, their marks, the automatic annotations, the frame and the title block; a Flat Pattern view's bend lines in their two thin pens and its bend notes (mitcad#2280) |
| `clip` | Detail views and breaks cut in the view's plane |
| `convention` | Drawing conventions on the projected lines (mitcad#1112): fillets and chamfers smaller than the pen as sharp corners, tangent and short edges that would blot left out, coincident dashed lines drawn once (mitcad#2772; polylines and splines too, and hidden lines left out under visible ones, mitcad#2780; checked through the kernel on a hollow rounded part by `cli.drawing_hollow_hidden_runs`, its pictures, with the gaps along the hidden run, the outline and the section line counted on the screen, by `tools/ui-drawing-hidden-runs-look.sh`), threads drawn by ISO 6410 |
| `annotate` | Annotations on views laid out from their picks |
| `weld` | Weld symbols (mitcad#2350): the reference line, each side's basic symbol, sizes, contours and finishes, all around, field weld and tail, drawn by ISO 2553 or AWS A2.4 as the drawing's standard says |
| `edge_break` | Edge break symbols (ISO 13715, mitcad#3793): the leader, the reference line with the symbol's double line and upright line, the sign and one limit or the upper over the lower limit in its corner, whatever the drawing's standard |
| `tables` | Hole tables and parts lists drawn from their rows |
| `custom_table` | Custom tables filled in by hand (mitcad#5430): their grid's edges, the cell under a point and the table laid out with thin lines and each cell's text, alignment and style |
| `inspection` | An inspection report's items (mitcad#6963): balloons (a number in a hexagon on a leader from its annotation), fiducials (a number in a triangle), and an inspection table's cells to fill in as form fields |
| `pdf_form` | The PDF's form (mitcad#6963): text fields and an unsigned signature field over an inspection table's blank cells |
| `template` | Sheet templates drawn, with their title blocks' images (mitcad#1625); the built-in ones (`templates/*.json`) and the user's and projects' libraries |
| `template_import` | A sheet template made from a DWG or DXF drawing of one, or from a template file holding such a drawing in a zip archive (mitcad#3855, Import Template…): the sheet, the frame, the title block's lines, its texts as fixed or linked fields in their cells and the revision table found in the drawing (its own headings and column widths, mitcad#5159); what the template cannot keep listed in words |
| `sheet` | The sheet's groups, pens (the one table of ISO 128 line widths, also for the application's sheet) and texts that the writers write |
| `pdf`, `svg`, `dxf`, `dwg` | The writers; an annotation's own color (mitcad#3188, a group's `color`) painted in the PDF and the SVG, and on layers `<category>_<COLOR>_<pen's layer>` / `…_TEXT` of its color index in the DXF and the DWG; its texts in their own ink (mitcad#5680, a group's `text_color`, `TEXT` for Auto) |
| `pdf_image` | A title block's images (mitcad#1625) as PDF images: a PNG decoded with its transparency as a soft mask, a JPEG as it is; the exports' warnings for what a format leaves out of the images |
| `svg_image` | A title block's SVG images (mitcad#1627) read with usvg into paths of lines and cubic Béziers with solid colours, opacities, strokes and clip paths, their text as its glyphs' outlines (mitcad#1637: the system's fonts and the bundled Droid Sans, `svg_image::fonts`), fitted in their box as the view draws them: the PDF writer's vector paths, the DXF and DWG writers' lines (flattened within 0.01 mm) |
| `plot_image`, `raster_files` | A 2D drafting image plotted (mitcad#5219): its file, place, clip and tones for the PDF and SVG writers; a BMP, GIF or TIFF file decoded for the PDF (mitcad#5318: BMP's palettes, bit fields and RLE; GIF's first image with its transparent colour; TIFF's strips or tiles, uncompressed, LZW, Deflate or PackBits, its fax-coded image of one strip passed on as `CCITTFaxDecode`) |
| `raster_fax`, `tiff_jpeg` | TIFF images whose blocks are coded on their own, for the PDF (mitcad#5332): a fax-coded image in several strips or in tiles decoded (Modified Huffman, Group 3 with or without two-dimensional rows, Group 4) into grey pixels; a JPEG-coded image's strips (compression 7, with its `JPEGTables`) joined into one JPEG stream for `DCTDecode`, a restart marker between each two strips; its tiles, or strips that cannot be joined, each a JPEG stream of its own, which the PDF writer draws in its cell through a form of the image's pixels (its `/BBox` clipping tiles that reach past the image), and a CMYK image as `/DeviceCMYK`, inverted when an Adobe marker stores it so (mitcad#5349) |
| `cut_sheet` | Cut sheets (mitcad#853): a part's outline as the body's silhouette from its projection, parts placed, turned and checked for overlaps, the DXF and SVG of their outlines |
| `bspline` | B-splines in a plane evaluated, cut, turned round and split into Bézier pieces, so cut sheets write the projection's curves as they are |
| `lib.rs` | The projection cache in the document's side cache (`DrawingCache`) |

What a design file keeps of a drawing stays in the model
(`core/model/src/drawing`): the definition (`def.rs`) with its stored
annotations (`annotate_def.rs`), table settings (`tables_def.rs`) and
templates and revisions (`template_def.rs`), a cut sheet's material and
parts (`cut_sheet_def.rs`), the parameters its texts refer to
(`parameter_text.rs`, `{param:Name}`, mitcad#2483), and the options of
`export_drawing`. This crate re-exports all of it under the same paths,
so `mitcad_model_drawing::…` names everything of drawings.

Where code goes: a new stored field or its check into the model's
`drawing/`; layout and writing here; a command into the api crate. Tests
of the layout without a document live beside the code here
(`core.model_drawing`); tests through the JSON api in
`core/model-tests/drawing` and `drawing-views`. One-off pictures of a
layout come from an example of this crate run by a `tools/look-*.sh`
script (`examples/radius_leader_look.rs`, a radius's arrow on its leader
round a small fillet, mitcad#1770: `tools/look-drawing-radius-leader.sh`;
`examples/weld_look.rs`, every weld symbol by both standards, mitcad#2350:
`tools/look-drawing-weld.sh`).
