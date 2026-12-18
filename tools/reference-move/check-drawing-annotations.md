<!-- SPDX-License-Identifier: MIT -->

# Completeness check: drawing-annotations

The topic file `core/model-api/src/reference/drawing-annotations.md` has
one main entry for each name this topic owns (`owners.tsv`):

| Name | Kind | Entry |
|---|---|---|
| `add_annotation` | command | `### add_annotation` |
| `edit_annotation` | command | `### edit_annotation` |
| `delete_annotation` | command | `### delete_annotation` |
| `annotations` | query | `### annotations` (anchor `annotations-1`) |
| `next_datum_letter` | query | `### next_datum_letter` |
| `geometric_characteristics` | query | `### geometric_characteristics` |
| `set_annotation_text_height` | command | `### set_annotation_text_height` |
| `annotation_text_height` | query | `### annotation_text_height` |
| `propose_drawing_welds` | command | `### propose_drawing_welds` |
| `add_drawing_annotation` | command | `### add_drawing_annotation` |
| `edit_drawing_annotation` | command | `### edit_drawing_annotation` |
| `delete_drawing_annotation` | command | `### delete_drawing_annotation` |
| `drawing_pick` | query | `### drawing_pick` |
| `drawing_snap` | query | `### drawing_snap` |
| `drawing` | query | `### drawing` |
| `edit_drawing_sheet` | command | `### edit_drawing_sheet` |
| `edit_drawing_title_block` | command | `### edit_drawing_title_block` |
| `sheet_metal_list` | query | `### sheet_metal_list` |

Each entry starts with one `| Command | … |` or `| Query | … |` row that
names it; no other table row of the file names it in its first cell.

What "kept" means below: every fact of the old fragment (fields, values,
defaults, refusals and their words, answers, code and test files) is in
the named sections of the new file. What was dropped is listed per
fragment; across all of them these kinds of text were dropped as history
and are not listed again:

- ticket numbers in headings and text (`mitcad#…`, report numbers,
  "GitHub …#…", "cloud report …");
- what was before a change: "before", "as before", "now", "no longer"
  where it said what the software used to do, "was refused", "were
  `None`", "Unchanged: …" lists that named what a change left alone (the
  behaviour they name is described where it belongs);
- the report or screenshot a change came from (a customer's design, the
  widths in a screenshot);
- "(the report's other suggestion, not built, …)" and other notes on
  what was not built.

Test descriptions: where a moved section's test text repeated the
behaviour the entry already states, the entry names the test file (and
the named tests) without repeating it.

## Fragments of the old drawing-annotations.md

| Old section | Where it is now | Dropped as history |
|---|---|---|
| Thread Symbols: each drawing view's own | Drawing settings that annotations follow (Thread Symbols) | the report's number; "as before"; "Unchanged: a design file written before reads every view with it on" (kept as: on when left out of the file) |
| A thread's lines and Edit Line's pens; a drawing's Line Widths | Drawing settings that annotations follow (Line Widths, thread lines' pens) | "so drawings made before keep their look" (kept as: the default, left out of the file); "the three it draws with now" (kept as: the three it draws with) |
| Re-attach for every annotation on a view | `edit_drawing_annotation` (Re-attach) | "(before, both went back to the defaults)"; "as before"; the "Unchanged:" list |
| A drawn line on a hole's axis, its end handles, angles, and dimensions to it | Lines, arcs, texts, rectangles and hatches; Picks of drawn lines (`view_line`); What a click picks (Snapping points) | "files of before read and draw as they were"; "as before" (four times); "is now also"; "(unchanged)" |
| Fractional inches, alternate units and architectural scales on drawings | Drawing settings that annotations follow (Fractional lengths, Architectural scales); A dimension's value (alternate units) | "so drawings made before keep their look" (kept as: the default, left out of the file); "as before" |
| A revision table in Edit Title Block | `edit_drawing_title_block` (The revision table) | "as before" (four times); "exactly as every table before" (kept as the default columns) |
| Re-attach: a dimension's type from its picks, another view | `edit_drawing_annotation` (Re-attach) | "as before"; the "Unchanged:" list |
| ASME hole callouts on a short shoulder | ASME layout (Hole callouts bullet) | "the ones written before"; "are unchanged" (kept as: keep their layout) |
| Moving a note's or a balloon's arrow | Leaders and symbols (`slide`, a leader's arrow moved) | "as before"; "other annotations still refuse slide" (contradicted by the code: decision 1) |
| Drawing annotation colors | Colours, letters and hidden annotations | "so drawings written before open as they were" (kept as: left out for Auto); "as before" |
| Lines and arcs that follow their snaps, and Hatch | Lines, arcs, texts, rectangles and hatches | "as before"; "a file of before reads, draws and saves as it was" (kept as: each left out when none) |
| Annotations scoped to the shown bodies and the edited feature | `annotations` (`scope`, `features`) | "now says"; "nothing stored changes … as before" |
| An ordinate's placing preview | Linear and ordinate dimensions; `drawing_snap` | the ticket number |
| Bill of Materials editing | Bills of Materials (Editing a row's owner) | the ticket number |
| A drawing dimension's text on several lines | A dimension's value | "as before" (three times; kept as: the model's 3D annotations write them on one line, the value worked out while `replace` is null) |
| Missing balloons of a parts list | Missing balloons | the ticket number |
| A side-on radius's or diameter's value dragged along its line | Radii and diameters | "now moves it"; "as before" (kept as: a circle seen end on drags its text from the centre) |
| Edge break symbols on drawing views | Edge break symbols on drawing views (its command table turned into a list so that each name keeps one row) | none |
| Dimension arrows inside or outside | Arrows inside or outside | "(before this, it always kept its arrows inside)"; "as before" (four times) |
| Surface finish symbols on an edge's extension line, square to their edge and on the sheet | Leaders and symbols (surface finish) | "a finish of an older file … as before" (kept as: without either it stands upright) |
| A symbol's arrow on the outline clicked | Leaders and symbols | "Its arrow used to go to …"; "now keeps"; "Finishes of older files … stay where they were" (kept as: without `picked_at` or `tip_along`) |
| Center marks and centerlines in dashes fitted to their length | Centre marks, centrelines, centre patterns and edge extensions | "no longer draws its cross as four lines …"; "as before"; "is unchanged" |
| Snap to Grid: a new linear dimension's text on its view's grid | Snap to Grid | "as before" |
| Arrows that slide on a view from an angle | Leaders and symbols (`slide` on pictorial views); Exporting drawings with `model_export` | "Before, such a pick was taken as its edge's middle point …"; "An annotation placed before keeps its look"; "is no longer silent"; "`model_export` no longer refuses …" (kept as what it takes and refuses) |
| Auto on the two outlines of a round face: its diameter | Dimensions chosen by their picks | "were already"; "Anything else stays as before" |
| Extension Line Gap and extension lines from a marked center | Drawing settings that annotations follow (Extension Line Gap); Linear and ordinate dimensions | "the gap of before" (kept as: 1 mm default); "so drawings saved before keep their look"; "This applies to drawings saved before as well" |
| An angle's sector | Angles | "(every drawing saved before) … as before" (kept as: without the fields it measures towards both far ends); "unchanged" |
| Title block fields: align, label height, template properties | `edit_drawing_title_block` (A field's alignment and label; The template's own properties); `edit_drawing_sheet` (`properties`) | "two more keys, both left out while they are as before"; "(as before)"; "as before" in the command table (merged into the entries' rows) |
| A balloon's drag preview as its drop | `drawing_snap` | "before, that answer came without a preview" |
| Circles, rectangles and quadrant snaps drawn in a drawing | Lines, arcs, texts, rectangles and hatches; What a click picks (Snapping points, `quadrants`) | "as before" (twice) |
| A drawing table's column widths, alignment, order and headers | A table's columns and rows | "draws the table exactly as before" (kept as: the default formatting) |
| Annotations | Annotations; `add_annotation`, `edit_annotation`, `delete_annotation`, `annotations`; ISO 286 fit codes | "still taken, no longer used since …" (kept as: taken and not used); "older files' `measurements` opened unchanged" (kept as: both lists read) |
| Datums and feature control frames | Datums and feature control frames; `next_datum_letter`; `geometric_characteristics` | none |
| Annotations on drawing views | Annotations on drawing views and its sections; `add_drawing_annotation`, `edit_drawing_annotation`, `delete_drawing_annotation`, `drawing_pick` | the ticket numbers after each type; "since … `dimension`"; "edits as before" |
| Tables on drawing views | Tables on drawing views | none |
| Annotations' look: text height, Auto colour and placement | Annotations' look: text height, Auto colour and placement; `set_annotation_text_height`; `annotation_text_height` | "The six colours new annotations took in turn before … were the program's"; "(1.5 before …)"; "A view no longer freezes pixel sizes" |
| Hole callouts and the reference look | Hole callouts and the reference look | none |
| Dimension spacing | `drawing_snap` (Dimension spacing, Leader angles) | the ticket number |
| Read-only BOM grouping | Bills of Materials (Grouping) | "the report's definition of equality" (kept as: the measured key) |
| Dimensions chosen by their picks | Dimensions chosen by their picks | "as before" |
| Bill of Materials kinds and the Sheet Metal list | Bills of Materials (Kind); `sheet_metal_list` | "its name before …" (kept as: `Sheet metal` reads as `Sheet part`) |
| BOM Structure and the Bill of Materials' views | Bills of Materials (BOM Structure) | "as before" |
| ASME values past a line's end dragged from where they are | ASME layout (A value past the line's end) | "as before" (twice; kept as: start their drag from the line's middle) |
| A drawing's own hole callouts | Hole callouts on drawing views | "A callout written before keeps its text where it was drawn …" (kept as how a `text_offset` from the arrow is read); "as they are now" |
| Group identical parts in the Bill of Materials' views | Bills of Materials (Grouping); Tables on drawing views (`group_identical`) | "it now likewise combines" |
| Weld symbols on drawing views | Weld symbols on drawing views (its command table turned into a list); `propose_drawing_welds` | none |

## Fragments of other topics' files

Each became a short link sentence in its file (its heading, code and
test lines kept where the section has more than the moved fragment).

| File, section | Where it is now | Dropped as history |
|---|---|---|
| drawing-views, A center pattern's bolt circle and center lines as picks | Picks of drawn lines; What a click picks (Centre patterns and centre lines); Dimensions chosen by their picks | "pick model edges only, as before" (kept without "as before") |
| drawing-views, A drawn line's own edge, the hovered body and the preview's value | Picks on drawing views; `drawing_pick`; `drawing_snap` | "also gives" (kept as: gives) |
| drawing-views, A fillet's cut in a section through its axis | Picks on drawing views (cut lines of round faces) | "a saved `side` pick still resolves as before"; "Views that are no sections … are unchanged" |
| drawing-views, Corners and centre lines on drawing views (the corner to a centre line paragraph) | Dimensions chosen by their picks; What a click picks | "as before" (twice) |
| drawing-views, Drawing picks kept between picks | `drawing_pick` (`prepare`, the pick cache) | "Picks are unchanged." |
| drawing-views, Drawing picks on edges and faces stored as splines | Picks on drawing views | "before, a hole's rim was picked as the chord … (GitHub …)"; "as before, now on the edges' true lines" (kept as: on the edges' true lines) |
| drawing-views, Drawing picks take only what the view draws | What a click picks | "it was ranked before the centre" (the case that led to the change); "now take only"; the "Unchanged:" list (kept as: stored picks resolve whether drawn or not) |
| drawing-views, Drawing picks: a round face only where the view draws it | What a click picks | "as before"; the "Unchanged:" list |
| drawing-views, Drawing picks: hidden and tangent lines only where the view draws them | What a click picks | "Before, an edge on a hidden line … was only ranked after the visible ones"; "now also leave out"; "as before" (three times); the "Unchanged:" list |
| drawing-views, Edges a detail view's circle cuts | Picks on drawing views (Where a detail's circle cuts an edge; the detail's pieces) | "A detail now sees"; "as before"; "Older files have no such points and read as before"; "Unchanged:" |
| drawing-views, Pick marks as wide as their lines | `drawing_pick` (`items`' widths) | the ticket number |
| drawing-views, Tangent Near and Tangent Far from a straight edge on drawing views | What a click picks (Extreme points, The right-click menu's choice) | "are as before" |
| drawing-views, The choices of a press held still on a view | What a click picks (A held press) | the ticket number |
| drawing-views, Curved outlines and extreme points (intro, silhouettes, extreme points) | Picks on drawing views (`outline`); What a click picks (Extreme points) | none (the label paragraph stays in drawing-views) |
| drawing-views, Drawing center line ends, section letters and Drawing settings (centre mark ends, what refers to the lines, drag preview) | Centre marks, centrelines, centre patterns and edge extensions; `drawing_snap` | "so drawings written before draw as they did" (kept as: left out when unset) |
| drawing-views, Drawing defaults, sketches, patterns and turned views (lines, arcs and texts; a drawn line's width and pattern; centre patterns and edge extensions) | Lines, arcs, texts, rectangles and hatches; Centre marks, centrelines, centre patterns and edge extensions | "since …"; "take `height` for every annotation now … before, a text note's only"; "written as before … the same as before and older versions read it" (kept as: written as `pen`, left out when thin and continuous) |
| drawing-views, Snap to Grid on a drawing's sheets (`drawing_snap`) | Snap to Grid | "as before" (twice); "Unchanged while Snap to Grid is off:" (kept as what happens with it off) |
| drawing-views, Snap to Grid: labels, letters, Line, Arc, Break and Detail View (`drawing_snap`'s `point`) | Snap to Grid | none |
| drawing-views, Shaded views sent once, and a dragged balloon's preview | `drawing` (Large sheets); `drawing_snap` | "The query's answer and its limits are unchanged for whoever asks it as before" (kept as: the answer for others is whole); "no longer copies a view's shading" (kept in drawing-views as: shares the cache's areas); "as before" |
| drawing-views, Breaks in line with the parent (where a Break's clicks snap) | What a click picks (Snapping points) | the ticket number |
| drawing-views, Line styles in drawing views (phantom: lines drawn by hand, pens) | Lines, arcs, texts, rectangles and hatches; `drawing` (pens) | "now" |
| drawing-views, Hidden and tangent edges per body in drawing views (its Picks bullet) | What a click picks (Hidden and tangent lines: as the view draws them for each body; A centre line's centre: automatic marks on hidden circles and axes only of bodies whose hidden lines are drawn) | the old file's name and section in the bullet (kept as a link) |
| drawing-views, Drawings in the design (`edit_drawing_sheet` row; the `drawing` query paragraph, `cached`) | `edit_drawing_sheet`; `drawing` | "as in an isometric view since …" in `no_hidden_lines`; the ticket numbers |
| drawing-views, Drawing templates and revisions (`edit_drawing_sheet` in the row) | `edit_drawing_sheet` (`template`) | none |
| drawing-views, Drawing templates of one's own (`edit_drawing_title_block` row and paragraph; Blank's option bullet) | `edit_drawing_title_block` | the ticket numbers in the row |
| holes-machine-elements, A cross hole's cut lines and round face on drawings | Picks on drawing views; Dimensions chosen by their picks | "Dimension could pick neither … a diameter had to be written as a note"; "so it reached nowhere and was not offered"; "reaches as before"; "Only planar faces' cut lines were picks"; "is now"; "any more"; "Unchanged:" |
| holes-machine-elements, A thread's lines as a dimension's pick | Picks of drawn lines (`thread`); What a click picks (A thread's lines); Radii and diameters; Drawing settings that annotations follow (thread lines' pens) | the report's number and its screenshot ("read as thin", "0.7 mm … 0.35 mm"); "(they were `None`)"; "as before (Ø36 on the bore)" (kept as: measure what they pick); "Unchanged:" |
| sketch-constraints, ASME callouts and short dimensions | ASME layout | "as before" (twice); "ISO unchanged" (kept as: ISO drawings keep their layout) |
| sketch-constraints, The ends of center marks and centerlines as a dimension's points | Picks of drawn lines; What a click picks | "(GitHub …)"; "are now points"; "as before"; "Drawings saved before have no such picks and draw as before"; "is unchanged" |
| sketch-constraints, Where an edge extension's lines cross, as a dimension's point | Picks of drawn lines (`edge_extension`); What a click picks; Dimensions chosen by their picks (two straight edges are an angle) | "is now a point … (GitHub …)"; "(the report's other suggestion, not built, …)" |
| sketch-constraints, Where two edges a view draws cross, as a dimension's point | Picks on drawing views (Where two edges cross); What a click picks (A held press) | "(cloud report …)"; "Before, a dimension reached a round edge only at its centre, a corner or a rim point"; "A plain click and the hover pick as before" |
| sheet-metal, Bend Order (the bend table on drawings) | Tables on drawing views (bend table) | none |
| solid-features, Weld symbols from the model's welds (first paragraph) | `propose_drawing_welds` (The model's welds; Proposing again) | none |

## Contradictions decided by the code

1. **Which annotations `slide` takes.** The old types table named datum,
   frame, note and balloon; the arrow-moving section said other
   annotations refuse it. The code takes it for datum labels, feature
   control frames, surface finish symbols, weld symbols, notes and
   balloons (`core/model-api/src/drawing_annotations.rs`, the `slide`
   match near line 4642). The entry lists those six.
2. **Which annotations take a colour.** The refusal's words name a
   dimension, a hole callout, a center mark or a centerline; `takes_color`
   also takes a centre pattern (`core/model/src/drawing/annotate_def.rs`:177).
   The entry lists the centre pattern; the quoted refusal stays word for
   word (`drawing_annotations.rs`, near line 4155).
3. **Which leaders snap to 45°.** The old Leader angles text named notes,
   datum labels and frames; `led()` (`core/model-api/src/drawing_spacing.rs`,
   near line 102) also snaps hole callouts and edge break symbols, and not
   weld symbols. The entry says so.
4. **The pen patterns.** One section listed three patterns; the code has
   four: continuous, dashed, chain and phantom
   (`core/model/src/drawing/annotate_def.rs`:2246), and the pens
   `phantom`, `phantom_thick`, `phantom_extra_thick`
   (`core/model-drawing/src/sheet.rs`, `name()`). The entry lists four.
5. **`rolled_back`.** An annotation whose features lie after the timeline
   marker and whose evaluation fails is `rolled_back`, with no notice
   (`core/model/src/document/annotations.rs`:1131 `annotation_rolled_back`;
   `core/model-api/src/annotations.rs` near line 1736). The fragments
   described broken and rolled-back annotations in different places; the
   entry's "Broken and rolled back" paragraph is written from this code.
6. **A datum letter in use.** The refusals' words differ by where the
   letter is used: `datum A exists`, `datum A exists: a datum label of
   Drawing1`, `datum A exists: DatumA`
   (`core/model/src/document/annotations.rs`:1329 and 1336,
   `drawing_annotations.rs` near line 9238). The entry quotes all three.
7. **The `drawing` query's group classes.** The old lists differed; the
   classes are those `annotate.rs` writes (near line 1325): `dimension`,
   `center-mark` (centre marks, centrelines and centre patterns),
   `edge-extension`, `note`, `hole-callout`, `datum`,
   `feature-control-frame`, `surface-finish`, `balloon`, `weld-symbol`,
   `edge-break-symbol`, `hole-table`, `parts-list`, `bend-table`.
8. **`drawing_pick`'s and `drawing_snap`'s fields.** The fields listed
   are the structs' (`PickQuery`: `drawing`, `sheet`, `view`, `at`,
   `type`, `want`, `outline`, `from`, `from_edge`, `tangent`, `choices`,
   `break`, `quadrants`, `pick`, `prepare`; `Want`: `any`, `point`,
   `line`, `circle`, `snap`, `datum`, `edge`, `dimension`, `round`,
   `straight`; `SnapQuery`: `command`, `point` with `drawing`, `at`,
   `view`, `along`, and `free`; `DrawingQuery`: `drawing`, `sheet`,
   `geometry`, `title`, `cached`, `cutting_paths`, `known_shading`,
   `shade_limit`).

## Facts kept outside this topic

- The views' own fields in the `drawing` answer (`no_hidden_lines`,
  `aligned`, `breaks`, a section's and a detail's fields) stay with the
  view commands in drawing-views.md; the `drawing` entry links them.
- Sections on settings owned by other topics (`edit_drawing`'s Line
  Widths, Extension Line Gap, fractional lengths, architectural scales,
  Thread Symbols; `parts_list`'s Bill of Materials; cut sheets;
  `model_export`) stay in this file as sections of their own, written as
  current behaviour, so their owners' phase-B tickets can move them.
- Material and process notes stay in app-and-agents.md; parameters and
  properties in texts in parameters.md; both are linked.
