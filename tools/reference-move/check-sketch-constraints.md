<!-- SPDX-License-Identifier: MIT -->
# Completeness check: sketch-constraints

The rewrite of `core/model-api/src/reference/sketch-constraints.md` (mitcad#5296)
against the old fragments, as `move.py` placed them (fix-5291 at 48528e890e,
rebuilt from `origin/dev` at eb8a478211). For each old fragment: every fact is in
the new text, or it is listed below as dropped (history, a ticket or report
number, or a mention of how things were before).

## The names this topic owns

`owners.tsv` gives the topic four names. Every fragment that names them is in
this file; no other topic file names them (`grep` over `reference/`), so no
other file needed a link in their place.

| Name | Old fragments | New main entry |
|---|---|---|
| `sketch.add_equal_spacing` | "Equal spacing in sketches" (row) | "Equal spacing in sketches" (row) |
| `sketch.edit_equal_spacing` | "Equal spacing in sketches" (row) | "Equal spacing in sketches" (row) |
| `sketch.auto_constrain` | "Auto Constrain of a sketch (mitcad#2019)" (row), "Auto Constrain and the tangent handles of fit point splines (mitcad#4567)" (prose) | "Auto Constrain of a sketch" (row) with its subsections "Phase 1, relations", "Phase 2, dimensions", "Auto Constrain and fit point splines" |
| `set_sketch_dimensions_shown` | "Show Dimensions of a sketch (mitcad#1772)" (row) | "Show Dimensions of a sketch" (row) |

### Equal spacing in sketches

| Old fact | Where now |
|---|---|
| One constraint keeps successive intervals equal; no copies, construction lines, chains of dimensions, sizes not bound; code `spacing.rs`, solver equations | intro paragraph |
| The definition example (`equal_spacing`, `spacing` dimension) | "In the definition" example |
| `anchors`: at least three, in order; point, circle/arc centre, line midpoint; nothing else; two anchors for one point refused | `anchors` bullet (added from the code: an anchor listed twice is refused, `spacing.rs` `check`) |
| An arc's moved centre leaves its ends where the solve can keep them | `anchors` bullet |
| `mode` table and the note on signed offsets, nothing across, alignment separate | `mode` bullet |
| The common spacing dimension: free unless one drives, positive, at most one, removing it or the constraint | common spacing bullet |
| `sketch.add_dimension` with `spacing`, measured first interval; `set_dimension`, `remove` | common spacing bullet |
| Order: stored, never sorted by later edits; directional ones sorted unless `keep_order`; two anchors at one place refused; point-to-point keeps the order | order bullet |
| Deleting an anchor's entity; a chain left with fewer than three, or without its direction, removed | deletion bullet |
| Refused: anchors of one sketch pattern; implied or contradicting | refusal bullet (added from the code: the message "the equal spacing would over-constrain the sketch: …", `spacing.rs` `require_spacing_needed`) |
| A copy of all anchors copies the constraint; a turned copy drops a horizontal or vertical one | copy bullet |
| The two command rows (fields, defaults, undo steps, `made`) | the command table (added from the code: `sketch` field, `text` is where the dimension's value goes, `driven` wins over `spacing`, `edit_equal_spacing`'s `made`, its refusal for a non-spacing, a non-`along` mode drops the direction; `core/model-api/src/sketch.rs` `C::AddEqualSpacing` and `C::EditEqualSpacing`, `spacing.rs` `edit_equal_spacing`) |
| Dropped | "(mitcad#221)" |

Added links: the inactive rule and the placed-value rule, which the other
sections of this file state for equal spacings; an equal spacing is never
removed for a new constraint (from "A constraint that replaces one it makes
redundant"). JSON examples of both commands added (the schemas' examples).

### Show Dimensions of a sketch (mitcad#1772)

| Old fact | Where now |
|---|---|
| The command row: fields, undo steps, nothing recomputed, refusals | the row, unchanged |
| The row's Show Dimensions draws the sketch's dimensions while shown and not edited | first bullet |
| Display state as View › Show's; definition and light bulb unchanged; kept in the file as `display.sketch_dimensions`, left out while none; per user in a project; an undo step the versions leave out | first bullet (the link to "View › Show of the whole design" became a file link with the section's name, so that the app-and-agents rewrite may rename it) |
| A design saved before it opens with none | first bullet, as "A design without the entry opens with none" |
| Allowed in read-only documents | first bullet |
| The `document` query's `display.sketch_dimensions` | second bullet |
| Tests | unchanged |
| Dropped | "(mitcad#1772)", "GitHub mitcad/Mitcad#306" |

An example of the command was added (the schema's).

### Auto Constrain of a sketch (mitcad#2019)

| Old fact | Where now |
|---|---|
| Purpose, one undo step `Auto Constrain <sketch>` | intro |
| The row: fields, defaults, ranges, result fields and `summary` | the row (added from the code: the length tolerance must be greater than zero, `auto_constrain.rs` `auto_constrain`) |
| The two examples | unchanged |
| Phase 1's twelve steps in order | "Phase 1, relations" (checked against `auto_constrain.rs`: `join_ends` … `origin_and_axes`, the same order) |
| A candidate is tried on a copy and kept only when it takes freedom away, counts do not rise, points and radii stay within the tolerance; refused ones skipped silently; angle relations within the angle tolerance only when nothing moves; only what is not fully constrained; `entities` scope | the paragraph after Phase 1, now said for both phases (as the old text said "each kept only when …" for phase 2 and the mitcad#4567 fragment said "The trial check (both phases)") |
| Phase 2: driving dimensions with the geometry's values, each kept only when it takes freedom away; sizes, corner angles, positions | "Phase 2, dimensions", steps 1, 2 and 4 |
| Placement of values; the origin and axes made when needed and taken away when unused | after Phase 2 |
| Code and tests | the Code/Tests paragraph |
| Dropped | "(mitcad#2019)", "(mitcad#260)" |

Added from the code: the refusals of `relations` and `dimensions` both false
(`sketch_auto_constrain.rs`) and of the tolerances (`auto_constrain.rs`).

### Auto Constrain and the tangent handles of fit point splines (mitcad#4567)

| Old fact | Where now |
|---|---|
| Auto Constrain also dimensions the tangents the solve has free; a fit point is free when an active handle constraint or a driving handle dimension names a handle; other tangents stay automatic or their own | "Auto Constrain and fit point splines", "Free tangents" |
| Phase 2: between the corner angles and the positions | "Phase 2, dimensions", step 3 (checked: `handle_dimensions` runs between `corner_angles` and `positions`) |
| Which handle; `handle_length` then `handle_angle` to the x axis, the y axis when level; values measured; each kept only when it takes freedom away; level/upright gets only its length; a length or equal gets only its angle; two sides count once; a second run adds nothing | "Their dimensions" |
| Values placed as for lines; length beside the middle, angle on the bisector | "Their values" |
| The trial check keeps every fit point spline's shape: 33 places, the tolerance plus the farthest fit point move; why | "Shape" |
| With `entities` only the selected splines' handles; `relations` alone adds none | "Their dimensions" |
| `added` counts `handle_length` and `handle_angle` | "Their dimensions" |
| Code and tests (`handle_dimensions`, `free_handles`, `named_side`, `SplineShape`, `Run::keeps_splines`; three test files, Floating and Docked) | the Code/Tests paragraph |
| Dropped | "(commands-2.md, "Auto Constrain of a sketch")" (now the same section), "GitHub mitcad/Mitcad#1597", "(mitcad#3619)" |

### Auto Constrain holds every fit point tangent (mitcad#4728)

This section and two edits of the mitcad#4567 fragment reached `dev` after the
first rewrite (`dev` at 594c7b01be). The merge rebuilt the topic files from
`dev` (`move.py --rebuild`), kept this file's rewrite, and carried the new text
into it by hand:

| Old fact | Where now |
|---|---|
| With `dimensions`, Auto Constrain also holds the tangents no handle relation frees; the solve takes them as given (no freedom) while a handle drag could change them | "Free tangents" and the subsection "Auto Constrain holds every fit point tangent" |
| After the positions; on the handle after its fit point (before at an open end); `handle_length` and `handle_angle` to the x axis (y for a level handle); placed as the free ones | "Phase 2, dimensions" step 5; the subsection "Auto Constrain holds every fit point tangent"; "Their values" |
| Tried together; kept when the trial adds no freedom (may stay, also at 0), no redundancy or conflict, keeps points and shapes (`Run::holds_as_held`) | the subsection "Auto Constrain holds every fit point tangent"; the exception in the paragraph on candidates and in Phase 2's intro |
| An end a `tangent` holds: length alone first, then both; a `smooth` end: none | the subsection "Auto Constrain holds every fit point tangent" |
| Equation curves and splines not the sketch's to change get none; `relations` alone none; `entities` scope | the subsection "Auto Constrain holds every fit point tangent" |
| A second run adds nothing; `added` counts them | the subsection "Auto Constrain holds every fit point tangent" |
| The handle drag (`handles[].drag`: `fixed`, `turn`, `length`; the refusal; the status line) | named in the subsection's last bullet with a link to sketch-geometry.md's "Tangent handles of fit point splines", which `dev` changed in the same edit and which owns `handles` and `sketch.set_spline_tangent`; the status line is the application's (app/COMMANDS.md) |
| Code (`hold_handles`, `held_handles`, `try_held`, `handle_places`) and tests (two test files, the UI test) | the Code/Tests paragraph; `spline_tangents.rs` and `SketchController.cpp` belong to the drag, in sketch-geometry |
| The 4567 fragment's "Since mitcad#4728 every other tangent is held too, after the positions" and "(with those of mitcad#4728)" | "Free tangents", step 5 |
| Dropped | "(cloud report #1880, a follow-up of mitcad#4567)", "as in mitcad#4567", "as before" (relations to another handle leave the drag to the solve: the drag's rule, in sketch-geometry) |

`app/COMMANDS.md` cites the section by its name; it is a subsection of the
Auto Constrain entry under that name.

## The rest of the file

The sections that describe no owned name (they describe constraint and
dimension kinds that `sketch.add_constraint` and `sketch.add_dimension` take,
and the rules those commands follow) were rewritten in place. Every fact is
kept; the table lists what was dropped or reworded because it was history.

| Old section | Dropped or reworded |
|---|---|
| Sketch commands (context heading) | The `## Sketch commands` heading (a context heading of `move.py`) gave way to "Adding constraints and dimensions to a sketch"; its subsections are under it. |
| A constraint that replaces one it makes redundant | "without ids since mitcad#1566", "(mitcad#287)", "(mitcad#865)", "refused as before"; the refusal for a partly implied constraint corrected (contradiction 1 below). |
| A constraint only checked | "(mitcad#2184)" |
| Symmetry of circles with fixed radii | "(mitcad#865)", "as before" (twice), "(all designs before)": a constraint without `radii` makes the radii equal. |
| Conflicting constraints | "(mitcad#1566)", "(mitcad#3159, …)": the link to sketch-geometry's "Sketch conflict messages as whole messages" became a file link with the section's name. |
| Placed dimension values follow translated geometry | "(mitcad#2580, GitHub mitcad/Mitcad#739)", "(mitcad#2586)", "(mitcad#2999, GitHub mitcad/Mitcad#1002)" |
| Constraints and dimensions on control polygon segments (mitcad#4706) | the number |
| Radius and diameter switched in place (mitcad#3213) | the number, "GitHub mitcad/Mitcad#792", "(mitcad#231)" |
| A line's or an arc's midpoint as a constraint's point (mitcad#3356) | the number, "GitHub mitcad/Mitcad#1049", "since mitcad#4587, see its section" (contradiction 2), the **Files** bullet ("Old designs have no `:mid` and read as before; a design with one is read by this version on": version history), "Endpoint and whole-curve picks are as before" became "are unchanged by it". |
| Arc sweep dimensions (mitcad#3389) | the number; "Sketches drawn before keep their angle dimensions between construction lines from the arc's centre (mitcad#3320), which still measure up to 180 degrees" became the rule for a sketch whose arc is held that way. |
| Symmetry about a center point (mitcad#3394) | the number, "(GitHub mitcad/Mitcad#1137)", "mirrors as before, and designs written before read as they were" became "A line as `axis` mirrors about the line". |
| Symmetry about a center: imports, drags and 3D sketches (mitcad#3455) | merged into "Symmetry about a center point" (its own heading only said it was a follow-up); "(before: a construction line … Midpoint)" and "The old mapping stays only where …" became the rule for a center joined to one of the points; "now as the wrapped oriented angle", "no longer flips" became present tense. |
| Constraints and dimensions on Fit Point Spline handles (mitcad#3619) | the number, "mitcad#2627" (the link is now by the section's name); "Without such a relation nothing changes: existing designs, … keep their solve" became "the fit point's tangent is not an unknown: … solve without it". Added: a link to Auto Constrain, which dimensions the handles. |
| Tangent distance from a line that cuts the circle (mitcad#3901) | the number; "as before" (three times); "Stored sketches keep what they have" became "Without a side"; the code's note text, which says "now", is quoted as the code has it. |
| A full circle keeps its cap past the radius (mitcad#3971) | the number; "Files with `cap` need this version or later to open" (version history); "measures as before (the side away from the centre)" became "measures on the side away from the centre"; "no longer tells", "now runs" reworded. |
| Where an edge extension's lines cross, as a dimension's point (mitcad#4117) | the number, "(GitHub mitcad/Mitcad#1400)", "is now a point", "A fifth kind of `drawn`" (a count that grows), the citations "commands-2.md …" (the sections are in drawing-annotations.md and drawing-views.md, named in the group's intro), "no longer straight", "still make an angle"; "(the report's other suggestion, not built, since it would change what an existing pair of picks means)" became the rule that a pair of edge picks keeps its meaning. |
| Dragging an ellipse's rim (mitcad#3899) | the number, "GitHub mitcad/Mitcad#1348: … did not change when its rim was dragged: a curve's drag pulled only its points, and the radius goal was a circle's alone" (the bug's history; the purpose is kept in the first sentence), "(see Ellipse axes, mitcad#3684)", "still sends". |
| A new constraint moves the side its earlier constraints let move (mitcad#4245) | the number, "as before (mitcad#4006)", "nothing changes", "Drags and the degrees of freedom are as before" became "do not use this rule"; the paragraph "Before, … Now …" became the present example: the 1.4 mm, 0.7 mm and 6.3 mm moves of the old solve are dropped. |
| The ends of center marks and centerlines as a dimension's points (mitcad#4289) | the number, "(GitHub mitcad/Mitcad#1476)", "are now points", "(mitcad#3526)", "(mitcad#4117)", "(mitcad#1338)", "(mitcad#1693)", the citation "commands-2.md …", "as before" (twice), "Drawings saved before have no such picks and draw as before" (history); "a pick of a centre line whole … is unchanged" became "stays a pick of the line"; "still picks" became "picks". |
| Coincident of a point and a circle, an arc or an ellipse (mitcad#4497) | the number, "(mitcad#2278)", "(mitcad#2277)", "as before" (twice), "is now its stored place"; "started halfway between the two crossings and went to the far one" (the bug) became "stays at the crossing it was placed at". |
| Auto Constrain and the tangent handles of fit point splines (mitcad#4567) | see above |
| Where two edges a view draws cross, as a dimension's point (mitcad#4626) | the number, "(cloud report #1827)", "Before, a dimension reached a round edge only at its centre, a corner or a rim point"; "A plain click and the hover pick as before" became "do not offer it". |
| Tangent of a line and an ellipse (mitcad#4623) | the number, "(cloud report #1819)", "before, it was refused with `an ellipse is tangent only to a circle or an arc`", "the command keeps its name", "(mitcad#3233)", "still", "now with"; "The sketch definition is unchanged" became "The definition is the plain tangent's". |
| Equal spacing in sketches | see above |
| Angle dimensions | "(mitcad#296)", "sketches stored before" became "a sketch that has neither", "as before" (twice). |
| Signed point dimensions | "(mitcad#404)", "(mitcad#409)", "sketches stored before, every import … as before" became "the imports write none"; "so files without signed dimensions are unchanged" (history). |
| Inactive constraints and dimensions | "(mitcad#721.)", "(mitcad#723)" (five times); the note on the logged glyph position moved from the tests paragraph to the view paragraph. |
| Constraints a drawing tool adds automatically | "(mitcad#1024)". Added from the code: the refusal of a `coincident` of two curve ends has its own words, and the person's message starts with `auto constraint: ` while the detail names the id (`auto.rs`). |
| Tangent dimensions between circles | "(mitcad#1540, GitHub #203)". Added: a pointer to the two sections with the other sides. |
| Tangent dimensions to the far side (mitcad#2451) | the number, "(GitHub #646)", "since mitcad#3901", "commands.md's section …" (now a link); added from the code: `tangent_point_distance` takes `outside`, `inside` and `far`, and its refusal text (`def.rs`). |
| Show Dimensions of a sketch (mitcad#1772) | see above |
| Auto Constrain of a sketch (mitcad#2019) | see above |
| ASME callouts and short dimensions (mitcad#2621) | the number, "(… `standard`, above)": the word "above" (the section it pointed at is in another topic), "as before"; "The text inside the circle is as before" became "is laid out as on an ISO drawing". |

## Contradictions decided by the code

1. **A constraint implied only in part** (`sketch.add_constraint`).
   "A constraint that replaces one it makes redundant" said: when only
   unremovable constraints (a dimension, a fixed entity, an equal spacing,
   projected geometry) would do, "nothing is removed and the constraint is
   refused as before". sketch-geometry.md ("Rounded corners of offsets and
   partly implied constraints") says one that raises the count but takes at
   least one degree of freedom away is added. The code: `add_constraint_edit`
   (`core/model-api/src/sketch.rs:1781`) calls `drop_implied`
   (`core/sketch/src/edit.rs:774`), which restores everything and removes
   nothing when it cannot bring the count back, then `require_needed`
   (`edit.rs:752`), which refuses only `implied_in_full`
   (`edit.rs:175`: the redundant count rose and no freedom was taken). So the
   constraint is added, partly redundant. The new text says so.
2. **Dimensions on a midpoint** (`c<n>:mid`). "A line's or an arc's midpoint as
   a constraint's point" listed dimensions among what does not take it, with
   the parenthesis that the distances do. sketch-geometry.md ("Sketch
   dimensions from a line's or an arc's midpoint") lists `distance`,
   `horizontal_distance`, `vertical_distance` and `point_line_distance`. The
   code: `check_new_dimension` (`core/sketch/src/def.rs:2199`) checks a
   dimension's midpoint references and takes them. The new text lists the
   distances among what takes it and links the section.
3. **The over-constraining message** (`sketch.add_dimension`). "A constraint
   that replaces one …" gave the dimension's refusal as "the new dimension
   …" after "the new constraint would over-constrain the sketch: …". The code
   (`core/sketch/src/conflict.rs:390` and `:394`) has both whole messages
   ("… it takes no freedom away, the others already fix all it constrains");
   the new text quotes the constraint's in full and the dimension's start.
4. **An equal spacing implied in part** (`sketch.add_equal_spacing`,
   `sketch.edit_equal_spacing`). "Equal spacing in sketches" said it is
   refused "like other constraints and driving dimensions" when the others
   imply it; with contradiction 1 a plain constraint implied in part is
   added. The code refuses a spacing on any rise of the redundant count:
   `require_spacing_needed` (`core/sketch/src/spacing.rs:453`, OK only when
   `status.redundant.len() <= before`), called by both commands
   (`core/model-api/src/sketch.rs:5619` and `:5636`). The new text says
   "even in part" in the row and the bullet and names the difference.
5. **What Auto Constrain tries** (`sketch.auto_constrain`). "Only what is not
   fully constrained is tried" (the 2019 fragment) and the handle dimensions
   of the 4567 fragment: the code skips that check for a handle
   (`core/sketch/src/auto_constrain.rs:747-751`: its fit point and spline can
   be fully constrained while its tangent is free). The new text names the
   exception.

Contradictions 4 and 5 were found by the review (a fresh session) and fixed
before the bundle.

No other fragments disagreed: the equal spacing rows, the schemas
(`core/mcp/src/schemas/sketch.rs`, `document.rs`) and the code agree on
fields and defaults; Auto Constrain's phase order and `angle_tolerance`
range agree with `auto_constrain.rs`; the tangent dimensions' sides agree
with `def.rs`.

## Sections of other topics kept here

`move.py` placed six sections here that describe drawings, a sketch drag and
the assembly solver. A topic branch edits other topics' files only for links,
so they stay in this file, rewritten to current behaviour, at its end:
"Dragging an ellipse's rim" (`sketch.drag`, sketch-geometry), "A new constraint
moves the side its earlier constraints let move" (assemblies), and under
"Drawing dimensions to drawn points" the three drawing picks and "ASME callouts
and short dimensions" (drawing-annotations). A follow-up moves them once the
topic branches are in `dev` (mitcad#5359).

mitcad#5359 moved them:

- "Dragging an ellipse's rim": to the end of `sketch-geometry.md`, as it
  was; the `sketch.drag` row links to it there.
- "A new constraint moves the side its earlier constraints let move":
  merged into the "Which side is placed first" bullet of `assemblies.md`
  ("How constraint sets recompute"), which said the older, shorter rule
  (the side related first stays); the code (`RigidSystem::place`,
  `taken_off`) decides by the rows a move takes off first, so the bullet
  now says that, with the iteration rule, the example, the code and the
  tests.
- "Drawing dimensions to drawn points" and its four subsections: removed.
  Each was a link to `drawing-annotations.md` ("Picks of drawn lines",
  "Picks on drawing views", "What a click picks", "ASME layout") with a
  code and test list that those entries already have, test for test. The
  code comments and `app/COMMANDS.md` lines that named the old headings
  name those entries.

## Links and pins

- Anchors into this file that carried a ticket number were rewritten in
  `app/COMMANDS.md`, `app/COMMANDS-2.md` and, links only, the eight links
  of `sketch-geometry.md` into this file (their `-mitcad<N>` suffix dropped;
  the rest of that file is its topic's). Every other anchor and every
  section name cited elsewhere (code comments, app docs) is a heading that
  stays. A replay of `core.mcp`'s manifest and link tests on the merged
  tree finds no heading without its row and no broken link.
- No `model_reference {"section": …}` string and no test names a heading of
  this file.
- The new headings have rows in `manifest.tsv` (source `-`, by `hand`).
