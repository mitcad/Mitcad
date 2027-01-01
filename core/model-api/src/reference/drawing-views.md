# Drawing views

The model API reference of drawings, their sheets and views, sections, hidden lines, shaded views and flat pattern views. [README.md](README.md) lists every topic file.

## Drawings in the design

Drawings are kept in the design (`core/model/src/drawing/def.rs`,
`document/drawings.rs`, `api/drawings.rs`), in the root's and each
component's Drawings folder. A drawing is a definition only: its sheets
and their views, each view with its place on the sheet, scale, style,
label and subject. The lines are projected from the model whenever the
drawing is asked for, so a drawing follows the model; nothing computed is
stored. Dimensions, centre marks, notes and symbols on views:
[Annotations on drawing views](drawing-annotations.md#annotations-on-drawing-views).

A drawing of a component shows that component in its own coordinates and
belongs to it: a copy of the component (Paste New, Insert Component as a
copy) brings copies of its drawings, with their bodies and occurrences
mapped and the parameters and tables their dimensional constraints
([Drafting constraints](drafting.md#drafting-constraints)), texts
and drawing sketches read, and deleting the component deletes them. A component a feature made (a
new-component operation, a component from bodies) that is filled into an
existing empty component (`move_made_component`) moves its
drawings there (a name the folder has gets the next free one). An edit
that would remove such a component (the feature made other than a new-component
operation) is refused while it has drawings (`Component1 has drawings in
its Drawings folder; delete them first, or keep the new-component
operation`), as while it has features or occurrences; deleting the
feature keeps the component, with its drawings, as a plain component.

**Ids.** A drawing is `D<n>` (`uid`), named uniquely in its folder
(`Drawing1`); commands take the id or a name only one drawing has. Its
sheets are numbered from 0 in their order; its views have ids from 1,
unique in the drawing. Points on a sheet are millimetres of paper from
its lower left corner.

| Command | Fields | Result |
|---|---|---|
| `add_drawing` | `component` (uid or name; the root when left out), `name` (the next free `Drawing<n>`); the first sheet's `size`, `orientation`, `projection`, `title_block`, `units`, `annotations` ([A sheet's setup](#a-sheets-setup)) and `template` (its `size`, `projection`, `standard` and `dimension_color` when they are not given, [Drawing templates and revisions](#drawing-templates-and-revisions)); the drawing's `decimals`, `text_height`, `standard` and `dimension_color` ([Drawing settings](#drawing-settings)); `layout` (instead of an empty sheet: `export_drawing`'s fields without `path` and `format`, laid out as the export lays them out, its views placed by the layout's own projection; the root's drawings only; [Exporting drawings](#exporting-drawings)) | `drawing`, `name`, `component`, `sheets` (how many), `warnings`; undo step `Add Drawing1` |
| `edit_drawing` | `drawing`, `name`, and the drawing's settings ([Drawing settings](#drawing-settings)): `decimals`, `text_height`, `standard`, `center_pattern`, `center_reach`, `letter_gap`, `sections_along_line`, `drag_box`, `extension_gap`, `decimal_separator`, `grid`, `snap_grid`, `label_height`, `paper_units`, `line_widths` with `thin_width`, `thick_width` and `extra_thick_width`, `length_display`, `fraction_precision`, `dimension_color`; a cut sheet takes its `name` only | `drawing`; undo step `Rename Drawing1` (a name alone) or `Edit Drawing1` |
| `delete_drawing` | `drawing` (a drawing or a cut sheet) | `drawing`; undo step `Delete Drawing1` |
| `add_drawing_sheet` | `drawing`, `sheet` (where it goes, from 0; the end when left out), `name` (the next free `Sheet<n>`), and the sheet's `size`, `orientation`, `scale` ([The sheet's own scale](#the-sheets-own-scale)), `projection`, `title_block`, `units`, `annotations` and `template`; what is left out is the last sheet's (its template and its title block's values too; not its views, linked views, text notes and what is drawn on it) | `drawing`, `sheet`; undo step `Add Sheet2 to Drawing1` |
| `delete_drawing_sheet` | `drawing`, `sheet`; refused for a drawing's last sheet | `drawing`, and `deleted`: the views on other sheets that came from the sheet's views and go with them, left out when there are none; undo step `Delete Sheet2 of Drawing1` |
| `add_drawing_view` | `drawing`, `sheet` (0), `type` (`base`, `projected`, `section`, `detail`, `auxiliary`) and the fields of its type ([Views](#views)): a base view's `direction`, `camera`, `subject`, `frame`, `explode`; `parent` of the others; a projected view's `side` and `inherit_breaks`; an auxiliary view's `edge`; a section's `line` or `path` with `cut`, `flip`, `bounded`, `section_type`, `placement` and `hatch` ([Section views](#section-views)); a detail's `center` and `radius` ([Detail views](#detail-views)); `letter`; and for every view `at`, `scale`, `style`, `label`, `center_marks`, `retrieved_dimensions`, `model_annotations`, `thread_symbols` and `on_grid`. Refused on a cut sheet | `drawing`, `sheet`, `view` (its id); undo step `Add view 3 to Drawing1` |
| `edit_drawing_view` | `drawing`, `view`, and what changes ([Views](#views)): `place` or `move`, `scale`, `style`, `label`, `label_offset`, `label_move`, `rotation`, `aligned`, `hidden`; a base view's `direction`, `camera`, `frame`, `subject`, `explode` and `warn_out_of_date`; a projected view's `side` and `inherit_breaks`; `letter`, `letter_move`, `letter_reset`; a section's `hatch`, `flip`, `bounded`, `depth` ([Section Depth](#section-depth)), `section_type`, `placement`, `line`, `path`, `cut`, `arrow_move` and `arrow_reset` ([Section views](#section-views)); a detail's `center` and `radius`; `breaks`, `add_break`, `edit_break` ([Breaks](#breaks)); `local_sections`, `add_local_section`, `edit_local_section`, `local_section_depth`, `remove_local_section` ([Local sections](#local-sections)); a Flat Pattern view's `bend_notes` and `flipped` ([Flat Pattern views](#flat-pattern-views)); `center_marks`, `retrieved_dimensions`, `model_annotations`, `thread_symbols`; `hide_placements`, `show_placements`, `in_views`, `hidden_placements` ([Bodies and components hidden in a view](#bodies-and-components-hidden-in-a-view)). A cut sheet's part takes `place`, `move` and `rotation` only, a linked drawing view `place`, `move`, `scale` and `hidden` only | `drawing`; undo step `Move view 3 of Drawing1` (a move alone) or `Edit view 3 of Drawing1` (other steps are named where their fields are described) |
| `delete_drawing_view` | `drawing`, `view`; on a cut sheet a part; a linked drawing view alone, its design untouched | `drawing`, `deleted`: the view and the views that come from it; undo step `Delete view 3 of Drawing1` |

The commands change no geometry and recompute nothing; a command that
changes nothing is no undo step. Each drawing command (these, and the
annotation, revision and template commands) answers with `projections`
when its work projected any view ([How views are projected](#how-views-are-projected)).

On a cut sheet ([Cut sheets](manufacturing.md#cut-sheets)) the generic
commands work on its parts as on views: `edit_drawing_view` with `place`,
`move` or `rotation` (any other field is refused), `delete_drawing_view`,
`edit_drawing` (its name) and `delete_drawing`; `add_drawing_view` is
refused. `export_drawing` with the cut sheet as `drawing` writes it as
`export_cut_sheet` does, without labels.

Refused: two drawings of a folder with one name, an unknown unit, the
deletion of a drawing's last sheet, and a drawing of a linked component
(the views' own refusals: [Views](#views)).

| Query | Fields | Result |
|---|---|---|
| `drawings` | none | the design's drawings and cut sheets, each `drawing`, `name`, `kind` (`drawing` or `cut_sheet`), `component`, `component_name`, `exported`, `sheets`. A drawing's sheet: `name`, `size`, `views` (how many, its linked drawing views too), `frame` and `title_block` (whether its template draws them), `contents` (its views, each `view`, `type`, `parent`, `letter`, `label`, `hidden` and `annotations` (`annotation`, `type`, `hidden`), a base view of a Display State also `display_state` (its name) and `display_state_gone` (true when the design no longer has it), a model space view (a base view of the drawing's 2D model space) `"model_space": true` and `model_space_number` (the application names it Model Space View with that number, not Base View: [Model space view numbers](#model-space-view-numbers)), its linked drawing views with `"type": "linked"`; a view out of date is marked, [Out-of-date views](#out-of-date-views)), `items` (its own items on no view, each `annotation` and `type`: *The sheets' contents* below) and `out_of_date_views`; a cut sheet's one sheet: `name`, `size` (`600 x 300 mm`) and `views` (its parts) |

`exported` numbers the drawings `add_drawing` laid out from a `layout`,
in the order they were made (1, 2, …; 0 for the others): File › Export
Drawing offers the highest one first and writes it as it is. A drawing is
never laid out again: what was made on it by hand stays.

### A sheet's setup

`add_drawing`, `add_drawing_sheet` and `edit_drawing_sheet`
([its entry](drawing-annotations.md)) take a sheet's setup:

- `size`: `A4` (the default) … `A0`, `ANSI_A` … `ANSI_E`, or
  `{"width", "height"}` in mm of the user's own (10 to 10 000 each way);
- `orientation`: `landscape` (the default) or `portrait`;
- `projection`: `third_angle` (the default) or `first_angle` (ISO 5456-2);
- `title_block`: `title` (the component's name, or the design's: the
  `drawing` query's `title`, else the root's name unless it is `Root`),
  `number` (the drawing number; without one the simple block names the
  bodies drawn), `author` (`DRAWN BY`; without one `MADE WITH Mitcad`),
  `date` (today's when drawn) and `properties` (the sheet's values of its
  template's own properties, *Title block fields* in [drawing-annotations.md](drawing-annotations.md));
  a field left out stays, `""` clears it;
- `units`: a length unit symbol; the design's when left out or `""`;
- `annotations`: `{"dimensions", "hole_table", "sketch_dimensions"}`,
  File › Export Drawing's automatic annotations, all off for a new
  drawing (those of its options for one laid out from a `layout`);
- `template`: [Drawing templates and revisions](#drawing-templates-and-revisions).

A drawing of several sheets numbers them in the title block (`A3 1/2`).
The title block's material and mass are those of the bodies the drawing's
views show (its component's shown bodies while it has no view). Moving,
renumbering and duplicating sheets: [Sheets](#sheets).

### The `drawing` query: a drawing

The `drawing` query ([its entry](drawing-annotations.md); `drawing`,
`sheet` (0), `geometry` (true), `title`, `cached` (false)) gives the
drawing's settings ([Drawing settings](#drawing-settings)) and its
`sheets`, each with `name`, `size`, `orientation`, `projection`, `width`,
`height`, `title_block`, `units`, `annotations`, `template` and `views`
(each view's fields: [The `drawing` query: a view](#the-drawing-query-a-view)).
The sheet asked for is drawn: each view's `box` on the sheet (null when
it shows nothing), its `warnings` or `error` ([Views](#views)), the
sheet's `scale` (its first base view's) and `warnings`, and with
`geometry` its `groups` as the export writes them and `pens`:

- a group: `class`, `id`, `items`: `{"line": [a, b], "pen"}`, `{"arc":
  {"center", "radius", "start", "end"}, "pen"}`, `{"polyline": points,
  "closed", "pen"}`, `{"fill": points}`, `{"shade": points, "from", "to",
  "colors"}` (a linear gradient: `colors[0]` at `from`, `colors[1]` at
  `to`, sRGB 0–1, [Shaded drawing views](#shaded-drawing-views)) and
  `{"text", "at", "height", "width", "angle", "anchor"}` (`width`: how
  wide the layout measures the text in sheet millimetres, Helvetica's
  advances as the PDF writes it; the application paints it that wide);
- pens: `thick`, `extra_thick`, `thin`, `hidden`, `hatch`, `chain`,
  `frame`, and for lines and arcs drawn by hand `dashed_thick`,
  `dashed_extra_thick`, `chain_thick`, `chain_extra_thick`
  ([A drawn line's width and pattern](#a-drawn-lines-width-and-pattern));
- `pens`: the writers' widths and dashes of those pens in sheet
  millimetres (`{"thick": {"width": 0.35, "dashes": []}, "extra_thick":
  {"width": 0.7, …}, …}`): the application draws the sheet with them;
- the groups: `view` (`id` `view-front`, … by its direction,
  `view-section`, `view-detail`, else `view-V<id>`), `view-label`,
  `section-line`, `detail-circle`, the automatic annotations' groups,
  `frame`, `title-block`; each view drawn names the `group` of its lines
  (`view-front`), which the application draws scaled while a new scale
  is worked out.

With `cached` the sheet is drawn only from the projection cache
([How views are projected](#how-views-are-projected)).

### The `drawing` query: a view

Each view of a sheet (`view_json` in `core/model-api/src/drawings.rs`):
`id`, `type`, `parent`, `parent_sheet`
([Views moved to another sheet](#views-moved-to-another-sheet)), `place`,
`scale` and `scale_text`, `own_scale`, `sheet_scale` and `sheet_scale_text`
([Views at the sheet's scale](#views-at-the-sheets-scale)),
`automatic_scale` (what it would be without its own: its parent's, twice
that for a detail, 1:1 for a base view), `style`, `own_style`,
`no_hidden_lines` (why the style's `hidden_lines` draws nothing in it:
`"section"` for a section and a detail of one; null when the style
decides, [Hidden edges in isometric views](#hidden-edges-in-isometric-views)),
`label`, `label_offset`, `letter_offsets`, `arrow_offsets`, `aligned`
(`"x"`, `"y"`, an auxiliary view's line as `[dx, dy]`, or null),
`breaks`, `can_inherit_breaks`, `inherit_breaks`, `inherited_breaks`,
`local_sections`, `center_marks`, `retrieved_dimensions`,
`model_annotations`, `annotations` (their ids), `rotation`, `sketch`
(the ids of what is drawn in it), `lines` (its line styles),
`body_edges` (its hidden and tangent edges per body),
`hidden_placements` and, when it hides any, `hidden_placement_names`
([Bodies and components hidden in a
view](#bodies-and-components-hidden-in-a-view)), `explode`,
`hidden`, `frame`, `thread_symbols`, `show_zone` and, on the sheet drawn,
the `zone` its label names ([A sheet's zones](#a-sheets-zones)); a base
view's `direction` and
`subject`, a projected view's `side`, a section's `letter`, `hatch`,
`span`, `bounded`, `depth`, `cut`, `section_type` and `placement`, an auxiliary
view's `letter`, `toward_eye` and `origin`, a detail's `letter` and
`circle` (`center` and `radius` on the sheet). Each field is described
with its view type ([Views](#views), [Section views](#section-views),
[Detail views](#detail-views), [Local sections](#local-sections),
[Line styles in drawing views](#line-styles-in-drawing-views),
[Hidden and tangent edges per body](#hidden-and-tangent-edges-per-body)).

On the sheet drawn each view also has its `box` (null when it shows
nothing), the `group` of its lines, a base view's `warnings` (the
recorded bodies and occurrences that are gone, the rest drawn), or
`error` (why it is not drawn: `the body F9.b0 is gone` when nothing of
its subject is left, `the occurrence O3 is gone`, `its parent, view 2,
is not drawn`, a kernel failure) with `broken` and a 30 mm `box` about
its place, so that it can be picked and deleted; the other fields of the
sheet drawn (`label_box`, `letter_boxes`, `label_at`, `letter_at`,
`cut_line`, …) are named in their sections.

### A drawing in the design file

`"drawings": [{"uid", "name", "component" (unless the root's), "exported"
(when a layout laid it out), "defaults", "sheets": [{"name", "size",
"orientation", "projection", "title_block", "units", "annotations",
"template", "views": [{"id", "kind": {"type": "base", "direction"} |
{"type": "projected", "parent", "side"} | {"type": "section", "parent",
"origin", "normal", "span", "letter", "hatch"} | {"type": "detail",
"parent", "center", "radius", "letter"} | {"type": "auxiliary", …},
"place", "scale", "style", "label", "subject", "breaks", "aligned", …}]}]}]`,
left out when there are none, each field at its default left out; the
views' other fields are named in their sections. The comparison of
versions lists drawings by id with their changed fields
(`sheets[0].views[1].place`). Every base view (and a laid out section
without a parent) is written with its `subject`; a view placed with the
whole component is written as `{"type": "bodies", "bodies": [{"body",
"occurrence"}, …]}`, which older MitCads read as chosen bodies. A file's
base view without a `subject` is pinned when the design is read and
recomputed ([What a drawing keeps](#views)). Saved, undone, compared and
copied with a component's drawings: the whole drawing, its templates
and revisions too.

Classes: the commands and the `drawings` and `drawing` queries are the
model's (`classes.rs`). `export_drawing` with `drawing` writes a kept
drawing, and so does `mitcad-cli export-drawing` with `--drawing`
([Exporting drawings](#exporting-drawings)).

Tests: `core/model-tests/drawing/src/stored_tests.rs` (directions of
projected and section views; the definition, its checks and file form;
views placed, projected, cut and detailed; moves in line with parents;
breaks; the model changed under a drawing and projections kept; undo,
the design file, the comparison; refusals; a component's drawings copied
and deleted with it, and inserted with a design; a kept drawing exported;
a laid out drawing the same as the export's; the drawings laid out
numbered and one written again as it is; per-body sheets; hole tags per
view and under breaks; first-angle placement; a detail of a section;
sections and details on a broken view; views with sections or details
turning; a view that cannot be drawn; a made component's drawings; a view
that keeps what it showed when placed and an older file's view pinned),
the tests in `core/model-drawing/src/clip.rs`; `tools/ui-drawings-test.sh`,
`tools/ui-windows-drawings-test.ps1` (`app.ui-windows-drawings`);
`tools/cli/drawing-keeps-content-test.cmake` (`cli.drawing_keeps_content`),
`tools/ui-drawing-keeps-content-test.sh`.

## Drawing settings

`edit_drawing` sets the drawing's settings (Drawing settings in the
application; `add_drawing` takes `decimals`, `text_height`, `standard` and
`dimension_color`). They are kept in the drawing's `defaults` in the file, each
left out while unset, so that a drawing without them draws as their
defaults say; the `drawing` query gives each under its name (null while
unset, where a default is named). Every change is one undo step
(`Edit Drawing1`).

| Setting | Values | What |
|---|---|---|
| `decimals` | 0 to 6; `null` none | the decimals of every dimension without its own `format.decimals` (that one wins; clearing it takes the drawing's again), and of the retrieved sketch dimensions; without either, as many as a value needs, up to three |
| `text_height` | paper mm, more than 0 and at most 100; `null` none | the letters' height of every annotation without its own `height` (dimensions, leaders, datum labels, frames, finish symbols, balloons, tables, whose cells and rows grow with them; text notes and texts); without either 3.5 mm |
| `standard` | `iso` (the default), `asme` | the dimensioning standard ([below](#the-dimensioning-standard)) |
| `center_pattern` | `continuous`, `dashed`, `chain`, `phantom`; `null` | the pattern of the centre marks and centrelines added by hand whose own is Auto; `null`: long dash dotted ([Centre marks' and centrelines' ends](#centre-marks-and-centrelines-ends-and-pattern)) |
| `center_reach` | paper mm, -100 to 100; `null`: 0 | added to every end of those centre marks and centrelines |
| `letter_gap` | paper mm, 0 to 100; `null`: 1.5 | how far a section's letters stand behind their arrows ([Labels and letters of views](#labels-and-letters-of-views)) |
| `sections_along_line` | bool | new section views are made with `bounded` true when `add_drawing_view` leaves `bounded` out ([Section views](#section-views)) |
| `drag_box` | bool | Show Dimension Drag Box, read by the application: a dimension dragged shows its whole box as well as itself |
| `extension_gap` | paper mm, 0 to 10; `null`: 1 | Extension Line Gap (*Extension Line Gap* in [drawing-annotations.md](drawing-annotations.md)); outside the range refused (`an extension line's gap is 0 to 10 mm`) |
| `decimal_separator` | `point` (the default), `comma` | Decimal Separator ([below](#the-decimal-separator)) |
| `grid`, `snap_grid` | paper mm, 0.1 to 100 (`null`: 5); bool | the sheet's grid and Snap to Grid ([Snap to Grid](#snap-to-grid)) |
| `label_height` | paper mm, 1.8 to 20; `null`: 5 | View Label Height ([Labels and letters of views](#labels-and-letters-of-views)) |
| `paper_units` | a length unit; `null` or `""` none | Paper Units ([below](#paper-units)) |
| `line_widths` | `iso_128` (0.18, 0.35, 0.7 mm; the default), `asme_y14_2` (ASME Y14.2's thin 0.3 and thick 0.6 mm; the standard has no extra-thick width, so MitCad's own 1.2 mm, twice the thick line), `custom` with `thin_width`, `thick_width`, `extra_thick_width` (paper mm, 0.05 to 2, refused in words outside; `null` ISO 128's; kept while another set is chosen) | Line Widths: the widths of every narrow, wide and extra wide line of the drawing; hatching (0.13) and the frame (0.5) keep theirs, and `standard` does not change them. The `drawing` query answers `line_widths`, the three Custom widths and `widths` (the three it draws with). What follows them: *Line Widths* in [drawing-annotations.md](drawing-annotations.md) |
| `length_display`, `fraction_precision` | `decimal` (the default), `fractional_inches`, `feet_inches`; 2, 4, 8, 16, 32 or 64 (`null` and left out: 64; another refused: `a fraction precision is 1/2, 1/4, 1/8, 1/16, 1/32 or 1/64 inch`) | Length Display and Fraction Precision: how every sheet whose units are `in` or `ft` writes lengths (`drawing::Units::for_drawing`; a metric sheet stays decimal); the `drawing` query answers both (`fraction_precision` always a number). What follows them: *Fractional inches* in [drawing-annotations.md](drawing-annotations.md) |
| `alternate_units` | `fractional_inches`, `feet_inches`, `mm`, `cm`, `m`, `in`, `ft`; `null`: off (the default) | Alternate Units: the length of every dimension (linear, aligned, ordinate, radius, diameter, those retrieved from sketches too) written a second time in this unit, `25.4 mm / 1 in`, a fraction at the drawing's Fraction Precision; a dimension's own `format.alternate_units` wins, `off` for none. Not for angles, a Replace Value text, Limits or a thread's designation. How it is written: *A dimension's value* in [drawing-annotations.md](drawing-annotations.md#a-dimensions-value) |
| `dimension_color` | `red`, `yellow`, `green`, `cyan`, `blue`, `magenta`, `gray`; `null` none | New Dimension Color: the `color` a dimension (`linear`, `angle`, `radius`, `diameter`, `ordinate`) added without its own is stored with; dimensions there keep theirs, and every other annotation, a hole callout too, stays Auto. `null`: new dimensions are Auto. *New dimensions' colour* in [drawing-annotations.md](drawing-annotations.md#colours-letters-and-hidden-annotations) |

```json
{"cmd": "edit_drawing", "drawing": "D1", "decimals": 1, "text_height": 2.5}
{"cmd": "edit_drawing", "drawing": "D1", "decimal_separator": "comma"}
{"cmd": "edit_drawing", "drawing": "D1", "paper_units": "in"}
{"cmd": "edit_drawing", "drawing": "D1", "paper_units": null}
{"cmd": "edit_drawing", "drawing": "D1", "dimension_color": "blue"}
{"cmd": "edit_drawing", "drawing": "D1", "alternate_units": "in"}
```

A value out of its range or not one of its values is refused in words.
`add_drawing_annotation` and `edit_drawing_annotation` take `height` for
every annotation (`null`: the drawing's again). File: the drawing's
`defaults` (`decimals`, `text_height`, `standard`, …) and an annotation's
`height`, each left out when none.

Code: `core/model/src/drawing/def.rs` (`DrawingDefaults`),
`core/model-api/src/drawings.rs` (`edit_drawing`).

### The dimensioning standard

A drawing's dimensions are written to ISO 129-1 (`iso`, the default) or
ASME Y14.5 (`asme`); the model's 3D annotations keep ISO 129-1.
`add_drawing` takes `standard`; left out, the template's (the built-in
ANSI template's is `asme`, ISO's `iso`; [Drawing templates and revisions](#drawing-templates-and-revisions)),
else `iso`. `edit_drawing` takes `standard`: every dimension of the
drawing follows. The `drawing` query gives `standard`; the file the
drawing's `defaults.standard`, left out for `iso`, so a file without it
opens as ISO. A template's optional `standard` is what a drawing made
with it starts with, as its `projection`; `save_drawing_template` keeps
the drawing's.

- **ASME layout.** Linear, aligned, angular and ordinate values (their
  tolerances with them) are written horizontal, reading from the bottom of
  the sheet: a linear's or an aligned one's in a break of its dimension
  line, an angle's in a break of its arc, centred there; an ordinate's
  beyond its line's end. A value that does not fit between the feet (its
  box and the text gap on each side) goes beyond the line's end, past an
  arrow, the line run on to it (a short upright one on an elbow; one that
  fits with no room for the arrows beside it keeps its place and has the
  arrows outside); an angle's outside the arc. The text offset keeps its
  meaning: along the line (the way ISO's text reads) and across it; the
  break follows the text while it sits on the line, and a text moved past
  an end has the line run on to it. Placing and dragging (`placed_at`,
  `moved`) are as under ISO, except that a value drawn past the line's end
  starts its drag from there. Radius, diameter of a circle seen end on and
  leader texts stay horizontal on a shoulder. The same layout serves the
  drawing editor and every export (PDF, SVG, DXF, DWG), and the retrieved
  sketch dimensions and the export's automatic overall dimensions of a
  kept drawing.
- **ASME values in inches.** When the sheet's length unit is the inch,
  values have no unit after them (the title block's units field names it)
  and no zero before the decimal point: `.44`, deviations `+.005`/`-.005`,
  `±.002`. Both writers follow: the annotation words (`value_text`) and
  `Units::length` (automatic overall dimensions, retrieved sketch
  dimensions). Millimetre values under ASME keep their leading zero, and so do
  the values of ISO drawings.

Code: `core/model/src/drawing/mod.rs` (`Standard`, `Units::under`,
`without_leading_zero`), `def.rs` (`DrawingDefaults::standard`),
`template_def.rs`, `core/model-drawing/src/compose.rs` (`broken_line`,
`unidirectional_middle`), `annotate.rs` (`Frame::standard`,
`unidirectional_text`, `broken_arc`), `core/model-api/src/annotations.rs`
(`dimension_label`), `drawings.rs`. Tests:
`core/model-drawing/src/annotate_asme_tests.rs`,
`core/model-api/src/annotations.rs`
(`asme_inch_values_drop_the_unit_and_the_leading_zero`),
`core/model-tests/drawing-views/src/standard_tests.rs`.

### The decimal separator

`decimal_separator` (Drawing settings › Decimal Separator): the numbers
the drawing writes, with a decimal point (`12.5`, `point`) or a decimal
comma (`12,5`, `comma`). It is kept as `DrawingDefaults::decimal_separator`,
saved as `"decimal_separator": "comma"` and left out at `point`, so a
drawing without it reads with a point. Another value is refused. The
`drawing` query answers it as `decimal_separator` (`point` when the
drawing has none).

With `comma`, every number the drawing writes itself takes a comma, on the
sheet (`drawing` query: the groups' texts, the annotations' `label`, the
`title_fields`), in print and in `export_drawing` (PDF, SVG, DXF, DWG):

- dimension values and their tolerances (symmetric, deviations, limits, a
  fit's deviations), angles, a feature control frame's zone, the model's
  annotations a view brings in, the sketch dimensions a view retrieves,
  hole callouts (`value_text`, `Units::length`);
- the cells MitCad works out in its tables: a parts list's number
  properties (a mass, an area, a volume) and its material values, a hole
  table's sizes and positions, a bend table's angles and radii; a table
  sorted by such a column orders `2,5` before `12,5` (`compare_cells`);
- the scale in a view's default label (a detail's, or a view's that is not
  at the sheet's; also in the views' `label` of the `drawing` query, and a
  detail's in that of the `drawings` query), a Flat Pattern's bend notes;
- an edge break symbol's limits (`±0,05`, `+0,3` over `-0,1`) and a weld
  symbol's sizes, lengths and gaps (`a4,5`, `s8,5`, `2×12,5 (37,5)`, by
  AWS A2.4 `10 (8,5)`); a weld's tail text stays as typed;
- the values filled into notes, texts in views and on the sheet, and
  title block fields: `{param:Name}` numbers, a mass worked out or stored
  as a number, `{scale}`, a property whose value is a number.

Text a person typed keeps its points: a note's or a dimension's own words
(`before`, `after`, `replace`, `prefix`), a text parameter, a property
stored as text, a title block field's own words, revision rows. The
model's own annotations and measurements, the parameters, CSV exports and
number input are not affected.

Code: `mitcad_model_drawing::DecimalSeparator` (`write`), carried in the
sheet's `Units` (`Units::for_drawing`), in the api's `Units` and in the
annotation layout's `Frame` (`separator`, beside `standard`; read by
`edge_break::edge_break_symbol` and `weld::weld_symbol`). Tests:
`core/model-drawing/src/decimal_separator_4118_tests.rs`,
`core/model-tests/drawing/src/decimal_separator_4118_tests.rs`,
`core/model-tests/drawing/src/decimal_separator_4149_tests.rs` (edge break
and weld symbols on the sheet and in the PDF, SVG, DXF and DWG), the
layout's `the_limits_take_the_drawings_decimal_separator` and
`sizes_and_lengths_take_the_drawings_decimal_separator`, the api's
`a_drawing_with_a_decimal_comma_writes_its_numbers_with_it`.

### Paper units

`paper_units`: the length unit (`mm`, `cm`, `m`, `um`, `in`, `ft`, `mil`
or another symbol of the length table, as a sheet's `units`) the
application shows and takes its Drawing settings' paper lengths in
(`text_height`, `center_reach`, `letter_gap`, `label_height`,
`extension_gap`, `grid`), on every sheet of the drawing. `null` or `""`
takes it away: the application then follows the shown sheet's `units`,
the design's length unit when that has none. An unknown unit is refused
(`unknown length unit “furlong”`). It is kept as
`DrawingDefaults::paper_units` and answered by the `drawing` query as
`paper_units` (null while unset).

It changes nothing the model does: the paper lengths stay in paper mm in
the commands, the queries and the file, and the sheets' `units`, the
drawn sheet, its snapping, print and every export are the same with any
Paper Units.

Tests: `core/model-tests/drawing/src/paper_units_4580_tests.rs` (set,
another unit, undo, redo and reset by `null` and `""` on a two-sheet
drawing of an inch design whose second sheet has mm, the lengths and the
sheets unchanged; an unknown unit refused; saved and opened again, still
paper mm in the file, nothing written while unset; the SVG export the
same with and without it).

### Labels and letters of views

**View Label Height.** `label_height`: the letters' height of every
view's label (a section's `SECTION A-A`, a detail's `DETAIL B (2:1)`, any
other view's) and of the letters its section lines and detail circles
write, paper mm, 1.8 to 20; `null` takes the default, 5 mm. A value out
of range is refused: `a view label's letters are 1.8 to 20 mm high`. The
`drawing` query gives `label_height` (`null` while unset).

- A label's baseline stands `4 + label_height` mm under its view's box
  (9 mm at 5 mm): the tops of its letters stay 4 mm under the view at any
  height. A label dragged (`label_move`, `label_offset`) keeps its
  offset, measured from there.
- A section line's two letters are as high as the label. Each stands
  behind its arrow by the drawing's `letter_gap` plus half of what its
  height differs from 5 mm, its baseline under that point by 0.35 times
  its height (1.75 mm at 5 mm); a letter dragged (`letter_move`) keeps its
  offset from there. A detail circle's letter is as high too.
- The `drawing` query's `label_box` and `letter_boxes`, which a drag
  moves, are as high as the letters; prints and every export (PDF, SVG,
  DXF, DWG) draw the sheet's groups, so they show the same heights.
- The drawing's `text_height` (dimensions, notes, tables) and the title
  block's texts do not depend on it.

**A section's letters.** A section view's two letters on its parent's
cutting line move each on its own: `edit_drawing_view`'s `letter_move:
{"end": 0|1, "by": [dx, dy]}` (0 the letter at the line's start, 1 at its
end; sheet mm; drags add up) and `letter_reset: 0|1` (Reset Label
Position). Each is stored in the section view as `letter_offsets: [[x, y],
[x, y]]`, its offset from where it stands behind its own arrow (left out
while both are zero), so it follows the line when the parent moves or its
scale changes; Look the Other Way (`flip`) swaps the two, so each stays
with its own arrow, which is then at the line's other end. The line, the
arrows and the other letter stay; the view's own caption (`label_offset`)
is separate. The undo steps are `Move a letter of view <id> of <drawing>`
and `Reset a letter of view <id> of <drawing>`. A detail's one letter and
an auxiliary view's are `end` 0 ([Snap to Grid](#snap-to-grid),
[Auxiliary views](#auxiliary-views)); any other view is refused (`only a
section, a detail or an auxiliary view has a letter to move`), and `end` 1
on a detail or an auxiliary view (`a detail has one letter, the first`). A
file is refused whose view keeps letter offsets and is not a section, a
detail or an auxiliary view (`only a section view has letters on a cutting
line`), or whose detail or auxiliary view has a second offset (`a detail
has one letter`, `an auxiliary view has one letter`). The `drawing` query
lists each section view's `letter_offsets` and, on the sheet drawn, its
`letter_boxes` (each letter's box on the sheet, the line's start's first)
for a drag. Print and every export draw the same composed sheet
(`compose::section_letters`).

**A half section** is a section limited to its line (`bounded`) from an
outside edge of the view to its symmetry axis: the cut goes only there,
so the section view shows one half cut and the other as it is; the
Section View tool's Half Section sets it up ([Section views](#section-views)).

**A dimension's drag preview.** `drawing_snap` of a dimension's `move`
answers `preview: {"group", "box"}`, the dimension laid out where it goes
(snapped, or free with `free`), as it does for a hole callout.

Code: `DrawingDefaults::label_height` and `DrawingView::letter_offsets`
in `core/model/src/drawing/def.rs`; `PlacedView::label_group`,
`section_letters`, `section_letters_at`, `section_letter_box`,
`SectionMark::letter_offsets` and `detail_circle` in
`core/model-drawing/src/compose.rs`; `edit_drawing` and
`edit_drawing_view` in `core/model-api/src/drawings.rs`;
`core/model-api/src/drawing_spacing.rs`. Tests:
`core/model-tests/drawing-views/src/label_height_tests.rs` (5 mm while
unset; 3.5 mm for a section's label and letters and a detail's label and
letter, saved, undone and redone; a 12 mm label 16 mm under its view and
its letters moved behind their arrows; dragged labels keeping their
offsets; heights out of range refused),
`core/model-tests/drawing-views/src/section_letter_tests.rs` (each letter
alone, reset, the parent moved, flipped, saved and reopened, the letters'
gap, a half section's mark, new sections along their line). The panel:
[app/COMMANDS.md](../../../../app/COMMANDS-3.md#drawing-center-line-ends-section-letters-and-drawing-settings-mitcad3466-github-1169).

The application's sheet panel (nothing selected) has the drawing's
*Decimals* and *Text Height*; an annotation's panel its *Text Height*
(empty: the drawing's) (app/COMMANDS.md, *Drawings*).

## Sheets

A drawing's sheets are in an order of the user's, numbered from 0. The
order is the one the sheet tabs, the Drawings card's sheet rows, the
`drawing` and `drawings` queries, the title blocks' sheet numbers (`1/3`)
and `export_drawing` of all the sheets (the PDF's pages, the numbered SVG
and DXF files) follow. A sheet is added with `add_drawing_sheet`, changed
with `edit_drawing_sheet` and deleted with `delete_drawing_sheet`
([Drawings in the design](#drawings-in-the-design)); these commands move,
rename and copy whole sheets:

| Command | Fields | Result |
| --- | --- | --- |
| `move_drawing_sheet` | `drawing`, `sheet` (the sheet moved, from 0), `to` (its place after the move, from 0) | `drawing`, `sheet` (its new place); undo step `Move Sheet3 of Drawing1` |
| `renumber_drawing_sheets` | `drawing` | `drawing`, `renamed` (how many names changed); undo step `Renumber Sheets of Drawing1` |
| `duplicate_drawing_sheet` | `drawing`, `sheet` | `drawing`, `sheet` (the copy's place), `name`; undo step `Duplicate Sheet1 of Drawing1` |

```json
{"cmd": "move_drawing_sheet", "drawing": "D1", "sheet": 2, "to": 0}
{"cmd": "renumber_drawing_sheets", "drawing": "D1"}
{"cmd": "duplicate_drawing_sheet", "drawing": "D1", "sheet": 0}
```

A cut sheet is neither duplicated, copied from nor pasted onto
([Copying and pasting drawing items](#copying-and-pasting-drawing-items)).

### Sheet sizes

Wherever a sheet size is given (a sheet's `size` in `add_drawing`,
`add_drawing_sheet`, `edit_drawing_sheet`, a template's `size`,
`export_drawing`'s `sheet`, the design file) it is a name (`A4` … `A0`,
`ANSI_A` … `ANSI_E`) or a size of its own, `{"width": 500, "height": 300}`
in mm, each side 10 to 10 000 mm. A sheet of its own size lies as given:
its `orientation` turns nothing. A template of such a size brings it to a
new drawing as a named one does, and `save_drawing_template` keeps it. The
`drawing` query's sheet `size` is the name, or `custom` with the sheet's
`width` and `height`; the `drawings` query, the title block's `{size}` and
the simple block's SHEET cell name it `500 x 300 mm`. Exports are written
at that size (the PDF's page, the SVG's `width` and `height`, the DWG's
paper). Refused: a side out of range (`a sheet of its own size is 10 to
10000 mm each way`), an object with other fields than `width` and
`height`, an unknown name.

### Moving a sheet

`move_drawing_sheet` moves the whole sheet: its views, annotations and
text notes, its size, template and title block; the other sheets keep
their order around it (moved from 2 to 0, the sheets 0 and 1 become 1
and 2). View and annotation ids are the drawing's, so nothing that refers
to them changes. The same place is no change and no undo step; a sheet
the drawing does not have (either field) is refused. Undo puts the sheet
back in one step, and the order is saved with the design. In the drawing
editor a sheet's tab is dragged along the bar to move it
(app/COMMANDS.md, "Moving a drawing sheet by its tab").

### Renumbering sheets

A default sheet name is `Sheet` followed by digits only (`Sheet3`,
`Sheet12`); after sheets are moved such names may not follow the order
(`Sheet3`, `Sheet1`, `Sheet2`). `renumber_drawing_sheets` renames each
sheet with a default name `Sheet<n>`, `n` its place in the drawing from
1; a sheet with any other name keeps it, and its place still counts
(`Sheet4`, `Assembly`, `Sheet1` become `Sheet1`, `Assembly`, `Sheet3`).
Only names change: the order, the views, annotations, notes, templates
and title blocks stay, and the title blocks' sheet numbers, which follow
the places, are the same. One undo step; when every default name already
matches, `renamed` is 0 and there is no change and no undo step. A
drawing that is not there is refused. In the drawing editor:
app/COMMANDS.md, "Renumber Sheets".

### Duplicating a sheet

`duplicate_drawing_sheet` inserts the copy right after the sheet, with
its size, orientation, projection, units, template, title block,
automatic annotations and hatching, and copies of its views, annotations,
text notes and lines at the same places, with fresh ids and letters as a
paste gives them ([Copying and pasting drawing
items](#copying-and-pasting-drawing-items)). A sheet named `Sheet` and
digits gives the copy the first free `Sheet<n>`; another name gives
`<name> Copy` (`<name> Copy 2`, … when taken). The copy is edited and
deleted without the source. In the drawing editor: app/COMMANDS.md,
"Duplicate Sheet, box selection, Copy and Paste on drawing sheets".

Code: `core/model-api/src/drawings.rs` (`DrawingCommand::MoveSheet`,
`DrawingCommand::RenumberSheets`, `DrawingCommand::DuplicateSheet`),
`core/model/src/drawing/sheet_names.rs` (`Drawing::renumber_sheets`,
`is_default_sheet_name`), `core/model/src/drawing/sheet_copy.rs`
(`Drawing::duplicate_sheet`). Tests:
`core/model-tests/drawing/src/move_sheet_tests.rs` (three sheets with their
own views and notes: the last moved first and back, each sheet's views and
notes with it, undo and redo as one step, saved and read again, the PDF of
all sheets in the new order, the same place no step, a sheet out of range
refused), `core/model-tests/drawing/src/renumber_sheets_tests.rs` (the
third sheet moved first and renumbered, its views and notes with it, undo
and redo, saved and read again, the PDF's page order; custom names kept
with their places counted; an already numbered drawing no step) and the
unit tests in `sheet_names.rs`,
`core/model-tests/drawing/src/duplicate_sheet_tests.rs` (a sheet with a
projected view, a section, a datum label, a frame, a dimension, a note
and a line duplicated with fresh ids and letters, one undo step, saved
and read again, edited and deleted without the source; the names; a cut
sheet), `core/model-tests/drawing/src/title_block_tests.rs` (a custom
size kept, saved and exported at that size, and refused out of range).

## Drawing templates and revisions

Sheet templates and revision tables of drawings
(`core/model/src/drawing/template_def.rs`, `core/model/src/drawing/mod.rs`,
`core/model-drawing/src/template.rs`, `api/drawing_templates.rs`). A
**template** is data: the frame's margins, the title block's size, lines,
fields and images, where the projection symbol goes, and a revision table
above the block. A sheet keeps a complete copy of the template it was
given (`template` in the file), so a drawing looks the same wherever its
design goes and a library change never changes it; a sheet without one
keeps the simple title block of File › Export Drawing.

Templates come from three places:

- **built-in**: `iso` (A sizes, A3 to start with; 20 mm filing margin,
  10 elsewhere; a 180 x 36 mm block), `ansi` (ANSI sizes, B to start
  with; 12.7 mm margins; a 178 x 40 mm block) and `blank` (no frame and
  no title block, 10 mm margins, no size of its own; listed after ISO and
  ANSI), the JSON files in `core/model-drawing/src/templates/`;
- **user**: `drawing-templates/<id>.json` in the user's library folder,
  beside its materials and print profiles (`print_library::user_library`,
  `MITCAD_PRINT_LIBRARY_DIR`);
- **project**: `drawing-templates/<id>.json` in the project's library
  folder (`<project>/print-library`), versioned with the project.

A template file: `{"format": "mitcad-drawing-template", "id", "name",
"size" (the sheet a drawing made with it starts with, a name or a size of
its own, [Sheet sizes](#sheet-sizes)), "projection" (its projection
method, `first_angle` or `third_angle`; ISO first, ANSI third), "standard"
(`iso` or `asme`), "dimension_color" (the New Dimension Color a drawing
made with it starts with, [Drawing settings](#drawing-settings); left out
for none, as in the built-in and the imported templates), "margins":
[left, bottom, right, top], "show_frame", "show_title_block" (both true
when left out, below), "zones" (false when left out, [A sheet's
zones](#a-sheets-zones)), "title_block": {"width", "height", "lines": [[x0,
y0, x1, y1], …] (a line of a Width, Pattern or Pattern Scale of its own
an object, [Title block lines' Width and
Pattern](#title-block-lines-width-and-pattern)), "fields": [{"label", "text", "at": [x, y], "size": [w,
h], "height"}], "images" (below), "projection_symbol": [x, y]},
"revision_table": {"rows": 4}}`, lengths in mm from the block's lower left
corner; the id is the file's name. A template file may be 16 MB. A
field's label is written small in its cell's upper left corner, its text
at the bottom, made smaller down to 2 mm and then cut when it is too
wide. Names in braces in a text are filled in from the design whenever
the sheet is drawn, so the block follows the design:

| Name | Value |
|---|---|
| `title` | the sheet's title (`title_block.title`), else the component's property `Title` (the root's is the design's summary, `Summary/Title`), else the component's or the design's name (the `drawing` query's `title`) |
| `name` | the component's or the design's name |
| `drawing` | the drawing's name |
| `number` | the sheet's drawing number, else the component's part number |
| `part_number`, `description` | the component's properties `Part number`, `Description`; a description without one is `Summary/Comments`, the component's, else the design's |
| `part_name`, `sheet_part_number` | the name and the property `Part number` of the component the sheet's views show ([The component a sheet shows](#the-component-a-sheet-shows)); a property so named goes first |
| `material` | the component's property `Material`, else the materials of the bodies it shows, each once: a body without its own takes the nearest default up its path from the component, then the component's and those above it where it is first placed, then the root's |
| `mass` | the component's property `Mass` (stored or its library's, not the one worked out), else the bodies the component shows, each where it is placed: their volumes (kept by shape version) times their materials' densities, in the design's mass unit |
| `author` | the sheet's (`title_block.author`), else the property `Author`, else the design's summary's `Summary/Author` |
| `date` | the sheet's, else today's |
| `scale` | the sheet's first base view's |
| `sheet`, `sheet_number`, `sheets` | `1/2`, `1`, `2` |
| `size`, `units`, `projection` | `A3` (`ANSI B`; a size of its own `500 x 300 mm`), the length unit, `THIRD ANGLE` |
| `revision` | the latest revision's letter, `-` before the first |
| `param:Name` | the design's parameter `Name` (`120 mm`, `15°`, a text parameter's text), the reference itself when the design has none ([Parameters in drawings' texts](parameters.md)) |
| any other | a property of the drawing's component, `Key` or `Set/Key` (empty without one) |

#### The component a sheet shows

`{part_name}` and `{sheet_part_number}` follow the sheet, where `{name}` and
`{part_number}` are the drawing's component's on every sheet. Each view of
the sheet that is not hidden shows a component by the rule of its notes'
properties ([Properties in drawings' notes and
texts](parameters.md#properties-in-drawings-notes-and-texts), `view_component`):
an occurrence's, the one that holds every body of the view or Flat Pattern,
the drawing's for the whole; a derived view its base view's. When all show
the same component, in whichever occurrences, the two names are its name (the
drawing's component's as `{name}`) and its `Part number`, empty without one.
They are empty when the views show different components, when one cannot be
told (a view that is not drawn; a view of a linked design's drawing) and on a
sheet without views. A value of that name of the sheet, the template's own
property or the drawing's component's property goes first, as for any other
name: designs and templates could have one before the names came. Such a
property of a template or a sheet is kept and edited; `edit_drawing_title_block`
adds none. Notes and texts show the same values.

Code: `sheet_component` and `title_lookup` (`drawing_templates.rs`),
`SHEET_COMPONENT_NAMES` (`template_def.rs`). Tests:
`core/model-tests/drawing/src/sheet_part_names_8131_tests.rs`.

**Choosing a template.** `add_drawing`, `add_drawing_sheet` and
`edit_drawing_sheet` take `template`: a built-in one's id (`iso`, `ansi`,
`blank`), a template's data as `drawing_templates` lists it (a user's or a
project's, or one `import_drawing_template` answers, without its
`choice`), or `""`/null for the simple title block. `add_drawing` takes
the template's `size`, `projection`, `standard` and `dimension_color`
unless they are given (not the projection with a `layout`, whose views are
placed by the layout's projection); a new sheet takes the last sheet's
template, and a template given to a sheet of a drawing there changes none
of the drawing's settings.

**Revisions and saving a template:**

| Command | Fields | Result |
|---|---|---|
| `add_drawing_revision` | `drawing`, `description` (needed), `letter` (the one after the latest: A, B, … without I, O, Q, then AA), `date` (`YYYY-MM-DD`; today's), `author`; `revision` is refused | `revision`; undo step `Add revision A to Drawing1` |
| `edit_drawing_revision` | `drawing`, `revision` (its letter), and what changes: `letter`, `description`, `date` (`""`: today's, as for a new one), `author` (`""` clears) | undo step `Edit revision A of Drawing1` |
| `delete_drawing_revision` | `drawing`, `revision` | undo step `Delete revision A of Drawing1` |
| `save_drawing_template` | `drawing`, `sheet` (0), `library` (`user` or `project`), `name`, `id` (from the name: `Company A3` → `company-a3`), `project` (the project's folder) | `path`, `id`, `choice` (`project:company-a3`); writes the sheet's template with its size and projection method and the drawing's `standard` and `dimension_color`, replacing one of the id; no undo step |

The `drawing_templates` query (`project`: the project's folder) lists
`templates`, each a template's data with its `library` (`builtin`,
`user`, `project`) and its `choice` (`iso`, `user:<id>`,
`project:<id>`), the built-in ones first, then the user's and the
project's by name, `show_frame` and `show_title_block` in the data when
false, `zones` when true; and `problems` (files that are no template).

The `drawing` query gives each sheet's `template` (`id`, `name`,
`library`, `choice`, `show_frame`, `show_title_block`, `zones`; null for
the simple block), the drawn sheet's `title_fields` (each `label` with its `text` as
drawn; the simple block's TITLE, DRAWING NO. or BODY, DATE and DRAWN BY;
empty without a title block), `frame` (its corners), `title_box` (the
block's corners on the sheet) and `title_block_layout` (the block; the ISO
template's for the simple block), and the drawing's `revisions`
(`letter`, `description`, `date`, `author`) and `next_revision`. A
template's sheet draws `frame`, `title-block` (its images, lines, labels,
values and the projection symbol) and, once the drawing has a revision,
`revision-table` (REV, DESCRIPTION, DATE, BY by default: its `rows`
latest revisions above the block, the latest on top). The views' area is
within the template's frame, above its block and the revision table's
whole room (its `rows` and its header, 5 mm each), kept clear from the
start so that the first revision overlaps no view placed in the area
(the export's hole table keeps clear of it too). A table with `"place":
"frame_top_right"` is drawn in the frame's upper right corner instead
([The revision table's
place](drawing-annotations.md#the-revision-tables-place)). Exports (PDF,
SVG, DXF, DWG) write them as drawn.

Refused: an unknown built-in template, a template that is not one (an id
of other than letters, digits, `-` and `_`, no name, a block of no size, a
field without a cell, an image that is none, a revision table of other
than 1 to 50 rows, margins that leave no frame while the frame is drawn,
or a title block that with the revision table's room does not fit in the
frame of its own `size`), a sheet whose template does not fit it so (its
size or orientation changed, or the template given), a revision without
a description or with a letter the drawing has, saving the simple title
block as a template, and a library other than `user` or `project`.

Classes: the revision commands and `edit_drawing_title_block` are the
model's; `save_drawing_template`, `import_drawing_template` and
`drawing_templates` read and write library folders (file IO). Templates
and revisions are saved, undone, compared and copied with a component's
drawings as the rest of a drawing.

### Templates without frame or title block

A template has two options, `show_frame` and `show_title_block`, both
true when left out; the file leaves them out while they are true, so a
template or design without them reads with both on. (The key
`title_block` is the block's layout, so the options have names of their
own.)

- `show_frame: false` leaves the `frame` group out; the margins still
  bound the views' area, and margins that leave no frame are not refused.
- `show_title_block: false` leaves out the `title-block` group, its
  fields (the `drawing` query's `title_fields` is empty) and the
  `revision-table`; the template's checks skip the block's size and
  whether the block with the revision table's room fits in the frame. The
  template keeps its `title_block` layout (still required; Blank's is an
  empty 180 x 36 mm block), which the title block editor starts from when
  the block is put back. The sheet's own title, drawing number, author
  and date stay in the design (the sheet's `title_block`) and show again
  with a template that has a block.
- The views' area without a block reaches down to the frame's bottom, and
  the views keep 4 mm off the frame's lines only where they are drawn, so
  a Blank sheet's views use the whole sheet within its margins (on A3, 10
  to 410 by 10 to 287 mm).
- Exports (PDF, SVG, DXF, DWG) write the sheet as drawn: without the
  groups left out.

```json
{"cmd": "add_drawing", "size": "A3", "template": "blank"}
{"cmd": "edit_drawing_sheet", "drawing": "D1", "template": "blank"}
{"cmd": "edit_drawing_title_block", "drawing": "D1", "title_block": {"width": 180, "height": 36},
 "show_frame": true, "show_title_block": true}
```

### Images in the title block

A template's `title_block.images`: `[{"at": [x, y], "size": [w, h],
"data": "<base64>"}]`, mm from the block's lower left corner, the file a
PNG, JPEG or SVG image of 4 MB at most (known by its bytes: the PNG and
JPEG signatures, an SVG's root element). The sheet's copy of the template
keeps them, so a drawing carries its logo wherever its design goes. An
image is drawn whole in its box, its proportions kept (a PNG's and a
JPEG's pixels, an SVG's `viewBox`, else its `width` and `height`), in the
box's middle, under the block's lines and texts. The `drawing` query's
`title-block` group has it as `{"image": "<base64>", "format": "png",
"at": [x, y], "size": [w, h]}` (the fitted box on the sheet).

The exports (`core/model-drawing/src/pdf.rs`, `pdf_image.rs`,
`svg_image.rs`, `svg.rs`, `dxf.rs`):

- SVG: an `<image>` with the file as a data URL.
- PDF: a PNG decoded (any colour type, bit depth and interlacing) as an
  image with its transparency as a soft mask, a JPEG as it is, each file
  once per document.
- An SVG image in PDF, DXF and DWG goes in as its paths, read with usvg
  (CSS, `use`, transforms and shapes resolved): in a PDF as vector paths
  fitted in its box as the sheet draws it, its fills and strokes in their
  colours (a gradient as its mean colour), opacities as transparency,
  strokes' widths, caps, joins and dashes, clip paths; in DXF and DWG as
  lines (curves flattened within 0.01 mm) on a layer per colour and line
  weight, `IMAGE_<colour index>_<weight>` (the nearest colour index of
  the colour on white paper, 7 for black), a fill as its path's closed
  outline, a stroke on the weight nearest its width. Masks and filters of
  an SVG image are not applied, and DXF and DWG draw its paths without its
  clip paths.
- An SVG image's text goes in as the outlines of its glyphs, filled and
  stroked as its paths: laid out by usvg in the first font of its
  `font-family` the computer has (the system's fonts, read once per run,
  and the bundled Droid Sans, embedded in the model as sketch text embeds
  it in the geometry), else in Droid Sans, which is also every generic
  family (`sans-serif`, `serif`, `monospace`, `cursive`, `fantasy`) and
  the font of text that names none, so that such text has the same
  outlines on every machine; a character the font lacks comes from
  another font of the computer that has it.
- A PNG or JPEG image in DXF and DWG (which hold no raster image), and an
  SVG file usvg cannot read in any of the three, is its outline.

The export's `warnings` say what is left out or drawn otherwise: `a DXF
file holds no raster images: the title block's PNG and JPEG images are
written as their outlines`; `an SVG image of the title block cannot be
read: the PDF file has its outline`; for text in fonts the computer does
not have `the title block's SVG images name fonts this computer does not
have (Corporate Sans): the PDF file draws their text in Droid Sans` (each
`font-family` list as the file names it, several with `; ` between); for
characters no font of the computer has `the text of the title block's SVG
images has characters no font on this computer has: the DWG file cannot
draw them`; for pictures inside an SVG image `the pictures inside the
title block's SVG images are left out of the DXF file`. Refused: an image
of no box, one that is no image, larger than 4 MB or no base64.

### The title block edited on the sheet

The application's title block editor (app/COMMANDS.md, *The title block
editor*) edits a sheet's block in place with `edit_drawing_title_block`
([its entry](drawing-annotations.md#edit_drawing_title_block)):

```json
{"cmd": "add_drawing", "size": {"width": 500, "height": 300}, "template": "iso"}
{"cmd": "edit_drawing_title_block", "drawing": "D1", "title_block": {"width": 180, "height": 36,
  "lines": [[0, 18, 180, 18], [0, 30, 50, 30]],
  "fields": [{"label": "STOCK", "text": "{material}", "at": [0, 30], "size": [50, 6], "height": 2.5}],
  "images": [{"at": [2, 2], "size": [30, 12], "data": "iVBORw0KGgo…"}]}}
```

### Import Template…: a template read from a file

`import_drawing_template` makes a sheet template from a file: a DWG or DXF
drawing of a template's sheet, or a template file (`.f2t`) that holds
such a drawing in a zip archive. The model reads the drawing, maps it into
the template data and either answers it (`save` false) or saves it to the
user's or the project's library, as `save_drawing_template` writes a
sheet's template.

| Field | Meaning |
|---|---|
| `path` | the file read (64 MB at most) |
| `name` | the template's name; the file's name without its extension when left out |
| `library` | `user` or `project`; needed to save |
| `project` | the project's folder, when the design is in one |
| `save` | true (default): written to `library`; false: checked only, nothing written |

Result: `{id, template, notes, properties}` and, when saved, `path` and
`choice` (`project:company-a3`). `id` is made from the name as
`save_drawing_template` makes it, with `-2`, `-3`, … when a template file
of that library or a built-in template has it already: an import never
replaces a template. `template` is the template's data as
`drawing_templates` lists it (with `choice` when saved); `add_drawing`
and `edit_drawing_sheet` take it (without `choice`) as their `template`.
`notes` say in words what the drawing has that the template does not keep
and what was assumed; `properties` are the linked names the title block
does not know, which show the component's property of that name. The
command changes no design: no undo step.

What the drawing gives (`core/model-drawing/src/template_import.rs`):

- **The sheet and the frame.** The outermost closed rectangle of the
  drawing's lines (a side closed when its lines leave at most a hundredth
  of it open, at least 1 mm). A second closed rectangle inside it, at
  least half its width and height, makes the outer one the sheet's edge
  and the inner one the frame (`margins`); else the rectangle is the frame
  and the sheet is the smallest named size that holds it with at most 60
  mm to spare on a side, the frame in its middle (a note says so; a size of
  its own 10 mm larger all round when no named size does). A sheet within
  1.5 mm of a named size (either way) takes its name, else it is a size of
  its own (10 mm to 10 m a side). No closed rectangle: the drawing is a
  title block alone, and the template draws no frame (`show_frame`
  false). Lengths are taken in the drawing's units, millimetres when it
  has none.
- **The title block.** The largest closed rectangle with the frame's lower
  right corner, at most 60 % of the frame's height and without a revision
  table's header in it; with none, the box of what lies in the frame's
  lower half. Neither: the template draws no title block, and a note says
  so. Its straight lines become `title_block.lines` (its outline is drawn
  anyway), in mm from its lower left corner, to a thousandth of a mm.
- **Fields.** Each text of the block belongs to the cell its lines close
  round it (a text on a line gets a cell round itself); a cell's texts
  make one field, read from the top down. A text in angle brackets,
  square brackets, braces or `%<…>%` is **linked**: a name the title
  block knows shows that value (title or part name: `{title}`; part
  number; drawing number, dwg no: `{number}`; description; material;
  mass or weight; drawn by, author, designer, created by: `{author}`;
  date; scale; sheet; size or format; rev or revision: `{revision}`;
  units; projection; name, design name or file name: `{name}`; drawing
  name: `{drawing}`), any other name the component's property of that
  name (`<Checked By>` → `{Checked By}`). A cell with such a known label
  alone (`SCALE`) is that label over its value; a label (known, or any
  text above a linked one) over linked texts is the field's `label`, the
  rest its `text`; any other text is **fixed**, kept as written. The
  value's letters (`height`) are the tallest of its texts.
- **The revision table.** A row with a `REV` (`REVISION`) text and a
  `DESCRIPTION` text beside it makes `revision_table`: its rows are the
  lines the drawing's table has above the block, one above another at
  most 15 mm apart, less its header (1 to 50; 4 when the table is not
  above the block, and a note says it becomes MitCad's own above the
  block). The drawing's own table is drawn by MitCad's: when upright
  lines cut its header row into four cells, `REV` in the first and
  `DESCRIPTION` in the second, the cells' texts become the table's
  `columns`' headings and their widths its widths (the description's
  left out: it takes the rest; [A revision table in Edit Title
  Block](drawing-annotations.md));
  any other header gets MitCad's REV, DESCRIPTION, DATE and BY, and a note
  says so (Edit Title Block's Columns… changes them).
- **Projection and standard.** `FIRST ANGLE` or `THIRD ANGLE` written in
  the drawing sets `projection`, else third angle on an ANSI sheet and
  first angle on any other; `standard` is `asme` on an ANSI sheet, `iso`
  on any other.

Notes (each a sentence): the block's arcs, circles and curves left out
(a title block's lines are straight); the lines, texts and curves outside
the frame and the block (zone marks, notes) left out; turned texts written
level; images (`IMAGE`, OLE frames: add them with Edit Title Block),
filled areas (`HATCH`, `SOLID`, `WIPEOUT`), block references the reader
left out and items of other kinds, as the DXF reader's warnings and
`mitcad_dwg::flat::sheet_drawing` count them (a DWG drawing's paper space
when it has 2D entities, else its model space; lines, arcs, circles,
ellipses, points and texts); the sheet placed round a frame; the linked
names shown as properties.

Refused, in words, nothing written: a file that cannot be opened or read,
one larger than 64 MB, a file that is no DWG or DXF drawing and holds none
("Export the template as a DWG or DXF drawing and import that file."), an
archive whose files hold no such drawing (its title block in a form
MitCad does not know), a damaged archive, a damaged DWG or DXF drawing, a
binary DXF, a drawing with no lines, a sheet too small or too large, a
frame and block that make no template fitting its sheet (the template's
check), no name, and saving without a library or to a library other than
`user` or `project`.

### Tests of templates and revisions

- `core/model-drawing/src/template.rs`'s tests: the built-in templates,
  fields filled, revision letters, a filled template drawn, templates
  checked, saved and listed in folders of the test's own, a template
  fitting its sheet; sizes' JSON, images' kinds, proportions and boxes;
  the groups drawn without a frame or a block, the checks skipped, the
  JSON.
- `core/model-tests/drawing/src/template_tests.rs`: a template's
  projection method brought to a new drawing; a template's block
  following the design's material, mass, properties and sheets;
  revisions added, shown, edited, deleted, undone and saved; templates per
  sheet, a template's data with a property field, copied with a
  component; saved to a project's library and chosen; exported.
- `api::drawing_templates::tests`.
- `core/model-tests/drawing/src/title_block_tests.rs`: a template of a
  custom size with a logo round-tripping through the design file and a
  library and exported to PDF, SVG and DXF; an SVG logo fitted and its
  paths in the PDF, the DXF and the DWG without a warning; a block edited,
  undone and refused; the simple block edited into a template.
- `core/model-drawing/src/pdf_image.rs` (PNG decoding, filters, Adam7,
  JPEG) and `core/model-drawing/src/svg_image.rs` (paths, paints,
  transforms, clips, the box, flattening).
- `core/model-tests/drawing/src/blank_template_tests.rs`: a Blank sheet
  and a template without its frame drawn and exported to PDF, SVG and DXF
  without the groups left out, their views' area, the values kept; the
  options set and refused through `edit_drawing_title_block`; a template
  without the options read with both on.
- `template_import::tests` in `core/model-drawing`: a company's A3
  drawing (the sheet, margins, block, lines, fixed and linked fields with
  their labels, cells and letters, the revision table's three rows and the
  notes); an ANSI B frame drawn in inches without its sheet's edge, third
  angle and ASME; a sheet of its own; the drawing inside a zip archive;
  files refused; a frame without a block.
  `core/model-tests/drawing/src/template_import_3855_tests.rs`: checked
  without writing, saved to a project's library, chosen in `add_drawing`
  and in `edit_drawing_sheet` with its frame, title block and mapped
  fields drawn, a second import beside the first, the archive read;
  refused files leave the library as it was.
- `tools/ui-drawings-test.sh` (the ISO template chosen in Create Drawing,
  the title block's material following the body's, a revision added and
  exported), `tools/ui-drawing-title-block-test.sh`.

## Copying and pasting drawing items

A group of a sheet's views and annotations is copied with a query and
pasted with a command, onto a sheet of the same drawing, of another
drawing of the design, or of another design.

| Query | Fields | Result |
| --- | --- | --- |
| `copy_drawing_items` | `drawing`, `sheet`, `views` (ids; may name linked views), `annotations` (ids); either may be left out | `drawing`, `sheet`, `items` (`views`, `linked`, `view_items`, `notes`, `sketch`, `anchor`) |

| Command | Fields | Result |
| --- | --- | --- |
| `paste_drawing_items` | `drawing`, `sheet`, `items` (as `copy_drawing_items` gave them), `at` or `offset` (sheet mm; neither: in place), `from` (the drawing copied from, the copy's `drawing`; left out: this drawing), `other_design` (true: copied from another design; default false) | `drawing`, `sheet`, `views` (the new ids, the linked views' among them), `annotations` (the new ids); undo step `Paste 3 items into Drawing1` |

```json
{"query": "copy_drawing_items", "drawing": "D1", "sheet": 0, "views": [1, 2], "annotations": [7]}
{"cmd": "paste_drawing_items", "drawing": "D1", "sheet": 1, "items": {"notes": [{"id": 7, "text": "NOTE", "at": [60, 60]}], "anchor": [60, 60]}, "at": [200, 150]}
{"cmd": "paste_drawing_items", "drawing": "D2", "sheet": 0, "from": "D1", "items": {"notes": [{"id": 7, "text": "NOTE", "at": [60, 60]}], "anchor": [60, 60]}, "at": [200, 150]}
{"cmd": "paste_drawing_items", "drawing": "D1", "sheet": 0, "from": "D1", "other_design": true, "items": {"notes": [{"id": 7, "text": "NOTE", "at": [60, 60]}], "anchor": [60, 60]}}
```

**What is copied.** `copy_drawing_items` gives the selected items as the
design file keeps them: whole views (with their annotations, the lines,
arcs, texts and hatches drawn in them and their local sections), linked
views ([Linked drawing views](#linked-drawing-views)) under `linked`,
annotations and drawn items of views not copied (`view_items`, each with
its view's id), text notes (`notes`) and what is drawn on the sheet
(`sketch`), with `anchor`, the middle of their places (views' places,
tables' corners, notes' and drawn items' points). An id the sheet does not
have, or nothing at all, is refused.

**Pasting.** `paste_drawing_items` adds the copies with fresh ids, moved
by `offset` or by `at` less `anchor`; annotations on a view and what is
drawn in it keep their place on their view, tables and what is on the
sheet move. What refers to an item copied with it follows the copy: a
projected, section or detail view's parent, a pick's center pattern or
centerline, a local section's lines. Model references stay, so the copies
follow the design as the originals do. A copied section's or detail's
letter becomes the drawing's next free one, and a copied datum label's
letter the design's next free datum letter, the frames copied with it
referring to the new one. A linked view pastes as a view does: a fresh id
of the drawing's views, moved with the group, the same source design,
drawing, view and scale. Within one drawing, a view whose parent view, or
an annotation whose view, is neither copied with it nor on the sheet
pasted on is refused in words, the drawing unchanged. A cut sheet is
neither copied from nor pasted onto.

**Into another drawing of the same design** (`from` names a drawing other
than `drawing`, or one that is gone) the model references (bodies,
occurrences, edges, faces, linked components) still hold, but view ids
are the drawing's own: a projected, section or detail view pastes only
with its parent view copied with it, and annotations and lines of a view
(`view_items`) only with their view, else the paste is refused in words
("copy them together to paste it into another drawing") even where the
target has a view of the same id; the copies take the target's fresh view
and annotation ids, section and detail letters and datum letters as
within one drawing.

**From another design** (`other_design`) only what does not refer to the
model is pasted: text notes and lines, arcs, texts and hatches drawn on
the sheet with no point on a view's geometry. Views, linked views,
`view_items` or a drawn item that refers to the model refuse the whole
paste in words, the drawing unchanged.

In the drawing editor: app/COMMANDS.md, "Duplicate Sheet, box selection,
Copy and Paste on drawing sheets" and "Selecting, deleting, copying and
pasting sheet items".

Code: `core/model/src/drawing/sheet_copy.rs` (`DrawingSheet::items`,
`Drawing::paste_items`, `Drawing::paste_items_from`, `PasteSource`,
`SheetItems::linked`), `core/model-api/src/drawings.rs`
(`PasteItemsCommand`, `DrawingCommand::PasteItems`, `copy_items_json`).
Tests: `core/model-tests/drawing/src/duplicate_sheet_tests.rs` (copies
pasted at a point and moved, on the same and another sheet; refusals in
words; a cut sheet), `core/model-tests/drawing/src/paste_elsewhere_3893_tests.rs`
(views with their parent, their datum label, a note and a line pasted
into another drawing with its ids in one undo step; a projected view
without its parent and a datum label without its view refused although
the other drawing has a view 1; from another design notes and lines
pasted, a view refused).

## The drawing book

A design keeps a **drawing book**: a print set of drawings that already
exist, of the design itself and of the designs it links (its linked
components' files; library parts are not offered), in the book's order,
with a title and an optional cover page. It keeps references, never
copies: each drawing by `source`, the linked design's file as its link
saves it (relative to the design's folder; left out or null for the
design's own drawing), and `drawing`, its id there (`D3`), with `name`,
its name when it was chosen. Cut sheets are not offered. It is saved with
the design (`drawing_book`, when anything of it is set).

| Command | Fields | Result |
| --- | --- | --- |
| `set_drawing_book` | `title` (on the cover page), `cover` (false: a cover page with the title before the first sheet), `drawings` (`[{source, drawing, name}]`, all of them in the book's order); each field given replaces the book's | `changed`, `drawings` (the count); undo step `Edit Drawing Book` |

```json
{"cmd": "set_drawing_book", "title": "Project", "cover": true,
 "drawings": [{"source": "b.mitcad", "drawing": "D1", "name": "Drawing1"},
              {"source": "a.mitcad", "drawing": "D1", "name": "Drawing1"},
              {"drawing": "D1"}]}
```

A design's own drawing without `name` takes its name. The undo step
recomputes nothing; a book as it was is no step. A drawing listed twice,
or a `source` that is empty, is refused. The drawings are not looked up by
the command (a linked file may be unreadable for the moment); the
`drawing_book` query checks them.

`{"query": "drawing_book", "base": "<the design file's folder>"}` (`base`
left out: the folder the design was read from):

| Field | Meaning |
|---|---|
| `title`, `cover` | as kept |
| `drawings` | the book's drawings in its order: `source`, `design` (the file's name; empty for the design itself), `drawing`, `name` (its current name, or as kept when it is gone), `sheets` (its current count; 0 when it is gone), `source_index` (its source in `sources`; null when its design is not linked any more), `problem` when it cannot be printed |
| `problems` | the drawings' problems: `Drawing1 is no longer in b.mitcad`, `Drawing1 of b.mitcad: b.mitcad is no longer linked in this design`, `Drawing1 of a.mitcad: cannot read a.mitcad: …`, `Assembly is no longer in this design` |
| `sources` | what can go into the book: the design itself first (`source` null), then each linked design once, in the order of the components that link it (several components or placements linked to one file are one source): `source` (the first link's path), `design`, `file` (the file it is followed to), `components` (the linked components' names), `drawings` (`drawing`, `name`, `component_name`, `sheets`), `problem` when the file is not followed (outside the project) or cannot be read |

A linked design's drawings are read from its file as it is (read only),
so a drawing added, renamed or deleted there and saved shows in the next
answer.

`{"query": "drawing_book_sheets", "folder": "<folder>", "base": "…",
"title": "<the design's name>"}` writes every sheet of the book's drawings
as an SVG file into `folder` (made when missing), in the book's order and
each drawing's sheets in theirs, drawn as `export_drawing` draws them: the
design's own drawings on a copy of the design (`title`: their title where
they have none of their own), a linked design's on the design read from
its file and evaluated on a kernel of its own (its file's name as that
title). No design changes. Result: `title`, `cover`, `drawings` (as the
`drawing_book` query's, `sheets` the sheets written) and `files` (`file`,
`source`, `design`, `drawing`, `name`, `sheet` from 1). Refused while the
book is empty ("the drawing book has no drawing; choose its drawings
first") or names a drawing that cannot be printed ("the drawing book
cannot be printed: Drawing1 is no longer in b.mitcad").

Both queries read other designs' files (API class file IO); the command
is the model's own. The application's File › Drawing Book…
(`app/COMMANDS.md`, "Drawing book") shows the first query, sets the book
and prints the second's sheets with an optional cover page first.

Code: `core/model/src/document/drawing_book.rs` (`DrawingBook`,
`Document::set_drawing_book`, `drawing_book_sources`,
`drawing_book_entries`), `core/model-api/src/drawing_book.rs`,
`core/model/src/file/v2.rs` (`drawing_book`). Tests: `core.model`
(`core/model-tests/drawing/src/drawing_book_tests.rs`): the design and
each linked design once as sources, a linked design placed twice offered
once; same-named drawings of two designs chosen apart; the book an undo
step and read back from the design file; the sheets in the book's order,
the unchosen drawing left out, a sheet saved to a source in the next
print, the source files unchanged; a drawing deleted from its design and
an unreadable file named before printing and refused by the sheets.

## Shop drawings

A drawing for the workshop of the wooden parts: a sheet per part with its
joints.

| Command | Fields | Result |
| --- | --- | --- |
| `add_shop_drawings` | `bodies` (body uids; left out: every BUILD panel's bodies, every body a `wood_joint` joins and every body whose material is a wood or a wood-based panel (a Casework's panels too), in that order, each once), `name` (the drawing's; `add_drawing`'s next free `Drawing<n>`) | `drawing`, `name`, `sheets` `[{sheet, body, name, views, notes}]`; undo step `Shop Drawings <name>` |

```json
{"cmd": "add_shop_drawings"}
{"cmd": "add_shop_drawings", "bodies": ["F2.b0", "F5.b0"], "name": "Bookshelf"}
```

The drawing (of the root, its automatic dimensions on) has a sheet per
part, named after it (a BUILD panel's component's name, else the body's):

- a base view looking at the part's largest face: towards the eye along
  its thinnest extent in its own coordinates, its longest side across the
  sheet (both turned by where its component is placed);
- the projected views right of it and above it, which show the dados,
  grooves, tongues and fingers on its edges;
- text notes at the sheet's lower left (3.5 mm, 6 mm apart): its name;
  a BUILD panel's size as cut, material, grain, edge banding with the
  size before banding, and joinery (the cut list's row, [Panels in the
  cut list and wood grain](build.md#panels-in-the-cut-list-and-wood-grain));
  any other part's size (its box, largest first); and `Joints:` each Wood
  Joint it is in, `<kind> into <other part>` for the part with the end
  face, `<kind> for <other part>` for the other.

Refused in words, nothing made: no part ("the design has no panels or
parts joined by wood joints to draw"), a body that is not there ("a body
given is not in the design").

Code: `core/model-api/src/casework/shop.rs`; MCP schema
`core/mcp/src/schemas/casework.rs`. Tests: `shop.rs`'s unit tests,
`core/model-tests/parts/src/casework_tests.rs`
(`shop_drawings_have_a_sheet_per_wooden_part`).

**Panels nested on sheets.** The cut list's `sheets` rows have `nested`:
where the row's panels lie on the design's nests ([Nest
Parts](manufacturing.md)), `[{nest, name, sheet,
key}]` for each copy of a body of its components, `[]` when none is
nested. Tests: `cli.build_panel_nest`
(`tools/cli/tests/build_panel_nest.json`: a sheet on a joist nested on a
2440 x 1220 stock, `[]` before it, on the geometry kernel).

## Views

A view is a definition on a sheet: its type, its place, scale, style,
label and, for a base view, its subject and direction. Its lines are
projected from the model whenever the sheet is drawn
([How views are projected](#how-views-are-projected)).

**Place.** Each view has a `place`: where its anchor lies on the sheet,
the component's origin as the view sees it (a detail's centre), so views
that share an axis share a coordinate of their places at the same scale.
Points on a sheet are millimetres of paper from its lower left corner.

**The view types** (`add_drawing_view`'s `type`, with `drawing`, `sheet`
(0) and the fields of its type):

| `type` | Fields when added | What it shows |
|---|---|---|
| `base` | `direction` (`front` (default, from -Y), `back`, `top` (+Z), `bottom`, `left`, `right` (+X), `iso` (front, right, above), `iso_top_left`, `iso_bottom_right`, `iso_bottom_left`; `{"toward_eye", "x_axis"}`; or `{"toward_eye", "up"}`: the application's camera), `subject`, `frame`, `camera`, `explode`, `at` (where its box's middle goes; the sheet's middle, moved right clear of the other views; a view placed for itself is moved on while it overlaps another, then the other way, never out of the sheet's area for views, and stays where it would go, overlapping, when there is no room), `scale` (`"fit"` or left out: the largest ISO 5455 scale at which it takes two fifths of the sheet at most each way) | the subject from that direction ([Base views](#base-views)) |
| `projected` | `parent`, `side` (`right`, `left`, `above`, `below`, or a corner `above_right`, …; from `at` when left out), `at` (where its box's middle goes; beside its parent, moved away from it clear of the other views, never back past it: with no room that way it stays beside its parent, overlapping), `inherit_breaks` | an orthographic view seen from that side of its parent (third angle) or from the opposite one (first angle); at a corner, the view from that corner (an isometric view of a standard one) ([Projected views](#projected-views)) |
| `auxiliary` | `parent`, `edge`, `at`, `flip`, `letter` | the parent looked at square to a straight edge picked on it, along the parent's plane ([Auxiliary views](#auxiliary-views)) |
| `section` | `parent`, `line` (two sheet points on the parent), `flip` (look the other way), `bounded` (false: the whole plane; true: limited to the line), `depth` (a section view's, model millimetres: only what lies within it behind the cut is shown; everything when left out, [Section Depth](#section-depth)), `section_type` (`view`: what lies in the plane and behind it; `cross_section`: only what lies in the plane), `placement` (`removed`; `revolved`: a cross-section turned onto its line on the parent, its `at` not used), `letter` (the next free: A, B, … without I, O, Q), `hatch` (true), `at` (where its box's middle goes; beside its parent on the side it is seen from in third angle, on the other side in first angle, clear of the other views, moved away from its parent only) | the parent's subject cut by the plane through the line and the parent's direction; what lies on the normal's side (left of the line as drawn, `flip`: right) goes and the view looks at the cut along -normal; the line, its arrows and letters are drawn on the parent ([Section views](#section-views)) |
| `detail` | `parent`, `center` (a sheet point on the parent), `radius` (sheet millimetres on the parent, 10), `letter`, `at` (where its centre goes; right of its parent, clear of the other views, moved away from its parent only) | what the parent shows inside the circle, projected in the detail's own style as its parent looks (a detail of a section cut by the section's plane), at twice the parent's scale unless given; the circle and its letter are drawn on the parent ([Detail views](#detail-views)) |

Views of types other than `base` show their parent's subject.

**What every view takes.**

- `scale`: `"1:2"`, `"2:1"`, a number (paper per model length), or an
  architectural scale `a" = b'` (`3/4" = 1'`, `1 1/2" = 1'-0"`, `1" = 10'`:
  `a` inches on the sheet for `b` feet of the model), whose notation the
  view keeps (`scale_notation` in the file) and writes in its
  `scale_text`, a detail's label and the title block until another scale
  is given ([architectural scales](drawing-annotations.md)).
  A projected and a section view take their parent's when left out;
  `"fit"` is a base view's only
  ([The scale that fits the sheet](#the-scale-that-fits-the-sheet)).
  `"sheet"` is the sheet's, which the view
  then follows ([Views at the sheet's scale](#views-at-the-sheets-scale)).
- `style`: `{"hidden_lines", "tangent_edges", "shaded", "polygonal",
  "edges"}`. A view other than a base view takes its parent's when left
  out, except an isometric view's Hidden Edges, which start off
  ([Lines of a view](#lines-of-a-view)); a section view shows no hidden
  edges. `shaded` fills the faces under the lines from the kernel's
  triangles, each body in its display colour (a face with an appearance
  of its own in that one's, a body without an appearance in the neutral
  body colour), lit smoothly across curved faces; `edges` (true unless
  given) false leaves a shaded view's lines out
  ([Shaded drawing views](#shaded-drawing-views)). `polygonal` projects a
  triangulation, as every view of bodies with free-form faces or many
  B-spline edges is projected anyway (`export_drawing`'s `exact`,
  [Exporting drawings](#exporting-drawings)).
- `label`: written under the view; a section's `SECTION A-A`, a detail's
  `DETAIL B (2:1)` and an auxiliary view's `VIEW A` when left out.
- `show_zone` (Show Zone in Label, `edit_drawing_view` only) of a section or
  a detail view: its label also names a sheet and a zone ([A sheet's
  zones](#a-sheets-zones)).
- `thread_symbols` (Thread Symbols): its threads drawn by the drawing
  convention (on) or as their edges show them (off). Left out on
  `add_drawing_view`, a view starts with it off when it is isometric (a
  base view along an isometric direction, a view projected at a corner, a
  detail of one) or shaded (its own style or its parent's), on otherwise;
  this is worked out once, when the view is added, and a later style,
  orientation or parent edit leaves it as it is. `edit_drawing_view`
  sets the view's own, its parent, children and other views keeping
  theirs; refused for a linked view and a cut sheet's part as their other
  view fields are. A design file without the field reads every view with
  it on ([Thread Symbols](drawing-annotations.md)).
- `center_marks`, `retrieved_dimensions`, `model_annotations`: the
  annotations the view works out from the model
  ([Annotations on drawing views](drawing-annotations.md#annotations-on-drawing-views),
  [The model's items in drawing views](#the-models-items-in-drawing-views)).

**Editing a view.** `edit_drawing_view` takes `place` (the anchor's new
place) or `move` (`[dx, dy]`, a drag), `scale` (`"parent"`: the parent's
again; a base view, which has no parent, takes the one that fits the
sheet, as `"fit"` does; `"sheet"`: the sheet's), `style`, `label` (`""`: the default), a base
view's `direction`, `subject`, `frame`, `camera` and `explode`, a
projected view's `side`, a section's `letter`, `hatch` and `flip`, a
detail's `center` and `radius` (on the sheet) and `letter`, `breaks`
(all of them, `[]` none), `add_break` and `edit_break`, `inherit_breaks`,
`rotation`, `aligned`, `hidden`, `thread_symbols`, a section's or a
detail's `show_zone`, a Flat Pattern view's
`flipped` and `bend_notes`, and `warn_out_of_date`. A view that moves
takes the views that come from it on its sheet along. Undo step `Move view
3 of Drawing1` (a move alone) or `Edit view 3 of Drawing1`.

**Kept in line.** A projected or section view is kept in line with its
parent (`aligned`, true): one beside its parent keeps its parent's y, one
above or below its x (a section the axis its view shares with the
parent's; a view of a detail lines up with the detail's centre);
`"aligned": false` lets it go. A projected view turned on its own
(its own `rotation`) is not kept in line. An auxiliary view is kept in
line along its projection line ([Auxiliary views](#auxiliary-views)).

**Refused**: a parent that is not an earlier view of the sheet (a view may
leave its parent's sheet later: [Views moved to another
sheet](#views-moved-to-another-sheet)), a
subject on a view other than a base view (a laid out section without a
parent keeps its sheet's bodies as its own), a section line of no
length, a detail circle of no size, overlapping breaks, a field the
view's type does not have, `"fit"` for a view other than a base view, an
unknown unit, and a view on a drawing of a linked component (the drawing
commands' own refusals: [Drawings in the design](#drawings-in-the-design)).
Turning a view that has sections or details drawn on
it or on a view from it (a base view's `direction`, a projected view's
`side`, a section's `flip`, the sheet's `projection`) is allowed: they
follow it ([Views turned on the sheet](#views-turned-on-the-sheet)).

`delete_drawing_view` deletes the view and the views that come from it, on
whichever sheets they are (`deleted`: their ids; undo step `Delete view 3 of Drawing1`).

### Base views

A base view's `subject`:

- `{"type": "design"}` (default): every body of the drawing's component
  and its occurrences that the 3D view shows when the view is placed,
  recorded as the view's bodies (below);
- `{"type": "occurrence", "occurrence": "O2/O5"}`: every body of that
  occurrence (a path from the drawing's component) and of its
  occurrences;
- `{"type": "bodies", "bodies": [{"body": "F2.b0", "occurrence": "O2"}]}`:
  each where the occurrence places it, or wherever the design places it
  when `occurrence` is left out;
- `{"type": "flat_pattern", "body": "F3.b0", "occurrence": "O2",
  "bend_notes": false, "flipped": false}`: a sheet-metal body's Flat
  Pattern, its developed blank with its bend lines
  ([Flat Pattern views](#flat-pattern-views));
- `{"type": "display_state", "name": "Review"}`: the bodies
  of the drawing's component that the Display State shows, worked out
  each time the view is drawn without applying the state; it follows the
  state when the state is saved again or renamed, and a state that is
  deleted leaves the view drawing what the 3D view shows, with a warning
  ([Display States in renders and
  exports](app-and-agents.md#display-states-in-renders-and-exports)).

**A drawing keeps what was put into it.** Visibility in the 3D view
decides nothing a view draws: a view placed with the whole component
(`design`, the default) records the bodies shown at that moment, each
with its occurrence (none for the component's own bodies), so hiding or
showing in the 3D view later does not change it and a component added
later does not appear in it; more comes in only by editing the view
(`edit_drawing_view` with `subject`: the application's Shows list).
`edit_drawing_view` with `"subject": {"type": "design"}` records what
the 3D view shows then (the application's Update from Model; undo step
`Update view 1 of Drawing1` when nothing else changes), without what was
taken out of the view on purpose ([Out-of-date views](#out-of-date-views)).
With nothing of the component shown, placing or updating such a view is
refused (`nothing of the design is shown in the 3D view: show what the
view is to draw, or choose its bodies`; a component's name in place of
"the design"), and when what is shown is all taken out on purpose an
update is refused (`view 1 leaves out everything the 3D view shows: check
what it is to show in its Shows`); the view keeps its subject. Its
projected, section and detail views follow, as they show their parent's
subject.

A recorded body or occurrence deleted from the design leaves the view
drawing the rest with a warning naming it (`warnings` of the view, `the
occurrence O3 is gone`, `the body F9.b0 is gone`, and the sheet's `view
1: …`); only a view with nothing of its subject left is not drawn
(`error`). The title block's material and mass are those of the bodies
the drawing's views show (its component's shown bodies while it has no
view). File › Export Drawing's layout records its bodies where the 3D
view shows them (wherever the design places them when nowhere).

Every base view (and a laid out section without a parent) is written to
the design file with its `subject`; a view placed with the whole
component is written as `{"type": "bodies", "bodies": [{"body",
"occurrence"}, …]}`, which other MitCad versions read as chosen bodies. A
design file whose base views have no `subject` (the whole component, as
the 3D view showed it) has each of them pinned to the bodies shown by
the first recompute after it is read, with the whole component's scope:
no undo step and no change to save (a save writes the list), and the
`recompute` command's answer has one `info` notice per drawing pinned
(`Drawing1 now keeps what its views showed when the design was opened (2
bodies): hiding, showing or adding components no longer changes them`;
`Document::take_drawing_notes`).

**`explode`**: a base view's explode view by name; it shows its subject
at the explode's places, every step done, with thin phantom trail lines;
`""` (and left out) shows it assembled. Its projected, section and detail
views show their base view's explode (giving one of them `explode` is
refused); the explode view must be of the drawing's component
([Exploded views](assemblies.md)). `explode_step` shows one step of it
alone ([One step of an explode view](#one-step-of-an-explode-view)).

### Orient In: a base view's frame

`add_drawing_view` and `edit_drawing_view` take `frame`: `"component"`
or `"assembly"`, a base view's only (another view's is its base view's:
`only a base view is oriented in a frame of its own; …`).

- `component`: the view shows its occurrence (`subject`
  `{"type": "occurrence"}`, a component or a subassembly) in the
  occurrence's own origin and axes, its children where it places them.
  The view, its projected, section and detail views, its local sections,
  its annotations' picks (the original occurrence and topology ids), the
  model's items it brings in, its hidden edges, shading and explode
  trails keep their place on the sheet when the occurrence is moved,
  turned or joined elsewhere in the assembly.
- `assembly`: the drawing's component's origin and axes: the view
  follows the occurrence as it moves.

A Flat Pattern view of a body in an occurrence (`subject`
`{"type": "flat_pattern"}` with its `occurrence`) takes both too:
`component` is the body's own component, however the occurrence is placed
([Flat Pattern views](#flat-pattern-views)).

Left out on `add_drawing_view`: `component` for a single occurrence and
for a Flat Pattern given with its `occurrence`, `assembly` for the whole
design, chosen bodies and any other Flat Pattern. `component` with
another subject is refused: "a view is oriented in its component only
when it shows one occurrence: choose the occurrence to show, or orient it
in the assembly". `edit_drawing_view` that changes `subject` away from a
single occurrence sets the frame back to `assembly`. A view without the
field in the design file opens as `assembly` and can be switched; the
file keeps the field only when it is `component`. Switching the frame of
a base view maps its section views' planes and its detail views' circle
centres with it, so that they still cut and enlarge the same place of
the model.

A base view's `direction` (a standard view or `{"toward_eye", "x_axis"}`
or `{"toward_eye", "up"}`) is read in its frame: `right` of a view in
`component` is the occurrence's own right side, however it is turned.

`camera` (`{"toward_eye": [x, y, z], "up": [x, y, z]}`, the design's
coordinates, as the 3D view's camera has them) is Current View: the
direction the camera looks, turned into the view's frame. Not with
`direction`; a base view's only.

The `drawing` query gives each view's effective `frame` (`"component"`
or `"assembly"`; a projected, section or detail view its base view's).

```json
{"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "subject": {"type": "occurrence", "occurrence": "O2"}, "direction": "right"}
{"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "frame": "assembly"}
{"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "camera": {"toward_eye": [1, -1, 1], "up": [0, 0, 1]}}
```

Code: `core/model/src/drawing/def.rs` (`ViewFrame`, `DrawingSheet::frame`),
`core/model-api/src/drawings.rs` (`frame_back`, `camera_direction`,
`evaluate_views`, `box_fitting_scale`). Tests:
`core/model-tests/drawing-views/src/model_follow_tests.rs`
(`a_moved_occurrence_takes_the_drawings_views_dimensions_and_balloons_along`:
the turned, moved and re-placed occurrence),
`core/model-tests/drawing-views/src/view_frame_tests.rs`.

### Projected views

A projected view is seen from its `side` of its parent: from that side in
third angle, from the opposite one in first angle; at a corner
(`above_right`, …) the view from that corner. Beside its parent it keeps
the parent's y, above or below its x (`aligned`). Along the sheet axis
both keep, it shares with its parent the coordinate of its plane: both
measure it from the component's origin, in first and third angle alike.
A projected view in line with its parent beside, above or below it
(aligned, not turned on its own, not from a corner) can take its
parent's breaks across that axis ([Breaks](#breaks)).

### Auxiliary views

An auxiliary view looks at its parent square to a straight edge picked on
it, along the parent's plane, so that a face the parent sees edge on
along that edge shows its true shape and size. One edge on a 2D view
fixes the direction: the parent's line of sight is the second one.

- `add_drawing_view` with `"type": "auxiliary"`, `parent` (a base,
  projected, section, detail or auxiliary view) and `edge`: a model edge
  as `drawing_pick` answers it (`{"body", "edge"}`, with `occurrence`), or
  a sheet point `[x, y]` where the parent's straight edge nearest it is
  found (`want: line`). It must be a whole straight edge the parent draws
  as a line of some length: an edge seen as a point, a curved edge, a
  point of an edge or a face is refused with "an auxiliary view is taken
  square to a straight edge of its parent: what was picked is no straight
  line there". `edge` on another type is refused. A parent that is a Flat
  Pattern view, or a detail of one, is refused with the drawing's own
  refusal, "a Flat Pattern view has no projected, auxiliary or section
  views", before the `edge` is looked for on the parent (the ViewType
  Auxiliary arm of `add_view_command`, `core/model-api/src/drawings.rs`).
- `at`: where its middle goes, which also says the side of the edge it
  looks from: it stands on that side and looks from it in third angle,
  from the other side in first angle (as a projected view). Left out, it
  stands away from the middle of what the parent shows, beside it along
  its projection line. `flip` looks from the other side; `letter`, else
  the drawing's next free letter (one sequence with sections and
  details); `scale`, else its parent's; `style`, `label` and the other
  options as for any view.
- The file keeps `{"type": "auxiliary", "parent", "origin", "toward_eye",
  "letter"}`: `toward_eye` the direction to its eye in the model's
  coordinates (a unit vector square to its parent's eye, kept like a
  section's `normal`, so the view follows the model and a turn of its
  parent), `origin` the picked edge's middle, where its viewing arrow
  points.
- Its axes (`auxiliary_axes`): the eye `toward_eye`, laid out on the sheet
  along its projection line as a projected view beside its parent is (a
  view to the parent's right gets a projected view's axes). It is kept in
  line with its parent along that line (`aligned`): a `place` or `move`
  slides it along the line, its parent's moves take it along, and a turn
  of its parent turns the line and the view about the parent. Its own
  `rotation` frees it from the line; `aligned: false` too. A parent
  turned to another direction carries its `toward_eye` and `origin` with
  it.
- The `drawing` query lists it with `type` `auxiliary`, `letter`,
  `toward_eye`, `origin`, `label` (`VIEW A` unless its own), and
  `aligned`: `"x"` or `"y"` when its line runs along a sheet axis, else
  the line's direction on the sheet `[dx, dy]` from the parent towards
  the view; null when it is not kept in line. Its viewing arrow on the
  parent: one `letter_boxes` box and `letter_at`, and `cut_line`
  `{"kind": "view_arrow", "corners": [], "ends": [tip], "outward": [way
  out]}`. `letter_move` / `letter_reset` with end 0 move its letter;
  `arrow_move` / `arrow_reset` with end 0 move its arrow along its line of
  sight (end 1 is refused: it has one of each). The sheet draws the arrow
  (thin, its tip `ARROW_REACH` off the edge) and its letter in the group
  class `view-arrow`, and in PDF, SVG, DXF and DWG.
- It takes local sections, annotations, centre marks, detail, section,
  projected and auxiliary views as other views do.

```json
{"cmd": "add_drawing_view", "drawing": "D1", "type": "auxiliary", "parent": 1,
 "edge": {"body": "F2.b0", "edge": "E{...}"}, "at": [150, 190]}
{"cmd": "add_drawing_view", "drawing": "D1", "type": "auxiliary", "parent": 1,
 "edge": [112, 158], "at": [160, 200]}
{"cmd": "edit_drawing_view", "drawing": "D1", "view": 2, "letter": "K", "flip": true}
```

Tests: `core/model-tests/drawing-views/src/auxiliary_view_5184_tests.rs`
(a block with a 30° chamfer: the auxiliary view on its edge in the front
view shows the face at its true width and length, a dimension measures
the slope's true length; a secondary auxiliary view shows a face oblique
to every standard view in its true shape; an edge seen as a point, a
circle and a point of an edge refused; the drag along the projection
line, the parent's move and turn; the letter sequence, its letter and
arrow moved; saved, reopened and exported to PDF, SVG and DXF; local
sections, projected and detail views on it, a Flat Pattern view refusing
it) and `a_flat_pattern_view_has_no_views_projected_or_cut_from_it`
(`flat_flip_views_4967_tests.rs`: projected, section and auxiliary views
of a Flat Pattern view and of its detail, each with that refusal, and
nothing added).

### Linked drawing views

A sheet can show a view of a linked design's own drawing: the view, its
dimensions and annotations stay defined in the linked design (its
geometry, its picks, its coordinates), drawn from its file as it is, and
placed on this sheet with a place and a scale of their own. What is saved
to the linked design shows on the next draw, print and export; no command
here changes the linked design.

`add_linked_drawing_view` (file IO: reads the linked design's file):

- `drawing`, `sheet` (default 0): this design's drawing and sheet.
- `source`: the linked design, by its link's path as the
  `linked_drawing_views` query lists it (or its file's path).
- `source_drawing` (`"D2"`), `source_view` (its id there).
- `at`: where the view's middle goes; in the sheet's middle, clear of its
  views, when left out.
- `scale`: `"1:2"`, `"2:1"`, an architectural scale (`"5/8\" = 1'"`,
  whose notation it keeps) or a number; its own drawing's when left out
  or `"parent"`.
- `base`: this design's folder, when it was not read from a file.

Refused when the design is not linked here ("… is not a design linked in
this design: insert it as a linked component first"), on a cut sheet, or
when its drawing or view is not there. One undo step. Result: `drawing`,
`sheet`, `view` (its id among the sheet's views).

The sheet keeps it under `linked` (`{id, component, source, drawing,
view, place, scale, scale_notation, name, hidden}`; `scale_notation` only
for an architectural scale): found by the linked component first (so a
relinked or renamed file is followed), else by the link's path; then by
the drawing's id and the view's id in that design, so that equal names,
renamed drawings and repeated placements of the same view (each with its
own id here) stay apart.

A copy of a component brings the linked views of its drawings, and each
shows the design it showed. Within the design (Paste New) it stays with
the linked component it names. In another design (Insert Component as a
copy, where the linked components come as plain copies) it has no
`component` and is found by `source` alone, that design's file relative to
the design's folder, whether or not it is linked there; a file outside the
project is not followed. In a component saved as a design (Save Component
as Design), whose linked components stay linked, it names the linked
component there. Save As to another folder keeps `source` at the same file.

`edit_drawing_view` of a linked view takes `place`, `move`, `scale`
(`"parent"`: its own drawing's) and `hidden`; any other field is refused
("view N is a view of a linked design's drawing: it is moved, scaled,
hidden or deleted here, and edited in its own drawing").
`delete_drawing_view` deletes it alone. Neither touches the linked
design.

The `drawing` query lists it among its sheet's views with `type`
`"linked"`, `component`, `source`, `file` (the file it is followed to),
`source_drawing`, `source_view`, `label`, `place`, `own_scale`,
`hidden`, and on the drawn sheet `scale`, `scale_text` (its architectural
notation when it has one; at its own drawing's scale that view's
notation, if any), `source_name` (its drawing's name), `source_kind`,
`source_model_space` (true when that view is a model space view, with
its `source_model_space_number`),
`source_label`, `source_sheet` (the sheet of its drawing that holds it),
`box` and `group` (`L<id>`: the id of every group it draws on the sheet),
its design's `warnings` about it. One that cannot be drawn (its design is
not linked any more or its file is not there, its drawing or view is
gone, it cannot be worked out) keeps its place with `error`, `broken` and
a box there to pick and delete it; the sheet's `warnings` say why. The
`drawings` query lists it in its sheet's `contents` as `type`
`"linked"`. With `cached` it is drawn from the projection cache only
(kept by the file's text, the drawing, the view and the scale).

A linked view whose view in its design is shaded with `edges` false
shows its faces alone on the sheet, in the PDF, the SVG and the print, as
there; DXF and DWG write its strokes as for a view of the design's own
bodies ([Shaded drawing views](#shaded-drawing-views)).

`linked_drawing_views` (file IO) lists the linked designs (`base` as
above), each once, read from their files as they are:
`{sources: [{source, design, file, components, problem?, drawings:
[{drawing, name, component_name, sheets, views: [{view, type, sheet,
sheet_name, label, model_space?, model_space_number?}]}]}]}`
(`model_space` true for a model space view, with its number). With `file`, this design's own file, the
designs of its project that link it follow with `containing: true`, and
`add_linked_drawing_view` takes such a source with `containing: true`
([Drawing Only designs](core.md#drawing-only-designs)): the
view is read from that design's file by its path, with no link to it.

```json
{"query": "linked_drawing_views"}
{"cmd": "add_linked_drawing_view", "drawing": "D1", "source": "brace.mitcad", "source_drawing": "D1", "source_view": 2, "at": [150, 120], "scale": "1:2"}
{"cmd": "edit_drawing_view", "drawing": "D1", "view": 4, "move": [20, 0]}
```

Code: `core/model/src/drawing/def.rs` (`LinkedView`),
`core/model/src/document/drawing_book.rs` (`linked_design_file`,
`SourceView`), `core/model-drawing/src/lib.rs` (`LinkedDrawn`, the
cache), `core/model-api/src/drawing_linked.rs`. Tests:
`core/model-tests/drawing/src/linked_view_tests.rs`.

### Breaks

A break: `{"direction": "horizontal" | "vertical", "from": [x, y], "to":
[x, y], "gap": 6}`, two sheet points whose coordinates along the view's x
(horizontal) or y (vertical) bound the band taken out; the two sides
close up to `gap` millimetres of paper with a break line at each. A break
is its own view's: the views in line with it keep their length.
`edit_drawing_view` takes `breaks` (all of them, `[]` none) and
`add_break`; overlapping breaks are refused.

A break added (`add_break` or `breaks`) without a `gap` whose two sides
are those of a band of its parent's (within 1e-6 mm) takes that band's
gap, so the two views keep the same length.

**A break's sides by number.** `edit_drawing_view` takes `edit_break`:
`{"index": n, "from": mm, "to": mm, "gap": mm}`, the view's own break at
that index (in `breaks`) with what is given changed: `from` and `to` in
view millimetres along its direction (the model's millimetres from the
component's origin as the view sees it, the same numbers in views in
line with each other), `gap` paper millimetres. Refused: an index it does
not have (*the view has no such break*), `from` not before `to` (*a
break's start lies before its end*), a negative gap, and, by the
drawing's check, a band that overlaps another (*its breaks overlap*).

**Inherit Break.** A projected view in line with its parent beside,
above or below it ([Projected views](#projected-views)) can take its
parent's breaks across the axis both share (`DrawingView::inherit_breaks`,
saved only where it is on): the view is drawn with its own breaks along
the other axis and, across the shared one, the parent's breaks as the
parent is drawn (its own and what it inherits), with their gaps
(`DrawingSheet::breaks`). They are derived, not copied: adding, editing
or removing the parent's breaks changes the view's. `view_map` closes
these bands, so the sheet, the print and every export (PDF, SVG, DXF,
DWG) draw the same view. In line, its anchor goes where the parent draws
the anchor's coordinate (`aligned_place`), so that both close the same
bands from the same place.

- `add_drawing_view` takes `inherit_breaks` (on when left out for a view
  that can take them; `true` for another view is refused: *only a
  projected view in line with its parent beside, above or below it takes
  its parent's breaks*). The setting is made before the view is placed,
  so it is placed as short as its parent.
- `edit_drawing_view` takes `inherit_breaks`: `true` drops the view's own
  breaks across the shared axis (the parent's take their place); `false`
  keeps the parent's bands it took as its own, so that the view looks as
  it did until they are edited or removed. An `add_break` or `breaks`
  across the shared axis of a view that inherits turns it off the same
  way (the parent's bands it took kept as its own, unless `breaks` gives
  them all again), so that the Break tool works on it as on any view;
  asked together with `inherit_breaks: true`, it is refused (*a view with
  Inherit Break on takes its breaks across this direction from its
  parent, not breaks of its own*). A view without the field in the design
  file has it off and keeps its full length. It does nothing while the
  view is out of line (`aligned: false`, turned on its own); its own
  breaks then are all it has.
- The `drawing` query's views give `can_inherit_breaks`, `inherit_breaks`
  and `inherited_breaks` (the parent's bands it draws, in its
  coordinates); `breaks` is its own.

The view panel (`DrawingWorkspace::fillViewPanel`): *Inherit Break* for a
view that can take them, and each own break's *Break Start (mm)* and
*Break End (mm)* (*Break N Start (mm)* with several), which run
`edit_break`.

Where a Break's clicks snap (a parent's band sides, the view's points,
the grid): [Where a Break's clicks snap](#where-a-breaks-clicks-snap).

Code: `core/model/src/drawing/def.rs` (`DrawingView::inherit_breaks`,
`DrawingSheet::can_inherit_breaks`, `inherited_break_axis`, `breaks`,
`inherited_breaks`), `core/model-api/src/drawings.rs` (`view_map`,
`aligned_place`, `break_of`, `edit_break`, `inherit_breaks`),
`core/model-api/src/drawing_break_snap.rs`, `app/drawings/DrawingWorkspace.cpp`
(`addWanted`, `fillViewPanel`). Tests:
`core/model-tests/drawing-views/src/inherit_break_4712_tests.rs` (third
and first angle, above and beside: added, edited by number with another
gap and removed parent breaks followed, the other axis's not taken; saved
only where on and read back, a view without the field full length,
turned on and off; an own break across the shared axis turning
inheritance off with the taken bands kept (refused with Inherit Break on
in the same command), Inherit Break refused for a base view, a corner
view and taken away out of line; sides edited by number, overlap, order
and index refused, kept through save and reopen; a Break's click snapping
to the parent's band sides near this view's place and near the parent's
break line, the parent's gap taken, the grid last, no band sides without
`break` or for the other direction).

### Views turned on the sheet

`edit_drawing_view` takes `rotation`: how far the view is turned on the
sheet, degrees counter-clockwise (normalised to -180 to 180), about the
middle of its box, which stays where it is. Refused for a detail, which
turns with its parent (`a detail turns with its parent: turn its
parent`; a design file with a turned detail: `a detail turns with its
parent`). Its x axis turns the other way about its direction to the eye
(`DrawingSheet::axes`); a view from it takes its parent's axes as
turned, so a projected view looks from its side of the turned view, and
a projected view turned on its own is not kept in line with its parent.
An isometric view stays pictorial however it is turned. A model space view
turns by quarter turns only, about its frame's middle, with the 2D
drafting it shows and its frame
([the model space on a sheet](drafting.md#2d-drafting-the-model-space-on-a-sheet)).
The `drawing`
query gives each view's `rotation`; files its `rotation` (left out when
0). The view's group keeps its direction's id (`view-front`).

**Views that follow a turn.** Whenever a command changes the axes of
views (`rotation`, a base view's `direction`, a projected view's `side`,
a section's `flip`, the sheet's `projection`), what views keep in their
coordinates is carried over, parents first (`follow_turns`):

- a view turned in its own plane (its eye the same): its annotations
  turn with it (where a leader was clicked, a leader's or a circle's text
  from its point; a horizontal or vertical dimension keeps measuring
  along the same direction of the model: a quarter turn makes a
  horizontal one vertical or the other way, another angle keeps its
  `turn`, degrees, in the file), so do the lines, arcs and texts drawn in
  it, its breaks (by quarter turns only: `view 1 has breaks: it turns by
  quarter turns only while it has them (Remove Breaks first)`) and the
  circles of its details, which keep showing the same place of the
  model;
- a view that looks another way: a section drawn on it is turned with
  it, so that its line stays where it was drawn on it (its plane edge on
  to the view; it then cuts what the view shows there), a detail keeps
  its circle; annotations follow their picks and are broken where the
  view does not see them any more.

Setting a dimension's `along` drops its `turn` (along the view's x or y
as it is). Undo steps `Edit view 1 of Drawing1`, `Edit Sheet1 of
Drawing1`.

### Out-of-date views

A base view placed with the whole design or component keeps the bodies
the 3D view showed then ([Base views](#base-views)); components added
later are not in it until it is edited or updated (Update from Model).
Such a view also records what else the component held (the placements
the 3D view did not show) and what was taken out of it on purpose, so
that it can say when it is out of date. Nothing changes a view on its
own: it keeps what it records until an edit or an update.

**Its scope** (`scope` of a view in a design file and in the `drawing`
query): `{"type": "component", "hidden": [...], "excluded": [...],
"excluded_occurrences": [...], "warn": false}` for a view of the whole
component (`hidden`: the placements not shown then, each `{body,
occurrence}`; `excluded`: placements cleared in its Shows;
`excluded_occurrences`: occurrences cleared with all they place, bodies
added to them later included; `warn` left out when on), `{"type":
"chosen"}` for a view of chosen bodies, none for a view of an occurrence
or a Flat Pattern and for a view of a design file without it.

- `add_drawing_view` with the whole design (`subject` left out or
  `design`) records the component's scope; with a list of bodies,
  `chosen`. `add_drawing` with a `layout` of the bodies shown records the
  whole design's; with `bodies` or `per_body`, `chosen`. Views of a
  design file without `subject` are pinned when it opens with the whole
  component's scope.
- `edit_drawing_view` with `subject` `design` (Update from Model)
  records the component again as the 3D view shows it, without what was
  taken out on purpose: that stays out, and its warning setting stays.
  When that leaves nothing, it is refused: "view 1 leaves out everything
  the 3D view shows: check what it is to show in its Shows".
- `edit_drawing_view` with a list of bodies (its Shows): a whole
  component's view takes the placements cleared as taken out on purpose
  (an occurrence none of whose placements is left in the view, one of
  them cleared and the rest hidden, as the occurrence) and those checked
  as back in (one checked in an occurrence taken out whole brings back
  that one only). A view without a scope takes one then, its bodies
  reviewed: what is not in it is out on purpose (known, when the 3D view
  hides it), so nothing omitted is guessed. A view of chosen bodies stays
  one.
- `edit_drawing_view`'s `warn_out_of_date` (Warn When View Is Out of
  Date, a whole component's view only; others are refused: `only a base
  view placed with the whole design or component warns when it is out of
  date: update it from the model first`): `false` keeps the view off the
  sheet's marks, its panel's warning and its tab's summary; the query
  still reports it.

**The `drawing` query**: each view of recorded bodies (a base view, or a
section without a parent) on every sheet adds `scope` (`component`,
`chosen` or null), `warn_out_of_date`, `out_of_date` and

- `missing`: `[{body, occurrence}]`, the placements the 3D view shows
  that a whole component's view does not, that its component did not
  hold when it was placed or last updated and that were not taken out of
  it on purpose: what Update from Model would add. Each placement counts
  on its own (a component placed twice adds two). Empty bodies are not
  missing.
- `gone`: `[{body, occurrence, what}]`, its recorded bodies (`what`
  `body`) and the bodies whose occurrence was deleted (`what`
  `occurrence`); any view of recorded bodies, its `warnings` saying so.

`out_of_date` is true while either list has a row. A view from one that
is out of date (projected, section, detail) adds `out_of_date_from`: the
id of the view whose subject it shows; its own omissions are that view's
and are not counted again. Each sheet adds `out_of_date_views`: the ids
of its views out of date whose warning is on and that are not hidden, for
its tab. The `drawings` query's sheets add the same `out_of_date_views`,
and their `contents` rows the same fields as the views, worked out from
the definitions and the design's placements without drawing a sheet. A
view of an occurrence follows it and has none of these.

```json
{"id": 1, "type": "base", "scope": "component", "warn_out_of_date": true, "out_of_date": true,
 "missing": [{"body": "F2.b0", "occurrence": "O3"}], "gone": []}
```

**`export_drawing`'s `include_view_warnings`** (Include View Warnings,
default false): a review copy. Each view out of date whose warning is on
gets a red mark beside its box (a triangle with "!" and *Out of date: 8
bodies not shown*, *1 recorded body gone*), above it at its left where
that is clear of the sheet's other items, else above at its right, at
the left or the right of its top, or below it; in the PDF, SVG, DXF and
DWG as a group of its own (`view-warning`, never one of the drawing's
annotations). The answer adds `view_warnings`, how many were drawn.
Without it, no file carries a mark. `fillable_fields` (default true) writes
an inspection table's blank cells as fields of the PDF's form ([Inspection
balloons and tables](drawing-annotations.md#inspection-balloons-and-tables)).

Code: `core/model/src/drawing/review_def.rs` (`SubjectScope`,
`recorded`, `new_placements`, `reviewed`), `core/model/src/drawing/def.rs`
(`DrawingView::scope`, `DrawingSheet::subject_view`),
`core/model/src/document/drawings.rs` (`component_placements`),
`core/model-api/src/drawing_review.rs`, `core/model-api/src/drawings.rs`
(`add_view_command`, `edit_view_command`, `drawing_json`,
`drawings_json`), `core/model-api/src/drawing.rs` (`export_drawing`).
Tests: `core/model/src/drawing/review_def.rs`,
`core/model-tests/drawing/src/stale_view_3649_tests.rs`,
`tools/ui-drawing-stale-views-test.sh`.

### Hidden views

A sheet's items are found, selected and hidden from one list (the
application's Drawings card, `app/COMMANDS.md` *A sheet's contents in the
Drawings card*). Code: `core/model/src/drawing/def.rs`
(`DrawingView::hidden`), `annotate_def.rs` (`ViewAnnotation::hidden`),
`api/drawings.rs`, `api/drawing_annotations.rs`.

**Hidden, kept.** `edit_drawing_view` with `"hidden": true` hides a view
on its sheet, `false` shows it again; `edit_drawing_annotation` with
`hidden` does the same for an annotation on a view (dimensions, centre
marks, notes, symbols, tables, balloons). Alone, the undo step is `Hide
view 3 of Drawing1`, `Show view 3 of Drawing1`, `Hide dimension 4 of
Drawing1`, `Show note 5 of Drawing1`; with other fields it is the edit's
(`Edit view 3 of Drawing1`). Hiding or showing projects nothing and
recomputes nothing, and an annotation is hidden without its view being
worked out (so one whose view cannot be drawn hides too). A text note on
the sheet and a line, an arc or a text drawn on the sheet or in a view
are not hidden (`a text note has a text, a place and a height only`,
`only an annotation on a view is hidden or shown again`). Nothing is
removed: the view keeps its place, scale, style, subject, breaks, label,
annotations and the views from it; the annotation its picks and places.
The design file writes `"hidden": true` on them (left out when shown); a
MitCad version without the field refuses such a file.

**What a hidden view takes with it.** A hidden view is still worked out
with its sheet (the views from it follow its scale, place and turn), but
nothing of it is drawn: its lines, label, centre marks, retrieved
dimensions and the model's annotations it would bring in (left to the
other views), its annotations (whatever their own `hidden`), the lines,
arcs and texts drawn in it, and what the views from it draw on it (a
section's line, a detail's circle). Its projected, section and detail
views stay drawn, as they show their own projections; a section's line
and a detail's circle are drawn while both the view and its parent are
shown, so a hidden section or detail takes its mark off its parent too.
A laid out section without a parent is marked on the first view drawn
that sees its plane edge on. The `drawing` query lists a hidden view
(`hidden: true`) without a `box`, `group` or `label_box`, so that the
application neither draws nor picks it; `drawing_pick` without a `view`
does not find one. An annotation not drawn is listed among the sheet's
`annotations` with `shown: false` (`hidden`: its own flag), `broken`
false and no `box` or `label`, and is not laid out (no warning about
it); a drawn one has `shown: true`, `hidden: false`. The export
(`export_drawing`, `mitcad-cli export-drawing`) and File › Print draw the
sheet as the query does, so they leave hidden items out; reopened, the
design draws them hidden as it was saved. The title block's bodies,
material and mass still count a hidden view's bodies: the view is part
of the drawing.

**The sheets' contents.** The `drawings` query gives each sheet of a
drawing (not a cut sheet) `frame` and `title_block` (whether its
template draws them: true for the simple title block, the template's
`show_frame` and `show_title_block` otherwise; the title block editor's
Frame and Title block options set them, `edit_drawing_title_block`) and
`contents`: its views in their order (a parent before the views from
it), each `{"view", "type", "parent", "letter", "label", "hidden",
"annotations": [{"annotation", "type", "hidden"}]}`, worked out from the
definition alone (nothing is projected). `views` is the count. `items`
are the sheet's own items, on no view, in the order they
were made, each `{"annotation", "type"}` with the `drawing` query's type:
its text notes (`text`), surface finish symbols (`finish`), custom tables
(`custom_table`) and parameter tables (`parameter_table`); what is drawn on it (`line`, `arc`, `text`,
`hatch`), a circle an `arc` with `"circle": true`, a rectangle one item
`"type": "rectangle"` whose `sides` are the numbers of its four lines and
whose `annotation` is the first of them, as long as it has all four; and
the dimensions, center marks, centerlines, notes and balloons of what is
drawn (`linear`, `radius`, `center_mark`, …). A view's row has `items` of
its own, what is drawn in the view (`line`, `arc`, `rectangle`, `text`,
`hatch`; a hatch is always drawn in a view), as the sheet's. None of them
can be hidden alone. Leaders between views and inspection items are not
listed.

Tests: `core/model-tests/drawing-views/src/hidden_items_tests.rs` (mock
kernel: a hidden view's groups, dimension and section line gone, its
section drawn, no pick, the SVG without them, saved and read back hidden,
Undo and Show; a hidden section's line; a hidden dimension kept and shown
again, Undo and Redo, the refusals for a text note and a line; the
`drawings` query's contents, a sheet's and a view's items and a Blank template's
frame and block), and
the application's UI test of the Drawings card (`app/COMMANDS.md`).

## Flat Pattern views

A base view of a drawing can show a sheet-metal body's Flat Pattern, so
that the flat blank is dimensioned on a drawing sheet: `add_drawing_view`
(and `edit_drawing_view`) with `"subject": {"type": "flat_pattern",
"body": "F3.b0"}`, with the body's `occurrence` (a path from the drawing's
component, as a chosen body's; left out: wherever the design places it),
`"bend_notes": false` to leave its bend notes out (on when left out, not
written then) and `"flipped": true` to show the other side (below). The
blank is the body's Flat Pattern with its own settings (fixed panel, x
axis, Seen From side; a new item's when the body has none), as the cut
sheet's Flat Pattern parts and the DXF take it
(`Document::developed_flat_pattern`).

- **Its direction is the pattern's.** The view looks square onto the
  developed solid along the pattern's frame where the body is placed:
  the view's x is the frame's x and its y the frame's y (the direction to
  the eye their cross product), so that it is the flat picture the cut
  sheet and the DXF draw, mirrored when the pattern is seen from the
  back. With an `occurrence` the view is oriented in the body's own
  component ([`frame`](#orient-in-a-base-views-frame) `component` when
  left out): its coordinates are that component's, so that `flipped`,
  another Seen From and a moved or turned occurrence leave the blank where
  the component's own drawing would have it. With `frame` `assembly`, as a
  design file's views without the field, they are the drawing's
  component's, and the blank shifts on the sheet as the occurrence moves.
  Whatever `direction` `add_drawing_view` is given is replaced by it
  (it is written as a given `{"toward_eye", "x_axis"}`); whenever the
  sheet is drawn it follows the pattern (a moved body, another fixed
  panel or side), and the `drawing` query's `direction` is the one it is
  drawn with. `edit_drawing_view` with a `direction` for it is refused
  (`a Flat Pattern view looks square onto its blank: its orientation
  follows the Flat Pattern`); its `scale`, `rotation`, `label`, breaks,
  style and line styles work as on any base view.
- **Its bend lines** are drawn on the blank as thin lines: an up bend
  (its inside on the side the pattern is seen from) long dash dotted
  (`chain`), a down bend long dash double dotted (`phantom`), each piece
  of a bend's centre line (a bend cut across has one each side); a kerf
  bend, whose slits stand for its line, has none (as the cut sheet draws
  it). Each carries its note beside its middle, along it and read from
  the left or from below: the direction, the angle without its sign and
  the inside radius in the sheet's unit, the bend table's values (`UP 90°
  R3`). `edit_drawing_view` with `"bend_notes": false` (or `true`) turns
  the notes off (or on); on a view that is no Flat Pattern view it is
  refused (`only a Flat Pattern view has bend notes`).
- **Annotations** work on it as on other views: dimensions, notes, centre
  marks, centrelines and a hole table pick the developed solid's edges,
  faces and holes; a bend line is picked as a line of its own (a click on
  it, or the pick `{"body": "F3.b0", "bend": {"bend": {"feature": "F4",
  "slot": 0}, "piece": 0}}` with an optional `point` `start`, `end` or
  `center`; `piece` 0 is left out), found again on every draw from the
  pattern: a dimension of it alone (`"type": "dimension"`, the picks
  choosing the type) is a linear one of its length, from its start to its
  end, and it is dimensioned to edges and points as a straight edge is.
  It retrieves no sketch dimensions or model annotations, and draws no
  threads.
- **No projected, auxiliary or section views** come from it (a flat
  blank's side views add little): `add_drawing_view` of one is refused
  (`view 2: a Flat Pattern view has no projected, auxiliary or section
  views`; for a detail of one too). Details of it are drawn as of any
  view, with its bend lines and the notes inside their circle; they are
  all that share its coordinates.
- **A body whose Flat Pattern cannot be made** (a body that is no sheet
  at the timeline marker, a pattern that is invalid or blocked) keeps the
  view, not drawn: its `error` is the reason in words (`the Flat Pattern
  of Plate is invalid: this body is no longer sheet metal: …`, the ids in
  its detail), as a view whose body is gone; it is drawn again when the
  pattern can be made. Placing a view of it is refused with that reason.
- **Following the model:** the body's id and occurrence follow the edits
  that rename or move them, as a chosen body's do (`DocState::follow`, a
  pasted component's drawings); a bend line's pick follows its bend's
  feature in a copy.

The `drawing` query gives a drawn Flat Pattern view `flat_pattern`:
`body`, `name`, `occurrence` (null for none), `size` (the blank's width
and height in the view, model mm), `bends` (how many bends have lines),
`up` and `down` (how many lines of each), `bend_notes`, `flipped`,
`seen_from` (`front` or `back`: the side the view shows), and
`bend_lines`, each with its `bend` (`{"feature", "slot"}`), `piece`,
`up`, `pen` (`chain` or `phantom`), `angle` (degrees), `radius`, `line`
(its two ends on the sheet) and `note` (null with the notes off), and
`tears` (each Tear's one cut line: `line` on the sheet and `length`;
[Tears](manufacturing.md)).
In the design file the view's `subject` is kept as given.

The application places one with Flat Pattern View on the drawing and
Create Drawing of Flat Pattern from the model (app/COMMANDS.md), each the
same `add_drawing_view`.

Tested by `core/model-tests/drawing-views/src/flat_pattern_view_tests.rs`
(a flat sheet on the mock kernel: the blank square on whatever direction
is given, the direction edit and a projected view refused, a turned view,
the notes off and on, refused on a view of the folded body, a wider
sketch followed, the view kept with the reason in words under a scale and
drawn again after it, a body that is no sheet refused in words; a body in
turned components far from the origin, its view on the root's drawing the
one its component's own drawing has, whatever is done to either; the back
side and the design file round trip: `flat_pattern_flip_4696_tests.rs`),
the CLI script
`tools/cli/tests/drawing_flat_pattern_view.json` (an L through OCCT: its
blank's size, its down bend in the phantom pattern with its note, a
dimension of the bend line and one of the blank's developed length picked
on the sheet, the back side's up bend in the chain pattern, a longer
flange followed, the notes off, the view broken under a scale and drawn
again once it is suppressed), `compose.rs`'s unit test (the pens, the
notes' words and their reading direction) and the UI tests
`tools/ui-scripts/drawing-flat-pattern-view.mitcad-ui` on Linux, Windows
and macOS (app/COMMANDS.md, "Base View") and
`tools/ui-scripts/drawing-flat-pattern-component.mitcad-ui` (a component's,
on the second sheet of the design's drawing).

### Flip: the other side of the blank

A Flat Pattern view may show its blank seen from the other side of the
body's Seen From: `"flipped": true` in its subject, given when it is
placed or set with `edit_drawing_view`.

```json
{"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
 "subject": {"type": "flat_pattern", "body": "F3.b0", "flipped": true},
 "at": [300, 150], "scale": "1:1"}
{"cmd": "edit_drawing_view", "drawing": "D1", "view": 2, "flipped": false}
```

- Off unless set; the design file writes it only when it is on, so a
  view without it follows the body's Seen From. `flipped` false follows
  it again. `edit_drawing_view` with `flipped` on any other view is
  refused in words ("only a Flat Pattern view can be flipped"). (The
  section's `flip`, which turns a section round, is another field.)
- The flipped blank is the Flat Pattern the body has seen from that side
  (`Document::developed_flat_pattern_seen`, the model's own side
  evaluation, `FlatPatternDef::reference_side` swapped for this view
  alone): the same fixed face and x axis setting, that side's frame (its
  x axis reversed, the eye on the other side), its outline, holes and
  cut-outs, and every bend's direction the other way. The view looks
  along that frame (its stored direction is set with the edit and is the
  frame's whenever the sheet is drawn), its bend lines take the other
  pen, their notes and a Bend Table on the view say UP and DOWN the other
  way; each bend keeps its id, number in the bend order, angle and
  radius. A pick of a bend line (`ViewPick::bend`) keeps its bend. The
  `drawing` query, the sheet and an exported drawing take the same
  evaluation.
- A Flip touches nothing else: the body's Flat Pattern item (its Seen
  From, fixed face, x axis and bend order), the `bend_table` query,
  `export_flat_pattern_dxf`, Export Bend Table, cut sheets and other
  views. Each side's evaluation is kept apart in the model's Flat Pattern
  cache (keyed by body and side), so a flipped view does not evaluate the
  blank again each time it is drawn and does not push the body's own side
  out.

Code: `core/model/src/drawing/def.rs` (`Subject::FlatPattern`),
`core/model/src/document/flat_patterns.rs`
(`developed_flat_pattern_seen`, `FlatCache`, `evaluate_flat_pattern`),
`core/model-api/src/drawing_flat.rs` (`flat_pattern_of`,
`shown_version`, `flat_view_json`), `core/model-api/src/drawings.rs`
(`Shown::flipped`, `subject_shown`, `EditViewCommand::flipped`,
`edit_view_command`), `core/model-api/src/drawing_bend_table.rs`. Tests:
`core/model-tests/drawing-views/src/flat_pattern_flip_4696_tests.rs`
(mock kernel: two views of the same blank seen from each side at once,
from both starting sides; edit, undo, redo; the body's Seen From changed;
save and reopen; the bend notes kept; a folded view refused) and
`tools/cli/tests/drawing_flat_pattern_flip.json` with
`tools/cli/drawing-flat-pattern-flip-test.cmake`
(`cli.drawing_flat_pattern_flip`, OCCT: an up and a down bend, bend-line
pens, notes and Bend Table cells swapped between the views, numbers and
radii kept, a bend-line dimension kept, bend notes off, the exported
SVG's notes).

### What a view keeps follows its blank

**The other side.** A Flat Pattern view turns to the other side of its
blank when its Flip changes (`edit_drawing_view` `flipped`) and when the
Seen From of the body it shows changes (`set_flat_pattern`
`reference_side`). It then looks along the reversed eye with its x axis
reversed, and every point of the blank lies at its mirror image in the
view's coordinates (about the view's origin, which stays at the view's
place). What the view keeps in its coordinates follows, so that it stays
on the same features:

- each detail view of it keeps enlarging what it enlarged: its circle's
  centre (in the view's coordinates) is mirrored; the detail's own place
  on the sheet stays;
- its breaks (and its details') take out the mirrored band;
- each annotation of the view and of its details keeps its picks (model
  topology of the developed blank and bend lines, found again on the
  other side with the same names and values) and its places are
  mirrored: where a leader's pick was clicked (`at`); a note's, a datum
  label's, a feature control frame's, a surface finish symbol's, a
  balloon's, a weld symbol's, an edge break symbol's and a hole callout's
  text (or circle, or reference line) moves to the mirrored place by its
  arrow; a dimension's line and text go to the mirrored places on the
  features (its text on the same side of its line), a horizontal or
  vertical dimension measuring along the mirrored direction (an ordinate
  with `turn` 180, so that it gives the same value); a surface finish
  symbol's rotation is mirrored and it stands on the other side of its
  pick's own direction; a center mark's ends moved by hand swap left and
  right. A dimension's line or text at its default place stays at its
  default place; tables stay where they are on the sheet;
- what is drawn in the view and in the views from it, and their local
  sections, are mirrored with the projection: a line's ends and a hatch's
  place are mirrored; an arc lies about its mirrored centre and runs
  counter-clockwise from where its end went to where its start went (its
  references of the centre, the start and the end with them); a text's
  letters still read from left to right: its letters' box lies about the
  mirrored middle of its box (its first line starting where that puts
  it); a local section's corners and sides are mirrored, each side still
  starting where the one before it ends, a sketched one staying linked to
  the lines and arcs it runs along; its depth stays: it cuts as deep from
  the side the view looks from.

The mirror is worked out from the view's axes before and after, as it is
drawn, so it holds for a view turned on the sheet too (a view with breaks
turns by quarter turns only). A Flip edit is one undo step. A Seen From
change turns every Flat Pattern view of the body in every drawing,
flipped or not, carrying their details and annotations, and the change
and the drawings are one undo step (`Edit Flat Pattern`); a drawing the
design cannot change (a linked component's) keeps its places. A
`set_flat_pattern` that keeps the side and the fixed panel (Show Flat
Pattern) carries nothing.

**Another fixed panel.** Another fixed panel (`set_flat_pattern`
`stationary`; the x axis setting has one value, `panel_x`, so it never
changes) lays the blank elsewhere: the new fixed panel stays where it is
and the rest of the blank, the old fixed panel too, unfolds from it. In a
Flat Pattern view the blank turns in the view's plane and moves. How it
moves is worked out from where the new fixed panel lies in the view
before and after (its chart's place in each Flat Pattern, on the side the
view shows). Each Flat Pattern view of the body in every drawing and its
detail views carry along what they keep in their coordinates: their
details' circles; their breaks (a quarter turn makes a band across x one
across y; a view with breaks whose blank would turn by another angle
refuses the change in words: Remove Breaks first); their annotations
(turned as a view turned in its own plane turns them, then moved: where
a leader's pick was clicked); what is drawn in them (lines, arcs, texts
by their letters' box, hatches) and their local sections. The view's
stored direction becomes the one it is drawn along. The change and the
drawings are one undo step (`Edit Flat Pattern`); with a Seen From change
in the same command the views turn to the other side first and then
follow the move. With a frame that looks from the Seen From side, both
panels of an L are seen from that side and the Flange fixed turns the
blank a half turn
([A Flat Pattern seen from the side Seen From names](sheet-metal.md)).

A Flat Pattern whose frame does not look from its Seen From side (one
kept in a design file without that frame: `FlatPatternDef::seen_side`
false) is given that frame by any edit other than Show
(`FlatPatternDef::keeps_frame`), which lays the blank mirrored in its
views (on the real kernel an L's Face fixed shows its hole above the
Flange's bend line, its Flange fixed below it). The view then carries
what it keeps mirrored, as a Flip mirrors it, and then turned and moved:
drawn items and local sections by `SketchItem::mirrored` and
`LocalSection::mirrored`, breaks turned over on the view's y axis first
(then by quarter turns as above), annotations by
`annotate::mirrored_with_view` with their picks found again where they
are (a leader's text without picks seen is mirrored about its arrow).

Code: `core/model-api/src/drawing_annotations/flat_flip.rs`
(`FlatFlipOps::follow_flat_flip`, `seen_from_turns`, `drawn_carried`,
`text_carried`, `FlatFlipOps::fixed_panel_moves`, `blank_moved`,
`follow_blank`), `core/model-drawing/src/annotate.rs`
(`mirrored_with_view`), `SketchItem::mirrored`
(`core/model/src/drawing/annotate_def.rs`), `LocalSection::mirrored`
(`core/model/src/drawing/def.rs`), `BoundarySide::mirrored`
(`core/model-base/src/drawing_view.rs`), `Document::flat_pattern_with`
(public, `core/model/src/document/flat_patterns.rs`),
`core/model-api/src/drawings.rs` (`edit_view_command`),
`core/model-api/src/lib.rs` (`set_flat_pattern`). Tests:
`core/model-drawing/src/annotate_mirror_4781_tests.rs` (a note, a
horizontal and a vertical dimension, a dimension at its default place,
an ordinate's value, a finish symbol, a center mark's ends, a broken
note), `core/model-tests/drawing-views/src/flat_pattern_flip_follow_4781_tests.rs`
(mock kernel: a detail circle with Flip on and off, undo and redo; the
Seen From changed with a plain and a flipped view in one undo step),
`tools/cli/tests/drawing_flat_pattern_flip_follow.json`
(`cli.drawing_flat_pattern_flip_follow`, OCCT: a dimension, a note and a
diameter on the developed blank's edges and hole keep their picks and
values, their places mirrored, and a detail circle, through Flip on,
undo, redo, Flip off and a Seen From change and its undo),
`core/model-tests/drawing-views/src/flat_pattern_flip_drawn_4827_tests.rs`
(mock kernel: a line, a quarter arc, a text, a hatch, a straight local
section and a sketched one through Flip on, undo, redo and Flip off, and
through a Seen From change in one undo step),
`core/model-api/src/drawing_annotations/flat_flip_move_4827_tests.rs`
(the blank's quarter turn and move worked out from the fixed panel's
place before and after; a line, an arc, a text, a local section, a
detail circle and the view's direction carried with it; a break across
the other axis after a quarter turn, refused after a turn of 30 degrees;
the real kernel's L laid mirrored worked out as a mirror and a move, and
a line, an arc, a text, a local section, a break, a detail circle and the
view's direction carried with a mirror) and
`tools/cli/drawing-flat-pattern-fixed-panel-test.py`
(`cli.drawing_flat_pattern_fixed_panel`, OCCT: an L's Flange panel made
the fixed one, which lays the blank mirrored; a detail circle and a drawn
circle stay about the hole and a drawn line on the blank's edge, through
undo and redo).

## Section views

A section view (`"type": "section"`, [Views](#views) lists its fields
when added) shows its parent's subject cut by a plane through a line drawn
on the parent and the parent's direction. Its cutting line may have more
than one leg (an offset or an angled section); it is a **section view**
(what lies in the cutting plane, hatched, and what is seen behind it) or a
**cross-section** (only what lies in the plane), and a cross-section is
**removed** (a view of its own) or **revolved** onto its line. It cuts the
whole plane or only along its line. Its line, arrows and letters are drawn
on the parent; the letters' height is the drawing's View Label Height
([Drawing settings](#drawing-settings)).

### The cutting line

`add_drawing_view` with `"type": "section"` takes `line` (two sheet points
on the parent) or `path` (three sheet points or more on the parent) with
`cut`; giving both `line` and `path` is refused.

- `"cut": "offset"` (Offset Section, the default with `path`): legs along
  the line at different depths, joined by jogs across it. The corners are
  squared to the first leg (each step taken along or across it, steps the
  same way joined, jogs at the ends left out); at least two legs along the
  line, running one way, are needed (`an offset section has legs along its
  line at two depths at least, joined across it`).
- `"cut": "angled"` (Angled Section): three corners or more, the start, any
  number of bends and the end, each two legs that meet at an
  angle of a degree or more (`an angled section's legs meet at an angle`;
  fewer corners: `an angled section's line has two legs or more: three
  corners at least`).

The section's `origin` is the first corner, its `normal` the first leg's
(turned as for `line`, `flip` the other way), `span` the corners' run
along the line.

**Stored.** A section with a path keeps in its `kind` `path: {"kind":
"offset" | "angled", "corners": [[x, y, z], …]}` in the model's
coordinates (the parent's turns and frame changes carry them as they carry
the plane). A straight section has no `path`; a file without it reads as a
straight section.

**Cut.** `ViewSpec::section_path` (`CutPath::Offset` with each leg's depth
and stretch, `CutPath::Aligned` with the bends' axis and each leg's start,
direction, normal and stretch) goes to the kernel with the first leg's
plane, and is part of the projection's cache key. An offset section's legs
each clip their stretch (`analysis::clip_within`) and cut their stretch of
their plane. An angled section's leg shows what lies between the planes
halving the angles at its bends; each leg's part is cut by its own plane
and turned about the bends before it into the first leg's, so that the
legs lie on one line and every hole on them is seen at its true place and
size. Where a line of more than one bend turns so far that two legs that
are no neighbours would both show a point, the leg whose plane is nearer
shows it (`AlignedCut::leg_of`, the first of two just as near), and nothing
is drawn twice. Lines on a jog's or a bend's line in the view with cut
faces on both sides are left out (`section_path::drop_transition_lines`).
An offset section cuts bodies with surfaces only, as a section limited to
its line does, and so does an angled one where two such legs share the
part.

**Mark.** The cutting line is drawn on the parent as a chain line through
the corners, thick at its ends and 3 mm along both legs at each corner.
A section of the whole plane runs its line (its end legs, for a path)
across the whole parent view's box; a section limited to its line runs it
along the line as drawn. The arrows stand `ARROW_REACH` (6 mm) beyond the
line's ends on the sheet, plus their own offsets; an angled section's
second arrow looks square to its last leg.

**Editing a section's line and arrows.** `edit_drawing_view` on a section
takes:

- `line: [[x, y], [x, y]]`: its line drawn again straight (sheet points on
  the parent); `path` (with `cut`, the section's own kind, or `offset` when
  left out): drawn again with more legs; an offset path is squared along
  its line as it runs. The view keeps its id, letter, label, hatching,
  details and annotations (picks that are gone are broken); it keeps
  looking the way it looked (its new normal on its old normal's side), and
  its letters and arrows keep their offsets. Undo step `Edit the section
  line of view N of D`.
- `arrow_move: {"end": 0 | 1, "by": mm}`: an arrow moved along its end leg
  on the sheet (away from the view positive), its letter following; never
  closer than the end of the cut (`-ARROW_REACH`). `arrow_reset: 0 | 1`
  puts it back. Kept in the view's `arrow_offsets` (sheet mm, the line's
  start's first; left out when both are zero); nothing is projected again.
  Undo steps `Move an arrow of view N of D`, `Reset an arrow of view N of
  D`. Refused on other views (`only a section view has arrows on a cutting
  line`); an auxiliary view's viewing arrow takes the same fields with end
  0 ([Views](#views)).
- `flip`: a section with a path keeps its corners, letters and arrows at
  their own ends; a straight one swaps them.

The `drawing` query gives each section view `cut` (`straight`, `offset`,
`angled`), `arrow_offsets`, and in the sheet's layout `cut_line`: `kind`,
`corners` (the cut's corners on the sheet; a straight one's two ends as
drawn), `ends` (where each arrow stands), `outward` (each end leg's
direction away from the view on the sheet) and `depth_lines` (where its
depth ends, [Section Depth](#section-depth)).

Code: `SectionPath`, `squared`, `plane_of`
(`core/model/src/drawing/section_path.rs`), `ViewKind::Section::path`,
`DrawingView::arrow_offsets` (`core/model/src/drawing/def.rs`), `CutPath`
(`core/model-base/src/drawing_view.rs`), `mark_line`, `section_handles`
(`core/model-drawing/src/compose.rs`), `section_path_of`
(`core/model-api/src/drawings.rs`), `section_path::cut`
(`geometry/src/drawing_section_path.cpp`). Tests:
`core/model/src/drawing/section_path.rs` (squaring, legs, bends),
`core/model-tests/drawing-views/src/section_depth_6983_tests.rs` (three
bends, across the part and along the line),
`core/model-tests/drawing-views/src/section_path_tests.rs` (an offset and
an angled section's path, cut and mark; a line drawn again keeping its
view, letters and sight, undo, redo, saved and opened; arrows moved and
reset with their letters, the cut the same; the PDF, SVG and DXF),
`geometry/tests/test_drawing_section_path.cpp` (four staggered holes in
one offset cut without jog lines; an angled cut's inclined hole at its
true place and size; three bends, a hole on each leg, open, inside the part
and from inside to beyond an edge) and `app/tests/drawing_section_cut_tools.cpp`.

### A section limited to its line

A section cuts the whole plane through its line unless it is limited to
it: what lies on the normal's side goes across the whole part, however
short the line drawn on the parent, and its mark runs across the whole
parent view. `bounded` (`add_drawing_view`; when left out, the drawing's
`sections_along_line`, [Drawing settings](#drawing-settings), off unless
set) limits it to its line: only what lies on the normal's side **and**
within the line's stretch goes (the prism of that stretch of the plane
along the normal, as deep as the part), and only that stretch of the plane
is cut and hatched; the rest of the part stays whole and is drawn as seen.
A flange cut along a radius from beyond its rim to near its middle shows
the upper profile hatched and the lower half seen from outside, its holes
hidden. The mark on the parent runs along the line as drawn. With a path,
`bounded` limits the first leg to its start and the last to its end, else
they run on across the parent; between its bends an angled section cuts as
one of the whole plane does.

`edit_drawing_view` takes `bounded` (true or false) for a section that has
its line on a parent (`view 3 has no line on a parent view to limit its
section to` otherwise); any other view refuses it (`view 1 has no section
line`). The `drawing` query gives a section's `bounded`. A section without
a parent (an export's) cannot be limited.

The extent is the same everywhere the section is drawn: the view's
projection (the kernel's `ViewSpec::section` carries a `CutPlane::bound`:
the line's direction in the plane, `from` and `to` along it from the
plane's origin, the stored `span`), the shading of a shaded view, the
annotations' picks behind the plane (a point outside the stretch is kept),
details of the section, the sheet, and the SVG, PDF and DXF exports. The
projection cache keys on the bound, so a change of `bounded` projects
again.

File: the view's `kind` has `"bounded": true`, left out when false; a
section without it cuts the whole plane.

Geometry: `analysis::clip_within` and `analysis::section_within`
(`geometry/analysis/include/mitcad/analysis/section.hpp`) take a `Strip`
of the plane and try the same attempts as `clip` (plain, fuzzy, plane
moved); a mesh body cannot be cut by a strip (an error for the view).
`geometry::DrawingViewSpec::section_bound` passes it to the projection.

UI: Section View's option **Only Along the Line**, and the same check box
in a section view's panel.

Tests: `core.model.drawing-views`
(`core/model-tests/drawing-views/src/section_extent_tests.rs`): a full
section's mark across the whole front view from a 4 mm line, no bound
given to the kernel and none written; a bounded one's mark along the line,
its strip given to the kernel, written, read back with the same mark, the
same mark line in the PDF, edited back and undone, refused on a base view;
a limited one's spec with its strip (a file without `bounded` read as of
the whole plane and its spec without a bound: `cross_section_tests.rs`
beside it). `geometry.drawing` (`test_bounded_section_view`): a stepped flange
cut along a radius, whole plane against limited (cut faces, their area,
the bolt holes' walls, the lower rim seen), and a line beyond the rim that
cuts nothing. `app.unit` (`drawing_tools`): the tool's `bounded`.

### Cross-sections

A section's type (ISO 128-44): a **section view**, what lies in the
cutting plane (hatched) and what is seen behind it; or a
**cross-section**, only what lies in the cutting plane: the cut faces,
hatched as a section view's, and their outlines, nothing behind the plane.
A cross-section is **removed** (a view of its own beside its parent, as a
section view is) or **revolved**: turned a quarter about its line onto the
parent and drawn there.

- `add_drawing_view` with `"type": "section"` takes `section_type`
  (`"view"`, the default, or `"cross_section"`) and `placement`
  (`"removed"`, the default, or `"revolved"`). A revolved section is a
  cross-section: `placement: "revolved"` alone makes one, and
  `"section_type": "view"` with it is refused (`only a cross-section is
  revolved onto its line`). A revolved section needs its line on a parent
  the parent sees edge on, and ignores `at`.
- `edit_drawing_view` takes the same two fields and changes the view in
  place (one undo step): its letter, line, hatching and annotations stay.
  `"section_type": "view"` makes a revolved section removed again;
  `"placement": "revolved"` makes the section a cross-section. A removed
  section made revolved goes onto its line; a revolved one made removed
  goes beside its parent as a new section would; a revolved section whose
  line is drawn again (`line`) is centred on it again. Another kind of
  view refuses them (`view N has no section type`).
- A removed cross-section may have a `path` of more than one leg:
  `add_drawing_view` with `"section_type": "cross_section"` and a `path`
  makes one, and `edit_drawing_view` with `"section_type":
  "cross_section"` makes a section view along such a line one (one undo
  step). A revolved cross-section is turned about its line, which is
  straight: `"placement": "revolved"` with a `path` is refused when added
  or edited (`a revolved cross-section is cut along a straight line, not
  one of more than one leg`), and the view stays as it was.
- The `drawing` query's section views carry `section_type` and
  `placement`.
- The file keeps them in the section's `kind` only when they are not the
  defaults: a section without them is a removed section view, and is
  written again as it was read.

**What the kernel draws.** `ViewSpec::section` (`CutPlane`) has
`cross_section`; with it, `Kernel::project_view` draws for each shape the
sides of the faces the plane cuts (within the bound of a section limited
to its line), seen and sharp, lines and arcs staying lines and arcs, and
the cut faces as a section view's; no hidden-line removal runs, as all
of it lies in one plane square to the eye. Where the plane cuts no solid
(a surface body, a mesh whose triangles do not close), the curves where
it meets the faces are drawn. A shape the section leaves whole (`uncut`,
[Section hatching per body](#section-hatching-per-body)) gives its outline
in the plane, not hatched. The geometry is OCCT's section
(`analysis::section`, `analysis::section_within`), as a section view's cut
faces are (`geometry/src/drawing.cpp`, `add_cross_section`).

Along a line of more than one leg (`CutPlane::cross_section` with
`ViewSpec::section_path`): for each shape `section_path::cut` with `keep`
false (only the legs' cut faces, none of the clipping a section view needs
for what lies behind), each leg's cut drawn as a straight
cross-section's (`add_cross_section_cut`), then the transitions' lines
dropped (`drop_transition_lines`), as for the section view along the
line. So each leg's cut faces are drawn within the leg's stretch of the
line, hatched, with their sides and nothing behind them: an offset
section's legs each in its own plane parallel to the first, seen along the
section's normal; an angled section's second leg turned about the bend
into the first leg's plane. Where the line moves from one leg to the next
(an offset section's jogs, an angled section's bend) no line is drawn
across the cut, also for a shape the section leaves whole, which gives its
outlines in the legs' planes, not hatched.

**A revolved section on the sheet.** Its axes are its plane turned a
quarter about the line's direction (`normal x the parent's eye`), the side
its eye is on towards the parent's eye, so that it reads on the parent as
the plane turned onto it, not mirrored (`revolved_section_axes`). It takes
its parent's scale, has no turn of its own and no label (one given in
`label` is written), and its line is not marked on the parent (no arrows
or letters). The axis it turns about runs along its line through the
plane's `origin`; when the section is made revolved, `origin` is moved
along the parent's direction into the middle of the cut faces' depth, so
that the section lies centred on its line. Its anchor is that point in its
own coordinates, and its place the parent's sheet point of it: it is put
there whenever the sheet's views are aligned, and it moves, turns and
scales with its parent. PDF, DXF and SVG draw it as the sheet does.

**Pens.** A revolved cross-section is drawn in continuous narrow lines
(ISO 128-44: it lies over its parent's lines): the wide pen its outlines
would take is the narrow one (`LinePens::narrow`, set for a revolved view
by `line_pens`); a pen the view's own line choices give an edge or a body
([Line styles in drawing views](#line-styles-in-drawing-views)) still
applies. A removed cross-section keeps the wide pen.

Code: `core/model/src/drawing/def.rs` (`SectionType`, `SectionPlacement`,
`revolved_section_axes`, `DrawingSheet::revolved_anchor_on_parent`, the
check), `core/model-api/src/drawings.rs` (`centre_revolved`,
`place_revolved`), `geometry/src/drawing.cpp` (`add_cross_section`,
`add_cross_section_cut`, `project_view`),
`geometry/src/drawing_section_path.cpp` (`cut`'s `keep`),
`core/model-drawing/src/compose.rs` (`LinePens::narrow`),
`core/model-api/src/drawing_lines.rs` (`line_pens`), the mock kernel's
`project_view` (a cross-section's cut face and its sides alone; an offset
cross-section's legs each cut from the box within its stretch,
`box_cut_in_stretch`). Tests: `cross_section_tests.rs` in
`core/model-tests/drawing-views` (a section view and a cross-section on
the same line: the cross-section without the post behind the plane; the
type changed by editing, undone, saved and reopened; a revolved section on
its line following its parent, made removed again; a drawing without the
fields read unchanged;
`a_cross_section_along_an_offset_line_draws_each_legs_cut_faces`: the
first leg's cut of the block within its stretch and the second's of the
post, nothing behind; made by an edit, undone, saved and reopened; a
revolved one refused;
`a_revolved_cross_section_lies_on_its_line_and_follows_its_parent`: its
outline narrow, a removed one's wide), the geometry tests
`geometry.drawing` (`test_cross_section_view`: a stepped flange cut
through its axis, every line of the cross-section on its cut faces' sides
where the section view draws the bore's far rims; limited to its line; a
shape left whole) and `geometry.drawing_section_path`
(`test_angled_section`: the angled
cross-section's faces those of the section view), `app.unit`
(`drawing_tools`: the tool's and the panel's commands) and the Linux UI
test `ui-drawing-revolved-section`.

### A fillet cut through its axis

A section whose plane runs through a torus face's axis (a fillet round a
turned part, between a bore and a shoulder; within 0.001 mm of the axis,
the planar cut lines' tolerance) cuts the face along a circle of its
tube's radius on each side of the axis; a section cuts a sphere face along
a circle (the sphere's radius through its centre, smaller off it). Where
the cut faces' outlines run along such a circle, its pieces are picks of
the section view (`drawing_pick`, a dimension's clicks), as a planar
face's cut line pieces are:

- `{"body", "face", "on_cut": [a, b]}`: the piece whole, seen end on as an
  arc of the circle (a whole circle where nothing breaks it). `on_cut` is
  the piece's middle in the face's own coordinates: on a torus the angle
  round its axis (radians, from the first of `face_axes(axis)` towards the
  second) and the tube's angle there (0 out from the axis, a quarter turn
  along it); on a sphere its longitude and latitude about the body's z
  axis. Each draw finds the piece that point lies on again, so a dimension
  on it follows the model (the fillet's radius changed).
- With `"point": "start"` or `"end"`: an arc's ends, which a click takes
  where no edge's end is seen there; `"center"`: its centre.
- **Radius** on a piece is the fillet's radius, **Diameter** twice it;
  `dimension` (Auto) makes a radius of an arc, a diameter of a whole
  circle. `drawing_pick` answers `"seen": "circle"`, and `alone: true`.
- Where the view's torus outline arc seen from the side (`side`) lies on
  such a piece, the piece stands for it in the section's picks; a saved
  `side` pick still resolves. Views that are no sections, the straight
  cut lines of planar faces and of cylinders cut along their axis keep
  their own picks. A torus cut off its axis leaves curves that are no
  circles, and offers no such pick. A piece has no extreme points of its
  own (its ends stand for them).
- A pick that does not lie on a piece: `the point picked on the cut of the
  rounded face lies on no piece of it`; a section whose plane does not cut
  the face in a circle: `the section's plane no longer cuts the rounded
  face in a circle`.

Code: `core/model-api/src/drawing_annotations/round_cuts.rs`
(`round_arc_candidates`, `round_arc_found`), called from
`candidates_and_outlines` and `resolve_found` in
`core/model-api/src/drawing_annotations.rs`. Tests:
`core/model-tests/drawing-views/src/fillet_radius_tests.rs`
(`a_fillet_cut_through_its_axis_in_a_section_is_dimensioned_on_either_side`:
Radius, Diameter and Auto on either side's arc, with the section's line
on the axis and 0.4 µm off it; the front view keeps its outline arcs).

## Section hatching per body

By ISO 128-50, bodies whose cut faces touch are hatched in different
directions or spacings, and one body keeps its hatching in every view of
the sheet; by ISO 128-44, balls, rollers, pins, keys, shafts and
fasteners cut along their axis are drawn whole in their outline.

**What a sheet draws by itself.** Each cut face of a section (and of its
details and broken views, also a section limited to its line, and a local
section's) knows its body. Every body cut in a hatched view of the sheet
gets one pattern for all the sheet's views: in the order the sheet shows
the bodies, the first of 45° at 2.5 mm, 135° at 2.5 mm, 45° at 4 mm,
135° at 4 mm, 45° at 1.5 mm, 135° at 1.5 mm (paper mm between the lines)
that no body whose cut faces come within 0.5 mm of its own on the sheet
has. A body that touches none keeps the plain 45° at 2.5 mm. A view's
**Hatching** switch (`hatch` of `add_drawing_view` and
`edit_drawing_view`, on unless given) turns all of its hatching off; a
view without hatching does not count for which bodies touch.
`export_drawing` without a stored drawing hatches its section the same
way.

**Not sectioned.** Bodies whose library component says `not_sectioned`
(docs/libraries.md, "Not sectioned in drawings"; kept on the part's
library record) are drawn whole in every section: the kernel does not cut
them, they have no cut faces and no hatching, and their edges hide and are
hidden as any other body's (`ViewSpec::uncut`). One that lies wholly on
the side a section takes away is not drawn in it, as a cut body would not
be (a ball set not sectioned in one section of a sheet, lying in front of
the other section's plane, is not drawn in that one). A shaded section
shades them whole, and their edges are picked and dimensioned at their
full length, in front of the plane too; one that is not
drawn is neither shaded nor picked (`the body lies in front of the
section's plane`). What stands on one is drawn where the body is, in front of
the plane too: its cosmetic weld beads, weld symbols placed from the model's
welds and BUILD's joints, and the model's annotations. A section's depth ends
them as it ends the others.

**The sheet's choices.** A sheet keeps `hatches` (in the file and in the
`drawing` query's sheet, when it has any): each names a `body` (where
`occurrence` places it) or an `occurrence` alone (every body it places,
also in its subassemblies), with any of `angle` (45 or 135), `spacing`
(paper mm, 0.5 to 20) and `sectioned` (false: drawn whole; true: cut,
also where its library says not). A body's own choice wins over its
occurrence's, a deeper occurrence's over the one it lies in, field by
field; what no choice sets stays the sheet's own. A body with a fixed
pattern keeps it; the others keep clear of it.

| Command | Fields | Result |
| --- | --- | --- |
| `edit_drawing_hatch` | `drawing`, `view` (a view of the sheet; it must show what is named); what: `body` and `occurrence`, or `occurrence` alone, or `at` (a sheet point on the view: the body whose cut face holds it, else whose edge is nearest) with `of` (`body` (default) or `component`: the occurrence that places the picked body); `angle`, `spacing`, `sectioned`, one or more: each given replaces the choice's, `null` gives it back to the sheet; or `reset: true` | `drawing`, `sheet`, `hatch` (the choice as kept; null after a reset or when nothing is left chosen); undo step `Edit hatching on Sheet1 of Drawing1` or `Reset hatching on Sheet1 of Drawing1` |

| Query | Fields | Result |
| --- | --- | --- |
| `drawing_hatch` | `drawing`, `view`, `at` (a sheet point on the view) | `body` and `occurrence` found at the point as `edit_drawing_hatch` finds them, `body_choice` and `component_choice` (the sheet's choices for the body and for its occurrence, or null), `library_not_sectioned`, `sectioned` (whether the sheet's sections cut it) |

```json
{"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 2, "body": "F6.b0", "sectioned": false}
{"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 2, "at": [251.5, 118.0], "angle": 135, "spacing": 4}
{"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 2, "body": "F4.b0", "angle": null}
{"query": "drawing_hatch", "drawing": "D1", "view": 2, "at": [251.5, 118.0]}
```

Refused in words: a spacing out of range (`the hatch spacing is 0.5 to 20
mm on the sheet`), another angle (`a hatch's angle is 45 or 135 degrees,
not 60`), `of: component` on a body in no component, what the view does
not show, a point on no body, a cut sheet.

The editor's **Edit Hatching…** (a section's or a detail's context menu,
on a cut face or an edge) sets the same choices.

Code: `core/model-drawing/src/hatching.rs` (patterns, touching, drawing),
`core/model-leaves/src/drawing/hatch_def.rs` (the choices),
`core/model-commands/src/document/sectioning.rs` (the library's flag),
`core/model-api/src/drawing_hatches.rs`, the kernel's `ViewSpec::uncut`
and `ViewProjection::cut_sources` (`geometry/src/drawing.cpp`). Tests:
`hatching.rs`, `hatch_def.rs`,
`core/model-tests/drawing/src/section_hatch_tests.rs` (housing, rings and
balls; PDF, SVG, DXF and DWG),
`core/model-tests/links/src/not_sectioned_tests.rs`,
`core/vcs/src/tests/library_sections.rs`; on the real kernel
`cli.section_hatch_bearing` (`tools/cli/section-hatch-bearing-test.py`: a
sheet-metal housing and a ball bearing of separate ring and ball bodies,
two sections through its axis, the balls set not sectioned, saved and
opened again, SVG and DXF).

## Local sections

A **local section** (a broken-out section) is an in-place cut of a base,
projected or auxiliary view: a closed boundary drawn on the view and a
depth. What lies inside the boundary, seen along the view, and less than
the depth behind the front of what the view shows (the nearest point of
all its bodies to the eye) goes; the faces where the plane at that depth
cuts the bodies within the boundary are the view's cut faces, hatched as
a section's (one pattern per body for the sheet, the bodies a section
leaves whole left whole too, [Section hatching per
body](#section-hatching-per-body)). Outside the boundary the view is drawn
as its style says, its outline and hidden edges too. A view keeps any
number of them; their boundaries do not overlap.

### Adding and editing local sections

`edit_drawing_view` takes:

- `add_local_section: {"boundary": [[x, y], …], "depth": d}`: the
  boundary's corners as sheet points (at least three, the last not
  repeated, its sides not crossing, enclosing an area), `depth` model mm
  above 0. Kept in the view's own coordinates, so it moves, scales and
  turns with the view (a turn on the sheet turns it), and follows the
  model. Its other fields: `shape`, `sketch_at` or `sketch`
  ([Boundaries](#boundaries)) and `depth_from` ([A local section's picked
  depth](#a-local-sections-picked-depth)).
- `local_sections: [ … ]`: all of them, in the same form (an empty list
  removes them).
- `local_section_depth: {"index": k, "depth": d}`: the `k`-th one's depth;
  a depth pick it had is given up.
- `remove_local_section: k`: the `k`-th one taken out.
- `edit_local_section: {"index": k, …}`: the `k`-th local section changed
  in place, what is left out kept:
  - `boundary` with `shape`, or `sketch_at`, or `sketch` (as
    `add_local_section` takes them): its boundary drawn again; its depth
    value and its depth's pick kept. `shape` alone: the same corners run
    another way (not to or from `sketched`).
  - `depth`: its depth value.
  - `depth_from`: a new pick; `null` gives the pick up (the depth value
    cuts again).

Each is one undo step, `Edit view <id> of <drawing>`.

Refused in words: a section, detail or cut sheet view (`a local section is
cut in a base, projected or auxiliary view`), fewer than three corners, a
boundary that crosses itself or encloses no area, a depth not above 0,
one overlapping another of the view, an index the view does not have, a
`shape` alone to or from `sketched` in `edit_local_section`.

The view's details show its local sections (cut by their circles as the
rest); the views projected from it, its section views and the views of an
export's own sections do not. A depth deeper than the bodies cuts through
them: nothing is left inside the boundary and no face is hatched. A body
of mesh faces alone is not cut. A shaded view's color ends along the
boundary, and where a face passes the plane of the cut, also in the middle
of a flat face; a body left whole or not cut keeps all of its color. Picks, the `drawing_hatch` query, print and every export (PDF, SVG,
DXF, DWG) use the same projection, so they agree with the view.

The `drawing` query lists each view's `local_sections` (`boundary` in the
view's coordinates, `depth`, and `shape`, `sides`, `sketch` and
`depth_from` as below). In files a view stores them as `local_sections`
(left out when it has none).

Code: `core/model/src/drawing/def.rs` (`LocalSection`,
`DrawingView::local_sections`, `DrawingSheet::spec`),
`core/model-base/src/drawing_view.rs` (`LocalCut`, `ViewSpec::local`),
`core/model-api/src/drawings.rs` (`edit_view_command`,
`local_section_of`, `LocalSectionEdit`, `follow_turns`, `view_key`,
`shaded`), `core/model-api/src/drawing_local_shading.rs` (what it leaves of
a shaded view's triangles), `geometry/src/drawing.cpp` (`project_view`, `view_front`,
`local_cut`), `geometry/analysis/src/section.cpp` (`Region`,
`clip_in_region`, `section_in_region`). Tests:
`core/model-tests/drawing-views/src/local_section_tests.rs` (mock kernel:
the cut given to the kernel, hatched only within its boundary while the
outline stays, a click on its cut face, a depth past the block, removed
and undone, moved, a second one and an overlapping one refused, saved and
reopened, turned with the view, its detail hatched and the projected view
not, the DXF export, the refusals),
`core/model-tests/drawing-views/src/local_section_shading_7142_tests.rs`
(the color round each shape of boundary, two of them, a face through the
plane, a body left whole, one of mesh faces), `geometry/tests/test_drawing.cpp`
(`test_local_section_view`, OCCT: a counterbored block from the front cut
to the hole's axis within a square: the hole's walls seen within it, the
outline kept, the cut area exact; through the block; a boundary crossing
itself refused) and `app/tests/drawing_local_section_tools.cpp` (Section
View's Local Section command). The panel:
[app/COMMANDS.md](../../../../app/COMMANDS-3.md#drawing-local-section-mitcad3519).

### Boundaries

A local section's boundary is drawn on its view as a **thin continuous
line** along it (ISO 128's continuous narrow line for a local section's
limit), over the view and never hidden, with the view's other lines: on
the sheet, in its details (cut by their circles), in print and in every
export. It runs exactly where the cut runs, so the hatching meets it.

`add_local_section` (and each entry of `local_sections`) also takes:

- `shape`: how the boundary runs between its corners. `straight` (the
  default; a local section without `shape` in a file is straight): from
  corner to corner. `freehand`: a thin freehand line through the corners,
  each side in half waves of about a twenty-fourth of the boundary's
  length, to either side of the straight side in turn, their heights a
  tenth of their length in an uneven rhythm, leaving and reaching each
  corner along the straight side; it scales and turns with the view.
  `spline`: a smooth closed curve through the corners (the centripetal
  Catmull-Rom spline, one cubic Bézier curve from each corner to the
  next).
- `sketch_at: [x, y]`: a sheet point on a line or arc drawn in the view
  (`add_drawing_annotation` `type` `line` or `arc` with `view`), within
  3 mm of paper: the boundary is the closed loop of the view's drawn lines
  and arcs through the nearest one whose ends lie within 0.5 mm of paper
  of each other (drawn lines' ends meet only as near as they were
  clicked), made to meet exactly by moving a line's end to the other's
  (two arcs must meet within 0.00001 mm), or a whole circle alone. Its
  shape is `sketched`; the loop is kept in the local section (`sides`) and
  linked to the lines and arcs (`sketch`, [Linked sketched
  boundaries](#linked-sketched-boundaries)). The lines stay drawn as they
  are. No `boundary` with it.
- `sketch: [id, …]`: the ids of lines and arcs drawn in the view, in place
  of `sketch_at` ([Linked sketched boundaries](#linked-sketched-boundaries)).

Refused in words: `sketch_at` where no drawn line or arc is (`no line or
arc drawn in the view is there`), lines and arcs that do not close a loop
or that branch, `shape` `sketched` without `sketch_at`, `sketch_at` with
another shape or with corners, and the refusals of every boundary (at
least three corners; a boundary that crosses itself, which a freehand or
spline boundary is tested for along its curve, or encloses no area).

The kernel is given the boundary's own sides (`LocalCut::sides`: lines,
arcs and cubic Bézier curves in the view's coordinates; none for a
straight boundary, whose corners alone make its projection and cache
key) and the points along them as `boundary`;
`analysis::clip_in_region` and `analysis::section_in_region` cut along the
sides exactly (`analysis::Region::sides`, the edges sharing their
vertices, a vertex's tolerance the gap it closes, at most 0.0001 mm).
Shading, picks and the overlap test use the points along them.

The `drawing` query and files list a local section's `shape` (left out
when straight) and a sketched one's `sides` (each `{"line": {"from",
"to"}}`, `{"arc": {"center", "radius", "start", "sweep"}}` with a signed
sweep, or `{"bezier": [p0, p1, p2, p3]}`) in place of its `boundary`.
Turning the view on the sheet turns its sides with it.

Code: `core/model/src/drawing/local_boundary.rs` (`BoundaryShape`,
`freehand_sides`, `spline_sides`, `sketched_loop`),
`core/model/src/drawing/def.rs` (`LocalSection::shape`, `sides`,
`boundary_sides`, `outline`, `carried`, `cut`),
`core/model-base/src/drawing_view.rs` (`BoundarySide`, `boundary_outline`,
`LocalCut::sides`, `ViewEdgeKind::LocalBoundary`),
`core/model-api/src/drawings.rs` (`local_section_of`,
`with_local_boundaries`), `core/model-drawing/src/compose.rs` (`edge_pen`,
the boundary drawn as it runs, not simplified),
`geometry/analysis/src/section.cpp` (`region_sides_wire`, `region_face`,
`region_side`). Tests:
`core/model-tests/drawing-views/src/local_section_boundary_tests.rs`
(mock kernel: a straight boundary's thin line through its corners; a
freehand one's Bézier sides, drawn and hatched along them, turned with
the view; a spline, saved and reopened; a sketched loop of three lines
and a half circle cut along them, saved, reopened and turned; the
refusals), `core/model/src/drawing/local_boundary.rs`' unit tests (the
sides through the corners, within a millimetre of the straight ones, the
spline smooth),
`geometry/tests/test_drawing.cpp` (`test_local_section_curved_boundary`,
OCCT: a rectangle with a bulging Bézier side and a whole circle whose
corners are only the square inside it, the cut areas those of the curves;
sides that do not join refused) and
`app/tests/drawing_local_section_tools.cpp` (Local Section Boundary). The
panel:
[app/COMMANDS.md](../../../../app/COMMANDS-3.md#drawing-local-section-boundary-mitcad3589).

### Linked sketched boundaries

A sketched boundary is linked to the lines and arcs drawn in the view that
it runs along: the local section keeps their ids as `sketch` (in the
loop's order, the line clicked on first, run the way it is drawn) beside
its `sides`, in the `drawing` query and in files.

- **Edits follow:** every drawing change (`set_drawing`) makes a linked
  boundary's `sides` again of its lines and arcs when one of them changed
  (`edit_drawing_annotation` `points`, a move, a turn of the view): the
  loop of those lines and arcs only, from the first, their ends joining
  within 0.5 mm of paper as when picked. Lines drawn after it do not
  change it, even where they branch from it. While the lines and arcs do
  not close it (a corner moved by editing one line after the other) the
  local section keeps the sides it had, and follows again once they close.
  A change of anything else (a view's scale) leaves it as it is.
- **Delete refused:** deleting a line or arc a local section runs along is
  refused while the local section is there (`a line or arc drawn in the
  view bounds a local section: remove the local section first`).
- **Given again:** `add_local_section` and each entry of `local_sections`
  take `sketch: [id, …]`, the ids of lines and arcs drawn in the view (as
  the query lists a linked one's `sketch`), in place of `sketch_at`: the
  closed loop of those, from the first, linked. So `local_sections` can
  give an existing sketched boundary again (with another depth, beside the
  others). Refused in words: an id that is no line or arc drawn in the
  view, one given twice, lines and arcs that do not close a boundary,
  branch or close before the last one, `sketch` with `sketch_at`, corners
  or another `shape`.
- A sketched boundary without `sketch` in a file is a copy, which edits of
  the lines do not move.

Code: `core/model/src/drawing/local_boundary.rs` (`SketchedLoop`,
`sketched_loop_linked`, `linked_loop`, `LoopFault`, `loop_from`),
`core/model/src/drawing/def.rs` (`LocalSection::sketch`,
`LocalSection::relink`, `Drawing::relink_local_sections`),
`core/model/src/document/drawings.rs` (`set_drawing`,
`set_drawing_relettered`), `core/model-api/src/drawings.rs`
(`LocalSectionInput::sketch`, `local_section_of`). Tests:
`core/model-tests/drawing-views/src/local_section_boundary_tests.rs`
(`a_sketched_boundary_follows_its_drawn_lines_when_they_are_edited`: a
corner moved by its two lines, kept while open and followed once closed,
in the query and the kernel's cut; a branching line drawn after it; given
again by its ids with another depth; a delete refused; a scale change;
saved and reopened; the refusals) and `local_boundary.rs`' unit test
`a_linked_loop_is_made_again_of_its_own_lines_and_arcs`.

### A local section's picked depth

A local section's depth is its value, measured from the front of what the
view shows, or **picked on a view across it**: an edge, an axis or a
hole's centre that another view shows. Its plane then lies through what
was picked, square to the view's direction, and follows the model.

`add_local_section`, each entry of `local_sections` and
`edit_local_section` take `depth_from: {"view": v, "pick": {…}}` or
`depth_from: {"view": v, "at": [x, y]}`: the view `v` it is picked on, and
the pick there as the `drawing_pick` query lists one (`body`,
`occurrence`, `edge` or `face`, `point`), or a sheet point on `v` where
the nearest pick is found as a dimension's click finds it (`want` `any`).
`depth` is still given: the value kept for when the reference is given
up, and cut while it is lost. `local_section_depth` and
`edit_local_section`'s `depth_from: null` give a pick up.

What gives a depth (the level of a point along the local section's view
direction, in the coordinates the view shows its bodies in):

- an edge's `point` (`start`, `end`; `center`: a straight edge's middle,
  a circle's or an arc's centre);
- a straight edge picked whole whose two ends lie at one depth (within
  0.0001 mm): an edge lying across the view's direction, as a step's edge
  seen in a side view;
- a circle or an arc picked whole: its centre (a hole seen end on in the
  side view);
- a cylinder's or a cone's face (an axis seen from the side): its axis,
  which must lie square to the view's direction.

`v` is another view of the same sheet that comes from the same base view
(a view projected from it, or from one of its views, or their sections
and details; so it shows the same bodies, placed alike), or from another
base view that shows the same (as after [Converting views](#converting-views)),
and looks square
across the local section's view (its direction at right angles to the
view's, within 1e-6).

Refused in words (the drawing unchanged): a pick on the local section's
own view (`… picked on another view, one that looks across it`), on a
view not on the sheet, on a view that shows something else, on one that does
not look across it (`… as a view projected to its side does`), a body the
view does not show, an edge or face not on its body, a straight edge
whose ends lie at different depths (`the edge picked for the depth runs
toward the eye of the local section's view: pick an edge that lies across
it, an axis or a hole's center`), an axis that is not square to the
view's direction, anything else (a silhouette, a centre line drawn by an
annotation, a point on a face: `a local section's depth is picked on an
edge, an axis or a hole's center`), a click where nothing is (`nothing to
pick there for a local section's depth: …`), a view that cannot be drawn,
both `pick` and `at` or neither. A pick on the local section's own view is
refused in files too.

Every time the views are worked out (the sheet, its details, picks,
print, every export) the pick is found again by its topological names on
the bodies the view shows, and the kernel is given the plane's level
(`LocalCut::level`, in the coordinates the bodies are given in, along
`toward_eye` from the plane through the origin square to it), which it
cuts at in place of `depth` behind the front
(`geometry::DrawingLocalCut::level`; the projection cache keys it). So a
model change moves the cut with the edge, axis or centre. A level in front
of the bodies cuts nothing; one behind them cuts through. When the pick
cannot be found again (its view deleted, or not looking across the view,
its body not shown, its edge or face gone, the edge not across the view)
the view says so in its `warnings` (`the view a local section's depth was
picked on is gone: it cuts at its depth value`, and the like) and cuts at
its depth value; nothing is changed in the drawing, so the pick comes back
when the model does.

The `drawing` query and files list a local section's `depth_from`
(`view`, `pick`; left out without one). Pasting a view with the view its
depth was picked on gives the copy the copied view.

Code: `core/model/src/drawing/def.rs` (`LocalSection::depth_from`,
`LocalDepthRef`, `LocalSection::cut`),
`core/model-base/src/drawing_view.rs` (`LocalCut::level`, `plane_at`),
`core/model/src/drawing/sheet_copy.rs`,
`core/model-api/src/drawing_local_depth.rs` (`LocalDepthInput`,
`DepthFault`, `local_owner`, `compatible`, `pick_level`, `set_levels`,
`depth_ref_of`), `core/model-api/src/drawings.rs` (`LocalSectionEdit`,
`edit_view_command`, `evaluate_views`, `view_key`, `shaded`),
`core/ffi-kernel/src/kernel/drawing.rs`, `core/cpp/bridge/drawing.cpp`,
`geometry/src/drawing.cpp` (`local_cut`). Tests:
`core/model-tests/drawing-views/src/local_section_depth_tests.rs` (mock
kernel: a block's front view and the view projected to its right; the cut
through an edge across the view 12 deep, hatched, followed when the edge
moves, through a hole's rim's centre and an edge's middle, given up and
undone, a typed value giving it up; an axis across the view, one along it
refused; the refusals; saved and reopened; its view deleted: said and cut
at the value; the boundary drawn again as a spline keeping the pick, its
corners made straight, the refusals), `drawing_local_depth.rs`' unit test,
`geometry/tests/test_drawing.cpp` (`test_local_section_view`, OCCT: the
counterbored block cut at level -15, the same cut as 15 deep; a level in
front of it cuts nothing) and, on the real kernel,
`tools/cli/drawing-local-section-depth-test.py`
(`cli.drawing_local_section_depth`: a stepped block with two holes along
X, its front view and the view to its right; the depth clicked at a
hole's center cuts through its axis, the hole's band unhatched, the other
hole's hatched, every hatch line inside the boundary; the hole moved, the
cut follows; the depth clicked again on the step's riser, the step made
deeper, the cut follows the riser; the step suppressed and the side view
deleted: said on the view, cut at the depth value; each undone). The
panel:
[app/COMMANDS.md](../../../../app/COMMANDS.md#drawing-local-sections-depth-picked-on-a-view-mitcad3854).

### Draft past features: kernel notes

These two notes describe the Draft feature, not drawings; they sit here
because the reference's move placed them with the local-section boundaries.

**A time for taking features away.** Where a draft goes past features in
its way (`draft_past_features`, the way that takes them away, drafts the
plain body and puts them back), the kernel gets 20 s to take them away
(`geometry/src/util.hpp`'s `build_within` with a `TimeLimit`, a cancel
source that stops the step once its time is up beside the thread's own
cancel request). Past the time that way counts as one whose feature cannot
be taken away, and the draft refuses in words (`… a feature standing at
their edge cannot be taken away to draft the body without it: the faces
around it cannot be grown to close the body where it stood in reasonable
time`); a cancel request still cancels. `MITCAD_DRAFT_TRACE` prints
`taking the N faces of the features away ran out of time (20 s)`. Test:
`geometry/tests/test_cancel.cpp` (`test_build_within`: a boolean whose
time is up before it starts stops at once and says so, one with time to
spare is made, a cancel request still throws).

**A rounding at a drafted notch shorter than the radius.** The kernel's
step that drops a rounding whose edges lie under another rounding's ball
(`JoinOverNarrowFaces`, "stripes under another's ball",
`edgesUnderBlend`) takes an edge to lie under another rounding's ball only
where it runs along that rounding's contact: its points' nearest points
on the contact spread at least half as far as the points themselves (OCCT
port patch 3459, item 4). So on a drafted prism whose rim and a notch's
top edges are rounded after the draft, where the notch's walls end on the
top shorter than the radius and the rim's rounding ends at them at a
slant, the edge across the band keeps its own rounding and the result is
valid. Rounding the rim alone with a radius larger than the notch's walls
are long fails, drafted or not (the rim's rounding's end cut by a wall
that does not cover it). Tests: `geometry.draft_free_form_rims`
(`test_notched_prism_rounded_across_the_drafted_seam`: a spline prism 25
high with a square notch 3.8 wide through its top rim, drafted 3 degrees,
rim and notch rounded with 1.6: valid, one solid, the corner at the
closing point and both walls' top corners rounded); the OCCT lab case
`3614-drafted-notch-shorter-than-radius` (the notch drafted 3 degrees
rounded with 0.6, 1.0 and 1.6, and drafted 0.3 degrees with a notch 0.59
deep at the top rounded with 1.6: valid) and the 3459 case's
`notched-prism-periodic rounded 1.6` (valid).

## Detail views

A detail view (`"type": "detail"`, [Views](#views) lists its fields)
shows what its parent shows inside a circle on the parent, enlarged; the
circle and its letter are drawn on the parent. A detail sees an edge as it
draws it: cut to its circle.

### Edges a detail's circle cuts

- **An edge picked whole is the piece the view draws.** Cut to the circle
  by the rule the view draws its lines with (`clip::inside_circle`,
  `clip::ranges_inside_circle`): a straight edge to its chord inside the
  circle, an arc to its piece inside (where the circle cuts it twice, the
  piece nearest its middle), a free-form edge's chord as a straight edge's
  (kept whole where the chord misses the circle). A linear or an aligned
  dimension, a baseline or a chain series, an angle between lines, an
  extreme point and a leader on the edge take that piece: an extension
  line starts 1 mm off the end the view draws. A whole circle stays whole.
  A straight edge, an arc or a circle with no piece inside the circle is
  no pick there: `the edge lies outside the detail's circle` (an
  annotation on one is broken). On a detail of a section the section's cut
  comes first, then the circle.
- **One straight edge alone measures the piece the view draws.** The
  Dimension tool's Auto (`"type": "dimension"`) on one straight edge the
  circle cuts gives the length between the ends the view draws: an end the
  circle cuts off is kept as its cut point (`detail_start`, `detail_end`
  below), so the value and the extension lines follow the circle; an end
  inside the circle stays `start` or `end`. An edge wholly inside the
  circle keeps its whole length.
- **Where the circle cuts an edge is a point.** A pick `{"body", "edge",
  "point": "detail_start"}` is where a straight edge, an arc or a circle
  first enters the detail's circle along it from its start;
  `"detail_end"` where it last leaves it before its end. Each is found
  again on every draw from the edge and the circle, so it follows the
  model and a moved or resized circle. Where the circle does not cut the
  edge on that side because that end lies inside it (a circle grown past
  it), the pick is that end, as `start` or `end`, and its annotation is
  not broken; only an edge with no piece inside the circle is refused
  (`the edge lies outside the detail's circle`). A click is offered only
  real cuts. `drawing_pick` offers them to a click as the ends of edges are
  (a point wins over an edge near it), the pick list names them *Detail
  boundary point of Body1*, and `drawing_corners` lists them with the
  ends. Off a detail (`only a detail view's circle cuts an edge`) and on
  anything but an edge picked alone (`where a detail's circle cuts an edge
  is picked by the edge alone`) they are refused. A free-form edge has
  none: its pick is its chord.

Views without a detail circle, a section's cut, broken views, edges wholly
inside a circle and the view's drawn lines are not affected.

Code: `core/model-api/src/drawing_annotations/detail_cuts.rs` and
`seen_edge` in `core/model-api/src/drawing_annotations.rs`,
`ranges_inside_circle` and `circle_cut` in
`core/model-drawing/src/clip.rs`, `PickPoint::DetailStart` and `DetailEnd`
in `core/model/src/drawing/annotate_def.rs`. Tests: `detail_cut_tests.rs`
in `core/model-tests/drawing-views`.

## How views are projected

A drawing keeps no lines: every view is projected from the model whenever
its sheet is drawn, by the kernel (`Kernel::project_view`, the drawing
family: OCCT's hidden-line removal and sections,
`geometry/include/mitcad/geometry/drawing.hpp`).

### How a view is worked out

A base view's subject is found in the drawing's component at the timeline
marker (`Document::instances` below the component's first placement,
moved into its coordinates), and the kernel projects it. The projection is
kept in the document's projection cache (the 64 used last) by the bodies'
shape versions and placements and the view's spec, so asking again
projects only what changed. The bodies' edges and faces that picks are
found among are kept by a bound of their own (4096 bodies, a body's newer
version replacing its older one), so that a sheet of many bodies does not
throw them out on every draw. A detail is projected in its own style and
cut to its circle, and breaks take their bands out
(`mitcad_model_drawing::clip`: lines and polylines cut where they cross,
arcs split at the circle or, across a break, as polylines, cut faces
clipped as polygons), all in Rust on the projected lines. A shaded view's
faces are those that face the eye (a mirroring placement turns their
triangles over). The sheet is then drawn by the export's code
(`mitcad_model_drawing::compose::render`); each view tags the round holes
of the bodies it shows, not those inside its breaks, and a kernel failure
finding a body's holes is a warning of the sheet.

### The projection cache in answers

The cache's key is the bodies' shape versions and placements and the
view's direction and style, never its place on the sheet: a move projects
nothing. A projection made from a triangulation is kept by the view's
scale too (its lines follow the scale, [below](#the-triangulation-follows-the-views-scale)),
so a new scale projects such a view again; an exact one is never
projected again for a new scale.

A drawing command (the drawing, sheet and view commands, and the
annotation, revision and template commands) and the `drawing` query
answer with `projections` when their work asked for any view's
projection: one entry per view, `{"view": 1, "bodies": 1, "ms": 2252.7,
"cached": false, "polygonal": false}`: how many bodies the view shows (a
view of the design: the bodies it recorded when it was placed), whether
the kernel projected them (`cached` false, its milliseconds) or the
projection came from the projection cache (`cached` true, the lookup's
milliseconds), and whether the projection was made from a triangulation
for some of its bodies at least (`polygonal`: the quick path, `exact`
false, or the `polygonal` style) instead of the exact edges. The
application writes one line of each to its log (`Drawing projection of
view 1: 1 bodies, 2252.7 ms, projected exactly`, `…, projected from a
triangulation`, or `…, from the cache`).

### Projected once, inside the command

A view added or edited is projected at the scale it keeps inside its
command: `add_drawing_view`, `edit_drawing_view` (all but a move or a
label's move) and `edit_drawing_sheet` (when its projection method turns
views) work their sheet out before they keep it, so the `drawing` query
after them takes every view from the cache, and the work is the command's
job in the application (its progress after 400 ms, its Cancel). A base
view's scale that fits the sheet (`"fit"`, left out, or `"parent"` on a
base view) comes from the boxes of its bodies seen along it, not from a
projection: the view is projected once, at that scale (only a kernel
without bodies' boxes projects it first to measure it). In a job the
kernel's projection is given up on a Cancel (OCCT's hidden-line removal
looks at no progress, `core/ffi-kernel/src/kernel/abandon.rs`) and the command is
refused (`the computation was canceled`), the drawing as it was; the
kernel's time limit (300 s, `MITCAD_KERNEL_TIME_LIMIT`) gives a projection
up too, and the view is then not drawn (its `error`). For tests the job's
delay (`RecomputeMonitor::set_test_delay`; the application's
`MITCAD_TEST_RECOMPUTE_DELAY_MS=add_drawing_view=3000`) holds each
projection that long, ending early on a cancel.

### Drawn from the cache only

The `drawing` query with `cached` draws the sheet only from the projection
cache: when a view of it would need the kernel (a projection or a shading
the cache does not have: a model change, an undo, a drawing opened), the
answer is the drawing with its `sheets` listed but the one asked for not
drawn (no `box`, `group`, `scale` or `groups`), with `"uncached": true`
and no `projections`; the kernel is not asked. The application asks so
first and draws such a sheet in a job of its own.

### Views of many bodies

The bodies' boxes that fit a base view to its sheet
(`Kernel::bounding_boxes`), the boxes that split a view between the exact
and the quick path, and the quick path's copies and triangulations are
made body beside body on the kernel's threads, each as it would be alone,
so the lines are those made one body after another. The automatic centre
marks find the visible lines near each circle through a grid of the
lines' boxes. The bodies an occurrence moves are placed beside each other
too (`Kernel::transform_shapes`: each the copy `transform_shape` makes
alone), and the hiding pass of the polygonal hidden-line removal runs on
the kernel's threads, each segment tested only against the faces near it
(OCCT port patch 1810), its lines the same as on one thread. The
removal's setup (`HLRBRep_PolyAlgo::Update`) runs on one thread.

### Exact and triangulated views

A view is projected from the bodies' exact edges unless its style is
`polygonal` or `export_drawing`'s `exact` is false; the triangulated
projection (the quick path) is also the fallback when the exact one
fails, and the only one for mesh bodies. Views of bodies with free-form
faces (not planes, cylinders, cones, spheres or tori), with many edges on
B-splines against many faces, or with many pairs of edges on B-splines
whose lines lie on each other in the view (a railing seen along its
posts: the handrail's notch edges on the posts' circles) come from a
triangulation either way. Only those bodies, and the bodies whose outline
in the view overlaps theirs, take the triangulation; the others keep the
exact edges when they are not slow on their own. A triangulated view
draws its edges as lines and arcs where they follow them and as
polylines elsewhere, within 0.02 mm of the edges on the sheet at the
view's scale (0.1 mm in the model at 1:5), and never farther than 1.5
times a 2000th of the bodies' size.

A triangulated view draws each round edge as that edge's own projected
curve, as the exact edges are drawn: a circle seen square as an arc of
it, a circle seen at an angle (an ellipse in the view), an ellipse or a
B-spline edge as the B-spline of its projection, so an isometric view's
concentric circles and slot ends are each one continuous curve in the
view, its print, SVG and DXF. Where such an edge goes out of sight it is
drawn in pieces that meet at exactly one point, the edge's own point
there; the outline of a round face, or another fitted line that ends
there, ends at that point too. An edge whose projection is straight
within the tolerance the lines are fitted to (a circle seen edge on, a
free-form one too) is one line from end to end; an edge that is not a
circle but whose projection lies on one within that tolerance (a tube's
notch edge seen along the tube) is drawn as arcs that pass through the
ends of their runs. Wherever arcs are still fitted, each passes through
the ends of the run of chords it stands for, so the fitted pieces of one
chain meet without a gap. Such views have `spline` curves where a round
edge is seen at an angle.

### The triangulation follows the view's scale

The quick path's triangulation keeps its lines within 0.02 mm of the
edges on the sheet (`SHEET_DEVIATION`, by its deviation in model
millimetres), and the angle between two of its chords along a round edge
(`ViewSpec::quick_chord_angle`) is 0.2 radians on a view at full size or
larger, that divided by the scale on a reduced one, up to a twelfth of a
turn from 1:3 on: a round edge stays an arc to the fitting of the lines
(a whole circle five points at least, a quarter of one three chords), and
a reduced view triangulates its round faces that are small on the sheet
no more finely than it draws them.

## Lines of a view

### Pens

Lines follow ISO 128's 0.35 series, from one table (`Pen::width` in
`core/model-drawing/src/sheet.rs`) for the PDF and SVG writers and the
application's sheet: visible edges 0.35 mm; dimensions, leaders, tangent
edges and a thread's roots 0.18 mm; hidden edges 0.18 mm dashed, as ISO
128 draws hidden outlines narrow; hatching 0.13 mm; the frame 0.5 mm; the
cutting plane 0.18 mm long dash dotted with its arrows and letter. A
drawing's Line Widths (`edit_drawing`'s `line_widths`,
[Drawing settings](#drawing-settings)) set other widths for the width
classes. The `drawing` query's `pens` give the writers' widths and dashes
in sheet millimetres; the application draws the sheet with them.

### Tangent edges, seams and outlines

A tangent edge is an edge between faces that meet smoothly (normals
within 0.001 rad all along it, a fillet's edges) however the body was
made: the projection finds them on a copy of each body before it
projects, because OCCT's hidden-line removal goes by the continuity
stored on an edge, which edges made by later fillets, booleans and
imports lack. They are drawn thin with the style's `tangent_edges`, and
left out without it. Seams and edges between faces of one surface are
not drawn at all, also where the operation that made them stored them as
smooth edges (a sweep's seams).

On a sheet metal body, the edges across the thickness where a cut's wall
crosses a bend's tangent line count as tangent edges too. The folded sheet
lays a bend's chart on its cylinder by the neutral radius, so a wall
crossing the tangent line at a slant turns there by a few degrees on the
inside and the outside surface (about 10 for a bend of radius t crossed at
45 degrees) where the cut's curve runs on smoothly. The projection finds
these edges by the walls' names, a bend's wall (`sheet_bend_side`) and a
panel's (`sheet_side`) made along one chart curve (`geometry/src/drawing.cpp`,
`sheet_seams`), also through an instance's or a derived component's names,
and encodes them G1 on its copy only, also what a section or a local
section leaves of them. A cut's corner on a tangent line (between two
curves) stays a sharp edge, and the 0.001 rad rule holds for every other
edge. A Sheet Cut across bends, an Extrude cut kept as sheet with walls
square to the sheet, and corner reliefs all make such walls; a Hole that
reaches a bend is an ordinary cut whose round wall has no such edge.

The projection measures the angle between the faces' normals itself
where OCCT's own test finds no tangency: that test compares derivatives
taken in each face's parameters, and takes the boundary of a free-form
fillet running slantwise through them (where two tori meet) for an edge
at an angle. An edge between faces meeting smoothly that OCCT's contour
search takes for a face's outline is drawn as a visible edge only where it
is one, the face's normal square to the view along it (as where a torus
meets a cylinder seen end on). The polygonal projection follows the same
rule chord by chord: a chord of such an edge is drawn as a part of the
outline only where the faces' normal along it comes within the
triangulation's angle of square to the view (where the outline crosses
the edge, or runs along it up to a fillet's tip; where a fillet's normal
next to its tip points elsewhere than its neighbour's, the neighbour's
counts).

The other way round, a seam or an edge between faces meeting smoothly
that lies on a face's outline (the face's normal square to the view all
along it, within 0.0001) is drawn as the outline it is where the contour
search left it out and no outline found inside the faces runs along it: a
shaft whose round face is split in two halves along its length (as many
imported bodies are), or whose seam lies on its outline, keeps its
outline lines. The polygonal projection does the same chord by chord: a
chord of such an edge along which the faces' normal is square to the
view (within about half a degree) is drawn as the outline, so the outer
contour reaches the tip where a fillet runs out to a point on the outline
(the crotch of a Y tube seen from the side), also without tangent edges.

The polygonal projection never hides a piece of the outer contour: a
hidden piece of a sharp or outline line between two seen lines is drawn
seen where lines along the view just beside its ends and middle, all on
one side (twice the triangulation's deviation), meet no face of the
bodies, as only beyond the outer contour; a hidden line that only comes
near the contour (a tube's bottom circle past the point where it touches
the tube's outline) stays hidden. The hidden-line algorithm tests a
segment against the plane of every triangle in front of it but those it
is a side of, so where the outline runs over a smooth edge onto the next
face (from a tube onto the fillet between two tubes, in a Y tube's
isometric view), the next face's triangles would hide short pieces of it;
this rule keeps the outer contour whole.

### Details smaller than the pen

Lines closer than twice the visible line's width (0.7 mm on the sheet,
ISO 128-20's least spacing) merge into a blot, so a view is drawn
simplified at its scale (`core/model-drawing/src/convention.rs`,
`simplified`). A fillet or chamfer whose size on the sheet is below
0.7 mm (an arc of a smaller radius, the polyline or short lines a
triangulation made of it, a chamfer's shorter line, between two other
edges) is drawn as a sharp corner: it is left out with the tangent edges
that end at it and reach no farther than it does (seen end on), and the
edges on either side are extended to where they meet. A tangent edge that
runs on from it along the view stays (a frame's rounded tubes in an
oblique view keep the tangent edges along them), and it reaches the
corner: its end there moves onto the corner, and every point of it (all
its pieces joined end to end, up to an arc among them, which stays as it
is) by less the farther along it lies, down to nothing at its other end;
a straight line stays straight, and one running on from such a corner at
each end is moved onto both.

A tangent edge that lies within 0.7 mm of other edges all along is left
out, and so is any edge shorter than its pen is wide. The tangent edges
that run on from such a sharp corner are drawn once where they lie within
0.7 mm of other tangent edges all along (the two of a rounding smaller
than that, seen from an angle): the longest of them are kept first, and
one goes where it lies that close to tangent edges kept, a seen one by
seen ones only. Other tangent edges close to one another all stay (a
fillet's two where it runs out to a point). A tangent edge is left out
whole, every piece the projection made of it (the lines and arcs fitted to
a triangulation) within 0.7 mm of an edge, or not at all, and only by a
seen sharp edge or outline when it is seen: a hidden line never takes a
seen tangent edge's place. A short edge stays where it and the short
edges it joins end to end are together longer than the pen is wide (the
outer contour drawn in short pieces where it runs onto a fillet). This
works on the projected lines, so the exact and the triangulated views
alike; what a click picks on a view is the view's own edges.

Tests: `core/model-drawing/src/convention_tests.rs` (the line set,
details smaller than the pen, threads) and the ctest
`cli.drawing_frame_tangent_lines` (a frame of rounded tubes at 1:20 and
1:5, its trace, SVG and PDF: the tangent lines reach the drawn corners).

### Threads by convention

Threads are drawn by ISO 6410 (`convention::with_threads`): every thread
the `threads` query lists on a body a view shows, modelled or cosmetic (a
hole or a shaft with a thread's designation and no flanks), is drawn by
convention instead of its geometry. In a view across its axis the crests
(an external thread's major diameter, an internal one's minor) are drawn
with the visible pen, the roots with the narrow one, and the thread's end
with a visible line across the major diameter where no face ends it;
looking along its axis the crest circle is drawn whole and the root circle
as a narrow three-quarter arc (open at the upper right). The thread's own
lines (crests, helices, flanks, the curves where its end chamfers cut
them) are left out; the faces' edges across the thread stay (its end
faces, a groove's), and in a pictorial view the circles about its axis.

Only lines on the thread's own surface are left out, not everything of
the threaded body that its outline covers: across the axis, a straight
line goes when both its ends lie on a crest's or a root's radius on one
side of the axis, and a curve when it runs like a helix (it turns back
across the axis only on the thread's outline, between the root's and the
crest's radius, and in a view square to the axis runs one way along it);
curves that lie on one circle and together go a quarter of the way round
or more (a cross hole's edge, in pieces where the thread's faces cut it)
stay. In a triangulated view, which gives a helix as straight pieces and
arcs, a straight piece goes when it starts on a crest's or a root's radius
or continues the thread's lines end to end. Looking along the axis,
circles (and the spirals where an end chamfer cuts the flanks) from the
root's radius to the crest's go, and an external thread's end chamfer
circle a thread's depth inside the minor diameter; a narrower bore below
a tapped hole and a flat's chord stay. So a cross hole, a socket, a flat
or a keyway on the threaded body is drawn as the kernel drew it.

Only the threaded body's own lines are left out and replaced: the
kernel's projection records each line's body (`ViewEdge::source`, the
index of the shape among those projected; OCCT's hidden-line removal is
asked for each shape's lines on their own), so every other body's lines
(a nut's bore and faces, a pin in front of the thread) stay as the kernel
drew them. Each part of the convention's lines takes, along the axis, the
visibility the kernel's hidden-line removal gave the lines it replaces,
so where a nut, a wall or another body hides the thread its lines are
hidden (dashed when the view shows hidden edges, else left out); end on,
the crest and root circles each take that of the lines near them. A view
at an angle to the axis (isometric; ISO 6410 has no pictorial
representation, so the simplified one ISO 128 allows there) draws the
thread on its cylinder the same way: the crests' outlines wide, the
roots' narrow, and where no face ends it the thread's end as the half of
its crest circle the eye sees. A taper pipe thread (the query's `taper`)
is drawn with its crest and root lines following the taper from the
diameters where it starts: an external one widens away from its narrow
end, an internal one narrows away from its mouth (which end, from the
lines it replaces, else from the face that ends it); end on, its circles
are those where it starts.

### Hidden edges in isometric views

An isometric drawing view draws its hidden edges with the hidden pen
(`hidden`, dashed) when its Hidden Edges is on, as the other views do. A
view is isometric (`DrawingSheet::isometric`) when its eye is one of the
four isometric views' however it is turned on the sheet, or when it is
projected from a corner of its parent (`side` `above_right` and the
others); a detail of one is too. A section view, and a detail of one,
draws no hidden edges: its `no_hidden_lines` is `"section"`; an isometric
view's is null, its style decides.

An isometric view's Hidden Edges is its own, never its parent's, and it
starts off:

- A view's `style` is its own or its parent's; for an isometric view,
  `hidden_lines` comes only from its own style (a detail's chain down to
  the view it enlarges), so a corner view projected from a front view
  with Hidden Edges on starts without them.
- `add_drawing_view` and `edit_drawing_view` with a `style` whose
  `hidden_lines` is true on an isometric view mark the view
  (`isometric_hidden_lines: true` in the design file, written only then);
  only a marked isometric view draws hidden edges. The `drawing` query's
  `style` of an unmarked isometric view has `hidden_lines` off.
- A drawing laid out by `add_drawing` with a `layout` (and
  `export_drawing` without a kept drawing) gives its isometric view no
  hidden edges, whatever the layout's `hidden_lines`.
- A design file without the mark reads an isometric view saved with
  `hidden_lines` on in its style with it off, and saves it so again.
  Turning it on in the view's panel or menu marks it.

A view of an explode view projects each part at its explode place, so its
hidden edges are drawn there; the trail lines are drawn after the
projection with their own phantom pen. The sheet, File › Print and the
PDF, SVG, DXF and DWG exports draw the same lines.

Code: `core/model/src/drawing/def.rs` (`DrawingSheet::style`,
`DrawingSheet::isometric`, `DrawingSheet::mark_isometric_hidden_lines`,
`no_hidden_lines`, `DrawingView::isometric_hidden_lines`),
`core/model-api/src/drawings.rs` (`add_drawing_view`,
`edit_drawing_view`), `core/model-api/src/drawing.rs` (a layout's views),
`app/drawings/DrawingWorkspace.cpp` (`noHiddenLinesReason`). Tests:
`mitcad-model-tests-drawing` (`isometric_hidden_4116_tests`: a hollow
box's isometric view with Hidden Edges on draws the cavity's edges with
the hidden pen and none when off; a section view none whatever its style;
a corner view of a parent with Hidden Edges on and a laid out isometric
view start off; an isometric view of a file without the mark is read off,
drawn without hidden edges and saved so) and
the UI test `ui-drawing-isometric-hidden-edges` (the switch enabled for an
isometric view and drawing the hidden pen, disabled for a section view, in
the Docked and the Floating layout).

### Hidden and tangent edges per body

A view keeps choices of its own per body or occurrence: whether the hidden
lines and the tangent lines of one body (where an occurrence places it), or
of every body an occurrence places, are drawn, whatever the view's Hidden
Edges and Tangent Edges say. The application sends them from the Hidden
and Tangent columns of the view's Shows list.

| Command | Fields | Result |
|---|---|---|
| `edit_drawing_body_edges` | `drawing`, `view`; what: `body` (`F6.b0`) with the `occurrence` path that places it, or an `occurrence` alone (every body it places); `hidden`, `tangent`: true draws them, false not, null follows the view again, a field left out stays as it is; or `reset: true` (Use View Style: the choice removed, an occurrence's with those of the bodies and occurrences within it) | `drawing`, `view`, `body_edges` (the view's choices as kept); undo step `Edit hidden and tangent edges in view 1 of Drawing1` or `Use view style in view 1 of Drawing1`; nothing changed, no step |

```json
{"cmd": "edit_drawing_body_edges", "drawing": "D1", "view": 1, "body": "F6.b0", "occurrence": "O2", "hidden": true}
→ {"drawing": "D1", "view": 1, "body_edges": [{"body": "F6.b0", "occurrence": "O2", "hidden": true}]}
{"cmd": "edit_drawing_body_edges", "drawing": "D1", "view": 1, "occurrence": "O3", "tangent": false}
{"cmd": "edit_drawing_body_edges", "drawing": "D1", "view": 1, "body": "F6.b0", "occurrence": "O2", "hidden": null}
{"cmd": "edit_drawing_body_edges", "drawing": "D1", "view": 1, "occurrence": "O3", "reset": true}
```

- **Which choice counts.** A body's choice wins over its occurrence's, a
  deeper occurrence's over the one it lies in (as Edit Line's styles rank,
  [Line styles in drawing views](#line-styles-in-drawing-views)). A body
  without a choice follows the view's Hidden Edges and Tangent Edges, an
  isometric view's with its rule ([Hidden edges in isometric
  views](#hidden-edges-in-isometric-views)). A section view, and a detail
  of one, draws no hidden lines of any body. A projected, section or
  detail view that takes its parent's style follows its parent's choices;
  one with a style of its own has its own.
- **An occurrence's choice holds for all of it:** giving `hidden` or
  `tangent` for an occurrence clears the same field of the bodies and
  occurrences within it (the Shows list's occurrence box). A choice left
  choosing nothing goes.
- **Kept** in the view in the design file; the `drawing` query gives them
  as the view's `body_edges`.
- **Refused:**
  - a cut sheet ("… is a cut sheet: its parts are drawn as cut lines");
  - a view that takes its parent's style ("the view takes its parent's
    style: choose its hidden and tangent edges in the parent view");
  - neither `body` nor `occurrence` ("a choice of hidden and tangent edges
    names a body or an occurrence");
  - `reset` with `hidden` or `tangent` ("a reset takes no hidden or
    tangent: the view's own come back");
  - neither `hidden`, `tangent` nor `reset` ("give hidden or tangent, or
    reset the choice");
  - a body or occurrence the view does not show ("the view does not show
    …", the ids in the detail).
- **Drawing.** The view is projected with hidden (tangent) lines when any
  body it shows wants them, so every body it shows still hides the others'
  lines (a rib's hidden lines behind a plate stay hidden where the plate
  covers them, as hidden lines). Then each body keeps its hidden lines and
  its tangent lines (seen or hidden) only where it wants them
  (`BodyLines` in `core/model-drawing/src/compose.rs`). This comes after
  the thread conventions, trail lines and weld beads are added and before
  a detail's circle or a break cuts the lines. A line of no known body (a
  weld bead's outline) follows the view's own switches. The sheet, File ›
  Print and the PDF, SVG, DXF and DWG exports draw these lines. A view
  without choices is projected by its own switches alone.
- **Picks** take a hidden or tangent line only where the view draws it for
  its body ([What a click takes](#what-a-click-takes)): the pick list's
  *Hidden edge of …* and *Tangent edge of …* follow each body's choice.
  Automatic centre marks on hidden circles and axes come only for bodies
  whose hidden lines are drawn.
- **Shading** does not depend on them: the shading's cache key leaves out
  the view's hidden and tangent switches and these choices, so changing
  them shades nothing anew ([Shaded drawing views](#shaded-drawing-views)).

Code: `BodyEdges`, `DrawingSheet::body_edges` and
`DrawingSheet::body_lines` in `core/model/src/drawing/def.rs`;
`core/model-api/src/drawing_body_edges.rs`; `DrawingsOps::evaluate_views`
in `core/model-api/src/drawings.rs`; `PlacedView::draws_hidden` and
`draws_tangent` in `core/model-drawing/src/compose.rs`, which the picks
and the centre marks (`core/model-api/src/drawing_annotations.rs`) read.
Tests: `core/model-tests/drawing/src/body_edges_5158_tests.rs`.

## Line styles in drawing views

A view of a drawing can draw the visible lines of one projected edge, of
one body, or of every body a component's occurrence places with a width
and a pattern of its own (ISO 128-3: an adjacent part as a long dash
double dotted line, an edge to stand out), in that view only
(`core/model/src/drawing/def.rs` `LineStyle`, `api/drawing_lines.rs`,
`core/model-drawing/src/compose.rs` `LinePens`).

| Command | Fields | Result |
|---|---|---|
| `edit_drawing_line` | `drawing`, `view`; what: `body`, `occurrence`, `edge` (as a pick names them: an edge of a body by its topological name, a body alone, or an `occurrence` alone: every body it and its occurrences place), or `at` (a sheet point on the view: the edge a click there picks, `drawing_pick`'s `"want": "edge"`) with `of` (`edge` (default), `body`, `component`: the occurrence that places the picked body); `width` (`thin`, `thick`, `extra_thick`) and `pattern` (`continuous`, `dashed`, `chain`, `phantom`), `shown` (false: its lines left out of the view) and `color` (`auto`, `red`, `yellow`, `green`, `cyan`, `blue`, `magenta`, `gray`), one or more (a new choice starts as its lines are drawn: as its body's or occurrence's choice, else wide, continuous, the sheet's ink and shown; an existing one keeps what is not given); or `reset: true` (of a body or an occurrence it also draws again the lines of its edges left out); instead of `at` or the names, `edges`: several edges, each `{"body", "occurrence", "edge"}`, given the same choice | `drawing`, `view`, `line` (the choice as kept, null after a reset), with `edges` `lines` (each one's); one undo step `Edit line in view 1 of Drawing1` or `Reset line in view 1 of Drawing1` (`Edit lines …`, `Reset lines …` with `edges`; `Hide edge …`, `Show edge …` when edges are given `shown` alone: [Hide one edge of a view](#hide-one-edge-of-a-view)); a reset of what has no choice changes nothing |

```json
{"cmd": "edit_drawing_line", "drawing": "D1", "view": 1, "body": "F2.b0",
 "edge": "E{F2:end(r{…})|F2:side(c1[c4,c2])}", "width": "thick", "pattern": "phantom"}
```

**The long dash double dotted pattern.** Every pattern choice takes
`phantom` (ISO 128 type 05, the phantom line: 12, 1.5, 0.5, 1.5, 0.5,
1.5 mm), the lines and arcs drawn by hand too (`add_drawing_annotation`,
`edit_drawing_annotation`;
[Lines, arcs, texts and centre patterns](#lines-arcs-texts-and-centre-patterns)),
written as `width` and `pattern` in files. Pens of the `drawing` query:
`phantom`, `phantom_thick`, `phantom_extra_thick`.

**What wins.** An edge's choice wins over its body's, a body's over its
occurrence's, and a deeper occurrence's over the one it lies in. A body
is named where `occurrence` places it (a path from the drawing's
component; its own placement when left out), as a pick's is. Only the
visible lines change width, pattern and color: hidden lines keep the
view's dashes and ink. `shown: false` leaves what it names out of the
view, its visible and its hidden lines
([Hidden lines and center marks](#hidden-lines-and-center-marks)).
A view's choices are its own: its projected, section and detail views do
not take them.

**Following the model.** An edge is kept by its body and its topological
name. When the view is drawn the edge is found again by its name
(`Kernel::edge_geometry`), seen as the view sees it (a line, or a circle
or an arc end on or from the side; another curve by the points along it,
within 0.02 mm more, so a closed one and each visible piece of one too),
and its body's projected lines that lie on it (within
0.001 mm, or the view's deflection when it is projected from a
triangulation) take its pen: the kernel's hidden-line removal keeps no
edge names. So the choice
follows the edge when the model changes. A choice whose edge is gone, or
whose body or occurrence the view does not show, is kept and is a
warning of the view (`the edge E{…} of F2.b0 is gone: its line style is
kept`, `the view no longer shows the body F4.b0: its line style is
kept`; the sheet's `view 1: …`), but for an edge only hidden
([Hide one edge of a view](#hide-one-edge-of-a-view)).

**The query, files and exports.** The `drawing` query's view gives
`lines`, its choices in their file form (`body`, `occurrence`, `edge`,
`width`, `pattern`); `drawing_pick` takes `"want": "edge"` (an edge,
whole, whatever its curve; one the view sees as no line, no circle and no
arc is picked along the curve drawn, `seen` `curve`, its `items`
`polyline`s with `closed`). Files: a view's `lines`, left out when empty;
a component's copied drawing maps their bodies, occurrences and edges,
and an occurrence moved to another parent takes their paths along, as
annotations' picks. The sheet, the PDF and SVG files and print draw a
chosen line with its width's line width and its pattern's dashes. A DXF
file's pen layers carry their line types and weights: `DASHED`, `CHAIN`
and `PHANTOM` defined in the `LTYPE` table with their dashes (scaled with
an inch file) on the dashed, long dash dotted and long dash double dotted
layers (`PHANTOM`, `PHANTOM_THICK`, `PHANTOM_EXTRA_THICK` for the phantom
pens), `CONTINUOUS` on the others, and each layer's weight the pen's width
in hundredths of a millimetre (group 370: 13, 18, 35, 50, 70);
`mitcad_dxf` writes and reads `Linetype` and `Layer::lineweight`. A DWG
file's layers carry the same: each layer's weight (the flags' line weight
index, the default only for a layer without one), the drawing's own line
types with their dashes in the `LTYPE` table and each layer pointing at
its line type. Both files turn line weight display on (`$LWDISPLAY` 1 in
an R2000 DXF, the header flag in the DWG), so the weights show when the
file is opened.

Refused: `at` together with `body`, `occurrence` or `edge`; `of` without
`at`; no edge at `at`; `of` `component` for a body in no component of
the view; an edge without its body; neither a body nor an occurrence; a
body, occurrence or edge the view does not show or the body has not; no
width, pattern, color or `shown` (and no reset); any of them with
`reset`; a color that is not one of those listed; `edges` together with
`at`, `of`, `body`, `occurrence` or `edge`; a cut sheet.

The application: Edit Line… in a projected edge's menu (app/COMMANDS.md,
"Drawings"). Tests: `core/model-tests/drawing-views/src/line_style_tests.rs`
(mock kernel: an edge's lines following its edge when the model changes;
a body's lines and the edge's choice winning; a click's edge, its body,
the refusals; the ranks of occurrences; the file and undo; the SVG, PDF
and DXF exports with the DXF line types and weights),
`core/dxf/tests/files/write.rs` (line types and weights written and read
back, scaled, R12), `app/tests/drawing_tools.cpp` (the patterns, the
command and the log line), `tools/ui-drawing-edge-line-test.sh` on the shared
steps `tools/ui-scripts/drawing-edge-line.mitcad-ui`.

## Shaded drawing views

A view's style takes `shaded`: the view fills the faces under its lines
from the kernel's triangles. Base, projected and auxiliary views, a detail
of one, several bodies or components in one view and local sections can
be shaded; a cross-section never is.

### The bodies' colours and light

A shaded view paints each body in its display colour, as the 3D view
does (`Document::body_display_colors`, shared with `model_render`): the
appearance's display colour, else the colour its import gave it, else the
neutral body colour; a face with an appearance of its own in that one's.
A Flat Pattern view paints the blank in its body's colour. The faces are
meshed with the surface's normals at their corners (`Kernel::face_meshes`,
each face its own corners, 0.1 mm and 0.2 rad), and each triangle is lit
by how squarely the surface faces the eye at its corners, interpolated
linearly across it: a curved face shades smoothly across its triangles
and an edge between two faces stays sharp. The light is affine in that
facing, so each triangle is painted exactly by a linear gradient of two
colours (`mitcad_model_drawing::shade`): the sheet's `shade` items carry
it (`{"shade": points, "from", "to", "colors"}`: `colors[0]` at `from`,
`colors[1]` at `to`, sRGB 0–1), the application paints it with a gradient
brush, the SVG with a `<linearGradient>` per face (a face of one colour
without one), the PDF with one triangle mesh shading (type 4) per run of
faces, each corner in its colour. The sheet and the SVG outline each face
in its own paint, a hair wide, so that no seam of the paper shows between
neighbours; the view's lines are drawn over the faces. The shading is kept
in the projection cache by the bodies' shapes, placements, the view and
their colours: a new appearance shades the view anew when the sheet is
drawn again. A view without `shaded` draws its lines only.

Code: `core/model-drawing/src/shade.rs`, `core/model-api/src/drawings.rs`
(`shaded`), `core/model-drawing/src/{compose,svg,pdf}.rs`,
`core/model/src/preview.rs` (`body_display_colors`),
`app/drawings/DrawingSheetView.cpp`. Tests: `shade.rs`'s unit tests (each
corner its own light, one colour for a flat triangle), `svg_tests.rs` and
`pdf.rs`'s tests (the gradient and the mesh with its corners' colours),
`core/model-tests/drawing` (`shaded_color_tests.rs`: two bodies of
different appearances apart, a new appearance shown, the default look
neutral, an unshaded view without faces).

### The nearest face in front

A shaded view paints at each point the face nearest the eye there. Its
faces' triangles turned to the eye are painted one over another as vector
polygons (the sheet, the SVG and the PDF paint them in order), in an
order worked out from where they overlap on paper:

- **Pairs compared where they overlap.** Two triangles whose outlines on
  paper overlap are compared over their common part; the one nearer the
  eye there is painted after the other, so a long thin triangle (a
  fillet's strip) in front of a small one whose middle lies nearer (a
  hole's wall behind it) stays in front.
- **Faces that pass through each other** (two bodies that overlap) are
  split along the line where they cross, so each part is in front or
  behind.
- **A circle of three or more** triangles each in front of the next is
  broken by painting the farthest one left and cutting what it hides away
  from those still waiting behind it.

Each polygon (a triangle or a convex piece of one) keeps its triangle's
gradient and light, so the sheet's `shade` items, the SVG's polygons and
the PDF's mesh shading are made of them; a view without overlapping faces
paints its triangles whole, the farthest first. The order changes nothing
else: the Edges option and the strokes, unshaded views, the DXF and the
DWG, and a view's box, picks and annotations do not depend on it. The
shading's cache key is `drawing-shade-v3`; it leaves out the view's
Hidden Edges and Tangent Edges and its [per-body
choices](#hidden-and-tangent-edges-per-body), which change nothing of the
faces, so changing them shades nothing anew.

| Query | Fields | Result |
|---|---|---|
| `drawing_shading_check` | `drawing`, `sheet` (0), `view` (every shaded view of the sheet when left out), `samples` (1 to 4000, 400: sample points along the longer side of each view's faces) | `views` (each `view`, `triangles`, `polygons`, `samples`, `hidden_shown`, `unpainted`, `worst`), `errors` (by view: why a view chosen could not be drawn) |

`drawing_shading_check` tells whether a sheet's shaded views show the
nearest face, for tests and for a report on a view that looks wrong. Each
shaded view is drawn as the sheet draws it and its triangles are sampled
on that grid: at each point inside a triangle, whether the polygon painted
last there is of the nearest triangle. Points on a triangle's edge are
left out.

```json
{"query": "drawing_shading_check", "drawing": "Drawing1", "view": 5, "samples": 400}
```

```json
{"views": [{"view": 5, "triangles": 41210, "polygons": 41380, "samples": 96012,
            "hidden_shown": 0, "unpainted": 0, "worst": 0.0}],
 "errors": {}}
```

`triangles` are those turned to the eye (the pieces a section leaves of
one, where it cuts it, count each), `polygons` those painted (more
where some were cut in pieces, fewer where a hidden one was cut away
whole), `hidden_shown` the sample points where a triangle behind the
nearest one is painted last, `worst` the most by which it lies behind
(view millimetres), `unpainted` the points no polygon paints.

Code: `core/model-drawing/src/shade_order.rs` (`visible`, `check`),
`core/model-api/src/drawings.rs` (`shaded`, `shade_facets`,
`shading_check_json`). Tests: `shade_order_5141_tests.rs` in
`core/model-drawing` (a fillet's strip in front of a wall whose middle is
nearer, three triangles in a circle and two that pass through each other,
each shown wrong when painted by their middles' depths; triangles apart
kept whole and in order, flush faces painted once each), the mock
kernel's `core/model-tests/drawing/src/shaded_order_5141_tests.rs` (a
plate with a counterbored hole beside its filleted edge, which painting by
the middles' depths draws with the hole's surfaces over the fillet,
checked right with Edges on and off and in a detail; a block hidden under
a slab, none of its polygons shown on the sheet) and
`cli.drawing_shaded_order_reported` (a reported design's isometric view:
checked right with Edges on and off, the sheet, the SVG and the PDF
painting its faces).

### Shaded views without their edges

A view's style takes `edges` (Edges in the application): whether a shaded
view draws its projected model strokes over its faces. It is true unless
given, and written in the file only when false, so a file without it
reads with it on.

```json
{"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
 "style": {"shaded": true, "tangent_edges": false, "edges": false}}
```

- **Where it applies.** Only where the view is shaded
  (`ViewStyle::draws_edges`): an unshaded view, and a cross-section, which
  is never shaded, draw their lines whatever `edges` says. A detail and
  the views that take their parent's style take its `edges` with the rest
  of it.
- **What goes.** Off, the view's sharp edges, outlines (hole rims, the
  silhouettes of round faces), tangent edges, hidden edges and thread
  roots are left off the sheet: the `drawing` query's view group, the PDF,
  the SVG and the print (which prints the SVG) show the shaded faces
  alone. What the drawing adds over the view stays: a section's hatching,
  a local section's boundary, an explode's trail lines, a Flat Pattern's
  bend lines, break lines, labels, the section lines and detail circles
  drawn on it, dimensions and the other annotations.
- **What stays.** The projection is made with the style's `hidden_lines`
  and `tangent_edges` (kept as they were set) whatever `edges` says: the
  view's box, its picks and its annotations' references to its edges do
  not depend on it. `edges` true again draws the strokes.
- **DXF and DWG.** `export_drawing` to `.dxf` or `.dwg`, which hold no
  shading, writes the strokes in the view's line work as with `edges` on
  (`Composed::kept_strokes`, `Composed::line_work_sheet`).

A view of a linked design's drawing placed on a sheet
([Linked drawing views](#linked-drawing-views)) whose view in that design
is shaded with `edges` false shows its faces alone on the sheet, in the
PDF, the SVG and the print, as there; `export_drawing` to `.dxf` or
`.dwg` writes its projected strokes in the line work as with `edges` on,
as for a view of the design's own bodies. The linked design's sheet keeps
the strokes it left off (`Composed::kept_strokes`); they travel with what
is drawn there (`LinkedDrawn::kept_strokes`), move with the view to its
place under its group's id `L<id>` (`placed_kept_strokes`) and join the
sheet's own, which `Composed::line_work_sheet` puts back for the two
formats. A Base View of this design that shows a linked component is
drawn as the design's own views are.

Model: `core/model/src/drawing/def.rs` (`ViewStyle::edges`,
`ViewStyle::draws_edges`), `core/model-api/src/drawings.rs`
(`PlacedView::edges` set where the view is shaded; `draw_sheet`),
`core/model-drawing/src/compose.rs` (`render`, `model_stroke`,
`KeptStrokes`), `core/model-api/src/drawing.rs` (the DXF and DWG export),
`core/model-drawing/src/lib.rs` (`LinkedDrawn::kept_strokes`),
`core/model-api/src/drawing_linked.rs` (`draw_in_source`,
`placed_kept_strokes`). App: `app/drawings/DrawingTools.cpp` (Base View's
Edges option, `viewEdit`), `app/drawings/DrawingWorkspace.cpp` (the view
panel's and the view menu's Edges, offered where the view is shaded; Base
View's Edges following its Shaded). Tests:
`core/model-tests/drawing/src/shaded_edges_4621_tests.rs` (a shaded
isometric view of a plate with its hidden and tangent edges off: no
strokes with Edges off, its box kept, its tangent edges' setting kept, the
strokes back with Edges on; the other view as it was; an unshaded view's
lines whatever its Edges; saved and reopened per view, a file without the
field read with Edges on; the SVG without the view's strokes, a smaller
PDF, the DXF's line work the same),
`core/model-tests/drawing/src/linked_shaded_edges_4720_tests.rs` (a linked
design's shaded isometric view placed on an assembly sheet, and the
assembly's own Base View of the linked component: Edges off leaves no
strokes in the view's group, fewer in the SVG and a smaller PDF, the same
DXF entities and DWG entity count as with Edges on),
`drawing_linked.rs`'s `its_groups_move_to_its_place_with_its_id` and
`app/tests/drawing_tools.cpp` (Base View's command and `viewEdit` with
Edges).

### Shaded areas sent once

A shaded view of a large assembly (hardware with modelled threads) has
hundreds of thousands of shaded areas (`shade` items), and the answer of
such a sheet can exceed the MCP server's 8 MiB response limit
(`response_too_large`; `geometry: false` answers the sheet without its
items). The `drawing` query answers every item to whoever asks without
the two fields below; an asker that keeps the shaded areas it was sent
(the application) asks with them:

- `known_shading`: an object of view group ids, each with the `shade_key`
  of the shaded areas it holds of that group. Given (an empty object
  too), each group that starts with shaded areas (a shaded view's group:
  its areas under its lines) says `shade_key`, a 128-bit key of those
  areas' points and paints in hex, and `shade_count`, how many there are.
  A group whose key is the one held comes without them
  (`shades_kept: true`), its other items as they are. The key changes
  with anything that changes an area: the bodies' shapes, placements,
  explode, the view's direction, scale, place, breaks, detail circle,
  style and the bodies' colours. An annotation's edit, its undo and a
  style change of another view keep it.
- `shade_limit` (with `cached`): a sheet that would send more shaded
  areas than this (those not held) is not drawn: the answer says
  `uncached` with `shaded_areas`, their number, so that the application
  reads it in a job of its own, as a sheet the kernel has to project.
  Without `known_shading` there is no limit.

Drawing the sheet from the projection cache shares the cache's areas with
the view unless breaks cut them (`PlacedView::shading` is an `Arc`); they
are not copied.

### A dragged balloon's preview

`drawing_snap` of a balloon's drag (`edit_drawing_annotation` with its
`move`) answers its `preview` as for a dimension or a hole callout: the
balloon's group where the drag puts it (its circle with its number, the
row's of the sheet's first parts list that lists its pick, its own view's
lists first, `?` when none does, and its leader from its anchor) and its
box. Off the grid the drag is not snapped (`snapped: false`, `move` as
given, its `text_offset`); on the grid it is snapped, with the preview.

Code of the two: `core/model-api/src/drawings.rs` (`DrawingQuery`,
`drawing_json`, `groups_json_known`, `shade_runs`, `unsent_shading`,
`shade_key`), `core/model-api/src/drawing_spacing.rs` (`snap_moved`,
`balloon_preview`), `core/model-api/src/drawing_annotations.rs`
(`dragged_balloon`), `core/model-drawing/src/compose.rs`
(`PlacedView::shading`). Tests: `core/model-tests/drawing-views`
(`shaded_reuse_4558_tests.rs`: the areas left out while held and through a
balloon's move and its undo, sent again with a new appearance and a moved
view, no key without shading; a cached sheet past its limit left to a job,
drawn when held; a balloon's preview with its number moved and its leader
from its anchor, drawn so at the drop). The application's side:
`app/COMMANDS-2.md`, "Shaded assembly sheets kept responsive".

## Welds on drawing views

The [Weld](solid-features.md#weld) feature follows joint edges of any
curve, drawing views draw its cosmetic beads, and it welds members of two
components placed by occurrences.

- **Along curves.** A joint edge neither straight nor circular (a spline,
  an ellipse, a curve the kernel stores another way) is welded as the
  others are: the weld reads the edge at points along its length, at most
  1 mm apart (between 16 and 1000 of them; the kernel's points and
  tangents there), finds the parts' faces and their normals along it from
  them, and sweeps its section along the edge's own curve, keeping its
  angle to the edge without twisting about it (a solid bead; an
  intermittent weld's each weld is the section swept from its start along
  the curve for its length). Its `length` is the edge's as the kernel
  measures it; a solid bead's `volume` the kernel's, a cosmetic one's its
  section along the way its centroid goes. A cosmetic bead's curves are
  the edge's own curve for a weld along the whole edge, the lines between
  the points read for an intermittent weld's pieces. An edge whose points
  or curve the kernel cannot give is refused ("the weld cannot follow the
  joint edge's curve"); straight and circular edges are welded along
  their lines and circles.
- **Cosmetic beads on drawing views.** A cosmetic bead has no body for
  the view to project, so the weld keeps its outline (`feature_inputs`'
  `weld.bead`: polylines in the first part's coordinates: each corner of a
  weld's section carried along it, but the corner on the joint edge, which
  is the part's own edge, and those the bead itself covers; the highest place
  of a convex face; the section at each end of a weld, not where a
  corner's wrap goes on or the weld closes round; the corners' wraps; the
  spots' circles), and every view that shows the first part draws it,
  placed as that part is: with the visible pen where it is seen, dashed
  where the parts hide it (only in a view that shows hidden lines), and
  not at all where a section view cuts it away: its lines end exactly there
  (on a first part left whole in the section it is drawn whole, unless the
  section takes all of that part away). A piece of a line (1 mm on
  the sheet at most) is hidden when the segment from its middle towards
  the eye crosses a shown body's faces (a toe lying on a face that faces
  the eye is seen). A weld whose first part is of another component is
  drawn where the view shows that part through the occurrences its link
  names below the weld's component. Solid beads are drawn as the bodies
  they are.
- **Between occurrences.** A weld in the root between members that are
  bodies of components placed by occurrences, read through `links`, welds
  where the occurrences place them and is made again when an occurrence
  moves (its welds' places follow; moved off the other member, it fails
  in words).

Code: `core/model/src/features/weld.rs` (`CurvePath`, `curve_path`,
`piece_outline`, `wrap_outline`, `WeldRuns::bead`),
`core/model-api/src/drawing_weld_beads.rs` (the outline placed in a view,
its visibility), `core/model-api/src/drawings.rs` (where a view draws it).
Tests: `core.model` (`weld.rs`'s unit tests: a curved path through its
points and its turn, a cosmetic fillet's way and outline along a curve, a
corner's wrap drawn), `core/model-tests/parts` (`weld_tests.rs`: a
cosmetic bead's outline; a weld between members of two occurrences
following the moved one), `core/model-tests/drawing-views`
(`weld_bead_tests.rs`: a cosmetic bead on a front view, hidden from the
back, cut by a limited section; `section_beads_7008_tests.rs`: beads, weld
symbols and a model's dimension on a body left whole in each kind of
section), `cli.weld` (a fillet along a spline edge with OCCT: its length
within 0.001 mm, its volume solid, cosmetic and intermittent).

## Exporting drawings

`export_drawing` (`api/drawing.rs`, `crate::drawing`) writes the bodies at
the marker as a drawing on a sheet, or a drawing kept in the design as it
is (`drawing`), as a PDF, SVG, DXF or DWG file. Without `drawing` it
draws orthographic views with hidden lines removed, the overall sizes of
the views, the diameters of round holes, a hole table with their threads
and a title block. The views come from the kernel (`Kernel::project_view`,
[How views are projected](#how-views-are-projected)), the holes from
`Kernel::round_holes`, their threads from the `threads` query; the lines
are drawn as [Lines of a view](#lines-of-a-view) says.

```json
{"cmd":"export_drawing","path":"plate.pdf","bodies":["F2.b0"],
 "sheet":"A3","orientation":"landscape","scale":"fit","projection":"third_angle",
 "views":["front","top","right","iso"],"hidden_lines":true,
 "section":{"analysis":"Section1"},"title":"Plate","date":"2026-10-20"}
```

| Field | Default | What |
|---|---|---|
| `path` | | the file; its extension (`.pdf`, `.svg`, `.dxf`, `.dwg`) gives the format |
| `format` | by the extension | `pdf`, `svg`, `dxf` or `dwg` |
| `bodies` | the shown bodies | uids or names; each where the design shows it (every placement of a component's body) |
| `sheet` | `A4` | `A4` … `A0` (ISO 216), `ANSI_A` … `ANSI_E` |
| `orientation` | `landscape` | or `portrait` |
| `scale` | `fit` | `fit`: the largest ISO 5455 scale (50:1 … 1:1000) at which the views fit ([The scale that fits the sheet](#the-scale-that-fits-the-sheet)); or `"1:2"`, `"2:1"`, a number (paper per model length) |
| `projection` | `third_angle` | or `first_angle` (ISO 5456-2) |
| `views` | `["front","top","right"]` | any of `front` (from -Y), `top` (from +Z), `right` (from +X), `iso` (from the front, right and above); Z is up |
| `section` | none | a section view: `{"analysis": "<Section Analysis>"}` (where it cuts) or `{"origin": [x,y,z], "normal": [x,y,z]}`; what lies on the normal's side goes, the view looks against the normal |
| `hidden_lines` | false | hidden edges dashed (not in the section views; the isometric view is laid out without them, [Hidden edges in isometric views](#hidden-edges-in-isometric-views)) |
| `tangent_edges` | false | edges between faces that meet smoothly, thin |
| `dimensions` | true | the width and height of each orthographic view, and one callout per hole size (`4x Ø6.6 THRU`, `CBORE Ø11 DEPTH 6.8`, a tapped hole by its thread; a thread along part of the wall with its own depth and the drill's size and depth on the line below, `M6x1 10` then `Ø4.92 15`) |
| `sketch_dimensions` | false | the distances, lengths, radii and diameters of the sketches whose plane faces a view square on, in that view; distances from a line and linear diameters only with a tolerance ([which kinds](sketch-constraints.md#tolerances-of-dimensions)) |
| `hole_table` | true | the holes each view shows end on, tagged per view (`A1`, `A2`, … `B1`), with X and Y from the view's lower left corner, size, depth and thread |
| `units` | the design's length unit | the unit of the values (`mm`, `in`, …), and of a DXF file's coordinates: the sheet in that unit of paper ([DXF units](import-export.md)); with `drawing` only the DXF file's unit (each sheet's own, else the design's, when left out) |
| `title` | `Untitled` | the design's name in the title block |
| `date` | today (UTC) | the date in the title block |
| `per_body` | false | a sheet per body: pages of one PDF, or SVG, DXF and DWG files `<name>-2.svg`, … |
| `exact` | true | exact edges; false: from a triangulation (quicker on large bodies). Some bodies are projected from a triangulation either way: [Exact and triangulated views](#exact-and-triangulated-views) |
| `drawing` | none | a drawing kept in the design (`D1` or its name, [Drawings in the design](#drawings-in-the-design)), written as it is: its sheets, views and title blocks; the fields above are then its own and refused, except `title` (where its sheets have none) and `units` (a DXF file's unit) |
| `sheet` | all | with `drawing`: one sheet's index (0 the first) |

Without `drawing` the export lays out a temporary drawing from the fields
above (`api/drawing.rs`, `auto_drawing`: each view a base view in the grid
below, the section a section view without a parent) and draws it as a
kept one is drawn, so the two give the same file; `add_drawing` with
`layout` keeps such a drawing in the design (File › Export Drawing).

**The sheet** (ISO 5457): a frame 20 mm from the left edge and 10 mm from
the others, the title block (ISO 7200) at the bottom right with the
title, the bodies, the scale, the units, the date, the sheet, the
projection method and its symbol; the hole table at the top right. Views
go into a grid by the projection method (third angle: the top view above
the front view, the right view on its right, the isometric view top
right, the section right of the right view; first angle the other way),
aligned with each other, each with room for its dimensions; the views are
centred in what the title block and the table leave. Lines: the
[Pens](#pens). Dimensions after ISO 129 (30° closed filled arrowheads,
text 3.5 mm above the dimension line, reading from below or from the
right); text in Helvetica (sans serif, as ISO 3098).

**Holes.** A hole is coaxial cylindrical faces with the material all
round outside them: the narrowest is its drilled wall, a wider cylinder
or a cone that meets it on the side it opens to its counterbore or
countersink; an end is closed when material lies on the axis within twice
its diameter beyond it. A view shows a hole end on when it looks along
the axis from the side it opens to (a hole open at both ends from either
side).

**Files.** SVG in millimetres (`width="420mm"`), a `<g class="…">` per
group: `view` (`id="view-front"`, `view-top`, `view-right`, `view-iso`,
`view-section`), `dimension`, `sketch-dimension`, `hole-tag`,
`hole-table`, `hole-row` (`id` the tag), `hole-datum`, `section-line`,
`view-label`, `frame`, `title-block`. PDF 1.4, a page per sheet, the
standard Helvetica font in WinAnsi encoding (`Ø`, `°`), uncompressed. DXF
(R2000) in paper of the file's length unit (`units`, else the sheet's,
else the design's: an inch design's sheet in inches of paper, its texts
and dashes scaled with it; `mitcad_model::exchange::dxf_in_unit`), a layer
per kind of line: `VISIBLE`, `HIDDEN`, `THIN`, `HATCH`, `SECTION_LINE`,
`FRAME`, `EXTRA_THICK` (lines and arcs drawn with the `extra_thick` pen),
lines and arcs drawn by hand with a width and a pattern that has no layer
of those on `HIDDEN_THICK` (`thick` and `dashed`), `HIDDEN_EXTRA_THICK`
(`extra_thick` and `dashed`), `SECTION_LINE_THICK` (`thick` and `chain`)
and `SECTION_LINE_EXTRA_THICK` (`extra_thick` and `chain`; a thin dashed
one stays on `HIDDEN`, a thin chain one on `SECTION_LINE`, a continuous
one on `THIN`, `VISIBLE` or `EXTRA_THICK`), the phantom pens on `PHANTOM`,
`PHANTOM_THICK` and `PHANTOM_EXTRA_THICK`, and `TEXT`; each layer carries
its pen's line type and line weight
([Line styles in drawing views](#line-styles-in-drawing-views)), and
arrowheads are outlines. DWG (R2000, `AC1015`;
`core/model-drawing/src/dwg.rs`) holds what the DXF file holds in paper
millimetres, on the same layers, written by MitCad's own writer
(`core/dwg/src/write.rs`, [README](../../../dwg/README.md#writer)): lines,
arcs, circles and single-line texts (a text of several lines as a text
per line) in model space, the sheet as the layout's paper and limits;
texts in code page 1252, other characters as `\U+XXXX`.

**The answer:** `path`, `format`, `files`, `sheets`, `pages` (of a PDF; 1
otherwise), `sheet`, `orientation`, `scale` (`"1:1"`, of the first sheet)
and `scales`, `views` (per sheet), `bodies` and `body_names` (each body
drawn once), `placements` (the placements drawn over the sheets written,
each body once per occurrence path that places it: a component placed 100
times adds its bodies once to `bodies` and 100 times to `placements`; a
laid-out drawing draws each body at every placement the 3D view shows, a
hidden occurrence's left out), `dimensions`, `holes`, `hole_table_rows`,
`units` (of the values), `file_units` (DXF: the first file's length
unit), `polygonal` (a view came from a triangulation) and `warnings` (a
view that shows nothing, views that do not fit at the given scale, rows
the table had no room for, holes that could not be found).

Refused: an unknown format, unit, view or sheet, no views, a listed body
that is not at the marker, an unknown Section Analysis, no bodies to
draw.

File IO (`classes.rs`); MCP's `model_export` writes one with
`format: "pdf"` or `"svg"` (or `"dxf"` with `drawing`), the options in
`drawing` (`docs/mcp.md`); `mitcad-cli export-drawing` runs it
(`mitcad-cli export-drawing <design> <out> --drawing D1 [--sheet N]`
writes a kept drawing). Tests: `geometry.drawing` (the views, section and
holes of a counterbored block), `core/model-tests/drawing/src/drawing_tests.rs`
and `core/model-tests/drawing/src/dwg_tests.rs`,
`core/model-drawing/src/convention_tests.rs` (the line set, details
smaller than the pen, threads), `core.dwg` (the DWG writer),
`cli.export_drawing`, `app.ui-windows-drawing`.

## The model's items in drawing views

A drawing's views bring in the model's own annotations
([Annotations](drawing-annotations.md#annotations),
[Datums and feature control frames](drawing-annotations.md#datums-and-feature-control-frames),
[Hole callouts and the reference look](drawing-annotations.md#hole-callouts-and-the-reference-look)),
as they retrieve the sketches' dimensions
([Annotations on drawing views](drawing-annotations.md#annotations-on-drawing-views),
`retrieved_dimensions`), and the Drawing tab's Model Items switches both
on for the views at once (`api/drawing_annotations.rs`,
`api/annotations.rs`: `model_items`).

**A view's `model_annotations`** (`add_drawing_view`, `edit_drawing_view`;
off when left out; the `drawing` query's views and the file list it,
left out when off): the model's shown annotations whose plane the view
sees square on, each laid out by the drawing's engine (the same as the
drawing's own annotations: its paper text height, its defaults, the
drawing's decimals where the annotation has none) with the model's value,
format, tolerance, letter, frame and words, worked out whenever the sheet
is drawn, so they follow the model:

- a length (`distance`, `offset`, `axis_distance`, `center_distance`) a
  linear dimension between its measured ends, horizontal or vertical
  where they lie level or plumb in the view, else aligned; a radius and a
  diameter of their circle (end on, or from the side for a diameter on a
  leader); an angle between its rays;
- a note, a material or process note and a hole callout a note on a
  leader to the arrow's point with the model's lines; a datum label a
  datum label of its letter; a feature control frame a frame (one that
  stands under a dimension on a leader to that dimension's first point);
- a hole callout (and a frame under it) where the view sees its hole end
  on, whatever its own plane.

The filters of `retrieved_dimensions` apply: not on pictorial views,
behind a section's plane (on both sides of it on a body the section leaves
whole and draws), in a detail's circle and beside breaks only,
in the root's drawings only, and only where the view shows every body
the annotation's picks are on (one of construction geometry alone is
not brought in). An annotation hidden in the model (`visible: false`) or
broken there is not brought in. A drawing brings in the model's
annotations by their own light bulbs, whatever the eyes of the
component's folders say ([The eyes of a component's folders](app-and-agents.md)).

**Once on a sheet.** A model annotation is drawn in the first view of the
sheet (in the sheet's order) that brings it in, and not in the views
after it; so is each sketch dimension a view retrieves (each placement
of it once), with its own
[tolerance](sketch-constraints.md#tolerances-of-dimensions) written as an
annotation's in every export. One kept as the drawing's own (below) is
not brought into any view of that sheet.

The `drawing` query's sheet asked for lists them as `model_items`:
`{"view", "name", "kind"` (the model's), `"type"` (the drawing's type
that draws it), `"label"` (its words on one line), `"box"}`. Group
`model-annotation`, its `id` `M:` and the annotation's name (`M:Offset1`;
not an annotation of the drawing's, which are `A<id>`).

| Command | Fields | Result |
|---|---|---|
| `drawing_model_items` | `drawing`, `sheet` (0), `views` (ids; all the sheet's when left out or empty), `sketch_dimensions`, `model_annotations` (each `true` when left out: switched on; `false` leaves it as it is) | `views` (those acted on), `switched` (those that changed); one undo step `Model Items on Sheet1 of Drawing1`, none when nothing changes; refused for a cut sheet, a view the sheet has not, and both `false` |
| `keep_drawing_model_items` | `drawing`, `view`, `names` (the model annotations the view draws; all of them when left out) | `annotations` (the new ids), `kept`; one undo step `Keep Offset1 in Drawing1`, `Keep 3 model annotations in Drawing1` |

**Kept as the drawing's own.** `keep_drawing_model_items` makes each
model annotation the view draws an annotation of that view, of the type
that drew it, with its format, tolerance, letter, frame or words, and
`kept_from` (the model annotation's name; a rename in the model follows
it, in the same undo step), so that it is moved, dragged and edited as
the drawing's own without changing the model. Its picks are the model's
picks as the view picks them: an edge by its name (with the end or middle
at the measured point where there is one), a round face by its name, a
planar face at the measured point on it (`on_face`), a vertex as the end
of an edge there; refused (with why) for construction geometry or a
whole body, for a view that does not draw it, and for a datum letter the
drawing has already. A kept note keeps its words as they were. A hole
callout is kept as the drawing's own `hole_callout` on the same pick
([Hole callouts](drawing-annotations.md)), not as a note of its words: it
follows the hole and takes Text Before, Text After and Replace Value.
Files: an annotation's `kept_from`, left out when none.

The application (`app/COMMANDS.md`, *Drawings*): the Drawing tab's
**Model Items** (Dimensions group), a view's panel's **Model
Annotations** beside Sketch Dimensions and its **Keep Model Annotations**.

Tests: `core/model-tests/drawing-views/src/model_items_tests.rs` (a part
with a height, a datum and a hole callout: Model Items on all views draws
each once in the view that faces it, the values following the model, the
file and undo; the views and kinds given, refusals; hidden in the model;
once on a sheet with a back and a bottom view, sketch dimensions too;
kept as the drawing's own, moved without changing the model, following a
rename), `app/tests/drawing_tools.cpp` (the tool and its command),
`tools/ui-drawings-test.sh` and `tools/ui-windows-drawings-test.ps1`
(`app.ui-windows-drawings`: Model Items on a sheet of three views).

## Lines, arcs, texts and centre patterns

Annotations of `add_drawing_annotation` ([its entry](drawing-annotations.md))
that draw on the sheet or in a view without measuring the model
(`core/model/src/drawing/annotate_def.rs`,
`core/model-drawing/src/annotate.rs`, `api/drawing_annotations.rs`).

### Lines, arcs and texts outside the model

`add_drawing_annotation` takes `"type": "line"` (`points`: its two ends),
`"arc"` (`points`: its centre, its start and its end, counter-clockwise
from the start; an end the way the start lies makes a whole circle) and
`"text"` with a `view` (`at`, `text`, `height`), each with a pen (below;
not a text's) and, instead of a view, a `sheet` (0): points are sheet
millimetres. On the sheet they are kept in sheet millimetres (a text on
the sheet is a text note); in a view in its coordinates (model
millimetres in the view's plane), so that they move, scale and turn with
the view; they pick nothing of the model and follow nothing else. Their
ids are the drawing's annotation ids: `edit_drawing_annotation` takes
`points` (as when added), `pen`, `width`, `pattern`, `text`, `height`,
`at` (a text's place) and `move` (a drag on the sheet), undo steps `Add
line 4 to Drawing1`, `Move arc 5 of Drawing1`, `Edit text 6 of
Drawing1`; `delete_drawing_annotation` deletes them, and a view's
deletion takes its own along. The `drawing` query lists them among the
sheet's `annotations` in their file form (`type`, `id`, `from` and `to`;
`center`, `radius`, `start`, `end` in radians; `text`, `at`, `height`;
`pen`) with `view` (null on the sheet), `label` (a text's lines joined by
` / `, else `line` or `arc`) and `box`; a view lists their ids under
`sketch`. Group: `sketch` (`A<id>`). Files: a sheet's and a view's
`sketch`, left out when empty. Refused: other annotations' fields on
them, a line of no length, an arc of no size or turning backwards, a
text without its text or place, a pen for a text, `points` or `pen` for
other annotations, a text in a sheet's `sketch` in a file.

### A drawn line's width and pattern

A line's or an arc's pen is a `width` (`thin` (default, 0.18 mm),
`thick` (0.35 mm), `extra_thick` (0.7 mm, ISO 128's extra wide line))
and a `pattern` (`continuous` (default), `dashed` (3 mm dashes, 1 mm
gaps), `chain` (long dash dotted, 12, 1.5, 0.5, 1.5 mm)), any width with
any pattern; the dashes are the same at every width (the widths are the
drawing's [Line Widths](#drawing-settings)). `add_drawing_annotation` and
`edit_drawing_annotation` take both (an edit changes the one given and
keeps the other), and take `pen`: `thin`, `thick` and `extra_thick` are
that width and continuous, `hidden` thin and dashed, `chain` thin and
chain; given with `width` or `pattern`, `pen` sets both first and those
change their part. Refused where `pen` is (a text, other annotations: "no
points or pen"), and an unknown width or pattern. The `drawing` query
gives every line and arc its `width` and `pattern` beside its file form.

Files: a pen one of the five names says exactly is written as `pen`
(left out when thin and continuous), so that older versions read such a
file; the four other combinations are written as `width` and `pattern`
(older versions do not read a file that has one). A file's `pen` is read
as above. The sheet draws a combination with its width's line width and
its pattern's dashes (the `drawing` query's pens `thin`, `thick`,
`extra_thick`, `hidden`, `chain`, and `dashed_thick`,
`dashed_extra_thick`, `chain_thick`, `chain_extra_thick`), and so do the
PDF and SVG files; DXF and DWG put each of the four combinations on a
layer of its own (`HIDDEN_THICK`, `HIDDEN_EXTRA_THICK`,
`SECTION_LINE_THICK`, `SECTION_LINE_EXTRA_THICK`;
[Exporting drawings](#exporting-drawings)). Model edges, hatching,
section lines and the frame keep their fixed pens.

### Centre patterns and edge extensions

| `type` | Picks | Shows |
|---|---|---|
| `center_pattern` | one circle seen end on, or several | the circles of the pattern, found from one: those of its body (where the same occurrence places it) the view sees end on, as large and picked as it was (edges or round faces), where it shows them, each centre once, the one picked first (up to 256); kept by name, so the pattern follows the model. About one centre: the circle through their centres (long-dash dotted; an arc over them, a little beyond the outer ones, when a gap between two of them is wider than one and a half of their pitch), a radial line through each and a small cross at the centre; in a row: the line through them beyond the outer ones and a cross line on each; else a centre mark on each. Group `center-mark`. |
| `edge_extension` | two straight edges, or one | two: thin lines from each edge's nearer end, 1 mm off it, to 2 mm past where their lines meet (none where the corner lies on the edge); refused for parallel edges. One: thin lines beyond both its ends by `line_offset` (paper mm, 10 when left out). Group `edge-extension`. |

A centre pattern and an edge extension are refused when they cannot be
drawn when added (a straight edge for a pattern, parallel edges), and
broken when their picks are gone or do not draw them any more. Undo steps
`Add centre pattern 7 to Drawing1`, `Add edge extension 8 to
Drawing1`. The `drawing_pick` query's `type` picks circles for the
first, straight edges for the second. A centre pattern's bolt circle and
lines as picks: [Picks on drawing views](#picks-on-drawing-views).

### Centre marks' and centrelines' ends and pattern

A `center_mark` or `centerline` added by hand takes a reach and a pattern
of its own: `edit_drawing_annotation`'s `reach`, an object of signed paper
mm, each end given changing and the others staying: a line's or an arc's
`start` and `end` (a centerline's first and second end by its picks,
between parallel edges along the first edge's direction; a curved slot's
arc its counter-clockwise start and its end, along the arc; a round
face's axis seen from the side from its start), a cross's `left`,
`right`, `top` and `bottom` arms on the sheet's axes it draws them along.
Positive runs the end on beyond its default end (the circle's rim or the
line's last pick and 2.5 mm), negative stops it short, 0 is the default
end. `linked` (Link Ends, off by default) is stored with them: an end
given while it is on moves the opposite end on its axis (start with end,
left with right, top with bottom) by as much, unless that one is given
too. `reach: null` sets every end back to 0 and Link Ends off. `pattern`
sets its pattern (`continuous`, `dashed`, `chain`, `phantom`, narrow);
`null` is Auto, the drawing's `center_pattern`, else long dash dotted (a
small circle's cross is continuous). They are stored as the annotation's
`reach` (its non-zero ends and `linked`) and `pattern`, left out when
unset; the `drawing` query's annotation entries list them. The drawing's
`center_reach` is added to every end ([Drawing settings](#drawing-settings)).

An edit of the ends lays the annotation out on its picks first and is
refused in words where an arm would end at or behind its center ("a
center mark's arm is shortened past its center"), a line's ends would
meet or pass one another, or an arc's would ("… past its other end");
every end moves at most 500 mm either way. A reach or a pattern on
another annotation, a pattern of Auto or a reach on a line or an arc
drawn in a view, is refused in words. The undo step is `Edit <kind> <id>
of <drawing>`.

What refers to the lines finds them as the sheet draws them: a pick of a
centerline's line (`drawn: centerline`) and of a center mark's arm
(`drawn: center_mark`) resolves to the line with its ends moved, so a
dimension on it measures it and follows its edits, and a click picks it
where it reaches (`resolve_drawn`, `center_mark_lines`,
`centerline_ends_reaching`). The pattern and the annotation's colour
combine; the SVG, the PDF, the DXF and the DWG draw the pen the group
carries.

Code: `core/model/src/drawing/annotate_def.rs` (`CenterReach`,
`ViewAnnotation::reach`, `pattern`, `with_drawing_defaults`),
`core/model-drawing/src/annotate.rs` (`center_mark_reaching`,
`centerline_reaching`, `slot_arc_ends`, `centerline_ends_reaching`),
`core/model-api/src/drawing_annotations.rs` (`ReachEdit`,
`resolve_drawn`). Tests: `core/model-drawing/src/center_reach_tests.rs`,
`core/model-tests/drawing/src/center_reach_tests.rs` (mock kernel: one
end alone and linked, a cross's arms, refusals, pattern and color, undo,
redo, save and reopen, the SVG, a dimension and a click on the edited
lines, the drawing's settings).

### The application and the tests

The application: a line's or an arc's panel has its *Line* (its pen), an
edge extension's its *Length*; the Geometry group has *Line*, *Arc*,
*Center Pattern* and *Edge Extension*, and *Text*'s *Drawn* (on the sheet
or in the view clicked); a view's panel has its *Rotation* and its menu
*Rotate 90° Left* and *Rotate 90° Right* ([Views turned on the sheet](#views-turned-on-the-sheet))
(app/COMMANDS.md, *Drawings*).

Tests: those in `core/model-drawing/src/annotate.rs` (a centre pattern on
a bolt circle, an arc of one, a row and scattered holes; edge extensions
to a corner and of one edge; letters of a given height; a dimension
turning with its view; lines, arcs and texts drawn through a view's map,
carried and checked), `core/model-tests/drawing-views/src/feature_tests.rs`
(the drawing's decimals and letters with the items' own, saved and
undone; lines, arcs and texts on a sheet and in a view moving and scaling
with it, edited, saved, refused and deleted; a centre pattern from one
hole by name and by a click, broken when a hole goes; edge extensions; a
view turned with its dimension and line, saved and undone; a turned
view's detail and breaks; a base view's direction, a projected view's
side, the projection method and a section's flip with the sections and
details on them following; files without these fields),
`core/model-tests/drawing/src/stored_tests.rs` (a view with sections or
details turning), `tests/drawing_tools.cpp`,
`tools/ui-drawing-features-test.sh`.

## Picks on drawing views

A click on a sheet is picked by one picker: the `drawing_pick` query (its
entry is in [drawing-annotations.md](drawing-annotations.md)) and the
picks of `add_drawing_annotation` and the other commands given as sheet
points. A point (an edge's end, a circle's centre, a curve's extreme
point) is within reach 2 mm of paper from the click, an edge, a circle, a
round face or a piece of a cut line 3 mm; picks within 0.25 mm of paper
of one another are as near. Which of them comes first, a circle or an arc
beside a corner included: "Which comes first" under [What a click
picks](drawing-annotations.md#what-a-click-picks). Every pick names model
topology (a body, its occurrence, an edge or a face by its name), so an annotation measures the
model geometry, not the lines the view draws, and follows a model edit
that keeps the picked item's name. Picks already stored (an annotation's
`pick` objects) resolve whatever the view draws; the rules of this
section choose what a new click takes.

### What a click takes

`drawing_pick` and a command's picks given as sheet points take only what
the view draws, for every `type` and `want` but `snap` (`snap` takes any
point):

- **Seams**: a seam (an edge between a face and itself) and its ends are
  left out, unless the seam lies on a visible line of the view where the
  click is nearest it (a revolved body's outer outline).
- **Edges seen end on**: an edge the view sees as a point, and its ends,
  are left out; a corner there is still the drawn edges' ends that meet
  there.
- **Rim points**: an extreme point of a whole circle or of a round face
  seen end on (a hole's) is left out of a plain click, which takes the
  circle instead; an arc's, a silhouette's and the extreme points of a
  round face seen from the side stay, as they stand for a drawn line (the
  top of a bend's outline). `choices` lists them, and so does `tangent`
  ([Tangent Near and Tangent Far](#tangent-near-and-tangent-far)).
- **Centres**: a centre (`"point": "center"`) is taken only where a centre
  mark or a centre line the view draws (its automatic ones, its
  `center_mark`, `center_pattern` and `centerline` annotations) passes
  within 0.05 mm of paper of it; else a circle within reach is taken, and
  a dimension to it measures to its centre. `want: point` takes a circle's
  centre through its circle. Where no centre lies within the click's
  reach, a click on a centre mark's line takes the centre
  ([Centre lines and centre pattern circles](#centre-lines-and-centre-pattern-circles)).
- **Hidden and tangent lines**: an edge, its end (`start`, `end`) or its
  extreme point that lies, where the click is nearest it, on a hidden line
  of a view whose style has no `hidden_lines` (or that draws none: a
  section view and a detail of one), or on a tangent
  line of a view whose style has no `tangent_edges`, is left out. Where
  the view draws the line (hidden lines dashed, tangent edges thin) the
  click takes it. What lies on a line the view draws (a visible line, a
  cut face's outline, a hidden line it shows) is always taken. To tell a
  hidden or a tangent line from one the view leaves out for another reason
  (a thread's convention), the bodies near the click are projected again
  with every line (kept in the drawing cache, [Picks kept between
  picks](#picks-kept-between-picks)); an edge on no line of that
  projection, or on a visible line of it, is taken. A drawing drawn only
  from the cache takes the edge.
- **Round faces seen from the side** (`seen` `axis`): left out of a plain
  click when neither of its two outlines (its radius either side of its
  axis; half of four points along each within a tenth of its radius, as
  the automatic centrelines judge a drawn face) lies on a line the view
  draws while one lies on a hidden or a tangent line of the projection
  with every line. A face on no line of that projection is taken.
- **A straight edge drawn along a round face's axis** (both its ends on
  the axis's line, within 0.05 mm of paper): a click on the axis (within
  half the radius) for `any`, `dimension` or `datum` takes that edge
  rather than the face, whichever is nearer the eye; `round` and `circle`
  take the face.
- **A line the view draws is its straight edge's**: a click for anything
  (`want` `any`, `dimension` or `datum`, the Dimension tool's Auto, a
  linear dimension, a note) that finds a round face seen from the side on
  its outline, nearer the outline than half its radius from its axis,
  takes the straight edge drawn along that outline within 3 mm of paper,
  parallel to the axis: where a rounded tube's corner meets its flat side
  the edge lies on the tube's long line, which is also the round face's
  outline, and alone it gives the tube's length. A click on the face's
  axis keeps the face, and the `radius`, `diameter` and centre mark types
  (`want` `circle`) pick the face on its outline too.

Each answer (the click's and each choice) names what it took: `seam: true`
for a seam or a point of one, `rim: true` for a whole circle's rim point,
`feature`, the feature that made the round face (a cylinder or a torus)
the pick is of or bounds (`Hole1` for a hole's circle, centre, rim point
or seam), and, in `choices`, `undrawn`: `hidden` or `tangent` for what
the view leaves out (a hidden tangent line is `tangent` where the view has
no tangent edges; a round face is `hidden` where an outline lies on a
hidden line the view leaves out, also with a tangent line there, else
`tangent`). The application names its hover and its pick list by them
("Hidden edge of Plate", "Tangent edge point of Plate"); [app/COMMANDS.md](../../../../app/COMMANDS-3.md#drawing-picks-a-round-face-only-where-the-view-draws-it-mitcad3615).

Code: `core/model-api/src/drawing_annotations.rs` (`ClickDrawn`, `seam`,
`DrawingAnnotationsLocal::click_drawn`, `round_feature`, `pickable`'s
`held`, `extreme_candidates`' `rims`; `Undrawn`, `edge_line_pick`,
`ClickDrawn::undrawn`, `DrawingAnnotationsLocal::undrawn`,
`ViewAt::all_lines`, `on_drawn_within`; `round_face_pick`,
`outline_points`, `mostly`, `pick_at_from`'s and `pick_at`'s `own_edge`);
the mock kernel's `hidden_curves` and `tangent_curves` (`project_view`
gives them only when asked for hidden or tangent edges). Tests:
`core/model-tests/drawing-views/src/click_drawn_tests.rs` (a block's top
view with a hole small on the paper and an edge seen end on at its rim:
every click within 3 mm of the hole, with or without a first pick, takes
its circle; a centre mark makes the centre taken; a held press lists the
centre, the rim point and the end-on edge, and dimensions to the rim
point and to the unmarked centre as stored references are made);
`chosen_dimension_tests.rs` (a slot's centre taken where its centre mark
is drawn; `a_click_on_a_rounded_tubes_long_line_dimensions_its_length`);
`click_hidden_tests.rs` (a block's top view with a hidden line and a
tangent line: with neither shown no click on them or their ends takes
them and the held press lists them named; with each shown the click takes
it; a dimension to the hidden line made from the list keeps its reference
with the style changed;
`a_round_face_the_view_hides_is_no_plain_click_and_a_drawn_line_on_its_axis_is`).

### Edges and faces stored as splines

A drawing reads the edges and faces of the bodies its views show
(`DrawingAnnotationsOps::geometry_kept`, the body geometry `drawing_pick`,
the Dimension tool and `add_drawing_annotation` pick from) as the `edges`
and `faces` queries do ([Faces and edges with
geometry](core.md#faces-and-edges-with-geometry)): an edge stored as a
B-spline or Bezier curve within 1e-6 mm of a line or a circle is that line
or circle, and a face stored as a B-spline, Bezier, revolution or
extrusion surface within 1e-6 mm of a plane or a cylinder is that one
(`face_lists::recognise_listed_edges` and `recognise_listed_faces`, which
ask `Kernel::recognised_edge_geometries` and
`Kernel::recognised_face_geometries` about the stored ones only). A body
folded by `sheet_fold` or a sheet feature stores its flanges' planes, its
bends' cylinders and its holes' rims as splines, and so does the developed
blank of a Flat Pattern view. In such views:

- a hole's rim seen end on, or its wall, gives its diameter, a rounded
  slot's end and a bend's arc seen end on their true radius, and a hole's
  wall seen from the side its diameter, to the Diameter and Radius types
  and to the Dimension tool's Auto;
- two straight flange edges give the angle between them as the view sees
  it, to the Angle type and to Auto;
- linear dimensions are picked on the edges' true lines.

The dimension is the same whether the view is drawn exactly or as fitted
strokes (the quick projection such bodies take), and stays valid when the
design is saved and opened again.

An edge on no line and no circle (a free-form one) keeps its stored type
and is picked whole, by its ends and for a linear dimension; where the
view draws it curved, its chord is
no straight edge (drawn as its chord it is one,
[Angles](drawing-annotations.md#angles)): the Angle type does not pick it (a straight edge within
reach is picked instead), Auto makes a linear dimension rather than an
angle of it and another edge, and an `angle` annotation on it is refused
("an angle is between two straight edges: a curved edge has no straight
line to measure it on"). A fitted stroke the view draws is never taken for
a circle: only the model's own circles are.

Code: `core/model-api/src/face_lists.rs` (`recognise_listed_edges`,
`recognise_listed_faces`), `core/model-api/src/drawing_annotations.rs`
(`geometry_kept`, `free_form`, `angle_on_straight_edges`, `pick_at_from`,
`chosen_dimension`). The mock kernel's `stored_curves` and
`stored_surfaces` store edges and faces as splines whose recognised
geometry `edge_curves` and `surfaces` give. Tests:
`core/model-tests/drawing-views/src/sheet_pick_tests.rs` (a hole's rim
and wall, a bend's arc and two flange edges stored as splines: diameter,
radius and angle by type and by Auto, a linear control; a free-form edge
beside a flange edge: Auto picks it, the Angle type the straight edge, an
angle on it refused; the dimensions after reopening and after an edit
that keeps the names) and, on the geometry kernel,
`tools/cli/drawing-sheet-picks-reported-test.py`
(`cli.drawing_sheet_picks_reported`: a reported U-shaped support rebuilt
over MCP, 3 mm, a `sheet_face` of lines, arcs, circles, rounded slots and
a free-form cut-out folded twice at 105 degrees, with a mirrored copy
beside it, its front, top, right and Flat Pattern views at 1:7.5: holes'
diameters, slot ends' and a bend arc's radii and the angle of a base edge
and a flange edge on the support and on the copy, each click worked out
from the `edges` and `flat_pattern` answers; where an edge lies exactly
behind another, as a hole's bottom rim behind its top one or a flange's
far edge behind its near one, the near one is picked, with hidden lines
off and on; the free-form edge is not picked for an angle and an angle on
it is refused; every dimension the same after saving and opening again,
the angles following an edit of both folds to 100 degrees with the picks'
names kept).

### Silhouettes and extreme points

A view draws the outline of a curved face where it turns away from the
eye (a pipe bend's outer curve seen along its axis, a sphere, a cone seen
from the side, a free-form face): a silhouette, no edge of the model.
Dimensions pick it as they pick edges, and the extreme points of curves
are points a click picks, so that an overall size to the top of a curved
outline can be placed.

**Silhouettes.** `drawing_pick` (and a command's picks given as sheet
points) finds, beside each body's edges and faces, the silhouettes of its
curved faces other than cylinders (cones, spheres, tori, free-form faces)
seen along the view's direction, as the geometry kernel works them out
(`Kernel::face_silhouettes`, kept per body version and direction). A
torus seen from the side keeps its tube's arcs either side of its axis
(`side`); a silhouette on an edge's line is that edge. A silhouette that
is a line, or a circle or an arc seen end on (a torus's outer and inner
outlines seen along its axis and a sphere's outline are their circles,
taken from the surface), is picked whole: its pick is the face with
`outline`, a point of it in its body's coordinates, and the answer's
`seen` is `line` or `circle`. Alone it makes what an edge of its kind
makes: an arc a `radius`, a circle a `diameter`, a line its length
(between its extreme points along it). A silhouette of another curve is
picked by its extreme points only. Each time the view is drawn the outline
is found again: of the face's silhouettes seen along the view's direction,
the one nearest that point, so it follows the model; when the face has
none there the annotation is broken, its `error` `the outline of a curved
face it was picked on is gone: the view no longer sees the face turn away
there`.

**Extreme points.** A pick's `extreme` (a direction in its body's
coordinates) makes it the point of what the rest of it names (an edge, a
round face seen from the side or end on, a torus face's side, an outline)
that lies furthest that way as the view sees it: a circle's point facing
that way (an arc's, or its end furthest that way), a line's end (its
middle when it runs square to the direction), a round face's outline on
that side. `drawing_pick` with `want` `any`, `point`, `snap` or neither
(`dimension`) offers as points the extreme points of each silhouette
along the view's x and y, and takes `from`, a sheet point (the Dimension
tool sends its first pick's): then also those of circles seen end on and
round faces seen from the side along the view's x and y, and of each of
these and the silhouettes along the line from `from` (its farthest and
its nearest point), for an aligned dimension. One where a pick's point
already is (an edge's end) is that pick. Its `seen` is `point`; alone it
waits for a second pick (`"alone": false`). A linear dimension from an
edge to an extreme point measures to that point, so a vertical one from a
bend's straight bottom edge to the top of its outline reads its overall
height; the pick follows the model as the rest of it does. `extreme`
takes no `point`, `on_face`, `on_cut` or `drawn`; `outline` is a pick of a
curved face alone (with `point` `center`: a circle outline's centre).
Refused picks: `an outline is a pick of a curved face alone`, `an extreme
point is of an edge, a round face or an outline picked whole`.

Code: `core/model-api/src/drawing_silhouettes.rs` (silhouettes as a view
sees them, their extreme points), `core/model-api/src/drawing_annotations.rs`
(`candidates_and_outlines`, `extreme_candidates`, `resolve_outline`),
`core/model-drawing/src/annotate.rs` (`Seen::extreme`),
`geometry::face_silhouettes` through `core/cpp/bridge/face_outline.cpp`.
Tests: `core/model-tests/drawing-views/src/silhouette_tests.rs` (a quarter
torus seen along its axis: its outer outline a radius of 70, the vertical
dimension from its bottom edge to the top of its outline 70, then 80 when
the bend grows, broken in words when the outline is gone; a cylinder seen
from the side: the top of its outline as a second pick, 30 then 32).

### Tangent Near and Tangent Far

A dimension on a drawing's view goes from a straight edge to the near or
the far side of a circle, an arc or a round face, measured square to the
edge: the overall size of a slot or of a part with rounded ends, to the
tangent of its radius rather than its centre. The points are the extreme
points ([above](#silhouettes-and-extreme-points)) along the edge's normal.

**From an edge.** `drawing_pick` takes `from_edge`, the first pick's
straight edge on the sheet (its two ends, sheet mm; the Dimension tool
sends it with `from` when its first pick is a straight edge). Its second
pick (`want` `any`, `point`, `snap` or neither) then also finds the
extreme points along the edge's normal, both ways, of circles and arcs
seen end on, round faces seen from the side and silhouettes: centre ±
radius square to the edge. An arc that does not reach that point gives
its end nearest it (`Seen::extreme`); one where a pick's point already is
(an edge's end) is that pick. A whole circle's such points are rim points:
a plain click takes the circle, a press held still lists them (`choices`)
and the right-click menu takes them (`tangent`, below); an arc's, a round
face's and a silhouette's are taken by a click. They are picks with
`extreme` (a direction in the body's coordinates), so the dimension
follows the model (its radius, its place). Without `from_edge` the
extreme points are those along the view's x and y and along the line
from `from`.

**Named near and far.** A `drawing_pick` answer whose pick is an extreme
point of a circle, an arc or a round face along the far direction from
the first pick, one way or the other, carries `"tangent": "far"` or
`"near"`: from a straight edge (`from_edge`) along its normal, the far way
toward the round's centre; from a point (`from`) along the line from it
through the centre (square to a round face's axis seen from the side).
The application names it so ("Tangent far point of Fillet1") in the hover
and the pick list.

**The right-click menu's choice.** `drawing_pick` with `tangent`
(`center`, `near` or `far`) answers for the circle, the arc or the round
face a click at `at` finds (as `want` `circle`): `center` its centre (a
pick with `point` `center`, as `want` `point` takes it); `near` and `far`
its tangent point nearest or furthest from the other pick, `from_edge`
else `from` as above; with neither, or with `other` a round too, the pick
keeps its side ([Near and far sides of two
rounds](drawing-annotations.md#near-and-far-sides-of-two-rounds)).
Refused: `the other pick lies at the center: the circle has no near or far
side from it`, and `tangent` with `choices` (`a pick's tangent side is
asked of one pick, not of a list`). No round there: `"pick": null`.

**The round picked first.** `tangent` with `pick` (a stored
pick, and `view`, in place of `at`) answers that pick the same way when it
is a whole circle, arc or round face, against `from_edge` else `from`: the
application's Dimension tool with its Type *Tangent Near* or *Tangent Far*
and Re-attach's ask it when the round is the first pick and the straight
edge or the point comes second. A pick that is no whole round (an edge, a
point, a tangent point already): `"pick": null`.

**Square to the edge.** A dimension whose picks choose its type (the
Dimension tool's Auto, `"type": "dimension"`) between a straight edge and
an extreme point along its normal measures square to the edge wherever it
is placed: for a horizontal edge the dimension is vertical, for a
vertical edge horizontal, for a slanted edge aligned. An aligned linear
dimension with a straight edge measures square to it (`linear_axes`), so
Aligned gives the same.

Code: `core/model-api/src/drawing_annotations/tangents.rs` (`Tangent`,
`edge_normals`, `tangent_pick`, `stored_tangent_pick`, `tangent_of`,
`tangent_along`), and in
`core/model-api/src/drawing_annotations.rs` `ViewAt::from_edge`,
`PickQuery`'s `from_edge` and `tangent`, `extreme_candidates` and
`chosen_dimension`. Tests:
`core/model-tests/drawing-views/src/tangent_tests.rs` (a circle's near and
far tangent points from a slanted edge, aligned and following the radius;
the right-click menu's Center, Near and Far on a circle and on an arc that
does not reach its far point; a horizontal edge's far tangent point, the
top of the circle, vertical; Near and Far without another pick kept as
sides; the circle and the arc in either order, each with its own choice;
the circle picked first as its far and near tangent point against the
edge picked second, an edge's stored pick none).

### Centre lines and centre pattern circles

A flange's hole pattern is dimensioned the way it is made: the bolt
circle's diameter and the angle between the holes' centre lines. A corner
is dimensioned to a centre mark's line.

**A corner to a centre line.** A click on a line of a centre mark that a
view draws (its automatic centre marks while `center_marks` is on, a
`center_mark` annotation's mark, or a `center_pattern`'s radial line
through one of its circles), within 3 mm of paper and with no edge or
point within reach, picks the centre of that mark's circle or arc
(`"point": "center"` of its edge), for `drawing_pick` (`want` `any` or
`point`, and the Dimension tool's Auto) and for a command's picks given as
sheet points. `drawing_pick` then answers `"seen": "point"`,
`"center_line": true` and `items` with the mark's line first, then the
centre (`{"point"}`). A corner and such a centre make a `linear`
dimension ([Dimensions chosen by their
picks](drawing-annotations.md)),
in either order: placed above or below them `horizontal`, beside them
`vertical`, so that it measures from the corner to the mark's vertical or
horizontal line. A click away from a drawn mark picks nothing there (a
circle without a mark has its rim and centre picks only); a round face
seen from the side is picked on its axis, its centreline. A centre
pattern draws radial lines through its circles, not their centre marks: a
click on a line through a pattern's circle that the pattern does not draw
picks nothing there.

**Picks of what a view draws.** A pick may stand for a centre line or a
centre pattern's circle that the view draws, with `drawn` beside its body
and edge or face (which name the circle it is drawn for, picked whole: no
`point`, `on_face` or `on_cut`):

- `{"kind": "pattern_circle", "pattern": 3}`: the circle through the
  centres of the circles of the `center_pattern` annotation 3 of the same
  view (an arc over them where it draws one), seen end on; the pick one of
  its circles.
- `{"kind": "pattern_line", "pattern": 3}`: that pattern's radial line
  through the pick's circle, from the pattern's centre out past the
  circle's rim.
- `{"kind": "center_mark", "arm": "right"}` (`up`, `left`, `down`): one
  line of the centre mark of the pick's circle, from its centre toward
  that side of the sheet, past its rim (an automatic mark or a
  `center_mark` annotation's).
- `{"kind": "centerline", "centerline": 4}`: the line the `centerline`
  annotation 4 of the same view draws (its axis, halfway between its
  edges, or through its two centres, run on past them); the pick its
  first.

Each is found again on every draw from the circles and the annotation
that draws it, so it follows the model as the pattern or the line does;
the annotation drawing it deleted makes it broken: `the center pattern it
is drawn by is gone`, `the centerline it is drawn by is gone`. A centre
mark, a centreline, a centre pattern, an edge extension, a table and a
balloon take no such pick (`a centerline is of the model's edges and
faces, not of a center line or a center pattern's circle`); dimensions,
notes, datum labels, frames and finish symbols do.

**Clicks.** `drawing_pick` and a command's picks given as sheet points:

- With no `type` (the Dimension tool's Auto, `want` `dimension`), and with
  `type` `radius` or `diameter` (`want` `round`), a click within 3 mm of
  paper of a centre pattern's circle or arc picks it, unless a model edge
  or face is as near (a point within 2 mm comes first for Auto).
  `drawing_pick` answers `"seen": "circle"`, `"pattern_circle": true`, its
  circle or arc in `items`.
- With `type` `angle` (`want` `straight`), a click within 3 mm of a centre
  line the view draws (a centre mark's line, a pattern's radial line where
  it is drawn, a centreline) picks that line, unless a straight edge is as
  near. `drawing_pick` answers `"seen": "line"`, `"center_line": true`,
  the drawn line first in `items`. An edge extension (`want` `line`) and
  a centre mark or pattern (`want` `circle`) pick model edges only.
- With Auto, a click on a centre mark's line or a pattern's radial line
  picks the circle's centre (a corner to a centre line, above).

**Dimensions.** A centre pattern's circle alone makes a `diameter` (Auto
too, on an arc as well): its value the circle's diameter, its words by
default `Ø60 B.C.` (`format.after` `B.C.`, set when no `format` is given;
edited as any dimension's, e.g. `{"after": "PCD"}`). An `angle` takes two
centre lines, or a centre line and a straight edge: the arc about where
their lines cross, as for two edges; two radial lines of a pattern meet
at its centre. One centre line alone measures nothing (`a center line
alone measures nothing: ...`).

Code: `core/model/src/drawing/annotate_def.rs` (`ViewPick::drawn`,
`Drawn`, `MarkArm`, the `Want`s of drawn lines,
`AnnotationType::takes_drawn`), `core/model-drawing/src/annotate.rs`
(`pattern_circle`, `pattern_span`, shared with the pattern's drawing, and
`centerline_ends`), `core/model-api/src/drawing_annotations.rs`
(`resolve_drawn`, `pattern_seen`, `drawn_candidates`,
`center_mark_lines`). Tests:
`core/model-tests/drawing-views/src/bolt_circle_tests.rs` (six holes on a
60 mm circle: the circle's diameter 60 with `B.C.` by Auto and Diameter,
60° between neighbouring radial lines, angles with a centre mark's line,
a centreline and an edge, both following the pattern's radius changed to
40, broken when the pattern is deleted) and
`core/model-tests/drawing-views/src/chosen_dimension_tests.rs`
(`a_corner_is_dimensioned_to_a_centre_marks_line`: nothing on a mark's
line without the mark, then the slot's centre with its line in the
hover's items, horizontal and vertical in both orders).

### The choices of a press held still

Where projected edges and corners of several bodies lie on or close to
one another, a click takes the top-ranked one; the application's pick
list ([app/COMMANDS.md](../../../../app/COMMANDS-3.md#the-dimension-tools-pick-list-mitcad3190))
lets the user take another. `drawing_pick` with `"choices": true` answers
as without it, and adds `choices`: every distinct reference within the
click's reach there that the `type` or `want` takes, each as the answer
gives the click's pick (`view`, `pick`, `seen`, `at`, `items`; `alone` and
`next` when neither `type` nor `want` is given; `outline` when asked;
`center_line`, `pattern_circle`, `seam`, `rim`, `feature`, `undrawn` as
the click's would), with `name`, the body's name as the view shows it (its
occurrence's where it has one). The click's own pick is the first;
`"pick": null` has none. With `choices` the answer has `choices` also when
the click itself takes nothing but something the view leaves out lies
within reach; with nothing there, neither.

- **Within reach, as a click takes it**: points within 2 mm, edges,
  circles, round faces and cut lines' pieces within 3 mm, where the view
  shows them (inside a detail's circle, beside a break's bands), and also
  what a plain click leaves out ([What a click takes](#what-a-click-takes):
  seams, edges seen end on, rim points, unmarked centres, hidden and
  tangent lines and round faces the view does not draw), with the
  circles' and round faces' rim points along the view's x and y also
  without `from`. What is taken follows the want as the click's does:
  `dimension` and `any` (and `datum`) points and wholes, the Dimension
  tool's centre pattern circles too; `round`/`circle` circles and round
  faces; `straight`/`line` straight edges (and for `straight` the centre
  lines the view draws); `point` and `snap` points (for `point` a circle's
  or a round face's centre within reach too); `edge` model edges whole.
  With `from` (a dimension's first pick) the extreme points along the
  line from it are among them, as for the click.
- **One of a kind**: picks of one body (in one occurrence) that the view
  sees as the same point, line, circle or axis (within 1e-6 mm) are one
  choice: the corner where its edges end and an edge seen end on there,
  the edges of a top and a bottom face seen on one another. Another body's
  never merge, nor a centre line the view draws with the model's.
- **Order**: the click's pick, then the nearest (picks within the click's
  tie of 0.25 mm of paper are as near), of those as near the ones on a
  visible line, then the ones nearest the eye; at most 20.

Code: `core/model-api/src/drawing_annotations.rs` (`PickQuery::choices`,
`DrawingAnnotationsLocal::pick_choices`, `same_choice`; `pickable`, what
`pick_at_from` chooses among, shared). Tests:
`core/model-tests/drawing-views/src/pick_list_tests.rs` (two bodies whose
top lines lie on one another in a front view: both edges listed, the body
nearer the eye first as the click takes it, the block's back edge seen on
its front one listed once, the lower choice a dimension of the block's
length; on their shared corner each body's corner once and the four edges
through it; `want: line` the edges only; a radius nothing; without
`choices` the click's answer alone).

### The hovered body's outline

`drawing_pick` takes `"outline": true`: its answer then has `outline`,
`{"body": <the body's name>, "lines": [[[x, y], …], …]}`, the visible
lines the view draws of the picked body (each a list of sheet points; an
arc in steps of at most 10 degrees), so that the application shows which
of bodies that meet at a corner the pick is on. `lines` is empty when the
kernel does not say which body a line is of. Code:
`core/model-api/src/drawing_annotations.rs` (`body_outline`).

### Pick marks as wide as their lines

The `drawing_pick` query's `items` of a line, a circle or an arc carry the
`pen` (a name of the `drawing` query's `pens` table) of the lines the view
draws there: of the projected lines that lie on it, the widest one's, with
the view's chosen line styles ([Line styles in drawing
views](#line-styles-in-drawing-views)); a line along a centre mark
(`center_line`) is `chain` unless it lies on a line of the view. An item
the view draws no line under has no `pen`; a `point` never has one. The
application draws a hover's or a pick's mark that wide at the zoom (at
least a pixel) and 2 pixels more on each side, never narrower than 2
pixels (the hover) or 2.5 (a pick), and see-through so that the line shows
under it; a point keeps its own size. Tests: `line_style_tests.rs`
(`a_picks_mark_carries_the_pen_of_the_lines_it_lies_on`) and
`app/tests/drawing_sheet_view.cpp` (the mark's width at two zooms and its
pixels beside the line).

### The corners a sheet shows

| Query | Fields | Result |
|---|---|---|
| `drawing_corners` | `drawing`, `sheet` (0) | `views`: for each drawn view of the sheet its `view` and `points` (sheet mm), the ends of its edges that a click picks (`"point": "start"` or `"end"`, the same candidates as `drawing_pick`'s; on a section the ends of its cut lines' pieces too; and where the straight line drawn for a circle seen edge on or a round face seen from the side ends in a corner) that lie on a line the view draws as visible and that the view sees (inside a detail's circle, outside a break), each place once; a view the model could not draw is left out |

The application draws them as dots while its Preferences › Display ›
*Always show corners in drawings* is on; they are never written to a file,
an export or a print. Class: the model's. When the view's picks are not
worked out yet, `drawing_corners` works them out (and the trace prints
their build, [Picks kept between picks](#picks-kept-between-picks)).
Tests: `core/model-tests/drawing-views/src/chosen_dimension_tests.rs`
(`the_corners_of_a_view_are_its_visible_edge_ends`).

### Where a Break's clicks snap

The `drawing_pick` query takes `break` (`"horizontal"` or `"vertical"`,
the Break's direction) with `want: "snap"` (`drawing_break_snap.rs`); its
answer is, in this order:

1. On a view in line with its parent along that axis ([Breaks](#breaks)),
   a side of a band the parent takes out within `PICK_REACH` (3 mm of
   paper) of where this view shows that coordinate, or of the parent's
   break line for it (the line is drawn where the band closes, not where
   it lies): the nearest one. The answer's `at` is where this view shows
   the band's own side; `seen` is `"break_side"`, `pick` `{"break_side":
   {"view", "at", "side": "start" | "end"}}`.
2. Else the view's points, as any line's click.
3. Else, while the drawing's Snap to Grid is on, the click's coordinate
   along the direction on the sheet's grid (as `drawing_snap`'s `along`
   puts a break's side, [Snap to Grid](#snap-to-grid)): `seen` `"grid"`,
   `pick` `{"grid": true}`.

Without `break` the query answers as for any click. A break added
(`add_break` or `breaks` of `edit_drawing_view`) without a `gap` whose two
sides are those of a band of its parent's (within 1e-6 mm) takes that
band's gap, so the two views keep the same length ([Breaks](#breaks)).

The application's Break tool asks with its Direction. While Snap to Grid
is on it asks `drawing_pick` first and takes a band side of the parent
(`seen` `"break_side"`); else it snaps the click to the sheet's grid along
its Direction, ahead of the view's points (`DrawingWorkspace::gridClick`).
Shift or Alt asks nothing: the click stays where it is.

Code: `core/model-api/src/drawing_break_snap.rs` (`parent_side`,
`grid_side`), `core/model-api/src/drawing_annotations.rs` (where the pick
asks them), `app/drawings/DrawingWorkspace.cpp` (`gridClick`). Tests:
`core/model-tests/drawing-views/src/inherit_break_4712_tests.rs` (a
Break's click snapping to the parent's band sides near this view's place
and near the parent's break line, the parent's gap taken, the grid last,
no band sides without `break` or for the other direction).

### Picks kept between picks

What a pick works out from a view alone is kept, so that a hover asked
again near the same place projects nothing and measures little:

- **The view's candidates** (`PickCandidates`): `drawing_pick` keeps a
  view's candidates in the drawing cache, by its bodies, spec, place and
  projection: the bodies' geometry, edges, bend lines, round faces, the
  curved faces' silhouettes and their outlines, section cuts and their
  ends; the grid of its visible lines; the parts of its automatic centre
  marks; and the outlines' extreme points along the view's axes (for a
  pick without a first pick, a held press or a quadrant snap). A section's
  cut lines' ends are matched to the points by where they lie.
- **A build a cancel stops** (the job preparing the picks gives way to a
  snap) keeps what it worked out (`ProjectionCache::partial_picks`, by the
  view's picks' key), and the next build goes on from there.
- **Hidden and tangent lines near a pick** ([What a click
  takes](#what-a-click-takes)) are projected from the bodies whose boxes
  in the view come within reach of one of the points asked about
  (`bodies_reaching`; only such a body can draw or hide a line near one
  of them), and kept in the drawing cache with their grid (`near_lines`).
  A failed projection is not asked again until what it shows changes; a
  cancelled one is asked again. A query for an edge that may be undrawn
  stops as soon as it finds a visible line that is not tangent there,
  as that line is enough to keep the pick.
- **The grids that find lines near a point** (`NearLines`, one for the
  visible lines kept with the view's picks, one for its hidden lines)
  keep a line that spans many cells in the cells its pieces pass through
  (an arc's chords with their bulge), and a polyline (a spline's points)
  with the segments that pass through each cell, however few cells it
  spans; only those segments are measured, so a point is offered only the
  lines that pass near it. The drawn phase of a pick looks the candidates
  it keeps up by body, edge and face.

`prepare: true` (no `at`; `view` optional) works out the picks of the
sheet's views (or of that view) ahead and answers `{"prepared": n}`; the
application asks it in a job when an annotation tool starts. What a pick
takes is the same whether its parts were kept or worked out.

`MITCAD_DRAWING_TRACE` prints the build's phases (`picks' build:` the
bodies' geometry, edges, bend lines, round faces, the curved faces'
silhouettes and their outlines, section cuts and their ends, and the five
slowest bodies), the parts of the check of what is drawn near a click
(`pick's drawn lines:`), the projection of the hidden and tangent lines
with its grid (`pick's hidden and tangent lines: <n> of <m> bodies,
projected, <ms>`; its kernel time on the `project <n> bodies` line) and a
pick's phases (`pick among … candidates: … drawn`: the check of what the
view draws near the click, keeping the candidates it draws (`keeping what
the view draws`), moving the kept candidates and dropping the rest).

Code: `core/model-api/src/drawing_annotations/pick_cache.rs` (the cache,
`lines_near`, `bodies_reaching`), `core/model-api/src/drawing_annotations.rs`
(`NearLines`). Tests: `drawing-views/src/pick_reuse_4888_tests.rs` (picks
and projections the same when kept), `drawing-views/src/pick_build_cancel_5041_tests.rs`,
`near_lines_tests::long_lines_are_found_where_they_pass_not_measured_always`
(`drawing_annotations.rs`),
`bodies_reaching_tests::only_the_bodies_near_a_point_asked_about_are_chosen`
(`pick_cache.rs`), `cli.drawing_pick_reuse_reported` (a reported design:
a hover asked again within its 1 s limit; it prints the build's lines of
the view when `drawing_corners` works it out, the trace lines of the first
hover at each corner and the slowest first pick).

### References to a replaced component

`replace_component` pairs the occurrences inside the replaced component
with the replacement's ([assemblies.md](assemblies.md),
"Components inside a replaced board or design"). Beside the origins of
joints and constraints, these references to a component inside it follow
the pairing:

- **Other features' picks** (a sketch's plane on a footprint's face, its
  projections, a derive's bodies, construction geometry, tools: the picks
  Replace Component re-points on the replaced component itself) read
  through a path into a component inside the replaced occurrence
  (`O3/O7`): the path goes through the paired occurrence (`O3/O15`), the
  body to the paired component's body by its features, a face, edge or
  vertex to that component's of the same name, else at the same place,
  and a sketch or construction geometry by the feature map. The row's
  `matched` is `name`, or `geometry` when the occurrence or the geometry
  was found by place. A pick the paired component has no match for is
  marked on that component's first body (as an unmatched pick on the
  replacement is, `matched` null). Without a paired component (or one
  without bodies) the path is cut at the replaced occurrence and the pick
  is marked on the replacement ("its face was on a component inside the
  replaced one; …").
- **Drawings' references**, in all occurrences: a view's chosen or
  recorded bodies and its occurrence, annotations' and dimensions' picks,
  drawn lines' and lines' styles, the edge a local section's depth is
  measured to, a sheet's hatching choices, the leaders and offsets between
  its views, and a cut sheet's parts, whose occurrence path (from the
  drawing's component) goes into a component inside the replaced one.
  Their paths go through the paired occurrences, their bodies, faces and
  edges to the paired component's, matched as the picks are (the paths of
  comments, decals and selection sets into it go through the paired
  occurrences too; their bodies and faces follow where a drawing's or a
  feature's reference renamed the same ones). Each annotation's pick is a
  row of the answer with `feature` null and `drawing` the drawing's id
  (`D1`), `feature_name` the drawing's name and `slot` its view and
  annotation (`view 1, annotation 3`), or the link between views
  (`link 2`); what a view records it shows, a sheet's hatching and a cut
  sheet's parts are re-pointed without a row unless they have no match
  (`slot` `view 1`, `hatching`, `part 4`). A
  reference without a match keeps its path and names and is listed with
  `matched` null ("… the drawing reports it as not found until it is
  picked again"); the drawing then reports it as it reports any body or
  face it does not find. Such a replace keeps the old component and
  changes no drawing. Drawings of a component inside the replaced one go
  with that component.

The bodies, faces and edges of the replaced component itself that
drawings and cut sheets name follow too, matched as joints' picks are,
and the sketch marked on a cut sheet's part becomes the replacement's by
the feature map; what has no match keeps its name, and the drawing
reports it.

A body, face or edge of a component inside the replaced one is renamed
for the stores beside the timeline only when that component goes with
the replaced one (placed nowhere else).

Code: `core/model/src/document/replace_component/inner_refs.rs`
(`InnerRefs`), `replace_component.rs` (`replace_plan`, `drawing_refs`,
`repath`), `replace_component/picks.rs` (`Through::Inside`,
`Outcomes::tails`), `replace_component/inner.rs` (`InnerMap::paths`,
`inner_paths`, `going`). Tests:
`core/model-tests/links/src/replace_component_inner_4154_tests.rs` (mock
kernel: a sketch of the root on a face of the board's header J1 and a
drawing with a linear dimension between two faces of J1's body, through
the board's occurrence and J1's; replaced by the same `.kicad_pcb` in
another folder, both are on the new J1's faces of the same names through
the new J1, the view's recorded J1 body too, the rows `name`, and one undo
brings them back; replaced by a design without components inside, the
sketch is marked on it with its path cut and the dimension keeps its
picks, all listed as unmatched).

### An angle's arc run on to its value

An angle annotation's value moved by its `text_offset` beyond the ends of
its arc (its direction from the corner outside the sweep) gets the arc run
on at the same radius from the nearer end to the value's middle
(`angle_run_on` in `core/model-drawing/src/annotate.rs`), as a linear
dimension's line runs on to a value beyond its extension lines. With
`arrows` `"outside"` it continues from the end of the arc's run-on past
the arrow. Under ASME a value that lies on the run-on's circle breaks it
as it breaks the arc. A value within the sweep draws the arc, its arrows
and its extension lines with no run-on; the exports write the run-on as
the sheet shows it. Test:
`core/model-drawing/src/annotate_angle_run_on_tests.rs` (ISO and ASME,
inside and outside arrows, the value beyond either end, to the value's
middle; values within the sweep without a run-on).

## Snap to Grid

A drawing keeps a grid and a switch with its Drawing settings
(`DrawingDefaults`, saved with it): `edit_drawing` takes `grid` (the step,
paper mm, 0.1 to 100; `null`: 5 mm) and `snap_grid` (true or false).
Refused in words: `a drawing's grid step is 0.1 to 100 mm`. The `drawing`
query answers both, `grid` as the step in use (5 when the drawing has
none of its own).

The grid of the sheet runs through the sheet's origin (its lower left
corner); the grid of a view has the same step and runs through the view's
`place` (the component's origin as the view sees it, a detail's centre),
so that what is placed on it keeps its place on it when the view moves. A
view whose place lies on the sheet's grid has its grid on the sheet's.
The grid's points are drawn by the application on the screen only: the
sheets the model draws, prints and exports (PDF, SVG, DXF, DWG) have no
grid.

### What `drawing_snap` snaps

The commands place exactly where they are told; the `drawing_snap` query
([Dimension spacing](drawing-annotations.md#dimension-spacing)) says where
a placing click or a drag snaps. While the drawing's `snap_grid` is on and
the query is not `free`:

- `add_drawing_annotation` with its `at`: an annotation with a place of
  its own on a view (every type but center marks, centerlines, center
  patterns and edge extensions) to the nearest point of its view's grid,
  an angle's arc to a radius of whole steps on the line from its corner
  through the click; a table (`hole_table`, `parts_list`, `bend_table`)
  and a `text` on the sheet (a `text` drawn in a view: its view's grid)
  to the sheet's grid. The answer: `{"at", "snapped": true, "grid":
  step}`, a dimension's with what it says of the dimension placed
  (`type`, `line_offset`, `label`, …) but no `spacing`: on the grid, the
  grid takes the place of the spacing snap.
- `edit_drawing_annotation` with its `move`: the annotation's placing
  point (`mitcad_model_drawing::annotate::placing_point`: a dimension's
  line under its text, an ordinate's end, a leader's text, a table's
  place) to the grid point nearest where the drag takes it, a text note's
  or a text's place likewise. A note's, a datum label's, a frame's, a hole
  callout's or an edge break symbol's leader snaps to 45 degrees where it
  would, its text then moved along the leader to the grid's line across
  it (`angle` and `grid` in the answer; only `angle` where the leader
  would not keep its angle so). The answer's `move` is the drag that puts
  it there, with `snapped` and `grid`.
- `edit_drawing_view` with its `move`: the view's place to the nearest
  point of the sheet's grid; a view aligned with its parent only along
  its parent (its other coordinate as dragged: the command keeps it in
  line); a linked drawing view's place too. Answer: `{"move", "snapped",
  "grid"}`; while Snap to Grid is off or `free`, the move as given with
  `"snapped": false`. A view that is not there is refused.
- **A point** instead of a command: `{"drawing", "at": [x, y], "view"?:
  id, "along"?: "x" | "y"}` (sheet mm). `at` goes to the nearest point of
  the sheet's grid, or of the grid of `view` (a view or a linked drawing
  view: the same step through its `place`) when given; with `along` only
  that sheet coordinate snaps, the other stays as given. Answer: `{"at",
  "snapped": true, "grid": step}`; while Snap to Grid is off or free
  `{"at": as given, "snapped": false}`. Refused in words: both a
  `command` and a `point` (`drawing_snap snaps a command or a point, not
  both`), a point that is not two numbers, a view the drawing does not
  have. The application asks it for a Line's or an Arc's click (In the
  View Clicked: the grid of the view clicked first; On the Sheet: the
  sheet's; a drawn line's or arc's end dragged: on the grid of its view
  or the sheet's), a break's side (the sheet's, `along` its Direction:
  Horizontal `x`, Vertical `y`; a view turned a quarter carries its
  breaks into its turned frame, so Horizontal is the sheet's x on every
  view), a detail circle's middle and edge (the sheet's), and a dragged
  label's or letter's anchor where the drag takes it (the sheet's).

`drawing_snap`'s answer to a placing click (`add_drawing_annotation` with
`at`) also gives `label`, what the annotation writes there as the sheet
writes it (a dimension's value with its prefix, decimals and tolerance,
its own words before and after), and a dimension's `value` (mm or
radians); neither when it would be broken. The application shows them in
its preview (`drawing_spacing.rs`, `snap_new`;
`drawing_annotations.rs`, `placed_label`).

Several selected items dragged together are moved by one snap, the one of
the item the drag starts on: the application asks `drawing_snap` for that
view's or annotation's `move` and gives the answer's `move` to every
`edit_drawing_view` and `edit_drawing_annotation` of the selection (an
annotation whose view moves with the selection keeps its place on its
view's grid and is not asked).

While Snap to Grid is off or the query is `free`, every click and drag
goes where it is given: a dimension snaps to its spacing ([Dimension
spacing](drawing-annotations.md#dimension-spacing)), a leader to 45
degrees, and a view goes where it is asked. A break's gap, a detail's
Center X, Center Y and Radius and the drag of its circle never snap to the
grid. A section's line does ([A point sliding along a
line](#a-point-sliding-along-a-line)).

### New views on the grid

`add_drawing_view` takes `on_grid` (a boolean; false when left out): with
`true` the place it works out for the new view snaps to the drawing's grid
while its Snap to Grid is on, an aligned view's along its parent only (its
other coordinate in line with the parent); a revolved cross-section stays
on its line. `add_linked_drawing_view` takes `on_grid` the same way: the
linked view's place on the sheet's grid.

### Labels and letters moved

A section's label (`SECTION A-A`), a detail's (`DETAIL B (2:1)`) and any
view's own `label` is drawn under the middle of the view's box, moved by
the view's `label_offset` (sheet mm), which `edit_drawing_view` sets:
`label_move` (a drag: added to it) or `label_offset` (where it goes; `[0,
0]` puts it back under the view; undo step `Move the label of view 2 of
Drawing1` when nothing else changes). The offset is from the label's own
place, so it moves with the view. The `drawing` query lists each view's
`label_offset` (null when it was not moved) and, on the sheet asked for,
its `label_box` (on the sheet, where the application starts a drag) and
`label_at`: the label's anchor (the middle of its text's baseline, moved
by its `label_offset`). Files: a view's `label_offset`, left out when
none.

A detail's letter beside its circle on its parent is moved on its own as
a section's: `edit_drawing_view` takes `letter_move` with `end` 0 and
`letter_reset` 0 on a detail view (undo `Move a letter of view 3 of
Drawing1`, `Reset a letter of view 3 of Drawing1`); kept in its
`letter_offsets`' first (the second stays zero), from its place up and
right of the circle, so that it follows the circle when the circle or the
parent moves; saved with the drawing. Its `letter_boxes` has one box.
Refused in words: end 1 (`a detail has one letter, the first`), a view
without a letter to move (`only a section, a detail or an auxiliary view
has a letter to move`); a file with a detail's second offset not zero: `a
detail has one letter`. The `drawing` query's views on the sheet asked for
give `letter_at`: a section's two letters' anchors (the line's start's
first, as `letter_boxes`) or a detail's one letter's (`[[x, y]]`, the
start of its text's baseline). A drag snaps by asking `drawing_snap` the
`point` for the anchor plus the drag and sending the difference as
`label_move` or `letter_move`'s `by`.

Code: `core/model-drawing/src/grid.rs` (the grid's arithmetic and the
snaps), `annotate::placing_point`, `core/model-api/src/drawing_spacing.rs`
(`drawing_snap`, `snap_point`, `snap_new`), `core/model-api/src/drawings.rs`
(`edit_drawing`, `add_drawing_view`'s `on_grid`, `edit_drawing_view`'s
letters, `label_move`, `label_offset`, the sheet's `label_at` and
`letter_at`), `mitcad_model_drawing::compose` (`PlacedView::label_group`,
`PlacedView::label_at`, `detail_letter_at`, `detail_letter_box`,
`DetailMark::letter_offset`). Tests:
`core/model-tests/drawing-views/src/grid_snap_tests.rs` (the mock kernel:
the grid and the switch kept, refused out of range, saved and read back,
undone; a view dragged lands its place on a 5 mm point, free and off as
dragged; a projected view snaps along its parent only and stays in line;
a new view placed `on_grid` takes a grid point, its projected view along
it; a dimension's line and text, and a note's text, land on the view's
grid (through its place, not the sheet's origin) and stay on it when the
view is dragged onto the sheet's grid; a text on the sheet snaps to the
sheet's grid), `core/model-tests/drawing-views/src/grid_picks_tests.rs`
(points, labels, letters, Line, Arc, Break and Detail View),
`core/model-tests/drawing-views/src/silhouette_tests.rs` (a section's and
a detail's labels dragged, moved with their views, put back and kept in
the file), the unit tests of `grid.rs`; the Linux UI test
`tools/ui-drawing-snap-grid-test.sh`.

## Inserted drawings of many segments

A drawing inserted with `sketch.import_dxf` keeps every polyline segment
as its own line or arc (nothing fitted, joined or simplified), so a
detailed drawing is tens of thousands of points and curves, and an
extrusion of a long outline gives names that spell every segment of the
outline (its caps, and each edge and vertex on them). What keeps such
sketches and names quick:

- **Entity lookups.** Entities are in the order of their ids as made, so
  `SketchDef::entity` (`core/sketch/src/def.rs`) halves them first and
  goes through them only for an entity elsewhere; the `sketch` query
  gathers the projected curves once, not per segment of each region.
- **The insert's answer.** `sketch.import_dxf` and `sketch.import_svg`
  answer `region_count`, the profiles the sketch has after the insert, so
  the window's log line needs no whole `sketch` query.
- **Long region keys.** A `RegionKey`'s text is written when the key is
  made and shared by its copies (`core/model-base/src/topo.rs`), not at
  each ordering, match or call into the geometry library of a name that
  holds it; a key of 512 characters or more read from text is kept per
  thread (the last 64), so the edge names of one cap read back share one
  key instead of building its segments for each edge. Names, their text
  and their order do not depend on it.

Tests: `entity_lookup_4966_tests` (`mitcad-sketch`),
`a_long_outline_key_is_written_once_and_read_back_shared`
(`mitcad-model-base`, `topo.rs`), `sketch_dense_dxf_4966_tests`
(`model-tests/sketch`: a generated drawing of 22 000 polyline vertices).

Each stage is timed with the real kernel by `cli.dense_dxf_timing`
(`tools/cli/dense-dxf-timing-test.py`, label `timing`): a generated
drawing of 22 571 polyline vertices inserted (Insert DXF at most 3 s, the
`sketch` and `profiles` queries at most 1 s each; exactly its 22 571 lines
and arcs, 27 621 sketch points (the shared vertices and the 5050 arc
centers) and 203 profiles); a generated design of a 777-segment outline
with two pockets: each pocket's depth edited (at most 3 s each), a new
sketch on XZ and one on XY (at most 1 s each), a line in the first (at
most 1 s) and the top face's outline projected into the second (at most
3 s; exactly its 777 curves). With the reported files under
`MITCAD_MITCAD_REPORTED` (found by content id, never committed) the same
stages on them. Every stage's time is printed before the limits are
checked.

## Tangent lines of a Flat Pattern view

A Flat Pattern view (and a base view showing a Flat Pattern) draws its
bends' tangent lines as thin lines, the pen of edges between faces that meet
smoothly, when the view draws tangent edges for its body: the view's
Tangent Edges, or the body's own choice of tangent edges. With Tangent
Edges off none is drawn; Bend Notes, the bend lines and their notes do not
change with it.

- **Which lines.** Each bend's two tangent lines of the Flat Pattern (the
  lines where its strip meets the flat regions beside it; a Contour Roll's
  arcs, of its section and of its path, are such bends too), placed through
  the pattern's frame and the view's placement as its bend lines are. A
  kerf bend (whose slits stand for it) and a bend of no allowance have
  none.
- **Only on the material, each once.** A line is cut where it crosses the
  outline or a hole and kept only where material lies on both its sides, so
  that no piece runs over a cut-out or along the outline (a relief's
  bottom); two bends meeting at one line (two arcs of a path one after the
  other) draw it once. The kernel's projection of the blank draws none of
  these lines itself (the developed faces meet in one plane there), so a
  line is not drawn twice.
- **The query.** The `drawing` query's `flat_pattern` entry of the view
  has `tangent_edges` (whether the view draws them for its body) and
  `tangent_lines`: each line's ends on the sheet (`line`) and its `pen`;
  empty with Tangent Edges off. Its `bend_lines` are as before.
- **Everywhere the view goes.** The lines are edges of the view like its
  projected ones: a detail's circle and breaks cut them, and the sheet,
  PDF, SVG, print, DXF and DWG draw them.

Code: `core/model-api/src/drawing_flat.rs` (`tangent_lines`,
`flat_lines`), `core/model/src/sheet/flat.rs`
(`FlatPattern::drawn_tangents`, `interior_lines`). Tests:
`flat_tests.rs` (`tangent_lines_run_only_inside_the_material_each_once`),
`model-tests/drawing-views` `flat_pattern_view_tests.rs`
(`a_flat_pattern_view_draws_its_bends_tangent_lines_with_tangent_edges`: a
U channel rolled along a line, an arc and a line, its six tangent lines on
and none off, with Flip, shading, Bend Notes off, a reopened design and
the DXF export).

## Previews of views being placed

The `drawing_view_preview` query answers the view an
`add_drawing_view` command would add, worked out and placed exactly as the
command does it (the same code: its subject, direction or camera, frame,
explode, style, scale with `"fit"`, a projected view's side from `at`, a
section's plane, a detail's circle, an auxiliary view's edge, `on_grid`
and the alignment with its parent), without keeping anything: no view, no
undo step. The application draws it under the pointer while a view tool
places a view.

```json
{"query": "drawing_view_preview",
 "command": {"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
             "at": [200, 120], "on_grid": true},
 "pixel": 0.25, "limit": 20000, "cached": false}
```

- `command`: the `add_drawing_view` command, with `at`; refused for any
  other command (`drawing_view_preview previews an add_drawing_view`) and
  as the command itself is refused (a cut sheet, a linked view's parent,
  nothing of the design shown, …).
- `pixel` (sheet mm, 0.2 when left out, above zero): the lines' points
  lie that close to their curves, points closer than it to the one kept
  before are merged, and a line inside one pixel is left out. `limit` (20
  000 when left out): past that many points the shortest lines are left
  out (`thinned`).
- `cached`: only from the projection cache; `{"uncached": true}` when the
  view (or a view it comes from) would need the kernel, which is not
  asked. The application asks so first, then without it in a job.

The answer: `drawing`, `sheet`, `view` (the id it would get), `type`,
`place` (its place, as the command would keep it), `scale` (sheet mm per
model mm), `box` (its box on the sheet, two corners), `lines` (its visible
edges and its cut faces' outlines, each a polyline of sheet points
relative to `place`; no hidden edges, no shading), `points`, `thinned`,
`offset` (its place before the grid and its line, less `at`), `motion`
(`free`; `along`, with `along` a unit direction on the sheet: kept in line
with its parent, it moves along the line through `place` only; `fixed`: a
revolved cross-section on its line), `grid` (the step its place was
snapped to, when it was), a projected view's `side`, and `projections` as
a drawing command's.

**Moved without asking again.** For another `at` with the same key (the
command's other fields; for a projected view the same `side`, for an
auxiliary view the same side of its edge) the view lands at
`at + offset`, on the grid of step `grid` through the sheet's origin when
the answer has one, then on the line through `place` along `along`
(`motion: along`) or at `place` (`fixed`): where `add_drawing_view` puts
it, with the same `lines` about its place. The projection's cache key has
no place in it, so asking again at another point, and the command after
the preview, project nothing again (the projections say `cached`).
Nothing of the sheet is shaded for a preview: shading is no part of a
projection's key.

Code: `core/model-api/src/drawing_view_preview.rs` (`view_preview_json`,
`preview_lines`), `core/model-api/src/drawings.rs` (`define_added_view`,
which `add_drawing_view` uses too; `preview_added_view`, `AddedMotion`).
Tests: `model-tests/drawing-views` `view_preview_5931_tests.rs` (a base
view at 1:2 along another direction and one fitted, a projected view
above its parent, a section at 2:1, a detail at 3:1, an auxiliary view:
each where and as large as the command then places it; moved from one
answer to another point on the grid, where the command places it, with
nothing projected again; the cache-only answer, the limit, the
refusals).

## Title block lines' Width and Pattern

A line of a template's title block has the Width and the
Pattern a line drawn on a sheet has, and a Pattern Scale of its own:

- **In the template.** A thin continuous line of scale 1 is its four
  numbers, `[x0, y0, x1, y1]`, as every line before, so that existing
  templates, designs and the built-in ones read, write and draw as
  before. Any other line is an object: `{"points": [x0, y0, x1, y1],
  "width": "thick", "pattern": "dashed", "pattern_scale": 2}`, `width`
  `thin` (left out), `thick` or `extra_thick`, `pattern` `continuous`
  (left out), `dashed`, `chain` (Center Line) or `phantom` (Long Dash
  Double Dot), `pattern_scale` more than 0 and at most 100 (1, left
  out). `edit_drawing_title_block`, `save_drawing_template`, the
  libraries' files, `drawing_templates` and the `drawing` query's
  `title_block_layout` keep them so; anything else is refused (another
  width or pattern, another key, a scale of 0 or more than 100).
- **Drawn.** Each line with the pen a sheet's Line of that Width and
  Pattern takes (`sketch_pen`: `dashed_thick`, `chain`, …), the drawing's
  Line Widths applying; its dashes and gaps `pattern_scale` times its
  pen's. The `drawing` query gives a scaled line its `dash_scale` beside
  its `pen` (left out at 1; the application multiplies the pen's `dashes`
  by it), the PDF and the SVG (which print uses) write the dashes scaled,
  the DXF writes the line on its pen's layer with its own linetype scale
  (group 48). A continuous line has no dashes: its scale draws nothing.
  The frame and the block's outline keep their 0.5 mm Frame pen.
- **Import Template….** A line of the drawing read takes its Pattern from
  its layer's line type (DASHED or HIDDEN: Dashed; CENTER, CHAIN or
  DASHDOT: Center Line; PHANTOM, DIVIDE or DASHDOTDOT: Long Dash Double
  Dot) and its Width from its layer's line weight (up to 0.3 mm Thin, up to
  0.6 mm Thick, more Extra Thick), so that a sheet MitCad exported reads
  back as it was drawn; its scale is 1.

Code: `core/model/src/drawing/template_def.rs` (`BlockLine`),
`core/model-drawing/src/template.rs` (`title_block`),
`core/model-drawing/src/sheet.rs` (`Group::scaled_line`,
`Group::dash_scales`), the writers `pdf.rs`, `svg.rs`, `dxf.rs`,
`core/dxf/src/writer.rs` (`Entity::linetype_scale`),
`core/model-drawing/src/template_import.rs` (`width_of`, `pattern_of`).
Tests: `model-tests/drawing` `title_block_tests.rs`
(`a_block_line_s_width_pattern_and_pattern_scale_are_kept_and_drawn_everywhere`),
`template_import.rs`
(`a_block_line_takes_its_layer_s_line_type_and_weight`).

## Hidden lines and center marks

A view can leave out single lines, the lines of a body or of a
component's bodies, and single automatic centre marks and centrelines
(in a knurled or busy area, a few centrelines among many),
and draw lines in a color of their own; several edges take one choice at
once. These are the view's [line styles](#line-styles-in-drawing-views),
kept by the model's names, so they follow the model; no layers. Lines
are left out, colored and edited several at once with `edit_drawing_line`'s
`shown`, `color` and `edges`
([Line styles in drawing views](#line-styles-in-drawing-views)).

| Command | Fields | Result |
|---|---|---|
| `show_drawing_lines` | `drawing`, `view` | `drawing`, `view`, `shown` (how many choices drew their lines again); undo step `Show all lines in view 1 of Drawing1`; none left out changes nothing |
| `hide_drawing_center_mark` | `drawing`, `view`; `at` (a sheet point on the mark's arms or on the centreline as drawn, its gaps too) with `within` (sheet mm, default 1.5), or `body` (with `occurrence`) and `edge` (a circle the mark marks) or `face` (a round face the centreline runs along) | `drawing`, `view`, `mark` (as kept); undo step `Hide center mark in view 1 of Drawing1`; one hidden already changes nothing |
| `show_drawing_center_marks` | `drawing`, `view` | `drawing`, `view`, `shown` (how many); undo step `Show all center marks in view 1 of Drawing1`; none hidden changes nothing |

| Query | Fields | Result |
|---|---|---|
| `drawing_center_mark` | `drawing`, `view`, `at`, `within` (as `hide_drawing_center_mark`'s) | `drawing`, `view`, `mark`: what `hide_drawing_center_mark` would keep, null where the view draws no automatic mark there or its Center Marks is off (the menu's Hide) |

```json
{"cmd": "edit_drawing_line", "drawing": "D1", "view": 1, "shown": false,
 "edges": [{"body": "F2.b0", "edge": "E{…}"}, {"body": "F2.b0", "edge": "E{…}"}]}
{"cmd": "hide_drawing_center_mark", "drawing": "D1", "view": 1, "at": [110, 140]}
{"query": "drawing_center_mark", "drawing": "D1", "view": 1, "at": [110, 140], "within": 1.5}
```

- **Lines left out.** A choice with `shown: false` (`LineStyle::shown`,
  written only when false) leaves the lines of what it names out of the
  view: its visible lines and its hidden ones (the dashed lines of a view
  with Hidden Edges that lie on the edge, or the body's), on the sheet, in
  print and in the PDF, SVG, DXF and DWG files, and the picks see the
  view's lines without them; the view's box, its other lines and the
  other views stay as they were.
  An edge's choice wins over its body's, so one edge of a body left out
  can be drawn again. The `drawing` query's view gives `lines_hidden`, how
  many of its choices leave lines out (the panel's count).
- **Colors.** `color` draws the visible lines in one of the annotations'
  colors (`LineStyle::color`, left out for Auto); the sheet gives each
  color's lines of a view a group of their own after the view's group,
  `class` `view-lines` with the view's `id` and the group's `color`
  (`#ff0000`); the PDF, SVG and print draw them in it, and the DXF and DWG
  put them on layers of their own, `VIEW_LINES_<COLOR>_<pen's layer>`
  (`VIEW_LINES_RED_VISIBLE`), in the color's index with the pen's line
  type and weight, as a colored annotation's.
- **Several edges.** `edges` gives each listed edge the same fields in
  one undo step (`Edit lines in view 1 of Drawing1`); with `reset`, each
  choice goes.
- **Back again.** `show_drawing_lines` (*Show All Lines*) sets every
  choice of the view shown; `reset` of a body's or an occurrence's choice
  (*Reset to View Style* of Its Body or Its Component) also draws again
  the lines of the edges (and bodies) it covers that were left out.
- **Centre marks.** `hide_drawing_center_mark` keeps the mark in the
  view's `hidden_marks` (`DrawingView::hidden_marks`, `HiddenMark`): a
  centre mark by an edge of its circle (concentric circles share one mark:
  any of them names it), a centreline by a round face along it (the faces
  of a stepped shaft share one: the whole centreline goes), each of its
  body where its occurrence places it, so it stays hidden when the model
  changes and while Center Marks is off and on again. The picks, the
  snaps and the ends a dimension takes no longer find it. A component's
  copied drawing maps them, an occurrence moved takes their paths along.
  The `drawing` query's view gives `hidden_marks`.

Refused: `hide_drawing_center_mark` on a view whose Center Marks is off,
where no automatic mark lies within `within` of `at`, `at` together with
names, a body without an edge or a face or with both; a cut sheet.

Code: `core/model-api/src/drawing_lines.rs`, `LineStyle` and `HiddenMark`
in `core/model/src/drawing/def.rs`, `LinePens::look` and `COLORED_LINES`
in `core/model-drawing/src/compose.rs`, `shown_marks` and
`automatic_mark_near` in `core/model-api/src/drawing_annotations.rs`.
Tests: `core/model-tests/drawing-views/src/line_style_tests.rs`
(`a_hidden_edge_is_left_out_follows_the_model_and_comes_back_with_show_all_lines`,
`three_edges_take_one_choice_in_one_undo_step`,
`one_automatic_centerline_is_hidden_while_the_others_stay`),
`app/tests/drawing_tools.cpp` (the commands the dialog and the menus
give). The application: Edit Line… (*Show line*, *Color*, several edges
picked with Ctrl+click), Hide on an automatic centre mark's menu, and the
view panel's *Show All Lines* and *Show All Center Marks*
(app/COMMANDS.md, "Hidden lines and center marks").

## Model space view numbers

A model space view (a base view whose subject is `model_space`) has a
number of its own, `model_space_number`, by which the application names
it: Model Space View 1 is the drawing's first one, whatever views of the
3D model the drawing has. The other views are named by their ids. The
same value is in the `drawings` query's `contents` (beside
`model_space`), in the `drawing` query's `views`, in
`linked_drawing_views` and, as `source_model_space_number`, on a linked
view of one.

- It is not the view's id: every command and query takes `view`, the id.
- It is given when the view is made and kept while other views are added,
  hidden or deleted; undo gives a deleted view its number back. A new
  view, a copied one too, takes the number after the drawing's largest.
- The undo steps of a view's edits name it by this number (`Hide Model
  Space View 1 of Drawing1`, `Change the layers of Model Space View 1 of
  Drawing1`), another view by its id (`Hide view 1 of Drawing1`).
- A design file keeps it with the view. One saved before it opens with
  its model space views numbered 1, 2, … in the order of their ids, over
  all sheets of the drawing.

Code: `core/model/src/drawing/view_numbers.rs`
(`Drawing::number_model_space_views`, called by
`Drawing::upgrade_drafting`). Tests: `model-tests/drawing`
`model_space_view_name_5591_tests.rs`.

## A point sliding along a line

[`drawing_snap`](drawing-annotations.md#drawing_snap) of a `point` takes
`slide`, a direction on the sheet (`[dx, dy]`, any length but none):

```json
{"query": "drawing_snap", "point": {"drawing": "D1", "at": [232.4, 177.1], "slide": [0, 1]}}
```

While the drawing's Snap to Grid is on and the query is not `free`, the
point stays on the line through `at` along that direction and goes to the
nearest place on it where the coordinate that changes most along the
direction (x where both change alike) lies on the grid, the sheet's or that
of `view`: along the sheet's y the nearest grid y, `at`'s x kept; on a
diagonal through a grid point the nearest grid point on it. Answer as for
any point: `{"at": [232.4, 175], "snapped": true, "grid": 5}`; while Snap to
Grid is off or `free`, `at` as given with `"snapped": false`. Refused in
words: `slide` with `along` (*a point to snap keeps one coordinate or slides
along a direction, not both*) and a direction without a length (*the
direction a point to snap slides along has a length*).

The application asks it for a section's line on the sheet's grid, near no
point of its parent: an end turned onto a multiple of 45 degrees from the
corner before it (`slide` the line's direction), an offset section's end
along its leg and a leg's middle across the leg; a point of the line that is
not turned asks without `slide`. `add_drawing_view` and `edit_drawing_view`
take the section's `line` or `path` exactly as given.

Code: `core/model-drawing/src/grid.rs` (`slide`),
`core/model-api/src/drawing_spacing.rs` (`snap_point`). Tests:
`core/model-tests/drawing-views/src/grid_picks_tests.rs`
(`a_point_slides_along_a_direction_to_the_grids_line`). The
application:
[app/COMMANDS.md](../../../../app/COMMANDS.md#snap-to-grid-for-a-sections-line-mitcad6124).

## Bodies and components hidden in a view

Every view of the model (a base view, a projected, auxiliary, section or
detail view) keeps a list of its own of what it alone does not draw: a body
where an occurrence places it, or an occurrence with everything it places,
bodies added to it later too. The list holds for that view, never for the
views made from it. A view of a Flat Pattern, a view of the model space, a
linked view and a cut sheet have none. The application's Hide Body, Hide
Component and Show Hidden send it.

`edit_drawing_view` takes, beside its other fields:

| Field | |
|---|---|
| `hide_placements` | what to hide: a list of `{"body": "F2.b0", "occurrence": "O1"}` (a body where that occurrence path places it; a body of the drawing's own component without `occurrence`) and `{"occurrence": "O2"}` (all the occurrence places) |
| `show_placements` | what to show again, named the same way; an occurrence with what is hidden within it |
| `in_views` | the views these two change: `"this"` (the view named; as when left out), `"all"` (every view of the drawing, on all its sheets, that has what is named) or `"others"` (all of them but the view named) |
| `hidden_placements` | instead of the three: all the view hides (`[]` shows everything again: Show All) |

```json
{"cmd": "edit_drawing_view", "drawing": "D1", "view": 2, "hide_placements": [{"occurrence": "O2"}], "in_views": "others"}
→ {"drawing": "D1", "view": 2, "hidden_placements": [], "changed_views": [1, 3]}
{"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "show_placements": [{"occurrence": "O2"}]}
{"cmd": "edit_drawing_view", "drawing": "D1", "view": 3, "hidden_placements": []}
```

The answer has the list of the view named (`hidden_placements`) and the
views changed (`changed_views`). The command is one undo step: `Hide a
component in view 2 of Drawing1`, `Hide a body in all views of Drawing1`,
`Hide a component in all views but view 2 of Drawing1`, `Show a component in
view 2 of Drawing1`, `Show all bodies and components in view 2 of Drawing1`;
nothing changed, no step. An occurrence hidden takes the place of what the
view hid within it.

The `drawing` query gives each view's `hidden_placements` (`[]` for none)
and, for a view that hides something, `hidden_placement_names` in the same
order: `name` (the body's, null for an occurrence), `occurrence_name`
(`Pin:1`, null for a body of the drawing's own component) and `gone` (the
design has it no more). The design file has a view's list only when it is
not empty.

- **Drawing.** What a view hides is taken out before the view is projected,
  so it hides nothing behind it, has no hatching, threads, weld beads or
  trail lines, and is not picked, printed or exported. The view stays where
  it is, at its scale. The list is a layer over the subject of the view's
  base view ([Views](#views)), which stays as it is, and works beside the
  3D view's visibility and a view's Display State.
- **A view that hides all it would draw** has a `box` 30 mm wide and high
  about its place, so that its menu can be opened there.
- **Annotations** that hold on to a hidden body in that view (dimensions,
  balloons, notes, centre marks) are kept and listed with `shown: false`,
  without a warning and not drawn; they are drawn again when the body is
  shown. A new annotation on a hidden body is refused ("the view hides the
  body this is on: show the body in the view first"). A line style or a
  hatching of a hidden body is kept too.
- **Bill of Materials:** the rows, quantities and item numbers of the view's
  list count what it hides. A hole table lists the holes the view draws.
- **Out of date:** what a view hides is neither `missing` nor `gone` in it
  ([Views](#views)); Update from Model keeps the list.
- **Refused:**
  - a view of a Flat Pattern or of the model space ("a view of a Flat
    Pattern or of the model space hides no bodies of its own");
  - what the view does not have ("the view does not show that body", "… that
    component"; the ids in the detail), or does not hide ("the view does not
    hide that component");
  - a body to show whose component is hidden ("the component it lies in is
    hidden in the view: show the component");
  - an entry that names nothing ("what a view hides is a body or an
    occurrence");
  - `hidden_placements` with `hide_placements` or `show_placements`, and
    `in_views` without either.

What lies under a point of a view, named as `hide_placements` takes it:

| Query | Fields | Result |
|---|---|---|
| `drawing_body_at` | `drawing`, `view`, `at` (sheet mm); `picked` (optional): bodies picked on the view, a list as `hide_placements`' | `drawing`, `view`, `body`, `occurrence`, `name`, `occurrence_name`, `bodies`, `components`, `other_views` (`bodies` and `components`: counts); `body: null` and nothing more where no body lies |

```json
{"query": "drawing_body_at", "drawing": "D1", "view": 1, "at": [150, 180]}
→ {"drawing": "D1", "view": 1, "body": "F4.b0", "occurrence": "O2",
   "name": "Body1", "occurrence_name": "Pin:1",
   "bodies": [{"body": "F4.b0", "occurrence": "O2"}],
   "components": [{"occurrence": "O2"}],
   "other_views": {"bodies": 2, "components": 2}}
```

The body is the one of the edge a click there picks
([What a click takes](#what-a-click-takes)), else of the cut face there, else
of the face nearest the eye. When it is one of the `picked` bodies, `bodies`
lists them all, each once. `components` are the
occurrences the `bodies` lie in; `other_views` counts the drawing's other
views that draw any of them. `body` is null where no body lies, on a cut
sheet and for a view that hides no bodies of its own.

Code: `HiddenPlacement`, `DrawingView::hidden_placements` and
`DrawingSheet::hides_placements` in `core/model/src/drawing/def.rs`;
`core/model-api/src/drawing_hidden_bodies.rs`; `DrawingsOps::evaluate_views`
(`Evaluated::view_listed`) and `body_facing` in
`core/model-api/src/drawings.rs`; `ViewAt::hides` and `body_at` in
`core/model-api/src/drawing_annotations.rs`; `nearest_at` in
`core/model-drawing/src/shade_order.rs`. Tests:
`core/model-tests/drawing/src/hidden_placements_6258_tests.rs`. The
application:
[app/COMMANDS.md](../../../../app/COMMANDS.md#hide-a-body-or-component-in-a-drawing-view-mitcad6258).

## A sheet after Undo or Redo

Undo and Redo may take a sheet or its whole drawing away, or give the sheet
another place. An editor with work on the sheet that is not in the design
yet asks before the step runs:

| Query | Fields | Result |
|---|---|---|
| `drawing_sheet_after` | `drawing`, `sheet` (from 0), `step`: `"undo"` or `"redo"` | `drawing`, `drawing_stays` (whether the design still has the drawing), `sheet` (the sheet's place after the step, `null` when it is gone) |

```json
{"query": "drawing_sheet_after", "drawing": "D1", "sheet": 3, "step": "undo"}
→ {"drawing": "D1", "drawing_stays": true, "sheet": null}
```

Nothing is changed or computed. Without a step to take, or with one that
would be refused (while the design is edited in place, by the project's
design policy), the sheet stays where it is. A drawing or a sheet the design
does not have is refused. A sheet that differs in nothing between the two
states is found wherever it is; one the step itself changes is found at its
place, or by its name when the step also changes how many sheets the drawing
has. One renamed in a step that also adds or deletes sheets counts as gone.
A sheet linked to another by its views (a view on another sheet than its
parent) also changes with the order of the sheets, and is found by its name
and its views first.

Code: `Document::sheet_after_step` in
`core/model/src/document/sheet_after_step.rs`;
`core/model-api/src/drawing_sheet_after.rs`. Tests:
`core/model-tests/drawing/src/sheet_after_step_6420_tests.rs` and, for linked
sheets, `core/model-tests/drawing/src/move_views_6961_tests.rs`. The
application:
[app/COMMANDS.md](../../../../app/COMMANDS.md#a-title-block-being-edited-when-its-drawing-or-sheet-goes-away-mitcad6420).

## A sheet's zones

A template's `zones` (true; left out while false, so a template or a design
without it reads and writes as ever) marks the sheet's frame with zones:
fields named by a letter along the upright edges and a number along the level
ones, so that `A2` names a place on the sheet. `edit_drawing_title_block`
takes `zones` (as it is when left out), `save_drawing_template` keeps it, and
no built-in or imported template has it.

The sheet's size decides the fields:

| Size | Fields | Names |
|---|---|---|
| A4 to A0, and a size of its own (ISO 5457) | 50 mm long from the sheet's middle lines, an even number each way, the fields in the corners taking what is left: A0 24 x 16, A1 16 x 12, A2 12 x 8, A3 8 x 6, A4 6 x 4 | letters from the top down, numbers from the left |
| `ANSI_A` to `ANSI_E` (ASME Y14.1) | equal fields of the sheet: A 2 x 2, B 4 x 2, C 4 x 4, D 8 x 4, E 8 x 8 | letters from the bottom up, numbers from the right, so that the title block is in A1 |

The letters I and O are left out, and AA, AB, … follow Z. A sheet in portrait
has the same fields the other way round. A field ends at the frame; one that
lies wholly in a wide margin is none. A place where two fields meet is in the
one below or on the right.

The Fiducial column of an [inspection
table](drawing-annotations.md#inspection-balloons-and-tables)
names these fields too, also on a sheet without `zones`: there they are
counted over the whole sheet, whatever its margins.

A sheet draws them as the group `zones`, after `frame`: thin ticks from the
frame outward 5 mm long where two fields meet, and each field's letter or
number 3.5 mm high in its middle, along all four edges (A4: the top and the
right only, as ISO 5457 has it). In a margin narrower than 5 mm they are as
much smaller; margins under 2 mm are refused with `zones`. Exports (PDF, SVG,
DXF, DWG) and prints have them as drawn. They change neither the views' area
nor anything else on the sheet. The zones stand along the frame: with
`show_frame` false there are none, and `edit_drawing_title_block` then keeps
none.

**The zone in a label.** `edit_drawing_view` takes `show_zone` (bool, off for
a new view) of a section or a detail view; another view is refused. Its label
then ends with the sheet's number and the zone its mark is in on its parent
view, a detail by its circle's center, a section by the middle of its line as
drawn: `DETAIL A (4:1) (SHEET 1 A2)`. A label of its own (`label`) gets it
too. It is worked out whenever the sheet is drawn, so it follows the parent,
the circle and the line; a mark outside the frame is in the nearest zone. The
label stays as it is without zones on the sheet and while the parent is
hidden, as is a linked drawing view's. The `drawing` query lists each view's
`show_zone` and, on the sheet drawn, its `zone` (`"A2"`, null when its label
names none); its `label` is without the zone.

A view on another sheet than its parent ([Views moved to another
sheet](#views-moved-to-another-sheet)) names the parent's sheet and the zone
there, by that sheet's fields, whether its own sheet has zones or not:
`DETAIL A (4:1) (SHEET 1 A2)`, in an ASME drawing
`DETAIL A (4:1) SEE SHEET 1 A2`. It follows a change of the parent's sheet
(its size, its template, its zones) too. Without zones there, or while the
parent is hidden, the label names the sheet alone.

```json
{"cmd": "edit_drawing_title_block", "drawing": "D1", "zones": true,
 "title_block": {"width": 180, "height": 36}}
{"cmd": "edit_drawing_view", "drawing": "D1", "view": 3, "show_zone": true}
```

Code: `ZoneGrid` in `core/model/src/drawing/zones.rs`,
`SheetTemplate::zones_shown`, `DrawingView::show_zone`,
`DrawingSheet::zone_grid`, `DrawingSheet::zone_at`,
`DrawingSheet::label_in_zone`; `zones` in
`core/model-drawing/src/template.rs`, `section_middle` in
`core/model-drawing/src/compose.rs`; `label_zones` in
`core/model-api/src/drawing_view_zones.rs`. Tests:
`core/model-tests/drawing/src/zones_6959_tests.rs`,
`core/model-tests/drawing/src/zone_apart_7114_tests.rs`. The application:
[app/command-notes/drawing-zones.md](../../../../app/command-notes/drawing-zones.md).

## The scale that fits the sheet

`"scale": "fit"` takes one of ISO 5455's scales, 50:1 to 1:1000.

**A base view** (`add_drawing_view`, `edit_drawing_view`): the largest at
which the box of what it draws takes at most two fifths of the sheet's area
for views each way; when none does, the largest at which it fits in that
area. The box is of the bodies the view shows, without those it alone hides,
at their places in its explode view and in the frame it is oriented in. A
body without a size (empty, or unbounded) counts for nothing. A view that
draws nothing keeps the scale it has. The lines of an unbounded body that
have no end are not drawn, in any view.

**A layout** (`add_drawing`'s `layout`, `export_drawing`): the largest at
which the views fit beside the room of their dimensions, hole callouts and
hole table.

What is left beside the title block, the callouts or the hole table chooses
no scale when it is less than a tenth of the length it is part of. The scale
is then the largest at which the views' own boxes fit: a layout's in the
area for views, with the room around the views drawn together; where the
title block leaves no such area, on the whole sheet. `1:1000` is taken only
for what is that large.

When the views do not fit at the scale taken, `warnings` of the command's
result says `at 1:1 the views do not fit on the sheet`. A view's command has
`warnings` only then. The application shows it in the message band.

```json
{"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "scale": "fit"}
→ {"drawing": "D1", "view": 1, "warnings": ["at 1:1 the views do not fit on the sheet"]}
```

Code: `view_scale`, `layout` and `without_unbounded` in
`core/model-drawing/src/compose.rs`;
`box_fitting_scale` in `core/model-api/src/drawings.rs`. Tests:
`core/model-tests/drawing/src/fit_scale_6948_tests.rs`.

## Hide one edge of a view

An edge given `shown` alone in `edit_drawing_line` is left out of one view,
or drawn there again, and nothing else of its lines is chosen (the
application's Hide Edge and Show Edge…):

```json
{"cmd": "edit_drawing_line", "drawing": "D1", "view": 1, "at": [194.6, 82], "shown": false}
{"cmd": "edit_drawing_line", "drawing": "D1", "view": 1, "shown": true,
 "edges": [{"body": "F2.b0", "edge": "E{…}"}]}
```

- **Undo steps.** `Hide edge in view 1 of Drawing1`, `Show edge in view 1 of
  Drawing1`; for two or more `edges` `Hide edges …` and `Show edges …`.
- **What is kept.** The view's `lines` get a choice with `shown: false` and
  `plain: true` (`LineStyle::plain`, written only when true): only whether
  the lines are drawn is chosen. Shown again its choice goes (`line` null),
  unless its body's or its component's lines are left out: then it stays,
  so that the edge is drawn. While a plain choice is shown (after
  `show_drawing_lines` too) the edge's lines keep the view's own pens, a
  tangent edge's narrow one. A `width`, a `pattern` or a `color` given makes
  it a choice of a look, as before; an edge that has one keeps it while it
  is hidden and shown.
- **Picks.** A click takes no edge where the view leaves its line out, with
  Hidden Edges and Tangent Edges on too; a held press's `choices` list it,
  `undrawn` `left_out`. A dimension already on the edge stays.
- **Following the model.** The edge is kept by its body, occurrence and
  topological name, as every line choice is: it stays hidden when the
  design changes and through Update from Model, in that view alone. Gone
  from the design it is no warning of the view, and it is hidden still when
  it comes back.
- **The list.** The `drawing` query's view gives `hidden_edges` when it
  leaves out edges one by one, each `body`, `occurrence`, `edge`, `kind`
  (`line`, `circle`, `arc`, `curve`), `size` (a line's length, `40`; a
  circle's diameter, `Ø9`; an arc's radius, `R10`, in the sheet's units;
  null for another curve), `name` (the body's) and `occurrence_name` (its
  component's, null without one). Edges the design or the view has no more
  are left out of it, not of `lines_hidden`. `drawing_pick` with `pick` and
  `"want": "edge"` gives the lines of a hidden one (`items`), to mark it.
- **Lines on one another.** Lines are found by where they lie: where two
  edges of a body lie on each other in the view, hiding one hides the line
  they share. In a view projected from a triangulation, straight edges end
  to end may be drawn as one line, which hiding one of them leaves.

Code: `core/model-api/src/drawing_lines.rs`,
`core/model-api/src/drawing_hidden_edges.rs`,
`core/model-api/src/drawing_annotations/free_form_picks.rs`,
`EdgeSeen::Along` in `core/model-drawing/src/compose.rs`. Tests:
`core/model-tests/drawing-views/src/hide_edge_6952_tests.rs`,
`tools/cli/tests/drawing_notch_hide_edge.json` (`cli.drawing_notch_hide_edge`).
The application:
[app/command-notes/hide-edge.md](../../../../app/command-notes/hide-edge.md).

## Section Depth

How far behind its cut a section view shows, so that a rib or
a wall farther back does not clutter it. Without one it shows everything
behind the cut, as before.

| `depth` | Set by | What it does |
|---|---|---|
| model millimetres | `add_drawing_view` (`section`) | the new section view shows what lies within it behind the cut |
| model millimetres | `edit_drawing_view` | sets it; one undo step, `Edit view 3 of Drawing1` |
| `{"leg": k, "to": [x, y]}` | `edit_drawing_view` | as far as the sheet point on the parent lies behind the plane of the cutting line's leg `k` (0 the first, and a straight line's only one): the depth line dragged |
| `null` | `edit_drawing_view` | removes it |

```json
{"cmd": "edit_drawing_view", "drawing": "D1", "view": 2, "depth": 20}
{"cmd": "edit_drawing_view", "drawing": "D1", "view": 2, "depth": {"leg": 0, "to": [231.5, 150]}}
```

Refused: a depth not above 0 (`a section's depth is more than zero`, also of
a point on the cut or in front of it), one for a cross-section (`a
cross-section shows nothing behind its plane: only a section view has a
depth`), for a view that is no section (`view 1 has no section depth`), and
a leg the line does not have. A section view with a depth made a
cross-section keeps it unused, and shows it again as a section view.

**What is left out.** What lies farther behind the cutting plane than the
depth, along its normal; the cut faces and their hatching stay as they are.

- A section limited to its line (Only Along the Line, a half section): only
  within its stretch; beside it the part stays whole.
- An offset section: behind each leg's own plane, within its stretch.
- An angled section: behind each leg's own plane, of what the leg shows.
- A body left whole in the section (not sectioned) ends at the depth too.

The same everywhere the section is drawn: the projection, whose cache keys
on the depth, details of the section, a shaded view, cosmetic threads and
weld beads, the sheet and the PDF, SVG, DXF and DWG. A pick beyond it is
none, and an annotation on one is broken (`the edge lies beyond the
section's depth`, `the point lies beyond the section's depth`) until the
depth reaches it again; an edge that runs on beyond it ends there.

The color of a shaded section ends exactly where its lines do: at the
depth, at the cutting plane and at the ends of a line it is limited to, also
in the middle of an inclined flat face or a cone. What is left keeps its
light, and a face that crosses none of them is painted as in any other view
(`leg_facets` in `core/model-api/src/drawings.rs`, `triangle_pieces` in
`core/model-base/src/section_legs.rs`; tests:
`core/model-tests/drawing-views/src/section_shading_7142_tests.rs`).

**In the design and the queries.** The view's `kind` has `"depth": 20`, left
out without one: a file from before opens as it was. The `drawing` query
gives a section's `depth` (null without one) and, in its `cut_line`,
`depth_lines`: for each leg its index `leg`, the `line` on the sheet where
the depth ends behind it, parallel to the leg (an angled section's meet on
the planes halving its bends, and a leg whose line closes up there has
none), and `behind`, the way the depth grows. They are for the application's
handles; no group of the sheet draws them, and no export has them.

**The application.** Section Depth (mm) is a field of Section View's panel
and of a placed section view's, and the depth line of a selected section is
dragged on its parent; a section line's corners also turn along a straight
edge or square to it
([app/command-notes/section-depth.md](../../../../app/command-notes/section-depth.md)).

Code: `ViewKind::Section::depth`, `check_section_depth`
(`core/model/src/drawing/def.rs`), `CutPlane::depth`, `ViewSpec::beyond_depth`
and `within_depth` (`core/model-base/src/section_depth.rs`: picks and threads
ask the same; shading and beads are cut to `ViewSpec::leg_parts`), `depth_lines`
(`core/model-drawing/src/compose.rs`), `depth_behind_leg`
(`core/model-api/src/drawings.rs`), `depth_clip` (`geometry/src/drawing.cpp`)
and `section_path::cut` and `within_depth`
(`geometry/src/drawing_section_path.cpp`). Tests:
`core/model-base/src/section_depth.rs`;
`core/model-tests/drawing-views/src/section_depth_6983_tests.rs` (set,
dragged, removed, undone, saved, refused; each kind of line; a detail, a
dimension, the PDF, SVG and DXF); `geometry/tests/test_drawing_section_path.cpp`
(a rib 30 behind a straight, a limited, a half, an offset and an angled cut
of one and of three bends, without a depth and with 20).

## Views at the sheet's scale

The sheet's scale is its first base view's (on a sheet without one, its
first view's that is not a linked drawing's): what the title block's
`{scale}` gives (`DrawingSheet::title_scale_view`). A view can follow it:

```json
{"cmd": "add_drawing_view", "drawing": "D1", "sheet": 0, "type": "base", "direction": "top", "at": [300, 200], "scale": "sheet"}
{"cmd": "edit_drawing_view", "drawing": "D1", "view": 2, "scale": "sheet"}
```

- **Following.** The view is drawn at the sheet's scale, in its notation (an
  architectural scale's too), and changes with it in the same undo step.
  Views made from it follow it as they follow any parent. Another `scale`
  (a ratio, a number, `"parent"`, `"fit"`) ends it.
- **Which views.** Base views (a Flat Pattern's too), projected, section,
  auxiliary and detail views, and model space views
  (`drafting_add_viewport` and `drafting_edit_viewport` take
  `"scale": "sheet"`: [2D drafting](drafting.md#drafting_add_viewport)).
  Refused in words for the view whose scale is the sheet's, for a revolved
  cross-section (at its parent's) and for a linked drawing's view.
- **The query.** A view's `sheet_scale` is `true` while it follows; `scale`
  and `scale_text` are then the sheet's, `own_scale` is `false`.
  `sheet_scale_text` is the scale it follows or would follow (`"1:2"`),
  `null` for a view that cannot.
- **Deleting the first base view.** A follower that becomes the view whose
  scale is the sheet's keeps the scale it had, as its own. When another
  view becomes it, the followers take that one's.
- **Without `scale`** `add_drawing_view` works as before: a base view fits
  the sheet, but the first one of a sheet with a scale of its own takes that
  (below). The application's tools send `"sheet"` on a sheet that has a
  base view or a scale of its own.

### The sheet's own scale

A sheet can have a scale before it has a view: `scale` of
`add_drawing_sheet` and `edit_drawing_sheet`, a ratio, a number or an
architectural scale as a view's.

```json
{"cmd": "add_drawing_sheet", "drawing": "D1", "size": "A3", "orientation": "portrait", "scale": "1:2"}
{"cmd": "edit_drawing_sheet", "drawing": "D1", "sheet": 1, "size": "A4", "orientation": "landscape", "scale": "1:5"}
```

- **On a sheet without views** it is kept, in the file too, and is what the
  title block's `{scale}`, the notes and the query's `scale` say. The first
  base view takes it as its own, with `"scale": "sheet"` or without a
  `scale` (a Flat Pattern's too; a model space view with `"sheet"`); any
  other `scale`, `"fit"` among them, is that view's and then the sheet's.
- **On a sheet with views** it goes to the view whose scale is the sheet's
  and so to those that follow it, in the command's one undo step; a view at a
  scale of its own keeps it. Refused where that view is a model space view
  with Display Locked, or a revolved cross-section.
- **`"fit"`** chooses none: the first base view fits the sheet, as on a sheet
  that never had one. Refused on a sheet with views.
- **Once chosen it keeps up** with the view that gives the sheet's scale, so
  that a sheet whose views are all deleted stays at its last scale, and a
  sheet added after it starts at that.
- **The query.** A sheet's `chosen_scale` is `{"scale": 0.5, "scale_text":
  "1:2"}`, `null` where none was chosen.

In the file it is the sheet's `"chosen_scale": {"scale": 0.5}`, with
`notation` for an architectural scale, left out where none was chosen. Code:
`DrawingSheet::choose_scale` and `first_base_scale`, `scale_sheet` in
`core/model-api/src/drawings.rs`.

**The scale in a view's label.** A view whose scale is not the sheet's says
it under the view: `SCALE 1:2`, or after the name its kind gives it,
`SECTION A-A (1:2)` and `VIEW A (1:2)`. It comes and goes as either scale
changes, in every drawing, also one made before; it is written in the
view's notation and with the drawing's decimal separator, on the sheet and
in the PDF, SVG, DXF and DWG files of `export_drawing`. Two scales written
as the same ratio are one. As before, a detail's label always says its
scale (`DETAIL B (2:1)`), a label typed for the view stays as typed, and a
revolved cross-section and a linked drawing's view get none. Lists of views
(the `drawings` query, a linked drawing's views to choose from) name a view
without this scale.

In the file a following view has `"sheet_scale": true` beside its `scale`
(a model space view: its subject's `scale`), which holds the sheet's scale
as it last was.

Code: `DrawingSheet::scale`, `settle_sheet_scale`, `check_sheet_scale`,
`off_sheet_scale`, `label` and `named_label` in
`core/model/src/drawing/def.rs`; `Drawing::settle_sheet_scales` (the frames
of model space views) in `core/model/src/drawing/view_frames_def.rs`. Tests:
`core/model-tests/drawing/src/sheet_scale_6965_tests.rs` and
`tools/ui-drawing-sheet-scale-test.sh`. The application:
[app/command-notes/sheet-scale.md](../../../../app/command-notes/sheet-scale.md).

## Converting views

A projected view may be made a base view of its own, and a base view a
projected view of another view, with everything on it kept:

| Command | Fields | Result |
|---|---|---|
| `convert_drawing_view` | `drawing`, `view`, `to`: `"base"` (a projected view) or `"projected"` (a base view), then with `parent`: the view on the same sheet it is to come from | `drawing`, `view`, `type`; to projected also `parent` and `side` |

```json
{"cmd": "convert_drawing_view", "drawing": "D1", "view": 2, "to": "base"}
→ {"drawing": "D1", "view": 2, "type": "base"}
{"cmd": "convert_drawing_view", "drawing": "D1", "view": 3, "to": "projected", "parent": 1}
→ {"drawing": "D1", "view": 3, "type": "projected", "parent": 1, "side": "right"}
```

One undo step: `Convert view 2 of Drawing1 to a base view`, `Convert view 3
of Drawing1 to a projected view`. The view keeps its id, what it draws, its
label, annotations, sketches, local sections, line styles, center marks and
settings, and the views projected, sectioned or detailed from it.

**To a base view.** The view looks where it looked (`direction`: the standard
view's name where it is one, else `toward_eye` and `x_axis`), at its place
and with its `rotation`. What it took from its parent becomes its own: scale
with its notation, style, subject, explode view, frame and inherited breaks
(`inherit_breaks` off). Its old parent and that view's other views stay as
they were; deleting the old parent no longer deletes it.

**To a projected view.** Allowed where a view projected from `parent` to one
side, by the sheet's projection method, would look the same way and turned
the same on the sheet, and where both show the same: the subject, the
explode view and the frame. The view moves onto its parent's line, with the
views from it: to the same y on the right or left, to the same x above or
below; a view from a corner stays where it is. It stays on the side of its
parent where it stands. From then on it moves with its parent (`aligned`).
Its scale and style stay its own where they differ from the parent's, else
it takes the parent's. Its breaks stay its own: `inherit_breaks` is off. The
view and those from it come after `parent` in the sheet's order.

Refused in words, the drawing unchanged:

- a view that is not a projected view (to base) or not a base view (to
  projected);
- `parent` left out, the view itself, on another sheet, or one of the views
  that come from the view;
- a view that looks another way than every view projected from `parent`, or
  the same way but turned otherwise on the sheet: its direction is never
  changed;
- two views that show different things;
- a view of a Flat Pattern, of the model space or of a linked design's
  drawing, and a cut sheet's components.

A design file has a view's `given_direction` only where a conversion would
otherwise change how dimensions on a view along no axis of the model are
measured; the view's next `direction` or `side` drops it.

Code: `DrawingSheet::convert_to_base` and `convert_to_projected` in
`core/model/src/drawing/convert_view_def.rs`;
`core/model-api/src/drawing_convert_view.rs`. Tests:
`core/model-tests/drawing-views/src/convert_view_6966_tests.rs`. The
application:
[app/command-notes/convert-drawing-view.md](../../../../app/command-notes/convert-drawing-view.md).

## Section views of more than one leg

A section along an offset or an angled line shows each part of the model by
the leg of its line that cuts there: what lies in front of that
leg's plane is gone, what lies beyond the section's depth behind it too, and
an angled section draws the rest turned about the line's bends into the first
leg's plane. The kernel's lines, and all that the drawing works out itself,
go by the same rule, so that they lie on one another:

- **Shading**: each triangle is cut to what a leg shows of it, and shaded as
  it faces the eye where the leg draws it.
- **Picks and dimensions**: an edge, a round face, an outline or a cut line
  is picked where each leg draws it and measured there, at its true length;
  what a leg takes away is none, and refused in words (`the edge lies in
  front of the section's plane`). An edge that runs across a bend is a pick
  on each leg
  ([Picks on the legs of an angled section](drawing-annotations.md#picks-on-the-legs-of-an-angled-section)).
- **Threads and cosmetic weld beads** are drawn on the leg that shows them.
- Center marks, the model's items, retrieved sketch dimensions, weld symbols,
  a hole table's holes and the lines given a width or a pattern of their own
  are found there too.

Where a leg shows a point of the model: on an offset section, between the
jogs beside it; on an angled one, between the planes that halve its bends. A
body left whole in the section (not sectioned) is drawn, shaded and picked
where it lies, unless the legs would take all of it away; so it is on a
straight section and on one limited to its line, whose one leg is its plane.
Weld beads, weld symbols and the model's annotations on it are drawn with it.

Code: `ViewSpec::leg_parts`, `leg_turn`, `whole_parts`, `left_parts`, `taken`,
`segment_pieces`, `triangle_pieces`, `segment_enters` and `triangle_enters`
(`core/model-base/src/section_legs.rs`), `leg_facets` and `threads_on_legs`
(`core/model-api/src/drawings.rs`), `Legs`, `Whole`, `OnLeg`, `leaves_some` and
`ViewAt::turn_of_points` (`core/model-api/src/drawing_annotations/legs.rs`), `Places`
(`core/model-api/src/drawing_weld_beads.rs`). Tests:
`core/model-base/src/section_legs.rs`,
`core/model-tests/drawing-views/src/section_legs_6999_tests.rs`,
`core/model-tests/drawing-views/src/section_whole_7007_tests.rs` (left whole
on a straight and a limited section),
`core/model-tests/drawing-views/src/section_beads_7008_tests.rs` (weld beads,
weld symbols and the model's annotations on one).

## Views moved to another sheet

| Command | Fields | Result |
|---|---|---|
| `move_drawing_views` | `drawing`, `views` (their ids, on whichever sheets), `sheet` (the sheet they go on, from 0) | `drawing`, `sheet`, `views` (those moved), `links_removed` (how many leaders and offsets were removed); undo step `Move view 3 to Sheet2 of Drawing1` or `Move 3 views to Sheet2 of Drawing1` |

```json
{"cmd": "move_drawing_views", "drawing": "D1", "views": [3], "sheet": 1}
→ {"drawing": "D1", "sheet": 1, "views": [3], "links_removed": 0}
```

The view that moves is the same view, not a copy: it keeps its id and its
letter, its annotations with their inspection balloons, the fiducials on it,
its view sketches, drawn lines, breaks, local sections,
label, line styles and hidden marks, and the frame of a model space view its
layer and its lock. A linked drawing view moves too. Views on the sheet
already stay as they are; when none moves there is no undo step.

**Its place.** Each view keeps its place on the sheet when the views moved
fit there: inside the frame, off the title block and clear of the other
views. Otherwise they go together, as they stand to each other, to the
nearest place in the sheet's area for views, moved on clear of the others.

**What does not go along.** The views made from a moved view stay on their
sheet unless they are among `views`, and keep it as their parent. A revolved
cross-section lies on its parent: it goes with it, and is refused alone. A
leader or an offset between two of the sheet's views goes along when both
move; one to a view left behind is removed (`links_removed`). The sheet's
own choices are the new sheet's: a section takes its hatching, a projected
view keeps the direction it looks in where the two sheets' projection
methods differ (its `side` is then the opposite one).

**A parent on another sheet.** A projected, section, detail or auxiliary
view keeps its link: it follows its parent's direction, scale, style and
bodies and the model, and keeps its letter. Its cutting line, circle or
viewing arrow stays drawn on the parent's sheet, with the child's sheet
named beside the letter; the view's default label names the parent's sheet.
The number is the sheet's place in the drawing, as its title block's:

| Drawing standard | Beside the letter and in the label |
|---|---|
| ISO | `(SHEET 2)` |
| ASME | `SEE SHEET 2` |

**Its scale.** A view keeps its scale, except one at the sheet's scale
([Views at the sheet's scale](#views-at-the-sheets-scale)): it takes the scale
of the sheet it goes to, and stays at the scale it had when it becomes the
view that sheet's scale is taken from. A view whose scale is not its sheet's
says it after the parent's sheet: `SECTION A-A (SHEET 1) (1:2)`.

**The zone in its label.** A section's or a detail's label with `show_zone`
names the zone its line or circle is in on the parent's sheet too, while that
sheet has zones ([A sheet's zones](#a-sheets-zones)): `(SHEET 1 A2)` or
`SEE SHEET 1 A2` in the place of the sheet alone, `SECTION A-A (SHEET 1 A2)
(1:2)`.

A label typed by hand stays as typed, but for that zone after it. While the
sheets differ, `aligned` and `inherit_breaks` are kept but do nothing; they
hold again when the view is back on its parent's sheet. `delete_drawing_view` deletes the views made
from the view on every sheet, and `delete_drawing_sheet` those made from its
views. `duplicate_drawing_sheet` copies a view whose parent is on another
sheet with the same parent, and `paste_drawing_items` pastes one without its
parent; a view beside its parent is still pasted with it only.

In the `drawing` query, and in the `drawings` query's `contents`, such a view
has `parent_sheet`, its parent's sheet (from 0). The sheet the parent is on
lists the views whose lines and circles it draws in `callouts`: each as the
views are listed, with `sheet` (the view's own) and no `box`. A view whose
out-of-date base view is on another sheet has `out_of_date_from_sheet`
beside `out_of_date_from`, and its sheet's `out_of_date_views` lists it.

The design file keeps the parent's id as it does for a view beside its
parent, so a design without such views is written as before. A program
version without this section's command refuses a design that has them.

Code: `core/model/src/drawing/elsewhere.rs` (`Drawing::move_views`,
`Drawing::link_sheets`), `core/model-api/src/drawing_move_views.rs`. Tests:
`core/model/src/drawing/elsewhere_6961_tests.rs`,
`core/model-tests/drawing/src/move_views_6961_tests.rs`. The application:
[app/command-notes/move-views-to-sheet.md](../../../../app/command-notes/move-views-to-sheet.md).

## One step of an explode view

A base view with an explode view shows every step done. `explode_step` of
`add_drawing_view` and `edit_drawing_view` shows one of its steps alone, as
the design is put together:

```json
{"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "iso",
 "explode": "Explode1", "explode_step": 1}
{"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "explode_step": 0}
```

- **The number.** Things are put in place in the opposite order to the
  explode view: 1 is its last step, and an explode view of `n` steps has the
  numbers 1 to `n`. Left out, every step is done, as before; in
  `edit_drawing_view` 0 shows every step again. A number the view has no
  step for, and one without an explode view, are refused in words. Another
  `explode` shows every step done unless `explode_step` is given with it.
- **What it shows.** What is in place before the step at its place, and
  what the step moves where the step leaves it. A component moved in
  several steps appears at the first number that moves it and is in its
  place after the last; until then it stays where its remaining steps have
  it. What comes later is left out. A turn is shown as the explode view
  shows it.
- **How it looks.** Unless `style` is given the view is shaded with its
  edges, also when `edit_drawing_view` turns a step on. What the step adds is in its display color with wide edges, what
  is in place in light shades with thin edges, so that they are told apart
  in black and white too. A line whose width was chosen in the view keeps
  it. The step's trail lines end in an arrowhead at the place the part goes
  to.
- **What follows it.** Its projected, section and detail views show the
  same step; giving one of them `explode_step` is refused.
- **The step is kept, not its number.** The view keeps the step's identity
  (`explode_step_id` in the `drawing` query, `id` in `explode_views`): a
  step added, moved or removed elsewhere changes the view's number, not
  what it shows. Once its step is removed, the view shows the design
  assembled and says so in its `warnings`.

In the `drawing` query a view has `explode_step`, the number now, null for
every step.

Code: `core/model-api/src/drawing_explode_step.rs`,
`ExplodeState::while_placing` (`core/model/src/document/explode.rs`). Tests:
`core/model-tests/drawing-views/src/explode_step_7285_tests.rs`.

## Assembly instructions

A picture manual of an explode view: a cover, the parts needed and a page
for each step.

| Command | Fields | Result |
| --- | --- | --- |
| `add_assembly_instructions` | `explode` (the explode view, by name), `name` (the drawing's; `<component> Instructions`, made free, when left out), `size` (A4 when left out), `orientation` (`portrait` when left out, or `landscape`), `steps_per_page` (1 when left out, 2, 4 or 6), `parts_page` (true), `cover` (true), `words` (the pages' texts in another language, below) | `drawing`, `name`, `component`, `sheets` `[{sheet, name, page}]` (`page`: `cover`, `parts` or `steps`), `steps` `[{step, id, name, note, sheet, view, components}]` (`components`: `[{component, name, number, count}]`, what the step adds), `warnings`; undo step `Add <name>` |

```json
{"cmd": "add_assembly_instructions", "explode": "Explode1"}
{"cmd": "add_assembly_instructions", "explode": "Explode1", "steps_per_page": 4, "cover": false}
```

The drawing is of the explode view's component and an ordinary one: its
pages are sheets with base and detail views and text notes, without a frame,
a title block or dimensions, each with its number at the foot. It shows the
bodies the 3D view shows when it is made. The pictures made on the pages have
no label with their scale until one is given with `label`; a detail's is its
letter.

- **The cover**: the design assembled, large, in an isometric view, and its
  name.
- **The parts pages**: each different component once with its picture, name,
  number and count, in as many columns as fit, on as many pages as it takes.
  The rows, their numbers and counts are the Bill of Materials' parts
  without grouping; a Reference is not listed. A library's fastener is drawn
  at 1:1, and the page says so; one too large for the page at 1:1 is drawn
  at a scale of ISO 5455, written beside it.
- **The step pages**: each step's number, its own name, its picture ([One
  step of an explode view](#one-step-of-an-explode-view)), its note, and a
  box with what it adds: picture, name, number and count. What a component
  adds is counted at the first number that moves it. Every picture has one
  direction and one scale. When a step's largest part would be under 8 mm on
  paper, the step has a detail view of it beside its picture. A step named
  after the component it moves alone (as Auto Explode names it) shows no
  name.
- **The words**: `step` (`Step {n}`), `parts` (`Parts needed`), `page`
  (`Page {n}`), `count` (`{n} x`), `number` (`No. {n}`), `actual_size`,
  `scale` (`Scale {n}`) and `cover` (`Cover`); `{n}` stands for the number.
  One left out is in English. The application gives them in its language.

Refused in words, nothing made: an explode view without steps, nothing shown
in the 3D view, another number of steps on a page.

A step none of whose parts' lines its picture shows, because they are behind
what is in place, is in the result's `warnings` with its number and name.
`edit_drawing_view` with another `direction` turns the step's view.

**The pages follow the design.** After every command that changes the
design, its names or the explode view, the pages are brought up to date in
the command's own undo step: sizes, counts, names, notes and places, the
steps' numbers and their order. A new step gets its page in its place. A
removed step's page goes with it, unless something was added to it: then it
stays, its `page` in the `drawing` query says `gone`, and its warnings say
why.

What a page holds besides what was made on it stays as it is. Of what was
made, a view or a text that was moved keeps how far it was moved, one that
was turned, scaled or written anew keeps that, and one that was deleted
stays deleted; so do a deleted page of a step, the cover and the parts pages.

A component added later that no step moves is shown in place from the start:
the command that adds it says so in its `warnings`, and so does the first
step page. A body hidden in the 3D view when the pages were made is left out
until a step moves it.

Undo and Redo bring back the pages with the design. While the timeline is
rolled back, and once the explode view is removed, the pages stay as they
are.

In the `drawing` query the drawing has `instructions` (`explode`, `size`,
`orientation`, `steps_per_page`, `parts_page`, `cover`, `unplaced`: how many
bodies no step moves were added later), and each page's sheet `page`
(`kind`, `steps`: the numbers of its steps now, `gone`).
`duplicate_drawing_sheet` of a page makes an ordinary sheet.

Code: `core/model-api/src/assembly_instructions.rs` and its `plan`, `layout`
and `pages`; what the drawing keeps
`core/model/src/drawing/instructions_def.rs`; the MCP schema
`core/mcp/src/schemas/assembly_instructions.rs`. Tests:
`core/model-tests/drawing/src/assembly_instructions_7285_tests.rs`,
`cli.assembly_instructions`. The application:
[app/command-notes/assembly-instructions.md](../../../../app/command-notes/assembly-instructions.md).
