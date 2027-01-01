# Assemblies

The model API reference of components, occurrences, joints, motion, flexible parts, positions, exploded views and interference. [README.md](README.md) lists every topic file.

## Components and occurrences

The design is a root component (`C0`, named `Root` until renamed); other
components (`C1`, …) are placed in it, or in each other, by occurrences
(`O1`, …, named `<component>:<n>`, e.g. `Plate:2`). Code:
`core/model/src/assembly.rs`, commands in `core/model/src/document/components.rs`,
their JSON in `core/model-api/src/components.rs`. Examples:
`tools/cli/tests/f6_*.json`. The commands and queries are in [Component
commands and queries](#component-commands-and-queries).

- **One timeline.** Every feature belongs to a component: the active one
  when it is added (or `component` of `add_feature`). A feature works on
  the bodies of its own component, in that component's coordinates: a
  body of another component fails the feature (`body F3.b0 (from
  Extrude2) belongs to Component1; …`), and a sketch or construction
  geometry of another component is refused when the feature is added.
  Sketch planes and projections, and a combine's tools, may name another
  component's geometry with where it was picked ([Geometry of other
  components](sketch-projections.md#geometry-of-other-components)).
- **Shared definitions.** A component's bodies are built once, in its own
  coordinates; every occurrence shows them placed by its transform, and a
  component placed in another is placed again with every occurrence of
  that one. The `bodies` query lists the definitions, the `instances`
  query the bodies as placed in the design. For display, draw each
  instance's `body_shape` moved by its `transform`.
- **New components.** `create_component` makes an empty one placed in the
  active component. `new_components` of [extrude and
  revolve](solid-features.md#new-bodies-and-new-components) makes one for
  each selected area. The operation `new_component` of extrude, revolve,
  the primitives and base features, and combine's `new_component`, make a
  component placed in the feature's component (identity; beside it when
  its design policy takes no components, [Design policy](core.md#design-policy)), named
  `Component<n>`, holding the bodies the feature creates (a combine: its
  target); editing the operation away removes it (refused while something
  was added to it), and deleting the feature deletes it unless something
  else is in it. `components_from_bodies` adds, per body, a
  `component_from_bodies` feature in the body's component: the body moves
  into a new component named after it, where it is, keeping its id and
  name; later features on it belong to that component. The features
  that made a body can move into a component with it instead
  ([Moving features into components](#moving-features-into-components)).
- **Placements.** An occurrence's transform is rigid (rows of a rotation
  and a translation, `[[r00, r01, r02, tx], …]`, in its parent's
  coordinates). Timeline features place occurrences of their own
  component: `move_occurrence` moves them, `capture_position` puts them
  at captured placements ([Component features](#component-features-component_from_bodies-capture_position)).
  `set_occurrence_transform` sets an occurrence's own placement while no
  feature before the marker places it, or with `"capture": true` adds a
  `capture_position` feature. A grounded occurrence does not move: the
  command is refused and a feature that would move it fails (`Plate:2 is
  grounded`), except a `move_occurrence` that lists it itself (the
  application's Move/Copy of a grounded BUILD part): it moves there and
  stays grounded at the new place, fixed for the joints after it. The
  occurrences jointed to it before the move stay where those joints put
  them, as with any `move_occurrence`; a grounded member a rigid group
  would take along still fails the move.
- **Copies.** `copy_occurrence` places the same component again (one
  definition). `paste_new` makes a new component, a copy of the
  definition with its history: its features (new ids, their source's
  names, see [Copied features keep their names](core.md#copied-features-keep-their-names);
  references among them follow), their own parameters (copied with their
  expressions; other parameters are shared), the components placed in it
  and, for a component a new-component operation made, that feature. A
  component made from bodies, or linked, is copied as its bodies (a base
  feature), retaining body material, visibility and appearance assignments;
  face overrides follow the snapshot's new face names. The stored
  [properties](parameters.md#properties) of the component, of its bodies
  and of the occurrences placed in it are kept too, each body's on the body
  that stands for it. Both go into the
  active component, which must not be in the copied one.
- **External components.** `insert_component` places another design file,
  or a library's component, in the active component, linked (read only)
  or as a copy with its history ([Inserting a design
  file](#inserting-a-design-file)). Linked components cannot be activated
  or edited.
- **Deleting.** `delete_occurrence` deletes an occurrence; the last one
  of a component deletes the component with its features, the feature
  that made it and what depends on them, and the components only it
  contained (a component made from bodies gives them back to its parent).
  [`remove_component`](#remove-component-remove_component) only ends a
  placement from the timeline marker on and keeps all of that.
  A cut that excludes the occurrence stays: its exclusion is dropped, with
  an `info` notice in the result ([Assembly scope for Extrude
  Cut](solid-features.md#assembly-scope-for-extrude-cut)).
- **Elsewhere.** An occurrence moves to another parent with
  `reparent_occurrence` ([Moving an occurrence to another
  parent](#moving-an-occurrence-to-another-parent)); `set_occurrence_flexible`
  makes an occurrence flexible: its component's joints move in its parent
  for it alone, and its free parts are placed there by the parent's joints
  alone ([Flexible subassemblies](#flexible-subassemblies)).

### Component features: component_from_bodies, capture_position

```json
{"type": "component_from_bodies", "bodies": ["F2.b0"]}
{"type": "move_occurrence", "occurrences": ["O2"],
 "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": 30}}
{"type": "capture_position", "positions": [{"occurrence": "O2",
 "transform": [[1, 0, 0, 0], [0, 1, 0, -50], [0, 0, 1, 0]]}]}
```

- `component_from_bodies`: `bodies` (body uids of its own component). It
  makes a new component, placed where the bodies are, and the bodies move
  into it with their ids and names; `components_from_bodies` adds one per
  body. Its name is `ComponentFromBodies<n>`; the component is named after
  the body.
- `capture_position`: `positions`, each `occurrence` (an occurrence of the
  feature's component) and `transform` (3 or 4 rows of 4 numbers, in the
  occurrence's parent's coordinates). It puts each occurrence at its
  captured placement and is named `Position<n>`; `set_occurrence_transform`
  with `"capture": true` adds one at the marker.
- `move_occurrence` (a feature of [move, align,
  scale](solid-features.md#motions-of-a-move), shown here as context) takes
  the motions of `move` (rigid ones only) and is named `Move<n>` like moves
  of bodies; its points and axes may be on other components with the
  occurrence they were picked in (`from_occurrence` …), a point on a moved
  occurrence where it was before the move; its optional
  `parent_occurrence` is the occurrence of its component (the moved
  occurrences' parent) they were picked through, which root-level points
  are taken through. Its free move by values and its pivot: [Free Move by
  values](#free-move-by-values), [Free Move's Pivot](#free-moves-pivot).

### Component commands and queries

| Command | Fields | Result |
|---|---|---|
| `create_component` | `name` (optional; default the next `Component<n>`), `transform` (optional; default the identity), `activate` (default true), `policy` (optional: a preset name, built in (`hybrid`, `part`, `assembly`), stored by the project's design policy or the user's own, or an object of settings over the general defaults; the general defaults when left out; [Design policy](core.md#design-policy)) | `component`, `occurrence`, `name`; `placed_in`, `instead_of`, `placement_warning` when it went beside an active component that takes no components ([Design policy](core.md#design-policy)); `first` (true) when it is the only occurrence of the component it went into ([The first inserted occurrence grounded](#the-first-inserted-occurrence-grounded)) |
| `components_from_bodies` | `bodies` (body uids) | `components`, one per body: `feature` (its `component_from_bodies`), `component`, `name` |
| `activate_component` | `component` (uid or name; `C0` the root), `opening` (default false: one undo step; true: as the document opens, with no undo step and no new revision, see [Activating and renaming components](#activating-and-renaming-components)) | `component`; with `opening` also `previous`, the component that was active |
| `rename_component` | `component` (uid or name), `name` (unique); or `formula` instead of `name` (not both): a text formula the name follows ([Names by formulas](core.md#names-by-formulas)) | `renamed_body`: `uid`, `name` of the body renamed with it, or null (always null with `formula`); with `formula` also `name` |
| `ground_occurrence` | `occurrence`, `grounded` (default true; false frees it) | none |
| `set_occurrence_visible` | `occurrence`, and `visible` or `expression` (one of the two): `expression` is a condition the occurrence is shown while it holds (`Holes == 'Yes'`, `w > 40 mm`), `""` removes it ([Bindings](core.md#bindings-values-from-expressions)) | none; undo step `Hide Plate:1` / `Show Plate:1`, with `expression` `Show Board:1 When` |
| `set_occurrence_transform` | `occurrence`, `transform`, `capture` (default false: its own placement; true: a `capture_position` feature at the marker) | `feature`: the capture, or null |
| `fold_occurrence_move` | `feature` (a `move_occurrence` feature) | `deleted`: the Move; `occurrences`: each component it moved, `occurrence`, `name`, `transform` (its own placement now, rows); undo step `Keep as Placement: Move1` |
| `copy_occurrence` | `occurrence`, `transform` (optional; default where the copied one is in its parent) | `occurrence`, `name` |
| `paste_new` | `occurrence`, `transform` (optional; default where the copied one is in its parent) | `component`, `occurrence`, `name` |
| `delete_occurrence` | `occurrence` | `deleted`: features; `notices` for the cut-scope exclusions it dropped. What a joint that goes with it placed stays where it is, with what is joined to it, a move of it on the timeline taken into account ([What stays when a joint goes](#occurrences-and-placements-in-commands)) |
| `insert_component` | `path` (a design file) or `library` (a library's component: `id`, `url` (left out: any installed library of that id), `rev` (a tag or a commit; left out: the newest installed), `component`, `config` (the row to start from; left out: the design's default row), `standard` (the standard it is named by when its row names several); [Library parts](linked-designs.md#library-parts)), `link` (default true: linked, read only; false: a copy of its design with its history), `transform` (default at the origin), `name` (default, linked: the design's component name, else the file's name, [The names of linked components](linked-designs.md#the-names-of-linked-components); a copy: the file's name; a library's component: its designation), `base` (directory of relative paths), `mount` (placed by a mount frame instead of `transform`, [Mount frames](linked-designs.md#mount-frames)), `modeled_threads` (default false; a library's component: its threads modeled, [Modeled Threads](linked-designs.md#modeled-threads-of-a-library-component)), `parameters` (linked with options: {option: a number (mm or rad), `true`/`false` for a boolean option (1/0), a text option's text, or an expression of this design's parameters}; `{}` still makes a component whose options can be set later; [Options of inserted components](parameters.md#options-of-inserted-components)), `config` (with `path`, linked: a row of the design's configuration table, alone (as `parameters: {}`) or with `parameters`; an unknown row is refused with the rows; not with `library`, whose row is `library.config`), `parts` (chosen parts of a design file: `occurrences`, paths from the design's root, and `bodies`, uids of its root's bodies; [Linked parts of a design](linked-designs.md#linked-parts-of-a-design); with `"link": false` a copy of those parts, [Copy and Paste of bodies between designs](solid-features.md#paste_bodies)), `copy_into_project` (default false: a linked file outside the project copied into it first, [Linked designs from outside the project](linked-designs.md#linked-designs-from-outside-the-project)), `show_origins` (the new component's origin and joint origins shown; left out: hidden for a library's component, shown for a design file's), `ground_first` (default false; the application's interactive inserts: a free placement into an active component with no occurrences yet is grounded as the base, [The first inserted occurrence grounded](#the-first-inserted-occurrence-grounded)) | `component`, `occurrence`, `name`, `bodies` (the new component's), `frames` (its mount frames: `name`, `kind`, `joint`, `pitch`, `cells`, `footprint`, `feature` (the joint origin), `occurrence`), `joint` and `joint_name` (a mount placement's, else null), `mount` (what the placement did, as `mount_preview` answers); for a component with options (`parameters` or `config`) also `moves`, `refused` and `reused`; a link to chosen parts also `parts` (`occurrences`, `bodies`, `names`, as [Linked parts of a design](linked-designs.md#linked-parts-of-a-design) gives them); with `copy_into_project` also `copied`; `first` (true) when it is a free placement into an active component that had no occurrences; `grounded` (`occurrence`, `name`) when `ground_first` grounded it; with `modeled_threads` `cosmetic_threads` (how many of its threads stay cosmetic) and, with any, `cosmetic_threads_message` |

| Query | Fields | Result |
|---|---|---|
| `components` | | `active`; `design_preset` (`hybrid`, `assembly`, `part` or null, [Presets of new and closed designs](core.md#presets-of-new-and-closed-designs)); `components` (the root first): `uid`, `name`, `created_by`, `link` (path), `library` (a library part's record, or null), `features`, `bodies`, `occurrences` (count), `policy` ([Design policy](core.md#design-policy)), and where they apply `color` (the chosen palette slot, left out for the automatic color, [A component's chosen color](#a-components-chosen-color)), `has_options` (true: options to change, [Options of inserted components in the components query](#options-of-inserted-components-in-the-components-query)), `per_occurrence` ({parameter: text}: a component with options whose source keeps values per occurrence), `variants` (a component with variants: `name`, the Browser entry's; `components`, the family in the design's order), `link_options` (`config`, `parameters`, `row`, `closed`, `error`: [Rows of a design without components](#rows-of-a-design-without-components)); `occurrences`: the tree from the root, each `uid`, `name`, `path`, `component`, `transform` (rows, in the parent, at the marker), `world` (4x4 into the design; inside a flexible occurrence where it is for that one), `grounded`, `visible`, `children`; where they apply `folder` ([Folders of a component's occurrences](#folders-of-a-components-occurrences)), `machined` ([Assembly cuts](#assembly-cuts)), `visible_when`, `dependencies` and `warnings` (a visibility that follows a condition, [Bindings](core.md#bindings-values-from-expressions)); a flexible occurrence also `flexible` and `joint_values` ([Flexible subassemblies](#flexible-subassemblies)) |
| `instances` | `properties` (default false), `hidden` (default false: hidden placements are left out), `shown` (default false: only the placements the view shows, visible and, while something is isolated, in the isolation; not with `hidden`) | the bodies as placed: `path` (occurrence uids), `occurrence` (path name, empty for the root's), `component`, `component_name`, `body`, `name`, `visible`, `transform` (4x4); a piece of a machined occurrence also `machined_from` ([Assembly cuts](#assembly-cuts)); with `properties` the placed body's `volume`, `area`, `center`, `bbox` (`min`, `max`) |

#### Occurrences and placements in commands

- An occurrence is given by its uid (`O3`), its name (`Plate:2`) or its
  path from the root (`Arm:1/Pin:2` or `O1/O4`: the last one).
- A `transform` is 3 or 4 rows of 4 numbers (a 4x4 matrix ends with `[0,
  0, 0, 1]`), or `{"translation": [x, y, z], "rotation": {"axis": [x, y,
  z], "angle": a}}` (both optional; the rotation about the origin comes
  first). The same in `create_component`, `set_occurrence_transform`,
  `copy_occurrence`, `paste_new`, `insert_component`, `insert_board` and
  `pose_occurrence`'s `by`.
- **A rotation's `angle`** is a number in radians or a text with an angle
  unit (`"90 deg"`, `"1.5 rad"`, `"45 deg * 2"`), evaluated once to radians
  and not kept as a parameter (it names none); a text without an angle
  unit (`"90"`) or of another quantity (`"90 mm"`) is refused.
  `{"translation": [16, 0, 76.8], "rotation": {"axis": [0, 0, 1], "angle":
  "90 deg"}}` is the placement of `"angle": 1.5707963267948966`.
- **A placement that cannot be read is refused naming its field** and
  the form it takes, in a command array after its `commands[N]:`:
  `transform: 3 or 4 rows of 4 numbers` (rows of another count or
  length), `transform.translation: 3 numbers in millimeters`,
  `transform.rotation: an object with axis and angle`,
  `transform.rotation.axis: 3 numbers, not all zero`,
  `transform.rotation.angle: a number in radians or an angle with its unit
  ("90 deg")` (after what is wrong with a text: no angle unit, not an
  angle, an unknown name), an unknown field by its name (``transform:
  unknown field `scale`; …``); `pose_occurrence`'s names `by`.
- **Placing by `set_occurrence_transform`.** Without `capture` it sets the
  occurrence's own placement, one undo step (`Move Plate:1`); the
  occurrences a rigid group holds with it move along by the same motion.
  Refused: a grounded occurrence (`Plate:2 is grounded`), one a timeline
  feature before the marker places (`Plate:2 is placed by Move1 in the
  timeline; capture the position instead, or edit that feature`), one
  held in a rigid group with a grounded one (`Plate:2 is in a rigid group
  with Base:1, which is grounded`) and a part of a linked design. With
  `capture` a grounded occurrence and a part of a linked design are
  refused too.
- **Keeping a Move as the placement.** `fold_occurrence_move` (the
  application's Keep as Placement, `core/model/src/document/fold_move.rs`)
  deletes a `move_occurrence` feature and makes the place it gives each of
  its occurrences the occurrence's own placement, all of them or none, in
  one undo step. Nothing moves: the features after the Move find the
  occurrences where it put them, and a free part that a flexible occurrence
  keeps at a place of its own stays there. The parameters the Move owned go
  with it, as when it is deleted. Refused, with nothing changed:
  - an occurrence another feature before the marker places too (`Lid:1 is
    placed by Move2 too; …`: a Move, a captured position, a pattern's copy),
    a grounded one, a part of a linked design and one posed for the session
    (`Lid:1 is posed; reset its pose first`);
  - a feature before the Move that uses where an occurrence is, since it
    would see it moved (`features before Move1 use where Lid:1 is: Joint1.
    …`): a joint, constraint set or rigid group of it, a cut that can reach
    from one component into another, geometry linked between it and another
    component, a pattern of components it is in. What is built inside the
    moved component from its own geometry goes with it and does not count,
    and neither does a suppressed feature;
  - a Move that is suppressed, after the timeline marker or without a
    result, one another feature refers to, and any other feature.
- **Grounding.** `ground_occurrence` grounds an occurrence where it is
  (joints and drags do not move it), or frees it: `Ground Plate:1`,
  `Unground Plate:1`; nothing when it is so already. A part of a linked
  design is grounded as the design grounds it: refused.
- **Copies.** `copy_occurrence` and `paste_new` go into the active
  component (`Paste Plate:2`, `Paste New Plate (1)`). A copy of a flexible
  occurrence is flexible, with its own joint values. What the copied
  features refer to in other components follows as [Links between
  components](#component-links-in-copies-and-moves) says.
- **Deleting.** `delete_occurrence` refuses a copy a Pattern at Points
  made (`edit or delete the Pattern at Points feature to remove its
  copies`) and an occurrence inside a linked component.
- **What stays when a joint goes.** A joint, a rigid group or a constraint
  set that goes with something else places nothing any more: with a component
  it is on (`delete_occurrence`, `build_remove`), with a feature its geometry
  is of (`delete_feature` with `dependents`), with either in `delete_set`,
  with a mount (`build_mount_remove`), or with a member that an edit of a
  spacing set or a timber frame takes away (`build_edit`). What it placed
  stays where it is; the members that such an edit keeps go where it lays
  them out.

  - **With what is joined to it.** So do the components that other joints,
    rigid groups, constraints and motion links join to what it placed, however
    many joints away. Each takes the place it is at as its own transform, in the
    same undo step, so that the joints that are left hold and move nothing. A
    grounded component and a copy that a pattern places stay by themselves, and
    nothing is followed through them.
  - **Parts of a flexible subassembly.** A part of a flexible occurrence that a
    joint of the assembly placed keeps its place as that occurrence's own
    placement of it, and what is joined to that part stays with it, also when
    the flexible occurrence is grounded.
  - **A joint deleted itself** (its own `uid` in `delete_feature` or
    `delete_set`) lets what it placed go back where it was placed.
  - **A joint left broken** by an update of a linked file or a library part, or
    by other options, keeps everything in place the same way ([Linked faces
    followed on a reread](linked-designs.md#linked-faces-followed-on-a-reread)).

  Code: `core/model/src/document/joined.rs` (`Joined`: what is joined to what),
  `core/model/src/document/delete_set.rs` (`Document::held_sides`,
  `DocState::hold_sides`). Tests: `delete_joined_feature_tests` and
  `flexible_free_parts_tests` (`core/model-tests/joints`),
  `remove_placed_on_tests` (`core/model-tests/build-frames`),
  `cli.library_part_faces` (the first change of a component's options).

#### Undo steps, visibility and the design file

- Each command is an undo step (`New Component Plate`, `Ground Plate:1`,
  `Hide Plate:1`, `Paste Plate:2`, `Paste New Plate (1)`, `Insert
  part.mitcad`, …); hiding, renaming and activating recompute nothing.
- **Showing and hiding.** `set_occurrence_visible` shows or hides an
  occurrence with what it contains. `visible` and `expression` are
  alternatives: both are refused (``` `visible` and `expression` are both
  given: give the value, or the expression it follows ```), and so is
  neither (`` set_occurrence_visible needs `visible` or `expression` ``).
  Setting the value by hand removes the condition in the same undo step
  (`Hide Board:1`); an empty `expression` removes it and keeps the value it
  gave (`Clear Show When of Board:1`); the same expression again is no
  undo step. The condition is checked when set and the visibility follows
  the parameters after every command ([Bindings: values from
  expressions](core.md#bindings-values-from-expressions)).
- The text report (`mitcad-cli info`) lists the components and the placed
  bodies.
- Design file (version 2 and later), when there are components:
  `root_component` (the root's name when renamed), `components` (`uid`,
  `name`, `created_by`, `link`), `occurrences` (`uid`, `component`,
  `parent`, `number`, `transform` rows unless the identity, `grounded`,
  `"visible": false`), `active_component`, and a feature's `component`
  when it is not the root. Files without them load with every feature in
  the root component.

#### Activating and renaming components

- **Activating.** `activate_component` makes a component the active one:
  new features, components and occurrences go into it (undo step
  `Activate Bracket`; nothing when it is active already). Refused: a
  linked component, a component of a design linked with its components
  (``… is linked from …; it changes only with that file``) and the
  assembly around a design edited in place.
- **`opening`.** With `"opening": true` it activates the component as the
  document opens: no undo step and no new revision, so the document stays
  as modified as it was and the undo and redo steps stay as they were, and
  nothing is recomputed. The application activates so the component a
  design read from a file stores as active, which checks that it can still
  be active, and the root of an import. Saving stores the component active
  then.
- **Renaming a component renames its body:** a component (not the root)
  with exactly one body at the marker whose name is still a default one
  (the generated `Body<n>`) gives the body its new name too, in the same
  undo step, unless another body already has that name. So does a body
  named as the component is now (the body took the
  component's name when it was made, or was renamed with it): renaming
  Bracket to Bracket2 renames its only body Bracket to Bracket2; not a
  body a formula names, nor in a linked component. Any other name the user
  gave a body is never renamed. The reply's
  `renamed_body` names it (null when no body was renamed), so the
  application refreshes the browser and the timeline without asking
  again.
- **A name or a formula.** A name is unique and not empty (`the component
  name is empty`, `a component is already named Bracket`). A typed name
  takes the place of the component's formula, also the same name typed
  over a formula's value. A `formula`'s value becomes the name and follows
  its parameters; refused when it cannot be evaluated, gives an empty name
  or one another component has ([Names by
  formulas](core.md#names-by-formulas)).

#### Inserting with options, and through MCP

- **`reused`.** An insert with options places another occurrence of a
  component the design has, instead of making a new one, when that
  component is of the same source, version and values (bound values
  compared by expression; with `name`, only one of that name): `reused`
  is then true. Chosen parts (`parts`) always make a component of their
  own.
- **Refused:** `path` and `library` both or neither (`insert_component
  needs a path or a library part, not both`); `config` with `library` (``a
  library part's row is its `library.config`; `config` is a linked design
  file's row``); `parts` with `library` (`` `parts` chooses parts of a
  linked design file; one part of a library design of several parts is
  `library.part` ``); `parameters` or `config` with `"link": false` (`a copy has
  the design's own parameters: insert it linked to give it options, or
  change the copy's parameters`).
- **Class.** `insert_component` with a design file is a file IO command;
  with `library` alone (none of `path`, `base`, `copy_into_project`,
  `parts`) it is the model's own (`command_class_with`,
  `core/model-api/src/classes.rs`). MCP runs it only so: a component of a
  library installed in MitCad, read from this computer and never fetched;
  `path`, `base`, `copy_into_project` and `parts` are refused, and so is a
  library that is not installed (its refusal names the subscription that a
  [library for subscribers](linked-designs.md#libraries-for-subscribers)
  needs). The `installed_libraries` query (`search` finds a component)
  lists what it can name; the `configure` query with `library` reads the options
  before, `set_component_parameters` changes them after.

#### Options of inserted components in the components query

- `has_options` is true on a component with options to change: a library
  part or a linked design inserted with options (a derived part made with
  `parameters`, a BUILD part, or a design linked with its components and
  options) whose source design has a published parameter (a field of its
  `form`) or a configuration option; left out on any other component
  ([Which components have
  options](parameters.md#which-components-have-options)).
- `source_failures` is on a placed part or linked design whose source has
  features that failed while others of its bodies are here: `source`,
  `feature`, `failures` ([Failed features of a placed part's
  source](linked-designs.md#failed-features-of-a-placed-parts-source)).
- `per_occurrence` and `variants`: values an occurrence keeps of its own
  and the family of a component's variants, which the Browser shows as one
  entry ([Options of inserted
  components](parameters.md#options-of-inserted-components)).

### Free Move by values

A `move`'s, `move_occurrence`'s and `move_face`'s `transform` takes
`free_values`: a free move kept as its distances and angles, so that a
parameter or an expression in them stays and a change of the parameter
moves again (Move/Copy's and Move Face's Free Move give it). The features
are [move, align, scale](solid-features.md#motions-of-a-move)'s; this is
context.

```json
{"type": "move", "bodies": ["F2.b0"],
 "transform": {"type": "free_values", "x": "dist", "y": 0, "z": "dist / 10",
               "x_angle": 0, "y_angle": 0, "z_angle": "90 deg",
               "pivot": [30, 20, 10]}}
```

- `x`, `y`, `z` (mm) and `x_angle`, `y_angle`, `z_angle` (radians, or a
  text with a unit) are value slots (`transform.x`, `transform.x_angle`,
  ...), each a number, a parameter's name or an expression, registered
  and resolved as Translate's `translate_xyz` values are.
- The motion is `p -> A R Aᵀ (p - pivot) + pivot + A (x, y, z)` with
  `R = Rz Ry Rx`: turned about X, then Y, then Z (right-handed, about the
  pivot), then moved, as the panel's handles show it.
- `pivot` (optional, the origin when left out) is in the coordinates of
  the feature's component, as a `free` matrix is; the panel writes the
  middle of what moves where the feature finds it.
- `axes` (optional, the rows of a rotation, the identity when left out)
  is written only when the coordinates under the feature are turned:
  Reorient Design and a move of the occurrence into another component
  (`reparent_occurrence`) turn the pivot and the axes and keep the values
  and their parameters, so the motion stays the one they gave. Axes that
  are not a rotation are refused: `a free move's axes must be a rotation`.
- A `free` matrix is read and kept (the `.f3d` import's moves, design
  files that hold one); the panel's edit gives the stored matrix back
  unchanged while its values are as loaded, and writes `free_values` once
  one changes. A `move_occurrence` of several occurrences by `free_values`
  is a Move by values and cannot be split by `reparent_occurrence`, as
  `translate_xyz` cannot.

App: `app/commands/MoveCommands.cpp` (`transformOf`, `loadTransform`,
`setFreeValues`, `splitFreeMoveRolledBack`), the Move Face summary
(`MoveFaceText.cpp`, `turn 30 deg about X, translate (50, 0, -2) mm`).
Model: `core/model/src/features/moves.rs` (`MoveSpec::FreeValues`,
`free_values_transform`, `free_values_carried`), `reorient.rs`
(`turn_move`), `document/reparent.rs` (`motion`). Tests:
`core/model-tests/features-construction/src/free_values_4583_tests.rs`
(a 50 mm parameter set to 100 mm, typed expressions, angles in the
panel's order, a curve and a copy, an occurrence in a nested component,
Move Face, undo and redo, saved and reopened),
`a_free_move_by_values_keeps_its_values_when_the_design_turns`
(`files-designs`), `a_free_move_by_values_goes_whole_with_its_parameters`
(`assembly`),
`tools/ui-move-free-parameter-test.sh`.

### Free Move's Pivot

A `free_values` transform ([Free Move by values](#free-move-by-values)) of
a `move` or a `move_occurrence` keeps what its pivot is (the middle, a
component's origin or a point), so that Move/Copy's and Pose Component's
panel opens with the same **Pivot**:

```json
{"type": "move_occurrence", "occurrences": ["O1"],
 "transform": {"type": "free_values", "x": 5, "y": 0, "z": 0,
               "x_angle": 0, "y_angle": 0, "z_angle": "90 deg",
               "pivot": [100, 0, 0], "pivot_kind": "component_origin"}}
{"type": "move", "bodies": ["F2.b0"],
 "transform": {"type": "free_values", "x": 0, "y": 0, "z": 0,
               "x_angle": 0, "y_angle": 0, "z_angle": "90 deg",
               "pivot_kind": "point", "pivot_point": "F3"}}
```

- `pivot_kind`: `middle` (the default, left out when written; a free move
  without `pivot_kind` is one), `component_origin` or `point`. With
  `middle` and `component_origin` the pivot is `pivot`'s numbers: the
  panel writes the middle of what moves, or the origin of the first moved
  occurrence where it is placed in the feature's component (for bodies the
  origin of the feature's component).
- With `point`, `pivot_point` is the pivot: a point reference as Point
  to Point's `from` (a vertex, a construction or sketch point, the
  origin, a circular edge for its center), with `pivot_point_occurrence`
  when it was picked in another component's occurrence. The model
  resolves it where the feature finds it, so the move follows the point
  when it moves; `pivot` is not used. A preview reports the resolved
  point for the panel's handles, `"motion": {"type": "free_pivot",
  "pivot": [x, y, z]}` (the feature's component's coordinates), and
  Save as Component freezes a point of another component as the fixed
  point there, as it does Point to Point's points.
- Refused in words: `a free move about a point needs its pivot point`
  (`point` without `pivot_point`) and `a free move has a pivot point only
  when it turns about a point` (`pivot_point` with another kind).
- Move Face's Free Move has no Pivot: its panel edits only a free move
  about the middle.

Model: `core/model/src/features/moves.rs` (`FreePivot`,
`MoveSpec::FreeValues`, `MotionBasis::FreePivot`),
`document/save_component.rs`. Tests:
`core/model-tests/features-construction/src/free_pivot_4926_tests.rs`
(a picked point turns the block about it and the move follows the point
when it moves, the preview's report, saved and reopened; a component
turned about its origin and moved in one move, an empty one in a turned
parent too; the refusals) and the UI
test `ui-move-free-pivot` (app/COMMANDS.md, "Move/Copy's Free Move:
Pivot").

### A component's chosen color

The application gives every component other than the root a color of its
component palette (eight colors; which palette is a preference of the
application, not of the design): automatically by the component's place
among the components, or the one chosen for it in the Browser's Color ▸
menu. The chosen one is stored with the component as a slot of the
palette, 0 to 7, so that it follows the palette the user has chosen. The
component's Browser rows, timeline band, Component Colors and section caps
take it.

| Command | Fields | Result |
|---|---|---|
| `set_component_color` | `component` (uid or name; not the root), `color` (the palette's slot, 0 to 7; null or left out: the automatic color again) | `component`, `color` |

- `{"cmd": "set_component_color", "component": "C2", "color": 3}` chooses
  it; `"color": null` gives the component its automatic color again. One
  undo step (`Color of Bracket`, `Reset Color of Bracket`); the same color
  again changes nothing. Refused: the root (`the root component keeps its
  own color`) and a color outside the palette (`a component's color is one
  of the palette's 8, 0 to 7`).
- The `components` query lists the chosen color as `color` (left out while
  the component has its automatic one). The design file keeps it with the
  component (`"color": 3`; a design file with one outside 0 to 7 does not
  open); a rename keeps it, and a copy of the component takes it along,
  also one that Paste New makes as its bodies (a linked component, one made
  from bodies).
- `update_link` (Update Link, Update All Links) keeps the chosen colors of
  the linked component and of the components made for the design's
  components it keeps; a component it removes goes with its color, and
  Undo of the update gives it back.
- A design exported as a script sets it with `set_component_color` after
  the components' policies. The application gives a variants' family (one
  component to the user) its first component's color, and its Color ▸ sets
  it there.

Code: `ComponentDef::color` (`core/model/src/assembly.rs`),
`Document::set_component_color` (`core/model/src/document/components.rs`),
`core/model/src/file/v2.rs`, `core/model-api/src/components.rs`. Tests:
`core/model-tests/assembly/src/component_color_tests.rs`,
`core/model-tests/links/src/link_color_tests.rs`,
`core/model-tests/appearance/src/pasted_component_material_6740_tests.rs`.

### Selectable of a whole occurrence

`set_selectable` ([Selectable bodies and
sketches](app-and-agents.md#selectable-bodies-sketches-and-occurrences)) also takes an
occurrence alone, with neither `body` nor `sketch`: `{"cmd":
"set_selectable", "occurrence": "O1", "selectable": false}`, a component
row's **Selectable**. Undo step `Make Part:1 Unselectable` / `Make Part:1
Selectable` (the occurrence's name) unless nothing changes; nothing
recomputed; an empty path or one that is not placed is refused.

- The application's view picks nothing that occurrence places: its
  component's bodies and sketches and those of the occurrences inside
  it, whatever their own entries say. The other occurrences of the
  component keep theirs.
- Turned selectable again, the occurrence's own entry and every entry
  inside it go in the same undo step: a body's or a sketch's entry in that
  occurrence and any entry of an occurrence inside it
  (`Unselectable::within`), so that the view picks all it places again.
  Nothing changes, and no undo step is made, while none of them is there.
  Turned off, only its own entry is added; those inside it stay.
- Kept as the other entries are: `"display": {"unselectable":
  [{"occurrence": "O1"}]}` in the design file, the `document` query's
  `display.unselectable` while the path is placed. The sketch tools' body
  geometry (`plane_geometry`) leaves the occurrence's bodies out
  (`body_unselectable`).

Code: `core/model/src/document/selectable.rs` (`Unselectable::is_occurrence`).
Tests: `core/model-tests/assembly/src/selectability_tests.rs`; the
application's view's **Selectable** and the component row's entry:
[app/COMMANDS.md](../../../../app/COMMANDS.md), "Selectable components and
the view's Selectable".

### Ids of deleted items after a reload

A deleted feature's, occurrence's or component's uid is not given out
again, also after a save and a load. In a session the counters only grow;
the design file keeps them as `next_feature`, `next_occurrence` and
`next_component` (numbers) where they are not one past the largest uid
listed, which is what happens when the last feature, occurrence or
component was deleted. So what keeps a reference to a deleted one on purpose never attaches to a new feature or
occurrence: a plate item whose body or occurrence is gone ([Print
plates](printing.md#print-plates): it stays `missing`), a comment on a
deleted feature or its body ([Comments](app-and-agents.md#comments): it
stays orphaned) and a base view's recorded bodies.

- Read as the larger of the stored number and one past the largest uid
  listed; a file without them counts on from the largest, and the
  references it keeps stay as they are.
- A number in the top reserve of its type is refused as the ids are:
  `next_feature: invalid feature id F… (at most F…`.
- Builds that do not know them handle them as
  [fields of a newer MitCad](documents.md#fields-of-a-newer-mitcads-design): opened with
  the warning, dropped by a save over the file.

An undo does not give them out again either once a saved file has had
them: a sketch added and saved, the addition undone, then another
sketch added has the next uid, and `next_feature` keeps the first one's
from it in the file saved then. So a design that links the skeleton keeps
the first sketch's geometry while it uses it, says that the skeleton no
longer has it, and takes the other one beside it. Likewise a
component: `Lid` added to an assembly and saved, the addition undone,
then `Box` added, comes into a design that links the assembly with its
components as a new component, without the color or material set there on
the `Lid`. A feature, an occurrence or a component added and undone
between two saves leaves the design unmodified and its file as it was.

Nor does an older version restored (`restore`), or opened and saved over the
design: its next feature, occurrence and component take no number that the
replaced file's had, and nothing else of the version changes. So with `Lid`
only in the later version, `Box` added after the restore comes into the
design that links the assembly as a new component too. A new design, one
that was never in a file, is no version of the design whose file it is
saved over: it is numbered as anywhere else, so a script that makes a design
again gives it the same numbers each time.

`add_feature` with a `uid` still gives the feature that uid. Code:
`core/model/src/document/parameter_numbers.rs`, and
`core/model/src/file/parameter_numbers.rs` for a file that is replaced.

Tests: `core.model.print` (`print_plates_tests.rs`: a body item and an
occurrence item of a deleted last feature and occurrence stay missing
after a save, a load and a new box or placement, which print unplaced),
`core.model.files` (`file_tests.rs`: the numbers written only when
needed, read back, refused in the reserve), `core.model.links`
(`skeleton_feature_undo_6877_tests.rs` and
`linked_component_undo_6879_tests.rs`: undone after a save, in the
design that links it; `linked_component_restore_6880_tests.rs`: an older
version restored or saved over it, and a new design over it), `core.vcs`
(`core/vcs/src/tests/next_numbers_6880.rs`: through the version history).

## Inserting designs as components

`insert_component` ([its entry](#component-commands-and-queries)) places
another design file, or a library's component, in the active component.

### Inserting a design file

- **Linked or a copy.** Linked (default), the design comes in as a
  read-only component whose bodies are a base feature holding the file's
  visible bodies as that design places them (its link: `path`, a digest of
  the text and the feature). With `"link": false` it is a copy of the
  file's design with its history (its root becomes the new component; its
  user parameters come along, renamed `name_1` when the name is taken).
  Linked components cannot be activated or edited.
- **Components of the design.** A whole design that has components keeps
  them, with its joints and grounding, read only ([A design linked with
  its components](linked-designs.md#a-design-linked-with-its-components)).
  A design whose root holds nothing of its own and one component, as a
  new design does, comes in as that component, without the root's level,
  linked or a copy ([A one-component design
  inserted](#a-one-component-design-inserted)).
- **Reading links again.** `update_links` (with the design file's
  directory as `base` for relative paths; its entry: [Linked designs read
  again while open](linked-designs.md#linked-designs-read-again-while-open))
  reads the linked files again and takes the bodies of those that changed,
  answering a line per component read in `messages`; a missing file keeps
  the saved bodies. Callers run it when they open a design (no undo step;
  what changed is a load warning).
- **Only files in the project are followed** (for a design in no project:
  its folder and the folders in it): a link whose path is absolute outside
  it, or whose `..` leads out of it, is not read at all, and its component
  keeps the saved bodies with the message, in words and with no path,
  "<component>: the file is outside the project, so the link is not
  followed and it keeps the bodies saved with the project; to follow it,
  move the file into the project, or make the folder that holds both a
  project (File › New Project…), then Update Link". Without `base` no
  link is followed ("…: the design is not saved yet, so the link is not
  followed…").
- **Paths recorded relative.** So that links stay followed,
  `insert_component` records a file in the project by its path relative
  to `base` (`../parts/plate.mitcad`, with `/`), whatever form `path`
  had; a file outside the project keeps `path` as given, and its link is
  not followed when the design opens again, unless `copy_into_project`
  copies it in first ([Linked designs from outside the
  project](linked-designs.md#linked-designs-from-outside-the-project)).
- **Materials.** Linked or a copy, the inserted bodies are made of the
  materials their source design gives them and show its appearances, and
  a linked one follows a change of them when it is read again ([Materials
  of inserted
  components](linked-designs.md#materials-of-inserted-components)).
- **What a copy brings** besides the features and parameters: what the
  copied components have. The names of their bodies and the formulas of
  names, split bodies' pieces, sketch blocks, image references, decals,
  annotations, mass overrides, construction sets and timeline groups are
  copied as [Copied features keep their
  names](core.md#copied-features-keep-their-names) says; their drawings,
  properties, materials and looks, conditions, Flat Patterns, light bulbs,
  the folders of their sketches and construction geometry and purchased
  items come along too. So does the join tolerance of an
  imported design: its features are made in the copy as they were there,
  and the design's own joins stay as they are ([Join tolerance of imported
  designs](solid-features.md#join-tolerance-of-imported-designs)). An image reference, a decal, an
  annotation or a mass override that leads to something outside the copy
  is left out, and the answer's `link_messages` says so in words, a line
  for each kind (`an annotation of the inserted design is left out: it
  refers to geometry that is not in the copy`). With `parts`, what belongs
  to the parts not chosen goes with them; an annotation between a chosen
  part and one that is not is left out and said.
- **What a copy leaves behind** on purpose, as it belongs to the design it
  was made in: named views, Display States, explode views, selection sets,
  analyses, comments, the direction of gravity, motion studies and contact
  sets, simulation studies, assembly Positions, CAM, print plates with
  their filament changes, nozzles and purge volumes, the configuration
  table, parameter groups and forms, property forms, the design's own
  symbols, point clouds, the drawing book, render settings, Design
  Instructions, and the notes of an import and acknowledged warnings. A linked
  component in the copy keeps its bodies and its link, but not the record of
  what it took beyond its file: the next update of the link reads it again
  ([Linked designs read again while
  open](linked-designs.md#linked-designs-read-again-while-open)). The
  timeline's entries of the components made or pasted in that design
  ([When components were made and
  copied](#when-components-were-made-and-copied)) stay there too: the
  insert has one entry of its own, for the component it placed.
- **The configuration of a copy** is the one active in the inserted
  design's file: a copy has the parameters as the file has them, whatever
  the table's `default` row, and without the table no other row can be
  chosen in it. `config` and `parameters` are refused with
  `"link": false`; a library's component is copied in the row asked for.
- **Copies made before** bodies kept their names have generated names, which
  cannot be told from the design any more: insert the design again, or
  rename the bodies. A sketch of such a copy whose block did not come along
  opens and solves as it is, keeping the block's shape; Explode Block and
  Edit Block refuse it (`there is no block 3`), and a block made later never
  takes the number it names.

### A one-component design inserted

Every new design keeps its work in Component1 under the root.
`insert_component` places such a design's one component directly, so
that the inserted design does not arrive with a level of its own (the
inserted component, then Component1 inside it):

- **Which designs.** The design's root holds no feature of its own (no
  body, sketch, feature or construction geometry, none suppressed or
  rolled back either), no drawing of its own, and exactly one occurrence,
  of a component placed only there that is neither linked, a library part
  nor made by a feature. A new design with its work in Component1 is one.
  A design with root content or with two components or more keeps its
  root, and so do chosen parts given with the insert (`parts`, [Linked
  parts of a
  design](linked-designs.md#linked-parts-of-a-design)). A
  design linked with options or in a row, and a library's component, of
  that shape come in as their one component too.
- **What comes in.** One occurrence of a component named after the
  design (`name`, else the file's name), holding Component1's content: a
  copy (`"link": false`) has its features, parameters, the components
  placed in it and their joints; linked, its bodies are the linked
  component's base feature and the components placed in it come along
  inside it, with their joints and grounding, as [A design linked with
  its components](linked-designs.md#a-design-linked-with-its-components)
  describes (the link is kept in that form, also when Component1 holds no
  components). Parts chosen afterwards for such a link (`set_link_parts`)
  keep their paths from the design's root (`Component1:1/Key:1`; choosing
  `Component1:1` chooses all of it) and prune what is below Component1;
  its envelopes are made in Component1's coordinates. The component takes
  Component1's policy; a copy also takes its material and properties, as
  a copied component does.
- **Where.** The occurrence's placement is the insert's (`transform`)
  composed with Component1's placement in the design: a part the design's
  root places at (0, 0, 10) inserted at (5, 0, 0) is at (5, 0, 10), where
  it was in the design. A mount placement (`mount`) uses the design's
  mount frames in Component1's coordinates.
- **References.** Joints, parameters and references into the inserted
  design go as they go into Component1, without the wrapper level: a
  joint of the parent on a part inside it names `"part:1/Key:1"`, not
  `"part:1/Component1:1/Key:1"`. The link records what it stands for in
  its `tree`'s `top` (`component` and `occurrence`, the design's uids, and
  `placement`, Component1's placement there).
- **Read again** (`update_link`, `update_links`, opening the design, Edit
  in Place taken back): while the design keeps that shape it is read as
  its one component again; a new placement of the component in the design
  moves the occurrences of the linked component with it, moves made here
  kept. Once the design has root content or a second component, its whole
  structure comes in ([When the inserted design gains a second
  component](#when-the-inserted-design-gains-a-second-component)). A link
  that came in with its root stays so when the design later has one
  component again.
- **Edit in Place** of such a link gives the design the assembly around
  it in the design's root coordinates (through Component1's placement).
- A new design opens with Component1 active.

#### When the inserted design gains a second component

Once the design has root content or a second component, the linked
component stands for the design's root again (its occurrences move by the
inverse of Component1's old placement, so nothing moves in the view),
Component1 and the other components come in inside it, and the references
to its parts follow them. The update's messages say `part changed its
structure: part.mitcad now holds more than its one component, so it
comes in with its root and components as the file has them; the
references to its parts follow them`; when some could not follow, the
line ends `the references to its parts follow them except these, which
may need to be picked again: …`, naming each with why.

Component1 gets a component of its own inside the linked one, placed where
the design places it; the base feature of its bodies and the joints made
for its own go into it as they are (their uids, bodies and face names
stay), and the linked component gets a new base feature for the root's
bodies. Every path of this design through an occurrence of the linked
component then takes Component1's occurrence after it, so that it names
the same part and the same geometry:

- a path to a part placed in Component1: `"part:1/Key:1"` becomes
  `"part:1/Component1:1/Key:1"`, as Reparent Occurrence rewrites a path
  through a moved occurrence (`plan_reparent`): joints, joint origins,
  as-built joints, constraint rows, bound lengths and edge frames;
  sketch planes and projections, links of modelling features (extrude,
  revolve, sweep, split, combine, derive, body transfer, construction
  geometry, seats, Flex), cut scopes, Envelopes; section and draft
  analyses, Isolate, contact sets, annotations, drawings' views and
  picks, print plate items, comments, selection set members, point
  clouds and explode views; and, as nothing leaves its component here,
  also what Reparent Occurrence itself refuses: Pattern at Points'
  sources, target and anchor points and context, with the occurrences it
  made (they keep their uids, so the same copies stay at the same points),
  the points and axes a Move, a Move of occurrences or a Move Face picked
  in occurrences, and motion links' picked geometry;
- a path that ends at the linked occurrence and names the geometry of
  its own bodies (Component1's): `"part:1"` becomes
  `"part:1/Component1:1"`, as Move History into Component makes such
  references follow (sketch planes and projections, modelling features'
  links, joint origins, Isolate, comments, drawings' recorded bodies and
  picks, selection sets, explode views, cut scopes);
- a joint origin, constraint row, bound length or motion link on a
  fixed point, axis or plane or an origin plane of the linked occurrence
  (in Component1's coordinates until then) likewise;
- a Pattern at Points' target or anchor point and a move's picked point
  or axis on the linked occurrence (`"part:1"`) that is fixed, an origin
  plane, axis or point, or on its own bodies' geometry, and a motion
  link's picked geometry on those bodies, likewise
  (`deepen_picked_points`); a pattern's copies keep their uids.

A path that names the linked occurrence itself (a rigid group, a Move,
an as-built joint's two parts, a print plate item, an Envelope of the
whole occurrence) keeps naming it: it holds the whole design then.
Parameters hold no occurrence paths, and properties name an occurrence
by its uid, which stays. Should a reference still not follow, the line
names it with why. A part that is gone from the design stays where it
was when a feature here uses it, with a line; when the design does not
place Component1 in its root, nothing follows and the line ends
`joints and references to its parts may need to be picked again`.

Code: `core/model/src/document/link_tree.rs` (`single_component`,
`Document::design_tree` with `top`, `DocState::take_top`,
`DocState::open_top` and `deepen_fixed_origins`; `deepen_picked_points`),
`Document::insert_file` (`components.rs`), `read_linked_design`
(`link_updates.rs`), `in_place_context` (`edit_in_place.rs`),
`crate::assembly::LinkTop`; the references follow through
`reparent::follow_moved_down` (Reparent Occurrence's rewrite) and
`move_features::follow_into` (Move History into Component's), Pattern
at Points' occurrences through `DocState::follow_point_pattern`
(`point_patterns.rs`). Tests:
`core.model.links` (`core/model-tests/links/src/single_component_tests.rs`):
a new design inserted linked and as a copy comes in at one level, placed
by the composed transform; Component1's components and joint come one
level up; a design with root content or two components keeps its root;
a linked one-component design edited into two comes in whole on update
with the message; and the parent's ball joints on a part inside it and
on a point of its own, and its sketches on a face of its own body and
of that part, name them through Component1:1 after the update, hold the
same places and planes, and the message asks for no new picks; a
Pattern at Points in the parent that repeats a part inside the link at
a point of the root, a point of that part and a point of the link's own
names them through Component1:1 after the update and keeps the same
copies (uids) at the same points, with no line asking to pick again.

### Rows of a design without components

`insert_component` with `path` and `config` links a design file without
components as a derived part of the file made in that row; with
`copy_into_project` the copy is linked in it. The `components` query
gives such a component `link_options` as it gives a design linked with
its components ([A design linked with its
components](linked-designs.md#a-design-linked-with-its-components)):
`config` (the row it starts from), `parameters`, `row` (the row its values
match, null when none), `closed` (whether the source's rows are its only
combinations) and `error`. It is given when the component was linked in a
row (`config`) or its source has rows; a design file linked with options
but without rows, a library part and a BUILD part give none. Update Link
reads the changed file (the copy in the project for a copy) in the same
row. Its sketches: [A design without components linked in a row keeps its
sketches](linked-designs.md#linked-sketches-and-construction).

Tests: `insert_rows_4254_tests` in `core/model-tests/links` (a design
without components linked in a row and read again after its file
changed; one without rows linked plainly; the copy into the project in a
row, with and without components, read again from the copy and not from
the file outside).

### Components inside a replaced board or design

`replace_component` of a component with components inside it (a board's
footprints, a design linked with its components) pairs each occurrence
inside the old component with one inside the replacement, at every depth:
of the same reference (a footprint's reference, `R1`; a linked design's
component by its name in the design; a name numbered as a free name,
`Bolt (1)`, as the name without the number) at the same place, else of the
same reference (the counterpart of the same number first), else of any at
the same place.

- **What joins to them.** The origins of joints, as-built joints,
  constraint rows, bound lengths and motion links on a component inside
  the replaced one keep their path through the replaced occurrence, the
  occurrences after it the counterparts (`O3/O7` becomes `O3/O15`); their
  faces, edges and vertices are the counterpart component's of the same
  name (its features read as for the replacement itself), else at the same
  place, and its row's `matched` is `name`, or `geometry` when the
  occurrence or the geometry was found by place. Without a counterpart
  occurrence or geometry it is marked on the replacement (`matched` null,
  "its face was on a component inside the replaced one; it stays, marked
  as broken, until it is given new geometry"). Other features' picks and
  drawings' references into a component inside the replaced one follow the
  same pairing ([Picks and drawings on components inside a replaced board
  or
  design](drawing-views.md#references-to-a-replaced-component)).
- **Their names.** In all occurrences, the components the replacement's
  insert made inside it are numbered (`R1 (1)`) while the old ones have
  their names; once the old component goes, each takes back the name of
  the one it was paired with (`R1`). A name still used elsewhere keeps its
  number. Another component of the design (`with`) keeps its components'
  names; that replacement changes no name.

Code: `core/model/src/document/replace_component.rs` (`inner_edits`),
`core/model/src/document/replace_component/inner.rs` (`InnerMap`,
`take_back_names`). Tests:
`core/model-tests/links/src/replace_component_inner_4154_tests.rs` (mock
kernel: a board with a joint on its body and one on its header J1's face,
replaced by the same `.kicad_pcb` in another folder: the footprints keep
`J1`, `R1`, `R2`, both joints kept by name, J1's on the new J1, and one
undo brings back the old board; a design linked with Base and Key and a
joint on the Key, replaced by a copy of itself in another file: Key keeps
its name, Base (1) its number beside the design's own Base, and the joint
is on the copy's Key).

## Folders and order of occurrences

Organization in the browser only: nothing here changes a placement, a
joint, the timeline or the geometry, and nothing is recomputed.

### Folders of a component's occurrences

An occurrence can be listed in a folder of its parent component's
occurrences in the browser, as a body can in a folder of its component's
Bodies folder ([Folders of the Bodies folder](app-and-agents.md#folders-of-the-bodies-folder)):
organization only, like a name. It changes no geometry, timeline, bill of
materials, joint, drawing or export; it is kept with the occurrence in the
design file (`"folder": "Frame"` on its entry of `occurrences`, left out
when in none; a file without it has none) and restored by undo.

| Command | Fields | Result |
|---|---|---|
| `set_occurrence_folder` | `occurrence` (uid, name or path), `folder` (a name; null or left out: in no folder) | `folder` (the occurrence's folder after it, or null); undo step `Move Rail:1 to Frame` / `Take Rail:1 out of its Folder` unless nothing changes; nothing recomputed |
| `rename_occurrence_folder` | `component` (uid or name), `folder`, `name` | `folder` (the new name, trimmed); every occurrence of the component in the folder takes the name; undo step `Rename Frame to Profiles`, none for the same name; nothing recomputed |
| `rename_body_folder` | `component` (uid or name), `folder`, `name` | `folder` (the new name, trimmed); the same for a folder of the component's Bodies folder: every body of the component at the marker in it takes the name (`Rename Glass to Panes`) |
| `reorder_folder` | `component` (uid or name), `kind` (the list: `components`, the occurrences placed in it; `bodies`, `sketches` or `construction`, its Bodies, Sketches or Construction folder), `folder`, `index` (its new place among the folders of the list, counted without those moved; 0: first), `with` (other folders of the list that follow it, in this order; default none) | `index` (its place after the move), `folders` (the list's folders in their order); undo step `Reorder Frame` (several: `Reorder 2 Folders`), none when the design keeps that order already; nothing recomputed |

```json
{"cmd": "reorder_folder", "component": "C0", "kind": "bodies", "folder": "Glass", "index": 0}
```

- **The order of the folders** of a list is that of their first items until
  `reorder_folder` gives them one. The design then keeps it by component and
  list (`"folder_order": {"C0": {"bodies": ["Glass", "Frame"]}}` in the
  design file, left out when no list was reordered; a build before it
  refuses a design that has one), and the `components` query lists it on
  the component (`"folder_order": {"bodies": ["Glass", "Frame"]}`). Folders
  it does not name, such as new ones, come after those it names, in the
  order of their first items. A renamed folder keeps its place; one that
  loses its last item leaves the order. A copy of the component brings the
  order. An exported script brings that of the folders it makes (sketches
  and construction). Refused: a folder the list does not have, an index
  past the end, and `components` of a component linked from another file.
- A folder is a name: the occurrences of one parent with the same
  `folder` share it, and a folder no occurrence names is gone. Folders do
  not nest. Names are trimmed.
- **Refused:** an empty name (`the folder name is empty`); an occurrence
  whose parent is linked from another file (its occurrences come from that
  file), and a rename of the folders of such a component's occurrences; a
  rename of a folder the component does not have (`Root has no folder
  Rails among its components`, `… among its bodies`), or to a name another
  of its folders of the same kind has (`… already has a folder named
  Profiles`).
- **Reparenting** an occurrence (`reparent_occurrence`, Move to
  Component) leaves its folder: it comes into its new parent in none.
- The `components` query lists `"folder"` on an occurrence in one (left
  out otherwise).
- Several occurrences or bodies go into a folder by an array of these
  commands, one undo step (the application names it `Move 3 Components to
  Frame`; Dissolve Folder on a folder's row is such an array with no
  `folder`, `Dissolve Folder Frame`).
- The application's browser lists a component's folders among its
  occurrences, before the occurrences in no folder, in the order above,
  each with its occurrences under it in the model's
  order; a folder's eye shows whether an occurrence in it is shown and
  shows or hides them all (their light bulbs, one undo step: `Hide
  Frame`; occurrences that follow Show When stay as they are).

Code: `core/model-commands/src/document/occurrence_folders.rs`
(`Document::set_occurrence_folder`, `rename_occurrence_folder`,
`rename_body_folder`), `core/model-commands/src/document/folder_order.rs`
(`Document::reorder_folders`), `core/model/src/document/folder_order.rs`
(`DocState::folder_order`), `core/model/src/document/reparent.rs` (`take`), the
browser's rows in `app/browser/BrowserPanel.cpp` and
`app/browser/BrowserOrder.cpp`. Tests: `core.model`
(`core/model-tests/assembly/src/occurrence_folder_tests.rs`,
`folder_order_tests.rs`), `app.unit`
(`browser_roles.cpp`, `browser_order.cpp`), the UI tests
`tools/ui-browser-folders-test.sh` and
`tools/ui-browser-folder-order-test.sh`.

### The order of sibling occurrences

A parent component's occurrences are kept in an order: the order the
browser and the queries (`components`, `instances`) list them in, kept
in the design file by the order of `occurrences` (a file opens in the
order it lists them). A new occurrence comes last.

| Command | Fields | Result |
|---|---|---|
| `reorder_occurrence` | `occurrence` (uid, name or path), `index` (its new place among the occurrences of its parent, counted without those moved; 0: first), `with` (other occurrences of the same parent that follow it, in this order; default none) | `index` (its place after the move); undo step `Reorder Arm:2` (several: `Reorder 3 Components`) unless the order does not change; nothing recomputed |

- Placements, joints, rigid groups and the timeline stay as they are; only
  the order changes. The occurrences of other parents keep their places
  in `occurrences`.
- **Refused:** an `index` past the end (more than the number of the
  parent's other occurrences: `index 5 is out of range: Frame has 3
  components, so the index is from 0 to 2`); occurrences of different
  parents (`Arm:1 and Pin:1 are not placed in the same component`); a
  parent linked from another file (its order is the file's).
- The browser's folders keep their places: the application moves a row
  within its folder by placing the folder's occurrences together where its
  first one is (`with`), so that folders that were never reordered
  (`reorder_folder` above) stay in the order of their first occurrences.

Code: `core/model-commands/src/document/occurrence_order.rs`
(`Document::reorder_occurrences`, `occurrence_index`), the browser's drag
and Move Up / Move Down in `app/browser/BrowserOrder.cpp` (`moveCommands`)
and `app/browser/BrowserController.cpp` (`reorderOccurrences`). Tests:
`core.model` (`core/model-tests/assembly/src/occurrence_order_tests.rs`),
`app.unit` (`browser_order.cpp`, `browser_roles.cpp`).

## Assembly cuts

A Cut made in an assembly may machine occurrences of components whose
definition it may not change: a **linked** component (or one inside a
linked component) and a component **placed more than once**. The cut
changes each such occurrence it reaches, there only: a weldment drilled
as a whole while each part's own design keeps its undersized hole.

- **Which features:** Extrude (Operation Cut), Revolve (Operation Cut)
  and Hole, with a `cut_scope` ([Assembly scope for Extrude
  Cut](solid-features.md#assembly-scope-for-extrude-cut); `revolve` and
  `hole` take the same field). A hole with a scope cuts no modelled or
  taper thread (refused: `holes with a cut_scope cut no modeled or taper
  thread; make the thread cosmetic`); a surface revolution takes no scope.
- **Opt in, by name:** an occurrence is machined when an `explicit` scope
  `includes` it. An `automatic` scope leaves such occurrences out: their
  rows in `cut_targets` have `eligible: false`, a `reason` (`Linked
  component, so it is left out; check it to machine this occurrence in
  this assembly only. Its design stays as it is.` or `Placed more than
  once, so it is left out; check it to machine this occurrence only. The
  other occurrences stay as they are.`) and `"assembly_cut": true`; the
  Affected components list lets such a row be checked, which turns the
  scope explicit with it, as a row that moves through joints does. So
  every saved cut keeps what it cut. An included occurrence to machine is
  a row with `eligible: true` and the `note` `Machined in this assembly;
  its own design stays as it is.`
- **Where the cut lies on the part** is kept with the scope:
  `cut_scope.frames`, one `{"component", "occurrence", "transform"}` per
  included occurrence it machines, the transform from the cut's
  coordinates (its component's at the context occurrence) into the
  machined component's. `add_feature` and `edit_feature` fill in the
  frames missing from where the occurrences are at the cut's place in the
  timeline (an edit: where its last evaluation saw them) and drop those of
  occurrences not included. The removed material then stays where it is
  on the part whatever moves the part afterwards: joints and Drive Joint,
  drags, motion studies. A scope without frames (written by hand)
  machines where the occurrences are at the cut.
- **A cut that follows its references** (`"follows": true` in an `explicit`
  scope; Mount Component's holes, [Mount Component on a flat
  face](linked-designs.md#where-the-holes-go)): no frames are kept, and each
  evaluation cuts where the cut's own references and the occurrence are
  then, so that holes on linked points go with the component the points are
  of. An automatic scope with it is refused (`cut_scope.follows is for an
  explicit scope`). Left out, a cut keeps its place on the part as above.
- **What the cut makes:** for each body of an occurrence it machines, the
  pieces left, each a body of its own made by the cut (its uid is
  `F<cut>.b<n>` with `n` from 2^30 up, the same whatever else the cut
  reaches), in the machined component's coordinates. The definition and
  the linked design's file stay as they are, and so do the occurrences the
  cut does not reach: two occurrences of one part may differ in this
  assembly. A later cut that reaches the occurrence cuts its pieces and
  replaces them.
- **What shows them:** the `instances` query lists, for a machined
  occurrence, its pieces in place of the bodies they stand for, each with
  `machined_from` (that body's uid); its `name`, look and visibility are
  that body's. Everything that goes by the instances uses them: the view,
  drawings of the assembly, STEP, mesh and 3MF exports, mass properties,
  interference and contact sets. The `bodies` query and a component's
  bodies list the definition only; the Bill of Materials counts the
  occurrence as the part it machines (one row per part). `body_component`
  of a piece is the component it machines; joints and references to a face
  the cut made name it on its piece.
- **Queries:** the `components` query's occurrence tree has, for a
  machined occurrence, `machined`: `{"cuts": [feature uids, timeline
  order], "bodies": [the definition bodies machined], "note": "Machined in
  this assembly; its own design stays as it is."}`.
- **Update Link** reads the part's new geometry and the timeline applies
  each cut again by its own definition. A cut that, read again, does not
  reach an occurrence it machines leaves it as it is with the warning
  `The cut no longer reaches a component it machines in this assembly;
  that component is left as it is.`; a cut that then machines nothing and
  includes no other target succeeds with that warning instead of failing.
- **Copy and paste, Save Component as Design:** the scope of an Extrude,
  a Revolve or a Hole follows the copy as an extrusion's does: its context
  is the copy's component, its targets, excluded bodies and frames in the
  copied subtree name the copy's occurrences (a copy of an assembly whose
  cut machines its own part machines the copy's part), the others stay as
  they were (refused when copied into another design). Save Component as
  Design leaves out the targets and frames outside the component, as it
  does for an extrusion.
- **Not followed:** features of a multiply placed component's own
  definition later in the timeline than the cut do not reach the pieces
  of its machined occurrences (put them before the cut).

Code: `core/model-leaves/src/assembly_cut.rs` (`Machined`, `MachinedChange`,
`MACHINED_HOLDER`, `piece_uid`), `core/model/src/features/extrude_scope.rs`
(`CutScope::discover`, `apply`, `keep_frames`, `machines`, `follows`),
`EvalContext::bodies_at`, the recompute's `Recomputed::machined`,
`Document::instances`, `machined_occurrences`, `body_component`. Tests:
`core.model` (`core/model-tests/assembly/src/assembly_cut_tests.rs`,
`core/model-tests/features-extrude/src/extrude_scope_tests.rs`), the real
kernel's `core/tests/test_bridge.cpp`
(`test_assembly_cut_through_two_linked_plates`), the UI tests
`tools/ui-cut-linked-assembly-test.sh`.

## Moving items between components

Three operations move model content from one component to another
without changing where anything is in the design: Move to Component
moves features (and the bodies they make) into a new or an existing
component, `reparent_occurrence` moves an occurrence under another
parent, and a Body Transfer moves bodies alone, at its point of the
timeline. Create Components from Bodies (`components_from_bodies`)
moves a body into a new component without the features that made it.

### Moving features into components

A design often starts in the root: sketches, extrudes and fillets made
there, and components only later. The root then holds modelled bodies
and components (a hybrid assembly). `move_to_component`
(`document/move_features.rs`) moves the features themselves into new
components placed where they were, as if they had been made there, or
into an existing component ([Choosing an existing or new
destination](#choosing-an-existing-or-new-destination)).

| Command | Fields | Result |
|---|---|---|
| `move_to_component` | `component` (uid or name; default the root); `bodies` and `features` (one new component), or `groups` (lists of bodies, a component each; not with `bodies` or `features`); none of them: everything; `name` (one component) or `names` (one per group; not both, and neither with `destination`); `together` (default false); `source_occurrence` (only with `destination`: the source's occurrence path from the root, checked against its one placement); `destination` (optional: `{"kind": "existing", "component": "C3", "occurrence": "O2/O4"}` or `{"kind": "new", "parent": "C0", "parent_occurrence": "", "name": "Housing"}`, the name optional) | `components`: per new component `component`, `occurrence`, `name`, `bodies`, `features`; with `destination` one entry, its `occurrence` the full occurrence path from the root (empty for the root), and `created` |
| `move_history_into_component` | `feature`: a `component_from_bodies` | `component`, `name`, `features` |
| `set_hybrid_assembly` | `allowed` (default true; false asks again) | |

| Query | Fields | Result |
|---|---|---|
| `move_to_component` | as the command, without the top-level `name` and `names`: `component`, `bodies`, `features`, `groups`, `together`, `source_occurrence`, `destination` | `component`, `name`, `everything`, `bodies` (the component's at the marker: `uid`, `name`), `hybrid_assembly`, `groups` (`bodies` with names, `features` with `uid`, `name`, `type`), `conflicts` (`feature`, `name`, `groups` (indices), `staying` bodies, `message`), `together` (the expanded groups, or null), `problems` (with `destination`, also its refusal reason), `destinations` (one row per placed component context, the root included: `component`, `name`, `occurrence`, `path`, `parent_occurrence`, `eligible`, `reason`, `can_create`, `create_reason`), `keep_together` (the requested boolean) |
| `feature_references` | `def` (a definition as `add_feature` takes it) | `features` it refers to, `components` they are in |

- **Everything** (no `bodies`, `features` or `groups`): every modelled
  feature of `component` (default the root) goes into one new component,
  placed in it at the identity and grounded; the component keeps only
  components and the features that place or relate them (Move and
  Position of occurrences, joints, rigid groups, assembly constraints).
  A feature that makes a component (a new-component operation, Component
  from Bodies) goes too when it uses what goes; the component it made
  stays placed where it is.
- **Bodies, features, groups.** `bodies` and `features` go into one new
  component with the features that made those bodies; `groups` (lists of
  bodies) into a component each, named after the body when it is one
  (otherwise `Component<n>`; `name` or `names` choose). Which features go
  follows the last recompute (the bodies each feature set, removed or
  read) and the references (for features after the marker, suppressed or
  failed): a feature goes with the features it refers to, those that
  refer to it and those that work on the same bodies.
- **Conflicts.** A feature that would belong to two components, or
  works on a body that stays (a combine or a cut through bodies of two
  groups, a sketch on a face of a body that stays, a sketch two groups
  use), refuses the move with the reason (`Combine1 ties Body1, Body2,
  which would go into different components; …`), unless `"together":
  true` keeps such bodies in one component (a body that would stay goes
  along). A feature that stays and uses what would go, which no
  occurrence path can follow (a Move of occurrences about an edge of a
  moving body), refuses it in every case.
- **Nothing moves.** Features keep their uids, timeline order,
  parameters and the topological names of what they make. References
  from elsewhere take the new occurrence into their paths: sketch planes
  and projections of other components and combines' tools
  ([Geometry of other components](sketch-projections.md#geometry-of-other-components)),
  joint and constraint origins, Isolate, comments on the moved bodies,
  annotations on what moved, the places where the moved sketches were made and
  the drawings' recorded view bodies and picks of them; a moved
  feature's own links are seen from the new occurrence. The move is
  refused when a feature that worked fails after it, or a definition that
  passed its check fails it after the move.
- **Cut scopes follow.** A moved extrusion's `cut_scope` (also a saved
  one of an extrusion that does not cut) takes the destination as its
  `context` (the component and its occurrence path) and so do its targets
  in the component it left; any scope's `excluded_bodies` of the bodies
  that went name their new place. What the component keeps stays named
  where it is: an automatic scope's exclusion of it, and another
  component's cut into it, then name both places. The same holds for an
  explicit `destination` and for `move_history_into_component`.
- **`move_history_into_component`** with `feature`, a
  `component_from_bodies`: the features that made its bodies go into the
  component it made, which then has their history (Paste New copies it),
  and the feature goes. Refused when one of them also works on a body
  that stays.
- **Refusals of the fields.** `bodies` or `features` together with
  `groups` (`give either bodies and features, or groups, not both`);
  `name` with `names` (`give name or names, not both`); `name` or `names`
  with `destination` (`give the new name in destination, not name or
  names`); `source_occurrence` without `destination` (`source_occurrence
  requires an explicit destination`).
- **Undo.** Each command is one undo step (`Move Features of Root into
  Component1`, `Move History into Body1`).
- **`feature_references`** tells what a definition (a command panel's,
  before it is added) refers to: the features and the components they
  are in.

**The hybrid assembly prompt.** The application asks before it makes a
component in a root with modelled bodies
(`app/framework/HybridAssembly.cpp`): Move into a New Component, Continue
as Is or Cancel. "Don't ask again for this design" runs
`set_hybrid_assembly` (undo step `Allow Hybrid Assembly`); the `document`
query then has `"hybrid_assembly": true`, and the design file keeps
`"hybrid_assembly": true`; `"allowed": false` makes the application ask
again. Tests: `core/model-tests/assembly/src/move_features_tests.rs`,
`tools/ui-hybrid-test.sh`.

#### Choosing an existing or new destination

The explicit Move to Component action asks for the destination before
executing a command. The query is read-only and lists the dependency
group that will move. Conflicts require `together: true` with a
destination too: selecting a destination never implies permission to
take additional bodies.

An existing component is identified by its uid and its full occurrence
path from the root:

```json
{"cmd":"move_to_component","component":"C1","features":["F5"],
 "source_occurrence":"O1",
 "destination":{"kind":"existing","component":"C3","occurrence":"O2/O4"}}
```

To create the component in the same atomic move, specify its parent and
optionally its name:

```json
{"cmd":"move_to_component","features":["F1"],
 "destination":{"kind":"new","parent":"C0","parent_occurrence":"","name":"Housing"}}
```

- **Placements.** The empty occurrence path is the root. Both source and
  target (or a new component's parent) must have one placement in the
  whole design; this includes repetitions through an ancestor. A repeated
  or unplaced component is refused (`<component> must have exactly one
  occurrence in the design to move features; shared or unplaced
  components are not supported`) rather than selecting an arbitrary
  instance of its shared definition. `source_occurrence` may be left out,
  as the source has its one placement; given, it must be that placement
  (`occurrence <path> is not the placement of <component>`). Source and
  destination paths are checked again when the command executes.
- **The picker's rows.** For the picker, `destinations` contains one row
  for every placed component context, including the root:

  ```json
  {"component":"C3","name":"Bracket","occurrence":"O2/O4",
   "path":"Root/Assembly:1/Bracket:1","parent_occurrence":"O2",
   "eligible":true,"reason":"","can_create":true,"create_reason":""}
  ```

  `eligible` and `reason` describe a move into that existing component;
  `can_create` and `create_reason` describe creation below it. Full uid
  paths remain the selection keys even if display names repeat.
  Supplying a `destination` in the query also adds its refusal reason to
  `problems`. The expanded `together` group is considered when checking
  destinations; `conflicts` remain separate until the caller explicitly
  consents. An explicit destination accepts one resulting group.
  Top-level `name` and `names` cannot be combined with `destination`; a
  new name goes inside it.
- **Coordinates.** An existing destination creates no component or
  occurrence. To preserve world placement, the model maps source
  coordinates by `inverse(destination_world) * source_world`.
  Origin-plane sketches keep their entities, constraints and parameters,
  with their stored frame rebased into the target coordinates.
  Numeric-distance extrudes, fillets, chamfers and combines can accompany
  them, and so can construction planes and sketches on them
  ([Construction planes moved into a component placed
  differently](construction-measure.md#construction-planes-moved-into-a-component-placed-differently)).
  Definitions requiring other coordinate
  transformations (for example, a face-supported sketch or an origin-axis
  revolve) are refused for differing placements with the feature's name
  and a reason. At equal placements no frame change is needed. A new
  component instead receives the source's world placement relative to
  its chosen parent, retaining the features' local coordinates.
- **References that follow.** Sketch plane and projection links,
  combine and sweep body links and isolated-body paths follow the
  geometry to the destination, and so do comments on the moved bodies,
  decals on their faces (their centres and angles rewritten for the
  destination's coordinates when it is placed differently) and the
  drawings' recorded view bodies and picks of them, their hatching and
  the parts of cut sheets: a path that placed such a body in the source
  places it at the destination (from a
  drawing's component, the part of the destination's path below it; when
  the destination is not below the drawing's component the view keeps
  the path and says the body is gone).
- **Explode views.** Explode views' steps follow them too: in a view
  whose component holds the source and the destination, a step that
  moved every moved body moves them at the destination: as the view
  component's own bodies when it is the destination, with the
  destination's occurrence when that places nothing else (a new
  component, or an empty one), else those bodies alone
  (`placed_bodies`), so that what the destination already had stays
  where the view showed it. A step that moved only some of them moves
  those alone there. The distance, the angle and the line it turns about
  stay the same. A direction's or axis' geometry of the moved features is
  read in the destination. A move that takes no bodies along (a sketch or
  construction geometry alone) changes nothing a step moves. A view whose
  component does not hold the destination keeps them and says the bodies
  are gone.
- **Refused destinations.** Explicit moves refuse read-only linked
  components, the current owner, components created by a modelling
  feature, moved component-creating features, affected assembly
  constraint references, and contexts positioned by timeline features.
  Moving into an existing component is also refused when an affected
  feature automatically reads all local bodies: the added bodies must not
  silently become participants of an existing operation. These cases
  report a reason instead of changing geometry or dropping references.
- **One step.** Validation, optional creation, ownership and reference
  updates, and the successful recompute are one undo step. Cancelled or
  rejected commands leave the design, component counters and history
  unchanged. Explicit results use the full occurrence path in
  `components[].occurrence` (empty for the root) and include `created`.
  Calls without `destination` create new child components automatically,
  with the result without `created`; the hybrid-assembly prompt and
  grouped automatic moves use them.

Tests: `core.model` covers destination validation, dependency consent
and atomic moves; `app.unit` exercises the destination dialog. The OCCT
check `cli.move_destination` preserves the world-space bounds, volumes
and external face support of
three bodies when moving a nested source into a differently rotated
existing component, including Undo/Redo.

### Moving an occurrence to another parent

`reparent_occurrence` (`document/reparent.rs`) moves one occurrence, with
its component and everything placed in it, under another parent: the root
or a placed component. It is a hierarchy move, not a copy: the occurrence
keeps its uid, number, name, light bulb and grounding, its component keeps
its uid, features, bodies, parameters and history. Only its parent
changes, and its own placement, to
`inverse(new_parent_world) * old_parent_world * placement` so that it
stays where it is in the design at the timeline marker (through the
parents the old and the new way do not share; translated and rotated
parents alike).

```json
{"cmd":"reparent_occurrence","occurrence":"O1/O2","parent":""}
{"cmd":"reparent_occurrence","occurrence":"O2","with":["O3","O1"],"parent":"O4"}
{"query":"reparent_occurrence","occurrence":"O1/O2","parent":""}
```

| Command | Fields | Result |
|---|---|---|
| `reparent_occurrence` | `occurrence` (its path from the root, by uids `O1/O4` or names `Assembly:1/Part:1`), `parent` (the path of the new parent's occurrence, by uids or names; empty or left out: the root), `with` (default empty: more occurrences of the same parent that go along, by their paths from the root) | `occurrence`, `component`, `path` (the new uid path), `path_name` (the names below the root), `parent` (the component), `updated` (the references that followed it), `features` (the features that place it and went with it), `moved` (each moved occurrence's `occurrence`, `component`, `path` and `path_name`, the first one first; the other fields are the first one's) |

| Query | Fields | Result |
|---|---|---|
| `reparent_occurrence` | `occurrence`; optionally `parent` and `with`, as the command's | `occurrence`, `name`, `path`, `path_name` (`Root/Assembly:1/Part:1`), `component`, `component_name`, `parent`, `parent_path`, `grounded` (of the first occurrence), `occurrences` (every occurrence that moves: `occurrence`, `name`, `path`, `path_name`), `rigid_group` (the other members of the rigid groups that hold them, and of the groups that hold those, in the same form), `contents` (`occurrences`: the paths placed in it below it, each from its moved occurrence when several move; `components`, `bodies`, `features`: counts), `problems` (why the occurrence cannot move at all), `destinations` (every placement of the root and of each component: `component`, `name`, `occurrence`, `path`, `parent_occurrence`, `current`, `eligible`, `reason`, `reasons`); with `parent` also `plan` |

- **One undo step**, `Move Part:1 to Root` (`Move Bearing:1, Tube:1 to
  Holder` for several); undo and redo restore or reapply the hierarchy,
  the placement, the references and the carried features together.
- **The query's destinations** are listed as Move to Component lists
  them, with `current` (the current parent), `eligible`, `reason` and
  `reasons` (each blocker on its own; `reason` joins them with `; `):

  ```json
  {"component":"C3","name":"Bracket","occurrence":"O4","path":"Root/Bracket:1",
   "parent_occurrence":"","current":false,"eligible":true,"reason":""}
  ```

- **The query's `plan`** (with `parent`): `eligible`, `problems` (the
  blockers), and for an eligible move `parent`, `parent_path`, `from`,
  `from_path`, `path` (the new uid path), `moved` (every moved
  occurrence's new path), `transform` (the first one's new placement's
  rows), `updates` and `features` (the carried features). The query does
  not recompute: a move the plan allows can still be refused by the
  command's recompute ([Refusals of a reparent](#refusals-of-a-reparent)).
- **`rigid_group`** is what Move to Component offers to move with them.
- **The root.** For the root's path the query answers `occurrence` null,
  `path` empty, `path_name` the root's name, `problems` and empty
  `destinations`.

Tests: `core/model-tests/assembly/src/reparent_tests.rs`,
`cli.reparent_occurrence` (real geometry, undo/redo, save/reopen, a
joint that goes to the root with its
occurrence), `app.unit` (the picker), `tools/ui-move-test.sh`,
`tools/ui-move-occurrence-group-test.sh` (two selected occurrences of a
rigid group joined to a shaft), `tools/ui-browser-reparent-test.sh` (the
Browser's drag onto a parent's row, which asks the query and runs the
command as Move to Component does).

#### Several occurrences moved together

`with` lists more occurrences of the same parent (paths from the root)
that go into the new parent in the same step, as Move to Component does
for the selected rows or a rigid group's members. Each keeps its place in
the design as one would. A feature that places only moved occurrences (a
rigid group of them, a joint between two of them) goes into the new
parent whole, its paths as they were; one that also places occurrences
that stay is carried or split ([The features that place a reparented
occurrence](#the-features-that-place-a-reparented-occurrence)). The
result's `moved` lists them all, the first one first. Occurrences of
different parents are refused (`Bearing:1 and Plate:1 are in different
components; …`).

#### References that follow a reparented occurrence

Occurrence paths that lead through the moved occurrence follow it in the
same step: sketch planes and projections linked to other components,
combine, sweep, split and extrude body links, construction plane, axis
and point links (`links` and `datum_links`), cut scopes, joints and
assembly constraints (their paths are relative to their component),
section analyses, Isolate, the model's annotations, and the drawings:
their views' occurrence subjects, chosen bodies' occurrences and the
picks of their dimensions, notes, symbols and balloons, the hatching
chosen on their sheets, what a local section's depth is measured to, and
the parts of cut sheets. A root drawing's
paths go the new way; a component's drawing keeps paths from its
component, which follow while the old and the new parent both lie inside
that component, and the move is refused, naming the drawing, when the
occurrence would leave it (a hatching chosen for it does not refuse it).
The changed drawings are listed in `updated`.
Print plate items of occurrences and comment targets whose paths lead
through it follow too (`updated` lists `Print plates` and `Comments`),
and so do the occurrences of point clouds placed in it or below it
(`updated` names each cloud) and of decals on faces of bodies placed
through it (`updated` names each decal), and likewise image references,
gravity, mass overrides, View › Show per occurrence, unselectable items,
shown origins, the places where sketches were made (`updated` names each
sketch), the CAM and joints' values in flexible occurrences ([Component links in copies and
moves](#component-links-in-copies-and-moves)). Everything is validated before
anything changes, in one place (`Document::plan_reparent`, which design
policies extend), and refused with the blocker named.

#### The features that place a reparented occurrence

Its joints and as-built joints (it is the first occurrence of a side's
path), the rows of assembly constraint sets with it, rigid groups with
it, and its Moves (`move_occurrence`) and Capture Positions go with it,
wherever they are in the timeline (also after the marker and suppressed).
Each becomes a feature of the new parent and keeps its place in the
timeline; its occurrence paths are rewritten relative to the new parent.
The new parent is the one component where such a feature can still place
the occurrence: a joint, constraint or rigid group moves only occurrences
placed directly in its component, and a Move or Capture Position places
only those, so the lowest component that holds everything the feature
refers to after the move must be the new parent itself. Typical: `Joint1`
of `Box` joins `Part:1` to `Box`'s own block; moving `Part:1` from
`Box:1` to the root makes `Joint1` a root joint from `Part:1` to `Box:1`
(its side `b`, the empty path in `Box`, becomes `O1`). Moving `Part:1`
into a component that holds the geometry it is joined to (a joint to
`Sub:1`'s block, `Part:1` into `Box:1/Sub:1`) makes it a joint of `Sub`
to `Sub`'s own block.

- A Move turns into the new parent's coordinates: a free move (`free`
  matrix) by `relative * move * inverse(relative)`, where `relative`
  takes the old parent's coordinates into the new parent's; a move along
  the axes (`translate_xyz`) stays as it is when the axes agree.
- A Capture Position's placement becomes `relative * captured`.
- A rigid group of the old parent holds the moved occurrence, in the new
  parent (an ancestor of the old one), to the occurrence that places the
  old parent there (`Box:1`), which stands for the members that stay.
- A feature that also places other occurrences is split: the occurrence's
  rows of a constraint set (with their parameters), its position of a
  Capture Position, its place in a rigid group of three or more, or (for
  a free move) its place in a Move go into a new feature of the new
  parent right after it (`Constraint2`, `Position2`, `RigidGroup2`,
  `Move2`, in the same timeline group), the rest stays.

The query's plan and the command list them in `features`: `name`, `from`
and `from_name` (its component), `to` and `to_name` (the new parent) and
`split` (the new feature's name, null when the feature goes whole):

```json
{"name":"Joint1","from":"C1","from_name":"Box","to":"C0","to_name":"Root","split":null}
```

#### Refusals of a reparent

- the root and an occurrence made by Pattern at Points;
- a placing feature that could not keep its meaning in the new parent
  (`Joint1: it joins Part:1 to Box:1, which is not in Lid; it places only
  occurrences placed directly in its component, so it could not place
  Part:1 there`; in `Root`, which holds both, it would move `Lid:1`
  instead). The reason ends with what to do: `Move Shaft:1 into Holder as
  well, or delete it and join Bearing:1 again inside Holder` when the
  other side is an occurrence that could go along (with `with`), else
  `Delete it and join Part:1 again inside Lid`; placing an occurrence
  inside a component by a joint of its parent is what
  [Flexible subassemblies](#flexible-subassemblies) do.
  A rigid group whose other members stay where the new parent cannot hold
  them says `… which would not be in Holder. Move the whole group
  together`; a Move along the old parent's axes when they are turned in
  the new parent (`Move1: it moves Part:1 along the x, y and z axes of
  Assembly, which are turned in Root; …`) or by geometry of the old
  parent (an axis or points, which a feature of another component cannot
  use); a Move by values that also moves other occurrences (its
  parameters belong to it, so it cannot be split);
- what a carried feature depends on moving later in the timeline in a way
  the moved occurrence would not follow: an occurrence below the new
  parent on the way to geometry it is joined to, or a member of its rigid
  group, placed by a later feature (`Joint1: Pin:1 is placed by Move1
  later in the timeline, which Part:1 in Root would no longer follow`); a
  parent on the way between the old and the new parent placed by a later
  Move, Capture Position or Pattern at Points (later joints of the new
  parent are solved together with the carried ones); for a Move or
  Capture Position, a parent on the way placed by any later feature (it
  works in the parent's coordinates at its point of the timeline);
- an occurrence whose solved placement differs from its own without a
  timeline feature that places it (`Part:1 is placed by the joints`);
- a source parent placed more than once (the occurrence is in each of
  them, `Assembly is placed 2 times and Part:1 is in each of them; …`) and
  a destination placed more than once (it would appear in each): a single
  occurrence move never edits other instances of a shared component;
  other occurrences of the moved component itself stay as they are;
- linked (read-only) source parents and destinations;
- the current parent (`Part:1 is already in Assembly`), the occurrence's
  own component and anything placed in it (a cycle);
- a joint or constraint whose moved occurrence would change, or whose
  component the occurrence would leave (`Joint1: Part:1 would no longer be
  in Asm:1, the occurrence it moves`);
- Pattern at Points features and instances that refer to it;
- references across the occurrence (one side through it, the other not)
  while an occurrence on the way from the old parent or to the new one is
  placed by a timeline feature (anywhere in the timeline): the relative
  placement could differ where the reference is evaluated
  (`Sketch2: Assembly:1 is placed by Move1 in the timeline, …`).

A component made by a feature (a new-component operation, Component from
Bodies) can move: the feature keeps making its bodies, in that component's
coordinates. The command recomputes the new state before taking it and
refuses it (`the move would make features fail: …`) when a feature that
built before the move fails after it, and when any occurrence would be
somewhere else in the design at the marker (`the move would change where
Box:1 is in the design: Joint1 would place the occurrences differently in
Root`; e.g. a joint whose side `a` is the old parent's own geometry,
which cannot move there, while in the new parent `a` is the old parent's
occurrence, which moves first unless grounded). Carried features are also
checked where they stand in the timeline, after the marker too. A refused
command changes nothing.

### Body transfers: body_transfer

A `body_transfer` feature (`features/body_transfer.rs`) moves bodies of
another component into its own component, an existing one, at its point
of the timeline. [Moving features into
components](#moving-features-into-components) moves the features that
made the bodies, as if they had been made in the destination; Create
Components from Bodies makes a new component of each body. A body
transfer moves only the bodies, from where it is on the timeline:

```json
{"type": "body_transfer", "bodies": ["F2.b0"],
 "link": {"source": "", "target": "O1"}}
{"type": "body_transfer", "bodies": ["F5.b0"],
 "link": {"source": "O2", "target": ""},
 "transform": [[0, -1, 0, 0], [1, 0, 0, 30], [0, 0, 1, 0]]}
```

- **Owner and bodies.** The feature belongs to the destination. `bodies`
  are all of one other component at that point (the source), each named
  by its id.
- **What the bodies keep.** The bodies keep their ids, display names,
  attributes (appearance, material, visibility) and the topological names
  of their faces; their geometry is converted once from the source's
  coordinates into the destination's, so that they stay where they are in
  the design, and so are their own grain direction and direction down onto
  the print bed ([Directions of a moved
  body](solid-features.md#directions-of-a-moved-body)). After the feature they are the destination's: its later
  features work on them (in its coordinates), the source's features do
  not see them (`body F2.b0 (from Extrude1) belongs to Bracket; a feature
  works on the bodies of its own component`), and a later Move of the
  destination's occurrence takes them along. A sheet-metal body keeps its
  sheet state, moved with it.
- **`link`** says where both components are seen, as the links of
  [Geometry of other components](sketch-projections.md#geometry-of-other-components):
  the occurrence path to the source (`source`) and to the destination
  (`target`, the first path to it when it does not lead there); empty
  paths are the root. The conversion is `placement(target)⁻¹ ·
  placement(source)` at the feature's point, so the bodies stay in place
  when placements before it change. `transform` (optional; rows of a
  rotation and a translation) is a fixed conversion used instead, as an
  import keeps the one its file records.
- **Failures.** The feature fails (as features do, with the reason) when
  a body is not the source's at that point, the source is the feature's
  own component, or the conversion is not rigid.
- **Other operations.** Moves of features, reparented components and
  copies follow the link like the other links; Paste New and Make Unique
  copy or refuse a component that takes bodies in as they do one made
  from bodies (its bodies, as a base feature, are copied).

```json
{"cmd": "transfer_bodies", "bodies": ["F2.b0"], "destination": {"component": "C2", "occurrence": "O1"}}
{"query": "transfer_bodies", "bodies": ["F2.b0"]}
```

| Command | Fields | Result |
|---|---|---|
| `transfer_bodies` | `bodies`, `source_occurrence` (optional: where they are seen, the first path to their component by default), `destination`: `{"component": "C2" or a name, "occurrence": "O2/O4"}` (the occurrence path optional, as `source_occurrence`), `name` (optional: the feature's) | `uid`, `name` (the transfer feature's), `component`, `component_name`, `bodies` |

| Query | Fields | Result |
|---|---|---|
| `transfer_bodies` | `bodies`, `source_occurrence` (optional) | `component`, `name` (the bodies' component), `source_occurrence`, `bodies` (`uid`, `name`), `destinations`: every placed component by occurrence path, the root first, as `move_to_component`'s rows (`component`, `name`, `occurrence`, `path`, `parent_occurrence`, `eligible`, `reason`) |

- **The command** adds the feature at the marker in the destination, one
  undo step `Move Body1 into Bracket` (`Move 2 bodies into Bracket`).
- **Refused**, changing nothing, when the bodies are not of one component
  at the marker, the destination is their component, a linked component
  or a library part, the policy refuses it, or the transfer (or a feature
  that worked before) would fail.
- **Features after the marker** are not computed: one of the source that
  works on a moved body later fails when the marker passes it, with the
  reason above.
- **Imports.** The `.solidcraft` import maps SolidCraft's body transfers
  onto it (the file's feature is in its destination already): the link
  from the components' first placements, and the conversion the file
  records as `transform` only where the placements give another
  ([.solidcraft import](import-export.md#solidcraft-import)). The `.f3d`
  import translates a cut and paste of bodies into another component as
  this feature where Move to Component cannot take the features that made
  them (`core/import/docs/f3d-undecoded.md`, *Copies and cut and paste of
  bodies*).

Tests: `core/model-tests/assembly/src/body_transfer_tests.rs`,
`cli.import_solidcraft`
(`core/solidcraft/tests/designs/body-transfer.solidcraft.json`),
`mitcad-import`'s `a_cut_and_paste_whose_features_cannot_go_transfers_the_body`.

## Assembly datums and patterns

An owner with the `assembly` preset ([Design policy](core.md#design-policy))
holds components only, but an assembly also needs a layout of its own:
datums to place and turn its components on, and repeats of them. Its
containment (`crate::policy::containment`) allows:

- **Construction planes, axes and points** in the assembly itself. They
  may reference other components' geometry (`links`, `datum_links`, as
  any construction feature, [Geometry of other components](sketch-projections.md#geometry-of-other-components)),
  governed by the reference settings, which the `assembly` preset allows.
- **Patterns and mirrors of components**: Rectangular, Circular and Path
  Pattern and Mirror with `objects` `components`
  ([Components in the patterns and Mirror](solid-features.md#patterns-of-components)),
  and Pattern at Points of components. They may use the assembly's own
  axes and planes (`"axis": "F4"` of a construction axis of the same
  owner) as well as the origin's and other occurrences'.
- **The base feature of a linked design** (a linked component's
  `ExternalLink::feature`, and each component's of a design linked with
  its components, `linked_tree`): it holds the bodies the link brings, so
  it belongs to the link, not to the owner's modelling. A design whose
  root or a sub-assembly has the `assembly` preset is therefore linked
  with its components or with chosen parts (the flat form) into a holder
  that has the preset too, and read again by Update Link, without a
  violation.

Every other feature in such an owner is a modelling feature and refused
(`features`). A construction feature counts for an owner's first sketch
(`starts_owner`).

### Release a copy from its pattern

```json
{"cmd": "release_pattern_copy", "occurrence": "O7"}
```

| Command | Fields | Result |
|---|---|---|
| `release_pattern_copy` | `occurrence` (uid, name such as `Bolt:3`, or path from the root `O1/O7`): a copy a pattern made | `occurrence`, `name`, `pattern` (the feature it was released from) |

One copy of a Rectangular, Circular or Path Pattern, a Mirror or a Pattern
at Points of components becomes an ordinary occurrence where it is
placed (`Document::release_pattern_copy`,
`core/model-commands/src/document/assembly_policy.rs`):

- **Placement.** The occurrence's `pattern` is cleared and its
  `transform` is the placement the pattern gave it, so nothing moves.
- **`released`.** The feature lists it in `released`,
  `[{"source": "O1", "step": [1, 1, 0]}]` for a Rectangular, Circular or
  Path Pattern or a Mirror (the source and the step of the copy, so that
  changing the quantities, spacing or direction leaves out the same copy)
  and `[{"source": "O1", "target": {"point": {…}}}]` for a Pattern at
  Points (its source and its target; Pattern at Points keys its copies by
  target, so it has a list of its own and no steps). The pattern does not
  make it, whatever its quantities become, and the occurrence is never
  deleted with the pattern's other copies. An entry whose source is not
  among the pattern's objects, or whose target is not among a Pattern at
  Points' targets, is dropped at the next edit.
- **Editing the pattern.** An `edit_feature` whose definition leaves out
  `released` (or gives it empty) keeps the list (the edit panels never
  send it); one that gives entries replaces it.
- **Undo.** One undo step, `Release <copy> from <pattern>`. Undo gives the
  copy back to the pattern at its place in it.
- **Refused**, with the reason in words: an occurrence no pattern made
  (`… is not a copy made by a pattern; only a pattern's copy is
  released`), a copy that is not placed at the marker (its pattern failed
  or is suppressed, or the timeline marker is before it), one of a
  component that cannot be changed (a linked design's).

The released occurrence is moved, jointed, made unique, reparented and
deleted like any other; `delete_occurrence` refuses a copy the pattern
owns, except a Mirror of components' copy that is an occurrence of its
mirrored component: that deletes the mirrored component for good and
keeps the copy, an occurrence of the source again ([Mirrored asymmetric
components](solid-features.md#mirrored-asymmetric-components)).
**Joints on a copy the pattern owns** are allowed and win: a joint
comes after the pattern in the timeline, so it moves that copy for as
long as it holds, and the pattern places it again when the joint goes.
Release a copy to give it a life of its own: to delete it, to make it
unique or reparent it, or to keep it where a joint put it when the
pattern changes.

The `components` query names the pattern of each copy a pattern made:
an occurrence row has `pattern` (the feature's uid) only then; the
Browser offers Release from Pattern on such a row
([app/COMMANDS.md](../../../../app/COMMANDS.md), "Release from Pattern and
Freeze in Place").

### Freeze a datum in place

```json
{"cmd": "freeze_datum", "feature": "F4"}
```

| Command | Fields | Result |
|---|---|---|
| `freeze_datum` | `feature`: a construction plane, axis or point that references other components' geometry | `feature` |

The datum is fixed at its present place and keeps no reference to the
other components (`Document::freeze_datum`): its definition becomes
`fixed` there (a plane's origin and axes, an axis's origin and direction,
a point's position), `flip` cleared, its `links` and `datum_links` gone,
as Save Component as Design freezes what a component refers to outside it
(`save_component.rs`, `freeze_features` of the one feature). It then
stays when the referenced component is deleted, and the patterns and
joints on it keep their places.

- **Undo.** One undo step, `Freeze <name> in Place`.
- **Refused:** another feature (`… is not a construction plane, axis or
  point; only those are frozen in place`), one without such references
  (`… references no other component's geometry; it is fixed already`),
  one after the timeline marker, and one without a result here.
- **Any owner.** Any owner's construction features are frozen this way,
  not only an assembly's.

### Editing a linked sub-assembly in place

A component inside a design linked with its components
([A design linked with its components](linked-designs.md#a-design-linked-with-its-components)),
a sub-assembly of it or another of its components, is edited in place
through that design ([Edit in Place](linked-designs.md#edit-in-place)):
`begin_edit_in_place` with that component opens the linked design's own
file, shows the assembly around the linked design, and makes the design's
own component it stands for active (`InPlaceContext::inner`); its answer
names it in `active`. `finish_edit_in_place` with the same component lets
the linked design take the edit as a whole, one undo step of the holder
as for the design itself. A component the linked design does not have
(`gone` in its tree) is refused: `<name> is no longer in the design of
<design>; Update Link reads it again`. The application offers Edit in
Place on such a component's Browser row.

#### Projections with keep_source from a design edited in place

This concerns `sketch.project` with `keep_source`
([Projection Link of projected geometry](sketch-projections.md#projection-link-and-reused-geometry))
while a design is edited in place (`begin_edit_in_place`):

- **A pick of the assembly** around the design (its `occurrence` in the
  occurrence that shows the assembly) without `assembly_link` is fixed
  where it is and remembers no source: no record goes to the sketch's
  `unlinked_projections`, as the design, which opens on its own, has no
  such source to follow later (`Document::push_projections`).
- **A pick of the design's own geometry** keeps its source.
- **The application's** per-pick Project sends `keep_source` with
  Preferences › Sketch's *Link projected geometry by default* off.
- **Test:** `core/model-tests/api/src/assembly_projection_3496_tests.rs`
  (`an_unlinked_pick_of_the_assembly_keeps_no_source`: the plate's face
  projected unlinked with `keep_source` by the part edited in place: its
  circle where the face is, no projection record of any kind).

### Where repeats belong

- **Identical copies of one definition** are a **component pattern** in
  any design: Rectangular, Circular, Path Pattern, Mirror or Pattern at
  Points with `objects` `components`. Every copy is an occurrence of the
  same component, so an edit of the component changes them all, and one
  copy that must differ is released ([Release a copy from its
  pattern](#release-a-copy-from-its-pattern)) and then made unique.
- **Members that may differ per place** (studs cut to a slope, boards
  whose last one is ripped to fit, joists of different lengths) are a
  **BUILD spacing set** ([Spacing sets](build.md#spacing-sets)):
  separate components of their own, made on the BUILD tab, each with its
  own length and cuts.
- BUILD never makes component patterns, and a component pattern never
  makes BUILD members. Spacing in a plain assembly (no BUILD members) is a
  component pattern with `distance_type` `extent` (or `spacing`) over the
  distance to fill.
- **Assembly datums and skeleton designs.** A skeleton design
  ([Linked designs without
  bodies](solid-features.md#linked-designs-without-bodies))
  is the shared layout of several designs: linked, its sketches and
  datums are read-only features of the linked component that follow its
  file. An assembly's own datums are the layout of that one assembly:
  made and edited in it, on its origin, on other components' geometry or
  on a skeleton's linked features (a datum on a skeleton's plane is a
  `datum_links` reference like any other, and Freeze in Place fixes it
  where it is when the skeleton should not drive it any further). Use a
  skeleton when the layout is shared or drives components' geometry,
  assembly datums when only this assembly's placements need it.

### Code and tests of datums and patterns

Code: `core/model/src/policy.rs` (`containment`, `is_datum`,
`repeats_occurrences`, `holds_linked_bodies`),
`core/model-commands/src/document/assembly_policy.rs`,
`core/model/src/features/component_pattern.rs` (`ReleasedCopy`,
`released`, `still_makes`, `place_copies`),
`core/model/src/document/point_patterns.rs`,
`core/model/src/document/edit_in_place.rs` (`in_place_holder`,
`in_place_inner`), `core/model-api/src/assembly_policy.rs`. Tests:
`core/model-tests/api/src/assembly_policy_3657_tests.rs` (linking a design
whose root and sub-assembly have the `assembly` preset with and without
its components, a sub-assembly edited in place, datums on another
component frozen and kept when it is deleted, a Circular Pattern about
the assembly's axis, a 2 x 3 pattern's copy released, jointed, kept
through quantity changes, save and reopen and undone, a Mirror's and a
Pattern at Points' copies released), `tools/ui-assembly-release-copy-test.sh`.

## Find Repeated Parts

```json
{"cmd": "find_repeated_parts", "feature": "F1"}
{"cmd": "find_repeated_parts", "feature": "F1", "tolerance": 0.001}
{"cmd": "import_file", "path": "assembly.step", "repeated_parts": true}
```

| Command | Fields | Result |
|---|---|---|
| `find_repeated_parts` | `feature` (a base feature's uid), `tolerance` (mm, optional; greater than zero; default the design's join tolerance, else 0.01 mm) | `components`: `component`, `name`, `feature`, `body`, `occurrences`, `copies`; `kept`; `combines` |

A file whose parts are copies with their placements baked in (a STEP
file without an assembly, a flat export) comes in as one base feature of
many bodies, each its own B-rep. Find Repeated Parts
(`document/repeated_parts.rs`) finds the bodies of a base feature that
are copies of one another moved by a rigid motion and makes each kind
one component placed once per copy:

- **The component:** the first body of each kind (in the feature's
  order) moves into a new component named after it, where it is, by a
  `component_from_bodies` feature in the base feature's component: it
  keeps its id, name, colour, material and appearance, in its own
  coordinates (the base feature's component's). Each copy becomes an
  occurrence of that component in the same parent, placed where the copy
  was (`<component>:2`, `:3`, …), and its B-rep data leaves the base
  feature, with its name and attributes.
- **What stays:** bodies that copy none stay in the base feature, with
  their ids, names and face names: a body after one that was taken out
  keeps its number (`F1.b6`) and its first face (`F1:import(32)`) as
  `number` and `first_face` in its entry of the base feature's `bodies`
  (left out where they are its place and the faces counted before it).
  Mesh bodies, bodies of another component and bodies with face-level
  looks (face appearances, a print bed face) are not compared, nor are
  bodies that a print plate item (`{"body": …}`) or a comment names:
  they keep their items and comments where they are.
- **Copies** ([`Kernel::rigid_copies`], `geometry/repeated_parts.hpp`):
  bodies of the same topology counts (faces, edges, vertices), volume,
  area and principal moments of inertia, of which a frame of principal
  axes through the centre of mass, fitted by least squares, puts every
  vertex and face centroid within `tolerance` mm (beside the vertices'
  own tolerances, the file's precision) of the other's. A body with a
  symmetry has several frames (the axes' signs; about an axis of equal
  moments, the directions to its farthest points): they are tried until
  one matches. A mirror image is not a rigid motion: the mirror image of
  a body without a mirror symmetry stays its own body. Bodies of
  another colour, material, appearance, visibility or transparency than
  the first of their kind are another kind, and so are bodies whose own
  properties (print values among them, `set_property` on the body)
  differ from the first's: a copy's occurrence shows the first body,
  whose properties are then the copy's; a copy's own entry goes with it.
- **`tolerance`:** mm, greater than zero (`the tolerance must be greater
  than zero, got … mm`); the join tolerance of the feature's component (an
  importer's, or a copy's own) when left out, else 0.01 mm.
- **One undo step** (`Find Repeated Parts in Base1`). Nothing found
  changes nothing (no undo step).
- **Later features** (a file's bodies joined into one by a Combine): the
  `component_from_bodies` features go right after the base feature,
  before the features that use its bodies. A combine of the base
  feature's component (suppressed or not) takes its tools among the
  bodies where the occurrences show them: a copy's tool becomes the first
  body in the copy's occurrence (`{"body": "F1.b0", "occurrence": "O2"}`),
  the first body's its own occurrence; its target, and any body another
  later feature names (by its id or by one of its faces,
  `F1:import(12)`), stays in the base feature and is not compared, so
  nothing after it changes. A combine that consumes its tools consumes
  them from their components.
- **Refused:** another feature than a base feature, a base feature that
  joins, cuts, intersects or replaces bodies, one after the timeline
  marker or one that did not build, and a linked component's.
- **Result:** `components` (per component: `component`, `name`,
  `feature` (the `component_from_bodies`), `body` (the first body),
  `occurrences` (the first body's own, then one per copy), `copies` (the
  bodies the occurrences after the first stand for)), `kept` (the base
  feature's bodies that copy none or that a later feature names),
  `combines` (the combines whose tools it moved into occurrences).
- **At import:** `import_file` with `repeated_parts` runs it in the
  import's own undo step (`Import assembly.step`) with either
  `structure`: `base` (and a file without an assembly): on the one base
  feature; `components`: on each part's base feature, so copies the file
  holds inside one part become occurrences of a component in that part
  (the parts the assembly places more than once are shared by it
  already). Its reply adds `repeated_parts`, the result above, of all of
  them together. A failure takes the import back. The application's
  Import STEP dialog offers it as **Find repeated parts** (off by
  default, `app/COMMANDS.md`).

Tests: `core.model.assembly` (`repeated_parts_tests.rs`, mock kernel:
components and occurrences, the ids and face names left, a colour that
splits a kind, refusals, one undo step, the import's option),
`geometry.repeated_parts` (OCCT: a pinwheel with a quarter-turn symmetry
copied four times, one turned by its symmetry, one about a slanted axis,
its mirror image apart; a propeller turned by its half-turn symmetry).

## Pocket Insert

### Pocket Insert definition: pocket_insert

`add_feature`, `edit_feature` and their previews take a `pocket_insert`
definition. The feature seats the picked part occurrence with a rigid
joint, cuts its pocket into the target and opens a sideways insertion
slot. All three are computed as one timeline feature and undo step.

```json
{"type": "pocket_insert",
 "context": {"component": "C0", "occurrence": ""},
 "target": {"component": "C1", "occurrence": "O1", "body": "F2.b0"},
 "target_axis": {"origin": [4, 5, 0], "direction": [0, 0, 1]},
 "target_face": {"body": "F2.b0", "face": "F2:end(r{c1})"},
 "exit_face": {"body": "F2.b0", "face": "F2:side(c1)"},
 "part_occurrence": "O2",
 "part_face": {"body": "F5.b0", "face": "F5:start(r{c1})"},
 "part_axis": "z",
 "offset": 1, "angle": 0.25, "clearance": 0.2}
```

- `context`: the assembly that owns the feature, as a `component` and
  absolute `occurrence` path (an empty path denotes the root).
- `target`: the selected `body`, `component` and absolute `occurrence`
  path, as an explicit Combine Cut target. The target's own component
  or selected machined occurrence keeps the cut.
- `target_axis`: the target's circular hole rim, or an axis accompanied
  by `target_face`, the planar face that sets the zero of `offset`.
  Positive `offset` in millimetres goes into the hole or the picked face
  (default zero).
- `exit_face`: the planar face of the target the slot opens onto.
- `part_occurrence`, `part_face`, `part_axis`: the absolute path and
  the seating face and axis in that component's coordinates. The seat
  follows those references and the part's solid bodies on recompute.
- `angle`: about the target's inward axis, radians. `clearance`: the
  Combine Cut clearance in millimetres, applied to all sides of the tool.
  Both default to zero.
- `sweep_from`: `axis` (default) or `back`. `axis` reports when its start
  section misses part of the insertion silhouette. `back` clears the
  full insertion path. The section travels out along the exit face's
  normal, opposite the part's insertion direction.
- `keep_appearances` (default false, left out when false; the panel's
  Keep Appearances): the pocket's faces keep the seated
  part's looks ([Faces keeping tool
  appearances](solid-features.md#faces-keeping-tool-appearances)).

An evaluated preview includes `pocket_insert_frame` with its `origin`,
`x_axis`, `y_axis` and `z_axis` in design coordinates. The origin includes
the offset and the axes describe the zero-angle position of the tool.

## Joints

Joints connect occurrences and say how they may move against each other.
They are timeline features of the component they are added in (the active
one, or `component`), recomputed in order like `move_occurrence` and
`capture_position`, and edited, suppressed, reordered and deleted like
other features (`edit_feature` takes the `def` the `feature` query gives).
Joint features recompute nothing of the bodies and are never written to
the result store. They are saved as features (design file round trip);
files without them have none.

Joints are stored, checked, reported and solved (below); the
application's Assemble group adds, edits, drives, drags and animates them
([app/COMMANDS.md](../../../../app/COMMANDS.md), "Joints"), and the `.f3d`
import brings the file's joints in as these features ([.f3d import with
the timeline](import-export.md#f3d-import-with-the-timeline), *From the
dump IR*). Rigid groups (`rigid_group`) join occurrences into one unit for
the joints after them ([Rigid groups](#rigid-groups)); constraint sets
hold occurrences by rows ([Assembly constraints](#assembly-constraints));
motion links couple joints' motions ([Motion links](#motion-links)); a
flexible occurrence lets its component's joints move in its parent
([Flexible subassemblies](#flexible-subassemblies)).

Code: `core/model/src/joints.rs` (kinds, frames, what recompute does),
`core/model/src/features/joint.rs` (definitions),
`core/model/src/document/joints.rs` and `core/model-api/src/joints.rs`,
the joint solver `core/solver/src/rigid.rs`
([README](../../../solver/README.md#joints-rigid-bodies)). Tests:
`joint_tests.rs`, `joint_solver_tests.rs`,
`core/solver/tests/rigid/rigid.rs`, `tools/cli/tests/joints.json`.

### Kinds and frames

A joint joins origin `a` to origin `b`. Each origin resolves to a frame
(an origin and x, y, z axes) on geometry of an occurrence's component
([Joint origins](#joint-origins)), moved into the joint's component by the
occurrences' placements. The joint holds when

`frame_a = frame_b · motion(values) · Rz(angle) · T(x_offset, y_offset, offset) · flip`

`motion` is the kind's free motions at some values, along and about frame
`b`'s axes, composed in the order listed. `T(x_offset, y_offset, offset)`
moves along the joint's x, y and z axes as `angle` turned them, before the
flip and after the free motions, for every kind: the three offsets place
the joint's frame, and the free motions, their limits, `position` and
`start` do not depend on them. `flip` turns frame `a` over (half a turn
about its x axis). Without `flip` the two z axes point the same way: to
put a face on a face (both outward normals), flip. An as-built joint
holds by its recorded relation instead ([As-built joint feature:
as_built_joint](#as-built-joint-feature-as_built_joint)).

| Kind | Free motions | Values |
|---|---|---|
| `rigid` | none | |
| `revolute` | turns about z | `rz` |
| `slider` | slides along `slide_axis` (`x`, `y` or `z`, default `z`) | `tx`, `ty` or `tz` |
| `cylindrical` | slides along z, turns about it | `tz`, `rz` |
| `pin_slot` | slides along x, turns about z | `tx`, `rz` |
| `planar` | slides along x and y, turns about z | `tx`, `ty`, `rz` |
| `ball` | turns about z, y and x | `rz`, `ry`, `rx` |

Slides are millimetres, turns radians (right-handed).

### Joint origins

An origin is `{"occurrence": "O1/O4", "geometry": <reference>,
"direction": {...}, "frame_override": {...}}`. `occurrence` is a path of
occurrences from the joint's component (uids in definitions; `add_joint`
also takes names, `Arm:1/Pin:2`), empty or left out for the component's
own geometry (which never moves). `geometry` is a
[reference](core.md#references-to-geometry) to geometry of the component
the path ends in, resolved there:

| Geometry | Origin | z axis |
|---|---|---|
| planar face | its middle (`Kernel::face_plane`) | the outward normal |
| cylindrical or conical face | the axis point nearest to the face's middle | the axis (along its largest component) |
| toroidal face | the centre | the axis |
| spherical face | the centre | the component's z |
| circular edge | the centre | the axis (along its largest component) |
| straight edge | the middle | along the edge |
| vertex, sketch point, construction point, the origin, a fixed point | the point | the component's z |
| sketch circle or arc | the centre | the sketch's normal |
| sketch line, construction or origin axis, fixed axis | the start or the axis's origin | along it |
| origin plane, construction plane, joint origin, fixed plane | its origin | its normal (its x axis kept) |

Other x axes are the model X projected across z (Y when z is along X).

- **`frame_override`** replaces parts of the frame, in the component's
  coordinates: `origin` [x, y, z], `z_axis`, `x_axis` (projected across
  z); `shift` [x, y, z] then moves the origin along the frame's own axes
  as they are after the override, so that it follows geometry that moves
  (BUILD's corners on a profile's end).
- **`relative`** (inside `frame_override`) gives the origin and the axes
  in the resolved frame's own axes instead: `{"origin", "z_axis",
  "x_axis", "nearest"}`, each part taking the place of the absolute one,
  so that they move and turn with the plane or face the frame is on. With
  `nearest: true` they are measured from the point of the frame's x-y
  plane nearest to the component's origin (with the frame's axes), which
  stays where it is when a planar face, whose frame is at its middle,
  grows in its plane. BUILD writes it for parts placed on a plane or a
  face (*BUILD: profile assemblies*).
- **`thread_end`** (inside `frame_override`, default false): the hole or
  the round end this origin is on takes the joint's threaded end as another
  threaded end would ([Gap: a threaded end in an ordinary
  body](#gap-a-threaded-end-in-an-ordinary-body)). A placement
  writes it; without it the joint stands at the origin, as in a design
  saved before.
- **`direction`** aims an origin on a point or on an edge along an axis
  or a plane's normal ([Origins on a point aimed along a
  direction](#origins-on-a-point-aimed-along-a-direction)).
- **Refused or failing.** A body is no origin (`F2.b0 gives no frame for a
  joint (a face, an edge, a point, a plane or an axis)`). A sketch or
  construction geometry of another component than the path's is refused
  when the joint is added (``a: Sketch1 is in Plate, not in Pin``); a body
  of another component fails the joint at recompute (`body F2.b0 is not
  in Pin at this point of the timeline`). A path to an occurrence that
  does not exist: `a: occurrence O9 does not exist`. A side whose path
  leads through an occurrence that does not place the component of the
  next occurrence on it fails with the side's name in the panel: `Origin
  A cannot be found: an occurrence on its path is placed in another
  component than the path leads through` (`Origin B`, and `Component A`
  or `Component B` for an as-built joint). A joint whose origins cannot
  be resolved (an occurrence that is gone, a face that is gone, a body
  of another component) fails like any feature and moves
  nothing.

#### Origins on a point aimed along a direction

A joint's origin on a point (a vertex, a sketch point, a construction
point, the origin point or a fixed point) resolves to the point with its
component's axes. Its `direction` turns that frame, so that a corner is
aimed along one of its edges without a joint origin feature in the part:

```json
{"occurrence": "O2",
 "geometry": {"body": "F4.b0", "vertex": "V{…}"},
 "direction": {"geometry": {"body": "F4.b0", "edge": "E{…}"}, "reverse": true}}
```

- `direction.geometry` is a [reference](core.md#references-to-geometry)
  with an axis or a plane, of the component the origin's path ends in: a
  straight edge (from its start to its end), a circular edge, a sketch
  line, an origin, construction or fixed axis, or a cylindrical, conical
  or toroidal face (their axes as `resolve_axis` gives them); or a planar
  face, an origin or construction plane, a joint origin or a fixed plane,
  whose outward normal the z axis then takes. A
  point or a body is refused, and so is geometry of another component. A
  fixed point takes only a fixed or an origin plane (another plane would stay
  behind with the component of a link that comes back whole), a part's mount
  frame, and a joint origin of a component of the design itself; a joint
  made along a joint origin of a linked design is refused.
- An origin on an edge (a straight edge's middle, a circular edge's
  centre) takes a direction too: the Joint panel's click on
  a face's corner or on the middle of one of its edges picks the vertex or
  the edge with the face as its direction, so that the origin sits on the
  point and points out of the face (Corner, Edge midpoint).
- The frame stays at the point; its z axis points along the direction
  (`reverse`: the other way) and its x axis is the default for that z
  (the model X projected across z, Y when z is along X), as any frame
  along an axis has it. `frame_override` then applies to the turned
  frame, and `offset`, `angle` and `flip` as for any origin.
- The direction is a reference, not a vector: when the point moves or
  the geometry turns, the next recompute moves or turns the frame with
  it. While a linked design is shown by its envelope, the direction's
  frame is kept with the origin's (`ExternalLink::frames`) and its z
  axis used.
- A direction on another origin (a face, an axis, a plane) is refused
  (`a direction is only for an origin on a point or on an edge: a face, an
  axis or a plane gives its own Z axis`), and so is one in a
  constraint row's or a motion link's reference (`only a joint's origin
  on a point takes a direction`). Joints' and as-built joints' origins
  take it; origins without one resolve without it. An origin that Replace
  Component marked as gone while it has a direction is not refused by the
  check: it fails on evaluation like any marked origin ([Joint references
  through copies](#joint-references-through-copies)).
- `add_joint` and `add_as_built_joint` take `direction` in an origin; the
  `joint_frame` query takes `direction` beside `geometry`, so that a panel
  shows the turned frame before the joint exists; the `joints` query lists
  each side's `direction`.

Code: `core/model/src/features/joint.rs` (`OriginDirection`,
`JointOrigin::direction`, `check_direction`), `core/model/src/joints.rs`
(`direction_frame`, `aimed`, `joint_origin_frame`, `envelope_frames`,
`apply`), `core/model/src/document/joints.rs`
(`Document::joint_frame_directed`). Tests:
`core/model-tests/joints/src/origin_direction_3185_tests.rs` (a vertex
aimed along an edge joined to a construction point aimed along an axis,
the axis turned and the point moved, reversed, the design file and an
edit, refusals, a linked design shown by its envelope) and the Linux UI
test `ui-joint-direction-test.sh` in `tools/`.

### Joint features

Three feature types make and serve joints: `joint` (two origins joined),
`as_built_joint` (two occurrences joined where they are) and
`joint_origin` (a frame of a component's own that joints use). Their
commands are in [Joint commands and queries](#joint-commands-and-queries).

#### Joint feature: joint

```json
{"type": "joint", "kind": "revolute",
 "a": {"occurrence": "O2", "geometry": {"body": "F4.b0", "face": "F4:start(r{…})"}},
 "b": {"occurrence": "O1", "geometry": {"body": "F2.b0", "face": "F2:end(r{…})"}},
 "offset": 0, "angle": 0, "flip": true,
 "limits": {"rz": {"min": "-90 deg", "max": "90 deg", "rest": "30 deg"}},
 "position": {"rz": "45 deg"}}
{"type": "joint", "kind": "cylindrical", "a": {…}, "b": {…}, "offset": 300,
 "start": {"tz": 0, "rz": 0}}
```

- **Fields.** Named `Joint<n>`: `kind`, `slide_axis` (sliders only), `a`,
  `b` ([origins](#joint-origins)), `x_offset` and `y_offset` (across z),
  `offset` (along z), `angle` (about z), `flip`, `limits`, `position`,
  `start`, `offset_from`, `place`. `x_offset`, `y_offset`, `offset` and
  `angle` default to 0, `flip` to false.
- **`place`.** Where origin `b` lies on the flat face it names, written by
  Mount Component ([Mount Component on a flat
  face](linked-designs.md#where-it-lies)): two straight edges (`edge1`,
  `edge2`) or a round edge's center (`center`), `distance1` and
  `distance2` from them (the face's middle without either), `align` (the
  edge x runs along) or `toward` (the round edge x points to). Each edge is
  an origin of `b`'s occurrence. Left out, origin `b` is the face's own.
- **`offset_from`.** Per offset (`x_offset`, `y_offset`, `offset`), the
  two references it is measured between, so that 0 mm keeps two faces
  flush whatever the components' sizes ([Offsets measured from
  faces](#offsets-measured-from-faces)). Left out, every offset is the
  plain value along the joint's axis, as before.
- **`x_offset`, `y_offset`.** Lengths, [values](core.md#values) (numbers,
  parameters or expressions; slots `x_offset` and `y_offset`, parameters
  in the parameters table like `offset`'s). Each is written to the design
  file only when given, and `edit_feature` changes them as any value; a
  joint without them has both at 0. They move origin `a` across the
  joint's z, so that two rails joined at their edges, each origin at its
  edge's middle, lie flush across the edge as well as along it. The
  joints the `.f3d` and other imports and BUILD make have offsets 0;
  `as_built_joint` and `joint_origin` have no X or Y offset.
- **Two occurrences.** The two origins must be on different occurrences
  (`a and b are on the same occurrence (O2)`), and at most one may be the
  component's own geometry (`a joint connects occurrences: a and b are
  both the component's own geometry`).
- **`limits`.** Per free motion of the kind, `{"min", "max", "rest",
  "return_on_release"}`, each optional; `min`, `max` and `rest` are
  [values](core.md#values) (parameters and expressions: a turn's slots
  are angles, `limits.rz.min_angle`, a slide's lengths, `limits.tz.min`).
  min ≤ rest ≤ max is checked when the joint is added or edited (`limits
  of rz: the minimum is greater than the maximum`, `limits of rz: the
  rest value is outside the limits`), and a parameter change that breaks
  it fails the joint. `return_on_release` (true or false, default false)
  sends the motion back to its rest value when a drag lets go; it needs a
  `rest` value (`limits of tz: returning on release needs a rest value`),
  and a constraint set's row limits do not take it ([Return to the rest
  value on release](#return-to-the-rest-value-on-release)).
- **`position`.** Per free motion of the kind, the value it is driven to
  (a [value](core.md#values): `position.rz.position_angle`,
  `position.tz.position`), within its limits (checked like `rest`: `the
  position of rz is outside its limits`). `drive_joint` and
  `drag_occurrence` set it.
- **Driven and free.** A free motion is **driven** (held at a value) by
  its `position`, else by its `rest` value; without either it is
  **free**: it moves as the joints need, stays within its limits, and
  otherwise stays where it is. Driven values say where a motion is, not
  whether it can move: degrees of freedom leave them out.
- **`start`.** Per free motion of the kind, a number (mm, radians): where
  the motion is when the joint places its moving side, instead of the
  value nearest to where that side is. The application's Joint command
  writes 0 for every free motion of a new joint, so that the moving side
  goes where its origin meets the other at the offset and angle (a
  cylindrical joint's offset then moves it), and `drag_occurrence` writes
  the values a drag leaves its free motions at. Unused for a driven
  motion (its `position` or `rest`), for a joint that closes a loop (the
  solver iterates those from where the occurrences are) and when a later
  joint's solve places the joint again where it holds (it starts at the
  values it is at there); kept within the motion's limits. A joint
  without it (designs saved without it, imports, `add_joint` without it) keeps its
  free motions nearest to where the moving side is, so that its offset
  along a free slide only shifts the slide's value.

Code: `JointDef` (`features/joint.rs`; `x_offset` and `y_offset`),
`joints::shifted_alignment` (`alignment` is it with x and y 0), `AddJoint`
(`core/model-api/src/joints.rs`). Tests:
`core/model-tests/joints/src/joint_side_offsets_4298_tests.rs` (a rail
joined edge to edge onto a base lies on its top face with the fronts
flush and the ends flush; the transform with all three offsets and
Angle; the values kept by the design file, an edit with an expression and
a change of the rail; a joint saved without them opens with both 0 and
the same placement).

#### As-built joint feature: as_built_joint

```json
{"type": "as_built_joint", "kind": "revolute", "a": "O2", "b": "O1",
 "origin": {"occurrence": "O2", "geometry": "F9"},
 "relative": [[1, 0, 0, 100], [0, 1, 0, 0], [0, 0, 1, 0]], "limits": {}}
```

- **Fields.** Named `AsBuiltJoint<n>`: `kind`, `slide_axis`, two
  occurrence paths `a` and `b` joined where they are, `relative`,
  `origin`, `limits`, `position`, `slide_direction`, `slide_reverse`.
  Kinds, `limits` and `position` are a joint's ([Joint feature:
  joint](#joint-feature-joint)); it has no `start` and no offsets.
- **`relative`.** `a`'s placement in `b`'s coordinates when it was made
  (rows of a rotation and a translation). `add_as_built_joint` records it
  from the placements at the marker; without it the joint takes the
  placements as they are at its point of the timeline.
- **`origin`** (optional, an [origin](#joint-origins)) is the frame of the
  free motions, `b`'s coordinates without it; an origin on `a`'s side is
  taken where the recorded relation puts it. The joint holds when `a`'s
  displacement from where the recorded relation puts it is the kind's
  motions in that frame (values 0 at the recorded relation).
- **`slide_direction`** turns a slider along a picked line, so that a
  component placed at an angle slides along its own edge: a joint
  origin's form (`occurrence`, a path from the joint's component as
  `origin`'s, and `geometry`) on a straight edge, a sketch line or an
  axis (origin, construction or fixed) of any occurrence, kept as a
  reference and checked as `Want::Line`. `slide_reverse` (default false)
  turns it the other way. Sliders only (`slide_direction is for slider
  joints`); `slide_reverse` needs a `slide_direction` (`slide_reverse
  needs a slide_direction`); the line takes no `direction`
  (`slide_direction: only a joint's origin on a point takes a direction`)
  and no `frame_override` (`slide_direction: a line takes no frame
  override`) of its own.
- **The slide along the line.** At recompute the line's frame
  (`joints::line_frame`: z along it, a straight edge's from its start to
  its end) is taken into `b`'s coordinates as the motion origin is (with
  `a` where the recorded relation puts it when the line moves with `a`),
  and the motion frame is turned about its origin by the least turn that
  brings its `slide_axis` along it (`joints::slide_along`; half a turn
  about the frame's next axis when it is exactly the other way). The
  motion stays `t<slide_axis>`: its limits, rest, `position`, Drive Joint
  and drags keep their form, and the motion origin stays where the motion
  is measured from. Without `slide_direction` the slide is along
  `slide_axis` of the motion frame.
- **A line that is no straight line.** Only evaluation tells whether an
  edge is straight, so the joint is added (or edited) and fails at
  recompute, as other features whose edge must be straight do, and
  nothing moves: an edge that is not straight (a circle, an arc, another
  curve) gives `the slider's direction is a curved edge: a slider slides
  along a straight edge, a sketch line or an axis; pick one of these as
  Slide Direction in the joint's panel`; a line that does not resolve
  gives `the line the slider slides along cannot be found or is not
  straight: pick another direction in the joint's panel`; one Replace
  Component or Update Link marked as gone (on a face no face is) gives
  `the line the slider slides along is gone: its component was replaced
  or changed, and nothing there matches it; pick a new direction in the
  joint's panel`. The same straightness holds where the line is resolved
  for a linked design's envelope frames and its link tree (a curved edge
  gives no fixed axis there). The panel's side: app/COMMANDS.md,
  "As-Built Joint's Slide Direction: a straight line only".
- The line goes along with the joint's other references: `references()`,
  the occurrences it uses, renamed and copied occurrences, a copied
  component's geometry (`follow`), Reparent, Move to Component, Reorient,
  Replace Component (slot `slide direction`), a linked design's envelope
  frames and its link tree (a design linked with its components takes it
  as a fixed axis).

Tests: `core/model-tests/joints/src/slide_direction_3856_tests.rs` (mock
kernel; a rack placed turned about Y and Z: a slider with `slide_axis`
`y` along its straight edge at rest 3 mm, driven to 12 mm, refused at
25 mm past its limit and back at rest; the same after the design file
is opened again, limits, rest and drive included; an edit with
`slide_reverse`, and one without the line back to the frame's Y; a
a line marked as gone;
`a_circular_edge_is_refused_as_the_line_in_words`: a circular edge of the
tilted rack fails the joint in words, the rack does not move, and the
straight edge given instead by an edit slides it along the edge).

#### Joint origin feature: joint_origin

```json
{"type": "joint_origin", "geometry": {"body": "F2.b0", "face": "F2:end(r{…})"},
 "frame_override": {"origin": [5, 5, 10]}, "offset": 0, "angle": 0, "flip": false}
```

- Named `JointOrigin<n>`: construction geometry of its component, a frame
  on `geometry` (as an [origin](#joint-origins)'s) with `frame_override`,
  then moved by `angle` about and `offset` along its z axis and turned
  over by `flip`. `offset` and `angle` are its only offsets.
- Its datum is a plane with that frame (the `datums` query; a sketch can
  be placed on it); joints use it as `"F9"`. Where a feature wants a line
  or a point (a construction axis or point, a pattern's axis, a Flex item's
  node, a Curve on Face's end), `"F9"` is its z axis through its origin, or
  its origin, as a derived part's mount frame is. It has a light bulb like
  construction geometry (`set_feature_visible`), not a joint's eye.
- With `mount` it is a mount frame of the part ([Mount
  frames](linked-designs.md#mount-frames)); its `pitch`, `cells` and
  `footprint` are numbers or values of the parameters.

### What recompute does

A **unit** is a top-level occurrence of the joint's component (the one
its path starts with) with those its rigid groups join to it ([Rigid
groups](#rigid-groups)); it moves as one rigid body. A unit is fixed when
a member is grounded; the component's own geometry (an empty path) is
fixed too.

At its point of the timeline, a joint resolves its frames (in the
components its paths end in, with that point's bodies, sketches and
construction geometry) and the joint solver solves it together with the
joints in effect before it in the same component that share moving units
with it, directly or through each other, from where the occurrences are
at that point:

- **Open chains.** What needs no iteration is placed first, in timeline
  order: a joint between a side that is fixed (or joined to something
  fixed by the joints before it) and one that is not moves the free side,
  with every unit joined to it so far, so that the joint holds at its
  driven values and, for free motions, at its `start` values, else at the
  values nearest to where it is; between two free sides side `a` moves
  onto side `b`. An open chain needs nothing else.
- **Loops.** Joints that close a loop are iterated: the units move as
  little as possible (turns weighed by the size of the joints' layout)
  until every joint holds, driven motions at their values and free
  motions within their limits.
- **A joint moves only what it needs to hold.** The joints before it that
  hold where the occurrences are (driven motions at their values, free
  ones within their limits) are placed again at the values they are at,
  not at their `start` values. Units that hang on the rest only by such
  joints (one joint cuts them off from everything fixed, from the joint's
  own sides and from joints that motion links couple) are left out of the
  solve and move as the unit they hang on moves: a component an earlier
  joint holds on a body keeps its place on that body, also when a loop
  the new joint closes turns the body. Only top-level units that are not
  flexible occurrences hang so. Driven values still apply: an earlier
  joint whose driven motion is not at its value is solved with the new
  one.
- **A unit held to something fixed stops the solve** as a grounded one
  does: a top-level unit that rigid joints before the new one (that no
  motion link couples) join to the component's own geometry, to a
  grounded unit or to a unit held so, and that hold where the occurrences
  are, is fixed in the solve. A new joint on it moves only its other
  side, and the joints beyond it do not come into the solve: a later
  joint does not pull back a part that an earlier joint held on an
  occurrence held so (rigidly to the origin, not grounded) and that a
  move or captured position placed elsewhere afterwards. A joint that
  does not hold where the occurrences are holds nothing so, and neither
  does a joint whose motions are all driven (its values can change, and a
  later joint that contradicts them fails naming it): they are solved
  with the new joint.
- **Pattern copies stay.** A copy that a Rectangular, Circular or Path
  Pattern, a Mirror of components or Pattern at Points places stays in
  the joint solves of the component it is placed in as a grounded
  occurrence does (`joints::stays_in_solve`), as a pattern of bodies'
  copies (the component's own geometry) do, so that it stays in line with
  the others: a joint on a copy moves its other side, the occurrences a
  rigid group joins to a copy stay with it, and a copy inside a flexible
  occurrence stays with that occurrence. The pattern's source is an
  occurrence like any other, and a Move of occurrences moves a copy.
- **Ground.** Ground (`ground_occurrence`) keeps an occurrence where it is
  from then on: grounded before a joint, it stays and the joint moves its
  other side, also when it is the first pick. Grounding after a joint
  moved it keeps it where the joint put it while the joint is there; it
  does not put it back. Deleting the joint, undo or a Move with the
  occurrence's own placement do.
- **Placements.** The units that moved get placement changes of the joint
  feature (each occurrence's placement set), applied as
  `move_occurrence`'s are; the occurrences' own placements stay the
  starting ones (`state` `placed`, `moved`; `satisfied` when nothing had
  to move). Placements set by joints are not cached: grounding,
  ungrounding and moving an occurrence recompute them.
- **Placed again later.** A joint whose moving occurrence a
  `move_occurrence` or `capture_position` later in the timeline places
  again warns, the occurrence its place: `Pin:1 is placed again by a move
  later in the timeline, so it does not stay where this joint puts it`
  (… by a captured position …; the detail names the feature).
- **At the marker** each joint reports its frames and values where the
  occurrences are; a later feature that moved a side (a
  `move_occurrence`) leaves `values` null and `solved` false.

#### Joints that cannot hold

- **Sides that cannot move.** Joints whose sides cannot move only hold or
  fail, saying in words, with the components' names, what holds each
  side: `neither side can move (Pin:1 is grounded, and Plate:1 is in a
  rigid group with Base:1, which is grounded) and the joint does not
  hold`, `both sides move as one (a rigid group joins Pin:1 and Pin:2)
  and the joint does not hold`, or `… is not at its position`. A side
  cannot move when it is the component's own geometry (`an origin on
  Box's own geometry does not move`), when its unit has a grounded member
  (`Pin:1 is grounded`, `… is in a rigid group with Base:1, which is
  grounded`), when it is a pattern's copy (`neither side can move (Seed:3
  is a copy that its pattern places, and Shell:1 is grounded) and the
  joint does not hold`; one in a rigid group with copies: `Pin:1 is in a
  rigid group with Seed:3, a copy that its pattern places`), or when
  joints before it that let nothing move (rigid ones, or those whose
  motions are all driven and in no motion link) join it to such a unit
  (`Plate:1 is joined rigidly to Base:1, which cannot move`; through a
  joint whose motions are driven, a slider at its position, in words that
  name that joint: `Plate:1 is held at its driven position by Joint1 on
  Base:1, which cannot move`). A carriage BUILD placed that a Rigid joint
  or a Rigid Group joins to another carriage is not held so: it follows
  the other (*BUILD: carriages that move together*). The error's places
  are the occurrences that hold them (`{"kind": "occurrence", "path":
  "O1/O4"}`, the path of uids from the root; the application paints every
  body the occurrence places).
- **Both sides in one rigid placement.** A joint or constraint row whose
  two sides lie on different parts of one rigid placement in the
  feature's component (both sides move as one), where this design can
  make that placement Flexible and Flexible would let the parts move
  apart (no rigid group of its component joins them, not both grounded
  there), says so and points to Flexible: `both sides move as one (both
  are in Switch:1, which is rigid; select Flexible on its row in the
  Browser so that its parts move apart)` (`one_unit`,
  `flexible_would_free`).
- **Joints that work against each other** fail the joint feature, which
  moves nothing. The message says in words which joints work against
  each other, by the names the timeline shows, and what to do: `Joint1,
  Joint2 and Joint3 work against each other and cannot all hold: free a
  motion of one of them, or remove one of them`; with driven positions
  among them `Joint1 and Joint4 cannot all hold at their positions: free
  a motion of one of them, remove one of them, or drive only one of
  them`. A loop that cannot close from where the occurrences are (lengths
  or limits keep it apart): `Joint1, Joint2, Joint3 and Joint4 cannot all
  hold from where the occurrences are, as limits or sizes keep them
  apart: change a limit or a size, …`. The error's places are the joints
  (`{"kind": "joint", "feature": "F7"}`), painted as the pointer over a
  joint's Browser row draws it. The detail (the queries' `error`) keeps
  the solver's analysis: `over-constrained: Joint1 (at its rz position),
  Joint2 and Joint4 cannot all hold` (the rank analysis of the joints'
  equations, newest last; `at its … position` names driven values in the
  contradiction), or `the joints cannot all hold (Joint1, Joint2, Joint3
  and Joint4) from where the occurrences are: …`. The joints after it are
  solved without it.
- **Working against each other through a rigid placement.** When the
  joints and constraint rows of a solve work against each other (the
  solver finds them conflicting, `solve_error`) and their sides lie on
  different parts of one rigid placement in the feature's component that
  Flexible would free (`flexible_would_free`, taken across the sides of
  all of them as it is for one joint's two: this design can make the
  placement Flexible, no rigid group of its component joins the parts,
  and they are not all grounded there), the failed feature's notice names
  those parts and the placement and points to Flexible on its row:
  `Joint1 and Joint2 work against each other: Component2:1 and
  Component2:2 both move with Subroot:1, which is rigid; select Flexible
  on its row in the Browser so that its parts move apart` (`… all move
  with …` for three or more parts; `rigid_placement_between`). Its places
  are the relations and the placement. The detail for agents (`error`:
  `over-constrained: … cannot all hold`) stays the solver's analysis. The
  same words come for Joint, As-Built Joint and Constraint Set rows,
  which share the message; a Rigid Group's own hold never gives them, as
  a member picked inside a rigid placement joins nothing. Other conflicts
  keep their own words, and the Joint command asks nothing for a local
  rigid subassembly (message only). Model tests:
  `rigid_placement_conflict_4701_tests.rs` (`mitcad-model-tests-joints`:
  two copies of a component in a rigid subassembly, each joined rigidly
  by a joint of the root to another place on a component of the root,
  give these words with the joints and the placement as places, and both
  joints hold once the subassembly is Flexible; an As-Built Joint and a
  Constraint Set row give the same words; a rigid group of the
  subassembly on both copies, both copies grounded in it, and two joints
  on one top-level occurrence keep the other words; at the root the
  copies are placed independently).

#### What a joint moves in a sub-assembly

A joint, an as-built joint, a rigid group or a constraint set moves,
joins or holds only the units of its own component ([The component that
holds the picks](#the-component-that-holds-the-picks)).

- A path below a top-level occurrence only locates geometry: the joint
  moves the top-level occurrence (the whole sub-assembly) with every
  occurrence inside it at its own placement there, never an occurrence
  inside it; joints inside a sub-assembly are the sub-component's own
  features, solved in its coordinates. A Rigid Joint made in the root
  between a half of a shell (`Shell:1/Upper:1`) and a part beside it
  moves the part when the part is the free first side (`a`), and the
  whole shell, both halves with it, when the half is (or when the part
  cannot move). Nothing else moves: other occurrences, the root's own
  bodies (a Circular Pattern of bodies included) and the joint's own
  component's origin stay. The preview's `placements` list exactly what
  the commit moves; undo, the joint's deletion and a reopen leave every
  placement as it was before the joint.
- A flexible occurrence is the exception ([Flexible
  subassemblies](#flexible-subassemblies)): a path through it
  to an occurrence its component's joints move, or to a free part of it,
  moves that occurrence, for the flexible occurrence alone.

Code: `core/model/src/joints.rs` (`stays_in_solve`, `unit_fixed`,
`flex_unit`, `held_side`, `drag`). Tests:
`core/model-tests/joints/src/independent_placements_3594_tests.rs` (a
shell with two halves off the root's origin, a plate, the root's seed of
four bodies in a Circular Pattern of eight about Z, the shell active and
the joints made in the root: the plate joined to a half moves alone; a
half joined to a point at the pattern moves the shell whole with both
halves; a shell grounded first stays; with a Circular Pattern of a
four-body component instead, a joint on a copy moves the shell and every
copy and the seed stay; a copy and a grounded shell fail in words, and a
drag of a copy is refused; each at the preview, the commit, undo, redo,
the deletion and, for the first, a reopen).

### Joint commands and queries

| Command | Fields | Result |
|---|---|---|
| `add_joint` | `kind`, `slide_axis`, `a`, `b` ([origins](#joint-origins): `occurrence` by uids or names from the component, `geometry`, `direction`, `frame_override`), `x_offset`, `y_offset`, `offset`, `angle`, `flip`, `limits`, `position`, `start` (numbers: where the free motions start, as the definition's; `{"tz": 0, "rz": 0}` puts a cylindrical joint's origins together as the Joint command does), `offset_from` (per offset `{"a", "b"}`, origins as `a` and `b` take them: [Offsets measured from faces](#offsets-measured-from-faces)), `gap` (between two threaded ends: [Gap: joints of threaded ends](#gap-joints-of-threaded-ends)), `name` (default the next `Joint<n>`), `component` (uid or name; the active one when left out) | `uid`, `name`, `parameters` (created), `state`, `solved` |
| `add_as_built_joint` | `kind`, `slide_axis`, `a`, `b` (occurrence paths from the component, uids or names), `origin` (an origin, with `direction` when on a point), `limits`, `position`, `slide_direction` (occurrence by uids or names), `slide_reverse` (default false), `name`, `component` | the same; `relative` recorded from the placements at the marker |
| `drive_joint` | `joint` (uid or name; of a shared name the only joint, [Feature names are not unique](core.md#feature-names-are-not-unique)), `values` (per motion a [value](core.md#values), or null to take the position away), `occurrence` (optional: a flexible occurrence of the joint's component, or one the joint moves inside through flexible occurrences nested in it; [Flexible subassemblies](#flexible-subassemblies)) | `uid`, `parameters` (created), `state`, `values`; with `occurrence`: `uid`, `occurrence`, `parameters` (empty), `values` (its values there), no `state`; where a contact set stopped it also `contact` (the two bodies, `message` `stopped at contact: …`, `fraction`: how far it went, 0 to 1) and `warnings` (that message); one undo step `Drive Joint1` (`Drive Joint1 in Hinge:1`) |

```json
{"cmd": "drive_joint", "joint": "Joint1", "values": {"rz": "crank_angle", "tz": null}}
{"cmd": "drive_joint", "joint": "Joint1", "occurrence": "Hinge:1", "values": {"rz": "90 deg"}}
{"cmd": "add_joint", "kind": "rigid",
 "a": {"occurrence": "Rail:1", "geometry": {"body": "F4.b0", "edge": "E{…|…}"}},
 "b": {"occurrence": "Base:1", "geometry": {"body": "F2.b0", "edge": "E{…|…}"}},
 "x_offset": 6, "y_offset": "4 mm", "offset": -30}
```

- **`drive_joint`** edits the joint's `position`: a parameter
  (`crank_angle`) makes the mechanism follow the parameter (one worked
  out from a driven dimension of an earlier sketch too, in the undo step
  that changes what the dimension measures). A value
  outside the motion's limits is refused (`the position of rz is outside
  its limits`), and so is a motion that follows a cam (`tz follows the
  cam of MotionLink1: drive Cam1 instead`). The motions that motion links
  couple to a driven one let their own positions go and follow it. A
  joint of a linked design is refused, as the linked design changes only
  with its file (`Hinge box is linked from boxes/hinge-box.mitcad; it
  changes only with that file`); its occurrence made Flexible drives it
  with `occurrence`.
- **`drive_joint` with `occurrence`** drives the joint for that flexible
  occurrence alone: the values are the occurrence's own (the design
  file's occurrence `flexible` `position`), the joint's own definition and
  the other occurrences stay. A value past the joint's limits is refused
  as the joint's own drive refuses it (`the position of rz is outside its
  limits`), for every flexible occurrence. Refused for an occurrence that
  is not flexible (`Hinge:1 is not flexible: make it Flexible to drive
  Joint1 in it alone`), a joint of another component that does not move
  inside it (`Joint1 is not a joint of Bracket, which Hinge:1 places`) and
  a motion the joint does not have (`the joint has no free motion tx`).
- **Contact sets.** With contact sets, `drive_joint` (with or without
  `occurrence`), `drag_occurrence` and `joint_drag` move from where the
  joint is toward the values and stop where bodies of a set touch: the
  positions are then where it stopped (numbers) ([Motion studies and
  contact sets](#motion-studies-and-contact-sets)).
- **Deleted and copied.** `delete_occurrence` deletes the joints,
  as-built joints and rigid groups that name an occurrence that is gone,
  with what depends on them; they are in its `deleted`. Copies of
  components (`paste_new`, an inserted copy) take their joints along,
  naming the copies' occurrences.

| Query | Fields | Result |
|---|---|---|
| `joints` | `dof` (default true; false leaves the degrees of freedom out, for a caller that only wants the joints and their motions) | `joints`: every joint and as-built joint in timeline order: `uid`, `name`, `type`, `kind`, `slide_axis` (sliders), `component`, `a` and `b` (`occurrence` (path name), `path` (uids) and what the side is on: [What each side of a joint is on](#what-each-side-of-a-joint-is-on)), an as-built joint's `origin`, `slide_direction` (as `origin` is given) and `slide_reverse`, `motions`, `limits` (per motion `min`, `max`, `rest` as values, `"return_on_release": true` for such a motion), `position` (per driven motion its value), `status` and `error` (the feature's), `level` and `notices`, `state` (`placed`, `satisfied`, or the status: `failed`, `suppressed`, `rolled_back`), `solved` (it holds at the marker), `message` (when it does not: `the joint does not hold at the marker: a later feature moved a side`), `moved` (occurrences placed), `values` (per free motion, at the marker; null when the joint does not hold there), `within_limits`, `beyond_limits` (the motions past their limits), `frames` {`a`, `b`: `origin`, `x_axis`, `y_axis`, `z_axis` in the joint's component, at the marker; an as-built joint's motion frame as each side carries it, turned along its `slide_direction`}, `offset_from` (per offset measured from faces, `a` and `b` as the sides are listed) and `offsets` (`x_offset`, `y_offset`, `offset`: the plain offsets along the joint's axes the joint is placed with, what its offsets and their references give; [Offsets measured from faces](#offsets-measured-from-faces)), `threads` (of two threaded ends; [Gap: joints of threaded ends](#gap-joints-of-threaded-ends)); `rigid_groups`: `uid`, `name`, `component`, `occurrences` (each member's occurrence, the last of its path), `paths` (the members' paths from the component), `names`, `active`, `status`, `error`, `level`, `notices` ([Rigid groups](#rigid-groups)); `constraints`: every constraint set in timeline order: `uid`, `name`, `type`, `component`, `rows` (`row` from 1, `type`, `a` and `b` (and `a2`, `b2` when given) as a joint's sides, `holds` at the marker, `value` of a row with limits, `moved_off_by`: the uid of the later feature that moved a row that held off it, [Constraint rows a later Move moves off](#constraint-rows-moved-off-later)), `status`, `error`, `state` (`placed`, `satisfied`, or the status), `moved`, `solved` (every row holds) ([Assembly constraints](#assembly-constraints)); `links`: per motion link `uid`, `name`, `type`, `component`, `coupling`, `a` and `b` (`joint`, `name`, `motion`; `occurrence` and `occurrence_name` for a joint inside a flexible occurrence), `reverse`, `status`, `error`, `state` (`placed`, `satisfied`, `failed`, `suppressed`), `solved` (b follows a at the marker), `ratio` (a linear coupling's b per a), `offset`, `values` (`a`, `b` at the marker), `moved` ([Motion links](#motion-links)); `dof` (left out with `"dof": false`): per component with joint features (and each parent of a flexible occurrence), `component`, `total`, `overconstrained`, `redundant` and `conflicting` (joint uids), `units` (`occurrences` moving as one, `names`, `grounded`, `dof`, `mobile`, `joints`, `held` (why a part BUILD placed does not drag, in words), `under` (the flexible occurrence it lies in) and `within` (nested: the chain of flexible occurrences' uids, outermost first)); `flexible`: per flexible occurrence `occurrence`, `name`, `component`, `parent`, `values` (its own values of its component's joints at the marker, per joint uid) ([Flexible subassemblies](#flexible-subassemblies)) |
| `joint_dof` | `occurrence` (uid, name or path) | in its parent component: `occurrence`, `name`, `component`, `grounded`, `group` (the occurrences moving with it), `dof`, `mobile`, `motions` (none when grounded, all six without joints, its joint's with one, null with more), `joints` (`uid`, `name`, `kind`, `other` (the other side's path name, the component's name for its own geometry), `motions`), `held` (why a part BUILD placed does not drag, in words; null otherwise). Refused in words where the timeline marker is before the pattern that places the occurrence, or that pattern has no result, and where the component's joints cannot be analysed |
| `joint_frame` | `occurrence` (a path from `component`, uids or names; empty: its own geometry), `geometry`, `direction`, `frame_override`, `component` (the root when left out) | the frame the origin gives at the marker, placed by the path into `component`'s coordinates: `origin`, `x_axis`, `y_axis`, `z_axis`; `component` (the one the path ends in) and `local` (the frame in its coordinates); refused for geometry of another component than the path's |

- **Degrees of freedom are exact**: the rank of the joints' equations
  where the occurrences are (the joint solver's analysis; driven values
  left out). `total` is what all units can do together (6 per unit that
  is not grounded less the rank); a unit's `dof` is what it can do with
  the other units held where they are, 0 when grounded. A four-bar
  linkage has `total` 1 while each link alone has 0. A unit is `mobile`
  when it moves in some motion of all units together (the others free
  too): each link of the four-bar linkage is; a unit rigidly joined to
  the component's own geometry or to a grounded one is not (nor is a
  grounded one), and a drag of it moves nothing. `redundant` lists joints
  whose equations repeat earlier ones (they hold: two hinges on one axis,
  the closing joint of a planar loop), `conflicting` those that
  contradict earlier ones where the occurrences are; `overconstrained`
  when either is not empty. Only joints that recomputed count. Inside a
  flexible occurrence, units are listed with `under` ([Flexible
  subassemblies](#flexible-subassemblies)). Their analysis takes seconds
  in a large assembly. A component's answer is kept until its joints,
  constraints, motion links, rigid groups, grounding, flexible
  occurrences or placements change; a caller that does not need it leaves
  it out with `{"query": "joints", "dof": false}`.

#### What each side of a joint is on

The `joints` query says what each side of a joint is built on, so that
the application can highlight it (app/COMMANDS.md, "Joints", *Joint
highlight*) without reading the definitions:

- A `joint`'s `a` and `b`, and each constraint row's `a`, `b` (and `a2`,
  `b2` when given), have besides `occurrence` and `path`: `geometry`, the
  reference as the definition stores it (`{"body", "face"}`, `"F9"`,
  `"xy"`, `{"point": [x, y, z]}`, `{"mount": "F7:mount(end_a)"}`, …);
  `on`, what it is: `face`, `edge`, `vertex`, `body`, `sketch_curve`,
  `sketch_point`, `origin` (an origin plane, axis or the origin),
  `construction` (a construction plane, axis or point), `joint_origin`,
  `fixed` (a fixed plane, axis or point: in no geometry) or `mount` (a
  derived part's mount frame, BUILD); `direction` and `frame_override`
  when the side has them, as the definition has them; and `component`,
  the component the path ends in (the feature's own for an empty path;
  left out when the path leads nowhere).
- An `as_built_joint`'s `a` and `b` have `on` `occurrence` and their
  `component`; its motion origin, when it has one, is `origin`, and its
  slider's line `slide_direction`, each a side as above.

```json
{"name": "Joint1", "kind": "revolute", "component": "C0",
 "a": {"occurrence": "Pin:1", "path": ["O2"], "component": "C2", "on": "face",
       "geometry": {"body": "F4.b0", "face": "F4:start(r{…})"}},
 "b": {"occurrence": "Plate:1", "path": ["O1"], "component": "C1", "on": "face",
       "geometry": {"body": "F2.b0", "face": "F2:end(r{…})"},
       "frame_override": {"origin": [5, 5, 10]}},
 "frames": {"a": {"origin": [20, 20, 10], …}, "b": {…}}}
```

Model test: `joint_tests.rs`, `the_joints_query_says_what_each_side_is_on`.

### The component that holds the picks

A joint, an as-built joint, a rigid group or a constraint set moves,
joins or holds only the units of its own component. Made in a
sub-assembly, it cannot place that sub-assembly in its parent; made in
the parent (`add_feature`'s or `add_joint`'s `component`), the same joint
moves the sub-assembly's occurrence whole, its own joints and rigid
groups kept ([What a joint moves in a
sub-assembly](#what-a-joint-moves-in-a-sub-assembly)). The `joint_holder`
query finds the lowest component that holds every pick, so that the
application can offer it (app/COMMANDS.md and app/COMMANDS-2.md, "The
component that holds the picks"):

| Query | Fields | Result |
|---|---|---|
| `joint_holder` | `occurrences` (two or more: each pick's occurrence path from the root, uids or names; `""` for the root's own geometry), `component` (the one compared with it; the active one when left out) | `component` (the holder's uid) and `name`, `path` (the occurrence path from the root that places it, uids; `""` for the root), `active` and `active_name` (the component compared), `relation`, `picks` (per pick, in order: `path` from the holder, `top` the holder's top-level occurrence it lies in, null for the holder's own geometry, `occurrence` its name, `name` its component's name, the holder's for its own geometry), with `inside` also `whole` (a component name) and `whole_occurrence`; `error` when no joint joins the picks even there; `editable`, `linked`, `linked_name` and `flexible` ([The holder in a linked design](#the-holder-in-a-linked-design)) |

- `relation`: `same` (the compared component is the holder), `inside`
  (it is placed under the pick of `whole_occurrence`: a joint made in it
  moves only its own parts, one made in the holder moves `whole` as a
  whole), `above` (it holds the holder: every pick lies in one of its
  top-level occurrences, which a joint made in it moves only whole) or
  `apart`.
- `error`, in words: every pick on one occurrence (`both picks are on
  Pin:1: a joint joins two different components`). A rigid group that
  joins both sides in the holder is not found here: the joint's recompute
  says so (`both sides move as one (a rigid group joins …)`).
- Refused: fewer than two picks, a path that does not lead from the root
  (`no occurrence Frame:1/X`).

```json
{"query": "joint_holder", "occurrences": ["Roller:1/Shaft:1", "Frame:1"]}
{"component": "C0", "name": "Root", "path": "", "active": "C1", "active_name": "Roller",
 "relation": "inside", "whole": "Roller", "whole_occurrence": "O1",
 "picks": [{"path": "O1/O2", "top": "O1", "occurrence": "Roller:1", "name": "Roller"},
           {"path": "O5", "top": "O5", "occurrence": "Frame:1", "name": "Frame"}]}
```

Model test: `joint_holder_tests.rs` (`joint_holder` in
`core/model/src/joints.rs`).

#### The holder in a linked design

The `joint_holder` query also says what the holder allows, so that a
joint or constraint of the root between two parts of a design linked
whole and rigid is not offered in the linked design, which would refuse
it as read only (`mitcad_model::Document::joint_holder_reach`,
`core/model/src/document/joint_holder_reach.rs`):

| Field | Meaning |
|---|---|
| `editable` | Whether a feature can be made in the holder from this design: false for a linked design, a component inside one and the assembly around a design edited in place. |
| `linked`, `linked_name` | The linked design the holder is or is part of (uid, name); left out for a component of this design. |
| `flexible` | With `relation` `above` (the compared component holds the holder further up) and no `error`: `occurrences` and `names` (the placements from the compared component down to the holder, outermost first), `make` and `make_names` (those not Flexible yet), `free` (true when none is to be made and nothing holds the picks: a feature of the compared component moves them as they are) and `held` (why, with them all Flexible, it still could not, in words with component names only). |

`held` says, for instance, `Cap:1 is rigid in Switch, which changes only
in its own design` (a placement inside a linked design is Flexible as the
design has it), `a rigid group or a rigid joint of Switch holds Base:1 and
Cap:1 together` (the holder's own rigid groups and rigid joints, through
each other, hold every pick in one set), or, when no pick moves, why each
does not (`Base:1 is grounded in Switch`, `a pattern of Switch places …`,
`Switch's own geometry moves only with Switch:1`, a placement made
Flexible by MitCad 0.63.0 or earlier). A pick moves in the last placement
when it is a free part there (a new Flexible placement frees its parts,
`Flex::new`) or the holder's joints move it, and no member of its unit is
grounded or a pattern's copy (as `crate::joints::flex_unit` decides in the
solve).

```json
{"query": "joint_holder", "occurrences": ["O1/O3", "O1/O4/O6"]}
→ {"component": "C1", "name": "Switch", "path": "O1", "relation": "above", …,
   "editable": false, "linked": "C1", "linked_name": "Switch",
   "flexible": {"occurrences": ["O1"], "names": ["Switch:1"], "make": ["O1"],
                "make_names": ["Switch:1"], "free": false}}
```

Two messages point to Flexible: a joint or constraint row with both sides
in one rigid placement ([Joints that cannot
hold](#joints-that-cannot-hold)), and Pose Component and Pose by Move on a
part of a linked design, refused (`check_posable`: `Cap is part of Switch,
which is linked from …; it changes only with that file`), which add a
sentence when the linked design is placed once in a component this design
changes: `To move its parts in this design, select Flexible on Switch:1's
row in the Browser and place them with joints and constraints`, or,
Flexible already, `Switch:1 is Flexible: drag its free parts, or place
them with joints and constraints of this design`. The app's linked notice
shows it after its own words, beside Edit in Place
(`LinkedRefusal::more`). A Rigid Group of the root reaches the free parts
of a Flexible placement too ([Rigid groups on the parts of Flexible
placements](#rigid-groups-inside-flexible-placements)),
and its question offers Flexible as a joint's does.

Model tests: `linked_flexible_holder_4005_tests.rs`
(`mitcad-model-tests-joints`): the answer for a rigid linked placement
(Flexible offered), a Flexible one (`free`), a linked design whose own
rigid group joins the picks (`held`) and a local rigid subassembly
(editable); a root constraint set and a rigid joint between two free
parts of a Flexible linked placement hold, a part's own components move
with it, and the design's own placements and its file do not change; a
revolute joint of the root between free parts driven 90° and a slider
joint dragged along; the refusals' words.

### Joint references through copies

What re-points a joint's references keeps its origins, their directions
and an as-built slider's line together.

- **An occurrence given a copy of its component.** `Document::make_unique`
  (the `.f3d` import's: an occurrence inside a copied document that the
  design arranges differently from the others gets a copy of its
  component) keeps the occurrence's uid. The joints, as-built joints,
  assembly constraints, bound lengths, edge frames, motion links' frames,
  Envelopes, wood joints, Mortises and Tenons, Pocket Inserts, and patterns and mirrors of components of the outer
  components whose occurrence paths lead through that occurrence then name
  the copy's occurrences after it, and the geometry at the end of such a
  path the copy's features (`joints::follow_copy`); so do their links to
  geometry
  ([Links between components](#component-links-in-copies-and-moves)).
  Paths through the other occurrences of the original component keep its
  occurrences. What is copied from before such a feature goes right before
  it in the timeline (a feature names earlier features only), the rest at
  the marker. One undo step takes all of it back.
  A side whose path still leads through an occurrence that places another
  component fails with the side's name (`Origin A cannot be found: …`,
  [Joint origins](#joint-origins)). Model test:
  `make_unique_joint_2705_tests.rs`; the reported package's check counts
  such failures (`tools/cli/f3d-reported-package-test.py`).
- **`replace_component`** matches an origin's `direction` as it matches
  the origin's geometry (by name, else by place, faces, edges and
  vertices shared with the other references; construction geometry,
  sketch curves and mount frames by the feature map, a frame by its own
  name ([How mount frames are
  paired](linked-designs.md#how-mount-frames-are-paired)); an origin axis or a
  fixed axis of the occurrence stays) and reports it as a row of
  `references` of its own, `slot` `a: direction` (`b: direction`,
  `origin: direction`), with `matched` and a `message` in words: `its
  direction is along the replacement's edge of the same name`, or,
  unmatched, `the replacement has no edge that matches its direction by
  name or by place; the direction is lost, and the joint fails until it
  is given a new one`. An unmatched direction is marked as the origin's
  geometry is (on a face of the replacement no face is,
  `FaceName::replaced`), so the joint stays and keeps its direction
  field; it then fails with `the geometry its direction was along is
  gone: its component was replaced or its file changed, and nothing there
  matches it; pick a new direction in Edit Joint` (also for a face a
  linked design read again does not have, `linked_faces.rs`). An as-built
  slider's line is matched as slot `slide direction`.
- **A link of a design's one component that comes back whole**: the
  direction goes along with its origin's path, through the new
  occurrence: an origin on the link's bodies, or one whose direction is
  on them, in `move_features::follow_origin` (which reads the direction's
  references too), and one on a fixed point or the origin point aimed
  along a fixed or origin axis in `DocState::deepen_fixed_origins`.
- **Update Link** keeps a direction on a linked design's face renumbered
  in the file as it keeps the origin (`linked_faces.rs` renames every
  reference of the definition), and a linked design's own joint aimed
  along an axis that its file turns is read again turned (its frames come
  from `joints::resolved_origin_frame`).

Code: `core/model/src/document/replace_component.rs` (`OriginRefs`,
`origins_mut`, `direction_message`), `core/model/src/features/joint.rs`
(`OriginDirection::kept`, `check_direction`), `core/model/src/joints.rs`
(`joint_origin_frame`, `apply`). Tests:
`core/model-tests/links/src/origin_direction_3388_tests.rs` (a linked
bracket's corner aimed along a round face replaced by an edited copy, both
matched by name and the part held where it was; a construction axis the
replacement does not have, reported and failing in words; a linked
design's own joint whose axis the file turns, updated; a one-component
link that comes back whole with joints aimed along its face and its
origin X axis).

### Joint drags

| Query | Fields | Result |
|---|---|---|
| `joint_drag` | `occurrence` (uid, name or path from the root; a path through a flexible occurrence, `Hinge:1/Arm:1`, drags in its parent, for the flexible occurrence alone, [Flexible subassemblies](#flexible-subassemblies)), `point` (the grabbed point, in the parent component's coordinates, moving with the occurrence; its origin when left out), `from` (where the contact sets are checked from: the last answer's `reached` of the same drag; `point` when left out), and one of `target` (a point) and `ray` (`origin`, `direction`: the pointer's ray, [Drags that follow the pointer](#drags-that-follow-the-pointer)) | `placements` (the occurrences that would move: `occurrence`, `name`, `transform` rows in the parent component), `values` (per joint uid of the parent component, its motions' values), `design` (each moved path from the root and its 4 x 4 `transform` in the design), `reached` (where the grabbed point was pulled to), `contact` (where a contact set stopped it, as `drive_joint`'s without `fraction`); inside a flexible occurrence also `flexed` (per occurrence moved there: `flexible` (the flexible occurrence), `occurrence`, `name`, `transform`; `within`, the chain of flexible occurrences, outermost first, when nested) and `flexible_values` (per flexible occurrence, per joint uid, its motions' values); changes nothing |

| Command | Fields | Result |
|---|---|---|
| `drag_occurrence` | as `joint_drag` | as `joint_drag`; one undo step `Drag Pin:1`, none when nothing changes |

```json
{"cmd": "drag_occurrence", "occurrence": "Rocker:1", "point": [130, 0, 0], "target": [140, -10, 0]}
{"cmd": "drag_occurrence", "occurrence": "Hinge:1/Arm:1", "point": [50, 0, 0], "target": [0, 50, 0]}
```

- **`joint_drag`** pulls `point` toward `target` while every joint in
  effect at the marker in the occurrence's parent component holds (driven
  motions follow like free ones, limits hold), moving the other units as
  little as possible: as near as the joints let it. For a UI's drag
  preview: call it per pointer position, then `drag_occurrence` on
  release. The application's drag previews are `joint_drag` queries run
  off the UI thread (`app/COMMANDS.md`, "Contact-checked drags").
- **What does not drag.** A grounded occurrence (`Crank:1 is grounded`);
  a pattern's copy (`Seed:3 is placed by its pattern; edit the pattern to
  move it`); a unit that is not `mobile` moves nothing. The joints BUILD
  placed its parts with keep their driven values, and a part BUILD placed
  does not drag (`Arm:1 stays where it was placed: move it with
  Placement`), but a carriage on its rail (*BUILD: drags and travel
  limits*). A part of a linked design moves only inside a flexible
  occurrence of it, for that occurrence alone. Points that are not
  finite are refused (`the points must be finite`), and so is a drag
  without `target` or `ray` (`give target or ray`) or with both (`give
  target or ray, not both`).
- **Inside a flexible occurrence** the drag moves the occurrences its
  component's joints move, and its free parts, for the flexible
  occurrence alone ([Flexible
  subassemblies](#flexible-subassemblies)); the release check
  covers them ([The release check covers flexible
  occurrences](#the-drag-release-check-in-flexible-ones)).

#### What a drag keeps

`drag_occurrence` keeps where `joint_drag` puts the occurrences:

- Their own placements become the dragged ones, each made a rotation and
  a translation (a placement with no rotation near it moves nothing);
  every driven motion that moved is driven to its new value (its
  `position` becomes the number), and a joint whose free motions moved
  keeps their new values as its `start`. The joints before the marker
  then reproduce the dragged placements. A drag of a joined occurrence
  takes its Assembly Pose away ([Assembly Pose](#assembly-pose)).
- **Placed by a feature.** An occurrence a `move_occurrence` or
  `capture_position` before the marker places keeps its own placement:
  the drag is kept when the joints, with their start values, put it where
  the drag left it, else refused (`Pin:1 is placed by Move1 in the
  timeline; capture the position instead`).
- **Placement read by linked geometry.** An occurrence whose own
  placement a feature before its first joint reads through linked
  geometry keeps its own placement too: a sketch on a face of another
  component (its `plane_link`), a linked projection, or another link
  whose source or target path goes through the occurrence (past the part
  both paths share). That placement places the linked geometry in the
  occurrence's component (`T = placement(target)⁻¹ ·
  placement(source)`), so writing it would move the sketch, and the body
  made from it, the other way in the component. The joint keeps the
  drag's free motions as its `start` values and places the occurrence
  where the drag left it, and the release check refuses the drag, naming
  the joints that would not hold, when the recompute in timeline order
  puts it elsewhere. This applies when that first joint is a Joint (an
  as-built joint or a constraint set takes where the occurrence is from
  its own placement, which the drag writes). The linked sketch stays
  where it is in its component, the saved design keeps the joint's start
  values, and undo and redo bring the poses back. Code:
  `core/model/src/document/joints.rs` (`drag_occurrence_from`,
  `own_placement_linked`). Tests:
  `core/model-tests/joints/src/linked_sketch_drag_3596_tests.rs` (a block
  sketched on the grounded block's top face, with and without a Move of
  the grounded block between the sketch and the joint: drags along x, y
  and out of the plane kept at release, on recompute and reopened; the
  grounded block does not drag; a block sketched on its own plane drags)
  and `cli.planar_drag_linked_sketch_reported`
  (`tools/cli/planar-drag-linked-sketch-reported-test.cmake`, the reported
  design under `MITCAD_MITCAD_REPORTED`, skipped without it).
- **Relations that would fail.** A drag after which a joint, as-built
  joint, rigid group, constraint set or motion link that held would fail,
  recomputed in timeline order, moves nothing: `Arm:1 was not moved:
  where the drag would leave it, AsBuiltJoint1 would no longer hold
  (AsBuiltJoint1: over-constrained: …)`. (An as-built joint whose motion
  origin is on another occurrence is one such: the drag cannot know that
  its axis moves with that occurrence.)
- **The release keeps what the preview showed.** After the recompute in
  timeline order, every occurrence the drag moved (also one no
  `move_occurrence` or `capture_position` places, and one inside a
  flexible occurrence) must be where the drag left it, within the model's
  geometric tolerance (0.01 mm, 1e-5 in its rotation's entries), else the
  drag is refused atomically (no undo step, every placement and feature
  as it was), naming the joints and rows on the moved occurrences that do
  not hold: `Cap:1 was not moved: recomputed in timeline order, Joint1
  would not hold, and Cap:1 would not stay where the drag leaves it`
  (several: `… Joint1 and Joint2 would not hold together, and …`; none
  found: `… the joints would not keep Cap:1 where the drag leaves it`).
  Motions that return on release are exempt: they put what they move at
  their rest values instead. Joint limits and contact stops hold, a
  cancel changes nothing, and a kept drag is a single undo step.

#### Drags start where the components are shown

`joint_drag` and `drag_occurrence` start from the placements at the
marker, the pose the design shows. When a joint or constraint row the
drag holds (those in effect in the component the drag is solved in) does
not hold there, for example a slider whose side a later alignment moved
off it, or alignments that contradict each other, the drag solver would
jump to another pose of the joints at the first move, before any travel.
Such a drag is refused before it moves anything, naming the joints and
rows that do not hold:

```json
{"query": "joint_drag", "occurrence": "Cap:1", "point": [1, 0, 7.584], "target": [1, 0, 7.584]}
```

refused with `Cap:1 cannot be dragged: Joint1, Constraint1 row 1 (align)
and Constraint3 row 1 (align) do not hold together where the components
are, so the drag would make them jump; edit or suppress one of them` (one
name: `… Joint1 does not hold where the components are, so the drag would
make them jump; edit or suppress what conflicts with it`). The check asks
the solver for a drag without travel (the grabbed point pulled to itself)
only when a relation does not hold, and refuses when that drag would move
an occurrence by more than 0.01 mm or 1e-5 in its rotation's entries (the
model's geometric tolerance): rounding of a joint that holds to a few
micrometres does not refuse. `drag_occurrence` refuses with the same text,
with no undo step and nothing moved. The app's drag preview shows the
refusal in the status bar, as other refused drags (app/COMMANDS.md,
"Drags start where the components are shown").

Command scripts (`mitcad-cli run`) can expect such refusals:
`{"expect": {"query": {...}, "error_contains": "…"}}` (without
`"feature"`) expects the query refused with that text, and
`{"expect": {"command": {...}, "error_contains": "…"}}` the command
refused with it, no undo step made and every occurrence where it was
(`core/model-api/src/script.rs`).

Code: `core/model/src/joints.rs` (`drag_start_conflict`, `same_pose`,
`relation_holds`), `core/model/src/document/joints.rs`
(`joint_drag_from`, `drag_occurrence_from`, `drag_start_refusal`,
`kept_where_dragged`). Tests:
`core/model-tests/joints/src/drag_start_conflict_3345_tests.rs` (mock
kernel, links: a drag without travel moves nothing, a release recomputes
to its preview with one undo step and stops at the limit; a slider a
later captured position moved off refuses the preview and the release by
name and moves nothing; the script expectations), and the ctests
`cli.drag_start_conflict_reported` (the reporter's three cylinders
rebuilt with commands: preview and release refused, nothing moved) and
`cli.drag_release_kept` (`tools/cli/tests/`).

#### Drags that follow the pointer

`joint_drag` and `drag_occurrence` take the pointer's ray instead of a
`target` point: `ray` {`origin`, `direction`}, in the dragged
occurrence's parent component's coordinates (as `point`), `direction` any
length but not zero. One of `target` and `ray` is given; a ray without a
direction or with a number that is not finite is refused (`the ray must
be finite and have a direction`).

```json
{"query": "joint_drag", "occurrence": "Component2:1", "point": [100, 75, 40],
 "ray": {"origin": [400, -200, 380], "direction": [-0.577, 0.577, -0.577]}}
```

- The grabbed point goes where the joints let it lie nearest the ray, so
  that it stays under the pointer where they let it: a planar joint takes
  it to where the ray crosses the plane it moves in (seen at any angle); a
  slider to the point of its line nearest the ray; a turn to the angle
  whose point lies nearest the ray; combinations (a cylindrical joint, a
  pin-slot, a ball, constraint rows, rigid groups, a part inside a
  flexible occurrence) to the place they allow nearest the ray. A ray
  along the plane the point moves in moves it across the ray only, not
  along it. The answer's `reached` is where the grabbed point went.
- Limits and contact sets stop it as they stop a drag toward a point: with
  contact sets the way from `from` (the last preview's `reached`) to that
  place is checked, and the drag stops where the bodies touch. Return on
  Release, the undo step and the refusals are those of a drag toward a
  point.
- A `target` point (scripts, MCP) pulls the grabbed point toward it as
  near as the joints let it. A point on the plane through the grabbed
  point that faces the viewer is under the pointer only when the joint's
  motion lies in that plane; the ray is under the pointer wherever the
  joints let the point go.
- The view's component drag passes the ray at each mouse move and at the
  release (`OcctViewer::pointerRay`); a free Assembly Pose drag moves by
  the pointer's motion on the plane facing the viewer.

Code: `RigidSystem::drag_to_line` (`core/solver/src/rigid.rs`) with the
drag's line goal (`Pull::Line`, `core/solver/src/solve.rs`: each step is
the Gauss-Newton step of the point's distance to the line within what the
linearized joints allow, so a planar joint or a slider reaches the ray's
place in one step); `DragTarget` and `Document::joint_drag_toward`,
`Document::drag_occurrence_toward` (`core/model`). Tests:
`pointer_ray_drag_4053_tests` (`core/model-tests/joints`: a planar joint
seen at 60 degrees ends on the ray within 0.000 001 mm, a ray along the
plane, a slider, a turn, a contact set and a limit that stop it, the
refusals), `drags_toward_a_line_put_the_point_nearest_it`
(`core/solver/tests/rigid/rigid.rs`) and the Linux UI test
`ui-joint-drag-follow` (`tools/ui-joint-drag-follow-test.sh`: a box on a
plate with a planar joint, isometric view, the grabbed point within 2 px
of the pointer at each preview; on the stored design
`MITCAD_MITCAD_REPORTED/joint-drag-follow/follow.mitcad` when it is there,
else on the case rebuilt from `tools/cli/tests/joint_drag_follow.json`).

#### Contact-checked drags

A drag checked against active contact sets ([Motion studies and contact
sets](#motion-studies-and-contact-sets)) stops where bodies of a set
touch, and goes on from where its last preview ended rather than sampling
the whole way from the grabbed point at every mouse move and at the
release:

- `from` (in the parent component's coordinates, as `point` and
  `target`) is the point the grabbed point was last pulled to without a
  contact. The motion is sampled from `from` to `target` (every 2 mm, at
  most 16 samples, the step before a contact bisected), so a mouse move
  or a release that comes soon after a preview checks one or two samples.
  Left out, it is `point` (the whole way). Pairs that pass through each
  other where the drag starts (the placements at the marker) are left
  out; the start is asked only of the pairs that pass through each other
  at a sample, so a clear way costs one overlap check per sample and pair
  whose boxes meet.
- The answers have `reached`: where the grabbed point was pulled to, the
  `target`, or the point short of it where a contact stopped the drag;
  the application gives it as the next preview's and the release's
  `from`.
- A cancel of the job (the progress dialog's Cancel, or a preview given
  up for the release) stops the check between its samples and inside the
  kernel's overlap boolean (it runs in a progress range whose user break
  is the job's cancel); the command is then rejected as cancelled and
  changes nothing.
- The kernel keeps the oriented solids and boxes of the bodies it checked
  last (16) rather than making them again per call.

```json
{"query": "joint_drag", "occurrence": "Pinion:1", "point": [30, 30, 15], "from": [28.7, 35, 15], "target": [26, 39, 15]}
{"cmd": "drag_occurrence", "occurrence": "Pinion:1", "point": [30, 30, 15], "from": [26, 39, 15], "target": [25, 40, 15]}
```

Tests: `core.model.joints` (`contact_drag_3048_tests.rs`: a gear pair in
a contact set whose boxes meet while the solids stay clear, dragged
through as one undo step with one overlap check per sample from `from`;
a drag from `from` into a wall stopping at it with `reached` there; a
cancel during the release's check leaving the placements and the undo
history as they were), `tools/ui-contact-drag-test.sh`.

#### Return to the rest value on release

A motion whose limit has `return_on_release` ([Joint feature:
joint](#joint-feature-joint)) follows a drag within its limits, and when
the drag lets go (`drag_occurrence`) it goes back to its `rest` value
instead of keeping where the drag left it, like a spring-loaded slide.

```json
{"cmd": "add_joint", "kind": "slider", "a": {"occurrence": "Plunger:1", "geometry": {"point": [0, 0, 0]}},
 "b": {"geometry": {"point": [0, 0, 0]}},
 "limits": {"tz": {"min": 0, "max": "40 mm", "rest": 0, "return_on_release": true}}}
```

- `joint_drag` (the preview while the pointer moves): the motion follows
  the drag within its limits. The `joints` query's `limits` give
  `"return_on_release": true` for such a motion.
- `drag_occurrence` keeps no `position` for a motion that returns and the
  drag moved off its driven value (by more than 1e-6), and takes away a
  `position` the joint had for it (one left by an earlier drag or
  `drive_joint`), so the motion is at its `rest` value; a flexible
  occurrence's own position for it is taken away the same way. A motion
  the drag did not move keeps its position. The answer's `values` give
  the rest value for it.
- A drag that moved nothing but such motions leaves every occurrence's
  own placement as it was, and its answer's `placements` are empty; when
  no position had to be taken away it changes nothing and makes no undo
  step. A drag that also moved other joints keeps their values, their
  starts and the placements, and an occurrence a feature before the
  marker places may then stay where it was as well as go where the drag
  left it.
- `drive_joint` and Animate Joint treat such a motion as any other: a
  position given to it holds it there until a drag moves it.
- Without `return_on_release` a drag keeps where it leaves the motion.

Tests: `core/model-tests/joints/src/return_on_release_2812_tests.rs`;
through the Joint panel and drags in the view
`tools/ui-joint-return-on-release-test.sh` (the option set and cleared, a
release back at rest with one undo step and none when nothing changes, a
cancelled drag changing nothing).

### Animate Joint's frames

| Query | Fields | Result |
|---|---|---|
| `joint_poses` | `joint` (uid or name), `motion` (one of its free motions), `values` (numbers: mm for a slide, radians for a turn), `occurrence` (optional: a flexible occurrence the joint moves inside, its component's joint or one of a flexible occurrence nested in it; [Flexible subassemblies](#flexible-subassemblies)) | `frames`, one per value: `placements` (the occurrences placed elsewhere in the design than the document places them: `path` of uids from the root, `transform` 4 x 4 in the design, as a preview's `placements`), `values` (per joint uid of the joint's component, its motions' values; with `occurrence`, the occurrence's joints' values there); changes nothing |

```json
{"query": "joint_poses", "joint": "Joint1", "motion": "rz", "values": [0.1745, 0.3491, 0.5236]}
```

- Each frame is the joint solver's alone, as `joint_drag` solves a drag:
  the joints in effect at the marker in the joint's component, with
  `motion` driven to the value (held within its limits) and the motions
  that motion links couple to it following (their own positions let go,
  as `drive_joint` lets them go), solved from the frame before (the
  first from the placements at the marker). Nothing is recomputed: the
  shapes, and the joints of other components, stay as they are, so a
  frame costs a solve, not a recompute and new meshes. Animate Joint asks
  for all its frames at once and moves the bodies it shows.
- With `occurrence`, the joint moves inside that flexible occurrence, for
  it alone, as `drive_joint` with that occurrence drives it: solved in
  the occurrence's parent with the occurrence held. Refused for an
  occurrence that is not flexible (`Hinge:1 is not flexible: make it
  Flexible to animate Joint1 in it alone`) and a joint that does not move
  inside it (`Joint1 does not move inside Hinge:1`).
- Refused where only a recompute shows the motion, and the application
  then previews each frame (`drive_joint` with `from`, [Motion studies
  and contact sets](#motion-studies-and-contact-sets)): while a contact
  set applies (`contact sets apply: only a recompute checks where the
  bodies touch`), and when a joint of another component holds an
  occurrence inside one that moves (`joints of other components hold
  occurrences that move: only a recompute solves them`). Also refused: a
  joint that is not in effect at the marker (`the joint is not in effect
  at the marker`), a motion it does not have, values that are not finite,
  and values at which the joints do not hold (`the joints do not hold
  with rz at 95.000 deg`).

### Joints drawn in the view

A joint's or an as-built joint's row has an eye, and so has each
component's Joints folder: display state the design keeps, each change one
undo step that recomputes nothing (as the folders' eyes). The application
draws a drawn joint's frames at the marker.

| Command | Fields | Result |
|---|---|---|
| `set_joint_shown` | `joint` (the joint's or as-built joint's uid), `shown` (true or false) | `{}`; one undo step `Show Joint1` (`Hide Joint1`), none when it is so already |

```json
{"cmd": "set_joint_shown", "joint": "F7", "shown": true}
{"cmd": "set_folder_visible", "component": "C1", "folder": "joints", "visible": true}
```

- `set_joint_shown` turns a joint's own eye on or off. Any other feature
  is refused (`Sketch1 is not a joint whose frames can be shown`): a
  constraint set, a rigid group and a motion link have no frame of their
  own, and a joint origin has its light bulb (`set_feature_visible`). A
  uid that is not in the design: `F9 does not exist`.
- `set_folder_visible` takes `joints`: the component's Joints folder,
  `Show Joints`, `Hide Joints`. Unlike the other folders it is hidden
  until its eye shows it, so a design file without the folder's state
  draws no joint.
- A joint is drawn while its own eye is on or its component's Joints
  folder is shown (`Document::joint_drawn`). Its occurrences' visibility,
  Isolate and the rest decide in the view as for other items.
- The `document` query: `display.joints`, the uids of the joints whose own
  eyes are on (left out when none; a deleted joint's is dropped), and in
  `display.folders` a component's entry `"joints": true` while its Joints
  folder is shown (left out when hidden). Saved in the design file under
  `display.shown_joints` and `display.folders.<component>.joints_shown`.

Code: `core/model/src/document/display.rs` (`set_joint_shown`,
`joints_shown`, `joint_drawn`, `Folder::Joints`), `core/model-api/src/lib.rs`
(`SetJointShown`, the `document` query's `display`). Tests:
`core/model-tests/joints/src/joint_eye_4351_tests.rs`.

### Joints in library designs

A library design whose parts are components joined by joints (a box
whose lid turns on a revolute hinge with limits, a folding stand, a
clamp) keeps its components and joints when it is inserted, so that its
hinge opens and closes in the design with Drive Joint and Animate Joint
and its limits hold. It is the mechanism of [A design linked with its
components](linked-designs.md#a-design-linked-with-its-components),
for library parts:

- **Linked** (`insert_component` with `library`, the default): a library
  design that has components placed in its root and at least one joint
  or as-built joint that is not suppressed comes in as a linked file with
  components does: the linked component (named after the designation,
  with its `library` record) holds the root's own bodies (often none:
  `linked_tree`), each component of the design becomes a read-only
  component of its own placed as the design places it and grounded as
  there, and the design's joints, as-built joints, rigid groups and
  supported constraint sets and motion links are features of the
  components they belong to, on fixed frames, with their limits. The
  design is read at rest, in its row. Its mount frames work as for any
  library part. A design of one component in an empty root comes in as
  that component ([A design linked with its
  components](linked-designs.md#a-design-linked-with-its-components)).
- **Read only, flexible.** Nothing of it is edited here: `drive_joint` of
  its joints without `occurrence` is refused (`Hinge box is linked from
  boxes/hinge-box.mitcad; it changes only with that file`). Its
  occurrence made Flexible (`set_occurrence_flexible`) drives the joints
  for it alone: `drive_joint` with `occurrence`, drags, Animate Joint;
  a value past the joint's limits is refused (`the position of rz is
  outside its limits`).
- **Versions and rows.** `update_library_parts` (another version or row)
  and `update_links` (opening the design: the part read again at its
  recorded commit when that design differs from what was saved) update
  it in place, as Update Link updates a linked file: the joints keep
  their uids, a flexible occurrence keeps its own values within the new
  limits, new components and joints come in, and those gone go, with a
  line for each part kept for this design or own value dropped (in
  `update_library_parts`' lines, and the load warnings).
- **A copy** (`"link": false`) is the design with its history, its
  components and joints included: the joints are the copy's own (with
  the design's names, as a copy's features have) and are driven as an
  assembled component's are, within their limits.
- **Flat designs.** A library design without joints, also one with
  components, comes in flat (its bodies in one base feature). A part
  linked flat stays flat when a later version has joints; insert it again
  to take them.
- **Script-built designs.** A library's generator makes such a design
  with commands alone, in a script (`run_script`, `mitcad-cli run`):
  `create_component` for each part (with its `transform`), the part's
  features while it is active, `activate_component` of `C0`,
  `ground_occurrence`, and `add_joint` with its `kind`, origins on the
  parts (`{"occurrence": "Lid:1", "geometry": {"point": [0, 0, 0]}}`) and
  `limits`; an `expect` of the `joints` query checks that it holds.

Code: `core/model/src/document/library_parts.rs` (`insert_library`,
`Document::library_tree`, `update_library_parts`,
`library_link_updates`), `link_tree::library_keeps_components` in
`core/model/src/document/link_tree.rs`, the limits in
`Document::drive_flexible_joint` (`core/model/src/document/flexible.rs`).
Tests: `core/model-tests/links/src/library_joints_tests.rs` (a box with
a hinge limited to 0..90°, built by a script of commands, in a library in
memory: linked, its components and joint read only, driven in a
flexible occurrence within its limits and refused past them, saved and
opened, updated to a version with narrower limits, read again at its
commit; as a copy, driven and refused alike; a design with components
but no joint stays flat).

#### Joints of library designs with options

```json
{"cmd": "insert_component", "library": {"id": "test-hinges", "url": "https://example.org/hinges.git",
 "rev": "v1.0.0", "component": "hinge-box"}, "parameters": {"Open": "60 deg"}}
```

- **Inserted.** A linked `insert_component` with `library` and
  `parameters` of a design whose components are joined (components in
  its root and a joint or as-built joint that is not suppressed) comes in
  as a design file with components linked with options does ([A design
  linked with its components](linked-designs.md#a-design-linked-with-its-components)):
  the library's component is kept as a library source of the design,
  configured in the row (`library.config`) and the values, and read with
  its components, joints, as-built joints, rigid groups, constraint sets
  and motion links, read only, at rest. A limit given by a parameter
  (`"limits": {"rz": {"max": "Open"}}`) is the options' value. No derived
  part makes it: its base feature holds the root's own bodies (often
  none). Its component is named and recorded as a library part with
  options is (its designation and row in those options; the record's
  `rev` the version read). Each insert makes a component of its own.
- **Read only, flexible, within the limits.** Its joints are driven in
  its occurrence made Flexible (`drive_joint` with `occurrence`), and a
  value past the limits the options give is refused (`the position of rz
  is outside its limits`).
- **Its options change in place.** `set_component_parameters` (Edit
  Options..., undo `Change Options of Hinge box`), a change of this
  design's parameters its values are bound to, and `update_library_parts`
  with another version or row read it again in place, as Update Link
  reads a linked file: its joints keep their uids, a flexible occurrence
  keeps its own values within the new limits, parts and joints the design
  read again does not have go with a line. Another version becomes the source the
  design keeps, configured in the same values; a value its rules do not
  allow is refused for that part. `update_library_parts` takes such parts
  together with others. `component_options` and `configure`
  show its options as a linked file's.
- **Opening** does not read it from the library: its source is the one
  the design keeps, as for a part with options made by a derived part.

#### Joints between the parts of a library design

A library design with `parts` ([Library designs of several
parts](linked-designs.md#library-designs-of-several-parts))
inserted linked (with options or without) makes a component per part. A
joint of the design that holds, each of whose origins lies on the bodies
of one part (the visible bodies placed in the occurrence its origin is
on, or the root's body it is on) and the two on two different parts that
are both inserted, becomes a joint of the component they are inserted
into, between the two parts' occurrences, in the same undo step:

- It keeps the design's name (made unique), kind, offset, angle, flip,
  limits and position as numbers. Its origins are frames of the parts'
  derived parts at the joint's origins (`F7:mount(joint.F12.a)`: a part's
  derived part gives one for each origin of each joint of its design), so
  they follow the parts' options, rows and versions.
- It is a joint of this design: `drive_joint` drives it within its
  limits; with neither part grounded, the part of its origin `a` moves.
  A part inserted alone (`library.part`) is joined to nothing.
- **Limits.** The limits of a joint between parts are the numbers at the
  insert, so a later options change that changes a limit does not reach
  it; a joint whose frames a later version does not have fails with the
  frame's name.

Code: `Document::insert_library_tree_with_options`,
`Document::update_library_tree_options`, `TreeOrigin` and `tree_file` in
`core/model/src/document/link_tree_options.rs` (dispatched from
`insert_library_read`, `set_component_parameters` and
`update_library_parts`; `library_link_updates` leaves these parts to their
kept source); `part_joints` and `DocState::join_parts` in
`core/model/src/document/design_parts.rs` (called from
`insert_with_options` in `component_options.rs`); the frames in
`evaluate_source` and `joint_frame_name` in
`core/model/src/features/derived_part.rs`. Tests:
`core/model-tests/links/src/library_joint_options_tests.rs` (mock kernel,
a box whose hinge opens from 0 to its option Open, built by a script of
commands, in a library in memory: inserted with Open 60°, its components
and hinge kept, driven to 60° in a flexible occurrence and refused at
80°, Edit Options to 90° in place with the hinge's uid and own value
kept, another version, saved and opened without a read; bound to a
parameter of the design that widens; as a design of two parts, joined by
the hinge, driven to 90° and refused at 120°, undone in one step; with
options, the options' limit; a part alone without the hinge).

## Assembly constraints

Assembly constraints hold geometry of one occurrence against geometry of
another, each taking away only some motions, and are solved together with
the joints. A `constraint_set` feature holds rows, each one constraint;
one row is a constraint, several are solved together. Code:
`core/model/src/constraints.rs` (what each type holds, references,
`center_spec`, `bisector`, `parallel_directions`, `share_turns`,
`check_within`), `features/constraint_set.rs` (the definition), recompute
in `joints.rs` (`apply`, `solve_new`, `solve_in`, `solve_own_sides`,
`solve_cluster`), the `constraint_row` query in
`core/model-api/src/joints.rs`, the solver's partial equations
`core/solver/src/rigid.rs` ([README](../../../solver/README.md#assembly-constraints));
tests `core/model-tests/sketch-refs/src/constraint_tests.rs`,
`core/solver/tests/rigid/rigid_constraints.rs`,
`tools/cli/tests/constraints.json`, `tools/ui-constraint-test.sh`.

### The constraint_set feature: constraint_set

```json
{"type": "constraint_set", "rows": [
  {"type": "insert", "offset": -10,
   "a": {"occurrence": "O2", "geometry": {"body": "F4.b0", "edge": "E{F4:bottom|F4:side0}"}},
   "b": {"occurrence": "O1", "geometry": {"body": "F2.b0", "edge": "E{F2:end(r{…})|F3:side0}"}}},
  {"type": "align", "limits": {"min": 0, "max": "10 mm", "rest": 2},
   "a": {"occurrence": "O3", "geometry": {"body": "F6.b0", "face": "F6:start(r{…})"}},
   "b": {"occurrence": "O1", "geometry": {"body": "F2.b0", "face": "F2:end(r{…})"}}}]}
```

- `constraint_set` (named `Constraint<n>`): `rows`, one or more (`a
  constraint set has at least one row`). A row has `type` (`align`,
  `angle`, `center`, `tangent`, `insert`, `insert_axis`), `a` and `b`
  (references as [joint origins](#kinds-and-frames): an occurrence path
  from the feature's component and geometry of the component it ends in,
  a `frame_override` allowed), and per type:
  - `offset` (a length): align and insert rows;
  - `angle`: angle rows, and inserts (either) with `lock_rotation`;
  - `flip`: every type but `center` and `insert_axis`;
  - `limits` (`min`, `max`, `rest`): align and angle rows;
    `return_on_release` is a joint's and refused here;
  - `lock_rotation`: `insert` and `insert_axis` rows;
  - `a2` and `b2` (on a's and b's occurrence) and `parallel` (default
    false): center rows ([Center rows](#center-rows)).
- **Field checks.** Fields a type does not take are refused, the row
  named: `row 1 (align): lock_rotation is for insert rows`; likewise
  `offset is for align and insert rows`, `angle is for angle rows and
  inserts with lock_rotation`, `limits are for align and angle rows`,
  `return_on_release is for the limits of joints`, `a2 and b2 are for
  center rows`, `parallel is for center rows`, `a center row has no flip`
  (`an insert_axis row has no flip`). `a` and `b` must be on different
  occurrences (`a and b are on the same occurrence (…)`), at most one the
  component's own geometry (`a constraint relates occurrences: a and b
  are both the component's own geometry`); `a2` is on `a`'s occurrence
  and `b2` on `b`'s (`a2 is on another occurrence than a`). Values are
  checked as in **Values** below. Fields left at their defaults
  (`parallel` false, `flip` false, no `lock_rotation`) are not saved.

### Constraint references and types

- **References.** Each resolves to a frame as a joint origin does, and a
  kind: a point (a vertex, sketch or construction point, a sphere's
  centre for an align), a plane (a planar face, a plane; z its outward
  normal), an axis (a straight edge, an axis, a cone or torus), a circle
  (a circular edge, a sketch circle or arc; z the outward normal of a
  planar face the edge bounds, else the axis), a cylinder (its axis and
  radius) or a sphere (centre and radius).

| Type | References | Holds |
|---|---|---|
| `align` | plane (or circle) and plane | a's plane `offset` above b's along b's normal, normals facing; `flip`: the same way |
| `align` | two points | coincident; at a distance with an `offset` |
| `align` | two axes, cylinders or circles | concentric (axes along each other, either way); `offset` apart |
| `align` | a point and a plane, a point and an axis, an axis and a plane | the point on the plane or the axis (`offset` off it), the axis in the plane (`offset` above it) |
| `angle` | planes or axes | the angle between the normals or axes, 0 to 180°; 0 and 180° are parallel; `flip` measures from a's reversed normal |
| `center` | a (and a2); b, or b and b2 | a's point (the middle of a's and a2's) on the plane midway between b and b2 (two planar faces, parallel or across each other); with b alone on b's normal through its middle (a cylinder: on its axis); `parallel`: a also held parallel to b ([Center rows](#center-rows)) |
| `tangent` | planes, cylinders, spheres | touching from outside: a plane on a plane facing, a cylinder lying on a plane, cylinders side by side (axes the sum of the radii apart), spheres; `flip`: inside (the other side of the plane, the difference of the radii) |
| `insert` | circle, circle | the centres together, a's plane `offset` along b's normal, the planes facing (a pin's bottom rim into a hole's top rim); `flip`: the same way |
| `insert_axis` | circle, a cylinder (a hole) or circle | a's centre on b's axis, the axes along each other, the depth free |

- **Values.** An align's or insert's offset and an angle's angle are
  values (parameters and expressions; `rows.0.offset`, `rows.0.angle`).
  With `limits` (min or max given; an angle row's are angles,
  `rows.0.limits.min_angle`) the value is free between them, held at
  `rest` when given, instead of fixed (offset and angle are then refused:
  `with limits the value is free between them: give a rest value instead
  of an offset or angle`). Angles are between 0 and 180° (`the angle must
  be between 0 and 180 degrees`, `an angle's limits must be between 0 and
  180 degrees`); min ≤ rest ≤ max (`limits: the minimum is greater than
  the maximum`, `limits: the rest value is outside the limits`).
- **Lock rotation.** An insert (either) with `lock_rotation` also holds
  the turn about the axis: a's x axis at `angle` about b's z axis from
  b's x axis. The application records the turn where the picks are
  (the `constraint_row` query's `twist`); without `angle` it is 0.
- **References that do not fit the type** fail the row at recompute,
  named, saying what the type takes (`an angle row takes planes and
  axes`, `a tangent row takes planar, cylindrical and spherical faces`,
  `an insert's a must be a circle (a circular edge or a sketch circle)`);
  the `constraint_row` query with `type` gives the same `error`.
- **Not supported:** a tangent's contact passing to the second body's
  other faces ("all faces"), cones and tori in tangents, symmetry and
  motion constraints.

### Center rows

A `center` row is a width constraint without midplanes: `a` and `a2` on
the moving occurrence, `b` and `b2` on the other, and `parallel` (bool,
default false; a row of another type with it is refused: `parallel is for
center rows`).

```json
{"type": "center", "parallel": true,
 "a": {"occurrence": "O2", "geometry": {"body": "F3.b0", "face": "F3:side0"}},
 "a2": {"occurrence": "O2", "geometry": {"body": "F3.b0", "face": "F3:side2"}},
 "b": {"occurrence": "O1", "geometry": {"body": "F1.b0", "face": "F1:side0"}},
 "b2": {"occurrence": "O1", "geometry": {"body": "F1.b0", "face": "F1:side2"}}}
```

- **Position.** a's point (the middle of a's and a2's frame origins: two
  faces' middles, a round face's or circle's point on its axis) lies on
  the plane midway between b and b2 (two parallel planar faces), or with
  b alone on b's normal through its middle (on b's axis). One equation
  with b2 (the distance across the planes), two without. Without
  `parallel` a center holds its position only; its `a2` may be of any
  kind but a planar face across a planar `a`, and it is saved without
  the field.
- **Faces across each other.** `b` and `b2` may be two planar faces
  across each other (a wedge's or a V's two faces), not only two parallel
  ones: `a`'s point is then held on the plane that halves the angle
  between them, through the line the two planes meet in. Of the two
  planes that halve their angles, it is the one with the two faces'
  origins on its two sides (the plane along the difference of their
  normals where both or neither are): a wedge's faces at 30° to either
  side of a plane centre on that plane, a wall and a floor on the plane
  at 45° between them. With `parallel`, `a`'s direction is held along
  that plane's normal (a planar `a`) or across it (an axis), as it is
  along the normal of two parallel faces. One equation, as between
  parallel faces.
- **`parallel`.** Also holds a's direction along b's: a planar face's
  normal along the planes' normal (two equations), an axis (a cylindrical
  face, a circular edge or sketch circle, a straight edge, an axis datum)
  across the planes' normal, so the axis lies along the planes (one
  equation); with b alone b's plane does the same, and an axis of b takes
  the planes' place (an axis along it, a planar face's normal across it).
  Either way round: the faces may face or not. The motions the equations
  leave stay free: an insert between a slot's walls still slides down the
  slot and up and down and turns about the walls' normal (three degrees
  of freedom; a drag moves it there), a pin between two planes still
  moves along them and turns about its axis and the planes' normal
  (four).
- **Shared turns counted once.** A `center` row with `parallel` whose
  directions are both planar normals or both axes holds a's direction
  along b's: two turns, about the two directions across b's. Rows before
  it on the same two occurrences (earlier rows of its set and rows of
  earlier constraint sets in the component, the suppressed and rolled
  back left out) that hold a direction across this row's on both sides
  already hold the turn about their common direction. With one such row
  the center holds only the other turn (one equation: a's direction
  across the common direction, its position's equations unchanged in a
  frame turned about b's origin); with two in different directions every
  turn is held and the center holds its position only. So two width
  centers at right angles (a box centred in a box, in one set or in two
  constraints) leave one degree of freedom, the move along their common
  direction, and report nothing `redundant` or `conflicting`, and a third
  across both (the heights too) leaves none, again without redundancy. A
  row's `holds` checks its whole direction (a's along b's), so a row
  whose turn is left to an earlier one does not hold while that one does
  not. Without the earlier row (suppressed, deleted) the center holds
  both turns.
- **Refusals.** The row fails at recompute, named (`row 1 (center): …`);
  the `constraint_row` query with `type` `center` (and `parallel`) gives
  the same `error` and the `reference` it is about (`a`, `a2`, `b` or
  `b2`), which the panels show at that field:
  - with `parallel`, a point or a sphere as `a`, or as `b` without `b2`:
    `a point or a sphere has no direction to hold parallel: pick a planar
    or cylindrical face, a circular edge or an axis` (at `a` or `b`);
  - with `parallel`, `a2` not of `a`'s kind: `held parallel, the two
    moving faces of a center are both planar or both cylindrical` (at
    `a2`);
  - `a` and `a2` not parallel, with `parallel`, and without it for two
    planar moving faces: `the two moving faces of a center are not
    parallel` (at `a2`);
  - with or without `parallel`, `b` or `b2` not planar: `a center between
    two faces takes two planar faces` (at the one that is not);
  - with or without `parallel`, `b` and `b2` in one plane (the same face
    twice, or two faces in one plane facing either way): `the two faces
    of a center lie in one plane, so there is no width between them` (at
    `b2`).
  Other `a2` kinds without `parallel`, and centers without `a2`, load
  and solve.

Code: `center_spec`, `bisector`, `parallel_directions` and `share_turns`
in `core/model/src/constraints.rs`; the earlier rows' directions
(`ActiveJoint::parallel`, also checked by `holds`) in
`core/model/src/joints.rs`; the field in
`core/model/src/features/constraint_set.rs`; the query in
`core/model-api/src/joints.rs`. Tests:
`core/model-tests/sketch-refs/src/constraint_tests.rs` (an insert turned
two ways centred and held parallel in a slot, three degrees of freedom,
dragged down the slot; the same without `parallel`; a box in a box by two
rows; a pin between planes by its round face and by its rim; the
refusals at their references;
`two_width_centers_at_right_angles_are_not_redundant`: one set and two
constraints, one degree of freedom, then a third center for the heights,
none, nothing redundant, and the second holding both turns when the first
is suppressed;
`a_center_refuses_pairs_that_give_no_parallel_at_their_field`: the
coincident faces and the planar moving faces across each other at their
fields, with and without `parallel`;
`a_center_between_faces_across_each_other_is_on_the_plane_halving_their_angle`:
a point centred on a wedge ends on its middle plane, one equation; the
`constraint_row` query takes a wall and a floor, with `parallel` or not).

### How constraint sets recompute

- **Solved with the joints.** At its point of the timeline the rows are
  solved with the joints and constraints in effect before it in the same
  component that share moving units with them, exactly as a joint is
  ([What recompute does](#what-recompute-does)): constraints place their
  free side first by the smallest motion that makes each row hold, join
  nothing, and leave the rest to the iteration. A row whose sides cannot
  move only holds or fails (`row 1 (align): neither side can move (Pin:1
  is grounded, and Plate:1 is grounded) and the constraint does not
  hold`, with the occurrences' places). Contradictions name rows:
  `over-constrained: Joint1 and Constraint2 row 1 (align) cannot all
  hold`, a value at its rest `(at its offset)`.
- **Which side is placed first.** A constraint between two free sides
  does not always move `a`'s side. Where joints or constraints before it
  relate both sides, the side whose move takes fewer of them off (leaves
  them farther from holding than they are) moves; where both take as
  many off, the side related first stays. Where only one side is related
  before, the other moves; where neither is, `a`'s moves. So a part not
  yet placed moves onto a frame that earlier rows place, not the frame
  off them.
  - The iteration after placing moves what the placing moved first: in a
    solve where a constraint placed a side, the occurrences no placing
    moved cost a million times as much to move, so the rows the placing
    left off are taken up by the occurrences it moved, along what their
    constraints leave free. The others still move where the rows cannot
    hold otherwise. Drags and the degrees of freedom do not use this
    rule.
  - For example, a part held on a plane by an earlier constraint, made
    concentric with an end cap that two earlier constraints hold to a
    third part (none of them grounded), slides along its plane onto the
    end cap's axis, and the end cap and the third part stay; a face of
    the part then put on a plane of the end cap turns the part a quarter
    turn about that axis, the others staying. The `.f3d` import's
    relationships of such an assembly come in as the file has them: the
    part moves, the others stay.

  Code: `RigidSystem::place`, `taken_off` and `solve` in
  `core/solver/src/rigid.rs` ([README](../../../solver/README.md#assembly-constraints)).
  Tests: `a_new_constraint_moves_the_side_its_earlier_constraints_let_move`
  and `the_side_a_new_constraint_placed_moves_first_in_the_iteration` in
  `core/solver/tests/rigid/rigid_constraints.rs`; the import's
  `relationship_side_4245_tests` (`core.import`).
- **A new set moves only the parts on its own rows.** A joint or
  constraint set solve (`solve_in`) takes the new rows with the joints
  and rows in effect that share moving occurrences with them, leaving
  out rows a later Move moved off ([Constraint rows moved off
  later](#constraint-rows-moved-off-later)). For a constraint set
  (every new one a constraint row, no motion link among those taken)
  where every joint and row taken before the new ones holds where the
  occurrences are:
  - when the new rows hold there too, the set is satisfied and nothing
    is solved (a row holds within the check's tolerance, and so does its
    offset or angle against its target; a joint holds at its driven
    values and within its limits);
  - otherwise the new rows are first solved with only the units on their
    own sides free (`solve_own_sides`): the taken rows on those units
    come along, and the units on the rows' other sides are held where
    they are. That place is kept when the solve converges and every
    joint and row taken still holds there; else the whole cluster is
    solved (`solve_cluster`). This is the rule that a new joint moves
    only what it needs to hold ([What recompute does](#what-recompute-does)).
  New joints and motion links are solved with the whole cluster. Rows
  that hold only within the check's tolerance can disagree with each
  other by that much while the solver aims at a far finer tolerance, so
  solving a loop of them with nothing grounded could slide occurrences
  along a direction all the rows leave free; a set whose rows already
  hold moves nothing.
- **When a row holds.** A constraint row holds, also at the marker and
  for later solves, within 1e-6 of the size of the largest converged
  solve that placed it (where its rows were before that solve; the
  diagonal of the box of their frames), as well as within 1e-6 of its
  own frames' scale (`check_within`; `ActiveJoint::agreed`,
  `JointsState::solved_size`). The joint solver takes redundant rows that
  agree within 1e-6 of its size as holding ([Redundant rows that nearly
  agree](../../../solver/README.md)) and leaves them as far apart as they
  agree, so rows a solve leaves within its tolerance hold right after it
  and later solves do not take them as rows to bring back on. The
  `joints` query's `constraints` rows and their `holds` follow this
  check.
- **Degrees of freedom and drags.** Constraint rows count in the degrees
  of freedom, `redundant` and `conflicting` (by the set's uid; an align
  of faces with an axis insert repeats the axes' direction: redundant, it
  holds) and hold while dragging (`joint_drag`, `drag_occurrence`: a value
  between limits moves with the drag and goes back to its rest value at
  the next recompute). A drag after which a constraint set that held
  would fail, recomputed in timeline order, moves nothing
  ([Commands and queries](#joint-commands-and-queries)).
- **Like joints**, sets are never written to the result store, are
  deleted with an occurrence they name (`delete_occurrence`), follow
  copies of components and are saved as features.

Tests: `holding_set_not_solved_4315_tests.rs` in `core/model-tests/joints`
(nothing grounded; an arm moved off its row by a captured position, a
frame lifted 0.5 µm off its row by a Move, and a nut free inside a
flexible idler: a set putting the nut on the frame where it already lies
moves nothing; a set whose row does not hold moves the nut inside the
idler, and the frame and the base stay where they are),
`a_new_constraint_moves_the_part_not_the_frame_placed_before` in
`core/solver/tests/rigid/rigid_constraints.rs`, `constraints::agreed_tests`,
and the imported design's `cli.f3d_relationship_slides_inside_copy` (an
inserted frame made flexible for a relationship that slides a threaded
rod inside it brings the frame's own rows, which disagree by up to
2.5e-4 mm, into the solve; every row holds and the later relationships
place what they should).

### Constraint rows moved off later

A constraint set places the occurrences where it is in the timeline. A
feature after it that places them again, a `move_occurrence` or a
`capture_position` (with the occurrences rigid groups take along), is not
followed by it: the feature keeps its effect and nothing is moved back.
The recompute checks, after each such feature, the rows in effect that it
moves a side of (an occurrence on a row's path past the part its two
paths share, at any depth: a Move inside a sub-assembly moves the
occurrence there, for every placement of that sub-assembly). A row that
held where its set is and does not hold where the feature leaves the
occurrences is recorded with that feature, the first after which it did
not hold; a later feature after which it holds again takes the record
away. At the marker, each recorded row that does not hold:

- is marked in the `joints` query's `constraints`: its row's `holds` is
  false and `moved_off_by` is the feature's uid;
- warns on its set (the set's `status` is `warning`, its `level`
  `warning`, and the timeline and the Joints folder show it), one warning
  per row: `row 1 (align) no longer holds: Move2, later in the timeline,
  moves a component it constrains, and a constraint does not follow the
  moves after it`. The warning's places are the occurrences the feature
  moved (`{"kind": "occurrence", "path": "O1/O3"}`, through the set's
  component's first placement); its detail for agents names them
  (`Constraint1 row 1 (align) no longer holds: Move2, later in the
  timeline, moves Frame:1/Second:1`). A command that adds or edits the
  feature reports the new warning with its result, as any new warning.

- **What leaves the set healthy.** A move along a direction the row
  leaves free, a move of an occurrence both sides are in (the
  sub-assembly that holds both), a move that puts the side back, and a
  copy of an occurrence (`copy_occurrence`, which is not on the row).
  Undo, suppressing the feature, moving it before the set (the set then
  places the occurrences after it) and reopening the design follow, as
  each recompute checks again.
- **Left out of later solves.** A moved-off row is left out of every
  joint or constraint set solve after that feature in its component
  (`solve_in`, the rows of `JointsState::moved_off`): a new joint or set
  does not move the occurrences back onto it. The row stays marked
  (`moved_off_by`) and its set keeps its warning; a feature after which
  it holds again takes the mark away, and the row is then solved again.
- **Not checked here.** A drag (`drag_occurrence`) is not such a
  feature: it keeps the joints and constraint sets or is refused. Joints
  have their own warning for an occurrence a later Move or captured
  position places again (`… is placed again by a move later in the
  timeline …`, [What recompute does](#what-recompute-does)); rows
  brought into a flexible occurrence's solve are not checked here.
- **Linked occurrences** are checked the same way: a row of the host on
  a component inside a linked design reaches it through the linked
  occurrence that places it, so a Move of that occurrence marks the row,
  the linked occurrence the warning's place, while a Move of another
  placement of the same design does not; a Move of a linked part marks
  the rows on it; a linked design's own set has both sides in the moved
  occurrence and stays healthy.

Code: `core/model/src/recompute/moved_off.rs` (`check` after each
feature's placements in `Walk::apply`, `warn` after `joints::finish`),
`JointsState::moved_off` and `MovedOff` and `solve_in` in
`core/model/src/joints.rs`, `RowResult::moved_off_by` in
`core/model/src/constraints.rs`, the row's `moved_off_by` in
`constraint_json` (`core/model-api/src/joints.rs`). Tests in
`core/model-tests/joints`: `constraint_moved_off_3727_tests.rs` (two
profiles in a frame lined up by one set and 500 mm apart by another, a
Move of one by 145 mm in x and -200 mm in y after both marks both sets; a
Move along z, the free direction, leaves them healthy, along x only the
spacing; undo, redo, suppressing, moving it before the sets, reopening,
copies, a move of the frame and a row of the root through the frame, a
captured position), `constraint_moved_off_linked_3763_tests.rs`,
`moved_off_later_solve_4006_tests.rs` (a frame lifted off its plate by a
Move stays lifted when a later set puts a nut on it); and, on a reported
design in the private test files, `cli.constraint_moved_off_reported`
(`tools/cli/constraint-moved-off-reported-test.py`: as saved both sets
warn, marked with Move2, the moved tube the place; with Move2 suppressed
or along the free direction both are healthy; along x only the spacing is
marked).

### Constraint set commands and queries

| Command | Fields | Result |
|---|---|---|
| `add_constraint_set` | `rows` (as the definition's, [The constraint_set feature](#the-constraint_set-feature-constraint_set); occurrences also by names from the component, `Pin:1`), `name`, `component` (the active one when left out) | `uid`, `name`, `parameters`, `state`, `solved`; a new warning of the set (a row a later feature moves off) with the result |

| Query | Fields | Result |
|---|---|---|
| `constraint_row` | `a`, `b` (references {`occurrence`, `geometry`, `frame_override`}; `occurrence` a path from `component`, uids or names), `a2`, `b2`, `type` (optional), `parallel` (a center's, default false), `component` (the active one when left out) | `kinds` {`a`, `b`: `point`, `plane`, `axis`, `circle`, `cylinder`, `sphere`}, `types` (those the references fit, the likeliest first: two circles an insert, a circle and a cylinder an axis insert, a cylinder or sphere with a plane, or spheres, a tangent, else an align), `type` (the first), `measures` (in the component at the marker: `offset` a's origin above b's plane or circle, or two points' distance; `angle` between the z axes; `twist` a's x axis about b's z); with `type`: `fits` and `error`, and `reference` (`a`, `a2`, `b` or `b2`) when a center's error is about one reference |

- The application asks `constraint_row` before it adds a row: the types
  to offer, the measures to start from, and the error to show at a field.
- The `joints` query ([Commands and queries](#joint-commands-and-queries)) has
  `constraints`: every constraint set in timeline order: `uid`, `name`,
  `type`, `component`, `rows` (`row` from 1, `type`, `a` and `b`
  {`occurrence`, `path`} (and `a2`, `b2` when the row has them), `holds`
  at the marker, `value` of a row with limits, `moved_off_by`: the uid of
  the later feature that moved a row that held off it, [Constraint rows
  moved off later](#constraint-rows-moved-off-later)),
  `status`, `error`, `state` (`placed`, `satisfied`, or the status),
  `moved`, `solved` (every row holds).
- **Imported relationships.** The `.f3d` import brings the file's
  assembly relationships in as constraint sets (*Assembly relationships*
  in the [import
  notes](../../../import/docs/f3d-components.md#assembly-relationships)).
  A relationship that centres a profile on two slanted faces of a part
  (their normals 126° apart) comes in as a `center` row between faces
  across each other ([Center rows](#center-rows)): the file places the
  profile's middle plane on the plane that halves the part's faces,
  which the row holds.

## Rigid groups

A rigid group joins its members into one unit for the joints after it:
a **unit** is a top-level occurrence of the joint's component with those
its rigid groups join to it, and it moves as one rigid body; a unit with
a grounded member is fixed ([What recompute does](#what-recompute-does)).
The group records where its members are and holds them there wherever it
is in the timeline, also when joints before it place its members.
Members are occurrences placed in its component, parts of Flexible
placements in it, or both (a group across levels). Code:
`core/model/src/features/joint.rs` (`RigidGroupDef`: `occurrences`,
`relative`, `within`, `placed`, `own`, `levels`, `across_levels`,
`joined_in_component`, `of_members`), `core/model/src/joints.rs`
(`apply`, `hold_group`, `hold_group_flexed`, `hold_levels`,
`check_still`, `rigid_group_members`, `with_groups`, `carry_levels`,
`flex_unit`, `group_within`, `joined_in`), `core/model/src/document/joints.rs`
(`with_group_placements`), `core/model/src/document.rs`,
`document/insert.rs` and `document/feature_edits.rs` (where the record is
made), `core/model/src/document/components.rs` (`held_group_mates`,
`set_occurrence_transform`), `core/model/src/reorient.rs`,
`core/model/src/document/reparent.rs`, `build/follow.rs`,
`document/joint_holder_reach.rs`.

### The rigid_group feature: rigid_group

```json
{"type": "rigid_group", "occurrences": ["O2", "O3"]}
```

- `rigid_group` (named `RigidGroup<n>`): `occurrences`, two or more
  members, each an occurrence path from the feature's component
  (`OccurrencePath`). A member of one level is an occurrence placed in
  the component; it reads and saves as its uid (`"O3"`). Longer members
  reach the parts of Flexible placements, as a joint's sides do: `"O1/O4"`
  is Base:1 inside the Flexible placement Switch:1. Members may lie at
  different levels: occurrences placed in the component together with
  parts of Flexible placements in it (a bracket of the root with
  `Switch:1/Base:1`), or parts of two Flexible placements
  (`Switch:1/Base:1` with `Switch:2/Cap:1`) ([Rigid groups across
  levels](#rigid-groups-across-levels)).
- `relative`: rows of a rotation and a translation per member after the
  first, each in the first member's coordinates (rows as an occurrence's
  transform), recorded at the marker when the group is added or its
  members change; it holds the members there from the group's point on,
  also when the joints before it moved them apart ([How rigid groups
  hold](#how-rigid-groups-hold)). A group without it (designs saved
  without the record) joins its members as they are where it comes in the
  timeline.
- **Checks.** `a rigid group has at least two occurrences`; an empty
  member (`a rigid group's member is a component placed in it`); a member
  listed twice (`occurrence O3 is listed more than once`); `relative`
  with another count than one per member after the first (`the recorded
  placements do not match the occurrences: one for each occurrence after
  the first`) or a placement that is not finite or not a rotation and a
  translation (`the recorded placements must be rotations and
  translations`).
- From its point of the timeline the members move as one: the joints
  after it move them together, and a `move_occurrence` of one member
  moves the others by the same motion (`capture_position` sets each
  occurrence it lists). A group with a grounded member stays where it is:
  a move of another member fails (`Base:1 is grounded`).
- Like joint features, a group recomputes nothing of the bodies and is
  never written to the result store. It is saved as a feature.
- **Members by level** (`RigidGroupDef::levels`): the members by the
  chain of Flexible placements they lie in (all but the last of the path;
  empty for those placed in the component), in the order the members
  first name the chains; `across_levels` says there is more than one.
  `within` is the first member's chain (the chain of a group of one
  level). `placed` gives the members' last occurrences; `own` the
  occurrences of a group of the component's own occurrences (None when a
  member is longer); `joined_in_component` gives the
  members placed in the component when two or more are (they are one unit
  there, of a group across levels too): the code that joins or grounds a
  component's top-level occurrences (`held_group_mates`, the Flexible
  default's `moves_inside`, the linked tree's mechanism joints, the
  carriages that follow, the solver bodies of an extrusion's joint
  motion) takes those; Move to Component's rigid group offer takes each
  member by the first of its path ([Rigid groups across
  levels](#rigid-groups-across-levels)).

### Rigid group command

| Command | Fields | Result |
|---|---|---|
| `add_rigid_group` | `occurrences` (two or more, by uids, names or paths from the component: each pick goes down through the Flexible placements it lies in and keeps its own path; members at different levels make a group across levels), `name`, `component` (the active one when left out) | `uid`, `name`; the members' placements at the marker are recorded as `relative` |

```json
{"cmd": "add_rigid_group", "occurrences": ["O1/O3", "O1/O4/O6"], "component": "C0"}
{"cmd": "add_rigid_group", "occurrences": ["O1/O3", "O7"], "component": "C0"}
```

The first gives the group of `O1/O3` and `O1/O4` (O1 Flexible, O4 rigid
in O1's component); the second holds Base:1 inside the Flexible Switch:1
(O1) to Bracket:1 (O7) of the root.

- **Members from picks** (`joints::rigid_group_members`, used by
  `add_rigid_group`; the application's Rigid Group command does the same
  with the `components` query's `flexible`): each pick goes down through
  the Flexible placements it lies in, and its member is the occurrence it
  reaches in the component the last of them places. Picks on Base and on
  Top inside Cap, both in the Flexible Switch:1, give `Switch:1/Base:1`
  and `Switch:1/Cap:1` (Cap is rigid in Switch: Top moves with it). Picks
  that lie apart each keep their own path: picks on Base inside the
  Flexible Switch:1 and on a bracket of the root give `Switch:1/Base:1`
  and the bracket, not Switch:1 whole.
- **Recorded.** `add_rigid_group`, `add_feature`, `add_feature_at`,
  `edit_feature`, `edit_features` and their previews give a
  `rigid_group` without `relative` its members' placements at the marker.
  An edit that keeps the same members in the same order keeps the record
  the group has; a definition that gives `relative` keeps it (one per
  member after the first, rigid, or the feature fails). Imported groups
  are added the same way.
- **Independent of the parent's size.** Rigid Group creation, the
  component it goes into and the top-level occurrences its picks resolve
  to do not depend on the number of linked subassemblies in the parent.
- **The holder question** treats Rigid Group as Joint ([The component
  that holds the picks](#the-component-that-holds-the-picks);
  app/COMMANDS-2.md, "The component that holds the picks"): with the
  picks inside a rigid placement of a linked design it offers Flexible,
  and with the placement Flexible already nothing is asked. The rigid
  groups and rigid joints of the holder are counted by each side's whole
  path down through the Flexible placements it lies in, not by its first
  occurrence (`joint_holder` query's `flexible.held`,
  [The holder of a joint's picks in a linked
  design](#the-holder-in-a-linked-design)):
  a group across levels of a linked design that holds a part of the
  design's Flexible Cap:1 to its Base holds that part, not Cap:1 whole;
  picks on another part of Cap:1 and on Base are not held together
  (Flexible on the design's placement frees them), and picks on the held
  part and on Base are, named by the parts (`a rigid group or a rigid
  joint of Holder holds Top:1 and Base:1 together`).
- The `joints` query ([Commands and queries](#joint-commands-and-queries)) has
  `rigid_groups`: `uid`, `name`, `component`, `occurrences` (each
  member's occurrence, the last of its path), `paths` (the members'
  paths from the component), `names`, `active` (true while the group is
  in effect, `Document::rigid_group_in_effect`), `status`, `error`.

### How rigid groups hold

- **Held.** At its point of the timeline a group with the record checks
  its members: when each is where the record puts it, nothing moves.
  Otherwise each member after the first is held to the first as a rigid
  as-built joint would hold it, solved with the joints in effect before
  the group as a new joint is: what is free moves onto what is held (a
  free member onto the one a driven joint placed; the first member onto
  another when that one is held), and the joints before it with free
  motions move as little as possible. The occurrences it moves are set as
  a joint's are. Then it joins them. A carriage it makes follow another
  (*BUILD: carriages that move together*) is released first, so the
  follower slides to the leader. So a group made after the joints that
  place its members, as a group made in a grown assembly usually is,
  holds them: a drive, a drag or an animation of such a joint moves all
  its members.
- **Cannot hold.** When the members cannot be put back (a grounded
  member and another that a driven joint holds elsewhere), the group
  fails, joins nothing, and says why in words, as a joint does: `neither
  side can move (Tool:1 is grounded, and Arm:1 is held at its driven
  position by Joint1 on Base:1, which cannot move) and the rigid group
  cannot hold them where it was made`; joints that work against it are
  named with it (`Joint1 and RigidGroup1 work against each other …`).
- **In joints' messages.** A joint whose side is in a rigid group with a
  grounded member cannot move that side (`Plate:1 is in a rigid group
  with Base:1, which is grounded`), and a joint between two members of
  one group holds or fails (`both sides move as one (a rigid group joins
  Pin:1 and Pin:2) and the joint does not hold`); the error's places are
  the occurrences that hold them. A carriage BUILD placed that a Rigid
  Group (or a Rigid joint) joins to another carriage is not held so: it
  follows the other (*BUILD: carriages that move together*).
- **Moved together.** `set_occurrence_transform` of a member moves the
  other members of the groups before the marker that hold it (and of the
  groups that share members with those) by the same motion; a grounded
  one refuses the move (`Arm:1 is in a rigid group with Base:1, which is
  grounded`). Patterned members stay where their pattern puts them.
- **Drags.** A drag after which a rigid group that held would fail,
  recomputed in timeline order, moves nothing ([Commands and
  queries](#joint-commands-and-queries)).
- **Kept.** Reorient Design turns the record with the design (as an
  as-built joint's), a linked design's groups keep theirs, and Move to
  Component keeps it for the members that stay together (a group split
  between two parents, or held to the old parent's occurrence, joins its
  members as they are; [Moving an occurrence to another
  parent](#moving-an-occurrence-to-another-parent)).
- **Deleted.** `delete_occurrence` deletes the rigid groups that name an
  occurrence that is gone, with what depends on them; they are in its
  `deleted`.

Tests: `core/model-tests/joints/src/rigid_group_2946_tests.rs` (a group
made after the joint that places one member: a drive moves both, as a
group made before the joint does; the record kept on an edit and written
to the file; a grounded member fails in words; a member's own placement
moves the other; a group without the record joins its members as they
are) and `core/model-tests/links/src/rigid_group_links_2946_tests.rs` (a
parent with one and with seven linked subassemblies, each with its own
joint: a new group made last holds its members for an earlier joint, and
a group made before the joints keeps working). The same parent with seven
linked subassemblies and a group made last is kept as a design too: the
scripts `tools/cli/tests/github929_slide.json` (the linked design) and
`github929_rigid_group.json` (the parent, saved at rest) make it with the
real kernel (ctests `cli.github929_slide` and
`cli.github929_rigid_group`). The
copy kept with the reported designs (`github-929/` under
`MITCAD_MITCAD_REPORTED`) is made by them.

### Rigid groups inside flexible placements

- **A group of the component held in its Flexible occurrences.** A
  Flexible occurrence of a group's component ([Flexible
  subassemblies](#flexible-subassemblies)) moves the component's joints
  for itself alone (its own values of them, `drive_joint` with
  `occurrence`). At the group's point of the timeline, in each Flexible
  occurrence of its component (and on through the Flexible occurrences
  nested above it) where its members are not where the record puts them,
  each member after the first is held to the first as in the component's
  own solve, solved in the occurrence's parent with the joints brought in
  for that occurrence and the occurrence held where it is: what is free
  moves onto what the occurrence's own values hold (a member no joint of
  the component places follows the one a driven joint moved). Only that
  occurrence's parts move; the component's design and its other
  occurrences stay as they are. Where the members are together, nothing
  moves. From the group on, the members move as one there, as in the
  component. When the members cannot be put back in an occurrence, the
  group warns, naming the occurrence, as a joint does: `In Hinge:1, which
  is flexible, this does not hold: …` (`hold_group_flexed`).
- **A group of the parent on the parts of a Flexible placement.** A
  group whose members lie in a Flexible chain goes into
  `JointsState::flex_groups` (`FlexGroup`: the feature, its component,
  the chain and the members) instead of `groups` (`joints::apply`).
  Members through the same chain (`RigidGroupDef::within`, every level
  but the last) are joined for that chain: wherever a solve sees the
  chain's parts (`flex_unit`, through `group_within`: the inner
  component's own groups and the groups whose chain is the end of the
  solve's chain), the members are one unit under the chain, for that
  chain alone: a joint of the root on one of them moves the others with
  it, a drag takes them along, and the degrees of freedom list them as
  one unit (`under` the chain). Other placements of the same design are
  not joined; the linked design and its file do not change. A part that
  a group of the root joins to one the inner design's joints move moves
  with that one (`joined_in`). The recorded placements (`relative`) are
  taken by the members' paths, the parts where the chain has them
  (`Document::path_transform`), and held as for a group of top-level
  occurrences.
- **A rigid placement in the chain.** With a placement of the chain
  rigid (Flexible taken off after the group was made), the group joins
  nothing and warns: `Switch:1 is not Flexible, so its parts move only
  with it as a whole: select Flexible on its row for the group to join
  them`.
- **Paths follow the design** as joints' do: Make Unique of a placement
  the chain goes through (`follow_copy`), remapped occurrences, linked
  trees; Move to Component carries the group with the placement its
  members go through.

Tests: `core/model-tests/joints/src/rigid_group_flexible_3272_tests.rs`
(a Hinge whose Arm turns on a pin, its free Tool grouped with the Arm
after the pin's joint, placed twice with one occurrence Flexible: the
joint driven for that occurrence alone turns its Arm and brings its Tool
along, the other occurrence and the Hinge's own placements stay, reopened
the same, the drive taken away puts both back);
`rigid_group_flexible_parts_4009_tests.rs` (`mitcad-model-tests-joints`:
a group of the root on Base and Cap of a Flexible linked placement holds
them together while a rigid joint of the root moves Base, Cap's
components with it, and a second Flexible placement of the design and the
linked file stay; the degrees of freedom list one unit and a drag of Cap
takes Base along; the members from picks, files of one-level groups read
and saved by uid; picks in two places keep their own paths; Flexible
taken off warns). App: `joint_holder_rigid_group_4009.cpp` (app.unit),
the UI test `ui-joint-holder-linked`
(`tools/ui-joint-holder-linked-test.sh`: Rigid Group asks, and takes
Make Switch:1 Flexible).

### Rigid groups across levels

A group across levels has members placed in its component together with
parts of Flexible placements in it, or parts of two placements.

- **Recompute** (`joints::apply`, `hold_levels`). Each level joins its
  members as one unit (those placed in the component in
  `JointsState::groups`, the parts of each Flexible placement in
  `flex_groups` under its chain). The first member of each later level is
  then held to the group's first member where the group recorded it
  (`relative`; without it, where it is at the group's point of the
  timeline): a rigid relation without motions, kept in
  `JointsState::active` under the group's uid as a rigid joint's. So the
  solver joins the levels' units: a joint of the root that moves the
  bracket moves Base inside Switch:1 with it, for that placement alone,
  and one that moves Base moves the bracket; the degrees of freedom list
  the group on both units (`joints`); a drag of either takes the other
  along; the `joints` query's `rigid_groups` give the members' `paths`
  and `active`. The relations are brought into the solves of the parents
  of the component's own Flexible placements as a joint is
  (`flex_into_parents`). Members the features before the group moved
  apart go back where it recorded them first (`hold_group`), as for any
  group. A level whose chain has a rigid placement makes the group join
  nothing, with the warning above. A drag keeps nothing for these
  relations (they have no motions and are no joint feature). Other
  placements of the linked design and its file do not change.
- **Move to Component's rigid group offer** (`Document::rigid_group_of`)
  takes each member by the first of its path, as a carried group does:
  moving the bracket offers Switch:1, which its part goes with.
- **Move features** (`move_occurrence`; `joints::with_groups`,
  `joints::carry_levels`, `JointsState::level_groups`): a Move that moves
  some members of such a group and leaves others moves those others by
  the same motion in the group's component, so that the group keeps them
  where it recorded them.
  - A Move of the group's component on a member placed there (the
    bracket of the root) moves the parts of Flexible placements in the
    group with it, for that placement alone (their placements in that
    placement, as a joint of the parent places a free part): Switch:1's
    Base follows the bracket; the linked design's own placements, its
    file and its other placements do not change.
  - A Move of the group's component on the first occurrence of a
    member's path (Switch:1 whole) moves the members placed in the
    component with it (the bracket), as a rigid group of the component's
    own does.
  - A Move of the component a Flexible placement places (a Move in the
    Switch's own timeline on Base, a design of this file) moves the
    members of the other levels by the motion the moved part makes in
    that placement: with Switch:1 turned a quarter about z, 30 along the
    Switch's x moves the bracket 30 along the root's y. The Switch's
    other placements show the Move on their Base; the group takes nothing
    else along.
  - A member carried that way carries the members of the other groups
    across levels it is in. A grounded member to be carried makes the
    Move fail (`Bracket:1 is grounded`), as a rigid group's member does.
    A part carried inside a Flexible placement is moved from where it is,
    its motion kept with the Move's motions of it (`free_moves`): a drag
    keeps it where it is before the Move, and the part goes back when the
    Move is suppressed or deleted. Where an occurrence stays when the
    joints that place it go (`Document::held_placements`) takes the Moves
    of the group's component that carry it as a member placed there the
    same way.
- **Carriages that follow** (`build/follow.rs`): of a group across
  levels, the carriages BUILD placed among its members placed in its
  component follow the first of them, as in a group of the component's
  own occurrences (`RigidGroupDef::joined_in_component`); its parts of
  Flexible placements are not carriages of the component and follow
  nothing.

Model tests (`mitcad-model-tests-joints`):
`rigid_group_across_levels_4012_tests.rs` (a group of the root between
Base, a free part of a Flexible linked placement, and a bracket of the
root holds them together while a rigid joint of the root moves the
bracket onto a grounded post, and while one moves Base there instead; the
placement's other parts, a second Flexible placement of the design, the
design's own placements and the linked file do not change; the degrees of
freedom list the group on both units, a drag of the bracket takes Base
along, Move to Component offers the placement; picks in two Flexible
placements give a member in each, and that group holds them together;
with the placement rigid the group joins nothing and says why),
`rigid_group_across_levels_4036_tests.rs` (a Move of the root on the
bracket carries Base for Switch:1 alone, and back when suppressed; a Move
of the root on Switch:1 carries the bracket; a Move of the Switch's own on
Base (a design of this file, Switch:1 turned) moves the bracket by Base's
motion in Switch:1, the other parts of both placements staying; the
holder question by whole paths); `carriages_across_levels_4036_tests.rs`
(`mitcad-model-tests-build-frames`: two carriages and a free part of a
Flexible placement in one group: a drag of either carriage moves both,
their offsets rewritten, and the part comes along).

## Flexible subassemblies

An occurrence of a component with components in it or joints of its own
(joints, as-built joints, constraint sets) can be made **flexible**: its
component's joints then move in its parent too, for this occurrence
alone, and the parts those joints do not place are free in the parent
([Free parts of a flexible occurrence](#free-parts-of-a-flexible-occurrence)).
Other occurrences of the component stay rigid unless they are flexible as
well, and the component's design does not change. A linked design kept
with its components can be flexible too ([A design linked with its
components](linked-designs.md#a-design-linked-with-its-components));
an occurrence inside a linked design is flexible only as that design has
it. A path through a flexible occurrence to an occurrence its component's
joints move, or to a free part of it, moves that occurrence, for the
flexible occurrence alone; through a rigid occurrence a joint's path only
locates geometry ([What recompute does](#what-recompute-does)). Code:
`joints.rs` (`flex_into_parents`, `flex_unit`, `kept_flexed`, `Flexed`,
`Unit`), `document/flexible.rs`; tests
`core/model-tests/joints/src/flexible_tests.rs`,
`flexible_nested_tests.rs` and `flexible_free_parts_tests.rs`, the UI
tests `tools/ui-flexible-subassembly-test.sh`.

### Making an occurrence flexible

| Command | Fields | Result |
|---|---|---|
| `set_occurrence_flexible` | `occurrence` (uid, name or path), `flexible` (default true; false makes it rigid) | `flexible`; its component's joints move in its parent for it alone, and its free parts are placed there by the parent's joints alone; one undo step `Make Hinge:1 Flexible` (`Make Hinge:1 Rigid`), none when nothing changes |

```json
{"cmd": "set_occurrence_flexible", "occurrence": "Hinge:1"}
```

Driving and dragging inside it: `drive_joint` and `drag_occurrence` with
`occurrence` ([Joint commands and queries](#joint-commands-and-queries),
[Joint drags](#drags-start-where-the-components-are-shown)).

- **Refused** for an occurrence whose component has neither components
  in it nor joints of its own (`Plain:1 cannot be flexible: Plain has no
  components in it to move`), and for an occurrence inside a linked
  design (it is flexible as the design has it).
- **Its own values.** A flexible occurrence keeps its own values of its
  component's joints (the design file's occurrence `flexible`:
  `position` and `start`, per joint uid and motion, mm and radians): a
  motion driven for it (`drive_joint` with `occurrence`; a value past the
  motion's limits is refused) and where its free motions start (kept by a drag).
  Without them a joint's motion is as the component has it (its
  position, rest value or start). Made rigid again, the occurrence drops
  them and the placements it keeps for its free parts.
- **Copies keep them.** A copy and paste of a flexible occurrence
  (`copy_occurrence`) is flexible with the same values. A copy of its
  component with new feature uids (Paste New, an unlinked insert, Save
  Component as Design) keeps the flexible occurrences placed in it and
  the one pasted flexible, their values renamed to the copied joints; the
  values of joints the copy leaves out (after the timeline marker) are
  left out.
- **Design file.** The occurrence's `flexible` holds `position`, `start`,
  `free_parts` (true) and `placements` (below). A flexible occurrence
  without `free_parts` (written by 0.63.0 and earlier) has none: a joint
  of the parent on a part its component's joints do not place moves the
  whole occurrence there, so such designs open with the same positions;
  made rigid and flexible again it has free parts.

### A flexible occurrence's joints in the solve

- **In the parent's solve.** When a joint, as-built joint or constraint
  set of the component recomputes, it is also brought into the solve of
  each flexible occurrence's parent: its paths from the parent through
  the occurrence, the occurrence's own values in place of the
  component's, solved with the flexible occurrence held where it is, so
  that what is inside it moves. One that does not hold there warns on
  the joint feature (`In Hinge:1, which is flexible, this does not hold:
  …`, the occurrence its place) and stays out of that solve. The
  component's motion links and rigid groups come along the same way
  ([Rigid groups inside flexible
  placements](#rigid-groups-inside-flexible-placements)).
- **Nested flexible occurrences.** The joints, constraint sets and
  motion links a flexible occurrence brings into its parent's solve are
  brought on in the same way into the parent of each flexible occurrence
  of that parent, through the chain of flexible occurrences
  (`Frame:1/Hinge:1/Arm:1` moves the Arm inside Hinge:1 inside Frame:1 for
  Frame:1 alone, when both are flexible), held where they are. A flexible
  occurrence keeps its own values of these nested joints as of its
  component's, by joint uid (`drive_joint` with it, a drag), so two
  flexible placements of one component inside it share them. A rigid
  occurrence on the way ends the chain: what is inside it is where its
  component places it.
- **Units inside it.** In the parent's solve, an occurrence placed in a
  flexible occurrence's component (with those the component's rigid
  groups join to it) is a unit of its own when a joint of the component
  in effect has a side on it, and it is not grounded there; the rest
  stays with the flexible occurrence. So a joint of the parent whose path
  goes through the flexible occurrence to such an occurrence
  (`Hinge:1/Arm:1`) moves that occurrence inside it, not the whole
  subassembly, while the component's joints hold; parent joints,
  constraint sets and motion links reach into it alike. The parent's
  degrees of freedom (`joints` query, `dof`) list these units with
  `under`, the flexible occurrence (nested, also `within`: the chain of
  uids, outermost first); the flexible occurrence's own unit does not
  count its component's joints as its own. Only top-level units that are
  not flexible occurrences are left out of a solve as hanging on the rest
  ([What recompute does](#what-recompute-does)).
- **Motion links reach into it.** A link side's `occurrence`
  (`{"joint": "Joint1", "motion": "rz", "occurrence": "Hinge:1"}`; the
  definition stores the uid) names a flexible occurrence placed in the
  link's component and a joint of that occurrence's component: the link
  couples that joint as the occurrence moves it (its values for that
  occurrence), so a crank of the parent can turn an arm inside one Hinge
  alone. The occurrence must be flexible (`Joint1 moves in Hinge:1 only
  when Hinge:1 is flexible` fails the link otherwise). Driving the other
  side lets go of the occurrence's own position of the linked motion. A
  link of the component itself comes into each flexible occurrence's
  parent with its joints; one whose side names a flexible occurrence of
  the component comes along too, that side's joint through both
  (`Frame:1` then `Hinge:1`), so a crank of the Frame turns the arm in
  Frame:1's Hinge for Frame:1 alone ([Motion links](#motion-links)).
- **Contact sets** reach into it as their occurrence paths do: a body
  inside a flexible occurrence is checked where it is for that
  occurrence ([Motion studies and contact
  sets](#motion-studies-and-contact-sets)).
- **Linked geometry sees it.** Features that read geometry of other
  components through a path (a sketch's plane and projections, a
  construction plane, axis or point on a face, the bodies a combine,
  extrusion or split reads) see an occurrence inside flexible ones where
  they have it at the feature's point of the timeline, as the design
  shows it, like any placement there; the evaluation records those
  placements as read (`Read::Flexed`), so a change of them recomputes the
  feature. Only the part of the link's paths after the part both share
  counts: a feature of a component inside a flexible occurrence sees that
  component's own placements, as its result is the component's
  design, which the component's other occurrences share. The geometry an
  open sketch offers to pick and project, and Save Component as Design's
  frozen references, agree.

### Free parts of a flexible occurrence

- **Free in the parent.** In a flexible occurrence, an occurrence placed
  in its component that the component's joints, rigid groups and
  grounding do not place is free in the parent: a unit of its own there
  too (with what a rigid group of the component ties to it), which the
  parent's joints place alone. So a Gantry with a Carriage and two
  joiners and no joints of its own, made flexible, takes one rigid joint
  of the parent from each joiner to a rail carriage: each joiner moves
  onto its rail carriage, the Carriage stays where the Gantry places it,
  and a rigid group of the Carriage and a joiner moves the two together.
  With no joint of the parent on it, a free part stays where the
  component places it (or where a drag left it).
- **Drags.** Through the model API (`drag_occurrence`, `joint_drag`) such
  a part drags freely, for the flexible occurrence alone, as an
  occurrence with no joints in its parent component does; the
  application refuses both drags with a status message, as components
  move only through joints there.
- **Degrees of freedom.** The parent's `dof` lists the free parts
  (`names`, `under`, six motions each while nothing holds them), so loose
  parts show and can be tied by a rigid group or joints.
- **Contradictions.** A joint of the parent that works against an inner
  rigid group fails naming the group among the joints (`… and
  RigidGroup1 work against each other and cannot all hold`), the group's
  parts its places; one against an inner joint names both joints.
- **Kept placements.** A drag (`drag_occurrence`) keeps where it leaves a
  free part as the flexible occurrence's own `placements` (`path` of uids
  from it through nested flexible occurrences to the part, and its
  `transform` in the component it is placed in, `linear` rows and
  `translation`), from which the joints solve as from an occurrence's own
  placement; the component's design and its other occurrences do not
  change. They follow the parts by uid (a part added, a component
  renamed, a linked design read again); one whose part is gone is left
  out without an error and is not written to the design file.
- **Moves of the component.** A `move_occurrence` of the component that
  moves a free part moves it from there too, for the flexible occurrence
  as for the component's own placement of it: a kept placement is where
  the part is before those Moves, so the part follows a Move as it is
  edited and goes back to its kept placement when the Move is suppressed
  or deleted.
- **When the parent's joints go.** When the joints of the parent that
  place a free part go with what they are joined to (`delete_occurrence`,
  `delete_feature` with `dependents`, `build_remove`), the part stays
  where they left it, kept the same way (`Document::held_free_parts`), as
  an occurrence of the parent keeps its pose then; undo brings the joints
  back and drops it. A joint deleted by itself lets the part go back, as
  it does for an occurrence of the parent: where a drag left it, else
  where its component places it.

### Places inside a flexible occurrence

- Each placement inside a flexible occurrence is kept for that
  occurrence alone, in its component's coordinates; the occurrence's own
  placement (what the other occurrences show) stays. The instances
  (`instances` query, display, exports), path placements (`joint_frame`,
  joint origins, contact sets' bodies) and the `components` query's
  `transform` and `world` use them; the `components` query's tree entry
  of a flexible occurrence has `flexible` and `joint_values` (per joint
  uid, the motions' values for it).
- The `joints` query ([Commands and queries](#joint-commands-and-queries)) has
  `flexible`: per flexible occurrence its `occurrence`, `name`,
  `component`, `parent` and `values` (per joint uid of its component, at
  the marker), and `dof` lists the parents of flexible occurrences.

### Motion inside a flexible occurrence

The rows of `drive_joint`, `drag_occurrence`, `joint_drag` and
`joint_poses` are under [Commands and queries](#joint-commands-and-queries)
and [Animate Joint's frames](#animate-joints-frames); inside a
flexible occurrence they work as follows.

- **Driving.** `drive_joint` with `occurrence` (a flexible occurrence of
  the joint's component, or one the joint moves inside through flexible
  occurrences nested in it) drives the joint for that occurrence alone:
  the answer has `uid`, `occurrence` and `values` (its values there); one
  undo step `Drive Joint1 in Hinge:1`. Refused with an occurrence that is
  not flexible (`Hinge:1 is not flexible: make it Flexible to drive
  Joint1 in it alone`) or a joint of another component (one that does not
  move inside it).
- **Contact sets stop it.** With contact sets, `drive_joint` with
  `occurrence` moves the joint from where it is for the occurrence toward
  the values and stops where bodies of a set touch, as the joint's own
  drive and a drag do: the occurrence's own positions are then where it
  stopped, and the answer has `contact` and `warnings`.
- **Dragging inside it.** `joint_drag` and `drag_occurrence` with a path
  from the root whose last occurrence is inside a flexible occurrence and
  moved by its component's joints (`Hinge:1/Arm:1`) drag in the flexible
  occurrence's parent, the points still in the dragged occurrence's
  parent's coordinates; inside nested ones, in the outermost one's
  parent. The answer has besides `placements` `flexed` (`flexible`,
  `occurrence`, `name`, `transform` rows in the flexible occurrence's
  component; nested, also `within`, the chain of flexible occurrences,
  outermost first) and `flexible_values` (per flexible occurrence, per
  joint uid, the values). Every drag answers `design` too: the
  occurrences the drag shows elsewhere, each `path` of uids from the root
  with its `transform` (4 x 4 in the design), as a preview's
  `placements`. `drag_occurrence` keeps a flexible occurrence's moved
  values as its own: a driven motion's as its position, a free one's as
  where it starts.
- **Animate Joint inside it.** `joint_poses` with `occurrence` animates a
  joint of the occurrence's component (or one moving inside it through
  nested flexible occurrences) as the occurrence moves it: the joint
  solver's frames in the occurrence's parent, the occurrence held, its own
  values the start; each frame's `values` are the occurrence's joints'.
  Refused for an occurrence that is not flexible (`Frame:2 is not
  flexible: make it Flexible to animate Joint1 in it alone`) and a joint
  that does not move inside it, and like the joint's own frames while
  contact sets apply.

### The drag release check in flexible ones

The release check of `drag_occurrence` ([Drags start where the
components are shown](#drags-start-where-the-components-are-shown))
covers the occurrences inside flexible occurrences that the drag moved:
after the recompute in timeline order, each must be where the preview
showed it for its chain of flexible occurrences (0.01 mm, 1e-5 in its
rotation's entries), as each moved top-level occurrence must, else
`drag_occurrence` is refused atomically (no undo step, every placement,
joint value and flexible occurrence's own values unchanged).

- An occurrence inside a flexible occurrence that only constraint rows
  hold, for example, has no joint value that keeps where the drag leaves
  it: the recompute puts it back where it is placed, and its release is
  refused with `Puck:1 was not moved: recomputed in timeline order, the
  joints would not keep Holder:1/Puck:1 where the drag leaves it` (the
  moved occurrence named by its path). One that the flexible occurrence's
  own joint values (or the place it keeps for a free part) put where the
  drag left it is kept, in one undo step.
- The refusal names the joints and constraint rows on the moved
  occurrences that, with the frames the recompute resolved, would not
  hold where the drag leaves them (then those that do not hold in the
  recompute). So a joint whose frame the recompute takes from where
  another occurrence is in the recompute, which a drag cannot know (an
  as-built joint whose origin is a point of an occurrence it does not
  join), is named:
  `Arm:1 was not moved: recomputed in timeline order, AsBuiltJoint1 would
  not hold, and Arm:1 would not stay where the drag leaves it`.

Code: `core/model/src/document/joints.rs` (`drag_occurrence_from`,
`kept_where_dragged`). Tests:
`core/model-tests/joints/src/drag_release_refused_3473_tests.rs` (mock
kernel: an arm on an as-built hinge whose axis is a point of a marker
that slides along the arm, its quarter turn previewed and its release
refused naming the hinge, nothing changed, and a drag of the marker kept
in one undo step; an occurrence inside a flexible one held by a
constraint row refused by its path, one on a hinge kept), the cli tests
`cli.drag_release_refused` (the same arm and marker with bodies).

### Placements kept rigid

An occurrence's own placement is always a rotation and a translation,
also after many drags:

- The joint solver's placements (at each recompute, `joint_drag`) and the
  placements `drag_occurrence` keeps are made rotations and translations
  first: one whose orthonormality products (`Mᵀ·M` against the identity)
  are off by more than rounding (1e-15) is replaced by its nearest
  rotation (the orthogonal factor of its polar decomposition), the
  translation kept. A solve that places an occurrence from a frame a
  little off doubles how far off the result is, so without this
  placements would drift drag after drag. `drag_occurrence` answers with
  the placements it kept. A placement with no rotation near it (off by
  more than 1e-3, a mirror, a scale, not finite) moves nothing: `the
  joints would place Arm:1 by a transform that is not a rotation and a
  translation; nothing was moved`.
- Every other command that stores occurrence placements does the same
  for the placements it changes, keeping one off by at most 1e-9 as it
  is (`Arm:1 would be placed by a transform that is not a rotation and a
  translation` refuses it). Commands that take a transform
  (`set_occurrence_transform` and the rest) refuse one that is not a
  rotation and a translation within 1e-6.
- Opening a design straightens an occurrence placement that drifted off
  a rotation (more than 1e-6) to its nearest rotation, the translation
  kept, with a warning, `the placement of Arm:1 was distorted and has
  been straightened to a rotation and a translation`. Drifted means a
  positive determinant and every singular value (the stretch along each
  principal axis) between 0.5 and 1.5; design files can hold placements
  drifted up to 0.147 off a rotation (determinant 0.853) by many drags.
  A deliberate scale (2), a mirror, a degenerate transform or a number
  that is not finite refuses the file. Saving writes the straightened
  placement, and never one that opening would refuse.
- Opening a design in which two occurrences of one component have the same
  number (`Plain:1` twice, as Replace Component in all occurrences could
  leave them in an older MitCad) gives the later one in the file the next
  free number, one past the component's largest, with a warning: `an
  occurrence had the same number as an earlier one of its component and
  has been given the next free number`. Several are told in one warning
  with their count. Saving writes the new numbers.

## Assembly poses and positions

Two ways to see an assembly in another state without a Move in the
timeline: an [Assembly Pose](#assembly-pose) poses components for the
session, apart from the design; a saved [Position](#positions-of-an-assembly)
is a named state of the joints and parameters that projections can see
their sources in.

### Assembly Pose

Components are posed for the session, apart from the design: to see and
pick what one hides, or to stage it before a Joint or Constraint, without
a Move in the timeline. Code: `core/model/src/assembly_pose.rs` (the
data), `core/model/src/document/assembly_poses.rs` (the commands) and
`core/model-api/src/assembly_poses.rs`; the schemas in
`core/mcp/src/schemas/assembly_poses.rs`.

```json
{"cmd": "pose_occurrence", "occurrence": "Arm:1", "by": {"translation": [0, 40, 0]}}
{"cmd": "set_assembly_pose", "occurrence": "Arm:1", "on": true}
{"cmd": "reset_assembly_pose", "occurrence": "Arm:1"}
{"cmd": "pose_by_move", "def": {"type": "move_occurrence", "occurrences": ["O1"], "transform": {"type": "translate_xyz", "x": 0, "y": 40, "z": 0}}}
```

| Command | Fields | Result |
|---|---|---|
| `set_assembly_pose` | `occurrence` (a path from the root, `O1/O3` or `Hinge:1/Arm:1`, or a uid or name), `on` (both required) | `occurrence` (its path of names), `assembly_pose` (`on`, `posed`, `joined`); the occurrence's Assembly Pose turned on or off: off, a posed occurrence shows where it is built (its pose kept for the next on), and a joined one where it was before the first joint, constraint set or rigid group placed it (`Recomputed::as_built`); on, its pose or where the joints place it |
| `pose_occurrence` | `occurrence` (as above), `by` (a transform in the design's coordinates, rows or `{translation, rotation}` as `create_component`'s, an angle with its unit too; a rotation and a translation only) (both required) | `occurrence`, `assembly_pose`; an unjoined occurrence moved by `by` from where it is shown: its pose, its Assembly Pose on |
| `reset_assembly_pose` | `occurrence` | `occurrence`, `assembly_pose`, `reset` (false when it had no pose); the pose taken away, the occurrence shown where it is built, its Assembly Pose still on |
| `pose_by_move` | `def` (a `move_occurrence` definition: `occurrences` and `transform`; required), `component` (the component the Move would be in, uid or name; the active one when left out) | `posed` (uids), `names`; Pose Component: the occurrences the definition moves, each posed where its preview puts them (as `pose_occurrence` poses it), without adding the Move; an occurrence the definition does not move is not posed. Its preview (`preview` with this command) is the Move's `add_feature` preview |

- **An occurrence's Assembly Pose** is on or off for the session. An
  occurrence that no joint, constraint row or rigid group holds
  (unjoined) has it off by default and shows where it is built: its own
  placement, moved by the timeline's features. One they hold (joined) has
  it on by default and shows where they place it. A Joint or Constraint
  added to an occurrence turns its Assembly Pose on (one more joint, row
  or group holds it). The `components` query's tree gives each occurrence
  whose state is not an unjoined one's default `assembly_pose`: `{"on",
  "posed", "joined"}`.
- **The pose is where a recompute starts the occurrence**, in place of
  its own placement: a Move of it in the timeline moves it on from there.
  A pose of an occurrence of a component used more than once is taken
  from its outermost path.
- **Refusals.** `pose_occurrence` and `pose_by_move` refuse a joined
  occurrence (`a component that joints or constraints hold is not posed:
  drag it to move it along them`), a grounded one (`a grounded component
  is not posed: unground it to pose it`), one of a linked design, and a
  `by` that is not a rotation and a translation (`a pose is a rotation
  and a translation`). Every command of this section refuses an
  occurrence a pattern places (`a component that a pattern places moves
  only with its pattern`). `pose_by_move` refuses a definition that is
  not a `move_occurrence` (`Pose Component moves components: pick a
  component, not a body`).
- **Not the design:** a pose is no undo step and no timeline feature, no
  file keeps it, and the design stays saved (`modified` false). `undo` and
  `redo` keep the poses as they are, but for what their own step did to
  them: a component whose deletion is undone comes back where it was posed,
  and an undone `drag_occurrence` gives back the pose it took. The poses
  drags gave have a history of their own
  ([The history of drag poses](#the-history-of-drag-poses)). The occurrence's own placement
  (`transform`, what the file keeps) stays. Each command recomputes the
  design from the start with the poses and gives it a new revision; a
  cancelled recompute puts the poses back.
- **Joints and constraints take precedence:** a pose is only where a
  recompute starts an occurrence. A joint or constraint placed on it moves
  it as always, its free motions staying where the pose put them (the
  solver's start); its limits hold. A drag of a joined occurrence
  (`drag_occurrence`) keeps where it leaves it as its own placement and
  takes its pose away.
- Tests: the unit tests of `assembly_pose.rs` and
  `core/model-tests/joints/src/assembly_pose_3494_tests.rs` (two unjoined
  occurrences and one on a slider; a pose, off and on, a turn, an undo,
  Reset; joined and grounded refused; the slider's occurrence as built
  while off; a slider added to a posed occurrence starting from the pose
  and dragged along it; Pose Component without a Move).

#### A pose changes no shape

An Assembly Pose moves where a component is shown and keeps its as-built
shape: a cut made in another component (Extrude, Revolve or Hole, with
its `cut_scope`) lands on a posed component where it lands as built, and
the pose moves the cut part rigidly, the hole with it. Reset Pose gives
the same shapes; so does a design without poses.

- **Which placements a feature reads:** a feature that places
  occurrences (`move_occurrence`, `capture_position`, and the joints'
  family: joints, as-built joints, Pocket Insert, rigid groups,
  constraint sets, motion links) reads the poses, so that joints and
  constraints start from them. Every other feature reads each posed
  occurrence where it is built: cuts through it, linked geometry (sketch
  projections, tools, references, datums of other components), Envelope,
  Pattern of components and Pattern at Points, Flex, Bound Length, Join
  Elsewhere, mortise and tenon placements. Code:
  `assembly_pose::reads_pose` and `assembly_pose::Unposed`; the
  recompute (`Walk::env`) gives each feature's `Env::placements`
  accordingly.
- **Where a posed occurrence is built** while the timeline goes on: its
  own placement, moved by the same Moves of it as its pose. Once a
  feature puts it somewhere (a captured position, a pattern, a joint, a
  constraint), it is built where that puts it.
- **A cut made or edited while its target is posed** is computed against
  the as-built placement; its preview shows the result on the posed
  part, where it will be. The kept frame of a machined occurrence is
  taken where it is built as well (`Document::with_machined_frames`).
- **Export and print** write the bodies' as-built shapes, each placed
  where the design shows it (`export_bodies`), a posed one at its pose.
- **Cached cuts stay valid:** a pose change recomputes from the start,
  and the cuts' cached results stay valid (they read the as-built
  placements).
- Tests: the unit tests of `assembly_pose.rs` (`Unposed`),
  `core/model-tests/assembly/src/posed_cut_4340_tests.rs` (two stacked,
  unjoined components and an explicit Extrude Cut through both, made in
  the first; posing either component and Reset Pose change neither shape;
  a cut made while its target is posed equals the one made as built).

### Positions of an assembly

A **Position** is a named, saved state of an assembly: the values of its
joints' free motions and of chosen parameters. A sketch of one component
can project another component's edges, faces and vertices as a Position
has them, so that features of a chassis are placed by a carriage at
several points of its travel, or by a five-axis mechanism in several
states, from one assembly definition: no copy of a component is made.
The design itself stays as it is; each projection stays where its own
Position puts its source. Code: `core/model/src/assembly_positions.rs`
(the data), `core/model/src/document/assembly_positions.rs` (the
commands and the definition a Position is evaluated in),
`core/model/src/recompute/positions.rs` (the evaluation) and
`core/model-api/src/assembly_positions.rs`; the schemas in
`core/mcp/src/schemas/assembly_positions.rs`.

```json
{"cmd": "drive_joint", "joint": "Slide", "values": {"tz": 40}}
{"cmd": "capture_assembly_position", "name": "Low"}
{"cmd": "drive_joint", "joint": "Slide", "values": {"tz": 120}}
{"cmd": "capture_assembly_position", "name": "High"}
{"cmd": "sketch.project", "sketch": "F9", "source": "F4:side(c1)", "body": "F4.b0",
 "occurrence": "O2", "position": "Low"}
{"cmd": "sketch.project", "sketch": "F9", "source": "F4:side(c1)", "body": "F4.b0",
 "occurrence": "O2", "position": "High"}
{"cmd": "set_projection_position", "sketch": "F9", "projection": 0, "position": "High"}
```

| Command | Fields | Result |
|---|---|---|
| `capture_assembly_position` | `name` (`Position1`, `Position2`, … when left out; a name another Position has is refused), `parameters` (the parameters it keeps, by name; the configuration's options when left out; `[]` for none) | the Position (below); Capture Position (the Assemble group): a new Position of the joints' values and the parameters; one undo step `Capture Low` that recomputes nothing |
| `recapture_assembly_position` | `position` (required), `parameters` (those it kept when left out) | the Position; captured again where the design stands, its id and name kept, so the projections made in it follow; one undo step `Capture Low Again` |
| `rename_assembly_position` | `position`, `new_name` (both required; not empty, not another Position's) | the Position; the projections keep it (they name its id); one undo step `Rename Low` |
| `delete_assembly_position` | `position` | `deleted` (its id), `users` (the sketches that still name it); their projections keep their last geometry and warn that the saved position is gone; one undo step `Delete Low` |
| `show_assembly_position` | `position` | the Position; Show Position: the design's joints driven to the Position's values (within their limits, the motions linked to them following, as Play Study keeps a step) and its parameters set; one undo step `Show Low`. Projections made in Positions do not move |
| `set_projection_position` | `sketch` (F<n>), `projection` (the index in the `sketch` query's `projections`, from 0) (both required), `position` (null or left out: the design as it is) | `sketch`, `projection`, `position`, `warnings`; the Position a linked projection of another component's body sees its source in, picked again; one undo step, the projected curves follow |

| Query | Fields | Result |
|---|---|---|
| `assembly_positions` | | `{"positions": […]}`: every Position in its order, each as a command gives it |

- **The Position in an answer:** `id`, `name`, `joints` (each `joint`
  (uid), its `name`, `motion`, `value`; `occurrence` and
  `occurrence_name` for a [flexible occurrence's own value](#positions-with-flexible-occurrences)),
  `parameters` (`name`, `value` or `text`) and `users` (the sketches that
  use it).
- **What a Position keeps:** the value of every free motion of the
  joints before the marker (mm, radians; `joint_value`), but a motion
  that a motion link couples to one it keeps already, and a motion
  driven by an expression of other parameters: that one follows its
  parameters (parameter-driven kinematics), and the Position keeps those
  it is told to. A parameter is kept as a number in mm or radians, a
  text as its text. A parameter renamed later (`rename_parameter`, a
  value slot's `name = expression`, Remove Name) keeps its value in every
  Position that sets it, under its new name, in the rename's undo step;
  the rename alone recomputes nothing. `parameters` naming no parameter
  of the design is refused (`there is no parameter …`). A design with
  nothing to keep is
  refused (`there is nothing to capture: the design has no joint that
  moves and no parameter was chosen`).
- **Naming a Position:** `position` names a Position by its name, else
  by its id; none is refused (`there is no saved position …`). Ids are
  never reused.
- **Show Position refusals:** refused in words when a joint or a
  parameter it sets is gone or refuses its value, or when a joint it sets
  is in a component that cannot be changed here (a linked design's).
- **File:** `assembly_positions` (`id`, `name`, `joints`: `{"joint",
  "motion", "value"}`, `parameters`: `{"name", "value"}` or `{"name",
  "text"}`), left out without Positions.
- Tests: `core/model-tests/joints/src/assembly_positions_3395_tests.rs`
  (a sliding carriage: two projections in two Positions stay when a third
  is shown, a common dimension edited moves both, the same with a motion
  study's steps; a five-axis mechanism with coupled joints and a
  parameter-driven axis saved and reopened without a copy, a renamed
  Position kept; the problems in words; the ordinary projection,
  configuration, drag and study unaffected) and
  `assembly_positions_3395_tests/rename_6737.rs` beside it (a parameter
  that two Positions set renamed) and `links_7094.rs` there (edges seen in
  two Positions are not joined for Offset at their corner; the profile of a
  face seen in a Position converts where the Position has it).

#### Projections in a Position

- **Project in a Position:** `sketch.project` with `position` (Project,
  with the Position picked beside the source) projects an edge, a face or
  a vertex of another component's body, picked with `occurrence` (and
  `context`), or with `section` its section, seen where the Position
  places both occurrences and as it makes the body. Always linked; the
  projection's `link` keeps the Position's id (`{"source", "target",
  "position"}`), so another projection of the same edge in another
  Position is a curve of its own. Refused for another sketch's curves,
  construction planes, axes and points, intersection curves, geometry of
  the sketch's own component and together with `assembly_link`. Its
  Position is picked again with
  [`set_projection_position`](#positions-of-an-assembly).
- **Evaluation.** Before a recompute goes through the timeline, each
  Position a feature before the marker uses is evaluated as the design's
  own definition with the Position's parameters set and its joints driven
  to its values, through the whole timeline, with the features that use
  Positions left out (none sees itself), in the document's cache: what
  the Position does not change comes from the cache. A projection in a
  Position reads the placements of both occurrences (inside flexible ones
  too) and the source component's bodies at the end of that evaluation,
  recorded as reads in the Position (`Read::InPosition`,
  `Read::PositionProblem`), so it is evaluated again when the Position
  gives something else. A Position that gives the same keeps the
  projection's cached result.
- **Editing the source.** A dimension of the source that the Position
  does not keep (the carriage's hole diameter) changes in every Position:
  each projection follows. A parameter the Position keeps takes the
  Position's value there.
- **Editing what follows a kept parameter.** An expression, a limit or a
  table cell that changes a value in the Position evaluates the
  projections there again in the edit's undo step, also when the design's
  own values stay: with `Slide` 10 mm in the design and 15 mm in the
  Position, `Offset = Slide * 2` changed to `Offset = Slide + 10 mm` keeps
  the design's 20 mm and moves the projection from 30 to 25 mm. An edit
  that changes nothing the Position uses recomputes nothing.
- **Problems** keep the projection's geometry as the sketch's definition
  keeps it, as for any linked projection that cannot follow. Deleting a
  Position, capturing it again and `set_projection_position` first have
  the sketches that use it keep their projections where they are shown
  (`Document::followed_sketch`, in the same undo step), so a deleted
  Position's projections stay where they were. The warning says in
  words: the Position is gone (`the saved position it uses is no longer
  in the design`), a joint it sets is gone or does not hold at its value
  (`a joint cannot hold at the value the saved position gives it`), a
  parameter it sets is gone or refuses its value, the occurrence the
  source is in is gone (`the occurrence it is projected from, or the one
  of this sketch, is no longer in the design`), the body or the edge is
  gone (as for any linked projection). The agents' detail names the
  Position, joint or parameter.
- **What Positions leave alone:** a projection without a Position, the
  configuration chosen, joint drags, Drive Joint and motion study
  playback do not depend on Positions; a design without Positions
  evaluates nothing more than its timeline.

#### Positions with flexible occurrences

A Position also keeps the values the joints have inside flexible
occurrences, for each occurrence alone: a subassembly placed several
times as flexible occurrences, its joints at other values in each, is
kept as it is in every one.

- **Captured:** `capture_assembly_position` and
  `recapture_assembly_position` take, beside the joints' own values, per
  flexible occurrence each free motion of the joints that move inside it
  (its component's, and those of flexible occurrences nested in it) at
  its value there, as the `joints` query's `flexible` lists them; but a
  motion that a motion link couples to a joint outside the occurrence
  (the design's own joint, or one of another flexible occurrence kept
  already), a motion coupled inside the occurrence to one kept already,
  and a motion driven by an expression of other parameters that the
  occurrence keeps no value of its own for: those follow.
- **Kept as:** a `joints` entry with `occurrence` (the flexible
  occurrence's uid) and, in the answers and the `assembly_positions`
  query, `occurrence_name` (`Hinge:1`). In the file: `{"joint", "motion",
  "value", "occurrence"}`; an entry without `occurrence` is a joint's
  own value.
- **Applied:** when the Position is evaluated (a projection in it) or
  shown (`show_assembly_position`), each such value becomes the
  occurrence's own value of the motion, as `drive_joint` with
  `occurrence` keeps it (held within the joint's limits; a free start a
  drag kept gives way), after the design's own joints are driven. The
  component's design and its other occurrences do not change.
- **An occurrence that is gone or not flexible:** Show Position is
  refused and the projections in the Position keep their geometry, both
  saying `a flexible component the saved position moves joints in is no
  longer in the design or no longer flexible: capture the position again`
  (the detail names the Position and the occurrence).
- Code: `Document::captured_flexible_values` and `with_flexible_values` in
  `core/model/src/document/assembly_positions.rs`; `PositionJoint::occurrence`
  in `core/model/src/assembly_positions.rs`. Test:
  `core/model-tests/joints/src/assembly_positions_flexible_3705_tests.rs`
  (a Hinge placed twice, one occurrence flexible: its value kept beside the
  joint's own, shown again for it alone, a projection in the Position
  seeing the arm turned as kept while the occurrence moves on, saved and
  reopened, the occurrence made rigid told in words).

## Motion studies and contact sets

Assemblies' motion studies and contact sets (`core/model/src/motion.rs`
the data, `contact.rs` the contact checks, `document/motion.rs` and
`core/model-api/src/motion.rs` the commands; the schemas in
`core/mcp/src/schemas/joints.rs`). Both are definition state, not
timeline features: saved in the design file (`motion_studies`,
`contact_sets`, left out when there are none), changed by undoable
commands that recompute nothing, deleted with what they name (a study's
keys of a joint that is deleted or loses the motion; a set's occurrences
that are gone), and moved with an occurrence that moves to another
parent. Tests: `core/model-tests/joints/src/motion_tests.rs`,
`tools/cli/tests/motion_contact.json`, `tools/ui-motion-study-test.sh`.

```json
{"motion_studies": [{"name": "Open", "steps": 40, "keys": [
   {"joint": "F7", "motion": "tz", "points": [[0, 0], [40, 12.5]]},
   {"joint": "F8", "motion": "rz", "points": [[10, 0], [40, 1.5708]]}]}],
 "contact_sets": [{"name": "Contact1", "occurrences": ["O2", "O3/O5"]},
                  {"name": "Stops", "occurrences": ["O1", "O2"], "suppressed": true}]}
```

### Motion studies, contact sets and contact

- **Motion study:** a name, `steps` (1 to 100 000) and keys: per joint
  (or as-built joint) and one of its free motions (a cylindrical joint's
  `tz` and `rz` each), `points` `[step, value]` sorted by step, values in
  millimetres or radians. A motion's value at a step is linear between
  the points around it, the first point's before the first, the last's
  after the last. Steps outside `0..steps` are allowed. A key may name a
  flexible occurrence (`occurrence`): the joint, one that moves inside
  it as `drive_joint` with `occurrence` takes it, is keyed for that
  occurrence alone. A joint motion is keyed once per occurrence; a key
  without points, with a point that is not finite or with points out of
  step order is refused.
- **Contact set:** a name, two or more occurrence paths from the root
  (each once; the root is not one), `suppressed`. Its bodies are the
  visible bodies placed in the design whose instance paths start with one
  of the paths (a body belongs to the innermost one); the pairs checked
  are bodies of different occurrences of one set, once each however many
  sets hold them.
- **Contact:** two bodies pass through each other when the kernel finds
  more than 0.001 mm³ in common (`Kernel::overlap_volumes`, OCCT's boolean
  common with a fuzzy value of 0.01 mm, so that faces within 0.01 mm of
  each other only touch); pairs whose boxes, moved by their placements,
  are more than 0.01 mm apart cost no boolean. Pairs that already pass
  through each other where a motion starts are left out (parts can move
  apart). Shapes are those at the marker: a feature whose body depends on
  placements is not built again while the joints move.
- **Motions that stop at contact:** `drive_joint`, `drag_occurrence` and
  the `joint_drag` query, `play_study`, and the
  [previews](#motion-previews). A motion is sampled from where it starts
  (Drive Joint and a study's straight path: every 5° of a turn and 1 mm
  of a slide, at most 64 samples; a drag: every 2 mm of the grabbed
  point, at most 16; a study's playback: every step), each sample the
  document's state with the joints driven there and recomputed (the
  joints solved as Drive Joint solves them, so constraints and other
  joints follow), and at the first sample with a contact the step before
  it is bisected 14 times: the motion stops at the last state without
  one. Values are held within the joints' limits. Without contact sets
  nothing is sampled.
- **A stopped motion's answer** has `contact`: `set`, `bodies` (each
  `body`, `name`, `occurrence` (path name), `path`), `fraction` (how far
  it went, 0 to 1; not for drags) and `message` (`stopped at contact:
  Pin (Pin:1) and Wall (Wall:1) in Contact1`). `drive_joint` also
  gives the message in `warnings` (a panel shows it) and keeps the value
  where it stopped as the joint's position (a number, not the expression
  given).

### Motion study and contact set commands and queries

| Command | Fields | Result |
|---|---|---|
| `add_motion_study` | `name` (`Study<n>` when left out; unique), `steps` (default 100), `keys` (default none; each `joint` (uid or name), `motion`, `points` `[[step, value], …]`, a value a number in mm or radians or an expression in the motion's unit, `"90 deg"`; `occurrence`: a flexible occurrence the joint is keyed for alone, uid, name or path) | `name`; undo step `Add Study1` |
| `edit_motion_study` | `name` (required), `new_name`, `steps`, `keys` (all of them, replacing its own) | `name` (the new one); undo step `Edit Study1`; a change that changes nothing is no undo step |
| `delete_motion_study` | `name` | `{}`; undo step `Delete Study1` |
| `set_study_key` | `study`, `joint`, `motion`, `step` (all required), `occurrence` (a flexible occurrence the joint is keyed for alone), `value` (where the joint is at the marker when left out, for the occurrence when one is given: Add Key) | `joint`, `motion`, `step`, `value`, `occurrence` (when given); a point at the same step is replaced; undo step `Key Joint1 in Study1` (`Key Joint1 of Hinge:1 in Study1` for an occurrence) |
| `remove_study_key` | `study`, `joint`, `motion` (all required), `occurrence`, `step` (without it the whole key) | `{}`; a key left without points goes; a key or point that is not there is refused; undo step `Remove Key in Study1` |
| `play_study` | `study`, `step` (both required) | `values` (per joint uid, per motion), `flexible` (when keys for flexible occurrences are played: per occurrence uid, joint uid and motion), `fraction`, `contact` (when a contact stopped it), `study`, `step`; the keyed joints driven from where they are straight to their values at the step, stopping at the first contact, and kept: one undo step `Play Study1` |
| `add_contact_set` | `name` (`Contact<n>` when left out; unique), `occurrences` (required: paths from the root by uids or names, or one occurrence placed once), `suppressed` (default false) | `name`; undo step `Add Contact1` |
| `edit_contact_set` | `name` (required), `new_name`, `occurrences` (all, replacing them), `suppressed` | `name` (the new one); undo steps `Suppress Contact1`, `Unsuppress Contact1`, `Edit Contact1`; a change that changes nothing is no undo step |
| `delete_contact_set` | `name` | `{}`; undo step `Delete Contact1` |

| Query | Fields | Result |
|---|---|---|
| `motion_studies` | | an array: each study's `name`, `steps`, `keys` (`joint`, `joint_name`, `motion`, `points`; `occurrence` and `occurrence_name` of a key for a flexible occurrence) |
| `study_values` | `study`, `step` (finite) | `study`, `step`, `values` per joint uid and motion at the step; `flexible` per occurrence uid, joint uid and motion |
| `contact_sets` | | an array: each set's `name`, `occurrences` (`path`, `name`), `suppressed` |
| `contact_check` | | `overlaps`: the pairs of the active sets that pass through each other at the marker (`set`, `volume`, `bodies`) |

- **Keys for a flexible occurrence** are refused when the occurrence is
  not flexible (`… is not flexible: make it Flexible to key … in it
  alone`) or the joint does not move inside it.
- **An occurrence placed several times** must be given by its path from
  the root in a contact set (`… is placed in several places: give its
  path from the root`).
- The `.solidcraft` import maps the file's contact sets and motion
  studies onto these ([.solidcraft import](import-export.md#solidcraft-import),
  `core/import-solidcraft/docs/solidcraft.md`).

### Motion previews

Previews (`preview`, changing nothing but the preview; the report has the
preview's `placements` and `values`, `fraction`, `contact`):

- `{"cmd": "play_study", "study", "step", "from"}`: the study at `step`,
  along the study from step `from` (the application's playback, frame by
  frame), else from where the joints are.
- `{"cmd": "drive_joint", "joint", "values": {"tx": 12}, "from": {"tx":
  8}}`: the joint driven to the values from `from` (Animate Joint's
  frames while a contact set applies; without one they come from the
  `joint_poses` query, [Animate Joint's frames](#animate-joints-frames)),
  else from where it is. A `drive_joint` preview with `occurrence` (a
  joint driven for a flexible occurrence alone) is previewed as any
  command.
- The same with `"as_command": true` and no `from`: the drive as the
  `drive_joint` command keeps it (Drive Joint's panel), from where the
  joint is, refused where the command is and with the command's
  `warnings` only. The report has the joint's `values`, its `frames`
  (as the `joints` query) and the `contact` that stopped it.

## Motion links

A `motion_link` feature (`features/motion_link.rs` the definition,
`core/model/src/motion_links.rs` what recompute does with it,
`document/motion_links.rs` and `core/model-api/src/joints.rs` the
commands; the cam's geometry adapted from SolidCraft in
`third_party/solidcraft/cam.rs`) makes one joint's free motion (`b`, the
follower) follow another's (`a`, the driver) in the link's component.
Tests: `core/model-tests/joints/src/motion_link_tests.rs`,
`core/solver/tests/rigid/rigid_couplings.rs`,
`tools/cli/tests/motion_links.json`, `tools/ui-motion-link-test.sh`.

### Motion link feature: motion_link

```json
{"type": "motion_link", "a": {"joint": "F7", "motion": "rz"}, "b": {"joint": "F8", "motion": "tx"},
 "coupling": {"type": "rack_pinion",
              "radius": {"occurrence": "O2", "geometry": {"body": "F4.b0", "face": "F4:side(c1)"}}},
 "offset": "d12"}
```

| `coupling` | Fields | `b` follows `a` |
|---|---|---|
| `ratio` | `ratio` (unitless, not zero) | `b = ratio · a + offset` (mm or radians each) |
| `gear` | `ra`, `rb` (sizes), `internal` | two turns: `b = −(ra / rb) · a + offset` (`+` for an internal, ring gear) |
| `rack_pinion` | `radius` (a size) | a turn and a slide, either way round: the slide travels `radius` per radian |
| `screw` | `lead` (a size) | a turn and a slide (a cylindrical joint's own two, or a revolute joint and a slider): `lead` per turn |
| `cam` | `profile`, `follower`, `tip` | the follower rides the cam's profile ([cam](#motion-link-cams)) |

- **Sizes** (`ra`, `rb`, `radius`, `lead`, a roller's `radius`) are a value
  (a parameter, an expression or a number, mm; tooth counts work as sizes
  in proportion) or round geometry picked on an occurrence, a joint origin
  (`occurrence`, `geometry`): the radius of a cylindrical, conical or
  spherical face, a circular edge or a sketch circle or arc, found again
  on every recompute.
- `reverse` turns the follower the other way (a cam's follower rides it
  from the other side). `offset` (mm or an angle, as `b`'s motion) is added
  to the follower's value.
- **Joints:** `a` and `b` name joints (or as-built joints) of the link's
  component, or with `occurrence` of a flexible occurrence's component
  ([Flexible subassemblies](#flexible-subassemblies)), and one
  of their free motions each; the two must differ (a screw may name one
  cylindrical joint's `rz` and `tz`). Gears couple two turns; a rack and
  pinion and a screw a turn and a slide.
- **Solving:** at its point of the timeline the link works out its
  relation and solves its two joints together with every joint, constraint
  and link sharing moving occurrences with them (`mitcad_solver::RigidCoupling`:
  one row `b − relation(a)`). A follower whose driver is driven (a
  position or a rest value, or followed from a driven motion) lets go of
  its own position; a driven follower whose driver is free drives the
  driver. `drive_joint` (and a study's keys) take away the positions of the
  motions linked to the ones they drive (through links), so the last
  driven motion drives; a cam's follower is not driven (refused: drive the
  cam). Drags move linked joints together; the degrees of freedom count
  the link (two gears on revolute joints: one). A contact of a contact
  set stops the whole linked motion (the linked joints move in each
  sample of Drive Joint, a drag, Animate Joint or a study). A free driving
  turn is known from the placements only within a turn: the solve takes
  the turn its follower says (a gear past half a turn keeps its mate).
- **Failures** name the link and the cause: a joint not in effect, a
  coupling that does not fit its motions, a size that is not positive, a
  profile not on the turning part, not flat or square to the axis, a
  follower that misses the cam.

#### Motion link cams

`a` is a revolute joint (the cam), `b` a slider (a translating follower)
or a revolute joint (an oscillating one).

- **`profile`** is a joint origin on the side of `a` that turns: a planar
  face (its outer boundary) or curves of a sketch (`{"sketch": "F3",
  "curves": [...]}`: the profile they bound, the one sharing most of
  them, the largest with none). In the cam's fixed frame (the other
  side's frame) the profile lies square to the axis and turns by a's
  value.
- **The follower's guide** is the side of `b` on the part the cam turns
  against (else `b`'s own side `b`); a translating follower comes along
  its slide axis through its tip, from the side of the cam's axis its tip
  is on where the joints stand; an oscillating one swings about its axis
  (along the cam's) from its arm pointing away from the cam's axis,
  toward the cam the way its arm is turned where the joints stand.
- **`follower`:** `{"type": "knife"}` (default), `{"type": "roller",
  "radius": <size>}` or `{"type": "flat"}` (a sliding follower only).
- **`tip`:** the knife's point or the roller's centre on the follower (a
  joint origin; a roller picked by its round face is its own tip);
  without it a sliding follower's tip is its joint frame's origin; a
  swinging one needs it.
- **The follower's value:** over one turn of the cam the follower stands
  where it first touches the profile (360 samples, followed sample by
  sample for a swinging one; a jump off the profile is refused), its
  value there with its tip where it stands along its line (or arm): it
  touches the cam, `offset` added. Between samples a monotone cubic.

### Motion link commands and queries

| Command | Fields | Result |
|---|---|---|
| `add_motion_link` | `a`, `b` (required; each `joint` by uid or name, `motion`, `occurrence`: a flexible occurrence placed in the link's component, uid or name), `coupling` (required; occurrences of picked geometry by uids or names), `reverse` (default false), `offset` (b's value where a's is zero), `as_built` (default: true but for a cam), `name`, `component` (the active one when left out) | `uid`, `name`, `parameters`, `state`, `solved`; without `offset` and with `as_built`, the offset that keeps the joints where they are at the marker (b's value less what the relation gives for a's); undo step `Add MotionLink1` |

| Query | Fields | Result |
|---|---|---|
| `motion_link_offset` | `a`, `b`, `coupling`, `reverse`, `component` (as `add_motion_link`; the active component when left out) | `offset`: what `as_built` would give (Motion Link's panel) |

- **`add_feature` and `edit_feature`** take the definition as it is (its
  offset as given, zero without one).
- **The links in the `joints` query:** the [`joints`](#joints) query
  also gives `links`: per link `uid`, `name`, `component`, `coupling`,
  `a` and `b` (`joint`, `name`, `motion`), `reverse`, `status`, `error`,
  `state` (`placed`, `satisfied`, `failed`, `suppressed`), `solved` (b
  follows a at the marker), `ratio` (a linear coupling's b per a),
  `offset`, `values` (`a`, `b` at the marker), `moved`.
- The `.solidcraft` import maps the file's motion links onto these
  ([.solidcraft import](import-export.md#solidcraft-import),
  `core/import-solidcraft/docs/solidcraft.md`).

## Exploded views

An **explode view** shows an assembly taken apart: an ordered list of
steps of an assembly component (the root, or a component with
occurrences), each moving a set of its occurrences (and of its own
bodies) by a distance along a direction and/or turning them by an angle
about an axis. It is a view state: it never changes the design's
placements, joints or timeline, its commands are undo steps that
recompute nothing, and it is saved with the design. The explode is
worked out from the design's placements whenever it is asked for, so it
follows edits of the design.

### Explode view steps

A step, in commands, in the `explode_views` query and in the design file:

| Field | Meaning |
|---|---|
| `name` | its own name; left out, `Step <n>` |
| `note` | what to do or watch when its parts are put in place, at most 2000 characters: shown on the step's page of [assembly instructions](drawing-views.md#assembly-instructions); an empty one takes it away |
| `id` | which step it is, through every change of its name, place and motion: given by the document, never to another step of the view. In a command only in `edit_explode_view`'s `steps`: a step without one that moves the same as a step before is that step; one of no step of the view is refused |
| `occurrences` | the occurrences it moves, paths from the view's component (in commands by uids `O1/O4` or names `Arm:1/Pin:1`); what they place moves with them |
| `bodies` | bodies of the view's component itself it moves (in commands by uid or name) |
| `placed_bodies` | single bodies of components placed below the view's, moved without the rest of what their occurrence places: each `body` and `occurrence`, the path from the view's component that places it (in commands both by uid or name); what a step has when bodies it moved went into a component with others in it, or only some of the bodies that went were its, or a component took its parts in ([below](#explode-views-and-edits-of-the-design)) |
| `distance`, `direction` | how far it moves them, along what: a number (mm) or an expression (`40 mm`, `gap * 2`) read with the design's parameters |
| `angle`, `axis` | how far it turns them, about what: a number (degrees) or an expression (`90 deg`) |
| `trails` | trail lines (default on): from each moved part's reference point where the step found it to where it leaves it |
| `point` | the trails' reference point in the component's coordinates where the design has it assembled; left out, each part's bounding box centre |
| `seconds` | its time in the animation (default 1; more than 0) |

- **A direction or an axis** is `[x, y, z]` or an axis name (`"x"`,
  `"-y"`, `"z"`) of the view's component, or an object: `{"vector": [x,
  y, z]}`, or `{"occurrence": <path from the view's component>,
  "geometry": <reference>}` (an edge, an axis, a face, a plane, an origin
  axis of the component or of an occurrence's component, as a joint
  origin's geometry), each with `"flip": true` for the other way.
- **`toward`:** in commands a geometry direction or axis may also give
  `"toward": [x, y, z]` (the Explode Step panel's arrow, in the
  component's coordinates): `flip` is set so that the geometry's
  direction points along it (`toward` itself is not kept; with a vector
  it is refused).
- **Geometry follows the design:** it is resolved again whenever the
  explode is worked out, so the step follows edits of the design (an
  edited edge, a face turned with its occurrence); a vector stays as it
  is. The geometry's frame gives it as a joint origin's does: a planar
  face's outward normal, a round face's or a circular edge's axis, a
  straight edge, an axis, a plane's normal; an axis turns about the line
  through the frame's origin. An axis given as a vector alone turns about
  the centre of the parts the step moves, where the earlier steps left
  them.
- **Move and turn:** a step moves along its direction, turns about its
  axis, or both (the turn first, then the move); one with neither is
  refused.
- **Steps add up.** Each step is applied after the earlier ones: a part
  moved in two steps ends at the sum of both, an occurrence moved with
  its parent moves with it, and a turn is about the axis where the design
  has it assembled (a vector's centre where the earlier steps left the
  parts).

### Explode view commands and queries

```json
{"cmd": "add_explode_view", "name": "Apart",
 "steps": [{"occurrences": ["Lid:1"], "distance": 40, "direction": "z"},
           {"occurrences": ["Lid:1"], "angle": 90, "axis": "x"}]}
{"cmd": "edit_explode_view", "name": "Apart", "step": 0, "set": {"distance": "60 mm"}}
{"cmd": "edit_explode_view", "name": "Apart", "move_step": 1, "to": 0}
{"cmd": "auto_explode", "factor": 1.5}
```

| Command | Fields | Result |
|---|---|---|
| `add_explode_view` | `name` (the next free `Explode<n>` when left out), `component` (uid or name; the root when left out), `steps` (default none) | `name`; undo step `Add Explode1`; refused: a name another view has, a component that places no components, a path not from the component, a value that is not a length or an angle |
| `edit_explode_view` | `name` (required), and any of: `new_name`; `steps` (all, replacing them); `add_step` (a step) with `at` (an index from 0; the end when left out); `step` (an index) with `set` (what of it changes, the rest kept; `"move": false` and `"turn": false` take its move or turn away); `remove_step`; `move_step` with `to`; `trails` (every step's on or off) | `name`; one undo step `Edit Explode1` (`Rename Explode1` for a rename alone); nothing changed, no undo step. One change of the steps a command: two of `steps`, `step`, `add_step`, `remove_step` and `move_step` together are refused in words, as is an index the view has no step for |
| `remove_explode_view` | `name` | `{}`; the view alone, never the design; undo step `Delete Explode1` |
| `auto_explode` | `name` (the view whose steps it makes; a new one of this name, or `Explode<n>`, when there is none), `component` (a new view's; the root when left out), `occurrences` (paths from the component; its top-level ones when left out), `factor` (default 1; more than 0), `append` (default false: after the view's steps instead of in their place) | `name`, `steps` (the count); undo step `Auto Explode Explode1`; see [Auto Explode](#auto-explode) |

| Query | Fields | Result |
|---|---|---|
| `explode_views` | | every view in the order added: `name`, `component`, `component_name`, `seconds` (the animation's length), `steps`: each with `index`, `id`, `instruction` (its number in [assembly instructions](drawing-views.md#assembly-instructions): 1 is the last step), `name` (shown), `own_name`, `note`, `occurrences` (`path`, `name`), `bodies` (`body`, `name`), `placed_bodies` when there are any (`body`, `occurrence`, `name`, `occurrence_name`), `distance`, `direction`, `angle`, `axis` (as kept, a geometry's `occurrence_name` too, and `resolved`: the unit direction it gives at the query in the component's coordinates, `flip` applied, left out when it cannot be found), `trails`, `point`, `seconds` |
| `explode_view` | `name`, `time` (seconds into its animation; every step done when left out), `placements` (also where the bodies are in the design) | `name`, `component`, `seconds`, `time`; `steps`: each with `fraction` (how far it has gone at the time), `distance` (mm), `direction`, `angle` (radians) and `angle_degrees`, `axis` (`point`, `direction`), `translation`, and `offsets` (each part it moves with the step's motion as a 4 x 4 `transform`); `parts`: each part the steps move with its whole offset (`translation`, `transform`), in the component's coordinates; `trails` (`step`, the part, `from`, `to`); `warnings`; with `placements`: `placements` (`path` from the root, `transform` in the design) of the occurrences that move, `body_placements` (`path`, `body`, `transform`) of the bodies that move by themselves (the component's own, and single placed ones: theirs goes before their occurrence's entry in `placements`), and `design_trails` (`[from, to]` in the design), at each placement of the component |

- **A step that cannot be worked out:** a step whose value or geometry
  cannot be read, or whose parts are all gone, moves nothing, and the
  `explode_view` query says why in its `warnings` (`Explode1, Step 2: its
  direction cannot be found (…)`).
- **Edits while a step's geometry is gone:** a step whose direction's or
  axis' occurrence, or a body it moves, is gone (deleted, or moved out of
  the view's component) does not stand in the way of the view's other
  edits: `edit_explode_view` (a new name, the trail lines, another step
  changed, added, moved or removed) and `auto_explode` with `append` are
  done, and the step keeps what it had.
- **A direction or an axis outside the view's component:** a step given
  one is refused in words (`the geometry of its direction is not in the
  explode view's component`, `the geometry of its axis is not in the
  explode view's component`), also in `steps`, which gives every step
  anew.
- **MCP** has the four commands (their schemas in
  `core/mcp/src/schemas/explode.rs`) and the two queries.

### Auto Explode

Each chosen occurrence gets a step of its own, named after it, out from
the centre of the bounding box of all the component places: along the
axis of a slider or cylindrical joint of the component whose one side is
in it (a slider's slide axis, a cylindrical joint's z), pointing away
from that centre, where such a joint lets it slide (a grounded
occurrence does not slide: the other side slides off it); else along the
main axis (x, y or z of the component) of the line from that centre to
its own box's centre. Each moves by `factor` times its own size (its
box's diagonal). The outermost parts come first, the inner ones last (by
the distance of their centres from the whole's). A part at the centre
with no joint to slide on stays; the steps can all be edited afterwards.

### Explode animation

The steps play in order, each in its own `seconds`: at a time `t` the
steps before it are done, the step under way has gone its part of the
way (its move and turn scaled), the later ones not begun. `t` 0 is the
design assembled, the sum of the steps' seconds the view exploded.

### Explode views and edits of the design

- **Deleted occurrences.** An occurrence (or a component) deleted leaves
  the views' steps in the undo step that deletes it, and the command's
  result says so in words among its `warnings`: `Lid:1 was removed: the
  explode view Explode1 no longer moves it`; a view of a deleted
  component goes with it (`the explode view Explode1 was removed with its
  component`). Undo puts them back. A step whose direction or axis is
  taken from geometry of the deleted occurrence (or of one that leaves the
  view's component, below) stays: it no longer moves along it or turns
  about it, and `explode_view` says that its geometry is gone, also after
  the design is saved and opened again.
- **Occurrences moved to another parent.** Reparent Occurrence takes the
  views along in its undo step: a step's occurrence path (and a
  direction's or axis' geometry path) that leads through the moved
  occurrence leads through it at its new place while the view's
  component still holds it (`Frame:1/Pin:1` becomes `Pin:1` in a view of
  the design when it moves to the root). One that leaves the view's
  component is dropped from its steps, in words among the command's
  `warnings`: `Bolt:1 is no longer in Frame: the explode view Inner no
  longer moves it`. The reparent's plan lists the views that follow it
  among what follows.
- **Features moved into a component.** Move Features into a Component
  (and Move History into Component) turn a step of the source
  component's view that moved every body that went into the new
  component into a step that moves the new occurrence, and read a
  direction's geometry of the moved features through it. With an
  explicit `destination` such a step moves the bodies at the
  destination: with its occurrence when it is a new component or an
  empty one, else those bodies alone (`placed_bodies`), without what the
  destination already had, or as the view component's own bodies when the
  view is of the destination. A sketch or construction geometry that goes
  without a body leaves what the steps move as it was. A step
  that moved only some of the bodies moves those alone where they are now
  (`placed_bodies`), by the same distance and angle, in both forms. A step
  that turns what it moves about its centre goes on turning it about the
  same line, which becomes its `axis`, as fixed geometry, when the centre
  is elsewhere after the move.
- **Parameters.** A step's distance and angle follow a renamed parameter
  they name (`rename_parameter` and every other command that renames
  one), in the rename's undo step. `delete_parameter` refuses a parameter
  a step uses, naming the view (`parameter gap is used by the explode
  view Explode1`), and the `parameter_uses` query lists it; a feature's
  own parameter a step uses stays as a user parameter when the feature is
  deleted.
- **A component that takes its parts' bodies in** (Save Component as
  Design with Replace, Discard History with Flatten). A step
  that moved everything in the component moves its occurrence, and one that
  moved only some of its parts the bodies those gave (`placed_bodies`), at
  the same occurrence, as far as before. A step that turns them about their
  centre goes on turning them about the same line: when the new bodies have
  another centre, the line becomes the step's `axis`, as fixed geometry. A
  body made of several (`one_body_per_component`) moves when the step moved
  all of it; else the step no longer moves it, and the answer's `warnings`
  say so.

### Exploded views in drawings and export

- **Drawings.** A base view of a drawing (`add_drawing_view`,
  `edit_drawing_view`: `explode`, a view's name; `""` assembled again)
  shows its subject at the explode's places, every step done: each body
  moved by its occurrence's offset, and the trail lines as thin phantom
  lines (ISO 128 type 05, narrow) cut by a detail's circle and breaks as
  the edges are. Its projected, section and detail views show their base
  view's explode (giving one of them `explode` is refused). The explode
  view must be of the drawing's component. Balloons and the parts list
  work on it as on an assembled view. The `drawing` query gives each
  view's `explode` (its base view's). An explode view that is gone draws
  the view assembled, with a warning.
- **Animated USDZ.** `export`'s `animation` takes `explode` (a view of
  the design or of any assembly component) instead of `study`: the steps
  played from `from` seconds (default 0, assembled) to `to` (default the
  view's end, exploded) at `frames` frames (default `fps` per second,
  both ends included), the occurrences' placements in their parents per
  frame as a study's (a view of a component placed several times moves
  each of its placements: the offsets are in the component's
  coordinates, so each occurrence below it has one placement in its
  parent), and the meshes of the bodies it moves by themselves (the view
  component's own, the root's or a sub-component's at each of its
  placements, and its steps' `placed_bodies`) by their motions in their
  component. `moved` names the occurrences (paths by
  name) and then the bodies. A view that moves nothing written over the
  frames is refused (`the explode view Still moves none of the
  occurrences or bodies written over the frames asked for`).
- **Measure.** The `measure` query takes `"explode": {"name": <view>,
  "time": <seconds>}` (no `time`: every step done): each pick is
  measured where the view shows it, a body by its occurrence's explode
  motion (or its own, a body of the view's component), a datum with its
  occurrence; distances, angles, axes, planes and points are in the
  design's coordinates as shown. What the view does not move is measured
  where the design has it. A view that is not there is refused (`there
  is no explode view Gone`). The application's Measure and selection
  card send the view shown (app/COMMANDS.md "Exploded views").

### Exploded views in the file and the app

- **The design file** keeps the views in `explode_views` (`name`,
  `component` unless the root, `steps` as above, with uids), left out
  when there are none. A view of a component the file does not have, or
  a step that moves an occurrence not where its path says, is refused. The
  occurrence a direction or an axis is taken from may be gone: the design
  opens, and the step says that its geometry is gone.
- **In the application:** Explode (the Assemble group) and the Browser's
  Exploded Views folder (app/COMMANDS.md "Exploded views").
- Code: `core/model/src/explode.rs` (`ExplodeView`, `ExplodeStep`,
  `ExplodeAxis`), `core/model/src/document/explode.rs`
  (`Document::add_explode_view`, `edit_explode_view`,
  `delete_explode_view`, `explode_state`, `explode_placements`,
  `explode_frame` (both from one walk, the query's with `placements`),
  `auto_explode`, `explode_parent_placements`, `explode_body_motions`,
  `explode_motion`; `DocState::prune_explode_views`, called after every
  edit, `DocState::follow_explode_moved`, `follow_explode_into`,
  `follow_explode_destination` and `replace_explode_body`),
  `core/model-api/src/explode.rs`,
  `core/model-api/src/drawings.rs` (`exploded`, `with_trails`),
  `core/model-api/src/analysis.rs` (`shown_by`, Measure).
- Tests: `core.model.joints`
  (`core/model-tests/joints/src/explode_tests.rs`,
  `explode_follow_2328_tests.rs`, `explode_destination_2572_tests.rs`,
  `explode_gone_axis_6658_tests.rs`, `explode_gone_edit_6667_tests.rs`,
  `explode_parameters_6678_tests.rs`,
  `explode_part_moved_6660_tests.rs`,
  `explode_others_stay_6668_tests.rs`),
  `core.model.files-formats`
  (`core/model-tests/files-formats/src/usdz_explode_2328_tests.rs`),
  `core.model.drawing`
  (`core/model-tests/drawing/src/explode_view_tests.rs`), the UI tests
  `tools/ui-explode-view-test.sh`.

## Assembly paths

The `assembly_path` query checks the way a body goes into place, where
`interference` checks bodies only where they are: the body is slid along
a direction or turned about an axis, and the answer gives the first
position where it runs into one of the other bodies (a contact deeper
than the tolerance), the bodies and faces that meet there, and the
clearance along the path. A push-fit peg slid into its hole, a component
with a lug tried past a rim, a keyed component turned from its key angle.
It runs on the exact shapes and changes nothing.

| Query | Fields | Result |
|---|---|---|
| `assembly_path` | `body` (the body that moves, as `measure` takes a body: a uid or name, or `{"body", "occurrence"}` for an occurrence's body as that occurrence places it, by ids or names), `against` (the bodies it moves past, the same way; at least one), and either `slide` {`direction` (a vector in the design's coordinates, or an axis reference whose direction is taken: `"z"`, a construction axis, a straight edge, a cylindrical face), `distance` (mm; negative: against the direction)} or `turn` {`axis` (an axis reference, or `{"origin", "direction"}` in the design's coordinates), `angle` (radians, right-hand rule about the axis; negative: the other way)}; optional `steps` (1 to 1000 equal steps the path is measured at, default 20), `tolerance` (mm of motion of the body's farthest point, 0.000 001 to 1, default 0.001), `min_volume` (mm³, the smallest overlap that counts, as `interference`'s; zero or more, default 1e-6), `max_probes` (1 to 1 000 000 positions measured at most; default no limit) and `time_limit` (s the search may measure, more than 0 to 86 400; default 300) | `body` and `against` ({`body`, `name`, `occurrence`}), `motion` (`slide` or `turn`), `unit` (`mm` or `rad`: the unit of every position), `length`, `steps`, `tolerance`, `resolution` (the tolerance in the path's unit), `hit` (null: the body goes all the way; else {`step` (the first step at or past the contact deeper than the tolerance; 0 when the body overlaps another before it moves), `at` (the furthest position found clear: how far the body goes, within `resolution` of the contact; `at_deg` too for a turn), `contact` (the first position found overlapping), `at_start`, `bodies` ({`body`, `name`, `occurrence`, `volume_at_step`: mm³ of overlap at that step} the bodies it runs into), `faces` ({`moving_face`, `face` (topological names), `body`, `occurrence`, `distance`, `on_moving`, `on_other`} the pairs of faces that meet, measured at `at`), `point` (where they meet, design coordinates), `faces_error` when the kernel could not measure the faces}), `min_clearance` ({`clearance` (mm), `at`, `closest` (the body nearest there)}: the smallest clearance before the hit, 0 with a hit; null when the body overlaps at the start), `path` ({`at`, `clearance`} at each step from the start up to the hit), `touches_at_end` (the body meets another within the tolerance of the path's end: its seat, no hit), `certified`, `probes` (positions measured), `stopped` (null: the search ran to its end; else {`limit` (`probes` or `time`), `checked_to` (the path is checked from the start up to this position), `message` (for an agent)}: a partial answer) |

```json
{"query": "assembly_path", "body": "Peg", "against": ["Plate"], "slide": {"direction": [0, 0, -1], "distance": 10}, "steps": 10}
{"query": "assembly_path", "body": {"body": "F11.b0", "occurrence": "Shaft:1"}, "against": [{"body": "F8.b0", "occurrence": "Hub:1"}], "turn": {"axis": {"origin": [100, 0, 0], "direction": [0, 0, 1]}, "angle": 0.1}}
```

- **Bodies where they are placed.** Each body is taken where the design
  places it (an occurrence's body moved by that occurrence, like
  `measure`), and the path is in the design's coordinates. An axis or a
  direction given by a reference resolves as references do at the marker
  (in the coordinates of the component it belongs to); for an
  occurrence's own axis give `{"origin", "direction"}`.
- **Refused.** A path of zero length, a direction or axis without a
  length, `steps`, `tolerance`, `min_volume`, `max_probes` or
  `time_limit` out of range, an empty `against`, a body in `against`
  that is the moving body as placed, `slide` and `turn` both or neither,
  and a face, edge, vertex or datum in place of a body refuse the query.
- **A model job.** A cancel of the document's running job rejects the
  query; a live MCP query runs as such a job ([Long live queries as
  model jobs](core.md#long-live-queries-as-model-jobs)).

### How an assembly path is measured

- **Steps and spans.** At each step the moving body is moved
  (`Kernel::move_shape`; nothing changes the bodies), its clearance to
  the others is measured (`Kernel::measure_between`) and, where it
  touches one, whether it overlaps it (`Kernel::interferences`; bodies
  that only touch do not overlap, so a component sliding along a face it
  rests on goes on). Between two positions the clearance changes at most
  by how far the body's farthest point moves (the slide's distance, or
  the turn's angle times the farthest distance of the body's box from
  the axis), so a span whose two clearances add up to at least that holds
  no contact; other spans are halved, at most three times per step.
  `certified` is false when a span was still not ruled out: a wall
  thinner than an eighth of a step could be passed between the positions
  measured; more `steps` close it.
- **Contacts.** The bodies in `against` the moving body touches before
  it moves without overlapping them (a bracket flush against its
  neighbours, a component standing on a plate) are its contacts. Where it
  still touches them their clearance is 0, so no distance can rule a span
  out for them, and halving would not either: a span where the body
  touches its contacts at both ends is not halved for them (the overlap
  measured at each position finds it running into one, as at any
  position) and leaves `certified` false, as a span halved to its limit
  does. The other bodies are ruled out and halved as above, and a contact
  the body moves away from is ruled out by its clearance again. The
  answer is the one the search gives without telling contacts apart (the
  same `hit`, `min_clearance` and `certified`), measured at far fewer
  positions: a bracket slid 20 steps along the plates it is flush with
  takes 21 positions, where halving every step would take 8 positions a
  step.
- **Limits.** The search stops before measuring a position past
  `max_probes` or once `time_limit` has passed (the start is always
  measured; one measurement already running ends first). Its answer is
  then partial and says so in `stopped`: `path`, `min_clearance` (the
  smallest measured up to `checked_to`, not refined) and `hit` (null)
  cover the path from the start to `checked_to` only, and `certified` is
  false.
- **The contact.** Between the last position clear of the others and the
  first that overlaps, the contact is found by bisection to
  `resolution`. It is a hit only when the body still overlaps after
  moving the tolerance further: a graze shallower than that is passed
  (the path goes on, and a step inside it has clearance 0), and a contact
  within the tolerance of the path's end is the body reaching its seat
  (`touches_at_end`), no hit. A body that overlaps another before it
  moves is a hit at step 0 (`at_start`).
- **Faces.** The pairs of a face of the moving body and a face of a body
  it hits that are closer than twice the tolerance where the body is
  last clear, without the pairs that were that close before it moved (a
  face it rests on) unless no other pair is. Topological names are for
  agents; nothing here is shown to a person.
- **The minimum clearance** is the smallest measured before the hit,
  refined between the positions beside it by a golden-section search.

Code: `core/model-leaves/src/assembly_path.rs` (the search, the motion) and
`core/model-api/src/assembly_path.rs` (the query on the kernel).
Tests: `core.model` (`assembly_path_tests.rs`: the search on paths whose
clearance is exact: a clear path, a wall hit at its face, a contact at
the start, a wall thinner than the halved step, a graze, the seat at the
end, a turn; a body flush against its contacts measured once a step with
the full search's answer, a contact run into, a contact left, the others
still halved beside contacts, the probe and time limits), and
`cli.assembly_path` (`tools/cli/tests/assembly_path.json`, the OCCT
kernel: a peg slid through a hole 0.2 mm larger goes all the way with
0.1 mm clearance; a peg with a sideways lug resting on the rim hits it at
the first step; a keyed shaft turned in its keyed hole hits the slot's
wall at the angle where the key's corner reaches it; a bracket flush
between two plates with holes, on a floor plate, slid up along them in
21 positions, not certified, minimum clearance 0, and stopped at
`max_probes` 5 with the path checked to 4 mm).

## Interference checks

The `interference` query, an interference check kept in the document as
an [analysis](construction-measure.md#analyses) and the `analysis_shape`
request `interference` check bodies against each other for overlaps.
Those names belong to the construction and measure topic
(`construction-measure.md`); this section gives what they do in an
assembly: where the bodies are placed, and the kept check.

### Interference at the design's places

The `interference` query, a kept interference check and the
`analysis_shape` request `interference` check each body where the design
places it, as `measure` and `assembly_path` do: a body of a component is
moved by its occurrence's transform (nested occurrences' translations
and rotations, a flexed joint's position) before the pairs are checked,
so moving an occurrence moves its bodies in the check. A component
placed twice is two bodies to check, also against each other: two
placements of one body can overlap, also in a design with a single body
definition.

What the check takes:

- no `bodies`: every placement of every body at the marker, each where
  it is placed (a machined occurrence's pieces in place of the bodies
  they stand for);
- a body uid (`"F2.b0"`): every placement of that body; a body of a
  component placed nowhere is checked where it is made;
- `{"body": "F2.b0", "occurrence": "O1/O4"}`: that one placement (the
  path by ids or names, as `measure` takes it); an occurrence that does
  not place the body's component is refused, naming where it is placed.

A placement given twice (also once by its uid and once at an occurrence)
is checked once by the query; a kept check refuses such a list (`the
interference check lists a body more than once`). `bodies` in the answer
counts the placements checked. Each pair keeps `a`, `b` (body uids),
`names` and `volume`; where a component places either body it adds
`occurrences` (the two paths from the root by ids, `""` for a root body)
and `occurrence_names` (the same by names), which tell two placements of
one body apart. A pair whose overlap could not be computed is not in
`pairs`; the answer names it in `uncomputed` ([Pairs without a computed
overlap](#pairs-without-a-computed-overlap)). A design
with only root bodies answers without
`occurrences` and `occurrence_names`. The minimum volume counts as for
any check, and a Cancel of the model job rejects it; where one rigid
motion places every body checked (a design whose bodies are all in one
placed component, or all in the root) the bodies are checked where they
are made, without moved copies.

`analysis_shape` `interference` takes `a` and `b` as uids or `{"body",
"occurrence"}` (a uid: its component's only placement) and gives their
overlap in the design's coordinates, which the application draws as it
is.

The application's Inspect › Interference sends each picked body with its
occurrence, keeps it so in the check, shows each side of a pair with its
occurrence's names, and draws each pair's overlap where the two
placements meet (`app/COMMANDS.md`).

Code: `core/model-api/src/analysis.rs` (`InterferenceTarget`,
`interference_instances`, `placed_target`, `placed_shapes`,
`interference_json`), `core/model/src/document/analyses.rs`
(`InterferenceBody`, `Document::interference_check`),
`core/model/src/document/reparent.rs`, `app/commands/InspectCommands.cpp`.
Tests: `core.model`
(`core/model-tests/analysis/src/interference_placement_tests.rs`): three
boxes in sibling components, A–B before and A–C after the occurrences
are moved, with the overlap drawn there; nested rotated and translated
occurrences; two placements of one body overlapping each other, the only
body of the design; plain uids, explicit occurrences, whole-design checks
and kept checks (plain uids and bodies at occurrences) following the
current placements, a kept picked placement saved, read back and gone
with its occurrence; a root-only design answering without occurrences,
with the minimum volume.

### Interference checks kept as analyses

An interference check is the `interference` query's check kept as an
[analysis](construction-measure.md#analyses), so that the same check
runs again while the design changes: `"type": "interference"` (default
names `Interference1`, `Interference2`, …) with `bodies`, the bodies
checked against each other (each once: a plain body as its uid, a body
picked at an occurrence as `{"body", "occurrence"}` by ids, as
[Interference at the design's
places](#interference-at-the-designs-places) says). Without
`bodies` (left out or empty) it checks every body at the timeline marker
when it runs, so bodies added after it was kept are checked too. It
changes no body and no feature. A design file whose check lists plain
uids only reads as it is.

```json
{"type": "interference", "bodies": ["F2.b0", "F4.b0"]}
{"type": "interference", "bodies": [{"body": "F2.b0", "occurrence": "O1"}, {"body": "F2.b0", "occurrence": "O2"}]}
```

- **Not drawn.** It is not drawn in the view (`AnalysisDef::is_drawn`):
  `add_analysis` keeps it not shown and leaves the shown analysis shown;
  `edit_analysis` with `"visible": true` and `set_analysis_visible`
  showing it are refused in words (`an interference check is not shown in
  the view: open it to run it`); hiding it changes nothing. Its file form
  always has `"visible": false`; a file that leaves `visible` out loads
  it not shown, and a shown section after it stays shown.
- **Running it.** The `interference` query with `name` runs a kept check
  on its bodies and answers as for `bodies` given; with both `name` and
  `bodies` it is refused, as is a name that is no interference check.
- **Refused definitions.** Other fields of the definition, and a body
  listed twice, are refused in commands and in design files.
  `add_analysis` and `edit_analysis` refuse a body that is not there at
  the marker.
- **A body that is gone.** While a kept check's body is gone (deleted,
  or past the marker) the `analyses` query gives its `error` in words
  without the body's id (`one of its bodies is not in the design at the
  timeline marker: edit the check to choose its bodies again`, `2 of its
  bodies are not in the design at the timeline marker: …`), the query by
  its name is refused with the same words, and the check stays until it
  is edited or the body comes back (an undo). A body kept with its
  occurrence counts as gone, in the same words and in the same count,
  also while that occurrence does not place the body's component (the
  occurrence deleted, or placing another component).
- **Reparenting.** Moving an occurrence into another component
  (`reparent_occurrence`) rewrites the kept paths through it.

The application's Inspect › Interference (`app/COMMANDS.md`,
"Interference checks kept in the Analysis folder") keeps the check on OK
and opens it from the Analysis folder to run it again.

Code: `core/model/src/document/analyses.rs` (`InterferenceAnalysis`,
`AnalysisDef::is_drawn`, `Document::interference_check`),
`core/model/src/file/v2.rs` (the shown analysis when a file is read),
`core/model-api/src/analysis.rs` (`interference_json`). Tests:
`core.model` (`core/model-tests/analysis/src/interference_analysis_tests.rs`):
a check of two of three bodies kept as `Interference1` and run again
after a parameter raises one clear (none) and half way (half the volume),
a body added after it left out of it; never shown, a shown section left shown, showing
refused, edited; a file without `visible` read with the section shown; a
deleted body said in words until an undo or an edit, two gone said with
their count. Saved and read back: `interference_placement_tests.rs`.

## Flex items

A Flex item is a flexible item laid through the model: a wire, a cable,
a hose, a flat cable, a strip, a belt. It is a feature type of its own,
`flex`, with its own commands (`flex.*`) and queries (`flex`,
`flex_items`, `end_ports`, `flex_types`). What is stored is the item (its
type's data), the nodes and the options; the **route** between the nodes
is derived on every evaluation: the shortest one that passes through no
body and stays within the item's bend radius, along the surfaces the
nodes lie on. A route with problems still makes the solid, with warnings
whose places show where. Code: `core/model-base/src/flex.rs` (the stored
type and the kernel's inputs and results),
`core/model/src/features/flex.rs` (the feature),
`core/model/src/document/flex.rs` (its results and edits),
`core/model-api/src/flex.rs` (commands and queries),
`core/model/src/flex_library.rs` (the library of types),
`geometry/include/mitcad/geometry/flex.hpp` (routing, the solid, end
ports).

### The Flex feature: flex

```json
{"type": "flex",
 "item": {"name": "Hose 10", "section": {"type": "round", "diameter": 10},
          "wall": 1.5, "bend_radius": 30},
 "nodes": [
   {"id": "n1", "at": [0, 0, 40], "port": {"body": "F2.b0", "face": "F2:end"}},
   {"id": "n2", "at": [30, 10, 20], "on": {"body": "F3.b0", "face": "F3:top"}},
   {"id": "n3", "at": [60, 10, 5], "on": {"body": "F3.b0", "face": "F3:side1"}, "twist": 0},
   {"id": "n4", "at": [90, 40, 0]}]}
```

- `item`: the item itself, a copy of a [Flex type](#flex-types) or one
  written here; the design keeps it whole, so it opens the same without
  the library:
  - `name`;
  - `section`: `{"type": "round", "diameter": d}`, `{"type":
    "rectangular", "width": w, "height": h, "corner_radius": r}`
    (`corner_radius` 0 when left out, at most half the smaller side) or
    `{"type": "outline", "loops": [[<segment>, …], …]}`: closed loops of
    curves in section coordinates (millimetres; the first loop the
    outside, the others holes; segments as a sketch profile's: `line`,
    `arc`, `circle`, `ellipse`, `ellipse_arc`, `bspline`). **Section
    coordinates:** the origin is on the route, `x` is the section's width
    (it lies along the surface the item rests on), `y` its height, away
    from that surface; the route's direction is `x × y`. A rectangle is
    centred on the route; an outline lies where it is drawn, and rests on
    the surface with its lowest point (its least `y`);
  - `wall`: makes a round or a rectangular section hollow, the wall
    inside the section; less than half the diameter or half the smaller
    side. An outline is hollow by its own inner loops, and takes no
    `wall`;
  - `bend_radius`: the smallest radius of the route's centre line. One
    value for a round section. For another section it is the radius of
    bending over its flat side (about the section's `x`), and
    `bend_radius_edge` the radius of bending over its edge (about its
    `y`); either left out (or `null`) says the item does not bend that
    way. A round section must have a `bend_radius`;
  - `max_twist`: the most the section may turn about the route, radians
    per millimetre of length (a non-round section only; left out: no
    limit);
  - `appearance`, `material`: ids of an appearance and of a material:
    the design's own or built-in ones. The item's body gets them when
    the item is made, and again when an edit changes what the item
    names (a look set on the body by hand stays through the item's
    other edits); a material brings its own appearance unless the item
    names one. Left out, or an id the design does not have: the
    component's defaults;
  - `mass_per_length`: grams per metre (reported with the length; the
    hanging slack's shape does not depend on it);
  - `origin`: `{"library": "built_in" | "user" | "project", "id": …,
    "version": n}` where the copy came from; left out for an item
    written in the design.
- `profile`: `{"sketch": "F4", "region": "r{…}"}`, a closed region of a
  sketch before the feature as the section instead of the item's
  `section`, followed when the sketch changes. The sketch's own
  coordinates are the section coordinates above (its origin on the
  route, its y axis away from the surface); where the sketch lies in the
  model does not matter. Saved as a type, its loops become an `outline`.
- `bend_radius`, `bend_radius_edge`: this item's own bend radii in place
  of its type's ([values](core.md#values): a number, a parameter's name
  or an expression; slots `bend_radius`, `bend_radius_edge`).
- `fixed_length`: a value (slot `fixed_length`): the item is that long.
  Longer than the route (by more than 0.01 mm), with a [direction of
  gravity](#gravity) in the design, its slack hangs that way ([Hanging
  slack](#hanging-slack)); without one the route is not changed and the
  `flex` query reports `slack`, the fixed length less the routed one.
  Shorter than the route (by more than 0.01 mm), the item warns
  `too_short`.
- `length`: the item's own reference parameter (slot `length`), which
  every evaluation sets to the route's length: a driven parameter
  (`kind` `reference`, comment `Flex1 length (driven)`) that expressions
  and later features use, and that nothing sets. Left out of a
  definition, the item keeps the one it has or gets a new one with the
  next free name; the `flex` query names it (`length_parameter`). A
  parameter that is not the item's own is refused.
- `nodes`: two or more, in order from the item's start to its end. Each:
  - `id`: `n<k>` (`n` and a number), unique in the item; the commands
    make them;
  - `at`: `[x, y, z]` in the feature's component. For a free node (no
    `on`, no `port`) it is the node's place. For an attached one it is
    where the node was last put: the node is the point of what it is
    attached to nearest to `at`, so it slides on its face or along its
    edge; and it is where the node stays when what it was attached to is
    gone. The model keeps it up to date: after every evaluation that
    finds the node on what it is attached to, `at` is where the node is
    then (also when its face or its pipe moved it), so a node whose
    attachment is lost later stays where it last was;
  - `on`: what the node is attached to, a
    [reference](core.md#references-to-geometry): a face of a body
    (`{"body", "face"}`: the node lies on the face and the item rests on
    it there), an edge (`{"body", "edge"}`: the nearest point of the
    edge), a vertex, a sketch point, a construction point, a joint origin
    or a derived part's mount frame (its origin) or the origin (that
    point);
  - `port`: the cap face of a Pipe or of another Flex item
    (`{"body", "face"}` with a face `F5:start` or `F5:end`, an
    [end port](#end-ports)), only at the first or the last node: the item
    begins at the middle of the cap, leaves along the cap's outward
    normal, takes the port's section orientation there, and follows when
    the pipe changes. A node has `on` or `port`, not both;
  - `twist`: radians the section is turned about the route at the node,
    right hand about the route's direction, beyond what the route gives
    it (0 when left out; a half turn of a flat cable is `pi`).
- `links`, `datum_links`: the occurrence links of bodies and of
  construction features, sketches or derived parts (by their mount frames,
  `{"mount": "F7:mount(end_b)"}`) of other components that nodes are
  attached to, as a construction plane's (a body's or a feature's uid to
  `{"source", "target"}` paths). A caller need not write them: a node's
  `on` or `port` may say where the geometry was picked, with
  `occurrence` (the occurrence path to its component) and `context`
  (optional: the path the item's component is seen at), as
  `sketch.project` takes them ([Geometry of other
  components](sketch-projections.md#geometry-of-other-components));
  `add_feature`, `edit_feature`, their previews and the node commands
  turn those into the links, and the stored reference is the plain one.
  The `flex.*` commands drop a link that no node uses.

The feature makes one new body in its component, and nothing else: it
joins and cuts no body.

- **Routing.** Between two neighbouring nodes that lie on faces of
  bodies that touch (or of one body) the route runs along the surfaces,
  held off them by the distance from the route to the section's resting
  side (a round section's radius, half a rectangle's height, an
  outline's lowest point), crossing from face to face; over a sharp edge
  it rounds with the bend radius and leaves the surface for that
  stretch. Any other stretch is a smooth curve through the air around
  the bodies in its way. Every solid of the design at the feature's
  point of the timeline is an obstacle: the bodies of the feature's
  component, and the bodies of every other component at each place its
  occurrences put it (moved into the feature's component as its first
  occurrence places that), other Flex items among them; the item's own
  earlier run is one too. Shown or hidden makes no difference: the route
  is the same whatever is on display. Items may touch.
- **Orientation.** On a surface the section's resting side (`-y`) stays
  against the surface. Through the air the section goes from the
  orientation at one end of the stretch to that at the other with the
  least twist. A node's `twist` turns it there. At a port the
  orientation is the port's.
- **Faces** of the body: `start` and `end` (the caps, each an
  [end port](#end-ports)), `side0` for a round section and `inner0` for
  its bore; for a rectangle `side0` (the resting side) to `side3`
  counter-clockwise about the route's direction, `corner0` to `corner3`
  after each when the corners are rounded, and `inner<i>` likewise for
  the bore; for an outline `side<i>` in the order of its outer loop's
  segments and `inner<i>` in the order of the inner loops' segments.
- **Refused** (the feature fails, or the command is refused): fewer than
  two nodes; a node id that is not `n<number>`, or used twice; a node's
  place or twist that is not a finite number; a node with both `on` and
  `port`; a `port` at a node that is not the first or the last, or on a
  face that is not a cap of a Pipe or a Flex item before the feature; a
  section size, wall, bend radius, twist limit or mass per length that
  is not greater than zero; a negative corner radius, or one more than
  half the smaller side; an outline with no curves, or with a `wall`; a
  wall that fills the section; a round section without a bend radius; an
  item whose nodes are all at one point.

#### Hanging slack

With a `fixed_length` longer than the route and a direction of gravity
in the design, the slack hangs: it is shared among the stretches between
two neighbouring nodes that run mostly through the air, by their
lengths, and each such stretch passes through points of a curve that
hangs from its two nodes toward gravity (in the plane of the stretch's
chord and gravity, its sag along the part of gravity square to the
chord): a parabola while its bottom bends no tighter than the bend
radius, else straight sides into an arc of the bend radius. A point of
the curve whose way down meets a body rests on it, the section's reach
above it. The route is then made through those points (by the same
router: around bodies, within the bend radius), and again, up to three
times, asking for what it lacked of the fixed length, until it is within
0.1 % of it (at least 0.01 mm) or stops growing (the slack lies on what
is below; `slack` then says how much is left). Stretches on faces do not
hang. The direction is the design's in the feature's component's
coordinates; the item is evaluated again when it changes.

### Flex warnings, not failures

A route that is not clean does not fail the feature: the item is made on
the best route found, and the feature carries warnings (level
`warning`, [Notices](core.md#notices)) whose `places` are points and
boxes along the route where the trouble is; the application paints them
while the pointer is over the message. The messages are plain words,
without names, ids or coordinates:

| `kind` | Message |
|---|---|
| `passes_through` | `the item passes through a body` |
| `bend_too_tight` | `the item bends more tightly than its bend radius allows` |
| `edge_bend_too_tight` | `the item bends over its edge more tightly than its type allows` (a section that is not round; `bend_too_tight` is then its bends over the flat side) |
| `twist_over_limit` | `the item twists more than its type allows` |
| `no_clean_route` | `no route was found that passes through nothing within the bend radius; the item is drawn on the nearest one` |
| `face_lost` | `a face a node was on no longer exists; the node stays where it was` |
| `reference_lost` | `what a node was attached to no longer exists; the node stays where it was` |
| `port_lost` | `the end the item was attached to no longer exists; the node stays where it was` |
| `too_short` | `the item's fixed length is too short to reach between its ends` (places: the route's two ends; the route is the shortest one) |

A lost node keeps its last place (`at`) as a free node until it is
attached again (`flex.attach_node`). The `flex` query's `problems` give
agents the detail the messages leave out: each problem's `kind`, the
stretch of the route (`from` and `to`, millimetres along it), the node
(`node`) and what it was attached to (`was`) for a lost one, the body it
passes through (`body`), and its `places`.

Only what leaves no item at all is an error: a definition refused as
above, or a solid the kernel cannot build along the route; the route and
its nodes are then still given by the `flex` query, so the nodes can be
moved.

### Flex commands and queries

The item is made with `add_feature` and a `flex` definition, and may be
changed whole with `edit_feature`; both have their preview
([Preview](core.md#preview)), which the `flex` query reads with
`"preview": true` for the route under the pointer. For pointer moves and
node drags the previewed definition carries `"route_only": true`: the
nodes are placed and the route is worked out (by the same router, with
what it keeps between calls), and no solid is built, so the preview has
no body and costs the route alone. That route is a quicker, rougher
one: its points at the coarser steps only, with fewer of the passes that
bend it within its limits (the item, and its preview without
`route_only`, take the full route). The `flex` query's `preview` then
gives the nodes, the polyline, the frames, the length and the problems
with their places. `route_only` in a command that is not a preview is
refused (`route_only is for a previewed flex item: preview the command,
or leave it out`).

The `flex.*` node and item commands change one thing each, as one undo
step (`Edit Flex1`), and answer with the item as the change leaves it:
`flex` (its uid), `node` (the node made or changed: given by
`flex.add_node`, `flex.move_node`, `flex.attach_node` and
`flex.set_twist`), `nodes` (the ids in order), `length` and `warnings`.

| Command | Fields | Result |
|---|---|---|
| `flex.add_node` | `flex` (the feature's uid), `at` [x, y, z], `on` or `port` (optional, as a node's; with `occurrence` and `context` for geometry of another component), `twist` (optional, default 0), `place`: `"end"` (default: after the last node, the item grows), `"start"` (before the first) or `{"after": "n2"}` (between that node and the next) | `node` the new id |
| `flex.move_node` | `flex`, `node`, `at` [x, y, z] | the node put there: a free node at the point, an attached one at the point of its face, edge or point nearest to it (its attachment stays) |
| `flex.attach_node` | `flex`, `node`, exactly one of `on` (a reference), `port` (a cap face) or `"free": true` (with `occurrence` and `context` for geometry of another component); `at` (optional: where on the new face or edge; left out, where the node is at present) | the node attached to that instead, or free in space where it is; refused with none or more than one of `on`, `port` and `free` (`flex.attach_node takes one of on, port and free`) |
| `flex.delete_node` | `flex`, `node` | the route goes straight from the node before to the node after; refused when two nodes would not be left (`the item needs at least two nodes; delete the item instead`); no `node` in the answer |
| `flex.set_twist` | `flex`, `node`, `twist` (radians, a finite number) | |
| `flex.set_item` | `flex`, and what changes: `item` (the whole item, as in the definition) or `type` (the id of a [Flex type](#flex-types), copied into the item with its `origin`: a built-in one, or with `library` (`user`, `project`; `project` then the project's folder) one of that library; not both, `flex.set_item takes the item or a type's id, not both`), `profile` (`null`: the item's own section again), `bend_radius`, `bend_radius_edge`, `fixed_length` (values; `null` takes one away, left out leaves it) | no `node` in the answer. MCP refuses the `library` form (it reads a library's folder): a built-in type by its id, or the item written whole |

A node id or a feature that does not exist, or a feature that is not a
Flex item, is refused in plain words (`the item has no node n9`,
`feature F9 does not exist`); nothing changes then. An agent takes a
built-in type by its id, `{"cmd": "flex.set_item", "flex": "F7", "type":
"hose-10"}`, or writes the item whole.

| Query | Fields | Result |
|---|---|---|
| `flex` | `uid` (needed unless `preview`); `preview` (default false: true reads the previewed definition's evaluation instead, the uid left out for a previewed `add_feature`; refused when no flex item is being previewed); `frames` (default false) | [The flex query's answer](#the-flex-querys-answer) |
| `flex_items` | | every Flex item before the timeline marker, in timeline order: `{"uid", "name", "item" (its name), "type" (its origin's id, when it has one), "body", "length", "length_parameter" (the name of the parameter that holds it), "mass" (grams, when the item has a mass per length: the length in metres times the grams per metre), "warnings" (how many)}`; the rows of a cut list. The `parts_list` query's row of an item's body has the item's name as its `designation`, and `flex` (the item's uid), `length` and `flex_type` (its origin's id) beside it; the body's computed properties have its `Length` |
| `end_ports` | `feature` (optional: only that Pipe's or Flex item's), `body` (optional: only the ports of that body, the one under the pointer; only its faces are looked at), `occurrence` (optional: the path the ports' component was picked at, as a node's `on`), `context` (optional, with `occurrence`: the path `component` is seen at; its first when left out), `component` (optional, with `occurrence`: the component of the item that will use the ports, uid or name; the active one when left out) | [End ports](#end-ports) |

#### The flex query's answer

Lengths in millimetres, points in the feature's component:

```json
{"uid": "F7", "name": "Flex1", "status": "ok",
 "item": {"name": "Hose 10", "section": {"type": "round", "diameter": 10}, "wall": 1.5, "bend_radius": 30},
 "bend_radius": 30, "bend_radius_edge": null,
 "length": 143.2, "length_parameter": "d7", "fixed_length": null, "slack": null,
 "nodes": [{"id": "n1", "point": [0, 0, 40], "normal": null, "along": 0,
            "support": "port", "ref": {"body": "F2.b0", "face": "F2:end"},
            "lost": false, "twist": 0}, …],
 "smallest_bend": {"radius": 31.4, "along": 62.0, "point": [58, 10, 9]}, "smallest_bend_edge": null,
 "polyline": [[0, 0, 40], …],
 "frames": [{"along": 0, "point": […], "tangent": […], "normal": […]}, …],
 "runs": [{"from": 21.5, "to": 58.0, "body": "F3.b0", "face": "F3:top"}, …],
 "problems": [{"kind": "bend_too_tight", "message": "the item bends more tightly than its bend radius allows",
               "from": 60.1, "to": 66.4, "places": [{"kind": "point", "at": […]}]}]}
```

- `status`: as a feature has it (`ok`, `error` with the `error` when no
  item was made, `suppressed`, `rolled_back`), or `preview` for the
  previewed definition; the fields below are given whenever the nodes
  were placed, the route's when a route was found. The previewed one has
  no `uid`, `name` or `item`, and its nodes no `ref` or `twist`: the
  caller holds that definition.
- `nodes`: each node where it is (`point`), the surface's outward normal
  there for a node on a face (`normal`), its length along the route
  (`along`), its `support` (`free`, `face`, `edge`, `point` or `port`),
  its reference as stored (`ref`), whether what it was attached to is
  gone (`lost`) and its `twist`. The in-view handles are drawn at
  `point`.
- `polyline`: the route's centre line as points, close enough to draw;
  `frames` (only when asked for) the samples behind it: the unit
  `tangent` and the section's `y` direction (`normal`) at each.
- `runs`: the stretches that lie on a face, for agents.
- `bend_radius`, `bend_radius_edge`: the radii the route was held to
  (the item's own or its type's); `slack`: with a `fixed_length`, that
  length less the routed one (negative: too short).
- `smallest_bend`: the route's tightest bend, to show beside the radius
  it may not go below (`bend_radius`): the `radius` of the circle through
  three neighbouring samples that is the smallest, where it is
  (`along`, `point`); `null` for a straight route. Of a section that is
  not round its bends over the flat side alone (about the section's `x`:
  the circle's radius over its share along the sample's `normal`), and
  `smallest_bend_edge` its bends over the edge (about `y`), beside
  `bend_radius_edge` (`null` for a round section or a route that does
  not bend that way). Estimates as close as the samples are; whether the
  route is too tight is the `bend_too_tight` and `edge_bend_too_tight`
  problems' to say.

#### Flex items through the design's changes

A node on another component's geometry follows when its occurrence
moves, and its links follow when features or components are moved,
copied (Paste New), reparented or saved as a design of their own (nodes
on geometry left outside become free nodes where they are). Reorient
Design turns the nodes' places. An item before the timeline marker's
position that is rolled back keeps its definition; the `flex` query then
gives `status` `rolled_back` without a route.

### End ports

The ends of a Pipe and of a Flex item are **end ports**: where another
item begins or ends. A port is the feature's cap face (`F5:start`,
`F5:end`) in the body that holds it (the pipe's own, or the body it was
joined to). The `end_ports` query lists them:

```json
[{"feature": "F5", "name": "Pipe1", "kind": "pipe", "end": "end",
  "ref": {"body": "F5.b0", "face": "F5:end"},
  "position": [40, 0, 0], "direction": [1, 0, 0], "x_axis": [0, 1, 0],
  "size": [8, 8]}, …]
```

`ref` is what a node's `port` stores. `position` is the middle of the
cap (of its outer boundary, so also of a hollow one), `direction` the
cap's outward normal: an item that begins there leaves along it.
`x_axis` is the section's orientation: the direction of the cap's width,
square to `direction` (for a round cap any such direction, the same on
every evaluation), and `size` the cap's extent along `x_axis` and across
it. `kind` is `pipe` or `flex`. A cap that a later feature removed (a
pipe joined end to end with another body) is not listed.

The points and directions are in the coordinates of the component the
port's body is in. With `occurrence` (the path its component was picked
at) they are the ports of that component, in the coordinates of
`component` (the item's): where the item's node will be. The `ref` is
the same either way; the node's `port` takes it with the same
`occurrence` and `context`.

### Flex types

A Flex type is an `item` as above, kept apart from any design, with an
id and a version. The `flex_types` query lists them, `{"types": [{"id",
"library", "built_in", "version", …the item's fields}], "problems":
[…]}` (`problems`: the files that could not be read): the built-in ones
(`library` `built_in`: round wires, cables and hoses of common sizes,
flat cables, strips), then the user's own (`user`) and the project's
(`project`, given the project's folder as `project`), each library's by
name. The user's and the project's live beside the materials of those
libraries ([Print profiles](printing.md#print-profiles), *Items where
they live*), one file for a type: `flex-types/<id>.json` in the
library's folder, `{"format": "mitcad-flex-type", "version": n, "type":
{…the item}}`. An item taken from a type is a copy with its `origin` (the
library, the id and the version copied); a later change of the type does
not change the design.

The built-in types, by id: `wire-1`, `wire-1-5`, `wire-2`, `wire-3`,
`wire-4` (single wires by their outer diameter), `cable-5`, `cable-6`,
`cable-8`, `cable-10`, `cable-12` (sheathed cables), `hose-4`, `hose-6`,
`hose-8`, `hose-10`, `hose-12`, `hose-16`, `hose-19`, `hose-25` (hollow,
by their outer diameter), `flat-cable-12`, `flat-cable-25`, `strip-10`
and `strip-10x5` (rectangular, bent over the flat side only). They are
generic: a kind and a size, with a bend radius and a mass per length
that are plausible for it; a design that needs a certain product's
values sets them in its item or saves a type of its own.

| Query | Fields | Result |
|---|---|---|
| `flex_types` | `text` (optional: only the types whose name or id holds every word), `project` (optional: the project's folder, for the project's types) | `types` and `problems`, as above |

| Command | Fields | Result |
|---|---|---|
| `flex.save_type` | `library` (`user`, the default, or `project`), `project` (the project's folder, for its library), `id` (optional: the next free one from the name; lower-case letters, digits and hyphens), the type's fields (`name`, `section`, `wall`, `bend_radius`, `bend_radius_edge`, `max_twist`, `appearance`, `material`, `mass_per_length`) or `flex` (a Flex item of the design whose item is saved: its `profile` as an `outline`, its own bend radii as the type's; fields given beside it change the copy saved) | `id`, `library`, `version` (1), `path` (the file) |
| `flex.edit_type` | `library`, `project`, `id`, and the fields that change (`null` takes away one that a type may leave out) | `id`, `library`, `version` (one more when something changed), `path`; a built-in type is refused |
| `flex.delete_type` | `library`, `project`, `id` | `id`, `library`, `version`, `path`; a built-in type is refused; designs keep their copies |

Each is one undo step of the design (`Save Flex Type …`, `Edit Flex Type
…`, `Delete Flex Type …`) that puts the file back as it was, as a
library's material does; the design itself does not change. They and
the `flex_types` query read and write files (class file IO), so external
clients (MCP) do not have them; `flex.set_item` with `library` likewise.

### The Flex kernel

`core/model` reaches the geometry through three methods of the `Kernel`
trait, each `Unsupported` by default (`core/model-base/src/kernel.rs`,
"Flex"; the mock kernel has stand-ins for the model's tests):

- `flex_route` (`FlexRouteSpec` to `FlexRoute`): the obstacles, the
  nodes in order (each with its point, the face it lies on and the
  normal there, a port's direction and orientation, its twist), the
  section's reaches and the bend radii in; the route's curve, its
  samples (point, tangent, the section's `y` direction, the face under
  it) and its problems out. It never fails for a route that is not
  clean: it gives the best one with its problems.
- `flex_solid` (`FlexSolidSpec`): the solid of a section that is not
  round along the route, turned as the samples say. A round section is
  built by `pipe` (a circular section, rounded corners), hollow by its
  `thickness`.
- `end_port`: the position, direction, orientation and size of a cap
  face of a Pipe's or a Flex item's body.

Tests: `core/model/src/features/flex.rs` (the definition and its node
edits), `core/model-tests/features-flex/src/flex_tests.rs` (create, add,
move, attach and delete a node, twist, the item, a port, warnings that
are not failures, a lost face; mock kernel).

## Gravity

The design's direction of gravity. It is for flexible items only: a Flex
item's fixed length hangs its slack toward it ([Hanging
slack](#hanging-slack)), and a Flex item can be let hang ([Hanging
cables](#hanging-cables)). Code: `core/model/src/gravity.rs` (the stored
direction, the hanging slack's curve),
`core/model/src/document/gravity.rs`, `core/model-api/src/gravity.rs`.
Tests: `core/model-tests/features-flex/src/gravity_tests.rs`.

### The direction of gravity

Stored in the design file (`gravity`, left out without one) and undone
as any change: a unit vector in the design's coordinates and what it was
taken from.

```json
{"gravity": {"direction": [0, 0, -1],
             "source": {"geometry": {"body": "F1.b0", "face": "F1:top"}, "occurrence": "O1",
                        "reverse": false}}}
```

- From a planar face or a plane (an origin plane, a construction plane,
  a fixed plane) gravity pulls against its normal; from an axis (an
  origin axis, a construction axis, a straight edge, a sketch line, a
  fixed axis) along it; `reverse` the other way. A face of another
  component is picked where an occurrence shows it (`occurrence`, its
  path from the root), as a joint origin is.
- Recompute reads the vector only: what it was taken from may change
  later without the design changing; the `gravity` query says what that
  gives at the marker (`source_direction`), and `gravity.set` with it
  again takes it.

### Gravity commands and query

| Command | Fields | Result |
|---|---|---|
| `gravity.set` | `direction` [x, y, z] (any length, finite and not zero), or `geometry` (a [reference](core.md#references-to-geometry): a planar face, a plane or an axis) with `occurrence` (optional, the path it was picked at, from the root) and `reverse` (default false) | the `gravity` query's answer; undo step `Set Gravity`. Refused: both or neither of `direction` and `geometry` (`gravity.set takes a direction or a geometry`), `occurrence` or `reverse` with a `direction` (`occurrence and reverse go with a geometry, not a direction`), a zero or not finite vector (`the direction of gravity must be a finite vector that is not zero`) |
| `gravity.clear` | | the same; undo step `Clear Gravity` |

| Query | Fields | Result |
|---|---|---|
| `gravity` | | `direction` (null without one), `source` (null for a direction given as a vector), `source_direction` (what the source gives at the marker; null without a source or when it cannot be resolved there), `hanging` (the uid of the Flex item that hangs, null when none does) |

```json
{"cmd": "gravity.set", "direction": [0, 0, -1]}
{"cmd": "gravity.set", "geometry": "xy", "reverse": true}
```

The app sets and clears the direction in the Let It Hang panel
(`app/COMMANDS.md`, "Hanging cables"); there is no tool of its own.

A Flex item that hangs while the direction changes (the Let It Hang
panel's Direction From) goes on hanging and settles again toward the new
direction, among the bodies as they are after the change;
`gravity.clear` leaves no direction, so it is let go (put back as it
was). The change is an undo step of its own all the same; undoing it, as
any other change of the design, ends the hanging ([The hanging
session](#the-hanging-session)).

## Hanging cables

With a direction of gravity in the design, a Flex item can be let hang:
it becomes a hose that falls toward gravity, lies limp on what is below
it, wraps round curved faces and edges and never passes through a body;
it can be grabbed by any point and dragged, and settles again when it is
let go; then it is locked where it rests, an ordinary Flex item again.
Code: `core/model/src/document/flex_hang.rs` (the session),
`core/model-api/src/flex_hang.rs` (the commands' fields and answers),
`core/model-base/src/flex_drape.rs` (the kernel's inputs and results),
`geometry/include/mitcad/geometry/flex_drape.hpp` (the chain and its
nodes). Tests: `geometry/tests/test_flex_drape.cpp` (the chain over a
cylinder, hanging from one end, a pinned middle, stiff and limp, a swing
that settles within seconds and its rest, the nodes of a drape, the work
of a step in proportion to the time it simulates),
`core/model-tests/features-flex/src/flex_hang_tests.rs` (the commands,
with the mock kernel's stand-in of the chain).

### How a hanging cable moves

- **The chain.** Its centre line as points at even steps (a segment is
  twice the section's resting distance, at most half its bend radius,
  and there are at most 400 of them), as long as the item's route when
  it is let hang. The length stays as it is unless `flex.hang_set` sets
  it.
- **Pins.** Each node is a point of the chain (its ends the chain's
  ends). By default (`flex.hang` without `pins`) both ends are pinned,
  and so is every node attached to a face, an edge, a point or a port (a
  clip: it stays attached to what it is attached to; one whose
  attachment is lost stays where it was); only the nodes placed freely
  in space are let go. Given `pins` replace the default; any node can be
  pinned or let go (an end hangs free) with `flex.hang_set`. An end
  pinned on a port also holds the next point, so the item leaves along
  the port. Every other point is free.
- **How it hangs.** Position-based dynamics: each step moves the free
  points by their velocities and gravity (9810 mm/s²: it moves as it
  would) in substeps of 1/360 s: a step simulates as many as its
  `seconds` hold (12 for 1/30 s, 6 for 1/60 s) and carries what is left
  of a substep over to the next step, so that its work is in proportion
  to the time it simulates however often it is asked. Each substep holds
  three times the segments' lengths and each point's reach from the
  nearest pinned point on either side (it does not stretch) and its
  bending (as stiff as the bend radius says: the length over which its
  own weight bends it as much as its stiffness holds it straight is
  twice the bend radius, so a thick hose bends more gently than a thin
  wire); then, once, the obstacles (its points and segments' middles
  kept the section's resting distance off them, sliding with friction
  0.5; a point asks the obstacles again only once it may have come that
  near them after it last asked: what it finds clear within four resting
  distances it need not ask again until it has moved that far); then
  three times its bend radius (never tighter) and lengths; then its own
  run (twice the resting distance apart) and its pins. A point moves at
  most half the resting distance per substep. A flat section's flat side
  lies against what it lies on (its `normals` there are the surface's).
- **Damping.** It settles as a real hose does, with a slight swing: the
  air holds every point back, as strongly as the session's `damping`
  says (0 to 1, 0.5 by default; given with `flex.hang`, changed with
  `flex.hang_set`, for a panel to set): its velocity falls by
  e^-(damping × 12) each second while it swings, and by up to
  e^-(damping × 48) as the whole chain slows below 30 times its rest
  speed (below) while nothing holds it, so that its last small swings
  die out (the default: 6 per second, a slight overshoot; it rests
  within about two seconds). 0 is no air at all: it swings on. Besides,
  whatever the damping, the item's own material damps its short wiggles
  (the rate of each joint's change of bend, by e^-60 a second; nothing
  of the chain's swing as a whole), and a push off an obstacle gives it
  no speed away from it (it does not bounce). The bending's constraint
  is the joint's vector x0 + x2 - 2 x1 with a vector of multipliers, so
  that a nearly straight joint puts no energy into the chain.
- **The obstacles.** Every body of the design at the marker where its
  occurrences place it, in the item's component's coordinates (hidden
  ones too), but the item's own, those of features after it (the
  bodies its route passes round) and a
  [reference wing](solid-features.md#wing-structure-ribs-and-spars):
  the cable hangs between its ribs. A step gives the kernel only those
  whose boxes come within the item's reach of every pinned point (its
  length, or the chain's pulled length when that is longer, 2 % more,
  and twice its resting distance; a grabbed point is no pin), all of
  them while none is pinned: the chain cannot come nearer the others.
  A body a step has had stays when fewer would do (a pin set again, a
  grab let go), so that the set is not meshed again.
  They are meshed as the router meshes them but coarser for a thicker
  item (a deflection of a twentieth of its resting distance, 0.1 to
  0.5 mm).
- **Rest.** The chain rests once none of its points has moved faster
  than 0.5 % of its length per second (at least 0.5 mm/s; its mean speed
  over each frame of 1/30 s, so that a tremble within a frame is no
  motion) for 0.3 s; its velocities are then zero. The time it has been
  still carries over from step to step until something moves it. A step
  while it rests and nothing holds it simulates nothing; a grab, a pin
  set or let go and a new length wake it (a new damping alone does not),
  and so does a new direction of gravity ([The hanging
  session](#the-hanging-session)).

### The hanging session

Runtime state of the document, as a preview is: the design does not
change until the lock, and any change of it (an edit, an undo, another
item let hang) ends the session, but `gravity.set`: with a new direction
the item goes on hanging, awake, its gravity the new one and its
obstacles the bodies as they are after the change
(`Document::hang_follow_gravity`), so that a panel can turn gravity
while the item hangs; `gravity.clear` lets it go. No simulation ever
runs in a recompute. `flex.hang_step`, `flex.hang_set` and
`flex.hang_cancel` change only the session: they run without a design
change's work (no undo step, no policy, failures or warnings before and
after, no comments' places, no `recomputed` or `error` in their
answers), so that a step can run many times a second. With no item
hanging, `flex.hang_step`, `flex.hang_set` and `flex.hang_lock` are
refused (`no flex item hangs`; `flex.hang_cancel` answers `cancelled`
false); the first of them after a change of the design that ended the
session is refused with `the design changed since the item was let hang;
let it hang again`.

### Hanging cable commands and query

| Command | Fields | Result |
|---|---|---|
| `flex.hang` | `flex` (the item's uid), `pins` (optional: the ids of the nodes that stay where they are; when left out, both ends and every node attached to a face, an edge, a point or a port: *Pins* in [How a hanging cable moves](#how-a-hanging-cable-moves)), `damping` (optional: 0 to 1, 0.5 when left out; *Damping* there) | the hanging item (below); an item that hung before is put back first. Refused without a direction of gravity (`set the direction of gravity first`), for a feature that is not a Flex item, an item not made (`the item has not been made; it can hang once it has a route`) or without a route (`the item has no route to hang from`), a section with no thickness, a pin that is no node of the item (`the item has no node n9`) and a damping outside 0 to 1 |
| `flex.hang_step` | `seconds` (default 1/30, more than 0 and at most 10), `grab` (optional: `{"point": [x, y, z], "target": [x, y, z]}`, the point of the chain where the pointer took it and where the pointer is, finite numbers) | the hanging item after the step. With `grab`, the chain's point nearest to `point` at the first step that has one is pulled to `target` (no faster than half the resting distance per substep, and not into a body) at this step and every step after that has a `grab`, whatever its `point`; a step without one lets it go. A pinned point that is dragged stays pinned where it is left |
| `flex.hang_set` | `restart` (true: let hang again from its route), `pins` (the ids of the nodes pinned; the others let go), `length` (the item's length, mm, greater than zero), `damping` (0 to 1), one or more of them | the hanging item: `restart` puts the chain back along the route it was let hang from, still, each node where it was there, before the others given; its pins, length and damping stay (the panel's Drop Again); a new length spreads the chain evenly along where it is, its pinned points where they are; a new damping holds it back from the next step on. Refused with none of them (`flex.hang_set takes a restart, pins, a length, a damping or more of them`), for a damping outside 0 to 1 (`the damping must be from 0 to 1, got 1.5`) and for a length not greater than zero |
| `flex.hang_lock` | | as the `flex.*` commands (`flex`, `nodes`, `length`, `warnings`) and `deviation` (mm: the farthest the chain is from the route through the nodes); one undo step `Edit Flex1`. Refused (the item still hangs) when the kept nodes are not a valid item or the item is not made whole along them ([Locking a hanging cable](#locking-a-hanging-cable)) |
| `flex.hang_cancel` | | `cancelled`: whether an item hung; the item is put back as it was and the design is not changed |

| Query | Fields | Result |
|---|---|---|
| `flex_hang` | | the hanging item (below), null when none hangs |

```json
{"cmd": "flex.hang", "flex": "F7", "pins": ["n1", "n4"], "damping": 0.6}
{"cmd": "flex.hang_step", "grab": {"point": [40, 0, 10], "target": [40, 20, 30]}}
{"cmd": "flex.hang_set", "length": 320}
{"cmd": "flex.hang_set", "restart": true}
```

The hanging item, points in the item's component's coordinates (as the
`flex` query's):

```json
{"flex": "F7", "length": 300, "segment": 10, "at_rest": false, "time": 0.033,
 "taut": false, "grabbed": 150.0, "damping": 0.5,
 "polyline": [[0, 0, 40], …],
 "normals": [[0, 0, 1], …],
 "touching": [false, false, true, …],
 "nodes": [{"id": "n1", "index": 0, "point": [0, 0, 40], "along": 0, "pinned": true,
            "support": "port", "moved": false}, …]}
```

- `polyline`, `normals`: the chain's points and the section's `y` at
  each (its direction and its length along the chain follow from the
  points: nothing is given twice, a step answers many times a second);
  `touching`: whether each point lies on a body.
- `nodes`: the item's nodes as points of the chain (`index`), where they
  are, whether each is pinned, what it was attached to before
  (`support`, as the `flex` query's) and whether it was dragged while
  pinned (`moved`).
- `grabbed`: the length along the chain of the point the pointer holds,
  null when none; `time`: the seconds the step simulated (whole
  substeps); `taut`: the chain is pulled longer than its length between
  its pins (more than 1 %); `damping`: the session's (*Damping* in [How
  a hanging cable moves](#how-a-hanging-cable-moves)).

### Locking a hanging cable

The chain where it is becomes the item's nodes: the pinned nodes as they
were (their attachments kept; one dragged while pinned a free node where
it is), and between them the fewest points of the chain through which
the item's route is the chain's shape: the points where it meets and
leaves a surface (so that a stretch along the surfaces runs between
nodes on faces, and one through the air between others), the points
that hold the chain's polyline within the tolerance, then routed and,
where the chain is farther from the route than the tolerance, the
farthest point of each such stretch added, six times at most. No node is
made where the item cannot lie (in a body, or nearer to one than its
resting distance by more than a twentieth of it, at least 0.1 mm: a
cable that hung down a bore narrower than itself) or where it only
touches a face over its edge (the way from the face to the point more
than 30 degrees off the face's normal): the route finds its own way past
them. No two of these points, nor one of them and a pinned node, lie
nearer along the chain than twice the resting distance or the bend
radius, whichever is longer, so that a point right beside a pinned end,
which lies on what it is attached to, does not make the route turn back
between them. The tolerance is half the section's resting distance (at
least 0.1 mm). A node at a point that lies on a face is on that face
(`on`, at the surface below the centre line; a face of another component
through the occurrence it is placed at); the others are free. Nodes that
were let go are replaced by these. A `fixed_length` the item has becomes
the session's length when that was set (its slack then hangs as
[Hanging slack](#hanging-slack) says; the route through the nodes is
about as long as the chain, so little is left to hang). The item's route
is then worked out from its nodes as any item's (`Kernel::flex_route`).

The lock is refused, the item still hanging, when no route goes through
the nodes, when the item cannot be made along them, when its route turns
back on itself (a step of it more than a right angle from the one
before: no section is swept round that), or when its route is not about
as long as the chain (half of it at most, or longer than half again and
twice the resting distance): never an item kept in part. Its words: `the
shape the item hangs in could not be kept; move it a little and keep it
again`.

### The hanging cable kernel

Two methods, unsupported by default (`core/model-base/src/kernel.rs`,
"Flex drape"): `flex_drape_step` (`DrapeStepSpec`: the obstacles, the
points, their velocities and pins, the segment, the resting distance,
the bend radius, gravity, the seconds, the grab, the time it has been
still and the damping, to `DrapeStep`: the points, velocities, the
section's `y`, what each point lies on, and rest) and `flex_drape_nodes`
(`DrapeNodesSpec`: the chain, what it lies on, the points to keep, the
ends' ports, the item as a route takes it and the tolerance, to
`DrapeNodes`: the points that are nodes and the deviation). The mock
kernel's stand-ins: free points fall 100 mm a second and stop on the top
of a box below them; the nodes are every fourth point and the ends.

## Movement levels of components

How kept changes may move components is limited from two sides: the
design policy's **`movement`** of the component that holds the moved
occurrence ([Design policy](core.md#design-policy)), and the window's
level that the application gives the document. Both take three values,
strictest last:

| Policy `movement` | Window level | What is kept |
|---|---|---|
| `free` (the default) | `full` | every move |
| `joints` | `joints` | moves along joints, assembly constraints and rigid groups |
| `play` | `play` | no move of a component at all |

**The policy's setting.** `movement` is a string beside the nine
booleans (`set_policy`, `create_component`'s `policy`, own presets, a
project's design policy): `{"movement": "joints"}`; `full` is read as
`free`, anything else is refused ("`movement` must be free, joints or
play"). A policy's JSON leaves it out while `free`; the `policy` query
always reports it (`"policy": {"movement": "free", …}`). The built-in
presets do not set it: `preset_name` ignores it (a Hybrid root with
`joints` is still `hybrid`), and `set_policy` with a built-in `preset`
keeps the component's movement; an own preset brings its own. A
project's design policy holds it as the other settings: `within` and
`beyond` order it (`free` allows more than `joints`, `joints` more than
`play`), and an enforced project policy refuses a looser movement for
the root in words ("components in the root moved freely").

**What is refused** (a model check, not a policy violation, so
`new_violations` does not list it):

- with `joints` or `play`: a new Move/Copy (`MoveOccurrence`) or Capture
  Position of a component that was placed before the step, an edit of an
  existing one (its definition or the values of its parameters),
  `set_occurrence_transform` of such a component (one at a time in
  `set_occurrence_transforms`), and a `drag_occurrence` that would write
  the placement of a component that no joint, assembly constraint or
  rigid group holds;
- with `play` also every drag and `drive_joint`, along joints too.

A component placed by the step just before (an insertion or a paste
followed by its placement) is still being placed: its Move or placement
is kept. The poses (`pose_occurrence`, `set_assembly_pose`,
`reset_assembly_pose`, `pose_by_move`, `pose_occurrences`, `undo_pose`,
`redo_pose`) change no design and are never
refused by the movement; the application refuses posing at the `joints`
level itself. Let It Hang writes no placement and is not limited.

The component that holds the moved occurrence decides: a subassembly's
own `joints` limits its components, the root's those placed in the root.
The message says which limit refused, in words: "The design's policy
lets its components move only along their joints, assembly constraints
and rigid groups. Its Movement setting in Design Policy… allows more.",
"The policy of the component that holds it …", or the window's level
("The Mode is Joints: … Choose Full under Mode to move this component
freely."). A drag adds "The drag would move a component that no joint
holds." first. Suspended policies (`policy_suspended`) refuse nothing.

**Existing moves stay.** Moves and Captured Positions that a component
holds while its movement is not `free` are listed by the `policy` query
under `"movement": {"value": "joints", "count": 1, "items": [{"type",
"uid", "name", "component", "component_name", "others"}]}` and counted in
`policies`' violation counts; nothing removes them, and they recompute
unchanged.

**The window's level.** The application gives it with an Internal
command, which an external client cannot send; the query reads it:

| Command | Fields | Result |
|---|---|---|
| `set_movement_level` | `level`: `play`, `joints` or `full` (`free` an alias); another value is refused ("unknown movement level `fast` (play, joints or full)") | the query's answer; no undo step, not saved |

| Query | Fields | Result |
|---|---|---|
| `movement_level` | none | `level` (the window's: `play`, `joints` or `full`; `full` in a new document), `movement` (the root's policy setting), `highest` (the highest level that setting allows) |

```json
{"cmd": "set_movement_level", "level": "joints"}
{"query": "movement_level"}
→ {"level": "joints", "movement": "free", "highest": "full"}
```

The application keeps the level at or below `highest` and a read-only
window at `play`; the model checks only what it is given.

Code: `core/model/src/policy.rs` (`Movement`, `movement_violations`),
`core/model/src/project_policy.rs` (`movement_beyond`, `within`),
`core/model/src/document/movement.rs`, the checks in `check_policy`,
`set_occurrence_transform`, `drive_joint` and `drag_occurrence_toward`;
`core/model-api/src/movement_levels.rs`. Tests:
`movement_levels_5279_tests` (`core/model-tests/joints`, the mock
kernel).

## Joints named after their type

A new Joint is named `Joint<n>` and a new Motion Link `MotionLink<n>`
unless the command asks for a name by type. `add_feature`, `add_joint` and `add_motion_link`
take **`name_by_kind`** (default false): without a `name`, a Joint is
named after its kind and a Motion Link after its coupling, with a number:

| Feature | Type | Word |
|---|---|---|
| Joint | `rigid`, `revolute`, `slider`, `cylindrical`, `pin_slot`, `planar`, `ball` | `Rigid`, `Revolute`, `Slider`, `Cylindrical`, `PinSlot`, `Planar`, `Ball` |
| Motion Link | `gear`, `rack_pinion`, `screw`, `ratio`, `cam` | `Gears`, `RackPinion`, `Screw`, `Ratio`, `Cam` |

The number is counted per word as default names are per type: one more
than the features of that word, the next when a feature has that name
(`Revolute1`, `Revolute2`, then `Rigid1` for a rigid joint). Gear
couplings are `Gears`, since `Gear<n>` is the Gear feature's default
name. A `name` given wins; on other features `name_by_kind` does nothing.

`edit_feature` takes **`follow_kind`** (default false): when the edit
changes a Joint's kind or a Motion Link's coupling and its name is
automatic (`Joint<n>`, `MotionLink<n>`, or the old type's word and a
number), it is renamed after the new type in the edit's undo step (the
step is `Edit Rigid1`). The word is replaced and the number kept when that
name is free (`Revolute1` → `Rigid1`, `Joint3` → `Rigid3`); else the new
word's next name (`Rigid2` while `Rigid1` exists). A name the user gave
(`Hinge`, or a word that is not the old type's) stays; an edit that keeps
the type renames nothing. The preview's `add_feature` and `edit_feature`
take both fields and leave the names as they are.

```json
{"cmd": "add_joint", "kind": "revolute", "a": {"occurrence": "Arm:1", "geometry": "z"},
 "b": {"geometry": "z"}, "name_by_kind": true}
→ {"uid": "F12", "name": "Revolute1", …}
{"cmd": "edit_feature", "uid": "F12", "def": {"type": "joint", "kind": "rigid", …},
 "follow_kind": true}
```

Without the fields every name is as before: the CLI, scripts and saved
designs keep `Joint<n>` and `MotionLink<n>`. The application sends them
from Preferences › Assembly (app/COMMANDS.md, "Joints named after their
type"). A joint BUILD placed a part with keeps BUILD's
name `<part> on <target>`: a new BUILD joint named `Joint<n>` or by its
kind takes it, and a kind edit with `follow_kind` does not rename it.

Code: `core/model/src/document/kind_names.rs` (`kind_word`,
`DocState::kind_default_name`, `DocState::follow_kind_name`,
`Document::kind_name`), `Document::edit_feature_naming`
(`core/model/src/document.rs`), `is_default_joint_name`
(`core/model/src/build/auto_name.rs`). Tests: `kind_names_5485_tests`
(`core/model-tests/joints`), the unit tests of `kind_names.rs` and
`auto_name.rs`.

## Moves from inside a rigid group

A `move_occurrence` with Point to Point's `"origin": "middle"`
starts from the middle of what moves: the box around the
moved occurrences, what is placed in them and every occurrence a rigid
group in effect before the move joins to them ([Rigid
groups](#rigid-groups)). A column of four panels in a rigid group, one of
them picked, moves so that the column's middle reaches the target, for
example a base's top face, whose point is its middle as a joint origin's
Face center. The points of a move also take a straight edge (its middle)
and a planar face (its middle): [A move's points and its
middle](solid-features.md#a-moves-points-and-its-middle).

Constraint and Constraint Set keep their references: a planar face is a
plane and a straight edge an axis there ([Constraint references and
types](#constraint-references-and-types)); a joint origin gives Face center
and Edge midpoint ([Joint origins](#joint-origins)).

## Offsets measured from faces

A joint's X Offset, Y Offset and Offset (`x_offset`, `y_offset`,
`offset`) are plain distances along the joint's axes. Each may instead be
measured between two references: `offset_from` gives, per
offset, a reference `a` on origin A's component and `b` on origin B's,
and the offset's value is then the distance from `b` to `a` along the
joint's axis of that offset. 0 mm keeps a face of each component flush,
and it stays flush when a component's size changes, a parameter or an
edit moving the faces:

```json
{"cmd": "add_joint", "kind": "rigid",
 "a": {"occurrence": "Box:1", "geometry": {"body": "F2.b0", "vertex": "V{…}"},
       "direction": {"geometry": {"body": "F2.b0", "face": "F2:bottom"}}},
 "b": {"occurrence": "Plate:1", "geometry": {"body": "F1.b0", "vertex": "V{…}"},
       "direction": {"geometry": {"body": "F1.b0", "face": "F1:top"}}},
 "x_offset": 0,
 "offset_from": {"x_offset": {"a": {"occurrence": "Box:1", "geometry": {"body": "F2.b0", "face": "F2:side3"}},
                              "b": {"occurrence": "Plate:1", "geometry": {"body": "F1.b0", "face": "F1:side3"}}}}}
```

- **References.** Each of `a` and `b` is an origin as a joint's `a` and
  `b` take it (`occurrence`, `geometry`), on the same occurrence path as
  the origin of its side: a planar face, an origin or construction plane,
  a joint origin, a point (a vertex, a sketch point, a construction point),
  a circle (its centre) or an axis. A face or a plane must be square to the
  offset's axis (its normal along it), an axis across it; a point or a
  circle's centre counts as it is.
- **Solved in closed form.** With `frame_a = frame_b · Rz(angle) ·
  T(shift) · flip` (the free motions at 0) and `p_a`, `p_b` the
  references' points in their components (`L_a`, `L_b` the origins'
  frames there), the plain offset along axis `e` is `value − (flip · L_a⁻¹
  · p_a)·e + (Rz(−angle) · L_b⁻¹ · p_b)·e`. It does not depend on where
  the components are, so a recompute after a size change keeps the
  distance without a solve.
- **Refusals, in words.** `X Offset: the face on Box:1 is not square to
  the joint's X axis` (`edge`, `sketch line`, `plane`, `axis` the same),
  `X Offset: the face on Box:1 is curved: pick a planar face, a point, a
  circle's edge or an axis`, `Y Offset: the reference on side A is on
  another component than origin A: pick it on origin A's component`,
  `… takes no direction and no frame override`, `… is no face, plane,
  point, circle or axis`. A reference Replace Component or a linked file
  found no match for fails the joint: `X Offset: the geometry the offset
  is measured from is gone: …; pick it again in Edit Joint`.
- **Through the design's changes.** The references are carried as the
  origins are: Move Features, Reparent, Replace Component (its slots
  `x_offset_from: a` and so on), a linked design read again and its
  envelope, the design file. A design linked with its components fixed
  takes the plain offsets the joint was placed with.
- **The joints query** lists each offset's `offset_from` (`a` and `b` as
  the sides are listed) and `offsets`: the plain offsets the joint is
  placed with.

### The joint_offset_snaps query

`{"query": "joint_offset_snaps", "a": <origin>, "b": <origin>, "field":
"x_offset", "angle": 0, "flip": false, "from": {"a", "b"}, "component":
"Root"}` gives where a drag of one offset of a joint being made or edited
lies flush: `{"snaps": [{"value", "a", "b"}], "shift"}`. Each snap is the
plain offset (mm) at which a planar face of side A's component square to
the offset's axis lies in the plane of a parallel planar face of side B's
component, with the two faces (`a`, `b`: `occurrence` path and
`geometry`), sorted, each value once; `shift` is what the offset's
reference now (`from`, left out for a plain offset) adds to its value, so
that a panel shows a snap at `value − shift`. `field` is `x_offset`,
`y_offset` or `offset`; `angle` (radians) and `flip` as the joint has
them; `component` where the origins' paths start (the active one when left
out). Errors: `field: … is none of x_offset, y_offset and offset`, `angle
must be finite`, an origin's error prefixed with `a:` or `b:`.

```json
{"query": "joint_offset_snaps", "a": {"occurrence": "Box:1", "geometry": "xy"}, "b": {"occurrence": "Plate:1", "geometry": "xy"}, "field": "x_offset", "angle": 0, "flip": true}
→ {"snaps": [{"value": 40, "a": {"occurrence": "Box:1", "geometry": {"body": "F2.b0", "face": …}},
              "b": {"occurrence": "Plate:1", "geometry": {"body": "F1.b0", "face": …}}}],
   "shift": 0}
```

The Joint panel asks it once per state its handles are made in: a drag of
an offset's arrow snaps to these places within 10 px, and released there
the row takes the two faces as its reference at 0 mm (app/COMMANDS.md,
"Joint: face points, offsets from faces and icon rows"). A row measured
from two planar faces at a distance d other than 0 also snaps at each
`value − shift + d`, where that snap's faces lie d apart measured the same
way, and released there takes them at d (from the same answer, no other
query).

Code: `core/model/src/features/joint.rs` (`OffsetFrom`,
`OffsetReference`, `check_direction`), `core/model/src/joints.rs`
(`plain_offset`, `flush_offsets`, `OffsetGeo`, `apply`),
`core/model/src/document/joints.rs` (`Document::offset_snaps`),
`core/model-api/src/joints.rs` (`OffsetFromInput`,
`JointOffsetSnapsQuery`). Tests:
`core/model-tests/joints/src/offsets_from_faces_5789_tests.rs` (a box
joined corner to corner on a plate lands flush; a circle and an edge's
middle aimed along a face; flush faces kept while the plate grows;
Angle 90°; the refusals; the design file, an edit, a design saved before;
Replace Component, Reparent, a linked design's envelope; a design linked
with its components),
`core/model-tests/joints/src/offset_kept_distance_5927_tests.rs` (a linked
design read again), the UI test ui-joint-face-offsets (tools).

## An occurrence's origin drawn by its eye

Each occurrence's Origin folder in the application's Browser has an eye:
on, the application draws that component's origin (point,
axes and planes) pale where the occurrence places it, whatever component
is active, Root included, so that a component's origin can be seen while
positioning it in an assembly. It is not picked in the view (a click
takes what lies behind it); the folder's rows pick the origin as before.
Display state the design keeps, per occurrence path, off by default; each
change is one undo step that recomputes nothing.

| Command | Fields | Result |
|---|---|---|
| `set_occurrence_origin_visible` | `occurrence` (its path from the root by uids or names, `O1/O4` or `Arm:1/Pin:2`, or its uid or name while it is placed in one place only), `visible` (true or false) | `{}`; one undo step `Show Origin of A:1` (`Hide Origin of A:1`; a path's names joined by `/`), none when it is so already |

```json
{"cmd": "set_occurrence_origin_visible", "occurrence": "O1", "visible": true}
{"cmd": "set_occurrence_origin_visible", "occurrence": "Arm:1/Pin:2", "visible": false}
```

- **Per occurrence path.** A component placed in a subassembly that is
  placed twice has two paths (`O1/O2`, `O3/O2`), each with its eye. An
  occurrence given by its uid or name alone that is placed in more than
  one place is refused (`the occurrence is placed in more than one place:
  give its path from the root`), as one that is not there (`there is no
  such occurrence`); the root is refused too (`the design's own origin
  has the Origin folder's light bulb: give an occurrence`), whose origin
  `set_origin_visible` shows.
- **What else decides.** The model keeps the eye only; the application
  draws the origin while View › Show › Origins shows origins (in the whole
  design and in the occurrences on the path, `set_view_show`), the root's
  Origin folder is shown (`set_origin_visible`), the component's own
  origins are shown (`set_folder_visible`, folder `origins`), the
  occurrence and those above it are shown and Isolate keeps it. While the
  component is the active one its origin is drawn as before, at the
  occurrence where its sketches are shown, whatever its eyes say.
- **The `document` query** gives `display.occurrence_origins`: the paths
  by uids of the occurrences whose eye is on and that are still in the
  design (left out when none). A deleted occurrence's eye
  is left out, and an undo that brings the occurrence back brings it
  back. The eyes stay on their occurrences through Make Unique, Reparent
  Occurrence and the other commands that change the paths to them ([Component
  links in copies and moves](#component-links-in-copies-and-moves)). Saved in the design file under `display.occurrence_origins`; a
  design saved before has none. The application allows the command in a
  read-only document.

Code: `core/model/src/document/occurrence_origins.rs`
(`set_occurrence_origin_visible`, `occurrence_origins_shown`),
`core/model/src/document/display.rs` (`DisplayState::occurrence_origins`),
`core/model-api/src/occurrence_origins.rs`; the application's
`app/browser/ComponentOrigin.cpp` (`drawnByEye`). Tests:
`core/model-tests/api/src/occurrence_origin_eye_6001_tests.rs`,
`app/tests/component_origin.cpp`, the UI test ui-component-origin
(tools).

## Ground first component

Preferences › Design › Ground first component (off by default) grounds the first component of a design, so that it is not
dragged away from the design origin by mistake. Two places use it:

- **A new design** made with it starts with its Component1:1 grounded,
  as its initial state: no undo step, not modified, and still as empty as
  a new design (`has_content` is false, so an import into it asks
  nothing). The presets that start with the root alone
  (Assembly, Component, Drawing Only, an own preset) have nothing to
  ground. The model: `Document::new_design_start(kernel, length, start,
  display, ground_first)` and `file::empty_design_start(length, start,
  display, ground_first)`; the bridge's `new_design_document_with(unit,
  preset, sketch_display, ground_first, material)`; a project's `new_design` with
  `ground_first: true` ([Folders and designs](documents.md#folders-and-designs);
  refused with `text`, and when it is not true or false).
- **Commands**: with `Document::set_ground_first_component(true)`, an
  edit that places a new occurrence in the root while the root held no
  occurrence before it grounds that occurrence (the first, by uid, when
  it places several) in the edit's own undo step: `create_component`
  (New Component, also the Browser's), a feature's New Component
  operation, `insert_component` (a file or a library component), and any
  other edit that places one there. One undo step takes back both. An occurrence
  the edit only moved into the root, one placed beside another occurrence
  of the root or inside another component, and every later one stay as
  they are. `ground_occurrence` frees it as any other.
- **Not the Build tab's commands** (`build_place` and the other `build_…`
  commands, `add_casework`, `add_gear_drive`): they ground what they place
  by their own rule, the flag on or off
  (`Document::with_own_grounding`). The first part placed without
  `at.geometry` is grounded; one on a plane, a point or a face is held by
  its joint and follows it; a timber frame, a casework and a gear drive
  are not grounded.

The flag is runtime context of the document (`ground_first_component`),
never saved or undone, off by default. The application sets it for the
whole process with the bridge's `set_ground_first_component(on)` (at
start and when the preference changes); each document `command` then
takes it, except a file's import (`import_f3d` and the others the memory
guard knows as imports, and `import_file`), which replays the file's
design as it is. Opened designs are not changed by it.

```json
{"cmd": "new_design", "path": "Bracket.mitcad", "units": "mm", "ground_first": true}
```

A move of the grounded occurrence is refused as for any grounded one
(`Component1:1 is grounded`).

Code: `core/model/src/document/policy.rs` (`DocState::new_design_start`,
`DocState::ground_first_placed`, `Document::set_ground_first_component`,
`Document::with_own_grounding`), `core/model/src/document.rs`
(`apply_inner`), `core/model-api/src/dispatch.rs`, `core/ffi/src/lib.rs`
(`set_ground_first_component`, `new_design_document_with`),
`core/vcs/src/projects/operations.rs` (`new_design`); the application's
`GeneralSettings::groundFirstComponent` (`app/framework/AppSettings.hpp`,
the setting `documents/groundFirstComponent`) and
`applyGroundFirstComponent` (`app/framework/DocumentSession.hpp`). Tests:
`core/model-tests/assembly/src/ground_first_component_6033_tests.rs`,
`core/model-tests/build-frames/src/own_grounding_6108_tests.rs`,
`core/vcs/src/tests/folders.rs`
(`a_new_design_can_start_with_its_first_component_grounded`),
`app/tests/new_design_preset.cpp`,
`app/tests/settings_transfer.cpp`.

## The first inserted occurrence grounded

The first component a person inserts into an empty assembly is grounded
as the base the rest is joined to: `insert_component` with
`"ground_first": true`, which the application's inserts send (Insert
Component of one design or several, a design dropped in, a file imported
into the design, From an Open Design…, Insert from Library, Place
Component's drop-in, Insert from Community). Scripts and agents that
leave it out place as before.

- **When.** The placement is free (no `mount`; a mount's placement is its
  joint's) and the active component has no occurrences placed directly in
  it, hidden ones included: the Root of an Assembly design, Component1 of
  a Hybrid design, an empty subassembly, also after its last occurrence
  was deleted. An occurrence that was ungrounded still counts, so
  Unground never brings the grounding back; a refused or canceled insert
  changes nothing and the next one is still the first.
- **What.** Only the insert's own occurrence, where the insert put it (at
  its `transform`), as `ground_occurrence` grounds it; the other parts of
  a library design of several parts, the occurrences inside the source and
  their grounding stay as they came. Another occurrence of a component the
  design has (a reused one) qualifies the same way.
- **One step.** The grounding is part of the insert's undo step and keeps
  its label: undo takes both back, redo brings both. The design file
  stores it as any grounding (`grounded`), so saving and opening keep it
  and a later Unground; opening a design grounds nothing.
- **Answer.** `first` (true) for a free placement into a component that
  had no occurrences, with or without `ground_first`; `grounded`
  (`occurrence`, `name`, the Browser's name such as `Base:1`) when
  `ground_first` asked for it and it is grounded: by that, or by the flag of
  [Ground first component](#ground-first-component), which grounds the
  root's first occurrence in the insert's own edit. An insert without
  `ground_first` and a mount's placement have no `grounded`, whatever the
  flag. `create_component` answers `first` too when the new component's
  occurrence is the only one where it went: Component from Web, which
  places a download with Move/Copy first, grounds it with
  `ground_occurrence` once it is placed and joins that to the insert's step
  when nothing came between. One the flag grounded is freed in that step
  before Move/Copy starts, so that its placement joins the step too.

The application says it once, as information: “Base:1 is grounded as the
base. To free it, choose Unground in the Browser.” A later insert, a
refused or canceled one and a Ground from the Browser say nothing.

Code: `core/model-commands/src/document/first_ground.rs`
(`Document::first_insert_placement`, `Document::ground_first_placement`,
`Document::is_first_placement`), `run_component_command`
(`core/model-api/src/components.rs`), `MainWindow::showGroundedBase`
(`app/MainWindow.cpp`). Tests: `first_ground_5831_tests` and
`first_ground_preference_6175_tests` (`core/model-tests/assembly`), the UI
test `ui-ground-first-insert` (the message), the joint cases in `joint_tests` and
`linked_sketch_drag_3596_tests` (`core/model-tests/joints`).

## Asking before moves off constraints

A constraint set places its components where it is in the timeline, and a
later placement may move them off it by design ([Constraint rows moved off
later](#constraint-rows-moved-off-later)). The
application asks before such a change is kept: while the document asks,
a change whose result would move a row off that holds now is refused
before anything changes (the design, its results, undo and redo stay as
they were), and the rows are kept for the question. Off in a new
document: scripts, the command line, MCP's headless server and importers
are never asked, and keep every change as before.

**Which changes.** Every change that is computed and kept goes through
the same check after the movement level and the design policies
([Movement levels of components](#movement-levels-of-components)), which
refuse first: a new or edited Move of occurrences, a parameter edit a
Move's value follows, Capture Position, `set_occurrence_transform`,
moves of nested occurrences (a row of the root on parts of a
subassembly) and the members a rigid group takes along. A row is asked
about when it holds before the change at the marker, does not hold after
it, a later placement moved it off (its `moved_off_by`), and its set's
definition is the same in both. Never asked: a move along a direction the
row leaves free or of both sides together (the row still holds), a row
that did not hold before (moved off already, failed) or one the change
puts back, a set the change adds or edits, a placement kept before that
the change only brings back (the marker rolled forward past it, the
feature no longer suppressed), a copy, a pose, a preview, `drive_joint`
(motion along a joint), undo, redo and reopening.

| Command | Fields | Result |
|---|---|---|
| `set_constraint_questions` | `ask` (true: refuse such a change until it is confirmed) | the query's answer; no undo step, not saved (Internal: the application's) |
| `break_constraints` | `command`: the change asked about, one command object (not an array, not another `break_constraints`) | the command's own answer; kept as that command, one undo step, the sets warning as before (Internal: the user's Continue) |

| Query | Fields | Result |
|---|---|---|
| `constraint_question` | none | `ask`; `breaks`, the rows the last command (when it was refused for them) would have moved off, in timeline order of the sets: `set`, `set_name`, `component` and `component_name` (the set's), `row` (from 1), `type` (the row's stored key, as `insert_axis`), `by` and `by_name` (the feature that moves it off, the change's new one too), `occurrences` (the moved occurrences' names from the set's component) and `paths` (their uids, `O2/O5`); `message` while there are any |

The refusal says it in words, without names: "Keeping this change would
move components off 2 rows of assembly constraints that hold now: a
constraint does not follow the moves after it. Confirm the change to keep
it anyway." The rows are forgotten at the next command.

The two profiles of the example in [Constraint rows moved off
later](#constraint-rows-moved-off-later), lined up by Constraint1
and held apart by Constraint2: the Move below is refused with that
message, the query names both sets, and `break_constraints` keeps it.

```json
{"cmd": "set_constraint_questions", "ask": true}
{"cmd": "add_feature", "component": "Frame",
 "def": {"type": "move_occurrence", "occurrences": ["O3"],
         "transform": {"type": "translate_xyz", "x": 145, "y": -200, "z": 0}}}
{"query": "constraint_question"}
→ {"ask": true, "message": "This change moves components off 2 rows of assembly constraints that hold now.",
   "breaks": [{"set": "F4", "set_name": "Constraint1", "row": 1, "type": "align",
               "component": "C1", "component_name": "Frame", "by": "F6", "by_name": "Move2",
               "occurrences": ["Second:1"], "paths": ["O3"]}, …]}
{"cmd": "break_constraints", "command": {"cmd": "add_feature", "component": "Frame", "def": {…}}}
→ {"uid": "F6", "name": "Move2", …}
```

The application tells the document to ask (app/COMMANDS.md, "Asking before
moves off constraints") and shows the question;
Continue sends `break_constraints`.

Code: `core/model/src/document/constraint_questions.rs`
(`Document::set_constraint_questions`, `question_constraint_breaks`, called
in `apply_inner` before a change is kept, `ConstraintBreak`),
`core/model-api/src/constraint_questions.rs`. Tests:
`constraint_questions_5818_tests` (`core/model-tests/joints`, the mock
kernel).

## Pairs without a computed overlap

The `interference` query ([Interference
checks](#interference-checks)) answers for every pair it can. A pair is
one it could not compute when its boolean fails, or when the common
volume comes out empty although a point lies more than 0.002 mm inside
both bodies. Both are answered the same way, and the other pairs are
still checked and listed:

```json
{"bodies": 3,
 "pairs": [{"a": "F2.b0", "b": "F4.b0", "names": ["Body1", "Body2"], "volume": 500.0}],
 "uncomputed": [{"a": "F4.b0", "b": "F6.b0", "names": ["Body2", "Body3"]}],
 "warning": "The overlap of Body2 and Body3 could not be computed: they are not known to be clear of each other."}
```

- `uncomputed` has the fields of `pairs` without `volume` (`occurrences`
  and `occurrence_names` where a component places either body). It is
  there only when there is such a pair, so an answer without it is
  complete. Empty `pairs` beside `uncomputed` do not mean that the bodies
  are clear of each other.
- `warning` names the two bodies of each such pair, a body of a component
  with its occurrence (`Body1 (Pin:2)`). The warning about a check of the
  whole design over more than 1000 pairs follows it when both apply.
- The text form (`mitcad-cli`'s analysis output) ends with the same
  warning.
- A script's expectation of an `interference` answer that gives `pairs`
  and no `uncomputed` fails when the answer has `uncomputed`.
- What needs every pair's answer is refused instead (`the overlap of two
  of the bodies could not be computed`): the `analysis_shape` request
  `interference`, the `assembly_path` query, and the folded sheet's check
  of an extended edge against the body.

The application lists the other pairs and shows a warning that names
these ([app/COMMANDS.md](../../../../app/COMMANDS.md), "Interference:
pairs whose overlap could not be computed").

Code: `Kernel::interference_check` and `Kernel::interferences`, which
fails for such a pair (`core/model-base/src/kernel.rs`),
`interference_json` and `uncomputed_warning`
(`core/model-api/src/analysis.rs`), `analysis::check_interferences`
(`geometry/analysis/src/interference.cpp`). Tests: `core.model`
(`core/model-tests/analysis/src/interference_uncomputed_6392_tests.rs`).

## Component links in copies and moves

A feature refers to geometry of another component through a link: the
occurrence the geometry is seen at (`source`) and the one the feature's
own component is seen at (`target`), both paths from the root. Every
feature with a link is carried alike by the commands that copy or move
components and features: sketches and 3D sketches (a 3D
sketch's attachments, reference curves, points on faces, relation planes,
and the plane and projections one converted from a planar sketch keeps),
profiles, paths, construction geometry, bodies a feature reads, welds, a
Shaft Spline's mate, Reference Faces and Reference Edges.

- **Copies** (`paste_new`, `make_unique`, `insert_component` without
  `link`): geometry in the copied component, or in a component placed in
  it, is the copy's own, seen at the copy's occurrence. Geometry outside it
  stays the original's, seen where it was picked, and only the link's
  `target` is the copy's. A link whose two paths lead through another
  placement of the copied component is the copy's own as well: the feature
  refers to a part of its own assembly, whichever placement it was picked
  in. A Pocket Insert in the component seats the copied part in the copied
  target.
- **Patterns and mirrors of components** in a copied component repeat the
  copy's parts, and the occurrences they made are the copy's, each there
  once. That holds whichever placement of the component the pattern was
  made in. A mirror's mirrored components are copied with it. When
  `make_unique` takes the placement a pattern was made in, the component
  that stays keeps the pattern, seen from another of its placements.
- **Features outside an occurrence made unique** (`make_unique`)
  that refer to what is inside it refer to the copy: a
  sketch's plane and projections, an extrusion's object, a construction
  plane, a weld's parts, a Shaft Spline's mate, a 3D sketch's sources, a
  move's references and an assembly cut's places, the parts of a wood
  joint or a Mortise and Tenon, and the part and the target of a Pocket
  Insert. Each part of a joint is the one its own path leads to: a part
  picked at another occurrence stays the original's. A pattern or a mirror of
  components that repeats a part of it, or takes its direction there, keeps
  the occurrences it made, which place the copy's part from then on, and
  what refers to one of those follows too. A mirrored component mirrors the
  copy's part. After a feature that brings faces from the occurrence into
  another component (a Combine, a Derive, a Pocket Insert), later features
  name those faces and edges as the copy does, and the faces keep their
  appearances, their filament materials, their place on the print bed and
  their place in the body's print appearance. When the same part came
  through two occurrences, each name follows the one its face came
  through: by the body it is on, or by the Derive or
  Reference Faces in its name. In one body joined with the part from both
  occurrences directly, the names are the same and stay the original's.
  What is seen through the component's other occurrences stays as it was.
- **What is kept beside the timeline follows an occurrence made unique**
  the same way: analyses, annotations, comments, decals, selection sets,
  print plates, point clouds, contact sets, Isolate (a Display State's
  too), explode views, and the views, dimensions and other picks of
  drawings, with the edge or axis a local section's depth is measured to
  and the edges projected into a view's sketches. A path through the
  occurrence leads to the copy's parts, and the bodies, faces and edges
  named at its end are the copy's, so each shows what it showed. A comment
  on a feature of the timeline stays on that feature. Without an
  occurrence path:
  - a component's only placement is the copy's when it was in the
    occurrence;
  - a body that stands for each of its placements (an `interference`
    check's body, an `accessibility` obstacle, a body a drawing view
    records) gets the copy's body beside it;
  - an analysed body (`bodies` of a `draft`, `zebra`, `print` or another
    analysis) is the copy's when the first placement shown, at which it is
    analysed, was in the occurrence;
  - a face that a Combine or a Derive brought from the occurrence into
    another body has the name that body gives it now.

  Image references, the direction of gravity, mass overrides, View › Show
  per occurrence (a Display State's too), and the bodies, faces, edges,
  sketches and points that CAM setups, their operations and nests pick
  follow in the same way. An override of a component or of a body that
  holds at every placement is set on the copy as well, so nothing changes
  its weight; from then on each has its own. A Display State keeps the
  light bulbs and the folders of the copy's parts as it keeps the
  original's, so it shows and hides them alike. What was unselectable in
  the occurrence stays unselectable, and the origins shown in it by their
  eyes stay shown. A sketch made in the occurrence (`set_sketch_place`) is
  the copy's there, and the original's is drawn at another placement.
  Simulation studies follow
  too ([Simulation studies in copies and
  moves](simulation.md#simulation-studies-in-copies-and-moves)).
- **The joints of an occurrence made unique** have copies, and what moved
  them goes on moving them. A flexible occurrence keeps its pose: the
  values of its joints and the places of its free parts are the copy's,
  also those a flexible occurrence keeps for joints nested in it. A key of
  a motion study or a value of an Assembly Position that moves a joint for
  the occurrence alone names the copy's joint; one that moves the joint at
  other placements as well stays, with the copy's joint keyed beside it.
- **A copied component's drawings** (`paste_new`, `make_unique`) name the
  copy's bodies, occurrences and edges in their views and annotations, in
  what local sections' depths are measured to, in the sheets' hatch choices,
  in the links between views and in the parts of cut sheets with the
  sketches marked on them. The drawings of other components do so where they
  show the occurrence made unique.
- **The component an occurrence made unique placed before** keeps its
  features: what they saw of another part of the same assembly through that
  occurrence (a sketch of one part on another's face, a weld, a move's
  points, a cut's places, a Pocket Insert), they see through another
  placement of the component. A component that the copy shares with the
  original does so too, or sees through the copy when the original is
  placed nowhere else. A feature that sees the occurrence from another
  placement follows the copy.
- **Moves** (`move_to_component`, `reparent_occurrence`): the links lead to
  where the geometry is now, also those a feature only remembers: a
  projection's with Projection Link off, and a detached reference's. Image
  references, the direction of gravity, mass overrides, View › Show per
  occurrence and the picks of CAM setups and nests lead there too, and the
  items through other placements stay. In an existing destination placed
  otherwise than the source, an image keeps its place and turn in the
  design, and a body's measured center and inertia, its own grain direction
  and its direction down onto the print bed are rewritten in the
  destination's coordinates. A drawing's hatch choices and the leaders and
  offsets between its views stay on the bodies that moved, and Isolate, the
  display's and each Display State's, on the items it showed. A hatch
  choice never keeps an occurrence from leaving the drawing's component; it
  then has no effect. Simulation studies follow, and the copies of a moved
  body on a nest's sheets stay where they are, also in a destination placed
  otherwise. `updated` of `reparent_occurrence` names the images,
  setups, nests and studies that followed, and `Gravity`, `Mass overrides`,
  `View › Show`, `Isolate`, `Selectable` and `Origins`.
  Analyses show what they showed: a section, a minimum distance, an
  interference check and every other analysis of what moved finds it at
  its new occurrence. In a destination placed otherwise, a section through
  the axis of a round face or edge gets the `angle` (and where needed the
  `flip` and `offset`) that keeps its plane, and a draft's or an
  accessibility analysis' `flip` keeps its side; a section through such an
  axis that turns about another one is kept as a fixed plane.
  Annotations on a body, a face, a sketch or construction geometry that
  moved show what they showed too. In a destination placed otherwise, the
  point a note was picked at (`at`) and the directions of an annotation's
  `plane` are rewritten in the destination's coordinates. A sketch is drawn
  where it was made: its place (`set_sketch_place`) leads to its component
  there, and a sketch that goes into the root has none.
  Unselectable bodies, sketches and occurrences stay so, and the origins of
  occurrences shown by their eyes stay shown. What leaves an occurrence
  that is unselectable whole gets an entry of its own, so that the view
  does not pick it where it went either. A joint that a motion study or an Assembly Position
  moved for a flexible occurrence alone, and that the move took out of it,
  is moved in the flexible occurrence that holds it now, or as itself when
  none does.
- **Replace with a link** (`save_component_as_design` with `replace`) is
  refused while a feature outside is on a sketch, a curve or construction
  geometry of the component, or a Shaft Spline mates with one in it: a
  linked component keeps none of them for it. A face, an edge or a vertex
  that a feature outside names with its body is that body's own on the
  link's: both halves of a split body have a cut face of the same name. One
  named on a body made from the component's (a Derive's copy, a Combine's
  result) gets the name that its face has there afterwards. What such a body
  keeps for its faces (appearances and their expressions, filament materials,
  the print bed face, the faces of its print appearance) stays on the same
  faces.
- **What is kept beside the timeline follows a component into its own
  design** (Replace with a link) and into its new bodies (`discard_history`,
  with `flatten` too): print plates, comments, selection sets, decals,
  drawings with their hatch choices and the links between their views, image
  references, the direction of gravity, the bodies, faces and edges the CAM
  picks, mass overrides, View › Show per occurrence, Isolate and the light
  bulbs of Display States, unselectable items, the shown origins of
  occurrences, analyses, explode views, contact sets and
  simulation studies. They follow the same
  way where Replace Component, a linked design read again or an edit of an
  extrusion's sides renames faces and bodies. Where the occurrences placed
  in the component go, because their bodies are the component's now:
  - an image keeps its place in the design, also one on an origin plane of
    a part that goes, which becomes a fixed plane there. So do an image on a
    construction plane, a CAM setup's work zero and axes and the source of
    gravity on a sketch or construction geometry: they become fixed geometry
    where they were, also when the part is placed outside the component too
    and only the placement they were picked at goes. The single points of
    CAM operations on a sketch point or a construction point do the same: a
    hole, an entry, predrill or tab position, a Round Finishing's center and
    the place of a typed text. Outlines (a sketch, its regions and curves)
    are not kept;
  - a measured center and inertia are rewritten in the component's
    coordinates. An override of an occurrence is on the one body it gave,
    and one of a component on the body each of its occurrences gave; one
    of an occurrence that gave several, or of one of several bodies made
    one, goes;
  - a hatch choice of an occurrence is one of each body it gave, and one of
    each linked component in it that stays placed (Flatten), which keeps
    what was chosen for it itself;
  - surface or mesh bodies hidden in an occurrence stay hidden at the
    component when all its bodies of that kind were; else they show, so
    that none shown before is hidden;
  - an isolated occurrence, and one picked whole for a minimum distance or
    as an obstacle, is the bodies it gave;
  - a Display State shows each new body when it showed what the body is made
    of: by its light bulb, those of the occurrences above it and the Bodies
    folder it was in;
  - the display shows the bodies it showed. When the component's own Bodies
    folder is closed by its eye and a part placed in it was shown, the
    folder opens and the component's own bodies are hidden by their light
    bulbs; a body of a part whose Bodies folder was closed is hidden by its
    light bulb. A body made of several (`one_body_per_component`) is shown
    when one of them had its light bulb on;
  - an occurrence that was unselectable is the bodies it gave, each
    unselectable at the component's occurrence, and the eye of its origin
    goes with it;
  - a step of an explode view of the component moves the bodies the
    occurrence gave. In a view of an assembly above, a step that moved
    everything in the component moves its occurrence, and one that moved
    only some of it the bodies those parts gave, at that occurrence
    ([Explode views and edits of the design](#explode-views-and-edits-of-the-design));
  - an origin plane or axis of a part that goes, a sketch line and
    construction geometry that an analysis, an explode view or a study takes
    a plane, an axis or a direction from become fixed geometry where they
    were;
  - a linked, library, BUILD or sheet metal component that Flatten keeps
    placed has an occurrence for each of its placements, and what was kept
    about one placement is about that one: hatch choices, Isolate,
    unselectable items, contact sets, steps of explode views, the kinds
    View › Show hides in it or in an occurrence above it, and the joint
    values of motion studies and Assembly Positions.

  A body of a part that is placed outside the component too stays itself
  there, with what is picked on it: an annotation, an image or an analysis
  through the outer placement is not the link's. Its sketches and
  construction geometry stay in the design too, and a direction, an axis or
  a coordinate system read from them at the placement in the component is
  fixed where it was all the same.

A pasted assembly whose hub mates its shaft: the hub's copy mates the
copied shaft (O4/O5), and the original stays as it was.

```json
{"cmd": "paste_new", "occurrence": "O1"}
{"query": "feature", "uid": "F12"}
→ {"def": {"type": "shaft_spline", "mate": "F9",
           "mate_link": {"source": "O4/O5", "target": "O4/O6"}, …}, …}
```

Code: `core/model/src/features/feature_links.rs` (`FeatureDef::links`,
`links_mut`: one match over every feature type), `document/copy.rs`,
`document/copy/patterns.rs`, `document/copy/unique.rs`,
`document/copy/elsewhere.rs`, `document/copy/brought.rs` and
`document/copy/beside.rs` with `document/copy/beside/joints.rs`,
`document/follow_paths.rs`, `document/follow_placed.rs`,
`document/taken_in.rs`, `document/taken_in/picks.rs`,
`document/analysis_references.rs`,
`document/follow_studies.rs`, `document/held_analyses.rs`,
`document/selectable.rs`, `document/occurrence_origins.rs`,
`document/sketch_places.rs`, `placed_references.rs`, `cam/references.rs`,
`document/spatial_links.rs`. Tests: `copied_links_6459_tests`,
`moved_links_6459_tests`, `unique_links_6485_tests`,
`unique_inside_6502_tests`, `unique_beside_6505_tests`,
`placed_stores_6507_tests`, `display_states_follow_6508_tests`,
`replaced_stores_6512_tests`, `studies_follow_6512_tests`,
`taken_in_parts_6653_tests`,
`moved_analyses_6520_tests`, `display_follows_6520_tests`,
`moved_annotations_6523_tests`, `sketch_places_follow_6523_tests` and
`taken_in_placements_6659_tests` (`core/model-tests/assembly`),
`unique_flexible_6507_tests` (`core/model-tests/joints`),
`placed_picks_6507_tests`, `nest_moved_6512_tests`,
`taken_in_picks_6669_tests` and `taken_in_points_6681_tests`
(`core/model-tests/cam`),
`copied_hatches_links_6507_tests`, `moved_hatches_links_6508_tests` and
`model_refs_6460_tests` (`core/model-tests/drawing`),
`component_pattern_copy_6459_tests` (`core/model-tests/parts`), the mock
kernel.

## Gap: joints of threaded ends

Where origin A and origin B of a joint are the joint origins of an outside
and an inside threaded end ([Threaded ends](linked-designs.md#threaded-ends)), the joint puts the outside end's shoulder at the inside end's
rim plus the **gap**. The two lengths of the threads no longer matter to
where the parts stand, and the joint holds this again at each recompute:
after a size, a table's row or a component is changed.

- `add_joint`'s and the definition's `gap` (a value like `offset`, mm or an
  expression, 0 or more; 0 is shoulder against rim). Left out, the joint
  takes the outside end's default, else the inside end's, else 0, and
  follows it. `Gap must be 0 or more: at 0 the shoulder stands against the
  rim.`
- An outside end without a shoulder goes in by the smaller of the two
  usable lengths, less the gap.
- `offset` goes on from there. An `offset` measured from faces
  (`offset_from`) gives the depth itself, and the gap says nothing then.
- Other joints are as before; a `gap` they have waits until both ends are
  threaded.
- A design linked with its components takes the depth as it is there into
  the joint's `offset`.

The `joints` query gives such a joint `threads`, and `joint_gap` answers the
same for two origins before a joint is made:

`{"query": "joint_gap", "a": <origin>, "b": <origin>, "flip": false, "gap":
3, "component": "Root"}` (`gap` in mm; `flip`, `gap` and `component` may be
left out).

```json
{"query": "joint_gap", "a": {"occurrence": "Plug:1", "geometry": "F5"}, "b": {"occurrence": "Socket:1", "geometry": "F8"}, "flip": true}
→ {"threads": {"outside": "a", "gap": 1, "default_gap": 1, "open": 1, "engagement": 12, "notes": []}}
```

| Field of `threads` | Value |
|---|---|
| `outside` | the side with the outside thread, `a` or `b` |
| `gap`, `default_gap` | the gap in effect and the one the ends give, mm |
| `open` | how far the shoulder is from the rim, its `offset` included, mm |
| `engagement` | the length the two threads share, mm |
| `notes` | what does not fit, each a `note` and its `message`; empty when all is well |

`threads` is null where the two are no such pair. The joint is made with
each note, and has its message as a warning whose place is the joint:

| `note` | When |
|---|---|
| `apart` | the gap is as large as the length the threads could share, or larger |
| `beyond` | the outside thread begins past the end of the inside one |
| `same_way` | the two ends point the same way (`flip`) |
| `bottom` | the outside end reaches the end of an inside thread that is not `through` |
| `size` | the diameters or the profiles differ. `R` and `G` fit in `Rp`, and `R` in `G` |
| `pitch`, `hand`, `starts` | these differ |

A `joint_offset_snaps` for `offset` takes the joint's `gap` too, and its
`shift` is then where the threaded ends stand, so a panel shows a snap at
`value − shift` as for an offset measured from faces.

In the application: Joint's **Gap** field (app/COMMANDS.md, "Joint: Gap
between threaded ends"). Code: `core/model/src/thread_seat.rs` (`seat`,
`SeatNote`), `core/model/src/joints.rs` (`apply`),
`core/model/src/document/joints.rs` (`Document::thread_seat`),
`core/model-api/src/joints.rs` (`JointGapQuery`). Tests:
`core/model-tests/joints/src/threaded_ends_6756_tests.rs`,
`cli.threaded_ends_by_row` and `tools/ui-joint-gap-test.sh`.

## When components were made and copied

An operation that places a component without a feature of its own leaves an
**entry** in the timeline, between the features: `timeline`
lists them, `set_marker` and `reorder_feature` can go between two of them.
An entry evaluates nothing and counts as no feature: `marker`, `position`
and `index` stay feature counts, and rolling the marker back before an
entry hides no component.

The `timeline` query, when the design has any:

- `entries`, in timeline order, each with
  - `occurrence`: the occurrence the operation placed (one entry each);
  - `kind`: `new_component` (`create_component`), `paste`
    (`copy_occurrence`), `paste_new`, `move_features` and
    `move_to_component` (`move_to_component` without and with a new
    `destination`; `move_history_into_component` is `move_features`, in the
    place of the feature it takes away), `insert_component` and
    `insert_from_library` (`insert_component` with `link` false, or of a
    component the design has already in the same values);
  - `name`: the occurrence's name now (`Bolt:2`); `component`: what it
    places; `parent`: the component it is placed in;
  - `position`: the number of features before it. Several entries can have
    the same one; `paste_new` is right before the features it copied;
  - `before_marker`: whether it is before the timeline marker.
- `marker_entries`: of the entries at the marker's `position`, how many are
  before the marker.

What a feature says already has no entry: a component made by a feature, a
linked design or library part (its bodies are a feature), a pattern's or a
mirror's copies, and a mount (its joint).

`set_marker` with `entries` puts the marker after that many of the entries
at `position`; what is added next goes there. Not with `temporary`,
`hold_results` or `hold_placements`. More than there are is refused.
Without `entries` the marker goes after them all, except when it comes back
to where a command rolled it back from: then to the side it was on.
`reorder_feature` takes `entries` the same way for the moved feature.

```json
{"cmd": "copy_occurrence", "occurrence": "O1"}
{"cmd": "copy_occurrence", "occurrence": "O1"}
{"query": "timeline"}
→ {"marker": 3, "marker_entries": 3, "entries": [
     {"occurrence": "O1", "kind": "new_component", "name": "Bolt:1", "component": "C1",
      "parent": "C0", "position": 3, "before_marker": true},
     {"occurrence": "O2", "kind": "paste", "name": "Bolt:2", …},
     {"occurrence": "O3", "kind": "paste", "name": "Bolt:3", …}], "features": […]}
{"cmd": "set_marker", "position": 3, "entries": 2}
{"cmd": "sketch.create"}
```

The new sketch is after Bolt:2's entry and before Bolt:3's.

An entry goes with its occurrence, follows its name, and keeps its place
when features are added, deleted or moved: one before the marker stays
right after the feature it was after, one after the marker right before the
feature it was before. Undo and Redo restore entries with the rest of the
design. The design file keeps them in `timeline_entries` (`kind`,
`occurrence`, `after`: the feature it is after, left out before them all)
and `marker_before_entry` (the entry right after the marker, when both are
after the same feature). Designs saved before have none, and none are made
up for them.

Code: `core/model/src/document/timeline_entries.rs`; recorded in
`document/components.rs`, `document/library_parts.rs`,
`document/component_reuse.rs`, `document/move_features.rs` and
`document/move_destination.rs`. Tests: `timeline_entries_6671_tests`
(`core/model-tests/assembly`), `library_tests` and `component_reuse_tests`
(`core/model-tests/links`).

## Gap: a threaded end in an ordinary body

A threaded end ([Threaded ends](linked-designs.md#threaded-ends)) needs no
threaded end on the other side. Placed by `insert_component`'s `mount` in a
hole of an ordinary body, or an inside end on a pipe's end or a stub of one,
it goes in until its **shoulder** stands at the hole's rim plus the
**gap**, its own default. The joint has a Gap as a joint of two threaded
ends has, and holds it at each recompute, when the hole or the size changes:

- The placement writes `thread_end` into the `frame_override` of the body's
  side. There the joint reads the hole's or the round end's wall anew each
  time: its thread, when the wall has one (a tapped hole or a thread
  feature, in a linked component too), with the wall's length and rim, in a
  body scaled after its thread at [the size it has
  there](core.md#the-thread-of-a-body-scaled-after-it); else its diameter.
- A hole without a thread takes the end when its diameter is the thread's
  bore or outside diameter, or lies between them; a round end without a
  thread takes an inside end the same way. When the end is placed in a wall
  of another diameter, the joint stands at the picked rim, as a pin's does.
- The rim is where the wall ends, a countersink or a chamfer over it
  included: the shoulder stands on the face around it.
- An outside end **without a shoulder** goes in by the smaller of the two
  usable lengths, and in a hole that is open at its far end and has no
  thread by its own.
- A frame without `thread`, a pin's and a screw's stand at the hole's rim
  as before, and so does every joint without `thread_end`.

`threads` of the `joints` query, `joint_gap`, `mount_preview` and
`insert_component` are as for two threaded ends. A body's side can have
these notes besides those of the table above:

| `note` | When |
|---|---|
| `diameter` | the hole or the round end has no thread, and its diameter no longer takes this one |
| `floor` | the end reaches the bottom of a hole that is not open at its far end |
| `out` | the gap is as large as the length of the end, so that it no longer goes in |

```json
{"kind": "rigid", "a": {"occurrence": "Nipple:1", "geometry": "F6"},
 "b": {"geometry": {"body": "F1.b0", "face": "F2:side0"},
       "frame_override": {"origin": [0, 0, 20], "z_axis": [0, 0, 1], "thread_end": true}},
 "flip": true, "gap": 2}
```

Code: `core/model/src/thread_bore.rs` (`body_end`),
`core/model/src/thread_seat.rs`, `core/model/src/joints.rs` (`apply`),
`core/model/src/document/mounts.rs` (`mount_seat`). Tests:
`core/model-tests/joints/src/threaded_end_in_hole_6920_tests.rs` (mock
kernel).

## Joints and motion collision checks

Whether bodies run into each other, or come closer than wanted, while a
joint goes over its range or a motion study over its steps is asked with the
`interference` query's `motion`
([Interference over a
motion](construction-measure.md#interference-over-a-motion)), which also tells a clear motion's least clearance.
`motion_pose` gives where one position of the motion puts the occurrences;
`play_study` and `drive_joint` keep it. The motion is the playback's (motion
links, constraints and flexible occurrences follow), but it goes on through
the contacts of contact sets. `assembly_path` ([Assembly
paths](#assembly-paths)) stays for a body on its way into place.

```json
{"query": "interference", "motion": {"joint": "Hinge", "motion": "rz", "from": 0, "to": "90 deg"}, "clearance": 0.5}
{"query": "motion_pose", "motion": {"study": "Study1"}, "at": 12.5}
```

Code: `core/model/src/document/checked_motion.rs` (`MotionPoser`). Tests:
`core/model-tests/joints/src/interference_motion_7238_tests.rs`.

## The history of drag poses

`pose_occurrences` poses several components by one motion, a drag's release,
and records it: `undo_pose` and `redo_pose` take such drags back and make
them again one by one, as many as there were. The application's Undo and
Redo run them in the order the drags were made in among the design's steps.
It is no step of the design's undo: `undo`, `redo`, `undo_depth`, `modified`
and the timeline do not see it, no file keeps it, and each document has its
own.

```json
{"cmd": "pose_occurrences", "occurrences": ["Arm:1", "Cover:1"], "by": {"translation": [0, 40, 0]}}
{"cmd": "undo_pose"}
{"cmd": "redo_pose"}
```

| Command | Fields | Result |
|---|---|---|
| `pose_occurrences` | `occurrences` (at least one, each as `pose_occurrence`'s), `by` (as `pose_occurrence`'s) (both required) | `step` (the step's number), `occurrences` (each with `occurrence` and `assembly_pose`); each posed as `pose_occurrence` poses it, one recompute, all or none (its refusals). One inside another of them moves with that one. A `by` that moves nothing (under 0.1 µm, 1e-7 in the rotation) poses nothing: `step` null |
| `undo_pose` | optional `step` (a step's number) | `label` (`Pose Arm:1, Cover:1`), `step`, `occurrences` (uids): each posed as it was before the drag, or not posed and its Assembly Pose off; all null and empty when there is nothing to take back. With `step` that one, also out of turn: it is then not kept for `redo_pose` |
| `redo_pose` | none | as `undo_pose`: the drag taken back last made again |

- **Which comes next.** The `document` query has `pose_undo`, the number of
  the drag that comes before the step `undo` would take, only while there is
  one, and `pose_redo` for Redo. While it has it, `undo_pose` is next, else
  `undo`; `undo_pose` does nothing while a step of the design is newer.
- **New steps.** A drag drops the drags `redo_pose` would make again and
  leaves the design's Redo; a step of the design drops both.
- **Only drags.** `pose_occurrence`, `pose_by_move`, `set_assembly_pose` and
  `reset_assembly_pose` record nothing. What they posed otherwise since, and
  what a joint, a grounding or a pattern holds now, a step leaves as it is;
  a step with nothing left to move is passed over.
- **Edit in Place:** while a design is edited in place only the drags made
  in the mode are taken back, as its steps.
- `drag_occurrence` released where it started (under 0.1 µm) makes no undo
  step.

Code: `core/model/src/document/pose_history.rs`. Tests:
`core/model-tests/joints/src/pose_history_7378_tests.rs`.

## Remove Component: remove_component

`remove_component` ends one placement of a component at the timeline
marker, with everything placed below it. Nothing is deleted: the component,
its features, its other placements and the occurrence itself stay, so what
was made from it before goes on recomputing. A component whose bodies a
[body transfer](#body-transfers-body_transfer) moved out leaves the design so
without taking the bodies along; `delete_occurrence` of its last occurrence
deletes its features and what depends on them.

```json
{"cmd": "remove_component", "occurrence": "O1"}
{"cmd": "remove_component", "occurrence": "Arm:2/Pin:1"}
{"type": "remove_component", "occurrence": "O2/O4"}
```

| Command | Fields | Result |
|---|---|---|
| `remove_component` | `occurrence`: the placement's path from the root by uids or names; its uid or name alone where the design places it once | `uid`, `name` (the feature's, `RemoveComponent<n>`), `occurrence` (the path) |

- **The feature** is always the root's. `occurrence` is the path from its
  component; the path of a copied feature follows the copied occurrences.
  It changes no body and no placement, and takes no other values.
- **From the feature on** the placement is not in the `components` query's
  tree and counts, `instances`, bills of materials and other counts,
  interference and mass, what a link to the design brings, and the
  destinations of Move to Component and `transfer_bodies`. Whether the
  occurrence is `visible` does not matter. The bodies left in a component
  whose every placement is ended are in no query, print plate or file of the
  whole design (`properties`, the print checks, `export` without `bodies`);
  one named in `bodies` is still measured or written, in the component's own
  coordinates (`Document::removed_bodies`). An automatic cut scope passes the
  placement over; one that names it fails as for a component not placed there yet.
- **One path only.** `O2/O4` ends the Pin in the second Arm; the first Arm
  keeps its own. In a bill of materials the two Arms are then rows of their
  own.
- **Back again.** Which placements are ended follows from the features
  before the marker that are not suppressed: with the marker before the
  feature, with it suppressed or deleted, and after `undo`, the placement is
  back as it was.
- **The active component.** Where every placement of the active component is
  ended, the root becomes active, and `activate_component` refuses such a
  component (`Plate is removed at this point of the timeline; …`).
- **Refused**, changing nothing: the root; a copy that a pattern of
  components makes (suppress it in the pattern, or release it first); an
  occurrence in a linked component; one that is removed already.
- **Failures.** The feature fails when its path no longer leads to a
  placement, or to a pattern's copy not made at that point. It warns when an
  earlier step ended the placement already.
- **Gap.** The feature is the design's, not that of a component inside it:
  a sub-assembly saved as a design of its own, or pasted with Paste New,
  has the part again that was removed in one placement of it.

Code: `core/model/src/features/remove_component.rs`,
`core/model/src/ended_placements.rs`,
`core/model/src/document/remove_component.rs`. Tests:
`core/model-tests/assembly/src/remove_component_tests.rs`.
