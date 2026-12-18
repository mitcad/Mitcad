<!-- SPDX-License-Identifier: MIT -->
# Completeness check: drawing-views

The rewrite of `core/model-api/src/reference/drawing-views.md` into one
entry per name and current behaviour only (mitcad#5304, phase B of
mitcad#5290). For each old section of the topic file (its heading as it
was, with its line in the file as phase A left it), where its facts went in
the new file (`→ section path`) and what was dropped as history (ticket
numbers, "now", "no longer", "as before", notes of fixed bugs, timings).
Then the fragments of this topic's names taken from other topics' files,
and the contradictions between old fragments, each decided by the code.

The rewrite was done in parts: main (the core sections, Drawing settings,
the model's items, lines and arcs), F1 (sheets, templates, copying, the
book, shop drawings), F2a (sections, hatching, local sections, details),
F2b (views, Flat Pattern views), F3 (projection, lines, line styles,
shading, welds, export) and F4 (picks, Snap to Grid, inserted drawings).

## One main entry per name

Each command and query `owners.tsv` gives this topic has exactly one table
row (first cell the name, the header's first cell `Command` or `Query`):

| Name | Section |
|---|---|
| `add_drawing`, `edit_drawing`, `delete_drawing`, `add_drawing_sheet`, `delete_drawing_sheet`, `add_drawing_view`, `edit_drawing_view`, `delete_drawing_view`, query `drawings` | Drawings in the design |
| `move_drawing_sheet`, `renumber_drawing_sheets`, `duplicate_drawing_sheet` | Sheets |
| `add_drawing_revision`, `edit_drawing_revision`, `delete_drawing_revision` | Drawing templates and revisions |
| query `copy_drawing_items`, `paste_drawing_items` | Copying and pasting drawing items |
| `set_drawing_book` | The drawing book |
| `add_shop_drawings` | Shop drawings |
| `edit_drawing_hatch`, query `drawing_hatch` | Section hatching per body |
| `edit_drawing_line` | Line styles in drawing views |
| `edit_drawing_body_edges` | Lines of a view › Hidden and tangent edges per body |
| query `drawing_shading_check` | Shaded drawing views |
| `drawing_model_items`, `keep_drawing_model_items` | The model's items in drawing views |
| query `drawing_corners` | Picks on drawing views |

Rows of other topics' names kept here for their topics to move:
`save_drawing_template`, `edit_drawing_title_block` (Drawing templates and
revisions). The `drawing` query and `edit_drawing_sheet` (drawing-annotations)
are described in prose here (Drawings in the design › A sheet's setup,
What the `drawing` query gives of a drawing, … of a view), without rows.

Pins fixed with the rewrite: `model_reference` sections in
`core/mcp/src/catalog.rs` ("Exporting drawings", twice),
`core/mcp/src/schemas/casework.rs` ("Shop drawings") and
`core/mcp/src/schemas/drawings.rs` ("The title block edited on the sheet");
the anchors into this file from `app/COMMANDS.md`, `solid-features.md` and
`sweeps-surfaces.md`; the section names in `docs/mcp.md`,
`app/COMMANDS-2.md`, `app/COMMANDS.md` and
`core/model-api/src/casework/shop.rs`. `## The model's items in drawing
views` keeps its title (`mcp_reference_tests.rs`).

## Main's old sections

### Drawing views (title and intro, old lines 1-4)

- → the file's title and intro, unchanged.

### Drawing center line ends, section letters and Drawing settings (mitcad#3466) (old 924)

- Centre marks' and centrelines' `reach` (ends by kind, signs, `linked`,
  `reach: null`), `pattern` (values, Auto, a small circle's cross), the
  file form, the refusals and their words, the 500 mm limit, the undo
  step, what refers to the lines (`drawn: centerline`, `drawn:
  center_mark`, `resolve_drawn`, …), pattern and colour combining in every
  writer → Lines, arcs, texts, centre patterns and edge extensions ›
  Centre marks' and centrelines' ends and pattern.
- A section's letters (`letter_move`, `letter_reset`, `letter_offsets`,
  `flip` swapping them, undo steps, the `drawing` query's `letter_offsets`
  and `letter_boxes`, `compose::section_letters`) → Drawing settings ›
  Labels and letters of views (the refusal's words taken from the code, see
  the contradictions).
- Drawing settings `center_pattern`, `center_reach`, `letter_gap`,
  `sections_along_line`, `drag_box`, `extension_gap` (range, refusal,
  default), stored in `defaults`, listed by the `drawing` query; a
  dimension's own `format.decimals` winning → Drawing settings (table and
  its paragraph).
- A half section → Drawing settings › Labels and letters of views (and
  Section views › A section limited to its line, F2a).
- A dimension's drag preview (`drawing_snap` `preview`) → Drawing settings
  › Labels and letters of views.
- Code and tests → split between Labels and letters of views and Centre
  marks' and centrelines' ends and pattern; the app link kept.
- dropped (history): "(mitcad#3188)" on the colour, "(mitcad#4359)", "see
  the section … at the end" (now a link), "(mitcad#729)" and "still" on
  `format.decimals`, "(mitcad#2479)", "as it did for a hole callout
  (mitcad#2253)" (now "as it does"), "where it always ended" (now "its
  default end"), "so drawings written before draw as they did" (the
  left-out-when-unset rule stays).

### A drawing's Decimal Separator (mitcad#4118) (old 2223)

- Every fact → Drawing settings › The decimal separator (the field, file
  form, undo step via the settings' paragraph, refusal, the `drawing`
  query's answer, the example in the settings' examples, every list item,
  what typed text keeps, what is not affected, code, tests).
- dropped (history): "(mitcad#4149)"; "so a drawing saved before reads
  with a point" (rule kept: a drawing without it reads with a point); "do
  not change" reworded as "are not affected".

### A drawing's View Label Height (mitcad#4360) (old 2588)

- Every fact → Drawing settings › Labels and letters of views (range,
  default, refusal words, the baseline rule, letters' height and gap, the
  query's boxes, exports, what it does not affect, code, tests); the undo
  step and file form → Drawing settings' common paragraph.
- dropped (history): "as before" after "9 mm at 5 mm" and after "1.75 mm
  at 5 mm"; "so drawings made before draw as they did".

### A drawing's Paper Units (mitcad#4580) (old 2753)

- Every fact → Drawing settings › Paper units (the units, the lengths it
  applies to, `null`/`""`, the refusal, `DrawingDefaults::paper_units`,
  the query's answer, what it does not change, the two examples (in the
  settings' examples), the tests).
- dropped (history): "so files made before read and write as they did";
  the test's "the same before and after" reworded "with and without it".

### Drawings in the design (old 3160; main's lines 3160-3203, 3276-3288, 3388-3438, 3466-3507)

- The definition, the folders, a component's drawings copied and deleted,
  a made component's drawings and the refusal's words, ids → Drawings in
  the design (intro, **Ids**).
- The command table → the `Command` table of Drawings in the design: one
  row per name, the fields completed from the schema
  (`core/mcp/src/schemas/drawings.rs:408-600`) and the code (results:
  `drawings.rs:4786-4792` for `add_drawing`, `:5243` for
  `add_drawing_view`, `:2599-2603` for `edit_drawing`'s undo steps). The
  old row of `edit_drawing_sheet` (a name of drawing-annotations) became
  prose: Drawings in the design › A sheet's setup.
- "The commands change no geometry … no undo step" → after the table.
- **Sheets.** (sizes, orientation, projection, title block fields and their
  defaults, `""`, `units`, `annotations`, sheet numbering) → A sheet's
  setup.
- The `drawings` query and `exported` → the `Query` row and the paragraph
  after it; the row completed from the code (`drawings.rs:4176-4233`:
  `kind`, `frame`, `title_block`, `contents`, `out_of_date_views`, a cut
  sheet's sheet).
- The `drawing` query (fields asked, the sheets' fields, the views'
  fields, `box`, `warnings`, `error` and `broken`, `groups` items and
  their pens, `pens`, the groups' ids, each view's `group`) → What the
  `drawing` query gives of a drawing, What the `drawing` query gives of a
  view (fields completed from `view_json`, `drawings.rs:6580-6700`).
- Refused (old 3376-3386): the views' refusals → Views (F2b); the
  drawing-level ones (a folder's two drawings of one name, an unknown
  unit, the last sheet's deletion, a linked component's drawing) → the
  paragraph after the command table.
- Files, the comparison, the subject written, older MitCads reading it as
  chosen bodies → Drawings in the design › Files.
- Classes and the CLI → Classes paragraph (the CLI's form → Exporting
  drawings, F3). Tests → Tests paragraph.
- Old 3204-3275 and 3439-3465 (projections in answers, projected once,
  many bodies, the triangulation, `cached`, how a view is worked out) →
  F3 (How views are projected); old 3289-3387 (views) → F2b (Views).
- dropped (history): "(mitcad#707, phase 1" and "(phase 2)"; "(mitcad#725)",
  "(mitcad#742)", "(mitcad#1033)", "(mitcad#1293, GitHub #144)",
  "(mitcad#1997)", "(mitcad#2447)", "(mitcad#2660)", "(mitcad#4412)",
  "(mitcad#1447)", "(mitcad#1112 and mitcad#1402)", "since mitcad#4116",
  "Since mitcad#1293", "which only older files have" (the rule kept: a
  file's base view without `subject` is pinned when read); in the tests
  list "the refusal to turn a view" (turning is allowed; the tests check
  views with sections or details turning, old 3382-3386 and old 3769-3770),
  "mitcad#725", "mitcad#1293".

### Drawing defaults, sketches, patterns and turned views (old 3621; main's lines 3621-3711, 3749-3771)

- The intro's code paths → Lines, arcs, texts, centre patterns and edge
  extensions (intro) and Drawing settings (code).
- **The drawing's decimals and letters** (`decimals` 0 to 6, `text_height`
  range, `null`, undo steps, what takes them, 3.5 mm, the annotations'
  `height`, the query, the file) → Drawing settings (table and paragraph).
- **Lines, arcs and texts outside the model** → Lines, arcs, texts, centre
  patterns and edge extensions › Lines, arcs and texts outside the model
  (`edit_drawing_annotation` also lists `width` and `pattern`, from the
  next paragraph).
- **A drawn line's width and pattern** → › A drawn line's width and
  pattern.
- **Centre patterns and edge extensions** (table, refusals, broken, undo
  steps, `drawing_pick`'s `type`) → › Centre patterns and edge extensions.
- Old 3712-3748 (a view turned, views that follow a turn) → F2b (Views ›
  Views turned on the sheet).
- The application paragraph → Drawing settings (Decimals, Text Height) and
  Lines, arcs, … › The application and the tests (Line, Length, Rotation
  and its menu, the Geometry group, Text's Drawn).
- Tests → Lines, arcs, … › The application and the tests.
- dropped (history): "since mitcad#729"; "now" and "(before, a text
  note's only)" on `height`; "(mitcad#1447)", "(mitcad#1402)"; "is written
  as before" and "the same as before" on `pen` (rule kept: written as
  `pen` so that older versions read it); "Old files' `pen` is read as
  above: nothing an existing drawing draws changes" (kept: a file's `pen`
  is read as above); "as before" on the pens list; "no longer keeps in
  line" (F2b's range); "files without the new fields" (now "these
  fields").

### The model's items in drawing views (mitcad#1406) (old 3811)

- Every fact → The model's items in drawing views (the `##` title kept
  without its number, pinned by `mcp_reference_tests.rs`), the two rows
  unchanged.
- Added from app-and-agents.md ("The eyes of a component's folders"): a
  drawing brings in the model's annotations by their own light bulbs
  (a mention of `drawing_model_items` there; that file is not edited).
- dropped (history): "(mitcad#744)", "(mitcad#2054)".

### Drawings: the dimensioning standard (mitcad#2047) (old 4360)

- Every fact → Drawing settings › The dimensioning standard (and the
  `standard` row of the settings' table): the commands, the default, the
  query, the file, templates, the ASME layout, ASME inch values, code,
  tests.
- dropped (history): "(mitcad#2621, below)", "(mitcad#2669, below)", "as
  below, mitcad#2621"; "so drawings and files of before open as ISO and
  are written as they were" (rule kept: a file without it opens as ISO);
  "ISO drawings keep their text exactly" (said as: the values of ISO
  drawings keep their leading zero).

## Fragments from other topics merged into this topic's entries

Each was replaced in its file by a link to the entry (small edits):

- drawing-annotations.md, "Thread Symbols: each drawing view's own": the
  `add_drawing_view` and `edit_drawing_view` bullets → Views (F2b); the
  file keeps one bullet linking to Views.
- drawing-annotations.md, "A thread's lines and Edit Line's pens; a
  drawing's Line Widths": `edit_drawing`'s `line_widths` and the Custom
  widths (values, range, refusal, `null`, undo step, the query's
  `line_widths` and `widths`) → Drawing settings' table; the file keeps
  what the widths do, with a link.
- drawing-annotations.md, "Fractional inches, alternate units and
  architectural scales on drawings": `edit_drawing`'s `length_display` and
  `fraction_precision` (values, defaults, the refusal's words, the
  query's answer, undo step) → Drawing settings' table; the file keeps a
  short link paragraph. The architectural `scale` notation of a view →
  Views (F2b); its parsing rules stay there (not replaced: it describes
  the notation, and names the commands only as where a scale is given).
- drawing-annotations.md, "Extension Line Gap and extension lines from a
  marked center": `edit_drawing`'s `extension_gap` (range, `null`, the
  refusal's words, storage, the query, undo step) → Drawing settings'
  table and its paragraph; the file keeps what the gap does, with a link.
- manufacturing.md, "Cut sheets": the generic drawing commands on a cut
  sheet → Drawings in the design (paragraph after the command table, and
  the rows of `edit_drawing`, `edit_drawing_view`, `delete_drawing_view`,
  `delete_drawing`, `add_drawing_view`); the file keeps one sentence with a
  link.
- assemblies.md, "Exploded views": `explode` of `add_drawing_view` and
  `edit_drawing_view` → Views › Base views (F2b); the file keeps the
  drawing behaviour with a link.
- Not moved (mentions, not descriptions): drawing-annotations.md's "Title
  block fields" (`add_drawing_sheet`'s `title_block.properties`, with
  `edit_drawing_sheet`, which drawing-annotations owns: A sheet's setup
  names the field and links there), "Edge break symbols", "Weld symbols"
  (`edit_drawing`'s `standard` named as what decides the notation), "A
  drawing's own hole callouts" (`keep_drawing_model_items` named with a
  link already), "Annotations on drawing views" (`center_marks` and
  `retrieved_dimensions`, view fields described there with the
  annotations they make; the view rows name them); holes-machine-elements.md
  "A thread's lines as a dimension's pick" (`edit_drawing_line` named);
  app-and-agents.md "The eyes of a component's folders"
  (`drawing_model_items` named).

## F1: old sections → new places

### Moving a drawing sheet (mitcad#3187) (old 717)
- The sheets' order and what follows it (tabs, Drawings card, `drawing`/`drawings` queries, title block sheet numbers, `export_drawing` pages and files) → Sheets (intro).
- `move_drawing_sheet` row (fields, result, undo step) and JSON example → Sheets (table, example).
- The whole sheet moves (views, annotations, notes, size, template, title block); others keep order (2 → 0 example); ids are the drawing's; same place no step; out-of-range refused; undo one step; order saved → Sheets › Moving a sheet.
- Tab dragging in the editor (app/COMMANDS.md link text) → Sheets › Moving a sheet.
- Code `DrawingCommand::MoveSheet`; test `move_sheet_tests.rs` with its contents → Sheets (Code/Tests).
- dropped (history): nothing except the ticket number in the heading. "a sheet added later can be moved to where it belongs" is motivation, folded into "an order of the user's".

### Renumbering a drawing's sheets (mitcad#3650) (old 1449)
- Default names stop following the order after a move → Sheets › Renumbering sheets (as the condition it fixes).
- `renumber_drawing_sheets` row, example → Sheets (table, example).
- Default name rule (`Sheet` + digits), renaming rule with places counted and the `Sheet4, Assembly, Sheet1` example; only names change; title block numbers the same; one step; `renamed` 0 no step; missing drawing refused → Sheets › Renumbering sheets.
- Code (`sheet_names.rs`, `Drawing::renumber_sheets`, `is_default_sheet_name`, `DrawingCommand::RenumberSheets`), tests (`renumber_sheets_tests.rs` contents, `sheet_names.rs` unit tests), app/COMMANDS.md "Renumber Sheets" → Sheets.
- dropped (history): ticket number; "no longer follow" kept as a present condition ("may not follow the order").

### Duplicating drawing sheets and copying sheet items (mitcad#3651) (old 1484)
- dropped (history): "GitHub mitcad/Mitcad#1250 and #1251" and the ticket number.
- `duplicate_drawing_sheet` row and example → Sheets (table, example).
- query `copy_drawing_items` row and `paste_drawing_items` row → merged with the rows of old 1841 into one row each → Copying and pasting drawing items (tables); their examples → same section.
- Duplicate: inserted after, what it carries (size, orientation, projection, units, template, title block, automatic annotations, hatching, copies of views, annotations, notes, lines at same places), naming rule (`Sheet<n>` / `<name> Copy` / `Copy 2`) → Sheets › Duplicating a sheet.
- Copy: what is given (whole views with annotations, drawn items, hatches, local sections; `view_items`; `notes`; `sketch`; `anchor` as middle of places); unknown id or nothing refused → Copying and pasting › What is copied.
- Paste: fresh ids, `offset` / `at` less `anchor`; view items keep place on their view, tables and sheet items move; references follow copies (parent, center pattern / centerline pick, local section lines); model references stay; letters: next free section/detail letter, next free datum letter with frames following; view without parent / annotation without view refused in words, drawing unchanged; cut sheet neither duplicated, copied nor pasted → Copying and pasting › Pasting, and Sheets (cut sheet sentence).
- Code (`sheet_copy.rs` `DrawingSheet::items`, `Drawing::paste_items`, `Drawing::duplicate_sheet`; `drawings.rs` `DrawingCommand::DuplicateSheet`, `PasteItems`, `copy_items_json`) → Sheets and Copying and pasting Code lines.
- Test `duplicate_sheet_tests.rs`: duplicate part → Sheets tests; paste part (pasted at a point and moved, same and other sheet, refusals, cut sheet) → Copying and pasting tests. App link → both sections.

### Shop drawings of the wooden parts (mitcad#2604) (old 1675)
- dropped (history): "Step 5 of mitcad#2604" and the ticket number.
- `add_shop_drawings` row (bodies default order, name, result, undo step) → Shop drawings (table); the "Casework's panels" note from the schema added (contra-F1.md); the schema's two examples added as JSON.
- The drawing's sheets: base view rule, projected views, text notes (sizes, content, cut list link, Joints lines) → Shop drawings.
- Refusals in words → Shop drawings.
- Code, schema, tests → Shop drawings.
- Panels nested on sheets (`nested` in the cut list's `sheets` rows, link, tests) → Shop drawings, "Panels nested on sheets" ("add `nested`" became "have `nested`").

### Pasting drawing items into another drawing or design (mitcad#3893) (old 1841)
- dropped (history): "GitHub mitcad/Mitcad#1251", the pointer to the earlier section as "what … gave", ticket numbers (also mitcad#3661 in the row), "as before" in the result cell (replaced by the full result).
- `copy_drawing_items` new field note (`views` may name linked views; `items.linked`) → merged into the one `copy_drawing_items` row and "What is copied".
- `paste_drawing_items` `from`, `other_design`, result listing linked views' ids → merged into the one `paste_drawing_items` row.
- Both JSON examples → Copying and pasting.
- Linked view pasting → Pasting.
- Into another drawing rules (references hold; parent / view needed; refusal words; target's fresh ids and letters) → "Into another drawing of the same design" ("one no longer there" → "one that is gone").
- `other_design` rules → "From another design".
- Code (`PasteSource`, `Drawing::paste_items_from`, `SheetItems::linked`, `PasteItemsCommand`, `DrawingCommand::PasteItems`), tests (`paste_elsewhere_3893_tests.rs`, `linked_view_tests.rs` test name), app link → Copying and pasting.

### Import Template…: a drawing template read from a file (mitcad#3855) (old 1892)
- All of it → Drawing templates and revisions › Import Template…: a template read from a file: the field table, result, id rule, notes, properties, no undo step, the mapping bullets (sheet and frame, title block, fields, revision table, projection and standard), notes list, refusals.
- Link "(*Drawing templates and revisions* in `commands-2.md`)" dropped as redundant (it is the parent section); "mitcad#5159, 'A revision table in Edit Title Block'" → a link into drawing-annotations.md.
- Class file IO → the templates' Classes paragraph. Tests (`template_import::tests`, `template_import_3855_tests.rs`) → Tests of templates and revisions.
- `add_drawing` and `edit_drawing_sheet` take the imported data as `template` → also in "Choosing a template".
- dropped (history): ticket numbers only.

### Drawing templates and revisions (old 3508)
- dropped (history): "(mitcad#707 phase 4", mitcad#2325, #1088, #758, #722, #725, #2483 numbers; "as before" in the template row's Result cell.
- Template definition, sheet's own copy, simple title block → section intro.
- Three places (built-in with sizes/margins/blocks, blank; user; project) → intro list (Blank's "listed after ISO and ANSI" from old 4134 merged).
- Template file form → intro (with `show_frame`, `show_title_block`, `images` added from old 3998, size per Sheet sizes); field label/text drawing rule → intro.
- Names table (all rows) → intro table (`size` row adds the custom size text from old 4016).
- The `add_drawing`, `add_drawing_sheet`, `edit_drawing_sheet` `template` row → prose "Choosing a template" (plan: these names' rows live in main); `import_drawing_template` data accepted added.
- Revision rows and `save_drawing_template` row → table "Revisions and saving a template" (date format `YYYY-MM-DD` and "`revision` is refused" on add from the schema).
- `drawing_templates` query → prose paragraph (plus `show_frame`/`show_title_block` listing from old 4136).
- `drawing` query's sheet `template`, `title_fields`, `revisions`, `next_revision`; the drawn groups; views' area with revision room kept clear from the start; hole table keeps clear; exports → paragraph after the query (frame/title_box/title_block_layout merged from old 4084).
- Refusals → Refused paragraph (margins rule qualified "while the frame is drawn", contra-F1.md; image refusal merged).
- Classes; saved/undone/compared/copied → Classes paragraph.
- Tests → Tests of templates and revisions.

### Drawing templates of one's own: sizes, images and the title block (mitcad#1625) (old 3998)
- Intro (company formats; code files; title block editor link) → spread: code files into the templates intro and Images' exports list; editor link → "The title block edited on the sheet".
- Custom sheet sizes (where given, the object form, range, orientation turns nothing, templates, `save_drawing_template`, query forms `custom`, `500 x 300 mm`, exports, refusals) → Sheets › Sheet sizes.
- Images in the title block (form, limits, detection, carried with the sheet, fitting, drawn under lines, query group item, SVG/PDF/DXF/DWG handling, usvg, fonts and Droid Sans, raster outlines, warnings with their texts, masks and filters, refusals) → Drawing templates and revisions › Images in the title block. "Template files may be 16 MB" → templates intro.
- dropped (history): mitcad#1627 and #1637 numbers.
- The title block edited on the sheet: the `edit_drawing_title_block` row (kept as a row: a drawing-annotations name), replacing behaviour, ISO copy `custom`, refusals, query's `frame`, `title_box`, `title_block_layout` (→ the templates' `drawing` query paragraph), JSON example → Drawing templates and revisions › The title block edited on the sheet (row's mitcad#2325, #5159 numbers dropped; "in commands.md" → link to drawing-annotations.md).
- Tests (`title_block_tests.rs`, `template.rs`, `pdf_image.rs`, `svg_image.rs`, `ui-drawing-title-block-test.sh`) → Tests of templates and revisions (the custom size part also in Sheets tests).
- Templates without a frame or a title block: both options default true and left out of files ("so that every template and design before reads and writes as it did" → stated as a rule: a file without them reads with both on); the naming note; `show_frame: false`; `show_title_block: false` (checks skipped, layout kept "needed as before" → "still required", Blank's empty block, editor starts from it, sheet values kept); views' area ("as before" dropped, the rule kept); Blank listed after ISO and ANSI (→ templates intro); query/`drawing_templates` listing (→ templates' query paragraphs); `edit_drawing_title_block` sets options and its refusal text (→ The title block edited on the sheet); exports; JSON example; tests (`blank_template_tests.rs` "an old template read as before" → "a template without the options read with both on"; `template.rs`; UI tests) → Templates without a frame or a title block and Tests.
- dropped (history): ticket numbers.

### The drawing book (mitcad#2448) (old 4510)
- Book definition, references, `source`/`drawing`/`name`, cut sheets not offered, saved as `drawing_book` → The drawing book intro (`D3` id form and "or null" from the schema).
- `set_drawing_book` → table row (fields with `title`/`cover` meaning from the schema) and the rules paragraph (own drawing's name, undo step recomputes nothing, same book no step, twice / empty source refused, drawings not looked up: "may be unreadable for now" → "for the moment"); JSON example kept.
- `drawing_book` query and its field table ("its name now" → "its current name"; "no longer linked" in prose → "not linked any more"; the quoted problem messages kept verbatim as they are the code's words; mitcad#929 dropped) → same section.
- Linked drawings read from the file → kept ("as it is now" → "as it is").
- `drawing_book_sheets` query → kept.
- Classes, application, code, tests → kept.
- dropped (history): ticket numbers.

## Worker F2a: old sections → new place

### Section hatching per body (mitcad#3135) — old 641
- ISO 128-50 / 128-44 rules; cut faces knowing their body (sections, details, broken views, bounded sections); one pattern per body per sheet; the six patterns in order; 0.5 mm touching distance; plain 45° at 2.5 mm for a body touching none; the view's Hatching switch (`hatch`) turning all its hatching off and not counting for touching; `export_drawing` without a stored drawing hatched alike → Section hatching per body ("What a sheet draws by itself"). Added: a local section's cut faces also hatched per body (from old 1035, merged here).
- `not_sectioned` library flag, docs/libraries.md link, kernel does not cut them, no cut faces/hatching, edges hide and are hidden (`ViewSpec::uncut`); one wholly on the taken-away side not drawn → Section hatching per body > "Not sectioned" (the ball-set example kept as a present-tense example).
- `hatches` on the sheet (file, `drawing` query), `body`/`occurrence`/occurrence alone incl. subassemblies, `angle` 45/135, `spacing` 0.5–20, `sectioned` true/false, precedence body > occurrence > deeper occurrence, field by field; fixed pattern kept, others keep clear → "The sheet's choices".
- `edit_drawing_hatch` row (all fields, result, both undo steps) → kept as THE row (main entry).
- `drawing_hatch` row → kept as THE row (main entry).
- JSON examples (3 cmd, 1 query) → kept unchanged.
- Refusals with their words (spacing range, angle, `of: component` outside a component, what the view does not show, point on no body, cut sheet) → kept.
- Edit Hatching… in the context menu → kept.
- Code and tests list → kept (the reported-design test description kept without its ticket number).
- dropped (history): "so a drawing without touching bodies is hatched as before"; "still turns all of its hatching off" (the word "still"); "(mitcad#3228: … was drawn whole in front of that cut)" turned into the present rule example; ticket numbers mitcad#3135, mitcad#3228.

### Local sections of drawing views (mitcad#3519) — old 1027
- Definition (in-place cut of a view, boundary + depth, front = nearest point, cut faces hatched as a section's, per-body pattern, uncut bodies whole, outside the boundary as the style says, any number, no overlap) → Local sections (intro). Allowed views changed to base, projected or auxiliary (contradiction C1).
- `add_local_section`, `local_sections`, `local_section_depth`, `remove_local_section` with their forms → Local sections > Adding and editing local sections.
- Refusals and the undo step `Edit view <id> of <drawing>` → same subsection (message as the code words it, C1).
- Details show local sections; projected views, section views and an export's own sections do not; depth deeper than the bodies; mesh-only bodies not cut; shaded views; picks, `drawing_hatch`, print and exports agree → same subsection.
- `drawing` query `local_sections`, file form → same subsection.
- Code and tests, the app/COMMANDS.md panel link → same subsection.
- dropped (history): "GitHub mitcad/Mitcad#1169" (replaced by "a broken-out section"); "Outside the boundary the view stays as it was" reworded as a present rule.

### Local section boundaries (mitcad#3589) — old 1134
- The thin continuous boundary line (ISO 128), never hidden, on sheet, details, print, exports, exactly along the cut → Local sections > Boundaries.
- `shape` straight/freehand/spline with every detail (half waves of 1/24 length, heights 1/10, Catmull-Rom centripetal, Bézier per side) → Boundaries.
- `sketch_at` (3 mm reach, 0.5 mm joining, line ends moved to meet, arcs within 0.00001 mm, whole circle alone, shape `sketched`, `sides`, linked `sketch`, lines stay drawn, no `boundary` with it) → Boundaries.
- Refusals → Boundaries ("every refusal of mitcad#3519" written as "the refusals of every boundary", listed).
- Kernel input (`LocalCut::sides`, points as `boundary`, `clip_in_region`/`section_in_region`, `Region::sides`, 0.0001 mm vertex tolerance); shading, picks and overlap use the points → Boundaries.
- `drawing` query/file `shape` and `sides` forms; turning turns sides → Boundaries.
- Code, tests, panel link → Boundaries.
- dropped (history): "files without `shape` are straight … as before" kept as the rule "a local section without `shape` in a file is straight"; "whose projection and cache key stay as they were" rewritten as "whose corners alone make its projection and cache key"; "since mitcad#3614" dropped.

### Linked sketched local-section boundaries (mitcad#3614) — old 1215
- Link kept as `sketch` (order, first clicked, drawn way), in query and files → Local sections > Linked sketched boundaries.
- Edits follow (set_drawing, which changes trigger, the loop of those lines only, 0.5 mm, later lines do not change it, open loop keeps old sides then follows, other changes leave it) → same.
- Delete refused with its words → same.
- `sketch: [id, …]` given again, its refusals → same (also noted in Boundaries' field list).
- Files with sketched boundaries without `sketch`: copies the line edits do not move → kept as a file rule.
- Code, tests → same.
- dropped (history): "Follow-up of mitcad#3589"; "Lines drawn since" reworded "drawn after it"; "as before" on old files.

### Draft: a time for taking features away (mitcad#3614) — old 1262
- Not a drawing topic: it describes the Draft feature's kernel step. Kept, as the plan allows, as the final `###` of Local sections, "Draft past features in its way: notes on the kernel" (first note), with a sentence saying it describes the Draft feature: `draft_past_features`, 20 s, `build_within`/`TimeLimit`, the refusal words, cancel, `MITCAD_DRAFT_TRACE` line, test `test_build_within`.
- dropped (history): "Follow-up of mitcad#3459"; "the kernel now gets"; "Taking a notch away from a rounded rim could make the kernel grow the rounding across the notch for minutes before it failed (the draft's old way, which mitcad#3459 left …)" — the old failure story.
- Note for the reviewer: these facts belong in the Draft feature's topic (solid-features or dress-ups); that topic's worker may move them.

### Draft: the design's rounding at a notch shorter than the radius (mitcad#3614) — old 1282
- Not a drawing topic. Kept as the second note of the same `###`: the rule of `JoinOverNarrowFaces`/`edgesUnderBlend` (an edge under another rounding's ball only where it runs along its contact, nearest points spreading at least half as far; OCCT port patch 3459 item 4), the drafted notch case it makes valid, the remaining limit (rim alone with radius larger than the walls fails, drafted or not), the tests (`geometry.draft_free_form_rims` with the case's sizes, OCCT lab cases `3614-drafted-notch-shorter-than-radius` and the 3459 case).
- dropped (history): "Follow-up of mitcad#3459, which left the stress design's radius 1.6 unsolved"; "(Fillet refused it; 0.5 built)"; the OCCT-lab trace narrative (rim moving in by 1.31, walls 0.55 and 0.66 long, the old check taking the shorter wall's edge, rounding dropped, invalid from 0.6; before the draft the edge ended at the vertex; not the drafted surface, seam or angle, 0.3 and 1 degree failing alike); "(valid; refused before)" reduced to "(valid)". The design's sizes (25 high, notch 3.8, 3 degrees, radius 1.6, 0.6–1.5 valid) kept in the test description.

### A local section's depth picked on a view across it (mitcad#3854) — old 1719
- Depth value or picked on a view across it; plane through the pick, square to the view, follows the model → Local sections > A local section's depth picked on a view across it (the `###` title kept exact).
- `depth_from` forms (`pick` as `drawing_pick` lists, or `at` as a dimension's click, `want any`); `depth` still given and its role → same.
- What gives a depth (four bullets, 0.0001 mm) → same.
- Which view `v` may be (same base view lineage, square, 1e-6) → same.
- `edit_local_section` with `boundary`/`shape`/`sketch_at`/`sketch`, `depth`, `depth_from` (null gives up) → Adding and editing local sections (the field), with `depth_from` also in the depth subsection.
- `local_section_depth` gives up a pick → Adding and editing (bullet) and the depth subsection.
- One undo step each → Adding and editing.
- Refusals (all, with words) → depth subsection; the `edit_local_section` refusals (index, crossing/overlap, shape alone to/from sketched) → Adding and editing's refusal list.
- Evaluation every time (found again by names, `LocalCut::level`, `geometry::DrawingLocalCut::level`, cache key), level in front/behind, lost pick → warning with its words, cut at value, drawing unchanged → depth subsection.
- `drawing` query and files `depth_from`; pasting a view with its depth view → depth subsection.
- Code, tests (incl. the real-kernel test), panel link → depth subsection.
- dropped (history): "GitHub mitcad/Mitcad#1278 (a broken-out section)" (the term "broken-out section" kept in Local sections' intro); "Follow-up of …" list; "or, now, picked"; "`local_section_depth` … now also gives up"; "(mitcad#3930)" on the real-kernel test.

### Offset and angled sections, section lines drawn again, arrows moved (mitcad#3954) — old 2007
- `path` and `cut` offset/angled with their rules and refusal words; origin/normal/span; `bounded` with a path; both `line` and `path` refused → Section views > The cutting line (bounded-with-path → A section limited to its line).
- Stored `path` form; straight sections without it; files without it → The cutting line ("Stored").
- Cut (`ViewSpec::section_path`, `CutPath`, cache key, clip per leg, angled split by the bisecting plane, `drop_transition_lines`, surface-only bodies) → "Cut".
- Mark (chain, thick at ends and 3 mm at corners, end legs run on across the box unless bounded, ARROW_REACH 6 mm, angled second arrow) → "Mark" (merged with the old 4581 mark facts, C3).
- `edit_drawing_view` `line`/`path`, what the view keeps, undo label; `arrow_move`/`arrow_reset` with offsets, file, no projection, undo labels, refusal words; `flip` with a path → "Editing a section's line and arrows".
- `drawing` query `cut`, `arrow_offsets`, `cut_line` fields → same.
- Code and tests → same.
- dropped (history): "files without it read as before" kept as the rule; "(a straight one swaps them, as before)" → "a straight one swaps them"; "the cut unchanged" in the test description → "the cut the same".
- Added from code: an auxiliary view's arrow takes `arrow_move`/`arrow_reset` with end 0 (link to Views; stated by F2b's old 518 fragment).

### Cross-sections beside section views (mitcad#3892) — old 2090
- Section types (ISO 128-44), section view vs cross-section, removed vs revolved → Section views > Cross-sections.
- `section_type`, `placement`, revolved implies cross-section, refusal words, line needed edge on, `at` ignored → same.
- `edit_drawing_view` with the two fields, what stays, transitions, line drawn again centres it, refusal `view N has no section type` → same.
- Removed cross-section with a path; revolved with a path refused (words) → same (merged with old 2169).
- `drawing` query `section_type`, `placement`; file only when not default; old drawings read as removed section views and written again as read → same (as a file rule).
- What the kernel draws (cross_section on CutPlane, sides seen and sharp, no HLR, surfaces/open meshes give curves, uncut shapes' outline not hatched, `analysis::section`/`section_within`, `add_cross_section`) → "What the kernel draws".
- A revolved section on the sheet (axes, scale, no turn, no label unless given, no mark, axis through origin, origin moved to the middle of the cut depth, anchor and place, moves/turns/scales with parent, PDF/DXF/SVG) → "A revolved section on the sheet".
- Code and tests → merged code/tests paragraph.
- dropped (history): "as every section was before"; "(`line`, mitcad#3954)", "(mitcad#4013, below)", "(within the bound … mitcad#2479)", "(`uncut`, mitcad#3135)" ticket numbers; "a drawing from before read unchanged" → "a drawing without the fields read unchanged".

### Cross-sections along offset and angled lines, revolved ones narrow (mitcad#4013) — old 2169
- Removed cross-section along an offset/angled line: how made (add with path, edit section_type), one undo step; what it draws per leg, angled second leg turned, no line at jogs/bend, uncut shapes' outlines in legs' planes and no transition line → Cross-sections (bullet and the second paragraph of "What the kernel draws").
- Revolved with a path refused when added or edited, view stays → Cross-sections bullet.
- Revolved drawn narrow (`LinePens::narrow`, `line_pens`), view's own line choices still apply, removed keeps wide → Cross-sections > "Pens".
- Kernel (`section_path::cut` with `keep` false, `add_cross_section_cut`, `drop_transition_lines`) → "What the kernel draws".
- Code, tests (named test functions, geometry tests, UI test) → merged code/tests paragraph.
- dropped (history): "(mitcad#4032)", "(mitcad#3892)", "(mitcad#3954)", "(mitcad#1546)" ticket numbers (the last replaced by a link to Line styles in drawing views).

### A fillet's cut in a section through its axis (mitcad#4324) — old 2543
- The circle cuts of torus and sphere faces (0.001 mm), pieces as picks → Section views > A fillet's cut in a section through its axis.
- `on_cut` form and meaning, found again each draw; `point` start/end/center; Radius/Diameter/Auto; `drawing_pick` `seen: circle`, `alone: true`; side outline arcs replaced; other views and planar/cylinder cuts keep their picks; torus cut off its axis; no extreme points; the two error messages → same.
- Code and tests → same.
- dropped (history): "(mitcad#1361)", "(mitcad#1694: `side`)" → "(`side`)", "(mitcad#4047)"; "a saved `side` pick still resolves as before" → "still resolves"; "are unchanged" → "keep their own picks"; "a section that no longer cuts the face" → "a section whose plane does not cut the face" (the error message keeps its words as the code writes them).

### Edges a detail view's circle cuts (mitcad#4411) — old 2626
- An edge picked whole is the drawn piece (clip rules per edge kind, the annotations that take it, 1 mm extension offset, whole circles, no piece → error words, annotation broken, section cut first) → Detail views > Edges a detail's circle cuts.
- One straight edge alone measures the drawn piece (Auto, `detail_start`/`detail_end` substituted) → same.
- `detail_start`/`detail_end` picks (definition, found again, end inside → start/end, only real cuts offered, drawing_pick, pick list name, drawing_corners, refusal words, free-form edges none) → same.
- What is not affected (views without circle, section cut, broken views, edges inside, drawn lines) → kept as a present-tense sentence.
- Code and tests → same.
- dropped (history): "GitHub mitcad/Mitcad#1522: a dimension to an edge a detail's circle cut drew its extension line from the edge's end far outside the circle, past the sheet's border, and nothing offered the points where the circle cuts the edges. A detail now sees an edge as it draws it" (the last part kept as a rule); "keeps its whole length, as before" → "keeps its whole length"; "Where the circle no longer cuts the edge" → "does not cut"; "Older files have no such points and read as before" (no rule left: a file without such picks simply has none); "Unchanged:" list → "are not affected".

### A section limited to its line (mitcad#2479) — old 4581
- Whole plane by default; the mark of a full section across the whole parent → Section views > A section limited to its line, and the "Mark" paragraph (C3).
- `bounded`: default the drawing's `sections_along_line` (C2), what goes, what is cut and hatched, the rest whole, the flange example, mark along the line; `edit_drawing_view` `bounded` and its two refusal words; `drawing` query `bounded`; no bound for a parentless section → same.
- Extent everywhere (`CutPlane::bound` with direction, from/to, `span`; shading; picks behind the plane; details; sheet; SVG/PDF/DXF); cache key → same.
- File form (`"bounded": true`, left out when false) → same; a section without it cuts the whole plane.
- Geometry (`clip_within`, `section_within`, `Strip`, the same attempts as `clip`, mesh error, `DrawingViewSpec::section_bound`) → same.
- UI option Only Along the Line, panel check box → same.
- Tests → same.
- dropped (history): "Its mark on the parent now shows that extent: … not along the two clicks"; "A drawing saved before it has no `bounded`: its sections stay of the whole plane, their geometry as before; only their marks now run across the parent" (kept as the rule "a section without it cuts the whole plane"); "(off)" on the UI option (the default is the drawing's setting, C2); "a file from before" in the tests → "a file without `bounded`".

## Worker F2b: Views, Flat Pattern views

### A Flat Pattern view turned to its other side (mitcad#4781) (old 88)
- the two triggers (Flip, Seen From), reversed eye and x axis, mirror about the view's origin → Flat Pattern views > What a view keeps follows its blank ("The other side").
- details' circles mirrored, detail place stays; breaks' mirrored bands; every annotation kind's mirrored places, ordinate `turn` 180, finish symbol rotation, center mark ends swapped, default places stay, tables stay → same, bullets.
- drawn items and local sections mirrored (the reference to mitcad#4827) → same, last bullet (merged with old 253's list).
- mirror from the axes before/after, turned views, breaks by quarter turns; Flip one undo step; Seen From turns every view in every drawing, one undo step `Edit Flat Pattern`; a linked component's drawing keeps its places; Show Flat Pattern carries nothing; another fixed panel carries → same paragraph and "Another fixed panel".
- Code and Tests lines (annotate_mirror_4781_tests, flat_pattern_flip_follow_4781_tests, cli.drawing_flat_pattern_flip_follow) → the Code/Tests paragraph at the end of Flat Pattern views.
- dropped (history): "as before" of the Flip undo step; "since mitcad#4827" of drawn items; the cross-reference wording "commands-2.md, "Flat Pattern views"" (it is this section).

### Breaks in line with the parent (mitcad#4712) (old 150)
- in-line projected view shares its plane's coordinate, first and third angle alike → Views > Projected views.
- Inherit Break: derived bands, `view_map`, `aligned_place`, add/edit `inherit_breaks`, refusal words, `add_break`/`breaks` across the shared axis turning it off, refusal with `inherit_breaks: true`, out-of-line does nothing, query fields → Views > Breaks ("Inherit Break").
- `edit_break` with refusals → Views > Breaks ("A break's sides by number").
- Break snap via `drawing_pick` `break` (three steps), grid, the application's Break tool, Shift/Alt → Views > Breaks > Where a Break's clicks snap.
- a break without `gap` on a parent's band takes its gap → Views > Breaks.
- view panel fields; Code; Tests → Views > Breaks.
- dropped (history): "GitHub mitcad/Mitcad#1609"; "(mitcad#4635)" twice; "Without `break` the query answers as before" rewritten as "as for any pick"; "A view of a design file written before has it off" rewritten as a rule on a file without the field.

### What is drawn in a Flat Pattern view follows its blank (mitcad#4827) (old 253)
- lines, hatches, arcs (centre, direction, references), texts by their letters' box, local sections (sides chained, sketched ones linked, depth kept) → Flat Pattern views > What a view keeps follows its blank, last bullet of "The other side".
- another fixed panel: `stationary`, `panel_x`, turn and move from the fixed panel's place, what is carried (circles, breaks by quarter turns with the refusal, annotations, drawn items, local sections), stored direction, one undo step, Seen From first then move → "Another fixed panel".
- the mirrored lay-out of a panel whose frame sees the other side, and the carrying by `SketchItem::mirrored`, `LocalSection::mirrored`, breaks turned over on y first, `mirrored_with_view`, a leader's text without picks → last paragraph of that subsection, stated as the rule for a Flat Pattern without the Seen-From frame (see contra-F2b.md).
- no projected or cut views, so only its details share its coordinates → Flat Pattern views, "No projected, auxiliary or section views" bullet.
- the L with both panels seen from the Seen From side, the Flange fixed turning a half turn → "Another fixed panel" with a link to sheet-metal.md.
- Code (incl. `Document::flat_pattern_with`, `BoundarySide::mirrored`) and the three tests → Code/Tests paragraph.
- dropped (history): "(mitcad#2280)", "(mitcad#4967)", "Since mitcad#4967", "(now public, …)" reduced to "(public, …)", "the mirror is what an edit of a Flat Pattern saved before it does" (restated as the rule for a Flat Pattern without the Seen-From frame).

### Auxiliary views (mitcad#5184) (old 518)
- every bullet (add with `edge`, refusals, `at` and side, `flip`, `letter`, `scale`, file form, axes, alignment and its moves, the `drawing` query's fields, letter and arrow moves, group `view-arrow`, exports, what it takes), the JSON examples and Tests → Views > Auxiliary views; its row in the view-type table.
- "A Flat Pattern view takes none" → Flat Pattern views bullet and Auxiliary views (refusal).
- dropped (history): "Files without auxiliary views read and write as before" (nothing to state: such files hold no such view).

### An auxiliary view of a Flat Pattern view (mitcad#5235) (old 591)
- refusal of a Flat Pattern parent (or detail of one) before the edge is looked for, the code arm → Views > Auxiliary views, first bullet.
- projected and section views get the same refusal from the drawing's check → Flat Pattern views bullet.
- test `a_flat_pattern_view_has_no_views_projected_or_cut_from_it` → Auxiliary views Tests.
- dropped (history): "as before".

### Out-of-date views (mitcad#3649) (old 1353)
- all of it (scope, add/edit rules, refusal words, `warn_out_of_date`, the query fields `missing`/`gone`/`out_of_date`/`out_of_date_from`/`out_of_date_views`, `drawings` contents, JSON example, `include_view_warnings` and its marks, Code, Tests) → Views > Out-of-date views; the `warn_out_of_date` refusal words added from the code.
- dropped (history): "GitHub mitcad/Mitcad#1244"; "(mitcad#1293)"; "now also records" → "also records"; "A design file written before mitcad#1293 has its views pinned when it opens, now with the whole component's scope" → rule on a file without `subject`; "A view without a scope takes one now" → "takes one then"; "saying so as before" → "saying so".

### Drawing views oriented in their component, and linked drawing views (mitcad#3661) (old 1544), with ### Orient In (1546) and ### Linked drawing views (1601)
- Orient In: all of it → Views > Orient In: a base view's frame; refusal words for another view's frame taken from the code (`only a base view is oriented in a frame of its own; …`).
- Linked drawing views: all of it → Views > Linked drawing views.
- dropped (history): "(what every view was before)" of `assembly`; "(every view of a drawing before this change) opens as `assembly`, as it was" → rule for a view without the field; "(mitcad#5188)" twice; "as it is now"/"no longer linked" reworded to the present.

### A Flat Pattern view's Flip (mitcad#4696) (old 2836)
- all of it (`flipped` in the subject, examples, default and file form, refusal, the evaluation of the other side, pens/notes/Bend Table, picks of bend lines, query `flipped`/`seen_from`, what it leaves alone, the per-side cache, Code, Tests) → Flat Pattern views > Flip: the other side of the blank; `flipped` and `seen_from` also in the query list of Flat Pattern views.
- dropped (history): "a drawing written before it opens following the body's Seen From" → rule on a view without the field; "an older view" in the test list → "a view without the field"; "commands-2.md, "Flat Pattern views"" reference.

### Drawings in the design (old 3160), lines 3289-3387 only
- `place` and views sharing an axis → Views (Place).
- the view-type table (base, projected, section, detail rows, all fields, defaults and placement rules) → Views, the type table (plus an auxiliary row and `frame`, `camera`, `explode`, `inherit_breaks` named).
- `scale`, `style` (incl. `edges`, isometric hidden edges, section without hidden edges, `shaded` colours, `polygonal`), `label` defaults → Views ("What every view takes").
- the base view's subjects → Views > Base views.
- "A drawing keeps what was put into it" with the Update from Model, its undo step, the refusal (words corrected from the code, see contra), gone bodies and warnings, title block material/mass, File › Export Drawing's layout, the file form and the pinning of a file without `subject` with the `recompute` notice → Views > Base views.
- `edit_drawing_view`'s fields, moves taking views along, `aligned` rules, breaks' form and own-view rule → Views (Editing a view, Kept in line) and Views > Breaks.
- refusals → Views (Refused), with the drawing-level ones (two drawings of one name, last sheet's deletion) named as the drawing commands'.
- turning a view with sections or details: they follow → Views (Refused paragraph), with a link to Views turned on the sheet.
- dropped (history): "(GitHub #144)", "(mitcad#1293)", "mitcad#2479", "mitcad#3892" (x2), "mitcad#4116", "mitcad#2660", "mitcad#962, mitcad#1033", "mitcad#2280"; "was refused until mitcad#729; they now follow it"; "A design file written before mitcad#1293" → rule on a file without `subject`; "now" of the 3D view in the `design` subject; "older MitCads read the list as chosen bodies" → "other MitCad versions read …".

### Drawing defaults, sketches, patterns and turned views (old 3621), lines 3712-3748 only
- `rotation` (range, pivot, detail refusal, axes, views from it, projected view out of line, isometric stays pictorial, query/file, group id) → Views > Views turned on the sheet; the detail refusal's full words from the code.
- "Views that follow a turn" (both cases, breaks' quarter-turn refusal with its full words, `along` drops `turn`, undo steps) → same subsection.
- dropped (history): "no longer keeps in line" → "is not kept in line"; "the view no longer sees them" → "does not see them any more".

### Flat Pattern views (mitcad#2280) (old 4415)
- all of it (subject fields, the blank's settings, direction rule and refusal words, bend lines and pens, notes and `bend_notes` refusal, annotations and bend-line picks, no projected/section views and refusal words, the error of a pattern that cannot be made, following the model, the query's `flat_pattern` fields with `tears`, file form, Tests, the application's two commands and UI tests) → Flat Pattern views.
- dropped (history): "(mitcad#2241)", "(mitcad#4188)" (a link to the Tears section instead), "the auxiliary since mitcad#5184", "(mitcad#2446, app/COMMANDS.md; …)" kept as app/COMMANDS.md and the UI test's path.

### Hidden views and annotations, and the sheets' contents (mitcad#2620) (old 4638)
- all of it (hide/show of views and annotations, undo steps, what is not hidden with the refusal words, what a hidden view takes along, sections' and details' marks, a laid out section's mark, query fields, `drawing_pick`, annotations `shown`, export and print, title block counts, the `drawings` query's sheet `frame`, `title_block`, `contents`, Tests) → Views > Hidden views.
- dropped (history): "GitHub mitcad/Mitcad#679"; "a MitCad from before reads no such field and refuses the file" → "a MitCad version without the field refuses such a file"; "`views` stays the count" → "`views` is the count".

## Fragments from other topics (taken into Views; main replaces them with links)

- drawing-annotations.md, "Thread Symbols: each drawing view's own (mitcad#4690)", lines 25-36 (the `add_drawing_view` and `edit_drawing_view` bullets: default by isometric/shaded worked out once, the view's own setting, refused for linked views and cut sheet parts) → Views, "What every view takes", `thread_symbols`. The section's other bullets (what the symbols draw, the `drawing` query's `thread_symbols`/`threaded`, files without the field read with it on) stay there; the file rule is repeated briefly here.
- assemblies.md, "Exploded views (mitcad#2113)", lines 4824-4829 (`explode` of `add_drawing_view`/`edit_drawing_view`: a view's name, `""` assembled, views from it take their base view's, giving one of them `explode` refused, the explode view of the drawing's component) → Views > Base views, `explode`. The drawing behaviour (offsets, trail lines cut by details and breaks, balloons and parts list) stays there.
- drawing-annotations.md, "Fractional inches, alternate units and architectural scales on drawings (mitcad#5022)", lines 305-322 (a view's `scale` as `a" = b'`, its notation kept and written, cleared by another scale; a linked view's notation) → Views, "What every view takes", `scale`, and Views > Linked drawing views (`scale`, `scale_text`). The parsing rules and the eleven offered scales stay there.

## Worker F3: old sections 5-31, 443-517, 2276-2332, 2698-2752, 2785-2835, 2895-3159, 3204-3275, 3439-3465, 3897-3979, 4705-4795

### A linked design's shaded view without its edges in DXF and DWG (mitcad#4720) (old line 5)
- the linked view's faces alone on the sheet/PDF/SVG/print, its strokes in DXF/DWG line work; `Composed::kept_strokes`, `LinkedDrawn::kept_strokes`, `placed_kept_strokes`, group id `L<id>`, `Composed::line_work_sheet`; a Base View of a linked component drawn as own views → Shaded drawing views > Shaded views without their edges (the paragraph after the bullets).
- Code pointers (`lib.rs`, `drawing_linked.rs` `draw_in_source`, `placed_kept_strokes`, `drawings.rs` `draw_sheet`) → the same subsection's Model line.
- Tests (`linked_shaded_edges_4720_tests.rs` with what it checks; `its_groups_move_to_its_place_with_its_id`) → the same subsection's Tests.
- reworded: "needs nothing more" → "is drawn as the design's own views are".

### Shaded drawing views show the nearest face (mitcad#5141) (old line 443)
- which views can be shaded (base, projected, auxiliary, detail of one, several bodies/components, local sections) → Shaded drawing views (intro).
- painting order from overlap; pairs, faces through each other split, circles of three broken → Shaded drawing views > The nearest face in front.
- each polygon keeps gradient and light; whole triangles farthest first without overlaps; Edges option, strokes, unshaded views, cross-sections never shaded, DXF/DWG, box, picks, annotations independent of the order; cache key `drawing-shade-v3` → same subsection (cross-sections never shaded → intro).
- `drawing_shading_check`: fields `drawing`, `sheet` (0), `view`, `samples` (1-4000, 400), sampling rule, both JSON examples, answer fields and meanings, `errors`, points on edges left out → same subsection, the Query row plus prose and examples.
- Code and tests (with what each test checks) → same subsection.
- dropped (history): "now worked out ... not from their middles' depths" as a change; "painted by the middles, such walls showed over the fillets as arcs and thin strips" (old bug); "shadings kept before are made again" (the cache-key bump's effect on old caches). The middles-first comparison is kept only where the tests' descriptions need it ("each shown wrong when painted by their middles' depths").

### Hidden edges in isometric views (mitcad#4116) (old line 2276)
- the rule, when a view is isometric, sections draw none (`no_hidden_lines` `"section"`), isometric null; own Hidden Edges, starts off; the mark `isometric_hidden_lines`; query style of an unmarked view; layout without hidden edges; files without the mark read off and saved so, turning it on marks it; explode views' hidden edges at the explode place, trail lines' phantom pen; sheet/print/exports the same → Lines of a view > Hidden edges in isometric views.
- Code and tests → same subsection (the `stored_tests` test named by its function, `isometric_views_and_sections_say_why_they_show_no_hidden_edges`).
- dropped (history): "until now an isometric view drew none whatever its style (mitcad#2447)"; "The `"isometric"` value of `no_hidden_lines` is gone"; "(which drew nothing)" and "so that every existing sheet and its exports look as they did" (kept as the rule "a file without the mark reads … with it off, and saves it so again"); ticket refs mitcad#729, mitcad#2113.

### Hidden and tangent edges per body in drawing views (mitcad#5158) (came with dev after the split)
- `edit_drawing_body_edges` (`owners.tsv` row added: the section came after the owners were mapped): the choice per body or occurrence, its fields (`body`, `occurrence`, `hidden`, `tangent`, `reset`), the four JSON examples and the answer, what wins (body over occurrence, deeper over outer, else the view's switches with the isometric rule; a section none), views taking their parent's style, an occurrence's choice clearing those within it, an empty choice going, the refusals and the two undo steps, the drawing (projected with hidden/tangent lines when any body wants them, each body keeping its own, the order of the step, lines of no known body, the outputs, `view_key` unchanged without choices), picks and automatic centre marks → Lines of a view › Hidden and tangent edges per body (the command's row plus prose).
- the view's `body_edges` in the `drawing` query → also listed in Drawings in the design › What the `drawing` query gives of a view.
- Code and test → same subsection, with `PlacedView::draws_hidden`/`draws_tangent` added (what the picks and the centre marks read).
- dropped (history and outside pointers): the issue tracker reference; the ticket numbers; "drawn as before (the same projection, the same cache key)" restated as the rule; the pointer to app/COMMANDS.md's picks section replaced by the link to What a click takes.

### Shaded views and per-body edges (came with dev after the split)
- the shading's cache key leaves out the view's Hidden Edges, Tangent Edges and the per-body choices, so changing them shades nothing anew → Shaded drawing views › The nearest face in front (with the cache key), and a bullet in Hidden and tangent edges per body.
- dropped (history): the specks along a rim "are gone with the visible painting order of mitcad#5141" (an old bug; the painting order itself is described in The nearest face in front); "This change adds only", "no longer holds".

### Shaded views sent once, and a dragged balloon's preview (mitcad#4558) (old line 2698)
- many shaded areas, 8 MiB `response_too_large`, `geometry: false`; `known_shading`, `shade_key`, `shade_count`, `shades_kept`, what changes the key and what keeps it; `shade_limit` with `cached`, `uncached`, `shaded_areas`, no limit without `known_shading` → Shaded drawing views > Shaded areas sent once.
- cache areas shared, `PlacedView::shading` an `Arc` → same subsection (stated as the rule, not as a change).
- balloon drag preview via `drawing_snap` (group, number from the first parts list, own view's lists first, `?`, leader, box; off-grid `snapped: false`, `move`, `text_offset`; on the grid snapped with the preview) → Shaded drawing views > A dragged balloon's preview.
- Code, tests, app pointer (`app/COMMANDS-2.md`, "Shaded assembly sheets kept responsive") → after the balloon subsection ("Code of the two").
- dropped (history): "about 670 000 on a sheet of two such views" (a measurement of a reported sheet); "they made each edit of the sheet ... compose, encode and read them all again" (old cost); "The query's answer and its limits are unchanged for whoever asks it as before" → restated as "answers every item to whoever asks without the two fields"; "no longer copies a view's shading" → restated as the rule; "on the grid as before" → "on the grid it is snapped".

### Shaded drawing views without their edges (mitcad#4621) (old line 2785)
- `edges` field, default true, file only when false, file without reads on; JSON example; where it applies, what goes, what stays, DXF and DWG → Shaded drawing views > Shaded views without their edges.
- Model/App code and tests → same subsection.
- dropped (history): "so drawings saved before it read with it on and draw as before" → kept as the rule "a file without it reads with it on"; "made as before", "unchanged", "the strokes as before" → restated in the present tense.

### Drawings (old line 2895; `export_drawing`)
- the command, what it draws, kernel sources (`project_view`, `round_holes`, `threads`), OCCT path → Exporting drawings (intro) and How views are projected (intro).
- tangent edges (0.001 rad, found on a copy, reason: OCCT goes by stored continuity), seams not drawn incl. sweep seams, own angle measure and its reason (derivatives in face parameters, fillet between tori), contour-search edges drawn only where they are outlines (torus meets cylinder), polygonal chord rule with the fillet-tip neighbour rule, seams/smooth edges on an outline drawn as outline (0.0001; split shafts, seam on outline), polygonal chord rule (half a degree), the outer contour to a fillet's tip, polygonal never hides outer contour (twice the deviation, one side; the tube bottom circle stays hidden), the algorithm's reason → Lines of a view > Tangent edges, seams and outlines.
- JSON example and the `Field | Default | What` table (every row) → Exporting drawings; the `exact` row's long text (free-form faces, B-spline counts, coincident B-spline pairs with the railing example, lines/arcs/polylines, 0.02 mm on the sheet, 0.1 mm at 1:5, 1.5 × 1/2000 of the size, only those bodies and overlapping ones, others exact unless slow, fallback and mesh bodies) → How views are projected > Exact and triangulated views, the row links there; the `hidden_lines` row links to Hidden edges in isometric views.
- layout without `drawing` (`auto_drawing`), `add_drawing` with `layout` → Exporting drawings.
- the sheet (ISO 5457 frame, ISO 7200 title block contents, hole table, view grid by projection method, centred) → Exporting drawings, **The sheet**; ISO 128 pens (0.35 visible; 0.18 dims, leaders, tangent, thread roots; 0.18 dashed hidden; 0.13 hatch; 0.5 frame; 0.18 chain cutting plane; `Pen::width`; Line Widths may set others) → Lines of a view > Pens; ISO 129 dimensions and Helvetica → Exporting drawings, **The sheet**.
- hole definition and end-on rule → Exporting drawings, **Holes**.
- details smaller than the pen (0.7 mm, ISO 128-20, `simplified`; fillets/chamfers below 0.7 mm as sharp corners; tangent edges ending there; running-on tangent edges kept and moved onto the corner with the taper rule; edges within 0.7 mm left out; shorter than the pen; tangent edges run on from sharp corners drawn once, longest first, seen by seen; others stay; whole or not at all; hidden never replaces seen; short edges joined; works on projected lines, picks on own edges) and the ctest `cli.drawing_frame_tangent_lines` → Lines of a view > Details smaller than the pen.
- threads by ISO 6410 (all of it: crests/roots/end line, end on, own lines left out, what stays, helix rule, triangulated rule, end-on circles, cross hole etc., `ViewEdge::source`, visibility, pictorial view, taper threads) → Lines of a view > Threads by convention.
- Files (SVG groups, PDF, DXF units and layers, DWG) → Exporting drawings, **Files**; the answer fields → **The answer**; refusals; classes (file IO), MCP `model_export`, `mitcad-cli export-drawing`; tests → Exporting drawings.
- the reported-design test `cli.drawing_placements_reported` → Exporting drawings (last paragraph).
- dropped (history): ticket numbers mitcad#471, #1438, #2447, #2510, #2539, GitHub #729, #2612, GitHub #760, #962, #1033, #1408, #1112, #1671, #2871, #3310, #4116, #4683, #1402, #1447, #728, #2147, #2174, GitHub #527 (the folder name `github-527/` is kept: it is the path the test reads), #3344, #3454, #2976, #1145; old bugs: "such edges were drawn as visible edges with `tangent_edges` false", "drawing half of a fillet's boundary as a visible edge", "the same fillet's boundary was taken for its faces' outline in views from above and from the side", "its sliver triangles had made short pieces of 0.3 to 0.4 mm", "lost its outline lines, wholly or in parts, in a projected view of an assembly", "the outer contour had lost its last half millimetre", "hid short pieces of it, drawing the outer contour broken" (restated as the reason for the rule), "exact edges took half a minute a view on modelled threads", "a frame's rounded tubes … at 1:20 lost every tangent edge" (kept as the rule's example), "it started where the arc ended, about 0.3 mm short of the drawn corner at 1:20".
- dropped (contradicted by the code, see contra-F3.md): "the writer has no dashed line types: hidden edges are told apart by their layer" → replaced by the layers' line types and weights.
- `--drawing D1 [--sheet N]` of `mitcad-cli export-drawing` came from old line 3484-3486 (main's range); repeated here only as the CLI form; main keeps its own sentence or links here.

### The views' projections in answers / Projected once / A view of many bodies / The triangulation follows the view's scale (inside "Drawings in the design", old lines 3204-3275)
- `projections` entries and fields, `bodies` (recorded bodies), `cached`, `polygonal`; cache key (shape versions, placements, direction, style, not place); triangulated projections kept by scale; log lines → How views are projected > The projection cache and `projections` in answers.
- projected inside the command (which commands, 400 ms progress, Cancel), fit scale from boxes, single projection, Cancel abandon (`abandon.rs`, `the computation was canceled`), 300 s `MITCAD_KERNEL_TIME_LIMIT` and `error`, test delay (`RecomputeMonitor::set_test_delay`, `MITCAD_TEST_RECOMPUTE_DELAY_MS=add_drawing_view=3000`) → How views are projected > Projected once, inside the command.
- body-beside-body boxes/copies/triangulations, centre marks' grid, `Kernel::transform_shapes`, threaded polygonal hiding (port patch 1810), setup on one thread (`HLRBRep_PolyAlgo::Update`) → How views are projected > Views of many bodies.
- `SHEET_DEVIATION` 0.02 mm, `ViewSpec::quick_chord_angle` 0.2 rad / scale / twelfth of a turn from 1:3, arcs fitted (five points, three chords), reduced views no finer → How views are projected > The triangulation follows the view's scale.
- dropped (history): mitcad#1033, #1293, #1671, #1997, #2014, #2021; timings "a view of 884 bodies placed them in 0.2 s instead of 2.7 s and hid its lines in 0.5 s instead of 7 to 8 s", "about 1.3 s there", "from 67 s of hidden-line removal to about 9 s (writing its drawing from 78 s to 16 s)"; "instead of measuring every line for each point" (old method); "no longer triangulates … more finely" restated as the rule.

### `cached` and how a view is worked out (inside "Drawings in the design", old lines 3439-3465)
- `cached`: drawn only from the cache, `uncached: true`, no `box`/`group`/`scale`/`groups`, no `projections`, the application's job → How views are projected > Drawn from the cache only.
- how a view is worked out (instances at the marker, cache of 64, picks' bound of 4096 bodies, detail and breaks clipped in Rust by `clip`, shaded faces facing the eye, mirroring placements, `compose::render`, holes tagged per view not under breaks, hole-finding failure a warning) → How views are projected > How a view is worked out.
- dropped (history): mitcad#1997 only.

### Line styles in drawing views (mitcad#1546) (old line 3897)
- everything (purpose, code, `phantom` pattern and its dashes, its pens, the `edit_drawing_line` row, JSON example, what wins, following the model, warnings, query/files/exports, DXF line types and weights, DWG layers only, refusals, application, tests) → Line styles in drawing views.
- dropped (history): "takes `phantom` now", "Since mitcad#1546 a DXF file's pen layers carry …" (restated as the rule), "(… the new ones)" → "for the phantom pens"; the in-file link to "Drawing defaults, sketches, patterns and turned views" → link to Lines, arcs, texts, centre patterns and edge extensions.

### Shaded drawing views in the bodies' colours (mitcad#2660) (old line 4705)
- colours (`body_display_colors`, appearance, import colour, neutral, face appearances), Flat Pattern blank colour, meshing (`face_meshes`, 0.1 mm, 0.2 rad), light per corner interpolated, gradients (`shade` items `from`, `to`, `colors`; app gradient brush; SVG `<linearGradient>`; PDF type 4 mesh), hair-wide outlines, lines over faces, cache by shapes/placements/view/colours, unshaded views lines only; code and tests → Shaded drawing views > The bodies' colours and light. The `shade` item form (`colors[0]` at `from`, sRGB 0–1) comes from old line 3421 (main's range; the `drawing` query's item list) and is repeated here.
- dropped (history): "as before" twice.

### Welds along curves, cosmetic beads on drawing views (mitcad#2745) (old line 4740)
- along curves (points ≤ 1 mm, 16-1000, sweep without twist, intermittent pieces, `length`, `volume`, cosmetic curves, refusal message), cosmetic beads on views (`weld.bead` outline contents, drawn per view, visible/dashed/cut away, 1 mm pieces and the hiding test, other component through links, solid beads as bodies), between occurrences; code and tests → Welds and cosmetic beads on drawing views.
- dropped (history): "is tested" (stated as behaviour), "straight and circular edges are welded as before" → "welded along their lines and circles", "as before" for solid beads.

## Completeness check, worker F4

New sections: `## Picks on drawing views` (Picks), `## Snap to Grid` (Grid),
`## Inserted drawings of many segments` (Dense).

### Snap to Grid: labels, letters, Line, Arc, Break and Detail View (mitcad#4635) — old 32-87
- `drawing_snap` with `point` (fields, `view` grid through its place, `along`, answers on and off/free, three refusals with words) → Grid › What `drawing_snap` snaps ("A point …").
- What the application asks it for (Line/Arc click In the View Clicked / On the Sheet, break side `along` Direction, quarter-turned view's breaks, detail circle's middle and edge, dragged label's or letter's anchor) → same bullet.
- The `drawing` query's `label_at` and `letter_at` (anchors, order, a detail's one `[[x, y]]`), a drag snapping by `point` and sending the difference as `label_move` / `letter_move`'s `by` → Grid › Labels and letters moved.
- A detail's letter moved: `letter_move`/`letter_reset` end 0, undo names, `letter_offsets`' first, from its place up and right, follows the circle, saved; one `letter_boxes` box; refusals (end 1; not a section or detail; file with second offset not zero) → Grid › Labels and letters moved (the second refusal's words follow the code: see contra-F4.md #2).
- "Unchanged" list → stated as rules: commands place where told; Snap off or free: clicks and drags go where given; Section View's clicks and angle snap, a break's gap, a detail's Center X/Y, Radius and circle drag do not snap → Grid › What `drawing_snap` snaps (last paragraph).
- Code and tests (`snap_point`, `PlacedView::label_at`, `detail_letter_at`, `detail_letter_box`, `DetailMark::letter_offset`, `edit_drawing_view`'s letters, `grid_picks_tests.rs`) → Grid code/tests paragraph.
- dropped (history): "Follows … (mitcad#4137), which snapped views and annotations; a view's label, … went where they were dropped or clicked" (what the earlier version did).

### Breaks in line with the parent (mitcad#4712), part "Where a Break's clicks snap" — old 202-228 (F2b keeps the rest of the section, and also records these lines)
- `drawing_pick` `break` with `want: "snap"`, the order 1-3 (band sides within `PICK_REACH` 3 mm near the view's coordinate or the parent's break line, `at`, `seen` `break_side`, `pick` form; the view's points; the grid with `seen` `grid`, `pick` `{"grid": true}`) → Picks › Where a Break's clicks snap.
- The application's Break tool: grid before view's points, `drawing_pick` first, band side wins (`DrawingWorkspace::gridClick`); Shift or Alt asks nothing; asks with its Direction → same subsection (worded from the code, contra-F4.md #3).
- A break added without `gap` on a parent band's sides (1e-6 mm) takes that gap → same subsection (and F2b's Breaks).
- "Without `break` the query answers as before" → "Without `break` the query answers as for any click".
- Tests of the snap (from old 248-251) → same subsection's tests.
- dropped (history): "(mitcad#4635)" references.

### Drawing picks kept between picks (mitcad#4888) — old 333-344
- Candidates kept in the drawing cache by bodies, spec, place and projection; hidden/tangent lines projected from the bodies whose boxes reach it; a failed projection not asked again until what it shows changes, a cancelled one is → Picks › Picks kept between picks.
- `prepare: true` (no `at`, `view` optional), `{"prepared": n}`, asked in a job when an annotation tool starts → same.
- "Picks are unchanged" → "What a pick takes is the same whether its parts were kept or worked out".
- Code `drawing_annotations/pick_cache.rs`; tests `pick_reuse_4888_tests.rs`, `cli.drawing_pick_reuse_reported` → same.

### Dense inserted drawings and long outline names (mitcad#4966) — old 346-389
- `sketch.import_dxf` keeps every segment; names spell every segment → Dense intro.
- Entity lookups (ids in order, halving, `SketchDef::entity`; `sketch` query gathers projected curves once) → Dense › Entity lookups.
- `region_count` answer of `sketch.import_dxf`/`import_svg` → Dense › The insert's answer.
- Long region keys (written once, shared; 512+ chars kept per thread, last 64; names unchanged) → Dense › Long region keys ("Names, their text and their order do not depend on it").
- Tests and `cli.dense_dxf_timing` with all its limits and exact counts, reported files under `MITCAD_MITCAD_REPORTED` → Dense tests paragraphs (limits are the test's current spec).
- dropped (history): "After mitcad#4885's region search, what still grew with those counts"; "went through every entity; the `sketch` query looked one up for each segment of each region" (old behaviour; kept only as the contrast "not per segment of each region").

### Drawing picks asked again, and a build a cancel stopped (mitcad#5041) — old 391-441
- `NearLines` grids: a line spanning many cells kept in the cells its pieces pass (arc chords with bulge); polyline segments per cell, only those measured; hidden lines' own grid kept with the view's picks → Picks › Picks kept between picks (grids bullet).
- Kept with the drawing cache: hidden/tangent lines near a pick with their grid (`near_lines`); with the view's picks (`PickCandidates`): visible lines' grid, automatic centre marks' parts, outlines' extreme points along the axes (for a pick without first pick, held press, quadrant snap) → candidates and hidden-lines bullets.
- A cancelled build keeps its work (`ProjectionCache::partial_picks`, by the picks' key), next build goes on → "A build a cancel stops" bullet.
- Section cut lines' ends matched by where they lie → candidates bullet.
- `MITCAD_DRAWING_TRACE` phases (`picks' build:` list, five slowest bodies; `pick's drawn lines:`) → trace paragraph.
- `cli.drawing_pick_reuse_reported` prints the build's lines when `drawing_corners` works it out; its 1 s limit → tests paragraph; also the note under The corners a sheet shows.
- mitcad#5189 paragraph: dense polylines index segments when they span few cells; undrawn-edge query stops at a visible non-tangent line → grids bullet ("however few cells it spans") and hidden-lines bullet.
- Tests (`near_lines_tests::…`, `pick_build_cancel_5041_tests.rs`) → tests paragraph.
- dropped (history): the 70-body thread view's 2.35 s hover and the trace's finding; "measured every line whose box spans more than 64 cells for every point asked" (old behaviour); "a hover asked again (bundle check) still took 1.4 s on 2648 edges"; "`near_lines` now holds the api's own type" (an internal type change); "whose grid every pick made again", "worked out from every body two or three times on each pick" (old cost); "Picks are unchanged".

### Drawing picks: the first hover at a busy corner (mitcad#5262) — old 607-639
- Hidden/tangent lines projected only from bodies whose box comes within reach of one of the points (`bodies_reaching`), with the reason (only such a body can draw or hide a line near them); picks the same → Picks kept between picks (hidden-lines bullet).
- Trace lines of the first hover (`pick's hidden and tangent lines: <n> of <m> bodies, projected, <ms>`, `project <n> bodies`), the drawn phase (`pick among … candidates: … drawn`, `pick's drawn lines:`, `keeping what the view draws`, moving kept candidates and dropping the rest) → trace paragraph.
- Keeping looks candidates up by body, edge and face → grids bullet's last sentence.
- Tests (`bodies_reaching_tests::…`, `pick_reuse_4888_tests.rs`, `cli.drawing_pick_reuse_reported` printing the first hover's trace and the slowest first pick, `ui-drawing-pick-at-once-reported` with the 5 s watchdog and the app/COMMANDS.md link) → tests paragraph.
- dropped (history): "Follow-up of mitcad#5041"; the old box around all the points that took in every body of an exploded view; "the 330 ms of it not named before mitcad#5041's last change was the keeping, which looked through lists".

### The choices of a press held still on a view (mitcad#3190) — old 751-795
- Everything (`choices: true`, the choice fields, `name`, first is the click's, `pick: null`; within reach by want; one of a kind; order and at most 20; code; tests) → Picks › The choices of a press held still; the link to app/COMMANDS.md's pick list kept.
- `seam`, `rim`, `feature`, `undrawn` among the choice fields, and choices present with `pick: null` when something undrawn is within reach (from 3175/3499/3615) merged into its first paragraph and "Within reach" bullet.
- dropped (history): "GitHub mitcad/Mitcad#1099".

### Drawing picks on edges and faces stored as splines (mitcad#3178) — old 797-868
- Recognition of spline edges/faces (1e-6 mm, lines/circles, planes/cylinders, functions and kernel calls), folded bodies and Flat Pattern blanks → Picks › Edges and faces stored as splines.
- What the views give (diameter, radius, angle, linear on true lines), follows the name, exact or fitted strokes the same, valid after save/open and edits → same.
- Free-form edge rules (picked whole, no angle, Auto linear, refusal words), fitted strokes never circles → same.
- Code, mock kernel, tests incl. `cli.drawing_sheet_picks_reported` with all it checks → same (the reported design not named).
- dropped (history): "before, a hole's rim was picked as the chord … and no diameter … could be placed (GitHub mitcad/Mitcad#1115). Now"; "as before, now on the edges' true lines" → "on the edges' true lines"; "(whose visibility and limits are unchanged)"; "mitcad#1863", "mitcad#3387".

### Drawing picks take only what the view draws (mitcad#3175) — old 870-922
- Left out of a click: seams (with the revolved-outline exception), end-on edges and ends, whole circle rim points (arcs, silhouettes, side round faces stay), centres unless a centre mark/line within 0.05 mm; circle taken instead; `want: point` centre through circle; centre mark line rule → Picks › What a click takes (Seams, Edges seen end on, Rim points, Centres).
- Applies to `drawing_pick` and `add_drawing_annotation`'s sheet-point picks, every type/want but `snap` → intro of What a click takes.
- `choices` lists them all, rim points along x/y without `from`, choices with `pick: null` → The choices of a press held still.
- Words `seam`, `rim`, `feature` → What a click takes (paragraph "Each answer … names what it took").
- "Unchanged: stored picks resolve as before, drawn or not; snap takes any point" → section intro ("Picks already stored … resolve whatever the view draws") and What a click takes intro.
- Code and tests → What a click takes code/tests.
- dropped (history): GitHub #1098 story (a dimension could take an undrawn extreme point next to the centre or a seam's end); "now take only"; "mitcad#1909", "mitcad#1338".

### Drawing picks: hidden and tangent lines only where the view draws them (mitcad#3499) — old 1091-1132
- Edge/end/extreme point on an undrawn hidden or tangent line left out; drawn ones taken; drawn lines always taken; projection with every line to tell hidden/tangent from other reasons (thread convention); edge on no line or a visible line taken; a drawing drawn only from the cache takes the edge → What a click takes (Hidden and tangent lines). Where the projection with every line is kept: the old "once per query and kept in the views' projection cache" is now described as the kept near lines of the bodies near the click (4888/5262, the current mechanism) → Picks kept between picks.
- The list of views that draw no hidden lines follows the code (contra-F4.md #1).
- `choices` `undrawn` `hidden`/`tangent` with the hidden tangent rule and application names → What a click takes (names paragraph) and choices fields.
- Code (incl. mock kernel `hidden_curves`, `tangent_curves`), tests → What a click takes.
- dropped (history): "Follow-up of …", "Before, an edge on a hidden line … was only ranked after the visible ones", "as before" ×3, "Unchanged: stored picks resolve as before".

### Drawing picks: a round face only where the view draws it (mitcad#3615) — old 1321-1351
- Round face seen from the side left out (outline test details), taken when on no line; `undrawn` hidden/tangent rule → What a click takes (Round faces bullet; names paragraph).
- Straight edge along a round face's axis (0.05 mm, within half the radius, any/dimension/datum, nearer the eye), `round`/`circle` take the face → What a click takes (straight edge bullet).
- Code, test name, app/COMMANDS.md link → What a click takes.
- dropped (history): "A follow-up of …", "as before", "Unchanged: stored picks resolve as before; snap takes any point" (kept as the general rules).

### Picks and drawings on components inside a replaced board or design (mitcad#4178) — old 2333-2392
- Everything (other features' picks through paths, `matched`, unmatched marking, cut paths; drawings' references, rows, `slot`, unmatched listing and reporting, the replace keeps the old component, drawings of inner components go with it; renaming for stores; code; tests) → Picks › Drawing references through a replaced component (link to assemblies.md's section).
- dropped (history): "as mitcad#4154 does" (kept as the link), "now follow the pairing", "as before" ×2 ("is marked on the replacement, as before" → "is marked on the replacement"; "go with that component, as before" → "go with that component"); "This one keeps" reworded "Such a replace keeps".

### Snap to Grid on a drawing's sheets (mitcad#4137) — old 2394-2475
- `edit_drawing` `grid`/`snap_grid`, range, null 5 mm, refusal words, `drawing` query answers → Grid intro.
- Sheet's and views' grids (origins, through `place`, view on the sheet's grid) → Grid intro.
- `drawing_snap` for `add_drawing_annotation` `at`, `edit_drawing_annotation` `move` (placing point, leader 45° and text along leader, answer), `edit_drawing_view` `move` (aligned along parent, linked views, answer, refusal) → Grid › What `drawing_snap` snaps.
- `add_drawing_view` / `add_linked_drawing_view` `on_grid` → Grid › New views on the grid (default per code, contra-F4.md #4).
- Selection dragged together by one snap → What `drawing_snap` snaps.
- Grid drawn on screen only, never in sheets, prints, exports → Grid intro.
- "Unchanged while Snap to Grid is off: spacing snap, leader 45°, views where asked" → stated as rules in What `drawing_snap` snaps' last paragraph.
- Code and tests → Grid code/tests.
- dropped (history): "`edit_drawing_view` with its `move` (new)", "as before (mitcad#1294)", "(mitcad#1173)", "Left out or false: as before" (replaced by the default), "the grid takes the place of the spacing of the dimension before" → "on the grid, the grid takes the place of the spacing snap"; the old file name pointer "commands-2.md 'Dimension spacing'" → link to drawing-annotations.md#dimension-spacing.

### Tangent Near and Tangent Far from a straight edge on drawing views (mitcad#4285) — old 2477-2541
- Everything (from_edge, extreme points along normal, arcs not reaching, rim points per click/choices/tangent, `extreme` picks follow the model; named near/far; the right-click `tangent` with three refusals and `pick: null`; square to the edge incl. Aligned; code; tests) → Picks › Tangent Near and Tangent Far.
- "Without `from_edge` nothing changes: the extreme points along x and y and along the line from `from` are as before" → "Without `from_edge` the extreme points are those along the view's x and y and along the line from `from`".
- dropped (history): "(GitHub #1402)", "mitcad#1909 (… in `commands-2.md`)" (replaced by an in-file link), "(mitcad#3175)".

### A drawing angle's arc run on to its value (mitcad#4437) — old 2681-2696
- Everything (run-on rule, `angle_run_on`, `arrows: "outside"`, ASME break, within the sweep, exports, test) → Picks › An angle's arc run on to its value (an annotation's drawing rule; belongs with the annotations of drawing-annotations.md, kept here as phase 0 placed it).
- dropped (history): "(mitcad#4120)"; "as before" → "with no run-on"; "values within the sweep unchanged" → "without a run-on".

### Corners and centre lines on drawing views (mitcad#1338) — old 3773-3809
- A corner to a centre line (click on a drawn centre mark line within 3 mm, no edge/point within reach, picks the centre, answer fields, linear horizontal/vertical in either order, a click away from a drawn mark, round face on its axis) → Picks › Centre lines and centre pattern circles (A corner to a centre line), link to drawing-annotations.md's Dimensions chosen by their picks.
- `drawing_corners` (fields, `views`, `points`, start/end, section cut line ends, visible and seen, each once, undrawn views left out; dots in the application with the Preferences switch; never in files/exports/prints; class) → Picks › The corners a sheet shows (the query's one table row).
- Tests → split: `a_corner_is_dimensioned_to_a_centre_marks_line` to Centre lines…, `the_corners_of_a_view_are_its_visible_edge_ends` and the UI tests to The corners a sheet shows.
- dropped (history): "as before" ×2, "(mitcad#1693)", "(mitcad#1361)"; "nothing on a mark's line before the mark" reworded "without the mark".

### Pick marks as wide as their lines (mitcad#1618) — old 3980-3996
- Everything (`pen` of items, widest projected line, line styles, `center_line` chain, no pen; app marks' widths and see-through; points' size; tests; look script) → Picks › Pick marks as wide as their lines (link to Line styles in drawing views).
- dropped (history): "(mitcad#1546)", "(mitcad#1338)".

### A drawn line's own edge, the hovered body and the preview's value (mitcad#1691) — old 4162-4194
- A line the view draws is its straight edge's (rule, 3 mm, half radius, tube example, axis keeps the face, radius/diameter/centre mark types) → Picks › What a click takes (last bullet).
- The hovered body: `outline: true`, answer form, 10° steps, empty `lines` → Picks › The hovered body's outline.
- The preview's value: `drawing_snap` `label` and `value`, neither when broken → Grid › What `drawing_snap` snaps (paragraph after the list).
- Code (`own_edge`, `body_outline`, `placed_label`, `snap_new`) and tests (`a_click_on_a_rounded_tubes_long_line_dimensions_its_length`, `ui-drawing-hover-body-test.sh`) → distributed to those three places.
- dropped (history): none.

### A center pattern's bolt circle and center lines as picks (mitcad#1693) — old 4196-4275
- Everything (drawn picks' four kinds, found again on every draw, broken words, which annotations take them with the refusal words; clicks for Auto/radius/diameter, angle, edge extension/centre mark, Auto on a mark line; dimensions `Ø60 B.C.`, angles, one line refused; pattern draws radial lines not marks; code; tests) → Picks › Centre lines and centre pattern circles.
- dropped (history): "as before" (edge extension and centre mark pick model edges only), "(mitcad#1338)", "the new `Want`s" → "the `Want`s of drawn lines".

### Curved outlines and extreme points on drawing views; labels moved (mitcad#1909) — old 4277-4358
- Silhouettes and extreme points (all rules, refusals, broken error text, code, tests of the torus and cylinder, the UI tests) → Picks › Silhouettes and extreme points.
- A view's label moved (`label_offset`, `label_move`, `[0, 0]`, undo name, from its own place, `drawing` query's `label_offset` and `label_box`, file form) → Grid › Labels and letters moved (with the drag snapping of labels; the labels are a view's, so main may move this paragraph under Views).
- Code (`PlacedView::label_group`, `label_move`, `label_offset`) and the label test (a section's and a detail's labels dragged … kept in the file, in `silhouette_tests.rs`) → Grid code/tests.
- dropped (history): "(GitHub #363)", "(mitcad#1694)", "(no names)" (the error has none; the words are quoted), "the view no longer sees" stays inside the quoted error message as the code writes it.

## Contradictions decided by the code

### Main's contradictions

1. **Moving a view's letter: which views, and the refusal's words**
   (`edit_drawing_view` `letter_move`, `letter_reset`).
   - Fragments: "Drawing center line ends, section letters and Drawing
     settings": anything but a section view refused with `only a section
     view has letters on a cutting line`; "Snap to Grid: labels, letters,
     Line, Arc, Break and Detail View": `only a section view or a detail
     view has a letter to move`; "Auxiliary views": an auxiliary view's
     letter moves with end 0.
   - Code: `core/model-api/src/drawings.rs:5446-5466` (the command: a
     section, a detail or an auxiliary view; `only a section, a detail or an
     auxiliary view has a letter to move`; end 1 of a detail or an
     auxiliary view `a detail has one letter, the first`) and
     `core/model/src/drawing/def.rs:2995-3012` (a file's check: `only a
     section view has letters on a cutting line`, `a detail has one
     letter`, `an auxiliary view has one letter`).
   - New text: Drawing settings › Labels and letters of views gives both,
     the command's and the file check's words.
2. **`add_drawing_view`'s result.** Old table: `view`; the MCP schema's
   description (`core/mcp/src/schemas/drawings.rs:512`): "the view's id and
   place". Code: `core/model-api/src/drawings.rs:5243` answers `drawing`,
   `sheet`, `view`. New row: `drawing`, `sheet`, `view`. (The schema's
   description is left as it is; a follow-up may correct it.)
3. **The `drawings` query's answer.** Old text: `drawing`, `name`,
   `component`, `component_name`, `exported`, `sheets` (`name`, `size`,
   `views`). Code: `core/model-api/src/drawings.rs:4176-4233` also gives
   `kind`, and per sheet `frame`, `title_block`, `contents` and
   `out_of_date_views` (old "Hidden views and annotations, and the sheets'
   contents" and "Out-of-date views" named some of them); a cut sheet's
   sheet has `name`, `size`, `views`. New row: as the code.
4. **A view style's `edges`.** The reference (old "Drawings in the
   design", "Shaded drawing views without their edges") documents
   `style.edges`; the MCP schema's `style`
   (`core/mcp/src/schemas/drawings.rs:245-257`) lists `hidden_lines`,
   `tangent_edges`, `shaded`, `polygonal` with `additionalProperties:
   false`. Code: `core/model/src/drawing/def.rs:1488` (`edges`, true unless
   given). New text keeps `edges` (the code); the schema's gap is left for
   a follow-up.
5. **`no_hidden_lines`' values.** Old "Drawings in the design": `"section"`
   or null ("as in an isometric view since mitcad#4116"); the code comment
   at `core/model-api/src/drawings.rs` (`view_json`) says "isometric",
   "section", or null. Code: `core/model/src/drawing/def.rs:3316-3336`
   (`NoHiddenLines` has `Section` only; a section and a detail of one).
   New text: `"section"` or null.

### F1 contradictions

1. **`add_shop_drawings`, the parts when `bodies` is left out.**
   - Old "Shop drawings of the wooden parts": every BUILD panel's bodies,
     every body a `wood_joint` joins and every body whose material is a
     wood or a wood-based panel.
   - The MCP schema (`core/mcp/src/schemas/casework.rs:64`, `:66`): every
     Build panel and every body a Wood Joint joins (a casework's panels
     too); it does not name the wood-material bodies.
   - Code: `core/model-api/src/casework/shop.rs:223-226` also takes every
     body whose material class is wood (`material_class(...) ==
     MaterialClass::Wood`), "a Casework's panels" among them.
   - New text: the three groups in that order, with "(a Casework's panels
     too)". The schema's description is incomplete (not changed here; a
     follow-up may add the wood bodies to it).

2. **Margins that leave no frame.**
   - Old "Drawing templates and revisions": refused.
   - Old "Drawing templates of one's own" (frame-less templates): not
     refused with `show_frame: false`.
   - Code: `core/model-drawing/src/template.rs:564-574` (the test
     `a_template_without_a_frame_or_a_block_skips_their_checks`): refused
     ("leave no frame") while `show_frame` is true, accepted with it false.
   - New text: "margins that leave no frame while the frame is drawn" in
     the refusals; the frame-less subsection keeps "not refused".

3. **`copy_drawing_items` / `paste_drawing_items` rows in two sections.**
   Not a contradiction of facts: the second section's rows said "as
   before" and added fields. Merged into one row each; the schema
   (`core/mcp/src/schemas/drawings.rs:916-921`) agrees (`items` with
   `views`, `linked`, `view_items`, `notes`, `sketch`, `anchor`).

### Pins F1 found (for main)

- `core/mcp/src/schemas/casework.rs:64` names `model_reference {"section":
  "Shop drawings of the wooden parts"}`; the new heading is `Shop
  drawings`: change the string to `Shop drawings` (the test
  `every_section_the_tools_name_exists` would fail with "contains" not
  matching the shorter title). Code comment
  `core/model-api/src/casework/shop.rs:2-3` cites the old title too.
- `core/mcp/src/schemas/drawings.rs:832` names `"Drawing templates of one's
  own: sizes, images and the title block (mitcad#1625)"`: its content is
  now in `Drawing templates and revisions` (subsections `Images in the
  title block`, `The title block edited on the sheet`; sizes in `Sheets`
  › `Sheet sizes`). Suggested string: `The title block edited on the sheet`.
- Links into this file (README `#drawing-templates-and-revisions`) keep
  working: the `##` title is unchanged.
- `core/mcp/src/schemas/drawings.rs:816` (move_drawing_sheet description)
  and `:45`, `:47` comments carry ticket numbers; outside this topic's
  text, left for main to decide.

### Worker F2a: contradictions

### C1 — which views take local sections (`edit_drawing_view` `add_local_section`, `local_sections`, …)
- Fragments: "Local sections of drawing views (mitcad#3519)" says "an in-place cut of a base or projected view" and refuses "a section, detail or cut sheet view (\"a local section is cut in a base or projected view\")"; "Auxiliary views (mitcad#5184)" says an auxiliary view "takes local sections".
- Code: `core/model/src/drawing/def.rs:3235-3247` (the drawing's check) and `core/model-api/src/drawings.rs:5925-5938` (the edit) accept `ViewKind::Base`, `Projected` and `Auxiliary`; the message is `a local section is cut in a base, projected or auxiliary view`. Schema `core/mcp/src/schemas/drawings.rs:584` agrees.
- New text: base, projected or auxiliary view; the message as the code writes it.

### C2 — `bounded`'s default (`add_drawing_view` of a section)
- Fragments: "A section limited to its line (mitcad#2479)": "`add_drawing_view` of a `section` takes `bounded` (false)" and UI "**Only Along the Line** (off)"; "Offset and angled sections… (mitcad#3954)": "`bounded` (Only Along the Line, or the drawing's `sections_along_line`)".
- Code: `core/model-api/src/drawings.rs:322-326` (the field's doc: "when left out, as the drawing's settings say … `sections_along_line`, else of the whole plane") and `core/model-api/src/drawings.rs:4969` (`bounded: c.bounded.unwrap_or(old.defaults.sections_along_line)`); schema `core/mcp/src/schemas/drawings.rs:527` ("the drawing's sections_along_line when left out").
- New text: when left out, the drawing's `sections_along_line` (off unless set).

### C3 — the extent of a full section's mark (not a real contradiction; wording merged)
- Fragments: "A section limited to its line": the chain line "runs across the whole parent view (beyond its box by 6 mm at each end)"; "Offset and angled sections": "its end legs run on across the parent's box unless bounded, then `ARROW_REACH` (6 mm) past to the arrows".
- Code: `core/model-drawing/src/compose.rs:2423-2448` (a path's end legs extended to the view's box when `span` is none, then `ARROW_REACH + arrow_offsets` further) and `:2457-2476` (a straight line's run across the view's box, or its `span`, then `ARROW_REACH + arrow_offsets` past each end); `ARROW_REACH = 6.0` at `core/model/src/drawing/def.rs:349`.
- New text: the line runs across the whole parent view's box (a bounded one along the line as drawn); the arrows stand `ARROW_REACH` (6 mm) beyond its ends plus their own offsets.

### Worker F2b: contradictions

1. **`edit_drawing_view` `subject` `design` with nothing shown** — "Drawings in the design" (old 3337-3338) says it is refused with `nothing of the design is shown in the 3D view: …`; "Out-of-date views" (old 1379-1382) says an update that leaves nothing is refused with "view 1 leaves out everything the 3D view shows: check what it is to show in its Shows". Code: both exist, for different cases. `recorded_subject` (core/model-api/src/drawings.rs:3186-3209) refuses a `design` subject when the component shows nothing (`nothing of {what} is shown in the 3D view: show what the view is to draw, or choose its bodies`, `{what}` the design or the component's name); `edit_view_command` (core/model-api/src/drawings.rs:5550-5554) refuses an update whose recorded subject is empty after the exclusions. New text (Views > Base views) states both with their full words.

2. **Flat Pattern view laid mirrored by another fixed panel** — "What is drawn in a Flat Pattern view follows its blank" (old 288-297) says the new fixed panel's frame may look at the other side and the blank is then laid mirrored (an L's Face fixed shows its hole above the bend line, Flange fixed below); the same section's last sentences (old 302-305) say that with mitcad#4967 both panels are seen from the Seen From side and the Flange fixed turns the blank a half turn, the mirror being what an edit of a Flat Pattern saved before does. Code: core/model-api/src/drawing_annotations/flat_flip.rs:50-58 (the mirror applies to a Flat Pattern saved before the Seen-From frame, which any edit other than Show gives that frame) and core/model/src/sheet/flat.rs:72-76 (`FlatPatternDef::keeps_frame`: only an edit that changes nothing keeps the frame; any other edit gives the frame that looks from the Seen From side). New text: with the Seen-From frame the L's Flange fixed turns the blank a half turn; the mirrored lay-out is the rule for a Flat Pattern whose frame does not look from its Seen From side (`seen_side` false), given that frame by any edit other than Show.

3. **`aligned` in the `drawing` query** — "Drawings in the design" (old 3406) lists `aligned` as `"x"`, `"y"` or null; "Auxiliary views" (old 557-560) adds a direction `[dx, dy]` for an auxiliary view whose line runs along no sheet axis. Not a contradiction in code (the auxiliary case extends it); the new Auxiliary views text keeps the `[dx, dy]` form. (The `drawing` query's own entry belongs to drawing-annotations; its worker should carry the `[dx, dy]` form.)

4. **`rotation` of a detail: refusal words** — "Drawing defaults…" (old 3715-3716) quotes `a detail turns with its parent`. Code: the command says `a detail turns with its parent: turn its parent` (core/model-api/src/drawings.rs:5381-5384); the drawing's check of a file says `{at}: a detail turns with its parent` (core/model/src/drawing/def.rs:3219). New text gives both.

5. **Breaks turning by quarter turns: refusal words** — old 3736-3737 quotes `view 1 has breaks: it turns by quarter turns only while it has them`; code appends ` (Remove Breaks first)` (core/model-api/src/drawings.rs:1748-1749). New text gives the full words.

6. **`warn_out_of_date` on another view** — old 1394 says only "others are refused" without words; code core/model-api/src/drawing_review.rs:467-478: `only a base view placed with the whole design or component warns when it is out of date: update it from the model first`. New text quotes it.

### Worker F3: contradictions

1. **`export_drawing` DXF layers' line types.**
   - Fragments: "Drawings" (old line 3120: "the writer has no dashed line types: hidden edges are told apart by their layer") against "Line styles in drawing views (mitcad#1546)" (old lines 3953-3960: each pen layer carries its line type `DASHED`, `CHAIN`, `PHANTOM` in the `LTYPE` table and its line weight).
   - Code: `core/model-drawing/src/dxf.rs:13-16` (module doc: each pen's layer has its line type and weight), `:211` and `:238` (`layer.lineweight` set per pen layer), `:221-223` (the `DASHED`, `CHAIN`, `PHANTOM` line type descriptions), `:241` (`Linetype::of_dashes` pushed to the drawing's line types).
   - New text: Exporting drawings, **Files**: "each layer carries its pen's line type and line weight", with the phantom layers listed; the "no dashed line types" sentence is dropped.

2. **DWG units.** Not a contradiction, checked: "Drawings" says DWG holds the DXF content "in paper millimetres", while DXF follows `units`. Code: `core/model-api/src/drawing.rs:1212` writes DWG from `c.line_work_sheet()` without `dxf_in_unit` (which `:1217` applies to DXF only). New text keeps both statements.

3. **Isometric views and hidden edges.** "Drawings" (`hidden_lines` row: "the isometric view starts without them") and "Hidden edges in isometric views" agree for laid-out drawings; the older statement that an isometric view draws no hidden edges at all is only in main's range (old line 3405, "null when the style decides, as in an isometric view since mitcad#4116"), which agrees with the code: `no_hidden_lines` gives `"section"` or null (`core/model/src/drawing/def.rs`, `no_hidden_lines`). New text: Lines of a view > Hidden edges in isometric views.

### Found when dev's per-body edges section was merged

1. **`edit_drawing_body_edges`' refusals.** The section (dev, "Hidden and tangent edges per body in drawing views") names four: a cut sheet, a view taking its parent's style, a body or occurrence the view does not show, and "neither field nor reset"; the code has two more. Code: `core/model-api/src/drawing_body_edges.rs:73-77` (cut sheet), `:83-89` (parent's style), `:96-100` (neither `body` nor `occurrence`: "a choice of hidden and tangent edges names a body or an occurrence"), `:112-117` (`reset` with `hidden` or `tangent`: "a reset takes no hidden or tangent: the view's own come back"), `:130-134` ("give hidden or tangent, or reset the choice"), `:141-155` (not shown). New text: all six, with their words.
2. **Which views draw no hidden lines of any body.** The section says "a section draws no hidden lines of any body"; the code (`core/model/src/drawing/def.rs`, `DrawingSheet::body_lines`, through `no_hidden_lines`) also covers a detail of a section. New text: "A section view, and a detail of one".

### Contradictions found by F4

1. **Which views draw no hidden lines, for a pick's hidden lines** (`drawing_pick`).
   - Old "Drawing picks: hidden and tangent lines only where the view draws them (mitcad#3499)" (old.md 1102-1105): a hidden line is left out of a click on a view whose style has no `hidden_lines` "(or that draws none, an isometric or a section view)".
   - Old "Hidden edges in isometric views (mitcad#4116)" and the `drawing` query's `no_hidden_lines` (old.md 3402-3406): an isometric view draws hidden lines when its style asks (null "as in an isometric view since mitcad#4116").
   - Code: `core/model/src/drawing/def.rs:3332` (`no_hidden_lines`): only a section (and a detail of one, through `seen`) draws none; `is_isometric` (def.rs:3343) plays no part in it.
   - New text (Picks on drawing views › What a click takes): "a view whose style has no `hidden_lines` (or that draws none: a section view and a detail of one)".

2. **Which views have a letter to move** (`edit_drawing_view` `letter_move`/`letter_reset`).
   - Old "Snap to Grid: labels, letters, Line, Arc, Break and Detail View (mitcad#4635)" (old.md 71-73): refused for "a view that is neither a section nor a detail (`only a section view or a detail view has a letter to move`)".
   - Old "Auxiliary views (mitcad#5184)" (old.md 563-565, F2b's): `letter_move` / `letter_reset` with end 0 move an auxiliary view's letter.
   - Code: `core/model-api/src/drawings.rs:5455`: the refusal is `only a section, a detail or an auxiliary view has a letter to move`.
   - New text (Snap to Grid › Labels and letters moved): "a view without a letter to move (`only a section, a detail or an auxiliary view has a letter to move`)".

3. **The Break tool's order of snaps in the application** (not a real contradiction; settled from the code).
   - Old "Breaks in line with the parent (mitcad#4712)" (old.md 214-222): the query's order is band sides, the view's points, then the grid; "The application's Break tool snaps its clicks to the grid before the view's points; it asks `drawing_pick` first, and a band side wins over the grid".
   - Code: `app/drawings/DrawingWorkspace.cpp:5499-5517` (`gridClick`): with Snap to Grid on, it asks `drawing_pick` and takes a `break_side` answer, else `gridPoint(0, at, breakAxis())`; `core/model-api/src/drawing_break_snap.rs:1-18` (the query's order).
   - New text (Picks › Where a Break's clicks snap): the query's order 1-3, and the application: with Snap to Grid on a band side, else the sheet's grid along its Direction, ahead of the view's points.

4. **`add_drawing_view`'s `on_grid` default.** Old "Snap to Grid on a drawing's sheets (mitcad#4137)" (old.md 2442-2446): "takes `on_grid` (true) … Left out or false: as before", which reads as if true were the default. Code: `core/mcp/src/schemas/drawings.rs:543` ("as worked out when left out"), `core/model-api/src/drawings.rs:381` (`on_grid: bool`, serde default false) and `:5226` (snaps only when set). New text: "`on_grid` (a boolean; false when left out)".

