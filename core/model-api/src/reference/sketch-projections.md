# Sketch projections and profiles

The model API reference of projections of model geometry into sketches, profiles and references of sketches to other components. [README.md](README.md) lists every topic file.

## Feature definitions

### derive

```json
{"type": "derive", "bodies": ["F12.b0"], "links": {"F12.b0": {"source": "O3/O5"}}}
```

Copies of bodies of other components as new bodies of the feature's
component (`Derive<n>`). Each body is read in its own component at the
derive's point of the timeline and moved into the derive's coordinates by
the placements there, so a copy follows when its source changes or its
occurrence moves. The sources stay where they are.

- `bodies`: the bodies to copy, each once. The copies are the bodies
  `<derive>.b<j>` in the order listed, their faces named
  `<derive>:inst1(<name>)`.
- `links`: one occurrence link per body of another component, as a
  combine's `tool_links` ([Geometry of other
  components](#geometry-of-other-components)); a body without one is the
  derive's own component's.
- `from_component`: the component every body is copied from, in its own
  coordinates: no placement moves the copies, so they lie in the derive's
  component as they lie in theirs (a Mirror of components' mirrored
  component copies its source's bodies so, [Mirrored asymmetric
  components](solid-features.md#mirrored-asymmetric-components));
  not with `links` (`bodies copied in their component's own coordinates
  take no links`).
- Refused: an empty list (`no bodies selected`), a body listed twice
  (`body F12.b0 is listed more than once`) and a link for a body that is
  not listed (`body F12.b0 is linked but not derived`).
- Paste New and moves of occurrences carry the links like a combine's:
  Paste New of a component that holds the source's occurrence links the
  copy to its own copy of it.

The `.f3d` import brings a design's derived bodies in so: each body's
document is imported from its own file like the other documents the design
refers to (in [import-export.md](import-export.md): the components of
other documents in an `.f3d` design),
placed as a hidden occurrence of a component filled with its copy, where
the derive puts the body (the source design's placement of the body's
occurrence seen from the deriving design's placement there), and the
derive copies the body from it; `report.designs[0].components` then lists
the documents among `references` as for occurrences. A derive made in a
version of its source design that is not at hand (the design it was drawn
in found only at another version) and whose derive of the bodies at hand
is not the file's state comes in as a base feature of the bodies the file
stores for it, with the note that says so.

Code: `core/model/src/features/derive.rs`.

### reference_faces, reference_edges

```json
{"type": "reference_faces", "sources": [
  {"body": "F3.b0", "link": {"source": "O1"}, "whole": true},
  {"body": "F5.b0", "link": {"source": "O2"}, "faces": ["F5:end(r{...})"]},
  {"body": "F6.b0", "link": {"source": "O2"}, "edges": ["E{F6:side(...)|F6:end(...)}"]},
  {"body": "F8.b0", "faces": ["F8:end(r{...})"], "edges": ["E{...}"]}]}
{"type": "reference_edges", "sources": [
  {"body": "F3.b0", "link": {"source": "O1"}, "edges": ["E{F3:side(...)|F3:end(...)}", "..."]}]}
```

Bodies, faces and edges of the design, also of bodies of other components,
reused as geometry of the feature's component and linked to their sources
(`core/model/src/features/reference_geometry.rs`). A `reference_faces` is
the application's **Reference Geometry**: it collects whole bodies, faces
and edges as one body that follows them. A `reference_edges` joins edges
into one 3D curve.

#### Sources of a reference

`sources` lists one entry per body. Each holds the body, its picks and,
for a body of another component, its link as a Derive's (`{"source":
<occurrence path>, "target": <path>}`); a body of the feature's own
component needs none. A source of a `reference_faces` holds one of:

- **`whole`** (default false, left out when false): the body as it is, its
  solids or surfaces copied whole and moved into the feature's coordinates
  by the source's link; source j's faces are named `<F>:inst<j+1>(<face>)`.
  A whole body takes no `faces` or `edges` of it besides.
- **`faces`**: copied in place (as `offset_surface` copies them at 0) and
  moved by the link; source j's faces are named
  `<F>:inst<j+1>(<F>:offset(<face>))`.
- **`edges`** (beside or instead of `faces`): each edge copied as a free
  curve of the body (`Kernel::edge_copies`: its exact curve between its
  ends, apart from the other edges, also where they meet), moved by the
  link with the source's other members.

A source of a `reference_edges` holds `edges` only.

#### What a reference makes

- **`reference_faces`** makes one new body `<F>.b0`: every member of every
  source side by side in one compound (`Kernel::compound`), never sewn or
  fused. A whole solid, faces of two bodies that touch and single curves
  stay separate. A body of curves only is a body too (`body_kind` `empty`,
  its curves counted by `Kernel::free_curve_count`). Its solids and faces
  are picked and used as those of any body (a later Offset Surface of a
  face of the whole solid or of a copied face); its curves are drawn and
  exported with it and are picked by their names (below). The body is
  renamed with `rename_body`.
- **`reference_edges`** makes the feature's 3D curve, as an Intersection
  Curve's (`feature_curves` lists it; paths, loft rails, Project and
  Intersect take `{"feature": "F5"}`): the edges of every source joined end
  to end into one chain, its pieces `<F>:curve1`, `<F>:curve2`, ... in
  order.

#### Names of a reference's curves

A curve a `reference_faces` copies from an edge bounds no face, so it
cannot be named by two faces as other edges are. It carries a name of its
own instead, `<F>:curve(<edge>)` (the edge as the source lists it), wrapped
by the source's instance as the source's faces are: the curve of source j
is `<F>:inst<j+1>(<F>:curve(<edge>))`, and its edge name is the pair of
that name, as a seam's is the pair of its face:

```text
E{F7:inst1(F7:curve(E{F2:end(r{...})|F2:side(c3[c2,c4])}))|F7:inst1(F7:curve(E{F2:end(r{...})|F2:side(c3[c2,c4])}))}
```

- `features::reference_geometry::curve_edge` makes it. The body's edges
  list it (a pick of the curve in the view is named so), and any input
  that takes edges of a body takes it: a sweep's, pipe's or loft's path or
  rail `{"body": "F7.b0", "edges": ["E{…}"]}`, `sketch.project` and
  Intersect with it as `source`, a selection set.
- The name does not change when the source is edited or moved (it is the
  edge's name as listed, also where the source renamed the edge), so those
  features keep it through recompute, undo and redo, and saving and
  reopening.
- **Kept by the kernel.** `Kernel::edge_copies` takes the curves' names
  (`<F>:curve(<edge>)`, one per edge) and keeps each as the copy's own
  name; transforms (with an instance's name), compounds and a design's
  stored results carry it, and the edge is found by it (C++:
  `naming.hpp`'s `make_curve_name`, `Shape::name_free_curves`,
  `Shape::find_edges`).
- A detached reference keeps the names too (below).

#### Linked and detached references

- **Linked** (the default), the reference reads its sources at its point
  of the timeline: it follows their edits and their occurrences' moves. It
  refers to the source bodies' features as any feature does.
- **Detached** (`detached`, written by `detach_reference`): the definition
  keeps the shape the reference had, and the reference refers to nothing:
  its sources are kept for `link_reference` but not read, and they may
  change or be deleted.
  - Of a `reference_faces`: `{"brep": <the body's B-rep data, as a base
    feature's, its curves included>, "faces": [<its faces' names in the
    kernel's face order>], "curves": [<its curves' names>]}`. The body
    comes back with the same face names, so that later features keep their
    picks; none for a body of curves only.
  - `curves`: the own name of each free curve of the body (the `<curve>` of
    its edge name `E{<curve>|<curve>}`) in the kernel's order of its free
    curves, the order its B-rep data keeps; `null` for a curve without one.
    Left out when no curve has a name (a body without curves) and in files
    written without it: their detached curves come back without names
    (link the reference again, or pick the curve again). So a sweep or pipe
    path, a loft rail, a projection or an Intersect on a curve of the body
    still finds it after `detach_reference`, while the sources change or
    are deleted, through undo and redo, and after saving and reopening.
  - `Kernel::free_curve_names` reads the names when the reference is
    detached; `Kernel::with_free_curve_names` gives them back to the body
    read from the kept B-rep data, after its faces are named, as a new
    shape (the shape it is given is left as it is). Names that are not one
    per free curve, or a name given twice, are refused in words; the
    reference then fails with "the kept shape of this detached reference
    does not match its curve names".
  - Of a `reference_edges`: `{"curves": [<fixed curves, as a fixed
    path's>]}`.

```json
"detached": {"brep": {...}, "faces": [],
             "curves": ["F2:inst1(F2:curve(E{F1:bottom|F1:side0}))"]}
```

The link is changed by two commands, each one undo step (`Detach <name>`,
`Link <name>`):

```json
{"cmd": "detach_reference", "feature": "F5"}
{"cmd": "link_reference", "feature": "F5"}
```

| Command | Fields | Result |
| --- | --- | --- |
| `detach_reference` | `feature`: a linked `reference_faces` or `reference_edges` that built at the marker | `feature`, `linked` (false), `status`. Refused in words: another feature (`only a reference of faces or edges is detached`), a detached reference (`the reference is detached already`) and one without a result at the marker (`the reference has no shape to keep: it must build at the timeline marker`) |
| `link_reference` | `feature`: a detached `reference_faces` or `reference_edges` | `feature`, `linked` (true), `status`; the kept shape is dropped and the linked curves are named as they were. Refused in words: another feature (`only a reference of faces or edges is linked to its sources`), a linked reference (`the reference is linked to its sources already`) and a link that would fail (`the reference cannot be linked to its sources: ` with the reason the feature would give); the reference then stays detached. An `edit_feature` with new sources and no `detached` links it to them |

The `timeline` query gives each reference's `source_link`: `"linked"` or
`"detached"`. Code: `core/model-commands/src/document/reference_links.rs`,
`core/model-api/src/reference_links.rs`.

#### Refusals of a reference, and sources that cannot be read

- **Refused, in words:** no sources (a `reference_faces`: `nothing is
  selected: select bodies, faces or edges`; a `reference_edges`: `no edges
  selected`); a `reference_faces` source with nothing picked (`each body
  this reference lists needs the whole body, or faces or edges of it,
  selected`); a whole body with picks of it (`a body this reference takes
  whole needs no faces or edges of it selected as well`); a
  `reference_edges` source without edges or with faces or a whole body (`a
  reference of edges takes edges of each body it lists, and no faces`); a
  body listed twice with the same link (`a body is listed more than
  once`); a face or an edge listed twice (`a face is listed more than
  once`, `an edge is listed more than once`).
- **A source that cannot be read** fails the feature with what to select
  again: `a face this reference copies can no longer be found on its source
  body: edit the reference and select its faces again` (the same for an
  edge: `… select its edges again`), `the source body of this reference is
  no longer in the design: edit the reference and select its geometry
  again`, `the occurrence that placed the source of this reference is gone:
  ...`, `the edges do not join end to end into one chain: ...`; the detail
  names the source body and what the evaluation said.

#### Reference Geometry in exported files

- The body is written with its name (`rename_body`) to STEP, IGES and BRep,
  its curves included, alone (`bodies`) and with the whole design.
- In STEP it is a product of its own named after it, holding its solids
  (`MANIFOLD_SOLID_BREP`), its faces (`SHELL_BASED_SURFACE_MODEL`) and its
  curves (`GEOMETRIC_CURVE_SET`): a body with curves never shares the
  design's one part with other bodies. A collection of faces only is
  written as surface bodies are.
- **A lone body in a component.** A whole-design STEP export writes a named
  Reference Geometry body that is the only body of a component (not the
  design itself) as a part of its own named after the body, placed in the
  component's assembly: a body with curves, a collection of faces only, or
  of solids and faces (`ExportDefinition::body_product`,
  `geometry/io/src/xcaf.cpp` `TreeWriter::is_part`). An ordinary body alone
  in a component makes the component's part, named after the component;
  the rule is for a whole-design export of another component than the
  design itself.
- A body of curves only listed for a mesh format (STL, OBJ, 3MF, USDZ) is
  refused: `BC_1 holds only curves, which STL files cannot hold: export it
  to STEP, IGES or BRep`; with the whole design it is left out of such a
  file.

Code: `core/model/src/features/reference_geometry.rs` (`linked_faces`,
`curve_copy`, `curve_edge`, `DetachedFaces::of`, `DetachedFaces::shape`),
`core/model/src/exchange.rs` (`curves_only`, `export_bodies`),
`core/model/src/exchange/step_tree.rs`, `geometry/src/edge_copies.cpp`
(`free_curve_names`, `with_free_curve_names`), `geometry/src/shape.cpp`,
`geometry/src/import.cpp` (`compound`), `geometry/io/src/xcaf.cpp`,
`core/ffi-kernel/src/kernel/edge_copies.rs`.

Tests, `core.model-tests.links` (mock kernel):

- `reference_geometry_tests.rs`: faces of solids in two components as one
  unsewn surface body, renamed and exported by its name, following an edit
  and a move of a source; one body's faces; the refusals and a face that is
  gone; detached, the shape and a later Offset Surface of its face kept
  while the source changes and moves, saved and reopened, linked again,
  undo and redo of each change; a detached reference whose source was
  deleted refused a link; an edge chain of another component as a curve,
  detached and linked again.
- `reference_collection_3360_tests.rs`: a whole solid of one component, a
  face and an edge of two blocks of another, as one body where the
  occurrences place them; later Offset Surfaces of its faces; exported by
  name alone and with the design; following an edit and a move; saved and
  reopened; detached, kept while the sources change, saved and reopened,
  linked again, undo and redo; a body of curves only written to STEP and
  BRep, refused for OBJ when listed and left out of the design's OBJ; faces
  and edges of one body; the refusals.
- `reference_curves_3441_tests.rs`: a curve of a collection of a block's
  top face and edge as a sweep's path and a linked projection's source,
  through an edit of the block, undo and redo, and saving and reopening; a
  faces-only collection alone in a component asks for a part of its own,
  an ordinary lone body does not.
- `reference_curves_detached_3475_tests.rs`: a sweep along a curve of a
  collection of a block's top face and edge and a linked projection of it
  after Detach, a source edit, undo and redo, saving and reopening and Link
  to Source; a body of curves only; a file without the names, and names
  that do not match.

Tests on the real kernel:

- `geometry.reference_collection`
  (`geometry/tests/test_reference_collection.cpp`): edges copied as free
  curves and the refusals; a collection of a solid, a face and a circle,
  one of two faces and one of curves only, written to STEP alone and with
  their source bodies: the products, entities and names in the file, and
  read back the solid's volume, the faces' area and the curves' length; a
  copy's name carried by transforms in place and moved, a compound with a
  solid and a face and a stored shape, and found by `find_edges` and
  `curves_of` where it is; a faces-only collection and a solid-and-face
  collection alone in a component written as a product named after them,
  and without the request as the component's part; the curve names read
  and set again on the collection's B-rep data read back, and the
  refusals.
- `tools/cli/tests/reference_geometry*.json`: `cli.reference_geometry` (the
  touching tops of two blocks of two components as one surface body of two
  faces and 8 edges, not sewn, renamed `BC_PORT` and written alone to STEP;
  a chain of an edge of each block as a pipe's path; an edit of either
  block followed; detached, the body's shape and face names and the pipe
  kept while both blocks change; linked again, the updates resume; undo
  and redo of each detach and link), `cli.reference_geometry_step_read`
  (the STEP file read back: one body `BC_PORT` of two faces),
  `cli.reference_geometry_reopened` (saved linked, reopened: the shapes and
  the link kept and following an edit; detached and saved).
- `cli.reference_geometry_curves`
  (`tools/cli/ctests/reference-geometry-curves.cmake`): a sweep along a
  box's copied edge and a pipe along its linked projection follow an edit
  of the box, undo and redo; detached, they keep the kept curve while
  the box changes, through undo and redo;
  linked again, they follow.

## Profiles

### Profile selections

The `profiles` of extrude, revolve, sweep and helix select an area of
their sketch, the same in a preview and in the feature:

- A selectable area is one profile region: a face of the planar
  arrangement of the sketch's curves with its holes, as the application
  shows and highlights it. Nested and overlapping shapes are separate
  regions: squares A, B and C, each inside the one before, make the ring
  between A and B (B its hole), the ring between B and C and the square C;
  two overlapping shapes make each one's own part and their overlap.
- A sketch whose plane is a planar body face also uses that face's named
  boundary edges in the arrangement. They are transient profile geometry,
  not sketch entities or projections. A line across the face splits it; an
  octagon inside a circular face adds the region between them.
  Construction curves do not split profiles, face holes stay holes, and
  closed sketch regions outside the face remain selectable.
  - Such regions carry `"face_bounded": true` in `profiles` and the
    `sketch` query's `regions`. Their keys use `b{<edge>}` for a boundary
    curve, for example `r{b{E{F2:end(r{c2})|F2:side(c2)}}}`.
  - A one-sided open edge constructed from a sketch profile uses
    `b{O{<source profile face>|<source segment>}}` instead, for example
    `b{O{F2:patch(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})|c1[c4,c2]}}`.
    This names the actual source profile segment in its creating face's
    namespace; a profile Patch accepts regions of one sketch only. It is
    not an edge index, a coordinate-derived identity or a fictitious pair
    of adjacent faces. Ordinary face and edge selections keep their names;
    `O{...}` is a profile-boundary reference only.
  - Intersection ends use the same curve names; face edges in a hole also
    participate in the region's key. These are ordinary profile references
    accepted by Extrude, Revolve and the other profile consumers, including
    previews and joins or cuts.
  - Boundaries follow the supporting body on recompute. Redefining the
    sketch onto another plane, or offsetting it off its face, removes them;
    a feature using one then reports `has no profile`, rather than falling
    back to a remaining region sharing only a sketch curve. Source-profile
    boundary provenance follows explicit operation history and survives
    stored results and save/reopen.
  - A boundary without a usable named edge or unambiguous source-profile
    provenance retains the sketch's own regions and reports a warning that
    face-bounded profiles are unavailable. History that merges distinct
    provenance references or splits one into ambiguous boundary pieces is
    diagnosed rather than numbered by geometry.
  - A reference whose key has no boundary curve and is not one of these
    regions (a region of the sketch's own curves that the face's edges cut:
    a design saved without face-bounded regions, or a face that changed
    under the sketch) means the region the sketch's curves bound by
    themselves: it is found exactly, without a warning, not as the
    face-bounded piece most like it.
- The face's edges and the outline a sketch got when it was made
  (`sketch.create` with `project_face`, a projection with `"automatic":
  true`) are **automatic boundaries**: geometry the user neither drew nor
  chose, which does not split what the user drew. The sketch's other
  profile curves (drawn curves, texts, projections the user made) are its
  **own curves**, and an **own area** is a region of the own curves alone,
  with its holes.
  - An own area is one profile region whatever automatic boundaries cross
    it, keyed as without them: a circle across the face's edge is one disc
    (`r{c5}`), a rectangle reaching past the face is one region with its
    holes, and a hole of the face inside it makes no hole in it.
  - Outside every own area the automatic boundaries bound regions as above:
    the face's leftover around the shapes, a region closed by drawn lines
    and the face's edge, the face alone. A line across the face splits it
    (a line closes no area), and so does an edge the user projected: a
    projection the user made is a choice. A 3D sketch on a face follows the
    same rule. There is no preference for it: the regions are part of the
    design.
  - A key with an automatic boundary inside an own area (a piece of the own
    area that the boundary cuts, as some saved designs store) means that
    piece, found exactly and without a warning, so that those designs keep
    their bodies; new picks take the own area.
  - A face outline without the `automatic` mark counts as the user's: one
    projected by hand, and the outline of a design saved without the mark
    (it cannot be told from a Project of the face as the sketch's first
    step). Curves of the automatic outline the user chose with
    `sketch.set_profile_boundary` (the projection's `boundaries`) are own
    curves too ([Profile Boundary](#profile-boundary)).
- The selected area is the odd/even (XOR) composition of the selected
  regions: covered by an odd number of them, it is extruded. Regions of one
  sketch never overlap, so that is each selected region once: the outer
  ring alone is A minus B (its hole stays a hole, it is neither filled nor
  taken away twice), the outer ring and C are A minus B plus C (A xor B
  xor C), all three regions are A; the two own parts of overlapping shapes
  leave their overlap out (their xor). The order of the list does not
  matter for the area.
- The list is a set: a reference listed twice is read once (a definition
  keeps it once), and references that find the same region (a key that
  changed with the sketch and the current key) use it once. Neither is an
  error; an empty list is (`no profiles selected`).
- Toggling is the application's: a click on a selected region takes its
  entry out (every entry that finds that region; a click on one piece of a
  region a sketch edit split takes out that piece, the reference's other
  pieces staying listed under their own keys), a click on another one adds
  it ([app/COMMANDS.md](../../../../app/COMMANDS.md), "Selection inputs").
  The application tells by the `profile` query whether a click is on a
  selected region, whatever key the selection keeps for it:

| Query | Fields | Answer |
|---|---|---|
| `profile` | `sketch`, `region` (a region key of it) | the region a profile reference means in the current state of the sketch: `sketch`, `region` (its current key: the same key, or the main region found when the sketch changed, [Profile references after a sketch change](#profile-references-after-a-sketch-change)), `regions` (the current keys of every region it means, the main one first: more than one when a change split it; a whole text's letters, [A whole sketch text as one profile](#a-whole-sketch-text-as-one-profile)), `exact` (the key is the region's own); null when no region shares a curve with it. `profile_shape` (the bridge) draws all of them |

### Profile references after a sketch change

A sketch edit can rename the regions later features use: their keys are
made of curve ids, and a curve that crosses, touches or leaves a region's
boundary after the edit changes the key. A reference whose key is not a
region's own any more is found again:

1. Each segment `c3[c2,c4]` of the key is traced on the current curves:
   the pieces of `c3` from where it meets `c2` to where it meets `c4`
   (both may meet it there with other curves). When the traced segments
   close one loop, the regions inside it are what the reference selects:
   the region renamed, or all pieces of a region the edit split (a bar
   lengthened across another curve keeps both of its parts selected, so
   the area that was selected stays selected). Regions in a hole of those
   pieces (islands inside) stay out, as the old region's holes did. A hole
   that the change took across the outline stays out too: a 40 x 20 plate
   less a hole whose diameter grows to 24 is found as its left and right
   pieces, not the piece of the plate inside the circle. The key names
   only the outline, so the holes are read from the curves: an area that
   curves outside the key bound alone (the key's curves crossed freely)
   stays out when it holds none of the outline's corners, does not reach
   the outside of every region, and lies more inside the outline than
   outside it. A line across the region (it bounds no area), a region
   lengthened across another curve (its pieces hold corners) and a region
   grown into an outline lying mostly outside it keep every piece.
2. When the key's segments trace no loop (a curve of it is gone, or does
   not meet the curve at its end any more), the reference means the region
   with the most curves in common, then the most identical segments, then
   the fewest other curves, then the largest. Every other region as like
   it by the first three is selected too, as the pieces of a split region
   are: a region between two outlines that a change moved apart (two
   letters of a text on a tight arc, overlapping until the text was
   flipped to the arc's other side) names pieces of both, and both
   letters' regions are what it selected, not the larger alone.
   - In a sketch on a face, the curves the user drew count first: the
     region with the most of the key's drawn curves on its boundary (its
     holes' too: a ring's own key names only its outer circle), and only
     then the rest of the order above. The face's edges and the outline
     projected when the sketch was made move with the face, so a change of
     the face can take them off the drawn curves they cut: a piece of a
     tube's ring that the face's long edges cut, its key naming both edges,
     is found in the ring once the face is shortened past it, not in the
     face's leftover, which then holds both edges and a piece of the
     ring's rim.
   - A face edge the key names counts as there while the face has it, also
     when it bounds no region (the face lies wholly inside an area the
     user drew): such a key finds that area. A stored piece of the area
     that another reference of the same feature finds exactly is then part
     of the area and is left out, so that the feature takes the area once
     (the selected regions compose odd/even). Every feature that takes
     several references of one sketch together leaves it out so: Extrude
     and the other profile features, the sheet's Face and Flange, and the
     folded sheet's cuts (Cut, its cut on a Lofted Flange) and Perforate's
     outline. A loft section is one reference (its main region), and Auto
     Fix writes the keys the warnings name: the fixed feature leaves the
     piece out by the same rule when it is computed.
3. A key that shares no curve with any region fails the feature:
   `Sketch1 has no profile r{…}`. So does a key naming a face edge the face
   does not have (the face is gone or another one).

The main region (the piece with the most curves in common, by rule 2's
order) carries the referenced key, so that the faces made from it keep
their names (`F2:end(r{…})`); the other pieces carry their own keys. The
feature keeps its definition and succeeds with a warning, shown in the
`timeline` (status `warning`) and the `feature` query's `warnings`, as
renamed faces do ([Names after a sketch
change](core.md#names-after-a-sketch-change)): `region
r{c5[c11,c13],c11[c5,c12],…} found as r{c3[c11,c13],…} + r{c3[c11,c13],…}
after a change in Sketch1` (the current keys, the main one first); its
notice reads "a region found again after a change in Sketch1. MitCad
built from the profile it found in its place; …" ("a region found as 2
regions …" for a split one), the keys its places of kind `region` with
the sketch's uid and the stored key its `picks` ([Notices](core.md#notices)). A loft
section, one region, lofts the main piece and warns that the section was
split. Reverting the edit restores the keys and removes the warning.

### A whole sketch text as one profile

A profile reference may name a whole sketch text instead of one region:
`{"sketch": "F1", "region": "r{t5}"}`, the region key `r{t<n>}` with the
text's id and no segments (`RegionKey::whole_text`, `RegionKey::text` in
`core/model-base/src/topo.rs`). At each evaluation it means every region of
the text's ink as the text lays out then: the regions a point deep inside
lies within an odd number of the text's glyph contours
(`SketchOutput::text_ink` in `core/sketch/src/def.rs`), the strokes of its
letters and never a counter (the inside of an `O`, the two of a `B`); for a
QR code its dark modules; pieces that other curves of the sketch cut out of
a stroke are ink too. A text that a parameter or a configuration changes
keeps all its letters.

- `SketchOutput::found` resolves it first, `exact` true, each region under
  its own current key (`FoundRegions::profiles`: the faces of a feature are
  named by the letters' own regions, `F3:end(r{t5.g0.c0})`), so every
  profile feature, the `profile` query (`regions`: the letters), the view's
  highlight and the preview read it alike. No warning of a region found
  under another key.
- A text with no ink (an empty text, the text deleted) finds nothing: the
  feature fails with `the text picked in Sketch1 has no letters`
  (`no_profile` in `core/model/src/features/extrude.rs`, also Sheet
  features' and the add-time check).
- The `profiles` query marks the letters it means as `consumed`. With
  `"texts": true` it says of each region which texts' letters it is
  (`text_ink`, the regions `r{t5}` means) and in which texts' letters it is
  an opening (`text_openings`: inside the text's contours, not ink, and
  bounded outside by a curve of the text, so that a shape drawn inside an
  `O` is none; `SketchOutput::text_parts`). The panels take a list that
  holds every ink region of a text as `r{t5}`
  (`app/command-notes/whole-text-picks.md`); the model keeps a list as it
  is given.
- A letter's or a counter's own key (`r{t5.g1.c0}`, `r{t5.g1.c1}`) means
  that region alone. The design file stores `r{t5}` as it is; a copy of
  the sketch keeps it (text ids are local to their sketch).
- Explode Text turns a whole-text profile in a list into one profile per
  region of the text's ink, each under its key after the explode
  (`Rename::whole_text` in
  `core/model-commands/src/document/sketch_explode_text.rs`); one that no single
  region matches is a warning, as other lost names are.
- A Sheet feature that refuses split profiles (one region per reference)
  takes a text of one letter only.

Tests: `core/model-tests/sketch-text/src/whole_text_profile_4339_tests.rs`
(an Extrude and an Emboss of `r{t}` with the text parameter `Label` set to
`'IO'`, `'IOX'`, `'lO'` and `'B'`, by `set_parameter` and by
`apply_configuration`, every letter with its counters open and no warning;
the other features of whole profiles against the letters listed one by one;
the `profiles` query's `text_ink` and `text_openings`;
a letter and a counter picked alone; an empty text told in words; the
design file read again; Explode Text), with the real kernel and the
letters' exact areas `cli.whole_text_profiles` (Extrude, Emboss, a Sheet
Cut, a joined Face and a Perforate) and `cli.whole_text_profiles_reopened`;
Living Hinge (`living_hinge_tests.rs`), Support Regions
(`support_regions_4406_tests.rs`) and the terrain boundary
(`survey_point_cloud_tests.rs`) each follow a text to more letters with
their openings left out; the key's form in
`core/model-base/src/topo.rs` and the explode rewrite in
`sketch_explode_text.rs`.

### The outline set

A sketch's outline set is the areas a person means by its closed shapes
when they nest without crossing: a plate with holes is the plate less the
holes, an island inside a hole is added, and separate outlines are each
one. Extrude and Revolve start with it, a whole sketch picked for their
Profiles gives it, and Show profiles fills it (app/COMMANDS.md "Profiles of
a whole sketch and the outline set").

- When no two of the sketch's own curves cross through each other, it is
  every region the sketch's own curves bound (not `face_bounded`) at an
  even nesting depth, the depth being how many holes of the other such
  regions the region lies in. A plate with two holes and a square island
  inside one gives the plate's ring and the island; two separate
  rectangles give both; regions side by side, which share a boundary piece
  (a rectangle split by a line, a cross of two lines in a rectangle), are
  all of it: the whole rectangle. Concentric circles alternate: the outer
  ring, the third ring, and so on.
- **Crossing** means that two of the sketch's own curves pass through each
  other at a point where one of the areas about it is outside every region
  or inside a hole (two overlapping circles, a circle across a rectangle's
  side): which areas are meant is not clear, so the sketch has no outline
  set (`outline_set` empty, `curves_cross` true). A curve that ends on
  another, curves that touch (a slot against a rectangle, a circle inside
  another touching it), and curves that cross only inside an area (a cross
  in a rectangle, which divides it as a line does) do not cross. The
  supporting face's edges are not the sketch's own curves, and on a face
  sketch neither is the outline projected when the sketch was made:
  whether curves cross is read from the own curves alone, so a circle
  drawn across the face's edge is one disc in the outline set, while two
  overlapping drawn circles on the face still cross.
- Regions bounded in part by the supporting face's edges (the face's
  leftover region around the drawn shapes) are not part of it, and their
  holes do not count in the depth: a circle drawn on a face is in the set.
  Where the automatic outline lies on the face's edge, the leftover region
  is bounded by that outline, which is the same leftover: while the
  sketch's own curves bound an area, a region bounded in part by the
  face's edges or by that outline is not part of the set and its holes do
  not count, so a circle drawn inside the face is the set, not a hole of
  the face less the disc. When the own curves bound no area (the outline
  alone, lines drawn from edge to edge), the regions that outline bounds
  are the set, as any closed curve's. Such a leftover row of the
  `profiles` query has no `outline`, as a face-bounded one.
- Construction curves bound nothing, as for every profile.

The `sketch` query gives `outline_set` (region keys) and `curves_cross`;
each row of the `profiles` query gives `outline` (true or false) for a
region the sketch's own curves bound in a sketch without crossing curves,
and `curves_cross: true` for every region of a sketch with them. A row with
`"outline": false` is what Show profiles draws without fill.

Code: `core/sketch/src/outlines.rs` (`outline_set`, `OutlineSet`),
`core/sketch/src/regions.rs` (`Arrangement::crossings`,
`Layout::crossings`), `SketchOutput::outline_set` (`def.rs`); the queries
in `core/model-api/src/sketch.rs` and `lib.rs`. Tests:
`core/sketch/src/outlines_tests.rs` (the plate with two holes and an
island, separate rectangles, a split rectangle, a cross in a rectangle,
overlapping circles alone and in a plate, a circle across a side, touching
circles, concentric circles, a circle on a face),
`core/sketch/src/outline_set_2233_tests.rs` (a circle across a face's edge
with and without the automatic outline, overlapping circles on a face),
`core/sketch/src/outline_set_2903_tests.rs` (a circle and a plate with a
hole inside a face, the outline alone, a line across the face),
`core/model-tests/api/src/outline_set_2194_tests.rs` (the queries'
fields), `core/model-tests/sketch-refs/src/outline_set_face_2903_tests.rs`
(a circle inside a block's face, with and without the outline).

### Profile Boundary

The face's outline a sketch got when it was made (a projection with
`"automatic": true`) is an automatic boundary: it does not split an area
the sketch's own curves close ([Profile selections](#profile-selections)).
With bosses standing on the face, the outline holds their circles, and an
inset of the outline (drawn, or an offset of its lines) is then one profile
with the bosses' footprints inside it. Profile Boundary chooses curves of
the outline that bound profiles as the user's own curves do, while they
stay curves of the linked outline:

| Command | Fields | Result |
|---|---|---|
| `sketch.set_profile_boundary` | `sketch`; `curves` (curves of the sketch's automatic outline, `c12`); `boundary` (default true: they bound profiles; false: they are automatic boundaries again) | the editing commands' fields; one undo step `Profile Boundary in Sketch3`; a curve that is not of the automatic outline (a drawn curve, a projection the user made, which bounds profiles already) is refused in words (`only curves of the face's outline that the sketch got when it was made can be chosen to bound profiles`, the curve's id in the detail) and nothing changes |

- The choice is the projection's `boundaries` (`["c12", "c14"]`, sorted,
  left out when empty), saved with the design and shown in the `sketch`
  query's `projections`.
- A chosen curve is an own curve of the sketch: a chosen circle inside an
  own area makes a hole in it, and the circle's disc is a profile of its
  own (`r{c12}`); choosing only some circles leaves only their footprints
  out. The area keeps its key (a region is keyed by its outer loop), so an
  Extrude that uses it takes the holes too. Without an own area around
  them (no inset), the face-bounded region around the footprints stays as
  it is, with its key.
- The curves follow the face's edges as the outline does (they stay its
  entities), and stay chosen. Project Again carries the choice to the
  curves the old ones went to; a curve the outline does not list any more
  (deleted, converted with Convert to Unlinked Sketch Geometry, which makes
  it the user's anyway) leaves the list.
- 3D sketches have no automatic outline and no Profile Boundary.

The application's Profile Boundary (`sketch.profile_boundary`, SKETCH ›
MODIFY, `app/COMMANDS.md`) sends it with the selected outline curves.
Code: `core/sketch/src/boundary.rs` (`SketchEdit::set_profile_boundary`),
`Projection::boundaries` (`core/sketch/src/lib.rs`),
`SketchDef::split_automatic` (`core/sketch/src/def.rs`). Tests:
`core/sketch/src/boundary_2551_tests.rs` (the regions of a face with four
bosses and an inset: no holes without a choice, four or two holes with
one, the face-bounded area without the inset; the command's refusal and
saving), `core/model-tests/sketch-refs/src/profile_boundary_2551_tests.rs`
(the mock kernel: the inset's holes, an Extrude of it, only the chosen
circles, choosing off and undo, saved and read again and following a moved
boss, the face-bounded area without the inset, a drawn curve refused); on
a reported design, ctest `cli.profile_boundary_reported`
(`tools/cli/profile-boundary-reported-test.py`, skipped without the
design): the four circles chosen, the inset's Extrude, previewed and
committed, leaves the four footprints clear; saved and opened again the
choice holds and the holes follow a boss's diameter and place; two circles
leave two clear; without the Offset the face-bounded area stays one
profile; without a choice an Extrude of the inset and the design's own
Extrudes keep their areas. The UI test
`tools/ui-sketch-profile-boundary-test.sh` chooses, extrudes and undoes
through the application.

### Autoselect profile groups

| Query | Fields | Answer |
|---|---|---|
| `autoselect_profiles` | none | the current profile groups for Solid mode's Autoselect box: `eligible`, `sketch`, `component`, and the region keys `projected`, `drawn`, `hybrid` and `all` (below) |

```json
{"query": "autoselect_profiles"}
{"eligible": true, "sketch": "F3", "component": "C0",
 "projected": [], "drawn": ["r{c9}", "r{c11}", "r{c13}"],
 "hybrid": ["r{c1[c7,c3],c3[c1,c5],c5[c3,c7],c7[c5,c1]}"],
 "all": ["r{c1[c7,c3],c3[c1,c5],c5[c3,c7],c7[c5,c1]}", "r{c9}", "r{c11}", "r{c13}"]}
```

Only the final item of the whole history can qualify: an evaluated,
unsuppressed sketch with closed regions, no feature using the sketch and
the timeline marker at the end. A consumer of any of its profiles, curves
or points makes the whole sketch used; suppressed consumers and consumers
beyond the marker count too. The query never searches older sketches.
Otherwise it returns `eligible: false`, null `sketch` and `component`, and
empty group lists. The application controls Solid-mode visibility and maps
the component to its displayed occurrence.

The three origin groups are disjoint, and `all` is their union, with each
current region key once. Every segment of a region's outer boundary and
holes contributes its original curve's provenance. `reference` entities
(including unlinked projections) and entities in linked `projections` are
projected; other sketch curves and text contours are drawn. `fixed` alone
does not make a drawing projected. A region with both origins is hybrid.
Intersection segments retain their source curve's origin.

For a projected rectangle containing three drawn circles, the three circle
interiors are drawn and the surrounding rectangle region is hybrid: its
holes have drawn boundaries. Nested loops likewise produce individual
regions with their immediate holes, not one selection per closed curve.
Open curves and construction geometry add no candidates on their own; an
open curve may help bound a closed region where it intersects other
geometry.

This query neither changes selection nor creates features. The application
toggles each candidate against the actual current selection, preserving
unrelated items; hover only previews. Query again after edits, undo/redo
and timeline changes. Keys are current exact identities, not cached or
best-matched references; `profiles` lists the current identities of all
evaluated sketches when pruning stale application selection.

### Curve portions and profiles across sketches

Sketch curves may join where an end of one lies on another curve, not only
end to end, and a profile may be drawn in several sketches
(`core/model/src/features/curve_loop.rs`).

**Curves cut at their joins.** Where an end of a curve meets no other
curve's end but lies on another curve (within 1e-6 of the largest
coordinate, at least 1e-6 mm), that curve is cut there into portions
(lines, arcs and circles, ellipses, helices, B-splines by knot insertion).
A portion that leads nowhere (with a free end, a tail beyond the join) is
left out, again until none is, so a loop keeps the portion of each curve
between the joins that close it. The sketches keep their curves whole;
only the curves the feature reads are cut, at every recompute, so a change
of a sketch that moves a join moves the cut. A closed curve is cut only at
two joins or more. Curves joined end to end only are read whole.

**Portions to keep.** Where the cut curves can still close more than one
way (a chord across a circle closes with either arc, a point where more
than two of them meet beside a cut), each cut curve's portion is chosen by
a point: the portion nearest it is kept, the others left out. Without one
the feature fails: `the curves close into a loop more than one way where
one curve cuts another: choose the portion of each cut curve to keep`;
agents read the point and the cut curves (`… at (x, y, z): … (the cut
curves: Sketch1 c1)`). An entry's `portions`:

```json
{"sketch": "F1", "curves": ["c1"], "portions": [{"curve": "c1", "at": [0, 10, 0]}]}
```

`at` is in mm, the coordinates of the sketch's component (where the curve
was clicked).
Refused at the check: a point that is not finite, a curve the entry does
not list (unless `chain`), a curve twice.

**Boundary Surface's loop.** A `boundary_surface` loop of sketch curves
only (no edges, no point) cuts its curves so before joining them into the
loop ([sweeps-surfaces.md](sweeps-surfaces.md), "A loop through several
sketches"); its entries may have `portions`. A loop that stays open fails
in words for a person (`the boundary curves do not close into a loop: a
curve ends with no curve going on`; agents read the sketch and the point),
and so does a point where more than two meet without a cut. Guides and a
network's curves take no `portions` (`a guide curve is taken whole: it
keeps no portions`, `portions to keep are for the curves of a boundary
loop; a network runs through whole curves`). A loop with a chain of edges
is not cut.

```json
{"type": "boundary_surface", "boundary": [
   {"sketch": "F1", "curves": ["c3"]},
   {"sketch": "F2", "curves": ["c4"]}]}
```

(an arc `c4` of F2 from the end of the line `c3` of F1 to a point inside it
fills to that point; the line's tail lies outside the surface.)

**Profiles of curves.** `extrude`, `revolve` and `sweep` take
`profile_curves` instead of `profiles`: entries of sketch curves, one per
sketch, of planar sketches or 3D sketches (their curves in the sketch
plane), each with `chain` and `portions` as above:

```json
{"type": "extrude", "profile_curves": [
   {"sketch": "F2", "curves": ["c4", "c5"]},
   {"sketch": "F3", "curves": ["c4", "c5"]}],
 "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}
```

- The curves are cut at their joins and joined end to end. A solid feature
  takes the areas their closed loops bound in the plane of the first
  entry's sketch (for a 3D sketch's curves that leave its sketch plane but
  all lie in one other plane, that plane: see "A 3D sketch's loop in a
  plane of its own" in [sketch-3d.md](sketch-3d.md)), as that sketch's
  profile regions: each loop inside an even number of others bounds a
  region, the loops directly inside it its holes; every option of a
  profile (extents, tapers, thin walls along the profile, operations,
  patterns) is as for regions.
- Refused at evaluation in words: `the profile's curves do not close: a
  curve ends with no curve going on`, `the profile's curves do not lie in
  one plane`, `the profile's curves do not make loops: more than two of
  them meet at one point` (agents read the sketch, the curve and the
  point).
- The side faces are named by their segments as a sketch's are, the first
  entry's curves `c<n>`, another sketch's `s<sketch>.c<n>`
  (`F6:side(s3.c4[c5,s3.c5])`, `CurveId::SketchCurve` in
  `core/model-base/src/topo.rs`; a copied feature's names follow the copied
  sketch).
- A surface feature (`"surface": true`, a new body or component) sweeps the
  loops and open chains, as its `curves`, its faces `side(<curve>)` named
  so.
- `profile_curves` go alone: no `profiles`, `curves`, `profile_face`,
  `wrap` or thin walls along curves (`a profile of curves goes alone: …`);
  a surface sweep of them takes a twist, a taper, guide rails and guide
  surfaces, but no frame, as one of `curves` does ([Surface sweeps with sweep
  options](sweeps-surfaces.md#surface-sweeps-with-sweep-options)).
- A `loft` section `{"type": "profile_curves", "entries": [...]}` is the
  area of one closed profile of such curves (`a loft section of curves is
  one closed profile of them`), as a `profile` section, its holes too.

In the application (app/COMMANDS.md, "Portions of curves and profiles
across sketches" and "Profiles of curves in Revolve, Sweep and Loft"):
Boundary Surface's Portions to Keep; Extrude's Profiles take curves of
several sketches as one profile; Surface Extrude, Surface Revolve and
Surface Sweep take sketch curves alone of several sketches. Revolve's,
Sweep's and Loft's panels send `profile_curves` too: each sketch's curves
as picked, unchained, without `portions`; a loft's section of curves as
`{"type": "profile_curves", "entries": [...]}`.

Code: `core/model/src/features/curve_loop.rs` (`cut_at_joins`, `assemble`,
`Assembled::regions`, `Assembled::chains`), `boundary_surface.rs`
(`read_cut_loop`), `extrude.rs`, `revolve.rs`, `sweep.rs`, `loft.rs`. Tests:
`cargo test -p mitcad-model curve_loop` (the arc ending inside a longer line,
curves not cut, the chord across a circle with its portions, a line longer
than an arc at both ends, a B-spline cut, the portions' check),
`core/model-tests/features-surface/src/curve_portions_3212_tests.rs` (the
reported case with its join moved and opened, the chord's portion saved,
reopened and edited, an extrusion of two sketches' rectangle against one
sketch's, a surface extrusion of an open chain across two sketches, a
revolution and a loft section), `cargo test -p mitcad-model-base topo` (the
names), `core/model-tests/features-sweep/src/profile_curves_3447_tests.rs` (a
revolution of the rectangle drawn in two sketches against the same rectangle
in one: the same kernel request, as many faces, the revolution's walls the
same cylinders).

### Curves tangent at a shared end

A sketch's profile regions (and every face, split and cut made from them)
do not cut a curve near a point where it only touches another curve
tangentially, such as a spline that starts at a line's end along the line
and bends away from it; the spline's edge is one edge.

- Two curves that touch tangentially stay within the regions' tolerance of
  each other for a short way (a spline with a curvature of 0.0011 / mm at
  its start stays within 1e-6 mm of its line for some 0.04 mm), so their
  intersections give a run of points along that stretch.
- A run of such points is one touch when the curves' curvatures where they
  touch differ (by at least a thousandth of a radian over the curves'
  size) and their separation along the run is the one that difference
  makes (half the difference times the square of the distance from the
  touch, within a factor of four, at the run's far points and half way to
  them). The touch is the run's point at an end of either curve, else its
  closest one; ends of either curve in the run stay points of their own.
- Curves that truly lie on each other over a stretch (a curve drawn twice,
  two projections of one edge, a line along a straight span of a spline)
  have the same curvature there and keep the stretch's two ends as
  vertices.

Code: `core/geom2d/src/intersect.rs` (`collapse_overlaps`,
`tangent_contact`). Tests: `core/sketch/src/tangent_touch_3888_tests.rs`
(a reported sketch's outline and splines: each line and the spline leaving
it meet once, at their shared corner, either way round; a line and a spline
bending away from its start; the two splines meet at the tips only; the
three regions with one segment per curve; a line along a straight span of a
spline still keeps the stretch's ends). An End Radius above 0 cannot
be built on that design: SplitFace1 splits the plate's face along the
sketch's regions, so the piece beside each rim edge lies between the spline
and the outline's line it leaves tangentially, and it narrows to no width
at the oval's tips. A rounding that does not end at 0 there is wider than
that piece and cannot meet the faces beyond it, and the fillet says so (`…
is wider than face …, which it would take away, and cannot meet faces …
beyond it`). With Tangent Chain off
the edit fails as well.

### The sketch's component in the profiles query

Each row of the `profiles` query names its sketch's `component` (`C0` for
the root's), also when the query asks for one sketch's rows. The
application's profile commands take a region by themselves only of the
active component's sketches, and Extrude's Sketch row shows and replaces
the sketch of its profiles ([app/COMMANDS.md](../../../../app/COMMANDS.md),
"Extrude's Sketch and Manual Profile Selection").

Code: `model-api/src/lib.rs` (the `profiles` query). Test:
`core/model-tests/api/src/profiles_component_3642_tests.rs`.

### Exact profile measures

The `profiles` query's `area` and `center` (with `"measures": true`) are
measured on the region's curves: by Green's theorem along each segment of
each loop, lines in closed form, arcs, circles, ellipses, elliptical arcs
and splines (rational and periodic ones too) by five-point Gauss quadrature
on pieces of at most π/16 of a conic and an eighth of a spline's knot span,
the holes subtracted: to rounding, not a polygon's. A Ø5 circle reads
19.634954 (π·2.5²), a slot 4.2857 wide with centres 190.001 apart
828.712870. They agree with the sketch arrangement's own measure of each
region (`Region::area`, `centroid`).

The query's `point` decides on the curves too: each loop's winding number
about the point, the curves followed in pieces that halve while the point
lies closer to a piece's chord than twice the piece bends away from it. A
point 1e-6 mm inside a circle's edge finds the circle's region.

The sampled loops (16 chords an arc, a spline's control polygon) decide
where Sweep's path crosses the profiles and the profile offset's
revolve-axis check (`ProfileRegion::contains`), give the cut-sheet
nesting's stock outline (`ProfileRegion::polygons`), and measure text
explode's old and new regions to match them
(`ProfileRegion::sampled_area_and_centre`, both sides alike).

Code: `ProfileRegion::area_and_centre` and `ProfileRegion::encloses`
(`core/model-base/src/profile/measure.rs`), the query in
`core/model-api/src/lib.rs` (`Query::Profiles`). Tests: the unit tests of
`measure.rs` (a Ø5 circle, the slot, a half disc with a hole, an ellipse
and half of one, splines against their known areas, points 1e-3 and 1e-6
mm from a circle's edge), `profile_area_3714_tests.rs` in `core/sketch`
(against the arrangement's measure) and
`profiles_measure_curved_regions_exactly` in
`core/model-tests/api/src/face_lists_tests.rs` (a reported sketch on YZ: a
triangle, a Ø5 circle in it, a slot).

## Projections

How `sketch.project` and the edits of projected geometry behave. The
commands' fields are their rows in the Sketch commands table of
[sketch-geometry.md](sketch-geometry.md); a sketch's `projections` records
are described there too ([Projections stored in a
sketch](sketch-geometry.md#projections-stored-in-a-sketch)).

### Projecting a curved face

`sketch.project` of a face gives the face as it is seen along the sketch's
normal, its outline (`Kernel::face_outline`,
`geometry/src/face_outline.cpp`), not only its boundary edges.

- The curves are the face's boundary edges without a seam edge that is not
  on the outline (a seam is where the surface's parameters close, no edge
  to see), and the face's silhouettes: the curves along which its normal is
  at right angles to the sketch's normal, clipped to the face. A seam on
  the outline comes once (a silhouette along an edge is that edge), and so
  does a seam seen end on: not at all (no point).
- A cylinder or a cone (its axis parallel to the plane or slanted) has the
  generator lines where it turns away from the view, worked out exactly
  and clipped to the face's boundary: a whole one two, a part of one as
  many as its angle holds (0, 1 or 2; one on a straight side of the face is
  that side); a face cut slanted gets each line up to the cut. A cylinder's
  side face on a plane parallel to its axis is the rectangle, a tube's
  inner face too, a cone's the trapezoid. Seen along its axis (or from
  inside a cone's angle) a face has no silhouettes: its circles only.
- Other curved faces (spheres, tori, surfaces of revolution, B-spline
  faces) have the outline curves of the geometry kernel's hidden line
  removal of the face alone, visible and hidden ones; a plane has none. The
  curves are projected as edges are (lines, conics, B-splines).
- A linked projection of a face records `"outline": true` and follows the
  outline: its silhouettes are worked out again at every evaluation with
  its boundary edges, so the rectangle follows a change of the cylinder's
  radius or place. A projection without it (files written without the
  field, imports, a kernel without outlines) follows the face's boundary
  edges, its seam line included, with no warning. Edges, vertices and
  section curves (`"section": true`) have no outline.

### Projecting a whole body

`sketch.project` with a `body` and neither `source` nor `section` gives the
outline of the whole body as it is seen along the sketch's normal, wherever
the sketch's plane lies (`Kernel::body_outline`,
`geometry/src/body_outline.cpp`):

```json
{"cmd": "sketch.project", "sketch": "F5", "body": "F2.b0", "linked": true}
```

- The curves are closed loops round what the body covers, and one round each
  opening that a line along the normal passes through without meeting the
  body. Steps, blind pockets, seams and edges between two covered places
  give no curve. A line, circle or ellipse that other edges cut into pieces
  is one curve, and no curve comes twice.
- Lines, circles and ellipses are exact, also of a round edge seen edge on
  (the line it covers) or at an angle. The outline of a curved face is the
  one [Projecting a curved face](#projecting-a-curved-face) gives.
- `linked`, `keep_source`, `construction`, `occurrence`, `context`,
  `position` and `unlink_if_moved` as for a face. Link to Assembly
  (`assembly_link`) is refused: it takes faces, edges and vertices.
- One record in the sketch's `projections` (without a link and with
  `keep_source`, `unlinked_projections`): `"source": {"whole_body": true}`
  with the projection's `"body"`. Every evaluation works out the outline
  again from the body where it is then, and each entity follows the curve
  most like it. A curve that the outline gains later is not added: Project
  Again adds it.
- A surface body is taken too. Refused in words: a body that covers nothing
  because it is a surface seen edge on, a mesh body, and an outline that does
  not close.
- A 3D sketch's Convert does not keep such a projection linked.

How the outline is found: the edges and the outlines of curved faces that
the hidden-line removal calls visible divide a plane at right angles to the
normal into regions, a ray through each tells whether the body covers it,
and the edges with a covered region on one side only are the outline.

Tests: `geometry/tests/test_body_outline.cpp`, `cli.project_body`,
`core/model-tests/sketch-refs/src/project_body_8213_tests.rs`,
`tools/ui-sketch-intersect-picks-test.sh` (the picks in the application).

### Projected outlines and their offsets

Projected geometry is joined so that an outline stays one chain, for
`sketch.offset` and Chain Selection:

- `sketch.project` joins the new entities to the projected geometry
  already in the sketch (`sketch/project.rs`, `join_existing`): a curve the
  same as one there is not added again (the result's `warnings` name it),
  and ends and loose points where an end or a loose point is are that
  point.
  - A linked projection joins only the entities of linked projections of
    the same body and link, an unlinked one only projected entities in no
    projection, so a static curve never ends on a point that follows a
    source.
  - Points of arcs are never shared between linked projections (a line
    takes either place when two sources part, an arc would not fit its
    centre then); an arc the same as one there is left out only when no
    other new curve ends on it.
  - A join that would make three non-construction curves end at one point
    is not made: a face projected beside one it shares an edge with keeps
    its own line on that edge, so that each outline stays a chain (Chain
    Selection stops where three curves meet). The curves the same as one in
    the sketch are weighed together: a face's outline projected again is
    left out whole, each curve with a warning that it is in the sketch
    already, since its neighbours that are left out too do not count as
    curves that would make three end at one point. A twin whose neighbours
    stay keeps its own line (a face beside a face projected before).
  - A projection that adds nothing gets no record. Within one projection,
    ends closer than half of 1e-7 of its size share a point (a model's
    edges meet within its tolerance), as following allows.
  - With `construction` ([Projected curves as construction
    geometry](#projected-curves-as-construction-geometry)) a new curve is
    left out as the same as one there only when both are of the same kind.
- `sketch.offset` counts curves that are the same (within 1e-7 of the
  sketch's size, a line or a spline either way round) once: of such a pair,
  picked or not, it takes the one that shares its ends with more of the
  other listed curves, the listed one when that is as good, and `warnings`
  says so ("c3 lies on c9 (the same curve twice): c9 is offset"). Curves
  that are no chain are refused with the reason: where they branch, or the
  curve that does not join and how far its nearest end is from theirs (two
  ends within 0.01 mm that are two points: a Coincident constraint joins
  them; held by an inactive one: turn it on). An open chain whose free end
  lies within 0.01 mm of another curve's end on a point of its own (of the
  same construction kind) warns. The exact offset's refusal at a corner
  names the two curves.
- A sweep's or a pipe's sketch path (`path.rs`) takes a curve the same as
  an earlier one once, chained or listed.
- Chain Selection in the application (Offset) starts from the curve a
  picked one lies on when the picked one joins nothing and that one does.

### The face's outline in a sketch on a face

A sketch on a planar face of a body can start with the face's outline, and
a profile can be converted whole:

- `sketch.create` with `"project_face": true` on a planar face (`{"face":
  …, "body": …}`, also another component's with `occurrence`) projects the
  face's outline into the new sketch as `sketch.project` with the face as
  `source` and `"linked": true` does, in the undo step that adds the sketch
  (`Add Sketch2`). The result lists the outline's entities in `projected`;
  a projection that fails leaves the sketch empty, with the reason in
  `warnings`. Origin planes, construction planes and curved faces get
  nothing, and so does every call without the field (scripts, imports).
  Create Sketch in the application sets it from its Sketch preference.
- The outline is a linked projection of the face marked `"automatic":
  true` in the sketch's `projections`, saved with the design: like the
  face's own edges, its curves do not split an area the sketch's own curves
  close (see [Profile selections](#profile-selections)); a face outline the
  user projects with `sketch.project` has no mark and splits as any
  projection does. Project Again keeps the mark, Convert to Unlinked Sketch
  Geometry (which takes the projection away) drops it, and the converted
  curves are the user's from then on. `sketch.redefine_plane` keeps the
  projection (it stays a projection of the old face, which
  `sketch.clean_up_stale_projections` handles once that face is gone).
- The outline lies on the face's edges that bound the sketch's regions
  ([face-bounded regions](#profile-selections)). Each piece counts once: a
  stored curve on a face edge stands for it (the regions and their count
  are those of the sketch without the outline), and a region key that
  names a face edge a stored curve stands for finds the region by that
  curve (`Layout::aliased`, `sketch/regions.rs`). So a key taken before the
  face's edges were projected, or before their projections were converted,
  keeps resolving.
- `sketch.convert_projected` with `profiles` converts the projected curves
  on the boundaries (outer and inner loops) of those regions, with their
  projected points, as `entities` of those curves would; with `entities`
  too, the union. A face edge that bounds such a region (a face-bounded
  region of a sketch without the outline, `face_bounded` in `profiles`) is
  projected first, linked, and converted in the same step. One undo step
  `Convert to Unlinked Sketch Geometry in Sketch2`, the result as with
  `entities`. Refused for a key the sketch has no region for and for a
  region bounded only by ordinary sketch geometry.
- The `sketch` query's `regions` carry `"projected": true` for a region
  whose boundary has projected curves; with `face_bounded` it tells the
  application where Convert to Unlinked Sketch Geometry applies.

### The face's outline as construction geometry

`sketch.create` takes `"project_face_construction": true` beside
`"project_face": true`: the outline of the planar face ([The face's outline
in a sketch on a face](#the-faces-outline-in-a-sketch-on-a-face)) is
projected, linked, marked `"automatic": true` and in the undo step that
adds the sketch, but its curves are construction geometry, as
`sketch.project` with `"construction": true` makes them: the same
`construction` flag of the entities, saved with the design, no new kind of
geometry. Its points stay points. The curves follow the face when the body
changes and keep the flag; they bound no profile, so the sketch's profiles
are those the face's own edges and the sketch's curves bound (face-bounded
regions), as with the normal outline, whose curves do not split an area the
sketch's own curves close either. Without `project_face` the field adds
nothing; left out or `false`, the outline is normal geometry. The
application sends it while Project's saved Geometry Type is Construction
(app/COMMANDS.md, "Project's face outline and Geometry Type settings").

Model: `Document::project_face_outline` takes the flag
(`core/model/src/document.rs`), `SketchOps::project_plane_face` passes it
(`core/model-api/src/sketch.rs`); the MCP schema lists the field. Tests
(`sketch-refs`): `own_area_profiles_2197_tests`
(`the_automatic_outline_is_saved_and_read_again`, for both curve types:
saved, read again, the circle across the face's edge one disc) and
`face_outline_on_create_tests`
(`a_construction_outline_comes_in_the_sketchs_undo_step`).

### Projecting another sketch

`sketch.project` takes a curve or a point of an earlier sketch as its
`source`, in the form the [references to
geometry](core.md#references-to-geometry) give sketch entities:

```json
{"cmd": "sketch.project", "sketch": "F4", "source": {"sketch": "F1", "curve": "c3"}, "linked": true}
{"cmd": "sketch.project", "sketch": "F4", "source": {"sketch": "F1", "point": "p7"}}
{"cmd": "sketch.project", "sketch": "F4", "source": {"sketch": "F1"}, "linked": true}
```

- Any entity of the source sketch: lines, arcs, circles, ellipses and
  elliptical arcs, splines (by control points and through fit points) and
  points, construction and projected ones too. `{"sketch": "F1"}` without
  `curve` or `point` (a whole sketch picked in the browser) takes every
  curve of it, each as a projection of its own; its loose points are not
  curves and are left out. [Project Sketch Again](#project-sketch-again)
  brings such a whole sketch up to date.
- The geometry is where the source sketch's last evaluation solved it, in
  model space, projected along the sketch's normal onto its plane as body
  edges are: on the same plane an exact copy, on a parallel plane the same
  shapes, on an oblique plane lines shorter, circles and arcs ellipses and
  elliptical arcs, splines with their poles projected; a curve seen edge on
  is a line, a point stays a point. The entities are fixed reference
  geometry, joined to the projected geometry already there as
  [projections of model geometry](#projected-outlines-and-their-offsets)
  are, but only to that of the same source sketch.
- Linked (`"linked": true`), each entity's projection is recorded in the
  sketch's `projections` with the entity as its `source`: `{"source":
  {"sketch": "F1", "curve": "c3"}, "entities": [...], "by_geometry":
  true}`. Entity ids stay with a sketch's entities across its edits, so the
  record follows the same curve when the source sketch is edited, solved
  again or its parameters change: at every evaluation its entities take the
  fresh geometry, each the fresh curve of its kind most like it. A source
  entity removed from its sketch makes the projection lost, as a body edge
  that is gone: its entities keep their last geometry, the `sketch` query
  marks the record `"lost": true`, and the sketch warns `the projection of
  F1/c3 does not follow it: it is gone, ...` (messages name the entity
  `F1/c3`). Unlinked, the entities are fixed copies with no record.
- Order: only a sketch before the edited one in the timeline. A later
  sketch is refused (`Sketch3 (F3) comes after Sketch2 (F2) in the
  timeline; only the curves and points of a sketch before it can be
  projected`), so no sketch follows one that follows it; a linked
  projection whose source the timeline later puts after it fails the
  sketch's check, as a reference to a later feature does. The sketch's own
  geometry is refused (`a sketch does not project its own geometry`), as is
  an entity the sketch does not have (`Sketch1 has no c99`) and a `body`
  with a sketch's geometry. With `"section": true` the entities are where
  the sketch's plane crosses the curves ([Section curves in
  sketches](#section-curves-in-sketches)).
- Another component's sketch, and a sketch of a component placed more than
  once, come through `occurrence` and `context` as its bodies' edges do
  ([Geometry of other components](#geometry-of-other-components)): the
  record keeps the link and the geometry is moved by the occurrence's
  placement. Without the occurrence such a sketch is refused (`Sketch1 is a
  sketch of A, not of …; pick it where an occurrence of A shows it`).
- In the design file the source of a projection of model geometry is the
  name's text; a sketch entity's source is the object above. A copied
  sketch's projection of a copied sketch names the copy.

Tests: `core/model-tests/sketch-refs/src/sketch_projection_tests.rs` (the
same, a parallel and an oblique plane; a dimension change followed; an
unlinked copy; a removed source curve; a later sketch and the sketch itself
refused; a whole sketch; save and reopen; another component's sketch
through its occurrence).

### Section curves in sketches

`sketch.project` with `"section": true` adds the curves where the sketch's
plane cuts a face (`source`, a face name; every face of a name without
`#k`) instead of the face's projected boundary:

```json
{"cmd": "sketch.project", "sketch": "F5", "source": "F2:side(c3)", "body": "F2.b0",
 "linked": true, "section": true}
```

- The fields are `sketch.project`'s: `body`, `linked`, and `occurrence` and
  `context` for a face of another component ([Geometry of other
  components](#geometry-of-other-components)); the sketch's plane is moved
  into that component's coordinates, cut there, and the curves moved back.
- The kernel cuts each face by itself (`Kernel::section_curves`,
  `geometry/include/mitcad/geometry/sketch_ref.hpp`): a line, circle or
  ellipse per piece; B-spline pieces that meet end to end where no other
  piece ends (a thread's faces cut along its axis) become one B-spline,
  exactly. The curves come in as `sketch.project` makes entities: fixed
  reference geometry, ends that meet sharing a point.
- A linked section is recorded as a projection with `"section": true` in
  the sketch's `projections`; it is recomputed from the body at every
  evaluation and its entities follow it as a linked projection's do (each
  the fresh curve of its kind most like it; one that finds none keeps its
  last geometry and the sketch warns). A face the plane does not cut any
  more is a lost source.
- An edge (Intersect): `source` an edge name; the entities are points where
  the plane crosses the edge (every edge of a name without `#k`;
  `Kernel::section_points`, OCCT's section of the edge by the plane): a
  point where it passes through or touches the plane, the ends of an edge
  or a piece of it lying in the plane. Linked, the record is a projection
  with `"section": true` whose source is the edge, and its points follow
  the fresh crossings.
- Another sketch's curve or point: `source` as in [Projecting another
  sketch](#projecting-another-sketch),
  without `body`; the entities are the points where the plane crosses the
  curve where its sketch solved it (`sketch::project::plane_crossings`:
  lines and conics exactly, splines and helices by sign changes refined by
  bisection; a curve lying in the plane gives its ends, a point on the
  plane itself), in the curve's order. A single curve the plane does not
  cross is refused (`the sketch's plane does not cross c4 of Sketch1`); of
  a whole sketch, the curves it does not cross are left out. Linked, each
  is a projection with `"section": true` whose source is the curve, and its
  points follow the fresh crossings when the source sketch changes. One
  edit, one undo step (`Section Curves to Sketch2`). The application's
  Intersect sends it for another sketch's curves and points, or a whole
  sketch picked in the browser.
- A whole body (Intersect): no `source`, `body` given. The kernel cuts all
  of the body's faces (`section_curves` without a face) and the pieces come
  in grouped by the face they lie on: each face's pieces are a section of
  that face of their own (linked: one projection record per face, as a
  face's section would be), a B-spline joined across faces one of its first
  face with the others as its `chain`, and pieces on faces without names
  unlinked. One edit, one undo step (`Section Curves to Sketch1`). Each
  record follows its face; a face the body gains later in the plane adds
  nothing.
- Refused: a vertex (`a section's source is a face, an edge or a body`); a
  face or edge that is not before the sketch or that the plane does not cut
  (`the sketch's plane does not cut it (or nothing named so is before the
  sketch)`); a body the plane does not cut (`the sketch's plane does not
  cut the body`); `sketch.project` without `source` and without `body`
  (`needs a source`). A `body` without `source` and without `section` is
  [projected whole](#projecting-a-whole-body).

Tests: `core/model-tests/sketch-refs/src/sketch_projection_tests.rs`
(`a_section_of_another_sketchs_curves_gives_where_its_plane_crosses_them`),
`core/sketch/src/tests.rs` (`plane_crossings_of_lines_conics_splines_and_points`),
`core/model-tests/sketch-refs/src/section_curve_tests.rs` (mock kernel: the
section of a face is where the plane cuts the body's bounds; a whole body's
section puts side k of it on the body's face k; an edge's crossing is where
the plane crosses its line in `named_curves`);
`geometry/tests/test_section_curves.cpp` (an edge through the plane and one
lying in it).

### Projections of a part of an edge

A linked projection of an edge (or of a `chain` of edges) may follow a part
of the source's curve: `"part": [a, b]`, from and to as fractions of the
curve's parameter range (0 its start, 1 its end, `a < b`); of a chain, of
the edges' curves joined into one.

```json
{"source": "E{F15:start(r{c27})|F9:side(c60[c59,c62])#17}", "body": "F9.b0",
 "entities": ["p3", "p31", "p32", "p8", "c27"], "part": [0.0913, 0.4409]}
```

- The source's curve is cut there before it is projected
  (`project::curve_part` in `core/sketch`): a line between its two points,
  a circle's, an ellipse's or a helix's arc between its two angles, a
  B-spline's piece as a clamped B-spline through the same points at the
  same parameters.
- A line's and a conic's part may reach past the curve's ends (a fraction
  below 0 or above 1), along the same line, circle or ellipse, a conic's by
  at most one turn in all: a part of a whole circle over its seam (`[0.9,
  1.1]`), or an arc a fraction of a micrometre past its edge's end, to the
  corner where its neighbour starts.
- A source of several curves, or a part that does not fit (fractions not in
  order, a conic's over more than a turn, a helix's or a B-spline's outside
  0 to 1), gives no curve and the projection keeps its last geometry, as a
  lost one does.
- Only with an edge source: not with `section` or `outline`. A projection
  with a part is not followed onto an edge that took its source's place and
  is no curve a 3D sketch keeps linked.

Only the `.f3d` import writes it: a linked curve the file projects from a
whole edge of its own can lie on a part of a longer edge in the replay's
model, whose sweep splits its side faces in other places than the file's.

- A linked line or spline that no edges follow whole is looked for on a
  part of one edge, or of edges end to end whose first starts before it or
  whose last ends past it, within the import's geometric tolerance (the
  edges in the sketch's plane first, then the sketch's own body), and
  becomes the projection of that part; a spline lying on a part of an arc
  (a side the replay makes an exact cylinder) or a line becomes that arc or
  line. A linked arc (a face's rim) is looked for the same way, on a part
  of an arc or of a whole circle, over its seam too.
- Where two such linked curves meet at a corner of the file's sketch but
  the replay's edges end apart there (micrometres where a part's end was
  placed where the file's corner lies nearest, a fraction of a micrometre
  where an edge ends short of the circle its neighbour follows), each end
  moves along its curve to where the two cross, a line's or a conic's past
  its edge's end if need be, a B-spline's only within it; the corner counts
  as closed when the two ends then lie within 2e-6 mm (a fifth of the 1e-5
  mm at which a sketch's curves meet), and stays as it was otherwise.
- As with every linked curve, the move must keep the sketch's regions, all
  the curves at once or each alone, else the curve stays fixed reference
  geometry. The regions are kept when their keys stay the same, or when
  they stay the same areas within the import's geometric tolerance: every
  region wider than the tolerance (twice its area over its boundary's
  length) pairs with one of as many holes whose area lies within the
  tolerance times its boundary's length and whose centroid within the
  tolerance, and regions no wider are left out (the replay's exact arcs
  lying on a circle of the sketch's own where the file's splines run
  micrometres beside it, the sliver between them gone).
- A circle of the sketch's own that the file holds through a point of a
  fixed curve passes through that point there, as the solver makes it,
  rather than the point moving onto the circle.

Tests: `core/sketch` `curve_part_2921_tests.rs` (a rational cubic's piece
through the same points, a line's and a circle's parts, a line's and a
conic's parts past their ends, the field read and written);
`core/import-replay` `linked.rs` (a spline on half an edge, on a part of an
arc edge becoming an arc, over an edge and half the next; an outline's
corner the replay's edges leave apart closed, a linked arc over a circle's
seam, a free circle through a fixed corner, regions alike but for slivers
thinner than the tolerance).

### Projecting an open edge of a surface body

An open edge of a surface body (an edge of one face only, a free edge) has
no topological name, so a projection keeps it as a Blend Curve end does: by
its opening and a point on it. `source` of `sketch.project` may be the free
edge in the form a Blend Curve end and a Composite Curve pick keep:

```json
{"cmd": "sketch.project", "sketch": "F3", "linked": true,
 "source": {"body": "F2.b0",
            "free_edges": {"opening": {"faces": ["F2:side(c1)"]}, "at": [[20, 0, 5]]}}}
```

- `free_edges`: `opening` (`faces`, `index`, as the surface features'
  openings) and exactly one point `at` (in the coordinates of the body's
  component; one point written bare, `[x, y, z]`, is taken too), which
  picks the opening's free edge nearest it. No `faces` narrowing; a whole
  opening (no point) is refused in words.
- The body is the source's `body` or the command's `body`; both given, they
  are the same body.
- `linked`, `keep_source`, `construction`, `occurrence` and `context` as
  for a named edge. Not as a section (`section`), not in a saved Position
  (`position`) and not with Link to Assembly: refused in words.
- The projection is stored in the sketch's `projections` (or, unlinked with
  `keep_source`, `unlinked_projections`) with `"body": "F2.b0"` and
  `"source": {"free_edges": {"opening": {...}, "at": [[x, y, z]]}}`. Each
  recompute of the sketch finds the opening again on the body (by its faces
  and index), and its free edge nearest the point
  (`Kernel::opening_curves`), so the projection follows the surface when it
  changes. An opening or edge that is gone leaves the projection with a
  warning where the sketch's last edit left it (its stored definition), as
  a named source that is gone does. Copying the sketch with the surface
  renames the opening's faces; Reorient Design turns the point. A 3D
  sketch's Convert does not keep such a projection linked (refused in
  words).
- `sketch_curve_ends` and the Blend Curve feature take this form; the
  `at` of `OpeningEdgesRef` reads one bare point too, as the application
  names a picked free edge. `sketch.blend_curve` takes such an edge (and a
  named one) as an end and projects it first ([Blend Curve in a
  sketch](sketch-geometry.md#blend-curve-in-a-sketch)).

### Projected curves as construction geometry

`sketch.project` takes `construction` (default false): the new curves are
construction geometry, guides that bound no profile, in the same edit (one
undo step) as the projection. Project sends it when the sketch's
Construction (X) mode is on.

```json
{"cmd": "sketch.project", "sketch": "F4", "source": {"sketch": "F1"}, "linked": true, "construction": true}
{"cmd": "sketch.project", "sketch": "F3", "source": "F2:top", "body": "F2.b0", "construction": true}
```

- Every source takes it: body edges, faces and vertices, curves and points
  of earlier sketches, a whole sketch, an Intersection Curve, and sections
  (`section`). Points stay points (no construction flag); a pick of a point
  alone gives a projected point.
- `linked` stays its own choice. A linked construction curve follows its
  source as any projected curve does and keeps its flag; Project Again
  (`sketch.project_again`) of a projection whose curves are all
  construction geometry makes its new curves construction geometry too.
- Curves already in the sketch keep their flag. The projection is joined
  to the projected geometry there ([Projected outlines and their
  offsets](#projected-outlines-and-their-offsets)), but a new curve is left
  out as the same as one already there only when both are of the same
  kind: a construction projection over a normal projected curve adds a
  construction curve beside it (sharing its end points), and a normal
  projection over a construction curve adds a normal one. The rule that no
  three curves of the outline's kind end at one point counts the curves of
  the new curves' kind.

Tests: `core/model-tests/sketch-refs/src/project_construction_2786_tests.rs`.

### Deleting a projected point a curve uses

`sketch.remove` of a projected point (reference geometry, or a point a
linked projection lists) that a curve of the sketch's own (not projected)
uses (its end, its centre or another of its points) does not take that
curve: the point stays where it is, as an ordinary point of the curve, not
reference geometry, not fixed and out of its projection (a projection with
nothing left goes). Only the projection goes, with the projected curves
that use the point (a projected edge whose end it is) and the points only
those used. The curve stays when it is not removed itself and none of its
other points is (other such projected points aside); removing the curve
too takes the projected point. Constraints and dimensions on the point
stay.

The application gives a curve drawn from a projected point (or a projected
circle's centre) a point of its own there, held on the projected one by a
Coincident, as at a body vertex (`app/COMMANDS.md`, "Drawing from a
projected point"); removing the projected point then takes it and the
Coincident, and the curve stays by the ordinary rules. A curve that uses
the projected point itself comes from a script or a file that made it so;
files are not changed on opening.

Code: `SketchEdit::remove` (`core/sketch/src/modify.rs`),
`SketchEdit::projected_points_kept` and `SketchEdit::unproject_points`
(`core/sketch/src/convert.rs`). Tests:
`core/sketch/src/delete_projected_3182_tests.rs` (a line held on the
projected point by a Coincident stays; a line using it as its start keeps
it as an ordinary point; removed with the line it goes; a projected edge's
end a line uses: the edge goes, the line keeps the point).

### Projection Link and reused geometry

A Project result's link to its source can be turned off and on again, and
the application's Project applies each pick at once (app/COMMANDS.md,
"Project's picks applied at once and Projection Link"). The sketch keeps
the projections with Projection Link off in `unlinked_projections`
(`core/sketch/src/projection_link.rs`,
`core/model/src/document/projection_link.rs`), each as a `projections`
record: its source, body, link and entities.

```json
{"cmd": "sketch.project", "sketch": "F2", "source": {"sketch": "F1", "curve": "c5"},
 "linked": false, "keep_source": true}
{"cmd": "sketch.set_projection_link", "sketch": "F2", "entities": ["c9"], "linked": true}
```

| Command | Fields | Result |
|---|---|---|
| `sketch.set_projection_link` | `sketch`; `entities` (curves and points of the projections, `c<n>`, `p<n>`); `linked` (required: true follows the source again, false keeps the geometry where it is) | the sketch edit's report with `changed` (the entities of the projections that changed), `projections` (how many) and `linked`; one undo step, `Projection Link Off in <sketch>` or `Projection Link On in <sketch>` |

- **`sketch.set_projection_link`**: every Project result of the sketch that
  lists one of `entities` keeps its entities where they are and does not
  follow its source (`linked` false; the record moves to
  `unlinked_projections`), or follows it again (`linked` true; the record
  moves back to `projections`, the last ones). Entity ids stay, so the
  constraints, dimensions and profiles that use them stay; turned on, the
  entities move to where the source is at the next evaluation, each the
  fresh curve of its kind most like it, as a linked projection follows.
- Refusals, in words, nothing changed: an entity that does not exist;
  `the selected geometry follows its source already` and `the selected
  geometry does not follow its source already`; `the selected geometry has
  no recorded source to link to: project its source again` (an unlinked
  projection made without `keep_source`); section curves (Intersect), a
  sketch's face outline (`automatic`) and a projection seen in a saved
  Position keep their links (`the link of the selected geometry is not
  switched here: …`); geometry linked to an assembly's file is Freeze
  Projection's and Update Assembly Projections' (`the selected geometry is
  linked to the assembly's file: …`). Turned on, a projection whose source
  is gone (`Projection Link cannot turn on: the source of the selected
  geometry is gone; the geometry stays where it is, unlinked`) or whose
  curves do not match it is refused after the evaluation and the design
  stays as it was (`Document::all_or_nothing`).
- **`sketch.project` with `keep_source`** (default false): without
  `linked`, the projection is made as an unlinked one (fixed reference
  geometry, joined to the unlinked projected geometry there) and its record
  goes to the sketch's `unlinked_projections`, so that its link can be
  turned on later. Ignored with `linked`, a `position` or `assembly_link`
  (linked anyway) and for a section. Without it an unlinked projection
  records nothing.
- **`reused`** in `sketch.project`'s answer (with or without a link): the
  sketch's entities the projection used instead of new ones, the curves it
  left out as the same (`a curve is in the sketch already: not projected
  again`) and the points its new curves end on or its new points joined.
  `entities` stays the new entities only. The application's per-pick
  Project keeps them when another pick is taken back.
- Deleting or converting an entity takes it out of its remembered record,
  which goes with its last entity, as with `projections`. Save Component
  and reparenting rewrite the records' links as the linked ones'; a copy of
  the sketch into another component remembers no sources. The `sketch`
  query lists `unlinked_projections` when there are any.
- A removal (`sketch.remove` and the edits that drop entities) that leaves
  a linked projection with no curve, only points the curves of other
  linked projections of the same kind use (a projection whose line was
  deleted while a later projection's line ends on its corner, as the
  application's Project takes a pick back), hands those points to the
  projection whose curve uses them, which follows them with that curve,
  and the emptied projection goes. A point no other projection's curve
  uses keeps its projection.

Tests: `core/sketch/src/projection_link_3836_tests.rs` (the record moved,
its entities and ids kept, the refusals, a deleted line forgetting the
record, `join_existing`'s `reused`, a removed projected line handing its
shared corner to the other projection) and
`core/model-tests/api/src/projection_link_3836_tests.rs` (a projection of
another sketch's line made unlinked with `keep_source` stays when the
source widens, links and follows with its id and the line drawn from its
end, Undo and Redo, off again and through a save and reopen links again; an
unlinked projection without `keep_source` and one whose source line was
deleted refused; `reused` of a line projected after the whole sketch).

### Clean Up Projections

`sketch.clean_up_projections` (`sketch/cleanup.rs`) tidies projected
(reference) curves; nothing else does it automatically across projections,
since two projections that coincide at one time may differ after a change
(the region finder counts coincident curves once, so they make no slivers):

- a curve the same as another (either way round, its own points or shared)
  goes; the lower id stays, which keeps the regions' names;
- with `merge`, a line on a longer collinear one goes, and two collinear
  lines that overlap and follow no source become one (the lower id, from
  the outer ends);
- constraints, dimensions and other curves that used the removed curve or
  its points use the kept curve and its points there; constraints that
  then say nothing (a curve parallel to itself) go; a curve a pattern, an
  offset or a text uses stays;
- a kept curve follows its own projection's source only (`link` in
  `cleaned`, and a warning): a merged curve is not split again when the
  sources differ;
- a region whose name changes (names are made of curve ids) and that a
  later feature uses is a warning; the whole is one undo step, and it is
  refused when there is nothing to clean up. A feature uses a region of
  this sketch when it takes it as a profile or names a face or an edge made
  from it; a region of another sketch with the same name does not count
  (`sketch_region_uses.rs`), here and in the two commands below.

### Clean Up Stale Projections

`sketch.clean_up_stale_projections` (`sketch/stale.rs`) tidies a sketch
whose linked projections stopped following their sources (the source
changed shape after the projection was made: an imported projection, a
face edited upstream). It
works on the curves the last evaluation found stale (the `sketch` query's
`stale` of each projection), so the sketch must have evaluated:

- a stale curve goes when it matters to nothing: it bounds no region a
  later feature uses (the profiles later features sweep, as they find
  them, and the regions their definitions name) and names no segment of one
  (a curve at a segment's end), no pattern, offset or text uses it, no
  constraint or dimension ties it, or a point that goes with it, to
  geometry that stays, and no curve of the user's ends on it; the others
  stay, listed in `kept` with why;
- a stale line that stays because it bounds a used region, and runs past
  the region, is trimmed to where the region's last segment on it ends (the
  user's line that closes the profile, the new outline's corner); only an
  end that nothing else holds moves (an old corner that only other stale
  lines share gets a point of its own), only when the points constrained
  onto the line stay on what is left and no dimension measures it, and
  only when every used region keeps its name and area;
- a projection that would still not follow (kept, lost, or with stale or
  unfollowed entities left) is unlinked: its entities stay as fixed
  references and the sketch stops warning; one whose entities all go goes
  with them. A projection is never linked again by geometry
  (`by_geometry`): following by geometry moves its entities to the nearest
  curves of the source, which can change the profiles and faces later
  features and other sketches see;
- a region whose name changes and that a later feature uses is a warning;
  the whole is one undo step, and it is refused when there is nothing to
  clean up.

### Project Again

`sketch.project_again` (`sketch/again.rs`) repairs a linked projection
that did not follow its source at the last evaluation: one that kept its
geometry (`kept`: its curves do not match the source's) or has entities
that found nothing like them (`unfollowed`) or that match nothing of the
source (`stale`). Its source must be there (a `lost` one is for [Clean Up
Stale Projections](#clean-up-stale-projections)). The projection is made
anew from the source's curves as that evaluation found them, as
`sketch.project` makes it (joined to the other projections of the same
body, `by_geometry` from then on), and what the sketch tied to its old
entities goes with them where that is unambiguous:

- the old outline is laid over the new one (its bounds moved and scaled
  onto the new outline's), so that an outline that moved or was resized
  covers itself;
- an old curve goes to the new curve of its kind (a circle and an arc count
  as one kind) that covers the most of it: the new curves nearest to more
  than half of 17 points along it, new curves on one line or one circle
  counted together (an arc split in two goes to its larger piece); a curve
  no new one covers so goes nowhere;
- a point of such a curve goes to the new curve's point in the same role (a
  line's end, either way round; an arc's centre and ends), another point to
  the new point nearest to where it lies; each only within a tenth of the
  new outline's size, and the nearest only when no other new point is
  within twice its distance;
- a constraint or dimension on them moves with them when every one of its
  entities of the projection moves (one that needs an arc's ends or length,
  as Arc Length or Midpoint, stays off an arc that became a circle), and so
  do the ends of the user's curves on its points and an offset whose curves
  all go one to one to curves of their kind; constraints that then say
  nothing (two arcs Equal that became one circle) go;
- a new entity that takes the place of old ones takes the lowest of their
  ids, so that the regions keep their names where their outline is the
  same; a region whose name changes and that a later feature uses is a
  warning;
- the old entities go; one that something still needs (a constraint or a
  dimension that did not move, a pattern, an offset or a text, a curve of
  the user's ending on a point that did not move) stays outside the
  projection, a curve as a construction reference, listed in `kept` with
  what holds it, so that nothing is dropped silently; points the
  projection shares with another projection stay as they are;
- the whole is one undo step; the sketch must solve after it, or it is
  refused.

A projection that only moved or was resized follows on its own, without
Project Again: one recorded without `by_geometry` (an import's, or one
in a file written without the field) whose source lists the same curves in another order or
from another start, and one with `by_geometry` whose nearest-first pairing
would tear its arcs from the curves they share points with, follows when
another pairing (the order of the lists, or nearest once the old outline's
bounds are laid over the new one's) pairs every entity with one of its
kind, leaves none of the source's over and tears nothing. A pairing that
puts an end two of its lines share in two places (a square face turned 90
degrees about its corner) gives way the same way, also to the order of the
lists with every curve in its listed direction; where no pairing keeps the
shared ends together (the source's edges came apart there), the lines
follow each their own edge, the shared end with the first of them. A
projection also follows whose
arcs of one circle, joined end to end, come from the source as one arc of
their whole sweep (the kernel does not split such a rounded end): that arc
is split as the projection's are, at the same angles from its start, and
the projection keeps its pieces (only where every such run of the
projection splits that sweep the same way).

The `timeline` query's `project_again` counts the projections it repairs;
the application offers it in the sketch's context menu, under the warning
in the Sketch Palette and in the timeline's tooltip.

Tests: `core/model-tests/sketch-refs/src/project_again_tests.rs` (with the
mock kernel: an outline of two arcs and two lines whose arc comes back in
two pieces, kept, then repaired with its offset dimensions and parallels
carried over and one undo step; a circle that becomes two arcs and two
lines and back; an import's projection listed from another start that
follows on its own; an outline whose arc in two pieces comes back as one
arc, in place and moved, follows with its offset ring),
`core/sketch/src/project_turned_7154_tests.rs` (a square turned about its
corner keeps its four corners, each line its own at 90 degrees),
`tools/ui-project-again-test.sh` (Linux).

### Project Sketch Again

Brings a whole earlier sketch projected into a sketch up to date with that
sketch: a master sketch of a parent component projected into sketches of
its child components, or a sibling's sketch. A whole sketch projected
(`sketch.project` with `source: {"sketch": "F1"}`) is one linked
projection per curve. Evaluation follows a curve that changes (a dimension
of the master sketch); a curve added to the source afterwards has no
projection, and one taken out of it leaves its last geometry with a
warning.

```json
{"cmd": "sketch.project_sketch_again", "sketch": "F4", "source": "F1",
 "replacement": "F2", "occurrence": "O1"}
```

| Command | Fields | Result |
|---|---|---|
| `sketch.project_sketch_again` | `sketch` (the sketch with the projection); `source` (the projected sketch); `replacement` (optional: another earlier sketch of the same component as `source`, followed in its place); `occurrence` (optional: the occurrence path the source is projected through, `""` for the sketch's own component) | the editing commands' fields and `sketch_again`: `source` (the sketch followed now), `added` (`{source, entities}` by the source's curve), `updated` and `missing` (`{source, carried, kept, left}` as `sketch.project_again` lists them), `unchanged` and `unsure` (curve ids); `notes` and `warnings` (below); one undo step (`Project Sketch Again in Sketch3`) |

- Only the linked projections of curves of `source` count (a projection
  of a point of it stays as it is).
- `occurrence` is needed when the sketch projects `source` through more
  than one occurrence (a component placed twice): the command never picks
  one of them, and the projections through the others stay as they are.
  New projections take the same link.
- Without `replacement`, each curve of `source` (as evaluated, before the
  sketch: the only place a source can be) is compared with the
  projections: one with a projection that follows it is `unchanged`; one
  whose projection does not follow it is projected anew (`updated`, as
  `sketch.project_again` does: ids, constraints and dimensions kept where
  they map); one without a projection is projected, linked (`added`,
  construction geometry when all the projected curves are); a projection
  whose curve is gone is taken out (`missing`): its entities go, and those
  a constraint, a dimension, a pattern, an offset, a text or a curve of the
  user's still uses stay as construction references.
- With `replacement`, its curves are mapped onto the projections by
  geometry, the old outline laid over the new one as Project Again maps
  curves (`whole_again::match_projections` in the sketch crate): a
  projection goes to a curve only when all its curves go to that one curve
  and no other projection goes there. A projection that maps takes that
  curve as its source and is projected anew from it (its ids kept); one
  that does not is taken out as `missing` and listed in `unsure`; the
  replacement's curves nothing maps to are added.
- Refused in words, nothing changed: a sketch without a linked projection
  of `source` (with Projection Link off: "turn it on to project the sketch
  again"), two occurrence links without `occurrence`, a replacement that is
  the sketch itself, comes after it in the timeline ("edit the earlier
  sketch, or move one of the two in the timeline where what they use allows
  it"), uses its geometry (directly or through other sketches), is no
  sketch, does not evaluate, or is in another component than `source`.
- `notes` give the counts ("curves of the projected sketch added: 1");
  `warnings` say what to check before keeping it: curves kept as
  construction references and what holds them, constraints and dimensions
  left on old geometry, unsure curves, and the regions later features use
  whose names change.
- The `timeline` query gives a sketch that projects whole sketches
  `sketch_projections` (how many sketches), which offers it in the
  Timeline's and Browser's menus.

Code: `core/model-commands/src/document/sketch_again.rs`
(`Document::project_sketch_again`), `core/sketch/src/whole_again.rs`
(`SketchEdit::project_onto`, `SketchEdit::drop_projections`,
`match_projections`), `core/model-api/src/sketch_again.rs`. Tests:
`core/model-tests/sketch-refs/src/whole_sketch_again_4678_tests.rs` (a
parent's master sketch in two children and a child's sketch in its
sibling: a dimension followed, a curve added and one taken out, undo, redo,
saved and reopened; a replacement with the ids kept, and one with a curve
it has nothing for; a sketch projected through two occurrences; the
refusals).

### Project far from the sketch's origin

`sketch.project` (and every path that goes through
`Document::push_projections`: other sketches' curves, Intersection Curves,
the automatic face outline, the bodies' references that snaps and
dimensions materialize), Project Again and the following of linked
projections decide whether two projected curves or points are the same by
the size of the projected geometry, not by its distance from the sketch's
origin. The tolerance is each step's relative one (`SAME` = 1e-7 for
repeats and joins, `MATCH` = 1e-6 for following, 1e-6 for Project Again's
supports) of the diagonal of the box around the geometry (at least 1 mm),
plus a floating-point allowance of 1e-11 of its distance from the origin
(`project::tolerance`, `core/sketch/src/project.rs`). So 215 km from the
origin (a body extruded from a DXF drawing at its own coordinates, or a
sketch whose origin is there) a bore's two silhouettes 16 mm apart stay
two, the edges of an extrusion picked one at a time each come in, and short
lines stay lines:

- a line is a point when it is shorter than 1e-7 of its own length (seen
  end on), plus the allowance;
- the ends of a projection's curves share a point within 1e-9 of the
  largest curve's size plus the allowance (far from the origin the ends of
  curves that meet differ by more than 1e-9 of their size);
- a spline is seen edge on within 1e-9 of its size plus the allowance;
- the face outline's own point tolerance (`kSamePoint`,
  `geometry/src/face_outline.cpp`) has the same allowance of the points'
  distance from the model origin.

Code: `tolerance`, `distinct`, `entities`, `project`, `join_existing`,
`stale_curves`, `split_like`, `pair_once`/`settle_pairs`
(`core/sketch/src/project.rs`), `successor::follow`, `again::Plan::new`.
Tests: `core/sketch/src/project_far_3422_tests.rs` (a square, a bore side
on, a short line and an end-on edge, ends within rounding, edges projected
one at a time and again, each at the origin and 215 km from it) and
`core/model-tests/sketch-refs/src/far_projection_3422_tests.rs` (a bore's
rectangle, its repeat, a linked outline following a radius change, and side
edges picked one at a time, with the body near, with the body 215 km away
and with the sketch's origin 215 km away).

#### The application's matching and the Intersection Curve far from the origin

The application reuses a projection the sketch already has when a drawing
tool's snap or the Dimension tool takes a body vertex or edge
(`SketchOp::projectBody`, `existingProjection` and `projectedLike` in
`app/sketch/BodyGeometry.cpp`): the projected point or curve where the item
projects to. That match has the model's tolerance: 1e-6 of the item's size
(the diagonal of the box round a curve's ends, middle, centre and control
points, at least its diameter and at least 1 mm; nothing for a point) plus
1e-11 of its distance from the sketch's origin, so that 215 km from the
origin a body corner 10 mm from one used before is not taken for it.

An Intersection Curve joins the ends of its pieces (the kernel's crossing,
and the chains of curves of its two sketches) by the same rule:
`curves::size_tolerance` (`core/model-base/src/curves.rs`), 1e-6 of the
diagonal of the box round the pieces' ends (at least 1 mm) plus 1e-11 of
their distance from the origin, through `path::chain_within`; it decides
whether its curve is closed and whether it lies in one plane (for a rib or
a web) by it too. The other features that chain paths (sweeps, pipes, ribs
of sketch curves, lofts, boundary surfaces, 3D sketch paths) join by
`curves::join_tolerance` (in [sketch-3d.md](sketch-3d.md): "Path features
far from the origin"; [Loops and chains far from the
origin](sketch-geometry.md#loops-and-chains-far-from-the-origin)).

Tests:

- `cli.project_far_origin` (`tools/cli/project-far-origin-test.py`, OCCT):
  a reported case rebuilt, a DXF plate with a round hole at its own
  coordinates 215 km from the origin inserted with `sketch.import_dxf` and
  extruded, and the same native profile at the origin. The bore's face
  projected into a sketch on XZ is its two rims and two silhouettes, again
  nothing new with the warning; the side edges and the far face's edges
  picked one at a time into sketches on XZ and XY each come in as their
  line, point or circle, a line projected before again adding nothing with
  the warning; linked and unlinked. The far design is saved as
  `project-far-origin.mitcad` in the test's work folder.
- `core/model-tests/sketch-refs/src/far_projection_paths_3555_tests.rs`
  (mock kernel), each with the geometry and the sketch's origin at the
  design origin, the geometry 215 km away, and the sketch's origin 215 km
  away: an Intersection Curve's 10 mm pieces projected (and again) and
  crossed by a plane; Intersect of a face (and again); the automatic
  outline of the face a sketch is made on (and the face again); Project
  Again of a circle whose source became a slot; the vertices and the edge a
  snap and a dimension project, linked; an earlier sketch's square
  projected whole (and again).
- `app/tests/body_projection_far.cpp` (`app.unit`): the application's match
  of a corner, an edge and a round edge at the origin and 215 km away,
  nothing 0.1 mm or 10 mm off taken for them.
- `intersection_curve::tests::pieces_join_as_a_path_features_do`
  (`core.model`): the pieces of a square 200 km away join, those with a
  gap of 0.05 mm do not.

## Geometry of other components

A sketch belongs to its component and lies in that component's
coordinates, but its plane and its projections may be geometry of another
component (`core/model/src/links.rs`): a planar face, a construction plane
or an origin plane, and edges, faces and vertices to project. Such
geometry is named with where it was picked: `occurrence`, the occurrence
path from the root to its component (`"O1"`, `"O1/O4"`, `""` for the
root), and optionally `context`, the path the sketch's own component is
seen at (default: the first path to it). The model keeps both as an
`OccurrenceLink` (`{"source": "O1", "target": "O2"}`):

- `sketch.create` with `occurrence` stores the plane's link as the sketch's
  `plane_link`; `sketch.project` with `occurrence` moves the picked
  geometry into the sketch, and a linked projection keeps the link in its
  record (`projections[i].link`). Geometry in the sketch's own component
  needs no link, and none is stored for it.
- Evaluation finds the geometry in its component at the sketch's point of
  the timeline and moves it by `placement(target)⁻¹ · placement(source)`,
  the occurrences' placements there. The sketch follows when the geometry
  changes or either occurrence moves; the cache keys on those placements
  and on the other component's bodies the evaluation read. A face's frame
  is the frame of every planar face, taken in the sketch's coordinates; a
  construction or origin plane keeps its own axes.
- A target that does not lead to the sketch's component any more (a copy,
  an occurrence deleted) is replaced by the first path to it; a source path
  that leads nowhere fails the sketch with the reason. The sketch must come
  after the features that make the geometry, as with any reference.
- Without `occurrence`, another component's body fails the sketch (`body
  F3.b0 (from Extrude2) belongs to A; …`), a construction plane of another
  component is refused, and `sketch.project` refuses a body of another
  component (`… is a body of A, not of B; pick it where an occurrence of A
  shows it`).

The `sketch` query shows `plane_link`. Other features take geometry of
another component the same way: a combine's tools (tools in occurrences or
`tool_links`, [combine](solid-features.md#combine)), an extrusion's and a
revolution's objects (`object_links`, [extrude](solid-features.md#extrude),
[revolve](solid-features.md#revolve)), a sweep's path and guide surfaces
(`body_links`, [sweep](sweeps-surfaces.md#sweep)), a pulley's or gear's
shaft (a seat's `link`, [Seats on
shafts](holes-machine-elements.md#seats-on-shafts)), an Isoparametric
Curve's face, its picked point moved with it (`links`, the Isoparametric
Curve in [sketch-3d.md](sketch-3d.md)), a [derive](#derive)'s bodies, a
[Reference Geometry](#reference_faces-reference_edges)'s sources and a
profile reference ([Sketch profiles of another
component](#sketch-profiles-of-another-component)). Tests:
`core/model-tests/links/src/link_tests.rs`, `core/model/src/links.rs`.

### Sketch profiles of another component

A feature of one component may take the closed planar regions of a sketch
of another component. A profile reference then carries the occurrence link
it was picked at, as other references to another component's geometry do
(`core/model/src/links.rs`):

```json
{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}",
 "link": {"source": "O2", "target": "O3"}}
```

`source` is the occurrence path the region was picked at (one of the
sketch's component), `target` the one the feature's component is seen at;
an empty path (the root) is left out, as in other links. The sketch is
evaluated in its own component and its frame moved into the feature's
coordinates by `T = placement(target)⁻¹ · placement(source)` at the
feature's point of the timeline, so the feature follows the sketch's edits
and both occurrences' placements. The feature and its bodies stay in the
feature's component (the active one for `add_feature`), the sketch in its
own. Without `link` a profile is its own component's, and a sketch of
another component is refused (`Sketch1 is in Support; a feature of Avant
cannot use it`); only a Sweep's or a Loft's region beside a path linked to
the same sketch gets the path's link ([Paths on another
component](linked-designs.md#paths-on-another-component)). The
`feature` query and the design file keep the link as given.

- Where: `profiles` of Extrude, Revolve, Sweep, Patch, Emboss, Helix, Cell
  Grid, Sheet Face (with its panel slots), Sheet Cut and Perforate's
  `outline`, a Flex item's `profile`, and a Loft's `profile` section
  (`{"type": "profile", "sketch": …, "region": …, "link": {…}}`).
- The regions of one sketch are picked at one place: a feature whose
  profiles of one sketch carry different links is refused (`the profiles of
  one sketch must be picked at one place of the design`).
- A link whose `source` leads nowhere (the occurrence deleted) fails the
  feature (`the occurrence the profiles were picked at is no longer in the
  design`); one that leads to another component than the sketch's fails
  too (`… no longer shows their sketch`). Another occurrence is never taken
  in its place.
- A sketch on a curved face gives its profiles to features of its own
  component only (`a sketch on a curved face gives its profiles to features
  of its own component only`).
- The design policy counts the link as a reference: the feature's component
  needs `reference_others`, the sketch's `references_from_others` (a new
  feature that breaks it is refused, `Extrude1 in Avant cannot reference
  geometry of Support: …`).
- The feature's other picks in the same sketch (a Revolve's axis on one of
  its lines) are moved by the same link.

Code: `core/model/src/features/extrude.rs` (`ProfileRef::link`,
`profile_sketch`, `one_place_per_sketch`), `EvalContext::linked_sketch` in
`core/model/src/features/geom_ref.rs`, `FeatureDef::profile_links` in
`core/model/src/features/mod.rs` (also read by `check_components`,
`policy::links` and `joints::referenced_occurrences`). Tests:
`core/model-tests/links/src/foreign_profiles_3553_tests.rs` (a reported
case with turned and moved occurrences: the body where the regions are, the
preview alike, the feature and body in the active component; both
occurrences moved and the sketch edited; a second and a nested occurrence
kept through an edit and the design file; a deleted occurrence; the policy
both ways; regions of one sketch at two places; a Loft section; a Sheet
Face) and the UI test `foreign-profiles-edit` (the edit panel loads the
region at its occurrence and keeps its link, `app/COMMANDS.md`).

#### Profile links through copies, moves, saves and replacements

A profile reference's `link` is kept, or rewritten as the other occurrence
links are, by every edit that moves occurrences, features or components,
in every feature that takes profiles (the list above). The body stays where
the design shows the regions:

- **A copy of a component** (`paste_new`, a copy inserted from the
  design): a feature of the copy whose sketch is outside the copied
  component keeps that sketch and the occurrence it was picked at, and is
  seen from the copy's occurrence; a sketch copied with it (a component
  holding both copied) is replaced by its copy, seen at the copy's
  occurrence.
- **An occurrence moved into another component** (`reparent_occurrence`,
  where it stays in the design): the links through it take its new path,
  on either side, in every feature that takes profiles.
- **Move Features into a Component** (`move_to_component`, into a new
  component or an existing one with `destination`): a moved sketch is read
  through its new occurrence; a moved feature sees the regions from its new
  component. An Extrude with a distance extent moves into an existing
  component placed elsewhere and keeps its body where it was.
- **Save Component as Design** (`save_component_as_design`), and a design
  edited in place: a sketch outside the saved component whose profiles a
  feature of it takes is copied into the new design as a sketch of the
  feature's component, right before it, on a fixed frame where the link
  shows the sketch then (its linked projections as fixed curves, its own
  dimensions copied); the feature takes the copy, without a link, and the
  references list it as `{"kind": "profile", "frozen": true, …}`
  ("Extrude1: its profiles of Support:1, frozen at its current geometry").
  A Loft's sections of one sketch picked at two occurrences each take a
  copy of their own. A sketch on a curved face, a 3D sketch, or one without
  a result, cannot be copied so: the save is refused, as with other
  references it cannot carry, and the refusal names the feature, the
  occurrence and the reason ("Extrude1: its profiles of Support:1, left
  out: a sketch on a curved face cannot be copied"). What a Sweep or a
  Loft takes of a sketch its path runs along is copied with it ([Paths
  along other components'
  curves](linked-designs.md#paths-on-another-component)).
  Regions bounded by the face the sketch lies on are not carried by the
  copy. A sketch inside the saved component keeps its link, by the new
  design's paths.
- **Replace Component** (`replace_component`): a profile reference picked
  at a replaced occurrence names the matching sketch of the replacement (by
  name and type, then by order, as the other picks), with the same link.
  Without a matching sketch it keeps the old one and fails with `… no
  longer shows their sketch`.

Code: `core/model/src/document/profile_links.rs`
(`FeatureDef::profile_slots_mut`, `Document::freeze_profiles`), with
`CopyReferences::profile_links` (`copy.rs`), `Rewrite::feature`
(`reparent.rs`), `follow_references` (`move_features.rs`),
`relocate_links` (`move_destination.rs`), `freeze_scoped`
(`save_component.rs`, `CutKind::Profile`) and `links_of`
(`replace_component/picks.rs`); `joints::referenced_occurrences` counts the
profiles' occurrences. Tests:
`core/model-tests/links/src/profile_links_3585_tests.rs` (Paste New of the
feature's component and of a component holding both; Support and Avant
moved into another component, with a Sheet Face, and undone; Move Features
of the Extrude and of the sketch into new components, and of the Extrude
into an existing component placed elsewhere; Save Component as Design of
the feature's component and of a component holding both; Replace
Component).

### Assembly projections and Freeze Projection

While a design is edited in place (Edit in Place), what a command picks of
the assembly around it is fixed where it is at that time. A projection of
an edge, a face or a vertex of the assembly can instead stay linked to the
assembly's **file** (Link to Assembly), so that the design, a file of its
own that opens on its own, follows a change of the assembly when it is
updated explicitly.

```json
{"cmd": "sketch.project", "sketch": "F4", "source": "F1:import(3)", "body": "F1.b0",
 "occurrence": "O5", "linked": true, "assembly_link": true}
{"cmd": "sketch.freeze_projection", "sketch": "F4", "entities": ["c7"]}
{"query": "assembly_projections", "base": "/designs", "design": "/designs/part.mitcad"}
{"query": "assembly_projection_sources", "requests": […], "check_names": false}
{"cmd": "update_assembly_projections", "assembly": "holder.mitcad",
 "file": "/designs/holder.mitcad", "sources": […], "repair": false}
```

An update goes in three steps: the design's `assembly_projections` query
says what each projection needs; the assembly's document answers it with
`assembly_projection_sources`; the design takes the answer with
`update_assembly_projections`.

| Query | Fields | Answer |
|---|---|---|
| `assembly_projections` | `design` (optional: the design's file, which the assembly must link), `base` (optional: the design's folder; left out, the one it was read from) | (query of the design) `assemblies`, one per assembly file: `assembly` (the recorded path), `file` (where it is followed to, null when it is not there), `problem` (why not, in words: moved or deleted, outside the project), `sketches`, and `requests`, what each projection needs: `sketch`, `index`, the record's places, `direction` (the sketch's normal in the design) and `design` |
| `assembly_projection_sources` | `requests` (the `requests` of `assembly_projections`); `check_names` (default false; a repair: the placements must have the names they had) | (query of the assembly's document) `sources`, for each request in its order: `sketch`, `index`, `curves` in the design's coordinates (`{"line": …}`, `{"conic": …}`, `{"point": …}`, as `Curve3` serializes), `transform`, or `problem` in words: the linked component or its placement gone, the design not linked there any more, the placement, body, face or edge gone, a circular reference (below); with `check_names` also placements of other names |

| Command | Fields | Result |
|---|---|---|
| `update_assembly_projections` | `assembly` (the assembly's path as the projections record it); `file` (the file the assembly's document was read from; with `repair`, the file that takes its place); `sources` (the `sources` of `assembly_projection_sources`); `repair` (default false); `base` (optional: the design's folder; left out, the design file's) | (command of the design) `updated` (sketches), `messages`, `label`, `kept`; one undo step `Update Assembly Projections`, none when nothing moved |
| `sketch.freeze_projection` | `sketch`; `entities` (curves and points of the projections, `c<n>`, `p<n>`) | the sketch edit's report with `frozen`, `linked` and `assembly` (how many of each went); one undo step `Freeze Projection in <sketch>`, which Undo takes back |

- **`begin_edit_in_place`** takes `path`, the holder's file. Without it (an
  assembly not saved) Link to Assembly is refused.
- **`sketch.project` with `assembly_link`** (implies `linked`): the
  projections of the assembly around the design that the command made are
  kept as the sketch's `assembly_projections` instead of being frozen, in
  the command's undo step; the answer has `assembly_projections` (how many)
  and a line in `in_place_notices`.
  - A record holds `assembly` (the assembly's file, relative to the
    design's folder when it is in the design's project, as a link path is
    recorded; rewritten by Save As as links are), `component` (the linked
    component in the assembly that stands for the design), `edited` (the
    placement of it the design was edited in: the first one, the reference
    from then on), `occurrence`, `body` and `source` (the source's
    placement, body and face, edge or vertex by the **assembly's** names,
    found by geometry, below), `outline`, `target` (the design's occurrence
    path to the sketch's component), `transform` (from the source body into
    the design, as the last update found it), `names` (the placements'
    names, which a repair checks) and `entities`.
  - The entities are fixed reference entities: they keep their last
    geometry at every evaluation; their ids stay through updates, so
    profiles, constraints and features on them stay. A vertex's entity is a
    fixed reference point.
  - Refused in words, the projection taken back: outside the mode; a
    section (Intersect), a chain or anything but a body's edge, face or
    vertex (`only edges, faces and vertices of the assembly's bodies can be
    linked to the assembly …`); geometry of another placement of the design
    itself (a second component linked from the same file) or an assembly
    the design itself links (`linking this geometry would make a circular
    reference …`), or geometry made from the design through other designs
    (below); an assembly not saved, or outside the design's project. The
    design policy's Reference Others applies as to any linked projection: a
    Component design must allow it for the reference.
  - Without `assembly_link` a pick of the assembly is fixed.
- **`update_assembly_projections`**: the entities of every projection
  recorded with `assembly` follow the curves `sources` give, each the fresh
  curve of its kind most like it (as a linked projection follows its
  source); a vertex's point moves to where the vertex is. A source with a
  problem, or curves that find nothing like them, keep their last geometry
  with a line in `messages` (counted in `kept`). The file must be where
  `assembly` is followed to. With `repair`, `file` takes the place of a
  moved or missing assembly: the records take its path, in one undo step
  `Repair Assembly Projections`, refused as a whole (`the chosen file
  cannot take the place of the assembly: …`) unless every source is there,
  under the same names.
- **`sketch.freeze_projection`**: every linked projection and assembly
  projection that lists one of `entities` does not follow its source from
  then on; all their entities stay where they are, reference geometry with
  the Fix constraint (`fixed`), so the sketch's shape and what uses it
  stay. Refused when none of them follows a source (`nothing to freeze:
  none of the selected entities follows a source`) or an entity does not
  exist.
- Convert to Unlinked Sketch Geometry and Delete leave the entities they
  take out of their assembly projections, as out of linked projections.
- The `sketch` query lists a sketch's `assembly_projections`.

#### The assembly's names, found by geometry

The body shown around the design is a moved copy of the assembly's, read
again with names of its own. The picked face, edge or vertex is recorded
by the name of the assembly's item with the same kind of surface or curve,
the same area or length, and the same curves (a face's boundary, an edge's
curve, a vertex's point) moved into the design within 0.000001 mm; a vertex
by the faces that meet there, each found so, its point checked. The item
the kernel lists in the same place is taken only among several alike;
geometry the assembly has nowhere is refused (`the picked geometry has no
lasting name in the assembly …`).

#### Circular references through other designs

They are refused at Link to Assembly (`linking this geometry would make a
circular reference: it is made from this design through another design of
the assembly …`) and not given by `assembly_projection_sources`
(`problem`: `the projected geometry is made from this design through
another design of the assembly: a circular reference cannot be updated`):

- a placement of the design inside a design the assembly links with its
  components (that design's file read for which of its components the body
  is);
- a design linked as one set of bodies that links the design;
- a design whose own assembly projections have, in the same sense, a source
  made from the design (A projects from B, whose geometry follows a
  projection of A).

An assembly's own bodies are not taken as made from the designs it links,
so a design projecting the assembly's own geometry is no cycle. The
designs met are read from their files without their B-rep data, each once
per check (`document/assembly_projection_cycles.rs`).

Code: `core/sketch/src/assembly_projection.rs` (the record, Freeze
Projection), `core/model-commands/src/document/assembly_projections.rs` (Link to
Assembly, the list, the sources, the update, `holder_name`),
`core/model/src/document/assembly_projection_cycles.rs`,
`core/model/src/document/edit_in_place.rs` (where each body shown is in the
holder; the holder's definition kept for the check while the mode lasts).
Tests: `core/model-tests/api/src/assembly_projection_3496_tests.rs` (a
linked hole's circle extruded, the part opened alone, the hole moved and
updated after both designs reopen, Undo, Freeze Projection and its Undo;
two placements and a moved placement; a body gone; a moved assembly
repaired, another assembly refused; a circular reference refused while an
unlinked pick is fixed),
`core/model-tests/api/src/assembly_projection_3557_tests.rs` (a vertex
linked and updated; a face and an edge recorded by the holder's item of
their geometry, not of their place in the list, and geometry the holder
lacks refused; a cycle through another design's projection refused and not
updated; a placement of the design inside a subassembly refused while the
assembly's plate and the subassembly's own body link) and
`core/tests/test_assembly_projection_names.cpp` (the real kernel: a plate's
top face, its hole's edge and a corner vertex recorded by the names the
assembly gives the same geometry).

## Body geometry in a sketch's plane

`{"query": "plane_geometry", "sketch": "F3"}`
(`document/plane_geometry.rs`) lists the edges and vertices of the visible
bodies before the sketch that lie in its plane, in sketch coordinates:
what the sketch Dimension tool picks and the drawing tools snap to, each
projected (`sketch.project`, linked) only when a dimension or a point is
made from it. The answer is an array:

```json
[{"source": "E{F2:end(r{…})|F2:side(c1[c4,c2])}", "body": "F2.b0", "kind": "line",
  "geometry": {"start": [-30, -20], "end": [30, -20]}},
 {"source": "V{F2:end(r{…})|F2:side(c1[c4,c2])|F2:side(c2[c1,c3])}", "body": "F2.b0",
  "kind": "vertex", "geometry": {"at": [30, -20]}}]
```

- `source`, `body` and `occurrence` are what `sketch.project` takes to
  project the item; `occurrence` (the occurrence path from the root, as in
  [Geometry of other components](#geometry-of-other-components)) only for a
  body of another component, which counts at each occurrence that shows it,
  moved into the sketch's coordinates, and only when the design policy lets
  the sketch reference that component's geometry. The sketch's own
  component's bodies come once, without `occurrence`.
- `kind`: `vertex` (`geometry.at`), or the sketch entity type the edge
  projects to ([Projected edges stored as
  splines](#projected-edges-stored-as-splines)), `line`, `circle`, `arc`, `ellipse`, `elliptical_arc` or
  `spline`, with `geometry` as the `sketch` query gives a curve's (a
  circle's or an arc's `center` is where a centre pick lies).
- An edge counts when every point of it is in the plane within the model's
  linear tolerance (1e-6 times the body's size, at least 1e-6 mm): a line's
  ends, a conic as a whole (an arc of a circle that leaves the plane meets
  it in two points only), a B-spline's poles. Edges the kernel names none
  for are left out. A vertex counts when its point is in the plane.
- The kernel lists a body's named edges with their curves at once, by index
  (`Kernel::named_edge_curves`: what `Kernel::curves_of` gives for each
  edge's name, without resolving the names back; a kernel without it lists
  `Kernel::edges` and asks `Kernel::curves_of` each name), and its vertices
  with their names and points (`Kernel::indexed_element`); the coplanarity
  test is the model's. A body whose bounding box does not reach the plane
  is skipped. Its enclosing box (`Kernel::enclosing_box`, cheap and kept by
  the shape) is tested first: one that stays off the plane by its own
  tolerance needs no tight box, which the kernel works out at a cost on
  first use (seconds for an assembly of hundreds of bodies); the answer is
  the same, since the tight box lies inside it (`cli.plane_geometry_bodies`
  compares both forms). For a body the plane may cross, the tight box, whose
  size the tolerance grows with, is asked for only by an edge or vertex
  farther from the plane than a 1 mm body's tolerance and no farther than
  the enclosing box's.
- Visibility is the model's (the body and every occurrence on its path
  shown, as the `instances` query's `visible`); the Sketch Palette's Above
  Sketch, cleared, only cuts what the view draws, so the edges in the
  plane stay in the answer.
- A sketch on a cylindrical or conical face ([Sketches on round
  faces](sketch-geometry.md#sketches-on-round-faces)):
  its face is its plane. An edge counts when its points (a line's ends and
  seven points between them, 25 points of another curve) lie on the face's
  (unbounded) surface within 1e-5 of the body's size, a vertex when its
  point does; each is its development, as `sketch.project` makes it (an end
  circle of a cylinder a line once around it). A body whose enclosing box,
  as a ball about its middle, stays off the surface is skipped. Out of the
  plane the others are developed as well, an edge across the face, whose
  development has no length, as `kind` `point`; `path` holds the sketch
  points of the face's points nearest to theirs with their heights above
  the face along its outward normal there (a line's nine points), `height`
  that of its middle point. An edge or vertex with a point on a cylinder's
  axis has no development and is left out. The key (`plane_geometry_key`)
  also follows the face's size and place.

### Out of the plane

With `"out_of_plane": true` (the sketch Dimension tool) the answer also
lists every other named edge and vertex of the same bodies, after the items
in the plane (which come first, as without it). Each is what
`sketch.project` makes of it: projected onto the plane along its normal,
`kind` and `geometry` as above (a line as its line, a circle in a parallel
plane as its circle, a tilted one as an ellipse or a line, a vertex as its
point), and an edge along the normal (seen end on: a line whose projection
has no length) as `kind` `point` with `geometry.at`. Each also has:

```json
{"source": "E{…}", "body": "F2.b0", "kind": "line",
 "geometry": {"start": [30, -20], "end": [30, 20]},
 "in_plane": false, "height": -10,
 "path": [[30, -20, -10], [30, 20, -10]]}
```

- `in_plane`: false (the items in the plane have no such field);
- `path`: where it is, for a client that picks it where the view shows it:
  its points in sketch coordinates with their height above the plane along
  its normal (negative below), from its start to its end: a line's two
  ends, 25 points of a conic, a helix or a B-spline (its poles when its
  knots do not fit), a vertex's one point;
- `height`: a vertex's height, a conic's centre's, else that of the middle
  of `path` (where a client shows a circle's centre).

The bounding box test that skips a body is not made in this form; the
enclosing box still saves a tight box for a body that stays off the plane.
A job the query runs in stops between bodies when it is cancelled (the
application reads this form off the UI thread).

The visible bodies are those the view shows: a body hidden by its light
bulb or by one of an occurrence above it is left out, and so is one that
Isolate (`set_isolation`) leaves out of the view, the sketch's own
component's included when the isolation leaves it out. Isolate and
Unisolate change the bodies looked at, so the
[key](#the-key-of-a-sketchs-body-geometry) too.

### Where the plane cuts the bodies

With `"section": true` (`Document::plane_section`,
`document/plane_geometry/section.rs`; `out_of_plane` is then ignored) the
answer is instead the curves where the sketch's plane cuts the same visible
bodies, in sketch coordinates: what the drawing tools snap to besides the
edges in the plane (a point on a section curve, its ends, the center of a
circular or arc section), each projected only when a point is placed
there, as the section of its face (`sketch.project` with `"section": true`
and the face as `source`, linked; [Section curves in
sketches](#section-curves-in-sketches)):

```json
[{"source": "F2:side0", "body": "F2.b0", "kind": "circle",
  "geometry": {"center": [40, 0], "radius": 11.18}, "section": true}]
```

- `source` is the face the curve lies on, `body` and `occurrence` as above;
  `kind` and `geometry` as for an edge (a line, circle, arc, ellipse,
  elliptical arc or spline), one item per piece (`Kernel::section_curves`
  of the whole body, cut where the body is: the sketch's plane moved back by
  an occurrence's link, the curves moved into the sketch's coordinates).
- Only bodies whose bounding box the plane crosses (within the model's
  linear tolerance, the cheap enclosing box tested first) are cut; a body
  the kernel cannot cut gives nothing. Pieces on faces without names and
  B-splines joined across faces (no single face's section gives them) are
  left out: no section of a face could follow them.
- A sketch on a face gets the face's outline too (the plane cuts the body
  there); the client lets the edges in the plane win.
- It is read as a job that gives way: a cancel stops it between bodies,
  between the faces of one and inside a face's section (the kernel's call
  runs under the job's monitor, `Kernel::interruptible`), and the query
  answers an error. Each body's section is kept once made (a side cache
  keyed by the body, its shape's version and the plane in the body's
  coordinates), also by a read that is cancelled, so the next read cuts
  only the bodies left and a slow section completes over a few edits. A
  read drops what it does not need any more: the sections of bodies
  changed, moved against the plane, hidden or out of its reach, and of
  another plane. A section the kernel cannot make is kept as nothing.
- The kernel cannot stop inside one face's intersection with the plane, so
  a body's section goes on past the cancel: it runs over a detached copy of
  the body on a thread of its own while the read waits, the cancel fails
  the read within milliseconds, and the next read of the same body and
  plane takes the section that went on (or waits for its rest) instead of
  starting it again. A section left for a body or plane the next read does
  not ask for is given up when that read starts another. The kernel's time
  limit (`MITCAD_KERNEL_TIME_LIMIT`) counts from the section's start; a
  section given up at it is kept as nothing.
- The [key](#the-key-of-a-sketchs-body-geometry) covers this answer as
  well: the same bodies and frame, the same section. A job that reads it in
  the background stops at a cancel between bodies.

Tests: `core/model-tests/analysis/src/plane_geometry_tests.rs`
(`a_sketch_through_the_block_has_its_section_by_face` for the section
form), `cli.isolated_sketch_geometry_reported` (a reported design under
`MITCAD_MITCAD_REPORTED`).

### The key of a sketch's body geometry

`{"query": "plane_geometry_key", "sketch": "F3"}` answers `{"key": "<32
hex digits>"}`, a fingerprint of what the sketch's
[`plane_geometry`](#body-geometry-in-a-sketchs-plane) query reads: the
sketch's frame and, for each body it looks at, the body, the version of its
shape (the result that made it), the occurrence path it is seen at and the
transform into the sketch's coordinates. The same key means the same
`plane_geometry` answer, in the plane and with `out_of_plane` alike, so a
client keeps what it read while the key stays. An edit of the sketch itself
(an entity, a constraint or a dimension added) changes the document's
revision but not the key, as the bodies before the sketch stay; a body
before it built again differently, shown or hidden (by its light bulb or by
Isolate), or an occurrence moved changes it. The key is cheap (no kernel
call), unlike the out-of-plane answer of a large assembly: hundreds of
thousands of items, seconds to list. Refused as `plane_geometry` is: an
unknown feature, one that is not a sketch, a sketch with no plane yet.
Tests: `core/model-tests/analysis/src/plane_geometry_tests.rs`
(`plane_geometry_key_*`).

## Geometry a later feature moves

While a sketch edit holds the placements (`set_marker` with
`hold_placements`, [Where a sketch edit shows the
components](sketch-geometry.md#where-a-sketch-edit-shows-the-components)),
a feature after the sketch, a joint or a Move, may move another component
relative to the sketch's. A linked projection of its geometry would have it
where it is before that feature, away from where it is shown. So, for the
two components' geometry only when such a feature moves one against the
other (by more than the model's tolerance):

- `plane_geometry` (in the plane, `out_of_plane` and `section`) lists the
  geometry where the design shows it, and its key follows.
- `sketch.project` without `linked` makes the curves where the geometry is
  shown. `keep_source` remembers no source: linked later, they would leave
  that place.
- `sketch.project` with `linked` is refused (`a later feature, such as a
  joint, moves the picked geometry relative to the sketch's component, …:
  project it without Projection Link`), as a linked end of
  `sketch.blend_curve` on a model edge is. With `unlink_if_moved` true it
  is made as without `linked`, and `notes` (`note_messages`) say so.
  `position` (a saved Position) places both components itself: no change.
- `sketch3d.add_point`, `sketch3d.add_line`, `sketch3d.add_arc` and
  `sketch3d.attach` refuse such a source; with `unlink_if_moved` true the
  source is left out, the point stays where the command gives it, and
  `notes` say so (`sketch3d.attach` then changes nothing).
  `sketch3d.include` and `sketch3d.replace_reference` refuse it.

```json
{"cmd": "sketch.project", "sketch": "F5", "source": "E{F2:end(…)|F2:side(…)}",
 "body": "F2.b0", "occurrence": "O1", "linked": true, "unlink_if_moved": true}
→ {"entities": ["p1", "p2", "c3"], "notes": ["projected where it is shown, …"], …}
```

The curves are then on the geometry in the finished design too. Projections
the design already has are not changed. Without held placements (the marker
moved without `hold_placements`, or at the end of the timeline)
`sketch.project` works as before.

Code: `Document::moved_link_transform` in
`core/model/src/document/held_placements.rs`, read by
`Document::projection_target` and `Document::plane_geometry`. Tests:
`core/model-tests/joints/src/moved_projection_6140_tests.rs`.

## Projected edges stored as splines

A body may store an edge that is a circle, an arc or a straight line as a
B-spline: a sheet that a later sheet feature builds again from its regions
stores the rims of its holes and its straight sides so. A sketch takes such
an edge as what it is:

- `sketch.project` of an edge, a face or an open edge gives a `circle`, an
  `arc` (with the edge's own ends) or a `line` for an edge that runs on one
  within 1e-6 mm, whatever the body stores, as the `edges` query with
  `geometry` reads it. `plane_geometry` lists it with that `kind`.
- A linked projection follows it so: a hole's projected rim stays the same
  `circle`, with its dimensions and constraints, when a Sheet Cut put before
  the sketch builds the sheet again, and when Update Link takes a plate with
  one.
- A projection saved with a `spline` for such an edge keeps it: the spline
  follows the edge as the body stores it, with no warning, and what is
  constrained to it stays. In one projection each entity follows the form it
  has. Projecting the edge anew gives the circle.
- As they are stored come the edges of an import's projection with `chain`
  (joined into one spline) or `part` (fractions of the stored curve),
  section curves, another sketch's curves, a curve feature's curve and a 3D
  sketch's reference curves. Paths, rails and other features that take
  edges are unchanged.

An edge of the sketch's own face that a curve of the sketch lies on in this
way is one profile boundary with it.

Code: `recognised_curve` in `geometry/src/sketch_ref.cpp`
(`Kernel::recognised_curves`), `read_curves` in `core/sketch/src/project.rs`,
`found_source` in `core/model/src/features/sketch.rs`. Tests:
`tools/cli/project-sheet-rim-test.py`,
`core/sketch/src/project_recognised_7442_tests.rs`,
`geometry/tests/test_section_curves.cpp`.
