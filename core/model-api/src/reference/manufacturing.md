# Manufacturing

The model API reference of CAM, router milling, nesting, cut sheets, kerf cuts and circuit boards. [README.md](README.md) lists every topic file.

## CAM: setups, operations and machines

CAM is kept with the design, not on the timeline (`core/model/src/cam/`;
its commands are the crate `core/model-cam`:
`core/model-cam/src/document/cam.rs`, `core/model-api/src/cam.rs`; the design
is [docs/cam.md](../../../../docs/cam.md)). A **setup** is one clamping of
the stock: the bodies it machines, the stock, the work coordinate system,
the work offset, the safe height, the machine (one of the design's
machines), the post-processor's dialect and settings, and its
**operations** in order. Editing CAM never recomputes the model, and the
model's recompute never computes toolpaths: the queries compute them from
the design at the timeline marker through the crate `mitcad-cam`. Each
command is one undo step that recomputes nothing (none when nothing
changes).

The machines, their tool libraries, the posts and the machine check are
in [CAM: posts, machines and tool libraries](#cam-posts-machines-and-tool-libraries);
a lathe's setups and operations in [CAM: turning on a lathe](#cam-turning-on-a-lathe).

### Values, ids and messages

- **Values** (depths, heights, stepovers, feeds, margins, tool sizes) are
  JSON numbers in millimetres, mm/min, rpm or degrees, whatever the
  design's units, or **expressions with units** that the design's
  parameters evaluate: `"0.25 in"`, `"thickness + 1"`; a bare number in
  an expression is in the design's length (or angle) unit. A feed's
  expression is a length per minute (`"40 in"` is 40 inches per minute).
  Angles and slopes are values with units like the others (`"90 deg"`).
- **Parameters:** an expression follows a `rename_parameter` of a
  parameter it names, in the rename's undo step (the toolpath stays up to
  date). `delete_parameter` refuses a parameter a setup's or an
  operation's value uses, naming them (`the CAM setup Setup 1`, `the CAM
  operation Pocket 1 of Setup 1`); a feature's parameter a value uses
  stays as a user parameter when the feature is deleted. The spacings of
  a setup's [toolpath patterns](#cam-toolpath-patterns-and-sort-by-tool)
  count as values of the setup.
- **Program units:** the program is written in millimetres or inches by
  the setup's `post.units` (`millimetres`, `inches`). The choice is
  recorded: `post.units` is stored in the file and reported by
  `cam_setups` (and `cam_operations`' setup) only when it was given to
  `cam_setup_add` or `cam_setup_edit`; a design file that has it reads it
  as chosen. A setup without it posts in millimetres. `cam_setup_edit`
  without `post` keeps the choice; a `post` given again replaces all the
  post settings, so one without `units` leaves none chosen. The
  application's New Setup copies the last setup's units only when they
  were chosen, else it starts from the design's length unit
  (app/COMMANDS.md, "New Setup like the last setup's chosen Program
  Units").

  ```json
  {"cmd": "cam_setup_add", "setup": {"machine": "mill"}}
  {"query": "cam_setups"}
  → {"setups": [{"id": 1, "post": {"arcs": true, "arc_tolerance": 0.01, …}, …}], …}
  {"cmd": "cam_setup_edit", "setup": 1, "changes": {"post": {"units": "millimetres"}}}
  {"query": "cam_setups"}
  → {"setups": [{"id": 1, "post": {"units": "millimetres", "arcs": true, …}, …}], …}
  ```

  Code: `SetupPost` in `core/model/src/cam/setup_post.rs`
  (`CamSetup::post`, `CamSetupInput::post`). Test:
  `core/model-tests/cam/src/program_units_5152_tests.rs`.
- **Ids:** setups and operations have numbers unique in the design
  (`"setup": 1`, `"operation": 4`); a setup may also be named by its
  name. Machines have text ids (`"router"`).
- **Messages** say what is wrong in words; an operation's own name leads
  the machine check's findings.

### Work coordinates

`wcs` places the work frame in the design.

- **`origin`** (the work zero):
  - `{"kind": "stock", "corner"}`: a point of the stock's box;
    `{"kind": "model", "corner"}`: the same point of the machined bodies'
    own box (the model box: no margins, so the zero stays on the part
    however much stock is round it; refused with "A model box point needs
    bodies to machine." without bodies). `corner` is one of 26 points:
    `<top|middle|bottom>[_<front|back>][_<left|right>]`, and
    `<top|bottom>_center` for a face's middle: the corners
    (`top_front_left`), the middles of the edges (`top_front`,
    `middle_front_left`) and of the faces (`top_center`, `middle_front`).
    Left out, the origin is the stock's `top_front_left`.
  - `{"kind": "point", "at": <a point reference>}`.
  - On a lathe also `{"kind": "part_front"}`, `"stock_front"` or
    `"part_back"` (refused on a mill: "The front or back of the part and
    the front of the stock are work zeros of a lathe: pick a stock point
    or a point."), and a point that is a flat face or a plane (on a mill:
    "A flat face or a plane is a work zero of a lathe: on a mill pick a
    vertex, a point or a circular edge's center.").
- **Axes:** `z` a planar face, plane or axis reference (Z along its
  outward normal or axis; the design's Z when left out); `x` an axis
  reference (X along it). On a mill `orientation` says which two axes are
  given, the third following right-handed: `z_and_x` (the default, left
  out of the file: `z` and `x`, Y follows), `z_and_y` (`z` and `y`, an
  axis reference along Y turned square to Z; X follows; Y left out is the
  Y that Z and X would give) or `x_and_y` (`x` and `y`, Y turned square
  to X; Z follows; each left out is the design's own).
- **Flips:** `flip_x`, `flip_y` and `flip_z` turn a given axis the other
  way and the axis that follows with it (a half turn about the other given
  axis), so the axes stay right-handed; the stock corners of the work
  zero, the stock's box and the moves follow the work axes (Flip Z on a
  block from the origin: X +X, Y −Y, Z −Z, its top front left corner the
  design's bottom back left).
- **Refused:** a pick or a flip of the axis that follows ("Y follows from
  Z and X: clear the Y pick, or choose Z and Y or X and Y.", "Y follows
  from Z and X: flip Z or X instead.", and the same for X and Z), picks
  along each other ("The work axes picked lie along each other: pick axes
  at right angles."), one pick along the design's own other given axis
  ("The work axis picked lies along the design's axis given with it: pick
  the other axis too, at right angles."), a Y that cannot be found ("The
  work Y cannot be found: pick a straight edge or an axis."), and any of
  them on a lathe ("A lathe's axes are its own: the orientation, a Y pick
  and the flips are a mill's; Reverse Z turns a lathe's part round."). A
  setup that reads picks along each other when it is computed gives it as
  its work's `error`.
- References are those of features ([References to geometry](core.md#references-to-geometry)).
- `cam_setups`' and `cam_setup_work`'s `work` gives `model_min` /
  `model_max` (work coordinates) where there are bodies. The Setup
  panel's Work Zero *Box point* shows both boxes' points as dots in the
  view (Show Points: both, the stock's or the model's); a click takes one
  (`InputDef::onToggle`).

Tests: `core/model-tests/cam/src/work_zero_box_points_tests.rs`,
`core/model/src/cam/mod.rs` `stock_point_tests`.

### Occurrences

CAM reads a reference in its component's coordinates and places it where
the occurrence it was picked in places that component: an input's
`occurrence`, a body's `{"body", "occurrence"}` in `bodies` (a body alone
is its id, `"F2.b0"`), the stock body's and the work zero point's
`occurrence`, and the axes' `z_occurrence`, `x_occurrence` and
`y_occurrence` in `wcs`. An occurrence is a path from the design's root
(`"O1/O4"`, as joints and sections keep theirs); left out for the root's
own geometry and for a component placed once (its only placement). A
component placed more than once needs it: the same face picked in each
placement gives an outline at each. Refused: a path that is gone, or one
whose component does not own the reference.

### Stock and bodies

`stock`:

- `{"kind": "around_bodies", "side", "top", "bottom"}`: the setup's
  bodies' bounding box in the work axes grown by margins; the default,
  with no margins.
- `{"kind": "fixed", "x", "y", "z", "top"}` (a mill's): a box of a bought
  size along the work axes, the bodies' box centred across and its top
  `top` under the stock's top (0 when left out); refused in words when the
  bodies do not fit: "The bodies do not fit in the 90 x 70 x 12 stock: it
  needs at least X 100." In a setup without bodies the box of the sketch
  regions, sketches, sketch curves and texts its operations pick stands for
  the bodies' (not checked to fit); before the first pick the stock is
  centred on the work zero point, else the design's origin, its top there.
- `{"kind": "round", "diameter", "length", "axis", "top"}` (a mill's): a
  round bar along a work axis, `axis` `"x"` (lying, the default), `"y"`
  (lying) or `"z"` (upright), the bodies' box centred on the bar's axis
  across and along it, its top `top` under the bar's highest point (0 when
  left out). The box round the bar is `work`'s `stock_min` and `stock_max`.
  Refused in words when the bodies themselves (not their box) do not fit:
  "The bodies do not fit in the round bar: it needs a Diameter of at least
  50 mm and a Length of at least 11 mm.", or with `top` for a bar that is
  large enough: "The bodies stick out of the round bar: it needs a Top
  Offset of at least 10 mm." A lying bar round a flat-topped body always
  needs a `top` above 0. Without bodies as `fixed`; refused on a lathe.
- `{"kind": "body", "body", "occurrence"}`.

`bodies` empty: every body as placed in the design (a component placed
twice: both placements) but the stock body and a
[reference wing](solid-features.md#wing-structure-ribs-and-spars).

### The setup's and an operation's eye

`visible` (default true; the file writes it only when false): the
toolpaths drawn in the view, the Browser's eye, kept in the design.

- A setup's: `cam_setup_edit` with `{"visible"}` alone is one undo step
  named as a body's eye (`Hide Setup 1`, `Show Setup 1`), checks nothing
  else and marks no toolpath out of date; `cam_setups` reports it on every
  setup.
- An operation's: `cam_operation_edit` with `{"visible"}` alone is its
  eye: one undo step named as a body's eye (`Hide Adaptive 1`, `Show
  Adaptive 1`), nothing checked and no toolpath out of date; a hidden
  operation still posts and simulates; `cam_setups` reports it when false.

### Out of date and failed operations

- **Fingerprint:** `cam_generate` records in each operation that computes
  the fingerprint of its inputs (`generated`: its definition and its
  setup's but the setup's eye and the values as typed, its tool, the work
  frame and stock, its values as evaluated when it is computed, the
  versions of the bodies and sketches it reads and where their occurrences
  place them). Toolpaths are not saved.
- **States** (`state` of each operation in the queries): `up_to_date`,
  `out_of_date` (the fingerprint differs: the model or the operation
  changed), `not_generated`, `suppressed`, or `failed` with its `error`.
- **Failed operations:** an operation that fails at `cam_generate` for
  its own reason (its tool not in the machine's tool library, nothing to
  cut, a value it cannot use) is given by `cam_setups` and
  `cam_operations` with `state` `failed` and its `error` in words, as
  long as its inputs are what they were at that Generate (its
  fingerprint). An edit or an undo that changes its inputs leaves the
  failure behind (`out_of_date` or `not_generated` again); one that brings
  them back brings it back, as Generate would fail the same way. A later
  successful Generate clears it; Generate of one setup changes only that
  setup's operations. Up to date and suppressed operations keep their
  states. The failures are runtime state of the open document (a side
  cache): not saved, not undone, not in the file. The application's
  Browser shows a failed operation's row in the error's color with
  "Generate could not compute it: …" in its tooltip, and Generate's
  message band says how many operations failed and, apart, how many
  setups could not be computed, each with the first one's reason.
- **A drill larger than its holes:** a drilling whose drill is over its
  holes' diameter, or over a tapped hole's tap drill by more than 0.1 mm,
  has a `warning` in words in `cam_setups` and `cam_operations` ("Drill 1:
  the Ø19.5 drill is over the tap drill Ø17.473 of its 1/2-14 NPT holes:
  the thread would be shallow."), whatever its state, so also in a design
  just opened; `cam_generate` gives them as the setup's `warnings`, as
  `cam_post` does. The operation is computed as it is and never changed;
  `oversize_ok` in its `kind` ends the warning. None on a lathe. The
  Browser shows the row in the warning's color with the words in its
  tooltip.
- **A setup's error:** a setup that cannot be computed at all has its own
  `error`, in `cam_setups` and in `cam_generate`'s answer alike: its
  `work`'s error (the work frame or the stock not found, a lathe's bar too
  short), or, on a setup with no machine while it has an operation that
  is not suppressed, "Choose a machine for the setup: the tools are in its
  tool library.". Generate lists its operations failed with that reason,
  but they are not marked failed in `cam_setups` (the failure is the
  setup's; the setup's `work` gives a work frame's error). The error goes
  when a machine is chosen, when every operation is suppressed or deleted,
  and with the undo of the change that took the machine away; a setup
  with no operations has none. The Browser marks the setup's row with it
  in the error's color.

Code: `core/model-cam/src/document/cam.rs` (`CamFailures`, `generate_cam`,
`cam_operation_json`, `cam_setup_json`),
`core/model-cam/src/document/cam/turning.rs` (`generate_turning`),
`app/browser/BrowserPanel.cpp`, `app/cam/MainWindowCam.cpp`
(`generateCam`). Tests:
`core/model-tests/cam/src/generate_failures_2841_tests.rs`,
`core/model-tests/cam/src/setup_error_2891_tests.rs`,
`tools/ui-cam-generate-failures-reported-test.sh`.

### Duplicating an operation

`cam_operation_duplicate` puts a copy of an operation right after it in
its setup (or in another setup), to change and use again:

- The copy keeps every saved value and reference of the operation (kind,
  tool, inputs, depths, heights, speeds and feeds, stepover, stock to
  leave, direction, entry, tabs, lead, suppressed, a rest machining's
  source) and gets a new id. Editing either leaves the other as it is.
- A rest machining that follows a chosen operation, and a V-Carve
  Clearance, follow the same operation as the original; in another
  `setup` the copy follows none, and the user chooses one there. Several
  operations that follow each other are copied together by
  [`cam_operations_paste`](#cam-copies-of-operations-and-setups).
- Its name is the operation's with the next number no operation of the
  design has: " (2)", " (3)" when " (2)" is taken (compared without
  case). A copy of a copy numbers from the same name: duplicating
  `Contour 1 (2)` gives `Contour 1 (3)`. Duplicating `Contour 1` twice
  gives the order `Contour 1`, `Contour 1 (3)`, `Contour 1 (2)`,
  `Contour 2`.
- It is `not_generated` until the next `cam_generate`, which computes it
  from its own values.
- One undo step, `Duplicate CAM Operation`, takes the copy away.
- A manual G-code block placed after the operation stays after it, so it
  comes before the copy.
- A copy of a pattern's operation is in the pattern
  ([toolpath patterns](#cam-toolpath-patterns-and-sort-by-tool)); one put
  in another `setup` is in no pattern there and is checked as a move into
  that setup is (its tool on that machine, the flips).
- Refused, the setup unchanged: an operation the design does not have
  ("There is no such CAM operation."), and a setup that already has its
  most operations ("A setup has at most 256 operations.").

The application's Browser has **Duplicate** on an operation's right-click
menu; the copy's row comes right below the operation's.

Code: `core/model-cam/src/document/cam.rs` (`duplicate_cam_operation`,
`duplicate_name`), `app/browser/BrowserController.cpp` (the operation's
menu). Tests: `core/model-tests/cam/src/duplicate_3019_tests.rs`.

### CAM setup and operation commands

| Command | Fields | Result |
|---|---|---|
| `cam_setup_add` | `setup`: `{name, bodies, stock, wcs, work_offset (1-6: G54-G59), safe_height, machine, dialect, post, probe_work_zero, notes (for the operator: on the setup sheet and as comments after the setup's name in a milling program; "" clears them), placement, visible, patterns}`, each optional (`Setup <n>`, the design's only machine, 15 mm above the stock, shown); a lathe setup's own fields in [CAM: turning on a lathe](#cam-turning-on-a-lathe) | `{"setup": id}`; undo `Add CAM Setup`. Refused: an unknown machine, a body not at the marker, a reference or value that does not resolve, an occurrence that is gone or missing (a component placed twice) |
| `cam_setup_edit` | `setup` (id or name), `changes` (the fields of `cam_setup_add`; `machine`, `dialect` and `placement` null to clear; `patterns` all of them, `[]` clears them) | `{}`; undo `Edit CAM Setup`; `{"visible"}` alone: undo `Hide <setup>` / `Show <setup>`, none when unchanged. Refused: a `dialect` set to one MitCad does not write for ("MitCad does not write G-code for that controller."); one the design file had (another build's) stays through other changes and `cam_post` refuses it |
| `cam_setup_delete` | `setup` | `{}`; with its operations; undo `Delete CAM Setup` |
| `cam_setup_move` | `setup`, `index` | `{}`; undo `Move CAM Setup` |
| `cam_setup_sort_by_tool` | `setup` (a mill setup) | `{changed, tool_changes, tool_changes_before, kept: [{operation, after, why}], seconds_before, seconds_after}` ([Sort by Tool](#sort-by-tool)); undo `Sort CAM Operations by Tool`, none when the order stays. Refused on a lathe setup ("Sort by Tool sorts a mill setup's operations: a lathe setup keeps its order.") and when an operation's toolpath fails ("Sort by Tool needs the setup's toolpaths: …") |
| `cam_operation_add` | `setup`, `operation` (`kind` and `tool` needed; [the operation's fields](#cam-an-operations-fields)), `index` (last when left out) | `{"operation": id}`; named `Pocket 2` and the like unless `name`; undo `Add CAM Operation`. Refused: a tool the setup's machine lacks, an input whose body or sketch is not at the marker, a field on an operation it is not for (in the words of its section), a ramp or helix on facing or drilling |
| `cam_operation_edit` | `operation`, `changes` (its fields; the optional values null to clear), `setup` (another setup to move it into with the changes, last there) | `{}`; undo `Edit CAM Operation`. With another `setup` the operation is checked as it will be there: `changes` may name that setup's tool and [points profile](#operations-that-follow-a-points-profile). `{"visible"}` alone is the operation's [eye](#the-setups-and-an-operations-eye). A change of `inputs` without `flipped_outlines` carries the flips by outline ([a Contour's outlines](#a-contours-outlines-and-their-sides)) |
| `cam_operation_delete` | `operation` | `{}`; undo `Delete CAM Operation` |
| `cam_operation_move` | `operation`, `index`, `setup` (another setup to move it into) | `{"needs_picks": [name]}`: the operation when it left its [points profile](#operations-that-follow-a-points-profile) behind in the other setup, else empty; undo `Move CAM Operation`. Refused: a move that splits a toolpath pattern's run |
| `cam_operation_duplicate` | `operation`, `setup` (another setup to put the copy in), `index` (its place there; past the end: last) | `{"operation": id}`: [a copy](#duplicating-an-operation) right after it, or in `setup` at `index`; undo `Duplicate CAM Operation` |
| `cam_generate` | `setup` (every setup when left out), `operations` (only these operations of one milling setup, each with every earlier operation of it, which it may follow; the later ones are not computed and go out of date where they follow them; the setup is the one they are in when left out) | `{"setups": [{id, name, operations: [{id, name, state (up_to_date, failed, suppressed), cut_length (mm), duration (minutes), moves, notes, resolved_bottom, bottom_source, warnings, error}], findings, spatial_checks_skipped, checks_partial, warnings, error}]}`; undo `Generate Toolpaths` when a fingerprint changed. A setup's `warnings`: its drills larger than their holes, left out without any. `findings`: the machine check's, then for each operation whose rapids cut the uncut stock when it runs on its own `{kind: alone, message, operation (index in the program), move, at}`, and those of a pattern's copies with `copy`; `spatial_checks_skipped` ([the machine check](#cam-posts-machines-and-tool-libraries)) on a milling setup; `checks_partial` with `operations`, or when an operation failed or the program cannot be built: the checks saw that part of the program only (Simulate and Post check it whole; [the machine check](#cam-machines-and-the-machine-check)); `error`: the setup's own (its work frame, or no machine). An operation's failure stays in `cam_setups` until its inputs change. Refused with `operations`: none named ("Name the operations to generate."), an operation not there ("There is no operation 7.", "The setup Setup 1 has no operation 7."), a lathe setup ("A lathe setup is generated whole: generate the setup.") |

### CAM setup and operation queries

| Query | Fields | Result |
|---|---|---|
| `cam_setups` | | `setups`: each setup's fields (`visible` always) with `operations` (each with its `state`, `tool_name`: the name of its tool in the setup's machine, left out where the machine has no such tool, `warning`: its drill is larger than its holes, in words), `work` (`{origin, x, y, z}` in model coordinates, `stock_min`, `stock_max`, `model_min`, `model_max`, `bodies_top`, `safe_z` in work coordinates, with a mill's round bar `stock_bar`: `{axis, diameter, length}`, the bar in that box; or `{error}`), `effective_dialect`, the toolpath patterns' values as they come to now and their `copies`, or `error`, and `warning` ([Toolpath patterns](#toolpath-patterns)), and, when the setup cannot be computed, its own `error`; `machines`: `[{id, name, controller, tools}]` |
| `cam_setup_work` | `setup` (id or name; a new setup when left out), `changes` (the fields of `cam_setup_add` / `cam_setup_edit`) | `work`: the work that setup would have with those fields, as `cam_setups` gives it (`{error}` where a setup kept with them cannot be machined: a bar shorter than the part, no spindle axis), or `{error, refused: true}` with the reason the fields would be refused; the design is unchanged (the setup panel draws its work zero from it and warns with the `error`); with `patterns` in the `changes` also `patterns`, the rows `cam_setups` would give them ([Toolpath patterns](#toolpath-patterns)) |
| `cam_operations` | `setup` | `{setup, operations}` as `cam_setups` gives them |
| `cam_toolpaths` | `setup`, `operations` (ids; all when left out), `moves` (`false`: each toolpath's number of moves in place of the list, no findings; true when left out) | `{setup, work, operations: [{id, name, state, toolpath: {moves: [{kind: rapid \| line \| arc, to, feed, center, ccw}]}, tool, spindle_rpm, cut_length, duration, bounds, work_offset, resolved_bottom, bottom_source, warnings, error}], findings, spatial_checks_skipped, checks_partial, spindle_nose}`: computed when asked, in work coordinates (`work` places them in the model); `findings` the machine check's (`{message, operation, at}`) of the operations that computed, with `checks_partial: true` when an operation failed or the program cannot be built ([the machine check](#cam-machines-and-the-machine-check)); with `"moves": false` each `toolpath` is `{moves: <their number>}`, a lathe operation has no `turn_path`, `source_moves`, `work_toolpath` or `live.path`, the checks do not run (no `findings`, no `checks_partial`), and everything else is as in the full answer; the readouts Simulate shows in [Simulate's readouts](#simulates-readouts) |
| `cam_simulate` | `setup`, `until` (`{operation (id), move (index in its toolpath), copy}`; the end when left out), `frames` (moves to take snapshots after, at most 1000), `resolution` (mm), `max_nodes`, `tolerance` (thicknesses up to it count as none; 0.01 mm), `result` (`heights`, the default, or `remaining`), `alone` (also each operation run on its own from the uncut stock; false) | `{setup, work, grid: {origin, step, nx, ny, bottom, top}, until (the last move cut), rapid_cuts: [{message, operation, move, leg, depth, at}], loose_pieces: [{message, size: [w, h], at: [x, y], area (mm²), operation}] (the pieces cut free with nothing holding them; `operation`, the one that frees it, when known), removed (mm³), lowest}`; with `alone`: `rapid_cuts_alone` (the same fields: each rapid that cuts the stock when its operation is the program's only one, from the uncut stock); with `heights`: `initial` and `heights` (runs before and after), `frames: [{operation, move, runs}]` (each the changes since the snapshot before, the first since `initial`) and `part` (runs; with bodies); with bodies: `remaining: {tolerance, max, mean, volume, area, thickest: [{at, model, thickness}], gouge, gouges, beside, beside_volume, part_nodes, beside_nodes}` (the places in work coordinates and in the model, the thickest first, apart by the smallest tool's diameter); a pattern's operations' rows and places carry `copy`. Refused while an operation fails ([stock simulation](#cam-stock-simulation)) |
| `cam_auto_bottom` | `setup` (id or name), `operation` (its fields as `cam_operation_add` takes them, `kind` needed; with `edited`, the changes as `cam_operation_edit` takes them), `edited` (the id of the saved operation the fields change; a new operation when left out) | `{resolved_bottom, bottom_source}` (work Z in mm; `explicit`, `picked_floor`, `blind_hole`, `stock_cutout` or `legacy_stock_bottom`, the last with the saved operation's `warnings`); `{error}` when the picks do not establish a depth (the same words as Generate's); `{}` for other operations and on a lathe. Refused: an unknown setup or operation, a new operation without `kind` ([Automatic Bottom](#automatic-bottom-in-milling)) |
| `cam_operation_auto` | `setup` (id or name), `operation` (the id of the operation edited; a new one when left out), `changes` (the fields of `cam_operation_add`'s `operation`, a new one's with `kind` and `tool`; of `cam_operation_edit` for an edited one) | `values`: `{field: entry}` for the fields that can be worked out ([Auto values](#auto-values-of-empty-fields)). Refused only for a setup or operation that is not there, or a new operation without `kind` or `tool` |
| `cam_contour_outlines` | `setup` (id or name), `operation` (the id of the operation edited; a new one when left out), `changes` (the fields of `cam_operation_add`'s `operation`, a new one's with `kind`; of `cam_operation_edit` for an edited one), `flipped_for` (optional: the `inputs` the flipped outlines of `changes` are numbered for, when the picks changed since) | `outlines`: `[{number, closed, flipped, side, at, toward}]` in their order, `side` the one each is cut on, a closed one's `at` the point halfway along it and `toward` the unit direction from there to that side (an open one's too when its part side can be told), in model coordinates (the Contour panel's arrows); `flipped_outlines`: the operation's flips after the changes, carried by outline from `flipped_for`'s inputs (or, for an edit's changed `inputs` without `flipped_outlines`, from the saved operation's) onto the new ones; `outlines` empty on the line, for another operation and on a lathe; `error` in words when the outlines cannot be read, a flip cannot be carried or a flipped number is past the outlines. The design is unchanged ([a Contour's outlines](#a-contours-outlines-and-their-sides)) |
| `cam_edge_path` | `setup`, `body`, `picked` (edge names), `brought` (none; those of them nobody clicked), `to` (an edge name; left out: close them), `small` (false), `occurrence`, `any_height` as for `cam_edge_chain` | `{edges, closed, across}`: the edges between the picked ones ([Select Chain](#select-chain-the-outline-of-an-edge)) |
| `cam_edge_chain` | `setup` (id or name), `body`, `edge` (its name), `occurrence` (the path it was picked in, as an operation's input; left out: the body's only placement), `any_height` (true for the Boundary of a 3-axis operation; false) | `{face, edges}`: the level face's name and the loop's edge names in order ([Select Chain](#select-chain-the-outline-of-an-edge)) |
| `cam_height_of` | `setup`, `at` (a vertex, a sketch point, a point, an edge or a face, as an operation's inputs name them), `occurrence` | `{z}`: the work Z, in the setup's work coordinates ([a height picked in the model](#a-height-picked-in-the-model)) |
| `cam_holes` | `setup` (a milling setup), `operation` (a drilling edited), `changes` (its fields as `cam_operation_edit` takes them; a new one's with `kind` and `tool`), `tool_search` (`{smaller, larger, skip}`: the drill for the holes) | `{holes, groups}`, with a drilling also `drilled`, with `tool_search` also `tool`; the design unchanged. Refused on a lathe setup ([the holes of a setup's bodies](#the-holes-of-a-setups-bodies)) |
| `cam_hole_plan` | `setup` (a milling setup), `min`, `max` (the diameters taken), `tool_search`, `spot` (Spot + Drill; on when left out), `spot_diameter` (the smallest drill's when left out), `skip_groups` (group indices unticked), `tools` (`[{group, tool}]`: a group's tool chosen by its machine number), `spot_tool`, `tap` (tap the tapped groups after their drills; on when left out), `tap_clearance` (mm a tap keeps above a blind hole's bottom; left out, at least three pitches above the last of the hole's full width), `material` (the material a made tool's speeds are for when the setup has none; the setup is not changed) | `{rows, spot, tools, operations, message}`: Make Hole Operations' plan ([Make Hole Operations](#make-hole-operations)); the design is unchanged. Refused on a lathe setup ("Make Hole Operations is for a mill setup: a lathe setup drills on its axis.") |
| `cam_setup_sheet` | `setup`, `design` (the design's name, to head the page), `version` (`{number, date}`: the design's version, named on every page) | `{title, html}`: the setup's sheet for the operator as one HTML page to print ([setup sheet](#cam-the-setup-sheet)). Refused for a setup without a machine ("Choose a machine for the setup: the tools are in its tool library.") |
| `cam_setup_sheet_labels` | none | `{labels}`: the setup sheet's words in English, each a message the application translates as it does the model's, to send back as `cam_setup_sheet`'s `labels` ([setup sheet](#cam-the-setup-sheet)); the Sanity Check's words too |
| `cam_sanity_check` | `setup`, `design`, `version`, `labels`, `resolution`, `max_nodes`, `leftover`, `tolerance`, `reviewed`, `posted` | `{setup, title, html, passed, flags, compare, reviewed}`: the setup's report before posting, and the saved file against the reviewed program ([Sanity Check](#cam-the-sanity-check)) |

Code: `core/model/src/cam/` (types, machine library),
`core/model-cam/src/document/cam.rs`, `core/model-api/src/cam.rs`. Tests:
`core/model-tests/cam`, `core/model-cam/src/cam/outline.rs`.

## CAM: an operation's fields

The fields of `cam_operation_add`'s `operation` and of
`cam_operation_edit`'s `changes`. An optional field is left out of the
file when unset, and an operation without it saves, generates and posts
as it reads; `null` in an edit clears it.

### Operation kinds

`kind` (the milling kinds; a lathe's in [CAM: turning on a lathe](#cam-turning-on-a-lathe),
Router Edge milling in [Router Edge](#router-edge-router_edge)):

- `{"type": "facing"}`.
- `{"type": "contour", "side": "outside" | "inside" | "on"}`:
  [Contour](#cam-contour).
- `{"type": "pocket"}`: [Pocket](#cam-pocket-and-stock-contours).
- `{"type": "drill", "peck", "chip_break", "canned_cycle", "cycle",
  "dwell", "peck_reduction", "min_peck", "tip_through", "break_through",
  "holes"}`: [Drill](#cam-drill-and-holes).
- `{"type": "adaptive", "max_engagement" | "optimal_load",
  "transition_type", "min_cutting_radius", "no_engagement_feed",
  "lift_height", "both_ways", "min_ramp_diameter", "max_ramp_stepdown",
  "ramp_clearance", "rest"}`: [Adaptive Clearing](#cam-adaptive-clearing).
- `{"type": "rest", "from_tool", "source"}`:
  [Rest Machining](#cam-rest-machining).
- `{"type": "chamfer_2d", "side": "outside" | "inside", "width",
  "tip_offset", "clearance"}`: [2D Chamfer](#cam-2d-chamfer).
- `{"type": "helical_bore", "pitch", "angle", "finish", "holes"}`:
  [Helical Bore](#cam-helical-bore).
- `{"type": "thread_mill", "thread", "diameter", "pitch", "starts", "side",
  "left_hand", "depth", "tip_radius", "passes", "constant_area",
  "spring_passes", "break_through", "holes", "already_drilled"}`:
  [Thread Milling](#cam-thread-milling).
- `{"type": "deburr", "edges", "width", "tip_offset", "min_angle",
  "passes", "only", "exclude_holes", "clearance"}`:
  [Deburr](#cam-deburr).
- `{"type": "roughing_3d", "adaptive", "fine_steps", "fine_step_down",
  "deep_first", "wide_where_shallow"}` (and with `adaptive` the settings of
  `adaptive`), `{"type": "raster_finish", "angle", "slope"}`,
  `{"type": "waterline_finish", "slope", "ramp"}`:
  [CAM: 3-axis operations](#cam-3-axis-operations).
- `{"type": "horizontal_finish"}`:
  [CAM: Horizontal Finishing](#cam-horizontal-finishing).
- `{"type": "round_finish", "pattern", "center", "outside_in",
  "stepover_radius", "slope"}`: [Round Finishing](#cam-round-finishing).
- `{"type": "slope_finish", "areas", "slope", "overlap", "exclude_flats", "contact_only",
  "slope_from", "slope_to", "cusp", "order", "by_depth", "spiral_steep",
  "shallow", "spiral_shallow", "angle", "both_ways",
  "no_engagement_feed", "avoid_clearance"}`:
  [Slope Finishing](#cam-slope-finishing).
- `{"type": "v_carve"}`, `{"type": "v_carve_clearance", "v_carve"}` and
  `{"type": "inlay", "half", "pocket_depth", …}`: [V-Carve](#cam-v-carve),
  [V-Carve Clearance](#cam-v-carve-clearance), [Inlay](#cam-inlay).
- `{"type": "texture", "seed", "min_depth", "max_depth", …}`:
  [Texture](#cam-texture).

### Tool and inputs

- `tool`: the number in the setup's machine's library. Generating refuses
  a cutter the kind does not take: a flat or bull nose end mill, Drill
  any; a contour with `side` `on` also an engraving cutter or a chamfer
  mill, its tip on the outlines; a 2D Chamfer only these.
- `inputs`:
  - `{"kind": "stock"}`;
  - `{"kind": "face", "body", "face"}`: a planar face level with the work
    plane, its loops at its height (a 3-axis operation's boundary takes a
    face of any shape: [CAM: 3-axis
    operations](#cam-3-axis-operations));
  - `{"kind": "region", "sketch", "region"}`: a sketch profile;
  - `{"kind": "edges", "body", "edges"}`;
  - `{"kind": "curves", "sketch", "curves": ["c3"]}`: the sketch's curves
    by id. A sketch text's id is refused with `A CAM operation cannot
    follow a sketch text: Explode Text turns it into sketch curves to pick
    instead.` (`sketch.explode_text` makes a text curves), any other name
    that is no curve's id with `An input of sketch curves names the
    sketch's curves by their ids, as the sketch query lists them.`
    (`text_outline_2588_tests`);
  - `{"kind": "point", "at"}`: a hole, a point reference or a cylindrical
    face's axis; for a [Helical Bore](#cam-helical-bore) a hole's wall, a
    circular edge or a sketch circle. A point on a part's sketch or
    construction point becomes `{"point": [x, y, z]}` where it was when the
    part's component is taken in ([Replace with a Link and Flatten](assemblies.md)),
    with `copies_of`, the bodies the part gave: on a nest's sheet the point
    goes with their copies. A typed text keeps it too. An edit that gives
    the same point without `copies_of` keeps it;
  - `{"kind": "body", "body", "occurrence"}`: the 3-axis operations'.
  - `{"kind": "avoid", "body", "face", "occurrence"}`: a face Slope
    Finishing keeps away from.

  Each but the stock with its `occurrence` ([Occurrences](#occurrences)).
  Edges of the operation must be level with the work plane ("Edges of the
  operation are not level with the work plane."), but a 2D Chamfer's
  ([along a sloped edge chain](#cam-2d-chamfer)).

### Depths, heights and passes

- `depths` `{top, bottom, step_down}`.
- `heights` `{clearance, retract, feed}`. **Feed Height** (`feed`, a value
  or an expression in millimetres, work Z): the rapid down before a
  plunge or an entry (a helix, a ramp, a lead) ends there and the plunge
  feed starts there; the lifts between passes stay at the Retract Height.
  Left out: at the Retract Height. It must be between the Top and the
  Retract Height ("The feed height must not be below the top.", "The feed
  height must not be above the retract height.", in the operation's
  error). Facing, Contour, 2D Chamfer, Pocket, Adaptive Clearing, Rest
  Machining, Helical Bore, 3D Roughing, Raster, Waterline and Horizontal
  Finishing use it (an
  Adaptive Clearing's Ramp Clearance Height no higher than it); Drill does
  not (its retract height is the cycle's R plane), nor the lathe's
  operations. Tests: `core/cam/src/ops/feed_height_tests.rs`.
- `stepover`: Pocket, Facing, Helical Bore and the 3-axis operations use it. Adaptive
  Clearing and Rest Machining do not (neither engine uses one): a
  `stepover` saved with them is read, kept and written as it is and does
  not change their toolpaths or make them out of date; the application's
  panel shows no Stepover for them, and an edit there sends `stepover`
  null, which clears a saved one.
- `stock_to_leave`: the walls' (the panel's Radial (wall) Stock to
  Leave). `axial_stock_to_leave` (Axial (floor) Stock to Leave, on
  Contour, Pocket, Adaptive Clearing, Rest Machining and Helical Bore):
  the bottom cut this much higher, the floor left for a finishing pass; zero or more,
  refused when it reaches the top; none: 0, the bottom as it is. On 3D
  Roughing what the bodies' floors keep (none: the `stock_to_leave`, as
  on the walls), on Horizontal Finishing what each level area keeps
  (none: 0). Off those operations: "Axial (floor) Stock to Leave is for
  contours, pockets, adaptive clearing, rest machining, 3D roughing,
  horizontal finishing and helical bores."
- `cutting` `{spindle_rpm, feed, plunge_feed, ramp_feed}`: the tool's
  where left out; `ramp_feed` the feed of ramps and helixes going down,
  empty 70 % of the feed; an operation made before it, without
  `ramp_from_feed: true`, ramps at the plunge feed.
- `direction` (`climb`, `conventional`), `spindle` (`cw`, `ccw`),
  `coolant` (`off`, `flood`, `mist`, `air`).
- **Defaults:** the top is the stock's top; the bottom is the parts' top
  for facing and a pocket face's or profile's height for the clearing
  operations (milling Contour and Drill: [Automatic
  Bottom](#automatic-bottom-in-milling); the 3-axis
  operations: the stock's bottom). The step down is the calculator's for
  the setup's stock material and machine ([Auto values of empty
  fields](#auto-values-of-empty-fields)), without a stock material the
  smaller of the tool's flute length and diameter (drilling: the flutes, or
  a diameter per peck); the clearance the setup's safe height above the stock and
  the retract 2 mm above the top. Arcs about the tool axis stay arcs
  (G2/G3).

### Entry, leads and tabs

- `entry`: `{"kind": "plunge"}`, `{"kind": "ramp", "angle"}` or
  `{"kind": "helix", "radius" | "diameter", "angle"}`. Refused on facing
  and drilling.
  - **Helical Ramp Diameter:** `diameter` gives the helix by the diameter
    of the circle the tool's center follows (a length, more than 0, else
    refused with "The Helical Ramp Diameter must be more than 0."). It is
    taken in place of `radius` when both are given; the engine takes the
    radius, half of it, so a `diameter` cuts what half of it as a `radius`
    cuts. A helix with neither turns at a quarter of the tool's diameter.
    The Pocket, Adaptive Clearing and 3D Roughing panels write `diameter`
    (the Contour and Rest Machining keep `radius`), so an edit there turns
    a saved radius into the equal diameter: a plain value doubled in its
    unit (`"1.5 mm"` gives `"3 mm"`), an expression kept and doubled
    (`"hr"` gives `"(hr) * 2"`).
  - **No room for it:** a ramp runs along at least the tool's radius of
    the cut, a shallow level at less than `angle`. Where the cut is shorter
    than that and no helix fits, the tool goes straight down, and the
    operation's `notes` say so with the places ("The tool goes straight down
    in 2 places: the cut is too short there for a ramp. Use an end mill that
    cuts at its center."): Contour, Pocket, Rest Machining, 3D Roughing, 3D
    Adaptive Clearing, V-Carve Clearance, and Adaptive Clearing with a ramp
    (its helix has a note of its own).
  - Entries, holding tabs (laid out by their `count`, by their `spacing`
    or at their `positions`) and leads go to the engine's contour,
    pocket and rest as they are.
- `lead` `{radius, linear, kind}`: `linear` the Linear Lead-In Distance
  (none: 0); `kind` `arc` (default), `perpendicular` or `straight`.
  `lead_out` (a Contour's or 2D Chamfer's lead out of its own, the same
  fields; none: Same as Lead-In).
- `entry_positions` (a Contour's or 2D Chamfer's Entry Positions: `point`
  inputs); Generate's operation `notes` say when one is not used.
- `predrill_positions` (Adaptive Clearing's Predrill Positions on a mill
  setup: `point` inputs, a hole by its edge): a closed area with one in it
  is gone down into there, straight at the plunge feed, with no helix or
  ramp, and cleared from there out. The pick is trusted, no hole is looked
  for. `notes` say of each one used which hole it needs ("The tool goes
  straight down at a predrill position: drill a hole there first, at least
  6 mm wide and down to Z-8 mm."), with the point as its place and its work
  X and Y in the detail (a placed tail, as a refusal's raw `error` has), and
  when one is not used, why, the same way ("A predrill position is not used:
  it is outside the areas."). A note, a refusal or a tapping's finding with
  a height gives it in millimeters with the unit ("Starts at Z-2 mm, …");
  its detail has the height alone ("Starts at Z-2, …"). On another operation
  "Predrill Positions are for Adaptive Clearing.".
- `tabs` `{count, width, height, shape}`, with `spacing` or `positions` in
  place of `count`: a Contour's holding tabs; on another operation "Holding tabs are for
  contours.". `count` gives each outline that many tabs (1 to 64, else
  "An outline has 1 to 64 holding tabs."); `spacing` (a length value, a
  parameter too) a tab about every `spacing` mm along each
  outline, `round(length / spacing)` of them and at least one, so a long
  outline gets more than a short one. A spacing of 0 or less is refused
  with "The spacing of the tabs must be more than zero." (an expression
  when Generate evaluates it), both or neither with "Holding tabs are
  laid out by their count or by their spacing, not both." and "Holding
  tabs need their count, their spacing or their positions.". Tabs that do
  not fit along an outline fail at Generate with "The tabs do not fit
  along an outline; use fewer or narrower tabs.". The operation reports
  the field it was given back; a file of before the spacing (`count`)
  reads and saves as it was and its toolpaths stay up to date.
  - `positions` (a list of `point` inputs, `{"kind": "point", "at":
    {"point": [x, y, z]}}` or any other point reference, with its
    `occurrence`): one tab for each, centered at the place of its nearest
    outline nearest the point; an outline without one gets no tabs. An
    empty list, another kind of input, and a `count` or `spacing` beside
    it are refused in words, as is a lathe's operation round the spindle
    axis. At Generate placed tabs that overlap ("Two placed tabs overlap;
    move them apart or make the tabs narrower."), that do not fit where
    they are, or that lie over an entry position fail with the place; they
    are never moved.
  - `shape`: `flat` (default, left out when saved) or `triangular` (the
    tool climbs along the outline to `height` at the tab's middle and
    down again, never straight up), with any of the three.

### Notes, name and suppression

- `notes`: a string, lines split by `\n`; `""` clears them, trailing
  blanks trimmed. Kept as the operation's `notes` (left out of the file
  and of `cam_data` when empty), written by every milling post as one
  comment line each after the operation's name comment (empty lines
  skipped; not where the post's comments are off). The fingerprint leaves
  them out: an edit of the notes alone keeps the toolpath up to date.
  Turning operations do not write them. Tests:
  `core/model-tests/cam/src/operation_notes_b4_tests.rs`.
- `name`, `suppressed`, `visible` ([the eye](#the-setups-and-an-operations-eye)).

### Automatic Bottom in milling

An explicit `depths.bottom` always takes precedence. For a new operation,
an empty bottom uses a common selected floor for Contour or a common
identifiable blind-hole depth for Drill. An Outside Contour of the stock
outline or a body's exterior top outline cuts to stock bottom. An Inside
or Outside Contour whose inputs are all edges takes the depth of the
opening beside them ([Auto Bottom on picked edges](#auto-bottom-of-a-contour-on-picked-edges)).
If the picks do not establish a single safe depth, set an explicit
bottom: "Auto Bottom needs level floor faces, edges beside an opening, or
an outside contour on a top face. Set Bottom explicitly for this
selection."

A saved operation without `auto_bottom_from_selection: true` keeps the
stock bottom (`legacy_stock_bottom`). Set that field in
`cam_operation_edit` to opt in; leaving it out of an edit preserves the
saved setting. A new milling Contour or Drill resolves from its picks.

Successful milling Contour and Drill entries in `cam_generate` and
`cam_toolpaths` include `resolved_bottom` (work Z in mm) and
`bottom_source` (`explicit`, `picked_floor`, `blind_hole`, `stock_cutout`
or `legacy_stock_bottom`). The stock-bottom rule also returns `warnings`
on that operation. Preview and posting use the same depth calculation.

**Before an operation is kept:** `cam_auto_bottom` gives the depth a
milling Contour or Drill cuts to with its Bottom left empty, as Generate,
the toolpath preview and the post resolve it, for an operation that is
not added or changed yet; the operation panels show the same depth in the
empty Bottom field, read with `cam_operation_auto`. Nothing is changed.

Code: `core/model-cam/src/document/cam/depths.rs` (`cam_contour_bottom`,
`cam_auto_bottom_json`, `cam_auto_bottom`), `core/model-api/src/cam.rs`
(`AutoBottomQuery`). Tests: `core.model.cam` (`auto_bottom_tests.rs`: the
query on the plate before each operation is added, a saved operation
before and after its opt-in), `cli.cam_auto_bottom`
(`tools/cli/cam-auto-bottom-test.py`: the plate on the geometry kernel,
the deepest posted Z of each operation, the query's answers, an explicit
Drill Bottom through the plate, and Contours on picked edges) and
`tools/ui-cam-auto-bottom-test.sh` (the Contour panel's Bottom,
Generate's message and a saved operation's opt-in).

#### Auto Bottom of a contour on picked edges

A milling Contour with side `inside` or `outside`, every input of kind
`edges` (closed outlines or open ones), an empty `depths.bottom` and
`auto_bottom_from_selection: true` resolves its Bottom from the opening
beside the edges, the same in `cam_generate`, the toolpath queries,
`cam_auto_bottom` and `cam_operation_auto` (one function):

- The outlines are looked at in several places along each piece (one per
  5 mm, 3 to 12 a piece; the middle of each piece only when the outlines
  have more than 64 pieces). At each place a vertical line 0.05 mm to
  either side of the outline, from 0.05 mm above the edge down to below
  the stock, is crossed with every picked body, each placed by its
  occurrence in the setup's work coordinates (a placement that is not a
  rigid motion or a mirror is refused). A side is the part when it starts
  in material or meets it within 0.05 mm of the edge's height; else it is
  open, with the first material it meets as its floor, or none (through).
- One side open: its floor, which must be met at the same height 0.15 mm
  from the edge too (level; a fillet or slope at the wall's foot is
  refused), gives `picked_floor`; an opening through gives the stock's
  bottom, `stock_cutout`. The open side must be the one the contour cuts
  (inside the outline for `inside`, outside for `outside`), else "The
  opening beside the picked edges is on the other side of the contour.
  Choose the other side, or set Bottom explicitly for this selection."
- The part on both sides (the lower edge of a wall, on a floor): the
  edge's own height, `picked_floor`.
- Every place must give the same depth (within 1e-6 mm), below the cut's
  top and not below the stock's bottom; the source is `stock_cutout` when
  all places cut through, else `picked_floor`. Otherwise, and when both
  sides are open: "Auto Bottom finds no single depth under the picked
  edges. Set Bottom explicitly for this selection."
- An open outline (one edge or an open chain) has no inside: cut
  `outside`, the tool runs on its side away from the part, the opening's,
  and takes the depth there; cut `inside`, it runs on the part's side and
  is refused with the other-side message. Each outline is checked on the
  side it is cut on, a flipped one (`flipped_outlines`) on its flipped
  side; a lone outline's own side decides, so a flipped exterior is no
  cut-out.
- On the Line, faces, sketch picks and mixed picks follow the general
  rules above; an explicit Bottom, the Drill's rule and saved operations
  without `auto_bottom_from_selection` are not affected.

Code: `core/model-cam/src/document/cam/depths/edges.rs` (`cam_edges_bottom`),
called from `cam_contour_bottom` in `core/model-cam/src/document/cam/depths.rs`.
Tests: `core/model-tests/cam/src/auto_bottom_edges_3015_tests.rs` (a
4 mm pocket's top and floor edges, a through-slot's top and bottom edges,
a block's outside edges, picks at different depths, a floor that steps
along an edge, the wrong side, On the Line, mixed picks, an explicit
Bottom, the panel and Generate; one side edge, a pocket wall, a slot wall,
two sides as an open chain, Inside refused, flipped open outlines, the
panel and Generate on an open edge), with the mock kernel's `openings`;
`cli.cam_auto_bottom` (`tools/cli/cam-auto-bottom-test.py`) on the
geometry kernel: the plate's pocket top and floor edges (-4), a
through-slot's top and bottom edges and the plate's outside top edges
(-10, `stock_cutout`), the pocket's and the slot's edges together and On
the Line refused, a body in a component turned and moved, in a setup of
its own by its occurrence (its pocket's floor in work coordinates), and
the deepest toolpath and posted Z of each at the resolved Bottom.

### Auto values of empty fields

`cam_operation_auto` gives the values a milling operation takes for its
empty fields, before anything is generated; the operation panels show
them as their Auto values. They are worked out by the code the toolpath is
computed with, so Generate, the toolpath preview and the post cut with
them. The design is unchanged.

```json
{"query": "cam_operation_auto", "setup": 1,
 "changes": {"kind": {"type": "pocket"}, "tool": 1,
             "inputs": [{"kind": "face", "body": "F1.b0", "face": "F2:bottom"}]}}
```

An entry is `{value, source}` in millimetres (work Z for the heights and
depths, millimetres per minute for the feeds, rpm for the spindle speed);
`source` is `set` for a value the operation sets. The fields and the
sources of their empty values:

- `top`: `stock_top`. `clearance`: `safe_height` (the setup's).
  `retract`: `above_top` with `above` (2 mm over the top; a rigid tapping three of the
  tap's pitches when that is more), or `clearance`
  when that is lower. `feed_height`: `retract` (the Retract Height's
  value) when not set.
- `bottom`: `bodies_top` (Facing: the top of the bodies, when it is below
  the top); `picked_floor`, `stock_cutout` or `legacy_stock_bottom`
  (Contour); `blind_hole` or `legacy_stock_bottom` (Drill); `picks`
  (Pocket, Adaptive Clearing, Rest Machining: the depth of the picks);
  `followed_picks` (a Rest Machining that follows a chosen operation and
  has no areas of its own: the depth of the chosen operation's, which its
  toolpath cuts; none while the chosen operation cannot be followed, as
  Generate then refuses it); `stock_bottom` (the 3-axis operations). A
  clearing whose regions lie at different depths gives `{min, max,
  source: "picks_by_region"}` (`followed_picks_by_region` for the chosen
  operation's areas) and no `value`: each region is cut to its own floor.
  A saved Contour or Drill without `auto_bottom_from_selection` keeps the
  stock's bottom (`legacy_stock_bottom`) until `changes` turns it on.
- `step_down`, `stepover`, `helix_radius`, `helix_diameter`: `tool`, with
  `of` (`diameter`, `flutes`: the flute length, `flat`: the width the
  tool's end cuts flat, `tip`: the diameter of a tapered mill's ball tip,
  which stands for the diameter in Raster and Round Finishing's and 3D
  Roughing's stepover and in the helix) and `share` (Pocket's and Horizontal Finishing's stepover 0.4 of the flat,
  Facing's 0.6 of the diameter, 3D Roughing's 0.4 and Raster Finishing's
  0.1 of the diameter, the helix radius 0.25 and the helix diameter 0.5
  of the diameter), or the value given.
- `spindle_rpm`, `feed`, `plunge_feed`: `tool` with `of: "cutting"` (the
  tool's cutting values), or `of: "cutting_data"` with `material` and
  `material_name` (its row for what the setup's stock material cuts like, or
  for that material itself); `of: "cutting"` with `missing_material` and
  `missing_material_name` when the setup has a stock material the tool has no
  row for. The ids and names are the design's materials'.
- `step_down`, `spindle_rpm`, `feed` and `plunge_feed` of a Facing, Pocket,
  Contour, Trace, Rest Machining, Adaptive Clearing, 3D Roughing or V-Carve
  Clearance whose setup has a stock material: `calculator`, with `material`,
  `material_name` and, when something held the value, `limit` (`power`,
  `max_rpm`, `min_rpm`, `max_feed`, `max_feed_z` (a plunge feed), `flutes`). A speed or feed held by the
  tool's row has the row's source above. The operation's own values are kept
  and counted. Where these operations take the tool's own values,
  `uncalculated` says why: `no_material`, `no_cutting_values` (the
  material's) or `not_calculated` (the tool, or a value typed). The shop's
  cutting data (`cam_cutting_data`) is not used, so that a design gives the
  same program on every computer.
- `ramp_feed`: `feed` with `share` (0.7 of the feed), `ramp_angle` where
  that would take a steep ramp or helix down faster than the plunge feed
  (the feed along it that goes down at the plunge feed), or `plunge_feed`
  for an operation made before the Ramp Feed per Minute.
- `min_ramp_diameter` (Adaptive Clearing and 3D Adaptive Clearing, with a
  helix): `tool`, a fifth of its diameter; `helix_diameter` where the helix
  is smaller.
- `no_engagement_feed` (Adaptive Clearing): `machine_max_feed` (the
  setup machine's maximum feed), or `cutting_feed` where the cutting feed
  is more than that.
- `stock_to_leave`: `none` (0) for the operations that leave stock.
- `drill_cycle` (a drilling's Cycle Type `auto`: its choice),
  `chamfer_width`, `chamfer_tip_offset` and `chamfer_clearance` (a 2D
  Chamfer's, with the source `set`, `default`, `sharp_tip` or
  `flat_tip`).

A field that cannot be worked out is left out: nothing picked yet, a
floor that is not below the top, picks that resolve no Bottom, no tool of
that number, a tool without cutting values, a stepover the operation does
not use (Adaptive Clearing, Rest Machining, the 3D Roughing with adaptive
clearing). Turning setups and live tools on a lathe give no values.

Tests: `core/model-tests/cam/src/operation_auto_2813_tests.rs`,
`core/model-tests/cam/src/rest_auto_bottom_2915_tests.rs` (a Chosen
Operation rest without areas); the Pocket panel's Auto values in
`tools/ui-scripts/cam.mitcad-ui`, the rest's in
`tools/ui-cam-rest-chosen-auto-bottom-test.sh`.

### A height picked in the model

`cam_height_of` gives the work Z, in the setup's work coordinates, of a
vertex, a sketch point or a point (`at` as an operation's inputs name
them), of an edge level with the work plane (all of it at one Z) or of a
flat face level with it. A face that is not flat or not level is refused
with "A face for a height must be flat and level with the work plane.", an
edge that is not level with "An edge for a height must be level with the
work plane: pick a level edge, a point or a flat face.", a face's or
edge's body that is gone with "The face's body is gone." / "The edge's
body is gone.". The operation panels' Pick boxes beside the heights use
it.

```json
{"query": "cam_height_of", "setup": 1, "at": {"body": "F1.b0", "face": "F1:top"}}
```

Code: `core/model-cam/src/document/cam/heights.rs` (`cam_height_of_json`).
Tests: `core/model-tests/cam/src/heights_from_model_tests.rs`.

### Select Chain: the outline of an edge

`cam_edge_chain` gives the whole outline one picked edge stands for, so
that a contour round a slot, a hole or a part's outside needs one click:
the face beside the edge that is level with the setup's work plane (its
plane, placed by the occurrence the edge was picked in, across the work
Z), and the edges of that face's boundary loop that holds the edge,
starting at the edge and going round the loop counterclockwise seen from
above the work plane, however the geometry kernel lists or turns them.
The face's other loops (the outside of a slot's face, its holes) stay
out; the loop is followed corner to corner, not along tangency only, so a
rectangular slot gives its four edges. The application's **Select Chain**
(app/COMMANDS.md, the Contour panel's Outlines, 2D Chamfer's Edges, the
Areas of Pocket and Adaptive Clearing) adds them.

Refused in words, nothing else changed: an unknown setup, a body not at
the timeline marker, a placement that cannot be told (a component placed
more than once without `occurrence`), and a boundary that does not say
which loop is meant:

- an edge beside no level face (a vertical edge): "The edge borders no
  face level with the work plane: pick its edges one by one.";
- an edge between two level faces: "The edge lies between two faces level
  with the work plane: pick its edges one by one.";
- an edge not found in the level face's boundary: "The edge is not found
  round the level face beside it: pick its edges one by one.";
- a loop that meets another loop at a corner (more than one way on): "The
  outline round the edge meets another outline at a corner: pick its
  edges one by one.";
- a loop that does not close: "The outline round the edge does not close:
  pick its edges one by one.";
- a loop with an open edge without a lasting name: "The outline round the
  edge has an edge that cannot be picked: pick its edges one by one."

With `any_height` an edge refused above gives a way round at any height:
the edges that go on from it without a corner when they close seen from
above (`face` is null then), else the loop round the face beside it, the
far larger one of two. "The edge lies between two faces with an outline
each: pick the edges of the area one by one." when neither is.

`cam_edge_path` gives the edges between picked ones, the shortest way
along the body's edges (an edge beside none of the picks' faces counts
twice), `closed` whether the picks and these close:

- with `to`: from the picks to this edge, whatever the length; refused
  when no edges lead there;
- with `to` and `small`: what a click on `to` brings, the edges shorter
  than the longest pick beside the gap and together no longer than the
  two, and a last small gap that closes them, its edges each shorter than
  every edge clicked and together no longer than half of the picks. So the
  third side of a rectangle does not bring the fourth, as long as the one
  across from it, and the fourth brings the last corners. `brought` names
  the picks that earlier answers gave; one not named counts as clicked.
  Picks that close by a shorter way than the one to other picks are
  an area of their own, and the two are not joined. Without `any_height` a
  way to other picks with another about as long (up to half as long again)
  is taken only when the two together close the area: the two ends of a
  slot, its long sides picked. None is no refusal;
- with `small` alone: none, only `closed`;
- else every gap, the shortest first; refused when they do not close.

With `any_height`, `across` (left out when there are none) names those of
`edges` that lead down a wall and up again, straight across a bay for one,
where another way between the same ends stays nearer their height and
encloses something else seen from above. They are taken all the same: the
caller says so. Only a leaning wall gives such a way: an upright edge has no
length seen from above and is in none, so a bay with upright walls is gone
round. The query stops when its job is canceled.

Without `any_height` only edges level with `to` in the work plane count.
Code: `core/model-cam/src/document/cam/edge_path.rs`; the application's
`app/cam/CamEdgeFill.cpp`.

Code: `core/model-cam/src/document/cam/chain.rs` (`cam_edge_chain_json`),
`core/model-api/src/cam.rs` (`EdgeChainQuery`); the application's
`MainWindow::selectCamEdgeChain` (`app/cam/MainWindowCam.cpp`). Tests:
`core/model-tests/cam/src/edge_chain_3013_tests.rs` (mock kernel: the
loop in order however listed, the outside and a hole left out, the
refusals, an occurrence turned a quarter), `boundary_edges_tests.rs`
(`any_height`, and `cam_edge_path` round one area and two),
`tools/ui-cam-select-chain-test.sh` (the query on the geometry kernel and
the Contour panel's context menu).

## CAM: Contour

A milling Contour (`{"type": "contour", "side"}`) cuts its outlines
Outside, Inside or On the line. Its own fields: `flipped_outlines`,
`tangential_extension`, `contour_ramp`, `lead_out`, `entry_positions`,
`tabs` and the finishing fields below.

### A Contour's outlines and their sides

A Contour cut Outside or Inside cuts each of its outlines on the
operation's Side unless the outline is **flipped**: then it is cut on the
other side of its line. One Contour can so cut a block's exterior outside
and a bore in it inside.

- **Numbering.** Beside the line a Contour's outlines are numbered from 1
  in one order: the outer outlines and the open ones of its `inputs`, in
  the order of the inputs (a face's outer loop; edges and sketch curves
  as their chains). `cam_contour_outlines` lists them in that order, and
  Generate cuts them so.
- **`flipped_outlines`** (`cam_operations` lists it): the numbers of the
  flipped outlines, ascending, each once (given unsorted or twice, they
  are sorted and kept once); empty or left out: none. Refused: on another
  operation than a Contour or a 2D Chamfer ("Only a Contour's or a 2D
  Chamfer's outlines are flipped to their other side."), 0 ("Flipped
  outlines are numbered from 1."), in a lathe's live tool Contour
  ("Outlines are flipped to their other side only in a Contour or a 2D
  Chamfer on a mill."), and a number past the outlines ("A flipped outline
  is not one of the contour's outlines: take it out of Flipped
  Outlines.") when the operation is added, edited or moved and its
  outlines can be read, and by Generate (the outlines follow the design).
  With `side` `on` the flips are kept and not used: every outline is cut
  on its line.
- **Edits keep each flip on its outline.** A `cam_operation_edit` that
  changes `inputs` without giving `flipped_outlines` carries the saved
  flips by outline, not by number: each flipped outline is looked up among
  the new inputs' outlines (the same closed or open outline at the same
  height within the outlines' tolerance, 0.005 mm, whichever point it
  starts at and whichever way it runs) and keeps its flip under its
  number there; one not among them loses its flip. A reorder, an added or
  a removed pick never flips another outline. When the saved or the new
  inputs' outlines cannot be read, the edit is refused ("… The flipped
  outlines cannot be carried over to the new selection: give Flipped
  Outlines with the change."). An edit that gives `flipped_outlines`
  numbers them for its own inputs; one that changes the kind away from
  Contour clears them.
- **Cutting.** The closed outlines cut outside grow together as one shape
  by the tool's radius and the stock to leave (outlines close together
  share the material between them); each one cut inside shrinks on its
  own. Each loop runs its own way for the direction (climb: outside
  clockwise, inside counter-clockwise), its lead in and out on its own
  waste side. A helix entry and the leads keep clear of the part by the
  innermost outline round them: inside one cut outside is the part, inside
  one cut inside its opening, and outside them all the waste round a part
  cut out (unless an outline cut inside lies in no outline cut outside).
  Open outlines are cut [beside the line](#a-contour-beside-an-open-outline),
  each on its own side: two open edges of one Contour, one of them
  flipped, are cut one away from the part and the other on its side, each
  with its leads, extension and checks as when it is cut alone on that
  side. The engine's `ContourOp` takes `sides` (one for each outline,
  Outside or Inside; left out: all on `side`).

```json
{"query": "cam_contour_outlines", "setup": 1,
 "changes": {"kind": {"type": "contour", "side": "outside"}, "tool": 1,
   "inputs": [{"kind": "edges", "body": 1, "edges": ["E1"]}],
   "flipped_outlines": [2]}}
```

The Contour panel's **Flipped Outlines** (shown with Side Outside or
Inside) holds the numbers as text ("2, 3"); an arrow halfway along each
closed outline, and each open one whose part side can be told, in the
view points to the side it is cut on, and a click on it flips that outline
(its number in or out of the text). When the panel's picks change, it
asks `cam_contour_outlines` with `flipped_for` and takes the carried
numbers, so that the flips stay on their outlines. On the Line there are
no arrows, and OK saves no flips.

Code: `core/cam/src/ops/contour.rs` (`ContourOp::sides`, `side_of`,
`clear_of_outlines`), `core/cam/src/geom.rs` (`Contour::halfway`,
`same_outline`), `core/model-cam/src/document/cam/contour_sides.rs`,
`core/model-cam/src/document/cam.rs` (`contour_sides`),
`app/cam/MainWindowCam.cpp` (Flipped Outlines),
`app/framework/ManipulatorOverlay.cpp` (a pointing toggle). Tests:
`core/cam/src/ops/contour/sides_tests.rs`,
`core/model-tests/cam/src/contour_sides_3018_tests.rs`; two open edges
each on its own side: `two_open_edges_are_cut_each_on_its_own_side` in
`sides_tests.rs`, `core/model-tests/cam/src/open_contour_3045_tests.rs`.

### A Contour beside an open outline

A milling Contour with `side` `outside` or `inside` cuts an open outline
(an open chain of edges or sketch curves) beside it, the tool center the
tool's radius (plus the stock to leave) off the line.

- **Which side:** `outside` is the side away from the part, `inside` the
  part's side, whichever way the edges or curves run. The part's side is
  found beside the middle of the outline's longest piece: just above it,
  straight down on one side meets the setup's bodies at the outline's
  height at once (the part), on the other it does not (the opening, the
  waste, or material only lower down). The outline goes to the engine
  with the part on its left, so reversing the picked edges gives the same
  toolpath. When neither side or both meet the part (a sketch line out in
  the air, an edge between two faces at the same height, a body placed
  with a scale) the operation is refused: "Which side of an open outline
  the part is on cannot be told: pick edges of the part, or cut it on the
  line."
- **Every depth the same way:** beside the line the outline is cut in the
  operation's Direction (climb: the part on the tool's right) at every
  depth, the tool going up to the retract height and back to the start
  through the air between depths. On the line an open outline is cut back
  and forth.
- **`tangential_extension`** (mm, a parameter expression, empty or left
  out: none): the tool runs on that far past both ends of the open
  outline, straight along its direction at each end, so it starts and
  ends clear of the part. Negative values are refused ("The tangential
  extension must be zero or more."); on any other operation than a
  Contour or a 2D Chamfer: "Only a Contour or a 2D Chamfer runs on past
  the ends of an open outline." Closed outlines ignore it.
- **Lead In and Out** (`lead`) on an open outline cut beside it: a quarter
  circle into the start of the (extended) cut and one out of its end, on
  the side the tool cuts, tangent to the cut, at every depth. Each lead is
  checked against the operation's outlines: it must keep the tool's
  radius from them and stay on the cut side of the open outline (beyond
  an open end, on the cut side of the line straight on from it); else "A
  lead in or out runs into the part; make its radius or length smaller."
- **Entry:** a ramp or a plunge. A helix entry is refused beside an open
  outline, as the part's extent there is not known: "A helix entry needs a
  closed outline: beside an open outline, go down by a ramp or a plunge."
  (A helix entry set aside under the [ramp down the
  contour](#ramp-down-the-contour) is not refused: the ramp takes no
  entry.)
- When the offset leaves nothing of an outline: "The tool does not fit
  beside an open outline."
- **Flipped:** an open outline in `flipped_outlines` is cut on the other
  side (an Outside Contour cuts it on the part's side).
  `cam_contour_outlines` gives an open outline's `at` and `toward` too,
  halfway along it toward the side it is cut on, when its part side can be
  told (none when it cannot), so that the panel's arrows flip open
  outlines as well.

**Checked against the part.** An open outline cut outside (beside it,
away from the part: the operation's Side, or an outline flipped to it)
with a lead or a `tangential_extension` has them checked against the part
itself, not only against the operation's outlines:

- **The part:** the setup's bodies (its `bodies`, else every body but the
  stock's) cut level with the work plane just above the top of the cut
  and just above each of its depths (0.01 mm above, the geometric
  tolerance, so that a floor at a depth is not taken for a wall), their
  section curves chained into outlines in the work plane.
- **The extension:** the tool center's straight runs past both ends of
  each such outline (the cut's offset run on along the outline's
  direction at each end) run at every depth: at no point may the tool come
  nearer the part's outlines at any depth than its radius plus the stock
  to leave (0.01 mm allowed), nor stand in the part's material. Else
  Generate fails: "The tangential extension runs into the part; make it
  shorter."
- **The leads:** the lead in and the lead out, each at the depths it runs
  at and every section above them (a lead runs at every depth; with a
  ramp down the contour the lead in at the top, the lead out at the
  bottom), the same way. Else: "A lead in or out runs into the part; make
  its radius or length smaller." A lead that comes too near the
  operation's outlines or crosses to the part's side of the outline is
  refused in the same words.
- **The place:** these refusals (and an open outline's lead refused
  against the operation's outlines) give the place where the tool would
  first cut into the part as a point of the design (`{"kind": "point"}`)
  in the operation's raw `error`, its placed tail, for a frontend to
  paint; the detail for agents says where it is in work coordinates. The
  message names nothing and gives no coordinates.
- An outline cut inside runs on the part's side, through the bodies'
  material by its choice: its leads and extension are checked against the
  operation's outlines only. Closed outlines and outlines cut on the line
  are not checked against the part.
- A Contour outside or inside that picks edges or sketch curves (an
  outline that can be open) follows the setup's bodies in its out-of-date
  mark, with or without a lead: editing or moving any of them marks it out
  of date. One that picks faces or profiles does not. What counts for every
  operation: [docs/cam.md](../../../../docs/cam.md#what-puts-a-toolpath-out-of-date).

Code: `core/cam/src/ops/contour.rs` (`contour_loops`, `extended`,
`beside_open_clear`, `contour`, `PartLevel`, `contour_with_part`,
`extension_runs`, `into_part`, `PART_TOLERANCE`), `core/cam/src/ops/path.rs`
(`side_of`), `core/cam/src/lib.rs` (`CamError::at`),
`core/model-cam/src/document/cam.rs` (`cam_part_on_left`, `run_placed`, the
Contour's computation and fingerprint),
`core/model-cam/src/document/cam/contour_part.rs` (`cam_contour_part`),
`core/model/src/cam/mod.rs` (`tangential_extension`),
`app/cam/MainWindowCam.cpp` (the Tangential Extension value). Tests:
`open_beside_tests` in `core/cam/src/ops/contour.rs` (the line and the
concave arc of radius 53 outside and inside, the extension, the same
direction and the retract between depths, the leads and a lead into the
part refused, no helix), `core/model-tests/cam/src/open_contour_tests.rs`
(either edge order, the extension kept and refused on a Drill, a line away
from the part refused), `core/cam/src/ops/contour/part_tests.rs` (an edge
beside a step: the 5 mm extension and the 5 mm lead refused with their
places, the same with room cut as without the part, an outline cut inside
unchecked, a ramp's lead in at the top),
`core/model-tests/cam/src/open_contour_part_3079_tests.rs` (the same on
the mock kernel's two boxes through the JSON api, the refusal's words and
point, and the out-of-date mark after the step's body is edited).

### Ramp down the contour

A Contour's `contour_ramp` `{angle, max_stepdown, feed}` (values as the
other CAM values: `angle` an angle, `max_stepdown` and `feed` lengths,
`feed` per minute) cuts each outline in one long ramp in place of the
passes at set depths and of the `entry` (which is kept as it is and not
used):

- Down to the top at the plunge feed through the air, the lead in there,
  then along the outline going down all the way, in laps of the same depth
  each, as few as `angle` and `max_stepdown` (the most a lap; the step
  down when left out) let, the last ending exactly at the bottom; then
  once along the whole outline at the bottom in the cut's own direction,
  and the lead out.
- A closed outline is gone round and round (arcs become helices, G2/G3
  with Z); an open one back and forth an even number of laps, so that the
  level lap at the bottom starts where the cut started (the laps going
  back cut the other way round; the level lap runs the cut's direction).
- [Beside an open outline](#a-contour-beside-an-open-outline) the laps run
  along the outline itself (not its extension): the tangential extension
  before it is run level at the top after the lead in, the laps go back
  and forth between the outline's ends, and the level lap at the bottom
  runs from the outline's start on past its far end by the extension,
  then the lead out; the leads and the extension at the cutting feed,
  checked against the operation's outlines and, cut outside, the part's
  bodies as without the ramp (the lead in at the top, the lead out at the
  bottom).
- Z never rises while it cuts; the only move straight down is the one to
  the top. The laps going down run at `feed` (the cutting feed, as given
  or the tool's, when left out); the level lap and the leads at the
  cutting feed.
- With [finishing passes](#finishing-passes-and-stepdowns) each pass
  ramps down, its laps going down at the ramp's feed or the cutting feed,
  the last pass's too, and only the last pass's level lap at the bottom,
  its repeat, overlap and leads at `finish_feedrate`.
- `cam_operation_edit` with `contour_ramp: null` clears it.
- Refused: on another operation (by `cam_operation_add` and
  `cam_operation_edit`: "Only a Contour ramps down its outlines."); with
  `finishing_stepdowns`, `finish_only_at_final_depth` or `order_by_depth`;
  by Generate, with holding tabs ("Holding tabs need passes at set depths:
  cut without the ramp down the contour."), an `angle` not more than 0 or
  not less than 90 degrees ("The ramping angle must be more than 0 and
  less than 90 degrees."), a `max_stepdown` or a `feed` of zero or less, a
  `max_stepdown` longer than the tool's flutes, and an outline so short
  that the angle would need more than 10 000 laps ("An outline is too
  short to ramp down at the ramping angle: make the angle steeper or cut
  without the ramp down the contour.").

Code: `core/cam/src/ops/contour.rs` (`ContourRamp`, `ramp_down`),
`core/model/src/cam/mod.rs` (`ContourRamp`, `check_operation`),
`core/model-cam/src/document/cam.rs` (`cam_engine_options`). Tests:
`core/cam/src/ops/contour/ramp_tests.rs`,
`core/model-tests/cam/src/contour_ramp_3017_tests.rs`,
`core/model-tests/cam/src/open_contour_3045_tests.rs` (beside an open
outline), the controller simulators' case "ramped down the contour"
(`core/cam/tests/sim/controller_sim.rs`), `app/tests/cam_toolpaths.cpp`
(the view's ramps apart from the plunges on a milling setup only).

### Finishing passes and stepdowns

On a Contour and a Pocket (the Passes heading of their panels):

- `finishing_passes` `{count, stepover}` (Multiple Finishing Passes):
  `count` passes in all, 1 to 100 ("An operation has 1 to 100 finishing
  passes."), `stepover` (more than zero) apart from the outermost in, the
  last at the wall. A Contour cuts each outline on its own side; a pass an
  inside outline has no room for is left out for that outline, the wall
  pass must fit; more than one pass is refused on the line and with
  holding tabs. A Pocket's loops run round the walls after the roughing,
  which stops `count × stepover` short of the wall.
- `finish_feedrate`: the last (wall) pass's feed, more than zero; the
  cutting feed when left out.
- `repeat_finishing_pass`: the last pass round a closed outline twice.
- `finishing_overlap`: how far the last pass runs on past its start round
  a closed outline, zero or more, short of the first tab; such a cut goes
  up to the retract height and back over its start between depths. Open
  outlines ignore the repeat and the overlap.
- Refused on the other operations: "Finishing passes, the finish
  feedrate, the repeated finishing pass and the finishing overlap are for
  contours and pockets."; left out or null, the toolpath is the one made
  without them.

Depths:

- `finishing_stepdowns` `{count, stepdown}` (Finishing Stepdowns, 0 to
  100, "An operation has 0 to 100 finishing stepdowns.", and Finishing
  Stepdown, more than zero) on a Contour or a Pocket: the last `count`
  depths `stepdown` apart, those above them even at the step down;
  refused when they go deeper than the cut.
- `order_by_depth` (a Contour's: every pass at one depth before the next
  depth; a Pocket's: several picked pockets cut level by level, every
  pocket at a depth before any goes deeper). Off a Contour or a Pocket:
  "Finishing stepdowns and Order by Depth are for contours and pockets."
- `finish_only_at_final_depth` (a Contour's; two or more finishing
  passes: the last finishing pass once, at the bottom); elsewhere
  "Finish Only at Final Depth is for contours."
- `order_by_step` (a Pocket's: the roughing at every depth, then each
  finishing pass down through them); elsewhere "Order by Step is for
  pockets."

Tests: `core/model-tests/cam/src/finishing_passes_tests.rs` (each field
generated on the mock kernel, the refusals, every field saved and opened
again unchanged and left out when unset or cleared), the engine's
`core/cam/src/ops/contour/finishing_tests.rs`.

## CAM: 2D Chamfer

`{"type": "chamfer_2d", "side": "outside" | "inside", "width",
"tip_offset", "clearance"}`, mills only ("A 2D Chamfer is cut on a
mill."):

- Lengths: the Chamfer Width more than 0, 0.5 mm when left out ("The
  Chamfer Width must be more than 0."); the Chamfer Tip Offset 0 or more,
  left out 0.5 mm for a sharp tip and 0 for a flat one ("The Chamfer Tip
  Offset must be 0 or more."); the Chamfer Clearance 0 or more, 0 when
  left out ("The Chamfer Clearance must be 0 or more.").
- Contour's inputs, `flipped_outlines`, `lead`, `lead_out`,
  `entry_positions` and `tangential_extension`; no `depths.bottom`,
  `depths.step_down` or `stock_to_leave` ("A 2D Chamfer has no Bottom,
  Stepdown or Stock to Leave: its Chamfer Width and Chamfer Tip Offset set
  how deep it goes."), no ramp or helix `entry`.
- The tool an engraving cutter or a chamfer mill.
- `cam_operation_auto` gives `chamfer_width`, `chamfer_tip_offset` and
  `chamfer_clearance` with the source `set`, `default`, `sharp_tip` or
  `flat_tip` (docs/cam.md "Operations").

**Along a sloped edge chain.** A 2D Chamfer's `edges` inputs may chain
into an outline whose height varies along it (a wall's top edge up a
ramp): the chamfer mill runs beside it at every point at that point's
height, the chamfer as wide across the edge as asked (docs/cam.md
"Operations", "Along a sloped edge chain"). The operation's fields are
those of a level one, and `cam_generate`, `cam_toolpaths`,
`cam_simulate`, `cam_post` and `cam_contour_outlines` (the arrow at the
chain's height halfway along its longest segment) take it as they take a
level one.

```json
{"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {"type": "chamfer_2d", "side": "outside", "width": 0.5}, "tool": 2, "inputs": [{"kind": "edges", "body": "F2.b0", "edges": ["E{F23:side(c1[c9,c10])#1|F2:side(c53[c48,c59])}", "E{F23:side(c1[c9,c10])#1|F2:side(c59[c53,c58])}"]}]}}
```

- The other operations refuse such edges ("Edges of the operation are not
  level with the work plane."); edges that meet in plan at different
  heights are refused by 2D Chamfer too ("Edges of the operation meet at
  different heights: chamfer the edges of each height in an operation of
  their own.").
- Generate refuses in words, with the place as the error's point: an edge
  that rises as steeply as the chamfer mill's cone or more ("The edge
  rises as steeply as the chamfer mill's cone or more: the cone would cut
  into the faces beside it. Use a chamfer mill with a smaller angle."),
  one so steep that the cone would not reach past the tip offset ("The
  edge rises too steeply for so narrow a chamfer: ..."), and the cone or
  the shank cutting into the part beside the chain, or the tip standing in
  material, with 2D Chamfer's own words.
- Past an open end of the chain the chamfer runs out into a wall going on
  there (within 15 degrees of the chain's way at its end toward the waste
  side: the last piece of a curve read as points is a chord a few degrees
  off the edge's own way).

Tests: `core/model-tests/cam/src/chamfer_2d_tests.rs`
(`a_sloped_edge_chain_is_chamfered_along_its_slope`),
`core/cam/src/ops/chamfer_slope_tests.rs`.

## CAM: Deburr

A Deburr breaks the sharp edges of the setup's bodies with a chamfer mill:
every one the tool reaches from above, level or running up and down.

```json
{"cmd": "cam_operation_add", "setup": 1, "operation": {
  "kind": {"type": "deburr", "width": 0.5, "exclude_holes": {"max": 10}},
  "tool": 2, "inputs": []}}
```

- `width`: the Break Width seen from above, 0.5 mm when left out.
- `tip_offset`: how far the tip goes below the break; left out 0.5 mm for a
  sharp tip and 0 for a flat one.
- `min_angle`: an edge is sharp when its faces turn by at least this much, 40
  degrees when left out.
- `passes`: 1 to 100, each wider than the one before.
- `edges`: what the `edges` inputs are: `picked` (left out) only those, every
  sharp edge without any; `all_but` every sharp edge but those.
- `only`: `outside` leaves every rim the tool would run inside of; `holes`
  takes the rims of round holes (seen from above) and nothing else; left out,
  every sharp edge.
- `exclude_holes` `{min, max}`: leaves the rims of round holes of these
  diameters, 0 to 10 mm when left out.
- `clearance`: how far the tool and its holder keep from the setup's
  fixtures, 1 mm when left out.
- Inputs: `edges` and `body`, none for all of the setup's bodies.
- Of the operation's own fields it uses `depths.bottom` (the tip goes no
  lower), `heights` and `direction`. It has no `step_down`, `stepover`,
  `stock_to_leave`, ramp, helix, tabs or leads.
- The tool an engraving cutter, a chamfer mill or a ball end mill (which has
  no `tip_offset`); a mill's setup only.
- A `lollipop` (no `tip_offset`) or a `dovetail_mill` breaks the edges
  underneath instead, from below: the lower rims of through holes, down the
  hole's middle, and what it reaches from beside the part. The tool needs a
  `neck` (or a shank narrower than its head), which says how far it reaches.
  Nothing is assumed cut: a way down through what the setup's stock still has
  after its earlier operations is left out and told, and so is one whose head
  would go into stock left on a wall, and an edge with stock under it. The
  notes say how far the tip goes below the part; where that is into the
  machine's table (its `position` and the setup's `placement` given),
  `cam_playback` has a problem of `kind` `table`, which holds a checked
  `cam_post`.
- `cam_operation_auto` gives `deburr_width`, `deburr_tip_offset`,
  `deburr_min_angle` and `deburr_clearance` with the source `set`, `default`,
  `sharp_tip`, `flat_tip` or `ball`.

What it leaves is told in the operation's `notes`, with how long it is and
why: upright corners, an edge the tool's cone does not lie between the faces
of (with the tool angle that would), an edge where the tool would touch the
part, a fixture or the holder, a rim too narrow for the tool, one below the
Bottom; from below also a head too wide for the hole, a neck too thick or too
short (with the length it needs) and stock in the way. It is an error only
when nothing is left to cut.

Code: `core/cam/src/ops/deburr.rs`, `core/model-cam/src/document/cam/deburr.rs`.
Tests: `core/cam/src/ops/deburr/tests.rs`, `below_tests.rs` beside it,
`core/model-tests/cam/src/deburr_tests.rs`, `deburr_below_tests.rs` beside
it, `cli.cam_deburr`, `cli.cam_deburr_below`.

## CAM: Pocket and Stock Contours

A Pocket (`{"type": "pocket"}`) clears its areas; it takes the
[finishing passes and stepdowns](#finishing-passes-and-stepdowns),
`order_by_step` and `order_by_depth`.

**Stock Contours** (`stock_contours`, true or left out; a Pocket's or an
Adaptive Clearing's; elsewhere, with `extension_method` or
`stock_offset`: "Stock Contours is for pockets and adaptive clearing."):
each picked area is cleared out to the setup's stock box where the part
drops away beside it (`docs/cam.md`, "Stock Contours").

- Its outline is read against the setup's part: a stretch the part rises
  beside is a wall, one where it drops away is open. Open all round, it is
  the floor round bosses: the islands the part stands in (a hole going
  down is cut over) are cleared round out to the stock, every such area's
  in one; with walls and open stretches it is an open pocket, its open
  side run out past the stock by `extension_method`; with no open stretch
  an ordinary pocket.
- A Pocket clears from the outside in: loops at the offsets from the
  walls and islands, the farthest first, cut off a millimetre and the
  tool's radius outside the stock and joined round that edge; every depth
  starts with a plunge in the air outside the stock, the tool staying down
  between loops through what is cut, the walls last; finishing loops
  wholly clear of the stock are left out. The tool never comes down onto
  uncut stock: a part of the area that cannot be reached at its depth from
  outside the stock through what is already cut there is refused:
  `Stock Contours cannot reach part of the area from outside the stock:
  the tool would have to come down onto uncut material there. Widen the
  narrow way in to that part, or clear it with a Pocket of its own.`, with
  the place shown.
- Adaptive Clearing clears the same areas from outside in by its fronts
  (see [Adaptive Clearing](#cam-adaptive-clearing)).
- Refused too where the area falls apart inside the stock box, with the
  boss areas at different heights and no bottom, with no boss nor wall at
  all, where the part stands above the bottom inside an open area but its
  islands, and where an extension runs back into the pocket, crosses its
  walls or the other end's; the part standing above the bottom and an
  extension that cannot be made are refused in words with their place
  shown (the coordinates only in the detail for agents).
- `extension_method` (Extension Method): `tangent` (left out) runs the
  open side's ends on along the walls' ends, `closest_boundary` straight
  to the nearest side of the stock, `parallel` square to the open side.
- `stock_offset` (Stock Offset, a length): how much farther outside the
  stock the tool comes down and the outermost cuts start, for the Pocket
  and Adaptive Clearing; left out 0, below 0 refused.

**Inputs by a chain** (Pocket Selection by a chain): a Pocket's or an
Adaptive Clearing's `inputs` may also be edges or sketch curves
(`{"kind": "edges"}`, `{"kind": "curves"}`): a closed chain is an area as
a face's outline is; an open chain is an open pocket, its stretches the
walls and the straight way between its ends the open side, run out past
the stock by `extension_method` and cleared from outside the stock in. A
Pocket's needs `stock_contours` (`An open chain of edges or sketch curves
is an open pocket, cleared from outside the stock: tick Stock
Contours.`); an Adaptive Clearing's is cleared so with or without it.
Rest Machining refuses one.

**Adaptive Clearing without Stock Contours** (`docs/cam.md`,
"Open pockets", "Holes cut over"):

- An area with walls and open stretches is also run out to the stock by
  `extension_method` and cleared from outside it in, where the part does
  not stand in what is added. Outside wins: that plan is kept wherever it
  plans, else the one from its open sides on the stock's edge; the one
  from a helix inside only where neither plans (a closed pocket). Their
  times are not compared: the plans inside clear less, and ramping into
  the material wears the tool. `notes`: "Cleared from outside the stock on
  its open side: keep jaws and clamps clear of it."
- On a picked face, a hole the part does not stand in or on above the
  bottom is cut over (a pin in a counterbore keeps it an island). `notes`:
  "Holes in the floor are cleared over: nothing may stand in them, no
  clamping screw either."
- A closed chain of the model's edges with the part standing above the
  bottom inside it is refused, the place shown: `The part stands above
  the bottom inside the picked edges' outline: …`. A sketch profile is
  cleared as it is.

Tests: `core/model-tests/cam/src/finishing_passes_tests.rs` (Stock
Contours and open chains with the Pocket and Adaptive Clearing),
`core/cam/src/ops/pocket.rs` and `core/cam/src/ops/pocket_outside.rs`
tests (no way down inside the stock, the refusal of a hollow with no way
in); `cli.cam_pocket_text_plaque_5770` (a Pocket round raised text of the
default font, from the font's outlines to Simulate and the gated post,
on the geometry kernel).

## CAM: Adaptive Clearing

Adaptive Clearing (`{"type": "adaptive"}`) is the engine's pocket with its
`adaptive` option (`core/cam/src/ops/adaptive.rs`, `docs/cam.md`,
"Adaptive clearing"). It has no stepover ([Depths, heights and
passes](#depths-heights-and-passes)). Each field below is left out of the
file when unset.

**Engagement** (in its kind):

- `max_engagement`: the largest arc of the tool's circumference in the
  material, in degrees (a value or an expression, as the other CAM
  angles), more than 0 and less than 180. Left out it is the engine's 45.
  `cam_generate` passes it to the engine's adaptive pocket
  (`adaptive.max_engagement`); it is one of the operation's values, so a
  parameter's rename rewrites it and its value counts in the toolpath's
  fingerprint. `cam_operation_add` and `cam_operation_edit` refuse a value
  outside the range with "The maximum engagement must be more than 0 and
  less than 180 degrees." (an expression whose parameter later takes it
  out of the range fails its generation with the same words). A design
  file is read without this check, so a value out of range never keeps
  its CAM from opening. The application's panel shows Maximum Engagement
  (empty: `Auto (45°)`) and refuses 0° or less, or 180° or more, at the
  field ("Maximum Engagement must be more than 0° and less than 180°.").
- `optimal_load` (Optimal Load): the engagement set as a width of cut
  (mm, a value or an expression, as the other CAM lengths): the width of
  a straight cut with that arc, so `cam_generate` passes the engine
  `acos(1 - 2 optimal_load / D)` degrees for the operation's tool of
  diameter `D` (1.2 mm, 10 % of a 12 mm tool, is about 37 degrees).
  Refused not more than 0 or not less than the tool's diameter: "The
  Optimal Load must be more than 0 and less than the tool's diameter."
  (generation too, when the tool or a parameter later takes it out of
  range); with `max_engagement`: "Set the Optimal Load or the Maximum
  Engagement, not both."

**Moves between cuts** (in its kind):

- `transition_type` (Transition Type): how the tool goes from one cut to
  the next where it stays down: `"straight_line"` (what leaving it out
  cuts) or `"smooth"`, an arc on from the end of the cut, a straight line
  and an arc into the next cut, each tangent to its cut, of the tool's
  radius or down to a sixteenth of it where that keeps the tool's center
  clear of the walls and the engagement within its limit (else the
  straight line). Passed to the engine as `adaptive.transition_type`;
  another value is refused as the kind cannot be read.
- `min_cutting_radius` (Minimum Cutting Radius, a length, 0 or more): the
  smallest radius the tool's center turns in an inside corner. Every loop
  it runs at a distance from the walls is the pocket offset that far plus
  the radius in, then the radius back out, so each inside corner of the
  fronts' area and of the wall loops is an arc at least that large, and
  the links between cuts keep inside that area; the corners' material is
  left for another operation ([Rest Machining](#cam-rest-machining) from
  earlier operations finds it). Left out or 0, the tool goes fully into
  the corners. A negative value is refused with "The Minimum Cutting
  Radius must be zero or more."; one too large for any corner of that
  radius to fit in the pocket fails generation in words. Passed to the
  engine as `adaptive.min_cutting_radius`.
- `no_engagement_feed` (No-Engagement Feedrate, a length per minute, more
  than 0): the feed of the ways from one cut to the next where the tool
  stays down, given to a way only when it cuts nothing (the first level
  replayed on the material, each way checked to remove none at the
  simulation's grid); the other ways and all cuts keep the cutting feed.
  Left out, the machine's maximum feed, never less than the cutting feed
  (`cam_operation_auto` gives it with the source `machine_max_feed`;
  older versions went at the cutting feed, so an older design's
  operation posts quicker once generated again). 0 or less is refused with
  "The No-Engagement Feedrate must be more than 0.". Passed to the engine
  as `adaptive.no_engagement_feed`.
- `lift_height` (Lift Height, a length, 0 or more): on the ways from cut
  to cut that cut nothing (the same check) the tool goes straight up this
  far off the floor, over at the no-engagement feed (the machine's
  maximum feed when unset), and down at the plunge feed onto the next
  cut's start; every
  other way keeps the cutting feed at the floor. Left out or 0, it stays
  at the floor. Less than 0 is refused with "The Lift Height must be zero
  or more.". Passed to the engine as `adaptive.lift_height`.
- `both_ways` (true; Direction Both Ways): a front that runs from wall to
  wall may be cut from its end back, against the operation's `direction`,
  where its end is nearer the tool than its start by more than the tool's
  diameter, the tool stays down on the way to it, and the way and the cut
  keep within the maximum engagement. Closed rings, the wall loops and
  each area's first front (after its helix too) keep `direction`. With a
  Lift Height a way that cuts nothing is lifted, so a front is cut back
  only where the way to it cuts; otherwise it keeps its direction and the
  way its lift. The panel shows it as Direction Both Ways and sends
  `direction` `climb` with `both_ways` true.

**Ramps** (in its kind, with a helix entry, `entry` `{"kind": "helix"}`,
or for `ramp_clearance` a zig-zag `ramp` too):

- `min_ramp_diameter` (Minimum Ramp Diameter, a length, more than 0):
  where the helix into a closed area would have to be made smaller than
  this to fit it (or where the tool would plunge or ramp for want of
  room), the area is left uncut, the others are cleared and the
  operation's notes say so: "Left uncut: 1 area. The helix into this area
  cannot be made: the Minimum Ramp Diameter is … mm, and at most … mm fits
  here. Use a smaller tool or a smaller Minimum Ramp Diameter." With nothing else to clear, generating is refused in those words,
  the area's place given with the refusal and shown in the view (no
  coordinates in the words). Left out, a fifth of the tool's diameter, at
  most the helix itself (`cam_operation_auto` gives it). A helix asked for
  smaller than it is
  refused: "The helix is smaller than the Minimum Ramp Diameter: set a
  larger Helical Ramp Diameter.". Areas entered from outside the stock
  (Stock Contours) need no helix.
- `max_ramp_stepdown` (Maximum Ramp Stepdown, a length, more than 0): no
  turn of the helix goes down more than this; the helix turns at the
  angle `atan(stepdown / (2 pi radius))` at its fitted radius where that
  is shallower than the Ramping Angle. A ramp taken where the helix does
  not fit keeps its angle.
- `ramp_clearance` (Ramp Clearance Height, a length, 0 or more): each
  level's helix or ramp starts this far above the level's top (the
  stock's top, or the level above), at most at the retract height (and no
  higher than the Feed Height), and goes down through the air at its
  slope.
- Refused out of range: "The Minimum Ramp Diameter must be more than 0.",
  "The Maximum Ramp Stepdown must be more than 0.", "The Ramp Clearance
  Height must be zero or more.". Passed to the engine as
  `adaptive.both_ways`, `adaptive.min_ramp_diameter`,
  `adaptive.max_ramp_stepdown` and `adaptive.ramp_clearance`.

**Rest Machining** (`rest`: `{"kind": "previous_operations"}` or
`{"kind": "operation", "operation"}`, as [Rest Machining](#cam-rest-machining)'s
`source`): only what those operations left is cleared, at the operation's
own engagement, for a smaller tool after a bigger one. Left out, the whole
area is cleared. The tool comes down where the floor is cut already or
outside the stock, else by its entry. Leftovers thinner than a tenth of the
tool's radius are left. It goes out of date with the operations it follows.

- `notes` of the generated operation: "Rest Machining: no operation comes
  before this one, so the whole area is cleared." and "Rest Machining: the
  operations before left nothing here for this tool to cut." (no moves);
  neither is an error.
- Refused: `{"kind": "bigger_tool"}` ("Adaptive Clearing's Rest Machining
  follows the previous operations or a chosen one."), a chosen operation
  that is missing, suppressed, after it or in another setup, one followed
  that fails, a setup on a lathe (Rest Machining's words).

**Stock Contours:** `stock_contours`, `extension_method`, `stock_offset`
and inputs of chains as on a [Pocket](#cam-pocket-and-stock-contours).
With Stock Contours the material is the area inside the stock box, the
tool's center may go out to a millimetre and its radius past it, and the
fronts grow in from where the tool is clear of the stock (no helix; the
entry a plunge there whatever `entry` says), so every depth starts in the
air outside the stock; where the tool goes up between fronts it comes
down on ground already cut at that depth (beside a thin sliver, not onto
it), and the finished toolpath is checked for it: a way down onto uncut
stock is refused with "Stock Contours: the tool would come down onto uncut
stock in this area. Clear it with a Pocket instead.", the place shown
(the coordinates only in the detail for agents).

**The planner:** a stretch of the engagement measure never spans a lift;
the opening spiral after a plunge or a ramp is kept within the limit; the
fronts keep off the walls only what the grid needs, so a slot a little
wider than the tool is cleared at any engagement (up to eight tries); with
Stock Contours the room outside the stock grows with the grid.

Code: `core/cam/src/ops/adaptive.rs` (the schedule's fronts cut back, the
replay that keeps them down under a Lift Height, the refusals, the ramp's
start), `core/cam/src/ops/entry.rs` (`helix_angle`, the cap of a turn),
`core/model-cam/src/document/cam.rs`, `app/cam/MainWindowCam.cpp` (the
panel). Tests: `core/model-tests/cam/src/adaptive_engagement_2824_tests.rs`
(`adaptive_clearing_takes_its_maximum_engagement`: the default and an
explicit 45 give the same toolpath, 90 another, kept through an edit and
a save and reopen;
`a_saved_stepover_is_not_used_by_adaptive_clearing_or_rest_machining`:
1 mm and 8 mm on Adaptive Clearing and 0.5 mm on Rest Machining give the
toolpaths of none, a reopened design regenerates, and a Pocket's stepover
still spaces its loops; a radius and the equal diameter, a literal and a
parameter
expression, posting the same program),
`core/model-tests/cam/src/finishing_passes_tests.rs` (Stock Contours and
open chains, every setting saved and opened again unchanged and left out
when unset or cleared), and the engine's tests in
`core/cam/src/ops/adaptive.rs` and `entry.rs` (the slots of 6.2, 6.5 and
7 mm with a 6 mm tool at 45° and 90°, the measure across a lift, the
opening spiral, the sliver, quiet ways only for the feed and the lift;
Both Ways at 30°, 45° and 70°, straight and smooth, with and without a
Lift Height; the refusals; the stepdown and the clearance for the helix
and the zig-zag; `a_pocket_refused_at_the_default_engagement_is_cleared_with_more`).

## CAM: Rest Machining

Rest Machining (`{"type": "rest", "from_tool", "source"}`) cuts what
earlier cutting left (docs/cam.md, "Rest clean-up"). It has no stepover.
The kind's `source`:

- `{"kind": "bigger_tool"}`: the default, not written: what the bigger
  tool `from_tool` (its number in the setup's machine's library) left: its
  diameter, and the stock to leave of the last operation before it that
  cut with that tool, go to the engine's rest clean-up; refused without
  `from_tool` or when that tool is not in the library.
- `{"kind": "previous_operations"}`: the stock as every earlier operation
  of its setup that is not suppressed cuts it, in their order.
- `{"kind": "operation", "operation"}`: the stock as one earlier operation
  of its setup (its id) cuts it; two operations with the same tool are
  followed apart. Without inputs of its own the rest takes that
  operation's areas.

```json
{"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {"type": "rest",
  "source": {"kind": "operation", "operation": 2}}, "tool": 3,
  "inputs": [{"kind": "region", "sketch": "F3", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
  "depths": {"bottom": -3}}}
```

- **The cut** (from earlier operations): those operations' toolpaths,
  computed as `cam_generate` computes them, are cut into the setup's stock
  on the stock simulation's height map (`cam_simulate`'s, an eighth of the
  smallest tool's diameter, this one's too); the rest cuts its pocket
  loops at each level only where its tool meets material left above the
  level within its areas (more than 0.01 mm). Its areas, depths and stock
  to leave stay its own. Nothing left: no moves.
- **Refused in words** (the operation's `error`, no clearance assumed):
  `Choose the operation the rest machining follows.`; the operation it
  follows is suppressed, deleted, after it, in another setup, or the rest
  itself; no earlier operation (Previous Operations); `The operation the
  rest machining follows fails, so the material it leaves is not known.`
  (`An earlier operation of the setup fails, …` for Previous Operations);
  a setup on a lathe; an input of an open chain.
- **Out of date:** its fingerprint takes the followed operations' own
  fingerprints in their order and the stock body's version and placement:
  editing, moving, suppressing or deleting one, or the model it reads,
  marks the rest out of date; one it does not follow does not.
- In a [toolpath pattern](#cam-toolpath-patterns-and-sort-by-tool) a rest
  machining is refused (post, simulation) unless the operations it follows
  are in the same pattern.

Code: `core/cam/src/ops/rest.rs` (`RestStockOp`, `rest_from_stock`),
`core/model-cam/src/document/cam.rs` (`rest_upstream`, `cam_rest_stock`),
`core/model/src/cam/mod.rs` (`RestSource`). Tests: `ops::rest` in
`core/cam`, `core/model-tests/cam/src/rest_2821_tests.rs`; Adaptive
Clearing's in `adaptive_rest_tests.rs`.

## CAM: Drill and holes

### Drilling

`{"type": "drill", …}`:

- `chip_break` (pecks that back off instead of leaving the hole) and
  `canned_cycle` (on by default: the holes may be written as the
  controller's canned cycle); whether cycles are written at all is the
  setup's `post.canned_cycles` (off by default). Probing the work zero
  (`probe_work_zero`, MillenniumOS' G6600) is passed to the post settings.
- **Cycle Type** (`cycle`) picks the cycle; left out, `peck` and
  `chip_break` decide. `drill`: in one go (G81). `spot`: in one go, with
  `dwell` when given (G81 / G82). `dwell` (Counterboring): G82, refused
  without a `dwell` ("Counterboring dwells at the bottom: give it a
  Dwelling Period."). `peck`: full retract (G83). `chip_break`: partial
  retract (G73). `auto`: a spot drill tool spots; otherwise by depth over
  diameter, up to 1 in one go, up to 4 chip breaking, deeper full retract;
  `cam_operation_auto` gives its choice as `drill_cycle`.
- `dwell` is in seconds (a dwell with pecks is refused); without canned
  cycles (or on a controller without G82) it is written as the dialect's
  dwell (`G4`) after each hole's bottom.
- `peck_reduction` and `min_peck` (pecking cycles): each peck after the
  first is that much shorter, never shorter than the minimum (nor
  0.05 mm); the pecks then differ, so they are written as moves, never as
  a canned cycle.
- `tip_through` (Drill Tip Through Bottom) lowers the bottom by the
  drill's point length (`D / 2 / tan(point angle / 2)`; tools without a
  point angle: none) plus `break_through`.
- On a lathe only the cycles `peck` / `chip_break` already say are
  allowed.
- The cycle values `dwell`, `peck_reduction`, `min_peck` and
  `break_through` are checked when the operation is added or edited, and a
  parameter's rename rewrites them.

Code: `core/cam/src/ops/drill.rs` (`reduced_levels`, dwells),
`core/cam/src/toolpath.rs` (`CycleKind::Dwell`, `Toolpath.dwells`),
`core/cam/src/post/mod.rs` (`cycle_words`, dwells in the write loop),
`core/model-cam/src/document/cam.rs` (Drill arm, `drill_point_length`).
Tests: `core/cam/src/post/drill_cycle_tests.rs`,
`core/model-tests/cam/src/drill_cycle_h2a_tests.rs`.

### The holes of a setup's bodies

`cam_holes` lists the holes and bosses of a milling setup's bodies whose
axes lie along the setup's Z (within 0.1°), in work coordinates, the
design unchanged; a lathe setup is refused.

- `holes`: `{id, kind: hole|boss, body, occurrence, faces, center: [x,
  y], diameter, top, bottom, depth, end, partial, countersink, open,
  steps, thread, feature, feature_hole}`; `occurrence` the placement it is
  in (`"O1/O4"`, left out for the root's bodies and a nest's copies): a
  component placed twice gives each hole twice, alike.
- `feature` and `feature_hole`: the Hole feature of this design that made it
  (by its faces' names, a copy's or a thread's piece's too) and the hole's
  index there; left out for a linked or library part's hole. `thread`: the
  thread the design has on it ([The threads CAM reads from the
  design](#the-threads-cam-reads-from-the-design)) `{designation ("M6x1 - 6H",
  " LH" when left handed), major, minor, pitch, hand: right|left,
  modelled, depth (from the hole's start; null: the whole wall), tapers}`,
  else null. A hole whose thread (a Hole or a Thread feature's) took all or
  a part of its drilled wall (a modelled thread, a cosmetic one that
  tapers, an undercut) is found by the bore measured before the thread: one
  step from its start to its bottom at the drilled diameter. `faces` names
  the piece of the wall that is left, or the wall it was when none is. So
  are the copies: those of a pattern or a mirror of the hole and its Thread
  feature, and those a pattern, a mirror, a copying `move` or a `derive`
  makes of the hole with its body, a scaled one at its own size
  (`Document::threaded_bores`). The bore goes with its body through a
  `move`, an `align`, a transfer to another component and a `scale` after
  the thread: wider by the scale across its axis and longer by the one
  along it, left out where it is not round any more. `thread` is the one
  the `threads` query lists there, at the size it has in the scaled body
  ([The thread of a body scaled after
  it](core.md#the-thread-of-a-body-scaled-after-it)). An uneven `scale`
  that puts a face of a body out of round keeps all its faces as splines:
  those that lie on a cylinder or a cone are read as that, so a plain hole
  of a cut circle is found too. A bore
  goes on to the body its body was joined to by a `combine` or another
  feature, a tool of another component where the join read it, and has the
  moves and scales of each body while it was on it. A hole through two bodies
  that were joined is one hole; threaded in the upper one only, its
  `thread` is as deep as that one. A counterbore, a countersink or a
  lower face that a later feature cut over it ends the bore there, and so
  does a joined body that fills its end (a boss sunk into its plate). The bore
  is taken only
  while it is still in the body (empty out to its wall, material around
  it): not after a later feature filled it or cut a wider hole all along it,
  nor when the kernel cannot tell.
- The cone of a cosmetic taper pipe thread (NPT, Rc, *Tapered* on; a Hole
  feature's or a Thread feature's) is a part of the drilled wall it was
  cut into, no step and no countersink: the hole goes from
  its face to its bottom and is as wide as it was drilled, also in a part
  thinner than the taper, where no cylinder is left. `faces` has the cone
  too, and a drilling picks the hole by either face. The diameter of a hole
  that is all cone is the one its feature drilled; where no feature tells
  it (a derived body), the cone's where it is narrowest.
- The pieces of a split face are one wall; coaxial walls meeting end to
  end (or across a cone that meets both) are one hole with `steps` from
  the top down (`{diameter, top, bottom}`): a counterbore over its hole, a
  counter-drill. A hole's `diameter` is its smallest step, a boss's its
  largest.
- `end` (a hole's; a boss's null): `drill_point` when a cone on its axis
  meets its lowest wall's bottom, `through` when there is no material just
  under that bottom on the axis (a floor thinner than 0.02 mm is a
  break-out), else `flat`.
- `partial`: a wall's area is less than 98% of a whole turn (an open side
  at an edge). `countersink`: a cone meets the top.
- `open`: no material just over the top, so a tool comes to it from the
  setup's side (false: drilled from the other side, under a ledge). With a
  kernel that cannot test points it is true only when the top is the
  body's highest point, else null (not known); `through` likewise only
  when the bottom is the body's lowest point.
- The order: holes before bosses, by diameter, then from the highest top,
  then by Y and X.
- `faces` of a threaded hole whose thread took its wall's face names that
  wall, and a pick of the name in CAM is the bore as found here (where its
  body is now, as far as later features left it): a point, a Helical Bore's
  or a Thread Milling's hole, a live tool's hole, a work or spindle axis, a
  blind wall for Auto Bottom.
- `groups`: alike holes (the same kind, steps, end, partial, countersink,
  open and thread with its depth): `{kind, diameter, depth, top, end,
  thread, steps, partial, count, holes}`, `holes` their ids.
- With a drilling, `operation` (the one edited) and/or `changes` (its
  fields as `cam_operation_edit` takes them; a new one's with `kind` and
  `tool`, as `cam_operation_auto`), the answer also has `drilled`:
  `{picked, added}` the ids of the holes it picks and its Hole Selection
  adds, or `{error}` with the rule's refusal, and its `fix` where one is
  known: `{bottom}` for a found blind hole too shallow, the deepest Bottom
  (work Z, rounded up to 0.01 mm) that keeps the tip in every found blind
  hole. The Drill panel offers it as a button.
- With `tool_search` (`{smaller, larger, skip}`: how much smaller and
  larger a drill may be than the holes, 0.1 and 0.5 mm when left out, and
  the places not searched: `setup`, `machine`, `crib`, a library as
  `user/<file id>` or `project/<file id>`), a drilling's answer also has
  `tool`: the drill for its holes from those places in their order
  (`{sources, holes, diameters, threaded, smaller, larger, pick, short,
  message}`, a `pick` with its place, name, diameter, flute length and
  the flute length needed). A tapped hole's drill is its thread's tap
  drill: a straight thread's major diameter less its pitch, a taper pipe
  thread's `tap_drill` of the `thread_sizes` query.

Tests: `core/model-tests/cam/src/holes_h1a_tests.rs` (a plate with
through holes, a counterbore, a drill point, a half hole at the edge, a
cross hole along X left out, a boss; a floor or a break-out; a setup from
below; a wall in two pieces; a component placed twice; refusals),
`holes_h1c_tests.rs` (a Hole feature tapped M6x1 - 6H at two places beside
a plain one: feature, thread, groups apart; a left-handed thread along
part of the wall), `taper_holes_7229_tests.rs` and
`tools/cli/tests/cam_taper_pipe_holes.json` (1/2-14 NPT holes in plates
thicker and thinner than the taper, a blind and a countersunk one),
`modelled_thread_part_7239_tests.rs` and
`cli.cam_part_thread_holes` (modelled threads along a part of the wall: the
whole hole in `cam_holes`, in Make Hole Operations, in a Helical Bore and
in a Thread Milling), `threaded_bores_7246_tests.rs` and
`cli.cam_threaded_bores` (cosmetic tapering threads, copies of threaded
holes, later cuts over a bore whose thread took the whole wall),
`threaded_walls_7247_tests.rs` and `cli.cam_thread_feature_holes` (holes
with a Thread feature and their copies, smaller copies with their own
size's thread, moved and derived bodies),
`scaled_threaded_bores_7248_tests.rs` and `cli.cam_scaled_thread_holes`
(bodies scaled after the thread, evenly and more along the holes than
across them, there with cylinders kept and with spline walls),
`joined_threaded_bores_7251_tests.rs` and
`cli.cam_joined_thread_holes` (bodies joined to another after the thread,
moved and scaled before and after it, a copy and a body of another component
joined, a hole through both and one the other body fills at its end).

### Hole Selection on Drill

A drilling's `kind` takes `holes` (left out: the picks alone): `{mode,
min, max, same_depth, same_top, partial}`. The holes it finds in the
setup's bodies (`cam_holes`) are drilled after the picked ones, found
again whenever the model changes (a new hole of the rule makes the
drilling out of date; Generate drills it).

- `mode: same_diameter`: every hole with the diameter of a picked hole (a
  pick of a hole's wall; a pick of a point or an edge compares with
  nothing). `min` and `max` are refused with it ("Same Diameter takes the
  picked holes' diameter: leave the diameters out.").
- `mode: diameter_range`: every hole from `min` to `max` (a hole's
  smallest step; either may be left out, not both: "Diameter Range needs a
  smallest or a largest diameter."; any length, a parameter's
  expression); no pick needed.
- `mode: same_thread`: every hole with the thread of a picked tapped hole
  (from a Hole or a Thread feature), whatever its drawn diameter (all the
  M6 holes; Make Hole Operations'
  tapped groups); `min` and `max` are refused with it ("Same Thread takes
  the picked holes' thread: leave the diameters out.").
- `same_depth`, `same_top` (Only Same Hole Depth, Only Same Z Top
  Height): only holes as deep as, or with their top level with, a picked
  hole; refused with no hole picked.
- `partial` (Include Partial Holes): holes whose wall is not a whole turn
  too; left out by default.
- A hole is added only when it is `open` (no material over its top from
  the setup's side); never a boss. Each added hole is a `point` input on
  its drilled wall (its smallest step) with its placement's occurrence, so
  Auto Bottom from a blind wall works as for a picked hole (also of a wall
  its thread took, or left a piece of: the floor `cam_holes` finds for it);
  a drilling has one Bottom, so holes of different depths need Bottom set
  or Only Same Hole Depth.
- With a Bottom given, a found blind hole that the drill's tip would go
  deeper than (the Bottom, lowered by the point and Break-Through Depth
  with Drill Tip Through Bottom) is refused, at Generate and in
  `cam_holes`' `drilled`: "Hole Selection found a hole 6 mm deep: the
  drilling's Bottom goes deeper. ...", with the hole as its place (a point
  in the model) and its work X and Y in the detail. A drill-pointed hole lets
  the tip go past its wall by the drill's point length. Picked holes are
  not checked.
- Refused on a lathe setup. A parameter's rename rewrites `min` and
  `max`.

Tests: `core/model-tests/cam/src/holes_h1b_tests.rs` (Same Diameter,
Diameter Range without picks and with partial holes or inches, Only Same
Hole Depth / Z Top and their refusals, never a hole under material or not
known open, a new hole found again, the rule's checks, a parameter
renamed, a found blind hole shallower than the Bottom).

### Make Hole Operations

`cam_hole_plan` gives Make Hole Operations' plan for a milling setup,
ready for `cam_operation_add`; nothing is changed:

- `rows`: the setup's holes in groups (as `cam_holes`' `groups`) within
  `min` and `max`, each `{group, count, holes, diameter, drill_diameter,
  thread, depth, end, top, steps, tool, ticked, number, reason, note,
  bore, operation}`:
  `drill_diameter` the diameter its drill is chosen for (a tapped group's
  tap drill, 17.473 for 1/2-14 NPT, as the `thread_sizes` query's
  `tap_drill`), `tool` the drill the rule of `cam_holes`' `tool_search`
  picks for it, `number` the machine's tool number when the
  tool is the setup's or the machine's (or the one chosen in `tools`),
  `ticked` false for a group in `skip_groups` or with a `reason` it is not
  drilled here ("Partial holes (cut open at an edge): not drilled here.",
  "Not open from this setup's side.", "No drill this large (the largest
  searched is Ø…): use a Pocket or a Helical Bore."), `bore` the end mill
  at hand that bores the group and `operation` `helical_bore` when it is
  planned so ([Helical Bore in Make Hole
  Operations](#helical-bore-in-make-hole-operations)), `note` for a tapped group
  ("…: tap drill only, tapping later.") or a stepped one ("Stepped
  (counterbore Ø…): drilled only, the counterbore later.").
- `operations`: one Spot for the ticked groups at each top (with `spot`,
  to the Spot Diameter), before them, then one Drill a group, kept to it
  by its Hole Selection (`same_diameter`, or `same_thread` when tapped,
  with `same_depth` and `same_top`), drills of one tool together; a group
  without a tool gets an operation without one (tool 0), flagged.
- `spot`: the Spot's tool, `{pick, short, make, diameter, depth, number,
  stock_above, left_out, flute_needed, message}` (`null` without a Spot):
  `pick` the tool chosen (a spot drill at hand, a chamfer mill at hand,
  then the libraries'), `depth` its cone's depth for the Spot Diameter,
  `number` the machine number the Spot takes; `tools`: the tools to put in
  the machine first (`{machine, tool, from, words}`): a crib's or a
  library's pick as it is, else one made to the holes, its name saying to
  check it. A new tool without speeds gets the calculator's for the
  setup's stock material (or `material`), flood.
- `message`: in words ("No holes to drill in this setup's range.", "3
  operations for 2 groups of holes. 1 tool put in the machine, 1 of them
  made to the holes: check it before posting.", and, with no Stock
  Material, what the made tools' speeds are for).

Refused: an unknown setup, a lathe setup, an unknown field.

The flutes reach from the stock top: the planned operations set no Top,
so Generate measures their depth from the stock top and refuses a tool
whose flutes are shorter ("The hole is deeper than the tool's flutes are
long."). A group's `flute_needed` (its drill's) is the holes' bottom below
the stock top, with the drill's point and, through, the break-through; a
drill whose flutes reach only from the holes' top is `short`. The Spot's
is its cone's depth plus `stock_above`, how far the lowest spotted top is
under the stock top (left out when flush): a spot tool too short is
passed over, named in `short` and in the message; with none other, `make`
gives the flutes a spot drill made for the Spot needs. A `spot_tool`
chosen too short leaves the Spot out (`left_out`, the number of Spots
left out) with words in `spot`'s `message`, rather than a Spot that fails
Generate.

Code: `core/model-cam/src/document/cam/holes.rs` (`cam_hole_plan_json`,
`plan_tool`), `core/model-cam/src/cam/hole_tools.rs` (`HolePlanAsk`,
`ToolSearch`, `suggest`, `spot_pick`), `core/model-api/src/cam.rs`
(`HolePlanQuery`). Tests: `core/model-tests/cam/src/holes_h1c_tests.rs`
(groups, Spot and Drills added and posted, a drill made, the spot tool's
order), `holes_plan_stock_top_5406_tests.rs` (the holes' top under the
stock top: tools that reach from it generate, a spot tool chosen too
short), `modelled_thread_holes_7234_tests.rs` and
`cli.cam_modelled_thread_holes` (holes whose modelled thread left no piece
of the wall: the plan added as it is and generated), `hole_tools` unit
tests in `core/model`.

## CAM: toolpath patterns and Sort by Tool

### Toolpath patterns

`cam_setup_edit`'s `patterns` (a mill setup's, all of them; `[]` clears
them): runs of the setup's operations cut again at more places of its work
XY, several parts from one program. Each:

- `name` ("Pattern"); `operations` (ids; they must stand together in the
  setup's list and are cut in its order; an operation is in one pattern
  only);
- `kind` `{"type": "linear", "direction": [x, y] (default [1, 0]),
  "count" (default 2), "spacing"}`, `{"type": "grid", …, "direction2"
  (default [0, 1]), "count2", "spacing2"}` (directions not along each
  other; at most 1000 a direction, 10 000 copies; a spacing more than
  zero, at most 100 m; left out: the stock's size along the direction plus
  10 mm) or `{"type": "circular", "axis", "count", "angle",
  "rotate_copies"}`, copies round an axis;
  - a direction picked in the design in place of the numbers:
    `{"at": <reference>, "occurrence", "flip": true}`, a straight edge, a
    sketch line, an axis, or a flat face or a plane, whose normal it is. It
    follows the model. One that does not lie across the work Z is refused;
  - `axis`: `{"at": <reference>, "occurrence"}`, a round edge, a cylinder's
    face, a straight edge or an axis along the work Z, or a point it goes
    through, or `[x, y]` in the setup's work;
  - `angle` (degrees or an expression, default 360, not zero, at most a
    full circle either way): the copies spread over it as the design's
    Circular Pattern spreads them, `angle / count` apart in a full circle,
    else the last one at the angle; above zero counter-clockwise seen from
    above. `rotate_copies` (default true): each copy turned about the axis;
    `false`: only moved, the middle of the setup's stock going round;
  - `count`, `count2`: a whole number of 1 or more, or an expression that
    comes to one. Counts, spacings and the angle follow the rename of a
    parameter they name, which is not deleted while they use it, and a
    change of it changes the program and leaves the toolpaths up to date;
- `order`: `by_operation` (default, Order by Operation: each operation on
  every copy before the next, one tool change each), `preserve_order`
  (Preserve Order: every operation on one copy before the next copy) or
  `by_tool` (Order by Tool: as `by_operation`, the operations sorted by
  tool first as [Sort by Tool](#sort-by-tool) sorts a setup's, never one
  ahead of what it depends on);
- `skipped` (copy numbers; copy 1 is the operations as they are; copies
  are numbered along the first direction, row by row along the second,
  round an axis the way the angle goes; a number past the last copy is kept
  and has no effect), `suppressed`, `work_offsets` (not with copies that
  are turned: a work offset cannot turn one).

Refused on a lathe and on a nest's sheet. A copy of a pattern's operation
(`cam_operation_duplicate`) is in the pattern; a deleted operation, or one
moved to another setup, leaves it (a pattern left empty goes); a move
that splits a pattern's run is refused.

- Only the setup's program makes the copies (an edited operation changes
  every copy; nothing to regenerate): the post, `cam_simulate`,
  `cam_playback`, `cam_timeline`, the machine check and the run-alone
  check all see them. Each copy's operation is named "<name>, copy k of
  n".
- A turned copy is the operation's toolpath turned about the work Z, move
  by move: an arc stays an arc the same way round (climb stays climb), a
  helix a helix; heights, feeds, dwells and drilling cycles stay.
- A direction or an axis whose geometry is gone, or no longer lies as it
  must, is the pattern's `error` ("Direction 1 cannot be found: …"), and
  its operations fail with it, the pattern named, until it is picked again;
  the setup's other operations generate as before.
- Between two copies cut with the same tool the tool goes straight up to
  the safe height, across, and down by the copy's own first move.
- The simulation's stock has a copy of the setup's stock (and the part) at
  every copy that is cut, on one grid over them all (at most 4 times the
  nodes, so coarser with many copies).
- Output: shifted coordinates in the setup's work offset; with
  `work_offsets` copy k is written in G54 + k − 1 (refused past G59, and
  by posts that change no work offset: Estlcam, MillenniumOS, posts of
  your own without `work_offset_per_copy`) with copy 1's coordinates, the post going up to the safe
  height before each change and back to the setup's work offset at the
  end (the simulation and the checks still place the copies at their
  spacing). `cam_post`'s `copies` posts some copies only
  ([CAM: posts, machines and tool libraries](#cam-posts-machines-and-tool-libraries)).
- A manual G-code block after a pattern's operation comes after that
  operation's last copy. A rest machining in a pattern is refused (post,
  simulation) unless the operations it follows are in the same pattern
  (its copies would come down into stock never cut).
- `cam_setups` gives each pattern's values as they come to now: `count` (all
  its copies), `counts` (along each direction), `spacings` and `directions`
  (work X and Y), or round an axis its `center` and `angle`, and `copies`
  (`{number, shift}` as cut, with `turn`, the degrees it is turned about the
  work zero before the shift, when it is turned), or its `error`; and a
  `warning` when the stock of two copies overlaps, each turned with its copy
  (not refused). `cam_setup_work` with `patterns` in its `changes` gives
  their rows the same way as `patterns` without changing the design;
  `cam_simulate` / `cam_playback` / `cam_timeline` rows and
  places, and the machine and run-alone findings, carry `copy` for a
  pattern's operations (a place may name one: `until: {operation, move,
  copy}`).

Code: `core/cam/src/pattern.rs`, `core/model/src/cam/pattern.rs`,
`core/model-cam/src/document/cam/patterns.rs`. Tests:
`core/cam/src/pattern_tests.rs` and `pattern_turn_tests.rs`,
`core/model-tests/cam/src/pattern_pt1_tests.rs`,
`core/model-tests/cam/src/pattern_parameters_6686_tests.rs` and
`pattern_directions_7227_tests.rs`, and a circle through the controllers'
simulators in `core/cam/tests/sim/controller_sim.rs`.

### Sort by Tool

`cam_setup_sort_by_tool` sorts a mill setup's operations by tool, as one
undo step, so the program changes tools fewer times. It never moves an
operation ahead of one it depends on: an earlier operation that cuts where
it cuts with another tool (each operation's footprint: the cells of a grid
its cutting moves pass over, widened by the tool's radius; rapids left
out), the operation a rest machining follows, and an earlier operation of
its own tool (their order is kept). Nothing moves past an operation with
manual G-code after it, a suppressed operation (its toolpath is not known)
or a rest machining of the previous operations (which those are would
change). A pattern's operations move together, every copy's cuts in their
footprint. Each next operation is the earliest free to go that starts with
the tool in the spindle, else the earliest free one, so an order already
by tool stays as it is (no undo step). It needs the setup's toolpaths:
refused when one fails, and on a lathe setup.

Result: `changed`; `seconds_before` and `seconds_after` (when it changed:
the program's run time as `cam_timeline` gives it, before and after);
`tool_changes` and `tool_changes_before` (each time the tool is not the
one before, the first counted); `kept`: each operation left apart from the
others of its tool, with `after` (the operation it stays after) and `why`
(`cuts_there`, `rest`, `manual_code`, `suppressed`, `rest_previous`).

Code: `core/model-cam/src/document/cam/sort.rs`.

## CAM: stock simulation

`cam_simulate` gives the stock as a setup's program cuts it (docs/cam.md
"Stock simulation"): a height map of the stock in work coordinates (a Z
per node of a grid over the stock's box), each move swept by its tool's
cutting end (flat, ball, bull nose, drill point, V-bit), rapids as the
posts write them.

- The grid is an eighth of the smallest tool's diameter apart (at least
  0.01 mm), coarser until it has at most `max_nodes` nodes (1 000 000 by
  default); what lies between nodes is not seen.
- Heights are written to the micrometre as **runs**: pairs of a height
  (µm) and a count of nodes, row by row from the grid's `origin` (X
  first); in a snapshot a pair `0, -n` is `n` nodes unchanged since the
  one before.
- The setup's bodies, meshed and seen from above on the same grid, are
  the **part**: the material left over it (`remaining`) is the stock's
  height less the part's at each node where the part is, a **gouge** the
  part's lowest height round a node less the stock's, and the material
  **beside** it the stock left where the part is not.
- `loose_pieces`: the pieces of the stock that nothing holds after the
  last move simulated, of at least 25 mm²: material more than 0.02 mm
  above the stock's bottom that does not reach the edge of the stock
  before the cut. `size` and `at` (its middle) are in work coordinates
  along X and Y, within a step of the grid; `operation` is the first after
  which nothing held it. A warning: nothing is refused for them. A tab
  narrower than the grid's step can be missed, undercuts are not seen, and
  a piece that reaches the stock's edge is not told.
- `alone`: also each operation run on its own from the uncut stock, its
  rapids that cut the stock (`rapid_cuts_alone`).

The collision check of the spindle assembly (`mitcad_cam::check_collisions`)
takes the stock as cut by the same simulation unless its options ask for
the stock before the cut (`"stock": "before_cut"`).

Code: `core/cam/src/stock.rs`, `core/model-cam/src/cam/simulate.rs`,
`core/model-cam/src/document/cam/simulate.rs`, `core/model-api/src/cam.rs`.
Tests: `core/cam/src/stock/tests.rs`, `core/cam/src/collision/tests.rs`,
`core/model-tests/cam/src/simulate_tests.rs`.

### Simulate's readouts

Simulate steps through the generated moves, says the work offset, the
tool tip, the spindle speed and the feed at the slider's place, and
estimates the run time. `cam_toolpaths` gives what it reads beside the
drawn moves:

- **Every computed operation:** `work_offset`, 1 to 6 for G54 to G59: the
  setup's, on a lathe's sub-spindle (`sub_spindle: true`) the hand-over's
  (`lathe.hand_over.work_offset`, G55 by default), as the program writes
  them.
- **A lathe's operations:** `source_moves`, one number per drawn move
  (`toolpath.moves`): the index of the move it is part of in the
  operation's own moves (`turn_path.moves`, or a live tool's
  `live.path.moves`). The view draws a turning arc, and a live tool's arcs
  and moves round the diameter, as short lines; those lines share their
  move's index, so a drawn move's source move is one of
  `0..=source_moves.last()`, in order without a gap.
  `feed_per_revolution: true` on a turning operation (not a live tool's):
  its drawn moves' `feed` is per revolution (a thread's lead).
- **On the sub-spindle:** `work_toolpath` (`{moves}`), the drawn moves as
  the program has them in the sub-spindle's work coordinates, before they
  are turned round onto the part where it was (Y and Z turned round, Z at
  the part's back); one per drawn move, in the same order.
- **A milling setup:** the operation's `tool` has its `length` (the
  stick-out from the gauge line), and the answer has `spindle_nose`
  (`{diameter, length}`) when its machine's spindle has a nose diameter
  and length: the holder and spindle body above the tool as one cylinder,
  the same the machine check uses.
- **Run time:** Simulate's estimate is the sum of the operations'
  `duration` (minutes, the moves at their feeds and the machine's rapid
  rate), partial when an operation has an `error`.

Tests: `core/model-tests/cam/src/simulate_readout_3629_tests.rs` (a lathe
finish's corner arc one source move in the setup's G55; the mill-turn's
sub-spindle facing in the hand-over's G56 with its program moves, a live
tool's unrolled lines one move each; a mill's G57, tool stick-out and
spindle nose).

## CAM: 3-axis operations

Three operation kinds of a setup that machine the bodies' surfaces from
their triangle meshes (each body meshed within 0.005 mm,
`CAM_SURFACE_DEVIATION`, in the setup's work coordinates), added and
edited with `cam_operation_add` and `cam_operation_edit` like the others
(the design in [docs/cam.md](../../../../docs/cam.md), "3-axis
machining").

- **Inputs:** `{"kind": "body", "body", "occurrence"}` for each body
  machined (the setup's bodies when none is given), and faces or sketch
  profiles (`face`, `region`) as the **boundary**, the area the tool's
  center stays in (the stock's outline when none: for roughing and raster
  finishing; waterline finishing runs round everything). Edges too
  (`edges`), but for Horizontal Finishing: those of all the inputs
  together, whatever their heights, bound the areas they close seen from
  above ("The edges picked as the Boundary do not close seen from above:
  pick the edges still missing round the area, or use Select Chain on one
  of them." when they do not). Edges over each other, as the upper and the
  lower rim of an upright wall, are one. Picks that bound nothing, as
  upright edges alone, are refused ("The Boundary picked closes no area
  seen from above: pick the edges round it, or use Select Chain on one of
  them."): only none picked is the whole stock. Curves and points are
  refused for them, and
  bodies for the other kinds.
- **The tool at the boundary:** `tool_containment` is `inside` (the whole
  tool stays inside), `center` (left out: its center goes up to it) or
  `outside` (the tool goes past it by its radius), `boundary_offset` (a
  length, 0 when left out) moves the boundary outward, and inward with
  the tool inside. Both are for the 3-axis operations but Horizontal
  Finishing ("Tool Containment is for the 3D operations with a
  Boundary."). A MitCad before them opens a design that has one of them
  without its CAM, and says so, rather than cut past the boundary. "The tool does not fit inside the Boundary: use a smaller
  tool, a smaller Additional Offset, or set the Tool Containment to
  Tool Center on Boundary." when nothing is left. Of several areas those
  the tool does not fit in and those with nothing to
  cut are left out with a note ("1 area of the Boundary is too narrow for
  the tool and is left out.", "1 of the 2 areas of the Boundary have
  nothing to cut and are left out.").
- **Boundary faces of any shape** (`document/cam/covered_faces.rs`,
  `mitcad_cam::covered`): planar faces
  level with the work plane give their outlines, as for the 2D
  operations. When one picked face, in any of its placements, is not
  planar and level (curved, sloped, freeform), every face of the
  operation gives the area it covers seen down the tool axis: its
  triangles from `Kernel::face_meshes` (within 0.005 mm), placed in their
  occurrence and nest copy, laid flat on the work plane and joined, so
  that faces that meet or overlap seen from above make one region (one
  run). A face seen edge-on (a vertical wall) adds nothing; when nothing
  else bounds the operation, it is refused: "The faces picked as the
  Boundary cover no area seen from above (walls seen edge-on): pick faces
  that face up or down, or a sketch profile." Sketch profiles stay
  regions of their own. The 2D operations keep their face rules.
- **Defaults:** the top is the stock's top, the bottom the stock's bottom;
  stepover and stock to leave as for the others.
- **Out of date:** the fingerprint covers the bodies they read, the
  setup's bodies (their versions and placements) when they pick none.

| Kind (`kind`) | Fields | What it does |
|---|---|---|
| `{"type": "roughing_3d", "adaptive", "fine_steps", "fine_step_down"}` | `depths` (`step_down`: the smaller of the flutes and the diameter), `stepover` (40 % of the diameter), `stock_to_leave`, `direction`, `entry`; `adaptive` true: each level by adaptive clearing, with its settings, Stock Contours and the fine stepdown ([below](#cam-3d-adaptive-clearing)) | Levels from the top down, at most the step down apart, and at each floor of the bodies raised by the stock to leave (by `axial_stock_to_leave` when given); each level a pocket of where the tool's cylinder (grown by the stock to leave) may go, inside the boundary. A flat or bull nose end mill |
| `{"type": "raster_finish", "angle", "slope"}` | `angle` (degrees from the work X; 0), `slope` (cut only where the surface is at most this steep, degrees from the horizontal; every slope), `stepover` (a tenth of the diameter), `stock_to_leave`, `depths.bottom` (the lowest the tool goes where nothing is under it) | Parallel passes back and forth over the boundary, the tool dropped onto the surfaces (exact for flat, ball and bull nose end mills), within 0.01 mm between its points |
| `{"type": "waterline_finish", "slope", "ramp"}` | `slope` (cut only where the surface is at least this steep; every slope), `ramp` ([down the walls in one ramp](#waterline-finishings-ramp); level by level), `depths` (`step_down`: a tenth of the diameter), `stock_to_leave`, `direction` | At each level the loops where the tool just touches the surfaces, climb milling round the bodies by default; only their stretches inside a boundary |

#### CAM: 3D adaptive clearing

`roughing_3d` with `"adaptive": true` also takes, all optional:

- **The settings of [Adaptive Clearing](#cam-adaptive-clearing)** by the
  same names in `kind`: `max_engagement` or `optimal_load`,
  `transition_type`, `min_cutting_radius`, `no_engagement_feed`,
  `lift_height`, `both_ways`, `min_ramp_diameter`, `max_ramp_stepdown`,
  `ramp_clearance`, `rest` (its Rest Machining: only what the previous
  operations or a chosen one left is cleared; with the same notes).
- **`stock_contours`** (with `stock_offset`) on the operation: what is open
  to the stock's side at a level is cleared from outside the stock in, with
  no ramp; areas closed all round get the entry.
- **`fine_steps`** in `kind`: the levels deepest first, as few deep ones as
  the step down allows, and up again from each at most `fine_step_down` at a
  time (more than 0; a quarter of the step down when left out; one that
  gives more than 500 levels is refused when generated) and at each
  floor, only where the deeper cuts left material. The stock to leave is
  then square to the surface. An area with no room for the entry's helix
  (`min_ramp_diameter`, a fifth of the tool's diameter when left out) or
  for the minimum cutting radius is left uncut, never gone down into
  straight, and the operation's notes say how many: "Left uncut: 2 areas
  too narrow for this tool to go down into and clear within its load. Clear
  them with a smaller tool." Where a tight spot has no way within the load
  the cut may go over it, at most 30 %, and the notes say so: "In a tight
  place the cut goes up to 19 % over the load set." Where a wide minimum
  cutting radius leaves no way to keep the load, half of it is taken on
  every level, or a quarter: "The Minimum Cutting Radius leaves no way to
  keep the load in places: 1.50 mm is used there." Left out: every level
  whole, from the top, or as `deep_first` says.
- **`deep_first`** in `kind` (what 3D Adaptive Clearing's button makes): the
  levels deepest first also without `fine_steps`, up again then only at the
  floors; the slopes keep the steps the deep levels leave. A floor smaller
  than a tenth of the tool's area gets no level, and where more than a
  quarter of the step down stays on it the notes say so: "Up to 8.5 mm of
  metal stays on 1 floor too small for a level of its own. Tick Fine
  Stepdown to take it down in steps, or clear it before the finishing."
  Its load is measured on areas of any size. Without it (and without
  `fine_steps`) an area some 190 mm square with a 3.175 mm tool, 350 mm with
  a 6 mm one, smaller with a light `optimal_load`, is too large for that: it
  is planned for the load, but not checked, and the notes say so once: "An
  area is too large for this tool's load to be measured: … Use 3D Adaptive
  Clearing, …". `deep_first` is the way out the note names; mind that it
  changes the order: the deepest level is cut first, over as much of the
  tool's length as the step down allows, then the floors above it. Else use a
  larger tool or clear the area in parts, as after the same note of an
  `adaptive` operation, which has no `deep_first`.
- **`wide_where_shallow`** in `kind`: a level no deeper than a tenth of the
  tool's diameter (the skin on top of the part) is cut half the tool wide,
  where the load asked for is less. Left out: with the load of the others.

With none of them set an operation cuts as it did before there were any.
Without `adaptive` they are kept and not used, but `stock_contours` is
refused: "Stock Contours is for pockets and adaptive clearing." A new
operation with `fine_steps`, `deep_first` or a setting is named "3D Adaptive Clearing 1".

Refused in words: a drill or V-bit (raster and waterline: "The operation
needs a flat, ball or bull nose end mill."; a tapered mill with a ball tip is
taken, by roughing too), a ball for roughing, a slope
outside 0 to 90 degrees, a retract height the bodies reach up to, ramp
and helix entries on the finishing kinds, nothing to cut ("The raster
finishing has nothing to cut within its boundary.").

Code: `core/cam/src/ops/` (`surface`, `zlevel`, `raster`, `waterline`,
`roughing`), `core/model-cam/src/document/cam.rs` (`cam_surface`). Tests:
their own, `core/model-tests/cam`
(`three_axis_operations_machine_the_bodies_surfaces`;
`boundary_faces_5415_tests`: a bowl's face as the Boundary of the three
kinds, as a sketch circle of its rim, two faces that meet one region).

## CAM: the setup sheet

`cam_setup_sheet` gives a setup's sheet for the operator as one HTML page
to print, `{title, html}` (docs/cam.md "Setup sheet"): the machine, the
work zero and offset, the stock (a mill's size and top), the stock
material, the cycle time, the tool changes, the tools in the order they
are loaded (diameter, stick-out, flute length, holder, the operations
they cut and their time), the operations with their speeds, times and
notes, and the totals. `title` heads the page: the setup's name, with
`design`'s name before it when given. It is built from the setup's
timeline (`cam_timeline`), so it says what the posted program does; on a
lathe a stock or model work zero is named as the part's front. The design
is unchanged. Refused: an unknown setup, a setup without a machine
("Choose a machine for the setup: the tools are in its tool library."), a
setup whose timeline cannot be made (the timeline's words).

Its units, parts and version:

- The page is in the setup's Program Units (`post.units`; for `current`
  the units it was posted in) and says so under its title: inches with up
  to four decimals, millimetres with up to three, feeds in in/min or
  mm/min. A tool's name stays as written. The job summary has each setup's
  unit.
- `version`: `{number, date}`, either left out; `date` is `YYYY-MM-DD`.
  `{}` is a design whose changes are saved nowhere ("Design not saved").
  Without `version` the day the design was last saved, when it has not
  changed since.
- The parts the setup machines (`table class="parts"`): name, part number,
  revision, description, material, quantity, project and author by the
  design's property sets, a column only for what one of them has, and how
  many of each when there are several. None of them known: no table.
- Material is the one the setup's `stock_material` means, by its name (the
  body's with From Body); a part whose own is another has a warning
  (`p class="warn"`), one that cannot be compared its own named
  (`p class="own-material"`). Without one the parts' own.

Code: `core/model-cam/src/document/cam/setup_sheet.rs`
(`cam_setup_sheet_json`), `sheet_units.rs`, `sheet_parts.rs`,
`sheet_head.rs` and `sheet_tools.rs` beside it,
`core/model-api/src/cam.rs` (`SetupSheetQuery`). Tests:
`core/model-tests/cam/src/setup_sheet_7224_tests.rs` (units, parts,
version) and
`core/model-tests/cam/src/setup_sheet_a9_tests.rs` (the drilled plate
with a note: the machine, the stock, the tool and its stick-out, the
operation with its note, the cycle time).

## A CAM section that cannot be read

A design file whose `cam` section this build cannot read (a value written
by another build or a newer one that this build does not take, two setups
or operations with one id, a section that is no object) opens without its
CAM instead of being refused: the model, the drawings and everything else
are read and checked as always; the design has no machines, setups or
operations. A section that reads opens with it (a machine's controller of
another build is kept), and a file broken anywhere else (invalid JSON, an
unsupported `version`, a feature's unknown field) is refused, a broken
`cam` or not.

- Opening says why in `load_warnings`, after the warning of the unknown
  fields if there is one: `the design's CAM could not be read, so it
  opened without its machines, setups and operations: two setups or
  operations have the same id`.
- The section is kept like the unknown fields
  ([Fields of a newer MitCad's design](documents.md#fields-of-a-newer-mitcads-design);
  `Document::unknown_fields().unreadable_cam`, the reason): a save over
  the file it was read from drops it (`fields_dropped_by_saving(path)` has
  `cam`), Save As to another file leaves that file as it is, and a save
  over it clears it. The `unknown_fields` query lists `cam` in `fields`
  and `unreadable`, with the save's own words (it does not say that a
  newer MitCad wrote it: this build, a newer one or another build may
  have).
- The application warns on opening ("This design's CAM could not be read
  and was left out (machines, setups and operations). Two setups or
  operations have the same id. Saving over the design drops it.") and asks
  before writing over the file, by Save, by Edit in Place's save of the
  linked design and by Save of the design recovered from an autosave
  (`keep_fields_not_read`): **Save and Drop Them**, **Save As…** (not in
  Edit in Place) or **Cancel**. An MCP save over it is refused;
  `mitcad-cli` writes and warns on stderr (`saving over this design drops
  its CAM …`).

Tests: `core/model-tests/cam/src/cam_tests.rs`
(`a_cam_section_that_cannot_be_read_opens_the_design_without_it`: two
operations with one id, a malformed value and a section that is no object
open with the model and drawings as written; the warnings, with a newer
field too; Save As and a save over the file; a controller of another build
and a valid section keep their CAM; errors elsewhere refused;
`fields_not_read`: what of a file's text is not read, and a missing file
keeps nothing),
`core/model-tests/files/src/recovered_fields_not_read_2587_tests.rs` (the
recovered text flags nothing, taken over from the file it flags the CAM and
the newer field, a broken file is an error) and
`tools/ui-unreadable-cam-test.sh` (mitcad-cli's warnings; Floating: the
warning, Cancel and Save As; Docked: Save and Drop Them). Edit in Place of
a linked design whose CAM cannot be read and the design recovered from an
autosave with the field of a newer MitCad too: the shared scripts
`tools/ui-scripts/unreadable-cam-in-place.mitcad-ui` and
`unreadable-cam-recovery*.mitcad-ui` (an agent's save refused, Save asks,
Cancel leaves the file byte for byte as it was, Save and Drop Them writes
it without them) of `tools/ui-unreadable-cam-in-place-test.sh` and
`tools/ui-unreadable-cam-recovery-test.sh`.

## CAM: posts, machines and tool libraries

A setup's program is written by a post-processor (a **dialect**, or a post
of your own) for the setup's **machine**. The design keeps its machines as
copies with their tool libraries (`tools`), so that a design machines the
same after a library changes; the libraries (the user's, the project's and
MitCad's example machines) are files outside the design. The setups and
operations that use them: [CAM: setups, operations and
machines](#cam-setups-operations-and-machines); a lathe's machine, tools and
posts: [CAM: turning on a lathe](#cam-turning-on-a-lathe).

- **Design commands** (machines, tools, posts of your own, the recorded
  program) are undo steps of the design, named in their rows.
- **Library commands** (`library` `user` or `project`, `project` the
  project's folder) write the library's files only: they are no undo step,
  the design is unchanged, and the designs that copied a machine keep their
  own tools and zones. The example machines (`library` `examples`) are
  read-only: the library commands take `user` and `project` only.
- **Messages** say what is wrong in words.

| Command | Fields | Result |
|---|---|---|
| `cam_machine_put` | `machine`: `{id (letters, digits, _ and -), machine: {name, controller, travel {min, max} (mm, machine coordinates), spindle {min_rpm, max_rpm, spin_up_seconds, nose_diameter, nose_length, power_kw}, max_feed, rapid_feed (mm/min), max_feed_z (mm/min) and acceleration_z (mm/s², the times only) of a mill or a router whose Z axis is slower (left out: as max_feed and acceleration; above zero, refused on a lathe), rigidity (router, small, medium, heavy: the cut sizes of the speeds and feeds calculator), zones, tool_changer, park, table (drawn in the simulation only: a `t_slot` table with slots, pitch, width; a `grid_plate` with pitch, first [x, y], hole_diameter, counterbore [diameter, depth]; or a `bed`; its size [x, y, thickness] and the position [x, y, z] of its top front left corner in machine coordinates), lathe}, tools: {tools}, origin}`. `controller` a milling dialect's id (grbl, grblhal, reprapfirmware, millenniumos, mach3, mach4, linuxcnc, carvera, carvera_air, estlcam, haas_pre_ngc, masso, richauto_dsp, twotrees_ttc6050, centroid), on a lathe a turning dialect's ([CAM: turning on a lathe](#cam-turning-on-a-lathe)), or a post of your own `my:<id>`, taken whether or not the design keeps that post (posting refuses it then) | `{"machine": id}`; replaces the machine of its id; undo `Set CAM Machine`. Refused: a controller MitCad does not write for ("The machine Router has a controller MitCad does not write for."), a dialect of the other kind of machine ("The machine Router is a milling machine; Fanuc (turning) writes for lathes.", "The lathe Lathe needs a lathe controller; grbl writes for milling machines."), two tools of one number. A design file's machine whose controller MitCad does not write for (a design made in another build) is read and kept as it is: the design opens with its setups and toolpaths, and `cam_post` refuses in words |
| `cam_machines_put` | `machines` (at least one, each as `cam_machine_put` takes it: `{id, machine, tools, origin}`), `renumbered` (`[{machine, from, to}]`: tools given another number), `take_waiting` (numbers whose operations wait for a tool, none having the number, and take the tool renumbered to it) | `{machines: [ids]}`: every machine put, each replacing the one of its id, as one undo step `Set CAM Machines`, or none when one is refused. The operations of the setups on a machine that cut with a renumbered tool (`tool`, a rest machining's `from_tool`) follow it to its new number. Refused: a renumber whose new number an operation uses that does not follow ("An operation uses a number a renumbered tool would take: it would then cut with that tool. Choose other numbers."), unless that number is in `take_waiting` (the user was asked); a `to` the machine has no tool of; one tool renumbered twice; the same machine twice |
| `cam_machine_delete` | `machine` | `{}`; undo `Delete CAM Machine`. Refused while a setup uses it |
| `cam_tool_put` | `machine`, `tool`: `{number (1-999), name, shape, diameter, shank_diameter, flute_length (three diameters when left out), length (the stick-out; the flute length and 5 mm when left out), flutes, holder, cutting: {spindle_rpm, feed, plunge_feed} (a feed a length per minute), cutting_data ([{material, spindle_rpm, feed, plunge_feed}] in rpm and mm/min, as `cam_cutting_calculate` gives a tool's `row`; left out, the tool it replaces keeps its own), neck: {diameter, length}, tool_material ("hss" \| "cobalt" \| "carbide" \| "insert"), catalog: {vendor, part_number, notes}, insert, min_bore (the smallest bore, a diameter, a boring bar or an inside grooving or threading tool goes into; refused on other tools), offset}`, lengths and angles as values with units. A milling `shape`: `{"kind": "flat" \| "ball" \| "bull" (corner_radius) \| "drill" (point_angle) \| "chamfer" (angle, tip_diameter) \| "engraver" (angle, tip_diameter) \| "spot_drill" (point_angle) \| "countersink" (angle, tip_diameter) \| "tapered" (taper_angle, tip, tip_diameter) \| "face_mill" (corner_radius) \| "slot_mill" (corner_radius) \| "dovetail_mill" (angle) \| "lollipop" \| "tap" (pitch, left_hand, forming, tap_drill) \| "thread_mill" (angle, pitch, tip_radius, left_hand) \| "reamer" \| "counterbore" (pilot_diameter, pilot_length) \| "boring_head" (min_diameter, max_diameter) \| "probe" \| "router" (profile, radius, angle, quirk, tip_diameter, bearing, points)}` (the kinds: docs/cam.md "More milling kinds"; a router bit: [Router Edge: `router_edge`](#router-edge-router_edge)). Milling tools go on a mill, lathe tools on a lathe (their shapes, the turret station as `number`, `insert` and `offset`: [CAM: turning on a lathe](#cam-turning-on-a-lathe)). A `holder` naming a holder of the user's own brings a copy of it into the design (`cam.holders`), which the tool then uses before the library's | `{"tool"}` as kept, in mm and degrees; replaces the tool of its number; undo `Set CAM Tool` |
| `cam_tool_delete` | `machine`, `number` | `{}`; undo `Delete CAM Tool` |
| `cam_machine_from_library` | `library` (`user`, `project` or `examples`), `id`, `project` (the project's folder), `as_id` | `{"machine": id}`: the library's machine with its tools copied into the design, with its `origin` (`{"library", "id", "version"}`); undo `Set CAM Machine`. When the design does not keep the post of your own its controller names, the post comes from the same library. An unknown example is refused ("MitCad has no example machine of that id.") |
| `cam_machine_to_library` | `machine`, `library` (`user`, `project`), `project`, `as_id` | `{path, version}`: the design's machine written as the next version of its file; the copy names it as its `origin`; undo `Save CAM Machine` (the file stays) |
| `cam_library_put` | `library`, `project`, `machine` (as `cam_machine_put` takes it; its `origin` is not kept), `new`, `expected_version` | `{path, version}`: the machine with its tools written as the next version of its file (version 1 of a new one), checked as `cam_machine_put` checks it, its tools kept by number. With `new` refused when the library has a machine of that id ("The library has a machine of that id already: replace it or add it as a copy.") |
| `cam_library_delete` | `library`, `project`, `id`, `expected_version` | `{}`: the machine's file taken out. Refused: "The library has no such machine." |
| `cam_library_tool_put` | `library`, `project`, `machine` (the library machine's id), `tool` (as `cam_tool_put` takes it, lengths with units), `expected_version` | `{tool, version}`: the tool as kept, replacing the one of its number; refused as `cam_tool_put` refuses (a lathe tool on a milling machine: "The machine Router takes milling tools only.") |
| `cam_library_tool_delete` | `library`, `project`, `machine`, `number`, `expected_version` | `{version}`. Refused: "The machine has no tool 7." |
| `cam_tool_library_put` | `library`, `project`, `id`, `name`, `new`, `expected_version` | `{path, version}`: a new, empty standard tool library (`new`; refused when it exists: "The tool library shop exists already.") or the library renamed |
| `cam_tool_library_delete` | `library`, `project`, `id` | `{}`: the standard library's file taken out; crib entries from it work on (`library_tool_gone`) |
| `cam_tool_library_tool_put` | `library`, `project`, `file`, `tool_id` (the tool replaced; a new tool with a new id when left out), `tool` (as `cam_tool_put` takes it; the number is not kept), `expected_version` | `{tool: {id, version, tool}, version}`: the tool's version counts up when it changed; milling and lathe tools |
| `cam_tool_library_tool_delete` | `library`, `project`, `file`, `tool_id`, `expected_version` | `{version}` |
| `cam_default_tools_add` | `library`, `project`, `file`, `tools` (ids of `cam_default_tools`; every one but those `edited` when left out), `expected_version` | `{added, changed, version}` (tool ids): tools of MitCad's default library put into the user's copy of it as MitCad has them; the copy's other tools stay, and a tool the user changed is replaced only when `tools` names it. Refused: a tool with nothing new ("MitCad's default tools have nothing new for t-… in this library.") |
| `cam_crib_add` | `library`, `project`, `machine` (the library machine), `from: {library, file, tool}`, `number` (the next free one when left out), `expected_version` | `{number, version}`: the library tool as a numbered entry of the machine's crib naming it (`source`). Refused: "The machine has a tool 2 already." |
| `cam_crib_update` | `library`, `project`, `machine`, `numbers` (every entry whose library tool changed when left out), `expected_version` | `{updated, version}`: the entries' fields they do not keep as their own copied from their library tools |
| `cam_crib_back_to_library` | `library`, `project`, `machine`, `number`, `field` (every field that differs when left out), `expected_version` | `{version}`: the entry takes the library tool's value for `field` and stops keeping it as its own |
| `cam_tool_library_from_cribs` | `library`, `project`, `file`, `name` and `new` (a new library), `groups` (each `[{machine, number}]`: the same tool in the cribs, none from a library yet), `expected_version` | `{file, version, tools: [id], linked, machines: [{machine, version}]}`: one library tool per group (the first member's values, the name most members have, the holder and speeds only when all agree) and every member linked to it, its values unchanged and the fields where it differs kept as its own. Refused: a member missing, from a library already, in two groups, two of one machine in a group, or not the same tool as its group |
| `cam_design_tool_update` | `machine` (the design's), `numbers`, `field` (optional: that field of the tools alone, `other` for the values that are no tool field), `project` | `{updated}`: the design's tools copied from the crib its machine came from; undo `Update CAM Tools` |
| `cam_cutting_data_put` | `data: {mill_materials, router_materials, shop}`, `expected_version` (the version read; 0: there is none yet), `library` and `project` ([CNC library items](#cnc-library-items-and-their-places)) | `{path, version}`: the user CAM library's `cam/cutting-data.json` written as the next version; the design is unchanged (no undo step). Refused: another save came in since the version read, an empty list, a material twice in a list, a shop number not above zero, no user library folder |
| `cam_holder_save` | `body`, `name`, `deviation` (optional), `replace` (optional), `expected_revision`, `library` and `project` ([CNC library items](#cnc-library-items-and-their-places)) | `{id, name, path, gauge_length, diameter, replaced}`: the body saved as a holder of the user's own to `cam/holders/<id>.json` of the user's library (`format: mitcad-cam-holder`: the name, the gauge length, the outline and the body's mesh as `cam_holder_from_body` makes them; the mesh `{vertices, triangles}` packed as a point cloud's points are, base64 of little-endian f32 `x, y, h` and u32 corners), the id made from the name. A holder of that name (case and spaces aside) is replaced only with `replace`; refused in words otherwise. The design is unchanged; a tool whose holder names it (`cam_tool_put`, a machine from a library) brings a copy into the design (`cam.holders`), which it then uses before the library's |
| `cam_fixture_save` | `bodies` (as a setup's) and `occurrences` (placed components' paths: their visible bodies), at least one body in all, `name`, `replace` (optional), `expected_revision`, `library` and `project` ([CNC library items](#cnc-library-items-and-their-places)) | `{name, path, bodies, replaced}`: the solid and mesh bodies saved as a design of their own, `cam/fixtures/<name>.mitcad` in the user's CAM library, without their features; the design is unchanged. Bodies that are fixtures of a setup keep their place to its stock (origin: the middle of the stock's underside, the setup's axes); others keep their component's coordinates, or the design's when they are of several components. A fixture of that name is replaced only with `replace` |
| `cam_fixture_insert` | `name`, `setup` (optional), `library` and `project` ([CNC library items](#cnc-library-items-and-their-places)) | `{name, component, component_name, occurrence, bodies, setup, machined_by}`: the user's fixture of that name copied into the design as a component of its own (no link). With `setup` its origin is put on the middle of the underside of that setup's stock, its axes along the setup's, and its visible bodies join the setup's `fixtures`; without, at the design's origin. One undo step. `machined_by`: the other milling setups that name no bodies, which therefore machine it too. Refused in words: a lathe setup, a setup whose work zero cannot be found, a name the library does not have |
| `cam_template_save` | `name`, `description` (optional), `setup` (a whole setup) or `operations` (ids of one setup's operations), `replace` (optional: the id of the template it replaces) and `version` (optional: the version of it read), `library` and `project` ([CNC library items](#cnc-library-items-and-their-places)) | `{id, name, path, version, kind, operations, needs_picks, patterns_left_out}` (idea C1): the operations, or the setup with everything in it, written as a template of the user's library (`cam/templates/<id>.json`): no bodies, faces or sketches; picks kept only where they are a rule (the stock, Hole Selection, the picked holes' diameter, thread and depth for Same Diameter and Same Thread); each tool whole (holder, stick-out); `needs_picks` the operations whose other picks are left out, and after them the setup's toolpath patterns whose picked direction cannot be found (they go along the work X or Y); `patterns_left_out` the patterns whose picked axis cannot be found, which are not kept; a picked direction or axis that is found is kept in the numbers it comes to. A new template of a name the library has is refused; a replace whose version was saved since is refused. Not on a lathe. The design is unchanged |
| `cam_template_insert` | `template` (an id), `setup` (its operations' setup; none for a setup's template), `index` (optional, their place; last when left out), `tools` (`[{tool, choice: "make" \| {"use": n} \| "leave"}]`, for each template tool the machine has not got the same of), `library` and `project` ([CNC library items](#cnc-library-items-and-their-places)) | `{setup, operations, tools_added, machine_added, left_out, needs_picks}` (idea C1): the template's operations as new operations of the setup, or a setup's template as a new setup (its machine added with its tools when the design keeps none of its id; its patterns and manual code following the new operations). A tool the machine has the same of is used; any other needs its answer (refused without): `make` puts the template's tool on the machine as it is (its number, the next free one when taken), `use` cuts with the machine's tool `n`, `leave` leaves its operations out. Hole Selection's seeds are picked on this part's holes; other picks are the user's to make (`needs_picks`), as is the operation a rest machining follows when the template has not got it (else it follows its copy). One undo step, `Insert Template <name>` |
| `cam_template_delete` | `template` (an id), `library` and `project` ([CNC library items](#cnc-library-items-and-their-places)) | `{}`: the template's file taken out of the user's library (idea C1). The design is unchanged |
| `cam_my_post_put` | `id` (letters, digits, `_`, `-`), `post` (as `cam_my_post_template` gives it: `{format: "mitcad-cam-post", revision, version, name, base, milling \| turning}`) | `{controller: "my:<id>", version}`: kept in the design, replacing the post of that id; its version one up when it changed, the same when it did not; undo `Set CAM Post`. Refused in words: a post a newer MitCad saved ("This post was saved by a newer MitCad, which writes programs in ways this MitCad does not know: it refuses to post with it rather than write the program differently."), settings this MitCad does not know, a value in braces its part does not have, a character a controller does not read, a tape mark inside a line, more than 64 posts, and the refusals of a milling post's own keys ([CAM: posts of your own](#cam-posts-of-your-own)) |
| `cam_my_post_delete` | `id` | `{}`; undo `Delete CAM Post`. Refused while a machine or a setup writes with it |
| `cam_my_post_from_library` | `library` (`user`, `project`), `id`, `project` (the project's folder) | `{controller}`: the library's post copied into the design as it is |
| `cam_my_post_to_library` | `id`, `library`, `project` | `{path}`: the design's post written to `cam/posts/<id>.json` of the library; the design is unchanged |
| `cam_post_record` | `setup` (id or name), `record` (`cam_post`'s `record`: `{dialect, units, program, choices, mitcad}`, with `text`, the program written, and `date`, `2026-12-01`) | `{}`: the program the setup's next `cam_post` compares with, replacing the earlier one (a text over 2 MB is kept by its fingerprint only); undo `Record Posted Program`. It writes no file and is no input of the toolpaths: they stay up to date |

| Query | Fields | Result |
|---|---|---|
| `cam_post` | `setup`, `dialect` (another than the setup's), `units` (`millimetres`, `inches`), `operations` (ids of the setup's operations; all when left out: [CAM: Post Process of chosen operations](#cam-post-process-of-chosen-operations)), `after` (ids: the operations that run before them, when they are not the setup's earlier ones: [CAM: Split output by tool](#cam-split-output-by-tool)), `copies` (only these copies of the setup's toolpath patterns, numbered as Skipped Copies counts them; the others skipped for this post alone, the program named "<setup> - copy 3 only"; refused without a pattern, with none named or a number no pattern has), `check`, `write_anyway`, `resolution`, `max_nodes` ([CAM: the post gate](#cam-the-post-gate)) | `{text, extension, dialect, label, units}`: the setup's G-code, starting (after a tape mark) with four comment lines saying that MitCad CAM is highly experimental and the code is to be checked in a simulator and run with care before cutting, written even when comments are off; with a post of your own also `my_post: {name, version, base}`; `warnings` where a drill is larger than its holes (written anyway); `compare` and `record` ([CAM: a repeat post's changed lines](#cam-a-repeat-posts-changed-lines)); `selection` for some operations. Refused while an operation fails or the setup has no machine, or when MitCad does not write for the dialect (the setup's, else its machine's controller): "MitCad does not write G-code for that controller." ("lathe G-code" on a lathe); the refusals of a post of your own: [CAM: posts of your own](#cam-posts-of-your-own) |
| `cam_dialects` | | `dialects`: `[{id, label, extension}]`: the built-in milling dialects (`probes_work_zero: true` on one that probes the work zero when the setup asks: MillenniumOS), the turning dialects with `lathe: true`, then the design's posts of your own: `{id: "my:<id>", label (its name), extension, my_post: true, version}`, a turning post with `lathe: true`, one with `probe` lines with `probes_work_zero: true`, one that cannot be read with its `problem` in words |
| `cam_machines` | | `machines`: each with its `tools` and `used_by` (setup ids) |
| `cam_library` | `project` | `machines`: `[{library, id, name, controller, version, tools, path, in_design}]` of the user's library, the project's, then MitCad's example machines (`library` `examples`, `path` null, `in_design` the design's copy, if any); `posts`: `[{library, id, controller, name, version, lathe, path, in_design}]`; `folders`; `problems` |
| `cam_library_machine` | `library` (`user`, `project`, `examples`), `id`, `project` | `{library, id, version, path, machine: {id, machine, tools}}`: a library's machine whole (`path` null for an example) |
| `cam_tool_uses` | `machine` (the design's machine) | `{machine, uses: [{setup, setup_name, operation, name, tool, role (tool, rest_from), has_tool}], missing}`: the operations of the setups on it with the tool numbers they use; `missing` the numbers they use that no tool of the machine has (none for a machine the design does not keep) |
| `cam_tool_libraries` | `project` | `{libraries: [{library, id, name, version, path, tools: [{id, version, tool}]}], problems}`: the standard tool libraries of the user's folder and the project's |
| `cam_crib_changes` | `library`, `machine`, `project` | `{machine, version, tools: [{number, name, status (crib_only, up_to_date, library_changed, library_tool_gone), source, library_version, changes: [{field, now, then, own}]}]}` |
| `cam_default_tools` | `library`, `project`, `file` | `{tools: [{id, version, tool, changes, edited}]}`: what MitCad's default library `file` (`mitcad-turning-metric`, …) has that the copy in the library folder has not: tools added since it was copied, or deleted from it (`changes` null), and tools of a later version than the copy's (`changes` the fields that differ, `{field, now, then, own}`; `edited` whether the user changed the copy's tool: it is none that MitCad ever gave); none for any other library |
| `cam_crib_groups` | `library`, `project` | `{groups: [{tool, members: [{machine, machine_name, number, name, own}]}]}`: the library's cribs' tools not from a standard library (lathe tools left out) grouped by the same tool (kind and its values, diameter, shank, flute length, flutes and neck to a thousandth) of the same name (case and spaces aside), never two tools of one machine in a group; `tool` the library tool the group would make, `own` the fields a member would keep as its own |
| `cam_design_tool_changes` | `machine` (the design's), `project` | `{machine, crib: {library, id, version} or null, tools: [{number, name, status (same, crib_changed, not_in_crib), changes, used_by: [{operation, name, setup}]}]}` |
| `cam_cutting_calculate` | a tool's row: `tool` (as `cam_tool_put` takes it), `material`, `machine` (a design machine's id, or `{min_rpm, max_rpm, max_feed, max_feed_z, power_kw, rigidity}`); an operation's values: `setup`, `operation` (a new one when left out), `changes` (as `cam_operation_auto` takes them), `material` (the setup's `stock_material` when left out); a `material` is `{"material": "<id>"}`, an id, or a cutting group's word | `{spindle_rpm, feed, plunge_feed, stepdown, stepover, vc, chip_load, power_kw, notes, shop (true when a shop number was used), own_numbers (true when a number of the material's own was used, in `shop`'s place), material (its cutting group), material_id, material_name, cut}`, and for a tool `row: {material, spindle_rpm, feed, plunge_feed}` (its `material` the cutting group, or with `design_row: true` the id of a material with numbers of its own: a row of `design_cutting_data`; worked out with flood coolant for a full-width cut, so safe in every operation using the tool: the table's chip load, never raised for a light stepover), for an operation `changes` (`cutting`, and where it has them `stepover` and the whole `depths` with `step_down`, as `cam_operation_edit` takes them). The shop's numbers from the cutting data (`cam_cutting_data`'s `used`) replace the table's; an operation's own `coolant` slows steel and stainless (Mist 0.9, Air or Off 0.8, said in `notes`). Nothing is changed. Refused in words: a tool kind or operation it does not work out (slot, dovetail and lollipop mills, thread mills, counterbores, boring heads, probes, lathe tools and turning), no material, no machine |
| `cam_cutting_data` | `library` and `project` ([CNC library items](#cnc-library-items-and-their-places)) | The shop's cutting data, the user CAM library's `cam/cutting-data.json`: `{folder, path, version (0: no file yet), mill_materials, router_materials, shop: {<material>: {carbide_vc, carbide_fz10, hss_vc, hss_fz10, carbide_drill_vc, carbide_drill_f10, hss_drill_vc, hss_drill_f10, tap_vc}}, materials: [{material, label, design_material (the built-in material shown for the group), wood, defaults: {the same keys: MitCad's own numbers}}]}`. No file: 8 mill and 6 router materials, no shop numbers; no user library folder: the same with `folder` null. A damaged file is refused in words |
| `cam_tools_place` | `machine` (whole, as it is now), `tools` (as the machines keep them), `reserved` (numbers not to give) | `{machine, placed: [{from, to, name}], left_out: [{number, name, reason}]}`: the tools added as they would be: a tool keeps its number when it is free, within the machine's slots (a lathe's turret stations, else 1 to 999) and not `reserved`, else takes the next free one above it; a lathe tool is left out on a milling machine ("it is a lathe tool and this machine takes milling tools only"), a milling tool on a lathe without live tools; a live tool's `mount` is dropped on a milling machine. Nothing is kept |
| `cam_tools_read` | `path` (a tools file, a machine file, a tool library's JSON or `.tools` file; at most 64 MB) | `{kind (tools, machine, library), machine, tools, skipped: [{number, name, reason}], to_check: [{number, name, reason}]}` (`to_check`: tools read whose record does not say all of them, a thread mill's hand): a tools file's tools (`{"format": "mitcad-cam-tools", "version": 1, …, "tools"}`), a machine file's machine (as a library keeps it, under the `id` it names, else the file's name) with its tools, or a tool library's milling tools in millimetres numbered as the records number them (0: none): flat, face and slot mills as flat end mills, ball and lollipop mills, bull nose and radius mills (`RE`), chamfer and engraving mills (twice `TA`, the `tip-diameter`), drills, spot and center drills (`SIG`); the sizes `DC`, `SFDM`, `LCF`, `LB` (else `OAL`), `NOF`, the holder's description and the first preset's `n`, `v_f`, `v_f_plunge`, converted from inches. Skipped with the reason: holders, lathe tools, tapered mills with a corner radius, a record without a cutting diameter. Refused: "The file cannot be read.", "The file is neither a tools file, a machine file nor a tool library." |
| `cam_tools_export` | `machine` (whole), `numbers` (the tools in this order; all when left out), `format` (`csv`, `tsv`, `tools`, `machine`), `version` (a machine file's) | `{text}`: a CSV table (CR LF lines, fields with a comma, a quote or a line break quoted) or a tab-separated one, their headings with the units (`Diameter (mm)`, `Point Angle (deg)`, `Spindle Speed (rpm)`, `Feed (mm/min)`; a lathe's `Station`, `Kind`, `Holder Size (mm)` and its insert columns after), the values as the machine keeps them; a tools file; or the machine file with its `id` |
| `cam_my_post_template` | `dialect` (a built-in dialect's id, or `my:<id>`), `name` (the copy's name; `My <label>` when left out) | `{id, controller, lathe, post}`: a built-in dialect copied as it writes, with an id made of its name that the design does not use; `generic` the plain post *Generic G-code* that is no controller's own; a post of your own as the design keeps it, one of revision 1 with the lines it writes its cycles by (put again unchanged, it stays as it was). Every milling dialect is copied but `haas_pre_ngc` ("MitCad cannot yet copy the post for Haas pre-NGC into a post of your own: it writes more of its program than a post of your own holds."). Refused: an unknown dialect ("MitCad does not write G-code for that controller.") |
| `cam_my_post_read` | `path` (a post file, at most 4 MB), `lathe` (the kind of machine it is for; either when left out), `project` (the project's folder) | `{id, controller, lathe, post}` for `cam_my_post_put`: the file's post, with the file's name as its id, or the next free one (`-2`, …) where the design, the user's library or the project's has another post of that id. The design is unchanged. Refused in words: no post of your own, one a newer MitCad saved, one with settings this MitCad does not know, one of the other kind (`lathe`) |
| `cam_my_post_export` | `dialect` (`my:<id>`) | `{text, file}`: the design's post as a library's file has it, and a name for the file. Refused for a built-in dialect ("Only a post of your own is exported: save the controller's post as My Post first.") |
| `cam_post_split` | `setup`, `copies` (as `cam_post`) | `{setup, files: [{number, tool, operations, names, after}]}`: a program for each tool of a milling setup, in the order they run ([CAM: Split output by tool](#cam-split-output-by-tool)) |
| `cam_timeline` | `setup`; `operations` (ids; the whole setup when left out, as `cam_post` takes them) | `{setup, work_offset ("G54"…), machine_origin ([x, y, z] or null: machine = work + it), rapid_feed, total (s), tool_changes, operator_stops, operations: [{id, name, tool: {number, name}, spindle_rpm, start, link, duration, moves: [[start, duration, kind, feed, x, y, z]]}], events: [{kind: retract (z) / tool_change (tool, name, previous, change: manual/controller/program) / spin_up (rpm) / park, start, duration}], tools: [{number, name, duration, operations}]}`, with `earlier_left_out` for a selection of operations. Seconds to the µs; move kinds `rapid`, `line`, `plunge`, `arc`; work coordinates. An operation's `duration` (its moves after the first) is `cam_generate`'s, its `link` the first rapid from where the tool was (after a tool change: from above its first point at the safe height); no acceleration, tool changes 0 s (docs/cam.md "Simulation timeline"). A lathe setup (two axes; live tools and the sub-spindle refused in words): `turning: true`, `machine_origin` null, moves at `[x radius, 0, z]` with kinds `rapid`, `line`, `arc`, `thread` and two more columns `rpm`, `per_rev` (null for a rapid), feeds per revolution timed at the spindle's speed of the move, events `reposition` (`to`, the tool change position) before each tool change and at the end, the turret's change `controller`. Refused without a machine or while an operation fails |
| `cam_playback` | `setup`; `at` (`{done, fraction}`: the moves of the program cut and the share of the next; the end when left out); `session` (the one the caller has); `operations` (ids: some of the setup's, as `cam_post` takes them; a session of their own) and `start` (`earlier`, the default: from the stock the operations left out before the last one chosen leave, as Post takes them as cut; `raw`: from the raw stock), `after` (ids, as `cam_post`), the first answer's `selection` `{operations, start, earlier, earlier_cut}`; `resolution`, `max_nodes`, `tolerance` as `cam_simulate` takes them; `per_mm` (a milling setup: the units a millimetre `heights` and `runs` are given in, 1 to 1000000; 1000, micrometres, when left out; `initial` is always in micrometres) | A new session (`session` left out, not the model's, or the design changed): `{session, full: true, setup, work, grid, moves, operations: [{id, name, first, moves}], initial, heights, part, remaining, rapid_cuts (with `index`, the move's in the program), loose_pieces (as `cam_simulate`'s, with `index`, the last move of the operation that frees the piece; not among `problems`, they hold no post), removed, keyframes: {count, interval, bytes}, at, tip}`; within it `{session, full: false, runs, at, tip}`, `runs` the nodes changed since its last answer (`0, -n` for unchanged). The stock is what a straight run to the place cuts, bit for bit; the session is built once (keyframes every 32 moves within 256 MB), reports progress and stops on cancel (docs/cam.md "Simulation playback"). A lathe setup (two axes, as `cam_timeline`): `turning: true`, `section` (the nodes' Z), `initial` and `heights` as `{inner, outer}` radii runs, `runs` the same way, `left`, `left_at`, `gouges`, `rapid_cuts` (`{message, operation, at}`), `zones` and `turret` per operation as `cam_simulate` gives them; the end is `cam_simulate`'s turned stock to the bit. Its `problems` are what the post gate checks ([CAM: the post gate](#cam-the-post-gate)) |

### CAM: machines and the machine check

- **A machine** is kept in the design (the file's `cam.machines`) with its
  tool library. A setup names one of the design's machines; the setup's
  `dialect` (or else the machine's `controller`) picks the post that
  writes its program.
- **The milling machine check:** an assigned machine's spindle and feed
  limits are checked for computed programs. On a machine with a
  `max_feed_z` a move that goes up or down faster is a finding too, a
  ramp's or a helix's feed counted by its height over its length ("Contour 1:
  a move goes up or down faster than the machine's maximum Z feed."); in
  Simulate and Post Process it is a problem of the kind `feed`. The feeds are
  never changed for it. With the setup's optional
  `placement` (`[x, y, z]`, the machine position of work zero in mm), the
  check also covers the travel and the keep-out zones. `cam_generate` and
  `cam_toolpaths` report `spatial_checks_skipped` for milling setups: true
  when an assigned milling machine has no setup placement. The setup's
  `wcs` places the work frame in the design. An operation's own name leads
  the check's findings.
- **A failed operation:** the checks (in `cam_generate` the machine
  check, the run-alone check and the fixture check; in `cam_toolpaths` the
  machine check) run on the operations that computed, the failed one left
  out as a suppressed one is (a finding's `operation` is its index among
  the operations that computed; manual G-code after the failed one keeps
  its place), and the setup says `checks_partial: true`: `findings` cover
  that part of the program only, so no finding is no clean bill until
  every operation computes. A program that cannot be built for another
  reason (a pattern's refusal) gives `findings: []` with `checks_partial:
  true` too. A setup's own failure (its work frame, no machine) stays the
  setup's `error` without `checks_partial`; Post Process still refuses a
  program with a failed operation.
- **MitCad's example machines** (`library` `examples`, read-only):
  `haas-mini-mill-pre-ngc`, *Haas Mini Mill (pre-NGC)* on `haas_pre_ngc`,
  version 1, no tools (`resources/cam/machines/haas-mini-mill-pre-ngc.json`),
  `tormach-1100m`, *Tormach 1100M* on `linuxcnc`, and `twotrees-ttc6050`,
  *TwoTrees TTC6050* on `twotrees_ttc6050`, each version 1 without tools.
  `cam_library` lists them after the user's and the project's machines,
  `cam_library_machine` gives one whole, and `cam_machine_from_library`
  copies one into the design (`as_id` as for the libraries, its `origin`
  `{"library": "examples", "id", "version"}`); the copy is edited like any
  machine and saved into the user's or the project's library with
  `cam_machine_to_library`.

### CAM: machine and tool libraries

The machine library is a tool library per machine in the user's settings,
with a copy in the project: a folder of `cam/machines/<id>.json` files,
`{"format": "mitcad-cam-machine", "version", "machine", "tools"}`, the
user's (`MITCAD_CAM_LIBRARY_DIR`, or the one the application sets) and the
project's `cam-library` folder. A machine copied into the design names its
file as its `origin`; `cam_machine_to_library` writes the design's machine
back as the next version of its file.

The CNC Libraries window edits the user's machine library and the project's in
place (`cam_library_put`, `cam_library_delete`, `cam_library_tool_put`,
`cam_library_tool_delete`), and its tool table copies, moves, renumbers and
edits several tools at once, between machines of a design and of the
libraries (`cam_machines_put`, `cam_tools_place`, `cam_tool_uses`), and to
and from files (`cam_tools_read`, `cam_tools_export`). The standard tool
libraries (`cam_tool_libraries`, `cam_tool_library_put` and the rest) hold
tools by id; a machine's crib holds numbered entries, each naming its
library tool as its `source` and keeping some fields as its own
(`cam_crib_add`, `cam_crib_changes`, `cam_crib_update`,
`cam_crib_back_to_library`, `cam_default_tools`, `cam_crib_groups`,
`cam_tool_library_from_cribs`); a design's machine follows the crib it came
from (`cam_design_tool_changes`, `cam_design_tool_update`). The other
files of the user's CAM library: posts of your own (`cam/posts/<id>.json`),
holders (`cam/holders/<id>.json`), fixtures (`cam/fixtures/<name>.mitcad`)
and the shop's cutting data (`cam/cutting-data.json`, `cam_cutting_data`,
`cam_cutting_data_put`, read by `cam_cutting_calculate`). The project's
library has them too: [CNC library items](#cnc-library-items-and-their-places).

Code: `core/model-cam/src/cam/tool_files.rs` (`place_tools`, `read_tool_file`,
`tools_text`, `tools_table`), `core/model/src/cam/library.rs`
(`exported_machine_text`, `parse_machine_file`, `remove_machine`,
`EXAMPLES`, `example_machines`, `read_posts`, `write_post`),
`core/model-cam/src/document/cam/tools.rs`, `core/model-cam/src/document/cam.rs`
(`cam_library_json`, `copy_cam_example_machine`,
`cam_example_machine_json`), `core/model-api/src/cam.rs`. The window:
`app/cam/CamMachinesDialog.cpp` (`importMachine`: *MitCad example*),
`app/cam/CamToolTable.cpp` (app/COMMANDS.md, "The CNC group"). Tests:
`core.model` (the `tool_files_tests.rs` unit tests: numbers kept, the next
free one, never a reserved one; the cutter and the slot checked; records in
millimetres; the `.tools` zip; tools and machine files read back; the CSV's
values and units), `core.model.cam` (`tool_library_2839_tests.rs`: a
library edited in place while designs keep their copies; bulk changes as
one undo step, operations following a renumber, a renumber onto a
waited-for number refused unless taken; files read back and the CSV
with a row for each tool; `haas_pre_ngc_2901_tests.rs`: the example listed,
copied, edited) and `tools/ui-cam-tool-library-test.sh`,
`tools/ui-scripts/cam-machine-controllers.mitcad-ui` (the controller lists,
the example imported from Import from Library).

### CAM: Post Process of chosen operations

`cam_post` with `operations` (ids of the setup's operations) posts only
those, for a lathe finish run again after measuring, or one new operation
proved out in a program that is otherwise known good. Left out, or naming
every operation of the setup, it is the whole program.

- **Only those operations, in the setup's order** (the order asked does
  not matter). Each is computed as in the whole setup, after the setup's
  earlier operations (a finish after its roughing, a rest machining after
  what it follows), so each has the cutting moves it has in the whole
  program; the other operations are not suppressed or changed. The program
  runs only after the operations it leaves out have cut.
- **A program of its own**: the post's usual start and end, the
  experimental notice, each operation with its own tool change and spindle
  start, the tool list only of its tools.
- **Named for them**: the program's name (its comment, and a lathe's `O`
  line) is `<setup>: <operations> only`, with `(after N earlier
  operations)` when operations of the setup before the last of them run and
  are left out (not suppressed): `(SETUP 1: TURN FINISHING 1 ONLY [AFTER 2
  EARLIER OPERATIONS])`. With comments off no name is written, as for a
  whole setup.
- **A lathe finish without its roughing** is written as moves: a G70 runs
  only a G71 of the same program, so with the roughing left out the
  finish's profile is written as moves, on a control with cycles too. With
  its roughing posted with it, they are the G71 and G70.
- **Manual G-code** (a lathe setup's `lathe.manual_code`) after an
  operation left out is left out with it; after an operation posted it is
  written after it; at the program's start it is written there. A block
  after an operation the setup does not have is refused.
- **The result** has `selection`: `{operations, names, earlier, name}` (the
  ids and names in the setup's order, the earlier operations left out, the
  program's name), and no `compare` or `record`: the program recorded for
  the setup is the whole one, so a selection is neither compared with it
  nor recorded in its place.
- **Refused in words**: an empty list ("Choose the operations to post: none
  were chosen."), an operation that is not the setup's ("An operation to
  post is not one of the setup's: post the operations of each setup from
  that setup."), operations that are all suppressed ("The chosen operations
  are suppressed: unsuppress one to post it, or post the setup."), and some
  operations of a lathe setup that hands its part over to the sub-spindle,
  whose hand-over joins the main spindle's operations to the sub-spindle's
  ("A setup that hands the part over to the sub-spindle is posted whole:
  post the setup."). The refusals of a whole post (an operation that fails,
  no machine, a controller MitCad does not write for) and its read-back
  check apply too.

`cam_timeline` and `cam_playback` take the same `operations`. The app: an
operation's Browser row has Post Process… (the operations of its setup
selected with it, else it alone; app/COMMANDS.md "The CNC group").

Code: `core/model-cam/src/document/cam/post_selection.rs` (`PostSelection`),
`core/model-cam/src/document/cam.rs` (`cam_post_json`),
`core/model-cam/src/document/cam/turning.rs` (`turning_post_json`,
`turn_program`), `core/cam/src/turning/post.rs` (a finish whose roughing is
not in the program written as moves). Tests:
`core/model-tests/cam/src/post_selection_2806_tests.rs`,
`tools/ui-cam-post-operations-test.sh`.

### CAM: Split output by tool

`cam_post_split` plans a program of its own for each tool of a milling
setup, for a machine whose tool is changed and its Z zero set
between programs. It writes no G-code: each file is posted by `cam_post`
with the `operations` and the `after` it gives.

- **The answer**: `{setup, files: [{number, tool, operations, names,
  after}]}`, the files in the order they run. `operations` are the ids of
  the tool's operations in the setup's order, `names` their names, `after`
  the ids of the operations in the files before it. A suppressed operation
  is in no file and holds none back. With one tool the file has every
  operation of the setup, so `cam_post` gives the whole program.
- **The order**: that of each tool's first use, except that a file waits for
  another one whose operations it depends on. No operation runs before one
  it depends on by the rules of `cam_setup_sort_by_tool`: one that cuts
  where it cuts, the one a rest machining follows, and nothing past manual
  G-code or a rest machining of the previous operations.
- **`after`** (`cam_post`, `cam_playback`; with `operations` only): the
  operations that have run before the program, in place of the setup's
  earlier ones. The program's name counts them and the check starts from
  the stock they leave.
- **Refused in words**: a lathe setup, an operation that fails, and a setup
  for which no order works, with the operations named ("One program per
  tool has no order that works: Small (T3) has to run after Drill 1 (T2),
  as both cut in the same place; …").

```json
{"query": "cam_post_split", "setup": 1}
{"query": "cam_post", "setup": 1, "operations": [3, 4], "after": [2]}
```

The app: **Split output by tool** in Post Process… (app/COMMANDS-3.md "The
CNC group"). Code: `core/model-cam/src/document/cam/tool_split.rs`. Tests:
`core/model-tests/cam/src/tool_split_8006_tests.rs`,
`tools/ui-cam-post-split-test.sh`.

### CAM: the post gate

`cam_post` takes `check` (true: a milling program is checked first as
Simulate checks it, on the grid of `resolution` and `max_nodes` as
`cam_playback`'s; Post Process asks for it) and `write_anyway` (never the
default).

- Checked with problems: `{blocked: true, message, checks}`, no `text`
  ("Not written: Simulate finds a problem in this program. Fix it, or write
  it anyway."), `checks` as `cam_playback`'s `problems`.
- With `write_anyway` (checked whether or not `check` is given): written,
  with `checks` in the answer and the program listing them after the
  experimental notice (docs/cam.md "The post gate").
- **A rack changer's own moves** (`tool_changer` of `kind` `macro`): read
  back from the program as posted and checked against the setup's
  fixtures, the machine's keep-out zones and the stock, with the travel
  after each change. A contact is a problem of `kind` `tool_change` in
  `checks` and in `cam_playback`'s `problems`: `message`, `operation` (the
  one the change is for), `move` 0, `index` and `last` (its first move in
  the program), `at`, and `change` (`{step: unload | load, line}`, the line
  in the changer's list from 1, or `{step: travel}`). The checked `cam_post`
  answer and `cam_playback`'s first one then have `spatial_checks_skipped`:
  true when the setup has no `placement`, and nothing of the changer was
  checked. `tool_changes_not_checked` says why in words, for that and for a
  program with a line the check does not follow. It also says, beside the
  contacts found, before which operations some of the changer's moves were
  not checked and why, a line (`\n` between) for each reason: the program's
  first way to the rack, before it gives X and Y; the way there after manual
  G-code; a line of the changer's that homes, probes, changes the tool (T
  alone too, on RepRapFirmware, MillenniumOS and RichAuto DSP; not `T1 P0`
  on the first two, which runs no macro) or calls a subprogram. Without the field every one of the changer's moves was
  checked. None of these holds the program. With a manual or a controller's changer there are no such
  problems and neither field. `cam_generate` does not check tool changes.
- Neither: written unchecked. Lathe setups are not checked.

Tests: `core/model-tests/cam/src/post_gate_h8_tests.rs`,
`core/model-tests/cam/src/rack_changer_6620_tests.rs`.

### CAM: a repeat post's changed lines

Post Process keeps the program it last wrote to a file for each setup (the
file's `cam.posted`, through `cam_post_record`), and `cam_post` compares a
repeat post with it:

- `compare`: `{"state": "first"}` without a recorded program; else `state`
  (`same`: the same text; `post_changed`: the same program and choices,
  another text; `toolpaths_changed`; `choices_changed`), `posted` (its
  date), `mitcad`, `dialect`, `units`, `lines`, `toolpaths_changed`,
  `choices_changed`, and with `post_changed` the changed lines: `changed`
  (per run the longer side), `removed`, `added`, `changes: [{old_line,
  new_line, old, new}]` (lines 1-based; at most 2000 lines carried) and
  `complete`.
- `record` is what `cam_post_record` keeps once the text is written.

Tests: `core/model-tests/cam/src/my_post_2838_tests.rs` (the comparison's
states across a reopened design), `tools/ui-cam-post-compare-test.sh`.

### CAM: posts of your own

A post of your own ("My Post") is a copy of a built-in dialect as data,
written by its own code: later revisions of the built-in dialect never
change what it writes, and what it cannot write is refused in words, never
written differently. The design keeps the posts its machines use (the
file's `cam.posts`); a machine's `controller`, a setup's `dialect` and
`cam_post`'s `dialect` name one as `my:<id>`. What a post holds, its lines
and values in braces: [docs/cam.md](../../../../docs/cam.md), "Posts of
your own"; how the start of a milling post's settings combine: docs/cam.md
"The start of a milling post of your own".

- **Copies:** `cam_my_post_template` copies every milling dialect,
  MillenniumOS and Estlcam too, but `haas_pre_ngc`, and the turning
  dialects; `cam_my_post_put` keeps the post in the design,
  `cam_my_post_from_library` / `cam_my_post_to_library` move it between the
  design and a library.
- **Posting** with a post of your own writes the program as the post says
  (`label` its name, `extension` its own, `my_post: {name, version,
  base}`); on a lathe it is read back as its control reads it. Refused in
  words before anything is written, the machine's controller kept: a post
  the design does not keep ("The controller is a post of your own that this
  design does not keep: put the post into the design again (Save as My
  Post, or from the library) or choose another controller."), one a newer
  MitCad saved, one of the other kind ("The post of your own the machine
  writes with is a turning post: a milling machine needs a milling
  post.").

A milling post (`milling`) holds, besides its other lines (docs/cam.md),
these keys; each optional one is left out of the post when not used:

| Field | Meaning |
|---|---|
| `preload` | Lines selecting the next tool ahead of its change ([CAM: the next tool selected ahead](#cam-the-next-tool-selected-ahead)): `{tool}`, `{name}`, `{name_q}`, `{length}`, `{diameter}` of the next tool. A new copy of LinuxCNC has `["T{tool}"]` and writes as the dialect; the other copies have none. A post without them writes no such line and refuses a setup's `preload_next_tool` `true` ("This post has no command for selecting the next tool ahead of its change."). The post editor's *Next tool* row (`camMyPostPreload`) |
| `first_retract` | Lines of the move up before the first tool change: `["G53 G0 Z0"]` in a new copy of LinuxCNC (which writes no `G49`), Mach3 or Mach4, `["G53 G0 Z{change_z}"]` in one of Centroid CNC12: the machine's `tool_change_z` (none: 0), refused on a line that does not start with `G53`. Empty or missing (the other copies): the move up to the safe height in the work offset. The post editor's *First move up* row (`camMyPostFirstRetract`) |
| `first_retract_disabled` | `true`: no move at all before the first tool change, not even to the safe height. A post with it and `first_retract` lines is refused ("The post's first move up is disabled but has lines: clear its lines or turn Disabled off."). The post editor's *Disabled* beside *First move up* (`camMyPostFirstRetractDisabled`; the lines unavailable and not saved while it is ticked) |
| `length_offset` | The tool length offset's lines. The post editor's *Tool length offset* (`camMyPostLengthOffset`) |
| `offset_clearance` | A number, mm in the work offset: the height the tool length offset takes the tool to, filled into its lines as `{clearance}` in the program's units. After the first tool's length offset the program writes no move to the safe height: the first operation's first rapid goes across at that height, then down to its entry height. Later tool changes go up to the safe height. Refused: `{clearance}` in the length offset without the key ("A line of the post's tool length offset names a value in braces that this part does not have."), the key with no code line of the length offset naming `{clearance}` ("The post's length offset height is where its tool length offset takes the tool: name {clearance} in a code line of the tool length offset."), and `{clearance}` in any other part. The post editor's *Length offset height* (`camMyPostOffsetHeight`, mm; empty: none; anything but a number is refused in words before saving) |
| `tool_table` | Lines written once per tool of the program where a line of `header` is `{tool_table}`: `{tool}`, `{name}`, `{name_q}`, `{length}`, `{diameter}`, `{radius}` (MillenniumOS: `M4000 P{tool} R{radius} S"{name_q}"`) |
| `probe` | Probing the work zero, written where a line of `header` is `{probe}` when the setup's `probe_work_zero` asks for it: `{work_offset}` (`G55`), `{work_offset_number}` (`2`). Empty: the post has no command for it, and a setup that asks is refused ("This post has no command for probing the work zero."). With it, `cam_dialects` gives the post `probes_work_zero: true` and the setup panel shows *Probe the Work Zero First* |
| `one_work_zero` | `true`: the controller has one work zero; a setup with another work offset than G54 is refused ("This post has one work zero, set in its controller; choose G54 as the setup's work offset.") |
| `millimeters_only` | `true`: a program in inches is refused ("This post takes programs in millimeters only: choose Millimeters as the program's units."). The post editor's *Programs in millimeters only* (`camMyPostMillimetersOnly`) |
| `no_manual_change` | `true`: a program that needs another tool put in by hand after its start, or a tool a rack has no slot for, is refused ("This post cannot stop a program for a tool change by hand: post the operations of each tool as a program of their own."). The post editor's *No stop for a tool change by hand* (`camMyPostNoManualChange`) |
| `flat_arcs` | `true`: an arc that also moves Z is written as short lines within the arc tolerance. The post editor's *Helix turns as short lines* (`camMyPostFlatArcs`) |
| `no_tool_changer` | `true`: a machine whose `tool_changer` is not `manual` is refused. The post editor's *No tool changer* (`camMyPostNoToolChanger`) |
| `no_dwell` | `true`: no dwell for the spindle's spin-up, whatever `dwell` holds, and a program with an operation that waits is refused. The post editor's *No dwell* (`camMyPostNoDwell`) |
| `work_zero_end` | `true`: before `program_end` the tool goes across to X0 Y0 at the safe height, checked by `cam_post` ([CAM: TwoTrees TTC6050](#cam-twotrees-ttc6050)); a machine with a `park` is refused. The post editor's *End above the work zero* (`camMyPostWorkZeroEnd`) |
| `drilling` | `{drill, dwell, peck, chip_break, ream, bore}` (G81, G82, G83, G73, G85, G89), each a list of up to two lines: the cycle at a hole (`"G83 X{x} Y{y} Z{z} R{retract} Q{peck} F{feed}"`; `{dwell}` in `dwell` and `bore`) and what a modal cycle writes at each later hole (none: its X and Y). A missing list: that cycle is written as moves. A post without the key (revision 1): MitCad's words. Refused: no `{z}`, `{feed}`, `{peck}` or `{dwell}` where the cycle has it ("The post's drilling cycle does not name {z}: without it the hole would be cut wrong."), `G80`, `G98` or `G99` (MitCad writes them), a comment. The post editor's *Drill (G81)* … *Bore with dwell (G89)* (`camMyPostDrill`, `camMyPostDrillDwell`, `camMyPostDrillPeck`, `camMyPostDrillChipBreak`, `camMyPostReam`, `camMyPostBore`) |
| `tapping` | `{right, left, rigid_right, rigid_left, synchronised}`: the lines of a tapping by its hand, in a floating holder or with the operation's `rigid_tapping`, as `drilling`'s, with `{x}`, `{y}`, `{depth}` (the Z of the bottom), `{retract}`, `{pitch}`, `{dwell}`, `{feed}`, `{rpm}`; the word with `{dwell}` (`P{dwell}`) is left out without a dwell, and a line that joins `{dwell}` to another value or code is refused. Written in the post's `canned_cycles` style, with `none` a whole line per hole. `synchronised` `true`: rigid taps by `G33.1` (LinuxCNC), without rigid lines. A tap without lines is refused, and one that waits when its first line has no `{dwell}`. The post editor's *Tap (G84)*, *Left-hand tap (G74)*, *Rigid tap (G84)*, *Rigid left-hand tap (G74)*, *Rigid tapping by G33.1* (`camMyPostTapRight`, `camMyPostTapLeft`, `camMyPostRigidTapRight`, `camMyPostRigidTapLeft`, `camMyPostRigidTapG33`) |
| `operation_start`, `operation_end` | Lines before an operation's first move (after its tool change, spindle and coolant) and after its last: `{operation}` (its name), `{operation_q}`, `{rpm}`, `{tool}`, `{name}`, `{name_q}`, `{length}`, `{diameter}`. A line that moves the tool (X, Y, Z, `G28`, `G30`, `G53`) is refused. The post editor's *Operation start* and *Operation end* (`camMyPostOperationStart`, `camMyPostOperationEnd`) |
| `tapping_cycles` | `true`: a tapping `tapping` has no lines for is written as `G84`, left-hand `G74`, a rigid one with the pitch in `Q` on every hole's line. Read; a new copy has the lines, and the post editor writes them in its place (with `canned_cycles` other than `modal` the taps are then a whole line per hole, no longer one modal cycle: the same motion) |
| `dwell_limits` | `[shortest, longest]` in seconds: a program that waits shorter or longer is refused. The post editor's *Dwell limits* (`camMyPostDwellLimits`) |
| `offset_in_tool_numbers` | `true`: the tool length offset too is refused for a tool outside `tool_numbers`, after a change by a rack's lines as well. The post editor's *Length offset within the tool numbers* (`camMyPostOffsetInToolNumbers`) |
| `work_offset_per_copy` | `true` (a new copy of Centroid CNC12): a pattern with `work_offsets` is written with each copy in its own work offset, as the dialect writes it. Without it such a pattern is refused ("A post of your own writes a toolpath pattern with shifted coordinates only: turn off the work offset per copy."). The post editor's *Work offset per copy* (`camMyPostWorkOffsetPerCopy`) |
| `notices_mm`, `notices_inch` | Comment texts written before the header in a program in millimetres or in inches, even with comments off (Estlcam's units to set) |

Refused in words when the post is put: a tool table or probing without its
header line ("The post's tool table is written where a line of its header
is {tool_table}: add that line to the header."), `{tool_table}` or
`{probe}` inside a longer line, and a value in braces the part does not
have.

Example (metric, the controller's changer, `first_retract_disabled` and
`offset_clearance` 50.8, `length_offset` `["G43 H{tool} Z{clearance}"]`):

```
G54
(Contour 1)
T1 M06
G43 H1 Z50.8
S18000 M3
G4 P2.5
G0 X10 Y0
G0 Z5
```

The post editor: *Save as My Post* (a mill; also Edit Machine's Save as My
Post…).

Code: `core/cam/src/my_post/` (`MyPost`, `MillTemplate`, `TurnTemplate`,
`template_of`, `compare_lines`; `mill.rs`: `MillTemplate::preload`),
`core/cam/src/post/mod.rs` (`NumberFormat`, `PostProcessor::number_format`,
`line_numbering`, `PostProcessor::length_offset_height`,
`Output::assume_z`, `write`), `core/cam/src/turning/post.rs`
(`TurnDigits`, `TurningPost::digits`, `change_block`),
`core/model-cam/src/document/cam/my_post.rs` (`cam_my_post_dialects`),
`core/model/src/cam/library.rs` (`read_posts`, `write_post`),
`core/model-api/src/cam.rs` (`dialects`); the app:
`app/cam/MainWindowCam.cpp` (`editMyPost`, `saveAsMyPost`),
`app/cam/CamMachinesDialog.cpp` (Edit Machine's Save as My Post…). Tests:
`core/cam/src/my_post/tests.rs` (every copyable milling dialect against
its copy over the changers, units, options and coolants, with probing and
another work offset (`every_copy_writes_as_its_dialect`); a copy saved
before a simulated revision of grbl; a saved copy's edits in exact G-code;
the refusals; the changed lines;
`a_new_linuxcnc_copy_selects_the_next_tool_and_older_copies_keep_none`,
`the_millenniumos_and_estlcam_copies_write_their_own_parts`),
`core/cam/src/turning/my_post_tests.rs` (every lathe dialect against its
copy over the turning tests' programs, with and without G30; edits read
back),
`core/model-tests/cam/src/my_post_2838_tests.rs` (a mill through the api,
the refusals with the controller kept, a design reopened
with a newer post, the project's library),
the Linux UI tests
`tools/ui-cam-post-compare-test.sh` and `tools/ui-cam-post-editor-test.sh`.

### CAM: the next tool selected ahead

A milling setup's post settings (`cam_setup_add`, `cam_setup_edit`:
`post`) take `preload_next_tool` (a boolean; left out: the dialect's
default, and left out of the saved setup until given). With it on, a tool
change by the machine's controller (`tool_changer` `controller`) is
followed, after the tool length offset when one is written, by the next
different tool of the program in the posted order, its T word on a line of
its own, so that a carousel gets it ready while this tool cuts:

```
T1 M6
G43 H1
T2
```

- Programs of tools 1, 1 and 2: `T2` after the first change, none after
  the last change (no different tool follows), nothing at the repeated
  tool; programs 1, 2, 2, 1: `T2` after the first change, `T1` after the
  second.
- Never at a manual change (`manual`, or no machine) nor where the
  program's macro loads the tools (`macro`), even with the setting on.
- On by default for LinuxCNC (milling). The other milling dialects have no
  such command: `false` changes nothing, `true` is refused in words ("Mach3
  has no command for selecting the next tool ahead of its change."). The
  turning posts do not read it.
- A post of your own writes its `preload` lines ([CAM: posts of your
  own](#cam-posts-of-your-own)).

Code: `core/cam/src/post/mod.rs` (`PostSettings::preload_next_tool`,
`PostProcessor::preloads_next_tool`, `preload`, `write`),
`core/cam/src/post/linuxcnc.rs`, `core/cam/src/my_post/mill.rs`
(`MillTemplate::preload`), `app/cam/MainWindowCam.cpp` (`editMyPost`).
Tests: `core/cam/src/post/preload_tests.rs`, `core/cam/src/my_post/tests.rs`,
`core/cam/tests/sim/linuxcnc_mill_sim.rs` (LinuxCNC's interpreter, ctest
`core.cam_linuxcnc_sim`).

### CAM: Haas pre-NGC and the example machine

The milling dialect `haas_pre_ngc` (label *Haas pre-NGC*, `.nc` files)
writes for Haas mills on the classic control, the generation before Haas's
Next Generation Control. `cam_dialects` lists `{"id": "haas_pre_ngc",
"label": "Haas pre-NGC", "extension": "nc"}` with the other milling
dialects, so a milling machine's `controller` and a setup's `dialect` take
it, and `cam_post` writes it (docs/cam.md, *Post-processors*, Haas
pre-NGC):

- `%` and the program number `O1000` around the program, every length,
  feed and dwell with its decimal point, no feed mode code (G93, G94, G95)
  at the start or after drilling, `T M6` with `G43 H` and nothing moving Z
  before the first length offset, one M code a line, canned cycles with
  `G98` and `G80`.
- A rapid across in X and Y together is written as `G1` at the machine's
  fastest cutting feed (the smaller of `max_feed` and `rapid_feed`),
  because the control's rapids move each axis at its own rate and so not in
  a straight line; between two holes of a cycle across in X and Y the same
  `G1`, which ends the cycle, and the cycle again.
- Refused in words: mist coolant ("Haas pre-NGC has no command for mist
  coolant; use flood coolant.") and air blast ("Haas pre-NGC has no command
  for air blast.").
- It cannot be copied into a post of your own (`cam_my_post_template`).

MitCad's example machine on it is *Haas Mini Mill (pre-NGC)* ([CAM:
machines and the machine check](#cam-machines-and-the-machine-check)).

Code: `core/cam/src/post/haas.rs` (`HaasClassic`), `core/cam/src/post/mod.rs`
(`PostProcessor::straight_reposition_feed`,
`PostProcessor::retract_before_first_tool`, `Output::rapid`,
`cycle_lines`). Tests: `core/cam/src/post/haas_tests.rs` (the whole
program in millimetres, inches, a dwell of a fraction of a second,
feeds per minute at the start and after drilling, the program read back
with no rapid across in X and Y, line numbers, the refusals), the golden
files `core/cam/src/post/golden/haas_pre_ngc-inch.nc` and `-peck.nc`, the
reader round trip of every dialect (`gcode/tests.rs`),
`core/model-tests/cam/src/haas_pre_ngc_2901_tests.rs` (a setup on the
example posted with its controller, in inches, with another controller
chosen and back; mist refused).

### CAM: MASSO G3

The milling dialect `masso` (label *MASSO G3*, `.nc` files) writes for
mills and routers on the MASSO G3 and G3 Touch controllers, from MASSO's
published reference of its supported G codes and M codes (docs/cam.md,
*Post-processors*, MASSO G3). `cam_dialects` lists `{"id": "masso",
"label": "MASSO G3", "extension": "nc"}` after the other milling dialects,
so a milling machine's `controller` and a setup's `dialect` take it, and
`cam_post` writes it:

- The header `G90 G94 G17`, `G21` or `G20`, the work offset (`G54` to
  `G59`); `M30` at the end; comments in parentheses.
- `T M6` for a manual change and the controller's changer alike, and no
  length offset, even with `tool_length_offset` true: MASSO takes the
  tool's length at `M6`, and `G43` and `G49` are not its codes.
- `S M3`, `S M4`, `M5`, `M7` (mist), `M8` (flood), `M9`.
- Dwells in milliseconds: the spin-up `G4 P2000`, a drilling cycle's
  `G82 P500`. With `canned_cycles` the modal cycles `G98 G81`, `G82`,
  `G83`, `G73` and `G80`; without, the moves and `G4 P`.
- Refused in words: air blast ("MASSO G3 has no command for air blast.")
  and a tool numbered outside 1 to 100 ("MASSO G3 takes tools 1 to 100 in
  its spindle; give *tool name* a number from 1 to 100.").
- `cam_my_post_template` copies it (*Save as My Post…*): `tool_numbers`
  `[1, 100]`, no `length_offset` lines, modal cycles and the `dwell`
  `G4 P{milliseconds}`. A milling post's `dwell` may name
  `{milliseconds}` (the length in whole milliseconds) in place of
  `{seconds}`; then the post writes a drilling cycle's dwell word in
  milliseconds too. Posts of your own that name `{seconds}` write
  seconds, in `G82 P` too.

Code: `core/cam/src/post/masso.rs` (`Masso`), `core/cam/src/post/mod.rs`
(`dialects`, `Output::milliseconds`), `core/cam/src/my_post/mill.rs`
(`template_of`, the `{milliseconds}` value, `MillPost::cycle_dwell`).
Tests: `core/cam/src/post/masso_tests.rs` (the whole program for a manual
change in millimetres, the controller's changer with a spin-up and a park
in inches, `G81`, `G82` with `P500`, `G83`
and `G73`, the moves and `G4 P500` without cycles, tool numbers 0 and 101
refused), the golden files
`core/cam/src/post/golden/masso-inch.nc` and `-peck.nc`,
`every_copy_writes_as_its_dialect` (`core/cam/src/my_post/tests.rs`), the
reader round trip of every dialect (`gcode/tests.rs`) and
`tools/ui-scripts/cam-machine-controllers.mitcad-ui` (Edit Machine's
Controller list).

### CAM: RichAuto DSP

The milling dialect `richauto_dsp` (label *RichAuto DSP*, `.cnc` files)
writes for mills and routers with RichAuto's hand controllers (A1X, B1X
and B5X), from the manufacturer's manuals (docs/cam.md,
*Post-processors*, RichAuto DSP). `cam_dialects` lists `{"id":
"richauto_dsp", "label": "RichAuto DSP", "extension": "cnc"}` after the
other milling dialects, so a milling machine's `controller`, a setup's
`dialect` and `cam_post`'s `dialect` take it:

- A notice, also with `comments` off, that the controller must be set to
  read F, S, T and G54 with AbsCntr Off; the header `G90 G17`, `G21` and
  the work offset (`G54` to `G59`); `M30` at the end; comments in
  parentheses.
- A change by the controller's changer (`tool_changer` `controller`) is
  the T word alone; no length offset, even with `tool_length_offset`
  true. The first tool of a manual change is a comment.
- `M03 S`, `M04 S`, `M05`, `M08` (flood), `M09`; dwells in milliseconds
  (`G04 P2000`).
- Arcs in the XY plane with I and J from the start; a whole turn as two
  arcs, an arc that moves Z as short lines within `arc_tolerance`.
  Drilling as moves, also with `canned_cycles`.
- The machine's `park` is not written; a comment says so.
- Refused in words, with no text: `units` `inches` ("RichAuto DSP takes
  programs in millimeters only: choose Millimeters as the program's
  units."); a second tool changed by hand, or one a rack has no slot for
  ("RichAuto DSP cannot stop a program for a tool change by hand: post the
  operations of each tool as a program of their own."; `cam_post`'s
  `operations` posts them); mist coolant ("RichAuto DSP has no command for
  mist coolant; use flood coolant."); air blast ("RichAuto DSP has no
  command for air blast."); tool 0 ("RichAuto DSP numbers its tools from
  1; give *tool name* another number."); a pattern's work offset per copy;
  manual G-code.
- `cam_my_post_template` copies it (*Save as My Post…*), with
  `millimeters_only`, `no_manual_change` and `flat_arcs`
  ([CAM: posts of your own](#cam-posts-of-your-own)).

```json
{"query": "cam_post", "setup": 1, "dialect": "richauto_dsp", "operations": [2]}
```

Code: `core/cam/src/post/richauto.rs` (`RichAutoDsp`),
`core/cam/src/post/mod.rs` (`PostProcessor::takes_inches`,
`stops_for_operator` and `helical_arcs`), `core/cam/src/my_post/mill.rs`
(`template_of`). Tests: `core/cam/src/post/richauto_tests.rs`, the golden
files `core/cam/src/post/golden/richauto_dsp-mm.cnc` and `-peck.cnc`,
`every_copy_writes_as_its_dialect` and
`the_richauto_dsp_copy_keeps_what_its_controller_does_not_take`
(`core/cam/src/my_post/tests.rs`),
`core/model-tests/cam/src/richauto_6457_tests.rs` and
`tools/ui-cam-richauto-test.sh`.

### CAM: TwoTrees TTC6050

The milling dialect `twotrees_ttc6050` (label *TwoTrees TTC6050
GRBL_ESP32*, `.nc` files) writes for the TwoTrees TTC6050 router with its own
firmware (docs/cam.md, *Post-processors*). `cam_dialects` lists it after the
other milling dialects, and the example machine `twotrees-ttc6050` (`library`
`examples`) has it as its `controller`:

- The header `G17 G90`, `G21` or `G20`, `G54`; `M3 S`, `M5`, `M8` (flood),
  `M9`; the tool as a comment, no `T`, `M6`, `M0` or `G4`, whatever the
  machine's `spin_up_seconds`; no length offset, even with
  `tool_length_offset` true (a comment says so).
- The end: up to the safe height, `G0 X0 Y0`, `M30`.
- `cam_post` checks that way back, with and without `check`: into the stock
  or a fixture, or, with the setup's `placement`, out of the travel or into
  a keep-out zone, it is refused ("The return to X0 Y0: …"), also with
  `write_anyway`. Without `placement` the answer's `warnings` say that the
  travel was not checked, and toolpaths that with X0 Y0 are longer than the
  travel are refused.
- Refused in words, with no text: a second tool (`cam_post`'s `operations`
  posts a tool's operations), a `tool_changer` other than `manual`, an
  operation with a dwell, a `work_offset` other than 1, a machine with a
  `park`, a counter-clockwise spindle, mist coolant, air blast, a pattern's
  work offset per copy, manual G-code.
- `cam_my_post_template` copies it (*Save as My Post…*), with
  `one_work_zero`, `no_manual_change`, `no_tool_changer`, `no_dwell` and
  `work_zero_end` ([CAM: posts of your own](#cam-posts-of-your-own)).

```json
{"cmd": "cam_machine_from_library", "library": "examples", "id": "twotrees-ttc6050"}
```

Code: `core/cam/src/post/twotrees.rs`, `core/cam/src/post/limits.rs`,
`core/model-cam/src/document/cam/work_zero_end.rs`. Tests:
`core/cam/src/post/twotrees_tests.rs`,
`core/model-tests/cam/src/twotrees_8002_tests.rs`.

### CAM: Centroid CNC12

The milling dialect `centroid` (label *Centroid CNC12 (Acorn)*, `.nc` files)
writes for mills and routers on Centroid's CNC12 control (docs/cam.md,
*Post-processors*). `cam_dialects` lists it last of the milling dialects; a
milling machine's `controller`, a setup's `dialect` and `cam_post`'s
`dialect` take it:

- The header `G90 G94 G17 G40 G49 G80`, `G21` or `G20`, the work offset
  (`G54` to `G59`, also per copy of a pattern); no `G91.1`; comments after a
  semicolon; `M30` at the end.
- `G53 G0 Z` to the machine's `tool_change_z` (none: 0) before every tool
  change and at the end; `T M6` for a manual change and the controller's
  changer alike, then `G43 H` unless `tool_length_offset` is false; across
  first, then down.
- `S M3`, `S M4`, `M5`, `M7` (mist), `M8` (flood), `M9`; `G4 P` in seconds.
- With `canned_cycles` `G98 G81`, `G82 P`, `G83 Q`, `G73 Q` and `G80`;
  without, the moves and `G4 P`.
- Tapping always as `G84`, left-hand `G74`: `rigid_tapping` true with the
  pitch in `Q` on every hole's line, false without `Q` and with the dwell in
  `P`.
- Refused in words: air blast; a tool numbered outside 1 to 200
  ("Centroid CNC12 (Acorn) takes tools 1 to 200 (its tool library); give
  *tool name* a number from 1 to 200."); a dwell outside 0.01 to 327.67
  seconds ("*operation*: Centroid CNC12 (Acorn) waits 0.01 to 327.67 seconds
  at a time. Change the operation's Dwelling Period.", or "… Change the
  machine's Spin-Up Time."); a tap whose spindle turns the wrong way.
- `cam_my_post_template` copies it (*Save as My Post…*), with
  `first_retract` `["G53 G0 Z{change_z}"]`, `tool_numbers` `[1, 200]`,
  `offset_in_tool_numbers`, `work_offset_per_copy`, `dwell_limits` and
  `tapping` lines, the rigid ones
  with `Q{pitch}` at every hole
  ([CAM: posts of your own](#cam-posts-of-your-own)). As every post of your
  own, the copy refuses a program with manual G-code; the dialect writes it.

```json
{"query": "cam_post", "setup": 1, "dialect": "centroid", "units": "inches"}
```

Code: `core/cam/src/post/centroid.rs` (`Centroid`), `core/cam/src/post/mod.rs`
(`PostProcessor::rigid_tap_pitch`, `dwell_limits`),
`core/cam/src/post/limits.rs`, `core/cam/src/my_post/mill.rs`
(`template_of`). Tests: `core/cam/src/post/centroid_tests.rs`, the golden
files `core/cam/src/post/golden/centroid-inch.nc` and `-peck.nc`,
`every_copy_writes_as_its_dialect` (`core/cam/src/my_post/tests.rs`),
`core/model-tests/cam/src/centroid_acorn_tests.rs` and
`tools/ui-scripts/cam-machine-controllers.mitcad-ui` (the Controller list).

## CAM: turning on a lathe

A setup whose machine is a **lathe** turns its bodies about the spindle
axis. The commands and queries of milling carry it
([CAM: setups, operations and machines](#cam-setups-operations-and-machines),
[CAM: posts, machines and tool libraries](#cam-posts-machines-and-tool-libraries));
this section gives what a lathe adds to them. The design is
[docs/cam.md](../../../../docs/cam.md), "Turning". A lathe with a C axis
and live tools also mills and drills
([CAM: live tools on a lathe's C axis](#cam-live-tools-on-a-lathes-c-axis)),
with a Y axis and a B head on planes
([CAM: the Y axis and the B head on a lathe](#cam-the-y-axis-and-the-b-head-on-a-lathe)),
and with a sub-spindle on the part's back
([CAM: the sub-spindle](#cam-the-sub-spindle)).

| Query | Fields | Result |
|---|---|---|
| `cam_points_path` | `setup` (a lathe setup), `points` (a points profile's rows, as `lathe.profiles` keeps them) | `{work, toolpath: {moves}}`: the contour the rows make, as Points Profile draws it while its panel is open: a rapid to the first point, then lines and arcs along the rows with their corners, in work coordinates; `work` the setup's frame as `cam_setups` gives it (its `error` while the frame cannot be made; the rows are still checked). `{error}` in words with the row's refusal when the rows cannot be made ("The first point needs both X and Z.", [Points profile rows](#points-profile-rows)). The design is unchanged. Refused for a setup not on a lathe |

The tool, holder, table and fixture queries that Simulate and the tool
editor use, for lathes and mills alike, are in
[CAM: tool shapes, holders and fixtures](#cam-tool-shapes-holders-and-fixtures).

Refused in words, among others: "The setup's machine is a lathe: give it
turning operations.", "Turning operations need a lathe as the setup's
machine.", "The lathe Lathe takes lathe tools only.", "The stock has no
hole for the boring bar: drill it first or give the stock a bore.", "The
part has no groove there.", "Threading needs a threading tool."

Code: `core/cam/src/turning/` (`lathe`, `tool`, `profile`, `ops`, `post`,
`check`, `stock`), `core/model-cam/src/document/cam/turning.rs`. Tests:
`core/cam/src/turning/` (the exact Fanuc program of a pin; a shaft with a
groove, a thread and a bore through every operation, both posts, the
program and lathe checks and the simulation),
`core/model-tests/cam/src/turning_tests.rs`.

### Lathe machines

A lathe is a machine (`cam_machine_put`) with `"lathe":
{"turret_stations", "chuck_diameter", "chuck_length", "axes",
"change_g30", "mill_turn", "sub_spindle", "turret_body",
"station_bodies"}` and a turning dialect as its `controller`:
`fanuc_turning`, `linuxcnc_turning`, `linuxcnc_turning_t_station_offset`
or `linuxcnc_turning_t_offset_station` ([CAM: lathe posts](#cam-lathe-posts)).
`turret_stations` is 12 when left out; `chuck_diameter` and
`chuck_length` (how far the jaws reach out along Z from the face they
grip at) are checked as a zone where the setup's `placement` puts them.
`cam_dialects` lists the turning dialects with `"lathe": true`. A milling
dialect on a lathe is refused, as a turning dialect on a mill is, in words
that name the kind the dialect writes for ("The machine Router is a
milling machine; LinuxCNC (turning) writes for lathes.").

- `travel` and `zones` are in the lathe's axes: X the controlled point's
  distance from the spindle axis (a radius), Z along the spindle. Y is
  unused, except on a lathe with a Y axis, where the travel's Y minimum
  and maximum are the Y axis's and the zones are checked in Y too
  ([CAM: turret and zones in the lathe check](#cam-turret-and-zones-in-the-lathe-check)).
- `axes`: `c` and `live_tools` (live tools on a C axis), `y` (the turret
  moves in Y), `b` (a milling head that tilts about Y) and `sub_spindle`;
  `y` and `b` need `c` and `live_tools` ("A Y axis or a B head mills with
  live tools on a C axis.").
- `change_g30`: the tool change position by the controller's own G30
  ([A lathe's tool change position by G30](#a-lathes-tool-change-position-by-g30)).
- `mill_turn`: the live spindle's speeds and the builder's codes
  ([CAM: live tools on a lathe's C axis](#cam-live-tools-on-a-lathes-c-axis),
  [CAM: the Y axis and the B head on a lathe](#cam-the-y-axis-and-the-b-head-on-a-lathe),
  [CAM: the sub-spindle](#cam-the-sub-spindle)).
- `sub_spindle`: the sub-spindle's speeds, travel, chuck, housing,
  profile, park position and zones ([CAM: the sub-spindle](#cam-the-sub-spindle)).
- `turret_body` and `station_bodies`: the turret's body round the tool
  ([CAM: turret and zones in the lathe check](#cam-turret-and-zones-in-the-lathe-check)).

### Lathe tools

Lathe tools (`cam_tool_put`) go on a lathe only, milling tools on a mill
only (a lathe with live tools also takes milling tools as its live tools,
[CAM: live tools on a lathe's C axis](#cam-live-tools-on-a-lathes-c-axis)).
Their `shape`:

| Shape (`kind`) | Fields |
|---|---|
| `turning` | `nose_radius` |
| `boring` | `nose_radius` |
| `grooving` | `width`, `nose_radius`, `inside` |
| `parting` | `width` |
| `threading` | `angle` (60 when left out; more than 0 and less than 120: "Tool 3's thread angle must be between 0 and 120 degrees."), `inside`, `tip_radius` (a partial-profile insert's tip radius, zero or more: "Tool 3's tip radius must be zero or more."; a standard thread is cut deeper or shallower to suit it; left out: a full-profile insert, ground to the thread's own root) |

- `number`: the turret station, 1 to 99, written `T0101` with the same
  offset unless the tool has an `offset` of its own
  ([CAM: a lathe tool's own offset number](#cam-a-lathe-tools-own-offset-number)).
- `diameter`: the holder's size; a boring bar's diameter, which must fit
  the stock's bore.
- `flute_length`: the deepest the insert cuts (4 mm, a grooving insert's
  5 mm, a parting blade's 25 mm when left out).
- `length`: the overhang.
- A turning tool or boring bar may keep its insert and holder
  ([CAM: a turning tool's insert and holder](#cam-a-turning-tools-insert-and-holder)).

### Lathe setups

- **The work frame:** the work Z is the spindle axis, pointing away from
  the chuck: `wcs.z` an axis or a cylindrical face (the design's Z through
  the middle of the bodies when left out). `lathe.reverse_z` turns it the
  other way ([CAM: Reverse Z on a lathe setup](#cam-reverse-z-on-a-lathe-setup)).
- **The work zero** is on the axis, at the part's front (a stock point,
  or `part_front`), the stock's front (`stock_front`: the part's front and
  the stock in front of it), the part's back (`part_back`), or the Z of
  `wcs.origin`'s point (a point, or a flat face or plane across the axis:
  "The face picked as the work zero must be flat across the spindle axis."
  otherwise). That place has the Z of `lathe.origin_z` (0 when left out:
  the work zero there; Z grows away from the chuck, so 5 puts the work
  zero 5 mm behind it and -50 puts it 50 mm in front of it). The profile,
  the stock (a bar or a stock body), the spun target, the toolpaths, the
  program and the checks are all in these work coordinates.
- **The stock:** `stock` `around_bodies` is a bar: `side` on the radius,
  `top` in front of the face, `bottom` behind the back; or a stock `body`,
  which keeps its own size.
- **`lathe`** (cleared by null; `changes.lathe` of `cam_setup_edit`
  replaces the lathe values as a whole):
  - `stock_bore`: a diameter, a tube or a drilled hole;
  - `stock_diameter` and `stock_length` (with `around_bodies` only): a
    bar of that size, the diameter in place of `side`, the length from the
    stock's face, `top` in front of the part's face, towards the chuck in
    place of `bottom`; each the margin when left out. A bar thinner than
    the part, or shorter than the part and `top`, is refused in words;
  - `change_diameter`, `change_z`: the tool change position (50 mm clear
    of the stock when left out);
  - `origin_z`: the Z of the work zero's place (above);
  - `program_number` (O1000);
  - `chuck_gap`: how far the jaws are behind the stock's back, for the
    lathe check;
  - `spun_target` (true: the turned profile is the bodies spun about the
    axis, [The spun target](#the-spun-target));
  - `reverse_z` (true: [CAM: Reverse Z on a lathe setup](#cam-reverse-z-on-a-lathe-setup));
  - `profiles`: points profiles ([CAM: points profiles for turning](#cam-points-profiles-for-turning));
  - `manual_code`: blocks of G-code of the user's own
    ([CAM: manual G-code](#cam-manual-g-code));
  - `hand_over`: the hand-over to the sub-spindle
    ([Handing the part over to the sub-spindle](#handing-the-part-over-to-the-sub-spindle)).
- A setup without bodies turns its bar alone
  ([A lathe setup without bodies](#a-lathe-setup-without-bodies)).
- **`cam_setups`** gives a lathe setup `"turning": true` and its `work`
  with `turning` `{part, stock_back, change}`: the turned profile (outside
  and bore as chains `{x, z, bulge}`, x a radius) and the stock.

### Turning operations

Turning operations go on a lathe setup only; milling kinds are refused
there (but live tools' operations, [CAM: live tools on a lathe's C
axis](#cam-live-tools-on-a-lathes-c-axis)), turning kinds on a mill. Each
takes the usual `tool`, `heights` (`clearance` from the stock, 2 mm;
`retract`, 0.5 mm), `stock_to_leave` (radius), `spindle` (direction),
`coolant` (flood only on Fanuc) and `turning` `{surface_speed (m/min),
max_rpm (the machine's when left out), constant_rpm (use
`cutting.spindle_rpm`), feed_per_rev, depth_of_cut, peck,
stock_to_leave_z, limit_from, limit_to, limit_x, profile}`: the limits
along Z of `turn_rough` and `turn_finish` and `limit_x` (also on
`turn_face`) in [CAM: turning limits and the spun
target](#cam-turning-limits-and-the-spun-target), `profile` in
[Operations that follow a points profile](#operations-that-follow-a-points-profile).

| Kind (`kind`) | Fields | What it does |
|---|---|---|
| `{"type": "turn_face"}` | `depth_of_cut` (Z per pass), feed 0.2 mm/rev; `limit_x` | The front from the stock's face to the part's, from outside the stock to the centre (or into the stock's bore, or to `limit_x` and out along the face) |
| `{"type": "turn_rough", "side": "outside" \| "inside", "plunge"}` | `depth_of_cut` (2 mm or the insert's), `stock_to_leave` 0.2 (`stock_to_leave_z` half of it), feed 0.25; `plunge` `"none"` when left out | Passes along Z, backing off at 45 degrees, then once along the contour; grooves are bridged (left to grooving), a wall leaning back taken as a shoulder; the cycle G71. `plunge` (`"none"`, `"tool"`, `"free"`): into undercuts pocket by pocket, written as moves ([Turn Roughing into undercuts](#turn-roughing-into-undercuts)) |
| `{"type": "turn_finish", "side", "plunge"}` | feed 0.1; `plunge` `"none"` when left out | Once along the contour; G70 over the blocks of an earlier roughing of the same contour. `plunge` (`"none"`, `"tool"`, `"free"`): into undercuts ([Turn Finishing into undercuts](#turn-finishing-into-undercuts)), deeper than the insert cuts after a roughing that leaves less ([Turn Roughing into undercuts](#turn-roughing-into-undercuts)) |
| `{"type": "turn_drill", "cycle", "depth", "tip", "peck"}` | `depth` from the part's face; left out, for the part's own bore: through it, 2 mm past the part's back, or the tip at the bottom of a blind one; `tip` true: the tip gets to the depth, false (left out): the full diameter does, the point deeper; `peck` `"none"`, `"chip_break"` or `"full_retract"`, left out: `"full_retract"` for a twist drill deeper than 3 times its diameter, else `"none"`; `turning.peck` the depth of a peck (the drill's diameter) | A hole on the spindle's axis, the part turning at a constant speed (`G97`), the drill at X0 in a holder that stands still: a drill, a spot drill, a countersink or a reamer, on a lathe without live tools too. Written as plain moves. A note (`cam_generate`'s `notes`, `cam_post`'s `warnings`) says a spindle that turns counterclockwise and a drill that comes out behind the stock, inside the chuck. `turn_rough` and `turn_finish` inside after it start in its hole when the stock has no bore, and are refused when its full diameter is not deep enough |
| `{"type": "turn_drill", "cycle": "tapping", "depth"}` | `cycle` left out: `"tapping"` with a tap, else `"drilling"`; `depth` from the part's face to the tap's end, left out only for a bore through the part (2 mm past its back); the pitch and the hand are the tap's, `cutting.spindle_rpm` the speed (6 m/min at the tap's diameter); no feed, no pecks | A thread tapped in the hole on the spindle's axis, the part turning at a constant speed, the right way for the tap's hand. Written by the LinuxCNC turning dialects as one `G33.1 Z K`, refused in words by the others: a tap is never written as plain moves. Without a drilling, a boring or the stock's own bore before it, or after a hole too narrow or not deep enough, `cam_generate` has a finding (`"kind": "hole"`) and `cam_post` a `warnings` entry; it is generated and written all the same. Too narrow is narrower than the tap's `tap_drill`, else its diameter less the pitch (less half of it for a forming tap); a cutting tap without a `tap_drill` in a hole on the axis whose Hole feature has a taper pipe thread of its size goes by that thread's `tap_drill` of the `thread_sizes` query (17.473 for 1/2-14 NPT). One that ends inside the stock has a note in `cam_generate`: `G33.1` runs on past its end until the spindle has turned back |
| `{"type": "turn_groove", "side", "z_from", "z_to"}` | the groove's Z, or the groove's bottom face as the input; `peck`, feed 0.05 | Plunges as wide as the insert between the Z, down to the profile there |
| `{"type": "turn_part_off", "z"}` | `z` the part's back when left out; `peck`, feed 0.05 | The blade's side towards the face cuts at the back, down to the axis |
| `{"type": "turn_thread", "side", "pitch", "diameter", "diameter_end", "z_start", "z_end", "depth", "tip_radius"}`, `thread` | the diameter (major outside, minor inside) and the Z, or the threaded face as the input; `depth` 0.6134 of the pitch outside, 0.5413 inside, for a partial-profile insert corrected for its tip (`tip_radius`, the operation's Insert Tip Radius, else the tool's); `depth_of_cut` the first pass (a third of the depth) | Passes at a constant spindle speed, each the square root of its number deeper, then a finishing pass; the cycle G76. `diameter_end` (X2 at `z_end`; `diameter` is X1 at `z_start`): a tapered thread when X2 is not X1, every pass along the cone, written as moves (no G76). `thread` `{"standard", "designation"}`: a standard thread's form sets the depth left out, and a taper pipe thread's 1:16 an X2 left out ([Turn Threading from the thread table](holes-machine-elements.md#turn-threading-from-the-thread-table)) |

- **Spindle:** a constant surface speed (G96) under the limit `max_rpm`
  (G50), 200 m/min (150 in a bore, 100 grooving and threading, 80
  parting) when left out; threading, and any operation with
  `constant_rpm`, at a constant speed (G97): `cutting.spindle_rpm`, or the
  surface speed at the thread's diameter.

### Lathe toolpaths, programs and simulation

- **`cam_generate`, `cam_toolpaths`:** as for milling, with `"turning":
  true`. A toolpath's `toolpath.moves` lie in the section's plane in work
  coordinates (`[x, 0, z]`, x a radius, arcs as short lines, feeds per
  revolution) for the view; `turn_path` holds the moves as computed
  (`[x, z]`, arcs about `center` with `cw`, threading moves with their
  `lead`, a tapping's way in and way out with its `pitch`, and the `cycle` a post may write).
- **The lathe check** (`findings`, when the setup has its `placement`:
  its Z is the work zero's machine Z) finds the station not on the turret,
  a spindle speed or limit beyond the spindle, a feed (per revolution
  times the speed) beyond `max_feed`, the travel, the zones and the chuck.
  Live tools, the sub-spindle and the turret's body add their own findings
  (their sections).
- **`cam_post`:** the program in the lathe's dialect ([CAM: lathe
  posts](#cam-lathe-posts)), read back by the program check before it is
  given, with its `cycles` (`[["G71", line], ...]`). A program the check
  refuses is refused in words ("The written program does not read back as
  meant: ...").
- **`cam_simulate`:** `{"turning": true, work, stock {z, inner, outer},
  left, left_at, gouges, rapid_cuts}`: the stock's section cut by the
  program (radii per Z, `resolution` apart, 0.05 mm), the most material
  left over the part, where tools cut into it and rapids that cut. A
  turning tool's or boring bar's trailing edge rises at its back angle
  behind the nose, so a wall steeper than the tool can follow shows as a
  gouge; a tool without a back angle keeps the flat edge behind the nose.
  `live`, `solid`, `sub_spindle`, `sub_spindle_hits`, `turret_hits`,
  `zones` and `turret` are in the sections of live tools, the sub-spindle
  and the turret.

## CAM: turning limits and the spun target

Limits turn one stretch of a part: one feature, a diameter left for a
later tool or setup, a bearing seat or a thread kept off, facing stopped
short of a centre drill, a bore or a tailstock centre. The spun target
turns a mill-turn part to its spun shape before the live tools mill it.
Limits only decide where the tool cuts; the design is not changed.

In the application: Turn Roughing's and Turn Finishing's **Limits**
(**Limit Z+** for `limit_from`, **Limit Z-** for `limit_to`, **Limit X**),
Turn Facing's own **Limits** (**Limit X**; empty: "No limit"), and the
setup's **Spun Target** under **Lathe** (app/COMMANDS.md; the user guide's
lathe steps).

Code: `core/cam/src/turning/ops.rs` (`TurnLimits`, `TurnLimits::x`,
`window`, `clipped_window`, `x_limit_cuts`, `face_within`, `side_contour`,
`finish_contour`, `rough_within`, `finish_within`,
`too_deep_after_within`, `roughed_contour`),
`core/cam/src/turning/profile.rs` (`along_x`),
`core/cam/src/turning/spun.rs` (`spun`, `slices`, `upper`),
`core/model/src/cam/mod.rs` (`TurningInput::limit_from`, `limit_to`,
`limit_x`, `LatheSetup::spun_target`),
`core/model-cam/src/document/cam/turning.rs` (`turn_limits`, `turn_limit_x`,
`turn_spun`), `app/cam/MainWindowCamTurning.cpp`,
`app/cam/MainWindowCam.cpp`. Tests: `core/cam/src/turning/limits_tests.rs`
(a shaft of three diameters: limited to the middle one the nose never
crosses a limit and the diameter is cut; the entry ramp; a G71 kept with a
limit towards the chuck only; no limits change nothing; refusals),
`core/cam/src/turning/x_limit_834_tests.rs` (a stepped shaft outside, its
roughing a G71, a plunging roughing; small and big noses through an arc
crossing the limit; a stepped bore; facing to the limit and out along the
face, with a bored stock; zero, negative, not-a-number and empty limits,
no limit unchanged; a finish after a limited roughing into a neck),
`core/cam/src/turning/spun_tests.rs` (a turned shaft with a fillet kept
exactly; a boss off the section inside the target at any setup angle; a
key narrowing a bore), `core/model-tests/cam/src/spun_limits_2629_tests.rs`
(the block's corners kept by the target and the stock, the roughing
outside them, the live tool's hole the same; a limited finish through the
api and its refusal), `core/model-tests/cam/src/x_limit_834_tests.rs`
(through the api: roughing, finishing and facing on a block, the G71
posted, save and reopen, refusals; without a limit nothing written),
`core/model-tests/cam/src/turn_entry_2760_tests.rs`.

### Turning limits along Z

A `turn_rough` or `turn_finish` operation's `turning` takes `limit_from`
(towards the face) and `limit_to` (towards the chuck), lengths in the
work's Z. Each left out: from the face, or to where the part ends; with
neither the operation covers its whole side. Between them:

- **The stretch:** the side's profile is cut at the limits, the last point
  at `limit_from` and the first at `limit_to` (a shoulder at a limit
  belongs to the neighbour beyond it). The contour is made of that stretch
  (bridged, or at the plunge angle), so an undercut starting in front of
  the limit does not hide the stretch.
- **The stock beyond the limits is left as it is**, whatever an operation
  before did there: the tool's nose never goes past a limit below the
  stock's surface.
- **At `limit_to`** the contour stops as at a shoulder and goes straight
  out; it does not go on by the nose radius as it does at the part's end.
- **At `limit_from`** inside the part the tool goes down into the stock
  from clear of it, no steeper than its entry angle
  ([Going down into the stock at a limit](#going-down-into-the-stock-at-a-limit)).
- **Roughing:** with only `limit_to`, a roughing without a plunge stays a
  G71 (its profile ends at the limit and goes straight out); with
  `limit_from` inside the part it is written as moves, as a plunging
  roughing ([Turn Roughing into undercuts](#turn-roughing-into-undercuts)),
  leaving the larger stock to leave all round.
- **Finishing** stays a G70 over its blocks.
- **A plunging finish after roughings:** each roughing's limits count; a
  roughing leaves the stock as it is beyond its own limits.
- **Refused in words:** "The limit towards the face must be in front of
  the limit towards the chuck.", "The operation's limits leave none of the
  part's profile between them.", "The operation's limits must be
  numbers."

### A turning limit in X

`limit_x` (in an operation's `turning`, a diameter in the work's X; left
out: no limit) is taken by `turn_rough`, `turn_finish` and `turn_face`,
together with the limits along Z and the plunge modes.

- **Roughing and finishing** do not cut past it into the part: on the
  outside not below it, in a bore not above it. Where the part goes past
  it the contour runs **along** it, continuous, so the material there is
  left as a clean diameter; the diameters on the other side of it are cut.
  The side's profile within the Z limits is clipped to the limit (an arc
  or a slope crossing it is split where it crosses) before the contour is
  made from it, so the bridged contour, the plunge contour, the nose
  compensation and the G71 or G70 profile all keep to it. A roughing
  without a plunge stays a G71.
- **Facing** stops at it, short of the centre: each pass is fed to the
  limit, then out along the face it has just cut by the nose's width (at
  least the clearance), clear of the ridge the nose leaves at the limit,
  before it comes away from the face; no rapid comes inside that. A limit
  at or inside where facing ends anyway (0, the centre, or the stock's
  bore) changes nothing.
- **A finish into an undercut after roughings** checks what each roughing
  really leaves: a roughing with an X limit leaves the material past it.
- **0** on the outside is no limit (nothing is below it); in a bore a
  limit at or inside the stock's own bore leaves nothing to open.
- **Refused in words:** "The X limit must not be negative.", "The
  operation's limits must be numbers.", "Nothing to rough within the X
  limit: it leaves no stock to cut there.", "Nothing to finish within the
  X limit: it leaves no stock to cut there." (the side's profile within
  the limits, clipped to the X limit, nowhere inside the stock) and, for
  facing, "The X limit is at or outside the stock's diameter: facing has
  nothing to cut."

### Going down into the stock at a limit

At a `turn_rough`'s or `turn_finish`'s `limit_from` inside the part the
tool comes in along Z at a rapid above the stock and goes down into the
stock no steeper than its entry angle; what lies under that line is left.

- **The entry angle:** with `plunge` `"tool"` or `"free"` the plunge
  angle ([CAM: turning into undercuts](#cam-turning-into-undercuts));
  `"free"` goes straight down (the user makes sure the tool can), and
  `"tool"` without the insert and holder is refused ("Plunge by Tool
  geometry needs the insert and holder of tool …"). With `"none"` the
  tool's back angle less 2 degrees, from its insert and holder.
- **A turning tool or boring bar without its insert and holder** has no
  known room behind its nose: sent straight down, the edge behind the nose
  of a usual turning insert would cut the stock in front of the limit,
  which the limit leaves. Its entry angle is 0, and with `"none"` the
  operation is refused before any path or G-code: "The tool cannot go down
  into the stock at the limit towards the face: choose Plunge Free, or a
  tool whose insert leaves room behind its nose." The same words refuse
  any entry angle of 0.
- **No entry, no limit on the tool:** an operation without `limit_from`,
  with only `limit_to`, or with `limit_from` in front of the part's face
  never goes down into the stock at a limit and works with any tool.
- The roughing, the finish and the finish's check of what the roughings
  before it leave all take the angle from one place, so a refused roughing
  counts as one that leaves nothing known.

### The spun target

A lathe setup's `lathe` takes `spun_target` (true; left out of the file
when off). The turned profile is then the bodies spun about the spindle
axis: the outside at every Z as far from the axis as any body reaches
there at any spindle angle, the bore as near as any reaches into it
(within the bore's Z), so turning leaves every feature off the section's
plane (a boss, a flat, a lug) for the live tools. The stock `around_bodies`
is sized round the spun outside. The live tools' operations read the
bodies as they are; only the turning profile (`work.turning.part` in
`cam_setups`, the turning operations, the simulation's target) changes.

- **How:** the bodies' meshes (0.005 mm deviation, in work coordinates)
  are read triangle by triangle at their corners' Z, at the section's
  corners' Z (just above and below each) and every 0.25 mm between: the
  farthest each reaches from the axis there (the ends of its slice) and
  the nearest (the slice's point nearest the axis). Where any of them lies
  more than twice the deviation beyond the section, its readings, moved
  out by the deviation (in for the bore), join the section's lines; the
  outside is their upper envelope over Z, the bore their lower one,
  straight across where they jump.
- **Exact where nothing is off the plane:** a turned part with nothing
  beyond its section keeps the section's profile as it is, arcs and all.
  Where the mesh widens it, the section's arcs become short lines within a
  tenth of the deviation and the mesh's parts stand up to the deviation
  proud of the bodies.
- **On the sub-spindle** the part's back is spun the same way.

## CAM: turning into undercuts

A `turn_rough`'s or `turn_finish`'s `kind` takes `plunge`: how it goes
into undercuts, walls that fall towards the chuck (a neck, a recess in a
bore, a ball's back).

| `plunge` | Meaning |
|---|---|
| `"none"` | Don't plunge; the default, left out of the operation when it is the choice: every undercut bridged. A roughing stays a G71 |
| `"tool"` | Tool geometry: down walls as steep as the tool's back angle (from its insert and holder) less 2 degrees, so that the trailing edge clears the wall it has cut; where a wall is steeper the contour leaves it along a line at that angle until the line meets the part again, and what lies under the line is left. A tool without its insert and holder fails the operation in words: "Plunge by Tool geometry needs the insert and holder of tool 1: give them in Machines and Tools (Edit Tool), or choose Free or Don't plunge." |
| `"free"` | Down every wall, however steep (90 degrees); the user makes sure the tool and its holder reach |

In the application: Turn Roughing's and Turn Finishing's **Plunge**
(app/COMMANDS.md, the turning panels; the user guide's lathe steps).

Code: `core/cam/src/turning/plunge.rs` (`reach`, `depth_under`),
`core/cam/src/turning/ops.rs` (`FinishOp::plunge`, `side_contour`,
`too_deep`, `TooDeep`'s message and detail, `RoughOp::plunge`,
`rough_pockets`, `spans_below`, `Pockets`, `finish_contour`'s offset,
`FinishOp::roughed`, `too_deep_after`, `TooDeep::roughed` and its message
and detail), `core/cam/src/turning/stock.rs` (the trailing edge),
`core/cam/src/turning/tool.rs` (`TurningTool::back_angle`),
`core/model/src/cam/plunge.rs` (`Plunge`, `PLUNGE_CLEARANCE`,
`CamTool::back_angle`), `core/model/src/cam/mod.rs`
(`OperationKind::TurnRough::plunge`),
`core/model-cam/src/document/cam/turning.rs` (`too_deep_refusal`: the message,
the place and the detail, with its test
`a_too_deep_undercut_is_refused_in_words_with_its_place`; `turn_rough_op`,
`turn_compute_operation`'s `earlier`), `core/model-cam/src/document/cam.rs`
(`cam_fingerprint`), `app/cam/MainWindowCamTurning.cpp`. Tests:
`core/cam/src/turning/plunge.rs` (the contour at each angle, a ball, a
bore, the depth up to the bridge and along an arc),
`core/cam/src/turning/plunge_tests.rs` (a neck in each mode, the refusal
with the depth and the insert's limit, a recess turned
as one arc, the trailing edge and the material left in the simulation,
the post's moves and G70), `core/cam/src/turning/rough_plunge_tests.rs` (a
neck and pockets split by a collar, roughed and finished and simulated
without gouges or rapids
through stock, the floors at the stock to leave and only the nose's
fillets left; the pockets one after the other; what the roughings leave;
the G71 kept and the moves read back),
`core/model-cam/src/document/cam/turning_rough_tests.rs` (which roughings
count),
`core/model-tests/cam/src/rough_plunge_tests.rs` (the finish out of date
after an
edit, a suppression and a move).

### Turn Finishing into undercuts

The finish takes the undercut in one pass, so with `"tool"` and `"free"`
the depth it goes under the bridged contour (radius, measured along X at
every point of the contour, between the vertices of an arc too) must not
pass the insert's depth of cut (the tool's `flute_length`), unless the
roughings before it leave less there
([Turn Roughing into undercuts](#turn-roughing-into-undercuts)). With no
roughing that counts, the operation fails with the depths in words: "The
undercut is 2 mm deep (radius), 1 mm deeper than the insert's depth of cut
(1 mm): rough it first with a Turn Roughing that plunges, finish it with
Don't plunge, or with an insert that cuts that deep.", the deepest point
of the contour as its place (a point, painted on hover), and the detail
for agents with where it is: "The undercut at Z -12 is 2 mm deep (radius),
1 mm deeper than the insert's depth of cut (1 mm)." (work Z; in the raw
`error`'s placed tail). An undercut within the insert's depth of cut is
finished whether a roughing is before it or not.

A plunging finish is a G70 only where its contour is the roughing's (a
part without an undercut); otherwise `cam_post` writes it move by move.

### Turn Roughing into undercuts

With `"tool"` or `"free"` the roughing goes into the undercuts:

- **The contour** is the finish's contour at the plunge angle, offset all
  round by the larger of `stock_to_leave` (radial, X) and
  `stock_to_leave_z` (axial, Z): a true offset of the contour, so a wall,
  a floor and a wall falling towards the chuck each keep that much. (A
  shift by the two allowances, as G71 makes it, would leave less than
  either on a wall falling towards the chuck.) Without a plunge the two
  allowances stay as they are: X on the diameters, Z on the faces.
- **Levels** one `depth_of_cut` apart from the stock's surface (the
  outside's, or the bore's) down to the contour's deepest point. Each
  level cuts along Z wherever the contour is below it. A pass open to the
  face starts in front of it; a pass inside a pocket starts with a feed in
  X down to its level where the contour falls through it, on a wall no
  steeper than the plunge angle.
- **Pocket by pocket**, depth first: each pocket is taken to its bottom
  before the next. Between passes the tool travels only over stock already
  cut (the level above's after its retract) and backs off at 45 degrees by
  `retract`, never more than half the pass, so it stays clear of the
  pocket's far wall.
- **Then once along the contour**, and back to the start.
- **Written as moves:** a G71 cannot plunge. A roughing without a plunge
  stays a G71 where the post writes cycles, in the same program too;
  `cam_post` writes the plunging one's generated moves.

**A plunging finish after roughings** may take an undercut deeper than its
insert's depth of cut when the roughings before it leave no more than the
insert cuts. The roughings that count: `turn_rough` operations before the
finish in the setup, of the finish's side and on its spindle
(`sub_spindle` alike), following the same geometry (the same points
profile, or both the model), not suppressed, not refused for their place
(the main spindle's after the sub-spindle's), and whose toolpath can be
computed (its tool, its values and its passes valid); each within its own
limits. One roughing at angle `a` leaves, at a point of the finish's
contour, the depth from that point up to the roughing's own contour at `a`
(along X, as the finish's refusal measures the undercut; zero where the
roughing plunged at least as far), plus the larger of its two stocks to
leave, plus by how much its nose radius is bigger than the finishing
tool's (what it leaves in the inside corners). The least any of them
leaves counts, at the point where it is most. With one that leaves too
much, the finish fails in words: "After the roughing before it, 2.2 mm
(radius) is left in the undercut, 0.7 mm more than the insert's depth of
cut (1.5 mm): let the roughing plunge as far as the finish or leave less
stock, or finish it with Don't plunge.", the point as its place, and for
agents "After the roughing before it, the undercut at Z -12 has 2.2 mm
(radius) left, 0.7 mm more than the insert's depth of cut (1.5 mm)."

**Out of date:** a plunging finish's fingerprint holds those of the
roughings of its side before it on its spindle, in order: editing one (its
kind, tool, depth of cut, stocks to leave, heights), suppressing it, or
moving it or the finish across the other puts the finish out of date too;
the other operations stay as they were.

## CAM: points profiles for turning

A lathe setup keeps points profiles: tables of points, as lathe drawings
are dimensioned, that Turn Roughing and Turn Finishing follow in place of
the model's section. A setup without bodies turns its bar alone, so that a
job typed from a drawing needs no model.

The profiles are `lathe.profiles` of `cam_setup_add` and `cam_setup_edit`
(the whole list, as `lathe` is set):

```json
{"lathe": {"stock_diameter": 44, "stock_length": 30, "profiles": [
  {"id": 1, "name": "Step", "points": [
    {"x": 36, "z": 0},
    {"x": 36, "z": -6},
    {"x": 40, "angle": "90 deg", "corner": 1, "chamfer": true},
    {"z": -10, "angle": 180}]}]}}
```

- `id`: unique in the setup, the number operations name; `name`: shown in
  the Geometry choice. Both are kept as given through a save.
- `points`: the rows ([Points profile rows](#points-profile-rows)).
- `visible` (optional, default true; written only when false): the
  profile's eye in the Browser: it is drawn in the view while its setup is
  shown. It is display state, like a setup's `visible`: changing it puts
  no toolpath out of date.

  ```json
  {"id": 1, "name": "Pin", "points": [...], "visible": false}
  ```
- At most 64 profiles a setup, 500 rows a profile, a name each, their ids
  apart. Two profiles of one id are refused in words: "Two points profiles
  of a setup have one id."; a file that has them opens without its CAM,
  saying so (as for two operations of one id).

`cam_points_path` draws a profile's rows without keeping them
([CAM: turning on a lathe](#cam-turning-on-a-lathe)).

Code: `core/model/src/cam/mod.rs` (`PointsProfile::visible`,
`check_profiles_kept`), `core/model-cam/src/document/cam.rs`
(`cam_fingerprint`, `edit_cam_setup`). Tests: `core/cam`
(`turning::points`, `turning/solid_section_2816_tests.rs`), `core/model`
(`turning_rough_tests.rs`: the finish's roughings by geometry, a profile
behind the face), `core/model-tests/cam` (`points_profile_2766_tests.rs`;
`points_profile_2767_tests.rs`: a copy, a rename and another profile's
edit leave the toolpaths up to date; the followed profile's rows and a
parameter they use put the roughing out of date and leave the finish from
the model up to date; the eye written only when off, kept through a save,
shown for a design without it, the toolpaths up to date throughout;
`points_profile_2817_tests.rs`: an unused profile, shown or hidden,
deleted and undone with its eye and the toolpaths up to date; a profile
followed by a roughing and a finish refused naming both, the setup and
the references unchanged, then naming the finish alone, then deleted once
nothing follows it; a profile and a block of manual G-code taken out by
one edit, one undo step; `points_profile_6638_tests.rs`: an operation
pasted, duplicated or moved into another setup follows none, a setup
pasted whole keeps its profiles and what follows them;
`bar_only_2816_tests.rs`: a stepped pin faced, roughed, finished, posted
and simulated; the tube bored to a counterbore profile; the refusals),
the Linux UI test `ui-cam-points-profile-delete`.

### Points profile rows

- Each row is a point the contour runs through in order, with straight
  lines: `x` a diameter, `z` from the work zero (minus towards the
  chuck). A row may leave out `x` or `z` and give `angle`, the angle of
  the line from the row before (degrees from +Z, counterclockwise with X
  up: 180 along the axis towards the chuck, 90 straight out, 270 straight
  in): the missing coordinate is where that line meets the one given. The
  first row gives both. An angle given with both coordinates must be the
  line's own (within 0.01 degrees).
- `corner`: a radius at that row's point, tangent to both lines; with
  `chamfer` true a chamfer, that far back along both lines. The first and
  last rows have none.
- Every value is the design's: a number (millimetres, degrees) or an
  expression with units and parameters (`"d"`, `"-6 mm"`, `"90 deg"`),
  kept as typed; a parameter a profile uses is not deleted and follows its
  new name.
- **Rows that cannot be made** are refused in words with the row, where
  the profile is used (Generate, `cam_points_path`), prefixed "Points
  profile Step: " at Generate: "The first point needs both X and Z.",
  "Point 3 needs X and Z, or one of them and the angle of the line to
  it.", "Point 2: a line at 180 degrees never reaches the coordinate
  given.", "Point 2: a line at 180 degrees runs away from the coordinate
  given.", "Point 2: the angle given is not the angle of the line from the
  point before: leave X, Z or the angle empty.", "Point 2: the corner's
  radius (3) does not fit on its lines.", "Point 4: the first and last
  points have no corner to round or cut off.", "Point 2 is the same as the
  point before it.", "A points profile needs two points at least.". A
  missing coordinate is never guessed.

### Operations that follow a points profile

Turn Roughing and Turn Finishing take `turning.profile` (a profile's id;
the model's section when left out). The operation follows the profile on
its side (`outside` or `inside`) with the setup's stock and its own
limits, allowances and plunge, as it follows the model:

- A profile that **starts behind the part's face** has the stock's surface
  (the bar's radius outside, its bore inside) in front of its start, and
  its start is the operation's `limit_from`, or the user's `limit_from`
  when that is nearer the chuck ([Turning limits along
  Z](#turning-limits-along-z)): the stock in front is left, the tool comes
  in over it at the clearance and goes down no steeper than its entry
  angle, with that section's refusals.
- **In another setup** the operation follows no profile: the ids are each
  setup's own, and another profile may have the same one there.
  `cam_operation_move`, `cam_operations_paste` and
  `cam_operation_duplicate` into another setup leave `turning.profile`
  out, and the first two name the operation in `needs_picks`, to choose
  its geometry; until then it follows the model. Its other values stay. A
  setup pasted whole (`cam_setup_paste`) brings its profiles, and its
  operations keep following them.
- A finish into undercuts counts only the roughings before it of the same
  side and spindle that **follow the same geometry** (the same profile, or
  both the model), each within its own limits.
- An operation naming a profile its setup does not have is refused:
  "Turn Finishing 1 follows a points profile the setup does not have:
  choose another geometry for it first." Other turning kinds refuse a
  profile: "Turn Facing 1: only Turn Roughing and Turn Finishing follow a
  points profile." A file where the profile is gone opens; the operation
  fails at Generate: "The operation's points profile is no longer in the
  setup: choose another geometry."
- **Edited into another setup** (`cam_operation_edit` with `setup`), the
  operation follows the profile `changes` name in `turning.profile`, one of
  the setup it goes into, else the model: the ids are each setup's own, and
  the profile it followed stays behind. The tool, the profile and the other
  changes are checked once, in that setup, so they may be ones the setup it
  leaves does not have. One undo step. Tests:
  `core/model-tests/cam/src/points_profile_6641_tests.rs` and the Linux UI
  test `ui-cam-turning-setup-change`.
- **What a toolpath depends on:** an operation's fingerprint counts only
  the profile it follows, and of that profile only its rows, with their
  values as the parameters evaluate them; its name and its eye do not
  count. Editing the rows of the profile an operation follows puts that
  operation out of date (and a finish counting a roughing that follows
  it), and so does a change of a parameter its rows use. Adding a
  profile, copying one, renaming one, hiding one or editing another
  profile's rows leaves the generated toolpaths up to date; so does
  deleting an unused one. Operations without `profile` follow the model.

### Editing points profiles

The application edits a profile from the operations that follow it (the
Points Profile panel), copies it as the base of another contour, draws it
on the stock with its eye in the Browser, and deletes it from the Browser
(app/COMMANDS.md).

- **A copy** is a new entry of `lathe.profiles` with a new `id` and the
  rows as they are. Points Profile writes it with Save as a new profile.
  The original profile and the operations that follow it are unchanged.
- **Deleting** a profile is a `cam_setup_edit` whose `lathe` leaves it out
  of `profiles`. A profile in use stays: when operations of the setup
  follow it (`turning.profile`), the edit is refused before anything
  changes, naming the profile and every such operation: "Turn Roughing 1
  and Turn Finishing 1 follow the points profile Pin: change their
  Geometry first."; with one operation "Turn Finishing 1 follows the
  points profile Pin: change its Geometry first." Any edit that drops the
  profile is checked so, also one that clears `lathe`. Once no operation
  follows it (their Geometry changed, or the operations deleted first),
  the profile goes.
- **An unused profile** goes in one undo step. It is not part of any
  operation's fingerprint, so the generated toolpaths stay up to date.
  Undo brings it back as it was, `visible` included.
- **Profiles and manual G-code together:** `lathe` replaces the whole
  lathe values, so a client that takes profiles and blocks of
  `manual_code` out of one setup writes one edit with both changes; two
  edits made from the same state would put back what the other took out.

### A lathe setup without bodies

A setup with no bodies (none picked and none in the design) turns its bar
alone, everything given explicitly, and carries a whole job on an empty
design: `cam_setup_add` with `stock` `{"kind": "around_bodies", "top":
1}` and `lathe` `{"stock_diameter": 30, "stock_length": 60, "profiles":
[...]}`, then Turn Facing, and Turn Roughing and Turn Finishing with
`turning.profile`; `cam_generate`, `cam_post` and `cam_simulate` as for a
modeled part.

- **The frame:** the spindle axis (`wcs.z`, an axis; the design's Z when
  left out), the work zero on it (`wcs.origin` a point; else where the
  axis passes the design's origin, or the axis's own point).
- **The bar:** `stock` `around_bodies` with `lathe.stock_diameter` and
  `stock_length` (its face `top` in front of the work zero), or a stock
  `body`; `stock_bore` makes it a tube. The turned part is the bar from the
  work zero towards the chuck.
- **Facing** cuts the top margin down to Z 0 (the part's face at the work
  zero), across the centre on a bar; on a tube it stops inside the bore,
  the clearance short of it. The tube's part starts with its bore: its
  `inside` runs from the bore at the face to the bar's back, its `outside`
  from the bore outwards.
- **Roughings and finishes** need a points profile ("The setup has no
  bodies to turn: choose a points profile as the operation's geometry.").
- **Simulate** compares the turned section with the profile followed on
  each side: the profile of the last finish of each side on the main
  spindle, else of the last roughing. A bore profile that ends before the
  part's back is continued there by the tube's own bore, so the bore
  behind it is not read as cut into. The 3D stock (`solid`) has no part
  mesh to compare with: its cubes are compared with that same section
  revolved about the axis. `solid.left` is the material more than half a
  cube outside it, `solid.gouge` the cubes cut away more than half a cube
  inside it (a cube on the surface, a shoulder or the face counts as
  neither). Setups with bodies compare with their mesh.
- **Refusals** in `cam_setups`' `work.error` (and each operation's error
  at Generate) say what to change:
  - no bar size (or only one of the two): "The setup has no bodies to
    turn: give the bar's diameter and length to turn points profiles
    without a model.";
  - a bar no longer than its top margin: "The bar must be longer than the
    stock in front of its face: make Bar Length longer than Top Margin.";
  - the work zero at the part's back (`wcs.origin` `part_back`), which
    leaves no part: "With the work zero at the back of the part, a setup
    without bodies has no part to turn: put the work zero at the front of
    the part or of the stock.";
  - a stock body that does not reach past the work zero: "The stock body
    does not reach from the work zero towards the chuck: put the work zero
    at the front of the stock or on the stock body.";
  - the sub-spindle's hand-over: "The sub-spindle takes a part over only
    in a setup with bodies to turn."

## CAM: Reverse Z on a lathe setup

A part turned round in the chuck for its second operation is turned from
its other end. A lathe setup's `lathe` takes `reverse_z` (true): the work
Z points the other way along the spindle axis (`wcs.z`, or the design's Z
when left out), whatever direction the picked axis, face or edge has of
its own.

```json
{"cmd": "cam_setup_edit", "setup": 2, "changes": {
  "lathe": {"program_number": 2002, "reverse_z": true}}}
```

The direction is decided where the setup's frame is built
(`Document::turn_frame`), before anything is derived from it, so:

- the part's **front** is the end that was its back: the work zero's
  default place (`wcs.origin` a stock point) is there;
- a work zero picked on the part (`wcs.origin` a point) stays where it was
  picked, with Z the other way through it;
- the stock's `top` margin (or a bar's length, measured from its face) is
  in front of the new front, `bottom` behind the new back;
- the turned profile, the paths, the program, the lathe check and the
  simulation all read that frame (`cam_setups`, `cam_toolpaths` and
  `cam_simulate` give the same `work`).

`reverse_z` is written only when set; a setup without it is turned with Z
away from the chuck. It belongs to the setup's definition, so setting or
clearing it puts the setup's operations out of date. On a milling
machine's setup it changes nothing.

Tests: `core/model-tests/cam` (`reverse_z_2763_tests.rs`).

## CAM: a turning tool's insert and holder

A turning tool or boring bar (`cam_tool_put`'s `shape` `turning` or
`boring`) may keep its insert and holder. The tool takes `insert`:
`{insert, holder, tip_angle, approach_angle, hand}`, each optional:

- `insert`: an ISO insert code, `"CNMG 120408"` (shape, clearance,
  tolerance and type letters, then size, thickness and corner radius; a
  chip breaker after it is ignored). Shapes S, T, C, D, E, M, V and W
  are read; the others are refused ("Insert shape R is not supported yet
  (S, T, C, D, E, M, V and W are).").
- `holder`: an ISO holder code, `"PCLNR 2525 M12"` (`"PCLNR"` alone too),
  or a boring bar's, `"S25S-PCLNR 12"`: its insert shape, its style (the
  approach angle: L 95°, J 93°, V 72.5° and the rest) and its hand.
- `tip_angle`, `approach_angle` (degrees, values) and `hand` (`right`,
  `left`, `neutral`) typed over the codes' values, or alone without codes.

A typed value wins over the code's. Without a holder code the approach
angle is 95° (a neutral tool's 90° less half the tip angle), without an
insert code the tip angle is the holder's insert shape's (80° without
either), and the hand is right without a holder code. The nose radius is
the insert code's corner radius when `shape` gives none, and the shape's
when it does, whatever the code. An `insert` with nothing in it is none.

Refused, by `cam_tool_put` and `cam_tool_shape` alike: a holder that takes
another insert shape ("The holder PCLNR takes C inserts (rhombic 80), not
D (rhombic 55)."), a hand that is not the holder code's ("The holder PCLNR
2525 M12 is right hand, not left hand."), a boring bar's code on a turning
tool ("S25S-PCLNR 12 is a boring bar's code: a turning tool needs a
holder's code, like PCLNR 2525 M12."), a code that cannot be read (its
part named: "99 is not a corner radius code (00, 02, 04, 08, 12 and so
on)."), angles whose trailing edge turns into the work ("An insert of 80
degrees does not fit a holder of 107.5 degrees: …"), and an insert on
another kind of tool ("Only turning tools and boring bars take an insert
and a holder.").

The tool as kept has `insert`: `{insert, holder}` (the codes normalised,
left out when there are none), `tip_angle`, `approach_angle`, `hand`,
`edge_length` (mm, for the picture) and `typed`: what was given over the
codes, `{tip_angle, approach_angle, hand, nose_radius}`, left out when
nothing was. `typed` is what the tool editor fills its fields from, so
that a tool opened again and saved shows and keeps the same values, and
leaving a typed value out goes back to the code's. The field is written
in tools and design files only when there is an insert; tools without one
are read and written without it.

The back angle (180 − approach − tip, degrees) is the steepest wall
falling towards the chuck the tool can follow down without its trailing
edge cutting the wall behind it ([CAM: turning into
undercuts](#cam-turning-into-undercuts)): CNMG 120408 in a PCLNR 2525 M12
has a back angle of 5° and a nose radius of 0.8 mm; a VBMT 160404 in an
SVJBR 52°. `cam_tool_shape` gives the back angle, the codes as read and
the outline ([CAM: tool shapes, holders and
fixtures](#cam-tool-shapes-holders-and-fixtures)). The
Machines and Tools window's Add Tool… and Edit Tool… show the codes, the
typed angles and hand, the back angle and the picture for these two
kinds, asking `cam_tool_shape` as the fields change
(`app/cam/CamMachinesDialog.cpp`, `askTool`).

Code: `core/cam/src/turning/insert.rs` (`parse_insert`, `parse_holder`,
`InsertGeometry::read`, `back_angle`, `outline`, `TypedInsert`),
`core/model/src/cam/mod.rs` (`CamTool::insert`, `InsertInput`,
`CamToolInput::resolve_insert`), `core/model-api/src/cam.rs`
(`tool_shape`). Tests: the unit tests of `turning::insert` (the codes, the
back angles, typed values, the outline's sides) and
`core/model-tests/cam/src/insert_tests.rs` (the preview and the kept tool
for CNMG 120408 in PCLNR 2525 M12, the boring bar below the axis, the
refusals by both, left-hand and neutral tools, angles without codes, a
typed nose radius kept when the code changes, typed angles through Edit
Tool, the design file and the machine library, tools without an insert).

## CAM: a lathe tool's own offset number

A lathe tool in a design's machine tools may have an offset number of its
own, apart from its turret station: the controller's geometry and wear
offsets the tool is written with.

- **`cam_tool_put`** and the tools of **`cam_machine_put`** take `offset`
  (an integer, 1 to 99) on a lathe tool (`turning`, `boring`, `grooving`,
  `parting`, `threading`); left out, the tool takes its station's number.
  It is kept and saved with the tool (`"offset": 13` in the tool as
  `cam_machines` lists it, none when left out) and shown by
  `cam_tool_shape` as `cam_tool_put` would keep it.
- **`cam_post`** writes it with every tool change and in the program's
  list of tools, each dialect in its own words; station 3 with offset 13,
  and without an offset of its own:

  | Dialect | Tool change | Without `offset` |
  |---|---|---|
  | `fanuc_turning` | `T0313` | `T0303` |
  | `linuxcnc_turning` | `T3 M6 G43 H13` (`(T3 H13 …)` in the list of tools) | `T3 M6 G43` |
  | `linuxcnc_turning_t_station_offset` | `T0313` | `T0303` |
  | `linuxcnc_turning_t_offset_station` | `T1303` | `T0303` |

- **Refused in words** when the tool or the machine is put (nothing
  changed) and again before posting: an offset outside 1 to 99 ("Tool 3's
  offset number must be from 1 to 99.") or on a milling tool or drill
  ("Tool 5 is not a lathe tool: only lathe tools take an offset number.").
- **Machines and Tools** (Add Tool…, Edit Tool… on a lathe): Offset Number
  beside Turret Station, from 1 to 99, "Same as station" at its lowest
  step (no offset of its own); hidden for a live tool.

Code: `core/model/src/cam/mod.rs` (`CamTool::offset`,
`CamTool::check_offset`, `CamTool::turning_engine`,
`CamToolInput::offset`), `app/cam/CamMachinesDialog.cpp` (`askTool`,
`camToolOffset`). Tests: `core/model-tests/cam/src/turning_tests.rs`
(`a_lathe_tool_posts_its_own_offset_number`: the refusals, the tool kept,
Fanuc's and LinuxCNC's words, both remapped orders saved, opened again and
posted), `tools/ui-scripts/cam-lathe-machine.mitcad-ui` (the parting tool
given offset 13 in Add Tool…).

## CAM: live tools on a lathe's C axis

A lathe whose `axes` have `c` and `live_tools` mills and drills on the
part's face and diameter with driven tools on its turret, the spindle held
as a C axis; the turning commands and queries carry it. The design is
[docs/cam.md](../../../../docs/cam.md), "Live tools on the C axis".

- **The lathe** (`cam_machine_put`): `"lathe": {"axes": {"c": true,
  "live_tools": true}, "mill_turn": {...}}`. `mill_turn` (each field the
  default when left out, the whole left out of the file when all are)
  holds the live spindle's `live_min_rpm` (0) and `live_max_rpm` (6000)
  and the builder's codes, one block each: `c_axis_on` (`["M154", "G28
  H0."]`, a list), `c_axis_off` (`["M155"]`), `c_clamp` (`M14`),
  `c_unclamp` (`M15`), `live_cw` (`M133 P{rpm}`), `live_ccw` (`M134
  P{rpm}`), `live_stop` (`M135`); `{rpm}` (the live tool's speed) is the
  only name filled in, in the live spindle's blocks. The Y axis, the B
  head and the sub-spindle add codes of their own (their sections).
- **Live tools** (`cam_tool_put`): on such a lathe the milling shapes
  (`flat`, `ball`, `bull`, `drill`, `chamfer`, `engraver`) are its live
  tools, on stations 1 to 99 ("Tool 120 is a live tool: its number is its
  turret station, 1 to 99."), with their milling values and `mount`:
  `"axial"` (along the spindle: the face; the default), `"radial"` (across
  it: the diameter) or `"head"` (the B head, [CAM: the Y axis and the B
  head on a lathe](#cam-the-y-axis-and-the-b-head-on-a-lathe)). A lathe
  without them takes lathe tools, and drills, spot drills, countersinks,
  reamers and taps without a `mount` (on the spindle's axis); `mount` on a mill or on a lathe
  tool is refused.
- **Live operations:** in a setup on such a lathe, `facing`, `contour`,
  `pocket`, `adaptive` and `drill` cut with a live tool, with the milling
  operations' fields and `live`: `"face"` (the default), `"diameter"` or
  `"plane"` (the Y axis's).
  - On the **face** the operation is a mill's in the lathe setup's work
    coordinates (the zero on the spindle axis at the part's face, Z along
    the spindle away from the chuck), the stock a box round the bar; its
    inputs faces, sketch profiles, edges and points level with the face.
    A drilling's `bottom` is its deepest hole's when its points are holes'
    faces (else it must be given); a hole not along the spindle is
    refused.
  - On the **diameter**, `depths.top`, `depths.bottom`,
    `heights.clearance` and `heights.retract` are diameters (the lathe's
    X); `step_down` a depth. A `drill` takes points: holes pointing at the
    spindle axis (their faces) or points on the diameter; a `contour`,
    `pocket` or `adaptive` takes the faces round the spindle axis it mills
    (the floors of a wrapped slot or pocket, at one radius), unrolled on
    that cylinder from the widest gap round the axis, or a wrapped sketch
    ([CAM: the Y axis and the B head on a lathe](#cam-the-y-axis-and-the-b-head-on-a-lathe)).
  - The tool's holder must fit (an axial one on the face, a radial one on
    the diameter); a turning operation takes no `live` and no live tool.
- **`cam_generate`, `cam_toolpaths`:** a live operation's `toolpath` is in
  the setup's work coordinates (the diameter's moves wrapped round the
  axis, as short lines); `live` `{side, path}` is the path as computed:
  `side` `{"kind": "face"}`, `{"kind": "diameter", "radius"}` (the
  cylinder it is unrolled on) or `{"kind": "plane", "c", "b"}`, `path` a
  milling toolpath (feeds per minute) in its frame: on the face the work
  coordinates, on the diameter `[length round the cylinder, work Z,
  distance from the axis]`, on a plane the plane's frame. The lathe check
  (`findings`) also finds a lathe without the C axis and live tools, a
  live speed beyond the live spindle's and a feed beyond `max_feed`, with
  the travel, the zones and the chuck at each point's distance from the
  axis.
- **`cam_post`:** before the first live operation the main spindle stops
  (M5), the C axis is switched on (`c_axis_on`), feeds go per minute (G98)
  and the live tool starts (`live_cw`). A drilling (cuts only along the
  tool) is written with the C axis indexed (`G0 X C` on the face, `G0 Z C`
  on the diameter, C in degrees) and clamped for each hole, or as `G83`
  (face) and `G87` (diameter) with `R` the retract's distance from the
  clearance and `Q` the peck in micrometres, ended by `G80`, when
  `post.canned_cycles`. Any other path is written on the face in polar
  interpolation (`G17`, `G12.1` … `G13.1`, `G18`: X a diameter, C the
  length across, arcs with I and J), on the diameter in cylindrical
  interpolation (`G19`, `G7.1 C<radius>` … `G7.1 C0.`, `G18`: Z and C in
  degrees, arcs with R), their rapids as G1 at the machine's fastest feed
  (G0 is not taken there). Before the next turning operation and at the
  end: `live_stop`, `c_axis_off`, G99. The program check reads all of it
  back (`live_moves`: `{line, mode, motion, x, c, z, feed}`) and refuses a
  G0 or a tool change in interpolation, a cut at feeds per revolution
  while the main spindle stands (or per minute while it turns), and a
  program that ends in interpolation.
- **`cam_simulate`:** `live`: per side (the face; each cylinder of the
  diameter; each plane) `{side, operations (ids), grid, initial, heights,
  part (runs, as the milling simulation's), removed, rapid_cuts, remaining
  {tolerance, max, mean, volume, thickest, gouge, gouges}}`: the live
  operations cut out of the turned stock (as the turning before the first
  of them left it) seen from the face, or unrolled on the cylinder with
  heights the distance from the axis, compared with the setup's bodies
  seen the same way.

Refused in words: "The setup's machine is a lathe: give it turning
operations." (a lathe without live tools), "On a lathe, live tools face,
contour, pocket, clear adaptively and drill.", "Tool 7 sits in a radial
holder: it cuts the diameter, not the face.", "A live tool faces the
part's face: on the diameter, contour or pocket the faces round the
spindle axis.", "A hole of the drilling does not point at the spindle
axis: drill it on the face, or with a Y axis." and the like.

Code: `core/cam/src/turning/` (`live`, `lathe`, `post`, `check`),
`core/model-cam/src/document/cam/live.rs`. Tests:
`core/cam/src/turning/live_tests.rs` (the exact Fanuc program of a
flange's holes, slots and cross hole; the cycles; the program and lathe
checks; the simulation), `core/model-tests/cam/src/live_tests.rs`.

## CAM: the Y axis and the B head on a lathe

A lathe whose turret moves in Y (`axes.y`) mills on planes; one with a
milling head that tilts about Y (`axes.b`) also on tilted planes. Both
need the C axis and live tools ([CAM: live tools on a lathe's C
axis](#cam-live-tools-on-a-lathes-c-axis)). The design is
[docs/cam.md](../../../../docs/cam.md), "The Y axis, the B head and the
sub-spindle".

- **The lathe** (`cam_machine_put`): the travel's Y minimum and maximum
  are the Y axis's. `mill_turn` adds, each its default when left out:
  `b_clamp` (`M107`), `b_unclamp` (`M108`).
- **Tools:** a live tool's `mount` may be `"head"`: the B head, which
  cuts the face, the diameter, planes and tilted planes; refused in an
  operation on a lathe without `b`.
- **On a plane:** a live operation's `live` `"plane"` with `plane` `{"c",
  "b"}` (degrees, values or expressions; each from the inputs when left
  out: the first planar face's normal or hole's axis, turned away from the
  part's middle): the C axis's angle from the work X towards the work Y
  and the tool's tilt from the spindle axis (0 the face with the Y axis,
  90 a flat along the axis, others a tilted plane that needs the tool in
  the head). The operation is a mill's in the plane's frame (the work
  frame turned by B about the machine's Y, then by C about the spindle
  axis; at B 90 x points towards the chuck, y is the Y axis, z the
  distance from the axis), the stock the bar's box seen in it; its
  `depths` and `heights` are along that z. A drilling's holes must be
  square to the plane; its bottom is the deepest hole's when its points
  are holes' faces. The holder must fit: radial at B 90, axial at B 0, the
  head for a tilted plane. Refused without the Y axis: "A live tool cuts
  on a plane with the Y axis, which the lathe does not have."
- **Wrapped sketches:** on the `"diameter"` a `contour`, `pocket` or
  `adaptive` also takes `region` and `curves` inputs of a sketch on a
  plane along the spindle axis, wrapped onto the cylinder of the plane's
  distance from the axis (the bar's radius for a plane through it); its
  `depths.bottom` (a diameter) must be given. Not with faces in the same
  operation.
- **`cam_toolpaths`:** a plane's `live.side` is `{"kind": "plane", "c",
  "b"}`, its `path` in the plane's frame.
- **`cam_post`:** a plane: `G0 C` with `c_clamp`, then `G17` (B 0: X a
  diameter, Y, Z; arcs with I and J) or `G19` (B 90: Y, Z, X the depth as
  a diameter; arcs with J and K) with G0 to G3, `G18` after; a tilted
  plane: `b_unclamp`, `G68.2 X0. Y0. Z0. I90. J<b> K-90.`, `G53.1`,
  `b_clamp`, X, Y and Z in its frame, `G69`, `G18`; a tool in the head
  elsewhere first `G0 B` between the clamp codes. Drilling with
  `canned_cycles`: `G83 X Y Z R (Q) F` (`G87 Z Y X …` across). The program
  check reads them back (`live_moves` of `mode` `plane` with `y`, or
  `tilted`) and refuses a Y move while the main spindle turns, `G68.2`
  without its six words, `G53.1` without it, a tool change or the end in
  it, a cut from an unknown place, the sub-spindle's or the head's axis in
  a block with the tool's.
- **`cam_simulate`:** `live` has a group per plane (`side` as above, its
  map the turned stock seen along the tool), and `solid` the whole program
  cut out of the bar in 3D: `{step, cubes, initial, volume, milled, left,
  gouge (mm³), gouges [{at, model}], rapid_cuts [{message, operation (id),
  at, model}], mesh {vertices (x, y, z in the design), triangles (three
  vertex indices each)}}`.

Code: `core/cam/src/turning/` (`live`, `post`, `check`, `stock`, `solid`),
`core/model-cam/src/document/cam/live.rs` and `turning.rs`. Tests:
`core/cam/src/turning/axes_tests.rs` (the exact Fanuc programs of the
planes and of the hand-over, the checks, the stock),
`core/model-tests/cam/src/axes_tests.rs`.

## CAM: the sub-spindle

A lathe with `axes.sub_spindle` takes the part over from the main spindle
at the parting off and turns and mills its back. The design is
[docs/cam.md](../../../../docs/cam.md), "The Y axis, the B head and the
sub-spindle", "Live tools on the sub-spindle", "The sub-spindle's body,
its moving zones and a Z-only control" and "The sub-spindle drawn, the
turret's body and the sub-spindle's profile".

**The lathe** (`cam_machine_put`):

- `mill_turn` adds, each its default when left out: `sub_axis` (`A`; `B`
  without a B head, or `E`), `sync_on` (`M213`), `sync_off` (`M212`),
  `sub_chuck_close` (`M78`), `sub_chuck_open` (`M79`), `main_chuck_open`
  (`M69`), `sub_cw` (`M203`), `sub_ccw` (`M204`), `sub_stop` (`M205`); the
  sub-spindle's C axis: `sub_c_axis_on` (one to eight blocks, `["M254",
  "G28 H0."]`), `sub_c_axis_off` (`["M255"]`), `sub_c_clamp` (`M114`),
  `sub_c_unclamp` (`M115`); and `sub_mirror_z_only` (false: [A sub-spindle
  control mirroring Z](#a-sub-spindle-control-mirroring-z)).
- `sub_spindle` (left out at its defaults): `min_rpm`, `max_rpm` (0: the
  main spindle's range), `travel` `[lowest, highest]` (the machine Z of
  its jaws' face; none: not checked), `chuck_diameter`, and its body and
  zones ([The sub-spindle's body and its moving
  zones](#the-sub-spindles-body-and-its-moving-zones)).
- Refused in words: "The sub-spindle's travel must run from its lowest Z
  up to its highest.", "The sub-spindle's C axis needs one to eight blocks
  that switch it on.", "The sub-spindle's speeds must run from a minimum
  up to a maximum, or be left at zero." and the like.

Code: `core/cam/src/turning/` (`lathe`, `live`, `post`, `check`, `stock`,
`solid`), `core/model-cam/src/document/cam.rs`, `cam/live.rs` and
`cam/turning.rs`. Tests: `core/cam/src/turning/axes_tests.rs` (the exact
Fanuc program of the hand-over), `core/cam/src/turning/sub_live_tests.rs`
(the exact Fanuc program of a pin parted off into the sub-spindle, its
back faced, a hole drilled and a flat milled there, read back; G83; the
sub-spindle's own stop in the check; the codes' and the data's refusals;
the lathe check of the travel, the speeds, the chuck and the turret's
travel; the maps and the stock in 3D), `core/cam/src/turning/sub_body_tests.rs`
(the data kept and refused; where the sub-spindle is as each operation
cuts; the lathe check of its chuck, its housing and a moving zone where it
holds the part and of its chuck where it waits; the exact Fanuc program of
a Z-only control, read back; the mirrored operation),
`core/cam/src/turning/sub_turret_tests.rs` (the data kept and refused; the
profile's body; the outline and where it is drawn; the turret's body
against the chuck and a moving zone; a nose of the profile),
`core/model-tests/cam/src/axes_tests.rs`,
`core/model-tests/cam/src/sub_live_tests.rs` (the api),
`core/model-tests/cam/src/sub_body_tests.rs` (the api: the misplaced
operation at Generate, in `cam_setups` and when posted; a moving zone in
Generate's findings and the simulation; the back's hole's C turned round
for a Z-only control), `core/model-tests/cam/src/sub_turret_tests.rs` (the
api: kept and refused; `cam_simulate`'s `sub_spindle` moving through the
hand-over; the turret's finding at Generate and in the simulation),
`app/tests/cam_sub_order.cpp` and the UI test
`tools/ui-cam-mill-turn-sub-test.sh`.

### Handing the part over to the sub-spindle

- **The setup's `lathe.hand_over`** `{grip_z, withdraw, rpm, feed,
  work_offset}` (each its default when left out: 10 mm from the part's
  face (at most half the part), 50 mm, 500 rpm, 1000 mm/min, 2 for G55)
  hands the part over. A lathe without a sub-spindle refuses it ("The
  lathe has no sub-spindle to turn the part's back."), and so does a setup
  without bodies ([A lathe setup without
  bodies](#a-lathe-setup-without-bodies)).
- **A turning operation's `sub_spindle: true`** turns the part's back
  after it: the part turned round about the work X at its back, the stock
  from where the main spindle's last parting off cut it. In
  `cam_toolpaths` such an operation has `sub_spindle: true` and its
  `toolpath` on the part where it was. The sub-spindle's operations,
  turning and live, come after the main spindle's
  ([Main spindle after the
  sub-spindle](#main-spindle-after-the-sub-spindle)).
- **`cam_post`:** the turret at its change position (the setup's, also
  with `change_g30`), `G97 S<rpm> M3`, `sync_on`, `sub_chuck_open`, `G0
  A<grip + withdraw>`, `G98`, `G1 A<grip> F`, `G99`, `sub_chuck_close`,
  the parting off, then (`main_chuck_open` without one) `G0 A<grip +
  withdraw>`, `sync_off`, `M5`, `sub_stop`, `G55`; the sub-spindle's
  operations start their spindle with `sub_cw` (`G96 S… M203`) and stop it
  with `sub_stop`.
- **The lathe check** (`cam_generate`'s and `cam_toolpaths`' `findings`
  with the setup's `placement`): the hand-over's jaws' face where it grips
  and where it pulls the part back to within the sub-spindle's `travel`
  ("The hand-over before Parting Off 1: the sub-spindle goes beyond its
  travel.") and the synchronized speed within both spindles' ("… the
  synchronized speed is outside what the spindles can do."); the
  sub-spindle's turning at its speeds ("Turn Facing 2: the spindle limit
  is above what the sub-spindle can do."), and the main spindle's part-off
  the hand-over grips before at both spindles' speeds.

### Live tools on the sub-spindle

- **Operations** (`cam_operation_add`, `cam_operation_edit`): a live
  operation (`facing`, `contour`, `pocket`, `adaptive`, `drill`; `live`
  `face`, `diameter` or `plane`) takes `sub_spindle: true` after the
  setup's hand-over, as a turning operation does. It is computed the same
  way in the sub-spindle's work coordinates (the setup's turned round
  about its work X at the part's back: X as on the main spindle, Y and Z
  turned round, the zero on the axis at the part's back); its inputs are
  read there, its C is the angle there from its X towards its Y. A milling
  operation that is not a live one is refused there: "On the sub-spindle
  an operation turns the part's back or cuts it with a live tool."
- **`cam_toolpaths`:** such an operation has `sub_spindle: true` and its
  `toolpath` on the part where it was (as the sub-spindle's turning);
  `live` keeps its side and path in the sub-spindle's coordinates.
- **`cam_post`:** before its first live operation the sub-spindle stops
  (`sub_stop`), its C axis goes on (`sub_c_axis_on`), feeds go per minute
  (`G98`) and the live tool starts; every side is written as on the main
  spindle (indexed and clamped with `sub_c_clamp` and `sub_c_unclamp`,
  `G83`/`G87`, polar and cylindrical interpolation, planes with `G17`,
  `G19`, `G68.2`), in the sub-spindle's work offset; before the next
  turning operation and at the end `live_stop`, `sub_c_axis_off`, `G99`.
  The program check reads it back with the lathe's own codes: their
  `sub_stop` stops the spindle that holds the part, as `M5` does.
- **The lathe check:** its operations' tools, turning and live, at their
  machine places where the sub-spindle holds the part (pulled back by the
  hand-over's `withdraw`) within the turret's travel, clear of the zones,
  of the main chuck and of the sub-spindle's ("Drill 1: the tool runs into
  the sub-spindle's chuck.": behind its jaws' face within its diameter);
  their places in `at` where the view draws them. A lathe without a
  sub-spindle: "Drill 1: the lathe has no sub-spindle to hold the part's
  back."
- **`cam_simulate`:** `live` has groups of their own for the
  sub-spindle's live operations (`sub_spindle: true`): their maps of the
  stock as the sub-spindle holds it (the remnant the part-off leaves on
  the main spindle gone, in its coordinates), their places' `model` in the
  design where the part was; `solid` cuts them where their sub-spindle
  coordinates are, the remnant gone at the hand-over.

### The sub-spindle's body and its moving zones

- **The lathe** (`cam_machine_put`): `sub_spindle` takes, each left out at
  its default: `chuck_length` (how far its chuck reaches back from its
  jaws' face; 0: without end), `housing_diameter` and `housing_length`
  (its housing, a cylinder from the chuck's back; a diameter of 0: none, a
  length of 0: without end), `profile` (left out when empty: `[[z,
  diameter], …]`, z from its jaws' face (negative: a nose in front of it),
  in order along z, two points at one z a step: a revolved body of its own
  beside the chuck and the housing, from its first z to its last), `park`
  (the machine Z of its jaws' face while the main spindle cuts alone;
  none: the highest end of its `travel`, and with neither those
  operations are not checked against it) and `zones` (`[{name, bounds:
  {min, max}}]`, as the machine's: boxes moving with it, X the machine's,
  Z measured from its jaws' face, positive away from the main spindle;
  their Y is checked on a lathe with a Y axis only). Refused in words:
  "The sub-spindle's chuck length and its housing's size must be zero or
  more.", "Where the sub-spindle waits must be a machine Z of its jaws'
  face.", "A zone that moves with the sub-spindle needs a name and bounds
  from a minimum up to a maximum.", "The sub-spindle's profile needs two
  or more points in order along Z, each with a diameter of zero or more."
- **The lathe check** (`cam_generate`'s and `cam_toolpaths'` `findings`
  with the setup's `placement`): every operation's tool clear of the
  sub-spindle's chuck, housing and profile and of its zones where the
  sub-spindle is as it cuts: where the hand-over left it for its own
  operations, gripping for the parting off it holds the part through,
  waiting for the main spindle's. "Drill 1: the tool runs into the
  sub-spindle's chuck.", "Drill 1: the tool runs into the sub-spindle's
  housing.", "Drill 1: the tool runs into the sub-spindle's body.", "Turn
  Facing 2: the tool runs into Sub guard, which moves with the
  sub-spindle."; with a turret's body also the turret against them
  ([CAM: turret and zones in the lathe
  check](#cam-turret-and-zones-in-the-lathe-check)). Their
  places in `at` where the view draws the moves. The findings come by
  operation, the hand-over's before its operation's own.
- **`cam_simulate`:**
  - `sub_spindle_hits`: the same findings (`message`, `operation`, `at`),
    the turret's against the sub-spindle among them; without the setup's
    `placement` those of the main spindle's operations are left out
    (where the sub-spindle waits is a machine Z).
  - `sub_spindle` (null on a lathe without a sub-spindle or without a body
    to draw): `outline`, its parts as the view draws them, each a list of
    `[behind, radius]` points along the spindle axis behind its jaws' face
    (the chuck, the housing, the profile; a part without end as long as
    its diameter, at least 20 mm), and `operations`, per program operation
    `{id, face}`: the work Z of its jaws' face on the part where the view
    draws the operation (for the sub-spindle's operations where the part
    was before the hand-over pulled it back, at the grip; for the parting
    off at the grip; for the main spindle's where it waits), `face` null
    where that is not known (without the setup's `placement`).

### A sub-spindle control mirroring Z

With `mill_turn.sub_mirror_z_only`, `cam_post` writes the live tools on
the sub-spindle in the control's senses: their Y and C turned round (the C
axis indexed or clamped at the angle turned round, polar and cylindrical
interpolation's C, the planes' Y and C, the drilling cycles' places),
their arcs across Y the other way (G2 for G3); the turning, X and Z and
the hand-over as they are.

### Main spindle after the sub-spindle

An operation on the main spindle after the sub-spindle's operations (its
first not suppressed one) is refused at Generate: `cam_generate` gives it
`state` `failed` with the `error` "It is on the main spindle after the
sub-spindle's operations: move it before them." and computes the others;
`cam_setups` and `cam_operations` give it a `problem` with the same words;
`cam_post` and `cam_simulate` refuse the setup with it ("Turn Facing 3:
It is on the main spindle after …"). Such a roughing does not count for a
plunging finish ([Turn Roughing into
undercuts](#turn-roughing-into-undercuts)).

## CAM: turret and zones in the lathe check

The lathe check (`findings` of `cam_generate` and `cam_toolpaths`, with
the setup's `placement`) checks the tool's points, and with a turret's
body the turret round them, against the machine. The design is
[docs/cam.md](../../../../docs/cam.md), "The zones and the turret drawn,
the turret against the main chuck and the fixed zones".

- **The lathe** (`cam_machine_put`): `turret_body` (left out when none):
  the turret's body round the tool, `{x: [lowest, highest], z: [lowest,
  highest]}` from the tool's controlled point, X along the machine's X (a
  radius, positive away from the spindle axis), Z along its Z (positive
  away from the main spindle). `station_bodies` (left out when empty):
  `[{station, x: [lowest, highest], z: [lowest, highest]}, …]`, the
  turret's body round the tools at one station, in place of `turret_body`
  for them. Refused in words: "The turret's body needs X and Z from the
  tool, each from a lowest up to a highest.", "A station's turret body
  needs a station on the turret, each station once."
- **The turret's findings:** with a turret's body (the station's own or
  `turret_body`), at each of the tool's points the box against the main
  chuck (behind its jaws' face, the setup's `chuck_gap`, within its
  diameter), the machine's fixed zones, and the sub-spindle's chuck,
  housing, profile and moving zones; one finding per operation and part
  after the tool's: "Turn Facing 1: the turret runs into the chuck.",
  "Turn Facing 1: the turret runs into Tailstock.", "Turn Facing 2: the
  turret runs into the sub-spindle's chuck.", "… the turret runs into the
  sub-spindle's housing.", "… the turret runs into the sub-spindle's
  body.", "Turn Facing 2: the turret runs into Sub guard, which moves with
  the sub-spindle."; `at` the tool's place where the view draws it.
- **The zones' Y:** on a lathe with a Y axis the fixed zones and the zones
  moving with the sub-spindle are checked in Y as well, by the tool's
  point and by the turret's body, at the machine's Y (turning at 0); a
  zone whose Y bounds are equal is not limited in Y.
- **`cam_simulate`** of a lathe setup gives, besides `sub_spindle` and
  `sub_spindle_hits`: `turret_hits`, the turret's findings against the
  main chuck and the fixed zones (empty without the setup's `placement`);
  `zones`, per program operation `{id, zones: [{name, moving, min, max},
  …]}`, the zones as the view draws them while it cuts (work coordinates
  where the view draws the operation: the fixed zones with the setup's
  `placement` only, those moving with the sub-spindle where it is; Y the
  machine's on a lathe with a Y axis, else 0); and `turret`, per program
  operation with a turret's body `{id, x, z, x_axis}`: the box from the
  tool's point, X along `x_axis` (the machine's X in the work X and Y;
  null: away from the spindle axis through the tool's point, for a live
  tool on the face or the diameter), Z along the work Z.

Code: `core/cam/src/turning/` (`turret`, `drawn`, `lathe`, `check`),
`core/model-cam/src/document/cam/turning.rs`. Tests:
`core/cam/src/turning/turret_tests.rs` (the bodies of single stations kept
and refused; the turret's body against the main chuck and a fixed zone;
the zones' Y, fixed and moving; the zones and the turret as drawn),
`core/cam/src/turning/sub_turret_tests.rs`,
`core/model-tests/cam/src/turret_tests.rs` (the api: kept and refused; the
hits in Generate and `cam_simulate`; `zones` and `turret`) and the UI test
`tools/ui-cam-mill-turn-sub-test.sh`.

## CAM: lathe posts

`cam_post` writes a lathe setup's program in its dialect (the setup's
`dialect`, else its machine's `controller`), reads it back before giving
it, and refuses a program that does not read back as meant. The milling
dialects do not post a lathe setup ("MitCad does not write lathe G-code
for that controller."). The dialects, their labels and `cam_post`'s fields
are in [CAM: posts, machines and tool
libraries](#cam-posts-machines-and-tool-libraries). Blocks of the user's
own: [CAM: manual G-code](#cam-manual-g-code).

### Fanuc (turning)

`fanuc_turning`: `%`, the program number, X as a diameter, G99 feeds per
revolution, G50/G96/G97, G71/G70 and the two-block G76 when
`post.canned_cycles`, else G1, G2, G3 and G32; the tool change
`T<station><offset>` (`T0101`, [CAM: a lathe tool's own offset
number](#cam-a-lathe-tools-own-offset-number)). Live tools, planes and the
sub-spindle are written as their sections say. `cycles` lists the cycles
written (`[["G71", line], ...]`).

### LinuxCNC (turning)

A lathe's `controller` may be `linuxcnc_turning` ("LinuxCNC (turning)",
`.ngc`), listed by `cam_dialects` with `"lathe": true` after
`fanuc_turning`; a setup's `dialect` and `cam_post`'s `dialect` take it
too. The milling dialect `linuxcnc` does not post a lathe setup, and
`linuxcnc_turning` on a mill is refused as a turning dialect ("The
machine Router is a milling machine; LinuxCNC (turning) writes for
lathes.").

- **`cam_post`:** every operation longhand, also with
  `post.canned_cycles` (the program says so in a comment): `%`, no
  program number, `G21 G18 G7 G90 G91.1 G40 G80 G95` (diameter mode, feeds
  per revolution), `G64 P` with `post.arc_tolerance`, the work offset; per
  tool change the change position's rapid and `T<station> M6 G43` (`G43
  H<offset>` for a tool with an offset number of its own; `T<station> M6`
  alone with `post.tool_length_offset` false, for an M6 remapped to apply
  the offset); the spindle `G96 D<limit> S<m/min> M3` (ft/min in inches)
  or `G97 S<rpm> M3`, started again after each change (M6 stops it
  there); coolant `M8`, mist `M7`, `M9`; G0 to G3 (X a diameter, I a
  radius); threads as `G33 Z K` passes, K the lead along the move in every
  block; tapping on center as `G33.1 Z K`, K the tap's pitch; `G97` (a constant speed again), `M2` and `%` at the end. Read
  back as LinuxCNC reads it before it is given (`cycles` empty).
- **Refused in words:** live tools ("LinuxCNC (turning) has no live tools
  on a C axis here."), the sub-spindle ("Back face: LinuxCNC (turning) has
  no sub-spindle here."), air blast ("LinuxCNC (turning) has flood and
  mist coolant here, no air blast."), probing the work zero.

Code: `core/cam/src/turning/post.rs` (`LinuxCncTurning`, the dialect's
thread words, control and hand-over), `check.rs` (`check_program_as`,
`Control::LinuxCnc`). Tests: `core/cam/src/turning/linuxcnc_tests.rs` (the
exact program of a reference part read back move for move; inches, line
numbers and a remapped M6; cycles written as moves; a tapered thread's K;
the refusals; the reading refusing a Fanuc control's codes),
`core/cam/tests/sim/linuxcnc_lathe_sim.rs` (`core.cam_linuxcnc_sim`: a shaft
through LinuxCNC's own interpreter, `MITCAD_LINUXCNC_SIM`).

### LinuxCNC with a remapped T word

A LinuxCNC lathe whose T word is remapped to load the tool and apply its
geometry and wear offsets reads a bare `T3` as tool 3 without wear, and a
G43 after the change applies the geometry alone. Two turning dialects
write for such a lathe, listed by `cam_dialects` with `"lathe": true`
after `linuxcnc_turning`, taken as a lathe's `controller`, a setup's
`dialect` and `cam_post`'s `dialect` (opt-in: nothing chooses them by
itself):

| Id | Label | Station 3, offset number 13 |
|---|---|---|
| `linuxcnc_turning_t_station_offset` | LinuxCNC (turning, T remap: station, offset) | `T0313` |
| `linuxcnc_turning_t_offset_station` | LinuxCNC (turning, T remap: offset, station) | `T1303` (the order of LinuxCNC's `lathe-fanucy` sample) |

- **`cam_post`:** the `linuxcnc_turning` program line for line (`.ngc`,
  motion, G33 threads with K, `G30` alone before each change with
  `change_g30`, the spindle started again after each change, coolant),
  but each tool change is the T word alone with two digits each, no `M6`
  (the T word is the whole change, as on a Fanuc lathe) and no G43
  whatever `post.tool_length_offset` says (the remap applies the
  offsets), and the program's list of tools names each tool by the same
  word (`(T0313 THREADING TOOL)`). A tool without an offset number of its
  own takes its station's (`T0303`); a design's machine tool takes its own
  as `offset`. Read back as LinuxCNC reads it.
- **Refused in words before posting:** a station or offset number outside
  1 to 99 ("Thread: the tool's turret station and offset number must each
  be from 1 to 99 to fit the remapped T word.", after the tools' own
  check, "A turret station must be from 1 to 99."); the rest as
  `linuxcnc_turning`, naming the dialect ("LinuxCNC (turning, T remap:
  station, offset) has flood and mist coolant here, no air blast.").

The controller's expected configuration (the INI lines, the prolog and
the remap's G-code for both orders) is in
[docs/cam.md](../../../../docs/cam.md), "Turning".

Code: `core/cam/src/turning/post.rs` (`LinuxCncTurningRemappedT`, `TRemap`,
`TurningPost::tool_refusal`; everything but the tool change and the tool
list calls `LinuxCncTurning`'s own code). Tests:
`core/cam/src/turning/linuxcnc_tests.rs`
(`a_remapped_t_word_in_either_order`: the reference program's exact text
against `linuxcnc_turning`'s, `T0313` against `T1303`, G30, the refusals;
`a_remapped_t_word_refuses_numbers_it_cannot_hold`),
`core/cam/tests/sim/linuxcnc_lathe_sim.rs` (`core.cam_linuxcnc_sim`: the
shaft through LinuxCNC's interpreter on a remap of each order, each tool
change's tool and its geometry
plus wear offsets in X and Z, the threading tool's station 5 and offset
number 15 told apart).

### A lathe's tool change position by G30

Most lathe controls keep a tool change position of their own, set once at
the machine: the G30 position (the second reference point on a Fanuc
control, parameters 5181 to 5189 on LinuxCNC). A lathe can go there
instead of to the setup's change position.

```json
{"cmd": "cam_machine_put", "machine": {"id": "lathe", "machine": {
  "controller": "fanuc_turning",
  "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50,
            "change_g30": true}}}}
```

- `lathe` `change_g30` (optional, default false; written only when set):
  the machine keeps it, and so does its library copy. When it is on, the
  program goes to the tool change position by G30 everywhere it would go
  there by a rapid: before each tool change (a live tool's too), before
  manual code and at the end. The rapid to the setup's change position is
  left out. Before the sub-spindle's hand-over the turret goes to the
  setup's change position.
  - Fanuc (`fanuc_turning`): `G30 U0. W0.`, straight to the second
    reference point in X and Z. A G30 without U and W moves no axis
    there.
  - LinuxCNC (`linuxcnc_turning` and the remapped T words): `G30` alone.
    Every axis goes to the G30 position. An axis word would add a point to
    pass through first, and U and W are axes there.
- After G30 the post assumes nothing about where the tool is. The next
  turning move writes its motion and both X and Z. A live tool comes in
  one rapid leg at a time, as from the change position: across first, at
  the Z where G30 left the tool, then along its axis.
- MitCad does not know the G30 position. The toolpaths, the lathe check
  and the simulation take the setup's change position as where the tool
  changes. Set that position near the G30 position. At the machine, check
  that the G30 position is clear of the chuck, the stock and the part for
  every tool on the turret. Check also the way there: G30 goes straight
  from where the last cut left the tool, and on a Fanuc control each axis
  may move at its own rapid rate, so the path need not be a straight line.
  On LinuxCNC check that a remapped M6 does not move to another position
  first. With `change_g30` off the program goes to the setup's change
  position by a rapid.
- **The program check** reads G30 as a move to a place the program does
  not say. A move that names only one of X and Z right after it is
  refused, unless it is a rapid while the spindle stands (a live tool's
  approach leg). Refused, in words: a G30 with X or Z; on a Fanuc control
  one without both U0. and W0., or with other values, or with a P other
  than 2 (another reference point); on LinuxCNC one with U or W; a G30
  with anything else in its block (another G code, a T word); a G30 in
  polar or cylindrical interpolation or the tilted working plane. G30.1
  is not read.

Code: `core/cam/src/turning/` (`lathe.rs`, `post.rs`, `check.rs`). Tests:
`core/cam/src/turning/linuxcnc_tests.rs`
(`the_tool_change_position_by_g30`,
`only_a_g30_straight_to_the_tool_change_position_is_read`),
the ctest `core.cam_linuxcnc_sim` (LinuxCNC's interpreter: the G30 position
in millimetres with G43) and
`tools/ui-cam-lathe-machine-test.sh` (Edit Machine's checkbox, kept in the
library).

## CAM: manual G-code

Blocks of G-code of the user's own between a setup's operations, for what
no operation computes, such as pulling the bar forward after parting off.
The design is in [docs/cam.md](../../../../docs/cam.md), "Manual G-code".
The setup panel (**New Setup**, `app/COMMANDS.md`) edits every block in
its order (**Manual G-code**: **Name**, **After**, **G-code** per row,
moved up and down and removed), and the Browser lists each block after the
operation it follows. Neither the simulation nor the machine or lathe
check sees the blocks' moves.

Code: `core/model/src/cam/mod.rs` (`ManualCode`,
`CamSetup::operation_leaves`, `check_setup`),
`core/model-cam/src/document/cam/turning.rs` (`turn_program`,
`turning_post_json`), `core/cam/src/turning/mod.rs` (`ManualBlock`,
`MANUAL_BEGIN`, `MANUAL_END`), `post.rs` (`manual_block`,
`manual_refusal`, `TurningPost::modes`), `check.rs`
(`ProgramCheck::manual`). Tests: `core/cam/src/turning/manual_tests.rs`,
`core/model-tests/cam/src/manual_tests.rs`.

### Manual G-code in a lathe setup

- **In the setup:** `lathe.manual_code`, a list (at most 64) of `{"name"
  ("Manual G-code"), "after" (an operation's id; left out: the program's
  start), "text" (its lines, at most 500 besides blank ones)}`, set with
  `cam_setup_add` and `cam_setup_edit` (`changes.lathe`, which replaces
  the lathe values as a whole) and kept in the design file. Refused: a
  block without code ("The manual G-code Bar pull has no code."), one
  after an operation the setup does not have ("The manual G-code Bar pull
  follows an operation the setup does not have.").
- **Places:** `cam_operation_delete`, and `cam_operation_move` into
  another setup, leave the operation's blocks after the operation before
  it (left out when it was the first); a move within the setup takes them
  along. A suppressed operation's blocks stay where it would be.
- **`cam_post`:** each block after its operation (blocks after one
  operation in their order), the last ones before the program's end:
  before it the coolant off, the live tool and the C axis off, the rapid
  to the tool change position (G30 with `change_g30`), the spindle
  stopped; its lines as they are, trimmed, blank ones left out, numbered
  with the others when `post.line_numbers`, between `(MANUAL CODE BEGIN:
  <NAME>, NOT SIMULATED OR READ BACK)` and `(MANUAL CODE END)` (written
  even without comments); after it the dialect's modes, the work offset
  (the sub-spindle's after the hand-over), `M9` and the spindle's stop,
  and the next operation from its tool change. The result gains `manual`:
  `[{name, from, to}]`, the lines (from 1) of each block's opening and
  closing comments; the lines between are not read back. A setup without
  blocks has no `manual`.
- **Refused at `cam_post`, in words** ("The manual G-code Bar pull cannot
  be written for Fanuc (turning): its line 2 has M30, the program's end;
  the post writes the end after the operations."): characters other than
  printable ASCII (tabs too), a comment not closed, `%`, an N word, M2 and
  M30, the fencing comments' text; on Fanuc controls an O word, M99 and
  lower case letters outside comments; on LinuxCNC an O word other than
  `o<name> call`. A block between the parting off and the first operation
  on the sub-spindle (inside the hand-over, both spindles holding the
  part): "The manual G-code Bar pull is inside the hand-over to the
  sub-spindle, while both spindles hold the part: put it before the
  parting off or after the first operation on the sub-spindle."

### Manual G-code in a mill setup

The same blocks in a mill setup's own `manual_code` (`cam_setup_edit`
`changes.manual_code`, the whole list; `[]` clears it), with the same
refusals and the same place rules. `cam_post` writes each before its
place with the spindle off (`M5`), the coolant off (`M9`) and a rapid to
the safe Z (only with a tool's length offset on: none at the start or
right after another block); its lines between the same fencing comments;
after it the post's modes and work offset again (its header's lines, `G17
G90 G94 G40 G80`, `G21`, `G64 P…`, `G54` on LinuxCNC), and the next
operation from its tool change (`T… M6`, `G43`, the spindle, the coolant,
the first move with every axis). Written by the LinuxCNC (LinuxCNC's
rules), Haas, Mach3, Mach4, Centroid CNC12, grbl, grblHAL, Carvera, Carvera Air and
RepRapFirmware posts (Fanuc's rules); Estlcam, MillenniumOS and posts of
your own refuse a program with blocks ("Estlcam does not write manual
G-code here: take the manual blocks out, or post for another
controller."). A mill setup without blocks posts nothing of them.

## CAM: tool shapes, holders and fixtures

The queries the tool editor and Simulate's player ask for what a tool, its
holder, the machine's table and the setup's fixtures look like. Nothing
of them changes the design. The design is
[docs/cam.md](../../../../docs/cam.md), "The holder library", "The
machine's table" and "The fixture library".

| Query | Fields | Result |
|---|---|---|
| `cam_tool_shape` | `tool` (as `cam_tool_put`'s) | `{tool, back_angle, insert, holder, nose_radius_from_code, outline: {insert, holder}}`: the tool as `cam_tool_put` would keep it, resolved by the same rules and refused in the same words; for a turning tool or boring bar with an insert, its back angle (180 − approach − tip, degrees: the steepest wall falling towards the chuck it can follow down without its trailing edge cutting the wall behind it), the codes as read (`insert`: `{text, shape, shape_name, tip_angle, clearance, edge_length, inscribed_circle, thickness, nose_radius}`, `holder`: `{text, bar, clamping, shape, style, approach_angle, hand, size}`, null without a code), whether the nose radius is the insert code's, and the outline of the insert and of its holder as `[x, z]` polygons from the controlled point: a boring bar below the axis (the bore's side), a left-hand tool towards −Z ([CAM: a turning tool's insert and holder](#cam-a-turning-tools-insert-and-holder)). For a grooving, parting or threading tool `tool` and `outline`: its insert and holder from the same point (a grooving or parting insert's corner towards the chuck, a threading insert's tip), to size in the insert's width and corners or the thread's angle and tip, the depth of cut and the holder's size, the rest in usual proportions; right hand, or left hand when the part number (without one, the name) starts with a left-hand holder's or insert's code such as MGEHL, SEL or 16EL. For a turning tool or boring bar without an insert only `tool`, and for a milling tool `profile`: its revolved outline as `[r, h]` points in millimetres from the tip up (tip, neck, shank; null for a router bit), `tool_holder`: its holder of the holder library as `cam_holders` gives it (null without one) and `holder_note`: a shank outside what the holder grips ("BT40-ER16-70 grips shanks of 1 to 10 mm, not 12 mm.") or a holder named in words ("Shrink fit is not in the holder library: the simulation draws the machine's spindle nose above the tool."), null otherwise. Nothing is kept, and the design is unchanged |
| `cam_lathe_code` | `code` | `{code}`: what the holder's or insert's code of a grooving, parting or threading tool says, or both with a semicolon between them (docs/cam.md "Standard tool libraries and tool cribs"): `{kind ("grooving", "parting", "threading"), hand, inside, size (the shank or the bar), width, nose_radius, min_bore, angle, full_profile, pitch}` in mm and degrees, what the codes do not say left out; null when it is no such code or the two do not go together. `MGEHR 2020-3`, `MGIVR 2520-3`, `SPB26-3`, `SMBB2026`, `SER 2020K16`, `SNR0016Q16`, `MGMN300`, `MRMN300`, `SP300`, `16ER AG60`, `16ER 1.5 ISO`, `16IR 14 W` are read. A parting insert's `width` is its real one (`SP200` 2.2, `SP300` 3.1, `SP400` 4.1 mm); another size and a blade alone (`SPB26-3`) give none. Turning tools' and boring bars' ISO codes are read by `insert` of `cam_tool_put` |
| `cam_tool_bodies` | `setup` | What Simulate's player draws for each operation's tool: `{setup, operations: [{id, tool, body}]}`. `body` of a milling tool: `{kind: "mill", profile, flute_length, stick_out, holder, spindle}`: its revolved outline (`[r, h]` mm from the tip up, as `cam_tool_shape`'s `profile`), its holder of the holder library as `cam_holders` gives it (its outline from the holder's nose, which sits at the stick-out) or null (a holder of the user's own: `{name, profile, gauge_length, nose_length, own: true, mesh: {vertices, triangles}}`, its picture the part's mesh as flat lists, `[x, y, h]` per vertex up from the nose's face, and no spindle nose), and without one the machine's spindle nose `{diameter, length}` (null when the machine has none). A turning tool or boring bar: `{kind: "turn", outline: {insert, holder}, inside, thickness, holder_size}`: the outlines as `cam_tool_shape`'s (`[x, z]` from the controlled point; an 80° insert in a 95° holder without codes), the insert's thickness (its code's, else 4.76 mm) and the holder's size (the tool's diameter). A grooving, parting or threading tool the same way from its own values. An operation whose tool is not in the library: null. Refused without a machine. Nothing is computed but the outlines |
| `cam_holders` | `name` (optional), `all` and `project` ([CNC library items](#cnc-library-items-and-their-places)) | The holder library (docs/cam.md "The holder library"): `{holders, tapers, systems, max_gauge_length}`: the common holders, each `{name, taper, system, kind ("collet_chuck", "drill_chuck"), gauge_length, grips: [min, max], nose_length, profile}` (`profile`: the revolved outline, `[r, h]` mm from the holder's nose up to the gauge line, starting and ending on the axis), the tapers `{name, flange_diameter, flange_height, systems: [{name, min_gauge_length}]}` and the nose systems `{name, kind, nose_diameter, nose_length, grips}`. With `name` (`BT40-ER32-70`, any spelling): `{holder}`, the holder it makes; refused in words when the library cannot make it ("A BT40 ER32 holder needs a gauge length of 63.5 to 400 mm.") or the name is not written as taper, system and gauge length. `cam_tool_put` keeps such a name as the library writes it and refuses one the library cannot make ("Tool 1: The holder library has no ER50 on BT30: …"); any other holder name is kept as given. `own`: the holders of the user's own saved from bodies, the design's, the project's library's and the user's library's, one of a name, each `{name, id, gauge_length, diameter, in_design, library ("design", "project" or "user"), path}` (`all`: every one, a library's with `shadowed`, `revision` and its `profile`); `own_folder`: the user's library's holders folder (`cam/holders`, made when the first is saved; null without a user library); with `name` one of them is given first (`{holder: {name, profile, gauge_length, own: true}}`, the name case and spaces free) |
| `cam_holder_from_body` | `body`, `deviation` (optional, mm) | `{name, gauge_length, diameter, outline, triangles}` (Save as Holder…): the holder a body makes, modelled as it sits in the spindle (its axis on Z, the gauge line on the XY plane, the holder down along −Z; one drawn standing nose up on XY is turned over): `outline` its revolved outline below the gauge line, `[r, h]` mm up from the nose's face, starting and ending on the axis; `name` the body's. Meshed within `deviation`, else the finest of 0.01 to 0.2 mm whose mesh has at most 20,000 triangles. Refused in words when nothing is below the gauge line, it is not round about Z, or its mesh has more than 100,000 triangles. The design is unchanged |
| `cam_table` | `setup` | The table of a milling setup's machine as Simulate draws it: `{setup, table}`, `table` null when the machine has none, else `{kind, origin, placed, boxes, holes, hole_diameter, counterbore, mesh}` in the setup's work coordinates (mm): `kind` "t_slot", "grid_plate", "bed" or "part"; `origin` the top's front left corner; `placed` "position" (the table's `position` and the setup's `placement` both known) or "under_stock" (centered under the stock, touching its bottom); `boxes` its material as `{min, max}`; `holes` a grid plate's, `{name, at: [x, y]}`, named by column letter and row number ("A1" front left); `hole_diameter` and `counterbore` (`[diameter, depth]`) or null. `mesh` a part file's own shape (its `boxes` empty): `{vertices, triangles}`, or null. Nothing is checked against the table |
| `cam_table_from_file` | `path`, `up` ("z", the default, "y" or "x": the axis that is up in the file) | The table a part file makes (docs/cam.md "The machine's table"): `{table, bodies, triangles}`, `table` as a machine's `table` with `kind` "part", `file` (the file's name), `size` and `mesh` (`{vertices, triangles}`, base64 of little-endian f32 and u32), its top's front left corner the origin. Reads a MitCad design or a STEP, IGES, BRep, STL or OBJ file; refused in words when the part has no flat face looking up or too much detail |
| `cam_fixtures` | `setup` | A milling setup's fixtures as Simulate draws them (the setup's `fixtures`, a list of bodies as its `bodies`): `{setup, fixtures: [{body, name, mesh: {vertices, triangles}}]}`, `name` as the findings name it (its component's placement, "Vise:1", else the body's name), the mesh as flat lists in the design's coordinates (mm). The tools are checked against them by `cam_generate` (`findings` of `kind` "fixture") and `cam_playback` (`problems` of `kind` "fixture"), each with `message`, `operation`, `move` and `at`; no toolpath and no program depends on them |
| `cam_fixture_library` | `name` (optional), `library` and `project` ([CNC library items](#cnc-library-items-and-their-places)) | The user's fixture library (docs/cam.md "The fixture library"): `{folder, fixtures: [{name, path}]}`, the design files of `cam/fixtures` in the user's CAM library by name. With `name` (case and spaces free) also `fixture`: `{name, min, max, bodies: [{name, mesh: {vertices, triangles}}]}`, its visible bodies in its own coordinates (mm); refused in words when there is none or it cannot be read |
| `cam_templates` | `template` (optional, an id), `library` and `project` ([CNC library items](#cnc-library-items-and-their-places)) | The user's CAM templates (idea C1, docs/cam.md "Templates"): `{folder, templates: [{id, name, description, kind: operations \| setup, operations, made_on, version, path}], problems}`, the files `cam/templates/<id>.json` of the CAM library's folder, by name; with `template`, also `template`: its summary with `operations: [{name, kind, tool, picks: stock \| holes \| needs_picks \| none}]`, `tools: [{number, name, words}]`, `setup` and `machine` |
| `cam_template_plan` | `template`, `setup` (the setup its operations would go into; none for a setup's template), `library` and `project` ([CNC library items](#cnc-library-items-and-their-places)) | What `cam_template_insert` would do, nothing changed (idea C1): `{template, machine_added, tools: [{tool, name, words, same} or {tool, name, words, make_number, closest: [{number, name, words, differences, warnings}]}], operations: [{name, kind, tool, picks, holes_found, holes_error}]}`: per template tool the machine's same tool (cutter, holder, stick-out), else the number the exact tool would get and the closest tools with what differs and what may crash or cut otherwise; per operation what it picks on this part (`needs_picks`: the user picks again; `needs_operation`: the operation it follows, a V-Carve Clearance's V-Carve, is not in the template and is chosen again) and `already_drilled` where that is ticked. `manual_code: [{name, after, lines}]`: a setup's template's manual G-code, `after` the operation's name or null at the start; `tool_change`: `{unload, load}`, the lines of the changer of a machine that comes along, else null |

Code: `core/model-api/src/cam.rs` (`tool_shape` and the other queries),
`core/cam/src/turning/insert.rs`, `core/cam/src/turning/outline.rs`.
Tests: `core/model-tests/cam/src/insert_tests.rs` and the tests of the
sections above.

## Router Edge: `router_edge`

A woodworking router bit's profile cut into a body as the bit cuts it
(`core/model/src/features/router_edge.rs`). The router sits on a planar
face of the body (`face`); the bit's axis is the face's outward normal,
and its cutter's lowest point goes `depth` below the face. The bit runs
along edges of the face (a bearing-guided bit) or with its centre along a
path of sketch curves. The body keeps its id. The same bits are tools of
the CAM tool library, and [Router Edge milling](#router-edge-milling)
mills the feature's cut with one.

```json
{"type": "router_edge", "body": "F1.b0", "face": "F1:top", "edges": ["E{F1:side0|F1:top}"],
 "profile": "roundover", "radius": 6, "bearing": 12.7}
{"type": "router_edge", "body": "F1.b0", "face": "F1:top", "edges": ["E{F1:side0|F1:top}"],
 "profile": "chamfer", "diameter": 30, "bearing": 12.7, "depth": 5}
{"type": "router_edge", "body": "F8.b0", "face": "F8:top", "path": {"sketch": "F11", "curves": ["c6"]},
 "profile": "dovetail", "diameter": 14, "angle": "14 deg", "length": 12, "depth": 8,
 "ends": "stopped_end"}
{"type": "router_edge", "body": "F15.b0", "face": "F15:top", "edges": ["E{F15:side0|F15:top}"],
 "profile": "custom", "profile_sketch": {"sketch": "F16", "curves": ["c5", "c6", "c7"]}, "bearing": 0}
```

| Field | |
| --- | --- |
| `body`, `face` | the body and the planar face the router sits on |
| `edges` | edges of the face the bearing runs along ([along edges](#router-edge-along-edges)) |
| `path` | sketch curves (a path as Sweep's) the bit's centre follows, instead of `edges` ([along a path](#router-edge-along-a-path)) |
| `profile`, `diameter`, `radius`, `angle`, `length`, `quirk`, `bearing`, `tip_diameter`, `points` | the bit ([router bits](#router-bits)); `angle` is in radians (a value with its unit: `"14 deg"`), lengths in millimetres |
| `profile_sketch` | a custom profile drawn in a sketch instead of `points`: `{"sketch", "curves"}` ([a profile drawn in a sketch](#a-router-bits-profile-drawn-in-a-sketch)) |
| `depth` | how deep the cutter's lowest point goes below the face; left out: the profile's height, which is what a roundover, cove, ogee or bead is set to; a straight or dovetail bit's `length` is the depth when left out, and one of them is needed |
| `ends` | a path's ends: `through` (default: both run out through the body), `stopped` (both end with the bit's round), `stopped_start`, `stopped_end` |
| `cutter` | the tool the sizes were taken from, for the panel only ([a feature's cutter](#a-features-cutter)) |

### Router bits

A router bit is a body of revolution: its cutting edge is a half profile
in (r, h), r from the bit's axis and h up from the cutter's lowest point;
a bearing, when the bit has one, turns below the cutter and does not cut
(`core/cam/src/router.rs`, `RouterBit`). The profiles and the sizes each
uses (lengths in mm, the bearing by its diameter, zero or left out for
none):

| `profile` | Sizes | The cutting edge |
| --- | --- | --- |
| `straight` | `diameter`, `length` | square: the diameter over the cutting length |
| `dovetail` | `diameter`, `length`, `angle` (default 14°) | widest at the bottom, its sides `angle` from the axis, narrowing upwards |
| `chamfer` | `diameter`, `angle` (default 45°), `tip_diameter` | a cone from the tip out to the diameter |
| `roundover` | `radius`, `tip_diameter` | a concave quarter circle out from the tip: a round on the edge |
| `cove` | `radius`, `tip_diameter` | a convex quarter circle: a cove on the edge |
| `ogee` | `radius`, `tip_diameter` | a roundover then a cove, both of `radius`, `2 radius` high |
| `bead` | `radius`, `quirk`, `tip_diameter` | a roundover with a step `quirk` into both faces beside it |
| `custom` | `points` | `[r, h]` points from the bottom up (h never falling, at most 200), joined by lines |

- **The tip.** A chamfer or radius-sized bit's optional `tip_diameter`
  is the cutting diameter at the bottom of its profile, independent of
  its guide bearing. Without it the cutting edge starts at the bearing's
  diameter (zero for a bearingless bit), one quirk farther out on each
  side on a bead. The tool editor, `cam_tool_put` and the `router_edge`
  feature take it. A bearingless cutter with the matching tip follows all
  the modelled paths without changing their corners.
- **Cutting length.** A straight or dovetail bit's `length` is its
  cutting length; on the other profiles a `length` more than the profile
  is high carries the full diameter on up to it.
- **Refused in words:** a size a profile needs that is zero or left out;
  a dovetail whose sides meet within its length ("The dovetail bit's
  sides meet below its cutting length: make it shorter or its angle
  smaller."); a dovetail's angle outside 0° to 45° and a chamfer's outside
  0° to 90° (the feature's `angle` outside 0° to 90°: "the router bit's
  angle must be between 0 and 90 degrees"); a chamfer's tip not narrower
  than its diameter ("The chamfer bit's tip must be narrower than its
  cutting diameter."); a negative bearing, tip diameter, quirk or cutting
  length; a bearing wider than the cutter; a custom profile that falls or
  does not start at height zero.

**In the tool library** (`cam_tool_put`, `cam_library_tool_put`; the
rows are in [CAM: posts, machines and tool
libraries](#cam-posts-machines-and-tool-libraries)): the shape `{"kind":
"router", "profile", "radius", "angle", "quirk", "tip_diameter",
"bearing", "points"}` (values with units, angles in degrees). A straight,
dovetail or chamfer bit's diameter is the tool's `diameter`; a
roundover's, cove's, ogee's, bead's or custom profile's cutting diameter
follows from its sizes (the tool's `diameter` 0 takes it; another value
is refused: "Tool 4's diameter must be its router bit's cutting diameter,
24.7 mm."). The tool's `flute_length` is the bit's cutting length (left
out: a straight bit's three diameters, a dovetail's one, the others'
profile height). The tool keeps `{"kind": "router", "bit": {...}}`, its
default name the profile's size and kind (`6 mm roundover bit`). A
straight router bit cuts in the milling operations as a flat end mill;
the shaped profiles cut only in [Router Edge milling](#router-edge-milling)
(another operation refuses them: "Tool 4 is a shaped router bit, which
only Router Edge milling cuts with.").

### Router Edge along edges

A bearing-guided bit. The bearing rolls along the side below each edge,
so the cut is the cutting edge less the bearing's radius swept along the
edge, in the plane square to it: what the bit removes past the side.
Straight and round edges are followed, the sides below them square to
the face. Edges joined end to end are one run.

- **Outside corners.** The runs meet (the bearing rolling round the
  corner cuts nothing more): the profiles meet mitred, as a bit going
  round the corner leaves them.
- **Inside corners.** Between straight edges, between a straight and a
  round edge, or between two round edges, the bearing stops where it
  touches both sides: its centre is where the two edges moved out by the
  bearing's radius cross (a line and a circle, or two circles), the
  crossing nearest the corner, and each edge's run stops at the foot of
  that point on it (a round edge by the arc's length to there).
- **Free ends** of the edges picked: a free end runs out past an outside
  corner of the face (the face turning out by 90° or more); it stops as
  at an inside corner against the next side when that side turns in and
  is straight or round; otherwise (the face going on straight, or
  turning out by less than 90°) it ends with the bit's whole round, as
  the bit leaves it there.
- **The bit's turn at a stop.** At an inside corner, and at a free end
  stopped against a side that turns in, the bit turning leaves its own
  round. That turn is the runs' own section turned about the bit's axis
  (the bearing's centre where it stops) only where no run cuts: at an
  inside corner from the end face of the run arriving, clockwise seen from
  the router, to the start face of the run leaving; at a stopped free end
  from the run's end over the half turn ahead of it and on over the next
  side as far as the bit reaches into it (more than half a turn where the
  corner turns more than a right angle), and the same back from the start
  of a run that starts at one. The runs and the turn meet face to face.
  Within the bit's reach the corner is cut down to the cutter's height
  there (the bit's round); only a corner out of its reach (a narrow
  notch) keeps a peak up to the face.
- **Joining the runs.** The runs and turns are joined into one tool one
  by one; a solid that meets none of those joined so far stays a part of
  its own until a later solid joins them (the runs on either side of an
  inside corner meet only through the turn there). A join the geometry
  kernel refuses says what it could not join (`the geometry kernel could
  not join the router bit's turn at an inside corner to the rest of the
  router bit's cut: …`). After the join a point inside each run and turn
  must be inside the tool (`the geometry kernel lost the cut along an edge
  when it joined the router bit's cut, so nothing was cut`), and after the
  cut the material beside the middle of each run along edges and past a
  corner within the bit's reach must be gone from the body (`the geometry
  kernel left the profile along an edge picked uncut, so nothing was
  cut`); the feature then fails and the body stays as it was. Where the
  kernel cannot tell points inside a solid (the mock kernel), these checks
  are not made.

### Router Edge along a path

Lines and arcs of a sketch in a plane parallel to the face, joined end to
end; the bit's centre follows them plunged to `depth`, so the cut is the
bit swept along them (a groove of the bit's section: a sliding dovetail's
groove for a dovetail bit). A through end runs out of the body; a stopped
one ends with the bit's round (a dovetail's frustum); at a sharp corner
of the path, and at a stop, the bit turns whole where it is.

### A router bit's profile drawn in a sketch

`profile_sketch` (`{"sketch": "F16", "curves": ["c5", "c6", "c7"]}`, with
`"profile": "custom"` and no `points`) draws a custom bit's half profile
as straight sketch lines joined end to end into one open line, in any
order and direction: the bit's axis is the sketch's Y axis, so each
point's r is its distance from it (the sketch's x, without its sign), and
its h is its height above the line's lower end. The bit follows the
sketch: editing the lines changes the cut. Refused in words: an arc or
another curve ("a router bit's profile drawn in a sketch is made of
straight lines"), lines that do not make one open line ("the router bit's
profile lines must join end to end into one open line"), with `points`
("a custom profile has its points or is drawn in a sketch, not both") or
another profile ("only a custom profile is drawn in a sketch"); a line
deleted from the sketch; and the profile checks of a custom bit (from
height zero up, never falling).

### Router Edge's face names, preview and refusals

- **Face names.** The cut's faces are named after the section's curves:
  run `k` (from 0, in the order the edges or the path give) has the curves
  from `1000 k + 1` on, the bit's turns (the stops and inside corners) the
  next numbers', each a solid of revolution (at a stop of the edges' cut
  only between the runs' ends); the turn's curves are numbered after the
  runs', so its faces keep their names.
- **Preview.** The preview draws the tool: the cut's solid, partly above
  the face on purpose; at an inside corner the turn between the runs,
  which the cut takes whole, so the preview shows what OK makes.
- **Refused** with the reason: both `edges` and `path`, or neither;
  `ends` with edges ("only a path's cut has stopped ends"); points with
  another profile than `custom`; a bit the sizes do not make
  ([above](#router-bits)); a cut deeper than the bit's cutting length
  ("the cut is deeper than the router bit's cutting length"); a face that
  is not planar; an edge that is neither straight nor round in a plane
  parallel to the face, or not on it; a round edge tighter than the
  profile is wide, a round inside edge tighter than the bearing; an
  inside corner the bearing cannot reach into (the moved-out edges do not
  cross: "the router bit's bearing cannot reach into an inside corner of
  the edges"); an edge between (or beside) inside corners too short for
  the bearing ("an edge beside an inside corner is too short for the
  router bit's bearing"); a free end against a side that is neither
  straight nor round ("Router Edge cannot stop the profile against a side
  that is neither straight nor round"); a path that is not lines and arcs
  parallel to the face or not joined end to end; a path curve tighter
  than the bit's radius; a profile drawn in a sketch that breaks the
  rules [above](#a-router-bits-profile-drawn-in-a-sketch).

**In the application** Router Edge is in the Solid tab's Modify group,
beside Fillet and Chamfer
([app/COMMANDS.md](../../../../app/COMMANDS-3.md#router-edge-mitcad2604)).
Its panel offers the router bits of the design's machines (the
`cam_machines` query) as **Bit**: choosing one fills Profile and its
sizes, bearing and angle (a custom bit's points are written as
`points`); the feature keeps the sizes, not the tool.

### Wood Joint's sliding dovetail

Wood Joint's sliding dovetail (`dovetail_sliding`) routes its groove as
Router Edge routes a path (`router_edge::routed_groove`): a dovetail bit
as wide as the groove's bottom (the tongue's thickness, the clearance on
both sides and the slope over the groove's depth), its sides at the
joint's slope, its cutting length the groove's depth (`depth` plus the
clearance), along the middle of the groove on the other part's face from
the clearance before the end face's start to the clearance past its end,
each end stopped with the bit's round. Where the groove runs out of the
other part the round lies outside it and cuts nothing more; where it ends
inside, the groove ends round as a router leaves it, reaching half the
bit's frustum past where a square end would be. Its faces are named as a
Router Edge's (the section's curves from 1, the turns' from 1001).

Code: `core/model/src/features/router_edge.rs` (`Sector`, `sector`,
`sector_section`, `build`, `fuse`, `check_tool`, `check_cut`, `corner`,
`crossing`, `Piece::parameter`, `Piece::trimmed`, `neighbour`,
`sketch_profile`, `profile_points`, `routed_groove`),
`core/cam/src/router.rs` (`RouterBit`),
`core/model/src/features/wood_joint/shapes.rs` (`sliding`,
`sliding_groove`, `Routed`), `app/commands/RouterEdgeCommand.cpp`.
Tests: `core/cam/src/router.rs` (the profiles, their heights, diameters,
the envelope cut at a height, the refusals, JSON);
`core/model/src/features/router_edge.rs` (the definition, arcs into the
face's plane, inside corners into a round edge and between two, the
sector of an inside corner and of a free end, its section, the points
looked for, a profile drawn in a sketch, a path's plan);
`core/model/src/features/wood_joint/shapes.rs` (the sliding dovetail's
routed groove); `core/model-tests/parts/src/router_edge_tests.rs` (the
mock kernel: what reaches it along an edge, all round a face and along a
stopped path; a profile drawn in a sketch; a join the kernel refuses: a
message, the board unchanged; the refusals);
`core/model-tests/parts/src/wood_joint_tests.rs` (the sliding dovetail's
tongue, sweep and two turns); `cli.router_edge`
(`tools/cli/tests/router_edge.json`: a chamfer, a roundover and an ogee
along an edge, a chamfer all round, a straight and a dovetail groove
stopped at their ends, with exact volumes; a profile drawn in a sketch
along an edge, 5200 mm³; an edit; lines that do not join and another
refusal); `cli.router_edge_inside_corners` (the geometry kernel: an L
with four top edges and with all six (the runs joined apart first),
every profile, an obtuse and an acute inside corner; each run's and the
turn's faces in the body, every top edge picked gone but beside the acute
corner out of reach); `cli.wood_joint_shapes` (the sliding dovetail
ending round inside
the post: 153898.925945180781 mm³).

## Router Edge milling

A CAM milling operation that runs a Router Edge's cut with the same router
bit, its centre along the bit's centre line, so that nothing is chosen
twice (docs/cam.md, *Router Edge milling*). Its operation kind
`router_edge` names the [Router Edge](#router-edge-router_edge) feature;
it has no inputs, no Top or Bottom, no stepover and no stock to leave. It
is added and edited with `cam_operation_add` and `cam_operation_edit`
([CAM: setups, operations and
machines](#cam-setups-operations-and-machines)):

```json
{"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {"type": "router_edge", "feature": "F2"}}}
{"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {"type": "router_edge", "feature": "F4"},
 "tool": 3, "depths": {"step_down": 2}, "heights": {"clearance": 10, "retract": 2}}}
```

| Field | |
| --- | --- |
| `kind.feature` | the Router Edge (`router_edge` feature) whose cut is milled |
| `kind.occurrence` | the occurrence its body was picked in, as an input's (left out: the root's, or a component placed once) |
| `tool` | a router bit of the setup's machine with the Router Edge's cutting profile and its sizes, including the cutting tip diameter where it shapes the edge, with no guide bearing or one no wider than the modelled guide (within 0.001 mm and 0.001°; the cutting length may differ); left out on `cam_operation_add`, and on a `cam_operation_edit` whose `setup` moves the operation into another setup, the machine's first such bit whose cutting length reaches the cut's depth (else the first such bit) |
| `depths.step_down` | the deepest pass (left out: the tool's flute length, the bit's cutting length: one pass) |
| `heights`, `cutting`, `spindle`, `coolant`, `suppressed`, `name` | as for every milling operation |

**What it cuts.** The Router Edge's last build gives its bit, the face's
plane and the bit's centre lines at the cutter's lowest point, in its
body's component's coordinates (`Document::router_run`,
`features::RouterRun`); the operation places them where the occurrence
places the body and takes them into the setup's work coordinates. The
face the router sits on must face up the setup's Z. The cut runs from the
face's height down to the Router Edge's depth below it:

- **Along edges** the centre line is the edges moved out by the bearing's
  radius (on the edge itself without a bearing); round an outside corner
  between edges picked it rolls on the bearing about the corner (an arc
  of the bearing's radius); at an inside corner, a straight or a round
  one, it stops where the bearing touches the next side (where the Router
  Edge turns the bit). A free end that runs out past an outside corner
  runs on the bit's cutting radius plus 1 mm, so that the bit comes in and
  leaves clear of the work; a free end that stops, or ends with the bit's
  round, ends where the bit stops.
- **Along a path** the centre line is the path; a through end runs on out
  of the body (past its bounding box in the face's plane) plus the bit's
  cutting radius and 1 mm, a stopped end ends at the path's end.

Each centre line is run from its first point: the bit comes down above it
to the retract height, plunges at the plunge feed, cuts along at the feed
(arcs as arcs) and comes up at its end. Passes go from the face down, at
most the step down apart, the last at the depth; between them an open
line goes back to its start above the work, a closed one goes straight
down where it closes. A bit whose cutting edge comes in towards its axis
going up (a dovetail, a custom profile that narrows) cuts in one pass at
its full depth whatever the step down: a pass above the depth would cut
wider than the cut. A straight router bit cuts as a flat end mill; a
shaped one is, for the stock simulation, the cutter seen from below (its
cutting edge's lowest height at 32 radii out to the cutting radius,
`RouterBit::heights_below`, the engine's `router` tool shape): an undercut
(a dovetail's, a cove's) is under the cutter and not seen in the height
grid. The toolpath's fingerprint follows the Router Edge's last build and
the body's placement: editing the Router Edge marks it out of date. In a
nest setup the cut runs on each copy ([Nest Parts](#router-edge-milling-on-nested-copies)).

**Refused** in words: on `cam_operation_add` and `cam_operation_edit`, a
feature that is not a Router Edge ("Router Edge milling runs a Router
Edge: choose one of the design's Router Edges."), inputs ("Router Edge
milling takes its edges and paths from its Router Edge: it has no picks
of its own."), Top or Bottom ("… leave Top and Bottom empty."), a stepover
or stock to leave, a ramp or helix entry; a new operation without a tool,
or one edited into another setup without one,
on a setup whose machine has no bit like the Router Edge's ("The setup's
machine has no router bit like the one the Router Edge cuts with: add it
to the machine's tool library."). On Generate: a Router Edge that is
gone, not built (after the timeline marker, suppressed) or failed, a tool
that is not a router bit or not the Router Edge's bit ("The operation's
tool is not the router bit its Router Edge cuts with: choose a router bit
of the same profile and sizes."), a face that does not face up the
setup's Z, a cut deeper than the bit's cutting length. A Router Edge is
not kept in the result store (its centre lines are made again when the
design is built).

The application's command is Router Edge Milling in the CNC tab's 2D
Milling group ([app/COMMANDS.md](../../../../app/COMMANDS-3.md#router-edge-milling-mitcad2604)).

Code: `core/cam/src/ops/router.rs` (`RouterOp`, `router_edge`),
`core/cam/src/router.rs` (`heights_below`, `widens_upwards`,
`same_cutter`), `core/cam/src/tool.rs` (`ToolShape::Router`),
`core/model/src/features/router_edge.rs` (`RouterRun`, the centre lines),
`core/model-cam/src/document/cam/router.rs`, `core/model/src/cam/mod.rs`
(`OperationKind::RouterEdge`, `CamTool::engine_router`). Tests: the unit
tests of those files (the cutter seen from below, one pass for a
dovetail, the same cutter; the moves of open and closed lines; the centre
line round outside corners, stopped at inside ones, run out past free
ends and a path's through ends), `core/model-tests/cam/src/router_edge_2604_tests.rs`
(the mock kernel: the tool taken from the library, also when edited into
a setup on another machine, the centre line and depth along an edge and a path, passes and one pass, the simulation's
floor, the refusals), `cli.router_edge_cam`
(`tools/cli/tests/router_edge_cam.json`: the exact moves on the geometry
kernel).

## Kerf Cuts: `kerf_cuts`

```json
{"type": "kerf_cuts", "body": "F1.b0", "face": "F1:top", "from_face": "F1:side3",
 "distance": 100, "radius": 300, "angle": "90 deg", "kerf_width": 2,
 "min_thickness": 3, "kerfs_close": "glue_gap"}
{"type": "kerf_cuts", "body": "F3.b0", "face": "F3:top", "from_edge": "E{F3:side3|F3:top}",
 "extent": "end_to_end", "specify_by": "width", "width": 424, "tool": "tapered_ball",
 "tip": 0.5, "diameter": 3.175, "taper_by": "flute_length", "flute_length": 15,
 "min_thickness": 2}
```

A row of parallel kerfs cut into the side of a flat board that ends up
inside a bend, so that the board bends to a radius when they close. The
layout is blocklayer.com's kerf spacing calculator's (its `Kerf_V18.js`);
the board is not bent. The kerfs are cut from `body`, which keeps its id,
and its faces keep their names.

**The board.**

- `face`: the planar face cut into (inside the bend). Not planar: `the
  face to cut must be planar`.
- `from_face` or `from_edge`, one of them (neither: `no From selected: an
  end face or an end edge of the board`; both: `From takes an end face or
  an end edge, not both`): the board's end measured from, a planar end
  face at right angles to `face` (`From must be an end of the board, at
  right angles to the face`) or a straight edge of `face` (`From must be a
  straight edge of the face to cut`). The kerfs run parallel to it, across
  the whole face and out through the board's sides; the face's outline
  must start at it (`From must be an end of the board`).
- The thickness `T` is measured along the face's normal under the
  face's centre line at the board's middle or, when the kerfs do not find
  the same wood under them (the middle lies over a kerf in the opposite
  face, a step or a fold), at the bend's `distance`, if the wood there is
  solid (`the board's thickness cannot be measured from the face` where no
  material is there). On a board a Bend Board bent it ends before another
  leg that lies past it, and is no more than before (`the board is 200.0 mm
  thick 292.0 mm from the end, more than before it was bent: Kerf Cuts
  needs a straight stretch of it`, at a closed fold). The board's length is
  measured from the end along the face. A kerf may run over a window or a
  notch cut right through the board: the wood is then measured in the strips
  beside it, and there must be some (`there is no wood under the kerf 131.4
  mm from the end`). On a bent board a window with another leg of it behind
  is refused, as too thick there.

**The bend.** `extent`: `in_longer_board` (default; `measure_to`
`start`, the default, puts the first kerf `distance` from the end,
`middle` centers the bend on it; `distance` required, at least 0) or
`end_to_end` (the whole board is the bend, its length the arc).
`radius_side` (`outside`, default, or `inside`) says which radius
`radius`, `width` and `height` describe; the outside radius is the inside
one plus `T`. `specify_by`:

| `specify_by` | In Longer Board | End to End |
|---|---|---|
| `radius_angle` (default) | `radius` and `angle` | refused |
| `radius`, `angle` | refused | one of them; the other is the length over it |
| `width_height` | the chord `width` and `height`: `R = (W²/4 + H²) / (2H)`, `θ = 4·atan(2H / W)` (right past 180°) | the same; the board must be the arc's length within 0.1 mm: `the board is too short for this width and height: it must be at least 471.1 mm long`, `the board is 128.9 mm longer than this width and height need` |
| `width`, `height` | refused | one of them; the angle solved for the board's length |

With square kerfs (ψ = 0) the angle is at most 360° (`the bend's angle is
more than 360°: the board would overlap itself`); slanted kerfs have no
such cap (see "Slanted kerfs and helices" below).

The values are checked when the feature is added or edited, and a value
out of range refuses the command (`the kerf cuts' radius must be greater
than zero, got -300`): `radius`, `width`, `height`, `kerf_width`,
`flute_length`, `diameter`, `min_thickness` and a ball's `tip` greater
than zero; `distance`, a flat `tip` and `glue_gap` not negative; `angle`
more than 0° and, at ψ = 0, at most 360°; `included_angle` from 0° to
less than 180°. A value a choice needs and the definition leaves out is
refused too (`the kerf cuts need a radius`). `cutter` is the tool the
sizes were taken from, for the panel only ([a feature's
cutter](#a-features-cutter)).

**The tool.** `tool`:

- `straight` (default; a saw or a straight bit): `kerf_width`, and
  `flute_length` the deepest it cuts (none: a saw).
- `tapered_flat` (a V-bit or a tapered bit with a flat tip): `tip` (the
  tip's width, default 0, a sharp V), `diameter`, and by `taper_by`
  `included_angle` (`angle`, default) or `flute_length` (the length over
  which it widens from the tip to the diameter). The kerf at the face is
  `tip + 2·d·tan(β/2)` wide.
- `tapered_ball` (a tapered ball nose): `tip` the ball's radius,
  `diameter`, and `included_angle` or `flute_length` as above (vendors'
  `R0.5-15-D3.175`: `tip` 0.5, `flute_length` 15, `diameter` 3.175, about
  4.28° a side). Its flanks are tangent to the ball; a cut shallower than
  the ball is the ball's circle.

A cut deeper than the bit cuts is refused (`the cut is deeper than the
bit's cutting edge`).

**The kerfs.** The depth is `d = T − min_thickness` (`the uncut wood must
be thinner than the board`); `min_thickness` more than half `T` warns
(`the uncut wood is more than half the board's thickness: it may crack
before it bends; test on scrap first`). Each kerf lets the board turn by:

- `kerfs_close` `touching` (default): `2·atan(w / 2d)`, its face edges
  meeting (for a sharp V exactly its included angle);
- `glue_gap` with `glue_gap` `g` > 0: `2·atan((w − g) / 2d)`, the kerfs `g`
  apart at the target (`the glue gap must be smaller than the kerf's
  width`);
- `glue_gap` without `glue_gap`, or 0: blocklayer's `w / T`.

The count `n` is the angle over that, rounded up (at least one). In
Longer Board the first kerf is at the bend's start and the last at its
end, `L / (n − 1)` apart (`L` the outside arc); End to End the board is
`n + 1` equal pieces of wood, the kerfs `(L + w) / (n + 1)` apart from
that less half a kerf. One kerf is at the bend's middle. Wood between the
kerfs narrower than a kerf is refused (`the wood between the kerfs is
narrower than a kerf: …`), and so is a kerf past the board's end (`the
bend runs 72.2 mm past the end of the board`).

Each kerf is its tool's profile, continued straight up 1 mm above the
face and 1 mm past the board's sides, all extruded together and cut from
the board; their faces are named after the extrusion's curves
(`<feature>:side(c…)`, eight curve numbers a kerf). The preview's tool is
the kerfs.

**The layout as a query.**

| Query | Fields | Result |
|---|---|---|
| `kerf_cuts` | `uid` (a Kerf Cuts feature), or `preview: true` for the previewed `add_feature` or `edit_feature` | `uid`, `name`, `status` and `error` (not with `preview`), and from the last evaluation, also of one whose cut failed after the layout: `count`, `kerf_width` (at the face), `included_angle_deg`, `per_side_deg`, `spacing` and `wood_between` (null for one kerf), `centers` (from the end), `gap_at_target` (how open each kerf still is at the target), `outside_radius`, `inside_radius`, `angle_deg`, `arc_length`, `thickness`, `depth`, `board_length` and `warnings`. Refused: `preview` with no Kerf Cuts being previewed (`no Kerf Cuts feature is being previewed`), a `uid` that is no Kerf Cuts (`F2 is not a Kerf Cuts feature`) |

`{"query": "kerf_cuts", "uid": "F2"}`, `{"query": "kerf_cuts", "preview":
true}`. The layout is not kept in the result store.

**Slanted kerfs and helices.** `kerf_angle` ψ (an angle, left out = 0, from
0° to less than 90°) turns the kerfs from square to the board's edges
(ψ = 0) to slanted by ψ, so that the bent board winds as a helix instead
of a ring. It is used by the `radius_angle`, `radius` and `angle` choices
and ignored by the helix ones, which derive it. `hand` (`right`, default, or
`left`) is the helix's hand, ignored at ψ = 0. With ψ > 0 the angle is not
capped at 360° (the turns must not overlap instead, see below). The
Width and Height choices describe a flat bend and refuse ψ > 0 (`Width and
Height describe a flat bend: set the kerf angle to 0 or describe the
helix`).

`specify_by` gains, for an In Longer Board bend (`turns` N required, `the kerf
cuts need their turns`; End to End takes no `turns`, it is ignored and the
bend is the board's length):

| `specify_by` | Gives | ψ |
|---|---|---|
| `helix_rise` | `radius`, `rise` P (mm a turn, along the helix's axis) | `atan(P / A)` |
| `helix_gap` | `radius`, `turn_gap` g (mm between one turn and the next) | `atan(g / A) + asin(b / √(A² + g²))` |
| `helix_height` | `radius`, `helix_height` H (mm, the whole helix) | solves `N·A·tan ψ + b·cos ψ = H` |

with θ = 2π·`turns`.

The values, `R_o` the outside radius, `A = 2π·R_o`, `N = θ / 2π`, `b` the
board's width on the face (square to its length):

| Quantity | Formula |
|---|---|
| rise per turn P | `A·tan ψ` |
| gap between turns g | `P − b / cos ψ` |
| height H | `N·P + b·cos ψ` |
| board length used (on the centre line) | `R_o·θ / cos ψ` |
| edge offset e | `(b / 2)·tan ψ` |

Distance is measured along the board's centre line. `spacing`, `wood_between`
and `arc_length` are square to the kerfs (where the board bends), `centers`
along the centre line (`positions[i] / cos ψ`). The turns must not overlap
when the angle is over 360° (`the helix's turns overlap by 40.2 mm: at this
radius it needs a rise of at least 100.6 mm per turn (a kerf angle of at
least 6.1°)`; `the board is wider than the helix's circumference (…
mm): a helix this tight cannot pass one turn`). Also refused: `the kerf cuts'
kerf angle must be from 0° to less than 90°`, `no helix of this radius has
that gap: the board is too wide for it`, `a helix is at least as high as the
board is wide (… mm)`, `no helix of this radius and turns is … mm high`,
`too few turns to give a height: give a rise or a kerf angle instead`, and
End to End `the board is too short to wind … mm high`.

**The board's ends.** Each kerf's footprint on the centre line
(`c ± w / (2·cos ψ)`) must lie on the board (`the bend runs 10.0 mm past the
end of the board`; at ψ = 0 the check there always was). A slanted kerf whose
corner on a long edge (`c ± (w / (2·cos ψ) + e)`) passes an end cuts out
through the end face: the feature still cuts and warns (`the first kerf runs
10.0 mm out through the end of the board: trim the end or move the bend in`,
and `the last kerf runs … mm out through the far end of the board: …`).
End to End the whole board's centre line is the bend.

**The `kerf_cuts` query, slanted.** Only when ψ > 0 (at ψ = 0 the answer is
exactly the one above): `kerf_angle_deg`, `hand`, `positions` (each kerf's
distance from the end square to the kerfs), `edge_offset`, and with a helix
`rise`, `turn_gap`, `helix_height`, `turns` and `board_length_used`.

Code: `core/model/src/features/kerf_cuts.rs` (`layout.rs`, `profile.rs`),
`core/model-commands/src/document/kerf_cuts.rs`, `core/model-api/src/kerf_cuts.rs`.
Tests: `layout.rs` and `profile.rs` (blocklayer's worked examples, vendor
bits, the refusals), `core/model-tests/features-solid/src/kerf_cuts_tests.rs`
(mock kernel), `tools/cli/tests/kerf_cuts.json` (ctest `cli.kerf_cuts`,
OCCT: analytic volumes of the example and a 90° V-fold).

## Dogbone: `dogbone`

```json
{"type": "dogbone", "body": "F1.b0", "edges": ["E{F2:side0|F2:side1}"],
 "faces": ["F2:bottom"], "diameter": "6.35 mm", "extra": "0.1 mm",
 "dogbone_type": "along_side", "axis": [0, 0, 1]}
```

Relief cuts at a body's inside corners, so that a router bit of the
tool's diameter clears the sharp corner a square part fits into. For each
inside (concave) corner edge it takes, a cylinder of the tool's diameter
runs along the whole edge, parallel to it, placed so that its circle
passes `extra` beyond the sharp corner, and is cut from the body; the
body keeps its id, and its faces keep their names.

- `edges`: inside corner edges, taken whatever their direction. Each must
  be straight and an inside corner: an edge that is not fails the feature
  with the reason (`edge E{F1:side0|F1:side1} is not an inside (concave)
  corner`, `edge E{F4:side0|F4:top} is not straight`).
- `faces`: of each face, its edges that are straight inside corners
  parallel to the tool axis (a pocket's wall: its two corners); of a
  planar face across the axis (a pocket's floor, a top face), every such
  edge of the body that ends on the face.
- Neither `edges` nor `faces`: every straight inside corner edge of the
  body parallel to the tool axis. Picks that give no corner fail (`the
  body has no inside corner along the tool axis`).
- `diameter` (> 0, default 6.35 mm) and `extra` (>= 0, default 0.1 mm):
  value slots `diameter` and `extra`; without them the defaults.
- `dogbone_type`: `diagonal` (the default) puts the cylinder's centre on
  the corner's bisector, `diameter / 2 - extra` from the corner;
  `along_side` (a T-bone) keeps it `diameter / 2` off one face of the
  corner and moves it `extra` beyond the corner along that face, so that
  it notches only the other face: the picked face (in `faces`) the edge
  came from, otherwise the longer of the corner's two faces (the one that
  reaches farther from the edge).
- `axis`: the router bit's axis in the component's coordinates (any
  length, not zero), `[0, 0, 1]` by default; it chooses the corners of
  `faces` and of the body.
- `cutter`: the tool the diameter was taken from, for the panel only
  ([a feature's cutter](#a-features-cutter)).

The reliefs' faces are named `<feature>:dogbone(<edge>)` along each
cylinder and `dogbone_start(<edge>)`, `dogbone_end(<edge>)` at its ends,
`<edge>` the corner's edge name (`Kernel::dogbone_tool`). The preview's
tool is the cylinders; the timeline shows the picked edges and faces
([Feature inputs](core.md#feature-inputs)). A mesh body is refused as in
the other surface operations.

Code: `core/model/src/features/dogbone.rs`, `geometry/src/dogbone.cpp`
(the corners: each edge's faces' outward normals across it, an inside
corner told by a point beside the edge inside the material). Tests:
`core/model-tests/features-solid/src/dogbone_tests.rs` (mock kernel),
`tools/cli/tests/dogbone.json` (ctest `cli.dogbone`, OCCT: a pocket's
four corners in a block, analytic volumes of both types), the UI tests
`tools/ui-dogbone-test.sh`.

## Cut sheets

A cut sheet (`core/model/src/drawing/cut_sheet_def.rs`,
`core/model-drawing/src/cut_sheet.rs`, `core/model-api/src/cut_sheets.rs`)
is a drawing of its own kind in a Drawings folder: it collects flat parts
at 1:1 on a sheet of material and writes their outlines as DXF or SVG for
cutting (a laser, a water jet, a plasma cutter), or a plasma torch's
program ([below](#cutting-a-cut-sheet-with-a-plasma-torch)). It has no
title block, frame, scale, dimensions, hole table, hidden or tangent
lines: only the edges to cut. It is kept with the design's drawings
(`drawings` lists it with `"kind": "cut_sheet"`, the others `"drawing"`),
is copied and deleted with its component as they are, and follows the
model: its outlines are worked out whenever they are asked for.

| Command | Fields | Result |
|---|---|---|
| `add_cut_sheet` | `component` (uid or name; the root when left out), `name` (the next free `CutSheet<n>`), `width`, `height` (the material; 600 × 300 mm), `grain` (`width`, the default, or `height`: which way the material's grain runs), `offcut` (`{"sketch", "region"}`: a closed sketch profile the sheet is cut from; `width` and `height` are then the further sheets'), `bodies` (parts to start with, below), `count` (1), `flat` (the bodies' Flat Patterns, [below](#flat-pattern-parts-marks-and-tears)), `kerf` (0 to 10 mm, 0 for none; null or left out: From Rules, [below](#kerf-compensation-on-cut-sheets)), `nest` (place the parts by [`nest_cut_sheet`](sheet-metal.md#nest_cut_sheet)'s nesting, those that do not fit on further cut sheets), `gap`, `edge` and `sheets` (as `nest_cut_sheet`'s), `cutting` (the plasma torch's settings, each field left out its default) | `drawing`, `name`, `component`, `parts` (their ids), `sheets` (as `nest_cut_sheet`'s), `warnings`; undo step `Add CutSheet1` |
| `edit_cut_sheet` | `drawing`, `name`, `width`, `height`, `grain`, `offcut` (null: a whole sheet), `kerf` (0: none; null: From Rules), `cutting` (the torch's settings that change; the others stay) | undo step `Rename CutSheet1` or `Edit CutSheet1` |
| `add_cut_sheet_parts` | `drawing`, `bodies`, `face` (a planar face of the one body given; its largest when left out), `count` (1 to 1000), `at` (where the first one's middle goes; each in a free place of the sheet when left out, the highest, then leftmost, 5 mm between the cuts, beside the sheet when none is left), `flat`, `marks` | `parts`, `warnings`; undo step `Add component 3 to CutSheet1` or `Add 4 components to CutSheet1` |
| `edit_cut_sheet_part` | `drawing`, `part`, `place` or `move` (`[dx, dy]`), `rotation` (degrees) or `turn` (degrees more: 90 a quarter turn left, -90 right), `face` (null: the largest), `marks` (in place of the part's), `grain` (`length`, `width` or `free`; null: a BUILD panel's own, else free) | undo step `Move component 3 of CutSheet1`, `Turn component 3 of CutSheet1` or `Edit component 3 of CutSheet1` |
| `delete_cut_sheet_parts` | `drawing`, `parts` (ids) | `deleted`; undo step `Delete component 3 of CutSheet1` or `Delete 2 components of CutSheet1` |
| `export_cut_sheet` | `drawing`, `path`, `format` (`dxf` or `svg`; from the extension when left out), `labels` (false), `units` (a DXF file's length unit; the design's when left out, [DXF units](import-export.md#the-length-unit-of-dxf-files)) | `path`, `format`, `parts` (written), `outer`, `inner` (loops written), `labels`, `width`, `height`, `units` (a DXF file's unit; null for SVG), `bends`, `kerf`, `kerf_from_rules`, `kerf_notes`, `warnings` |
| `post_cut_sheet` | `drawing`, `path`, `cutting` and `kerf` in place of the cut sheet's (nothing kept) | the `cut_sheet_cutting` answer without the paths, with `path` and `lines`; writes the plasma program ([below](#cutting-a-cut-sheet-with-a-plasma-torch)); no undo step |

| Query | Fields | Result |
|---|---|---|
| `cut_sheet` | `drawing`, `geometry` (true) | the cut sheet and its parts ([below](#the-cut_sheet-query)) |
| `cut_sheet_cutting` | `drawing`, `cutting` and `kerf` to try in place of the cut sheet's (nothing kept), `geometry` (true) | the plasma torch's cutting paths and what keeps the sheet from being cut ([below](#cutting-a-cut-sheet-with-a-plasma-torch)) |

Classes: the commands but `export_cut_sheet` and `post_cut_sheet` and the
queries are the model's; `export_cut_sheet` and `post_cut_sheet` write a
file (`classes.rs`). MCP's `model_export` takes `cut_sheet` (and
`labels`) to write one as DXF or SVG.

```json
[{"cmd": "add_cut_sheet", "width": 600, "height": 300,
  "bodies": ["Rib 3", "Spar"], "count": 2},
 {"cmd": "edit_cut_sheet_part", "drawing": "CutSheet1", "part": 2, "turn": 90},
 {"cmd": "export_cut_sheet", "drawing": "CutSheet1", "path": "ribs.dxf", "labels": true}]
```

### Cut sheet parts

A **part** is a body seen along the normal of one of its planar faces,
from outside the body: its largest planar face unless one is chosen (of
faces as large, the one facing up most: +Z, then +Y, then +X). Its
outline is the body's silhouette along that normal: the outer boundary
of its whole extent and the holes and cut-outs that go through it, so a
through hole is one inner loop however many faces its wall has, and a
blind hole or a pocket is none. Each part has an id (from 1, unique on
the cut sheet), a `place`, where the middle of its outline's box lies on
the sheet (millimetres from the sheet's lower left corner), and a
`rotation` about that middle (degrees counter-clockwise), so a part that
grows or shrinks stays where it was put. A count adds that many parts
(2 × Rib 3: two parts of the same body). Parts are moved and turned by
hand, or nested by `nest_cut_sheet` ([Cut sheets: kerf compensation and
nesting](sheet-metal.md#nest_cut_sheet)). A part
whose body (or the occurrence placing it) is gone stays on the sheet,
marked as missing; one whose face is gone or not planar says why. A part,
its face and the sketches marked on it follow the model as a drawing's
picks do: an occurrence moved to another parent, a component copied with
its cut sheet, replaced, saved as a design with a link in its place, or
its history discarded.

A body in `bodies` is its uid or name (`"F2.b0"`, `"Rib 3"`), or
`{"body", "occurrence", "count", "grain"}` with the occurrence that places
it (a path from the cut sheet's component, `"O2/O5"`; left out, wherever it
is shown), its own count (the command's `count` when left out) and its
grain (as `edit_cut_sheet_part`'s). Refused:
a body without a planar face (`Body1 has no planar face to lie on`), a
face that is not a planar face of its body, a body that shows nothing
along the face's normal, a face with several bodies, a count of 0 or over
1000, a material of no size or over 100 m, a kerf outside 0 to 10 mm
(`the kerf must be from 0 to 10 mm, got 12`), and a cut sheet's views,
sheets, notes, templates or revisions (`CutSheet1 is a cut sheet: it
holds parts only, on one sheet`).

The generic drawing commands work on a cut sheet's parts as on views:
`edit_drawing_view` with `place`, `move` or `rotation` (any other field
is refused), `delete_drawing_view`, `edit_drawing` (its name),
`delete_drawing`; `add_drawing_view` is refused. `export_drawing` with
the cut sheet as `drawing` writes it as `export_cut_sheet` does, without
labels.

**Warnings** (the query's and the commands' `warnings`): `component 2
(Rib 3) overlaps component 3 (Rib 3)` (their material overlaps; touching is
no overlap, nor a part inside another's hole), `component 4 (Rib 5) leaves
the sheet`, `component 5 (F9.b0) is missing: the body F9.b0 is gone`, and
`component 6 (Body2): …` for a part that cannot be worked out.

### Flat Pattern parts, marks and tears

- **Flat Pattern parts.** `add_cut_sheet` and `add_cut_sheet_parts` take
  `"flat": true`: each body's part is then its Flat Pattern instead of a
  face's silhouette (`flat` in the file's part and in the queries): its
  developed blank from the body's own Flat Pattern settings and side, its
  outline (each region's exterior and holes, pieces of one line or circle
  joined again) as cut edges on `CUT_OUTER` and `CUT_INNER`, and its
  bends' centre lines on `BEND_UP` and `BEND_DOWN` as the Flat Pattern's
  DXF has them (in the SVG, layers of open paths). A flat part takes no
  `face` (refused in `add_cut_sheet_parts` and `edit_cut_sheet_part`).
  Adding a body whose pattern cannot be developed is refused with the
  reason; a flat part whose body is gone or whose pattern cannot be
  developed stays on the sheet with a warning (`component 2 (Body1): ...`), as
  a missing part does. `export_cut_sheet` answers `bends` too. Example:
  [Bill of Materials kinds and the Sheet Metal
  list](drawing-annotations.md#bills-of-materials).
- **Marks.** A part takes `marks` (`add_cut_sheet_parts` with the parts,
  `edit_cut_sheet_part` in place of the part's):
  `[{"sketch":"F9","kind":"engrave"}]`, `kind` `engrave` or `score`. Each
  sketch's curves and text outlines (construction curves left out) are
  laid on the part along the face it is seen along (on a Flat Pattern
  part, in its fixed panel's plane, mirrored for a back view) and placed
  with it; `export_cut_sheet` writes them on the part's profile's engrave
  and score layers and as SVG layers. A Flat Pattern part's bend lines
  take its profile's bend layers, and a kerf bend's slits are cut on
  `CUT_INNER` in place of its line; the layers of each profile are in
  [Marks, profile layers and Flat Pack
  editing](sheet-metal.md#marks-and-profile-layers).
- **Tears.** A Tear bend relief's slit (the type `slit`) is one cut line.
  A flat part's outline (`flat_dxf::outline_loops`) is closed across each
  slit's mouth: the slit's sides and its 0.00001 mm bottom are left out,
  the outline runs on across the mouth, and a loop with a curve that is no
  line or circle is closed so too. Each tear is an open cut line of the
  part (`PartView::own_marks`, after a kerf bend's slits; `tears` counts
  them), cut once: on the inner cut layer of `export_cut_sheet`'s DXF.
  Only a notch the relief's clearance wide is a tear
  (`flat_tears::notches`): Rectangular and Round bend reliefs, corner
  reliefs and Legacy Tear Slot reliefs are cut as their outlines are. A
  Flat Pattern view draws tears too ([Tear slits in Flat Pattern
  views](#tear-slits-in-flat-pattern-views)).

### Kerf compensation on cut sheets

The **kerf** is the width the cut takes away. A cut sheet has its own, one
value for every part, or takes it **From Rules**: each part is then cut with
the `kerf` of its own body's [Sheet Rules](sheet-metal.md#sheet-process-profiles).
`add_cut_sheet` without `kerf` (or with null) and `edit_cut_sheet` with
`"kerf": null` choose From Rules; a number or an expression is the sheet's
own, 0 for none. A cut sheet saved without From Rules keeps its number, or
none, and its files stay as they were. The files, the plasma program, the
nesting and the queries take each part's kerf from one place
(`cut_sheets/kerf.rs`, `part_kerf`).

The queries of a cut sheet, `cut_sheet_cutting` and `export_cut_sheet` answer
`kerf` (the one kerf of all parts, mm; null when they differ),
`kerf_from_rules` and `kerf_notes`, what there is to know about it, each
`{"kind", "message", "parts"}`:

| `kind` | When |
|---|---|
| `different` | From Rules, and the parts' rules have different kerfs: each is cut with its own, but one cut has one width |
| `not_set` | From Rules, and a part's rules set no kerf (0): it is written without compensation, and the plasma program is refused with the note's words |
| `no_rules` | From Rules, and a part has no Sheet Rules (a plate cut as a face, a plate of Flat Pack): the same |
| `not_the_rules` | the sheet's own kerf is not the one in its parts' rules |

`export_cut_sheet` and the plasma torch's paths move each
loop's path half the kerf away from the material, outer loops out and
holes in (`cut_sheet::kerf_compensated`): each piece moved along its
normals, a line as a line and an arc as an arc about its centre, its
radius grown or shrunk by half the kerf (so a circle stays a circle for
the DXF, the SVG and the program's `G2` and `G3`); polylines, B-splines
and an arc curving into the material no wider than half the kerf as the
lines of their points (within their deflection); where two lines meet
the corner is mitred, a mitre longer than four times the offset
bevelled; where an arc meets another piece at a corner the path turns
about the corner outside it on an arc of half the kerf, or both end where
they cross inside it. So the beam leaves each part at its size.

**Slits no wider than the kerf.** A slit (two parallel sides
and round ends) no wider than the kerf is cut in one pass: moved half the
kerf in, its two sides would fall on each other. `export_cut_sheet` writes
each such slit once, as its centre line from the centre of one round end to
the other's, on `CUT_INNER` in the DXF and in the `SLITS` layer of the SVG,
as a kerf bend's slits are. One that runs out of the part goes to the part's
edge, and the outline is closed across its mouth. A wider slit is a hole (or
a notch of the outline) and compensated. The answer's `slits` counts the
lines (`cut_sheet::narrow_slits`,
`core/model-drawing/src/cut_sheet/slits.rs`; ctest
`cli.living_hinge_cut_sheet`).

### The `cut_sheet` query

`cut_sheet` (`drawing`, `geometry` (true)) gives `drawing`, `name`,
`component`, `component_name`, `kind`, `width`, `height` (of the material,
an offcut's box), `warnings`, `kerf`, `kerf_from_rules` and `kerf_notes`
([above](#kerf-compensation-on-cut-sheets)), `grain`, `offcut` and
`sheet_size` (with an offcut: the further sheets' size), `spacing` and
`edge` (as it was asked to be nested; left out when never given),
`expressions` (the lengths of `width`, `height`, `kerf`, `spacing` and
`edge` that are expressions, as typed), `used` (how much of the material
the parts cover, 0 to 1), `nested` (whether it is known what the layout was
nested with), `out_of_date` (why it is out of date, in words;
[below](#a-cut-sheets-lengths)), `counts` (each body, occurrence and face once: `body`, `name`, `face`,
`occurrence`, `count`, `parts`) and `parts`: `id`, `body`, `body_name`,
`occurrence`, `face` (the face it is seen along), `own_face` (chosen
rather than the largest), `faces` (the body's planar faces with their
`area`, mm²), `place`, `rotation`, `grain`, `kerf` (mm) and `size` (its outline's box
before it is turned), `box` (on the sheet; a 30 mm box about its place when it is not
worked out), `outer` and `inner` (its loops), `missing`, `error`,
`off_sheet`, `overlaps` (the parts it overlaps), a flat part's `flat` and
`bends` (their count), and with `geometry`:

- `loops` on the sheet: `{"outer", "pieces"}`, the pieces end to end with
  the material on their left (outer boundaries counter-clockwise, inner
  loops clockwise): `{"line": [a, b]}`, `{"arc": {"center", "radius",
  "start", "sweep"}}` (radians; a positive sweep counter-clockwise, a
  whole circle ±2 pi), `{"polyline": points}`, `{"spline": {"degree",
  "knots", "poles", "weights"}}` (from the piece's start to its end;
  `weights` empty when not rational);
- `splines`: the B-splines of its outline on the sheet, as the pieces'
  `spline`;
- a flat part's `bend_lines` (`[{"line": [a, b], "up"}]` on the sheet);
- `cut_lines` (`[{"line": [a, b], "length"}]` on the sheet: a kerf bend's
  slits, the tears and straight Cut marks).

The `drawing` query of a cut sheet draws it for the application: its
`kind` (`cut_sheet`), one sheet of the material's `width` and `height`
whose `views` are the parts (`type` `part`, `id`, `place`, `rotation`,
`label` (the body's name), `box`, `broken` and `error` when it is not
worked out, and the query's fields of a part), its `warnings`, the
material's, the kerf's and the nesting's fields of the `cut_sheet` query,
the torch's settings as `cutting`, and with `geometry` its `groups`: a
`view` group `part-<id>` of each part's outline (pen `thick`) and a
`view-label` group of its name. With `cutting_paths` (false) it adds the
[cutting paths](#cutting-a-cut-sheet-with-a-plasma-torch).

### A cut sheet's lengths

`width`, `height`, `kerf`, `gap` and `edge` are numbers of mm or
expressions of the design's parameters (`"stock"`, `"tool + 2 mm"`), kept as
given and worked out whenever they are used. They are listed by
[`parameter_uses`](parameters.md#where-used-of-a-parameter) as `the cut sheet CutSheet1`, follow a
parameter's change and its new name, and refuse to have it deleted
(`parameter stock is used by the cut sheet CutSheet1`), as the values of
CAM do.

Nothing moves by itself. A nested cut sheet keeps what it was nested with
(`nested` in the file: the material's box, the spacing, the edge clearance,
each part's size and kerf), and `out_of_date` says what is another size
since: `The sheet's size has changed since its components were nested.`,
`The spacing has changed since the components were nested.`, `A component
has another size than when it was nested.`, `The kerf has changed since the
components were nested.` `nest_cut_sheet` with the `drawing` alone nests it
again with its lengths as they are now. An older layout
was kept without this: `nested` is false and it is never out of date until
it is nested again.

The file has the new fields (`kerf_from_rules`, `spacing`, `edge`, `grain`,
`offcut`, `nested`) only when they are used.

### How a cut sheet part is worked out

Its body where its occurrence places it in the cut sheet's component; the
face's plane (`Kernel::faces`, `Kernel::face_plane`); the kernel's
projection along the face's normal, sharp, tangent and silhouette edges,
visible and hidden alike (`Kernel::project_view`; along the normal the
walls are seen edge-on, where the hidden-line removal may call a disc's
or a ring's rims hidden); then, in Rust
(`mitcad_model_drawing::cut_sheet::silhouette`), the lines are split
where they cross or end on each other, the regions they bound are asked
once each whether the body lies behind them (a line of sight across the
body, `Kernel::segments_crossings`), and the lines with material on one
side only are followed into loops, pieces of one line or circle joined
again. The result is kept in the document's drawing cache by the body's
shape version, its placement and the face chosen. Overlaps and parts off
the sheet are found on the loops flattened (arcs in steps of 2°).

**B-splines.** The kernel's projection gives a B-spline or Bézier edge as
its B-spline (its degree, full knot vector, poles and weights, cut to the
edge's range), and another curve that is no line or circle (an ellipse,
an offset curve, ...) as a B-spline within 1e-6 mm, each with a polyline
of it within the view's deflection (`ViewCurve::Spline`; drawings draw,
cut and pick that polyline). A cut sheet keeps such a curve as the curve
it is: split where other lines meet it and joined again (the crossings
and ends found on the curve itself), turned and moved by its poles, and
cut to a part of its range by knot insertion
(`mitcad_model_drawing::bspline`). Lines and arcs of a polyline stay a
polyline.

### Cut sheet files in DXF and SVG

- **DXF** (R2000, 1:1, in the design's length unit unless `units` names
  another): outer boundaries on the layer `CUT_OUTER`, inner loops on
  `CUT_INNER` (the Flat Pattern's names, *DXF export* of Sheet-metal),
  lines as `LINE`, arcs as `ARC`, whole circles as `CIRCLE`, B-splines as
  `SPLINE`s with their own degree, knots, control points and weights
  (weights only when they differ), a polyline (from the polygonal
  projection) as a `SPLINE` of degree 1 through its points; with `labels`
  each part's name as `TEXT` on `LABEL` at the middle of its box (5 mm
  high, smaller on small parts).
- **SVG** (the material's size in millimetres, `viewBox` in millimetres,
  y down from the top): a layer (`<g id="CUT_OUTER">`, `inkscape:label`)
  of the outer boundaries (red) and one of the inner loops (`CUT_INNER`,
  blue), each loop one closed `<path>` (`data-part` its part's id) of
  lines (`L`), arcs (`A`) and, for a non-rational B-spline of degree 3 or
  less, its Bézier pieces as cubic Béziers (`C`, exactly; a quadratic
  raised to a cubic, degree 1 as lines); a rational B-spline or one of a
  higher degree as lines within 0.0001 mm (`cut_sheet::SVG_DEFLECTION`);
  with `labels` a layer `LABEL` of the names as `<text>`.
- A part that cannot be worked out is left out (a warning says why); a
  cut sheet with no part to write is refused.

### Cutting a cut sheet with a plasma torch

Sheet-metal Flat Patterns nested on a cut sheet and cut with a plasma
torch on a grbl 1.1 controller (`docs/cam.md`, *Sheet cutting*, says why
this cutter and controller). Code:
`core/model-api/src/cut_sheets/cutting.rs`, `core/cam/src/sheet_cut.rs`.

With `"flat": true`, `"nest": true` and each body's `count`,
`add_cut_sheet` lays sheet-metal parts with their copies out at once, on
further cut sheets of the same size when one does not hold them:

```json
{"cmd": "add_cut_sheet", "flat": true, "width": 2500, "height": 1250,
 "kerf": 1.5, "nest": true, "gap": 6,
 "bodies": [{"body": "F3.b0", "count": 2}, {"body": "F6.b0", "count": 1}]}
```

**The torch's settings** are kept with the cut sheet (`cutting` in the
file; the defaults when left out) and given by the `drawing` query of a
cut sheet as `cutting`: `feed` (mm/min, 2000), `pierce_height` (mm, 3.8),
`pierce_delay` (s, 0.5), `cut_height` (mm, 1.5), `travel_height` (mm,
10), `lead_in` (the longest lead-in, mm, 4), `units` (`millimetres` or
`inches`) and `line_numbers` (false). `add_cut_sheet` takes `cutting`
(each field left out its default); `edit_cut_sheet` takes `cutting` with
the fields that change (the others stay), one undo step `Edit CutSheet1`.
Refused in words: a feed of 0 or over 100000 mm/min, a cut height of 0 or
less, a pierce height below the cut height, a travel height not above the
pierce height or over 1000 mm, a pierce delay outside 0 to 60 s, a lead-in
outside 0 to 100 mm (`The pierce height must not be below the cut
height.`), and an unknown field.

**The cutting paths** (`cut_sheet_cutting`): each part's loops where it
lies on the sheet, moved half the kerf away from the material once
([kerf compensation](#kerf-compensation-on-cut-sheets)), each a closed loop of lines
and arcs, put in order by `mitcad_cam::sheet_cut::plan`: a loop only
after every loop inside it (a part's holes before its outer boundary; a
part lying in another part's hole, hole and all, before that hole), and
of the loops that may be cut the one nearest the torch, a loop of the
part being cut first. Each is cut with the part on the torch's right
(outer boundaries clockwise, holes counter-clockwise). The torch pierces
in the scrap off the middle of the loop's edge nearest to it (an arc's
middle, a whole circle's point opposite its start), along the edge's
normal, `lead_in` away or half the way to the next path the normal meets
or to the sheet's edge when that is nearer (a small hole is pierced in
its middle), and runs straight onto the loop. Bend lines and engraved and
scored marks are never cut.

The answer: `drawing`, `name`, `ready` (no problem), `problems`
(`{"message", "parts"}`: what keeps the sheet from being cut, in words
without names, ids or coordinates, and the parts it concerns), `process`
(`plasma`), `controller` (`grbl 1.1`), `settings`, `kerf`,
`kerf_from_rules` and `kerf_notes` ([kerf compensation](#kerf-compensation-on-cut-sheets)), `cuts`
(`order` from 1, `part`, `outer`, `pierce`, `start` (where the lead-in
meets the loop), `lead_in` and `length` (mm; an arc's length along it),
`arcs` (how many of its edges are cut as arcs, `G2`/`G3`; a whole circle
two), with `geometry` the `path` from `start` round to `start` in the
direction cut, its arcs as points along them), `pierces`, `holes`,
`cut_length` (the loops and lead-ins, mm), `travel_length` (the moves
with the arc off from the work zero and back, mm), `arc_time` (s: the cuts
at the feed and the pierce delays; the moves across depend on the
machine) and `left_out` (`bend_lines`, `marks`). The problems:

| Problem | When |
|---|---|
| `Two components overlap: move them apart.` | the parts' material overlaps (the layout's warning) |
| `Two components lie closer together than the kerf: leave more room between them.` | the parts' paths, moved half the kerf out, overlap |
| `A component reaches past the edge of the sheet: move it onto the sheet or make the material larger.` | a part leaves the sheet |
| `A component has a hole or notch narrower than the kerf: the torch cannot cut it to size. Make it wider or the kerf smaller.` | a point of a path comes nearer than half the kerf to an edge of its part (its lines and arcs measured exactly) |
| `A component's body is gone: …`, `A component's outline cannot be worked out: …`, `A component has no outline to cut.` | a part that is not worked out |
| `A component has a kerf bend's slits, which a plasma torch cannot cut: …` | a Flat Pattern part with a kerf bend |
| `A component has a Tear bend relief's slits, which a plasma torch cannot cut: export the cut sheet as DXF for a laser instead, or choose a Rectangular or Round relief.` | a Flat Pattern part with a Tear bend relief |
| `No kerf is set in the Sheet Rules of a component: …`, `A component has no Sheet Rules to take the kerf from: …` | From Rules, and the rules give none ([kerf compensation](#kerf-compensation-on-cut-sheets)) |
| `The cut sheet has no component to cut: …` | no part |
| the settings' refusals | settings out of range |

The `drawing` query takes `cutting_paths` (false): a cut sheet's answer
then has `cutting_paths` (the query's answer without the paths) and,
with `geometry`, a group of class `cut-path` (id `cut-paths`) over the
parts: each move across from the work zero, between loops and back as a
`hidden` line, each lead-in and loop `thin`, each pierce point a circle
of 0.6 mm with its place in the order beside it.

**The program** (`post_cut_sheet`; class file IO, no undo step): refused
while there is a problem (`The cut sheet cannot be cut yet. Two
components overlap: move them apart.`), else written as grbl 1.1's G-code
by `sheet_cut::post_grbl_plasma` (`docs/cam.md`, *Sheet cutting*): lines
as `G1`, arcs as `G2` and `G3` with their centres as `I` and `J`.

```json
[{"query": "cut_sheet_cutting", "drawing": "CutSheet1", "geometry": false},
 {"cmd": "edit_cut_sheet", "drawing": "CutSheet1", "cutting": {"feed": 3000}},
 {"cmd": "post_cut_sheet", "drawing": "CutSheet1", "path": "sheet.nc"}]
```

Code: `core/model/src/drawing/cut_sheet_def.rs`,
`core/model-drawing/src/cut_sheet.rs` (`silhouette`, `kerf_compensated`,
`PartView::tears`), `core/model-drawing/src/bspline.rs`,
`core/model-api/src/cut_sheets.rs` (`flat_part_view`),
`core/model-api/src/cut_sheets/kerf.rs` (a part's kerf and the notes),
`core/model-api/src/cut_sheets/packing.rs` (the material, the nesting, what
is out of date),
`core/model-api/src/cut_sheets/cutting.rs`, `core/cam/src/sheet_cut.rs`,
`flat_dxf::outline_loops`, `flat_tears::collapsed`
(`core/model/src/sheet/`).

Tests: `core/model-drawing/src/cut_sheet_tests.rs` (a plate with two
holes and a slot seen with its edges twice and a seam: one outer loop and
three inner within 1e-6 mm; a blind hole; placing and turning; overlaps,
touching and nesting; the DXF and SVG read back with their layers and
sizes; a polyline as a spline; B-splines cut, turned and as Béziers; a
plate whose top is a cubic B-spline split by a seam: one spline again
with its degree, knots and control points within 1e-6 mm, read back from
the DXF as a `SPLINE` and written in the SVG as a cubic Bézier; the
spline turned with its part); `core/model-drawing/src/cut_sheet.rs`
(`kerf_tests`: arcs moved as arcs, corners at arcs);
`core/model-tests/drawing/src/cut_sheet_tests.rs` (the commands and
queries on the mock kernel: a part added with a count, a parameter
change, a deleted body marked missing, overlaps and parts off the sheet,
the generic drawing commands, undo, the design file, the files written
and read back); `tools/cli/tests/cut_sheet.json` (`cli.cut_sheet`: a
plate with two holes and a slot through OCCT, and a plate whose top is a
B-spline of degree 2, its control points on the sheet);
`flat_tears_tests.rs` (the cut sheet's outline of lines and of a loop
with a curve, a wider notch kept); `cli.sheet_tear_relief_outputs` (the
Flange of `cli.sheet_tear_relief_flange`: a cut sheet part of one outer
loop of 8 pieces and two cut lines 5.00001 long, the plasma problem, a
Flat Pattern view with two tears; Rectangular reliefs none);
`core/model-tests/sheet/src/cut_sheet_cutting_tests.rs` (mock kernel: two
sheet-metal parts, one twice, nested 6 mm apart with a kerf of 1.5; each
path the part's box grown by 0.75; the program's torch switched per
loop, its notes and units; an overlap, parts closer than the kerf and a
part off the sheet said in words with their parts and the program
refused, nested again and written; the settings kept, changed field by
field, refused in words and undone; the paths drawn over the sheet);
`tools/cli/tests/cut_sheet_cutting.json` (`cli.cut_sheet_cutting`, OCCT:
an L with a hole and a bend twice and a plate with a hole, each hole
before its outer boundary, two bend lines left out, the program written;
a kerf wider than the L's hole refused for those two parts);
`core/cam/src/sheet_cut.rs` and `core/cam/tests/sim/sheet_cut_sim.rs`
(`docs/cam.md`); `tools/ui-drawings-test.sh` (New Drawing › Cut Sheet,
two bodies added, DXF written); `tools/ui-nest-flat-patterns-test.sh`
(the dialogs, `app/COMMANDS.md`).

## Tear slits in Flat Pattern views

A Tear bend relief's slit (the type `slit`, "Tear bend relief, and
Contour Flange's sizes in the view") is one cut line in every output of a
Flat Pattern, as in its `tears` and its DXF; the Flat Pattern's `regions`
and `area` keep the slit's notch as the body has it. On a cut sheet it is
a cut line ([Flat Pattern parts, marks and
tears](#flat-pattern-parts-marks-and-tears)).

A Flat Pattern drawing view leaves out the projected edges of each slit's
notch, visible and hidden: an edge all inside the slit (its bottom, its
shorter side, the thickness's edges seen end on) and the part of a side
that runs on past the mouth between the mouth and the bottom
(`drawing_flat::with_tears`, within 0.000001 mm of the slit's band). The
tear's line is drawn in their place as a visible edge, cut by a detail's
circle and breaks as the view's edges are. The `drawing` query's
`flat_pattern` adds `tears` (`[{"line": [a, b], "length"}]`, its ends on
the sheet, its length in model mm). Only a notch the clearance wide is a
tear (`flat_tears::notches`); other reliefs are drawn as their edges are.

Code: `tear_lines`, `with_tears`, `flat_view_json`
(`core/model-api/src/drawing_flat.rs`), `flat_tears::collapsed`
(`core/model/src/sheet/`). Tests: `drawing_flat_tests.rs` (a view's notch
edges, visible and hidden, left out and one line drawn; other shapes'
edges, a Rectangular relief and a tear at the edge),
`cli.sheet_tear_relief_outputs` (a Flat Pattern view with two tears).

## Nest Parts

Parts of the design laid out on stock sheets for a CNC router: one layout
for the machine and for finding the parts on jobs of many stock sheets
(more than 50). The layout is kept with the design's CAM, each sheet gets
a milling setup of its own, and the job's PDF has a page per sheet. Parts
from several designs are collected in one job design first with Insert
Component or Choose Linked Parts… (`docs/cam.md`, "Nest Parts").

| Command | Fields | Result |
|---|---|---|
| `nest_parts` | `nest` (left out: a new nest, named `Nest <n>`; given: that nest laid out again, each field left out keeping the nest's), `name`, `parts`, `stocks`, `spacing` (6 mm), `edge` (10 mm), `thickness` (null or left out: the parts' most common, also when they change), each a number of mm or [an expression](#a-nests-lengths), `template` (a setup's id or name), `places` (fixed places, one per copy of each part, `{part, middle, rotation}`: the part's index, where the middle of the copy's outline box goes in mm from the first stock's lower left corner, its turn in degrees; nothing is packed and every copy lies on one sheet of the first stock, a rectangle; [] takes them away; left out, kept unless `parts` is given; Insert Sheet Parts' Keep Layout, [sheet-metal.md](sheet-metal.md#insert-sheet-parts-keep-layout)) | `{nest, thickness, sheets, used, setups, copies, issues, warnings}` (`used`: how much of each sheet its parts cover, 0 to 1); undo step `Nest Parts`. Refused: no part ("A nest needs a part."), no stock ("A nest needs a stock sheet or an offcut."), an unknown nest ("There is no such nest.") |
| `delete_nest` | `nest` | `{nest}`: the nest deleted with its sheets' setups; undo step `Delete Nest` |
| `export_nest_pdf` | `nest`, `path` | `{path, nest, pages, copies}`: the job's PDF ([below](#a-nests-job-pdf)); writes a file |

| Query | Fields | Result |
|---|---|---|
| `cam_nests` | | `{nests}`: each nest as kept (below) with `setups`: per sheet `{sheet, setup, setup_name}` (`setup` null when its setup was deleted), `lengths` (worked out, mm: `{stocks, spacing, edge, thickness}`, a stock as `[width, height]`, null for an offcut and for what cannot be worked out) and `out_of_date` (why its layout is out of date, in words; [below](#a-nests-lengths)) |

```json
{"cmd": "nest_parts",
 "parts": [{"body": "F2.b0", "occurrence": "O1", "count": 2, "grain": "length"},
           {"body": "F9.b0", "count": 6}],
 "stocks": [{"kind": "rectangle", "width": 2440, "height": 1220, "count": 4},
            {"kind": "rectangle", "width": 1220, "height": 610, "grain": "height"},
            {"kind": "offcut", "sketch": "F12", "region": "r{c1[c6,c2],…}"}],
 "spacing": 8, "edge": 10, "template": "Router"}
→ {"nest": 1, "thickness": 18, "sheets": ["S01", "S02"], "used": [0.82, 0.31],
   "setups": [4, 5],
   "copies": 8, "issues": [], "warnings": []}
{"cmd": "export_nest_pdf", "nest": 1, "path": "/jobs/kitchen.pdf"}
→ {"path": "/jobs/kitchen.pdf", "nest": 1, "pages": 2, "copies": 8}
```

### Parts and stock of a nest

A part is `{body, occurrence, count, face, grain}`: a body as the
occurrence from the root places it (left out for the root's bodies and a
component placed once), `count` copies (1), the planar face machined from
above (its largest when left out) and its grain: `length` (along the
longer side of its outline's box), `width` (the shorter side) or `free`;
left out, a BUILD panel's grain (its record's, else along its longer
side, as the Cut List has it), else free. Parts linked from other designs
and projects nest as the design's own: a job design collects them with
Insert Component (with `parts`, and `copy_into_project` for a file of
another project, "Linked parts of a design"), and each copy keeps its
linked body and occurrence as its source, named by its linked component;
saved and opened again, with the links followed, the nest is as it was.

A stock is `{"kind": "rectangle", width, height, count, grain}` (as many
as needed when `count` is left out) or `{"kind": "offcut", sketch,
region, grain}`, a sketch's closed profile without holes; `grain` is
`width` (the default) or `height`.

### A nest's layout

`nest_parts` works the layout out and keeps it as it is, one undo step:

- Each part is seen along its face as a cut sheet's part is (the body's
  silhouette along the face's normal), and its outer outline is packed:
  pockets and blind holes are machining of the blank, not cuts of the
  outline. Its thickness is its extent along the normal; it has one
  nominal thickness when a planar face faces up at its top and one down
  at its bottom (within 0.01 mm). The job has one thickness: `thickness`,
  else the parts' most common one.
- The packing (`mitcad_model_drawing::nesting::nest`, the one engine cut
  sheets are nested with too, [`nest_cut_sheet`](sheet-metal.md#nest_cut_sheet)):
  the parts largest
  first, each on the first sheet in use where it fits at its lowest,
  then leftmost place, `spacing` from every other part and `edge` from
  its stock's boundary, its material within the stock's contour (a
  concave offcut too). Offcuts are in use from the start, so they fill
  before new sheets are taken; a new sheet is the stock size left that
  the parts that follow fill best. A part with grain turns only so that
  its grain runs along its stock's; a free part takes any quarter turn.
  Stocks of both grains are packed one grain at a time, the offcuts'
  grain first. No part goes into another's hole: the router cuts the
  sheet's outlines in no set order, and what a cut hole held would be loose.
- In the application's job a nesting shows how far it has come and Cancel
  stops it; the design is then as it was.
- `issues` lists what is not placed, one entry per part and reason,
  `{part, name, copies, kind, message}`: `thickness` (another thickness
  than the job's), `no_nominal_thickness`, `fits_no_stock` (larger than
  every stock, with its grain and the edge clearance: "The component fits
  on none of the stock, with its grain and the edge clearance."),
  `no_stock_left` (the counted stock ran out) and `unreadable` (its body
  or outline cannot be worked out); `warnings` gives them in words.
- The sheets are `S01`, `S02`, … in the order taken (`S001` from 100
  sheets on); they lie side by side right of the design, their
  undersides at Z 0, each copy's body there with its machined face up.
  A copy's key is its sheet's id and its number on the sheet in reading
  order (`S03-7`).

### A nest's lengths

`spacing`, `edge`, `thickness` and a stock's `width` and `height` are numbers
of mm or expressions of the design's parameters, as a [cut sheet's
lengths](#a-cut-sheets-lengths) are: listed by `parameter_uses` as `the nest
Nest 1`, following a parameter's change and its new name, refusing to have it
deleted. A `thickness` left out is the parts' own whenever they are nested.

Nothing moves by itself: `out_of_date` in `cam_nests`, and in the `nest` of
its sheets' setups in `cam_setups` when there is a reason, says `A length the
components were nested with has changed.`, `A length of the nest cannot be worked
out any more.` or `A component has another size than when it was nested.`
`nest_parts` with the `nest` alone lays it out again. The layout keeps the
lengths it was worked out with (`lengths`) only when one is an expression.

### The setups of a nest's sheets

Each sheet has a milling setup named by the nest and the sheet's id
(`Nest 1 S03`, `nest` `{nest, sheet}` in `cam_setups`). Nested again, a
sheet's setup that is there keeps its operations, a new one copies
`template`'s machine, post settings and operations (none: a new setup's
defaults), and the setups of sheets the new layout does not have are
deleted. A nest setup's bodies are the copies on its sheet where the
layout places them and its stock is the sheet's box, as thick as the job
(its own `bodies` and `stock` are not used). An operation's face, edges,
sketch or point is picked on a part's source in the design; on the sheet
it machines every copy of that source there, and adds nothing on a sheet
without one, so that one operation suits every sheet. Generate, Simulate
and Post Process work on the setup as on any other; its work zero is the
stock's top corner at the lowest X and Y unless it is changed.

Picks on the copies are the application's: the view draws the copies of
the visible nest setups' sheets and a click on one picks its source's
face, edge or vertex with the source's occurrence, the input these
commands take (`app/COMMANDS.md`, "Nest Parts").

### Router Edge milling on nested copies

[Router Edge milling](#router-edge-milling) in a nest setup runs its
Router Edge's cut where each copy of the Router Edge's body lies on the
setup's sheet, as the other operations' picks do: the feature's centre
lines are moved from where the body's occurrence places it to each copy,
the copies in the sheet's order, each cut with its plunge and its
retract. On a sheet with no copy of that body the operation is refused in
words, `No part on this nest sheet has the Router Edge the operation
runs: its part is on other sheets.`, as no cut is left to run. Nesting
again moves the cut: the operation is out of date until it is generated
again (its fingerprint follows the copies' places).

### A nest as kept

`{id, name, parts, stocks, spacing, edge, thickness, layout, places}` (`places` only when given), the layout
`{thickness, sheets, copies, issues}`, a sheet `{id, stock, contour,
origin}` (the stock's index, its contour in the sheet's coordinates,
where the sheet's corner lies in the design), a copy `{key, part, body,
occurrence, name, sheet, face, size, rotation, at, placement}`: its
source, its name (its component's when the body is its component's only
one, else `Component/Body`, a root body's own), its cut size (length,
width, thickness, mm), its turn (degrees) and place on the sheet, and
`placement`, from its body's component's coordinates to its place in the
design (`{linear, translation}`). The design file keeps it in its `cam`
section; reopening gives the same layout.

### A nest's job PDF

`export_nest_pdf` writes the job as one PDF, a page (A3 landscape) per
sheet in the sheets' order: the title (the nest's name and the sheet's
id), the stock and its grain, the stock's contour and the parts to
scale, each part's key, name and cut size (in the design's length unit)
inside it when they fit, else its key alone, and a list of every key on
the page with its part's name and cut size. A part whose outline differs
from the one nested is refused in words: nest the parts again.

Code: `core/model-drawing/src/nesting.rs` (the packing and the PDF's
pages), `core/model/src/cam/nest.rs` (the nest as kept),
`core/model-cam/src/document/cam/nest.rs` (`Document::put_cam_nest`,
`delete_cam_nest`, `cam_nests_json`, a nest setup's bodies, stock and
the moves of its inputs), `core/model-api/src/cut_sheets/nest.rs` (the
commands: each part's outline, thickness and grain, the stock's
contours, the layout), `core/model-cam/src/document/cam/router.rs`
(`cam_router_paths`, `cam_router_fingerprint` through `cam_nest_moves`).
Tests: `core/model-drawing/src/nesting_tests.rs` (spacing and edge
clearance, a concave offcut filled first saving a new sheet, grain, parts
that fit no stock or run out of it, the stock size filled best, a concave
part, 57 pages with every part keyed),
`core/model-tests/cam/src/nest_3362_tests.rs` (a job of two components,
one placed twice, and the design's own bodies, with grain, two stock
sizes and an L-shaped offcut; the issues; the design file; 57 sheets
with a setup and a PDF page each; a nest setup's pocket generated,
simulated and posted where each copy lies),
`core/model-tests/cam/src/nest_3698_tests.rs` (two boards with a Router
Edge's roundover and a panel on 400 x 200 sheets: the cut where each
board lies, refused on the panel's sheet, out of date when nested again
farther apart; a side placed twice and a top chosen from designs of two
projects, linked into a job of a third, nested together with their
sources, kept through the design file).

## Circuit boards

A printed circuit board's `.kicad_pcb` file comes in as a linked
component: the board with its holes, and each footprint of its bill of
materials a component placed on it where the file places it, made of the
footprint's 3D model. The file is read by `mitcad-pcb`
(`core/pcb/README.md`), built into a design by
`core/model/src/document/board_design.rs` and linked by `board_link.rs`
as [a whole design linked with its
components](linked-designs.md#a-design-linked-with-its-components)
is. The board shows the clearance its parts take in an enclosure, and the
markings an enclosure is checked against.

| Command | Fields | Result |
|---|---|---|
| `insert_board` | `path` (a `.kicad_pcb` file), `holes` (`all`, the default: every pad's and via's hole; `mounting`: the holes without copper and those of mounting hole footprints; `none`), `copper` (default false: the outer copper as thin bodies), `silkscreen` (default false: the silkscreen and the solder mask's artwork as thin bodies), `stand_ins` (default true: a stand-in for each footprint without a 3D model that can be read), `bom_excluded` (default false: the footprints left out of the bill of materials, with their models; both: [Board stand-ins and the BOM](#board-stand-ins-and-the-bom)), `transform`, `name` (the file's name by default), `base` (the folder of a relative path; the design file's), `model_folders` (only 3D models inside these folders are read: an agent's connection; left out: wherever they are) | `component`, `occurrence`, `name`, `bodies` (the board's own), `components` (`component`, `occurrence`, `name` of each footprint's), `boxes` (how many footprints a stand-in stands for), `holes` (drilled), `options` (`holes`, `copper`, `silkscreen`, `stand_ins`, `bom_excluded`), `messages` (a line for each footprint without a 3D model that could be read, and for what else did not come in as the file has it), `layers_left_out` (the keys of the layers that could not be built: `copper_top`, `copper_bottom`, `silkscreen_top`, `silkscreen_bottom`, `mask_top`, `mask_bottom`; empty when all were built). One undo step, `Insert <file>` (`Insert controller.kicad_pcb`); undo takes the board and its components out again |
| `set_board_options` | `component` (a linked board: uid or name), and what changes: `holes`, `copper`, `silkscreen`, `stand_ins`, `bom_excluded` (each left out stays as it is); `base` (as `update_link`'s) | `component`, `changed` (false: read with these options already, no undo step), `options`, `messages`, `layers_left_out` (the keys of the board's layers left out, as `insert_board` gives them; empty when none). Reads the board again with the options in one undo step, `Board Options of <name>`. Refused: a component that is not a linked board (`<name> is not a linked circuit board; only a board inserted from its file has board options`); a design not saved yet, whose board's file is followed from the design's folder as `update_link` follows it (`the design is not saved yet, so the link is not followed; save the design, then Update Link`); a board whose file cannot be taken (the line saying why) |

| Query | Fields | Result |
|---|---|---|
| `board_options` | `component` | `component`, `holes`, `copper`, `silkscreen`, `stand_ins`, `bom_excluded`, `path` (the link's), `file` (its name). Refused for a component that is not a linked board (`<name> is not a linked circuit board`) |

```json
{"cmd": "insert_board", "path": "boards/controller.kicad_pcb", "base": "/projects/enclosure",
 "holes": "mounting"}
```

The `components` query gives a linked board's options as `board`
(`{"holes": "all", "copper": false, "silkscreen": true, "stand_ins":
true, "bom_excluded": false}`; absent for other components). A linked
board read again by `update_link` or `update_links` lists its layers left
out as [Linked boards read
again](linked-designs.md#linked-boards-layers-left-out)
says.

**Refused, in words:** a path without the `.kicad_pcb` extension
(`Insert Board takes a circuit board's file (.kicad_pcb)`); a file that is
not a board, or is damaged (`the board file cannot be read: a list is not
closed`); a board whose outline layer has no closed loop. Curves of the
outline that close no loop are left out with a line saying how many.

**In the application:** Insert › Insert Board…, File › Import, File › Open
and a drop ask **Insert Board** for the options; **Board Options…** on the
board's Browser row reads them and changes them by `set_board_options`,
and asks to save a design not saved yet first (`app/COMMANDS.md`,
"Circuit boards"). MCP's `model_insert_board` runs in the application,
reads a board in an allowed folder and its 3D models only there
(`model_folders`; `docs/mcp.md`).

Code: `core/pcb/` (`board.rs`, `geom.rs`, `layer.rs`, `models.rs`,
`editor_settings.rs`), `core/model/src/document/board_design.rs`,
`board_link.rs`, `core/model/src/assembly.rs` (`BoardLink`),
`core/model-api/src/boards.rs`, `app/files/BoardInsert.cpp`.

### Board layers

**The board.** The component, named after the file, holds the board's
body: the outline layer's (`Edge.Cuts`) curves joined into loops (a loop
inside another is a cutout), extruded by the board's thickness (the
file's, else 1.6 mm) from z 0 up, in the file's coordinates with y up
(the file's y points down), from the board's place origin when the file
sets one. The holes chosen (`holes`) are drilled through the board. The
board shows the library's green paint.

**The thin bodies**, each one body on its face with its look, named after
its layer (not `Body<n>`):

| Layer | Option | Body | Where | Look |
|---|---|---|---|---|
| Outer copper: pads, tracks, vias, drawn copper, texts and zone fills | `copper` | `Copper top`, `Copper bottom` | 0.035 mm thick on the board's face | copper |
| Silkscreen: lines, shapes and texts | `silkscreen` | `Silkscreen top`, `Silkscreen bottom` | 0.01 mm thick on the copper (0.035 to 0.045 mm above the top face, the same below the bottom) | white paint |
| Solder mask artwork | `silkscreen` | `Mask openings top`, `Mask openings bottom` | 0.035 to 0.04 mm above the board's top (on the copper, under the silkscreen's top face), the same below its bottom | the library's `gold_polished` |

The texts and curves on them: [Board texts and
curves](#board-texts-and-curves); the solder mask's artwork: [Board
solder mask artwork](#board-solder-mask-artwork).

**Nothing of a layer is lost:**

- **Corners that meet are one point.** Where two tracks meet in a bend (a
  straight track and the arc track rounding its corner, or two straight
  tracks nearly in line), the corners of their bands come out some 1e-7
  mm apart (from the track's direction and from the arc's centre fitted
  through the file's three points), farther apart than the geometry
  kernel takes as one point. Corners of different outlines closer than
  1e-4 mm (`mitcad_pcb::CORNER_SNAP`) are made one point: a corner moves
  only where both its curves can end there (a straight band's corner
  moves along the round end both bands share). Corners farther apart, and
  so every clearance, stay as the file has them.
- **Each outline swept, the sweeps united and checked.** Each outline
  (pad, via, track, drawn shape, zone fill) is swept on its own, and the
  kernel's union of many (`Kernel::unite`: groups of outlines that meet
  united beside each other, places where it goes wrong mended) makes the
  body. A point inside each outline, as deep inside as found
  (`LayerPart::probe`), must lie inside the body. Outlines the body
  misses, or that could not be swept, are said in `messages`: `the copper
  of the board's top is missing 3 of its 975 outlines (pads, tracks and
  drawn shapes): the geometry kernel could not build them`.
- **The holes in the outlines.** The thin bodies come after the drills
  and have the holes taken out of their outlines
  (`mitcad_pcb::layer_parts`); the drills do not cut them. A hole wholly
  inside an outline (a via's or a pad's) is a hole of its profile, a hole
  that crosses an outline's edge (a track running into a via) is cut out
  of that outline's sweep alone, and an outline wholly inside a hole is
  left out. So each side's copper and silkscreen stays one body with its
  look where a drill crosses it (a silkscreen line across a via).

**A layer that cannot be built is left out.** Each layer asked for is
built on its own. A layer none of whose outlines can be swept, or whose
outlines cannot be united, is left out: the board, the holes chosen, the
footprints' components and the other layers come in; a line of
`messages` says which layer and why (`the copper of the board's top could
not be built, so it is left out: <the kernel's reason>`; likewise `the
copper of the board's bottom`, `the silkscreen of the board's top`, `the
silkscreen of the board's bottom`, and `the artwork on the solder mask of
the board's top` (or `…bottom…`)), and the answer's `layers_left_out`
lists its key. The application logs that line, warns of each layer left
out and says which in the status bar (`app/COMMANDS.md`, "Circuit
boards").

**The two copper sides side by side.** The top's and the bottom's copper
are independent and are built beside each other: the bottom on a thread
of its own with a fork of the kernel (`Kernel::fork`; a kernel without
one builds them one after the other), the top on the insert's thread;
their bodies are then added in turn, the top first. The bodies, their
names, the messages and the layers left out are those of the sides built
one after the other (`side_by_side` and `thin_layer` in
`board_design.rs`).

**Timing.** With `MITCAD_LOG_TIMING` (not `0`) reading or inserting a
board writes a line on standard error as each step ends, `Timing board
<step>: <ms> ms` (`BoardSteps`): `file_read`, `outline_and_holes`, each
layer's key, `components_and_models`, and in Insert Board `design_built`
and `placed`. The step `copper_top` times both copper sides' building,
`copper_bottom` only the adding of its body. Each layer's parts have lines
of their own before the step's line: `<layer>.sweeps` (the outlines'
sweeps), `.cuts` (the holes' and the letters' cuts), `.union`,
`.inside_check` (the points inside the outlines) and `.brep` (the body's
B-rep). Nothing is timed without the variable.

A tapered extrusion has a trace of its own (it belongs with the taper's
explanation in solid-features.md): with `MITCAD_TAPER_TRACE`
(`taper_trace`, `geometry/src/taper_events.hpp`) the parts of a failed
taper's explanation and of the resolved taper write a line each on
standard error, so that a log names the part that takes the time:
`closure: the profile's offset at the far end`, `closure: the offsets <k>
to <m> of 64, side by side`, `closure: the walls' distances`, `closure:
worked out`, `explanation: its words and places`, `draft failed:
explained, thrown` (what follows the error's throw, up to the caller's next
line), and `resolved taper: the bands and miters`, `<n> pieces checked`,
`the fuse, exact`, `the fuse within <d> mm`, `its result checked`, `the
points inside the bands`.

Code: `core/pcb/src/layer.rs`, `core/model/src/document/board_design.rs`
(`Builder::thin_body`, `thin_layer`, `side_by_side`, `BoardSteps`). Tests:
`core/pcb/src/tests.rs`
(`an_arc_track_s_corners_meet_the_straight_tracks_it_joins_exactly` on
`core/pcb/testdata/arc_joint.kicad_pcb`, a synthetic board of three
tracks written for MitCad: a straight track, an arc track bending it by
60° and a straight track after it;
`holes_are_taken_out_of_the_copper_they_lie_in_or_cross`),
`core/model-tests/links/src/board_link_tests.rs`
(`copper_and_silkscreen_are_one_body_each_with_their_looks`,
`a_board_read_again_without_a_layer_that_cannot_be_built_says_which`),
`board_design.rs`
(`a_layer_that_cannot_be_built_is_left_out_and_the_rest_kept`, on the mock
kernel, whose `extrude_fail_starts` fails one layer's extrusion), and with
the real kernel (`core/tests/test_board_layers.cpp`):
`core.board_layers.arc_joint` (the three tracks' top copper covers 1.4990
mm², all three tracks), `core.board_layers.drilled` (a via drilled
through a track and a silkscreen line: the exact areas, one white
silkscreen body) and, on a reported board that is never committed
(skipped without it), `core.board_layers.reported`
(`core/tests/board-layers-reported-test.cmake`: its 89 components and 88
holes, no layer left out, both ground pours in their copper bodies with
their clearances; it prints the timing lines and the features of a second
or more, its whole standard error in `steps.log` in its work folder).

A copper or silkscreen layer's outlines are united in the layer's plane and
swept through its thickness once (`Kernel::unite_flat_layer`,
`geometry/src/flat_union.cpp`): the outlines' edges are split where they
cross, then each island's face is built from the edges with
material on one side only, whatever cuts of no width join a pour's holes to
its outline. Where that fails its checks (every edge of the outline bounds
one island, the volume, a valid result) the outlines' solids are united as solids, which took over
100 s for one side of a reported board, and `MITCAD_LOG_TIMING` writes why
(`Timing board copper_top.union_in_plane refused: <why>`). The ctest
`geometry.flat_layer_union` checks the union on layers of its own.

### Board zone fills with holes

A zone fill whose copper has holes (the clearances around pads, vias and
tracks of other nets in a ground pour) comes in as copper with those
holes. The file writes each fill as one closed outline in which every
hole is joined to the rest by a cut of no width, an edge run once each
way. Each pair of such edges is left out, and the edges that remain,
joined end to end in the outline's order, are the fill's outer loop and
its holes (`mitcad_pcb::unbridged_areas`, nested as the board's outline
is). A cut drawn out to a hole in one line and back through a corner on
it (where another hole's cut joins it) is matched piece by piece: the
outline's lines are first cut at the outline's corners that lie on them.
A fill without holes is one area as written.

Code: `core/pcb/src/geom.rs` (`unbridged_areas`), `core/pcb/src/board.rs`
(the `zone` items), `core/model/src/document/board_design.rs`
(`BoardLayer`, `board_design`), `board_link.rs` (`BoardInserted`). Tests:
`core.pcb` (`a_zone_fill_s_holes_joined_by_cuts_come_in_as_holes`,
`a_cut_drawn_back_through_another_cut_s_corner_is_matched_piece_by_piece`,
`a_slanted_cut_whose_corner_lies_a_nanometre_off_is_matched_too`),
`core.model` (`board_design.rs`:
`a_fill_with_holes_joined_by_cuts_is_a_region_with_its_holes`).

### Board texts and curves

With `copper` or `silkscreen`, the thin bodies of the outer copper and
silkscreen (and, with `silkscreen`, of the solder mask's artwork) draw the
texts and curves of their layers (`core/pcb/README.md`, "What is read"
and "Texts"; `core/model/src/document/board_design.rs`):

- **Texts:** the board's and its footprints' (a reference or another
  property shown there), in `Copper top`, `Copper bottom`, `Silkscreen
  top` and `Silkscreen bottom` with the option of their layer. Hidden
  texts (a hidden reference or value) stay out of every layer; a shown one
  comes in with its layer's option. Each is laid out from the kernel's
  fonts (`font_glyphs`): its letters stretched by the size's width
  against its height, bold and italic as the file has them, in the font
  the file names (an embedded one first, below), else in the default font
  (for the board program's own font, which MitCad does not have);
  mirrored when it is (a text of the bottom side, mirrored in the file,
  reads correctly from below), turned by its angle. A footprint's text
  reads upright (its angle above 90° or down to -90° turned by a half
  turn) unless the file unlocks it.
- **Variables** are put in: a text's `${NAME}` takes, in this order, the
  footprint's fields (`${REFERENCE}`, `${VALUE}`, `${FOOTPRINT_NAME}`,
  `${FOOTPRINT_LIBRARY}` and its properties), the board's own properties,
  its title block (`${TITLE}`, `${REVISION}`, …; a title block's
  `${REVISION}` before the project's) and the project's text variables:
  the project file beside the board (`<board>.kicad_pro`, its
  `text_variables`). Only a variable that none of them gives stays as
  written. A project file that cannot be read gives none.
- **Knockout texts** (a text whose layer the file writes with
  `knockout`): a filled box around the letters, in the text's own frame
  and turned with it, wider than the letters' ink on each side by half the
  text's pen or a ninth of its height, whichever is more, with the
  letters cut out of it (each box swept and its letters cut out of the
  sweep, as the holes that cross an outline are; a letter's counter
  stays).
- **Text boxes** (`gr_text_box`, `fp_text_box`): the border, when the box
  shows one, as bands of its stroke's width with round ends along the
  box's sides; the text inside, anchored by its justification its margins
  in from the box's sides (less half the border's width; when the file
  has no margins, half the border's width and three quarters of the
  text's height), its lines broken at spaces to fit the box's width less
  the margins and the pen (a word longer than that stays whole). A turned
  box (four corners and an angle) turns its text with it.
- **Curves:** a Bézier curve's stroke on the copper and the silkscreen,
  and an arc's wider than twice its radius, are bands with round ends
  along the curve's points, the straight pieces within 0.005 mm of it, as
  the board program draws them.

**The texts' layout** is the board program's drawing, measured in it for
texts of one, two and three lines by justification, line spacing, pen
and font:

- In the board program's own font a capital's strokes are the text's
  height high and its pen rounds them, so the capitals are drawn as high
  as the height and the pen together (1.15 mm for a 1 mm text with a 0.15
  mm pen), from half the pen below the font's baseline. A text whose file
  gives no pen has an eighth of its width (a fifth when bold).
- The lines are 1.68 × 0.9583 = 1.6099 heights apart in that font, and
  1.68 heights in a font the file names, whose em is 1.4 heights.
- The block of `n` lines is 1.17 heights plus `n - 1` line pitches high,
  its top a height above the first baseline; the justification puts its
  top, middle or bottom at the anchor (so a bottom-justified text's last
  baseline lies 0.17 heights above it).

**Embedded fonts.** A text whose font (`face`) is one the board file
embeds (`embedded_files`, the board's or a footprint's: a `font` file's
bytes compressed with Zstandard and written in Base64) is laid out from
that copy, read with the model's font reader (TrueType, OpenType, WOFF;
`core/sketch/src/fonts.rs`), before the kernel's installed fonts: the
face whose family the text names, of its weight and slant when the file
embeds several (an upright face slanted for an italic text). Another
named font is the kernel's installed one, else the default font. The
file's checksum of an embedded file is not checked.

**What is not drawn as the file has it** is said in `messages`, one line
each, for the layers chosen:

- `texts in a font this computer does not have are drawn in the default font: <n>`
- `texts whose letters cannot be made in their font are left out: <n>`
- `texts naming a variable that neither the board file nor its project file gives are drawn as written: <n>`
- `the board's project file cannot be read, so the text variables it gives are not put in`
- `fonts embedded in the board file that cannot be read are left out, and their texts drawn in the computer's fonts: <n>` (an embedded font whose data does not decode or is no font; its texts then count among those in a font this computer does not have, when it has not)

Tests: `core.pcb` (`tests.rs`: the texts of the sample and conventions
boards; `the_layout_is_the_board_program_s_drawing` with the board
program's numbers for each line's lowest ink;
`a_text_is_laid_out_by_its_justification_size_mirror_and_turn`;
`the_project_file_s_variables_are_put_in_after_the_board_s` (`REV C P7`
and its outline); `a_knockout_text_is_a_box_with_its_letters_cut_out`
(the box the board program draws, the letters, its part for the thin
body); `a_text_box_wraps_its_text_inside_its_margins_with_its_border`
(the board program's anchors, the breaks, the border); the Bézier curve's
and a wide arc's strokes; `src/markings_tests.rs`: the texts shown and
hidden, an embedded font decoded, a damaged copy, a footprint's),
`core.model` (`board_design.rs`:
`texts_not_drawn_as_the_file_has_them_are_said` (no variable line with
the project file beside the board, the line without it),
`the_silkscreen_texts_are_drawn_where_the_file_places_them`,
`a_text_s_font_embedded_in_the_board_comes_before_the_computer_s`: the
embedded font's letters and layout, the installed and the missing font, a
damaged copy), `core.model.links` (`board_link_tests.rs`: the silkscreen
read with its texts), on `core/pcb/testdata/conventions.kicad_pcb` (saved
by the board program's version 9.0, with its project file
`conventions.kicad_pro`: a knockout text, a text box and a text naming a
project variable) and `fonts.kicad_pcb`.

### Board solder mask artwork

With `silkscreen`, the items drawn on each side's solder mask (`F.Mask`,
`B.Mask`: lines, arcs, circles, rectangles, polygons and curves, the
board's and its footprints', zone fills there, and texts and text boxes,
knockout ones too), which are openings in the mask, are a thin body of
their own on that face, `Mask openings top` or `Mask openings bottom`
([Board layers](#board-layers)). The holes go through them as through the
silkscreen. A side without such artwork has no body. The pads' own
openings are not artwork and are not drawn. Their texts are laid out as
the silkscreen's ([Board texts and curves](#board-texts-and-curves)). A
side's artwork that cannot be built is left out like a copper layer: its
`layers_left_out` key is `mask_top` or `mask_bottom`, its line `the
artwork on the solder mask of the board's top could not be built, so it
is left out: <reason>` (or `…bottom…`), and outlines its body misses are
said as `the artwork on the solder mask of the board's top is missing <n>
of its <total> outlines (drawn shapes and texts): the geometry kernel
could not build them`.

Tests: `cargo test -p mitcad-pcb` (`src/markings_tests.rs`: the mask's
artwork without the pads' openings), `board_design.rs`
(`the_solder_mask_s_artwork_comes_in_with_the_silkscreen_and_logos_make_no_component`),
on `core/pcb/testdata/markings.kicad_pcb`.

### Board footprints and their 3D models

**Which footprints come in.** Each footprint that is a part of the bill
of materials (not a board-only one, not left out of the list: mounting
holes and logos are not) is a component named by its reference (`R1`).
With `bom_excluded` the footprints left out of the bill of materials come
in too ([Board stand-ins and the
BOM](#board-stand-ins-and-the-bom)). A footprint that
is only artwork, one that draws on the layers read (the outline, the
outer copper, silkscreen or solder mask; its shown texts count) and has
no pads, no 3D model and no courtyard (a logo drawn on the solder mask),
makes no component, even when it is a part of the bill of materials, and
no line says it has no body; its artwork comes in with its layer's body.
The answer's `components` and `boxes` count only the components made.

**Placed** in the board's component where the footprint is: on the top
at the board's top face, on the bottom turned over (180° about the x
axis) at its bottom face, turned by its rotation about z. Its bodies are
its 3D models' (hidden ones are not read), placed by their offsets,
rotations and scales ([Board file placement
conventions](#board-file-placement-conventions)).

**Reading a 3D model.** A relative path is relative to the board's
folder. A STEP or IGES file is read; for a VRML file a STEP file of the
same name beside it is read instead. With `model_folders` only models
inside those folders are read. A model's colors in its file come with its
bodies as a STEP import gives them: a body's color is its appearance and
a face colored on its own has the appearance of its color (`Imported
color <r> <g> <b>`), on the same faces however the model is placed, and
they follow the file when the board is read again.

**A model path's variables.** A path names its folder by a variable
(`${KICAD9_3DMODEL_DIR}/…`, `${KIPRJMOD}/…`, or a name of the user's own
such as a third-party library's). A variable's values are tried in this
order:

1. `${KIPRJMOD}`: the board's folder.
2. The environment's value when it is set and not blank: that value
   alone (a blank value counts as not set).
3. MitCad's folder for the name.
4. The board editor's common settings' value (`kicad_common.json`): of
   the newest version's settings on the computer that gives the name (the
   settings folders: `KICAD_CONFIG_HOME`, the Linux, Flatpak, macOS and
   Windows ones; see `core/pcb/README.md`).
5. For a 3D library variable (`KISYS3DMOD`, `KICAD_3DMODEL_DIR`,
   `KICAD<n>_3DMODEL_DIR`) the folders the library is installed in on the
   usual systems: on Windows the installation of the version the variable
   names (`KICAD8_3DMODEL_DIR`: the one of 8.0), then the Linux, Flatpak
   and macOS folders, then every installation found in the Windows
   programs' folder (its subfolders named by a version, also one newer
   than MitCad knows), the newest first, as the board design program
   reads an older variable as its current library. For a third-party
   variable (`KICAD<n>_3RD_PARTY`, `KICAD_3RD_PARTY`) the folders the
   program's add-on manager installs into by default, the version the
   name gives first, then the newest.

Each value of 3 to 5 is tried in turn: MitCad's folder for
`KICAD9_3DMODEL_DIR` points the 3D library at another folder, and a model
it does not have is still found in the installed library. A value naming
other variables (`${KIPRJMOD}/lib/3d`) takes theirs. Settings that are
missing, cannot be read or are damaged are passed over; a name with no
value at all is a variable that is not set.

The same values find the models on Insert Board, `set_board_options`,
Update Link, `update_links` when a design opens, and in the link's
digest, which the `links` query compares: a model found elsewhere after a
setting changed shows the board as changed, and reading it again takes
the model from there.

**MitCad's folders for variables** are the process's, not the
document's: the bridge's `set_board_model_folders` (`core/ffi`, a JSON
object of a name and its folder each;
`mitcad_model::set_board_model_folders`), set by the application at start
and when Preferences › Assembly changes them (`app/COMMANDS.md`,
"Circuit boards: 3D model folders for variables"). MCP's
`model_insert_board` runs in the application and uses its folders (a
model is still read only inside the connection's folders); `mitcad-cli`
sets none, and takes the environment and the board editor's settings as
the application does.

**A footprint whose model cannot be read** (no file there, a VRML file
without a STEP file beside it, another kind of file, a variable that is
not set, a model outside `model_folders`, a file that does not read) has
a stand-in ([below](#board-stand-ins-and-the-bom)), and
a line in `messages` says why: `R1: its 3D model's file is not found, so a
box of its courtyard stands for it`, `R1: its 3D model's path uses a
variable that is not set on this computer, so a box of its courtyard
stands for it`.

Code: `core/pcb/src/models.rs` (`find_model_in`, `ModelSearch`,
`PathVariables`), `core/pcb/src/editor_settings.rs` (`editor_variables`,
`editor_settings_files`, `settings_variables`),
`core/model/src/document/board_design.rs` (`ModelReach`, `board_models`,
`set_board_model_folders`), `core/model/src/document/board_link.rs`
(`board_digest`), `core/ffi/src/lib.rs`, `app/files/BoardModelFolders.cpp`.
Tests: `core/pcb/src/variables_tests.rs` (the order of the values, the
editor settings read and merged, a damaged file passed over, the
third-party folders); `board_design.rs`'s (a third-party variable of the
editor settings in its own settings folder finds the header's model with
no environment, the digest's models the same; MitCad's folder for a name
of the user's own, within a connection's folders; damaged settings; the
bottom component on its pads, the model's turns);
`core/model-tests/links/src/board_link_tests.rs`
(`a_footprint_s_model_folder_from_mitcad_s_setting_holds_on_update_and_reopening`:
Insert Board, the `links` query, Update Link after the model changed,
reopening, and the setting taken away and set again); `cargo test -p
mitcad-pcb` (`src/markings_tests.rs`: the artwork-only footprints).

### Board stand-ins and the BOM

Two options of a linked board, so that it shows the clearance its parts
take in an enclosure. `insert_board` and `set_board_options` take them,
the `board_options` query and the `components` query's `board` give
them, and the link keeps them (`BoardLink`):

| Field | Default | What it does |
|---|---|---|
| `stand_ins` | true | A footprint of the bill of materials without a 3D model that can be read has a stand-in 1 mm high of its outline. false: it does not come in (no component), a line saying so: `H1: it has no 3D model, and stand-ins are off, so it does not come in`. |
| `bom_excluded` | false | The footprints left out of the bill of materials (`exclude_from_bom`, not `board_only`) come in too, with their 3D models; their component's `Bill of Materials / BOM Structure` is `Reference` (source `pcb`), so no quantity counts them. One whose model cannot be read stays out, stand-ins on or not: `C2: its 3D model's file is not found, so this part left out of the bill of materials does not come in`. Footprints only of the board (logos, fiducials) never come in. |

**The stand-in's outline.** The first of the footprint's outlines that
makes a valid solid, in its own coordinates
(`Footprint::stand_in_outlines` in `core/pcb`): its courtyard, its
fabrication outline (`F.Fab`/`B.Fab`), its silkscreen outline, each when
its curves close into loops that do not cross themselves (of them the
loops inside no other that hold the footprint's origin or a pad's centre,
so that a pin mark beside the outline is not one; filled shapes on the
fabrication and silkscreen layers are left out), and last the rectangle
of its pads' extent: each pad's shape and hole as its size and rotation
make them (a 4 × 1.5 mm slot is 4 × 1.5 mm, not 4 × 4). Each candidate is
extruded by the kernel before it is taken and checked where the kernel
can; one that fails gives way to the next. The component has a sketch of
its loops (`<name> courtyard`, `<name> fabrication outline`, `<name>
silkscreen outline`, `<name> pads`) extruded 1 mm (`<name> box`); a
nonrectangular outline keeps its shape. `messages` says which: `U2: it
has no 3D model, so a box of its fabrication outline stands for it`, `…
of its silkscreen outline …`, `… of its pads' extent …`; when none makes
a solid the component has no body: `… and it has no courtyard,
fabrication or silkscreen outline or pads to make a box of, so it has no
body`.

**In the link.** `stand_ins` and `bom_excluded` are written in the design
file and taken into the link's digest only when they differ from their
defaults, so a board linked without them reads with stand-ins and without
those parts, its digest the same. The 3D model files the digest covers
are those the board reads with its options: an included part's model
changed is a changed board, one of a part that does not come in is not.
Each footprint keeps its component whatever the options: the board's
design gives the parts their component and occurrence uids (which the
link follows them by) in the file's order, keeps the uids of one that
does not come in taken, and gives the parts left out of the BOM theirs
after all parts, so that a board read again with other options keeps its
parts' components (their names, joints and placements).

Code: `core/pcb/src/board.rs` (`Footprint::stand_in_outlines`,
`is_bom_excluded`, the pads' extent; `Loop::is_simple` in `geom.rs`),
`core/model/src/document/board_design.rs` (`brought_in`,
`Builder::stand_in`, `solid_outline`, `Builder::bom_reference`,
`board_models`), `board_link.rs` (`board_digest`),
`core/model/src/assembly.rs` (`BoardLink::stand_ins`, `bom_excluded`).
Tests: `core/pcb/src/stand_in_tests.rs` and the tests in
`board_design.rs` on the stand-ins board
(`core/pcb/testdata/stand_ins.kicad_pcb`, written for the tests: an
L-shaped courtyard, a fabrication outline only, a silkscreen outline
beside pin marks, a courtyard crossing itself, two turned slots, a part
with a model, a bottom part left out of the BOM with a model and one
without, a logo), `core/model-tests/links/src/board_stand_ins_3193_tests.rs`
(reopening, Update Link, Board Options, an included part's model
changed, a board stored without the options, the parts list), and with
the real kernel on the reporter's board the ctest
`core.board_layers.reported_stand_ins` (`core/tests/test_board_layers.cpp`,
skipped without the private test files).

### Board properties for the parts list

Each footprint's component has, with the source `pcb`, the set `Board`:
`Reference`, `Value`, `Footprint` (the library id), `Side` (`top`,
`bottom`) and the footprint's other properties with a value (`MPN`,
`Description`, …); and the set `Identity`: `Description` (the footprint's
`Description` property, else its value and footprint's name) and `Part
number` (its `MPN`, `Manufacturer Part Number` or `Part Number` property,
when it has one), which the parts list's columns read
([Properties](parameters.md#properties)).

### Board file placement conventions

Each with a test on a board written for it
(`core/pcb/testdata/conventions.kicad_pcb`, `core/pcb/README.md`, "The
conventions board"):

- a pad's and a footprint text's angle is its angle on the board, the
  footprint's included;
- a footprint on the bottom is written turned over, and its component is
  turned 180° about x;
- a 3D model turns by the negatives of its rotations, x first, then y,
  then z, after its offset;
- the version 5 arc's angle runs clockwise as the board is seen.

Tests: `core.pcb` (`tests.rs`: each convention, on the saved board).

### Board links, reading again and Board Options

The board's component is read only (it cannot be activated or edited)
and its link keeps the options it was read with. Its digest covers the
file's text, the options (`stand_ins` and `bom_excluded` only when not
their defaults, [above](#board-stand-ins-and-the-bom)),
the project file beside it and the size and time of each 3D model file
the board uses (as found by [the model path's
variables](#board-footprints-and-their-3d-models)), so the `links` query
notices a changed board, project file or model (`changed`), and
`update_link` (and `update_links` when the design opens) reads it again:
what changed is taken in place, the components keep their uids (joints to
them stay), the board's placement and options stay, a value the user
changed on a footprint's property stays (with the file's as its source
value), and a property missing from the file is removed. Update Link,
`update_links`, opening the design and `set_board_options` read the board
with the same rules as `insert_board`, each layer built on its own.

The file is followed by the rules of linked designs: in the design's
project, or the design's folder and the folders in it for a design in no
project; else the board keeps what it was last read as, with a message.
`set_board_options` reads the board again with other options in one undo
step (`Board Options of <name>`). Edit in Place and chosen parts are
refused for a board, in words: it changes in its board file and is linked
whole.

Tests: `core.model.links` (`board_link_tests.rs`: the `components`
query's `board`), `tools/ui-board-import-test.sh`,
`app.ui-windows-board-import` and `app.ui-macos-board-import` (Board
Options… on the board's Browser row).

### Electronics boards in .f3d designs

The `.f3d` import brings an electronics board item in as its board's
extrusion, with the outline sketch as a sketch item before it.

- **The outline sketch on its plane.** That sketch has a sketch feature
  (unlike a sketch whose feature reference is null), which no timeline
  item lists; its plane input names the plane the sketch lies on (the
  board component's XY origin plane). The decoder keeps that feature for
  the sketch (`core/f3d-design/src/build.rs`, `Builder::loose_feature`)
  and reads its plane input, profile source and face input as for any
  sketch item, and the sketch's light bulb as for a sketch with a
  feature: the sketch lies on the component's origin plane.
- **The packages as their own features.** The packages the board places
  have features of their own in their packages' components, which no
  timeline item lists: the extrusion of the package's outline sketch (the
  sketch's feature is not on the timeline either) and, for a package with
  a model, a base feature holding the model's bodies (bodies without a
  history in the file). The design's table of item parts lists them with
  the board item, as it lists an item's parts in other components. The
  decoder (`core/f3d-design/src/build/parts.rs`, `part_entries`) looks a
  board's parts up by the board item and gives each package extrusion and
  package base feature as a part item in its package's component, named by
  its own item tail (the package's name); each extrusion's outline sketch
  comes as a sketch item right before it, on the plane its sketch feature
  names (`build.rs`, `loose_sketches`, as for the board's own outline). A
  base feature part comes in as the file's own base feature (its stored
  bodies at its place in the replay). A base feature whose result number
  names an earlier item's operation is skipped with that reason, as is one
  whose state the file's history does not change.

Tests: `core/f3d-design/src/tests.rs`
(`a_board_item_comes_as_its_boards_extrusion`: a board item whose
outline sketch's feature names the XY origin plane, the sketch item's
`referencePlane` that plane;
`a_board_package_comes_as_its_extrusion_in_its_component`: a board item
whose table entry lists a package extrusion and a package base feature in
another component; both come as part items in that component by their
own names, the extrusion's outline sketch before it on its feature's
plane), `f3d.corpus_designs` (`5663f213`: both items parametric, the
board's body the stored volume within 1e-6; `0b7982f1`: every item
parametric, the bodies the stored volumes within 1e-6).

## A CAM setup's stock material

A setup's **Stock Material** (`stock_material`, null clears it) is a
material of the design: the body's or one picked by hand, as
[CAM: the stock is a material of the design](#cam-the-stock-is-a-material-of-the-design)
says. The operations' empty speeds take their tool's `cutting_data` row for
what it cuts like, else the tool's `cutting`; without one, the tool's
`cutting`.

## A holed profile's resolved taper

A tapered extrusion of a holed profile goes the holed profile's way: the
outline's taper less the holes' (`holed_taper`) tapers the outline alone,
and the resolved taper of the whole holed profile is made beside it
(`tapered` in `geometry/src/sweep.cpp`), on a working copy of the solid
(its own p-curves, no edge shared with the outline's prism), and stopped
through its cancel source (`StopBeside`) once the outline's taper less
the holes' is built. (A profile of lines alone whose walls meet on the way
up is built whole from its moving front before this, `front_taper` in
`geometry/src/taper_front.cpp`.) What is taken, in which order, and the errors thrown
are those of the two one after the other; the run takes about the longer
of the two, not their sum. The trace has the step `outline's taper less
the holes', the resolved taper beside it` and its end `outline's taper
less the holes' and the resolved taper: done`; the lines of the two
tapers come in between, mixed.

The input solid is left as it was: `holed_taper` and the resolved
taper's boolean work on working copies of the solid with curves on
surfaces of their own (`working_copy(shape, true)` gives the copy's
edges those curves before the copy is a Shape). `holed_taper` builds each
loop's prism on the cap's own edges, and the faces and the loops' tapers
give those edges p-curves on their surfaces; the resolved taper's result
shares the prism's unsplit edges, and merging its faces in one plane may
give them p-curves.

Tests: `geometry.taper_vanishing_arc` (a holed profile with arcs), and the
geometry suite's input check of `geometry.suite.taper_events` and
`geometry.suite.extrude_feature` (tapered extrusions of holed profiles: a
hole a widening taper closes, a thin holed profile, a ring and a 7-face
holed prism; the input's edges get no p-curves).

## CAM: Trace

`{"type": "trace", "sideways": "off" | "left" | "right", "axial_offset",
"line_width", "one_way", "repeat", "preserve_order", "fade_in", "fade_out",
"fade_shape": "linear" | "smooth"}`, mills only: the tool
along lines, open or closed (docs/cam.md "Trace"). Every field may be left
out: `sideways` is then `off` (the tool's center on the line), the others
none and false.

- Inputs: sketch `curves`, model `edges`, a `face`'s or `region`'s
  outlines, a whole `sketch` (its curves that are not construction, open
  ones too, and its texts), a whole sketch text (the region `r{t<n>}`) and a
  typed `text`, as a V-Carve's. Every line must be level in the work; each
  is cut from its own height.
- `sideways`: `left` and `right` stand beside the line by the tool's radius,
  seen the way it is drawn, with a flat or bull nose end mill.
- The depth: `depths.bottom` for every line; else `line_width` (a V-bit's
  only, more than its tip's width and at most its diameter), moved by the
  `axial_offset`, or the `axial_offset` alone (below the line when less than
  0). None of them: 0.2 mm below a line on the stock's or the part's top and
  below a text, a V-bit as deep as a 0.3 mm wide line needs; on the line
  itself elsewhere. `line_width` beside `depths.bottom` is refused.
- `depths.step_down` left out: the tool's diameter, or its flutes when they
  are shorter. `one_way`
  true: every pass the way the line is drawn (false: back and forth along an
  open line). `repeat` 0 to 20 more passes at the full depth.
  `order_by_depth` true: every line at one depth before the next.
  `preserve_order` true: the lines in the order of the inputs.
- `tangential_extension`: past both ends of an open line. `entry`: a plunge
  or a ramp, no helix. No `stepover`, `stock_to_leave`, `tabs` or `lead`.
- `fade_in`, `fade_out` (lengths, 0 or more; none when left out) and
  `fade_shape` (`linear`, the default, or `smooth`): an open line slopes from
  `depths.top` down to its full depth over `fade_in` from the start it is
  drawn from, and up again over `fade_out` at its end, measured along the
  tool's way with the `tangential_extension`. Together longer than the line
  they are made shorter by one factor; closed lines do not fade; the notes
  tell both. `smooth` with a fade shorter than the line is deep is refused.
- `cam_operation_auto` gives `trace_line_width`, `trace_axial_offset` and
  `trace_depth` (below the line) with the source `set` or `default`, and
  `bottom` with the source `lines`, or `lines_by_line` as `{min, max}` when
  the lines differ.
- Its notes (`cam_generate`'s `notes`) tell of an outline font cut round
  both sides of its strokes, of letters whose lines run together, of lines
  at or over Top and of a cut deeper than the flutes.
- The speeds and feeds calculator works a Trace out as a slot, a V-bit's as
  wide as the mean of its tip's width and the line's.

```json
{"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {"type": "trace", "line_width": 0.4}, "tool": 3, "inputs": [{"kind": "curves", "sketch": "F2", "curves": ["c1", "c2"]}]}}
```

Code: `core/cam/src/ops/trace.rs`, `core/model-cam/src/document/cam/trace.rs`.
Tests: `core/cam/src/ops/trace_tests.rs`,
`core/model-tests/cam/src/trace_tests.rs`, `cli.cam_trace`.

## CAM: V-Carve

`{"type": "v_carve", "start_depth", "flat_depth", "sharp_corner_angle",
"tolerance", "flat_stepover", "preserve_order", "corner_sharpen"}` (the
last with its clearance tools: [CAM: V-Carve
Clearance](#cam-v-carve-clearance)), mills only
("A V-Carve is cut on a mill."): an engraving cutter or a chamfer mill
along the centre line of closed outlines, at each point as deep as they
are wide there (docs/cam.md "V-Carve").

- Inputs: planar faces, sketch profiles (`region`) and sketch curves
  (`curves`, below); a whole sketch
  text is the region `r{t<n>}` of its text and means every letter it has
  now, so that editing its words, font or height carries over. Each area
  is carved from its own height, or from `depths.top` when it is set.
- Lengths: Start Depth 0 or more, 0 when left out ("The Start Depth must
  be 0 or more."); Flat Depth more than 0, off when left out ("The Flat
  Depth must be more than 0."); Tolerance from 0.0001 to 1 mm, 0.01 mm
  when left out ("The V-Carve's tolerance must be from 0.0001 to 1
  mm.", which the app shows in the design's length unit); Flat Stepover
  more than 0 ("The Flat Stepover must be more than 0."), 40 % of the
  width at the Flat Depth when left out, at most a flat tip's width.
  The Sharp Corner Angle an angle more than 0 and at most 180 degrees, 160
  when left out ("The Sharp Corner Angle must be more than 0 and at most
  180 degrees."). `preserve_order` true: the areas in
  the order of the inputs; left out: nearest first.
- `depths.step_down` is the Maximum Stepdown (one pass when left out); no
  `depths.bottom`, `stepover` or `stock_to_leave` ("A V-Carve has no
  Bottom, Stepover or Stock to Leave: the outlines' width sets how deep it
  goes, down to its Flat Depth."), no ramp or helix `entry`.
- The tool an engraving cutter or a chamfer mill; a countersink or any
  other tool is refused by Generate ("A V-Carve needs an engraving cutter
  or a chamfer mill (a V-bit).").
- Generate refuses an area whose own outlines cross or overlap ("Outlines
  of the V-Carve cross or overlap, so it is not carved: repair them with
  Clean Up or pick the regions one by one."); with other areas beside it
  that area is left out and the others carved, with the note "Outlines of
  an area of the V-Carve cross or overlap, so that area is left out and
  the others are carved: repair them with Merge Regions or Clean Up in
  their sketch."
- Picked sketch curves (`curves`): their closed outlines are
  nested even-odd (a letter's counter is a hole in it). An outline that
  crosses itself is left out with the outlines nested with it ("An
  outline of the picked sketch curves crosses itself, …"); an open chain
  is left out ("An open chain of the picked sketch curves is left out, as
  a V-Carve carves closed areas only: close it with Join Open Ends in its
  sketch."). Outlines that cross each other but not themselves are carved
  each within its own outline (a font's overlapping strokes, the overlap
  Check Sketch's `v_carve` tolerates) when their nesting is clear: an even
  number of outlines round them and every outline inside them inside one
  of them only; else they are left out together with the outlines nested
  with them ("Overlapping outlines of the picked sketch curves have
  outlines nested with them that could be holes or areas, so they are
  left out together: weld the overlapping ones into one with Merge
  Regions in their sketch."). The reasons are in the notes and the valid
  areas are carved; with none left the reason is the error.
- Its notes (`cam_generate`'s
  `notes`) say where strokes were narrower than the tip, where the path
  was lifted to keep the cone inside the outlines, where the cone or the
  flutes ended before the outlines' width (the floor cut flat there), and
  the height of the ridges a pointed tip leaves on a flat floor.
- `cam_operation_auto` gives `vcarve_start_depth`,
  `vcarve_sharp_corner_angle`, `vcarve_tolerance` and
  `vcarve_flat_stepover` with the source `set` or `default`; `step_down`
  has no Auto value (one pass).
- The speeds and feeds calculator works a V-Carve out as a slot as wide
  as the mean of the tip's width and the widest it cuts.

```json
{"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {"type": "v_carve", "flat_depth": 1.5}, "tool": 3, "inputs": [{"kind": "region", "sketch": "F7", "region": "r{t2}"}], "depths": {"top": 0}}}
```

## CAM: V-Carve Clearance

`{"type": "v_carve_clearance", "v_carve"}`, mills
only ("A V-Carve Clearance is cut on a mill."): a flat end mill that
clears the flat floors of the V-Carve `v_carve` (its operation id)
before its V-bit, an operation of its own with its own tool, feeds, tool
change and simulation (docs/cam.md "V-Carve", clearance tools).

- **Its cut**: the V-Carve's areas, each from its own height (or the
  V-Carve's `depths.top`) and Start Depth down to its Flat Depth (where
  its cone or flutes end without one), the walls the V-bit's width there
  inside the outlines (`d tan(α/2) + t/2`) plus its `stock_to_leave`
  (the radial Allowance, 0 when left out). Its `stepover` spaces the
  loops (40 % of the end mill's flat width when left out),
  `depths.step_down` is its Maximum Stepdown (the calculator's when left
  out, or the flutes or the diameter without a stock material), `entry` its ramp or helix. A floor too narrow for it
  is left to the later tools and the V-bit; too narrow everywhere is
  refused ("The clearance tool is too large for every flat floor of the
  V-Carve: choose a smaller end mill, or set a deeper Flat Depth.").
- **Largest first**: the first V-Carve Clearance of a V-Carve pockets
  (`core/cam/src/ops/pocket.rs` `pocket`); each later one cuts only what
  the earlier ones of the same V-Carve left, on the setup's stock as they
  cut it in the stock simulation (`rest_from_stock`, as [Rest
  Machining](#cam-rest-machining) from earlier operations). Its tool must
  not be larger than an earlier one's ("A V-Carve's clearance tools run
  largest first: move this one above the smaller tool's clearance.").
- **The V-Carve after them** (`cleared_by` of the engine): its rings cut
  whole from the wall's ring to the least Allowance (at most a Flat
  Stepover apart), and on inwards only where the clearance tools left
  floor within the V-bit's reach (its flat tip's radius, or a Flat
  Stepover for a pointed one); no ridges note. Its `corner_sharpen` (Corner Sharpen, VC5;
  saved only when true) runs the V-bit along each corner's bisector from
  where the round end mills cleared into the floor's corner at the Flat
  Depth, then rising on into the outlines' corner as deep as they are
  wide; without clearance tools it changes nothing.
- **Refused in words** (Generate): no `v_carve` ("Choose the V-Carve the
  clearance is for."), one that is not a V-Carve, comes before it ("A
  V-Carve Clearance runs before its V-Carve: move it above the
  V-Carve."), is in another setup or was deleted; an earlier clearance
  that fails ("An earlier clearance tool of the V-Carve fails, so the
  material it leaves is not known."). Refused when added or edited: picks
  of its own ("A V-Carve Clearance clears its V-Carve's areas: it has no
  picks of its own."), a Top or a Bottom ("A V-Carve Clearance cuts from
  its V-Carve's Start Depth down to its Flat Depth: leave Top and Bottom
  empty."), a lathe setup.
- **Out of date**: a clearance follows its V-Carve's fingerprint and the
  earlier clearances' (and the stock body); the V-Carve follows its
  clearances' tools and Allowances, so editing either side marks the
  other out of date.
- `cam_operation_auto` of a V-Carve with a Flat Depth, a pointed V-bit
  and no V-Carve Clearance yet gives `vcarve_clearance_tool`
  (`{value: <tool number>, source: "offered"}`): the largest flat end
  mill of the setup's machine not wider than the V-bit. The speeds and
  feeds calculator works a V-Carve Clearance out as a pocket.
- The V-Carve's fitted path has XY arcs (helices where it rises) besides
  lines, within the same Tolerance and checks; the engine's
  `VCarveStats` give `line_moves` (lines only) and `arcs`.

```json
{"cmd": "cam_operation_add", "setup": 1, "index": 0, "operation": {"kind": {"type": "v_carve_clearance", "v_carve": 4}, "tool": 1, "stock_to_leave": 0.2}}
```

Code: `core/cam/src/ops/vcarve.rs` (`VCarveClearOp`,
`vcarve_clearance`, `ClearedBy`), `core/model-cam/src/document/cam/v_carve.rs`.
Tests: `core/cam/src/ops/vcarve_5834_tests.rs` (walls and floors in the
stock simulation with no, one and two clearance tools, residual stock,
an Allowance, Maximum Stepdown, Corner Sharpen, arcs),
`core/model-tests/cam/src/v_carve_5834_tests.rs`, and the LinuxCNC post
through `rs274` (`core/cam/tests/sim/linuxcnc_vcarve_sim.rs`, the ctest
`core.cam_linuxcnc_sim`).

## CAM: V-Carve's sketches and text

Two inputs of an operation, the V-Carve's letters and a command:

- `{"kind": "sketch", "sketch": "F5"}`: every closed area of a sketch in
  one pick, its outline set (the regions at an even nesting depth, holes
  and islands even-odd, as the profiles query's outline set has them), as
  the sketch is at each evaluation, so that curves and texts drawn,
  edited or deleted later carry over. Any 2D operation takes it, not the
  3-axis ones. Refused in words when its closed curves cross ("Curves of
  a sketch of the operation cross each other, so its areas are not known:
  repair the crossing or pick its profiles one by one.") or it has no
  closed area ("A sketch of the operation has no closed areas.").
- `{"kind": "text", "text": {"words", "font", "font_file", "height",
  "angle", "align", "valign", "bold", "italic"}, "at": <reference>}`: a text typed in a
  V-Carve, kept with the operation (only a V-Carve takes it: "Only a
  V-Carve carves a typed text: pick a sketch text for this operation.";
  `words` not blank: "The typed text has no words."). It is laid out as a
  sketch text (`mitcad_sketch::text::layout`, the design's fonts):
  `height` its em (mm, a number or an expression), `angle` its turn from
  the work X (degrees), `align` `left` (default), `center` or `right`,
  `valign` `baseline` (default), `bottom`, `middle` or `top`. `at` is a
  point (a vertex, a sketch point, `{"point": [x, y, z]}`): the anchor;
  a planar face level with the work plane: the middle of its outlines; or
  one straight or round edge or sketch curve level with the work plane:
  the text runs along it, read left to right (along a line from its left
  end; over the top of an arc or a circle from its other end, so that it
  stands upright; under the bottom as drawn), `align` along it, `valign`
  the height on it, `angle` not used. Its ink (the regions inside an odd
  number of its glyph contours) is carved.
- The typed text's font is `font`, an installed family (left out: the
  bundled default font; one that is not installed is kept and drawn in the
  default font), or `font_file`, a font file. A command gives
  the file's path (`.ttf`, `.otf`, `.ttc`, `.woff`, `.woff2`); the design
  keeps `font` (the file's family), `font_file` as `{"path", "licence"}`
  and the outlines of the letters, which `cam_operations` leaves out. An
  edit that gives the same file, by its path or as `cam_operations` answers
  it, with the same words and style keeps the letters without reading the
  file; new words or another style need the file's path and read it. A path
  that came with a design file is never read. Refused in words: "The font
  file of the typed text cannot be read: choose another font or font file."
  and "The letters of the typed text are not stored with the design in its
  font file: choose the font file again." Through MCP a path is refused, as
  for a sketch text.
- Letters: the regions of a whole sketch text (`r{t<n>}`) and of a typed
  text are carved in the text's order (left to right for a left-to-right
  script), and where a letter's stroke is narrower than the V-bit's flat
  tip the note names the letter and the text's height ("Strokes of the
  letter “a” of the text 10 mm high are narrower than the V-bit's flat
  tip: they are not cut there. Use a V-bit with a smaller tip or a larger
  text."); other areas keep the general note. The way into a corner or a
  sharp tip, which no flat tip reaches, is no narrow stroke.
- `cam_operation_text_to_sketch` (Edit as Sketch, the field
  `operation`): the operation's typed text made a sketch of its own in the
  design's root, on the work plane at the text's height (the sketch's x
  and y the work's), a text along an edge or curve along a fixed
  construction copy of it; the input becomes that sketch's whole text
  (`r{t<n>}`), so the V-Carve carves the same and follows edits of the
  sketch. One undo step (`Edit V-Carve 1 Text as Sketch`). Answers
  `{"sketch": "F7", "text": "t1"}`; refused when the operation has no
  typed text ("The operation has no typed text to edit as a sketch.").
- A DXF layer is not offered as a pick: Insert DXF keeps no layer on the
  sketch's curves (`mitcad_sketch::dxf::insert_drawing_as`). A layer goes
  into a sketch of its own (Insert DXF's one sketch per layer,
  `sketch.import_dxf_layers`), which is then picked whole.

```json
{"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {"type": "v_carve"}, "tool": 3, "inputs": [{"kind": "sketch", "sketch": "F5"}, {"kind": "text", "text": {"words": "MitCad", "height": 10, "align": "center"}, "at": {"body": "F2.b0", "face": "F2:end(r{c1})"}}], "depths": {"top": 0}}}
```

```json
{"cmd": "cam_operation_text_to_sketch", "operation": 4}
```

Tests: `v_carve_5836_tests.rs` (`core/model-tests/cam`: a whole sketch
even-odd, live text and whole-sketch edits after save and reopen,
typed text at a point and along a line, Edit as Sketch and its undo),
`v_carve_font_file_6177_tests.rs` (beside it: a typed text in a font file,
without a font and in a missing family),
`typed_text_tests.rs` (`core/model-cam/src/document/cam`, where a typed text
runs) and `letters_too_narrow_for_the_tip_are_named_with_the_text_height`
(`core/cam/src/ops/vcarve_tests.rs`); the panel in
`tools/ui-cam-v-carve-test.sh`.

## Waterline Finishing's Ramp

The operation kind `waterline_finish` takes `ramp`, `{"angle",
"max_stepdown", "feed"}` (values as the other CAM values: `angle` an
angle, `max_stepdown` and `feed` lengths, `feed` per minute): the tool
goes down round each wall in one long ramp in place of level by level.
Left out, it cuts at constant heights. Given with the whole `kind`, by
`cam_operation_add` and `cam_operation_edit`.

```json
{"cmd": "cam_operation_add", "setup": 1, "operation": {
  "kind": {"type": "waterline_finish", "slope": "45 deg",
           "ramp": {"angle": "2 deg", "max_stepdown": "0.5 mm"}},
  "tool": 1, "depths": {"step_down": "1 mm"}}}
```

- Round and round each wall, following its outline as it changes with the
  height, never steeper than `angle` and never more than `max_stepdown` a
  lap (`depths.step_down` when left out). The laps going down run at
  `feed` (the cutting feed when left out).
- `depths.step_down` is still the height between the levels at which the
  walls are compared: where a wall's loop splits, or loops join, between
  two levels the ramp ends on the upper one, and each loop below starts a
  ramp of its own from that height. A ledge between two levels ends the
  ramp just above it in the same way.
- Each ramp ends with one lap round level, at the cutting feed. The tool
  goes down beside the wall at the plunge feed and moves in to it level,
  and out again before it lifts; only where there is no room beside the
  wall it goes down on it.
- With a `slope` or a boundary the tool lifts over the stretches of the
  laps they leave out.
- Refused by Generate: an `angle` not more than 0 or not less than 90
  degrees ("The ramping angle must be more than 0 and less than 90
  degrees."), a `max_stepdown` or a `feed` of zero or less, a
  `max_stepdown` longer than the tool's flutes, and values that need more
  than 10 000 laps down one wall ("The ramp needs too many laps to go
  down the walls: make the ramping angle or the maximum ramp stepdown
  larger.").

Code: `core/cam/src/ops/waterline/ramp.rs`,
`core/model-cam/src/document/cam.rs` (`cam_engine_options`). Tests:
`core/cam/src/ops/waterline/ramp_tests.rs` (a cone, a box with a draft
angle, two bosses that join, a ledge, a slope limit and a boundary),
`core/model-tests/cam/src/waterline_ramp_6016_tests.rs` (through Generate,
the post and Simulate).

## CAM: Horizontal Finishing

`{"type": "horizontal_finish"}` finishes the level areas of the bodies,
each at its own height, after 3D Roughing (the design in
[docs/cam.md](../../../../docs/cam.md), "3-axis machining"). It is added
and edited with `cam_operation_add` and `cam_operation_edit` like the
other [3-axis operations](#cam-3-axis-operations) and has no fields of its
kind.

- **Inputs:** `body` for each body machined (the setup's bodies when none
  is given); `face`, the floors to finish (every level area when none);
  `region` (sketch profiles), the boundary the tool's center stays within
  (none: anywhere). A face names a floor and does not keep the center
  inside it, unlike the other 3-axis operations' Boundary faces; it must
  be planar and level with the work plane, else generating fails in words.
- **Fields:** `stepover` (at most the width the tool's end cuts flat; 40 %
  of it when left out), `stock_to_leave` (the walls'),
  `axial_stock_to_leave` (the floors'; 0), `direction`, `depths.top` (the
  stock's top) and `depths.bottom` (the stock's bottom; areas below it are
  not cut), `heights`, `cutting`. No `step_down`: one pass over each area.
- **What it does:** each level area facing up between the bottom and the
  top gets a pocket's loops where the tool rests no higher than the area
  and the flat of its end reaches it: off the walls by the stock to
  leave, up to where a fillet at the floor's edge begins, and out over an
  open edge by the tool's radius. Between loops the tool goes straight at
  the floor where that way is clear, else over the retract height and down
  at the plunge feed. Highest areas first. A level strip that is only a
  piece of a curved face's mesh is no level area.
- **Tools:** a flat or bull nose end mill; a ball end mill is refused:
  "The operation needs a flat or bull nose end mill; this tool's end is
  not flat."
- **Said in the operation's `notes`:** "At least one level area is too
  narrow for the tool and is left as it is: finish it with a smaller
  tool."
- **Refused in words:** no level area between the top and the bottom, none
  the tool fits onto, none within the boundary; ramp and helix entries.

Code: `core/cam/src/ops/horizontal.rs`, `Surface::level_areas`
(`surface.rs`), `core/model-cam/src/document/cam/horizontal.rs`. Tests:
`core/cam/src/ops/horizontal_tests.rs`,
`core/model-tests/cam/src/horizontal_finish_6015_tests.rs`.

## CAM: Helical Bore

A Helical Bore mills round holes and round pockets to size: in each hole
the tool goes down a helix from the top to the bottom and once round level
there. A hole too wide for one helix is cleared by helices from the middle
out, so no core is left standing in a blind hole; a finishing pass, when
asked for, is one more helix at the wall after them.

```json
{"cmd": "cam_operation_add", "setup": 1, "operation": {
  "kind": {"type": "helical_bore", "pitch": 1, "finish": {"stock": 0.1, "feed": 400},
           "holes": {"mode": "diameter_range", "min": 8, "max": 30}},
  "tool": 1}}
```

### A Helical Bore's kind

- `pitch` (Pitch, a length): the most each turn goes down. `angle` (Ramping
  Angle, degrees): the steepest the tool's center goes down. Both are
  limits: with both given the shallower holds, turn by turn the same. With
  no `pitch` a turn goes down at most the smaller of the tool's flute
  length and diameter; with neither the angle is 3 degrees; a `pitch` alone
  has no limit of angle.
- `finish` (Finishing Pass; left out: none) `{stock, feed}`: what the
  roughing leaves on the wall for it (0.1 mm when left out, at most a
  quarter of the room beside the tool) and its feed (the cutting feed when
  left out). `{}` is a finishing pass with both by default.
- `holes`: more holes by a rule, as a Drill's ([Hole Selection on
  Drill](#hole-selection-on-drill)).
- Of the operation's own fields it uses `depths` `top` and `bottom`,
  `heights`, `stepover` (how much wider each next helix is; 0.4 of the
  width the tool's end cuts flat when left out), `stock_to_leave` (the
  walls), `axial_stock_to_leave` (the floor) and `direction` (climb:
  counter-clockwise). It has no `step_down`, entry, leads or tabs ("A
  Helical Bore has no Stepdown: its Pitch and Ramping Angle set how deep
  each turn goes.").

The holes are cut the nearest next, from the work zero. The tool feeds
down only over a hole, from the Feed Height to the top; every move down in
the material is a helix. Down it goes no faster than the Plunge Feed:
a steep helix is slowed to it. After the level turn it leaves the wall in
a half circle and lifts in the middle.

### A Helical Bore's holes and their bottoms

- Inputs: `point` inputs at a hole's wall (a cylindrical face), a circular
  edge or a sketch circle (`{"sketch": "F3", "curve": "c1"}`); also
  `edges` and `curves` that are whole circles, and a `face` or `region`
  whose outline is one circle. A hole is as wide as what is picked.
- With `depths.bottom` left out each hole goes to its own bottom: a wall to
  where it ends, a hole through the setup's bodies to the stock's bottom, a
  circular edge that is no hole's to the level floor inside it. A sketch
  circle does not tell ("A sketch circle does not tell how deep its hole
  is: set Bottom for this selection.").
- `cam_operation_auto` gives `bottom` as `{value, source}` (`blind_hole`,
  `stock_cutout`, `picked_floor`) or, for holes of different depths, `{min,
  max, source: "picks_by_hole"}`; and `bore_angle` (`default`, or `{source:
  "none"}` beside a `pitch`), `bore_pitch` (`angle`: what the angle gives
  in the widest hole) and `bore_finish_stock` (`default`).
- A change of a body or sketch the holes are read from puts the toolpath
  out of date.

### What a Helical Bore refuses

- A tool as wide as a hole or wider ("The tool is as wide as the hole or
  wider: a helical bore needs a tool narrower than the hole.", with the
  hole's place).
- A pitch longer than the flutes ("Each turn of the helix goes deeper than
  the tool's flutes are long: make the pitch smaller."), a hole deeper than
  the tool sticks out of its holder.
- A tool other than a flat or bull nose end mill.
- A stock to leave or a finishing stock that takes all the room beside the
  tool, a stepover wider than the tool's flat, a helix of more than 10 000
  turns.
- A pick that is no round hole along the tool, a covered hole or material
  in the way inside it ("Material of the part is in the way inside a picked
  hole."), a boss inside a picked circle.
- A `bottom` deeper than a blind hole that `holes` found ("Hole Selection
  found a hole less deep than the Bottom: leave the Bottom empty, so that
  each hole is cut to its own.").
- A lathe setup, live tools too, in the words of any milling operation that
  does not go there.

### Helical Bore in Make Hole Operations

In `cam_hole_plan` a group without a thread that no drill at hand fits has
`bore`: `{number, name, from, place, diameter}`, the end mill of the setup
or the machine that bores it (the widest up to 0.8 of the hole, else the
widest that fits, reaching the floor). The group is planned as a Helical
Bore (`operation: "helical_bore"`, named `Bore Ø…`, with a finishing pass,
each hole to its own bottom) when `tools` chooses an end mill for it, and
without a choice when its holes are larger than every drill. It gets no
Spot.

### The helix in the programs

The moves are whole turns with Z going down: one G2 or G3 line a turn on
every milling post that writes arcs (two half turns where the controller
takes no whole turn), short lines where the setup's post has `arcs` off.
Simulate, the collision check and the program check read them as any
toolpath's.

Code: `core/cam/src/ops/helical_bore.rs`,
`core/model-cam/src/document/cam/bore.rs`. Tests:
`core/cam/src/ops/helical_bore_tests.rs` (blind holes 1.05 and 3 times the
tool, a through hole, two sizes nearest first, the refusals, the programs),
`core/model-tests/cam/src/helical_bore_6014_tests.rs` (picks, Hole
Selection, bottoms, Auto values, refusals, the posts, Make Hole
Operations).

## CAM: Thread Milling

A Thread Milling cuts a thread in drilled holes or on round bosses with a
thread mill going round on the thread's helix, in passes of growing depth.

```json
{"cmd": "cam_operation_add", "setup": 1, "operation": {
  "kind": {"type": "thread_mill"}, "tool": 7,
  "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": "F2:hole0.wall"}}]}}
```

### A Thread Milling's kind

- The thread, one of:
  - nothing: the one the design has on the picked holes or bosses (its size,
    hand, start and depth; [The threads CAM reads from the
    design](#the-threads-cam-reads-from-the-design));
  - `thread` `{standard, designation}`: a size of the thread table
    (`thread_sizes`);
  - `diameter` (the major diameter) and `pitch`, with `starts` (1).
- `side` `inside` or `outside`; left out: outside when the pick is a boss's
  wall, else inside. `left_hand` true or false; left out: the hole's own
  thread's hand, else right.
- `depth` (a length on the radius): left out, what Turn Threading cuts for
  the thread and the cutter (`cam_thread_standard`). `tip_radius`: a
  partial-profile cutter's, in place of the tool's.
- `passes` (1 to 50; left out: by the stock's material and the tool's
  diameter), `constant_area` (each pass cuts as much instead of going in as
  deep), `spring_passes`.
- `break_through` (a length): how far a through hole's thread goes on; left
  out: a pitch.
- `holes`: more holes by a rule, as a Drill's ([Hole Selection on
  Drill](#hole-selection-on-drill)); `same_thread` takes the holes tapped
  alike.
- `already_drilled`: the holes, or the room round the bosses, are there
  though no earlier operation of the setup cuts them.
- Of the operation's own fields it uses `depths` `top` and `bottom`,
  `heights`, `stock_to_leave` (the Allowance on the depth, less than 0 for a
  looser thread) and `direction`. It has no `step_down` or `stepover`.
- The tool is a `thread_mill`: with a `pitch` its rows of teeth cut that
  many threads a turn. The spindle turns the way its `left_hand` says.

Inputs are a Helical Bore's ([its
holes](#a-helical-bores-holes-and-their-bottoms)) and round bosses' walls,
not both in one operation.

### A Thread Milling's worked out values

`cam_operation_auto` gives `thread_name` `{value, source, inside,
left_hand}` (`source` `model`, `table` or `set`), `thread_diameter`,
`thread_crest` (the diameter it starts from) and `thread_pitch`,
`thread_depth` (`thread` or `set`), `thread_passes` `{value, each, source}`
(`material` or `set`) and `bottom` (`thread`, `set`, or `{min, max, source:
"picks_by_hole"}`).

### What a Thread Milling refuses

- A pick without a thread when none is given (a copy at another size that no
  size of its thread's series suits says so), holes of different threads,
  holes and bosses together, a taper pipe thread.
- A tool that is no thread mill, one as wide as the hole, one whose rows are
  of another pitch, one that sticks out less than the thread is deep, and one
  whose shank is as wide as the hole, or wider than the thread mill, and
  starts above less than that depth.
- Holes not drilled, or a boss's surroundings not cut, by the setup's
  operations before it, unless `already_drilled`.
- A narrower step above the thread, a round edge or a sketch circle without
  `depths.bottom`, a lathe setup.

The operation's `notes` tell of a cutter's angle that is not the thread's, a
hole or boss far from the thread's size, and a shank that can rub on the
thread.

Code: `core/cam/src/ops/thread_mill.rs`,
`core/model-cam/src/document/cam/thread_mill.rs`. Tests:
`core/cam/src/ops/thread_mill_tests.rs`,
`core/model-tests/cam/src/thread_mill_tests.rs`.

## CAM: Round Finishing

A 3-axis operation (the others in [CAM: 3-axis
operations](#cam-3-axis-operations), whose bodies, boundary, defaults and
refusals it shares) that finishes round shapes: domes, bowls, bosses,
wheels.

`{"type": "round_finish", "pattern", "center", "outside_in",
"stepover_radius", "slope"}`:

- `pattern`: `spiral` (the default), one continuous pass, its turns evenly
  at most the operation's `stepover` apart; or `radial`, passes along
  radii at most the stepover apart at the boundary's farthest point,
  thinned toward the center so that none comes closer to another than 0.4
  of the stepover.
- `center`: a `{"kind": "point", "at", "occurrence"}` input (a vertex, a
  circular edge's center, a sketch point, a point); the middle of the box
  round the boundary when left out. On a nest's sheet each boundary takes
  the nearest copy's center.
- `outside_in`: true runs from the edge to the center (radial passes too),
  left out from the center out.
- `stepover_radius` (a length, more than 0; radial): how far from the
  center the radii are the stepover apart.
- `slope`: cut only where the surface is at most this steep (degrees from
  the horizontal); every slope when left out.

The operation's `stepover` is a tenth of the diameter when left out,
`direction` is climb or conventional (climb: the material not finished
yet on the right of the travel), `depths.bottom` the lowest the tool goes
where nothing is under it; `depths.step_down` is not used. Radial passes
are all cut the same way, so the tool goes up to the retract height
between them. The tool: a flat, ball or bull nose end mill or a tapered mill
with a ball tip (its default stepover a tenth of the tip). A center whose
point moves marks the toolpath out of date.

```json
{"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {"type": "round_finish", "pattern": "radial", "center": {"kind": "point", "at": {"sketch": "F3", "point": "p1"}}}, "tool": 3, "stepover": 0.4, "inputs": [{"kind": "face", "body": "F2.b0", "face": "F2:end(r1)"}]}}
```

Refused in words: a center that is not a point ("The Center of a Round
Finishing is a point: pick a vertex, a round edge or a sketch point."), a
stepover radius not more than 0, nothing to cut ("The round finishing has
nothing to cut within its boundary."), on a nest's sheet a center on none
of its parts, or on several copies without a boundary to tell them by.

Code: `core/cam/src/ops/round.rs`, `core/model-cam/src/document/cam/round.rs`.
Tests: `core/cam/src/ops/round_tests.rs`,
`core/model-tests/cam/src/round_finish_6017_tests.rs`.

## CAM: Copies of operations and setups

Copy and Paste of operations and of a whole setup, in one design or
between two, each as one undo step.

| Command | Fields | Result |
|---|---|---|
| `cam_operations_paste` | `setup` (the setup the copies go into), `operations` (ids of this design's operations) or `copied` (another design's operations, each whole as that design's `cam_operations` gives it), `index` (the first copy's place; last when left out), `machine` (put into the design first, as `cam_machine_put` puts it) | `{setup, operations, follows_none, needs_picks, needs_tabs, left_out, patterns_left_out}`; undo `Paste CAM Operations` |
| `cam_setup_paste` | `setup` (a setup of this design) or `copied` (another design's, whole as that design's `cam_setups` gives it), `name` (the copy's; the next free one when left out), `machine` | The same, `setup` the copy's id; the copy is the last setup; undo `Paste CAM Setup` |

- **What follows what.** Copies made together keep following each other: a
  rest machining (Rest Machining, or Adaptive Clearing's and 3D
  Roughing's) follows the copy of its chosen operation, a V-Carve
  Clearance clears for the copy of its V-Carve, and a copied setup's
  toolpath patterns and manual G-code name the copies. A copy put into its
  original's setup without the operation it follows follows the same one
  as the original. Otherwise it follows none, its name is in
  `follows_none`, and Generate refuses it until one is chosen. The same
  holds for `cam_operation_duplicate`, `cam_template_insert` (where the
  name is in `needs_picks`) and the setups `nest_parts` makes from a
  template.
- **In the same design** the copies keep their picks; into another setup a
  points profile stays behind (the operation is in `needs_picks`), unless
  its setup is pasted. `operations` are pasted in the order their setups
  have them, whatever order they are named in. Into another setup each is
  checked as a move into it is (its tool on that setup's machine, the
  flips). Names are the next free ones, as `cam_operation_duplicate` gives
  them.
- **From another design** (`copied`) nothing that names something of that
  design comes along: picks but the stock, entry and predrill positions, a
  Round Finishing's center (the operation is in `needs_picks`), holding
  tabs at picked positions (the contour then has none: `needs_tabs`), a
  points profile unless its setup is pasted. An operation that cuts a
  Router Edge is not pasted (`left_out`); manual G-code after it follows
  the operation before it. A setup also leaves its bodies, fixtures, stock
  body, work zero and axes and `placement`. A direction or an axis its
  toolpath patterns pick comes in the numbers it was worked out to
  (`directions`, `center`); where it was not found, the direction goes
  along the work X or Y (the pattern's name is in `needs_picks`) and the
  pattern round the axis is not pasted (`patterns_left_out`). The ids in `copied` serve only
  to tell what follows what. `tool` is a number on the machine of the
  setup pasted into; give `machine` with the tools it lacks. A name the
  design has becomes the next free one.
- Refused, the design unchanged: neither or both of the two sources, an
  operation or setup the design does not have, a place between a toolpath
  pattern's operations, a full setup, and operations that all cut Router
  Edges of the other design.

```json
{"cmd": "cam_operations_paste", "setup": 2, "operations": [3, 4]}
{"cmd": "cam_setup_paste", "setup": 1, "name": "Setup 1 (copy)"}
```

Code: `core/model/src/cam/copied.rs` (`NewIds`, the one mapping of ids),
`core/model-cam/src/document/cam/paste.rs`. Tests:
`core/model-tests/cam/src/paste_6618_tests.rs`,
`tools/ui-cam-paste-test.sh`.

## Bend Board: `bend_board`

```json
{"type": "bend_board", "bends": [{"kerf_cuts": "F2", "amount": 100}]}
{"type": "bend_board", "fixed": "other_end",
 "bends": [{"kerf_cuts": "F7", "amount": "bend"}, {"kerf_cuts": "F9", "amount": 50}]}
```

Bends a board that earlier Kerf Cuts features cut (see [Kerf Cuts](#kerf-cuts-kerf_cuts)),
treating each kerf as a hinge in the wood left under it. The result is
real geometry: one solid under the board's body id, later features and
other components can use it, and the faces keep their names (the pieces of
a face the bend splits get `#k`), so a face named on the bent board names
the same face at every Amount. The Kerf Cuts stay as they are: rolling the
marker back before the Bend Board, or suppressing it, gives the flat board.

**The bends.** `bends`, at least one (`Bend Board needs at least one Kerf
Cuts to bend`), each `{"kerf_cuts": <uid>, "amount": <value>}`:

- `kerf_cuts`: an earlier Kerf Cuts feature (`Box1 (F1) is not a Kerf Cuts
  feature`), listed once (`KerfCuts1 is listed more than once`), all of one
  board (`KerfCuts2 cuts another body than KerfCuts1: a Bend Board bends one
  board`), and not one an earlier Bend Board bends (`KerfCuts1 is already
  bent by BendBoard1: change its Amount there`). Of two Bend Boards of one
  Kerf Cuts, however they came about, the later one in the timeline fails with
  these words.
- `amount`: how far that Kerf Cuts' bend is made, in per cent from 0 (flat)
  to 100 (its target angle), a plain number without a unit (also in a
  design in inches), and a value slot: a parameter or a Configuration row
  moves the board between flat and bent. Out of range it is refused when
  typed, and a parameter later set out of range fails the feature (`the
  bend board's amount must be from 0 to 100, got 120`).

`fixed` (`from_end`, default, or `other_end`): which end of the row of
hinges stays where it is. The From end is the first bend's From (the end
its Kerf Cuts measured from).

**The hinges.** Each kerf of a Kerf Cuts bent by `amount` turns by
`α = amount / 100 · θ / n` (θ the Kerf Cuts' angle, n its kerfs) about its
pivot line, closing the kerf: the face cut into ends up inside the bend.
The pivot line runs along the kerf, where it crosses the board's centre
line, at a depth that follows the Kerf Cuts' `kerfs_close`, so that the
kerfs close as the layout counted them:

| `kerfs_close` | Pivot depth |
|---|---|
| `touching` | the kerf's depth `d` (the bottom of the kerf) |
| `glue_gap` with `glue_gap` > 0 | `d` |
| `glue_gap` without `glue_gap`, or 0 | `T`, the board's outside face |

The board is split at each hinge by a rectangle in the plane of the pivot
line, just larger than the board there: along the kerf over the board's
whole width as its Kerf Cuts measured it (its bounding box across the
board, so that long edges chamfered, rounded or rabbeted are split too),
across from the face cut into to the far face (never an endless plane,
which would also cut a leg an earlier bend turned past it), each segment
between two hinges is moved rigidly (the fixed end's segment stays, each
further one turns with every hinge between it and that end; a segment that a
window or a slot parts into strips is all of them), the wood
under a kerf whose pivot lies inside the board is filled by the board's
own section there turned about the pivot line by α (an exact sector, its
edges' chamfers and rounds too), and all is united. Wood across the kerf or
in it is not stretched: its halves close on each other. With the pivot on the
outside face there is no fill: the segments overlap a little on the inside
and the union takes the overlap in.

**Several bends.** One Bend Board bends several Kerf Cuts of a board, each
by its own Amount, when their kerfs are parallel (`KerfCuts2's kerfs are not
parallel to KerfCuts1's: bend them with a Bend Board each`); their hinges
form one row along the board, and the kerfs of one may not lie between two
of another (`KerfCuts2's kerfs lie between KerfCuts1's`) nor overlap a
kerf of another, closer to it than half their widths at the face together
(`KerfCuts2 has a kerf where KerfCuts1 has one`). A Kerf Cuts on
the opposite face turns the other way, closing its own kerfs: one Bend
Board makes a Z, up and down. Kerf Cuts left out can be bent by a later Bend
Board on the already bent board: each Kerf Cuts' kerfs are taken where the
Bend Boards between it and this one moved them (`KerfCuts2's kerfs cross a
bend BendBoard1 already made` when an earlier bend split them). A kerf
reaches as far as the wood it was cut into, not on over a notch, so that a
tray whose flaps' kerfs were all cut flat bends in any order. Notches and
windows cut after the Kerf Cuts count as well, as they were on the board
right before the first bend or switch after it; those cut while the board is
bent count as they would be on the board made flat. Where it cannot be made
flat, the message goes on `: a notch where they end has to be cut before the
board is bent, as it cannot be laid flat now: …` with the reason, and for a
board scaled since then `: Body1 is no longer the board BendBoard1 bent`.
Wood joined later never makes a kerf longer. A Kerf Cuts
made after a Bend Board, on a straight leg of the bent board, is taken as
it is. The Kerf Cuts of one Bend Board must lie on one straight stretch of
the board, the first one's face or the face opposite (each pivot no
farther from the first's face than the board is thick): two on either
side of a bend an earlier Bend Board made, or one made afterwards on a leg
it turned, are refused (`KerfCuts1 and KerfCuts3 lie on either side of a
bend BendBoard1 made: bend them with a Bend Board each`; on a board made
bent, or bent by several Bend Boards before, `KerfCuts3 is not on the
board's straight stretch that KerfCuts1 is on: bend them with a Bend Board
each`).

**Slanted kerfs and helices.** A Kerf Cuts with a kerf angle ψ turns about
its slanted kerfs, so the bent board winds as a helix. The hinges of one
Bend Board must be parallel: on the opposite face, slanted kerfs that are
parallel to the first's have the other hand (the message adds `(on the
opposite face, parallel kerfs need the other hand)`). A kerf that runs out
through the board's end is a hinge where it is in the board.

**Moved boards.** A Move/Copy or Align of the board between its Kerf Cuts
and its Bend Board is followed: the board bends where it is.

**Failures.** A Kerf Cuts that is suppressed, failed or has no result:
`Bend Board needs KerfCuts1, which failed` (`which is suppressed`, `which
has no result`). A board changed after its Kerf Cuts so that a kerf is no
longer where the Kerf Cuts cut it (the Bend Board looks for each kerf's
void, half its depth under the face, and finds wood): `KerfCuts1's kerfs
are not where it cut them: the board was changed after it`. A board changed
after its Kerf Cuts
so that the rectangle at a kerf no longer divides it (a cut through
the board across a kerf, a split), or leaves one of its strips undivided (a
kerf filled up past the face): `the board was changed after KerfCuts1:
the kerfs no longer divide it`. Wood joined to one leg only may reach over a
kerf, in its mouth and above the face, and goes with that leg; what stands
0.5 mm or less over the face there is refused in the same words. Wood added in a kerf after its Kerf Cuts,
past the pivot line: `the wood under KerfCuts1's kerfs cannot be turned: …`
with the kernel's reason. A union that is not one solid: `the bent board
does not come out as one solid`. A Kerf Cuts that cuts another board
than the first one's when the Bend Board is evaluated says so as `check`
does (`KerfCuts2 cuts another body than KerfCuts1: a Bend Board bends one
board`).

**The bend as a query.**

| Query | Fields | Result |
|---|---|---|
| `bend_board` | `uid` (a Bend Board feature), or `preview: true` for the previewed `add_feature` or `edit_feature` | `uid`, `name`, `status`, `fixed` and `error` (not with `preview`), and from the last evaluation `bends`, `hinges` and `axis`, below. Refused: `preview` with no Bend Board being previewed (`no Bend Board feature is being previewed`) |

`{"query": "bend_board", "uid": "F3"}`, `{"query": "bend_board",
"preview": true}`:

- `bends`, one per Kerf Cuts in the order given: `kerf_cuts` (its uid),
  `amount` (per cent), `turned_deg` (the angle bent, `amount` of
  `target_deg`), `target_deg` (the Kerf Cuts' angle), `hinges` (its kerfs),
  `per_hinge_deg` (α), `opening` (how open each kerf still is at the face,
  `w − 2·p·tan(α / 2)` for a kerf `w` wide at the face pivoting `p` under
  it, 0 when that is less: closed) and `radius` (the
  circle through its pivot lines, `spacing / (2·sin(α / 2))`; null for one
  kerf or a flat board) and `other_way` (`true` only when this Kerf Cuts is
  on the face opposite to the first bend's, so its hinges turn the other
  way; no key otherwise);
- `hinges`, in order along the row: `at` (the pivot's distance from the
  first bend's From end, where the board is now, measured along its `x′`,
  square to its kerfs: for square kerfs along the board, for slanted ones
  the Kerf Cuts' `positions`, not the `centers` on the centre line) and
  `kerf_cuts`; only `at`, not the pivots nor the segments' motions, which
  the feature keeps with its result for later Bend Boards and switches;
- `axis`: the direction the hinges turn about (along the first Kerf Cuts'
  kerfs, right-handed).

The bend is not kept in the result store; a design opened again bends the
board again.

Code: `core/model/src/features/bend_board.rs` (`bend_board/hinges.rs`),
`core/model/src/document/bend_board.rs`, `core/model-api/src/bend_board.rs`.
Tests: `hinges.rs` (the hinge math),
`core/model-tests/features-solid/src/bend_board_tests.rs` (mock kernel),
`tools/cli/tests/bend_board.json` (ctest `cli.bend_board`, OCCT: a V-fold
at 100, 50 and 0 % and Other End, blocklayer's pivot on the outside face, a
U in one and in two Bend Boards, a Z, a bounded split of a bent board, a
hole made flat, a helix and which way it winds, a curled board's lip, a
board cut apart under a kerf, an L's two legs refused, chamfered long
edges inside and outside, a Kerf Cuts on a bent board's outside, slanted
kerfs beside a helix's turns, also on a turned board, a hole on a kerf, two
legs of two Bend Boards refused, windows and forks cut before the bend).

## Flatten Board and Bend Again: `flatten_board`, `bend_again`, `switch_board`

```json
{"type": "flatten_board", "body": "F1.b0"}
{"type": "bend_again", "body": "F1.b0", "flatten": "F4"}
```

A board that Bend Boards bent is one body with two shapes, switched in the
timeline: a Flatten Board lays it flat, a Bend Again bends it back. The body
keeps its id, and wood cut or joined in either shape is cut or joined in
both. `switch_board`, below, adds the right one of the two.

| Feature | Field | Meaning |
|---|---|---|
| `flatten_board` | `body` | the bent board: the body the Bend Boards bent, or a copy of it Move/Copy made |
| `bend_again` | `body` | the flattened board, or a copy of it Move/Copy made |
| `bend_again` | `flatten` | the Flatten Board it undoes: the board's last switch between flat and bent (`Box2 (F5) is not a Flatten Board feature`) |

**What they do.** All bends in effect open together, and close together to
their Bend Boards' own Amounts, where the board is then: Move/Copy and Align
between the switches are followed, and a copy switches on its own. A board
nothing changed is the very board it was on the other side: flattened, the
one before its first bend; bent again, the one that was flattened.

Whatever feature changed the board, the wood gone or added goes with the leg
it lies in: a hole drilled through a bend is on the flat board what bending
turns into that hole. Bend Again turns a change's section in a hinge's plane
round the bend with the wood the bend stretches. Only the changes are bent,
so what was cut from that wood while the board was bent stays cut, except
where wood put back beside the hinge while the board was flat brings its
whole section round the bend again. Wood on one side of a bend goes with that
leg also where it meets the other one's wood in the hinge's plane. A change
of faces alone, with no wood gone or added (Split Face), is not on the other
shape; it is there again in the shape it was made in.

**How exact.** A kerf's outside stretches as the board bends. A hole of
diameter D drilled along a bend's bisector, centred on one hinge turning α,
is on the flat board, r below the pivot, `(D − 2·r·sin(α/2)) / cos(α/2)` wide
along the board, its walls leaning α/2:

| Hole of 10 mm | Flat width at the pivot | Flat width at the outside | Lean |
|---|---|---|---|
| 10° hinge, 3 mm of wood | 10.04 | 9.51 | 5° |
| 90° fold, 2 mm of wood | 14.14 | 10.14 | 45° |

That is the shape to machine. The leaning walls are exact in the model; a
three-axis router cuts them square. Real wood also squeezes on the inside of
a bend, which the model, pivoting where Bend Board does, leaves out.

Limits at the hinges:

- A cut wholly in the wood a bend stretches has no width on the flat board:
  Flatten Board warns, and Bend Again brings the cut back.
- The same pocket at a hinge leaves slightly different stretched wood when
  it is cut before the Bend Board and when it is cut flat after it.
- A flat board cut off exactly at a hinge keeps that hinge's stretched wood,
  a lip, once it is bent.
- With the pivot on the board's outside face (`kerfs_close` `glue_gap`
  without `glue_gap`), wood beyond that face under a hinge gets a turned
  section from Bend Again and none from Bend Board.

**Kerf Cuts and Bend Boards among the switches.** Kerf Cuts measures a
flattened board as a flat one. A Kerf Cuts made while the board is flat can
be bent by a Bend Board after Bend Again; before it a Bend Board is refused
(`Body1 is flattened by FlattenBoard1: bend it again first`). Kerfs cut on
the **bent** board that a later Bend Board must follow through another bend
or a switch must be parallel to the face the first bend's kerfs were cut
into: edge kerfs after a face bend are refused, and so are face kerfs after
an edgewise bend, and kerfs cut into a raised block or a thicker leg
(`KerfCuts3's kerfs are not found on the board as it was before BendBoard1
bent it`). Also refused: `KerfCuts3's kerfs cross a bend BendBoard1 made`,
and `KerfCuts3's kerfs cannot be followed through BendBoard2: the leg it
bends is not found on the flat board`.

**Refused.** The feature fails:

- Flatten Board: a board no Bend Board in effect bent, also when its Bend
  Board failed or is suppressed (`Body1 is not bent by a Bend Board`); a flat
  one (`Body1 is already flat`); a piece split off a bent board (`Body2 was
  split off a bent board and cannot be switched: copy the board with Move/Copy
  and cut each copy instead`); a board cut through at a hinge that held
  together only where a kerf closed (`the board is cut through under a kerf
  of KerfCuts1: flat, it would fall apart`).
- Bend Again: a board that is not flat by this Flatten Board (`Body1 is not
  flattened by FlattenBoard1`); a Flatten Board that is suppressed, failed or
  without a result (`Bend Again needs FlattenBoard1, which is suppressed`,
  `which failed`, `which has no result`); a board that only holds together
  flat (`Body1 would fall apart once it is bent: the wood of Box2 is joined
  to nothing there`).
- Both: a board scaled, mirrored or otherwise changed as a whole, and a
  mirrored or patterned image of it (`Body1 is no longer the board BendBoard1
  bent`; a Body Transfer of the board ends its switching with the same words:
  use Move to Component, which takes its features along); a body that has none of the board's wood left, such as a block that
  was joined to it, cut off again and kept the body's id (`Body1 has none of
  the wood of the board BendBoard1 bent`); wood joined across a bend (`Box2
  joins wood across the bend of KerfCuts1: join it to one side of the bend`;
  for Bend Again, wood with a part on neither leg, or that the bend would
  tear off wood that goes with the other leg); changes that cannot be carried
  exactly (`the changes made to Body1 since BendBoard1 cannot be told apart`,
  `the wood two parts of the board have in common cannot be told apart`, or
  the geometry kernel's own words; Bend Again also `the wood under KerfCuts1's
  kerfs cannot be turned: …`).

**Warnings**, the result standing: `Box2 cuts only the wood stretched by the
bend of KerfCuts1: there is nothing of it on the flat board`; `the wood Box2
added overlaps the board once it is flat` (`once it is bent`), the two
united. Wood joined to one leg that only touches another part of the board on
the other side, without overlapping it, unites with it without a warning.

**The switch.** `{"cmd": "switch_board", "body": "F1.b0", "to": "flat"}`
switches the board at the timeline marker; `to` is `flat` or `bent`. It is one
undo step, `Flatten Board` or `Bend Again`.

- It adds a Flatten Board or a Bend Again to the body's component and answers
  `{"added": "F5", "status": "ok"}`, with `warnings` as `add_feature` gives
  them.
- A switch that would fail adds nothing: the command is refused with the
  feature's message (`Box2 joins wood across the bend of KerfCuts1: join it to
  one side of the bend`), and the design and its undo and redo steps stay as
  they were. Only the switch's own failure refuses it, not that of another
  feature. (`add_feature` of either type keeps a feature that fails, as of any
  type.)
- It removes the board's last switch instead, answering `{"removed": "F5"}`,
  when nothing has happened to the board since: no feature between that
  switch and the marker names the board, has looked at it (a cut that misses
  it, an Envelope of its component) or changes it (a Move/Copy of it counts),
  and no feature in the timeline depends on the switch. A suppressed or
  failed feature between them always counts, whatever it is: what it will do
  is not known. A feature behind the marker counts when it names the board,
  or when it looked at the board or changed it as it was last built: it was
  made on the shape this switch gives. A copy's switch that goes on from its original is not removed
  for the copy. Nor is a switch removed while a CAM operation is `up_to_date`
  whose toolpath depends on the board itself and not only on the stock's box:
  for example one with a face or an edge of the board as its input, or one
  that machines its setup's bodies in 3 axes.
- So such a toolpath, out of date on the other shape, is `up_to_date` again
  without computing it once the board is switched back and nothing else
  changed it. (One that depends only on the stock's box is out of date only
  where the box is another.) A toolpath computed before the first Bend Board
  has to be computed once more on the flattened board. With toolpaths on both
  shapes only the one computed last comes back; where each is computed again
  after every switch, every switch stays and the timeline gets a new one each
  time.
- Refused, nothing added: `Body1 is already flat`, `Body1 is already bent`,
  `Body1 is not bent by a Bend Board`, `Body2 was split off a bent board and
  cannot be switched: copy the board with Move/Copy and cut each copy
  instead`, `body F9.b0 does not exist`.

**The boards as a query.** `{"query": "board_states"}` lists the bodies at
the timeline marker that a Bend Board bent, copies included:
`[{"body": "F1.b0", "shape": "flat", "last_switch": "F5"}]`. `shape` is
`flat` or `bent`; `last_switch` is the board's last Flatten Board or Bend
Again, a copy's maybe its original's, and null when it was never switched.

Code: `core/model/src/features/flatten_board.rs` and `bend_again.rs`,
`core/model/src/features/bend_board/pairs.rs` and `sections.rs`,
`core/model/src/document/board_switch.rs`,
`core/model-api/src/board_switch.rs`. Tests:
`core/model-tests/features-solid/src/flatten_board_tests.rs` and
`bend_again_tests.rs` (mock kernel), `tools/cli/tests/flatten_board.json`
(ctest `cli.flatten_board`, OCCT).

## CAM: Slope Finishing

A 3-axis operation (the others in [CAM: 3-axis
operations](#cam-3-axis-operations), whose bodies, boundary and refusals
it shares) that finishes shallow and steep surfaces in one go: loops or
parallel passes on the shallow ones, passes of constant height round the
steep ones.

`{"type": "slope_finish", "areas", "slope", "overlap", "exclude_flats", "contact_only",
"slope_from", "slope_to", "cusp", "order", "by_depth", "spiral_steep",
"shallow", "spiral_shallow", "angle", "both_ways",
"no_engagement_feed", "avoid_clearance"}`:

- `areas`: `both` (when left out), `steep` or `shallow`: only that kind
  of surface is cut.
- `slope`: the angle between shallow and steep (degrees from the
  horizontal, 5 to 85); 30 when left out. A face at just this angle goes
  one way as a whole.
- `overlap` (a length along the surface): how far the passes run on past
  the border; three stepovers when left out. The levels do not run on over
  the top of a wall, but with `areas` `"steep"`.
- `exclude_flats`: true leaves the level floors to Horizontal Finishing,
  and a note on the operation says so; left out they are cut too.
- `contact_only`: true ends the passes at a sharp edge with nothing to cut
  behind it: the boundary runs along the edge, or the face behind it is left
  out (`exclude_flats`, `slope_from`, `slope_to`). The edge itself is still
  finished. Left out the passes roll on over the edge as far as the boundary
  and the `overlap` let them, as in designs from before.
- `slope_from`, `slope_to`: only surfaces this steep are cut (degrees
  from the horizontal); 0 and 90 when left out. Refused unless the first
  is less than the second.
- `cusp` (a length): how high the ridges between the passes may be; 0.005
  mm when left out. It gives the operation's `stepover` and
  `depths.step_down` (0.346 and 0.3 mm with a 6 mm ball); each of them set
  is taken as set. The levels keep to it on walls of 60 degrees and more;
  from the split angle up to there their ridges are higher, up to three
  times at 30 degrees.
- `order`: `top_first` (when left out) cuts the walls and the shallow
  areas by their highest points, `steep_first` all the walls first,
  `shallow_first` the shallow areas first.
- `by_depth`: true cuts all the walls level by level; left out each wall
  is cut to its bottom before the next.
- `spiral_steep`: goes down round closed walls in one spiral; false by a
  short step down between the levels.
- `shallow`: `scallop` (when left out), loops that follow the area's
  outline, `stepover` apart along the surface, or `parallel`, straight
  passes `stepover` apart seen from above.
- `spiral_shallow`: true goes from loop to loop in one spiral; left out
  by a short step over.
- `angle`: the parallel passes' direction (degrees from the work X); 0
  when left out.
- `both_ways`: true cuts open passes round the walls to and fro.
- `no_engagement_feed`: the feed back over a pass just cut, where that is
  quicker than lifting; the cutting feed when left out. The low ways from
  cut to cut take it too, when left out the machine's `max_feed`.
- From cut to cut the tool goes up only 2 mm over the part and what may
  still stand, where this operation has cut the ground on the way before;
  else, below the setup's `clamp_height`, and where that way would come too
  near to the faces to avoid or leave the boundary, over the retract height.
- Faces to avoid are inputs `{"kind": "avoid", "body", "face",
  "occurrence"}`: nothing is cut, and no way from cut to cut goes, where
  the tool would come nearer to them than `avoid_clearance` (a length, 0
  when left out) or the stock to leave when that is more. They may be of
  any body, also of one that is not machined; the rest of the body is not
  avoided. With the clearance they must be under the retract height ("The
  faces to avoid reach up to the retract height with their clearance:
  raise it above them."). Only this operation takes them.
- It cuts everywhere, whatever the operations before it left, and does
  not go out of date with them. Where more than half the tool's diameter
  of stock stands in its way, `cam_generate` says so with a finding of the
  kind `stock` before the other findings ("Slope Finishing 1: not roughed
  before it: more than 3 mm of stock stands over the tool, the most at X12
  Y5 (9.4 mm). It is cut all the same."; behind a roughing "the roughing
  before it leaves more than 3 mm of stock over the tool, ..."), with the
  place, `at`, and `cam_post` with the same words in its `warnings`. In a
  pattern only the operations before it in that pattern count, as no other
  cuts at the copies ("not roughed before it in the pattern Plates: ...").
  It changes no toolpath and holds no program. Not on a lathe.

Without a boundary it covers the bodies all over, to the tool's radius
round them. `direction` is climb or conventional along the walls,
`depths.bottom` the lowest the tool goes. The tool: a ball or bull nose
end mill; a flat end mill only with both `stepover` and `step_down` set.
`cam_operation_auto` gives `slope`, `cusp`, `stepover`, `step_down` and
`overlap` as they come out.

```json
{"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {"type": "slope_finish", "cusp": 0.03}, "tool": 3}}
```

Refused in words: a split angle outside 5 to 85 degrees, a cusp height not
more than 0 or not less than the radius of the tool's corner, a flat end
mill without both spacings, a stepover wider than the tool, nothing to
cut, and more passes than there is room for: a stepover too small for the
area, or a step down of which more than 20,000 go into the depth.

Code: `core/cam/src/ops/slope.rs`,
`core/model-cam/src/document/cam/slope.rs`.
Tests: `core/cam/src/ops/slope_tests.rs`,
`core/model-tests/cam/src/slope_finish_tests.rs`.

## The threads CAM reads from the design

CAM takes the threads of a setup's bodies from the resolver of the
`interference` and `threads` queries, by body and face: a Hole
feature's or a Thread feature's, cosmetic or modelled, of this design, of a
linked one or of a library part, on the copies patterns and mirrors made and
on machined occurrences. On a copy at another size it is the size of the
thread's series that suits the copy. They are read once for each revision of
the design. That resolver takes a modelled thread of this design along with
its wall's history: the moves, scales and joins of the bodies it was on
since, so Threading and Thread Milling take it from a picked face there too.
It leaves out the modelled threads of a pattern's copies at another size and
of faces that a pattern put a Thread feature on by their places; `cam_holes`
reads those by the wall's name (`Document::wall_threads`).

- `cam_holes`: a hole's or a boss's `thread` is the one on its drilled wall
  (a boss's largest). Another step's is in that step, `steps[].thread`, the
  same fields. A copy whose original has a thread and that has none itself
  tells why in `thread_problem`, in words.
- `cam_turn_face` adds `thread` when the model has one on the face:
  `{standard, designation (both null for a size of its own), words ("M20x1.5
  LH"), pitch, diameter (the crest: the major diameter outside, the minor
  inside), hand: right|left, inside, starts, modelled, z_start, z_end}`, its
  own ends in the work's Z. Of a modelled thread the answer's own `z_start`,
  `z_end` and `diameter` are the thread's.
- `thread_notice` of an operation of `cam_setups` and `cam_operations`, and
  among the `values` of `cam_operation_auto`: a `turn_thread` or a
  `thread_mill` whose thread is not the one the model has on its picks.
  `{message, changes}`; `changes` go to `cam_operation_edit` as they are and
  take the model's thread. They are left out where the operation cannot cut
  it (Threading and a thread of several starts). A fit is no difference: a
  typed diameter within 0.35 of the pitch. `cam_post` lists the message among
  its `warnings`.
- `holes_notice` of an operation: a Hole Selection by `same_thread` that was
  saved by an earlier version, which did not read these threads, and finds
  other holes now: `{message, before, after}`, the numbers of its holes,
  until `cam_generate` has computed it. The
  file keeps `threads_told` on an operation that has nothing to tell.
- `cam_setup_sheet` writes under an operation's name the threads it cuts: a
  tap's holes', a Thread Milling's and a Threading's.
- An operation that reads a thread is out of date when the thread changes: a
  Hole feature's, a Thread feature's, or a linked design's after
  `update_link`.
- The `threads` query gives a modelled thread that was measured before it was
  cut its `wall`: the two ends of the bore or the shaft on its axis.

```json
{"query": "cam_operation_auto", "setup": 1, "operation": 4, "changes": {}}
```

```json
{"values": {"thread_notice": {
  "message": "The thread is M20x2 in the operation and M20x1.5 in the model.",
  "changes": {"kind": {"type": "turn_thread", "side": "outside", "pitch": 1.5, "diameter": 20,
    "thread": {"standard": "iso_metric", "designation": "M20x1.5"}}, "spindle": "cw"}}}}
```

Code: `core/model-cam/src/document/cam/model_threads.rs` and `holes.rs`,
`core/model/src/document/cosmetic_threads.rs` (`threads_on_bodies`). Tests:
`core/model-tests/cam/src/model_threads_7221_tests.rs` (mock kernel),
`tools/cli/cam-model-threads-test.py` (`cli.cam_model_threads`, OCCT).

## CNC library items and their places

Tool libraries, machines with their tool cribs, posts, holders, fixtures,
templates and cutting data are kept in the user's CAM library and in a
project's (`cam-library` in the project's folder), in the same folders and
file forms (docs/cam.md, "Where CNC items live").

**`library` and `project`.** `library` is `user` or `project`; `project` is
the project's folder, by default the project the design's file is in.

- A command that writes (`cam_holder_save`, `cam_fixture_save`,
  `cam_template_save`, `cam_template_delete`, `cam_cutting_data_put`)
  without `library` writes to the user's library.
- A command or a query that takes an item by its name or id
  (`cam_fixture_insert`, `cam_template_insert`, `cam_template_plan`,
  `cam_holders` with `name`, a tool's holder, a machine's post) without
  `library` takes the project's of the name, else the user's.
- A query that lists (`cam_fixture_library`, `cam_templates`) without
  `library` lists both, the project's first; each row has its `library`,
  its `path`, its `revision` and `shadowed`, true for a user's item whose
  name the project has too. `cam_holders`' `own` leaves such a one out
  unless `all` is true; a design's holder has `source_library`, the library
  that has one of its name, and `changed`, true when that one differs.
  `cam_library` and `cam_tool_libraries` have `revision` in their rows too.
- `cam_cutting_data` without `library` gives the user's file; `library` in
  the answer says whose it is. Its `used` is what the calculator uses for
  the design: `{mill_materials, router_materials, lists_from, shop, from}`,
  the project's numbers first and then the user's, one by one, `from`
  naming the library of each (`{<material>: {<number>: "project" or
  "user"}}`).

**Saves after another's.** `revision` is the start of the SHA-256 of the
item's file. A command with `expected_revision` (`expected_version` for a
machine, a tool library, a template or the cutting data) is refused when
the file is no longer the one read ("Shrink 20 was changed
elsewhere since you opened it: open it again and repeat the change."), and
writes nothing. Without it the command writes as it did before.

**What comes along.** A command that writes a machine or a tool library
into the project's library (`cam_machine_to_library`, `cam_library_put`,
`cam_library_tool_put`, `cam_tool_library_tool_put`, `cam_crib_add`,
`cam_crib_update`, `cam_item_copy`) also copies there the holders of the
user's own that its tools name and the post of the user's own the machine
writes with, unless the project has one of the name; `brought` in the
answer lists them: `[{"kind": "holder", "name": "Shrink 20"}]`.

### CNC library items: copy, rename, delete

These commands write library files. The design does not change and there is
no undo step.

```json
{"cmd": "cam_item_copy", "kind": "fixture", "id": "Vise", "library": "user", "to": "project"}
{"cmd": "cam_item_copy", "kind": "machine", "id": "tormach-1100m", "library": "examples", "to": "user"}
{"cmd": "cam_item_rename", "kind": "holder", "id": "shrink-20", "library": "user", "name": "Shrink 20 long"}
{"cmd": "cam_item_delete", "kind": "template", "id": "m-0123456789ab", "library": "project"}
```

| Command | Fields | |
|---|---|---|
| `cam_item_copy` | `kind` (`machine`, `post`, `tool_library`, `holder`, `fixture`, `template`), `id` (a fixture's name), `library`, `to`, `project`, `name`, `replace`, `expected_revision` | `{id, name, path, revision, replaced, brought}`: the item in the library `to`. With `to` the same library it is a duplicate, "Name (2)" unless `name` names it. Refused when `to` has one of the name, unless `replace`; `expected_revision` is then the revision read of the one replaced. `library` may be `design` for a holder the design keeps, and `examples` for one of MitCad's machines |
| `cam_item_rename` | `kind` (`holder`, `fixture`, `template`), `id`, `library`, `project`, `name`, `expected_revision` | `{id, name, path, revision}`. Refused when the library has one of the name, and for a holder that tools of the libraries' machines name |
| `cam_item_delete` | `kind`, `id`, `library`, `project`, `expected_revision` | `{}`: the item's file taken out. Designs keep the copies they have |

`{"query": "cam_item_uses", "kind": "holder", "id": "shrink-20", "library":
"user"}` says who uses an item: `{"design": [...], "libraries": [...]}` in
words, the design's setups on a copy of a machine, the tools that name a
holder or came from a tool library ("T2 6 mm on Shop router"), the machines
that write with a post.

### The cutters of a design command

`{"query": "cam_cutters", "for": "dogbone"}` lists the tools whose sizes a
design command can take: `for` is `router_edge` (router bits), `kerf_cuts`
(flat, bull nose and ball end mills, V-bits and chamfer mills), `dogbone`
or `mortise_tenon` (flat end mills and straight router bits). The answer is
`{"groups": [{"place", "kind", "name", "tools": [{"cutter", "number",
"diameter", "flute_length", "shape"}]}]}`: `place` is `design`, `project`
or `user`, in that order, `kind` `machine` or `library`; `number` is null in
a tool library. A group without a suitable tool is left out. `design` false
leaves the design's machines out, `libraries` false the libraries (no file
is read then); `project` as above.

### A feature's cutter

`router_edge`, `kerf_cuts`, `dogbone` and `mortise_tenon` take an optional
`cutter`, a row's `cutter` of `cam_cutters`: which tool the sizes were
copied from.

```json
{"type": "dogbone", "body": "F1.b0", "diameter": 6,
 "cutter": {"name": "6 mm flat", "key": "user/library/shop/t-0123456789ab", "kind": "flat",
            "sizes": {"diameter": 6, "flute_length": 22}}}
```

The feature is built from its own sizes alone: `cutter` changes no
geometry, has no value slots, and a library that changed or is not there
changes nothing. The panel compares `sizes` with the tool now and offers
the new ones. The preview report of a `dogbone` or a `mortise_tenon` has
`cut_depth`, how deep the cutter goes (mm), by which the panel marks
shorter tools.

Code: `core/model/src/cam/places.rs`,
`core/model-cam/src/document/cam/library_items.rs` and `cutters.rs`,
`core/model/src/features/cutter.rs`. Tests:
`core/model-tests/cam/src/cnc_places_7226_tests.rs`,
`core/model-tests/features-solid/src/dogbone_tests.rs`.

## CAM: the stock is a material of the design

A setup's `stock_material` (`cam_setup_add`, `cam_setup_edit`,
`cam_setup_work`) is one of

| Value | The stock is |
|---|---|
| `{"from": "body"}` | the Stock Body's material when the stock is a body that has one, else the one material of the bodies the setup machines, each as the `body_material` query resolves it. It follows them. A new setup starts with it |
| `{"material": "<id>"}` | a material of the design or a built-in one, picked by hand |
| `null` | not given: the operations take their tools' plain speeds |

The texts `"from_body"`, a material's id, and a cutting group's word of
before (`"aluminium_6061"`) are read too; a word means the built-in material
that cuts like it (`aluminum`). With `library` (`base`, `user`, `project`) and
`project` beside `setup` or `changes` the material is that library's item: it
is copied into the design, or the design's copy of it taken, in the same undo
step. Refused: "there is no material cheese".

A new setup without `stock_material` starts From Body; when its bodies have
no material, with the one picked for the newest setup of the same bodies. A
lathe's setups have none.

`cam_setups` gives the choice as `stock_material` (left out when not given)
and what it means now as `stock_material_now`, null when not given:

| Field | Meaning |
|---|---|
| `from` | `body` or `picked` |
| `id`, `name`, `appearance` | the material |
| `group`, `cuts_like` | its cutting group's word and name; null when it has none |
| `own_numbers` | it has cutting numbers of its own |
| `source`, `owner` | From Body: whose it is (`stock_body`, `body`, `component`, `design`), and that one's name |
| `missing` | why there is no material: `no_material`, `several`, `gone` |
| `body_material` | `{id, name}` of the bodies', beside one picked by hand |
| `warning`, `help` | what to see to, in words, and what helps: `choose` a material, `from_body`, `set_values` (its cutting values) |

`cam_setup_work` answers both for the fields asked, before anything is
changed; without `setup` and `stock_material` they are what a new setup
starts with. A warning stops nothing.

**Which speeds.** An operation's empty speeds take its tool's
`cutting_data` row for the material's group, else the tool's `cutting`. A
material with numbers of its own takes the tool's row for that material
instead: `design_cutting_data: [{material: "<id>", spindle_rpm, feed,
plunge_feed}]` of `cam_tool_put`, left out to keep the tool's (a row of
`cutting_data` whose `material` is no cutting group is taken as one). Such
rows stay in the design: `cam_machine_to_library`, `cam_library_tool_put` and
`cam_tool_library_tool_put` leave them out and say so in `note`, and
`cam_design_tool_update` keeps the design's.

**Out of date.** Not the material but the speeds an operation takes count in
its fingerprint: another material on the body makes exactly the operations
`out_of_date` whose speeds change.

**What a material cuts like** is its `machining`
([Materials](app-and-agents.md#materials)). The groups: `steel_1040`,
`steel_4140`, `stainless_304`, `stainless_316`, `aluminium_6061`,
`aluminium_7075`, `brass_c360`, `copper_c110`, `plastic`, `softwood`,
`hardwood`, `mdf`, `plywood`, `titanium_6al4v`, `cast_iron_gray`. They are the
keys of `cutting_data`, of the shop's `cam/cutting-data.json` and of the
calculator's table, and are no materials.

Designs of before gave a word; how it is read, and what an older MitCad does
with the new values: `docs/cam.md`, "The stock's material".

Example: a setup of the body's material, then stock of another alloy on
purpose:

```json
[
  {"cmd": "set_body_material", "uid": "F1.b0", "material": "aluminum"},
  {"cmd": "cam_setup_add", "setup": {"machine": "mill"}},
  {"cmd": "cam_setup_edit", "setup": 1, "changes": {"stock_material": {"material": "aluminum_7075"}}}
]
```

## CAM: Inlay

`{"type": "inlay", "half": "pocket" | "piece", "pocket_depth",
"bottom_gap", "surface_gap", "border_width", "walls": "sloping" |
"straight", "side_clearance", "sharp_corner_angle", "tolerance",
"flat_stepover", "preserve_order"}`, mills only ("An Inlay is cut on a
mill."): the pocket or the piece of an inlay, both from the same closed
outlines, each an operation in its own setup (docs/cam.md "Inlay").

- Inputs: as a [V-Carve](#cam-v-carve)'s, typed text and whole sketches
  too. The piece is cut from the outlines mirrored left to right (X) about
  the middle of their bounds together: everything round them within those
  bounds widened by `border_width`. It needs its areas at one height, or
  `depths.top`.
- `half` is `pocket` and `walls` `sloping` when left out.
- Lengths: `pocket_depth` more than 0, needed to generate ("Set the Inlay's
  Pocket Depth."); `bottom_gap` 0 or more and less than the Pocket Depth,
  0.5 mm when left out; for a piece `surface_gap` more than 0, 2 mm, and
  `border_width` more than 0, 10 mm; `side_clearance` 0 or more, 0.1 mm. A
  pocket goes `pocket_depth` deep, a piece `pocket_depth − bottom_gap +
  surface_gap`.
- `sharp_corner_angle` (170 when left out), `tolerance` (0.01 mm) and
  `flat_stepover` are the V-Carve's.
- `depths.step_down` is the Maximum Stepdown from the material's surface.
  A piece with sloping walls needs it ("An inlay piece is cut from solid
  material: set its Maximum Stepdown."), a pocket is one pass without it,
  and with straight walls it is the calculator's when left out.
- No `depths.bottom` or `stock_to_leave` ("An Inlay has no Bottom or Stock
  to Leave: its Pocket Depth and gaps set how deep it goes."); `stepover`
  with straight walls only.
- The tool: a V-Carve's with sloping walls, a flat end mill with straight
  ones ("Straight walls of an Inlay need a flat end mill."). Straight walls
  have every corner of both halves rounded to the tool's radius: use one
  diameter for both.
- Generate refuses a V-bit whose cone or flutes end before the whole depth
  ("The V-bit's cone is 3 mm high and has to reach 3.5 mm deep: use a
  larger V-bit or a smaller Pocket Depth or Surface Gap."), gaps narrower
  than its flat tip, and outlines that cross, overlap or share an edge. The
  setup then has no program, also not of its clearance tools alone.
- A [V-Carve Clearance](#cam-v-carve-clearance) clears for an Inlay as for
  a V-Carve: its `v_carve` is the Inlay's operation id.
- `cam_operation_auto` gives `inlay_bottom_gap`, `inlay_surface_gap`,
  `inlay_border_width` and `inlay_side_clearance` beside the V-Carve's
  values.
- A MitCad from before Inlay does not know this kind.

```json
[
  {"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {"type": "inlay", "pocket_depth": 5}, "tool": 3, "inputs": [{"kind": "region", "sketch": "F7", "region": "r{t2}"}], "depths": {"top": 0, "step_down": 1}}},
  {"cmd": "cam_operation_add", "setup": 2, "operation": {"kind": {"type": "inlay", "half": "piece", "pocket_depth": 5, "surface_gap": 1}, "tool": 3, "inputs": [{"kind": "region", "sketch": "F7", "region": "r{t2}"}], "depths": {"top": 0, "step_down": 1}}}
]
```

Code: `core/cam/src/ops/inlay.rs`, `vcarve.rs` (`InlayFit`),
`core/model-cam/src/document/cam/v_carve.rs`. Tests:
`core/cam/src/ops/inlay_tests.rs`,
`core/model-tests/cam/src/inlay_8015_tests.rs`.

## CAM: Slot Feedrate

On a Contour and a Pocket, in `cam_operation_add` and
`cam_operation_edit`:

- `slot_feedrate` (Slot Feedrate, a length per minute, more than zero: "The
  Slot Feedrate must be more than 0."): the feed where the whole leading half
  of the cutter is in material. Above the cutting feed it is the cutting feed.
  Null or left out: every cut at the cutting feed, the toolpath and its
  fingerprint as without the field.
- `feed_reduction` (Feed Reduction): `slots_only` (left out) slows only those
  cuts; `by_engagement` also those between: the cutting feed up to the
  engagement of the operation's own stepover (`acos(1 - ae / r)`; a Contour,
  which has none: of 40 % of the diameter), then down to the slot feedrate at
  180°, in eight feeds with both ends, rounded down. Not kept without a slot
  feedrate.

The ordinary cuts and the links at the cutting feed are slowed. Plunges, ramps,
helixes, a ramp down the contour and an explicit finish (the last of several
finishing passes, or any wall pass with a `finish_feedrate`) keep their feeds.
What counts as air is what is outside the setup's stock (a stock body's holes
too) and what the operation itself has cut: not what earlier operations
cut, nor another picked area of a Pocket. With a live tool on a lathe there is
material everywhere the operation has not cut. The path is the same, its lines
and arcs split where the feed changes; `cam_toolpaths`, `cam_timeline`,
`cam_simulate`, the durations and the program have the feeds.

Refused on the other operations: "Slot Feedrate is for contours and pockets."

Tests: `core/model-tests/cam/src/slot_feed_8014_tests.rs`,
`core/cam/src/ops/slot_feed_tests.rs`.

## CAM: the Sanity Check

`cam_sanity_check` gives a setup's report before its program is posted, as
one HTML page with its pictures in it (docs/cam.md "Sanity Check"), and
after posting compares the saved file with the program an earlier check
reviewed. The design is unchanged, and no toolpath is generated.

| Field | Meaning |
|---|---|
| `setup` | the setup |
| `design`, `version`, `labels` | as `cam_setup_sheet`'s; `cam_setup_sheet_labels` lists the report's words too |
| `resolution`, `max_nodes` | the stock's grid, as `cam_playback`'s |
| `leftover`, `tolerance` | Simulate's Leftover Stock and Tolerance (mm); left out, the operations' stock to leave when they all leave the same (else 0), and 0.05 |
| `reviewed` | the `reviewed` of an earlier answer: the program to compare with |
| `posted` | the file saved since: `{file, text or error, dialect, label, units, operations, copies}`, `operations` and `copies` only when some were posted; `files` (how many) for a program split by tool |

The answer is `{setup, title, html, passed, flags, compare, reviewed}`:

- `flags`: `[{level, check, message, operation, name}]`, the gravest first.
  `level` is `fail`, `look`, `unchecked` or `pass`; `check` is `setup`,
  `toolpath` (one for each active operation), `program`, `coolant`,
  `material`, `plunge`, `leftover` or `loose`; `operation` and `name` when it
  is about one operation.
- `passed`: every active operation is up to date and the program posts with
  nothing the post gate holds it for. Only then it has `reviewed`, `{text,
  setup, name, operations: [{id, name, copy}], dialect, label, units}`: the
  exact program. The model keeps none of it; whoever asks does, and keeps
  the one before when an answer has none.
- `compare`: `{state}`: `not_posted`, `not_kept` (no `reviewed` given),
  `files`, `unreadable`, `same` or `changed`; the last two with `changed`,
  `removed`, `added`, `changes` (as `cam_post`'s `compare`), `complete` and
  `choices` (of `dialect`, `units`, `operations`, `copies`, those that
  differ).

When an active operation is not up to date, or the setup has a problem of
its own, what needs the whole program is `unchecked`; the coolants, the
stock, the heights and the toolpaths that are up to date are still told. A
turning setup has no plunges, leftover stock, loose pieces, heights or
pictures: they are `unchecked`.

Code: `core/model-cam/src/document/cam/sanity_check.rs`,
`sanity_pictures.rs` and `sanity_compare.rs` beside it,
`core/model-cam/src/cam/sanity_check.rs` (the query's fields). Tests:
`core/model-tests/cam/src/setup_sheet_a9_tests.rs`,
`core/model-tests/cam/src/sanity_check_8011_tests.rs`.

## CAM: Texture

`{"type": "texture", "min_depth", "max_depth", "min_length", "max_length",
"max_overlap", "variation", "angle", "boundary_offset", "seed",
"picked_curves", "follow_surface", "skip_air"}`, mills only ("A Texture is
cut on a mill."): many short strokes of a ball end mill or a V-bit that
scoop into the surface and out again (docs/cam.md "Texture"). The same
operation gives the same moves each time and on every platform.

- Inputs: level faces, regions, closed edges and curves, sketch texts and
  whole sketches, filled with rows; none: the stock's outline. With
  `picked_curves` the curves themselves, open or closed, each one stroke;
  at least one is needed to generate.
- Left out: `min_depth` 0.5 mm, `max_depth` 1.5 mm, `min_length` 10 mm,
  `max_length` 30 mm, `max_overlap` 50 and `variation` 50 (percent),
  `angle` 0 (degrees from the work's X), `boundary_offset` 0 mm, `seed` 1,
  the three switches false. `stepover` is 40 % of the tool's diameter.
- `max_overlap` is from 0 to less than 100, `variation` from 0 to 100,
  `boundary_offset` 0 or more, `seed` a whole number from 0 to 4294967295.
  A least value must not be more than its most, and `max_depth` at most
  half of `min_length`.
- `max_overlap`, `variation`, `angle`, `boundary_offset` and `stepover` are
  the rows' and not used with `picked_curves`.
- `follow_surface`: the depths go down from the bodies' surfaces, not from
  `depths.top`, and faces of any shape can be inputs. It needs a body.
- `skip_air`: strokes that would cut nothing of what the setup's earlier
  operations left are left out; the others stay as they are.
- No `depths.bottom` or `stock_to_leave` ("A Texture has no Bottom or Stock
  to Leave: its Cut Depths set how deep it goes."), and no ramp or helix as
  `entry`. `depths.step_down` is the deepest single pass, the calculator's
  when left out: a deeper `max_depth` is refused.
- The tool: a ball end mill, an engraving cutter or a chamfer mill.
- `cam_operation_auto` gives each value as `texture_min_depth`,
  `texture_max_depth`, `texture_min_length`, `texture_max_length`,
  `texture_max_overlap`, `texture_variation`, `texture_angle` and
  `texture_boundary_offset`.
- A MitCad from before Texture does not know this kind.

```json
[
  {"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {"type": "texture", "seed": 7}, "tool": 2}},
  {"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {"type": "texture", "picked_curves": true, "min_depth": 1, "max_depth": 1}, "tool": 2, "inputs": [{"kind": "curves", "sketch": "F3", "curves": ["c1"]}]}}
]
```

Code: `core/cam/src/ops/texture.rs`,
`core/model-cam/src/document/cam/texture.rs`. Tests:
`core/cam/src/ops/texture_tests.rs`,
`core/model-tests/cam/src/texture_2036_tests.rs`.
