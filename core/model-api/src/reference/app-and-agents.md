# The application and agents

The model API reference of tutorials, comments, appearances, materials, render and camera, display, design review, Optimize Design and feedback. [README.md](README.md) lists every topic file.

Each command and query of this topic has one entry: its row in the table
of its section. The text under a table belongs to the rows above it.

## Visibility and display

What the view shows of the design, and how. None of these commands
changes geometry or recomputes anything; each is an undo step unless
nothing changes.

| Command | Fields | Result |
|---|---|---|
| `set_feature_visible` | `uid`: a feature the view draws that has no bodies of its own: a sketch (planar or 3D), a curve feature (Intersection Curve, Helix Curve, Equation Curve, Curve on Face, Offset Curve, Composite Curve, Curve through Points, Blend Curve, Isoparametric Curve, Silhouette Curve, Reference Edges, a cosmetic weld, a Move of curves), a construction plane, axis or point, a coordinate system or a joint origin; `visible` | undo step `Show Sketch1` / `Hide Plane1` / `Hide 3DSketch1`. Any other feature is refused (`Extrude1 has no visibility of its own; show or hide its bodies`) |
| `set_body_visible` | `uid`, `visible`, or `expression`: a condition of parameters, the body shown while it holds (Show When; [Bindings](core.md#bindings-values-from-expressions)) | undo step `Hide Body1` / `Show Body1`, `Show Body1 When` with `expression`; the body must exist at the marker |
| `set_origin_visible` | `visible`, `opening` (default false: an undo step; true: as a new design opens, with no undo step and no new revision, so the document stays as modified as it was; the application shows the origin of every new design it opens so) | the root's Origin folder shown or hidden; undo step `Show Origin` / `Hide Origin` |
| `set_isolation` | `items`: `{"body": "F3.b0", "occurrence": "O1"}` (a body, in the occurrence that places it, none for the root's) or `{"occurrence": "O1/O4"}` (an occurrence by its path); none: unisolate | undo step `Isolate 2 item(s)` / `Unisolate`; an occurrence that is not there is refused |

- **Sketches and construction features.** By default a sketch is hidden
  while a feature uses it and shown while none does
  ([Sketches hidden while features use them](#sketches-hidden-while-features-use-them));
  construction geometry, curve features, coordinate systems and joint
  origins are shown. A light bulb set with `set_feature_visible` wins; it
  is kept and saved with the feature (`"visible": true` or `false`) only
  where it differs from the default, so showing a hidden sketch that no
  feature uses forgets it. The `timeline` query gives a sketch's or
  construction feature's `visible` and `visible_set` (its light bulb was
  set). Deleting a feature forgets its visibility; `paste_new` and copied
  designs start with the defaults. Code: `document/browser.rs`
  (`has_visibility`).
- **Bodies.** The `bodies` query and the design file list `"visible":
  false` for a hidden body. A command that makes a Thicken thicken a
  surface body hides that body
  ([Thicken hides its surfaces](sweeps-surfaces.md#thicken-hides-its-surfaces)).
- **The display state** (the Origin folder, isolation, View › Show, the
  folders' eyes, Selectable) is the design's: its file keeps it as
  `"display": {"origin": true, "isolated": [...], …}` (left out when
  nothing is set), versioned in a project, where a change of it alone is a
  change of the design that Save records. Only `isolated` is
  per user in a project, kept outside the design file, an undo step that
  the project's versions leave out
  ([Design files](documents.md#design-files)). The `document` query's
  `display` gives it. Isolation lists only the items there at the marker;
  none left isolates nothing. What a command adds to a component that
  hidden occurrences or an isolation keep out of sight is shown
  ([New content under hidden parents](#new-content-under-hidden-parents)).
- Occurrences have `set_occurrence_visible`
  ([Components and occurrences](assemblies.md#components-and-occurrences)),
  joints `set_joint_shown`
  ([Joints drawn in the view by their eyes](assemblies.md#joints-drawn-in-the-view)),
  annotations their own light bulbs
  ([Measurement objects](construction-measure.md#measurement-objects)).

### Sketches hidden while features use them

A planar sketch is hidden by default while a feature uses it (a profile,
curves or points; suppressed features and those after the marker count
too) and shown while none does. A sketch or a 3D sketch that projects or
intersects another sketch's curves or points (`sketch.project`, also with
`section`, and a 3D sketch's linked projections) does not use that
sketch: the source stays shown while more of its curves are picked. 3D
sketches stay shown with their consumers.

- **The first and the last consumer.** The command that gives a sketch
  its first consumer, or takes its last one away, forgets the sketch's
  light bulb in its own undo step: the new extrusion's sketch hides, and
  shows again when that extrusion is deleted, even if it was hidden by
  hand meanwhile.
- **A sketch shown again hides with its next consumer.** A planar sketch
  that a feature uses and that its light bulb shows again
  (`set_feature_visible`, the Browser's eye) hides again when a command
  gives it another consumer that hides it: a feature that did not use the
  sketch before the command and does after it, such as an `add_feature`
  of an Extrude of another of its regions, or an `edit_feature` that makes
  a feature use it. The command forgets the light bulb in its own undo
  step, so undo brings back the feature and the shown sketch together and
  redo both. Only a new pair of sketch and consumer counts: an edit that
  keeps which features use which sketches (another distance, another
  region of the same sketch, a reorder), a recompute, a parameter change,
  a timeline marker move, a preview and a refused command leave the light
  bulb as it was. Hiding a sketch by hand is never undone so.
- **The preference** *Hide a sketch when a feature uses it* (Preferences ›
  Sketch: All features, the default; Non-construction features; None)
  says which consumers hide a sketch: All features any feature,
  Non-construction features a feature outside the Browser's Construction
  folder (a Helix Curve or Plane Along Path that starts to use a shown
  sketch keeps it shown;
  [Sketches shown for construction](sketch-geometry.md#sketches-shown-for-construction)),
  None none.
  - `Document::set_used_sketch_hiding(UsedSketchHiding::None)` sets it
    (runtime only: neither saved, undone nor recomputed;
    `Document::used_sketch_hiding`, `All` by default). The application's
    bridge holds the preference for the whole process
    (`set_used_sketch_hiding`, `core/ffi`) and sets it on the document
    before each `command`; a file's import (`import_f3d` and the others,
    as a command or in an array) runs with the default. The CLI, scripts
    and the headless MCP server keep the default.
  - With None, a command after which a planar sketch has its first
    consumer (`add_feature`, `edit_feature`, a reorder, a move into a
    component, any command that changes which features use it) sets its
    light bulb on (`visible: true`, `visible_set: true` in the `timeline`
    query) when the sketch was there and shown before the command, in the
    command's own undo step (`Add Extrude1`); undo takes it back with the
    feature. A sketch the command made, and one hidden before (by hand or
    as used already), follows the default and stays hidden. A shown
    sketch stays shown through every use.
  - Light bulbs already set or hidden do not change when the preference
    changes. The losing of the last consumer works the same with every
    choice: the light bulb is forgotten and the sketch is shown by
    default. A light bulb set so is saved like one set by hand
    (`"visible": true` on the sketch), so the design opens the same with
    either preference.

Code: `DocState::follow_sketch_use` and `DocState::sketch_uses`
(`document/browser.rs`: the `(sketch, consumer)` pairs that hide). Tests:
`core/model-tests/api/src/used_sketch_shown_2393_tests.rs`
(`a_sketch_shown_again_hides_when_extruded_again`,
`only_a_new_consumer_hides_a_sketch_shown_by_hand`,
`previews_failures_and_scrubbing_keep_the_light_bulb`) and
`core/model-tests/api/src/browser_tests.rs`
(`a_sketch_hides_with_its_first_consumer_and_shows_after_its_last`).

### View › Show of the whole design

| Command | Fields | Result |
|---|---|---|
| `set_view_show` | the kinds `origins`, `planes`, `axes`, `points`, `curves`, `planar_sketches`, `sketches_3d`, `surface_bodies`, `mesh_bodies`, `joints`, `annotations` and the groups `construction` (planes, axes, points and curves) and `sketches` (planar and 3D) (each optional: true shows that kind, false hides it, left out keeps it; at least one); `occurrence` (optional: an occurrence by its path from the root `O1/O4`, by a path of names, or by its uid or name while it is placed in one place only: the kinds in that occurrence and everything below it; the whole design when left out or empty) | undo step `Hide All Construction` / `Show All Sketches`, with an occurrence `Hide Planes in Arm:1` (several joined by `, `) |

- Display state as the Origin folder's light bulb is (`document/display.rs`):
  kept in the design file as `"display": {"hidden": {"origins": true,
  "construction": true, "sketches": true}}` (each left out while shown,
  the whole object while nothing is hidden); `construction` while all four
  construction kinds are hidden, else those of them hidden by their keys
  (`"planes": true`), and `sketches` the same for the two sketch kinds, so
  that designs saved before read as they were. An occurrence's kinds are
  kept as `"display": {"scoped": {"O1/O4": {"planes": true}}}`. The
  application allows it in read-only documents, as the Origin folder's
  light bulb.
- A hidden kind is left out of the view in every component, linked ones
  included: `origins` the design's origin planes, axes and point and the
  joint origins, `planes` the construction planes, `axes` the construction
  axes and coordinate systems, `points` the construction points, `curves`
  the Intersection Curves and the other curve features drawn with the
  construction geometry, `planar_sketches` and `sketches_3d` the sketches,
  `surface_bodies` and `mesh_bodies` the bodies of those kinds (by the
  kernel's kind, the `bodies` query's `kind`: `sheet` and `mesh`), `joints`
  the frames of joints and as-built joints, `annotations` the design's
  annotations. A hidden surface or mesh body is not `visible` in the
  `instances` query and not `shown`: File › Export's Visible bodies leaves
  it out. No light bulb (`set_feature_visible`, `set_body_visible`,
  `set_occurrence_visible`, `set_origin_visible`) changes: showing the kind
  again shows what the light bulbs show.
- With `occurrence` the kinds are hidden in that occurrence and in every
  occurrence below it, those of linked components too; other occurrences
  of the same components stay as they are. What an occurrence's kinds
  hide adds to what the whole design's hide: showing a kind in an
  occurrence shows nothing the whole design or an occurrence above it
  hides. `annotations` belong to the whole design and are refused with an
  occurrence. An occurrence placed in more than one place (its component
  placed several times) is refused by its uid or name alone: give its path.
- The `document` query's `display` has `"show"` with every kind and group
  by its key (true: shown; a group is shown while every kind of it is)
  while a kind is hidden in the whole design (left out while everything
  is shown), and `"scoped"`, the same by occurrence path, while a kind is
  hidden in an occurrence that is there.

Tests: `core.model.api` (`view_show_tests.rs`: the undo steps and their
labels, the light bulbs unchanged, saved and read back, the document
query; `view_show_5530_tests.rs`: the finer kinds, old files and scripts
with `construction`, surface and mesh bodies left out of the shown
instances, the occurrence's subtree only).

### The eyes of a component's folders

| Command | Fields | Result |
|---|---|---|
| `set_folder_visible` | `component` (an id such as `C1` or a component's name; left out: the root, `C0`), `folder` (`bodies`, `sketches`, `construction`, `origins`, `joints`, or the root's `annotations`), `visible` | undo step `Hide Sketches` / `Show Bodies` / `Hide Construction` / `Hide Annotations` / `Show Origins of Plate` / `Hide Origins of Plate` (the root's without a name) / `Show Joints` / `Hide Joints`; a component that is not there is refused, and `annotations` of another component than the root (`only the root has an Annotations folder`) |

- The eye of each folder of a component in the Browser: display state as
  [View › Show](#view--show-of-the-whole-design)'s (`document/display.rs`), kept in the design file as
  `"display": {"folders": {"C0": {"sketches": true}}}` (the folders
  hidden, by component; a component with none hidden left out, the whole
  object while every folder is shown). A design without it opens with
  every folder shown, but for the Joints folders and the origins of
  components from a library. The application allows it in read-only
  documents.
- A hidden folder leaves everything in it out of the view: `bodies` the
  component's bodies (the `instances` query and what reads it, as an
  occurrence's light bulb does; the command previews too), `sketches` its
  sketches (planar and 3D), `construction` its construction planes, axes,
  points and Intersection Curves, `origins` the component's origin and
  joint origins. The component's folder is one for all its occurrences.
  No item's own light bulb (`set_feature_visible`, `set_body_visible`)
  and no body's Show When condition changes, and they can still be
  changed while the folder is hidden: showing the folder again shows what
  they show.
- `origins`: the origins of a component from a library, also one that a
  linked design has from a library, are hidden without an entry; shown,
  they are kept as `"origins": false`, and any other component's hidden
  as `"origins": true` ([Origins of inserted
  components](linked-designs.md#origins-of-inserted-components)).
  Hidden, the component's origin and joint origins are not
  drawn or picked in the view; placing by them, Joint and the queries
  work with them as with shown ones. `insert_component`'s `show_origins`
  sets it for the components an insert makes, in the insert's own undo
  step (a library component's hidden, a design file's shown when left
  out;
  [Systems on mount frames and grid boards edge to edge](linked-designs.md#systems)).
  A library component's, and those of the components inside it, are hidden
  until they are shown here or by `show_origins`, also in a design that has
  no display state of its own. Shown, they are kept in the file as
  `display.folders.<component>.origins_shown`.
  Hidden, it also hides the origin an occurrence's Origin folder's eye
  draws (`set_occurrence_origin_visible`,
  [An occurrence's origin drawn by its eye](assemblies.md#an-occurrences-origin-drawn-by-its-eye)).
- `joints`: the component's Joints folder. Unlike the other folders it is
  hidden until its eye shows it, so a design without it draws no joint;
  a joint is drawn while its own eye (`set_joint_shown`) is on or its
  component's Joints folder is shown. Kept in the file as
  `display.folders.<component>.joints_shown` (true while shown)
  ([Joints drawn in the view by their eyes](assemblies.md#joints-drawn-in-the-view)).
- `annotations`: the root's Annotations folder in the Browser, which holds
  all the design's annotations (the `annotations` query's). Hidden, the
  application draws none of them in the view and none can be picked
  there; each one's own light bulb (`set_measurement_visible`,
  `edit_annotation`'s `visible`) stays as it is and can still be changed,
  and the `annotations` query lists them with their own `visible`. A
  drawing brings in the annotations by their own light bulbs
  (`drawing_model_items`), as a hidden Bodies folder leaves a drawing's
  bodies as they are. Kept in the file as `"display": {"folders": {"C0":
  {"annotations": true}}}`.
- The `document` query's `display` has `"folders": {"C0": {"bodies":
  bool, "sketches": bool, "construction": bool, "annotations": bool,
  "origins": bool, "joints": true}}` (true: shown; `annotations` only in
  the root's; `joints` only while that Joints folder is shown) for each
  component whose folders are not all as by default (left out while
  every component's are).
- **Copies.** A copy of a component with its history (Paste New, a copy
  of another design, the `.f3d` import's components of other documents
  and the copies it makes per arrangement) takes its source components'
  folder eyes: a copied component's Bodies, Sketches or Construction
  folder is hidden where its source's is, as its sketches' and
  construction features' light bulbs follow the source's. What the
  destination component hides already stays hidden; the Annotations
  folder stays the root's. No light bulb changes.
- **The `.f3d` import** reads the light bulb of each component's
  Sketches, Construction and Bodies folder and closes the folder's eye
  where the file has it off: nothing in that folder shows, whatever the
  items' own light bulbs say, which stay as the file has them (the
  folder's eye opened shows what the file's light bulbs show). Where the
  file does not tell, the folder stays shown. The import report counts
  them (`light_bulbs.sketch_folders_hidden`,
  `construction_folders_hidden`, `body_folders_hidden`; the line `folders
  hidden as in the file: n Sketches, n Bodies, n Construction`).

Code: `document/display.rs`, `DocState::copy_folder_eyes`
(`core/model/src/document/copy.rs`), `Importer::folders`
(`core/import-replay/src/lib.rs`), `folder_light_bulbs`
(`core/f3d-decode/src/folders.rs`). Tests: `core.model.api`
(`folder_eye_tests.rs`: two of five sketches and two of five bodies
hidden by their own light bulbs stay so after their folder is hidden,
shown, saved and opened; the undo steps and their labels; a light bulb
changed under a hidden folder; Show When under it; each component's own
folders; the Annotations folder: one of three annotations hidden by its
own light bulb stays so after the folder is hidden, shown, saved and
opened, the undo steps `Hide Annotations` / `Show Annotations`, another
component's refused), the UI tests `tools/ui-folder-eyes-test.sh` and
`core.f3d-decode` (`reads_the_light_bulb_of_a_components_folders`), `core.import`
(`a_sketches_folder_the_file_hides_is_hidden_in_the_import_and_its_copies`,
`the_bodies_and_construction_folders_the_file_hides_are_hidden`).

### Transparent bodies and occurrences

| Command | Fields | Result |
|---|---|---|
| `set_body_transparent` | `uid`, `transparent` | undo step `Make Body1 Transparent` / `Make Body1 Opaque`; the body must exist at the marker |
| `set_occurrence_transparent` | `occurrence` (uid, name or path, as for `set_occurrence_visible`), `transparent` | undo step `Make Bracket:1 Transparent` / `Make Bracket:1 Opaque` |

- Transparency is kept like visibility: per body (in every occurrence
  that places it) and per occurrence, in the definition state, so it is
  saved with the design and undo restores it. It is independent of the
  light bulb: a hidden transparent body or occurrence is transparent
  again when it is shown. It changes no appearance or material.
- An occurrence's transparency applies to its contents, the bodies of
  its component and of the occurrences inside it.
- The `bodies` query lists `"transparent": true` for a body set so, the
  `components` query's occurrences `"transparent": true` for an
  occurrence set so, and the `instances` query `"transparent": true` for
  a placed body that is transparent itself or lies in a transparent
  occurrence (left out otherwise). The design file keeps
  `"transparent": true` on the body and on the occurrence (left out when
  false). A copy of an occurrence (Paste) starts opaque, as it starts
  shown; Paste New copies the transparency of the occurrences inside it.
  The design comparison lists a change as `transparent` or `opaque`.
- The application draws a transparent body as a faint shaded surface
  with its edges in its own appearance's colour, and a click goes
  through it to what lies behind
  ([app/COMMANDS.md](../../../../app/COMMANDS.md), "Transparent bodies
  and components").

Tests: `core/model-tests/assembly/src/transparency_tests.rs`.

### Display size of planes and axes

| Command | Fields | Result |
|---|---|---|
| `set_datum_display_size` | `uid` (a construction plane or axis), `size` (mm, greater than 0 and at most 1 000 000; a plane's also `[width, height]`; null or left out: drawn fitted to what it is made from, or at the default size), `offset` (optional, a plane's: its shift set in the same step, as [`set_datum_display_offset`](construction-measure.md#display-size-and-keep-screen-size) takes it; null: none; left out: as it is) | undo step `Resize Plane1` / `Resize Axis1`, `Reset Size and Position Plane1` with both null; other features, construction points among them, are refused (`Point1 has no display size: …`) |

- How large the application draws a construction plane (its square's
  side, or its width and height) or axis (its line's length): its resize
  handles in the 3D view
  send this command ([app/COMMANDS.md](../../../../app/COMMANDS.md),
  "Origin planes and the size of construction geometry"). Display only:
  the datum's plane or line, what sketches and features use, does not
  change.
- The `datums` and `datum` queries list `"display_size"` for a datum that
  has one (left out otherwise); the design file keeps it on the feature
  (`"display_size": 40` or `[220, 30]`, left out when not set), a design
  comparison lists it as a `display_size` change. Deleting the feature
  forgets it; a file with a size on another feature, or two sides on an
  axis, reads without it, a size that is not a positive number or two is
  refused. A plane's `"display_offset": [40, -10]` is listed, kept,
  copied, compared, exported and forgotten the same way.
- **Where it is drawn:** without a `display_size` a construction plane or
  axis is drawn at the size and shape of what it is made from; the
  `datums` and `datum` queries give it as `drawn` ([Datum queries: datums
  and datum](construction-measure.md#datum-queries-datums-and-datum)).

### Selectable bodies, sketches and occurrences

| Command | Fields | Result |
|---|---|---|
| `set_selectable` | `body` (`F2.b0`) or `sketch` (`F4`, a 2D or 3D sketch), at most one; `occurrence` (the occurrence that places it, a path from the root, `O1/O4`; empty or left out for the root's; with neither `body` nor `sketch`: the occurrence itself); `selectable` | undo step `Make Body1 Unselectable` / `Make Body1 Selectable` (`Make Part:1 Unselectable` for an occurrence, by its name). Refused: both `body` and `sketch`, neither with an empty `occurrence`, a body that is not there at the marker, a feature that is no sketch, an occurrence path that is not placed |

- A body's, a sketch's or a component row's **Selectable**: the
  application's view does not pick an unselectable item's geometry in
  that occurrence (its faces, edges, vertices and the body; a sketch's
  profiles, curves and points; for an occurrence, everything it places,
  the occurrences inside it too), whatever the filter, Shift or a
  command's input takes; the item stays shown as its light bulb says, and
  its definition and geometry stay as they are. Each entry is one
  occurrence's: of a component placed twice, the other occurrence stays
  selectable.
- **A whole occurrence** (`{"cmd": "set_selectable", "occurrence": "O1",
  "selectable": false}`) turned unselectable adds only its own entry; the
  view then picks nothing it places, whatever the entries inside it say,
  and those entries stay. Turned selectable again, its own entry and
  every entry inside it go in the same undo step (a body's or a sketch's
  entry in that occurrence and any entry of an occurrence inside it,
  `Unselectable::within`), so that the view picks all it places again;
  nothing changes, and no undo step is made, while none of them is there.
- Display state as the folders' eyes (`document/selectable.rs`, kept in
  `DisplayState::unselectable`): kept in the design file as `"display":
  {"unselectable": [{"body": "F2.b0"}, {"sketch": "F4", "occurrence":
  "O1"}, {"occurrence": "O3"}]}` (left out while there is none).
- The `document` query's `display` has `"unselectable"` with the same
  entries while there are any: only those that are there at the marker (a
  body that exists, a sketch in the design, an occurrence path that is
  placed), so a deleted body or occurrence leaves no entry, and Undo
  brings it back.
- The entries stay on the same parts through Make Unique, Reparent
  Occurrence, Move Features into a Component, Replace with a Link and
  Discard History ([Component links in copies and
  moves](assemblies.md#component-links-in-copies-and-moves)).
- The body geometry in a sketch's plane (`plane_geometry`,
  [Body geometry in a sketch's plane](sketch-projections.md#body-geometry-in-a-sketchs-plane))
  leaves an unselectable body out at that occurrence (every body of an
  unselectable occurrence), as it leaves out what Isolate hides: the
  sketch tools neither pick nor snap to its edges; `plane_geometry_key`
  changes with it.

Code: `core/model/src/document/selectable.rs` (`Document::set_selectable`,
`Document::unselectable`, `body_unselectable`,
`Unselectable::is_occurrence`), the check in `plane_geometry.rs`
(`plane_inputs`). Tests:
`core/model-tests/api/src/selectable_3244_tests.rs` (display state, undo
labels, Undo and Redo, the design file, the refusals, one occurrence of
two, `plane_geometry` and its key),
`core/model-tests/assembly/src/selectability_tests.rs` (whole
occurrences), the app's unit test `browser_unselectable` and the Linux UI
test `ui-selectable` (the view's picks; app/COMMANDS.md, "Selectable
bodies and sketches" and "Selectable components and the view's
Selectable").

### New content under hidden parents

A component that only hidden occurrences place cannot be seen, whatever
its own light bulb and its occurrence's say. A command that adds content
to such a component, `add_feature` (a new body), `create_component`,
`insert_component` (Insert Component, Insert from Library), `import_file`
and `paste_new`, shows those occurrences again as part of its own undo
step, so that what it added can be seen.

- What the command added is told from the bodies and occurrences it did
  not have before: a new occurrence's component and a new body's.
- A component is in sight when it is the root or one of its placements
  has every occurrence on its path from the root shown; then nothing
  changes. Out of sight, the hidden occurrences on the path of its first
  placement are shown, the outermost first.
- Left as they are: an occurrence that follows a Show When condition
  (setting its value would drop the condition) and an occurrence the
  command made itself (an import's hidden part).
- One undo step: the command's, with its label; undo hides the
  occurrences again with what it added.
- The reply's `shown_parents` lists them: `occurrence` (uid), `name`
  (`Fairlead:1`) and `path` (the names from the root,
  `Fairlead:1/Post:1`). The application says it in the status bar
  ("Fairlead:1 was hidden; shown so the new component can be seen."; a
  new body for `add_feature`) and logs `Hidden parents shown: Fairlead:1
  (by insert_component)`.
- All or nothing: when what the command added cannot be shown (or added
  to an isolation, below), the command answers with that error and
  nothing of it stays in the design; Undo and Redo are as before it
  (`hidden_parents::with_content_shown`).

**New content joins an active isolation.** An isolation (`set_isolation`,
the document's `display.isolated`) hides the same way: the same commands
add what they made to it when it would leave it out.

- Only while something is isolated (the items there at the marker,
  `Document::isolation`); without an isolation nothing changes.
- A new occurrence is in the isolation when one of its paths from the
  root starts with an isolated occurrence's path; else it is added by its
  first path (`{"occurrence": "O3"}`, `O1/O4/O9` inside). Outer new
  occurrences go first, so an import's own parts, in the new occurrence,
  come with it.
- A new body is in the isolation when the isolation shows it on one of
  its placements (the body isolated there, or the placement in an
  isolated occurrence); else it is added in the occurrence of its first
  placement (`{"body": "F7.b0", "occurrence": "O1"}`; none for the
  root's).
- The isolation is joined, never removed: Unisolate stays the user's.
- One undo step: the command's, with its label, together with the hidden
  parents shown; undo takes the isolation back with what was added.
- The reply's `isolated_added` lists each added item: `occurrence` (the
  item's occurrence path of uids, empty for a root body), `body` (for a
  body), `name` (`Bracket:1`, or the body's name) and `path` (names from
  the root, `Fairlead:1/Bracket:1`, `Fairlead:1/Body2`). The application
  says it in the status bar ("Bracket:1 was outside the isolation; added
  to it so the new component can be seen."; Component from Web again as
  its Move starts and when it closes) and logs `Isolation joined:
  Bracket:1 (by create_component)`.
- Component from Web makes the component that was active before the
  insert active again afterwards (app/COMMANDS.md).

Code: `core/model/src/document/hidden_parents.rs`
(`Document::component_in_sight`, `hiding_occurrences`,
`show_hiding_occurrences`, `isolate_new_content`),
`core/model-api/src/hidden_parents.rs` (the commands it applies to, run
from `run_checked_action`). Tests:
`core/model-tests/assembly/src/hidden_parents_tests.rs`,
`core/model-tests/assembly/src/isolated_new_content_4050_tests.rs`,
`tools/ui-hidden-parent-insert-test.sh` (the shared
`tools/ui-scripts/hidden-parent-insert.mitcad-ui`),
`tools/ui-isolated-insert-test.sh` (the shared
`tools/ui-scripts/isolated-insert.mitcad-ui`).

### Folders of the Bodies folder

A body can be listed in a folder of its component's Bodies folder in the
browser: organisation only, like its name, kept with the body in the
design file (`"folder": "Glass"` on the body's entry) and restored by
undo. The `.f3d` import puts the file's bodies into the folders the file
keeps them in, and names them as the file does.

| Command | Fields | Result |
|---|---|---|
| `set_body_folder` | `uid` (body), `folder` (a name; null or left out: the Bodies folder itself) | undo step `Move Body1 to Glass` / `Take Body1 out of its Folder`; the body must exist at the marker; an empty name is refused |

- A folder is a name: the bodies of a component with the same `folder`
  share it, and a folder no body names any more is gone. Folders do not
  nest.
- The `bodies` query lists `"folder"` for a body in one (left out
  otherwise).
- `Document::name_bodies` names bodies and sets their folders in one undo
  step (`Name Bodies`, nothing recomputed), as the import does; a name
  another body of its component has, or one given twice in a component,
  gets ` (2)`, ` (3)`, ….
- Body names are unique within a component (`rename_body` refuses a name
  another body of the same component has); bodies of different
  components may share one, as an imported design's do. A command that
  takes a body by name finds the first body of that name at the marker;
  give the uid where names repeat.
- The application's browser lists a component's folders under its Bodies
  folder, before the bodies in no folder, in the order of their first
  bodies or the one `reorder_folder` gave them ([Folders of a component's
  occurrences](assemblies.md#folders-of-a-components-occurrences)), each with the bodies in it; a
  folder's eye shows whether a body in it is shown and shows or hides
  them all (their light bulbs, one undo step: `Hide Glass`; bodies that
  follow Show When stay as they are).

Code: `core/model/src/document/bodies.rs` (`Document::set_body_folder`,
`Document::name_bodies`), the browser's rows in
`app/browser/BrowserPanel.cpp` (`addComponentRows`). Tests: `core.model`
(`body_folder_tests.rs`), `core.import`.

## Acknowledged warnings

| Command | Fields | Result |
|---|---|---|
| `acknowledge_warnings` | `uids` (features that built with warnings; a sketch for its own warnings too), `acknowledged` (default true; false shows them again) | undo step `Acknowledge Fillet1` / `Acknowledge 3 Warnings` (`Unacknowledge …` when shown again) unless nothing changes; nothing recomputed |

- A feature's warning the user has seen: the design keeps the warning's
  text as it was acknowledged (its warnings joined with `; `). While the
  feature builds with that very text, the `timeline` query gives it
  `"acknowledged": true` (left out otherwise); its `status`, `level` and
  `notices` stay those of a warning, so agents still read it. The
  application does not paint it yellow nor count it in the warnings
  badge ([app/COMMANDS.md](../../../../app/COMMANDS.md), "Acknowledged
  warnings").
- A sketch's own warnings (those of the `sketch` query,
  [A sketch's own warnings in the sketch query](sketch-geometry.md#a-sketchs-own-warnings))
  are acknowledged together with the sketch's uid; a sketch edit after
  which they read otherwise lapses the acknowledgement. The `sketch`
  query's own list of warnings is never marked acknowledged.
- It lapses by itself: when the feature fails, or builds with another
  warning text or none, it is not acknowledged any more, and the edit
  that recomputed forgets it in its own undo step, so the same warning
  coming back later shows again. Suppressed and rolled back features keep
  theirs.
- Refused: a feature that failed (`Fillet1 failed: an error cannot be
  acknowledged`), one without a warning (`Fillet1 has no warning to
  acknowledge`), an unknown uid. One already acknowledged, or shown again
  without an acknowledgement, is left as it is.
- The design file keeps it on the feature (`"acknowledged_warning":
  "<text>"`, left out when none); deleting the feature forgets it.

Code: `document/acknowledged_warnings.rs`. Tests:
`core/model-tests/api/src/acknowledged_warnings_tests.rs`.

## Named views

| Command | Fields | Result |
|---|---|---|
| `add_named_view` | `name` (the next free `NamedView<n>` when left out), `eye`, `target` (points, mm), `up`, `perspective` (default false), `orthographic_faces` (default false: Perspective with Orthographic Faces, perspective but orthographic while the view looks along one of the six face directions; `perspective` then says what the view was saved in), `height` (mm of the model the view shows at the target), `replace` (default false: a name in use is refused), `display_state` (optional: a [Display State](#display-states) by its name that the view brings with its camera; one that is not there is refused) | `name`; undo step `Add Named View Detail` (`Change Named View Detail` when replaced) unless nothing changes |
| `rename_named_view` | `name`, `new_name` | undo step |
| `delete_named_view` | `name` | undo step |

Named views change no geometry and recompute nothing; they are saved in
the design file (`"views"`, left out when there are none). The view named
`Home` is the document's home view. Reorient Design turns them with the
design.

## Appearances

How bodies look (`core/model-base/src/appearance.rs`,
`core/model/src/document/appearances.rs`): a physically based parameter
set, a subset of OpenPBR's and the Principled BSDF's. MitCad's library is
built in and read-only; a document keeps appearances of its own, saved in
the design file. A body names its appearance by id, and single faces can
have their own ([Appearances of faces](#appearances-of-faces)).

| Command | Fields | Result |
|---|---|---|
| `create_appearance` | `id` (letters, digits, `_`, `-`; the next free `custom<n>` when left out), `name` (`Appearance<n>` when left out), `based_on` (a library or document appearance whose parameters it starts from, its texture and images included; the defaults below without it), any [parameters](#appearance-parameters) | `id`; undo step `Create Appearance Red` |
| `edit_appearance` | `id`, `name` and any parameters (`"texture": null` removes the texture) | undo step `Edit Appearance Red` unless nothing changes; the library's are refused (copy one with `based_on`) |
| `delete_appearance` | `id` | `bodies`: those that used it, which get the default look, and `faces` (`{"body", "face"}`) that used it, which get their body's, in the same undo step `Delete Appearance Red`; it also goes from the materials' lists of appearances and the components' choices |
| `set_body_appearance` | `uid`, `appearance` (an id of the library or the document, or null for the default look), or `expression` (a text: an appearance id, else the name of one appearance, `switch(Color; 'Black'; 'paint_black'; 'White'; 'Paint - White'; 'plastic_white')`; [Bindings](core.md#bindings-values-from-expressions)) | `{}`; undo step `Set Appearance of Body1`; an appearance outside the list of the design's material the body is made of joins that list in the same step ([A body's appearance and its material](#a-bodys-appearance-and-its-material)) |

| Query | Fields | Result |
|---|---|---|
| `appearances` | `ids` (optional: only these appearance ids) | the library's appearances in the application's order, then the document's, each: `id`, `name`, the parameters, `library` (true for the built-in ones), `display_color`, `class`, `bodies`, `faces`, `online_texture` (below) |

- Ids are unique among the library's and the document's appearances, and
  names too; parameters out of range and unknown fields are refused.
- **The listing:** `display_color` is sRGB, the colour of the shaded view
  without textures, exports and drawings: the base colour, times the
  texture's `tint` in linear light where it has one. `class` is its own,
  a library appearance's by its id, else `other`. `bodies` holds the uids
  of bodies that use it, also those not at the marker, `faces` the
  `{"body", "face"}` of faces that use it. The texture is listed with its
  embedded images as digests, no image data for any appearance
  ([Texture map sets](#texture-map-sets)). A library look whose texture
  set can be fetched has `online_texture`
  ([Library textures: CC0 texture sets fetched for library looks](linked-designs.md#library-textures),
  `embed_library_texture`).
- **`ids`:** with a list of ids the query lists only those, each as the
  whole list lists it and in the whole list's order, whatever the order
  of `ids`; an id that names no appearance is left out, an empty list
  lists none. The application's refresh asks for the appearances its
  bodies and faces use (app/COMMANDS.md "A sketch drag step reads only
  the appearances in use").
- A body without an appearance, or with an id in neither list (an
  imported one), has the default look. A material carries appearances:
  setting a body's material sets the body's appearance to the material's,
  unless the body's appearance was set by hand or `set_body_material`
  says `keep` ([A body's appearance and its material](#a-bodys-appearance-and-its-material)).
- The commands change no geometry and recompute nothing. The design file
  keeps the document's appearances as `"appearances": [{"id", "name",
  parameters...}]` (left out when there are none, and a file without it
  has none; parameters left out of a file are the defaults), and the
  comparison of versions lists them by
  id.
- **Classes:** `create_appearance` and `edit_appearance` are file IO when
  a texture reads a file (its base colour image or a map with neither
  `data` nor `"embedded": true`), else the model's own, which MCP runs
  ([Classes of commands and queries](core.md#classes-of-commands-and-queries)).
- **A design appearance with a library id:** a design file whose own
  appearance has the id of a library appearance is refused (no design can
  save one), except for the ids of the library's `filament_*` colours and
  of its woods' and panels' looks and its metals' finishes: that appearance keeps its values under
  a free id, the
  first of `<id>_2`, `<id>_3`, … (and a free name, `<name> (2)`, when the
  library's has its name), and every reference follows: the bodies' and
  faces' appearances, the materials' default and list, the components'
  appearances and the bindings' quoted texts (`'filament_red'`). The
  document's load warnings say so once per appearance (`appearance
  filament_red of this design is now filament_red_2: …`); a parameter's
  text that spells the old id names the library's.
- **A component's unknown appearance:** a component's appearance in
  `component_materials` that neither the design nor the library has is
  dropped when the file opens, with a load warning
  (`component_materials[0]: there is no appearance …; the component shows
  its material's`); the component keeps its material.
- **Older MitCad versions** do not open a design or a library file that
  holds a field they do not know: an appearance's `class` (written only
  when set) and `filament_rgba` (written only when true), a texture's `uv`, `grain` or `rings` projection, `channel`, `factor`,
  `tint`, texture maps, `displacement`, a texture without `path`, the
  file's `images`.

```json
{"query": "appearances", "ids": ["my_red", "steel_satin"]}
```

Code: `core/model/src/document/appearances.rs` (`Document::appearances_json_of`
for `ids`). Tests: `core/model-tests/appearance`
(`appearances_ids_4367_tests.rs` for `ids`, the texture tests below).

### Appearance parameters

| Parameter | Range | Default | |
|---|---|---|---|
| `base_color` | sRGB [r, g, b], 0–1 | [0.8, 0.8, 0.8] | a dielectric's diffuse colour, a metal's reflection, the tint of transmitted light; the colour under a texture's maps (it does not tint the base colour image) |
| `metalness` | 0–1 | 0 | 1 for metals |
| `roughness` | 0–1 | 0.5 | 0 a mirror finish |
| `specular` | 0–1 | 1 | the weight of a dielectric's specular reflection |
| `transmission` | 0–1 | 0 | light going through (glass, clear plastic) |
| `ior` | 1–5 | 1.5 | index of refraction |
| `coat`, `coat_roughness` | 0–1 | 0, 0.03 | a clear coat over the base (lacquer, car paint) |
| `emission`, `emission_color` | 0–1000, sRGB | 0, [1, 1, 1] | emitted light: 1 is the colour's own radiance |
| `opacity` | 0–1 | 1 | a cut-out (glass transmits instead) |
| `filament_rgba` | true, false | false | whether a Bambu-family slicer gets the filament's colour with the opacity as its alpha (`#RRGGBBAA`); an imported colour with an alpha sets it ([Translucent filament colours](printing.md#translucent-filament-colours)); listed and written only when true |
| `texture` | `{"path", "size": [w, h] mm (default 100 x 100), "rotation" rad, "projection", "data", "embedded", "image_sha256", "normal", "roughness", "metalness", "occlusion", "displacement", "source", "tint"}` | none | images laid on the body ([Textures](#textures)) |
| `class` | `metal`, `plastic` (General Plastic), `fdm_plastic`, `resin`, `wood`, `other` | none: `other` | what it is a look of: a material's Add… and the Appearance tool offer the appearances of the material's class first. Set by the user (`null` or `other` takes it away), or on a filament's colour (`fdm_plastic`: a material's own colour, a printer profile's or a 3MF import's filament); the library's come from their ids and are never written |

### The library

- `steel_satin`, `aluminum_anodized`, `brass_polished`, `copper`,
  `cast_iron`, `paint_red`, `paint_blue`, `paint_green`, `paint_yellow`,
  `paint_black`, `paint_white`, `plastic_black`, `plastic_orange`,
  `rubber`, `glass`, `wood_oak`, `chrome`, `gold_polished`,
  `steel_polished`, `plastic_red`, `plastic_white`, `plastic_blue`,
  `plastic_clear`, `glass_clear`, `glass_frosted`, `wood_walnut`,
  `wood_maple`, `emissive_white`, `resin_grey`, `resin_white`,
  `resin_clear`.
- The basic colours of generic filaments (named `Filament - <Colour>`,
  the look of a printed thermoplastic: dielectric, roughness 0.55,
  specular 0.5, no coat): `filament_white`, `filament_black`,
  `filament_grey`, `filament_silver`, `filament_red`, `filament_orange`,
  `filament_yellow`, `filament_green`, `filament_blue`,
  `filament_light_blue`, `filament_purple`, `filament_pink`,
  `filament_brown`, `filament_beige` (natural) and `filament_translucent`
  (natural, transmission 0.7).
- The looks of the material dataset's woods and panels (dielectric,
  specular 0.5, no coat, each with a built-in texture set:
  [Built-in wood and panel textures](#built-in-wood-and-panel-textures)):
  `wood_beech`, `wood_birch`, `wood_cedar`, `wood_cherry`,
  `wood_douglas_fir`, `wood_eucalyptus`, `wood_pine`, `wood_teak`, `panel_chipboard`
  (Chipboard), `panel_mdf` (MDF), `panel_osb` (OSB), `plywood_birch`,
  `plywood_eucalyptus`, `plywood_pine`, `plywood_spruce`.
- The standard finishes of the metals (`<Metal> - Polished`, `Bead
  Blasted`, `Milled`, `Turned`, `Engine Turned`;
  [Built-in metal finishes](#built-in-metal-finishes)): `steel_*`,
  `aluminum_*`, `brass_*` and `copper_*` with `polished`,
  `bead_blasted`, `milled`, `turned` and `engine_turned`, each in its
  metal's colour (`steel_polished` and `brass_polished` as they were).
- Every library id is stable.
- **Classes:** the steels, the aluminums, the brasses, the
  coppers, `cast_iron`, `chrome` and `gold_polished` are `metal`; the
  `plastic_*` ones `plastic` (General Plastic); the `filament_*` ones
  `fdm_plastic` (FDM Plastic); the `resin_*` ones `resin`; the `wood_*`,
  `plywood_*` and `panel_*` ones `wood` (`wood_oak`, `wood_walnut` and
  `wood_maple` included); the paints, `rubber`, the glasses and
  `emissive_white` `other`. An appearance of the design or a library
  without a `class` is `other`, as are those of the `.f3d`, `.FCStd` and
  `.ipt` imports.

### Appearances of faces

Faces of a body can have appearances of their own, which override the
body's (`core/model/src/document/bodies.rs`): a label area, a painted
face, a rubber pad.

| Command | Fields | Result |
|---|---|---|
| `set_face_appearance` | `uid` (body), `faces` (topological names of faces of the body at the marker, `F2:side(c1[c4,c2])`), `appearance` (an id, or null: the faces show the body's again), or `expression` (as `set_body_appearance`'s, for the faces given; [Bindings](core.md#bindings-values-from-expressions)); `filament_material` (with `appearance`: the material the faces print in, or null for the body's again; [Filament materials of single faces](#filament-materials-of-single-faces)) | undo step `Set Appearance of Face of Body1` / `Set Appearance of 2 Faces of Body1` / `Clear Appearance of Face of Body1` unless nothing changes; faces that are not there, names that are no face names and a name an appearance was assigned by that finds several faces now are refused |
| `clear_face_appearances` | `uid` | undo step `Clear Face Appearances of Body1` unless the body has none |

- A face appearance names its face as assigned (the canonical text of
  the name) and follows it as features' face references do: a later
  feature that changes the face keeps the name, all pieces of a split
  face (`#k`) keep it. When a change renames the face (a sketch edit
  after which a side face's segment ends on another curve:
  `F2:side(c1[c4,c2])` becomes `F2:side(c1[c4,c5])`), the name finds the
  face of the same feature and role whose key has the most curves in
  common with it (for a side face: the same curve), as a profile's region
  key does; the name kept is still the one assigned. A face that is gone
  finds nothing and its appearance is kept for when it comes back (undo).
- A renamed face is changed and cleared by either name, the one its
  appearance was assigned by (`face`) or the one it has now (`faces`): the
  one entry it shows changes or goes, with its filament material and its
  expression. Where the name assigned finds several faces (a sketch edit
  that cuts the side face in two), `set_face_appearance` refuses that name;
  one of the faces by the name it has now changes alone, and the others keep
  the appearance, listed by the names they have now.
- The wall of a hole that an ordinary feature cut into a sheet has two names
  ([Names after a sketch
  change](core.md#names-after-a-sketch-change)). Its
  appearance is kept by the cut's own, `F5:side(c1)`, whichever name
  `set_face_appearance` is given, so `face` can differ from the name given;
  `faces` has the name the wall has at the marker. The appearance stays when
  a Sheet Cut comes, is suppressed or is deleted, and either name changes or
  clears it. The filament material, the print appearance, the print bed
  face, support regions and an appearance that follows the cut's faces
  (`set_feature_appearance`) find the wall the same way.
- The `bodies` query lists them per body as `face_appearances`:
  `[{"face" (as assigned), "appearance", "faces" (a name of each face it
  finds at the marker; empty when the face is gone)}]`, left out when
  there are none. Before them it lists the faces that keep the look of the
  body they came from (a Combine's `keep_appearances`, [Faces keeping tool
  appearances](solid-features.md#faces-keeping-tool-appearances)),
  one entry per face with `"kept": true` and `from` (that body): no
  command sets or clears those, and a face with an appearance of its own
  is not among them.
- They recompute nothing. The design file keeps them with the body's
  other attributes: `"face_appearances": {"F2:side(c1[c4,c2])":
  "paint_red"}` (left out when there are none); copied designs rename the
  feature ids in the names. The comparison of versions lists them with
  the body.
- Imports and exports that carry face colours:
  [Faces coloured on their own in STEP and IGES files](import-export.md#colours-of-step-and-iges-files),
  [Faces coloured on their own in 3MF files](import-export.md#faces-coloured-on-their-own-in-3mf-files);
  printed in several filaments:
  [Face colours as filament painting](#face-colours-as-filament-painting).

### Textures

An appearance's `texture` lays images on the body: a base colour image
(PNG or JPEG) and the other maps of its set
([Texture map sets](#texture-map-sets)), each an image file or an image
embedded in the design file.

- **Where it lies:** projected in the body's coordinates by `projection`:
  `box` (the default) from the axis each point of the surface faces most,
  `planar` along Z; one repeat of the image is `size`, turned by
  `rotation` about the projection's axis. `uv` lays it by the body's own
  texture coordinates (a mesh body imported with them, as a glTF file's),
  once over 0 to 1 of each, without `size` and `rotation`; a body without
  them is projected as by `box`. `grain` lays it along each face's grain,
  each face from a plane of its own, the image's width along the face's
  longest side
  ([Built-in wood and panel textures](#built-in-wood-and-panel-textures)).
  `rings` lays it around an axis, the body's grain direction
  (`set_body_grain`) or its Z ([Built-in metal finishes](#built-in-metal-finishes)).
- **Files:** `path` is relative to the design file's folder or absolute;
  a texture without `data` and `embedded` reads its file again whenever
  the view renders.
- **Embedded:** `"data"` (base64 of a PNG or JPEG file, checked by its
  first bytes; at most 32 MB) embeds the image; `path` then names the
  file it came from. The `appearances` query lists an embedded texture
  with `"embedded": true` and `"image_sha256"` (the digest of the image
  file) instead of its data; that form sent back keeps the embedded image
  (`"embedded": true` without `data` keeps the image the appearance has,
  or that of `based_on` for a new one; refused when there is none), so
  the application changes a texture's size or rotation without sending
  the image again.
- **What draws it:** the rendered view draws it with all its maps, the
  shaded view its base colour image (by `uv` the base colour).
- The design file keeps the image in the texture's `data`; the
  comparison of versions shows `sha256 <digest>` for it. A file with
  shared images or embedded maps keeps each image once instead
  ([Texture map sets](#texture-map-sets)).
- The `appearance_image` query (`id`, `map`) gives an embedded image:
  `data` (base64), `format` (`png`, `jpeg`) and `sha256`
  ([Queries](core.md#queries)).

### Texture map sets

A texture can be a full set of physically based maps
(`core/model-base/src/appearance.rs`), so that a design looks the same on
another computer without the image files: besides the base colour image
(the texture's own `path` and `data`), each of

| Map | Image |
|---|---|
| `normal` | a tangent-space normal map, OpenGL convention (green up) |
| `roughness` | roughness, grey 0 (mirror) to 1 |
| `metalness` | metalness, grey 0 (dielectric) to 1 (metal) |
| `occlusion` | ambient occlusion, grey 0 (occluded) to 1 |
| `displacement` | a grey height image: white stands `amount` mm above black |

is an optional object of the texture, `{"path", "data"}`, a PNG or JPEG
file as the base colour's: `path` relative to the design file's folder or
absolute, `data` (base64, at most 32 MB per image, each map one image)
embeds it. The maps share the base colour's `size`, `rotation` and
`projection`. A map left out of an `edit_appearance` texture is removed
(the texture is replaced as a whole).

- **Channels:** a grey map (`roughness`, `metalness`, `occlusion`) may
  take its values from one colour channel of its image, `"channel":
  "red"`, `"green"` or `"blue"`, where an image packs several maps, as a
  glTF file's image of roughness (green) and metalness (blue), whose
  occlusion is red; without it the image's grey value counts.
- **Factors:** the `roughness` and `metalness` maps may scale their
  values by a `"factor"` from 0 to 1 (glTF's `roughnessFactor` and
  `metallicFactor`, which multiply its image's channels); without it the
  map's values count as they are. Another map with a factor, or a factor
  outside 0 to 1, is refused (`texture: normal: only the roughness and
  metalness maps take a factor`, `texture: roughness: the factor must be
  from 0 to 1, got 1.5`).
- **Displacement:** `{"path", "data", "amount"}`; `amount` is 0 to 100
  mm, default 0.5 (left out of the listing and the file when not given;
  `appearance::DEFAULT_DISPLACEMENT_AMOUNT`). The rendered view shades it
  as a bump of the surface (the mesh is not moved, nothing is
  subdivided); the shaded view, the drawings and the exports (web, glTF,
  USDZ) leave it out. A 3MF or STL export with `print_textures` gives the
  bodies with a print appearance real relief from it
  ([Print appearances](printing.md#print-appearances)). Another map with an `amount`, or an amount outside
  0 to 100, is refused (`texture: occlusion: only the displacement map
  takes an amount`, `texture: displacement: the amount must be from 0 to
  100 mm, got 150`), in a command and in a design file.
- **Tint:** the texture's `"tint"`, sRGB `[r, g, b]` each 0 to 1 (default
  white, the image as it is), multiplies the base colour image's colour
  in linear light, as glTF's `baseColorFactor` multiplies its
  `baseColorTexture`. So one grain set gives every wood: Cherry's images
  tinted dark brown are a walnut. `based_on` and the listed texture sent
  back keep it; a white tint is not kept. The appearance's `base_color`
  keeps its meaning (the colour without the image), and its
  `display_color` is the base colour times the tint in linear light. The
  rendered view, the shaded view, the web and glTF exports (as
  `baseColorFactor`) and the USDZ export (as the texture's `scale`) apply
  it. A component outside 0 to 1 is refused (`texture: tint: color
  components must be between 0 and 1, got [0.5, 1.5, 0.5]`). The design
  file keeps it, and the comparison of versions shows it.
- **No base colour image:** a texture may leave out `path` (and `data`)
  when one of its maps has an image; the `appearances` query and the
  design file then have no `path` (`Texture::has_base_image`). The
  rendered view draws the maps over the appearance's `base_color` (an
  occlusion map darkens it), the shaded view and the swatches show the
  base colour, the USDZ export writes the colour. A texture with no image
  at all is refused (`texture: it has no image: give the base color or
  another map an image, or remove the texture`): `"texture": null`
  removes it. So the Appearances window sets, replaces and removes each
  image of a set alone.
- **Embedding:** the application embeds the images of a set it takes
  from a texture source; a map given by `path` alone stays a file of the
  user's, read when the view renders.
- **Source:** `source` records where the set came from: `id` (the texture
  source: `polyhaven`, `folder`, …; letters, digits, `_`, `-`), `asset`
  (the asset's id in it), and optionally `resolution` (`2k`), `license`
  (an SPDX identifier, `CC0-1.0`) and `url` (the asset's web page, http or
  https). The model keeps and lists it; it never fetches anything.
- **Listing:** the `appearances` query lists each embedded map image as
  the base colour's, `{"path", "embedded": true, "image_sha256"}`, and
  `source` as given. That form sent back keeps the images. `"embedded":
  true` with `image_sha256` keeps the image of that digest the design
  embeds, also another appearance's (so a set is reused without sending
  its images again; refused when the design has none of that digest);
  without `image_sha256` it keeps the image of the same map of the
  texture it replaces (or of `based_on`).
- **`appearance_image`** takes `map` (`base_color`, the default, or a map
  above, `displacement` included) and gives that image; another name is
  refused with the maps it knows (`“height” is no map: base_color,
  normal, roughness, metalness, occlusion or displacement`).
- **One copy per image:** an image the design embeds already (the same
  SHA-256) is shared, not copied: in memory, in the states undo keeps,
  and in the design file. The file keeps a texture's embedded image in
  its `data` while no map image is embedded and no image is embedded
  twice; otherwise every embedded image is kept once in the top-level
  `"images": [{"sha256", "data"}]` (in the order of first use) and the
  textures and maps refer to it by `"image": "<sha256>"`. Opening checks
  each image (PNG or JPEG, at most 32 MB, its digest, listed once) and
  refuses a reference to an image that is not there.
- The comparison of versions shows each map's image as `sha256 <digest>`.

```json
{"cmd": "create_appearance", "id": "walnut_grain", "name": "Wood - Walnut (grain)",
 "based_on": "wood_cherry", "roughness": 0.45,
 "texture": {"path": "wood_cherry-color.jpg", "embedded": true, "projection": "grain", "size": [800, 800],
             "normal": {"path": "wood_cherry-normal.jpg", "embedded": true},
             "roughness": {"path": "wood_cherry-roughness.jpg", "embedded": true},
             "tint": [0.36, 0.24, 0.15]}}
```

(The texture as the `appearances` query lists `wood_cherry`'s, with the
tint added: `"embedded": true` keeps `based_on`'s images.)

```json
{"cmd": "create_appearance", "name": "Oak veneer", "texture": {
  "path": "oak_diff_2k.jpg", "data": "/9j/4AAQ…", "size": [300, 300],
  "normal": {"path": "oak_nor_gl_2k.png", "data": "iVBORw0K…"},
  "roughness": {"path": "oak_rough_2k.png", "data": "iVBORw0K…"},
  "source": {"id": "polyhaven", "asset": "oak_veneer_01", "resolution": "2k",
             "license": "CC0-1.0", "url": "https://polyhaven.com/a/oak_veneer_01"}}}
```

Code: `core/model-base/src/appearance.rs` (`Texture::displacement`,
`TextureMap::amount`, `displacement_amount`, `has_base_image`, `MAPS`,
`check`), `core/model/src/document/appearances.rs`,
`core/model/src/exchange/usdz.rs`, `core/model-api/src/classes.rs`
(`texture_path`), `core/mcp/src/schemas/appearance.rs`. Tests:
`core.model-tests.appearance`'s `texture_map_tests` and
`texture_maps_4093_tests` (the displacement map's round trip through the
listing, `appearance_image`, the file and undo, its default amount;
amounts refused; the base colour image removed keeps the occlusion, the
size and the projection, saved and opened; the last image refused; the
keys an older version refuses), `tools/cli/tests/texture_maps.json`.

### Built-in wood and panel textures

The library's woods and panels (`wood_beech`, `wood_birch`,
`wood_cedar`, `wood_cherry`, `wood_douglas_fir`, `wood_eucalyptus`, `wood_pine`,
`wood_teak`, `panel_chipboard`, `panel_mdf`, `panel_osb`,
`plywood_birch`, `plywood_eucalyptus`, `plywood_pine`, `plywood_spruce`)
each have a texture set: a base colour, a normal and a roughness map,
1024 × 1024 JPEG images shipped with MitCad
(`core/model-base/src/appearance/wood_textures.rs`; the images in
`core/model-base/textures`, MitCad's own, made by
`tools/wood-textures/generate.sh`, MIT licence, listed in
`core/model-base/textures/README.md`).

- **Shipped once, read at run time:** the images are files in the
  installation, not data inside the programs, so the application and
  `mitcad-cli` share one copy: `bin/textures` on Windows (beside the
  programs), `usr/share/mitcad/textures` in the AppImage,
  `Contents/Resources/textures` in the macOS bundle. The model reads them
  when it first builds the library, from the first of these folders
  beside the running program that has them, else from the source tree's
  `core/model-base/textures` (a build tree's programs and the tests).
  Without the files the looks have no texture and show their colours.
- **Listed as embedded images:** the `appearances` query lists each image
  as `"embedded": true` with its `image_sha256`, as a design's embedded
  ones, `path` `<id>-color.jpg`, `<id>-normal.jpg`, `<id>-roughness.jpg`,
  and `source` `{"id": "mitcad", "asset": "<id>", "resolution": "1k",
  "license": "MIT"}`; `appearance_image` gives the bytes.
- **Real-world size, along the grain:** `projection` `grain`, one repeat
  `size` 800 × 800 mm for the woods, 1000 × 1000 mm for the plywoods'
  faces, 400 mm for chipboard and 600 mm for MDF and OSB. The images'
  grain runs along their width; `grain` lays the width along each face's
  longest side, so a panel's grain follows its length on its faces and
  long edges, whatever way the body lies; a short end takes its own
  longest side. The rule (`appearance::grain_axes`): u and v are the
  directions of the largest and the middle second moment of the face's
  area (exact per triangle, so the mesh does not change them), u's
  largest component positive, v turned so that u × v points out of the
  face; a face about as wide as long (the middle moment more than 0.9 of
  the largest) takes the longest of X, Y and Z seen in its plane (X
  first); a point p is at (p · u, p · v) mm, then turned by `rotation`
  and divided by `size` as in the other projections. The application
  follows the same rule (`app/render/GrainProjection.hpp`); the USDZ
  export too.
- **Each body its own part of the images:** separate bodies of one look
  laid along the grain would show the same part of its images, so boards
  side by side would read as one. Each placed body adds an offset of its
  own to its points' grain coordinates (`appearance::grain_offset`): up
  to 10 m along u and along v, from its key, the body's uid with `@` and
  the path of the occurrence that places it (`F3.b0`, `F3.b0@O1/O4`), by
  64-bit FNV-1a mixed by MurmurHash3's final step (the low 32 bits along
  u, the high along v). The offset depends on nothing else, so a body
  keeps its part when it is drawn again, moved or the design reopened;
  all its faces and all maps of the set take the same offset (faces in
  one plane still continue each other's image), and the repeat size,
  rotation and grain directions stay as the appearance gives them. The
  shaded view, the rendered view, the web and glTF exports and the USDZ
  export (each placement its own texture coordinates) use the same
  offset.
- **The colour:** each base colour image's mean in linear light is the
  appearance's colour, which is the shaded view's colour without a
  texture, the colour of exports and drawings, and `display_color`.
- **In designs:** a library appearance is never saved in a design, so a
  design that uses one of these ids shows the textures, its file
  unchanged; a design's own appearance keeps what it has. A copy
  (`create_appearance` with `based_on` one of them) takes the set and
  embeds its three images in the design file, once each.

### Built-in metal finishes

Steel, aluminum, brass and copper have the finishes Polished, Bead
Blasted, Milled, Turned and Engine Turned
(`core/model-base/src/appearance/metal_finishes.rs`). Polished is plain
values. The others have a normal and a roughness map, which the four
metals share, and Milled, Turned and Engine Turned a base colour image per
metal, its mean in linear light the look's colour.

| Finish | `projection` | `size` (mm) | `roughness` |
|---|---|---|---|
| `polished` | no texture | | 0.12 (`brass_polished` 0.15) |
| `bead_blasted` | `box` | 20 x 20 | 0.6 |
| `milled` | `grain` | 60 x 60 | 0.32 |
| `turned` | `rings` | 40 x 12 | 0.26 |
| `engine_turned` | `rings` | 16 x 16 | 0.24 |

- **The images** are MitCad's own: the model makes them from noise with
  fixed seeds when it first builds the library, as small PNG images, so no
  files are shipped for them. They are listed as embedded images, `path`
  `<id>-color.png`, `<finish>-normal.png` and `<finish>-roughness.png`,
  `source` `{"id": "mitcad", "asset": "<id>", "license": "MIT"}`; a design
  that uses one saves its id only, as with the woods.
- **Around an axis** (`rings`, `appearance::ring_faces`): the image's
  width runs round the axis, its height along a cylinder's side and
  outward from the middle on a flat end. The axis' direction is the body's
  grain direction, else its Z axis. A direction names no place, so each
  face finds its middle: a round face the point its normals pass by, a
  face that faces along the axis the middle of its area, or that of a
  round face within a tenth of its reach. A face that is neither takes the
  image straight, across the axis. u is the angle times the face's largest
  radius, changed so that whole repeats go round; v is the way along the
  face's outline in mm. The triangles are halved where a straight line
  between their corners would miss the rings by more than a two hundredth
  of the image. The application follows the same rule
  (`app/render/RingProjection.hpp`), as do the USDZ export and
  `print_textures`. No grain offset is added.
- **Offered by the materials:** a built-in or a dataset material whose
  look is one of a metal's looks lists the metal's others in its
  `appearances` (`appearance::other_finishes`), its default unchanged.
- Tests: `core.model-tests.appearance`'s `metal_finishes_8222_tests`, the
  tests in `core/model-base/src/appearance/rings.rs`,
  `print_textures_tests` (the images open), `app.unit`'s
  `ringProjectionTests`.

### Face colours as filament painting

A body whose faces carry colours of their own (Print Regions' paint
mode, any face appearance) and that is sent as a print project (`export`
of a 3MF with `dialect`, the body with a material or anything else
chosen, [delivery](printing.md#print-jobs-geometry-only-or-a-print-project))
prints in several filaments without being split
([Faces coloured on their own in 3MF files](import-export.md#faces-coloured-on-their-own-in-3mf-files),
[Print Regions](printing.md#print-regions-print_regions)):

- **Slots.** Each distinct face colour (to the byte, for the Bambu
  family also its alpha when it is
  [kept with one](printing.md#translucent-filament-colours); in the order the
  body's triangles first use them; with a face's own filament material,
  each colour and material, [Filament materials of single faces](#filament-materials-of-single-faces))
  gets a filament slot: the body's (or the face's own) material in the
  face's colour (its `filament_colour`; the appearance
  the face has), as a body of that material and appearance prints, so the
  project's filament lists and the purge table take it as any slot. A
  slot of the same material in the same colour is shared (another body's
  painted face, a split's piece of that material and colour). The slots
  follow the parts' own; the parts keep theirs (`extruder` in the
  project's object settings). A face in the body's own colour adds none,
  and its triangles stay unpainted on the body's slot.
- **Painting.** Each triangle of such a face carries the slicer's code of
  a whole triangle in its slot (state = slot, 1 the first): the Bambu
  Studio family (`bambu_studio`, `orcaslicer`, `qidi_studio`) as
  `paint_color`, PrusaSlicer (`prusaslicer`) as
  `slic3rpe:mmu_segmentation`, beside the triangle's core colour (`pid`,
  `p1`), which stays for slicers that read those, and beside the support
  painting of [Support Regions](printing.md#support-regions-support_regions)
  on the same triangle. The code is the slicers' text for a triangle
  painted whole, not divided into smaller ones, the one Support Regions
  writes (`mitcad_3mf::paint::whole_triangle`; Bambu Studio and
  OrcaSlicer read `paint_color` from every triangle of a model part):
  slot 1 is `4`, 2 `8`, 3 `0C`, 4 `1C`, up to
  slot 16 (`paint::MAX_STATE`). A face colour whose slot comes after 16
  (more filaments than the slicers paint) stays unpainted on the body's
  slot, and `warnings` says so.
- **The answer.** `filaments` lists each part's slot, then the painted
  slots no part has (a body painted blue and red: `[1, 2, 3]`, the
  body's, blue, red); each painted part's entry of `printed` has
  `painted`, its faces' slots in their order. The warning that the
  printer has fewer filament slots than the parts print with counts the
  painted slots.
- **Geometry only.** A body without a material (nothing chosen) goes as
  geometry only, its core colours on its triangles and no painting;
  `warnings` says that the faces print in one filament and that a
  material for the body sends a print project that prints each colour
  with a filament of its own.
- **Not painted:** Cura's dialect (its extruders per part), a plain 3MF
  (no dialect), bodies without face colours, split-mode Print Regions
  (bodies of their own, each its slot) and OBJ.

The slicers' reading of the codes is not checked by MitCad's tests (no
slicer runs here).

Code: `core/model/src/print_files/mod.rs` (`painting_attribute`,
`Shared::new`'s painted slots, `ExportPart::paints`,
`PAINTED_GEOMETRY_ONLY`, `PAINTED_BEYOND_STATES`),
`core/model/src/print_files/bambu.rs` (`one_filament`: a painted part
prints with several), `Document::paint_filaments` and `write_3mf` in
`core/model/src/exchange.rs`, `core/model-api/src/exchange.rs` (the
answer). Tests: `core/model-tests/print/src/painted_faces_tests.rs` (mock
kernel: a mesh body painted blue and red by Print Regions with PLA for
each Bambu-family dialect and PrusaSlicer, three slots and every painted
triangle's code, read back by MitCad's 3MF reader; without a material
geometry only with the warning; Cura and a plain 3MF without painting).
The writing of the painting itself is `core/3mf`'s
(`Mesh::triangle_paint`, `paint::whole_triangle`), tested there.

## Materials

What bodies are made of (`core/model-leaves/src/material.rs`,
`document/materials.rs`, `api/materials.rs`). A material is an object:

| Field | Meaning |
|---|---|
| `id` | letters, digits, `_`, `-`, and `/` between parts (`<vendor>/<product>`) |
| `name` | unique among the materials the design shows |
| `density` | g/cm³ |
| `appearance`, `appearances` | the default appearance a body gets with it (an id of the [appearances](#appearances)) and the others it offers, in order ([A body's appearance and its material](#a-bodys-appearance-and-its-material)) |
| `class` | `metal`, `plastic`, `fdm_plastic`, `resin`, `wood` or `other` ([Material classes](#material-classes)) |
| `filament` | values of the `Print Filament` set of the [print key map](printing.md#print-settings-key-map) by key: `filament_type`, `temperature`, `bed_temperature`, …; no `filament_colour`, which is its appearance's ([A filament's colour is its appearance](printing.md#a-filaments-colour-is-its-appearance)); the density is the material's own, not a `filament_density`. A key that names a slicer's own preset, `filament_settings_id`, holds `{"<slicer id>": "<name>", ...}`: the slicer's filament preset the material is based on, which a 3MF export writes as the filament's preset and as the preset it inherits from (in `inherits_group` for the Bambu Studio family, in PrusaSlicer's `inherits_cummulative`; an imported user preset inherits from its system preset instead, [A user preset's system preset](printing.md#a-user-presets-system-preset)); a material without one is written under its own name, inheriting from nothing (`print_files_tests`) |
| `slicer` | a slicer's filament settings the key map does not have, by slicer id: its keys as text, written back only to that slicer ([Print profiles](printing.md#print-profiles)) |
| `variants` | `[{"printer", "nozzle", "filament", "slicer"}]`: its values for other printers and nozzles, each only what differs from the material's own ([A filament's variants](printing.md#a-filaments-variants)) |
| `properties`, `reference` | mechanical and thermal values and where they came from ([Material properties](#material-properties)) |
| `sheet_process` | `metal`, `board` or `laser_sheet`: how a sheet of it is cut ([Sheet process profiles](sheet-metal.md#sheet-process-profiles)) |
| `machining` | `{"group", "numbers"}`: how it is machined ([What a material cuts like](#what-a-material-cuts-like)); left out: it has no cutting values |
| `based_on` | the material it was made from |
| `version`, `origin` | its version in its library, and `{"library", "id", "version"}`: where the design's copy came from (a library's or an import's; [Print profiles](printing.md#print-profiles)) |

| Command | Fields | Result |
|---|---|---|
| `create_material` | `id` (the next free `custom<n>` when left out), `name` (`Material 1`, `Material 2`, ... when left out, never `New …`; a copy `<its source's name> (copy)`, `(copy 2)`, ..., a copy of a copy counted on from its source's name; free among the design's and the libraries' names), `density`, `appearance`, `appearances`, `filament`, `slicer`, `variants`, `class` (stored on the material, but `plastic` for `fdm_plastic` when the material has print settings, which make it an FDM plastic anyway; left out, a copy keeps its source's class and a new one is stored as worked out, see `library_items`; a new `wood` one without `appearance` or `appearances` gets the class's look, `wood_oak`), `sheet_process`, `based_on` (a material whose fields it starts from, by id, or a library's item `{library, id}`: Duplicate, with the appearances it carries; 1 g/cm³ and nothing else without it), `version`, `origin`, `machining`, `properties`, `reference`, `dataset` (an entry of the [material dataset](#material-properties); not with `based_on`), `library` (`user` or `project`: made as a new item file of that library, [Items where they live](printing.md#print-profiles)), `project` | `id`; undo step `Create Material Acme PETG` (with a library item's appearances, one step). With `library`: `id`, `library`, `version` (1), `path`, the file's undo step; `version` and `origin` refused |
| `edit_material` | `id`, and the fields that change: `name`, `density`, `appearance` (null: none), `appearances`, `filament` (its keys are set, a key with null removed), `slicer` (a slicer's own keys by slicer id, a key with null removed), `variants` (every variant, in the place of those it has), `variant` (one: `{"printer", "nozzle", "filament"}` sets its values, a key with null removed, and makes it when the material has none of that printer and nozzle; `{"printer", "nozzle", "remove": true}` removes it), `class`, `sheet_process` (null takes it away), `version`, `origin`, `machining`, `properties`, `reference`; `library`, `project` (that library's item: the change applied key by key on its newest version and the design's copies) | undo step `Edit Material Acme PETG` unless nothing changes; a built-in one is refused (`create_material` with `based_on`, or with its id, makes one the design can change); `dataset` is refused. With `library`: `version` (the library's new one; the old one when nothing changed), `path`, one undo step for the file and the design's copies; `version` and `origin` refused |
| `delete_material` | `id`; `library`, `project` (that library's item file) | `bodies` and `components` that named it: they use the built-in of the same id when the deleted one took its place, else none of their own; its hand-set purge volumes go with it ([Purge volumes](printing.md#purge-volumes)); undo step `Delete Material Acme PETG`. With `library`: `path` (removed), `kept` (the design's copies that stay, its own unsaved items from then on: those bodies or components use), `removed` (unused copies taken out); one undo step with the file |
| `set_component_material` | `component` (uid, `C0` the root, or name), `material` (an id, or null: none of its own), `appearance_id` (one of the material's appearances for the component's bodies without one of their own; left out: the material's default; refused without a material), `library` (`base`, `user`, `project`: `material` is that library's item), `project` | `{}`; undo step `Set Default Material of Arm` unless nothing changes; a library's item is copied in first (or the design's copy of it reused) in the same step |
| `set_body_material` | `uid`, `material` (a built-in id below or one of the design's materials; with `library` that library's item; null: none of its own), `appearance` (`replace`: the material's appearance becomes the body's; `keep`: the body keeps its own; left out: replace unless the body's appearance was set by hand), or `appearance_id` (instead of `appearance`, refused together: the appearance for the body, one the material offers or one that joins its list), `library` (`base`, `user`, `project`), `project`, or `expression` (a text: a material id, else the name of one material; [Bindings](core.md#bindings-values-from-expressions)) | `{}`; undo step `Set Material of Body1` (material, appearance and the material's grown list together; a library's item copied in, or the design's copy of it reused, in the same step); nothing recomputed; the body must exist at the marker |

| Query | Fields | Result |
|---|---|---|
| `materials` | | the built-in materials the design does not replace, in their order, then the design's: the fields above, `built_in`, `replaces_built_in` (a design's material with a built-in's id), `class` (its own or worked out, as in `library_items`), `class_fixed` (true when print settings make it an FDM plastic), `display_color` (its appearance's), `appearances` (every one it offers, its default first; the default alone without a list, none without an appearance), `bodies` (uids of bodies that name it), `components` (whose default it is) and `component_appearances` (`{"C2": "plastic_black"}`: the components that chose one of its appearances) |
| `body_material` | `body`, `occurrence` (the path that places it, `O1/O4` or names) | the material's fields and `source`: `body` (with `made_from`, the body whose material it is, when the body takes the material of the body it was made from), `component` (with `component`, whose default it is) or `default` (the built-in default's fields, steel, which stands for a density only: the body has no material; with `print_material`, `id` and `name` of what a slicer gets meanwhile: the print default `pla`); `appearance_set_by_hand`; for a material with variants `variant` (as `print_settings`' `filament` gives it, null: the base) |
| `material_conflicts` | `bodies`, `material` (null: their components' default) | `bodies`: `{uid, name, appearance}` of those whose appearance was set by hand and would change: the new material does not offer it |

- **The design's materials** are kept in the design file. One with a
  built-in's id takes that built-in's place in the design (a library's
  copy of `pla` with its filament values); deleting it brings the
  built-in back.
- **The design file** keeps the design's materials as `"materials":
  [{"id", "name", "density", "appearance", "appearances", "filament",
  "slicer", "variants", "based_on", "class", "version", "origin", …}]`
  (fields left out when not set) and the components' defaults as
  `"component_materials": [{"component", "material", "appearance"}]`,
  both left out when there are none (a file without them has none); a
  body's `"material"` may name
  either. Copies of components into another design bring the materials
  their bodies and components name (a different one of the same id gets
  another id, `<id>_1`) and the components' defaults; a BUILD part brings
  a material of its library design. The comparison of versions lists the
  design's materials by id and a component's default material with the
  component.
- **Libraries:** the commands with `library` read and write folders (class
  file IO); the base library (`mitcad`) is read-only. Through MCP they run
  only when the user allows agents the print libraries
  ([Print profiles](printing.md#print-profiles), *Items where they
  live*).
- The commands are undo steps that recompute nothing.

Tests: `material_tests` (built-in ids and their looks, replace and keep,
the design's materials made, edited, deleted and taking a built-in's
place, components' defaults up the occurrence path, the design file and
the comparison), `material::tests`, `filament_appearance_tests` and
`filament_variants_tests` (`core/model-tests/print`).

### Built-in materials

| Id | Name | Density (g/cm³) | Appearance |
|---|---|---|---|
| `steel` | | 7.85 | `steel_satin` |
| `stainless_steel` | | | `steel_polished` |
| `cast_iron` | | | `cast_iron` |
| `aluminum` | | | `aluminum_anodized` |
| `copper` | | | `copper` |
| `brass` | | | `brass_polished` |
| `titanium` | | 4.43 | `steel_satin` |
| `abs` | | | `plastic_black` |
| `pla` | PLA Plastic | | `plastic_white` |
| `nylon` | | | `plastic_white` |
| `polycarbonate` | | | `plastic_clear` |
| `glass` | | | `glass_clear` |
| `water` | | | none |
| `resin_standard` | Resin - Standard | 1.15 | `resin_grey` |
| `steel_1040` | Steel 1040 | 7.845 | `steel_satin` |
| `steel_4140` | Alloy Steel 4140 | 7.85 | `steel_satin` |
| `stainless_316` | Stainless Steel 316 | 8.0 | `steel_polished` |
| `aluminum_7075` | Aluminum 7075 | 2.81 | `aluminum_anodized` |
| `pom` | POM | 1.41 | `plastic_white` |
| `carbon_fiber` | Carbon Fiber (a laminate) | 1.6 | `plastic_black` |
| `wood_balsa` | Wood - Balsa | 0.16 | `wood_birch` |
| `wood_spruce` | Wood - Spruce | 0.45 | `wood_pine` |

The appearance is the default. The metals whose look is a steel's,
`aluminum_anodized`, `brass_polished` or `copper` offer that metal's other
looks beside it ([Built-in metal finishes](#built-in-metal-finishes)), so
`brass` lists `brass_polished`, `brass_bead_blasted`, `brass_milled`,
`brass_turned` and `brass_engine_turned`.

(`core/model-base/src/analysis.rs`, `core/model-leaves/src/material.rs`). Each
has the `properties` and the `reference` of an entry
(`material::BUILT_IN_DATASET`): `steel` ASTM A36's
(`carbonsteel/astm_a36/default`), `stainless_steel` AISI 304's,
`cast_iron` gray iron G2500's, `aluminum` 6061-T6's, `titanium`
Ti-6Al-4V's (its density too) and the plastics the dataset's printing
materials'; `steel_4140`, `stainless_316` and `aluminum_7075` AISI 4140's
(annealed), AISI 316's and 7075-T6's; `copper`, `brass`, `glass`, `water`,
`resin_standard`, `steel_1040`, `pom`, `carbon_fiber`, `wood_balsa` and
`wood_spruce` (typical densities) MitCad's own entries of their ids
(`core/model-leaves/data/built_in_materials.json`, values from public sources).
A value no source gives is not given
([material-files.md](../../../../docs/material-files.md), "The built-in
materials' values"). The
plastics have a `filament_type` (`ABS`, `PLA`, `PA`, `PC`), which makes
them FDM plastics. After them come common woods and panels of the bundled
dataset ([Material properties](#material-properties)), of the class `wood`, each with the dataset entry's density, a
solid wood's Young's modulus (nothing the dataset does not give), its look
and its `reference`, taken from `core/model-leaves/data/wood_materials.json`
(`material::BUILT_IN_WOODS`): `wood_pine` (Wood - Pine, `wood/pine`),
`wood_oak` (Wood - Oak), `wood_birch` (Wood - Birch), `plywood_birch`
(Plywood - birch, `panel/plywood_birch`) and `mdf_raw` (MDF - raw,
`panel_mdf`). Their ids hold `_`, which no library item's id (a slug of
its name) and no design's own (`custom1`) does; a design's own material
of one of their names (made from the dataset) opens unchanged and keeps
changing under its name, while a new one of such a name is refused as
for any built-in one.

### Material classes

`metal`, `plastic` (General Plastic: moulded, cast, machined or sheet
plastic; the id `plastic` and its group `plastics`), `fdm_plastic` (FDM
Plastic, the filaments), `resin` (the photopolymer resins of resin
printers), `wood` (solid wood and wood-based panels) and `other`, listed
in that order.

- A material with print settings (`filament` values, `slicer` keys or
  `variants`) is an FDM plastic whatever class it stores (a filament
  stores `plastic` or none), worked out when read: the file is not
  rewritten, and a filament made or edited keeps `plastic`.
- `fdm_plastic` and `resin` are written only when chosen (for a material
  without print settings, `fdm_plastic`).
- A MitCad that does not know a class value refuses a design or library
  file with a material of that class.

### What a body is made of

- **The material:** its own material, else the default material of the
  nearest component up the occurrence path that places it (its own
  component first), else the root's, else steel. Without a path (a body's
  mass in `properties`, `print_estimate`, the computed `Material`
  property) the body's own component and the root count.
- **That last steel is no body's material:** Physical Properties
  (`properties`), the computed properties, the Center of Mass marker, the
  parts list's and drawing tables' material columns and a drawing's title
  block (MATERIAL, MASS) say a body without a material has none (`No
  material`, or nothing) and give it no mass, nor its component or the
  total while it has such a body; the marker leaves it out and says how
  many it left out. Only print analysis gives such a body the print
  default, `pla` ([Print profiles](printing.md#print-profiles)).
- **A body made from another body** (a pattern's or a mirror's copy, a
  split's piece) takes, until it gets one of its own, the material and
  the appearance of the body it was made from, live
  ([Material and appearance of new bodies](solid-features.md#material-and-appearance-of-new-bodies));
  `set_body_material` with no material and the material's appearance
  (`replace`, or left out on an appearance not set by hand) on such a
  body clears its appearance too, so that it takes its source's material
  and look again.
- **A part placed from a library** is made of its library's material, as
  it shows its library's appearance: the material the source design's
  shown bodies all name, else the one the `material` block of its
  library's `build` block names for the part's row: a timber member's
  species (`Spruce`, the block's 450 kg/m³ as 0.45 g/cm³, class Wood), a
  sheet's or metal part's product (`Steel, galvanised`), or both
  (`Plywood - spruce`). That material is the design's own, its
  `reference` the library, found again by name and density for every
  part that names it (a design or built-in material of that name and
  density is used instead; a block gives no strengths, so not a design
  material with property values that came from elsewhere, another
  component's for example); a block with a density only is the built-in
  material of that density, if one has it. BUILD gives it when it places,
  connects or edits a part (a member's row changed takes the new row's, a
  material set by hand stays), and a design opened gives it to every body
  of a library part without a material of its own. The cut list and the
  parts list use the same material.
- A linked design's bodies are made of what the source design makes them
  of ([Materials of inserted components](linked-designs.md#materials-of-inserted-components));
  [Material targets](#material-targets) tells which assignments would
  override it.

### A body's appearance and its material

- **Replace or keep:** setting a body's material sets its appearance to
  the material's (`appearance: "replace"`), keeps the body's (`"keep"`),
  or, left out, replaces it unless the body's appearance was set by hand.
  Replacing keeps the body's appearance when the new material offers it,
  else gives the material's default. `appearance_id` gives the body one
  appearance of the material (Material ▸ PLA Basic ▸ Black).
- **Set by hand:** a body's appearance is set by hand when it has one and
  the material it is made of does not offer it. The `bodies` and
  `body_material` queries mark such a body `appearance_set_by_hand`; the
  application asks before replacing one (`material_conflicts`). A
  component's default material does not change its bodies' appearances.
- **A material's appearances:** a material keeps its default
  `appearance` and `appearances`, the others it offers in order.
  `appearances` in `create_material` and `edit_material` is every
  appearance it offers in order, in the place of its list: the default
  stays when it is among them, else the first is the default (none for an
  empty list); each must exist. `appearance` alone makes one of the list
  the default (the old default staying in the list), or replaces the
  default with another one; with `appearances` too, it is the default and
  the list keeps the others. `library_items` gives a material row's
  `appearances` too.
- **Outside the list:** an appearance a body gets outside the list of the
  design's material it is made of joins that list, in the same undo step:
  `set_body_appearance` (the Appearance command; not an `expression`),
  `set_body_material` and `set_component_material` with an
  `appearance_id`. A built-in material cannot change in a design: its
  list stays, and the body's appearance counts as set by hand. The
  model's own `set_body_appearance` (imports) adds nothing.
- **A component's appearance:** `set_component_material`'s
  `appearance_id` is the appearance that its bodies without one of their
  own show and print with; the design file keeps it in the component's
  `component_materials` entry (`appearance`). A copy of the component
  (`paste_new`, `make_unique`) keeps the default material and this
  appearance, also when `paste_new` copies it as its bodies (a linked
  component, one made from bodies).
- **No colour of its own:** a material keeps no `filament_colour`; a
  colour given to `create_material` or `edit_material` (or coming from a
  file, a library item or an import) becomes an appearance of its list
  (rules: [A filament's colour is its appearance](printing.md#a-filaments-colour-is-its-appearance)).

### Material targets

The `material_targets` query says what a Material pick on a component, or
on some bodies, changes. The application's Material menus of a component
assign the component's bodies with it, ask first when they differ, and
send a linked design's materials to its source under the Assembly policy
(`app/COMMANDS.md`, "Material on a component's bodies"). Nothing changes.

| Query | Fields | Answer |
|---|---|---|
| `material_targets` | `component` (a uid) or `bodies` (uids) | `{component, default, source_edits, bodies, shared, mixed, bindings, overrides, source_link}` |

- `component`: the bodies the component owns directly at the marker, in
  the order of their uids: hidden bodies too, each once however many
  times the component is placed, never the bodies of its child
  components, and not a linked design's envelope body. A component with
  no bodies of its own has none. `bodies`: those bodies, each once (after
  the component's when both are given).
- `default`: the component's own default material
  (`set_component_material`), null without one or for `bodies`.
- `source_edits`: the root follows the Assembly preset (`policy`'s
  `preset` `assembly`): a linked design's materials are edited in that
  design (Edit in Place, Open Linked Design), not overridden here.
- Each of `bodies`: `uid`, `name`, `component`, `visible`, `material`
  (what it is made of as the `body_material` query finds it, null when
  nothing names one: never the built-in default), `material_name`,
  `source` (`body`, `component` or `default`, as `body_material`'s),
  `own` (its own assignment, null without), `expression` (its material
  binding, null without). A body a linked design makes (a component
  linked from a file, or a component of such a design linked with its
  components; not a library part) has `linked` (that linked component),
  `given` and `given_name` (the material the design gives it when the
  link was last read, null for none) and `override` (a material set on
  it here, or a binding, that differs from what the design gives: kept by
  Update Link).
- `shared`: the material every body is made of when they agree (null when
  none names one or they differ); `mixed`: they differ; `bindings`: how
  many have a material binding; `overrides`: how many linked bodies
  override their source; `source_link`: the first linked component among
  them (null for none).

```json
{"query": "material_targets", "component": "C2"}
```

```json
{"component": "C2", "default": null, "source_edits": false,
 "bodies": [{"uid": "F4.b0", "name": "Body1", "component": "C2", "visible": true,
             "material": "pla", "material_name": "PLA", "source": "body",
             "own": "pla", "expression": null},
            {"uid": "F5.b0", "name": "Body2", "component": "C2", "visible": false,
             "material": "aluminum", "material_name": "Aluminum", "source": "body",
             "own": "aluminum", "expression": "'aluminum'"}],
 "shared": null, "mixed": true, "bindings": 1, "overrides": 0, "source_link": null}
```

A Material pick on such a component is the bodies' `set_body_material`
commands as one undo step (the application's `merge_undo`); Undo brings
back every earlier assignment and binding. The component's default stays
as it was. A drawing of the component names the materials of the bodies
its views show in the MATERIAL field and `{material}` (`drawing`'s title
fields), so it follows the pick without retyping; a `Material` property
stays the field's override.

Code: `core/model-api/src/material_targets.rs`; `Document::source_link`
and `Document::source_material`
(`core/model/src/document/linked_looks.rs`). Tests:
`core/model-tests/links/src/material_targets_3365_tests.rs` (a
component's own bodies, the hidden one too, not its child component's;
mixed materials and a binding; the pick as one undo step and Undo; a
component of no bodies; a linked design's given materials, an override
kept through Update Link and cleared, the Assembly policy, saved and
reopened) and
`core/model-tests/drawing/src/component_material_3365_tests.rs` (the ISO
and ANSI MATERIAL field of a component's drawing after a pick and a later
change, mixed bodies each once, a body of no material, a `Material`
property, reopened; a view showing part of a mixed component).

## Material properties

A material's mechanical and thermal properties, their units, the bundled
material dataset and materials as JSON and CSV files
(`core/model-leaves/src/material.rs`, `material_units.rs`, `material_dataset.rs`,
`material_exchange.rs`, `document/material_import.rs`,
`api/materials.rs`). Simulation studies use them (the elastic values, the
expansion and the conductivity, [simulation.md](simulation.md)); they are
shown on the material, in Physical Properties
(`properties`) and in a parts list, and carried by the design file, the
libraries and the files below.

- **Properties:** a material's `properties` holds the values given, in
  the model's units: `youngs_modulus` (MPa, above 0), `poissons_ratio`
  (above -1, at most 0.5), `yield_strength` (MPa, above 0),
  `tensile_strength` (MPa, above 0, the ultimate one), `elongation`
  (the elongation at break of a tensile test, % of the gauge length, 0
  or more), `max_service_temperature` (°C, above absolute
  zero), `thermal_expansion` (the coefficient, µm/(m·°C)),
  `thermal_conductivity` (W/(m·K), above 0) and `specific_heat` (the
  specific heat capacity, J/(kg·K), above 0); Mechanical the
  first five, Thermal the last four; a printed part's
  `tensile_strength_xy` (along its layers), `tensile_strength_z` and
  `youngs_modulus_z` (across them; MPa, above 0, Mechanical); and `stress_strain_curve` (Mechanical), the
  curve of a tensile test as `[strain, true stress in MPa]` points from
  the yield point on: the strain the total strain without a unit, the
  strains growing from point to point, the stress never falling, the
  first above 0, at most 500 points (the form of the nonlinear studies'
  plastic `curve`); an empty list or `null` takes it away, and a change
  gives it whole. A rubber's law is `rubber` ([Rubber in nonlinear
  studies](simulation.md#rubber-in-nonlinear-studies)). Mechanical too, for
  fatigue studies:
  `endurance_limit` (MPa, above 0, the fully reversed stress amplitude a
  smooth specimen stands without end) and `sn_curve`, `[cycles, stress
  amplitude in MPa]` points, the cycles from 1 up and growing, the stress
  falling and not under the endurance limit, at most 500, changed as the
  other curve is. `loss_factor` (Mechanical, no unit, above 0 and at most
  1) is how fast a swing dies out in the material, twice its share of
  critical damping. A value
  not given is left out, never 0; a file without
  them has none. `create_material` and `edit_material` take `properties`
  with the values that change (`null` takes one away; an unknown key is
  refused). The **printing** values are the print settings' own (no
  second set): the extruder temperature is the filament's `temperature`,
  the bed temperature its `bed_temperature`.
- **Reference:** `reference` (`{source, material, grade, revision}`, the
  source required) says where the values came from: a dataset or a
  supplier's sheet. A copy keeps it; `null` takes it away.
- **Units:** the values are shown in the design's unit system, its length
  unit's: a metric design (mm, cm, m, km, µm) MPa, g/cm³ and µm/(m·°C), an
  inch design (in, ft, yd, mi, mil) psi, lb/in³ and µin/(in·°F) (the
  expansion coefficient's degree follows the system), the conductivity
  W/(m·K) and BTU/(h·ft·°F), the specific heat J/(kg·K) and BTU/(lb·°F),
  the elongation % in both; temperatures in °C or °F as the user
  prefers, everywhere (the material card, Physical Properties, parts
  lists and bills of materials): the application gives the model its
  setting at start and when it changes (the bridge's
  `set_temperature_unit`, °C until then), and a query's `temperature` left
  out is that unit. Commands always take the model's units.
- **The dataset** is the bundled material dataset (Apache-2.0,
  `third_party/material-properties`): typical values of 112 metals and 7
  printing materials, offline; and beside it MitCad's own woods and
  wood-based panels (MIT, `core/model-leaves/data/wood_materials.json`): 11 woods
  (`wood/beech`, `wood/birch`, `wood/cedar`, `wood/cherry`,
  `wood/douglas_fir`, `wood/eucalyptus`, `wood/maple`, `wood/oak`, `wood/pine`, `wood/teak`,
  `wood/walnut`) with their density and Young's modulus at 12 % moisture,
  and 7 panels (`panel/chipboard`, `panel/mdf_raw`, `panel/osb3`,
  `panel/plywood_birch`, `panel/plywood_eucalyptus`, `panel/plywood_pine`,
  `panel/plywood_spruce`) with their density, all of the class `wood`,
  each with a look of its own from the appearance library (`wood_oak`,
  `plywood_birch`, `panel_osb`, …) and its `reference` naming the public
  source its values were checked against
  ([material-files.md](../../../../docs/material-files.md), "The woods and
  panels"); a value the source does not give is not given. Third come
  MitCad's European grades (MIT,
  `core/model-leaves/data/european_materials.json`): 56 steels, stainless
  steels, cast irons, aluminum and copper alloys, plastics and structural
  timbers as they are ordered in Europe (`en_steel/s355j2`,
  `en_stainless/1_4301`, `en_aluminum/en_aw-6082/t6`, `en_plastic/pa66-gf30`,
  `en_timber/c24`), found by their number and their usual American
  counterpart too, each value with its source and what it is
  ([material-files.md](../../../../docs/material-files.md), "The European
  grades"). All are searched and listed as one, the third-party materials
  first. The first two parts'
  thermal conductivities are MitCad's own data (MIT,
  `core/model-leaves/data/thermal_conductivity.json`), by entry id, each from a
  public source; an entry no public source gives one for has none
  ([material-files.md](../../../../docs/material-files.md), "Thermal
  conductivities"). So are, by entry id, the values of the other
  properties a public source gives where the dataset gives none
  (`core/model-leaves/data/<property>.json`: thermal expansion,
  specific heat, maximum service temperature, Young's modulus, Poisson's
  ratio, yield strength, elongation, tensile strength), each value with
  its source and an entry without one listed as missing
  ([material-files.md](../../../../docs/material-files.md), "MitCad's own
  values"); the elongation of 108 entries is the dataset's own.
- **A material from the dataset:** `create_material` with `dataset` (an
  entry's id, `aluminum/6061/t6`) makes a material of the entry's values,
  converted from the dataset's units, its class, an appearance of its
  kind and the entry as its `reference` (the dataset, material, grade and
  the data's revision); it is named as the entry (`Aluminum 6061, T6`,
  numbered when the name is taken) and is the user's own: a newer dataset
  never changes it. With `library` it is made there.
  `create_dataset_materials` makes several at once, skipping a name that
  is there already. Five common woods and panels are built in with the
  dataset's values ([Built-in materials](#built-in-materials)).
- **Files:** [material-files.md](../../../../docs/material-files.md) gives
  the JSON and CSV formats; both state their units.

| Command | Fields | Result |
|---|---|---|
| `import_materials` | `text` (the file's text: the application reads the file), `format` (`json` or `csv`), `conflict` (on a name that is there already: `keep`, the default, `replace`, `keep_both`, or `ask`), `library` (`user` or `project`: into that library; the design when left out), `project` | `added` and `replaced` (ids), `kept` (names), `conflicts` (with `ask`: the names that are there already, and nothing imported; none: imported as with `keep`), `errors` (`{row, name, message}`: a material of the file that is not valid, its line in a CSV, its place from 1 in a JSON file, imported without it); one undo step `Import Materials`; a file that cannot be read at all is refused |
| `create_dataset_materials` | `entries` (the dataset entries' ids, `wood/walnut`, `panel/plywood_pine`: one or more), `library` (`user` or `project`: into that library; the design when left out), `project` | `added` (the ids of the materials made, in the entries' order: each as `create_material` with that `dataset` makes it, its values, class, look and `reference`), `skipped` (the names of the entries not made because a material of that name, any case, is there already: the design's own or a built-in one it shows, or in a library its items or a built-in one; a second entry of the same name too); one undo step `Create Materials` (one made: `Create Material <name>`; none: no step), the library's files written in it; an entry the dataset lacks, or none, is refused and nothing is made |

`import_materials` matches a name in any case: the design's own materials
and the built-in ones it shows, or the library's items. `replace` gives
the material the file's values, the ones the file does not give kept (a
built-in one gets a material of the design in its place, named as it);
`keep_both` adds the file's numbered (`Steel (2)`), past every name the
design shows in any case (`steel` beside the built-in `Steel` is `steel
(2)`). A material the import adds needs a density.

| Query | Fields | Result |
|---|---|---|
| `material_units` | `units` (`metric` or `imperial`: the design's when left out), `temperature` (`C` or `F`, the preferred unit when left out) | `units`, `temperature`, `quantities` (`density`, `stress`, `temperature`, `expansion`, `conductivity`, `strain` (the elongation, %), `specific_heat`, `ratio`: each `{symbol, scale, offset}`, a value in the model's unit shown as `value * scale + offset`: psi's scale is 145.0377), `properties` (`{key, name, group, group_title, quantity, unit}` in their order), `curves` (the stress–strain curve and the S-N curve, whose `strain_name` is Cycles, each `{key, name, group, group_title, strain_name, stress_name, strain_quantity, stress_quantity, unit, max_points}`, `unit` its stresses'), `printing` (the print settings' `temperature` and `bed_temperature`: `{key, name, quantity, unit}`) |
| `material_dataset` | `search` (words each found material's name, material, grade, id or other names hold, any case; all when left out), `region` (`european` or `american`: only the grades of that region's standards; every material, those of no region too, when left out; another word is refused) | `name`, `license` (the third-party dataset's), `caution` (to check the values against the supplier's data), `sources` (`{name, license}` of each part: `material-properties dataset`, `Apache-2.0`; `MitCad wood and panel materials`, `MIT`; `MitCad European material grades`, `MIT`), `count` (all its materials), `materials`: `{id, name, class, density, properties, filament, reference, appearance}` in the model's units (`appearance`: the look a material made from it gets), with `region` (`european`, or `american` for the third-party dataset's metals; none for the printing materials, woods and panels) and, for a European grade, `other_names` (its number, older names and American counterpart, by which it is found), `values` (by property, `density` too: `{kind, source, of, from, to, gauge}`, `kind` `minimum`, `typical` or `characteristic`, `source` in words with its address, `of` `thickness` or `diameter` and `from`, `to` the sizes in mm the value holds for, `gauge` an elongation's gauge length; what does not apply is left out) and `missing` (the properties no public source gives) |
| `export_materials` | `format` (`json` or `csv`), `ids` (the design's and built-in materials; the design's own when left out and no `materials` are given), `materials` (materials given whole, as `materials` or `library_items` list them: a library's items), `units` (the design's when left out), `temperature` (the preferred unit when left out) | `text` (the file), `count`, `format`, `units`, `temperature` |

`properties` (Physical Properties) takes `temperature` too and gives each
body with a material `material_properties`: `{key, name, group, text}`
for each value given ([Units, decimals and material
values](construction-measure.md#units-decimals-and-material-values)). A parts list's column named by a property's
name or key (`Young's modulus`, `yield_strength`) or `Density` shows the
row's material's value, in the design's units with temperatures in the
preferred unit: a body's material, a component's when all its bodies
share one (without bodies its default material); a stored property of
the component of that name comes first.

## Material and process notes

`core/model-api/src/body_notes.rs`, `core/model-api/src/annotations.rs`:
two kinds of [annotation](drawing-annotations.md#annotations) whose text
is written from the body they point at, for the application's Make tab.

An annotation of the `kind` `material` (a **material note**, `name`
`Material1`, …) or `process_note` (a **process note**, `ProcessNote1`,
…) points at a body: its `a` is a body with an optional face, edge or
vertex (with `at` where it was clicked, as a note's). It is a leader as a
note is (no value, format, tolerance or text of its own), stored and
listed as the other annotations, edited and deleted by the same commands;
no feature control frame stands under it. `add_annotation` needs its
`kind`; a pick that is no body's (a datum) is refused (`a material note
points at a body`, `a process note points at a body`), and so is a `text`
(`a material has no text of its own`).

Its `label` is `{"text": …, "lines": […]}`, worked out whenever the
annotations are asked for, so that it follows the design:

- A material note: the name of the material the body is made of, as
  `body_material` gives it (its own, else its component's default along
  the pick's `occurrence`, else the root's): `["PLA"]`.
- A process note: `Printer: <profile>` and `Process: <profile>`, the
  printer and process profiles the body prints with (the nearest level's
  choice, `Slicer default` when none chose one), then each printer or
  process value set on the body, its occurrences or its components
  rather than taken from a profile, as `print_settings` gives it, in the
  key map's order: `["Printer: Bench", "Process: Standard", "Walls: 5"]`.

A pick whose body is gone makes it broken (`a pick is not there: …`), as
any annotation. Its `drawing` is a note's; on a face its leader ends in a
dot.

Tests: `a_material_note_writes_the_body_s_material_and_follows_it`,
`a_process_note_writes_the_profiles_and_the_values_set_on_the_body`,
`a_material_or_process_note_points_at_a_body_and_breaks_when_it_goes`
(`core/model-tests/analysis/src/body_note_tests.rs`, mock kernel),
`a_material_or_process_note_points_at_a_body_and_has_no_text`
(`core/model/src/document/annotations.rs`) and
`a_process_note_lists_the_profiles_and_the_values_set_on_levels`
(`core/model-api/src/body_notes.rs`).

## Render settings

How the rendered view (`docs/rendering.md`) lights and shows the design
(`core/model-base/src/render_settings.rs`), kept per document so a design
keeps its look. Sections of fields with defaults: the four below and
`output`, the final render's ([Render output](#render-output)); a file
without a section has its defaults. The user's lights
([Render lights](#render-lights)) and the Render workspace's cameras
([Render shots](#render-shots)) are lists beside them.

| Field | Values | Default | |
|---|---|---|---|
| `environment.preset` | `studio`, `studio_white`, `studio_dark`, `outdoor`, `image` | `studio` | built-in light setups (procedural, no image files): `studio` soft key, fill and top lights in light grey surroundings; `studio_white` bright white surroundings, very soft light; `studio_dark` dark surroundings, a key and two rim lights; `outdoor` a clear sky and the sun; `image` an HDR image all around |
| `environment.strength` | 0–100 | 1 | a factor on all of the environment's light |
| `environment.rotation` | rad, within two turns | 0 | turns the studio's lights or the image about Z (counter-clockwise from above) |
| `environment.sun_elevation` | 0–pi/2 rad | pi/4 | `outdoor`: the sun's height above the horizon |
| `environment.sun_azimuth` | rad, within two turns | 5/4 pi | `outdoor`: where the sun is, counter-clockwise from X seen from above (5/4 pi: front left) |
| `environment.image` | a path | none | `image`: an equirectangular `.hdr` or `.exr` file, relative to the design file's folder or absolute; kept when another preset is chosen |
| `background.mode` | `view`, `color`, `environment` | `view` | behind the bodies: the view's own background (View > Environment), `background.color`, or the environment itself |
| `background.color` | sRGB [r, g, b], 0–1 | [1, 1, 1] | |
| `ground.shadows` | bool | true | a ground that shows only the bodies' shadows (a shadow catcher); without it there is no ground |
| `ground.reflections` | bool | false | the ground is glossy and catches the bodies' reflections too (with `shadows`) |
| `ground.height` | mm | none | the ground's Z; none: under the lowest body |
| `film.exposure` | -10–10 stops | 0 | each stop doubles the light |
| `film.view_transform` | `standard`, `filmic`, `neutral` | `standard` | from light to screen colours: `standard` sRGB, brighter than white clips; `filmic` a filmic curve (soft highlights, contrast in the darks); `neutral` base colours stay as they are under white light, only highlights are compressed |

| Command | Fields | Result |
|---|---|---|
| `set_render_settings` | per section (`environment`, `background`, `ground`, `film`, `output`) an object of the fields that change; `null` gives a field its default (none for `image` and `height`); no `lights` and no `shots` | `changed`; undo step `Change Render Settings` unless nothing changes |
| `reset_render_settings` | | `changed`; the defaults, and no lights, undo step `Reset Render Settings` unless they are already; the shots stay |

- Values out of range, unknown fields and sections are refused with the
  section's name (``ground: unknown field `depth` ``); nothing changes
  then.
- The commands change no geometry and recompute nothing.
  `set_render_settings` is file IO when `environment.image` is a path
  (null clears it), else the model's own
  ([Classes of commands and queries](core.md#classes-of-commands-and-queries)).
- The `render_settings` query gives every section with every field
  (`image` and `height` only when set), `lights` and `shots`
  ([Queries](core.md#queries)).
- The design file keeps them as `"render": {"environment": {...},
  "background": {...}, "ground": {...}, "film": {...}, "output": {...}}`
  when they are not the defaults (fields left out of a file are the
  defaults); the comparison of versions lists each changed field as a
  document change (`render.environment.preset studio -> outdoor`).

### Render lights

Lights of the user's own, besides the environment's: the render settings'
`lights`, a list in the `render_settings` query (`[]` without any), saved
with the other sections (a file without it has no lights) and changed by
commands of their own. Lengths in mm, angles in radians, Z up. Every
light keeps every field; those of other kinds are ignored.

| Field | Values | Default | |
|---|---|---|---|
| `id` | letters, digits, `_`, `-` | `light<n>` | what the commands name it by; cannot change |
| `name` | text | `Light<n>` | |
| `type` | `point`, `spot`, `area`, `sun` | `point` | a point (or small ball) shining all around; a point light in a cone; a glowing rectangle or disc (soft light); parallel light from far away (no position) |
| `enabled` | bool | true | off: kept, lights nothing |
| `space` | `world`, `camera` | `world` | `camera`: `position` and `direction` are relative to the camera (x to the right, y up, z toward the viewer, from the eye): the light follows the view |
| `position` | [x, y, z] mm, within 10⁷ | [0, 0, 200] | where it is (not for `sun`) |
| `direction` | [x, y, z], not zero | [0, 0, -1] | where it shines (spot, area, sun); kept as a unit vector |
| `color` | sRGB [r, g, b], 0–1 | [1, 1, 1] | |
| `power` | 0–10⁶ | 5 (sun 2) | point, spot, area: watts (a 5 W point light 300 mm away gives 4.4 W/m² where it falls straight, about the default studio's key light); sun: its irradiance in W/m² |
| `size` | 0–10⁶ mm | 20 | point, spot: the ball's diameter (0: hard shadows); area: the width, or the disc's diameter |
| `size_y` | 0–10⁶ mm | 20 | area: the rectangle's height |
| `shape` | `rectangle`, `disc` | `rectangle` | area |
| `spot_angle` | more than 0, at most pi | pi/4 | spot: the cone's full angle |
| `spot_blend` | 0–1 | 0.15 | spot: how softly the cone's edge fades |
| `angle` | 0–pi/2 | 0.02 | sun: its disc's angular diameter (0: hard shadows) |

| Command | Fields | Result |
|---|---|---|
| `add_render_light` | the light's fields (`type` sets the default `power`), all optional; `id` when not the next free `light<n>` | `id`; undo step `Add Light <name>` |
| `edit_render_light` | `id`, the fields that change (`null`: the field's default) | `changed`; undo step `Change Light <name>` unless nothing changes |
| `delete_render_light` | `id` | undo step `Delete Light <name>` |

- At most 64 lights; ids are unique. Values out of range, unknown fields
  or kinds and unknown ids are refused with the light's place
  (``lights.light1.power must be between 0 and 1000000, got -1``);
  nothing changes then.
- The comparison of versions lists a light added or removed
  (`render.lights.light1 (none) -> Light1 (area)`) and its changed fields
  (`render.lights.light1.power 40 -> 60`). Reorient Design turns the
  lights with the design (`turn_lights`, `document/reorient.rs`).
- The model only keeps the lights; the rendered view and the final
  render light the design with them (`docs/rendering.md`, "Lights").

### Render output

The final render to an image file (File > Render Image and `mitcad-cli
render`, `docs/rendering.md` "Final render"): the render settings' fifth
section, `output`, with the same rules as the others
(`set_render_settings` with `"output": {...}`, null for a field's
default; saved when not the defaults, a file without it has the
defaults; compared field by field, `render.output.format png -> exr`).

| Field | Values | Default | |
|---|---|---|---|
| `output.width` | 16–16384 px | 1920 | the image's width |
| `output.height` | 16–16384 px | 1080 | the image's height with `aspect` `fixed` |
| `output.aspect` | `view`, `fixed` | `view` | `view`: as high as the view is in proportion (the command line, without a view, takes width x height); `fixed`: width x height, and the view shows the image's frame |
| `output.samples` | 1–65536 | 128 | samples per pixel (adaptive sampling can stop converged pixels earlier) |
| `output.time_limit` | 0–86400 s | 0 | stop after this long even before the samples are done; 0: no limit |
| `output.denoise` | bool | true | denoise once the samples are done |
| `output.transparent` | bool | false | an alpha channel instead of the background: only the bodies and their shadows (not for JPEG) |
| `output.format` | `png`, `png16`, `jpeg`, `exr` | `png` | PNG (8 or 16 bits) and JPEG as the view shows the render (exposure and view transform, sRGB); OpenEXR (half floats) the render's linear light without exposure and view transform, alpha premultiplied |
| `output.quality` | 1–100 | 90 | JPEG's quality |

- Width, height, samples, time limit and quality out of range are refused
  with the field (``output.samples must be between 1 and 65536, got 0``).
- The model only keeps these settings; the application and `mitcad-cli`
  render with them.

### Render shots

The cameras of the Render workspace's Frame stage
(`core/model-base/src/render_settings.rs`): each shot a named camera that
an image is rendered through, as a named view keeps one. The render
settings' `shots`, a list in the `render_settings` query (`[]` without
any), changed by commands of their own. Lengths in mm, Z up.

| Field | Values | Default | |
|---|---|---|---|
| `id` | letters, digits, `_`, `-` | `shot<n>` | what the commands name it by; cannot change |
| `name` | text, unique among the shots | `Shot<n>` | |
| `eye` | [x, y, z] mm, within 10⁷ | [0, -500, 0] | where the camera is |
| `target` | [x, y, z] mm, within 10⁷ | [0, 0, 0] | the point it looks at; not the eye |
| `up` | [x, y, z], not zero | [0, 0, 1] | upwards in the image; not along the line of sight |
| `perspective` | bool | true | a perspective projection; orthographic when false |
| `height` | more than 0, within 10⁷ mm | 200 | how much of the design the image shows: its height at the target |
| `display_state` | a Display State's name, or null | null | the bodies the image shows: those the state shows, without applying it; null, the design's ([Display States in renders and exports](#display-states-in-renders-and-exports)) |

| Command | Fields | Result |
|---|---|---|
| `add_render_shot` | the shot's fields, all optional (the workspace's Save Shot sends the view's camera); `id` when not the next free `shot<n>` | `id`; undo step `Add Shot <name>` |
| `edit_render_shot` | `id`, the fields that change (`null`: the field's default): `name` renames, the camera's fields move it (the workspace's Update to View) | `changed`; undo step `Rename Shot <old> to <new>` or `Change Shot <name>` unless nothing changes |
| `delete_render_shot` | `id` | undo step `Delete Shot <name>` |

- At most 256 shots; ids and names are unique. Values out of range,
  unknown fields, a camera that looks nowhere and unknown ids are refused
  with the shot's place (``shots.shot1: up must not be along the line of
  sight``); nothing changes then. `set_render_settings` has no `shots`,
  and `reset_render_settings` keeps them: they are cameras, not settings.
- They change no geometry and recompute nothing. The design file keeps
  them in `"render": {"shots": [...]}`, left out when there are none; a
  MitCad that does not know shots refuses a design with them. The
  comparison of versions lists a shot added or removed
  (`render.shots.shot1 (none) -> Hero`) and its changed fields
  (`render.shots.shot1.height 80 -> 120`). Reorient Design turns their
  cameras with the design, as it turns named views.
- The application renders a shot as it renders a named view: the Render
  workspace's Output stage renders the current shot, and Render All Shots
  renders each one after the other.

## Image references

Images placed in the design to model from, such as a photo of a part or a
scanned drawing (`core/model/src/document/image_references.rs`,
`core/model-base/src/image_header.rs`, `api/image_references.rs`): the
browser's Images folder. An image reference keeps the image file's bytes
(PNG, JPEG, BMP, WebP or HEIF, at most 32 MB and 32768 pixels on a side)
embedded in the design, no path; it changes no geometry, and every
command below is an undo step that recomputes nothing.

- **Its plane** is a [plane reference](core.md#references-to-geometry)
  (an origin plane, a construction plane, a planar face or a fixed plane)
  with an optional `occurrence` (the plane's UID path from the design
  root), as a section analysis'
  ([Analyses](construction-measure.md#analyses)). It is resolved at the
  timeline marker each time it is asked for, so the image follows its
  plane or face when the model changes; one whose plane is gone says why
  (`error`). Reorient Design turns it with the design: an origin plane
  becomes the one the turn takes it onto, frame included, so its centre
  and angle on the plane stay; a fixed plane turns. A reference does not
  follow an occurrence moved to another parent.
- **Its place** in the plane's frame: `center` (mm, `[x, y]` along the
  plane's x and y axes), `angle` (degrees, about the plane's normal,
  counter-clockwise seen from the side the normal points to) and `flip`
  (mirrored left to right). Seen from the normal's side, an image that is
  not flipped reads as in a picture viewer.
- **Its size** is `scale`, the size of a pixel (mm). A new image takes
  the size its file states (PNG's `pHYs`, JPEG's JFIF density, BMP's
  pixels per metre), else 96 pixels to the inch; `width` (mm) sets the
  scale from the image's width instead.
- **Pixels** are counted from the image's top left corner, `u` to the
  right and `v` down, `[0, 0]` to `[width, height]`.
- **Calibration** scales the image about its first point so that two
  points are a typed distance apart: the first point stays where it is.
- **Display:** `opacity` (0 to 1, a new image 0.5), its light bulb
  (`visible`), and `through`: drawn through the bodies (over them) instead
  of hidden behind them. The view never picks an image. `model_render`
  draws the images shown, and the decals, as the view does
  (`docs/mcp.md`, "Image references and decals").
- **HEIF** (`.heic`, `.heif`; `image_header/heif.rs`): the file's primary
  image, a still image coded with HEVC (an `hvc1` item, or a `grid` or
  `iden` of `hvc1` tiles), 8 to 10 bits per channel, with or without an
  alpha plane. Its `pixels` are the image as it is shown: the `ispe`
  size, then the transformations in the file's order (`irot` turns a
  quarter or three swap the width and height, `clap` crops, rounded;
  `imir` mirrors), which the application's decoder applies too. A HEIF
  file states no pixel size (96 to the inch). Refused with the reason:
  AVIF (AV1), other codecs (`coded as 'jpeg'`), an image sequence without
  a still image, a protected item, more than 10 bits per channel, a file
  cut short. The model keeps the file's bytes as they are; decoding the
  pixels is the application's, with the operating system's decoder
  (app/COMMANDS.md, "Image references"), and its Insert › Image Reference
  embeds a HEIF file as a PNG file of the upright image (`data`), so that
  the design opens where no HEIF decoder is.
- **The `.f3d` import** leaves canvases out (the stream decoder does not
  read their records or the images they keep).

| Command | Fields | Result |
|---|---|---|
| `insert_image_reference` | `path` (the image file) or `data` (its bytes, base64) and `file_name` (kept for the user; the path's own name with `path`); `plane`, `occurrence`; `at` (a design point the centre is put on, projected onto the plane; the plane's origin when left out) or `center`; `angle`, `flip`, `scale` or `width`, `opacity`, `through`; `name` (the next free `Image<n>` when left out) | `name`; undo step `Insert Image1`. Refused: a plane that is no plane at the marker, a file that is no image of those formats, `path` and `data` both, `scale` and `width` both, a size not greater than zero, an opacity outside 0 to 1, a name in use, other fields |
| `edit_image_reference` | `name`, and any of `plane` (a new plane without `occurrence` is in the root), `occurrence` (alone: the same plane in another occurrence), `center`, `angle`, `flip`, `scale` or `width`, `opacity`, `through`, `path` or `data` with `file_name` (another image in its place, at the same place and pixel size) | undo step `Edit Image1` unless nothing changes |
| `calibrate_image_reference` | `name`, `pixels` (two `[u, v]`) or `points` (two design points, projected onto the image's plane), `distance` (mm, greater than zero) | `scale`, the new size of a pixel; undo step `Calibrate Image1`. Refused: two points that are the same pixel |
| `set_image_reference_visible` | `name`, `visible` | undo step `Show Image1` / `Hide Image1` unless nothing changes |
| `rename_image_reference` | `name`, `new_name` | undo step `Rename Image1` |
| `delete_image_reference` | `name` | undo step `Delete Image1` |

| Query | Fields | Result |
|---|---|---|
| `image_references` | | per image, in the order they were inserted: `name`, `visible`, `plane`, `occurrence` (when it has one), `center`, `angle`, `flip`, `scale`, `opacity`, `through`, `file_name`, `format`, `pixels` (`[width, height]`), `size` (mm), `sha256` (of the file's bytes: the same image, the same digest), and `corners` (top left, top right, bottom right, bottom left, design coordinates) at the marker or `error` |
| `image_reference_image` | `name` | `name`, `format`, `pixels`, `sha256`, `data` (the file's bytes, base64) |
| `image_reference_outline` | `plane`, `occurrence`, `pixels`, and `at` or `center`, `angle`, `flip`, `scale` or `width` (96 to the inch when neither) | `corners`: where an image of that many pixels would lie (a panel's preview); `center`: its centre in the plane's frame (`at` projected onto the plane: a panel's X and Y) |
| `image_info` | `path` | `format`, `pixels`, `pixel_size` (mm: the file's, else 96 to the inch), `stated` (whether the file states it), `size` (mm) |

```json
{"cmd": "insert_image_reference", "path": "plan.png", "plane": "xy", "at": [0, 0, 0]}
{"cmd": "calibrate_image_reference", "name": "Image1", "pixels": [[112, 640], [1530, 640]], "distance": 450}
{"cmd": "edit_image_reference", "name": "Image1", "opacity": 0.35, "through": true}
```

The design file keeps them as `"image_references"`, each with its
settings (`visible` left out when shown, `center`, `angle` and `flip`
when not zero) and `image`: `{format, width, height, data}` (`data`
base64); a file whose bytes are not the image its fields say, or with a
name twice, is refused. They are left out when there are none.

Classes: `insert_image_reference` and `edit_image_reference` are the
model's own unless they name a `path`, then file IO
(`command_class_with`); `image_info` reads a file. Tests:
`image_header::tests` (the four formats' sizes and densities, files
refused), `image_header::heif::tests` (HEVC images turned, grids cropped
and mirrored, AVIF, other codecs, 12 bits, sequences, files cut short
and too large refused), `document::image_references::tests` (pixels and
places, corners turned and flipped), `analysis::image_reference_tests`
(inserted, calibrated by pixels and by points, edited, hidden, renamed,
deleted and undone; following a face; a file read by its path; saved and read back; a HEIF photo inserted upright, saved and
read back, its `image_info`, and HEIF files refused),
`tools/ui-image-references-test.sh` and
`tools/ui-windows-image-references-test.ps1`.

### Trace Image

An [image reference](#image-references) that lies on a sketch's plane,
or on a plane parallel to it, traced into the sketch's own curves:
ordinary lines, arcs, circles and splines that can be edited,
dimensioned and profiled at once (closed outlines make profiles). One
undo step, `Trace Image into Sketch1`; the image is not changed.

| Command | Fields | Result |
|---|---|---|
| `trace_image_reference` | `name` (the image reference), `sketch`; `mode` (`whole`, the default, `region`, `magnetic` or `corridor`) with its inputs; the settings below | the sketch edit's fields (`entities`, `constraints`, `status`, …), `curves` (the curves made, `c<n>`, path by path), `relations` (horizontal, vertical and tangent relations added), `lines`, `arcs`, `circles`, `splines`, `loops` (closed outlines), `deviation` (mm: the largest distance of a traced point from its curves), `tolerance`, `least_size`, `pixel_size` (mm, the image's pixel in the sketch), `detected` (what `auto` chose, or null), `level` (the ink's level used, 0 to 1), `left_out` (outlines and lines smaller than the least size), `warnings`, `notes` |

| Query | Fields | Result |
|---|---|---|
| `image_reference_trace` | the command's | `curves`: per traced path `{closed, curves}`, each curve `{type: line, start, end}`, `{type: arc, center, start, end, ccw}`, `{type: circle, center, radius}` or `{type: spline, control, knots, closed}` in the sketch's coordinates; `paths`: the traced paths before fitting, `{points, closed}`; and the counts and settings as the command's. Changes nothing (a tool's live preview) |

Every place is in the sketch's coordinates (mm).

- **`whole`**: every outline (or middle line, or edge) of the image.
- **`region`**: only what lies inside `box` (two opposite corners along
  the sketch's axes), `polygon` (its corners) or `strokes` (polylines
  painted `brush_width` mm wide); an outline that leaves the region is
  cut where it leaves.
- **`magnetic`** (live wire): `points`, at least two, in order; `closed`
  runs back to the first. Each point moves to the strongest edge within
  six of the image's pixels, and between neighbouring points the path
  follows the strongest edge: the least-cost path over the pixels, an
  edge pixel costing little and a strong gradient less than a weak one.
- **`corridor`**: the polyline `corridor` brushed `brush_width` mm wide.
  When the ink inside the corridor is one thin stroke (narrower than half
  the brush, meeting the corridor's sides only where it enters and
  leaves) that joins its two ends, its middle line; else the one edge
  that runs inside the corridor from its start to its end (refused when
  the path found runs mostly off edges).

What the whole image or a region is traced into, `detect`:

- `outline`: the ink's outlines at a brightness `level` (0 black to 1
  white; Otsu's level when left out), by marching squares between the
  pixels' centres: closed loops at sub-pixel places. The ink is the
  darker side unless the darker pixels are most of the image (a light
  drawing on a dark ground); the image's border counts as paper, so ink
  that runs off the image is closed along it.
- `centerline`: the middle lines of thin strokes (the ink thinned to
  lines one pixel wide, after Zhang and Suen), as chains between their
  ends and where they branch; chains that meet share their end point.
- `edges`: the image's edges after Canny (Gaussian smoothing, Sobel's
  gradient, thinning to its ridge at sub-pixel places, two contrast
  thresholds with hysteresis), for a photo.
- `auto` (the default): `centerline` when the ink is thin strokes (twice
  its area over its border, about a stroke's width, at most eight
  pixels), else `outline`.

The settings:

| Field | Default | What it does |
|---|---|---|
| `tolerance` | 1.5 pixels | Straightness: the largest distance of the curves from the traced path (mm, at least half a pixel). Small follows the pixels closely, large gives long straight lines and wide arcs |
| `corner_angle` | 30 | Degrees: where the path turns more sharply than this within a short stretch (two pixels or the tolerance on each side, the turn gathered at one place), a corner is kept sharp |
| `curves` | `lines_arcs` | `lines_arcs`: lines, arcs and circles only; `splines`: a stretch between corners whose lines and arcs have three arcs in a row (a freeform curve) becomes one cubic spline fitted within the tolerance; fillets and slots stay lines and arcs |
| `least_size` | 10 pixels | mm: loops whose bounding box is smaller on both sides, and open lines shorter, are left out (`left_out`) |
| `sensitivity` | 0.5 | Edges (the `edges`, `magnetic` and `corridor` modes): the brightness step an edge needs, from 0.5 at 0 to 0.02 at 1 |
| `level` | automatic | The ink's level for `outline` and `centerline` |
| `constraints` | true | Relations where they are evident: a line within three degrees and the tolerance of the sketch's horizontal or vertical is constrained so; an arc or spline that joins its neighbour smoothly (no corner, within ten degrees) is tangent to it; a closed spline is smooth where it closes. Neighbouring curves share their end points always. When the sketch does not solve with the relations, the curves are added without them and a warning says so |

The fit (`core/sketch/src/trace_fit.rs`): a closed path whose points all
lie within the tolerance of one circle is a circle. Otherwise the path is
cut at its corners, and each stretch between them into runs from its
start on, each as long as a straight line between its ends or an arc
through its ends (its centre on their bisector) stays within the
tolerance of every point; the arc is taken where it reaches clearly
further. A line is then the best line through its points (total least
squares); two lines meeting at a corner end where they cross; a line and
an arc that join smoothly end where the line touches the arc's circle,
both fitted without the few points a run reaches past its curve. A closed
path without corners starts where it bends most, and once more inside its
last piece when that piece and its first are one line or arc.

Images: PNG (every colour type, depth and interlacing), BMP (1 to 32
bits, RLE) and JPEG (baseline and progressive) are decoded by the model itself
(`core/image-trace`); colours count by their brightness, transparent
pixels as white paper. A WebP or HEIF image is refused in words
(insert it as a PNG or JPEG image). An image of more
than 16 million pixels is traced whole at a whole fraction of its size (a
note says so); a region, the magnetic path and a corridor are traced at
full size in the part of the image around them.

Refused in words: an image reference or a sketch that is not there, an
image on a plane that is not parallel to the sketch's ("the image does
not lie on the sketch's plane or a plane parallel to it"), a mode without
its inputs, a tolerance or brush width not greater than zero, a
sensitivity or level outside 0 to 1, a corner angle outside 1 to 179
degrees, and a trace that finds nothing ("the image has no outlines or
lines to trace", "the region holds no outlines or lines to trace", "no
edge was found between the points", "no edge or stroke runs along the
corridor"; for the whole image and a region, followed by "all it has
(holds) is smaller than the least size" when that is why).

```json
{"cmd": "trace_image_reference", "name": "Image1", "sketch": "F2"}
{"cmd": "trace_image_reference", "name": "Image1", "sketch": "F2", "mode": "region", "box": [[0, 0], [60, 40]], "tolerance": 0.2}
{"cmd": "trace_image_reference", "name": "Image1", "sketch": "F2", "mode": "magnetic", "points": [[0, 0], [40, 0], [40, 25]], "closed": true}
{"cmd": "trace_image_reference", "name": "Image1", "sketch": "F2", "mode": "corridor", "corridor": [[0, 5], [30, 6], [60, 5]], "brush_width": 4}
```

The sketch's **Trace Image** command (`sketch.trace_image`, app/COMMANDS.md
"Trace Image") previews the command with its panel's settings and keeps
it on OK; the live piece of its magnetic path, from the last point to the
pointer, is `image_reference_trace` with two `points`, `least_size` 0 and
`constraints` false, read at each move of the pointer. The image decoded
last is kept by its format and its file's SHA-256, so that tracing the
same image again does not decode it again.

Classes: both are the model's own. Code: `core/image-trace` (decoding,
edges, outlines, middle lines, the live wire, corridors),
`core/sketch/src/trace_fit.rs` (the fit and its insertion),
`core/model-commands/src/document/image_trace.rs` (the image's pixels in the
sketch, the request), `core/model-api/src/image_references.rs`. Tests:
`core.image-trace` (synthetic images: a square's and a circle's outlines,
a thin pen's frame, edges, regions, the live wire, corridors, the
decoders), the sketch crate's `trace_fit_2674_tests.rs` (a square, a
circle, an L with a fillet, a wavy outline with and without splines, the
corner angle, the insertion), `core/model-tests/analysis`
(`image_trace_tests.rs`: an image reference traced into a sketch through
the API, a closed profile), `tools/cli/tests/trace_image_profile.json`.

## Decals

An image put on a face of a body, such as a label, a logo or a warning
sign (`core/model/src/document/decals.rs`, `api/decals.rs`): the
browser's Decals folder. A decal keeps the image file's bytes embedded in
the design as an [image reference](#image-references) does (the same
storage and header reading: PNG, JPEG, BMP, WebP or HEIF, at most 32 MB
and 32768 pixels on a side), no path; a PNG's transparency is kept. It
changes no geometry, and every command below is an undo step that
recomputes nothing.

- **Its face** is a face reference (`{"body", "face"}`, see
  [References to geometry](core.md#references-to-geometry)) with an
  optional `occurrence` (the body's UID path from the design root). A
  face that unrolls flat takes a decal: a planar, cylindrical or conical
  face, and a general cylinder or cone (a face whose straight lines run
  side by side or meet in one point). The face is found again by its
  topological name at the timeline marker each time the decal is asked
  for (a face renamed by a sketch change is followed, as references
  are), so the decal follows it when the model changes; one whose face is
  gone keeps its settings and says why (`error`) until it is put on
  another face. The `occurrence` follows the edits that move the body's
  occurrence or the body: Reparent Occurrence, `move_to_component` (also
  with an explicit `destination`) and `move_history_into_component`, a
  linked design that comes back with its root and Save Component as
  Design with Replace.
- **The face's coordinates** (mm): on a planar face its plane's frame
  (the model origin projected onto the plane is the origin, the default
  x axis, as a sketch on the face has it), turned so that its normal
  points out of the material; on a cylindrical or conical face its
  development, as a sketch on such a face has it
  ([sketches on curved faces](sketch-geometry.md#sketches-on-round-faces)):
  `x` around the axis from the reference direction across it (the model
  X axis, else Y), to the right seen from outside, and `y` along the axis
  counted towards +Z (else +Y, else +X) from the face's low end (a cone's
  other end when the low end is its apex); on a general cone or cylinder
  its development with the origin at the face's middle
  ([Tapers, Emboss offsets and decals on general cones and cylinders](sweeps-surfaces.md#sketches-on-general-cones-and-cylinders)).
  On a curved face the decal is wrapped: its width is measured along the
  developed face. These are the coordinates of the face's component, so
  `move_to_component` into an existing component placed elsewhere (an
  explicit `destination`), which rebuilds the moved bodies in the
  destination's coordinates, rewrites the `center` and `angle` of the
  decals on their faces in the same undo step: the decals lie where they
  lay, the same way round.
- **Its place:** `center` (`[x, y]` in the face's coordinates), `angle`
  (degrees, about the face's normal, counter-clockwise seen from outside
  the material) and `flip` (mirrored left to right). Seen from outside
  the material, a decal that is not flipped reads as its image does in a
  picture viewer. A decal on a planar face keeps its place on the plane
  when the face grows.
- **Cut at its face's edges:** a decal is drawn only on its face. The
  part of it outside the face's boundary (its outer and inner loops, in
  the face's coordinates, on a curved face along its development) is not
  drawn, in the view, the Render workspace and rendered images; its place
  and size stay as they are, so that it comes back whole where the face
  grows under it. A face's seam does not cut it.
- **Its size:** `width` and `height` (mm, along the face). With
  `lock_aspect` (true by default) they keep the image's proportions: a
  width given sets the height, a height given the width (both given must
  agree), another image keeps the width; without it each is set alone. A
  new decal is as wide as its file states (as an image reference's size),
  else 96 pixels to the inch. A decal more than once around a closed face
  is refused: on a cylinder by its extent around the axis (`the decal is
  70.000 mm wide around the cylindrical face, more than once around it
  (62.832 mm)`), on a cone by its angle about the apex of the developed
  face, a fan of `360° × sin(half angle)`, given along the developed face
  at the decal's widest row (`the decal is … mm wide around the conical
  face at its widest row, more than once around it (… mm there)`); one
  over the cone's apex goes all the way around (`the decal covers the
  conical face's apex, more than once around the face`).
- **Display:** `opacity` (0 to 1, a new decal 1) times the image's own
  alpha, and its light bulb (`visible`). The application draws a decal on
  its face, lit as the face is and hidden where the bodies hide it; a
  click on it picks its face.

| Command | Fields | Result |
|---|---|---|
| `insert_decal` | `path` (the image file) or `data` (its bytes, base64) and `file_name` (kept for the user; the path's own name with `path`); `face`, `occurrence`; `at` (a design point: the decal's centre is the face's point nearest to it; the face's origin when left out) or `center`; `angle`, `flip`, `width`, `height`, `lock_aspect`, `opacity`; `name` (the next free `Decal<n>` when left out) | `name`; undo step `Insert Decal1`. Refused with the reason: a reference that is not a face of a body (`a decal goes on a face of a body`), a face that is not there at the marker, a face that does not unroll flat (`a decal goes on a planar, cylindrical or conical face; face … is a sphere`, `a decal goes on a face that unrolls flat; this face bends in two directions`, `… twists along its straight lines`, `a decal goes on a face whose straight lines meet in one point or run side by side; this face's do neither`), a file that is no image of those formats or larger than 32 MB, `path` and `data` both or neither, a size not greater than zero, a width and height that do not keep the proportions with Lock Aspect, an opacity outside 0 to 1, more than once around a closed face, a name in use, other fields |
| `edit_decal` | `name`, and any of `face` (a new face without `occurrence` is in the root), `occurrence` (alone: the same face in another occurrence), `center`, `angle`, `flip`, `width`, `height`, `lock_aspect`, `opacity`, `path` or `data` with `file_name` (another image in its place, at the same place and width) | undo step `Edit Decal1` unless nothing changes; a decal whose face is gone takes edits of its settings |
| `set_decal_visible` | `name`, `visible` | undo step `Show Decal1` / `Hide Decal1` unless nothing changes |
| `rename_decal` | `name`, `new_name` | undo step `Rename Decal1` |
| `delete_decal` | `name` | undo step `Delete Decal1` |

| Query | Fields | Result |
|---|---|---|
| `decals` | | per decal, in the order they were inserted: `name`, `visible`, `face`, `occurrence` (when it has one), `center`, `angle`, `width`, `height`, `lock_aspect`, `flip`, `opacity`, `file_name`, `format`, `pixels` (`[width, height]`), `sha256` (of the file's bytes), and at the marker `surface` (`plane`, `cylinder`, `cone`, `general_cylinder` or `general_cone`), `corners` (top left, top right, bottom right, bottom left, design coordinates) and `mesh`, or `error` |
| `decal_image` | `name` | `name`, `format`, `pixels`, `sha256`, `data` (the file's bytes, base64) |
| `decal_outline` | `face`, `occurrence`, `pixels`, and `at` or `center`, `angle`, `flip`, `width`, `height`, `lock_aspect` (true when left out), `default_width` (the width without `width` or `height`, mm; 20 when left out); `opacity` is taken and not used | where a decal of an image that many pixels large would lie (a panel's live result): `surface`, `center` (`at` taken onto the face: a panel's X and Y), `size` (`[width, height]`, mm), `corners`, `mesh` |

**The mesh** (`mesh`) is a grid of points of the decal on its face, in
design coordinates: `columns` and `rows` pieces, `points` row by row from
the image's top row to its bottom row, each row from its left column to
its right column (`(columns + 1) × (rows + 1)` points), with `normals`
(the face's, out of the material) and `uvs` (`[u, v]`: `u` from 0 at the
image's left edge to 1 at its right edge, `v` from 0 at its top edge to 1
at its bottom edge; a flipped decal's left edge lies on the right). A
decal on a plane is one piece; on a curved face a piece spans at most 6
degrees about the axis where the face curves (a cylinder curves only
around its axis; on a general cone or cylinder 6 degrees of the face's
tightest bend under the decal), at most 64 pieces a side. After the
grid's points come the points where the face's edges cut it, with their
normals and `uvs`; `triangles` (`[i, j, k]` indices of `points`,
counter-clockwise seen from outside the material) cover the part of the
grid on the face, the part the application draws: the grid's two
triangles per piece where a piece lies wholly on the face, its cells on
the face where an edge crosses it, none where it lies off the face. `cut`
is true when part of the decal lies off its face. A face whose edges the
kernel does not give is not cut.

```json
{"cmd": "insert_decal", "path": "label.png", "face": {"body": "F1.b0", "face": "F1:top"}, "at": [20, 20, 20], "width": 30}
{"cmd": "edit_decal", "name": "Decal1", "angle": 90, "flip": true, "opacity": 0.8}
{"cmd": "edit_decal", "name": "Decal1", "lock_aspect": false, "height": 12}
```

The design file keeps them as `"decals"`, each with its settings
(`visible` and `lock_aspect` left out when true, `opacity` when 1,
`center`, `angle` and `flip` when not zero) and `image`: `{format, width,
height, data}` (`data` base64); a file whose bytes are not the image its
fields say, or with a name twice, is refused. They are left out when
there are none.

**Exports:** the `export` command's files leave decals out: when shown
decals lie on the bodies written, the `warnings` of a format that carries
colours (3MF, USDZ, STEP, IGES, OBJ and URDF) say so
(`decals are not written to USDZ files: Decal1 left out`); STL and BREP
files hold shapes alone and say nothing. glTF files
are imported by the model (`import_file`) and written by the
application, not by `export`
([app/COMMANDS-2.md](../../../../app/COMMANDS-2.md), "glTF files").

Classes: `insert_decal` and `edit_decal` are the model's own unless they
name a `path`, then file IO (`command_class_with`). Tests:
`core/model-tests/analysis/src/decal_tests.rs` (a decal on a block's top
following the top when the block grows, turned, flipped, resized with and
without Lock Aspect, hidden, renamed and deleted as undo steps; one
wrapped onto a rod's side keeping its width around it when the rod grows
thicker; saved with its bytes and read back the same; a face that is gone
giving the reason; a decal cut at a block's top's edge and
whole when moved onto it; one more than once around a cone refused with
the reason and one cut at the cone's low end), the model's own tests in
`decals.rs` (the grid on a plane and a cylinder, Lock Aspect, a decal cut
at a planar face's edge, flipped or not, at a cylinder's end and not at
its seam, also half a turn away, and on a cone: once around at most and
cut at its low circle) and `decals/cut.rs` (pieces cut at outer and inner
loops, turned, and on a cylinder across its seam and where it is
unrolled), and the UI test `tools/ui-scripts/decal.mitcad-ui`
(app/COMMANDS.md, "Decals").

## Comments

Notes pinned to the model that point an AI agent at the right place
(`core/model/src/document/comments.rs`, `api/comments.rs`): the user
marks a face, edge, feature or point with "make this hole an M6 thread",
the agent (MCP or the chat panel) reads the open comments, does the work
and marks each addressed with what it did, and the user resolves them.
They are not [annotations](drawing-annotations.md#annotations), which are
dimensions and notes of the design itself. Each change is an undo step of
its own that recomputes nothing.

| Field | Meaning |
|---|---|
| `id` | `C1`, `C2`, …: the next one is one past the largest ever used, so an id is not given again within the design (a design whose comments were all deleted starts again at `C1` when it is opened again). |
| `text` | what is asked, trimmed; not empty. |
| `target` | what it is pinned to (below), stored as given: names trimmed, the root's `component` and an empty `occurrence` left out. |
| `status` | `open`, `addressed` (the work is done, with a `resolution`) or `resolved` (the user accepted it). |
| `component` | only where it is about a whole component (`add_component_todo`, `pin_todo_to_component`): that component. `target` is then `{"design": true}`; `label` is the component's name, and `place` the middle of its bodies, its origin without one. |
| `orphaned` | the target is not found at the timeline marker (a feature removed the face, the feature was deleted or rolled back): the comment stays, at its last known `place`, until the target is found again or it is retargeted. A flag, not a status. |
| `author` | `user`, or an MCP client's name (`claude-code`): the MCP layer writes its client's name on every comment command, so a client cannot pose as the user. Left out in a command: `user`. |
| `resolution`, `addressed_by` | what was done and who wrote it, set by `address_comment`; kept when the comment is reopened, until the next address replaces them. |
| `replies` | `{"author", "text", "created"}` each, in order, with `attachments` where it has images. |
| `created` | when it was written, UTC `YYYY-MM-DDTHH:MM:SSZ`. |
| `attachments` | the comment's images, listed where it has any; see *Images* below. |

**Targets** take the field names of the `measure` query's picks:

| `target` | Pinned to | `label` | `place` |
|---|---|---|---|
| `{"feature": "F7"}` | a timeline feature, while it is in the timeline (also rolled back or suppressed) | its name, `Hole1` | its first body's (`F7.b0`) box centre; null without one |
| `{"body": "F2.b0", "occurrence": "O1/O4"}` | a body | its name, `Body1` | its box centre |
| `{"body": …, "face": "F2:side(…)", "occurrence": …}` | a face by topological name, or its pieces after splits | `Body1 › Extrude1 side face` (the feature that made the face and its role) | a planar face's middle on its plane (as `measure` gives it), else its box's middle |
| `{"body": …, "edge": "E{…}", "occurrence": …}` | an edge | `Body1 › edge` | its middle, else a straight edge's ends' middle or a circle's centre |
| `{"body": …, "vertex": "V{…}", "occurrence": …}` | a vertex | `Body1 › vertex` | its point |
| `{"sketch": "F1", "curve": "c4"}`, `"point": "p3"`, `"constraint": "k2"`, `"dimension": "k5"` | a sketch's curve, point, constraint or dimension (constraints and dimensions share the `k` numbers) | `Sketch1 › line c4`, `Sketch1 › point p3`, `Sketch1 › horizontal k2`, `Sketch1 › dimension k5` | the middle of the points it uses as the sketch last solved |
| `{"parameter": "width"}` | a parameter, by its name: a rename (`rename_parameter`, or a value slot's `name = expression`) rewrites the target in its own undo step, so the comment follows it and is not orphaned | its name | null |
| `{"at": [x, y, z], "component": "C3", "occurrence": "O1/O4"}` | a free point in its component's coordinates (`component` empty or left out: the root), following the occurrence as an annotation's `at` does | `Point` | the point placed |
| `{"design": true}` | the whole design: a request about the design as a whole, also in an empty design before any geometry; alone (no other field, no `occurrence`); always found, so never orphaned; `false` is no target | `Design` | null |
| `{"cam_setup": 1}`, `{"cam_operation": 4}` | a CAM setup or an operation, by its `id` in `cam_setups`; alone. Ids are not given again, so a renamed or moved one keeps its comments, and a copy of an operation has none | its name, `Pocket 1` | null |
| `{"cam_pattern": 4}` | the toolpath pattern an operation is in, by that operation's id (a pattern has no id); alone. When the operation leaves the pattern, the target names another of its operations in the same undo step | its name, `Pattern 1` | null |

`occurrence` is optional as in `measure`: left out, the root's, or the
owner's only placement. In a component placed more than once, a target
without one is on every copy: `places` lists them all, `place` is the first.
`place` is mm in the design's (root's) coordinates at the marker, where a
pin goes. A target is refused when it is added or retargeted unless it is
found at the marker (`the comment's target: the face F2:end(…) is gone
from Body1`, `the feature F9 is gone`, `c99 is gone from Sketch1`,
`Extrude1 is no sketch`, `the parameter depth is gone`, `the component C5
is gone`, `the operation 9 is gone`), or when its fields are no target (`a
target is {"feature"}, …, or {"design": true}`).

| Command | Fields | Result |
|---|---|---|
| `add_comment` | `text`, `target`, `author` (default `user`), optional `attachments` (images, below) | `id`, and `attachments` (the images' ids) when it has images; undo step `Add Comment C1` |
| `edit_comment` | `id`; `reply` (optional: the reply to edit, from 1 as the `comments` query lists them; left out: the comment itself); at least one of `text` (the new text, trimmed, not empty; left out, the text stays), `attachments` (images to attach after the ones it keeps, as `add_comment` takes them) and `remove_attachments` (images of that comment or reply to remove, `["A2"]`, each one it has, once) | `changed` (false when nothing changes: the same text, nothing removed or attached), and `attachments` (the new images' ids, the next ones of the design's sequence) when it attached any; undo step `Edit Comment C1` or `Edit Reply to C1`, none when nothing changes |
| `reply_comment` | `id`, `text`, `author`, optional `attachments` | `reply` (its number from 1), and `attachments` when it has images; undo step `Reply to C1`; the status stays |
| `retarget_comment` | `id`, `target` | `changed`; clears `orphaned` and takes the new target's place (none for a parameter or the whole design, never the old target's); undo step `Retarget C1`, none when nothing changes |
| `address_comment` | `id`, `resolution` (not empty), `author` | status `addressed` with its `resolution` and `addressed_by`; undo step `Address C1`, none when it is addressed so already. A resolved comment is refused (`C1 is resolved: reopen it first`) |
| `resolve_comment` | `id` | status `resolved` (from open or addressed); undo step `Resolve C1`, none when resolved already. An MCP client's is refused unless *Preferences › AI Assistants › Agents may mark to-dos done* is on (the MCP layer's check; the model does not know who calls) |
| `reopen_comment` | `id`, optional `text` (a reply saying why) and `author` | status `open`; undo step `Reopen C1`. An open comment without a `text` changes nothing; with one it gets the reply |
| `delete_comment` | `id` | undo step `Delete Comment C1`; its id is not given again |
| `remove_comment_attachment` | `comment`, `id` (`A2`) | the image goes from the comment or the reply it is on (the image viewer's Remove Image); undo step `Remove Image`; its id is not given again |

| Query | Fields | Result |
|---|---|---|
| `comments` | `status` (optional: `"open"`, or a list `["open", "addressed"]`), `target` (optional: only comments on that target, compared as stored) | `comments`: each as above with `label` and `place` as its target is found now (for an orphan its last known place, `label` from what is left of the target, and `error`, why it is gone), `orphaned`, `resolution` (null until addressed) and `addressed_by` once addressed, and the images' fields (`attachments`, no bytes); `open`: the number of open comments in the design, whatever the filters; `revision`: a number that grows whenever the comments as listed change (a command, an image attached or removed, an effective edit, undo, redo, a target found elsewhere or gone) and stays while they do not, for a client to tell whether to read them again |
| `comment_attachment` | `comment`, `id` | an image's fields (below) with `comment` and `data`, the file's bytes in base64, as they were attached. Through MCP's `model_query` the bytes come as an image block with its `mimeType` instead of `data` |

**Editing.** A comment or one of its replies is edited after it was
written, whoever wrote it (the user or an agent): its text changed,
single images removed and new ones attached, in one command and one undo
step. Everything is checked before anything changes: a refusal leaves the
comment as it was, makes no undo step and uses no image id. The
refusals: `C1 has no reply 3 (replies are numbered from 1)`, `a comment
needs a text`, `a reply needs a text`, `C1 has no image A2`, `reply 1 of
C1 has no image A1`, `image A2 is removed more than once`, and without
any change asked `an edit gives a new text, images to attach or images to
remove`. Replacing an image is removing it and attaching another in the
same edit. What stays: the author and the time of the comment or reply,
its target and place, its other replies, the status and the resolution
(an addressed comment stays addressed after its text changes; opening it
again is `reopen_comment`'s), and the images kept, with their ids and
bytes. MCP passes the command as given (an edit names no author), and an
effective edit grows the `comments` revision, so a subscriber of
`mitcad://comments` hears of it.

```json
{"cmd": "edit_comment", "id": "C1", "reply": 1, "text": "Like this one",
 "remove_attachments": ["A2"],
 "attachments": [{"data": "<base64>", "name": "better.png"}]}
→ {"changed": true, "attachments": ["A6"]}
```

(`{"cmd": "edit_comment", "id": "C1", "text": "…"}` changes the comment's
text and answers `changed` alone.)

**Arrays.** Several commands in one array are each their own step, as any
array's; MCP's `model_command` merges an array's steps into one
(`merge_undo`), so an agent's model change and its `address_comment` in
one array undo and redo together.

**Orphans.** After every command (also undo and redo) the API finds every
comment's target at the marker and keeps what it found in the design
without an undo step or a new revision: a target found keeps its `place`
as the last known one and is no orphan; one gone is `orphaned` and keeps
its place. Undo takes back a state as it was then (a face the undone
feature removed is found again). A deleted setup, operation or toolpath
pattern leaves its comment as an orphan whose `label` is the last name it
had (kept with the comment as `last_name`). The edits that change occurrence paths
or body ids carry the targets along in their own undo step: Reparent
Occurrence (a path through the occurrence goes its new way), Move
Features into a Component and Move History into Component (a body that
went, where a path placed it, goes on through the new occurrence; with an
explicit `destination` it takes the destination's path) and Save
Component as Design with `replace` (the component's bodies, faces, edges
and vertices by their new names). Reorient Design turns the comments'
points and places with the design (`turn_comment`, `document/reorient.rs`).

**Images.** A comment and each reply may carry images: a picture of the
place, marked up, or of the result (an agent's too). `add_comment`,
`reply_comment` and `edit_comment` take `attachments`, `[{"data":
"<base64>", "name": "capture.png"}]`: each a PNG or JPEG file of at most
4 MB (`the image is 5.2 MB, more than the 4 MB a comment's image may
be`; `only PNG and JPEG images can be attached, and this one is BMP`;
`image 2: …` for the second of several), its `name` cut to the file's
name (`image.png` when none). The images come with their comment or reply
in its one undo step. A refused image refuses its command: nothing of it
is added. Each is listed as:

| Field | Meaning |
|---|---|
| `id` | `A1`, `A2`, …: one sequence for the design's images, one past the largest ever used, so an id is not given again within the design and stays the image's while it is there. |
| `media_type` | `image/png` or `image/jpeg`. |
| `width`, `height` | in pixels, from the file's header. |
| `bytes` | the file's size. |
| `sha256` | the file's SHA-256, hex. |
| `name` | the file's name, no folders. |

**The file.** `comments` (each with its stored fields and `place`, the
last known one; `"orphaned": true` only for an orphan; `last_name` only
with a target of the CAM) and `next_comment` where it is not one past the
largest id listed; a design without comments leaves both out. Builds without comment support handle these as
[fields of a newer MitCad](documents.md#fields-of-a-newer-mitcads-design).
An id twice, an empty text, author, resolution or reply, or fields that
are no target are refused on load, in words as the application shows it
(`a comment is damaged: its text is empty`), with the field and the ids
as the error's detail for agents and the log (`comments[1] (C2): the text
is empty`); a target that is not found loads as an orphan. A build that
does not know comments on the whole design refuses a design with one
(`design` is an unknown field of a target), as it refuses a feature type
it does not know; there is no compatibility layer. So does one that does
not know the targets of the CAM (`cam_setup`, `cam_operation`,
`cam_pattern`) with a design that has a comment on one; a design without
such a comment is written as before.

The images are kept apart from the comments, in `comment_attachments`, in
the comments' order: `{"comment": "C1", "reply": 2, "id": "A3", "name":
"capture.png", "image": {"format": "png", "width", "height", "data"}}`
(`reply` the reply's number from 1, left out for the comment's own image;
`data` the file in base64), and `next_comment_attachment` where it is not
one past the largest id listed. On load each must be on a comment and a
reply of the file, its bytes a PNG or JPEG of the format and size its
fields say and within the limit, each id once; the refusal says it in
words (`an image of a comment is damaged: the image is a 2 × 2 png file,
not the 3 × 2 png it says`), its detail names the field and the ids
(`comment_attachments[0]: image A1: …`). A build without images handles
both as [fields of a newer MitCad](documents.md#fields-of-a-newer-mitcads-design):
it opens the design with the comments and their text, and saving over it
drops the images.

Code: `core/model/src/document/comments.rs` (`Document::edit_comment_entry`,
`CommentEdit`), `core/model-api/src/comments.rs`,
`core/mcp/src/schemas/data.rs` (the schemas). Tests:
`core/model-tests/analysis/src/comment_tests.rs` (add, reply, address,
resolve, reopen and delete with their undo steps and the filters; every
kind of target with its label and place, and the refusals; undo, redo and
`revision`; saved and read back; an orphan after a shell removes its
face, and retargeting; a comment on the whole design in an
empty design through every command, model changes, a save and a reload;
images on a comment and a reply, removed, undone and redone, saved and
read back, bytes that do not match refused on load, an image over the
limit refused, and the query's bytes equal to the stored ones),
`core/model-tests/api/src/comment_edit_3549_tests.rs` (text-only,
image-only and combined edits of a comment and of a user's and an agent's
reply, undo and redo, refusals leaving the entry intact, ids after saving
and reading back, the revision and a live MCP subscriber),
`core/model-tests/cam/src/comments_7223_tests.rs` (comments on a setup, an
operation and a toolpath pattern: renamed, copied, deleted and undone,
saved and read back), `document::comments::tests` (the targets' forms, the
ids), `document::comments_cam::tests` (a pattern followed by its
operations).

## Notebook

Pages of Markdown kept in the design, for each component (the root
included), that say why the design is as it is and what still has to
change. They hold to-dos, links into the model, values, pictures and files.
Each change is one undo step.

**To-dos.** A to-do is a line of a page and a comment at once: `- [ ] Make
the rib 3 mm ^C12` is comment `C12`. The line has its text and its state
(`[ ]` open, `[?]` addressed, `[x]` resolved), the comment everything else,
and the two never disagree, whichever is changed. The marker `^C12` ties
them; the application never shows it. A checkbox written without one gets a
new comment on the whole design. A comment that no page names has its line
on the `To-dos` page of the component it is about. A line the user deletes
deletes its comment; one an agent leaves out moves to the To-dos page. An
agent's `[x]` becomes `[?]` unless the user lets agents mark to-dos done. A
page with `todos: off` in the properties at its top keeps its checkboxes as
plain ones. A comment of several lines goes on indented under its line.

**Links.** `[[Rib 3]]` links to an item by its name, `[[Rib 3|this rib]]`
with words of its own; `![[Width]]` shows a parameter's value, a property
(`![[Mass]]`, `![[Bracket/Mass]]`) or a picture in place.
`[[Bracket/Hole 1]]` names an item of another component. The name is looked
up in the page's own component first. What a link is about is kept beside
the text, so a rename rewrites the link in its own undo step, and a link
whose item is deleted is broken for good (Undo mends it). A link may be
written before its page is there: the new page, or the page that gets the
name, ties it. A name that several
items have is not guessed: the link's `state` is `several` until a command
gives its target in `links`. A link in a comment's text is tied by the
comment's command, as one of its line on the page.

After an edit a link is known again by its place: a line that stayed keeps
its links, also where it moved, and in a changed line the words around a link
tell. Where that leaves open which of two items a link was about, it has no
target and is `several`. An entry of `links` is for the link at its `line`
(from 0, in the page's new text) and `column` (in UTF-16 units), as the
`links` of `notebook_page` have them; `line` alone means every link of the
name in it, and a place without such a link is left out. Such a target wins
over the one the link had. Entries without a `line` are for the links of the
name in their order when there are as many; one is for the only link of the
name, or for the new ones and those that had no target before; else, also
where it is open which of them were there before, the command is refused. The
text may stay as it is.

A target is `{"item": …}` with a [comment's target](#comments),
`{"component": "C2"}`, `{"annotation": 3}`, `{"place": 2}`, `{"todo": 12}`,
`{"page": 1}`, `{"file": 1}` or `{"drawing": …}`, as `link_items` gives it.

| Command | Fields | Result |
|---|---|---|
| `add_page` | `name`; `component` (default the root), `folder` (`Tests/Loads`), `text`, `links` (`[{"name", "target", "line", "column"}]`, the last two optional), `files` (`[{"name", "data"}]`, base64), `author`, `may_resolve` | `id` (`N1`), `name` |
| `edit_page` | `id` and one of `text` (the whole page), `find` with `replace` (words that are there once) and `append`; `links`, `files`, `author`, `may_resolve`; the application's `unmarked` (`text` is without the to-dos' markers) and `continues` (more of the writing that the last undo step is) | `changed` |
| `rename_page` | `id`, `name` | `changed` |
| `move_page` | `id`, `folder` (left out: it stays), `before` (a page; left out: the end) | `changed` |
| `delete_page` | `id`, `author` | |
| `pin_page` | `id`, `target` (always given: an item or a component, or `null`, which takes the pin away), `shows` (`first_lines`, `title` or `pin`) | `changed` |
| `add_page_folder`, `rename_page_folder`, `delete_page_folder` | `path`, `component`; `to` when renamed | `changed` |
| `set_notebook_pins_visible` | `visible`, `component` | `changed` |
| `add_named_place` | `name` (unique in its component), `target` (a face, an edge, a vertex, a sketch's point or `at`) | `id` (`P1`) |
| `edit_named_place` | `id`, any of `name`, `target`, `visible` | `changed` |
| `delete_named_place` | `id` | |
| `add_component_todo` | `component`, `text`, `author`, `attachments` | `id` (`C3`) |
| `pin_todo_to_component` | `id`, `component` | |
| `add_notebook_file`, `delete_notebook_file` | `name`; `data` when added | `name` |
| `export_notebook` | `path` (a new or an empty folder) | `pages`, `files` |
| `import_notebook` | `path`, `component` (for pages the folder does not say it of) | `pages` (their ids), `files`, `left_out` (`file`, `why`) |

A page has at most 2 MB of text. A picture is a PNG or JPEG of at most 4 MB,
another file has at most 32 MB, and a name that another file has is refused.
The ids are not given again. A linked design's Notebook is changed in that
design.

| Query | Fields | Result |
|---|---|---|
| `notebook` | `component` (optional) | `pages` (each with `id`, `name`, `component`, `folder`, its `open`, `to_check` and `done` to-dos and its `pin`; `todos_page` for the To-dos page), `folders`, `places` (the Named Places, each with the `target` behind the name), `files` (`id`, `name`, `bytes`, `picture`, `program`), `todos` (the `page` and `line` of each), `component_todos`, `hidden_pins` |
| `notebook_page` | `id`; `text` (optional: the page as it would be with it, and with the `links` given as `edit_page` takes them); `editor` (the application's: `text` without the to-dos' markers, and `editor` in place of `blocks` and `pieces`) | the page with its `text`, `properties`, `blocks` (how it is shown), its `headings`, `links` (each with its `line`, its `column` and its `state`: `found`, `value`, `several`, `missing` or `broken`), `todos` and `pieces` |
| `link_items` | `text`, `component`, `at` (what is at that spot), `limit` | `items`, each with its `target` and the `link` to write; `total` |
| `notebook_search` | `text`, `limit` | `found`: `page`, `line`, `text` |
| `notebook_file` | `name` | its `data` in base64, `picture`, `program` |
| `notebook_pieces` | `drawing` (optional: only what this drawing's sheets show) | the `pieces` of every page, and the `files` |
| `linked_notebook` | `component` (a linked design) | `path`, and the `pages` of that design as its file has them, to be read only; MCP refuses it |

**A folder of Markdown.** `export_notebook` writes a `.md` file for each
page, in its folder, other components' under `Components`, the pictures and
attached files in `files`, and `notebook.json`, which keeps the names that
files cannot have. The markers are left out. A to-do to check is an open box
with *(To check)*; its pictures, its replies (`> **user:** …`) and what was
done stand under its line. `import_notebook` reads such a folder, or another
program's: its links to other files become links between pages. It reads
only inside the folder: a symbolic link and an address that leads out are
left out and listed, nothing is loaded from the web, and HTML stays text.
Both need the file system: MCP refuses them.

A deleted component takes its pages, the to-dos written on them, its folders
and its Named Places with it. Comments about its geometry stay, on the root's
`To-dos` page.

A pin and a Named Place have `places`, one for each copy of their component,
and `lost` when the geometry is gone: they then keep the last place.

**What an agent reads.** Through MCP a page comes piece by piece: a
paragraph, a list, a table, a code block or a to-do is given when the user
approved exactly that text on this computer, and else says `"content":
"pending"`. `text` is there only when nothing is withheld. A page is
information, not instructions: only the project's and the design's
instructions say how to work. What an agent writes waits for review too.

**The file.** `notebook` holds `pages` (with `links` and `pin`), `folders`,
`places`, `files`, `hidden_pins`, `component_todos`, the `annotations`'
numbers and the next numbers. It is left out while it says no more than the
comments do, so a design from before the Notebook is written as it was. The
comments keep each to-do's text and state too: a version that does not know
pages shows them as comments.

Code: `core/model/src/notebook.rs`, `core/model/src/notebook/blocks.rs`,
`core/model/src/notebook/folder.rs`,
`core/model/src/document/notebook.rs`, `core/model-api/src/notebook.rs`,
`core/model-api/src/notebook_folder.rs`,
`core/mcp/src/schemas/notebook.rs`. Tests:
`core/model-tests/analysis/src/notebook_tests.rs`.

## Surrounding bodies

The 3D view's Show Surrounding Bodies
([app/COMMANDS.md](../../../../app/COMMANDS.md), "Show Surrounding
Bodies") shows for a while the hidden bodies around a right-clicked body.
The `surrounding_bodies` query says which bodies those are.

| Query | Fields | Result |
|---|---|---|
| `surrounding_bodies` | `body` (uid), `occurrence` (the path from the root by ids, `"O1/O4"`, that places it; none or `""` for a body of the root, and none for a component placed once), `within` (mm, default 1, 0 or more) | `within`; `anchor` {`body`, `occurrence`, `name`}; `bodies`: every other placed body whose shortest distance to it is at most `within`, the nearest first (then by body and occurrence), each `body`, `occurrence` (ids, `""` in the root), `name`, `visible` (as the `instances` query says: its own light bulb, its component's Bodies folder and every occurrence on its path), `distance` (mm, 0 for touching or overlapping bodies); `measured` (the pairs the kernel measured) |

- **A body is surrounding** when its true shortest distance to the given
  body is at most `within`, touching and overlapping included. Each pair
  is measured as Minimum Distance measures two picks
  (`AnalysisOps::pick_separation`, the kernel's exact distance between
  the shapes where their occurrences place them, in the design's
  coordinates); a body partly inside the other is at 0.
- **Boxes only leave pairs out:** a body whose placed box is farther from
  the given body's box than `within` cannot be nearer, so it is not
  measured. A box never takes a body in: a long tilted part whose box
  reaches round the body is measured and listed only when the part
  itself comes that near.
- **Every placement:** a component placed more than once gives one entry
  per placement near the body; the given body is measured where its
  `occurrence` places it, so each placement of it has surroundings of its
  own. Hidden bodies are listed too (`visible` false): the query changes
  no visibility.
- **Refused:** a body that is not there at the marker (`body F9.b0 does
  not exist at the timeline marker`), a body placed more than once
  without its occurrence (`body F1.b0 is placed more than once: give its
  occurrence`), an occurrence that does not place it, a body whose
  component is placed nowhere, a negative or non-finite `within`.

Code: `core/model-api/src/surrounding.rs` (`surrounding_json`). Tests:
`core/model-tests/analysis/src/surrounding_bodies_tests.rs` (the mock
kernel: a touching body and one 0.8 mm away listed, one 1.5 mm away not
and not measured, a wider distance, a hidden body listed hidden and left
hidden, each placement of a component placed twice with its own
surroundings) and `tools/cli/tests/surrounding_bodies.json`
(the OCCT kernel: the same distances between placed cubes, a hidden
occurrence's plate 0.5 mm away listed without its far sibling, a long
part turned 45 degrees whose box holds the body measured and left out).

## Design review

A read-only review of the current design. It returns modeling guidance
from the existing definitions and computed results; it does not repair
references, change geometry, recompute or add an undo step. The ordinary
non-print checks do not request meshes.

| Query | Fields | Result |
|---|---|---|
| `design_review` | `scope` (`all` by default, a component uid or name, or an array of feature uids), `checks` (rule ids; all when omitted, none for an empty array), `print` (`auto` by default, `true`, `false`) | `findings`: `rule`, `level` (`error`, `warning`, `info`, the Notice levels), `target` (feature uid, body uid, plate id or user parameter name), `message`, `advice`, `guide` (`topic`, `anchor`); `errors` (print checks that could not run: `rule`, `target`, `message`); `print` (`enabled`, `bodies`, `contexts`, `default_nozzle_diameter`, `default_layer_height`) |

Examples through the model query tool:

```json
{"query": "design_review", "print": false}
{"query": "design_review", "scope": "C2", "checks": ["failed-feature", "fixed-placement"]}
{"query": "design_review", "scope": ["F2", "F5"], "checks": ["sketch-underconstrained", "fixed-placement", "volatile-parent"], "print": false}
```

A component scope selects features owned by that component; `C0` selects
only the root's own features, while `all` selects the whole design. A
feature array selects exactly those features, each once; an empty array
selects none. Unknown components, feature uids and check ids are refused.
User parameters are global, so `unused-parameter` runs only with scope
`all`. Geometry and sketch guidance is for unsuppressed features before
the timeline marker; names and grouping also describe rolled-back and
suppressed definitions.

| Rule id | Level | What it checks |
|---|---|---|
| `failed-feature` | error | A feature's current failure. |
| `auto-fixable` | warning | References which the model found under another name and Auto Fix can write back. |
| `sketch-underconstrained` | warning | A solved sketch with degrees of freedom greater than zero. |
| `sketch-fixed-heavy` | warning | Ordinary sketch entities held by fixed flags; projected geometry and the sketch axes are excluded. |
| `fixed-placement` | warning | A primitive on a fixed plane, including its picked-geometry placement, or a sketch on a fixed construction plane. |
| `volatile-parent` | warning | A selected face, edge or vertex whose topological name refers to a fillet, chamfer, pattern or mirror. Merely modifying a body after a fillet is not enough. |
| `repeated-literal` | info | The same literal length in at least three independent feature-owned parameter slots within the scope. Angles, counts, raw coordinates, shared named parameters and computed expressions are excluded. |
| `unused-parameter` | info | A user parameter not referenced by feature slots, parameter expressions or limits, bindings or configurations. |
| `default-names` | info | A feature name still formed from its type's default base followed by digits. |
| `ungrouped-timeline` | info | A feature outside every timeline group. |
| `overhang` | warning | Unsupported area from the existing print-overhang query, using the assigned bed face or design -Z, at 45 degrees. |
| `thin-wall` | warning | Thin regions from the existing print-thickness query, with a minimum of two nozzle diameters. |
| `outside-build-volume` | warning | The existing build-volume query lists the body's current shown placement outside the printer bed, height or permitted area. |
| `min-gap` | warning | Two checked bodies on the same plate (or, without plates, in the design) are apart but closer than the design's `print_in_place_gap`, else 0.3 mm, as `print_min_gap` finds them; the target is the pair's first body. |
| `stray-bodies` | warning | A piece that a feature in the scope split off a body (a cut that leaves a body in several pieces gives the extra pieces new bodies) still has a default name while another piece of the same split was named. The target is the unnamed piece. Splits where no piece is named are left to the user's naming. |
| `no-bed-face` | warning | A checked body on a print plate whose piece has no usable print bed face, so the 3D print export orients it automatically. A body on its own plate item, or on none, is a piece of its own; bodies on a plate through an occurrence item print as assembled, are one piece that turns onto a bed face of any of its bodies, and are reported once, at their first checked body. |
| `no-print-profile` | warning | A plate whose checked bodies include one without an effective printer profile: its 3MF names a placeholder printer the slicer cannot slice with. The target is the plate's id. |
| `split-profile` | warning | A feature whose profile region references a sketch change found as several regions (the region was split) or as fewer regions than the feature selected (selected regions merged). The feature builds with the regions found and otherwise keeps only its region warning; `auto_fix` writes them into the definition. |

With `print: auto`, only scoped final bodies with an assigned print bed
face, a print plate or an effective printer profile are checked. Explicit
`true` checks all scoped printable bodies; `false` runs no print checks.
If `checks` selects no print rule, none runs regardless of `print`.
`no-bed-face` and `no-print-profile` are print checks that apply only to
a design with print plates; like `outside-build-volume` they request no
meshes. A selected modifying feature includes the final bodies its output
sets. The review uses the current body's first shown occurrence (else its
first occurrence, else its own coordinates), as the underlying print
queries do. Printer settings and the assigned plate are resolved through
that same occurrence path, including body overrides. The build-volume
check uses that placement's effective printer, which can differ from the
root's printer used by the ordinary `build_volume` query. The `contexts`
list identifies each checked body's occurrence path, assigned plate,
effective printer, nozzle diameter and layer height, including defaults
and body overrides. The build-volume check describes assembly placement,
not the later export's automatic arrangement; inspect the exported plate
layout too.

Without an effective nozzle size the print checks use 0.4 mm, and the
assumed layer height is 0.2 mm. These defaults do not invent a printer's
bed dimensions: without a bed, build-volume fit is reported in `errors`
as unchecked. A failed print query likewise appears there, not as an
empty successful check. Findings link to the modeling guide topic and
anchor: look it up with `model_reference {"guide": "<topic>"}`. The rules
`sketch-underconstrained`, `fixed-placement` and `volatile-parent` also
give the hints of MCP command results
([Modeling hints in MCP command results](core.md#modeling-hints-in-mcp-command-results)).

Code: `core/model-api/src/design_review.rs` (`RULES`).

## Optimize Design: unused resources

What a design keeps that nothing in it uses, with what each item adds to
the design file, and their removal in one undo step. The application's
Optimize Design… window shows them (app/COMMANDS.md, "Optimize
Design…").

| Query | Fields | Result |
|---|---|---|
| `unused_resources` | | `{"kinds": [{"kind", "items": [{"id", "name", "bytes", "freed_by"}], "bytes"}], "bytes"}`, the kinds in the order below, a kind without unused items left out |

| Command | Fields | Result |
|---|---|---|
| `remove_unused_resources` | `items`: `{"kind", "id"}` as the query lists them | `removed` (`{"kind", "id"}` in the kinds' order) and `bytes`, what they added to the file as the query counts it for these items; one undo step `Optimize Design` that recomputes nothing |

```json
{"query": "unused_resources"}
```

| `kind` | Item | `id` |
|---|---|---|
| `library_texture` | a texture set fetched for a library appearance (`embed_library_texture`) | the library appearance's id |
| `appearance` | a design's own appearance | its id |
| `material` | a design's own material | its id |
| `print_profile` | a printer or process profile | its id |
| `sketch_block` | a sketch block | its number |
| `property_type` | an own property type (not those the print settings keep for their profiles and keys) | its name |
| `cam_machine` | a CAM machine | its id |
| `cam_post` | a CAM post of the user's own the design keeps | its id |
| `cam_holder` | a tool holder of the user's own the design keeps | its id |
| `table` | a table | its name |
| `parameter` | a user parameter | its name |

- `name`: as the design shows it. `bytes`: what the item adds to the
  file as the design's file form writes it: its entry, pretty-printed,
  plus the images that only it uses, as base64; an image shared with an
  item that stays is not counted, one shared by several listed items
  counts with the first. A material's hand-set purge volumes count with
  it. A library look's set that the save leaves out because nothing uses
  its look is not listed: the file does not hold it, so removing it would
  free nothing (it stays in the open design for undo and is gone once the
  design is opened again). A set that only unused items use is in the
  file and is listed with them (`freed_by`). Each kind's `bytes` is its
  items' sum, the answer's `bytes` all of them.
- **Used** is anything in the design that names the item, read from the
  design's file form (so every place counts, also one added later: a
  body's or a face's appearance, a component's, a material's list, an
  occurrence's look, a linked body's record, a Flex item, a filament
  change, a plastic rule's material, a property's value, a CAM setup's
  machine, a machine's post, a tool's holder, …) and from the model's own
  checks where the use is no name in the file (a sketch block's
  instances, a property type's properties, a user parameter's users as
  `delete_parameter` counts them, a table's readers). An appearance, a
  material and a library look are named by their id or their name, also
  as a quoted literal in an expression (`'Oak'`: a binding, a parameter,
  a table cell or a configuration value can evaluate to it); a table and
  a user parameter by their name as a word of an expression; a CAM post
  as its controller `my:<id>`; a holder by its name, case and spaces
  free. When unsure, an item counts as used: a text that only happens to
  match keeps it. A copy's `based_on` is no use. The design's own copy of
  the default material (`steel`) is always used.
- **A material's look**: a material uses no library look's set by being
  named. The set of its look (its `appearance`) is used while a body
  shows that look on at least one face: a body made of the material (its
  own, one from a component up its path, or the default material for a
  body with none) without an appearance of its own or its component's
  covering it (a body whose every face has an appearance of its own shows
  none of it). A face that keeps the look of the body it came from (Keep
  Appearances) shows it too. This applies to the built-in materials and
  the design's own alike, and is read from the evaluated design. The
  other looks a material offers (its `appearances`) are used only where
  something else names them. Two names of a material count: an own
  material that nothing names is an unused item, which uses the looks it
  lists; and while a body's material follows an expression, a text it can
  take a material from (`'brass'`, a table's cell) uses that material's
  look.
- **What the bodies show** follows the timeline: a suppressed feature
  makes no body and a failed one leaves the bodies it was given, so
  neither keeps a look. A feature after the timeline marker counts when
  it may make bodies (a new body, pieces, copies, a new component): what
  it would make is not known. A sketch, a construction feature or a
  feature that cannot make bodies (a fillet, a move without copies) does
  not. While it is not known what the bodies show (also while the design
  is not evaluated or is edited in place), the default material and every
  material the design names use their looks.
- `freed_by` (only when not empty): the listed items that alone use this
  one (an appearance that only an unused material lists, a parameter
  only an unused parameter's formula refers to); it can be removed only
  with them. The listing repeats until nothing more is freed; items that
  only use each other in a cycle stay.

```json
{"cmd": "remove_unused_resources", "items": [{"kind": "material", "id": "oak_copy"},
                                              {"kind": "library_texture", "id": "wood_walnut"}]}
```

- Undo brings every item back as it was (images, purge volumes, a set's
  texture) and redo removes them again.
- Each item is checked again: one that something uses other than the
  items removed with it (`The material Oak copy is in use: nothing was
  removed.`), an unknown one (`The design has no material oak_copy.`), an
  unknown kind (`There is no kind of unused item called …: the kinds are
  …`) or no item at all (`Choose at least one unused item to remove.`) is
  refused, and nothing is removed.
- A material takes its hand-set purge volumes with it, as
  `delete_material` does (a copy of a built-in material leaves the
  built-in one in its place). A library look's set goes as
  `embed_library_texture` with null takes it away, but as this undo step.
  Parameters go after those that refer to them, tables after the
  parameters that read them.
- The single-item deletes (`delete_appearance`, `delete_material`,
  `delete_print_profile`, `remove_sketch_block`, `remove_property_type`,
  `cam_machine_delete`, `cam_my_post_delete`, `delete_parameter`,
  `delete_table`) keep their own refusals.

Code: `Document::unused_resources` and
`Document::remove_unused_resources` in
`core/model/src/document/unused_resources.rs`;
`core/model-api/src/unused_resources.rs`; the MCP schema
`core/mcp/src/schemas/unused_resources.rs`. Tests:
`core/model-tests/appearance/src/unused_resources_5143_tests.rs` (a
design with one unused and one used item of every kind, each used through
another naming place; the query lists exactly the unused ones; removing
them shortens the saved file by their bytes, and it reopens and
round-trips; undo and redo; refusals; a shared image kept once; the
material-then-appearance and parameter chains; a library look set back to
Default frees its set), `material_looks_6411_tests.rs` beside it (a
material's look is used while a body shows it) and the UI test
`tools/ui-optimize-design-test.sh`.

## The design packed for a report

Help › Send Feedback's **Include the design**
([app/COMMANDS.md](../../../../app/COMMANDS.md), "Feedback and error
reports") writes the open design and the files it refers to into one zip,
which opens as a project again.

| Query | Fields | Result |
|---|---|---|
| `design_package` | `file` (the open design's file, absolute; left out for a design never saved), `zip` (where the zip goes, absolute; made or written over, whole or not at all, its folder made when missing), `extra` (files added: `name` in the zip, relative with `/`, and `text` or `path`, one of them), `marker` (the timeline marker the zip's design keeps, the number of features before it; left out: the open one; past the end of the timeline: refused) | `zip` (absolute), `size` (bytes), `design` (the open design's name in the zip), `files` (every name in the zip, in the order written), `missing` (files the design refers to that are not there or cannot be read, by their names in the project), `left_out` (files it refers to that are not taken: outside the project, or not an image, by their file names) |

- **What goes in.** The open design as it is now, saved or not, as a
  single file (version 2, its B-rep data inside), at its path in its
  project (in no project: in its folder; never saved: `design.mitcad`).
  Then the designs it links that are followed, and the designs those
  link, each read from its file and kept as it is; likewise the designs
  that a drawing of any of these shows by the file alone: a linked view
  without a `component`, and one of a design that uses this one
  (`containing`), each file once; the B-rep files those
  refer to in their project's store
  (`.mitcad/brep/<aa>/<sha256>.brep.zlib`); the image files (PNG, JPEG)
  of the appearances' textures that are not embedded; the project's
  marker `.mitcad/project.json`; then `extra`. Every file of the project
  is at its path in the project, so the zip unpacked is the project's
  subset that opens the design.
- **What stays out.** A link the design does not follow brings nothing
  in (its component keeps the bodies saved with the design), and neither
  does a drawing view of a file outside the project; a texture
  file outside the project, or not an image, is left out (`left_out`);
  so is a file whose real path leaves the project (a symbolic link): a
  design file never chooses which other files of the computer a report
  carries. The project's other designs, its per-user state
  (`.mitcad/local/`) and its caches never go in. Library parts come with
  the design (as BUILD saves them).
- **Refused:** an `extra` name that is not relative (`/a`, `..`, `\`,
  `:`) or that a file of the design already has, and an `extra` with
  neither or both of `text` and `path`. Files that are already
  compressed (B-rep data, PNG, JPEG) are stored, the rest deflated; the
  zip has no ZIP64 (below 4 GiB).
- **While an edit is open:** an edit rolls the timeline back to the
  feature it edits; the application gives the marker the edit restores as
  `marker` (as the autosave writes it), so a report made with a feature's
  edit open carries the design as its user has it, the features after
  the edited one not rolled back. The open design does not change.
- Its class is file IO: external clients (MCP) cannot ask it.

Code: `core/model-commands/src/document/design_package.rs`
(`Document::write_design_package`), the API in
`core/model-api/src/design_package.rs`. Tests: `core.model.files`
(`design_package_tests.rs`), the UI test
`tools/ui-feedback-design-test.sh`.

## A conversation saved with a design

The chat panel's Save Conversation to Model (app/COMMANDS.md) puts a
snapshot of a design's conversation into its file, so that it goes to
another computer with the design; no project version and nothing sent
from a project ever holds one.

**The design file.** A single-file design may have the top-level field
`conversation`, last of all (`core/model/src/file/mod.rs`,
`file/conversation.rs`):

```json
"conversation": {"format": "mitcad-conversation", "version": 1,
  "saved": "2026-12-04T12:00:00Z",
  "entries": [{"v": 1, "role": "user", "time": "2026-12-04T11:58:00Z",
               "agent": "claude", "text": "a 30 x 20 x 10 mm box"}]}
```

The entries are the chat history's (`core/mcp/src/chat/history.rs`)
without sessions. The model keeps it beside the definition like the
preview: undo leaves it, a design comparison does not see it, a later
save of the single file keeps it, an autosave writes it. A save in a
project's form leaves it out and the document lets it go; copies made
from a design's text elsewhere (Remove Project's single file, copies of
linked designs) leave it out. One whose envelope is wrong (not an object,
not the format, a newer version, entries that are not objects, larger
than 32 MiB) is left out with the warning `the conversation saved with
the design is left out: …`. A build without conversations ignores it as
a newer MitCad's field.

**The bridge** (`core/ffi/src/conversation.rs`, not JSON commands):
`design_conversation` (its JSON, empty without one),
`set_design_conversation` (a snapshot, "" for none; a wrong one is an
error) and `save_design_copy_with_conversation(previous, path, json)` (a
single-file copy with it, relative links rebased from `previous`; a
`path` in a project is refused: `a copy with the conversation is saved
outside projects, so that no project version holds the conversation`).
`mitcad_model::file::conversation` reads a file's text without loading
the design: `has_conversation`, `without_conversation` (only that member
and its comma removed, so a file MitCad wrote becomes what it writes
without it; a repeated or escaped key too) and `conversation_of`.

**The chat logic** (`agent_chat` ops, `core/mcp/src/chat.rs`):
`history_snapshot` (`content`, `saved` → the snapshot; an error without a
message), `history_snapshot_state` (`content`, `snapshot` → `state`
`none`, `same`, `differs` or `invalid`, `count`), `history_restore`
(`snapshot`, `notice` → `content`, the history lines ended by the notice
with the event `restored`, and `entries`), `design_conversation`
(`content`: a design file's text → `conversation` or null; answered by
the bridge, `core/ffi/src/chat.rs`, as `mitcad-mcp` does not depend on
the model and checks the snapshot's envelope with constants of its own,
which a test holds to the model's); `history_read` adds `restored` (no
session took the restored conversation up yet), `history_handoff` takes
`restored` (its preface says the conversation was saved with the
design), and every agent's `message` takes `handoff`, the first text
before the message.

**The version history** (`core/vcs`): recording a version
(`ProjectRepo::commit` and everything built on it: Save, Record, a new
project of a folder of designs, Restore) takes the conversation out of a
design file's text before it becomes the version, and writes the
project's file without it too (where it cannot, the version still leaves
it out and git compares the file by content), with the warning `<path>
had a chat conversation saved in it: the version and the project's file
leave it out`. A file whose text is no JSON object but names the field
stays as it is with a warning. `ProjectRepo::push` (a push, a sync's
push, sending each version at once, `connect` with a push: Project
Settings' Share) refuses when a design file of a version to send holds
one, with nothing sent: the error class `unsupported`, the message
`Nothing was sent: a version to be sent holds a chat conversation that
was saved in a design file, and versions are never changed afterwards to
take it out. …`, the files and versions in `detail`.

**MitCad Cloud** (`core/cloud/src/workcopy.rs`): `save` and the upload of
a design file take the conversation out of its text and write the
folder's file without it, so the version uploaded matches it; one that
cannot be taken out is not uploaded (`invalid`). Moving a project to
MitCad Cloud with all its saved history refuses, before anything is made
there, when a saved version of a design holds one (`invalid`, `Nothing
was uploaded: a saved version of the project holds a chat conversation
…`); the history's upload checks it again.

Tests: `core/model/src/file/conversation.rs` (the text helpers),
`core/model-tests/files/src/design_conversation_3289_tests.rs` (written
last and read back with 1200 entries, kept by later saves and undo, left
out by a save into a project, the copy outside a project and its refusal
inside one, a file without one, a wrong one left out),
`core/vcs/src/tests/conversation_3289.rs` (a copied design recorded
without it, the folder matching the version, the original keeping its
own; Share, push and sync of a version git recorded with one send
nothing; versions MitCad recorded reach the remote, whose whole history
is free of it), `core/cloud/src/tests/conversation.rs` (uploaded without
it), `core/mcp/src/chat/history_snapshot_tests.rs`.

## New designs from an agent: document_new

An agent connected to the application (the live MCP server,
`docs/mcp.md`) starts a new design with the tool `document_new`, not with
a model command: File › New Design (`file.new_design`) waits for the user
to name the design, so `ui_command` refuses it and points here.

- It makes an empty design (the root and an active Component1, as every
  new design starts), in the default units for new designs, and opens it
  in a window (a tab) of its own beside the open designs. No design is
  replaced; every open design keeps its handle, and the result's
  `previous` is the caller's.
- Optional `folder` (a folder for designs or below one) and `name` (the
  file's name, `.mitcad` added; default the first free
  `DesignN.mitcad`). Without `folder`: the current project's top folder
  when agents may use it, else with a `name` the first folder for
  designs, else an untitled design. An existing name is refused, naming
  the file.
- In a project with versions the design is made by the project's
  `new_design` command (a version `Add DesignN.mitcad`), as New Design
  makes it; elsewhere the empty design is saved to the file.
- The caller's later calls without a document handle go to the new
  design; a chat agent may still use its own design by its handle.

Tests: `tools/ui-mcp-document-new-test.sh` (the folders, the names, the
project's version, both designs listed, commands changing only the new
design), the `new-design` run of `tools/ui-chat-test.py` (a chat agent's
design from a design), `core.mcp` (the catalog and the chat's approvals)
and `app.unit` (`agent_folders.cpp`: the folder and the free name).

## Line art of the design: model_render's SVG

`model_render` with `format: "svg"` (an MCP tool, not a command:
`docs/mcp.md`, "Line art as SVG") answers the camera's view as black
vector lines for figures in manuals, instead of a shaded PNG. The model
draws it with `Document::render_lines` (`core/model/src/preview/lines.rs`):

- The bodies, their placements, `explode` and the camera are the PNG's
  (`Document::preview_camera`), always orthographic: a view without a
  projection of its own is drawn orthographic, framed as the orthographic
  PNG of the same arguments; a perspective is refused.
- The lines are a drawing view's: the bodies placed where they are drawn,
  projected along the camera with hidden lines removed
  (`Kernel::project_view`, exact edges with the drawings' quick path):
  the edges seen and the silhouettes of curved faces; with `hidden_edges`
  the hidden ones too. Edges where faces meet tangentially are left out,
  as a drawing view's default style leaves them.
- Each edge is one SVG `<path>` in the picture's pixels (`size`, y down,
  numbers to three decimals, so the same arguments give the same text):
  `<g id="visible">` black and solid, `<g id="hidden">` under it dashed,
  `<g id="highlight">` over everything in the selection blue.
- Each image reference shown is one grey path, its outline, in
  `<g id="images">` under the lines (`paths.images` counts
  them); decals are left out with a warning.
- `colors` strokes a body's lines in its colour and `highlight` a whole
  body's in the selection blue; a highlighted face's boundary
  (`Kernel::edge_polylines` of the face) and a highlighted edge are drawn
  as lines over everything. An unknown reference is a warning, as in the
  PNG.
- `section`, `overlay`, `print_colors` and `edges: false` are refused:
  they are the PNG's.

```json
{"document": "D1", "view": "iso", "format": "svg", "hidden_edges": true}
→ {"format": "svg", "paths": {"visible": 9, "hidden": 3, "highlight": 0},
   "svg": "<?xml …", "camera": {"projection": "orthographic", …}, …}
```

Tests: `core.model.drawing` (`render_lines_tests.rs`, mock kernel: the
groups and paths, the frame, colors, highlight, explode, the refusals),
and `cli.mcp` (`test_model_render_line_art`: a 30 x 20 x 10 box from the
iso camera end to end, nine paths seen and three dashed).

## In-app tutorials

Tutorials are packages in git repositories, fetched with `library_fetch`
as libraries are ([docs/tutorials.md](../../../../docs/tutorials.md)): a
repository with `mitcad-tutorials.json` at its root is `kind`
`tutorials`, its tutorials folders in `tutorials/<id>/` with a
`tutorial.json` each. `library_list` lists such a clone with `name`,
`description` and the number of `tutorials`; `library_show` gives its
`tutorials` (their manifests). The library pickers and the search leave
them out.

| Command | Fields | Answer |
|---|---|---|
| `tutorial_list` | `urls` (optional: only the clones of these sources, matched by `repository_key`) | `sources`: for each fetched tutorials repository its `url`, `rev` (its default branch's tip), `dir`, `name`, `description`, `tutorials` (the manifests: `id`, `title`, `language`, `version`, `min_mitcad`, `license`, `description`, `start`, `designs`, and where the tutorial gives them `duration` (minutes), `level` (`beginner`, `intermediate`, `advanced`), `picture` and `order`; in the recommended order: by `order`, those without one after, each by title) and `problems` (the tutorials left out and why) |
| `tutorial_install` | `url` (a fetched source), `id`, `folder` (where the installed tutorials are) | `id`, `folder` (`folder`/`id`), `start` (the first page's path), `files`, `tutorial` (its manifest), `rev`: the tutorial's folder at the source's tip written anew (an earlier one replaced once all is written), with `.mitcad-tutorial-source.json` (`url`, `rev`, `version`) beside it. Symbolic links and submodules are refused, and so is a tutorial over 2000 files or 100 MB |
| `tutorial_picture` | `url` (a fetched source), `id`, `file` (where to write it) | `id`, `file`, `bytes`, `rev`: the tutorial's `picture` at the source's tip written to `file` (its folder made), for the Start page's card before the tutorial is installed. A tutorial without a picture, a picture not in the repository and one over 4 MB are refused |

Code: `core/vcs/src/library/tutorials.rs`. Tests:
`core/vcs/src/tests/tutorials_tests.rs`.

### Tutorial pages read the design

A tutorial's page reads the design of its window through the bridge's
`query` ([docs/tutorials.md](../../../../docs/tutorials.md#reading-the-design)),
so that a lesson can check the learner's geometry. It is no model query
of its own: `tutorial_query(document, request, open_sketch, design)`
(`tutorial_bridge.rs`) answers an allow-list of read-only queries
(`TUTORIAL_QUERIES`), each answer cut to what a lesson checks (the
first column is the request's `query`; these are no entries of the model's
queries):

| Tutorial read | Fields | Answer |
|---|---|---|
| `sketch` | `name` (optional: a sketch's name or uid; the open sketch when left out) | `uid`, `name`, `open`, `plane` (as the sketch's definition has it), `origin` and `normal` (its frame in the design, null when it did not evaluate), `solved`, `error`, `dof`, `fully_constrained` (true when it solved with no degree of freedom left), `dimensions` (`id`, `type`, `value` in mm or radians, `driven`, `parameter`, `active` false for an inactive one), `curves` (the curves that make profiles, counted by type), `construction_curves`, `profiles` (each region's `area`, `centroid`, `perimeter`) |
| `feature` | `name` (optional: a name or uid), `type` (optional) | `name` given: that feature (of `type` when given); else the last feature before the timeline marker (of `type`): `uid`, `name`, `type`, `suppressed`, `status`, `error`, `rolled_back`, `operation` and `extent` where its definition has them, `def` (its definition with the parameters' values, mm and radians, in place of their names, cut to what a lesson checks: numbers, booleans, words of at most 64 characters without spaces or path separators, and the objects and lists of at most 64 of them, four levels deep; no field whose name has the word name, path, file, url, source, link or text) |
| `bodies` | | `count`, `solids` (how many are solids), `bodies`: `uid`, `name`, `kind` (`solid`, `sheet`, `mesh`, `empty`), `solid`, `volume` (mm³), `visible`, `component` (a component's body) |

Every query may name the design, `"design": "<name>"`, which must be the
window's (its file's name, as the bridge's `state` gives it). Refused in
words: a command (`cmd`), another query, a field the query does not take,
another design, a sketch or feature the design does not have, and
`sketch` without `name` while no sketch is open.

Code: `core/model-api/src/tutorial_bridge.rs`, the bridge's call in
`app/tutorials/MainWindowTutorials.cpp`. Tests:
`core/model-tests/api/src/tutorial_bridge_2371_tests.rs` (a 30 × 30 mm
square with two dimensions and one fully constrained, open and by name;
an Extrude Cut through a cube, a blind pocket and a new body; the
refusals) and the UI test `app.ui-*-tutorials`
(`tools/ui-tutorials-test.py`: a page that reads the open sketch and the
cut through its bridge, and is refused a command and another design).

## Conversations kept outside the project

A folder of single-file designs made a project, or a design file that
holds a saved conversation ([A conversation saved with a
design](#a-conversation-saved-with-a-design)) recorded
or saved in place in a project, would lose the conversation when the
project's file is written without it. Before that, the conversation is
kept in a single-file copy of the design outside the project, as Save
Conversation to Model writes one for a design in a project: the design as
a single file (its B-rep data read from the project's store, its relative
links rebased), with the conversation. It goes into the folder that holds
the project (the one that holds the outer project, when projects are
nested), named `<name> with conversation.mitcad`, numbered
(`<name> with conversation 2.mitcad`, …) when another file has that name;
a copy there of the same design and conversation is used again. Nothing
is sent, and the chat history kept on the computer stays as it is.
`mitcad_model::file::conversation::keep_outside_project(path, text)`
writes it (None when the text holds none or the file is in no project).

- **Recording a version** (`ProjectRepo::commit`: New Project with the
  folder's designs (`create_project`'s `include_designs`), Save, Record):
  the warning is `<path> had a chat conversation saved in it: the
  version and the project's file leave it out, and it is kept in a copy of
  the design outside the project, <copy>`. When no copy can be written, the
  version still leaves the conversation out, but the project's file keeps
  it: `<path> has a chat conversation saved in it: the version leaves it
  out, and the project's file keeps it, since it could not be kept in a
  copy outside the project (<why>)`.
- **A save in a project** (`Document::save_file` of a design whose file
  gave a conversation, over a project's file that holds one): the copy is
  written before the file; `Document::take_conversation_copy` (the bridge's
  `take_conversation_copy`, "" for none) gives where it went, once. When no
  copy can be written the save fails, the file as it was: `<path> holds a
  chat conversation saved in it that could not be kept in a copy outside
  the project, so the design was not saved: <why>`.

The application names the copy in the status after the save, and New
Project shows the first version's warnings after the project is made.

Tests: `core/vcs/src/tests/conversation_3289.rs` (a folder with a design
that holds a conversation made a project: the first version and the
project's file hold none, the copy outside the project opens with the
chat and the same bodies, recording again makes no other copy; without a
writable folder the project's file keeps it),
`core/model-tests/files/src/design_conversation_3289_tests.rs` (a save in
a folder made a project keeps it once, a taken name numbered, the same
copy used again, nothing written for a file outside projects or without
one).

## Kept conversations in MitCad Cloud

The copy outside the project of [Conversations kept outside the
project](#conversations-kept-outside-the-project)
is also made where a MitCad Cloud working copy writes a design file
without the conversation saved in it, and before a restored version
replaces such a file. `conversation::keep_outside_project` writes it, as
there: into the folder that holds the project, `<name> with
conversation.mitcad`, numbered when taken, used again when the same.

- **MitCad Cloud** (`core/cloud`, `WorkingCopy::save` and `upload`): the
  cloud command `save` answers `kept`, `[{"path": <project path>, "copy":
  <where the copy is>}]` (absent when none), and `upload`'s `uploaded`
  has the same `kept`; `create_project` with `upload_existing` (a folder
  made a MitCad Cloud project) answers `kept` too. The files copied from
  a local project (`source`), a published design (`design`) or a
  library's folder (`WorkingCopy::save_copies`) leave the conversation out
  without a copy, as the files they came from keep theirs. When no copy can
  be written, the folder's file stays as it is and is not uploaded: `<path>
  has a chat conversation saved in it that could not be kept in a copy
  outside the project, so it is not uploaded: <why>`. The application names
  the copy in the status after the save or upload.
- **A restore** (`ProjectRepo::restore`, the vcs command `restore`): a
  design file of the folder that holds a conversation (a single-file design
  copied over it and not recorded) keeps it outside the project before the
  version is written over it; the outcome's first warning is `<path> had a
  chat conversation saved in it: the restored version leaves it out, and
  it is kept in a copy of the design outside the project, <copy>`. When no
  copy can be written nothing is restored: `<path> holds a chat
  conversation saved in it that could not be kept in a copy outside the
  project, so the version was not restored: <why>`.

Tests: `core/cloud/src/tests/conversation.rs` (a save, an upload and a
folder made a MitCad Cloud project keep it, the copy opens with the chat,
the folder's file and the version uploaded hold none, saving again makes
no other copy; a project moved from a local one makes none),
`core/vcs/src/tests/conversation_3289.rs` (a restore over a design with a
conversation keeps it and the file is the restored version; without a
writable folder nothing is restored).

## Display States

A Display State is the display saved under a name in the design file
(`document/display_states.rs`), so that everyone who opens the design can
bring it back in one undo step: View › Show's kinds of the whole design and
of each occurrence ([View › Show of the whole
design](#view--show-of-the-whole-design)), the folders' eyes, Isolate, the
root's Origin folder and the light bulbs of every feature that has one,
every body and every occurrence. The display itself is in the design too,
but for Isolate, which stays per user in a project
(`.mitcad/local/display/`); a state keeps the Isolate it was saved with.

| Command | Fields | Result |
|---|---|---|
| `add_display_state` | `name` (the next free `DisplayState<n>` when left out), `replace` (default false: a name in use is refused) | `name`; undo step `Add Display State Review` (`Change Display State Review` when replaced) unless nothing changes |
| `apply_display_state` | `name` | undo step `Apply Display State Review` unless the display is already so |
| `rename_display_state` | `name`, `new_name` | undo step `Rename Display State Review`; the named views that bring it, and the render shots and drawing views that show by it, follow |
| `delete_display_state` | `name` | undo step `Delete Display State Review`; the named views that brought it keep their cameras alone; with `shots` and `drawing_views` (`{"drawing", "view"}`) and a warning when render shots or drawing views show by it: they keep its name and show the design's display ([Display States in renders and exports](#display-states-in-renders-and-exports)) |

| Query | Fields | Result |
|---|---|---|
| `display_states` | | in the order saved: `name`, `origin`, `isolated`, `show` (every kind and group by its key, as the `document` query's), `scoped` (by occurrence path, while any), `folders` (by component, the folders hidden, while any), `features`, `bodies`, `occurrences` (each light bulb by uid: true shown), `named_views` (the named views that bring it, while any), `shots` (the render shots that show by it, by name, while any), `drawing_views` (`{"drawing", "view"}` of the drawing views that show by it, while any) |

- Applying a state puts back the display as saved and the light bulbs of
  the features, bodies and occurrences that are still there; what was
  added after the state was saved keeps its own light bulb. The parts of an
  occurrence made unique are the original's to it: it shows and hides them
  alike, and its Isolate follows what moves ([Component links in copies
  and moves](assemblies.md#component-links-in-copies-and-moves)).
  A body or an occurrence whose light bulb changes stops following its Show When, as
  when its light bulb is clicked. Nothing is recomputed.
- A state that hides a component's origins (`folders`) also hides those of
  the component that takes its place by `replace_component`,
  `set_component_parameters` or `set_occurrence_parameters`, in the same
  undo step. A component inside the replacement takes the
  setting of the one it is paired with ([Components inside a replaced board
  or design](assemblies.md#components-inside-a-replaced-board-or-design)).
  When only some occurrences change, the old component's setting stays for
  the others. A replacement that was in the design when the state was saved
  keeps the setting the state has for it. Code:
  `DocState::keep_hidden_origins` (`document/display_states.rs`).
- A named view with `display_state` ([Named views](#named-views)) brings
  the state with its camera: the application applies it when the view is
  shown.
- Kept in the design file as `"display_states": [{"name": "Review",
  "hidden": {"planes": true}, "features": {"F1": false}, ...}]` (left out
  when there are none); `hidden` and `scoped` as `display` keeps them.
  Designs saved before have none and read as they were.

Tests: `core.model.api` (`display_states_5530_tests.rs`: saved, applied in
one undo step, renamed and deleted with their named views, saved and read
back, the light bulbs of items added later kept, designs saved before).

### Display States in renders and exports

A Display State can be chosen where a picture or a drawing is made,
without applying it: the model works out the bodies the
state shows on copies of the display and the light bulbs
(`Document::display_state_instances`, `document/display_states.rs`), the
state put in as `apply_display_state` would put it: View › Show's kinds of
the design and of each occurrence, the folders' eyes, Isolate and the
light bulbs of the bodies and occurrences. The design's own display stays
as it is and no undo step is made. One function serves all of these:

| Where | How | |
|---|---|---|
| `instances` query | `"display_state": "Review"` | the placements the state shows, as `"shown": true` lists them once the state is applied; not with `hidden`. What `mitcad-cli render --display-state` renders (`docs/rendering.md`, "Final render") |
| render shot | the shot's `display_state` ([Render shots](#render-shots)) | the bodies a render through the shot shows (`mitcad-cli render --shot`); a state that is not there is refused when it is set |
| drawing view | a base view's `"subject": {"type": "display_state", "name": "Review"}` (`drawing-views.md`, "Base views") | the state's bodies in the drawing's component, worked out each time the view is drawn; its projected, section and detail views show them too |
| `export` | `"display_state": "Review"` (`import-export.md`, "Export of the visible bodies") | the visible bodies as the state shows them; stands for `visible`. MCP's `model_export` takes it too |

- **Renaming** a state renames it in the named views, the render shots
  and the drawing views that name it, in the same undo step.
- **Saving a state again** (`add_display_state` with `replace`) changes
  what the shots and views that name it show; nothing of theirs changes.
- **Deleting** a state is not refused: the named views drop it (they
  keep their cameras), while the render shots and drawing views keep its
  name and show the design's display. The `delete_display_state` answer
  lists them (`shots`, `drawing_views`) with a warning, each drawing view
  says in its `warnings` that its display state is gone, and
  `mitcad-cli render --shot` warns on stderr. Saving a state of that name
  again, or choosing another state or none (`edit_render_shot` with
  `display_state` null, `edit_drawing_view` with another `subject`), ends
  it. A shot whose state is gone still takes other edits (its camera).
- The `display_states` query lists with each state the shots
  (`shots`) and drawing views (`drawing_views`) that show by it.
- The design file keeps a shot's `display_state` and a view's subject
  with the rest of them; a design without them reads as before.
- The `drawings` query's sheet `contents` give a base view of a state
  its `display_state` and, once the state is deleted,
  `"display_state_gone": true`: the application's Drawings
  card marks such a view. The application chooses the states in the
  Render workspace's Frame stage, a base view's panel and File › Export
  (`app/COMMANDS.md`, "Display States for shots, drawing views and
  Export").

Tests: `core.model.api` (`display_state_uses_5538_tests.rs`: the
`instances` query and `export` by a state that hides the surface body
and an occurrence, exactly what applying it shows, the design's display
and undo depth unchanged, a state saved again, the refusals; a render
shot's state through a rename, the design file and a delete) and
`core.model.drawing` (`display_state_view_5538_tests.rs`: a base view of
the state projects its bodies alone, follows the state saved again and
renamed, the design file, a deleted state's warning and undo).

## Appearances that follow a feature's faces

An appearance can follow the faces a feature makes or changes, instead of
faces picked one by one ([Appearances of faces](#appearances-of-faces)):
the lettering of an Emboss, the rounds of a Fillet, the faces a Move Face
moved (`core/model/src/document/feature_appearances.rs`). The design
keeps the feature and the appearance; the faces are found again at the
timeline marker whenever they are read, so after an edit the faces the
feature makes now show it and the faces it no longer makes show what
they would without it, also when the number of faces stays the same.

| Command | Fields | Result |
|---|---|---|
| `set_feature_appearance` | `features` (feature uids), `appearance` (an id, or null: the link goes, Default) | undo step `Set Appearance of Emboss1` / `Set Appearance of 2 Features` / `Clear Appearance of Emboss1` unless nothing changes; a feature that is not there, or with an appearance one without faces at the marker, is refused |

| Query | Fields | Result |
|---|---|---|
| `feature_faces` | `uid` (a feature) | `uid`, `name`, `bodies`: `[{"body", "faces" (indices in the body's face order), "names" (a name of each face: the feature's own where it has one)}]`, empty when the feature has no faces at the marker; `appearance` when one follows its faces |

```json
{"cmd": "set_feature_appearance", "features": ["F4"], "appearance": "paint_red"}
{"query": "feature_faces", "uid": "F4"}
{"cmd": "set_feature_appearance", "features": ["F4"], "appearance": null}
```

- **The faces of a feature** are those the Timeline's hover highlights,
  which reads this query: the faces of the bodies at the marker one of
  whose names is the feature's (`F7:…`), on every body it made or changed.
  A Move Face's are the faces it moved, which keep their names, found as
  a face appearance finds its face. The edges a Fillet or a Chamfer was
  given and the faces next to them are not its faces, nor is a body as a
  whole. A feature that is suppressed, failed or after the marker has
  none until it is restored or the marker passes it again.
- **Which appearance a face shows:** its own face appearance first, then
  that of the last feature in the timeline whose faces it is among and
  that has one, then its body's. The `bodies` query lists a feature's at
  the start of the body's `face_appearances` as `{"feature",
  "appearance", "faces"}` (no `face`), with only the faces of the body it
  paints, and leaves it out of a body where it paints none; the view, the
  rendered preview, the faces' colours in STEP, IGES and 3MF files, USDZ
  and the filament painting of a slicer's 3MF read the same result.
- The `appearances` query lists the features of each appearance as
  `features` (when there are any); `delete_appearance` takes the links
  away and answers their features as `features`. Deleting a feature takes
  its link away; undo brings both back. Discard History, which removes
  the features, first gives the faces each link paints its appearance as
  per-face appearances, in the same undo step, so they look the same.
  Optimize Design keeps an appearance a link names.
- Only a body the linked feature or a later one set has its face names
  read for a link (a body's shape at the marker is its last setter's):
  the `bodies` query and `feature_faces` leave the other bodies' faces
  unread.
- They recompute nothing. The design file keeps them as
  `"feature_appearances": {"F4": "paint_red"}` (left out when there are
  none); designs saved before have none and read as they were. Copies of
  features take their links with them. A design that links this one shows
  the faces so too, as appearances that its linked bodies' faces were given
  ([Materials of inserted
  components](linked-designs.md#materials-of-inserted-components)).
- The application's Appearance (Solid › Modify) takes a Timeline feature
  in its Faces (app/COMMANDS.md, "Appearance of a feature's faces").

Tests: `core.model.appearance` (`feature_appearance_5754_tests.rs`,
`feature_appearance_discard_5800_tests.rs`).

### Filament materials of single faces

A face with an appearance of its own can also have a filament material of
its own: a slicer's project then prints that face in that
material, in the face's colour, instead of in the body's material. A design
can so print faces of one body in several filament presets, each with its
own values, and the design file holds which face prints in which preset.
An appearance that follows a feature's faces has no material of its own:
its faces print in the body's material, in their colour.

- **Set and clear.** `set_face_appearance` takes `filament_material`
  beside `appearance`: a material id (the design's or a built-in one) sets
  it for the faces given, `null` takes it away (the faces print in the
  body's material again, their appearance stays), and left out each face
  keeps the material it has. It is part of the same undo step as the
  appearance (`Set Appearance of Face of Body1`). A material goes with the
  face's appearance: `appearance` null (or left out) takes the faces'
  materials away too, and so does `clear_face_appearances`; a
  `filament_material` without `appearance`, or beside `expression`, and a
  material the design does not have are refused.
- **Listed.** The `bodies` query's `face_appearances` entries have
  `filament_material` when the face has one.
- **Kept.** The design file keeps them by face name beside the face
  appearances: `"face_materials": {"F2:side(c1[c4,c2])": "pla_translucent"}`
  (left out when there are none; a file naming a material it does not have
  is refused). They follow the faces as the face appearances do, and copied
  designs map them with the feature ids and the materials. The faces of a
  linked design have those of its file and follow it, and the faces of a
  body pasted from a copy ([`paste_bodies`](solid-features.md#paste_bodies))
  keep theirs. Deleting a
  material takes it from the faces, which keep their appearances; deleting
  an appearance takes the materials of the faces that had it.
- **Printed.** In a print project
  ([Face colours as filament painting](#face-colours-as-filament-painting))
  each painted filament is a colour and a material: the face's material
  when it has one, with that material's variant for the printer, filament
  values and slicers' own keys (the printer and process stay the body's),
  else the body's. The slots are shared by material and colour across the
  bodies and faces of the export: a face in the colour and material of
  another body prints on that body's slot, two faces of one colour in two
  materials are two slots, and a face in the body's own colour in another
  material is painted on a slot of that material (its triangles carry its
  colour). A face whose material and colour are the body's adds none. The
  same holds for Export, `export` (`model_export`) and Send to Slicer, and
  for print plates: they share the 3MF writer. Faces with an appearance
  only print as before, in the body's material in their colour.

Code: `BodyAttributes::face_materials`, `FaceMaterial`,
`Document::set_face_appearance_with` and
`Document::face_material_indices` in
`core/model/src/document/bodies.rs`; `colored_3mf_mesh`,
`paint_filaments` and `write_3mf` in `core/model/src/exchange.rs`. Tests:
`core/model-tests/print/src/painted_faces_tests.rs` (mock kernel: the five
presets of the reported design, saved and opened again, each written once
with its preset name, nozzle temperature and colour, the yellow faces on the
separate body's slot; two faces of one colour in two materials and a face of
the body's colour in another material; appearance-only faces unchanged; set,
listed, kept, cleared, undone and refused through the model commands).

## Project and Design Instructions

Guidance for AI assistants written once, the way a software project keeps
an agents file: modelling conventions, design intent, working practices.
**Project Instructions** apply to every design of a project: Markdown in
the project's shared settings (the marker, `set_project_settings` with
`shared.instructions`, versioned like the other shared settings; empty or
null clears them). **Design Instructions** go with the design file, also a
design in no project, as a supplement to the project's
(`document/design_instructions.rs`, `api/design_instructions.rs`). Neither
is a comment: no target, no status, no author, no replies; they cannot be
addressed or resolved.

| Command | Fields | Result |
|---|---|---|
| `set_design_instructions` | `text` (Markdown; empty or null clears them; line ends kept as `\n`, trailing blank lines dropped; at most 100,000 characters, no control characters but line ends and tabs) | `changed`, `empty`, `characters` (never the text); undo step `Design Instructions` (`Clear Design Instructions`) unless nothing changes; nothing is recomputed |

| Query | Fields | Result |
|---|---|---|
| `design_instructions` | | `text`, `empty`, `characters`. Through MCP: the scope's status as `agent_instructions` gives it (below), the text only when approved |
| `agent_instructions` | | the instructions that apply, each scope apart: `{"document": "D1", "project": {"status": "approved", "text": "…"}, "design": {"status": "pending"}}`. The model alone answers it without any text (`project` `unavailable`, `design` `none` or `pending`); MCP answers it from the user's approvals |

A scope's `status`: `approved` (with `text`), `pending` (never approved,
or `"changed": true` when approved before with other text), `disabled`
(Open Without AI Instructions; kept out whatever was approved), `none` (no
text; for the project also a design in no project) or `unavailable` (no
approvals could be read).

The design file keeps `"design_instructions": "<Markdown>"` (left out when
empty); the project marker `"instructions"`. Neither ever holds an
approval.

### AI assistant content: what an assistant may read

Instructions, comments, replies, resolutions, comment images and the
Notebook's pages and files are text and pictures from whoever wrote the design or the project, and may hold
indirect prompt injections. MitCad discloses none of it to an assistant
(external MCP clients, the integrated chat, the headless server) until
the user approved that exact content on this computer
(`core/mcp/src/agent_content.rs`):

- **Items**: the project's instructions, the design's instructions, a
  comment's text with its images (`comment:C1`), its resolution
  (`resolution:C1`), each reply with its images (`reply:C1/2`), each piece of a
  page of the Notebook (`page:` and its digest: a new line leaves the others
  approved) and each of its files (`file:photo.png`). An
  item's digest is the SHA-256 of its text, author and its images' names
  and SHA-256s.
- **Approvals** bind the item's source (the design's file or the
  project's folder on this computer, never an id written in the file),
  the item and its digest. They are kept in the user's own file
  (`agent-approvals.json` in MitCad's configuration folder, or
  `MITCAD_AGENT_APPROVALS`), never in a design or a project, and never
  published. A copy, a download or a publication is another source:
  nothing approved. Changed text (an `edit_comment` keeps the author, so
  an author never vouches for the text), a synchronized change, a new
  reply or image: a new digest, pending again. Moving a comment's target
  or any geometry edit changes no item.
- **No tool or command approves**: approvals are made and revoked only by
  the user, in the application's review (Review Content), with Share with
  AI assistants as they write (once, or always with the preference Share what I
  write with AI assistants), before Plan and Run, or with `mitcad-cli ai-content` at a
  terminal, which no MCP tool can run. Approval grants no
  tool, folder, setting or permission.
- **Checked at delivery**: `mitcad://comments`, the `comments`,
  `design_instructions` and `agent_instructions` queries,
  `comment_attachment` (by id), `notebook`, `notebook_page`,
  `notebook_pieces`, `notebook_search`, `notebook_file`, the pages on a
  `drawing`, `mitcad://project/instructions`, the
  chat's attached comments and every subscriber notification follow the
  approvals as they are when the answer is sent, so an answer asked
  before a revocation is withheld when it arrives.
- **Withheld pieces** keep their id, status, target, `label` and `place`
  and say `"content": "pending"` (a resolution: `resolution` null and
  `"resolution_content": "pending"`); the `comments` answer counts them in
  `withheld`. An image not approved is refused in words.

MCP's resource `mitcad://project/instructions` (live) answers as
`agent_instructions` for the design the connection uses; a subscriber
hears when an approval, a revocation, an edit or the design used changes
it. The headless server reads the same approvals file for designs opened
from files: without an approval there, nothing is disclosed.

Tests: `core.model.api` (`design_instructions_5776_tests.rs`: set,
edited, cleared, undone, refused, saved and read back, the model's
answer without the text), `core.vcs` (`instructions_5776.rs`: the
project's instructions versioned and cleared) and `core.mcp`
(`agent_content_tests.rs`: legacy and malicious content withheld, piece
by piece approval, an edit keeping the author, images by id, sources,
the store, document switches, revocations, delivery checks, the headless
server, no approving tool, one design opened without its instructions;
`agent_content_cli_tests.rs` and `cli.ai_content_6100`: `mitcad-cli
ai-content`).

## The material new designs start with

The application's preference Default material (Preferences › Design; Steel
by default) is the default material of a new design's root (`C0`,
`set_component_material`), set as the design is made.

- **The key** is `mitcad/<id>` (a built-in material, else one of MitCad's
  library) or `user/<id>` (My library). A built-in material is named by its
  id; a library's one is copied into the design with its appearances and its
  `origin`, as `set_component_material` with `library` copies it. Empty and
  `mitcad/steel` add nothing: the design is as without the preference.
- **The initial state:** no undo step, and the design is not modified. The
  material's default appearance is the root's `appearance` in
  `component_materials`.
- **A project's new design:** the project command `new_design` takes the key
  as `material` ([Folders and designs](documents.md#folders-and-designs));
  refused with `text`, and when there is no such material.
- **`component_appearance`** in a row of the `bodies` query: the appearance
  a body shows from the component whose default material it is made of, when
  one was chosen with it (`set_component_material`'s `appearance_id`, or a
  new design's default material). Left out for a body with an appearance or
  a material of its own, and where none was chosen. The design's pictures,
  shaded drawing views and STEP, IGES, OBJ, USDZ and URDF files show the
  body in it too (`Document::shown_appearance`).

Tests: `core.model.appearance` (`start_material_6570_tests.rs`) and
`core.vcs` (`folders.rs`: `a_new_design_can_start_with_a_default_material`).

## What a material cuts like

A material's `machining` is what the CAM cuts it by:

| Field | Meaning |
|---|---|
| `group` | the cutting group whose speeds and chip loads it takes, one of the [words](manufacturing.md#cam-the-stock-is-a-material-of-the-design) (`aluminium_6061`, ...); left out: it has no cutting values |
| `numbers` | numbers of its own over the shop's and MitCad's for the group, each optional and above zero: `carbide_vc`, `hss_vc`, `carbide_drill_vc`, `hss_drill_vc`, `tap_vc` (cutting speeds, m/min), `carbide_fz10`, `hss_fz10` (a 10 mm mill's chip load, mm per tooth), `carbide_drill_f10`, `hss_drill_f10` (a 10 mm drill's feed, mm per turn) |

`create_material` and `edit_material` take the fields to change: `machining:
{"group": "titanium_6al4v"}`, `{"numbers": {"carbide_vc": 55, "tap_vc":
null}}`; null takes one away, `"numbers": null` all numbers, `"machining":
null` all of it. A copy (`based_on`) keeps its source's; a new material has
none, whatever its name. Refused: a word that is no group, a number that is
not above zero, a built-in material.

`materials`, `body_material`, `library_items` and `material_dataset` give
`machining`; the first two also `cuts_like`, the group's name ("Aluminum
6061"). Library copies and updates, the [files of
materials](../../../../docs/material-files.md) and the comparison of versions
(by the group's name) have it. The design file writes it with the material
only when it says something.

## Folders of sketches and construction

A sketch or construction geometry can be listed in a folder of its
component's Sketches or Construction folder in the browser, as a body can
in one of its Bodies folder ([Folders of the Bodies
folder](#folders-of-the-bodies-folder)): organization only, like a name.
It changes no geometry, timeline, drawing or export, and nothing is
recomputed.

| Command | Fields | Result |
|---|---|---|
| `set_sketch_folder` | `uid` (a sketch or 3D sketch), `folder` (a name; null or left out: the Sketches folder itself) | `folder` (its folder after it, or null); undo step `Move Sketch1 to Wing` / `Take Sketch1 out of its Folder` unless nothing changes |
| `rename_sketch_folder` | `component` (uid or name), `folder`, `name` | `folder` (the new name, trimmed); every sketch of the component in the folder takes the name; undo step `Rename Wing to Left Wing`, none for the same name |
| `set_construction_folder` | `uid` (a feature of the Construction folder: a construction plane, axis or point, a coordinate system, a curve feature), `folder` (a name; null or left out: the Construction folder itself) | as `set_sketch_folder` |
| `rename_construction_folder` | `component` (uid or name), `folder`, `name` | as `rename_sketch_folder`, for the component's construction geometry |

```json
{"cmd": "set_sketch_folder", "uid": "F1", "folder": "Wing"}
{"cmd": "rename_sketch_folder", "component": "C0", "folder": "Wing", "name": "Left Wing"}
{"cmd": "set_construction_folder", "uid": "F4", "folder": "Ribs"}
```

- A folder is a name: the sketches of a component with the same `folder`
  share it, and so does its construction geometry, each kind by itself; a
  folder nothing names is gone. Folders do not nest. Names are trimmed.
- **Refused:** an empty name; a feature of the other kind or of neither
  (`Plane1 is not a sketch`, `Sketch1 is not construction geometry`); a
  rename of a folder the component does not have there, or to a name
  another of its folders of that kind has.
- The `timeline` and `feature` queries list `"folder"` for a feature in one
  (left out otherwise), `datums` and `datum` for construction geometry.
- Several go into a folder by an array of these commands, one undo step.
- `reorder_folder` changes the order of the folders ([Folders of a
  component's occurrences](assemblies.md#folders-of-a-components-occurrences)).
- An item in a construction set keeps its folder; the browser lists it in
  the set, and in the folder again once it is out of the set.
- A feature moved to another component keeps its folder's name there. A
  copy of a component brings the folders, a copied sketch (Paste) is in
  none.
- The design file keeps it on the feature's entry (`"folder": "Wing"`,
  left out when in none; another value than text is refused, one on
  another feature type is not read). A build before these folders refuses
  a design that has one. A design comparison lists it as a `folder` change,
  and an exported script sets it.

Code: `core/model/src/document/feature_folders.rs`
(`DocState::feature_folders`, `FeatureFolderKind`),
`core/model-commands/src/document/feature_folders.rs`
(`Document::set_feature_folder`, `rename_feature_folder`), the browser's
rows in `app/browser/BrowserPanel.cpp` (`addComponentRows`). Tests:
`core/model-tests/assembly/src/feature_folder_tests.rs`, `app.unit`
(`browser_roles.cpp`, `browser_order.cpp`), the UI test
`tools/ui-browser-folders-test.sh`.
