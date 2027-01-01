# Linked designs and libraries

The model API reference of linked designs, component libraries, Replace Component, Mount Component, purchased items and flow data. [README.md](README.md) lists every topic file.

## Linked designs

A component inserted with `insert_component` and `link` (its default) is
a **linked component**: it shows a design file (or a library's design) and
changes only with it. `insert_component` itself, its fields and the
occurrences it places are in
[Components and occurrences](assemblies.md#components-and-occurrences). A
link holds its design in one of these forms:

- **Flat** (a plain link): the design's visible bodies as one base feature
  of the linked component, its faces `<feature>:import(<j>)`; for a design
  without components, a library part, and chosen parts.
- **With its sketches and construction geometry** (`references`): a flat
  link of a design that shows sketches or construction features
  ([Linked sketches and
  construction](#linked-sketches-and-construction)).
- **Chosen parts** (`parts`): only chosen occurrences and root bodies of
  the design ([Linked parts of a design](#linked-parts-of-a-design)).
- **With its components** (`tree`): the design's components, occurrences
  and joints, read only, so that its occurrence can be made Flexible
  ([A design linked with its
  components](#a-design-linked-with-its-components)).
- **With options** (`parameters`, `config`): a derived part of the design,
  or the tree with options, read in a row and values
  ([Options of inserted components](parameters.md#options-of-inserted-components)).
- **A circuit board** (`insert_board`,
  [Circuit boards](manufacturing.md#circuit-boards)) and
  **an envelope** (`set_link_envelope`, Show as Envelope).

A link follows its file only in the design's project, from the folder of
the design file ([Linked designs from outside the
project](#linked-designs-from-outside-the-project)). The file is read when
the design opens (`update_links`) and on Update Link (`update_link`); what
the reading keeps and follows is in the sections below.

## Linked designs read again while open

`update_links` reads the linked designs' files when a design opens
([Components and occurrences](assemblies.md#components-and-occurrences)).
While the design is open, the `links` query says which of those files
changed since the design took their bodies, and `update_link` reads them
again at once. Both follow a link as `update_links` does: only a file in
the design's project, from `base`, the design file's folder (left out:
the folder the design was read from; a design never saved follows no
link).

| Command | Fields | Result |
|---|---|---|
| `update_link` | `component` (uid or name; left out: every linked design), `base` (optional), `hold_if_breaking` (default false; true: an update that would leave items broken is not made, [Update Link's preview and Re-attach](#update-links-preview-and-re-attach)) | `updated` (the components that took their file again), `messages` (a line per component read), `layers_left_out` (the linked boards read without a layer, [Linked boards read again](#linked-boards-layers-left-out)), `unread_files` (the linked files that were not read, being gone, unreadable, no design or outside the project: each with its line in `messages` as `message` and its absolute `path`; the application's Copy File Path), `broken` (the items the update leaves broken), `held` (true: the update was not made) |

| Query | Fields | Result |
|---|---|---|
| `links` | `base` (optional), `since` (optional: the `revision` of an earlier answer; while the links record the same as then, the answer is `revision` and `same`: true alone, and no linked file is read) | `revision`; `nested`: the components inside linked designs that those link from files of their own (below, "Files linked inside a linked design"); `files_below`: the files that the linked designs link in turn, at any depth and however they are linked, absolute, also those that are not there; `links`: per linked design (not library parts), in the order of the components, `component`, `name`, `path` (as the design saves it), `file` (the file it is followed to; null when not followed), `options` (linked with options, also a design linked with its components and options), `changed` (`update_link` has something to take: the file, or one that its design links in turn at any depth, is not the design the component last took; what is hidden or shown in it, its statistics and its preview do not count), `changed_files` (those files, absolute, the link's own first; `[]`), `digest` (of the design the component last took, which `milestone_of` of the [version history](documents.md#milestones-of-designs) takes), `problem` (why it is not followed or cannot be read, in words; for a file outside the project with the way out: "the file is outside the project, so the link is not followed; to follow it, move the file into the project, or make the folder that holds both a project (File › New Project…), then Update Link"; null), `missing` (the file is followed, but not there; [A linked file that is not there](#a-linked-file-that-is-not-there)) |

- **Files linked inside a linked design**. When a linked subassembly links a part from a
  file of its own, a change of the part leaves the subassembly's file as it was;
  the subassembly's `changed` is true, with the part's file in
  `changed_files`. `nested` has such components, at any depth, in
  the order of the components: `component` (here), `name`, `linked_in` (the
  linked design's component here), `file` (absolute), `changed` (the file
  is not the design the bodies here are from) and `digest` (of that design). Library parts, and files that
  are outside the project of the design that links them, not there or not
  readable, are left out. `update_link` takes such a
  change through the subassembly (below, "Every linked design, all the way
  down"). Edit in Place of the part takes it at once.
  `changed` is false after each.
  The design file has what each component's bodies are from at its top level,
  `linked_nested_files` (`{"C5": {"path": "parts/pin.mitcad", "digest":
  "…"}, "C6": null}`, by the component made here; the path from the linked
  design's folder). A link saved before this takes it when the design is next
  opened, and a subassembly saved before it does not say what its own linked
  designs link until it is saved again. Code:
  `core/model/src/document/nested_links.rs`.
- **Every linked design, all the way down**. `update_link`, its
  `link_update_preview` and `update_links` on opening follow the saved links
  from linked design to linked design, with `component` those below that one. A design whose own links are behind is
  taken with them updated, the deepest first, as opening and saving each by
  hand would give it: a skeleton that was saved alone changes the parts that
  link it, the subassemblies that link those and the design here.
  - It works from the saved files, in memory. It writes no file, makes no
    version and does not read or change what another tab has unsaved. For each
    design that is behind, `messages` ends with "<file> takes the change when
    it is next opened or updated".
  - Each file is read once, so designs that share one take the same. Each
    link is followed from its own design's folder and in that design's
    project.
  - A linked design inside another that is gone, not readable or outside the
    project of the design that links it is named with that design ("in
    Roof.mitcad, Top: cannot read …") in `messages` and `unread_files`; so are,
    in `messages`, two designs that link each other ("in B.mitcad, A: A.mitcad
    links B.mitcad in turn, so neither is updated from the other; …"). What
    that design's file has stays, and the others are taken. A component that
    took a change through such a link before keeps its bodies.
  - What a relationship inside a linked design loses by it is said in a line
    with that design's name. `broken` and `held` are about this design's items.
  - What a component took beyond its design's file is in the design file at
    its top level, `linked_through` (`{"C52": {"C6": "…", "C6/C1": "…"}}`: by the
    component here, the links from its design on and the digests of the
    designs they took), so that a second update has nothing to do and
    `changed` is false.
  - `set_link_paths`, `set_link_parts` and an insert read the linked file as
    it is saved: `changed` is then true while a design below it is newer.
  - Code: `core/model/src/document/link_rebuilds.rs`; tests:
    `core/model-tests/links/src/update_all_links_8165_tests.rs`,
    `core/model-tests/assembly/src/link_update_tests.rs`.
- **One undo step.** `update_link` takes the changed files' bodies (a
  design linked with options its design) as one undo step, `Update Link
  <component>` or `Update All Links`; their links take the files' new
  digests, so `links` says `changed: false` until the files change again.
  A file that did not change gives the line `<component> is up to date
  with <path>` and, when no file changed, nothing changes and there is no
  undo step. A file not followed, not readable or not a design keeps its
  component's bodies with the same lines as `update_links` ("…; it keeps
  the bodies saved with the project"). So does a component whose design no
  longer shows any body ("<component>: <path> has no bodies to show; it
  keeps the bodies saved with the project"); one that holds no bodies yet
  (New Component's In Its Own File) takes a design that still has none, its
  link staying empty. `component` that is no linked design
  (the root, a component of this design, a library part) is refused:
  "<name> is not a linked design; only a design linked from a file is read
  again".
- **Bodies that could not be built.** A feature of the linked design that
  fails when the design is read is named in `messages` after the design's
  own line, with the reason, once whether it makes bodies or changes
  others: "<component>: <feature> in <source> could not be built:
  <reason>". The design's other bodies come in, and the component's feature
  keeps the warning ([Failed features of a placed part's
  source](#failed-features-of-a-placed-parts-source)). When no body could be
  built the component keeps the bodies it has ("<component>: <path> has no
  bodies to show; it keeps the bodies saved with the project"), is not in
  `updated` (there is no undo step, unless the design gives it other
  properties) and its link stays `changed`, also when the design is linked
  with its sketches and construction geometry, until the design builds
  again; a file that is then the one its bodies were read from is up to
  date. A design linked with its components takes what was built.
  - A link of chosen parts names what concerns them; a failure elsewhere in
    the design is not named. A chosen body of the design's root whose
    feature fails keeps its saved shape and its id; the line "… is no longer
    in …" is only for a part that is gone from the design.
  - A design linked with options and no components (a derived part) names
    what fails in the part's row and values, from the part's own evaluation
    when it is inserted or its options change; when none of its bodies could
    be built the part itself fails with the reason. One part of a library
    design of several parts names only what concerns its own bodies, and
    fails with the reason when none of them could be built ("its design
    builds none of the bodies of this part (<feature>: <reason>)").
  - `update_links` and Finish Edit in Place give the same lines, and the
    application shows each as a warning. So do `set_link_parts` in its
    `messages`, the library parts read again or taken to another version
    or row, in their lines, and an insert of a linked design or library
    part, Show as Envelope and in Full, and Edit Options, in the answer's
    `link_messages`.
- **Names of joints and other relationships.** The joints, as-built joints,
  rigid groups, constraint sets and motion links of a design linked with its
  components take their names there, as the design spells them, together with
  their definitions, whatever reads the design again (`update_link`,
  `update_links`, Edit in Place, chosen parts, options, a library part's
  version). They are followed by their uids in the design, so names may be
  shared or swapped, and their uids here stay.
  - One renamed here (`rename_feature`) keeps that name; given the design's
    name again, it follows the design again.
  - A design saved before MitCad recorded the names cannot tell the two
    apart. Its links take the names of their designs once, also from an
    unchanged file (read without evaluating it), with a line for each that
    was called otherwise: "<component>: <old> is now called <new>, as in
    <file>; if you chose the old name in this design, rename it again".
    The application shows such a line as information, unlike a value that
    was lost, which is a warning.
  - `update_links` answers `names_replaced`: the components with such a
    line, `[]` when every name was the design's already or is only recorded,
    and for a recorded name that follows a rename. The design's file has the
    old names until it is saved, so a caller that opens it passes
    `names_replaced: true` to [`mark_saved`](documents.md#undo-revisions-and-the-saved-state)
    when the list is not empty: the design stays `modified`.
  - The design file has the names at its top level, `linked_feature_names`
    (`{"F12": "Hinge"}`, by the uid of the feature here), so that a MitCad
    before them opens the design, with the warning of a field it did not
    read. Code: `core/model/src/document/linked_feature_names.rs`; tests:
    `core/model-tests/links/src/linked_feature_names_7367_tests.rs`.
- **The same reading.** `update_links` and `update_link` read a file the
  same way (`core/model/src/document/link_updates.rs`): its digest against
  the link's (`document/design_digest.rs`: of the file's text without what
  is hidden or shown, its statistics, its preview and its conversation; a
  link saved by an earlier MitCad has the digest of the whole text, which
  stays its file's until that changes), its design with its B-rep data from the store of the project
  it is in, its visible bodies (or its envelope, for a link shown by its
  envelope) as the component's base feature's bodies, its mount frames.
  `update_links` keeps the lines as load warnings (`mitcad-cli info`
  prints them as `Warning: …`), and the application shows them in the
  message band when it opens a design. `update_links` ([its
  row](assemblies.md#components-and-occurrences)) answers `messages`,
  `updated` (the components that took their files again, as `update_link`
  answers them), `layers_left_out` and `unread_files` (as `update_link`
  answers them; `core/model-api/src/components.rs`), `names_replaced` (above)
  and `linked_designs` (what evaluating the designs took: [Linked designs
  and the result store](#linked-designs-and-the-result-store));
  `Document::update_links` gives the lines alone,
  `Document::update_links_done` gives `LinksUpdated` with `updated`,
  `layers_left_out`, `unread_files`, `names_replaced` and `work`.
- What the reading keeps of the faces, names and ids of the linked bodies
  and of the sketches a link brings: [Linked faces followed on a
  reread](#linked-faces-followed-on-a-reread),
  [Names and ids of a linked design's
  bodies](#names-and-ids-of-a-linked-designs-bodies) and [Linked sketches
  and construction](#linked-sketches-and-construction).
- The linked component takes its design's policy with a changed file, and a
  link saved before it did so once from an unchanged one ([Design
  policy](core.md#design-policy), "Linked designs").
- Both are file IO (they read the linked files): not for external
  clients. `mitcad-cli run` runs them (`--query` for `link_update_preview`,
  `--answers` for `update_link`'s answer); its opening reads the linked files
  again as the application's does, so a changed file is taken before the
  script runs, and `run --open <design> --keep-links` leaves the links as
  saved, so that the preview, the `links` query (`"changed": true`) and a
  held `update_link` see the pending update.
- The application's Open Linked Design, Update Link, Update All Links and
  its "<file> changed" notice with Update, the notice of several changed
  files and the Browser's marks (`app/COMMANDS.md`, "Linked designs").

```json
{"query": "links", "base": "/projects/lamp/assembly"}
{"cmd": "update_link", "component": "Electronics", "base": "/projects/lamp/assembly"}
{"cmd": "update_link", "base": "/projects/lamp/assembly"}
```

Tests: `core/model-tests/assembly/src/link_update_tests.rs` (a holder and
its linked designs saved in a project, opened, changed while open, Update
Link and Update All Links undone),
`core/model-tests/assembly/src/empty_link_update_6191_tests.rs` (a link
that holds no bodies yet read again),
`core/model-tests/api/src/nested_link_edit_7205_tests.rs` (`nested`).

## Linked faces followed on a reread

A linked design's bodies are a base feature whose faces are named by
their places in the kernel's face order, `<feature>:import(<j>)`. A
change of the file may give a body more faces and list them in another
order, so that a joint on face 12 would find another face 12. Whenever a
linked file is read again (`update_link`, `update_links` when a design
opens, Edit in Place taken back), or a library part is taken to another
version or row (`update_library_parts`) or a design linked with its
components to other options, the references to the faces of each
linked body that changed follow their faces before the new bodies are
taken (`core/model/src/document/linked_faces.rs`). The faces keep their
names `<feature>:import(<j>)`; a face of the old bodies is found in the
new ones as follows.

- **Each linked body records where it comes from.** A body of a linked
  design (a design's bodies as one base feature, its chosen parts, or a
  design linked with its components) keeps `source` in the base feature's
  body: `{"body": "O3/F2.b0", "faces": [["F2:side(c1[c4,c2])"], …]}`, the
  body in the design (after the occurrences it is placed through, when the
  design's bodies come in as one, so two placements of one body are told
  apart) and the names of each of its faces there, sorted, in the body's
  face order (face `i` is `import(<first face + i>)`), unpainted faces too.
  A record only: it changes neither the body nor its evaluation; the
  reference renames pass over it. The names are read alone
  (`Kernel::face_name_lists`), without the areas and surfaces of the faces,
  which take long on spline faces; a kernel without that call gives them
  through `Kernel::faces`. A mesh body records no names, only
  which body of the design it is; a kernel that
  cannot list faces' names records a body without faces. `threads` beside
  them has the body's threads, cosmetic and modelled, as the design gives
  them (their size, their span in this body's coordinates, how far they
  reach into the cones at their ends and the places of their faces), for [mating threads in the interference
  check](construction-measure.md#interference-of-threaded-joints);
  a link without them, with the cosmetic ones alone (`revision` below
  1), without those on that design's own copies of linked bodies (below
  2), without the sizes the threads were given, from which scaled copies
  take theirs (below 3), or with threads that may lie where the design's
  root places its one component (below 4), gets them as it gets the names. A link shown by
  its envelope, a board and a design without bodies record nothing.
- **Found by its names first.** A face is the one face of the new body of
  the same id that has a name only it had among the old body's faces and
  only that face has among the new body's, when both bodies record names of
  the same body of the design, on a surface of the same type (a plane
  stays a plane, a round face a round face). So a side moved by a width
  change and a hole moved along a board are their faces, wherever they
  are now, and the drawing's dimensions and the joints on them show and
  follow the new sizes.
- **A number is no such name.** A rebuilt sheet metal body names the wall
  of a hole by a number, `F3:sheet_side0(F5:sheet_curve(4))`, that only
  counts the curves of the outline: with one hole less the next hole has it.
  Such a wall is the face at its place (below). Where none is there, it is
  the wall that the same feature made only when each other wall of the same
  kind that this feature made, before and after, is where it was, or it made
  no other. Else it is marked, and never the hole next to it. So when two
  holes of one cut both moved, both are marked, and the update's message is
  `Joint1: a hole or wall it uses on Board has moved or is gone, and which
  one it is now could not be told for certain; it stays, marked as broken,
  until you edit it and pick the geometry again`. The numbers that count are
  those of a curve that a feature made in another feature's panel (a cut, a
  hole, a perforation) and those from 1000000 on (the outline of a body
  converted to sheet metal). A flange's own walls have fixed numbers and are
  found by them. The number of a wall in a mirrored or patterned copy
  joined to the sheet may be either: after its place, it is taken when the
  copy has as many walls of the kind as before and no other wall was where
  it leads.
- **Then by its geometry**, where the names do not tell: a body whose
  faces are named by their places in the design (a body read there from a
  STEP or other file, or linked there: `import(…)` names), a link whose
  bodies have no record, a face whose names changed. Each face that a
  feature (a joint's or as-built joint's origin, a constraint row, a
  motion link, a sketch's plane or projection, any feature's pick) or a
  store beside the timeline (comments, decals, drawings' picks,
  annotations) names is looked for among the faces of the new body of the
  same id, as Replace Component looks by place: on the same surface (a
  plane in the same plane facing the same way, a round face on the same
  axis with the same radius, a sphere or torus at the same centre), within
  0.01 mm, and at the same place: of those, the one on which most of the
  points spread inside the old face lie, or most of its own points lie on
  the old face, within 0.01 mm; among equals the one of the same number.
  A face the change makes larger or smaller, or cuts, is still found; a
  face elsewhere on the same plane is not taken for it. Never as a face
  that another old face is by its names: a face that is gone is not taken
  for its neighbour that lies where it was.
- **Renamed there.** A face found under its own number keeps its name; one
  found under another is renamed in every reference, also inside the
  names of edges and vertices and of faces named after it
  (`F20:inst1(F3:import(4))`). So a joint keeps its frame where its face
  keeps its place, and the parts it places do not move.
- **On a body whose id is gone.** When the feature that made a body in the
  design is replaced by another, the body comes in under a new id. What
  used it follows it by names alone ([Picks on a linked body whose id
  changed](#picks-on-a-linked-body-whose-id-changed)).
- **Gone, marked.** A face found by neither (the new body has no face on
  its surface, or none there where it was, or no body took the place of its
  own) becomes a face that no face is (`F3:replaced(F3:import(4))`, as
  Replace Component marks one): what used it stays, fails (a joint does not
  hold) and is marked on the timeline until it is given another face, and the update's
  messages say so per feature: `Joint1: a face it uses on Bracket is no
  longer in the linked design; it stays, marked as broken, until it is
  given another face`.
- **Gone, with a proposal.** When the old and the new body have as many
  faces and the face at the gone face's place in the new body's face order
  is on a surface of the same type (and is not another old face by its
  names), that face is proposed: the new body records it in
  `source.proposed`. Nothing uses it until the person confirms it
  ([Re-attach](#update-links-preview-and-re-attach)).
- **Left as they are.** Faces of a body whose data did not change, of mesh
  bodies, and faces the kernel can neither describe nor measure (the mock
  kernel's) keep their names. A face of a new body may stand for several
  old ones (two faces that became one).
- **Links without a record.** A link whose bodies have no record reads
  its unchanged file once when the design opens (`update_links`, no undo
  step, nothing said): the file is the revision its bodies were read from,
  so the names it gives are theirs; the next change then finds faces by
  them. `update_link` (Update Link) leaves such a read to the next opening
  and changes only what changed.

Following the faces changes nothing else: the link's file and version,
when links are read, unrelated features and annotations, appearances,
and mesh bodies stay as they are.

**Components with options**. The faces of a component
inserted with options are named after those of its design,
`F7:part(F2:top)`, not by numbers. When its version, row or values change
(`update_library_parts`, `set_component_parameters`, a parameter of this
design that a value uses, its file read again), what uses them follows:

- In **another version** as above: by the names in the design, then by the
  place; a face found by neither is marked, `F7:replaced(F7:part(F2:top))`.
- In **other options of the same version** a name is its face wherever it is
  now, but for a wall of a sheet whose name is only a number, which goes as
  above. A face that the options leave out (a boss suppressed in a row) keeps
  its name: what uses it fails and is marked on the timeline, the message is
  `Joint1: a face it uses on Stand is not there in these options; it stays,
  marked as broken, until the options have the face again or it is given
  another face`, and it holds again with options that have the face.
- **The first change of options** of a library part placed unchanged, and
  the options of one `occurrence` alone, put the component in its new
  options in the old one's place
  ([Which components have options](parameters.md#which-components-have-options)).
  What uses its faces, edges and vertices goes by their names in the design,
  wherever the other size has them, then by their place, never to a face that
  is another one by its names. The wall of a sheet that a sketch curve or its
  feature's own scheme names is told by that name too; one whose name is a
  number that only counts goes by its place alone. What is left without geometry is marked, and
  the answer's `link_messages` say so: `Joint1: geometry it uses on Stand is
  not there in these options; it stays, marked as broken, until it is given
  other geometry`.

**A component that does not build.** When a version, a row or values leave a
component with options without bodies, what uses its faces fails and keeps
their names, and the design keeps what the component was when it last built:
its source, row and values (`last_built_parts` at the design file's top level,
the source in `library_sources`). When it builds again, after any number of
such changes and also after a save, that is evaluated once more and the faces
are followed from it as above, and the record goes. Back in the version and
options it last built in, every name is as it was. Where nothing was kept (a
design saved in that state by an older MitCad), a name of the design that tells
its face stays when the component has it, and the rest is marked, also a name
by a number (`F7:part(F1:import(4))`), which another face may have now:
`Joint1: which face it uses on Stand could not be told for certain, as the
component was not built with it before this change; it stays, marked as broken,
until you edit it and pick the geometry again`. So is such a name of a face that
the options left out, when another version has it.

**What a broken joint placed stays.** A joint left broken by any of these (a
linked file read again by `update_link`, `update_links` or Edit in Place
taken back, a library part's version or row, a component's options) no longer
places anything. The components it placed keep the places they have, and so do
those that other joints, rigid groups, constraints and motion links join to
them: each takes its place as its own transform, in the same undo step. A
grounded component stays by itself. When a design opens, its links are read
before it is evaluated; it is then evaluated as its file has it first, only
when a joint is left broken or something is on a face of a component with
options that changed.

Code: `core/model/src/document/linked_faces.rs` (`linked_source`,
`found_by_name`, `claimed`, `proposal`, `Document::link_lacks_face_names`),
`linked_faces/counted.rs` (`Numbering`, `number_tells`: the walls named by a
number), `linked_faces/parts.rs` (`Document::follow_part_faces`: components
with options), `linked_faces/built.rs` (`BuiltPart`: a component as it last
built), `replace_component/own_options.rs` (the first change of
options), `linked_faces/held.rs` (`Document::hold_left`: what a broken joint
placed; `DocState::hold_sides` in `delete_set.rs` and, for what is joined to
what, `joined.rs`), `features/base.rs` (`LinkedSource`). Tests: `core.model`
(`linked_faces.rs`: which face is chosen from how its points agree,
references renamed inside edges, vertices and other names, a gone face
marked once; a moved side and holes found by their names, reordered too;
names of another placement or surface type, or two faces', tell nothing;
a gone face not taken for its neighbour; a proposal only at its place in a
body of as many faces; `import(…)` names tell nothing; `owner.rs`: walls
named by a number, one deleted, moved or both), `cli.link_hole_number` (two
holes of one cut in a sheet, either deleted),
`core/model-tests/links/src/linked_face_names_3643_tests.rs` (the record,
kept in the file, given once to a link without a record when the design
opens and not by Update Link),
`core/model-tests/links/src/linked_face_reads_7297_tests.rs` (every reading
of a link leaves the same design whether the kernel gives the names alone or
with the faces' measures), `cli.linked_face_names.*` (the names, surfaces,
areas and boxes of linked bodies' faces are the design's, in its order),
`cli.link_flange_faces_reported` (a
reported bracket linked and grounded, blocks joined to a renumbered face,
a changed but kept face and a face that goes, a third flange taken by
Update Link: the joints keep their frames and the blocks their places, the
third is marked; skipped without the design), `cli.link_lost_face` (a stand
linked as it is and with options loses the face of a joint, by Update All
Links and by opening: the peg on it, a ring grouped with it and a cap joined
to it stay), `cli.library_part_faces` (a
library part of two bodies, linked in its row and with options, in a version
that numbers its faces otherwise, one without a face, a higher size and a row
without that face; a cap joined to a peg on that face and a ring grouped with
the peg go and stay with it), `cli.library_wall_faces` (a sheet metal library
part: joints on a wall that a wider size moves, and on the rims of two holes
over a version that does not build, then one that counts its walls
otherwise), `cli.link_face_names_reported`
(a reported board: five drawing dimensions and two joints kept with the
new values and places after an edit of its sketch, by Update Link, by the
opening and for a link without a record).

## Update Link's preview and Re-attach

**Update Link's preview.** `update_link` with `"hold_if_breaking": true`
does not make an update that would leave items broken: the answer says
`"held": true` with them in `broken`, found as the update itself finds
them; the design and its undo history stay as they were. Either way the
answer lists `broken`: each `{"kind", "name"}`, `kind` one of `joint`,
`as_built_joint`, `constraint`, `motion_link`, `feature` (with `feature`,
its uid), `annotation` (the model's) or `drawing_annotation` (with
`drawing`, `sheet`, `annotation` (its number) and `type`). An item whose
geometry may be on another body of the linked design now has `"reason":
"owner_changed"` ([Picks on a linked body whose id
changed](#picks-on-a-linked-body-whose-id-changed)); without it the geometry
is gone. An update asked to hold that breaks nothing is made.

```json
{"cmd": "update_link", "component": "Brace", "hold_if_breaking": true}
→ {"updated": ["C1"], "held": true, "messages": [], "layers_left_out": [],
   "broken": [{"kind": "drawing_annotation", "name": "Drawing1", "drawing": "D1",
               "sheet": "Sheet1", "annotation": 3, "type": "linear"}]}
```

**Re-attach.** A face gone with a proposal
([Linked faces followed on a
reread](#linked-faces-followed-on-a-reread)) is put
into what used it only when asked:

| Command | Fields | Result |
|---|---|---|
| `reattach_feature` | `uid` (a feature) | puts the proposed faces into the feature's definition, everything else of it (its parameters, offsets, limits) as it was; one undo step `Re-attach <name>`. Refused with nothing changed when none of its faces has a proposal ("Joint1 uses no geometry of a linked design that another was proposed for; pick it again in its panel") |

| Query | Fields | Result |
|---|---|---|
| `reattach_proposal` | `pick` (any JSON: a drawing's pick, a joint's origin, a feature's definition, a face's name) | `pick` with each face marked gone replaced by the face proposed for it, also inside edges' and vertices' names, or `null` when none is proposed |
| `link_update_preview` | `component` and `base`, as `update_link` takes them | what `update_link` would do, without changing anything, made or not: `updated` (the components it would update), `messages` (with the lines of the faces it would mark as gone), `layers_left_out`, `unread_files` and `broken`. File IO, as `update_link` |

```json
{"query": "reattach_proposal", "pick": {"occurrence": "Brace:1", "geometry": "F3:replaced(F3:import(4))"}}
{"cmd": "reattach_feature", "uid": "F12"}
```

A drawing's annotation takes its new pick through
`edit_drawing_annotation`'s `picks`, its format, tolerance, place and
texts kept.

Code: `core/model/src/document/linked_faces.rs` (`proposal`,
`Document::reattach_proposal`, `Document::reattach_feature`),
`link_updates.rs` (`Document::update_link_checked`). Tests:
`core/model-tests/links/src/linked_face_names_3643_tests.rs` (an update
asked to hold that breaks nothing is made; the proposal in a pick and an
edge's name, none elsewhere), `cli.link_face_names_reported` (a hole gone:
held with that dimension alone listed, then broken alone).

## Names and ids of a linked design's bodies

- **Names.** A linked design's bodies take its names on `insert_component`
  and follow its renames on `update_link` / `update_links`, a name given
  here staying (`document/linked_names.rs`); this holds for surface and
  solid bodies alike.
- **Names with options or in a row.** A design linked with `parameters`
  or `config` gives its bodies the same names as one linked without them.
  They follow the evaluated design: another row or value
  (`set_component_parameters`), a change of a parameter that a value uses
  and an update of the link give each body the name it has in the design
  then, in the same undo step. The link records the names given
  (`LinkLook::name`), so that a name given here stays. A component saved
  before takes the names with the next edit that recomputes the design. A
  library part does the same, with options or without; one of a single
  body is named by its designation. Tests:
  `core/model-tests/links/src/option_body_names_6286_tests.rs`.
- **Ids of a whole design.** When the whole design is read again
  (`update_link`, `update_links`, opening, a design linked with its
  components, and `set_link_parts` back to the whole design), each body of
  the linked base feature that comes from the same body of the design as
  one before (`BaseBody::source.body`) keeps that body's number
  (`<feature>.b<number>`); a body the design gained takes a number after
  every number the feature had, so the id of a body that went is given to
  none and what used it fails with its error instead of taking another
  body. The bodies are listed by their numbers, the gained ones last; no
  `number` is written while the numbers are the places. A link whose
  bodies record no source keeps numbering by places. `set_link_parts` from
  the whole design to chosen parts takes each body's number by its source
  too (`document/linked_numbers.rs`: `keep_source_numbers`,
  `keep_part_numbers`).
- **Ids of chosen parts** ([Linked parts of a
  design](#linked-parts-of-a-design)): each part's bodies keep their
  numbers in the base feature and their face names where they can, so
  that what uses one part keeps working when another part is taken out or
  added; a whole-design link switched to parts gives each part's bodies
  the ids they had in the whole design (while the file is unchanged). A
  chosen root body keeps its number by where it comes from in the design
  (`linked_numbers::keep_chosen_numbers`), so a row that hides or
  suppresses a root body before it, or a file that gained one, gives it no
  other id; a body chosen anew takes its place among the design's shown
  root bodies, after those kept.
- **Ids of a chosen part's bodies in a flat link.** Each body of a chosen
  occurrence keeps its number by where it comes from in the design when
  others of the occurrence go or come back (`keep_part_numbers`). The part
  records its bodies in the design file (`sources`: each a `number` and the
  `body` of the design, `O1/F3.b0`), also one the design does not give now
  (its feature fails, or it is hidden or suppressed): that body has its old
  id when it is back, and a new body takes a number after every one the
  parts have had. `sources` is optional: in a link saved before it the
  sources of the bodies themselves tell, and where these record none the
  part's bodies go by their order once, and that reading records them
  (`update_links` when the design is opened, also of an unchanged file;
  `update_link` only of a changed one).

Tests: `core/model-tests/links/src/skeleton_mixed_3800_tests.rs` (names on
insert, renames followed with a local name kept, the second surface's id
kept when the first is deleted and when a surface is gained, after
reopening), `core/model-tests/links/src/chosen_body_numbers_7203_tests.rs`
(chosen occurrences) and the unit tests of `document/linked_numbers.rs`.

## Linked sketches and construction

A link brings the sketches and construction features a design shows, as
linked features recorded in the link's `references`, in these cases:

- **A skeleton without bodies** (a design with sketches, 3D sketches,
  Curve Through Points curves and construction geometry only): its
  sketches, 3D sketches, curves and construction features ([Linked
  designs without bodies](solid-features.md#linked-designs-without-bodies)).
- **A flat design with bodies, linked whole.** `insert_component` linked
  whole (no `parts`, `parameters` or `config`) of a design that has
  bodies, comes in flat (no component placed in its root, or in its one
  component when read as that) and shows at least one sketch, 3D sketch,
  Curve Through Points curve or construction feature (its light bulb on,
  set or by default: construction features, sketches no feature uses)
  makes the same link as a skeleton
  without bodies: its bodies in the base feature (`linked_tree: true`),
  then every sketch and construction feature of it, recorded in
  `references`, so that a fresh insert and a link made before the design
  had bodies and read again give the same linked features. The bodies of
  such links record their sources (`reference_reread`), so their face
  names are followed as other links' are.
- **A design without components linked in a row.** `insert_component`
  with `path`, `link` and `config` or `parameters` of a design without
  components (made by a derived part, which brings its bodies) that shows
  a sketch or construction feature links every sketch and construction
  feature of it as linked whole does: read in the row and values given
  (the derived part's design), after the derived part and its mount
  frames, recorded in the link's `references`.

Each linked feature takes the design's name and the light bulb it has in
the design: set, or off where the design hides it by default (a sketch
its features use); this holds for skeletons without bodies too.

**Not brought:** a design whose sketches are all used and hidden and that
shows no construction feature (its bodies only, no `references`), designs
with components, chosen parts, copies, envelopes, a library part (also
one of several parts) and a BUILD part.

**Read again in place** (the same feature uids, as `update_link` reads a
link with `references`): `update_link` / `update_links` (and opening) of a
changed file; for a link in a row also `set_component_parameters` with
another `config` or `parameters` (in its undo step) and an edit of this
design's parameters that changes a value bound to them (in the edit's undo
step). A sketch the row or the values no longer have that a feature of
this design uses keeps its last geometry, its line (`… is not in <path> as
this design uses it; …`) in the update's `messages`, or in `link_messages`
of the command that changed the options or the parameter ([Linked lines
read again in an edit](#linked-lines-read-again-in-an-edit)); an unchanged file
read on `update_links` says it again. A value the source's rules refuse
leaves them as they were (the part fails with the rule). The bodies (the
derived part) and `link_options` of a link in a row are read as any
derived part's.

**A plain link that starts to show sketches.** A plain link (no
`references`, `parts`, `envelope` or board; no `tree`, or the `tree` of a
design linked as its one component with nothing placed in it, no options)
whose design comes in flat and shows a sketch or construction feature is
read as `insert_component` reads it fresh (`mixed_read`) by `update_link`,
`update_links` (also on open) and Edit in Place taken back, also when its
file did not change (a file without any sketch or construction feature in
its text is not read for it): its bodies in the base feature, which
becomes `linked_tree: true`, keeping their numbers by their sources
(`keep_source_numbers`; a link of the one component recorded them in that
component, `F2.b0`, and they are matched through its occurrence, `O1/F2.b0`,
as the whole design's read records them: `through_occurrence`), the names
given here and their materials as any Update Link; every sketch and
construction feature of the design added after the base feature and
recorded in `references` (`top` true when the design is read as its one
component, the link's `tree` then dropped). Its line is `<component> is
updated from <path>`, and it is listed in `updated`. After it the link is
read as any link with `references`. A design that shows none is read as a
plain link. Likewise a derived-part link without `references` takes them
when the design read again in its new row, values or file shows one.

**Chosen parts linked whole again.** `set_link_parts` without `parts`
(the whole design again) of a link of chosen parts whose design comes in
flat and shows a sketch or construction feature links it as
`insert_component` links it fresh, in the same undo step `Choose Linked
Parts of <name>`: the bodies in the base feature (`linked_tree: true`),
those chosen before keeping their numbers by their sources and the gained
ones after them, every sketch and construction feature after the base
feature recorded in `references`, `parts` and `tree` dropped. The answer's
`parts` is null.

**Refused** for a link with `references`: `set_link_parts` with parts (`a
design linked with its sketches and construction geometry is linked whole;
…`) and `set_link_envelope` showing the envelope (`… is shown in full;
…`).

**A file that cannot be read.** A link with `references` keeps what it has
with a line in words, without the reason:

- whose file cannot be read: `<component>: its file cannot be read, so its
  linked bodies, sketches and construction geometry could not be read; it
  keeps those saved with the project`;
- whose file holds no design it can read: `<component>: its file is not a
  design that can be read, so its linked bodies, sketches and construction
  geometry could not be read; it keeps those saved with the project`, or
  without bodies `<component>: its file is not a design that can be read;
  it keeps the sketches and construction geometry saved with the
  project`;
- whose design cannot be evaluated: `<component>: its design could not be
  built, so its linked bodies, sketches and construction geometry could not
  be read; it keeps those saved with the project`.

A link without bodies keeps its own lines (`… it keeps the sketches and
construction geometry saved with the project`). The reason, which may name
the file, is the line's agents' detail (its last line `[placed:
{"message", "detail"}]`, `FeatureError::text`): the application shows the
words and logs the detail (`userText`, `agentText` in
`files/MainWindowLinks.cpp`).

Code: `document/link_references.rs` (`mixed_read`, `reference_bodies`,
`shows_references`, `flat`, `linked_bulb`, `plain_link_mixed_read`,
`link_holds_bodies`, `plain_link_top`, `plain_link_switches`,
`options_reference_read`, `options_reference_update`),
`document/link_updates.rs` (`unchanged_switch`, `read_linked_design`,
`file_link_updates`, `apply_link_updates`), `document/link_parts.rs`
(`whole_with_references`), `document/linked_numbers.rs`
(`through_occurrence` keeps a source already through the occurrence),
`document/component_options.rs` (`insert_with_options`,
`set_options_in_place`, `changed_values`, `options_file_updates`,
`apply_file_updates`, `follow_part_references`, called by
`Document::apply_with` beside `follow_tree_options`), `insert_file_reusing`,
`set_tree_bodies`, `set_link_parts`, `chosen_parts`, `set_link_envelope`,
`link_lacks_face_names`. Tests:
`core/model-tests/links/src/skeleton_mixed_3800_tests.rs` (two named
sketches, a named plane and a surface the same through a fresh insert and
Update Link, a sketch on the linked plane following it through Update Link
and reopening, chosen parts and envelope refused),
`skeleton_switch_3874_tests.rs` (a plain link of two named surfaces
switched by Update Link when the skeleton's sketch is shown and a plane
added, the bodies' ids, sources and a local name kept, the same linked
features as a fresh insert, followed again and after reopening; a skeleton
in its one component switched on open; the lines for an unreadable file
and a file that holds no design, and a skeleton without bodies keeping its
line), `skeleton_switch_3920_tests.rs` (a plain link of an unchanged
skeleton showing its sketch and a plane switched on open and by Update
Link, the bodies' ids, sources and a local name kept, as a fresh insert; a
chosen surface linked whole again with the sketch and plane at once, its
id kept, undone in one step; the not-a-design lines in words with the
reason in the detail, with and without bodies),
`insert_row_sketches_4271_tests.rs` (a bar with a shown sketch as long as
its option linked in a row: the same linked sketches as linked whole, the
row's length, read again in place by Update Link of the changed file, by
Edit Options to another row and back by undo; a value bound to a parameter
of this design followed when the parameter changes; a bar whose only
sketch is used brings its bodies only, also in another row), all in
`core/model-tests/links/src/`.

## Linked boards: layers left out

A linked circuit board read again (its `.kicad_pcb` file, a 3D model or
its project file changed) builds each copper and silkscreen layer it is
read with on its own, as `insert_board` does
([a layer that cannot be built](manufacturing.md#board-zone-fills-with-holes)):
a layer that cannot be built is left out, and the board takes the rest of
the file (its outline, the holes chosen, the footprints' components and
the other layers). The line saying which layer and why is one of the
answer's `messages`, after the board component's name (`<name>: the copper
of the board's top could not be built, so it is left out: <the kernel's
reason>`; likewise the bottom's copper and either side's silkscreen), and
the answers list the layers in `layers_left_out`: one entry per linked
board that took its file again without a layer, `{"component", "name",
"layers"}`, `layers` the keys `copper_top`, `copper_bottom`,
`silkscreen_top`, `silkscreen_bottom`; empty when none was left out. So
answer `update_link`, `update_links` and `link_update_preview`, and:

| Command | Added to the answer |
|---|---|
| `set_board_options` | `layers_left_out`: the keys of the one board's layers left out, as `insert_board` answers them; empty when none |

A board whose file could not be taken keeps its bodies, layers and all,
and is not listed; a read with every layer built lists none and adds no
line. `Document::update_links_done` gives `layers_left_out` in
`LinksUpdated` (`BoardLayersLeftOut`: the component and the keys).

The application logs a warning `Board <name>: the layer <key> could not
be built and is left out (the board's line says why)` for each, after
Update Link, Update All Links, opening the design and Board Options…;
the board's line is shown as the other lines of the update, and Board
Options… adds the layers in words to its status bar line
(`app/COMMANDS.md`, "Linked boards read again without a layer").

Code: `core/model/src/document/link_updates.rs` (`file_link_updates`,
`LinksUpdated`, `BoardLayersLeftOut`), `components.rs`
(`update_links_done`), `board_link.rs` (`set_board_options`),
`core/model-api/src/components.rs`, `boards.rs`,
`app/files/BoardInsert.cpp` (`linkedBoardLayersLeftOutLines`,
`boardLayersLeftOutText`). Tests: `core/model-tests/links/src/board_link_tests.rs`
(`a_board_read_again_without_a_layer_that_cannot_be_built_says_which`:
the reader's sample board, its top copper failing in the mock kernel on
Update Link, Board Options and opening, then read with every layer).

## Linked lines read again in an edit

A design linked with its components and options is read again in its
options not only by `update_link` and `update_links` but also by Edit
Options (`set_component_parameters`) and by the refresh after a parameter
edit that changes a bound value (`set_parameter` and every other command
that changes this design's parameters: the tree follows them in the same
undo step); so is a design without components linked in a row with its
sketches. Reading it again writes the lines `update_link` gives in its
`messages`, for example `"slide:1: its own value of Joint1 is dropped, as
slide.mitcad no longer has the joint"` when the new options leave out a
joint that a flexible placement held its own value of. Every command's
answer gives them as `link_messages` (an array of texts, left out when
there are none), in the same words as Update Link's line for the same
change. What fails in the new options is among them ([Failed features of a
placed part's source](#failed-features-of-a-placed-parts-source)):

```json
{"cmd": "set_component_parameters", "component": "slide", "config": "L450"}
→ {"component": "C3", …, "refused": null,
   "link_messages": ["slide:1: its own value of Joint1 is dropped, as slide.mitcad no longer has the joint"]}
{"cmd": "set_parameter", "name": "Drawer", "expression": "450 mm"}
→ {"recomputed": 6, …,
   "link_messages": ["slide:1: its own value of Joint1 is dropped, as slide.mitcad no longer has the joint"]}
```

The undo step is the edit's own: the lines are kept beside the document
(`Document::take_link_messages`) only once the edit's step is taken, and
each command's answer takes those it wrote; an edit that is refused or
cancelled, an undo or a redo gives none. A refresh that the options' rules
refuse keeps the tree as it was and sets its options' `error`, with no
line; the lines are separate from that `error`. The application shows
each line in the message area as it shows Update Link's (`app/COMMANDS.md`,
"Linked lines read again in an edit"). Tests: the model's
`a_dropped_own_value_is_reported_by_edit_options_and_a_parameter_edit`
(`core/model-tests/links`: a slide whose row L450 has no Joint1, switched
to by Edit Options and by the bound parameter, gives the line Update Link
gives when the file loses the joint) and the app.unit test `link_lines`.

## Linked parts of a design

A linked insert takes the whole design, or only chosen parts of it:
occurrences of the design, each by its path from the design's root (the
form `reparent_occurrence` uses: `O1/O4`, or names: `Arm:1/Pin:2`), and
bodies of the design's root by their uids.

```json
{"cmd": "insert_component", "path": "board.mitcad", "base": "/project/designs",
 "parts": {"occurrences": ["Bracket:1", "Frame:1/Chip:1"], "bodies": ["F3.b0"]}}
```

- **What comes in.** Each chosen occurrence comes in as the design places
  it, in the design's coordinates, with the components in it. A component
  the design places twice comes in once for each chosen occurrence: one
  of its two occurrences chosen brings that one only. An occurrence chosen
  inside a parent that is not chosen comes in alone, where the parent's
  placement puts it. A body lies in the most particular chosen part it is
  in. Only visible bodies come in, as a whole-design link takes them; a
  chosen occurrence the design hides brings nothing while it is hidden.
- **The link records them** (`ExternalLink::parts`, in the design file as
  the component link's `parts`: each `occurrence` (uids from the design's
  root) or `body`, its `name` there, the numbers of the bodies it gave,
  `bodies`, and which body of the design each number is, `sources`). A
  design file without `parts` links the whole design.
- **With `copy_into_project`**: the parts are resolved against the copy,
  which has the file's occurrences and body uids, so the `link_parts`
  query of the file asked for (before anything is copied) gives the paths
  and uids to send; the link records them with the copy's path. A part the
  file does not have is refused after the copy is made, as any refused
  insert is (the copy stays).
- **Reading the file again** (`update_links` on opening, `update_link`:
  Update Link, Update All Links and the changed-file notice) takes only the
  chosen parts' visible bodies; a change elsewhere in the design changes
  nothing in the link. Show as Envelope (`set_link_envelope`) makes the
  envelope of what the link holds; another component shown so is one that
  links the same parts of the same file.
- **A chosen part the design no longer has** keeps its saved bodies, and
  the read's messages say so in words, with no ids or paths:
  `Bracket:1 is no longer in board.mitcad; its saved shape is kept`. A
  chosen body of the root that the design still has, but whose feature
  fails, keeps its saved shape too, and the messages name it with the
  reason instead (Bodies that could not be built, in [Linked designs read
  again while open](#linked-designs-read-again-while-open)).
- **Body ids stay** ([Names and ids of a linked design's
  bodies](#names-and-ids-of-a-linked-designs-bodies)).
- **Refused:** `parts` with `"link": false` (a copy takes the whole design),
  with `library`; no part at all; an occurrence the design does not have; a
  body uid that is not a body of the design's root. With `config` or
  `parameters` the parts are read in a preset or options ([Chosen parts in
  a preset](#chosen-parts-in-a-preset)).

`insert_component` ([its entry](assemblies.md#component-commands-and-queries))
takes `parts` (`occurrences`: paths, `bodies`: uids) besides its other
fields and answers as without, plus `parts` (below).

| Command | Fields | Result |
|---|---|---|
| `set_link_parts` | `component` (a linked component: uid or name), `parts` (as `insert_component`'s; null or left out: the whole design), `base` (the folder of a relative link path; left out: the design file's) | `component`, `changed` (false: it linked those parts already, no undo step), `parts`, `messages` (a line per chosen part the design no longer has, per body of the parts that could not be built, and per relationship of a linked tree dropped), `bodies` (the component's bodies now) |

| Query | Fields | Result |
|---|---|---|
| `link_parts` | `component` (a linked component), or `path` (a design file, against `base`), `base`, `rows_only` (default false; true: only the rows are asked for, [below](#rows-read-without-evaluating-the-design)) | `file` (the file's name), `occurrences` (the design's tree from its root: `uid`, `name`, `path` (uids, `O1/O4`), `visible`, `children`), `bodies` (the root's bodies at its marker: `uid`, `name`, `visible`; null with `rows_only` when the design was not evaluated), `chosen` (the component's `parts`; null for the whole design or with `path`), `config` (the row a linked component's chosen parts are read in; null otherwise), `rows` (the design's configuration rows' names in its table's order; empty without a table), `default_row` (null without rows), which Insert Component offers, and `closed` (Only these rows; else the rows are presets) |

`parts` in a result: `{"occurrences": ["O1", "O3/O4"], "bodies":
["F3.b0"], "names": ["Bracket:1", "Chip:1", "Body1"]}` (names in the
order of the parts: occurrences first, then bodies), or null for the whole
design. The `components` query lists a linked component's `link_parts`
in the same form.

**Choosing again** (`set_link_parts`, Choose Linked Parts...) reads the
file from the link's path, as Show as Envelope does, and changes the
choice in one undo step, `Choose Linked Parts of <component>`; nothing
changes when the component links those parts already. A part chosen
before keeps its bodies' ids; one the design no longer has keeps its
saved bodies with the message; a new one must be in the design. A design
linked with options is read in its options ([Chosen parts in a
preset](#chosen-parts-in-a-preset)); a design linked with its components
is pruned ([Choose Linked Parts and Show as
Envelope](#choose-linked-parts-and-show-as-envelope)); a
library part is refused. A link of chosen parts made whole again
(`parts: null`) stays flat; one whose design shows sketches is linked with
them ([Linked sketches and
construction](#linked-sketches-and-construction)).

**What used a part no longer chosen.** A joint whose origin is on a body
of a part no longer chosen keeps the place it had there (its frame,
`ExternalLink::unlinked`, kept with the link in the design file) and gets
the warning "the geometry it joins to is in a part of the linked design
that is no longer linked; it keeps the place it had there" (in words, no
names, ids or paths; the place shows on hover); choosing the part again
lets it follow the part again. Sketches and features that used its
geometry behave as with any reference to geometry that is gone (a
projection keeps its last curves).

Code: `core/model/src/document/link_parts.rs` (`Document::chosen_parts`,
`set_link_parts`, `link_parts_tree`), `components.rs`
(`design_shapes_chosen`), `link_updates.rs`, `envelope.rs`, `joints.rs`
(`EnvelopeSide::Unlinked`); the dialogs in `app/files/FileDialogs.cpp`
(`askLinked`, `chooseLinkParts`). Tests: `core.model`
(`core/model-tests/links/src/link_parts_tests.rs`), the UI tests
`tools/ui-link-parts-test.sh`.

### Rows read without evaluating the design

`link_parts` evaluates the design's timeline to list its root's bodies,
which takes as long as the design is heavy. Insert Component needs the
rows alone before it can ask Linked or Copy, so it asks with
`rows_only`. The design is then evaluated only when it has rows and no
components: such rows are offered when it has bodies. A design without
rows, or with components, is read from its file alone and `bodies` is
null. Everything else in the answer is the same. Choose parts… asks again
without `rows_only`.

Code: `Document::link_parts_tree` (`core/model/src/document/link_parts.rs`),
`MainWindow::insertComponent` and `insertComponents`
(`app/files/MainWindowFiles.cpp`). Tests:
`core/model-tests/links/src/insert_rows_4254_tests.rs`
(`the_rows_alone_are_read_without_evaluating_the_design`) and
`tools/ui-insert-component-wait-test.sh`.

### Chosen parts in a preset

`insert_component` with `parts` and `config` (a preset, or a
configuration row of a design with Only these rows) or `parameters` links
only the chosen root bodies and occurrences of the design, read in that
row and those values: the design is configured first (the row, the
values, its rules and bindings, as
[a design linked with its components and options](parameters.md#options-of-inserted-components)
is), then the chosen parts are taken from it, so geometry, appearance,
suppression and visibility that depend on the values come in as the row
makes them. The design is linked with its components and options
(`ExternalLink::tree` with `options`, the row in `options.config`),
whether it has components or not, with `ExternalLink::parts` recording the
chosen parts as for a plain link.

```json
{"cmd": "insert_component", "path": "chess.mitcad", "base": "/project/designs",
 "parts": {"bodies": ["F4.b0"], "occurrences": ["O1/O2"]}, "config": "Black"}
```

- **Refused:** a row the design does not have (with its rows); values that
  break the design's rules; a chosen part the row or the values take out
  of the design, in words: `A chosen body is not in chess.mitcad in the
  preset No queen: choose another preset or untick it` (`… in the
  configuration row …: choose another row …` with Only these rows). A
  part is never replaced by another.
- **No sharing:** each such insert makes a component of its own. Another
  insert of the same file, with other parts, the whole design or the same
  parts, never reuses it, and it never reuses theirs (it has no options
  source for `component_reuse.rs`, so no variants either).
- **Edit Options** (`set_component_parameters` with `config` or
  `parameters`) reads the chosen parts again in the new row or values, in
  place, one undo step. With `occurrence` (one occurrence only) it changes
  the component in place while it has that one occurrence; with more it is
  refused in words: its occurrences share its options.
- **Choose Linked Parts** (`set_link_parts`) reads the file again,
  configured in the component's options (the file read becomes the source
  it keeps, as Update Link makes it), and takes the new choice from it;
  `null` links the whole design in the same options. Options the file does
  not allow are refused in words.
- **Update Link, Update All Links, opening** read the file in the row and
  values, the chosen parts from it; a part gone keeps what the link has.
- **Ids stay.** The chosen occurrences keep their components and
  occurrences in this design; the chosen root bodies keep their numbers
  ([Names and ids of a linked design's
  bodies](#names-and-ids-of-a-linked-designs-bodies)).
- **With `copy_into_project`** the row is read from the copy, which has the
  file's rows.

Code: `core/model/src/document/link_tree_options.rs`
(`insert_tree_with_options`, `set_tree_options`, `follow_tree_options`),
`link_parts.rs` (`set_link_parts`, `link_parts_tree`), `components.rs`
(`insert_file_reusing`), `link_tree.rs` (`design_tree_in`),
`linked_numbers.rs` (`keep_chosen_numbers`), `component_reuse.rs`
(`options_source`, `set_occurrence_options`). Tests:
`core/model-tests/links/src/link_part_rows_3958_tests.rs` (a chess set:
the king alone in White and in Black, with the pawn, nothing else, no
shared component; ids through Edit Options, Choose Linked Parts, Update
Link, save and reopen, with undo; a removed part and an unknown row
refused; Only these rows; the copy into the project; a design without rows
unchanged) and the unit tests of `linked_numbers.rs`.

### The rows of chosen parts

| Query | Fields | Result |
|---|---|---|
| `link_part_rows` | `path` (a design file, against `base`), `base`, `parts` (as `insert_component`'s) | `rows`: the rows to offer for those parts, in the table's order: the default row (`default` true) whatever it changes, and every other row the design can be read in that gives a chosen part other geometry (its shape's data as placed), appearance, material, visibility or placement than the default row does, or takes it out. Each with `name`, `default`, `affected` (the chosen parts it changes, by their names), `removed` (those it takes out of the design: they cannot be linked in it) and `hidden` (those it hides: they bring nothing in it). A row whose values break the design's rules is left out; a design without rows gives none. Each row is read as an insert reads it. Nothing changes. |

**Each row read once.** `Document::link_part_reads`
(`core/model/src/document/link_parts.rs`) reads the design file in each
of its rows once, for any parts chosen of it: the design configured in
the row as an insert reads it, then every body it shows there, with the
occurrence path it is placed through (or that it is a body of the
design's root), a digest of its shape's data as placed (with its extent)
and what the design gives it (appearance, material, visibility). The
reads are kept beside the document (a side cache, `KeptPartReads`) for
that file, its text's SHA-256 and the document's revision (whose
parameters work out a row's values); one file's reads are kept at a
time, and each row is kept as soon as it is read, so that reads a cancel
stopped go on from the next row. `LinkPartReads::rows_for` then answers
the rows for some ticked parts as a comparison of what was read, without
reading or evaluating the design again: the chosen parts resolved in the
file as it is, each body given to the most particular chosen part it lies
in, and the rows compared with the default row. The file is read each time
to tell whether it changed; a changed file, or a change of the document,
is read again. A body the kernel gives no data for is an error only when a
chosen part has that body. A cancel stops the reads (the recompute and the
loop over the bodies check it), and nothing of the row it stopped in is
kept.

Insert Component's Choose Parts… (`chooseLinkParts` in
`app/files/FileDialogs.cpp`) shows the rows offered under the list,
labelled **Preset** for an open table and **Configuration row** for Only
these rows, as Insert Component's chooser under Whole design is. It asks
`link_part_rows` on the model's worker (app/COMMANDS.md, "Choose Parts
reads the rows off the UI thread"): once for all the parts listed when it
opens, then for the ticks as they are, which the kept reads answer at
once. It keeps the row chosen while it is offered and else chooses the
default. Under it a note says, in words, which ticked parts the row leaves
out (OK stays off) or hides, or that no other row changes the ticked
parts. The insert sends the row as `config`. A design without rows shows
no chooser and links chosen parts as a plain link. Logs: `Choose Parts
rows: White, Black (White chosen)`, `Choose Parts row chosen: Black`,
`Choose Parts row: Black`.

Code: `link_parts.rs` (`link_part_rows`, `link_part_reads`,
`read_part_row`, `LinkPartReads::rows_for`, `KeptPartReads`, `part_at`,
`resolve_parts_in`), `components.rs` (`design_shapes_chosen`: where each
body is placed from, the root's bodies with their names), the api's
`link_part_rows_json` (`core/model-api/src/components.rs`). Tests:
`core/model-tests/links/src/link_part_rows_3958_tests.rs` (the rows offered
for the king, the queen, the pawn and the king with the pawn;
`the_rows_read_once_give_every_ticks_rows_as_the_query_does`: the chess
set's rows read once answer eight sets of ticks, nested ones too, as the
query does, with the answers themselves; refusals; asked again, the kept
reads are used; a changed file and a changed document are read again),
`tools/ui-link-part-rows-test.sh`.

## A design linked with its components

`insert_component` linked (the default) of a whole design that has
components (no `parts`, not a library part; with `parameters` or `config`
too, [Options](#options-of-a-linked-tree)) keeps the design's structure,
read only, so that its occurrence can be made Flexible
([Flexible subassemblies](assemblies.md#flexible-subassemblies))
and moves as a flexible copy does:

- **The linked component** holds the bodies of the design's root as its
  base feature (the link's `feature`; it may hold none, as the root of an
  assembly often has no bodies of its own: the base feature's
  `linked_tree` is then true), and the design's mount frames (below).
- **Each component of the design** becomes a component of its own, named
  as in the design (made unique), holding the component's own visible
  bodies as a base feature (`linked_tree`, in its own coordinates), with
  the materials and appearances the design gives them. Each occurrence of
  the design is placed where the design places it at its marker (in the
  linked component, or in another of these components), grounded,
  shown and see-through as there; a flexible one keeps its values.
- **The design's joints, as-built joints and rigid groups** come along as
  features of the components they belong to (a joint of the design's root
  is one of the linked component), named as in the design where the name
  is free. A joint's origins are fixed planes at the frames the design
  gives them (`{"origin", "normal", "x_axis"}` on the same occurrence
  path), its offset, angle, limits and position numbers: nothing of it
  depends on the design's history. Relationships that do not hold in the
  design and suppressed or rolled-back ones are left out.
- **More read-only relationships.** Constraint sets are copied when each
  reference can be represented by a fixed point, axis or plane. Sets that
  require cylinders, spheres or circles are left out because the fixed
  references carry no radii or curve kinds. Motion links with numeric
  coupling sizes whose both joints come along are copied and follow the
  remapped joints (their uids kept on update, read only, removed when
  gone), so that they move with them, also in a flexible occurrence.
  Picked sizes and cam profiles depend on source topology and are left
  out. Machined occurrences are shown with their component's plain bodies.
- **Mount frames ride on their parts.** Each mount frame of one of the
  design's components goes on the component made for that one: a joint
  origin there, on a fixed plane at the frame in that component's
  coordinates, with its `mount` ([Mount frames](#mount-frames)). The
  insert's `frames` name it with its occurrence through the part
  (`Cylinder:1/Rod:1`), and a placement by such a frame joins that path.
  So what is joined to the frame follows the part when the design's joints
  move it in a flexible occurrence (Drive Joint, a drag, Animate, a motion
  study): a rod clevis on a cylinder's rod end frame moves with the rod.
  The frames of the design's root stay the linked component's own; the
  order of the frames is the design's (Place Component's default is the
  first). Reading the design again (Update Link, other options, another
  version or row) moves each frame where it is: on the part made for its
  component, or, for a link whose frames are on the linked component, on
  the linked component at the root's frame. A frame whose part is not
  made (a part not chosen) stays the linked component's. Another insert
  of the same source in the same values (`reused`) lists the frames on its
  parts too. A flat link (a design without components, or linked as one
  body) keeps every frame on its component. This holds with options or
  without, for a file or a library part.
- **Read only.** Every one of these components is refused as the linked
  component is ("Key is part of Slider, which is linked from
  slider.mitcad; it changes only with that file"): activating it, adding
  or editing its features, `drive_joint` of their joints,
  `set_occurrence_transform`, `set_occurrence_grounded`, deleting an
  occurrence in it, and making an occurrence in it flexible. A drag moves
  a part of it only inside a flexible occurrence of the linked component,
  for that occurrence alone; otherwise it is refused. Shown and
  see-through stay this design's own. A sub-assembly of it is edited in
  place through its design ([Edit in Place](#edit-in-place)).
- **Flexible.** The linked component has components in it, so its
  occurrence can be made flexible (`set_occurrence_flexible`): the
  design's joints then move in the parent for it alone (`drive_joint` with
  `occurrence`, drags, Animate, motion study keys with `occurrence`:
  [Motion study keys for a flexible
  occurrence](#motion-study-keys-for-a-flexible-occurrence)), and the
  parent's joints may join the design's parts (`"occurrence": "O1/O3"`).
  A new occurrence starts Flexible when its mechanism can move
  ([below](#a-new-linked-subassembly-starts-flexible)).
- **Read again** (`update_link`, `update_links`, opening the design):
  everything is updated in place: the bodies, the occurrences'
  placements and grounding, the joints (whose uids stay, so that a
  flexible occurrence keeps its own values of them, within their new
  limits), and a component renamed in the design is renamed. New
  components, occurrences and joints come in. Those the design no longer
  has go, with the features that depend on them, but a part that a
  feature of this design uses (a joint of the parent on it) stays where
  it was with its saved bodies and the line "Key:1 is no longer in
  slider.mitcad; it stays where it was, as this design uses it". A
  flexible occurrence's own values of a joint gone are dropped with the
  line "Slider:1: its own value of Joint1 is dropped, as slider.mitcad no
  longer has the joint". The lines are `update_link`'s `messages` (load
  warnings for `update_links`).
- **At rest.** The design is read with its joints at rest: each free
  motion at its rest value, else at 0 within its limits (the lower limit
  when 0 is below it, the upper when above), the joint's drive
  (`position`) left out and the value written as `start`; an as-built
  joint is held at its rest value or that limit. The placements, frames
  and motion link values read are those of that pose, so that a drive or
  a drag saved in the file moves no link. A flexible occurrence's own
  values still place it. A mechanism of the design (relationships joined
  through the occurrences they join, other than grounded ones and those a
  rigid group joins to one, and through motion links) with a joint,
  as-built joint, constraint set or motion link that does not hold at rest
  but holds as the file has it keeps its joints' drives and drags as the
  file has them: rest values that cannot hold together, such as a closed
  loop that cannot close with every free motion at rest, would otherwise
  leave those relationships out and the parts they place loose. The other
  mechanisms stay at rest. The read then has the line "Some joints of
  slider.mitcad do not hold together at their rest values, so they keep
  the positions the file was saved with; give them rest values at which
  they hold together to bring them in at rest" (`update_link`'s
  `messages`). A display envelope is made of the same pose.
- **Order.** Read again, the joints, rigid groups, constraint sets and
  motion links made for the design keep the order of the design's
  timeline: one the design added goes just after the one before it
  (before the features this design added after the link), and one that
  stands after the next one here (moved earlier in the design) goes just
  before that one, unless it would pass a feature it uses. A rigid group
  joins its members for the joints after it only, so a group the design
  added before its joints holds its members for them here too. (A group
  with its members' placements recorded also puts them back together
  where the joints before it moved them apart; the read keeps that
  record.)
- **Visibility by condition.** An occurrence the design shows by a
  condition (`visible_when`) takes the condition's visibility each time
  the design is read; the others keep the visibility this design gives
  them.
- **The flat form.** A design without components, chosen parts
  ([Linked parts of a design](#linked-parts-of-a-design)), designs without
  components linked with options, library parts (but those whose
  components are joined, [Joints inside a library
  design](assemblies.md#joints-in-library-designs)) and
  a link whose design file records no `tree` keep the design's bodies as
  one base feature, also when they are read again; chosen parts made whole
  again by `set_link_parts` with `null` stay flat too.

The design file records what was made for what in the link's `tree`
(`components`: `source`, `name`, `component`, `feature`, `gone`;
`occurrences`: `source`, `occurrence`, `gone`; `features`: `source`,
`feature`), by the design's uids, its `envelopes` (`detail`,
`feature`, `occurrences`) and its `options` (below); Save Component as
Design keeps it for a linked component inside the saved one. The
`components` query gives the linked component `"link_tree": true` and each
of its components `"linked_in"` (the linked component's uid). A feature of
one of its components opens the linked design's notice.

Code: `core/model/src/document/link_tree.rs` (`Document::design_tree`,
`at_rest`, `DocState::build_link_tree`, `DocState::update_link_tree`,
`frame_home`, `seat_tree_frames`), called from `Document::insert_file` and
`Document::file_link_updates`; `core/model/src/document/link_tree_options.rs`
(options: `Document::insert_tree_with_options`, `set_tree_options`,
`follow_tree_options` from `Document::apply_inner`);
`core/model/src/document/mounts.rs` (`SourceMount::inside`,
`FrameInside`, `evaluated_mounts`, `frame_paths`, `update_tree_mounts`),
the inserts in `components.rs`, `library_parts.rs` and
`link_tree_options.rs`, `component_reuse.rs`; `Assembly::linked_in`,
`DocState::editable`; `crate::joints::resolved_origin_frame`. Tests:
`core.model.links` (`core/model-tests/links/src/link_tree_tests.rs`,
`link_tree_options_tests.rs`, `tree_frames_ride_4955_tests.rs`: mock
kernel, a cylinder-like design in a library in memory: the rod's frame on
the Rod, a part joined to it following the rod when driven within the
options' stroke, kept through other options and a reopen), the UI tests
`tools/ui-linked-flexible-test.sh`, and `cli.pneumatic_cylinders_library` (the
geometry kernel: the library's cylinders of
`tools/libraries/pneumatic-cylinders`,
[docs/libraries.md](../../../../docs/libraries.md#the-pneumatic-cylinder-designs),
a rod clevis following the rod by Drive Joint and in a study).

### Options of a linked tree

With `parameters` (values of the design's user parameters, expressions of
**this** design's parameters or constants) or `config` (a row; alone it is
`parameters: {}`) the design is kept as a source in `library_sources` (as
a design linked with options without components is) and read configured:
its row, the values, the cascade of its rules (constants move, `moves`), a
closed table's row setting its other parameters, its bindings settled;
then read as above. The link's `tree.options` records `source`, `config`
(null: the default row), `parameters` (option → expression text, after
the cascade's moves; a number given is written in the parameter's unit,
`450 mm`), `values` (the values they had, numbers as mm or rad, texts as
they are) and `error` (null, or why the design is not read in the values
now). The first component of a file is named after it (`slide`); an
insert of the same file (the same link path) in the same `config` and
`parameters` texts places another occurrence of that component; other
options make a new component named after the row (`slide (L450)`, made
unique). A copy with options is refused. Chosen parts with options, and
`set_link_parts` of a design linked with options, are read in the options
([Chosen parts in a preset](#chosen-parts-in-a-preset)).

- `set_component_parameters` (`component`, `parameters` with null
  dropping a value, so that the row's holds, no error when there is
  none; `config`) configures the kept source again (a design linked
  without options reads its file and keeps it) and updates the tree in
  place as Update Link does: uids stay, so a flexible occurrence's own
  values stay within the new limits and joints of this design on its parts
  hold. One undo step, `Change Options of slide`; the answer as for a
  derived part, `part` being the linked component's base feature. Values
  that no row of a closed table has together are refused ([Options of
  inserted components](parameters.md#options-of-inserted-components), "The
  rows of a closed table").
- **Bound values.** An edit of this design's parameters, or of a table
  that a value looks up in itself, that changes the values of a design
  linked with options reads it again in its options in that undo step. A
  value its rules or closed table do not allow (or one
  that cannot be evaluated) leaves the tree as it was and sets `error` (the
  rule in words, `refused`'s `text`); the edit itself goes through. A later
  value that is allowed reads it again and clears the error. The lines of
  such a read are the command's `link_messages` ([Linked lines read again
  in an edit](#linked-lines-read-again-in-an-edit)).
- **Read again** (Update Link, Update All Links, opening): a changed file
  becomes the kept source and is read in the options; when a bound value
  breaks its rules the tree stays, the options take the new source with
  the `error`, and `messages` says so.
- **Cut to length.** A library design whose components are joined by
  joints (a piano hinge, a rail with its carriage) and that the manifest
  cuts to length (`build.length`) has its length as an option even when
  the design at its version has none, with the manifest's `min` and `max`
  as its limits, as a single part has ([Parts cut to
  length](#parts-cut-to-length)): for `insert_component` with `library`
  and `parameters`, `set_component_parameters` (Edit Options),
  `update_library_parts` (another version or row), an edit of a parameter
  the options are bound to, `set_occurrence_parameters`, the component's
  options (`component_options`) and the `configure` query, and Show as
  Envelope in its options. So a hinge inserted with `L` = 360 mm is named
  and designated by its length (`Piano hinge L=360`), its options offer `L`
  from the shortest to the longest, and another option changed keeps the
  length. A design with the option, a design not cut to length and a
  design file linked with options (which has no manifest) are read as they
  are. The parts library has no design with components up to 2.13.0, and
  the butt hinge after it is not cut to length; a library of one's own may
  have one that is. Code:
  `core/model/src/document/link_tree_options.rs`,
  `core/model/src/document/component_options.rs` (`insert_library_read`),
  `core/model/src/document/component_reuse.rs`. Test:
  `core/model-tests/links/src/cut_length_trees_5168_tests.rs`.
- **Queries.** The `components` query gives the linked component of a
  tree `link_options`: `config`, `parameters`, `row` (the row its values
  match, null when none), `closed` (whether the source's rows are its only
  combinations; an open table's rows are presets) and `error`; null for a
  tree without options. A design file without components linked with
  options gives the same `link_options` when it was linked in a row or its
  source has rows ([Rows of a design without
  components](assemblies.md#rows-of-a-design-without-components)).
  `configure` with `component` (and an optional `config` to try),
  `library_parts`' and `parts_list`'s `options` give its options as a
  derived part's (`part` its base feature). `link_parts` gives a file's
  `rows` and `default_row`. `links` gives it `options` true.

### Choose Linked Parts and Show as Envelope

- **Choose Linked Parts.** `set_link_parts` prunes the linked tree at the
  selected occurrence paths or root bodies. It preserves the ids of
  retained parts and relationships. A relationship whose endpoints are
  left out is dropped and named in `messages`. A part used by a parent
  feature stays in place as on update. `parts: null` restores the whole
  tree. A link inserted with chosen parts stays flat. Retained placements
  of a source component can have different nested selections. Their
  definitions and relationships are then copied separately, and parent
  joints and constraints follow their new paths. A choice that would
  detach an existing parent relationship on one of those placements is
  refused; the message names the relationship.
- **Show as Envelope.** `set_link_envelope` presents one body for the
  selected occurrence, or for each occurrence of the component with
  `all: true`. Its component and the linked tree stay in the document to
  keep parent relationships and flexible joint values. Showing the
  occurrence in full removes the presentation override. The `components`
  query gives the detail size as `envelope` and the body id as
  `envelope_body` on the occurrence.

### A new linked subassembly starts Flexible

`insert_component` with `link` (its default) of a design with
components, with or without `config` and `parameters`, and another
placement of a linked component the design already has in the same
options (`reused`), make the new occurrence Flexible when the mechanism it
keeps can move: a joint or as-built joint of the linked component, or of a
placement nested in it that the design makes flexible, that is not
suppressed (a row's suppression leaves it out of the link), has a free
motion that is not driven and whose limits leave it travel, and does not
join two parts the design holds fixed (grounded, the component's own
bodies, or tied to those or to each other by a rigid group). Otherwise,
and for a copy, a flat link (chosen parts, a design without components)
and a library part, the occurrence is rigid. The default is part of the
insert's undo step (`Insert <file>`), so one undo takes the occurrence and
its state away; nested placements keep the states the design gives them.
Nothing sets it later: existing occurrences, opening a design,
`update_link`, `replace_component` (whose inserted occurrence goes) and
copies keep their own state, and `set_occurrence_flexible` with `false`
keeps a new placement rigid through saving, reopening and updating the
link. The answer of `insert_component` does not say it; the `components`
query's `flexible` of the occurrence and the `joints` query's `flexible`
entry show it.

Code: `core/model/src/document/flexible_default.rs`
(`DocState::flexible_by_default`, `starts_flexible`), called from
`Document::insert_file_reusing` (`components.rs`),
`insert_tree_with_options` (`link_tree_options.rs`) and `place_shared`
(`component_reuse.rs`). Test:
`core/model-tests/links/src/linked_flexible_default_3608_tests.rs` (a
linked slider and hinge flexible at once, dragged, driven and limited
for one placement alone, the source file unchanged, the insert undone in
one step; rigid-only, jointless and held designs and a copy rigid; the
override kept through saving, reopening and Update Link; a configured
row that suppresses the only movable joint rigid, its other row and a
reused insert flexible; a nested flexible placement counts, a rigid one
does not). Through the application: `tools/ui-linked-flexible-test.sh`
(the linked slider starts Flexible; its row's Flexible turns it off and
on).

## Motion study keys for a flexible occurrence

A key of a motion study may name `occurrence`: a flexible occurrence
whose component's joints (or those of a flexible occurrence nested in it)
the key's joint is one of, as `drive_joint` with `occurrence` takes it.

```json
{"cmd": "add_joint", "kind": "rigid", "flip": true,
 "a": {"occurrence": "Rod clevis:1", "geometry": "F31"}, "b": {"occurrence": "Cylinder:1/Rod:1", "geometry": "F27"}}
{"cmd": "add_motion_study", "name": "Out", "steps": 10,
 "keys": [{"joint": "Rod stroke", "occurrence": "Cylinder:1", "motion": "tz", "points": [[0, 0], [10, 80]]}]}
```

- The key moves the joint for that occurrence alone: playing the study
  (`play_study` and its preview) drives the occurrence's own position of
  the motion, held within the joint's limits (the options' limit of a
  linked design), as Drive Joint in the occurrence does, and stops at the
  first contact of a contact set. The `study_placements` of an animated
  export are worked out with those values too, but the export moves only
  the occurrences the root places, not the parts inside a flexible
  occurrence.
- The design file keeps it as the key's `occurrence` (left out without
  one). `add_motion_study`, `edit_motion_study`, `set_study_key` and
  `remove_study_key` take it (`set_study_key` without a `value` keys
  where the joint is for the occurrence); `motion_studies` gives it with
  `occurrence_name`, `study_values` and `play_study` give the values of
  such keys under `flexible` (per occurrence uid, joint uid and motion).
- A key for an occurrence that is not flexible is refused (`Study1:
  Cylinder:1 is not flexible: make it Flexible to key Rod stroke in it
  alone`), as one of a joint that does not move inside it; the key goes
  with its occurrence when the occurrence is deleted, and playing a study
  whose occurrence was made rigid is refused in words. A key without
  `occurrence` of a joint in a read-only linked design cannot be played
  (`... is linked from ...`).

The Motion Study window keys such joints in their flexible occurrences
too (app/COMMANDS.md, "The Motion Study window's keys of flexible
occurrences").

Code: `StudyKey::occurrence` and `MotionStudy::flexible_values_at` in
`core/model/src/motion.rs`, `driven_flexible`, `sweep_motion` and
`check_study` in `core/model/src/document/motion.rs`,
`core/model-api/src/motion.rs`. Tests:
`core/model-tests/links/src/tree_frames_ride_4955_tests.rs` (a study
keyed for the flexible occurrence played and held at the limit, refused
for a rigid occurrence and for the read-only joint itself) and
`cli.pneumatic_cylinders_library`.

## Geometry links in the timeline

A `timeline` feature that uses geometry of another component directly has
`geometry_links`: one entry per used feature and occurrence pair,
`{"feature": "F3", "source": "O1", "target": "O2", "body": "F3.b0"}`.
`feature` is the feature whose geometry is used: for a face the feature
that made it (not the features in its name's key), for an edge or vertex
the features that made its faces, for a sketch's curve the sketch, for a
curve feature or a construction plane, axis or point that feature.
`source` is the occurrence path from the root to the used geometry's
component and `target` the path at which the using feature's component is
seen (the link's own, else the first path to it); `""` is the root.
`body` is there when the reference names the body the geometry is on (a
sketch's face, a projection's source).

Listed: a planar sketch's plane on another component's face or
construction plane and its linked projections, a 3D sketch's linked
records, construction features' and Flex items' linked datums, sketch
profiles of another component and, for the other linked inputs of
modelling features (keyed by body), the features their references name in
the component each link leads to. Not listed: a reference within one
component (also one made through a link), and the features that use the
referencing feature in turn (an extrude of a linked sketch lists nothing).
The list follows the definition: an edit, a rename (the names are the
Browser's) or an undo that removes the reference removes the entry. The
Browser marks both ends' rows with it
([app/COMMANDS.md](../../../../app/COMMANDS.md), "Geometry links between
components in the Browser").

Code: `core/model-commands/src/geometry_links.rs` (`geometry_links`,
`Document::geometry_links`), `model-api/src/lib.rs` (`timeline_json`).
Tests: `core/model-tests/links/src/geometry_links_3288_tests.rs`.

## Linked items in the import report

An `.f3z` package's top design mostly places the components of the
documents packed with it; the items that came in partly or not at all are
in those documents' own imports. Their entries in
`report.designs[0].references` (`import_f3d`, and the documents they refer
to in turn, in their own `references`) list each item of the document's
own import, as the design's `items` list its own: `item_notes`, in its
timeline's order, each with `index` (its timeline index in its document),
`name`, `type` (its kind), `outcome` (`parametric`, `partial`, `fallback`,
`skipped`), `component` (the component of the document's import it went
into, when not its root), `note` (why it is not parametric, or what was
simplified, the agents' text) and `note_message` (the note in plain words,
as the design's items carry it). `items` counts them by outcome and
`fallbacks` names the fallbacks (`name: why`); a document whose import has
no items lists none. In the text (`mitcad-cli import-f3d`), each partial
item is named under its document's line with its cause, `partial: <name>:
<why>`, after its fallbacks.

Code: `core/import-replay/src/report.rs` (`ReferenceItemReport`,
`DesignReport::item_notes`), `core/ffi-imports/src/f3d_references.rs`
(`import_reference`). Tests: `core.import-replay`
(`linked_documents_list_their_items_with_their_causes`) and
`cli.f3d_reported_package_item_notes` (a document of a reported package:
every linked document lists as many items as it counts, each partial and
fallback item with its cause, and the text names each partial item;
skipped without the package).

## Linked designs from outside the project

A link is followed only to a file in the design's project
([Components and occurrences](assemblies.md#components-and-occurrences)).
So that a link made to a file elsewhere does not silently stop following
it, the application asks `link_check` before Insert Component links a file
and, for a file outside, offers to copy it into the project and link the
copy (`insert_component` with `copy_into_project`), to insert it as a
copy, or to cancel ([app/COMMANDS.md](../../../../app/COMMANDS.md),
"Linked designs"). Save Component as Design asks it too before it replaces
a component with a link to the new file, and offers to save that file into
the `folder` instead. Duplicate Design and Version History's Save Copy As
ask once for all linked designs outside the copy's project, and copy them
into its `folder` as `copy_into_project` does.

| Query | Fields | Result |
|---|---|---|
| `link_check` | `path` (absolute, or relative to `base`), `base` (the design file's folder; left out: a design not saved, which follows no link), `design` (optional: the open design's file) | `file` (absolute), `followed` (a link to it would be followed when the design opens again), `folder` (where `copy_into_project` puts copies: `parts/` of the project, or of the design's folder without a project; null without `base`), `back` (with `design`: the files, absolute, from `file` to `design` along their links when `file` is that design or links back to it, the shortest chain, `[file, sub, design]`; null when none does, and without `design`); reads nothing but the file system's folders, and with `design` the linked design files to walk their links (every link, also one that would not be followed; a file that is missing or unreadable links nothing) |

- **A link back to the open design.** Insert Component and a design
  dropped from the Projects panel onto the 3D view ask `link_check` with
  `design` first and refuse a file whose `back` is not null: the open
  design itself, or a design that links it, directly or through other
  designs, which would make the design a component of itself (linked, or
  as a copy whose linked components link it). The walk is
  `mitcad_model::link_back` (`link_copies.rs`); test
  `link_check_finds_a_chain_of_links_back_to_the_open_design`
  (`core/model-tests/assembly/src/link_copy_tests.rs`).
- **`copy_into_project`.** With `link` (the default) and a `path` whose
  link would not be followed from `base`, `insert_component` first copies
  the file into the `folder` above (made when missing). A name taken
  there gets a suffix (`plate_2.mitcad`, then `_3`, …); nothing is
  written over. The designs the file links whose files are outside the
  project are copied there too, and so on (a design linked twice, or a
  loop of links, is copied once); in the copies, links to the copies name
  them, and links to files in the project name those files from the
  copies' folder, so every one of them is followed; other files are named
  by their whole paths. A component that was up to date with a file is up
  to date with its copy. All copies are made before the first is written,
  so a file that is refused leaves none behind. A copy is a single
  file (version 2): B-rep data and drawings' 2D drafting chunk files
  the file refers to in its own project's
  store go inside; a file whose data cannot be read is refused, and so
  is one with fields a newer MitCad wrote. The originals are not changed.
  The copy is then inserted linked, its path recorded from `base`
  (`../parts/plate_2.mitcad`), and the component is named after the file
  asked for (`plate`, `plate (1)` when taken, unless `name` says
  otherwise). `copied` lists the files copied, the one asked for first:
  `from`, `to` (absolute). A file the link follows, or `"link": false`, is
  inserted as it is (`copied` empty). Without `base` it is refused: "the
  design is not saved yet, so there is no project to copy the file into;
  save the design first".
- **Messages.** A link that is not followed says so in words, with the
  way out and the component's name only, no path: the `update_links` and
  `update_link` line and the `links` query's `problem`
  ([Linked designs read again while
  open](#linked-designs-read-again-while-open)).

Code: `core/model/src/document/link_copies.rs` (`check_link`,
`copy_link_into_project`), `crate::file::relinked_text`,
`NotFollowed` (`core/model/src/document/components.rs`), the API in
`core/model-api/src/components.rs`. Tests:
`core/model-tests/assembly/src/link_copy_tests.rs`,
`core/model-commands/src/file/design_copy_tests.rs`, and the UI tests
`tools/ui-link-outside-test.sh` and `tools/ui-projects-duplicate-test.sh`.

## Edit in Place

<!-- mcp: internal -->

A linked component (a design linked from a file, [Linked designs read
again while open](#linked-designs-read-again-while-open)) edited inside
the assembly that holds it, its changes going to the linked design's own
file. Two documents take part: the holder and the linked design's own
document. Their start and end are therefore functions of both
(`mitcad_model_api::begin_edit_in_place`, `finish_edit_in_place`; the
bridge's functions of the same names, `core/ffi/src/edit_in_place.rs`),
not commands of one, and none of the functions below is open to external
clients. The model's
side is `core/model/src/document/edit_in_place.rs`.

| Function | Request | Answer |
|---|---|---|
| `in_place_target(holder, request)` | `component` (the holder's linked component, or one inside a design linked with its components), `base` (the holder's folder; left out: the one it was read from), `open` (optional: the design is to be opened, not edited in place) | `component` (the holder's component that stands for the design), `file` (the file of the design to give `begin_edit_in_place`; it need not be there), `through` (the files of the linked designs between, the outermost first; empty for a design the holder links itself) |
| `begin_edit_in_place(linked, holder, request)` | `component` (the holder's linked component, uid), `holder` (the holder's name in the messages; left out: its root's name) | `component`, `name` (its name in the holder), `context` (the component of `linked` that shows the assembly), `occurrence` (its occurrence), `feature` (its base feature; null when the assembly has no other body), `bodies` (the assembly's bodies in `linked`), `active` (the component active in `linked`: its root, or the sub-assembly edited) |
| `finish_edit_in_place(holder, linked, request)` | `component`, `base` (the holder's folder; left out: the one it was read from), `discard` (optional), `keep_pending` (optional) | `changed` (the design changed in the mode), `saved` (its file holds it), `updated` (the components that took it), `messages` (a line each, as `update_link`'s: `<name> takes the edits made in place`), `label` (the holder's undo step, null without one) |

- **What may be edited in place.** A design linked from a file, shown in
  full: refused in words for a component that is not linked ("<name> is
  not a linked design; only a design linked from a file is edited in
  place"), a library part ("…; it changes only in its library"), a
  design linked with options and one shown by its envelope ("…; show it in
  full first"). A design is edited in place in one holder at a time. A
  component inside a design linked with its components, a sub-assembly of
  it, is edited in place through that design
  ([An assembly's datums and patterns of components](assemblies.md#assembly-datums-and-patterns));
  one the design no longer has is refused ("<name> is no longer in the
  design of <design>; Update Link reads it again").
- **A component the linked design links in turn** from another file is
  edited in that file, since it changes only there: `in_place_target`
  follows the links from file to file, each from the folder of the design
  that has it, to the design that owns the component. The assembly is then
  shown around the holder's component that stands for that design, and
  `active` is that design's root, or its own component. A level that is not
  edited in place is refused with its file and the reason above ("in
  sub.mitcad, Screw is a library part; it changes only in its library"),
  and so is a file that cannot be read. With `open` the chain ends at the
  last design that can be opened, and a design linked with options or shown
  by its envelope is followed too. Code:
  `core/model/src/document/in_place_chain.rs`.
- **The assembly around it.** `begin_edit_in_place` takes from the holder
  every other visible body as it is placed now (the component's own
  occurrences left out), in the coordinates of the component where its
  first occurrence places it, and shows them in `linked` in a component of
  their own, `<holder> (assembly)`, placed in the root, holding them in a
  base feature. That component is read only (`DocState::editable`: "<name>
  is the assembly around the design edited in place; it is shown for picks
  and measures only and changes only in its own design") and runtime only
  (`ComponentDef::in_place`): a save leaves it out (`to_json`,
  `to_project_json`, the autosave's text), so the design stays as it was
  saved (not modified by it), and the design policy does not count what
  refers to it. The root is active. No undo step.
- **The timeline is the design's own.** The assembly's base feature is
  first in `linked`'s features, so that it is computed whatever the
  marker, and it is left out of what the user sees: the `timeline` query
  (and the `report` query's) lists only the design's features, its
  `marker` and the `document` query's `features` and `marker` count
  without it, and the positions commands take are the same: `set_marker`'s
  `position`, `reorder_feature`'s and the `can_reorder` query's `index`,
  `add_feature`'s `index` and a preview's `through` are positions of that
  timeline (`Document::in_place_leading`, the number of features before
  it, is added). The assembly's bodies are still drawn, picked and
  measured; its component stays in the `components` query, as the
  read-only context.
- **Picks of the assembly are frozen.** After every command of `linked` in
  the mode (not undo or redo), what its features refer to in the assembly
  is frozen where it is now, as Save Component as Design freezes what a
  component refers to outside it (`save_component.rs`): a sketch on one of
  its faces lies on a fixed plane, a projection keeps its curves unlinked,
  construction geometry on it becomes fixed geometry, a body of it that a
  feature reads becomes a hidden copy, a move's or pattern's point a fixed
  point, a cut of it is left out, a sketch whose profiles a feature takes
  is copied ([Saving a component as a design](#saving-a-component-as-a-design)).
  It is part of the command's undo step, and the command's answer (the
  last one of an array) lists a line in words for each in
  `in_place_notices`: "Sketch2: its plane on the assembly is fixed where it
  is now; it will not follow the assembly" ("… is left out; the design must
  open on its own" for one that cannot be frozen). A joint or a pattern of
  the assembly's occurrence cannot be frozen: the command is refused
  ("… make joints to the assembly in the assembly itself"). When it is,
  or when a cancel stops the freezing, the design, Undo and Redo are as
  before the command (`Document::taken_back_if_failed`). Each command of an
  array is frozen, or refused, on its own: those before a refused one stay.
- **Cuts leave the assembly alone.** An automatic `cut_scope` never cuts
  the assembly around the design: its row in `cut_targets` is not eligible
  and its `reason` says so ("Part of the assembly around the design, so it
  is left out; the cut changes only the design."). Exclusions of the
  assembly that a command stores (`excluded`, `excluded_bodies`) are
  dropped from the scope in its undo step, without a line in
  `in_place_notices`, and no save and no Finish leaves a cut scope naming
  the assembly; exclusions of the design's own components and bodies stay.
- **Undo and Redo** in the mode take only the steps made in it (the
  `document` query's `undo` and `redo` are null before them): the design's
  earlier steps come back when the mode ends.
- **The `document` query** gives `in_place` while the design is edited in
  place: `holder`, `name`, `context`, `occurrence`, `feature`.
- **Finish.** `finish_edit_in_place` removes the assembly context from
  the source and its undo history. Pending source changes require an
  explicit source save first, or `discard: true` to restore the last
  in-mode save or the starting state. A lock handover can use
  `keep_pending: true` to end the mode with recoverable source changes.
  Only explicitly saved source changes are applied to the holder as an
  undoable link update (the faces of the linked bodies followed as on
  Update Link). Edits the design had before the mode (a lending tab's, or
  those kept from an earlier mode) are among them once they are saved in
  the mode, and `changed` is then true. A body the design shows that could
  not be built is named in `messages`, as `update_link` names it ([Linked
  designs read again while open](#linked-designs-read-again-while-open)).
  The holder's Save writes the holder only.
- **Finish of a design linked in turn.** The holder takes the edit through
  the linked design, which is read from its file with the edited design in
  it, as its own Update Link would leave it: the holder shows the edit at
  once, in one undo step `Edit in Place <name of the edited component>`. The
  files between are not written. Each has a line in `messages` ("sub.mitcad
  takes the change when it is next opened or updated"), and the `links`
  query of the file as it was saved says that its link changed. The
  holder's own link counts as up to date, as the linked design's file is
  the one it read; it is offered again once that file is saved with the
  edit.
- The application's Edit in Place, Finish Edit in Place and their saving
  (`app/COMMANDS.md`, "Linked designs"). The edit lock of a design saved
  in place is held for the whole mode and released after it; a mode is
  refused in words while another user holds it; the design is brought up
  to date when the mode takes its lock; a request for the lock not
  answered within the idle time hands the lock over with the edits kept,
  and Save Source of the kept edits is refused in words while the other
  user holds the lock, the file and its versions unchanged, and saved once
  the lock is free.

```json
{"component": "C4", "base": "/projects/lamp/assembly"}
{"component": "C2", "holder": "holder.mitcad"}
{"component": "C2", "base": "/projects/lamp/assembly"}
```

Tested by `core/model-tests/api/src/edit_in_place_tests.rs` (the mock
kernel: an edit changes the part and, at Finish, the holder's bodies in
one undo step, none when nothing changed; a sketch on the assembly's face
frozen with its line in the same undo step, the part saved and opened on
its own; Undo in the mode only through its own steps; the holder's step
undone after the part was saved, the link changed, Update; discarding
source edits and preserving explicit saves; the refusals; the timeline in
the mode without the assembly, its marker, reorder and `can_reorder`
positions the design's), `edit_in_place_sheet_6946_tests.rs` beside it (a
linked sheet metal design keeps its flange's body through sketches made in
the mode; a body that could not be built is named; edits made before the
mode and saved in it are taken), `linked_failed_bodies_7200_tests.rs` beside
it (such a body of a chosen part, of a design linked with options, and in
the other readings), `nested_link_edit_7205_tests.rs` beside it
(a part linked into a linked design, two and three levels deep, edited from
the outermost assembly; the levels that are refused) and the UI tests
`tools/ui-nested-link-edit-test.sh` (the same with the geometry kernel),
`tools/ui-edit-in-place-sheet-test.sh` (a bent Contour Flange with the
geometry kernel), `tools/ui-scripts/edit-in-place.mitcad-ui` (Linux
`tools/ui-edit-in-place-test.sh`, Windows `app.ui-windows-edit-in-place`;
no timeline row of the assembly, the assembly faded) and
`tools/ui-edit-in-place-project-test.sh` (a project version and the edit
lock of a design saved in place; the lock held for the whole mode,
released after it, and a mode refused in words while another user holds
it; the design brought up to date when the mode takes its lock, a lending
tab's lock, and a request answered from the mode) and
`tools/ui-edit-in-place-lock-timeout-test.sh` (a request not answered
within the idle time hands the lock over with the edits kept; Save Source
of the kept edits refused in words while the other user holds the lock,
the file and its versions unchanged, and saved once the lock is free).

## Saving a component as a design

Save Component as Design (`document/save_component.rs`) writes a
component as a design file of its own: the component's definition becomes
the new design's root. Insert Component's unlinked insert does the same
the other way round, and the same copy does the work (`copy.rs`), so the
new design holds the component's features and timeline (before the
timeline marker; the features keep their names), its sketches and
construction geometry, the design's parameters its expressions use (as
the new design's own, with the tables they look values up in), the
components placed in it with their occurrences, placements and joints,
its materials, appearances, property sets, drawings and design policy, in
the design's units. Linked components and library components inside it
stay linked: a link's path is recorded from the new file's folder, and a
linked component's `tree` is kept. Its purchased items come along
([Purchased items of a design](#purchased-items-of-a-design)).

| Command | Fields | Result |
|---|---|---|
| `save_component_as_design` | `component` (uid or name), `path` (the design file to write), `replace` (default false), `base` (the folder of this design's file, for link paths; the folder it was read from or saved to when left out) | `component`, `path` (absolute), `references` (below), `replaced`, `link` (the path this design records for the new file, with `replace`; else null) |

| Query | Fields | Result |
|---|---|---|
| `save_component_as_design` | `component` | `component`, `name`, `references`, `blocked` (why it cannot be saved, or null) |

- **Refused** for the root (it is the design: Save As), a linked
  component (`… is linked from part.mitcad, a design of its own
  already`) and a library component. The query answers with `blocked`
  instead of an error, for the application's dialog.
- **References outside it.** What the component's features (and those of
  the components inside it) refer to outside it cannot be carried. Each
  reference is frozen at its current geometry in the new design, the way
  a broken link keeps what it last had; this design does not change:
  - a sketch on another component's face or plane lies on that plane,
    fixed: the XY plane with the sketch's frame (`frame`) where the plane
    is now. An origin at the face's center (`origin`) is in that frame and
    is not kept on its own, so the sketch stays in its place;
  - a projection of another component's geometry keeps its curves where
    their sources are now, unlinked, as fixed references (as Clean Up
    Stale Projections unlinks one);
  - a 3D sketch keeps its plane and its kept projections as a planar
    sketch does; its points attached outside are fixed where they are, and
    a reference curve of geometry outside follows a kept curve (a detached
    Reference Edges right before the sketch) that runs where the sketch
    had it. A curve that cannot be kept so (a helix) is listed as left
    out;
  - a Reference Faces or Reference Edges keeps the shape it has, as
    `Detach from Source` does, and forgets its sources outside;
  - a sketch outside the component whose profiles a feature of it takes
    is copied in as a sketch of the feature's component
    ([Sketch profiles of other
    components](sketch-projections.md#profile-links-through-copies-moves-saves-and-replacements));
  - a construction plane, axis or point on other components' geometry
    (`links`, `datum_links`, `origin_links`) becomes a `fixed` one where it
    is now;
  - bodies of other components a feature reads (a combine's tools, an
    extrusion's or revolution's objects, a sweep's path and guide
    surfaces, a split's tools, a derive's bodies, a pulley's, gear's or
    bearing's shaft, a weld's parts, the faces a 3D sketch's points lie on
    and its relations take) become hidden copies of those bodies as they are
    before the feature, in a base feature of the feature's component
    just before it; the feature reads the copies, and the references to
    their faces, edges and vertices (in it and in the features after it)
    name the copies' faces (`<base>:import(<k>)`). A later feature that
    reads the same body as it was (the same link, the same feature's
    result) reads the same copy; one that reads it after another
    component's feature changed it gets a copy of its own. A body transfer
    from outside becomes such a base feature of the bodies it moved in,
    shown, and the transfer goes;
  - the bodies a feature of another component made in it, or in a
    component inside it (a new-component operation, Create Components from
    Bodies), become a base feature of that component before the first
    feature after that one, as they are after it, and the later features'
    references to their faces follow. A frozen body keeps the side it has
    down on the print bed ([A body's print
    orientation](printing.md#a-bodys-print-orientation));
  - a move's points and axes (`from_occurrence`, `to_occurrence`,
    `point_occurrence`, `axis_occurrence`; Move, Move of occurrences, Move
    Face) and a point pattern's target and anchor points (`occurrence`)
    picked on another component become `fixed` points and axes in the
    feature's component's coordinates, without an occurrence: where the
    feature last found them (the points and axis its motion was worked out
    from, the pattern's anchor moved by each element's translation), or,
    for a move along an axis and a feature without a result, where the
    geometry and its occurrence are at the timeline marker. One that cannot
    be found at all stays as it is and is listed as left out (the feature
    then fails in the new design, as it does in this one);
  - a Coordinate System to Coordinate System frame (`frame_to_frame`)
    with a reference picked outside: with nothing of it inside (a
    `coordinate_system` picked outside, or a point and axes all outside, or
    a point outside with its axes left out) the frame is fixed whole where
    it is at the timeline marker: a fixed plane with its X, its flips
    folded in, its `offset` and `angle` kept. With a point and axes partly
    inside, only the references outside are fixed, in the feature's
    component's coordinates, without their occurrence paths: the `origin`
    as a fixed point (`{"point"}`) where it is now, a `z_axis` or `x_axis`
    as a fixed axis (`{"origin", "direction"}`) along the direction it
    gives the frame now (a straight edge pointing away from the frame's
    origin as it is now), before the flips. The references inside, the
    flips, the offset and the angle stay as they are, so the frame still
    turns and moves with the saved component's own geometry in the new
    design. Each reference outside is listed once, `kind` `point` for a
    coordinate system or an origin and `axis` for an axis, `frozen` true
    (false, and the reference left as it is, when it cannot be found at
    the timeline marker);
  - a Shaft Spline that mates the spline of a shaft in another component
    (`mate`, `mate_link`) takes the mate's `standard`, sizes (`module`,
    `teeth`, `reference_diameter`, `pressure_angle`, `root`, `size`) and
    `angle` as its own values, and its mate goes. The sizes are the values
    of the shaft's spline now; the angle is the one that puts the spaces on
    the shaft's teeth where the two are assembled, in the hub's
    coordinates. When the shaft's spline has no result (it is suppressed or
    fails) there is no angle to keep: the command is refused, naming the
    hub's spline and the shaft's occurrence. A hub's keyway that mates a
    shaft's (`shaft_groove`) takes its `standard`, `size`, `width` and
    `angle` alike;
  - an assembly cut's targets in other components (`cut_scope`) are left
    out;
  - joints, rigid groups, motion links and assembly constraints of other
    components that join an occurrence inside it stay in this design and
    are listed as left out;
  - a frozen body keeps the appearances and filament materials of its
    faces, also an appearance that follows a feature outside, by the
    copy's names of them. The attributes of the component's own bodies
    that name such a face (its appearance and filament material, the print
    bed face, the faces of the print appearance) follow those names, as
    the features' references do: the second piece of a Split of a frozen
    body keeps its painted faces and its side down. What was given to a
    face that a feature outside made and no frozen body has goes. The
    print appearance of a frozen body is on the same faces in the new
    design, also when the component's features changed the body, and a face
    that a feature outside made (a hole's) still counts as that kind. The
    wall of a cut in a sheet that a later sheet feature built again, also in
    a mirrored or patterned copy of it, keeps all this by either of its names
    ([`sheet_state`](sheet-metal.md#sheet_state)'s `cut_walls`), on the
    component's own bodies too: the second piece of a Split of such a sheet,
    and a copy of it made in the component.
- `references`, in timeline order: `feature` and `feature_name` (the
  feature that refers; for made bodies and joints the one outside),
  `kind` (`sketch_plane`, `projection`, `construction`, `body`,
  `made_bodies`, `cut_target`, `joint`, `point`, `axis`, `profile`,
  `path`, `mate`),
  `target` (where it points: an occurrence path's name such as `Plate:1`,
  or the component a feature outside is in), `frozen` (false: left out)
  and `message`, one line for the user (`Sketch2: its projection of
  Plate:1, frozen at its current geometry`; `Move3: its point on Plate:1,
  frozen at its current geometry`).
- A joint, bound length or pattern of the component's own that names an
  occurrence outside it cannot be frozen: the command is refused, naming
  them (`Box cannot be saved as a design: Joint3 refers to Plate:1; edit
  them to refer to geometry inside it first`). So are sketch profiles and
  paths outside that cannot be copied or fixed, each with its reason
  ([Paths on another
  component](#paths-on-another-component)).
- The file is a single-file design (version 2), written whole or not at
  all. Without `replace` nothing in this design changes and there is no
  undo step.
- **Replace with a link** (`replace`): after the file is written, the
  component in this design becomes a linked component of it (as
  `insert_component` links one), in one undo step (`Replace Box with a
  Link to Box.mitcad`): its features and the components only it holds go,
  with the occurrences placed in it; a base feature where its first
  feature was, or the feature that made it or a component that goes with
  it, holds the bodies it shows (the visible bodies of it and of
  the components inside it, where its first occurrence places them, in
  its coordinates, keeping their materials, appearances and names, as the
  bodies of an inserted link have the names of its design: [Names and ids
  of a linked design's bodies](#names-and-ids-of-a-linked-designs-bodies),
  and their print orientations as directions turned with the bodies, a
  print bed face by its outward normal (a cut's wall in a sheet by either of
  its names); also the appearances of their
  faces, which the base feature's `bodies` record as given by the file
  (`face_appearances`), so that a face follows the file when the link is
  read again, with the filament materials that some of them have
  (`face_materials`));
  its mount frames and those of the components inside it, each name once, become
  joint origins on fixed planes, as those of an inserted link; the feature
  of another component that made it, or a component that goes with it,
  goes (a new-component operation) or takes its bodies out of the design
  (`remove_body`, for Create Components from Bodies), and so does a body
  transfer's source; a feature
  outside that stands before the component had such a body goes on reading
  the old one. One of these that is suppressed or failed brought no body in:
  it goes, the body stays where it is, and the new design holds its copy of
  the body suppressed. Its
  occurrences, their placements, grounding and visibility stay. What
  refers to its bodies from outside (joints and their origins, links of
  other components' sketches and features, the picks of annotations,
  print plate items of its bodies, comment targets and the drawings'
  recorded view bodies and picks) follows: body ids become the base
  feature's, face, edge and vertex names its faces', and an occurrence
  path through it ends at its occurrence. The body link maps of features
  outside it (`object_links`, `body_links`, `tool_links`, a derive's and a
  construction feature's `links`) are re-keyed to the base feature's
  bodies where their link is seen in it, and their links' `source` and
  `target` through it end at its occurrence too. Refused while a feature
  of it is after the timeline marker, for a component a combine made, for
  one without bodies to show (unless it holds nothing at all, no feature
  and no occurrence: then its link's base feature holds no bodies yet,
  as New Component's In Its Own File makes it), while a component inside it is placed in it
  more than once (`Box cannot be replaced by a link while Pin is placed in
  it more than once`: the references to its body name no placement, so
  they could not follow the right base body), while a construction
  plane, axis or point outside it is on its sketches or construction
  geometry or those of the components in it (`datum_links` seen in it:
  `Box cannot be replaced by a link while Plane4 is on Plane2 in it: …`),
  and while a hub's Shaft Spline outside it mates with a shaft's spline in
  it (`mate_link` seen in it: `Shaft cannot be replaced by a link while
  Shaft Spline2 mates with Shaft Spline1 in it: …`; give the hub's spline
  its own `standard`, sizes and `angle` in place of its `mate` first) or a
  hub's keyway with a shaft's keyway in it (`… a linked component keeps no
  keyways to mate with; give Shaft Groove2 its own size and angle first`),
  since a linked component keeps none; nothing is written then. The links
  of linked components inside it are read from `base` as well (a design
  never saved has no folder of its own). The link's path is relative to
  `base` when the file is in the design's project (or, for a design in no
  project, in its folder), so that it is followed when the design opens
  ([Components and occurrences](assemblies.md#components-and-occurrences)).
  Before it replaces a component, the application asks `link_check` and
  offers to save the file into the project's `folder` instead ([Linked
  designs from outside the project](#linked-designs-from-outside-the-project)).

Code: `freeze_points`, `frame_now`, `frame_parts_now`, `transforms_into`
and `rows_as_items` (`core/model/src/document/save_component.rs`); the face
settings: `core/model/src/document/frozen_faces.rs`. Tests:
`core/model-tests/assembly/src/save_component_tests.rs`,
`core/model/src/document/save_component.rs` (the renames),
`core/model-tests/features-construction/src/frame_move_tests.rs` (a body
moved onto a frame whose origin is on another component's body and whose
axes are on the saved component's own body: saved, only the origin is
listed and fixed, and a taller own body in the new design turns the frame
about the origin, which stays where it was), `cli.sheet_cut_wall_names` (the
walls of holes in a sheet and its copies built again: the print appearance in
the saved design, the side down of the linked body, and what a piece of the
sheet split in the component and that piece's copy keep on them).

## Convert to Features

A placed library part (a [`derived_part`](build.md#derived_part), e.g. a
BUILD timber member or profile, or a part linked with options) is made of
its source evaluated with its configuration row and parameters; its
section cannot be edited. `convert_derived_part` replaces it in its
component with the source's own features, evaluated with the part's row
and values, so that it can be edited like any other part, **with the
assembly kept as it is**. One undo step, `Convert to Features`.

```json
{"cmd": "convert_derived_part", "component": "C3"}
{"cmd": "convert_derived_part", "feature": "F7", "check": true}
→ {"check": false, "component": "C3", "history": true,
   "features": [{"uid": "F21", "name": "Sketch4"}, {"uid": "F22", "name": "Extrude3"},
                {"uid": "F23", "name": "mount:end_a"}, ...],
   "bodies": {"F7.b0": "F22.b0"}, "rewritten": ["Joint2", "Constraint1", "Sketch5"]}
```

| Command | Fields | Result |
|---|---|---|
| `convert_derived_part` | `feature` (the `derived_part`) or `component` (the part's component: its derived part); `check` (default false: with true nothing changes, the answer says what it would make, or the refusal why not) | `check`, `component`, `features` (`uid`, `name` of each new feature, in timeline order), `history` (false: the source's bodies have no history, the part became a plain body), `bodies` (each body of the part and the body that took its place), `rewritten` (the features whose references were rewritten, by name) |

**What it makes**, at the part's place in the timeline:

- The source's features copied as Paste New copies them (new uids, the
  source's names as they are, as every history copy keeps them; the
  sketches keep their curve ids), evaluated with the part's row: the
  section sketch and its extrusion. The part's `parameters` stand for the
  source's parameters of the same names: the extrusion's distance is the
  very parameter the part's length was (a parameter a
  [`bound_length`](build.md#bound_length) drives keeps driving it). A
  copied feature's own parameter whose expression only names one of the
  part's own parameters gives its slot to that parameter; the part's other
  own parameters go to the first new feature that uses them. The row's
  other parameters come along as user parameters, as Paste New brings a
  design's.
- A mitred end (`ends`) as a construction plane at the end's angle and
  tilt (a plane at an angle through the long side's edge at the end; end
  B's moved along its normal by `L · cos(angle)` so that it follows the
  length) and a box on it that cuts away what is beyond, as the part's own
  cut; the angle stays the part's parameter. Joinery and rips (`cuts`) as
  a box cut each.
- Every `mount:<name>` joint origin of the source copied with its name:
  the component's own mount frames, at the same places, on the copied
  features.
- A source without a section to extrude (no extrusion: an imported
  part's base feature, primitives) becomes a plain body of the component
  (`history` false): one base feature holding the evaluated bodies, its
  faces `<base>:import(<j>)` in the bodies' face order, and its mount
  frames as fixed joint origins `mount:<name>` where they are.

**References follow, nothing is made again.** Every reference to the
part's geometry in the design is rewritten in place: joints, assembly
constraints, rigid groups, motion links, bound lengths, fasteners' joints,
other components' sketch planes, projections, construction planes and
paths, and what the design keeps besides features: annotations, drawings,
CAM setups, analyses, image references, print plates, filament changes,
comments, the directions and axes of explode view steps, the other BUILD
parts' records and faces' appearances. A bare
`<F>` (a comment on the part) becomes the feature of its first body; an
asymmetric fillet's or chamfer's edges whose new names sort their faces
the other way keep their sides (their set split and flipped, as Paste New
does), and a flange whose length or width runs to one of the part's mount
frames, which it reads as a point, reads the joint origin in its place as a
point too and keeps its size (`to_point`, `from_point`:
[picked sizes](sheet-metal.md#flange-sizes-from-picked-geometry)):

| The part's | Becomes |
|---|---|
| `<F>:part(<source face>)` | the copied feature's face of the same source name |
| `<F>:end_a`, `<F>:end_b` | the square end's face of the extrusion (its start or end), or the mitre box's `bottom` |
| `<F>:cut_a(<F>:<face>)`, `<F>:cut_b(...)`, `<F>:joint_<k>(...)` | that face of the end's or the joinery's box |
| `{"mount": "<F>:mount(<name>)"}` | the copied joint origin (`"F23"`), which is a plane, a line (its z axis) and a point (its origin) as the frame was: a construction axis or point, a Flex item's node or a Curve on Face's end on the frame stays, and so does a joint on a fixed point (`{"point": [x, y, z]}`) whose `direction` is along the frame |
| the part's link in a feature's `datum_links` (`{"<F>": {"source": "O1"}}`) | the same link for each joint origin the feature then names (`{"F23": {"source": "O1"}}`), so that a construction plane of another component on the part's frame stays where it was and follows the part; a link the feature used for no frame goes |
| `<F>.b<i>` | the copied features' i-th body |

A saved [Display State](app-and-agents.md#display-states) keeps the light bulbs and the
isolation of the part's bodies for the bodies that took their place, and a
body's place in a construction set is that of the body it became. An
appearance given to the part's feature
([`set_feature_appearance`](app-and-agents.md#appearances-that-follow-a-features-faces))
goes to each new feature that makes or changes faces, before any the source
gave them, so the faces it painted show it still. The part's feature in a
selection set becomes the feature of its first body, as a comment on it does
(`convert_keeps_6311_tests.rs` in `core.model.links`).

Joint values, limits, links and the solved placements stay as they were.
A bound length may end at a joint origin as it ends at a part's frame
(`to`: the plane through its origin across its z axis; `centre` and
`through` measure the bodies of its component). The names of the part's
bodies with the formulas they follow, their attributes, properties and
flat patterns, their mass overrides (at one placement too; else the ones
the part's design gives them) and their
places in selection sets go to the bodies that took their place.

A step of an [explode view](assemblies.md#explode-view-steps) that moves a
body of the part moves the body that took its place, along and about the
same geometry. A view isolated to a body of the part is isolated to the body
it became, and a body the view does not pick (`set_selectable`) is still not
picked, in each occurrence. A step whose direction or axis was already gone
before the conversion does not refuse it: the step reports it as before
(`convert_keeps_6325_tests.rs` in `core.model.build-timber`).

**Refused, not half done.** The command changes nothing when:

- a reference names geometry of the part no new feature makes (a frame or
  face the source does not have): `Convert to Features: a joint would lose
  the part's geometry it is on: the part's features do not make it`, the
  part's face painted on hover, the feature and the name in the detail;
- a feature that built would fail, or an occurrence would move (more than
  1e-6 mm), in the converted design: the failure's places, the names in
  the detail;
- the part is after the timeline marker or suppressed, its source is not
  in the design, its values break a rule of its source, or its source
  places bodies in components of its own;
- the part is one part of a library design of several parts: its design
  would make the other parts' bodies too.

**What is lost.** The component no longer follows its library: its BUILD
record, its library record and its link (of a part linked with options)
go, so library updates and configuration rows no longer change it, and the
BUILD tools that need a member (spacing, fitting fasteners by section,
Timber Frame membership, `build_edit`) no longer treat it as one; it is
listed with the other parts. What its lists showed is kept as properties
of the component in the `Library` set (source `library`): `Designation`,
`Supplier`, `Part number`, `Material`, `Grade` (a member's), `Section`
(`45 x 95 mm`) and `Length`; the parts list reads a stored `Designation`
and `Supplier` for a component that is no library part. The cut list
keeps its row as it was listed (the component's `listed`, saved with it:
its row for itself, the section's area and its source's stock), counted
with the part's quantity, and cuts its stock as before the conversion. A
copy of the component made with `paste_new` keeps the row and the stock too,
also when a body was moved into it and it is copied as its bodies. The
component keeps the source's purchased items as the part's values gave
them ([Purchased items of a design](#purchased-items-of-a-design)). A
source no derived part uses any more goes with the last one.

Code: `core/model-commands/src/document/convert_derived.rs`
(`Document::convert_derived_part`), the copy in `document/copy.rs`
(`copy_component_overriding`), the api in
`core/model-api/src/convert_derived.rs`. Tests: `core.model.build-timber`
(`convert_tests.rs`), `core.model.links` (`convert_keeps_6308_tests.rs`: what
the design keeps of the part's bodies; `convert_frame_links_6940_tests.rs`:
the links of its mount frames; `convert_flange_frame_6945_tests.rs`:
flanges that run to its mount frames; `convert_frame_line_point_6942_tests.rs`:
its mount frames as lines and points), the UI test
`tools/ui-scripts/convert-features.mitcad-ui`.

## Replace Component

`replace_component` swaps a component for another design file, a STEP,
IGES or circuit board file, a library part or another component of the
design, in all its occurrences (`all`, the default) or in the one picked
(This one), and keeps what held it wherever the replacement has the
geometry. One undo step, `Replace Bracket with Bracket_v2` (the old
component's name, then the replacement's as inserted).

```json
{"cmd": "replace_component", "occurrence": "O3", "path": "parts/Bracket_v2.mitcad",
 "base": "/project/designs"}
{"cmd": "replace_component", "occurrence": "O3", "path": "parts/HD-45.step"}
{"cmd": "replace_component", "occurrence": "O3", "path": "boards/switchover.kicad_pcb"}
```

| Command | Fields | Result |
|---|---|---|
| `replace_component` | `occurrence` (uid or path) or `component` (uid or name: its first occurrence); the replacement: `path` (a design file; or a STEP or IGES file, `.step`, `.stp`, `.iges`, `.igs` in any case, with `structure` for a STEP assembly; or a circuit board's `.kicad_pcb`), `library` (a library part, as `insert_component`'s, its row in `config`) or `with` (another component of the design, uid or name); `link` (a design file or library part: default true, linked, else copied with its history; a STEP or IGES file: false only; a board: true only); `parameters` (a design file or library part inserted with options, as `insert_component`'s: an open table's options); `modeled_threads` (a library part's, default false, [Modeled Threads](#modeled-threads-of-a-library-component)); `structure` (a STEP or IGES file only: `components`, the default, or `base`, as `import_file`'s); `all` (default true: every occurrence of the component; false: the one picked); `base` (the folder of relative paths; left out: the design file's); `name` (the inserted replacement's, checked as `insert_component`'s: in all occurrences it keeps its own instead of taking the old one's); `mount_setup` (a mounted component's replacement without a mount setup, [Replacing Build and mounted parts](#replacing-build-and-mounted-parts)) | `component` (the replacement), `name` (its name now), `replaced` (the old component), `removed` (true: it went, no occurrence of it was left), `occurrences` (those that place the replacement now), `references` (each origin or pick that named the old component's geometry, in timeline order: `feature`, `feature_name`, `slot` (a joint's `a`, `b`, `origin`, `from`, `to`, `row 2 (insert): a`, `origin 1`; a joint origin's direction `a: direction`; another feature's field, `projections 1`, `plane`, `bodies 2`), `matched` (`name`, `geometry`, `order`: a mount frame [paired by order](#how-mount-frames-are-paired), to be checked, or null: unmatched) and `message`, in words), `unmatched` (how many found no match), `inserted_name` (the replacement took the old component's name: the name it was inserted with, which `name` gives it; null otherwise, and when that name is only the old one numbered, `Bracket (1)`), `mount_setup_needed` (with `mount_setup: "later"`), `warnings`; with `modeled_threads` `cosmetic_threads` and `cosmetic_threads_message` |

- **A profile placed with Build** replaced by a library's profile cut to
  length stays that Build part, in its place and at its length: the change
  is `build_edit`'s with `part`
  ([Another part for placed profiles](build.md#another-part-for-placed-profiles)),
  the component keeps its uid, and the answer has `build_part` true and its
  `warnings`. With This One and several occurrences the picked one gets a
  component of its own first. Replaced by anything else it is an ordinary
  component: `build_part` is false, and a warning says that it is not in the
  cut list any more.
- **The occurrences stay.** Each replaced occurrence keeps its uid, its
  placement (the replacement takes the old component's place, in its
  coordinates), grounding, visibility and folder, and places the
  replacement. So joints, as-built joints, assembly constraints, motion
  links, rigid groups, Pattern at Points and the other features that name
  occurrences by their paths keep naming them; a flexible occurrence keeps
  being flexible, without its own values of the old component's joints.
  With This one the occurrence takes the replacement's next number
  (`Bracket_v2:1`); the other occurrences keep the old component.
  With all occurrences each keeps its number (`Bracket:2` becomes
  `Bracket_v2:2`), except one whose number an occurrence the replacement
  already had uses (`with`): it takes the next free number.
- **The geometry they join to is re-pointed.** The origins of joints,
  as-built joints, constraint rows, bound lengths and motion links on the
  old component's faces, edges and vertices through a replaced occurrence
  go to the replacement's:
  - **by name** first: the old component's features read as the
    replacement's (a linked design's or library part's base feature as the
    other's, mount frames by their own names as below, other features by
    name and type, then by their order among
    the features of their type), so a face of a part edited and saved
    under another name keeps its name (`F7:import(3)` becomes
    `F12:import(3)`), when the replacement's face of that name is the same
    kind of geometry at the same place;
  - **by place** next: the replacement's face, edge or vertex of the same
    kind at the old one's place, in the component's coordinates, within
    0.01 mm: a plane in the same plane facing the same way, a hole's round
    face on the same axis with the same radius, a circle with the same
    centre, axis and radius, a line with the same ends, a vertex at the
    same point (the kernel lists the replacement's vertices with their
    points, `Kernel::vertex_positions`; a kernel that cannot leaves
    vertices to their names);
  - then by name where the geometry moved (an edited part whose hole is
    elsewhere), and on the same axis or line whatever the size (a hole
    made larger);
  - a face, edge or vertex of the replacement stands for one old one only,
    so a part that lost a face does not give its neighbour's to both;
  - construction geometry (a joint origin of a linked design), sketch
    curves and points and mount frames follow by their features alone,
    never by place (mount frames: [How mount frames are
    paired](#how-mount-frames-are-paired)); a
    joint origin's direction is re-pointed as its point is
    ([Joint directions through Replace Component and
    re-pointing](assemblies.md#joint-references-through-copies)).
- **The other features' picks are re-pointed too**, in both modes: a
  feature outside the old component that picks its geometry through a
  replaced occurrence (a sketch's plane and projections, a derive's
  bodies, construction geometry, a combine's, split's or extrusion's tool
  and object bodies, a sweep's bodies, a move's points and axes, a seat's
  shaft, the axes, path and plane of a Circular Pattern, a Pattern on Path
  and a Mirror of components) keeps its links and occurrence paths, and
  its picks go to the replacement: faces, edges and vertices by name, else by place, as above
  (one face, edge or vertex of the replacement for each old one, shared
  with the joints); bodies, sketches, sketch curves, construction geometry
  and mount frames by the feature map. Which occurrence a pick is seen
  through is the link its feature reads it through, at the place each
  feature type declares (`links_of` in `replace_component/picks.rs`, a
  match that names every feature type): its own link or occurrence path
  (a projection's `link`, a combine tool's or a pattern point's
  `occurrence`, an edge frame's or a body transfer's for the whole
  feature), the one beside its field (`plane_link`, `from_occurrence`,
  `axis_occurrence`, `path_occurrence`, `plane_occurrence`; for the
  `support` of a 3D sketch converted from a planar one its
  `planar.plane_link`, so that plane goes where a planar sketch's goes;
  tests: `core/model-tests/links/src/replace_component_7076_tests.rs`), or
  the map of links by body or feature (`links`, `tool_links`,
  `object_links`, `body_links`, `datum_links`); a link that sees its
  geometry in a [saved Position](assemblies.md#positions-of-an-assembly)
  keeps its `position`; a pick with none is the
  feature's own component's, as its evaluation reads it, and stays; but one
  in the sketch of the feature's linked profiles (a surface sweep's
  `curves`, the axis of a revolution, a path) is read through the profiles'
  link, and goes where they go. So a
  feature that sees the component both through the occurrence replaced
  and through one that keeps it (This one; a sketch projecting a face of
  each) has the picks through the replaced occurrence re-pointed and the
  others kept, each told by its own link; nothing is refused for it. A
  pick through an occurrence that keeps the old component stays. Each
  pick re-pointed or marked is a row of `references` (`slot` the
  feature's field: `projections 1`, `plane`, `bodies 2`). Unmatched, it
  is marked, and the feature stays and fails on the timeline (a
  projection is lost) until it is given other geometry:
  - a face, edge or vertex becomes one on the replacement that no face
    is (`F12:replaced(F7:import(3))`); a Flex item whose end was at such a
    face (`port`) stays where it was and warns that the end is gone. So does
    one whose end was at a face the replacement matches with a face that is
    no end of a pipe or of a Flex item (an imported body's): only that `port`
    is marked, other picks of the face go to the match, and its row says so
    ("the replacement's face there is not an end of a pipe or of a flex item;
    it stays, marked as broken, until it is given new geometry");
  - a body becomes a body of the replacement that is not there, one for
    each body (`BodyUid::missing`, `core/model-base/src/ids.rs`: indices
    counted down from 4294967294, which a design file reads back); the
    feature's error says it in words (`it uses a body of a replaced
    component that the replacement does not have; give it another
    body`), not with the number;
  - a sketch, sketch curve or point, construction geometry or mount frame
    the feature map finds nothing for becomes a face of the replacement's
    first body that no face is (`{"body": "F12.b0", "face":
    "F12:replaced"}`), keeping its own link. A field that takes no face (a
    line's, a point's) gets the edge between that face and itself instead
    (`{"body": "F12.b0", "edge": "E{F12:replaced|F12:replaced}"}`), each
    field by itself, so a feature may name one frame both as a plane and as
    a point; a path (a Pipe's, a Sweep's, a Loft's center line, a plane's or
    a point's along a path, the curve an end of a Curve on Face meets) gets a
    path along that edge (`"edges": [...]`), and so do the `curves` of a
    surface sweep ([Surface sweeps](sweeps-surfaces.md#surface-sweeps)),
    which fails with `the curves it sweeps are on a sketch of a replaced
    component that the replacement does not have; give it other curves`. A
    point of a 3D sketch attached to such geometry (a construction point, a
    sketch's point, the start, middle or end of a curve) gets the vertex of
    that face alone (`{"body": "F12.b0", "vertex": "V{F12:replaced}"}`), its
    own link kept: the 3D sketch fails with `the source of an attachment: the
    component it was on no longer has it; attach the point to another one`
    (`sketch3d.replace_reference` gives it one). A Move/Copy's start or target frame
    ([Coordinate System to Coordinate
    System](solid-features.md#coordinate-system-to-coordinate-system)) takes
    the marker face. A projection of a sketch's or construction geometry
    (a datum; also one that a sketch turned into a 3D sketch keeps) becomes a
    projection of that face (its `source` the face, its
    `body` beside it), a sketch's plane on construction geometry a plane on that
    face, and a link a map by feature kept (`datum_links`) moves to the map
    by body (`links`) under that body; a Pipe or a Loft has no such map, and
    the link goes. The path of a Pattern on
    Path of components becomes a path along an edge of that body that no
    edge is (`{"body": "F12.b0", "edges": ["E{F12:replaced|F12:replaced}"]}`):
    the pattern fails with `its path is on a sketch of a replaced component
    that the replacement does not have; give it another path`. Its row says so
    in words ("the replacement has no sketch geometry that matches it; it stays,
    marked as broken, until it is given new geometry");
  - a profile, which has no place for a face or an edge, names a sketch no
    design has (`FeatureUid::MISSING`, `core/model-base/src/ids.rs`), its
    link gone and its region or curves kept: a region (`{"sketch":
    "F18446744073709551614", "region": "r{c5,c6}"}`; the `profiles` of an
    Extrude, a Revolve, a Sweep, a sheet feature and the others that take
    them, a Cell Grid's `keepouts`, a Loft's `profile` section, a Flex item's
    profile, the `boundary` of a Rectangular Pattern), an entry of
    `profile_curves` (a Sweep's, a Loft's section's) and a Loft's section of
    a sketch's or a curve feature's curves. The `curves` beside marked
    `profiles` are marked so too, both being of one sketch. The feature
    fails with `its profiles or curves are of a replaced component and the
    replacement does not have them; give it others`; its panel opens without
    them;
  - a mark no longer says which sketch or point it was, so two picks may get
    equal marks: two sections of a Loft, two points of a Sweep
    (`profile_points`), a profile and a keep-out of a Cell Grid. Both stay,
    and are not taken for one picked twice, which is refused as ever. Marks
    of two bodies' faces or edges may go to one body of the replacement: two
    `sources` of a Reference Faces or Reference Edges on it stay likewise.
    And one of a body whose other faces matched may go to another body: a
    Curve on Face over several faces stays with them on two bodies;
  - the mate of a hub's Shaft Spline (`slot` `mate`) goes to the
    replacement's shaft spline by the feature map; a spline that mates
    itself is no counterpart. Without one, `mate` names a feature of the
    replacement that is no spline, its `mate_link` kept, and the hub's
    spline fails in words (`the component it mates with has no such
    spline: pick the shaft's spline`) until it is given another mate. The
    mate of a hub's keyway goes to the replacement's keyway likewise; a
    ring's groove is no counterpart of a keyway;
  - a pick into a component inside the replaced one that has no
    counterpart is marked likewise, its link cut at the replaced
    occurrence;
  - an origin plane, axis or point of a component inside the replaced one
    goes to that of the replacement's component paired with it, whether
    that has bodies or not: the definition stays, the link or path goes
    through the new component ("its origin plane is that of the
    replacement's component of the same name"). Such an origin is one a
    construction plane links in its `origin_links` ([Planes from
    another component's origin](construction-measure.md#planes-from-another-components-origin)),
    and one read through the link or occurrence path beside its field or
    its object's own: a sketch's `plane` (`plane_link`), a projected
    `datum`, a move's axis, points, pivot point and frames, the axes of a
    Circular or Rectangular Pattern of components with what the latter
    measures `from` and `to`, the plane of a Mirror of components, a point
    of a Pattern at Points. Without a counterpart it is marked: a plane as
    a face of the replacement's first body that no face is, an axis or a
    point as an edge that no edge is (`{"body": "F12.b0", "edge":
    "E{F12:replaced|F12:replaced}"}`), a projection as above; its path is
    cut at the replaced occurrence, and its link in `origin_links` goes to
    `links` under that body. It is never read from the replacement's own
    origin. An origin of the replaced component itself stays as it is,
    without a row, as a joint's does. Tests:
    `core/model-tests/links/src/replace_component_origins_7081_tests.rs`
    (construction planes) and
    `core/model-tests/links/src/replace_component_origin_paths_7089_tests.rs`
    (patterns, mirrors, moves and sketches).
- **The pattern a pattern of components follows.** A Rectangular,
  Circular or Path Pattern of components that follows a pattern on a
  replaced occurrence (`follow`, [Patterns of
  components](solid-features.md#patterns-of-components)) follows the
  replacement's, found by the feature map, and its copies go to that
  pattern's instances (a fastener set to the new holes). Its row has the
  `slot` `follow` ("its components follow the replacement's matching
  pattern"). Without such a pattern it is unmatched ("the
  replacement has no pattern that matches the one its components follow;
  it stays, marked as broken, until it is given another pattern to
  follow"): `follow.feature` becomes a feature no design has
  (`FeatureUid::MISSING`, `core/model-base/src/ids.rs`,
  `F18446744073709551614`), and the feature stays, places no copies and
  fails with `the components follow a pattern of a replaced component that
  the replacement does not have; give them another pattern to follow`. The
  replacement is not refused for it, also when it has no bodies. Tests:
  `core/model-tests/links/src/replace_component_followed_6583_tests.rs`
  (mock kernel: the three patterns in This one and in All occurrences;
  without a pattern on the replacement; one followed on an occurrence that
  keeps the component, and on a component inside the replaced one).
- **Faces of a derived body further down follow the derive.** A derive
  names the faces of its copy after the source's
  (`F20:inst1(F7:import(3))`). When a derive's body is re-pointed to the
  replacement's, the features after it that name those faces, edges and
  vertices (a sketch on or projecting a derived face, a fillet of its
  edges, and the names made from them further on) are renamed: each old
  face inside the name is matched on the replacement as the picks are,
  by name, else by place (`F20:inst1(F12:import(3))`), else marked
  (`F20:inst1(F12:replaced(F7:import(3)))`). Only the names on a derived
  body whose source was re-pointed change (a derive's body through an
  occurrence that keeps the component keeps its names); each renamed name
  is a row of `references` ("its face is on a body derived from the
  replaced component: it is the derived replacement's face of the same
  name"), and in all occurrences the stores beside the timeline follow
  the renamed names too.
- **Unmatched, kept and marked.** A reference with no match, and one on
  a component inside the replaced one that the replacement has no
  counterpart for ([Components inside a replaced board or
  design](assemblies.md#components-inside-a-replaced-board-or-design)),
  stays:
  its geometry becomes a face of the replacement that no face is
  (`F12:replaced(F7:import(3))`, the old face's name inside), so the
  feature is never deleted; it fails on the timeline (marked) until it is
  given other geometry. Its row's message says so in words: "the
  replacement has no face that matches it by name or by place; it stays,
  marked as broken, until it is given new geometry".
- **The replacement.** A design file or library part is inserted as
  `insert_component` inserts it (a library part in its `config` row, with
  `parameters` an open table's options), its features moved before the
  old component's first feature, so that what joins to it comes after it.
  Another component of the design is used as it is, and must be made
  before the features that join to the old one (`New is made after Joint1
  on the timeline; move it before Joint1 first`).
  - **A STEP or IGES file** comes in as `import_file` with `wrap` brings
    it in (Import's New Component): a copy in a new component named after
    the file, placed in the active component, then put in the old one's
    places as a design is. `structure` says how a STEP assembly comes in.
    A STEP or IGES file is never linked: `link` left out or false; `link:
    true` is refused ("a STEP or IGES file comes in as a copy; it cannot
    be linked"). A changed file is not followed: replace the component
    again.
  - **A board** (`.kicad_pcb`) is linked as `insert_board` links it, read
    with the replaced component's board options (`board_options`) when it
    was a board, else with `insert_board`'s defaults; the link records the
    new path (relative to `base` as `insert_board` records it), so a board
    whose file moved is linked to it again. `link` left out or true;
    `link: false` is refused ("a circuit board stays linked to its file;
    it cannot come in as a copy").
  - What used the old component's geometry is re-pointed as for a design
    file (the old base feature read as the new one's, its faces by their
    names, else by place, else marked), with the same answer.
- **All occurrences.** The old component goes, with its features, the
  components only it held and the feature that made it; its drawings
  become the replacement's (a view of it shows the replacement), and the
  drawings' recorded bodies and picks, comments, print plate items,
  decals and annotations follow its bodies and faces. A replacement of
  the same kind (a linked file for a linked file, a library part for a
  library part, a component of its own for one; a STEP or IGES copy
  replacing a component of the design's own, such as an earlier import; a
  board replacing a linked board or design) takes the old one's name
  unless `name` is given; the reply's `inserted_name` is then its own name
  to offer (the Replace Component dialog's Use the replacement's name).
  The bill of materials and cut lists count the replacement where the old
  one was.
- **Build parts and mounted components.** A Build part's record and a
  mount move to the replacement in the same undo step ([Replacing Build
  and mounted parts](#replacing-build-and-mounted-parts)).
- **Refused**, with nothing changed: an occurrence of a linked design
  (it changes only with that file); a copy a Pattern at Points makes,
  with This one (`Bracket:3 is a copy a Pattern at Points makes; replace
  its source, or all its occurrences`); the component itself, the
  design's root, or a component of a linked design as the replacement; a
  replacement that holds the parent it would be placed in, or one inside
  the component it replaces in all its places; `parameters` with `with`,
  or with a STEP, IGES or board file (`options are for a design file or a
  library part, not for a STEP, IGES or circuit board file`); `structure`
  with any file but a STEP or IGES one; a pick without a counterpart that
  has to be marked while the replacement has no bodies, as the mark is on
  one of them (`Bracket_v2 has no bodies of its own for the joints on
  Bracket to stay on, marked, where it has nothing to match them`; the
  pattern a pattern of components follows needs none); a pick of a sketch or
  construction geometry without a counterpart in a field that takes none of
  the marks above (`Sweep3 uses a sketch or construction geometry of Bracket
  that Bracket_v2 has no counterpart for, where it cannot stay marked; edit
  it to use other geometry first`), which no profile, boundary, curve, path,
  line, plane or point is; and, in all occurrences, while a feature
  still uses the old component's geometry in a way none of the above
  re-points (`Bracket cannot be replaced in all its places while … use
  its geometry; edit them to use other geometry first`).
- **Class:** file IO with `path` or `library` (it reads the file or the
  part, as `insert_component` does); with `with`, the model's own, so an
  external client (the MCP server) can run it. `mitcad-cli run` runs it
  like any command.

Code: `core/model/src/document/replace_component.rs` (`ReplaceWith::Import`,
`ReplaceWith::Board`, `is_import_replacement_path`; the other features'
picks in `replace_component/picks.rs`), `core/model-base/src/topo.rs`
(`FaceName::replaced`), `Kernel::vertex_positions`
(`core/model-base/src/kernel.rs`; OCCT: `datum_vertex_points` in
`core/cpp/bridge/datum.cpp`), the command in
`core/model-api/src/components.rs` (`replace_component`: the path's kind,
`link`, `structure`, `mount_setup`). Tests:
`core/model-tests/links/src/replace_component_tests.rs` (mock kernel: an
edited copy with the same face names keeps both joints; a replacement
without one block keeps the other block's joint by place and reports the
broken one; all occurrences and This one; one undo step and redo; another
component of the design, and refused while it is made after the joint; a
joint on a vertex the replacement renamed in place stays by place; a
sketch's projection follows to the replacement's face in This one and in
All occurrences, and one without a match stays marked and listed; a
library part in another row and with an open table's options; a
projection of a sketch the replacement has no counterpart for stays marked
and listed in both modes; This one with a sketch projecting through both
occurrences re-points the one and keeps the other; a sketch projecting a
derived body's face follows the derive to the replacement and builds; a
derive of a body the replacement does not have fails in words and the
design reads back; a projection seen in a saved Position follows, or stays
marked and listed, with its Position kept), `core/model-tests/links/src/replace_component_files_4113_tests.rs`
(mock kernel: a component imported from a STEP file with a joint on its top
face, replaced by a copy of the file written again with the part moved 10
mm along x and its faces in another order: the joint stays on the top face,
matched by place, the copy takes the old name, is not linked, and one undo
takes it back; `link: true` refused. A board inserted with options of its
own and a joint on its body, replaced by the same `.kicad_pcb` in another
folder: its options, its name and the joint kept, matched by name, the link
on the new path and up to date; `link: false` refused),
`core/model-tests/links/src/replace_component_frames_6931_tests.rs` (mock
kernel: mount frames, [How mount frames are
paired](#how-mount-frames-are-paired)),
`core/model-tests/links/src/replace_component_patterns_6580_tests.rs` (mock
kernel: the axes of a Circular Pattern, the path of a Pattern on Path and
the plane of a Mirror of components go to the replacement's, the copies
with them; without a counterpart each is counted, marked and said; an axis
on an occurrence that keeps the component stays),
`core/model-tests/links/src/replace_component_7075_tests.rs` (mock kernel:
features of a linked region, and a sweep and lofts of curves as a profile,
marked; a surface sweep's curves and a revolution's axis follow the region
to the replacement's sketch; each undone),
`core/model-tests/links/src/replace_component_7250_tests.rs` (mock kernel: a
pattern's boundary, two equal marks in a loft, a sweep and a cell grid, and a
Flex item's port matched to a face that is no end, each kept, marked and
undone; the same section, point or region picked twice refused), the unit
tests of the matching, of the marked picks and the derived names
(`replace_component/picks.rs`) and of
the missing body's ids (`core/model-base/src/ids.rs`); the application's
panel in `app/COMMANDS.md`, "Replace Component".

## Component libraries

Component libraries and the community library are git repositories of
MitCad designs with a manifest; their format is in
[docs/libraries.md](../../../../docs/libraries.md). The model knows no
git: it reads a library's component at a version through a
`LinkResolver` (`core/model/src/library.rs`), which `mitcad-vcs`
implements over the cache of fetched libraries
(`core/vcs/src/library/`). The bridge's `configure_libraries(json)` sets
the cache (`{"root"}`, default `MITCAD_LIBRARIES_DIR`, else the user's
data folder) and installs the resolver for every document; Rust code can
give a document its own (`Document::set_link_resolver`). The resolver
also lists the parts of the libraries on this computer that Build can use
(`LinkResolver::build_parts`, never fetching;
[Hole kinds and hardware](#hole-kinds-and-hardware)).

### Configuration tables

A design's table of sizes and options (`configurations` in the design
file, left out when empty) is described in
[Configurations](parameters.md#configurations-options-rows-and-rules):
its options, open and closed tables, rows, rules, the cascade, the
`configure` command and query and `check_rules`. A library's design is
inserted in one of its rows (`config` below). A design file whose table
has `selectors` opens as a closed table whose options are text parameters
made from the selectors.

### Library parts

`insert_component` with `library` instead of `path` inserts a library's
component: `{"id": "<library id>", "url": "<where it was fetched
from>", "rev": "<commit or tag; left out: the newest here>", "component": "<component id>",
"config": "<row>"}` (`config` left out: the table's default), with
`link`, `transform` and `name` as for files; `standard` and `part` below.
The design is read at that version, the row applied to a copy of its
parameters, and:

- linked (default): its visible bodies in a base feature of a new,
  read-only component (one body is named after the designation), its link
  `path` the design's path in the library; a design whose components are
  joined by joints keeps them and its joints, read only, so that its
  occurrence made Flexible moves them ([Joints inside a library
  design](assemblies.md#joints-in-library-designs)), also
  when inserted with options ([Joints of library parts with options and
  between parts](assemblies.md#joints-of-library-designs-with-options));
  a design of several parts makes a component per part ([Library designs
  of several parts](#library-designs-of-several-parts));
- a copy (`"link": false`): the design with its history in the row (the
  table is not copied), editable.

Either way the component records `library` (in the design file too):
`library` (id), `url`, `rev` (the commit, also for a tag), `label` (the
commit's tag), `component`, `path`, `config`, `license`, `authors`,
`designation` (`ISO 4762 M5x16`), `standard` and `supplier_parts` (below)
and, for a part not for print services, `"non_printable": true` ([Print
service check](printing.md#print-service-check)); a linked part whose
design has options, `"options": true` (its options can be changed:
[Which components have options](parameters.md#which-components-have-options)). The component
is named after the designation unless `name` is given; the undo step is
`Insert <name>`. A library's origins and joint origins are hidden for the
inserted component unless `show_origins` says otherwise ([Origins of
inserted components](#origins-of-inserted-components)).

- **Versions stay.** `update_links` (when a design opens) reads every
  linked library part at its recorded commit and takes new bodies only
  when that design or row differs from what was saved; a library or
  version that is not on this computer keeps the saved bodies with a
  message (`... library mitcad-fasteners v1.0.0 (3f9a2c1) (url) cannot
  be read (...); it keeps the bodies saved with the design`). Nothing
  follows a library's newest version on its own.
- **Materials come along.** The part's bodies are made of the materials
  its design gives them and show its appearances, linked or a copy
  ([Materials of inserted
  components](#materials-of-inserted-components)).
- **Updates are explicit.** `update_library_parts` with `changes`:
  [{`component` (uid or name), `rev` (another version), `config`
  (another row)}] changes linked parts as one undo step (`Update <name>
  to v1.1.0, M5x20` or `Update Library Components`) and returns `changes`
  (`ISO 4762 M5x16: version v1.0.0 (3f9a2c1) -> v1.1.0 (7d0e5b2)`, `...
  size M5x16 -> M6x20`). Parts with and without options can be in one
  command; when one is refused, none changes. A part named after its designation, and its
  body, take the new designation. What is on the part (joints, sketches,
  other picks of its faces, edges and vertices, drawings, annotations)
  follows its faces as Update Link's does, by their names in the design,
  then by their place: a joint stays on its face when the new version lists
  the faces in another order, and goes with it when another size moves it.
  What is on a face that is gone stays, is marked as broken, and `changes`
  has a line for it (`Joint1: a face it uses on Stand is no longer in the
  linked design; it stays, marked as broken, until it is given another
  face`); the components a joint on it placed stay where they are
  ([Linked faces followed on a
  reread](#linked-faces-followed-on-a-reread)). The
  bodies of a part of several keep their numbers by where they come from in
  the design ([Names and ids of a linked design's
  bodies](#names-and-ids-of-a-linked-designs-bodies)). A copied part is
  refused (it does not follow its library). A part with options, a BUILD source and the parts
  inserted together of a design of several parts:
  [Options of inserted components](parameters.md#options-of-inserted-components),
  [Sources](build.md#sources), [Library designs of several
  parts](#library-designs-of-several-parts).
- The comparison of versions (`diff`) shows a part's changes field by
  field (`library.rev`, `library.config`, ...) and a table's changes row
  by row (`configuration M5x16: dk 8.5 mm -> 8.7 mm`).

| Query | Fields | Result |
|---|---|---|
| `library_parts` | none | `parts`: per library component of the design, `component`, `name`, `linked`, `occurrences`, `library` (as recorded), `version` (`v1.0.0 (3f9a2c1)`); a component with options adds `options`: `part`, `source`, `config`, `parameters` (its values as written: the part's own expression, or the name of the design's parameter), `row`, `designation`, `error` (the rule a bound value breaks, or why the source cannot be made; null) and `options` (as the `configure` query's). Each BUILD source is an entry too ([Sources](build.md#sources)): `source`, `component` (null), `name`, `library` (the record: `library`, `url`, `rev`, `component`, `label`, ...), `url`, `rev`, `label`, `designation` (the pattern), `build`, `supplier`, `part_number`, `supplier_url`, `config` (null), `version` and `uses` (the derived parts) |
| `installed_libraries` | none, or any of `search` (words: each is in the component's name, id or category or its library's name or id, in any case), `library` (id or name), `category`, `offset`, `limit` (default 50), `detail` | `libraries`: each library on this computer at its newest version, never fetched: `id`, `name`, `url`, `rev`, `label`, `license`, `access` ([Libraries for subscribers](#libraries-for-subscribers)). Without fields each has `component_count` and `categories` (`{category: number of components}`), no components. With any field, the libraries that have some of the components asked for, each with those `components` (`id`, `name`, `category`, `configurable`; with `detail` true also `options`, `published`, `rows`, `default_row`, `threads`). `total`: all the components that match; `offset`; `hint`: how to ask for more, in words |

### The parts list

| Query | Fields | Result |
|---|---|---|
| `parts_list` | `properties` (a list of keys `Key` or `Set/Key`, [Properties](parameters.md#properties)); `view` (`list`, the default: every component; `structured`: as the assembly nests them; `parts`: the parts the design is made of; another is refused: `there is no view tree; ...`); `kind` (kinds, any case, `Sheet metal` read as `Sheet part`: only rows of these; every kind when empty or left out; a kind that is none is refused: `there is no kind Gadget; the kinds are Sheet part, ...`); `bom_structure` (structures, any case: only rows of these; every one when empty or left out; one that is none is refused: `there is no BOM Structure Ghost; the structures are Normal, ...`); `group_identical` (default false; true: equal measured parts combined); `welds` (true: the `welds` query's rows beside); `order` (true: each row's `order_parts`, [Order lists](#order-lists)); `equal_parts` (true: each row's `equal_parts`, below) | `rows`, one per component other than the root in the order they were made, each with `component`, `name`, `designation` (a library part's, else the name), `quantity` (how many times the design places it, through every occurrence of the components it is in), `linked`, `library`, `version`, `config`, `license`, `license_name` (the licence as the lists name it; both null for a component under the MitCad Part Library Licence, which asks nothing of the design), `authors`, `url`, `supplier`, `part_number`, `supplier_url`, `supplier_parts` and `supplier_parts_text`, `kind`, `bom_structure`, `owner` with `edit` (or `owners`), a component with options its `options` (as `library_parts`' gives them), a gear drive's parts `gear_drive`, and with `properties` each row's `properties` (the text of each key's value or null) and, while the digit group separator is on, `properties_plain`; then the purchased rows; `group_identical` as read; with `view` `structured` or `parts` the view's rows and `view`, `totals`; a filtered answer `kinds` and `bom_structures`; with `welds`, `welds` |

- **Rows.** Components with options count in one row by source, values
  (per-occurrence ones left out) and designation. Equal library parts
  inserted linked are one row in every view, whether one component placed
  several times or components of their own (a part that keeps its
  components and joints makes one at every insert): the same library,
  version, component, row and designation. An option or a typed value that
  the designation does not name, a joint's position and Modeled Threads
  leave them one row. A parameter that the row itself sets, with another
  value, makes a changed part with a row of its own, `modified from ISO 4017
  M5x20`, and the field `modified` ([Options of inserted
  components](parameters.md#options-of-inserted-components), "A changed
  dimension of the row"). A `Part number`, `Supplier` or `Description` of the
  component's own, another BOM Structure, material or cut length makes a
  row of its own. The parts that BUILD places keep a row each. The row is
  the first component's, with `owners` in place of `owner` and `edit`; what
  equal parts hold is combined the same way where a view lists it
  (`counted_as` in `core/model/src/document/bom_parts.rs`). A drawing's
  parts list and its balloons do the same. With `group_identical`
  equal measured parts are combined, components and bodies as [Read-only
  BOM grouping](drawing-annotations.md#bills-of-materials)
  and [Group identical parts in the Bill of Materials'
  views](drawing-annotations.md#bills-of-materials)
  say.
- **Equal parts whatever their numbers.** With `equal_parts` true, a row of
  a library part that the design has several equal components of has
  `equal_parts`: all of them, the row's own too, in the same order in each
  of their rows, each `{owner, part_number, edit}` (the number it is listed
  with, `""` for none; `edit` the `{set, key}` its Part number is set as,
  or null). They are equal as above, but a `Part number` of their own does
  not keep them apart, so a part inserted after its equal was numbered is
  found; what they hold is listed the same way, a body listed on its own
  too. A row without equals, or one that `group_identical` combined of
  other parts, has none. The application numbers a project's parts by it
  ([Part numbering](documents.md#part-numbering)). `equal_library_parts` in
  `core/model/src/document/bom_parts.rs`; test:
  `core/model-tests/links/src/library_numbers_7323_tests.rs`.
- **Suppliers.** `supplier`, `part_number` and `supplier_url` are a BUILD
  part's from its source and an inserted library part's as the library
  gave them ([Sources](build.md#sources)); a component's own Identity
  properties come first. `supplier_parts` are the row's suppliers'
  articles and `supplier_parts_text` their text (`Würth 0084 6 8 (8.8
  zinc-plated); …`, the parts lists' "Supplier part numbers" column)
  ([Library rows' standards,
  suppliers](#library-rows-standards-suppliers)).
- **Kind and BOM Structure.** Each row's `kind` (`Sheet part`, `Build
  profile`, `Library part`, `Imported`, `Solid`, `Mixed`, `Assembly`; a
  row of one body of a component of several says that body's kind) and
  `bom_structure` (`Normal`, `Purchased`, `Phantom`, `Reference`,
  `Inseparable`) are worked out as [Bill of Materials kinds and the Sheet
  Metal
  list](drawing-annotations.md#bills-of-materials)
  and [BOM Structure and the Bill of Materials'
  views](drawing-annotations.md#bills-of-materials)
  say.
- **Manufacturing Method.** Each row's `manufacturing_method` is how its
  component is made: `method` (`Milling`), `automatic` (true: worked out,
  not chosen) and `text` (`Milling (automatic)`); null where no method is
  worked out and for a purchased or reference component. As a column it is
  the key `Manufacturing Method`
  ([Properties](parameters.md#properties)).
- **Editing.** `owner` is the row's component's id (`C3`, shared by its
  occurrences) or, for a body listed on its own, the body's (`F7.b0`);
  `edit` gives `part_number`, `supplier` and, in `properties`, each
  column's key, each the `{set, key}` to `set_property` with that owner, or
  null for a value worked out or a library's alone; a row combining several
  owners has `owners` and no `edit` ([Bill of Materials
  editing](drawing-annotations.md#bills-of-materials)).
- **Properties.** The property values are filled in as everywhere else
  (the design's decimals and digit groups, computed `Mass`, `Area` and
  `Volume`: [Properties](parameters.md#properties)).
- **Views.** A view's rows are those of the list (the same fields and
  `properties` columns) for each component it lists, with `level` (1
  right below the design; deeper in the structured view), `item` (`2`,
  `2.1`; null for a Reference), `quantity` (how many its parent holds in
  the structured view, how many the whole design needs in the parts-only
  view; 0 for a Reference), `placed` (how many times it is placed there, a
  Reference's too), `bom_structure`, and `mass` (kg; null while a body has
  no material) and `volume` (mm³) of one: its own bodies and those of what
  it holds, References left out. The design's own bodies are rows of their
  own after its components. `totals`: `quantity` (the rows' quantities),
  `mass` and `volume` of the whole design, References left out. The
  parts-only view lists the hardware to buy for printable bearings too,
  each a numbered Purchased item.
- **Purchased rows** follow the components' rows: the purchased items of
  designs ([Purchased items of a design](#purchased-items-of-a-design)) and
  a printable bearing's balls ([Printable
  bearings](printing.md#printable-bearings)); `purchased` true.
- **Welds.** With `welds` the answer carries the rows of the `welds` query
  beside its own ([The `welds` query](solid-features.md#welds)).
- `mitcad-cli parts <file>` prints the parts list.

```json
[{"query": "parts_list", "properties": ["Kind"], "kind": ["Sheet part"]},
 {"query": "parts_list", "view": "parts", "group_identical": true}]
```

### Parts cut to length

A library component cut to length (its manifest's `build.length`,
`docs/libraries.md`) has its length as an option of its design's
configuration table (the parts library writes it so from 2.12.0 on). A
version without it (2.11.0 and older: a rod or profile with no table, a
timber board or steel tube with a closed table of sizes without the
length) is read with the length an option all the same, as the later
versions write it:

- The option is `build.length.parameter` (`L` when left out), when it is a
  user length parameter of the design that the table neither has as an
  option nor sets in its rows or other `parameters` (a rail's stock rows
  choose the length already). An open table, or none, takes it as one more
  option; a closed table of sizes as an open option (`open`) beside its
  rows.
- When the parameter has no limits of its own, `build.length.min` and
  `max` become its limits (a bare number is millimetres), so the chooser
  offers the part's shortest to longest; limits that would move the
  design's own length are left out.
- `library_show` (the component's `configurations` and `options`),
  `library_configure` (its options, the `designation` with the length:
  `Spindle TR8x1.5 L=360`), the `installed_libraries` resolver, the
  model's `library_part_configure`, and an inserted component's source
  (`LibrarySourceDef::state`: its derived part, the `configure` query of
  Edit Options, `component_has_options`, the parts list's designation)
  read it this way. A design with the option, a part not cut to length
  and the design file itself are unchanged.
- A library design with components cut to length is read the same way
  ([Options of a linked tree](#options-of-a-linked-tree)).

Code: `core/model/src/part_options.rs` (`CutLength`,
`with_cut_length_option`), `core/model/src/build/sources.rs`
(`LibrarySourceDef::state`), `core/vcs/src/library/api.rs`
(`lengthened_state`, `options_state`). Tests:
`core/model/src/part_options_cut_length_tests.rs`,
`core/vcs/src/tests/cut_length_4462.rs`.

### Library designs of several parts

A library component's design can be made of several parts that share
their options: a box and its lid, the two halves of an enclosure, the
jaws of a clamp. The manifest's component entry names them in `parts`
(`docs/libraries.md`, *Parts*): each part an `id`, a `name` and the
design's `bodies` that make it, by the names the design gives them, and
optionally `mounts`, the mount frames that are its own.

```json
{"cmd": "insert_component", "library": {"id": "test-cases", "url": "https://example.org/cases.git",
 "rev": "v1.0.0", "component": "case"}}
{"cmd": "insert_component", "library": {"id": "test-cases", "url": "https://example.org/cases.git",
 "rev": "v1.0.0", "component": "case", "part": "lid"}}
```

- **One component per part.** A linked `insert_component` of such a
  design makes a component of each part, or of the one `library.part`
  names (its id): Insert from Library offers every part or one part alone
  (app/COMMANDS.md, "A design of several parts"). Each component is made
  by a derived part of the one library source the design keeps, with the
  part's bodies only (`derived_part`'s `bodies`), the same row and the
  same options (the insert's `parameters`, none when left out). Each is
  named after the whole and the part (`Carry case Lid`); its designation
  likewise. A part the design does not have is refused with the parts it
  has; so is a `part` of a design without parts.
- **Mount frames.** Each part has its own: the frames its `mounts` names,
  then the frames on its bodies (a joint origin on a face, an edge, a
  vertex or a body of the part), and a frame on no part's body (a fixed
  plane, a datum) goes with the first part. A placement by a frame
  (`mount`) attaches the part that has the frame; the other parts go where
  the design has them beside it. `library_show` gives each part of a
  component (`components[].parts`) its own `frames` (the names, in the
  design's order), as the insert gives them to the part's component, read
  from the design as saved (a body only some options make is not counted);
  left out when the design cannot be read. Place Part offers a part
  inserted alone only these.
- **The answer** is the first part's (or the part placed by its frame),
  as for any insert, with `part` (its id) and `together`: each other part
  made, in the same form.
- **Options stay shared.** Each component records its part and the insert
  it came with (the component's `library.part`: `id`, `name` and
  `together`, the first part's component). `set_component_parameters` (Edit
  Options...) on any of them changes the options and the row of every part
  inserted with it, as one undo step; `update_library_parts` takes every
  part inserted with a changed one to the same version and row, each
  taking its bodies as that version's `parts` name them (a version without
  the part is refused). Parts inserted apart keep their own options.
- **Paste New of a part.** A linked component is copied as its bodies (a
  base feature) without its library record, so a copy of a part's
  occurrence joins no options group: Edit Options on the parts inserted
  together leaves it as it is, and it has no options of its own
  (`set_component_parameters` on it is refused). Copy and Paste
  (`copy_occurrence`) places the same component again, which stays in its
  group as every occurrence of it does.
- **Lists.** The parts list has a row of each part, and a 3MF file a mesh
  object of each, since each part is a component of its own; on the print
  bed with each part's occurrence sent whole (`whole`) an object of each,
  named after its occurrence (`Carry case Lid:1`). One part lists the
  source's own purchased items only.
- **Joined parts.** A joint of the design between two of its parts (a
  lid's hinge on the shell) joins the parts inserted together, a joint
  of the design they are inserted into, with its limits ([Joints of
  library parts with options and between
  parts](assemblies.md#joints-of-library-designs-with-options)).
- **Not for parts.** A copy (`"link": false`) takes the whole design in one
  component; a copy with `library.part` is refused. Convert to Features
  refuses a part of such a design: its design would make the other parts'
  bodies too. A body a part names that its design does not show in the
  options chosen is a warning on the part; when it shows none of the
  part's bodies, the part fails with that reason.

Code: `core/model/src/document/design_parts.rs`, the insert in
`component_options.rs` (`insert_library_read`, `insert_with_options`), the
derived part's `bodies` in `features/derived_part.rs`; the manifest's
`parts` in `core/vcs/src/library/parts.rs` (`part_frames`, `parts_json`),
its use in `library_show` (`core/vcs/src/library/api.rs`,
`component_json`); the browser's Part row in `app/files/LibraryDialogs.cpp`
(`LibraryBrowser::showParts`), the parts and frames read in
`app/library/MountFrames.cpp` (`designPartsOf`, `partMounts`). Tests:
`core/model-tests/links/src/design_parts_tests.rs` (mock kernel: a case of
two parts inserted as two components with their own frames, an option
changed on the lid reaching the shell and undone in one step, a second
case keeping its own options, the parts list's two rows, one part alone,
the refusals,
`a_paste_new_copy_of_a_part_is_in_no_options_group`),
`core/vcs/src/tests/library_parts.rs` (`library_add` with `parts`, the
round trip, `library check`'s errors and warnings, `library_show`'s
`parts` with their frames, a fetched case inserted through the resolver),
the unit test of `part_frames` in `parts.rs` (frames on the bodies, named
by a part, on a fixed plane, suppressed), the app.unit test `mount_frames`
(the parts read, a part's own frames), the ctest `cli.library-parts`
(`library add --part`, `library check`, the case fetched, inserted and
listed).

### Materials of inserted components

A component inserted with `insert_component`, from a library (`library`)
or a file (`path`), linked or as a copy, has the materials and
appearances its source design gives its bodies, so that its masses,
parts list and looks are those of the source:

- **What a body is made of** is what the source design makes it of: the
  body's own material there, else the default material of the nearest
  component up its path in the source, else the source's root's. Its
  appearance is the body's own there, else the appearance of the
  component whose default material it takes; without either it shows its
  material's look.
- **Built-in materials and library appearances** are taken by their ids.
  **A material of the source design's own** (made there, or brought from
  a material library, with its `reference`) is copied into the design
  once and found again for every further body and insert: the same
  material by its id, else one of the same name (a numbered copy's name,
  `Oak (2)`, counts) or of the same material library `reference`, the
  design's own or a built-in, **whose density and every property agree**
  (Young's modulus, Poisson's ratio, yield and tensile strength,
  elongation, the endurance limit, the thermal values, the stress–strain
  curve and the S-N curve, point by point; a value or curve not given
  agrees only with one not given). A material with print settings (a
  filament) is found by its id or name only, not by its `reference`: one
  made from the built-in PLA (`based_on`) keeps that one's reference and
  values, and comes with its own name and print settings. A material of
  the same name with another value is a material of its own: an S355J2 of
  355 MPa from a thin component and one of 295 MPa from a thick component
  are `S355J2` and `S355J2 (2)`, and each body keeps its own strength, whichever
  component came first. This holds for an insert, linked or as a copy,
  for an update of a link and for `replace_component`; a design saved
  before keeps the materials it has until a link of it takes a changed
  source. A copy brought in gets a free id and name (`oak_2`, `Oak (2)`)
  when the design has another material of that id or name. The source's
  own appearances come
  the same way (their images from where the source keeps them: a
  library's embedded, a file's by their absolute path); one whose image
  cannot be read is left out, and the body shows its material's look.
- **Linked:** each body of the base feature takes its source's material
  and appearance as its own (`material`, `appearance` in the `bodies`
  query), and its entry of the base feature's `bodies` records them.
  When the link is read again (`update_links`, `update_link`,
  `update_library_parts` with another version or row), a body whose
  material is still the one its source gave takes the source's new one;
  a material set on the inserted body by hand (`set_body_material`) or
  by a material binding (`set_body_material` with `expression`) stays.
  Appearances follow the same rule. The bodies of a component replaced by
  a link to its saved design (`save_component_as_design` with `replace`)
  record the material and appearance they have of their own as given by
  the file, and follow it alike. So do those made of the default material
  of a component inside the replaced one: that material, and the
  appearance chosen with it, become the linked body's. A link shown by its
  envelope keeps its bodies' materials as they are.
- **Ribs and spars:** the material that a [Wing
  Structure](solid-features.md#wing-structure-ribs-and-spars)
  gives a rib or a spar is that body's in every link of the design, plain,
  with its components or with options, and the body follows it by the same
  rules.
- **Grain directions** ([A body's grain
  direction](build.md#a-bodys-grain-direction)): a body with one of its own
  in the source design (`set_body_grain`) has it in the linked body too, in
  the linked body's coordinates: turned, once, as the design places the body
  where the linked component holds it turned, never moved. It is there after
  an insert of the whole design, of chosen parts, with its components, with
  options or from a library, and it runs the same way on the board however
  the component is moved or turned. The base body's entry records it
  (`grain`: `[x, y, z]`; a component linked with options in its link's
  `given`), and it follows the source by the rule of the appearances: a
  changed or cleared direction comes when the link is read again, while a
  direction set on the linked body by hand, or cleared there, stays. A body
  without one in the source has none here: its textures run along each
  face's longest side. A linked Build panel's own Grain is not brought.
- **Painted faces:** a face that shows another appearance than its body in
  the source design shows it in the linked body too, when the
  link is made and when it is read again, also in a design linked with its
  components: one of its own (`set_face_appearance`), that of a feature
  whose face it is (`set_feature_appearance`), or the look it keeps of the
  body it came from (`keep_appearances` of a Combine and other features).
  Each such face is found on the body's shape
  there; it is the linked face `<feature>:import(<n>)` at the
  same place among the body's faces (`n`: the body's first face plus that
  place). The appearance comes as a body's does, and the base body's entry
  records it (`face_appearances`: appearance ids by `n`, written as text,
  `{"2": "blue"}`). When the link is read again, a face whose appearance
  is still the one its source gave (or that has none where the source
  gave none) takes the new one, or loses it when the source's face shows
  its body's look again; a face painted on the linked body by hand
  (`set_face_appearance`) or bound to an expression keeps its own. The
  other faces show the body's appearance. A component linked with options
  (a derived part) brings them by the same rules: its part names each face
  of the source's bodies `<part>:part(<name>)` after the name the face has
  there, so each painted face found is the part's face
  `<part>:part(<name>)`; a square end's face of a part cut to length (its
  library's `build` names the length's parameter) is the part's end face
  `<part>:end_a` or `<part>:end_b`, as the part names it. The link's
  `given` records them per body (`faces`: appearance ids by the part's
  face name).
- **Filament materials of painted faces:** the filament material of a face
  (`filament_material` of `set_face_appearance`) comes with the face's
  appearance, as a definition brought in as a body's material is, and is
  recorded beside it (`face_materials` of the base body's entry, by `n`, or
  of the link's `given`, by the part's face name). When the link is read
  again it follows the source, unless the face has another appearance,
  another filament material, or none, set here. A design saved before takes
  these materials, and the looks of features and of Keep Appearances, when
  the linked file has next changed.
- **A reference wing** (`source_use` of a [Wing
  Structure](solid-features.md#wing-structure-ribs-and-spars)): a body that the source
  design counts only as a reference is one here too, so the wing and its
  structure are not both in the masses, parts lists, exports and prints. Its
  entry of the base feature's `bodies` has `"reference": true`, and the wing's
  and its structure's have the same `wing`, a text that tells the wings apart
  when their bodies are copied (`copy_bodies`); a component
  linked with options takes it from the source as its part evaluates it. It
  is read again with the link.
- **A copy** (`"link": false`) brings the materials and appearances with
  its bodies and components as every copy of a design does: a body's own
  material stays the body's, a component's default its copy's (the
  source's root's default the new component's). A material equal to one
  brought before is that one; another is a copy with an id and name of
  its own. A material the source has in a built-in's place (its own
  `steel`) comes as a copy too and leaves the built-in as it is here.
- **No material in the source:** a body whose source design names no
  material for it gets none of its own. It is made of the design's
  default material, named as the body's component's or the root's
  (`set_component_material`), and of no material where the design names
  none: no density and no mass, never a silent steel.
- **Linked with options** (`parameters`, [Options of inserted
  components](parameters.md#options-of-inserted-components)): the derived
  part's bodies take what the source design, in the part's row and
  values, gives them, by the same rules: when it is inserted, when its
  source is read again (`update_library_parts` with another version or
  row, `update_links` and `update_link` for a linked file that changed)
  and when `set_component_parameters` changes its row. To know which
  bodies the source shows, its design is evaluated once more then, unless
  it gives no body a material, an appearance or a grain direction. What it gave each body is
  recorded on the component's link (`given`); a body whose material or
  appearance was set by hand, or by a binding, keeps it. Changed values
  alone, given with `set_component_parameters` or by a parameter of this
  design that a value uses, read them again in the edit's undo step when
  the source then shows other bodies, when it binds a body's
  appearance or material, or a face's appearance, to an expression of its
  parameters (a library screw's Finish) or paints faces, or when a body of
  it has a grain direction and it places components, which a value may turn. A copy has the
  design's own parameters and takes no options (`"link": false` with
  `parameters` is refused); it brings its materials as every copy does.
- **A body that a value takes away or brings back** (a feature suppressed
  while `Seal == 'No'`): each body of the part keeps its number
  (`<part>.b<number>`) while the link lasts. The link records which body
  of the source each number is (`given`, by number: `body`, the
  occurrences it is placed through and its id there, `O1/F3.b0`). The
  number of a body that went stays unused, and a body the source shows for
  the first time takes the next number after every recorded one. So
  everything that names a body by its number means the same body of the
  source, whichever others it shows: its material, appearance, painted
  faces and other attributes, a name given to it here and the name's
  formula, a mass override, a feature that uses it (a Combine's tool), a
  selection set. What names a body that went waits for it and takes no
  other: a feature that uses it fails with `a body it uses is not in the
  linked component with the options it has now` until the source shows it
  again. A link saved before it recorded the bodies numbers them by their
  places, and records them at the next edit that recomputes. When another
  version of a library part, or a changed file, is a design made anew that
  has none of the recorded bodies, its bodies are numbered by their places
  again. A BUILD part, which has no link, numbers its bodies by their
  places. Tests:
  `core/model-tests/links/src/option_body_numbers_6305_tests.rs`,
  `core/model-tests/links/src/option_body_looks_6301_tests.rs`.
- **Linked in a row** (a library part with `config`, no `parameters`):
  the design is read with the row's values and its bindings settled, as
  a part with options is: a body's appearance or
  material bound to an option shows the row's (a screw's row of another
  finish), and a feature suppressed by a condition of an option follows
  the row (a pan head screw's other drives). The same when
  `update_library_parts` takes it to another row or version.
- **Links without the materials.** A link whose bodies did not take their
  materials (a link without `looks` in the design file) is read again on
  the design's next `update_links` (and `update_link`) even when its
  source is unchanged, once: its bodies take the source's materials and
  appearances (a design linked with options from the source the design
  keeps), a material set on a body by hand stays, and the line
  `<component> takes the materials of <file>` says so. A source that
  cannot be read, or whose materials cannot be taken, leaves the bodies as
  they are with a line saying why, and is tried again at the next update.
  A link shown by its envelope is not read for this. A link whose bodies
  did not take their grain directions (one without `grain` in the design
  file) takes them likewise, once, when its unchanged source gives any, with
  the line `<component> takes the grain directions of <file>`. Tests:
  `core/model-tests/links/src/linked_grain_7659_tests.rs`.
- **Manual masses.** A link takes the [mass
  overrides](construction-measure.md#mass-property-overrides) of its
  design with every changed file, and one saved before links kept them
  takes its unchanged source's once, with the line `<component> takes the
  manual mass properties of <file>`. Tests:
  `core/model-tests/links/src/linked_masses_8185_tests.rs`.

### Library rows' standards, suppliers

A library's manifest may name each configuration row's standards and the
suppliers' articles of it (the format is in
[docs/libraries.md](../../../../docs/libraries.md#standards-and-suppliers-of-rows)):
the component's `rows` (`{"M6x8": {"standards": ["DIN 912"],
"supplier_parts": [{"supplier", "part_number", "material", "finish",
"checked"}]}}`) and
the library's `suppliers` (`[{"id", "name", "url"}]`).
A library without them answers without these fields.

- **`library_show`**: each row of a component's `configurations.rows`
  has its `standards` and `supplier_parts` (each with `supplier_name`, the
  supplier's name from `suppliers`) when the manifest gives them; a
  component has `standards` (the standards its rows name, those of its
  `standard` first in that order, `non-standard` last) and `suppliers`
  (`[{"id", "name", "url"}]` with articles on its rows). The `manifest`
  has `suppliers` and `replaces`.
- **`library_configure`** takes `standard` (the Standard filter's: `DIN
  912`): the `designation` of a row that names it is `DIN 912 M6x10`;
  without it, or for a row without that standard, the row's first; a row
  tagged `non-standard` is `M6x6 (non-standard)`. The answer adds
  `rows` (each row's `name`, `select`, `standards`, `supplier_parts`),
  `standard` (the standard the combination's row is named by, or null)
  and `supplier_parts` (that row's).
- **`library_search`**: a component's `standards` and `suppliers` as
  above; `supplier` also finds a component whose rows a supplier sells
  (its id or name), `part_number` a supplier's article number. With
  `sources` (the enabled sources' URLs), a fetched clone that is no
  enabled source is left out when an enabled source has its repository
  under another id (the same URL, or the source's clone has its newest
  commit), and any fetched library when another fetched library's
  `replaces` names its id; `left_out` lists them (`id`, `url`,
  `reason`, `text`: `mitcad-fasteners left out: same repository as
  https://github.com/mitcad/parts.git`). Without `sources` every fetched
  library counts as a source.
- **`library_check`** refuses an article whose `supplier` is not one of
  the library's `suppliers`, a `checked` that is no date (`YYYY-MM-DD`),
  an article without a part number, a supplier without an id or a name,
  a row name the design's table lacks, and an article's `region` that is
  no region code.
- **`insert_component`** takes the library's `standard` (`{"id", "url",
  "rev", "component", "config", "standard": "DIN 912"}`): the part is
  named by it when its row has it. The component's `library` records
  `standard` (the standard it is named by) and `supplier_parts` (its
  row's articles, with the suppliers' names); `update_library_parts`
  keeps the standard where the new row has it. A part with options
  (inserted with `parameters`, or changed by `set_component_parameters`)
  records the standard and the articles of the row its values match; no
  articles when they match no row.
- **`parts_list`**: each row adds `supplier_parts` and
  `supplier_parts_text` ([The parts list](#the-parts-list)), a BUILD part's
  those of the row it is made in ([Sources](build.md#sources)); product links
  to the suppliers' shops are made from them ([Suppliers' shops and product
  links](#suppliers-shops-and-product-links)).

Tests: `core/vcs/src/tests/library_rows.rs` (the manifest read and
checked, `library_show`, `library_configure` with `standard`,
`library_search` by supplier, the clone of a source's repository left out),
`core/model-tests/links/src/library_tests.rs`
(`library_parts_follow_the_rows_standards_and_list_supplier_parts`),
`core/model-tests/links/src/insert_row_articles_6298_tests.rs` (the
articles of a part with options),
`core/model-tests/build-frames/src/row_articles_6303_tests.rs` (a BUILD
part's in the parts list) and
`core/model/src/library.rs` (the designation).

### The library parts a design uses

The part picker's **In this design** group (`app/COMMANDS.md`) lists the
library parts the open design already uses, with how many times each is
placed:

| Query | Fields | Result |
|---|---|---|
| `library_usage` | none | `parts`: one per library component, `{"library", "url", "component", "count", "rows"}` |

- `library` is the library's id and `component` the component's id in
  it, as `library_search` gives them; `url` is where the library was
  fetched from, without credentials.
- Both kinds of library parts count: BUILD's derived parts by their
  [source](build.md#sources) and components inserted from a library
  ([Library parts](#library-parts)), linked or copied.
- A component's versions and configuration rows are one entry: an M4x16
  and an M4x20 of the same screw count together in `count`.
- `rows` gives the same count per configuration row, so the part picker
  can show each size's own use count: `[{"config": "M4x16", "count": 35},
  {"config": "M4x20", "count": 2}]`, in the order the rows first appear in
  the parts list; a row the design does not use is not listed. It is each
  use's row as the part was placed (a BUILD part's `config`, an insert's
  `config`). A use placed without a row is in `count` only (it is the
  component's default row), so `count` is at least the sum of the rows'
  counts; `rows` is empty for a part without rows.
- `count` is the parts list's quantity summed: how many times the design
  places the part, through every occurrence of the components it is in.
  A part placed nowhere (its last occurrence deleted) is left out.
- The entries come in the order of the parts list (the order the
  components were made).

Tests: `core/model-tests/links/src/library_tests.rs`
(`the_library_usage_counts_each_library_component_once`),
`core/model-tests/build-timber/src/timber_tests.rs`
(`the_library_usage_counts_build_parts_per_row`).

### Rivet nuts

Blind rivet nuts for a thread in sheet metal and in tube walls: one table
in the model, read by the Hole, by the component library's generator and
by Mount Component's size choice for a wall.

- **The table** (`core/model-leaves/data/hole_sizes.json`, `rivet_nut`; code
  `core/model-leaves/src/features/hole_sizes/rivet_nut.rs`, re-exported from
  `features::hole_sizes`): open-end rivet nuts with a round body, M4, M5,
  M6, M8 and M10 (`rivet_nut_sizes`), each with its mounting hole
  (`hole`: 6, 7, 9, 11, 13 mm), its body (`body`), its flat and reduced
  head (`RivetNut::head`, `RivetNutHead::Flat`/`Reduced`: diameter and
  height) and its grip ranges (`grips`: the walls it holds, min to max,
  and the body's length under the head; M5 0.5-3 mm with 11.5 and 3-5.5
  mm with 14). No standard tabulates rivet nuts: the values are MitCad's
  own tabulation of what makers' catalogues commonly publish (the
  section's `about`). A size the table lacks is refused: `no rivet nut for
  the screw size M3: the sizes are M4, M5, M6, M8, M10`.
- **The `hole_sizes` query**: a metric size with a rivet nut has
  `rivet_nut` `{"hole", "body", "flat_head": {"diameter", "height"},
  "reduced_head": {…}, "grips": [{"name": "0.5-3", "min", "max",
  "length"}]}`; `standards.rivet_nut` names the table.
- **A hole's `rivet_nut`** `{"size": "M5"}` (the Hole's definition):
  names the rivet nut size its `diameter` came from; the hole is cut at
  its own `diameter` and `extent`. A simple hole with no `thread`,
  `clearance`, `press_fit` or `insert`: `a rivet nut's hole has no thread,
  clearance size, press fit or insert: leave out `rivet_nut` or those`,
  `a rivet nut's hole is a simple hole: no counterbore, countersink,
  counterdrill or nut pocket`. Holes without it write none.
- **The grip for a wall** (`RivetNut::grip_for(wall)`): the shortest grip
  whose range holds the wall, within 0.01 mm
  (`RIVET_NUT_GRIP_TOLERANCE`), so a 40x40x2 tube's 2 mm wall takes M5's
  0.5-3 grip; a wall outside every grip is refused in words: `the wall is
  too thick for a rivet nut M5: it is 8 mm thick, and the rivet nut grips
  walls 0.5 to 5.5 mm thick; choose another size or a drilled or tapped
  hole`. `RivetNut::row(grip, material)` names the library row (`M5 0.5-3
  Steel`, `RivetNutMaterial::Steel`/`Aluminum`),
  `RivetNutHead::component` its component (`rivet-nut-flat`,
  `rivet-nut-reduced`) and `RivetNut::screw_reach(head, grip)` how far a
  screw reaches from the head's top to the nut's open end (M5 flat, 0.5-3:
  12.5 mm), the length a screw needs beyond the component it holds.
- **The library parts** (`tools/libraries/make-fastener-library.py`,
  `rivet_nut_items`): the components `rivet-nut-flat` and
  `rivet-nut-reduced` in MitCad's component library, rows per size, grip
  and material from the same table, mount frames `seat` (shaft) and
  `screw` (hole); [docs/libraries.md](../../../../docs/libraries.md),
  "MitCad's component library".

Mount Component's Rivet nut hole kind for tube profiles is built on this
(the grip check, the hole, the library row and the screw's reach):
[Hole kinds and hardware](#hole-kinds-and-hardware).

Tests: `features::hole_sizes::rivet_nut::tests` (the table, the grip for a
wall and its refusals, the names),
`core/model-tests/features-holes/src/rivet_nut_hole_tests.rs` (the query,
a rivet nut hole and its refusals, the 2 mm tube wall), the generator's
rows in `tools/cli/fastener-tables-test.py` (`check_rivet_nuts`), the
library made, checked and a rivet nut M5 and its screw seated in a 2 mm
sheet in `tools/cli/library-every-size-test.cmake`.

### Library commands

Commands of the cache of libraries, not of a document: the bridge's
`library_command(json, control)` (a fetch reports its progress to the
`SyncControl` and stops when it is cancelled) and `describe_library` (the
answer as text); `mitcad-cli library`. A fetch's failure is an answer
with `error` (`class`, `message`, `detail`, as the remote commands') and
`log`; other failures are errors.

| Command | Fields | Result |
|---|---|---|
| `library_fetch` | `url` (https, ssh, a file:// URL or a folder; never with credentials), `use_git` (default false: every address through the installed git program; off, https:// and http:// are fetched without git, folders and file:// with git, and an SSH address is `unsupported`, "needs the installed git program") | `kind` (`library`, `tutorials`), `id`, `name`, `url`, `dir`, `cloned`, `head`, `versions`, `problems` (`errors`, `warnings`), `transport` (`built_in` or `git`), `error`, `log`: a bare clone into the cache (as `git clone --bare` makes it), or new branches and tags fetched into it; a repository that is neither a library nor a tutorials repository, or larger than 500 MB, is refused and leaves nothing (a git community index, `mitcad-index.json`, is refused as `not_a_project`: MitCad Cloud's Community library takes its place). An update that would make the clone larger than 500 MB is `too_large` and is not taken: its references (fetched to `refs/incoming/` first) and new object files are removed, the versions fetched before stay |
| `library_list` | | `root`, `libraries`: `dir`, `url`, `kind`, `versions`, `removed`, and a library's `id`, `name`, `description`, `license`, `access` (its newest version's, [Libraries for subscribers](#libraries-for-subscribers)), `authors`, `components` (count), `problems`; a clone that is no library or tutorials repository (an old community index's) has `kind` `unknown` |
| `library_show` | `url` or `id`, `rev` (default: the newest version), `component` (optional, an id: `components` has only that one and only its design is read; none for an id the version does not have, so that `""` asks for the library and its versions alone, for which no design is read), `manifest_components` (default true; false leaves the list `components` out of `manifest`), `read_designs` (default true; false reads no design: a component whose design is neither kept nor in the index comes as `library_search` gives it) | `dir`, `url`, `rev`, `labels`, `time` (when that version was committed, in seconds, as each of `versions` has it; also for a commit without a tag, which `versions` does not list), `versions`; a library's `access` (that version's, [Libraries for subscribers](#libraries-for-subscribers)), `manifest`, `problems` and `components` (`id`, `name`, `path`, `category` (its home category), `categories` (every one, the home first), `groups` (per category `{"category", "path", "order"}`: the group's names from the top and each name's place in the manifest's list, [Groups](../../../../docs/libraries.md#groups); of a library got from MitCad Cloud the curated groups, each `order` 100000, by the placement kept beside its clone, a category it lacks as the manifest has it, while `category` and `categories` stay the manifest's), `standard`, `description`, `keywords`, `license`, `license_note`, `preview`, `designation`, `supplier`, `part_number`, `supplier_url`, `build` (as the manifest has it, or null), `mounts` (likewise), `parts` (a design of several parts: each part with its `frames`), `non_printable`, `threads` and `modeled_threads` ([Modeled Threads of a library component](#modeled-threads-of-a-library-component)), `flow` ([Flow data of components](#flow-data-of-components)), `configurations`: `selectors`, `selector_values`, `default`, `rows` with `name`, `select` and, when the row has them, its own `part_number`, `supplier_url` and `designation`) |
| `library_search` | `text` (words that must all match, [Searching components](#searching-components)), `correct` (default true: a word that no component has is taken for the nearest known one), `language` (an interface language's code: the words may be of it too; left out: English only), `role` and `system` (BUILD parts only, [BUILD parts](../../../../docs/libraries.md#build-components): the role, and the slot system as `{"type", "slot", "grid"}` or text `B/8/30`, a series left out matching any; a linear part's `kind` and `size`), `supplier` (the same, without case), `part_number` (the component's or a row's own, without case), `licenses` (SPDX ids an item may have; left out: any), `unlicensed` (default false: items without a licence are hidden), `category` (any of a component's categories), `libraries` (ids or URLs), `sources`, `read_designs` (default true; false: `supplier` and `part_number` are answered from the indexes and the designs already kept, and no design is read) | `components` (of fetched libraries at their newest versions: as `library_show`'s with `library`, `library_name`, `url`, `rev`, `version`, `authors`), `hidden` (left out for their licence), `left_out`, `clones`; with `text` the best match first, and the fields of [Searching components](#searching-components); with `read_designs` false `designs_unread`: true when a design that was not read could change the answer |
| `library_preview` | `url` or `id`, `rev`, `component` (or a [connection](build.md#connections)'s id), `config` (a row: its own preview when it has one, `row_previews`); or `pictures`, a list of `{"component", "config"}` of that version, read with one opening of the repository | `png` (base64) or null; for `pictures` the list `pictures` in the same order, each with its `component`, `config` and `png` (null also for one that cannot be read) |
| `library_diff` | `id`, `url`, `from`, `to`, `parts` ([{`component`, `config`}]) | `from`, `to` (commits), `from_labels`, `to_labels`, `library` (licence and version changes), `parts`: `changed`, `missing` (the component or row is not in `to`), `lines` (the row's value changes), `text`, `design` (the comparison of the design without its table) |
| `library_check` | `dir` (a library folder) | `id`, `components`, `ok`, `errors`, `warnings`: the manifest, the files it names (there, no symbolic links, designs that open and link no other files, PNG previews of at most 512 KB), a licence file; for BUILD parts the block's rules ([BUILD parts](../../../../docs/libraries.md#build-components)), the design's parameters and `mount:<name>` joint origins, a profile's layout, and library references that resolve (in the folder, else in the fetched libraries; one not fetched is a warning); a component's `mounts` against its rules and the design's mount frames ([Mount frames](../../../../docs/libraries.md#mount-frames)), with their `diameter`, `system`, `systems` and `system_options`; its `parts`; the rows' standards and suppliers; an index that does not match the designs ([The index of a library](#the-index-of-a-library)); the designs' [flow data](#flow-data-of-components) in every row, with `drops`, the drop of each of their paths at 1 m/s in words |
| `library_init` | `dir`, `id`, `name`, `description`, `license`, `authors`, `homepage` | `dir`, `id`, `written`: the manifest, a `LICENSE` note naming the licence, a README, and a MitCad project with a git repository (no version yet) |
| `library_add` | `dir`, `text` (a single-file design), `id`, `name`, `place` (a path of group names, the group picker's: the category that has it, else a new one made for it; comes before `category`), `category` (an id, or a list of them, the first its home; `categories` adds more), `category_name` and `category_parent` (a new home category's name, which may be a path, `Wood/Boards`, and its parent's id; the other new categories are named by their ids), `standard`, `description`, `keywords`, `license`, `designation`, `preview` (a PNG, base64), `path` (default `<category>/<id>.mitcad`), `supplier`, `part_number`, `supplier_url`, `build` (left out: those of the component it replaces), `mounts` (left out: the design's mount frames for a part without `build`, [Mount frames](#mount-frames)), `parts` | `component`, `written`, `errors`, `warnings` (a check of the folder); a component of the same id is replaced |
| `licenses` | | `licenses`: the licences MitCad knows, each with its `id` (SPDX), `name` for people, `note` for users and `offered`: true for those it accepts for shared libraries, false for the MitCad Part Library Licence (last, with the `url` of its text), which only MitCad's own libraries have ([Libraries for subscribers](#libraries-for-subscribers)) |
| `library_build_candidates` | `junction` (one of the `build_junctions` query's: `kind`, `systems` of its profiles, `space`), or `role` with `system` (for Profile, Panel and Linear Component pickers; a part made for no system fits any) with a linear part's `kind` and `size` (a carriage for a rail's size; a part without a size fits any), `text`, `language` (as `library_search`), `libraries`, `licenses`, `unlicensed`, `sources` | `components` (as `library_search`'s, with `build`, `supplier`, `part_number`, `supplier_url`, and its `configurations` as `library_show` gives them, each row with `preview: true` when it has a picture of its own: every row a part of the pickers) that fit, best first: a connector's `junctions`, `systems` and `space` against the junction's ([BUILD](build.md#build-profile-assemblies)); `refused` (those that nearly fit, one thing wrong: each `{"id", "name", "library", "reason"}`; MitCad's Connection and Connector pickers list only those with `needs_mitcad` of them), for a junction `connections` and `refused_connections` (the libraries' [connections](build.md#connections), alike), `hidden`, `clones`, `unread` (the clones that could not be read, which hide nothing of the others: each `{"url", "dir", "reason"}`, `url` empty when not even that is known, with `needs_mitcad` when the manifest is written for a newer MitCad). A connector fits more closely when it names the profiles' series and goes on one junction kind only; a connector with an `envelope` needs that room in the junction's inner corner |

`mitcad-cli library fetch|list|show|search|candidates|diff|init|add|index|check`
and `mitcad-cli parts <file>` (the parts list); inserting and updating
parts are the commands above in a script (`run --open --save`). The
parts library (`mitcad-parts`, the fastener library `mitcad-fasteners`
up to 1.0.0) is made by `tools/libraries/make-parts-library.py`, which
runs `tools/libraries/make-fastener-library.py` and
`tools/libraries/make-profile-library.py`.

Tests: `core/model-tests/links/src/library_tests.rs` (tables, parts with a resolver
in memory: versions kept, explicit updates, copies, the parts list),
`core/model-base/src/configurations.rs`, `core/vcs/src/tests/library_https.rs`
(a library fetched and updated over http:// from a test server without a
git program, plain errors, SSH refused, `use_git`),
`core/vcs/src/remote/https.rs` (routing, error classes, progress),
`core/vcs/src/tests/library.rs`
(libraries made, tagged and fetched from folders and file:// URLs,
versions, the resolver, comparisons, checks, a community index refused, parts recorded
under a library's old id and address; skipped without git), ctest `cli.library` (`tools/cli/library-test.cmake`: the generator,
fetch, insert, parts list, diff, update; needs git and Python), ctest
`cli.library_every_size` (`tools/cli/library-every-size-test.cmake`: every
fastener size M1.6 to M24 with the smallest and largest rows inserted),
ctest `cli.fastener-tables` (`tools/cli/fastener-tables-test.py`: the
fastener generator's tables and rows),
`core/vcs/src/tests/library_build.rs` (BUILD parts: the manifest's fields,
the checks, the BUILD search and `library_build_candidates`), ctest
`cli.profile-library` (`tools/cli/profile-library-test.cmake`: the
BUILD parts' generator on sections made in the test, its frames,
fetch, search and candidates; needs git and Python) and
`tools/ui-library-test.sh`.

### Removed sources and shared clones

The forms of one repository's URL have one key (`repository_key`,
`core/vcs/src/library/sources.rs`: without user information, the scheme of
a network address (`https://`, `http://`, `ssh://`, `user@host:path`) or
`file://`, a host's leading `www.`, trailing slashes and `.git`; `/` for a
backslash; in lower case), so `https://www.github.com/mitcad/parts.git`
and `https://github.com/mitcad/parts.git` are one repository.

| Command | Fields | Result |
|---|---|---|
| `library_remove` | `url` (a source removed from the application's list), `sources` (the sources still listed, any form), `removed` (default true; false when the source is added again) | `url`, `repository` (its key), `removed`, `changed` (the clones' folders whose mark changed). Marks the clones of that repository (`mitcad-source-removed` in the clone), in every folder of the cache, unless one of `sources` names the repository; with `removed: false` takes the mark off |

- `library_search` and `library_build_candidates` read one clone per
  repository and leave marked clones out; their answers have `clones`:
  `read` (`dir`, `url`) and `left_out` (`dir`, `url`, `reason`: `its
  source was removed` or `same repository as <url>`, `text`). Of two
  clones of one repository (one clone per form of the URL, as an older
  MitCad made them) they read the one whose URL is one of the command's
  `sources` as written, else the one with the newer newest version, else
  the first.
- `library_fetch` of another form of a repository already cloned updates
  that clone (`dir` is its folder; the `log` says so), and a fetch takes
  a clone's mark off.
- `library_list` gives each clone's `removed`; `library_show`,
  `library_preview`, `library_diff`, `library_configure` and the
  resolver read marked clones too, so designs keep their parts.
  `library_show`'s `url` finds a clone fetched under another form of it.

Tests: `core/vcs/src/tests/library_build.rs`
(`url_forms_of_one_repository_have_one_key`,
`a_source_removed_and_added_again_lists_each_component_once`).

### Suppliers' shops and product links

The libraries store their suppliers' part numbers without addresses. The
product links are made from MitCad's own list of the suppliers' shops by
region (`mitcad_model::supplier_shops`;
[docs/libraries.md](../../../../docs/libraries.md#shops-and-product-links)):
per supplier id (the libraries' `suppliers[].id`) how its canonical part
number is written in its shops' addresses (`part_number`:
`group_widths`, each group but the last filled with spaces to that
width, and the `separator` between the groups) and its shops, at most
one per region (an ISO 3166-1 alpha-2 code), each with a
`product_url` pattern whose `{part_number}` is the part number in that
form, percent-encoded. Two library commands, which need no library:

| Command | Fields | Result |
|---|---|---|
| `supplier_shops` | `locale` (optional: the system's, `fi_FI`, or a territory code), `region` and `shops` (optional: the region and the supplier ids chosen in Preferences) | `chosen` (with `region`: those of `shops` that have a shop in it, in the list's order, then those that are [the user's own suppliers](#my-part-numbers): the Supplier filters' default), `regions` (`[{"id": "FI", "name": "Finland"}, {"id": "US", "name": "United States"}]`: the regions some shop sells in, by name), `suppliers` (`[{"id", "name", "url", "part_number": {"group_widths", "separator"}, "numbers_are_packs", "shops": [{"region", "name", "url", "product_url"}], "upload_forms"}]`; `numbers_are_packs`: whether its part number means a pack and not a piece; it and the forms: [Order lists](#order-lists)), `default_region` (the locale's territory when a shop sells there, else empty) |
| `supplier_links` | `region`, and `parts` (articles as `supplier_parts` has them) or `rows` (rows with `supplier_parts`, as `parts_list` gives them) or both | `region`; `parts` as given, each article with a link in the region adding `product_url` (`https://eshop.wurth.fi/product/00846%20%208.sku/fi/FI/EUR/` for Würth `0084 6 8`) and `shop` (the shop's name); `rows` as given, their `supplier_parts` likewise and each row's `product_urls` (its articles' links, each once) |

An article has no link without a region, for a supplier the list lacks
or one without a shop in the region, and when its own `region` (an
article's field, only where a supplier's part numbers differ by country)
is another; `library_check` refuses an article's `region` that is no
region code. Nothing is stored: a design keeps the part numbers only.

Tests: `core/model-leaves/src/supplier_shops.rs` (the part number's form, the
patterns, the regions and the defaults, the list well formed) and
`core/vcs/src/tests/library_rows.rs`
(`supplier_shops_and_links_follow_the_region`).

## Library Manager and the Community library

A library of one's own (a folder with `mitcad-library.json`, made and
filled by `library_init` and `library_add`) put together in the Library
Manager and sent to the Community library of MitCad Cloud as a whole new
version, reviewed before it is public (app/COMMANDS.md "Library
Manager"). The library is the unit sent, not a design. Tree placement
lives in the library's manifest (`categories` and each component's
`category`); in MitCad Cloud the manifest is the publisher's proposal and
the service keeps the curated placement.

**Library commands** (`library_command`, `core/vcs`,
`mitcad_vcs::library::edit`; local, no network; `library_add`'s `place`
is in [Library commands](#library-commands)). Places are paths of group
names (`Fasteners/Screws`, docs/libraries.md "Groups"): a place is the
category whose path it is (names compared trimmed and in any case), else a
new category named by the path, its id made from the names
(`fasteners-screws`, unique in the library).

| Command | Fields | Answer |
|---|---|---|
| `library_manifest` | `dir` (the library's folder) | the library for people: `dir`, `id`, `name`, `description`, `license`, `homepage`, `authors`, `sources`, `library_version`; `categories` (each `id`, `name`, `parent`, `path`); `components` (each `id`, `path`, `name`, `description`, `standard`, `keywords`, `license` ("" the library's), `categories` (ids, the home first), `places` (their paths), `preview` (the picture's absolute path, "" none), `rows` (the configuration table's rows' names)); `check` (`library check`'s `ok`, `errors`, `warnings`); `missing`: what the Community library still needs, in words (a name, a license, a version such as 1.0.0, an https homepage when there is one, at most 20 authors, a component, each with a name and a place; a component named by its name) |
| `library_edit` | `dir`; `library` (optional: any of `name`, `description`, `license` ("" none), `homepage`, `library_version`, `authors`, `sources`); `components` (optional: each `id` with any of `name`, `description`, `standard`, `license` ("" the library's), `keywords`, `places` (paths, the first the home)) | as `library_manifest`, after the manifest is written. Fields left out stay; a component the library lacks, or a manifest that would not be valid, is refused in words and nothing is written |
| `library_placement_apply` | `dir`, `placement` (entries with the manifest's `category` id and the Community `group`, its path or an object with `path`) | as `library_manifest`, with `changed` (each `category`, `from`, `to`): each category whose place differs becomes its group's path (a path name without a parent), its subgroups following; categories the placement does not name stay |

**MitCad Cloud commands** (`cloud_command`, `core/cloud`,
`mitcad_cloud::libraries`; the answer rules of "MitCad Cloud"
([MitCad Cloud](documents.md#mitcad-cloud)); the service's endpoints are the tag
`libraries` of the service's OpenAPI document). The tree, the catalog, a
library's page and its placement are public (with the account's token
when signed in with one, which lets the publisher see versions in
review); sending a version needs an account (`signed_out` before anything
is sent).

| Command | Fields | Answer |
|---|---|---|
| `community_groups` | `service`, `q` (optional, at most 100 characters) | `items`: the curated Community tree (each `id`, `parent_id`, `name`, `path`, `depth`, `synonyms`, `former_paths`: the paths it had before the curators moved it, left out by an older service, `components`: how many listed components it and its subgroups have, those for Pro and Enterprise subscribers counted while they are shown to this caller), sorted by path; with `q` only the groups whose name or synonyms hold it, any case; `subscriber_libraries_shown`: whether the application shows this caller MitCad's Pro and Enterprise libraries, false when MitCad Cloud does not say it ([Libraries for subscribers](#libraries-for-subscribers)) |
| `library_components` | `service`, `q`, `category` (a group's id or path, any case; its subgroups' components too; one that names no group finds nothing), `library`, `subscriber` (true: MitCad's libraries for Pro and Enterprise subscribers too, [Libraries for subscribers](#libraries-for-subscribers); left out: the open ones only), `cursor`, `limit` (1 to 48, default 24), all optional | the service's `ComponentPage`: `items` (each `library` (`key`, `name`, `official`, `version`, `access`), `key`, `name`, `standard`, `category` (the manifest's home path), `group` (its curated home group, null until placed), `licence`, `tags`, `rows`, `verified`, `preview_url` when the version has a preview picture, …), `next_cursor` (null on the last page; else the `cursor` of the next one, with the other fields as they were. A page may come empty, and MitCad Cloud ends a listing after 480 components: a `category` or `library` lists further) |
| `library_info` | `service`, `library` (its id), `cache` (optional: the library cache's folder, [Libraries for a newer MitCad](#libraries-for-a-newer-mitcad)) | `library` (the service's `Library`, its `versions` newest first with their review `state`, `access`, `licence` and `can_fetch`: whether this account may download it now, null when not known), `review` (the newest version sent: `version`, `state` `in_review`, `approved` or `rejected`, `reason` the curator's words, `rejected` the components a rejection names with their `reason`), `approved` (the newest approved version, "" none), `offered` (the version that this MitCad would get) and `needs_mitcad`, `newer_needs_mitcad` and `notes` ([Libraries for a newer MitCad](#libraries-for-a-newer-mitcad)). `not_found` for a library nobody may see yet |
| `my_libraries` | `service` | the service's `MyLibraryList`: the account's libraries with `version` (approved), `newest_version`, `newest_state`, `newest_reason` |
| `library_placement` | `service`, `library`, `cache` (optional: the library cache's folder) | `library`, `version`, `items` (each `category`, `path`, `group` (`id`, `name`, `path`), `version`, `updated_at`): where the curators put the library's categories; empty for a library never approved. With `cache` it is also kept beside the library's clone there, when the library is there, for the `groups` of `library_show`, `library_search` and `library_build_candidates`, also offline; `changed`: whether it differs from the one kept before. A failed reading, or an answer without a `version`, leaves the one kept |
| `library_changes` | `service`, `dir` | against the last approved version: `added`, `removed`, `changed` (component ids; changed: its manifest entry or a file of its own), `connections` (the library's ready connections of slot profiles: `added`, `removed`, `changed`, each a list of `id` and `name`; changed: its manifest entry or its picture), `fields` (`name`, `description`, `licence`, `homepage`, `authors`), `base_version` ("" none); `missing` (as `library_manifest`'s, and a version sent before); `version`, `library`, `review` (as `library_info`'s, null for a library not sent), `published` |
| `library_submit` | `service`, `dir`, `stage` (the folder of the library's MitCad Cloud project on this computer), `notes` (optional, at most 4000 characters), `parent_id` (optional: a space root or folder for a new project; default the personal space), `views` (optional: the components' 3D views, each `component`, the absolute path of its `file`, a binary glTF file, or the `error` that left it out, in words, and `key`, `library_views`'s), `make_views` (`mitcad-cli cloud command` only: true makes the views that are needed and are not in `views`; elsewhere `invalid`) | `library` (the service's `Library`), `review` (the version sent, `in_review`), `project_id`, `root`, `queued`, `uploaded`, `views` (`sent`, `uploaded`: how many the service did not have, `without`: each `component`, `name` and the `reason` in words), `tables` (`sent`, `without` likewise); [What is sent of each component](#what-is-sent-of-each-component). The library's files (the manifest, its LICENSE, each component's design and previews, each connection's preview, a B-rep store when it has one) are copied into the working copy `stage` (made the first time: a public project named and licensed as the library), uploaded, and the project's files sent as a version (`POST /projects/{id}/library-versions`). Refused before anything is sent: `invalid` with the first of `missing` (all in `detail.missing`); by the service in its own words: the library check, a version sent before, an id another project publishes |
| `library_views` | `service`, `dir`, `stage` (as `library_submit`'s) | what to make before `library_submit`: `needed` (each `component`, `name`, `design`, the absolute path of its design, and `key`, which stands for the design as it is), `kept` (how many views the service has already), `max_bytes` (the largest view it takes, 8000000). Components of one design are named once. Refused as `library_submit` is before anything is sent |
| `community_library_fetch` | `service`, `library`, `version` (optional, default the newest that this MitCad can use, [Libraries for a newer MitCad](#libraries-for-a-newer-mitcad)), `cache` (the library cache's folder) | `library`, `name`, `licence`, `version`, `access`, `url` (`<service>/libraries/<id>`), `rev` (the version's commit), `tag` (`v<version>`), `files`, `cached`, `placed` (whether the library's placement was read and kept with it, as `library_placement` with `cache` keeps it): the version's snapshot and its blobs fetched and kept as a commit of the cache's clone of `url` (`LibraryCache::keep_snapshot`: no parent, a fixed author, the version's time, so the same commit on every computer), so `insert_component` with `library` `{id, url, rev, component}` reads it as any library component. A version whose tag the cache already has is answered from the cache without downloading a file (`cached` true; `LibraryCache::kept_snapshot`); without `version` the library's page is asked for its current version first. One fetch of a library at a time: a second one waits and finds the version kept; a cancelled one keeps nothing. Refused with `subscription_required` before any file is downloaded when the version needs a subscription the account does not have ([Libraries for subscribers](#libraries-for-subscribers)) |

#### What is sent of each component

With a version, `library_submit` sends two things of each component that
the service cannot read in its design (`components` of the service's
`LibraryVersionCreate`), for its page on MitCad Cloud:

- **The table of sizes** (`configuration`): the options, the columns, the
  default row and the rows with the values as Insert from Library shows
  them, in their units and with formulas computed. It is read from the
  design at each submit; the caller gives nothing. A component of one size,
  or whose options are chosen freely with no rows, has none. A table that is
  larger than the service takes (16 options, 64 columns, names of 60
  characters, values of 200) is left out and named in `tables.without`.
- **The 3D view** (`viewer`): the component as Insert from Library places it
  by default, in its default size, with its appearances and only the bodies
  shown, as a binary glTF file of at most `max_bytes`; a larger one is made
  with a coarser mesh. The geometry is not computed by MitCad Cloud's client,
  so the caller makes the views: the application's dialogs do, and
  `mitcad-cli cloud command` with `make_views`. Any other caller asks
  `library_views` and gives the files in `views`, each with its `key`: a view
  whose design changed meanwhile is then left out.

A view is made again only when its design, or a design it links, has
changed since the library was last sent, or when the service no longer has
it. The views sent are recorded in `stage`
(`.mitcad/local/library-views.json`). A component without a view does not
stop the library: it is sent without it and named in `views.without`. The
library's access level changes nothing here.

```
mitcad-cli cloud command '[{"cmd": "resume", "service": "https://…", "refresh_token": "…"},
  {"cmd": "library_submit", "service": "https://…", "dir": "/…/my-parts",
   "stage": "/…/my-parts-project", "make_views": true}]'
```

The stand-in (`fake`, `cloud test-server --scenario libraries`): the
seeded world with the curated tree Fasteners (synonym hardware),
Fasteners/Screws (bolts), Fasteners/Nuts, Bearings and Brackets (angles,
mounts), and Ben Example's approved library `example-bolts` 1.0.0 with the
Hex bolt in Fasteners/Screws (the scenario `library-versions`: the same
library approved at 1.0.0 and at the newer, current 1.1.0, the Hex bolt's
design a block that can be placed). A catalog card names its component's
preview picture (`preview_url`,
`/api/v1/libraries/{id}/components/{component}/preview`, served as PNG
without a sign-in, as the service does) when the version has one; the Hex
bolt has one. Its `ETag` is the picture's hash and a request with
`If-None-Match` naming it gets `304`; `/fake/library-previews` (`library`)
renders the current version's pictures again without a new version, and
with `too_many` has every picture refused with `429` and that many seconds
of `Retry-After` (0: no more); `/fake/state` counts the pictures asked for
with an account's sign-in and without one (`preview_reads`: `signed_in`,
`without`). A version sent is in review: the catalog and others do not see it, its
publisher does. Its control `/fake/library-review` is the curator
(`library`, `version`, `decision` `approve` or `reject`, `reason`,
`components`, `groups`: a manifest path → the group it goes to, else the
group of the same path, made when missing), which also puts a
`library_review` entry in the publisher's activity; `/fake/libraries`
lists the libraries' versions and states, of each version's `components`
the `configuration` and the size of the `viewer` sent with it (null: none),
and the tree. The stand-in checks both as the service does and gives them
back on the component's page (`configuration`, `sizes`, `viewer_url`);
`/fake/library-group-move` (`from`, `to`, paths) moves a group of the tree
with its subgroups, the placements following, and with `former_paths` false
the groups' answer leaves that field out; `/fake/library-add`
(`manifest`, `design`) adds a library of Ben Example approved at once, each
component's design the one given.

## A draft's picture in Browse Components

A `community_projects` item (Browse Components' MitCad Cloud tab,
[Drafts and Insert from Community](documents.md#drafts-and-insert-from-community)) whose `thumbnail_url` is not its
publication's file (a draft has no publication) but its project's own
picture, the preview MitCad writes with each save
(`…/projects/<id>/preview?v=…`) or a picture of its page
(`…/projects/<id>/pictures/<picture>`), gives `thumbnail_picture`:
`{"project", "picture" ("" the preview), "version" (the preview's `v`, ""
none)}`; `null` otherwise (and always beside a `thumbnail_ord`). The
command `project_picture` (`service`, `project`, `picture` optional,
`version` optional, `path`) writes that picture's 4:3 thumbnail (the
service's `size=thumb`) to `path` whole, as `publication_file` writes a
publication's, and answers `path` and `size`; nothing is written on a
failure (`not_found` when the project has no such picture). Code:
`core/cloud/src/community.rs` (`project_picture`,
`project_picture_file`). Tests: `cargo test -p mitcad-cloud`
(`community::tests`, `tests/community.rs`: `drafts_only_when_asked`).

## Library textures

Each library appearance whose surface shows names a CC0 texture set on
the internet: every wood, plywood and panel, every metal, the black
plastic and the rubber. The sets are photographed or scanned ones of Poly
Haven and, where Poly Haven has none, ambientCG; the one list of them,
with each set's page, size and licence, is
`core/model-base/src/appearance/online_textures.rs`, shown in the user
guide's table "The library's textures" (a test keeps both alike). The
model never uses the network: the application fetches a set when its look
becomes used in the design and embeds it with `embed_library_texture`.

```json
{"query": "appearances"}
{"cmd": "embed_library_texture", "appearance": "wood_walnut", "texture": {"path": "walnut_veneer_diff_2k.jpg", "data": "<base64>", "size": [1800, 1800], "rotation": 1.5708, "projection": "grain", "normal": {"path": "walnut_veneer_nor_gl_2k.jpg", "data": "<base64>"}, "source": {"id": "polyhaven", "asset": "walnut_veneer", "resolution": "2k", "license": "CC0-1.0", "url": "https://polyhaven.com/a/walnut_veneer"}}}
{"cmd": "embed_library_texture", "appearance": "wood_walnut", "texture": null}
```

| Command | Fields | Result |
|---|---|---|
| `embed_library_texture` | `appearance` (a library appearance's id), `texture` (an appearance's texture, every image embedded: its `data`, or `"embedded": true` with the `image_sha256` of an image the design has; null or left out: the embedded set taken away) | `changed` (false when the design had that very set, or none to take away); no undo step |

- The `appearances` query lists such a look with `online_texture`:
  `source` (`polyhaven`, `ambientcg`), `source_name` (`Poly Haven`,
  `ambientCG`), `asset` (the set's id there), `url` (its page), `license`
  (`CC0-1.0`), `resolution` (`2k`, the one fetched), `size` (one repeat,
  mm, `[s, s]`), `rotation` (radians: a quarter turn where the set's grain
  runs along its images' height), `projection` (`grain` for the woods and
  panels, `box` for the others), `bytes` (the download at that resolution,
  as the sources listed it), `embedded` (the design has the set), `amount`
  (mm: how high the relief of its height image stands, 0 for a set whose
  image is flat) and `height_image` (the design's set has that image, its
  `displacement`; a set of an older design may have none: the
  application embeds the set again with it when
  [Print Appearance](printing.md#print-appearances) needs it). Looks
  with a plain surface (the gloss paints, glass, the smooth plastics,
  filaments and resins, the emissive look) have none.
- An embedded set is the look's texture in this design: the `appearances`
  query lists the look (still `library`) with that texture, its images as
  `"embedded": true` with their digests, `appearance_image` gives them,
  and the views, the renderer and the exports use them. The look keeps the
  library's colour and other parameters: its colour stays the colour of
  drawings, exports and wherever textures are not drawn. A copy of the
  look (`create_appearance` with `based_on`) takes the set. A look with a
  built-in texture (the woods and panels) shows the fetched set instead.
- Embedding is no undo step: the set arrives in the background after the
  step that set the look. It goes into every state undo, redo and an open
  command can bring back, so undo never takes it away, and the design is
  modified until it is saved (also after an undo back to the state that
  was saved). Remove Unused Resources takes a set away as its own undo
  step ([`remove_unused_resources`](app-and-agents.md#optimize-design-unused-resources)).
- Refused: an id that is no library appearance's (`mine is no library
  appearance`), an image that is not embedded (an image without its
  `data`: "a library appearance's texture is embedded in the design"),
  `"embedded": true` without a digest or with one the design does not
  have, and what `create_appearance` refuses of a texture.
- The design file keeps the sets as `library_textures`
  (`[{"appearance", "texture"}]`, the library's order), every image once
  in `images` by its digest (`file/mod.rs`). Reading takes the look's
  other parameters from the library of the version that reads; a look that
  version's library does not have is left out. A version of MitCad that
  does not know the field opens the design with a warning naming it and
  shows the library's own look.
- The design keeps a fetched set only while it uses the look
  (`DocState::library_looks_in_use`, with the use finder of Optimize
  Design): the file writes the set of a look that something it keeps
  names, by the look's id or name: a body's or a face's appearance, a
  component's, a feature's, a linked design's record, or a text literal
  of an expression a body or face follows, of a parameter, a
  configuration's cell or a table (`'wood_walnut'`). A material's look
  counts while a body made of the material shows it on at least one face,
  not because the material is named
  ([its rules](app-and-agents.md#optimize-design-unused-resources)).
  A use by an item
  Optimize Design lists as unused counts too, as the file keeps that item.
  A design appearance's `based_on` is no use: that copy keeps its own
  texture. The set of a look nothing names (a body back to the default
  look, a face's or a component's appearance changed) is left out of the
  file, and its images with it unless an appearance or a kept set refers
  to them; a design whose looks all went back to plain ones is written as
  it was before the set came. The open design keeps every set (an undo
  back to the look shows its texture, and the next save keeps the set
  again); Optimize Design does not list a set the file does not hold, only
  one that unused items alone use. After the file is opened again, setting
  the look again embeds its set from the texture cache, or fetches it as
  the first time.
- Tests: `core/model-tests/appearance/src/library_textures_4092_tests.rs`
  (the sets listed, an embedded set listed and kept through undo and redo,
  the file round trip with shared images, a newer version's look, a
  damaged image reference, the refusals; a body back to the default look
  saves as before the set and an undo after the save brings the set back,
  a face's and a component's appearance taken away, a look a body
  shows or an expression names keeps its set, an image a `based_on` copy
  shares stays once), the table's tests in `online_textures.rs` (every set
  names one library look, every wood, panel and metal has one, the user
  guide's table has the same rows), and the application's unit tests
  `ambientcg_source` and `library_textures`.

## Purchased items of a design

A design (a library design included) declares what is bought or cut
beside its bodies as **purchased items**: rows with a `designation`, a
`quantity` and optionally a `length`, the quantity and the length
expressions of the design's parameters (`if(Magnets; Cells * 4; 0)`,
`Width - 2 mm`), and optionally a `supplier`, a `part_number` and a
`supplier_url` as library parts have them. The design keeps them as
written; they are worked out whenever they are listed, so they follow
every change of a parameter, a configuration row or an inserted
component's options without being kept again.

- **Quantity:** a count per placement of the design, a number without a
  unit (a unitless parameter, `"unit": ""`), not below 0 and at most a
  million; a fraction is rounded up to whole items. A quantity of 0 leaves
  the item's row out of the bill of materials (an item turned off by a
  switch of the design).
- **Length:** a length, a bare number in the design's length unit, more
  than 0; worked out only while the quantity is more than 0.
- **Renames and deletes:** renaming a parameter (or a table or its column)
  rewrites the items' expressions; a parameter an item uses cannot be
  deleted (`… is used by the purchased item Hinge pin`), and a feature's
  parameter an item uses stays as a user parameter when the feature goes.

| Command | Fields | Effect |
|---|---|---|
| `add_purchased_item` | `designation` (one item of the design each), `quantity` (an expression or a number), `length` (an expression or a number, optional), `supplier`, `part_number`, `supplier_url` | adds the item; undo step `Add Purchased Item Magnet 6x2`, nothing recomputes; refused in words: no designation (`a purchased item needs a designation`), a designation the design has (`the design has a purchased item Magnet 6x2 already`), a quantity that cannot be worked out, has a unit (`the quantity has a unit; it must be a count, a number without a unit`), gives a text or is below 0, a length that is not a length or not more than 0 (while the quantity is more than 0); result the item as the query lists it |
| `edit_purchased_item` | `designation` (the item), any of `new_designation`, `quantity`, `length` (the empty text removes it), `supplier`, `part_number`, `supplier_url` | changes the item, what is left out stays; undo step `Edit Purchased Item Magnet 6x2` (none when nothing changes); refused as `add_purchased_item` is, and an item the design does not have (`the design has no purchased item Washer`); result the item |
| `remove_purchased_item` | `designation` | removes the item; undo step `Remove Purchased Item Magnet 6x2`; result `designation` |

| Query | Fields | Result |
|---|---|---|
| `purchased_items` | `component` (uid or name, optional) | the design's own items (`component` the root's uid), or with `component` those of a component made from a design with options (a library part or a linked design inserted with options, a BUILD part) as its options give them, or of a component inserted from a design without options or standing for a component of one (the items its design gave it, written with their values, `3` and `98 mm`); `component`, `items` in the order added: each `designation`, `quantity` and `length` as written (`length` null when it has none), `supplier`, `part_number`, `supplier_url`, `value` (`quantity`, `length` in mm or null) and `error` (why its expressions give nothing, or null; then `value` is null). Refused for another component (`… has no purchased items of its own: …`) |

- **The bill of materials** (`parts_list` in each view, as a printable
  bearing's airsoft balls are, [Printable
  bearings](printing.md#printable-bearings); [The parts
  list](#the-parts-list)): each item whose quantity is more than 0 is a
  purchased row after the components' rows, of the part it belongs to:
  the design's own of the root, once; those of an inserted design (with
  options or without, and of the components inside one) of its component,
  `quantity` the item's per placement times the component's placements at
  any depth (its row's quantity), so two placements double it. Identical
  rows (the same designation, length, supplier and part number in one
  component) add up. A row has `name` and `designation` the item's
  designation, with the length of an item cut to one (`Hinge pin, 98
  mm`), `purchased_item` the item's own designation, `length` (mm, when it
  has one), `supplier`, `part_number`, `supplier_url`, `purchased` true,
  `features` empty, `kind` `Library part` and `bom_structure`
  `Purchased`. The structured and the parts-only views list the purchased
  rows right below the design, after its other rows, numbered after them.
  An item whose expressions give nothing (a parameter its design no longer
  has) is left out of the list; the query says why.
- **A design inserted with options** lists its source design's items
  worked out with the values the component's options give its parameters.
  Made by one derived part that takes every body of the source (a
  library part or a BUILD part), it lists the items of the designs inside
  the source too, as the source's options give them, each times its
  component's placements in the source, one row per article: the
  `purchased_items` query gives them after the source's own items,
  written with their values (`16`, `98 mm`). One part of a library design
  of several parts lists the source's own items only, and a design linked
  with its components and options makes components of its own for the
  designs inside it, which list theirs.
- **A design inserted without options**, linked or copied, from a file or
  a library, lists its items worked out with its own parameters: the
  inserting design keeps them with the component as rows (designation,
  quantity per placement, length, supplier, part number, product page)
  when it is inserted, and takes them again whenever the linked file or
  library part is read again (Update Link, Update All Links, opening the
  design, another version or row of a library part), so a change of the
  design's parameters shows after its file is read again. How the insert
  holds the design decides which component lists what:
  - linked with its components (and a copy, whose components come
    along): the linked (or copied) component lists the design's root's
    items (and those of its one component when it stands for that), and
    each component made for one of the design's lists that component's, as
    the design lists them;
  - linked as one base feature (a design without components, a library
    part, a link saved in the flat form): the linked component lists
    every item of the design, each times its component's placements in
    the design, one row per article;
  - linked chosen parts: the base feature's component lists none; with
    its components, the components chosen list theirs.
  A component the design no longer has, kept because this design uses
  it, lists none.
- **Rows taken again from an unchanged file**: opening the design (`update_links`) or
  Update Link gives each linked component, and each component made for
  one of a linked design's, the rows its file (or library part, in its
  version and row) gives it when they differ from those it keeps, also
  when the file is unchanged, with a line `Case takes the purchased items
  of case.mitcad`; the bodies are not read again and nothing is computed
  for it. A file that mentions no purchased items is not read for it while
  its components keep none.
- **Save Component as Design**: the component's own rows (those of the
  design it was inserted from without options, or those its options give)
  become the new design's purchased items, written with their values
  (`8`, `98 mm`; a designation that comes twice, two lengths of one
  article, is told apart as `Hinge pin (2)`); the components placed in it
  keep theirs. With `replace` the component, linked as one base feature,
  lists every item of the new design at once, each times its component's
  placements in it, as reading the file again would give them.
- **Convert to Features**: the component keeps the source's items as the
  part's values gave them, as rows written with their values, as a design
  copied without options does; they do not follow the parameters that
  were the part's options.
- **Paste New** of a linked component, which copies it as its bodies,
  gives the copy the same items as rows written with their values, those
  its options gave included. The copy links nothing: its rows do not
  follow the file, nor the original's options.
- **Shown by its envelope**: a linked component shown by its envelope
  lists the design's items as in full (the envelope stands for the same
  design), and a component made for occurrences shown otherwise than their
  component (`Machine Envelope`) lists them as the component it was made
  from does, taken from the file read for it; switched, the component
  takes its file's rows again.
- **Nested designs**: the items of a design inside an inserted design come
  along with it at every level (the inserted design's component standing
  for it keeps them), and each counts its placements at every level, so a
  design with items placed twice in a design that is placed twice lists
  them four times.
- **Drawing parts lists** ([Tables on drawing
  views](drawing-annotations.md#tables-on-drawing-views)): a parts list on
  a drawing view lists the parts to buy too, the purchased items and a
  printable bearing's balls of what the view shows: a row each with `name`
  the designation (with the length, `Hinge pin, 98 mm`), `quantity` the
  quantity per placement times the placements of its component the view
  shows at any depth (the view's subject's own once), `part_number` and
  `supplier` (columns `supplier`, `supplier_url`), other columns empty;
  sorted and numbered with the other rows, never ballooned. Grouping
  identical parts, one article is one row whichever components it is in;
  otherwise one per article and component.
- **The design file** keeps them in `purchased_items` (`designation`,
  `quantity`, `length` when it has one, `supplier`, `part_number`,
  `supplier_url` when set), left out when there are none. An item whose
  expressions the parameters do not work out loads. An exported script
  lists them among what its replay lacks. A component keeps the rows of
  the design it was inserted from in its `purchased`, left out when it has
  none.
- MCP has the three commands (their schemas in
  `core/mcp/src/schemas/purchased_items.rs`) and the query.

Code: `core/model/src/document/purchased_items.rs` (`PurchasedItem`,
`PurchasedRow`, `Document::purchased_items_of`, `purchased_item_rows`,
`add_purchased_item`, `edit_purchased_item`, `remove_purchased_item`; the
renames and the delete refusal through `bindings.rs`),
`core/model-api/src/purchased_items.rs` (the commands and the query),
`core/model-api/src/bearings.rs` (`purchased_rows`, the parts list's
purchased rows) and `core/model-api/src/libraries.rs` (the views).
Inserted designs: `DocState::purchased_items_of`, `inserted_purchased_rows`
and `all_purchased_rows` (what an insert keeps), `ComponentDef::purchased`
(`core/model/src/assembly.rs`), kept by the inserts
(`document/components.rs`, `document/library_parts.rs`), the copies
(`document/copy.rs`), the links' reads (`document/link_updates.rs`,
`document/link_tree.rs`, `document/link_parts.rs`) and the design file
(`file/v2.rs`); the drawing parts lists' rows in
`core/model-api/src/drawing_tables.rs` (`shown_purchased`);
`DocState::nested_purchased_rows` (the designs inside a source taken
whole), `link_purchased_rows`, `stale_purchased_rows` and
`take_purchased_rows` (links without the rows, read on opening by
`document/link_updates.rs` and `document/library_parts.rs`),
`rows_as_items` (`document/save_component.rs`), the conversion
(`document/convert_derived.rs`) and the envelopes
(`document/envelope.rs`). Tests:
`core/model-tests/links/src/purchased_items_tests.rs` (a design with two
expression rows: the parts list's rows and quantities, a parameter change,
a quantity of 0 left out, the commands' refusals and undo, renames, a
used parameter not deleted, the design file; the design inserted from a
library with options: an option change, two placements doubling the rows),
`core/model-tests/links/src/purchased_inserted_tests.rs` (a design linked
and copied without options, a nested design, a drawing's parts list, each
with two placements doubling the rows),
`core/model-tests/links/src/purchased_cases_tests.rs` (a design with a
design inside it inserted from a library with options, an option change
and two placements; a copied design saved as a design and replaced by a
link; a library part converted to features; an occurrence shown by its
envelope in a component of its own; a linked design, a design linked with
its components and a library part saved without the rows, opened),
`core/model-tests/links/src/pasted_purchased_items_6740_tests.rs` (a linked
design and a library part with options pasted as new).

## Mount frames

Any part may say where it mounts (the library's side in
[docs/libraries.md](../../../../docs/libraries.md#mount-frames), the
app's Place Part in [app/COMMANDS.md](../../../../app/COMMANDS-2.md#component-libraries)):
a joint origin with a `mount` is a **mount frame** of its design.

```json
{"type": "joint_origin", "geometry": {"body": "F1.b0", "face": "F1:top"},
 "mount": {"name": "head", "kind": "shaft", "joint": "cylindrical"}}
{"type": "joint_origin", "geometry": {"origin": [0, 0, 5], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
 "mount": {"name": "grid", "kind": "grid", "pitch": [42, 42], "cells": [3, 2]}}
{"type": "joint_origin", "geometry": {"origin": [21, 21, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
 "mount": {"name": "foot", "kind": "foot", "footprint": [1, 1], "pitch": [42, 42]}}
```

- `name`: 1 to 64 of letters, digits, `_`, `-`, `+` and `.`.
- `kind`: `face` (the default), `shaft`, `hole`, `grid` or `foot`; what
  each frame is and what it goes on is the table of
  [docs/libraries.md](../../../../docs/libraries.md#mount-frames). Mated
  frames face each other: the placed frame's z is opposite the target's.
- `joint`: how the placed part may move, the joint its placement makes:
  `rigid` (the default; the only one of `grid` and `foot`), `planar` and
  `revolute` on a face, `revolute`, `cylindrical` and `slider` (along the
  axis) in a hole or on a shaft.
- `pitch` (two lengths, mm, along the frame's x and y) of a `grid` and,
  optionally, of a `foot`; `cells` (two counts) of a `grid`, the cells
  along +x and +y from the frame's origin; `footprint` (two counts) of a
  `foot`, the cells it covers along its x and y, the frame in their
  middle. A check of the feature refuses anything else (`mount: a grid
  gives its cells`).
- `height` (a length above 0, mm, along the frame's z away from what it
  mounts on; optional): a `grid`'s free height above its cells (a lid, the
  drawer above, `"height": 42`), so that a part that reaches higher is
  refused; a `foot`'s part's height above it, given only where the part's
  bounds do not give the right one; a `shaft` frame's length from the
  frame to the tip (a screw of one size, [Hole kinds and
  hardware](#hole-kinds-and-hardware)). Without it a grid has no ceiling,
  and a foot's part reaches as high as its shown bodies' bounds do above
  the foot's frame, measured with the row or options it is inserted in (a
  body turned other than in quarter turns is measured by its box's
  corners); an insert that places a component of the design again (the
  same source in the same values) measures it in its design in those
  values as the first insert did. Any grid system: nothing of it is tied
  to one.
- `diameter` (mm, a number or a value of the parameters, above 0): of
  `hole` and `shaft` frames only (Mount Component's mount holes and a
  shaft's diameter); `library_check` reads and compares it, and Publish to
  Library writes it into `mounts` (`docs/libraries.md`, *Mount frames*).
- `groove` (of a `face`, `hole` or `shaft` frame): a retaining ring's or a
  key's frame says which [shaft groove](holes-machine-elements.md#shaft-grooves)
  it goes into and which of the design's options (user parameters) take
  the groove's values:

  ```json
  {"type": "joint_origin", "geometry": {"origin": [0, 0, 1.2], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
   "mount": {"name": "groove", "kind": "shaft", "joint": "rigid",
             "groove": {"standard": "din_471", "size": "Size"}}}
  {"type": "joint_origin", "geometry": {"origin": [0, 0, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
   "mount": {"name": "keyway", "kind": "face",
             "groove": {"standard": "din_6885_1", "size": "Width", "length": "Length"}}}
  ```

  `standard` is one of the feature's; `size` (the ring's or the key's
  size) and `length` (a key's only) are optional. A part placed `at` any
  face of a groove, an edge of one or its frame `groove` is placed on that
  frame: a ring against the far wall, on the axis; a key on the keyway's
  bottom, x along the axis. Inserted with `link`, the options named are
  bound to the groove's own parameters (`"Size": "ring_size1"`), so the
  part follows the groove when the shaft changes; an option given in
  `parameters` stays as given, and a copy keeps the design's own values.
  Without `frame`, the frame made for the groove's standard is taken.
  `size` `by_diameter` ([Placing on a hole
  frame](#placing-on-a-hole-frame)) changes nothing there: the groove
  gives the size. A groove of another standard is refused in words, so is
  `flip`. A part without such a frame, and a groove without a standard
  (`custom`), are placed as on any other face. The plan (`mount_preview`,
  `insert_component`'s `mount`) gives `groove`: `feature`, `name`,
  `standard`, `size` and `length` (mm; null without that option), or null
  elsewhere; the preview shows the part in the groove's size.
- `system` (a `grid`'s) and `systems` (a `foot`'s): [Systems](#systems).
- `thread` (a `shaft`'s, a `hole`'s or a `face`'s): [Threaded ends](#threaded-ends).
- **Values of the parameters**: each value of `pitch`, `cells`,
  `footprint` and `height` is a number or, as a feature's other values, a
  parameter's name or an expression of the design's parameters, so that a
  configurable part's grid follows its options:

  ```json
  {"type": "joint_origin", "geometry": "xy",
   "mount": {"name": "slots", "kind": "grid", "pitch": ["Pitch", "Pitch"], "cells": ["Cols", "Rows"],
             "height": "Units * 7 mm"}}
  ```

  A number stays a number (in the file too, `[3, 2]`); an expression
  becomes a parameter of the joint origin (`cells_x`, `cells_y`,
  `pitch_x`, `height`, ...; unitless for the counts, mm for the pitch and
  the height) as its `offset` does, and the feature query and the file
  give its name. The values are read with the parameters at each
  recompute: cells and a footprint are whole numbers of 1 to 10000, a
  pitch and a height lengths above 0. A value that is not refuses the
  command (`mount: a grid's cells along x must be a whole number, got
  2.5: use floor(…) or round(…) for a whole number`, `mount: the height
  is a length above 0`) and, when a parameter change brings it in, fails
  the joint origin with that message. Everything that reads a frame
  takes the numbers its values give now: `mount_frames`, `mount_preview`
  and a placement on a grid (a grid that a parameter grows takes parts
  on its new cells, the parts on it keep theirs; a grid's `height` that
  a parameter lowers refuses the next part too tall for it, the parts on
  it stay), an inserted part's frames (the source's values with its row
  or options, written into its joint origins as numbers when they are
  made or read again) and the library's `mounts` and `library_check`
  (the design's parameters as saved).
- A joint origin named `mount:<name>` without a `mount` (BUILD's parts,
  [BUILD](build.md#build-profile-assemblies)) is a `face` frame of that name,
  fixed. A design's frames are its joint origins before the marker, not
  suppressed, each name once (the first); a derived part's frames
  ([derived_part](build.md#derived_part)) are these too.

**Inserted parts keep their frames.** `insert_component` (a file or a
library part):

- linked: the design's frames become joint origins of the new component
  on fixed planes where the design has them (in its row), each with its
  `mount`, named `mount:<name>` (`mount:<name> (2)` when the name is
  taken); `update_links` and `update_library_parts` move them with a new
  version or row (one the design no longer has stays where it was); a
  design linked with its components puts a frame of one of its
  components on the component made for it, so that it moves with that
  part ([A design linked with its
  components](#a-design-linked-with-its-components)); a design of
  several parts gives each part its own ([Library designs of several
  parts](#library-designs-of-several-parts));
- a copy: the copied joint origins are the frames (a `mount:<name>` one
  gets its `mount` and its name back).

So a part dropped in is joined later with `add_joint` by a frame as by
any joint origin (`"a": {"occurrence": "Lamp:1", "geometry": "F12"}`).
Paste New of a linked part copies its bodies only, not its frames.

**Placing by a frame.** `insert_component` with `mount`:

```json
{"cmd": "insert_component", "library": {"id": "test-mounts", "url": "...", "rev": "v1.0.0", "component": "bin1x1"},
 "mount": {"frame": "foot",
           "at": {"occurrence": "Baseplate:1", "geometry": "F9", "point": [68, 21, 5], "toward": [0, 0, 1]},
           "rotate": "90 deg", "offset": 0, "flip": false}}
```

- `frame`: the part's frame (its name; the first frame when left out).
- `frame_choice`: `"fit"`, instead of `frame`: the frame that fits what was
  picked ([The frame that fits](#the-frame-that-fits)). With `frame` it
  changes nothing.
- `at`: what was picked, as a joint's origin from the active component:
  `occurrence` (a path, uids or names; empty: its own geometry),
  `geometry`, the click's `point` and the way `toward` the viewer, both in
  the active component's coordinates, where the design shows what was
  picked; or `frame`, the name of one of its
  mount frames, instead of `geometry` ([Placing on a hole
  frame](#placing-on-a-hole-frame)).
- `rotate` (an angle about the frame's z; a number is radians), `offset`
  (a length along it: a gap) and `flip` (the target turned over: a
  plane's other side, a hole's other end).
- `gap` (mm, 0 or more): the joint's Gap where two threaded ends meet
  ([Gap](assemblies.md#gap-joints-of-threaded-ends)); left out: the ends'
  default. Unused elsewhere.
- `size`: `"by_diameter"` or `"by_hole"`, the part's size from the hole it
  goes into, its thread or its diameter ([Placing on a hole
  frame](#placing-on-a-hole-frame)); left out: as its row and options say.
- `size_kept`: with `size` and `frame_choice`, the names of the frames
  whose size does not follow the hole, because a person set it.
- `aim`: `{"occurrence", "geometry", "limit"}`, what the joint's z axis is
  turned towards, as a pipe's to an end a little aside ([Piping](build.md#piping));
  `limit` is the angle allowed at each end, radians.

The part goes into the active component as without `mount`, placed where
its frame meets the target face to face, and a joint of the frame's
`joint` is made in the active component: `a` the new occurrence's frame,
`b` the target, `flip` true, `angle` and `offset` the values given, its
free motions driven at 0 (`position`) there. So the part moves with what
it stands on (a planar joint does not slide when its face moves) and a
drag still moves it as the joint lets it (`drag_occurrence` drives the
new values). One undo step, `Insert <name>`.

| The frame | Takes | Side `b` |
|---|---|---|
| `face`, `grid` | a planar face, an origin or construction plane, a joint origin | the plane's frame (a face's: its middle), its `shift` the click's place in the plane |
| `shaft`, `hole` | a cylindrical or conical face, a circular edge, an axis | a cylindrical face's frame at the end towards `toward` (the other with `flip`), z out of that end (`frame_override` z and `shift`); an edge's or an axis' frame with z towards the viewer |
| `foot` | a grid of the picked part: its joint origin, else the grid the click is over (any geometry of a part with a grid, with half a cell's margin); else a flat face or plane (a fixed plane too), by the part's first `face` frame when it has one (a Gridfinity bin's `base`: its foot is at the height it seats in a socket; the plan's `frame` names it), else by the foot as a `face` frame takes it, at the click and turned by any angle | the grid's joint origin, its `shift` the middle of the footprint's cells; on a fixed plane as for `face` |

On a grid the footprint is turned by `rotate`, which must be quarter
turns (`on a grid Bin 1x1 turns in quarter turns (0, 90, 180 or 270
deg)`); its first cell is the one that centres the footprint nearest the
click, kept within the grid ((0, 0) without a point). The cells another
foot's joint to the same grid covers (its `shift`, `angle` and footprint)
are taken: a placement onto one is refused (`the cell (1, 2) of
Baseplate:1's grid is taken by Bin 2x1:1`; several: `the cells (1, 1)
and (2, 1) ... are taken by A and B`). The message counts the cells from
1, as Place Component's card does; the `cell` fields count from 0. A foot
whose `pitch` is not the grid's (`Bin 1x1 stands on a grid of 40 × 40 mm;
Baseplate:1's grid is 42 × 42 mm`), a footprint larger than the grid, a
part that reaches above a grid's `height`, its `offset` (a gap) added
(`Bin 2x1x9 is 63 mm tall; Case:1's grid has room for 42 mm`; with a gap
`Bin 1x1x3 is 21 mm tall and lifted 25 mm; Case:1's grid has room for 42
mm`), a foot made for another grid system ([Systems](#systems)), a pick
the frame does not take (`Lamp lies on a face: pick a flat face or a
plane, not a round one`, `Screw goes into a hole or onto a shaft: pick its
round face or its rim`) and a frame the part has not (`Lamp has no mount
frame wall (its frames: ceiling)`) are refused; the document is as it
was.

| Query | Fields | Result |
|---|---|---|
| `mount_frames` | `occurrence` (a path from the active component; empty: its own) | `component`, `frames`: the mount frames at the marker of the component the path ends in and of those placed in it, each `name`, `kind`, `joint`, `pitch`, `cells`, `footprint`, `height` (when given; the number its value gives now), `system` (a grid's) or `systems` (a foot's), as the names they are now, `feature`, `occurrence` (its path name), `path`, `frame` (`{origin, x_axis, y_axis, z_axis}` in the design; inside a flexible occurrence where its joints stand now, [Frames in flexible occurrences](#frames-in-flexible-occurrences)) |
| `mount_preview` | `insert_component`'s fields (`link`, `name`, `transform` taken, not used; `show_origins` taken, not used; `parameters` and `config` configure the part as the insert does, so that its frames, their cells and its shape follow the options); `looks` (true: also what its bodies show, [What a placed part shows](#what-a-placed-part-shows)); `sizes` (true: also `sizes`, the frames whose size a hole can choose, [Placing on a hole frame](#placing-on-a-hole-frame)); `modeled_threads` (a library's component: as the insert has it, [Modeled Threads](#modeled-threads-of-a-library-component)); `properties` (true: also `volume`, of its bodies together, mm³) | the part's `name` and `frames` (each `frame` in the part's coordinates, in those options; a grid's `system` and a foot's `systems`); with `mount` what the placement would do: `frame` (with `frame_choice`, why it was taken, when that was asked for: [The frame that fits](#the-frame-that-fits)), `kind`, `joint`, `target` (`occurrence`, `path`, `geometry`, `frame_override` and `name`: side `b`), `at` (where the frame goes, in the design), `placement` (rows, in the active component), `world` (4x4, in the design), `grid` (a foot's: `feature`, `occurrence`, `path`, `pitch`, `cells`, `cell`, `footprint`, `turns`, `covers`: its cells, `height`: the grid's free height (the number its value gives now) or null, `part_height`: how high the part reaches above its foot, its foot's `height` or measured, or null), `edge` (an edge placement, [Edge to edge](#edge-to-edge); null for any other), `zones` (a foot aimed at a grid, also when refused: [A foot's cells and the grid's zones](#a-foots-cells-and-the-grids-zones)), or `problems` with the refusal (a part too tall for the grid's `height` too); with `modeled_threads` `cosmetic_threads` and `cosmetic_threads_message`; nothing changes |

`analysis_shape` with `{"shape": "mount_preview", ...}` and the same
fields gives the part's bodies where the placement puts them, in the
design's coordinates; without `mount` where `insert_component` without
`mount` and `transform` drops the part in, at the active component's
origin (Place Component's preview before a pick). `mount_frames` is class
`model`, `mount_preview` `file IO` (it reads the part as
`insert_component` does); with `library` (and no `path`, `base`,
`copy_into_project` or `parts`) both are `model`, as `insert_component`'s:
a library not installed is refused.

Code: `features/joint.rs` (`MountSpec`), `document/mounts.rs` (the frames,
inserts, the plan, grids), `api/mounts.rs`; the library side
`core/vcs/src/library/mounts.rs`. Tests: `core/model-tests/joints/src/mount_tests.rs`
(mock kernel), `mount_expression_tests.rs` beside it (values of the
parameters), of a grid's `height` `grid_height_2912_tests.rs` beside it
(mock kernel) and, a height of the parameters and a linked design
inserted again onto a grid with a height, `grid_height_param_2949_tests.rs`,
`core/vcs/src/tests/library_mounts.rs`, `tools/ui-mount-test.sh`.

### Systems

A joint origin's `mount` of kind `grid` takes an optional `system`, a name
of up to 64 characters (`"openGrid Lite"`); one of kind `foot` an
optional `systems`, a list of them. No other kind takes them. They are
separate from Build's `build.system` objects. A name is compared without
regard to case or the spaces around it
([docs/libraries.md](../../../../docs/libraries.md#systems-of-mount-frames)).

- A system can follow the design's parameters, as `pitch` and `cells`
  do: `{"param": "System"}` (a text parameter, or a text expression of
  them; the file keeps that form), and in a command also the plain string
  when it is an expression that refers to the design's parameters and
  gives a text (`"system": "System"` with a text parameter `System`). Any
  other string is a name (`"Gridfinity"` in a design without such a
  parameter). Its slots are `mount.system` and `mount.systems[0]`, ...
  (text slots, as a sketch text's); a parameter they use is in use.
- Placing a foot on a grid (`insert_component`, `mount_preview`) is
  refused only when the grid names a system, the foot names systems and
  none of them is the grid's: `This component is made for another grid
  system than the grid it is placed on.` A grid or a foot without a system
  keeps the pitch and footprint rule.
- The answers' frames (`mount_frames`, `insert_component`'s `frames`,
  `mount_preview`'s `frames`) give a grid's `system` and a foot's
  `systems` as the names they are now.
- `library_add` writes them into the component's `mounts` as names, and
  a system that follows a parameter also as `system_options` (every name
  the parameter's `values` and the design's rows give it). `library_check`
  checks the block's `system`, `systems` and `system_options` against
  the design's.

### Edge to edge

A `mount` without `frame`, `rotate` (or 0) and `flip`, whose `at` is a
planar face of a component (with a click `point`), is an edge placement
when:

- the new component has a `grid` frame, and the target component a `grid`
  frame of the same pitch (each way, the new one's turned a quarter when
  its cells are not square; systems do not keep them apart);
- the face carries a `face` frame of the target component: its origin in
  the face's plane, its z the face's outward normal, across the grid of
  the frame's own occurrence (its z), which is the grid that counts.

The new component then keeps the target's orientation (its grid's z the
target grid's, its axes the target grid's or, for cells that are not
square, turned the quarter that makes the pitches meet) and goes by its
`face` frame whose z then meets that frame's (the opposite edge, found by
where the frames are, not their names). Along the edge the offset of the
click from the target's frame, in the target's coordinates, is rounded to
whole pitches of the target's grid, kept on its cells. The joint is
`rigid` between the two mount frames, the target's side the frame's joint
origin (`Datum`) with a `frame_override` `shift` of those whole cells, and
an `angle` that keeps the orientation; an `offset` is a gap along the
frame's z. Anywhere else the placement is as without the edge.

The plan (`mount_preview`, `insert_component`'s `mount`) gives `edge`:
`{"frame": "TopEdge", "feature", "occurrence", "path", "cell", "cells",
"shift", "start", "along", "across", "pitch"}` (the target's frame, its
cell along the edge from 0, the edge's cells, whole cells from the frame;
where the cells are, in the design: the first cell's centre at the
frame's height, the way along the edge, the way across the face into the
target from its front, and the pitch along the edge), `null` for any
other placement. A pick of the target's edge frame itself (its joint
origin, `{"occurrence", "geometry": "F12"}`, which lies in the side face)
places as a pick of that face, by that frame; without a `point`, on the
frame's own cell.

### Origins of inserted components

A component's origin and joint origins can be hidden for it alone: the
display's folder `origins` (`set_folder_visible` with `"folder":
"origins"`, labelled `Show Origins of <component>` / `Hide Origins of
<component>`, an undo step that recomputes nothing; the `document` query's
`display.folders.<component>.origins`, saved with the design).
`insert_component` takes `show_origins`: left out, a library component's
are hidden and a design file's shown; `false` hides a file's too, `true`
shows a library component's. The setting is part of the insert's own undo
step and applies to the components the insert makes (not to another
occurrence of one the design had). Hidden, they are not drawn or picked in
the view; placing by them, Joint and the queries work as when shown.
`mount_preview` takes `show_origins` and does not use it.

A design without the setting for a component has its origins hidden when
the component is from a library and shown when it is not
(`core/model/src/document/library_origins.rs`), so nothing that loses an
entry brings a part's mount frames into the view. From a library are a
component with a `library` record, linked or copied, those linked with a
library part, which follow that part until they have a setting of their
own, and those a linked design has from a library: the design file lists
them at its top level, `linked_library_parts` (`{"C5": true, "C6":
false}`, by the component made here), and a link without them takes them
when it next reads its design. A copy of components (`"link": false`,
Copy to a New Design, Make Unique) keeps what they had by entries of its
own. A MitCad before this shows the origins of a library component
without an entry.

A library part that `replace_component` inserts takes the setting of the
library part it replaces, hidden or shown, in the same undo step; in place
of a component that is from no library it is hidden. So does the
component that `set_component_parameters` or `set_occurrence_parameters`
makes of a library part: in place of a part in its row at its first change
of options, or for one `occurrence` alone, whose old component keeps its
setting for the others. A replacement the design already has (`with`, or a
component `reused` in the new values) keeps its own. Code: `Document::replacement`
(`core/model/src/document/replace_component.rs`). Tests:
`a_change_of_options_leaves_show_origins_as_it_was_7602`
(`core/model-tests/links/src/component_options_tests.rs`),
`an_occurrence_gives_its_origins_setting_only_to_a_component_made_for_it`
(`component_reuse_tests.rs` beside it) and
`a_library_components_origins_are_hidden_for_it_alone_unless_asked`
(`core/model-tests/joints/src/mount_system_3997_tests.rs`: a board on its
mount frame goes with the new size).

### A foot's cells and the grid's zones

A foot placed on a grid takes the cells the pick looks at: with
`at.toward` (the way towards the viewer) the click is moved along it onto
the grid's plane before its cell is worked out (and before the grid it is
over is chosen), so that a click through a hole, on a side face or on a
part already standing there takes the cell seen; without `toward`, or with
it along the plane, the click as it is. `mount_preview` of a foot aimed at
a grid gives `zones`, also when the placement is refused: `{"origin",
"x_axis", "y_axis", "z_axis" (the grid's frame in the design), "pitch",
"cells", "cell" (the first cell the footprint would cover, from 0),
"footprint" (as Rotate turns it), "taken" (the cells parts stand on),
"problem" (why it does not fit there: another pitch, another system, too
large, too tall, cells taken; `null` when it fits), "fits_system"}`; no
`zones` for any other placement.

**Several cells at once** (Place Component). The app chooses several
cells of one grid before Place and places them as one command array of
`insert_component` with `mount`, one per placement, each `at` aimed at
the middle of its footprint on the grid's plane with `toward` the grid's
z, so that each lands on its cells; the array is one undo step and a
refused entry takes the whole array back. Each entry's cells are checked
against the joints already there, those the entries before it made
included, so an overlap is refused as a taken cell. The app checks its
chosen cells among themselves and against `zones.taken` before Place
([app/COMMANDS-2.md](../../../../app/COMMANDS-2.md#component-libraries)).

Code: `core/model/src/features/joint.rs` (`MountText`, `MountSpec`'s
`system` and `systems`, `settle_mount_texts`),
`core/model/src/document/mounts.rs` (`grid_target`, `edge_target`),
`core/vcs/src/library/mounts.rs`. Tests: `core.model-tests.joints`
(`mount_system_3997_tests.rs`), `core/vcs` (`library::mounts`), app.unit
(`tests/mount_systems.cpp`),
`tools/ui-place-edge-test.sh` and `tools/ui-place-cells-test.sh`.

### A one-component link made whole

A link that stands for its design's one component keeps the design's
mount frames as joint origins of the linked component on fixed planes
(`mounts::add_linked_mounts`); when the link comes back whole
they stay the linked component's, moved into the
coordinates of the design's root (`mounts::update_linked_mounts`), and the
one component gets a component of its own with no frames.

- A joint on such a frame keeps its path through the link's occurrence
  and holds where it did.
- A joint origin on a fixed point or the origin point of the link goes on
  into the new occurrence with its direction when that is a fixed or
  origin axis (`DocState::deepen_fixed_origins`).
- A mount frame here is a joint origin, which stays with the linked
  component, so a joint or an as-built joint on a fixed point aimed along one
  is refused when it is made, or edited to be so (`a point of a linked design
  given by its coordinates takes no direction along a mount frame of that
  design, …`): a point cannot go on into the new occurrence while its
  direction stays on the frame. It is so for every linked design and the
  components in it. A joint origin of a component of the design itself, such
  as one Convert to Features made, gives a fixed point its direction as a
  part's own frame does.
- A design whose file has a direction that stays with the linked component
  all the same opens, and its joint holds and can be edited. When the link
  comes back whole, `deepen_fixed_origins` marks it as Replace Component
  marks a direction it finds no match for (on a face of the one component's bodies no face
  is): the joint keeps its direction field and fails with `the geometry
  its direction was along is gone: …`, and the update's line lists it
  (`<joint>: its point goes on into <component>, but the geometry its
  direction is along stays with <link>; the direction is lost, and the
  joint fails until it is given a new one`). Joint directions through
  Replace Component: [Joint directions through Replace Component and
  re-pointing](assemblies.md#joint-references-through-copies).

Code: `core/model/src/document/link_tree.rs` (`deepen_fixed_origins`,
`lost_direction`, `DocState::open_top`), `core/model/src/document.rs`
(`DocState::check_fixed_point_frames`). Tests:
`core/model-tests/links/src/origin_direction_3480_tests.rs` (a
one-component link with a mount frame: a direction along the frame
refused before and after the link comes back whole; a joint on the frame
and one on a fixed point aimed along the origin X axis held where they
were; a direction along the frame in a design's file, said to be lost) and
`convert_frame_direction_7218_tests.rs` beside it (a joint on a fixed point
aimed along a part's `end_b`, the part converted, moved and undone).

## Mount Component

Build's Mount Component puts any component of the design (a bracket, a
motor, a plate, a model inserted with Component from Web) on a profile's
side or on any other flat face of a solid body ([Mount Component on a flat
face](#mount-component-on-a-flat-face)) by its **mount setup**, cuts its
holes into what it goes on and, optionally, puts library screws in them.
Everything it makes is ordinary
design content: an occurrence placed by a joint, construction points,
Hole features and fastener components, owned by the component's Build
record (role `mounted`, its `adds` and `mount`), as a connector owns its
holes and fasteners. A component mounted by a round face goes into a hole
instead ([Mount Component: a shaft into a
hole](#mount-component-a-shaft-into-a-hole)).

| Command | Fields | Result |
|---|---|---|
| `build_mount_setup` | `component` (uid or name; the root by its name or `C0`), `face` (a flat face of its bodies), `holes` (round edges, hole faces or slots), `name` (the face frame's; `base` when left out) | `{component, face: {feature, name}, holes: [{feature, name, diameter}]}`; one undo step `Mount Setup of <name>` ([Mount setup](#mount-setup)) |
| `build_mount` | `component`, `at`, `side`, `across`, `rotate`, `flip`, `face`, `holes`, `hole`, `hardware`, `repeat`, `copy`, `series` ([Mounting](#mounting)); on a flat face `place`, `center`, `existing`, `measure_from` in place of `side`, `across`, `rotate` and `flip`; `holes_in` ([Mount Component on a flat face](#mount-component-on-a-flat-face)) | `{component, occurrence, joint, plane, points, holes, hardware, copies, warnings}` (`plane` null but for holes made in the assembly); one undo step `Mount <name>` |
| `build_mount_edit` | `component` and any of `build_mount`'s `at`, `across`, `rotate`, `flip`, `side`, `place`, `center`, `existing`, `holes_in`, `face`, `holes`, `hole` and `hardware` (null for each but `at`, `flip` and `hole` clears what the record keeps), `repeat` (the whole set), or `pattern` alone; another field is refused. A shaft mount takes `hole` and `flip` (its other fields through `build_mount_shaft` again) | as `build_mount`'s; one undo step `Edit <name>` (`Pattern <name>` for a pattern) ([Editing and keeping a mount up to date](#editing-and-keeping-a-mount-up-to-date)) |
| `build_mount_refresh` | `component`, `set` (true: every mount of its operation that is out of date) | `component`, with `set` also `refreshed` (the components whose holes were moved); its points and holes moved to the marker, one undo step `Bring the holes of <name> along` |
| `build_mount_take_out` | `component` (uid or name) | `component`, `rest`, `rest_kind`; one undo step `Take <name> out of <n> mounts` ([The mounts of one operation](#the-mounts-of-one-operation)) |
| `build_mount_dissolve` | `component` (uid or name), `set` ([which mounts](#a-mount-dissolved-or-removed)) | `component`, `dissolved` (the components whose mounts were dissolved), `features` (the features the mounts made, kept: joints, points, holes, the hardware's derived parts and joints), `hardware`; one undo step `Dissolve the mount of <name>` ([A mount dissolved or removed](#a-mount-dissolved-or-removed)) |
| `build_mount_remove` | `component` (uid or name), `set` | `component`, `unmounted` (the components), `removed`: `features`, `components` (the hardware); one undo step `Remove the mount of <name>` |

| Query | Fields | Result |
|---|---|---|
| `build_mount_holes` | `component`, `face` (optional), `like` (optional, a hole pick) | `holes`: the round hole faces of the face whose axes cross it square and open on it, each once, with `centre` (the component's coordinates), `world` (where the component is first placed), `diameter`, `edge` (the rim on the face) and `face`; a slot once with `slot: true`, `face` one of its walls and no `edge`; with `like`, those of its diameter (within 0.01 mm): picking one hole offers all holes of its size. `count`; `setup` (whether the component has its mount setup: a face frame and a hole frame with a diameter); without `face` only `setup`, with no holes |
| `build_mount_preview` | `build_mount`'s fields; `setup` (`{face, holes}`: the picks `build_mount_setup` would take, for a component without its setup) | what `build_mount` would do, nothing changed: `component`, `name`, `target` and `target_name` (the component it goes on), `profile`, `side`, `from` and `offset` (null on a flat face), `on_face`, `holes_in`, `holes_in_assembly`, `holes_note`, `blocked` ([Mount Component on a flat face](#mount-component-on-a-flat-face)), `face`, `from_ends` (`{a, b}`: where the profile's end A and end B are), `lift`, `placement` (`origin`, `x`, `y`, `z` in the design), `holes` (each `frame`, `diameter`, `kind`, `size`, `drill`, `thread`, `depth`, `over_slot`, `at`, `screw_length`, `crossings`, `hardware`, `rivet_nut`, `existing`, `fit`), `warnings`; `moved` and `occurrence` for a component in the design; `copies` with `repeat` ([The preview](#the-preview)) |
| `build_mounts` | none | `mounts`: each mounted component with `component`, `name`, `occurrence`, `joint`, `adds`, `features`, `mount`, `out_of_date`, `message`, `hardware`, `set`, `operation`, `operation_kind`, `breaks_spacing`, `setup`, `component_features`, `copied`; `count` ([The mounts listed](#the-mounts-listed)) |

### Mount setup

`build_mount_setup` gives a component its mount face and holes, in the
format of [Mount frames](#mount-frames): a `face` mount frame and `hole`
mount frames with their `diameter` (`mount:<name>` joint origins):

```json
{"cmd": "build_mount_setup", "component": "Bracket",
 "face": {"body": "F3.b0", "face": "F3:bottom"},
 "holes": [{"body": "F3.b0", "edge": "E{...|...}"}, {"body": "F3.b0", "face": "F7:side(...)"}],
 "name": "base"}
```

- `face` is a flat face of the component's bodies (of a STEP assembly's
  too: each frame goes into the component whose body it is on); `holes`
  round edges (a rim) or hole faces (STEP B-spline cylinders count), each
  square to the face. A hole frame lies where the hole's axis meets the
  face, on the rim there when one is (else on a fixed frame), its z out of
  the component through the face as the face frame's; `name` (`base`
  when left out) names the face frame, the holes are `hole_1`, `hole_2`,
  ...
- **A slot is one hole.** `build_mount_setup` and `build_mount_holes` take
  a slot (an oblong hole: two half round walls of the same radius joined
  by two straight edges on the face) by any of its edges, its arcs or its
  straight edges, or by either half round wall. It is one hole at the
  slot's centre (halfway between its arcs' centres), its width as its
  `diameter`; the edges of one slot picked together count once (a slot
  is not "a mount hole picked twice"). A straight edge that is no slot's
  is refused as a hole that is not round.
- **Hidden frames.** The joint origins `build_mount_setup` makes and the
  construction points `build_mount` adds for the profile's holes are
  hidden as they are made (their light bulbs off, as `set_visibility`);
  points a mount reuses keep their setting.
- Refused in words, with nothing changed: a component without bodies or
  with meshes only (`... needs a model with a solid to be mounted: a STEP,
  IGES or BRep file or a MitCad design; a mesh (STL, OBJ, glTF, 3MF) has
  no faces and holes to mount by`), a face that is not flat (`the mount
  face is flat; …`), and a round face with its own message (`the face
  picked is round: a component picked by a round face is mounted as a
  shaft into a hole, without a mount setup; click the hole to put it in`),
  a pick off the component, a hole not square to the face, no
  hole, a hole twice, a face name its frames use already.

### Mounting

`build_mount` (the query `build_mount_preview` takes the same fields and
changes nothing):

```json
{"cmd": "build_mount", "component": "Bracket",
 "at": {"occurrence": "O2", "geometry": {"body": "F5.b0", "face": "..."},
        "point": [20, 0, 500], "offset": 100, "from": "a"},
 "across": 0, "rotate": "90 deg", "flip": false,
 "hole": {"kind": "tapped", "depth": "first_wall"},
 "hardware": {"screw": "iso4762", "washer": true},
 "repeat": {"count": 5, "distance": 150}}
```

- `component`: a component of the design with its mount setup, by uid or
  name; its occurrence in the Build host that no joint places (one
  inserted at the origin) is the one placed, else a new one. A component
  mounted already is refused (repeat it, or mount a copy), and so is
  `setup` (`setup is for the preview only: give the component its mount
  setup first (build_mount_setup)`). `face` (its face frame) and `holes`
  (its hole frames) choose among its frames.
- **The default face and holes belong together.** A hole
  frame with a `diameter` belongs to a face frame when it lies in the
  face's plane (within 0.01 mm), its z is parallel to the face's, and no
  joint of the component lets the part it is on move against the face's
  part (joints with travel join them, and neither rigid groups, grounding
  nor joints without travel hold them together). So a hinge that lies
  flat is mounted by the holes of one leaf. Without `face` the component
  lies on the first face frame that has such holes; without
  `holes` it takes those of the face used. So a foot with a cylinder's face
  and a base lies on the base, by the base's holes, and the hole frame of a
  pin or a bore is no screw hole. With `holes` alone the
  face is the first one that has one of them. When no face frame has such
  holes, the first face frame and every hole frame with a diameter are
  used. A `face` given without holes on it while another face has them is
  refused (`the chosen mount face has no mount holes: choose the face the
  holes are on`). The preview, `build_mount`, `build_mount_edit` and
  Replace choose alike.
- `at`: the profile's side as Build's placements pick it (`occurrence`
  from the Build host, the side's face, the click), `offset` from `from`
  (`a`: the component's near face from end A; `b`: its far face from end
  B; `middle`: its middle from the profile's), or, without `offset`, the
  click (from end A). `side` names the side frame instead of the pick (a
  mount keeps it). A side with two or more slots takes the component
  centred across it; `across` (mm) moves it along the side's y. `rotate`
  turns it in quarter turns about the side's normal, `flip` end for end.
- The joint: a slider between the component's face frame and the side's
  frame, flipped (face to face), its slide bound to `from` as Build's
  side placements are (`build_edit` edits it; the assembly tools too),
  `angle` the turn, `x_offset`/`y_offset` the offset across; on rivet
  nuts `offset` the head's height.
- Per hole, in the profile's component, after the joint: a construction
  point (`coordinates` of the component's hole frame, 0, 0, 0) linked by
  its `datum_links` to the component's occurrence, and a Hole placed
  `at` that point with `plane` the profile's side frame (a flat face
  itself on a face; holes made in the assembly are its own, [Where the
  holes go](#where-the-holes-go))
  (`{"mount": "F5:mount(slot_x+_1)"}`): it starts on the side's face,
  square to it, into the profile. Linked geometry reads the placements at
  its own place in the timeline, so the holes follow the component when
  its joint is edited or it is dragged. The component must allow
  references from others (the default); else it is refused in words. A
  profile whose policy allows no references to others gets its holes in
  the assembly.
- `hole` and `hardware`: [Hole kinds and hardware](#hole-kinds-and-hardware).
- `repeat`: `count` mounts in all (at most 1000), each `distance` further
  along from the one before (towards end B from end A, towards end A from
  end B): the first the component itself, the others copies of it (Paste
  New), each its own component, joint, points, holes and hardware, their
  records' `set` the first; one undo step. The first mount's record keeps
  the `repeat` (`count`, `distance`), as `build_mounts` lists it in
  `mount`.
- **A hole past an end of the profile** (beyond its length and its bodies
  along the side) is refused, whatever its kind and depth: `a hole of the
  component lies past an end of the profile: choose another Offset`; of a
  repeat's copy `a hole of copy 10 of 10 lies past an end of the profile:
  choose a lower Count, a smaller Spacing or another Offset`, the copies
  counted as `count` does, the first mount 1. The preview, `build_mount`
  and `build_mount_edit` with `repeat` say the same. A hole within the
  profile's length that meets no wall (beside it) is refused as `the hole
  meets no wall of … there: choose Through or a distance`. With
  hole kind `none` nothing is cut, and a component past an end is only
  warned of.
- `copy: true` (Shift+Mount's next side): a component mounted already has
  its occurrence pasted as a new component, which carries its mount setup,
  and the copy is mounted with the fields, in one undo step; the answer's
  `component` is the copy. A component not mounted yet is mounted itself.
- `series`: a mounted component whose operation the mount joins, in the
  same undo step ([The mounts of one
  operation](#the-mounts-of-one-operation)); each mount keeps its own
  settings. Another component is refused in words.
- The answer: `{component, occurrence, joint, points, holes, hardware,
  copies, warnings}`; the record's `mount` keeps the fields (without the
  click) to mount again. One undo step `Mount <name>`.
- The Cut List lists the holes as the profile's machining (`at` the side
  frame of the Hole's placement); the linked points are not the profile's
  own features, so identical profiles stay grouped.
- `part_info` reads a mounted component's mount frames from its own
  joint origins (and those of the components it holds), so that Build's
  rules see it as a part.

### Hole kinds and hardware

```json
{"cmd": "build_mount", "component": "Bracket",
 "at": {"occurrence": "O2", "point": [20, 0, 500], "offset": 100, "from": "a"},
 "hole": {"kind": "rivet_nut", "rivet_nut": {"size": "M5", "head": "flat", "material": "steel"}},
 "hardware": {"screw": "iso4762", "washer": false}}
```

- **`hole.kind`**: `none`, `drill`, `tapped`, `slot_nut` or `rivet_nut`
  (an extensible list; when left out a slot nut where the hole lies over a
  slot, as connectors' holes, else a drilled hole). A drilled hole's
  `diameter` (the ISO 273 normal clearance of the screw size when left
  out: 5.5 is M5, a 5.5 mm hole), a tapped hole's `thread` (that size, its
  bore the thread's minor diameter D1, as the Hole command cuts it);
  `depth` `first_wall` (to where the hole's axis first leaves the
  profile's material), `through` or `distance` with `distance` (mm). Slot
  nut over no slot is refused.
- **The screw size**: `hardware.size` (`M10`) when given; else a
  `hole.thread` gives it (`M12x1.25` read as M12), also for a drilled
  hole's clearance and a slot nut; else the size the component's hole is
  a clearance of (`screw_size_for`, ISO 273: 5.5 mm is M5, 13.5 mm is
  M12). A size that is no ISO metric size is refused in words.
- **The first wall.** `depth` `first_wall` reads the hole axis's crossings
  with the profile in their order from outside the side: the second is
  where it leaves the first wall, whatever the faces' orientation (a
  tube's inner faces pointing into its material too). The third, where
  the axis enters the material again (a tube's far wall), holds a tapped
  hole's screw: its engagement is at most that distance less 1 mm (never
  less than the wall), and its length the next standard one up but no
  longer than its end 1 mm short of the far wall (else the longest
  standard one that is). A mount edited (`build_mount_edit`, and the
  preview of a mounted component) measures the first wall on the profile
  as it was before the mount's own first feature: its own holes are not
  walls it meets.
- **`hardware`** (optional): `screw` `iso4762`, `iso4017` or `iso10642` of
  MitCad's component library (`library`, `url`, `rev` name another),
  `washer` (ISO 7089; none under a countersunk head), `nut` (ISO 4032
  behind a drilled hole, its bearing face against the first wall's
  inside), `slot_nut` (a library part held by its `slot` frame, for Slot
  nut holes), `screw_part`/`washer_part` (another library's part, or one
  the design holds already by its `source`, with or without a `build`
  block, in the row given), `length` (mm), `size`. The length when left out: the
  component's wall at the hole (measured beside the hole, as connectors'
  walls are), the washer, then 1.5 d in a tapped hole, the slot nut's
  height, the rivet nut's reach, or the first wall and the nut behind a
  drilled hole, rounded up to the next of the standard lengths
  (`SCREW_LENGTHS`); a wall not found is a warning and no screw. Each
  piece is a fastener component on the hole frame, `added_by` the mounted
  component.
- **The screws' rows.** The ISO kinds take their parts library row of the
  size and the length worked out where the row exists, else the next one
  up that fits (ISO 4762 M10 starts at 16, M24 at 40); a `length` given
  takes its row or the next one up. A size the part has no row of leaves
  the screws out with a warning. A `screw_part` with a configuration table
  of rows named by size and length (`M5x16`, `M5 x 16`): the row of the
  size and the length worked out, else of that size the shortest that is
  long enough and stops short of a far wall, else the longest that does,
  else the shortest; a row of only the size (`M5`) as it is. A part with
  rows but none of the size is a warning and taken as given. The hole's
  `screw_length` is the row's length. A `screw_part` must have a `shaft`
  mount frame to be held by (its z along the shank, at the underside of
  the head) and rows of sizes and lengths, or one size and length its
  frame gives (the frame's `diameter` and `height`, a screw of one size:
  `height` is allowed on a shaft frame, its length from the frame to the
  tip). Any other is refused in words (`the chosen screw has no mounting
  frame or no sizes and lengths: choose another screw`), nothing changed.
  A screw of one size keeps its size and length: a hole of another size is
  a warning (`the chosen screw is 6 mm thick and the hole … is for M10: it
  is not resized`).
- **The slot nut chosen.** A `slot_nut` hole with `hardware` and no
  `hardware.slot_nut` gets the slot nut of the profile's system from the
  component libraries on this computer, as a connector's library names its
  nut: a `fastener` made for the profile's `system` (the pickers' rule of
  `library_build_candidates`) and held by a `slot` frame, in its row named
  by the screw size (`M5`), else one without rows whose name gives that
  size (`T-nut B8 M5`); the pickers' best first. Without one (a profile of
  no system, no such nut fetched) the hole gets the screw alone and a
  warning in words (`no slot nut of the profile's system in M5 is in the
  component libraries on this computer: ...`). The model reads the
  libraries through its resolver's `build_parts` (`LinkResolver`;
  `mitcad_model::library::LibraryBuildPart`: the library, url, version,
  component, name, `build` block and rows; a resolver that cannot list its
  libraries has none), which `mitcad-vcs` answers from the clones the
  pickers read, never fetching.
- **Rivet nuts** (`kind` `rivet_nut`, the rivet nuts of [Rivet
  nuts](#rivet-nuts)) in each hole of a profile without a slot there, such
  as a tube:
  - The size: `rivet_nut.size`, else the screw size the component's hole
    is a clearance of (`screw_size_for`, as Tapped: 5.5 mm is M5); a size without a rivet nut (M4 to M10) is refused
    in words. `head` `flat` (default) or `reduced`, `material` `steel`
    (default) or `aluminum`.
  - The hole: per hole, in the profile's component, a Hole of the rivet
    nut's mounting hole (`RivetNut::hole`, 7 mm for M5), naming it
    (`"rivet_nut": {"size": "M5"}`), no thread, `extent` `distance` the
    wall: through the first wall whatever `depth` says. The wall is
    measured under the hole as `first_wall` measures it, and
    `RivetNut::grip_for` chooses the shortest grip that holds it within
    0.01 mm; no grip holding it is refused in words, with nothing changed:
    `the wall is too thick for a rivet nut M5: it is 8 mm thick, and the
    rivet nut grips walls 0.5 to 5.5 mm thick; choose another size or a
    drilled or tapped hole` (too thin likewise). A hole over a slot is
    refused (`… a rivet nut needs a wall to grip: choose Slot nut there`),
    a hole that meets no wall too.
  - The component lies on the rivet nuts' heads: the mount's joint has
    `offset` the head's height (the highest head of its holes; 1 mm for an
    M5 flat head, 0.6 mm reduced), along the side's normal. Each linked
    point is on the hole frame's axis where it meets the side's face
    (`coordinates` 0, 0 and the lift along the hole frame's z), so that the
    Hole starts on the profile's face; `build_mounts`' out-of-date check
    reads the point's coordinates in the hole frame.
  - The rivet nut: per hole, whether `hardware` is given or not, the
    library component of its head (`RivetNutHead::component`:
    `rivet-nut-flat`, `rivet-nut-reduced`) in the row `RivetNut::row`
    (`M5 0.5-3 Steel`), of `hardware`'s library when it names one, else
    MitCad's component library; held rigidly by its `seat` frame (shaft,
    under the head, z along the body) on the component's hole frame moved
    by the lift onto the profile's face (a `frame_override` shift), not
    flipped: its body in the hole, its head on the wall under the
    component. A rivet nut the library cannot give is a warning (`the
    rivet nut of the hole … is left out: …`). It is hardware of the mount
    (`adds`, `added_by` the component), made anew when the mount is
    edited.
  - The screw (with `hardware`): of the rivet nut's thread, on the hole
    frame as the other kinds' screws; its length when left out the
    component's wall at the hole, the washer and the rivet nut's
    `screw_reach` (the head's height and the body's length: 12.5 mm for M5
    flat 0.5-3), the next standard length up: a 4 mm bracket on M5 flat
    rivet nuts takes M5x20.
  - The preview gives `lift`, and per hole `kind` `rivet_nut`, `drill`
    (the mounting hole), `depth` (the wall) and `rivet_nut` `{size, head,
    material, wall, grip, component, row, reach}`.

### The preview

`build_mount_preview` takes `build_mount`'s fields and changes nothing.

- **A component without its setup.** It takes `setup: {face, holes}`, the
  picks `build_mount_setup` would take, for a component that has no mount
  setup yet: the preview reads them as that setup, together with the
  mount frames the component has, as the mount will once the setup is made.
  A component that has its setup ignores it.
- **The move.** For a component already in the design it answers
  `moved`, the rigid move (three rows of four, as `world`) in the design's
  coordinates from where the component's occurrence is now to where the
  mount puts it, and `occurrence`, that occurrence's path from the root
  (`O1/O4`); an application draws the component's bodies there.
- **A mounted component** is previewed mounted again on its own occurrence
  with the fields given (all of them: the application sends what its panel
  holds, `side` the record's frame), as `build_mount_edit` would mount it,
  not refused as mounted already; `moved` is then the move from where it
  is now.
- **The ends.** `from_ends` `{a, b}` are the points End A and End B of
  `from` stand for, in the design's coordinates: where the profile's axis
  meets its end A, which offsets from `a` are measured from, and its end B
  (null for a profile without a length). They are the same whatever `from`
  is; Mount Component marks them in the view.
- **The holes.** With `first_wall`, each hole gives `crossings`, the
  distances (mm) along its axis from the side where it meets the
  profile's faces, in their order: the depth is the second.
- **A repeat.** With `repeat` (`count` 2 or more, `distance`) it says where
  each copy goes, as `build_mount`'s repeat mounts them, so that the
  application draws the copies before Mount: `copies`, one entry per copy
  after the first, in order, each with its `offset` (mm, from the first's
  `from`: the first's offset plus k times the distance, from end B too),
  its `side` and its `moved` (the rigid move, as the first's `moved`, from
  where the component is now to where the copy goes; left out when the
  mount makes a new occurrence). Without `repeat`, or with `count` 1,
  there is no `copies`. A count above 1000 is refused in words as
  `build_mount` refuses it. The copies are planned with the first's fields
  (its holes, hardware and setup picks), each at its own offset, so a copy
  that cannot be mounted there is refused as `build_mount` would refuse
  it.

```json
{"query": "build_mount_preview", "component": "Bracket",
 "at": {"occurrence": "O1", "point": [10, 1.5, 150], "offset": 100, "from": "a"},
 "hole": {"kind": "drill"}, "repeat": {"count": 3, "distance": 120}}
```

### Editing and keeping a mount up to date

- `build_edit` of a mounted component (`at.offset`, `at.from`, `rotate`,
  `flip`) mounts it again: its joint, points and holes edited in place
  (the same uids), its hardware made anew. `build_mount_edit` does so for
  all of its fields, the fields left out kept; null for `side`, `across`,
  `rotate`, `face`, `holes` and `hardware` clears what the record keeps
  (`side` is found from `at`'s pick again, no screws). The application's
  Mount Component panel sends `hardware: null` when Screws is turned off
  and `side: null` with a new side pick, and opens on any feature a mount
  made, loading it from `mount`. A mount done again (`build_mount_edit`,
  Replace's step) first moves its joint, points and holes after the
  component's own features when some of those come later (its setup given
  afterwards), in the same undo step.
- **A repeated set edited as one.** `build_mount_edit` with `repeat`
  edits the whole set, given any of its mounts:

  ```json
  {"cmd": "build_mount_edit", "component": "Bracket", "repeat": {"count": 4, "distance": 120}}
  ```

  `count` (1 or more, at most 1000) and `distance` (mm, a number or an
  expression), each kept when left out; a mounted component of no set
  becomes the first of one. The first mount is mounted again with the
  other fields given, then each copy k at the first's offset plus k times
  the distance (towards end B from end A, towards end A from end B), with
  the first's fields: the copies there edited in place (the same
  components, points and holes), more made as `build_mount`'s repeat makes
  them (Paste New), those no longer counted removed with what they added
  (`build_remove`). Count 1 leaves the first alone and drops its
  `repeat`. One undo step `Edit <name>`; the answer's `copies` lists the
  set, the first first. Without `repeat`, `build_mount_edit` edits the one
  mount. The application's Mount Component runs this command for its
  Count and Spacing.
- **A pattern of a mounted component.** `build_mount_edit` with `pattern`
  (and no other field) mounts a copy of the component wherever a pattern
  puts one (the application's Rectangular Pattern of a mounted component,
  app/COMMANDS.md, "Mount Component: copied with an array"):

  ```json
  {"cmd": "build_mount_edit", "component": "Bracket",
   "pattern": {"type": "circular_pattern", "objects": {"type": "components", "occurrences": ["O2"]},
               "axis": "z", "quantity": 4, "angle": 6.283185307179586}}
  ```

  - `pattern` is a Rectangular, Circular or Path Pattern or a Mirror
    definition of components (as `add_feature` takes it) whose objects are
    the mounted component's occurrence alone. The model works it out as
    the feature would place its copies, then takes the feature out again:
    no pattern feature stays in the timeline.
  - Each copy's face frame is where the pattern puts the component's face
    frame. It must land on a side of a profile placed with the Build tab: a
    side frame (a slot, a member's face or a side's middle) that it faces,
    on that side's plane (within 0.01 mm, the component's lift on rivet
    nuts included) and within the profile's body along it; of a side's
    slots and middle the one across which it is nearest the original's
    Across. The copy is then a Paste New of the component, mounted there
    with the original's fields: its own `side`, `at.occurrence` (the
    profile), `at.offset` from the original's `from`, `across` and `rotate`
    (in quarter turns; Flip kept), its own joint, linked points, holes and
    hardware. Each copy is checked to lie where the pattern put it (0.01
    mm).
  - Copies that all land on the original's own side, Across and turn, the
    k-th k times one spacing further along: Build's repeat,
    `build_mount_edit` with `repeat` `{"count": copies + 1, "distance":
    spacing}` (a Pattern on Path along the profile, or a Rectangular
    Pattern along it), editable as one set. Any others (a Circular Pattern
    about the profile's axis puts one on each side, a Mirror across a
    plane through the profile's axis one on the opposite side, across a
    plane of the frame one on the mirrored profile) are the original's set
    (each copy's `set`): `build_remove` with `set` takes them all;
    `build_mount_edit` with `repeat` on such a set is refused in words
    (`the copies of <name> were mounted by a pattern, not repeated along
    its profile: ...`).
  - Mirrored copies are the same component, not mirror images: the
    pattern's copy is made rigid as Mirror of components makes it
    (`component_pattern.rs`), and the copy is mounted turned so.
  - Refused in words, nothing changed: another feature type (`... not by
    box`), a pattern that fails or makes no copies of the component, a
    pattern of other components too, a copy that lands on no side of a
    profile (`copy 2 of Bracket lands on no side of a profile: ...`) or is
    turned off the quarter turns on its side, a copy in a set (`pattern
    the set's first mount`), a pattern that puts the copies of a repeated
    set's first mount elsewhere than along its profile.
  - One undo step `Pattern <name>` (`Edit <name>` when it is Build's
    repeat); the answer is `build_mount`'s, `copies` the original first.
- **Holes out of date.** A timeline step added after the mount that moves
  the component (a new joint, a Move feature) is not seen by its points.
  `build_mounts` lists the mount `out_of_date` with the `message` in words
  (`The holes of <name> are out of date: a later step moved it. Bring them
  along to cut them where it is now.`); `build_mount_refresh`
  (`component`) moves its points and holes to the marker, after that
  step, one undo step `Bring the holes of <name> along`; with `"set":
  true` those of every mount of its operation that is out of date (`Bring
  the holes of <n> mounts of <name> along`). The application marks such
  components and offers it (app/COMMANDS.md).
- `build_remove` of a mounted component takes its points, holes and
  hardware with it (as a connector's), and a joint on a frame of a
  component inside it.

### A mount dissolved or removed

The timeline shows a mount as one cell that Mount Component edits; a
mount edit writes over its joint, points and holes and makes its screws
again, so an application that edits one of them on its own dissolves the
mount first.

- **`build_mount_dissolve`** `{"component": "Bracket"}`: the mounted
  component's Build record (role `mounted`, its `adds` and `mount`) is
  dropped and everything the mount made is kept as it is: the component's
  occurrence and its joint, the linked points, the holes, and the screws,
  washers and nuts, each still a Build fastener of its own but not added
  by the mount (`added_by` cleared). Nothing in the timeline changes. One
  undo step, `Dissolve the mount of Bracket`. Refused in words for a
  component that is not mounted (`Bracket is not mounted by Mount
  Component: there is no mount to dissolve`). Afterwards
  `build_mounts` does not list it and `build_mount_edit` refuses it
  (`Bracket is no mounted component`).
- **`build_mount_remove`** `{"component": "Bracket"}`, the timeline cell's
  Delete: the mount goes and its component stays. Its joint, its linked
  points, the holes it cut into the profile and its screws, washers and
  nuts (as `build_remove` takes a part: its derived part and joint) go,
  with the features that depend on them; the component stays where the
  mount put it (its occurrence held there), with what is joined to it,
  without a Build record. One
  undo step, `Remove the mount of Bracket`, which brings everything back.
  Refused in words for a component that is not mounted (`Bracket is not
  mounted by Mount Component: there is no mount to remove`).
- **Which mounts**, for both: `"set": true` takes every mount of its
  [operation](#the-mounts-of-one-operation) (undo step `Dissolve the <n>
  mounts of <name>`, `Remove the <n> mounts of <name>`), `"set": false`
  that mount alone, the others staying joined as when it is taken out;
  left out, that mount with the others of its repeated or patterned set
  (`set`), and one of a series alone.
- Neither takes the setup frames or a copy's own features: a removed
  copy's mount leaves the copy, its features and its setup in the design,
  unmounted, and they are in no list of [The mounts
  listed](#the-mounts-listed).

### The mounts listed

`build_mounts` lists each mounted component with:

- `component`, `name`, `occurrence` (the component's occurrence in the
  Build host, as `at.occurrence` names a path from it), `joint` (the joint
  that places it), `mount` (the record's fields, with a repeated set's
  `repeat`; a shaft mount's with `kind` `shaft`), `out_of_date` and
  `message` (above). A set measured from end B whose stored copies lie
  towards end B although its `distance` is positive (older versions made
  such) has its `repeat`'s `distance` listed with the sign turned, the way
  the copies lie, so that editing the set keeps them there;
- `adds`: what the mount made, its construction points and holes (`F12`)
  and its hardware (`C5`); an application opens the mount's panel on any
  of them and loads it from `mount`;
- `features`: the features it added (the linked points first, then the
  holes; the application's timeline marks them while the mount is out of
  date);
- `hardware`: each part the mount added with its `component`, `name`,
  `part` (its derived part) and `joint` (the joint that places it);
- `set`: the lead of the repeated set or pattern it is in (null for none);
- `operation`, `operation_kind` and `breaks_spacing`: the [operation that
  made it with others](#the-mounts-of-one-operation) (null, null and false
  for a mount alone);
- `setup`: the mounted component's mount setup frames (its
  `mount:<frame>` joint origins, `build_mount_setup`'s or carried by a
  copy, in the component or a component placed in it, `F12`); a setup is
  listed in one mount only, the component's earliest in the timeline (a
  setup several mounts share is in the first's), and a setup with no
  mount is in no list;
- `component_features` and `copied`: for a mount that made its component
  (`copied` true for a copy `build_mount`'s `copy`, a repeat or a pattern
  pasted), the copy's own features: the run of its features right before
  the mount's own first feature in the timeline (its plate, its Base),
  without the setup frames; empty for a component mounted itself, whose
  own features are not the mount's. None of these is one of a mount's own
  features. The record keeps `copied` (a Build record's field, written by
  the mount that pasted the copy, cleared when Replace moves the record to
  another component).

The timeline's mount cell is a container for what one mount did: its
joint, `features`, `hardware`, `setup` and `component_features`. Nothing
here changes the design.

A feature's place: the `feature` query answers `index`, the feature's
place in the timeline the user sees, as `reorder_feature` takes it.

### Replacing Build and mounted parts

After `replace_component` re-pointed what held the old component, a Build
part's record moves to the replacement in the same undo step (the
Replace's label), with what it added: a connector's holes and fasteners
stay its own (the fasteners' `added_by` names the replacement). A placed
profile is different: a library's profile cut to length takes its place as
`build_edit` with `part` does it (*Replace Component*), and anything else
is no Build part, so that its record goes.

- **The mount follows.** A mounted component's replacement that is a
  component of the design made later on the timeline is first followed by
  the mount: its joint, points and holes move, in their order, after the
  replacement's last feature, so that they can read its frames (left where
  they are when another feature before that place uses them; Replace then
  says what to move).
- **Mounted again.** A mounted component is mounted again by the
  replacement's mount setup: its points and holes on the same hole frames
  (else in their order) are edited in place, the same uids with new
  diameters; more holes are added; a point or hole no longer needed is
  deleted unless another feature uses it, else kept and reported in
  `warnings`; the screws are chosen again.
- **A replacement without a mount setup** is refused in words (`<name>
  has no mount setup: pick the face it lies on and its mount holes, then
  replace again`), with nothing changed: the old component stays, unless
  `replace_component` takes `mount_setup`:
  - `"later"`: the replacement takes the Build record (and keeps the
    joint, points and holes as Replace left them), with the warning
    `<name> has no mount setup yet: ...`; the answer has
    `mount_setup_needed: true`. `build_mount_edit` on it once it has a
    setup mounts it again (the same points and holes, new diameters).
  - `{"face": ..., "holes": [...], "name": ...}`: picks on the
    replacement's bodies, as `build_mount_setup`'s; the setup is made on
    it in the same undo step and it is mounted again at once.
  - A replacement that has a setup ignores `mount_setup`. A replacement
    of the design (`with`) gets the picks' setup before Replace moves the
    mount after it; with `"later"` the mount moves after it without a
    setup.
- **A shaft mount** needs no mount setup: the record goes to the
  replacement with its joint as Replace kept it, without the old
  component's round face (its edit then uses the replacement's shaft
  frame, or a face picked anew).

Code: `core/model/src/document/mount_setup.rs` (`mount_setup`,
`mount_holes_on`, `mount_solid_check`, `has_mount_setup`),
`core/model/src/features/joint.rs` (`MountSpec::diameter`),
`core/model/src/build/mod.rs` (`BuildRole::Mounted`, `BuildRecord::mount`),
`core/model/src/build/part_info.rs`, `core/model/src/library.rs`
(`LinkResolver::build_parts`, `LibraryBuildPart`),
`core/model-build/src/mount.rs` (`MountBuild`: `plan_mount_component`,
`build_mount`, `build_mount_again`, `mounts_out_of_date`,
`build_mount_refresh`, `build_follow_replace`, `build_follow_replace_later`,
`build_mount_set_edit`, `build_mount_pattern`, `landing`; `screw_size_for`,
`screw_length`, `slot_nut_for`; `ProfileHole::RivetNut`, `RivetNutInput`,
`MountRivetNut`, `rivet_nut_for`, `plan_hole`, `past_end`,
`copy_refusal`, `rivet_nut_piece`,
`plan_hardware`'s reach, `hole_json`'s `rivet_nut`; `repeat_plans`,
exported as `mount_repeat_plans`), `core/model-build/src/mount_dissolve.rs`,
`core/model-build/src/mount_cell.rs` (`mount_folds`),
`core/model-build/src/cut_list.rs`, `core/model-build/src/connect.rs`
(`plan_remove`), `core/model-api/src/build.rs` (`mounts_json`,
`mount_preview_json`, `build_mount_edit`'s `pattern`),
`core/model-api/src/components.rs` (`replace_component`, `mount_setup`),
`core/model-api/src/lib.rs` (the `feature` query),
`core/vcs/src/library/mounts.rs`, `core/vcs/src/library/api.rs`
(`build_parts`). The mock kernel's `square_tube_walls`
(`core/model-testkit`) reads long boxes as square tubes for
`segment_crossings`. Tests, in `core/model-tests/build-frames/src/`:
`mount_component_4345_tests.rs` (a bracket with four 5.5 mm holes on a 40
mm profile: the joint, linked points and holes in order, the record, the
Cut List; Tapped at M5's tap drill; the preview; an edit that moves the
holes and keeps their uids; Remove; a repeat of three, each with its own
holes, one removed; Replace by a bracket of 6.6 mm holes edits them in
place, by one without a setup refused with nothing changed; screws in
every hole; refusals in words; the screw size and length rules),
`mount_rivet_nut_4373_tests.rs` (a bracket with four 5.5 mm holes on a 40
x 40 tube with 2 mm walls: the preview, 7 mm holes 2 mm deep naming the
rivet nut at points on the tube's face, four `M5 0.5-3 Steel` rivet nuts
seated on the face under the bracket lying on their heads, four M5x20
screws, the mount not out of date; the reduced head and aluminum's rows
and reach; an 8 mm wall refused in words with nothing changed; the screw
lengths), `mount_component_4374_tests.rs` (a bracket of two 6.6 mm holes
over a B8 profile's slot gets the test library's B8 T-nut in M6 under
each, on an I8 profile the screws and the warning; three brackets 100
apart edited to four 120 apart, then two, and a copy's edit of the
distance; Replace by a plate without holes set up later, its holes added
and the mount made again in place, without `later` refused; a Circular
Pattern about a standing p40's axis mounts one bracket on each side, the
holes' middles at (±20, 0) and (0, ±20), 120 up, one undo step, its set
not edited as a repeat; a Mirror across YZ one on the x- side; a Pattern
on Path along the x+ side three 100 apart as Build's repeat, then edited
as one set; a quarter turn about Y refused, nothing changed;
`build_mounts`' joint and eight features, a point moved before the joint
out of date until `build_mount_refresh`), `mount_edit_4533_tests.rs`,
`mount_dissolve_4578_tests.rs`, `mount_cell_4578_tests.rs`,
`mount_repeat_4606_tests.rs` (three from end A at 100, 100 apart: copies
at 200 and 300, each moved 100 more along the standing profile; from end
B at 300: 400 and 500, towards end A, as are the copies of a set's edit and
of a pattern; a set stored with its copies towards end B stays there when
edited; count 1 none; the mount then puts them there; 1001
refused), `mount_past_end_7311_tests.rs` (a plate 69.85 long on a tube
1000 long: ten from end A at 50, 100 apart, and five from the middle, 200
apart, refused with the copy's number by the preview, the mount and the
set's edit; the first past an end; a hole beside the tube),
`mount_face_holes_6095_tests.rs` (a plate with two face frames,
the second with the holes, and a pin's hole frame: mounted, edited and
taken by Replace on the second with its four holes; `face` and `holes`
given win; a component with one face as before; of a hinge's two leaves in
one plane the first with its own holes, all of them when the joint has no
travel);
`cli.build_mount_end_b_sides` (three from end B on each of the four sides
of a tube joined from another's side, the real kernel: centred on the side,
every hole through the near wall) and `cli.mount_end_b_reported` (the
fifth tube of a reported frame);
`cli.pneumatic_cylinders_library` (the library's foot and flange on a
profile without a setup step); `cli.build_mount_mesh_refused`
(`tools/cli/tests/build_mount_mesh_refused.json`, the real kernel: a
block written to STL and read back into a component is a mesh, and its
mount setup is refused in words).

## Mount Component: a shaft into a hole

A component mounted by a round face, a rod, a pin or an axle, goes
coaxially into a hole of any body of the design (a profile's, a plate's, a
bearing's bore in an imported component). Nothing is cut and the hole's
component is not changed; the mount is one joint in the Build host.

| Command | Fields | Result |
|---|---|---|
| `build_mount_shaft` | `component`, `shaft`, `hole`, `depth`, `joint`, `angle`, `clearance`, `flip`, `series` (below) | as `build_mount`'s: `component`, `occurrence`, `joint`, empty `points`, `holes` and `hardware`, `warnings`; one undo step `Mount <name>` (`Edit <name>` when it mounts a shaft mount again) |

| Query | Fields | Result |
|---|---|---|
| `build_mount_shaft_preview` | `build_mount_shaft`'s fields, and `point` (top level: the pointer, in the Build host) | the shaft mount previewed without changing the design: `component`, `name`, `kind` `shaft`, `placed` (whether a hole places it), `placement` (`origin`, `x`, `y`, `z` in the design), `shaft_diameter`, `hole_diameter`, `hole_length`, `blind`, `depth`, `mouth` and `inward` (in the design), `joint`, `warnings`; `moved` (the move from where the component is drawn now, as rows) and `occurrence` (its path from the root) when it has an occurrence in the Build host. With no `hole` and a `point`, the shaft's ghost with its tip at the point, turned as it is now |

```json
{"cmd": "build_mount_shaft", "component": "Rod",
 "shaft": {"body": "F4.b0", "face": "F4:side0"},
 "hole": {"occurrence": "Block:1", "geometry": {"body": "F2.b0", "face": "F3:wall"},
          "point": [20, 203, 1]},
 "depth": 10, "joint": "revolute"}
```

- `component`: the component to mount (uid or name). A component mounted
  as a shaft already is mounted again: the edit (one undo step
  `Edit <name>`, the same joint edited), its `shaft` and `hole` kept from
  its record when left out, the other fields as given (their defaults
  when left out). A Build part or a component mounted on a profile is
  refused in words.
- `shaft`: the shaft's round face on the component (a cylinder face with
  the material inside; a hole's wall is refused in words). Its tip, the
  end that goes in, is the end its axis points to; `flip` takes the other
  end. Left out: the component's `shaft` mount frame (`docs/libraries.md`,
  *Mount frames*: on its axis where it bears on the hole's rim, z towards
  its tip), refused in words when it has none.
- `hole`: `occurrence`, the path from the Build host to the hole's
  component (`""` for the host's own bodies); `geometry`, the hole's round
  wall (a cylinder face with the material outside) or its rim (a round
  edge); `point`, the click in the Build host's coordinates. A wall opens
  at the end past which its body has no material (probed one radius past
  each end of the wall on its axis, so that a drill point counts as
  closed): a blind hole from its open end; a hole open at both ends at the
  end nearer `point` (without it, the end its axis points to). A rim opens
  where it is, into the round wall of its diameter it bounds, else away
  from the flat face it lies on. A hole in the component mounted itself
  is refused in words. A hole's mount frame goes too, by its joint origin
  in `geometry` or by its name in `frame` ([Placing on a hole
  frame](#placing-on-a-hole-frame)).
- `depth` (mm or a text with its unit): how far the tip goes into the
  hole past its mouth; 0, the default, puts the tip's end flush with the
  mouth; negative leaves it out by that much.
- `joint`: `revolute` (the default: the shaft turns freely about its
  axis) or `rigid`; `angle`, a rigid joint's turn about the axis (a
  number in radians, or a text with its unit).
- `clearance` (mm, 0.5 when left out): how much smaller than the hole the
  shaft may be without a warning.
- `series`: a mounted component, on a profile or as a shaft, whose
  operation the mount joins in the same undo step ([The mounts of one
  operation](#the-mounts-of-one-operation)). A shaft that is in that
  operation already stays the one mount it is, one of another operation
  leaves that one. Another component is refused in words; the preview does
  not read it.
- `point` (top level): the preview's only, refused by the command.

The joint: side `a` on the shaft (the round edge at its tip, else a fixed
frame there; with the shaft frame, that frame), side `b` on the hole (the
round edge at its mouth, else a fixed frame there, in the hole
component's coordinates), so that both follow their geometry's edits;
`offset` the depth and `flip` set so that the tip's way points into the
hole along its axis.

Warnings (answer `warnings`, in words; the mount is made): the shaft larger
than the hole (`The shaft (Ø8 mm) is larger than the hole (Ø7.8 mm): it
does not fit.`), smaller by more than the clearance (`The shaft (Ø8 mm) is
2 mm smaller than the hole (Ø10 mm), more than the clearance of 0.5 mm.`),
deeper than a blind hole (`The shaft goes 5 mm deeper than the hole, which
is 15 mm deep.`). With the shaft frame, its `diameter` (when it gives one)
is the shaft's.

The record: the component's Build record (role `mounted`) keeps the joint
and no `adds`, its `mount` the fields with `kind` `shaft`
(`build_mounts`' `mount.kind`). `build_mounts` lists it, the timeline's
mount cell holds its joint, `build_mount_dissolve` and `build_mount_remove`
take it as any mount, also in an operation of several, where a shaft
mounted again stays. `build_mount_edit` (and Build's edit of a mounted
component) mounts it again with the fields given over its record's
(`hole`, `flip`; a profile mount's field is refused in words: `a shaft
mount is changed by its shaft, hole, depth, joint, angle, flip and
clearance`). A repeat or a pattern of a shaft mount is refused in words.
Replace Component of a shaft-mounted component needs no mount setup
([Replacing Build and mounted
parts](#replacing-build-and-mounted-parts)).
`build_mount_setup` refuses a round face, pointing here ([Mount
setup](#mount-setup)).

Code: `mount_shaft` and `shaft_hole` in
`core/model/src/document/mount_setup.rs`; `core/model-build/src/mount_shaft.rs`;
`build_mount_shaft` and `mount_shaft_preview_json` in
`core/model-api/src/build.rs`. Tests:
`core/model-tests/build-frames/src/mount_shaft_4605_tests.rs`; the UI test
`app.ui-windows-build-mount-shaft`
(`tools/ui-scripts/build-mount-shaft.mitcad-ui`).

## Paths on another component

A Pipe's path, a Sweep's (and a Surface Sweep's) path, guide rails and
auxiliary curve, and a Loft's centre line, rails and auxiliary curve may
run along curves of another component: a curve feature (`{"feature":
"F12"}`, a linked skeleton's Curve Through Points among them), a 3D
sketch's curves (`{"spatial_sketch": "F8", "curves": [...]}`) or a
sketch's curves. Each such sketch or curve feature is named, with the
occurrence it was picked at, in the feature's `datum_links`, as a Curve
on Face's ends ([Curve on Face's ends at other components'
curves](sketch-3d.md#curve-on-faces-ends-at-other-components-curves)) and
a construction feature's datums are:

```json
{"type": "pipe", "path": {"feature": "F12"}, "size": 4,
 "operation": "new_body", "datum_links": {"F12": {"source": "O1"}}}
```

- The curves are read in their component and moved into the feature's
  coordinates by the placements at its point of the timeline: a curve
  feature's as `{"feature": ...}` reads it through the link, a sketch's or
  a 3D sketch's curves by the sketch's link (`CurvePath::resolve_linked`).
  So the path follows that component's changes (a skeleton's parameters
  after Update Link, opening the design) and its occurrence's moves.
- The link is the sketch's in the whole feature: a Sweep's `curves` and
  `profile_curves`, and a Loft's sections of curves, areas curves bound and
  points, of a sketch linked for a path lie where the link shows them, as
  the path does (`SketchCurves::curves_in_place`); a `portions` point (`at`)
  is in the coordinates of the sketch's component and moves with them. A
  profile takes its own `link`; one of another component without it is seen
  through the sketch's link here. A sketch no path runs along is still
  refused for them, as below. A Perpendicular end of a loft at curves of a
  linked sketch on a curved face leaves that face, on its body in the other
  component, and the loft preview's connection lines run between the
  sections where the link shows them. Tests:
  `core/model-tests/links/src/swept_curves_7076_tests.rs` (mock kernel: each
  feature made in the sketch's component and through its occurrence, moved
  and turned) and `linked_profile_curves_7079_tests.rs` beside it (both
  components moved and turned, a Perpendicular end, the preview).
- Without the link a curve of another component is refused (`Spline1 is
  in Skeleton; a feature of Part cannot use it`); a link of a sketch or
  curve no path of the feature runs along is refused (`the feature links
  a sketch or curve of another component that none of its paths runs
  along`); a link whose occurrence shows another component fails the
  feature, as other links do.
- The field is left out for paths of the feature's own component.
- A Sweep's `profiles` region and a Loft's `profile` section of another
  component's sketch, given without a `link` of their own beside a path
  that `datum_links` links to the same sketch, get that link when the
  feature is added or edited, and when a design saved so is opened: the
  region lies where the design shows the sketch, as the path does, a
  surface sweep's `curves` beside it too, and the `feature` query shows the
  `link` on the region. From then on it is the region's own link. A
  region of the feature's own component's sketch gets none and stays where
  it is, also where a path runs along that sketch seen at another
  occurrence of the component. A loft that would have one region as two
  sections so is refused (`section 2: it is listed more than once`); a
  design saved with one opens, both sections at the one place.
- The operations that move occurrences, features or components carry the
  links as a construction feature's `datum_links`: copies, an occurrence
  moved to another parent, Move Features into a Component, Replace with a
  Link (refused while a path runs along curves inside the replaced
  component) and Discard History, Replace Component (re-pointed through a
  replaced occurrence as other picks are). Save Component as Design and
  Edit in Place make a path along curves outside fixed curves
  (`fixed_curves`) where the link shows the curves now (`… : its path
  along Skeleton:1, frozen at its current geometry`), its link gone: a
  curve feature's curve, and a sketch's or a 3D sketch's
  curves, the same pieces in the same order and direction as the path
  takes them (`CurvePath::resolve_from`). A path whose curves have no
  result, or hold a piece no fixed path holds, stays as it is and is listed
  as left out with its reason (`… : its path along Skeleton:1, left out:
  its curves have no result to freeze`).
- Where a Sweep or a Loft takes more of a linked sketch than a path (a
  Sweep's `curves`, `profile_curves` and profiles without a `link` of
  their own, a Loft's sections of the sketch), Save Component as Design and
  Edit in Place copy the sketch where the link shows it, as they copy the
  sketch of an extrusion's profiles ([Profile links through copies, moves,
  saves and
  replacements](sketch-projections.md#profile-links-through-copies-moves-saves-and-replacements)):
  the feature picks its path and all of these in the one copy, without a
  link, and `references` lists a `profile` and a `path`. Features that read
  a sketch through the same link take the same copy. A wall named after the
  sketch's curves (`F5:side(s4.c1)`, a profile of curves of several
  sketches) is named after the copy's in the features after it. A 3D
  sketch, a curve feature, or a sketch on a curved face cannot be copied:
  the feature stays as it is and both are listed as left out with the
  reason (`… : its profiles of Frame:1, left out: only a 2D sketch can be
  copied`).
- A path or profiles left out refuse Save Component as Design: the feature
  would name a sketch or a curve the new design does not have. The refusal
  (the query's `blocked`) has the line of each with its reason: `Part
  cannot be saved as a design: Sweep1: its path along Frame:1, left out:
  …; edit them to refer to geometry inside it first`. Edit in Place lists
  them in `in_place_notices`.
  Tests: `core/model-tests/links/src/save_swept_curves_7081_tests.rs`.
- The Pipe, Sweep, Loft, Surface Sweep and Surface Loft panels write the
  links for a path, a guide rail, a rail or a centerline picked in another
  component's occurrence and keep them when such a feature is edited, also
  the link of a Sweep's, a Surface Sweep's or a Loft's auxiliary curve,
  which the panels keep without showing it (`app/commands/PathLinks.hpp`).
- The fixed curves of a frozen path are named `fixed1`, `fixed2`, ... by
  their place, not after the curves they stand for. The faces and edges
  of a Pipe, Sweep or Loft are named after its section's or profile's
  sides and its caps, never after its path's pieces, so a later feature
  that picked one of them finds it in the saved design under the same
  name.

Code: `features/path.rs` (`CurvePath::resolve_linked`,
`FeatureDef::path_links`, `check_path_links`), `features/pipe.rs`,
`features/sweep.rs`, `features/loft.rs`, `document/path_links.rs`.
Tests: `core/model-tests/links/src/skeleton_curves_5436_tests.rs`
(`a_pipe_along_a_linked_spline_follows_the_skeleton`: a Pipe along a
linked skeleton's spline Curve Through Points, the link turned and moved,
through a parameter change, opening, Update Link, a move of the link and
save and reopen, refused without the link;
`a_face_of_a_pipe_on_a_frozen_path_is_found_after_save_component`), and the app's unit
test `path_links_edit`. Regions without a link:
`document/profile_links.rs` (`DocState::link_profiles`,
`link_saved_profiles`), tests in
`core/model-tests/links/src/linked_profile_regions_7083_tests.rs`.

## Linked parameter of a driven dimension

A design linked for its sketches (a design of common parameters,
[skeletons](solid-features.md#linked-designs-without-bodies)) brings its
sketches in as fixed geometry, without their dimensions. A driven dimension
that measures a circle or an arc projected from one of them with Projection
Link on names the parameter that drives that curve in the linked design:
the `parameters` query gives its row
`source_parameter` (the parameter's exact name there) and
`source_component` (the linked component's name), and Edit Parameters
shows `from <name>` beside the local name, in TextSecondary, with the
whole text in the Name cell's tooltip (`d1 measures Tube_Diameter of the
linked component Common`). The local name stays the parameter's; only it
is renamed, and the dimension's value, expression and comment are as
before.

```json
{"query": "parameters"}
```
```json
[{"name": "d1", "kind": "reference", "owner": "F4", "value": 30.0,
  "source_parameter": "Tube_Diameter", "source_component": "Common", "…": "…"}]
```

- **Found by the geometry, never by the value.** The driven dimension
  (radius, diameter, arc length or arc angle of one curve) measures a curve
  that exactly one projection of its sketch made, as that projection's only
  curve; the projection's source is a curve of a sketch of a linked
  component, seen through an occurrence of that component; the link's record
  names the design's sketch that sketch stands for; and exactly one
  parameter drives that measure of that curve there (one or more active
  driving dimensions of the same kind, all with that parameter). A
  projection of a curve that comes out as a circle or an arc lies in a plane
  parallel to the source's, so the measure is the same on both. The source's
  dimensions and constraints are not brought in.
- **Nothing is named** for a projection whose source is gone, or that keeps
  its last geometry (its follow report), for Projection Link off (the record
  in `unlinked_projections`), for a curve the linked design lost (kept for
  the projection, `gone`), for a curve with no driving dimension of that
  measure or with several naming different parameters, for a section, for a
  driven dimension of anything else and for every other parameter.
- **When it is read.** The design's driving dimensions are read with it:
  on insert, Update Link, Update All Links and Edit in Place, kept in the
  link's record in memory (`LinkedReference::dimensions`), never in the
  file. Opening the design reads them from the linked file when it is the
  revision the link holds (its digest), so projects saved by earlier versions
  name them too; a file that cannot be read, or that changed and was not
  taken, names nothing. A parameter renamed in the linked design shows its
  new name once the link takes the file again, also when no value changed;
  Undo of that Update Link shows the old one.
- **While a formula is built.** The
  formula fields read the same two fields: an expression field's
  suggestions and fx list, Edit Formula's completions and the view's
  dimension labels show `from <name>` after the local name, and the help of
  a reference already in a formula (the field's tooltip, Edit Formula's
  inspected part) adds the sentence. A reference is the `formula_help`
  answer's `selection` when that is exactly one of its `tokens` of kind
  `name` (a `LET`'s own name is `local`), looked up by that name in the
  `parameters` answer, never by value. Only the local name is put into the
  formula ([app/COMMANDS.md](../../../../app/COMMANDS.md#linked-parameters-while-a-formula-is-typed-mitcad5898)).

Code: `core/model/src/document/link_parameter_names.rs`
(`source_dimensions`, `Document::linked_source_parameters`,
`read_link_source_dimensions`), `document/link_references.rs`
(`reference_read`, `plan_reference_update`), `assembly.rs`
(`SourceDimension`), the `parameters` query in `core/model-api/src/lib.rs`,
`app/browser/ParametersDialog.cpp` (`NameDelegate::paint`, `addRow`) and
`app/browser/ParameterColumns.cpp` (`widestCellText` counts the text in).
Tests: `core/model-tests/links/src/skeleton_links_3537_tests.rs`
(`a_skeleton_drives_a_part_and_an_assembly_through_updates_and_reopening`:
two parameters of equal values each by its own name, a local circle of the
same size by nothing, a rename and Update Link with its undo, save and
reopen, Projection Link off and on, a circle the design lost), the app.unit test `parameterColumnsTests`
(`sourceTextTests`) and the UI test
`tools/ui-parameter-linked-source-reported-test.sh` (both layouts).

## The index of a library

A library may have a file `mitcad-library-index.json` beside its manifest
with what the lists read from its designs (the format:
[docs/libraries.md](../../../../docs/libraries.md#the-index)). The library
command `library_index` ([Library commands](#library-commands)) writes it:

```json
{"cmd": "library_index", "dir": "/home/me/my-parts"}
```
```json
{"dir": "/home/me/my-parts", "id": "my-parts", "file": "mitcad-library-index.json",
 "ok": true, "designs": 12, "bytes": 9120, "errors": []}
```

- `designs`: how many designs it has, `bytes`: its size. When a design
  cannot be indexed, `ok` is false, `errors` says which and why, and no
  file is written.
- `library_show`, `library_search` (`part_number`), `library_configure`,
  `library_build_candidates`, the `installed_libraries` query and the
  Build parts a feature chooses by itself (Mount Component's slot nut)
  read a component's table, options, form fields, part numbers and parts'
  frames from the index of the version they read. Their answers are the
  same as without it. An entry is used only while the version's design is
  the one it was made from (by the id git gives the file); else, and in a
  version without an index or with one of a newer format, the design is
  read. `insert_component`, `update_library_parts` and `library_diff` read
  the designs.
- `library_check` has an error when the index does not match the designs
  or cannot be read. `library_add` writes the index again with the design
  it adds, in a library that has one (`written` lists it).
- `library_submit` sends the index with the library's other files.

Code: `core/model-commands/src/file/choices.rs` (`design_choices`: the parameters
and the table of a design as a design file without features),
`core/vcs/src/library/index.rs` (the file) and
`core/vcs/src/library/kept_designs.rs` (`Designs`, through which the lists
read a component's design, each once for the last few versions,
[docs/libraries.md](../../../../docs/libraries.md#what-is-kept-of-a-version)).
Tests: `core/vcs/src/tests/library_show_7269.rs` (one component asked, what
is read again and what not),
`core/vcs/src/tests/library_index_6102.rs` (the answers with and without
an index, an index and a design changed after it, `library_add`, a design
that cannot be read), the unit tests of `choices.rs`,
`core/cloud/src/tests/libraries.rs` (the index sent) and the ctest
`cli.library-parts` (`library index`).

## Linked designs and the result store

Reading a linked design evaluates its timeline. With a [result
store](core.md#result-store) on the document that reads it, the reading
takes the linked design's results from the store and writes what it
evaluated there, as opening that design alone does, so a linked design
that changed is not built again feature by feature each time the design
that uses it opens.

- **Which readings.** Every reading of a linked design: `update_links`,
  `update_link` and `link_update_preview`, an insert, Edit in Place taken
  back, `link_parts`; of a plain link, chosen parts, an envelope, a design
  linked with its components, one linked for its sketches and construction
  geometry, and a design read for its mount frames. A linked design whose
  file did not change is not read, and `run --open --keep-links` reads none.
- **The same results.** The store finds a result by the feature and what
  it read, not by the file, so the results stored when the linked design
  was opened alone fit, and the other way round. The reading starts as
  opening the design does, with what its file keeps of its edges.
- **What is written.** At once after the evaluation, by the rules of
  `Document::persist_results`: results that took at least 100 ms
  (`Document::set_linked_min_time`; the bridge's `set_linked_min_ms`, which
  `mitcad-cli --persist-min-ms` and the application set) and the quick ones
  worth storing, marked with the linked file's name. A cancel stops the
  reading, also between two writes.
- **What it took.** `update_links` answers `linked_designs`: `reads` (the
  evaluations of a linked design; one design may take more than one), the
  features `restored` from the store and `evaluated`, the results `stored`
  with their `bytes`, `errors` (why results could not be written) and `ms`
  (restoring, evaluating and storing). All are 0 when no linked design was
  read. `mitcad-cli` adds them to its `Result store:` line and the
  application logs them (`Linked designs of asm.mitcad: restored 23, …`).
- Without a store every reading evaluates the whole design. A derived
  part's design (a library part linked with options) is evaluated as part
  of that feature, without the store.

Code: `core/model/src/document/linked_results.rs` (`Document::linked_read`,
`LinkedWork`), `Cache::for_design` (`core/model/src/recompute.rs`),
`useResultStore` (`app/framework/ResultCache.cpp`: the application gives a
document its store before its links are followed). Tests:
`core/model-tests/assembly/src/linked_store_6131_tests.rs` and the ctest
`cli.linked_result_store`.

## Order lists

The Bill of Materials as one supplier's order: a line per article with its
pieces summed over the whole design, the parts that wait for a choice
between several articles, the articles that wait for their packs (of a
supplier whose part numbers mean packs), and the parts to buy that the
supplier does not sell. Nothing is ordered or sent.

| Query | Fields | Result |
|---|---|---|
| `order_list` | `supplier` (an id or a name of a supplier; left out: of `shops` the one that sells the most of the parts, else of all); `shops` (the ids of the suppliers bought from); `region` (`FI`: the articles and links of that region; left out: every article, no links); `packs` (`[{"part_number", "packs", "pieces"}]`: the packs to order of a supplier whose part numbers mean packs, below); `pack_suppliers` (ids or names of further suppliers whose part numbers mean packs, for one that MitCad's list does not have); `kind`, `bom_structure`, `view` as `parts_list` has them; `form` (the id of one of the answer's `forms`) and `file_name` (without a type; `order` when empty) | `supplier` (`id`, `name`, `parts`: how many of the parts it sells, `numbers_are_packs`; null when no supplier sells any), `region`, `suppliers` (those to choose from, the most parts first), `lines`, `unresolved`, `left_out`, `totals` (`lines`, `pieces`, `unresolved`, `left_out`), `forms` (`id`, `name`, `extension`), with `form` also `files` (`name`, `text`) |

- **`lines`**, in the parts list's order: `part_number` (as the library
  writes it, `0084 6 20`), `shop_part_number` (in the shop's form,
  `00846  20`: what is ordered; keep it a text), `designation`,
  `material` (the article's material and finish), `pieces`, `pack` (the
  pieces in a pack by [My Part Numbers](#my-part-numbers); null when they
  do not say), `packs` (the packs to order, below; null while they are not
  known, and for a supplier whose part numbers are pieces), `unresolved`
  (true while the line waits for its packs),
  `product_url` and `shop` (or null), `parts` (`name`, `pieces`) and
  `choices` (of the parts whose article was chosen, as `choice` below).
- **Packs.** The quantity to order is `pieces`, but where the `supplier`
  has `numbers_are_packs` it is `packs`: its part number means a pack, and
  25 pieces are not 25 packs. The libraries record no pack sizes, but the
  user's own list may have the article's Pieces in Pack
  ([My Part Numbers](#my-part-numbers)): `packs` is then the `pieces`
  divided by that `pack`, rounded up (25 pieces in packs of 10: 3). Packs
  given with the request come before that number, and are needed where the
  list has no pack (the product page tells it): `packs` with the article's
  `part_number` (as the library or the shop writes it), the `packs`, and
  optionally the `pieces` they are for. With `pieces` they count only while
  the line has as many. 0 packs keep the line waiting, also where the
  user's list has its pack. Packs of another article, or of a supplier
  whose numbers are pieces, are not used. A line without packs is
  `unresolved`: never order it by its `pieces`. The packs are not kept with
  the design.
- **`totals`**: `lines` and `pieces` are those ready to order;
  `unresolved` counts the parts that wait for an article and the lines
  that wait for their packs.
- **`unresolved`**: a part with several articles of the supplier and none
  chosen: `designation`, `name`, `pieces` and `choice` (`name`, `owner`,
  `set`, `key`, `articles`: each `part_number`, `shop_part_number`,
  `material`). An article is never chosen silently. Choose one with
  `set_property` of the `owner`, `set` (`Order Articles`), `key` (the
  supplier's id) and the article's `part_number` as the `value`; it is
  kept with the design. `remove_property` takes the choice away. A choice
  the library no longer has counts as none.
- **`left_out`**: `designation`, `pieces`, `supplier` and `part_number`
  (as far as the part says), `parts` and `reason`: `not_sold` (the
  supplier has no article of it), `no_part_number` (it names the supplier
  without a number), `cut_to_length` (a build profile: its pieces are no
  count of articles), then with `codes` when its supplier has codes for the
  machining of its ends: each `code`, `name` and `pieces`, of all its pieces
  ([Connections](build.md#connections)).
- **Which article.** A component's own `Supplier` and `Part number`
  (Property Sets, both of them) when they name the supplier, and a
  purchased item's; then the `supplier_parts` of the library row; then
  the `supplier` and `part_number` the library names for the whole
  component. An own part number without an own supplier is the project's
  numbering and no article.
- **Which parts.** Those whose BOM Structure is Purchased, purchased
  items, and any that names a supplier; not a Reference or a Phantom.
- **`files`**: the list in the supplier's upload form, more than one
  (`order_1.csv`, `order_2.csv`) when it is longer than the form's
  `line_limit`. The forms are data in `mitcad_model::supplier_shops`
  (`upload_forms`); one whose quantity is not known to count pieces or
  packs is not in `forms` and is refused, and so is one that counts pieces
  for a supplier whose part numbers mean packs. No file is written while a
  line waits for its packs.

```json
[{"query": "order_list", "supplier": "wurth", "region": "FI"},
 {"cmd": "set_property", "owner": "C5", "set": "Order Articles", "key": "wurth", "value": "0096 6 20"},
 {"query": "order_list", "supplier": "Acme", "pack_suppliers": ["Acme"],
  "packs": [{"part_number": "R-4", "packs": 3, "pieces": 25}]}]
```

A supplier that sells none of the parts and names none of them, a region
that is no code and a form the supplier does not have are refused in
words.

**Rows of several designs.** `parts_list` with `order` (true) adds
`order_parts` to each row: the parts it stands for with their quantities
in the whole design, their articles and choices, whatever the view and
`group_identical`. The library command `order_list` (`library_command`)
takes such `rows`, each with its `design` (a name) and `design_path` when
they come from several designs, with `supplier`, `shops`, `region`,
`packs`, `pack_suppliers`, `form` and `file_name`, and answers as the
query; a `choice` then has its `design_path`, and `parts` and `unresolved` their `design`. The Bill of
Materials window makes its list this way from the rows it shows.

Code: `core/model-leaves/src/order_list.rs` (`order_list`, `GivenPacks`,
`upload_files`), `core/model-commands/src/document/order_parts.rs`
(`Document::order_part`), `core/model-api/src/order_list.rs`,
`core/vcs/src/library/api.rs`. Tests: `core/model-leaves/src/order_list.rs` (the
rules, the packs, the files split by a test form's line limit),
`core/model-tests/links/src/order_list_6166_tests.rs` (the query on a
design), `core/vcs/src/tests/library_rows.rs`
(`an_order_list_by_packs_waits_for_the_packs`), the app.unit test
`orderListTests` and the UI test `tools/ui-order-list-test.sh`.

## Community votes and reports

A component of the Community library of MitCad Cloud
([Library Manager and the Community library](#library-manager-and-the-community-library))
is voted up or down and reported by these commands (`cloud_command`,
`core/cloud`, `mitcad_cloud::library_votes`; the answer rules
of [MitCad Cloud](documents.md#mitcad-cloud)). `library` and `component`
are the ids of the catalog's card (`library.key` and `key`).

| Command | Fields | Answer |
|---|---|---|
| `library_component` | `service`, `library`, `component` | the service's `Component`: the catalog card's fields with `ups`, `downs`, `my_vote` (1 up, -1 down, 0 none or without an account), `open_reports`, `verified`, and its `description`. Public: no account needed. `not_found` for a component the library's current version does not have |
| `library_component_vote` | `service`, `library`, `component`, `value` (1 up, -1 down, 0 takes the vote back) | `ups`, `downs`, `score`, `my_vote` after the vote; one vote per account and component. `signed_out` without an account, before anything is sent. The service's refusals are `forbidden` with its own words and `detail.code`: `own_library`, `email_unverified`, `account_too_new` (`detail.details.vote_from`, when it can vote); `too_many_requests` over its hourly limit |
| `library_component_report` | `service`, `library`, `component`, `reason` (`wrong_dimensions`, `broken`, `wrong_rows`, `licence`, `copyright`, `trademark`, `spam`, `illegal` or `other`), `good_faith` (must be true: the report is accurate and complete), `details` (optional, at most 4000 characters); for `wrong_dimensions` `row`, `dimension`, `standard_value`, `model_value` (all optional); without an account `name` and `email` (optional, needed for `copyright`) | `sent` (true), `with_account`. Sent with the account when signed in with one, whose name and address are not sent again. `invalid` in words before anything is sent when a field is missing; `not_found` for a component that is not available any more |

The stand-in (`fake`) counts votes per account, refuses a vote on one's own
library and keeps reports as they were sent. `/fake/libraries` lists both
(`votes`, `reports`), and `/fake/library-votes` with `refuse`
(`email_unverified` or `account_too_new`, "" none) refuses votes as the
service does.

## My Part Numbers

The user's own list of any supplier's part numbers for the sizes of
library components: a supplier that no library knows, or a number the
user orders by instead of the library's. It is one file,
`part-numbers.json`, in the user's library folder beside their materials
(`MITCAD_PRINT_LIBRARY_DIR`, else the user's data folder), never in a
design or a library version. An answer shows the numbers the user has
now; nothing about them is stored in a design.

The list is asked for and changed by one query and two commands on a
document, and by three library commands of the same names that need no
document (the application's Preferences, `mitcad-cli library numbers`).
They make no undo step and change no design:

| Query or command | Fields | Result |
|---|---|---|
| `my_part_numbers` (a query; a library command too) | `csv` (optional, true: also the list as CSV) | `suppliers` (`[{"id", "name", "count"}]`, by name: `id` is the id of the library or of MitCad's list of shops when the name is one of theirs, else the name itself), `count`, `numbers` (`[{"designation", "supplier", "part_number", "material", "pack", "product_page", "also"}]`, the last four only when they have a value; `also`: the size's other designations, found at the import), `csv` |
| `import_my_part_numbers` | `text` (the CSV), `check` (optional, true: says what the import would do and saves nothing), `headings` (optional: further headings by a column's key, `{"designation": ["Bauteil"]}`, for a file saved in another language) | `rows`, `new`, `changed`, `same` (counts), `unmatched` (`[{"line", "designation", "supplier", "part_number", "reason"}]`: the rows left out and why), `saved` (false when nothing changed) |
| `remove_my_part_numbers` | `supplier` (its id or name) | `supplier`, `removed` (how many numbers) |

**The CSV.** The first line names the columns, in any order, compared
without case: `Designation` (or `Component`, as a saved bill of materials
has it), `Supplier`, `Part Number` (or `Supplier Part Number`), and
optionally `Material`, `Pieces in Pack` (or `Pack`, `Pack Size`) and
`Product Page`. Other columns are ignored. The separator is the comma,
the semicolon or the tab of the heading line. The export writes these six
headings with commas; an import of it changes nothing.

**A row's size** is the size of a fetched library whose designation is
exactly the row's (runs of spaces count as one): the designation the bill
of materials shows, also by another of the size's standards (`DIN 912
M6x20` for `ISO 4762 M6x20`), and for a component cut to length one with a
length from its shortest to its longest. Nothing is taken from a
designation that is nearly the same. A row is left out, with a `reason`,
when no library has its designation, it lacks a designation, a supplier or
a part number, its pack is no whole number above zero, its product page is
no https address, or an earlier row of the file gives the same supplier,
size and material another number. The rows of a component whose other
options take any value have no fixed designation and are left out too.

**One number** is kept per size, supplier and material. A row of a size,
supplier and material the list has changes that entry; a column the file
lacks leaves the entry's value. Part numbers are texts: `0061 6 20`
keeps its zeros and spaces.

**Where the numbers show.** An article of the user's list is one of
`supplier_parts` with `own: true`, and `pack` and `product_page` when it
has them:

- `library_show` and `library_configure`: in the rows' `supplier_parts`,
  the user's before the library's, and the same number not twice; a
  component without rows has its own `supplier_parts`. The user's
  suppliers are among the component's `suppliers`, with `own: true`.
- `library_search`: `supplier` and `part_number` find by the user's
  suppliers and numbers too.
- `parts_list`: each row's `supplier_parts` and `supplier_parts_text`
  (`Screw Shop 0061 6 20 (my number)`), and so the bills of materials.
- `supplier_shops`: with `region` (also an empty one), `chosen` has the
  user's suppliers among `shops` in every region.
- `supplier_links`: an own article with a `product_page` has it as its
  `product_url` in every region and without one; it names no `shop`.

Through MCP the live server runs them only when the user allows agents to
use their print libraries ([the print libraries](../../../../docs/mcp.md)).

Code: `core/model/src/part_numbers.rs` (the file, the CSV, the import),
`core/vcs/src/library/numbers.rs` (the sizes' designations, the library
commands), `core/model-api/src/part_numbers.rs` and
`core/model/src/document/library_parts.rs` (`own_and_library_articles`).
Tests: the unit tests of the first two,
`core/vcs/src/tests/part_numbers_6168.rs` (import, filter and parts list
on a fetched library), the CLI test `cli.library` and the UI test
`tools/ui-my-part-numbers-test.sh`.

## Libraries for subscribers

MitCad's own component libraries can be for the subscribers of MitCad
Cloud. Everybody sees their pictures, details, versions and
sizes; downloading a version needs a subscription. A version that is on
this computer is used without one, for good.

**The access level** (`access`) belongs to a version: `everyone`, `pro`
(a Pro or an Enterprise subscription) or `enterprise` (an Enterprise
subscription). It is null when MitCad does not know it. It is only told:
no command that reads, inserts, changes or copies a component of a library
on this computer looks at it, and none asks MitCad Cloud.

**The switch.** `community_groups` answers `subscriber_libraries_shown` for
the caller (an account, the application's own, or signed out). While it is
false, the application shows none of these libraries and says nothing of
subscriptions, and MitCad Cloud leaves the closed libraries out of its
answers. The commands answer the `access` recorded for a version on this
computer all the same.

| Where the access level is told | What it says |
|---|---|
| `library_components` | the closed libraries' components only with `subscriber` true; each item's `library.access` |
| `library_info` | each version's `access`, `licence` and `can_fetch` |
| `community_library_fetch` | the version's `access`, which is recorded beside the clone in the library cache (`mitcad-access.json`) |
| `library_list`, `library_show`, `library_search`, `library_build_candidates`, `installed_libraries` ([its entry](#library-parts)) | the `access` recorded for the version on this computer |
| `link_target` | the version's level, as `component.library.access` |
| `community` | `subscriptions`: whether MitCad Cloud has such libraries now |

**The refusal.** `community_library_fetch` of a version that the account's
subscription does not cover, or signed out, answers the class
`subscription_required` and downloads nothing:

```json
{"cmd": "community_library_fetch", "service": "https://cloud.mitcad.org",
 "library": "precision-pins", "cache": "/home/me/libraries"}
```
```json
{"error": {"class": "subscription_required",
  "message": "getting this library needs a MitCad Pro or Enterprise subscription",
  "detail": {"status": 403, "code": "subscription_required", "message": "…",
             "details": {"level": "pro"}}}}
```

`details.level` is the level it needs; `detail.message` the service's own
sentence. A version in the cache is answered from there (`cached` true)
without asking MitCad Cloud, also signed out and offline.

**MCP** reads the libraries on this computer only. Its refusal of a
version that is not here names the subscription when the library needs one:
`the library precision-pins v2.0.0 is not installed: install it in MitCad
first, which needs a MitCad Pro or Enterprise subscription; the versions on
this computer work without one`. The level is that of the library's newest
version on this computer; without the library, a component of the design
under its licence tells that a subscription is needed.

**The licence** of these libraries is the MitCad Part Library Licence
(`LicenseRef-MitCad-Part-Library-1.0`). Each component records it in its
`library` record as any licence, linked or copied, for updates and
`library_check`. A user has full rights to a component in a design of
theirs, so the bill of materials (`parts_list`) names no licence for it;
only the library, and its components on their own, are not passed on.
`library_check` accepts
it for a library; it warns of a component under it in another library, and
of a component in such a library whose own licence asks something of the
work it is in (only CC0-1.0, CC-BY-4.0, MIT, Apache-2.0 and CERN-OHL-P-2.0
are taken).

**A design on a computer without the library** keeps the bodies saved in
it, and `update_links` says so: `<component>: its library is not on this
computer; it keeps the bodies saved with the design`.

**`design_library_parts`** (a library command) lists the library parts of
design files without opening them: `designs` (absolute paths) → `parts`,
each once, with `library`, `component`, `name`, `version`, `license`,
`license_name`, `license_note`, `url` and `subscriber` (true for a part
under the MitCad Part Library Licence).

```json
{"cmd": "design_library_parts", "designs": ["/home/me/bench/bench.mitcad"]}
```
```json
{"parts": [{"library": "precision-pins", "component": "dowel-pin",
  "name": "ISO 2338 M10x20", "version": "v1.0.0 (3f9a2c1)",
  "license": "LicenseRef-MitCad-Part-Library-1.0",
  "license_name": "MitCad Part Library Licence 1.0",
  "license_note": "Use the components in your designs with no conditions; …",
  "url": "https://cloud.mitcad.org/libraries/precision-pins", "subscriber": true}]}
```

`publish` ([documents.md](documents.md)) takes the same `designs` and tells
MitCad Cloud which components of its libraries they use, for its counts;
the publication's `subscriber_parts` are those of closed libraries.

**Versions of MitCad without this** never list these libraries, as they do
not send `subscriber`. A version they ask for all the same (Get Missing
Libraries of a design with such a part, a newer version of a library on the
computer) is refused with "You do not have the right for this."; nothing is
downloaded, and the libraries on the computer stay. A design with such a
part opens in them, with the licence shown by its id and without a note.

The stand-in's scenario `subscriber-libraries` (`cloud test-server`) has
`precision-pins` 1.0.0 for Pro and `machine-pins` 1.0.0 for Enterprise,
both marked as MitCad's own (`official` true), beside the scenario
`libraries`, whose library is not; the account that signs in has no
subscription. Its controls: `/fake/library-subscription` (`level` `pro` or
`enterprise`; without it the subscription ends; `on` turns the
subscriptions on or off; `email` another account), `/fake/library-shown`
(`shown` true, false, or null: the switch left out), `/fake/library-access`
(`library`, `version`, `access`) and `/fake/precision-pins` (`version`,
`access`: a newer version).

Code: `core/cloud/src/libraries.rs`, `core/vcs/src/library/snapshot.rs`
(the recorded level), `core/vcs/src/library/design_parts.rs`,
`core/model/src/library.rs` (the licence). Tests:
`core/cloud/src/tests/subscriber_libraries.rs` and
`core/vcs/src/tests/subscriber_libraries_6093.rs`.

## Placing on a hole frame

A component with a `shaft` mount frame (a pin's axis) goes on a `hole`
mount frame of another component, and one with a `hole` frame (a hub, a
nut) on a `shaft` frame, as on a hole's rim or a shaft's round face: the
axes meet, the placed frame's origin is on the other's and its z the
opposite way, so a pin starts at the hole's face and points into it.
`offset` leaves a gap along the axis, `flip` turns the placed component over
at the same face, `rotate` turns it about the axis.

```json
{"cmd": "insert_component", "library": {"id": "test-pins", "url": "...", "rev": "v1.0.0", "component": "round-pin", "config": "6x40"},
 "mount": {"frame": "outside", "at": {"occurrence": "Clevis:1", "frame": "pin"}, "size": "by_diameter"}}
```

`at` names the hole's frame in one of these ways, for `insert_component` and
`mount_preview` alike:

| `at` | The frame |
|---|---|
| `frame`: its name, without `geometry` | the mount frame of that name of the occurrence's component or of one placed in it (the `mount_frames` query lists them); a `face`, `grid` or `foot` frame can be named so too, for a frame that goes on it |
| `geometry`: its joint origin (`"F9"`) | that frame; also the joint origin on a derived part's frame (`{"mount": "F7:mount(hole)"}`) |
| `geometry`: the hole's rim or round wall | the `hole` frame of the component at the end of the hole the pin goes in from (`toward`, the other end with `flip`), when one lies there within 0.01 mm with its z out of the hole; without one, the rim or the wall itself. A `shaft` frame only |

With neither or both of `geometry` and `frame` the placement is refused. So
is a frame of the wrong kind (`Pin goes into a hole: the mount frame picked
is no hole's`) and a name the component has not (`Clevis has no mount frame
eye (its frames: pin and base)`).

The joint's side `b` is the frame's joint origin, so the placement follows
the hole's component when it moves and the frame when the component changes
size: a clevis made one size larger takes its pin to its new face.

**The size by the hole.** `size` chooses the size of the component from the
hole it goes into. Left out, nothing is chosen. The two values choose the
same size and differ where there is none:

| `size` | When no size fits |
|---|---|
| `"by_diameter"` | the placement is refused in words |
| `"by_hole"` | the size stays as `config` and `parameters` say, the placement goes on, and the answer's `size_problem` says why. A component whose size no hole can choose is placed as without `size` |

*What the hole asks for.* Its thread first: a tapped hole, a thread feature
on its wall (cosmetic and modeled alike, also in a linked component), or a
`hole` frame's `thread`. Else its diameter: the `hole` frame's `diameter`,
else that of the wall. The hole is the bore, not a counterbore's or a
countersink's rim, whichever of them is picked.

*Which size.*

| The component's frame | Its size |
|---|---|
| a **threaded pipe end**: a frame with a `thread`, or whose `diameter` is a pipe thread's of one of the design's thread features (`G`, `R`, `Rp`, `Rc`, `NPT`) | the size whose thread goes with the hole's, as joined threads are judged ([Gap: joints of threaded ends](assemblies.md#gap-joints-of-threaded-ends)). For a hole without a thread, the size whose inside thread's bore or outside diameter the hole has, or anything between them; where two sizes' ranges meet, the one with the nearer bore. The same the other way: a socket, an elbow or a cap on the thread, else on the diameter, of a pipe's end |
| a **bore**: another `hole` frame with a `diameter` (a press or a push-fit end, a hub) | the smallest size that goes onto the round end with at most 0.5 mm to spare. A thread on the end does not count |
| a **pin** or an axle: another `shaft` frame with a `diameter` | the largest size that goes into the hole with at most 0.5 mm to spare (the clearance `build_mount_shaft` allows without a warning). A thread in the hole does not count |
| a **screw**: a `shaft` frame without a `diameter`, with an outside metric or inch thread on its axis | the size of the thread the screw goes to, diameter and pitch; without one, the largest size that goes through the hole, of one diameter the coarse pitch |

A size chosen at one end leaves the component's other ends as they are, also
where one option names the sizes of both (`22 x 3/4`): the row with the same
pipe is taken. The ends of a component whose sizes go together, a nipple's,
change together. So do pipe ends (frames with a `port`) whose `size` names one
nominal bore for all of them: an adapter `22 (DN 20)` x `DN 20 (3/4")` on a 1
in thread becomes `28 (DN 25)` x `DN 25 (1")`, when the table has that row with
the other options (the material) as they are, and `options` then names the
pipe's option too. With a frame in `size_kept` the other ends stay.

Wood screws, nails, rivet nuts, nuts and washers have no size a hole
chooses.

A screw goes on past the part it is placed on, so its way is followed along
the axis through the holes in line in every shown body: the first thread
that the screw reaches through the wider holes before it is the screw's, and
without one the narrowest hole on the way says how large the screw may be.
The next hole counts as behind the last one while no solid material lies
between them and the gap is no larger than the narrowest hole so far is
wide. What a screw clamps lies closer than that: a gasket, or the play of a
clip or a weld nut, is thinner than the screw, and a washer or a spacer is
a hole in line itself. A thread that happens to lie on the same axis
elsewhere in a machine is farther away, and does not choose the screw.

Only the option that sets the size changes: the length and the material
asked for in `config` or `parameters` stay. In a closed table that is a row,
in an open one a listed value of the option. The words, of the refusal and
of `size_problem`:

| Message | When |
|---|---|
| `no size of Pin fits the hole, which is 7 mm in diameter` | no size has such a diameter |
| `no size of Screw fits the hole's thread M6x0.75` | no size has that thread, its pitch included |
| `no size of Elbow fits the round end, which is 30 mm in diameter`, `no size of Elbow fits the round end's thread G 2` | the same of a component that goes onto a round end (the two below say `round end` there too) |
| `Pin has a size for this hole, but not with the other options chosen: change them or choose the size` | the size is there, not in the length asked for (or a rule forbids it) |
| `more than one size of Pin fits this hole: choose the size` | several rows with the size and the other options asked for; of a screw the table's first is taken |
| `the hole's diameter is not known, so By Diameter cannot choose a size: click the hole's rim or choose the size` | the frame gives no `diameter` and no wall or rim was picked; as `size_problem`: `The hole's diameter is not known, so the size stays: click the hole's rim or choose the size.` |
| `Pin does not give its diameter, so By Diameter cannot choose its size: choose the size` | the component's own frame has no `diameter` and no thread; a refusal only |
| `By Diameter sizes a component that goes into a hole, and Hub does not go into one by this mount frame` | the frame it is placed by is no `shaft` and has no thread and no `diameter`; a refusal only |

The size is chosen once, when the component is placed: a hole made larger
later moves the pin with it but does not change the pin's size
(`set_component_parameters` and `update_library_parts` do).

The answers of `insert_component` (in `mount`) and `mount_preview` have, when
known, `target.frame` (the name of the frame it goes on), `target.diameter`
(the hole's or the shaft's, mm), and `size`, or `size_problem` where
`by_hole` chose none. The preview's frames and shape are those of the size
chosen.

| Field of `size` | Value |
|---|---|
| `by` | what chose it: `thread` or `diameter` |
| `hole` | the diameter of the hole that chose it, mm; null when a thread's wall is not known |
| `thread` | the hole's thread (`M8x1`, `G 1`), when that chose it |
| `diameter` | the component's own diameter in that size, a thread's outside one, mm |
| `config` | the row, or null |
| `options` | the options that set the size with their values as texts, `{"Size": "8"}` |
| `from` | which hole it was: `occurrence` (its path name; empty: the design's own body) and `name` (its body's or its mount frame's). A screw's may lie behind the hole picked |

`mount_preview` with `"sizes": true` also answers `sizes`, so that a panel
knows whose size may follow the hole before one is picked: each frame whose
size a hole can choose, with `by` (`thread`: by the hole's thread, else by
its diameter; `diameter`: by the diameter alone) and `options`, the options
that set it (empty where only the rows do):

```json
{"query": "mount_preview", "library": {"id": "mitcad-parts", "component": "iso4762", "config": "M5x20"}, "sizes": true}
→ {"name": "Hexagon socket head cap screw", "frames": [...], "problems": [], "sizes": {"seat": {"by": "thread", "options": ["Size"]}}}
```

**Mount Component** ([a shaft into a
hole](#mount-component-a-shaft-into-a-hole)) takes a `hole` frame too: `hole`
with `geometry` its joint origin, or with `frame` its name instead of
`geometry`. The mount's record keeps the joint origin. A component held by
its `shaft` frame (no `shaft` given) whose hole's rim or wall is picked goes
on the hole's own frame when one lies at its mouth. The frame's `diameter` is
the hole's for the warnings; without one there is none, and a frame tells no
depth, so nothing is said of a blind hole.

Code: `core/model/src/document/mounts.rs` (`axis_target`, `hole_frame`),
`core/model/src/document/mount_size.rs` (the sizes),
`core/model/src/document/hole_way.rs` (what the hole asks for, a screw's
way), `core/model/src/thread_bore.rs`, `core/model-build/src/mount_shaft.rs`,
`core/model-api/src/mounts.rs`. Tests:
`core/model-tests/joints/src/hole_frames_6398_tests.rs`,
`core/model-tests/joints/src/size_by_hole_6920_tests.rs`,
`core/model-tests/build-frames/src/hole_frame_shaft_6398_tests.rs` (mock
kernel), `cli.pin_in_clevis_hole` (the real kernel: no volume shared),
`cli.screw_size_by_hole` (the parts library's ISO 4762),
`tools/ui-mount-pin-test.sh` and `tools/ui-mount-size-by-hole-test.sh`.

### What a placed part shows

`mount_preview` with `"looks": true` also answers `looks`: what each body of
the part shows once it is inserted, for a picture of the part before it is in
the design (Place Component draws it so). One entry per body, in the order of
the bodies in the shape that `analysis_shape` `mount_preview` gives (the only
body itself, else a compound of them):

```json
{"query": "mount_preview", "library": {"id": "test-looks", "url": "...", "rev": "v1.0.0", "component": "brick"},
 "parameters": {"Finish": "'brass'"}, "looks": true}
```

```json
{"looks": [{"appearance": {"id": "finish_brass", "display_color": [0.2, 0.6, 0.2]},
            "faces": [{"appearance": {"id": "mark_paint", "display_color": [0.6, 0.2, 0.8]}, "faces": [2]}]}]}
```

- `appearance`: the body's, as the `appearances` query lists one (without
  `bodies`, `faces` and `features`), in the row and the values asked for;
  null for the default look. It is the appearance `insert_component` gives
  the body.
- `faces`: the appearances of the faces painted in the part's design, each
  with the faces' places among the body's faces, from 0.
- `grain`: the body's own grain direction in the part's design, a unit
  vector in the part's coordinates (as `frames`); left out without one. The
  placement turns it.
- An appearance of the part's own design keeps the id it has there: another
  library's may have the same id for another look, and the insert then gives
  it a free one (`finish_brass_2`). Its embedded images are in `images`, by
  the map (`base_color`, `normal`, ...) as base64, as `appearance_image`
  cannot give them yet. A library appearance is listed as this design shows
  it, without `images`.

Without `looks` the answer has no `looks`. Nothing changes in the design.

Code: `core/model/src/document/mounts.rs` (`mounts_and_looks`),
`core/model-api/src/mounts.rs`. Tests:
`core/model-tests/links/src/placed_looks_6717_tests.rs` (mock kernel).

## A linked skeleton's parameters

A design linked as a
[skeleton](solid-features.md#linked-designs-without-bodies)
(linked whole for its sketches and construction geometry, with bodies or
without) gives its user parameters to the design that links it: one set of
values for every design made around it. They are parameters of the kind
`linked`, used by name as the design's own are: in features, sketch
dimensions, user parameters, options of other components (`parameters` of
`insert_component`) and `{param:Width}` in properties and drawing texts.

```json
{"query": "parameters"}
```
```json
[{"name": "Width", "kind": "linked", "expression": "400 mm", "unit": "mm",
  "comment": "Frame width", "group": "Common/Frame",
  "source_parameter": "Width", "source_component": "Common", "…": "…"}]
```

- **What comes.** Every user parameter, text parameters too, with its value,
  unit and comment; the ones that design itself has from a skeleton it links
  come along. Its model parameters (`d1`) stay behind, and so do limits,
  allowed values, and what is published there: the value is the limited one.
- **Read only.** `set_parameter`, `rename_parameter`, `delete_parameter`,
  `set_parameter_group` and an import that changes one are refused
  (`parameter Width is a linked design's: change it in that design, then
  update the link`). `expression` is the value written out.
- **`group`** is the linked component's name, with the group the parameter
  has in its design below it. It is shown, not one of the design's own
  groups: `parameter_groups` does not list it.
- **`source_parameter`** is its name in the linked design,
  **`source_component`** the linked component's name; `source_gone` is
  `true` when that design no longer has it. `used_by` as for a user
  parameter.
- **Followed.** `update_link`, `update_links` and Edit in Place take the
  values, units, comments and groups in the same step as the geometry, and
  everything that uses them is computed again. A parameter is found by its
  number there, which the design's file keeps: one that was renamed is
  renamed here too, and the expressions and texts that use it follow, also
  when its old name is another parameter's there now (`Width` renamed
  `Outer_Width` and a new `Width` made, or two that swapped names, in one
  save). The renames of one read are taken together: a name that another
  renamed parameter leaves is free.
- **Found by its name** there when that design no longer has the number, or
  the number measures another kind of thing now (an angle, once a length).
- **Numbers that are new.** The name comes first in two cases, as the
  numbers changed without a rename: another design is in the file's place
  (made again: its statistics have another `created`), whose numbers are not
  looked at; or a MitCad that kept no numbers saved the file after a
  parameter was deleted (the file has none, and one followed here is
  missing). A file made again by a program that writes no statistics cannot
  be told from the same design changed: its numbers are followed.
- **Gone from the skeleton.** One that nothing here uses goes. One that is
  used keeps its last value, and each read of the links says `Common: its
  design no longer has the parameter Height, which this design uses; it
  keeps its last value until nothing uses it`.
- **A name that is taken** by another parameter or a table here gets the
  linked component's name before it (`Common_Width`), with the line
  `Common: its parameter Width is named Common_Width in this design, which
  has another Width` in `link_messages`. The name stays when the other goes.
- **A value that cannot be used here** (a division by zero, a strict limit,
  another kind of unit where it is used) is refused for that parameter
  alone: it keeps its last value, with a line, and the skeleton is read for
  it again the next time the links are.
- **Without the file** the last values stay: they are saved with this
  design, which opens and builds. The line is `Common: its design could not
  be read, so its parameters keep their last values`.
- **When the link goes** (its last occurrence deleted, options or chosen
  parts given to it, its component converted to features), each of its
  parameters that something uses becomes a user parameter with its last
  value (`Height no longer follows a linked design: it is a user parameter
  of this design now, with its last value`), and the others go.
  `replace_component` of all occurrences hands them to the replacement's
  parameters of the same name first.
- **Not for** designs linked for their bodies alone, linked with options or
  a configuration row, with chosen parts, libraries' components, boards and
  Drawing Only designs. A subassembly linked for its bodies gives none of
  the parameters it has from a skeleton. A copy (`"link": false`) has the
  design's parameters as this design's own.
- **A link made before** takes them from its file, changed or not, when the
  design is opened or its links are updated.

In the design's file such a parameter has `linked`: `component`, `source`
(its number there), `created` (when that design was created, left out while
not known), `name`, `group` and `gone`. A user parameter's number is
saved as `id` where it is not one past the parameter's before it, and the
number of the next parameter as the top-level `next_parameter` where it is
not one past the last one's. A number that a saved file has had is given to
no other parameter, also when an undo takes the parameter back (`Depth`
added, saved and undone, then `Gap` added) or an older version without it is
restored, or opened and saved over the design: the designs that link the file
keep the last value of `Depth` and say that it is gone. The older version is
otherwise written as it was. A parameter added
and undone between two saves leaves the design unchanged and its file as it
was.

Code: `core/model/src/document/linked_parameters.rs`; the reads in
`link_updates.rs`, `components.rs`, `edit_in_place.rs` and
`replace_component.rs`; the numbers saved files have had
(`document/parameter_numbers.rs`) and those of a file another version
replaces (`file/parameter_numbers.rs`); `Parameters::follow_linked`
(`core/model-base/src/parameters.rs`); the `parameters` query in
`core/model-api/src/lib.rs`; Edit Parameters
([app/COMMANDS.md](../../../../app/COMMANDS.md#edit-parameters-a-linked-skeletons-parameters-mitcad6566)).
Tests: `core/model-tests/links/src/skeleton_parameters_6566_tests.rs`,
`skeleton_parameter_renames_6874_tests.rs` beside it (names given to other
parameters), `skeleton_parameter_undo_6876_tests.rs` (undo after a save) and
`skeleton_parameter_restore_6878_tests.rs` (an older version) there,
`core/vcs/src/tests/parameter_numbers_6878.rs`,
`core/model-tests/cam/src/pattern_parameters_6686_tests.rs`
(toolpaths kept over a swap), the app.unit tests of the suggestions and the sort, and
`tools/ui-parameters-linked-group-test.sh` (both layouts).

## Threaded ends

A `shaft` or a `hole` mount frame ([Mount frames](#mount-frames)) may say
that it is on a thread: `mount.thread`. A joint of an outside
and an inside threaded end then stands by both of them
([Gap: joints of threaded ends](assemblies.md#gap-joints-of-threaded-ends)).
A threaded end placed in a hole, or on a round end, of an ordinary body
stands with its shoulder at the rim as well
([Gap: a threaded end in an ordinary body](assemblies.md#gap-a-threaded-end-in-an-ordinary-body)).
A frame without it is as before.

```json
{"type": "joint_origin", "geometry": "F2", "flip": true,
 "mount": {"name": "end", "kind": "shaft",
           "thread": {"side": "outside", "features": ["F4", "F5"], "length": "Usable", "shoulder": "-L", "gap": "Gap"}}}
{"type": "joint_origin", "geometry": "xy", "offset": "H - Depth",
 "mount": {"name": "port", "kind": "hole",
           "thread": {"side": "inside", "designation": "Thread", "length": "Depth", "rim": "Depth"}}}
```

| Field of `thread` | Value |
|---|---|
| `side` | `outside` (a `shaft` frame) or `inside` (a `hole` frame); a `face` frame takes either, `grid` and `foot` none |
| `features` | thread features or tapped holes of the design, the thread's size read from the first that is not suppressed: a part with one per size gives its row's. Not together with a size of its own. Discard History leaves the size it had in place of them |
| `designation`, `standard` | the thread's size (`R 1/2`, `M10x1.5`), a text or a text parameter; without `standard` (as a [thread](holes-machine-elements.md#thread)'s) the first standard that has it |
| `major`, `pitch` | instead of a designation, a size of no table, mm; `standard` is the one its profile follows |
| `right_handed`, `starts` | default true and 1; with `features` the feature's |
| `length` | the usable length of the thread, above 0; required |
| `shoulder` | an outside end's shoulder, along the frame's z. Without one (a pipe's cut thread) the end goes in by the smaller of the two usable lengths |
| `rim` | an inside end's rim, along the frame's z; at the frame's origin when left out |
| `through` | an inside thread open at its far end (a nut's): an outside end may come out of it |
| `gap` | how far a joint leaves the shoulder off the rim when it gives no Gap of its own, 0 or more |

- **Along the frame's z**, which points out of the part on both sides: a
  frame at the free end of a 13 mm thread has its `shoulder` at -13, one at
  the end of a thread 15 mm deep its `rim` at 15.
- **Every value** of `length`, `shoulder`, `rim`, `gap`, `major`, `pitch`
  and `designation` is a number or a text, or a parameter or an expression
  of them, so each row of a table has its own.
- `mount_frames` lists a frame's `thread` evaluated: `side`, `designation`,
  `standard`, `major_diameter`, `pitch`, `length`, `shoulder` (null without
  one) or `rim`, and `gap` when it gives one; for an occurrence with the
  values of its row. `mount_preview` and `insert_component`'s `mount` give
  `threads` where two threaded ends meet, as `joint_gap` does; the
  placement is at the default gap.
- A library's `mounts` have the same `thread`, its values as numbers with
  the parameters as saved (`docs/libraries.md`, *Threaded ends*).
- Refused in words, such as `the usable length of the thread is a length
  above 0`, `an outside thread has no rim: give its shoulder`, `the gap of a
  threaded end is 0 or more`, `a feature a threaded end takes its size from
  has no thread` and `no thread standard has the size …`.

Code: `core/model/src/features/mount_thread.rs` (`MountThread`),
`core/model/src/thread_seat.rs`, `core/model-api/src/mounts.rs`,
`core/vcs/src/library/mounts.rs`. Tests:
`core/model-tests/joints/src/threaded_ends_6756_tests.rs` (mock kernel) and
`cli.threaded_ends_by_row` (the real kernel: the values by row).

## Modeled Threads of a library component

A library's designs have their threads as data: cosmetic thread features
and tapped holes. The view draws them as rings, and a design
with many screws stays light. **Modeled Threads** is the choice of the
component in the design, off by default, to have their grooves in its
bodies. It is no option of the library and no row of its table.

| Where | Field |
|---|---|
| `insert_component`, `replace_component` with `library` | `modeled_threads` (default false) |
| `set_component_parameters` | `modeled_threads` (true or false; left out: as it is), alone or with `parameters` and `config`, for every occurrence or for `occurrence` alone. One undo step |
| The answers of `set_component_parameters`, `library_parts`, the `configure` and `form` queries of a component or a library's component, `library_show`, `library_search`, `library_configure` | `threads`: whether the component has a thread, modeled or not (null: not known, a library whose index was written before it kept the threads). `modeled_threads`: the choice, false or true, or null where there is nothing to choose: no cosmetic thread in the row, or no library component |
| `mount_preview` and its `analysis_shape` with `library` | `modeled_threads` (default false): the bodies with their threads modeled, as the insert makes them |
| The answers of `insert_component`, `replace_component` and `mount_preview` with `modeled_threads`, and of `set_component_parameters`, `set_occurrence_parameters` and the `configure` and `form` queries of a component whose choice is on (the two queries without values to try) | `cosmetic_threads`: how many of its threads stay cosmetic all the same (0: all are modeled); with any, `cosmetic_threads_message`: that in words. Neither is there while the choice is off |

```json
{"cmd": "insert_component", "library": {"id": "mitcad-parts", "component": "iso4762", "config": "M6x20"},
 "modeled_threads": true}
{"cmd": "set_component_parameters", "component": "ISO 4762 M6x20", "modeled_threads": false}
```

- **What is modeled**: each cosmetic thread feature and each tapped hole of
  the library's design, as if its `modeled` were on, with the size, class,
  length, offset and chamfers that it has. So are those of a component of
  another library in that design. A thread feature of a taper pipe thread
  (`npt`, `iso_taper`) is modeled with `taper`, from the end that its
  `location` names; cosmetic, its face stays as the library drew it.
- **A thread that cannot be modeled** (its size has no profile, it is of
  another size than its face in this row, a feature after it fails on its
  grooves) stays cosmetic, the others are modeled, and a warning says so: `A
  thread of this component cannot be modeled in this size, so it stays
  cosmetic` (`2 threads of this component …, so they stay cosmetic`). A
  derived part's is its feature's warning; a copy's and that of a component
  linked with its components are in the command's `link_messages`. The
  answers count them in `cosmetic_threads`, with the same words in
  `cosmetic_threads_message`. The choice stays: another size may be modeled.
- **Before it is inserted**, `mount_preview` with `modeled_threads` says the
  same of the size asked for, and with `properties` the `volume` of its
  bodies, grooves cut:

  ```json
  {"query": "mount_preview", "library": {"id": "mitcad-parts", "component": "iso4762", "config": "M6x20"},
   "modeled_threads": true, "properties": true}
  ```

  A library whose rows change a shank and not its thread's size has one that
  stays cosmetic in every other row: `"cosmetic_threads": 1`.
- **The choice stays** over another size, new values, `update_library_parts`
  and a saved file. Two components of one size, one with the choice and one
  without, can be in the design; a component of the same part, version,
  values and choice is reused.
- **A component linked as its bodies in its row** has no design in the
  document to model the threads in. Turned on, the same component is
  inserted with its options in its place, as Replace Component does it: the
  answer's `component` is the new one, and its occurrences keep their uids.
- **A copy** (`link` false) gets the choice in its own features: their
  `modeled` is on, and they are changed there afterwards.
- **Refused in words**: `<name> has no cosmetic thread to model`; `<name> is
  not a library component: its threads are changed in its own design`;
  `modeled_threads` with a `path`.
- **The parts list** and the drawings' parts lists count both ways as one
  part.
- **The file** has the choice at its top level, `modeled_threads`: the uids
  of the features that make the components with it (their derived part, or
  the base feature of one linked with its components). An older MitCad
  opens the design with the warning that a newer one wrote the field and it
  was not read. It then makes a derived part from its kept library design
  with the threads cosmetic; a component linked with its components shows
  the bodies saved in the file until its options are changed. Saved there,
  the design has lost the choice.

Code: `core/model/src/modeled_threads.rs` (which threads a design has, the
design evaluated with them modeled, what stays cosmetic),
`core/model/src/document/library_threads.rs`,
`core/model/src/features/derived_part.rs`, `core/model/src/file/v2.rs`. Tests:
`core/model-tests/links/src/library_threads_6716_tests.rs` (mock kernel),
`cli.library_modeled_threads` and `cli.library_every_size_threads` (the parts
library: no thread of its smallest, middle and largest rows stays cosmetic).

### The threads of linked bodies

`{"query": "threads", "linked": true}` gives the cosmetic threads of the
bodies made in other designs (linked designs, library components, also
inside other components), which the query's own list does not have.
`"bodies": ["F3.b0"]` asks for these bodies only; it is refused without
`linked`. The answer is a list of the query's fields: `feature` (the one
that made the body here), `name` (the thread's in its own design), `body`,
`linked` (true), `standard`, `designation`, `class`, `right_handed`,
`modeled` (false), `major_diameter`, `minor_diameter`, `pitch`, `internal`,
`start`, `end`, `radius`, `face` where the thread's face is known here, a
multi-start thread's `starts` and `lead`, and a tapering one's `taper`,
`start_major_diameter`, `start_minor_diameter` and `taper_from_end` (false:
`start` is the end it starts at).

- Each thread is listed once per body, in the body's own coordinates,
  whatever the number of its occurrences: who draws them places the rings
  of one body for each.
- A copy of a linked body that a pattern, a mirror, a Derive or a Move with
  Copy made here has the body's threads, listed for the body the copy is or
  was joined to. One a pattern scaled has the size of the thread's series
  that suits it, as the query lists the design's own (M10x1.5 at 90 %:
  M9x1.25). One whose threaded face is gone, or that no size is small enough
  for, has none.
- So has a linked body that was scaled here, or joined to another body: the
  threads are listed for the joined body, where they are now and as long as
  what is left of their faces, at the size a scaled body gives them (M10x1.5
  scaled by 1.2: M12x1.75; within 5 % its own size). A tapering one's start
  diameters are those where it starts then. A scale that leaves a thread oval
  leaves none.
- A thread whose size is given by a row (`custom` in the library's design)
  has the `standard` of its basis and the name of the standard's size that
  it has: `M6x1`, `1/4-20 UNC`.
- The library's design is evaluated for it when its threads are not known
  yet: ask for the bodies that are shown.
- The `interference` query reads the same threads ([Interference of threaded
  joints](construction-measure.md#interference-of-threaded-joints)).
  A modeled thread is in the body and is not listed.

Code: `core/model/src/document/linked_thread_list.rs`,
`core/model/src/document/cosmetic_threads.rs`.

## How mount frames are paired

[Replace Component](#replace-component) pairs the mount frames of the old
component with the replacement's by the **frame's own name** (`mount`'s
`name`, `end_b`), before any other feature is paired. What its joint
origin is called and where it is on the timeline do not matter: an
inserted component's joint origins are named `mount:end_b`, with a number
(`mount:end_b (2)`) while the design has one of that name, as it has while
a component is replaced. So a fitting whose `end_a` and `end_b` were made in the
other order keeps its neighbours at the ends they were on.

- **Every reference to a frame** goes to its counterpart: both sides and
  the offset references of joints, as-built joints, constraint rows, bound
  lengths, motion links, measured parameters and the other features' picks
  (a mirror's plane, a sketch's plane), in This one and in all
  occurrences, for a linked file, a library part, a copy (`link: false`)
  and another component of the design. A frame named on a derived part
  (`{"mount": "F7:mount(end_b)"}`), by a joint or by another feature (a
  construction plane, a mirror's plane), stays on the replacement's derived
  part while that gives a frame of the name; else it goes to the joint
  origin of the replacement's frame (`"F12"`), wherever that is in the
  replacement. The path or link it is read through goes with it: in a map
  by feature (`datum_links`) the part's one link becomes one for each
  feature its frames went to.
  - A derived part's frame is also an axis (its z) and a point (its
    origin), and so is the joint origin: a feature that reads the frame as
    one of them (a circular pattern's axis) follows it to the joint origin
    as one that reads it as a plane does, and a feature may name it as more
    than one.
  - Only a joint origin's `direction` at a fixed point (`{"point": [x, y,
    z]}`) along a part's frame takes no joint origin of a linked design
    ([why](#a-one-component-link-made-whole)). It is marked as
    broken, `matched` null: "the replacement is a linked design, whose mount
    frames give a fixed point no direction; its direction along the mount
    frame End B is lost, and the joint fails until it is given a new one".
    With a copy (`link: false`) or a component of the design it goes to the
    joint origin as any other reference does.
- **Where the frame is looked for.** A design linked with its
  components has the frames of its parts on those parts, so a fitting's
  `end_b` may be on itself in one design and on a nut in another. The name
  is looked for first on the component that stands for the frame's own: the
  replacement for the replaced component, and inside them the component of
  the same reference, or at the same place, for each other. When that one
  has no frame of the name, the whole of the replacement is searched: the
  replacement itself, then the components placed in it, the nearest first.
  The reference's path then leads to the occurrence that has the frame
  (`O3` becomes `O3/O12`, and the other way round), and its row has
  `matched` `name`. A frame of the replacement stands for one old frame
  only.
  - A joint origin's `frame_override`, which is in its component's
    coordinates, is written in the new component's, so that it holds the
    same way in the design.
  - What must be on the same component as an origin (the reference of an
    offset, `offset_from`, on that side; a constraint row's `a2` and `b2`; a
    joint origin's `direction`) and is not after this, is marked as broken,
    `matched` null: "its face is on another component of the replacement
    than the geometry it goes with; it stays, marked as broken, until it is
    given new geometry".
- **A name the replacement does not have** anywhere is paired by order: the
  first such frame of the old component with the first frame that no name
  took on the component that stands for it, and so on, frames with frames
  only. Its row has
  `matched` `order` and says so: "the replacement has no mount frame End B;
  the mount frame Outlet takes its place, matched by order: check that it
  is the right one". It is not counted in `unmatched`.
- **No frame left**: the reference is marked as broken, `matched` null:
  "the replacement has no mount frame for End B; it stays, marked as broken,
  until it is given new geometry". A feature with several such picks (a
  midplane between two planes of the old component, a measured distance
  between two of its points) stays too, each of them marked.
- The messages name a frame in words: `end_b` is End B (`_`, and a `-`
  between two letters or digits, is a space; each word has a capital).
- Other features need no such rule: a linked skeleton's sketches and
  construction geometry and a copy's features keep the names of their
  design, without a number.

Code: `core/model/src/document/replace_component/frames.rs`
(`FrameMap`, `pair_frames`, `Document::frame_landing`, `carried`,
`frame_message`), with unit tests of the pairing; the other features' paths
in `replace_component/picks.rs` (`Outcomes::frame_tails`; a derived part's
own frames `Picked::Frame`, `Outcomes::frames`). Model tests:
`core/model-tests/links/src/replace_component_frames_6931_tests.rs` (a tube
on a fitting's `end_b` and a second fitting on the tube, the first replaced
by one with its frames made in the other order and in the same order,
linked, copied, as a library part and with options, undone and redone; a
frame under another name; a frame fewer; This one; an as-built joint, a
constraint and a mirror on the frame; planes of a skeleton, linked and
copied) and `replace_component_frames_6933_tests.rs` beside it (a fitting of
one component replaced by one of two with `end_b` on the second, the other
way round, and from one part to the other, linked and copied, undone; an
as-built joint, a constraint and a mirror; a frame override on a part placed
turned; an offset measured from a frame on another part), and
`replace_component_frames_6937_tests.rs` (a construction plane with a sketch
on it, and a mirror, on a derived part's own `end_b`, the part replaced by a
linked file with the frame on itself, on a component inside it, under another
name and without one, and by library parts with options, each undone; a
pattern about the frame's axis), and
`replace_component_frames_7062_tests.rs` (a circular pattern about a derived
part's own `end_b` turns about the linked replacement's; construction planes
that name it both as a plane or a point and as an axis, on the new frame and,
without one, marked in the form each field takes; a midplane and a distance
between two lost picks; Move/Copy from and onto it,
and from a coordinate system, a joint origin and a construction plane of the
replaced component, marked; paths along its sketch, a measured point and a
projected one, marked; a fixed point's direction along the frame, marked with
a linked replacement and on the new frame with a copied one; each undone). The
marker's form: `replace_component/marks.rs`. Tests of the
marked points and curves:
`core/model-tests/links/src/replace_component_7068_tests.rs` (mock kernel: 3D
sketches' points attached to a construction point, a sketch's point and a
curve's end, a reference curve, a converted sketch's kept projection, a Flex
item's port, and
surface sweeps of a planar and a 3D sketch's curves, the component replaced by
a linked file without them: marked, read back from the file, each undone).

## The mounts of one operation

One Mount Component often mounts several components. `build_mounts` gives
each of them the operation that made it, so that an application shows them
as one (the timeline's one cell with its mounted components as a tree):

- `operation`: the component of the operation's first mount (the one
  mounted first, whichever component was made first), the same for every
  mount of it; null for a mount alone;
- `operation_kind`:
  - `repeat`: a Count set (`build_mount`'s and `build_mount_edit`'s
    `repeat`), edited as one set by any of its mounts;
  - `pattern`: a pattern's or a mirror's copies with the mount they copy
    (`build_mount_edit`'s `pattern`); each is edited alone;
  - `series`: what one panel mounted one after the other (`build_mount`'s
    and `build_mount_shaft`'s `series`), on profiles and as shafts in
    holes; each keeps its own settings. A Count set or a pattern joined to
    a series is in it whole, and is still edited as one set;
- `breaks_spacing`: true for a mount between the first and the last of a
  Count set, without which the others are no longer evenly spaced.

`build_mount` and `build_mount_shaft` with `"series": "Bracket"` mount the
component and join the operation of the mounted component named, in one undo
step. A `series` is
kept with the design in the records (`{"series": "C5"}` in the first
mount's `spacing`, with the component of the series' first mount); a design
made before has none, so its Count sets and patterns are operations and its
other mounts are alone.

`build_mount_take_out` `{"component": "Bracket"}` takes one mount out of its
operation: it is a mount of its own from then on, its place, joint, points,
holes and screws as they are, edited by `build_mount_edit` alone. Only
records change. One undo step `Take Bracket out of 5 mounts`. The answer:
`rest`, the components that stay, the first one first, and `rest_kind`,
what joins them now. The others stay joined:

- without its first or its last mount a Count set is a Count set of one
  fewer, `repeat`'s count with it; where the first left, the next one is
  the set's first;
- without one from between a Count set is a `series` of mounts, each at its
  own place and with its own settings;
- a pattern stays a `pattern` and a series a `series`, led by the next one
  when the first left;
- one left alone is a single mount (`rest_kind` null).

Refused in words for a component that is not mounted (`Plate is not mounted
by Mount Component: there is no mount to take out`) and for a mount alone
(`Bracket is mounted on its own: there is no set to take it out of`).
`build_mount_dissolve` and `build_mount_remove` with `"set": false`, and
Replace Component, leave the others joined by the same rules.

Code: `core/model-build/src/mount_sets.rs` (`mount_operations`, `join`,
`join_alone`, `leave`), `mount_dissolve.rs` (`MountsAsked`,
`build_mount_take_out`), `mount.rs` (`mount_in_series`,
`build_mount_refresh_all`), `mount_shaft.rs` (`apply_shaft`),
`core/model-api/src/build.rs` (`mounts_json`). Tests:
`core/model-tests/build-frames/src/mount_sets_7328_tests.rs` (a Count set, a
Circular Pattern, a Mirror and a series, also saved and opened; a design
without a series; a mount taken out of the middle, the start, the end, a set
of two, a pattern and a series with every place, hole and screw where it
was; the count changed afterwards; dissolved and removed one by one and all;
undo and redo of each; the holes of two mounts brought along) and
`mount_shaft_series_7457_tests.rs` (two shafts and a bracket as one series in
two orders, a shaft mounted again, taken out, dissolved, removed and joined
to another operation).

## The sign-in of a library's pictures

A command of MitCad Cloud (as the Community library's above; `cloud
command` of mitcad-cli runs it). The application fetches the pictures of the
catalogue's `preview_url` itself and asks for each with the account's
sign-in, so that the service counts it as the account's and not as a
visitor's.

| Command | Fields | Answer |
|---|---|---|
| `picture_sign_in` | `service`, `refused` (optional: the access token the service just answered `401` to) | `bearer`: the account's access token for `Authorization: Bearer`, null without an account and with the application's own identity |

The token is renewed as for every other command: before it runs out, and
when `refused` is still the one in use. A refresh token rotated by it comes
in `session` as with any answer. When it cannot be renewed the answer has
the `error` (`sign_in_ended`, `network`); the picture is then asked for
without a sign-in. The token goes to the service's own scheme, host and port
only, never along a redirect to another host, and is never logged.

## Picks on a linked body whose id changed

A linked body keeps its id while it comes from the same body of the linked
design ([Names and ids of a linked design's
bodies](#names-and-ids-of-a-linked-designs-bodies)). When the feature that
made it there is replaced by another (an Extrude Cut that cut a sheet metal
part in two by a Sheet Cut), the body comes from another body, so it gets a
new id and the old one stays unused. Whatever used the old id, a joint's or
constraint's origin, a sketch's projection, any feature's pick with its
`links`, a drawing's annotation, a comment, follows it to the new body when the linked file is
read again (`update_link`, `update_links`, `link_update_preview`, Edit in
Place).

A pick is followed as a whole: its body and every face, edge and vertex of
it that it names. It goes to a new body when

- that body is in the same link and in the same occurrence of the linked
  design as the old one (`O3/F2.b0`: in `O3`), never in another placement
  of the same part;
- it has every picked face, by a name that only that face had on the old
  body and only one face has on the new one, on a surface of the same type;
  a name that a rebuilt sheet gave anew is looked through (below);
- a picked edge or vertex is there between those faces: as many edges
  between the two as before, on curves of the same type;
- it did not have these faces before the update, no other body has them all
  now that did not then, and no other body that went had them.

A sheet feature rebuilds the sheet, and its faces get other names: a piece of
the front that a cut had split (`F3:sheet_front(0)#1`) is whole again
(`F3:sheet_front(0)`), and the wall of a hole (`F5:side0`) lies along a curve
of the sheet (`F3:sheet_side0(F5:sheet_curve(0))`). Such a face is the one
that the same feature made, on the same surface at the same place (within
0.01 mm). A curve's number only counts the curves its feature made, so it
tells a hole that moved only where that feature made no other. A hole that
moved in the same update as its name changed is not told: `owner_changed`.

The order of bodies and faces and a hole's size decide nothing. A
body named alone (a Combine's tool, a drawing view's body) goes to the one
new body with any of the names that only the old one had.

A pick that goes nowhere is marked as a gone face is (`F3:replaced(…)`), and
the update's `messages` say why, one line per feature:

| What became of it | The message | In `broken` |
|---|---|---|
| a face is gone | `Joint1: a face it uses on Board is no longer in the linked design; it stays, marked as broken, until it is given another face` | |
| the faces are there, their edge is not (`an edge`, `a vertex`) | `Joint1: an edge it uses on Board is no longer in the linked design; …` | |
| the body is gone with all of it | `Joint1: the body it uses on Board is no longer in the linked design; …` | |
| several bodies have it, or another than its own | `Joint1: the geometry it uses on Board may be on another body of the linked design now, and which one could not be told for certain; it stays, marked as broken, until you edit it and pick the geometry again` | `"reason": "owner_changed"` |

A joint on such geometry has an error that says to pick it again: `the edge
it uses was not found when the linked design of Board was read again: pick
the edge again`, or, when its body is not there, `the body it uses is no
longer in the linked design of Board: another body may have its geometry now,
so pick the geometry again`. Neither says that the geometry was deleted. The
ids are in the error's detail. `edit_feature` with another `geometry` in the
broken origin repairs the joint; everything else of it and its dependents
stay.

Code: `core/model/src/document/linked_faces/owner.rs`, `core/model/src/joints.rs`
(`StepResolver::lost_in_link`, `left_linked_design`). Tests: `core.model`
(`owner.rs`: the changed and the kept body, face numbers that changed, names
given anew, links kept by the body, lists of edges, two placements, a hole and an edge that are gone, two bodies with the
hole), `core/model-tests/links/src/linked_owner_7366_tests.rs` (a joint's error
when its body or its face is not there), `cli.link_body_replaced` (a sheet
metal plate cut in two by an Extrude Cut, then by a Sheet Cut: joints,
dimensions and an axis with a link by the preview, the update, a second update and
back; a hole gone, a rim cut away and holes cut in two).

## Libraries for a newer MitCad

A library's version may need a newer MitCad than the running one: its
manifest names the oldest MitCad that can use it in `min_mitcad`
(docs/libraries.md, "Versions for a newer MitCad"). Such a version is
listed, but neither downloaded from MitCad Cloud nor inserted, and
the newest version that this MitCad can use is taken in its place. The
answers say so in two fields, each null when there is nothing to say:

```json
{"needs_mitcad": {"library": "Example bolts", "mitcad": "0.97.0",
                  "text": "Example bolts needs MitCad 0.97.0 or newer."},
 "newer_needs_mitcad": null}
```

- **`needs_mitcad`**: the version answered is for a newer MitCad. For a
  library: no version of it works in this one, and its newest is listed.
- **`newer_needs_mitcad`**: the version answered works; a newer one waits for
  the MitCad named (`A newer version of Example bolts needs MitCad 0.97.0 or
  newer.`; of several, what the newest needs).

`library` is the library's name for people, `mitcad` the version of MitCad.

| Where | What it says |
|---|---|
| `library_list`, `library_fetch`, `installed_libraries` | both fields of each library, for the version used here (`rev`) |
| `library_show` | both, for the version shown: `rev` when given, else the one used here |
| `library_search` | both on each component; the components of a library without a version that works are listed with `needs_mitcad` |
| `library_build_candidates` | components come only from versions that work; one that would fit, of a library without such a version, is in `refused` (a connection in `refused_connections`) with the `reason` and `needs_mitcad` |
| `library_configure` | `needs_mitcad` of the version read |
| every `versions` list, `link_target`'s too | `needs_mitcad` on each version from the newest down to the first that works; the older ones are not looked at and have null |
| `library_info` | both for the library, `needs_mitcad` on its `versions`, and `offered`: the newest approved version that this MitCad can use and the account may download, "" for none (`approved` stays the newest approved of all) |

**What is refused.** `insert_component` and `update_library_parts` with a
version for a newer MitCad fail with `Example bolts needs MitCad 0.97.0 or
newer`, and nothing changes; without a version, or with `HEAD`, they take
the newest that works. A design whose component is of such a version keeps
the bodies saved with it, and `update_links` says why.
`community_library_fetch` without a version gets the newest that works;
named, one for a newer MitCad is refused before any file of it is
downloaded, also when the cache has it:

```json
{"error": {"class": "needs_mitcad",
  "message": "Example bolts needs MitCad 0.97.0 or newer",
  "detail": {"library": "Example bolts", "mitcad": "0.97.0"}}}
```

**Where `library_info` reads it.** From the version's `min_mitcad` when the
service gives it; else from the library cache's manifest of that version,
when `cache` names the folder; else from `GET
/libraries/{ref}/versions/{version}`, whose answer has the manifest without
the files. A version is asked for once while MitCad runs, and one that could
not be read stops nothing: the download then says it.

**A field that is no version.** A missing or empty `min_mitcad` stops
nothing. A value that is no version stops nothing either; `library_list`,
`library_show`, `library_search`, `library_build_candidates` and
`library_info` name it in `notes`, a list of sentences (`Example bolts:
min_mitcad "soon" is not a version of MitCad and is not used`), which the
application writes into its log once each.

Code: `core/vcs/src/library/needs.rs` (`NeedsMitcad`, `VersionHead`: the
field is read also from a manifest that this MitCad cannot read otherwise,
`LibraryRepo::used`), `core/cloud/src/libraries.rs` (`offer`). Tests:
`core/vcs/src/tests/library_needs_7272.rs`,
`core/cloud/src/tests/library_needs_7272.rs`,
`tools/ui-library-needs-mitcad-test.sh`. The stand-in's control
`/fake/library-newer` takes `min_mitcad`, and its list of versions does not
give the field, as the service's does not.

## The frame that fits

A component with several mount frames, a press end and a threaded end, goes
in by the one that fits what was picked when the placement asks for it with
`frame_choice` `"fit"` instead of naming a `frame` (`insert_component` and
`mount_preview`; Place Component's Mount Frame *Automatic* asks so). Without
`frame` and `frame_choice` the first frame is used.

```json
{"query": "mount_preview", "library": {"id": "test-fittings", "component": "fitting", "config": "22 x 3/4"},
 "mount": {"frame_choice": "fit", "size": "by_hole",
           "at": {"occurrence": "Elbow:1", "geometry": {"body": "F1.b0", "edge": "E{F2:side0|F2:top}"}, "toward": [0, 0, 1]}}}
→ {"frame": "end_b", "frame_choice": {"by": "thread", "thread": "G 1", "diameter": 30.291,
   "place": {"body": "F1.b0", "edge": "E{F2:top|F3:hole0.wall}"}}, "size": {"config": "22 x 1", "…": "…"}, "…": "…"}
```

**The order.** What the target alone decides goes first, as without
`frame_choice`: a shaft groove's frame, the edge frames of [boards edge to
edge](#edge-to-edge), a foot on a grid or on a flat face. Then every frame
is compared with what the pick offers, and the first of these is taken:

| `by` | The frame |
|---|---|
| `thread` | a threaded end whose thread goes with the thread there: an outside one into a hole, an inside one onto a pipe's end |
| `diameter` | an end that fits by its diameter: a `shaft` into a hole, a `hole` onto a round end, a threaded end where there is no thread |
| `kind` | the first frame of a kind that goes on what was picked. At a thread the first threaded end of the side that goes there, though its size does not fit: `size_problem` then says so |
| `first` | none goes there: the component's first frame, and the placement is refused as before |

"Fits" is judged as [the size by the hole](#placing-on-a-hole-frame): in the
size the component has or, with `size` `"by_hole"` or `"by_diameter"`, in any
size it has. A size it has goes before another, then the side that was
picked before the other one, and of equal ends (a nipple's) the first in the
component's order. For the frames in `size_kept`, and without `size`, only
the size it has counts. The size is chosen for the frame taken.

**What a pick offers.** The end of a collar, a pipe or a nipple is a ring
with a round outside and a hole on one axis. A pick on its outer edge, its
outer round face, its flat face, the hole's rim or its wall offers both
sides, the one picked first. The two are one end when nothing goes on over
either of them and they end within the ring's width of each other, so that
a chamfer or a countersink changes nothing, and a flange under a neck is no
end. The way out of a round outside is its own, whatever side it is seen
from. When a thread took the only round face of the other side, the
component's own `hole` or `shaft` frame at that end is used. Of a thread
that is only a shape, its diameter counts.

A mount frame that is picked, by `at.frame` or as its joint origin, offers
its own thread, diameter and kind, and nothing else.

A component that is taken for the other side stands as if that had been
picked: on the hole's axis, to its shoulder, with its gap; the joint is on
the hole's rim.

**The answer.** `frame` has the name of the frame taken, and the placed
component's joint is on that frame; the wish is not kept. Replace
Component, Edit Joint and Mount Component keep the frame there is.
`frame_choice` says why it was taken:

| Field of `frame_choice` | Value |
|---|---|
| `by` | `thread`, `diameter`, `kind` or `first`, as above |
| `thread` | the thread there that the end goes with (`G 1`), by `thread` only |
| `diameter` | the diameter of the hole or the round end there, mm; left out where it is not known, and by `kind` and `first` |
| `place` | the geometry the component goes on, when that is the other side of what was picked: the hole's rim (`target.geometry` has it too). Left out otherwise |

A size that a person set and that does not fit gives one of these as
`size_problem`, for a hole or a `round end`: `Fitting in this size does not
fit the hole's thread G 1`, `Fitting in this size does not fit the hole,
which is 30.3 mm in diameter`.

Code: `core/model/src/document/mount_choice.rs` (the order),
`core/model/src/document/mount_ends.rs` (what a pick offers),
`core/model/src/document/mount_size.rs` (`fits`, `kept_size`),
`core/model-api/src/mounts.rs`. Tests:
`core/model-tests/joints/src/frame_choice_7310_tests.rs` and, for boards,
feet and grooves, `mount_system_3997_tests.rs` and `mount_groove_tests.rs`
beside it (mock kernel), `cli.mount_frame_choice` (the real kernel) and
`tools/ui-mount-frame-choice-test.sh`.

## Flow data of components

What a component tells about the flow of a liquid or a gas through it:
its ends (its mount frames), the laws of the paths between them, junctions and stores. The format of a block, with an example of each
kind of part, is in
[docs/libraries.md](../../../../docs/libraries.md#flow-data). The design keeps a
block as it is written. Its values are worked out when they are read, so
they follow every change of a parameter, a row or a component's options.
MitCad does not calculate flows with them yet.

| Command | Fields | Effect |
|---|---|---|
| `set_flow_data` | `component` (uid or name; the design's root when left out), `data` (the block), `sources` (an object by ids, merged into the design's sources; a null takes one out) | sets the component's block in the place of what it had; undo step `Set Flow Data of Pump`, nothing recomputes; expressions are kept trimmed, with decimal points; refused in words: a value that cannot be worked out (`the path main: a value cannot be worked out: …`), an end without a mount frame (`the end end_c: there is no mount frame of its name`), a list that is not one, a path without an id or with one that is there already, a linked component, and a component made from a design with options that has flow data (`the flow data of … are those of the design it is made from; they change only there`); an unknown key or kind is kept; result the component's entry as the query gives it |
| `edit_flow_data` | `component`, `changes` (keys of the block with their new values, a null takes a key out), `sources` | changes these keys whole, what is left out stays; undo step `Edit Flow Data of Pump` (none when nothing changes); refused as `set_flow_data` is, and for a component without flow data (`… has no flow data`); result the entry |
| `remove_flow_data` | `component` | removes the block with the sources that no other block names; undo step `Remove Flow Data of Pump`; result `component` |

| Query | Fields | Result |
|---|---|---|
| `flow_data` | `component` (uid or name) or `occurrence` (its component's), or neither | the component's entry (refused without flow data: `… has no flow data`); without fields `components`, the entries of all that the design uses, each component once |

An entry has:

- `component`, `name`;
- `origin`: `own` (its own block, which the commands change), `design` (the
  design it is linked from gave it), `options` (its source design's, in its
  row and options) or `mirrored`;
- `row` (its configuration row, or null) and `options` (its options as
  written);
- `written`: the block as written, or null; `sources`: the sources that it
  names;
- `evaluated`: the block with numbers only, points inline and its
  `sources` in it, without the paths, junctions and stores whose `when` does not
  hold and without suppressed ends and the paths to them. A part that
  gives no value has `not_calculated` with why;
- `problems`: the parts whose values are not worked out, each `part` (`end`,
  `position`, `path`, `junction`, `store`, `block`), `id` and `text`;
- `not_calculated`: every part that a calculation gives no number for, in the
  same form: the problems, a path whose loss is not known, an unknown key or
  kind;
- `replaced_by`: the component around it whose flow data take the place of
  its own (`component`, `name`), or null.

- **Renames and deletes:** renaming a mount frame, a parameter, a table or
  a column rewrites the blocks. A parameter, a table, a column or a mount
  frame that a block uses cannot be deleted (`… is used by the flow data of
  Pump`), and a feature's parameter that a block uses stays as a user
  parameter when the feature goes. The `tables` query lists no problem for a
  table whose rows a block picks by a key, because each point of a curve
  repeats it.
- **Inserts:** the data go with a component as [purchased
  items](#purchased-items-of-a-design) do. A design inserted with options
  gives them from its kept source in the component's row and options. A
  linked design, and a copy without its features, has the evaluated block,
  which is read again with the design's file, a new version of the library or
  another row. A copy with its features (Insert as a copy, Paste, Make
  Unique, Convert to Features, Save Component as Design) keeps the block as
  written, and the parameters and tables it reads come along under the names
  they get.
- **A design taken as one body** (linked without its components, or a
  part with options) gives its own block, or that of its only component with
  one. When several components inside it have flow data and it has none itself,
  they are not calculated, because it is not known how they are connected.
- **A mirrored component** has no mount frames, so its entry says that it is
  not calculated.
- **Libraries:** `library_check` looks at the data in every row; its answer
  has `drops`, each path's drop at 1 m/s in words. A component in the
  answers of `library_show` has `flow`: `laws` (the kinds of its laws) and
  `all_known` (whether every path is known in every row), or null without
  flow data and while the design is not read.

Code: the format `core/model/src/flow_data.rs`, the document
`core/model/src/document/flow_data.rs`, what goes with an insert
`document/given_facts.rs`, the check `core/model/src/flow_data/check.rs` and
`core/vcs/src/library/flow.rs`, the commands `core/model-api/src/flow_data.rs`.
The reference calculation that proves the format reads only `evaluated`:
`core/pipe-flow`. Tests: `core/model-tests/links/src/flow_data_7193_tests.rs`,
`core/vcs/src/tests/flow_data_7193.rs`, `core/pipe-flow/tests`, `cli.flow_data`.

## Pipe ends

A mount frame ([Mount frames](#mount-frames)) may say that it is an end of
a piping component: `mount.port`. The Piping tool
([Piping](build.md#piping)) joins components by these ends; a frame without it is as before.

```json
{"type": "joint_origin", "geometry": "F5",
 "mount": {"name": "end_a", "kind": "hole",
           "port": {"joint": "press", "side": "inside", "size": "Size", "diameter": "D", "depth": "Depth"}}}
{"type": "joint_origin", "geometry": "xy", "flip": true,
 "mount": {"name": "face", "kind": "face",
           "port": {"joint": "flange", "size": "DN 50", "class": "PN 16", "standard": "EN 1092-1", "gap": 2,
                    "bolts": {"count": 4, "circle": 125, "hole": 18, "size": "M16", "thickness": 18}}}}
```

| Field of `port` | Value |
|---|---|
| `joint` | `thread`, `press`, `butt_weld`, `socket_weld`, `flange`, `solder`, `compression`, `push_fit`, `glue` or `groove`; required |
| `side` | `outside` or `inside`; none for `butt_weld` and `flange`, required for the others |
| `size`, `class`, `standard` | texts: the size as the library writes it, a flange's pressure class, the standard |
| `diameter` | the pipe's outside diameter; required but for `thread` and `flange` |
| `wall` | the wall of a welded end, less than half the diameter |
| `depth` | the insertion depth, required for an `inside` end; not for `thread`, `butt_weld` and `flange` |
| `gap` | a butt weld's root gap or a flange's gasket, 0 or more |
| `bolts` | a flange's, required there: `count` (2 to 200), `circle`, `size`, optionally `hole` and `thickness` |

- The frame lies at the end with its z out of the component; a flange's x
  axis lies midway between two bolt holes.
- Every value is a number or a text, or a parameter or an expression of
  them: a plain string that is a text of the design's parameters is taken as
  one, as a grid's `system` is.
- A `thread` end has the frame's `thread` ([Threaded ends](#threaded-ends))
  on the same side; no other end has one.
- `mount_frames`, `mount_preview` and `insert_component` give a frame's
  `port` with the values of its row.
- A library's `mounts` have the same `port` with the numbers of the design as
  saved, and its `piping` block says what the component is
  ([docs/libraries.md](../../../../docs/libraries.md#piping-components)). A
  component placed with options keeps the block in its library source
  (`piping`), beside `build`.
- Refused in words, such as `a socket gives its insertion depth`, `a
  flange gives its bolts` and `a pipe end gives the pipe's outside diameter`.

An end may have other joint origins of its own, such as a mount frame at the
stop of a socket: one on its axis that points the same way, from the rim to
the `depth`, is the same end, so a joint on it takes the end.

Which ends go together (`core/model/src/pipe_fit.rs`): threads as
`thread_mates` compares them; a plain pipe end (`press`, `solder`,
`compression`, `push_fit`, outside) into any of their sockets of its
outside diameter; a butt weld's or an outside socket weld's end into a
socket weld; `glue` and `groove` into their own; butt welds by the outside
diameter, with a note where the walls differ; flanges by size, pressure
class, standard and bolt circle.

**The piping libraries.** `library_piping` (a library command) lists the
libraries on this computer with piping components, each at the version that
this MitCad uses (one that has only versions for a newer MitCad is left out,
as in `build_piping_choices`): `libraries`, each with its `id` and `closed`
(true for one for Pro or Enterprise subscribers), and `designs_read`, how many
designs of libraries were read for their ends since the program started (an
index has them, so none is). With `offers` false it also forgets what
`piping_libraries` kept.
`piping_libraries` (a MitCad Cloud command; `service`, `cache`: the library
cache's folder) asks which of MitCad Cloud's the account may download: those
with a component in the curated group Piping and a version that it can fetch
and this MitCad can use, the newest such one. It answers `shown` (one of them
is for Pro or Enterprise) and `libraries` (each `library`, `name`, `version`,
`access`, `on_computer`), and keeps the components of those that are not on
this computer in the cache (`mitcad-piping-offers.json`), from their manifests
and indexes alone, so that `build_piping_choices` lists them
(`picked.offered`: the version to get with `community_library_fetch` before it
is placed). While `subscriber_libraries_shown` is false it answers `shown`
false and offers nothing. A library without an index is not offered.

```json
{"cmd": "library_piping"}
```
```json
{"cmd": "piping_libraries", "service": "https://cloud.mitcad.org", "cache": "/home/me/libraries"}
```

Code: `core/model/src/features/mount_port.rs` (`MountPort`),
`core/model/src/pipe_fit.rs`, `core/model/src/piping_parts.rs` (the block
and a design's ends in every size), `core/vcs/src/library/piping.rs`,
`core/cloud/src/piping.rs`. Tests: the unit tests of the first two,
`core/vcs/src/tests/library_piping_7161.rs` and
`core/cloud/src/tests/piping_7161.rs`.

## Mount Component on a flat face

`build_mount` puts a component on any flat face of a solid body: of a
component, of a component in a subassembly, of an imported STEP body, of a
body of the Build host itself (`at` without an `occurrence`). A pick on a
long side of a profile placed with the Build tab stays a mount on that side
with the same fields, joint and record ([Mounting](#mounting)), unless the
request has `place`, `center`, `existing` or `measure_from`, which are of a
face only; so is
a click with `snap` near holes of the side that the component's mount holes
fit.

```json
{"cmd": "build_mount", "component": "Bracket",
 "at": {"occurrence": "O2", "geometry": {"body": "F5.b0", "face": "F5:top"}, "point": [31, 42, 10]},
 "place": {"edge1": {"body": "F5.b0", "edge": "..."}, "offset1": 30,
           "edge2": {"body": "F5.b0", "edge": "..."}, "offset2": "margin", "angle": "30 deg"},
 "hole": {"kind": "drill", "depth": "through"}, "holes_in": "occurrence"}
```

Refused in words with nothing changed: a face that is not flat, a mesh, a
surface body, a face of the component being mounted or of what it holds, a
component that holds the one being mounted.

### Where it lies

The place puts the **middle of the component's mount holes** (the center of
the rectangle around their centers; the origin of its mount face's frame
when it has none), and the component turned by the angle about the face's
normal: 0 lines it up with the face's longest straight edge.

- **`place`** `{edge1, offset1, edge2, offset2, angle}`: a placement as the
  definitions' `at` gives it ([Placement by picked
  geometry](holes-machine-elements.md#placement-by-picked-geometry)): the
  distances from two straight edges of the face, numbers or expressions.
  It takes no `offset`, `flip` or `align`. With both edges, neither
  distance and a point in `at`, the distances are those of the point, each
  square to its own edge whatever the angle between the two: the preview
  answers how far a point of the face lies from two edges. Parallel edges
  are refused in words.
- **`center`** in place of the edges: `middle`, the face's middle (the
  middle of its outline along and across its longest straight edge), or
  `circle`, the center of a round face's outer circle; `offset1` and
  `offset2` are then distances from it along that edge's direction and
  square to it (0 when left out). A face that changes its size keeps the
  component in its middle.
- **`existing`** `[{hole, edge}]`: over holes that are there, each of the
  component's hole frames (`hole`, its name) with the rim (`edge`) of the
  hole it lies over. The first two fix the place and the turn, so that the
  component follows those holes; with one hole `place.angle` turns it.
- **None of them:** the click (`at.point`). With `at.snap` (mm) it goes to
  the nearest place where every mount hole in use lies over a round hole of
  the face, axis on axis within 0.01 mm, or into the face's middle, when
  one is within that distance; else it is measured from the two nearest
  straight edges, on a round face from its center.
- **`measure_from`** `{edge, reference}` with any of them: another straight
  edge to measure from. The component stays where the other fields put it,
  with its turn, and `edge` takes the place of `edge1` (`reference` 1) or
  `edge2` (2), the distances measured anew; without `reference` that of the
  one it runs with most nearly. An edge parallel to the reference that would
  stay is measured beside the one it replaces. A component on the face's
  middle, a round face's center or existing holes gets the two straight
  edges nearest to it first. The preview's `on_face` gives the new `edges`,
  `distances` and `fields` to send; `build_mount` takes it too and keeps
  only what came of it.

The component is held by a **Rigid** joint whose origin B is the face with a
`place` of its own (`edge1`, `edge2` or `center`, `distance1`, `distance2`,
`align`, `toward`): it follows the face when the face moves, and keeps its
distances when the face changes its size. `build_mounts` lists `place`,
`center` and `existing` in `mount` as `build_mount` takes them.

### Where the holes go

- **Into the component it is mounted on**, as linked points and Hole
  features there, when it is placed once and not linked: the holes of a
  profile, on the face.
- **Into the assembly** (the Build host) when it is linked or inside a
  linked component, so that its file is not changed; when its design policy
  allows no references to others; and by `holes_in` `occurrence`. They are
  [assembly cuts](assemblies.md#assembly-cuts) that follow their
  references: a hidden construction plane on the component's mount face,
  linked points and Hole features of the assembly whose `cut_scope` names
  the occurrence and has `follows`. The holes go with the component when
  its mount or joint is edited, and with the target when it is moved by its
  joint, an earlier edit, Drive Joint or a drag. Update Link cuts them
  again. The Cut List lists them for a profile's occurrence.
- **`holes_in`** `occurrence` (the default: only the occurrence clicked) or
  `all` (every occurrence: into the component) is for a component that is
  not linked and is placed more than once, or is in a subassembly that is.
  Given for another it is not read. A mount made before this field, with
  its holes in such a component, keeps them there.

The preview says which: `holes_in_assembly`, `holes_in` (null where there is
no choice) and `holes_note` (`Machined in this assembly; its own design
stays as it is.`, or the policy's reason; null for holes in the component).

### Hole kinds on a face

Drill, Tapped, Rivet nut, None, the depths and the hardware are those of
[Hole kinds and hardware](#hole-kinds-and-hardware), measured in the clicked
body alone; First wall in a solid block goes through the block. A slot nut
on a face is refused (`a slot nut goes into a slot of a Build profile:
choose Drill or Tapped here`).

With `hole.kind` left out nothing is cut where a hole is there already; a
component over two of four holes gets the other two. A kind given is cut as
given. The screw of a hole that is there goes by what it is: a threaded
hole by its thread, known from its feature; an imported hole whose diameter
is between the minor diameter and the tap drill of an ISO coarse thread by
that thread; another through hole as a clearance hole, with a nut when
`nut` is on. Its length stays within a blind hole. A hole the screw does not
fit gets none, with a warning in words.

### What does not fit

Each hole's `fit` in the preview is `fits`, `breaks_edge` (a warning: `a
hole breaks through the edge of the face`) or `no_material`: its axis meets
no material of the face, past its edge or over an opening. With one of
those `build_mount` is refused in words (its hole frames and places are the
error's data for agents) and the preview has `blocked` `{message, holes:
[{index, frame, at}]}`; with `hole.kind` `none` it is a warning. A component
that reaches over the edge gets no message.

`repeat` on a face goes along the direction of the first reference (of
`edge1`; else of the face's longest straight edge), each copy with its own
holes and screws; one that does not fit is refused by its number (`copy 3
does not fit: …`), in the preview as its entry's `blocked`. A pattern's copy
lands on a flat face of the same component, or on a profile's side.

### The preview's `on_face`

`on_face` is null on a profile's side, else, in the design's coordinates:

- `measured_from`: `edges`, `middle`, `circle` or `existing`;
- `geometry`: the face; `fields` `{place, center, existing}`: the place as
  `build_mount` takes it, for a click as where the click put it;
- `frame` (`origin`, `x`, `y`, `z`: the place without its angle), `at` (the
  middle of the mount holes), `from` (the face's middle or center);
- `edges` `[{geometry, ends}]`, `distances` (mm) and `ways` (the unit
  directions in which the distances grow; null on existing holes);
- `angle` (radians), also where existing holes give it;
- `matches`: every place over holes that are there, the nearest to the click
  first: `at`, `angle`, `existing` (to send) and `holes` `[{centre,
  diameter}]`.

A hole's `existing` is `{diameter, thread, size, imported, depth}` (`depth`
null through) for one that is there and used as it is, else null. `thread`
names its thread, a coarse one by its size alone (`M5`, but `M8x1`).

```json
{"query": "build_mount_preview", "component": "Bracket",
 "at": {"occurrence": "O2", "geometry": {"body": "F5.b0", "face": "F5:top"},
        "point": [60.5, 40.2, 10], "snap": 4}}
```

The same component measured from another edge, where it is:

```json
{"query": "build_mount_preview", "component": "Bracket",
 "at": {"occurrence": "O2", "geometry": {"body": "F5.b0", "face": "F5:top"}, "point": [60.5, 40.2, 10]},
 "measure_from": {"edge": {"body": "F5.b0", "edge": "E{F5:side1|F5:top}"}}}
```

Code: `core/model-build/src/mount_face.rs` (`plan_on_face`, `hole_home`,
`poses`, `landing_face`, `face_mount_json`), `core/model-build/src/mount.rs`,
`core/model/src/document/target_face.rs`, `core/model/src/face_outline.rs`,
`core/model/src/features/joint_place.rs`,
`core/model-build/src/cut_list.rs` (`machined_apart`). Tests:
`core.model.build-frames` (`mount_on_face_tests.rs` and its folder, the
mock kernel),
`cli.build_mount_face` (the real kernel: an imported STEP block, a linked
plate and Update Link, one of four occurrences, four threaded holes) and the
UI test `ui-build-mount-face` (app/command-notes/mount-on-a-face.md).

### Failed features of a placed part's source

A placed library part or linked design can lose a piece: a feature of its
source fails in the values the part has, or since the design was changed,
while other bodies of the source are still built. What is
built is placed, and what failed is a warning, so existing designs open as
before. A source with no body left fails the part as before ("its design
builds no bodies (…)"), and an update that finds none keeps the saved
bodies.

- The feature that holds the placed component's bodies (a derived part, or a
  link's base feature) has a warning for each failed feature: "<feature> in
  <source> could not be built: <reason>". The source is named by the library
  part's designation or name, else by the design file's name without its
  ending. They are among the feature's `notices` in the `timeline` query and
  its `warnings` in the `feature` query, and stay while the source fails.
- The answer of the command that brings the failure in names each once, the
  component before it: in `link_messages` of an insert (also when it places
  a component the design has again) and of `set_component_parameters`, in
  `messages` of `update_link`, `update_links` and `set_link_parts`. A change
  of options names it for each component it reaches (the component's
  variants, the parts inserted with it), and `set_occurrence_parameters` for
  the component the occurrence moves to. A parameter edit that a part's
  options follow has them in `warnings`, as any feature's new warning; a line
  there is not repeated in `warnings`.
- The `components` query gives the component's `source_failures`:
  `source`, `feature` (the feature here that warns) and `failures` (each
  `feature`, `message` and, where it says more, `detail` with the source's
  names and ids). Left out when nothing failed.
- Counted: failed features in a component the source shows. Left out: one
  that would only make or change bodies the source hides, and, for a link of
  chosen parts or one part of a library design of several, one that does not
  concern them. A suppressed, rolled back or deleted feature did not fail;
  one that fails because another is suppressed did.
- Two components with the same source and values both warn, though the
  source is evaluated once. Undo and Redo give the warning back with the
  geometry.
- A plain link keeps what failed when its design was last read. The design
  file has it at its top level, `linked_failures`, by the uid of the link's
  feature, so that a MitCad without it opens the design; opening the design
  does not read the source for it. A design saved by a MitCad without it has
  none until its links are next read.

```json
{"cmd": "insert_component", "library": {"id": "mitcad-parts", "component": "star-knob-d25-m5"},
 "parameters": {"D": "15 mm"}}
→ {"component": "C1", …,
   "link_messages": ["Star knob D25 M5: Lobe 1 in Star knob D25 M5 could not be built: the cylinder does not touch any participant body", …]}
```

Code: `core/model/src/source_failures.rs` (what counts, the texts, the
link's warnings), `core/model/src/document/unbuilt_bodies.rs` (what a
reading keeps and says), `core/model/src/features/derived_part.rs`. Tests:
`core/model-tests/links/src/source_failures_7658_tests.rs`,
`core/model-tests/api/src/linked_failed_bodies_7200_tests.rs` (every reading)
and `cli.source_failures_reported` with the geometry kernel.

## Metric and inch components

`library_show`, `library_search` and `library_build_candidates` give each
component its `unit_system`: `"metric"`, `"inch"`, `"both"`, or null when it is
not known. The `refused` ones of `library_build_candidates` have it too. The
pickers' Units filter hides a component that is wholly of the other system, and
no other.

```json
{"id": "inch-hex-nut", "standard": "ASME B18.2.2", "unit_system": "inch", "…": "…"}
```

It is the manifest's `unit_system` of the component, else what its clear signs
say, and `"both"` for a component with a `piping` block (docs/libraries.md,
"Metric and inch components"). `library_check` refuses another value: the
manifest cannot be read. `library_add` keeps the field of the component it
replaces.

The cards of `library_components` and the component of `link_target` have the
field as well. MitCad Cloud's cards do not give it: the card's `standard`, `tags`,
`category` and `group` are read for the same signs. A card that has a
`unit_system` keeps it. The `components` of `community_groups` count all of them,
metric and inch; `components_shown` those of a choice
([Standards by region](#standards-by-region)).

Code: `core/vcs/src/library/units.rs` (`Manifest::unit_system_of`,
`unit_system_from_signs`), `core/cloud/src/libraries.rs` (`mark_unit_system`).
Tests: `core/vcs/src/tests/library_units_7713.rs`,
`core/cloud/src/tests/libraries.rs`.

## Standards by region

`library_show`, `library_search` and `library_build_candidates` give each
component its `standards_regions` beside `unit_system`: a list of
`"international"`, `"europe"`, `"north_america"`, `"japan"`, `"korea"`,
`"china"` and `"india"`, in this order, or null when the region is not known.
The `refused` ones of `library_build_candidates` have it too. The pickers'
Standards filter hides a component whose regions are all other ones than the
one it is on, and never one with `"international"` or null.

```json
{"id": "clevis-pin", "standard": "ISO 2341", "standards_regions": ["international", "japan"], "…": "…"}
```

It is the manifest's `standards_regions` of the component, else what its
`standard` and its rows' `standards` name (docs/libraries.md, "Standards by
region"). `library_check` refuses another value: the manifest cannot be read.
`library_add` keeps the field of the component it replaces.

A component with rows has `regions_by_standard` beside its `standards`: an
object with the regions of each of them, those not known left out. By it a
picker finds the row's standard of its user's region, and gives it as
`library.standard` of `insert_component`:

```json
{"standards": ["ISO 2338", "JIS B 1354"],
 "regions_by_standard": {"ISO 2338": ["international"], "JIS B 1354": ["japan"]}}
```

The cards of `library_components` and the component of `link_target` have
`standards_regions` as well. A card that has the field from MitCad Cloud keeps
it, without the regions that this version does not know; an empty list there
says not known, null here. For a card without it the card's `standard` is
read.

**Counts under a choice.** `community_groups` takes `units` (`"metric"` or
`"inch"`) and `region` (one of the regions but `"international"`), both
optional; any other value counts all. They go to MitCad Cloud as the
`unit_system` and `standards_region` of `GET /community-groups`. A service that counts so gives each group, beside
`components`, `components_shown`: how many of those the filters on these
choices show, by the rules above and those of `unit_system`. A service that
does not leaves it out, and the pickers then show no number for a group until
its components are read.

Code: `core/model/src/standards_region.rs` (the list of bodies,
`regions_of_standards`), `core/vcs/src/library/regions.rs`
(`ManifestComponent::regions`, `regions_by_standard`), `core/cloud/src/libraries.rs`
(`mark_standards_regions`, `GroupChoice`). Tests:
`core/vcs/src/tests/library_regions_7833.rs`,
`core/cloud/src/tests/libraries.rs`.

## A linked file that is not there

A linked design's file renamed or moved outside MitCad leaves its link
naming a file that is not there: the component keeps the bodies saved with
the design. `missing_links` lists such links, and `set_link_path` gives them
their files again (Locate Missing File, Resolve Missing Links).

| Command | Fields | Result |
|---|---|---|
| `set_link_path` | `component` (uid or name), `path` (its file: absolute, or relative to `base`), `with` (optional: [{`component`, `path`}], other links in the same step), `base` (optional, as `update_link`), `design` (optional: the open design's file, to refuse it and what links it), `hold_if_breaking` (default false, as `update_link`) | `links` ([{`component`, `path`}]: the links that get another path, as recorded), and `updated`, `messages`, `layers_left_out`, `broken` and `held` as `update_link` gives them |

| Query | Fields | Result |
|---|---|---|
| `missing_links` | `base` (optional), `used_by` (default false) | `links`: per linked design whose file is followed but not there, `component`, `name`, `path` (as the design saves it), `file` (where it is expected, absolute) and, with `used_by`, `used_by` (the files of the designs linked here, and of those they link, that link the same file). No file is read without `used_by` |
| `link_path_check` | `component`, `path`, `base`, `design`, as `set_link_path` takes them | `file` (absolute) and `path` (as the link would record it), or the error `set_link_path` would give |

- **Only the path changes.** The link names the file as an insert records it
  (relative to the design's folder where it can be). The component, its
  occurrences, features and names stay, and so does what uses them: joints,
  patterns, projections. There is no timeline feature.
- **The file is then read** as Update Link reads it. When it is the design
  the bodies were taken from, `updated` is empty and the line is "<name> is
  linked to <path> now". Another design gives its bodies; with
  `hold_if_breaking` a change that would leave items `broken` is not made
  (`held`).
- **One undo step** for all links of the command, `Locate Missing File
  <component>` or `Resolve Missing Links`. Links that name their files
  already: "Every link names its file already", no undo step.
- **What names the file beside the links** (drawing views and the drawing
  book of the linked design, assembly projections, the design kept by a link
  with options) names the new one too, when the old file is gone or no link
  names it any more.
- **Refused**, all links of the command with it: a component that is no
  linked design; a file that is not there, is outside the project, is not a
  design that can be read (for a circuit board's link, a board), is `design`
  itself or links back to it; and one whose design cannot be taken.
- **Not listed as missing:** a library part, and a link out of the project,
  which is not followed (`links` says why).

```json
{"query": "missing_links"}
→ {"links": [{"component": "C1", "name": "Pin", "path": "parts/pin.mitcad", "file": "/work/frame/parts/pin.mitcad"}]}
{"cmd": "set_link_path", "component": "Pin", "path": "stock/bolt.mitcad"}
→ {"links": [{"component": "C1", "path": "stock/bolt.mitcad"}], "updated": [],
   "messages": ["Pin is linked to stock/bolt.mitcad now"], "layers_left_out": [], "broken": [], "held": false}
```

The links of a project's other designs are the project's to repair:
`repair_links` ([Folders and designs](documents.md#folders-and-designs)).

Code: `core/model/src/document/link_paths.rs`, `link_updates.rs`
(`plan_links`). Tests:
`core/model-tests/links/src/moved_link_files_7826_tests.rs`, and
`cli.link_update_pending` with the geometry kernel.

## Frames in flexible occurrences

The mount frames of what a flexible occurrence moves are where its joints
stand now, at every depth of nesting
([Flexible subassemblies](assemblies.md#flexible-subassemblies)):

- `mount_frames` gives them there, through every flexible occurrence on the
  way from the root. A rigid occurrence of the same component and the
  component's own design keep theirs.
- `insert_component` with `mount` and `mount_preview` place on them there.
  While a component is edited inside a flexible occurrence of it, a click's
  `point` and `toward`, and the answers' `at`, `world`, `zones` and `edge`,
  are where the design shows the picked component; `placement` stays the
  new occurrence's in the active component, whose own joints may stand
  elsewhere.
- `build_piping_ends` and `build_piping_choices` give the pipe ends (`at`)
  the same way.
- Mount Component (`build_mount`, `build_mount_shaft` and their previews)
  takes the frames of a flexible component it places where that
  occurrence's joints have them.

Code: `Document::frames_in` and `host_world_on`
(`core/model/src/document/mounts.rs`), `path_transform_in`
(`document/components.rs`). Tests: `mount_tests.rs` in
`core/model-tests/joints/src/`, `mount_shaft_4605_tests.rs` and
`mount_component_4345_tests.rs` in `core/model-tests/build-frames/src/`.

## The names of linked components

A component linked from a design file is named by the first of these that
there is: the `name` given with the insert, the design's component name
(the name of its root component, unless that is the default `Root`), the
design's file name without its extension. A name that is taken gets the
next free number, as any component's.

| Command | Fields | Result |
|---|---|---|
| `use_source_name` | `component` (uid or name, linked from a design file), `base` (optional, as `update_link`) | `component`, `name`. The component is called as its design is now, whatever it was called here, and follows the design from then on; a formula of its name goes. One undo step, `Use Source Name of <the old name>`; none when it is so already |

The `components` query says of each component linked from a design file
where its name is from, `name_from`:

| `name_from` | The name |
|---|---|
| `source` | is the design's and follows it |
| `own` | was given in this design: with the insert, by Rename (also to the name it had), by a formula, before the component was made a link by Save Component as Design, or kept by Replace Component from the linked component replaced (one that follows its design still does when both designs give the same name). It stays, also while the design has the same name |
| `unknown` | is of a link saved before MitCad recorded this. It stays |

- **Following.** Update Link, Update All Links, opening the design and every
  other command that reads a changed file take the component name with it, as
  part of the same step. It is one name for all occurrences.
- **The file's name is no name to follow.** A design without a component
  name before and after leaves the component's name, also when the file was
  renamed or moved. When the design gets a component name, that is taken;
  when it loses it, its file's name of that moment is.
- **Numbers and qualifiers stay.** The number that made a name unique
  changes only with the name. The configuration row, the values of an
  occurrence and `Envelope` behind the name stay behind the new one
  (`Gearbox (Long)` becomes `Reducer (Long)`).
- **Unread.** A design that is not there, not followed or not readable
  leaves the last name; `use_source_name` is refused then.
- **Not for** copies (named after the file once), library parts (their
  designations) and circuit boards (their files): `use_source_name` is
  refused, and they have no `name_from`. Components inside a linked design,
  bodies and joints keep the names the design gives them.
- The design file has the record at its top level, `linked_component_names`:
  `"own"`, or `{"source": {"source": "Gearbox", "base": "Gearbox", "given":
  "Gearbox (Long)"}}` (the design's component name when it was last read,
  left out without one; what the name begins with; the name before its
  number), by the components' uids.

```json
{"cmd": "use_source_name", "component": "Drive"}
→ {"component": "C2", "name": "Gearbox"}
```

A design's component name is set by `rename_component` of its root or with
its summary ([Design properties](parameters.md#design-properties)).

Code: `core/model/src/document/linked_component_names.rs`,
`linked_policy.rs` (what a read file gives). Tests:
`core/model-tests/links/src/linked_component_names_7917_tests.rs`, a file
moved in a project: `core/vcs/src/tests/moved_links_7826.rs`; in the window
`tools/ui-linked-component-name-test.sh`.

## Searching components

`library_search` with `text`, `library_build_candidates` with `text` and
`library_match` find components by the same rules and put the best match
first.

**What is found.** Every word of the text has to be somewhere in the
component: its name, id, standards, sizes, keywords, the names of its groups,
description, supplier, part number or library.

- **A size** (`M5`, `M5x20`, `M5 x 20`, `M5 × 20`) is a row's name or the
  value of its first option, as the library's
  [index](../../../../docs/libraries.md#the-index) has them. No design is
  opened. `M5` finds M5x20 and not M50. Several sizes in one text have to be
  of one row.
- **A standard** is found however it is written (`DIN912`, `DIN 912`,
  `din-912`) and by its number alone (`4762`), also one that only a row names.
- **Singular and plural** find the same.
- **A misspelled word**, one that no component has, is taken for the nearest
  known word: one letter wrong in a word of four or five letters, two in a
  longer one. `corrected` then says what was searched for. With `correct`
  false it finds nothing.

**The order.** `match` says how good a match is:

| `match` | |
|---|---|
| 0 | the exact name, id, part number, standard or size |
| 1 | all words in the name, the standards and the sizes, one of them the word that says what the component is (screw in `Hexagon socket head cap screw`) |
| 2 | all words there, that word not among them |
| 3 | a word in the keywords or the names of the groups |
| 4 | a word that the name only mentions (screw in `Spacer for screw M5`), or that is a part of another word |
| 5 | a word in the description, the supplier or the library |

Among those with the same `match`, whole words come before the start of one,
words side by side before words apart, a component to a standard before
another, and a short name before a long one; else the libraries' order holds.
`library_build_candidates` orders by `match`, then by the fit. Without `text`
the order is as before and none of these fields is there.

**In the answer** of `library_search` with `text`:

- each component's `match`, and `found_rows`, the names of the rows that a
  size in the text names;
- `cloud_text`: the text as MitCad Cloud's search takes it, for the same
  components of the Community libraries;
- `corrected`: null, or `text` and `cloud_text` of what was searched for in
  place of the text.

| Command | Fields | Result |
|---|---|---|
| `library_match` | `text`, `items` (a list of components, each with those of `name`, `id`, `standard`, `standards`, `description`, `keywords`, `groups` (names), `supplier`, `part_number`, `library`, `library_name`, `designation`, `sizes` (a row's name, or `[name, first option's value]`) and `other` (more texts) that it has, and `found`: true for one that MitCad Cloud's search gave, which knows more of it: a word that is not in the fields does not leave it out), `correct` (default true), `language` | `found`: the best first, each `{"at", "match", "found_rows"}` with its place `at` in `items`; `cloud_text`, `corrected` |

```json
{"cmd": "library_search", "text": "scew M5 x 20"}
→ {"components": [{"id": "iso4762", "match": 0, "found_rows": ["M5x20"], …}, …], "hidden": 0,
   "cloud_text": "scew m5x20", "corrected": {"text": "screw M5 x 20", "cloud_text": "screw m5x20"}, …}
```

`mitcad-cli library search` lists the components in this order and says
`Showing results for “screw M5 x 20”` first.

**In another language.** `library_search`, `library_match` and `library_build_candidates` take a `language`:
an interface language's code (`fi`, `pt_BR`; `fi-FI` is `fi`). The words
of `text` may then be of that language, English or both. Without it, with `en` and with
a language that has no words, they are English only. The components' names and
all other fields stay as they are.

- A word counts as its English words do: `mutteri` finds what `nut` finds, in the
  same order. A word that means several things (*ruuvi*, a screw and a bolt) finds
  them all, each component at the best place that one of them gives it.
- Found are also another ending (*mutterit*), a compound's parts (*kuusiomutteri*), the
  beginning of a word (*mutt*) and a word without its accents (*ecrou*). Sizes, numbers and
  standards stay as they are written.
- A search whose words are all English finds the same in the same order in every
  language. When such a word is another one in the language too (the French
  *joint*, a gasket), what it finds so comes after, with a `match` of 6 or more.
- A misspelled word is corrected to the nearest word of the language or of the
  components; `corrected` says it in the language.

The answer adds `language` (the code used) and, for `library_search` and
`library_match`, `cloud_texts`: the searches to ask MitCad Cloud for, which wants every
word of one. The first is the text (as `cloud_text`), the others are the English
ones, at most four; a component of any of them is one of the search.

The words are data ([Words of the component
search](../../../../docs/translations.md#words-of-the-component-search)).
`mitcad-cli library search` has them with `--language`.

Code: `core/vcs/src/library/search.rs`, for another language `own_words.rs`
beside it. Tests: `search_7929.rs` and `own_words_7930.rs` in
`core/vcs/src/tests/library/`.

<!-- unfinished: loudspeaker -->
## Driver data of components

What makes a component a loudspeaker driver or a passive radiator: the values
of its data sheet, the faces of its cone and the curves measured of it. The format of a
block, its values and their units are in
[docs/libraries.md](../../../../docs/libraries.md#driver-data). A loudspeaker
study reads them from the component.

| Command | Fields | Effect |
|---|---|---|
| `set_driver_data` | `component` (uid or name; the design's root when left out), `data` (the block) | sets the component's block in the place of what it had; undo step `Set Driver Data of Woofer`, nothing recomputes; refused in words: a value that is no number, zero or below it, or above its limit, a value of the voice coil on a passive radiator, a measured curve whose frequencies do not grow, a linked component, and a component made from a design with options that has driver data; an unknown key is kept; result the component's entry as the query gives it |
| `edit_driver_data` | `component`, `changes` (keys of the block with their new values, a null takes a key out) | changes these keys, the keys of `values` one by one; what is left out stays; a component without driver data gets them; undo step `Edit Driver Data of Woofer` (none when nothing changes); refused as `set_driver_data` is; result the entry |
| `set_driver_cone` | `component`, `faces` (each `body`, `face` and, when it is placed more than once, `occurrence`) | keeps the faces that move as places in the component's own axes; an empty list takes them out; refused for a face that is not on the component's bodies or is gone; undo step `Edit Driver Data of Woofer`; result the entry |
| `remove_driver_data` | `component` | removes the block; undo step `Remove Driver Data of Woofer`; result `component` |

| Query | Fields | Result |
|---|---|---|
| `driver_data` | `component` (uid or name) or `occurrence` (its component's), or `data` (a block to look at before a command keeps it), or none of them | the component's entry (refused without driver data: `… has no driver data`); of `data` the same without `component`, `name` and `origin`; without fields `components`, the entries of all the drivers that the design uses, each component once |
| `driver_file` | `path` (a `.wdr`, `.frd` or `.zma` file) | what a driver's file has, nothing kept: `file` (its name), `what` (`values` of a `.wdr`, `response` of a `.frd`, `impedance` of a `.zma`), `values` (each `key`, `name`, `unit` and `value`), `others` (the lines of a `.wdr` that MitCad has no use for, each `key` and `value`) and `changes`, what `edit_driver_data` takes to keep it; refused with the line that cannot be read |

An entry has:

- `component`, `name`;
- `origin`: `own` (its own block, which the commands change), `design` (the
  design it is linked from gave it), `options` (its source design's) or
  `mirrored`;
- `written`: the block as it is written;
- `kind`: `driver` or `passive_radiator`;
- `closed_back`: true of a driver that does not meet the air of the box;
- `given`: the values given, each `key`, `name`, `unit` and `value`;
- `derived`: the values that follow from them, in the same form, in air of
  20 °C;
- `contradictions`: the given values that the others contradict by more than
  5 % (a sensitivity: by more than 2 dB), each `key`, `name`, `unit`,
  `given`, `follows` (what the others give), `difference` (percent, or dB of
  the sensitivity) and `text`; nothing is refused or changed because of them;
- `missing`: which value a loudspeaker study still needs, in words, or null;
- `problem`: why the block cannot be read, in words, or null; `kind`,
  `given`, `derived` and `contradictions` are then null;
- `unknown`: the keys that this version does not know and does not use.

```json
{"cmd": "set_driver_data", "component": "Woofer", "data": {
  "values": {"re": 5.6, "fs": 45, "qms": 4, "qes": 0.42, "vas": 14, "sd": 133, "xmax": 5},
  "source": "Data sheet"}}
```

A component's block takes the place of those of the components inside it: a
driver drawn of several parts has its data once. The data go with a component
as [flow data](#flow-data-of-components) do.

Code: the format `core/model/src/driver_data.rs`, what follows from the
values and the files `core/model/src/driver_values.rs`, the document
`core/model/src/document/driver_data.rs`, the cone `document/driver_cone.rs`,
the commands `core/model-api/src/driver_data.rs`. Tests:
`core/model-tests/links/src/driver_data_7998_tests.rs`.

<!-- /unfinished -->
