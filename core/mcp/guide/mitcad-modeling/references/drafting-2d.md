# 2D drafting

<!-- SPDX-License-Identifier: MIT -->

A drawing of the Drawing workspace can hold 2D drafting without any 3D
model: a **model space**, drawn at real size, and a **paper space** for
each sheet. Its entities are those of a DXF file (`LINE`, `ARC`,
`CIRCLE`, `LWPOLYLINE`, `TEXT`, `HATCH`, `INSERT`, ...), each with its
`handle`. You draw with the same commands a person types on the drawing's
command line, and read the result back by a window. The fields of every
command and query are in the reference: `model_reference` with section
"2D drafting", or the command's or query's name.

## Before you draw

- Make the drawing when there is none:
  `{"cmd": "add_drawing", "size": "A3"}` gives its id (D1); the
  `drawings` query lists those there are.
- **Lengths are in the drawing's unit, not in mm**: its model space keeps
  a file's values as they are. The `drawing` query gives
  `drafting_units`; `drafting_units` sets the unit and the formats before
  you draw (the values stay as they are). A sheet's paper space is in
  paper mm. Angles typed on the command line are in the drawing's angle
  format (degrees unless set otherwise); angles in entities are radians.
- A command names the model space by `drawing` alone; with `sheet` (from
  0) that sheet's paper space.
- Put what you draw on a layer of its own: `drafting_add_layer` with
  `"current": true`, then draw; `drafting_layers` lists them with how
  many entities each has and the saved layer states.
- Tidy layers with `drafting_merge_layers` (`layers` into `into`) and
  `drafting_delete_layers` (a layer with entities needs `"entities":
  "move"` with `to`, or `"erase"`); `drafting_all_layers` thaws, turns on
  or unlocks every layer. `drafting_layer_state` saves the layers'
  settings by name (`"operation": "save"`) and restores them (`restore`,
  with `properties` to set only some); importing states from a file is
  not open to MCP.
- Copy one entity's look onto others with `drafting_match_properties`
  (`source`, `handles`): left out, `properties` is the general ones
  (`layer`, `color`, `linetype`, `lineweight`, `linetype_scale`,
  `transparency`, `plot_style`); name the special ones to copy them too,
  each only between entities of the kinds that have it: `text` (style
  and height), `dimension` (style and overrides), `hatch` (pattern,
  angle, scale or fill), `polyline` (width), `viewport` (scale, frozen
  layers), `table` (style), `multileader` (style, arrow, landing). The
  answer's `not_copied` names those no entity took.

## Draw through the command line

`drafting_command_line` gives one input to the design's command line, as
a person types it. Each answer says what the command asks next.

```json
{"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "text", "text": "line"}}
{"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "text", "text": "10,20"}}
{"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "text", "text": "@40,0"}}
{"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "text", "text": "@0,25"}}
{"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "enter"}}
```

- Text with no command running starts a command by its id, name or alias
  (`line`, or its alias l); the `drafting_commands` query lists them all
  with their aliases. Otherwise text answers the request.
- Read each answer: `prompt` (`ask`: point, distance, angle, number,
  text, selection or choice; `options`; `default`, what Enter takes;
  `base`), `message` (why the input was refused: the request stays, give
  it again), `ended` (finished or cancelled) and `undo`.
- Points: `x,y`, `@dx,dy` from the last point, `@distance<angle`; type
  exact values rather than clicking `{"input": "point", "at": [x, y]}`.
  `*` before them gives world coordinates when a UCS is set.
- An option: `{"input": "option", "id": "close"}`, or its name as text.
- Commands that change entities (move, copy, rotate, offset, trim,
  fillet, erase, ...) first ask for a selection,
  `{"input": "selection", "handles": ["2A", "2B"]}`, then their points.
- To select by properties rather than by handles, use `drafting_select`
  before the command (it takes the selection at once) or at its selection
  prompt (then `enter`): `"how": "filter"` with `"filter": {"type":
  "CIRCLE", "property": "layer", "operator": "equals", "value": "Holes"}`
  (Quick Select: `operator` also `not_equal`, `greater_than`,
  `less_than`, `wildcard`, `select_all`; `apply` `include`, `exclude` or
  `append`; `scope` `selection` to filter the selection), or `"how":
  "similar"` with `handles` (Select Similar: the same type, layer and
  block or style name; `compare` lists other properties). Entities on
  layers that are off, frozen or locked are never selected.
- `{"input": "enter"}` ends a polyline or takes the default;
  `{"input": "cancel"}` ends the command; `{"input": "back"}` takes back
  its last value.
- Each command that changed the drawing is one undo step when it ends:
  Undo takes back the whole command. The command line runs one command
  at a time: end it (`enter` or `cancel`) before other work, as any other
  change of the design ends it.
- Put several inputs in one `model_command` array to draw a figure in
  one call; the array stops at the first refusal.

## Write entities directly

When you know the exact geometry, `drafting_add` writes many entities in
one undo step, each as the design file keeps it (`type` and its fields,
`layer` by name); `drafting_modify` replaces entities by handle and
`drafting_erase` erases them. Use the command line where the drafting
logic matters: trim, extend, fillet, offset, hatch boundaries, block
references with attributes, texts in a style.

```json
{"cmd": "drafting_add", "drawing": "D1", "entities": [
  {"type": "LINE", "start": [0, 0], "end": [100, 0]},
  {"type": "CIRCLE", "center": [50, 20], "radius": 10}]}
```

## Read back and verify

- `drafting_query` gives the entities inside a window (two corners), in
  draw order; `"crossing": true` adds those the window crosses. Narrow
  it with `types` (`["LINE"]`) and `layer`. Over MCP it gives at most 500
  unless you ask a `limit`: the answer's `total` says how many match, and
  `offset` reads the next page. Never read a whole large drawing at once:
  a drawing may hold a million entities.
- `drafting_pick` gives the entity nearest a point; `drafting_properties`
  an entity's layer, color, line type and its own values as the drawing
  shows them.
- After each command, read the window where you drew and compare the
  coordinates with what you meant; a `message` or a missing entity means
  the input was not taken.
- `drafting_snap` tells where a click at a point would land (an endpoint,
  an intersection, ...): use it to find exact points of existing
  geometry, then type them.

## Edit a spline

`drafting_edit_spline` makes one change of a spline, one undo step: its
`edit` (`add_fit`, `delete_fit`, `move_fit`, `kink`, `tangents`,
`tolerance`, `close`, `open`, `purge_fit`, `to_fit`, `add_control`,
`delete_control`, `move_control`, `weight`, `elevate_order`, `join`,
`reverse`, `to_polyline`) with the point's `index`, a point `at` or a
`value`. A spline drawn through fit points is fitted through them again
after each fit point change; read `fit` and `control` back with
`drafting_query`.

```json
{"cmd": "drafting_edit_spline", "drawing": "D1", "spline": "2A", "edit": "add_fit", "index": 1, "at": [15, 6]}
```

The command line's `splinedit` (SPE) does the same in steps.

## Texts, hatches and blocks

- Texts take the current text style (`drafting_text_styles`,
  `drafting_add_text_style`); their heights are in the drawing's unit,
  or follow the annotation scale (`drafting_scales`) when annotative.
- Hatch by a point inside a closed boundary on the command line
  (`hatch`), or write a `HATCH` with its loops.
- Regions: `drafting_boundary` makes closed polylines (or regions, with
  `"object_type": "region"`) of the area around each point and its
  islands; `drafting_region` turns closed objects (and lines and arcs
  meeting end to end) into regions, erasing them; `drafting_region_boolean`
  unites, subtracts or intersects regions, the first region taking the
  result. A region is measured by Area and List (typed AA and LI) and exploded
  into its curves by `explode`. On the command line: `boundary`,
  `region`, `union`, `subtract`, `intersect`.
- Blocks: `drafting_define_block` from entities, `drafting_insert_block`
  to place one, `drafting_blocks` to list them.
- Symbols are blocks kept in a library: search with the query `symbols`
  (`"text": "lamp"`), then place with `symbol.place` in a drawing
  (`drawing`, `sheet`) or a sketch (`sketch`). MitCad's own library has
  electrical and pneumatic symbols on a 2.5 mm grid; keep multiples of
  2.5 mm between base points on paper and their lines join. Save geometry
  as a symbol with `symbol.add`, a placed one follows its library's newer
  form only with `symbol.update`.

```json
{"cmd": "symbol.place", "symbol": "mitcad:Lamp", "drawing": "D1", "sheet": 0, "at": [50, 40], "values": {"TAG": "H1"}}
```

## Dimensions

- Dimension on the command line, in the current dimension style:
  `dim_linear` (DLI), `dim_aligned` (DAL), `dim_angular` (DAN),
  `dim_radius` (DRA), `dim_diameter` (DDI), `dim_ordinate` (DOR),
  `dim_arc` (DAR), then `dim_baseline` (DBA) or `dim_continue` (DCO)
  from one of them. Give each point exactly on an entity's end, middle
  or center (a circle, arc or line for radius, diameter and angle):
  the dimension is then tied to it and follows it when it is moved or
  stretched; its `"links"` in `drafting_query` show the ties.

```json
{"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "text", "text": "dli"}}
{"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "text", "text": "0,0"}}
{"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "text", "text": "100,0"}}
{"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "text", "text": "50,-15"}}
```

- Read it back with `drafting_query` (`"types": ["DIMENSION"]`):
  `measurement` is the value it shows, `kind` its kind.
- Styles: `dim_style` makes one current, saves a copy (**Save**) or
  sets a variable of the current one (**Variable**, then the variable's
  name and its value); `drafting_edit_dim_style` sets several of a named
  style at once;
  `dim_override` sets a variable (`DIMTXT`, `DIMDEC`, `DIMSCALE`, …) on
  selected dimensions only. Sizes are in the drawing's unit as plotted:
  set `DIMSCALE` to the scale the model space is plotted at (50 for
  1:50), or make the style annotative.

## Plot to PDF, write a DXF file

- A sheet's model space viewports and paper space are plotted by
  `model_export` with `"format": "pdf"` (or `svg`) and
  `"drawing": {"drawing": "D1"}` (`"sheet": 0` for one sheet), with each
  sheet's plot settings: `drafting_page_setup` sets its plot style table
  (`monochrome.ctb`, `grayscale.ctb`, or one the user loaded), paper and
  fit first, and `drafting_plot_setup` reads them back.
- Plot styles (mitcad#5225): `drafting_plot_style_table` makes a table
  (`create` with `name` and `kind` `color` or `named`) and edits one
  (`table` and `edit`: `description`, named styles to `add`, `rename`,
  `delete`, and `styles`, each a `style` with its properties: `color`
  `"#rrggbb"` or `"object"`, `lineweight` in mm, `screening`, …);
  `drafting_plot_setup` with `table` gives its styles. A drawing is
  color-dependent or named: `drafting_plot_style_mode` converts it,
  `drafting_edit_layer` `plot_style` and `drafting_current_plot_style`
  name styles in a named one, and `drafting_page_setup`
  `display_plot_styles` shows a sheet as it plots. A table made with
  `sheet` is that sheet's table in the same undo step; on the command
  line, `convertpstyles` converts the mode as a person does.
- To show a model space on paper, add a viewport:
  `add_drawing_view` with `"type": "base"` and the subject
  `{"type": "model_space", "window": {"min": [x, y], "max": [x, y]},
  "scale": 0.02}` (sheet mm per model mm: 1:50 is 0.02) and `at` its
  place on the sheet.
- Writing the drawing's spaces as a DXF file and reading one are the
  user's, not MCP's: **DXF with Model and Layouts…** in the DRAWING
  tab's Export group and File › Open, or `mitcad-cli convert drawing.mitcad drawing.dxf` and
  `mitcad-cli plot drawing.mitcad drawing.pdf` from the command line.
- Constraints are optional (mitcad#4753): add them only where entities
  must stay joined, level or a given size. `drafting_add_constraint`
  takes `kind` and `refs` (each `{"entity": handle, "part": "start" |
  "end" | "middle" | "center" | "vertex N" | "segment N"}`, the part
  left out for the entity itself); a dimensional one (`aligned`,
  `horizontal_distance`, `vertical_distance`, `angular`, `radius`,
  `diameter`) takes an `expression` of the design's parameters
  (`width/2`), so a parameter drives the drawing. Read the groups'
  `dof`, `redundant` and `conflicting` with `drafting_constraints`.

## Edit polylines

- `drafting_edit_polyline` edits polylines in one undo step (mitcad#5221),
  as the command line's Edit Polyline (`pedit`, `PE`) does: `operation`
  `close`, `open`, `join` (`objects` joined end to end, gaps up to
  `fuzz` closed by `join_type`), `width`, `fit`, `spline` (`spline_type`
  `quadratic` or `cubic`, `segments`), `decurve`, `reverse`, `ltype_gen`
  (`on`); of one polyline its vertices by number from 0:
  `insert_vertex` (after `vertex`, `at`), `move_vertex`, `remove_vertex`,
  `straighten` and `break` (`vertex` to `to_vertex`), `tangent`
  (`angle`, radians), `vertex_width`, `add_vertex` and
  `convert_segment` (a `segment`'s arc through `at`, a line without).
  Lines and arcs in `handles` become polylines first.
- A fitted polyline keeps its frame: its vertex numbers are the frame's,
  and `decurve` gives the frame back. Read it back with `drafting_pick`:
  the polyline's `curve` has `fit`, `frame` and `tangents`.

## External references: clip and edit in place

- Clip a block reference or an external reference with
  `drafting_clip_xref` (`boundary`: two corners or a polygon in the
  space's coordinates; `invert`, `on`, `delete`), or XCLIP on the command
  line; `drafting_set_clip_frame` sets whether the boundaries are drawn.
- `drafting_edit_xref` opens a reference for editing in place (leave
  `base` out): every other entity is locked until it closes. Saving it
  back writes the reference's file, and opening its file in a tab of
  its own reads one: both are the user's (REFCLOSE and XOPEN in the
  app), not MCP's. Close the edit with `drafting_close_xref_edit` and
  `"save": false`, which discards it and writes nothing.

```json
{"cmd": "drafting_clip_xref", "drawing": "D1", "reference": "2A0", "boundary": [[0, 0], [40, 30]]}
{"cmd": "drafting_close_xref_edit", "drawing": "D1", "save": false}
```

## Named views

- A named view is a saved window of the model space or of a sheet's
  paper space (mitcad#5226). `drafting_named_view` saves one by its
  `center` and `height` (`width` the height when left out) or by two
  `window` corners, with `sheet` for a sheet's; the same command
  renames (`rename`), describes (`category`, `description`) or deletes
  (`"delete": true`) one. `drafting_named_views` lists them with their
  windows and the model space's active view, the window the Model tab
  opens on.
- Showing a view is the user's: View on the command line (`view`, `V`:
  ?, Delete, Restore, Save, Window) or a click in the drawing panel.

```json
{"cmd": "drafting_named_view", "drawing": "D1", "name": "Detail A", "window": [[0, 0], [200, 120]]}
```
