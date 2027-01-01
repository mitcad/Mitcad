# Drafting in drawings

The model API reference of 2D drafting in a drawing's model space and its sheets' paper spaces: entities, the command line, snaps, layers, texts, dimensions, hatches, blocks, plotting, DXF and DWG files, external references, images, constraints and viewports. [README.md](README.md) lists every topic file.

## 2D drafting

<!-- mcp: internal -->

The 2D drafting of the Drawing workspace (`core/drafting`,
`mitcad-drafting`; its [README](../../../drafting/README.md)): entities as a
DXF file has them, in a model space and the paper spaces of sheets. The
commands and queries of the line come with its later tickets; this
section starts with the forms they read and write.

**An entity** is one JSON object: its `handle` (DXF group
5, hexadecimal digits as a string), its properties and its DXF entity
`type` with that type's fields, each a DXF group (named in
`core/drafting/src/entity.rs`):

```json
{"handle": "2A", "layer": "5", "type": "LINE", "start": [0.0, 0.0], "end": [10.0, 5.0]}
{"handle": "2B", "layer": "5", "color": "#ff8000", "linetype": {"handle": "2"},
 "lineweight": 35, "type": "ARC", "center": [0.0, 0.0], "radius": 3.0,
 "start_angle": 0.25, "end_angle": 2.5}
```

- `type`: `LINE`, `LWPOLYLINE` (vertices with `bulge` and widths),
  `CIRCLE`, `ARC`, `ELLIPSE` (whole or an arc), `SPLINE`, `POINT`,
  `XLINE`, `RAY`, `TEXT`, `MTEXT`, `HATCH` (loops of a polyline or of
  edges, pattern lines), `DIMENSION`, `LEADER`, `INSERT` (a block
  reference, with its attributes) or `WIPEOUT`.
- Lengths are in the drawing's unit (its model space and blocks; a
  sheet's paper space in millimeters: see "Drawing units" below), angles
  radians counter-clockwise (DXF writes degrees); points are 2D.
- `layer`, a text's `style`, a dimension's `style` and a reference's
  `block` name their table entries by handle, so that a rename changes
  the table only.
- Properties by layer are left out: `color` (256 by layer, 0 by block,
  1 to 255, or `"#rrggbb"`), `linetype` (`"by_layer"`, `"by_block"` or
  `{"handle": …}`), `lineweight` (DXF 370: -1 by layer, -2 by block, -3
  the default, else one of the 24 standard weights in hundredths of a
  millimeter: 0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70,
  80, 90, 100, 106, 120, 140, 158, 200, 211; any other is refused),
  `linetype_scale` (1),
  `transparency` (`"by_layer"`, `"by_block"` or `{"alpha": 0…255}`),
  `visible` (true).

**The tables** are lists of entries with `handle` and `name`: `layers`,
`linetypes` (`pattern`: dashes positive, gaps negative, in the drawing's
unit),
`text_styles`, `dim_styles` (the dimension variables by name with their
DXF groups, others kept in `extra` by group code) and the blocks, with
`current_layer`, `current_text_style` and `current_dim_style`. A new
drawing has layer `0`, the line types `Continuous`, `DASHED`, `CENTER`
and `PHANTOM` of its unit's set (the sheets' pens; "Drawing units"
below), text style `Standard` and
dimension style `Standard`. Names compare without case; a handle twice
in a table is refused.

**The saved form** (`mitcad_drafting::save`): the design keeps a
manifest, the entities are in chunk files of the project's store.

```json
{"version": 1, "handseed": "3F2",
 "tables": {"layers": […], "linetypes": […], "text_styles": […], "dim_styles": […],
            "current_layer": "5", "current_text_style": "6", "current_dim_style": "7"},
 "blocks": [{"handle": "8", "name": "Bolt", "base": [1.0, 1.0],
             "chunks": [{"sha256": "…", "count": 17}]}],
 "model": [{"sha256": "3b9f…", "count": 1024}, {"sha256": "c40e…", "count": 312}],
 "papers": {"<sheet>": [{"sha256": "…", "count": 40}]}}
```

- A chunk file is `.mitcad/drafting/<aa>/<sha256>.json`, named by the
  SHA-256 of its bytes: `{"format":"mitcad-drafting-chunk","version":1,"entities":[`,
  one entity per line, `]}`. The manifest lists each space's chunks in
  draw order.
- A save encodes and writes only the chunks whose content changed since
  the last save: an edit of one entity of a hundred thousand writes one
  chunk file and changes one line of the manifest. Chunks are read back
  as they were saved, so the next save writes nothing.
- A design of one file keeps the chunks' entities in the manifest:
  `{"count": 2, "entities": [{…}, {…}]}` instead of `sha256`.
- Reading checks each chunk file against its SHA-256 and its count;
  a missing or damaged chunk file, a handle used twice or a newer
  version is refused in words (`FileError`: `message` for a person,
  `detail` with the path or handle).

### Model space and paper spaces

Each drawing has one drafting (`Drawing.drafting`, saved as the drawing's
`drafting` in the form above): a **model space**, and a **paper space**
for each sheet that has drafting, keyed by the sheet's `paper` (`"P1"`,
`"P2"`, …, given when the sheet first needs one). A drawing needs no 3D
view for either. Handles are one range per drawing, past every
annotation number, so a sheet item's number is its entity's handle.

- **A sheet's own items** (`add_drawing_annotation` with `sheet`: lines,
  arcs, texts, hatches) are entities of its paper space: a
  line `LINE`, an arc `ARC` (a whole circle `CIRCLE`), a text `TEXT`
  (its line breaks kept in its value), a hatch `HATCH` with pattern
  `_USER` around its point. A pen is the line weight of its width (18,
  35, 70) and the line type of its pattern (`Continuous`, `DASHED`,
  `CENTER`, `PHANTOM`; `CHAIN` of before is read as `CENTER`). The
  annotation commands and the `drawing` query's
  `annotations` work on them as before.
- **Designs of before** keep a sheet's items in the sheet's `sketch`; on
  open they move into its paper space and look the same. A sheet's own
  items were lines and arcs: a text on a sheet has been one of its notes
  (`notes`, which stay where they are) and a hatch an item of a view. An
  item that would not pass the sheet's check (a text or a hatch there)
  stays in `sketch`, and the check refuses the file as before.
- **A model space viewport** is a base view with the subject
  `{"type": "model_space", "window": {"min": [x, y], "max": [x, y]},
  "scale": 0.5, "frozen_layers": ["1F"]}`: the model space's curves inside
  the window (in the drawing's unit), drawn at the scale about the view's
  place (sheet millimeters per model millimeter: an inch drawing's curves
  are made millimeters first), clipped at the
  window's sides, without hidden-line removal. Texts, dimensions, block
  references, points and wipeouts are not drawn in it yet;
  entities that are invisible, on a layer frozen or off, or on a layer of
  `frozen_layers` are left out. `add_drawing_view` takes no `scale` for
  it (the subject has it). Of the child views a viewport takes a
  `detail` ([its details](#2d-drafting-details-of-a-model-space-view));
  a `projected`, `auxiliary` or `section` view is refused. Only the
  chunks the window touches are read.
- **Files**: in a project the chunks are files under `.mitcad/drafting`
  (`.gitattributes`: `.mitcad/drafting/** binary`); a save writes only
  the chunks that changed. Opening reads them; a drawing whose chunk
  files are missing or damaged opens with a warning and its drafting
  stays as saved, not editable. A design of one file keeps the entities
  inline. A version takes the chunk files its designs refer to, as it
  takes the B-rep files, and drops those none refers to; restoring a
  version brings its chunk files back. MitCad Cloud gets them with the
  design ([MitCad Cloud](documents.md#mitcad-cloud)).

#### `drafting_add`

```json
{"cmd": "drafting_add", "drawing": "D1",
 "entities": [{"type": "LINE", "start": [0, 0], "end": [100, 0]},
              {"type": "CIRCLE", "layer": "0", "center": [50, 20], "radius": 10}]}
```

- `drawing`: by id or name. `sheet` (from 0): that sheet's paper space;
  left out, the model space.
- `entities`: each as the design file keeps it, without `handle`;
  `layer` by name or handle (left out: the current layer); `linetype`
  one of the tables'.
- One undo step, `Add 2 entities to the model space of Drawing1`.
- Answer: `drawing`, `handles` (in the order given).

#### `drafting_modify`

```json
{"cmd": "drafting_modify", "drawing": "D1",
 "entities": [{"handle": "2A", "type": "LINE", "start": [0, 0], "end": [50, 0]}]}
```

- Each entity replaces the one with its `handle` whole (its layer kept
  when left out), in its place in the draw order. One undo step; refused,
  with nothing changed, for a handle the space lacks.
- Answer: `drawing`, `handles`.

#### `drafting_erase`

```json
{"cmd": "drafting_erase", "drawing": "D1", "sheet": 0, "handles": ["2A", "2B"]}
```

- One undo step; refused, with nothing erased, for a handle the space
  lacks. Answer: `drawing`, `erased`.

#### `drafting_pick`

```json
{"query": "drafting_pick", "drawing": "D1", "at": [10, 0.2], "tolerance": 0.5}
```

- The entity of the space (`sheet` as above) nearest to `at` within
  `tolerance` (the space's unit): `entity` (null when none) and its
  `distance`. Through
  the space's spatial index: only the chunks near the point are looked at.
- `types` (DXF types, `["LINE", "LWPOLYLINE"]`, without case):
  only the nearest of those. A dimension is found on its own lines,
  arrowheads and text, not in the box round its points (unless `types`
  asks for dimensions): "2D drafting: a dimension's pick area"
  at the end.
- `beside_items` (default false): only what a click on a sheet with no
  command running selects as drafting, such as a placed symbol: not a
  line, an arc, a circle or a text the sheet lists as an item of its own
  (`drawing`'s annotations), nor a view's frame, nor what cannot be
  selected.
- `window` (two opposite corners) and `pixel` (a length above 0), as in
  `drafting_selection`: the answer's `highlight` then draws the entity
  found.

#### `drafting_query`

```json
{"query": "drafting_query", "drawing": "D1", "window": [[0, 0], [100, 50]]}
```

- The space's `entities` inside the window (two opposite corners), in
  draw order; with `"crossing": true` also those the window crosses.
- Filters and pages: `types` (DXF types, `["LINE",
  "ARC"]`, without case) and `layer` (by name or handle; refused in words
  for a layer the drawing lacks) keep only those; `offset` (from 0) and
  `limit` give a page of what matches. With any of them the answer also
  has `total` (how many match) and `offset`. MCP's `model_query` gives
  at most 500 entities unless `limit` is given ([Drafting by agents and mitcad-cli](#drafting-by-agents-and-mitcad-cli)).

Code: `core/model/src/drawing/drafting_def.rs` (`DrawingDrafting`, the
sheet items' bridge, `viewport_projection`),
`core/model-api/src/drafting.rs`, `core/model/src/file/` (the chunk
files), `core/vcs/src/commit.rs` and `store.rs` (versions). Tests:
`core/model-tests/api/src/drafting_4734_tests.rs`,
`core/model/src/drawing/drafting_def.rs` (its tests), the drawing tests
of `core/model-tests/drawing-views/src/feature_tests.rs`, and
`core/vcs/src/tests/drafting_4734.rs`; the UI test
`tools/ui-scripts/drafting-sheet-upgrade.mitcad-ui` on Linux, Windows and
macOS (a sheet of before and a sheet drawn now, the line and the arc
drawn where they lie in both pictures, the pictures the same).

### The command line

Every drafting command runs through one command state machine
(`mitcad_drafting::command`), so that a person typing on the command
line, a click in the view, MCP and the CLI run the same commands. A
command is a sequence of requests; each request asks for one value and
has a prompt, options, a default and a base point:

```json
{"command": "<id>",
 "prompt": {"ask": "point", "prompt": "…", "options": [{"id": "close", "name": "…"}],
            "default": "10,5", "base": [0.0, 0.0]},
 "message": "…", "ended": "finished"}
```

- `ask`: `point`, `distance`, `angle`, `number`, `text`, `selection` or
  `choice` (one of the options only). `default` is what Enter takes, as
  it is typed; `base` is the point a distance or an angle is measured
  from and a direct distance goes from.
- `message`: why the input was refused, in words; the request stays.
- `ended`: `finished` or `cancelled` (Esc); either way what the command
  did stays, one undo step. A command started while another runs ends
  that one first the same way.

An input is one of:

```json
{"input": "text", "text": "@10<45", "cursor": [12.0, 3.5]}
{"input": "point", "at": [10.0, 5.0]}
{"input": "selection", "handles": ["2A", "2B"]}
{"input": "option", "id": "close"}
{"input": "enter"}   {"input": "cancel"}   {"input": "back"}   {"input": "repeat"}
```

- `text` with no command running starts the command of that id, name or
  alias (in any case); otherwise it answers the request. Points: `x,y`,
  `@dx,dy` (from the last point given; the origin before any),
  `@distance<angle` and `distance<angle`, `@` (the last point itself), a
  length alone (that far from `base` towards `cursor`, the pointer). A
  distance or an angle is a number or a point measured from `base`. An
  option is its name or a beginning of it only that option has, in any
  case; a beginning several have is refused. Empty text is `enter`.
  Lengths and angles are read in the drawing's units and formats (see
  "Drawing units" below).
- `enter` (or empty text) with no command running starts the last
  command again.
- `cancel` (Esc) ends the command; what it has done stays.
- `point`: a click, snapped already; at a distance or angle request it
  is measured from `base`.
- `enter`: the request's default, or the command's own meaning (a
  polyline ends).
- `back`: takes back the last value the command took (one polyline
  segment): the command is given its values again, but the last, from
  the drawing as it was when it started.
- `repeat`: starts the last command again.

The model runs a command line per design on a drawing's model space or a
sheet's paper space and records a command that ended having changed the
drawing as one undo step: the JSON command `drafting_command_line`
(below, "The command line as a JSON command"). Each command is added to `command::COMMANDS`.

### Reading a DXF file into a drawing

`mitcad_drafting::dxf::read` reads an ASCII DXF file's 2D content into a
drafting drawing beside `mitcad-dxf`'s reader, which stays for DXF into a
sketch (it expands block references and splits polylines):

- read: `LINE`, `ARC`, `CIRCLE`, `LWPOLYLINE` and 2D `POLYLINE` with
  their bulges and widths, `TEXT`, `MTEXT`, `POINT`, `ELLIPSE`, `SPLINE`,
  `XLINE`, `RAY`, `INSERT` kept as a block reference with its `ATTRIB`s,
  `HATCH` ("Hatches" below);
  the `LAYER`, `LTYPE` and `STYLE` tables (merged by name with a new
  drawing's); `BLOCK`s, but the model and paper space ones; `$INSUNITS`
  (the drawing's unit; lengths as the file has them) and
  `$CLAYER`;
- counted as not read yet, by type: paper space, 3D entities and
  entities tilted out of the plane ("DXF read and write of a drawing's
  spaces" below reads the rest; dimensions are read too);
- counted as the file's defects, with their lines: entities whose groups
  are wrong (a number that is none, a radius of 0, a block reference to a
  block the file does not define, a spline's knots that do not fit).

Opening a `.dxf` makes a design with one drawing whose model space holds
the content: `drafting_import_dxf` (below, "A DXF file opened as a
drawing").

### A file's own data and the further kinds

A drawing keeps what a DXF file has beyond what MitCad draws, so that
it is written back as it was read (`core/drafting/src/raw.rs`,
`kinds.rs`, `styles.rs`).

- A **raw group** is `[code, "value"]`: the DXF group's code and its
  text as the file has it (in the file's units).
- **Every entity and table entry** may carry other applications' data:
  `xdictionary` (DXF 360 of `{ACAD_XDICTIONARY`, a handle),
  `reactors` (330s of `{ACAD_REACTORS`), `app_groups` (other 102
  groups, braces included, as raw groups) and `xdata`
  (`[{"app": "MITCAD_TEST", "groups": [[1000, "kept"], [1070, "7"]]}]`,
  DXF 1001 on). Each is left out when empty.
- An entity's `plot_style` (DXF 380 and 390): `"by_layer"` (left out),
  `"by_block"`, `"default"` or `{"handle": "…"}`; a layer's
  `plot_style` is a handle (DXF 390), left out when none.
- The further entity types: `ATTDEF` (a text's fields with `tag`,
  `prompt`, `modes`, `field_length`, `lock_position`), `SOLID` and
  `TRACE` (`corners`: four points, DXF's order, `thickness`), `IMAGE`
  (`at`, the pixel vectors `u` and `v`, `size` in pixels, `definition`
  and `reactor` handles, `display`, `clipping`, `brightness`,
  `contrast`, `fade`, `clip_type`, `clip` in pixels, `clip_inverted`),
  `MLINE` (`style`, `scale`, `justification`, `flags`, `start`,
  `vertices` with `at`, `direction`, `miter` and each element's
  `params` and `fill`), `REGION` (`body`: its groups as raw groups),
  `TOLERANCE` (`at`, `text`, `direction`, `style`: a dimension style;
  `extent` worked out when it is added), `ARC_DIMENSION` (a dimension's
  fields with `start_angle`, `end_angle`, `partial`, `has_leader`,
  `p17`), `MULTILEADER` (`style`, its leaders' lines and landing, and
  `content`: `{"kind": "nothing"}`, `{"kind": "text", …}` or
  `{"kind": "block", …}`), `ACAD_TABLE` (`at`, `direction`, `style`,
  `row_heights`, `column_widths`, `cells`) and `VIEWPORT` (`center`,
  `width`, `height`, `id`, `status`, the view's `view_center` (measured
  from its `view_target`), `view_height`, `twist`, `view_direction`,
  `view_target`, `flags`, `frozen_layers`, `clip`, other groups in `extra`).
- `UNKNOWN`: an entity MitCad does not read,
  `{"handle": "C2", "layer": "A0", "type": "UNKNOWN", "dxf_type": "WIDGET",
  "groups": [[100, "AcDbWidget"], [10, "1"], …], "followers": […]}`:
  its groups but its handle and common properties, and the records that
  follow it (a 3D polyline's `VERTEX`es and `SEQEND`) as raw objects.
  It takes no place on the plane and is found by no query.
- The tables add `mline_styles`, `mleader_styles`, `table_styles`,
  `groups` (`name`, `description`, `unnamed`, `selectable`, `entities`
  by handle), `image_defs` (`name`, `path`, `pixels`, `pixel_size`,
  `loaded`, `resolution_units`) and `classes` (each `CLASS` record's
  raw groups); a block adds `xref_path`, the handles `begin` and `end`
  (its `BLOCK` and `ENDBLK` records) and `record` (its block record's
  other groups). Each is left out when empty.
- **Raw objects**: every table record and object MitCad does not model,
  `{"type": "XRECORD", "handle": "D0", "groups": […]}`, by handle in the
  file's order.

The saved form is version 2 (version 1 still loads). The manifest adds
`objects`, the raw objects' chunks like a space's:
`[{"sha256": "…", "count": 3}]`, in a design of one file
`[{"count": 3, "objects": [{…}]}]`. An objects chunk file is
`{"format":"mitcad-drafting-objects","version":2,"objects":[`, one
object per line, `]}`; entity chunk files are version 2. A handle used
by an object and an entity is refused.

`mitcad_drafting::dxf::read` now keeps the file:

- entities, table entries and objects keep the file's handles; new
  handles start past `$HANDSEED` and every handle the file uses; a
  handle used twice is given a new one, counted in `handle_clashes` and
  said in a warning;
- the tables have the file's entries only (no line types or styles of a
  new drawing merged in); layer `0`, `Continuous` and the `Standard`
  text and dimension styles are added, with a warning, only when the
  file lacks one it needs; `$TEXTSTYLE` and `$DIMSTYLE` set the current
  styles;
- read besides: the `DIMSTYLE` table, block records, `ATTDEF`,
  `SOLID`, `TRACE`, `IMAGE` with its `IMAGEDEF`, `TOLERANCE`, `MLINE`
  with its `MLINESTYLE`, `REGION`, `VIEWPORT` (in model space; paper
  space: "DXF read and write of a drawing's spaces" below), `GROUP` objects and plot style names;
- what it does not read (3D entities, entities tilted out of the
  plane; dimensions, leaders, `MULTILEADER`
  and `ACAD_TABLE` are read) and entities with defects are still counted, and kept as
  `UNKNOWN` entities; paper space entities are counted and left out.

### Drawing units and header variables

A drafting drawing keeps its coordinates in its own unit, as a DXF file
has them: nothing is converted to millimeters, so that an inch drawing
read, saved, opened and written keeps its values. **This is the one
exception to the API's millimeters:** `drafting_add`, `drafting_modify`,
`drafting_erase`, `drafting_pick`, `drafting_query` and the command line
take and give lengths in the drawing's unit for its model space and
blocks; a sheet's paper space stays in paper millimeters. Where the
drawing meets the sheets and the 3D model the conversion is explicit:
a model space viewport makes the drawing's lengths millimeters before
its scale (`viewport_projection`), and `Drafting::mm_per_unit` and
`DrawingUnits::to_mm` give the factor (a unitless drawing's taken as
millimeters).

The `drawing` query names the unit and formats:

```json
"drafting_units": {"unit": "inches", "length_format": "architectural", "length_precision": 4,
                   "angle_format": "degrees", "angle_precision": 0, "angle_base": 0.0,
                   "angle_clockwise": false}
```

- `unit`: `unitless`, `inches`, `feet`, `miles`, `millimeters`,
  `centimeters`, `meters`, `kilometers`, `microinches`, `mils`, `yards`,
  `angstroms`, `nanometers`, `microns`, `decimeters`, `decameters`,
  `hectometers`, `gigameters`, `astronomical_units`, `light_years`,
  `parsecs`, `us_survey_feet`, `us_survey_inches`, `us_survey_yards`,
  `us_survey_miles` (DXF `$INSUNITS` 0 to 24).
- `length_format` (`$LUNITS`): `scientific`, `decimal`, `engineering`,
  `architectural` (feet and inches with fractions) or `fractional`;
  `length_precision` (`$LUPREC`, 0 to 8: decimals, or the fraction's
  denominator as a power of 2).
- `angle_format` (`$AUNITS`): `degrees`, `degrees_minutes_seconds`,
  `gradians`, `radians` or `surveyor`; `angle_precision` (`$AUPREC`);
  `angle_base` (`$ANGBASE`, radians: the direction of angle 0) and
  `angle_clockwise` (`$ANGDIR`).

The command line reads typed lengths and angles in these: `12'6"`,
`12'-6 1/2"`, `6"` and `3 1/2` in a drawing of inches or feet; angles in
the angle format, from `angle_base` in its direction, or with their unit
(`45d30'15"`, `50g`, `0.5r`, a bearing `N45dE`). A prompt's `default` is
shown in the drawing's formats.

#### `drafting_units`

```json
{"cmd": "drafting_units", "drawing": "D1", "unit": "inches",
 "length_format": "architectural", "length_precision": 4}
```

- Sets the fields given of the drawing's unit and formats (above); the
  values stay as they are. A new unit sets the measurement too (metric
  for a metric unit or none), whose line type set new line types come
  from. One undo step, `Change the drafting units of Drawing1`; refused
  for a unit or format that is none and a precision over 8.
- Answer: `drawing`, `units`.

**The header** (`mitcad_drafting::header::Header`) is saved with the
drawing (the saved form's `header`, version 3: versions 1 and 2 load as
millimeter drawings, their `CHAIN` line type named `CENTER`) and read
from a DXF file's `HEADER` section: the unit and formats above,
`measurement` (`$MEASUREMENT`: `metric` or `imperial`; a file without
one follows its unit), `ltscale`, `psltscale`, `msltscale`, `celtscale`
(`$LTSCALE`, `$PSLTSCALE`, `$MSLTSCALE`, `$CELTSCALE`), `cannoscale`
(`$CANNOSCALE`, `"1:1"`), `pdmode`, `pdsize`, `lwdisplay`; every other
variable kept in `others` as the file has it (`{"name": "$ACADVER",
"groups": [[1, "AC1027"]]}`), `$HANDSEED` in the seed. Fields at their
defaults are left out. `Header::to_dxf` gives the variables back for the
writer; `Header::dash_scale` (line type scales, a
viewport's scale with `psltscale`, the annotation scale with
`msltscale`) and `Header::point_size` (`pdsize`) are the renderer's and
the plot's. A new entity drawn by a command
takes `celtscale` as its `linetype_scale`.

**Line types follow the measurement:** a metric (or unitless) drawing's
come from the ISO set (millimeters: `CENTER`, `HIDDEN`, `DASHED`,
`PHANTOM` and ISO 128's `ACAD_ISO02W100` to `ACAD_ISO15W100`), an
imperial one's from the imperial set (inches: `CENTER`, `HIDDEN`,
`DASHED`, `PHANTOM`, `DOT`, `DASHDOT`, `DIVIDE`, `BORDER`). A new
drawing has `Continuous`, `DASHED`, `CENTER` and `PHANTOM` of its set;
`Tables::load_linetype` adds another of the set by name. A DXF file's
own line types are kept as they are.

**Line weights** are the 24 standard ones and the three special values
only; a DXF file's other weight is read as the nearest standard one.

Code: `core/drafting/src/units.rs`, `header.rs`, `tables.rs`
(`ISO_LINETYPES`, `IMPERIAL_LINETYPES`), `entity.rs`
(`STANDARD_LINEWEIGHTS`), `dxf/read.rs`, `save.rs`,
`core/model-api/src/drafting.rs` (`drafting_units`). Tests:
`core/drafting/src/units/tests.rs`, `header/tests.rs`,
`save_tests.rs`, `entity_tests.rs`,
`core/model-tests/api/src/drafting_units_4900_tests.rs` and
`core/model/src/drawing/drafting_def.rs` (an inch viewport).

### The command line's keys, aliases and overrides

- **Esc** (`cancel`) ends the running command and keeps what it has
  done, recorded as one undo step; a transparent command's Esc ends it
  alone.
- **`U`** typed at a prompt that asks no text (and Backspace in an empty
  field, `back`) takes back the last value; the whole command stays one
  undo step. An option of the step whose name begins with what is typed
  comes first.
- **Space** is Enter but where a text is asked (the app's field).
  **Enter or Space at an empty prompt** with no command running starts
  the last command again.
- **Aliases**: the classic one- and two-letter ones
  (`command::ALIASES`: `L` line, `PL` polyline, `C` circle, `A` arc, `M`
  move, `CO` copy, `RO` rotate, `TR` trim, `EX` extend, `O` offset, `F`
  fillet, …), each starting its command once that command is there. The
  user's alias file (`Registry::read_alias_file`: a line `alias,
  command` each, `;` or `#` comments) adds to them and changes them;
  `Registry::alias_file` writes them out.
- **Transparent commands** (`CommandDef::transparent`: zoom, pan,
  settings) run during another, typed by name or with `'` before it
  (`'zoom`). The response's `outer` names the command that waits; it
  goes on when the transparent one ends, and the changes are part of
  its undo step. `'` before a command that is not transparent is
  refused.
- **Object snap overrides** typed at a point prompt hold for the next
  point only: `END`, `MID`, `INT`, `APP`, `EXT`, `CEN`, `QUA`, `TAN`,
  `PER`, `PAR`, `NOD`, `INS`, `NEA`, `ORI` (the origin),
  `NON` and `TT` (a tracking point),
  or their full names. The prompt carries it as `"snap": "endpoint"` for
  the view, which snaps the next click to it alone ("Snaps and
  tracking" below).
- **Point modifiers**: `FROM` asks for a base point, then an offset from
  it (`@dx,dy` relative to the base); `M2P` (or `MTP`) asks for two
  points and gives their middle. Their prompts replace the command's
  while they run; `U` takes back their last point.
- **Coordinate prefixes**: `#` before coordinates marks them absolute
  (`#10,5`, `#10<45`), `*` the world's rather than the user coordinate
  system's (`*10,5`, `@*5,0`, `#*10,5`). The user coordinate system is
  set by `CommandLine::set_ucs` ("User coordinate systems" below).
- Refusals say in words what is wrong and what to type; they name no
  ids or coordinates but what was typed.

Code: `core/drafting/src/command/` (`line.rs`, `input.rs`,
`registry.rs`, `snap.rs`), `app/drawings/DraftCommandLine.cpp`. Tests:
`core/drafting/src/command/tests.rs`, `app/tests/draft_command_line.cpp`.

### The command line as a JSON command

The design's drafting command line takes its inputs through one command,
for a person typing in a drawing, MCP and the CLI alike; the commands it
runs are those of `command::COMMANDS` (`line` so far: a first point, then
next points, each segment a `LINE`; `Close` after two segments draws the
last one back to the first point and ends it; Enter or Esc ends it).

#### `drafting_command_line`

```json
{"cmd": "drafting_command_line", "drawing": "D1", "sheet": 0,
 "input": {"input": "text", "text": "l"}}
```

- `drawing`: by id or name. `sheet` (from 0): a command typed now starts
  in that sheet's paper space; left out, in the drawing's model space. A
  running command goes on in the space it started in.
- `input`: one input as "The command line" above writes it.
- Each input that changes the drawing is recorded at once; when the
  command ends (finished, Esc, or another started) its steps are merged
  into one undo step named after it: `Line in the model space of
  Drawing1`, `Line in the paper space of Sheet1 of Drawing1`. `U` and
  `back` take back within the command; Undo afterwards takes back the
  whole command.
- The command line is the design's: a command runs on one drawing at a
  time. An input on another drawing ends the running command first (what
  it did stays); so does anything else that changes the design while it
  runs (another command, Undo): the next input then starts afresh.
- Answer: the response of "The command line" (`command`, `outer`,
  `prompt`, `message`, `ended`) with `drawing` and, when a command ended
  having changed the drawing, `undo`, the label of its step.

#### `drafting_aliases`

```json
{"cmd": "drafting_aliases", "text": "ln, line\n"}
```

- Reads the user's alias file into the design's command line: the
  classic aliases again, then the file's over them (a line `alias,
  command` each, `;` or `#` comments). Changes nothing in the design (no
  undo step).
- Answer: `problems` (a line each the file could not give, in words) and
  `commands` as `drafting_commands` gives them.

#### `drafting_commands`

```json
{"query": "drafting_commands"}
```

- `commands`: each command of the command line with its `id`, `name`,
  `aliases` (sorted) and `transparent`, for completion; `running`: the
  running command's id (null when none); `last`: the last one started,
  which Enter repeats.

Code: `core/model-api/src/drafting_line.rs`,
`core/drafting/src/command/draw_line.rs`, `app/drawings/`
(`DrawingWorkspaceDraft.cpp`: the command line under the sheet). Tests:
`core/model-tests/api/src/drafting_line_4735_tests.rs`,
`core/drafting/src/command/draw_line.rs` (its tests), the UI test
`tools/ui-scripts/drafting-command-line.mitcad-ui` on Linux, Windows and
macOS.

### A DXF file opened as a drawing

#### `drafting_import_dxf`

```json
{"cmd": "drafting_import_dxf", "path": "C:/plans/plate.dxf"}
```

- Reads the ASCII DXF file (`dxf::read_file`, "Reading a DXF file into
  a drawing" above) into a new drawing of the design: its model space
  holds the file's, in the file's unit (`$INSUNITS`; lengths as the file
  has them), with its tables and blocks; one sheet, `Sheet1`, empty.
  `name` names the drawing; left out, the file's name without its
  extension, or the next free `DrawingN` when a drawing has that name.
- One undo step, `Add plate`. Refused, with nothing added, for a file
  that is no ASCII DXF.
- Answer: `drawing`, `name`, `units`, `entities` (how many were read),
  `read` (by DXF type), `not_read` (by what they are: `paper
  space`, `3D POLYLINE`, …), `refused` (not read and defective together), `defects`
  (`line`, `type`, `reason` each), `warnings`, `handle_clashes`.
- The application's File › Open of a `.dxf` makes a new design with it
  (an `.svg` still goes into a sketch); Insert still brings a DXF into a
  sketch (`sketch.import_dxf`).

Code: `core/model-api/src/drafting_dxf.rs`, `app/files/MainWindowFiles.cpp`.
Tests: `core/model-tests/api/src/drafting_dxf_4736_tests.rs` (a small
synthetic inch drawing: its entities in the model space, an OLE frame
counted as not read, saved and opened again the same), the Linux UI test
`tools/ui-import-test.sh` (`--open` of a `.dxf`).

### Snaps and tracking

Where a pointer in a drawing's space lands: the object snaps over the
space's spatial index, then object snap tracking, polar tracking, ortho
and the grid (`core/drafting/src/snap.rs`). Each query looks only at the
entities whose boxes come near the pointer (at most a few hundred, the
nearest first), whatever the size of the drawing.

- **Object snaps**: `endpoint` (of a line, an arc, an elliptical arc, a
  polyline's vertices), `midpoint`, `center` (of a circle, an arc, an
  ellipse), `node` (a point entity), `quadrant` (also an ellipse's axis
  ends), `intersection` (of the curves near the pointer), `apparent_intersection`
  (of their extensions, lines and arcs beyond their ends),
  `extension` (along a line or arc from an acquired end), `insertion` (a
  block reference's or a text's insertion point), `perpendicular` and
  `tangent` (from the step's base point), `nearest` and `parallel`
  (through the base point, parallel to a line acquired or under the
  pointer), `origin` (the current UCS's origin, what `0,0`
  typed means, and the world's origin when the UCS is another; with or
  without an entity there, in each space's own UCS). A point within
  the aperture wins; an end and an intersection are preferred to others
  that are as near, and an entity's point on the origin to the origin.
- **Running snaps** hold at every point prompt while `object_snaps` is
  on; an override typed at the prompt (`END`, …, "The command line's
  keys, aliases and overrides" above) holds alone for the next point;
  `NON` none.
- **Tracking**: the pointer resting on an object snap point (`time`
  given, 0.4 s on the same point) acquires it (up to seven; resting on
  one again releases it); horizontal and vertical tracking lines in the
  current UCS go through each, and through the temporary tracking points
  typed with `TT` (each `TT` and a point: the next point is tracked from
  it). A point given, or another base point, clears them.
- **Polar tracking** turns the pointer onto rays from the step's base
  point at multiples of `polar_angle` from the UCS's x axis; **ortho**
  forces it onto the UCS's axes through the base point (polar then holds
  no more). Where two guides cross near the pointer the crossing wins.
- **Grid snap** rounds a point no snap or guide holds to the UCS grid of
  `grid` (x and y spacing).
- The UCS is the world's for now (`Ucs::WORLD` of the command line): the
  guides and the grid follow it when one is set.

#### `drafting_snap_settings`

```json
{"cmd": "drafting_snap_settings", "drawing": "D1",
 "running": ["endpoint", "midpoint", "intersection"], "polar_angle": 0.5235987755982988}
```

- `drawing`: by id or name. Each field given replaces the drawing's:
  `object_snaps` (the running snaps on or off), `running` (the snap
  names above), `tracking`, `polar`, `polar_angle` (radians, above 0 and
  at most a turn), `ortho`, `grid_snap`, `grid` (`[x, y]`, above 0).
  Defaults: object snaps on with `endpoint`, `center`, `intersection`,
  `extension` and `origin`; a drawing saved with settings of its own
  keeps its running list; tracking and polar on at 90°; ortho and grid snap
  off; grid 10 by 10.
- The settings are the drawing's, saved with it (not written to DXF).
- One undo step, `Change the snaps of Drawing1`; refused, with nothing
  changed, for a polar angle or a grid spacing out of range.
- A drafting command running on the design's command line goes on after
  it, from the same step (the application's toggles F3, F8, F10 and F11
  are pressed during commands; owner's decisions of 14.12.2026); the
  command's one undo step then holds this one.
- Answer: `drawing`, `snaps` (all the settings). The `drawing` query
  gives them too, as `drafting_snaps` (the defaults for a drawing without
  drafting).

#### `drafting_snap`

```json
{"query": "drafting_snap", "drawing": "D1", "sheet": 0, "at": [70.4, 100.4],
 "aperture": 2.5, "time": 12.75}
```

- `drawing`; `sheet` (from 0): that sheet's paper space, left out the
  model space; `at`: the pointer in the space's unit; `aperture`: how far
  an object snap reaches, in the space's unit (the view: 10 pixels).
- `time` (seconds, any clock that only goes forward): the pointer's
  clock; resting on a snap point acquires it for tracking. Left out,
  nothing is acquired or released.
- `base`, `snap` and `tracking` (the step's base point, an override and
  temporary tracking points) are read from the command line while a
  command runs on that drawing and space; given, they replace them.
- `sheet_snaps` (default false; the application sends it on a sheet):
  the point also snaps to what the sheet's views show of the model, as
  the sheet's Line does (`drawing_pick` with `"want": "snap"` and
  `"quadrants": true`), within the aperture: an edge's end (`endpoint`),
  a straight edge's middle (`midpoint`), a circle's or an arc's `center`
  and its `quadrant`s, whichever snaps run, while the object snaps are
  on; with an override the nearest of its kind, though a point of
  another kind is nearer. The nearer of such a point and the space's own object
  snap holds; the answer's `view` is the view it is of. Where no object
  snap holds and the drawing's Snap to Grid is on (`snap_grid`, `grid` of
  `edit_drawing`), the point lands on the sheet's grid (`guide` `grid`),
  before polar tracking and tracking; with ortho it slides along its
  axis onto the grid.
- `free` (default false): placed freely, as with Shift or Alt held: no
  running snap, no tracking and no grid; ortho and a typed override hold.
- `except`: handles of the space not snapped to (those a drag moves).
- `running_changes` (default none): object snaps turned on or off over the
  drawing's running ones for this query alone, by name
  (`{"midpoint": true, "center": false}`): the application's Object snap
  menu, whose choices are not saved. A kind left out runs as the drawing
  has it. With `sheet_snaps` a kind turned off is not taken from a view
  either: the nearest view point of another kind holds. While
  `object_snaps` is off none of them runs, and an override still holds
  alone.
- Answer: `point` (where a click lands), `snap` (the object snap that
  holds) or `guide` (`polar`, `ortho`, `tracking`, `grid`; neither for a
  free point), `entities` (the handles it is on), `lines` (the guide,
  extension, parallel, perpendicular and tangent lines, `from` and `to`),
  `distance` and `angle` from the base point (radians), `hint` (in
  English, the guide's distance and angle in the drawing's formats:
  `Polar: 100.5000 < 0°`), `acquired` (the tracking points, `at` and
  `snap`) and `looked_at` (how many entities were tested).
- Only what is drawn is snapped to: not an invisible entity, one whose
  layer is off or frozen (in a block too), nor the reference a block is
  edited in place through. A locked layer's entities are snapped to.
- The acquired points are kept per drawing and space for the session,
  not saved.

Code: `core/drafting/src/snap.rs` (`snap/points.rs`, `snap/guides.rs`,
`snap/tracker.rs`), `core/model-api/src/drafting_snap.rs`; the view:
`app/drawings/DraftSnap.cpp`.
Tests: `core/drafting/src/snap/tests.rs` (each snap kind, the guides, the
UCS, the tracker, and a pointer moving over the 100 000-entity drawing
within its per-move budget), `core/model-tests/api/src/drafting_snap_4738_tests.rs`,
`core/model-tests/drawing-views/src/drafting_sheet_snaps_7453_tests.rs`
(`sheet_snaps`, `free`, `except`, `running_changes` on a view, and
`drafting_pick`'s `beside_items`) and the UI tests of
`tools/ui-scripts/drafting-snaps.mitcad-ui` (`tools/ui-drafting-snaps-test.sh`)
and `tools/ui-scripts/drafting-snap-menu-7755.mitcad-ui`
(`tools/ui-drafting-snap-menu-7755-test.sh`).

### Layers, line types and the Properties palette

An entity's color, line type, line weight and transparency are its own,
**by layer** (its layer's) or **by block** (those of the block reference
it is drawn through; white, the continuous line and the default weight
for an entity drawn alone). An entity of a block on layer `0` takes the
reference's layer. `mitcad_drafting::layers::resolve` gives an entity's
properties as drawn; a sheet's item and a model space viewport take its
pen and its visibility from it. A layer's states, in their established
drafting meaning:

- **on/off**: an off layer's entities are not drawn;
- **frozen**: not drawn and not regenerated; the current layer cannot be
  frozen and a frozen layer cannot be made current;
- **locked**: drawn faded, snapped to, but not edited (the commands
  below refuse an entity on a locked layer), unlike what is not drawn,
  which no snap takes ([`drafting_snap`](#drafting_snap));
- **plot**: its entities are plotted;
- **frozen in a viewport**: a model space viewport's own
  `frozen_layers`; the layer stays thawed elsewhere.

A layer's name is not empty, at most 255 letters, without `<>/\":;?*|,=`
and a backquote, and no other layer's (without case). A new layer is
white (7), continuous, of the default weight, on, thawed, unlocked and
plotted. Layer Previous remembers the layers' states before each change
of states in this session (32 at most; not saved); an isolation's states
to give back are saved with the drawing (`tables.isolation`, optional:
drawings saved before load unchanged, no new form version).

#### `drafting_add_layer`

```json
{"cmd": "drafting_add_layer", "drawing": "D1", "name": "Walls", "current": true}
```

- `name` left out: the next free `LayerN`. `current`: make it current.
- One undo step, `Add layer Walls to Drawing1`. Answer: `drawing`,
  `layer` (its handle), `name`.

#### `drafting_edit_layer`

```json
{"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "Walls", "color": 1,
 "linetype": "DASHED", "lineweight": 35, "on": true, "frozen": false,
 "locked": false, "plot": true, "description": "Outer walls", "current": false}
```

- `layer` by name or handle; every other field optional, checked all
  before any is set: `name` (layer `0` keeps its), `color` (1 to 255 or
  `"#rrggbb"`), `linetype` (a loaded one by name or handle),
  `lineweight` (a standard weight or -3, the default), `on`, `frozen`,
  `locked`, `plot`, `description`, `current`.
- One undo step, `Edit layer Walls of Drawing1`. Answer: `drawing`,
  `layer`.

#### `drafting_current_layer`

```json
{"cmd": "drafting_current_layer", "drawing": "D1", "layer": "Walls"}
{"cmd": "drafting_current_layer", "drawing": "D1", "entity": "2A", "sheet": 0}
```

- The layer by name or handle, or an entity's layer (Make Layer of
  Selection Current; of `sheet`'s paper space, else the model space).
  Refused for a frozen layer. Answer: `drawing`, `layer`.

#### `drafting_isolate_layers`

```json
{"cmd": "drafting_isolate_layers", "drawing": "D1", "layers": ["Walls"], "handles": ["2A"]}
```

- The layers given and those of the entities given are turned on and
  thawed, every other layer off; the current layer becomes the first of
  them unless it is one. A second isolation keeps the first one's states.
  Answer: `drawing`, `layers` (handles).

#### `drafting_unisolate_layers`

```json
{"cmd": "drafting_unisolate_layers", "drawing": "D1"}
```

- Gives the layers the states they had before the first isolation and the
  current layer back; refused when none are isolated.

#### `drafting_layer_previous`

```json
{"cmd": "drafting_layer_previous", "drawing": "D1"}
```

- Gives the layers back their states (on, frozen, locked, plot, color,
  line type, line weight) and the current layer as they were before the
  last change of states; names and new layers stay. Answer: `drawing`,
  `previous` (how many more steps back there are).

#### `drafting_match_layer`

```json
{"cmd": "drafting_match_layer", "drawing": "D1", "handles": ["2B", "2C"], "entity": "2A"}
```

- Layer Match: the entities onto a `layer` (by name or handle) or onto
  another `entity`'s layer, of `sheet`'s paper space or the model space.
  Answer: `drawing`, `layer`, `handles`.

#### `drafting_load_linetype`

```json
{"cmd": "drafting_load_linetype", "drawing": "D1", "names": ["HIDDEN"]}
```

- Loads line types of the drawing's library by name (the ISO set for a
  metric drawing, the imperial set for inches and feet; `drafting_layers`
  lists those not loaded); one already loaded stays. Answer: `drawing`,
  `linetypes` (handles).

#### `drafting_line_display`

```json
{"cmd": "drafting_line_display", "drawing": "D1", "ltscale": 2, "celtscale": 1,
 "lineweights_shown": true}
```

- `ltscale` (`$LTSCALE`, every line type's dashes), `celtscale`
  (`$CELTSCALE`, the scale new entities take), `lineweights_shown`
  (`$LWDISPLAY`: line weights on the screen; they always plot). Answer:
  the three.

#### `drafting_viewport_layers`

```json
{"cmd": "drafting_viewport_layers", "drawing": "D1", "view": 3,
 "freeze": ["Walls"], "thaw": ["Grid"]}
```

- Freezes and thaws layers (by name or handle) in one model space
  viewport only: its view's `frozen_layers`. Answer: `drawing`, `view`,
  `frozen_layers`.

#### `drafting_set_properties`

```json
{"cmd": "drafting_set_properties", "drawing": "D1", "handles": ["2A", "2B"],
 "layer": "Walls", "color": 256, "linetype": "DASHED", "lineweight": -1,
 "linetype_scale": 0.5, "transparency": "by_layer"}
{"cmd": "drafting_set_properties", "drawing": "D1", "handles": ["2C"],
 "geometry": {"diameter": "25", "center": "10,20"}}
```

- The Properties palette's change of a selection (of `sheet`'s paper
  space, else the model space): `layer`, `color` (256 by layer, 0 by
  block, an index or `"#rrggbb"`), `linetype` (`ByLayer`, `ByBlock` or a
  loaded one), `lineweight` (-1 by layer, -2 by block, -3 the default or
  a standard weight), `linetype_scale`, `transparency` (`"by_layer"`,
  `"by_block"` or `{"alpha": 0…255}`); fields left out stay.
- `geometry` (entities of one type): their own values by key, each
  typed as the command line reads it (lengths in the drawing's unit,
  angles in its format, points `x,y`); the keys are those
  `drafting_properties` marks `editable` (every type's rows, the
  selection instead of `handles` and `plot_style`: "The Properties palette
  by entity kind" below).
- Refused for an entity on a locked layer. One undo step, `Change the
  properties of 2 entities of the model space of Drawing1`. Answer:
  `drawing`, `handles`.

#### `drafting_match_properties`

```json
{"cmd": "drafting_match_properties", "drawing": "D1", "source": "2A",
 "handles": ["2B"], "properties": ["layer", "color"]}
```

- Copies the source's `layer`, `color`, `linetype`, `lineweight`,
  `linetype_scale`, `transparency` and `plot_style` (those named, else
  all) onto the entities. Refused for an entity on a locked layer.
- `properties` takes the special properties of the command line's Match
  Properties too, copied as it copies them, each only
  between entities of the kinds that have it: `text` (a text's or
  multiline text's style and height; a text's width factor and oblique
  angle from a text), `dimension` (its style and overrides, laid out
  again), `hatch` (pattern, angle, scale and spacing, or the solid or
  gradient fill; its boundary stays), `polyline` (its width), `viewport`
  (its scale and frozen layers; its center and size stay), `table` (its
  style) and `multileader` (its style, leader type, arrow and arrow size,
  landing, dogleg and landing gap). Left out, `properties` is the general
  ones only. One undo step. Answer: `drawing`, `handles`; `not_copied`
  (when there are any) lists the named special properties no entity took,
  because the source or every entity is of a kind without them.

#### `drafting_layers`

```json
{"query": "drafting_layers", "drawing": "D1", "view": 3}
```

- `layers` (layer `0` first, then by name): `handle`, `name`, `color`,
  `color_name` (`Red` … `White`, `Color 30`, `#rrggbb`), `rgb`,
  `linetype` (its name), `lineweight`, `lineweight_name` (`0.35 mm`,
  `Default`), `on`, `frozen`, `locked`, `plot`, `description`,
  `current`; with `view` (a model space viewport) also
  `viewport_frozen`.
- `current` (its name), `isolated`, `previous` (Layer Previous steps),
  `linetypes` (`handle`, `name`, `description`, `pattern`, `elements`:
  a complex line type's shapes and texts), `library`
  (the library's names not loaded), `lineweights` (-3 and the 24
  standard weights), `ltscale`, `celtscale`, `lineweights_shown`.

#### `drafting_properties`

```json
{"query": "drafting_properties", "drawing": "D1", "sheet": 0, "handles": ["2A"]}
```

- `count` (the entities found), `handles` (theirs, the handles not
  found in the space left out), `type` (their DXF type when they share
  one), and the properties they share, null where they differ: `layer`
  (its name), `color` with `color_name`, `linetype` (`ByLayer`,
  `ByBlock` or its name), `lineweight` with `lineweight_name`,
  `linetype_scale`, `transparency`; `locked` (one is on a locked
  layer).
- For one entity also `handle`, `drawn` (`rgb`, `linetype`,
  `lineweight_name` as drawn, by layer resolved) and `geometry`: rows
  of `key`, `label`, `kind` (`length`, `angle`, `sweep`, `area`,
  `number`, `point`, `text`), `value`, `shown` (in the drawing's
  formats, as it can be typed again) and `editable`. A line has `start`,
  `end`, `length` (editable along its direction), `angle`, `delta_x`,
  `delta_y`; a circle `center`, `radius`, `diameter`, `circumference`,
  `area`; an arc `center`, `radius`, `start_angle`, `end_angle`,
  `total_angle`, `arc_length`; an ellipse `center` and its radii; a
  point `at`; a polyline `vertices`, `width`, `length` and, closed,
  `area`; a construction line or ray `base`, `angle`; a text `text`,
  `at`, `height`, `rotation` (a multiline text also `width`); a block
  reference `at`, `rotation`, `scale_x`, `scale_y`.
- `selected`, `types`, `rows` (every type's own rows),
  `transparency_name` and plot styles: "The Properties palette by
  entity kind" below.

Code: `core/drafting/src/layers.rs`, `core/drafting/src/properties.rs`,
`core/model-api/src/drafting_layers.rs`, `app/drawings/DraftLayerList.cpp`,
`app/drawings/DrawingWorkspaceLayers.cpp`. Tests:
`core/drafting/src/layers/tests.rs` (by layer and by block resolution),
`core/drafting/src/properties/tests.rs`,
`core/model-tests/api/src/drafting_layers_4743_tests.rs`,
the UI test `tools/ui-scripts/drafting-layers.mitcad-ui`.

### The drafting view

What the application draws of a drawing's 2D drafting content comes as
tiles, one for each chunk of the space's store, by the chunk's token: a
view keeps the tiles it holds and sends their tokens, so that after an
edit only the tiles of the chunks it touched come again.

#### `drafting_view`

```json
{"query": "drafting_view", "drawing": "D1", "window": [[0, 0], [400, 300]],
 "pixel": 0.5, "view_height": 300, "known": ["17", "18"]}
```

- `drawing`: by id or name. `sheet` (from 0) gives that sheet's paper
  space, left out the model space; `sheet` with `view` (a model space
  viewport's id on it) gives the model space as that viewport shows it:
  its window (unless `window` is given), its scale for `$PSLTSCALE` and
  its frozen layers; drawn faded while a block or an external reference
  is edited in place in that sheet's paper space.
- `window`: two opposite corners in the space's units; only the chunks
  it meets are looked at (the space's spatial index), and only what it
  covers is drawn.
- `pixel`: a pixel's size in the space's units; curves are drawn as
  segments within half of it, and an entity smaller than it is left out
  (`culled`), a point never.
- `view_height`: the height a point's size in percent (`$PDSIZE` below
  0) is of; left out, the window's.
- `known`: the tokens of the tiles the asker holds; their tiles are left
  out of the answer.
- Drawn as the drawing's header has it: dash lengths by `$LTSCALE`, the
  entity's own scale and `$CELTSCALE`, in a viewport by its scale when
  `$PSLTSCALE` is on, in the model space by the annotation scale
  (`$CANNOSCALE`) when `$MSLTSCALE` is on; a pattern finer than the
  pixel drawn as a continuous line; points by `$PDMODE` and `$PDSIZE`;
  line weights only with `$LWDISPLAY`. Colors, line types and line
  weights by layer and by block resolved; block references, dimensions
  (their blocks), hatches (filled, or their pattern lines clipped to
  their boundary and the window; filled too where the lines lie closer
  than a pixel and a half), texts (as runs), construction lines clipped to the
  window. A sheet's own items (the sheet's sketch) are left to the
  `drawing` query.
- Answer: `drawing`, `units` (the drawing's `DrawingUnits`), `style` (a
  key of the header and tables the tiles were drawn with: when it
  changes, every tile is to be asked for again), `chunks` (the tokens of
  the chunks the window meets, in draw order), `tiles` (those not in
  `known`: `token`, `position`, `entities` drawn, `groups` by pen:
  `color` `#rrggbb` or none for the view's ink, `weight` in millimeters
  with `$LWDISPLAY`, `alpha`, `lines` as flat `[x0, y0, x1, y1, …]`
  polylines, `fills` as lists of rings (even-odd), `bands`, the areas
  polylines' widths cover, as lists of overlapping rings (filled by the
  nonzero rule), `dots`, `texts` with `at`,
  `height`, `rotation`, `width`, `text`, and `wipeouts`), `shown`,
  `culled`, `extents` of the whole space; for a viewport `viewport`:
  `window`, `middle`, `place` on the sheet, `scale` (sheet
  millimeters per unit) and `rotation` (the view's turn, degrees
  counter-clockwise): a model point p lies on the sheet at
  `place + (p - middle) * scale`, turned by `rotation` about `place`;
  the tiles are the model space's, not turned; `locked`: whether the
  view's frame `VIEWPORT` has Display Locked, as `drafting_add_viewport`
  and `drafting_edit_viewport` answer it.

The `drawing` query's `"drafting_drawn": true` leaves the lines of model
space viewports out of the sheet's answer (their groups come with no
items and `"drafting": true`): the application draws them from
`drafting_view`, and a model space edit leaves the sheet's answer as it
was.

The drafting command line's **Zoom** (`Z`) and **Pan** (`P`) are
transparent: typed during another command (`Z`, `'zoom`) they run and the
command goes on. They change no drawing; their last response carries
`view`, what the view is to do: `{"change": "window", "min": […], "max":
[…]}`, `{"change": "extents"}`, `{"change": "scale", "factor": 2}` (Zoom's
In; Out 0.5), `{"change": "previous"}` or `{"change": "pan", "by": [dx,
dy]}` (what is shown moves by it).

Code: `core/drafting/src/render.rs` (the renderer),
`core/drafting/src/command/view_cmds.rs`,
`core/model-api/src/drafting_view.rs`. Tests: `core/drafting/src/render/tests.rs`
(line type scales, PSLTSCALE and MSLTSCALE, patterns, points, line
weights, colors, windows and culling, an edit's one tile, 100 000
lines), `core/model-tests/api/src/drafting_view_4737_tests.rs` (tiles
and `known`, an edit's one tile, dashes by `$LTSCALE` and in a viewport
with `$PSLTSCALE` on and off, `drafting_drawn`),
`core/model-tests/api/src/drafting_view_locked_5826_tests.rs` (a
viewport's `locked` set, cleared, undone and redone), the UI test
`tools/ui-scripts/drafting-viewport-model-tab-5814.mitcad-ui` on Linux,
Windows and macOS (the view's panel's Display Locked note).

### Selection and grips

A drawing's model space or a sheet's paper space has one selection at a
time, the design's command line's: selecting in another space drops it.
Clicks, windows and crossings go through the space's spatial index
(`core/drafting/src/select.rs`); an entity that is not shown (its layer
off or frozen, or itself invisible) or is on a locked layer is never
selected (a locked layer's entities are still drawn faded and snapped
to). Selecting changes no drawing and makes no undo step.

- **Window and crossing**: a window takes the entities wholly inside it,
  a crossing those it touches too. A drag from left to right is a window,
  one from right to left a crossing.
- **Two click rules** (Preferences' Classic drafting selection):
  `mitcad`, the default (`docs/ui-conventions.md`): a click replaces the
  selection, Ctrl or Shift + click adds an entity or takes a selected one
  out, a click on empty space clears it (not with Ctrl or Shift held); a
  window or crossing replaces the selection, with Ctrl or Shift adds to
  it. `classic`: a click adds, Shift + click takes out, a click on empty
  space changes nothing; a window or crossing adds, with Shift takes
  out. Esc with no command running clears the selection in both.
- **Cycling**: of entities overlapping under a click the nearest is taken
  first (of equally near ones the topmost); `cycle` takes the next ones
  in turn.
- **Noun-verb**: a drafting command started while entities are selected,
  whose first step asks for a selection, takes them at once; any other
  command started (not a transparent one) clears the selection.
- **Verb-noun**: while a command asks for a selection on the space,
  clicks and windows add to the selection whatever the rule (Shift takes
  out), and Enter with nothing typed gives it to the command (the
  prompt's `default` shows how many, `selected` too). Typed there: `ALL`
  (every selectable entity of the space), `P` or `Previous` (what the last
  command took), `W` or `Window` and `C` or `Crossing` (then two corners).
  An option of the step's own of that name comes first.
- What a command took is the **previous** selection, and the selection is
  cleared; after Grip Edit it stays.
- **Grips** of a selected entity: a line's ends and middle, a polyline's,
  a leader's, a solid's and a wipeout's vertices, a circle's center and
  quadrants, an arc's ends, middle and center, an ellipse's center and
  axis ends, a spline's control points, the insertion point of a point,
  a construction line, a ray, a text, a multiline text and a block
  reference. Shown and edited for at most 100 selected entities
  (`GRIP_LIMIT`).
- **Grip Edit** (`grip_edit`, what a click on a grip starts on the
  command line): its selection (the selection at once), `Hot grip` (a
  grip's point), then the hot grip's mode. `Stretch to point`: every
  selected entity with a grip there has it dragged: an end, a vertex or a
  control point moves, a middle, a center or an insertion point moves the
  entity, a circle's quadrant sets its radius, an ellipse's axis end its
  axis, an arc's end or middle gives the arc through the other two
  points. `Move to point`, `Rotation angle`, `Scale factor` (a factor
  above 0, or a point's distance from the grip) and `Second point of the
  mirror line`: every selected entity moved, turned, scaled or mirrored
  about the grip by Move's, Rotate's, Scale's and Mirror's own transform
  (a mirrored text as `$MIRRTEXT` says, a dimension with its drawn block,
  an associative hatch following a boundary moved without it). Enter
  goes on to the next mode (Stretch, Move, Rotate, Scale, Mirror, around
  again); each mode is an option too. Each value can be typed while
  dragging: a distance towards the pointer (direct distance),
  coordinates, an angle, a factor. One undo step, `Grip Edit in the model
  space of Drawing1`. What Move refuses is refused in its words (a
  region, an entity MitCad does not read, a sheet's viewport turned or
  mirrored).

#### `drafting_select`

```json
{"cmd": "drafting_select", "drawing": "D1", "how": "window",
 "corners": [[0, 0], [100, 50]]}
```

- `drawing`; `sheet` (from 0): that sheet's paper space, left out the
  model space.
- `how`: `click` (`at`, `tolerance` in the space's unit, the view's 5
  pixels; `cycle` from 0 among the entities under it, nearest first,
  around again; `replacing`: the handle a cycled click takes the place
  of), `window` (`corners`: where the drag started and ended; `kind`
  `window` or `crossing`, left out by the drag's direction), `all`,
  `previous`, `clear`, `set`, `add` and `remove` (`handles`; set and add
  refuse an entity the space does not have or that cannot be selected).
- `ctrl`, `shift`: the keys held; `rule`: `mitcad` (the default) or
  `classic`.
- Answer: `drawing`, `count`, `handles` (the first 1000), `previous`
  (how many), `selecting` (a command asks for a selection on the space
  now); a click's `picked` (or null) and `under` (how many entities are
  under it); a window's `kind` and `found`.

#### `drafting_selection`

```json
{"query": "drafting_selection", "drawing": "D1",
 "window": [[0, 0], [400, 300]], "pixel": 0.5}
```

- `drawing`, `sheet` as above. What is gone or can no longer be selected
  leaves the selection once after each change of the design (the
  selection is walked, not the space).
- Answer: `drawing`, `count`, `handles`, `previous`, `selecting`;
  `grips` (`handle`, `at`, `kind`: `end`, `mid`, `center`, `quadrant`,
  `vertex`, `control`, `insertion`, and a dimension's `definition` and
  `text`) when at most 100 entities are
  selected; with `window` and `pixel`, the `highlight` of the selected
  entities the window shows as `drafting_view` draws them (`lines`,
  `fills`, `bands`, `dots`, `texts`, in one group: the view paints it in
  its selection color; a wide polyline with the line along its middle
  too), how many it `drawn` (at most 10 000) and `more` when
  some were left out.

Code: `core/drafting/src/select.rs`, `core/drafting/src/grips.rs`,
`core/drafting/src/command/grip.rs`, `core/drafting/src/command/line/selecting.rs`,
`render_selected` in `core/drafting/src/render.rs`,
`core/model-api/src/drafting_select.rs`; the view:
`app/drawings/DrawingWorkspaceSelect.cpp`, the preference
`app/drawings/DraftSelectionRule.cpp`.
Tests: `core/drafting/src/select/tests.rs` (windows and crossings against
a scan of every entity, the click rules, cycling, previous, locked
layers, the highlight), `core/drafting/src/grips/tests.rs`,
`core/drafting/src/command/grip/tests.rs`,
`core/model-tests/api/src/drafting_select_4739_tests.rs`, the unit test
`draft_selection`, and the UI tests of
`tools/ui-scripts/drafting-selection.mitcad-ui`
(`tools/ui-drafting-selection-test.sh`).

### Draw commands

The drafting command line (`drafting_command_line`) runs these draw
commands after Line, each by its id, its name or its alias, with the
options of its prompts (typed by id, name or a unique start of the name).
Each draws in the space it was started in, is one undo step named after it
(`Circle in the model space of Drawing1`), and on Esc keeps what it drew;
`U` takes back its last input. `drafting_commands` lists them with their
aliases. Lengths are in the drawing's unit, angles in degrees as typed.

- **Polyline** (`PL`): Start point, then Next point until Enter. Options:
  Arc (tangent arcs from the last direction; in arc mode Line, Second
  point for an arc through two points), Close (back to the first point,
  ends), Halfwidth and Width (the next segment's starting and ending
  width, the following ones the ending one), Length (a line along the last
  direction). One `LWPOLYLINE`, updated as points are given.
- **Circle** (`C`): Center point and Radius (option Diameter); 3P (three
  points on it); 2P (the ends of a diameter); Ttr (a point on each of two
  lines, arcs or circles, then the radius; the circle whose points of
  contact lie nearest the picks).
- **Arc** (`A`): three points; Start, Center, then End point (its
  direction), Angle (included, negative clockwise) or Chord length
  (negative: the larger arc); Start, End, then Center point, Angle,
  Direction (the tangent at the start) or Radius (negative: the larger
  arc); Center first, then Start and the end as after Start, Center.
  Counter-clockwise where the form does not say the way.
- **Rectangle** (`REC`): First corner point (options Chamfer with two
  distances, Fillet with a radius, Width), Other corner point (options
  Dimensions, a length and a width with the corner then saying which way,
  and Rotation). A closed `LWPOLYLINE`.
- **Polygon** (`POL`): Number of sides (3 to 1024, default 4), Center of
  polygon, then Inscribed in circle or Circumscribed about circle and the
  radius (the bottom edge level); option Edge: two ends of an edge, the
  polygon on its left.
- **Ellipse** (`EL`): Axis endpoint, Other endpoint of axis, Distance to
  other axis (option Rotation about the first axis); option Center: its
  center and one axis end first. Option Arc: an elliptical arc, then Start
  angle and End angle (option Included angle), directions from the center
  counter-clockwise. An `ELLIPSE`.
- **Spline** (`SPL`): points until Enter; option Method chooses Fit (a
  cubic through the points, natural ends, chord-length knots; the points
  kept as fit points) or CV (the points are its control points, cubic or
  of one degree less than the points, clamped even knots). A `SPLINE` from
  the second point on.
- **Point** (`PO`): one `POINT`.
- **Construction Line** (`XL`, id `xline`): a point, then Through point
  until Enter, an `XLINE` each; options Horizontal, Vertical, Angle
  (through each point given) and Bisect (a vertex, a start point, then an
  end point for each line).
- **Ray**: a start point, then Through point until Enter, a `RAY` each.
- **Donut** (`DO`): Inside diameter (default 0.5), Outside diameter
  (default 1, or twice the inside one), then centers until Enter: each a
  closed `LWPOLYLINE` of two half circles as wide as the ring.
- **Revision Cloud** (`revcloud`): First corner point and Opposite corner
  point (Rectangular), or with Polygonal points until Enter; Arc length
  (default 15, in an imperial drawing's model space 0.5) sets the arcs'
  chord. A closed `LWPOLYLINE` of arcs bulging out.
- **Wipeout**: points until Enter; a `WIPEOUT` from the third point on.

Code: `core/drafting/src/command/draw*.rs`. Tests: the modules' own
(`cargo test -p mitcad-drafting draw`),
`core/model-tests/api/src/drafting_draw_4740_tests.rs`.

### The modify commands: transforms

`drafting_command_line` runs the modify commands of the transform group;
no JSON command of their own. Each selects first: `selection` inputs
(`{"input": "selection", "handles": ["2A"]}`; the application's click at
a selection request gives the handle `drafting_pick` finds) add to the
set, Enter ends it (refused while empty, and for a handle not in the
space). Each command is one undo step named by it (`Move in the paper
space of Sheet1 of Drawing1`); a refusal changes nothing.

| Command (alias) | Asks, after the selection |
|---|---|
| Erase (`E`) | nothing: Enter erases the set |
| Move (`M`) | `Base point` (option Displacement), `Second point`; Enter there moves by the base point |
| Copy (`CO`) | as Move; a copy at each second point until Enter |
| Rotate (`RO`) | `Base point`, `Rotation angle` (options Copy, Reference: `Reference angle` typed or by two points, then `New angle`) |
| Scale (`SC`) | `Base point`, `Scale factor` (more than 0; options Copy, Reference: `Reference length` typed or by two points, then `New length`) |
| Mirror (`MI`) | two points of the mirror line, `Erase the source entities?` (Yes, No; default No) |
| Stretch (`S`) | no selection: two corners of a crossing window, `Base point` (option Displacement), `Second point` |
| Align (`AL`) | first source and destination points, second ones (Enter: move only), `Scale the entities to the alignment points?` (default No) |
| Array (`AR`) | `Array type`: Rectangular (rows, columns, their distances), Polar (center, items, `Angle to fill` default a whole turn, rotated or not), Path (a path curve, base point, items, aligned or not); at most 100 000 entities |
| Draw Order (`DR`) | Bring to front, Send to back, Above an entity, Under an entity (then that entity) |

- Exact for every kind: arcs keep their sense (a mirror swaps their
  angles), ellipses' parameters are mirrored, polyline bulges change sign
  in a mirror and widths scale, splines' control and fit points move,
  block references take a mirror in their x scale (their attributes stay
  readable), hatches' loops, pattern lines and seeds go with them,
  dimensions' points and blocks go with them (a copy gets an anonymous
  block of its own), a length measured scales and an angle stays. Other
  applications' extended data follows its group codes (1011 points,
  1012 displacements, 1013 directions, 1041 distances, 1042 scale
  factors).
- Text in a mirror follows the header's `$MIRRTEXT`: 0 (or none) keeps
  it readable at its mirrored place; 1 mirrors it (DXF 71: backwards or
  upside down).
- Refused with the reason: a region and an entity MitCad does not read
  (their geometry is the file's), a sheet's viewport turned, mirrored or
  copied.
- Copies go on top of the draw order in the selection's order, with new
  handles; a hatch copied with its boundary names the copied boundary,
  one moved without it is no longer associative.
- Stretch: what the window holds wholly moves; of what it crosses, the
  points inside move (a line's ends, a polyline's vertices, an arc's end
  keeping its height over its chord, a dimension's points: its drawn
  block is then dropped and drawn again); an entity placed by one point
  (a circle, a text, a block reference) moves when that point is inside.
- Path array: evenly spaced by length from the path's start to its end
  (a closed path: round it); aligned copies turn as the path turns from
  its start.

Code: `core/drafting/src/transform.rs`, `core/drafting/src/modify.rs`,
`core/drafting/src/command/modify_cmds.rs`, `array_cmd.rs`, `select.rs`.
Tests: `core/drafting/src/transform/tests.rs` (every kind moved and back,
turned, scaled, mirrored; `$MIRRTEXT`; extended data),
`core/drafting/src/modify/tests.rs`, `core/drafting/src/command/modify_tests.rs`
(each command, Back, Copy, Reference, arrays, one move of 100 000 lines
changing one chunk), `core/model-tests/api/src/drafting_modify_4741_tests.rs`,
the UI test `tools/ui-scripts/drafting-modify.mitcad-ui`.

### Modify commands

The geometry group of the drafting command line's modify commands, on
`core/geom2d`'s intersections, offsets, corner fillets and polylines of
lines and arcs (`mitcad_geom2d::bulge`, widths kept); typed by name or
alias in `drafting_command_line`. A step that asks for **one object**
(`"ask": "entity"`) takes the input `{"input": "pick", "handle": "2A",
"at": [x, y]}`: the entity and where it was picked, which decides the
piece trimmed, the end extended or the side kept. A typed or clicked
point there picks the nearest entity within a thousandth of the space's
extent. `pick` answers a point step with its point and a selection step
with its entity. Edges near an object are found through the space's
index, not by a walk over every entity.

| Command (alias) | Steps | Result |
|---|---|---|
| Offset (`O`) | `Offset distance` (option Through; default the last, `$OFFSETDIST`, -1 for Through), then `Object to offset` and `Side to offset to` (or `Point to pass through`) until Enter | A copy with the object's properties; a polyline's corners sharp, its arcs and widths kept |
| Trim (`TR`) | `Cutting edges, or Enter for all` (a selection), then `Object to trim` until Enter | The piece between the cuts around the pick taken away; a circle cut twice becomes an arc; an object no edge crosses is erased with every edge and refused with picked ones |
| Extend (`EX`) | `Boundary edges, or Enter for all`, then `Object to extend` until Enter | The end nearer the pick of a line, an arc or an open polyline runs to the nearest edge ahead |
| Fillet (`F`) | `First object (radius r)` (options Radius, Polyline), `Second object` | Lines and arcs cut back to an arc of the radius (`$FILLETRAD`), radius 0 meeting sharp; two segments of one polyline, or with Polyline every corner, rounded in the polyline |
| Chamfer (`CHA`) | `First line (distances a and b)` (options Distance, Polyline), `Second line` | Two lines cut back by the distances (`$CHAMFERA`, `$CHAMFERB`) and joined by a line; in a polyline a straight segment |
| Break (`BR`) | `Object to break`, `Second break point` (option First point: `First break point` first) | The stretch between the points taken away; a closed object needs two points |
| Break at Point | `Object to break`, `Break point` | An open object split in two at the point |
| Join (`J`) | `Objects to join` | Lines on one line become one line; arcs on one circle one arc (a circle when they close); otherwise lines, arcs and open polylines meeting end to end become one polyline |
| Explode (`X`) | `Objects to explode` | Polylines become lines and arcs; block references at a uniform scale become the block's lines, circles, arcs, polylines and points |
| Lengthen (`LEN`) | `Length to add` (options Percent, Total; negative shortens), then `Object to change` until Enter | The end nearer the pick of a line, an arc or an open polyline moved along it |

Each command that changed the drawing is one undo step (`Trim in the
model space of Drawing1`). A refused object (no edge ahead, a radius too
large, objects that do not meet) leaves the drawing as it was and the
step asks again. The four settings are header variables, saved with the
drawing and read from a DXF file.

Code: `core/drafting/src/command/modify/`, `core/drafting/src/command/pick.rs`
(the one-entity prompt; selection sets: "Selection and grips"),
`core/geom2d/src/bulge.rs`. Tests: `core/drafting/src/command/modify/tests.rs`
(each command, also on polylines with arcs and widths),
`core/geom2d/src/bulge.rs`,
`core/model-tests/api/src/drafting_modify_4742_tests.rs`.

### Texts, multileaders, tables and text styles

A **text style** (`tables.text_styles`) gives texts their font, a fixed
height, a width factor, an oblique angle and mirroring, in their
established drafting meaning: height 0 lets each text give its own (the
commands ask for it), any other height is every new text's; a
single-line text (`TEXT`) copies the width factor, oblique angle and
mirroring when it is written and keeps them, a multiline text (`MTEXT`)
takes them from its style when it is drawn. `Standard` keeps its name.
A style's font is a TrueType or OpenType file or family (drawn by the
application through its fonts), empty for the sheets' font, or a shape
font (`.shx`, measured with its own widths and drawn as its strokes
from the shape font library ("Shape fonts and their substitution"); a name without an extension is a shape
font when the library has one of that name). Texts are laid out by
`mitcad_drafting::text` in their style font's metrics (`lay_out_text`,
`lay_out_mtext`: alignment, fit and aligned texts, wrapping, paragraphs,
stacks and the multiline formatting codes `\P \f \H \W \Q \T \C \L \O \K
\A \p \S` and `{…}`); the renderer draws the runs in each style's font
with underline, overline and strike-through.

**Leaders** (`LEADER`) draw their lines and arrowhead (the dimension
style's arrow size); **multileaders** (`MULTILEADER`) their leader lines,
doglegs, arrowheads and text or block; **tables** (`ACAD_TABLE`) their
block when the file brought one, else their cells by the table style's
title, header and data cell styles. A DXF file's `MULTILEADER`,
`ACAD_TABLE`, `MLEADERSTYLE` and `TABLESTYLE` are read (no longer kept
raw); what MitCad does not draw, the annotative scaling's groups
among them, is kept with the entity as the file has it.

The command line (`drafting_command_line`) writes and edits them, each
command one undo step named after it:

| Command | Alias | Asks |
|---|---|---|
| Text | `DT` | start point (Justify, Style), height (not with a fixed one), rotation, then a `TEXT` per line until an empty line |
| Multiline Text | `T` | two corners (Height, Style), then paragraphs until an empty line |
| Leader | `LE` | points until Enter, then a text the leader points from |
| Multileader | `MLD` | the arrowhead's point, the landing's, the text |
| Table | `TB` | top left corner, columns, rows, each cell's text |
| Text Style | `ST` | a style's name (a new name adds one), then Font, Height, Width factor, Oblique angle, Current until Enter |
| Edit Text | `ED` | one text, multiline text, multileader or table (then a point in the cell), its new text |

A text typed for a multiline text, a multileader or a table cell keeps
its formatting codes; its line breaks become paragraphs (`\P`).

#### `drafting_add_text_style`

```json
{"cmd": "drafting_add_text_style", "drawing": "D1", "name": "Notes", "current": true}
```

- `name` left out: the next free `StyleN`; refused when empty, with one
  of `<>/\":;?*|,=` and a backquote, or another style's (without case).
  A new style is as `Standard` is.
- One undo step, `Add text style Notes to Drawing1`. Answer: `drawing`,
  `style` (its handle), `name`.

#### `drafting_edit_text_style`

```json
{"cmd": "drafting_edit_text_style", "drawing": "D1", "style": "Notes",
 "font": "DejaVu Sans", "height": 3.5, "width_factor": 0.8, "oblique": 0.26}
```

- `style` by name or handle; `name`, `font`, `big_font`, `height` (0 or
  more), `width_factor` (above 0, at most 100), `oblique` (radians, at
  most 85° either way), `backwards`, `upside_down`, `current`: those
  given, checked all first.
- One undo step, `Edit text style Notes of Drawing1`. Answer: `drawing`,
  `style`.

#### `drafting_text_styles`

```json
{"query": "drafting_text_styles", "drawing": "D1"}
```

- `styles` (`Standard` first, then by name): `handle`, `name`, `font`,
  `font_kind` (`sheet`, `true_type`, `shape`, `named`), `big_font`,
  `height`, `width_factor`, `oblique`, `backwards`, `upside_down`.
- `current`: the current style's name.

Code: `core/drafting/src/text/` (codes, fonts, layout, styles),
`core/drafting/src/render/annotation.rs`,
`core/drafting/src/dxf/read/annotation.rs`,
`core/drafting/src/command/draw_text.rs`, `annotate.rs`,
`text_tools.rs`, `core/model-api/src/drafting_text.rs`. Tests:
`core/drafting/src/text/tests.rs`, `core/drafting/src/render/annotation_tests.rs`,
`core/drafting/src/dxf/annotation_tests.rs`, the commands' `*_tests.rs`,
`core/model-tests/api/src/drafting_text_4744_tests.rs`.

### Hatches

A hatch is the DXF `HATCH` of `drafting_add` and `drafting_query`:
`pattern`, `solid`, `associative`, `style` (islands: 0 normal, 1 outer,
2 ignored), `pattern_type` (0 user-defined, 1 predefined, 2 custom),
`angle` (radians), `scale`, `double`, `loops` (each `flags`, a
`boundary` of the form `polyline` with `vertices` or `edges` with
`edges`, and its `sources`' handles),
`pattern_lines`, `seeds` and `gradient` (`name` `LINEAR`, `CYLINDER`,
`SPHERICAL`, `HEMISPHERICAL`, `CURVED` or their `INV…`, `angle`,
`shift`, `one_color`, `tint`, `colors`). A clockwise arc or elliptical
edge keeps its own angles (DXF writes them turned, 360° less each).

The command line's **Hatch** (`H`) and **Gradient** (`GD`):

- `Pick an internal point`: the loops around the point, found from the
  curves near it (a square around it that grows until the area fits,
  never the whole space): the smallest closed area holding it, and the
  areas closed inside it as islands (option **Islands**: normal, outer
  only, or ignored). A point outside every closed area is refused in
  words. Each point adds its loops to the hatch the run makes; a point
  already inside it is refused; Enter ends. **Select objects** takes the
  outside of the selected curves instead, those inside another as
  islands.
- **Pattern**: a pattern's name (the library's: `ANSI31` to `ANSI38`,
  `ISO02W100` to `ISO15W100`, `LINE`, `NET`, `NET3`, `DASH`, `DOTS`,
  `SQUARE`, `BRICK`, `CROSS`, from our own definition file in the `.pat`
  form, `core/drafting/src/hatch/patterns.pat`, in millimeters, and the
  user's own, [`drafting_hatch_patterns`](#drafting_hatch_patterns)),
  `SOLID`,
  `USER` (parallel lines: **Spacing**, then **Double** for crossed lines)
  or a gradient's name. **Scale** and **Angle**; **Associative** turns
  the link to the sources off or on. A changed setting starts a new
  hatch at the next pick.
- The hatch defaults to `ANSI31`, associative, normal islands, and is
  drawn behind the entities of its space; one undo step when the command
  ends.

An associative hatch follows its sources: each source names it among its
reactors, and an edit of the drawing (a stretch, a move, a grip dragged,
`drafting_modify`) finds its loops again from their sources in the same
undo step, looking only into the chunks the edit changed. A hatch moved,
turned, scaled or mirrored together with its boundary is mapped with it
once and keeps its association. A hatch whose source is erased, or
whose sources close no area any more, keeps its loops and is no longer
associative. `drafting_view` gives a gradient as `gradients` of a group:
`rings`, `kind` (the name in lower case), `angle`, `shift` and `colors`
(`#rrggbb`, or null for the pen's).

Code: `core/drafting/src/hatch/` (`pat.rs`, `library.rs`, `boundary.rs`,
`follow.rs`), `core/drafting/src/command/hatch_cmd.rs`,
`core/drafting/src/dxf/read/hatch.rs`. Tests:
`core/drafting/src/hatch/tests.rs` (pattern files, a picked point's
islands normal, outer and ignored, crossing curves, selected objects, a
hatch after a stretch and an erase, the commands, the DXF reader and the
2D DXF corpus's hatches, gradients drawn),
`core/model-tests/api/src/drafting_hatch_4746_tests.rs`.

### Blocks

A **block** is a named group of entities kept once, in the drawing's
tables, with a base point; a **block reference** (`INSERT`) shows it at
an insertion point, scaled (x and y), turned and in a rectangular array
of copies (columns and rows with their spacings, in the reference's own
directions). A block stays one definition however many references show
it, and a change of it shows in every reference: the renderer, the snaps
(`drafting_snap`, every kind on a block's entities as a reference shows
them, found through the block's own index) and Explode read it through
each reference.

- **Attributes**: an attribute definition (`ATTDEF`: tag, prompt,
  default value, invisible, constant) of a block asks for a value when
  the block is inserted; the reference keeps the value (`ATTRIB`,
  placed, scaled and turned by the reference). A constant one has its
  value in the block and shows it in every reference; an invisible one
  is kept and not drawn.
- **Nested blocks**: a block may hold references of other blocks (drawn
  up to eight deep), never of itself, directly or through others.
- **By block**: a block's entity whose color, line type, line weight,
  transparency or plot style is by block takes the reference's, and one
  on layer `0` the reference's layer; a reference on a locked layer draws
  its block's entities faded. The lines, arcs, circles, plain texts and
  point hatches a sheet draws itself are faded on a locked layer and
  during an edit in place too: their groups in the `drawing` query have
  `alpha`.
- **Edit in place**: a block opened for editing (`drafting_edit_block`)
  has its entities copied into the space where a reference shows them,
  or at the block's own coordinates; they are edited there with every
  drafting command and the command line, the reference opened through is
  hidden and every other entity of the space drawn faded; on a sheet,
  what its model space viewports show too (not in a plot, nor in another
  sheet's viewports). What was drawn
  in the space meanwhile belongs to the block too. Closing
  (`drafting_close_block`) saves them into the block, mapped back into
  its coordinates, or discards them; either way they leave the space.
  One block at a time; the state is saved with the drawing.
- After a block changed, the extents of its references and of the
  references of blocks holding it follow, in every space (the one step
  that looks at every reference, only when the block's bounds or its
  attribute definitions changed), and its references' attributes follow
  its definitions: a new one added with its default, a removed one
  dropped, the others' values kept.
- A block's entity is placed by a reference's scale and turn; under
  unequal x and y scales a circle, an arc, an ellipse, a text, a hatch's
  pattern or a polyline's bulges and widths cannot keep its shape, and
  Explode and the edit in place refuse such a reference.

The command line's commands: **Block** (`B`; name, base point, the
entities selected as every drafting command selects them (a click each,
or `W` and two corners) and Enter, then Convert, Keep or Delete), **Insert** (`I`; name, insertion point,
scale, rotation, then each attribute's value, Enter its default),
**Insert Array** (`minsert`; also columns, rows and their spacings),
**Attribute Definition** (`ATT`; the options Invisible and Constant,
tag, prompt, default value, start point, height), **Edit Attributes**
(`ATE`; a point on a reference, then each value, Enter keeps it),
**Explode** (`X`; the polylines and references selected, each polyline
into its lines and arcs, each reference as `drafting_explode` does), **Edit Block**
(`BE`; a point on a reference, or the option Name and a block's name)
and **Close Block** (`BC`; Save or Discard).

#### `drafting_define_block`

```json
{"cmd": "drafting_define_block", "drawing": "D1", "name": "Door",
 "base": [0, 0], "handles": ["2A", "2B"], "originals": "convert"}
```

- `drawing`; `sheet` (from 0): that sheet's paper space, left out the
  model space; `name`: unique in any case, at most 255 letters, none of
  `< > / \ " : ; ? * | , =` and the backquote, not starting with `*`;
  `base`: the point references are placed by; `handles`: the entities,
  taken in their draw order; `originals`: `convert` (the default: a
  reference of the new block at `base` where they were, with the
  attributes' defaults), `keep` (they stay, the block gets copies) or
  `delete`; `description`.
- Refused for entities on a locked layer unless they are kept.
- One undo step, `Define the block Door in Drawing1`. Answer: `drawing`,
  `block` (its handle), `reference` (`convert`'s; else null).

#### `drafting_insert_block`

```json
{"cmd": "drafting_insert_block", "drawing": "D1", "block": "Door",
 "at": [100, 0], "scale": 2, "rotation": 1.5707963267948966,
 "values": {"NUMBER": "D7"}}
```

- `block`: by name or handle; `at`; `scale`: one number or `[x, y]`,
  not 0, 1 by default; `rotation` (radians); `columns`, `rows` (from 1)
  and `column_spacing`, `row_spacing`; `values`: attribute values by tag
  in any case (an unknown tag is refused; those left out take their
  defaults); `layer` by name or handle (left out, the current one).
- On top of the space's draw order. One undo step. Answer: `drawing`,
  `handle`.
- `file`, `base` and `file_drawing` take the block from a `.dxf`, `.dwg`
  or `.mitcad` file: "2D drafting: a block from a list or a file" below.

#### `drafting_set_attributes`

```json
{"cmd": "drafting_set_attributes", "drawing": "D1", "handle": "2C",
 "values": {"NUMBER": "D8"}}
```

- The values of a block reference's attributes by tag; refused for a
  tag it does not have or a reference on a locked layer. One undo step.
  Answer: `drawing`, `handle`.

#### `drafting_explode`

```json
{"cmd": "drafting_explode", "drawing": "D1", "handles": ["2C"]}
```

- Block references become their blocks' entities, placed where they
  show them, every copy of an array (at most 10 000 copies), in the
  reference's place in the draw order with new handles, keeping the look: an entity on layer
  `0` goes onto the reference's layer, by-block properties become the
  reference's. The attributes' visible values and constant attribute
  definitions become texts; the other attribute definitions are left
  out. A nested reference stays a reference (explode it again).
- Refused for an entity that is no block reference, a reference on a
  locked layer, or one scaled unequally whose block has shapes it
  cannot keep. One undo step. Answer: `drawing`, `handles` (the new
  entities).

#### `drafting_edit_block`

```json
{"cmd": "drafting_edit_block", "drawing": "D1", "reference": "2C"}
```

- `reference`: a block reference of the space, its block opened where
  it shows it; or `block` (by name or handle), opened at the block's own
  coordinates. Refused while another block is being edited.
- One undo step, `Edit the block Door in place`. Answer: `drawing`,
  `editing` (`block`, `paper`, `reference`, `placement` as `[a, b, c, d,
  e, f]` (x' = a x + c y + e, y' = b x + d y + f), `working`: the
  copies' handles, `first_new`: entities from this handle on drawn since
  belong to the block).

#### `drafting_close_block`

```json
{"cmd": "drafting_close_block", "drawing": "D1", "save": true}
```

- `save` (the default) puts the working entities into the block, mapped
  back, and every reference follows; refused, with the edit still open,
  for a reference of the block itself among them (directly or through
  another block). `"save": false` discards them.
- One undo step. Answer: `drawing`, `block`, `saved`.

#### `drafting_blocks`

```json
{"query": "drafting_blocks", "drawing": "D1"}
```

- Each block (anonymous ones, such as dimensions' blocks, with
  `"anonymous": true`): `name`, `handle`, `base`, `description`,
  `entities` (how many), `attributes` (`tag`, `prompt`, `default`,
  `invisible`, `constant`), `values` (how many values its references
  carry), `blocks` (the names of the blocks it holds references of),
  `xref`, `insertable` (offered by Insert's chooser: neither anonymous
  nor an external reference's); `editing`: the block edited in place (`block`, `name`,
  `reference`, `working`), or null.

Code: `core/drafting/src/blocks.rs` (`blocks/place.rs`: an entity
placed by a reference), `core/drafting/src/command/block_cmds.rs`, the
renderer's references in `core/drafting/src/render.rs`, the snaps in
`core/drafting/src/snap/points.rs`, `core/model-api/src/drafting_blocks.rs`.
Tests: `core/drafting/src/blocks/tests.rs` (10 000 references of one
definition that all follow its change, attributes, explode with by-block
properties and arrays, mirrored placement, nested blocks and their
cycles, the edit in place through a scaled and turned reference saved
and read back, the renderer, the snaps, the command line),
`core/model-tests/api/src/drafting_blocks_4747_tests.rs`, and the UI
tests of `tools/ui-scripts/drafting-blocks.mitcad-ui`
(`tools/ui-drafting-blocks-test.sh`).

### Measure, inquiry and the clipboard

The drafting command line's measures and List report without changing
the drawing (no undo step); its CopyClip, CopyBase and PasteClip copy
entities with what they need of their drawing to a clip that any drawing
of any design pastes. Every value is shown in the drawing's units and
formats (`drafting_units`: decimal, engineering, architectural,
fractional or scientific lengths; degrees, gradians, radians, surveyor's
units or degrees, minutes and seconds), a sheet's paper space in its
millimeters.

- **Distance** (`DI`): two points; reports `distance` (the main value),
  `angle` (in the XY plane, from the drawing's angle base and direction),
  `delta_x` and `delta_y`.
- **Measure** (`MEA`): options Distance (the default), Radius, Angle and
  Area; it measures again until Enter or Esc. Radius: an arc, a circle or
  a polyline whose arcs are all of one radius gives `radius` and
  `diameter`. Angle: two lines (a line, a construction line, a ray or a
  straight polyline segment; their crossing is the vertex), an arc (its
  swept angle), a circle and a point on it with a second point, or Enter
  and three points (vertex, then the ends); `angle`. Area: corners until
  Enter (at least three), or Object: a circle, an ellipse, a polyline
  (closed by its chord when open), a spline or a hatch (its outer
  boundaries less its holes); `area` with `perimeter`, or `length` for an
  open polyline.
- **Area** (`AA`): Measure's Area alone.
- **List** (`LI`, `LS`): entities until Enter; for each a group titled by
  its kind and layer (`Line on layer Walls`, the handle beside it for
  agents): `layer`, `color`, `linetype`, `lineweight`, the Properties
  palette's geometry rows and, where it has them, `length`, `area`, the
  hatch's `pattern` or the reference's `block`.
- **CopyClip**: entities until Enter, copied with the lower left corner
  of their extents as the base point. **CopyBase**: a base point first.
  The clip holds the entities in draw order, the layers, line types,
  text, dimension, multiline, multileader and table styles, image
  definitions and blocks (nested ones too) they use, the space's unit and
  `left_out`: how many were not copied (regions, viewports, entities
  MitCad does not read).
- **PasteClip**: an insertion point, where the clip's base point goes.
  Every entity gets a new handle; their references to each other (a
  hatch's boundaries, a leader's annotation) and to the tables follow.
  A layer, style or block the drawing has by that name is the drawing's
  (its own wins); one it lacks is copied in; an anonymous block (a
  dimension's) is copied under a free `*D` name. Between spaces of
  different units the clip is scaled by their ratio (an inch clip in a
  millimeter drawing 25.4 times larger); a unitless space takes it as it
  is. Refused when the clipboard holds no clip; recorded as one undo step
  (`PasteClip in the model space of Drawing2`).

The command line's response carries, besides "The command line"'s
fields, `report` when a measure or List reports: `kind` (`distance`,
`radius`, `angle`, `area`, `list`), `rows` (each `key`, `name`, `shown`
in the drawing's formats, `value`: a number in the space's unit, an angle
in radians, an area in square units, or a point or a text, and `main` for
the main one) and for List `groups` (`title`, `handle`, `rows`); and
`clipboard`, the clip, when CopyClip or CopyBase ends. The clipboard is
the design's command line's: a copy in one drawing pastes in another of
the same design; another design's command line is given a clip with
`drafting_command_line`'s `clipboard`. A clip's `source` is `drafting`,
or `sketch` for a sketch's curves made into entities, which paste alike
("Sketch interop").

### The command line's clipboard

```json
{"cmd": "drafting_command_line", "drawing": "D1",
 "input": {"input": "text", "text": "pasteclip"},
 "clipboard": {"version": 1, "base": [0, 0],
               "entities": [{"type": "LINE", "start": [0, 0], "end": [10, 0]}]}}
```

- `clipboard`: a clip, given to the design's command line before the
  input (a clip `drafting_copy` or a copy in another design gave);
  refused in words when it is no clip or comes from a newer MitCad.

#### `drafting_copy`

```json
{"query": "drafting_copy", "drawing": "D1", "sheet": 0,
 "handles": ["2A", "2B"], "base": [0, 0]}
```

- `drawing`: by id or name; `sheet` (from 0) its paper space, left out
  the model space. `handles`: the entities to copy, each in that space.
  `base`: the base point; left out, the lower left corner of their
  extents.
- Answer: `drawing`, `clip` (as above) and `left_out`.

#### `drafting_paste`

```json
{"cmd": "drafting_paste", "drawing": "D2", "at": [100, 50],
 "clip": {"version": 1, "base": [0, 0],
          "entities": [{"type": "LINE", "start": [0, 0], "end": [10, 0]}]}}
```

- `drawing`, `sheet`: the space pasted into, as `drafting_copy`'s.
  `clip`: a clip. `at`: where its base point goes; left out, at the base
  point itself.
- One undo step (`Paste 2 entities into the model space of Drawing2`).
- Answer: `drawing` and `handles`, the pasted entities in draw order.

Code: `core/drafting/src/inquiry.rs` (the measures and List),
`core/drafting/src/clipboard.rs` (copy and paste),
`core/drafting/src/command/inquiry_cmds.rs`,
`core/drafting/src/command/clip_cmds.rs`,
`core/model-api/src/drafting_clip.rs`, `app/drawings/`
(`DrawingWorkspaceDraft.cpp`). Tests: their tests in `core/drafting/src/`
(`inquiry/tests.rs`, `clipboard/tests.rs`, `command/inquiry_cmds/tests.rs`,
`command/clip_cmds/tests.rs`),
`core/model-tests/api/src/drafting_measure_4750_tests.rs`, the UI test
`tools/ui-scripts/drafting-clipboard.mitcad-ui` on Linux, Windows and
macOS.

### Annotation scaling

Annotative text, multiline text, attribute definitions, dimensions,
leaders, multileaders, hatches and block references keep one
representation per annotation scale, so that each prints at the same
paper size in every viewport. An entity's `annotative` (left out when it
is not annotative) holds `scales`, its representations in order, the
first its default (the entity's own fields): `name`, `paper`, `drawing`
(paper units to drawing units: `1:50` is 1 to 50, its factor 50),
`offset` (where it was moved from the default's place, left out when
not), `block` (a dimension's block at that scale) and `context` (the
file's context data object, left out for one made here). Another
representation is the default one with its paper-sized parts (text
height, arrows, gaps, a block reference's scale, a hatch's pattern)
times its factor over the default's, moved by its `offset`.

- What a view shows: a model space viewport the representation of its
  own scale (the inverse of its scale: 0.02 shows 1:50), the model
  space's own view that of the current annotation scale
  (`$CANNOSCALE`), a paper space 1:1; an object without that scale its
  default. Picking and the spatial index take every representation.
- New objects: an object whose text style, dimension style, multileader
  style or block is annotative becomes annotative at the current scale
  when added (`drafting_add`, the command line's commands).
- A dimension that is not annotative is drawn at its style's `DIMSCALE`
  (0: the viewport's scale).
- The scale list: the drawing's own (a DXF file's `SCALE` objects, kept
  as raw objects) or, without one, the standard list of its measurement
  (metric: 1:1 … 1:100 and 2:1 … 100:1; imperial adds the architectural
  scales `1/16" = 1'-0"` … `3" = 1'-0"`). Editing the standard list makes
  it the drawing's own. A scale is found by name (case and spaces aside)
  or by ratio (`1:50`, `1/4" = 1'-0"`).
- A DXF file's annotative objects (`AcadAnnotative` extended data and
  the context data in their extension dictionary) are read with their
  representations; the context data objects stay raw objects. Writing
  them is the DXF writer's.

The drafting command line's **Annotation Scale** (`cannoscale`,
transparent), **Object Scale** (`objectscale`: Add or Delete scales of
the selection, until Enter), **Add Current Scale** (`aiobjectscaleadd`),
**Remove Current Scale** (`aiobjectscaleremove`), **Reset Annotation
Positions** (`annoreset`) and **Scale List** (`scalelistedit`: Add,
Delete, Reset) do the same as the commands below.

#### `drafting_annotation_scale`

```json
{"cmd": "drafting_annotation_scale", "drawing": "D1", "scale": "1:50"}
```

- Sets `$CANNOSCALE` to a scale of the list, by name or ratio; refused
  for one the list lacks. One undo step. Answer: `drawing`, `scales`,
  `current`, `own_list` (as `drafting_scales`).

#### `drafting_scale_list`

```json
{"cmd": "drafting_scale_list", "drawing": "D1", "add": ["1:25"], "remove": ["1:20"]}
```

- `reset`: the standard list of the drawing's measurement back first (a
  file's scale of the same name keeps its `SCALE` object; the others'
  go); `add`: scales typed `1:25` or `3/8" = 1'-0"`, refused for a name
  the list has; `remove`: scales by name, refused for the current scale
  and the last one. Objects keep their representations of a scale
  taken out. One undo step. Answer as `drafting_annotation_scale`.

#### `drafting_object_scales`

```json
{"cmd": "drafting_object_scales", "drawing": "D1", "handles": ["2A"],
 "add": ["1:5", "1:10"], "remove": ["1:20"]}
```

- `sheet` (from 0): that sheet's paper space, else the model space.
  In order: `annotative` true makes the entities annotative at the
  current scale (kinds that cannot be are passed over), false makes
  them not (their default representation stays); `add` adds scales of
  the list; `remove` takes scales (each keeps at least one; when its
  default goes, the next is the default and the entity's fields become
  it); `reset_positions` puts every representation back at the
  default's place. Refused when it asks for no change or names an
  entity not in the space. One undo step. Answer: `drawing`, `changed`,
  `skipped`, `entities` (`handle`, `annotative`, `scales` by name).

#### `drafting_scales`

```json
{"query": "drafting_scales", "drawing": "D1"}
```

- `scales` (the list: `name`, `paper`, `drawing`, `factor`), `current`
  (the current annotation scale, the same fields), `own_list` (the
  drawing has a list of its own).

Code: `core/drafting/src/annotation.rs` (the scales, the
representations and the `Annotate` trait each annotative kind
implements), `core/drafting/src/annotation/dxf.rs` (reading),
`core/drafting/src/command/annotation_cmds.rs`,
`core/model-api/src/drafting_annotation.rs`. Tests:
`core/drafting/src/annotation/tests.rs`,
`core/model-tests/api/src/drafting_annotation_4901_tests.rs` (viewports
at 1:50 and 1:5 showing a DXF file's text at the same paper size).

### User coordinate systems

A user coordinate system (UCS) is an origin and the angle of its x axis
in a space's coordinates; its y axis is a quarter turn on. Each place a
command runs in has its current one, the world's until set: the model
space, each sheet's paper space, and each model space viewport (its
command runs in the model space in the viewport's UCS). Typed
coordinates are read in the current UCS of the place (`x,y` and
`@dx,dy`, and the angle of `d<a` from its x axis); `*` before them gives
the world's (`*10,5`, `@*5,0`), `#` marks them absolute. Ortho, polar
tracking, tracking and the grid follow it (`drafting_snap`), and a typed
angle is counted from its x axis.

The command line's **UCS** (`ucs`) sets the current UCS of the place it
runs in; its values are read in the UCS current when it started:

- a point: the new origin; then a point on the new x axis (two points),
  or Enter (`Accept`) to keep the axes' direction (by origin);
- `Entity`: a point on an entity, the nearest one (the space's spatial
  index): a line gives its end nearer the point and its direction away
  from it, an arc its center and the direction of its nearer end, a
  circle its center and the direction of the point, an ellipse its
  center and major axis, a polyline its first vertex toward its second,
  a construction line or ray its point and direction, a text, multiline
  text, attribute definition or block reference its insertion point and
  rotation, a point its place with the axes kept; other kinds are
  refused in words;
- `View`: the origin kept, the axes the view's (the world's: views are
  not turned);
- `World` (Enter): the world's coordinates;
- `Previous`: the UCS before the last change of this place (ten are
  kept per place; refused when there is none);
- `Rotate`: the axes turned about the origin by an angle typed in the
  drawing's angle format;
- `Named`: `Restore` (offers the named UCSs as options), `Save` (the
  current UCS under a name; a UCS of that name, in any case, is
  replaced) or `Delete` (places set from it keep their UCS, unnamed).
  A name has none of `< > / \ " : ; ? * | , =` and backquote.

Each change is the command's undo step. **UCS Icon** (`ucs_icon`, alias
`UCSICON`, transparent) shows or hides the icon (`On`, `Off`) and puts it
at the UCS's origin when the origin is in view (`Origin`) or in the
view's lower left corner (`Corner`).

The named UCSs are DXF's `UCS` table (`tables.ucss` in the saved form:
`handle`, `name`, `ucs` with `origin` and `angle`, the record's other
groups as the file has them); the DXF reader takes a record whose axes
lie in the drawing's plane with y a quarter turn on from x, and keeps one
tilted out of it as the file has it. The model space's current UCS is
the header's `$UCSORG`, `$UCSXDIR`, `$UCSYDIR` and `$UCSNAME` (read from
a file, given back by `Header::to_dxf`); the current UCS of each place,
the earlier ones and the icon's setting are saved in the header's `ucs`
(left out while everything is the world's: an older drawing loads as it
was). A paper space's and a viewport's UCS are written with their layouts
and viewports.

- `drafting_command_line` takes `view` (with `sheet`): a model space
  viewport of the sheet, by its view's id; a command typed now runs in
  the model space through it, in its UCS.
- The `drafting_view` answer carries `ucs`: `origin`, `angle` (radians),
  `name`, `world` and `icon` (`shown`, `at_origin`) of the place it
  shows (with `view`, the viewport's).

Code: `core/drafting/src/ucs.rs`, `core/drafting/src/command/ucs_cmd.rs`,
`core/model-api/src/drafting_line.rs`. Tests: `core/drafting/src/ucs/tests.rs`
(each option, typed input in the UCS and the world's, ortho in a turned
UCS, a viewport's and a paper space's own UCS, DXF's table and header
variables, the saved form), `core/model-tests/api/src/drafting_ucs_4902_tests.rs`.

### Shape fonts and their substitution

A text style names its font and big font by file (`romans.shx`,
`gbcbig.shx`; no extension means `.shx`), and a shape file entry of the
style table (DXF `STYLE` with 70 bit 1, kept raw) the shape file a
complex line type takes its shapes from. MitCad reads compiled shape
fonts (`.shx`: text fonts, Unicode fonts, big fonts and extended big
fonts) and shape sources (`.shp`) with a reader of its own
(`mitcad_drafting::shx`, written from the format's published facts), and
ships no vendor font: its own **MitCad Lines** (MIT,
`core/drafting/fonts/mitcad-lines.shp`) stands in for a text font that
is not there. Outline fonts (`.ttf`, `.otf`) are the application's and
not handled here.

A font is looked for in the font folders, in order: a compiled `.shx` of
its name, else a `.shp` of its stem (compiled when read); names in any
case. A font that is not there is substituted, the first of:

1. the user's font map (`missing.shx;replacement.shx` lines, `#`
   comments), when its replacement is there (`map`);
2. the established alternatives of its family (`romans.shx` for
   `simplex.shx` and the other way round, `isocp.shx` and `isoct.shx`,
   `romand.shx` and `romanc.shx` for the triplex fonts, a big font of the
   same code page for a big font), the first one there (`table`);
3. a text font only: the established default font, `simplex.shx`, when
   it is there, else MitCad Lines (`default`).

A big font or a shape file with no stand-in is `missing`: the Asian
characters it would draw are not drawn (each counted) nor the line
types' shapes. Texts are measured as the fonts define them: a text's
height is the font's `above` units, each character advances where its
shape's pen ends, times the width factor; a fitted text's width factor
is the box's width over the measured one.

#### `drafting_font_setup`

```json
{"cmd": "drafting_font_setup", "folders": ["C:/fonts"],
 "map": "isocp.shx;romans.shx\n"}
```

- Gives the font library the folders to look for shape fonts in, in
  order, and the user's font map's text; fonts read before are read again
  when next asked for. The library is the application's, shared by every
  design: nothing in the design changes (no undo step). Both left out:
  no folder and no map.
- Answer: `folders`, `mapped` (the map's entries) and `problems` (each
  line of the map it could not read, in words).

#### `drafting_fonts`

```json
{"query": "drafting_fonts", "drawing": "D1"}
```

- Each shape font the drawing's text styles name (fonts and big fonts)
  and each shape file of its style table, once per file and role, in
  `fonts`: `font` (as the first style naming it gives it), `file_name`
  (its file name in lower case), `role` (`text`, `big` or `shapes`), `by`
  (`found`, `map`, `table`, `default` or `missing`), `used` (the file
  drawn with, `MitCad Lines` for MitCad's own; null when missing), `file`
  (the file read; null for MitCad's own), `kind` (`shapes`, `unicode` or
  `big`), `substituted` (anything but `found`), `unreadable` (why a file
  of its name in the folders could not be read, when one could not) and
  `styles` (the text styles naming it).
- `substitutions`: the entries substituted; `substituted` their count,
  `missing` how many of them are missing; `folders`, `default`
  (`simplex.shx`), `builtin` (`MitCad Lines`), `codepage` (`$DWGCODEPAGE`)
  and `encoding` (`shift_jis`, `gbk`, `big5` or `euc_kr` for an Asian
  code page, which a big font's codes are read in; null otherwise).

Texts in a text style whose font is a shape font (`.shx`, or a name
without an extension the library has a shape font of) are measured and
drawn with `FontLibrary::shared().style_fonts(font, big_font, encoding)`
(the encoding the drawing's `$DWGCODEPAGE`): the text layout takes each
character's advance from `measure_text` (`text::ShapeMetrics`, so
alignment, fit and aligned texts and wrapping use the shape font's
widths), and the renderer draws each run with `shx::outline_text` as
lines of its pen (a tile's `lines`, no `texts` entry), its width factor
from `fit_width_factor` so that it is as wide as laid out. A multiline
text's `\f` naming a shape font draws its run in that font. Setting up
the library (`drafting_font_setup`) changes the tiles' style key, so
open views draw again with the new fonts. Picking and extents still box
a text in the sheets' font. A complex line type's shape is drawn with
`ShapeFont::shape_outline`.

Code: `core/drafting/src/shx/` (`binary.rs` the compiled files,
`source.rs` the sources, `pen.rs` the shape description language,
`text.rs` the texts, `library.rs` the folders and substitution),
`core/model-api/src/drafting_fonts.rs`, `app/drawings/DraftFontReport.cpp`,
`app/drawings/DrawingWorkspaceFonts.cpp`. Tests:
`core/drafting/src/shx/tests.rs` (a text font, a Unicode font, a big
font and an extended big font each compiled, written as a compiled file
and read back, texts measured with each; every pen code; oblique,
backward, upside down, fitted; damaged files refused; the substitution
steps; MitCad Lines' characters),
`core/model-tests/api/src/drafting_fonts_4903_tests.rs` and the UI test
`tools/ui-scripts/drafting-fonts.mitcad-ui` on Linux, Windows and macOS.

### Complex line types

A line type's shapes and texts (DXF `LTYPE` groups 74, 75, 340, 46, 50,
44, 45 and 9 after a pattern entry's 49) are read into its `elements`,
saved with it (a line type saved without them has none) and drawn by
the renderer. Each element: `dash` (the index in `pattern` of the entry
it is drawn at the start of), `mark` (`{"kind": "shape", "code": 65}`
or `{"kind": "text", "text": "GAS"}`), `style` (DXF 340: the shape
file's `STYLE` entry, kept raw, or the text style), `font` (that
entry's file), `scale` (DXF 46: a shape's size, a text's height, times
the text style's own height when it has one; 1 when left out),
`rotation` (radians), `absolute` (DXF 74 bit 1: the rotation is from the
X axis, not from the line) and `offset` (DXF 44 and 45, along and across
the line). Lengths and sizes are in the drawing's unit and grow with the
dash scale as the pattern does.

A shape is drawn with `ShapeFont::shape_outline` from the shape file
found by `FontLibrary::resolve` (role `shapes`; a shape file that is
not found draws nothing); a text with `shx::outline_text` in its text
style's fonts (`style_fonts`; a style with no shape font in MitCad
Lines), with the style's width factor, slant and mirroring. Both are
stroked with the entity's pen, at the start of their entry along the
line, moved by `offset` and turned by `rotation` from the line's
direction (or from the X axis).

Code: `core/drafting/src/tables.rs` (`LinetypeElement`,
`LinetypeMark`), `core/drafting/src/dxf/read.rs`,
`core/drafting/src/render/complex_linetype.rs`. Tests:
`core/drafting/src/dxf/linetype_tests.rs` (read, saved and loaded,
drawn along a line, a shape file not found),
`core/drafting/src/render/complex_linetype.rs` (placement along and
across the line).

### The user's hatch pattern file

The user's own hatch patterns come from a definition file in the `.pat`
form (`drafting-patterns.pat` in the application's settings folder,
beside the alias file; app/COMMANDS.md "2D drafting: the user's hatch
pattern file"). Its patterns are found before MitCad's own of the same
name, by **Hatch**'s **Pattern** and by `drafting_add`'s hatches; a hatch
with one of them is a custom pattern (`pattern_type` 2) in a DXF file.

#### `drafting_hatch_patterns`

```json
{"cmd": "drafting_hatch_patterns", "text": "*BRICKS, my bricks\n0, 0,0, 0,6\n90, 0,0, 6,6, 6,-6\n"}
```

- `text`: the file's text. A pattern starts with a line `*NAME,
  description`; each of its lines is `angle, x, y, dx, dy` and then its
  dashes (a positive length drawn, a negative one a gap, 0 a dot), in
  millimeters and degrees; `;` starts a comment. On a drawing in another
  unit the lengths are scaled to it, as MitCad's own patterns are.
- The file replaces the one read before (an empty text drops the user's
  patterns). The patterns are the application's, for every design;
  nothing in the design changes (no undo step).
- A line that cannot be read is left out and said in `problems`, in
  words: `Line 3 of the pattern file is no “angle, x, y, dx, dy” line.`,
  a line before the first pattern's name, a pattern without a name or
  without lines, lines no distance apart. The rest of the file is read.
- Answer: `problems`, `user` (the names of the file's patterns) and
  `patterns` (every pattern name there is now: `SOLID`, `_USER`, MitCad's
  own, then the user's that are not MitCad's).

Code: `core/drafting/src/hatch/library.rs` (`set_user_patterns`),
`core/drafting/src/hatch/pat.rs`, `core/model-api/src/drafting_line.rs`,
`app/drawings/DrawingWorkspaceDraft.cpp` (the file read with the alias
file). Tests: `core/drafting/src/hatch/tests.rs` (the user's file read),
`core/model-tests/api/src/drafting_hatch_patterns_4746_tests.rs`.

### Dimensions and dimension styles

A dimension is the DXF `DIMENSION` of `drafting_add` and
`drafting_query`: `kind` (`linear`, `aligned`, `angular`,
`angular3_point`, `diameter`, `radius`, `ordinate`), its points as DXF
has them (`definition` 10, `text_at` 11, `p13` to `p16`), `rotation`
(a linear one's direction, radians), `text` (its own text: `<>` for the
value, a single space for none, `\P` a line break, `%%c` `%%d` `%%p`),
`style` (a `DIMSTYLE` by handle), `block` (the `*D` block a file drew it
with), `measurement`, `ordinate_x`, `text_moved`, `extra` (DXF groups
MitCad does not use, kept for a save) and `links` (below). An arc length
dimension is `ARC_DIMENSION`: the same fields with the arc's ends `p13`
and `p14`, its center `p15`, its dimension arc through `definition`, and
`start_angle`, `end_angle`, `partial`, `has_leader`, `p17`.

- **Drawn:** a dimension keeps the block its file drew it with until it
  is edited (a point moved, an override set, its entities followed); one
  without a block (made by a command or edited) is drawn by the sheets'
  dimension drawing (`core/model-drawing/src/annotate_drafting.rs`), so
  that the drafting and the sheets dimension by one standard: texts along
  their lines (ISO), or horizontal when the style's DIMTIH and DIMTOH are
  both on (as the sheets' ASME). It is laid out at `mm_per_unit /
  DIMSCALE` paper millimeters per drawing unit (an annotative one at its
  annotation scale): a dimension of a millimeter drawing at DIMSCALE 1 is
  drawn line for line as a sheet's dimension of a 1:1 view, at DIMSCALE
  50 as one of a 1:50 view. Its letters are DIMTXT, its extension
  lines' gap DIMEXO, its arrows DIMASZ, the gap around its text DIMGAP
  and how far its extension lines run past the dimension line DIMEXE
  (drawing units, as plotted). A linear or aligned dimension's oblique
  angle (DXF 52) slants its extension lines, its line, arrows and text
  moved along them. A moved text (`text_moved`) of any kind, angular and
  ordinate ones too, is drawn where it was put.
- **Value:** measured from its points (`measurement` is the file's
  until it is edited), written by its style and its overrides: DIMDEC,
  DIMADEC, DIMZIN (4 leading, 8 trailing zeros), DIMDSEP, DIMLFAC,
  DIMRND, DIMPOST, DIMLUNIT (2 decimal; 1 scientific, 3 engineering, 4
  architectural and 5 fractional in the drawing's unit, as
  `drafting_units` writes them), DIMAUNIT (decimal degrees, degrees,
  minutes and seconds, gradians or radians), tolerances (DIMTOL with DIMTP and DIMTM, ± when equal) and
  limits (DIMLIM); `Ø` before a diameter, `R` before a radius, `⌒`
  before an arc length; an ordinate without its sign.
- **Overrides:** a dimension's own variables are its `ACAD` extended
  data's `DSTYLE` block (`1000 DSTYLE`, `1002 {`, pairs of `1070` (the
  variable's DXF group) and its value, `1002 }`), read from a file and
  written by Dimension Override.
- **Associative:** a point given on an entity's end, middle, center, a
  polyline's vertex, a point's or a reference's insertion point (snapped,
  or typed as its coordinates), and a radius's or a diameter's points on
  their circle, tie the dimension to it: `links`, each `point` (the DXF
  group), `entity` (handle) and `at` (`start`, `end`, `middle`,
  `center`, `insertion`, `{"vertex": i}`, `{"on_curve": angle}`, and a
  polyline's segment `i`'s `{"segment_middle": i}`,
  `{"segment_center": i}` and `{"segment_on_curve": [i, angle]}`); the
  entity names the dimension among its reactors. An edit of the drawing
  (a move, a stretch, a grip dragged, `drafting_modify`) makes the
  dimension follow its entities in the same undo step: its tied points go
  where their places are, its line, arc and moved text along with them
  (an ordinate's leader only along what it measures). A tie whose entity
  is erased is let go. A dimension moved with its entities is moved once;
  one moved without them is no longer tied to them. A copy of a
  dimension (Copy, paste, a block made of it) with what it measures is
  tied to the copies of its entities; one copied alone is tied to
  nothing.
- **Grips** (`drafting_selection`): its extension lines' origins (`end`),
  a radius's center (`center`), its line, arc or ordinate leader's end
  (`definition`) and its text (`text`). A dragged text stays where it is
  put; a dragged line takes a text at its own place along; a dragged
  point is no longer tied.

The command line's dimension commands, each in the current dimension
style, one undo step when it ends:

- **Linear** (`dim_linear`, `DLI`) and **Aligned** (`dim_aligned`,
  `DAL`): `First extension line origin or pick an object` (Enter:
  `Object to dimension`, a line's or an arc's ends; a `pick` of an
  object at that step takes it at once, below), `Second
  extension line origin`, `Dimension line location`. Linear measures horizontally placed above or below its
  points, vertically beside them, else along their larger spread; options
  **Horizontal**, **Vertical**, **Rotated** (`Angle of the dimension
  line`) and **Text** (`Dimension text`, `<>` for the value).
- **Angular** (`dim_angular`, `DAN`): `Arc, circle or line`: two lines
  (`Second line`; parallel ones are refused), an arc (its ends about its
  center), or a circle and `Second angle endpoint`; Enter: `Angle
  vertex`, `First angle endpoint`, `Second angle endpoint`. Then
  `Dimension arc line location`: the angle of the sector it lies in.
- **Radius** (`dim_radius`, `DRA`) and **Diameter** (`dim_diameter`,
  `DDI`): `Arc, circle or polyline's arc segment` (a polyline's arc
  segment, below), then `Dimension line location`
  (where its text goes).
- **Ordinate** (`dim_ordinate`, `DOR`): `Feature location`, then `Leader
  endpoint`: x when the leader runs further up or down than across, else
  y, or **Xdatum** and **Ydatum**; measured from the current UCS's
  origin.
- **Baseline** (`dim_baseline`, `DBA`) and **Continue** (`dim_continue`,
  `DCO`): `Base dimension` (linear, aligned or ordinate), then each next
  point (`Second extension line origin`, `Feature location`) until
  Enter. Baseline starts each at the base's first point, its line DIMDLI
  (times its scale) further out; Continue at the last one's second point
  on its line.
- **Arc Length** (`dim_arc`, `DAR`): `Arc or polyline's arc segment`,
  then `Arc length dimension location`.
- **Dimension Style** (`dim_style`, `D` or `DST`): `Dimension style to
  make current` by its name (the current one by default), or **Save**:
  `Name of the new dimension style`, a copy of the current one made
  current, or **Variable**: a variable of the current style ("A
  dimension style's own variables").
- **Dimension Override** (`dim_override`, `DOV`): `Dimension variable to
  override` by its DXF name (`DIMTXT`, `DIMDEC`, `DIMSCALE`, …), `Its
  value`, then `Select dimensions`; **Clear** takes every override off
  the dimensions selected.

Reading a DXF file: `DIMENSION` of every kind and `ARC_DIMENSION` are
read with their blocks, styles and overrides; a dimension without the
points its kind needs is a defect; the implicit layer `Defpoints` does
not plot.

Code: `core/drafting/src/dimension.rs` and `dimension/` (`style.rs`,
`value.rs`, `layout.rs`, `make.rs`, `follow.rs`),
`core/drafting/src/command/dim_cmds.rs`,
`core/drafting/src/dxf/read/dimension.rs`,
`core/drafting/src/render/dimension.rs`,
`core/model-drawing/src/annotate_drafting.rs`. Tests:
`core/drafting/src/dimension/tests.rs` (each kind's value, overrides,
grips, following a move and a stretch, Baseline and Continue, the
layout's scale), `core/drafting/src/command/dim_cmds_tests.rs` (each
command, a dimension following its line moved and stretched and its
circle moved), `core/drafting/src/dxf/dimension_tests.rs` (every kind
read, the 2D DXF corpus's dimensions), `core/model-drawing/src/annotate_drafting_tests.rs`
(a dimension at 1:1 drawn as a sheet's, at DIMSCALE 50 fifty times the
size, every kind), `core/model-tests/api/src/drafting_dimensions_4745_tests.rs`.

### DXF read and write of the spaces

A drawing is written back as a DXF file with what was read from one;
the reader now reads the paper spaces too (this replaces what "Reading a DXF file into a drawing" and "A file's
own data and the further kinds" above say of paper space).

**Reading** (`mitcad_drafting::dxf::read`):

- Each layout's paper space is read into a paper space of the drawing,
  in paper millimeters (a file's paper space lengths are in its unit: an
  inch file's are made millimeters), keyed by its block's name
  (`*Paper_Space`, `*Paper_Space0`, …); an entity marked paper space
  (DXF 67) in the ENTITIES section is the active layout's. `layouts`
  gives each with its `LAYOUT`'s name and tab order.
- `$PUCSNAME`, `$PUCSORG`, `$PUCSXDIR` and `$PUCSYDIR` are the active
  layout's UCS; a layer's description is read from its
  `AcAecLayerStandard` extended data; `WIPEOUT` is read (its boundary in
  the drawing's coordinates).

**`drafting_import_dxf`** makes each layout a sheet, in tab order, named
as the layout, its paper space the layout's; each plain `VIEWPORT` of it
(seen from above, not the layout's own, not turned or turned by quarter
turns) becomes a model
space viewport (a base view with the subject `model_space`: the window
the viewport shows, about its view center from its view target, DXF 12
and 17 together, its scale, its frozen layers, the view's `rotation` its
turn; its own UCS kept). A
file without a layout gets one sheet, `Sheet1`, as before. The answer
adds `sheets`, their names. `fit_model` (false): a sheet with no model
space viewport and an empty paper space gets one in its middle showing
the whole model space, fitted to 85 % of the sheet (what mitcad-cli
plots of a file drawn only in its model space).

#### `drafting_export_dxf`

```json
{"cmd": "drafting_export_dxf", "drawing": "D1", "path": "/tmp/plan.dxf"}
{"cmd": "drafting_export_dxf", "drawing": "D1", "path": "/tmp/mark.dxf", "block": "Mark"}
```

- Writes the drawing's 2D drafting as an ASCII DXF file: its model
  space, and each sheet as a layout named as the sheet, with its paper
  space (written in the drawing's unit) and its model space viewports
  as `VIEWPORT`s over the layout's plain ones, a turned view's turned (DXF
  51; a 3D one, or one the file has turned by another angle than quarter
  turns, stays as the file had it). The file's version is the drawing's `$ACADVER`,
  `AC1027` for a drawing without one, or the `version` chosen (see
  "The DXF version written"); R2007 (`AC1021`)
  and newer are UTF-8, older ones Windows-1252 with `\U+XXXX`.
- `block`: one of the drawing's blocks by name, written as a drawing of
  its own (write block): its entities in the model space, moved so that
  its base point is the origin, with only the table entries and blocks
  they use. `handles` (with `sheet` and `base`) and
  `space` write objects of a space or the model space alone the same
  way: see "Write Block".
- What a drawing read from a file keeps is written back as it was:
  handles and `$HANDSEED` (new handles after it), the header's
  variables, every table entry with its other applications' data,
  reactors and extension dictionaries, the file's classes, the raw
  objects by handle (a dictionary with the entries MitCad added or
  removed, a renamed layout's name), `UNKNOWN` entities with their
  followers. What DXF needs and the drawing lacks is made: `*ACTIVE`,
  `ByBlock`, `ByLayer`, `Continuous`, layer `0`, `Standard`, the
  applications of the extended data written, the block records, blocks
  and `LAYOUT` objects of the model space and new layouts, the root and
  named dictionaries.
- Annotative objects: each scale's `SCALE` object (the
  scale list's and those the objects use), the entity's `AcadAnnotative`
  extended data, and a context data object per representation: the
  file's kept with its default flag and place set, one made for a scale
  added in MitCad (with the extension dictionary, `AcDbContextDataManager`
  and `ACDB_ANNOTATIONSCALES` it needs), one of a scale taken away left
  out.
- Complex line types with their shapes and texts after
  their dashes; named UCSs and a viewport's own UCS;
  leaders, multileaders and tables with the file's other
  groups (`extra`), their values set where MitCad changed them, written
  anew when their parts no longer match the file's; a hatch's clockwise
  arcs and ellipses with their angles turned back as DXF keeps them;
  the multileader and table styles.
- Answer: `path`, `bytes`, `version`, `layouts` (0 for a block),
  `constraints_not_written` and `notes` (the drawing's
  constraints its records cannot carry, and the file's own constraint
  objects, written back as read; 0 and none for a block; "Drafting
  constraints", Saved).
- Refused in words: a drawing whose drafting files are missing, a block
  the drawing has not.
- Dimensions are written through
  `mitcad_drafting::dxf::dimension_groups` (the `AcDbDimension` part
  with its `*D` block and the kind's subclass) and `dstyle_xdata` (the
  dimension style's overrides as the `ACAD` application's `DSTYLE`). A
  dimension without a block (made or edited in MitCad) gets an anonymous
  `*D` block of its drawn picture (lines, arrows as `SOLID`s, its text as
  `MTEXT`, on layer 0 by block), as readers that do not lay dimensions
  out show them; an annotative one a block for each scale's
  representation, named by its context data object.

Code: `core/drafting/src/dxf/write.rs` and `write/`,
`core/drafting/src/dxf/viewports.rs`, `core/drafting/src/dxf/read.rs`,
`read/layouts.rs`, `core/model-api/src/drafting_dxf.rs`. Tests:
`core/drafting/src/dxf/write_tests.rs` (with the 2D DXF corpus of
`MITCAD_DXF2D_CORPUS`: each file read, written and read again with the
same entities), `core/model-tests/api/src/drafting_dxf_write_4748_tests.rs`.

### Plotting

A sheet with 2D drafting plots its model space viewports and its paper
space through the drafting view's renderer: each viewport at its scale
(dashes by `$LTSCALE`, `$PSLTSCALE` and each entity's line type scale,
points by `$PDMODE` and `$PDSIZE`, annotative objects at the viewport's
annotation scale), without the layers it freezes and the layers that do
not plot, clipped to its window. Export Drawing's PDF and SVG
(`export_drawing`) draw that plot over the sheet's own items; DXF and DWG
are written as before. Line weights are plotted at their width on
paper; locked layers are not faded.

A sheet's plot settings are kept with the drawing, by the sheet's paper
space:

- `style_table`: a plot style table by file name: a color-dependent
  table (`.ctb`: a style per color index, an object of a true color by
  its nearest index) or a named one (`.stb`: an object by its own plot
  style, else its layer's, else `Normal`). A style gives a color (or the
  object's), gray, screening, a line weight (or the object's) and a line
  type: the object's own, or one of the fixed ones (0 to 30, ISO 128's
  dashes and dots in multiples of the line's width on paper, at least a
  quarter millimeter).
  MitCad has `monochrome.ctb` (every color black) and `grayscale.ctb`;
  a drawing's own tables are loaded from files
  (`drafting_plot_style_table`) and found first. A table not there plots
  as without one, with a warning: in `export_drawing`'s `warnings` and
  also in its `plot_warnings` (left out when there are none), the
  warnings of the sheets' plot settings alone, which the application's
  Print and Plot say in the status bar.
- `plot_styles` (true): plot with the table; `lineweights` (true): the
  objects' line weights, else every line the thinnest;
  `scale_lineweights`: scaled with a fitted plot.
- `paper` (the sheet's own size when left out): the PDF's page;
  `quarter_turns` (0 to 3, counterclockwise) turns the sheet on it;
  `fit` scales it to the paper, else 1:1, centered.
- A DXF or `.dwg` file's page setups (`PLOTSETTINGS` objects and the layouts'
  plot settings, kept as raw objects) are listed and taken by name. Its
  `$PSTYLEMODE` (0 named, else color-dependent) and the plot style
  names of the `ACAD_PLOTSTYLENAME` dictionary are read with the file.

#### `drafting_page_setup`

```json
{"cmd": "drafting_page_setup", "drawing": "D1", "sheet": 0, "style_table": "monochrome.ctb",
 "paper": "A4", "orientation": "portrait", "fit": true, "quarter_turns": 1}
```

- In order: `reset` puts the defaults back (no table, line weights
  plotted, the sheet's size at 1:1); `from` takes a page setup of the
  drawing's file by name (case aside); then the fields given:
  `style_table` (empty for none; refused for a table the drawing lacks:
  load it first), `plot_styles`, `lineweights`, `scale_lineweights`,
  `paper` (a named size or `{"width", "height"}` in millimeters, as
  `add_drawing`'s `size`; `orientation`, landscape by default, for a
  named one), `fit`, `quarter_turns`. One undo step.
- A table whose kind does not fit the drawing's plot style mode is a
  warning in words.
- Answer: `drawing`, `sheet`, `settings` (`style_table`, `plot_styles`,
  `lineweights`, `scale_lineweights`, `paper` with `name`, `width` and
  `height` or null, `fit`, `quarter_turns`, `page_setup`: the page setup
  it was taken from), `warnings`.

#### `drafting_plot_style_table`

```json
{"cmd": "drafting_plot_style_table", "drawing": "D1", "path": "/plot styles/pens.ctb"}
```

- `path`: a `.ctb` or `.stb` file, compressed as written by other
  programs or as plain text, loaded into the drawing (a table of its
  file name is replaced); refused in words for a file that cannot be
  read as one. `remove`: a table of the drawing's own taken out, by file
  name. One undo step. Answer: `drawing`, `loaded` (`name`, `kind`:
  `color` or `named`, `description`, `styles`, `builtin`), `removed`,
  `tables` (as `drafting_plot_setup`).

#### `drafting_plot_setup`

```json
{"query": "drafting_plot_setup", "drawing": "D1", "sheet": 0}
```

- `sheet` (from 0): that sheet, else every sheet. Answer: `drawing`,
  `sheets` (each `sheet`, `settings` as `drafting_page_setup` answers
  them, `page`: the paper's `width` and `height` and the `scale` the
  sheet is plotted at), `page_setups` (the file's: `name`, `source`:
  `named` or `layout`, `device`, `paper`, `margins`, `style_table`,
  `plot_styles`, `lineweights`, `scale_lineweights`, `fit`,
  `quarter_turns`), `tables` (the drawing's own, then MitCad's), and
  `color_dependent` (the drawing's plot style mode).

Code: `core/drafting/src/plot.rs` (the pens), `core/drafting/src/plot/`
(`table.rs` reading tables, `setup.rs` page setups),
`core/drafting/src/render.rs` (`render_plot`),
`core/model-drawing/src/plot.rs` (a sheet's plot and its paper),
`core/model-drawing/src/pdf.rs` and `svg.rs` (`write_plotted`),
`core/model-api/src/drafting_plot.rs`. Tests:
`core/drafting/src/plot/tests.rs`, `core/model-drawing/src/plot_tests.rs`
(two viewports at different scales with a frozen layer compared as
pictures, dashes with `$PSLTSCALE` on and off, points, annotative text,
dimension and hatch at one paper size in 1:50 and 1:5 viewports, plot
styles and paper), `core/model-tests/api/src/drafting_plot_4749_tests.rs`.

### Drafting by agents and mitcad-cli

Agents draw and read 2D drafting through MCP's `model_command` and
`model_query` with the commands and queries above; the `drafting-2d`
guide (`model_reference {"guide": "drafting-2d"}`) says how:

- **Drawing** goes through `drafting_command_line`, one input a call, as
  a person types it (the command, its points as text or `point` inputs,
  `enter`); its answer's `prompt` says what the running command asks
  next, `message` why an input was refused, `ended` when it ended. Each
  command that changes the drawing is one undo step. `drafting_add`,
  `drafting_modify` and `drafting_erase` write entities directly, in the
  form `drafting_query` gives them.
- **Reading back** is `drafting_query` by a window, with `types` and
  `layer` to narrow it and `offset` and `limit` for pages; MCP gives at
  most 500 entities a call unless `limit` is given (`mcp_defaults` in
  `core/mcp/src/lib.rs`), and the answer's `total` says how many match.
  `drafting_pick` finds the entity at a point, `drafting_properties` the
  shared properties of a selection.
- A DXF file becomes a design's drawing when the user opens it, or with
  `mitcad-cli convert` (below); `drafting_import_dxf` itself reads a file
  and is not permitted to agents.

`mitcad-cli convert <file.dxf> <out.mitcad> [--name <drawing>]
[--format v2|v3|auto] [--json]` reads a DXF file's 2D content as the one
drawing of a new design, as opening the file in MitCad does
(`drafting_import_dxf`), and writes the design. It prints the drawing's
name and unit and the entities read and not read by type; warnings and
each defect go to standard error; `--json` prints the import's answer
instead. The design is then drawn on and read with `mitcad-cli run
<script.json> --open <out.mitcad>`, whose `"query"` expectations check
`drafting_query` answers. Another output than `.mitcad` is refused as a
wrong argument.

**Dimensions** are drawn on the command line (`dim_linear`,
`dim_aligned`, `dim_angular`, `dim_radius`, `dim_diameter`,
`dim_ordinate`, `dim_baseline`, `dim_continue`, `dim_arc`; styles with
`dim_style` and `dim_override`), their points typed or given on
entities so that they follow them, or written with `drafting_add` as
`DIMENSION`; `drafting_query` reads them back with their `measurement`
and `links` ("Dimensions and dimension styles" above).

`mitcad-cli convert <file.mitcad> <out.dxf> [--drawing <drawing>]
[--block <name>] [--version <r2000…r2018>] [--json]` writes a design's
drawing (D1 unless `--drawing` names one) as a DXF file
(`drafting_export_dxf`): its model space and each sheet as a layout;
`--block` writes one of its blocks as a drawing of its own; `--version`
the DXF version written, each note on standard error. It
prints the version, the layouts and the size written; `--json` the
command's answer.

`mitcad-cli plot <file.mitcad|file.dxf> <out.pdf|out.svg> [--drawing
<drawing>] [--sheet N] [--style-table <name|file>] [--paper <size>]
[--portrait] [--fit] [--no-lineweights] [--json]` plots a drawing's
sheets as Export Drawing does ("Plotting" above): `--sheet` one of them
(from 1); `--style-table` (a `.ctb` or `.stb` file is loaded first,
`drafting_plot_style_table`), `--paper` (landscape unless `--portrait`),
`--fit` and `--no-lineweights` set the plot settings
(`drafting_page_setup`) of the sheets plotted for this plot only: the
design is not saved. A `.dxf` file is read as a new design's drawing
with `fit_model`, so that a file drawn only in its model space plots it.
`mitcad-cli convert <file.dxf> <out.pdf|out.svg> [--name <drawing>]
[--json]` is the same plot with the sheets' own settings; `--json`
prints `{"import": …, "plot": …}`.

Code: `core/model-api/src/drafting.rs` (`DraftingWindowQuery`: the
filters and pages), `core/mcp/src/lib.rs` (`mcp_defaults`,
`DRAFTING_QUERY_LIMIT`), `core/mcp/guide/mitcad-modeling/references/drafting-2d.md`,
`tools/cli/drafting.cpp` (convert, plot). Tests:
`core/model-tests/api/src/drafting_agents_4751_tests.rs`,
`core/mcp/src/tests.rs` (the page MCP gives), `core/mcp/src/guide_tests.rs`
(the guide's examples), `tools/cli/ctests/drafting-agents-4751.cmake`
(`cli.mcp_drafting`, `cli.drafting_convert`, `cli.drafting_plot`: `tools/cli/drafting-plot-test.cmake`).

### A DXF layout's paper size

A sheet opened from a DXF layout has the layout's paper size, and a
sheet's size is written as its layout's paper (before, every layout's
sheet had the default size, and a new layout's paper was 0 by 0 with
limits of 420 by 297).

**`drafting_import_dxf`**: each layout's sheet takes the layout's paper
(`mitcad_drafting::dxf::layout_paper`, also in `layouts[].paper`):

- its paper size, DXF 44 and 45, in millimeters whatever the paper's
  units (72; a layout plotted in inches whose size is under 60 each way
  is read in inches, as some writers give it), turned by its rotation
  (73: a quarter turn either way swaps the sides);
- where it gives no paper size, its limits (10/20 to 11/21, in the
  drawing's unit);
- the size is a standard one (A4 to A0, ANSI A to E) where its sides are
  within half a millimeter of one's, landscape or portrait as it lies;
  else a size of its own (10 to 10 000 mm each way); the default sheet
  where the layout gives neither or a size no sheet has.

The layout's margins (40 to 43) and the rest of its plot settings stay
with its page setup (`drafting_plot_setup`'s `page_setups`); the sheet's
plot settings are not set from them.

**`drafting_export_dxf`**: a new layout's paper is its sheet's size,
lying as the sheet does (44, 45, rotation 0), named for a standard size
(`ISO_A2_(594.00_x_420.00_MM)`, `ANSI_B_(17.00_x_11.00_Inches)`) and
plotted in inches (72 0) for an ANSI size; its limits and extents are
the sheet in the drawing's unit. A layout read from the file is written
back with its own plot settings unless its sheet's size was changed in
MitCad (the sheet's size differs from the one its layout gives); then
only its paper size (as the paper lies before its rotation), the
paper's name and its limits (from their lower left) are set, and its
device, margins, units, scale and rotation stay.

Code: `core/drafting/src/dxf/read/layouts.rs` (`layout_paper`,
`layout_object`), `core/drafting/src/dxf/write/objects.rs`
(`layout_groups`, `set_layout_paper`), `core/model-api/src/drafting_dxf.rs`
(`sheet_size_of`, `paper_out`). Tests:
`core/drafting/src/dxf/layout_paper_tests.rs` (A1, A3 landscape and
portrait, a turned A4, limits only, nothing; an inch file's papers in
millimeters and in inches; new layouts in a millimeter and an inch
drawing; a file's layouts written back unchanged, and one changed),
`core/model-tests/api/src/drafting_layout_paper_5032_tests.rs` (the
sheets' sizes of a millimeter and an inch file; a new A2 sheet written
and read back as A2; a file's layouts written back unchanged, and with
its A1 sheet made A2) and `tools/ui-drafting-layout-paper-test.sh`
(`tools/ui-scripts/drafting-layout-paper.mitcad-ui`).

### Gradients plotted

A gradient hatch (a hatch's `gradient`) is plotted as the
drafting view paints it: its colors laid out over the box of its area
along its `angle`, its `shift` moving the middle towards a side, by its
kind (`LINEAR` from the first color to the last; `CYLINDER` the last in
the middle, the first at both sides; `CURVED` linear, bent towards the
last; `SPHERICAL` the last at the middle, the first at half the box's
extent along the angle around it; `HEMISPHERICAL` so from the side the
angle starts at; `INV…` each with its colors swapped). Export Drawing's
PDF (`export_drawing`) draws it as a triangle mesh shading clipped to its
area and the viewport's window; its SVG as a `linearGradient` or
`radialGradient` in the sheet's coordinates (`plot-gradient-<n>`)
filling its path. Each of its colors takes the plot style table's style
as a solid fill of that color would (by the color's index, or by the
hatch's plot style name): with `monochrome.ctb` the gradient is a black
solid fill.

Code: `core/model-drawing/src/plot_gradient.rs` (`Paint`: the layout,
its colors and its mesh), `pdf.rs`, `svg.rs`,
`core/drafting/src/render.rs` (`gradient_fill` with a plot's pens).
Tests: `core/model-drawing/src/plot_gradient_tests.rs` (every kind
against the drafting view's painting; a linear and a spherical gradient
plotted to PDF and SVG, read back as pictures and compared with it
through a viewport's window; monochrome black),
`core/drafting/src/plot/tests.rs` (a gradient's colors through the
monochrome and grayscale tables),
`core/model-tests/api/src/drafting_gradient_plot_5034_tests.rs`.

### A dimension style's own variables

A dimension style's variables are set by their DXF names, as Dimension
Override sets them on single dimensions ("Dimensions and dimension
styles" above): `DIMPOST`, `DIMSCALE`, `DIMASZ`, `DIMEXO`, `DIMDLI`,
`DIMEXE`, `DIMRND`, `DIMTP`, `DIMTM`, `DIMTOL`, `DIMLIM`, `DIMTIH`,
`DIMTOH`, `DIMSE1`, `DIMSE2`, `DIMZIN`, `DIMAZIN`, `DIMTXT`, `DIMLFAC`,
`DIMGAP`, `DIMADEC`, `DIMDEC`, `DIMTDEC`, `DIMAUNIT`, `DIMLUNIT`,
`DIMDSEP`, `DIMTZIN` (lengths in the drawing's unit; a switch 0 or 1;
DIMDSEP one character). DIMTXT must be above 0, DIMSCALE 0 or more,
DIMLFAC not 0; a value refused is said in words and nothing changes.

- **Kept:** a variable the style has a field for (DIMTXT, DIMASZ, DIMDEC,
  …) in that field; the others (DIMTOL, DIMTP, DIMTM, DIMLIM, DIMTDEC,
  DIMTZIN, …) in the style's `extra` by their DXF groups, where a file's
  are read to and written from: the style goes to DXF with its new
  values and is read back with them. The saved form is unchanged.
- **Drawn again:** the style's dimensions are drawn with the new value:
  one without a block (made or edited in MitCad) as it stands, one that
  still has its file's block and no override of the variable loses that
  block and is drawn by the sheets' dimension drawing from then on (in
  the model space, the paper spaces and the named blocks). A dimension
  with an override of the variable keeps its own value and its look.
- **Tolerances and limits:** DIMTOL 1 writes the deviations after the
  value: `±` with one deviation when DIMTP and DIMTM are equal (`40
  ±0.10`), else stacked, DIMTP over DIMTM, each with its sign (a negative
  DIMTM lies above the value too: `+0.10`); DIMLIM 1 writes the upper
  limit (value plus DIMTP) over the lower one (value minus DIMTM) instead
  of the value, by DIMDEC. DIMTDEC gives the deviations' decimals (DIMDEC
  when the style has none of its own), DIMTZIN their zeros as DIMZIN
  does the value's. The sheets' layout draws a stack at 0.7 of the
  value's height, the upper part above the lower, after the value.
- **On the command line:** Dimension Style (`dim_style`, `D`) has the
  option **Variable** (id `variable`) at `Dimension style to make
  current`, after **Save**: `Dimension variable to set` takes a
  dimension variable's DXF name (any case; a name that is no variable is
  refused, the step kept), then `Its value` (the current style's value
  as the default) sets it in the current style; one undo step. A
  variable's DXF name typed at `Dimension style to make current` goes on
  to `Its value` as Variable does (a style of that name is made current
  instead).

#### `drafting_edit_dim_style`

```json
{"cmd": "drafting_edit_dim_style", "drawing": "D1", "style": "Standard",
 "set": {"DIMTXT": 3.5, "DIMTOL": 1, "DIMTP": 0.1, "DIMTM": 0.05}}
```

- `style` by name (without case) or handle; left out, the current one.
  `set`: at least one variable by its DXF name (any case) with its value,
  a number, or a text (DIMPOST's, DIMDSEP's character; a number typed as
  a text is read as one); all checked before anything changes.
- One undo step, `Edit dimension style Standard of Drawing1`. Answer:
  `drawing`, `style` (its handle), `name`, `variables` (as
  `drafting_dim_styles` gives them), `redrawn` (how many dimensions lost
  their file's block).

#### `drafting_dim_styles`

```json
{"query": "drafting_dim_styles", "drawing": "D1"}
```

- `styles` (`Standard` first, then by name): `handle`, `name`,
  `variables`: every variable above by its DXF name with the value the
  style's dimensions are drawn with (its default where the style has
  none of its own): a number, DIMPOST's text, DIMDSEP's character.
- `current`: the current style's name. A drawing without drafting shows
  a new one's `Standard`.

Code: `core/drafting/src/dimension/style_edit.rs`,
`core/drafting/src/dimension/style.rs` (`VARIABLES`),
`core/drafting/src/command/dim_cmds.rs` (Dimension Style),
`core/model-api/src/drafting_dim_styles.rs`,
`core/mcp/src/schemas/drafting_dim_styles.rs`. Tests:
`core/drafting/src/dimension/style_edit_tests.rs` (a style's variable
redrawing its dimensions but one with an override, a file's block
dropped, refusals, the tolerance and limit texts, the style through
DXF), `core/model-drawing/src/annotate_drafting_tests.rs` (a toleranced
linear dimension laid out with its stacked parts),
`core/model-tests/api/src/drafting_dim_style_5031_tests.rs`.

### Text boxes, context data and the grid

A text, multiline text, attribute definition and multileader text are
picked, windowed and indexed by the box they are drawn in: the layout in
their text style's font (a shape font as `drafting_fonts` resolves it,
MitCad's own outline font otherwise), with a multiline text's width
factor and slant from its style, the slanted letters' outline when they
lean. What a box takes from the style is kept with the entity
(`text_face` in an entity's JSON: `font`, `big_font`, `width_factor`,
`oblique` in radians; left out when the box is the default font's) and
follows `drafting_edit_text_style`. A design saved before it has none
until its texts are placed again.

An annotative object's context data (the file's object per scale, read
and written by DXF) follows its entity: Move, Copy, Rotate, Scale,
Mirror, Stretch, Align, the arrays, the grips, a block's entities placed
out of it and a paste map its points, directions, angles and sizes,
written so by `drafting_export_dxf`. A copy (Copy, an array, an exploded
block, a paste) gets copies of the objects with new handles, so that each
entity has its own. An entity's representation keeps the map since its
object was read (`moved`, the six numbers of a similarity) until the file
is read again.

`drafting_layers`' `linetypes` give each line type's `elements` beside
its `pattern` (none for a simple one), in dash order:

- `kind`: `shape` (with `shape`, its number in the shape file) or `text`
  (with `text`);
- `dash`: the pattern entry it is drawn at (from 0);
- `style`: the text style it is drawn in (a text's), else its shape file;
  `font`: the font file;
- `scale`, `rotation` (radians), `absolute` (true: the rotation is the
  drawing's, not along the line), `offset` (`[x, y]` along and across the
  line).

```json
{"query": "drafting_layers", "drawing": "D1"}
```

The Model tab's grid (`edit_drawing` `snap_grid`, `grid`) is drawn in the
current UCS, its dots on the UCS's grid as snapping finds them; the app
log says `Drafting grid: every <step> at <angle> degrees` when it
changes.

Code: `core/drafting/src/outline.rs` (`text_box`, `mtext_box`,
`drawn_box`), `core/drafting/src/text/style.rs` (`Tables::text_face`,
`Drafting::text_style_changed`), `core/drafting/src/annotation/context.rs`
(`map_context`, `context_object`, `Drafting::copy_context_data`),
`core/drafting/src/transform.rs` (`transform_common`, `moved_then`),
`core/drafting/src/dxf/write/annotative.rs`,
`core/model-api/src/drafting_layers.rs` (`linetype_elements_json`),
`app/drawings/DraftingCanvas.cpp` (`paintGrid`). Tests:
`core/drafting/src/text/face_tests.rs`,
`core/drafting/src/annotation/context_tests.rs`,
`core/model-tests/api/src/drafting_linetype_elements_5015_tests.rs` (a pattern
of the user's own `.pat` file).

### An erased entity's objects in DXF

`drafting_export_dxf` leaves out the objects of an entity that is no
longer in the drawing: an erased entity's extension dictionary and
everything under it (an annotative object's context data manager, its
list of scales and its context data objects), and the context data
objects a copy or a paste got when that copy is
erased. Every object written has its owner in the file; objects owned by
a layout, the named object dictionary, a table's entry or an entity
still in the drawing are written as before. An erase takes nothing out
of the drawing: undone, the entity is written with its objects again.

```json
{"cmd": "drafting_export_dxf", "drawing": "D1", "path": "/tmp/plan.dxf"}
```

Tests: `core/drafting/src/dxf/orphan_tests.rs` (an annotative text read
from a file and erased, an erased copy of it, a copy whose original is
erased, a line's extension dictionary with its record, an undone erase),
`core/model-tests/api/src/drafting_orphans_5065_tests.rs` (erased on the
command line, exported, undone and exported again).

### The DXF writer's files in a strict reader

`drafting_export_dxf` writes what a strict DXF reader (one that discards
a drawing at its first unexpected group) needs; each was found by
opening the writer's files in such a reader, in `AC1027` and `AC1015`:

- Every layer names a plot style (DXF 390): its own where the file gave
  one, else the default of the root's `ACAD_PLOTSTYLENAME` dictionary.
  Without that dictionary the writer makes it, an
  `ACDBDICTIONARYWDFLT` whose one entry and default, `Normal`, is an
  `ACDBPLACEHOLDER`, with the two classes. A block written as a drawing
  of its own names the new file's default.
- From R2004 (`AC1018`) on, each class written has its instance count
  (DXF 91).
- The annotation scale and the model space's line type scaling are not
  header variables (`$CANNOSCALE`, `$MSLTSCALE`) but the variable
  dictionary's (`ACAD_VARIABLEDICTIONARY`) `DICTIONARYVAR`s `CANNOSCALE`
  and `MSLTSCALE`: the file's objects with the values now, else made.
  The reader takes them from there when the header lacks them; a
  header's own variable wins.
- A hatch with a derived loop (DXF 92 bit 4, as the hatch command
  makes them) has its pixel size (DXF 47, one drawing unit) before its
  seed points; any other hatch has none, which a strict reader refuses
  there.
- Context data made for an annotative object: a text's without its
  height and width factor; a multiline text's in three dimensions with
  its place twice (11, 12), its extents (42, 43) and no columns (71); a
  hatch's with the subclass `AcDbHatchObjectContextData` and its
  pattern lines (78, then 53, 43 to 46, 79 and 49 for each).
- A block written as a drawing of its own (`block`) is not also one of
  the new drawing's blocks: its entities, with their handles, are the
  model space's.
- `mitcad-cli run` scripts lay dimensions out as `command` does, so a
  script's export writes each dimension's `*D` block too.

Code: `core/drafting/src/dxf/write.rs`, `write/objects.rs`
(`plan_plot_styles`, `plan_variables`), `write/tables.rs`,
`write/hatch.rs`, `write/annotative.rs`, `core/drafting/src/dxf/read.rs`
(`dictionary_var`), `core/model-api/src/script.rs`. Tests:
`core/drafting/src/dxf/strict_tests.rs`,
`core/drafting/src/dxf/write_tests.rs`.

### A script's dimension blocks tested

`run_script_steps` installs the dimension layout once per process,
so a Rust test among others that send commands passes with
or without it. `cli.drafting_dimension_blocks` runs a script in a
`mitcad-cli run` of its own: a linear and a radius dimension typed on the
command line, the drawing written with `drafting_export_dxf` before any
expectation (an expectation's query installs the layout too); the file's
two `DIMENSION`s each name (DXF 2) a `*D` block of their own that its
`BLOCKS` section defines with something drawn in it.

Tests: `tools/cli/ctests/drafting-dimension-blocks-5086.cmake`,
`tools/cli/tests/drafting_dimension_blocks.json`,
`tools/cli/drafting-dimension-blocks-test.cmake`.

### Made context data at its own scale

`drafting_export_dxf` writes a context data object it makes for an
annotative object's representation (one added in MitCad) from the
object as that representation draws it: a hatch's pattern lines (DXF 43
to 46 and 49), a multiline text's sizes (40 to 43) and a block
reference's scale factors (41, 42) at the representation's scale, so a
1:20 representation's are twice its 1:10 default's; its place is the
representation's, its groups as a strict reader takes them.
The default representation's object is the object's own values; a
file's kept context data objects are written as they were, mapped only
by what their object was moved by. A text's, a
dimension's, a leader's and a multileader's made context data carries
no size.

Code: `core/drafting/src/dxf/write/annotative.rs`. Test:
`core/drafting/src/dxf/strict_tests.rs`
(`made_context_data_is_written_at_its_representation_s_scale`).

### A DXF layout with an empty paper space

A DXF layout is a sheet also when nothing is drawn on its paper space
(before, such a layout was no sheet, and a file whose layouts were all
empty opened with one sheet, `Sheet1`, written back as a layout beside
the file's).

**`drafting_import_dxf`**: every paper space a `LAYOUT` names (through
its block record) becomes a sheet, in tab order, with the layout's name
and paper size, also when it is empty; its paper space is
the drawing's, empty. A paper space block that no `LAYOUT` names and
that holds nothing is no sheet, as before. With `fit_model`, each such
empty sheet gets a model space viewport showing the whole model space.

**`drafting_export_dxf`**: a drawing opened from such a file is written
with the file's layouts only, each with its own block record and its
`LAYOUT`'s tab order (DXF 71) as the file had it. A sheet added in MitCad
is written as a new layout whose tab order comes after the highest of
the file's layouts, wherever the sheet is in the drawing's order
(below: in its place among the sheets).

Code: `core/drafting/src/dxf/read/layouts.rs` (`layouts`, `layout_tab`),
`core/drafting/src/dxf/read.rs` (`finish`), `core/drafting/src/dxf/write.rs`
(`plan_layouts`). Tests: `core/drafting/src/dxf/empty_layout_tests.rs`
(with `MITCAD_DXF2D_CORPUS`, each corpus file's layouts Layout1 and
Layout2), `core/model-tests/api/src/drafting_empty_layouts_5084_tests.rs`,
the ctest `cli.drafting_convert` (the corpus file's two sheets).

### A file's layouts written as the sheets

**`drafting_export_dxf`** writes the layouts of the drawing's sheets and
no other, in the sheets' order (before, every layout of the file it was
read from was written as the file had it, so a deleted sheet came back
and moved sheets went back, read again):

- A layout of the file whose sheet was deleted (`delete_drawing_sheet`)
  is in no part of the written file: its `LAYOUT` object and its entry
  in the `ACAD_LAYOUT` dictionary, its block record, its block
  (`BLOCK`, `ENDBLK` and entities), and the objects they own (the
  layout's extension dictionary and what is under it). A paper space
  block that no `LAYOUT` names and that the drawing does not have (an
  empty one) is no layout and is written as before.
- The file keeps the `*Paper_Space` it needs: when the deleted sheet's
  layout was the file's `*Paper_Space`, the first sheet's layout takes
  that block name (its block record and block renamed, its entities
  written in the ENTITIES section as the active layout's are); an empty
  `Layout1` is made only when the drawing has no sheet of the file's and
  no new one.
- The layouts' tab orders (DXF 71) are the sheets' places, 1, 2, …: a
  file's layout gets its new number (`move_drawing_sheet`), a new
  sheet's layout its place among them; the model space's stays 0.
  Nothing else of a kept layout changes (its plot settings, viewports,
  UCS, handles): only the 71 where the number differs.

In the drafting crate this is `WriteOptions::complete`, which the model
API sets; a write without it (a block written alone, the crate's tests)
writes the file's other layouts and paper spaces as before.

Code: `core/drafting/src/dxf/write/gone_layouts.rs`,
`core/drafting/src/dxf/write.rs` (`plan_layouts`, `blocks_section`),
`core/drafting/src/dxf/write/objects.rs` (`set_layout_tab`),
`core/drafting/src/dxf/write/tables.rs`,
`core/model-api/src/drafting_dxf.rs` (`write_options`). Tests:
`core/drafting/src/dxf/sheet_layout_tests.rs` (each case in `AC1027` and
`AC1015`),
`core/model-tests/api/src/drafting_sheet_layouts_5105_tests.rs`.

### A DWG file opened as a drawing

A `.dwg` drawing of R13 to R2018 (`AC1012` to `AC1032`) opens as a
drawing the way a DXF file does ("A DXF file opened as a drawing"): its
model space in the drawing's model space, each layout a sheet with its
paper space, paper size and model space viewports, its blocks with their
attributes, its layers, line types, text and dimension styles, groups,
multiline styles and image definitions, multileader and table styles.
File › Open of a `.dwg` reads both its 3D content (`import_dwg`) and
its 2D content (this command with `only_with_2d`, in the import process):
a drawing with only 2D content opens as a design with that drawing, one
with 3D and 2D content as the 3D import with the drawing beside it, one
with only 3D content as before (no drawing); one Open, the import's notes
among its warnings.

How: `mitcad-dwg` decodes every object of the file into the groups DXF
gives it (`core/dwg/src/to_dxf/`: lines, arcs, circles, points, ellipses,
splines, solids and traces, construction lines and rays, light and 2D
polylines with bulges and widths, block references with attributes,
texts, multiline texts, leaders, tolerances, dimensions of every kind
and arc length dimensions, multileaders with their leaders and text or
block, tables (their cells' texts and blocks in each version's layout),
hatches with their loops, patterns, seeds and gradients, viewports,
multilines, images and wipeouts; the tables, dictionaries, layouts and
plot settings, annotation scales, extended records, multileader styles
and table styles), and the drafting
crate's DXF reader reads those groups (`core/drafting/src/dwg.rs`).
Texts of files before R2007 are read in code page 1252, the file's own
code page given as `$DWGCODEPAGE`. DWG numbers no viewport: the first
of each layout (by handle) is its paper's own (DXF 69 1), the others
follow; an anonymous block stored by its bare prefix (`*D`, `*U`, …)
gets the next free number of it. The objects go in a DXF file's order
(the dictionaries first, each followed by its entries), so the drawing
written back as DXF opens in other programs.

What the 2D read leaves or draws otherwise, counted in the answer:

- 3D entities (solids, bodies, regions, surfaces, meshes, 3D faces,
  polyface and mesh polylines) are the 3D import's (`import_dwg`);
- an entity lifted off the plane (a 3D polyline, an elevation) is drawn
  flat;
- an entity of a class the reader does not decode is kept as stored, as
  DXF's `ACAD_PROXY_ENTITY` with its proxy graphics, which are drawn
  (lines, polylines, polygons, circles and arcs, under their model
  transforms; texts and meshes of them are not) and found as plain
  geometry, read only (a move or an edit leaves it in its place); one
  without proxy graphics is drawn by nothing and named in `notes`. A
  table with overrides of its whole style (before R2010) is kept so, the
  reason in `warnings`; so is a multileader, table or arc length
  dimension, or a style, whose data has fields past the layout read. An object the reader does not decode is
  kept as stored (multileader and table styles, and an object whose data
  does not read, as `ACAD_PROXY_OBJECT`). Each keeps
  its bytes in an application
  group `{MITCAD_DWG` (70 its type, 90 its handle stream's size in bits
  from R2010, 310 its bytes from its type on), for the DWG writer;
- a layout viewport that looks at the model space from another side
  than above becomes a base view of the design's bodies seen that way
  (its direction and twist), at the viewport's place and scale.

#### `drafting_export_dwg`

```json
{"cmd": "drafting_export_dwg", "drawing": "D1", "path": "/tmp/plan.dwg"}
```

- Writes the drawing's model space and each sheet as a layout with its
  viewports as a `.dwg` file, as `drafting_export_dxf` writes them as DXF
  (`dwg::write_file`). `version`: `r2000`, `r2004`, `r2007`, `r2010`,
  `r2013` or `r2018`; left out, the drawing's own (R2000 for one that is not
  written). `active_view` as `drafting_export_dxf`'s.
- Answer: `path`, `bytes`, `version` (`R2018`), `layouts`,
  `constraints_not_written`, `left_out` (by type), `notes`, `warnings`. The
  drawing does not change. It writes a file: file IO, which MCP refuses.

#### `drafting_import_dwg`

```json
{"cmd": "drafting_import_dwg", "path": "C:/plans/plan.dwg"}
```

- Reads the `.dwg` file (`dwg::read_file`) into a new drawing of the
  design, as `drafting_import_dxf`; `name` and `fit_model` as there. One
  undo step, `Add plan`. Refused, with nothing added, for a file that is
  no drawing of a version it reads.
- `only_with_2d` (default false): no drawing is added for a file with no
  2D content (no entity in its plane, decoded or drawn by its proxy
  graphics; block references, which may hold only solids, viewports,
  polylines' vertices and lines rising off the plane are none by
  themselves; one at an elevation is); the answer is then `drawing` null with `version`,
  `three_d`, `notes` and `warnings`.
- Answer: `drawing`, `name`, `version` (`R2000`, …), `units`,
  `entities`, `read`, `not_read`, `refused` as `drafting_import_dxf`'s;
  `defects` (`handle`, `type`, `reason` each); `proxies` (entities shown
  only by their stored graphics), `kept` (objects and entities kept as
  stored, by type), `flattened`, `three_d` (by type), `failed` (objects
  of the file that could not be read), `not_drawn` (entities kept as
  stored without proxy graphics, by type), `views_3d` (base views made from
  layout viewports), `notes` (what is drawn otherwise, in words, for the
  person who opened the file), `warnings`, `handle_clashes`, `sheets`.

Code: `core/dwg/src/to_dxf/` (`convert`), `core/dwg/src/sample2d.rs`
(the 2D test drawing of every version), `core/drafting/src/dwg.rs`,
`core/drafting/src/dxf/read.rs` (`read_pairs`),
`core/drafting/src/proxy.rs` (proxy graphics),
`core/dwg/src/to_dxf/mleader.rs`, `core/dwg/src/to_dxf/table.rs`,
`core/model-api/src/drafting_dwg.rs`, `app/files/F3dImport.cpp` (the
import process). Tests: `core/dwg/src/to_dxf/tests.rs`
(the test drawing's groups in every version: its dimension style table,
arc length dimension, multileader and its style, table and its style),
`core/drafting/src/proxy.rs` (proxy graphics),
`core/drafting/src/dwg/tests.rs` (read in every version; with
`MITCAD_DWG2D_CORPUS`, the 2D DWG corpus `mitcad_testfiles/dwg-2d/` and
the sample drawings, a file not read or with defects listed in its
folder's `known.txt`),
`core/model-tests/api/src/drafting_dwg_4752_tests.rs` (also a layout
viewport looking at the model in 3D as a base view).

### Drafting constraints

A drawing's 2D drafting may have constraints on picked entities, optional
as in a sketch. They are their own objects (a store of their own beside
the entities), each in the space of the entities it holds; only the
entities a constraint holds go to the solver (`core/solver`, as the
sketch uses it), group by group: a group is the entities joined by
constraints, and an edit solves only the groups of what it changed.

- **Geometric:** `coincident` (two points, or a point and a curve),
  `collinear`, `concentric`, `fix` (a point, or a whole entity),
  `parallel`, `perpendicular`, `horizontal` and `vertical` (a line, or
  two points), `tangent`, `symmetric` (two points or two curves, then the
  symmetry line), `equal` (lengths of lines, radii of circles and arcs).
- **Dimensional:** `aligned` (two points, or a line), `horizontal_distance`,
  `vertical_distance`, `angular` (two lines, or an arc's sweep), `radius`,
  `diameter`. Each has a name unique in the drawing (`d1`, `ang1`, `rad1`,
  `dia1`, the next free one when none is given) and an expression: a
  number (lengths in the drawing's unit, angles in degrees) or an
  expression of the design's parameters and the drawing's other
  dimensional constraints (`width/2`, `d1*2`); a drawing's own name comes
  before a parameter of that name. Its form is `dynamic` (shown at a
  fixed size on the screen, not plotted; a new one's default) or
  `annotational` (drawn with a dimension style, plotted).
- **Parts:** a constraint holds parts: an entity itself (`part` left
  out), `start`, `end`, `middle`, `center`, a polyline's `vertex N` and
  `segment N` (from 0; a bulged segment is an arc about its own center).
  Lines, circles, arcs, ellipses and elliptical arcs, points and
  lightweight polylines take constraints; splines and the rest are
  refused in words.
- **Refused:** a constraint that cannot hold with the group's others, or
  that they hold already (redundant), or that would shrink an entity to
  nothing; nothing changes.
- **Kept through edits:** after each command step (and each edit of the
  drawing through `set_drawing`: palette, grips, the JSON commands), the
  groups of the entities the step changed are solved again from before
  it with those entities dragged to where it put them, so entities joined
  to them follow and a fixed one stays; a group that cannot follow is
  left as the edit made it. A constraint on an erased entity, or on a
  part an entity lost (a polyline vertex taken away), goes, and
  the command line's message counts them (`2 constraints were removed
  with what they held.`).
- **Parameters:** a parameter's new value works the expressions using it
  out again and solves their groups in the same undo step; a renamed
  parameter is renamed in them. A parameter one reads is not deleted
  (`delete_parameter`: `parameter reach is used by a dimensional
  constraint of the drawing Drawing1`), a feature's stays as a user
  parameter when the feature goes, and a sketch's radius made a diameter
  leaves the drawing's size as it was; a name that one of the drawing's
  own constraints has is that constraint, not the design's parameter
  (`core/model-tests/drawing/src/drawing_parameter_users_6738_tests.rs`).
  A table of the design an expression looks a value up in
  (`INDEX(Sizes.Long; 1)`) drives it the same way: an edited cell is
  followed, a renamed table or column is renamed, and a table or column
  one reads is not deleted (`delete_table`, `set_table`).
- **Copies:** a component copied into another design with its drawings
  (`insert_component` with `link` false, `save_component_as_design`)
  brings the parameters and tables their dimensional constraints read. One
  whose name that design has for another takes a free name (`width_1`,
  `Sizes_1`), and the copied expressions use it. A copy within the design
  (`paste_new`, `make_unique`) reads the copied features' parameters. A
  constraint of the drawing that has a parameter's new name already takes
  the next free name of its kind.
- **Saved** with the drawing's drafting (form 4, chunked as the entities
  are; form 3 drawings still load). DXF and DWG: a `.dwg`
  drawing of R2010's constraint group in a space is read as MitCad's
  constraints when MitCad has a form for all it holds (lines, arcs,
  circles and polylines' segments, a segment's constraint on that segment
  and its ends on the segment's vertices; coincident, collinear, concentric, equal, fix, parallel,
  perpendicular, tangent, horizontal, vertical, horizontal and vertical
  distance, radius, diameter; dynamic dimensional ones, with the file's
  names and expressions, an expression MitCad does not read becoming its
  value); the group's own objects and dynamic dimensions leave the
  drawing (`1 constraint group of the file read as 16 constraints`).
  The other groups (a block's, a rigid set's, one on a polyline segment's
  middle or an arc segment's center, or on a segment the polyline has
  twice, a kind without a form, another version's, a DXF file's, whose
  layout is not known) are kept as they are with their dictionaries (from a `.dwg` as
  proxy objects of their class) and written back unchanged, until the
  drawing moves, resizes or erases a line, arc, circle or polyline
  segment they hold, or moves a block reference they hold or changes its
  block: then the export leaves them out with all their network owns and
  the dimensions of their dynamic constraints (which are never written as
  plain dimensions; the drawing keeps them for an undo).
  `drafting_import_dxf`'s and `drafting_import_dwg`'s `warnings` count
  them (`1 constraint group of the file kept as they are and written back
  unchanged: …`), `drafting_export_dxf`'s `notes` say they went back as
  read or were left out (`1 constraint group of the file left out: …`,
  `4 dimensions of the file left out with their constraint groups: …`).
  MitCad's own constraints are written in a form of its own that
  other programs ignore: a `MITCAD_CONSTRAINTS` dictionary of the named
  object dictionary with an `XRECORD` per constraint (its kind, the parts
  it holds by entity handle with those entities' geometry, a dimensional
  one's name, expression, value, form, label place and style;
  `core/drafting/README.md`). `drafting_import_dxf` (and
  `drafting_import_dwg`) reads them back; one holding an object another
  program erased or changed is left out and counted in `warnings` (`1
  constraint of the drawing left out: …`). `constraints_not_written`
  counts those the records cannot carry (one holding an object no longer
  in the drawing); a block written alone (`block`) takes none.

On the command line: **Geometric Constraint** (`geometric_constraint`,
`GCON`): `Constraint` (the kind), then `Select the object` / `Select the
first point` … (a pick for a point takes the entity's point nearest to
it, a pick for a curve the entity or the polyline segment there;
options Object for Coincident's second pick and Fix, Points for
Horizontal, Vertical and Symmetric). **Dimensional Constraint**
(`dimensional_constraint`, `DCON`): `Dimensional constraint` (Aligned,
Horizontal, Vertical, Angular, Radius, Diameter, Convert), the picks
(Object takes a line for a distance), then `Value or expression` (the
value as drawn by Enter); Convert takes associative dimensions and makes
each an annotational constraint of its value, style and text place.
**Delete Constraints** (`delete_constraints`, `DELCON`): the constraints
on the entities selected go. A constraint added says how its group
stands (`Fully constrained.`, `3 degrees of freedom.`).

#### `drafting_add_constraint`

```json
{"cmd": "drafting_add_constraint", "drawing": "D1", "kind": "aligned",
 "refs": [{"entity": "2A", "part": "start"}, {"entity": "2B", "part": "end"}],
 "expression": "width/2"}
```

- `sheet` (from 0): its paper space; else the model space. `expression`,
  `name`, `form`, `style` (an annotational one's dimension style, by
  name or handle), `text_at`: a dimensional one's.
- The `expression` follows the design's parameters, and the tables it
  looks values up in itself (`INDEX(Sizes.Value; 1)`): an edit of a cell
  or an import of the table's CSV gives the constraint its new value and
  solves its group again, in the edit's undo step.
- One undo step, `Add Aligned constraint to Drawing1`. Answer: `drawing`,
  `constraint` (`handle`, `kind`, `refs`, `dimensional` with `name`,
  `expression`, `value`: drawing unit or radians, `form`), `groups` (as
  `drafting_constraints`).

#### `drafting_edit_constraint`

```json
{"cmd": "drafting_edit_constraint", "drawing": "D1", "constraint": "d1",
 "expression": "40"}
```

- `constraint` by handle or name. `expression` (its group solved again;
  refused when the geometry cannot reach it), `name` (the expressions
  that use it follow), `form`, `style`, `text_at`: at least one.

#### `drafting_delete_constraints`

```json
{"cmd": "drafting_delete_constraints", "drawing": "D1", "entities": ["2A"]}
```

- `constraints` by handle or name, and every constraint on the
  `entities`; the entities stay. Answer: `removed` (how many).

#### `drafting_convert_dimensions`

```json
{"cmd": "drafting_convert_dimensions", "drawing": "D1", "dimensions": ["3C"]}
```

- Each associative dimension tied to what it measures
  (aligned, a horizontal or vertical linear, radius, diameter, a
  two-line angular) becomes an annotational dimensional constraint of
  its value, style and text place; the dimension goes. Answer:
  `constraints`.

#### `drafting_constraints`

```json
{"query": "drafting_constraints", "drawing": "D1", "entities": ["2A"]}
```

- The constraints of the space (`sheet`), or of the groups of the
  `entities` given, and `groups`: `entities`, `constraints`, `dof`,
  `fully_constrained` (entities), `redundant` and `conflicting`
  (constraints), `solved`.

Code: `core/drafting/src/constraint.rs` (store, groups, solving,
following edits and parameters), `core/drafting/src/constraint/build.rs`
(the solver adapter), `core/drafting/src/constraint/expression.rs`,
`core/drafting/src/command/constraint_cmds.rs`,
`core/model/src/document/drawings.rs` (`set_drawing`,
`follow_drafting_parameters`), `core/model-api/src/drafting_constraints.rs`,
`core/mcp/src/schemas/drafting_constraints.rs`. Tests:
`core/drafting/src/constraint/tests.rs`,
`core/drafting/src/command/constraint_cmds_tests.rs`,
`core/model-tests/api/src/drafting_constraints_4753_tests.rs`,
`core/model-tests/drawing/src/copied_constraints_6726_tests.rs`,
`core/model-tests/api/src/drafting_table_constraints_6715_tests.rs`, the UI test
`tools/ui-scripts/drafting-constraints.mitcad-ui`.

### Constraints drawn and plotted

What a view draws of a space's constraints, and how a drawing shows them:

- **`drafting_view`** answers, for a space with constraints (the model
  space, a sheet's paper space; not a model space viewport), `constraints`:
  `symbols` (each geometric constraint once beside each object or point
  it holds: `constraint`, `kind`, `entity`, `at`, the point it is drawn by,
  a curve's middle for a whole curve, `state` `conflicting` or
  `redundant`), `dynamic` (each dynamic dimensional constraint:
  `constraint`, `kind`, `name`, `expression`, `text` `name=expression`, a
  plain angle with `°`, `shape`: `linear` `a`, `b`, `angle`; `angular`
  `center`, `start`, `sweep`, `reach`; `round` `center`, `radius`,
  `diameter`; `text_at` when moved), `fully_constrained` (the fully
  constrained entities' outlines as flat polylines at the view's pixel),
  `groups`, `unmet` and `fully` (counts), `symbols_shown` and
  `dynamic_shown`. Only the groups with an object in the window are
  looked into, found through a spatial index of the constrained entities
  (never by walking every entity), each solved on its own copy once and
  kept until it changes ("Constraint marks kept between views" below).
- **Status as in the sketch:** a group that does not hold on its geometry
  as drawn (it does not solve, or a solve from it moves something: an
  edit or a parameter change it could not follow) has every constraint
  `conflicting` and counts in `unmet`; the command line adds `The
  constrained objects joined to what changed cannot follow the edit:
  their constraints are marked as conflicting.` (or `N groups of
  constrained objects …`) to the step that left them so.
- **Annotational** dimensional constraints are drawn as dimensions of
  their dimension style (the current one when they have none), measuring
  their objects as they are, the label `name=value` in the style's format
  (`name=expression` for an expression), at their `text_at` or three
  text heights off what they measure, on layer 0, in a tile of their own
  after the chunks' tiles (token `constraints-<n>`, sent again only when
  they change: "Constraint marks kept between views" below):
  a view draws them and a plot (a sheet's PDF and SVG export) plots
  them. Dynamic constraints and symbols are no tile: never plotted.
- **Show and hide** (the drawing's own setting, saved in its header as
  `constraint_display`, `symbols` and `dynamic`, both shown by default):
  **Constraint Bar** (`constraint_bar`, `CBAR`: `Constraint symbols`,
  Show all or Hide all) and **Dynamic Constraint Display**
  (`dynamic_constraint_display`, `DCDISPLAY`: `Dynamic constraints`,
  Show or Hide), both transparent.

Code: `core/drafting/src/constraint/marks.rs` (the marks, the
annotational constraints' dimensions), `core/drafting/src/render/constraints.rs`
(their tile), `core/drafting/src/constraint.rs` (`keep_counted`,
`unsolved_message`), `core/drafting/src/command/constraint_cmds.rs`
(the two commands), `core/model-api/src/drafting_view.rs`. Tests:
`core/drafting/src/constraint/marks_tests.rs`,
`core/model-drawing/src/annotate_drafting_tests.rs` (drawn and plotted),
the UI test
`tools/ui-scripts/drafting-constraints.mitcad-ui`.

### Constraint marks kept between views

A `drafting_view` answer no longer solves the visible constraint groups
again, nor walks the space's constraints:

- **Each group's standing is kept** (its fully constrained entities, its
  conflicting and redundant constraints, whether it holds on its geometry
  as drawn), worked out the first time a view looks into the group and
  again only when the group, or an entity it holds, changes. The check is
  by the stores' content and chunk tokens: an unchanged drawing is not
  looked at again; after an edit the chunks it changed name the kept
  entities and constraints to compare, so only the edited groups (and
  those they now join) are found and solved again. A copy of the drawing
  (an undo step) shares what is kept.
- **A window's groups** are found through a spatial index of the
  constrained entities: a window away from every constraint looks into no
  group.
- **The annotational constraints' tile** has the token
  `constraints-<n>`, whose number changes only when those constraints, or
  what they measure, change; a view naming it in `known` gets the token
  in `chunks` and no tile, as for a chunk.
- What the marks show is as before: the symbols, the dynamic
  constraints, the status colors, the conflicts and the command line's
  message for groups left unsolved.

Code: `core/drafting/src/constraint/standing.rs` (what is kept, and the
counters `standing::counts` the tests read), `core/drafting/src/constraint/marks.rs`,
`core/drafting/src/render/constraints.rs` (the tile's token),
`core/drafting/src/render.rs` (`render_view_holding`),
`core/model-api/src/drafting_view.rs`. Tests:
`core/drafting/src/constraint/standing_tests.rs` (by counters: a second
view solves no group, an edit solves only its own groups, a window away
looks into none, 10 000 constraints in 1 000 groups solve once, the tile
keeps its token until they change).

### The DXF version written

```json
{"cmd": "drafting_export_dxf", "drawing": "D1", "path": "/tmp/plan.dxf", "version": "r2000"}
```

- `version` (optional): `r2000` (`AC1015`), `r2004` (`AC1018`), `r2007`
  (`AC1021`), `r2010` (`AC1024`), `r2013` (`AC1027`) or `r2018`
  (`AC1032`), named as the sketch DXF export names its versions; the
  `$ACADVER` code is taken too. Left out, the drawing is written in its
  own version as before. Another name is refused (`unknown DXF version
  “r12” (expected r2000, …)`), nothing written. With `block` too.
- The drawing itself does not change: its own `$ACADVER` stays, and the
  next export without `version` writes that.
- The file takes the version's layout: its `$ACADVER`, the classes'
  instance counts from R2004, a dimension's `280` from R2010, UTF-8
  text from R2007 (Windows-1252 with `\U+XXXX` before).
- What the version has no form for is written in one it has or left
  out, each counted in `notes`:
  - entities of a kind the version lacks are left out (`ACAD_TABLE` and
    `ARC_DIMENSION` before R2004; `SURFACE`s and the other kinds of
    R2007 before it; `MESH`, `PDFUNDERLAY`, `NURBSURFACE` before R2010;
    `GEOPOSITIONMARKER` before R2013), in every space and block; their
    objects and constraints follow as for an entity no longer there.
    `left_out` counts them by DXF type, the
    note says `1 table left out: a DXF file of R2000 has none`;
  - a `MULTILEADER` before R2007 is written as the format's older
    equivalent: a `LEADER` per leader line with its
    arrowhead and hook line, and its text as an `MTEXT` or its block as
    an `INSERT`, the leader naming its content (340) and the content its
    leaders (its reactors), under new handles where the multileader was
    in the draw order; nothing in `left_out`, the note says
    `1 multileader written as leaders: a DXF file of R2000 has none`;
  - true colors (`420`) before R2004 become the nearest index color
    (entities, layers, a gradient's colors): `N true colors written as
    the nearest index color: …`;
  - gradient fills before R2004 become solid fills in their first color:
    `N gradient fills written as a solid fill: …`;
  - transparency (`440`) of entities and layers before R2010 is left
    out: `the transparency of N entities left out: …`.
- The answer adds `version` (the `$ACADVER` written) and `left_out`
  (`{}` when nothing was).
- The `drawing` query gives `drafting_dxf_version`: the drawing's own
  `$ACADVER` (`AC1027` for a new drawing; null while its drafting is not
  read), which the app's save dialog offers first.

**DXF with Model and Layouts** (Drawing › Export) offers the versions as
its save dialog's file types, `DXF R2018 (*.dxf)` to `DXF R2000
(*.dxf)`, the drawing's own first and chosen (docs/ui-conventions.md, "A
file's form in its save dialog"); another one chosen is passed as
`version`. The log has `Export DXF with Model and Layouts dialog: version
R2000 (R2018 | R2013 | …)`, `Exported <path>: DXF version R2000` and
each note; the status line counts the entities left out. `mitcad-cli
convert design.mitcad plan.dxf --version r2000` and MCP's `model_export`
(`format` `dxf`, `drafting` the drawing, `block`, `version`) take it too.

Code: `core/drafting/src/dxf/write/versions.rs` (`DxfVersion`,
`in_version`, `LeftOut`), `core/drafting/src/dxf/write.rs`
(`WriteOptions::version`, `written_version`, `write_block_in`),
`core/model-api/src/drafting_dxf.rs`, `core/mcp/src/export_plan.rs`,
`tools/cli/drafting.cpp`, `app/framework/Dialogs.cpp`
(`dialogSaveDxfVersion`), `app/drawings/DrawingWorkspace.cpp`. Tests:
`core/drafting/src/dxf/version_tests.rs` (every version written and read
back; with `MITCAD_DXF2D_CORPUS` or `MITCAD_DWG2D_CORPUS` the corpora),
`core/model-tests/api/src/drafting_dxf_version_5131_tests.rs`,
`core/mcp/src/export_plan_tests.rs`, `cli.drafting_dxf_version`, the UI
test `tools/ui-scripts/drafting-dxf-version.mitcad-ui`.

### Sketch interop

A sketch's curves go into a drawing, and drafting entities into a
sketch, by Copy and Paste in either and by two commands. The geometry is
`mitcad-geom2d`'s on both sides; into a sketch it goes through the
sketch's own DXF import (`core/dxf`, "DXF into sketches"), so a
drawing's entities come into a sketch as a DXF file's would. The copies
are plain geometry: no constraint, dimension or link to their source.

**Sketch to drawing.** Each curve becomes the entity of its shape: a
line `LINE`, a circle `CIRCLE`, an arc `ARC`, an ellipse or an elliptical
arc `ELLIPSE` (its longer axis the major one), a spline `SPLINE` by its
control points, knots and weights; a point no copied curve uses `POINT`;
a text its glyph outlines as curves. Construction curves and points and
center lines go on the layer `construction`, the rest on layer `0`, the
layers the sketch's DXF export writes them on; a layer the drawing has
by that name is the drawing's own, else it is added (white, Continuous).
Sketch coordinates are millimeters: a drawing in another unit gets them
scaled (an inch drawing 25.4 times smaller).

The `sketch_fragment` query's answer has `clip`: the same curves, points
and texts as a drafting clip (`source` `sketch`, `mm_per_unit` 1, its
base point the fragment's), null when none is one. A drawing's PasteClip
pastes it as any clip (the app gives the command line a copied sketch
fragment's `clip` as `clipboard`), and `drafting_paste` takes it.

**Drawing to sketch.** A clip's coordinates are scaled from its unit to
millimeters (a unitless one taken as millimeters, as the DXF import takes
a unitless file). Lines, polylines (their arcs as arcs, their widths
dropped), circles, arcs, ellipses, splines (by their control points, or
through their fit points), points and texts (their plain text, a sketch
text of the same height and angle) come; block references are broken
into their blocks' entities where they place them, arrays too, nested
ones 16 deep. Hatches, dimensions, leaders, construction lines and rays,
wipeouts, images, tables and the other kinds a sketch has no place for
are left out and counted. Ends that meet are joined as the DXF import
joins them.

**Construction geometry there and back**. A sketch's
construction curves and points and its center lines carry, beside their
layer, MitCad's extended data `MITCAD_SKETCH` (a 1000 group
`construction` or `centerline`), which a paste, a copy, the drawing's
saved form and its DXF keep. Into a sketch, an entity with that mark
comes as construction geometry, a line marked `centerline` as a center
line (another curve so marked as construction geometry), a point as a
construction point unless it is a curve's end or center; an entity of a
block without a mark takes its block reference's. The mark decides, not
the layer: a drawing's own entities on a layer named `construction` come
as profile geometry, as their name means nothing to a sketch (the layer
is any user's to name; a sketch's copy comes back as it was).

In the app, Copy in a sketch puts both on the clipboard (the fragment
with its `clip`): Paste in a sketch pastes the fragment, PasteClip in a
drawing the clip. CopyClip or CopyBase in a drawing puts the clip on the
clipboard (`application/x-mitcad-drafting`), and Paste in a sketch then
shows it at the pointer and places it with `drafting_to_sketch`. Where
the system clipboard cannot be written (Windows' session 0 of the UI
tests) the application keeps the latest copy of either kind.

#### `drafting_from_sketch`

A sketch's curves, points and texts into a drawing's space.

```json
{"cmd": "drafting_from_sketch", "drawing": "D1", "sketch": "F1"}
```

```json
{"cmd": "drafting_from_sketch", "drawing": "D1", "sheet": 0, "sketch": "F1",
 "items": ["c4", "c7", "t2"], "at": [100, 50]}
```

- `drawing`, `sheet` (optional): the space, as `drafting_paste` takes it.
- `sketch`: a 2D sketch; a 3D sketch is refused in words.
- `items` (optional): its points, curves and texts as `sketch_fragment`
  takes them, the base point the first one's first point. Left out:
  every curve, point and text but the axes and the origin, the base point
  the sketch's origin.
- `at` (optional): where the base point goes; at the base point itself
  when left out, so a whole sketch keeps its coordinates.
- One undo step, `Copy Sketch1 into the model space of Drawing1`.
  Answer: `drawing`, `handles` (the new entities in draw order) and
  `left_out` (curves no entity holds, as a spline whose knots do not fit).

#### `drafting_to_sketch`

A drafting clip into a 2D sketch.

```json
{"cmd": "drafting_to_sketch", "sketch": "F1", "clip": {"version": 1, "base": [0, 0],
 "entities": [{"type": "LINE", "start": [0, 0], "end": [10, 0]}]}, "at": [20, 5]}
```

- `clip`: as `drafting_copy`, the command line's `clipboard` or a
  `sketch_fragment`'s `clip` gives it.
- `at` (optional): where its base point goes, in millimeters of the
  sketch; at the base point itself when left out.
- Refused in words when nothing of the clip is left for a sketch.
- One undo step, `Paste into Sketch1`. Answer: the sketch edit's report
  (`entities`, `texts`, `status`, …) with `made` (its new curves, points
  and texts, to select), `curves`, `points`, `text_count`, of them
  `construction` (curves), `center_lines` and `construction_points`,
  `left_out`, `skipped` (what the import skipped, each
  with its entity's place) and,
  when it skipped any, a warning that counts them in words
  (`warnings`, with `warning_messages` as a sketch command's).

#### `drafting_clip_outline`

What a sketch takes of a clip, in millimeters, for the sketch's Paste
preview.

```json
{"query": "drafting_clip_outline", "clip": {"version": 1, "base": [0, 0],
 "entities": [{"type": "CIRCLE", "center": [5, 5], "radius": 2.5}]}}
```

Answer: `base`, `outline` (polylines: curves sampled, a text as its box)
and `points` of what comes as profile geometry, `construction` and
`construction_points` the same of what comes as construction geometry and
center lines, `entities` (how many the sketch would get) and
`left_out`.

Code: `core/drafting/src/sketch_interop.rs` (`kind_of_curve`,
`sketch_clip`, `clip_drawing`), `core/drafting/src/clipboard.rs`
(`from_source`), `core/model-api/src/drafting_sketch.rs`,
`core/model-api/src/sketch_clipboard.rs`,
`core/mcp/src/schemas/drafting_sketch.rs`,
`app/sketch/SketchClipboardData.cpp`, `app/sketch/SketchClipboard.cpp`,
`app/drawings/DrawingWorkspaceDraft.cpp`, `core/sketch/src/dxf.rs`
(`insert_drawing_as`, `DxfRole`). Tests:
`core/drafting/src/sketch_interop/tests.rs`,
`core/model-tests/api/src/drafting_sketch_4754_tests.rs`,
`core/sketch/src/dxf_roles_5190_tests.rs`, the app unit test
`app/tests/sketch_drafting_clip.cpp`, the UI test
`tools/ui-scripts/drafting-sketch-interop.mitcad-ui`.

### Dynamic blocks and external references

**External references.** Another drawing's model space shown in this one
as a block whose content is loaded from that drawing's file (DXF's block
with flag 4 and its path in group 1). Each command is one undo step;
attach, reload and an insert bind read the file (file IO: not offered to
external clients), detach does not.

#### `drafting_attach_xref`

```json
{"cmd": "drafting_attach_xref", "drawing": "D1", "path": "plans/site.dxf",
 "base": "C:/projects/house", "at": [0, 0]}
```

- `path`: the drawing file, `.dxf` or `.dwg` (by its extension); a
  relative path is against `base`, the design's folder, which the app
  gives. The path is stored relative to `base` (with `..` up from it)
  where the file is on its drive, so that a project moves whole; else as
  given, with `/` between its parts.
- `name`: the reference's name (a block's name); left out, the file's
  name without its extension, ` (2)` after it when a block has that name.
- `overlay` (false): attached as an overlay (DXF flag 8, written and read
  back); MitCad loads it as it loads an attachment.
- `sheet`, `at`, `scale` (1), `rotation` (radians): where a reference of
  it is placed (a sheet's paper space, else the model space).
- The drawing's model space is copied in through the drafting clipboard:
  its layers, line types, text and dimension styles and named blocks
  come named `<name>|<entry>` (dependent entries), but layer `0`,
  `Defpoints` and the line types `ByLayer`, `ByBlock` and `Continuous`,
  which are this drawing's. Its lengths are scaled from its unit to the
  drawing's when both have one. Regions' bodies, viewports and entities
  MitCad does not read are counted in `left_out`.
- Answer: `drawing`, `xref` (the block's handle), `name`, `path` (as
  stored), `reference` (the placed reference), `entities`, `left_out`,
  `notes` (the reader's).
- Refused in words: a file that cannot be read, a name a block has or
  cannot have, a block edited in place.

#### `drafting_reload_xref`

```json
{"cmd": "drafting_reload_xref", "drawing": "D1", "xref": "site",
 "base": "C:/projects/house"}
```

Reads the reference's file again (its stored path against `base`): the
old content goes, with the entries it brought that nothing else in the
drawing uses (`<name>|…` and anonymous blocks; the current layer and
styles stay), and the file's content comes in; the references follow.
Answer: `drawing`, `xref`, `entities`, `left_out`, `notes`. A block that
is no external reference is refused.

#### `drafting_bind_xref`

```json
{"cmd": "drafting_bind_xref", "drawing": "D1", "xref": "site", "mode": "bind"}
```

Makes the reference a block of the drawing that names no file. `mode`
`bind` (the default) keeps its entries apart: each `<name>|<entry>` is
renamed `<name>$<n>$<entry>`, `n` the smallest from 0 that no entry of
the table has. `insert` reads the file again (against `base`) and loads
it under the entries' own names, the drawing's entry of a name used
where it has one. Answer: `drawing`, `xref`, `block` (its name),
`entities`.

#### `drafting_detach_xref`

```json
{"cmd": "drafting_detach_xref", "drawing": "D1", "xref": "site"}
```

Takes the reference out: its block, every reference of it in the spaces
and the blocks, and the entries it brought that nothing else uses.
Answer: `drawing`, `xref`, `references` (how many went).

#### `drafting_xrefs`

```json
{"query": "drafting_xrefs", "drawing": "D1", "base": "C:/projects/house"}
```

Each external reference's `name`, `handle`, stored `path`, `overlay`,
`entities` (loaded) and `found` (whether its file is there, against
`base` when relative). File IO: it looks for the files.

A DXF file written of the drawing holds an external reference's block
with its flags and path but none of its entities (a file loads them
from the reference's own file), and the entries it brought with DXF 70's
bits 16 and 32 (dependent, resolved), the blocks among them without
their entities, as files have them.

**Dynamic blocks.** A drawing read from a DXF or DWG file keeps its
dynamic blocks' objects as the file has them; MitCad reads what the
sample drawings of R2010 (`mitcad_testfiles/dwg/samples`) show the
layout of, and nothing is changed or written differently.

#### `drafting_dynamic_blocks`

```json
{"query": "drafting_dynamic_blocks", "drawing": "D1", "references": ["2A0"]}
```

- `blocks`: each dynamic block (its block record's extension dictionary
  has `ACAD_ENHANCEDBLOCK`, an `ACAD_EVALUATION_GRAPH`): `block`, `name`
  (its `AcDbDynamicBlockTrueName`, else the block's), `guid`, `graph`,
  `read` (false: the nodes known by class only, for a DXF file or a
  drawing before R2010, whose layout no sample shows), `nodes` (the
  graph's, in its order: `handle`, `class`, `kind` `parameter`, `action`,
  `grip` or `other` by the class's ending, `name` (the first string),
  `strings`, the block's `entities` and the graph's other `nodes` it
  names), `visibility` (its visibility parameter: `node`, `name`,
  `label`, `description`, the `entities` it governs and its `states`,
  each with its `name`, `entities` and `nodes`), `parameters` and
  `actions` (those decoded: "Dynamic block
  values"), `kept` (the classes whose own data stays as stored, with
  counts).
- `references` (in the model space, or `sheet`'s paper space): for each
  handle given that is a dynamic block's reference, `reference`, `block`
  (the dynamic block), `name`, `representation` (the anonymous `*U`
  block it shows it as, tagged `AcDbBlockRepBTag`),
  `visibility_state` (from its `AcDbBlockRepresentation` records) and
  `values`.

What is read is listed in `core/drafting/README.md` ("Dynamic blocks").
The query looks at the drawing's objects, never at every entity.

#### `drafting_set_visibility_state`

```json
{"cmd": "drafting_set_visibility_state", "drawing": "D1", "reference": "2A0",
 "state": "Open"}
```

Sets the visibility state a dynamic block's reference (in the model
space, or `sheet`'s paper space) shows, one undo step: the reference
then shows a new anonymous block (`*U…`, tagged `AcDbBlockRepBTag`) of
the dynamic block's entities that the visibility parameter does not
govern or the state shows. The state's name is written into the
reference's `ACAD_ENHANCEDBLOCKDATA` record that named its former state;
a reference without one gets MitCad's extended data
`MITCAD_VISIBILITY_STATE` (1000, the name). Its other dynamic values (a
stretched length, a flip) are kept, built again with the
new state. Answer: `drawing`, `reference`, `state`, `representation`,
`record` (the drawing's own record written), `reset` (a value MitCad
cannot build gave way to the block's own). Refused in words for another
entity, a block without visibility states MitCad reads, and a name the
block has no state of.

**On the command line** (`drafting_command_line`): **Attach External
Reference** (`xattach`, `XA`), **External References** (`xref`, `XR`:
Attach, Reload, Bind, Detach) and **Visibility State**
(`visibility_state`), steps in `app/COMMANDS.md` ("2D drafting: external
references and visibility states"). The external reference commands read
files only when the input carries `base`, the design's folder (empty:
none, absolute paths only); `drafting_command_line` with `base` is file
IO, which the app gives and MCP refuses.

Code: `core/drafting/src/xref.rs`, `core/drafting/src/dynamic.rs`,
`core/drafting/src/dxf/write.rs` and `write/tables.rs` (no entities of
an external reference, the dependent flags), `core/drafting/src/dxf/read.rs`
(the overlay flag), `core/model-api/src/drafting_xref.rs`,
`core/mcp/src/schemas/drafting_xref.rs`, `core/drafting/src/dynamic/state.rs`,
`core/drafting/src/command/xref_cmds.rs`. Tests:
`core/drafting/src/xref/tests.rs`, `core/drafting/src/dynamic/tests.rs`
(with `MITCAD_DWG_SAMPLES` the sample drawings' visibility parameters),
`core/model-tests/api/src/drafting_xref_4755_tests.rs`, the UI test
`tools/ui-scripts/drafting-xref-clip-edit.mitcad-ui` (a drawing attached
in the app).

### Plot to the system's printer

`plot` (alias `print`) on the drafting command line asks which sheets
to plot: `Sheets to plot [Current/All] <Current>` on a sheet's paper
space; on the model space only `All` (`<All>`), which plots it through
the sheets' viewports. The command changes nothing in the drawing (no
undo step); when it finishes, `drafting_command_line`'s answer has
`plot`:

```json
{"cmd": "drafting_command_line", "drawing": "D1", "sheet": 1, "input": {"input": "text", "text": "plot"}}
{"cmd": "drafting_command_line", "drawing": "D1", "sheet": 1, "input": {"input": "enter"}}
```

```json
{"ended": "finished", "plot": {"scope": "current", "sheets": [1]}, …}
```

- `scope`: `current` or `all`; `sheets`: the sheets (from 0) to plot,
  every sheet for `all`, none when the drawing has none.
- The application prints those sheets on the system's printer, each as
  `export_drawing` writes it with its plot settings ("Plotting" above:
  plot style table, line weights, paper, quarter turns, fit), on a page
  of its paper; a sheet fitted to its paper is fitted within the
  printer's printable area. A cancelled command (input `cancel`) asks for no
  plot. Agents and `mitcad-cli` write the same pages to files with
  `export_drawing` or `mitcad-cli plot`.

Code: `core/drafting/src/command/plot_cmd.rs` (`PlotCommand`,
`PlotRequest`), `core/drafting/src/command/line.rs` (`Response::plot`),
`core/model-api/src/drafting_line.rs` (`plot_request`). Tests:
`core/model-tests/api/src/drafting_print_4756_tests.rs`.

### Purge, audit and overkill

Three cleanup commands of a drawing's 2D drafting, each one undo step
when it changed the drawing and none when it did not; on the command
line **Purge** (`purge`, `PU`), **Audit** (`audit`) and **Overkill**
(`overkill`) do the same by steps and report as the inquiry commands do
(`report`), their line's message saying it in words.

#### `drafting_purge`

```json
{"cmd": "drafting_purge", "drawing": "D1", "kinds": ["layers", "blocks"], "names": ["Old*"]}
```

- Removes what nothing in the drawing uses, round after round until
  nothing more goes: a block only an unused block held goes, then the
  layers, line types and styles its entities used.
- `kinds` (optional): `layers`, `linetypes`, `text_styles`,
  `dim_styles`, `blocks`, `mline_styles`, `mleader_styles`,
  `table_styles`, `groups` (a group none of whose entities is left),
  `zero_length` (lines, polylines, circles, arcs, ellipses and splines
  without extent) and `empty_texts` (texts and multiline texts with
  nothing to show); the last two only from the spaces, never from
  blocks. Left out: every named kind, not the last two. An empty list is
  refused.
- `names` (optional): the names to purge, `*` and `?` wildcards, in any
  case; left out (or `*`): every name. Entities have no name: the names
  leave `zero_length` and `empty_texts` alone.
- An entry is used when an entity of a space or a block names it, when
  an entry that stays names it (a layer's line type, a style's text
  style or arrow block), when it is current, when data kept as the file
  has it points at it (objects and entities not read, other programs'
  extended data, header and dictionary variables) or when a sheet's
  model space view freezes the layer. A dimension style's child
  (`ISO-25$2`) goes and stays with its parent.
- Never purged: layer 0 and `Defpoints`, `Continuous`, `ByLayer` and
  `ByBlock`, the styles named `Standard`, the model and paper space
  blocks, external references, the block being edited.
- Constraints on the entities erased go with them. Answer: `drawing`,
  `count`, `removed` (by kind, each entry's `handle` and `name`; an
  entity's name is empty). Undo label `Purge Drawing1`.

#### `drafting_purgeable`

```json
{"query": "drafting_purgeable", "drawing": "D1"}
```

- What `drafting_purge` of every kind (zero-length geometry and empty
  texts too) would remove, the drawing left as it is: `drawing`,
  `count`, `removed` as above.

#### `drafting_audit`

```json
{"cmd": "drafting_audit", "drawing": "D1", "fix": false}
```

- Finds what is wrong in the drawing and, with `fix` (true when left
  out), fixes it; `fix: false` changes nothing. What it finds, by its
  id in `found`, and how it fixes it:
  - `handle_seed`: the next handle already given out; moved past every
    handle;
  - `missing_layer_zero`: layer 0 made again;
  - `missing_current`: a current layer, text style or dimension style
    that does not exist; layer 0 and the `Standard` styles (made when
    missing) become current;
  - `self_holding_block`: blocks holding themselves, through others or
    directly; the references closing the circle are erased;
  - `invalid_geometry`: a coordinate that is no number, a negative
    radius, a polyline without vertices, a line through no direction, a
    reference scaled by zero; erased;
  - `missing_block`, `missing_image`: references to a block, images to
    a definition that does not exist; erased (a dimension's, table's or
    multileader's block dropped and drawn from its definition);
  - `missing_layer`: moved to layer 0; `missing_linetype`: by layer;
    `missing_text_style`, `missing_dim_style`: the current one;
    `missing_style` (multilines, multileaders, tables): the `Standard`
    one or the first, left when there is none;
  - `missing_entry_of_entry`: layers and styles naming an entry that does
    not exist; `Continuous`, the current text style, by layer, no block;
  - `missing_entity`: references to entities that do not exist (a
    group's members, a hatch's boundary objects, a leader's annotation);
    dropped; `lost_constraint`: constraints on them, deleted.
- Answer: `drawing`, `count`, `fixed`, `found` (per defect: `count`,
  `name` in words, as the command line's report shows it, `handles` of
  what has it, at most 100, `left` unfixed), `message` (`Audit found 2
  defects and fixed them.`). Undo label `Audit Drawing1`.

#### `drafting_overkill`

```json
{"cmd": "drafting_overkill", "drawing": "D1", "sheet": 0, "handles": ["2A", "2B"],
 "tolerance": 0.01, "ignore": ["layer"], "end_to_end": true}
```

- Compares the entities given (`handles`; every entity of the space when
  left out; `sheet` from 0 for a sheet's paper space, else the model
  space):
  - duplicates, of one kind and agreeing within `tolerance` (0.000001
    when left out; a negative one is refused) and in their properties
    (`ignore`: `color`, `layer`, `linetype`, `linetype_scale`,
    `lineweight`, `transparency`, `plot_style`), a line drawn the other
    way round too: the first in draw order stays;
  - collinear lines and arcs of one circle: one within another is erased;
    partly overlapping ones are combined (`overlaps`, true when left
    out), and ones meeting end to end too (`end_to_end`, false when left
    out); the longest is made to reach over the others; arcs closing the
    circle become a circle.
- An entity bound to others (a hatch's boundary, a dimension's measured
  entity, an entity under a constraint) is never erased or changed: of
  two duplicates it stays.
- Answer: `drawing`, `duplicates`, `combined` (erased), `changed`
  (grown), `message`. Undo label `Overkill in the model space of
  Drawing1`.

On the command line: **Purge** asks `Unused entries to purge` (All,
Layers, Line Types, Text Styles, Dimension Styles, Blocks, Multiline
Styles, Multileader Styles, Table Styles, Groups, Zero-Length Geometry,
Empty Texts; All by Enter, the named kinds), then for table entries
`Names to purge (* for all)`, several separated by commas; the report:
`Purged` and a row per kind. **Audit** asks `Fix the defects found?`
(No by Enter: the check alone); the report: `Defects found` and a row
per defect found, `1 found`, `1 fixed`. **Overkill** asks `Select
entities to remove duplicates from`, then `Press Enter to remove the
duplicates, or change a setting` (Tolerance, Ignore, Overlaps, End to
End; Ignore lists the properties ignored and switches the one picked);
the report: `Entities erased`, `Duplicates`, `Overlaps combined`. Purge
keeps the layers the sheets' model space views freeze
(`CommandLine::set_used_outside`).

Code: `core/drafting/src/purge.rs`, `core/drafting/src/audit.rs`,
`core/drafting/src/overkill.rs`, `core/drafting/src/command/cleanup_cmds.rs`,
`core/model-api/src/drafting_purge.rs`,
`core/mcp/src/schemas/drafting_purge.rs`. Tests:
`core/drafting/src/purge/tests.rs`, `core/drafting/src/audit/tests.rs`,
`core/drafting/src/overkill/tests.rs`,
`core/drafting/src/command/cleanup_cmds/tests.rs`,
`core/model-tests/api/src/drafting_purge_4757_tests.rs`.

### Dynamic block values

A dynamic block's parameters and actions are decoded from their stored
bytes (R2010, the layouts of `core/drafting/README.md`, "Dynamic
blocks"), and a reference's value of a parameter is set as one undo
step, keeping its other values.

**`drafting_dynamic_blocks`** (the query of "Dynamic blocks and external
references") gives besides the nodes:

- `parameters`: each decoded parameter with `node`, `id` (its number in
  the graph), `class`, `kind` (`linear`, `xy`, `flip`, `alignment`,
  `base_point`, `visibility`, `lookup`, `horizontal_constraint`,
  `vertical_constraint`), `name`, `label` (an XY parameter's horizontal
  one; `y_label` its vertical), `description`, `points` (base and end, or
  its one point, in the block's coordinates), `base_location` (0 a
  change moves the end, 1 both ends), `values` and `y_values` (`flags`,
  8 a list; `min`, `max`, `increment`, `list`), `states` (a flip's two, a
  visibility parameter's), `lookup_action` (its table's action id).
- `actions`: each decoded action with `node`, `id`, `class`, `name`,
  `selection` (handles of entities and nodes), `depends` (node ids whose
  points it moves) and its `type`: `move` (`x`, `y` connections, each
  `node` and `name`; `multiplier`, `angle`, `xy` 0 both, 1 x only, 2 y
  only), `stretch` (the same and `frame`, its corners, `stretched`, the
  entities whose points it stretches with their indexes, `nodes`),
  `flip` (`parameter`), `scale` (`base`, `x`, `y`, `dependent`,
  `offset`, `parameter`, `scale_type`, 0 uniform) or `lookup`
  (`columns`: `node`, `code`, `unit`, `property`, `reverse`,
  `unmatched`, `connection`; `rows`, a cell per column).
- each reference's `values`: per parameter with a value, `parameter`
  (its name), `label`, `kind`, `value` (a number, a distance; two
  numbers, an XY parameter's horizontal and vertical distances; a text,
  a flip's state, the visibility state, a lookup row or the table's text
  for no row) and `settable`. A value is the reference's
  `ACAD_ENHANCEDBLOCKDATA` record's (a distance from its points, a flip
  from its last 70 group), else MitCad's extended data
  `MITCAD_DYNAMIC_VALUES`, else the block's own.

#### `drafting_set_dynamic_value`

```json
{"cmd": "drafting_set_dynamic_value", "drawing": "D1", "reference": "2A0",
 "parameter": "Door Size", "value": 36}
```

Sets a dynamic block reference's (in the model space, or `sheet`'s
paper space) value of a parameter, by its name or label in any case:
`value` a number for a linear parameter, `[horizontal, vertical]` for an
XY parameter, a flip's state by its name (or 0, 1), a visibility state
by its name, a lookup row by its cell of the lookup parameter's column
(the table's other columns then set their parameters). One undo step
(`Set Width to 36`): the reference shows a new anonymous block (`*U…`,
tagged `AcDbBlockRepBTag`) of the entities its visibility state shows,
with the actions of every parameter whose value is not the block's own
applied in the graph's order (move, stretch, flip, uniform scale), the
nodes they depend on moving with them, and a base point parameter
taking the block back to its base. The value goes into the reference's
record of the parameter, else MitCad's extended data
`MITCAD_DYNAMIC_VALUES` (per parameter 1071 its id, then 1040 a
distance, two 1040, or 1000 a text); the reference's other values and
its visibility state are kept.

Refused in words, nothing changed: another entity, a parameter the
block has not, a value outside the parameter's list (its block's own
value is always taken) or not more than zero, a constraint parameter
whose block's constraint group MitCad does not read or solve
(`The block's constraints drive “W”: MitCad does not set it.`; one it
solves is set, below), a row or state the parameter
has not, and a parameter with an action MitCad does not apply (a block
with an action not decoded). Answer: `drawing`,
`reference`, `parameter` (its name), `value` (as set), `representation`,
`record` (the drawing's own records took it), `reset` (a value MitCad
cannot build gave way to the block's own).

**On the command line** (`drafting_command_line`): **Dynamic Value**
(`dynamic_value`) asks `Select a dynamic block reference`, then
`Parameter` (the reference's settable parameters by their labels, the
first offered), then the value: a distance's listed values as options
(the one it holds offered), or a distance typed or measured; an XY
parameter's horizontal, then its vertical distance; a flip's states, the
visibility states or the lookup rows as options. Steps in
`app/COMMANDS.md` ("Dynamic block values").

Code: `core/drafting/src/dynamic/layout.rs`,
`core/drafting/src/dynamic/values.rs`,
`core/drafting/src/command/dynamic_cmd.rs`,
`core/model-api/src/drafting_dynamic.rs`,
`core/mcp/src/schemas/drafting_dynamic.rs`. Tests:
`core/drafting/src/dynamic/values_tests.rs`,
`core/model-tests/api/src/drafting_dynamic_5191_tests.rs` on
`tools/ui-scripts/drafting-dynamic-door.dxf` (written by
`drafting-dynamic-door.py`), the UI test
`tools/ui-scripts/drafting-dynamic-grips.mitcad-ui` on the same door.

### Nested references, base points and opening

**Opening a file.** `drafting_import_dxf` and `drafting_import_dwg` load
each external reference of the file from its own file (the file names a
reference's block and the entries it brought without their entities): a
relative path against the opened file's folder, as the reference stores
it. A reference whose file is not found, or cannot be read, stays empty;
one that refers back to a drawing holding it (a loop) stays empty too.
The answer adds `xrefs`: `loaded` (nested ones among them), `missing`,
`missing_files` (the absolute paths looked for of those missing), `loops`, `overlays` (an attached drawing's overlays, not nested); and a
warning in words (`warnings` of a DXF file, `notes` of a DWG file) says
how many were not found, `1 external reference of the drawing was not
found: it shows nothing until its file is there and it is reloaded.`,
and how many were in a loop. The app's File › Open says the same in the
status line (app/COMMANDS.md, "2D drafting: external references on
opening").

**Base point.** An attached or reloaded drawing is placed by its base
point (`$INSBASE`, in its unit, scaled to the drawing's): the reference's
block takes it as its base point, so that the drawing's base point is
at the reference's insertion point. A DWG file's base point is read
(model space `INSBASE`) and written (from the DXF's `$INSBASE`).

**Nested references.** `drafting_attach_xref`, `drafting_reload_xref`,
`drafting_bind_xref` with `insert` and the command line's XATTACH and
XREF read the drawing with its own attachments loaded as nested
references, each from its file against the drawing's folder, in turn
with theirs; its overlays are taken out, as nested overlays are not
shown. A nested reference keeps its name and its entries theirs
(`door|Leaf`), its path stored as the host stores paths (against its
folder: `../parts/door.dxf` of `plans/site.dxf` is `parts/door.dxf`);
one whose name a block of the drawing that is no external reference has
is renamed with ` (2)` after it. An external reference of that name the
drawing has already is the same one. Detach and reload take the nested
references only their reference holds, with their entries; bind leaves
them external references. A loop of references (a drawing that refers,
through its references, to a drawing that holds it) is refused in words:
`The external references make a loop: a drawing refers back to a drawing
that holds it.` `drafting_attach_xref` and `drafting_reload_xref` answer
`nested` (as `xrefs` above), and `notes` adds the nested references not
found, in words; the command line's note says them too.

**Further dependent entries.** Multiline, multileader and table styles
and image definitions come named `<name>|<entry>` as layers and line
types do, are renamed `<name>$<n>$<entry>` by a bind and leave with the
reference when it is detached or reloaded and nothing else uses them.

A DXF file written of the drawing keeps a nested reference's block (its
flags and path, no entities) and its dependent entries as the
reference's own are kept (DXF 70's bits 16 and 32).

Code: `core/drafting/src/xref.rs` (`load_opened`, `read_reference`,
`nest`, `rebased`, `base_point`), `core/drafting/src/clipboard.rs`
(`paste_with`: a drawing's empty block of the clip's name takes the
clip's entities), `core/drafting/src/command/xref_cmds.rs`,
`core/model-api/src/drafting_dxf.rs`,
`core/model-api/src/drafting_dwg.rs`,
`core/model-api/src/drafting_xref.rs`, `core/dwg/src/header.rs`. Tests:
`core/drafting/src/xref/tests.rs`,
`core/model-tests/api/src/drafting_xref_4755_tests.rs`,
`core/dwg/src/to_dxf/tests.rs`, `core/drafting/src/dwg/write_tests.rs`,
the UI test `tools/ui-scripts/drafting-xref-open.mitcad-ui`.

### Command line history, Undo and variables

No new JSON command: these are the command line's own, run through
`drafting_command_line` ("The command line as a JSON command").

**The command history.** Each `drafting_command_line` response gives
`history`: the lines the input added, the prompt it answered as the line
showed it, with its options in `[…]` and its default in `<…>`, then the
answer (`Command: c`, `Center point [3P/2P/Ttr]: 20,20`, `Radius: 5`; a
point as `x,y` in the drawing's formats, an option by its name, Enter
empty, Esc `*Cancel*`, Back `*Back*`, a selection as `2 selected`), then
the line's refusal or note and a report's rows (`name: value`). The
query `drafting_commands` gives the session's `history` too: its last
1 000 lines, oldest first. The history is the design's command line's,
kept for the session, not saved.

**U, Undo and Redo typed** with no command running ask the caller's undo
stack and change nothing themselves: the response's `undo_request` is
`{"action": "undo", "steps": n}` (run `undo` n times) or `{"action":
"redo"}` (run `redo` once); the app runs its Undo and Redo, an MCP or
CLI client the commands. Before each input the command line is told the
design's undo depth and whether Redo has a step.

- **U** (`u`): one step back; `Nothing to undo.` when there is none.
- **Undo** (`undo`): *Number of commands to undo* <1> (at most the steps
  there are; a number below 1 or not whole is refused), with the options
  *Mark* (keeps the undo depth now as a mark, for this session) and
  *Back* (back to the last mark, which goes; with no mark, *No mark is
  set: undo everything?* Yes or No). A mark deeper than the stack is
  later goes.
- **Redo** (`redo`): the step taken back last; `Nothing to redo.` when
  there is none.

Inside a running command `U` stays Back (its last value taken back).

**Line Type** (`linetype`, `LT`; transparent): *Line type option* with
*?* (*Line types to list* <*>: the drawing's line types matching
comma-separated wildcards, as a report of name and description), *Load*
(*Line types to load*: names or wildcards of MitCad's line type library
for the drawing's measurement; one the library has not is refused) and
*Set* (*Line type to make current* <the current one>: `ByLayer`,
`ByBlock`, a line type of the drawing or of the library, which is loaded;
kept as `$CELTYPE`, which a new entity takes, by layer when the drawing
has no line type of that name); Enter ends. The command line's `load`
does what `drafting_load_linetype` does.

**Match Properties** (`match_properties`, `MA`): *Source object* (picked,
or a point typed), then *Destination objects* until Enter or Esc, each
selection taking the source's properties (the source itself and objects
on locked layers left as they are; the line says how many took them).
*Settings* turns properties on or off for this run, one option each:
*Layer*, *Color*, *Line Type*, *Line Weight*, *Line Type Scale*,
*Transparency*, *Plot Style* (the general ones, those
`drafting_match_properties` copies when told nothing) and *Text* (a text's or
multiline text's style and height; a text's width factor and oblique
angle from a text), *Dimension* (its style and overrides, laid out
again), *Hatch* (pattern, angle, scale and spacing, or the fill),
*Polyline* (its width), *Viewport* (its scale and frozen layers),
*Table* (its style) and *Multileader* (its style, leader type, arrow,
landing, dogleg and gap), each copied only between objects of the kinds
that have it; Enter closes Settings. Every one is on at first.

**Units** (`units`, `UN`; transparent): *Length format* (*Scientific*,
*Decimal*, *Engineering*, *Architectural*, *Fractional*), *Length
precision (decimal places)* (0 to 8), *Angle format* (*Decimal Degrees*,
*Deg/Min/Sec*, *Grads*, *Radians*, *Surveyor's Units*), *Angle precision
(decimal places)*, *Direction of angle 0* (an angle counter-clockwise
from the x axis), *Angles measured* (*Counterclockwise*, *Clockwise*) and
*Insertion unit* (a unit's name as `drafting_units` takes it; the
drawing's measurement follows it), each with the drawing's own as its
default and applied at once, as `drafting_units` sets them.

**Variable** (`setvar`, `SET`; transparent), or a variable's name typed
alone where no command has that name: *Variable name* (option *?*),
then *New value for LTSCALE* with the value as the default, checked as
the variable's own command checks it (a refusal says what the variable
takes and the step stays); Enter keeps it. The variables MitCad uses:
`ANGBASE`, `ANGDIR`, `AUNITS`, `AUPREC`, `CANNOSCALE`, `CECOLOR`,
`CELTSCALE`, `CELTYPE`, `CELWEIGHT`, `CETRANSPARENCY` (see
the section of its own), `CHAMFERA`, `CHAMFERB`, `CLAYER`, `CPLOTSTYLE`,
`DIMSTYLE`, `FILLETRAD`,
`INSUNITS`, `LTSCALE`, `LUNITS`, `LUPREC`, `LWDISPLAY`, `MEASUREMENT`,
`MIRRTEXT`, `MSLTSCALE`, `OFFSETDIST`, `PDMODE`, `PDSIZE`, `PSLTSCALE`,
`SPLINESEGS`, `SPLINETYPE` (see the section of its own),
`TEXTSIZE`, `TEXTSTYLE` (named without `$`, in any case). A variable a
file brought that MitCad keeps but does not use is shown read only (its
value and `shown only`); a name that is none of them is refused in words.
*?* lists them, with their values, by comma-separated wildcards (*Variables
to list* <*>), as a report.

Each of these commands that changed the drawing is one undo step named
after it (`Variable in the model space of Drawing1`, `Match Properties
in …`, `Units in …`, `Line Type in …`).

Code: `core/drafting/src/command/settings_cmds.rs`,
`core/drafting/src/command/line/history.rs`,
`core/drafting/src/variables.rs`, `core/drafting/src/matching.rs`,
`core/model-api/src/drafting_line.rs`. Tests:
`core/drafting/src/command/settings_cmds_tests.rs`,
`core/drafting/src/variables_tests.rs`,
`core/drafting/src/matching_tests.rs`,
`core/model-tests/api/src/drafting_command_history_5228_tests.rs`, the
unit test `app/tests/draft_command_line.cpp`, the UI test
`tools/ui-scripts/drafting-command-history.mitcad-ui`.

### Quick Select and Select Similar

`drafting_select` (above, "Selection and grips") selects by the
entities' properties too, in a drawing's model space or a sheet's paper
space, with the command line's Quick Select (`qselect`) and Select
Similar (`selectsimilar`, app/COMMANDS.md "Quick Select and Select
Similar"). As a click and a window, they never select an entity
that is not drawn (invisible, its layer off or frozen) or is on a locked
layer, and make no undo step. What they find is the selection and the
previous selection (Esc clears it, `previous` gives it back); `append`
adds it to the selection. While a command asks for a selection there,
what they find is that command's selection, which Enter gives it.

```json
{"cmd": "drafting_select", "drawing": "D1", "how": "filter",
 "filter": {"type": "CIRCLE", "property": "layer", "operator": "equals",
            "value": "Holes", "apply": "include"}}
{"cmd": "drafting_select", "drawing": "D1", "how": "similar",
 "handles": ["2A"], "compare": ["layer", "name"]}
```

- `how` `filter` (Quick Select): `filter` holds its choices:
  - `scope`: `space` (the default: every entity of the space) or
    `selection` (the selection there is, in its order).
  - `type`: a DXF type in any case (`CIRCLE`, `INSERT`, `TEXT`, an
    unknown type by the name the file gives it); left out or `multiple`,
    every type.
  - `property`: `layer`, `color`, `linetype`, `lineweight`,
    `linetype_scale`, `transparency` (every type); `name` (a block
    reference's block, a hatch's pattern, an image's definition); `style`
    (a text's, a multiline text's or an attribute definition's text
    style, a dimension's, a leader's or a tolerance's dimension style, a
    multileader's, a table's or a multiline's style); or one of the
    type's own values by the key the `drafting_properties` query gives it
    (`radius`, `height`, `rotation`, `center`, `text`). Left out, every
    entity of the type.
  - `operator`: `equals` (the default), `not_equal`, `greater_than`,
    `less_than` (numbers, line weights and transparencies), `wildcard`
    (names and texts: `*` any characters, `?` one, several patterns
    separated by commas), `select_all` (every entity of the type, no
    value).
  - `value`: a text or a number, read as the command line reads it: a
    length in the space's unit and the drawing's formats (a sheet's paper
    space: millimeters), an angle in the drawing's angle format and
    direction from its base angle, a point `x,y`; a color `ByLayer`,
    `ByBlock`, a standard color's name (`red` … `white`, `gray`), `1` to
    `255`, `Color 30`, `#rrggbb` or `r,g,b`; a line weight `ByLayer`,
    `ByBlock`, `Default` or a standard weight in millimeters; a
    transparency `ByLayer`, `ByBlock` or a percentage 0 to 90. A
    property is compared as the entity has it, not as it is drawn (a
    color `ByLayer` is the value `ByLayer`); names and texts in any case,
    numbers within a millionth of their size.
  - `apply`: `include` (the default: what meets the condition, a new
    selection), `exclude` (what of the type does not meet it, a new
    selection), `append` (what meets it, added to the selection).
- `how` `similar` (Select Similar): every entity of the space of the
  type of one of `handles` (left out: of the selection) and alike to it
  in each property of `compare`: `color`, `layer`, `linetype`,
  `linetype_scale`, `lineweight`, `plot_style`, `object_style` (the
  style above), `name` (the name above); left out, `layer` and `name`;
  `[]`, the type only.
- Refused in words: no `filter`; a property the type has not (`A Line
  has no property “radius”.`), an operator that does not compare it
  (`Greater Than does not compare the Layer: choose Equals, Not Equal,
  Wildcard Match, Select All.`), a value that is no such value (`“reddish”
  is no color: …`), an unknown choice; Select Similar with nothing to
  compare with (`Select an entity at least.`) or a handle the space does
  not have.
- Answer: as for the other ways (`count`, `handles`, `previous`,
  `selecting`) and `found`, how many they found.
- What cannot be selected is never found: while an external reference is
  edited in place, nothing of the locked drawing round it.
- **Scale**: each chunk of the space's store is summarized once by its
  content token (the kinds of its entities and their layers,
  `core/drafting/src/quick_select/summary.rs`); a chunk without the type,
  without the layers a layer condition or Select Similar by layer asks
  for, or whose every layer is off, frozen or locked is passed over
  without walking its entities, and the others are walked once, each
  entity tested once against a condition compiled before (a layer or
  line type condition as the set of entries whose names meet it).

Code: `core/drafting/src/quick_select.rs` (`quick_select`, `Filter`,
`properties`, `operators`), `core/drafting/src/quick_select/similar.rs`,
`core/drafting/src/quick_select/summary.rs`,
`core/drafting/src/properties.rs` (`own_values`),
`core/drafting/src/select.rs` (`Selection::found`),
`core/drafting/src/command/select_cmds.rs`,
`core/model-api/src/drafting_select.rs`. Tests:
`core/drafting/src/quick_select/tests.rs`,
`core/drafting/src/command/select_cmds_tests.rs`,
`core/model-tests/api/src/drafting_quick_select_5216_tests.rs`.

### The Properties palette by entity kind

`drafting_properties` and `drafting_set_properties` (above, "Layers,
line types and the Properties palette") serve the
Model tab's selection and every entity kind:

```json
{"query": "drafting_properties", "drawing": "D1", "selected": true}
{"cmd": "drafting_set_properties", "drawing": "D1", "selected": true,
 "transparency": "40", "geometry": {"pattern_scale": "2"}}
{"cmd": "drafting_set_properties", "drawing": "D1", "selected": true,
 "geometry": {"attribute:NUMBER": "D9", "dynamic:Visibility State": "Closed"}}
```

- **`selected`** (instead of `handles`, without `sheet` for the model
  space): the space's selection, the command line's (as
  `drafting_selection` gives it). Both take `handles` or `selected`, not
  both; an empty selection is refused in words. The answer's `handles`
  lists the first 1000 then, `count` gives them all.
- The query sums the entities by type, **`types`** (`[{"type":
  "CIRCLE", "count": 2}, …]`, by type), and adds **`transparency_name`**
  (`ByLayer`, `ByBlock` or a percent, 0 opaque to 90) and
  **`named_plot_styles`** (the drawing plots with named plot styles,
  `$PSTYLEMODE` 0); in such a drawing also **`plot_style`** (`ByLayer`,
  `ByBlock`, `Normal` or a named plot style; null where they differ) and
  **`plot_styles`** (the names it takes: ByLayer, ByBlock, Normal, then
  the drawing's names).
- A selection of one type also has **`rows`**: its rows merged, each
  `key`, `label`, `kind`, `value` and `shown` (null and empty where the
  entities differ), `editable` and `choices` (the values it takes, when
  it takes one of a list). A row the entities do not all have is left
  out. Mixed types have no `rows`: the common properties only. The rows
  are a type's geometry (as `geometry` above) and its own:
  - a text: `text_style`, `justify` (Left, Center, Right, Align, Middle,
    Fit, Top Left … Bottom Right; Align and Fit only where it has its
    second point), `width_factor`, `oblique` (-85° to 85°),
    `annotative`; a multiline text `text_style`, `attachment`,
    `line_spacing`, `annotative`;
  - an attribute definition: `tag` (no spaces), `prompt`, `default`,
    `at`, `height`, `rotation`, `text_style`, `invisible`, `constant`,
    `verify`, `preset`;
  - a spline: `degree`, `control_points`, `fit_points`, `closed` (read
    only), and for a spline through fit points `fit_tolerance` (a
    length, 0 or more: how far it may pass from its fit points; set, the
    spline is refitted as `drafting_edit_spline`'s `tolerance` does);
  - a hatch: `pattern` (the library's names; a gradient shows
    `Gradient`, read only), `pattern_scale` and `pattern_angle` (a
    pattern of the library or the file), `spacing` and `double` (a
    user-defined one), `islands` (Normal, Outer, Ignore), `associative`
    (turned off only: made associative again by hatching anew),
    `gradient`, `gradient_angle`, `gradient_color_1` and
    `gradient_color_2` (a gradient's), `annotative`; the pattern's lines
    are worked out again from what was set;
  - a dimension: `dim_style`, `text_override`, `measurement` (read
    only), and the overrides `dim_text_height` (DIMTXT),
    `dim_arrow_size` (DIMASZ), `dim_extension_beyond` (DIMEXE),
    `dim_extension_offset` (DIMEXO) and `dim_precision` (DIMDEC, an
    angle's DIMADEC), set as `drafting_edit_dim_style`'s overrides, its
    block drawn again;
  - a leader: `dim_style`, `arrow`, `path` (Straight, Spline),
    `hookline` and `vertices` (read only); a multileader:
    `mleader_style`, `leader_type`, `arrowhead` (Closed Filled or a
    block's name), `arrow_size`, `landing`, `dogleg`, `landing_gap`,
    `mleader_scale`;
  - a table: `table_style`, `at`, `rows` and `columns` (read only), and
    its cells' texts `cell:<index>` (labelled `Cell A1` …, the first
    100);
  - an image: `at`, `rotation`, `width` (`height` read only), `scale`,
    `fade`, `brightness`, `contrast` (0 to 100), `clipped` (with a clip
    boundary only);
  - a wipeout: `at` (labelled Position: its frame's
    corner), `rotation` (its frame's turn), `scale` (its frame's width),
    each set with its boundary moved, turned or scaled about that
    corner, `clipped` (labelled Show Clipped: Yes hides what is inside
    its boundary, No the whole of its frame; DXF 280) and `vertices`
    (read only). Its JSON keeps a turned frame, or one larger than its
    boundary as a file has it, as `frame` (`at`, `u`, `v`: a corner and
    its two sides; left out for its boundary's box), and a clip turned
    off as `"clipping": false`; both are written to DXF and read back;
  - a viewport: `center`, `width`, `height`, `custom_scale` (refused
    while its display is locked), `display_locked`, `frozen_layers` (a
    count, read only);
  - a multiline: `mline_style` and `mline_justification` (read only),
    `mline_scale`; a tolerance: `at`, `dim_style`; a solid or trace:
    `corner_1` to `corner_4`;
  - a block reference: `name` (read only), its geometry (`at`,
    `rotation`, `scale_x`, `scale_y`), each attribute's value
    **`attribute:<TAG>`** (labelled by its tag, set as
    `drafting_set_attributes` sets it), `annotative`, and for a dynamic
    block's reference (of a selection of 256 references at most) each
    value **`dynamic:<parameter>`** by the parameter's name, labelled
    as the block labels it, with the values it takes as `choices` (a
    listed distance's, a flip's two states, the visibility states, a
    lookup's rows), set as `drafting_set_dynamic_value` sets it (a
    distance typed in the drawing's format, an XY value `x,y`, else a
    name); a value the parameter does not take is refused in words.
  Yes-or-no rows show and take `Yes` and `No`.
- **`drafting_set_properties`**: `geometry` sets any of these rows on
  every entity named, which must all be of one type (refused in words
  otherwise), each typed as the row shows it; `transparency` also takes
  typed text (`ByLayer`, `ByBlock` or a percent from 0 to 90); and
  **`plot_style`** (`ByLayer`, `ByBlock`, `Normal` or one of the
  drawing's named plot styles) is set in a drawing of named plot styles
  only (refused in words in one of color-dependent plot styles). A
  block reference's dynamic values are set after the other values,
  since they change the block it shows. Everything is one undo step,
  `Change the properties of 7 entities of the model space of Drawing1`;
  refused, with nothing changed, for an entity on a locked layer or a
  value a row does not take. The answer adds `count`; its `handles`
  lists the first 1000.
- **`drafting_edit_layer`** takes **`transparency`**, a percent from 0
  (opaque) to 90, and `drafting_layers` gives each layer's
  `transparency` (0 for opaque).
- A selection of 100 000 entities is asked once: the query sums the
  types and merges the rows entity by entity without keeping each
  entity's rows.

Code: `core/drafting/src/properties/palette.rs` (`rows`,
`selection_rows`, `set_row`, `set_dynamic_row`, the transparency and
plot style forms), `core/drafting/src/layers.rs` (`PropertyChange`'s
`plot_style`), `core/model-api/src/drafting_layers.rs`. Tests:
`core/drafting/src/properties/palette_tests.rs`,
`core/model-tests/api/src/drafting_properties_5217_tests.rs`.

### Layer delete, merge and states

Layers are deleted and merged, their states saved and restored by name,
and every layer thawed, turned on or unlocked, one undo step each; the
same through the command line's **Layer** command and the layer tools.
Layers are named by name (any case) or handle.

**`drafting_layers`** (of "Layers, line types and the Properties
palette") also gives each layer's `transparency` (in
percent, 0 to 90) and `entities` (how many entities of every space and
block are on it), and `states`: each saved layer state's `name`,
`description`, `current` (the current layer's name when it was saved),
`properties` (what a restore sets unless told otherwise, as below) and
`layers` (how many layers it holds).

**`drafting_edit_layer`** takes `transparency`, in percent: 0 to 90.

#### `drafting_delete_layers`

```json
{"cmd": "drafting_delete_layers", "drawing": "D1", "layers": ["Old"],
 "entities": "move", "to": "Walls"}
```

Deletes `layers`. Layers without entities go at once; layers with
entities (in any space or block) only with `entities`: `move` (to the
layer `to`, layer `0` when left out) or `erase` (erased with them), else
refused in words with their number (`The layer has 2 entities: move them
to another layer or erase them with it.`). Refused too, nothing changed:
layer `0`, `Defpoints`, the current layer, a layer an external reference
brings (`site|Walls`), `to` among the layers deleted. The model space
viewports' frozen layers, Unisolate, Layer Previous and the saved layer
states forget a deleted layer. Answer: `drawing`, `layers` (the names
deleted), `entities` (how many moved or erased), `message` (in words:
`Deleted layer “Old” and moved 2 entities to layer “Walls”.`). Undo
label `Delete layer Old of Drawing1`.

#### `drafting_merge_layers`

```json
{"cmd": "drafting_merge_layers", "drawing": "D1",
 "layers": ["Walls-old", "Walls-new"], "into": "Walls"}
```

Moves the entities of `layers` (in every space and block) to the layer
`into` and deletes `layers`, as a delete above forgets them; a merged
current layer makes `into` current (refused when `into` is frozen).
Refused: layer `0`, `Defpoints`, a reference's layer, `into` among
`layers`. Answer: `drawing`, `layers`, `into`, `entities`, `current`
(`into` became current), `message`. Undo label `Merge layers into Walls
of Drawing1`.

#### `drafting_layer_state`

```json
{"cmd": "drafting_layer_state", "drawing": "D1", "operation": "restore",
 "name": "Plan", "properties": ["on", "frozen", "color"], "view": 1}
```

A drawing's saved layer states, by `operation`:

- `save`: every layer's on, frozen, locked, plot, color, line type, line
  weight, transparency and plot style, and the current layer, as the
  state `name` (refused when the drawing has a state of that name in any
  case, or for a name empty, with a space at either end, starting with
  `*` or longer than 255 letters) with `description`; with `view` (a
  model space viewport's view id) the layers frozen there as its **VP
  Freeze**. MitCad has no "frozen in new viewports" setting: a state's VP
  Freeze is the viewport's it was saved in.
- `restore`: on each of the state's layers the drawing has, the
  `properties` given (`on`, `frozen`, `locked`, `plot`, `vp_freeze`,
  `color`, `linetype`, `lineweight`, `transparency`, `plot_style`), or
  those it was saved with; the state's current layer made current when
  the drawing has it and it is not frozen; the current layer never
  frozen. `turn_off_others`: the layers the state does not have turned
  off, else left as they are. With `view`, its VP Freeze frozen and
  thawed in that viewport. One change `drafting_layer_previous` gives
  back. Answer: `state`, `layers` (how many it set), `turned_off`,
  `message`.
- `rename` (`new_name`), `describe` (`description`), `delete`.
- `import`: the states of another drawing file (`path`, `.dxf` or
  `.dwg`, relative to `base`, the design's folder), `names` of them or
  all: each layer matched by name (those this drawing lacks left out),
  its line type by name; a state of a name the drawing has replaces it.
  Answer: `states`, `replaced`, `layers_left_out`, `message`. File IO:
  the app gives it, an external client (MCP) cannot.

The states are kept in DXF's own form, as a file has them: the LAYER
table's extension dictionary holds `ACAD_LAYERSTATES`, a dictionary of
one `XRECORD` per state (the properties' mask in 91: 1 on, 2 frozen, 4
locked, 8 plot, 16 VP Freeze, 32 color, 64 line type, 128 line weight,
256 plot style, 1024 transparency; the description in 301, the current
layer in 302, then per layer its handle in 330, flags in 90, color index
in 62 and a true color in 92, line weight in 370, line type in 331, plot
style in 1 or 390, transparency in 440). A file's own states are read so
and written back as they were; a state saved or changed in MitCad is
written in the same form. The same holds for a `.dwg` file:
the LAYER table's control object keeps its extension dictionary when
the DWG writer writes it and the DWG reader reads it, so a `.dwg`
file's own states are the opened drawing's (`drafting_import_dwg`) and
import from it, and a drawing's states are saved in the `.dwg` it is
written to. Undo labels `Save layer state Plan of
Drawing1`, `Restore layer state …`, `Rename …`, `Describe …`, `Delete
…`, `Import layer states into Drawing1`.

#### `drafting_all_layers`

```json
{"cmd": "drafting_all_layers", "drawing": "D1", "operation": "thaw"}
```

Thaws (`thaw`), turns on (`on`) or unlocks (`unlock`) every layer: one
change `drafting_layer_previous` gives back (none when every layer is so
already). Answer: `drawing`, `layers` (the handles changed). Undo labels
`Thaw all layers of Drawing1`, `Turn all layers on of Drawing1`,
`Unlock all layers of Drawing1`.

**On the command line** (`drafting_command_line`; the steps in
`app/COMMANDS.md`, "2D drafting: layer delete, merge, states and
tools"): **Layer** (`layer`, `LA`) offers `?`, Make, Set, New, Rename,
On, Off, Color, Line Type, Line Weight, Transparency, Plot, Freeze,
Thaw, Lock, Unlock, State (Save, Restore, Delete, Rename, Import, List)
and Description, one option after another until Enter; layers are typed
by name with the wildcards `*` and `?`, several separated by commas.
**Thaw All Layers** (`laythw`) and **Turn All Layers On** (`layon`) run
as they start. Of the selected entities' layers: **Layer Off**
(`layoff`), **Layer Freeze** (`layfrz`; in a model space viewport frozen
in that viewport only), **Layer Lock** (`laylck`), **Layer Unlock**
(`layulk`, an entity of a locked layer picked), **Layer Delete**
(`laydel`, erasing their entities after Yes), **Layer Merge** (`laymrg`,
into the layer of an entity picked, after Yes) and **Change to Current
Layer** (`laycur`). Each change of the layers' states is one change Layer
Previous gives back. A state saved through the command line in a model
space viewport keeps that viewport's frozen layers, and one restored
there gives them back to it; the response's `viewport_layers` (`freeze`,
`thaw`) says what a command froze and thawed in its viewport.

Code: `core/drafting/src/layers/manage.rs`,
`core/drafting/src/layers/states.rs`,
`core/drafting/src/command/layer_cmds.rs`,
`core/model-api/src/drafting_layers.rs`,
`core/model-api/src/drafting_line.rs`,
`core/mcp/src/schemas/drafting_layers.rs`. Tests:
`core/drafting/src/layers/tests.rs` (with the files a strict reader's
probe opens, written with `MITCAD_DXF_PROBE_DIR` set under `5224/`),
`core/model-tests/api/src/drafting_layers_5224_tests.rs`, the UI test
`tools/ui-scripts/drafting-layer-states.mitcad-ui`.

### Drafting regions

A region (`REGION`) is an area bounded by closed loops of lines, arcs,
elliptical arcs and splines, each loop with the area on its left (an
outer loop counter-clockwise, a hole clockwise). Its loops are read
from the body a file keeps (the modeller's text form in groups 1 and 3
up to R2010, the binary form of a newer file's `ACDSDATA` section) and
kept in the saved form beside the body (`loops`, each `edges` as a
hatch's edges). A region is drawn, snapped to (end, middle, center,
nearest of its edges), picked, selected, moved, turned, scaled and
mirrored, exploded into its curves, measured by Area and List (`area`,
`perimeter`), and taken by Hatch as a boundary object. A body MitCad
cannot read gives no loops: the region keeps it as stored, takes no
place, is not transformed, and is counted as before.

A region made or changed in MitCad has no stored body: DXF files of
R2000 to R2010 get one written from its loops (`AcDbModelerGeometry`, 70
1, the text form of version 400 masked as files store it, a group 1 per
line and a spline's record over many lines, so that none is cut into
groups 3, the records counted in the header and the body with an identity
placement). A body MitCad once wrote with a line cut is written anew by a
save. R2013 and later keep bodies in their
data storage section: the entity holds `AcDbModelerGeometry`, 290 1 (it
has a body there) and the body's identifier in 2, and the file's
`ACDSDATA` section (after `OBJECTS`, written only when the file has a
body to keep) holds its six
schemas and a data record (`ACDSRECORD`) per region: the entity's handle
(320) and the body's binary form (94 its size, 310 its bytes as
hexadecimal text, 127 bytes a group), made from the loops in the form of
version 21800. A region read from an R2013 or later file keeps the binary
form it had (saved beside it as `stored`, hexadecimal text) and is
written back with it in R2013 and later; saved as R2010 or older, or
once moved, scaled or mirrored, it gets a body written from its loops.
A region is left out, counted in `drafting_export_dxf`'s `notes` (also
without `version`), when it has no shape to write (no body and no loops:
*1 region without a shape left out*) or when MitCad could not read its
body and the version keeps bodies in the other place (*1
region that could not be read left out: a DXF file of R2013 keeps a
region's shape in another form*); in the versions that keep it in the
same place it is written back as stored.

#### `drafting_boundary`

```json
{"cmd": "drafting_boundary", "drawing": "D1", "points": [[50, 30]],
 "object_type": "region"}
```

For each point (in the model space, or `sheet`'s paper space) the
smallest area closed by lines, arcs, circles, polylines, ellipses,
splines and regions that holds it, as Hatch finds it, and with `islands`
(true by default) the islands bordering it: each loop becomes a closed
polyline (`object_type` `polyline`, the default: arcs as bulges, a whole
circle as two, elliptical and spline pieces as arcs no farther than 0.01
mm) or a region of its own (`region`), counter-clockwise, on the current
layer with the current properties. One undo step (`Boundary in
Drawing1`). Refused, nothing changed: no point, a point outside every
closed area (Hatch's words). Answer: `drawing`, `handles`.

#### `drafting_region`

```json
{"cmd": "drafting_region", "drawing": "D1", "handles": ["2A", "2B"]}
```

Each closed polyline (or one whose ends meet), circle, full ellipse and
closed spline among `handles`, and each chain of lines, arcs, open
polylines, elliptical arcs and open splines meeting end to end that
closes, becomes a region on the current layer; the objects used are
erased. One undo step (`Region in Drawing1`). Refused when nothing
closes (`The selected objects form no closed loop.`). Answer: `drawing`,
`handles` (the regions), `erased`, `not_closed` (the objects that form
no closed loop).

#### `drafting_region_boolean`

```json
{"cmd": "drafting_region_boolean", "drawing": "D1", "operation": "subtract",
 "handles": ["2A"], "subtract": ["2B"]}
```

`union` (two regions or more in `handles`), `intersect` (likewise) or
`subtract` (`handles` the regions to subtract from, `subtract` those to
take away). The regions' curves are cut where they meet into a graph of
pieces (the hatch boundary's, pieces lying on each other made one); each
half piece is told whether the result lies on its left (a region's own
edge by its direction, any other piece by whether its middle lies in the
region), and the half pieces with the result on their left only make
the result's loops, pieces of one curve joined again. Regions touching
or overlapping along edges combine so. The result goes into the first
region of `handles` (its handle, properties and place in the draw
order); the others are erased. One undo step (`Subtract in Drawing1`).
Refused in words, nothing changed: another entity (`Only regions can be
combined.`), a region whose body was not read, an empty result (`The
regions have no area in common: nothing is left.`, `Nothing is left: the
regions taken away cover the regions to subtract from.`). Answer:
`drawing`, `handle`, `area`.

**On the command line** (`drafting_command_line`): **Boundary**
(`boundary`, `BO`) asks `Pick an internal point` with the options
`Object type` (`Polyline`, `Region`) and `Islands` (`Island detection`:
`Detect`, `Ignore`), a point each run's objects, Enter ends, the note
`Boundary made 2 regions.`; **Region** (`region`, `REG`) asks `Select
objects`, the note `2 regions made. 1 object forms no closed loop.`;
**Union** (`union`, `UNI`) and **Intersect** (`intersect`, `IN`) ask
`Select regions`; **Subtract** (`subtract`, `SU`) asks `Select regions
to subtract from`, then `Select regions to subtract`. Explode takes
regions; Area's Object asks `Select a circle, an ellipse, a polyline, a
spline, a hatch or a region`. Steps in `app/COMMANDS.md` ("Drafting
regions").

Code: `core/drafting/src/region.rs` (loops, Region, Boundary, the
booleans), `core/drafting/src/region/sat.rs` (the body read and
written), `core/drafting/src/kinds.rs` (`Region`),
`core/drafting/src/command/region_cmds.rs`,
`core/drafting/src/command/modify/explode.rs`,
`core/drafting/src/inquiry.rs`, `core/drafting/src/dxf/read.rs`
(`ACDSDATA`), `core/drafting/src/dxf/write/entities.rs`,
`core/drafting/src/dxf/write/data_storage.rs` (the `ACDSDATA` section
written), `core/drafting/src/dxf/write/versions.rs`,
`core/model-api/src/drafting_region.rs`,
`core/mcp/src/schemas/drafting_region.rs`. Tests:
`core/drafting/src/region/tests.rs`,
`core/model-tests/api/src/drafting_region_5218_tests.rs`.

### Images and PDF underlays

A drawing's 2D drafting holds raster images (DXF `IMAGE` with its
`IMAGEDEF`) and pages of PDF files as underlays (`PDFUNDERLAY` with its
`PDFDEFINITION`). Each image file or PDF page is a definition, shared by
every image or underlay placed of it and named after its file (`site`,
`site (2)` for another file of that name; a page `plan - 2`). Paths are
stored as external references' are: relative to the design's folder
(`base`) where the file is on its drive, with `/`. An image is PNG,
JPEG, BMP, TIFF or GIF; its size at scale 1 comes from its resolution
(pixels per inch or centimetre in the file; none, one drawing unit a
pixel) in the drawing's unit. A PDF page is read as vectors (its
lines, curves and fills with their colors, line widths and optional
content groups as the page's layers), by MitCad's own reader
(`core/drafting/src/underlay/pdf_file.rs`, `pdf_page.rs`; compressed
streams through `miniz_oxide`); its texts and images are not drawn, and
the import's notes say how many. Each command is one undo step; errors
are said in words (*The scale must be a number greater than 0.*, *A
clip boundary needs two corners or three points or more.*, *The drawing
has no such image file attached.*).

#### `drafting_attach_image`, `drafting_attach_pdf`

```json
{"cmd": "drafting_attach_image", "drawing": "D1", "path": "site.png", "base": "/home/me/designs", "at": [10, 60], "scale": 1, "rotation": 0}
{"cmd": "drafting_attach_pdf", "drawing": "D1", "path": "plan.pdf", "page": 2, "base": "/home/me/designs", "sheet": 0}
```

- `path`: the file; a relative one against `base`. `sheet` (from 0):
  placed in its paper space; left out, the model space. `at`: the lower
  left corner (origin), `scale` (1), `rotation` (radians,
  counter-clockwise). `page` (PDF, from 1; 1).
- A file attached already shares its definition; another file of the
  same name gets a name of its own.
- Result: `drawing`, `image` or `underlay` (the handle), `path` (as
  stored), `pixels` (image) or `page`, `size` (in millimetres), `layers`,
  `notes` (PDF).
- They read a file: file IO, which the app gives and MCP refuses in
  words, as it refuses attaching an external reference.

#### `drafting_clip_image`

```json
{"cmd": "drafting_clip_image", "drawing": "D1", "handle": "2A", "op": "new", "points": [[10, 60], [35, 85]]}
```

- `op`: `new` with `points` (two opposite corners of a rectangle, or a
  polygon of three points or more, in the space; `inverted` keeps what is
  outside it), `on`, `off` (the boundary kept, not applied), `delete`,
  `invert`. An image or a PDF underlay; `sheet` as above.

#### `drafting_adjust_image`

```json
{"cmd": "drafting_adjust_image", "drawing": "D1", "handles": ["2A"], "brightness": 60, "contrast": 50, "fade": 30, "transparent": true}
```

- An image's `brightness`, `contrast` and `fade` are 0 to 100 (50, 50
  and 0 as attached); `transparent` leaves its background pixels out
  (`TRANSPARENCY`). An underlay's `contrast` is 20 to 100, its `fade` 0
  to 80, `monochrome` draws it in its pen's color. What is left out is
  kept; other entities among `handles` are left as they are. Result:
  `adjusted` (how many).

#### `drafting_underlay_layer`, `drafting_detach_image`, `drafting_image_settings`

```json
{"cmd": "drafting_underlay_layer", "drawing": "D1", "handle": "2B", "layer": "Notes", "on": false}
{"cmd": "drafting_detach_image", "drawing": "D1", "image": "site"}
{"cmd": "drafting_image_settings", "drawing": "D1", "image_frame": 2, "underlay_snaps": true}
```

- `drafting_underlay_layer` turns a layer of an underlay's page off or
  on for that underlay (`ULAYERS`; kept in the underlay's `MITCAD`
  extended data, 1000 `ULAYERS` then the layers changed).
- `drafting_detach_image` takes an image file or PDF page out, by its
  name or its definition's handle, with every image or underlay of it.
- `drafting_image_settings`: `image_frame` (`IMAGEFRAME`: 0 no frames,
  1 shown and plotted, 2 shown and not plotted), `underlay_snaps`
  (`PDFOSNAP`: the object snaps find the underlays' end points, mid
  points, centers and nearest points).

#### `drafting_convert_pdf`, `drafting_pdf_conversion`

```json
{"cmd": "drafting_convert_pdf", "drawing": "D1", "handle": "2B"}
{"query": "drafting_pdf_conversion", "drawing": "D1", "handle": "2B"}
```

- Replaces one PDF underlay with what it shows of its page, one undo step
  (`Convert a PDF`); `sheet` as above. The entities take its place in the
  draw order, on its layer, at its position, scale and rotation, in the
  drawing's unit. Other underlays of the page stay, and the PDF file is not
  touched; the page's definition goes with its last underlay.
- Strokes become `LINE`s and `LWPOLYLINE`s (a closed one stays closed) with
  the page's color and the nearest standard line weight, fills solid
  `HATCH`es with their holes, texts `TEXT`s at their place, height and width
  in a text style of their font's family. The letters a text was drawn with
  are then left out.
- Only what is visible: the layers the underlay shows, inside the page, its
  clipping paths and the underlay's clip boundary, cut there. A white
  background of the whole page is left out. The underlay's fade and contrast
  are not kept; a monochrome one's entities have its own color.
- Limits: curves are the polylines the reader makes of them (0.05 mm on the
  page), each dash of a dashed line is a line, bold and italic are not kept,
  and at most 200,000 entities are made. Images, shadings and patterns
  MitCad does not draw, and texts in a font that is not embedded and not
  read or that a clip cuts, are left out. A text whose letters the file does
  not name, or drawn with outlines that a clip cuts, stays as outlines, and
  so does an outlined text of a page attached before this conversion was
  there: attach the page again.
- Result: `drawing`, `handles`, `lines`, `polylines`, `closed` (of the
  polylines), `fills`, `texts`, `texts_as_outlines`, `left_out` (`images`,
  `texts`, `shadings`), `truncated` and `notes` (what is left out, in
  sentences). The query gives the same without `handles` and changes
  nothing.
- Refused, with nothing changed: another entity, one on a locked layer, a
  page that was not read, and a page with nothing to convert (`The PDF page
  is an image, with no lines or texts to convert. The PDF is unchanged.`).

Code: `core/drafting/src/underlay/convert.rs`; tests:
`core/model-tests/api/src/drafting_convert_pdf_8119_tests.rs`.

#### Query `drafting_images`

```json
{"query": "drafting_images", "drawing": "D1", "base": "/home/me/designs"}
```

Answers `images`: each definition with `kind` (`image`, `pdf`),
`handle`, `name`, `path`, `found` (with `base`, whether the file is
there now; else as the drawing last knew it), `page`, `pixels`,
`layers`, and `placed`: each image or underlay with `handle`, `space`,
`at`, `clip` (`none`, `on`, `off`), `clip_inverted`, `boundary` (the
clip's points in the space), `brightness`, `contrast`, `fade` and the
underlay's or image's other flags; then `image_frame` and
`underlay_snaps`.

**Drawn.** Images are painted in the views from the file (each file
decoded once into a pyramid of halved resolutions, the level nearest the
screen's drawn), placed, turned and sheared by their pixel vectors,
clipped by their boundary (inverted too), faded and adjusted, their
background left out when transparent; their tiles carry an `images`
list per pen (`ImagePaint`: the four corners, the file as found, the
clip ring, the adjustments), and the tiles' key changes with the
definitions. On the screen an image drawn faded (on a locked layer, or
outside the block or external reference edited in place) fades as the
lines around it do: the `fade` its tiles hand over is its own with half
of the rest faded again (its own 20: 60), a PDF page's images too. A missing file draws the frame and its path in words. A PDF
underlay is drawn as the page's vectors, clipped, faded, in contrast or
monochrome, its turned-off layers left out. `IMAGEFRAME` 0 draws no
frame. Plots (`export_drawing`, `mitcad-cli plot`, the printer) draw a
PNG or JPEG image in PDF and SVG with its clip, fade, brightness and
contrast; other formats plot as their frame.

**Files.** `drafting_import_dxf` and `drafting_import_dwg` load each
image file and PDF page from its file against the opened file's folder;
their warnings add the images not found (*1 image's file was not found:
it is drawn as a frame with the file's path*) and the pages not read.
The DXF writer writes `IMAGE`, `IMAGEDEF`, `IMAGEDEF_REACTOR`,
`RASTERVARIABLES` (under `ACAD_IMAGE_VARS`, with `IMAGEFRAME`) and the
`ACAD_IMAGE_DICT` dictionary in every version, and `PDFUNDERLAY` and
`PDFDEFINITION` (under `ACAD_PDFDEFINITIONS`) in R2010 (`AC1024`) and
later; the reader reads them all back.

**On the command line** (`drafting_command_line`): **Attach Image**
(`imageattach`, `IAT`), **Image Clip** (`imageclip`, `ICL`), **Image
Adjust** (`imageadjust`), **Image Frame** (`imageframe`, transparent),
**Transparency** (`transparency`), **Attach PDF** (`pdfattach`), **PDF
Clip** (`pdfclip`), **PDF Adjust** (`pdfadjust`), **Underlay Layers**
(`ulayers`) and **PDF Object Snap** (`pdfosnap`, transparent); steps in
`app/COMMANDS.md` ("Images and PDF underlays"). The attach
commands read files only when the input carries `base`, as External
References do. External References' Detach takes an image file's or a
PDF page's name too.

Code: `core/drafting/src/underlay.rs` and `underlay/`,
`core/drafting/src/render/underlay.rs`,
`core/drafting/src/command/image_cmds.rs`, `core/drafting/src/dxf/read.rs`,
`core/drafting/src/dxf/write/objects.rs` and `write/entities.rs`,
`core/model-api/src/drafting_images.rs`,
`core/model-drawing/src/plot_image.rs`, `pdf.rs`, `svg.rs`,
`app/drawings/DraftImages.cpp`. Tests: `core/drafting/src/underlay/tests.rs`,
`core/drafting/src/command/image_cmds_tests.rs`,
`core/model-drawing/src/plot_image_tests.rs`,
`core/model-tests/api/src/drafting_images_5219_tests.rs` (with
`MITCAD_DXF_PROBE_DIR` it writes `5219/<version>/images.dxf` with its
files for the strict reader probe), the unit test
`app/tests/draft_images.cpp`, the UI test
`tools/ui-scripts/drafting-images.mitcad-ui`.

### Edit Spline

A spline's fit data and control data are changed one edit at a time,
each one undo step. A `SPLINE` keeps besides its control data (`degree`,
`knots`, `control`, `weights`, `closed`, `periodic`) its fit data:
`fit` (the fit points, DXF 11), `start_tangent` and `end_tangent` (unit
directions at its ends, DXF 12 and 13; left out: an end free of bend),
`fit_tolerance` (DXF 44; 0 or left out: through the fit points) and
`kinks` (the fit points with a corner, by their places from 0; DXF keeps
none, and a file's are found from its knots: an inner knot there
`degree` times at a fit point).

**A spline through fit points** is worked out again from its fit data
after each change of it: a cubic spline through its fit points (or, with
a fit tolerance, the fewest control points whose curve passes each fit
point within it, through its end points), its knots spaced by the chords
between the points, the tangents given at its ends (else ends free of
bend), a corner at each kink (the pieces between kinks fitted each with
ends free of bend and joined by knots of full multiplicity), and closed
one smooth curve round (the first and second derivatives the same at
its seam). A change of its control points drops its fit data, which no
longer gives it.

**Grips.** A selected spline shows its fit points' grips (`kind`
`fit` in `drafting_selection`) when it has fit points, else its control
points' (`control`; a periodic spline's wrapped points once). Dragging a
fit point's grip fits the spline through the new place.

#### `drafting_edit_spline`

```json
{"cmd": "drafting_edit_spline", "drawing": "D1", "spline": "2A",
 "edit": "move_fit", "index": 1, "at": [10, 12]}
```

Makes one change of the spline `spline` (in the model space, or
`sheet`'s paper space), one undo step named by it (`Edit Spline: Move
fit point`). `edit` and its fields:

| `edit` | Fields | What it does |
|---|---|---|
| `close`, `open` | | A fit spline fitted again closed or open; a spline of control points closed periodic of them (its first `degree` points wrapped round, uniform knots), opened to the clamped spline of them again (a closed clamped one loses the span that closes it). |
| `join` | `objects` | Lines, arcs, open polylines and open splines meeting its ends (within 0.000 001 of the size) become part of it, one spline of their highest degree with a corner at each joint, and are erased; its fit data goes. |
| `add_fit` | `index`, `at`, `before` | A fit point after the fit point `index` (before it with `before`). |
| `delete_fit` | `index` | A fit point deleted (two stay, three on a closed spline). |
| `kink` | `at` | A corner at the spline's point nearest `at`: that fit point, or a new one there. |
| `move_fit` | `index`, `at` | A fit point moved. |
| `purge_fit` | | The fit data dropped, the control points kept: the shape stays. |
| `tangents` | `start_tangent`, `end_tangent` | The directions at the ends (a closed spline's at its first point); one left out: free of bend. |
| `tolerance` | `value` | The fit tolerance (0: through the fit points). |
| `to_fit` | | A spline of control points given fit points at its knots, its corners as kinks and its end directions, its control points kept: the shape stays. |
| `add_control` | `at` | A control point at the spline's point nearest `at` (a knot inserted): the shape stays. |
| `delete_control` | `index` | A control point and a knot removed (`degree + 1` stay). |
| `elevate_order` | `value` | The order (degree + 1) raised to `value`, 26 at most: the shape stays. |
| `move_control` | `index`, `at` | A control point moved (a closed spline's twin with it). |
| `weight` | `index`, `value` | A control point's weight, above 0 (all 1: none kept). |
| `reverse` | | The spline run the other way: the same shape; its fit points, kinks and tangents reversed. |
| `to_polyline` | `value` | The spline replaced by an `LWPOLYLINE` through points along it, each knot span divided into `value` (0 to 99; 0 as 1) steps, closed when the spline is; it keeps the spline's handle and properties. |

The fit data edits (`add_fit`, `delete_fit`, `kink`, `move_fit`,
`purge_fit`, `tangents`, `tolerance`) need fit points; `to_fit` a spline
without them. Refused in words, nothing changed:
no such spline or point, too few points left, a tolerance below 0, a
weight not above 0, an order not above the spline's, objects that do not
meet its ends, a direction of no length. Answer: `drawing`, `handle`,
`type` (`SPLINE`, or `LWPOLYLINE` after `to_polyline`), `joined` (the
handles `join` erased), `edit`.

**DXF.** A spline is written with its fit points, `fit_tolerance` (44,
when above 0) and tangents (12 and 13) besides its control data, and
read back the same; its kinks are read from its knots.

**On the command line** (`drafting_command_line`): **Edit Spline**
(`splinedit`, alias `SPE`) asks `Select a spline` (a spline selected
before it is taken), then `Spline option` with Close or Open, Join, Fit
data (a spline with fit points), Edit vertex, Method (Fit or CV: the
spline given fit points at its knots or its fit data purged, its shape
kept), Convert to polyline (`Precision (0 to 99)`, 10 by Enter; the
command ends), Reverse, Undo (the command's last edit taken back) and
Exit (Enter). Fit data's options: Add, Close or Open, Delete, Kink,
Move, Purge, Tangents, Tolerance, Exit; Edit vertex's: Add, Delete,
Elevate order, Move, Weight, Exit. The whole command is one undo step
(`Edit Spline in the model space of Drawing1`). Steps in
`app/COMMANDS.md` ("Edit Spline").

Code: `core/drafting/src/spline_edit.rs` (`apply`, `edit_spline`,
`refit`, `kinks_of`), `core/drafting/src/spline_edit/fit.rs`,
`core/drafting/src/spline_edit/nurbs.rs`, `core/drafting/src/grips.rs`,
`core/drafting/src/command/spline_edit_cmd.rs`,
`core/drafting/src/dxf/read.rs`, `core/drafting/src/dxf/write/entities.rs`,
`core/model-api/src/drafting_spline.rs`,
`core/mcp/src/schemas/drafting_spline.rs`. Tests:
`core/drafting/src/spline_edit/tests.rs`,
`core/drafting/src/command/spline_edit_cmd_tests.rs`,
`core/model-tests/api/src/drafting_spline_5220_tests.rs`.

### Edit Polyline

A polyline (`LWPOLYLINE`) is closed or opened, joined with lines, arcs
and polylines, given a width, its vertices and segments edited, fitted
with arcs or a B-spline and the fit taken off, reversed, and its line
type's pattern run over its vertices. The command line's **Edit
Polyline** (`pedit`, alias `PE`), the polyline grips' Add Vertex, Remove
Vertex and Convert to Arc / Line (Grip Edit, `grip_edit`) and
`drafting_edit_polyline` share the edits (`core/drafting/src/pedit.rs`).

A polyline keeps besides its vertices:

- `linetype_gen` (true): its line type's pattern runs on over the
  vertices as one (DXF 70 bit 128), not starting again at each vertex.
  Views and plots draw it so, a dash going round a corner; Trim, Extend,
  Fillet, Chamfer, Break, Lengthen and Offset leave it as it is, and Join
  takes the first object's.
- `curve`, of a fitted polyline or one whose vertices have tangents:
  `fit` (`curve`: two arcs on each frame segment, tangent where they
  meet and at the frame's vertices; `quadratic` or `cubic`: the points
  of a B-spline with the frame's vertices as control points, clamped at
  an open frame's ends, periodic round a closed one), `frame` (the
  vertices the fit was made from, with their widths) and `tangents` (a
  direction in radians or null for each frame vertex; a curve fit takes
  a vertex's tangent, else the direction through its neighbours). The
  polyline's `vertices` are the fit's. Moving, stretching or editing a
  fitted polyline's vertices edits its frame and fits it again; a map
  that is not a similarity keeps a spline fit's frame and drops the
  tangents.

DXF: a fitted polyline, or one with tangents, is written as a 2D
`POLYLINE` (70 bit 2 a curve fit, bit 4 a spline fit with 75 = 5
quadratic or 6 cubic, bit 128 `linetype_gen`): a curve fit's `VERTEX`es
alternate a frame vertex (70 = 0, or 2 with its tangent in 50) and the
one the fit added between it and the next (70 = 1); a spline fit's
frame comes first (70 = 16) and its points after it (70 = 8). Such a
file's polylines are read back so, with their frame and tangents;
another `LWPOLYLINE` is written with 70 bit 128 for `linetype_gen`.

#### `drafting_edit_polyline`

```json
{"cmd": "drafting_edit_polyline", "drawing": "D1", "handles": ["2A"],
 "operation": "insert_vertex", "vertex": 1, "at": [50, 20]}
```

Edits the polylines of `handles` in the model space (or `sheet`'s paper
space) as one undo step (`Edit Polyline (Insert) in the model space of
Drawing1`). A line or an arc among them becomes a polyline first (an
arc's bulge from its sweep) unless `convert` is false, which refuses
them. `operation`:

- `close` (a segment from the last vertex back to the first), `open`,
  `reverse` (the vertices the other way round, a fitted polyline's
  frame with them, each tangent turned half a turn), `fit`, `decurve`
  (a fitted polyline's frame back, every segment straight; tangents
  kept), `width` (`width`: every segment's, the vertices' own widths
  cleared), `ltype_gen` (`on`), `spline` (`spline_type` `quadratic` or
  `cubic` and `segments`, points to a frame segment: both kept as the
  drawing's `$SPLINETYPE` 5 or 6 and `$SPLINESEGS`; left out, the
  drawing's, cubic and 8 by default): on every polyline given.
- `join`: one polyline (open) grown by `objects` (lines, arcs and open
  polylines) whose ends meet its ends, each time the nearest, within
  `fuzz` (0: within a millionth of the drawing's size); several
  polylines given are joined among themselves and with `objects` into
  chains, each kept in the first of its chain. A gap is closed by
  `join_type`: `extend` (the two end segments run on, or are cut back,
  to where their lines meet; straight ends only, else a segment is
  added), `add` (a straight segment between the ends) or `both`. The
  result is closed when its ends meet; the others are erased; a fit is
  taken off. Refused when nothing joins.
- Of one polyline, by vertex number from 0 (a fitted polyline's frame
  vertices; the frame is fitted again): `insert_vertex` (`at` after
  `vertex`, its segment split into two straight ones), `move_vertex`
  (`vertex` to `at`), `remove_vertex` (the segment before it runs
  straight to the next; two vertices stay at least), `straighten`
  (`vertex` to `to_vertex` one straight segment, the vertices between
  taken away; one vertex: the segment after it straight; the fit taken
  off), `break` (the segments from `vertex` to `to_vertex` taken away,
  a closed polyline opened there; one vertex splits the polyline there;
  each piece a polyline of its own with the first's properties, the
  first keeping its handle), `tangent` (`angle`, radians, the direction
  a curve fit leaves `vertex` in), `vertex_width` (`start_width` and
  `end_width`, default the start, of the segment after `vertex`; a
  constant width goes to every segment first), `add_vertex` (`at` after
  `vertex`, which splits the segment after it, or after an open
  polyline's last vertex runs the polyline on to it; or in `segment`:
  an arc split into two arcs of its circle) and `convert_segment` (the
  `segment` an arc through `at`, or straight without `at`).

Refused in words, nothing changed: an object that is no polyline, line
or arc, a vertex or segment the polyline has not, a value the operation
needs left out (`The operation needs a vertex.`), a negative width, a
vertex edit of several polylines, an arc's point on the segment's line.
Answer: `drawing`, `polylines` (those edited, a break's pieces with
them), `converted`, `erased`, `added`.

**On the command line** (`drafting_command_line`): **Edit Polyline**
(`pedit`, `PE`) asks `Select a polyline` (option Multiple); a line or an
arc picked asks `The object is not a polyline. Turn it into one?` (Yes,
the default, or No). Then `Enter an option`, each edit at once, until
Enter: Close or Open, Join (one polyline: `Objects to join`; Multiple:
`Fuzz distance` <0> or Jointype, `Join type` Extend, Add or Both), Width
(`New width for all segments`), Edit vertex, Fit, Spline (the drawing's
`$SPLINETYPE` and `$SPLINESEGS`), Decurve, Ltype gen (`Line type
pattern over the vertices` ON or OFF), Reverse and Undo (the last edit
of this run back). Edit vertex marks the current vertex in the drawing
area (the prompt's `mark`, painted in the hover color) and asks `Enter a
vertex editing option` <Next>: Next, Previous, Break and Straighten (the
vertex they go to marked, Next, Previous, Go or eXit), Insert
(`Location of the new vertex`), Move (`New location of the marked
vertex`), Regen, Tangent (`Direction of the vertex tangent`), Width
(`Starting width for the next segment`, `Ending width for the next
segment`) and eXit. The whole command is one undo step.

**Grips**: a polyline's grips are its vertices (a fitted one's frame)
and the middle of each segment (not of a fitted one's). Dragging a
vertex grip moves the vertex; a straight segment's middle moves the
segment, an arc's middle makes the arc run through the point. With a
grip of a polyline hot, Grip Edit's prompt offers besides its modes Add
Vertex (`Point of the new vertex`) and Remove Vertex on a vertex grip,
Add Vertex and Convert to Arc (`Point the arc runs through`) or Convert
to Line on a middle grip.

Code: `core/drafting/src/pedit.rs`,
`core/drafting/src/command/pedit_cmd.rs`,
`core/drafting/src/command/grip.rs`, `core/drafting/src/grips.rs`,
`core/drafting/src/dxf/read.rs`, `core/drafting/src/dxf/write/entities.rs`,
`core/model-api/src/drafting_pedit.rs`. Tests:
`core/drafting/src/command/pedit_cmd_tests.rs`,
`core/drafting/src/pedit/tests.rs`,
`core/model-tests/api/src/drafting_pedit_5221_tests.rs`, the UI test
`tools/ui-scripts/drafting-pedit.mitcad-ui`.

### Rich multiline texts

A multiline text (`MTEXT`) is laid out with its paragraph codes, its
columns, its background mask and its line spacing style, read from and
written to DXF in each version, and shown formatted in the in-place
editor.

**The entity's fields** (`drafting_query`, `drafting_pick`) besides `at`,
`height`, `width` (a text with columns: a column's), `attachment`,
`rotation`, `style`, `text` and `line_spacing`, each left out at its
default:

- `spacing_style`: `at_least` (the default: taller letters make their
  line taller) or `exactly` (DXF 73).
- `defined_height`: the height of its box, each column's (DXF 46); 0 as
  tall as its lines.
- `mask`: its background mask (DXF 90, 63, 421, 45): `color` (an index
  color, `1` to `255`, or `"#rrggbb"`; none for the drawing's background), `offset` (how far it reaches past the box, as a factor of
  the text's height: 1 fits the box, 1.5 the default), `frame`.
- `columns` (DXF 75 to 79, 48, 49, 50): `kind` (`static`, the default,
  or `dynamic`), `count` (a static text's), `width`, `gutter`,
  `auto_height` (a dynamic text's columns all as tall as
  `defined_height`), `reversed`, `heights` (a dynamic text's columns' own
  heights).

**The codes laid out.** `\p` takes the paragraph's properties, `x` first,
its fields separated by commas, lengths in heights of the text: `i` the
first line's indent from the left one (negative: a hanging indent, as a
list's), `l` and `r` the left and right indents, `b` and `a` the space
before and after it, `s` its own line spacing (`sa` or `sm` at least,
`se` exactly, then the factor), `q` its alignment and `t` its tab stops
(`t4,c8,r12,d16`: left, center, right, decimal; `tz` none). They hold for
the paragraphs after it until their braces close. `^I` is a tab: the
letters after it go to the next stop (past the paragraph's own: its left
indent, then every 4 heights); a list's markers (`•`, `1.`, `a)`) are the
paragraph's letters before a tab. `\S` stacks are drawn three ways: `/`
over and under a horizontal bar, `#` a diagonal fraction beside a slash,
`^` a tolerance without a line, the parts 0.7 of the span's height; `\A`
(0 baseline, 1 middle, 2 top) places them on the line. `\N` starts the
next column. The lines flow from column to column: a static text's
columns share its lines evenly when they have no height, else each takes
lines down to its height; a dynamic text's columns take lines down to
`defined_height` (or their own `heights`).

**DXF.** Read from the text's own groups, R2018's embedded object (after
`101 Embedded Object`) and R2007 to R2013's extended data of the
application `ACAD` (`ACAD_MTEXT_COLUMN_INFO`,
`ACAD_MTEXT_DEFINED_HEIGHT`; taken out of the text's kept extended
data, which they are written from). Written: the spacing style always,
the mask from R2004 on (its frame from R2013), the columns and the
defined height as R2007 to R2013 write them (extended data) or R2018
(the embedded object). R2000 and R2004 have no columns: a text per
column, each of the column's width at its top with its paragraphs, the
first keeping the text's handle; R2000 has no mask. The export's notes
count both (`… with columns written as a text per column`, `the
background mask of … left out`).

**Linked column texts.** R2007 to R2013 may keep each
further column of a text as an `MTEXT` of its own, which the first
text's `ACAD_MTEXT_COLUMNS` block lists (`1070 47`, the count of all the
columns, then a `1005` handle per further column). The read takes those
texts into the first one's text, `\N` before each, and leaves them out
as entities (a linked text of a text that does not read stays a text of
its own). The write does the same in R2007 to R2013 for a text that
fills more than one column: the text with its first column's paragraphs
(its place, width, columns and extended data as they are), then a linked
text per further column at the column's top, of its width, with new
handles; a paragraph going on into the next column stays whole in the
column it starts in. A text read back so has a column break where each
of its columns starts.

**DWG.** `dwg::write` takes the same forms: the spacing style from R2000
on, the mask from R2004 on, the defined height from R2007 on, the
columns as a text per column in R2000 and R2004 and as the text with its
linked column texts in R2007 to R2013. R2018 keeps a text's columns in
fields of the text's own after its background (the column type, count,
width, gutter, auto height, flow reversed and each column's height, with
the box they belong to): the writer writes them from the R2018 groups'
embedded object, and the DWG read gives them back as that embedded
object, so the text comes back as one text in columns, with no note.
`DwgWritten::notes` says what the version's form left out or wrote
otherwise, in a DWG file's words (`… with columns written as a text per
column: a DWG file of R2004 has no columns`).

**The command line.** Multiline Text's corner prompts have the options
Height, Justify (`tl` top left to `br` bottom right: the insertion point
is the box's point it names), Line spacing (At least or Exactly, then a
factor from 0.25 to 4), Rotation, Style, Width (instead of the opposite
corner) and Columns (Dynamic, Static with their number from 2 to 100, or
No columns; then the gutter's width and the column height, Auto height
for a static text's columns sharing its lines). A static text's column
width is the box's width less its gutters, divided among its columns; a
box too narrow for them is refused: `The box is too narrow for its
columns and their gutters.` Edit Text changes the text only.

The prompt (`drafting_command_line`'s `prompt`) of a text asked for a
multiline text (Multiline Text's, Multileader's, Leader's, and Edit
Text's of a multiline text or multileader) has `"rich": true`: the
in-place editor shows it formatted.

**The Properties palette** (`drafting_properties`' `geometry`,
`drafting_set_properties`' `geometry`) has a multiline text's rows
`line_spacing_style` (`At least`, `Exactly`), `line_spacing` (0.25 to
4), `background_mask` (`Off`, `Background` or a color: a standard
color's name, `Color 30`, `30` or `#rrggbb`), `mask_offset` (1 to 5,
with a mask), `columns` (`None`, `Static`, `Dynamic`), and with columns
`column_count` (a static text's, 2 to 100), `column_width`, `gutter` and
`column_height` (its `defined_height`).

#### `drafting_mtext_format`

```json
{"query": "drafting_mtext_format", "text": "{\\pxi-3,l3,t3;1.^IOne\n2.^ITwo}\n\\S1#2;"}
```

A multiline text's codes (as a command asks them: a line break a new
paragraph) as the editor's paragraphs: `{"paragraphs": [...]}`, each
with `spans` and, where set, `align` (`left`, `center`, `right`),
`first`, `left`, `right`, `before`, `after` (in heights of the text),
`tabs` (`at`, `kind`: `left`, `center`, `right`, `decimal`), `spacing`
(`style`, `factor`) and `column_break`. A span has `text` (a tab as a
tab, a backslash and braces as their codes, a stack as its parts and
separator) and, where set, `font`, `bold`, `italic`, `height` (over the
text's), `absolute_height`, `width_factor`, `oblique` (radians),
`tracking`, `color` with `rgb` (`#rrggbb`, for showing), `underline`,
`overline`, `strike`, `valign` and `stack` (`top`, `bottom`, `kind`:
`bar`, `diagonal`, `tolerance`). It reads no drawing.

#### `drafting_mtext_codes`

```json
{"query": "drafting_mtext_codes", "paragraphs": [
  {"spans": [{"text": "Plain "}, {"text": "bold", "bold": true, "font": "Arial"}],
   "align": "center"}]}
```

Such paragraphs as codes again: `{"text": "{\\pxqc;Plain
{\\fArial|b1|i0;bold}}"}`: each paragraph after `\P` (`\N` when it
starts a column), its properties in braces of its own, each span's
format in braces of its own; a span's text as typed (codes typed stay
codes), a tab as `^I`.

Code: `core/drafting/src/text/codes.rs`, `text/paragraphs.rs`,
`text/frame.rs`, `text/rich.rs`, `core/drafting/src/dxf/read/mtext.rs`,
`core/drafting/src/dxf/write/mtext.rs`,
`core/drafting/src/command/draw_text.rs`,
`core/drafting/src/properties.rs`,
`core/drafting/src/render/annotation.rs` (the mask),
`core/model-api/src/drafting_mtext.rs`. Tests:
`core/drafting/src/text/tests.rs` (`rich_layout`),
`core/drafting/src/text/rich_tests.rs`,
`core/drafting/src/dxf/mtext_tests.rs`,
`core/drafting/src/render/mask_tests.rs`,
`core/drafting/src/command/draw_text_tests.rs`,
`core/drafting/src/properties/tests.rs`,
`core/model-tests/api/src/drafting_mtext_5222_tests.rs`.

### Write Block

A block, objects of a space or the model space alone written as a DXF
drawing of its own, with only what its entities use.

```json
{"cmd": "drafting_export_dxf", "drawing": "D1", "path": "/tmp/door.dxf", "block": "Door"}
{"cmd": "drafting_export_dxf", "drawing": "D1", "path": "/tmp/piece.dxf",
 "handles": ["2A", "2B"], "base": [20, 20], "version": "r2000"}
{"cmd": "drafting_export_dxf", "drawing": "D1", "path": "/tmp/out/model.dxf",
 "space": "model", "folder": "/tmp"}
```

`drafting_export_dxf` takes one of these besides its other fields (more
than one is refused in words: `give one of block, handles and space, not
more`):

- `block`: the block by name; its entities in the new model space, moved
  so that its base point is the origin. The block itself is not one of
  the new drawing's blocks. An external reference is refused (its drawing
  is a file already).
- `handles`: entities of one space, in their draw order, moved so that
  `base` (default `[0, 0]`) is the origin; `sheet` (from 0) names a
  sheet's paper space, else the model space. Viewports are left out. An
  entity not in that space, or none, is refused in words. `sheet` and
  `base` without `handles` are refused.
- `space`: `model`, the model space as it is (not moved); the sheets and
  their layouts are not written.

What the file takes: only the layers, line types, text, dimension,
multiline, multileader and table styles, blocks (nested ones too, and a
dimension's blocks at an annotation scale), groups (with only the
entities written; a group with none goes), image and PDF underlay
definitions and annotation scales (those the representations of the
entities written and of the blocks they show, and `$CANNOSCALE`, name;
a block that does not go names none) the written
entities use, counted as Purge counts what a drawing uses
(`core/drafting/src/purge.rs`), and what DXF needs (layer `0`,
`ByBlock`, `ByLayer`, `Continuous`, the styles named `Standard`). The
current layer and styles stay current when they stay, else `0` and
`Standard`. The header and units go with it (`$INSBASE` is the origin for
a block and objects); the layers' plot styles are the new file's
default. The entities' extended data and extension dictionaries go with
them, with what is under them (an application is registered only when
an entity written has its data); their annotative context data is made
again for the new file; objects owned by what does not go (the layouts,
the named object dictionary, plot styles) stay behind. The reactors of
the entities, the objects and the table entries keep only what is
written (a group's and an image definition's dictionary is the new
file's). A block reference moved to the origin has its
extent there. A dimension's
ties, a hatch's boundary sources and a leader's annotation keep only the
entities written (a hatch with none left is no longer associative). An
external reference stays when an entity shows it; with `folder` (the
design's folder, which the drawing's relative paths are against) its path
is written relative to the new file's folder where it can be
(`../plans/site.dxf`), else as the drawing stores it. The answer is the
export's, `layouts` 0.

**The command line.** **Write Block** (`wblock`, `W`) asks `Source`:
**Block**, **Objects** (the default) or **Entire drawing**. Block asks
`Block name` (the drawing's named blocks offered, no external
reference); Objects asks `Base point` (default `0,0`), then `Select
objects` (unless entities were selected when it started: it takes them,
noun-verb), then `Originals`: **Retain** (the default), **Convert to
block** (the objects become a block named after the file, a reference of
it where they were; a block of that name there already is refused at the
file step) or **Delete from drawing**. Then `File name and path`: a path
typed, relative to the design's folder (`base` of
`drafting_command_line`, as Attach External Reference takes it); `.dxf`
is added to a name without an extension, a `.dwg` or any other extension
is refused in words (Write Block writes DXF until a DWG writer exists).
A file of that name there asks `A file of that name is there. Replace
it` (**Yes**, **No**, No the default: No asks for another name). Then
`DXF version`: the drawing's own (the default) or R2000 to R2018. The
note says `Wrote piece.dxf.`, with `, and the objects are now the block piece` or
`, and the objects were deleted from the drawing`. Files are written only where
the caller gives `base` (the app does; an external client writes with
`drafting_export_dxf`); without it the file step is refused in words.
Convert to block and Delete from drawing are one undo step, `Write Block
in the model space of Drawing1`.

MCP's `model_export` passes `handles`, `sheet`, `base` and `space` with
`drafting` (`format` `dxf`); `mitcad-cli run` runs the command as any
other.

Code: `core/drafting/src/dxf/write/wblock.rs` (`wblock_drawing`,
`write_wblock`), `core/drafting/src/command/wblock_cmd.rs`,
`core/model-api/src/drafting_dxf.rs`, `core/mcp/src/export_plan.rs`.
Tests: `core/drafting/src/dxf/wblock_tests.rs`,
`core/drafting/src/dxf/wblock_read_back_tests.rs` (each
style, definition, scale, group, extended data and extension dictionary
in only when used; a block, a selection with a nested block and a hatch
and the entire drawing read back and compared with the source),
`core/model-tests/api/src/drafting_wblock_5223_tests.rs`,
`core/mcp/src/export_plan_tests.rs`, the UI test
`tools/ui-scripts/drafting-wblock.mitcad-ui`.

### Plot style tables and named plot styles

Plot style tables are made, edited and written, a drawing is converted
between color-dependent and named plot styles, layers and new entities
take named plot styles, and a sheet is shown as it plots ("Plotting"
above for the tables and a sheet's settings).

- A **color-dependent** table (`.ctb`) has a style for each of the 255
  index colors (`Color_1` to `Color_255`); none is added, renamed or
  deleted. A **named** table (`.stb`) has `Normal` first, which stays,
  then styles of its own. A new table's styles keep the object as it is.
- A style's properties: `description`; `color` (`"object"`, the
  object's own, or `"#rrggbb"`); `dither`, `grayscale`; `pen` (0
  automatic to 32) and `virtual_pen` (0 automatic to 255); `screening`
  (percent of the color's ink, 0 to 100); `linetype` (`"object"` or a
  fixed one, 0 to 30); `adaptive`; `lineweight` (`"object"` or more than
  0 and at most 10 mm); `line_end` (`butt`, `square`, `round`,
  `diamond`, `object`); `line_join` (`miter`, `bevel`, `round`,
  `diamond`, `object`); `fill` (`solid`, `checkerboard`, `crosshatch`,
  `diamonds`, `horizontal_bars`, `slant_left`, `slant_right`,
  `square_dots`, `vertical_bars`, `object`).
- A table is written as a `.ctb` or `.stb` file compressed as other
  programs write them (the format's first line, `pmzlibcodec`, the
  table's text in the Windows Latin code page as a zlib stream), and the
  reader reads every property back (`core/drafting/src/plot/write.rs`).
- A drawing's **plot style mode** is the header's `$PSTYLEMODE` (1
  color-dependent, a new drawing's; 0 named). In a named drawing a layer
  and an entity name a plot style through the drawing's plot style name
  dictionary (`ACAD_PLOTSTYLENAME`, made with `Normal` its default when
  the drawing has none); a layer without one, and an entity by layer,
  plot with their layer's style, else `Normal`. New entities take the
  current plot style (`$CEPSNTYPE` and `$CEPSNID`: by layer, by block or
  a name).
- A sheet with `display_plot_styles` is drawn on the screen with its
  table's pens, as it plots (`drafting_view`).
- DXF: the header writes the mode and the current plot style; layers
  and entities their named styles (390); each sheet's layout its plot
  style table (7) and its flags (70: 2 shown with plot styles, 32 plot
  with plot styles, 64 scale line weights, 128 plot line weights); the
  dictionary and its placeholders (`ACDBPLACEHOLDER`) are written with
  their classes. Each is read back.

#### `drafting_plot_style_table`: tables made, edited and saved

```json
{"cmd": "drafting_plot_style_table", "drawing": "D1",
 "create": {"name": "Office", "kind": "named", "description": "Office pens"},
 "edit": {"add": ["Thick"], "styles": [{"style": "Thick", "color": "#000000", "lineweight": 0.7}]},
 "save": "/plot styles/Office.stb"}
```

Besides `path` and `remove` ("Plotting" above), in this order, as one
undo step:

- `create`: a new table, `name` (its file name, `.ctb` or `.stb` added
  as its kind; no folders), `kind` (`color` or `named`), `description`.
  Refused for a name the drawing has a table of already.
- `table` and `edit`: the table edited, by file name (the one made when
  left out): the drawing's own, or MitCad's (`monochrome.ctb`,
  `grayscale.ctb`) edited as the drawing's copy. `edit` changes, in this
  order, its `description`, the named styles to `delete`, to `rename`
  (`{"from", "to"}`) and to `add`, then `styles`: each a `style` (a named
  table's by name; a color-dependent table's by its color, 1 to 255, or
  its name) with the properties it sets. What is wrong is refused in
  words and nothing changes.
- `sheet` (from 0): a sheet that plots with the table loaded (`path`) or
  made (`create`), in the same undo step (the sheet panel's Load…).
- `save`: a file the table (`table`, or the one made) is written to, a
  `.ctb` for a color-dependent table and a `.stb` for a named one, after
  the change. A table of MitCad's own is written as it is.
- Answer: `drawing`, `loaded`, `removed`, `created`, `edited` (the table
  with every style's properties, as `drafting_plot_setup`'s `table`),
  `tables`; with `sheet`, `sheet`, `settings` (as `drafting_page_setup`
  answers them) and `warnings`; with `save`, `saved`.
- MCP refuses `path` and `save` (files are the user's).

#### `drafting_plot_style_mode`

```json
{"cmd": "drafting_plot_style_mode", "drawing": "D1", "mode": "named", "table": "monochrome.ctb"}
```

- `mode` `named`: through the color-dependent table `table` (required),
  whose colors become named styles in a named table of its name's stem
  (`monochrome.stb`) that the drawing gets; each layer and each entity
  of a color of its own (a true color by its nearest index) takes the
  style of its color, and the sheets plotting with a color-dependent
  table take the named one.
- `mode` `color`: every layer's and entity's named style dropped (by
  layer again), the current plot style by layer, and the sheets
  plotting with a named table take `table` (a `.ctb`; none when left
  out).
- Refused, in words, for a drawing in the mode already. One undo step.
  Answer: `drawing`, `color_dependent`, `table` (the named table made),
  `layers`, `entities`, `sheets` (how many changed), `tables`.

#### `drafting_current_plot_style`

```json
{"cmd": "drafting_current_plot_style", "drawing": "D1", "style": "Thick"}
```

- `style`: `ByLayer`, `ByBlock` or a named style (added to the drawing's
  names when it lacks it), the style new entities take. Refused in a
  color-dependent drawing. One undo step. Answer: `drawing`, `style`.

### The other commands and queries

- `drafting_edit_layer` `plot_style`: a layer's named style (added to
  the drawing's names when it lacks it), empty for none; refused in a
  color-dependent drawing. `drafting_layers` gives each layer's
  `plot_style` (empty for none) and the drawing's `color_dependent`.
- `drafting_page_setup` `display_plot_styles`: the sheet shown as it
  plots; in its answer's `settings` and in a page setup of the file.
- `drafting_plot_setup` gives besides "Plotting"'s fields
  `plot_styles` (the drawing's named plot styles), `current_plot_style`
  and, with `table` (a table by file name), `table` whole: `name`,
  `kind`, `description` and `styles`, each with every property; a
  color-dependent table's styles also `index_rgb`, their index color as
  `#rrggbb` (7, the ink, white), which `edit` does not take.
- The command line's **Convert Plot Styles** (`convertpstyles`, the
  established command's word): in a color-dependent drawing it asks for
  the color-dependent table whose colors become the named styles (the
  drawing's own, then MitCad's); in a named drawing it asks whether to
  convert it back, No by default. Its note says what it changed.

Code: `core/drafting/src/plot/edit.rs` (tables made and edited),
`plot/write.rs` (the writer), `plot/names.rs` (the names, the current
plot style and the mode), `core/drafting/src/command/plot_style_cmds.rs`
(Convert Plot Styles), `core/drafting/src/render.rs` (`display_view`),
`core/drafting/src/dxf/write/objects.rs` (the layouts' plot settings),
`core/model-api/src/drafting_plot.rs`, `drafting_layers.rs`. Tests:
`core/drafting/src/plot/tests_5225.rs` (a table created, edited, written
as `.ctb` and `.stb` and read back; a named table's styles added,
renamed and deleted; a drawing converted both ways; a layer's plot
style plotted; a sheet shown with its plot styles; the mode, names and
settings through DXF), `core/drafting/src/command/plot_style_cmds_tests.rs`,
`core/model-tests/api/src/drafting_plot_styles_5225_tests.rs` (with
`MITCAD_DXF_PROBE_DIR`, the named drawing's DXF files in every version
for the strict reader's probe).

### Recover of a damaged DXF or DWG file

`drafting_import_dxf` and `drafting_import_dwg` take `recover: true`
(default false): a damaged file is read as far as it can be read, then
Audit runs with its fixes (`drafting_audit` with `fix`), and the answer
adds `recovered`. The file itself is never written; the drawing is added
as without `recover` (one undo step, the file's name), and opening a
file with it makes a new design as File › Open does. A whole file reads
the same with it, `recovered.repairs` empty.

```json
{"cmd": "drafting_import_dxf", "path": "plan.dxf", "recover": true}
```

What is mended (`mitcad_drafting::recover`):

- **A DXF file** (`dxf/recover.rs`): lines that are no group (no group
  code, a code out of range, a code without its value) are skipped, and
  reading goes on at the next `0` line followed by a record's name; a
  section, table or block definition that breaks off (the next one
  starts, the file ends) is closed where it breaks, and the entry the
  file's end cuts short is left out; groups outside any section and
  ends with nothing to end are left out; a missing header or tables
  section, and a missing `EOF`, are made. A binary DXF file is refused
  as without `recover`.
- **A DWG file** (`mitcad_dwg::recover`): R13 to R2000, a section past
  the end of the file is read up to it; R2004 on, a page whose data
  checksum fails, or whose data ends early or stops decoding, is read as
  far as it decodes, a page not found is skipped, and when the page or
  section map cannot be read (a file cut short loses them) the data
  pages are found by a scan of the file and the sections told apart by
  their content; the object map's runs are read up to their faults (the
  entries after one skipped and counted), objects whose own CRC fails
  are left out, and the objects' bytes are walked object by object so
  that objects the map lost are found again. R2007: the
  file header, the page map and the section map are read from the first
  of their copies that holds; a page whose checksum or CRC fails, or
  whose data ends early or stops decoding, is read as far as it decodes,
  a page not in the page map or past the end of the file is skipped, and
  when the section map cannot be read (a file cut short loses it) the
  pages the page map lists are decoded one by one and the sections told
  apart by their content. A file whose page map cannot be read is
  refused: `its page map could not be read`.

`recovered`:

| Key | Value |
| --- | --- |
| `entities` | The entities read (block definitions' included). |
| `repairs` | One entry per kind of repair made: `kind`, `count` and `text` (the count in words). DXF: `lines_skipped`, `sections_closed`, `tables_closed`, `blocks_closed`, `entries_cut`, `groups_left_out`, `sections_made`, `end_made`; DWG: `cut_short`, `pages_scanned`, `pages_skipped`, `pages_cut`, `checksums_failed`, `sections_cut`, `sections_missing`, `map_runs_damaged`, `map_entries_skipped`, `objects_damaged`, `objects_found`, `objects_not_read`. |
| `summary` | What was recovered in words: `Recovered 42 entities: 1 line that is no DXF group skipped, 1 section closed where it broke off, … Audit found no defects.` No line, handle or offset. |
| `details` | Where each fault was (lines, sections, pages, offsets, handles), at most 200, for the log and agents; never shown to a person. |
| `audit` | Audit's findings as `drafting_audit` answers them, `fixed` true. |

Refused, in words and nothing added, when nothing of a drawing can be
found: `none of its lines are DXF groups`, `no section of a DXF drawing
could be found in it`, `none of the drawing's data pages could be
found`, `none of the drawing's objects could be found`, or a file that is
no drawing of a version the reader reads.

MCP refuses both commands as file IO (`ApiClass::FileIo`), with
`recover` as without it.

**The command line's Recover** (`recover`) asks *Drawing
file to recover* (a text: a `.dxf` or `.dwg` file that is there, a
relative path against the design's folder, `drafting_command_line`'s
`base`), changes no drawing and reads no file: the response's `recover`
(`{"path": <absolute path>}`) asks the app to open the file with
`recover`. Another file, or one not there, is refused in words and asked
again; without `base` (an agent's command line) it is refused as the
external reference commands are: *Recover reads a drawing file, which
this command line cannot open here.*

`mitcad-cli convert <file.dxf|file.dwg> <out.mitcad|out.pdf|out.svg>
--recover` does the same without a window: the summary on standard
output, each detail on standard error (`recovered: …`).

**Autosave.** A design's autosave (`to_json`, the app's
`MainWindowAutosave.cpp`) holds each drawing's 2D drafting inline (its
chunks' entities, the objects kept from its file, its constraints), also
for a design of a project whose save wrote them as chunk files, and a
design read back from it (`load_document`) has them, the edits made
after the last save included.

Code: `core/drafting/src/recover.rs`, `core/drafting/src/dxf/recover.rs`,
`core/drafting/src/command/recover_cmd.rs`, `core/dwg/src/recover.rs`,
`core/dwg/src/lz.rs` (`decompress_partial`),
`core/model-api/src/drafting_dxf.rs`,
`core/model-api/src/drafting_dwg.rs`, `tools/cli/drafting.cpp`. Tests:
`core/drafting/src/dxf/recover_tests.rs`,
`core/drafting/src/command/recover_cmd_tests.rs`,
`core/dwg/src/recover_tests.rs`,
`core/model-tests/api/src/drafting_recover_5229_tests.rs` (a cut DXF
and DWG file refused then recovered, a whole file, one beyond recovery,
MCP's refusal, the command line, the autosave's form of a drawing of
5 000 entities with an edit after the last save),
`cli.drafting_recover`.

### Dynamic block grips, versions and constraints

Adds to "Dynamic block values":

- **Every version.** A dynamic block's nodes are read in the frame of
  the version the drawing keeps them in (its `$ACADVER`, R2010 for a
  drawing without one): R2004 and R2007 (their texts inline before
  R2007), R2010, R2013 and R2018. The nodes' data is the same in every
  version; `drafting_dynamic_blocks` lists the same parameters and
  actions whichever version the file is of. A drawing of R2000 or before
  has none to read (`read` false).
- **`drafting_dynamic_blocks`**: a flip parameter gives `label_at`, its
  label's point in the block's coordinates (where its grip is).
- **Stretch frames and scales.** A stretch frame of more than two
  corners is a polygon: what lies in it or on its edges stretches. A
  scale by an XY parameter takes the ratio of its diagonal
  (`scale_type` 0), of its horizontal distance (1) or of its vertical
  one (2), the same in both directions.
- **Constraint values.** `drafting_set_dynamic_value` sets a horizontal
  or vertical constraint parameter when its block's constraint group
  (the format's constraint objects as "2D drafting: the format's
  constraints" reads them) names it as a distance's
  dimension and holds only what MitCad's constraints take: the
  distance is set to the value, every other dimensional constraint keeps
  what the entities measure, and the drafting solver moves the block's
  entities; the reference's `values` then give it `settable` true. A
  group MitCad does not read (a rigid set, an entity moved off where the
  group has it, a kind with no MitCad form) leaves the parameter refused
  as before; a value the constraints cannot give is refused
  (`The block's constraints cannot give “H” this value.`), nothing
  changed. A value outside the parameter's list is refused as any
  distance's.
- **`drafting_selection`**: for a selected dynamic block reference its
  own grips follow its other grips, each with `handle`, `at` (in the
  space), `kind` `dynamic`, `shape` (`square` a base point away from the
  insertion point, `arrow_pair` a linear, XY or constraint distance,
  `arrow` a flip, `triangle` a lookup or visibility parameter),
  `parameter` (its name), `label` and `direction` (where an arrow points,
  a unit vector of the space). Only parameters the reference can set
  have grips (no grips for the parameters of a visibility state it does
  not show); a distance's grip sits at the parameter's end (and at its
  base too when a change is taken from its middle), as the reference's
  values build them.
- **On the command line**, Grip Edit (`grip_edit`) at a dynamic grip
  sets the value instead of editing the entity: a distance's grip asks
  `Stretch to point` and sets the distance from the parameter's base to
  the point along the parameter (from its middle, doubled, when a change
  is taken from there; an XY parameter's two distances), snapped to the
  nearest listed value, else to the increment from the minimum and
  within the range; a flip's grip flips at once; a lookup's or
  visibility's grip offers the rows or states as options (the
  reference's the default). One undo step each (`Grip Edit in the model
  space of Drawing1`). Steps in `app/COMMANDS.md` ("2D drafting: dynamic
  block grips").

Not decoded yet: the point, polar, rotation and array parameters and
the rotate, polar stretch and array actions (no file MitCad may use
shows their layout); a block holding one of these actions is handled
as before: the values its actions would change are refused in words.

Code: `core/drafting/src/dynamic/versions.rs`,
`core/drafting/src/dynamic/grips.rs`,
`core/drafting/src/dynamic/values.rs`,
`core/drafting/src/dxf/native_constraints/block.rs`,
`core/drafting/src/command/grip.rs`,
`core/model-api/src/drafting_select.rs`. Tests:
`core/drafting/src/dynamic/values_tests.rs` (every version),
`core/drafting/src/dynamic/grips_tests.rs`,
`core/drafting/src/dynamic/constraint_tests.rs`,
`core/model-tests/api/src/drafting_dynamic_5230_tests.rs`, the UI test
`tools/ui-scripts/drafting-dynamic-grips.mitcad-ui`.

### References clipped, opened and edited

**Clipping.** A block reference or an external reference has a clip
boundary of its own: a rectangle (two corners) or a polygon (three or
more points whose sides do not cross), kept in the reference's block
coordinates, so that it moves, turns and scales with the reference
(Move, Rotate, Scale, grips, Copy, Array, Mirror, the clipboard). A
clipped reference shows only what lies inside its boundary (outside when
inverted): curves and hatches are cut at the boundary, a text in a font
is painted within it, a nested clipped reference is cut by its own
boundary first; on the screen, in the model space viewports of sheets,
in Plot to PDF and to a printer. The snaps, picks, window and crossing
selection and the reference's extent (the spatial index, Zoom Extents)
see only what is shown. Off shows the reference whole, its boundary
kept; delete takes the boundary out. A clip costs per reference drawn
and per tile, never a walk of every entity.

**Clip frame.** The drawing's `$XCLIPFRAME`: `hidden` (0, not shown),
`plotted` (1, shown and plotted) or `shown` (2, shown and not plotted: a
new drawing's). The frame is drawn on the reference's layer in its pen.
Read and written with the header of DXF and DWG files, a file's own value
kept.

**Files.** A DXF or DWG file's clips are read and applied (rectangle and
polygon, inverted, on or off): the reference's extension dictionary, its
filter dictionary `ACAD_FILTER` and the spatial filter `SPATIAL` with
the boundary, its display flag (DXF 71), the inverted flag as the
spatial filter's own extension dictionary records it
(`ACAD_INVERTEDCLIP_ROUNDTRIP`), and the two transforms the object
carries; clips set or changed here are written back in that form in
every DXF version the writer writes and by the DWG writer
(`mitcad-dwg` decodes and writes `SPATIAL_FILTER`). A file's front and
back clip planes are kept as read, not applied.

#### `drafting_clip_xref`

```json
{"cmd": "drafting_clip_xref", "drawing": "D1", "reference": "2A0", "boundary": [[0, 0], [40, 30]]}
{"cmd": "drafting_clip_xref", "drawing": "D1", "reference": "2A0", "boundary": [[0, 0], [50, 0], [25, 30]], "invert": true}
{"cmd": "drafting_clip_xref", "drawing": "D1", "reference": "2A0", "on": false}
{"cmd": "drafting_clip_xref", "drawing": "D1", "reference": "2A0", "delete": true}
```

`reference`: a block reference or an external reference by its handle,
in the model space or a sheet's paper space (`sheet`). `boundary`, in
the space's coordinates: two points are a rectangle's corners, three or
more a polygon; it replaces an old boundary; `invert` keeps what lies
outside it. Without a boundary: `on` turns clipping on or off, `invert`
inverts the reference's own boundary, `delete` takes it out,
`generate_polyline` draws it as a closed polyline on the current layer
(its handle is `polyline`). Refused in words: a boundary enclosing
nothing or whose sides cross (`The clip boundary's sides cross each
other.`), a reference without a boundary for `on`, `invert` and
`generate_polyline` (`The reference has no clip boundary.`), an entity
that is no block reference. One undo step. Result: `drawing`,
`reference`, `clip` (`boundary` in the block's coordinates, `inverted`,
`on`, the kept `front` and `back`; null without one), `polyline`.

#### `drafting_set_clip_frame`

```json
{"cmd": "drafting_set_clip_frame", "drawing": "D1", "frame": "plotted"}
```

The drawing's clip frame (`hidden`, `plotted` or `shown`), one undo
step. The command line's Clip Frame (`XCLIPFRAME`) sets it by its number.

**Open Reference.** The command line's Open Reference (`XOPEN`, and
External References › Open by name) answers `open`: the absolute path of
the reference's file (a nested reference's own file, picked as Edit
Reference picks one), which the app opens in a tab of its own as File ›
Open opens a `.dxf` or `.dwg` file (a tab opened from it already comes
forward). Refused in words when the file is not found (`The drawing
file of site, plans/site.dxf, is not found.`) or is no drawing file.

#### `drafting_xref_file`

```json
{"query": "drafting_xref_file", "drawing": "D1", "reference": "2A0", "base": "C:/projects/house"}
{"query": "drafting_xref_file", "drawing": "D1", "xref": "site", "base": "C:/projects/house"}
```

The `file` Open Reference opens: of a reference picked (`reference`,
`nested` handles under it outermost first, `sheet`) or of an external
reference by name (`xref`), resolved against `base`. File IO.

**Edit in place.** An external reference opens for editing where it
shows, as Edit Block opens a block: the reference picked is hidden and
its block's entities are copied into the space as the working set, which
every drafting command works on; what is drawn meanwhile belongs to the
reference. A nested reference is reached through the references holding
it (`nested`; on the command line the reference under the point or one
nested under it, the outermost the default). While it is open the rest
of the drawing is **locked**: drawn faded and snapped to, but not
selected, changed or erased by any command (a command given only such
entities, and any edit through JSON that changes or erases one, is
refused in words: `The drawing is locked while an external reference is
edited in place: only the reference's entities can be selected and
changed until Close Reference.`); attaching, reloading, binding and
detaching references, Edit Block and Purge are refused until it closes.
Other references of the same file are faded with the drawing and follow
on Save. Edit Block on an external reference is refused in words naming
Edit Reference.

The edit is refused in words before anything opens, naming the reference
and its path as stored: its file not found; read-only, or its folder not
writable; changed on disk since the reference was loaded (`… changed since
the reference was loaded. Reload it first.`; the reference keeps the
SHA-256 of the file it was loaded from); open in a tab of the app with
changes not saved (the app gives those files, `unsaved`); of a format or
DWG version MitCad does not write back.

**Save back.** Close Reference's Save maps the working set back into
the referenced drawing's coordinates (through the reference's placement,
its base point and the unit scale, the inverse of loading), names its
dependent entries as the file does (`site|Walls` is `Walls`), adds an
entry of this drawing a new entity uses (a layer, a line type, a style)
to the file under its own name, and puts it into the drawing read from
the file again: an entity not changed stays as the file has it, a
changed one keeps its handle, a new one is added, an erased one goes.
The file is written in its own format and version (the DXF writer or the
DWG writer), its layouts, paper spaces, objects and
header as read; its previous content is kept beside it as `<name>.bak`
(`site.dxf`'s `site.bak`). Then every reference of that file in the
drawing, nested ones too, is loaded again from it. A nested reference
edited through its parent is written to its own file. Discard writes
nothing.

**Undo.** Edit Reference and Close Reference are one undo step each.
Undoing a Save opens the edit again in the drawing but does not unwrite
the file: the `.bak` keeps its previous content. The edit's state is kept
with the drawing (`BlockEdit`'s `xref`), so a design saved during an
edit opens with it.

#### `drafting_edit_xref`

```json
{"cmd": "drafting_edit_xref", "drawing": "D1", "reference": "2A0", "base": "C:/projects/house"}
{"cmd": "drafting_edit_xref", "drawing": "D1", "reference": "2A0", "nested": ["2B4"], "base": "C:/projects/house"}
```

Opens the external reference `reference` (or the last of `nested` under
it) for editing in place, one undo step. With `base` (file IO) its file
is checked first as above and the file's handles are paired with the
working set; without it (as MCP opens it) nothing is read and the file
is checked when it is saved. `unsaved`: drawing files open in the app
with changes not saved. Result: `drawing`, `editing` (`block`, `name`,
`path`, `reference`, `working`). `drafting_xrefs` and `drafting_blocks`
(`editing.xref`, the path) give a running reference edit.

#### `drafting_close_xref_edit`

```json
{"cmd": "drafting_close_xref_edit", "drawing": "D1", "base": "C:/projects/house"}
{"cmd": "drafting_close_xref_edit", "drawing": "D1", "save": false}
{"cmd": "drafting_close_xref_edit", "drawing": "D1", "base": "C:/projects/house", "leave_out_bodies": true}
```

Closes the reference edited in place, one undo step: `save` (the
default; file IO, `base` needed) writes it back as above, `false`
discards it. Refused in words when no reference is edited, or when the
file cannot be written (the edit stays open). Result: `drawing`, `saved`
(null when discarded; else `name`, `file`, `backup`, `changed`,
`added`, `erased`, `reloaded`, and `bodies_left_out` when any were). The
3D bodies of a `.dwg` go back into it unchanged; when one cannot, Save is
refused, nothing is written and the message names them, unless
`leave_out_bodies` (default false) says to save without them.

`drafting_xrefs` adds, for each external reference, `writable` (its file
and folder) and `references` (each reference of it in the spaces:
`handle`, `paper` (a paper space's key, null for the model space),
`clip`), and for the drawing `clip_frame` and `editing` (as above, null
when no reference is edited). The command line's `drafting_command_line`
takes `unsaved` too, for Edit Reference.

**MCP and the CLI.** MCP may clip, set the clip frame and open and
discard an edit (without `base`); Save, an edit opened with `base` and
`drafting_xref_file` read or write files, which MCP refuses by their
class (`classes.rs`, `command_class_with`). The app does them, and so
does `mitcad-cli run --open design.mitcad --save …` with a command
script whose lines give `base`.

Code: `core/drafting/src/xref/clip.rs` (with `clip/dxf.rs`,
`dxf/write/clips.rs`), `core/drafting/src/xref/edit.rs`,
`core/drafting/src/command/xref_edit_cmds.rs`, `render.rs`,
`snap/points.rs`, `core/dwg/src/to_dxf/objects.rs`,
`core/dwg/src/from_dxf/objects.rs`, `core/dwg/src/header.rs`,
`core/model-api/src/drafting_xref_edit.rs`. Tests:
`core/drafting/src/xref/clip/tests.rs`,
`core/drafting/src/xref/edit/tests.rs`,
`core/drafting/src/command/xref_edit_cmds_tests.rs`,
`core/dwg/src/from_dxf/tests.rs`,
`core/model-tests/api/src/drafting_xref_edit_5215_tests.rs`, the UI test
`tools/ui-scripts/drafting-xref-clip-edit.mitcad-ui`.

### Drafting named views

A drawing's **named views** are saved windows of its model space or of a
sheet's paper space: a name, the space, the window's middle, height and
width in the space's coordinates (the drawing's unit in the model space,
paper millimetres on a sheet), the view's twist where the file has one,
the UCS saved with it, the layer state restored with it (by name), a
category and a description. The model space's **active view** is the
window the Model tab opens on.

#### `drafting_named_view`

- `drafting_named_view` `{drawing, name, sheet?, center?, height?,
  width?, window?, twist?, category?, description?, layer_state?,
  rename?, delete?}`, one undo step: with `center` and `height` (`width`
  the height when left out) or `window` (two opposite corners) it saves
  that window under the name, of the model space, or with `sheet` (from
  0) of that sheet's paper space; a view of that name (any case) is
  saved again, keeping its handle, its details, its UCS and the groups it
  was read with (its twist too unless `twist` is given). Without a
  window it changes the view of that name: `rename`, `category`,
  `description`, `layer_state`; `delete` removes it. Answers the view as
  the query does (`deleted` with its name for a deletion). Refused in
  words: a name DXF's tables do not take (empty, over 255 letters, one of
  `< > / \ " : ; ? * | , =` or backquote), a name another view has, the
  name of a 3D view the file keeps, both a window and a middle, a window
  of no size, a detail over 255 letters or of more than one line, a view
  that is not there.

#### `drafting_named_views`

- The query `drafting_named_views` `{drawing}` answers `views` (each
  `name`, `handle`, `space` `model` or `paper`, `sheet` of a paper space
  view, `center`, `height`, `width`, `window` as its two corners,
  `twist` in radians, `ucs` with `origin` and `angle`, and `category`,
  `description` and `layer_state` where set) and `active` (the active
  view's window as a view's, `null` for the extents). For example
  `{"query": "drafting_named_views", "drawing": "D1"}`.
- **Restoring** a view is the application's: it shows the window the
  query gives on the view's own space. The command line's **View**
  (`view`, alias `V`) asks for *?* (a report of the views, a group each),
  *Delete*, *Restore*, *Save* or *Window*, the names offered from the
  drawing's views: *Save* saves the window shown (`drafting_command_line`
  takes it as `shown`, two corners in the space's coordinates; without
  it *Save* is refused with a hint to use *Window*), *Window* a name and
  two corners, both with the place's UCS and refused in a viewport;
  *Restore* changes nothing in the drawing and answers the view change
  `{"change": "restore", "name", "paper"?, "min", "max", "sheet"?}`
  (`sheet` the paper space's sheet), which the application shows as
  Zoom's window, switching to the view's Model tab or sheet; Zoom
  Previous gives the view before it back.
- `drafting_export_dxf` takes `active_view` (two corners in the model
  space): written as the file's active view, the drawing unchanged.

**DXF and DWG.** A `VIEW` record is read as a named view when it looks
straight down the z axis (11 to 31), is not a perspective view (71's bit
1) and its UCS, where it has one (72, 110 to 132), lies in the drawing's
plane: its middle (10, 20) is in display coordinates from its target
(12, 22), turned by its twist (50); 70's bit 1 marks a paper space view,
whose numbers are in the drawing's unit. Another view (a 3D one) is kept
as the file has it. The record's other groups are kept and written back
in its order; which sheet a paper space view is of (by its layout's name),
its category, description and layer state are MitCad's extended data
`MITCAD_VIEW` (`SHEET`, `CATEGORY`, `DESCRIPTION`, `LAYER_STATE`); a paper
space view without it is the active layout's. The views are written in
every DXF version the writer writes, the groups R2007 brought left out of
an older version. The active view is read from the first `*ACTIVE`
viewport (12, 22 from 17, 27 turned by 51; 40 its height, 41 its aspect)
and written over it. A `.dwg` file's views come through the same reader:
`mitcad-dwg` decodes the view records (from R2000 with their UCS, from
R2007 their lighting, background, visual style and sun) into these groups;
a record whose data it does not know is left out as before. Writing the
view table into a `.dwg` is the DWG writer's.

Saved form: `tables.views` (each `handle`, `name`, `paper` for a paper
space view, `window` with `center`, `height`, `width`, `twist`, `ucs`,
`layer_state`, `category`, `description`, `groups` as read) and
`tables.active_view`, both left out while empty: an older drawing loads
as it was.

Code: `core/drafting/src/named_views.rs`,
`core/drafting/src/command/named_view_cmd.rs`,
`core/drafting/src/dxf/read.rs` (`view_entry`),
`core/drafting/src/dxf/write/tables.rs`,
`core/dwg/src/to_dxf/tables.rs` (`view`),
`core/model-api/src/drafting_views.rs`,
`core/model-api/src/drafting_line.rs` (`shown`),
`core/model-api/src/drafting_dxf.rs` (`active_view`). Tests:
`core/drafting/src/named_views/tests.rs`,
`core/drafting/src/command/named_view_cmd_tests.rs`,
`core/dwg/src/to_dxf/tests.rs` (`named_views_convert_in_every_version`),
`core/model-tests/api/src/drafting_named_views_5226_tests.rs` (with
`MITCAD_DXF_PROBE_DIR` set, its r2000 and r2018 files of a model space
view and a layout's view are kept under `5226/`, named in
`5226/manifest.tsv`, for a strict reader's probe), the UI test
`tools/ui-scripts/drafting-named-views.mitcad-ui`.

### A DWG reference saved back

`drafting_edit_xref` (and Edit Reference on the command line) also refuses
a `.dwg` reference whose drawing holds 2D content the DWG writer leaves
out (a region whose body MitCad could not read and the file's version
keeps in another form, a multileader style in an R2004 file): the drawing as read is written as Save would
write it, and when anything is left out the edit does not open, the
message naming the reference, its path as stored and what would be lost
in words (`site cannot be edited in place: its drawing file site.dwg
holds 1 region, which MitCad's DWG writer
leaves out, so saving it back would lose them.`). Multileaders are written
back in every version that has them. A reference with a table, of a `.dwg`
or a `.dxf` file, is not edited in place: the table is drawn by a block of
its file (`A block's table cannot be placed out of its block.`).

`drafting_close_xref_edit` with `save` makes a `.dwg` file's bytes before
anything is written; when the writer leaves anything out after all (a
region without a shape), Save is refused in words (`site was not
saved: …`), neither the file nor its `.bak` is written and the edit stays
open. A `.dxf` reference is refused before the edit opens when it holds
regions MitCad could not read whose body the file's version keeps in
another form (`site cannot be edited in place: its drawing
file site.dxf holds 1 region that could not be read, which saving it back
would lose.`); any other is written as before.

**3D bodies.** The solids, bodies, surfaces, meshes and 3D faces of a
`.dwg` that holds 2D and 3D content are not part of the edit; Save puts
each back into the file as it was stored, byte for byte, at its place in
the draw order (in a file of R2000, whose entities name their neighbours,
with those of its place). One that cannot go back unchanged (its body is
not in the file's data, a layer or another object it needs is gone, it
could not be read) is left out only when the person says so: Close
Reference on the command line says which (`site was not saved: its
drawing file site.dwg holds 3D content that cannot be put back unchanged
(1 3D solid). Nothing was written.`) and asks *Save without this 3D
content*, *No* the default, which leaves the edit open;
`drafting_close_xref_edit` is refused with the same words unless
`leave_out_bodies` is true.

Code: `core/drafting/src/xref/edit.rs` (`check_dwg_whole`,
`dwg_bytes_whole`, `left_out_in_words`, `close_edit_or_ask`),
`core/dwg/src/bodies.rs`, `core/dwg/src/from_dxf/bodies.rs`. Tests:
`core/drafting/src/xref/edit/tests.rs` (an R2000 and an R2018 `.dwg`
reference saved back; one the writer would not write whole refused before
the edit opens; a region without a shape drawn in the edit refusing Save;
a mixed drawing's 3D bodies unchanged; Save asking),
`core/drafting/src/command/xref_edit_cmds_tests.rs`,
`core/model-tests/api/src/drafting_xref_edit_5215_tests.rs`,
`core/dwg/src/from_dxf/bodies_tests.rs`.

### Picks on a clipped reference

A block reference is found by the area its block takes: a click within
it (or within the pick aperture of its side) picks it, a window takes it
when that area lies inside the window, a crossing when the window meets
it. A clipped reference is found by the part of that area its boundary
shows: within a rectangular or polygonal boundary, outside an inverted
one; a click in the hidden part does not pick it, a crossing only over
the hidden part does not take it, and a window takes it when what it
shows lies inside, whatever the boundary's box. Its extent (the spatial
index, Zoom Extents, the model space views fitted on sheets) is the
extent of what it shows; each copy of a clipped array is found by its
own shown part. A reference whose clip shows nothing is found at its
insertion point. No command or answer changes: `drafting_select`'s
clicks, windows and crossings and the commands that pick take this.

Code: `core/drafting/src/xref/clip/area.rs`, `outline.rs`
(`Spatial for Entity`), `tables.rs` (`clip_area`,
`insert_extent_clipped`), `space.rs` (`Drafting::place`). Tests:
`core/drafting/src/xref/clip/area/tests.rs`.

### Unreadable regions in the import's notes

A region whose body MitCad cannot read (a damaged body, or one in a form
the reader does not take; "Drafting regions" above) is kept as the
file has it, drawn as nothing and written back as stored in the versions
that keep a region's body in the same place (R2000 to R2010, or R2013 and
later; else it is left out and noted). `drafting_import_dxf`
and `drafting_import_dwg` count such regions (in the model space, the
paper spaces and the blocks) in words, without their handles:
the DXF import among its `warnings`, the DWG import among its `notes`
(*3 regions could not be read: they are kept as stored and not drawn*;
*1 region could not be read: it is kept as stored and not drawn*). Both
answers add `unread_regions`: `count`, `note` (the same words, null for
none) and `handles` (the regions' handles in the drawing, for agents and
the log). The application shows the note in the status when a `.dxf`
opens (a `.dwg`'s notes are among the import's warnings) and logs
`Opened <file>: <n> regions not read, kept as stored and not drawn:
<handles>`. Recover (`recover: true`) counts them the same way.

Code: `core/drafting/src/dxf/read.rs` (`DxfRead::unread_regions`),
`core/drafting/src/dxf/mod.rs` (`unread_regions_note`),
`core/model-api/src/drafting_dxf.rs` (`unread_regions_json`),
`core/model-api/src/drafting_dwg.rs`, `app/files/MainWindowFiles.cpp`.
Tests: `core/drafting/src/region/tests.rs` (a file with a region that
reads, one whose body is cut off and one that is no body: the two
counted by their handles, the note in words, both written back as
stored and counted again when read back),
`core/model-tests/api/src/drafting_unread_regions_5317_tests.rs` (the
import's answer: the note among the warnings, `unread_regions`).

### Spline fit type and segments typed

**Variable** (`SET`) and the name typed alone set Edit Polyline's spline
fit variables, each with its value as the default:

- `SPLINETYPE`: 5 (a quadratic B-spline) or 6 (cubic, a new drawing's).
  Another value is refused with `SPLINETYPE is 5 (quadratic) or 6
  (cubic).`
- `SPLINESEGS`: the points a spline fit puts on each frame segment, a
  whole number from -32768 to 32767 other than 0 (8 in a new drawing).
  A negative value is kept and written as typed; Spline puts its size of
  points on a segment (1024 at most). Another value is refused with
  `SPLINESEGS is the points a spline fit puts on a frame segment: a whole
  number from -32768 to 32767, not 0.`

Both are the drawing's `$SPLINETYPE` and `$SPLINESEGS` (group 70), the
ones `drafting_edit_polyline`'s `spline` keeps: the next Edit Polyline ›
*Spline* (the command line's or `drafting_edit_polyline` without
`spline_type` and `segments`) takes them. DXF writes and reads them with
the header; DWG writes them in its header variables (a new drawing's 8
and 6 when the drawing has none) and the DWG reader reads them back,
giving them to the drawing when they differ from those.

Code: `core/drafting/src/variables.rs`, `core/drafting/src/pedit.rs`,
`core/dwg/src/header.rs`, `core/dwg/src/to_dxf/mod.rs`,
`core/dwg/src/from_dxf/mod.rs`, `core/dwg/src/write.rs`. Tests:
`core/drafting/src/variables_tests.rs`.

## 2D drafting: a long multiline text panned

A multiline text is laid out once per change, not per view: its layout
is kept by what it depends on (its text and every field of it, its
style's font metrics and look; `mitcad_drafting::text::cache`,
`laid_mtext`), shared by the renderer and the text's box (picks, the
spatial index). A view that asks again for a text it drew before (a pan
past the window it holds, another pixel size, an edit of another entity
of the text's chunk, another drawing's view of the same text) takes the
kept layout; a text changed in any field is laid out once more. The kept
layouts are bounded (about 32 MB, the least recently used half dropped
past it).

`drafting_view` leaves a text's runs that lie wholly outside the window
(their box grown by their height and slant) out of its tile, so a long
text's tile holds what the window shows of it; a text that meets the
window keeps every run that meets it.

- The `drafting_view` answer carries `laid_out`: how many multiline
  texts it laid out (those found kept not counted); a view that only
  draws texts drawn before answers 0. `layouts_made` counts them on the
  calling thread.

Code: `core/drafting/src/text/cache.rs`,
`core/drafting/src/render/annotation.rs` (`mtext_into`, `masked_mtext`,
`run_outside`), `core/drafting/src/outline.rs` (`mtext_box`),
`core/model-api/src/drafting_view.rs`. Tests:
`core/drafting/src/render/text_pan_tests.rs` (a text of 1 000 paragraphs,
a numbered list with a right and a decimal tab stop and a stacked
fraction in each: laid out once for a view and eight pans down it, once
more after an edit; a view of its first lines holding their runs only).

### 2D drafting: a dynamic block's unread parameters

Adds to "Dynamic block values":
`drafting_set_dynamic_value` (and **Dynamic Value**, Grip Edit) naming a
parameter node the block holds but MitCad does not decode (by its name,
any case) refuses it by that name instead of as a parameter the block
has not, nothing changed: an aligned, linear, angular, radial or
diametric constraint parameter as
`The block's constraints drive “D1” in a form MitCad does not read: it is not set.`,
any other (a rotation, point, polar or array parameter, a node whose
data did not read in its layout) as
`MitCad does not read the block's parameter “Turn”: it is not set.`
A name no node has is refused as before
(`The block has no parameter “Depth”.`). `drafting_dynamic_blocks`
still lists such nodes in `nodes` and counts their classes in `kept`.

Only the horizontal and vertical constraint parameters are decoded and
solved: no file MitCad may use holds a node of the other kinds or a
block properties table (`core/drafting/README.md`, "Dynamic blocks").

Code: `core/drafting/src/dynamic/values.rs` (`not_named`). Test:
`core/drafting/src/dynamic/constraint_tests.rs`
(`a_parameter_held_but_not_read_is_refused_by_its_name`).

### 2D drafting: dimensions on a polyline's arc

Adds to "Dimensions and dimension styles" and to a
polyline's segments: **Radius** (`dim_radius`),
**Diameter** (`dim_diameter`) and **Arc Length** (`dim_arc`) take a
polyline's arc segment (a vertex's bulge) picked as they take an arc: the
segment nearest to where it was picked. Their first prompts are
`Arc, circle or polyline's arc segment` and
`Arc or polyline's arc segment`; a straight segment picked is refused as
`Pick an arc, a circle or a polyline's arc segment.` and
`Pick an arc or a polyline's arc segment.`.

Each is tied to the segment (`links`, `at`):

- Radius: its center (10) `{"segment_center": i}`, its point on the arc
  (15) `{"segment_on_curve": [i, angle]}` (the angle from the arc's
  center, kept when the radius changes).
- Diameter: both its points on the arc (15 and 10) as
  `{"segment_on_curve": [i, angle]}`.
- Arc Length: its ends (13, 14) the segment's vertices
  `{"vertex": i}`, counter-clockwise (a segment of a negative bulge from
  its end vertex), its center (15) `{"segment_center": i}`.

The dimension follows the polyline moved, stretched or edited by its
grips: a vertex moved with the bulge kept changes the arc's center and
radius, and the dimension measures it again. A tie whose segment is no
longer an arc (its bulge made 0) or no longer there is let go. A point
snapped to an arc segment's center ties to it too. A radius or diameter
on an arc segment converts into a dimensional constraint on that segment
(`drafting_convert_dimensions`: a Radius or Diameter constraint on the
polyline's `segment`).

Code: `core/drafting/src/command/dim_cmds.rs` (`Round`, `round_of`),
`core/drafting/src/dimension/follow.rs` (`anchor_point`,
`on_segment_curve`), `core/drafting/src/pedit.rs` (`segment_arc`),
`core/drafting/src/entity.rs` (`LinkAt::SegmentCenter`,
`LinkAt::SegmentOnCurve`), `core/drafting/src/constraint/build.rs`
(`dimension_refs`). Tests: `core/drafting/src/command/dim_cmds_tests.rs`
(`a_polylines_arc_segment_takes_radius_diameter_and_arc_length`,
`a_clockwise_arc_segment_is_measured_and_converted`).

## 2D drafting: a dimension's pick area

A dimension took the clicks meant for the geometry under it: it was
found anywhere in the box round its points, which covers the side it
measures, and drawn after the side it won the tie, so Angular picked on
a box side that had a dimension took the dimension and refused it.

- **A step that asks for an entity of some types names them.** The
  prompt of the command line's response has `types` (DXF types) at an
  `entity` step that takes only those: Linear's and Aligned's object
  `["LINE", "ARC", "LWPOLYLINE"]`, Angular's first pick `["ARC",
  "CIRCLE", "LINE", "LWPOLYLINE"]` and its second line `["LINE",
  "LWPOLYLINE"]`, Radius's and Diameter's `["ARC", "CIRCLE",
  "LWPOLYLINE"]` and Arc Length's `["ARC", "LWPOLYLINE"]` (a
  polyline's arc segment), Baseline's and Continue's base `["DIMENSION"]`;
  left out where any entity is taken. The view passes them to
  `drafting_pick` (its `types`), so a click takes the nearest entity of
  those under the pointer. Coordinates typed at such a step pick the
  nearest of those too, and a `pick` input on an entity of another type
  (from a client that does not pass the types) takes the nearest one of
  those at the same place when there is one there; otherwise the entity
  given stays and the command refuses it in words as before.
- **A dimension is found on its own lines and text**: on its dimension
  and extension lines, arcs, arrowheads and the box of its text as the
  dimension layout draws them (`Drawn::distance`), for a click's
  selection, `drafting_pick` and the typed pick alike; the room between
  its lines is the geometry's under it. Where a step asks for dimensions
  (Continue's base) the box round its points still takes it. An
  annotative dimension, whose other scales' drawings are found as well,
  keeps its box.

The spatial index still finds a dimension by the box round its points,
so a dimension's text drawn past that box is found only within the box.

Code: `core/drafting/src/select.rs` (`near`, `under_of`, `of_types`),
`core/drafting/src/command/pick.rs` (`picked_of`),
`core/drafting/src/command/mod.rs` (`Request::types`,
`Request::entity_of`), `core/drafting/src/command/line.rs`
(`PromptView::types`), `core/drafting/src/command/dim_cmds.rs`,
`core/drafting/src/dimension/layout.rs` (`Drawn::distance`),
`core/model-api/src/drafting.rs` (`pick`). Tests:
`core/model-tests/api/src/drafting_pick_types_5351_tests.rs`, the UI
test `tools/ui-scripts/drafting-model-box.mitcad-ui` (Angular on the
rectangle's dimensioned sides).

## 2D drafting: live previews of the running command

The view draws what the running drafting command's next step would do
before the click: the entities it would add, those it would change in
their new form, and those it would change or remove as gone. The model
works it out by giving the step the pointer as its value on a copy of the
drawing (the command started again from the drawing it started on, given
what it took, then the pointer, as Back does); nothing changes in the
design.

### `drafting_preview`

```json
{"query": "drafting_preview", "drawing": "D1", "at": [120, 40],
 "window": [[0, 0], [400, 300]], "pixel": 0.5}
```

- `drawing`, `sheet` (its paper space), `view` (a model space viewport
  of the sheet: the model space) as `drafting_view`; the preview is made
  only when the command line runs a command on that space and nothing
  else changed the design since its last input.
- `at`: the pointer, snapped (`drafting_snap`'s `point`), in the space's
  unit. At a `point` step it is the point; at a `distance` or `angle`
  step with a base point its distance or direction from the base; at an
  `entity` step (Trim, Extend, Fillet, Chamfer, Break, Lengthen, a
  dimension's object, …) the entity under it.
- `handle` (optional): the entity under the pointer for an `entity` step,
  as `drafting_pick` found it with the prompt's `types`; left out, the
  nearest entity of those types within the typed pick's reach of `at`.
- `window`, `pixel`, `view_height` (optional) as `drafting_view`: what
  the preview draws is drawn as the view draws it, in the space's
  coordinates; entities outside the window are counted, not drawn.
- Answer: `drawing`; `command` (the running command's id, or null);
  `ask` (what its step asks, as the prompt's `ask`, or null); `base` (the
  step's base point, or null: the view draws the rubber band from it to
  the pointer); `previewed` (whether the step was given the pointer:
  false where no command runs on the space, the command makes no preview,
  the step takes no pointer — a text, a number, an option, a selection —
  or a point modifier takes its points); `added`, `changed`, `removed`
  (handles); `draw` (the added and changed entities in their new form:
  `lines`, `fills`, `dots`, `texts` in one group as `drafting_selection`'s
  `highlight`; the view paints it in its preview color); `hide` (the
  changed and removed entities in their current form, in one group: the
  view paints over them as gone); `drawn` (how many entities the two
  groups drew, at most 10 000) and `more` (some were left out); `message`
  where the step refuses the pointer (nothing previewed: the refusal in
  words, as the command line would say it).
- **Commands without a preview**: those that act outside the drawing or
  ask the app to (Plot, Recover, Write Block, the clipboard's copies, the
  external references' Attach, Open, Edit and Close, the image and PDF
  attachments, U, Undo and Redo, the view commands); their steps answer
  `previewed` false (`CommandDef::previews`). A command whose step is
  slow to give again may give its own preview (`Command::preview`):
  Hatch finds only the pointer's area (not every area picked before
  again), and Leader, which draws its leader only at Enter, draws it
  through its points and the pointer.
- **A step that draws nothing yet** (Insert's point before its scale and
  rotation, a text's point before its height, rotation and text, a
  multiline text's box before its text) is followed by the next steps as
  Enter answers them, a text step without a default by the placeholder
  `Text`, until something is drawn: the block reference or the text is
  previewed where it would go. Steps that ask for a point, an entity or a
  selection are not followed.
- **What is no change**: an entity whose drawn form stays (only its
  reactors or the constraints that hold it changed, as a line a new
  dimension is tied to) is not in `changed`.
- The step's work is given again on the command's own copy of the drawing
  as it started (a copy shares the stores' chunks until they are edited),
  and only the chunks the step edited are compared with the design's: a
  large drawing costs the step's own work, never a walk of every entity.

Code: `core/drafting/src/command/line/preview.rs` (`CommandLine::preview_at`,
`Preview`), `core/drafting/src/command/registry.rs`
(`CommandDef::previews`), `render_entities` in
`core/drafting/src/render.rs`, the own previews in
`core/drafting/src/command/hatch_cmd.rs` and
`core/drafting/src/command/annotate.rs`,
`core/model-api/src/drafting_preview.rs`.
Tests: `core/drafting/src/command/preview_tests.rs`,
`core/model-tests/api/src/drafting_preview_5542_tests.rs`.

## 2D drafting: defaults of new entities

The drawing panel's Model tab shows, with nothing selected, the
properties new entities take, each editable. They are the drawing's
variables, as the command line's Variable (`setvar`, above) reads and
checks them; four join them:

- **`CECOLOR`** (`$CECOLOR`, DXF group 62, a true color also 420):
  `ByLayer` (a new drawing's), `ByBlock`, a color's name (`Red`, `Color
  30`), 1 to 255, `#rrggbb` or `r,g,b`; shown as the Properties section
  names it.
- **`CELWEIGHT`** (`$CELWEIGHT`, group 370): `ByLayer`, `ByBlock`,
  `Default` or a standard weight in millimeters (`0.35 mm`), or as the
  variable keeps it (-1, -2, -3, hundredths of a millimeter).
- **`CETRANSPARENCY`**: `ByLayer`, `ByBlock` or a percent from 0
  (opaque) to 90; MitCad's own (a DXF header has no such variable), kept
  in the design, not written to a DXF file.
- **`CPLOTSTYLE`**: in a drawing of named plot styles `ByLayer`,
  `ByBlock` or a named plot style (as `drafting_current_plot_style` sets
  it); `ByColor` in one that plots by color, where it is refused.

A new entity drawn by a command takes the current layer (`CLAYER`),
color, line type (`CELTYPE`), line type scale (`CELTSCALE`), line
weight, transparency and plot style; a text the current text style
(`TEXTSTYLE`) and height (`TEXTSIZE`), a dimension the current dimension
style (`DIMSTYLE`).

`drafting_layers` (above) answers them too: **`variables`**, `CLAYER`,
`CECOLOR`, `CELTYPE`, `CELTSCALE`, `CELWEIGHT`, `CETRANSPARENCY`,
`TEXTSTYLE`, `TEXTSIZE`, `DIMSTYLE` and `CPLOTSTYLE` by name, each value
as the Variable command shows it, **`new_rgb`**: the color a new
entity is drawn in (`#rrggbb`; by layer, the current layer's), and
**`new_color`**: the current color as an entity's `color` is (256 by
layer, 0 by block, an index or `"#rrggbb"`).

The panel's Properties header serves the selection with two more parts:
`drafting_properties`' **`types`** each have a **`name`** too, the type
as Quick Select names it (`{"type": "LINE", "name": "Line", "count":
3}`), which its type filter shows; and the command line's **Select**
(`select`, the panel's Select Objects) asks *Select entities* (clicks,
windows, `ALL`, `P`, `W`, `C`) and makes them the selection on Enter
(`1 entity selected.`, `5 entities selected.`; Enter with nothing
picked is refused and the step stays). With a selection there it takes
that one at once (noun-verb), so the panel clears the selection
(`drafting_select` `clear`) before it starts Select. It makes no undo
step.

### `drafting_set_variables`

```json
{"cmd": "drafting_set_variables", "drawing": "D1",
 "variables": {"CECOLOR": "Red", "CELWEIGHT": "0.35 mm", "CETRANSPARENCY": "40"}}
```

- `variables`: each variable by its name without `$`, in any case, with
  its value typed as the Variable command takes it (any variable it sets,
  not only those above); at least one. Each is checked as Variable
  checks it, in the order of their names; one refused (in Variable's
  words) sets none.
- One undo step, `Set CECOLOR of Drawing1` for one variable, `Set the
  variables of Drawing1` for more. Answer: `drawing`, `variables` (each
  set, its value now as shown).

Code: `core/drafting/src/variables.rs` (`current_color`,
`current_lineweight`), `core/drafting/src/space.rs` (`new_common`),
`core/drafting/src/command/select_cmds.rs` (`SelectCommand`),
`core/drafting/src/header.rs` (`cetransparency`),
`core/model-api/src/drafting_layers.rs` (`SetVariables`,
`new_entity_variables`), `core/mcp/src/schemas/drafting_layers.rs`; the
panel: `app/drawings/DrawingWorkspaceDefaults.cpp`. Tests:
`core/drafting/src/variables_tests.rs`
(`the_current_color_weight_and_transparency_are_taken_by_new_entities`),
`core/drafting/src/command/select_cmds_tests.rs`
(`select_makes_what_is_picked_the_selection`),
`core/model-tests/api/src/drafting_panel_defaults_5543_tests.rs`, the UI
test `tools/ui-scripts/drafting-panel-5543.mitcad-ui`.

## 2D drafting: a dimension by clicking the line

Linear's and Aligned's first step (`First extension line origin or pick
an object`) is a `point` step that takes an object too: its prompt has
`types` (`["LINE", "ARC", "LWPOLYLINE"]`), which at a `point` step name
the objects a click away from a snap point takes instead of the point
(`Request::or_entity`).

- **`drafting_command_line`**: an input `{"input": "pick", "handle",
  "at"}` at such a step gives the object picked at `at` (a polyline's
  side nearest to `at`): its ends become the extension lines' origins,
  tied to them, and the step after is `Dimension line location`. At
  other point steps a pick still gives its point. Typed coordinates are
  a point; Enter and `Object` ask for the object as before.
- **`drafting_snap`**: at such a step, an answer for a pointer within
  half the `aperture` of an object of those types, with no object snap
  point (an end, a middle, a centre, a node, a quadrant, a crossing, an
  insertion point) within the `aperture` of the pointer, has
  **`object`** (its handle) and is the pointer itself (`point` = `at`,
  no `snap`, no `guide`): a click there takes the object. A centre found
  from an arc's curve lies far from the pointer and does not hold. None
  with the running object snaps off or an override typed for the point.
- **`drafting_preview`**: `handle` at such a step is the object
  `drafting_snap` named (the step is given it as the click gives it). At
  any step that takes entities of some types (that step, and the
  dimensions' entity steps: `Object to dimension`, Angular's lines,
  Radius's and Arc Length's arcs, a base dimension) with an entity
  given, the answer has **`picked`** (the entity a click takes, after
  the types' choice of the nearest one under a dimension) and
  **`picked_draw`** (it drawn as `draw` is, a polyline's picked side
  alone): the view draws it in the hover color.

Code: `core/drafting/src/command/pick.rs` (`object_at`,
`picked_outline`, `polyline_segment`), `core/drafting/src/command/mod.rs`
(`Request::or_entity`), `core/drafting/src/command/line.rs`
(`value_of`), `core/drafting/src/command/line/preview.rs` (`picked`),
`core/drafting/src/command/dim_cmds.rs` (`LinearCommand`),
`core/model-api/src/drafting_snap.rs`,
`core/model-api/src/drafting_preview.rs`,
`core/model-api/src/drafting_line.rs` (`LineSnap::types`). Tests:
`core/drafting/src/command/dim_cmds_tests.rs`,
`core/model-tests/api/src/drafting_dim_click_5562_tests.rs`.

## 2D drafting: the model space on a sheet

A **model space viewport** is a base view of a sheet that shows a window
of the drawing's model space at a scale: its subject is `model_space`
(`window`, `scale`, `frozen_layers`; `drafting_viewport_layers` above
freezes layers in it). A DXF or DWG file's layout viewports are read as
such views; these commands make and change them. The **scale** is the
sheet's ratio, sheet millimetres per model millimetre (`0.1` is 1:10,
`2` is 2:1), as the view keeps it; the view's **frame** on the sheet is
its window times the scale and the drawing's millimetres per unit (1 in
a millimetre drawing, 25.4 in an inch one), about its **place** (the
frame's middle, sheet millimetres). A model point `p` lies on the sheet
at `place + (p - middle) × scale × mm per unit`, `middle` the window's
middle (`drafting_view`'s `viewport` gives the last factor as its
`scale`), in a view turned on the sheet (below) turned about `place`.

Each view has its frame as a paper space `VIEWPORT` of its sheet, as a
file's own viewport does: the sheet's model space views (those not
hidden, in the sheet's order) are its plain `VIEWPORT`s (seen from
above, not turned, not the paper space's own, id 1) in draw order, one
each, which is also how `drafting_export_dxf` writes them (a turned
view's frame is upright, so its `VIEWPORT` is not turned: the view keeps
the turn). Its **Display
Locked** (the `VIEWPORT`'s Properties row, DXF 90 bit 16384) keeps the
window and the scale.

**Turned** (`edit_drawing_view` with `rotation`, *Rotate 90° Left* and
*Rotate 90° Right*): the view turns about its place, and with it the
drafting it shows, its frame (as wide as it was high), its annotations
and its drawing sketches, on the sheet, in print and in PDF, SVG, DXF and
DWG files; `drafting_viewport_snap`, `drafting_viewport_curve` and linked
leaders and offsets find the drafting where it is drawn. It turns by
quarter turns only, as its frame stays upright; another angle is refused
in words. A turned view of a file saved before its frame turned with it
gets its frame turned when the file is opened.

A new sheet for it is `add_drawing_sheet` (`{"cmd": "add_drawing_sheet",
"drawing": "D1", "size": "A3"}`, answering its `sheet`).

### `drafting_add_viewport`

```json
{"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
 "window": [[0, 0], [200, 100]], "place": [210, 148.5], "scale": 0.1}
{"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
 "window": [[0, 0], [200, 100]], "fit": [[20, 20], [400, 277]]}
```

- `sheet` (from 0), `window`: two opposite corners of the model space
  (the drawing's unit), in any order.
- `scale` (a positive number) with `place` (the sheet's middle when left
  out), or `fit`: two opposite corners of a frame on the sheet; the
  window takes the largest scale at which it fits the frame, its place
  the frame's middle (the frame made is the window's shape, inside the
  one given). One of `scale` and `fit`; `place` only with `scale`.
  `"scale": "sheet"` is the sheet's scale, which the view then follows
  ([Views at the sheet's scale](drawing-views.md#views-at-the-sheets-scale));
  refused on a sheet without a base view.
- `layer`: the frame's `VIEWPORT`'s layer, by name or handle; the current
  layer (`CLAYER`) when left out. It takes the other properties new
  entities take.
- `anchor` (instead of `place`): `{"model": [x, y], "at": [x, y]}`, a
  point of the model space (a symbol's connection point) and the sheet
  point it goes on (a centerline's point): the view is placed by that
  point, at the scale given or fitted, rather than by its middle. It
  places once; the view moves freely afterwards.
- One undo step, `Add Model Space View`. Answer: `drawing`, `sheet`,
  `view` (the view's id), `handle` (its `VIEWPORT`'s), `window` (two
  corners, the least first), `scale`, `place`, `frame` (two corners, sheet
  millimetres), `locked` (Display Locked), `show_frame` (Show Frame,
  below) and `sheet_scale` (whether it follows the sheet's scale).
- Refused in words: a window or frame of no width or height, a number
  that is not finite, a scale or a fit that is not positive, both or
  neither of `scale` and `fit`, `place` with `fit`, a sheet the drawing
  lacks, a layer it lacks, a drawing without 2D drafting (nothing drawn
  in it yet) or whose 2D drafting is not read (its files missing).

### `drafting_edit_viewport`

```json
{"cmd": "drafting_edit_viewport", "drawing": "D1", "view": 1, "scale": 0.2}
{"cmd": "drafting_edit_viewport", "drawing": "D1", "view": 1,
 "frame": [[100, 100], [160, 140]]}
{"cmd": "drafting_edit_viewport", "drawing": "D1", "view": 1, "pan": [10, 0], "zoom": 2}
```

- `view`: the model space viewport by its view id; `sheet` (optional)
  must be its sheet.
- What changes, in this order: `window` (a new window, the scale kept:
  the frame grows or shrinks about the place), `scale` (the window kept:
  the frame grows or shrinks about the place; `"sheet"`: the sheet's,
  followed as it changes), `zoom` (a positive factor
  about the window's middle, the frame kept: 2 shows half the window
  twice as large), `pan` (`[dx, dy]` model units: the window moves so, the
  model the other way on the sheet, turned as the view is), `frame` (two corners of a new frame
  on the sheet, the scale kept: the window becomes what the new frame
  covers, so the model stays where it is on the sheet and the place
  becomes the frame's middle), `place` (moves the frame, and the model in
  it, to a new middle), `anchor` (`{"model": [x, y], "at": [x, y]}`,
  instead of `place` and `frame`: moves the view, as the other changes
  leave it, so that that point of the model space lies on that sheet
  point). At least one; `frame` with neither `window` nor `place`.
- **Display Locked** refuses `window`, `scale`, `zoom`, `pan` and `frame`
  in words (unlock it in the frame's Properties first); `place` moves a
  locked view. One at the sheet's scale still changes with it.
- A view at the sheet's scale stays at it through `window`, `pan`, `frame`
  and `place`; a `scale` of its own and `zoom` end it.
- `show_frame` (Show Frame): `false` hides the frame's
  outline, `true` shows it again; the view keeps it as its subject's
  `hide_frame` (`true`, left out when shown), saved with it. A hidden
  frame's `VIEWPORT` stays, on its layer: `drafting_view` of the sheet
  leaves it out (its `style` names the hidden frames, so that an asker
  holding the sheet's tiles asks again), as do prints and PDF and SVG
  files; `drafting_export_dxf` writes it on the layer `Defpoints`, which
  is not plotted (added to the file, not to the drawing, when the
  drawing has none), and a file read back shows it, on that layer. Alone
  it is one undo step of its own, `Hide Model Space View Frame` or `Show
  Model Space View Frame`, and nothing when it is as given; a display
  locked allows it.
- The view's `VIEWPORT` follows (its middle, width, height, view middle
  and view height; a file's own view target stays, the `view_center`
  measured from it); a view without one (a sheet whose `VIEWPORT`s were
  erased) gets one, as `drafting_add_viewport` makes it.
- One undo step, `Edit Model Space View`. Answer as
  `drafting_add_viewport`'s. Refused in words as it is, and for a view
  that is not a model space viewport, nothing to change, a hidden view.

### `drafting_viewport_fit` query

```json
{"query": "drafting_viewport_fit", "drawing": "D1",
 "window": [[0, 0], [200, 100]], "frame": [[20, 20], [400, 277]]}
```

The scale and place a window takes fitted into the frame, as
`drafting_add_viewport`'s `fit` makes it, for a preview of Fit: `scale`,
`place` and `frame` (the frame made, two corners). Refused as the command
is for a window or frame of no size.

### `drafting_extents` query

```json
{"query": "drafting_extents", "drawing": "D1"}
{"query": "drafting_extents", "drawing": "D1", "sheet": 0}
```

`extents`: two corners round what the model space's entities take (the
drawing's unit), or with `sheet` (from 0) its paper space's (sheet
millimetres); `null` for an empty space (or one of only infinite lines).
For Plot to Sheet's Extents and a Model Space View centred on the model.

Code: `core/model-api/src/drafting_viewports.rs`,
`core/model-api/src/drafting_dxf.rs` (`model_space_view`,
`write_options`), `core/drafting/src/dxf/viewports.rs`,
`core/model/src/drawing/model_space_look.rs` (the map between the model
space and the sheet), `core/mcp/src/schemas/drafting_viewports.rs`. Tests:
`core/model-tests/api/src/drafting_viewport_5584_tests.rs`,
`core/model-tests/drawing/src/turned_model_space_view_6837_tests.rs`.

## 2D drafting: a block from a list or a file

Insert places a block of the drawing or of another file: a `.dxf` or
`.dwg` file's drawing, or a drawing of a MitCad design (`.mitcad`, read
only: its saved definitions, nothing built). A file's block is copied
into the drawing with the blocks it holds and the layers, line types,
text, dimension and other styles they use, merged by name as
`drafting_bind_xref`'s `insert` mode merges: an entry the drawing has of
a name stays the drawing's, a missing one is copied. Nothing stays
linked to the file and the file is not changed. A block whose name the
drawing has already is the drawing's own (nothing is copied), and the
answer says so in words. A block that holds an external reference is
refused in words (attach its drawing instead). The reference is scaled
from the file's unit to the space's (25.4 for an inch file's block in a
millimetre model space; 1 when either is unitless), times the scale
given.

The blocks offered are the named ones: neither anonymous (a dimension's,
a hatch's), nor an external reference, nor one an external reference
brought (`<reference>|<name>`). `drafting_blocks` marks them in the
drawing with `"insertable": true`.

`drafting_insert_block` takes three more fields:

```json
{"cmd": "drafting_insert_block", "drawing": "D1", "block": "Door",
 "at": [100, 0], "file": "library/doors.dxf", "base": "/home/me/project"}
{"cmd": "drafting_insert_block", "drawing": "D1", "block": "Door",
 "at": [100, 0], "file": "library.mitcad", "file_drawing": "Drawing2",
 "base": "/home/me/project"}
```

- `file`: the `.dxf`, `.dwg` or `.mitcad` file, a relative path against
  `base` (the design's folder); `block` is then the block's name in the
  file (any case). `file_drawing`: a design's drawing, by id or name;
  left out, the one drawing of the design that has a block of that name
  (refused in words when several have one). `file_drawing` without
  `file` is refused.
- The copy and the reference are one undo step. Answer with `file`:
  `drawing`, `handle` (the reference), `block` (the drawing's block
  placed), `kept` (the drawing's own block of that name was used) and
  `note` (what a person is told then, or null).
- With `file` it reads a file: class file IO (MCP refuses it).

The command line's Insert does the same: at **Block name** a file's path
(where the app lets the command line read files, `drafting_command_line`'s
`base`) gives **Drawing of the design** (a design with more than one
drawing that has blocks; its id or name) and **Block name in the file**
(the file's only block offered as the default), then the insertion point
and the rest as for a block of the drawing; its note says when the
drawing's own block of the name was placed. A name of the drawing's own
blocks is found first, in any case and with spaces around it.

### `drafting_file_blocks` query

```json
{"query": "drafting_file_blocks", "file": "library.mitcad",
 "base": "/home/me/project"}
```

- `file` (a relative path against `base`): `.dxf`, `.dwg` or `.mitcad`.
- Answer: `file` (absolute), `design` (a `.mitcad` file), `drawings`:
  a DXF or DWG file's one (`id` null, `name` the file's name without its
  extension) or each drawing of the design (`id`, `name`), each with its
  `blocks` (the blocks offered, by name without case): `name`,
  `description`, `entities` (how many), `attributes` (how many values a
  reference asks for), `blocks` (the names of the blocks it holds).
- Refused in words for a file that is not there or not one of these, or
  that cannot be read. Class file IO.

Code: `core/drafting/src/blocks/import.rs`,
`core/drafting/src/command/block_cmds.rs` (`InsertCommand`),
`core/model/src/file/mod.rs` (`read_design_drawings`),
`core/model-api/src/drafting_blocks.rs`, the app's chooser
`app/drawings/DrawingWorkspaceInsertBlock.cpp`. Tests:
`core/drafting/src/blocks/import/tests.rs`,
`core/model-tests/api/src/drafting_blocks_5810_tests.rs`, the UI test
`tools/ui-drafting-blocks-test.sh`.

## 2D drafting: Dimension on the Model tab

The Model tab's **Sketch Mode** (app/COMMANDS.md "2D
drafting: Sketch Mode on the Model tab") offers the Design sketch's tools
on the drawing's own model space entities: its drawing and modify tools
are the drafting commands (`line`, `rectangle`, `circle`, `arc`, `trim`,
`offset`, …), its constraints `geometric_constraint` with the kind given
as the first step's option, and its Dimension the command
**`sketch_dimension`** (Sketch Dimension) on `drafting_command_line`. No
sketch object, feature or copy is made: the entities and constraints are
the drawing's, saved with it, and any drafting command edits them.

`sketch_dimension` measures what is picked, as the sketch's Dimension:

1. *Select a line, a circle or an arc* (`LINE`, `CIRCLE`, `ARC`,
   `LWPOLYLINE`): a line or a polyline's straight segment gives its
   length (`aligned`), a circle its diameter (`diameter`), an arc or a
   polyline's arc segment its radius (`radius`). Option **Points**
   (`points`): the distance between two points picked (an end, a middle,
   a center nearest to each pick).
2. *Click where the dimension goes*: the label's place (`text_at`). After
   a line, a second line clicked here (a `pick` on a `LINE` or
   `LWPOLYLINE`) gives the angle between the two (`angular`), placed
   next.
3. *Value or expression*: a number in the drawing's unit (degrees for an
   angle) or an expression of the drawing's other dimensional constraints
   and the design's parameters; Enter keeps the value as drawn. A value
   the objects cannot take is refused in words and asked again.

```json
{"cmd": "drafting_command_line", "drawing": "D1",
 "input": {"input": "text", "text": "sketch_dimension"}}
{"cmd": "drafting_command_line", "drawing": "D1",
 "input": {"input": "pick", "handle": "2A", "at": [15, 0]}}
{"cmd": "drafting_command_line", "drawing": "D1",
 "input": {"input": "point", "at": [15, 8]}}
{"cmd": "drafting_command_line", "drawing": "D1",
 "input": {"input": "text", "text": "2*6"}}
```

The constraint it adds is a dimensional constraint as Dimensional
Constraint's (`dimensional_constraint`, `DCON`), named `d1`, `ang1`,
`rad1`, `dia1` as those are, but always **annotational** (`"form":
"annotational"` in `drafting_constraints`), the one exception to the
dynamic form `DCON` and `drafting_add_constraint` give by default: it is
drawn as a dimension of the current dimension style, its label
*name=value* (an expression as typed, `d1=2*6`), in the annotational
constraints' tile (`constraints-<n>`) that the Model tab, the sheets'
model space views (`drafting_add_viewport`, a `model_space` view of
`add_drawing_view`), Print and the exported PDF draw, once per view and
at the view's scale, with the true value measured in the model space. A
model space view never draws the constraints' marks (geometric symbols,
dynamic constraints). `drafting_edit_constraint` changes its value, expression, name, form,
style or label place; undo, redo, save and
open keep it as any constraint.

Code: `core/drafting/src/command/sketch_dim_cmd.rs`. Tests:
`core/drafting/src/command/sketch_dim_cmd_tests.rs`,
`core/model-tests/api/src/drafting_sketch_mode_5926_tests.rs`.

## 2D drafting: Quick Select and Image Adjust

The Drawing workspace offers Quick Select and Image Adjust as dialogs
too (app/COMMANDS.md "2D drafting: Quick Select and Image
Adjust"); they run the same commands as the command line's `qselect`,
`imageadjust` and `pdfadjust`:

- **Quick Select** asks `drafting_quick_select_choices` (below) for what
  each choice offers and selects with `drafting_select` `how` `filter`.
  Its *Append to current selection* is the filter's **`append`**: `true`
  adds what `apply` `include` or `exclude` finds to the selection instead
  of replacing it (`apply` `append` stays `include` with it).

  ```json
  {"cmd": "drafting_select", "drawing": "D1", "how": "filter",
   "filter": {"type": "CIRCLE", "property": "layer", "operator": "equals",
              "value": "Holes", "apply": "exclude", "append": true}}
  ```

- **Image Adjust** changes the selected images or PDF underlays with
  `drafting_adjust_image` while its values change (the view shows them at
  once), then merges those steps into one with `merge_undo`; Cancel takes
  them back with `undo` (`keep_redo` false).
- **On the command line** (`drafting_command_line`) a dash before a
  command's name (`-qselect`, `-imageadjust`) runs its steps, as typed
  without it: the app opens the dialog for the name typed alone and runs
  the steps for the name with the dash.

### `drafting_quick_select_choices` query

```json
{"query": "drafting_quick_select_choices", "drawing": "D1",
 "scope": "space", "type": "CIRCLE", "property": "layer"}
```

- `drawing`, `sheet` (its paper space; left out, the model space) as
  `drafting_select`; `scope` (`space`, the default, or `selection`),
  `type` (a DXF type; left out or `multiple`, every type) and `property`
  (left out, or one the type has not: the type's first) as Quick
  Select's `filter` has them.
- Answer: `drawing`; `selected` (how many entities are selected in the
  space: *Current Selection* is offered when there are some); `scope`;
  `types` (the object types of the space or the selection, each `type`
  and `name` as the Properties palette names it); `type` (the type
  chosen, null for every type); `properties` (`id`, `label`: the common
  ones, the type's name or style, its own values); `property` (the one
  chosen); `operators` (`id`, `label`: those that compare it); `values`
  (the texts the value can be chosen from, each as Quick Select reads it:
  the drawing's layers; `ByLayer`, `ByBlock` and the line types; the
  line weights `ByLayer`, `ByBlock`, `Default` and the standard weights
  in millimeters; the colors `ByLayer`, `ByBlock`, the standard colors by
  name and the other colors the entities of the type there have; a
  transparency's `ByLayer` and `ByBlock`; a block reference's blocks, a
  hatch's patterns, an image's files; the type's styles; empty where the
  value is typed: numbers, texts, points, more than 1 000 values).
- It changes nothing and makes no undo step.

Code: `core/drafting/src/quick_select/choices.rs` (`values`),
`core/drafting/src/quick_select.rs` (`Filter::append`),
`core/drafting/src/command/registry.rs` (`Registry::find`, the dash),
`core/model-api/src/drafting_qselect_choices.rs`,
`core/model-api/src/drafting_select.rs`, the app's dialogs
`app/drawings/DraftQuickSelectDialog.cpp`,
`app/drawings/DraftImageAdjustDialog.cpp` and
`app/drawings/DrawingWorkspaceSelectDialogs.cpp`. Tests:
`core/drafting/src/quick_select/choices_tests.rs`,
`core/model-tests/api/src/drafting_dialogs_5453_tests.rs` and the UI test
`tools/ui-drafting-dialogs-test.sh`.

## The Symbol Library

A symbol is a block kept in a library: 2D geometry with a name, a group,
search words, a base point and a size. Placed in a drawing it is a
reference of a drafting block, placed in a sketch an instance of a sketch
block, and every block command works on it from then on. There are three
libraries:

| Key | Library | Kept in |
|---|---|---|
| `design` | This Design | the design's file; changes are undo steps |
| `my` | My Library | this computer's user library folder, for every design; outside a design's undo |
| `mitcad` | MitCad | the program; read-only: electrical symbols after IEC 60617 and pneumatic ones after ISO 1219 |

A symbol is named `library:name` or `library:id` (`mitcad:Lamp`,
`my:s1f0…`), or by its name alone, looked up in This Design, My Library and
MitCad in that order. Its **size** is `true` (True Size: its real size, so a
view shows it at the view's scale) or `paper` (Paper Size: an annotative
block, the same size on paper at every scale). Each symbol has a `version`,
one more each time it is replaced.

**Placed symbols never change by themselves.** A library's symbol replaced,
renamed or deleted leaves every drawing and sketch as it is; `symbol.update`
brings the placed ones up to the library's present form on request.

A sketch block holds points and curves only: the texts, hatches and
attributes of a symbol are left out in a sketch, and `left_out` says how
many.

| Command | Fields | Does |
|---|---|---|
| `symbol.add` | `name`, `library` (`design`, the default, or `my`), `group` (`/` makes a subgroup), `words`, `size` (`true`, the default, or `paper`), `base` ([x, y] in the selection's coordinates; its middle when left out), `replace` (default false), and `sketch` with `items` (`c4`, `t5`), or `drawing`, `sheet` and `handles` | Export as Symbol: saves the selection; what was drawn stays. A name the library has is refused unless `replace` is true; the replaced symbol keeps its `group`, `words` and `size` where they are left out. One block reference or instance alone gives its block |
| `symbol.place` | `symbol`, `at` ([x, y]), `angle` (radians, default 0), and `sketch`, or `drawing` and `sheet` with `values` (attribute values by tag) | Places it by its base point |
| `symbol.update` | `sketch` and `instance`, or `drawing`, `sheet` and `handle` | Update from Library: every reference of the block in the drawing, or every instance in the design's sketches |
| `symbol.edit` | `library`, `ids`, and `name` (of one symbol), `group`, `words` | Changes what is given, for every symbol listed |
| `symbol.delete` | `library`, `ids` | Deletes them; the placed ones stay |
| `symbol.copy` | `from`, `ids`, `to`, `clash` | Copies them into This Design or My Library |
| `symbol.import` | `library`, `path`, `clash` | Adds a library file's symbols |
| `symbol.export` | `library`, `path`, `ids` (all when left out) | Writes symbols as one library file (`.mitcad-symbols`) |

`clash` says what becomes of a symbol whose name the library has: `refuse`
(the default), `replace`, `keep_both` (the new one gets a free name) or
`skip`. What changes This Design, a sketch or a drawing is one undo step.
The commands that name a file (`symbol.import`, `symbol.export`) and the
query `symbol_import` are not among those an external client may send.

```json
{"cmd": "symbol.add", "name": "Pump", "group": "Hydraulic", "size": "paper",
 "drawing": "D1", "handles": ["2A", "2B"], "base": [0, 0]}
{"cmd": "symbol.place", "symbol": "mitcad:Lamp", "drawing": "D1",
 "at": [50, 40], "values": {"TAG": "H1"}}
{"cmd": "symbol.place", "symbol": "Pump", "sketch": "F1", "at": [20, 0]}
{"cmd": "symbol.update", "drawing": "D1", "handle": "2C"}
```

Results: `symbol.add` gives `library`, `id`, `version`, `name`, `group`,
`words`, `size`, `base`, `replaced` and `left_out`; `symbol.place` in a
drawing `drawing`, `handle`, `block`, `view_scale` (the scale of the view
beside it on a sheet, at which a True Size symbol is drawn) and `symbol`, in
a sketch the sketch edit's with `block`, `instance`, `left_out` and
`symbol`; `symbol.update` `updated` (false when it was up to date) and
`symbol`, in a sketch also `lost` (constraints and dimensions on geometry
the new form no longer has) and `left_out`; `symbol.edit` `symbols`;
`symbol.delete` `deleted`; `symbol.copy` and `symbol.import` `added`,
`replaced` and `skipped`; `symbol.export` `exported` and `path`.

On the drafting command line Add Symbol is the command `symbol`, alias `SY`:
the symbol's name, then one insertion point after another, each placing it.
An angle typed at the point prompt, or the option Turn 90°, turns the next
ones; the attributes are asked after each point; Enter ends.

### `symbols` query

Lists and searches the libraries.

```json
{"query": "symbols", "text": "relay coil", "libraries": ["my", "mitcad"],
 "limit": 10}
```

- `text`: every word must be found in the name, the group or the search
  words (any case); the best match first. Left out, every symbol, those of
  `used` first. `libraries`: all three when left out. `used`: the symbols
  used last (`library:id`), the last first. `shown`: other texts the MitCad
  library's names and groups are shown as, by the English text, found too.
  `limit`: the most symbols listed.
- Answer: `libraries` (`library`, `title`, `count`, `groups`, `read_only`,
  `problems`: what could not be read, in words), `found` (how many the
  search found) and `symbols` (`library`, `id`, `version`, `name`, `group`,
  `words`, `size`, `recent`: its place in `used`, null for none, and
  `attributes`: `tag`, `prompt`, `default`).

### `symbol_picture` query

A symbol drawn about its base point.

```json
{"query": "symbol_picture", "symbol": "mitcad:Lamp", "pixels": 64,
 "sketch": true}
```

- `pixels`: how large it is painted (the fineness of its curves; 200 when
  left out). `sketch`: also `outline`, the lines a sketch takes of it in
  millimeters, and `left_out`.
- Answer: `rect` (its extents), `draw` (`lines`, `fills`, `dots`, `texts`,
  as the drafting view's groups) and `mm_per_unit`.

### `symbol_selection` query

What a selection would be as a symbol, as Export as Symbol starts with.

```json
{"query": "symbol_selection", "drawing": "D1", "handles": ["2A", "2B"]}
```

- `sketch` and `items`, or `drawing`, `sheet` and `handles`; `base`: the
  base point (when left out the selection's middle, or its block's own);
  `pixels` as above.
- Answer: `base`, `rect` and `draw` about it, `left_out` (what cannot be in
  a symbol) and `name` (its block's when the selection is one block, else
  null).

### `symbol_origin` query

Where placed blocks come from.

```json
{"query": "symbol_origin", "drawing": "D1", "handles": ["2C"]}
```

- `sketch` and `instances`, or `drawing`, `sheet` and `handles`.
- Answer: `placed`, one for each that was placed from a library: `handle` or
  `instance`, `library`, `id`, `version` (as placed), `name` and `latest`
  (its library's version now; null when the library has it no more).

### `symbol_import` query

What a library file would bring, before `symbol.import`.

```json
{"query": "symbol_import", "library": "my", "path": "marks.mitcad-symbols"}
```

- Answer: `count` (its symbols) and `clashes` (their names the library has
  already).

## 2D drafting: details of a model space view

`add_drawing_view` with `type` `detail` takes a model space viewport, or a
detail of one, as its `parent`:

```json
{"cmd": "add_drawing_view", "drawing": "D1", "sheet": 0, "type": "detail",
 "parent": 1, "center": [150, 225], "radius": 10, "at": [300, 150]}
```

- It is a detail view as one of a design's view is: its `center` and
  `radius` are on the parent (sheet millimetres), its scale twice its
  parent's unless given, its `letter` the next free, its label
  `DETAIL A (1:1)`, the circle and the letter drawn on the parent. Moved,
  scaled, lettered, hidden and deleted by the same commands.
- It shows the drawing's model space inside the circle, cut to the circle,
  and follows it. It keeps no window and no frozen layers of its own: both
  come from the viewport it is made from, whose `drafting_viewport_layers`
  hold in it too. `drafting_edit_viewport` and `drafting_viewport_layers`
  refuse the detail itself.
- When the viewport's window or scale, or the drawing's unit, changes, the
  circle moves and grows with what it is round, so the detail goes on
  enlarging the same place of the model space. When the viewport is turned,
  the circle turns with it and the detail's drafting too (`rotation` in its
  `drafting_view` answer); the detail itself takes no `rotation`.
- Moved to another sheet (`move_drawing_views`), it goes on showing and
  following the same place. The viewport's sheet keeps the circle and the
  letter with the detail's sheet named beside it, in `drafting_export_dxf`'s
  layouts too.
- `projected`, `auxiliary` and `section` views of a model space viewport or
  of its detail are refused, and nothing is added: "A view of the drafting
  cannot be the parent of this view: use Plot to Sheet for another area or
  scale."
- The `drawing` query gives such a detail `"model_space": true`, and its
  `box` is its circle's. `drafting_view` with its `view` answers as for a
  viewport, `viewport` with a `circle` as well: `center` and `radius` in
  the drawing's unit, inside `window`.
- PDF and SVG files and prints cut it to the circle, and so does
  `export_drawing` to DXF or DWG, whose lines end at the circle.
- `drafting_export_dxf` writes it as a paper space `VIEWPORT` clipped by a
  `CIRCLE` (flag bit 65536, group 340), turned as the viewport it is made
  from (DXF 51), both on the layer `Defpoints`,
  which is not plotted (added to the file, not to the drawing), with the
  parent's circle and letter and the detail's label as a `CIRCLE` and
  `TEXT`s. The drafting's DWG writer writes the same entities. The drawing
  itself gets no `VIEWPORT` for it.
- A clipped `VIEWPORT` of a file that is read becomes a model space
  viewport of its whole window, not a detail: a detail written to a layout
  and read back shows the square round its circle.

Code: `core/model/src/drawing/model_space_detail.rs`,
`core/model-api/src/drawings.rs`, `core/model-api/src/drafting_view.rs`,
`core/model-api/src/drafting_dxf.rs` (`with_detail_marks`),
`core/drafting/src/dxf/write/entities.rs`. Tests:
`core/model-tests/api/src/drafting_detail_6960_tests.rs`,
`core/drafting/src/dxf/write_tests.rs`
(`a_round_viewport_is_clipped_by_a_circle_in_every_format`).
