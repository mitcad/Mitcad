<!-- SPDX-License-Identifier: MIT -->
# The manufacturing topic's rewrite: contradictions and completeness check

`core/model-api/src/reference/manufacturing.md` was rewritten from its
verbatim move (the old file's 83 `##` sections, in the order they were
appended) into one entry per command, query and feature type, describing
current behaviour only. This file is for the reviewer: first the
contradictions between old fragments and what the code decided, then,
for every old section, each of its facts and where it is in the new text
or why it was dropped.

The old sections were rewritten in five parts; each part's lists follow
under its name:

| Part | New `##` sections |
|---|---|
| A1 | CAM: setups, operations and machines; an operation's fields; Contour; 2D Chamfer; Pocket and Stock Contours; Adaptive Clearing; Rest Machining; Drill and holes; toolpath patterns and Sort by Tool; stock simulation; 3-axis operations; the setup sheet; A CAM section that cannot be read |
| A2 | CAM: posts, machines and tool libraries |
| B | CAM: turning on a lathe and the turning sections after it; CAM: tool shapes, holders, machine tables and fixtures |
| C | Router Edge, Router Edge milling, Kerf Cuts, Dogbone, Cut sheets, Tear slits in Flat Pattern views, Nest Parts |
| D | Circuit boards |

Fragments merged in from other topic files, and replaced there by a link
or removed:

- documents.md "A Contour beside an open outline (mitcad#3016)": the
  whole section, now manufacturing.md "A Contour beside an open outline"
  (removed from documents.md; nothing else linked it).
- sheet-metal.md "Cut sheets: kerf compensation and nesting": its `kerf`
  paragraph (the `nest_cut_sheet` part stays there).
- sheet-metal.md "Marks, profile layers and Flat Pack editing
  (mitcad#1939)": the opening of its first paragraph, on `marks`.
- drawing-annotations.md "Bill of Materials kinds and the Sheet Metal list
  (mitcad#1980)": the paragraph "Flat Pattern parts on cut sheets".
- linked-designs.md "Linked boards read again: the layers left out
  (mitcad#3161)": its second Command-table row of `set_board_options`.

A fact outside this topic kept here: the tapered extrusion's
`MITCAD_TAPER_TRACE` lines, which the old board section shared with the
taper's timing, are in "Board layers" so that no other topic file gains
text; the solid-features rewrite may take them.

Command and query section strings changed with the headings:
`core/mcp/src/schemas/cam.rs` (`MY_POST`, `TOOLS` and the two in the
`cam_tool_put` schema) and `core/mcp/src/catalog.rs` (`INSERT_BOARD`).
Anchors into the old headings and quoted citations of them were
rewritten in the repository.

# Contradictions

## Contradictions resolved from the code (part A1)

1. **`cam_generate`: two rows.** The old "CAM: setups, operations and
   machines" had two `cam_generate` rows: one with `spatial_checks_skipped`
   and `checks_partial` but no detail of `findings`; the other with the
   run-alone findings (`{kind: alone, …}`) and the setup's `error` but
   without `spatial_checks_skipped` / `checks_partial`. The code
   (`core/model/src/document/cam.rs:4103-4251`, `generate_cam_operations`)
   writes per setup `id, name, operations, findings` (machine check, then
   `cam_alone_findings`, `cam_fixture_findings`, the copies'),
   `spatial_checks_skipped`, `checks_partial` (only with `operations`) and
   `error`; per operation `state`, `cut_length`, `duration`, `moves`,
   `notes`, the resolved bottom, `error`. The new single row has the union.
   The code's refusals of `operations` ("Name the operations to
   generate.", "There is no operation N.", "The setup S has no operation
   N.", "A lathe setup is generated whole: generate the setup.",
   cam.rs:4129-4157) replace the old row's "with none named or an unknown
   one".
2. **Finishing passes: Contour only, or Contour and Pocket.** The old
   operations bullet said the Contour's finishing fields were "refused on
   other operations"; "Pocket finishing …" gave them to the Pocket too.
   Code: `core/model/src/document/cam.rs:3492-3505` allows Contour and
   Pocket ("… are for contours and pockets."). New text: Contour and Pocket.
3. **`finishing_stepdowns` / `order_by_depth`: Contour, or Contour and
   Pocket.** Same as 2: `cam.rs:3512-3522` allows both. New text: both,
   with the Pocket's own meaning of `order_by_depth`.
4. **`stock_contours`: a Pocket's, or a Pocket's and an Adaptive
   Clearing's.** "Pocket finishing …" said "a Pocket's"; the operations
   bullet and "Adaptive Clearing's settings" said both. `cam.rs:3530-3538`:
   Pocket and Adaptive ("Stock Contours is for pockets and Adaptive
   Clearing."). New text: both.
5. **Auto Bottom on edges: closed outlines only, or open ones too.** The
   operations bullet said "inputs are all edges forming closed outlines";
   "Auto Bottom of a contour on picked edges" said open ones too.
   `core/model/src/document/cam/depths/edges.rs:85-122` takes closed and
   open outlines (an open one has no inside). New text: both.
6. **`stepover` on Adaptive Clearing and Rest Machining.** The operations
   bullet listed `stepover` as a common field; "maximum engagement, no
   stepover" said neither uses it. New text: Pocket, Facing and the 3-axis
   kinds use it; Adaptive Clearing and Rest Machining keep a saved one and
   ignore it (the test
   `a_saved_stepover_is_not_used_by_adaptive_clearing_or_rest_machining`,
   `core/model-tests/cam/src/adaptive_engagement_2824_tests.rs`).
7. **The work zero's stock points: 7 names or 26.** The operations bullet
   listed 7 corner names; "work zero on a point of the stock's box" gave 26
   and `model`. `core/model/src/cam/mod.rs:1538-1587` (`WcsOrigin::Stock`,
   `WcsOrigin::Model`, `StockPoint` with x, y, z each -1/0/1; the default
   `TOP_FRONT_LEFT`, mod.rs:1447-1455). New text: 26 points, both boxes,
   default `top_front_left`.
8. **The helix's size: `radius` or `diameter`.** The operations bullet
   gave `{"kind": "helix", "radius", "angle"}`; the Both Ways section
   added `diameter`, taken in place of `radius` when both are given. New
   text: either, `diameter` first, a quarter of the tool's diameter as a
   radius when neither (the engine section of the old operations text).
9. **Hole Selection modes.** The old text named `same_diameter` and
   `diameter_range`; the code has `same_thread` too
   (`core/model/src/cam/mod.rs:2573-2598`, with its refusal words), and
   Make Hole Operations writes it (`core/model/src/document/cam/holes.rs`,
   `cam_hole_plan_json`). New text: three modes with the code's refusals.
10. **A tabs refusal.** The `cam_operation_add` row said "tabs on another
    than a contour" is refused; the code's words are "Holding tabs are for
    contours." (`cam.rs:3452-3453`). New text gives the words.

## Contradictions resolved from the code (part A2)

1. **`cam_my_post_template`: which milling dialects are copied.**
   Fragments: "CAM: posts of your own and the changed lines of a repeat
   post (mitcad#2838)" (its row: "Every milling dialect is copied,
   MillenniumOS and Estlcam too") and "CAM: Save as My Post for
   MillenniumOS and Estlcam ... (mitcad#2880)" (same) against "CAM: Haas
   mills on the classic control and an example machine (mitcad#2901)"
   ("The dialect cannot be copied into a post of your own").
   Code: `core/cam/src/my_post/mill.rs:883-995` (`template_of`: grbl,
   grblhal, linuxcnc, mach3/mach4, reprapfirmware, carvera, carvera_air,
   millenniumos, estlcam; `_ => return None`), the test
   `core/cam/src/my_post/tests.rs:180-198` (every dialect but
   `haas_pre_ngc`; its refusal "MitCad cannot yet copy the post for Haas
   pre-NGC into a post of your own: it writes more of its program than a
   post of your own holds."). New text: every milling dialect but
   `haas_pre_ngc`, with that refusal.

2. **`cam_cutting_data_put` is a command, not a query.** Fragment: "CAM:
   machine libraries edited in place and tool tables (mitcad#2839)" lists
   it in its Query table. Code: `core/model-api/src/classes.rs:664` (in
   `COMMANDS`, lines 40-829, class `FileIo`). New text: a row of the
   Command table.

3. **`cam_tool_put`'s tool shapes.** Fragment: the row in "CAM: setups,
   operations and machines" lists 21 milling kinds (flat ... probe,
   router). The MCP schema's `shape.kind` enum
   (`core/mcp/src/schemas/cam.rs:252`) lists only flat, ball, bull, drill,
   chamfer, engraver, router and the five lathe kinds. Code:
   `core/model/src/cam/mod.rs:4622` (`ToolShapeInput`: SpotDrill,
   Countersink, Tapered, FaceMill, SlotMill, DovetailMill, Lollipop, Tap,
   ThreadMill, Reamer, Counterbore, BoringHead, Probe as well). New text:
   the model's full list (the reference describes what the model takes).
   The schema's enum is narrower than the model: a follow-up for the
   schema, not changed here.

4. **`cam_machine_put`'s machine fields.** Fragment: the row lists `{name,
   controller, travel, spindle, max_feed, rapid_feed, zones, tool_changer,
   park}`. Code: the schema `core/mcp/src/schemas/cam.rs:213` adds
   `spindle.spin_up_seconds`, `spindle.power_kw`, `rigidity`, `table`,
   `lathe` and `origin`. Not a contradiction in what is said, a gap: the
   new row lists the schema's fields.

5. **`cam_dialects` and the posts of your own that probe.** Fragment "Save
   as My Post ... (mitcad#2880)": `probes_work_zero: true` "for a dialect
   that probes the work zero when the setup asks (MillenniumOS, a post of
   your own with `probe` lines)"; the 2838 fragment's `cam_dialects` bullet
   does not name it for posts of your own. Code:
   `core/model-api/src/cam.rs:1272` (`dialects`: built-in milling
   dialects with `probes_work_zero`, turning ones with `lathe: true`, then
   `doc.cam_my_post_dialects()`) and its doc comment ("the posts of the
   user's own with lines for it"). New text: both.

## Contradictions resolved in part B (CAM turning)

1. **`cam_tool_put` threading shape: `tip_radius`.** Old "CAM: turning on a
   lathe (mitcad#1869)" gives the threading shape twice in one bullet
   (the old section "CAM: turning on a lathe"): once with `tip_radius` (a
   partial-profile insert's tip radius), once as `{"kind": "threading",
   "angle" (60), "inside"}` without it. Code: `ToolKind::Threading { angle
   (default sixty), inside, tip_radius: Option<f64> }`,
   `core/model/src/cam/mod.rs:205-213`; checked at
   `core/model/src/cam/mod.rs:902-913` (angle more than 0 and less than
   120, tip radius zero or more). New text: one `threading` row with
   `angle` (60), `inside`, `tip_radius`, and both refusal messages from the
   code.

2. **Lathe tool `number` and the written T word.** Same section, the same
   two fragments: "written `T0101` with the same offset" versus "written
   `T0101` with the same offset unless the tool has an `offset` of its own".
   Code: `TurningPost::tool_words` writes `T{number:02}{offset_number:02}`,
   `core/cam/src/turning/post.rs:503-504`; `CamTool::check_offset`,
   `core/model/src/cam/mod.rs:1068-1076`. New text: the second (with the
   offset), linked to "CAM: a lathe tool's own offset number".

3. **The lathe's `axes` `y` and `b`.** "CAM: turning on a lathe" says
   "`y` and `b` are kept for later work and unused"; "CAM: the Y axis, the
   B head and the sub-spindle (mitcad#2319)" describes planes, tilted
   planes and head tools that use them. Code: `LatheAxes { c, live_tools,
   y, b, sub_spindle }`, `core/cam/src/turning/lathe.rs:30-47`, and
   `Lathe::validate` refusing `y`/`b` without `c` and `live_tools`
   ("A Y axis or a B head mills with live tools on a C axis."),
   `core/cam/src/turning/lathe.rs:959`. New text: `y` and `b` are used
   (Lathe machines bullet; "CAM: the Y axis and the B head on a lathe").

4. **Undercuts and holder collisions as "later work".** "CAM: a turning
   tool's insert and holder (mitcad#2502)" ends "Undercut toolpaths and
   checking the holder for collisions are later work"; "Turn Finishing
   into undercuts" and "Turn Roughing into undercuts" describe undercut
   toolpaths. Code: `core/cam/src/turning/plunge.rs:36` (`reach`) and the
   plunge modes in `core/cam/src/turning/ops.rs`. New text: the undercut
   sections; the "later work" sentence dropped (a plan, not behaviour).

5. **"The operation's limits must be numbers."** Given only under "A limit
   in X" (mitcad#2764). Code: `TurnLimits::check`,
   `core/cam/src/turning/ops.rs:266-270`, refuses a non-finite `from`,
   `to` or `x` with those words. New text: the message under both the Z
   limits and the X limit.

6. **Where `turret_body`, `station_bodies`, `sub_spindle`, `mill_turn`
   sit.** The old sections say "The lathe (`cam_machine_put`): `turret_body`
   …" without saying whether it is in `lathe`. Code: `Lathe { turret_stations
   (default 12), chuck_diameter, chuck_length, axes, mill_turn,
   sub_spindle, turret_body, station_bodies, change_g30 }`,
   `core/cam/src/turning/lathe.rs:863-896`. New text: all of them are
   fields of the machine's `lathe` (and `turret_stations` 12 when left out,
   from the code).

## Contradictions resolved from the code (part C)

1. **`router_edge` feature: `tip_diameter`.**
   - Fragments: "Router Edge and router bits (mitcad#2604)" lists the
     feature's fields without `tip_diameter`; "Router Edge milling
     (mitcad#2604)" says a `router_edge` feature takes it.
   - Code: `RouterEdgeDef::tip_diameter`
     (`core/model/src/features/router_edge.rs:151-153`, "The cutting
     diameter at the tip, independent of the guide bearing").
   - New text: `tip_diameter` is in the feature's field table and in the
     router bits' profile table (chamfer, roundover, cove, ogee, bead).

2. **Which profiles take a tip, and where the cutting edge starts
   without one.**
   - Fragments: the profile table of "Router Edge and router bits" says a
     roundover is "out from the bearing" and a chamfer "from the bearing's
     radius (or the tip)"; "Router Edge milling" says the tip is "a
     radius-sized or chamfer router bit's" and without it the edge starts
     at the guide diameter, plus twice the quirk on a bead.
   - Code: `RouterBit::tip_radius` (`core/cam/src/router.rs:347-360`):
     `tip_diameter / 2`, else the bearing's radius plus the quirk on a
     bead; `tip_diameter` is documented for "a chamfer or radius-sized
     profile" (`core/cam/src/router.rs:104-107`).
   - New text: "out from the tip", with the tip bullet saying the bearing
     (and a quirk on each side on a bead) is the default.

3. **Kerf compensation at a corner of two lines.**
   - Fragments: sheet-metal.md "Cut sheets: kerf compensation and nesting"
     says the corner is mitred, a mitre longer than four times the offset
     bevelled; "Cutting a cut sheet with a plasma torch (mitcad#2553)"
     says "two lines meet mitred".
   - Code: `kerf_compensated` (`core/model-drawing/src/cut_sheet.rs:2128-2133`):
     mitred, a mitre longer than four times the offset bevelled.
   - New text: "Kerf compensation on cut sheets" says mitred with the
     bevel above four times the offset; the plasma section links to it.

4. **Router bit angle limits.**
   - Fragments: only the dovetail's sides meeting is named as a refusal;
     no fragment gives the angle ranges.
   - Code: the feature's `check_angle` (`core/model/src/features/router_edge.rs:214-219`,
     0° to 90°: "the router bit's angle must be between 0 and 90
     degrees"); `RouterBit::check` (`core/cam/src/router.rs:375-410`): a
     dovetail 0° to 45°, a chamfer 0° to 90°, a chamfer's tip narrower
     than its diameter, bearing, tip, quirk and length not negative.
   - New text: the refusals bullet under "Router bits" lists them.

5. **Free ends of the edges picked.**
   - Fragments: "Router Edge and router bits" names two cases (runs out
     past an outside corner, stops where the next side turns in); "Router
     Edge milling" adds a third (neither: the bit's round) with a 90°
     limit; "Router Edge at inside corners" lists "a free end that runs out
     or ends in the bit's whole round" as unchanged.
   - Code: `corner` (`core/model/src/features/router_edge.rs:1232-1245`:
     an outside turn of 90° or more runs on, `End::Extend`; less meets
     exactly) and the free-end loop (`router_edge.rs:1526-1588`: an
     inside turn stops, `End::Exact` gets the whole turn, `turn_whole`).
   - New text: the three cases in "Router Edge along edges", with the 90°
     limit.

6. **`nest_parts` on an existing nest; `delete_nest`.**
   - Fragments: "Nest Parts (mitcad#3362)" gives `nest` as "left out: a new
     nest" and `delete_nest`'s result `{nest}` only.
   - Code: `core/model-api/src/cut_sheets/nest.rs:120-157` (an existing
     nest's fields kept where the command leaves them out; a new nest
     `Nest <n>`, spacing 6, edge 10; "There is no such nest."),
     `core/model/src/cam/nest.rs` `check` ("A nest needs a part.", "A nest
     needs a stock sheet or an offcut."), `core/model/src/document/cam/nest.rs:284,302`
     (undo `Nest Parts`, `Delete Nest`), `core/mcp/src/schemas/nest.rs:75`
     (deletes the nest with its sheets' setups).
   - New text: the `nest_parts` and `delete_nest` rows.

7. **`add_cut_sheet` / `edit_cut_sheet` / `add_cut_sheet_parts` /
   `edit_cut_sheet_part` fields.**
   - Fragments: the "Cut sheets" table has none of `flat`, `kerf`, `nest`,
     `gap`, `cutting`, `marks`, or a body's own `count`; they are spread
     over "Cutting a cut sheet with a plasma torch", sheet-metal.md "Cut
     sheets: kerf compensation and nesting" and "Marks, profile layers and
     Flat Pack editing", and drawing-annotations.md "Bill of Materials
     kinds and the Sheet Metal list".
   - Code: `AddCutSheetCommand`, `EditCutSheetCommand`, `AddPartsCommand`,
     `EditPartCommand`, `PartBody` (`core/model-api/src/cut_sheets.rs:79-190`),
     `check_kerf` (`cut_sheets.rs:508-513`, "the kerf must be from 0 to 10
     mm").
   - New text: every field in the rows, the details in the subsections.

## Part D: contradictions resolved from the code

1. **`insert_board` result: `layers_left_out`.** The command table of
   "Circuit boards from .kicad_pcb files (mitcad#2648)" lists the result
   without `layers_left_out`; "Circuit boards: zone fills with holes ...
   (mitcad#3009)" says the answer lists it. Code:
   `core/model-api/src/boards.rs:154` returns it. New text: in the row.
   Its keys also include `mask_top` and `mask_bottom` (the 3192 section;
   the 3009 section and linked-designs' 3161 table list only the four
   copper and silkscreen keys).

2. **`set_board_options` result: `layers_left_out`.** The 2648 table
   gives `component, changed, options, messages`; linked-designs.md
   "Linked boards read again (mitcad#3161)" adds `layers_left_out`. Code:
   `core/model-api/src/boards.rs:182-188` returns all five. New text: all
   five in the one row (the second row, in linked-designs.md, is replaced by a link).

3. **`set_board_options` in a design not saved yet: the message.** The
   2847 section quotes `the design is not saved yet, so the link is not
   followed`. Code: `core/model/src/document/components.rs:2506-2507`
   gives `the design is not saved yet, so the link is not followed; save
   the design, then Update Link`. New text: the full message.

4. **Refusals the old text did not give** (not a contradiction, a gap):
   `set_board_options` and `board_options` on a component that is not a
   linked board (`boards.rs:161-165`, `:200-203`), and the path refusal's
   words (`board_link.rs:289-291`: `Insert Board takes a circuit board's
   file (.kicad_pcb)`; the old text said "a path without the `.kicad_pcb`
   extension" only). Added from the code.

5. **The silkscreen's height.** The 2648 section says "the silkscreen's
   lines ... 0.01 mm above the copper"; the 3192 section puts the mask
   openings "from 0.035 to 0.04 mm above the board's top (on the copper,
   under the silkscreen's top face)". Code:
   `core/model/src/document/board_design.rs:71-79, 486-511`: copper
   `[t, t + 0.035]`, silkscreen `[t + 0.035, t + 0.045]` (0.01 mm thick
   on the copper), mask `[t + 0.035, t + 0.04]`, mirrored below the
   bottom. New text: the table of "Board layers" with these ranges.

6. **The link's digest and the two options.** The 2648 section says the
   digest covers "the options"; the 3193 section says a board stored
   before the options keeps its digest. Code:
   `core/model/src/document/board_link.rs:99-113`: `holes`, `copper`,
   `silkscreen` always; ` no-stand-ins` only when `stand_ins` is false and
   ` bom-excluded` only when `bom_excluded` is true;
   `core/model/src/assembly.rs:198-213`: the options are written to the
   file only when not their defaults. New text: "written in the design
   file and taken into the link's digest only when they differ from their
   defaults" (a rule, not history).

7. **Which models a 3D library variable finds.** The 2648 section gives
   "the environment's, else the installed library folders"; the 3110
   section puts MitCad's folder and the board editor's settings between
   them and the environment's value alone when set. Code:
   `core/pcb/src/models.rs:305-345` (`KIPRJMOD`; the environment's value
   alone when set and not blank; then the other values). New text: the
   3110 order, with the 2648 section's list of installed folders as step 5.

8. **Timing of the copper steps.** core.md's 4915 section says each
   layer's step is timed; the 5043 section says `copper_top` times both
   sides' building and `copper_bottom` only the adding of its body. Code:
   `board_design.rs:444-447` (the comment) and `BoardSteps`
   (`:716-760`). New text: the 5043 rule.

# Completeness check

## Completeness check, part A1

Each old section of part A1 (old manufacturing.md line numbers), its
facts and where each is in the new text (new headings). "A2" marks facts
that part A2 (CAM: posts, machines and tool libraries) carries.

#### A setup's chosen program units (mitcad#5152) (old 123-149)
- `post.units` stored and reported by `cam_setups` / `cam_operations`' setup only when given to add/edit -> Values, ids and messages (Program units)
- a setup without it posts in millimetres -> Program units ("as before" dropped: history)
- edit without `post` keeps the choice; `post` given replaces all post settings; one without `units` leaves none chosen -> Program units
- files of earlier versions read as chosen -> Program units, as the rule "a design file that has it reads it as chosen" (dropped: history wording "earlier versions")
- New Setup copies the last setup's units only when chosen, else the design's length unit (app/COMMANDS.md link) -> Program units
- the JSON example (cam_setup_add, cam_setups, cam_setup_edit) -> Program units, verbatim
- Code `SetupPost`, test `program_units_5152_tests.rs` -> Program units
- heading's ticket number -> dropped: ticket number

#### CAM: a setup without a machine gives its error (mitcad#2891) (old 150-167)
- `cam_setups` gives a setup that cannot be computed its own `error`, the one `cam_generate` gives -> Out of date, failed operations and a setup's error (A setup's error); `cam_setups` row
- the error: work's error (work frame or stock not found, lathe bar too short) or "Choose a machine for the setup: …" with an operation not suppressed -> A setup's error
- its operations keep their own states, not marked failed -> A setup's error
- the error goes when a machine is chosen, every operation suppressed or deleted, undo of the change; no operations, none -> A setup's error
- the Browser marks the setup's row in the error's color -> A setup's error
- Code `cam_setup_json`; tests `setup_error_2891_tests.rs`, `tools/ui-cam-generate-failures-reported-test.sh` -> the Code/Tests lines of that section

#### CAM: Duplicate an operation (mitcad#3019) (old 280-310)
- `cam_operation_duplicate {operation}` -> `{"operation": id}` copy right after it -> commands table row; Duplicating an operation
- copy keeps every saved value and reference (list), new id, edits independent -> Duplicating an operation
- naming " (2)", " (3)", case-insensitive, copy of copy, the order example -> Duplicating an operation
- `not_generated` until next `cam_generate` -> Duplicating an operation
- one undo step `Duplicate CAM Operation` -> Duplicating an operation; row
- manual G-code block after the operation stays before the copy -> Duplicating an operation
- refusals "There is no such CAM operation.", "A setup has at most 256 operations." -> Duplicating an operation
- Browser's Duplicate menu, copy's row below -> Duplicating an operation
- Code/Tests -> Duplicating an operation

#### CAM: ramp down the contour (mitcad#3017) (old 311-359)
- `contour_ramp {angle, max_stepdown, feed}`, value kinds -> Ramp down the contour
- one long ramp instead of set depths and `entry` (kept, not used) -> Ramp down the contour
- down to top at plunge feed, lead in, laps of equal depth, fewest by angle and max_stepdown (step down default), last at bottom, level lap, lead out -> Ramp down the contour
- closed outline round and round, arcs as helices G2/G3 with Z; open back and forth even laps; directions of laps -> Ramp down the contour
- beside an open outline: extension level at top after lead in, laps between ends, level lap past far end by extension, lead out, leads/extension at cutting feed, checked against outlines and the part (lead in at top, lead out at bottom) -> Ramp down the contour (the "mitcad#3016/mitcad#3045" refs dropped: ticket numbers; link kept to the new section)
- Z never rises while cutting; only straight-down move to the top -> Ramp down the contour
- laps at `feed` (cutting feed default), level lap and leads at cutting feed -> Ramp down the contour
- `contour_ramp: null` clears -> Ramp down the contour
- refusals: other operation ("Only a Contour ramps down its outlines."), tabs, angle range, max_stepdown/feed ≤ 0, max_stepdown longer than flutes, 10 000 laps -> Ramp down the contour
- Code/Tests list (ramp_tests, contour_ramp_3017_tests, open_contour_3045_tests, controller_sim case, cam_toolpaths.cpp) -> Ramp down the contour

#### A Contour's outlines each on its own side (mitcad#3018) (old 360-446)
- flipped outline cut on the other side; block exterior and bore in one Contour -> A Contour's outlines and their sides
- numbering from 1, outer and open outlines in input order; `cam_contour_outlines` lists, Generate cuts in that order -> same
- `flipped_outlines` sorted, once, empty = none; "cuts as it did before this field existed" -> rule kept as "empty or left out: none" (dropped: history wording)
- refusals (other operation, 0, live tool Contour on a lathe, number past outlines when added/edited/moved and by Generate) -> same
- `side` `on`: flips kept, not used -> same
- edits carry flips by outline (tolerance 0.005 mm, start point and direction free); reorder/add/remove never flips another; refusal when outlines cannot be read; an edit giving `flipped_outlines` numbers them for its own inputs; kind changed away clears -> same; also the `cam_operation_edit` row
- cutting: outside outlines grow together, inside each shrinks; loop direction for climb; leads on own waste side; helix and leads clear of the part by innermost outline; open outlines beside the line each on own side; two open edges one flipped -> same ("as before" dropped: history)
- Auto Bottom takes a lone outline's own side: a flipped exterior is no cut-out -> Auto Bottom of a contour on picked edges
- engine's `ContourOp` takes `sides` -> same
- `cam_contour_outlines` row -> queries table, verbatim but the ticket number
- JSON example -> A Contour's outlines and their sides, verbatim
- panel's Flipped Outlines, arrows, click flips, `flipped_for` on pick change, On the Line no arrows, OK saves none -> same
- Code/Tests -> same

#### Auto Bottom of a contour on picked edges (mitcad#3015) (old 447-513)
- conditions (inside/outside, all edges closed or open, empty bottom, `auto_bottom_from_selection`), same in generate/queries/auto (one function) -> Auto Bottom of a contour on picked edges ("since mitcad#3351" dropped: ticket number/history)
- sampling (per 5 mm, 3-12, middles over 64 pieces), vertical line 0.05 mm, bodies placed by occurrence, non-rigid placement refused, part / open / floor / through -> same
- one side open: floor level at 0.15 mm, `picked_floor`; through `stock_cutout`; other-side message -> same
- part both sides: edge's height -> same
- same depth within 1e-6 mm, below top, not below stock bottom; source; "finds no single depth" message -> same
- open outline: outside runs away from the part, inside refused; flipped checked on flipped side -> same (GitHub refs dropped: ticket numbers)
- On the Line, faces, sketch picks and mixed keep the general rules; the general refusal's words -> same and Automatic Bottom ("now reads" dropped: history)
- explicit Bottom, Drill's rule, saved operations unaffected -> same
- Code/Tests (auto_bottom_edges_3015_tests list, cli.cam_auto_bottom list) -> same ("mitcad#3064", "mitcad#3351" dropped: ticket numbers)

#### CAM: the chain of an edge, Select Chain (mitcad#3013) (old 625-670)
- the GitHub problem statement (a contour took every edge clicked one by one) -> dropped: history; kept as purpose "needs one click"
- level face beside the edge, placed by occurrence; loop with the edge, from the edge counterclockwise from above; kernel order free -> Select Chain: the outline of an edge
- other loops out; corner to corner, rectangular slot four edges -> same
- the app's Select Chain -> same
- `cam_edge_chain` row -> queries table
- refusals (unknown setup, body not at marker, placement not told, six messages) -> same
- Code/Tests -> same

#### A Contour's leads and extension checked against the part (mitcad#3079) (old 671-724)
- an open outline cut outside with lead or extension checked against the part -> A Contour beside an open outline ("Checked against the part")
- the part: bodies cut level just above top and each depth (0.01 mm) chained -> same
- extension: runs at every depth, distance radius + stock to leave (0.01 mm), not in material; message -> same
- leads: depths and sections above; ramp case; message; outline-near/part-side refusal "in the same words as before" -> same (as "in the same words"; "as before" dropped)
- the place: point in raw `error`, placed tail, agent detail, no names or coordinates in message -> same
- outline cut inside checked against outlines only ("as before" dropped); closed outlines and on the line unchanged -> same, as "are not checked against the part"
- "a Contour beside an open outline with room gives the toolpath it gave before" -> dropped: history (a no-change note)
- out-of-date follows the setup's bodies -> same
- Code/Tests -> same section's Code/Tests

#### Pocket finishing, finishing stepdowns, floor stock and Stock Contours (GitHub #1109) (old 1195-1254)
- fields left out of the file when unset; older designs as before -> CAM: an operation's fields intro (as rule; history wording dropped)
- Pocket finishing passes (count 1-100, stepover, roughing stops count × stepover short), finish feedrate, repeat, overlap -> Finishing passes and stepdowns
- refusal words for finishing off Contour/Pocket -> same
- finishing_stepdowns on Contour or Pocket; limits; deeper refused -> same
- Contour's finish_only_at_final_depth and order_by_depth; Pocket's order_by_step and order_by_depth -> same
- with the ramp the Contour's three refused -> Ramp down the contour (refusals)
- refusal words (Finish Only…, Order by Step…, Finishing stepdowns and Order by Depth…) -> same
- `axial_stock_to_leave` on four kinds, ≥ 0, refused at top; `stock_to_leave` is the walls' (Radial) -> Depths, heights and passes ("its name is unchanged" dropped: history)
- stock_contours / extension_method (tangent default, closest_boundary, parallel) -> CAM: Pocket and Stock Contours
- every way down a plunge outside the stock; never onto uncut stock; unreachable part refusal message with place -> same
- part above bottom / extension refusals with place, coordinates only for agents -> same
- off Pocket/Adaptive refused ("Stock Contours is for pockets and Adaptive Clearing.") -> same
- Tests (finishing_passes_tests, finishing_tests, pocket.rs, pocket_outside.rs) -> Finishing passes and stepdowns; CAM: Pocket and Stock Contours

#### Adaptive Clearing's settings (GitHub #1110) (old 1255-1309)
- fields left out when unset ("older design … as before" dropped: history) -> CAM: Adaptive Clearing
- optimal_load (formula, range, refusal with max_engagement) -> Engagement
- transition_type (`smooth`, `straight_line` default) -> Moves between cuts
- min_cutting_radius (≥ 0, corners left for Rest Machining, refused when no corner fits) -> same
- no_engagement_feed and lift_height on ways that cut nothing; lift, over, down at plunge feed; other ways at floor -> same
- stock_contours, extension_method, stock_offset (≥ 0; Pocket's too), chain inputs, open chain refusal words -> Stock Contours paragraph and CAM: Pocket and Stock Contours
- every depth starts outside; comes down on cut ground beside a thin sliver; refusal words with place -> Stock Contours paragraph
- planner's fixes (measure never spans a lift, opening spiral, slot a little wider at any engagement up to 8 tries, room grows with grid) -> The planner
- "This changes the toolpaths of Adaptive Clearing in older designs; the others unchanged" -> dropped: history
- Tests -> CAM: Adaptive Clearing Code/Tests

#### Adaptive Clearing's Both Ways and the Ramp settings (GitHub #1254) (old 1689-1757)
- fields left out when unset (history wording dropped; "mitcad#3659" dropped: ticket number) -> CAM: an operation's fields intro
- Helical Ramp Diameter (diameter > 0, refusal words, taken over radius, engine halves it, design with radius unchanged -> rule "either", panels writing diameter, doubling rules) -> Entry, leads and tabs
- `cam_operation_auto` gives `helix_diameter` beside `helix_radius` (half and quarter of tool diameter) -> Auto values
- both_ways (conditions, rings/wall loops/first front keep direction, Lift Height interplay, panel sends climb + both_ways) -> Moves between cuts
- min_ramp_diameter (refusals with place, smaller helix refused, Stock Contours areas need none, unset shrinks/plunges) -> Ramps ("as before" dropped)
- max_ramp_stepdown (formula, ramp keeps angle) -> Ramps
- ramp_clearance (helix or zig-zag, above level's top, at most retract height, down through air) -> Ramps
- out-of-range refusal words; engine names -> Ramps
- Code/Tests -> CAM: Adaptive Clearing Code/Tests

#### Simulate's moves and readouts in `cam_toolpaths` (mitcad#3629) (old 1886-1924)
- the GitHub reference -> dropped: ticket number
- Simulate steps, readouts, run time; `cam_toolpaths` gives them; "nothing else changes" -> Simulate's readouts (the no-change note dropped: history)
- work_offset (setup's, sub-spindle's hand-over G55 default) -> same; `cam_toolpaths` row
- lathe source_moves, feed_per_revolution -> same
- sub-spindle work_toolpath -> same
- milling: tool `length`, `spindle_nose` -> same; row
- run time sum of durations, partial with an error ("as before" dropped) -> same
- Tests -> same

#### 2D Chamfer along a sloped edge chain (mitcad#4157) (old 2008-2045)
- sloped chain chamfered at each point's height, width across the edge; docs link -> CAM: 2D Chamfer (Along a sloped edge chain)
- "Nothing new is written: the operation is the one it was" -> kept as "fields are those of a level one"
- queries take it as a level one; arrow at chain's height halfway along longest segment -> same
- JSON example -> same, verbatim
- other operations refuse ("as before" dropped); different heights refusal -> same; also Tool and inputs
- Generate refusals (three) with place -> same
- open end runs out into a wall within 15 degrees -> same
- Tests -> same

#### CAM: Feed Height (LK4a) (old 2046-2063)
- `heights.feed` meaning; lifts at retract -> Depths, heights and passes
- left out at Retract ("as before … unchanged" dropped: history)
- range refusals (two messages) -> same
- operations that use it, Adaptive Ramp Clearance no higher, Drill not (R plane), lathe not -> same; Ramps
- `cam_operation_auto` gives `feed_height` -> Auto values
- Tests -> same
- "LK4a" -> dropped: roadmap id

#### A CAM section that cannot be read (old 2342-2397)
- the whole section -> A CAM section that cannot be read (title kept for the documents.md anchor); "mitcad#2581", "mitcad#2531", "mitcad#2587" dropped: ticket numbers; "opens as before" -> "opens with it"; "is still refused" -> "is refused"; "the unknown fields above" -> a link to documents.md "Fields of a newer MitCad's design"
- all bullets (load_warnings words, kept section and saves, unknown_fields lists, app warning words, Save and Drop Them / Save As / Cancel, MCP refusal, mitcad-cli stderr) -> same
- Tests list -> same ("still refused" -> "refused")

#### CAM: setups, operations and machines (old 2398-2743)
- intro (mitcad#1013 dropped: ticket number; code paths; design doc; setup definition; no recompute; one undo step) -> CAM: setups, operations and machines (intro)
- Values bullet (units, expressions, feed per minute, post.units, rename, delete_parameter refusal words, feature parameter kept; mitcad#1830 dropped) -> Values, ids and messages
- Ids -> same
- Work coordinates (origins, lathe origins and refusals, z/x, orientation, flips, refusals, a setup reading picks along each other) -> Work coordinates ("mitcad#2761", "mitcad#3012" dropped; "exactly as before" dropped: history)
- References link -> Work coordinates
- Occurrences -> Occurrences
- Stock (three kinds, fixed's refusal; "idea I6a" dropped) and `bodies` empty -> Stock and bodies
- Eye -> The setup's and an operation's eye
- Operations kinds -> Operation kinds (per-kind details: 2D Chamfer, Drill, Adaptive, Rest sections)
- 2D Chamfer details (width/tip/clearance defaults, inputs, no bottom/stepdown/stock/entry, mills only, auto sources) -> CAM: 2D Chamfer (with the code's refusal words added)
- tool rule (cutters each kind takes; mitcad#2589 dropped) -> Tool and inputs
- inputs (stock, face, region, edges, curves with text refusals, point; mitcad#2588 dropped) -> Tool and inputs
- depths, heights, cutting -> Depths, heights and passes
- stepover -> Depths, heights and passes (with the no-stepover rule, contra 6)
- axial_stock_to_leave -> Depths, heights and passes
- stock_contours long description (wall/open, bosses, open pocket, outside-in loops, plunge in air, Adaptive fronts, checked toolpath and refusal words, finishing loops clear of stock left out, refusals list) -> CAM: Pocket and Stock Contours; Adaptive's part -> CAM: Adaptive Clearing (Stock Contours)
- extension_method, stock_offset -> CAM: Pocket and Stock Contours
- chain inputs on Pocket/Adaptive, needs stock_contours, Rest refuses -> CAM: Pocket and Stock Contours; CAM: Rest Machining
- direction, spindle, coolant -> Depths, heights and passes
- entry kinds -> Entry, leads and tabs
- tabs -> Entry, leads and tabs (words from the code)
- lead (linear, kind; "LK5a" dropped), lead_out, entry_positions -> Entry, leads and tabs
- tangential_extension (link to documents' section) -> A Contour beside an open outline (merged in)
- flipped_outlines link -> A Contour's outlines and their sides
- Contour finishing (count 1-100, stepover, own side, inside outline room, refused on the line and with tabs, ramp interplay; mitcad#3020, mitcad#3109 dropped) -> Finishing passes and stepdowns; Ramp down the contour
- finish_feedrate, repeat, overlap (short of first tab, retract between depths, open outlines ignore) -> Finishing passes and stepdowns
- "refused on other operations" -> contra 2
- finishing_stepdowns, finish_only_at_final_depth, order_by_depth, suppressed -> Finishing passes and stepdowns; Notes, name and suppression
- Defaults (top, bottom, step down, clearance, retract, arcs) -> Depths, heights and passes
- Automatic bottom for milling Contour and Drill (explicit first, new operation rules, Outside Contour of the stock outline, edges, explicit bottom advice, legacy flag, edit preserves) -> Automatic Bottom of a milling Contour and Drill ("see the section at the end" -> link)
- Out of date (fingerprint contents, states; mitcad#2841 dropped; toolpaths not saved) -> Out of date, failed operations and a setup's error
- Machines bullet (copies with tool libraries, library folders, format, env var, project folder; owner decision with date dropped) -> A2
- Milling machine check bullet (limits, placement, travel, keep-out, spatial_checks_skipped) -> A2; `spatial_checks_skipped` also in the `cam_generate` / `cam_toolpaths` rows
- Messages bullet -> Values, ids and messages
- commands table: cam_setup_add, cam_setup_edit (mitcad#2531 dropped), cam_setup_delete, cam_setup_move, cam_operation_add, cam_operation_edit (S4b dropped), cam_operation_delete, cam_operation_move, cam_operation_duplicate (idea C2 dropped) -> commands table
- two cam_generate rows (idea C3, LK0, mitcad#2841 dropped) -> one row, contra 1
- cam_machine_put, cam_machine_delete, cam_tool_put, cam_tool_delete, cam_machine_from_library, cam_machine_to_library rows -> A2
- queries: cam_setups (mitcad#2891 dropped), cam_setup_work (mitcad#2837 dropped), cam_operations, cam_toolpaths -> queries table
- cam_post (mitcad#2806, idea B3), cam_machines, cam_dialects, cam_library rows -> A2
- cam_points_path row -> part B
- resolved_bottom / bottom_source / warnings paragraph -> Automatic Bottom ("A legacy fallback" -> "The stock-bottom rule")
- Adaptive is the engine's pocket with its option (phase 2 dropped); 45 default -> CAM: Adaptive Clearing
- Rest machining by bigger tool; refusals; `source` link (mitcad#2821 dropped) -> CAM: Rest Machining
- entries, tabs, leads to the engine as they are; helix without radius at a quarter -> Entry, leads and tabs
- chip_break, canned_cycle, post.canned_cycles, probe_work_zero -> Drilling
- Drilling cycles (H2a dropped; "old designs post identically" -> "left out, `peck` and `chip_break` decide") all cycles, dwell, pecks, tip_through, lathe rule, Code/Tests -> Drilling
- Code/Tests of the section -> end of the setups section

#### CAM: the holes of a setup's bodies (H1a) (old 2744-2803)
- `cam_holes` lists holes/bosses along Z within 0.1°, work coordinates, lathe refused -> The holes of a setup's bodies; queries row
- holes fields, occurrence rule, feature/feature_hole and thread (H1c dropped), tapped hole found by its bore and its limits ("is still found" -> "is found"), split faces, steps, diameter rule -> same
- end, partial, countersink, open, kernel without point tests -> same
- order; groups -> same
- with a drilling: drilled, fix (idea A1 dropped), Drill panel button -> same
- Tests -> same

#### CAM: Hole Selection on Drill (H1b) (old 2804-2848)
- `holes` field (left out: picks alone; "as before" dropped), found holes drilled after picks, found again, out of date -> Hole Selection on Drill
- same_diameter, diameter_range, same_depth/same_top, partial -> same (with the code's refusal words, contra 9)
- open only, never a boss; added as point input with occurrence; thread bore needs Bottom; one Bottom -> same
- found blind hole deeper refusal; drill point allowance; picked holes not checked ("as before" dropped) -> same
- refused on a lathe; rename rewrites min/max -> same; "now also the cycle values (H2a)" -> Drilling ("now" dropped)
- Tests -> same

#### CAM: Sort by Tool (PT3) (old 2849-2870)
- all rules (dependencies, footprint, barriers, patterns, choice of next, no undo when unchanged, needs toolpaths, lathe refused) -> Sort by Tool; commands row (with the code's undo name and refusal words)
- result fields (idea A4 dropped) -> Sort by Tool; row

#### CAM: toolpath patterns (PT1) (old 2871-2923)
- patterns field and every sub-field, limits, defaults, orders (PT3 dropped), skipped numbering -> Toolpath patterns
- refused on lathe and nest sheet; duplicate/delete/move rules -> same; rows of cam_operation_move
- program makes copies; who sees them (LK0 dropped); copy names -> same
- moves between copies; simulation stock grid -> same
- work offsets output, refusals, safe height -> same
- manual G-code after last copy; rest machining refusal -> same; CAM: Rest Machining
- cam_setups fields, warning; copy in rows and places -> same; cam_setups row
- "Without patterns everything is as before." -> dropped: history
- Code/Tests -> same

#### CAM: stock simulation (old 2924-2954)
- height map, swept cutting ends, rapids (mitcad#1013 phase 3 dropped) -> CAM: stock simulation
- grid spacing, max_nodes, runs encoding, part/remaining/gouge/beside -> same
- `cam_simulate` row (LK0 dropped) -> queries table
- collision check stock option -> same
- Code/Tests -> same

#### CAM: 3-axis operations (old 2955-2992)
- whole section (mitcad#1013 phase 3 dropped), the kinds table, angles as values (also in Values), refusals, Code/Tests -> CAM: 3-axis operations

#### CAM: Rest Machining from earlier operations (old 4465-4512)
- sources (bigger_tool default not written, "as before" dropped; previous_operations; operation) -> CAM: Rest Machining (mitcad#2821 and the GitHub ref dropped)
- JSON example -> same, verbatim
- the cut, refusals, out of date -> same
- Code/Tests -> same

#### CAM: the Auto Bottom of an operation before it is kept (mitcad#2792) (old 4513-4540)
- `cam_auto_bottom` purpose; panels show it via `cam_operation_auto` (mitcad#2813 dropped) -> Automatic Bottom ("Before an operation is kept")
- the row -> queries table
- new resolves from picks, saved keeps stock bottom until true -> Automatic Bottom
- Code/Tests ("since mitcad#3064" dropped) -> Automatic Bottom

#### CAM: the values of a milling operation's empty fields (mitcad#2813) (old 4719-4785)
- purpose, same code as toolpath, design unchanged -> Auto values of an operation's empty fields
- the row -> queries table
- JSON example -> same, verbatim
- entry format and every source list (LK4a, mitcad#2915 dropped) -> same
- fields left out; lathe gives none; refusals -> same; row
- Tests -> same

#### CAM: Adaptive Clearing's maximum engagement, no stepover (mitcad#2824) (old 4942-5036)
- the GitHub problem statement -> dropped: history
- max_engagement (range, 45 default, passed to engine, rename, fingerprint, refusal words, generation failure, file read without the check; "older designs … as before" dropped) -> Engagement
- optimal_load (formula, example, refusals) -> Engagement
- transition_type (straight_line default, smooth geometry, other value refused) -> Moves between cuts
- min_cutting_radius ("as older designs cut" dropped) -> Moves between cuts
- no_engagement_feed, lift_height -> Moves between cuts
- no stepover for adaptive and rest ("no longer passes", "toolpaths generated before stay up to date" -> as rule: saved stepover ignored, not out of date) -> Depths, heights and passes
- panel: Maximum Engagement field, Auto (45°), no Stepover, sends stepover null, field refusal words -> Engagement; Depths, heights and passes
- Tests -> CAM: Adaptive Clearing Code/Tests ("the reported" and "older" wording dropped)

#### CAM: each failed operation of a Generate marked (mitcad#2841) (old 5138-5170)
- failed state with error while inputs unchanged; edit/undo leaves it, bringing back brings it back; success clears; per setup; other states kept; runtime side cache -> Out of date, failed operations and a setup's error
- setup that cannot be computed: setup's error in Generate; operations listed failed there, not in cam_setups -> same (the link to the 2891 section -> the same subsection)
- Browser row color and tooltip, message band -> same
- Code/Tests -> same

#### CAM: an operation's notes (B4) (old 5284-5294)
- whole section ("B4" dropped) -> Notes, name and suppression

#### CAM: a height picked in the model (2026-12-12) (old 5295-5309)
- `cam_height_of` fields and result, what it accepts, two refusals, panels' Pick boxes -> A height picked in the model; queries row (plus the code's "body is gone" refusals and a JSON example)
- `cam_setups`' operations give `tool_name` -> cam_setups row
- Tests -> same
- the date in the heading -> dropped: date

#### CAM: work zero on a point of the stock's box or of the model's (2026-12-12) (old 5310-5327)
- 26 points, model box, refusal words, corner grammar, `model_min`/`model_max`, the panel's Box point and Show Points, tests -> Work coordinates ("the 7 names of before keep their meaning" dropped: history; the 7 names are among the 26)

#### documents.md "A Contour beside an open outline (mitcad#3016)" (documents.md 51-128)
- beside the line, offset by radius and stock to leave; "before, an open outline was refused" -> dropped: history
- which side (rule, longest piece, part on the left, reversal same, refusal words); "Side On the Line is unchanged" -> dropped: history -> A Contour beside an open outline
- every depth the same way, retract between depths; on the line back and forth ("still" dropped) -> same
- tangential_extension (≥ 0 refusal, Contour or 2D Chamfer only, closed ignore, checked against bodies) -> same
- leads (quarter circles, checks against outlines, words, checked against bodies) -> same
- entry (helix refused with words) -> same
- tool does not fit words -> same
- flipped outlines and `at`/`toward` -> same
- ramp down beside an open outline; helix set aside not refused -> Ramp down the contour; A Contour beside an open outline (Entry)
- "Closed outlines, and open outlines cut on the line, give the toolpaths they gave before." -> dropped: history
- Code/Tests -> A Contour beside an open outline Code/Tests

#### Added from the code (no old text)
- `cam_height_of` row, `cam_hole_plan` row and Make Hole Operations, `cam_setup_sheet` row and CAM: the setup sheet, `cam_holes` row and its `tool_search`, the code's refusal words for `cam_generate`'s `operations`, `cam_setup_sort_by_tool`'s undo name and refusals, the 2D Chamfer and finishing refusal words, `same_thread`.

## Completeness check, part A2 (CAM posts, machines and tool libraries)

New sections: `## CAM: posts, machines and tool libraries` (written "PMT"
below: its intro and its Command and Query tables) and its `###`
subsections "machines and the machine check" (MMC), "machine and tool
libraries" (MTL), "Post Process of some of a setup's operations" (PPS),
"the post gate" (GATE), "a repeat post's changed lines" (REPEAT), "posts of
your own" (MYPOST), "the next tool selected ahead of its change" (NEXT),
"Haas pre-NGC and the example machine" (HAAS).

#### CAM: the next tool selected ahead of its change (mitcad#3014) (old 230-279)

- heading's ticket number -> dropped: ticket number
- `post.preload_next_tool` of `cam_setup_add`/`cam_setup_edit`, boolean; left out: dialect's default, left out of the saved setup until given -> NEXT
- on: after a controller tool change (`tool_changer` `controller`), after the length offset when written, the next different tool's T word on its own line, carousel readies it; G-code example `T1 M6 / G43 H1 / T2` -> NEXT
- examples 1,1,2 and 1,2,2,1 -> NEXT
- never at manual change (`manual`, or no machine) nor `macro` -> NEXT
- on by default for LinuxCNC milling; other milling dialects: `false` nothing, `true` refused ("Mach3 has no command ..."); turning posts do not read it -> NEXT
- post of your own: `preload` lines with `{tool}`, `{name}`, `{name_q}`, `{length}`, `{diameter}`; left out when empty -> MYPOST table `preload`
- new LinuxCNC copy has `["T{tool}"]` and writes as the dialect; other copies have none -> MYPOST `preload`
- "LinuxCNC copies saved before have none, write what they wrote" -> rewritten as the rule "a post without them writes no such line" (MYPOST); "saved before" dropped: history
- refusal "This post has no command for selecting the next tool ahead of its change." -> MYPOST `preload`
- editor's *Next tool* row (`camMyPostPreload`) -> MYPOST `preload`
- `first_retract` lines (no values), move up before the first tool change; `["G53 G0 Z0"]` in a new copy of LinuxCNC (no `G49`), Mach3, Mach4 -> MYPOST `first_retract`
- left out when empty (other copies, "copies saved before"): safe height in the work offset -> MYPOST `first_retract` ("copies saved before" dropped: history)
- editor's *First move up* row (`camMyPostFirstRetract`) -> MYPOST `first_retract`
- Code and Tests lines (preload_tests, my_post tests and named tests, linuxcnc_mill_sim, ctest `core.cam_linuxcnc_sim`) -> NEXT (code, tests); the two named my_post tests -> MYPOST tests

#### CAM: Post Process of some of a setup's operations (mitcad#2806) (old 514-573)

- ticket number, "GitHub mitcad/Mitcad#875" -> dropped: ticket number
- `cam_post` `operations`; use cases (a lathe finish again after measuring, one new operation proved out) -> PPS intro; the field also in the `cam_post` row
- left out or every operation: the whole program "as before" -> PPS ("as before" dropped: history wording)
- only those, setup's order; computed as in the whole setup after earlier ones; same cutting moves; others not suppressed/changed; runs only after the left-out ones cut -> PPS
- program of its own: start/end, notice, own tool change and spindle start, tool list of its tools -> PPS
- name `<setup>: <operations> only`, `(after N earlier operations)`, example, comments off: no name -> PPS
- lathe finish without roughing as moves (G70 only runs a G71 of the same program), on a control with cycles too; with roughing: G71 and G70 ("as before" dropped) -> PPS
- manual G-code rules (left out with an op left out, after an op posted, at the start); block after an op the setup lacks refused ("stays refused, as before" -> "is refused") -> PPS
- result `selection` `{operations, names, earlier, name}`; no `compare`/`record`, the recorded program is the whole one ("(mitcad#2838)" dropped: ticket number) -> PPS; `selection` also in the `cam_post` row
- four refusals with their texts -> PPS
- whole post's refusals and read-back check "are the same" -> PPS ("apply too")
- app: Browser row Post Process… (selected ops, else alone; app/COMMANDS.md "The CNC group") -> PPS
- Code and Tests -> PPS

#### CAM: a post of your own without a first move up, the first tool at its length offset's height (mitcad#4319) (old 2064-2115)

- ticket numbers (4319, "follow-up of mitcad#4261") -> dropped: ticket number / history
- milling post of your own, two keys left out when not used -> MYPOST table
- `first_retract_disabled` true: no move at all, not even to the safe height -> MYPOST `first_retract_disabled`
- empty/missing `first_retract` lines still go to the safe height in the work offset "as in copies saved before" -> MYPOST `first_retract` (the comparison dropped: history)
- both refused, message -> MYPOST `first_retract_disabled`
- `offset_clearance`, mm in the work offset, height the length offset takes the tool to, `{clearance}` in the program's units -> MYPOST `offset_clearance`
- after the first tool's length offset no move to safe height; first rapid across at that height, then down to entry height; later tool changes to safe height ("as before" dropped) -> MYPOST `offset_clearance`
- three refusals with their texts -> MYPOST `offset_clearance`
- G-code example with its description (metric, controller's changer, both keys, `length_offset` `["G43 H{tool} Z{clearance}"]`, 50.8) -> MYPOST example
- editor: *Disabled* (`camMyPostFirstRetractDisabled`; lines unavailable and not saved while ticked) -> MYPOST `first_retract_disabled`; *Tool length offset* (`camMyPostLengthOffset`, `length_offset`) -> MYPOST `length_offset`; *Length offset height* (`camMyPostOffsetHeight`, mm, empty none, non-number refused before saving) -> MYPOST `offset_clearance`
- docs/cam.md "The start of a milling post of your own" -> MYPOST intro
- Code (`my_post/mill.rs`, `post/mod.rs` `length_offset_height`, `Output::assume_z`, `write`, `MainWindowCam.cpp` `editMyPost`) and Tests (`my_post/tests.rs`, `my_post_4319_tests.rs`) -> MYPOST code, tests

#### CAM: posts of your own and the changed lines of a repeat post (mitcad#2838) (old 4866-4941)

- "GitHub mitcad/Mitcad#895" -> dropped: ticket number
- a post of your own: a built-in dialect copied as data, own code; later revisions never change it; what it cannot write refused, never written differently -> MYPOST intro
- design keeps posts (`cam.posts`); `controller`, setup's `dialect`, `cam_post`'s `dialect` name `my:<id>` -> MYPOST intro
- Post Process keeps the last written program per setup (`cam.posted`), `cam_post` compares -> REPEAT
- docs/cam.md "Posts of your own" -> MYPOST intro
- `cam_my_post_put` row (fields, result, version rule, undo, all refusals incl. newer MitCad message, unknown settings, braces, characters, tape mark, more than 64) -> PMT Command table
- `cam_my_post_delete` row -> PMT Command table
- `cam_post_record` row (fields, date example, `{}`, replaces, 2 MB fingerprint, undo `Record Posted Program`, no toolpath input) -> PMT Command table (plus "writes no file" from the schema's restriction)
- `cam_my_post_from_library`, `cam_my_post_to_library` rows -> PMT Command table
- `cam_holder_save` row (all of it; "(TL6b)" dropped: idea code) -> PMT Command table
- `cam_fixture_save`, `cam_fixture_insert` rows ("(FX2)" dropped: idea code) -> PMT Command table
- `cam_my_post_template` row (fields, result, id rule; "copied as it writes today" -> "as it writes"; "(mitcad#2880, below)" dropped) -> PMT Query table; contradiction with the Haas fragment resolved (contra-A2.md 1)
- `cam_dialects` bullet: my posts `{id: "my:<id>", label, extension, my_post: true, version}`, turning `lathe: true`, `problem` -> PMT `cam_dialects` row
- `cam_post` with a post of your own: writes as the post says, `label`, `extension`, `my_post: {name, version, base}`; on a lathe read back as its control reads it -> MYPOST "Posting"; `my_post` also in the `cam_post` row
- three refusals (texts), controller kept -> MYPOST "Posting"
- `compare` fields (all states, fields, changed lines, 2000 lines, `complete`); `record` -> REPEAT
- `cam_machine_put` takes `my:<id>` whether or not kept -> PMT `cam_machine_put` row
- `cam_machine_from_library` brings the controller's post from the same library -> PMT `cam_machine_from_library` row
- `cam_library` lists `posts` with their fields -> PMT `cam_library` row
- Code (my_post module, `NumberFormat`, `number_format`, `line_numbering`, `TurnDigits`, `TurningPost::digits`, `change_block`, `document/cam/my_post.rs`, `cam/library.rs` `read_posts`, `write_post`) -> MYPOST code (library functions also MTL)
- Tests (my_post tests with their descriptions, turning my_post_tests, my_post_2838_tests with its descriptions) -> MYPOST tests; "the comparison's states across a reopened design" -> REPEAT tests

#### CAM: machine libraries edited in place and tool tables (mitcad#2839) (old 5078-5137)

- "GitHub mitcad/Mitcad#902" -> dropped: ticket number
- Machines and Tools… edits the user's and project's library in place; tool table copies, moves, renumbers, edits several tools at once, between design and library machines, to and from files -> MTL
- a library command writes the library's files only, no undo step, designs keep their tools and zones -> PMT intro ("Library commands")
- `library` `user`/`project`, `project` the folder, as in `cam_machine_to_library` -> PMT intro
- rows `cam_library_put`, `cam_library_delete`, `cam_library_tool_put`, `cam_library_tool_delete`, `cam_tool_library_put`, `cam_tool_library_delete`, `cam_tool_library_tool_put`, `cam_tool_library_tool_delete`, `cam_crib_add`, `cam_crib_update`, `cam_tool_library_from_cribs`, `cam_design_tool_update`, `cam_machines_put` -> PMT Command table, each whole
- `cam_crib_back_to_library`: "keeps it as its own no longer" -> PMT Command table, reworded "stops keeping it as its own" (current behaviour, not history)
- Query rows `cam_library_machine`, `cam_tool_uses`, `cam_tool_libraries`, `cam_crib_changes`, `cam_crib_groups`, `cam_design_tool_changes`, `cam_cutting_calculate`, `cam_cutting_data`, `cam_timeline`, `cam_playback`, `cam_tools_place`, `cam_tools_read`, `cam_tools_export` -> PMT Query table, each whole ("calculator C1" dropped: idea code)
- `cam_cutting_data_put` (old Query table) -> PMT Command table (contra-A2.md 2)
- Code (`tool_files.rs` functions, `library.rs` functions, `document/cam/tools.rs`, `model-api/src/cam.rs`; the window `CamMachinesDialog.cpp`, `CamToolTable.cpp`, app/COMMANDS.md "The CNC group") -> MTL code
- Tests (`tool_files_tests.rs` with its list, `tool_library_2839_tests.rs` with its list, `tools/ui-cam-tool-library-test.sh`) -> MTL tests

#### CAM: Save as My Post for MillenniumOS and Estlcam, the editor's remaining fields (mitcad#2880) (old 5171-5208)

- "Follow-up of mitcad#2838 (... above)" -> dropped: ticket number / history
- `cam_my_post_template` copies every milling dialect, MillenniumOS and Estlcam too -> MYPOST "Copies" and the PMT row (with the Haas exception, contra-A2.md 1)
- milling post may also hold these keys, each left out when not used -> MYPOST table intro
- "an earlier MitCad reads the other copies as before and refuses these settings in words" -> dropped: history (an older build's behaviour); the current rule "settings this MitCad does not know" are refused stays in the `cam_my_post_put` row
- table rows `tool_table`, `probe` (incl. refusal), `one_work_zero` (refusal), `notices_mm`/`notices_inch` -> MYPOST table
- refusals when put: tool table/probing without header line (message), `{tool_table}`/`{probe}` inside a longer line, braces value -> MYPOST after the table
- `cam_dialects` `probes_work_zero: true` (MillenniumOS, a post with `probe` lines); the setup panel's *Probe the Work Zero First* -> PMT `cam_dialects` row; MYPOST `probe` row
- Code (`mill.rs` `MillTemplate`, `template_of`; `model-api/src/cam.rs` `dialects`; `my_post.rs` `cam_my_post_dialects`; app `editMyPost`, `saveAsMyPost`, `CamMachinesDialog.cpp` Edit Machine's Save as My Post…) -> MYPOST code; Save as My Post… also in MYPOST "The post editor"
- Tests (named tests, `my_post_2880_tests.rs`, `tools/ui-cam-post-compare-test.sh`) -> MYPOST tests

#### CAM: Haas mills on the classic control and an example machine (mitcad#2901) (old 5209-5270)

- "GitHub mitcad/Mitcad#814" -> dropped: ticket number
- dialect `haas_pre_ngc`, label, `.nc`, classic control before NGC -> HAAS
- "MitCad's first built-in example machine" -> MMC (the example machines; "first" dropped: history)
- `cam_dialects` entry; controller/dialect take it; `cam_post` writes it; docs/cam.md *Post-processors* -> HAAS
- program rules (%, O1000, decimal points, no feed mode code, T M6 with G43 H, nothing moving Z before the first length offset, one M code a line, G98/G80) -> HAAS
- XY rapid as G1 at min(`max_feed`, `rapid_feed`) and why; between holes of a cycle -> HAAS
- refusals mist and air with texts -> HAAS
- `cam_library` lists examples after user/project: `library` `examples`, `path` null, `in_design`; `haas-mini-mill-pre-ngc`, name, dialect, version 1, no tools, resource path -> MMC and PMT `cam_library` row
- `cam_machine_from_library` `examples`: `as_id`, `origin` `{"library": "examples", "id", "version"}`; edited like any machine; saved with `cam_machine_to_library`; unknown id refused (text) -> MMC and PMT row
- `cam_library_machine` `examples` whole, `path` null -> PMT row and MMC
- examples read-only; library commands take `user` and `project` only ("as before" dropped) -> PMT intro
- dialect cannot be copied into a post of your own -> HAAS and PMT `cam_my_post_template` row (with the exact refusal text from the code)
- Code (`haas.rs` `HaasClassic`, `post/mod.rs` functions) -> HAAS code; (`library.rs` `EXAMPLES`, `example_machines`; `document/cam.rs` `cam_library_json`, `copy_cam_example_machine`, `cam_example_machine_json`; `CamMachinesDialog.cpp` `importMachine`: *MitCad example*) -> MTL code; `model-api/src/cam.rs` -> MTL code
- Tests (`haas_tests.rs` with its list, golden files, `gcode/tests.rs`) -> HAAS; `haas_pre_ngc_2901_tests.rs`: posting parts -> HAAS, listing/copy/edit -> MTL; `tools/ui-scripts/cam-machine-controllers.mitcad-ui` -> MTL

#### CAM: the post gate (H8) (old 5271-5283)

- "(H8)" -> dropped: idea code
- `cam_post` `check` (milling program checked first as Simulate, grid `resolution`/`max_nodes` as `cam_playback`'s), `write_anyway` -> GATE and the `cam_post` row
- blocked answer, message text, `checks` as `cam_playback`'s `problems` -> GATE
- `write_anyway` checked whether or not `check`; written with `checks`, program listing them after the notice; docs/cam.md "The post gate" -> GATE
- neither: "written as before" -> GATE "written unchecked" (history wording dropped)
- lathe setups not checked -> GATE
- Tests `post_gate_h8_tests.rs` -> GATE
- (from the code `core/model-api/src/cam.rs:488-497`, added: Post Process asks for `check`; `write_anyway` is never the default) -> GATE

#### From "CAM: setups, operations and machines" (old 2398-2743), A2's facts only

- **Machines** bullet: copies with their tool libraries, a design machines the same after a library changes -> PMT intro, MMC
- "(owner 12.11.2026: a tool library per machine in the user's settings, with a copy in the project)" -> MTL (the fact); "owner 12.11.2026" dropped: owner decision date
- `cam/machines/<id>.json`, `{"format": "mitcad-cam-machine", "version", "machine", "tools"}`; user's (`MITCAD_CAM_LIBRARY_DIR`, or the app's) and project's `cam-library` folder -> MTL
- **Milling machine check** bullet: spindle and feed limits; `placement` `[x, y, z]`; travel and keep-out zones; `spatial_checks_skipped` in `cam_generate` and `cam_toolpaths` for milling setups, true without placement; `wcs` places the work frame -> MMC
- **Messages** bullet's "an operation's own name leads the machine check's findings" -> MMC (the rest of that bullet: A1)
- rows `cam_machine_put` (fields; refusals with texts; "(mitcad#2119)", "(mitcad#2531)" dropped: ticket numbers; a design file's unknown controller read and kept, `cam_post` refuses) -> PMT Command table
- row `cam_machine_delete` -> PMT Command table
- row `cam_tool_put` (all fields, shape kinds, docs/cam.md "More milling kinds", router -> "Router Edge and router bits" now linked as [Router Edge: `router_edge`], result, undo) -> PMT Command table; contra-A2.md 3
- row `cam_tool_delete` -> PMT Command table
- row `cam_machine_from_library`, `cam_machine_to_library` -> PMT Command table
- row `cam_post` (fields `setup`, `dialect`, `units`, `operations` with its link, `copies` ("idea B3" dropped: idea code) with naming and refusals; result fields; the four-comment notice; refusals and messages) -> PMT Query table
- rows `cam_machines`, `cam_dialects`, `cam_library` -> PMT Query table
- Everything else in that section (setups, operations, generate, other queries, values, ids, wcs, stock, drilling, ...) -> A1

#### Facts added from the code and schemas (not in the old fragments)

- `cam_tool_put`: `cutting_data`, `insert`, `offset` (`core/mcp/src/schemas/cam.rs:242-270`); lathe tools on a lathe (schema description)
- `cam_machine_put`: `spin_up_seconds`, `power_kw`, `rigidity`, `table`, `lathe`, `origin`, the controller ids (`core/mcp/src/schemas/cam.rs:208-235`)
- `cam_machines_put`: at least one machine (`minItems: 1`), `take_waiting`'s meaning (schema)
- `cam_post_record` writes no file (schema restriction)
- `cam_post`: `check`, `write_anyway`, `resolution`, `max_nodes` named in its row (`core/model-api/src/cam.rs:472-499`)
- `cam_my_post_template`: the Haas refusal's exact text (`core/cam/src/my_post/tests.rs:195`)

## Completeness check, part B (CAM turning)

Each old section of part B (old manufacturing.md lines), each fact, and
where it is in the new text (`##` / `###` titles of the new text), or why it
was dropped. "TL" = "CAM: turning on a lathe".

#### CAM: turning on a lathe (mitcad#1869) — old lines 2993-3130

- Code pointers `core/cam/src/turning/`, `document/cam/turning.rs`; design docs/cam.md "Turning" -> TL (intro, Code line)
- A lathe setup turns bodies about the spindle axis; milling commands/queries carry it (link) -> TL intro
- Lathe = machine with `lathe` {turret_stations, chuck_diameter, chuck_length, axes} -> TL > Lathe machines
- Turning controllers fanuc_turning, linuxcnc_turning, the two remapped ones -> Lathe machines; CAM: lathe posts
- Milling dialect refused on lathe, turning on mill, words name the kind -> Lathe machines
- travel and zones in lathe axes: X radius, Y unused, Z along spindle -> Lathe machines (Y exception from the Y-axis section added)
- axes c + live_tools: live tools (link) -> Lathe machines; CAM: live tools on a lathe's C axis
- "y and b kept for later work and unused" -> contradiction 3 (contra-B.md): replaced by what the code does (Lathe machines; Y axis section)
- change_g30 (link) -> Lathe machines; A lathe's tool change position by G30
- cam_dialects lists turning dialects with lathe: true -> Lathe machines
- Lathe tools on lathe only, milling tools on mill only -> TL > Lathe tools
- Shapes turning{nose_radius}, boring{nose_radius}, grooving{width,nose_radius,inside}, parting{width}, threading{angle 60, inside, tip_radius (partial-profile; standard thread deeper/shallower; none full profile)} -> Lathe tools table (duplicate garbled fragment: contradiction 1)
- number = turret station 1-99, written T0101 with the same offset unless own offset (link) -> Lathe tools (contradiction 2)
- diameter = holder's size, boring bar must fit the bore -> Lathe tools
- flute_length deepest the insert cuts: 4 mm, grooving 5, parting 25 default -> Lathe tools
- length = overhang -> Lathe tools
- Work Z = spindle axis, wcs.z axis or cylindrical face, design Z through middle of bodies default, pointing away from chuck -> TL > Lathe setups
- Work zero: part front (stock point, part_front), stock_front, part_back, wcs.origin point / flat face or plane across axis, refusal message -> Lathe setups
- lathe.origin_z (0 default; 5 = 5 mm behind; -50 = 50 mm in front) -> Lathe setups
- profile, stock, spun target, toolpaths, program, checks all in work coordinates -> Lathe setups
- (mitcad#2761) -> dropped: ticket number
- stock around_bodies a bar: side radius, top in front, bottom behind; or stock body -> Lathe setups
- lathe.stock_bore -> Lathe setups
- stock_diameter, stock_length with around_bodies: in place of side/bottom, length from stock face, top in front, margins default; thinner/shorter bar refused in words; stock body keeps its size -> Lathe setups
- change_diameter, change_z: tool change position, 50 mm clear default -> Lathe setups
- origin_z, program_number (O1000), chuck_gap -> Lathe setups
- spun_target (link), reverse_z (written only when set; link) -> Lathe setups; The spun target; CAM: Reverse Z on a lathe setup
- lathe cleared by null -> Lathe setups
- lathe.profiles: points profiles and setup without bodies (link) -> Lathe setups; CAM: points profiles for turning
- cam_setups turning: true, work.turning {part, stock_back, change}: chains {x,z,bulge} -> Lathe setups
- Turning ops only on lathe setup; milling kinds refused there, turning kinds on mill -> TL > Turning operations
- Common fields tool, heights (clearance 2 mm, retract 0.5 mm), stock_to_leave radius, spindle, coolant (flood only on Fanuc), turning {surface_speed, max_rpm, constant_rpm, feed_per_rev, depth_of_cut, peck, stock_to_leave_z, limit_from, limit_to, limit_x} -> Turning operations (`profile` added from the points-profile section)
- Limits along Z of turn_rough/turn_finish; limit_x also on turn_face (links) -> Turning operations
- Kind table: turn_face, turn_rough, turn_finish, turn_groove, turn_part_off, turn_thread rows with all fields, defaults, behaviour, G71/G70/G76 -> Turning operations table (verbatim apart from links and ticket numbers)
- turn_thread depth corrected for tip (mitcad#3641) -> Turning operations table; "(mitcad#3641)" dropped: ticket number
- turn_thread diameter_end / thread {standard, designation} (mitcad#2782) link -> Turning operations table; ticket number dropped from text (anchor kept)
- Spindle G96 under max_rpm (G50), 200/150/100/80 m/min defaults, threading and constant_rpm at G97 -> Turning operations (Spindle bullet)
- cam_generate/cam_toolpaths turning: true, toolpath.moves [x,0,z], arcs as short lines, feeds per rev; turn_path [x,z], center/cw, lead, cycle -> TL > Lathe toolpaths, programs and simulation
- Lathe check (findings with placement; Z = work zero's machine Z): station not on turret, speed/limit, feed per rev times speed beyond max_feed, travel, zones, chuck -> Lathe toolpaths, programs and simulation
- cam_post Fanuc details (%, program number, X diameter, G99, G50/G96/G97, G71/G70, two-block G76 with canned_cycles else G1/G2/G3/G32) -> CAM: lathe posts > Fanuc (turning)
- Program check reads back; cycles list; refusal "The written program does not read back as meant: ..." -> Lathe toolpaths, programs and simulation; CAM: lathe posts intro
- cam_simulate {turning, work, stock {z, inner, outer}, left, left_at, gouges, rapid_cuts}, resolution 0.05 mm -> Lathe toolpaths, programs and simulation
- Refusal messages (6) -> TL (Refused in words)
- Code and Tests lines -> TL (Code/Tests)

#### CAM: live tools on a lathe's C axis (mitcad#2067) — old lines 3131-3228

- Code pointers live.rs; design docs "Live tools on the C axis" -> CAM: live tools on a lathe's C axis (intro, Code)
- axes c + live_tools: mills and drills face and diameter, spindle as C axis -> same section intro
- mill_turn: live_min_rpm 0, live_max_rpm 6000, codes c_axis_on, c_axis_off, c_clamp, c_unclamp, live_cw, live_ccw, live_stop with defaults; whole left out of file at defaults; {rpm} only name filled -> same section, "The lathe"
- Live tools = milling shapes flat, ball, bull, drill, chamfer, engraver on stations 1-99; mount axial (default)/radial; lathe without them takes lathe tools only; mount on mill or lathe tool refused -> same section, "Live tools" (+ "head" from the Y-axis section)
- Live operations facing, contour, pocket, adaptive, drill with live face (default)/diameter -> "Live operations"
- Face: mill's in lathe work coordinates, stock box round bar, inputs level with face, drilling bottom deepest hole's else given, hole not along spindle refused -> "Live operations"
- Diameter: top/bottom/clearance/retract are diameters, step_down a depth; drill points (holes pointing at axis or points on diameter); contour/pocket/adaptive take faces round the axis at one radius, unrolled from widest gap -> "Live operations"
- Holder must fit; turning op takes no live and no live tool -> "Live operations"
- cam_generate/cam_toolpaths: toolpath wrapped, live {side, path}, side face/diameter{radius}, path frames -> "cam_generate, cam_toolpaths" (plane side added from Y-axis section)
- Lathe check: lathe without C/live tools, live speed, feed vs max_feed, travel/zones/chuck at distance from axis -> same bullet
- cam_post: M5, c_axis_on, G98, live_cw; drilling indexed G0 X C / G0 Z C clamped, or G83/G87 with R and Q µm, G80 with canned_cycles; polar G17 G12.1..G13.1 G18; cylindrical G19 G7.1 C<r>..G7.1 C0. G18; rapids as G1 at fastest feed; live_stop, c_axis_off, G99; program check live_moves and its refusals -> "cam_post"
- cam_simulate live per side {side, operations, grid, initial, heights, part, removed, rapid_cuts, remaining {...}} -> "cam_simulate"
- Refusal messages (6) -> same section, Refused in words ("Tool 120 ..." moved to the Live tools bullet)
- Code and Tests -> same section

#### CAM: the Y axis, the B head and the sub-spindle (mitcad#2319) — old lines 3229-3310

- Code pointers; design docs title -> CAM: the Y axis and the B head on a lathe (intro, Code); CAM: the sub-spindle (intro)
- "The commands and queries of the previous section carry it" -> dropped: duplicate of the intro links
- axes y (turret in Y; travel Y min/max), b (tilting head), sub_spindle; y, b need c + live_tools, message -> Lathe machines; Y axis section
- mill_turn b_clamp M107, b_unclamp M108 -> Y axis section
- mill_turn sub_axis (A; B without B head, or E), sync_on M213, sync_off M212, sub_chuck_close M78, sub_chuck_open M79, main_chuck_open M69, sub_cw M203, sub_ccw M204, sub_stop M205 -> CAM: the sub-spindle, "The lathe"
- mount "head": face, diameter, planes, tilted planes; refused without b -> Y axis section "Tools"; live tools section "Live tools"
- Plane: live "plane", plane {c, b} with defaults from inputs; meaning of c and b; frame; stock; depths/heights along z; drilling square; bottom; holder fit radial/axial/head; refusal without Y -> Y axis section "On a plane"
- Wrapped sketches on diameter: region/curves of sketch on plane along axis, cylinder radius, bottom must be given, not with faces -> Y axis section "Wrapped sketches"
- Sub-spindle hand_over {grip_z, withdraw, rpm, feed, work_offset} defaults -> Handing the part over to the sub-spindle
- turning op sub_spindle: true turns back after it; part turned round about work X; stock from last parting off -> Handing the part over
- Live ops on sub-spindle (link to 2375) -> Live tools on the sub-spindle
- lathe without sub-spindle refusal "The lathe has no sub-spindle to turn the part's back." -> Handing the part over
- cam_toolpaths sub_spindle: true, toolpath where it was -> Handing the part over
- cam_toolpaths plane live.side {"kind": "plane", c, b} -> Y axis section; live tools section
- cam_post plane: G0 C with c_clamp, G17/G19 words and arcs, G18 after; tilted: b_unclamp, G68.2 ..., G53.1, b_clamp, G69, G18; head tool G0 B between clamps; drilling G83 X Y Z R (Q) F, G87 Z Y X -> Y axis section "cam_post"
- cam_post hand-over sequence -> Handing the part over "cam_post"
- program check: live_moves plane/tilted; refuses Y move while spindle turns, G68.2 without six words, G53.1 without it, tool change/end in it, cut from unknown place, sub/head axis with tool's -> Y axis section "cam_post"
- cam_simulate live per plane; solid {step, cubes, initial, volume, milled, left, gouge, gouges, rapid_cuts, mesh} -> Y axis section "cam_simulate"
- Tests axes_tests.rs (both) -> Y axis section Tests; CAM: the sub-spindle Tests

#### CAM: live tools on the sub-spindle (mitcad#2375) — old lines 3311-3388

- "The follow-up of ..." -> dropped: history
- Summary (live tools cut back, sub C axis, speeds, travel, chuck; lathe check) -> CAM: the sub-spindle intro and subsections
- Code pointers; design "Live tools on the sub-spindle" -> CAM: the sub-spindle (intro, Code)
- mill_turn sub_c_axis_on (1-8 blocks, default), sub_c_axis_off, sub_c_clamp M114, sub_c_unclamp M115 -> CAM: the sub-spindle "The lathe"
- sub_spindle {min_rpm, max_rpm (0 main's range), travel [lowest, highest] machine Z of jaws' face (none not checked), chuck_diameter}; refusal messages (3) -> CAM: the sub-spindle "The lathe"
- Live op on sub-spindle after hand-over, computed in sub-spindle work coordinates (turned about work X at back; X as main, Y and Z turned; zero at back); inputs read there; C angle -> Live tools on the sub-spindle "Operations"
- Sub-spindle ops (turning and live) come after main's -> Handing the part over
- Non-live milling op refused on sub-spindle, message -> Live tools on the sub-spindle
- cam_toolpaths sub_spindle: true, toolpath where it was, live in sub coordinates -> Live tools on the sub-spindle
- cam_post: sub_stop, sub_c_axis_on, G98, live tool start; sides as on main with sub clamps, G83/G87, interpolations, planes G17/G19/G68.2; sub work offset; live_stop, sub_c_axis_off, G99; check reads with own codes, sub_stop stops the holding spindle like M5 -> Live tools on the sub-spindle "cam_post"
- Lathe check: hand-over jaws within travel, message; synchronized speed message; sub-spindle turning speeds message; main part-off at both speeds (mitcad#2527: number dropped) -> Handing the part over "The lathe check"
- Ops' tools at machine places pulled back by withdraw within turret travel, clear of zones, main chuck, sub chuck (message, behind jaws within diameter); at; lathe without sub-spindle message -> Live tools on the sub-spindle "The lathe check"
- cam_simulate live groups for sub ops, maps as sub holds stock (remnant gone), model places; solid cuts them, remnant gone -> Live tools on the sub-spindle "cam_simulate"
- Tests sub_live_tests (both), UI test and the two ctests -> CAM: the sub-spindle Tests

#### CAM: the sub-spindle's body, its moving zones and a Z-only control (mitcad#2392) — old lines 3389-3456

- "The follow-up of ..." -> dropped: history
- Summary; code pointers; design docs title -> CAM: the sub-spindle (intro, Code)
- sub_spindle chuck_length (0 without end; "as before" dropped: history), housing_diameter, housing_length (0 none / without end), park (default highest travel end; with neither not checked), zones [{name, bounds}] (X machine's, Z from jaws' face, positive away; Y kept not checked) -> The sub-spindle's body and its moving zones (Y: "checked on a lathe with a Y axis only", from the zones-Y rule of mitcad#2412)
- mill_turn.sub_mirror_z_only (false) -> CAM: the sub-spindle "The lathe"; A control that mirrors only Z
- Refusal messages (3) -> The sub-spindle's body and its moving zones
- Lathe check: tool clear of chuck, housing, zones where the sub-spindle is (after hand-over, gripping for parting off, waiting); messages (3); at; findings by operation, hand-over's first -> The sub-spindle's body and its moving zones "The lathe check"
- cam_simulate sub_spindle_hits; without placement main's left out -> same, "cam_simulate"
- cam_post with sub_mirror_z_only: Y and C turned round (all listed places), arcs across Y reversed; turning, X, Z, hand-over as they are -> A control that mirrors only Z on the sub-spindle
- Main-spindle op after sub's: cam_generate failed + error message, others computed; cam_setups/cam_operations problem; cam_post/cam_simulate refuse -> Operations on the main spindle after the sub-spindle's
- Tests sub_body_tests (both), app/tests/cam_sub_order.cpp, UI test -> CAM: the sub-spindle Tests

#### CAM: the sub-spindle drawn in Simulate, the turret's body against it, its own profile (mitcad#2405) — old lines 3457-3507

- "The follow-up of ..." -> dropped: history
- Code pointers; design docs title -> CAM: the sub-spindle (intro); CAM: the turret's body ... (Code)
- turret_body {x, z} from controlled point, X radius positive away, Z positive away from main spindle; left out when none -> CAM: the turret's body and the zones in the lathe check "The lathe"
- Checked against sub body and moving zones -> same, "The turret's findings"
- sub_spindle.profile [[z, diameter]] semantics -> The sub-spindle's body and its moving zones
- Refusals: turret body, profile -> turret section; sub-spindle body section
- Profile as a third part, message "runs into the sub-spindle's body" -> The sub-spindle's body and its moving zones "The lathe check"
- Turret box vs chuck, housing, profile, moving zones; one finding per op and part after tool's; 4 messages; at -> CAM: the turret's body ... "The turret's findings"
- cam_simulate sub_spindle: null cases; outline [behind, radius] parts (chuck, housing, profile; endless part as long as diameter, at least 20 mm); operations {id, face} with the three cases; null face without placement -> The sub-spindle's body and its moving zones "cam_simulate"
- Tests sub_turret_tests (both), app/tests/cam_sub_drawn.cpp, UI test -> CAM: the sub-spindle Tests; turret section Tests (core one)

#### CAM: the zones and the turret drawn in Simulate, the turret against the main chuck and the fixed zones (mitcad#2412) — old lines 3508-3555

- "The follow-up of ..." -> dropped: history
- Code pointers turret, drawn, lathe, check; design docs title -> CAM: the turret's body and the zones in the lathe check
- station_bodies [{station, x, z}] in place of turret_body; refusals (2) -> same, "The lathe"
- Lathe check: turret box vs main chuck (behind jaws, chuck_gap, within diameter) and fixed zones; messages (2); at -> same, "The turret's findings"
- Zones' Y on lathe with Y axis, by tool point and turret body, machine Y (turning at 0); equal Y bounds not limited -> same, "The zones' Y"
- cam_simulate turret_hits (empty without placement); zones per op {id, zones [{name, moving, min, max}]} with rules; turret per op {id, x, z, x_axis} with x_axis null case -> same, "cam_simulate"
- Tests turret_tests (both), app/tests/cam_machine_drawn.cpp, UI test -> same, Tests

#### CAM: LinuxCNC on a lathe (mitcad#2425) — old lines 3556-3598

- linuxcnc_turning ("LinuxCNC (turning)", .ngc) as controller, listed after fanuc_turning with lathe: true; setup dialect and cam_post dialect -> CAM: lathe posts > LinuxCNC (turning)
- "GitHub mitcad/Mitcad#669" -> dropped: ticket number
- linuxcnc milling dialect "still" does not post a lathe setup, message -> LinuxCNC (turning) ("still": history wording dropped); message in CAM: lathe posts intro
- linuxcnc_turning on a mill refused, message -> LinuxCNC (turning); Lathe machines
- cam_post: longhand with comment; header words; G64 P; work offset; tool change words (G43 H, M6 alone with tool_length_offset false); spindle G96 D S M3 (ft/min in inches) / G97; restarted after change; coolant; G0-G3 X diameter, I radius; G33 Z K; G97 (mitcad#2803 dropped), M2, % at end; read back as LinuxCNC (cycles empty) -> LinuxCNC (turning) "cam_post"
- Remapped T word controllers (link) -> LinuxCNC with a remapped T word
- Refusals: live tools, sub-spindle, air blast, probing -> LinuxCNC (turning)
- Code and Tests -> LinuxCNC (turning)

#### CAM: manual G-code in a lathe setup (mitcad#2506) — old lines 3599-3674

- Purpose: stock handling between operations, e.g. bar pull; "GitHub mitcad/Mitcad#713" dropped: ticket number; design docs "Manual G-code" -> CAM: manual G-code intro
- lathe.manual_code list (max 64) {name default, after, text max 500 lines}; set via cam_setup_add/edit (changes.lathe replaces whole); kept in file; refusals (2) -> Manual G-code in a lathe setup
- delete/move into another setup leave blocks after operation before (left out if first); move within setup takes them; suppressed op's blocks stay -> Manual G-code in a lathe setup "Places"
- cam_post: placement, before (coolant off, live tool and C off, rapid to change position, spindle stop), lines trimmed, blanks left out, numbered with line_numbers, fencing comments always; after (modes, work offset incl. sub's, M9, spindle stop, next op from tool change); result manual [{name, from, to}], lines between not read back -> Manual G-code in a lathe setup "cam_post" (G30 with change_g30 added from the G30 section)
- "A setup without blocks posts as before (no manual)" -> "A setup without blocks has no `manual`" ("as before": history wording)
- cam_post refusals list and hand-over message -> Manual G-code in a lathe setup
- cam_simulate and lathe check do not see the moves -> CAM: manual G-code intro
- Mill setups (PT4: code dropped): manual_code on setup, changes.manual_code whole list, [] clears; same refusals and place rules; post: M5, M9, rapid to safe Z (only with length offset; none at start or after another block); fencing comments; after: modes and work offset again (header lines listed), next op from tool change (listed); dialects that write (LinuxCNC rules; Haas, Mach3, Mach4, grbl, grblHAL, Carvera, Carvera Air, RepRapFirmware Fanuc rules); Estlcam, MillenniumOS, own posts refuse, message; simulation and machine check do not see -> Manual G-code in a mill setup; CAM: manual G-code intro
- "A mill setup without blocks posts byte-identical" -> "A mill setup without blocks posts nothing of them" (comparison with the old program is history)
- Setup panel New Setup editing (Name, After, G-code, up/down/remove); Browser lists blocks after op -> CAM: manual G-code intro
- Code and Tests -> CAM: manual G-code

#### CAM: Turn Finishing into undercuts (mitcad#2503) — old lines 3675-3732

- turn_finish kind takes plunge; undercut definition (neck, recess, ball's back) -> CAM: turning into undercuts intro; "GitHub mitcad/Mitcad#707" dropped: ticket number
- Roughing bridges them unless it plunges (link) -> plunge table "none" row; Turn Roughing into undercuts
- "none" default, left out of operation when chosen; "so designs written before keep their operations and toolpaths" -> plunge table (the history clause dropped: history)
- "tool": back angle less 2 degrees; steeper wall left along a line; tool without insert fails with message -> plunge table
- "free": every wall, user makes sure -> plunge table
- Finish one pass: depth under bridged contour (radius along X, between arc vertices) must not pass flute_length unless a roughing before leaves less (mitcad#2549 dropped) -> Turn Finishing into undercuts
- Failure message, place (point painted on hover), agent detail (work Z, raw error's placed tail) -> Turn Finishing into undercuts
- G70 only where contour is the roughing's; else move by move -> Turn Finishing into undercuts
- cam_simulate trailing edge at back angle, gouge; tool without keeps flat edge -> TL > Lathe toolpaths, programs and simulation (cam_simulate)
- Code and Tests -> CAM: turning into undercuts (Code/Tests)

#### CAM: a turning tool's insert and holder (mitcad#2502) — old lines 3733-3810

- Turning tool or boring bar may keep insert and holder ("GitHub mitcad/Mitcad#705" dropped) -> CAM: a turning tool's insert and holder
- insert {insert, holder, tip_angle, approach_angle, hand} each optional; insert code format, shapes S T C D E M V, refusal message -> same
- holder code formats, style approach angles L 95, J 93, V 72.5, hand -> same
- typed values over codes or alone -> same
- Typed wins; defaults without codes (95°, neutral 90 − half tip; tip angle 80 without either; right hand); nose radius rule; empty insert is none -> same
- Refusals by cam_tool_put and cam_tool_shape (6 messages) -> same
- Tool as kept: insert {insert, holder}, tip_angle, approach_angle, hand, edge_length, typed {...}; typed used by editor -> same
- "Tools and design files without an insert are read and written as before; the field is written only when there is one" -> same, rewritten as current rule ("as before": history)
- Query table cam_tool_shape, cam_tool_bodies, cam_table, cam_table_from_file, cam_fixtures, cam_fixture_library, cam_holders, cam_holder_from_body (all fields and results) -> CAM: tool shapes, holders, machine tables and fixtures (one row each; idea codes S4a, TL6b, FX1, FX2 dropped: roadmap codes)
- Example back angles CNMG 120408 in PCLNR 2525 M12 5°/0.8 mm; VBMT 160404 in SVJBR 52° -> CAM: a turning tool's insert and holder
- Machines and Tools Add Tool…/Edit Tool… show codes etc., ask cam_tool_shape (CamMachinesDialog.cpp, askTool) -> same
- "Undercut toolpaths and checking the holder for collisions are later work." -> dropped: history/plan, contradicted by the undercut sections (contradiction 4)
- Code and Tests (last test clause "tools without an insert as before" -> "tools without an insert") -> same

#### CAM: Turn Roughing into undercuts (mitcad#2549) — old lines 3811-3894

- turn_rough takes plunge with the same modes ("GitHub mitcad/Mitcad#733" dropped); none default left out ("so designs written before keep their roughing and its G71": history clause dropped; G71 kept stated in plunge table); tool mode same refusal words; free -> CAM: turning into undercuts (plunge table)
- Contour = finish contour at plunge angle offset by larger allowance, true offset; G71 shift would leave less; without plunge X/Z allowances as they are -> Turn Roughing into undercuts
- Levels; open-to-face vs pocket passes -> same
- Pocket by pocket, travel over cut stock, back off at 45° by retract ≤ half pass -> same
- Then once along contour, back to start -> same
- Written as moves; non-plunging stays G71 in same program; cam_post writes generated moves -> same
- Plunging finish deeper after roughings; which roughings count (all conditions); what one leaves (depth, larger stock, nose difference); least counts at point of most -> same, "A plunging finish after roughings" (the same-geometry condition merged from the points-profile section)
- "With no roughing that counts the finish is refused as before, now saying to rough it first" -> Turn Finishing into undercuts (message already says "rough it first"; history wording dropped)
- Too-much message, place, agent detail -> Turn Roughing into undercuts
- "An undercut within the insert's depth of cut is finished as before, roughing or not" -> Turn Finishing into undercuts ("whether a roughing is before it or not")
- Fingerprint holds roughings' fingerprints; edits/suppress/move -> Turn Roughing into undercuts "Out of date"
- In the application: Plunge -> CAM: turning into undercuts
- Code and Tests -> CAM: turning into undercuts

#### CAM: Turning limits and the spun target (mitcad#2629) — old lines 4017-4109

- "GitHub mitcad/Mitcad#690 asked ..." -> purpose kept as current text (CAM: turning limits and the spun target intro); ticket number dropped
- limit_from/limit_to lengths in work Z; each default; neither = whole side ("designs written before ... as before": history dropped) -> Turning limits along Z
- Stretch, stock beyond left, at limit_to straight out (no nose run-on), at limit_from entry (rapid above stock, entry angle rules, mitcad#2760 link) -> Turning limits along Z; Going down into the stock at a limit
- Entry angle 0 refused, message -> Going down into the stock at a limit
- Roughing G71 with only limit_to; moves with limit_from, larger stock all round -> Turning limits along Z
- Finishing stays G70 -> same
- Plunging finish after roughings: limits count -> same
- Refusals (2) -> same (plus "limits must be numbers", contradiction 5)
- Spun target: lathe.spun_target true, left out when off; definition; stock sized round spun outside; live ops read bodies; only turning profile changes -> The spun target
- How (mesh 0.005 mm, slices, 0.25 mm, envelope) -> The spun target
- Exact where nothing off the plane -> The spun target
- Sub-spindle back spun too -> The spun target
- In the application: Limits Z+/Z- (mitcad#2945 dropped), Spun Target under Lathe -> CAM: turning limits and the spun target intro
- Code and Tests -> CAM: turning limits and the spun target

#### Reverse Z on a lathe setup (mitcad#2763) — old lines 4110-4142

- Purpose (part turned round for second operation) -> CAM: Reverse Z on a lathe setup
- lathe.reverse_z true: Z the other way whatever the pick's direction -> same
- JSON example cam_setup_edit -> same (kept verbatim)
- Decided in Document::turn_frame before derivations; four consequences -> same
- Written only when set; "files without it open with their setups turned as before" -> "a setup without it is turned with Z away from the chuck" (history wording dropped)
- Part of definition: out of date; mill setup unchanged -> same
- Tests -> same

#### CAM: A limit in X on turning (mitcad#2764) — old lines 4143-4204

- Purpose (GitHub mitcad/Mitcad#834 dropped) -> CAM: turning limits and the spun target intro
- limit_x diameter, left out none ("and nothing changes"), on turn_rough/finish/face, with Z limits and plunge; only decides cutting, design not changed -> A turning limit in X; section intro
- Roughing/finishing along the limit, clipping, contour kinds keep to it, G71 stays ("cut as before" -> "are cut") -> A turning limit in X
- Facing stops at limit, out along face by nose width (≥ clearance), no rapid inside; limit at/inside end changes nothing -> same
- Finish after roughings: X-limited roughing leaves material ("so the check only gets stricter": dropped, a comparison with before) -> same
- 0 outside no limit; bore limit inside own bore leaves nothing -> same
- Refusals (5) -> same
- In the application: Limit X under Limits (rough, finish), Turn Facing's own Limits, "No limit" -> CAM: turning limits and the spun target intro
- Code and Tests -> CAM: turning limits and the spun target

#### CAM: a lathe's tool change position by G30 (mitcad#2765) — old lines 4205-4269

- Code pointers; design docs Turning -> A lathe's tool change position by G30 (Code)
- G30 position explained (Fanuc second reference point, LinuxCNC parameters 5181-5189) -> same
- JSON example cam_machine_put -> same (verbatim)
- change_g30 optional, default false, written only when set, kept in library copy; G30 before each change (live too), before manual code, at end; rapid left out; hand-over still to setup's position ("still" dropped) -> same
- Fanuc G30 U0. W0.; without U/W no axis moves -> same
- LinuxCNC G30 alone; axis word passes first; U and W are axes -> same (applies to the remapped dialects too, as their section says `G30` alone)
- After G30 nothing assumed; next turning move X and Z; live tool one leg at a time -> same
- MitCad does not know G30 position; toolpaths/check/sim take setup's; advice; Fanuc each axis own rate; remapped M6 check; "With change_g30 off nothing changes" -> same (rewritten as "goes to the setup's change position by a rapid")
- Program check rules and refusals; G30.1 not read -> same
- Tests -> same

#### CAM: A tool without its insert at a turning limit (mitcad#2760) — old lines 4270-4301

- GitHub mitcad/Mitcad#837 -> dropped: ticket number
- At limit_from inside part: no steeper than entry angle; with none from insert/holder (back angle − 2°) -> Going down into the stock at a limit
- Tool without insert/holder: no room known, explanation; "(every one made before the insert geometry, mitcad#2502)" -> dropped: history
- Entry angle 0, refused before path or G-code, message -> Going down into the stock at a limit
- With insert: ramps no steeper ("as before" dropped) -> same
- free straight down; tool with insert angle, without refused ("as before" dropped) with message -> same
- No entry cases work with any tool -> same
- One place for the angle; refused roughing counts as leaving nothing known -> same
- Tests turn_entry_2760_tests.rs, spun_limits_2629_tests.rs -> CAM: turning limits and the spun target Tests

#### CAM: Points profiles for turning (mitcad#2766) — old lines 4302-4421

- Definition, purpose (GitHub mitcad/Mitcad#838 dropped); setup without bodies turns bar alone -> CAM: points profiles for turning
- lathe.profiles of cam_setup_add/edit, whole list; JSON example -> same (verbatim)
- id, name kept through save -> same
- Rows: x diameter, z from work zero; angle rules; first row both; angle with both within 0.01° -> Points profile rows
- corner/chamfer; not on first/last -> Points profile rows
- Values numbers or expressions, kept as typed; parameters not deleted, follow rename -> Points profile rows
- Limits 64/500, name, ids apart; duplicate id refusal; file opens without CAM -> CAM: points profiles for turning
- Rows refused in words where used, prefix at Generate, 9 messages; never guessed -> Points profile rows
- turning.profile on rough/finish; follows on its side with stock, limits, allowances, plunge -> Operations that follow a points profile
- Profile starting behind face: stock in front, start as limit_from, entry -> same
- Finish counts only roughings of same geometry -> same; Turn Roughing into undercuts
- Unknown profile refusal; setup edit removing used profile refused (link) -> same; Points profiles edited, copied, shown and deleted
- Other kinds refuse profile, message; file with missing profile opens, Generate failure message -> Operations that follow a points profile
- Profile is part of fingerprint; other profile edits don't; "operations without profile keep their toolpaths and generate as before" -> same ("Operations without `profile` follow the model"; history wording dropped)
- Setup without bodies: spindle axis, work zero defaults, bar via stock_diameter/length or body, stock_bore tube; part from zero to chuck; facing; roughings need profile (message); no bar size work error message; bar not reaching refused (link); hand-over refused message; cam_simulate compares with last finish/roughing profile on main -> A lathe setup without bodies
- cam_points_path query -> CAM: turning on a lathe (Query table)
- Tests -> CAM: points profiles for turning Tests

#### CAM: Points profiles edited, copied and shown (mitcad#2767) — old lines 4422-4464

- Edited from operations, copied, drawn with eye (GitHub mitcad/Mitcad#850 dropped) -> Points profiles edited, copied, shown and deleted intro
- visible example and rules; written only when false ("so designs from before it open with every profile shown": history clause dropped, the default true states it); display state -> CAM: points profiles for turning (`visible` bullet, with its JSON example)
- Fingerprint counts only followed profile's rows as evaluated; name and eye not; list of changes leaving toolpaths up to date; row edits and parameter changes put out of date -> Operations that follow a points profile ("What a toolpath depends on")
- Copy: new id, rows as they are; Save as a new profile; original unchanged -> Points profiles edited, copied, shown and deleted
- Code and Tests -> CAM: points profiles for turning

#### CAM: LinuxCNC on a lathe with a remapped T word (mitcad#2804) — old lines 4541-4594

- GitHub mitcad/Mitcad#869 -> dropped: ticket number
- Problem statement (bare T3 without wear; G43 geometry alone) -> LinuxCNC with a remapped T word
- Two dialects, listing, controller/setup/post dialect, opt-in -> same
- Table ids/labels/T words -> same (verbatim)
- cam_post: line for line as linuxcnc_turning, T word alone, no M6, no G43, tool list words; tool without offset takes station's; own offset (link) -> same
- Refusals: numbers outside 1-99 messages; rest as linuxcnc_turning naming dialect -> same
- "linuxcnc_turning and fanuc_turning write as before" -> dropped: history (they are described in their own sections)
- Configuration in docs/cam.md "Turning" -> same
- Code and Tests -> same

#### CAM: A lathe job without a model end to end (mitcad#2816) — old lines 4786-4831

- Setup without bodies carries a whole job on an empty design (GitHub mitcad/Mitcad#853 dropped); commands sequence -> A lathe setup without bodies
- Facing on bar and tube; tube's part inside/outside -> same
- Simulate compares with profile per side ("as before" dropped); bore profile continued; solid compares with revolved section; left/gouge half-cube rules; "before, an empty mesh counted the whole stock as left" -> dropped: history; "Setups with bodies compare with their mesh as before" -> kept without "as before"
- Refusals in work.error and at Generate (4 messages; "(unchanged)" dropped: history) -> same
- Tests solid_section_2816_tests.rs, bar_only_2816_tests.rs (the "reporter's" stepped pin -> "a stepped pin"), UI test ui-cam-bar-only -> CAM: points profiles for turning Tests

#### CAM: Points profiles deleted (mitcad#2817) — old lines 4832-4865

- Deleted by cam_setup_edit leaving it out (GitHub mitcad/Mitcad#850 dropped); Browser Delete -> Points profiles edited, copied, shown and deleted
- In-use profile stays: refusal before change, messages (plural and single); any dropping edit checked, clearing lathe too; goes once unused -> same
- Unused: one undo step, not in fingerprint, toolpaths up to date; undo restores with visible -> same
- Profiles and manual G-code together: one edit -> same
- Code and Tests -> CAM: points profiles for turning

#### CAM: a lathe tool's own offset number (mitcad#2828) — old lines 5037-5077

- Definition -> CAM: a lathe tool's own offset number
- cam_tool_put and cam_machine_put tools take offset 1-99 on lathe tools; default station's ("as before" dropped); kept and saved; listing in cam_machines; cam_tool_shape -> same
- cam_post per dialect table -> same (table, with the "without offset" words in a column)
- "A tool without one writes as before (T0303, T3 M6 G43)" -> table column "Without `offset`" (history wording dropped)
- Refusals at put and before posting, messages -> same
- Machines and Tools Offset Number UI -> same
- Code and Tests -> same

## Completeness check, part C

Each old section's facts, and where they are in the new text (headings of
the new manufacturing.md), or why they were dropped.

#### Router Edge at inside corners: the bit's turn in the cut (mitcad#4949) (old lines 5-75)

- GitHub number and the report's story (L-shaped block, peak at the inside corner, ghost turn in the preview, profile gone from all but two of six edges without a message) -> dropped: ticket number and history (the bug report); the rules it led to are kept below
- the turn at a stop: inside corner between two runs and a free end stopped against a next side that turns in -> Router Edge along edges ("The bit's turn at a stop")
- the turn was the whole bit turned about its axis, overlapping both runs, which the kernel's join did not keep -> dropped: history (the old construction)
- the turn is the runs' own section turned about the bit's axis (bearing's centre where it stops) only where no run cuts -> Router Edge along edges
- at an inside corner: from the end face of the run arriving, clockwise seen from the router, to the start face of the run leaving -> Router Edge along edges
- at a free end stopped against the next side: from the run's end over the half turn ahead and on over that side as far as the bit reaches (more than half a turn where the corner turns more than a right angle); the same back from the start of a run that starts at one -> Router Edge along edges
- the runs and the turn meet face to face -> Router Edge along edges
- what is cut: within the bit's reach the corner cut down to the cutter's height (the bit's round); only a corner out of reach (narrow notch) keeps a peak up to the face -> Router Edge along edges
- the turn's faces keep their names (the section's curves numbered after the runs') -> Router Edge's face names, preview and refusals
- runs and turns joined one by one; the kernel's join gives nothing back for a solid touching none joined so far -> Router Edge along edges ("Joining the runs": one by one; the kernel detail rephrased as the rule)
- runs either side of an inside corner do not meet; only the turn joins them -> Router Edge along edges
- six-edge L: the run leaving the corner was dropped -> dropped: history (the bug)
- a solid that meets none joined so far stays a part of its own until a later solid joins them -> Router Edge along edges
- a refused join says what it could not join, message `the geometry kernel could not join the router bit's turn ...` -> Router Edge along edges
- after the join a point inside each run and turn must be inside the tool, message `the geometry kernel lost the cut along an edge ...` -> Router Edge along edges
- after the cut, material beside the middle of each run and past a corner within reach must be gone, message `the geometry kernel left the profile along an edge picked uncut ...` -> Router Edge along edges
- the feature then fails, the body stays as it was -> Router Edge along edges
- checks not made where the kernel cannot tell points inside a solid (mock kernel) -> Router Edge along edges
- preview draws the tool (the cut's solid partly above the face on purpose); at an inside corner the turn, which the cut takes whole: preview shows what OK makes -> Router Edge's face names, preview and refusals ("as it always has" dropped: history)
- unchanged: outside corners and their run-outs -> Router Edge along edges (outside corners, free ends run out)
- unchanged: free end that runs out or ends in the bit's whole round -> Router Edge along edges (free ends)
- unchanged: Router Edge along a path (its corners and stops turn the whole bit) -> Router Edge along a path
- unchanged: Wood Joint's routed groove -> Wood Joint's sliding dovetail
- unchanged: the refusals, the cut's face names, Router Edge milling's centre lines (`RouterRun`) -> their sections (Router Edge's face names, preview and refusals; Router Edge milling)
- Code: `Sector`, `sector`, `sector_section`, `build`, `fuse`, `check_tool`, `check_cut` -> Router Edge: `router_edge` (Code line)
- Tests: `router_edge.rs` (sector of inside corner and free end, its section, points looked for) -> Router Edge: `router_edge` (Tests)
- Tests: `router_edge_tests.rs` (join refused: message, board unchanged) -> Router Edge: `router_edge` (Tests)
- Tests: `cli.router_edge_inside_corners` (L with four and six edges, runs joined apart, every profile, obtuse and acute corner, faces, edges gone but beside the acute corner) -> Router Edge: `router_edge` (Tests)
- Tests: `cli.router_edge_inside_corner_reported` (the reported design, skipped without it) -> Router Edge: `router_edge` (Tests; "reporter's" -> "a reported design")

#### Kerf Cuts (old lines 933-1057)

- the two JSON examples -> Kerf Cuts: `kerf_cuts`
- a row of parallel kerfs in the side inside a bend so the board bends when they close -> Kerf Cuts
- (mitcad/Mitcad#964) -> dropped: ticket number
- layout is blocklayer.com's calculator's (`Kerf_V18.js`); the board is not bent -> Kerf Cuts
- kerfs cut from `body`, which keeps its id, faces keep names -> Kerf Cuts
- `face` planar, message -> Kerf Cuts (The board)
- `from_face`/`from_edge`, one of them, messages for neither and both, end face at right angles, straight edge, messages; kerfs parallel across the whole face and out through the sides; outline must start at it, message -> Kerf Cuts (The board)
- thickness `T` along the normal from the middle of the outline, message; length from the end along the face -> Kerf Cuts (The board)
- `extent` `in_longer_board` (default) with `measure_to` `start`/`middle`, `distance` required at least 0; `end_to_end` -> Kerf Cuts (The bend)
- `radius_side` outside/inside; outside = inside + T -> Kerf Cuts (The bend)
- `specify_by` table (four rows, formulas, 0.1 mm and messages) -> Kerf Cuts (The bend)
- angle at most 360°, message -> Kerf Cuts
- value checks on add and edit, message example, the list of > 0, >= 0, angle and included angle ranges, missing value message -> Kerf Cuts
- `tool` straight / tapered_flat / tapered_ball with their fields, kerf width formula, vendor example, flanks tangent, shallow cut the ball's circle -> Kerf Cuts (The tool)
- cut deeper than the bit refused, message -> Kerf Cuts
- depth `d = T − min_thickness`, message; warning above half T -> Kerf Cuts (The kerfs)
- per-kerf turn for touching, glue_gap with g > 0 (message), glue_gap without g -> Kerf Cuts (The kerfs)
- count rounded up, at least one; spacing In Longer Board and End to End; one kerf at the middle; narrower wood refused; kerf past the end refused (messages) -> Kerf Cuts (The kerfs)
- each kerf the tool's profile 1 mm above and past the sides, extruded together, faces named `<feature>:side(c…)`, eight curves a kerf; preview's tool is the kerfs -> Kerf Cuts
- the `kerf_cuts` query: `uid` or `preview`, message, the result fields, also of a failed cut, not in the result store -> Kerf Cuts (the `kerf_cuts` row and the line after it); added from code: `F2 is not a Kerf Cuts feature` (`core/model-api/src/kerf_cuts.rs:76`)
- Code and Tests lines -> Kerf Cuts

#### Router Edge and router bits (mitcad#2604) (old lines 1310-1437)

- (mitcad#2604), "step 6 of" -> dropped: ticket number and roadmap step
- router bits in the CAM tool library and cut into the model -> Router Edge: `router_edge` (intro)
- a bit is a body of revolution, half profile (r, h), bearing below the cutter does not cut, `RouterBit` -> Router bits
- profile table (eight profiles, sizes, defaults 14° and 45°, at most 200 points, h never falling) -> Router bits (with `tip_diameter` added per contra 1)
- refusals: size zero or left out, dovetail sides meet (message), bearing wider than the cutter, custom profile falling or not from zero -> Router bits (refusals bullet; more from code per contra 4)
- in the tool library: `cam_tool_put`, `cam_library_tool_put`, the shape's fields, units -> Router bits ("In the tool library")
- straight/dovetail/chamfer diameter is the tool's; the others' follows from sizes, 0 takes it, another refused (message) -> Router bits
- `flute_length` the cutting length, defaults -> Router bits
- tool keeps `{"kind": "router", "bit"}`, default name -> Router bits
- straight bit cuts as a flat end mill; shaped only in Router Edge milling; refusal message -> Router bits
- Router Edge is a `router_edge` feature; router on planar `face`, axis the outward normal, lowest point `depth` below; depth defaults; straight/dovetail need `length` or `depth` -> Router Edge: `router_edge` (intro and field table)
- three JSON examples -> Router Edge: `router_edge`
- field table -> Router Edge: `router_edge`
- along edges: bearing rolls along the side, cut is the edge less the bearing radius swept, plane square to the edge -> Router Edge along edges
- edges end to end one run -> Router Edge along edges
- outside corner: runs meet, mitred -> Router Edge along edges
- inside corner: bearing stops at the next side; the bit's own round (section turned, "in commands.md" cross reference) -> Router Edge along edges
- free end runs out past an outside corner; stops where the next side (straight or round) turns in -> Router Edge along edges
- straight and round edges followed, sides square to the face -> Router Edge along edges
- along a path: lines and arcs in a plane parallel to the face, end to end; centre plunged to depth; groove of the bit's section; through ends run out; stopped ends with the bit's round; at sharp corners the bit turns where it is -> Router Edge along a path
- body keeps its id; faces named after the section's curves, run k from 1000 k + 1, turns the next numbers, solids of revolution (only between runs' ends at a stop, mitcad#4949) -> Router Edge's face names, preview and refusals (ticket number dropped)
- refusals list -> Router Edge's face names, preview and refusals
- application: Solid tab's Modify group beside Fillet and Chamfer, the app/COMMANDS.md link -> Router Edge's face names, preview and refusals ("In the application")
- Tests: `core/cam/src/router.rs`, `router_edge.rs`, `router_edge_tests.rs`, `cli.router_edge` with its cases, `ui-router-edge` -> Router Edge: `router_edge` (Tests)

#### Router Edge milling (mitcad#2604) (old lines 1501-1609)

- `tip_diameter`: cutting diameter at the bottom, independent of the bearing; without it from the guide diameter (zero bearingless), plus twice the quirk on a bead -> Router bits ("The tip")
- tool editor and `cam_tool_put` accept it, as does a `router_edge` feature -> Router bits ("The tip")
- a matching bearingless cutter follows all modelled paths without changing corners -> Router bits ("The tip")
- the operation runs a Router Edge's cut with the same bit along its centre line, nothing chosen twice; docs/cam.md reference -> Router Edge milling
- kind `router_edge` names the feature; no inputs, Top, Bottom, stepover, stock to leave -> Router Edge milling
- two JSON examples -> Router Edge milling
- field table (`kind.feature`, `kind.occurrence`, `tool` with matching rules and default, `depths.step_down`, common fields) -> Router Edge milling
- what it cuts: last build's bit, plane, centre lines in component coordinates (`Document::router_run`, `RouterRun`), placed by the occurrence into work coordinates; face must face up Z; cut from the face down to depth -> Router Edge milling
- along edges: centre line the edges moved out by the bearing radius; arc round outside corners; stops at inside corners; run-out free end on cutting radius + 1 mm; stopped free end ends where the bit stops -> Router Edge milling
- along a path: centre line the path; through end past the bounding box plus cutting radius and 1 mm; stopped end at the path's end -> Router Edge milling
- the moves (retract, plunge, feed, arcs, up at the end), passes step down, open line back above the work, closed straight down -> Router Edge milling
- a bit narrowing upward cuts in one pass at full depth -> Router Edge milling
- straight bit as flat end mill; shaped bit seen from below for the simulation (32 radii, `heights_below`, engine `router` shape); undercut not seen -> Router Edge milling
- fingerprint follows last build and placement; editing marks out of date -> Router Edge milling
- the model's side: a free end that neither runs out (90° or more) nor stops (straight or turning out < 90°) ends with the bit's round, "where it was cut square before" -> Router Edge along edges (free ends); "now ... before" dropped: history
- refusals on add/edit (messages) and on Generate (messages); not in the result store -> Router Edge milling
- application: Router Edge Milling in the CNC tab's 2D Milling group, the link -> Router Edge milling
- Code and Tests lines -> Router Edge milling

#### Router Edge's round inside corners, profiles drawn in a sketch and library bits (mitcad#2604) (old lines 1610-1688)

- "The rest of step 6 of mitcad#2604" -> dropped: ticket number and roadmap step
- inside corners on round edges cut as between straight edges; centre where the moved-out edges cross, nearest crossing; each run stops at the foot (arc length) ; the bit's round -> Router Edge along edges (inside corners, the bit's turn)
- a free end stops so against the next side when it turns in and is straight or round -> Router Edge along edges
- refused: unreachable corner, edge too short (message), free end against another side (message) -> Router Edge's face names, preview and refusals (with the unreachable corner's message from code, `router_edge.rs:1254`)
- Router Edge milling runs the same stops -> Router Edge milling (along edges: "at an inside corner, a straight or a round one")
- `profile_sketch` fields, with custom and no points; straight lines one open line any order; axis the sketch's Y; r and h; follows the sketch; refusals (messages); line deleted; custom checks -> A router bit's profile drawn in a sketch
- JSON example -> Router Edge: `router_edge` (fourth example)
- library bit in the panel: Bit offers the machines' router bits (`cam_machines`), fills Profile and sizes, bearing and angle, custom points as `points`; the feature keeps sizes, not the tool; app/COMMANDS.md *Router Edge* -> Router Edge's face names, preview and refusals ("In the application")
- Wood Joint's sliding dovetail routed groove: bit width, sides, cutting length, along the middle from clearance before to clearance past, ends stopped round; round outside cuts nothing; ends round inside; faces named as a Router Edge's (1, 1001) -> Wood Joint's sliding dovetail
- "half the bit's frustum longer than the square end it had" -> Wood Joint's sliding dovetail (rephrased as "reaching half the bit's frustum past where a square end would be"; the comparison with the old end dropped: history)
- Code (`corner`, `crossing`, `Piece::*`, `neighbour`, `sketch_profile`, `profile_points`, `routed_groove`, wood_joint shapes, `RouterEdgeCommand.cpp`) -> Router Edge: `router_edge` (Code)
- Tests (unit tests, `router_edge_tests.rs`, `wood_joint_tests.rs`, `cli.router_edge` 5200 mm³ and lines not joining, `cli.wood_joint_shapes` volume) -> Router Edge: `router_edge` (Tests)

#### Nest Parts (mitcad#3362) (old lines 1758-1885)

- GitHub mitcad/Mitcad#1127 -> dropped: ticket number
- the need: CNC router shop, one layout for the machine and finding parts on jobs over 50 sheets -> Nest Parts (intro)
- layout kept with the design's CAM, a setup per sheet, PDF page per sheet -> Nest Parts (intro)
- parts from several designs collected first with Insert Component or Choose Linked Parts… (docs/cam.md) -> Nest Parts (intro)
- command table (`nest_parts`, `delete_nest`, `export_nest_pdf`) -> Nest Parts (rows; added from code: `Nest <n>`, fields kept on a nest given, undo names, refusals, `delete_nest` deletes the setups; contra 6)
- query table (`cam_nests`) -> Nest Parts
- a part's fields and grain defaults (BUILD panel's grain, Cut List) -> Parts and stock of a nest
- a stock's two kinds and grain -> Parts and stock of a nest
- one undo step `Nest Parts` -> Nest Parts (row) and A nest's layout
- each part seen along its face as a cut sheet's part, outer outline packed; pockets and blind holes not cuts; thickness; nominal thickness rule (0.01 mm); one job thickness -> A nest's layout
- the packing rules (largest first, first sheet, lowest then leftmost, spacing, edge, concave offcut, offcuts first, new sheet the size filled best, grain turns, free quarter turns, one grain at a time, offcuts' grain first) -> A nest's layout
- `issues` kinds and `warnings` -> A nest's layout (with the `fits_no_stock` message from code)
- sheet ids `S01`/`S001`, side by side right of the design, undersides at Z 0, machined face up; copy key `S03-7` -> A nest's layout
- each sheet's milling setup named, `nest` in `cam_setups`; nested again keeps operations, new copies template, "no longer there" deleted; bodies and stock of a nest setup; picks on sources machine every copy; Generate/Simulate/Post as any; work zero -> The setups of a nest's sheets ("no longer there" rephrased: "sheets the new layout does not have")
- a nest as kept (all fields), kept in the `cam` section, reopening same layout -> A nest as kept
- `export_nest_pdf` page contents; a part whose outline changed since nested refused -> A nest's job PDF ("since" rephrased: "differs from the one nested")
- JSON example with results -> Nest Parts
- Code and Tests -> Nest Parts (Code, Tests)

#### Nest Parts: Router Edge milling on each copy, linked parts (mitcad#3698) (old lines 1925-1959)

- "Follow-up of Nest Parts (mitcad#3362)" -> dropped: ticket number (docs/cam.md reference kept in the Nest Parts intro)
- Router Edge milling in a nest setup runs on each copy, centre lines moved, copies in sheet order, each with plunge and retract -> Router Edge milling on nested copies
- sheet with no copy refused, message -> Router Edge milling on nested copies
- nesting again moves the cut, out of date until generated (fingerprint follows copies' places) -> Router Edge milling on nested copies
- "Outside nests nothing changes." -> dropped: history (the operation outside nests is described in Router Edge milling)
- linked parts from other designs and projects nest as own: Insert Component with `parts`, `copy_into_project`, "Linked parts of a design"; each copy keeps its linked source, named by its linked component; saved and reopened, same -> Parts and stock of a nest
- picks on the copies are the application's: view draws copies of visible nest setups, a click picks the source with its occurrence; app/COMMANDS.md -> The setups of a nest's sheets
- Code (`cam_router_paths`, `cam_router_fingerprint`, `cam_nest_moves`) -> Nest Parts (Code)
- Tests (`nest_3698_tests.rs` cases) -> Nest Parts (Tests)

#### Tears on the cut sheet and in Flat Pattern views (mitcad#4188) (old lines 1960-2007)

- a Tear relief's slit (type `slit`, the section named) is one cut line in every Flat Pattern output, as `tears` and DXF; `regions` and `area` keep the notch -> Tear slits in Flat Pattern views
- cut sheet: outline closed across the mouth (`flat_dxf::outline_loops`), sides and 0.00001 mm bottom gone, a loop with another curve closed too -> Flat Pattern parts, marks and tears (Tears)
- each tear an open cut line (`PartView::own_marks`, after kerf bend slits; `tears` counts), cut once on the inner cut layer of the DXF -> Flat Pattern parts, marks and tears
- `cut_sheet` query `cut_lines` with `geometry` (slits, tears, straight Cut marks) -> The `cut_sheet` query
- `cut_sheet_cutting` refuses tears, message -> Cutting a cut sheet with a plasma torch (problems table, full message)
- drawing views: Flat Pattern view leaves out the notch's edges (which ones, `with_tears`, 0.000001 mm), draws the tear as a visible edge cut by details and breaks; `drawing` query `flat_pattern.tears` -> Tear slits in Flat Pattern views
- "Unchanged": Rectangular/Round/corner/Legacy Tear Slot reliefs drawn and cut "as before"; only a notch the clearance wide is a tear (`flat_tears::notches`) -> Flat Pattern parts, marks and tears and Tear slits in Flat Pattern views (as the rule; "as before" dropped: history)
- Code (`outline_loops`, `flat_tears::collapsed`, `flat_part_view`, `cutting.rs`, `PartView::tears`, `tear_lines`, `with_tears`, `flat_view_json`) -> Cut sheets (Code) and Tear slits in Flat Pattern views (Code)
- Tests (`flat_tears_tests.rs`, `drawing_flat_tests.rs`, `cli.sheet_tear_relief_outputs`) -> Cut sheets (Tests) and Tear slits in Flat Pattern views (Tests)

#### Cut sheets (old lines 2116-2287)

- (mitcad#853) -> dropped: ticket number
- a drawing of its own kind, code files, Drawings folder, 1:1, DXF or SVG for laser, water jet, plasma; no title block etc.; kept with drawings, `drawings` kind; copied and deleted with its component; follows the model -> Cut sheets (intro)
- a part: body seen along a planar face's normal from outside; largest face, tie rule; silhouette; through holes one loop; blind hole/pocket none; id, place, rotation; grows stays put; count; moved by hand or `nest_cut_sheet` (link); missing body stays marked; face gone "or no longer planar" says why -> Cut sheet parts ("no longer" rephrased: "not planar")
- command table (six rows) -> Cut sheets (rows; plus `flat`, `kerf`, `nest`, `gap`, `cutting`, `marks`, per-body `count`, `bends` per contra 7)
- a body in `bodies` as uid, name or with occurrence -> Cut sheet parts (with the per-body `count`)
- refusals (planar face message, face not planar, shows nothing, several bodies, count, material size, views etc. message) -> Cut sheet parts (plus the kerf range refusal from code)
- generic drawing commands on parts; `add_drawing_view` refused; `export_drawing` as `export_cut_sheet` without labels -> Cut sheet parts
- warnings (four kinds with messages) -> Cut sheet parts
- `cut_sheet` query fields, loops and pieces, `splines` -> The `cut_sheet` query (and its row in the Query table)
- the `drawing` query of a cut sheet (kind, views as parts, warnings, groups) -> The `cut_sheet` query
- B-splines (projection gives B-splines, 1e-6 mm, polyline, kept as the curve, split, turned by poles, cut by knot insertion, polyline stays polyline) -> How a cut sheet part is worked out (B-splines)
- the files: DXF (R2000, units, mitcad#1408, layers, entities, labels) and SVG (size, layers, colours, paths, Béziers, 0.0001 mm, labels); a part not worked out left out; no part refused -> Cut sheet files in DXF and SVG (mitcad#1408 dropped: ticket number; the DXF units link is in the `export_cut_sheet` row)
- how a part is worked out (occurrence, face plane, projection visible and hidden; mitcad#4235's reason; Rust silhouette; cache; overlaps on flattened loops at 2°) -> How a cut sheet part is worked out (mitcad#4235 dropped: ticket number; "a disc from an extrude of several regions was refused on macOS" dropped: history; the reason for visible and hidden kept)
- example -> Cut sheets
- classes, MCP `model_export` with `cut_sheet` and `labels` -> Cut sheets (Classes)
- Tests (`cut_sheet_tests.rs` both, `cli.cut_sheet`, `ui-drawings-test.sh`) -> Cut sheets (Tests)

#### Dogbone (old lines 2288-2341)

- JSON example -> Dogbone: `dogbone`
- relief cuts at inside corners for a router bit; (mitcad#1011) -> Dogbone (ticket number dropped)
- cylinder along the whole edge, circle passes `extra` beyond the corner, cut; body keeps id and face names -> Dogbone
- `edges`, `faces`, neither (messages) -> Dogbone
- `diameter`, `extra` defaults and value slots -> Dogbone
- `dogbone_type` diagonal / along_side and which face -> Dogbone
- `axis` -> Dogbone
- face names, preview, timeline picks (Feature inputs link), mesh refused -> Dogbone
- Code and Tests -> Dogbone

#### Cutting a cut sheet with a plasma torch (mitcad#2553) (old lines 3895-4016)

- GitHub mitcad/Mitcad#732 -> dropped: ticket number
- Flat Patterns nested on a cut sheet, plasma on grbl 1.1, docs/cam.md reason; code files -> Cutting a cut sheet with a plasma torch
- `add_cut_sheet` `gap` (5 mm) between nested parts and from edges, as `nest_cut_sheet`'s -> Cut sheets (`add_cut_sheet` row)
- `"flat": true` and each body's `count` lays parts out at once; example -> Cutting a cut sheet with a plasma torch
- torch settings kept as `cutting`, `drawing` query gives them, fields and defaults; `add_cut_sheet` and `edit_cut_sheet` take `cutting`, undo `Edit CutSheet1`; refusals with message -> Cutting a cut sheet with a plasma torch (and the rows)
- cutting paths: `cut_sheet_cutting` fields (`drawing`, `cutting`, `kerf`, nothing kept, `geometry`) -> Cut sheets (`cut_sheet_cutting` row)
- loops moved half the kerf once (`kerf_compensated`, as the exports); lines stay lines, arcs arcs with radius grown or shrunk (mitcad#2570); B-splines, polylines, tight arcs as lines; corners at arcs; two lines mitred -> Kerf compensation on cut sheets (mitcad#2570 dropped: ticket number; "mitred" completed with the bevel per contra 3)
- the order (`plan`: holes first, a part in another's hole before it, nearest loop, loop of the part being cut first) -> Cutting a cut sheet with a plasma torch
- part on the torch's right (directions) -> Cutting a cut sheet with a plasma torch
- pierce placement and lead-in rules; small hole pierced in its middle -> Cutting a cut sheet with a plasma torch
- bend lines and marks never cut -> Cutting a cut sheet with a plasma torch
- the answer fields -> Cutting a cut sheet with a plasma torch
- problems table (Tear row's (mitcad#4188) dropped: ticket number) -> Cutting a cut sheet with a plasma torch
- `drawing` query `cutting_paths` and its `cut-path` group -> Cutting a cut sheet with a plasma torch (and pointed to from The `cut_sheet` query)
- the program `post_cut_sheet`: fields, nothing kept, file IO, no undo; refused while a problem, message; grbl 1.1 G-code by `post_grbl_plasma`, G1/G2/G3 with I and J (mitcad#2570); answer the query's without paths with `path` and `lines` -> Cut sheets (`post_cut_sheet` row) and Cutting a cut sheet with a plasma torch (ticket number dropped)
- JSON example -> Cutting a cut sheet with a plasma torch
- Tests (`cut_sheet_cutting_tests.rs`, `cli.cut_sheet_cutting`, `kerf_tests`, `sheet_cut.rs`, `sheet_cut_sim.rs`, `ui-nest-flat-patterns-test.sh`) -> Cut sheets (Tests)

#### sheet-metal.md "Cut sheets: kerf compensation and nesting", first paragraph (merged)

- `add_cut_sheet` and `edit_cut_sheet` take `kerf` (mm, 0 to 10; 0 or left out none) -> Cut sheets (rows) and Kerf compensation on cut sheets
- the `drawing` query of a cut sheet gives it -> Kerf compensation on cut sheets and The `cut_sheet` query
- `export_cut_sheet` moves each loop half the kerf, outer out, holes in; piece rules, (mitcad#2570), other curves as lines, mitre with bevel past four times the offset, arcs at corners -> Kerf compensation on cut sheets (ticket number dropped)
- so the beam leaves each part at its size -> Kerf compensation on cut sheets
- the `nest_cut_sheet` example and paragraph -> stays in sheet-metal.md (sheet-metal's name)

#### sheet-metal.md "Marks, profile layers and Flat Pack editing (mitcad#1939)", the `marks` sentences (merged)

- `marks` on `add_cut_sheet_parts` (with the parts) and `edit_cut_sheet_part` (in place), the JSON shape, kinds `engrave` and `score` -> Flat Pattern parts, marks and tears (Marks) and the rows
- each sketch's curves and text outlines, construction left out, laid along the seen face (Flat Pattern: fixed panel's plane, mirrored for a back view), placed with the part -> Flat Pattern parts, marks and tears
- `export_cut_sheet` writes them on the profile's engrave and score layers and as SVG layers -> Flat Pattern parts, marks and tears (the layer names per profile stay in sheet-metal.md, linked)
- a Flat Pattern part's bend lines take the profile's bend layers; a kerf bend's slits on `CUT_INNER` -> Flat Pattern parts, marks and tears (the layer names per profile stay in sheet-metal.md)

#### drawing-annotations.md "Bill of Materials kinds and the Sheet Metal list (mitcad#1980)", "Flat Pattern parts on cut sheets" (merged)

- `add_cut_sheet` and `add_cut_sheet_parts` take `"flat": true`; the part is the Flat Pattern; `flat` in the file and queries -> Flat Pattern parts, marks and tears
- developed blank from the body's settings and side; outline on `CUT_OUTER`/`CUT_INNER`; bend centre lines on `BEND_UP`/`BEND_DOWN`; SVG open paths -> Flat Pattern parts, marks and tears
- a body's own `count` -> Cut sheet parts
- a flat part takes no `face` (refused) -> Flat Pattern parts, marks and tears
- undevelopable body refused; flat part whose body is gone or "can no longer be developed" stays with a warning -> Flat Pattern parts, marks and tears ("no longer" rephrased)
- `cut_sheet` parts' `flat`, `bends`, with geometry `bend_lines` and `cut_lines` (commands.md "Tears ..." citation) -> The `cut_sheet` query
- `export_cut_sheet` answers `bends` -> Cut sheets (row) and Flat Pattern parts, marks and tears
- the example and the Tests line -> stay in drawing-annotations.md (linked from Flat Pattern parts, marks and tears)

## Part D: completeness check

Every fact of each old section, and where it is in the new text (the
headings of the new text; "Circuit boards" is the `##` section's own text).

#### The two copper sides of a board built side by side; a failed taper's parts traced (mitcad#5043) (old lines 76-122)

- Follows the first round's section, bundle checks 943 to 950 measured -> dropped: history (test times of past checks)
- Board insert test 307-377 s, each side's step 160-200 s, union 147-185 s, sweeps etc. 5-15 s -> dropped: history (measurements)
- The two sides are independent and built beside each other -> Board layers ("The two copper sides side by side")
- Bottom on its own thread with `Kernel::fork`; a kernel without one builds them one after the other -> Board layers
- Top on the insert's thread; bodies added in turn, top first, with their lines -> Board layers
- `side_by_side`, `thin_layer` in board_design.rs -> Board layers (and its Code line)
- Bodies, names, messages, layers left out the same as built one after the other -> Board layers
- `MITCAD_LOG_TIMING`: `Timing board copper_top` times both sides, `copper_bottom` only the adding of its body -> Board layers ("Timing")
- Each side's `.sweeps`, `.cuts`, `.union`, `.inside_check`, `.brep` lines its own -> Board layers ("Timing")
- Failed taper tests 345-585 s, 98-160 s in explanation, 126-137 s resolved taper, one core, event check 2-3 s, first round did not shorten it -> dropped: history (measurements)
- `MITCAD_TAPER_TRACE` (`taper_trace`, `geometry/src/taper_events.hpp`) traces the explanation's and resolved taper's parts, with the list of line labels -> Board layers (after "Timing"), noted as belonging with solid-features (kept here so no other topic file is changed)
- "Nothing else changed" -> dropped: history
- Glued join's overlap check times (120-123 s, 5.5-12.1 s per join, 24-47 s before, 276-326 s, 395-547 s) -> dropped: history (measurements)
- The tests' expectations are unchanged -> dropped: history

#### Copper and silkscreen of a board, kept whole (mitcad#3006) (old lines 168-229)

- `insert_board`/`set_board_options` with `copper` or `silkscreen` build each side's thin body so nothing is lost -> Board layers ("Nothing of a layer is lost")
- Corners of bands at a bend some 1e-7 mm apart (track direction vs arc centre fitted through three points), farther than the kernel's one point -> Board layers
- The kernel's fuse then dropped whole tracks without an error; a reported board missed 15% of its top copper and 26 pads -> dropped: history (the bug; the rule stays: corners snapped)
- Corners of different outlines closer than 1e-4 mm (`mitcad_pcb::CORNER_SNAP`) made one point; a corner moves only where both curves can end there (along the shared round end) -> Board layers
- Corners farther apart, every clearance, stay as the file has them -> Board layers
- Each outline (pad, via, track, drawn shape, zone fill) swept on its own; `Kernel::unite` (groups united beside each other, mended) -> Board layers
- A point inside each outline (`LayerPart::probe`) must lie inside the body; misses/unswept outlines said in `messages`, with the example line -> Board layers
- A layer none of whose outlines can be swept, or that cannot be united, is left out (`layers_left_out`); the rest comes in -> Board layers ("A layer that cannot be built is left out")
- Each layer's body named after it (`Copper top`, ...), not `Body<n>` -> Board layers
- Holes drilled through the board only; thin bodies after the drills with the holes taken out (`mitcad_pcb::layer_parts`) -> Board layers ("The holes in the outlines")
- Hole inside an outline: hole of its profile; crossing: cut out of that outline's sweep; outline inside a hole: left out -> Board layers
- Drills no longer cut the thin bodies; split pieces were new bodies without the look -> history wording dropped; the rule "the drills do not cut them ... stays one body with its look" -> Board layers
- Code: `core/pcb/src/layer.rs`, board_design.rs (`Builder::thin_body`) -> Board layers Code line
- Tests: `an_arc_track_s_corners_meet...` on `arc_joint.kicad_pcb` (synthetic three tracks, 60°), `corners_of_tracks_apart_or_at_an_angle_stay`, `holes_are_taken_out_...`, `an_outline_inside_a_hole_is_left_out`, `copper_and_silkscreen_are_one_body_each_with_their_looks`, `core.board_layers.arc_joint` (1.4990 mm²), `core.board_layers.drilled`, `core/tests/test_board_layers.cpp` -> Board layers Tests
- "(mitcad#3143)" for the synthetic board -> dropped: ticket number
- "the fuse before dropped a whole track of such a joint" -> dropped: history

#### Circuit boards: zone fills with holes, and a layer that cannot be built (mitcad#3009) (old lines 574-624)

- A zone fill with holes (clearances in a ground pour) read as copper with those holes -> Board zone fills with holes
- The file writes each fill as one outline, holes joined by cuts of no width, an edge run once each way -> Board zone fills with holes
- Read as one loop it touched itself and could not be built -> dropped: history (the bug)
- Each pair of such edges left out; remaining edges joined end to end are outer loop and holes (`unbridged_areas`, nested as the board's outline) -> Board zone fills with holes
- A cut back through a corner matched piece by piece; lines first cut at corners lying on them -> Board zone fills with holes
- A fill without holes is one area as written -> Board zone fills with holes
- Each copper and silkscreen layer asked for built on its own -> Board layers ("A layer that cannot be built is left out")
- A layer that cannot be built left out; board, holes, components, other layers come in; message lines for the four layers -> Board layers
- `layers_left_out` in `insert_board`'s answer with its four keys, empty when all built -> Circuit boards (insert_board row; keys with mask_top/mask_bottom too, contra-D.md 1)
- "Before, such a layer refused the whole board" -> dropped: history
- The application logs, warns, status bar (`app/COMMANDS.md`, "Circuit boards") -> Board layers
- Code: geom.rs, board.rs (`zone`), board_design.rs (`BoardLayer`, `board_design`), board_link.rs (`BoardInserted`), boards.rs, BoardInsert.cpp -> Board zone fills with holes Code line and Circuit boards Code line
- Tests: the four `core.pcb` tests -> Board zone fills with holes; `a_layer_that_cannot_be_built_is_left_out_and_the_rest_kept` (mock kernel `extrude_fail_starts`) -> Board layers; `a_fill_with_holes_joined_by_cuts_is_a_region_with_its_holes` -> Board zone fills with holes; `a_copper_layer_that_cannot_be_built_leaves_the_board_without_it` -> Board layers
- The reported board (never committed, skipped without it), `core.board_layers.reported`, `board-layers-reported-test.cmake`: 89 components, 88 holes, no layer left out, ground pours with clearances -> Board layers Tests
- "(GitHub #1016)" -> dropped: ticket number; "93 until mitcad#3192, whose four logos make none" -> dropped: history (the rule that artwork-only footprints make no component is in Board footprints and their 3D models)

#### Board texts and curves, Board Options (mitcad#2847) (old lines 725-789)

- A linked board draws what its thin bodies "left out" -> history wording dropped; the facts -> Board texts and curves
- Texts of outer copper and silkscreen, board's and footprints' (reference or property shown), not hidden, in the four bodies with their layer's option -> Board texts and curves
- Laid out from the kernel's fonts (`font_glyphs`), letters stretched by width/height, bold and italic, the named font else default font (the board program's own font MitCad lacks) -> Board texts and curves
- Size, line pitch, place by justification as the board program draws (link to 3141) -> Board texts and curves ("The texts' layout")
- Mirrored when it is, turned by its angle; footprint text reads upright unless unlocked (angle above 90° or down to -90° turned by a half turn) -> Board texts and curves
- Variables put in: `${REFERENCE}`, `${VALUE}`, `${FOOTPRINT_NAME}`, `${FOOTPRINT_LIBRARY}`, properties, title block (`${TITLE}`, `${REVISION}`), board properties -> Board texts and curves ("Variables")
- Curves: Bézier strokes and arcs wider than twice their radius as round-ended bands, pieces within 0.005 mm -> Board texts and curves; "(they were left out)" -> dropped: history
- Messages: default font line, letters cannot be made line, variable line -> Board texts and curves ("What is not drawn"); "since mitcad#3141" -> dropped: ticket number
- `components` query's `board` with options; absent for other components -> Circuit boards (paragraph after the example; with stand_ins/bom_excluded per 3193)
- Board Options… reads them and changes them by `set_board_options` (`app/COMMANDS.md`) -> Circuit boards ("In the application")
- `set_board_options` follows the board's file from the design's folder like `update_link`; refused in a design not saved yet, with its message; the application asks to save first -> Circuit boards (set_board_options row; message per code, contra-D.md 3) and "In the application"
- Placement conventions on `conventions.kicad_pcb` (`core/pcb/README.md`, "The conventions board"): pad/text angle on the board incl. footprint's; bottom footprint written turned over, component turned 180° about x; 3D model turns by negatives, x then y then z, after offset; version 5 arc clockwise -> Board file placement conventions
- Tests: `core.pcb` texts of sample and conventions boards, layout, Bézier and wide arc strokes, each convention -> Board texts and curves / Board file placement conventions Tests
- `core.model` board_design.rs: texts' letters with the mock font, the lines about what is not drawn, the bottom component on its pads, the model's turns -> Board texts and curves Tests and Board footprints and their 3D models Tests
- `core.model.links` board_link_tests.rs: `components` query's `board`, silkscreen with its texts -> Board links... Tests, Board texts and curves Tests
- `tools/ui-board-import-test.sh`, `app.ui-windows-board-import`, `app.ui-macos-board-import` (Board Options… on the Browser row) -> Board links, reading again and Board Options Tests

#### Board knockout texts, text boxes, project variables (mitcad#3141) (old lines 790-860)

- With `copper` or `silkscreen` draws on the outer copper and silkscreen bodies (`core/pcb/README.md`, "What is read", "Texts"); "what was only counted in messages before" -> facts in Board texts and curves; history dropped
- Knockout texts: filled box in the text's frame, turned with it, wider than ink by half the pen or a ninth of the height whichever more, letters cut out (box swept, letters cut from the sweep; counters stay) -> Board texts and curves
- Text boxes `gr_text_box`, `fp_text_box`: border bands with round ends; text anchored by justification margins in (less half the border; no margins: half the border and three quarters of the height); lines broken at spaces to fit width less margins and pen; long word whole; turned box turns text -> Board texts and curves
- Project variables from `<board>.kicad_pro` `text_variables`; order footprint fields, board properties, title block, project (title block's `${REVISION}` before project's) -> Board texts and curves ("Variables")
- Unresolved variable stays as written with its line; unreadable project file gives none with its line -> Board texts and curves ("Variables", "What is not drawn")
- Linked board's digest covers the project file; a changed variable is a changed board (`links`, `update_link`) -> Board links, reading again and Board Options
- Layout measured in the board program's drawing of one, two, three lines by justification, spacing, pen, font -> Board texts and curves ("The texts' layout")
- Capitals as high as height plus pen (1.15 mm for 1 mm with 0.15 mm pen), from half the pen below baseline; "they were 1 mm" -> fact kept; history dropped
- No pen: an eighth of width (a fifth bold) -> Board texts and curves
- Line pitch 1.68 × 0.9583 = 1.6099 heights in that font ("they were 1.62" dropped: history); 1.68 in a named font, em 1.4 heights -> Board texts and curves
- Block of n lines 1.17 heights + (n-1) pitches, top a height above first baseline; justification puts top/middle/bottom at the anchor; bottom-justified last baseline 0.17 heights above ("the last baseline was at the anchor" dropped: history) -> Board texts and curves
- Test board `conventions.kicad_pcb` saved by version 9.0 with `conventions.kicad_pro`, holding a knockout text, text box, project variable text ("now the file as ..." history wording dropped) -> Board texts and curves Tests
- Tests: `the_layout_is_the_board_program_s_drawing`, `a_text_is_laid_out_by_its_justification_size_mirror_and_turn`, `the_project_file_s_variables_are_put_in_after_the_board_s` (`REV C P7`), `a_knockout_text_is_a_box_with_its_letters_cut_out`, `a_text_box_wraps_its_text_inside_its_margins_with_its_border`, the placement conventions on the saved board; `core.model` `texts_not_drawn_as_the_file_has_them_are_said`, `a_knockout_text_is_cut_out_of_its_box_on_the_silkscreen`, `the_silkscreen_texts_are_drawn_where_the_file_places_them` ("with the new size and place" dropped: history) -> Board texts and curves Tests, Board file placement conventions Tests

#### Circuit boards: 3D model folders for variables (mitcad#3110) (old lines 861-932)

- A model path names its folder by a variable (`${KICAD9_3DMODEL_DIR}`, `${KIPRJMOD}`, user's own like a third-party library's) -> Board footprints and their 3D models ("A model path's variables")
- Values from the environment, the board editor's common settings (`kicad_common.json`), MitCad's folders set in Preferences › Assembly (`app/COMMANDS.md`, "Circuit boards: 3D model folders for variables") -> Board footprints and their 3D models
- The order 1-5 (KIPRJMOD; env alone when set and not blank, "as before" dropped; MitCad's folder; editor settings of the newest version giving the name, settings folders `KICAD_CONFIG_HOME`, Linux, Flatpak, macOS, Windows, see README; library variable installed folders ("as before" dropped) / third-party add-on manager folders, version first then newest) -> Board footprints and their 3D models
- Each value of 3-5 tried in turn; example with `KICAD9_3DMODEL_DIR` -> Board footprints and their 3D models
- A value naming other variables takes theirs -> Board footprints and their 3D models
- Relative path, STEP beside VRML, `model_folders` "as before" -> the rules themselves in Board footprints and their 3D models ("Reading a 3D model"); "as before" dropped
- Missing, unreadable, damaged settings passed over; a name with no value is not set, with the `R1: ... variable that is not set ...` line -> Board footprints and their 3D models
- Same values on Insert Board, `set_board_options`, Update Link, `update_links`, and the digest (`links`); a model found elsewhere after a setting changed shows the board changed -> Board footprints and their 3D models
- MitCad's folders are the process's: bridge `set_board_model_folders` (`core/ffi`, JSON object; `mitcad_model::set_board_model_folders`), set by the application at start and on preference change -> Board footprints and their 3D models ("MitCad's folders for variables")
- MCP `model_insert_board` uses the application's folders (still only inside the connection's folders); `mitcad-cli` sets none, takes env and editor settings -> Board footprints and their 3D models
- Code and Tests lists -> Board footprints and their 3D models Code/Tests (verbatim)

#### Board markings: solder mask artwork, artwork-only footprints, embedded fonts (mitcad#3192) (old lines 1058-1129)

- Brings in the markings an enclosure is checked against -> Circuit boards (intro)
- Solder mask artwork with `silkscreen`: `F.Mask`, `B.Mask` items (lines, arcs, circles, rectangles, polygons, curves, board's and footprints', zone fills, texts and text boxes incl. knockout), openings in the mask, a thin body on that face -> Board solder mask artwork
- `Mask openings top` 0.035-0.04 mm above top (on copper, under silkscreen's top face), bottom the same below -> Board layers (table)
- `gold_polished` look; board green paint, silkscreen white paint, copper copper -> Board layers (table and "The board")
- Holes go through them as through the silkscreen; a side without artwork has no body; pads' own openings not drawn -> Board solder mask artwork
- Their texts laid out as the silkscreen's -> Board solder mask artwork
- Artwork that cannot be built left out like a copper layer: keys `mask_top`/`mask_bottom`, its line, the missing outlines line -> Board solder mask artwork; Board layers (message list); insert_board row (keys)
- Artwork-only footprints (draw on layers read, shown texts count, no pads, no model, no courtyard) make no component even in the BOM, no line; artwork comes with its layer -> Board footprints and their 3D models ("Which footprints come in")
- A part with pads or a courtyard whose model cannot be read keeps its box and line "as before" -> Board footprints and their 3D models ("A footprint whose model cannot be read"); "as before" dropped
- `components` and `boxes` count only components made -> Board footprints and their 3D models
- Hidden texts stay out of every layer; a shown one comes with its option; bottom text mirrored reads from below -> Board texts and curves
- Embedded fonts (`embedded_files`, board's or footprint's, Zstandard + Base64; model's font reader TrueType/OpenType/WOFF `core/sketch/src/fonts.rs`; before installed fonts; family, weight, slant; upright slanted for italic) -> Board texts and curves ("Embedded fonts")
- Another named font: installed, else default font, with its line -> Board texts and curves
- Embedded font that does not decode or is no font: left out, its line; its texts then count among those in a missing font -> Board texts and curves ("What is not drawn")
- Embedded file checksum not checked -> Board texts and curves
- Update Link, `update_links`, opening and `set_board_options` read with the same rules -> Board links, reading again and Board Options
- Tests: `markings_tests.rs` (mask artwork without pads' openings; texts shown/hidden; artwork-only footprints; embedded font decoded, damaged copy, a footprint's) -> split over Board solder mask artwork, Board texts and curves, Board footprints and their 3D models Tests; board_design.rs three tests -> Board solder mask artwork / Board texts and curves Tests; board_link_tests.rs test -> Board solder mask artwork Tests; `markings.kicad_pcb`, `fonts.kicad_pcb` -> Board solder mask artwork / Board texts and curves Tests

#### Circuit boards: stand-ins and parts left out of the BOM (mitcad#3193) (old lines 1130-1194)

- Two options so the board shows its parts' clearance; taken by `insert_board`/`set_board_options`, given by `board_options` and `components`'s `board`, kept by `BoardLink` -> Board stand-ins and parts left out of the BOM
- The options table (`stand_ins`, `bom_excluded`) verbatim -> Board stand-ins and parts left out of the BOM
- The stand-in's outline (candidates, loops, pin marks, filled shapes, pads' extent incl. slot example; extruded and checked, next on failure; sketch names; 1 mm; nonrectangular keeps shape; message lines) -> Board stand-ins and parts left out of the BOM (verbatim)
- "A board stored before these options reads with stand-ins and without those parts: defaults not written, digest the one it had" -> rewritten as the current rule "written and in the digest only when they differ from their defaults" (contra-D.md 6) -> Board stand-ins ... ("In the link") and Board links...
- Digest covers the options; models covered are those read with the options; included part's model change vs excluded -> Board stand-ins ... ("In the link")
- Each footprint keeps its component whatever the options: uids in file order ("as before" dropped), uids of a missing one kept taken, BOM-excluded after all parts; names, joints, placements kept -> Board stand-ins ... ("In the link")
- Code and Tests lists -> Board stand-ins ... Code/Tests (verbatim; "a board stored before the options" in the test list reworded "a board stored without the options")

#### A board's outline sketch on its plane (mitcad#3162) (old lines 1438-1458)

- `.f3d` electronics board item as its extrusion with the outline sketch before it ("(mitcad#3002)" dropped: ticket number) -> Electronics boards in .f3d designs
- Unlike a null-feature-reference sketch ("(mitcad#2493)" dropped), it has a sketch feature no timeline item lists; plane input names its plane (board component's XY origin plane "in a reported plate") -> Electronics boards in .f3d designs
- The decoder gave no plane (`referencePlane` empty) and the import put it on a hidden fixed plane ("on a fixed plane (its face was not found)") -> dropped: history (the bug)
- The decoder keeps that feature (`build.rs`, `Builder::loose_feature`), reads plane input, profile source, face input, light bulb; the sketch lies on the origin plane -> Electronics boards in .f3d designs
- Tests: `a_board_outline_sketch_lies_on_its_features_plane`; `f3d.corpus_designs` `5663f213` -> Electronics boards in .f3d designs Tests

#### A board's packages as their own features (mitcad#3516) (old lines 1459-1500)

- Packages have features in their components no timeline item lists: outline sketch extrusion (sketch's feature off the timeline) and, with a model, a base feature with history-less bodies -> Electronics boards in .f3d designs
- The table of item parts lists them with the board item, as for other components ("(mitcad#169)" dropped) -> Electronics boards in .f3d designs
- The board item came in under its extrusion's id so the entry was not found, bodies from the stored design ("the replay differs ...") -> dropped: history (the bug)
- Decoder (`build/parts.rs`, `part_entries`) looks parts up by the board item; package extrusion and base feature as part items in the package component by their item tail; outline sketch before it on its feature's plane (`build.rs`, `loose_sketches`; "mitcad#3162" dropped) -> Electronics boards in .f3d designs
- Base feature part comes as the file's own base feature -> Electronics boards in .f3d designs
- Base feature skipped when its result number names an earlier item's operation, or when its state the history does not change -> Electronics boards in .f3d designs
- Import lab counts (front plate 2 items/1 fallback -> 4 parametric/1 skipped; driver board 51 packages, 181 parametric, 15 skipped, 331 of 332 bodies, the board's body still differs) -> dropped: history (one-off measurements of a lab run; the current results are pinned by `f3d.corpus_designs`)
- Tests: `a_board_package_comes_as_its_extrusion_in_its_component`; `f3d.corpus_designs` `0b7982f1` -> Electronics boards in .f3d designs Tests

#### Circuit boards from .kicad_pcb files (mitcad#2648) (old lines 4595-4718)

- A `.kicad_pcb` comes in as a linked component; board with holes; each BOM footprint a component on it from its 3D model; `mitcad-pcb`, board_design.rs, board_link.rs; linked as a whole design linked with its components -> Circuit boards
- Command table rows `insert_board`, `set_board_options` -> Circuit boards (rows, with `layers_left_out` and refusals added: contra-D.md 1, 2, 4)
- Query row `board_options` -> Circuit boards
- JSON example -> Circuit boards (verbatim)
- The board body: Edge.Cuts loops, cutouts, thickness else 1.6 mm, z 0 up, y up, place origin -> Board layers ("The board")
- Holes chosen cut through; copper 0.035 mm (pads, tracks, vias, drawn copper, texts, zone fills); silkscreen 0.01 mm (lines, shapes, texts) -> Board layers (table; contra-D.md 5)
- Looks: green paint, copper, white paint -> Board layers
- Holes go through copper and silkscreen, taken out of outlines -> Board layers
- Footprints of the BOM (not board-only, not left out: mounting holes, logos), named by reference -> Board footprints and their 3D models
- Placement top/bottom (180° about x), rotation about z; bodies from 3D models (hidden not read) by offsets, rotations, scales -> Board footprints and their 3D models ("Placed")
- Model path variables: KIPRJMOD, environment (blank = not set), 3D library variable's installed folders in the stated order (Windows version's install, Linux, Flatpak, macOS, programs folder's installs newest first, also newer than MitCad knows), as the board program reads an older variable; before them MitCad's folders and editor settings -> Board footprints and their 3D models (list item 5 and the order; "(mitcad#3007)" dropped)
- Relative path to the board's folder; STEP/IGES read; VRML -> STEP beside it -> Board footprints and their 3D models ("Reading a 3D model")
- Model colors as a STEP import (appearance, `Imported color <r> <g> <b>`, same faces however placed, follow the file on re-read) -> Board footprints and their 3D models
- Footprint whose model cannot be read (the reasons list) has a box of its courtyard 1 mm high (else fab/silkscreen/pads; none with `stand_ins` false) with the `R1: ...` line -> Board footprints and their 3D models ("A footprint whose model cannot be read") and Board stand-ins ...
- Properties for the parts list (`Board` set, `Identity` set, link to Properties) -> Board properties for the parts list
- Linked: read only; link keeps options; digest (file text, options, project file "(mitcad#3141)" dropped, models' size and time); `links` `changed`; `update_link`/`update_links` re-read: in place, uids, joints, placement and options stay, user-changed property values stay (file's as source value), a property the file "no longer gives" goes (reworded "does not give any more") -> Board links, reading again and Board Options
- Followed by linked designs' rules (project; folder and subfolders; else keeps last read with a message) -> Board links, reading again and Board Options
- `set_board_options` re-reads in one undo step `Board Options of <name>` -> set_board_options row and Board links...
- Edit in Place and chosen parts refused in words -> Board links, reading again and Board Options
- Refused: no `.kicad_pcb` extension; not a board or damaged (`the board file cannot be read: a list is not closed`); no closed outline loop; open outline curves left out with a count line -> Circuit boards ("Refused, in words")
- One undo step `Insert controller.kicad_pcb`; undo takes it out -> insert_board row
- Application: Insert › Insert Board…, File › Import, File › Open, a drop ask Insert Board (`app/COMMANDS.md`, "Circuit boards"); MCP `model_insert_board` allowed folder, models only there (`docs/mcp.md`) -> Circuit boards ("In the application")

#### Other topics' fragments read

- linked-designs.md "Linked boards read again: the layers left out (mitcad#3161)": its `set_board_options` row (`layers_left_out` keys of the one board, as `insert_board` answers them, empty when none) -> Circuit boards (set_board_options row); replaced there by a link
- linked-designs.md "Replace Component with a STEP, IGES or board file (mitcad#4113)": `board_options` mentioned in passing for `replace_component` -> stays there
- core.md "The slow tests' steps ... (mitcad#4915)": the `Timing board <step>` bullet (steps: file read, outline and holes, each copper/silkscreen/mask layer, components with models, in Insert Board design built and placed) -> Board layers ("Timing", step keys from `BoardSteps` in the code); the test-printing part (`core.board_layers.reported` prints them and features of a second or more, `steps.log`) -> Board layers Tests; the section stays in core.md
- solid-features.md "A failed taper's explanation ... (mitcad#5043)", bullet "The board insert": the per-layer part lines -> Board layers ("Timing"); its measurements stay there as that section's

