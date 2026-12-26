<!-- SPDX-License-Identifier: MIT -->
# Assemblies topic: contradictions and completeness check

The rewrite of `core/model-api/src/reference/assemblies.md` into one entry per
command, query and feature type, current behaviour only (mitcad#5303). The old
text is the topic file as `move.py` wrote it (the parent of this rewrite's
commit). The work was split into six subject groups; each group's old
sections were read whole and checked sentence by sentence against the new text.

- **Contradictions:** where old fragments disagreed, the code decided (the
  command's schema, the implementation, its tests); each case names the
  fragments, what the code does (file:line) and what the new text says.
- **Completeness:** per old section, where its facts went, and every fact not
  carried over with its reason (`history`, `ticket number only`, `fixed bug, no
  rule`, `duplicate of …`).
- **Rows of this topic's names in other topic files** (`parameters.md`,
  `linked-designs.md`, `core.md`) are merged into the entries here and replaced
  there by a link (group A1's decisions).

## Contradictions decided by the code

### Group A1: Components and occurrences, inserting designs, folders and order, assembly cuts

#### 1. A design linked with options, of one component's shape

- **Name:** `insert_component`.
- **Fragments:** A design of one component inserted as that component
  (mitcad#2429), "Which designs": a design with root content or two
  components "keeps its root as before, and so do chosen parts (`parts`)
  and a design linked with options". The same section, "What comes in":
  "Chosen parts of such a link keep their paths from the design's root
  (`Component1:1/Key:1`; choosing `Component1:1` chooses all of it) and
  prune what is below Component1".
- **Code:** `core/model/src/document/link_tree_options.rs:423-428`
  (`insert_tree_with_options`, the insert of a design file with
  `parameters` or `config`): `let single = if chosen.is_some() { None }
  else { single_component(configured) }`, so a design linked with options
  or in a row comes in as its one component unless parts are chosen;
  `core/model/src/document/library_parts.rs:294-296` (`library_tree`)
  likewise for a library's component. The plain insert,
  `core/model/src/document/components.rs:1767-1772`: `options.parts
  .is_none().then(|| single_component(&source))`, so chosen parts given
  with the insert keep the root. A link that came in as its one component
  keeps standing for it when its parts are chosen afterwards:
  `core/model/src/document/link_parts.rs:1028-1038` ("the parts' paths are
  from its root", `top_now`).
- **New text:** chosen parts given with the insert keep the root; a design
  linked with options or in a row, and a library's component, of that
  shape come in as their one component too; parts chosen afterwards
  (`set_link_parts`) for such a link keep their paths from the design's
  root.

#### 2. When `insert_component` answers `moves`, `refused`, `reused`

- **Fragments:** Component commands and queries, `insert_component` row:
  "with `parameters` also `moves` and `refused`". parameters.md, Options
  of inserted components: `parameters`, "with `path` also `config` (a row;
  alone it is `parameters: {}`)", result "as without, plus `moves` and
  `refused`"; second row: `reused`.
- **Code:** `core/model-api/src/mounts.rs:189-205` (`inserted_json`): the
  three are given when `doc.component_options(component)` is some, that
  is for a component inserted with `parameters` or `config`.
- **New text:** "for a component with options (`parameters` or `config`)
  also `moves`, `refused` and `reused`".

#### 3. Result of the folder commands

- **Names:** `rename_occurrence_folder`, `rename_body_folder` (and
  `set_occurrence_folder`).
- **Fragments:** Folders of a component's occurrences (mitcad#2103): the
  table's third column is "Effect"; `set_occurrence_folder` gives "result
  `folder`", the two renames give no result.
- **Code:** `core/model-api/src/components.rs:1422-1444`: all three answer
  `{"folder": …}`: the occurrence's folder after the command (or null), the
  new name trimmed for the renames; the MCP schemas
  (`core/mcp/src/schemas/assembly.rs:311, 321`) say "Result: folder."
- **New text:** a `| Command | Fields | Result |` table; each row's result
  starts with `folder`.

#### 4. `update_links` row turned into prose

- **Name:** `update_links` (not of this file's groups; its rows are in
  linked-designs.md, "Linked boards read again: the layers left out" and
  "Linked designs read again while open").
- **Fragments:** Component commands and queries row: `base` (optional),
  result `messages`.
- **Code:** `core/model-api/src/components.rs:1314-1319`: answers
  `updated`, `messages`, `layers_left_out`.
- **New text:** prose in Inserting a design file ("Reading links again"),
  `base` and `messages`, with a link to linked-designs.md for its entry;
  no row.

#### 5. `set_occurrence_flexible` and `reparent_occurrence` rows

- Not this group's (groups C and A2 merge them). The old rows are dropped
  from the table; the Elsewhere bullet of Components and occurrences keeps
  `set_occurrence_flexible`'s description and links both.

#### 6. Facts added from the code (no fragment disagreed)

- `insert_component`: `show_origins` and the `library` object's fields
  (`core/model-api/src/components.rs:349-390`,
  `core/mcp/src/schemas/assembly.rs:342-377`); the refusals
  (`core/model-api/src/components.rs:1194-1209, 1232-1240`;
  `core/model/src/document/components.rs:1719-1725`); `parts` with
  `"link": false` copies those parts (`core/model/src/document/components.rs:1760-1763`,
  solid-features.md, Copy and Paste of bodies between designs); the class
  and the MCP form (`core/model-api/src/classes.rs:1526-1528, 1532-1549`);
  reuse not for chosen parts (`link_tree_options.rs:395-397`).
- `set_occurrence_transform` refusals and rigid-group mates
  (`core/model/src/document/components.rs:234-275, 1150-1176`).
- `activate_component` refusals and "Saving stores the component active
  then" (`components.rs:120-152, 949-975`).
- `rename_component` name checks and formula replacement
  (`components.rs:981-1012, 305-315`).
- `set_occurrence_visible` refusals (`core/model-api/src/components.rs:1124-1140`).
- `instances`: `machined_from`, `bbox` as `min`/`max`
  (`core/model-api/src/components.rs:2020-2043`).
- `components`: `visible_when`, `dependencies`, `warnings`
  (`core/model-api/src/components.rs:2192-2200`, as core.md's Bindings
  says).
- Folder and order refusal texts (`core/model-commands/src/document/occurrence_folders.rs`,
  `occurrence_order.rs`).
- `delete_occurrence` refuses a Pattern at Points copy
  (`components.rs:1532-1537`); a copy of a flexible occurrence is flexible
  (`components.rs:1284-1290`).
- `component_from_bodies` is named `ComponentFromBodies<n>`
  (`core/model/src/features/occurrence.rs:42`).

#### Rows merged from other topic files

- `core/model-api/src/reference/parameters.md`, section "Options of
  inserted components" (old lines 990-1010): the two `insert_component`
  rows (`parameters`, `config`; results `moves`, `refused`, `reused` with
  its rule) went into the `insert_component` row and the bullet
  **`reused`**; the `components` row (`per_occurrence`, `variants`) went
  into the `components` row and "Options of inserted components in the
  components query". Link: `parameters.md#options-of-inserted-components`.
- `parameters.md` line 134 (section "Which components have options"):
  `has_options` went into the `components` row and the same subsection,
  linked to `parameters.md#which-components-have-options-mitcad2865` for
  the rest of that section.
- `core/model-api/src/reference/linked-designs.md` line ~2989 (section
  "Linked parts of a design"): `insert_component` `parts` (`occurrences`:
  paths, `bodies`: uids) and result `parts` went into the row. Link:
  `linked-designs.md#linked-parts-of-a-design-mitcad2130`.
- `core/model-api/src/reference/core.md` line ~2934 (section "Bindings:
  values from expressions"): `set_occurrence_visible` `expression` (a
  condition: shown while it holds), undo step `Show Board:1 When`, went
  into the row and the bullet **Showing and hiding**. Link:
  `core.md#bindings-values-from-expressions`.

### Group A2: Moving features and occurrences, body transfers, datums and patterns, Find Repeated Parts, Pocket Insert

#### move_to_component: `source_occurrence`

- Fragments: "Moving features into components" (table: "optional
  `source_occurrence` … below"); "Choosing an existing or new
  destination": "`source_occurrence` may be omitted when there is exactly
  one placement of the source. Both source and target … must have one
  placement in the whole design". The MCP schema
  (`core/mcp/src/schemas/assembly.rs:428`) says "Where the bodies are
  seen; default the first path to their component".
- Code: `core/model-commands/src/document/move_destination.rs:65-93`
  (`move_context`): the source must have exactly one path (`… must have
  exactly one occurrence in the design to move features; shared or
  unplaced components are not supported`); a given `source_occurrence`
  must equal it (`occurrence <path> is not the placement of <component>`).
  `core/model-api/src/move_features.rs:185-188`: the command refuses
  `source_occurrence` without `destination` (`source_occurrence requires
  an explicit destination`); the query only uses it in the destination
  checks (`move_features.rs:278-286`).
- New text: the row says "only with `destination`: the source's
  occurrence path from the root, checked against its one placement"; the
  destination bullets say it may be left out as the source has its one
  placement, and given must be that placement, with both messages; the
  field refusals list "`source_occurrence` without `destination`". (The
  schema's "first path" wording is equivalent when exactly one path
  exists; the schema is not mine to edit.)

#### move_to_component: field combinations (additions from code, no contradiction)

- Old text: "Top-level `name` and `names` cannot be combined with
  `destination`".
- Code: `core/model-api/src/move_features.rs:166-171` (`give the new name
  in destination, not name or names`), `:190-195` (`give name or names,
  not both`), `:360-364` (`give either bodies and features, or groups,
  not both`).
- New text: the row and a "Refusals of the fields" bullet name all three
  with their messages.

#### set_hybrid_assembly: `allowed: false`

- Old text: only "`allowed` (default true)".
- Code: `core/mcp/src/schemas/assembly.rs:445-449` ("Allows … without
  asking again, or asks again"), `core/model-api/src/move_features.rs:72-75`
  (default true).
- New text: "`allowed` (default true; false asks again)".

#### reparent_occurrence: `moved` in the command's result

- Fragment: "Moving an occurrence to another parent", Several
  occurrences together: "The result adds `moved` (…)", read as only with
  `with`.
- Code: `core/model-api/src/components.rs:1336-1350`: the command always
  answers `moved` (every moved occurrence, the first one first).
- New text: `moved` is in the Result cell unconditionally; the several
  section says it lists them all.

#### reparent_occurrence: the command's `path_name` and the query's `contents`

- Old text: the query's `path_name` is `Root/Assembly:1/Part:1`; the
  command's `path_name` unspecified; `contents` "`components`, `bodies`,
  `features`" without saying what they hold.
- Code: command `components.rs:1348` uses `Assembly::path_name` (names
  below the root, `core/model/src/assembly.rs:1743` test
  `"Component1:1/Pin:1"`); query `components.rs:1713-1719` prefixes the
  root's name; `contents` `components.rs:1823-1824` are counts. A root
  path gives `occurrence` null, `path` "", `path_name`, `problems`,
  `destinations` [] (`components.rs:1732-1735`).
- New text: the command's `path_name` is "the names below the root";
  `contents`' `components`, `bodies`, `features` are "counts"; a bullet
  for the root's answer.

#### find_repeated_parts: `combines` in the result

- Fragments: the table row's Result lists `components` and `kept`; the
  Result bullet lists `combines` as well. The MCP schema description
  (`core/mcp/src/schemas/assembly.rs:281`) names components and kept.
- Code: `core/model-api/src/components.rs:846`: `{"components", "kept",
  "combines"}`.
- New text: the row's Result has `components`, `kept`, `combines`; the
  bullet keeps all three.

#### find_repeated_parts: `tolerance` refusal (addition from code)

- Code: `core/model/src/document/repeated_parts.rs:114-120` (default the
  join tolerance, else `REPEATED_PARTS_TOLERANCE` 0.01 mm, line 38; not
  greater than zero refused: `the tolerance must be greater than zero,
  got … mm`).
- New text: the message added to the `tolerance` bullet; agrees with the
  old default.

#### pocket_insert: `offset` default

- Old text: `angle` and `clearance` default to zero; `offset`'s default
  not stated.
- Code: `core/model/src/features/pocket_insert.rs:49-50` (`offset`
  optional), `:312` (`values.offset.unwrap_or(0.0)`).
- New text: "(default zero)" for `offset`.

### Group B: Joints

#### 1. `drive_joint` with `occurrence`: a value past the joint's limits

- Fragments: C's `### Flexible subassemblies (mitcad#1793)`, *Its own
  values* (old line ~650): "a motion driven for it (`drive_joint` with
  `occurrence`, held within the motion's limits)". `## Joints inside a
  library design (mitcad#2911)`, *Limits hold in a flexible occurrence*:
  "`drive_joint` with `occurrence` refuses a value past the joint's
  limits ... for every flexible occurrence".
- Code: `core/model/src/document/flexible.rs:137-158`
  (`drive_flexible_joint`): a value below `min - 1e-9` or above
  `max + 1e-9` returns `the position of {motion} is outside its limits`.
- New text (Joint commands and queries, `drive_joint` with `occurrence`;
  Joints in library designs): refused, for every flexible occurrence.
  C's prose "held within the motion's limits" should read "refused past
  the motion's limits" (told in the summary).

#### 2. `drive_joint` result fields

- Fragments: `### Commands and queries` row: `uid`, `parameters`, `state`,
  `values`. C's flexible row: `uid`, `occurrence`, `values`; "with contact
  sets, `contact` and `warnings`".
- Code: `core/model-api/src/joints.rs:507-546`: without `occurrence`
  `uid`, `parameters`, `state`, `values`, and `contact` + `warnings` when a
  contact set stopped it; with `occurrence` `uid`, `occurrence`,
  `parameters` (empty array), `values`, no `state`, and `contact` +
  `warnings` likewise. `contact` comes from `contact_json`
  (`core/model-api/src/motion.rs:294`, with `message` `stopped at
  contact: …` and `fraction`).
- New text: the one row lists both forms, `contact` and `warnings` for
  both.

#### 3. `joint_drag` / `drag_occurrence` result fields

- Fragments: `### Commands and queries` row of `joint_drag`:
  `placements`, `values`, `design`, `flexed`, `flexible_values`.
  `## Contact-checked drags ... (mitcad#3048)`: "Their answers have
  `reached`".
- Code: `core/model-api/src/joints.rs:1215-1290` (`dragged_json`): also
  `contact` (without `fraction`) and `reached`; `flexed` entries are
  `flexible`, `occurrence`, `name`, `transform`, and `within` when nested.
- New text: the `joint_drag` row lists all of them; `drag_occurrence`
  answers as `joint_drag`.

#### 4. `joint_dof` result: `held`

- Fragment: `### Commands and queries` row lists no `held`.
- Code: `core/model-api/src/joints.rs:948-949`: `"held":
  self.build_drag_refusal(uid)` (null when nothing holds it).
- New text: `held` added to the row. Likewise the `joints` query's `dof`
  units carry `held` (`joints.rs:1563-1571`) and `within`
  (`joints.rs:1574-1579`), and every joint row has `level` and `notices`
  (`add_feature_notices`, `core/model-api/src/lib.rs:5754`); added.

#### 5. `drag_occurrence` / `joint_drag` without `target` and `ray`

- Fragment: `## Joint drags that follow the pointer (mitcad#4053)`: "One
  of `target` and `ray` is given (`give target or ray, not both`; …)".
- Code: `core/model-api/src/joints.rs:258-265` (`drag_target`): neither
  gives `give target or ray`, both `give target or ray, not both`.
  `core/model/src/document/joints.rs:349-357`: points not finite give
  `the points must be finite`.
- New text (Joint drags, *What does not drag*): both refusals and the
  finite-points refusal.

#### 6. As-built slider line's frame

- Fragments: `## An as-built slider along a picked line (mitcad#3856)`:
  "the line's frame (`joints::direction_frame` …)". `## An as-built
  slider's line is straight (mitcad#3914)`: "The line's frame is now
  `joints::line_frame`".
- Code: `core/model/src/joints.rs:649-663` (`line_frame`: an edge that is
  not a line fails with the curved-edge message, else `direction_frame`).
- New text: `joints::line_frame`.

#### 7. Which patterns' copies stay in the solve

- Fragments: `### What recompute does`: "A copy that a pattern of
  components or Pattern at Points places". `## Joints keep a pattern's
  copies in line (mitcad#3594)`: "a Rectangular, Circular or Path Pattern,
  a Mirror of components or Pattern at Points".
- Code: `core/model/src/joints.rs:3517-3519` (`stays_in_solve`:
  `occurrence.grounded || occurrence.pattern.is_some()`: any pattern
  record of the occurrence).
- New text: the longer list (it names every feature that writes a
  pattern record).

#### 8. Ground's command name

- Fragment: `## Joints keep a pattern's copies in line (mitcad#3594)`:
  "Ground keeps an occurrence where it is from then on
  (`set_occurrence_grounded`)".
- Code: the command is `ground_occurrence`
  (`core/model-api/src/components.rs:316`, `classes.rs:122`);
  `set_occurrence_grounded` is the `Document` method
  (`core/model/src/document/components.rs:1072`).
- New text: "Ground (`ground_occurrence`)", so that no non-command name
  reads as a command.

#### 9. `drag_occurrence` of an occurrence a feature places: the message

- Fragment: `### Commands and queries`: "else refused (`capture the
  position instead`)".
- Code: `core/model/src/document/joints.rs:1038-1041`: `{name} is placed
  by {by} in the timeline; capture the position instead`.
- New text: the whole message (`Pin:1 is placed by Move1 in the timeline;
  capture the position instead`).

#### 10. Not a text contradiction, but a schema gap (unsure)

- The MCP schema of an origin (`core/mcp/src/schemas/joints.rs:81-96`,
  `"additionalProperties": false`) has no `direction`, while the API
  accepts it (`core/model-api/src/joints.rs:36-46`, `OriginInput::direction`)
  and every fragment documents it. The new text documents `direction` as
  the API takes it; the schema is not changed here (outside the brief).

#### 11. Contact-set link

- Fragment: `## Contact-checked drags ... (mitcad#3048)` linked
  `[Contact sets](README.md)`.
- New text: links `#motion-studies-and-contact-sets` (where this file
  describes contact sets), as the other joint fragments do.

### Group C: Assembly constraints, rigid groups, flexible subassemblies

#### 1. `rigid_group`: members of one chain, or at different levels

- Fragments: `## Joints` / `### Feature definitions` (old line 368-372):
  "two or more occurrences placed in the feature's component, or two or
  more parts of one Flexible placement in it (... all with the same chain
  of Flexible placements)". `Rigid groups across levels (mitcad#4012)`:
  members may lie at different levels; "The definition no longer asks for
  one level". (The MCP schema's `add_rigid_group` description,
  `core/mcp/src/schemas/joints.rs:219`, still says "those placed in it, or
  parts of one Flexible placement in it"; not edited, outside my files.)
- Code: `core/model/src/features/joint.rs:1870-1900` (`check`) has no
  same-chain check; `levels()` (1799-1809) and `across_levels()`
  (1813-1815) group members by chain; `joints.rs` `hold_levels` joins the
  levels.
- New text: members may lie at different levels (feature heading's
  `occurrences` bullet, `### Rigid groups across levels`). The schema
  description is worth updating by whoever owns `schemas/joints.rs`.

#### 2. `rigid_group`: what the definition check refuses

- Fragments: `Rigid groups across levels (mitcad#4012)`: "its check
  refuses only an empty member and a member listed twice". `### Feature
  definitions` (old 368, 378-382): two or more; `relative` one per member
  after the first. `Rigid Groups hold where they were made (mitcad#2946)`:
  a given `relative` must be "one per member after the first, rigid, or
  the feature fails".
- Code: `core/model/src/features/joint.rs:1871-1897`: fewer than two
  (`a rigid group has at least two occurrences`), an empty member (`a
  rigid group's member is a component placed in it`), a member listed
  twice (`occurrence {o} is listed more than once`), `relative` count (`the
  recorded placements do not match the occurrences: one for each
  occurrence after the first`), `relative` not finite or not rigid (`the
  recorded placements must be rotations and translations`).
- New text: the full list with the messages (`**Checks.**` under `### The
  rigid_group feature: rigid_group`).

#### 3. Rigid groups: `own` versus `joined_in_component` for the code that moves top-level occurrences

- Fragments: `Rigid groups on the parts of Flexible placements
  (mitcad#4009)`: `own` gives the occurrences of a group of the
  component's own occurrences, "None for the others, which the code that
  moves or grounds a component's top-level occurrences leaves out: Move to
  Component's rigid group offer, the carriages that follow, the solver
  bodies of an extrusion's joint motion". `Rigid groups across levels
  (mitcad#4012)` and `... act as one (mitcad#4036)`: that code takes
  `joined_in_component`; Move to Component's offer takes each member by
  the first of its path (`Document::rigid_group_of`).
- Code: `RigidGroupDef::own` (`joint.rs:1783`) has no caller outside its
  definition (grep `\.own()` finds only an unrelated type in
  `document/discard_history.rs`). `joined_in_component()` is called by
  `document/components.rs:182` (`held_group_mates`),
  `document/flexible_default.rs:77`, `document/link_tree.rs:331`,
  `build/follow.rs:128`, `features/extrude_scope.rs:782`,
  `joints.rs:2315`.
- New text: `own` is described as the helper it is (None when a member
  is longer); the joining/grounding code, the carriages that follow and
  the extrusion's solver bodies take `joined_in_component`; Move to
  Component's offer takes each member by the first of its path.

#### 4. `center` row: `b` and `b2` across each other

- Fragments: `## Assembly constraints` type table (old 1007) and `Center
  between two faces, held parallel (mitcad#3495)` (1494-1497): b and b2
  are "two parallel planar faces"; 3495's refusal list (1528-1529) and
  `Center between faces across each other (mitcad#4256)`: across each
  other is allowed; 4256 says such a pair "was refused (`the two faces of
  a center are not parallel`)".
- Code: `core/model/src/constraints.rs:385-408` (`center_spec`): faces
  along each other take the middle (refused when in one plane, at `b2`);
  faces across each other take `bisector` (268-298). The message `the two
  faces of a center are not parallel` remains only for `bisector`
  returning None (`det <= 1e-12`, line 273), which the `along` test
  (343, 1e-6) leaves practically unreachable.
- New text: across each other is held on the halving plane (table row
  and `**Faces across each other.**` under `### Center rows`); that
  message is not listed as a refusal.

#### 5. Constraint row fields per type (clarification)

- Fragments: `## Assembly constraints` (old 981-991): "per type `offset`
  (a length), `angle`, `flip`, `limits`, `lock_rotation`, and for a
  center `a2` and `b2` ... and `parallel`"; only one refusal message
  quoted.
- Code: `core/model/src/features/constraint_set.rs:174-210`
  (`check_fields`): `offset` align and insert only; `angle` angle rows
  and inserts with `lock_rotation`; `limits` align and angle only;
  `return_on_release` refused; `flip` refused for `center` and
  `insert_axis`; `a2`/`b2`/`parallel` center only; `lock_rotation` insert
  and insert_axis (`is_insert`, 64-66). `check` (286-324): `a2` on `a`'s
  occurrence, `b2` on `b`'s; both sides own geometry refused.
  `check_values` (212-241): the value messages.
- New text: the per-type list and the messages (`### The constraint_set
  feature: constraint_set`, `**Values.**`).

#### 6. `constraint_row` `measures.offset` (clarification)

- Fragment: `## Assembly constraints` row (old 1049): "`offset` a's origin
  above b's plane or a points' distance".
- Code: `core/model/src/constraints.rs:762-766`: `offset` when b is a
  plane or a circle (along b's z), else two points' distance.
- New text: "a's origin above b's plane or circle, or two points'
  distance".

#### 7. `set_occurrence_flexible` (clarification)

- Fragments: old 145 (A1's table) and `Flexible subassemblies
  (mitcad#1793)` row and bullets: result `flexible`, undo step, "Made
  rigid again, the occurrence drops them" (its values); "an occurrence
  inside a linked design is flexible only as that design has it".
- Code: `core/model/src/document/flexible.rs:54-92`: rigid again drops
  "its own joint values and kept placements"; `editable(occurrence.parent)`
  (72) refuses an occurrence inside a linked design; no undo step when
  nothing changes (68-70); `core/model-api/src/components.rs:490-494,
  1414-1420`: `flexible` default true, result `{"flexible": …}`.
- New text: one row merged from both; rigid again drops the values and
  the free parts' kept placements; refused inside a linked design.

#### 8. `joints` query `constraints` rows (clarification)

- Fragment: `## Assembly constraints` `joints` row (old 1048): row fields
  without `a2`/`b2`.
- Code: `core/model-api/src/joints.rs:1505-1509` (`constraint_json`):
  `a2` and `b2` are given when the row has them.
- New text: prose under `### Constraint set commands and queries` names
  them; the `joints` row itself is group B's.

### Group D: Assembly poses and positions, motion studies and contact sets, motion links, exploded views

#### 1. `add_contact_set`: the default name

- Old "Motion studies and contact sets" (command table): `name` (`Contact<n>`).
- MCP schema `core/mcp/src/schemas/joints.rs:387`: "default the next Contact Set <n>".
- Code: `core/model/src/document/motion.rs:536-539`, `free_name("Contact", …)` gives `Contact1`, `Contact2`, … (no space, no "Set").
- New text: `Contact<n>` when left out. The schema's description is wrong (outside this task; worth a follow-up fix in `joints.rs`).

#### 2. `add_motion_study`: the default `steps`

- Old "Motion studies and contact sets": default 100.
- MCP schema `core/mcp/src/schemas/joints.rs:326`: "default the standard count" (no number).
- Code: `core/model/src/motion.rs:32` `DEFAULT_STEPS = 100`, used at `core/model-api/src/motion.rs:202`.
- New text: default 100 (agrees with the old text; recorded because the schema gives no number).

#### 3. `play_study`: the result

- Old "Motion studies and contact sets" (command table): `values`, `flexible`, `fraction`, `contact`.
- MCP schema `core/mcp/src/schemas/joints.rs:376`: "the joints' values, study, step; contact when a contact set stopped it".
- Code: `core/model-api/src/motion.rs:257-262` adds `study` and `step` to `outcome_json` (`motion.rs:520-533`), which gives `values` and `fraction` always, `flexible` only when keys for flexible occurrences were played, `contact` only when a contact stopped the motion.
- New text: `values`, `flexible` (when present), `fraction`, `contact` (when stopped), `study`, `step`.

#### 4. Positions: "Each command's answer is the Position"

- Old "Positions of an assembly": "Each command's answer is the Position: `id`, `name`, `joints` …", while the same section gives `delete_assembly_position` the answer `deleted` and `users`, and says nothing of `set_projection_position`'s.
- MCP schema `core/mcp/src/schemas/assembly_positions.rs`: `set_projection_position` "Result: sketch, projection, position, warnings"; `delete_assembly_position` "Result: deleted (its id), users".
- Code: `core/model-api/src/assembly_positions.rs:134-138` (`deleted`, `users`) and `:144-156` (`sketch`, `projection`, `position`, `warnings`); capture, recapture, rename and show give the Position (`:122-143`).
- New text: the Position for capture, recapture, rename and show; `deleted`, `users` for delete; `sketch`, `projection`, `position`, `warnings` for `set_projection_position`.

### Group E: Assembly paths, interference checks, Flex items, gravity, hanging cables

#### 1. Interference check: a kept body whose occurrence is gone

- Fragments: "Interference checks kept in the document (mitcad#2664)"
  says a gone occurrence is said in words of its own, after the gone
  bodies: "the occurrence of one of its bodies is not in the design at
  the timeline marker: …", "the occurrences of 2 of its bodies …".
  "Interference where the design places the bodies (mitcad#2685)" says
  the body then counts as gone ("one of its bodies is not in the design
  at the timeline marker").
- Code: `core/model/src/document/analyses.rs:1284-1309`
  (`Document::interference_check`) counts a body as gone when its shape
  is missing OR its kept occurrence path does not lead to the body's
  component, and gives one message for the count: "one of its bodies is
  not in the design at the timeline marker: edit the check to choose its
  bodies again" / "{n} of its bodies are not in the design at the
  timeline marker: …". No "occurrence of one of its bodies" text exists
  in `core/model` or `core/model-api` (grep).
- New text (Interference checks kept as analyses, *A body that is gone*):
  a body kept with its occurrence counts as gone, in the same words and
  the same count, also while that occurrence does not place the body's
  component (deleted, or placing another component).

#### 2. Answer of the `flex.*` commands: `node`

- Fragment: "Commands" (Flex) says the commands answer with `flex`,
  `node` (the node made or changed), `nodes`, `length` and `warnings`.
- Code: `core/model-api/src/flex.rs:187-300` gives `node` for
  `flex.add_node`, `flex.move_node`, `flex.attach_node`,
  `flex.set_twist`, and none (`(flex, None)`) for `flex.delete_node` and
  `flex.set_item`; `summary` (`flex.rs:710`) adds `node` only when given.
- New text: `node` is listed as given by those four commands; the rows of
  `flex.delete_node` and `flex.set_item` say "no `node` in the answer".

#### 3. `assembly_path` `min_volume` range

- Fragment: "Assembly paths" lists `min_volume` among fields refused "out
  of range" without saying the range.
- Code: `core/model-api/src/assembly_path.rs:245-250`: zero or more
  (finite).
- New text: "zero or more, default 1e-6".

#### 4. Not a contradiction, recorded for the orchestrator: headings `## Flex` and `## Gravity`

- The brief fixes `## Flex` and `## Gravity` as exact titles. With the
  ticket number gone, `listed()` (`core/mcp/src/reference.rs:500`) reads
  a title without `:` as a list of one name, so `## Flex` lists `flex`
  and `## Gravity` lists `gravity`. `feature_section`
  (`reference.rs:857-874`) takes the first heading that lists a feature
  type outside "Feature definitions", so the feature entry of `flex`
  would be the whole `## Flex` section rather than `### The Flex
  feature: flex`; `rows.py` would count two headings for `flex`. The
  query `gravity` has its row, which the lookup prefers, so only the
  count is affected there. The part keeps the exact titles as the brief
  says; whether to accept the double listing is the orchestrator's call.

#### 5. Not a contradiction: `flex_types`, `flex.save_type`, `flex.edit_type`, `flex.delete_type`

- These names are in the old Flex sections but not in my list and not in
  `tools/reference-move/owners.tsv`; they are real names of class file IO
  (`core/model-api/src/classes.rs:463-465, 1068`), not permitted to MCP.
- New text: their rows stay, once each, in `### Flex types` (a Query
  table for `flex_types`, a Command table for the three type commands),
  as in the old file. No example uses them.

None other.

## Completeness check

### Group A1: Components and occurrences, inserting designs, folders and order, assembly cuts

#### Assemblies

Kept in: not in part A1. Lines 1-3 are the file's title and its one-line
introduction ("The model API reference of components, occurrences, joints,
motion, flexible parts, positions, exploded views and interference.
[README.md](README.md) lists every topic file."); they belong to the whole
file and the orchestrator keeps them above the first `##`.

#### Feature definitions

Kept in: Component features: component_from_bodies, capture_position.
The `##` heading itself has no text of its own; its one subsection follows.

#### Component features

Kept in: Component features: component_from_bodies, capture_position.

- "mitcad#699", "(mitcad#2307)": ticket number only.
- "See [Components and occurrences](#components-and-occurrences)":
  duplicate: the section is now under that `##` heading.

Every other fact is in the new text (the JSON example unchanged).

#### Components and occurrences

Kept in: Components and occurrences; Inserting a design file (the
"External components" bullet, split into Linked or a copy, Components of
the design, Reading links again, Only files in the project are followed,
Paths recorded relative, Materials).

- "(mitcad#1196: the app's Move/Copy of a grounded BUILD part)": ticket
  number only (kept as "the application's Move/Copy of a grounded BUILD
  part").
- "(mitcad#929; …)", "(mitcad#1719: in words, no path)": ticket numbers
  only ("in words and with no path" kept).
- "(mitcad#1236, …)": ticket number only.
- Link texts "…(mitcad2209)", "…(mitcad2429)", "…(mitcad1719)",
  "…(mitcad1921)", "…(mitcad3831)": numbers dropped from link texts only;
  targets in other files unchanged, the in-file one points to the new
  heading.

Every other fact is in the new text.

#### Component commands and queries

Kept in: Component commands and queries (rows, and its `####`
subsections Occurrences and placements in commands; Undo steps,
visibility and the design file; Activating and renaming components);
Components and occurrences (Elsewhere bullet); Inserting a design file.

- `set_occurrence_flexible` row (`occurrence`, `flexible` (default true);
  result `flexible`; "its component's joints move in its parent for it
  alone, and its free parts are placed there by the parent's joints
  alone"): duplicate of group C's merged row in Flexible subassemblies; the
  description is kept as prose with a link in the Elsewhere bullet.
- `reparent_occurrence` row (`occurrence` (path from the root), `parent`
  (path; empty: the root), `with` (more paths of the same parent that go
  along)): duplicate of group A2's merged row in Moving an occurrence to
  another parent; linked from the Elsewhere bullet.
- `update_links` row (`base` (optional); result `messages`): kept as prose
  in Inserting a design file ("Reading links again"), not as a row: the
  name is owned by linked-designs.md, which has its rows (decisions-A1.md).
- "mitcad#426", "mitcad#1678", "mitcad#1811", "mitcad#1847", "mitcad#4280",
  "mitcad#4403", "mitcad#291": ticket numbers only.
- "once renamed with its component the body's name is no longer a default
  one": rewritten as "is not a default one" (wording only).

Every other fact is in the new text.

#### Free Move's Pivot: the middle, a component's origin or a point (mitcad#4926)

Kept in: Free Move's Pivot.

- "GitHub mitcad/Mitcad#1673": ticket number only.
- "(section "Free Move by values (mitcad#4583)" in `commands-3.md`)":
  a stale location; replaced by a link to Free Move by values in this file.
- "every free move of an earlier version" (as `middle`): history; kept as
  the rule "a free move without `pivot_kind` is one".
- "as before" (pivot is `pivot`'s numbers): history.
- "(mitcad#4926)" in the app/COMMANDS.md title: ticket number only.

Every other fact is in the new text (both JSON examples unchanged).

#### A component's chosen color (mitcad#3134)

Kept in: A component's chosen color.

- "(mitcad#3170)": ticket number only.

Every other fact is in the new text. The prose `set_component_color`
fields and result also form its one table row.

#### Selectable of a whole occurrence (mitcad#3292)

Kept in: Selectable of a whole occurrence.

- "(GitHub mitcad/Mitcad#1059)", "(mitcad#5140)", "(mitcad#3292)" in the
  app/COMMANDS.md title and the link text "…(mitcad3244)": ticket numbers
  only.

Every other fact is in the new text.

#### Components inside a replaced board or design (mitcad#4154)

Kept in: Components inside a replaced board or design.

- "marked on the replacement as before": "as before" is history.
- "follow the same pairing since mitcad#4178 (see Picks and drawings on
  components inside a replaced board or design)": "since mitcad#4178" is
  history and a ticket number; the reference is kept as a link to
  drawing-views.md.
- "were numbered … while the old ones had their names": tense only.

Every other fact is in the new text.

#### A design without components linked in a row says its row (mitcad#4254)

Kept in: A design without components linked in a row says its row.

- "(as before)" twice, "now gives": history.
- "([Linked subassemblies](README.md), mitcad#2695)": ticket number; the
  link now points at the section that describes `link_options`
  (linked-designs.md, A whole design linked with its components).
- "Its sketches: mitcad#4271, below.": ticket number; kept as a link to
  linked-designs.md's sketches section.

Every other fact is in the new text.

#### Free Move by values (mitcad#4583)

Kept in: Free Move by values.

- "(before, they wrote a `free` matrix of the values the panel had
  evaluated, and a later change of the parameter left the result where it
  was)": history, fixed bug; its rule (a change of the parameter moves
  again) is kept.
- "is read and kept as before (… designs of earlier versions)": history;
  kept as "design files that hold one".
- "the reported 50 mm parameter": "reported" retells history; kept as "a
  50 mm parameter".

Every other fact is in the new text (the JSON example unchanged).

#### Ids of deleted features and occurrences after a reload (mitcad#1320)

Kept in: Ids of deleted features and occurrences after a reload.

- "Without them a reload gave the deleted one's uid to the next new
  feature or occurrence, and what keeps a reference to it on purpose
  attached to the new one": fixed bug; kept as the rule "so what keeps a
  reference to a deleted one on purpose never attaches to a new feature or
  occurrence", with the same three cases.
- "(mitcad#1293)", "(mitcad#944)": ticket numbers only.
- "a file without them (older versions) counts on … as before": history
  ("older versions", "as before"); the rule is kept.
- "Builds before mitcad#1320": ticket number; kept as "Builds that do not
  know them".

Every other fact is in the new text.

#### Folders of a component's occurrences (mitcad#2103)

Kept in: Folders of a component's occurrences.

- "a file saved before has none": history wording; kept as "a file without
  it has none".
- "a folder no occurrence names any more is gone": wording; kept as "a
  folder no occurrence names is gone".
- The table's third header "Effect" is now "Result" (the result `folder`
  added, decisions-A1.md); all effects are kept in the cells.

Every other fact is in the new text.

#### The order of occurrences among their siblings (mitcad#2104)

Kept in: The order of occurrences among their siblings.

- "(a file saved before opens as it is)": history wording; kept as "a file
  opens in the order it lists them".
- "(mitcad#2103)": ticket number only.

Every other fact is in the new text.

#### Assembly cuts (mitcad#2131)

Kept in: Assembly cuts.

- "mitcad#2131", "(mitcad#1789)", "(mitcad#2160)": ticket numbers only.
- "*Assembly scope for Extrude Cut* above": kept as a link to
  solid-features.md.
- "as before" (automatic scope; Bill of Materials; Save Component as
  Design), "as an extrusion's always did": history wording.
- "no longer included", "no longer reaches" (outside the quoted warning):
  wording; kept as "not included", "read again, does not reach".
- "Not followed (yet)": "yet" dropped; the limit is kept.

Every other fact is in the new text.

#### A design of one component inserted as that component (mitcad#2429)

Kept in: A design of one component inserted as that component; When the
inserted design gains a second component.

- "so an inserted design used to arrive with a level of its own …
  `insert_component` (GitHub mitcad/Mitcad#618) now places such a design's
  one component directly": history and ticket number; kept as the rule
  ("places such a design's one component directly, so that the inserted
  design does not arrive with a level of its own").
- "keeps its root as before", "as they went into Component1 before",
  "with a line, as before", "the line ends as before": history wording.
- "and a design linked with options" (keeps its root): contradicted by the
  code; replaced (decisions-A1.md).
- "(mitcad#2441, below)", "(mitcad#2466)" (three times), "mitcad#2441;",
  "mitcad#2466" in Code and Tests: ticket numbers only.
- "it holds the whole design now": wording ("then").
- "Not changed here: a new design still opens with Component1 active.":
  history wording; kept as "A new design opens with Component1 active."

Every other fact is in the new text.

#### Rows merged from other topic files

- parameters.md, Options of inserted components: `insert_component`
  `parameters`, `config` (alone it is `parameters: {}`), results `moves`,
  `refused`, `reused` (with its rule): in the `insert_component` row and
  the bullet `reused`. `components` `per_occurrence` and `variants`: in the
  `components` row and Options of inserted components in the components
  query.
- parameters.md line 134 (`has_options`): in the `components` row and the
  same subsection, linked to its section in parameters.md.
- linked-designs.md, Linked parts of a design: `insert_component` `parts`
  (`occurrences`: paths, `bodies`: uids), result `parts`: in the row.
- core.md, Bindings: `set_occurrence_visible` `expression` a condition,
  undo step `Show Board:1 When`: in the row and the Showing and hiding
  bullet.

### Group A2: Moving features and occurrences, body transfers, datums and patterns, Find Repeated Parts, Pocket Insert

Literal error messages kept verbatim contain "no longer"
(`… would no longer follow`, `… would no longer be in Asm:1, …`,
`<name> is no longer in the design of <design>; …`); they are the code's
messages (`core/model/src/document/reparent.rs:280`, `:1193`,
`core/model/src/document/edit_in_place.rs:175`), not history.

#### Old line 153: the `reparent_occurrence` row of the components table (group A1's range)

Kept in: Moving an occurrence to another parent (the single
`reparent_occurrence` Command row: `occurrence` path from the root,
`parent` path, empty the root, `with` more paths of the same parent that
go along; its "see Moving an occurrence to another parent" replaced by
the result written in the row itself).

Not carried over:
- "mitcad#1847" in the `with` cell: ticket number only.

Every other fact is in the new text.

#### An assembly's datums and patterns of components (mitcad#3657)

Kept in: Datums and patterns of components in an assembly.

Not carried over:
- "(mitcad#3657)" in the heading and "Since mitcad#3657 its containment …
  allows": ticket number only / history (the rule "its containment
  allows" is kept).
- "beside Pattern at Points of components, which was allowed before":
  history (Pattern at Points of components is kept in the list as
  allowed).
- "A construction feature still counts for an owner's first sketch as
  before": "still … as before" is history; the rule is kept.
- "Every other feature in such an owner is still a modelling feature":
  "still" dropped; the rule is kept.

Every other fact is in the new text.

#### Release a copy from its pattern

Kept in: Release a copy from its pattern.

Not carried over:
- "where it is now" / "a copy that is not placed now": rewritten as
  "where it is placed" / "not placed at the marker" (same fact).
- "The pattern no longer makes it": rewritten "The pattern does not make
  it" (same fact). "whose source is no longer among" rewritten "whose
  source is not among" (same fact).
- "`delete_occurrence` keeps refusing a copy the pattern still owns",
  "Joints on a copy the pattern still owns": rewritten without "keeps" /
  "still" (same facts).

Every other fact is in the new text.

#### Freeze a datum in place

Kept in: Freeze a datum in place.

Not carried over:
- "fixed where it is now": rewritten "fixed at its present place" (same
  fact).

Every other fact is in the new text.

#### Editing a sub-assembly of a linked design in place

Kept in: Editing a sub-assembly of a linked design in place.

Not carried over:
- "A component the design no longer has": rewritten "A component the
  linked design does not have" (same fact; the literal message is kept).
- The link texts keep their targets (`…-mitcad2209`, `…-mitcad2321`
  anchors of linked-designs.md); the texts had no numbers.

Every other fact is in the new text.

#### Where repeats belong

Kept in: Where repeats belong; Code and tests of an assembly's datums
and patterns (the closing "Code:" / "Tests:" paragraph, which covered the
whole old `##` section).

Not carried over:
- "released (above)": replaced by a link to Release a copy from its
  pattern.
- "when the skeleton should no longer drive it": rewritten "should not
  drive it any further" (same fact).
- The test file name `assembly_policy_3657_tests.rs` keeps its digits (a
  file name, not a ticket reference).

Every other fact is in the new text.

#### Pocket Insert (mitcad#3672)

Kept in: Pocket Insert definition: pocket_insert (under `## Pocket
Insert`).

Not carried over:
- "(mitcad#3672)" in the heading: ticket number only.
- "The command seats the picked part": "command" changed to "feature"
  (it is a feature definition taken by `add_feature`, not a command).

Added: a JSON example (built from
`core/model-tests/assembly/src/pocket_insert_3672_tests.rs`, `sample()`)
so the feature heading has one; `offset` default zero (code, see
decisions).

Every other fact is in the new text.

#### `keep_source` for a pick of the assembly edited in place (mitcad#3928)

Kept in: Projections with keep_source from a design edited in place (a
`####` under Editing a sub-assembly of a linked design in place; prose
only, no row, as `sketch.project` is the sketch topic's).

Not carried over:
- "(mitcad#3928)" in the heading, "Follow-up of mitcad#3836 (Projection
  Link of projected geometry, above)": ticket numbers and history; the
  reference is kept as a link to
  `sketch-projections.md#projection-link-of-projected-geometry-and-what-a-projection-reused-mitcad3836`
  with the text "Projection Link of projected geometry" (the section is
  in sketch-projections.md, not above in this file).
- "(`begin_edit_in_place`, mitcad#2321)": ticket number only.
- "is fixed where it is, as before, and now remembers no source": "as
  before" and "now" are history; the rule (fixed, remembers no source) is
  kept.
- "keeps its source as before": "as before" dropped; the rule is kept.
- "its circle where the face is now" (test description): "now" dropped.

Every other fact is in the new text.

#### Moving features into components

Kept in: Moving features into components; Moving features and
occurrences between components (the intro sentence on Create Components
from Bodies).

Not carried over:
- "(mitcad#171, …)", "(mitcad#1318)", "(mitcad#859)": ticket numbers
  only.
- "a definition that checked no longer does": rewritten "a definition
  that passed its check fails it after the move" (same fact).

Added from code (see decisions): the refusal messages of the field
combinations, `source_occurrence` only with `destination`, `allowed:
false` asks again.

Every other fact is in the new text.

#### Choosing an existing or new destination

Kept in: Choosing an existing or new destination.

Not carried over:
- "(mitcad#201)", "(mitcad#3413, …)", "(mitcad#2555)", "(mitcad#2572)":
  ticket numbers only (the link to commands.md, "Construction planes
  moved into a component placed differently", is kept).
- "Conflicts still require `together: true`": "still" dropped; rule kept.
- "Calls without `destination` retain the original automatic
  child-creation behaviour and result format": history wording;
  rewritten as "Calls without `destination` create new child components
  automatically, with the result without `created`; the hybrid-assembly
  prompt and grouped automatic moves use them".
- "`source_occurrence` may be omitted when there is exactly one placement
  of the source": rewritten with the code's rule (the source always has
  exactly one placement; given, it must be that one), see decisions.

Every other fact is in the new text.

#### Moving an occurrence to another parent

Kept in: Moving an occurrence to another parent; Several occurrences
moved together; References that follow a reparented occurrence; The
features that place a reparented occurrence; Refusals of a reparent.

Not carried over:
- "(mitcad#219, …)", "(mitcad#1847)" (five times), "(mitcad#743)",
  "(mitcad#1318; …)", "(mitcad#2265; …)", "(mitcad#2527; …)",
  "(mitcad#301)", "mitcad#3194": ticket numbers only.
- "placing an occurrence inside a component by a joint of its parent is
  mitcad#1793's": the ticket number is replaced by a link to Flexible
  subassemblies (`#flexible-subassemblies-mitcad1793`, the old anchor,
  for the orchestrator to map).
- "(its side `b` was the empty path, now `O1`)": rewritten "its side `b`,
  the empty path in `Box`, becomes `O1`" (same fact).
- "a joint whose side `a` was the old parent's own geometry": tense only,
  rewritten "is".
- "in a way the moved occurrence would no longer follow" (prose, not the
  message): rewritten "would not follow".
- "The result adds `moved`" (for several): the row states `moved` in the
  result always (code), see decisions.

Every other fact is in the new text.

#### Body transfers

Kept in: Body transfers: body_transfer.

Not carried over:
- "(mitcad#465, …)": ticket number only.
- "From then on they are the destination's … the source's no longer see
  them": rewritten "After the feature they are the destination's … the
  source's features do not see them" (same fact).

Added: two JSON examples (`transfer_bodies` command from its schema
`core/mcp/src/schemas/assembly.rs:468`, and the query).

Every other fact is in the new text.

#### Find Repeated Parts (mitcad#1277)

Kept in: Find Repeated Parts.

Not carried over:
- "(mitcad#1277)" in the heading, "(mitcad#1312)" twice, "(mitcad#1274)":
  ticket numbers only.
- "(a file's bodies joined into one by a Combine, as the design of
  GitHub #133 has them)": the GitHub reference is a ticket reference and
  names a design; dropped, the example kept.
- "A combine that consumes its tools still consumes them, now from their
  components": "still … now" dropped; rule kept.

Added from code: the tolerance refusal message; `combines` in the table
row (see decisions).

Every other fact is in the new text.

### Group B: Joints

#### Joints

Kept in: Joints.

- "(mitcad#55)": ticket number only.
- "the application's ASSEMBLE group": written "the Assemble group" (docs/naming.md), not a dropped fact.

Every other fact is in the new text.

#### Kinds and frames

Kept in: Kinds and frames, Joint origins (the origin form, the geometry table, x axes, `frame_override`, `relative`, the refusals).

- "BUILD's corners on a profile's end, mitcad#417": the ticket number only (the fact is kept).
- "`relative` (mitcad#2286)": ticket number only.

Every other fact is in the new text. (The formula carries `T(x_offset, y_offset, offset)` from the X/Y Offset section.)

#### Feature definitions

Kept in: Joint features, Joint feature: joint, As-built joint feature: as_built_joint, Joint origin feature: joint_origin, Joints ("Joint features recompute nothing of the bodies and are never written to the result store").

- The example `{"type": "rigid_group", "occurrences": ["O2", "O3"]}` and the whole `rigid_group` bullet (members, Flexible placements, `move_occurrence` of a member, grounded member, `relative`): in C (Rigid groups).
- Link text "mitcad#2812" of `return_on_release`: ticket number only (link kept as [Return to the rest value on release]).
- "`start` (mitcad#1745)", "(… mitcad#2199)", "(mitcad#525, …)", "(mitcad#2691)": ticket numbers only.
- "A joint without it (older designs, …)": written "designs saved without it" (compatibility rule kept).

Every other fact is in the new text.

#### What recompute does

Kept in: What recompute does, Joints that cannot hold, What a joint moves in a sub-assembly, Joint origins (a joint whose origins cannot be resolved).

- "(mitcad#2199)", "(mitcad#3001)", "(mitcad#3594, [Joints keep a pattern's copies in line](…))", "(mitcad#1745)", "mitcad#2274", "(mitcad#1753)", "(mitcad#2016)": ticket numbers only; the pattern-copy rule is merged with that section's text.
- "an occurrence held by a rigid joint to the origin and not grounded no longer lets a later joint pull back a part …": history wording; kept as the rule "a later joint does not pull back a part that an earlier joint held on an occurrence held so …".
- "they are solved as before", "is solved as before": history wording; written "solved with the new joint" / "solved with the new one".

Every other fact is in the new text.

#### Commands and queries

Kept in: Joint commands and queries, Joint drags, What a drag keeps, Animate Joint's frames (none), Joints (saved as features).

- The `add_rigid_group` row (occurrences by uids, names or paths, down through Flexible placements, groups across levels, `relative` recorded; result `uid`, `name`): in C (Rigid groups). Its tickets mitcad#4009, #4012, #2946 likewise.
- "(mitcad#1745)", "(mitcad#1666)", "mitcad#2088", "mitcad#4009" (in `rigid_groups` `paths`), link text "Joint drags that follow the pointer" kept as [Drags that follow the pointer]: ticket numbers only.

Every other fact is in the new text.

#### Animate Joint's frames (mitcad#1701)

Kept in: Animate Joint's frames.

- "(mitcad#1701)": ticket number only.

Every other fact is in the new text.

#### What each side is on

Kept in: What each side of a joint is on.

- "(mitcad#523)": ticket number only.

Every other fact is in the new text.

#### The component that holds the picks (mitcad#1856)

Kept in: The component that holds the picks.

- "(mitcad#1856)", "(mitcad#4005, "The holder of a joint's picks in a linked design")": ticket numbers only (link to The holder in a linked design kept).

Every other fact is in the new text.

#### Paths through an occurrence given a copy of its component (mitcad#2705)

Kept in: Joint references through copies and replacements, Joint origins (the `Origin A cannot be found: …` failure and `a: occurrence O9 does not exist`).

- "Before, the error named the two components, which for a component and its copy look alike (`Pin:1 is placed in Sub, not in Sub (1)`)": history.
- "is reported as before": history wording; the message is kept.

Every other fact is in the new text.

#### Contact-checked drags that stay responsive (mitcad#3048)

Kept in: Contact-checked drags, Joint drags (the `from` field, `reached` result, the UI-thread previews).

- "mitcad#3048", "mitcad#454": ticket numbers only.
- "instead of sampling the whole way … again", "as before" (twice), "are still left out", "the start is now asked only of …": history wording; the rules are kept.
- The link `[Contact sets](README.md)`: replaced by [Motion studies and contact sets](#motion-studies-and-contact-sets) (decisions-B.md, 11).

Every other fact is in the new text.

#### A joint origin on a point aimed along a direction (mitcad#3185)

Kept in: Origins on a point aimed along a direction.

- "GitHub mitcad/Mitcad#1044": ticket number only (the purpose, aiming a corner along its edge without a joint origin feature, is kept).
- "(`ExternalLink::frames`, mitcad#1276)": ticket number only.
- "origins without one resolve as before": history wording; written "resolve without it".

Every other fact is in the new text.

#### Drags start where the components are shown (mitcad#3345)

Kept in: Drags start where the components are shown, What a drag keeps (*The release keeps what the preview showed*).

- "(`return_on_release`, mitcad#2812)": ticket number only.
- "Joint limits, contact stops, cancellation and the drag's single undo step are unchanged": history wording; written as the rule "Joint limits and contact stops hold, a cancel changes nothing, and a kept drag is a single undo step".

Every other fact is in the new text.

#### Joint directions through Replace Component and re-pointing (mitcad#3388)

Kept in: Joint references through copies and replacements, Origins on a point aimed along a direction (a marked origin with a direction is not refused by the check).

- "(mitcad#2441)", "(… mitcad#3185)", link text "A joint origin on a point aimed along a direction" with its ticket anchor: ticket numbers only / replaced by the in-part subject.

Every other fact is in the new text.

#### Joints keep a pattern's copies in line (mitcad#3594)

Kept in: What recompute does (*Pattern copies stay*, *Ground*), Joints that cannot hold (the copy messages), What a joint moves in a sub-assembly (the shell example, preview = commit, code and tests), Joint drags (a drag of a copy refused).

- "(mitcad#1856, `add_joint`'s `component`)": ticket number only (link to The component that holds the picks).
- "New:": history label.
- "as a pattern of bodies' copies … always did": written "do".
- "Before, a later joint moved the copy and took it out of line with the others, and a drag moved it until the release, which the pattern then refused": history / fixed bug; the rules (a copy stays in line, its drag is refused) are kept.
- "a Move of occurrences still moves a copy": "still" dropped, rule kept.
- `set_occurrence_grounded`: written `ground_occurrence` (decisions-B.md, 8).

Every other fact is in the new text.

#### Drags of an occurrence whose sketch lies on another component (mitcad#3596)

Kept in: What a drag keeps (*Placement read by linked geometry*).

- "(see *Joints*, mitcad#1745)", "mitcad#100": ticket numbers only.
- "no longer writes the own placement": history wording; written as the rule "keeps its own placement too".
- "so writing it moved the sketch …; the joint then placed the occurrence elsewhere than the drag left it and the release was refused, the occurrence snapping back. Such an occurrence now keeps …": fixed bug; the rule (writing it would move the sketch the other way, so the placement is kept) is stated.
- "which the drag still writes", "drags as before" (tests): history wording; rules kept.

Every other fact is in the new text.

#### An as-built slider along a picked line (mitcad#3856)

Kept in: As-built joint feature: as_built_joint, Joint commands and queries (`add_as_built_joint` fields, `joints` result), What each side of a joint is on.

- "GitHub mitcad/Mitcad#1286: an `as_built_joint` slider slid only along `slide_axis` … so a component placed at an angle could not slide along its own edge": history; kept as the purpose ("so that a component placed at an angle slides along its own edge") and the rule "Without `slide_direction` the slide is along `slide_axis` of the motion frame".
- "an edge's straightness at recompute: mitcad#3914", "(a face no face is, mitcad#3388)": ticket numbers only.
- "Without `slide_direction` nothing changes", "are unchanged in form", "a slider without a line as before" (tests): history wording; rules kept.
- "`joints::direction_frame`": written `joints::line_frame` (decisions-B.md, 6).

Every other fact is in the new text.

#### An as-built slider's line is straight (mitcad#3914)

Kept in: As-built joint feature: as_built_joint.

- "Follow-up of mitcad#3856 (GitHub mitcad/Mitcad#1286)": ticket numbers only.
- "the line's frame was `joints::direction_frame`, which takes a circular edge's axis: a circular edge given through the API made the slider slide along the circle's axis": fixed bug; the rule (a curved edge fails the joint, in words) is kept.
- "The line's frame is now `joints::line_frame`", "resolve as before (`direction_frame`)", "keeps its message": history wording; the rules are kept.
- "Sliders without a `slide_direction`, and those on a straight line, are unchanged": history, no rule beyond those kept.
- Link text "(mitcad#3914)" of the app section: ticket number only.

Every other fact is in the new text.

#### The holder of a joint's picks in a linked design (mitcad#4005)

Kept in: The holder in a linked design, Joints that cannot hold (*Both sides in one rigid placement*), The component that holds the picks (the app's question, app/COMMANDS-2.md).

- "GitHub mitcad/Mitcad#1365: with a design linked whole and rigid, a joint … was offered in the linked design, which then refused it as read only": history; kept as the purpose ("so that … is not offered in the linked design, which would refuse it as read only").
- "(mitcad#1856) now also says": ticket and history wording.
- "(mitcad#2209)", "since mitcad#4009": ticket numbers / history.
- "refused as before" (Pose Component): history wording; the refusal is kept.
- "(editable, unchanged)" (tests): history wording; written "(editable)".

Every other fact is in the new text.

#### Joint drags that follow the pointer (mitcad#4053)

Kept in: Drags that follow the pointer, Joint drags (row fields; `give target or ray, not both`).

- "drags as before", "still moves": history wording; rules kept.
- "mitcad#4150" (tests): ticket number only.

Every other fact is in the new text.

#### A joint's X Offset and Y Offset (mitcad#4298)

Kept in: Kinds and frames (the formula and where the offsets act), Joint feature: joint (fields, slots, file, defaults, imports and BUILD at 0, no X/Y offset for as-built joints and joint origins, code, tests), Joint commands and queries (`add_joint` fields and the example).

- "GitHub mitcad/Mitcad#1154": ticket number only. The motivating case (rails joined at their edges) is kept.
- "Two more values …", "the free motions, their limits, `position` and `start` are as before", "Unchanged: …", "a design saved before them opens with both at 0": history wording; rewritten as the rules ("do not depend on them", "a joint without them has both at 0", "`offset` and `angle` are its only offsets", "have offsets 0").

Every other fact is in the new text.

#### Joints drawn in the view by their eyes (mitcad#4351)

Kept in: Joints drawn in the view.

- "(as the folders' eyes, mitcad#1771)": ticket number only.
- "so a design saved before draws no joint": history wording; written "a design file without the folder's state draws no joint".

Every other fact is in the new text.

#### Joints that work against each other through a rigid placement (mitcad#4701)

Kept in: Joints that cannot hold (*Working against each other through a rigid placement*).

- "(mitcad#4012)": ticket number only.
- "Its places are the relations as before and the placement", "is unchanged", "the new words", "keep the present words": history wording; rewritten.

Every other fact is in the new text.

#### Joints: return to the rest value on release (mitcad#2812)

Kept in: Joint feature: joint (`return_on_release`, default, needs a rest value, not for constraint rows), Return to the rest value on release.

- "mitcad#2853" (twice, tests): ticket number only.
- "`joint_drag` … is unchanged", "`drive_joint` and Animate Joint are unchanged", "as before" (twice): history wording; rewritten as rules.

Every other fact is in the new text.

#### Joints inside a library design (mitcad#2911)

Kept in: Joints in library designs, Joint commands and queries (`drive_joint` refusals and limits for every flexible occurrence).

- "named after the designation, as before", "Its mount frames work as before", "with its history as before": history wording; rewritten.
- Link text "mitcad#2429": ticket number only (link kept with text "A whole design linked with its components").
- "for every flexible occurrence, not only of library parts. Before, the value was kept and the joint held at its limit": history; the rule (refused for every flexible occurrence) is kept (decisions-B.md, 1).
- Link text "Joints of library parts with options and between parts" with its ticket anchor: replaced by the subsections Joints of library designs with options and Joints between the parts of a library design.

Every other fact is in the new text.

#### Joints of library parts with options and between parts (mitcad#2948)

Kept in: Joints of library designs with options, Joints between the parts of a library design.

- "mitcad#2695", "mitcad#2948" (in the derived part's frames): ticket numbers only.
- "As without options", "as before": history wording.
- "Not yet:": label; the limits are kept as a rule under **Limits.**
- "no longer allow", "no longer has" (twice): history wording; written "do not allow", "does not have".

Every other fact is in the new text.

#### Rows merged from other groups' sections

- C, `### Flexible subassemblies (mitcad#1793)`, old lines 632-645: the `drive_joint` row (`occurrence`, nested flexible occurrences, result `uid`, `occurrence`, `values`, `contact`, `warnings`, undo `Drive Joint1 in Hinge:1`) and the `joint_poses` row (`occurrence`) are merged into my rows; the examples of `drive_joint` with `occurrence` and of `drag_occurrence` through `Hinge:1/Arm:1` are in my part (C may drop them); the `set_occurrence_flexible` row and its example stay C's. The refusals of *Its own values* (`Hinge:1 is not flexible: …`, a joint of another component) are in my `drive_joint` bullet.
- C, `## Assembly constraints`, old line 1048: the `joints` query's `constraints` fields are in my one `joints` row.
- D, `## Motion links`, old line 3581: the `joints` query's `links` fields are in my one `joints` row.
- Rigid groups: the `rigid_group` feature, `add_rigid_group` and rigid-group rules are in C (Rigid groups); my part links `#rigid-groups`.

### Group C: Assembly constraints, rigid groups, flexible subassemblies

#### Flexible subassemblies (mitcad#1793)

Kept in: Flexible subassemblies, Making an occurrence flexible, Joints of a flexible occurrence in its parent's solve, Free parts of a flexible occurrence, Where the occurrences inside a flexible occurrence are, Driving, dragging and animating inside a flexible occurrence.

- The `drive_joint` row and the `joint_poses` row (group B's names) are turned into prose ("Driving", "Animate Joint inside it") with a link to `#commands-and-queries` / `#animate-joints-frames-mitcad1701`; every field and result they gave is in that prose. B holds the rows.
- "(mitcad#2016, below)", "(mitcad#1805)" (several), "(mitcad#2017)", "(mitcad#150)", "(mitcad#2025)", "(mitcad#1811, mitcad#1820)": ticket number only.
- "a joint of the parent on a part its component's joints do not place moves the whole occurrence there, as it did": "as it did": history (the rule for files without `free_parts` is kept).
- "and the design file no longer has it": rewritten as "is not written to the design file" (no fact lost).

Every other fact is in the new text.

#### Placements kept rigid

Kept in: Placements kept rigid.

- "(mitcad#1664.)", "(mitcad#1666 …)": ticket number only.
- "placements kept anywhere up to 1e-9 off crept there drag after drag; a product of two such, as a body is seen from another occurrence, then failed the geometry's rigid test, and its circular edges became B-splines that joints could not use": fixed bug, no rule (the rule that placements are straightened, and why drift compounds, is kept).
- "older builds compounded the drift over many drags, up to 0.147 off a rotation (determinant 0.853)": history; kept as the design-file fact "design files can hold placements drifted up to 0.147 off a rotation (determinant 0.853) by many drags".
- "still refuse" / "still refuses": the word "still" (history) dropped; the refusals are kept.

Every other fact is in the new text.

#### Assembly constraints

Kept in: Assembly constraints, The constraint_set feature: constraint_set, Constraint references and types, Center rows, How constraint sets recompute, Constraint set commands and queries.

- "(mitcad#148)", "(mitcad#155, …)": ticket number only.
- The `joints` query row (group B's name): its `constraints` part is kept as prose under Constraint set commands and queries with a link to `#commands-and-queries`; B holds the row.
- "Not yet:" rewritten as "Not supported:" (the same limits).

Every other fact is in the new text.

#### Rigid Groups hold in Flexible occurrences (mitcad#3272)

Kept in: Rigid groups inside flexible placements (the hold and the warning, the test), How rigid groups hold (the seven-linked-subassemblies scripts and ctests).

- "held them only in its component's own solve. … so a joint before the group moved its member there and left the group's other members behind. Now the group holds them …": history.
- "mitcad#1805": ticket number only.
- "The rebuilt case of GitHub mitcad/Mitcad#929": ticket number only (the design, scripts, ctests and the `github-929/` copy are kept; `github929_*` are file and ctest names).

Every other fact is in the new text.

#### The release check covers flexible occurrences (mitcad#3473)

Kept in: The drag release check inside flexible occurrences.

- "(mitcad#3345)": ticket number only (the link to the old section stays).
- "the reported design of GitHub mitcad/Mitcad#1126": ticket number only; kept as "a reported design under `MITCAD_MITCAD_REPORTED`".

Every other fact is in the new text.

#### Center between two faces, held parallel (mitcad#3495)

Kept in: Center rows.

- "Position, as before": "as before": history.
- "(two planar ones also without `parallel`, mitcad#3530)", "(mitcad#3530)": ticket number only (facts kept).
- "`b` and `b2` across each other (a wedge's faces) are no longer refused: see …": history; the rule is in "Faces across each other".
- "Unchanged. A center without `parallel` holds what it held before … other types are as they were": history; the current rule (position only, `a2` kinds, saved without the field) is kept under "Position".
- See "(see "Center held parallel: shared turns and ambiguous pairs")": cross-reference, merged into the same section.

Every other fact is in the new text.

#### Center held parallel: shared turns and ambiguous pairs (mitcad#3530)

Kept in: Center rows.

- "Follows [Center between two faces, held parallel]": cross-reference, merged.
- "the center holds both turns again", "load and solve as before": "again"/"as before": history.
- The refusals at their field duplicate the 3495 refusal list: merged into the one "Refusals" list of Center rows.

Every other fact is in the new text.

#### Constraint rows a later Move moves off (mitcad#3727)

Kept in: Constraint rows a later feature moves off.

- "its row's `holds` is false, as before": "as before": history.
- "A drag … is unchanged": history; the current rule (it keeps the joints and constraint sets or is refused) is kept.
- "Linked occurrences (mitcad#3763)": ticket number only.
- "on the reporter's design of the report": kept as "on a reported design in the private test files".

Every other fact is in the new text.

#### Later solves leave rows moved off where the Move put them (mitcad#4006)

Kept in: Constraint rows a later feature moves off ("Left out of later solves"), How constraint sets recompute ("Which side is placed first").

- "a new joint or set no longer moves the occurrences back onto it (before, the solve took every row in effect that shared a moving occurrence, so a set placing one part pulled the occurrences of earlier, moved-off rows back by the Move's distance, or part of it)": history / fixed bug, no rule beyond the kept rule.
- "takes the mark away as before": "as before": history.
- "no longer always moves `a`'s side": rewritten "does not always move".

Every other fact is in the new text.

#### Rigid groups on the parts of Flexible placements (mitcad#4009)

Kept in: The rigid_group feature: rigid_group, Rigid group command, Rigid groups inside flexible placements.

- "Follow-up of mitcad#4005.", "since mitcad#4012", "(mitcad#2946)": ticket number only / history.
- "it reads and saves as its uid (`"O3"`), as before": "as before": history.
- "(before it they gave the occurrences placed in the root)": history.
- "`own` … (None for the others, which the code that moves or grounds a component's top-level occurrences leaves out: Move to Component's rigid group offer, the carriages that follow, the solver bodies of an extrusion's joint motion)": contradicted by the code; see decisions-C.md case 3 (that code takes `joined_in_component`, the offer `rigid_group_of`).
- "(Flexible taken off later)": kept as "after the group was made".
- Tests: "files as before": kept as "files of one-level groups read and saved by uid"; "since mitcad#4012": history.

Every other fact is in the new text.

#### Rigid groups across levels (mitcad#4012)

Kept in: The rigid_group feature: rigid_group, Rigid group command, Rigid groups across levels.

- "Follow-up of mitcad#4009.", "(`relative`, mitcad#2946 …)", "the warning of mitcad#4009": ticket number only.
- "The definition no longer asks for one level; its check refuses only an empty member and a member listed twice": history; the check is given in full from the code (decisions-C.md case 2).
- "joins its members as one unit as before": "as before": history.
- "no longer Switch:1 whole": rewritten "not Switch:1 whole".
- "The holder question stays as for Joint": kept in the holder bullet of Rigid group command.

Every other fact is in the new text.

#### Rigid groups across levels act as one (mitcad#4036)

Kept in: Rigid groups across levels, Rigid group command (the holder question).

- "Follow-up of mitcad#4012.", "now also acts as one": history / ticket number only.
- "(mitcad#2274 …)", "(`free_moves`, mitcad#2025)", "(`Document::held_placements`, mitcad#1811)": ticket number only.
- "show the Move on their Base as before": "as before": history.

Every other fact is in the new text.

#### Center between faces across each other (mitcad#4256)

Kept in: Center rows (Faces across each other), Constraint references and types (table), Constraint set commands and queries (Imported relationships).

- "(the middle of `a` and `a2`, as before)": "as before": history.
- "Until now such a pair was refused (`the two faces of a center are not parallel`); the other refusals are unchanged": history; the refusals are kept in the Refusals list (decisions-C.md case 4).
- ".f3d: … came in as a `center` row that was refused, and the item was skipped": fixed bug, no rule; the current rule (the relationship comes in as a center row the row holds) is kept.

Every other fact is in the new text.

#### A new set moves only the parts on its own rows (mitcad#4315)

Kept in: How constraint sets recompute.

- "two things change": rewritten as the rules.
- "New joints and motion links are solved as before": kept as "solved with the whole cluster".
- "This is mitcad#2199's rule": ticket number only (link to `#what-recompute-does`).
- "Before, the whole cluster was always solved.": history.
- "Its restart from the placed start (mitcad#4025) then took one Gauss-Newton step. That step slid occurrences along a direction all the rows leave free. In an imported frame assembly, a relationship on a nut inside a flexible copy held there or needed a 0.1 µm slide of the nut. Its solve moved 14 occurrences 19 µm off where a captured position had put them, and the import left the relationship out.": fixed bug, no rule (the rationale, rows disagreeing within tolerance and a free slide, is kept).

Every other fact is in the new text.

#### A row holds as well as its solve has it (mitcad#4511)

Kept in: How constraint sets recompute ("When a row holds"; the test).

- "The `joints` query's `constraints` rows and their `holds` are as before.": history; kept as "follow this check".
- "now holds": "now": history.
- "(mitcad#3988)": ticket number only.
- "Before, the row check measured only against the row's own frames, so rows that solve left within its tolerance could read as not holding right after it; the next solve then took them as rows to bring back on, and moved whole frames far off to do so.": history (the current guarantee is kept).
- "were left 5e-4 to 6e-4 mm off, more than 1e-6 of their frames' scale. The relationship's rows read as not holding, and two later relationships moved the second frame 66 m off. Now every row holds and those relationships place what they did before.": fixed bug, no rule; the test's case (2.5e-4 mm disagreement, every row holds, later relationships place what they should) is kept.

Every other fact is in the new text.

#### Rigid Groups hold where they were made (mitcad#2946)

Kept in: The rigid_group feature: rigid_group, Rigid group command (Recorded, Independent of the parent's size), How rigid groups hold.

- "(GitHub mitcad/Mitcad#929), it held nothing: a drive, a drag or an animation of such a joint re-solved it at its own point of the timeline, where the group was not yet in effect, so the joint moved its member and left the others behind. Now the group records …": history; the current rule (a group made after the joints holds its members for their drive, drag, animation) is kept.
- "A group saved without the record (by earlier versions) joins its members as before": kept as "designs saved without the record … joins its members as they are where it comes in the timeline".
- "(mitcad#2274)": ticket number only.
- "the reported threshold of seven linked groups was not reproduced. A group made after the joints that place its members … is the case fixed here.": history; the rule is kept in "Held".
- Tests: "a group without the record as before": kept as "joins its members as they are".

Every other fact is in the new text.

#### Rigid-group facts from `## Joints` (old 207-611, group B's ranges)

Kept in: Rigid groups (intro: units), The rigid_group feature: rigid_group (the example of line 310, the definition of 368-382, result store 383-384), Rigid group command (row of line 513, `rigid_groups` of the `joints` row at 546 as prose), How rigid groups hold (messages of 447-455, carriages of 461-463, the drag of 536, `delete_occurrence` of 576).

- "(mitcad#4009)", "(mitcad#4012)", "(mitcad#2946)" in the `add_rigid_group` row and the `rigid_groups` result: ticket number only.
- "two or more parts of one Flexible placement in it (… all with the same chain of Flexible placements)": contradicted by the code; see decisions-C.md case 1.

Every other fact is in the new text.

#### `set_occurrence_flexible` row of old line 145 (group A1's table)

Kept in: Making an occurrence flexible (one merged row).

- "([Flexible subassemblies](#flexible-subassemblies-mitcad1793))": link to the section the row now lives in; dropped.

Every other fact is in the new text.

### Group D: Assembly poses and positions, motion studies and contact sets, motion links, exploded views

#### Assembly Pose (mitcad#3494)

Kept in: Assembly Pose (its command table and bullets).

Not carried over:
- "(mitcad#3494)" in the heading: ticket number only.
- "GitHub mitcad/Mitcad#1184.": ticket number only.
- Tests line "(the reported case: …)": the words "the reported case" shortened away (history of the report); the cases the test covers are kept.

The separate bullets per command became rows of one `| Command | Fields | Result |` table; their refusals moved to the **Refusals** bullet. Every other fact is in the new text.

#### Positions of an assembly (mitcad#3395)

Kept in: Positions of an assembly (command and query tables, bullets), Projections in a Position (`sketch.project` with `position`, Evaluation, Editing the source, Problems, what Positions leave alone).

Not carried over:
- "(mitcad#3395)" in the heading: ticket number only.
- "Each command's answer is the Position": corrected per command (`delete_assembly_position` and `set_projection_position` give other answers), see decisions-D.md.
- "**Unchanged:** … work as before": history wording; rewritten as the rule "do not depend on Positions; a design without Positions evaluates nothing more than its timeline".
- Tests line "the reporter's sliding carriage": "the reporter's" dropped (history of the report); "unchanged" rewritten as "unaffected".

`sketch.project` (the sketch topic's) has no table row: its Position rules stay as prose under Projections in a Position. Every other fact is in the new text.

#### Positions with flexible occurrences (mitcad#3705)

Kept in: Positions with flexible occurrences.

Not carried over:
- "(mitcad#3705)" in the heading: ticket number only.
- "Follow-up of "Positions of an assembly" (mitcad#3395).": ticket number and history only.
- "files without it read as before": history wording; rewritten as the file rule "an entry without `occurrence` is a joint's own value".
- "no longer flexible" in the lead of the last bullet: rewritten "not flexible" (the quoted message keeps its words).

Every other fact is in the new text.

#### A pose changes no shape (mitcad#4340)

Kept in: A pose changes no shape (a subsection of Assembly Pose).

Not carried over:
- "(mitcad#4340)" in the heading: ticket number only.
- "GitHub mitcad/Mitcad#1508.": ticket number only.
- "(mitcad#3494, "Assembly Pose" above)": ticket number; the section is the parent heading now, so the cross-reference is implicit.
- "so that joints and constraints still start from them (mitcad#3494)": ticket number dropped, "still" dropped (history wording); the rule kept.
- "The kept frame of a machined occurrence (mitcad#2131)": ticket number dropped; the fact kept.
- "The cut results do not change with a pose: …": kept as the bullet **Cached cuts stay valid** (the first clause is the section's lead rule).
- Tests line "the reporter's design from `MITCAD_MITCAD_REPORTED`": rewritten "a reported design read from `MITCAD_MITCAD_REPORTED`" (no corpus design named).

Every other fact is in the new text.

#### Motion studies and contact sets

Kept in: Motion studies and contact sets (lead and file example), Motion studies, contact sets and contact, Motion study and contact set commands and queries, Motion previews.

Not carried over:
- "(mitcad#454; …)" in the lead: ticket number only.
- "mitcad#4955" in the `add_motion_study`, `set_study_key`, `remove_study_key`, `play_study`, `motion_studies` and `study_values` cells: ticket number only.
- "`api/motion.rs`": written as its real path `core/model-api/src/motion.rs`.
- "or no longer has the motion": history wording; rewritten "or loses the motion".

Added from the code (not in the old text): results `{}` of the delete/remove commands, `study` and `step` in `play_study`'s and `study_values`' results, `flexible` given only when present, the undo steps of edit/delete/remove, the no-op rule of the edit commands, the key and set refusals (duplicates, empty points, non-flexible occurrence, a contact-set occurrence placed several times, the root), `motion_studies` and `contact_sets` being arrays, `drive_joint` previews with `occurrence` handled as commands. Every other fact is in the new text.

#### Motion links

Kept in: Motion links (lead), Motion link feature: motion_link (example, coupling table, Sizes, reverse/offset, Joints, Solving, Failures), Motion link cams, Motion link commands and queries.

Not carried over:
- "(mitcad#466; …)" in the lead: ticket number only.
- "`api/joints.rs`": written as its real path `core/model-api/src/joints.rs`.
- The `| Query |` row `joints` (old lines 3579-3581): group B's name; turned into the prose bullet **The links in the `joints` query** with every field of the old row and a link to `#joints`, no table row.
- "from the side of the cam's axis its tip is on now" and "the way its arm is turned now" and "its tip where it is now along its line": "now" rewritten "where the joints stand" (the present placement, not history).

Added from the code: `occurrence` in `a`/`b` of `add_motion_link`, `reverse`'s default false, `component` defaulting to the active component (both the command and `motion_link_offset`), `offset` described as b's value where a's is zero (schema). Every other fact is in the new text.

#### Exploded views (mitcad#2113)

Kept in: Exploded views (lead), Explode view steps, Explode view commands and queries, Auto Explode, Explode animation, Explode views and edits of the design, Exploded views in drawings, export and Measure, Exploded views in the design file and the application.

Not carried over:
- "(mitcad#2113)" in the heading: ticket number only.
- "(mitcad#2328, the Explode Step panel's arrow, …)", "(mitcad#2527)", "(mitcad#2328)" after "Occurrences moved to another parent", "(mitcad#2572)", "mitcad#2328" in the USDZ paragraph, "(mitcad#2328)" after "Measure", "mitcad#2328" in the `explode_views` row: ticket numbers only.
- The command table's third header "Effect": renamed "Result" (the brief's table form); its cells keep every fact.
- "the unit direction it gives now": "now" rewritten "at the query".

Added from the code and schemas: `remove_explode_view`'s result `{}`, `seconds` and `factor` more than 0, `append` default false, the four JSON examples of `core/mcp/src/schemas/explode.rs`. Every other fact is in the new text.

### Group E: Assembly paths, interference checks, Flex items, gravity, hanging cables

Exact code strings kept verbatim although they hold words of the history
list: the warning messages of `face_lost`, `reference_lost`, `port_lost`
("… no longer exists …") and the refusal `the design changed since the
item was let hang; let it hang again`. They are the texts the model
gives, not history.

#### Flex (mitcad#1713)

Kept in: Flex.

- "(mitcad#1713)" in the heading: ticket number only.

Every other fact is in the new text.

#### The `flex` feature

Kept in: The Flex feature: flex; Hanging slack (the *Hanging slack*
paragraph, its own `####` so that links can reach it).

- "(mitcad#1713, Part B)" after *Hanging slack*: ticket number only.
- Link `#gravity-mitcad1713` retargeted to `#gravity` (same group).
- "A link no node uses any more is dropped by the `flex.*` commands"
  rewritten as "The `flex.*` commands drop a link that no node uses"
  (same fact, without "any more").
- "until it is within 0.1 % of it or no longer grows" rewritten as "or
  stops growing" (same fact; the 0.01 mm floor added from the code).

Every other fact is in the new text. Added from the code: the node id
form `n<number>`, finite place and twist, corner radius at most half the
smaller side, twist limit and mass per length greater than zero, an
outline with no curves or with a wall refused, the 0.01 mm tolerance of
`fixed_length` against the route.

#### Warnings, not failures

Kept in: Flex warnings, not failures.

Every other fact is in the new text.

#### Commands

(Under Flex.) Kept in: Flex commands and queries; Flex items through the
design's changes (the *Through the design's changes* paragraph).

- "answer with the item as it is now" rewritten "as the change leaves
  it" (no "now"); `node` stated as given by four of the commands only
  (see decisions-E.md).

Every other fact is in the new text.

#### Queries

Kept in: Flex commands and queries (rows of `flex`, `flex_items`,
`end_ports`); The flex query's answer (the answer and its bullets); Flex
types (the `flex_types` row, moved beside the type commands).

Every other fact is in the new text.

#### End ports

Kept in: End ports.

- "in the body that holds it now" rewritten "in the body that holds it"
  (no "now"; same fact).

Every other fact is in the new text.

#### Flex types

Kept in: Flex types; Flex commands and queries (the sentence "An agent
takes a built-in type by its id above, `{"cmd": "flex.set_item", …}`, or
writes the item whole", moved next to the `flex.set_item` row).

Every other fact is in the new text.

#### The kernel

Kept in: The Flex kernel.

Every other fact is in the new text.

#### Gravity (mitcad#1713)

Kept in: Gravity.

- "(mitcad#1713)" in the heading: ticket number only.
- "(Rigid parts that fell, tipped and were dragged under gravity were
  taken out on 15.11.2026; that code is kept on the branch
  `archive/flex-rigid-gravity`.)": history (the rule that still holds,
  "It is for flexible items only", is kept).
- Links `#flex-mitcad1713` and `#hanging-cables-mitcad1713` retargeted to
  `#hanging-slack` and `#hanging-cables` (same group).

Every other fact is in the new text.

#### The direction of gravity

Kept in: The direction of gravity.

- "what that gives now (`source_direction`)" rewritten "what that gives
  at the marker" (the code's meaning; no "now").

Every other fact is in the new text.

#### Commands

(Under Gravity.) Kept in: Gravity commands and query.

Every other fact is in the new text. Added from the code: the refusals of
`gravity.set` in their words, `source` null for a vector, two examples
taken from the MCP schema (`core/mcp/src/schemas/flex.rs`).

#### Hanging cables (mitcad#1713)

Kept in: Hanging cables (intro, code, tests); How a hanging cable moves
(*The chain*, *Pins*, *How it hangs*, *Damping*, *The obstacles*,
*Rest*); The hanging session (*The session*); Hanging cable commands and
query (the tables, the hanging item); Locking a hanging cable (*Lock*);
The hanging cable kernel (*The kernel*).

- "(mitcad#1713)" in the heading: ticket number only.
- "(a point right beside a pinned end, which lies on what it is attached
  to, made the route turn back between them)": the fixed bug's story;
  its rule kept as the purpose of the spacing ("so that a point right
  beside a pinned end … does not make the route turn back between
  them").
- "a point asks the obstacles again only once it may have come that
  near them since it last asked" rewritten "after it last asked" (same
  fact; the four resting distances added from
  `geometry/include/mitcad/geometry/flex_drape.hpp`).

Every other fact is in the new text. Added from the code: the further
refusals of `flex.hang`, `flex.hang_step` and `flex.hang_set`, the
session commands' refusal without an item hanging, the lock's words, the
pulled length in the obstacles' reach, the frame of 1/30 s, the settle
damping applying while nothing holds the chain, three examples from the
MCP schema.

#### Assembly paths

Kept in: Assembly paths; How an assembly path is measured.

- "The `assembly_path` query (mitcad#1737)": ticket number only.
- "**Contacts (mitcad#2577).**", "**Limits (mitcad#2577).**" and the
  "mitcad#2577:" labels in the tests: ticket numbers only.
- "where every step used to be halved to 8 positions": history; kept as
  the current comparison "where halving every step would take 8
  positions a step".
- Link text "Long live queries as model jobs" keeps its anchor
  `core.md#long-live-queries-as-model-jobs-mitcad2540` (another topic
  file).

Every other fact is in the new text. "A part …" examples written with
"component" (house terms).

#### Interference checks kept in the document (mitcad#2664)

Kept in: Interference checks kept as analyses (all of it); Interference
checks (the intro sentence on what the names are).

- "(mitcad#2664)" in the heading and the link text "[mitcad#2685]":
  ticket numbers only (the link points to "Interference where the design
  places the bodies").
- "A body's occurrence that is gone (deleted, or placing another
  component since) is said the same way, after the gone bodies: "the
  occurrence of one of its bodies is not in the design at the timeline
  marker: edit the check to choose its bodies again", "the occurrences
  of 2 of its bodies …"": contradicted by the code and by the other
  fragment; replaced by what the code does (counted with the gone bodies,
  in their words). See decisions-E.md.
- "Moving an occurrence into another component (`reparent_occurrence`)
  takes the paths through it along": merged with the same fact of the
  next section ("rewrites the kept paths through it"), kept once in the
  *Reparenting* bullet.
- Tests: "a body added since left out of it" rewritten "a body added
  after it" (same fact).

Every other fact is in the new text.

#### Interference where the design places the bodies (mitcad#2685)

Kept in: Interference where the design places the bodies; Interference
checks kept as analyses (the stored form of a kept body, the gone
occurrence, reparenting).

- "(mitcad#2685)" in the heading: ticket number only.
- "(the bodies the check took before, each where it is placed; …)":
  history; kept as "each where it is placed".
- "so checks kept before read as they were": history; kept as the design
  file rule "A design file whose check lists plain uids only reads as it
  is".
- "A design with only root bodies answers as before": history; kept as
  "answers without `occurrences` and `occurrence_names`" (what "before"
  meant, from the pair fields of the same paragraph).
- "The minimum volume and a model job's Cancel work as before": history;
  kept as "The minimum volume counts as for any check, and a Cancel of
  the model job rejects it".
- "While a kept body's occurrence no longer places its component (the
  occurrence deleted) the body counts as gone ("one of its bodies is not
  in the design at the timeline marker")": kept, merged into the *A body
  that is gone* bullet of Interference checks kept as analyses.
- "Moving an occurrence to another parent rewrites the kept paths
  through it": duplicate of the *Reparenting* bullet in Interference
  checks kept as analyses.
- Tests: "kept checks (old and new form)" rewritten "(plain uids and
  bodies at occurrences)"; "a root-only design answering as before"
  rewritten "answering without occurrences".

Every other fact is in the new text.
