<!-- SPDX-License-Identifier: MIT -->
# Completeness check: linked-designs

The rewrite of `core/model-api/src/reference/linked-designs.md` into one
entry per name (mitcad#5385, phase B of mitcad#5290). For each old
fragment of this topic: where its facts went in the new file (by heading),
and what was dropped as history. "Kept" means every statement of the
fragment is in the new section, reworded only where it spoke of history
("now", "as before", "since …", "no longer" about MitCad itself) or named
a ticket. Ticket numbers (`mitcad#…`, `mitcad-cloud#…`, GitHub issue
numbers) are dropped everywhere and not listed again below.

## The main entries

| Name | Kind | Main entry (heading) | Fragments merged in |
|---|---|---|---|
| `save_component_as_design` | command, query | Saving a component as a design | old "Saving a component as a design", "Save as Component: a Move/Copy frame's own references stay parametric", the `profile` kind of sketch-projections.md ("Sketch profiles of other components…", left there, linked) |
| `convert_derived_part` | command | Convert to Features | old "Convert to Features", "Library designs of several parts" (the refusal of a part), core.md "Copied features keep their names" (one clause; core.md keeps its sentence, which is about the history copier) |
| `reattach_feature` | command | Update Link's preview and Re-attach | old "Linked faces followed by their names…" (Re-attach) |
| `reattach_proposal` | query | Update Link's preview and Re-attach | the same |
| `embed_library_texture` | command | Library textures | old "Library textures: CC0 texture sets…", app-and-agents.md `remove_unused_resources` (a link; that section keeps its own sentence about its undo step) |
| `installed_libraries` | query | Library parts | old "Library parts" |
| `library_parts` | query | Library parts | old "Library parts", parameters.md's row `library_parts`, `parts_list` (moved; the row replaced by a link), build.md's sentence on BUILD sources (moved; replaced by a link) |
| `parts_list` | query | The parts list | old "Library parts" row, "Standards and suppliers of library rows", "Purchased items of a design"; parameters.md's two rows (moved, replaced by a link); drawing-annotations.md's field tables of `kind`, `bom_structure` and `view` and the paragraph on the views' rows (moved, replaced by links); the other topics' prose on what their items add to the list (build.md "Sources", printing.md "Printable bearings", holes-machine-elements.md "Gear Drive: housing, lists…", solid-features.md "The `welds` query", parameters.md "Properties" sections, drawing-annotations.md BOM sections) stays there and is linked from the entry, as it describes those topics' items |
| `library_usage` | query | The library parts a design uses | old section of that name |
| `add_purchased_item`, `edit_purchased_item`, `remove_purchased_item` | command | Purchased items of a design | old section of that name |
| `purchased_items` | query | Purchased items of a design | the same |
| `mount_frames`, `mount_preview` | query | Mount frames | old "Mount frames", "Systems on mount frames and grid boards edge to edge" |
| `build_mount_setup`, `build_mount_refresh`, `build_mount_dissolve`, `build_mount_remove` | command | Mount Component (table) | old "Mount Component" and its six follow-up sections |
| `build_mount_holes`, `build_mount_preview`, `build_mounts` | query | Mount Component (table) | the same |
| `build_mount_shaft` | command | Mount Component: a shaft into a hole | old section of that name with its two subsections |
| `build_mount_shaft_preview` | query | Mount Component: a shaft into a hole | the same (owners.tsv gives it the owner `build` with no section, as `map.py` did not read the heading `` `build_mount_shaft_preview` (query) ``; it is described only here) |

Every name above has exactly one table row in the reference (checked over
all topic files with the same rule as `model_reference`'s `row_lines`).
`build_mount_*` had no rows before; each has one now.

Names this topic does not own (they are not in `owners.tsv`, as agents
may not use them) that got a row here, so that a later phase does not
add another: `build_mount` and `build_mount_edit` (class remote; the
table of "Mount Component"), `link_update_preview` (file IO; "Update
Link's preview and Re-attach"). `update_link`, `links`, `link_check`,
`set_link_parts`, `link_parts`, `link_part_rows`, `replace_component` and
the library commands keep the one row each they had here.

## The old fragments

### Saving a component as a design
Kept: everything, in "Saving a component as a design". The frame of
`frame_to_frame` ("A Coordinate System to Coordinate System frame … is
fixed whole …, else only its references outside are (… below)") is
merged with the mitcad#3450 section into one bullet. Added a pointer to
the `profile` kind (sketch-projections.md) and to purchased items.
Dropped: the ticket numbers inside the text.

### Mount Component: a shaft into a hole (with `build_mount_shaft`, `build_mount_shaft_preview` (query))
Kept: all, in "Mount Component: a shaft into a hole", the fields as
bullets after a command and a query table. Moved: "The setup's refusal
of a round face" to "Mount setup" (the refusals list); "Replace Component
of a shaft-mounted component needs no mount setup…" to "Replace Component
of a Build part or a mounted component" (last bullet), with a link back.
Dropped: "Follow-up of Mount Component".

### A linked design's part frames and study keys of flexible occurrences
Kept: the part frames in "A whole design linked with its components"
(bullet "Mount frames ride on their parts"); the study keys in "Motion
study keys for a flexible occurrence"; the example there; code and tests
split between the two. "Not yet: an animated export … moves the
occurrences the root places, not the parts inside a flexible occurrence"
kept as a limit (first bullet of the study keys). Dropped: "Two gaps of
linked designs … that a mechanism needs" (the ticket's framing); "as
before" (three times: "its `mount` as before", "for a design linked before
… as before", "keeps every frame on its component, as before"), reworded
as the current rule ("for a link whose frames are on the linked
component"). "(the pneumatic cylinders of `tools/libraries/pneumatic-cylinders` are the first, docs/libraries.md)" kept as the path and the docs link
beside `cli.pneumatic_cylinders_library`.

### A part cut to length offers its length at every library version
Kept: all, in "Parts cut to length". "since the parts library 2.12.0" and
"offered no length, so Insert from Library inserted the part at its
design's length with no way to set it" reworded to the rule (the library
writes the option from 2.12.0 on; a version without it is read with it).
Dropped: the story of what happened before the change.

### A design with components cut to length offers its length too
Kept: all, in "Options of a linked tree" (bullet "Cut to length"),
including "the parts library has no design with components up to 2.13.0".
Dropped: "is now read as a single part's is since mitcad#4462" (now: "as
a single part has, Parts cut to length"); "read as before" → "read as
they are".

### One part of a library design inserted alone
Kept: in "Library designs of several parts": `library.part` offered by
Insert from Library (first bullet), each part's frames from `library_show`
(Mount frames bullet), Paste New of a part (own bullet), 3MF and the print
bed (Lists bullet); code and tests in that section's lists.

### Faces of a linked design followed when it is read again
Kept: all, merged with the face rules of mitcad#3643 in "Faces of a
linked design followed when it is read again": found by geometry, renamed,
gone and marked, left as they are, the tests. Dropped: the reported case
("GitHub mitcad/Mitcad#1055: a flange added to a sheet metal bracket …
every part joined to it moved") as history; the rule it illustrates (a
change may list faces in another order) is kept. "Now, whenever …" →
"Whenever …".

### Linked boards read again: the layers left out
Kept: all, in "Linked boards read again: the layers left out". The table
rows of `update_link` and `update_links` became prose (`layers_left_out`
is in `update_link`'s row of "Linked designs read again while open";
`update_links` has its row in assemblies.md); `set_board_options` keeps
its row here (another topic's name; manufacturing moves it).
`update_links`' `updated` (and `layers_left_out`, `messages`) is written in
the "The same reading" bullet of "Linked designs read again while open"
(the code: `core/model-api/src/components.rs:1314-1318`); assemblies.md's
`update_links` row still says `messages` only, which that topic's rewrite
settles. Dropped: "still" in "`Document::update_links` still gives the
lines alone" (kept without "still" in "Linked designs read again while
open").

### Save as Component: a Move/Copy frame's own references stay parametric
Kept: all, in the `frame_to_frame` bullet of "Saving a component as a
design"; code and test at the end of that section. Dropped: "Follow-up
of …" and "as before" (the frame fixed whole).

### A mount frame of a one-component link that comes back whole
Kept: all, in "Mount frames" › "A one-component link that comes back
whole"; the link to assemblies.md's joint directions moved to the end of
the last bullet. Dropped: "Follow-up of …"; the ticket number after "comes back whole".

### Geometry links between components in the timeline
Kept: all, verbatim but for the ticket number, in the section of the same
name.

### A new linked subassembly starts Flexible
Kept: all, in "A whole design linked with its components" › "A new linked
subassembly starts Flexible". "rigid as before" → "rigid"; "The answer of
`insert_component` is unchanged" → "does not say it".

### Linked faces followed by their names in the design, Update Link's preview and Re-attach
Kept: the record and the name rules in "Faces of a linked design followed
when it is read again" (bullets "records where it comes from", "by its
names first", "then by its geometry", "gone, with a proposal", "links
without a record"); `hold_if_breaking`, `broken`, `held` and
`link_update_preview` in "Update Link's preview and Re-attach" (the query
in a row) and in `update_link`'s row; `reattach_proposal` and
`reattach_feature` as rows there (an example added); "Unchanged: …" as a
sentence ("Following the faces changes nothing else: …"); the `mitcad-cli
run` note (`--query`, `--answers`, `--keep-links`) in "Linked designs read
again while open"; code and tests split between the two sections.
Dropped: the reported case (GitHub issue: a linked board whose width
changed broke every drawing dimension …) as history; "as before" (twice).
"Links saved before" → "Links without a record".

### The items of linked documents in the import report
Kept: all, in the section of the same name. "now list" → "list";
"still counts" → "counts".

### Skeletons with bodies linked whole: names, ids, sketches
Kept: names and ids in "Names and ids of a linked design's bodies";
sketches and construction geometry, the refusals and what is not brought
in "Sketches and construction geometry of linked designs"; tests split.
Dropped: "GitHub mitcad/Mitcad#1313: a skeleton of named surfaces linked
whole" (the report); "chosen parts and envelopes are as before" (the rule
for them is in their own sections); the "Unchanged: …" list became "Not
brought: …".

### A plain link that starts to bring a skeleton's sketches
Kept: all, in "Sketches and construction geometry of linked designs"
(paragraphs "A plain link that starts to show sketches" and "A file that
cannot be read"). Merged with mitcad#3920's unchanged-file rule (one
paragraph: read "also when its file did not change"). Dropped: "Follow-up
of …", "now comes in flat", "as the whole design's read now records
them" → "as the whole design's read records them", "is read as before".

### Old plain links and chosen parts linked whole again take a skeleton's sketches
Kept: the unchanged file (in the plain-link paragraph), `set_link_parts`
without `parts` (paragraph "Chosen parts linked whole again"), the lines
for a file that is not a design or cannot be built and the agents' detail
(paragraph "A file that cannot be read"). Dropped: "a link made before
mitcad#3800 of a design that showed them already (GitHub #1313)" (the
history of why), "Follow-up of …".

### Chosen parts of a design linked in a preset
Kept: the insert in a preset and its bullets in "Linked parts of a design"
› "Chosen parts in a preset" (now visible to agents: its text has no
table of names they may not use); `link_part_rows` with the Choose Parts…
dialog and its logs in "The rows of chosen parts" (left out for agents,
as before the rewrite, by its table); "Ids stay" moved to "Names and ids
of a linked design's bodies"; "The `link_parts` query gives … `config`"
into `link_parts`' row. Dropped: "as before" ("a part gone keeps what the
link has, as before", "links chosen parts as before (a plain link)" → "as
a plain link"), "no longer allows" → "does not allow".

### Systems on mount frames and grid boards edge to edge
Kept: systems in "Mount frames" › "Systems" (and the refusal in the
placement's refusals, `system`/`systems` in `mount_frames`' and
`mount_preview`'s rows); edge to edge in "Edge to edge" (`edge` also in
`mount_preview`'s row); origins in "Origins of inserted components" (and
a pointer from "Library parts"); a foot's cells, `zones` and several
cells in "A foot's cells and the grid's zones" (`zones` also in
`mount_preview`'s row); the draft's picture (`community_projects`,
`project_picture`, another topic's names) in "A draft's picture in Browse
Components"; code and tests at the end of "A foot's cells and the grid's
zones". Dropped: "as before" (four times: the pitch and footprint rule,
"Anywhere else the placement is as before", "a design file's shown, as
before", "the click as before"), reworded as the rule; "Nothing new in
the model" (the several-cells paragraph).

### Replace Component with a STEP, IGES or board file
Kept: all, in "Replace Component": the paths and `structure` in the row,
the STEP or IGES and board rules as sub-bullets of "The replacement", the
same-kind names in "All occurrences", the refusals in "Refused", code and
tests at the end. Dropped: "`link` of a design file or library part still
defaults to true" (the default is in the row).

### Library textures: CC0 texture sets fetched for library looks
Kept: all, in "Library textures". Added the pointer to
`remove_unused_resources`. Dropped: "Older versions open the design with
a warning" → "A version of MitCad that does not know the field opens the
design with a warning"; "(the woods and panels of mitcad#2186)" → "(the
woods and panels)"; "(mitcad#5142, GitHub …)" and "(mitcad#5143)".

### Lines of linked designs read again in an edit
Kept: all, in the section of the same name. Dropped: "Those lines were
dropped before; now every command's answer gives them" → "Every command's
answer gives them"; "The undo step is unchanged" → "The undo step is the
edit's own"; "its options' `error` as before" → "sets its options'
`error`".

### A design without components linked in a row keeps its sketches
Kept: all, in "Sketches and construction geometry of linked designs"
(third case of the list, "Read again in place", "Not brought"). Dropped:
the history framing ("A design file without components linked with `config`
… lost it when linked in a row"), "Follow-up of …", "now links", "as
before" (twice), "an unchanged file of a link made before this change (it
takes its sketches when its file, row or values change)" (the rule for
such links, taking them when the design shows one, is kept in "A plain
link that starts to show sketches").

### Rivet nuts: library parts and the Hole's Rivet Nut
Kept: all, in "Component libraries" › "Rivet nuts"; the pointer to Mount
Component's kind now links "Hole kinds and hardware".

### The rows of chosen parts read once
Kept: all, in "The rows of chosen parts" (paragraph "Each row read once",
the dialog's reads, code and tests). Dropped: "keeps its parameters and
its answer; what changes is how often it reads the design" (history);
"as before" (twice).

### Mount Component
Kept: the introduction and the command and query table (new) in "Mount
Component"; the mount setup in "Mount setup"; `build_mount` in
"Mounting"; `hole` and `hardware` in "Hole kinds and hardware"; editing,
`build_mounts` out of date and `build_mount_refresh`, `build_remove` in
"Editing and keeping a mount up to date"; the Cut List and `part_info` in
"Mounting"; Replace (Build-aware) in "Replace Component of a Build part or
a mounted component"; code and tests at the end of "Mount Component".
Dropped: "(K6)" (a plan item's name).

### Mount Component: Rivet nut holes
Kept: all, in "Hole kinds and hardware" (bullet "Rivet nuts" with five
sub-bullets; the preview's fields also in `build_mount_preview`'s row).

### Mount Component: slot nut, set edit, Replace set up later
Kept: the slot nut in "Hole kinds and hardware"; the set edit in "Editing
and keeping a mount up to date"; `repeat` in the record in "Mounting";
`mount_setup` in "Replace Component of a Build part or a mounted
component" (and in `replace_component`'s row); "A mount done again …
first moves its joint, points and holes after the component's own
features" in "Editing and keeping a mount up to date"; holes out of date
in "Editing and keeping a mount up to date". Dropped: "Follow-up of
'Mount Component' above"; "as before" (twice); "its Rectangular Pattern
… sends `pattern` since then" → the application's Rectangular Pattern
named with the `pattern` field.

### Mount Component: slots, hidden frames, the preview's move
Kept: slots and hidden frames in "Mount setup" (and `slot` in
`build_mount_holes`' row); the preview of a component without its setup
and the move in "The preview" (`build_mount`'s refusal of `setup` in
"Mounting"); sizes, the first wall and the screws' rows in "Hole kinds and
hardware"; `crossings` in "The preview"; the first wall of an edited mount
in "Hole kinds and hardware"; `copy: true` in "Mounting"; editing from the
features (`occurrence`, `joint`, `adds`) in "The mounts listed"; the
preview of a mounted component in "The preview"; null fields of
`build_mount_edit` in its row and "Editing and keeping a mount up to
date". Dropped: the history of the first wall ("a tube whose inner faces
pointed into its material had its first leaving at the far wall, and the
hole went through both walls") → the rule "whatever the faces'
orientation (a tube's inner faces pointing into its material too)"; "as
before" (twice).

### Mount Component: a mount dissolved
Kept: `build_mount_dissolve` and `build_mount_remove` in "A mount
dissolved or removed" (and their rows); `hardware`, `set`, `setup`,
`component_features`, `copied` of `build_mounts` in "The mounts listed".
Dropped: "Additions to Mount Component"; "no longer lists it" → "does not
list it".

### Mount Component: patterns, the features of a mount
Kept: the pattern in "Editing and keeping a mount up to date"; `joint`,
`features`, `set` of `build_mounts` in "The mounts listed"; the `feature`
query's `index` at the end of "The mounts listed"; code and tests at the
end of "Mount Component".

### Mount Component: the preview of a repeat
Kept: all, in "The preview" (bullet "A repeat" and the example).

### Component libraries
Kept: all, in "Component libraries" (with a sentence added on the
resolver's `build_parts`, which the slot nut section described).

### Configuration tables
Kept: all. Dropped: "A design written before mitcad#798, whose table has
`selectors`" → "A design file whose table has `selectors`".

### Library parts
Kept: all, in "Library parts" (the insert, the record, versions,
materials, updates, `diff`); `library_parts` and `installed_libraries`
as rows of a three-column table; `parts_list` moved to "The parts list".
Added: links to the several-parts, options and BUILD source rules.

### Materials of inserted components
Kept: all, in "Materials of inserted components". Dropped: "Designs saved
before (mitcad#1923)" → "Links without the materials"; "never a silent
steel (mitcad#1817)" kept without the number.

### Library commands
Kept: all; the section stays left out for agents. `library_add`'s `place`
(from "Library Manager and the Community library") merged into its row;
`library_list`'s `removed` (from "Removed sources …") merged into its
row; `library_show`'s `parts` and `non_printable`, `library_check`'s
mount `diameter`, systems, parts and suppliers, and `sources` of
`library_search` and `library_build_candidates` merged into their rows
from the other fragments. Dropped: "(200 MB before mitcad#4270)",
"since mitcad#4070" (twice: the community index refused as
`not_a_project`, and `library_search` without `libraries`: the answer's
fields are listed, `libraries` not among them, as `core/vcs/src/library/api.rs`
answers).

### Removed sources and one clone per repository
Kept: all. "(an older MitCad cloned each form of the URL apart)" →
"(one clone per form of the URL, as an older MitCad made them)", which is
the case the rule handles.

### Standards and suppliers of library rows
Kept: all. "A library without them answers as before" → "answers without
these fields"; "is named by its component's `standard` as before" →
"is named by its component's `standard`"; the `region` refusal of
`library_check` merged from "Suppliers' shops …".

### Suppliers' shops and product links
Kept: all; the section stays left out for agents.

### The library parts a design uses
Kept: all, now a subsection of "Component libraries"; its table has a
Fields column ("none").

### Mount frames
Kept: all, in "Mount frames". The frame's `diameter` (from "Mount
Component") and `height` of a shaft frame (from the screws' rows) added
to the field list. "(in the file too, `[3, 2]`, as before)" → "(in the
file too, `[3, 2]`)". The classes paragraph gained the conditions of
core.md's "Classes of commands and queries" (library and no `path`,
`base`, `copy_into_project` or `parts`), which core.md keeps.

### Linked designs read again while open
Kept: all; the section stays left out for agents (its table names only
file IO names). `update_link`'s row gained `hold_if_breaking`,
`layers_left_out`, `broken` and `held` from the other fragments
(`core/model-api/src/components.rs:1406-1407` answers all of them).

### Linked designs from outside the project
Kept: all; left out for agents as before the rewrite.

### Convert to Features
Kept: all. Added the refusal of a part of a design of several parts and
the purchased items (both from their sections). "cuts its stock as
before" → "as before the conversion" (the stock of the part, not a
change of MitCad).

### Linked parts of a design
Kept: all; "Body ids stay" moved to "Names and ids of a linked design's
bodies"; "A design file without `parts` links the whole design, so designs
saved before do not change" → "A design file without `parts` links the
whole design". Dropped: "(as before)" of the whole design.

### A whole design linked with its components
Kept: all. Options, Choose Linked Parts and Show as Envelope became
subsections ("Options of a linked tree", "Choose Linked Parts and Show as
Envelope of a linked tree"); "More read-only relationships" moved up
beside the joints. Dropped: "(mitcad#4254, in commands.md)" → a link to
assemblies.md's section; "(decision 11)" (a reference to a planning
document); "every link saved before" → "links saved with the flat form";
"read in the options since mitcad#3958" → "read in the options".

### Edit in Place
Kept: all; the section keeps `<!-- mcp: internal -->`. The lock rules
that only the tests' description named (held for the mode, released,
refused while another user holds it, handed over at the idle time, Save
Source refused) are written in the last bullet as behaviour too.
`finish_edit_in_place`'s `discard` and `keep_pending` (from the Finish
bullet) added to its row. Dropped: "since mitcad#3657" (the sub-assembly
edited through its design).

### Replace Component
Kept: all, merged with the STEP, IGES and board fragment; `mount_setup`,
`mount_setup_needed` and `warnings` added to the row from the Mount
Component fragments.

### Library Manager and the Community library
Kept: all. `library_add`'s row moved into "Library commands" (one row per
name). Dropped: "(the service's mitcad-cloud#89 …)" twice; "the answer
rules of 'MitCad Cloud' above" → a link to documents.md's section.

### Purchased items of a design
Kept: all. Dropped: "Links saved before their components kept the rows
(mitcad#2950)" → "Links without the rows"; "linked as one base feature
now" → "linked as one base feature"; "they no longer follow" → "they do
not follow"; "a link saved before mitcad#2209" → "a link saved in the flat
form".

### Library designs of several parts
Kept: all, with the mitcad#2947 fragment. Dropped: "as before" (a copy
takes the whole design).

## Contradictions decided by the code

1. **`build_mount_edit`'s fields.** "Mount Component" said "another field
   is refused"; later fragments added `repeat`, `pattern` and null values;
   the shaft section said a shaft mount takes `hole` and `flip`. The code
   (`MountEditCommand`, `core/model-api/src/build.rs:118-148`,
   `deny_unknown_fields`) takes `component`, `at`, `across`, `rotate`,
   `flip`, `side`, `face`, `holes`, `hole`, `hardware`, `repeat` and
   `pattern`; `shaft`, `depth`, `joint`, `angle` and `clearance` are not
   fields of it, so a shaft mount's other fields go through
   `build_mount_shaft` again. Written so in its row.
2. **`build_mounts`' `features` and `adds`.** One fragment listed
   `features` (points and holes), another `adds` (points, holes and
   hardware). The code gives both (`mounts_json`,
   `core/model-api/src/build.rs:283-291`: `features` the `adds` that are
   features). Both are listed in "The mounts listed".
3. **`update_link`'s answer.** "Linked designs read again while open" gave
   `updated` and `messages`; two later fragments added `layers_left_out`,
   `broken` and `held`. The code answers all five
   (`core/model-api/src/components.rs:1406-1407`). One row.
4. **`library_search`'s `libraries`.** The row named `libraries` as a
   field and ended with "No `libraries` since mitcad#4070". The code takes
   `libraries` as a field (`core/vcs/src/library/api.rs:742`) and answers
   `components`, `hidden`, `left_out`, `clones` (`api.rs:1022-1023`): the
   sentence was about the answer; the row lists the answer's fields.
5. **The size limit of `library_fetch`.** "larger than 500 MB (200 MB
   before …)": `MAX_LIBRARY_SIZE` is 500 MB
   (`core/vcs/src/library/mod.rs:91`).
6. **A study's animated export.** One fragment said playing a study and
   "the `study_placements` of an animated export" drive a flexible
   occurrence's own position; the same fragment said an animated export
   moves only the occurrences the root places. Both hold:
   `Document::study_placements` drives the flexible values
   (`core/model/src/document/motion.rs:931-934`) but answers the
   occurrences' placements in their parents (`result.placements`), so the
   export does not move the parts inside a flexible occurrence. Both kept,
   in one bullet.
7. **`build_mount_preview`'s `crossings`.** A fragment said holes give
   `crossings` "with `first_wall`"; the plan's JSON always has the field
   (`plan_json`, `core/model-build/src/mount.rs:3382`). Written as "with
   `first_wall`, each hole gives `crossings`" in the prose and listed
   among the hole's fields in the row.
8. **`build_mount_refresh`'s answer.** No fragment gave it; the code
   answers `{"component"}` (`core/model-api/src/build.rs:851-855`).
9. **The line of a link with `references` whose file holds no design.**
   One fragment gave `<component>: its linked bodies, sketches and
   construction geometry could not be read (<why>); …`, a later one `…: its
   file is not a design that can be read, so …`, the reason in the line's
   detail. The code writes the later words
   (`core/model/src/document/link_updates.rs:770-785`); only those are
   kept.
10. **`build_mount_shaft`'s undo step.** No fragment named it but the edit
    (`Edit <name>`); the code labels a new shaft mount `Mount <name>`
    (`core/model-build/src/mount_shaft.rs:262-270`).
11. **`parts_list`'s `group_identical` in the answer.** No fragment gave
    it; the code answers it (`core/model-api/src/libraries.rs:516, 627`).

## Visibility for agents

Sections left out of `model_reference` for agents (an internal marker,
or tables that name only names agents may not use) before and after:
"Linked designs read again while open", "Linked boards read again",
"Linked designs from outside the project", "Edit in Place", "Replace
Component", "Library commands", "Removed sources …", "Suppliers' shops
…", "Library Manager …" — the same. "Chosen parts of a design linked in a
preset" was left out as a whole; its insert rules ("Chosen parts in a
preset") are shown now, its `link_part_rows` part ("The rows of chosen
parts") is left out. The STEP, IGES and board replacements, shown before
in a section of their own, are now in "Replace Component", which agents
do not see (`replace_component` is file IO with a path). "Update Link's
preview and Re-attach" is shown (its tables name `reattach_*`), with
`hold_if_breaking` and `link_update_preview`, which agents cannot run; it
was shown before as part of the mitcad#3643 section too.

## Left for other topics

- "A draft's picture in Browse Components" (`community_projects`,
  `project_picture`: the MitCad Cloud community) belongs with the
  documents topic's MitCad Cloud sections; it stays here as a section of
  its own until that topic takes it.
- "Motion study keys for a flexible occurrence" and the `set_board_options`
  row are other topics' names (assemblies, manufacturing); they stay here
  as sections of their own for those topics to merge.
