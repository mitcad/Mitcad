<!-- SPDX-License-Identifier: MIT -->
# Completeness check: holes-machine-elements

The rewrite of `core/model-api/src/reference/holes-machine-elements.md`
(mitcad#5301) against the text `move.py --rebuild origin/dev` wrote into it
and the fragments of this topic's names in other topic files
(`owners.tsv`). For each old section: where its facts are now, and what
was dropped as history. "Kept" means the sentence is in the new entry,
reworded only to take out ticket numbers and history words. Ticket numbers
were dropped everywhere; that is not listed again below.

## Names and their main entries

Every name `owners.tsv` gives this topic has exactly one main entry
(`build/hme/entries.py`, the rules of `core/mcp/src/reference.rs`):
features by the heading that lists them (`hole`, `thread`, `plastic_rule`,
`boss`, `lip, groove`, `snap_fit`, `rest`, and the new headings `gear`,
`pulley`, `shaft_spline`), queries and commands by one table row each.
`place_frame`'s row moved from the Belt Drive table to "The `at`
placement".

## Sections of this topic

| Old section | Where now | Dropped as history |
|---|---|---|
| Feature definitions > hole | `### hole`, kept; the placement list made a list of forms, with `at` and `all` added from their own sections | "Holes saved before have none" (`clearance`), "Since mitcad#3865 an inch size too" (now stated as a rule), "Without `taper` (holes saved before) … as it was" reworded as the rule for a hole without `taper` |
| hole: `thread` `ends` | the bullet under `thread`, kept as the rule for a thread stored without `ends` | "written before it existed" |
| thread | `### thread`, kept | "Threads of designs saved before keep their flat ends" (the rule is in `ends`); "Versions before mitcad#1300 do not read a design with `ends`"; "(a thread saved before) … as it was" under `taper`; the piece-number sentence reworded as a rule ("a reference saved to a piece of a whole turn by such a number finds no face and is reported") |
| A modelled thread's end pieces | `#### A modelled thread's end pieces`, kept | "A design saved before that" became "A reference that" |
| Custom and multi-start threads, modelled trapezoidal threads | same heading, kept; `library_size` and the custom designation linked | "Since mitcad#4503" (the rule kept) |
| A thread's fit to its face: warnings | same heading, kept | — |
| Fitting the face to the thread (mitcad#1632) | `#### Fitting the face to the thread`, kept | — |
| Taper threads' dimensions; a thread's dimension in a section on the real kernel (mitcad#4653) | the `threads` query's taper fields: `taper` bullet of `### thread`; the pick of a taper thread's lines: "A thread's lines as a dimension's pick" (taper bullet); the end line's pen and the occurrence in a line style: the pen bullet there; `cli.drawing_thread_dimension` and the R 1/8 test: its Tests; `MITCAD_DRAWING_TRACE=strokes`'s `curve=` field: not repeated here, it is in `docs/performance.md` | "Follow-up of mitcad#4573, whose tests ran on the mock kernel"; "The reported bore" (the custom 40x3.7 against the M40x3: the rule kept under "A thread whose face does not fit it", the mock-kernel story dropped); "(mitcad#4573's inferred cause, confirmed)", "It takes the body's pen since mitcad#4573"; "(they took the size's major_diameter …)" |
| A hole's placement sketch (mitcad#4777) | `#### A hole's placement sketch`, kept | "GitHub mitcad/Mitcad#1639" (the purpose kept in the first line); "Designs saved before have no `all` and read, rebuild and save as before" became "A placement without `all` is read and saved without it" |
| A modelled thread's faces whole (mitcad#4833) | `#### A modelled thread's faces whole`, kept | "joined with their edges over all the turns, they took a rounded thread on a face sized by offsets past the 2 s the import gives such a thread, and a design's two rounded threads fell back to the stored bodies" (why the arcs stay apart; the rule kept); `thread-trace:` `whole=` fields moved to "Modelled threads: traces and switches" |
| A hole's number of holes (mitcad#4873) | `#### A hole's number of holes`, kept; linked from `placement` | — |
| A hole's rim chamfer repeated on a copy across a rib (mitcad#4896) | `#### A hole's rim chamfer repeated on a copy across a rib`, kept | "two of the six copies"; "Before, only the arc on the original's piece was bevelled: … fell back to the file's stored bodies"; "on the replay's body and on the file's own state alike"; "refused these ends … is now kept" became the rule; "checked as before" |
| Modelled threads' whole faces switched for comparisons (mitcad#4964) | `#### Modelled threads: traces and switches` (`<!-- mcp: internal -->`), kept | "where that time goes is not yet known"; "(a design's patterns of tapped holes took about twice as long since its threads came in with whole faces)" |
| What whole thread faces cost, in the designs test's own trace (mitcad#5000) | the trace bullets of "Modelled threads: traces and switches": the `thread-trace:` line under both traces, the designs test's summed line, `face-copy:` step times, the inside share only under `MITCAD_BOOLEAN_TRACE` | the timings of the bundle checks (51–72 s against 98–121 s, 0.70 s against 2.24 s, …); "So that the next bundle check's trace shows it without a run of its own"; "The comparison … still takes runs of their own"; "now" |
| A modelled thread's grooves run into its undercut (mitcad#5242) | `grooves` field and "The grooves into the undercut" in "Thread undercuts from public tables"; its tests in that section's Tests | "Follows …"; "cut as before"; the list of what is unchanged (undercut's size, form, place and refusals, …: those rules stand in their own places) |
| Inch clearance holes (mitcad#3034) | `### Inch sizes` under "Clearance holes and recesses by screw size", and the `hole_sizes` row (`family`, `families`, `standards.inch`, inch entries, `thread_size` of a Unified thread, the refusal with both lists); licences merged into the section's licence paragraph; tests merged into its Tests | "the answer as before" (`family` metric), "A metric hole's definition and values are as before" |
| Inch clearance holes over 1 in (mitcad#3078) | `### Inch sizes` (the sizes over 1 in, the 1 1/4 values, no counterbore for 1 1/8 and 1 3/8, 1 3/4 and 2 for tapped holes only, sizes read as written, the panel's reading), tests merged | "is refused as before", "is cut as before" |
| Thread depth and fade (mitcad#3136) | `#### Thread depth and fade`, kept | "Holes saved before are unchanged" became "A stored length and offset (an import's) are read and written as they are"; "The 2.5 pitches are the length of the examples the request came with" became "MitCad's default, not a standard's run-out"; "Threads and holes saved before have no fade and keep their geometry"; "the reported M6 hole" became "an M6 hole" |
| Thread undercuts from public tables (mitcad#3137) | `#### Thread undercuts from public tables`, kept, with the `thread_undercut` row (`basis` added from the custom threads' section) | "Threads and holes without `undercut` (all saved before) are unchanged" became "… have none" |
| Threads query: a thread ends at its undercut (mitcad#3309) | "The `threads` query at an undercut" in "Thread undercuts from public tables"; tests merged | — |
| A moved hole of a linked design followed (mitcad#3600) | `#### A hole of a linked design that moved`, kept | "GitHub mitcad/Mitcad#1223", "lost its hole when …", "Now", "(mitcad#3643)", "marked as before" |
| Thin nuts and insertion slots to a face (mitcad#3668) | `thin_nut` and `thin_nut_pocket`: the hole's nut pocket bullet, the clearance section's printed-parts list and the `hole_sizes` row; `slot_end`, `existing`, `source`: bullets of the nut pocket (the `existing` refusal's words from `features/hole.rs`) | "The ISO 4032 `nut` and `nut_pocket` entries are available as before"; "still takes its width and depth" |
| Heat-set insert holes and Hole presets (mitcad#3865) | `#### Heat-set insert holes and Hole presets`; the hole's `insert` bullet; the clearance section's insert bullet; the `hole_sizes` row | "grows to", "M3 stays 4 mm", "so a hole saved before keeps its definition" (the rule "not written then" kept), "still only names" |
| A cross hole's cut lines and round face on drawings (mitcad#4047) | `#### A cross hole's cut lines and round face on drawings`, kept | "Dimension could pick neither …: a diameter had to be written as a note. Two causes"; "(mitcad#717)", "Only planar faces' cut lines were picks (mitcad#1361)", "Now"; the "Unchanged" line |
| Fused nuts' mounting holes and the example panel (mitcad#4189) | `## Mounting holes of hardware fused into a sheet`, kept | "follow-up of mitcad#4088" (the section is named in words with a file link); "keeps … as before"; "of cloud report 1473" |
| Custom threads with a basis, a designation and a class (mitcad#4503) | `#### Custom threads with a basis, a designation and a class`, kept; `thread_undercut`'s `basis` also in its row | "custom threads always had", "as before", "Designs saved before keep their custom threads as they were" became the rule for a custom thread stored without them; "CAM keeps writing" became "CAM writes" |
| Thread libraries of one's own (mitcad#4520) | `#### Thread libraries of one's own`, kept | "which stay as they were", "(part A's bases, mitcad#4503)", "by today's rules"; "Unchanged:" became "What library sizes leave as they are" |
| A modelled thread's run-out ends short of a relief's floor (mitcad#4528) | `#### Run-outs short of the material past an end`, kept | "GitHub mitcad/Mitcad#1581: … the Thread succeeded" (the bug); "past an end they found clear the grooves always ran out a whole pitch"; "Now … as before"; "(whose run-out was a pitch past any end clear a quarter of a pitch on)"; "the saved `ends` … values are unchanged"; "the reported" in the tests became plain sizes |
| A thread's lines as a dimension's pick (mitcad#4573) | `##### A thread's lines as a dimension's pick` under "Threads on drawings", kept | "MitCad Cloud report 1750: …" (the case); "(they were `None`)"; "In the reported screenshot the part's lines were 0.7 mm …" (the rule kept: an extra wide style draws the end line as wide); "as before" for the forced types; the "Unchanged" bullet |
| A modelled thread's face within micrometres of its crest (mitcad#4529) | "Within micrometres of the crest" in `#### A face at its crest`, kept | "Before, the cut took a ring as thin as the difference … ran for minutes, while STEP worked" (the rule kept: such a bore is taken so and its body meshes); "unchanged" for the fit's rounding and `CREST_ON_FACE` (both stated as they are) |
| A modelled thread cut just beyond its crest meshes closed (mitcad#4599) | "Cut just beyond the crest" in `#### A face at its crest`, kept | "as before", "now", "(as a join after the thread did already, mitcad#3554)"; "Before, a ring 0.007 to 0.01 mm thin … through bores and free shafts were closed throughout" (the rule kept: the mesh of such a ring is closed); "now checked closed" |
| A thread whose face does not fit it, in a drawing view (mitcad#4628) | `##### A thread whose face does not fit it`; the reported dimension's facts in the pick section's "Its words" | "MitCad Cloud report 1832: … without a word"; "unchanged" for the tolerance; "Before, such a polyline … was taken for a piece of helix" (the rule kept); "(nothing new in the app)"; "mitcad#4573's thread pick, unchanged"; the "Unchanged" bullet |
| Plastic part features, plastic_rule, boss, lip, groove, snap_fit, rest | same headings, kept; the tests paragraph moved from after `rest` to the section's start (it covers all of them) | "(mitcad#2511; values left out build the boss as before them)" became "each left out: none, the ribs at their length"; "as before" in `rib_ends` and the lip's walls; "the panel's new fields" became "the panel's draft and rib fields" |
| Gears | `## Gears` (intro, tests) and `### gear` (example, field table, bullets, query and command tables), kept; `at`, `gear_backlash`, `shaft_bore_clearance` and the mesh links added as links | "(designs saved before it)" for a bevel gear without `tooth_form`; "mitcad#2937: a face of a whole turn reached all round the worm, so that a boolean … intersected it with every face" became "so that a boolean with a wheel beside it … meets only the faces near it" |
| Pulleys | `## Pulleys` and `### pulley`, kept; `at`, `belt_check` rows added to the field table from the Belt Drive section | — |
| Seats on shafts | `## Seats on shafts`, kept; the `shaft` row takes the axis forms (contradiction 1) | — |
| Printed fit parameters | `## Printed fit parameters`, kept | "old files" became "design files"; "Plain Hole has no new clearance field" became "has no clearance field of its own" |
| Placement by picked geometry, The `at` placement | same headings, kept; tests moved to the section's start; `place_frame`'s row moved here | "The forms written before … load, build and save as they did" became "The other forms … stay as they are"; "(designs written before are unchanged)" for `align_side`; "A seat (`seat`) also takes an axis on its own now" moved into the seat's `shaft` row |
| Meshes and belts from placed parts | same heading, kept | "`belt_with` stays for the designs that have it" became "A pulley's `belt_with` places it by the other pulley instead" |
| Gear Pair | same heading, kept; `mesh_angle` moved into the command's fields | — (see contradiction 4) |
| Belt Drive | same heading, kept; "A belt check kept with a pulley" kept, its `pulley_values` answer moved into the `pulley_values` row | — |
| Clearance holes and recesses by screw size | same heading, kept; the row merged with the inch, thin nut, insert and rivet nut fields | "(M8, M10 and the inch sizes since mitcad#3865)"; "since mitcad#3034" |
| Gear Drive | `## Gear Drive`, kept; the definition table lists all six types and the housing fields (contradiction 2) | — |
| Shaft splines | `## Shaft splines` and `### shaft_spline`, kept | — |
| Turn Threading from the thread table and the picked face (mitcad#2782) | `## Turn Threading from the thread table and the picked face`, kept | "GitHub mitcad/Mitcad#852. Threading took a typed pitch … out of sight. It now takes"; "gets" became "takes"; "as before"; "(mitcad#3641, GitHub mitcad/Mitcad#1253)"; "Old jobs keep their programs" became the `tip_corrected` rule ("so that its program stays as it was"); "the reported 1/2-13 UNC case" became "a 1/2-13 UNC case" |
| Gear Drive: housing, lists, edit in place and the worm drive (mitcad#2827) | `### Worm drive`, `### Housing`, `### The lists`, `### Edit in place` under Gear Drive; the worm drive's values in the `gear_drive_values` row; tests merged | "Follow-up of Gear Drive (mitcad#2608)"; "since mitcad#2932"; "a drive recorded before has its features' names" became "a record without roles has its features' names" |
| Gear Drive: the crown drive and driven values kept by an edit (mitcad#2932) | `### Crown drive`, "Driven values kept" in `### Edit in place`, "Worm turn direction" in `### Worm drive`, the crown drive's housing in `### Housing`, its values in the `gear_drive_values` row; tests merged | "Follow-up of …"; "Still one undo step"; "The cycloidal drive waits for Gear's lantern-pin and hypocycloid types (mitcad#2607)" (a plan; there is no such drive type, contradiction 3) |

## Fragments from other topics

| Fragment | What was done |
|---|---|
| linked-designs.md, "Rivet nuts: library parts and the Hole's Rivet Nut": the table, the `hole_sizes` query's `rivet_nut`, a hole's `rivet_nut`, the grip for a wall, and their two tests | moved, kept, to `#### Rivet nut holes`; the old place is one bullet linking there. The library parts, Mount Component and the generator's and library's tests stay there |
| face-features.md, "Drafts about fixed edges, holes that end on their object": the hole's `follow` | moved, kept, to the hole's `extent` bullet (with the example and the two hole tests); the old place is one line linking there; its test list and the `.ipt` paragraph stay there (they cover the draft too) |
| sheet-metal.md, "Sheet Walls of Hole and Revolve cuts": a hole's `sheet_walls` | left there (it describes Hole and Revolve together); the hole entry has a `sheet_walls` bullet naming that section |
| assemblies.md, "Assembly cuts": a hole's `cut_scope` and its refusal of a modelled or taper thread | left there (it describes the three features together); the hole entry has a `cut_scope` bullet naming that section |
| core.md, "Values": a thread or tapped hole without `standard` is ISO metric | left there; the same rule is in the thread's `thread` bullet |
| construction-measure.md, "Construction points offset from a face …": `place_frame` | left there; `place_frame`'s row names that section |
| construction-measure.md, "Thickness analysis": the plastic rules' limits | left there; `plastic_rule` names that section |
| core.md, "The reference in parts over MCP": `link_gears` among the schema test's `UNPROBED` | left there (about the schema test) |
| solid-features.md "Fillets and chamfers among the features", face-features.md "Shell of a body whose last changes are modelled threads" and "Shell whose wall follows a modelled thread", import-export.md "Mesh bodies in surface operations", drawing-annotations.md "Tables on drawing views", manufacturing.md "CAM: the holes of a setup's bodies (H1a)", linked-designs.md "Mount Component", "Mount frames", "`build_mount_shaft`", build.md sections, sheet-metal.md "The warning of a cut saved before Sheet Walls" | mentions of a hole or a thread in another feature's or command's rules; left there |
| build.md, printing.md, solid-features.md mentions of `groove`; assemblies.md, manufacturing.md, import-export.md, solid-features.md mentions of `rest` | the words "groove" and "rest" (a bearing's groove, a joint's rest value, CAM's Rest Machining), not the features; nothing to move |

## Contradictions decided by the code

1. **A seat's `shaft` on an axis of its own.** "Seats on shafts" said
   anything but a body's circular edge or cylindrical face is refused;
   "The `at` placement" said a seat takes an axis on its own. The code
   takes the axis: `Seat::check` (`core/model/src/features/seat.rs:112`)
   asks for `Want::Axis` when the shaft is not on a body and refuses a
   `link` with it (`an axis of its own takes no link: …`), and the
   resolver (`seat.rs:358`) resolves origin and construction axes, sketch
   curves, fixed axes and mount frames without a diameter. Written in the
   `shaft` row and the `seat_frame` row (`diameter` null).
2. **Gear Drive's types.** The definition table listed five types and the
   intro four; the crown drive's section added `crown_drive`. The code has
   six (`DriveKind` in `core/model-api/src/gear_drives.rs:48`–`62`, the
   check at `gear_drives.rs:447`). Written: six, with the worm and crown
   drives' fields in their own subsections.
3. **A cycloidal drive.** The crown drive's section said a cycloidal drive
   waits for the lantern and hypocycloid gear types. The gear types exist
   (`kind` `lantern`, `hypocycloid_disc`), but `DriveKind` has no such
   drive. Dropped as a plan.
4. **Gear Pair and crown gears.** The gear's mesh bullet said "Gear Pair
   does not make them" of crown gears; the Gear Pair section has crown
   pairs and `add_gear_pair`'s `mesh_angle`. The code makes them:
   `core/model-api/src/drives.rs:531`–`543` takes `mesh_angle` for a crown
   gear's pinion, and `features/drives.rs` `crown_pairs` lists them.
   Written: "Gear Pair makes crown pairs by its `kind: crown`".
5. **`thread_undercut`'s fields.** The query row had no `basis`; the
   custom threads' section said it takes one. `ThreadUndercutQuery`
   (`core/model-api/src/threads.rs:958`–`974`) has `basis`. Written in the
   row.
6. **`hole_sizes`' fields.** The row had no `family`, `nut_clearance`,
   `thin_nut`, `rivet_nut` and inch entries, which the inch, thin nut,
   insert and rivet nut sections gave. `core/model-api/src/hole_sizes.rs`
   writes `family` (`:82`, `:171`, `:238`), `families` (`:229`) and
   `nut_clearance` (`:243`). Written in the row.
7. **`bore_clearance` with `at`.** The gear's and pulley's rows said "only
   with `seat`"; "The `at` placement" gives a part on a shaft by `at` the
   bore of the shaft's diameter plus `bore_clearance`. The code takes it
   with either: `core/model/src/features/pulley.rs:1057` (`at`: refused
   only with a bore of its own), `:1083` (`seat`: refused with a threaded
   bore), `:1088` (`a bore clearance needs a seat on a shaft` otherwise),
   and the same in `gear.rs:3114`–`3178`; a plain bore of its own is
   refused only on a body's shaft (`pulley.rs:1077`,
   `seat.body().is_some()`). Written: "only with `seat` or `at` and
   without `bore`", and "a plain `bore` of its own is refused on a body's
   shaft".
