<!-- SPDX-License-Identifier: MIT -->
# Completeness check: the sketch-geometry topic

The rewrite of `core/model-api/src/reference/sketch-geometry.md` into one
entry per command, query and feature type (mitcad#5295, phase B of
mitcad#5290) checked against the old text (the topic file as the move
left it, commit 1d53eac8ad). For each old section and table row: each
fact, kept (and where), or dropped (history, a fixed bug's note, a
duplicate), or left to another topic. Then the contradictions settled
by the code, and the map of old headings to new ones.

## Moves outside this file

- Three sections the move had put here belong to other topics and moved
  verbatim to the end of their topic files (their manifest rows name the
  new topic): *A modelled thread whose face no longer fits its size* to
  `holes-machine-elements.md` (as a `##` section; its "above" became a
  link to *A thread's fit to its face: warnings*), *Offset Face lowering a
  face between walls* and *Offset Face past the edge of a narrowing face
  beside it* to `face-features.md`. `owners.tsv` names those topics for
  their rows (corrected from `sketch-geometry`).
- Slice A's *Evaluation and profile regions of a sketch* and slice G's
  sketch-wide parts (from *The sketch's axes and origin as entities* to
  *Reported designs of sketch, sheet and pattern edits*) are `###`
  sections of `## Sketch-wide behaviour`, between `## Feature
  definitions` and `## Sketch commands`, not `####` parts of `### sketch`:
  `core/mcp`'s feature answer gives the definition's whole section, which
  must stay under `reference::LIMIT` (64 KiB; `### sketch` is about 60
  KB). The definition's intro links the section and lists every stored
  field in a table, which the brief answer (the intro only) keeps.
- Sections of other topics stay in their topic files, as `owners.tsv`
  (its `topic` column) places them: the four sections of
  `sketch-constraints.md` about `sketch.add_constraint` and
  `sketch.set_diameter` (*A constraint that replaces one it makes
  redundant*, *A constraint only checked*, *Radius and diameter switched
  in place*, *Constraints a drawing tool adds automatically*) are
  unchanged there, and this file links them in one line under *Constraint
  commands in sketch-constraints.md*; where slice K's check below says
  "kept → " one of those four headings, the fact is in that section of
  `sketch-constraints.md`. Likewise the `sketch.offset` chain bullet and
  the `sketch.blend_curve` model-edge part of `sketch-projections.md` and
  the `sketch` row of `core.md`'s Queries table stay as the move left
  them (this file's entries say the same of their commands; those
  topics' rewrites replace their copies with links).
- Left as they are: the projection behaviour in `sketch-projections.md`
  (the projection commands' rows link to it), 3D sketches in
  `sketch-3d.md`, the constraint and dimension types in
  `sketch-constraints.md`, and the tutorial bridge's own `sketch` row in
  `app-and-agents.md` (a different reader of the design; its `query`
  header makes the tools count it as a second `sketch` row: for that
  topic to settle).
- Carried from `dev` after the rewrite (mitcad#4728's edits of the old
  "Tangent handles of fit point splines"): the handles' `drag` kinds
  `turn` and `fixed`, `length` also for a driving `handle_angle` or a
  handle relation to a line, relations to another handle left to the
  solve, and `sketch.set_spline_tangent`'s refusal of a handle whose
  length and direction are held (with its message): kept → *Tangent
  handles of fit point splines* and the `sketch.set_spline_tangent` row;
  the new section on Auto Constrain is in `sketch-constraints.md`, where
  the move placed it.

## Completeness, slice by slice

### A: the `sketch` feature definition

#### Slice A: completeness check of the old `### sketch` (old lines 7-848)

One old heading: `### sketch` (under `## Feature definitions`). New entry:
`### sketch` with `####` subsections (named below). Ticket numbers removed
everywhere (mitcad#783, 2107, 3235, 4623, 2114, 3394, 3491, 445, 2451,
3901, 3389, 3213, 3766, 4248, 1047, 232, 736, 998, 1265, 389, 2921,
2197, 2551, 1177, 1946, 3554, 414, 1993, 416, 3875, 2930, 473, 929, 664,
4328, 1750, 1969, 677, 2693, 2007, 2058, 358, 641, 890, 1171, 2277, 1774,
1786, 3977, 4014, 4016, 2278, 3847, 3902, 360, 361, 1755, 1234, 1938,
1244, 1246; GitHub #766, #432, #471, #570, #314, #569).

##### Intro and example

- JSON example → kept verbatim.
- Code in `core/sketch/`; mm and radians; ids picked by the sketch commands → kept (intro).
- Added from code: lists are left out when empty (serde `skip_serializing_if`, `def.rs:390-462`).

##### `plane`, `plane_link`, `frame`, `placement` → "Plane, origin and frame of a sketch"

- `xy` default, `xz`, `yz`, construction plane `F5`, planar face `{face, body}` (body optional), frame as in References to geometry → kept.
- `placed` frame added by the face edit, carried when an earlier edit tilts the face, link → kept.
- Cylindrical/conical face with `developed.angle`, link → kept.
- `plane_link {source, target}`, `projections` may have `link` → kept.
- `frame`: own frame in plane's (x, y, normal) coordinates; imports keep exact transform; Create Sketch stores upright frame (`sketch.create` `upright`) → kept.
- `placement` {offset, x, y, angle, flip} each optional, link Redefine Sketch Plane → kept (+ `placement.rs`).
- Added from code (`def.rs:437-442`): `origin` field, short, link to the origin section (slice P owns its detail).

##### `entities` → "Points and curves of a sketch"

- One id space `p<n>`/`c<n>`, curves refer to points, shared point joins → kept.
- line (start, end, centerline); circle (center, radius, start_angle radians, seam of cylinder, default 0 = x axis, import sets it); arc (center, start, end, ccw); ellipse (center, major end point, minor_radius); elliptical_arc (+start, end); spline (degree, control, optional weights, knots, default clamped uniform on [0,1]); fitted_spline (points, cubic; closed: runs back, listed once, C2, no ends, ≥3 points; tangents, link); conic (start, end, apex shoulder, rho 0..1, link) → kept.
- Flags construction, fixed, reference, axis "x"/"y" + link → kept.
- Positions/radii last solved, start of next solve; any reasonable positions → kept.

##### `constraints` → "Constraints of a sketch"

- k-ids shared with dimensions → kept (also patterns, offsets: same numbering, from `offset.rs` "sharing the numbers of constraints").
- coincident (point, entity); add_constraint merges two curve ends, link; on a derived offset's curve/point holds on exact offset → kept (link now to "Offsets of a sketch").
- horizontal/vertical (line); horizontal_points/vertical_points (a, b) → kept.
- parallel, collinear → kept; fields `a` line, `b` added from `def.rs` check_kinds.
- perpendicular: kinds, line through centre on extension, two circles `|c1c2|^2 = r1^2 + r2^2`, 1 dof, crossing on extension for arcs, common centre conflicts, ellipses/conics/points refused, spline only with a line (either order, link) → kept; refusal texts added (decision 2).
- tangent/smooth with optional `at`: end at that point (joined, else nearer end), tangent at both ends, same spline both ends `at` → smooth where it closes → kept. "Without `at` (older designs), at the point the curves share or their nearest ends" → kept as "Without `at`, …" (history word dropped).
- elliptical arc only with spline at its ends; ellipse/elliptical arc with circle/arc (contact rules: point both hold, shared end, `at`, else nearest touching, contact moving); line with full ellipse (link); ellipse no other tangent → kept, corrected by the code (decision 1); refusal texts and two-lines refusal, self-tangency rule added from code.
- equal (lines; circles and arcs; ellipses by minor radius) → kept.
- concentric (a, b), midpoint (point, curve) → kept.
- symmetric (a, b points or curves; axis line or centre point, link; radii default true for two circles/arcs, link; centres default true for two arcs about a line, false leaves centres free, link) → kept; "two points or two curves" from code.
- equal_spacing (anchors, mode, direction, link) → kept.

##### `dimensions` → "Dimensions of a sketch"

- distance, horizontal_distance, vertical_distance (a, b, optional signed, link) → kept; "two different points" from code.
- point_line_distance; line_distance (parallel lines); tangent_distance (gap = centre distance − radius; side far + radius, link; side inside depth across the line, link) → kept.
- tangent_circle_distance, tangent_point_distance with optional side, link → kept.
- concentric_distance (difference of radii) → kept.
- length; angle (reverse_a, reverse_b, link); radius, diameter; arc_length; arc_angle (sweep, link); major_radius, minor_radius; linear_diameter (axis, entity); spacing (constraint) → kept.
- Driving `value`, slot `dimensions[k3].<type>`, angle kinds angles, others lengths; driven `driven: true`, measures, `reference` parameter name, link Values; file without it gets one on read → kept.
- `text` where value shown → kept.
- `switched: true` factor in front of expression, switching back takes it off, link → kept.
- Inactive: `active: false`, optional `inactive_reason`, solve leaves them out, link, written only when false → kept.

##### `projections` → "Projections stored in a sketch"

- Form {source, body, entities}; follow the source (`sketch.project`) → kept.
- Stored positions of last edit; evaluation moves them (steps of a tenth of size; steps < half shortest aligned distance only when those turn); query shows moved; next edit stores → kept.
- Keeps the side whatever the move: orientation choices from stored positions (point_line_distance, line_distance, tangent_distance sides, offset distances, tangency, angle quadrant), start from moved projection, 0.5 mm example → kept.
- Entity order as `sketch.project` makes them (line start/end in source direction, arc centre/start/end); circle keeps start_angle → kept.
- Follows the most alike current curve of its kind (points, sizes; kernel order on ties); may hold only some curves; none found → keeps last geometry + warning; source gone → warning; identical entities follow the same curve → kept.
- section: true (plane cuts face, crossing points with edge or another sketch's curve, link) → kept.
- outline: true (silhouettes, link) → kept.
- chain (import's; edges in order; one B-spline joined exactly, a line raised to degree; thread helix example; piece gone or gap > 1e-4 mm loses source) → kept.
- part [a, b] (import's, link) → kept.
- after F7 (import's; body + face/edge/vertex; shape the last feature up to F7 set; body no feature up to F7 set loses source; F7 before the sketch) → kept; "as FreeCAD's external geometry names…" reworded as "as an imported document's external geometry names…" (no product name in the new text).
- automatic: true (face outline when made), boundaries (link) → kept.
- Added from code (`def.rs:443-454`): `unlinked_projections`, `assembly_projections`, short, with links into sketch-projections.md.

##### `texts` → "Texts of a sketch"

- Form {id, text, at, height, angle, font, bold, italic}; align; valign; spacing % of height → kept.
- frame (three point ids, construction rectangle, at/angle follow) → kept.
- path {curve, above, fit}: fit to length; above baseline on the left; false hangs on the right from the top (capitals with cap_height, else ascender); valign in path (baseline, top, middle, bottom) which height is on the curve, middle centres, link; align from curve's start, circle's start_angle → kept.
- Flips on a path: flip_y across the curve, baseline/top stays on the curve, other side; flip_x along the curve about the block's middle; both: half turn, reads from the other end; with fit, align, closed curves alike → kept.
- no_kerning (own widths; .f3d sets it on a path) → kept.
- cap_height (A's top; frame aligns first capitals to top, last baseline to bottom; line aligns by outlines; lines one ascender + descender apart; several lines by advances, block by outlines of lines that fit) → kept.
- wrap (breaks at spaces to frame width; with cap_height without pen_align measured by outlines, overrun ≤ 1/20 em) → kept; .f3d sets both → kept.
- line_spacing (mm, 0 default = font's), pen_align, ink_top; .ipt sets all three → kept.
- Multi-line at `\n` → kept.
- Glyph contours t9.g<k>.c<j>, font_glyphs, Droid Sans fallback, letter region with counters as holes, counter own region; unclosed contour bounds no profile, warning text, box place → kept.
- glyphs: form, one per character incl. newlines, pieces 2-4 control points line/quadratic/cubic, chained, units of height from pen, y up, advance → kept.
- Font not installed and text/font/bold/italic unchanged → outlines replace substitute's, laid out with all options, frame/height/alignment keep shapes, no font warning; vertical metrics not stored stay substitute's (relative to capitals with cap_height); on a computer with the font the font is used → kept.
- New string, font or style drops glyphs → kept.
- .ipt sets glyphs from contours; .f3d none in the text → kept.
- glyphs may hold ascender, descender, line_spacing → kept.
- own: true (design's own letters; used installed or not while text/font/style theirs; stored_outlines true; dropped on change; .f3d sets with installed font's advances and metrics when file letters (edges after first extrusion in a parallel plane at start/end) lie beyond the geometric tolerance) → kept.
- runs (pieces per curve; one cubic B-spline per run; one face per run; without runs each piece a curve) → kept.
- as_drawn: true (file's outlines stand for the font also with it installed, while they fit; .sldprt sets it) → kept.
- edges (counts per contour, pieces as one edge, smooth where tangent, one side face; .sldprt sets; edges not taking a contour's pieces refused) → kept.
- font_file {path, index, licence}; .ttf .otf .ttc+index .woff .woff2; name table copyright/licence; font = family; glyphs stored when chosen and on string/style change; laid out from them, file not read; same on every computer; stored_outlines true → kept.
- Non-fitting outlines read again only if chosen this session; missing file fails "choose the font file again" → kept.
- Path from a design file never read; "the text has no outlines stored for its font file …; choose the font file again"; edit_text new string/style without font_file refused alike; design cannot make the app read a file → kept.
- skrifa, wuff, not the kernel; one face; bold no change; italic slant 0.2 of height → kept.
- Shaping: when (font file; RTL/joining scripts, marks, bidi controls; examples; needs_shaping); harfrust features; installed font's file via font_source; unicode-bidi runs per line; cluster = one glyph g<k> first char index, others none; visual order (visual_lines), RTL right to left, numbers left to right; alignment/frames/paths/flips on the visual line; other installed text keeps kernel glyphs; joined letters overlap, extrude whole word → kept.
- code {kind qr, ecc}: qrcode crate, L/M default/Q/H; height module size; at lower left of modules turned by angle; fonts/alignment/frames/paths do not apply, frame or path refused; dark modules sharing sides one area, outer contour + one per light island, g0.c<j> from lowest leftmost; corner-touching modules apart, contours meet at the point; region with several contours keeps text, letter true by odd containment → kept.
- text_values: form, slot texts[t9].text, parameter name or expression → own text parameter; laid out with parameter's text, follows it; `text` keeps last-set string; link → kept.
- text_numbers: form, height/x/y/angle/spacing, link → kept.

##### `steps` → "Other stored lists of a sketch"

- Form; recorded by sketch.* commands; texts and changed curves of trim/extension; left out when none; link → kept.
- Added from code (`def.rs:422-425`): definitions differing only in steps are equal.

##### `patterns` → "Patterns of a sketch"

- Circular and rectangular forms, direction2 when not a quarter turn ccw → kept; "and in older files" → dropped: history.
- Solve binds copies (Translated, Rotated, TurnedDirection, EqualSize; not stored), copies follow, no dof; bound through neighbour instance, cost about linear → kept.
- Slots angle, spacing1, spacing2 → kept.
- New count regenerates keeping those that stay; symmetric odd count originals middle, indices from the end against the direction, originals `[count / 2, 0]`; copies not patterned again or moved alone → kept.
- Added from code (`pattern.rs:85-106`): rectangular `guide`, `size_increment`, `distance_type`, `gap` keys, with links to slice E2's sections (no detail repeated).
- Circular symmetric (odd count, both sides, first/last angle/2 for partial angle, full turn evenly spaced) and radial_count/radial_spacing (instance [k, j], along line from centre through originals' middle, slot radial_spacing positive) → kept; defaults left out → kept. "so older designs read and save as before and keep their placement; an older MitCad refuses a design that has one, as an unknown field (no new file version)" → dropped: history / version compatibility note.
- Angle signed, flipped = negative, expressions work → kept.
- MovedOut, TurnedVector, TurnedDirection, EqualSize; shape and size at every radius; no dof → kept.
- Radial rows need originals' middle away from centre, refusal text → kept.
- Copies deleted: remove of a copy leaves instance out, `skipped` sorted, left out when none, no more made, remaining copies plain geometry; edit_pattern keeps skips while still instances, smaller count drops, larger remakes → kept. "and in older files; no new file version, and an older MitCad refuses a design with one" → dropped: history.
- Last copy deleted removes the pattern like Free Pattern in the same command/undo step; originals plain; unused spacing/angle parameters released; notes text and agents' text; every edit does it (sync_patterns); a saved design with such a record loses it on next edit with the note, opening changes nothing → kept ("(0.66.0)" version → dropped: history; the rule kept as "a design saved with a record whose every instance is left out").
- Deleting an original takes all copies → kept.
- trim/extend/fillet/chamfer on a pattern curve free the pattern (free_patterns_of), same undo step, ids/shape/points/constraints kept, nothing remakes copies, notes text and agents' text → kept.
- "Before, a deleted or trimmed copy was made again after the edit (a trim left a stray piece beside it)" → dropped: fixed-bug note.
- Tests (6 entries) → kept.

##### `offsets` → "Offsets of a sketch"

- Form; source chain, distance slot, not negative, left side, curves made → kept; refusal text "the offset distance is not negative; flip the side instead" and "right by default" added from code (`offset.rs:212-218`, `2870`).
- Added from code (`offset.rs:300-330`): list of further keys incl. `pair`, `symmetric`, `keep_construction` with links to slice O's sections.
- Exact by constraints: ordinary curves, drag drags source, distance drives; helpers listed, go with results on flip → kept.
- Each solve starts results at source's offset (projection moved farther than distance keeps side); own geometry hanging on moved points starts moved (conditions) – rectangle example; shared corner start, arc free ends at source angles, helper across middle / circle level with centre → kept.
- Free ends: definition (no corner, no active constraint/driving dimension `held_points`, no fixing; open chain's ends); counted free (arc alone 2 dof) → kept. "The seed put them back on the source's ends before every solve, so a drag seemed to do nothing: …" → dropped: fixed-bug note. `shifts` form, arc by angle ccw, line by mm along source direction, OffsetShift/record_shifts/drag_goals; seed places then shifts; undragged ends follow exactly (also span change by parameter, projection farther than distance); dragged keeps shift; after a solve that moves the source, free ends not joined by a user curve re-placed, solved again when off by > 1e-7 mm (place_free_ends, solve_from); drag back removes; settle_offsets/edit_offset keep shifts; constrained end ignores shift; new offset none → kept. Tests (2) → kept. Placed under "made by constraints" (decision 3).
- Tangent corners held: when (fixed curves/projection touching at shared point; tangent by constraint; results of a held offset), held where line touches arc / two arcs touch (tangent_corners); dof/fully_constrained count it fixed; chance touches not held; failure explanation as without held corners → kept. "The corner was fixed only to the second order before: it slid … 2e-5 mm … 1e-6 rad … grid design's chamfers … sweep cut its chute into rings" → dropped: fixed-bug note (rule kept: held exactly, profile does not turn there).
- Independent set: "with its corners held, an offset's stored constraints held each tangent corner three times …, so half of its dimensions were listed in redundant, and each helper slid" → dropped: fixed-bug note. What the solve leaves out (line distance + parallel at both ends, helper length chain rule, closed chain of arcs keeps first length, not listed); helper end held at arc middle / circle level with centre (unless constrained otherwise); nothing in redundant, no dof; nothing stored, definition keeps all, dimensions show the distance; a design solves this way when opened; non-touching source corner keeps own constraints → kept ("as before", "an older design" → reworded). Tests (3) → kept.
- round: Corners Round, when (angle corners, lines/line-arc/two arcs, chain turns away), arc in corners about source corner, tangent, link → kept; added from code (`offset.rs:276-288`): radius is the distance, no own dimension, follows Edit Offset; corners turned toward stay trimmed; tangent joins shared; false is Sharp.
- Derived: computed after every solve (lines/arcs exact, ellipse/spline C1 cubic within 1e-4 mm), round outer corners, trimmed inner; drag/move moves whole source chain → kept; "whatever `round` says" (decision 4) and "cannot be patterned" (`def.rs` pattern check, message "… follows an offset and cannot be patterned") added from code.
- sharp: true (.f3d chains with spline/elliptical arc), run-on rules, straight run as own piece, corners empty except non-crossing outer corner keeps arc (.f3d lines and arcs) → kept.
- Points held on a derived offset: only coincident of a sketch point refers; S(t) + d n(t), d known per solve, same solve, never on fitted spline; four cases (on result curve t free within kept part; at end/round arc end/smooth join t at the end, point moves after solve, line closes a profile; on round corner arc; at centres) → kept. Mixed chains → kept. Refusals (coincident at trimmed inner corner, inner control point, computed point on a sketch curve, all others but tangent of circle/arc and perpendicular of a line; message text) → kept; "not to a round corner" added from code (`def.rs` held-constraint match, comment "not to a round corner"). Drawing tool makes a new held point → kept. Seed of held point (unless fixed), new coincident moves point not source, reason (ellipse stretched) → kept (reason as parenthesis). Drag of held point along offset; drag of offset curves moves source ("still" dropped) → kept. Tests (4) → kept.
- Closed by shared point only (made and every solve); curve not removed alone; removing offset leaves plain geometry → kept.
- Distance only in edit_offset; source constraints apply; copy (move with copy) ordinary, does not follow; corner kind fixed at making, edit changing it refused (as .f3d offsets fail), except vanishing curves → kept.
- Freed from the source: commands (trim, extend, fillet, chamfer on result or corner arc, either kind; convert_projected; remove of k8), free_offset, same undo step; what goes (parallel, line_distance, helpers with points, constraints, length dimensions); result arc/circle gets own centre point (offset of it goes round the new one); ids/shapes/points/user constraints kept; held tangent corner → tangent constraint; source unchanged; nothing remakes (trimmed stays cut on source change, parameter set elsewhere, recompute); notes and agents' text → kept. "Before, Trim on an exact offset's arc was cut at its helper line too, a trimmed result could be made again whole…, a derived offset's curve was refused, and deleting the offset left its curves tied" → dropped: fixed-bug notes; the still-valid rule kept: "Trim cuts an exact offset's arc only at the curves it meets, not at its helper line". Tests (3) → kept.
- What vanishes (offset::trim): arc radius ≤ 0 (1e-7 of size), folding curve, inside-out between neighbours repeated; neighbours cut/run on (lines along, arcs round), outer outline kept, hexagon example; `dropped` (left out when empty → covered by the intro rule); results in chain order; derived corners count join between results; by constraints joined at a shared point where offsets cross, stays fully constrained; open chain keeps free ends; three failure cases with messages; notes not warnings, message, preview shows as information → kept.
- Fold in places (split_folds): when, cut, parts meet or vanish, one result spline with triple knot, closed curve → closed chain (lens), failures (nothing left; parts in different outlines with message; fold ends an open chain) → kept.
- What vanishes changes: re-made (settle_offsets; by constraints at once from stored places on a distance edit, never solves in a shape that does not fit); ids kept for curves with results before and after; returning curve new id; user constraints/dimensions move to re-made points; on vanished result removed (`removed`) with warning text → kept. "This replaces 'an offset fails when its topology would change' for this case." → dropped: history.
- Outside the sketch: parameter elsewhere or linked projection at recompute; retrim_for_evaluation (from evaluation's solve, or sources without offsets' curves when stale ones do not solve); ids kept, regions/features follow; SketchOutput::retrimmed; query shows it, next edit stores it; notes → infos, warnings → warnings; same ids while stored definition unchanged → kept.
- Loops away from the joins: curve wholly nearer than distance (sampled) left out, neighbours meet; neck example; nothing left → fails → kept. Tests (3) → kept.
- Lines on one line: one result (first's), later in dropped and merged (form, left out when empty), runs on to next curve's meet (open end: later line's end), held by first line's constraints, fully constrained, note text → kept.
- Several outlines: waist rule, split per waist, results in chain order, outlines form (left out for one or open), joined at shared points, fully constrained, derived corners join by result before, note text, dog-bone example → kept. "Where no such pairing is found the offset fails as before, or, made by constraints where no arc collapses, is made as before with its curves crossing" → kept without "as before". "An open chain falls into parts since mitcad#1246 (below)" → dropped: history (the rule is in "Open parts").
- Offsets of offsets: re-made after the parent with ids, distances, sides, user constraints; all-results offset takes all new; some-results keeps kept ones (runs-on result becomes the other's), notes others with message; all vanished → removed with warning → kept. "is no longer refused by the definition check" → kept as "The definition check accepts an offset of an offset whose middle arc vanishes".
- "The record's `merged` and `outlines` are new in mitcad#1244 and left out when empty: designs saved before read and solve as before" → dropped: history; kept: saved and read back the same + test name. Tests (outlines_1244) → kept.
- Open parts: open chain falls into parts, ends on both sides when ends are not nearer any curve than the distance (else fails), outlines + `ends` form, closing rule, open dog-bone example, two dof per part → kept. Arcs on one circle merged, lone arc → full circle held by helper, two-arc circle example fully constrained → kept. Crossing walls split rule, self-crossing outline left alone, trapezoid waist example → kept. Parts too small left out when anything else left, in dropped, note text → kept. "The record's `ends` is new and left out when empty: designs saved before read and solve as before" → dropped: history. Tests (open_parts_1246) → kept.

##### Added: "Other stored lists of a sketch"

- From code (`def.rs:427-462`): `blocks`, `conic_rhos`, `equations`, `curve_fits`, each one line with a link to the slice that describes it (no detail repeated).

##### Evaluation paragraph → "Evaluation and profile regions of a sketch"

- Over/inconsistently constrained fails with ids; non-converging solve retried at 1e-7 of size (fixed geometry missing itself by rounding) → kept.
- Non-construction curves → profile regions, faces of arrangement, islands as holes; overlaps split; coincident curves bound once (lower id); spline within a micron of a curve (projected edge) replaces it, one edge → kept.
- Missing region key → regions inside its traced outline, else most curves in common, warning, link → kept.
- Hole circle touching outer boundary at a point = one face, shares vertex; neighbouring regions united before extrude/revolve/sweep → kept.
- "Older files' `shapes` (rectangles and circles) are read as entities…" → kept as "A file's `shapes` (rectangles and circles, an early form of the definition) are read as …" (a rule of reading that still holds).

##### Other topics' fragments reviewed (name `sketch`, owner sketch-geometry)

All rows of owners.tsv for `sketch` in other topics are of kind query
(mentions of the `sketch` query's fields or of sketches within another
subject); none describes the feature definition's stored form, so none is
merged here. Left in place:

- core: "Queries" (a table row of the `sketch` query: left to slice G, the
  query's entry), "Feature names are not unique", "Scripts", "Notices",
  "Failed features in command results", "References between the entries
  of a command array" — left: core subjects.
- app-and-agents: "Tutorial pages read the design" (a row of the tutorial
  allow-list, a different interface, not the model query) — left: other
  subject (slice G may note it).
- sketch-projections: "Profile selections", "Clean Up Stale Projections",
  "The face's outline in a sketch on a face", "Assembly projections and
  Freeze Projection", "Projection Link of projected geometry…", "Project
  Sketch Again…", "Geometry of other components", "Autoselect profile
  groups", "Body geometry in a sketch's plane", "Projecting another
  sketch's curves and points", "The outline set", "Profile Boundary" —
  left: projection subjects; the definition links to them where a stored
  key is theirs.
- sketch-constraints: "Conflicting constraints", "Angle dimensions",
  "Signed point dimensions", "Inactive constraints and dimensions",
  "Tangent dimensions between circles" — left: constraint subjects; the
  definition links to each.
- parameters: "Parameters by model location", "Parameter limits", "Text
  parameters" (checked: agrees with `text_values`) — left.
- import-export: "Construction geometry in a sketch's DXF", "Points in a
  sketch's DXF", "FreeCAD import", "Survey point clouds", "The `.sc`
  import's offset outlines", ".sldprt feature history", "Mesh sections into
  sketches" — left: import/export subjects.
- drawing-views (5), drawing-annotations (2), sheet-metal (5),
  holes-machine-elements (1), solid-features (2), sweeps-surfaces (2),
  assemblies (2), printing (1), construction-measure (1), sketch-3d (2) —
  left: other subjects that read or make sketches.

### G: the sketch entry's general parts and the `sketch` query

#### Slice G: completeness check

##### Old rows `sketch.import_dxf`, `sketch.import_svg` (Sketch commands table)

- import_dxf fields `path`, `unit` (list, default mm), `at` (default [0, 0]), `layers` (all when left out, empty layer refused): kept → row.
- results `curves`, `points`, `text_count`, `warnings`, `region_count` ("the profiles the sketch has now, mitcad#4966"): kept → row ("after the import"); ticket number dropped.
- undo step `Insert DXF into Sketch1`, link to DXF: kept → row. Added: one work step `import_dxf` (from The work steps).
- import_svg fields `path`, `scale`, `at`, `stroke_outline` ("(mitcad#473)" dropped), link to SVG: kept → row.

##### New row `sketch.axis`

- Built from "The sketch's axes and origin as entities": `axis` values and refusal, `entity`, `new`, no undo step for an existing one, `Axis in Sketch1`, editing fields: kept → row and the subsection.

##### Old 963-1081: the `sketch` query → `### The sketch query`

- `{"query": "sketch", "uid": "F1"}`: kept.
- `uid`, `name`, `plane`, `frame` (component coordinates, moved by occurrence `world`; null when not evaluated; "mitcad#958" dropped), `solved`, `error`: kept.
- `warnings`: evaluation's warnings (as timeline), unfollowed projections, redundant ones per offset/pattern/sketch for each kind, counted without ids, the four example strings, what an offset's and a pattern's own are: kept (ticket numbers 1171, 3077, 1612 dropped).
- `warning_entities`: per warning, in order; projection kept/lost → all, else stale, else unfollowed; collapsed curves (mitcad#365 dropped) also `degenerate`; redundant → named entities; other → empty: kept.
- "The `warnings` entries stay strings … so their readers are unchanged": kept as "the entries are strings, the same as timeline and feature queries'"; "readers unchanged": dropped: history.
- `feature_warnings`, `warnings_acknowledged` with link: kept → link to `#### A sketch's own warnings`.
- `entities` with solved `at`, `geometry` per kind, `fully_constrained`, `derived`: kept.
- `offset_point_aliases` (projected endpoint ids → representatives; Offset uses the joins; coincident-held ends joined, link): kept.
- `constraints`, `dimensions` (parameter names, `measured`, `expression`, `comment`): kept.
- `projections` keys `unfollowed`, `unmatched`, `lost`, `kept` (with its two reasons), `stale`, `successor`, `candidates`, `candidate_curves`, link: kept ("no longer match" → "do not match"; ticket numbers 249, 252, 1794, 1784 dropped).
- `texts`: `family`, `fallback`, `stored_outlines` (glyphs, own outlines; family/fallback then), `lines` (breaks, wrap; not QR), `outline`, `glyphs` left out / `has_glyphs`: kept.
- `patterns`, `offsets` with `values`, `value`: kept.
- `regions`: `key`, `area`, `centroid`, `loops`, `perimeter` (exactness, left out with a spline, the selection card's), glyph's `text`, `letter`: kept.
- `outline_set`, `curves_cross`, link: kept.
- `dof`, `fully_constrained`, `redundant` (grouping; fixes following from fixes not listed), `partly_redundant` (with link), `conflicts` (with link): kept.
- `unmet_inactive` with link: kept.
- `order` with link; `steps` with form, `changed`, items without step: kept.
- Cached answer: last evaluation used when it succeeded and matches definition and values (`Document::evaluated_solve`); projections/failed/rolled back/suppressed/changed → solved by the query, same result; `Document::known_sketch_answer` reused while nothing changed; drag stores its own solve, so one drag solves twice: kept ("since" → "after its evaluation"; mitcad#679 dropped).
- Added from code (G-decisions 2): `plane_link`, `surface`, `warning_messages`, `not_parallel`, `notices`, and a list of keys described elsewhere.

##### core.md "Queries" row of `sketch`

- `uid`, "see Sketch commands": kept → `sketch` query row; the core row is removed and the "Other queries" line links here (G-foreign.md).

##### A sketch edit's rolled-back results held (mitcad#4952)

- `set_marker` `hold_results` default false: kept.
- results before the move held while the marker is before where it was; released when a recompute brings it back or past (set_marker, undo); cache trimmed at once: kept.
- held results not dropped for budget nor `clear_cache`; move back reuses; nothing evaluated after an unchanged edit; meshes kept: kept.
- move forward / same place holds nothing; failed/cancelled move keeps what was held; Recompute All releases: kept.
- answer `recomputed` (0 after unchanged edit), `error`; undo step "Move Timeline Marker": kept.
- Edit Sketch (2D, 3D, occurrence's sketch) sends it; hand-moved marker holds nothing: kept ("the budget works as before outside a sketch edit" → "the cache budget applies as usual").
- example JSON, code, test: kept.

##### Sketch length decimal places (mitcad#3401)

- per-unit places, unit list, switching unit brings back places, default 4 ("also in designs saved before": dropped: history, the default covers it): kept.
- file field `sketch_length_decimals` form, left out when none; >12, non-length key, non-integer → damaged in words: kept.
- only texts follow; values, expressions, solver, tolerances, drawing dimensions unaffected: kept.
- code pointer: kept.
- `set_units` row: `length`, `sketch_length_decimals` 0-12; `changed`; one undo step; labels; none when nothing changes; refusal texts; nothing changes on refusal: kept → Field table + prose (G-decisions 1).
- `document` query `units`: `sketch_length_decimals`, `sketch_length_decimals_by_unit`: kept.
- `export_script` writes the choices: kept ("values not at their defaults").
- tests (api test with its list, UI test): kept ("a file saved before" → "a file without the field").

##### New-design sketch display: lengths and angles (mitcad#3618)

- trailing zeros choice for lengths (one for all units), angle places 0-12, angle trim: kept.
- defaults: fixed places, 4 for angles, "in designs saved before": kept as defaults; history dropped.
- rounding then trimming, examples `25`, `12.5`, `12.25`, never `-0`: kept.
- only readouts follow; Measure unaffected too: kept.
- file fields `sketch_length_trim`, `sketch_angle_decimals`, `sketch_angle_trim` with left-out rules; bad values → damaged: kept.
- code `SketchDisplay`, `SketchDisplayChange`: kept.
- `set_units` row (four fields, labels, none when nothing differs, angle refusal text): kept → Field table + prose.
- `document` query `units` three more keys; `export_script` writes "values that are not as before" → "not at their defaults": kept.
- new design from preferences (four preference names), not a change, no undo, not modified; `new_design_document_with`, `Document::new_design_with`, projects' `new_design` `sketch_display`, `file::empty_design_with`, object form, 4 left out, unknown field / non-length key / >12 refused: kept ("this version" → "the version").
- tests: api test list, vcs folders test, `sketch_number_style`, UI test: kept.

##### Curve loops, sketch chains and the Intersection Curve far from the origin (mitcad#3581)

- join by `curves::join_tolerance` as path features (link): kept.
- "where they used 1e-6 of the largest coordinate (200 mm 200 km away)": dropped: history (the present rule is stated: by size).
- profile / Boundary Surface loop (`curve_loop.rs`), ends and inside joins; in-plane check ten times: kept. "far away every end of a 10 mm square was one point": dropped: fixed-bug note; the rule kept as "a 10 mm square 200 km away keeps its corners apart".
- path pattern chain `PathChain::closed`, U 10 mm apart 200 km away "was closed": kept as rule (stays open).
- Intersection Curve "used size_tolerance alone": dropped: history; ends missing by up to 1e-6 of largest coordinate make one curve: kept.
- tests (four plus the model test): kept.

##### Sketches kept shown for construction features (mitcad#3414)

- preference name, Preferences › Sketch ("GitHub …#1145" dropped), three choices "since mitcad#3414" (dropped: history), `UsedSketchHiding` ids, `Document::set_used_sketch_hiding`, runtime only, link, bridge functions, `all` at start: kept.
- `All` default and users of it; hides at first consumer (mitcad#7 dropped): kept.
- `None` keeps light bulb, in the command's undo step: kept.
- `NonConstruction` with the list of construction features; first other consumer forgets the bulb, hides in its undo step even after construction users: kept.
- hidden stays hidden; losing last consumer shows it "by default as before" → "by default": kept.
- consumers, dependency checks, Browser grouping "unchanged"; preference change rewrites no bulb: kept as present rule.
- code, tests: kept.

##### A sketch's curves in an IGES file (mitcad#3540)

- purpose (wire EDM, laser, cutting table; GitHub #1163 dropped), the three steps, Project with `body`/`section`, Intersect UI path, all section curves: kept.
- `export_sketch` to dxf "(as before)" (dropped: history) or igs/iges; example: kept.
- IGES content: DXF's curve selection with link, axes left out, construction only with flag, texts/QR as outlines, one function `export_curves`; free curves of one body named after the sketch (Reference Geometry as written, mitcad#3360 dropped), nothing of the source body; sketch coordinates; `units` list, refusal text, default; no points, `"points": false`: kept.
- result form; refusals for file type and empty sketch; no undo step, unchanged sources, linked section follows: kept.
- IGES writer: "before, it passed IN … written in millimetres": dropped: fixed-bug note; rule kept: inches as `INCH`, every IGES file in inches is in inches, a refused unit is an error.
- kernel `Kernel::free_curves`, `geometry::free_curves`, `detail::model_edge`, `write_file`; File › Export options with link; CLI `export-sketch`; MCP export with `format` `iges`: kept.
- code and tests: kept.

##### Reported designs of four sheet, sketch and pattern fixes (mitcad#3748)

- the four reports' ticket and report numbers: dropped: history (folder names kept, they are the test data's places).
- tests on the designs themselves under `MITCAD_MITCAD_REPORTED`, never committed, skipped without: kept.
- content id rule, ids pinned "since mitcad#3774" (dropped: history), `find_design` search for a test without a known id, `tools/cli/reported_designs.py`: kept.
- the four tests with what each pins: kept; design-specific feature names (SheetContourFlange1, SheetFace1, SheetFlange2, Sketch2, Emboss1, Fillet2) replaced by generic descriptions.

##### A sketch's own warnings in the sketch query (mitcad#3956) → `#### A sketch's own warnings` (under The sketch query)

- purpose (client acknowledges where shown, Sketch Palette; GitHub #1358 dropped): kept.
- `feature_warnings` definition, also of `warning_messages`/`warning_entities`, the rest the query's own, 0 without/failed: kept.
- `warnings_acknowledged` definition: kept.
- `acknowledge_warnings` with the uid, link, one undo step, no recompute, refusals, lapses after a sketch edit, query's own never acknowledged: kept.
- test: kept.

##### The sketch's axes and origin as entities

- on demand entities (mitcad#500 dropped), example: kept.
- `axis` values, refusal; origin rule (mitcad#355 dropped), made when missing: kept.
- axis line 100 mm, flags, origin unflagged, infinite-axis use by four constraint kinds, bounds no profile, app drawing: kept (added `AXIS_LENGTH`).
- one of each, undo step, result fields, `merge_undo` in the app: kept.
- "Sketches saved before have no axis flags and read and save as they were" → "a sketch without `axis` flags reads and saves as it is": kept; copies don't copy flag; DXF export leaves axes out also with construction (mitcad#1445 dropped): kept.
- Mirror about an axis (mitcad#876 dropped): kept.
- Not redundant (mitcad#877, mitcad#1171 dropped) with arcs, splines, circle/ellipse own fix, repeated fixes: kept.
- code, tests: kept.

##### The closed loop of a sketch curve

- query form (mitcad#1541 dropped), `sketch_loop.rs`, `loops`, answer, smallest loop, double-click link, kind rule, regions arrangement, least-area rule, rectangle example, empty cases, geometry source ("where their sources are now" → "are"), error: kept.
- tests: kept.

##### The order of a sketch's items

- `order` (mitcad#1492 dropped), used by sketch mode list (links; mitcad#1750 dropped), not listed kinds: kept.
- numbering rule, merge rule, curve with its points, rectangle example, moved constraint: kept.
- code, tests: kept.

##### The work steps of a sketch

- purpose (mitcad#1750 dropped), link: kept.
- Recording: id, kind with examples, `intersect`; answer `step`; none for drag/value; `explode_text` step (mitcad#2163 dropped): kept; added `split` (G-decisions 3).
- Changed items: trim/extend own step, `changed`; deleted changed curve leaves: kept; added extend_to_meet and edit_equation_curve.
- One go: merge_undo, examples, id/kind rule; whole sketch edit with `sketch_steps: false` (mitcad#2225, mitcad#4790 dropped), example three steps; "Steps already merged in a saved design stay merged": kept.
- Deletes/undo/redo; Not geometry: kept.
- Without steps: "a design saved before the steps were recorded" → "a design saved without recorded steps"; imports, add_feature; svg/dxf one step; query lists unheld items; texts not; nothing migrated: kept.
- Stored form: kept.
- query `steps` ordering rule, items and texts, `changed`, example: kept.
- code (pointer corrected, G-decisions 3), tests, UI test: kept.

##### A loop through several sketches: the face's edges on the curves (mitcad#2220)

- one face whose edges are the curves within 0.000001 mm, with/without `g1`, either direction: kept.
- surface follows edges; G0 error measured before approximation; pcurve check with OCCT's checker; edge tolerance covers it (mitcad#2257 dropped); validity check: kept.
- join within the paths' join tolerance ("see mitcad#2198; since mitcad#3563, 1e-6 … before"): kept as the present rule; history dropped.
- "the kernel's fill now joins them within the same distance, where it joined … only within 1e-7 mm before. A loop … came out as a face whose edges did not share corners; it now closes": rule kept (fill joins within the same distance; the loop closes with shared corners); the old 1e-7 mm and the failure: dropped: fixed-bug note.
- code, test with its description: kept.

##### Other topics' fragments reviewed

- core.md "Queries" `sketch` row: merged (G-foreign.md).
- app-and-agents.md "Tutorial pages read the design (mitcad#2371)" `sketch` row: left: the tutorial bridge's own reading with `name`, not the model query (G-decisions 7).
- core.md "Notices" (the sketch query's `notices`): left: core's Notices section describes notices of all queries; linked from `notices`.
- sketch-projections.md "Profile selections" and core.md "Feature names are not unique" (prose naming the `sketch` query): left: other subjects.

### P: the Sketch commands intro, sketch planes, texts and codes

#### Slice P: completeness check

New places: the `## Sketch commands` intro; rows `sketch.create`, `sketch.redefine_plane`,
`set_sketch_place`, `sketch.add_text`, `sketch.edit_text`, `sketch.add_code`,
`sketch.edit_code`, `sketch.explode_text`; query row `sketch_surface`; subsections `### An
upright sketch frame`, `### A sketch's origin on its plane`, `### Redefine Sketch Plane`,
`### Sketches on cylindrical and conical faces`, `### Where a sketch of a component placed
several times was made`, `### Sketch texts and QR codes` (`#### Text numbers as parameters`,
`#### QR codes`, `#### Text on a path across the curve`, `#### Explode Text`), `### Texts in
exported files`.

##### Sketch commands (intro, old 849-905)

- every `sketch.*` but create names `"sketch"`, one undo step, label example → kept → intro
- edit works on a copy, solved with current parameters, solution stored → kept → intro
- edit that does not solve rejected naming conflicts; implied constraint/driving dimension rejected (add driven) → kept → intro ("no longer solves" rephrased "does not solve")
- point input `[x, y]` new / `"p3"` existing joins → kept → intro
- drawing tools take either (mitcad#1269) → kept, ticket number dropped
- position-only fields say so in their rows → kept → intro
- new point is a point of its own, not joined by position; give id or coincident (link Points that become one) → kept verbatim → intro
- coordinate may be an expression, kept as dimension from origin; link Point coordinates as expressions → kept → intro
- two id counters; points/curves/texts share numbering; `"p4"` names nothing when c4 → kept verbatim (pinned phrase) → intro
- constraints, dimensions, patterns, offsets the other counter → kept → intro
- take ids from results / sketch query; never predict → kept verbatim (pinned) → intro
- `model_command` array refs `{"ref": "l1.end"}` → kept verbatim (pinned) → intro
- point id naming a curve refused → kept → intro
- duplicate id number refused with the exact message; first keeps the number (mitcad#1485) → kept, ticket dropped
- values follow Values; new dimension gets sketch-owned parameter (`Sketch1 fillet radius`) → kept → intro
- tool sizes plain numbers; dimensions added separately → kept → intro
- result fields of editing commands (`entities`, `constraints`, `dimensions`, `parameters`, `texts`, `removed`, `made`, `status`) → kept → intro
- `inputs` of drawing commands (mitcad#1897), `null`, spline `points`, open spline `start`/`end` (mitcad#4247), centre arc `end` (mitcad#3713), `coordinates` → kept, ticket numbers dropped → intro

##### Main-table rows (old 906-962)

- `sketch.create`: every field (`plane` forms, `frame`, `name`, `occurrence`, `context`, `upright`, `project_face`, `project_face_construction`), result `uid`, `name`, `projected`, `warnings` → kept → row; added from code/sections: `origin`, default name, timeline marker, undo label, `placed` link (see P-decisions 2)
- `sketch.add_text`: every field, `font_file` rules (mitcad#473 dropped), `value`, "glyphs bound profiles" → kept → row; added `height` required (P-decisions 4), `path.above` (P-decisions 5), choice values of `align`/`valign`, undo label
- `sketch.edit_text`: every field, "a number replaces one" (mitcad#4328 dropped), glyph drop, font file stored again / refusals (mitcad#929 dropped), another `font` leaves the file → kept → row
- `sketch.redefine_plane`: fields, refusal of a later plane, undo label → kept → row; added `origin`, result keys (P-decisions 3)
- `sketch.add_code`: fields, defaults, `ecc`, expressions, result, undo label, refusals (mitcad#473 dropped) → kept → row
- `sketch.edit_code`: fields, undo label, refusals → kept → row
- `sketch.explode_text`: plain lines/splines, shared ends, rewritten names, result, undo label → kept → row (merged with the section's own row, P-decisions 7)

##### An upright sketch frame (old 1344)

- `upright: true` without `frame` gives the own frame showing the design upright (mitcad#692 dropped) → kept → An upright sketch frame
- application looks along normal with y up; Create Sketch asks; scripts get plane's frame → kept
- y rule (+Z projected; +Y when normal along Z) → kept
- normal stays; x = y × normal; horizontal stays → kept
- XZ seen from FRONT, normal -Y, x = +X; extrude positive -Y; XZ without upright keeps +Y (mitcad#1060 dropped) → kept
- "every XZ sketch made before keep +Y" → kept as the rule "a stored own frame is never replaced"
- XY/YZ need no turn; face seen from outside → kept
- result frames for XY, XZ, YZ, ±X/±Y faces, top, bottom → kept
- "before mitcad#1060 the upright frame was x = -X, y = +Z, normal +Y" → dropped: history (kept only as a stored frame that is kept)
- design axes taken in the component's coordinates via `context`/`occurrence` → kept
- frame stored only when it differs; kept when plane moves; existing/imported keep theirs; earlier XZ frame opens from BACK, extrudes keep direction → kept (as present rule)
- one undo step `Add Sketch2`; redefine_plane with upright → kept
- (added) Tests line from `core/sketch/src/def.rs` (P-decisions 6)

##### Sketches on cylindrical and conical faces (old 1777)

- intro, code pointers (mitcad#1768 dropped), normal 2D sketch, developed coords → kept
- cylinder and cone developments → kept
- `plane` form with `developed.angle`, `body` optional, default 0 → kept; added link to general cones/cylinders (sweeps-surfaces)
- where the sketch lies: y axis rule, origin rule, angle, x axis right as seen from outside → kept
- `upright` ignored; `frame`, `placement`, `occurrence` refused; other face fails the sketch → kept; added `origin` refused (from the origin section) and "takes no placed frame" (core.md)
- `sketch` query `surface` fields, carrier plane, wrap as Emboss (the "emboss section" → link) → kept
- `profiles` regions in flat coordinates → kept
- projections as developments; lines/B-splines within 1e-7; point → kept
- body geometry (`plane_geometry`, mitcad#3324 dropped), 1e-5, `out_of_plane`, axis points left out, `push_projections` → kept
- "it used to add the projections along the carrier plane's normal … kept that projection with a warning" → dropped: history
- `sketch_surface` query text and its field table, "always answered surface" → kept → query row `sketch_surface` (P-qrows); one sentence + link in the subsection
- features: Extrude (taper mitcad#4312, Join/Cut mitcad#1908 dropped; rest kept), Emboss, Split Face (seam mitcad#1853 dropped; rest kept), Paths, other features refuse → kept

##### Text on a path across the curve (mitcad#5231, old 2001)

- four heights, purpose, example → kept → Text on a path across the curve
- baseline/top/middle/bottom definitions → kept ("so imported texts stay where they were" → "keep their place")
- single row; works with fit/align/closed/flips → kept
- "Compatibility: without valign, above decides as before" → kept as present rule; "as before" dropped
- valign wins, above not written → kept
- text's own valign for non-path texts, ignored on a path; framed text keeps valign top → kept
- `.f3d` import writes `above: false` only → kept; "so imported texts and saved designs look exactly as before" → dropped: history
- Edit Text panel shows Vertical Alignment with a path and edits `path.valign` → kept; "the Above Path check box is gone" → dropped: history (UI side in app/COMMANDS.md)
- `sketch3d.add_text` has no path → kept; "and is unchanged" → dropped: history
- code pointers, tests → kept

##### Text on a path extruded, box corners checked by axis (mitcad#5260, old 2054)

- middle text extrudes as drawn, volume equal, line and arc, with/without cap_height → kept → Text on a path across the curve
- cap_height row: A's top to baseline, centred; across an arc as far in as out → kept
- H and I end lower (1462 vs 1468 of 2048), -5 to 4.9591 mm → kept
- script box corners take `null`, others checked with tolerance ("as before" dropped), failure writes `any`, example → kept (its subject is the scripts' `expect`, kept here with the text it tests; core topic may link)
- code pointer, tests → kept

##### A sketch's origin on its plane (mitcad#3204, old 2523)

- "GitHub mitcad/Mitcad#775: a sketch … started at the origin's projection … needed a construction point" → dropped: history; the rule (default origin is the plane's own, i.e. the design origin's projection; chosen origin avoids construction points) → kept
- `origin` forms (face_center, vertex, edge, point), found at every evaluation, projected, frame and placement act on it; mirror/pattern axes → kept
- "Left out, the plane's own origin, as before" → kept without "as before"
- `plane` frame stays the plane's (mitcad#2409 dropped); `base`/`frame` carry origin → kept
- refusals (face_center on non-face, cylindrical face (mitcad#1768 dropped), other component, non-point feature, later feature) → kept
- point not found fails the sketch, messages → kept
- redefine_plane `origin`, `"plane"`, kept/dropped rule, refusal messages, unchanged document, result `origin`, one undo step → kept (also in Redefine Sketch Plane by link and in its row)
- file keeps `origin`; "files without it read as before and save without it" → kept as present rule
- classes and tests → kept

##### Hangul and other full-width text in drawing files (mitcad#4011, old 3898)

- "wrote each character beyond Latin-1 as `?`" → dropped: fixed-bug note
- full-width set (`sheet::is_wide`), Type 0 fonts F2/F3/F4 with CMaps and collections, `/DW 1000` → kept → Texts in exported files
- other characters in Helvetica F1 WinAnsi, switching within BT…ET → kept
- "a text without full-width characters is written as before, byte for byte" → kept as "written in Helvetica alone"; no other font without them → kept
- font objects after shadings, per page → kept
- `/Title` UTF-16BE with BOM → kept
- `text_width` one em ("it counted 556/1000" dropped: history) → kept
- SVG keeps text, `sans-serif` last → kept; DXF/DWG `\U+XXXX` → kept (in the DXF paragraph)
- tests → kept (the test name `latin_texts_are_written_as_before_in_helvetica_alone` kept as a name)
- left: the subject is the drawing exports (drawing-views / import-export); kept here since the move put it in this topic

##### A text font with Hangul in DXF and DWG files (mitcad#4020, old 4159)

- "Follow-up of mitcad#4011" → dropped: history
- writers (`write_string`, dwg `write::drawing`; sketch and Flat Pattern DXF) → kept
- "kept Hangul … in Standard … drew each syllable as ? or a box" → dropped: fixed-bug note; the rule (Standard's `txt` has no Hangul, so a style is named) → kept
- `TextStyle::of` script rule and the table → kept
- STYLE table lists Standard + used (`of_drawing`); group 7 → kept
- "A drawing of Latin texts is written byte for byte as before" → kept as "names Standard alone"
- DWG styles and handles; multi-line text → kept
- R12 same fonts; `check_r2000` refusal; dwg reader reads styles and handles → kept
- tests; user guide sections → kept

##### Sketch text numbers as parameters (mitcad#4328, old 4277)

- which numbers take parameters/expressions in add_text/edit_text; units; examples → kept → Text numbers as parameters
- edit_code `module`/`at`; add_code "since mitcad#4390" → kept, history dropped (P-decisions 1)
- parameter name follows; expression becomes own parameter with slots and comment; kinds of parameter; `text_numbers` form → kept
- plain number is own ("as before" dropped); replaces formula → kept
- "Designs saved before have no text_numbers and open with their numbers" → kept as present rule
- own values keep last values; laid out each evaluation; dependents follow; refusals (height ≤ 0, spacing ≤ -100 %, non-finite) → kept
- place only without frame/path; path in edit_text drops place parameters → kept
- move leaves parameter-driven coords; copy takes current numbers → kept ("now" → "at the copy")
- `sketch` query `texts` and `numbers` form → kept
- application Edit Text, Edit QR Code, Text tool, drag hint → kept
- code pointers → kept; tests → kept ("the reporter's design of cloud report #1640" → "a reported design")

##### QR code module size and corner as parameters (mitcad#4390, old 4407)

- add_code `module`/`at` as number or expression, "as edit_code does since mitcad#4328" → kept, history dropped → QR codes; example kept
- follows parameter / own parameter slots / `text_numbers`; changed parameter; query `numbers`; Edit QR Code → kept
- checked with current values; refusals ("as before" dropped) → kept
- plain number own; defaults 1 mm and [0, 0] → kept; added `angle` plain (P-decisions 1)
- application QR Code tool; empty corner is 0 ("as before" dropped) → kept
- 3D sketch text plain numbers and why → kept
- code, tests → kept ("plain numbers as before" → "plain numbers")

##### Where a sketch of a component placed several times was made (mitcad#4478, old 4615)

- one set of sketches, drawn where made; links via `geometry_links`; model keeps it as display state; example → kept → subsection and row `set_sketch_place`
- `sketch` either kind; `occurrence` path form, empty = none; root's sketch empty only → kept
- undo step `Place Sketch4`, recomputes nothing, none when nothing changes; sent at Finish Sketch before merge_undo → kept
- refusals; answer `{}` → kept
- timeline `place`; file `display.sketch_places`; "a design saved before has none, and the application draws its sketches as before" → kept as "a design without it keeps none"; "as before" dropped
- code, tests → kept

##### Redefine Sketch Plane (old 4912)

- "(mitcad#787.)" → dropped
- what it does; geometry keeps 2D coordinates; dependents follow; undo label; example → kept
- `plane` as sketch.create, left out keeps plane; occurrence/context (mitcad#100 dropped), plane_link → kept; added developed faces (from the cylindrical section) and `placed` (core.md)
- refusals of later plane (exact message), plane not found (unless failed before), link not found; document unchanged → kept
- own frame dropped on another plane; upright; same plane keeps → kept
- offset/x/y/angle values, placement slots, left out stays, plain zero removes, flip → kept
- placement acts on base frame: order of move, turn, flip → kept; "files without one read as before" → kept as "a sketch without placement keeps none in the file"
- linked projections follow; warnings; unlinked keep geometry → kept
- result keys → kept; added `origin` (P-decisions 3)
- `origin` (mitcad#3204 dropped) → kept with link
- query `frame` placed; Reorient Design → kept
- tests → kept

##### Texts in a sketch's DXF and Explode Text (mitcad#2163, old 5458)

- text/QR is no sketch geometry; kept in `texts`, laid out each solve; bounds profiles, not taken by tools → kept → Sketch texts and QR codes
- outline pieces are lines and degree 2/3 Béziers exactly as sketch line/spline; mapping `piece` → kept → Explode Text
- DXF export writes outlines as LINE/SPLINE on layer 0; Insert DXF reads back; `entities` counts → kept → Texts in exported files; "A sketch that holds only a text is no longer an empty drawing" → kept as present rule
- Explode Text table row → merged into the main-table row (P-decisions 7)
- line per straight piece, spline per Bézier; shared ends; same regions; unconstrained, not construction; frame/path stays; unjoined contour left out with warning (mitcad#1993 dropped) → kept
- text parameter: current string; parameter stays → kept
- undo step, work step `explode_text`, app log → kept
- later features' names rewritten (regions, faces, edges, `#k` rules) → kept
- unmapped name warning; nothing refused for it → kept
- refused: no text / no outlines → kept
- stencil font / bridges note → kept
- code pointers (`export_sketch_dxf` moved to the DXF paragraph), tests → kept

##### Other topics' fragments reviewed

- core.md "A face sketch keeps its place when the face tilts" (`sketch.create`, Redefine with `placed`) → left: the placed frame is core's subject; rows and Redefine Sketch Plane link it.
- core.md "Feature names are not unique" (`sketch.create` names) → left: naming rule of features.
- core.md "References between the entries of a command array" (`sketch.create` with `as`) → left: array refs; intro links it.
- construction-measure.md "Coordinate System" (`sketch.create` on a construction plane) → left: a mention.
- import-export.md "Mesh sections into sketches" (`plane` as `sketch.create` names one) → left: a mention.
- sketch-projections.md "The face's outline in a sketch on a face", "The face's outline as construction geometry", "Geometry of other components", "Profile selections" (`project_face`, `project_face_construction`, `occurrence`, `redefine_plane` keeping the outline) → left: projection behaviour stays in sketch-projections; the `sketch.create` row links it.
- solid-features.md "Designs without bodies linked for their sketches and construction geometry" (`sketch.create` with `occurrence`) → left: a mention.
- parameters.md "Text parameters" (`value` of `sketch.add_text` / `sketch.edit_text`) → left: text parameters are that topic's subject; the rows give `value` and link it.
- manufacturing.md "CAM: setups, operations and machines" (`sketch.explode_text` for engraving) → left: a mention.
- sweeps-surfaces.md "Surface Loft to a point …; sketches on general cones and cylinders" (`sketch_surface` `surface` kinds) → left: general-cone sketches are that section's subject; the `sketch_surface` row and the cylindrical-faces subsection link it.

No other topic's text was moved (no P-foreign.md).

### C: the curve commands

#### Slice C: curve commands

New entries: the main-table rows of `sketch.add_rectangle`, `sketch.add_circle`,
`sketch.add_point`, `sketch.add_line`, `sketch.rectangle`, `sketch.circle`, `sketch.arc`,
`sketch.polygon`, `sketch.slot`, `sketch.ellipse`, `sketch.spline`, `sketch.conic`,
`sketch.set_rho`, `sketch.equation_curve`, `sketch.edit_equation_curve`,
`sketch.insert_spline_point`, `sketch.remove_spline_point`, `sketch.set_spline_tangent`;
subsections "Midpoint lines and normal arcs", "Insert Point on a spline", "Remove Point on
a spline", "Tangent handles of fit point splines", "Sketch splines the geometry kernel
cannot build", "Conic curves in a sketch", "Equation curves in a sketch" (with "Equation
curve variables with a unit").

##### Old main-table rows (old lines 909-921, 943-944)

- `sketch.add_rectangle`: corner a position only, new fixed point; contrast with
  `sketch.rectangle`; width, height values; fixed corner, H/V constraints, width/height
  dimensions; result `curves`, `region` → kept → row.
- `sketch.add_circle`: centre position only, new fixed point; `diameter`; fixed centre,
  diameter dimension; `curves`, `region` → kept → row.
- `sketch.add_point`: `at` position, expressions (mitcad#1897), `fixed` → kept → row (the
  ticket number replaced by a link to core.md "Point coordinates as expressions"; default
  false added from the code).
- `sketch.add_line`: `start`, `end`, `construction`, `centerline`, `mode` two_point /
  midpoint (`center`, `end`, the other side as far); midpoint point made or taken, held by
  `midpoint`; `made` → kept → row; "mitcad#1393" dropped: history.
- `sketch.rectangle`: three modes and their fields, `c` position only, point inputs
  (existing corner, centre at the diagonal's middle), `construction`, `radius` with link;
  four joined lines ccw, H/V or perpendicular, construction diagonal, four arcs, `made`
  order → kept → row; "mitcad#1269" dropped: history.
- `sketch.circle`: five modes and fields, `near` position only, `construction`, existing
  point held by `coincident`; tangent constraints → kept → row.
- `sketch.arc`: four modes and fields; `center` mode's `end` a direction, `clockwise`,
  `inputs.end` rule; `tangent` from; `normal` from/end/toward and side rule; point inputs;
  tangent constraint; normal's coincident or construction line → kept → row (plus the
  normal-mode refusals from the section); ticket numbers dropped.
- `sketch.polygon`: point inputs (existing centre, first corner; circumscribed vertex
  position only), sides 3–256, inscribed default true / side's middle, construction;
  regular polygon, 4 DOF, inscribed/circumscribed construction circles → kept → row.
  "Polygons stored earlier keep their constraints" → kept as present rule "A polygon in a
  stored design keeps the constraints it was stored with".
- `sketch.slot`: three modes and fields, `end` direction, `width`, point inputs (end arc
  centre, middle held at centre line's middle, arc slot centre), `construction` default
  false outline construction; two end arcs, tangent sides, construction centre line/arc;
  straight slot Equal, arc slot by tangents (no Equal, would repeat) → kept → row; ticket
  numbers dropped.
- `sketch.ellipse`: center, major (end of major axis), minor_radius, start/end (elliptical
  arc), construction → kept → row.
- `sketch.spline`: points, degree, closed, tangents, construction; cubic without degree,
  B-spline with; closed fit only ≥3 smooth; tangents fit only with link; `inputs` points,
  start/end for open, neither for closed → kept → row; ticket numbers dropped.
- `sketch.conic`: start/end/apex, rho default 0.5 number/parameter/expression,
  construction; end tangents meet at apex; `made`; refusals; link → kept → row (undo label
  and "one point given twice" added from the section).
- `sketch.set_rho`: curve, rho number/parameter/expression, `""` stops following; undo
  step `Change Rho in <sketch>`; link → kept → row (refusals added from the section).
- `sketch.insert_spline_point`: curve, at; nearest place; fit point between neighbours or
  control point by knot insertion keeping the shape; `made`; link → kept → row (undo label
  added).
- `sketch.remove_spline_point`: curve, point; spline stays; fitted refit, control loses
  point and one interior knot; constraints/dimensions go; unlike `sketch.remove`;
  refusals (too few, used by another curve, projected/derived offset, closing point);
  link → kept → row (undo label, `removed`, keeps its id added).

##### Insert Point on a spline (old 1388)

- Fields, undo label, `made` → kept → row and section.
- Fitted: nearest place, between neighbours, closed spline after the last point on the
  closing stretch; passes through every fit point; may change shape a little; refused on
  an existing fit point → kept → section.
- Control points: knot inserted once at nearest parameter, Boehm, rational too, same curve
  exactly; knots/weights written in full; `degree - 1` neighbours move (fewer where the
  knot exists), keep ids; refused at the ends / closing point, knot already `degree`
  times, point that would move listed twice → kept → section.
- Closed splines alike (closed fitted; control ends one point or unclamped knots) → kept.
- Existing points keep ids, constraints, dimensions; a constraint on a moved control point
  may pull the curve; refused for projected and derived offset curves, as Trim → kept.
- "mitcad#836" → dropped: history.

##### Remove Point on a spline (old 1417)

- Fields, pair of Insert Point, undo label, `removed` lists point and constraints and
  dimensions, spline keeps its id → kept.
- `sketch.remove` of the point deletes every curve using it, spline too → kept
  ("does not change" rephrased as "is another edit").
- Fitted: leaves `points`, refit; open end removed makes the next the end → kept.
- Control: leaves `control`, one interior knot goes, weights follow, written in full;
  which knot (Greville abscissa, shape-keeping one wins, else nearest); up to `degree - 1`
  points move, from both sides (NURBS Book A5.8), change within the knot's spans, keep
  ids; insert + remove gives back the curve within 1e-6 mm; clamped end point: nearest
  interior knot goes, nothing moves, next point the end → kept ("the curve before" →
  "the curve it had").
- Constraints on the point go; `tangent`/`smooth` with `at` at a removed end go; without
  `at` stays (line/circle/arc touches anywhere; at an end the curves share the point,
  refused) → kept.
- Pattern spline freed into plain geometry first with the note → kept.
- Refusals list (no spline, not listed, used by another curve, too few: 2/3/degree+1,
  projected, derived offset, closing point or listed twice, moving point listed twice) →
  kept.
- Example → kept. "mitcad#2326" → dropped: history.

##### Tangent handles of fit point splines (old 1464)

- Handles of `fitted_spline`, code file; automatic or own; `tangents` list form, each
  point once, left out when empty → kept. "as before" dropped: history; "older designs have
  none and keep their shape" → kept as "a spline without it has automatic tangents only".
- `dC/ds` in chord length, direction, influence, 1 ≈ automatic speed; independent of size;
  copies/pattern/Move turn it → kept.
- Solver: inner knot doubled, C1 there, C2 elsewhere; end instead of natural condition;
  closed first point instead of periodic; passes through every fit point → kept.
- Constraints: `tangent` at an end holds direction, only length kept; `smooth` at an end
  wins → kept.
- `sketch.spline` takes `tangents` (fit only, per point or null; Fit Point Spline sends
  drags) → kept.
- `sketch` query `handles` fields (`point`, `at`, `tangent`, `own`, `before`, `after`
  with the tip rule and missing ends, `drag` free/length/held) → kept.
- Equation curve: no `handles`, `set_spline_tangent` refuses with the quoted message,
  `edit_equation_curve` changes it → kept (ticket numbers dropped).
- `sketch.set_spline_tangent`: fields, `side` default `after`, tip rule (three times the
  tip's offset over the chord, negated before), `automatic`; undo label; app merges drag
  steps; point stays; tangent-constraint end counts only the length, tip dragged back over
  the point refused; refusals → kept → row and section (equation curve added to the list:
  decision 2).
- Example → kept.
- Conversion to 3D sketch: own end tangents kept as `free` ends, inner ones automatic →
  kept.

##### Sketch splines the geometry kernel cannot build (old 1905)

- "Since mitcad#4682 Insert DXF makes its splines in the form the kernel builds" → kept as
  a present fact with the link to import-export.md (ticket wording dropped: history).
- "Two gaps stayed: … before … vanished … with no message" → dropped: fixed-bug note (the
  rules that fix them are kept below).
- Saved designs: the knot conditions (inner > degree, end > degree + 1, 1e-9 grouping);
  `kernel_pieces` rule (join at 1e-6 mm with a control point per joint, split otherwise,
  extra end knot copies dropped with their points); first piece keeps the id, others new
  ids right after; unused control point removed unless named by anything listed or fixed;
  load warnings per sketch with the three quoted texts; a spline that cannot be a curve
  (weight ≤ 0, decreasing knots, no length) stays and is named by the recompute; saved
  again opens without warning; code files → kept.
- Recompute: asks the kernel about every spline-like curve (splines, fit point splines,
  conics) built as the view builds it (ModelShapes.cpp: 1e-9 grouping, wrong-length knot
  vector → clamped uniform); warning at the box of the control points with the four
  quoted reasons or the kernel's; other curves shown and bound profiles; view logs what it
  leaves out; `Kernel::curve_refusal` (OCCT, mock, other kernels) → kept ("The new" and
  "as before" dropped: history).
- "Unchanged: Insert DXF and Insert SVG, Finish Sketch's single undo step, and every
  spline the kernel takes" → dropped: history, except "Finish Sketch stays one undo step"
  kept as a present fact.
- Tests (both files with what they pin) → kept.

##### Midpoint lines and normal arcs (old 5113)

- Midpoint line: mode, `center`, `end`, other end as far; middle point new or existing,
  held by `midpoint`; symmetric under drags and dimensions; example → kept.
- Normal arc: leaves `from` of a line or circular arc square to it, side of `end`; centre
  on the infinite line by `coincident`, or from an arc a construction line to `from` and a
  `tangent`; end not straight across; refused from spline or ellipse; example → kept.
- ≥180° arcs end behind the curve; `toward` gives the side; Line tool passes its cursor
  side; worked example (10, 0) → (20, -10), centre (20, 0), 270° → kept ("mitcad#1608"
  dropped: history).
- Line tool draws both arcs by a drag; Midpoint Line tool; citation of the app's section →
  kept (file corrected to `app/COMMANDS-2.md`: decision 6).
- Tests → kept.

##### Conic curves in a sketch (old 5636)

- Definition: start, end, apex, rho in (0, 1); parabola/elliptical/hyperbolic; exact
  rational quadratic Bezier with weights 1, rho/(1−rho), 1; middle at rho of the way;
  shoulder an ordinary point, drag reshapes, tangents through it; rho no solver unknown;
  examples → kept.
- Undo labels → kept.
- Rho as value or parameter (`conic_rhos`, own parameter slot `conics[c4].rho` without
  unit, entity's `rho` keeps the last value; number sets own parameter; `""` stops;
  outside (0, 1) refused; evaluation fails for a parameter outside) → kept; added from the
  code: deleting the conic deletes its record (`modify.rs:471`).
- Refusals of `sketch.conic` and `sketch.set_rho` → kept (also in the rows).
- `sketch` query fields (spline form, `rho_parameter`, `rho_expression`, `geometry`) →
  kept.
- Constraints (coincident, tangent/smooth at ends, tangent line through shoulder;
  Perpendicular refuses) → kept.
- Profiles and features (area by quadrature, Extrude, Revolve, offsets as splines,
  projections as rational spline, DXF rational SPLINE; 3D sketch: rational quadratic
  spline; Copy and Paste keep Rho as number) → kept.
- Edits keep a conic (pieces are conics with own shoulder and Rho; Trim, Break, Split at
  Point; broken pieces smooth with a `tangent` when it solves; Extend along its own
  continuation, hyperbola/ellipse limits; Blend Curve from a conic end; Sketch Fillet with
  line, circular arc or conic, exact trim, Coincident + Tangent, old sharp on the line or
  arc, radius that does not fit refused) → kept here as conic behaviour
  ("mitcad#2255" dropped: history). The fillet row itself is slice E1's.
- `.solidcraft` import maps conics → kept.
- Code pointers (geom2d conic.rs, sketch conic.rs, `EntityKind::Conic`, `ConicRho`,
  `conic_rhos`, solve, modify.rs `reshape`, `extend`) → kept ("mitcad#4730" dropped).
- Tests → kept.

##### Equation curves in a sketch (old 5714) and its unit subsection (old 5839)

- What an equation curve is (three modes, fit point spline, `equations`, re-placed when
  parameters change); code pointers → kept.
- The `| command | fields | result |` table's two rows → kept → main-table rows (all
  fields, defaults, ranges, results) — the old table is replaced by the main-table rows,
  so each command has one row.
- Undo labels, step kinds, edit's step `changed` → kept.
- Examples (three) → kept.
- Formulas (variable, hides parameter, plain number units, trig in radians, units of the
  result, polar point) → kept (qualified "by default (`variable_unit` `none`)").
- Range kept as expressions per mode, may use parameters → kept.
- Points (even spacing, tolerance checks at ¼, ½, ¾ to ⅘ of the tolerance, 8–200, warning
  at 200, closed when end meets start, C2) → kept (code agrees: `MAX_POINTS` 200,
  `MIN_POINTS` 8, `equation.rs:60-62`).
- Fixed and following (points fixed, shared, re-placed before every solve with the same
  number; edit places as many as needed; failing formulas keep last shape with the warning;
  deviation warning; self-crossing profile warning) → kept.
- Kept joined across an edit → kept ("no longer needs" / "no longer fixed" rephrased).
- "No longer an equation curve" (deleted, trimmed, broken, Insert Point; app does not
  offer Insert Point; copies are ordinary; Move undone by the next solve) → kept, with
  Insert Point corrected (decision 1); heading wording "No longer" rephrased "When the
  formulas go".
- Renamed parameters → kept.
- Refusals list with quoted messages → kept.
- Definition (`equations` record form, refused records) → kept.
- `sketch` query `equations` with `point_count`, `variable` → kept.
- Edit Formula (`formula_help` with `variable`) → kept.
- `.solidcraft` import (format 44, explicit/parametric, periodic closed, MitCad names,
  `range` unit with link) → kept.
- "Classes: both commands are the model's own" → kept ("both are model commands of their
  own (classes)").
- Tests → kept.
- Unit subsection: `variable_unit` values, code pointer, the mode × unit table, inside the
  formulas, the range, refusals with messages, the definition ("as before" dropped:
  history), `sketch.edit_equation_curve` keeps the unit, Edit Formula, `.solidcraft`
  format 46 with link, tests → kept.

##### Other topics' fragments reviewed (owners.tsv)

- core.md "Point coordinates as expressions (mitcad#1897)" (`sketch.add_line` example,
  `sketch.add_point`, `sketch.arc`, `sketch.circle`, `sketch.ellipse`, `sketch.polygon`,
  `sketch.rectangle`, `sketch.slot`, `sketch.spline`): left: its subject is expressions as
  point coordinates across all drawing tools (a core rule); the `sketch.add_point` row
  links to it, and slice P's intro links it for the drawing tools.
- core.md "References between the entries of a command array (mitcad#1897)"
  (`sketch.add_line`, `sketch.arc` examples): left: its subject is array references.
- documents.md "Undo, revisions and the saved state" (`sketch.add_point`,
  `sketch.rectangle`): left: undo is its subject.
- sketch-constraints.md "Constraints and dimensions on Fit Point Spline handles
  (mitcad#3619)", "Constraints and dimensions on control polygon segments (mitcad#4706)",
  "Signed point dimensions" (`sketch.add_point`): left: constraints and dimensions are
  that topic's subject.
- sketch-3d.md `equation_curve` (the 3D curve feature) and sweeps-surfaces.md
  `equation_curve.rs`: a different name (the feature type), not this slice's.
- No other topic has a table row of a slice C name; nothing merged, no C-foreign.md.

### K: the constraint and dimension commands

##### Slice K: constraint and dimension commands

###### Old main-table rows (Sketch commands)

- `sketch.add_constraint`
  - `constraint` as in the definition without `id` → kept → row
  - coincident of two curve end points merges; no new constraint; `removed`; `merged {kept, removed}` → kept → row, Points that become one
  - partly implied older constraints replaced; `removed`, `implied_removed` → kept → row, A constraint that replaces one it makes redundant
  - `auto` default false, only when safe → kept → row, Constraints a drawing tool adds automatically
  - `check` default false, `{"check": true}` or refused as it would be → kept → row, A constraint only checked
  - `near` [x, y] optional, perpendicular of line and spline → kept → row (plus: ignored for others; offset curves too, from the code/3946 section)
- `sketch.add_dimension`
  - `dimension` without `id`, `value`, `driven`; `value` default what it measures; `driven`; `text` [x, y] → kept → row
  - (added from code: `scale_sketch`; decision 3)
- `sketch.set_dimension`
  - number/expression changes own parameter; parameter name uses it; `name = expression` renames and sets (link Values) → kept → row
  - value using own parameter keeps it as user parameter; bare name moves it; result `user_parameters`; "mitcad#1535" → kept → row; ticket number dropped
  - driven becomes driving (reference parameter becomes its parameter, same name) → kept → row
- `sketch.set_driven`
  - `dimension`, `driven` default true → kept → row
  - driving again keeps measured value → kept → row, Make Driven section
  - driven: own parameter becomes reference parameter → kept → row, Make Driven section
- `sketch.set_signed`
  - fields; point stays; driving value negated where `b` on negative side; link → kept → row
- `sketch.set_diameter`
  - fields; in place, driving or driven as it is; what uses its parameter keeps value; undo labels; link → kept → row
- `sketch.set_dimension_text`
  - fields; where value shown; undo `Move Dimension in Sketch1` → kept → row
- `sketch.set_active`
  - `items`, `active` default true, `reason` optional with false → kept → row
  - inactive kept, left out of solve → kept → row
  - activating refused when not solving or over-constrained → kept → row (whole message quoted, decision 7)
  - `made` lists items whose state changed; undo labels; link → kept → row

###### Points that become one

- curves joined only through a shared point (Offset chains, chain selection, free-end markers); point-to-point coincident = two ends → kept
- code pointer `sketch/points.rs`; ticket list mitcad#259/260/1191 → kept pointer; numbers dropped
- extend: hit on existing point within full-turn tolerance → end becomes that point; curve reached first, else lower id, never own → kept
- projected/computed/pattern point → new end with point-to-point coincident → kept
- end point stays (mitcad#362): only extended curve ends it, not fixed/projected/computed/pattern → moves onto curve, keeps id/constraints/dimensions; extent constraints (length, arc length, midpoints) go; coincident holds it → kept
- plain-number own-parameter dimension takes new measure; expression/shared keeps value and holds → kept
- any other end new point; T junction not a split; collinear lines stay two → kept
- trim (mitcad#1191): cut end on existing point within Extend's tolerance; touching curves within ~5e-5 of sketch size → kept
- same rules: crossing curve's point first, else lower id, never trimmed curve's → kept
- lone point / other curve's end held with point-on-curve coincident unless already held → kept
- projected/computed/pattern point holds new end with point-to-point coincident → kept
- point-on-curve of the joined point on the trimmed curve goes → kept
- both curves trimmed at a crossing in either order end in one point, also touching arcs → kept
- cut in the middle of crossing curve (T) is a new point "as before" → kept; "as before" dropped (history)
- joined end meeting curve tangentially (directions within 1e-3) gets `tangent`, as Line/Arc tools (mitcad#1220) → kept; number dropped
- not where active tangent/smooth holds; not two lines, ellipse or derived offset curve; not when implied or conflicting → kept
- tangent replacing cut-off end: old tangent to a curve no longer touching goes → kept
- tangents still constraining something stay (point the curve has, curves sharing a point, no replacement: angle join, split trim) → kept
- slot extended by a second one, top trimmed, "held as before" → kept as "stays held"
- add_constraint coincident of two curve ends (lines, arcs, elliptical arcs, spline ends) merges; kept point choice (fixed, more names, lower id); renaming (curve ends, constraints, dimensions, text frames) → kept
- constraints saying nothing go (distance between them, point-on-curve on the curve it ends, duplicate); symmetric to itself → point on line → kept
- solved with coincidence first; merge not solving or over-constraining refused, nothing changes → kept
- stays a constraint when no curve end (lone, centre, spline inner), one curve has both, both fixed, projected/computed/pattern → kept
- "Existing constraints are not migrated" → kept as "Point-to-point coincidents a sketch already has stay constraints: only a new one merges"
- (added from sketch-constraints "Inactive constraints": merge keeps the active of an inactive/active duplicate; the source text stays there too as context)

###### Sketch conflict messages as whole messages (mitcad#3159)

- conflict texts and partly redundant items are failures' texts (`notice::FeatureError`); ticket refs mitcad#1566, mitcad#1992 → kept; numbers dropped
- one whole message per case, only counts as values, translated as one (`docs/translations.md`) → kept
- sentences naming items are the detail (agents, log, `agent_text`) → kept
- items painted "as before": refusal's `[conflicts: …]`, query `conflicts`, notice `target` → kept; "as before" dropped
- sketch that does not solve: messages and forms (projected/fixed/neither; one; none; plural template) → kept
- refused edit: list of `conflict::Change` (checked against conflict.rs:128-152, identical) and three cases with examples → kept
- (added from code: implied-in-full family; decision 5)
- agents' detail example; `[conflicts: k14]` line → kept
- partly redundant: `conflict::partly`, `notices`, examples, `target`, `partly_redundant` → kept
- app: `SketchConflict.cpp` `splitConflict`; Sketch Palette `SketchModel::load` → kept
- code and tests list → kept

###### Perpendicular to a spline (mitcad#3902)

- line with spline/fitted_spline either order (GitHub #1344 dropped); right angle to tangent; one DOF; no helper geometry → kept
- place met already: clamped end, fit point at line end or point on line, coincident point also between fit points; shares parameter; keeps through edits → kept
- else own contact parameter, starts nearest right-angle crossing, kept on line, follows → kept
- picked place link → kept (points to the #### below)
- spline with circle/arc/spline refused "Perpendicular takes a spline only with a line" → kept
- ellipse/elliptical arc/conic/point "refused as before, messages now naming splines" → kept with the actual messages (decision 2); history dropped
- two lines, line+circle/arc, two circles/arcs "unchanged (mitcad#2114)" → dropped: history ("unchanged"); replaced by "are the definition's `perpendicular`"
- removing removes only it, holding coincident stays; one undo step → kept
- line perpendicular to derived offset curve (offset of chain with spline or ellipse; not solver unknowns; projected spline offset): along source normal at exact offset → kept
- coincident on result curve gives place (`PointOnOffset`); else free along source part, starting nearest crossing → kept
- round corner arc and non-line with result curve refused in words; follows distance and source → kept
- solver/sketch/app code pointers ("the new `Constraint::OffsetPerpendicular`": "new" dropped) → kept
- tests (solver, model-tests, reported design by content id, UI test) → kept

###### Perpendicular to a spline at the picked place (mitcad#3946)

- applies to spline/fitted_spline or derived offset curve sharing no point; several or no crossings → pick chooses → kept
- `near` sketch coordinates; stores `at` = parameter nearest `near` for perpendicular without `at`; ignored for others; tool sends click; selection picks send none → kept
- `at` optional number saved; contact from line crossing nearest curve point at `at`; kept through edits, recompute, save/open; no crossing → curve point at `at`, line brought there → kept
- parameter not position so moves/rotations/scales keep crossing → kept
- solve slides picked contact reluctantly; turns about picked place; leaves only where impossible → kept
- place met already wins over `at` "as before" → kept; "as before" dropped
- without `at` "(older designs, picks from the selection)" starts nearest crossing "as before" → kept as "Without `at` (a pick from the selection)"; "older designs"/"as before" dropped (history)
- `at` on other curves ignored → kept
- example JSON → kept
- code pointers (`picked_place`, `seat_perpendicular_contact`, `Holds::perpendicular`, `pickedPlace`, `perpendicularAt`) → kept (merged with 3902's code paragraph)
- tests (solver pick, model-tests pick) → kept (merged Tests paragraph)

###### Sketch dimensions from a line's or an arc's midpoint (mitcad#4587)

- "Cloud report #1801"; "as the constraints of mitcad#3356 do" → report number dropped; link to sketch-constraints midpoint section kept
- slot positioned from centre line middle, measured tip to tip, no point entity → kept
- Where: distance, horizontal/vertical (signed or not), point_line_distance; in add_dimension and sketch; example; nothing else (tangent_point_distance point, linear_diameter entity); plain id never midpoint; written as read; query lists → kept
- What: midpoint definition; driving holds solver stand-in point; slot middle and full span; driven measures → kept
- Refused: other curve's midpoint before solve → kept with the code's message (decision 1); line's midpoint from the line → kept
- Edits: remove curve removes; Trim/Extend/Meet/Fillet treat as constraints; fillet full-side line takes over; Break/Split drop with note text; copies; Convert to 3D Sketch carries "(mitcad#4724, its own section at the end of this file)" → kept, reference rephrased "see sketch-3d.md"; copy into 3D leaves out; drawings → kept
- Files: "older designs read as before; a design with one is read by this version on" → dropped: history (version note)
- Sketch Dimension UI behaviour (construction middle click, triangle, point wins, solid middle picks curve "as before", right-click *Midpoint*, menu items, pairs) → kept; "as before" dropped
- code and tests (unit, UI with reported design when private files have it) → kept

###### Make Driven and Make Driving on a sketch dimension (mitcad#2055)

- one undo step named by the switch, Make Driven / Make Driving → kept (label by the flag, decision 4)
- "(before, both were Change Dimension in Sketch1)" → dropped: history
- as `sketch3d.set_driven` names its steps → kept
- driving again keeps measured value; over-constraining driving refused in words, stays driven → kept
- context menu sends it → kept
- code, tests → kept

###### Other topics' fragments reviewed (owners.tsv)

- sketch-constraints "A constraint that replaces one it makes redundant" → merged (K-foreign 1); all facts kept → A constraint that replaces one it makes redundant ("without ids since mitcad#1566", "mitcad#287", "mitcad#865", "refused as before" dropped: history/ticket numbers)
- sketch-constraints "A constraint only checked" → merged (K-foreign 2); all facts kept; mitcad#2184 dropped
- sketch-constraints "Radius and diameter switched in place (mitcad#3213)" → merged (K-foreign 3); all facts kept; "GitHub mitcad/Mitcad#792", "(mitcad#231)" dropped
- sketch-constraints "Constraints a drawing tool adds automatically" → merged (K-foreign 4); all facts kept; mitcad#1024 dropped; two refusal cases added from code (decision 6)
- sketch-constraints "Inactive constraints and dimensions" → left: its subject is the inactive state of constraints and dimensions (definition fields, solve, query, drawing); the `sketch.set_active` facts are in the row too
- sketch-constraints "Placed dimension values follow translated geometry" → left: subject is drags and moves carrying `text`; row links it
- sketch-constraints "Signed point dimensions", "Symmetry of circles with fixed radii", "Symmetry about a center point", "Coincident of a point and a circle…", "Tangent of a line and an ellipse", "Constraints and dimensions on control polygon segments", "… on Fit Point Spline handles", "Arc sweep dimensions", "Tangent dimensions between circles", "… to the far side", "Tangent distance from a line that cuts the circle", "A full circle keeps its cap past the radius", "Equal spacing in sketches", "Auto Constrain of a sketch", "Angle dimensions", "A line's or an arc's midpoint as a constraint's point" → left: subjects are constraint and dimension types (examples use the commands)
- core "Values", "References between the entries of a command array", "Point coordinates as expressions" → left: core subjects; rows link Values
- parameters "Move to User Parameters…", "`move_to_user_parameters`" → left: parameters subject
- sketch-geometry sections of other slices naming these commands (Rounded corners of offsets…, Holding moved geometry…, Linked Convert to Curve…, Mirror holds each point once, Circles tangent to derived offsets, Scaling a sketch, One sketch dimension label per offset distance) → left: slices O, E2, F

### E1: remove, trim, extend, break, fillet and chamfer

#### E1 completeness check (sketch.remove, set_construction, set_centerline, set_fixed, trim, extend, extend_to_meet, break, fillet, chamfer)

##### Old main-table rows

###### `sketch.remove`
- point takes curves using it; curve its unshared points → kept → row
- except a projection's own point (mitcad#4128 link) → kept → row (link, no number)
- constraints/dimensions on removed entities go → kept → row
- derived offset's computed curve/point refused alone, message text → kept → row
- its source goes with the offset → kept → row
- all of a derived offset's curves picked go with its record → kept → row (link)
- offset `k8` removed leaves plain geometry, "no longer tied" → kept → row ("not tied")
- pattern `k5` removed: Free Pattern; copy removed → `skipped` → kept → row
- projected point used by own curve stays as ordinary point → kept → row (link to sketch-projections)
- ticket numbers mitcad#4128, #361, #4525, #1755, #2007, #3182 → dropped: history

###### `sketch.set_construction`, `sketch.set_centerline`, `sketch.set_fixed`
- fields and defaults → kept → rows; meanings added from the schema (set_fixed takes curves: decision 7)

###### `sketch.trim`
- cuts: crossings, lone points and other curves' ends on it, exclusions (centre, major point, shoulder, spline inner point), tolerance, own ends/centre/fit points never, no cut at own open end → kept → row (tolerance clarified: decision 3)
- same piece as the app's Trim and Break preview → kept → row
- no cut / closed with < 2: deleted → kept → row
- cut at a point lying on it ends there, its point-on-curve goes → kept → row
- cut end on existing point becomes it; projected/computed point: coincident; T: new point on crossing curve → kept → row
- tangent at join added; stale tangent goes → kept → row
- middle trim: line pieces collinear, arc/elliptical arc pieces equal → kept → row
- closed spline rest → spline by control points → kept → row
- refused for projected curve (also extend, fillet, chamfer) → kept → section "Trim, Extend and Break"
- offset's curves first freed + note text (also extend/fillet/chamfer) → kept → section
- pattern first freed + note text (also extend/fillet/chamfer) → kept → section
- trim/extension ending on derived offset's curve ends in plain point → kept → section
- mirror's `symmetric` keeps the curve as it was → kept → row + "Trim and Extend keep a mirror's copy"
- ticket numbers (#3681, #1191, #1220, #1314, #783, #357, #1755, #2007, #361, #4239) → dropped: history

###### `sketch.extend`
- extends nearest end (line or arc) to next curve; arc round → circle; joins existing point / coincident for projected; else on curve; result `joined` → kept → row
- mirror's symmetric kept → kept → row + section

###### `sketch.extend_to_meet`
- fields, picks, `result` counted round → kept → row (also merged the second row of old "Extend to Meet in a sketch": fields, result keys `joined`, `results`, `result`)
- extends/shortens both, ends become one point; constraints keep meaning; refused where never meet → kept → row + section

###### `sketch.break`
- all facts (modes, pieces, hand-over of constraints, notes, length → driven distance, refusals, result, undo labels, work steps) → kept → row (short) + section "Break and Split at Point" (full)
- mitcad#2108, #3681 → dropped: history

###### `sketch.fillet`
- curve kinds (lines, arcs, elliptical arcs, conics; ending together when curved) → kept → row + "Sketch Fillet"
- `curves`/`points` → kept → row
- old corner kept on underlying curves; length → distance; Midpoint/Equal move to full side → kept → row + section
- conic trimmed to exact piece, Coincident + Tangent at join (mitcad#2255) → kept → row + "Sketch Fillet"
- several corners: one radius dim, others Equal → kept → row + section

###### `sketch.chamfer`
- `a`, `b`, `distance`, `distance2` or `angle` → kept → row; `curves`/`points`/`flip` added from the several-corners section
- line + dimensions from kept corner; Midpoint/Equal move → kept → row + section

##### Old sections

###### Trim, Extend and Break start from the sketch as shown (mitcad#2788)
- trim/extend/break store shown positions first; solve starts from them → kept → "Starting from the sketch as shown"
- stored ≠ shown after parameter change outside (Parameters dialog, expression) → kept
- edit makes another system (circle → arc radius from ends) → could solve to another solution → kept
- the cap-above-chord example (bad outcome described) → dropped: fixed-bug note; the present rule (cap goes between chord ends, arc ends there, the rest stays, one undo) → kept
- "Now the cap goes …" → rephrased present
- Code pointers modify.rs trim/extend, breaks.rs → kept
- Tests trim_cap_2788_tests.rs (both), sketch_trim_cap_2788_tests.rs → kept → Tests of "Trim, Extend and Break"

###### Extend to Meet starts from the sketch as shown (mitcad#3042)
- extend_to_meet stores shown positions as trim/extend/break do; ends go to the meeting point as solved; others start where shown → kept → "Starting from the sketch as shown"
- positions stored once picks taken; never-meeting / already-meeting refused before → kept
- reported-screenshot sketch test (49 mm circle, rim diameter parameter, chord, collinear line; click on upper cap; undo) → kept → Tests (generic)
- Code meet.rs; tests extend_meet_tests.rs (`the_meet_starts_from_the_sketch_as_shown_not_as_stored`), sketch_trim_cap_reported_3042_tests.rs → kept → Tests of "Extend to Meet in a sketch" and "Trim, Extend and Break"

###### Extend to Meet in a sketch (mitcad#2178)
- what it does, kinds of curve pairs, undo label, work step kind and `changed` → kept → "Extend to Meet in a sketch"
- second table row (command fields result) → merged into the main row (one row per name)
- example JSON → kept
- where they can meet; what stays; which result (Tab, app preview `ExtendToMeet.cpp`); one point (as Extend's end, mitcad#362); constraints keep meaning; tangent when solvable → kept
- refusals in words; projected named by order (mitcad#2840, GitHub #906) → kept (numbers dropped)
- offset/pattern freed with trim's notes (mitcad#1755, #2007) → kept
- Code geom2d meet.rs (`meet_results`, mitcad#4730), meet.rs → kept
- Tests: extend_meet_tests.rs, meet_projected_2840_tests.rs, sketch-edit test, UI tests (sh, windows, macos) → kept; `core.model.sketch` path and "the UI (extend_meet_tests.rs)" → dropped: wrong references (decision 5)

###### Sketch Fillet at elliptical arcs (mitcad#3233)
- corner selection as arcs; a/b, curves, points; trimmed ellipse chord both corners; a/b refused message → kept → "Sketch Fillet at elliptical arcs"
- fillet on exact offset (as conics, #2255); elliptical arc keeps centre/major/minor radius; "now ends" → "ends" at touch point; shared end tangent with `at` → kept
- sharp corner as point on both → kept
- solver holds line/arc tangent at shared end; README link; arc elsewhere as Tangent ellipse–circle (#3235); line elsewhere refused + message → kept (numbers dropped)
- pre-check: fillet touches both, curvature limit, corners leave some (length in mm); refusal names curve + largest radius; sketch unchanged → kept
- "Circles, ellipses and splines are still refused" → kept → "Sketch Fillet" (Curves bullet)
- examples → kept
- Tests sketch_fillet_elliptical_arc_3233_tests.rs (all items), fillet.rs, ellipse_joins.rs → kept (paths corrected: decision 6)

###### Sketch Chamfer at several corners at once (mitcad#3942)
- two selection forms, refusals and message; sizes and both refused → kept → "Sketch Chamfer" + subsection
- examples → kept
- corners found as fillet (`corners_of`), held lines a corner too (unlike Fillet), counted once, only lines + three refusal messages, parallel lines → kept
- which line takes distance (first given / counter-clockwise rule, rectangle examples) → kept
- `flip` rules and refusal → kept
- pre-check sizes, messages, line takes all → refused naming length; agent detail; nothing changes → kept
- each corner bevelled as a/b; first corner dimensions + comments; others by expressions; Equal Distance one parameter; `made`, `parameters`; undo label → kept ("as before" dropped)
- app sends it + COMMANDS.md link → kept
- Tests sketch_chamfer_corners_3942_tests.rs (full list), cli.sketch_chamfer_corners → kept
- "GitHub mitcad/Mitcad#1362" → dropped: history

###### Sketch Chamfer and Fillet keep midpoints and equal lengths (mitcad#4086)
- corner kept as point (virtual sharp); length → distance → kept
- report anecdote (chamfer refused for midpoint points) → dropped: fixed-bug note; rule kept (such points do not block)
- full side: which constraints move, made only when needed, keeps DOF; infinite-line constraints stay → kept
- trimmed at both ends: one full side; held ends replaced by new point (decision 1, restated precisely) → kept
- conflicts refused in words, conflict.rs `blocked` → kept (+ link to conflict messages section)
- mitcad#1566 case "now holds" → kept as rule (line–arc fillet not blocked by Equal); extended-corner Equal still blocks → kept
- Code pointers → kept
- Tests sketch_chamfer_midpoints_4086_tests (full), cli reported test (cloud-1545 folder), sketch_conflict_message_1566_tests (two tests), UI sketch-conflict json and mitcad-ui → kept

###### Trim and Extend keep a mirror's copy (mitcad#4239)
- Mirror's `symmetric` of whole curves (#3491 link) → kept
- "used to leave … copy followed …; circle made arc refused; GitHub #1469 drag-trim" → dropped: fixed-bug note; the still-true fact "a symmetry of an arc and a circle is not supported by the solve" → kept
- full side rules (line one end / extended, arc, middle trim, extend in place new point, arc round equal, tangent/smooth move) → kept
- circle made arc: centres' symmetric + equal where radii held → kept
- DOF rule → kept
- "Break's hand-over (symmetric goes, #2108), Fillet/Chamfer full sides and Mirror's holds are unchanged" → kept as "`sketch.break` … goes"; "unchanged" → dropped: history
- Code pointers → kept; Tests trim_mirror_4239_tests.rs → kept ("reported" dropped)

###### Rounded rectangles and fillets of several corners
- `sketch.rectangle` `radius`: four arcs, `made` order, radius dimension comment, Equal; refusal message → kept here (slice C's rectangle row links to this anchor, which is unchanged)
- fillet several corners: `curves` rules, `points` rules + message, both forms refused → kept
- each corner as a/b; one radius + Equal; pre-check message; undo label; arcs count as lines; other curves refused → kept
- examples → kept; app's rounded rectangle and Curves or Corners → kept
- Tests sketch_rounded_rectangle_867_tests.rs → kept
- (mitcad#867) → dropped: history

###### Fillets at corners of arcs
- all facts (a/b rules + messages, curves, points, held corners within 0.01 mm, which circle, tangent, trimmed, corner point kept, arc keeps centre/radius, arc length/midpoints removed, length → distance, stays fully constrained, several corners, pre-check with bisection + two messages, tangent ends no corner + three messages, circles/ellipses/splines refused, conics and elliptical arcs same selection) → kept ("as before", "since mitcad#3233 (… in commands.md)" dropped)
- examples → kept
- geom2d fillet.rs (#4730), `fillet_curves` → kept
- Tests sketch_fillet_arcs_1192_tests.rs, UI tests → kept
- (mitcad#1192) → dropped: history

##### Other topics' fragments reviewed
- sketch-constraints "Angle dimensions" (`sketch.chamfer`'s angle gives neither reverse field) → left: the angle dimension's subject
- sketch-constraints "A line's or an arc's midpoint as a constraint's point" (`sketch.set_fixed`, `sketch.remove` take no `c4:mid`) → left: the constraint's subject
- sketch-constraints "Equal spacing in sketches" (`sketch.remove` removes it) → left: equal spacing's subject
- sketch-projections "Deleting a projected point a curve uses" → left: projection rule; the remove row links it
- sketch-projections "Projection Link … what a projection reused" (removal hands points over) → left: projection rule
- Other sketch-geometry sections naming these commands (Points that become one, A projection's own point stays, Deleting a derived offset's whole result, offsets' sections, Copy and paste, Remove Point on a spline, The work steps, Sketch blocks, Reported designs …) → left: slices K, F, O, E2, C, G (rows link to them by old anchor)

### E2: drag, move, scale, mirror, patterns, copy and paste

##### Slice E2: moves, patterns, copies

New entries: main-table rows `sketch.drag`, `sketch.move`, `sketch.mirror`,
`sketch.circular_pattern`, `sketch.rectangular_pattern`, `sketch.edit_pattern`,
`sketch.paste`, `paste_sketch`; query row `sketch_fragment`; prose entry
`### Scaling a sketch` (`sketch.scale`); subsections `### Dragging a selection`,
`### Moving and copying sketch geometry` (`#### Rotating sketch geometry`,
`#### Holding moved geometry where it was dropped`, `#### Moving and copying
texts`), `### Mirror holds each point once`, `### Sketch patterns` (`####
Guided copies and size increments of sketch rectangular patterns`, `#### Sketch
Rectangular Pattern's Distance Type`), `### Copy and paste of sketch geometry`,
`### Paste a sketch as a new sketch`.

###### Old row `sketch.drag`
- fields entity/to, by, radius, from+to; entities with by → kept → row (radius unit mm added from the schema)
- pulls as far as constraints allow → kept → row
- derived offset pulls source chain → kept → row
- entities drags a selection, link → kept → row
- ellipse rim by from/to, link to sketch-constraints → kept → row

###### Old row `sketch.move`
- entities and/or texts (mitcad#1911), link → kept → row (ticket dropped)
- by / from+to Point to Point read before the move (mitcad#1563) → kept → row
- rotate {center (left out: middle), angle} → kept → row
- copy → kept → row
- hold (mitcad#1645), link → kept → row
- read once; expression in by/from/to/center refused in words (mitcad#1912) → kept → row and "Moving and copying sketch geometry"
- move keeps constraints (points dragged) → kept → row
- copy copies constraints among the entities → kept → row (refined: not dimensions, turned copy without directional; decision 1)
- derived offset's curves move source chain; copies ordinary → kept → row
- made lists copies → kept → row
- rotation turns what holds to the axes, link → kept → row

###### Old row `sketch.mirror`
- entities, axis line or "x"/"y" made in same undo step if none, link (mitcad#876) → kept → row
- copies with symmetric constraints; ellipse equal minor radius → kept → row
- points on the axis shared → kept → row ("not copied and held on it", as the 3491 section)
- axis line among entities left out (refused only when nothing else) → kept → row
- point whose curve is mirrored too gets no symmetry → kept → row
- lines/circles/arcs sharing points hold each point once, link → kept → row

###### Old row `sketch.circular_pattern`
- entities, center (new point fixed or held by signed dims when expression, mitcad#1912) → kept → row; detail and example → "Sketch patterns"
- count originals included → kept → row
- angle default full turn, negative clockwise → kept → row
- symmetric (mitcad#2693) → kept → row
- radial_count default 1, first row included, ≤1000 instances → kept → row (limit generalised, decision 2)
- radial_spacing positive, needed for >1 row, along the line from center through the middle → kept → row
- result patterns record, constraints [id] → kept → row

###### Old row `sketch.rectangular_pattern`
- entities, direction default [1,0] → kept → row
- direction2 at any angle, not parallel, default quarter turn ccw (mitcad#1969) → kept → row (decision 3)
- count [n1,n2]; spacing signed, negative against direction, not zero (mitcad#447) → kept → row
- symmetric [bool,bool] → kept → row
- guide, size_increment, link (mitcad#3525) → kept → row
- (added from the Distance Type section) distance_type, gap → row
- result as above → kept → row

###### Old row `sketch.edit_pattern`
- pattern k5; count n or [n1,n2]; angle; spacing; direction; direction2 null/left out → kept → row
- center as circular's; entities; symmetric bool / [b1,b2] → kept → row
- radial_count, radial_spacing; spacing stays stored when rows go back to one (mitcad#2693) → kept → row
- guide, size_increment null takes away (mitcad#3525) → kept → row (plus "left out: kept; circular refuses" from the 3525 section)
- the copies follow → kept → row
- (added) distance_type, gap as stored → row

###### Dragging a selection
- entities + by drags together as sketch mode does (mitcad#837) → kept → "Dragging a selection" (ticket dropped)
- example → kept
- every point pulled once, shared point once; one solve; undo `Drag in Sketch1` → kept
- constraints/dimensions hold, set rigid, fixed holds, outside follows → kept
- derived offset pulls source chain → kept
- entities by only, not with entity; empty refused → kept (also in row)

###### Rotating sketch geometry
- move turns with rotate, Point to Point (mitcad#1563, GitHub #212) → kept → "Moving and copying sketch geometry" (tickets dropped)
- two examples, angle radians → kept → "Moving and copying sketch geometry"
- Point to Point by to − from, ids or positions, read before; neither by nor rotate → kept → same
- without center: middle of the box round the points, circle's whole round → kept → "Rotating sketch geometry"
- rotation drags to turned places; constraints/dims to axes turn → kept
- "a horizontal line turned by 90 degrees collapsed to a point, and a rectangle with it (the selection disappeared)" → kept as the reason in present terms ("would collapse to a point"); "the selection disappeared" dropped: history (the bug's symptom)
- quarter/three-quarter turn swaps horizontal/vertical (points, equal spacing modes, distances); half turn keeps; signed distance swaps a/b → kept
- other angle: parallel/perpendicular to the first; level/plumb distance → distance; others deactivated with the note text; notes say which → kept
- copy leaves out directional constraints of turned copies "as before" → kept → "Rotating sketch geometry" and "Moving and copying sketch geometry" ("as before" dropped: history)

###### Holding moved geometry where it was dropped
- hold (mitcad#1645, GitHub #245): constraints as add_constraint, Target Point/handle, added after the move in its undo step → kept → "Holding moved geometry…"
- example → kept
- with copy a moved entity stands for its copy → kept
- two curve ends held stay two points (unlike add_constraint, link) → kept
- refused hold left out, move kept, warnings text → kept
- code `SketchEdit::hold_moved` → kept; test file → kept → Tests paragraph after "Moving and copying texts"

###### Moving and copying texts
- texts (mitcad#1911, GitHub #369), QR codes too, any move, either list empty not both → kept → "Moving and copying texts"
- two examples → kept
- frameless text moves anchor, rotation turns angle in (-π, π] → kept
- text in a frame follows its rectangle (corners, fourth corner, lines), rotation turns its constraints; at/angle become frame's corner/direction → kept
- text on a path refused with message → kept
- without center rotate about entities, frames' rectangles, other texts' anchors → kept → "Rotating sketch geometry" (with texts)
- copy: each text copied, frame with rectangle, copy follows text parameter; made order → kept
- code `text_move.rs`; test file → kept

###### Scaling a sketch
- sketch.scale (mitcad#860, sketch/scale.rs): sketch, factor (a\nnumber greater than zero), center (id or numbers; expression refused, mitcad#1912; origin default); whole sketch; undo `Scale <sketch>` → kept verbatim but the tickets → "Scaling a sketch"
- example `{"cmd": "sketch.scale", "sketch": "F1", "factor": 2.5}` → kept
- points move; radii, minor radii, text places/heights/line spacings (QR module), dimension value places scale; origin and axes stay → kept
- driving length dims, offset distances, rect pattern spacings multiplied; angles stay → kept
- refused with projected/intersected/linked geometry, or a length value from a parameter → kept
- (added from the schema) result `made` with copy → kept
- **Scaling a selection (Sketch Scale, mitcad#2109)**: entities, dimensions scale/keep, copy; examples → kept (ticket dropped)
- selected points/radii/heights scale; frame with rectangle; path text refused unless its curve; origin/axes stay → kept
- inside the selection: scale multiplies, parameter refused with message and [conflicts] line; keep solves, refusals → kept
- ties to the rest kept while holding, removed otherwise; notes count; `removed` → kept (three note forms, decision 4)
- partial offset/pattern refused; circular center counts; projected in selection refused, outside not → kept
- copy: copies with constraints, no dimensions; made order → kept
- without entities but keep/copy: whole sketch → kept (merged with the angle case, decision 5)
- code; test file → kept → Tests paragraph
- **Turning while scaling (mitcad#2811)**: angle radians ccw default 0, formula; without entities and with angle whole sketch → kept; "An angle of 0 is the scale alone, exactly as before" → kept without "exactly as before" (dropped: history)
- example → kept
- directional constraints turn by Move/Copy rules (quarter, half, other angle details) → kept by link to "Rotating sketch geometry" (the same rules; the detail was a duplicate) and "each said in the notes"
- ties no longer holding removed and counted → kept
- dimensions scale/keep as without turn → kept
- text angle/frame direction; rect pattern directions; fit spline tangents → kept
- copy scaled and turned, turned copy leaves out horizontal/vertical → kept
- test file → kept → Tests paragraph
- **The first dimension scales the sketch**: add_dimension scale_sketch (preference, default) scales about origin by value/measure, one undo step → kept (subject is `sketch.add_dimension`, slice K: kept here because it is the scale rule; K's row should name `scale_sketch` and link here)
- only lengths, only when no other dim/offset/rect pattern/projected/fixed besides origin and axes; driven nothing → kept
- constraints kept; text heights; text place scales → kept
- result scaled; equal value scales nothing; typed value → kept
- (added) test file `sketch_scale_860_tests.rs` (named by the old code comment's section, from `core/model-tests/sketch-edit/src/lib.rs`)

###### Mirror holds each point once (mitcad#3491)
- ties each copy so every point held once, shared points (slot, offset, chain, mirror of a mirror; GitHub #1180) → kept (ticket dropped)
- "Before, each curve got a Symmetry of its own… Redundant: 22 constraints…" → dropped: history (the old behaviour); the present rule "redundant lists none of the mirror's constraints" kept
- copies follow originals "as before", no freedom of their own → kept ("as before" dropped)
- how it chooses: solve-driven candidate loop; not solving → Symmetry of each whole curve ("as before" dropped) → kept
- order arcs/circles then lines; whole, centres:false, points, Equal radius; reason; leftover freedom; half circle repeat → kept
- arc whose centre another copied arc holds: centres false, SymmetricEnds; add_constraint takes it for two arcs about a line → kept; "written only when false, so older designs read and save as before" → kept "written only when false" (compat clause dropped: history)
- arc's end held by direction, MirrorDir equation; "same value and gradient as before, but the opposite direction is no longer a second solution" → kept as present rule (no second solution); large edit cannot flip → kept
- points on the mirror line: own, Coincident once unless … → kept
- "Unchanged: a point's own Symmetry, ellipses, splines, a Symmetry by hand (mitcad#865 radii), other Modify commands" → kept as "Held by the plain Symmetries" (present wording; ticket dropped)
- sketches saved before keep what Mirror wrote; nothing rewritten on open; warning text and counts; recognition rule → kept as "Mirror Symmetries that hold points twice" (present wording)
- Auto Fix offers and fixes; hold_once; ids; acceptance condition held_once; refusal message; never removes …; no command or button → kept
- Tests: mirror_holds_3491_tests (cases), solver test, model test (reported case, the freedom-count explanation, drag/save/undo, the saved design and Auto Fix) → kept (wording "what Mirror wrote before" → "Symmetries of every whole curve")

###### Guided copies and size increments of sketch rectangular patterns (mitcad#3525)
- GitHub #1170 → dropped: ticket number
- two optional fields in command and record, left out unset, no file version, older MitCad refuses as unknown field → kept (worded "a MitCad that does not know them")
- examples → kept
- guide: curve/point rules; one row; pitch; reach; centred points move; Slid/PointOnCurve/TurnedVector; no dof; start place; refusals with messages; past the end refuses edit; deleted guide note → kept ("the rest as before" → "the rest as for any copy")
- size_increment: dimension, step, slot name, copy order formula, example values, RadiusStep halved for diameter, zero or less refused when, deleted dimension note → kept
- edit_pattern takes guide/size_increment, null removes, left out kept, circular refuses; sketch query lists both, step in values → kept
- solver equations, code pointers → kept
- Tests: model test (reported row of slots …), solver Jacobian check, cli.sketch_pattern_guide_reported (design described generically; its folder name `github-1174/`, "Sketch5", "Extrude5" dropped: they name the reported design's items), panel UI tests → kept

###### Sketch Rectangular Pattern's Distance Type (mitcad#3957)
- per direction what spacing is (GitHub #1360) → kept (ticket dropped)
- distance_type values, spacing "as before" → kept ("as before" dropped); extent rule; fit; defaults for create/edit; negative = Flip → kept
- gap: Minimum Gaps, values, slots, made with first fit, kept → kept
- Fit to Extent: count computed, count not read, width rule, basis, exact measures, step, refusals → kept
- counts follow: synced every edit, re-solve, evaluation remake, skipped → kept
- stored: written only when not spacing / once made; "older patterns read as before" → kept as "a pattern without them reads as Spacing in both directions"; sketch query carries both, values order → kept
- code; tests → kept

###### Copy and paste of sketch geometry
- Copy/Cut/Paste (mitcad#788): query fragment, paste, plain JSON; Cut = copy + remove → kept (ticket dropped)
- examples with answers → kept
- what is copied … → kept; (added) link to Sketch blocks for a whole instance (the blocks section's fact, left: slice F)
- constraints and dimensions kept rule (mitcad#500); equal spacing; left_out; inactive stay inactive (mitcad#721) → kept (tickets dropped)
- origin and axes references; target's own made; curve starting at origin → kept
- values: value, expression, parameters; paste takes expression or value with warning; text parameter (mitcad#664) → kept
- base point rule; at - base; sketch's own coordinates → kept
- held directions rules → kept
- warnings of a paste → kept
- one undo step, made order, refusals → kept
- outline/points for preview → kept
- 3D sketches (mitcad#1661): kind 3d, sketch3d.paste, sketch.paste refuses → kept with a link to sketch-3d.md
- clipboard MIME type, app reference → kept
- classes, code, tests → kept

###### Paste a sketch as a new sketch (mitcad#2904)
- planar sketch pasted as own sketch (GitHub #798), Redefine Sketch Plane moves it → kept
- the `paste_sketch` Command table row → moved to the main table row `paste_sketch` (Fields, Result verbatim)
- example → kept
- what the copy is; own parameters; references; refusals with messages; one undo step → kept ("no longer resolves" → "does not resolve")
- app Copy/Paste on Browser/Timeline → kept
- "Copy and Paste of geometry inside an open sketch (`sketch.copy`, `sketch.paste`, the system clipboard) are not changed" → dropped: history ("not changed"); replaced by a present pointer to "Copy and paste of sketch geometry" (`sketch.copy` is an app command id, not a model command)
- code, schema, app code, tests → kept

###### Other topics' fragments reviewed
- documents.md "Undo, revisions and the saved state" (`sketch.drag` per mouse move) → left: subject is undo grouping
- sketch-constraints.md "Placed dimension values follow translated geometry" (`sketch.drag`, `sketch.move`) → left: subject is dimension values; linked from "Moving and copying sketch geometry"
- sketch-constraints.md "Dragging an ellipse's rim" (`sketch.drag` example) → left: subject is the ellipse rim; linked from the row
- sketch-constraints.md "Equal spacing in sketches" (`sketch.move` copy, `sketch.edit_pattern`) → left: subject is equal spacing
- sketch-constraints.md "Inactive constraints and dimensions" (`sketch.move` copy of an inactive constraint) → left: subject is inactive constraints; the fact also stated in "Moving and copying sketch geometry" from the code
- core.md "Point coordinates as expressions in 3D sketches" ("Planar position fields": `sketch.move`, `sketch.scale`, `sketch.circular_pattern`, `sketch.edit_pattern`) → left: subject is expression inputs (core); its refusals restated in the rows and linked from "Sketch patterns"
- core.md "Values" (`sketch.edit_pattern` spacing as a parameter) → left: subject is values
- sketch-3d.md "3D sketches: `spatial_sketch` and `sketch3d`" and "Copy and paste of 3D sketch geometry" (`sketch_fragment`, `sketch.paste`) → left: subject is 3D paste; linked
- sketch-geometry.md "Sketch blocks" (`sketch_fragment` of an instance) → left: slice F
- sketch-geometry.md "Sketch text numbers as parameters" (`sketch.move`) → left: slice P
- sketch-geometry.md `### sketch` `patterns` field (stored form, bindings, skipped, freed patterns) → left: slice A; linked from "Sketch patterns" and the `sketch.edit_pattern` row
- sketch-geometry.md "The sketch's axes and origin as entities" (`sketch.mirror` axis) → left: slice G; linked

### O: the offsets

##### Slice O: offsets (`sketch.offset`, `sketch.edit_offset`)

New: two main-table rows, `### Sketch offsets` (intro + `####` Offset chains, Rounded corners
of offsets, Sketch offsets to both sides, Edit Offset between One Side and a pair, Offset's
Maintain Source Construction Mode, Offset's Constrain to Source and Geometry Type, An outward
offset of the automatic face outline bounds a band, One sketch dimension label per offset
distance, Circles tangent to derived offsets, Deleting a derived offset's whole result), and
`### Partly implied and redundant constraints` (the constraint parts of the old "Rounded
corners" section; constraint behaviour, placed by the assembler).

###### Old row `sketch.offset`
- fields `curves` (chain or one closed curve), `distance` (value) → kept → row
- `corners` sharp default / round → kept → row, Rounded corners of offsets
- `constrained` default true, false = plain geometry → kept → row, Constrain to Source
- `construction` default false → kept → row, Geometry Type
- to the right of the chain; closed curve positive out → kept → row, intro
- one parameter for the distance → kept → row, intro
- an `offsets` record, derived with ellipses and splines → kept → row, intro
- result `constraints` [the offset's id] and `warnings` → kept → row
- a curve the same as another counts once (link to projections) → kept → row, Offset chains
- vanishing curves left out, neighbours trimmed, `dropped` and `notes` → kept → row
- lines on one line one result (`merged`), several outlines (`outlines`) → kept → row
- trim/extend/fillet/chamfer/convert_projected on a curve or remove of the offset frees its
  curves → kept → row, Deleting a derived offset's whole result
- ticket numbers (1234, 1244, 1755) → dropped: history

###### Old row `sketch.edit_offset`
- `offset`, `distance`, `flip`, `corners` (left out, as they are) → kept → row
- distance changes, flip other side, corners make it again → kept → row, Edit Offset … pair
- curves keep ids; made again when curves vanish, kept ids kept, returning curve new id →
  kept → row, Edit Offset … pair (last bullet)
- (added from sections) `direction`, `distance2`, result `made` order → row

###### Rounded corners of offsets and partly implied constraints
- reported design: rounded outline round a projected triangle, three ways → kept generically
  (Tests of both subsections); GitHub number dropped: history
- partly implied constraint kept; commands that refuse full implication; require_needed,
  edit::Freedom; both message forms (person, agents) → kept → Partly implied … (bullet 1)
- contradicting constraint refused by what blocks it, link → kept → bullet 1
- raises count but takes freedom away → added; arc centre on bisector example → kept
- "Before, it was refused as if …" → dropped: history
- older geometric constraints removed in its favour first, link → kept
- redundant part listed in `redundant`, undo/list/status → kept
- partly redundant = information: Symmetry example, query tries ≤ 8, none of offset/pattern,
  freedom_taken, `partly_redundant` map, no warning, `notices` with target, messages,
  conflict::partly, one whole message per kind → kept → bullet 2
- fully implied stays warning "Redundant: … follows from …" → kept
- tests partly_redundant_1992 (+ reported design) → kept → Tests
- redundant in words: ≤ 3, no fixed entity, warning per constraint, person message,
  warning_messages, conflict::redundant, agents' detail example, conflict::follows → kept
- "More are counted as before (…)" → kept as present rule ("More are counted")
- singular points: regular_nearby, double point, rank loss, nudge by 1e-3 of size, same
  pseudo-random amounts, stricter tolerance, rank only drops at special points, solve::nudge,
  3 dof and nothing redundant, drag changes radius → kept → bullet 4
- "seemed free (6 dof), distances followed, drag got nowhere" → kept as the reason (rank loss)
- offset seed: reporter's lines started at offset of sources' ends (history) → dropped:
  history; present rule (end a user curve goes through starts where it is, offset::seed) →
  kept
- line distance not parallel: middle of second line, `not_parallel` (query, edit status, only
  when one), 1e-5 mm, warning texts singular/plural, evaluation warning + query notice,
  warning_entities, drawn as in conflict, equation unchanged → kept → bullet 5 ("is the
  distance of the middle in every case")
- arcs keep side: continuation, sine of sweep sign, halves up to 8 (System::arc_sides),
  projections solve_followed up to 6 halvings, retake in 4 steps, fillet scaled 1.5 and back
  → kept → bullet 6
- Round corners: which corners (two lines, line+arc, two arcs), turns away, 1e-7 test, arc
  about source corner, ccw, `corners` record form, radius = distance, touches both → kept →
  Rounded corners of offsets
- no dimension, tangent_corners, independent leaves out next curve's own dimension → kept
- fully placed outline: first keeps its dimension, loop not in `redundant`
  (Extra::restating) → kept
- line+arc / two arcs need not cross; exact_vanishing's sharp → kept
- inner corners trimmed, tangent joins shared point → kept
- changed corners remakes (set_offset_corners), user constraints kept → kept
- freed corner arc gets centre, tangencies become `tangent` → kept
- tests 1774 file contents, solver tests, corners at arcs (1786) → kept → Tests

###### An outward offset of the automatic face outline bounds a band (mitcad#3184)
- whole closed loop of automatic outline, outward → loop curves bound profiles as
  set_profile_boundary, same command, one undo step → kept
- band a profile with loop as hole; Extrude a wall; inner face a profile → kept
- loop stays linked outline; band follows face; saved with design → kept
- GitHub #953 "before, a 3 mm offset gave one profile …, mitcad#2197" → dropped: history;
  the rule behind it (automatic outline does not split an area the sketch's curves close)
  kept as a parenthesis
- outside told by direction, ccw signed area → kept
- only that loop chosen; bosses' circles stay automatic; drawn shape stays one profile → kept
- not chosen: inward, part, drawn/projected curve in chain, made again by edit → kept
- (added, from slices' own sections 3835/3860 and code) all-construction results not chosen;
  other side added by edit chosen → decisions 5
- designs saved before keep offsets without the choice; Profile Boundary by hand → kept
  (present form)
- code and tests → kept

###### Sketch offsets to both sides: Two Sides and Symmetric (mitcad#3215)
- `direction` values, default one_side → kept
- Two Sides: distance sign side, distance2 above zero, required, refused otherwise → kept
  (with code messages, decisions 4)
- Symmetric: first one's parameter → kept
- own records, same code (offset_both_sides calls offset_cornered and offset_with) → kept
  (names updated to the `_as` functions the command calls)
- `pair`, `symmetric: true`, same parameter → kept
- `made` order; failing side fails all; messages naming side → kept
- edit of a pair: distance/distance2, refused for Symmetric, left as is → kept (message
  added from code)
- Symmetric distance through either side → kept
- direction changes pair: Symmetric shares parameter, Two Sides own parameter → kept
- flip both, corners both → kept
- edit `made` order → kept
- no pair refuses distance2 without direction → kept (decisions 1)
- remake keeps pair/symmetric → kept
- side removed/freed → other unpaired (unpair_gone) → kept
- "Designs written before have no pair and open as they were" → kept as present rule
  ("Records without `pair` are offsets to one side")
- panel Direction, Edit Offset shows Direction and Offset Position 2 → kept
- tests ("One Side unchanged" → "One Side as the default") → kept

###### Edit Offset between One Side and a pair (mitcad#3374)
- one side + two_sides with distance2 (required msg) / symmetric (no distance2, msg) → kept
- distance and flip first, other side as sketch.offset makes it (add_other_side) → kept
- same chain, corners, distance2 or own parameter; `pair` → kept
- failing second side message; first side message → kept
- pair + one_side: picked kept and edited; other side goes with curves and points only they
  use; an offset of them goes, curves stay; no pair/symmetric; parameter stays; distance2
  refused (msg) → kept
- one side + one_side as without direction → kept
- `made` order → kept
- panel Direction on every offset → kept
- tests (incl. macOS ctest name) → kept

###### One sketch dimension label per offset distance (mitcad#3468)
- exact offset's line_distance and helper length, on the parameter → kept
- definition keeps all; query marks `offset_label` with example → kept
- `offset` (Symmetric lower id; Two Sides two), `rank` semantics and order → kept
- distance dimension definition (constraints_of), user dimensions never marked, separate
  offsets separate → kept
- nothing stored; "a design from before this … is marked when read" → kept as present rule
- set_dimension of a distance dimension = edit_offset distance; follows; negative refused →
  kept
- app draws one label (link) → kept
- code, tests → kept

###### Offset across a Coincident at a projected end (mitcad#3832)
- Coincident merges ends except projection end, pattern/block point, derived offset point,
  two fixed points; there the constraint stays → kept → Offset chains
- "so a line drawn to a projected arc's end was no chain (GitHub #1336)" → dropped: history;
  the present result kept (line + arc offset as one chain)
- offset_point_aliases joins of active coincidents, with_coincident_joins, merged with
  projections' joins, lowest id; ids kept; link follows → kept
- offset, chainOf, solve after source change, edit_offset use the map; one undo → kept
- same place only, inactive coincident, ends of one curve, point ending no curve join
  nothing; refused as no chain; three curves a branch; double-click uses shared points → kept
- tests → kept

###### Offset's refusal at an inactive Coincident (mitcad#3873)
- inactive coincident joins nothing, still refused; "no longer suggests adding" → present
  rule (the message says turn it on) kept; history dropped
- condition (end not reached + end taken, held by inactive point-to-point coincident, through
  aliases), message text, inactive_coincident_end, agents' detail → kept
- wherever the ends lie → kept
- other reasons: branch, ends within 0.01 mm on own points (Coincident joins), nearest end's
  distance → kept
- test name and contents → kept

###### The places of Offset's chain refusal (mitcad#3907)
- `places` (FeatureError, `[placed: …]`), hover paints; messages in words without ids or
  coordinates → kept ("now", "unchanged" dropped: history)
- branch → branch point; other cases → the two ends (one place if same point) → kept
- point through sketch frame as last evaluation placed; on face for cylindrical/conical;
  set_space, edit_sketch, point_place; without it XY plane → kept
- tests → kept

###### Circles tangent to derived offsets (mitcad#3847)
- GitHub #1339 → dropped: history
- tangent of circle/arc with derived offset curve (incl. mixed chain pieces) → exact offset,
  stays linked → kept
- centre formula, TangentToOffset, same solve, touches where normal is the source's → kept
- side and contact per solve, measured against stored offset, wavy curve nearest, t within
  shown part, as a held point does (mitcad#2278 dropped) → kept
- every solve starts the circle where it touches unless fixed → kept
- stays tangent through source/distance change, undo/redo, saved; ordinary `tangent` JSON →
  kept
- refusals (round corner msg, non-circle msg, two computed curves, `at`), unreachable
  contact a conflict, 3D conversion refused → kept
- "Unchanged: tangent between ordinary curves …, Coincident with derived offsets, the Offset
  command, refusal of every other constraint" → kept as present rules (last bullet); "the
  Offset command unchanged" → dropped: history
- tests ("the reported case" → "through the api") → kept

###### Offset's Maintain Source Construction Mode (mitcad#3835)
- `keep_construction` true/false semantics; GitHub #1335 and "as before" → history dropped
- JSON example → kept
- stored `keep_construction: true`, absent otherwise → kept
- per source curve rule; merged; corner arcs; exact and derived; both sides; edit's other
  side → kept
- made again keeps flags (also set_construction); returning/new take sources' flag; later
  source change does not change results → kept
- dimensions and helpers "as before" → kept as "made whatever the flags"; construction bounds
  no profile; all-construction outward loop: no band → kept
- tests ("reported construction circle" → generic) → kept

###### Offset's Constrain to Source and Geometry Type (mitcad#3860)
- two optional fields; without them linked, normal ("as before" dropped) → kept
- constrained false: same curves, unlinked same step (unlink_new_offsets), nothing of the
  offset kept (list), shared points kept, own centres, result lists, parameter gone, no
  following, keep_construction flags kept → kept
- construction true: every curve flagged, bounds no profile, whatever keep_construction;
  boundaries untouched for outline loop; either constrained → kept
- flag kept through remake (build_again cases), new corner arc rule, edit's other side,
  set_construction flags kept, no record field → kept
- tests ("default unchanged" → "the defaults") → kept

###### Deleting a derived offset's whole result (mitcad#4525)
- GitHub #1577, "could not be deleted …, only ways out …" → dropped: history
- derived = chain with spline/ellipse, `derived`, computed after every solve → kept
- all curves picked: go with record, one step; picked points go unless used elsewhere;
  drop_entities; held point stays free; source, other geometry, other side stay; side
  unpaired → kept
- part picked: refused, message, app's message → kept
- "Unchanged:" remove by id frees; Convert frees; exact offset curves one by one, record with
  last → kept as present rules (intro paragraph)
- app Delete/Cut one sketch.remove; Cut copies first → kept
- code, tests ("the updated" dropped) → kept; sketch_offset_free_1755_tests added from the
  old row's freeing rule

###### Other topics' fragments reviewed
- sketch-projections.md "Projected outlines and their offsets", bullet on `sketch.offset`
  (same curve once, chain refusals, warning of a near free end, corner refusal names curves)
  → merged into Offset chains; replacement in O-foreign.md
- same section, Chain Selection bullet → merged (Offset chains); may stay (application)
- same section, `sketch.project` joins → left: other topic (projection rule)
- sketch-geometry.md `### sketch` definition, `offsets` field (exact/derived, helpers, seed,
  free-end shifts, tangent corners, independent set, `round`, derived/sharp, points held on
  derived offsets …) → left: slice A (stored form and solve); the new entry links to it and
  does not repeat it
- other owners.tsv rows of these names are all within the old offset sections above

### F: Blend Curve, Convert to Curve, the projection commands and sketch blocks

#### F-check: completeness of slice F (blend, convert, projections' rows, blocks)

New places: rows in the main table (`sketch.blend_curve` … `rename_sketch_block`),
query rows (`sketch_blocks`, `sketch_curve_ends`), feature entry `### blend_curve` with
`#### Blend Curve from the ends of model edges`, `#### Blend Curve from open edges of
surface bodies`, `#### Blend Curve from the ends of curve features`; subsections
`### Blend Curve in a sketch`, `### Convert to Curve`, `### Linked Convert to Curve and
Edit Convert to Curve`, `### Convert to Unlinked Sketch Geometry`, `### A projection's own
point stays`, `### Sketch blocks`.

##### Old table rows (old lines 953, 958-961)

- `sketch.project` row: every source kind, `body`, `linked`, `occurrence`, `context`,
  `section` → kept → row. "(mitcad#1265)", "(mitcad#736)", "(mitcad#904)", "(mitcad#389)",
  "(mitcad#1303)", "(mitcad#249)" → dropped: ticket numbers. "since 0.4.1" → dropped:
  history; "files of earlier versions" → kept as "files written before it was kept".
  Fixed entities, same curve once, B-spline edge on as a line, as a conic, `by_geometry`
  matching, the fallback rule (same kinds/order/joins, reordered or restarted, moved or
  resized; pairs; nothing left over; nothing tears), keeps geometry and warns, Project Again,
  joined to projected geometry → kept → row. Added from the schema (decision 4):
  `construction`, `keep_source`, `assembly_link`, `position`, `{"feature"}` and open-edge
  sources.
- `sketch.clean_up_projections` row → kept verbatim → row.
- `sketch.clean_up_stale_projections` row → kept verbatim → row.
- `sketch.project_again` row: all fields, `again` shape, warnings, undo step, refusals →
  kept → row; "(mitcad#1784)", "(mitcad#1303)" → dropped: ticket numbers.
- `sketch.convert_projected` row: `entities`, `profiles`, converted/kept/offsets/warnings,
  offset note, undo step, link → kept → row; "(mitcad#2051)", "(mitcad#1755)" → dropped:
  ticket numbers. Added: `curve_fits` and fitted splines (decision 6).

##### Convert to Unlinked Sketch Geometry (old 1152)

- turns projected curves/points among `entities` (reference flag, or listed by a linked
  projection without it) into ordinary geometry, not reference, not fixed, out of
  `entities` → kept → subsection. "(mitcad#257)", "(mitcad#2840)" → dropped: numbers.
- curve takes its points except a point a staying projected curve uses (stays, joined,
  `kept`) → kept.
- projected point converts the same way → kept.
- projection with nothing left goes; others follow; one without `by_geometry` keeps its
  geometry, `warnings` → kept ("of a file of an earlier version" → "written before it was
  kept").
- constraints/dimensions stay, region keys stay (face edge key → curve), stale curve no
  longer stale → kept.
- offset curve frees the whole offset, `converted`, `offsets`, note → kept.
- non-projected left with `warnings`; refusals (none projected/offset; nothing would
  convert) → kept, extended with fitted splines (decision 6).
- the app names the action Convert to Unlinked Sketch Geometry; command id as is → kept
  (present form). "(mitcad#2689, GitHub mitcad/Mitcad#797)", "(mitcad#2749)" → dropped:
  numbers. "so that its name says the link to the source goes" → kept. "the command id stays
  as it is" → kept as "the command id is `sketch.convert_projected`".
- undo step name; trim/extend/fillet/chamfer refusal message; Create Block refusal message
  → kept. Added: the Convert to Curve projected-piece message (from code).

##### Linked Convert to Curve and Edit Convert to Curve (old 2084)

- "GitHub mitcad/Mitcad#1372, on …" → dropped: numbers/history.
- `linked` bool default false, splines follow pieces → kept (row + subsection + field table
  in Convert to Curve).
- needs `keep_originals` ("Linked needs Keep Originals: …") → kept.
- pieces refused "as before" (projected, offset, patterned, block) → kept as "refused as for
  any conversion"; spline already following refused + message → kept.
- result `fit`, `k<n>` shares constraint numbers, null without linked → kept (row; Convert to
  Curve result).
- "Conversions without `linked` are as before" → dropped: history (no change to state).
- The record: `curve_fits`, `SketchCurveFit`, JSON example, `sources`/`reversed`,
  `settings` (auto, resolved end conditions), `results`, `state`/`reason`, membership by id
  → kept verbatim.
- The refit: every solve, `regenerate` after offsets, `fit_stretch`, all or none, splines and
  inner control points out of the solve, ends are pieces' points, `settle_curve_fits`, inner
  point added/removed, fully constrained when pieces are → kept.
- Out of date: three causes, edit stays, splines keep last inner points/knots, ends on pieces,
  `out_of_date` + reason, warning text, feature warning + `warning_entities`, cleared by next
  good refit, parameter outside the sketch → query reports it → kept ("where they are now" →
  "where they are").
- On a fitted spline: drag/move moves pieces' points once; inner point drag, Insert/Remove
  Point, Spline Tangent refused; constraint/dimension on spline/inner point refused (also at
  edit's end) + message; end points take constraints ("as before" → "as any points do");
  measuring works → kept.
- Trim/Extend/Extend to Meet/Fillet/Chamfer/Split unlink first, one undo step, note text →
  kept.
- deleting deletes record and other splines; originals stay → kept.
- On a piece: Delete/Trim/Split/Fillet/Chamfer unlink, one undo step, failed/cancelled keeps
  links; drags/dimensions/constraints refit → kept.
- Unlink via `sketch.convert_projected`: record goes, splines ordinary with ids, current
  (stale) control points, shared ends, `converted`, `curve_fits` → kept (here, in Convert to
  Unlinked and in the row).
- `sketch.edit_convert_to_curve`: undo step, settings given/stored, refit keeping ids,
  out-of-date → current; field table; example; refusals (5 kinds + message); result keys →
  kept verbatim ("as stored now" → "as stored").
- `sketch` query: `curve_fits` with state/reason/reason_message; `"fitted": true` → kept.
- Code list → kept. Tests list → kept ("the reporter's fixture" → "the reported fixture").

##### Convert to Curve (old 3042)

- replaces one path with one smooth editable cubic spline within a tolerance; undo step;
  Sketch tab Modify › Convert to Curve… → kept.
- "mitcad#4133 takes mixed paths … which replaces what this section says" → dropped:
  history; the 4133 rules are the text.
- field table: `sketch`, `curves` (pieces any order, mix, open chain or simple closed loop,
  closed lines three or more), `tolerance` (both-way measure, default 5 % of median nonzero
  length, `default_tolerance`, zero or less message) → kept (merged table).
- example `{"cmd": "sketch.convert_to_curve", … "tolerance": 0.2}` → kept.
- The path: ordered by joins (shared points, point-to-point Coincidents), pick order free;
  fork, separate groups, single piece refused; circles, closed splines, centerlines refused;
  "two curves neither of which is a line" → dropped: superseded (decision 1); mix of
  construction and normal refused; "A closed loop is lines only" → dropped: superseded
  (decision 1); closes at its one attached joint (two refused), else first joint → kept.
  Added the code's messages for single piece, fork and kind refusals.
- The fit: 24 samples a piece, joints exact, `point_fit::fit`, budget per piece type + 3, at
  most point_fit's maximum (= 60, decision 2), 48 check samples, failure message → kept.
- What stays: end point ids, attachments; closed spline on kept join, tangent-continuous,
  region a profile; construction when every piece was → kept.
- What goes and refusals: inner points go; another curve at an inner point; removed point
  fixed/unmergeable; constraint tie + message; dimension hold + message → kept. Piece
  projected, offset source/result, pattern original/copy, block instance, fixed, text path,
  equation curve, conic with rhos → kept in "Pieces kept or computed by something else"
  (conic with rhos = Rho follows a parameter, decision 1). Later feature using a profile /
  curves / removed points + message → kept ("Later features").
- dropped constraints/driven dims among pieces listed in `dropped` → kept.
- Result keys `made`, `replaced`, `removed_points`, `dropped`, `closed`, `tolerance`,
  `deviation`, `control_points` → kept.
- Code → kept. Tests: unit, api and `cli.sketch_convert_curve_reported` details → kept;
  "MitCad Cloud report #1265" and "`cloud-1265/`" → dropped: report number (described as
  "the reported design's folder under `MITCAD_MITCAD_REPORTED`"); "the reporter's own
  design" → "the reported design itself".

##### Convert to Curve's options (old 4061)

- "(section …)", "(GitHub mitcad/Mitcad#1368 and #1369)" → dropped: numbers.
- "Every new field left out keeps the conversion of mitcad#3633 (the same spline, the same
  ids)" → dropped: history (the defaults in the field table say it).
- field table rows `keep_originals`, `max_control_points` (+ message), `keep_corners`
  (+1e-9 rad), `corner_angle`, `endpoint_conditions` (+ refusals) → kept verbatim (merged
  table).
- example with keep_originals/max_control_points/endpoint_conditions → kept.
- Mixed paths: kinds, open path or closed loop, slot fitted closed, closed lines need three;
  refused list (single, fork, groups, circles, closed splines, centerlines, equation curves,
  Rho-parameter conics, projected, fixed, offset, patterned, block, construction mix) →
  kept ("The path", "Pieces kept or computed").
- Keep Originals: pieces construction with points/constraints/dims; no constraint on spline;
  spline keeps construction status, reuses ends/join; what no longer blocks (5 items) →
  kept ("What blocks only because the pieces go does not block with it"); later feature
  still refused → kept ("Later features"); one-time fit, end points move → kept (scoped
  "Without `linked`", tying to the linked subsection).
- End conditions: default Tangent/Position rule; Tangent relation moves (`moved`); Position
  refusal message; Smooth refused; with Keep Originals relations stay; `fit_with`,
  `EndTangents`, second control point; turn-back refusal message → kept. Added the closed
  loop refusal message from code (`to_curve.rs:771`).
- Keep Sharp Corners: `corner_stretches`, stretches as splines, one-piece stretch kept, Auto
  tolerance once, budget per stretch, all or nothing, closed loop refusal (message completed
  from code `to_curve.rs:765`), every join a corner → nothing to convert, constraints go with
  converted piece → kept.
- Maximum Control Points: budget of each fit (`fit_budget`), closed fit fewer spans,
  message → kept.
- Result: `made`, `replaced`, `moved`, `kept_originals`, `end_conditions`, `stretches`,
  `deviation`/`control_points` largest → kept.
- Code → kept. Tests → kept ("the reporter's base fixture" → "a base fixture"; "refusals that
  stay" → "the refusals").

##### Blend Curve between sketch curve ends (old 2274) → `### blend_curve`

- 3D curve joining two ends, G1/G2 per end; two sketches, planar or 3D, skew; one curve's
  two ends → kept. "(GitHub mitcad/Mitcad#1078: two lines …)" → dropped: number; the use
  case is covered by the description.
- JSON example → kept.
- `first`/`second`: `curve` (planar or 3D sketch curve, open kinds, construction; or an
  edge), `end` default `end`, `continuity` default `tangent` → kept; refusal of other
  references → kept with the code's message (decision 3); same end twice + message → kept.
- leaves/arrives directions; one Bézier span, clamped, no weights; Sketch tab construction in
  space; degree 3 / 5; thirds / fifths; `1.25 s² K`; line none; tangent end of degree-5 on
  the tangent → kept ("The curve").
- planar end via `blend::curve_end` and frame; 3D end from derivatives (exact kinds) → kept
  ("The ends").
- remade on recompute, follows moves and edits; deleted curve message (edit not refused);
  sketch without result; closed curve; no direction; ends within 1e-6 mm → kept
  ("Recompute"); messages name no ids, agents' detail does → kept.
- feature's curve `F5:curve1`, `feature_curves`, Construction folder, light bulb, path
  `{"feature"}` (Sweep, Pipe, loft rail, Pattern on Path, plane/point along path), Project
  and Intersect, design file keeps definition → kept ("What it makes").
- `sketch_curve_ends` query table row → moved to the query row (F-qrows.md); "mitcad#3118",
  "mitcad#4096", "mitcad#4332" → dropped: numbers. Example `{"query": "sketch_curve_ends"…}`
  → kept in the entry.
- Solid tab's Blend Curve picks the nearer end and marks it → kept ("The panel").
- Code, Tests → kept.

##### Blend Curve from the ends of model edges (old 2416) → `####` of the same name

- intro: model edge end besides sketch curve; straight/curved edge of solid or surface body,
  topological name, placed component → kept. "(GitHub mitcad/Mitcad#1087: …)" → number
  dropped; the use case (two solids, loft rail) kept as a parenthesis.
- JSON example with `links` → kept.
- `{"body", "edge"}` one edge, end by curve direction, query tells; mix with sketch curve
  (kept in the entry's intro: "in any mix"); edge's feature before the blend → kept.
- point/direction/curvature from `Kernel::curves_of` (exact kinds, else B-spline); found by
  name each recompute, renames followed ("(mitcad#272)" dropped); follows dimension changes →
  kept.
- `links` ("(mitcad#2554)" dropped): shape, occurrence, read in component and moved by
  placements; stray link refused; move/copy/reparent/save carry them → kept.
- failures: edge gone, several edges, body without result, closed edge/circle/spline (all
  messages) → kept; "is now several edges" message text kept verbatim (it is the code's
  message).
- query of an edge in body's component coordinates → kept.
- Code, Tests → kept.

##### Blend Curve from open edges of surface bodies (old 4001) → `####` of the same name

- open edge of one face, no name, picked as Composite Curve's free edge by opening and point
  → kept. "(GitHub mitcad/Mitcad#1389)" → dropped.
- JSON example → kept.
- `free_edges` entry form, point in body's component coordinates, nearest edge must be one,
  entry without point = only edge, end by curve direction; any mix → kept. Added: a bare
  point is read too (from sketch-projections' 4138 section, the same `OpeningEdgesRef`).
- found again each recompute (`Kernel::opening_curves`), follows surface; point/dir/curvature
  as named edge; Reorient Design turns the point → kept.
- `links` for free edges, point stays in that component → kept.
- failures (gone, several, closed) with messages → kept.
- query takes it → kept.
- panel takes open edges into Curve 1/2 (`InputDef::withFreeEdges`) → kept ("The panel" in
  the entry).
- Blend Surface paragraph: no new form, single free edges by point; panel's Whole Opening
  starts off for Blend Surface → kept as one bullet ("now starts off" → "starts off").
- Code, Tests → kept.

##### Blend Curve from the ends of curve features (old 4345) → `####` of the same name

- curve feature end; kinds list; `FeatureDef::makes_curve`; named as a path → kept.
  "(MitCad Cloud report #1644: a spring's pigtail …)" → report number dropped; the use case
  kept as a parenthesis.
- JSON example → kept.
- `{"feature"}` whole curve before the blend; start/end = free ends of first/last piece;
  multi-piece kinds; reversed piece; point/dir/curvature from the piece; any mix → kept.
- refers to the feature; follows value changes and moves; Move of curves picked as its own
  feature; design file keeps end; Reorient Design and Replace Component → kept.
- refusal message (every other reference too) → kept (in the entry, decision 3); closed
  curve failure; feature without curve failure + message → kept.
- query `{"feature"}` for panel's End 1/End 2 markers → kept (row and entry).
- panel takes curve features from view/Browser/timeline → kept ("The panel").
- Code, Tests ("the reporter's design" → "the reported design") → kept.

##### Blend Curve in a sketch (old 5307)

- `sketch.blend_curve`, `sketch/blend.rs`, smooth spline attached; undo step; work step kind
  `blend_curve` → kept.
- the `| command | fields | result |` table row → moved to the main-table row (all fields,
  result `made`, `constraints` with the coincident order) → kept.
- example → kept.
- The spline (Bézier span, degrees, end control points are the end points, inner ones
  fifth/third, curvature offset, no cusp) → kept.
- Attached (tangent/smooth with `at`, solve keeps it, deleted curve takes its constraint) →
  kept.
- Which ends: kinds, sketch or projected; solver holds spline–elliptical arc tangent/smooth
  with the curvature formula ("(mitcad#2107)" dropped); projected end or pattern point held,
  new point with coincident → kept.
- Refused in words: circle/ellipse/closed spline, offset-computed curve, same end twice, ends
  meeting; no ids in message, detail for agents → kept.

##### A projection's own point stays (old 4205)

- `sketch.remove` takes unused end/centre points except a projection's own point (vertex,
  sketch point, section point of an edge) → kept.
- curves joined to that point later take only their own points; the point stays as
  reference geometry ("as before" dropped) → kept.
- listed in `items` itself it goes ("as before" dropped) → kept.
- app's Intersect takes a pick back with such a remove; edge's point stays when the body's
  pick is taken back → kept.
- Code, Tests → kept.
- Note: the subject is `sketch.remove` (slice E1's row); the subsection stays in slice F's
  output with its heading, for the E1 row to link to.

##### Sketch blocks (old 5349)

- definition of a block, instances rigid, edit remakes all → kept. "(mitcad#2110)" → dropped.
- Code pointers → kept (moved to the end as `Code:`).
- JSON examples (`sketch_blocks`, `blocks`) → kept.
- The block, An instance, Placing it, Edits of a block, Edit Block, Explode Block, Copy and
  paste, Steps bullets → kept verbatim apart from: "Trim, Extend, Fillet and Chamfer"
  extended by Convert to Curve (code: `to_curve.rs` refuses block pieces); Finish Block's
  text refusal message added from `core/sketch/src/block.rs:1014-1018`.
- the `| Command | Fields | Notes |` table rows (7) → moved to the main table (rows of
  `sketch.insert_block`, `sketch.explode_block`, `add_sketch_block`, `edit_sketch_block`,
  `finish_sketch_block`, `remove_sketch_block`, `rename_sketch_block`), verbatim, with links.
- the `sketch_blocks` query row → moved to the query table, verbatim.
- Tests → kept.
- Added: unused blocks are removed by `remove_unused_resources` (from app-and-agents.md's
  `remove_unused_resources` section and `core/model/src/document/unused_resources.rs:9,86`).

##### Other topics' fragments reviewed

- sketch-projections.md "Project and Blend Curve take open edges of surface bodies
  (mitcad#4138)": the `sketch.blend_curve` part (model-edge ends, `occurrence1/2`,
  `linked`, 3D `at`, one undo step, refusals, answer) → merged into the row and `### Blend
  Curve in a sketch`; replaced there by a link (F-foreign.md). The `sketch.project` open-edge
  part → left: projection behaviour, sketch-projections keeps it (the row links it).
  `sketch_curve_ends` mention there → left: a cross reference.
- sketch-projections.md "Clean Up Projections", "Clean Up Stale Projections", "Project
  Again", "The face's outline in a sketch on a face", and the other projection sections that
  mention `sketch.project` / `sketch.project_again` / `sketch.convert_projected` /
  `sketch.clean_up_stale_projections` → left: projection behaviour stays in
  sketch-projections (CONVENTIONS); the rows link to them.
- app-and-agents.md "`remove_unused_resources`" (`remove_sketch_block` named) → left: its
  own command's section; a one-line link added in Sketch blocks.
- app-and-agents.md "Visibility and display", assemblies.md "`keep_source` for a pick of the
  assembly edited in place", "Positions of an assembly", "The `flex` feature",
  construction-measure.md "Construction planes, axes and points as sketch references",
  "Point at Body Center of Mass", sketch-3d.md "A 3D Equation Curve through a Move …",
  "Intersection Curve", "Linked references of 3D sketches", solid-features.md "Designs
  without bodies linked …", "A source edge merged or split" (`sketch.project`,
  `sketch.project_again` named) → left: each describes its own subject (assembly links,
  Positions, datums, 3D sketches, linked designs) and mentions the command; the row links
  the field sections (`position`, `assembly_link`, datums).

## Contradictions settled by the code

### A: the `sketch` feature definition

#### Slice A (the `sketch` feature definition): decisions against the code

1. **`tangent` and `smooth` with ellipses and elliptical arcs.**
   - Fragments (all in the old `### sketch`, `constraints` bullet): "an
     elliptical arc takes a `tangent` or `smooth` only with a spline that
     ends at one of its ends (mitcad#2107)"; "a `tangent` also between an
     ellipse or elliptical arc and a circle or arc, in either order
     (mitcad#3235)"; "a `tangent` between a line and a full ellipse
     (mitcad#4623)"; "an ellipse takes no other `tangent`". The first
     contradicts the second (an elliptical arc with a circle or arc) and
     misses Sketch Fillet's line join at an elliptical arc's end.
   - Code: `core/solver/src/system.rs:2026` `setup_tangent`: an ellipse or
     elliptical arc with a circle or arc in either order goes to
     `setup_ellipse_round` (2048-2053); a full ellipse with a line to
     `setup_ellipse_line` (2056-2062); an elliptical arc with a line or a
     circular arc to `setup_ellipse_end_join` (2073-2075, at a shared end;
     the arc case is reached first by `setup_ellipse_round`), with anything
     else to `setup_ellipse_join` (2172), which takes a spline sharing an
     end, clamped knots, and refuses the rest with "an elliptical arc is
     tangent only to a circle, an arc, or a line or spline that ends at one
     of its ends"; any other pair with an ellipse is refused "an ellipse is
     tangent only to a line, a circle or an arc" (2085-2088); two lines
     "two lines are not tangent to each other: collinear puts them on one
     line" (2090-2093). `smooth`: `setup_smooth` (system.rs:2252): a spline with clamped knots and a line, arc,
     elliptical arc or spline sharing an end; refused otherwise "curvature
     continuity joins a spline (clamped knots) with a line, arc, elliptical
     arc or spline".
   - New text: the `tangent`/`smooth` item of "Constraints of a sketch"
     lists the four accepted cases, the refusal messages, and `smooth`'s
     pairs from the code.

2. **`perpendicular` refusal wording.** Fragments: "ellipses, conics and
   points are refused" and "A spline … with anything else it is refused"
   (both old `### sketch`). Not a contradiction, but the code's words were
   missing: `core/sketch/src/def.rs:1990` `perpendicular_kinds` ("… is not a
   line, a circle, an arc or a spline"; "Perpendicular takes a spline only
   with a line"). The new text quotes them.

3. **Free ends of offsets (`shifts`) belong to offsets made by
   constraints.** The old bullet sat after the "made by constraints" bullet
   without saying so; `core/sketch/src/offset.rs` (`SketchOffset::shifts`
   doc, offset.rs:304: "The free ends of the results (of an offset made by constraints)")
   confirms it. The new text puts it under "Offsets made by constraints".

4. **Derived offsets round their outer corners whatever `round` says.**
   Old text: `round` is "Corners: Round of an offset made by constraints"
   and derived offsets have "round arcs at outer corners". Code:
   `offset.rs:285` `SketchOffset::round` doc ("A derived offset rounds its
   outer corners whatever this says (unless `sharp`)"). Stated so in the
   new text; also the round corner arc's radius is the distance and has no
   dimension (same doc).

### G: the sketch entry's general parts and the `sketch` query

#### Slice G: decisions

1. **`set_units` rows in the sketch display sections.** Old "Sketch length decimal places
   (mitcad#3401)" and "New-design sketch display: lengths and angles (mitcad#3618)" each had a
   `| Command | Fields | Result |` row of `set_units` (the second amending the first: "as
   before"). `set_units` is owned by core (its row in core.md "Timeline and parameters"). The
   two sections are merged into `#### Sketch length decimal places`; the rows became one
   `| Field | Meaning |` table of the four sketch display fields plus prose for the answer,
   undo labels and refusals, and a link to core's entry, so the file holds no second main
   entry of `set_units`. Undo labels: the later row's four labels are the current ones
   (`core/model/src/document/sketch_length_decimals.rs`, `SketchDisplayChange`); the first
   row's "Sketch Length Decimal Places" is one of them. Core's ticket may move the four fields
   into core's `set_units` row; then this table becomes a link.
2. **The `sketch` query's keys.** The old list (963-1081) lacked keys the code answers:
   `plane_link`, `surface`, `warning_messages`, `degenerate` (only in passing), `not_parallel`,
   `notices`, `curve_fits`, `equations`, `blocks`, `assembly_projections`,
   `unlinked_projections`, `handles` (`core/model-api/src/sketch.rs:3531-3560`, `:3562-3605`,
   `:3608`, `:3693`, `:3722`, `:3047`). The new entry lists them, those described elsewhere
   with a link.
3. **Work step kinds.** The old text gave the kind as "the command's name without
   `sketch.`, `intersect` for a section". The code also gives `split` for `sketch.break` with
   `mode` `point` (`core/model-api/src/sketch.rs:2097-2107`) and names `sketch.extend_to_meet`'s
   two curves and `sketch.edit_equation_curve`'s curve as `changed` (`:2109-2125`). The new
   text says so. The code pointer: the old "`core/model-api/src/dispatch.rs`
   (`sketch::step_kind`, `sketch::step_changes`)" is corrected to `core/model-api/src/sketch.rs`
   (`step_kind`, `step_changes`), where the functions are.
4. **Join tolerance of sketch curves.** "Curve loops … far from the origin (mitcad#3581)" and
   "A loop through several sketches (mitcad#2220)" disagreed on the tolerance (the second: "the
   tolerance since mitcad#3563, 1e-6 of their largest coordinate before"). The code:
   `curves::join_tolerance` / `join_tolerance_of` (`core/model-base/src/curves.rs:283-311`),
   by size: 1e-6 of the ends' extent (at least 1) plus 1e-11 of the farthest distance, at least
   1e-6 of the largest coordinate up to `JOIN_SHARE_LIMIT`. The new text names
   `curves::join_tolerance` and describes it by size, without the old rule.
5. **The axis length.** "100 mm along the axis" matches `AXIS_LENGTH`
   (`core/sketch/src/axes.rs:22`); the refusal text matches `:37`.
6. **Sections whose subject is another topic's name, kept here.** "A sketch edit's rolled-back
   results held" is `set_marker`'s `hold_results` (core owns `set_marker`); "A sketch's
   curves in an IGES file" is `export_sketch` (import-export owns it); "A loop through several
   sketches" is `boundary_surface` (sweeps-surfaces); "Sketches kept shown …" is an app
   preference. They were classified into this topic by the move; they stay as subsections of
   the `sketch` entry, cleaned, so nothing is lost. Those topics' tickets may take them into
   their entries and leave a link here.
7. **The `sketch` query's field.** core.md's row said `uid`; the query is
   `Sketch { uid: FeatureUid }` (`core/model-api/src/lib.rs:1541`). The tutorial bridge's
   `sketch` (app-and-agents.md, "Tutorial pages read the design") takes `name`; it is another
   reading (`tutorial_bridge.rs:84`), not the model query, and is left in its topic. Its table
   row has a `query` header, so the tools count it as a row of `sketch`; that topic's ticket
   should make it no API table (noted for the report).

### P: the Sketch commands intro, sketch planes, texts and codes

#### Slice P: decisions where fragments disagreed or left a gap

1. `sketch.add_code` and expressions. Fragments: "Sketch text numbers as parameters (mitcad#4328)"
   said `sketch.edit_code` takes `module` and `at` as expressions and `sketch.add_code` only
   "since mitcad#4390"; the main-table row of `sketch.add_code` and "QR code module size and
   corner as parameters (mitcad#4390)" say both take them. Code: `module` and `at` are
   `value_input`/`text_position` in both schemas (`core/mcp/src/schemas/sketch.rs:930-962`).
   New text: both commands take `module` and each coordinate of `at` as a number, a
   parameter's name or an expression; `angle` is a plain number (schema `number(...)`,
   `core/mcp/src/schemas/sketch.rs:937`, `:952`).

2. `sketch.create`'s `origin`. Fragments: the main-table row of `sketch.create` had no
   `origin`; "A sketch's origin on its plane (mitcad#3204)" shows it in a `sketch.create`
   example. Code: the schema has `origin` (`core/mcp/src/schemas/sketch.rs:386`). New text:
   `origin` is in the row.

3. `sketch.redefine_plane`'s `origin` and result. Fragments: the row had no `origin`; the
   Redefine Sketch Plane section's result list had no `origin`; "A sketch's origin on its
   plane" says the result has `origin`. Code: the schema has `origin`
   (`core/mcp/src/schemas/sketch.rs:691`). New text: `origin` in the row and the result list.

4. `sketch.add_text`'s `height`. No fragment said it is required. Code: `height: ValueInput`
   without `#[serde(default)]` (`core/model-api/src/sketch.rs:253`) and `"required":
   ["sketch", "height"]` (`core/mcp/src/schemas/sketch.rs:572`). New text: `height
   (required)`; `text` may be left out with `value` (`core/model-api/src/sketch.rs:245-247`).

5. `path.above`. Fragments: the row of `sketch.add_text` listed `path` as `{"curve", "valign",
   "fit"}`; "Text on a path across the curve" keeps `above` for a path without `valign`.
   Code: `TextPath { curve, above, fit, valign }` and `on_curve` uses `valign`, else `above`
   (`core/sketch/src/lib.rs:3106-3126`); schema `text_path` has `above` (default true) and
   `fit` (default false), `curve` required (`core/mcp/src/schemas/sketch.rs:286-298`). New
   text: `path` is `{"curve", "valign", "above", "fit"}`.

6. The upright frame on XZ. Fragments in "An upright sketch frame" gave the current
   (x = +X, y = +Z, normal -Y) and an earlier form (x = -X, normal +Y). Code: the tests
   `upright_frames_put_the_design_z_up` and `a_plane_seen_from_a_side_turns_its_normal_there`
   (`core/sketch/src/def.rs:2840-2880`) pin the current form. New text: the current form; the
   other one appears only as a stored own frame that is kept.

7. Explode Text's table. The old text had two rows of `sketch.explode_text` (the main table
   and a `| Command | Fields | Result |` table in "Texts in a sketch's DXF and Explode Text").
   They agree; the schema's description matches both (`core/mcp/src/schemas/sketch.rs:1113-1121`).
   New text: one row (the main table) with the union of both.

### C: the curve commands

#### Slice C decisions (contradictions resolved by the code)

1. **`sketch.insert_spline_point` on an equation curve.**
   Fragments: "Equation curves in a sketch (mitcad#2237)", bullet "No longer an
   equation curve": a curve that stops being a fit point spline "(deleted, trimmed,
   broken, Insert Point) loses its formulas". "Insert Point on a spline" says nothing
   of equation curves.
   Code: `core/sketch/src/spline_points.rs` has no equation-curve check (grep
   `equation`: none). After the edit, `core/sketch/src/edit.rs:966` runs
   `equation::follow_formulas`, which keeps every record whose curve is still a
   `FittedSpline` with at least two points (`core/sketch/src/equation.rs:832`,
   `spline_of` at 800-810) and places the points again from the formulas with the
   curve's new point count (`place_count(q, table, points.len(), closed)`, 839).
   Insert Point leaves a fitted spline with one point more, so the formulas stay and
   all points are re-placed evenly. Deletion drops the record
   (`core/sketch/src/modify.rs:473`).
   New text: "A curve that is deleted, or that an edit leaves as no fit point spline,
   loses its formulas … Insert Point keeps them: the curve has one point more, placed
   with the others from the formulas" (Equation curves in a sketch, "When the
   formulas go"), and a bullet in "Insert Point on a spline". No test pins Insert Point
   on an equation curve (grep `insert` in `equation_tests.rs` and
   `sketch_equation_curve_2237_tests.rs`: none); a reviewer may want one.

2. **`sketch.set_spline_tangent` refusals.** The command's paragraph in "Tangent
   handles of fit point splines" did not list the equation curve; its bullet above did.
   Code: `core/sketch/src/spline_tangents.rs:220-227` refuses it ("an equation curve
   follows its formulas and has no tangent handles: change its formulas"). The row and
   the paragraph list it.

3. **`sketch.set_rho` refusal of values outside (0, 1).** The old row said only
   "one undo step"; the conic section said a value outside (0, 1) is refused. Kept the
   refusal in the row (`core/sketch/src/conic.rs`, `SketchEdit::set_conic_rho`, as the
   section's code pointer).

4. **`sketch.polygon` `sides`.** Row "3–256"; code `core/sketch/src/tools.rs:650-651`
   refuses others ("a polygon has 3 to 256 sides, got N"). Row says so.

5. **Plain numbers.** `sketch.circle` `radius`, `sketch.slot` `width` and
   `sketch.ellipse` `minor_radius` are `f64` in `core/model-api/src/sketch.rs`
   (142-226), not value inputs; `sketch.slot`'s row says "`width` (a number)",
   `sketch.ellipse`'s "`minor_radius` (a number)". `sketch.add_point`'s `fixed` is
   `#[serde(default)] bool` (97-104): "default false".

6. **The Line tool's arcs citation.** The old text cited `app/COMMANDS.md`, "The line
   tool's arcs and Midpoint Line"; that paragraph is in `app/COMMANDS-2.md:1125`. The
   new text cites `app/COMMANDS-2.md`.

### K: the constraint and dimension commands

#### K: contradictions decided by the code

1. `sketch.add_dimension` / "Sketch dimensions from a line's or an arc's midpoint (mitcad#4587)":
   the old section gives the refusal of another curve's midpoint as `k9: c9 is a circle,
   expected line or arc`. The code says `{what}: {r} is not a line or an arc`
   (core/sketch/src/def.rs:1929), and the test pins "is not a line or an arc"
   (core/sketch/src/midpoint_dimensions_4587_tests.rs:265-266). New text: `k9: c9 is not a line
   or an arc`.

2. `sketch.add_constraint` / "Perpendicular to a spline (mitcad#3902)": the old text says an
   ellipse, elliptical arc, conic and point are "refused as before, their messages now naming
   splines". The messages are "Perpendicular takes lines, circles, arcs and splines, not a
   point / not an ellipse / not an elliptical arc / not a conic" (core/sketch/src/def.rs:1973-1982);
   the spline-with-a-non-line message "Perpendicular takes a spline only with a line"
   (def.rs:2027). New text quotes them.

3. `sketch.add_dimension` main-table row vs "Scaling a sketch": the row listed `value`,
   `driven`, `text` only; the command also takes `scale_sketch` (default false)
   (core/model-api/src/sketch.rs:384-386, core/mcp/src/schemas/sketch.rs:627). New row lists
   it and links Scaling a sketch.

4. `sketch.set_driven` / "Make Driven and Make Driving on a sketch dimension (mitcad#2055)": the
   old text names the step by what it does ("when it makes a driving dimension driven"). The
   label follows the `driven` flag alone (core/model-api/src/sketch.rs:4346-4352: true → "Make
   Driven in {sketch}", false → "Make Driving in {sketch}"), and asking for the state the
   dimension has changes nothing (core/sketch/src/modify.rs:781-783). New text: named by
   `driven`; same state, no change.

5. `sketch.add_constraint` / "A constraint that replaces one it makes redundant" (sketch-constraints)
   vs "Sketch conflict messages as whole messages": the first quotes the refusal of a
   constraint implied in full as "the new constraint would over-constrain the sketch: …"; the
   conflict-message section lists only the "can't hold" families. The code has a separate
   implied-in-full family (core/sketch/src/conflict.rs:353-396, `implied_in_full`: "… would
   over-constrain the sketch: it takes no freedom away, the others already fix all it
   constrains", the new dimension's with "(it can be added as a driven dimension)"). New text:
   the full message in the replace section, and the family added to the conflict-message
   section.

6. `sketch.add_constraint` `auto` / "Constraints a drawing tool adds automatically"
   (sketch-constraints): the old text lists redundant, conflict and moved as reasons and says a
   `coincident` of two curve ends "is refused". The code also refuses when the sketch does not
   solve before ("auto constraint: the sketch does not solve: …") and refuses the coincident
   with "auto constraint: a coincident of two curve ends joins them; add it as a plain
   constraint"; the person's message is "auto constraint: <message>", the agents' detail "auto
   constraint k<n>: <reason>" (core/sketch/src/auto.rs:37-62). New text says so.

7. `sketch.set_active` row vs "Inactive constraints and dimensions" (sketch-constraints): the
   latter quotes the refusal as "cannot be activated: the Vertical on a line can't hold with the
   activated constraints". With whole messages a person reads "the activated constraints can't
   hold with other constraints of the sketch (in conflict: N)" (core/sketch/src/conflict.rs:222,
   `Change::Activated`; the "Vertical on a line" words are the agents' detail). New row quotes
   the whole message; the sketch-constraints text is left to its ticket.

8. `sketch.set_dimension`: no fragment said that a value the others already fix is refused, or
   that the dimension may be an offset's distance label. The code: `Change::NewValue`
   (core/model-api/src/sketch.rs:1960; message conflict.rs:397-400) and
   `offset_labels::offset_of_label` redirecting to the offset (core/sketch/src/modify.rs:727-729).
   New row says both (the label is described in slice O's section).

### E1: remove, trim, extend, break, fillet and chamfer

#### E1 decisions (contradictions settled by the code)

1. **`sketch.fillet` / `sketch.chamfer`: what happens to two corner ends held together.**
   Fragments: "Fillets at corners of arcs" ("Both ends stay, each then a point on its own
   curve, held together"), "Sketch Chamfer and Fillet keep midpoints and equal lengths
   (mitcad#4086)" ("one new corner point replaces them (Sketch Fillet's and a two-line Sketch
   Chamfer's corner …)"), "Sketch Chamfer at several corners at once" ("two held ends stay").
   Code: a fillet at an arc's corner keeps both ends (`keep_shared_corner`,
   core/sketch/src/modify.rs:4385 and 4398-4420); two lines given as `a`/`b` (fillet and
   two-line chamfer) go through `corner()` and `keep_corner`, which makes one new point when
   the ends differ (modify.rs:3136-3155); a multi-corner chamfer keeps them with
   `keep_held` (core/sketch/src/modify/chamfers.rs:356-358); Sketch Fillet does not take two
   lines with only held ends as a corner (`held_partner`, modify.rs:3713-3719: a line
   partner needs a curved curve unless `lines`). New text: "Where a corner's two lines, given
   as `a` and `b`, end in two points held together, one new corner point replaces them
   (Sketch Fillet of two lines and a two-line Sketch Chamfer; a multi-corner Sketch Chamfer
   and a fillet at an arc keep the held ends, each on its own curve)".
2. **`sketch.break`: an arc's pieces.** Fragments: the old row ("keep the centre … without an
   `equal`") vs the MCP schema's description (core/mcp/src/schemas/sketch.rs:1064, "an arc's
   equal"). Code: core/sketch/src/modify/breaks.rs:1-9 (module doc: arc pieces stay on one
   curve by their shared centre and ends) and no `Equal` added for arcs (the only `Equal`
   handling, breaks.rs:492, drops a line's Equal). New text keeps "without an `equal`". The
   schema description is inexact; left unchanged (out of the reference), worth a follow-up.
   `sketch.trim` in the middle does add `equal` for arc pieces (modify.rs:2670-2676), as its row
   says.
3. **`sketch.trim` tolerance "within a millionth of the sketch's size, at least 1 mm".** Code:
   `POINT_ON = 1e-6` relative to the sketch size (modify.rs:5768-5772), the size being the
   diagonal of the curves' bounds `.max(1.0)` (modify.rs:5910-5925). New text: "within a
   millionth of the sketch's size, the diagonal of its curves' bounds taken as at least 1 mm".
4. **Curves freed before Trim, Extend, Break, Extend to Meet, Fillet, Chamfer.** The old rows
   name offsets and patterns; code also unlinks linked Convert to Curve records first
   (`free_curve_fits_of` in modify.rs:2533, 2834, 3493, 3551, 4443; breaks.rs:91;
   meet.rs:115; chamfers.rs:115; doc core/sketch/src/curve_fits.rs:632-635). Added to "Trim,
   Extend and Break" with a link to the Convert to Curve section.
5. **Extend to Meet test list.** Old text named `core.model.sketch`
   (`core/model-tests/sketch/src/sketch_extend_to_meet_2178_tests.rs`, which does not exist)
   and "the UI (`core/sketch/src/extend_meet_tests.rs`)". Only
   `core/model-tests/sketch-edit/src/sketch_extend_to_meet_2178_tests.rs` exists; the wrong
   entries are dropped.
6. **Sketch Fillet at elliptical arcs test file `fillet.rs` under `core.sketch`.** There is no
   core/sketch/src/fillet.rs; the tests named (exact offset, radius past curvature) are in
   core/geom2d/src/fillet.rs:557-591. New text names that file. The solver test file is
   core/solver/tests/planar/ellipse_joins.rs.
7. **`sketch.set_fixed` takes curves too.** Old row: `entities`; schema
   (schemas/sketch.rs:714-718): "points and curves". Row says "(points and curves)".

### E2: drag, move, scale, mirror, patterns, copy and paste

#### Slice E2: contradictions decided by the code

1. **`sketch.move` with `copy`: which constraints a copy gets.**
   Fragments: the main-table row ("a copy copies the constraints among the
   entities"), "Rotating sketch geometry" ("A copy leaves out the directional
   constraints of turned copies"), "Scaling a sketch" ("no dimensions, as
   Move/Copy's Create Copy"), sketch-constraints.md "Placed dimension values…"
   ("the copies get no dimensions"). Code: `core/sketch/src/modify.rs:1775-1805`
   copies only `def.constraints` among the copied entities; a copy whose map
   does not keep directions (`keeps_directions`, `modify.rs:120`: any rotation,
   a half turn included) leaves out every directional kind (horizontal,
   vertical, the point forms, equal spacing's horizontal/vertical modes,
   handle and control-segment horizontal/vertical); an inactive constraint's
   copy is inactive. New text: the row and "Moving and copying sketch
   geometry" say constraints only, no dimensions, a turned copy (any rotation)
   without the horizontal and vertical ones of every kind.
2. **Pattern instance limits.** Fragments: the circular row ("at most 1000
   instances in all" only with radial rows), the rectangular row (no limit
   given), Distance Type ("more than 1000 instances" refused for Fit). Code:
   `core/sketch/src/pattern.rs:298-309` (circular: `count` × `radial_count`
   in 2..=1000, "a pattern has 2 to 1000 instances"), `pattern.rs:1661` and
   `:2156` (rectangular: n1 × n2 ≤ 1000, at least 2 unless a direction is Fit);
   the schema `core/mcp/src/schemas/sketch.rs:861` (count 1..1000, "at least 2
   without radial rows"). New text: both rows and "Sketch patterns" say 2 to
   1000 instances in all.
3. **`sketch.rectangular_pattern`'s `direction2`.** The old row read "at any
   angle to the first but parallel, refused then" (garbled). Schema
   `core/mcp/src/schemas/sketch.rs:877` ("not parallel to the first"). New
   text: "at any angle to the first but not parallel".
4. **`sketch.scale` notes on removed ties.** The old section gave only the
   "Constraints that tied … were removed: 1" form. Code
   `core/sketch/src/scale.rs:886-896` has three whole messages (constraints,
   dimensions, both with two counts). New text lists the three forms.
5. **The scale selection without `entities`.** "Scaling a selection" said
   with `keep` or `copy` the selection is the whole sketch; "Turning while
   scaling" added an `angle`. Both hold (schema `sketch.rs:1033-1047`); the
   new text says "with `keep`, `copy` or an `angle`" once.
6. **Test path of turning while scaling.** The old text named
   `core/model-tests/sketch/src/sketch_scale_rotate_2811_tests.rs`, which does
   not exist; the file is
   `core/model-tests/sketch-edit/src/sketch_scale_rotate_2811_tests.rs`. New
   text names the real path.

Note for the assembler: "The first dimension scales the sketch" (a field of
`sketch.add_dimension`, `scale_sketch`) stays in `### Scaling a sketch`; slice
K's `sketch.add_dimension` row should name `scale_sketch` and link
`#scaling-a-sketch`.

### O: the offsets

#### Slice O: contradictions and decisions from the code

1. `sketch.edit_offset` with `distance2` on an offset without a pair.
   - Fragments: "Sketch offsets to both sides" (refused without `direction`, message quoted as
     `the offset runs to one side only`); "Edit Offset between One Side and a pair" (`one_side`
     with `distance2` refused: `distance2 is the other side's distance of two_sides only`).
   - Code: `core/sketch/src/offset.rs:3019-3031` (`edit_offset_sides`): without `direction` the
     message is "the offset runs to one side only: it has no second distance or direction";
     with `one_side` it is `only_two_sides()`.
   - New text: both refusals, with the full first message.

2. `sketch.edit_offset` with a negative `distance`.
   - Fragments: the main-table row says nothing; "One sketch dimension label per offset
     distance" says a negative number is refused "as Edit Offset refuses it"; the definition
     says the stored distance is not negative.
   - Code: `core/sketch/src/offset.rs:2866-2871`: a negative number is refused with "the
     offset distance is not negative; flip the side instead".
   - New text: the row and "Edit Offset between One Side and a pair" state the refusal.

3. `sketch.offset` with a zero distance (not in any fragment).
   - Code: `core/sketch/src/modify.rs:4542-4545` (`offset_cornered_as`): "the offset distance
     must not be zero".
   - New text: the row says "not zero", the intro quotes the message.

4. `sketch.offset`'s `direction`, `distance2`, `keep_construction` missing from the old row.
   - Fragments: the row listed `curves`, `distance`, `corners`, `constrained`, `construction`
     only; the sections add `direction`, `distance2`, `keep_construction`.
   - Code: `core/mcp/src/schemas/sketch.rs:809-827`, `core/model-api/src/sketch.rs:532-560`;
     refusals at `core/model-api/src/sketch.rs:5431-5440` ("two_sides needs distance2, the
     other side's distance"; "distance2 is the other side's distance of two_sides only").
   - New text: the row lists every field with its default and refusals.

5. The band of the automatic face outline when `sketch.edit_offset` adds the other side.
   - Fragments: "An outward offset … bounds a band" says an offset made again by an edit
     chooses nothing; it does not speak of a second side added by an edit.
   - Code: `core/sketch/src/modify.rs:4645-4710` (`add_other_side`): it calls
     `automatic_loop_offset_outward` and sets the profile boundary unless the new side is all
     construction, as `offset_cornered_as` does.
   - New text: "The other side that `sketch.edit_offset` adds to an offset is chosen as
     `sketch.offset` chooses it".

6. Round corners: which corners.
   - Fragments: the definition and "Rounded corners" say two lines, a line and an arc, or two
     arcs; the code comment on `corners` in `core/model-api/src/sketch.rs:536-538` says
     "between lines".
   - Code/tests: `sketch_rounded_offset_1774_tests.rs` covers corners at arcs (line and arc,
     two arcs); the comment is stale.
   - New text: lines and arcs (the reference); the stale code comment is left (not a
     reference file).

### F: Blend Curve, Convert to Curve, the projection commands and sketch blocks

#### F-decisions: contradictions settled by the code (slice F)

1. **`sketch.convert_to_curve`: which pieces a path takes.**
   Fragments: "Convert to Curve (mitcad#3633)" (field table: "two curves
   neither of which is a line" refused; "A closed loop is lines only";
   "a conic with rhos" refused) vs "Convert to Curve's options
   (mitcad#4133)" (any mix; a closed loop with arcs fitted closed; "a
   closed loop of lines still needs three"; conics refused only when
   their Rho follows a parameter; equation curves refused).
   Code: `core/sketch/src/to_curve.rs:671-689` takes lines (not
   centerlines), arcs, elliptical arcs, splines, open fitted splines and
   conics in any mix (no rule about two curved pieces);
   `to_curve.rs:757-762` refuses a closed path only when it has no curved
   piece and fewer than three pieces; `to_curve.rs:1197-1209` refuses an
   equation curve and a conic in `conic_rhos` (Rho following a
   parameter). New text: the 4133 rules; "neither of which is a line" and
   "closed loop is lines only" dropped as superseded.

2. **`sketch.convert_to_curve`: the control-point budget.**
   Fragments: 3633 "at most point_fit's maximum" vs 4133 "at most 60".
   Code: `to_curve.rs:536-540` `fit_budget` = pieces' need + 3, at most
   `point_fit::MAX_CONTROL` = 60 (`core/sketch/src/point_fit.rs:27`); the
   need per piece `to_curve.rs:520-530` (line 1, arc/elliptical arc 1 +
   one per quarter turn, spline control count − 1, at least 2). New text:
   both stated as one rule ("at most 60"), with "at least two" for a
   spline added from the code.

3. **`blend_curve`: the refusal of another reference.**
   Fragments: "Blend Curve between sketch curve ends (mitcad#3116)"
   quotes `a blend curve joins ends of sketch curves or model edges: pick
   one curve of a sketch or a 3D sketch, or one edge of a body`; "Blend
   Curve from the ends of curve features (mitcad#4332)" quotes the longer
   message naming curve features and says every other reference gets it.
   Code: `core/model/src/features/blend_curve.rs:277-279` (`NOT_AN_END`)
   is the curve-feature wording. New text: that message, once.

4. **`sketch.project`: the fields.**
   Fragment: the main table row lists `source`, `body`, `linked`,
   `occurrence`, `context`, `section` only; sketch-projections.md and
   assemblies.md describe `construction`, `keep_source`, `assembly_link`,
   `position`, open-edge sources and `{"feature"}` sources in prose.
   Code: the schema `core/mcp/src/schemas/sketch.rs:912-929` has all of
   them (`construction`, `assembly_link`, `position`, `keep_source`;
   `source` takes `{"feature": "F5"}` and `{"body", "free_edges"}`).
   New text: the row lists every field in short with a link to the
   section that describes it.

5. **`sketch.blend_curve`: `linked` default and model-edge ends.**
   Fragments: the row of "Blend Curve in a sketch (mitcad#2107)" (ends are
   sketch curves only) vs sketch-projections.md "Project and Blend Curve
   take open edges of surface bodies (mitcad#4138)" (an end may be a model
   edge, `occurrence1`/`occurrence2`, `linked`).
   Code: `core/model-api/src/sketch_blend_edges.rs:24-60` (`BlendPick`: a
   curve id or a named/open edge), schema
   `core/mcp/src/schemas/sketch.rs:1075-1090` (`linked` default true,
   `occurrence1`, `occurrence2`, `at` with 2 or 3 numbers). New text: the
   row and the subsection give both forms; the sketch-projections
   paragraph becomes a link (F-foreign.md).

6. **`sketch.convert_projected`: what it takes.**
   Fragments: "Convert to Unlinked Sketch Geometry" (refused when none of
   `entities` is projected or an offset's curve) vs "Linked Convert to
   Curve … (mitcad#4153)" (it takes a spline that follows its pieces and
   lists the records in `curve_fits`).
   Code: `core/sketch/src/convert.rs:133-172` (a fitted spline among
   `entities` is collected in `fitted`; the refusal at :157 fires only
   when there are no projected curves or points, no offset curves and no
   fitted splines; each record's splines are unlinked and its id pushed
   to `curve_fits`), `core/sketch/src/curve_fits.rs` (`unlink_curve_fit`)
   and the 4153 tests'
   "Convert to Unlinked Sketch Geometry unlink" case
   (`core/sketch/src/curve_fits_4153_tests.rs`). New text: the refusal
   names all three kinds (projected, an offset's curve, a linked
   conversion's spline) and the result `curve_fits` is in the row.

## Old headings and new ones

| Old heading | New heading |
|---|---|
| sketch | sketch |
| A sketch edit's rolled-back results held (mitcad#4952) | A sketch edit's rolled-back results held |
| Sketch length decimal places (mitcad#3401) | Sketch length decimal places |
| Curve loops, sketch chains and the Intersection Curve far from the origin (mitcad#3581) | Sketch curves in loops and chains far from the origin |
| Sketches kept shown for construction features (mitcad#3414) | Sketches kept shown for construction features |
| New-design sketch display: lengths and angles (mitcad#3618) | Sketch length decimal places |
| A sketch's curves in an IGES file (mitcad#3540) | A sketch's curves in an IGES file |
| Reported designs of four sheet, sketch and pattern fixes (mitcad#3748) | Reported designs of sketch, sheet and pattern edits |
| A sketch's own warnings in the sketch query (mitcad#3956) | A sketch's own warnings |
| The sketch's axes and origin as entities | The sketch's axes and origin as entities |
| The closed loop of a sketch curve | The closed loop of a sketch curve |
| The order of a sketch's items | The order of a sketch's items |
| The work steps of a sketch | The work steps of a sketch |
| A loop through several sketches: the face's edges on the curves (mitcad#2220) | A loop through several sketches |
| An upright sketch frame | An upright sketch frame |
| Sketches on cylindrical and conical faces | Sketches on cylindrical and conical faces |
| Text on a path across the curve (mitcad#5231) | Text on a path across the curve |
| Text on a path extruded, box corners checked by axis (mitcad#5260) | Text on a path across the curve |
| A sketch's origin on its plane (mitcad#3204) | A sketch's origin on its plane |
| Hangul and other full-width text in drawing files (mitcad#4011) | Texts in exported files |
| A text font with Hangul in DXF and DWG files (mitcad#4020) | Texts in exported files |
| Sketch text numbers as parameters (mitcad#4328) | Text numbers as parameters |
| QR code module size and corner as parameters (mitcad#4390) | QR codes |
| Where a sketch of a component placed several times was made (mitcad#4478) | Where a sketch of a component placed several times was made |
| Redefine Sketch Plane | Redefine Sketch Plane |
| Texts in a sketch's DXF and Explode Text (mitcad#2163) | Explode Text |
| Insert Point on a spline | Insert Point on a spline |
| Remove Point on a spline | Remove Point on a spline |
| Tangent handles of fit point splines | Tangent handles of fit point splines |
| Sketch splines the geometry kernel cannot build (mitcad#4817) | Sketch splines the geometry kernel cannot build |
| Midpoint lines and normal arcs (mitcad#1393) | Midpoint lines and normal arcs |
| Conic curves in a sketch (mitcad#2236) | Conic curves in a sketch |
| Equation curves in a sketch (mitcad#2237) | Equation curves in a sketch |
| Equation curve variables with a unit (mitcad#2264) | Equation curve variables with a unit |
| Points that become one | Points that become one |
| Sketch conflict messages as whole messages (mitcad#3159) | Sketch conflict messages as whole messages |
| Perpendicular to a spline (mitcad#3902) | Perpendicular to a spline |
| Perpendicular to a spline at the picked place (mitcad#3946) | Perpendicular to a spline at the picked place |
| Sketch dimensions from a line's or an arc's midpoint (mitcad#4587) | Sketch dimensions from a line's or an arc's midpoint |
| Make Driven and Make Driving on a sketch dimension (mitcad#2055) | Make Driven and Make Driving on a sketch dimension |
| Trim, Extend and Break start from the sketch as shown (mitcad#2788) | Starting from the sketch as shown |
| Extend to Meet starts from the sketch as shown (mitcad#3042) | Starting from the sketch as shown |
| Extend to Meet in a sketch (mitcad#2178) | Extend to Meet in a sketch |
| Sketch Fillet at elliptical arcs (mitcad#3233) | Sketch Fillet at elliptical arcs |
| Sketch Chamfer at several corners at once (mitcad#3942) | Sketch Chamfer at several corners at once |
| Sketch Chamfer and Fillet keep midpoints and equal lengths (mitcad#4086) | Sketch Chamfer and Fillet keep midpoints and equal lengths |
| Trim and Extend keep a mirror's copy (mitcad#4239) | Trim and Extend keep a mirror's copy |
| Rounded rectangles and fillets of several corners | Rounded rectangles and fillets of several corners |
| Fillets at corners of arcs | Fillets at corners of arcs |
| Dragging a selection | Dragging a selection |
| Rotating sketch geometry | Rotating sketch geometry |
| Holding moved geometry where it was dropped | Holding moved geometry where it was dropped |
| Moving and copying texts | Moving and copying texts |
| Scaling a sketch | Scaling a sketch |
| Mirror holds each point once (mitcad#3491) | Mirror holds each point once |
| Guided copies and size increments of sketch rectangular patterns (mitcad#3525) | Guided copies and size increments of sketch rectangular patterns |
| Sketch Rectangular Pattern's Distance Type (mitcad#3957) | Sketch Rectangular Pattern's Distance Type |
| Copy and paste of sketch geometry | Copy and paste of sketch geometry |
| Paste a sketch as a new sketch (mitcad#2904) | Paste a sketch as a new sketch |
| Rounded corners of offsets and partly implied constraints | Rounded corners of offsets |
| An outward offset of the automatic face outline bounds a band (mitcad#3184) | An outward offset of the automatic face outline bounds a band |
| Sketch offsets to both sides: Two Sides and Symmetric (mitcad#3215) | Sketch offsets to both sides |
| Edit Offset between One Side and a pair (mitcad#3374) | Edit Offset between One Side and a pair |
| One sketch dimension label per offset distance (mitcad#3468) | One sketch dimension label per offset distance |
| Offset across a Coincident at a projected end (mitcad#3832) | Offset chains |
| Offset's refusal at an inactive Coincident (mitcad#3873) | Offset chains |
| Circles tangent to derived offsets (mitcad#3847) | Circles tangent to derived offsets |
| The places of Offset's chain refusal (mitcad#3907) | Offset chains |
| Offset's Maintain Source Construction Mode (mitcad#3835) | Offset's Maintain Source Construction Mode |
| Offset's Constrain to Source and Geometry Type (mitcad#3860) | Offset's Constrain to Source and Geometry Type |
| Deleting a derived offset's whole result (mitcad#4525) | Deleting a derived offset's whole result |
| Convert to Unlinked Sketch Geometry | Convert to Unlinked Sketch Geometry |
| Linked Convert to Curve and Edit Convert to Curve (mitcad#4153) | Linked Convert to Curve and Edit Convert to Curve |
| Blend Curve between sketch curve ends (mitcad#3116) | blend_curve |
| Blend Curve from the ends of model edges (mitcad#3118) | Blend Curve from the ends of model edges |
| Blend Curve from open edges of surface bodies (mitcad#4096) | Blend Curve from open edges of surface bodies |
| Blend Curve from the ends of curve features (mitcad#4332) | Blend Curve from the ends of curve features |
| Blend Curve in a sketch (mitcad#2107) | Blend Curve in a sketch |
| Convert to Curve (mitcad#3633) | Convert to Curve |
| Convert to Curve's options (mitcad#4133) | Convert to Curve |
| A projection's own point stays (mitcad#4128) | A projection's own point stays |
| Sketch blocks | Sketch blocks |
| A modelled thread whose face no longer fits its size (mitcad#3358) | holes-machine-elements.md, the same |
| Offset Face lowering a face between walls (mitcad#3852) | face-features.md, the same |
| Offset Face past the edge of a narrowing face beside it (mitcad#4427) | face-features.md, the same |
