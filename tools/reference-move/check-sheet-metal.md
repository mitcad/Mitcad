<!-- SPDX-License-Identifier: MIT -->
# Completeness check: the sheet-metal topic

mitcad#5302 (phase B of mitcad#5290) rewrote
`core/model-api/src/reference/sheet-metal.md` into one entry per command,
query and feature type, with current behaviour only. This file is the check
the reviewer reads against the old text (the topic file as mitcad#5291 moved
it, `git show <fix-5291 tip>:core/model-api/src/reference/sheet-metal.md`;
the line numbers below are of that text).

The old sections were split by name into eight groups, each written by its
own pass and each responsible for every fact of the old sections it owned:

| Group | Names |
|---|---|
| A | `sheet_rules` (feature and query), `sheet_face`, `sheet_state`, `sheet_bodies`, `sheet_reference`, `sheet_seam`, `sheet_corner_edges`; the section *Sheet-metal bodies* |
| B1 | `sheet_flange`, `sheet_flange_profile`, `sheet_flange_corners` |
| B2 | `sheet_bend`, `sheet_fold`, `sheet_extend`, `sheet_corner_relief`, `sheet_corner_chamfer`, `sheet_corner_seam`, `sheet_rip` |
| C | `sheet_cut`, `sheet_punch`, `sheet_bead`, `sheet_perforate`; the section *Sheet Walls of cuts by other features* |
| D | `sheet_contour`, `sheet_contour_flange`, `sheet_contour_roll`, `contour_roll_join`, `sheet_lofted_flange` |
| E | `sheet_unfold`, `sheet_refold`, `flat_pattern`, `set_flat_pattern`, `remove_flat_pattern`, `flat_point`, `set_bend_order`, `bend_table`, `sheet_bend_table`; the section *Flat Pattern* |
| F | `sheet_process`, `finger_joint`, `t_nut_slot`, `flat_pack`, `add_flat_pack`, `add_standard_box`, `edit_standard_box`, `add_glue_flap`, `nest_cut_sheet`; the section *Sheet process profiles* |
| G | `sheet_convert` |

A fact of a section that belonged to another group's name was handed off
(`handed off: <name>` below) and merged by that name's group; each group's
"Handoffs merged" part says where. Lines 1-4 of the old text (the title and
the intro line) are kept as they were.

Each old section lists its blocks (paragraph, list, code block, table) with
where they went (`→ <new entry> > <subsection>`) and what was dropped and
why: history wording, ticket numbers, report numbers, or notes of fixed bugs
that state no rule that still holds.

After the assembly, three repeated passages were cut to a link: the corner
round between a straight side and an arc (kept in `sheet_corner_chamfer`,
linked from *Ordinary features on a sheet body*), the `forms` fields of the
Flat Pattern (kept in `flat_pattern`, linked from `sheet_punch`), and the
refusals of more than two edges at a corner (kept in `sheet_flange`'s
several edges, referred to from `sheet_contour_flange`).

Fragments in other topic files: two describe one of this topic's names only
and were replaced by a link to the entry (holes-machine-elements.md, *Fused
nuts' mounting holes and the example panel*, to `sheet_convert`;
solid-features.md, *Patterns and mirrors of parallel-sketch Sheet Cuts
across bends*, to `sheet_cut`). The others describe their own topic's names
and only mention ours; they stay (the xref tables below).

Mentions of the old section names in prose outside the reference files
(code comments, `docs/`, `app/COMMANDS*.md`) are not rewritten here; the
heading map at the end gives each old heading's new place for that.


# Group A: completeness

## Group A: sheet_rules, sheet_face, sheet_state, sheet_bodies, sheet_reference, sheet_seam, sheet_corner_edges, and "Sheet-metal bodies"

### Face options: thickness side and Bend Edges (mitcad#3128) (lines 1075-1140)
- "A `sheet_face` … takes two more optional fields" → sheet_face (field table); dropped: "two more" (history)
- list item `thickness_side` (default/flipped/symmetric, offsets, flipped keeps front surface on the sketch plane with `front_to_back_sign` negative, symmetric front surface t/2 below, joined face refuses other sides with its message) → sheet_face > Face: thickness side; refusal → sheet_face > Face: joined in a panel's plane
- list item `bend_edges` (with body; refusal without body; face in a panel's plane joined there whatever it says) → sheet_face > Face: Bend Edges and Face: joined in a panel's plane; dropped: "as before" (history)
- JSON example with `bend_edges` → sheet_face > Face: Bend Edges
- "Bend Edges (`join.rs`, `bend_face`): one straight edge … free straight edge of a planar panel … regions become panels … angle, radius, allowance … cut back to tangent line (curve 13 / 53) … slot 0, strip 40-43 … worked example r+t / r … refusals … Unfold, Refold, Flat Pattern treat it as any other … partial-width pointer" → sheet_face > Face: Bend Edges (Parts, The bend, Numbering, example, refusals); code → sheet_face Code; dropped: the pointer to the partial-width section with its ticket number (merged into the same entry)
- "The desktop Face panel … sends body, bend_edges, thickness_side" → sheet_face > Face: in the application
- Tests paragraph (two model tests, `cli.sheet_face_options` with its content, `ui-sheet-face-join-test.sh`) → sheet_face Tests; dropped: "a new symmetric face" → "a symmetric face" (wording)

### Face Bend Edges: partial-width bends and several bends in one feature (mitcad#3381) (lines 1744-1802)
- "`sheet_face` with body and bend_edges (mitcad#3128 …) no longer needs … No field changes." → sheet_face > Face: Bend Edges; dropped: "no longer needs", "No field changes", ticket numbers (history)
- item Parts (one part per regions joined along whole sides, one edge each, slot k, curves from 100 k with each number, parts bent one after another, refusals: no edge with message, several edges, edge taken by an earlier relief) → Face: Bend Edges (Parts, Numbering, refusals); dropped: "as before", "a face of one part keeps the numbers of mitcad#3128" (restated as `53` for one part)
- item shorter face edge (bend only where the face's edge is, bend relief beside the end) → Face: Bend Edges
- item longer face edge (bend over the whole edge, ends follow the panel's sides, face cut back by the relief depth) → Face: Bend Edges; dropped: ticket numbers mitcad#1576, mitcad#242
- item stops short within rounding / refusal with message → Face: Bend Edges
- worked example (t=2, r=3, relief 2x3, tab 15 on 40 mm, face 50) → Face: Bend Edges
- Code paragraph (`bend_face`, `face_parts`, `sheet_edges_along`, `bend_part`, `cut_back`, `relief_tool`, `outline_overreach`, `add_face_bend`) and tests (`cli.sheet_face_bend_edges_partial` with content, model test) → sheet_face Code / Tests

### Face Bend Edges: a partial-width bend that starts at the sheet's edge (mitcad#3570) (lines 1956-1976)
- "No field or behaviour changes; a test for a case mitcad#3381 left untested." → dropped (history, ticket numbers)
- the rule (face one bend radius out, r <= t, bent from the edge itself, no setback cut, reliefs' depth from the edge, `bend_part` finds the piece) → Face: Bend Edges (last list item)
- Test `cli.sheet_face_bend_edges_at_edge` with content → sheet_face Tests

### Sheet rules and base Face (lines 2920-3158)
- "`sheet_rules` owns fabrication parameters … shared across components … numeric or named parameter inputs; `allowance.k` dimensionless … Editing a shared rule changes all consumers" → sheet_rules intro; "A `sheet_face` refers to an earlier rules feature and closed regions of one sketch in its owning component" → sheet_face intro
- JSON sheet_rules example → sheet_rules
- JSON sheet_face example → sheet_face
- "Lengths must be finite … 1e-7 mm; K in [0,1]" → sheet_rules Values
- "`bend_relief` takes rectangular, round or slit (Tear, mitcad#4052 …) … used where a flange, bend or fold ends inside the sheet" → sheet_rules table; dropped: ticket number
- "`corner_relief` also takes `tear` (and not `slit`). It supplies the Corner Relief feature … a Flange cuts it by itself … (link)" → sheet_rules table, link to #sheet_corner_relief
- "The walls of a flange on several edges still meet by their miters and corner gaps" → sheet_rules (flange_corner_relief paragraph)
- "Corner relief uses width … `depth` retained for saved definitions" → sheet_rules table (with the code's rule that depth must still be a length, see contradictions)
- "optional `flange_corner_relief` … Rules saved without it, in designs made before mitcad#2342, keep their flange corners … add_feature and edit_feature set it to true unless false" → sheet_rules flange_corner_relief paragraph; dropped: "in designs made before mitcad#2342" (history), "so rules keep their old corners until they are edited" restated as a rule
- "Base Face does not create a bend or relief." → sheet_face intro
- "With `front` … with `back` …" → sheet_rules table `reference_side`, sheet_face > Face: thickness side
- "Face creates new bodies; it does not join existing solids." → sheet_face intro ("makes bodies of its own"; qualified "without `body`", as the joined Face below joins)
- "Face retains exact line, arc, ellipse and spline … (mitcad#242). Initial panel slots … tombstones … rename keeps panel (mitcad#2285) … body index smallest slot … `sheet_front(0)` … aliases" → sheet_face intro and Face: panel slots; face names also → Sheet-metal bodies; dropped: ticket numbers
- "A changed profile is followed as Extrude … (mitcad#1444 …) … warns … fails `Sketch1 has no profile` … ids continue … split pieces … two references same region … joined Face adds every piece" → sheet_face > Face: a changed profile; dropped: ticket number
- "A Face with `"body"` is joined … (mitcad#242) … one union … several coplanar panels refused … no panel identity, lineage … bend_edges / thickness_side pointer" → sheet_face > Face: joined in a panel's plane; dropped: ticket number, the pointer (same entry)
- JSON joined Face example → Face: joined in a panel's plane
- JSON `sheet_state` example → sheet_state
- "The body query returns … Omitting body … unavailable … status … precedence … invalidated …" → sheet_state
- "`{"query":"sheet_rules"…}` returns … unavailable … omitting feature … Both queries MCP read-only … previews report `sheet_states` …" → sheet_rules (query paragraph), sheet_state (MCP, previews)
- "Shape and sheet domains are one evaluated result … Ordinary Booleans, scales, face operations invalidate … adapter (mitcad#242) … charts' outline read … `F<feature>/g<k>` … volume, area, centre of mass … material added in a panel's plane … (mitcad#3117 link) … Otherwise invalidated with message … fillet/chamfer `change` overlay … developed form refused" → Sheet-metal bodies (intro) and > Ordinary features on a sheet body; link to "Extend and Joins that stay sheet" → #sheet_extend; dropped: ticket numbers
- "`sheet_reference` names an edge such an ordinary feature named … boundary … (mitcad#2117) … planar face with `at`" → sheet_reference (list item); dropped: ticket number
- "An ordinary Fillet of constant radii … one at least beside a bend (mitcad#1765) … warns … `sheet_reference` on the edge between a wall and a bend's side … Corners away from every bend (mitcad#3456 link)" → Ordinary features on a sheet body (Fillet item, dress-ups link kept); the sheet_reference fact → sheet_reference (list item); dropped: ticket numbers
- "An ordinary feature that only removes material across folded bends (mitcad#1628) … warning … material added across a bend … invalidate … as before. A sheet feature on an invalid sheet fails naming … points to Sheet Cut; blocked names the failed feature" → Ordinary features on a sheet body (across-bends item, Anything else item); invalid/blocked failures → Sheet-metal bodies intro; dropped: ticket number, "as before"
- "A pattern or mirror of features may repeat sheet features … (mitcad#242) … slots offset by 100000 … Copies on several bodies … ordinary. Rigid Move or Align … Component from Bodies … Occurrence placements … Generic body copies … A failed operation blocks only … automatic participant set … Assembly-scoped cuts …" → Sheet-metal bodies > Patterns, mirrors and copies (patterns, Move, copies) and Sheet-metal bodies intro (failures, participants, assembly cuts); dropped: ticket number
- "Paste New copies the sheet rules … Save/reopen … old designs without sheet features retain ordinary-solid behaviour. Rules, Face and the folded operations below are native model features. Production … follow the contract" → Patterns, mirrors and copies (Paste New, save) and Sheet-metal bodies intro (native features, contract link, design without sheet features)

### Sheet-metal command UI and Flat Pattern DXF (lines 4181-4185, the section's own text)
- "What the Sheet Metal commands, the browser and the export use (mitcad#210; app/COMMANDS.md link)" → Sheet-metal bodies > The sheet-metal command UI; dropped: ticket number

### A Face with rules of its own (lines 4186-4204)
- JSON inline-rules example → sheet_face > Face: rules of its own
- "In `add_feature` and its `preview` … one undo step `Add SheetFace1` … answer … preview on a copy … saved Face refers by uid; edit_feature takes no inline rules" → Face: rules of its own; "the new `rules` uid" → "the rules' `rules` uid" (wording)

### Picks as semantic references (lines 4205-4236)
- JSON examples (two `sheet_reference`, one `sheet_seam`) → sheet_reference (the two), sheet_seam (the third)
- "`sheet_reference` names what a face or edge … Sheet faces are named by their domains … `sheet_curve` keys" → face names → Sheet-metal bodies (second paragraph); the query → sheet_reference
- "The answer has body and domain; wall adds boundary, pieces, straight; two walls add corner, straight; `at` nearest, boundary carries chart point `at` (mitcad#3726), an edit sends the stored boundary; without it piece left out, ambiguity" → sheet_reference list; dropped: ticket number
- "The kernel joins the coplanar caps … `at` picks that panel. A face of another kind … fail." → sheet_reference list
- "`sheet_seam` gives the two boundaries … stationary first; none or several fail." → sheet_seam

### The edges of stored corners (mitcad#1766) (lines 4237-4264)
- JSON example → sheet_corner_edges
- "`sheet_corner_edges` gives the thickness edge … answer example … edge between a wall and another wall / side of a bend (mitcad#1765) … null … curves that no longer meet … kernel lists no edge … no sheet fails … command UI asks it when editing … MCP read-only" → sheet_corner_edges; dropped: ticket numbers; "no longer meet" → "do not meet" (history wording)

### Sheet bodies for the browser (lines 4265-4273)
- "`{"query":"sheet_bodies"}` lists every sheet-metal body … flat_pattern null or status, area, bends, diagnostics, shown, stationary, reference_side" → sheet_bodies

### Facts added from the code (not in an old fragment)
- `sheet_state`: the other serialized parts of the state (`charts`, `bends`, `joins`, `opened`, `lineage`, `opened_panels`, `overlays`, `gaps`, `approximation`), `notices`, and the diagnostic `sheet state does not match current geometry` (`core/model/src/sheet.rs`, `state_query`).
- `sheet_rules`: the field list of `SheetRulesDef` (`process`, `kerf`, `flute`, `standard_box`, the allowance types), the refusal messages of reliefs (`RECTANGULAR_RELIEF_SIZE`, `ROUND_RELIEF_SIZE`, `CORNER_SLIT`), `invalid sheet rule <slot>: <value>`, the warning of a saved `tear` bend relief (`LEGACY_BEND_RELIEF`), `kerf` and a slit relief's sizes may be 0, and that flange corner reliefs need a metal process (`relieves_flange_corners`), all in `core/model/src/features/sheet.rs`.
- `sheet_reference`: the optional `boundary` argument (`core/model-api/src/lib.rs`, `SheetReference`).

### Other topics' fragments of group A's names (all kept, see xref-A.md)
- core.md "Discard History" (`sheet_bodies`): Discard History leaves sheet bodies alone; describes Discard History → keep.
- core.md "Adding a feature in the middle of the timeline" (`sheet_face`): insert is not offered with a Face's inline rules; describes `insert_feature` → keep.
- core.md "Notices" (`sheet_state`): the `notices` of `sheet_state` → keep (core's list of notices by area); the fact is also in sheet_state.
- drawing-views.md "Drawing picks on edges and faces stored as splines" (`sheet_face`): a test's design → keep.
- import-export.md ".ipt import" (`sheet_rules`, `sheet_face`): what the import replays → keep.
- build.md "Panelize's Sheet Parts" (`sheet_rules`, `sheet_state`): the Panelize's rules and panels → keep.
- dress-ups.md "Fillet and Chamfer on sheet corners away from bends" (`sheet_reference`, `sheet_state`): describes fillet/chamfer → keep; linked from Ordinary features on a sheet body.
- solid-features.md "Mirrors and patterns of sheet metal bodies" (`sheet_reference`, `sheet_state`): describes mirror/pattern of bodies → keep; linked from Patterns, mirrors and copies; its overlay `source` fact is also in sheet_state.

### Handoffs merged (round 2)

- **B2-sheet-metal-bodies.md**
  - "The folded sheet features" → Sheet-metal bodies > The folded sheet features (verbatim facts).
  - "Boundary references" → Sheet-metal bodies > Boundary references (the flange pointer as a link to #sheet_flange; a pointer to sheet_reference added).
  - "Mirrors and patterns of new sheet bodies" → Sheet-metal bodies > Patterns, mirrors and copies of sheet bodies (first paragraph; "new sheet bodies" worded "sheet bodies of its own"). Its note on the pattern of straight `sheet_cut` copies points at another handoff (not A's); the rule is already in that subsection's second paragraph.
  - "Bend reliefs" (intro, type table, whole-edge flange and `sheet_bend`, Bend Edges, Tear: clearance, curves, Flat Pattern `tears`, neighbour's bend; refusals; saved `tear`; code; tests) → Sheet-metal bodies > Bend reliefs. Handoff cross-references became links (#flat_pattern, #sheet_flange, #sheet_fold, #sheet_face). The handoff's "`add_feature` refuses `tear` as a bend relief and names Tear as the type `slit`" is written with the code's message and the edit case (`Document::resolve`, `core/model/src/document.rs:782-789`); see contradictions-A.md item 1. The relief messages that sheet_rules repeated now stand only here; sheet_rules links to it.
  - "Extrude Joins on a sheet" (adapter rule, example, identities, link to the solid-features Join section, What a Join gives up: four items, the remarks table, measurement, invalid reason, code, tests) → Sheet-metal bodies > Extrude Joins on a sheet. The `gaps` field description is linked to #sheet_state, where it stands (merged with B1 and B2's gaps). The "Material added in a panel's plane" item of Ordinary features links to this subsection instead of #sheet_extend (Extend still linked).
- **E-sheet_rules.md** → sheet_rules > Rules: bend table and unfold equation (whole text: intro, examples, bend table rows and interpolation, refusal, preset, csv, row checks, `settle`, unfold equation, application, code, tests). The `sheet_bodies` `allowance` fact → sheet_bodies (placed once). "now group F's" (meta wording) dropped. Added from code: a saved `csv` fails with `the bend table's CSV text has not been read into rows: enter the table again` (`core/model/src/features/sheet.rs`, `validate`).
- **F-sheet_rules.md** → sheet_rules field table (`process` with the material deciding, `kerf` at least 0 default 0, `flute`, `allowance` linking #allowance-methods) and the Values paragraph (the rule slots).
- **B2-sheet_rules.md** → slit width/depth 0 and the Rectangular/Round refusal: sheet_rules Values + Bend reliefs; `corner_relief` never `slit` with its message: sheet_rules Values (already there); `flange_corner_relief` only while true, only metal, follows rule edits on recompute, imported designs set it false: sheet_rules `flange_corner_relief` paragraph.
- **B2-sheet_face.md** → sheet_face > Face: Bend Edges (Tear cut too; the refusal near a neighbour's seam with its message; the cut back going on through a crossed bend); code `relief_meets_seam`, `cut_crosses_bend` → sheet_face Code; tests `cli.sheet_tear_relief_bend_edges`, `cli.sheet_relief_beside_tear_bend` → sheet_face Tests.
- **B1-sheet_state.md** (corner gaps: `panels`, `line`, `width`; Convert's rips and a flange's corners; flanges use them; a state without `gaps` reads as none and records them on recompute) → sheet_state, `gaps` item.
- **B2-sheet_state.md** (`panels` projection plus authoritative `charts`, `bends`, `joins`, `opened`, `lineage`; chart contents; `front_to_back_sign`) → sheet_state first paragraph and `charts` item; corner gaps (Convert, Corner Seam, Extrude Join; mitre across a gap; Flat Pattern develops with the gap) → `gaps` item, merged with B1's.
- **C-sheet_state.md** (opened bend chart coordinates `u`, `v`; `folded_embedding` folded and open) → sheet_state `charts` and `bends` items; overlay kinds (straight cut, punch, bead; which keep the developed form and which block) → `overlays` item with links to #sheet_cut, #sheet_punch, #sheet_bead.
- **E-sheet_state.md** (`opened` with `by`, `stationary`; `opened_panels` `{panel, by, folded}`, moved with the body; `OpenedPanel`) → sheet_state `opened` and `opened_panels` items.
- **F-sheet_state.md** (a kerf bend's `lattice`) → sheet_state `bends` item, link #kerf-bends-living-hinges.
- **E-sheet_bodies.md** (`allowance` names the method, `k_factor` null, the browser's rules row) → sheet_bodies; (queries MCP read-only, feature types MCP model commands) → each query entry says it is an MCP read-only query (sheet_rules, sheet_state, sheet_bodies, sheet_reference, sheet_seam, sheet_corner_edges) and Sheet-metal bodies' intro says feature types are MCP model commands.
- **F-sheet_bodies.md** (`allowance`, `process`, `kerf`; `k_factor` null) → sheet_bodies.
- **G-sheet_bodies.md** (`approximation` of a triangulated sheet without `folds`) → sheet_bodies.
- **B1-sheet_reference.md** (two panels' walls found by where the edge runs, with code; a wall on a joined cap, with code and test; an edge in several pieces: `at` written only where needed, `straight` for unpicked several pieces, optional `boundary` choosing or refusing with its message, code, tests) → sheet_reference list items "The edge between the side walls of two different panels", "Joined caps", "An edge in several pieces"; code and tests paragraph.
- **B2-sheet_reference.md** (`along`, `line` with `at`; a Rip's `single_point` takes `along`; `axial` start and end for a flange's `width`) → sheet_reference list items; code and tests paragraph.
- **B1-sheet_corner_round.md** (a corner round between a straight side and an arc, its refusal, chamfers need two straight sides, `round_line_arc`) → Sheet-metal bodies > Ordinary features on a sheet body, after the ordinary Fillet/Chamfer item (a paragraph, no heading listing `sheet_corner_round`, which dress-ups owns).
- **B1-ipt-import.md** (`.ipt` corner sets read by their names together, `Naming::edge_set`, `cli.sheet_ipt_brackets_reported`) → kept out: it describes how the `.ipt` import resolves its own edge names, not how sheet references resolve. It belongs to import-export (`.ipt import`); the main worker should place it there or in `core/import` docs.

# Group B1: completeness

## Group B1: sheet_flange, sheet_flange_profile, sheet_flange_corners

Destinations are headings of the new file: `sheet_flange > Flange: …` (the
level-4 subsections of the `sheet_flange` entry), `sheet_flange_profile`,
`sheet_flange_corners`, or a handoff file `handoff/B1-<name>.md`.

### A tab through a slot (mitcad#5004) (lines 67-112)
- "A wall of one feature whose tab goes through a slot … is built when the slot is there" → sheet_flange > Flange: walls that meet other walls; dropped: the Cloud report number (report number)
- "The check of walls that meet … builds each wall with its holes" → same; the in-file link to "Walls of one sheet that meet" folded into the same subsection; dropped: "that rule of mitcad#1409 stays", "as before" (ticket number, history)
- list "the slot in an earlier wall … / the slot in the new flange's own wall …" → same (both routes, Edit Profile, a slot cut after cannot open it → "the flange is refused before it")
- "A flange on one edge whose wall passes through a wall of another feature says both routes" + the message → same (message kept verbatim, shown with the pair named as in the lip section's example)
- "The wall named is the one of the pair … Walls that touch over a face, a pair of the flange's own walls, and flanges on several edges or with a Corner Gap keep their advice as it was. Nothing else changes" → same, written as the current rule (first advice only / the corners' own advice, from `wall_clears`/`advised`); dropped: "Nothing else changes: what is built and refused is the same" (history)
- "Code: `wall_clears`, `other_wall` … Tests: …" → same (Code/Tests paragraph); dropped: "MitCad Cloud report #1940" style mention (report number); the reported design described generically

### Sheet Parts options: picked flange sizes, corner shapes, double bend shapes, chamfer by angle (mitcad#3125) (lines 802-912)
- "Smaller options of Flange, Bend and Corner Chamfer. Every earlier definition reads and builds as before: the new fields are optional and left out when not used." → sheet_flange (the sentence after the field table); handed off: sheet_bend, sheet_corner_chamfer (same rule in each handoff); dropped: "reads and builds as before" (history)
- "`sheet_flange`: sizes from picked geometry … dependencies … A flange with a hem, a corner joint or a profile takes none" → sheet_flange > Flange: sizes from picked geometry (message completed from `flange_refs.rs:116`)
- list `length.to` / `angle_from` / `width` between → same (refusal texts completed from `flange_refs.rs`)
- "`sheet_flange`: corner shapes … `corner_shape` (`miter`, `trim_to_bend`, `weld_gap`) and `corner_miters[].shape`" → sheet_flange > Flange: corner shapes (and the field table)
- list `trim_to_bend` / `weld_gap` → same; dropped: "(mitcad#2411: …)" ticket number (the fact "each bend runs on to the other bend's tangent line" kept); refusal texts added from `flange_edges.rs:2396`, `:862`, `:869`, `:876`
- "`sheet_bend`: double bend shapes …" + list → handed off: sheet_bend; dropped: "as before" (history)
- "`sheet_corner_chamfer`: distance and angle …" → handed off: sheet_corner_chamfer; dropped: "as before"
- "Tests: flange_refs_tests.rs … sheet_options_tests.rs … sheet_flange_picks.json … sheet_double_bend_shapes.json" → flange parts in sheet_flange > Flange: sizes from picked geometry and > Flange: corner shapes (Trim to Bend, Weld Gap); handed off: sheet_bend (double bend parts), sheet_corner_chamfer (chamfer parts); dropped: "still refused" wording (history)
- "Not done here: extending the faces … done by mitcad#3266 (`extend`, …)" → handed off: sheet_bend (as a pointer to `extend`); dropped: "Not done here … done by" (history, ticket number)

### Diagonal corners, corner rounds at an arc, sheet corners by where they run (mitcad#3520) (lines 1668-1743)
- "`sheet_flange`: `corner_shape` `diagonal` … (`boundaries`; also in `corner_miters[].shape`)" → sheet_flange > Flange: corner shapes (diagonal)
- list (wall ends square …; walls in one plane cut on the bisecting plane; bend ends on the straight line …; panel cut back …) → same; dropped: "(mitcad#3560, the section of that ticket)" (ticket number; the fact merged with the 3560 text)
- "Refused in words: a Corner Gap of 0 (…), a later step of a section (…) … Corner Shape offers it as Diagonal. The `.ipt` import makes … one flange with Diagonal corners and that gap." → same (refusals, panel name; the `.ipt` sentence in the imports paragraph)
- "On the reported tray (t 2.5 …) the body is 44633.8008 mm3 and the Flat Pattern 17809.9974 mm2 (`cli.sheet_flange_diagonal`); the file's history state … 44631.709 mm3" → same, in the Tests paragraph
- "`sheet_corner_round` between a straight side and an arc …" → handed off: sheet_corner_round (dress-ups owns it); dropped: "as before" (history). "Chamfers still need two straight sides" → handed off to sheet_corner_round and sheet_corner_chamfer
- "Sheet corners named by two panels' walls. The `sheet_reference` of an edge …" → handed off: sheet_reference; dropped: "(mitcad#242)" (ticket number)
- "`.ipt` corner sets …" → handed off: B1-ipt-import.md (an import fact, main worker decides)
- "Code: flange_edges.rs (…), corners.rs (`round_line_arc`), flat_patterns.rs (`sheet_reference_json`), pick.rs (`between_panel_walls`), naming.rs, import-sheet sheet.rs" → flange parts in sheet_flange > Flange: corner shapes; handed off: sheet_corner_round (`round_line_arc`), sheet_reference (`sheet_reference_json`, `between_panel_walls`), ipt import (`Naming::edge_set`)
- "Tests: flange_edges_tests.rs …, cli.sheet_flange_diagonal …, cli.sheet_ipt_brackets_reported" → sheet_flange > Flange: corner shapes (Tests); `cli.sheet_ipt_brackets_reported` also in the ipt handoff

### Lips at Diagonal corners, a bend relief beside a whole edge's end, an import's blocker in the Flat Pattern (mitcad#3560) (lines 1886-1955)
- "`sheet_flange` `corner_shape` `diagonal`, walls in one plane and corners across a gap …" → sheet_flange > Flange: corner shapes (diagonal, last item); the refusal text the straight line would cause dropped (fixed-bug note: what would happen without the limit; the rule "the limit governs all along" kept); dropped: "A Diagonal corner of one face … is as before" (history)
- "A bend relief beside a whole edge's end …" → sheet_flange > Flange: a straight run and the reliefs at the edge's ends; dropped: "(mitcad#1576)" (ticket number); "On the reported bracket … the relief takes the 10.06 mm3 by which the flange's replay was larger than the file's history state" dropped (fixed-bug note; the case is kept as `cli.sheet_ipt_brackets_reported` with "a bend relief beside a corner round of radius 6")
- "The Flat Pattern of a sheet an import's fallback took …" → handed off: flat_pattern; dropped: "as before (mitcad#3407)", "is unchanged" (history, ticket number)
- "Code: flange_edges.rs (…), bends.rs (`beside_ends`, `flange_built`), sheet.rs (…), flat.rs (…), flat_patterns.rs (`flat_feature_note`)" → sheet_flange (corner shapes; run and reliefs); handed off: flat_pattern (sheet.rs, flat.rs, flat_patterns.rs parts)
- "Tests: flange_edges_tests.rs (…), sheet.rs (`refusal_tests`), cli.sheet_flange_diagonal_lips …, cli.sheet_flange_relief_beside_round …, cli.sheet_ipt_brackets_reported" → sheet_flange > Flange: corner shapes, > Flange: a straight run and the reliefs …; handed off: flat_pattern (`refusal_tests`)

### A flange's sizes in the view (mitcad#3717) (lines 2029-2092)
- "The `preview` (and `edit_feature`'s) of a `sheet_flange` on one edge … lists `flange_sizes` …" → sheet_flange > Flange: sizes in the view
- list `angle`, `length`, `start`/`end`, `relief_width`/`relief_depth` → same
- "A Tear relief (`slit`, mitcad#4052) has no …" → same; dropped: ticket number. "A Contour Flange on one edge … lists start, end, relief_width and relief_depth of its first bend, no angle or length" → handed off: sheet_contour_flange (a link left in sheet_flange)
- "A flange on several edges (and one on one edge that keeps a corner gap …) lists angle and length only … (mitcad#4727). A Contour Flange on several edges lists none." → same; dropped: ticket number; contour part handed off: sheet_contour_flange
- "Not listed for a hem or a flange on a Lofted Flange's sheet. Listed also when the flange failed …" → same
- "Code: flange_sizes.rs …; the app's `flangeSizeHandle`" → same
- "Tests: flange_sizes_tests.rs (the reported flange …), ui-sheet-flange-sizes-test.sh. Several edges (mitcad#4727): cli.sheet_flange_sizes_edges (… the mock kernel does no sheet trimming …), cli.sheet_flange_sizes_edges_reported (`cloud-1877/` …), ui-sheet-flange-sizes-edges-test.sh" → same; dropped: ticket number (the folder name `cloud-1877/` kept as the test's data folder)

### Pieces of one edge beside a partial flange (mitcad#3726) (lines 2093-2155)
- "A flange or contour flange that covers only part of a straight edge … `at`" + JSON example → sheet_flange > Flange: an edge in several pieces; handed off: sheet_contour_flange (pointer)
- "Resolving …" → same
- "Refusals … (the contour flange now covers it, or the stretch is gone)" → same ("another flange covers it"); dropped: "now" (history)
- "Picks. `sheet_reference` writes `at` … elsewhere its answer is as before, and references without `at` resolve as before … `straight` says whether they are all straight (it was false) … optional `boundary` …" → sheet_flange (the `at` rule and "a reference without `at` resolves by its piece number"); handed off: sheet_reference (`at`, `straight`, `boundary` argument); dropped: "as before", "(it was false)" (history)
- "Edits. Flange, Contour Flange, Hem, Extend, Corner Seam and Rip keep the boundaries they loaded …" → same; handed off: sheet_contour_flange (pointer)
- "Code: sheet_charts.rs (`BoundaryRef::at`), folded/mod.rs (…), pick.rs (…). Tests: pick_tests.rs …, cli.sheet_flange_beside_partial_flange and _reopen …, the UI test … and its twins … (mitcad#3752; app/COMMANDS.md …)" → same; dropped: "mitcad#3752" (ticket number)

### One side where a flange's relief continues the outline (mitcad#3877) (lines 2262-2301)
- "A `sheet_flange` cuts its panel back to the setback line … one edge, and so one side face, over both … Before, the planar Boolean left the two as two straight edges …" → sheet_flange > Flange: a straight run and the reliefs at the edge's ends; dropped: "Before, the planar Boolean left …" (history, fixed-bug note)
- list (only pairs of the trim's own making …; the joined edge keeps …; a cut across existing bends is as before) → same ("does not join sides"); dropped: "as before"
- "On the reference edge flanges at an L-shaped notch's inner corner … the body now has the file's 18 faces (19 before)" → same, Tests paragraph (`cli.f3d_sheet_relief_size`/`_straight`: 18 faces); dropped: "now", "(19 before)" (history)
- "Code: sides.rs (`merge_continued_sides`), called by `cut_back` in bends.rs. Tests: sides_tests.rs …, cli.sheet_flange_relief_continues_side (… 8 edges, not 9), cli.f3d_sheet_relief_size, cli.f3d_sheet_relief_straight" → same; dropped: "not 9" (history)

### A flange on edges that do not meet (mitcad#4051) (lines 2546-2586)
- "A `sheet_flange` (and a `sheet_contour_flange`) on several edges no longer needs its edges to make one chain or loop … (commands-2.md, *A flange on several edges*) … refused in words … more than two edges …; walls of edges in different groups …" → sheet_flange > Flange: several edges (merged with the same rules of the 1872 section); contour part handed off: sheet_contour_flange (and a link left); dropped: "no longer", "as before", the old-file citation (history)
- "`sheet_reference` on the edge between a panel's wall and a face the kernel joined from the coplanar caps … so the Flange panel refused them as … The Flange and Contour Flange panels now say for each pick that takes no flange what it is …" → handed off: sheet_reference (the answer); the panels' words → sheet_flange > Flange: several edges (last paragraph) and handed off: sheet_contour_flange; dropped: "so the Flange panel refused them as 'Select a straight edge of a flat face of the sheet'", "now" (fixed-bug note, history)
- "Code: `corners` and `apart` (flange_edges.rs), `reference_kept` and `coplanar_panels` (pick.rs), `flangeEdgeRefusal` (SheetCommands.cpp)" → sheet_flange > Flange: several edges; handed off: sheet_reference (pick.rs)
- "Tests: the model's unit tests …; cli.sheet_flange_edges (two opposite edges …), cli.sheet_flange_edges_gap (…); cli.sheet_flange_edges_apart_reported …" → same; handed off: sheet_reference (`a_wall_on_a_joined_cap_of_coplanar_panels_is_its_panels_boundary`)

### Trim Walls to Bend corners; the `.f3d` round, tear and unmitred flange corners (mitcad#4385) (lines 2587-2636)
- "`sheet_flange`: `corner_shape` `trim_walls_to_bend` …" + list → sheet_flange > Flange: corner shapes (trim_walls_to_bend)
- "Refused in words: … Corner Shape offers it as Trim Walls to Bend." → same
- "The `.f3d` import of a flange on several edges whose edges meet end to end … (before: one `sheet_flange` per edge). Each was checked against the file's stored body after the flange." → same (imports paragraph); dropped: "(before: one `sheet_flange` per edge)" (history)
- "Code: flange_edges.rs (`corner_rules`, `mitred`), sheet_folded.rs (`SheetCornerShape`), import-sheet sheet.rs (…). Tests: sheet_flange_trim_walls.json (…), the reference designs …, the unit tests of `mitcad-import-sheet`." → same

### A Flange beside a Tear-relieved flange keeps the neighbour's bend whole (mitcad#4415) (lines 2637-2675)
- "A Flange on the stretch of an edge beside a flange with a Tear bend relief … ends 0.00001 mm from the neighbour's bend … takes its bend relief there (mitcad#3560). Beside the end, that relief would cut into the neighbour's bend seam … and the build stopped with an internal error (`sheet port axial map is not an isometry`). Now:" → sheet_flange > Flange: a straight run and the reliefs at the edge's ends; dropped: the internal error and "Now" (fixed-bug note, history), ticket number
- list (a relief beside a whole end …; a relief at an end set off …; a trim that itself crosses a bend's seam … as before) → same (the "leave no flange" refusal text taken from `bends.rs:1782`); dropped: "(mitcad#2117)", "(mitcad#211)", "as before"
- "With a Round or Rectangular relief on the neighbour, its notch lies beside the end and no relief is cut there: unchanged. The Tear's slit and its cut line in the Flat Pattern are unchanged." → same (first sentence); dropped: "unchanged", second sentence (history: it states nothing changed)
- "Code: `relief_meets_seam`, `segment_meets_box` and `flange_built` in bends.rs. Tests: …, `cli.sheet_flange_beside_tear_reported` (… the edit of a Flange made there before the switch to Tear)" → same ("made there while the neighbour had another relief")

### Walls of one sheet that meet (mitcad#1409) (lines 3484-3502)
- whole paragraph (touch along a line accepted; touch over a face refused + message; pass into each other refused + message; wall/bend naming; no clearance; holes; tab through a slot; link to A tab through a slot; contract link) → sheet_flange > Flange: walls that meet other walls; the in-file link dropped (the tab text is in the same subsection)

### Corner joints of a closing flange (mitcad#1410) (lines 3504-3541)
- "A `sheet_flange` whose wall closes against another wall … `corner` …" → sheet_flange > Flange: the joint of a closing wall
- list `open` / `half_open` → same; dropped: "(mitcad#1409)" references (ticket numbers; "the check of walls that meet" kept); added the constant's name `HALF_OPEN_SEAM` from `sheet_folded.rs:181`
- JSON example → same
- "On a 1 mm sheet with Outside flanges …" → same

### A flange's profile sketch (mitcad#1648) (lines 3543-3626)
- "A `sheet_flange` may take `profile` … (GitHub mitcad/Mitcad#237) … sketch frame …" → sheet_flange > Flange: profile sketch; dropped: the GitHub issue number (report number)
- list (the wall region; the rest of the outline; the outline's curves name edges) → same
- "The flange keeps one bend: a `profile` takes no offsets, width, hem or corner … refused … Editing the sketch updates …" → same (plus `run`, which the `run` paragraph refuses with a profile)
- "The profile sketch's plane follows the wall (mitcad#1776, GitHub mitcad/Mitcad#310): `sheet_flange_profile` puts it on a construction plane of the type `flange_wall` … A design from an earlier version whose profile sketch lies on a fixed construction plane … warns …" → same, the older-design rule written as a rule; dropped: ticket and issue numbers
- JSON example of `sheet_flange_profile` → sheet_flange_profile
- "`sheet_flange_profile` makes a flange's profile sketch from its definition `def` … `{"sketch":"F5","plane":"F4","added":2}` … The flange then names the sketch" → sheet_flange_profile; dropped: "give now" → "give" (history word)

### A flange along a straight run (mitcad#2117) (lines 3627-3652)
- "`"run": true` …" → sheet_flange > Flange: a straight run and the reliefs at the edge's ends; "Left out it is false and not written" → the sentence after the field table
- "`"relieve_ends": true` (mitcad#2117) … A Tear (`slit`) … (mitcad#4446; a Tear of no width: by its clearance) … The `.f3d` import sets it …" → same; dropped: ticket numbers

### A flange on several edges (mitcad#1872) (lines 3653-3809)
- "A `sheet_flange` may take `boundaries` … (GitHub mitcad/Mitcad#337) … slots, curves … connected … (mitcad#2098, GitHub mitcad/Mitcad#480) … Edges that meet none of the others are not refused (mitcad#4051) … refused in words … The same holds for a Contour Flange" → sheet_flange > Flange: several edges (refusal texts from `flange_edges.rs:564`, `:762`); contour part handed off: sheet_contour_flange; dropped: issue and ticket numbers
- "The `sheet_reference` answer for the edge between a panel's wall and the face the kernel joins … Before, such an edge named only a panel, and Flange refused it …" → handed off: sheet_reference; dropped: "Before, …" (history)
- "Corner gaps. The sheet's state records each corner gap (`gaps` …) … A state without `gaps` (from before them) reads as one with none; a design saved before them records them …" → sheet_flange > Flange: several edges (Corner gaps the sheet records: the corner rule); handed off: sheet_state (the `gaps` fields, Convert's gaps, the older-state rule)
- "Where two edges meet, their walls are mitred …" + list `bisect` / runs past / `corner_miters` → sheet_flange > Flange: several edges (Miters); dropped: "(mitcad#1409)"
- "`corner_gap` (a length, expression allowed) … left out it is the sheet's thickness. Where a corner shortens a bend … curves 70-73, 80-83 … 55, 56 … 58, 59. A free end … meets an existing flange … (mitcad#1877) … refused in words. A flange on several edges, or with a `corner_gap`, covers each edge whole … Every edit … recomputes the miters … At a corner across a recorded gap the walls are mitred exactly as at a touching corner … Walls that still meet are refused …" → sheet_flange (field table; > Flange: several edges: the cut-back curves, An existing flange across a bend, the plain-wall rule, the recorded-gap corner, the refusal message); dropped: ticket numbers, "work unchanged" → "work the same"
- "The refusals at a corner (mitcad#1877: …) … `places` … The application paints them …" → same; dropped: ticket number
- "The query `sheet_flange_corners` gives the corners …" → sheet_flange_corners; dropped: "(mitcad#4051)"
- JSON example (three edges, corner_gap 1) → sheet_flange (the entry's first example)
- "On a 1 mm sheet (inside radius 1, K 0.44) of 40 x 30 … Tests: CLI cli.sheet_flange_edges …, cli.sheet_flange_edges_bend …, cli.sheet_flange_edges_existing (mitcad#1877: …), sheet_edges_tests.rs" → sheet_flange > Flange: several edges (the example's paragraph, Tests); `cli.sheet_flange_edges_existing` and `sheet_edges_tests.rs` also in sheet_flange_corners; dropped: ticket number

### A lip on the top edge of a wall (mitcad#2445) (lines 4035-4078)
- "A `sheet_flange` on the far edge of an existing flange's wall … lip … checked against that wall … ends `corner_gap` … (["A flange on several edges"] (#…)) … Walls the flange stays clear of … are left as they are, so a lip on a mitred wall whose top ends short of the corner is unchanged." → sheet_flange > Flange: a lip against a wall across the edge's end ("is built plain"); the in-file link replaced by the text in > Flange: several edges (An existing flange across a bend) and a link back; dropped: "unchanged" (history)
- "A plain flange on one edge (…) that meets such a wall is built the way a flange with a `corner_gap` is; `corner: open` is kept … Any other flange is built as before." → same ("Any other flange is not checked against such walls"); dropped: "as before"
- "A lip that still passes into a wall … is refused naming … message … Every flange on one edge says so when its walls pass into or touch other walls; the last sentence … only where they pass through a wall of another feature (mitcad#5004). The kernel's check of walls that meet compares the regions from the latest back … CLI `sheet_flange_lip`." → message and rules in sheet_flange > Flange: walls that meet other walls (the message given there with this section's `SheetFlange2 (wall 2)` names; the regions-from-the-latest sentence there); the lip refusal and the test in > Flange: a lip …; dropped: ticket number

### Fragments of these names in other topic files
- import-export.md, ".ipt import", "Sheet-metal faces, flanges on one edge and cuts through the sheet replay as `sheet_rules` … `sheet_flange` …" → keep (describes the import's mapping; mentions `sheet_flange` only). No other-topic fragments for `sheet_flange_profile` or `sheet_flange_corners`.
- Context only (not B1's section, not taken): B2's "Folded sheet features" (lines 3159-3483) holds the basic `sheet_flange` fields; the `part-B1.md` entry has a marker comment where B2's handoff of them goes.

### Handoffs merged (round 2)

**handoff/B2-sheet_flange.md** (B2's "Folded sheet features" lines 3177-3240, 3258-3321; "Bend reliefs beside a bend past its Tear slit" lines 2686-2695)
- basic JSON example (offsets, rectangular relief) → `sheet_flange`, the entry's first example (the three-edge example moved to > Flange: several edges)
- "Flange requires a straight free material boundary (… Boundary references)" → `sheet_flange` intro paragraph, link to `#sheet-metal-bodies`
- Length (modes, straight length formulas, 0 = bend alone) → `sheet_flange`, **Length.**
- Position (`inside`, `outside`, `bend_line`) and Position `edge` → `sheet_flange`, **Position.**
- Angle (signed, past 180, hems refuse inner/outer/inside/outside, allowance formula, signs, `radius`; thickness and K from the rules) → `sheet_flange`, **Angle.** (the thickness/K sentence in the intro paragraph)
- The bend's outer extent (`side_tangent`, `outer_tangent`) → `sheet_flange`, **The bend's outer extent.**
- Trim through a neighbouring bend → `sheet_flange`, **Trim through a neighbouring bend.**
- Oblique sides → `sheet_flange`, **Oblique sides.**
- Offsets and width (`middle`, overhang, `root`, `sheet_reference` `axial`) → `sheet_flange`, **Offsets and width.**
- Reliefs (endpoints inside material; corner relief at flange corners) → `sheet_flange`, **Reliefs.** (links to `#sheet-metal-bodies` and `#sheet_corner_relief`, not repeated)
- Flange: hem forms (teardrop, rope, double; flat, open, rolled; imports; refusals; both JSON examples; bend/panel slots and curves; offsets, width) → `sheet_flange > Flange: hem forms`
- `relieve_ends` beside a Tear-relieved bend → `sheet_flange > Flange: a straight run and the reliefs at the edge's ends` (in the `relieve_ends` paragraph); code (`cut_crosses_bend`, `join.rs` `bend_part`) and test `cli.sheet_relief_beside_tear_bend` in its Code/Tests paragraph. Its "refused in words" is the same refusal as the 4415 bullet ("leave no flange"), kept once in each place it applies.
- B2's dropped list (ticket numbers, history) carried as dropped.

**handoff/D-sheet_flange.md** ("Lofted Flange: Sheet Cut, notches, Flange and Hem" lines 5439-5498; "Contour Flange's options" lines 1345-1353)
- example on a lofted chart, the chart and facet rules, the build, the Flat Pattern, the refusals, code, tests → `sheet_flange > Flange: on a Lofted Flange's sheet` (plus the existing "no `flange_sizes`" rule repeated as one sentence there)
- Flange/Hem on a New Component Contour Flange's body → one sentence in `sheet_flange` (after **Allowance.**) with a link to `#sheet_contour` (the full rule stays in `sheet_contour`, as D asked)

**handoff/F-sheet_flange.md** ("A fold's own allowance", "Kerf bends", "Standard boxes")
- `allowance` field (methods, slots, crease table without rows, `kerf_bend`) → `sheet_flange`, **Allowance.** and the field table, links to F's `#allowance-methods`, `#a-folds-own-allowance`, `#kerf-bends-living-hinges`
- Glue Flap → one sentence in `sheet_flange` with a link to `#add_glue_flap`

# Group B2: completeness

## Group B2: sheet_bend, sheet_fold, sheet_extend, sheet_corner_relief, sheet_corner_chamfer, sheet_corner_seam, sheet_rip

Destinations: entries `### sheet_bend` … `### sheet_rip` of the new file; "→ general"
means the handoff `handoff/B2-sheet-metal-bodies.md` (group A's `## Sheet-metal
bodies`); other handoffs by name.

### What a Join gives up to stay sheet metal (mitcad#5177) (lines 177-256)
- "Follows [Joins in a wall's plane …]" link → general, Extrude Joins on a sheet (link kept); handed off: sheet-metal-bodies
- "An Extrude Join whose material lies in a flat face's plane…" → general, What a Join gives up; handed off: sheet-metal-bodies
- list item "The reliefs it fills are cut again" → general (same); handed off
- list item "A wall it runs into rips it by the corner gap" → general (same) and `sheet_state` `gaps`; handed off: sheet-metal-bodies, sheet_state
- list item "The body is the re-derived sheet" with both remark texts → general (same); handed off
- list item "Unchanged. Material that runs into a wall's thickness…" → general, last list item, as rules; dropped: "keeps the words of mitcad#5114", "are as before" (history, ticket number)
- "Code: rederive_gaps.rs … rederive.rs … relief.rs" → general Code paragraph; dropped: "which `relieve` now cuts" (history)
- "Tests: rederive_gaps.rs unit tests, CLI sheet_extrude_join_gap…, sheet_extrude_join_bend_relief…" → general Tests; dropped: "as before" wording, the "unchanged" test list (each test is listed in its own entry)
- "**Corner Seam at the reported corner.** The reply to the report of mitcad#5114…" → sheet_corner_seam, `extend` list item (the geometric rule: corner line along the slope, a four-sided piece square to that line, the other end the gap short) and Tests (`cli.sheet_corner_seam_sloped_wall` with its numbers); dropped: the reply to the report and the comparison with the report's Join (14 mm of the end on the surface kept in the test line; "about 900 mm² of wall against about 226" dropped as report analysis), ticket number

### Extend and Joins that stay sheet (mitcad#3117) (lines 606-692)
- "**Extend** (`sheet_extend`, GitHub #1057) moves a straight free edge…" → sheet_extend intro; dropped: GitHub issue number, "mitcad#2117"
- JSON example → sheet_extend (kept verbatim)
- list "boundary names the edge…" → sheet_extend list
- list "The strip's curves are generated curves…/0…/3" → sheet_extend list ("new edge" written "moved edge")
- list "Refused in words: …" → sheet_extend list; "A pattern or mirror of an Extend repeats…" → sheet_extend last list item
- "**Extrude Joins on a sheet.** The sheet-domain adapter…" → general, Extrude Joins on a sheet; handed off: sheet-metal-bodies; dropped: "The reported case is one" (report reference; the example kept)
- "An Extrude Join the adapter cannot take…, as before" + remark table → general (table verbatim); dropped: "as before"
- "The added material is measured as…" → general; dropped: "mitcad#1628"
- "Code: …sheet_extend.rs, extend.rs, rederive.rs …, rederive_words.rs; SheetCommands.cpp" → sheet_extend Code (extend parts, app) and general Code (rederive parts)
- "Tests (OCCT…): cli.sheet_extend, cli.sheet_extend_folded, cli.sheet_extend_overlap, cli.sheet_extrude_join; tools/ui-sheet-extend-test.sh" → sheet_extend Tests (extend tests, UI test) and general Tests (`sheet_extrude_join`)

### Corner Seam and Rip (mitcad#3123) (lines 1141-1234)
- "Two sheet-metal features that work on an existing sheet…" with docs link → sheet_corner_seam intro (docs link kept) and sheet_rip intro (charts edited, bends not touched)
- JSON corner seam → sheet_corner_seam
- "**Corner Seam** joins two flat walls…" → sheet_corner_seam intro and `edges` item
- list `seam`, `gap`, `extend` (with warning text) → sheet_corner_seam list
- list "The corner gap is recorded in the sheet's state…" → sheet_corner_seam list; "The corner relief at the walls' bends stays as their flanges cut it" → sheet_corner_seam, Over bends paragraph end; gaps also handed off: sheet_state
- list "Refused in words, the walls painted…" → sheet_corner_seam Refused paragraph; "A seam that reaches a wall's bend trims the bend too (mitcad#3378, …below)" → Over bends paragraph; dropped: ticket number and old cross-reference
- JSON rip (two definitions) → sheet_rip (kept)
- "**Rip** cuts a slit `gap` wide…" → sheet_rip intro
- list face_extents / point_to_point / single_point → sheet_rip Modes; dropped: "(mitcad#3378) is in the section … below"
- "Flat faces between the same two surfaces…; A rip on a closing flange's wall…; Refused in words…" → sheet_rip paragraphs after Modes and Refused paragraph
- "Code: sheet_seam.rs, seam.rs; Tests: seam_tests.rs, sheet_seam_tests.rs, cli.sheet_corner_seam, cli.sheet_rip; app/COMMANDS.md link" → Code/Tests and panel links of both entries

### A double bend's Extend: faces of different spans (mitcad#3266) (lines 1462-1523)
- "**sheet_bend: extend.** aligned or perpendicular (only with port_mode double; else refused…)" → sheet_bend field table (`extend`) and the refusal under the table; "Extend of a double bend" first paragraphs; dropped: "as before", "in words now instead of the intervals in millimetres" (history)
- list "The extension" → sheet_bend, Extend of a double bend, first list item
- list "The same sheet" → second list item ("One sheet")
- list "When" → "Order" item; dropped: "as before"
- list "Recomputed with the faces" → last item
- "The Bend panel's Extend row: [app/COMMANDS.md]" → sheet_bend, "Bend: in the application and tests"
- "Tests: double_extend_tests.rs, sheet_options_tests.rs, sheet_double_bend_extend.json" → same subsection

### Corner Seam over bends and Rip at a picked point (mitcad#3378) (lines 1803-1885)
- "Follow-up of 'Corner Seam and Rip (mitcad#3123)' above." → dropped (history/cross-reference)
- "**Corner Seam over bends.** A seam whose cut reaches a wall's bend…instead of refusing…" → sheet_corner_seam, Over bends; refusals → sheet_corner_seam Refused paragraph; dropped: "instead of refusing" (history)
- "**Rip at a picked point.** A single_point rip takes the point…" + JSON (two definitions) → sheet_rip (JSON kept, merged into its example block)
- "A Single Point rip runs across its face…closed section…" → sheet_rip paragraph after Modes
- list `point` → sheet_rip Modes `point`
- list `at` → sheet_rip Modes `at`; the `sheet_reference` `along`/`line` answer handed off: sheet_reference
- list "Neither: the edge's middle, as before. `offset`…" → sheet_rip Modes; dropped: "as before"
- list "Refused when the definition is checked…" → sheet_rip Refused paragraph
- "Code: sheet_seam.rs, seam.rs (across_bends, corner_seam, rip_line), pick.rs" → Code of both entries
- "Tests: seam.rs, pick.rs unit tests, sheet_seam_tests.rs, cli.sheet_corner_seam, _fold_relief (mitcad#3577), _bend_relief, _contour_relief (mitcad#3588), cli.sheet_rip" → Tests of both entries; dropped: ticket numbers
- panels link → both entries' panel links

### Tear bend relief, and Contour Flange's sizes in the view (mitcad#4052) (lines 2462-2545)
- "**Tear.** A bend relief … takes the type slit, shown as Tear…" → general, Bend reliefs (table row `slit`); handed off: sheet-metal-bodies; also sheet_bend/sheet_fold field rows (slit accepted); rules part handed off: sheet_rules
- JSON edit of a contour flange to slit → handed off: sheet_contour_flange (kept verbatim there)
- list "The clearance" → general, Bend reliefs, Tear; handed off
- list "Its curves" → general (same); handed off
- list "The Flat Pattern lists each slit in tears…" → handed off: flat_pattern (manufacturing link written with its anchor); dropped: "mitcad#4188"
- list "Refusals in words" (Rectangular/Round messages, corner relief not slit, new definition with tear) → general Refusals; corner relief message also in sheet_corner_relief; handed off: sheet_rules
- list "Bend. sheet_bend joins full-span seams…; Face's Bend Edges cuts the rules' bend relief…" → sheet_bend field `relief`, general Bend reliefs; Bend Edges handed off: sheet_face
- "**Contour Flange's sizes in the view.**" → handed off: sheet_contour_flange
- "Code: ReliefKind::Slit, TEAR_CLEARANCE…" → general Code (relief parts); flange_sizes/contour_flange parts → sheet_contour_flange handoff; flat_tears/flat/flat_dxf → flat_pattern handoff
- "Tests: flat_tears_tests.rs, flange_sizes_tests.rs, tear_bend_reliefs_…, cli.sheet_tear_relief_fold/_flange/_bend_edges, _reported, UI test" → general Tests, sheet_fold Tests (`cli.sheet_tear_relief_fold`), sheet_face handoff (`_bend_edges`), sheet_contour_flange handoff (UI test, flange_sizes_tests), flat_pattern handoff (flat_tears_tests); dropped: "MitCad Cloud report #1507" and the folder name `cloud-1507/` (report number)

### Bend reliefs beside a bend past its Tear slit: relieve-ends, Fold, Bend Edges (mitcad#4484) (lines 2676-2729)
- "The free stretch of an edge beside a bend whose relief is a Tear ends 0.00001 mm short…; …the build stopped with an internal error (mitcad#4415 settled it…). The other places … now keep the neighbour's bend whole as well" → general, Bend reliefs, Tear last item (the rule); dropped: the internal-error history, ticket numbers, "now"
- list `sheet_flange` with relieve_ends → handed off: sheet_flange; dropped: "as in mitcad#4446", "as before"
- list `sheet_fold` → sheet_fold, Fold: refusals, last item (message verbatim); dropped: "as before" (the strip-crossing refusal is the item above it)
- list `sheet_face` with bend_edges → handed off: sheet_face; dropped: "as before (mitcad#211)"
- "The Tear's slit … and the Flange of mitcad#4415 are unchanged." → dropped (history; the facts it names are stated elsewhere)
- "Code: relief_meets_seam, cut_crosses_bend, flange_built, fold_panel; bend_part" → sheet_fold Code (fold parts), sheet_flange and sheet_face handoffs
- "Tests: reliefs_beside_a_tear_relieved_bend_meet_its_seam, cli.sheet_relief_beside_tear_bend (Flange…; Fold 1 mm/3 mm; Face 0.5 mm/5 mm)" → sheet_fold Tests (unit test and the Fold part), sheet_flange and sheet_face handoffs (their parts)

### Fold lines ending on relief notches (mitcad#4595) (lines 2863-2919)
- "sheet_fold along a line that reaches the outline … no longer carries the bend's strip … across the whole panel:" → sheet_fold, "Fold: the ends of the line" (second item); dropped: "no longer carries…" (history), link to commands-2.md, mitcad#1424
- list "The bend runs on past the end only as far as the outline closes…; halfway between" → same item
- list "…meets material across the line's continuation … torn … by a slit…" → third item; dropped: "mitcad#4052"
- list "Past the bend's extent, material goes with the side…; refused `Past an end of the Bend Line…`; A seam of an earlier bend there goes with the material" → fourth item
- list "A line with no material of the panel beside it…" → Fold: refusals, first item; dropped: "Before, such a fold failed with `tangent port must be one unique uninterrupted straight boundary`" (history)
- "Unchanged: ends inside material (reliefs), ends with no material within reach…, the trapezoids and the seven-sided panel of mitcad#1424 and the V notch of mitcad#4514 fold as before" → sheet_fold, ends list (first two items state the rules); dropped: the "unchanged" history and ticket numbers
- "The Flat Pattern of such folds is the blank (less the slits' tear clearance)." → sheet_fold paragraph after the ends list; also flat_pattern handoff
- "Code: fold_ends.rs (run_on, moving_tool, keep_moving, no_material_beside), fold_panel" → sheet_fold Code
- "Tests: cli.sheet_fold_bend_ends, cli.sheet_fold_1562_blank_reported, fold_ends_tests.rs" → sheet_fold Tests
- "`cli.sheet_convert_formed_1562_reported` now also prints…" → handed off: sheet_convert; dropped: "now also"

### Folded sheet features (lines 3159-3483)
- "The five operations below use add_feature … publish atomically." → handed off: sheet-metal-bodies (The folded sheet features)
- "A boundary is {panel:{feature,slot},curve:…} … caps." → handed off: sheet-metal-bodies (Boundary references); dropped: "mitcad#3726" and the old section title quote (written as a pointer to the flange entry)
- JSON sheet_flange (tangent/inside/offsets/relief) → handed off: sheet_flange
- "Flange requires a straight free material boundary. Length modes … Thickness and K always come from the referenced rules." → handed off: sheet_flange (Length, Position, Angle, outer extent, edge, trim through a bend, oblique sides); "Bend and Fold stay at most pi" → also sheet_bend and sheet_fold `angle` rows (code: bends.rs:38); dropped: ticket numbers (#1378, #242, #211, #1576), "now"
- "Omitted offsets are zero … a new definition cannot choose tear." → offsets/width/root handed off: sheet_flange; relief part handed off: sheet-metal-bodies (Bend reliefs); dropped: "it was at least one thickness before…" (history), "see 'Tear bend relief' in commands.md" (old cross-reference), ticket numbers; "a new definition cannot choose tear" written as "`add_feature` refuses `tear`"
- "**Hem forms of a flange**" paragraph, teardrop/rope/double list, Hem command forms flat/open/rolled, imports paragraph, refusals → handed off: sheet_flange (Flange: hem forms); dropped: "before" in "the imports made of these hems before" (history), ticket numbers
- JSON rolled hem, JSON teardrop → handed off: sheet_flange (verbatim)
- "Each bend is a bend of the flange (bend slots…; strip curves 40 + 100 k)…" → handed off: sheet_flange
- JSON sheet_bend tangent_ports → sheet_bend (verbatim)
- "Omitted moving_body means body. On one body, virtual_sharp… fail." → sheet_bend field table and the virtual_sharp/tangent_ports paragraphs ("Radius and relief overrides use the Flange forms" → field rows `radius`, `relief`)
- JSON sheet_bend double → sheet_bend (verbatim)
- "Port mode double (mitcad#280) joins two parallel panels … like any other bends." → sheet_bend, Bend: double bend; "cover the same axial interval (or overlapping ones with extend, mitcad#3266, commands.md …)" → Bend: Extend of a double bend; dropped: ticket numbers, old cross-reference
- "A mirror or pattern of a face that made new sheet bodies… (mitcad#280). A pattern whose copies are all of one straight sheet_cut… (mitcad#288)" → handed off: sheet-metal-bodies (mirrors and patterns) and sheet_cut; dropped: ticket numbers
- JSON sheet_fold → sheet_fold (verbatim)
- "Fold requires a directed straight sketch line … (the back surface since mitcad#280…)" → sheet_fold field `line`; dropped: "since mitcad#280" (history)
- "stationary_side is explicitly left or right… interval divides… Interior endpoints use the same explicit relief policy. Existing connected bends move rigidly…" → sheet_fold intro, field table, "Bends already connected…"
- "The line may cross holes and cut windows (mitcad#288)…" → sheet_fold, Holes and windows; dropped: ticket number
- "The line may also cross edges at angles other than 90 degrees, or run past the outline (mitcad#1424)… An end … on the outline or past it gets no relief; … the whole side folds … The flat pattern … is the outline… A seam that still cannot pair is refused…" → sheet_fold, Oblique edges paragraph and Fold: the ends of the line (second item), Flat Pattern sentence; dropped: ticket number
- "An earlier bend's seam … refused: 'fold strip crosses an existing tangent port'. One wholly beside that extent… (mitcad#2226: a folder blank's flaps…; cli.sheet_fold_beside_port)" → sheet_fold, Fold: refusals, second item; test → sheet_fold Tests; dropped: ticket number
- "A fold whose two sides an earlier bend also joins … (mitcad#1442) … A sheet_bend whose moving panel such a bend joins … refused the same way." → sheet_fold refusals third item; sheet_bend tangent_ports paragraph last sentence; dropped: ticket number
- JSON sheet_corner_chamfer → sheet_corner_chamfer (verbatim)
- "`sheet_corner_round` uses the same corners and `radius`… Incoming/outgoing… straight adjacent boundaries (a round also takes a straight side and an arc, mitcad#3520 in commands.md)." → sheet_corner_chamfer intro, Corners, Sizes, Boundaries; dropped: ticket number, old cross-reference
- "A corner beside a bend (mitcad#1765)… Other tangent-port corners … rejected." → sheet_corner_chamfer, A corner beside a bend; dropped: ticket number
- "A corner may take a whole adjacent boundary… (mitcad#242)… tangent to the arc (mitcad#280). All corners … input sheet. Convex… concave… Oversized… fail. Saved corner_slots … tombstones" → sheet_corner_chamfer Boundaries, Corners, Material, last item; dropped: ticket numbers
- "`sheet_state` keeps its reference-frame panels projection…" → handed off: sheet_state
- "A failed or disconnected folded result publishes no partial pieces…" → handed off: sheet-metal-bodies (The folded sheet features)

### Corner relief (lines 3928-3962)
- JSON → sheet_corner_relief (verbatim)
- "`sheet_corner_relief` (mitcad#209) relieves the junction… `relief` overrides the rules' corner_relief:" → sheet_corner_relief intro, field table (`panel` default from `features/sheet_relief.rs:22-27`), junction paragraph; dropped: ticket numbers (#209, #125)
- table round/rectangular/tear → sheet_corner_relief table (verbatim, "mitcad#125" dropped)
- "`depth` is used by bend reliefs only. Relief curves … Parallel bends … fail. A relief that removes nothing gives a warning." → sheet_corner_relief paragraphs; warning text added from code (`sheet/folded/relief.rs:353`)

### Corner relief at flange corners (mitcad#2342) (lines 3963-4034)
- "A sheet_flange whose bend meets another bend at a corner cuts the rules' corner_relief there itself…" + list of corners → sheet_corner_relief, "Corner Relief: the rules' relief at flange corners"; a pointer handed off: sheet_flange
- "Such a corner leaves the bends' crossing zone open… A flange on several edges opens its corners the same way (mitcad#2411)… keep the bisecting plane's end." → same subsection; dropped: ticket number
- "So the relief at a flange corner is measured from J0… (mitcad#2411)" + table → same subsection (table verbatim); dropped: ticket number
- "Every width cuts… On a reported design (mitcad#2424: t 1, r 1, K 0.44…) … cli.sheet_flange_corner_relief_reported… The relief follows rule edits… The Corner Relief feature's own shapes … are unchanged. Rules saved with flange_corner_relief true before mitcad#2411 (dev builds of one day, no release)…" → same subsection (every width cuts; the per-corner losses as a rule; follows rule edits; the feature's own shapes centred at C) and Tests (the reported design's numbers); dropped: "unchanged", the unreleased-builds compatibility note (history), ticket numbers
- list "The relief is not cut: …" (5 items) → same subsection list; dropped: "(rules saved before; see [sheet_rules] (#sheet-rules-and-base-face))" history wording (link rewritten to `#sheet_rules`), "as before"
- "Its outline is the flange's generated curves g90 to g93… makes the flange fail and says to make Corner Relief Width smaller… Imported designs set flange_corner_relief to false…" → same subsection (failure message from `sheet/folded/relief.rs:734-738`); rules facts also handed off: sheet_rules

### Fragments in other topic files (names of B2)
- dress-ups.md "Fillet and Chamfer on sheet corners away from bends (mitcad#3456)" (names sheet_bend, sheet_fold, sheet_corner_chamfer): keep (describes `fillet` and `chamfer` on sheets; our names are only listed among the operations that see the corners). sheet_corner_chamfer links to it.
- drawing-views.md "Drawing picks on edges and faces stored as splines (mitcad#3178)" (names sheet_fold): keep (describes drawing picks; mentions a body folded by `sheet_fold`).

Every block of the owned sections above is accounted for.

### Handoffs merged (round 2)
- handoff/B1-sheet_bend.md (double bend shapes) → sheet_bend, "Bend: double bend" shapes list (fix_edges equation and refusal, full_radius `(h - t) / 2` and its refusal, a typed angle leaving no straight refused, no-straight shapes, `shape` left out when unused) and the Tests paragraph of "Bend: in the application and tests" (flange_refs_tests.rs, sheet_options_tests.rs, cli.sheet_double_bend_shapes); the `extend` pointer was already the entry's own subsection; dropped: the old section name pointer (old cross-reference)
- handoff/B1-sheet_corner_chamfer.md (distance and angle) → sheet_corner_chamfer, Sizes item (`first`/`second` or `first`/`angle`, exactly one, `chamfer_second` formula, refusal texts) and Code/Tests (flange_refs_tests.rs, sheet_options_tests.rs, cli.sheet_flange_picks); agrees with the code-based text (see contradictions-B2.md, 9)
- handoff/B1-sheet_corner_round.md (read because sheet_corner_round lives in the sheet_corner_chamfer entry, in no heading) → sheet_corner_chamfer, Boundaries item (a round between a straight side and an arc, refusal text) and Code (`round_line_arc`)
- handoff/F-sheet_fold.md (a fold's own allowance, kerf bends) → sheet_fold field row `allowance` (allowance methods, slots, crease_table without rows, `kerf_bend` living hinge) and sheet_bend field row `allowance` (without the kerf sentence: the handoff names kerf bends for folds); links to F's anchors `#allowance-methods`, `#a-folds-own-allowance`, `#kerf-bends-living-hinges`

# Group C: completeness

## Group C: sheet_cut, sheet_punch, sheet_bead, sheet_perforate, Sheet Walls of other cuts

New headings: `sheet_cut` (with `#### Sheet Cut: a developed cut across bends`,
`#### Sheet Cut: Straight`, `#### Sheet Cut: on a lofted flange's sheet`,
`#### Sheet Cut: To Plane`), `sheet_punch`,
`sheet_bead` (with `#### Bead: free edges and holes`, `#### Bead: across bends`,
`#### Bead: refusals`), `sheet_perforate`, general `## Sheet Walls of cuts by other
features`.

### Sheet Cut from a sketch parallel to its face, on one face or two (mitcad#4772) (lines 5-66)
- JSON example with `second_stationary` → not kept verbatim; the field is in sheet_cut's table, the main example is the Cut across bends one; dropped: duplicate example (its fields all described)
- "A developed `sheet_cut` … took a sketch on the front or the back surface … only; … was refused" → dropped: history (the old limit); the current rule is in sheet_cut > developed cut ("any parallel plane")
- bullet "A sketch on any parallel plane" (planes, `sketch_parallel_map`, projection along the normal, same map, cut across bends, Flat Pattern/Unfold/Refold follow, not-parallel refusal message) → sheet_cut > Sheet Cut: a developed cut across bends; dropped: "and cut as before" (history wording)
- bullet "A second face" (`second_stationary` optional/saved only when set, projection, order, `bends_by_panel`, parallel to both, refusals same face / one plane / lofted / straight and plane modes, one-face warning) → sheet_cut table + "A second face"; "profiles that reach neither keep the old warning" → written as the warning's text (`the cut profiles do not reach the sheet material`); dropped: "old" (history)
- bullet "Unchanged": `sketch_surface_map` (Perforate, Bead, Punch on front/back surface only) → each entry's `sketch` field says front or back surface; Straight/To Plane without `second_stationary` → refusals; "cuts … imports make read and evaluate as before" → dropped: history; patterns and mirrors repeat whatever plane → sheet_cut > Patterns and mirrors; "an edit of the sketch's plane offset leaves such a cut as it was" → sheet_cut > developed ("moving the sketch's plane along the normal … leaves the cut as it is")
- Tests paragraph → sheet_cut > developed, Tests; dropped: nothing

### Punch (lines 693-801)
- "`sheet_punch` (mitcad#3121) places a form …; docs link" → sheet_punch intro; dropped: ticket number
- JSON example → sheet_punch (first example)
- Field table → sheet_punch table (merged with the component fields)
- "A form takes only its own sizes … refused (message) … measured on the side" → sheet_punch, paragraph after the table
- "The sheet keeps its thickness … (forms' geometry)" → sheet_punch "The built-in forms"; overlay record, rebuilt wherever the panel lies, Fold gives punch to the moving panel → "The sheet's state"; Flat Pattern forms, DXF `FORM`, no layer without forms → "The Flat Pattern"; handed off: pointer to flat_pattern and sheet_state (facts kept here)
- "Face names" → sheet_punch "Face names"
- "Refused, in words" → sheet_punch refusals list
- "Forms of the user's own … [link to mitcad#3265 section]" → merged; the linked section's text is in the same entry; dropped: ticket number in link
- Code/Tests → sheet_punch Code/Tests (merged with the component section's)

### Punch: forms of components and vertices as points (mitcad#3265) (lines 1374-1461)
- intro (component form, options as sizes, vertices) → sheet_punch intro; "Earlier definitions read and build as before: the new fields are optional and left out when not used" → "`tool`, `cutter`, `vertices` and `sketch` are left out of the saved definition when not used"; dropped: history wording
- JSON examples (two) → sheet_punch examples 2 and 3
- Field table (`form` component, `tool`, `cutter`, `vertices`, optional `sketch`) → sheet_punch table rows
- "A form of a component" (pressing, offset, frames, face names `inst<2k-1>`/`inst<2k>`, no sizes + message, follows options) → sheet_punch "A form of a component", face names in "Face names", message in refusals
- "The state keeps the form as …" (shape record, box, footprint, outline, mark 2.5 mm, `"form":"component"`) → "The sheet's state" and "The Flat Pattern"
- "The Flat Pattern on screen" → "The Flat Pattern" (last sentences)
- "Refused, in words" → sheet_punch refusals list (merged)
- Code/Tests (incl. app files, UI test) → sheet_punch Code/Tests; "Punch: Form From Component, its options, vertices as points" → "In the application" line

### Sheet Walls of Hole and Revolve cuts (mitcad#3377) (lines 1538-1591)
- intro + JSON (hole, revolve take `sheet_walls` like an Extrude cut; files) → general "Sheet Walls of cuts by other features"; "the field left out for designs saved before it" → "A cut without `sheet_walls` (… saved without the field)"; dropped: ticket numbers, "mitcad#3088" reference replaced by a link to the Extrude section
- bullet "The choice matters … simple hole … as before (mitcad#211)" → general, first bullet, with a link to `hole`; dropped: "as before", ticket number
- bullet `square`/`cutter` → general bullets; "Without the field: as before" → paragraph "A cut without `sheet_walls`" (square in bends, cutter's walls elsewhere, read from the 3729 section and solid-features' Extrude section); dropped: history wording
- bullet Revolve other operation refused; hole always cuts → general
- bullet "In a bend" → general "In a bend"; dropped: "now", "Before, a bend was cut from its front surface's loss only, …" (fixed-bug note; the rule kept: both surfaces' losses, no sliver left inside the cutter)
- Tests → general Tests; "now cut from the wider back surface's loss there" → kept without "now"; "saved before, no sheet" → "without the field no sheet"

### The warning of a cut saved before Sheet Walls (mitcad#3729) (lines 2156-2186)
- first paragraph (cut without `sheet_walls` warns, message, status warning, geometry square in bends / cutter's walls elsewhere) → general "A cut without `sheet_walls`"; dropped: "now", "saved before the choice … mitcad#3088" (history; written as "saved without the field")
- second paragraph (adapter reason in words, message, other features keep their own, a valid sheet warns nothing) → same paragraph
- Code/Tests → general Code/Tests ("the reported design" written as "a reported design"; the UI design kept)

### Straight sheet cut through all on both sides (mitcad#4697) (lines 2822-2862)
- intro + JSON (symmetric extent) → sheet_cut > Straight, example 2 and the `symmetric` bullet; dropped: "commands-2.md" mention (old file)
- bullet sweep ends (bounding box, quarter and 1 mm, at least 1 mm, overlay stores start/end) → Straight, first bullet and overlay paragraph
- bullet flip no difference, not shown/saved → `symmetric` bullet
- bullet "`through_all` and `distance` keep their one-sided sweep and their `flip`, so existing and imported cuts keep their results" → first bullet (one-sided, flip); dropped: "existing and imported cuts keep their results" (history)
- bullet pattern copies → Straight, third bullet
- Code/Tests → Straight Code/Tests

### Cut across bends (lines 3858-3927)
- JSON → sheet_cut main example
- first paragraph (removes material inside closed regions; several sketches; parallel planes; second face link; region key resolution link; holes, overlapping; open_bends; one trim operation; tangent-line contours; restore; `piece` numbers) → sheet_cut intro/table and "a developed cut across bends"; dropped: ticket numbers (mitcad#208, #209, #280), the in-file link to the 4772 section (its text is merged here)
- second paragraph (removed domains, `not a bend of this sheet`, pieces as bodies, ids, Flat Pattern item stays; refusals seam/not parallel/all material; warning) → "Pieces and removed domains" and "Refused"; messages taken from `cut.rs` (see contradictions-C)
- third paragraph (`straight` mode, extent, no stationary, re-derived, overlays, rebuild refusal, Unfold/Refold/Fold/Bend/Flat Pattern refused) → sheet_cut > Straight; dropped: ticket number (mitcad#242); the refusal narrowed to overlays without developed form (see contradictions-C)
- JSON straight → Straight example 1
- last paragraph (developed chart coordinates, `folded_embedding`) → handed off: sheet_state

### Perforate (lines 4755-4786)
- JSON → sheet_perforate
- first paragraph (diameter, pitch, grid kinds, developed cut with every bend open, stationary default, lower left corner, kept holes rule, margin default, outline profiles, clipping, outline start, open profile/outside refused, whole sheet without outline) → sheet_perforate table and paragraphs; margin measured from the hole's edge (code)
- second paragraph (generated curves `g<k>`, refusals pitch/margin/overlays/100000) → sheet_perforate; messages from code
- Tests → sheet_perforate Tests; dropped: ticket number (mitcad#1949)

### Bead (lines 5500-5630)
- intro (mitcad#2645) + docs link → sheet_bead intro; dropped: ticket number
- JSON, field table → sheet_bead
- "The sheet keeps its thickness …" (section geometry, overlay record, kept by Unfold/Refold/flange/rules, Flat Pattern `beads`, DXF `BEAD`) → sheet_bead body paragraphs; handed off: pointer to flat_pattern, sheet_state (facts kept here)
- "Face names" → sheet_bead "Face names" (the across-bends naming moved next to it)
- "Free edges, corners and Fold (mitcad#2682)" → "Bead: free edges and holes"; corners → body paragraph; Fold → body paragraph; dropped: ticket number
- "Across bends (mitcad#2748)" → "Bead: across bends"; naming of elements per face → "Face names"; dropped: ticket number
- "Refused, in words" → "Bead: refusals"
- Code/Tests → sheet_bead Code/Tests

### Sheet Cut to a plane (mitcad#2675) (lines 5631-5676)
- JSON → Sheet Cut: To Plane
- first paragraph (plane, panels, side, flip; takes no profiles…; other modes take no plane or panels) → To Plane and the sheet_cut refusals (messages from `check_plane` / `check`)
- second paragraph (one straight line, wall square, which surface, 0.342 mm, chart edit, sheet stays valid, plane edit moves cuts) → To Plane
- third paragraph ("The first scope is the free ends of planar panels" → "It trims only the free ends of planar panels"; refusals with face painted; warnings) → To Plane refusals with the full messages from `plane_trim.rs`; dropped: "first scope" wording (history-like)
- command/Code/Tests → To Plane Code/Tests

### Handoffs merged
- `handoff/B2-sheet_cut.md` (from "Folded sheet features", lines 3388-3391: a pattern of one straight `sheet_cut` cuts copies clear of seams at once, the rest one by one, same result) → sheet_cut > Sheet Cut: Straight, third bullet; dropped: nothing (B2 dropped the ticket number).
- `handoff/D-sheet_cut.md` (from "Lofted Flange: Sheet Cut, notches, Flange and Hem", lines 5439-5498: the two examples, the lofted flange as the fixed panel, empty `open_bends`, the facet rule and its message, straight sweep, the sheet follows the result, no overlay, a cut across a fold refused, code and tests) → new subsection sheet_cut > `#### Sheet Cut: on a lofted flange's sheet`, examples kept verbatim; linked to `sheet_lofted_flange` and its "Lofted Flange: holes, cuts and notches" subsection (present in part-D); the second-face refusal (already in "A second face") cross-referenced.
- `handoff/D-sheet_perforate.md` (from "Contour Flange, Convert to Sheet Metal and Perforate", lines 4367-4375: `add_feature`/`edit_feature`, parameters, preview, Undo, persistence; docs link to the implementation notes) → sheet_perforate intro; the docs anchor `implementation-notes-mitcad461` checked in `docs/sheet-metal.md:1354`.

### Other topics' fragments read (decisions in xref-C.md)
- holes-machine-elements.md "hole" (simple hole as a `sheet_cut` domain cut): keep (the hole's own behaviour); the Sheet Walls section links it.
- import-export.md ".ipt import" (cuts replay as `sheet_cut`): keep (the import's behaviour).
- solid-features.md "Body ids of a split's pieces" ("Sheet-metal cuts (`sheet_cut`) keep the geometric order"): keep (the pieces' rule; sheet_cut's entry states the geometric order itself).
- solid-features.md "Patterns and mirrors of parallel-sketch Sheet Cuts across bends (mitcad#4914)": move. Facts: patterns and mirrors of a developed `sheet_cut` (one or two faces) repeat it (`replay.rs` `repeat`, `rederive_change`, `across_bends` then planar charts, two-face copy, Straight tries `rederive_from` first), each copy removes what the original removed, mirror onto the other flange, valid sheet and Flat Pattern cutouts after reopen, the test `cli.sheet_cut_parallel_patterns` → sheet_cut > "Patterns and mirrors" and Tests; dropped: "Before, a copy was re-derived as a change of planar charts only … removed nothing" (fixed-bug note), "No command or field changed" (history), ticket numbers.
- dress-ups.md "Fillet and Chamfer on sheet corners away from bends" (lists `sheet_perforate` among the operations that keep rounded corners): keep (fillet's behaviour).
- solid-features.md "An Extrude cut's walls in sheet metal (mitcad#3088)" (not an owners.tsv row of ours, read for the Sheet Walls section): keep; linked from the general section. Its sentence "Sheet Cut to a plane's refusals of a face removed whole or a bend cut into now end by saying to turn Flip" is covered by the full messages in Sheet Cut: To Plane; the other topic's fork may drop it there.

# Group D: completeness

## Completeness check: group D (sheet_contour, sheet_contour_flange, sheet_contour_roll, contour_roll_join, sheet_lofted_flange)

Every block of the old sections D owns, in line order, and where it went.
"→ X" names the new heading (path below `## Feature definitions` or
`## Queries`). Handoff files: `handoff/D-sheet_cut.md`, `D-sheet_flange.md`,
`D-sheet_convert.md`, `D-sheet_perforate.md`.

### Contour Roll along a path (mitcad#5243) (lines 257-342)
- JSON (path example; axis + section_k_factor example) → sheet_contour_roll (axis example in the entry's top block) and sheet_contour_roll > Contour Roll: along a path (path example).
- "A `sheet_contour_roll` … whose section is carried along a path instead of turned about an axis, for a bent section (a U or L channel) rolled along a larger curve, and a K-factor across the section" → sheet_contour_roll (intro) and its `unroll` list; dropped: "(GitHub #1707)" (report number).
- List item `path` (sketch/curves, ordering, start on the profile's plane, square, tangent arcs, sharp corner message, lines/arcs roll, centre clearance message, side/radius as about an axis, reverse no effect, angle/gap/body refused) → sheet_contour_roll > Contour Roll: along a path; the "one of the two is required" messages → sheet_contour_roll (field list, "`axis` and `angle`, or `path`").
- List item `unroll` along a path (k_factor per arc, section_k_factor, developed_length shared, refused without arcs, neutral_radius refused + message) → sheet_contour_roll > Contour Roll: along a path.
- List item `unroll: "section_k_factor"` (also about an axis; 0 to 1, default 0.85; refused with another method; Rin + K (Rout - Rin); neutral radius outside the section via neutral_radius/developed_length) → sheet_contour_roll (`unroll` list).
- ¶ "The body is the kernel's sweep … constant binormal … faces `side(c…)#k`, `start`, `end` … one panel … chart … embedding `rolled` with `path` … informs `the blank is L mm long …`" → sheet_contour_roll > Contour Roll: along a path.
- ¶ "The Flat Pattern, `export_flat_pattern_dxf` and a drawing's flat pattern view show the blank … bends …" → sheet_contour_roll > Contour Roll: along a path (last paragraph).
- Code/Tests ¶ → sheet_contour_roll (merged Code/Tests at the entry's end): `sheet_contour_roll.rs` (`path`, `section_k_factor`, `RollUnroll::SectionKFactor`), `roll.rs` (`along_path`), `sheet_rolled.rs` (`RolledRun`), `flat.rs`; `roll_tests.rs` cases, `sheet_rolled.rs`, feature checks, `cli.sheet_contour_roll_path` with its contents.

### Contour Roll (mitcad#3126) (lines 519-605)
- JSON (two axis examples) → sheet_contour_roll (top block).
- ¶ "A rolled sheet made by turning an open profile … (Sheet Parts › Create › Contour Roll): a cylinder or cone segment, a ring … new sheet body `<feature>.b0` of the rules `rules` (… inline as for `sheet_face`, same undo step)" → sheet_contour_roll (intro).
- List item `curves` (lines and arcs, order, reference side, material right/left, corner = virtual sharp of a bend, `radius`, tangent arcs message, arc tighter than thickness message) → sheet_contour_roll (field list).
- List item `axis` (line of the same sketch, not a profile curve; would reach the axis message) → sheet_contour_roll.
- List item `angle` (0 < angle ≤ full turn; turns towards the front, `reverse` the back; full turn's seam `gap` default thickness at the neutral radius; gap on a smaller angle refused) → sheet_contour_roll. Added from code: the full-turn tolerance 1e-9 rad (`FULL_TURN`).
- List item `unroll` (k_factor default with its neutral line; developed_length incl. full turn formula; neutral_radius; method value required/refused; measured fold allowances refused as for curved Convert) → sheet_contour_roll (`unroll` list).
- ¶ "The body is the section … revolve … faces … chart … embedding `{"type": "rolled", …}` … chart curves g50–g53 … informs `rolled at a neutral radius …`" → sheet_contour_roll.
- ¶ "The Flat Pattern (`set_flat_pattern`, `flat_pattern`, `export_flat_pattern_dxf`) is the blank … bends … Other sheet metal features, and the sheet's re-derivation … refuse it in words (message)" → sheet_contour_roll (Flat Pattern paragraph); dropped: nothing (the message's "yet" is the code's text, see contradictions-D.md 4).
- Code/Tests ¶ → sheet_contour_roll (merged Code/Tests): `roll_tests.rs`, feature checks, `sheet_rolled.rs`, `cli.sheet_contour_roll` and its contents.

### Contour Flange on an edge (mitcad#3127) (lines 913-997)
- ¶ "GitHub mitcad/Mitcad#877: the walls and bends of a sketched cross-section added to an existing sheet … same body, sheet's rules … Without an edge … standalone `sheet_contour` … the Contour Flange command (Sheet Parts › Create, after Flange) makes either" → sheet_contour_flange (intro) and sheet_contour (intro); dropped: "GitHub mitcad/Mitcad#877" (report number), "mitcad#461" (ticket number).
- JSON → sheet_contour_flange (top block).
- List item `boundary` (straight, free; from `sheet_reference`) → sheet_contour_flange (`boundary`).
- List item `sketch` and `curves` (one open chain, any order, plane at right angles, starts on the edge within 0.001 mm on front or back corner line, surface carried through the bends, setbacks outer/inner, line k's wall, first bend's tangent line, Inside/Outside analogy) → sheet_contour_flange (`sketch` and `curves`).
- List item `extent` and its three forms; bend relief at an inner span end (or `relief`) → sheet_contour_flange (`extent`, `relief`). Added from code: offsets not negative, width above 0.
- List item `boundaries` (chain or loop, mitred as a flange's on several edges, `miter`, `corner_gap`, `corner_miters`, corner reliefs, each edge whole, every wall and bend mitred) → sheet_contour_flange > Contour Flange on an edge: chains and loops of edges; the old in-file links become `#sheet_flange` and the subsection itself.
- ¶ "The bends are the feature's bend slots … strip curves … walls … exactly as a flange's … A section of one line is a flange … Refused in words … (list)" → sheet_contour_flange (ids paragraph, refusals paragraph). Added from code: message texts of the chain refusal, the straight-edge refusal, the limits refusal; a line listed twice, a line no longer in its sketch, no length; same edge twice; contour roll's sheet.
- Code/Tests ¶ → sheet_contour_flange (merged Code/Tests): `sheet_contour_flange.rs`, `contour_flange.rs` (`bends::flange_section`), `contour_flange_tests.rs`, `sheet_contour_flange_tests.rs` (mock kernel cases; "the reported section" is written as "the section on one edge"), `cli.sheet_contour_flange` and `_reopen` with contents.

### Contour Roll joined to a sheet's edge (mitcad#3216) (lines 1235-1313)
- JSON (roll with `body`) → sheet_contour_roll > Contour Roll: joined to a sheet's edge; JSON (`contour_roll_join` query) → contour_roll_join.
- ¶ "A `sheet_contour_roll` … with `body` joins that sheet body … keeps its identifier and becomes one body with the roll" → sheet_contour_roll > Contour Roll: joined to a sheet's edge.
- List items Profile, Rules, The join, The sheet, Flat Pattern, Later features (all messages) → sheet_contour_roll > Contour Roll: joined to a sheet's edge (same six items).
- ¶ "The `contour_roll_join` query answers which sheet body … `{"body": "F3.b0"}` / `{"body": null}` … (a sheet of a contour roll or a lofted flange is not offered). The Contour Roll panel asks it when the profile is picked." → contour_roll_join (and a pointer sentence in the roll's joined subsection).
- Code/Tests ¶ → sheet_contour_roll (merged Code/Tests: `body`, the edge, the placement, `develop_joined`, `bends.rs` `add_roll_join`, `roll_tests.rs` join cases, two curves and a full turn refused when joined, `cli.sheet_contour_roll_join` and `_reopen` with contents); `document/flat_patterns.rs` (the query) → contour_roll_join.

### Contour Flange's options (mitcad#3317) (lines 1314-1373)
- ¶ "The standalone contour flange (`sheet_contour`) takes these fields beside its `width`, `side`, `reverse` and `radius`" → sheet_contour (fields table).
- JSON (center, width2, new_component) → sheet_contour (top block).
- List item `side` (right default, left, center; built from lines moved half the thickness to the left; bends, setbacks and Flat Pattern of that surface; refused: line too short for moved corners, lines turning back) → sheet_contour (table `side`, "Centred" item, refusals).
- List item `width2` (Two Sides; against `width`'s way, `reverse` turns both; 0 or more) → sheet_contour (table).
- List item `symmetric` (whole width split evenly; not with `width2`) → sheet_contour (table; message from code in refusals).
- List item several chains (lines joined in order; a line touching none starts a further chain; `<feature>.b<k>`; slots from 1000k; curve numbers; refused: touching elsewhere than at its end, chains that meet, > 1000 chains, > 999 lines) → sheet_contour ("Several chains", table `curves`, refusals).
- List item `new_component` (new component in the feature's own, as Extrude's; rules and sketch stay; sheet states move, keep naming the rules; a Flange/Hem/other sheet feature on such a body added in the new component, app activates it; fails in the feature's own component) → sheet_contour ("New Component"); handed off: sheet_flange (one sentence, `handoff/D-sheet_flange.md`); dropped: "(mitcad#3430)" (ticket number).
- List item `radius` (this feature only; rules keep theirs) → sheet_contour (table `radius`).
- ¶ "A definition without these fields is the sheet it was: right, one way, one chain, feature's component. A contour roll takes `side` `right` or `left` only; `center` refused there." → sheet_contour ("A definition without …", written as a rule) and sheet_contour_roll (`curves`, with the code's message).
- ¶ "The Contour Flange command offers them without an edge (app/COMMANDS.md, "Contour Flange's options"). Tests: …" → sheet_contour (application paragraph with a link to app/COMMANDS.md, and Tests); dropped: "mitcad#3430" twice (ticket numbers).

### Contour Flange along chains and loops of edges (mitcad#3380) (lines 1592-1667)
- ¶ "Follows [Contour Flange on an edge] … several lines runs along all its edges … mitred at each corner, takes Flange's per-corner options" → sheet_contour_flange > Contour Flange on an edge: chains and loops of edges (intro paragraph).
- JSON → same subsection.
- List items: drawn on the first edge; Mitred at every corner; Miter and shape per corner; Ids; Refused in words (message) → same subsection, same items. Added from code: the default miter `bisect`, corner gap not negative, the corner-miter message text, the `extent` refusal (contradictions-D.md 1).
- Code ¶ (`flange_edges.rs` functions, `contour_flange.rs`, `sheet_contour_flange.rs` `corner_miters`) and Tests ¶ (`flange_edges_tests.rs`, `sheet_contour_flange_tests.rs`, `cli.sheet_contour_flange_edges` with contents) → sheet_contour_flange (merged Code/Tests).

### Contour Flange, Convert to Sheet Metal and Perforate (lines 4367-4375)
- ¶ "Three sheet features of mitcad#461, with `add_feature` and `edit_feature`, ordinary parameters, preview, Undo and persistence. Contour Flange and Convert to Sheet Metal take their rules as a Face does … The geometry … docs/sheet-metal.md" → sheet_contour (intro); handed off: sheet_convert (`handoff/D-sheet_convert.md`), sheet_perforate (`handoff/D-sheet_perforate.md`); dropped: "of mitcad#461" (ticket number).

### Contour Flange (lines 4376-4401)
- JSON → sheet_contour (top block).
- ¶ "`curves` are sketch lines joined end to end … chain is the sheet's surface … `side` … `width` … `reverse` … corner = bend of `radius` (default the rules') … body `<feature>.b0`, panel/bend slots and curves … Refused: … A centred wall, Two Sides … [Contour Flange's options]" → sheet_contour (table, slot paragraph, refusals; the old link is now in the same entry).
- ¶ "The Contour Flange command makes it when no edge is picked; on an edge … `sheet_contour_flange` … mitcad#3127" → sheet_contour (intro); dropped: "mitcad#3127" (ticket number).

### Lofted Flange (mitcad#2512) (lines 5279-5345)
- ¶ "A sheet-metal transition made directly as sheet between two sketch profiles (ducts, hoods, hoppers), add_feature/edit_feature, … rules uid or inline … docs/sheet-metal.md" → sheet_lofted_flange (intro).
- JSON → sheet_lofted_flange (top block).
- List items `profiles`, `method`, `seam`/`gap`, the body (chart, faces, `sheet_state` lofted embedding), the Flat Pattern (outline, bends, facet_lines, DXF layers, drawing view), Refused in words → sheet_lofted_flange (same items). The last item's "Holes and cuts … follow mitcad#2560 below; Sheet Cut, notches, Flange and Hem mitcad#2575; other sheet metal features on its sheet are refused in words" → sheet_lofted_flange (paragraph "Its sheet takes …" with the code's full message, and the subsections); dropped: the ticket numbers (contradictions-D.md 2).
- Code/Tests ¶ (`sheet_lofted.rs`, `lofted.rs`, `lofted_geometry.rs`; `lofted_tests.rs`, `cli.sheet_lofted_flange`, UI test with Windows and macOS twins) → sheet_lofted_flange (merged Code/Tests).

### Lofted Flange: holes, bends and the approximate development (mitcad#2560) (lines 5346-5400)
- JSON (`bends`; die formed triangulated) → sheet_lofted_flange (top block).
- List item Holes and cuts (walls laid into the chart, exact on a facet, spline elsewhere, `regions`, refusals with messages, a cut reaching the edge is a notch, `flat_point` maps a point) → sheet_lofted_flange > Lofted Flange: holes, cuts and notches (Holes and cuts; notch rule in Notches); dropped: "(mitcad#2575 below)" (ticket number).
- List item `bends` (rules' bend_radius, setback R tan(θ/2), R of front/back, ends on the profiles' planes, K-factor flat, Flat Pattern bends fields, radius 0 sharp, corner relief where folds meet in a point, refusals; two arcs beside the seam cut at one angle) → sheet_lofted_flange > Lofted Flange: bends between facets (`bends`); dropped: "(mitcad#2576, below)" (ticket number); the "is then cut" ordering wording dropped.
- List item `development` (exact default; triangulated ruled surface between equal shares; bands; solid the thickness behind; triangulation `triangles` default 64, 2 to 4000; message of the approximation; triangulated pattern as Convert's, sheet features refuse it; exact profiles made exactly with a remark; refusals) → sheet_lofted_flange > Lofted Flange: the approximate development; "mitcad#2442's triangulation" written as "the triangulation of Convert to Sheet Metal" with a link to sheet_convert; dropped: "mitcad#2442" (ticket number).
- Tests ¶ (`lofted_tests.rs` cases, `cli.sheet_lofted_flange_cuts_bends`) → sheet_lofted_flange (merged Code/Tests).

### Lofted Flange: corner reliefs where bends meet in a point (mitcad#2576) (lines 5401-5438)
- JSON (`relief`) → sheet_lofted_flange (top block).
- List items Where, The cut, `relief` (default the rules' `corner_relief.width`, refusals with messages), Blank and body → sheet_lofted_flange > Lofted Flange: bends between facets (three items: "Corner reliefs where bends meet in a point", "`relief`", "Blank and body"); dropped: "as before" in the volume sentence (history wording).
- Tests ¶ (120 x 80 rectangle to radius 30 circle cases; `cli.sheet_lofted_flange_cuts_bends`) → sheet_lofted_flange (merged Code/Tests).

### Lofted Flange: Sheet Cut, notches, Flange and Hem (mitcad#2575) (lines 5439-5498)
- JSON: the two `sheet_cut` examples → handed off: sheet_cut; the `sheet_flange` example → handed off: sheet_flange.
- List item Notches (chains of the walls' front edges, closed along the chart's boundary, earlier cuts' edges kept, refusals with messages) → sheet_lofted_flange > Lofted Flange: holes, cuts and notches (Notches).
- List item Sheet Cut on a lofted flange's sheet (stationary/straight, open_bends empty, developed on a flat facet with message, straight sweep, follows result, refused never overlay, across a fold refused) → handed off: sheet_cut; summary sentence and link → sheet_lofted_flange ("Its sheet takes …").
- List item Flange and Hem (edge on one flat facet, g<1400000+>, chart laid in the facet's plane, setback/reliefs on the facet, `position: edge` or offsets, strip and wedge joined, Flat Pattern lays each flange beside its facet; refusals; other sheet features refused with message) → handed off: sheet_flange; the "fixed panel other than the lofted flange" rule also → sheet_lofted_flange (Flat Pattern item); the refusal of other sheet features → sheet_lofted_flange ("Its sheet takes …", message from the code).
- Code/Tests ¶ (`lofted_cut.rs`, `lofted_flange.rs`, `lofted::developed`; `lofted_cut_tests.rs`, `lofted_flange_tests.rs`, `cli.sheet_lofted_flange_sheet_features` with contents) → sheet_lofted_flange (merged Code/Tests), and the cut/flange parts also in the handoffs.

### Other-topic fragments
None for group D names (see xref-D.md).

## Handoffs merged (round 2)

### handoff/B1-sheet_contour_flange.md
- "Sizes in the view" (from "A flange's sizes in the view", lines 2058-2061, 2067) → sheet_contour_flange ("Sizes in the view" paragraph), merged with B2's text of the same facts.
- "Several edges" (from "A flange on edges that do not meet", lines 2548-2560, and "A flange on several edges", lines 3675-3676: groups need not meet, more than two edges at a corner and edges leaving a corner the same way refused) → sheet_contour_flange > Contour Flange on an edge: chains and loops of edges (intro paragraph; message text from the code, `flange_edges.rs:564`); contradictions-D.md 6.
- Pieces of a partially covered edge (`piece`, `at`) and the panel keeping its loaded boundaries on an edit (from "Pieces of one edge beside a partial flange", lines 2095-2101, 2135-2138) → sheet_contour_flange (paragraph after the ids).
- The panel's words per refused pick (from "A flange on edges that do not meet", lines 2568-2571; `flangeEdgeRefusal`) → sheet_contour_flange (paragraph before the refusals).

### handoff/B2-sheet_contour_flange.md
- `relief` takes `slit` (Tear) and the `edit_feature` example (from "Tear bend relief, and Contour Flange's sizes in the view", lines 2464-2475) → sheet_contour_flange (`relief` item, with the example).
- "Sizes in the view" (lines 2521-2527: start/end with Offsets from the Ends, relief width and depth of the first bend's relief, its own or the rules', none for a Tear; no angle or length; the panel draws them as Flange's) → sheet_contour_flange ("Sizes in the view").
- Code/Tests (`folded/flange_sizes.rs`, `folded/contour_flange.rs`; `flange_sizes_tests.rs`, the UI test of the reported contour sizes) → sheet_contour_flange (merged Code/Tests).

# Group E: completeness

## Group E: unfold and flat pattern

New headings: `## Flat Pattern` (### Flat Pattern items, ### Seen From and the
drawing's frame, ### Showing the Flat Pattern, ### Bend Order, ### Bend notes and
bend tables on drawings, ### DXF export, ### Bend table export); features
`### sheet_unfold`, `### sheet_refold`; commands `### set_flat_pattern`,
`### remove_flat_pattern`, `### set_bend_order`; queries `### flat_pattern`,
`### flat_point`, `### bend_table`, `### sheet_bend_table`.

### A Flat Pattern seen from the side Seen From names (mitcad#4967) (lines 113-176)
- ¶ "A Flat Pattern's `reference_side` (Seen From) names the material surface…" → Flat Pattern > Seen From and the drawing's frame (surface, outside view, frame on surface, normal away, outline/bend lines/forms/views drawn along it, either panel fixed same way round, up bends rise to the eye, a Face's front seen from below / back as drawn); flat_pattern (frame normal away from material); dropped: "Before, the frame was the fixed panel's front frame … mirror image … bend notes said DOWN" (history; the rule for old items is kept in the next ¶), "Now" (history word).
- ¶ "The Flat Pattern item keeps `seen_side: true`…" → Seen From and the drawing's frame (old items keep frame; which set_flat_pattern calls set it; views mirrored and carried in the same undo step; front-to-back turn mirrors twice; body without item takes seen_side) + Flat Pattern items table (`seen_side`) + set_flat_pattern (frame change, carried); dropped: "mitcad#4827" (ticket number; the section link kept as a link to drawing-views.md).
- ¶ "Cut sheets' and die lines' marks (`MarkFrame`)…" → Seen From and the drawing's frame; dropped: "a back side's marks were mirrored twice before" (fixed-bug note).
- ¶ "A Flat Pattern view has no views projected or cut from it…" → Seen From and the drawing's frame (rule and message); dropped: "since mitcad#2280" (ticket number, history).
- ¶ "Code: … Tests: …" → Seen From and the drawing's frame, Code/Tests; dropped: "a half turn now" → "a half turn" (history word), "an item saved before" → "an item without `seen_side`".

### Bend tables and unfold equations (mitcad#3122) (lines 399-518)
- ¶ "Two more allowance methods of `sheet_rules`…" → handed off: sheet_rules (methods, effective K, what follows); sheet_bodies (`allowance` naming, browser rules row); `export_bend_table` k_factor/allowance_mm columns also → Flat Pattern > Bend table export.
- code block (allowance JSON examples) → handed off: sheet_rules.
- ¶ "**Bend table.** `rows` hold plain numbers…" → handed off: sheet_rules.
- ¶ + list "A command may give, in place of `rows`: preset / csv" → handed off: sheet_rules.
- ¶ "The rows are checked when the command runs…" → handed off: sheet_rules.
- ¶ "**Unfold equation.**…" → handed off: sheet_rules.
- ### `sheet_bend_table` query: ¶ "`{"query":"sheet_bend_table"}` (MCP read-only) lists the shipped tables…" → sheet_bend_table (arguments, presets list, settled table).
- code block (query and answer) → sheet_bend_table (verbatim).
- ¶ "Rules of another method are refused…" → sheet_bend_table.
- ### In the application: ¶ "Sheet Rules … offer **Bend Table** and **Equation**…" → handed off: sheet_rules.
- ¶ "Code: … Tests: …" → sheet_bend_table (`sheet_bend_allowances.rs`, the query's test file); the rest handed off: sheet_rules.

### Bend Order (mitcad#3124) (lines 998-1074)
- ¶ "The order a press brake makes a sheet's bends in…" → Flat Pattern > Bend Order; `bend_order` file field → Flat Pattern items table; Code → Bend Order.
- list item "**Automatic order**" → Bend Order.
- list item "**A set order**" → Bend Order.
- list item "**`set_bend_order`**" (example, semantics, undo labels, answer, refusals, MCP model command) → set_bend_order (verbatim example kept).
- list item "**The `flat_pattern` query** … `bend_order`" → flat_pattern (`bend_order`, `settings`).
- list item "**The `bend_table` query**" → bend_table (arguments, answer, order column); export rows in bend order with `order` last → Flat Pattern > Bend table export; dropped: "(commands-2.md, "Bend table export")" (old file citation; replaced by an in-file link).
- list item "**Drawings**" (bend notes numbers, `drawing` query `bend_lines`, the `bend_table` table annotation, columns, sort, title, refusals, its drawing entry, code) → Flat Pattern > Bend notes and bend tables on drawings.
- list item "**Unchanged**: the order is not part of the Flat Pattern's evaluation…" → Flat Pattern items (fingerprint leaves `shown` and `bend_order` out; same blank, lines and DXF with any order); dropped: the word "Unchanged" (history).
- ¶ "Tests: …" → Bend Order, Tests.

### Bend Order on a Flat Pattern shown in the view (mitcad#3379) (lines 1524-1537)
- ¶ "The `flat_pattern` query's `bend_order` … adds `automatic`…" → flat_pattern (`automatic`, also while an order is set, empty without bends); the Bend Order panel numbering with *Automatic Order* checked → Bend Order (application ¶); dropped: "Nothing else changes: `set_bend_order` and the order kept are as before" (history); Code (`flat_pattern_json`) → flat_pattern; Tests (no-bend sheet, the bracket's automatic F5, F7, F4, F6 beside set order F6, F4, F5, F7, UI test) → Bend Order Tests / application ¶.

### Unfold and Refold of a curved sheet panel (mitcad#3393) (lines 1977-2028)
- ¶ "`sheet_unfold` … also takes an empty `bends`…" → sheet_unfold (fields table, curved panel ¶, link to sheet_convert); dropped: "also" framing, "mitcad#2435" (ticket number).
- code block (unfold/refold examples) → sheet_unfold (unfold example), sheet_refold (refold without bends).
- list item "**Laid flat.**" → sheet_unfold (curved panel ¶); `sheet_state.opened_panels` → sheet_unfold (mention + link) and handed off: sheet_state.
- list item "**On the flat.**" → sheet_unfold (curved panel ¶).
- list item "**Refold.**" → sheet_refold (curved panel ¶; never restores an old shape; same correspondence after edits, undo, redo, reopening).
- list item "**Refused in words**" → Unfold refusals → sheet_unfold (full message from develop.rs:1006); Refold refusals → sheet_refold (full message from develop.rs:1169); "a face no longer the sheet's one face" → "a face that is not the sheet's one face any more".
- list item "**Unchanged**: Unfold and Refold of bends, Flat Patterns and their DXF, the rules' allowances." → dropped (history; no rule).
- ¶ "Code: … Tests: …" → sheet_unfold Code/Tests (unfold, laid_flat), sheet_refold Code (refold, folded_back) with tests by link.

### Sheet Unfold, Refold and Flat Pattern (lines 3810-3857)
- ¶ "`sheet_unfold` and `sheet_refold` are timeline features of a valid native sheet…" → sheet_unfold intro (identities kept, later features and Refold on the same material); dropped: "(mitcad#208)" (ticket number).
- code block (unfold example) → sheet_unfold (verbatim).
- ¶ "`stationary` is a planar panel that stays fixed; `bends` is an explicit nonempty set…" → sheet_unfold (fields table, Opening bends ¶: unselected bends, graph traversal, coplanar panels meeting along a curve, neutral strip, refusals, overlap rule, collisions); "explicit nonempty" resolved per code (contradiction 1); dropped: "mitcad#3393", "mitcad#1942" (ticket numbers); "no longer matches" → "does not match"; "a bend selected twice" added from code (`distinct`, sheet_unfold.rs:69).
- code block (refold example) → sheet_refold (verbatim).
- ¶ "`unfold` is an earlier `sheet_unfold` of the same body…" → sheet_refold (fields table, Bends ¶: other Unfold's or not-open bend refused, held panel, rebuild from bend's own radius/angle/K/parity, never restores old shape); `sheet_state.opened` → sheet_unfold (mention + link) and handed off: sheet_state; nested/partial operations as ordinary timeline features → sheet_unfold (last ¶). "one already folded" phrased as "one not open" (code message `… is not open; Refold cannot close it again`, develop.rs:1194).

### Flat Pattern (lines 4079-4180)
- ¶ "A Flat Pattern is a derived document item…" → Flat Pattern > Flat Pattern items.
- code block (set_flat_pattern / remove_flat_pattern) → set_flat_pattern (first line, verbatim), remove_flat_pattern (second line).
- ¶ "`set_flat_pattern` creates or changes the item…" → set_flat_pattern (omitted fields, new item defaults, refusals, first-panel rule, undo steps), remove_flat_pattern (one undo step), Flat Pattern items (first-panel rule for evaluation); dropped: "mitcad#3407" (ticket number).
- ¶ "Paste New and inserting a copy of a design (mitcad#125)…" → Flat Pattern items; dropped: "mitcad#125".
- code block (flat_pattern query) → flat_pattern (verbatim).
- ¶ "Every bend is developed while the fixed panel stays…" (drawing in chart coordinates; back mirrored; seen from outside; the valid answer's fields; status unavailable/invalid/blocked; diagnostics in words with the four kinds of message; browser row; `causes`; other diagnostics in words; `details`; omitting body lists every item; reuse of evaluations) → flat_pattern (answer fields, statuses, diagnostics list, causes, details, omitting body), Flat Pattern > Seen From and the drawing's frame (chart coordinates, mirroring rule per code: contradiction 2), Flat Pattern items (reuse of evaluation, browser row); dropped: "(mitcad#4967, "A Flat Pattern seen from the side Seen From names" in `commands.md`)" (ticket number and old file citation, replaced by an in-file link), "mitcad#1636", "mitcad#3407", "mitcad#3560", "mitcad#1639" (ticket numbers), "no longer sheet metal" kept only inside quoted messages (code's text).
- code block (flat_point queries) → flat_point (verbatim).
- ¶ "`flat_point` maps a drawing position to the body…" → flat_point; "Both queries are available through MCP's read-only query interface" → flat_pattern and flat_point ("An MCP read-only query"); dropped: "(mitcad#210)" (ticket number).

### Sheet-metal command UI and Flat Pattern DXF > Showing the Flat Pattern (lines 4274-4283)
- ¶ "`set_flat_pattern` takes `shown` (default: as before, false for a new item)…" → set_flat_pattern (`shown` argument, new item not shown, undo labels), Flat Pattern items table (`flat_patterns[].shown`, display choice, not in fingerprint), Showing the Flat Pattern (`analysis_shape`, coordinates, null when not valid, undo labels, evaluates nothing again); "as before" rephrased as "Omitted fields keep their previous values".

### DXF export (lines 4285-4336)
- code block (export_flat_pattern_dxf) → DXF export (verbatim).
- ¶ "Writes the body's (uid or name) Flat Pattern to a `.dxf` file…" → DXF export (settings, reference_side for this file, only valid written, refusal names the body, agents' detail, drawing from evaluated outline, joined pieces, exact curves); the Flat Pattern's own refusals (`Bracket has no Flat Pattern`, `the chosen fixed panel is not a panel of Bracket`) → remove_flat_pattern, set_flat_pattern; dropped: "(mitcad#1639, the rule of mitcad#1327)" (ticket numbers).
- table (layers) → DXF export (verbatim).
- ¶ "With `folds` (mitcad#2442)… All four (five) layers…" → DXF export (folds lines, link to sheet_convert instead of the old in-file anchor, layers declared, frame coordinates per the Seen From rule, units, `$INSUNITS`/`$MEASUREMENT`, version, answer fields, CLI, MCP `model_export`); MCP classes of `sheet_reference`, `sheet_seam`, `sheet_bodies` and the sheet feature types → handed off: sheet_bodies (A); `set_flat_pattern`/`remove_flat_pattern` MCP model commands → their entries; dropped: "mitcad#2442", "mitcad#1408" (ticket numbers; the DXF units link to import-export.md kept as it is); "All four (five) layers" → "All the layers".

### Bend table export (lines 4338-4366)
- code block (export_bend_table) → Bend table export (verbatim).
- ¶ "Writes a UTF-8 CSV or JSON file…" → Bend table export.
- ¶ "Each centre-line piece is a row…" → Bend table export (rows, split bends, columns with `order` last, units, JSON/CSV ids, quoting, result, file IO); dropped: "Since mitcad#3124" (history, ticket number), "(commands.md, "Bend Order")" (old file citation, replaced by an in-file link).

### Fragments in other topic files (E's names)
- drawing-views.md "A Flat Pattern view turned to its other side (mitcad#4781)" (`set_flat_pattern`): describes the Flat Pattern view's mirroring on a Seen From change and the carried annotations; keep (drawing views). Facts about set_flat_pattern itself (Show Flat Pattern carries nothing; another fixed panel carries; one undo step `Edit Flat Pattern`) are already in set_flat_pattern / Seen From from the sheet-metal fragments.
- drawing-views.md "What is drawn in a Flat Pattern view follows its blank (mitcad#4827)" (`set_flat_pattern`): drawing views' behaviour; keep. The fact "the x axis setting has one value, `panel_x`" agrees with code (`FlatXAxis`, flat.rs:27) and is in the Flat Pattern items table.
- drawing-views.md "Drawing picks on edges and faces stored as splines (mitcad#3178)" (`flat_pattern`): a test's clicks worked out from `edges` and `flat_pattern` answers; keep (mention only).
- drawing-views.md "Snap to Grid on a drawing's sheets (mitcad#4137)" (`bend_table`): the table annotation snapped to the grid; keep (mention only).
- drawing-views.md "A Flat Pattern view's Flip (mitcad#4696)" (`flat_pattern`, `bend_table`): view Flip; keep (mentions only; "nothing else changes" list belongs there).
- drawing-views.md "Flat Pattern views (mitcad#2280)" (`flat_pattern`): the `drawing` query's `flat_pattern` entry of a view; keep (drawing views own it).
- dress-ups.md "Fillet and Chamfer on sheet corners away from bends (mitcad#3456)" (`sheet_unfold`, `sheet_refold`, `flat_pattern`, `bend_table`): fillet and chamfer behaviour, lists our names as consumers; keep.
- manufacturing.md "Tears on the cut sheet and in Flat Pattern views (mitcad#4188)" (`flat_pattern`): the `drawing` query's view entry `tears`; keep (not the flat_pattern query).

### Handoffs merged
- B1-flat_pattern.md (import fallback's note in the Flat Pattern; "Lips at Diagonal corners …" lines 1927-1945) → flat_pattern, "Other answers" list, import's-fallback item (note text, first item's reason, first sentence, full message, without a note points to the note, a sheet feature's refusal on such a body is its own) + Code/Tests (`refusal_noted`, `stood_in_reason`, `FeatureWords::noted`, `current`, `fingerprint`, `flat_feature_note`, `refusal_tests`).
- B2-flat_pattern.md ("Tear bend relief" lines 2494-2503; "Fold lines ending on relief notches" line 2907) → flat_pattern (`tears` `{start, end, length}`, the notch kept in outline and area, a fold's blank less the slits' Tear clearance; field names checked against `FlatTear`, `core/model/src/sheet/flat.rs:113`) and Flat Pattern > DXF export (contour closed across the notch, slit on the cut layer, cut sheet and views link) + Code/Tests (`flat_tears.rs`, `flat_dxf.rs`, `flat_tears_tests.rs`).
- C-flat_pattern.md (Punch, Punch: forms…, Bead) → flat_pattern (`forms`, `beads` named with their fields, links to #sheet_punch and #sheet_bead), DXF export (`FORM`, `BEAD` layers), Showing the Flat Pattern (forms shown on the viewed surface).
- F-flat_pattern.md (Kerf bends; Output layers; Marks, profile layers …) → flat_pattern (`bends[].slits`, link #kerf-bends-living-hinges), DXF export (kerf slits on `CUT_INNER`; profile layers with link #output-layers; die line export link #die-lines).
- G-flat_pattern.md (Approximate development by triangulation; Holes, faces cut out … fans; Fans in the CLI fixture …) → flat_pattern (`approximation` with its fields; two fans' blanks, `area` and `volume`), DXF export (`"folds": true` lines on `BEND_UP`/`BEND_DOWN`).
- G-flat_point.md (Approximate development by triangulation lines 4534-4539) → flat_point (refusal on a triangulated sheet; full message from `core/model/src/sheet/flat.rs:1095`).

# Group F: completeness

## Completeness check, group F (old lines 4787-5278)

New headings: `## Sheet process profiles` (general) with `### Allowance
methods`, `### A fold's own allowance`, `### Output layers`, `### Kerf bends
(living hinges)`, `### Die lines`, `### Marks and profile layers`, `### Kerf
compensation of cut sheets`; features `### finger_joint`, `### t_nut_slot`,
`### flat_pack`; commands `### add_flat_pack`, `### add_standard_box`,
`### edit_standard_box`, `### add_glue_flap`, `### nest_cut_sheet`; query
`### sheet_process`.

### Sheet process profiles (mitcad#1939) (lines 4787-4823)

- "A sheet part's process profile says …" → Sheet process profiles (intro); dropped: ticket number in heading.
- List metal / board / laser_sheet → Sheet process profiles (list); laser sheet's "do not fold in the fold engine" added from `SheetProcess::folds` (process.rs).
- JSON example (sheet_rules with process board, crease_table) → Sheet process profiles (kept verbatim).
- "`process` is metal, board or laser_sheet; left out … Board is never guessed …" → Sheet process profiles (field table, `process`); handed off: sheet_rules (field line).
- "`kerf` (mm, at least 0, default 0) … kerf bend's slits take it as their width" → field table `kerf`, Kerf compensation of cut sheets; handed off: sheet_rules.
- "`flute` names the board's flute" → field table `flute`; handed off: sheet_rules.

### Allowance methods (lines 4824-4864)

- "Every method gives a fold an effective K-factor …" → Allowance methods (intro).
- k_factor, bend_allowance, bend_deduction (nearly sharp crease, refusal "the measured fold gives no bend allowance: …") → Allowance methods (list).
- crease_table (rows, matching, inner/outer, refusals, message) → Allowance methods (list).
- kerf_bend → Allowance methods (list) with link to Kerf bends.
- bend_table / equation "(mitcad#3122) … [Bend tables and unfold equations] (#bend-tables-and-unfold-equations-mitcad3122)" → Allowance methods (list), link rewritten to `#sheet_bend_table`; dropped: ticket number.
- "Rule slots are …" → Allowance methods (last paragraph); handed off: sheet_rules.

### A fold's own allowance (lines 4866-4877)

- "`sheet_flange`, `sheet_bend` and `sheet_fold` take `allowance` … crease_table without rows …" → A fold's own allowance; handed off: sheet_flange, sheet_fold, sheet_bend (field line).
- JSON example (sheet_fold with crease_table direction along) → A fold's own allowance (verbatim).

### Commands by profile (lines 4879-4902)

- "`{"query":"sheet_process"}` (optional component …) gives the profile …" → sheet_process (intro; "suppressed rules left out" added from `sheet_process_json`).
- JSON answer example → sheet_process (example; `boards` added, from code).
- "`source` is rules, material or default. Without sheet rules every command is available. The reason is in words … Filtered: …" → sheet_process (list).
- "`sheet_bodies` adds `allowance`, `process` and `kerf` …; `k_factor` is null …" → handed off: sheet_bodies; sheet_process links to it.

### Output layers (lines 4903-4909)

- "A profile writes each meaning on its preset's layer …" → Output layers (as a table); handed off (link note): flat_pattern.

### Finger Joint (lines 4911-4952)

- JSON example → finger_joint (verbatim).
- "Laser-sheet plates that meet at an edge … (finger_joint.rs)" → finger_joint (intro).
- "Plates whose faces lie along the component's axes are planned exactly … at any other angle from their slabs … third plate's overlap …" → finger_joint, "Where plates meet" (second paragraph).
- "Plates at an angle that only touch …" → finger_joint, "Where plates meet".
- "Plates that neither overlap nor touch are refused ('the plates do not meet: …')" → finger_joint, Refused.
- "Two plates meet where their boxes overlap … or touch … The joint's region …" → finger_joint, "Where plates meet" (first paragraph).
- "Its length is divided into fingers of finger_width (default 2.5 × thickness): the odd count nearest … or count" → field table (`finger_width`, `count`) and Fingers.
- "The first plate in bodies (the second with flip) … end_margin …" → field table (`flip`, `end_margin`) and Fingers.
- "Each plate's fingers keep their size … clearance (default 0.1 mm) …" → field table `clearance` and Fingers.
- "Touching plates: the end's plate grows …" → Fingers.
- "With more than two bodies every pair … where three plates meet …" → field table `bodies` and Fingers.
- "Both bodies keep their ids." → Fingers.
- "Refused in words: fewer than two plates, 'the two plates do not meet: …', a count …, 'the fingers … too narrow …', a plate its slots cut apart." → Refused.
- "Slots are finger_width, count, clearance and end_margin (the count unitless)." → finger_joint (after the table).
- "Volumes with OCCT: cli.sheet_laser_joints." → finger_joint, Tests.
- Added: offered for laser sheet only (from Commands by profile / `PROCESS_COMMANDS`).

### T-Nut Slot (lines 4954-4974)

- JSON example → t_nut_slot (verbatim).
- "The screw-and-nut joint of laser sheet … (features/t_nut_slot.rs): a slot …, a pocket …, in mating_body …" → t_nut_slot (intro and list).
- "The face's axes are Mortise and Tenon's … count slots (default 1) …" → t_nut_slot.
- "Refused in words: …" → t_nut_slot, Refused.

### Cut sheets: kerf compensation and nesting (lines 4976-4998)

- "`add_cut_sheet` and `edit_cut_sheet` take `kerf` (mm, 0 to 10 …); export_cut_sheet moves each loop's path … (mitcad#2570) …" → Kerf compensation of cut sheets; dropped: ticket number.
- JSON example nest_cut_sheet → nest_cut_sheet (verbatim).
- "`nest_cut_sheet` (and `add_cut_sheet` with nest) places every part … gap (default 5 mm) … Parts that do not fit on the sheet are warned about as before. One undo step …" → nest_cut_sheet; dropped: "as before" (history); added from code: a part whose outline cannot be worked out keeps its place, the negative-gap refusal, the answer (`drawing`, `warnings`).

### Kerf bends (living hinges) (lines 5000-5028)

- JSON example → Kerf bends (verbatim).
- "A kerf bend is laser sheet's one bend … K 0.5 …" → Kerf bends (intro).
- "Its radius is at least the lattice's least … refused in words (…)" → Kerf bends, Radius.
- "`w` is the lattice's slit_width, else the rules' kerf; without either the bend is refused." → Kerf bends, Slit width.
- "The bend's record carries the lattice (`lattice` of the sheet_state's bend), and its Flat Pattern bend (`bends[].slits`) … pieces shorter than the gap left out." → Kerf bends, The slits; handed off: sheet_state (lattice), flat_pattern (slits).
- "The Flat Pattern DXF writes the slits on the inner cut layer." → Kerf bends, The slits.
- "OCCT: cli.sheet_kerf_bend." → Kerf bends, Tests.

### Flat Pack (lines 5030-5057)

- add_flat_pack JSON example → add_flat_pack (verbatim).
- "`add_flat_pack` turns a box solid into the six plates … one undo step 'Flat Pack'; refused, it leaves nothing (mitcad#2527)." → add_flat_pack; dropped: ticket number.
- "The answer has the feature's uid, bodies, drawing, warnings. width, height and kerf are the cut sheet's." → add_flat_pack (with the schema's kerf range 0 to 10 and required body, thickness).
- flat_pack JSON example → flat_pack (verbatim).
- "The body must be a rectangular block … 'Flat Pack takes a box: …' … inside … plates bottom, top … finger_width default … clearance … A side not longer than twice the thickness is refused. OCCT: cli.sheet_flat_pack." → flat_pack (list, Tests).

### Standard boxes (lines 5059-5241)

- add_standard_box JSON example → add_standard_box (verbatim).
- "A board box of a standard style from its options (sheet_process.rs): board rules …, one undo step 'Standard Box' (refused, it leaves nothing, mitcad#2527). The answer names …" → add_standard_box (intro); dropped: ticket number.
- "length, width and height are inside sizes … board … boards (folding carton … 5 mm) … deductions are starting values … radius … glue_flap … tuck … tabs … folded false …" → add_standard_box, Options (board ids added from `BOARD_PRESETS`; tabs range 0 to 12 from the schema).
- "Styles: fefco_0201 …; ecma_a20 …; fefco_0203 (mitcad#2226: …); fefco_0206 …" → add_standard_box, Slotted boxes list; dropped: ticket number.
- "In a full overlap box (0203, 0206) the long panels' flaps lie one over the other …" → add_standard_box (paragraph after the list).
- "The blank (`blank`): the four side panels … The folds run: … The slots reach half a crease strip …" → add_standard_box, blank paragraph (sentences reordered: the slots' sentence before the fold order).
- "Sheets that lie against each other … seam gap … The first panel's flaps … Flaps that touch … build:" → add_standard_box, seam-gap paragraph.
- "`cli.sheet_board_box` and `cli.sheet_board_polypropylene` … `cli.sheet_board_0203` and `cli.sheet_board_0206` …" → add_standard_box, Tests.
- "The folders (FEFCO 04, mitcad#2226) have a base W by L … (folder.rs); no glue flap." → add_standard_box, Folders; dropped: ticket number.
- fefco_0421, 0427, 0426, 0470, 0471 descriptions → Folders list.
- "Readings chosen where the code's drawings leave room: … Every panel keeps a radius and a seam gap clear …" → add_standard_box, "Where the FEFCO drawings leave room" paragraph ("the code's drawings" reworded to "the FEFCO drawings").
- "A folder's blank is a tree of panels … Sizes whose blank would run onto itself … refused in words." → add_standard_box, tree paragraph.
- "`cli.sheet_board_0421` … `cli.sheet_board_0427_polypropylene`, a script of its own so that each script and its round trip have time, mitcad#2495)." → add_standard_box, Tests; dropped: ticket number.
- "Its options are kept in its rules (standard_box: …), so the box is a part with options:" → add_standard_box, Options (last sentences; "part" written "component").
- edit_standard_box JSON example → edit_standard_box (verbatim).
- "`edit_standard_box` makes the box's rules … one undo step 'Edit Standard Box'; its Face and Folds name the same curves and follow. The rules, the sketches, … built again once (mitcad#2495), not once for each of them." → edit_standard_box (intro); dropped: ticket number and "not once for each of them" (a fixed-bug note; the rule "built again once" is kept).
- "Options that give the blank other lines within the style (another number of a folder's tabs, mitcad#2285) are taken too: … no longer has … deleted (refused in words …) … later features stay …" → edit_standard_box, first bullet; dropped: ticket number; "no longer has" reworded to "does not have".
- "A flat box (made with folded false, no Folds) is edited the same way … stays flat (no Folds are added; mitcad#2301)." → edit_standard_box, second bullet; dropped: ticket number.
- "Another style is refused: '…'; a refused edit changes nothing and leaves no Redo step, the undo and redo steps as they were (mitcad#2527)." → edit_standard_box, third bullet; dropped: ticket number.
- "The answer has the box's rules, outline, creases, face and folds." → edit_standard_box.
- "With `"component": true`, add_standard_box makes the box in a new component … names it as component." → add_standard_box, Options ("a part to save into a library" written "a component to save into a library").
- "A Glue Flap is a Flange whose wall is tapered …" + JSON example → add_glue_flap (verbatim); handed off (link note): sheet_flange.
- "`add_glue_flap` makes the flange's profile sketch … one undo step 'Glue Flap'; the answer … A taper and inset that leave no flap are refused in words; a refused glue flap leaves nothing … (mitcad#2527)." → add_glue_flap; dropped: ticket number.
- "OCCT: cli.sheet_glue_flap" → add_glue_flap, Tests.
- "a reverse crease is a fold whose inside is on the sheet's back: its crease row is matched as inner/outer by its side, and the die line writes it on CREASE_REVERSE." → Allowance methods (crease_table bullet) and Output layers (board row).

### Die lines (lines 5243-5255)

- JSON example → Die lines (verbatim).
- "Writes a sheet's Flat Pattern as a die line: dxf … or pdf … The format is format or the path's extension. The answer … A sheet without a valid Flat Pattern is refused with its reasons. CF2 is not written yet." → Die lines; "not written yet" written as the current limit "CF2 is not written"; added from code: the refusal of another format ("…: a die line is written as DXF or PDF") and the no-pattern message ("the sheet has no die line: …").

### Marks, profile layers and Flat Pack editing (mitcad#1939) (lines 5257-5277)

- "A cut sheet's part takes marks … A part's profile is its body's sheet rules', else its component's material's, else metal." → Marks and profile layers; dropped: ticket number in heading.
- "The Materials window's Sheet Process (By Class …) sets a material's sheet_process (edit_material)." → Sheet process profiles (after the field table).
- "`export_die_line` takes marks too, laid on the Flat Pattern's fixed panel." → Die lines and Marks and profile layers.
- "A Flat Pack is edited as any feature (edit_feature), its plates made again; its cut sheet keeps its parts." → flat_pack (last paragraph).

### Other-topic fragments read (nest_cut_sheet)

- manufacturing.md "Cut sheets" (line ~2141: "Parts are moved and turned by hand, or nested by `nest_cut_sheet` ([Cut sheets: kerf compensation and nesting] (sheet-metal.md#cut-sheets-kerf-compensation-and-nesting))") → keep; it describes the cut sheet; only its link target changes (xref-F.md). No facts of nest_cut_sheet that the new entry lacks.
- manufacturing.md "Cutting a cut sheet with a plasma torch (mitcad#2553)" ("`add_cut_sheet` takes `gap` … as `nest_cut_sheet`'s `gap`") → keep; it describes `add_cut_sheet`'s `gap`; nothing to move.

# Group G: completeness

## Completeness check, group G (`sheet_convert`)

Destinations are headings of the new `sheet_convert` entry:
"plate" = `#### Convert to Sheet Metal: a plate and picked bends`,
"formed" = `#### Convert to Sheet Metal: across formed bends`,
"aside" = `#### Convert to Sheet Metal: walls that meet, items set aside and countersinks`,
"curved" = `#### Convert to Sheet Metal: cylindrical and conical faces`,
"mitred" = `#### Convert to Sheet Metal: mitred gores and eccentric cones`,
"triangulated" = `#### Convert to Sheet Metal: approximate development by triangulation`,
"entry" = the `### sheet_convert` text before its first `####`.

### Convert to Sheet Metal across formed bends (mitcad#2962) (lines 343-398)
- `sheet_convert` with no `bends`, on a body that is no plate … the sheet's volume and centre of mass must be the body's → formed (intro, bend geometry, "The check"); dropped: "(mitcad#3830, below)" (ticket number).
- JSON example `F3.b0` → formed (kept verbatim).
- "Refused, in words, with the bend's cylindrical face painted:" list → formed ("Refused also" list: no cylinder on the other side, wall thickness, radius/crease table, more than one flat face, closed loop; the volume/centre refusal under "The check"); `rips` refused → replaced by the code's rule (contradiction G1): rips across formed bends must be edges where walls meet (aside), on a plate refused (plate); dropped: "mitcad#3830, below" (ticket number).
- "Bodies without such bends are unchanged: a plate converts as before, … sharp edges as before" → plate ("The bends of `bends` are sharp edges of the body"); dropped: "unchanged / as before" (history). "The plate refusal names the body's volume divided by the face's area …" → plate (with the code's message text).
- Tests paragraph → formed Tests (`sheet_convert_formed`, `sheet_convert_formed_channel`, `cli.sheet_convert_formed_reported`); dropped: "GitHub #824's bracket" (report number; the bracket described generically as a C channel).

### Formed bends with trimmed ends and return folds (mitcad#3830) (lines 2187-2260)
- "`sheet_convert` across formed bends ([…], GitHub mitcad/Mitcad#1329) takes two more kinds of bend" → formed; dropped: link with ticket number, GitHub issue number, "two more" (history).
- **Tangent lines of other lengths** item → formed (same item); dropped: "(mitcad#1424)" (ticket number), "The strip is the rectangle it was" rephrased as "Where both faces run the whole bend the strip is a rectangle".
- **Return folds** item → formed; "is still refused" → "is refused" (history word dropped).
- "The sheet must still be the body … refusal says why" list → formed "The check"; "otherwise the volume refusal as before" → "otherwise the volume refusal" (history dropped).
- "A body whose faces are stored trimmed by approximated curves …" → formed "The check" (slack rule, `Kernel::changed_volume`); dropped: "(a reported cover's four such ends measure 5.9 mm³, 0.014 %, less than its mesh and the sheet)" (a single reported design's measurement, no rule), "(mitcad#235)" (ticket number), "it is compared as before" → "A body of exact edges is compared exactly".
- Tests paragraph → formed Tests (`sheet_convert_formed_trimmed` with its cmake link, `sheet_convert_formed_hem`, `cli.sheet_convert_formed_1329_reported`); the hem test's "a hole drilled across the fold refused as no strip" replaced by the current expectation (converts with the warning, contradiction G2).

### Formed bends with holes inside them and ends off square (mitcad#3886) (lines 2302-2366)
- Intro "converts two more kinds of body …, which are no sheet exactly. Each is made square …, succeeds with a warning" → formed (items); dropped: link with ticket number, GitHub issue number, "two more" (history).
- **A hole or pocket inside a bend** item → formed (same item; tolerance of the cuts' material under "The check"); dropped: "(`sheet::rederive`, mitcad#3088)" ticket number (code name kept). "Both warnings are in words only …" → formed (after the lean item).
- **Faces leaning a few degrees off square** → formed ("Faces leaning a few degrees off square" and "Faces leaning more than 5 degrees"; wedge tolerance under "The check"); dropped: "no longer refuses the body" (history), "refused as before" (history).
- "Bodies without such holes or faces convert as before: …" → formed "The check" (exact, then within the slack); dropped: "as before" (history).
- Tests paragraph → formed Tests (`sheet_convert_formed_bend_hole`, `sheet_convert_formed_lean` with cmake link, `sheet_convert_formed_hem` "now converts" → converts, `cli.sheet_convert_formed_1329_reported` door and bracket blanks); dropped: "now" (history).

### Formed sheets with closed corners, hardware and countersinks (mitcad#4088) (lines 2368-2460)
- Intro "converts the sheet-metal parts that arrive as STEP files … (cloud report 1473). Each change succeeds with a warning … whatever else … still refuses it." → aside intro; dropped: the three ticket-number links, "(cloud report 1473)" (report number).
- JSON example with `countersinks` → aside (verbatim).
- **Walls that meet without a bend** → aside (same item); dropped: "([mitcad#1949] (#convert-to-sheet-metal))" replaced by a link to the plate subsection, "(mitcad#2098)" (ticket number), "were cut apart" → "are cut apart".
- **Hardware and formed features** → aside.
- **Countersunk holes** → aside (also the `largest` message variant, from `aside.rs:188`).
- "The same items and countersinks are taken on a plate … refused (…)" → aside closing paragraph; "the material of mitcad#3886's cuts" → "the material of the cuts of holes inside bends" (ticket number dropped); the plate's message variant added from `convert.rs:1221`.
- Code paragraph → aside Code (merged with the mounting-hole code).
- Tests paragraph → aside Tests (closed corners, touching, aside, cmake link).

### Formed bends whose ends are not straight, or split by a cut-out (mitcad#4514) (lines 2730-2771)
- "`sheet_convert` … made each bend's strip … Where the body's bend ended otherwise, the sheet was not the body:" and its three-item list → dropped: history (the old refusals of kinked ends, mitred ends and split bends); the kinds of end it names are kept as examples in formed "Ends that are not straight" and "Bends split by a cut-out".
- "Now:" list: item 1 (ends not straight, `Kernel::sheet_cylinder_footprint`) → formed "Ends that are not straight"; "Holes inside the bend stay for the holes in bends (mitcad#3886)" → covered by the order of formed items (hole item); dropped: ticket number. Item 2 (coaxial pieces) → formed "Bends split by a cut-out"; dropped: "(mitcad#288)" (ticket number). Item 3 ("Bends whose ends are straight are developed as before, so sheets … convert as before") → formed ("Bends whose ends are straight are developed by their tangent lines as above"); dropped: "convert as before" (history).
- "Refused in words, … a bend split in pieces that a rip … would also shorten, and a split bend whose pieces do not end where … A real closed loop of bends is refused as before." → formed (split item refusals; closed loop in "Refused also"); dropped: "as before".
- Code/Tests → formed Code (`body_strip`, `snapped`, `reach`) and Tests (`sheet_convert_formed_kinked_end`, `sheet_convert_formed_split`, `cli.sheet_convert_formed_1562_reported`, `MITCAD_MITCAD_REPORTED`).

### Formed bends and panels split by a window, ends cut at a slant (mitcad#4602) (lines 2773-2802)
- "`sheet_convert` … took coaxial pieces … A window cut across a run … the run's last bend closed 'a loop of bends' …" → dropped: history (the old failure); the case (a wrap whose window crosses a run) kept as the example in formed "Bends split by a cut-out"; dropped: ticket-number link.
- "Now a piece of a bend that leads from the same panel … A real closed loop of bends is refused as before." → formed "Bends split by a cut-out"; dropped: "Now", "as before".
- "A sheet that is not the body because a bend's end is cut across it on a plane leaning … refused naming that face …, not as a bend whose cylinders are not its strip … Which bodies convert is unchanged by it." → formed "Faces leaning more than 5 degrees"; dropped: "Which bodies convert is unchanged by it" (history).
- Tests → formed Tests (`cli.sheet_convert_formed_1562_reported`: wrap, leg 12.5 degrees).

### Ends bevelled more than 5 degrees stay refused (mitcad#4668) (lines 2804-2820)
- "`sheet_convert` … cuts the sheet square … refuses … That stays: a sheet's side faces are normal … would be a feature of their own. Nothing in the API changes." → formed "Faces leaning more than 5 degrees" (the rule and its reason); dropped: "(mitcad#3886)", "(mitcad#4602)" (ticket numbers), "That stays", "Nothing in the API changes" (history).
- Tests → formed Tests (the reported leg, merged with the item above); dropped: "as before".

### Convert to Sheet Metal (lines 4402-4454)
- JSON example with `bends`, `radius` → entry (verbatim).
- "The body becomes a sheet of the rules, keeping its uid. `face` (planar) … Panel `k` … bend `k` …" → entry (uid, face) and plate.
- "Every other edge between two panels is a rip (mitcad#1949; …) … converts, running past the bend at one end …" → plate; dropped: "mitcad#1949" (ticket number); link "[A flange on several edges] (#a-flange-on-several-edges-mitcad1872)" → `#sheet_flange`.
- "`countersinks` (… mitcad#4088) is the diameter … without `bends`. There, walls that meet … set aside ([…])" → entry (field table, route list) and aside; dropped: ticket number and old link.
- JSON example with four bends → plate (verbatim).
- "Refused: a face across a bend that is not planar, …" → plate (with the code's rip message from `convert.rs:856`).

### Cylindrical and conical faces (mitcad#2435) (lines 4456-4492)
- JSON example → curved (verbatim).
- "A `face` on a cylinder or a cone … half each side." → curved, first paragraph.
- "The body must be a plate behind the face … first boundary point." → curved, second paragraph.
- "Faces of another surface are refused … no surface the sheet develops yet. A curved face across a bend … (make holes before converting)." → curved, third paragraph; "yet" dropped (history) and the spline rule restated with what the code develops (contradiction G5).
- "Tests: the CLI fixtures `sheet_convert_curved` and `sheet_convert_curved_reported` (…)" → curved Tests.

### Approximate development by triangulation (mitcad#2442) (lines 4494-4542)
- JSON example → triangulated (verbatim).
- "`development` is `exact` (default) or `triangulated` … approximate development is not needed" → field table and triangulated first paragraph (incl. 2..4000, default 64, 3 % plate check with the code's message tail, exact-face information); dropped: "(mitcad#2558, below)" (ticket number).
- "The feature informs how approximate the pattern is, … `Kernel::sheet_face_grid`." → triangulated second paragraph; the `approximation` field list and DXF layers `BEND_UP`/`BEND_DOWN` → handed off: flat_pattern; "`sheet_bodies` gives it without the folds" → handed off: sheet_bodies; "`flat_point` has no place on the body" → kept as a short clause with a link, details handed off: flat_point.
- "Tests: `sheet/folded/triangulated_tests.rs`, `geometry.sheet_face_grid`, the CLI fixture `sheet_convert_triangulated`, the UI test `sheet-convert-triangulated`." → triangulated Tests.

### Holes, faces cut out of their surfaces and fans in the triangulation (mitcad#2558) (lines 4544-4579)
- "The same feature with faces that have holes … Fold lines are kept only where there is material." → triangulated "Holes and faces cut out of their surfaces"; "Fold lines … material" also handed off: flat_pattern.
- "A strip whose edges meet where it starts lays its first quadrilateral as one triangle (…); edges meeting between the strip's ends were refused until mitcad#2574 (below)." → triangulated "Fans: edges that meet" (first sentence); dropped: "were refused until mitcad#2574" (history).
- "The Flat Pattern's `approximation` gives `holes` …" → handed off: flat_pattern (the field named in the entry's list).
- "Where two faces meet at an angle … settles there (… 1.129 mm at 24 …)" → triangulated "Faces meeting at an angle"; dropped: "Moving only the shared line there put the difference into the face's last strip … now" (history of the old behaviour), "(mitcad#2585)" (ticket number).
- Tests → triangulated Tests; dropped: "since mitcad#2600 also" (history; the fan fixture is listed as current).

### Edges meeting midway, and planes with cones in the triangulation (mitcad#2574) (lines 4581-4618)
- **Edges that meet between the strip's ends** item → triangulated "Fans: edges that meet" (split into two fans, outline through the point twice, measured, stretch refused with the message from `triangulated.rs:1360`, the inner-face rule); dropped: "refused since mitcad#2600 (below)" → stated as the refusal.
- **Planar faces among curved ones** → triangulated "Planar faces among curved ones"; dropped: "A plane's parameter lines run along its own axes … did not join the strip … is now" (history of the old failure).
- Tests → triangulated Tests; dropped: "since mitcad#2600, below".

### Fans in the CLI fixture, a square-to-round, and edges meeting inside a face (mitcad#2600) (lines 4620-4692)
- **Fans thickened**: the surface loft moving meeting ends to one point at an inner joint and Thicken thickening part by part, `new_body` keeping one body → dropped: described in the other topics' entries (Thicken: `sweeps-surfaces.md`, the paragraph after "Refused: a thickness of 0", which states the part-by-part thickening, the join, solids touching at a point and `new_body`; the loft's degenerated edge for sections meeting at a point is there too); history ("it refused the two fans as 'not a connected shell'", "Since mitcad#2600", "where the extrusion's operation made a body of each solid"). The fixture facts (both fans thickened 2, -2, 2 symmetric, `edges` under 0.5 mm) → triangulated Tests. Not in sweeps-surfaces.md: a loft's sections meeting at an inner joint of each get a degenerated edge per face — kept in the Tests line only as how the fixture's fans are made; listed in xref-G.md for the loft's topic.
- **Edges meeting at the neutral surface** → triangulated "Fans: edges that meet" (one point behind, shift shared out, the fan tip's normal within a rounding); dropped: the old numbers (0.9 mm apart, `edges` above 1 mm, 1.92 mm off, 0.76 mm and 1.07 mm: history of the fixed bug), "now".
- **Fans as pieces of the pattern** → triangulated "Fans as pieces of the pattern" (blank per fan, `area`/`volume`); handed off: flat_pattern; dropped: "so the Flat Pattern failed there" (history).
- **A square-to-round of triangles and cones** → triangulated "Square-to-round of triangles and cones"; "Its Flat Pattern is `invalid` … (open in mitcad#2883). Since mitcad#2883 a point where a rail is one point …" → the current result: valid in one region, the exact point placement (contradiction G4); dropped: ticket numbers, the old failure text. The two sentences on what ordinary features cannot build → kept.
- **Edges meeting inside a face** → triangulated "Fans: edges that meet" (refusal with the message from `triangulated.rs:2254`, 0.01 mm line, right-angle rule).
- Tests → triangulated Tests (`rails_meeting_inside_a_face_between_its_rungs_are_found`, the fixture).

### Mitred cuts and eccentric cones (mitcad#2491) (lines 4694-4722)
- JSON example → mitred (verbatim).
- "The same feature on the gore of a mitred elbow … from the heel." → mitred "Oblique cuts".
- "Each gore converts as a body of its own (… as the next section says)." → mitred "Elbows modelled as one body" first sentence.
- "A face stored as a spline or a ruled surface … keeps the refusal naming it." → mitred "Eccentric cones".
- Tests → mitred Tests.

### One-body elbows and cones of several faces (mitcad#2559) (lines 4724-4753)
- JSON example → mitred (verbatim).
- "The same feature on a gore of a mitred elbow modelled as one body … split the body into its segments first." → mitred "Elbows modelled as one body" (with the code's message fragment from `curved.rs:1091`).
- "On an eccentric (oblique) cone the faces next to the picked face …" → mitred "Eccentric cones".
- Tests → mitred Tests.

### Fragments in other topic files
- `holes-machine-elements.md`, "Fused nuts' mounting holes and the example panel (mitcad#4189)" (whole section, lines 1561-1610 of that file): describes only `sheet_convert` → moved: aside ("The mounting hole of fused hardware", "Hardware with no trace of its mounting hole", Code `bore`, `Loop`, `Aside::warn`, Tests `cli.sheet_convert_formed_nut_mounting_hole`, `cli.sheet_convert_formed_example_panel`, the bore warning in `cli.sheet_convert_formed_aside`); dropped: "(follow-up of mitcad#4088)" (ticket number), "cloud report 1473" (report number; the example described as a tray made by MitCad), "as before" (history). See xref-G.md for the link that replaces it.

### Handoffs merged
- `handoff/D-sheet_convert.md` (old "Contour Flange, Convert to Sheet Metal and Perforate", lines 4367-4375): rules as a Face takes them (uid or inline definition, a `sheet_rules` feature added just before in the same undo step) → entry (intro paragraph and the `rules` row of the field table); `add_feature`/`edit_feature`, ordinary parameters, preview, Undo, persistence → entry intro; the link to `docs/sheet-metal.md#implementation-notes-mitcad461` → entry intro (another file's anchor, kept as it is); the ticket number in "Three sheet features of mitcad#461" was already dropped by D.
- `handoff/B2-sheet_convert.md` (old "Fold lines ending on relief notches", lines 2917-2918): `cli.sheet_convert_formed_1562_reported` prints each converted component's own bends' inside radii beside its rules' radius → formed Tests (that test's parentheses); "now also" dropped by B2 (history).

### Facts of `sheet_convert` in sections other groups own (not checked here)
- Lines 4367-4373 (D): Convert to Sheet Metal takes its rules as a Face does (a `sheet_rules` uid or the rules inline); expected as handoff D-sheet_convert.
- Line 2917 (B2), line 234 (B2), lines 4782-4784 (C): test lists naming `sheet_convert*` fixtures.

# Contradictions settled by the code

## Group A



1. **sheet_rules, `bend_relief` / `corner_relief` types.** "Sheet rules and base
   Face" says `bend_relief` takes `rectangular`, `round` or `slit` and
   `corner_relief` also takes `tear` (not `slit`). The code also accepts `tear`
   as a bend relief (a saved file's square-ended relief): it cuts a rectangular
   slot and warns `This saved Tear bend relief cuts a rectangular slot. …`; a
   `slit` corner relief fails with `A corner relief is Rectangular, Round or
   Tear: …`. A command (`add_feature`, or `edit_feature` whose stored
   definition had no `tear` relief) refuses a `tear` bend relief with `The
   saved designs' Tear slot is no longer available for new bend reliefs. …`;
   the handoff of group B2 said only "add_feature refuses `tear`". Written:
   all three, in Bend reliefs. `core/model/src/features/sheet.rs:590-601`
   (`ReliefKind`), `:675` (`LEGACY_BEND_RELIEF`), `:668` (`CORNER_SLIT`),
   `:791` (`validate`), `core/model/src/document.rs:782-789` (`resolve`).
2. **sheet_rules, corner relief `depth`.** The fragment says "Its `depth` field
   is retained for saved definitions" (as if unused and free). The code
   validates every non-kerf length above the tolerance, the corner relief's
   depth included. Written: `depth` is kept and must still be a length above
   the tolerance. `core/model/src/features/sheet.rs:795-803`.
3. **sheet_rules, `flange_corner_relief`.** The fragment says rules saved
   without it keep their flange corners and that add/edit set it to true. The
   code also needs a metal process (or none) for the relief:
   `relieves_flange_corners` is `flange_corner_relief == Some(true) &&
   process is none or metal`. Written: the relief is cut only for metal (or no
   process). `core/model/src/features/sheet.rs:751-754`,
   `core/model/src/document.rs:922`.
4. **sheet_state, the answer's fields.** The fragment lists `body`, `owner`,
   `status`, `version`, `shape_generation`, `rules`, `rules_version`, `panels`,
   `invalidated`, `blockers`, `diagnostics`. The code serializes the whole
   `SheetState` (also `charts`, `bends`, `joins`, `opened`, `lineage`,
   optional `opened_panels`, `overlays`, `gaps`, `approximation`) and adds
   `notices`; a state not matching the body's geometry answers `unavailable`
   with `diagnostics: ["sheet state does not match current geometry"]`.
   Written: as the code. `core/model/src/sheet.rs:171-207` (`SheetState`),
   `:823-859` (`state_query`).
5. **sheet_reference, arguments.** The fragments give `body`, `face`/`edge`,
   `at`, and say "an edit sends the stored `boundary` with the query". The
   query has an optional `boundary` argument for that. Written: listed as an
   argument. `core/model-api/src/lib.rs:1669-1681`.

## Group B1



1. **sheet_flange: the advice of a one-edge flange whose walls touch over a face.**
   Fragments: "A tab through a slot (mitcad#5004)" says walls that touch over a
   face "keep their advice as it was"; "A lip on the top edge of a wall
   (mitcad#2445)" says every flange on one edge adds the advice "when its walls
   pass into or touch other walls". Code: `wall_clears` sends a refusal without
   "pass through each other" to `advised`, which appends `WALL_CLEARS` (". Flip the
   flange, or make it shorter or narrower …") to "touch over a face" refusals too;
   only "pass through each other" with another feature's wall gets the slot
   sentence. Written: touching walls get the first advice only.
   `core/model/src/sheet/folded/flange_edges.rs:2631`, `:2641`, `:2688`.

2. **sheet_flange: profile with `run`.** "A flange's profile sketch (mitcad#1648)"
   lists the fields a `profile` refuses as offsets, width, hem, corner; "A flange
   along a straight run (mitcad#2117)" refuses `run` with a `profile`. Not a
   disagreement, merged: `run` added to the profile's list. `SheetFlangeDef::run`
   doc, `core/model/src/features/sheet_folded.rs:341-348`.

3. **sheet_flange: corner shapes list.** "Sheet Parts options (mitcad#3125)" gives
   `corner_shape` as `miter`, `trim_to_bend`, `weld_gap`; later sections add
   `diagonal` and `trim_walls_to_bend`. Code: `SheetCornerShape { Miter (default),
   TrimToBend, WeldGap, Diagonal, TrimWallsToBend }`; written as the five values.
   `core/model/src/features/sheet_folded.rs:250-257`.

4. **sheet_flange: edges that do not meet.** "A flange on several edges
   (mitcad#1872)" in its old text required connected edges in places ("Connected
   edges make a chain or a closed loop"); "A flange on edges that do not meet
   (mitcad#4051)" lets lone edges and separate chains build. Code: `boundaries`
   doc ("an edge that meets none of the others gets a wall with free ends") and
   the refusals at `flange_edges.rs:564` (three edges at a corner) and `:762`
   (edges leaving a corner the same way). Written: groups build, those two refused.
   `core/model/src/features/sheet_folded.rs:316-324`.

5. **sheet_flange: the relief beside a whole edge's end, inside or outside the
   span.** "Lips at Diagonal corners … (mitcad#3560)" cuts it outside the span; "A
   Flange beside a Tear-relieved flange (mitcad#4415)" cuts it inside when it
   would reach a bend seam of the same panel. Both hold (the second is the
   exception); written as one rule with its exception, refusal text from the code.
   `core/model/src/sheet/folded/bends.rs:1782`, `:1939` (`relief_meets_seam`).

## Group B2



1. **sheet_bend / sheet_fold angle limit.** "Folded sheet features" says a
   flange may pass 180 degrees and "Bend and Fold stay at most pi"; the Hem
   text speaks of bends past 180. Code: `BendMetrics::new` refuses
   `|angle| > pi` with `sheet bend angle must be nonzero and at most 180
   degrees` (`core/model/src/sheet/folded/bends.rs:38-40`); flanges use a
   separate path for up to less than a full turn (`bends.rs:47-50`).
   Written: Bend and Fold at most 180 degrees, with that message.

2. **Fold line ends on the outline.** "Folded sheet features" (old
   mitcad#1424 text): the bend and the moving panel "run on past the end, so
   the whole side folds"; "Fold lines ending on relief notches": the bend
   runs on "only as far as the outline closes across it", stops halfway
   where material comes again, or ends torn by a slit. Code:
   `core/model/src/sheet/folded/fold_ends.rs` (`run_on`, `keep_moving`,
   `moving_tool`) implements the later rule, which keeps the trapezoid case
   (the outline closes along the oblique edge). Written: one rule in
   "Fold: the ends of the line".

3. **Double bend boundaries of different extent.** "Folded sheet features":
   "boundaries of different extent … are refused"; "A double bend's Extend":
   allowed with `extend`. Code: `DoubleBendExtend` (`core/model/src/features/sheet_folded.rs:417-434`),
   the refusal text in `core/model/src/sheet/folded/double_extend.rs`
   ("cover different lengths along"). Written: refused without `extend`.

4. **Bend relief depth.** "Folded sheet features": depth "must be positive";
   "Tear bend relief": Tear takes 0. Code: `size_refusal` with
   `RECTANGULAR_RELIEF_SIZE` / `ROUND_RELIEF_SIZE` for rectangular and round
   only (`core/model/src/features/sheet.rs:664-673`); Round's depth must
   exceed half the width (`core/model/src/sheet/folded/bends.rs:2985`).
   Written in the general "Bend reliefs" handoff: rectangular and round
   above 0, slit 0 taken.

5. **Saved bend `tear`.** "Folded sheet features": kept "with a warning";
   the warning text from code: `LEGACY_BEND_RELIEF`
   (`core/model/src/features/sheet.rs:675`). Written with that text.

6. **Corner seam / chamfer boundaries.** "Folded sheet features": corner
   chamfer/round "require straight adjacent boundaries" and other
   tangent-port corners are rejected; later text (old mitcad#1765, #3520):
   a corner beside a bend and a round at an arc are taken. Code:
   `core/model/src/sheet/folded/corners.rs` ("The corner beside" refusal).
   Written: straight boundaries, a round also a straight side and an arc,
   a corner beside a bend taken under its limits, other tangent-port
   corners refused.

7. **Corner chamfer sizes.** The B2 text only shows `first`/`second`; the
   code has `distances.angle` as the alternative to `second`
   (`CornerDistances`, `core/model/src/features/sheet_folded.rs:525-537`).
   Written from the code (B1's "Sheet Parts options" section has the
   chamfer-by-angle prose; its handoff should match).

8. **Corner relief panel default.** Prose: "holding the panel next to the
   first bend on the shortest such path, or `panel`". Code doc agrees
   (`core/model/src/features/sheet_relief.rs:22-27`). No conflict; field
   table written from the code.

9. **Corner chamfer by angle (B1 handoff against the code-based text).** B1: exactly one of `second` and `angle`, refused when `angle` with the corner's `beta` reaches 180 degrees; my text: angle "more than 0 and less than 180 degrees less the corner's angle" from the `CornerDistances` doc. Code: `chamfer_second` refuses `angle <= 0` (`A corner chamfer's angle must be more than 0 degrees.`) and `pi - angle - beta <= 0` (`The chamfer's angle is too large for this corner: …`) (`core/model/src/sheet/folded/corners.rs:35-47`). No disagreement; both refusal texts written from the code.
10. **Full Radius inside radius.** B1: `(h - t) / 2`; my text: "half the panels' distance less half the thickness" (the `DoubleBendShape` doc, `core/model/src/features/sheet_folded.rs:446-448`). Same value; written as `(h - t) / 2`.

## Group C



1. **sheet_cut: what overlays block Unfold, Refold, Fold, Bend and the Flat Pattern.**
   Fragments: "Cut across bends" (a sheet with overlays is refused for Unfold,
   Refold, Fold, Bend and the Flat Pattern) vs "Punch" and "Bead" (punches and
   beads are kept in `sheet_state.overlays` and Unfold, Refold and the Flat
   Pattern keep them). Code: only overlays that do not develop refuse:
   `SheetOverlayKind::develops` is true for `Bead` and `Punch`
   (`core/model/src/sheet.rs:147`), and `overlay_said` finds the first overlay
   with `!o.kind.develops()` (`core/model/src/sheet.rs:335`), with the message
   `<what> needs the sheet's developed form, which <feature> does not have (a
   straight cut through a bend or an inclined panel)` (`sheet.rs:338`), also for
   fillet/chamfer `Change` overlays (`sheet.rs:342-360`). Written: the refusal
   is for a Straight cut's overlay (and fillet/chamfer overlays); Punch and Bead
   keep the developed form.

2. **sheet_cut: refusal of a sketch "not parallel to the fixed panel"** ("Cut
   across bends") vs the message of the 4772 section. Code:
   `core/model/src/sheet/folded/cut.rs:654` gives `the cut's sketch is not
   parallel to the face it cuts: draw it on that face or on a plane parallel to
   it`. Written: that one rule and message.

3. **sheet_cut: the seam refusal's wording** ("open that bend for it" in "Cut
   across bends"). Code: `cut.rs:556-562`: `the cut reaches the seam between …
   and …; open that bend for it` or `… open the bend between them` when the
   other side is a panel. Written: both forms.

4. **Sheet Walls without the field: "as before"** (Hole/Revolve section) vs the
   3729 section (square in the bends the cut crosses, the cutter's walls
   elsewhere, with a warning when the sheet is lost). Code: `legacy_cut_reason`
   / `adapt` in `core/model/src/sheet/rederive.rs` (warning text as quoted in
   the 3729 section). Written: the 3729 behaviour for every cut without the
   field (Extrude, Revolve, Combine, Hole).

5. **sheet_perforate: margin measured from where.** "Perforate" says a hole is
   kept `margin` or more from every edge. Code: `let clear = diameter / 2.0 +
   margin;` and each hole centre keeps `clear` from the edges
   (`core/model/src/sheet/folded/perforate.rs:109`, `:167`). Written: the margin
   is between the hole's edge and the sheet's edges, cut-outs and bend tangent
   lines; the grid starts a margin and a radius in.

6. **sheet_perforate: "a sheet with overlays that block development"** — which
   overlays. Code: `super::overlay_refusal(ctx, &state, "Perforate")`
   (`perforate.rs:275`) → the non-developing overlays of item 1. Written so.

7. **sheet_cut To Plane: the refusal messages** ("the plane would cut into the
   bend of a selected face …", "… remove a selected face whole …" in the 2675
   section; solid-features' Extrude section says they "end by saying to turn
   Flip"). Code: `core/model/src/sheet/folded/plane_trim.rs:134-136` (WHOLE)
   and `:209-215` (bend / seam to another panel; the seam one has no Flip
   advice). Written: the three full messages and the two warnings
   (`plane_trim.rs:170-185`).

## Group D



1. **sheet_contour_flange, `extent` with `boundaries`.** "Contour Flange on an
   edge" says of `boundaries` only "Each edge is covered whole"; "Contour Flange
   along chains and loops of edges" does not name `extent`. The code refuses an
   extent with several edges: `A contour flange on several edges covers each
   edge whole: choose Edge for its width.`
   (`core/model/src/sheet/folded/contour_flange.rs:519-523`). Written as a
   refusal.

2. **sheet_lofted_flange, other sheet features on its sheet.** "Lofted Flange"
   says "other sheet metal features on its sheet are refused in words";
   "Lofted Flange: Sheet Cut, notches, Flange and Hem" says Sheet Cut, Flange and
   Hem take it, and quotes the refusal of the rest as "a lofted flange's sheet
   takes Sheet Cut, and Flange and Hem on a straight edge of a flat facet; …".
   The code: `refuse_lofted` refuses every feature that reads the sheet with
   `read`/`read_owned`; Sheet Cut and Flange read it with `read_any`. The full
   message is quoted from the code
   (`core/model/src/sheet/folded/mod.rs:106-115`, `read_any` at :139-145).

3. **sheet_contour_roll, `side: center`.** "Contour Flange's options" says
   `center` is refused for a contour roll; "Contour Roll" lists only `right` and
   `left`. Consistent; the refusal's text is taken from the code: `a contour
   roll's material lies on one side of its profile, right or left`
   (`core/model/src/features/sheet_contour_roll.rs:204-208`).

4. **sheet_contour_roll, the refusal of later features.** The old text quotes
   `… other features do not take it as sheet metal yet`; the code's message is
   the same, word for word, including "yet"
   (`core/model/src/sheet/folded/mod.rs:155-161`). Quoted as the code has it (a
   message text, not history).

5. **sheet_contour_roll, the default of `section_k_factor`.**
   "Contour Roll along a path" says default 0.85; the code's `SECTION_K` is
   0.85 with the reason "the middle of 0.80 to 0.95"
   (`core/model/src/features/sheet_contour_roll.rs:60`). Kept, with the reason.

6. **sheet_contour_flange, `boundaries` that do not meet.** "Contour Flange on
   an edge" and "Contour Flange along chains and loops of edges" say the
   further edges are "connected to the first at their ends (a chain or a
   loop)", as does the field's doc comment
   (`core/model/src/features/sheet_contour_flange.rs:61-64`); "A flange on
   edges that do not meet" (handed off by B1) says a contour flange's edges
   need not meet. The code: a section of several lines on several edges goes
   through `flange_edges_section` → `mitred`
   (`core/model/src/sheet/folded/flange_edges.rs:2218-2224`), the same path as
   a Flange on several edges, which takes groups that meet none of each other
   (`apart`, `flange_edges.rs:574-593`, used at :2612); a one-line section
   goes through `bends::flange` (`contour_flange.rs:555-556`). Written: the
   edges need not make one chain or loop.

## Group E



1. **sheet_unfold `bends`.** "Sheet Unfold, Refold and Flat Pattern" says `bends`
   is "an explicit nonempty set"; "Unfold and Refold of a curved sheet panel" says an
   empty `bends` lays a curved `stationary` panel flat. Code: `SheetUnfoldDef::bends`
   "Empty: the curved panel `stationary` is laid flat"
   (`core/model/src/features/sheet_unfold.rs:23`); an empty list with a flat panel is
   refused with "the fixed face is flat: select the bends to open; Unfold with no bends
   lays a curved face flat" (`core/model/src/sheet/folded/develop.rs:1006`). Written:
   bends nonempty for a planar fixed panel, empty for a curved one.

2. **Which side a Flat Pattern's drawing mirrors.** "Flat Pattern" says
   `reference_side: "back"` views the back surface and the drawing is mirrored
   (`x -> -x`); "DXF export" says the coordinates are the fixed panel's material axes
   on the viewed side and `back` mirrors `x`; "A Flat Pattern seen from the side Seen
   From names" says the frame looks at the named surface from outside the sheet, so a
   Face's front is seen from below. Code: `mirrors_chart`
   (`core/model/src/sheet/flat.rs:92`): with `seen_side` the chart is mirrored when the
   eye does not look along the front frame's normal (depends on the side and the
   panel's material parity); without `seen_side` (an older item) `back` mirrors, as
   the first two fragments say. Written: the Seen From rule for items with
   `seen_side`, the back-mirrors rule for items without it; the DXF section links to
   that rule.

3. **sheet_refold `bends` default.** "Sheet Unfold, Refold and Flat Pattern": "defaults
   to every bend still open by that Unfold"; the curved-panel fragment: "with `bends`
   empty" gives the chart back. Code: `SheetRefoldDef::bends` is
   `#[serde(default)]`, empty closes every bend still open by `unfold`
   (`core/model/src/features/sheet_unfold.rs:35`); for an Unfold that laid a panel
   flat, nonempty bends are refused (`develop.rs:1166-1172`). Written: empty or left
   out closes every open bend; for a curved panel, bends must be empty.

4. **A Refold of a bend "already folded".** Old text: "A bend opened by another
   Unfold, or one already folded, is refused." Code: a bend not in `state.opened` is
   refused "… is not open; Refold cannot close it again", one open by another Unfold
   "… is open by …, not by …" (`develop.rs:1183-1194`). Written: "A bend opened by
   another Unfold, or one not open, is refused." (Same meaning, the code's wording.)

5. **A new item's fixed panel: "first panel" vs "lowest panel".** "Flat Pattern" says a
   new item fixes the body's first panel; "DXF export" says the lowest panel.
   Code: `flat_settings` "its lowest panel, the panel's x axis, the front side"
   (`core/model/src/document/flat_patterns.rs:331`); `set_flat_pattern` takes "the
   body's first panel" (`flat_patterns.rs:50`), the same ordered first. Written:
   "first (lowest) panel" in the items section; "first panel" in the command,
   "lowest panel" in the DXF section, as the code's comments say.

## Group F



No two fragments of group F disagree with each other. The decisions below fill
gaps or replace history wording with what the code does.

1. **sheet_process: the answer's fields.** Fragment "Commands by profile" shows
   `component, rules, process, label, source, commands`. The code also returns
   `boards` (the board presets), which "Standard boxes" refers to as
   "`sheet_process`'s `boards`". Rules that are suppressed are skipped. Written as
   the code does it: `core/model/src/document/flat_patterns.rs:862-896`
   (`sheet_process_json`), `core/model/src/sheet/process.rs:239` (`BOARD_PRESETS`).
2. **nest_cut_sheet: parts that do not fit and the answer.** Fragment "Cut sheets:
   kerf compensation and nesting" says that parts that do not fit "are warned about
   as before". The code returns `{"drawing", "warnings"}`, with the warnings from
   the cut sheet's layout. A part whose outline cannot be worked out keeps its
   place, and a negative gap is refused ("the gap must not be negative, got …").
   Code: `core/model-api/src/cut_sheets.rs:1262-1271` (Nest),
   `core/model-api/src/cut_sheets.rs:490-496` (`check_gap`),
   `core/model-api/src/cut_sheets.rs:616-646` (`nest_parts`).
3. **Die lines: CF2.** Fragment "Die lines" says "CF2 is not written yet". The code
   takes only `dxf` and `pdf` and refuses anything else with "<path>: a die line is
   written as DXF or PDF". A sheet with no Flat Pattern is refused with "the sheet
   has no die line: <reasons>". Written as the current limit:
   `core/model-api/src/sheet_process.rs:1297-1314`.
4. **add_standard_box / edit_standard_box `tabs`.** Fragment "Standard boxes" says
   "at most what leaves each tab twice the thickness wide". The schema also bounds
   it to 0 to 12. Both are written: `core/mcp/src/schemas/document.rs:134` and
   `:854`.
5. **Material class to profile.** Fragment: "laser sheet for Wood and General
   Plastic". The code maps `Wood | Plastic` to laser sheet, and FDM plastic, resin
   and other materials to none, which falls back to metal. This agrees with the
   fragment, because General Plastic is the display name of `plastic`:
   `core/model/src/sheet/process.rs:68-74`, `core/model/src/material.rs:501`.
6. **Laser sheet does not fold in the fold engine.** The fragments say only that a
   kerf bend is "the one bend". The code has `SheetProcess::folds` (false for laser
   sheet). Written as such: `core/model/src/sheet/process.rs:79-81`.

## Group G



- **G1 `rips` without `bends`.** "Convert to Sheet Metal across formed bends (mitcad#2962)"
  lists `rips` among the refusals across formed bends; "Formed sheets with closed corners,
  hardware and countersinks (mitcad#4088)" says `rips` are taken where walls meet. Code: across
  formed bends the picked rips are taken and each must be an edge where two walls meet without
  a bend (`core/model/src/sheet/folded/convert/formed.rs:956` passes `&d.rips` to
  `contacts::find`; refusal `core/model/src/sheet/folded/convert/contacts.rs:360`); on a plate
  (no formed bends found) a rip is refused (`core/model/src/sheet/folded/convert.rs:695-705`,
  "a rip edge must lie between two of the converted faces; without bends only the picked face
  is converted"). Written so.
- **G2 A hole inside a formed bend.** "Formed bends with trimmed ends and return folds
  (mitcad#3830)" (its hem test: a hole drilled across the fold refused as no strip) against
  "Formed bends with holes inside them and ends off square (mitcad#3886)" (converts with a
  warning). Code: the hole is cut square and the warning given
  (`core/model/src/sheet/folded/convert/formed.rs:1326`); the strip refusal remains when the
  cylinders with their holes do not cover the strip (`formed.rs:1505-1515`). Written: converts
  with the warning; the strip refusal for cut-outs reaching the bend's edges.
- **G3 Faces off square.** mitcad#3830 refuses any face beside a flat face cut off square;
  mitcad#3886, #4602 and #4668 warn up to 5 degrees and refuse beyond. Code: warning
  `formed.rs:1334`, refusal `formed.rs:1695-1703`. Written: up to 5 degrees cut square with the
  warning, more refused naming the face.
- **G4 The square-to-round's Flat Pattern.** "Fans in the CLI fixture, a square-to-round, and
  edges meeting inside a face (mitcad#2600)" says its Flat Pattern is `invalid` (open in
  mitcad#2883), then that the point placement was fixed. The fixture expects it valid in one
  region without diagnostics (`tools/cli/tests/sheet_convert_triangulated.json:50`, with its
  comment at line 32 of that block). Written: valid in one region.
- **G5 Spline faces in the exact development.** "Cylindrical and conical faces (mitcad#2435)"
  says a spline face that bends one way "is no surface the sheet develops yet"; "Mitred cuts
  and eccentric cones (mitcad#2491)" develops spline or ruled faces whose lines meet at one apex
  (eccentric cones). Code: `core/model/src/sheet/folded/curved.rs` (module notes at the top:
  faces that bend two ways refused; `SheetEmbedding::ObliqueCone` for cones of generators
  through one apex). Written: cylinders, cones (or surfaces within 1e-6 mm of them) and
  eccentric cones develop exactly; other spline faces are refused by the exact development
  (the triangulated one takes them).
- **G6 Strip edges meeting between the strip's ends.** mitcad#2558 says refused (until
  mitcad#2574); mitcad#2574 splits the strip into two fans; mitcad#2600 refuses only a meeting
  point inside a face that no grid line across runs through. Code:
  `core/model/src/sheet/folded/triangulated.rs:1360` (stretch refused) and `:2254` (point inside
  a face refused). Written: split into two fans; the two refusals.
- **G7 Closed loops of formed bends.** mitcad#2962 refuses formed bends that close a loop;
  mitcad#4514 and #4602 take split bends and window-split panels as one bend / one panel. Code:
  `formed.rs:282` ("the formed bends of the body close a loop: a flat sheet cannot fold into
  it") after the pieces are merged. Written: pieces merged first; a real loop refused.

# Fragments in other topic files

## Group A



| File | Section | Paragraph starts | Decision |
|---|---|---|---|
| core.md | Discard History (mitcad#3720) | "- **Left alone:** linked and library components … sheet metal bodies (`sheet_bodies`)" | keep (describes Discard History) |
| core.md | Adding a feature in the middle of the timeline | "- Not with a Face's inline rules (`sheet_face` with a `rules` definition)" | keep (describes the insert) |
| core.md | Notices | "- **Sheet metal.** The `sheet_state` query's `notices`" | keep (core's list of notices by area; the fact is repeated in the sheet_state entry) |
| drawing-views.md | Drawing picks on edges and faces stored as splines (mitcad#3178) | "`tools/cli/drawing-sheet-picks-reported-test.py` … a `sheet_face` of lines, arcs" | keep (a test's design) |
| import-export.md | .ipt import | "Sheet-metal faces, flanges on one edge and cuts through the sheet replay as `sheet_rules`" | keep (describes the import) |
| build.md | Panelize's Sheet Parts (mitcad#3337) | "- **Its sheet rules.**", "- **Each panel's sheet.**" | keep (describes Panelize) |
| dress-ups.md | Fillet and Chamfer on sheet corners away from bends (mitcad#3456) | "An ordinary `fillet` of constant radii … (`sheet_reference` names each as a `corner` …) … `sheet_state` is `valid`" | keep (describes fillet/chamfer; linked from #ordinary-features-on-a-sheet-body) |
| solid-features.md | Mirrors and patterns of sheet metal bodies (mitcad#1450) | "- **As a new body** … `sheet_reference` reads the domain inside them", "- **A sheet holding a fillet or chamfer overlay** … `source` in `sheet_state`", "The sheet's state is invalid as before (`sheet_state` says why)." | keep (describes mirror/pattern of bodies; linked from #patterns-mirrors-and-copies-of-sheet-bodies) |

No link replacements needed from group A.

## Group B1



| File | Section | Paragraph | Decision |
|---|---|---|---|
| import-export.md | .ipt import | "Sheet-metal faces, flanges on one edge and cuts through the sheet replay as `sheet_rules` … `sheet_flange` and `sheet_cut` …" | keep (the import's mapping; mentions `sheet_flange`) |

`sheet_flange_profile` and `sheet_flange_corners` have no fragments in other topic files.

## Group B2



| File | Section | Paragraph starts | Decision |
|---|---|---|---|
| dress-ups.md | Fillet and Chamfer on sheet corners away from bends (mitcad#3456) | "An ordinary `fillet` of constant radii…" (names sheet_bend, sheet_fold, sheet_corner_chamfer) | keep: describes `fillet`/`chamfer` on sheets; our names only listed. The sheet_corner_chamfer entry links to it. |
| drawing-views.md | Drawing picks on edges and faces stored as splines (mitcad#3178) | "…folded by `sheet_fold` or a sheet feature stores…" | keep: describes drawing picks; mention only. |

No edits to other files needed for B2.

Note for the main worker: `sheet_corner_round` is a feature type
(`core/model/src/features/sheet_folded.rs:720`) whose owners.tsv owner is
dress-ups. Its facts in B2's sections (same corners, `radius`, a round at an
arc taking a side whole) are written inside the `sheet_corner_chamfer`
entry. If the main worker wants sheet-metal to hold its main entry, a
heading `### sheet_corner_chamfer and sheet_corner_round` would list both
(listed() splits on " and "); otherwise dress-ups' entry should link here.

## Group C



| File | Section | Paragraph starts | Decision | Replacement |
|---|---|---|---|---|
| holes-machine-elements.md | hole | "A simple hole (no taper, no thread) into one sheet-metal body" | keep | — (the hole's own behaviour) |
| import-export.md | .ipt import | "Sheet-metal faces, flanges on one edge and cuts through the sheet replay as" | keep | — |
| solid-features.md | Body ids of a split's pieces | "`body` is the body split … Sheet-metal cuts (`sheet_cut`) keep the geometric order" | keep | — |
| solid-features.md | Patterns and mirrors of parallel-sketch Sheet Cuts across bends (mitcad#4914) | the whole section: "A `rectangular_pattern` or `mirror` whose objects are a developed `sheet_cut`" through its Test paragraph | move | Replace the section's body (keep or drop the heading as that topic's worker prefers) with: "A `rectangular_pattern` or `mirror` of a developed `sheet_cut` repeats the material it removed, across bends and on both faces: [sheet_cut] (sheet-metal.md#sheet_cut)." |
| dress-ups.md | Fillet and Chamfer on sheet corners away from bends (mitcad#3456) | "An ordinary `fillet` of constant radii…" (lists `sheet_perforate`) | keep | — |
| solid-features.md | An Extrude cut's walls in sheet metal (mitcad#3088) | (not an owners row; read for context) | keep | — (linked from `## Sheet Walls of cuts by other features`; its in-text mention "see "Sheet Walls of Hole and Revolve cuts"" should become a link `[Sheet Walls of cuts by other features] (sheet-metal.md#sheet-walls-of-cuts-by-other-features)`) |

Links out of part-C into other topic files that the main worker must keep valid
if those topics rename headings: `solid-features.md#an-extrude-cuts-walls-in-sheet-metal-mitcad3088`,
`holes-machine-elements.md#hole`,
`sketch-projections.md#profile-references-after-a-sketch-change`,
`../../../../docs/sheet-metal.md#punch-mitcad3121`, `../../../../docs/sheet-metal.md#bead-mitcad2645`.

## Group D



`owners.tsv` has no row for a group D name (sheet_contour, sheet_contour_flange,
sheet_contour_roll, contour_roll_join, sheet_lofted_flange) in a topic file other
than sheet-metal.md. Nothing to move or link.

Fragments of D names in sections other groups own (they hand off what describes
a D name): sheet_contour in "Perforate" (C); sheet_contour_flange in "A flange
on edges that do not meet (mitcad#4051)" (B1) and "Tear bend relief, and Contour
Flange's sizes in the view (mitcad#4052)" (B2).

## Group E



All kept: each describes the other topic's own command or feature and only mentions
an E name. No edits to other files are needed.

| File | Section | Paragraph starts | Decision |
|---|---|---|---|
| drawing-views.md | A Flat Pattern view turned to its other side (mitcad#4781) | "other side of its blank when its Flip changes …" / "A `set_flat_pattern` that keeps the side and the fixed panel …" | keep |
| drawing-views.md | What is drawn in a Flat Pattern view follows its blank (mitcad#4827) | "Another fixed panel (`set_flat_pattern` `stationary`; …" | keep |
| drawing-views.md | Drawing picks on edges and faces stored as splines (mitcad#3178) | "ends' and a bend arc's radii … `edges` and `flat_pattern` answers" | keep |
| drawing-views.md | Snap to Grid on a drawing's sheets (mitcad#4137) | "a table (`hole_table`, `parts_list`, `bend_table`)" | keep |
| drawing-views.md | A Flat Pattern view's Flip (mitcad#4696) | "The `drawing` query's `flat_pattern` entry has `flipped` …" / "Nothing else changes: the body's Flat Pattern item …" | keep |
| drawing-views.md | Flat Pattern views (mitcad#2280) | "The `drawing` query gives a drawn Flat Pattern view `flat_pattern` …" | keep |
| dress-ups.md | Fillet and Chamfer on sheet corners away from bends (mitcad#3456) | "tangent line joins … `sheet_unfold`, `sheet_refold`, … `flat_pattern`, … `bend_table`" | keep |
| manufacturing.md | Tears on the cut sheet and in Flat Pattern views (mitcad#4188) | "The `drawing` query's `flat_pattern` adds `tears`" | keep |

Note for the drawing-annotations topic: the `bend_table` table annotation
(`add_drawing_annotation`) is described in sheet-metal.md
`#bend-notes-and-bend-tables-on-drawings` (it was in the old "Bend Order" section);
that topic may link to it.

## Group F



| File | Section | Paragraph starts | Decision |
|---|---|---|---|
| core/model-api/src/reference/manufacturing.md | Cut sheets | "A **part** is a body seen along the normal …" (the sentence "Parts are moved and turned by hand, or nested by `nest_cut_sheet` ([Cut sheets: kerf compensation and nesting] (sheet-metal.md#cut-sheets-kerf-compensation-and-nesting))") | keep; only the link changes: `[nest_cut_sheet] (sheet-metal.md#nest_cut_sheet)` (the old anchor is gone) |
| core/model-api/src/reference/manufacturing.md | Cutting a cut sheet with a plasma torch (mitcad#2553) | "**Nesting.** `add_cut_sheet` takes `gap` …" | keep (describes `add_cut_sheet`'s `gap`) |

Notes for the main worker / the manufacturing topic (not moved, as these are
manufacturing's names): F's general section keeps `### Kerf compensation of cut
sheets` (`add_cut_sheet` / `edit_cut_sheet` `kerf`, `export_cut_sheet`'s
compensation) and `### Marks and profile layers` (`add_cut_sheet_parts` /
`edit_cut_sheet_part` `marks`, `export_cut_sheet` layers). These were in the
sheet-metal text before the move. The manufacturing topic (mitcad#5307) may take
them into its `add_cut_sheet` / `add_cut_sheet_parts` entries and link back.

## Group G



| File | Section | Paragraph's first words | Decision | Replacement |
|---|---|---|---|---|
| `core/model-api/src/reference/holes-machine-elements.md` | `## Fused nuts' mounting holes and the example panel (mitcad#4189)` | the whole section (from "`sheet_convert` across formed bends, or of a plate, keeps the mounting" to the Tests paragraph ending "…`tools/cli/ctests/sheet-convert-formed-4189.cmake`.") | move (it describes only `sheet_convert`) | Replace the section's body with: "Convert to Sheet Metal keeps the mounting hole of hardware fused into the sheet where the body has a trace of it, and warns where it has none: [sheet_convert] (sheet-metal.md#convert-to-sheet-metal-walls-that-meet-items-set-aside-and-countersinks)." (The heading has a ticket number; the holes topic's own branch renames or drops it; if the heading is kept, its manifest row stays.) |

Facts of other topics found in group G's sections (not moved anywhere by G):

- `sheet-metal.md` lines 4622-4640 (old "Fans in the CLI fixture …", **Fans thickened**): Thicken
  thickening part by part and `new_body` keeping one body are already in
  `sweeps-surfaces.md` (the Thicken paragraph after "Refused: a thickness of 0"). The surface
  loft giving each face its own degenerated edge where open sections meet at an inner joint of
  each (not only at their ends) is not stated in `sweeps-surfaces.md`; the sweeps-surfaces topic
  may want it in the loft entry. In the new `sheet_convert` entry it is only named as how the
  test fixture's fans are made.

# Heading map: old heading and its new anchor

```text
Face options: thickness side and Bend Edges (mitcad#3128)	face-thickness-side
Face Bend Edges: partial-width bends and several bends in one feature (mitcad#3381)	face-bend-edges
Face Bend Edges: a partial-width bend that starts at the sheet's edge (mitcad#3570)	face-bend-edges
Sheet rules and base Face	sheet_rules
Sheet-metal command UI and Flat Pattern DXF	the-sheet-metal-command-ui
A Face with rules of its own	face-rules-of-its-own
Picks as semantic references	sheet_reference
The edges of stored corners (mitcad#1766)	sheet_corner_edges
Sheet bodies for the browser	sheet_bodies
A tab through a slot (mitcad#5004)	flange-walls-that-meet-other-walls
Sheet Parts options: picked flange sizes, corner shapes, double bend shapes, chamfer by angle (mitcad#3125)	flange-sizes-from-picked-geometry
Diagonal corners, corner rounds at an arc, sheet corners by where they run (mitcad#3520)	flange-corner-shapes
Lips at Diagonal corners, a bend relief beside a whole edge's end, an import's blocker in the Flat Pattern (mitcad#3560)	flange-corner-shapes
A flange's sizes in the view (mitcad#3717)	flange-sizes-in-the-view
Pieces of one edge beside a partial flange (mitcad#3726)	flange-an-edge-in-several-pieces
One side where a flange's relief continues the outline (mitcad#3877)	flange-a-straight-run-and-the-reliefs-at-the-edges-ends
A flange on edges that do not meet (mitcad#4051)	flange-several-edges
Trim Walls to Bend corners; the `.f3d` round, tear and unmitred flange corners (mitcad#4385)	flange-corner-shapes
A Flange beside a Tear-relieved flange keeps the neighbour's bend whole (mitcad#4415)	flange-a-straight-run-and-the-reliefs-at-the-edges-ends
Walls of one sheet that meet (mitcad#1409)	flange-walls-that-meet-other-walls
Corner joints of a closing flange (mitcad#1410)	flange-the-joint-of-a-closing-wall
A flange's profile sketch (mitcad#1648)	flange-profile-sketch
A flange along a straight run (mitcad#2117)	flange-a-straight-run-and-the-reliefs-at-the-edges-ends
A flange on several edges (mitcad#1872)	flange-several-edges
A lip on the top edge of a wall (mitcad#2445)	flange-a-lip-against-a-wall-across-the-edges-end
What a Join gives up to stay sheet metal (mitcad#5177)	sheet-metal-bodies
Extend and Joins that stay sheet (mitcad#3117)	sheet_extend
Corner Seam and Rip (mitcad#3123)	sheet_corner_seam
A double bend's Extend: faces of different spans (mitcad#3266)	sheet_bend
Corner Seam over bends and Rip at a picked point (mitcad#3378)	sheet_corner_seam
Tear bend relief, and Contour Flange's sizes in the view (mitcad#4052)	sheet-metal-bodies
Bend reliefs beside a bend past its Tear slit: relieve-ends, Fold, Bend Edges (mitcad#4484)	sheet_fold
Fold lines ending on relief notches (mitcad#4595)	sheet_fold
Folded sheet features	sheet_flange
Corner relief	sheet_corner_relief
Corner relief at flange corners (mitcad#2342)	sheet_corner_relief
Sheet Cut from a sketch parallel to its face, on one face or two (mitcad#4772)	sheet-cut-a-developed-cut-across-bends
Punch	sheet_punch
Punch: forms of components and vertices as points (mitcad#3265)	sheet_punch
Sheet Walls of Hole and Revolve cuts (mitcad#3377)	sheet-walls-of-cuts-by-other-features
The warning of a cut saved before Sheet Walls (mitcad#3729)	sheet-walls-of-cuts-by-other-features
Straight sheet cut through all on both sides (mitcad#4697)	sheet-cut-straight
Cut across bends	sheet_cut
Perforate	sheet_perforate
Bead	sheet_bead
Sheet Cut to a plane (mitcad#2675)	sheet-cut-to-plane
Contour Roll along a path (mitcad#5243)	sheet_contour_roll
Contour Roll (mitcad#3126)	sheet_contour_roll
Contour Flange on an edge (mitcad#3127)	sheet_contour_flange
Contour Roll joined to a sheet's edge (mitcad#3216)	sheet_contour_roll
Contour Flange's options (mitcad#3317)	sheet_contour
Contour Flange along chains and loops of edges (mitcad#3380)	sheet_contour_flange
Contour Flange, Convert to Sheet Metal and Perforate	sheet_contour
Contour Flange	sheet_contour
Lofted Flange (mitcad#2512)	sheet_lofted_flange
Lofted Flange: holes, bends and the approximate development (mitcad#2560)	sheet_lofted_flange
Lofted Flange: corner reliefs where bends meet in a point (mitcad#2576)	sheet_lofted_flange
Lofted Flange: Sheet Cut, notches, Flange and Hem (mitcad#2575)	sheet_lofted_flange
A Flat Pattern seen from the side Seen From names (mitcad#4967)	seen-from-and-the-drawings-frame
Bend tables and unfold equations (mitcad#3122)	sheet_rules
`sheet_bend_table` query	sheet_bend_table
In the application	sheet_rules
Bend Order (mitcad#3124)	bend-order
Bend Order on a Flat Pattern shown in the view (mitcad#3379)	flat_pattern
Unfold and Refold of a curved sheet panel (mitcad#3393)	sheet_unfold
Sheet Unfold, Refold and Flat Pattern	sheet_unfold
Flat Pattern	flat-pattern
Showing the Flat Pattern	showing-the-flat-pattern
DXF export	dxf-export
Bend table export	bend-table-export
Sheet process profiles (mitcad#1939)	sheet-process-profiles
Allowance methods	allowance-methods
A fold's own allowance	a-folds-own-allowance
Commands by profile	sheet_process
Output layers	output-layers
Finger Joint	finger_joint
T-Nut Slot	t_nut_slot
Cut sheets: kerf compensation and nesting	nest_cut_sheet
Kerf bends (living hinges)	kerf-bends-living-hinges
Flat Pack	flat_pack
Standard boxes	add_standard_box
Die lines	die-lines
Marks, profile layers and Flat Pack editing (mitcad#1939)	marks-and-profile-layers
Convert to Sheet Metal across formed bends (mitcad#2962)	convert-to-sheet-metal-across-formed-bends
Formed bends with trimmed ends and return folds (mitcad#3830)	convert-to-sheet-metal-across-formed-bends
Formed bends with holes inside them and ends off square (mitcad#3886)	convert-to-sheet-metal-across-formed-bends
Formed sheets with closed corners, hardware and countersinks (mitcad#4088)	convert-to-sheet-metal-walls-that-meet-items-set-aside-and-countersinks
Formed bends whose ends are not straight, or split by a cut-out (mitcad#4514)	convert-to-sheet-metal-across-formed-bends
Formed bends and panels split by a window, ends cut at a slant (mitcad#4602)	convert-to-sheet-metal-across-formed-bends
Ends bevelled more than 5 degrees stay refused (mitcad#4668)	convert-to-sheet-metal-across-formed-bends
Convert to Sheet Metal	sheet_convert
Cylindrical and conical faces (mitcad#2435)	convert-to-sheet-metal-cylindrical-and-conical-faces
Approximate development by triangulation (mitcad#2442)	convert-to-sheet-metal-approximate-development-by-triangulation
Holes, faces cut out of their surfaces and fans in the triangulation (mitcad#2558)	convert-to-sheet-metal-approximate-development-by-triangulation
Edges meeting midway, and planes with cones in the triangulation (mitcad#2574)	convert-to-sheet-metal-approximate-development-by-triangulation
Fans in the CLI fixture, a square-to-round, and edges meeting inside a face (mitcad#2600)	convert-to-sheet-metal-approximate-development-by-triangulation
Mitred cuts and eccentric cones (mitcad#2491)	convert-to-sheet-metal-mitred-gores-and-eccentric-cones
One-body elbows and cones of several faces (mitcad#2559)	convert-to-sheet-metal-mitred-gores-and-eccentric-cones
```

# Review and its fixes

A fresh review sampled the contradictions (27 of them, every group) against
the code and 10 old sections by hand, and scanned the whole old text for its
code spans, quoted texts and numbers. Fixed before the bundle:

- **An Extrude Join that runs into another wall at an angle** (Sheet-metal
  bodies > Extrude Joins on a sheet): the text said it is refused; the code
  makes the body an ordinary solid with the reason `the added material runs
  into … at an angle; to join two walls at a corner, use Corner Seam` and the
  Extrude's remark `This body stops being sheet metal: the added material
  runs into … at an angle. To join two walls at a corner, use Corner Seam
  with Extend Corner, or add the material with Face or Extend.`
  (`core/model/src/sheet/rederive_words.rs`, `Misfit::RunsInto`,
  `Found::reason`, `Found::remark`). The text says so, and the remark table
  has its row.
- **The `.ipt` corner sets read by their names together** (old lines
  1722-1726, B1-ipt-import above): no reference file held it after the
  rewrite. It is in sheet_flange > Flange: corner shapes, beside the `.ipt`
  import's Diagonal corners (`core/ipt/src/naming.rs`, `Naming::edge_set`).
- `sheet_state` lists the answer's `schema` and `algorithm` fields
  (`core/model/src/sheet.rs`, `SheetState`).
- A report folder name left in the tests of Flange: sizes in the view is
  dropped (report number).

Left as minor: the tray's numbers repeated in the prose and the tests list
of Flange: corner shapes, and two possible additions that the old text did
not have either (the check refusals of `sheet_corner_relief`, the messages
of each kind of fillet or chamfer overlay).
