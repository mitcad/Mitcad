<!-- SPDX-License-Identifier: MIT -->
# Completeness check: the sketch-projections topic

The rewrite of `core/model-api/src/reference/sketch-projections.md` into one
entry per command, query and feature type (mitcad#5382, phase B of
mitcad#5290) checked against the old text (the topic file as the move left
it on `dev`, 5b63532da6). For each old section: each fact kept (and
where), dropped (history, a fixed bug's note, a duplicate) or moved to
another topic. Then the contradictions settled by the code, the entries of
the topic's names, and the map of old headings to new ones.

A mechanical pass backs the reading: every backticked token, every number
and every quoted message of the old text (the moved sections left out) was
looked for in the new text. What it did not find is listed under
"Dropped" below or is a ticket or issue number.

## Moves outside this file

- Three sections the move had put here belong to other topics and moved
  verbatim to the end of their topic files; their `manifest.tsv` and
  `anchors.tsv` rows name the new topic:
  - *A holed profile's taper and its resolved taper side by side* to
    `manufacturing.md`, after the round it follows (*The two copper sides
    of a board built side by side; a failed taper's parts traced*, which
    is there).
  - *A saved conversation kept outside the project* and *A saved
    conversation kept outside the project: MitCad Cloud and a restore* to
    `app-and-agents.md`, after *A conversation saved with a design*, which
    they extend. The first one's link to that section became a link
    inside the file.
  Their text keeps its history wording; those topics' rewrites settle it.
- The `sketch.blend_curve` part of the old *Project and Blend Curve take
  open edges of surface bodies* is `sketch-geometry.md`'s
  (`sketch.blend_curve` is that topic's name). Its facts (a model edge as
  `curve1` or `curve2`, named or open; projected first by
  `Document::project_blend_end`, linked unless `linked` is false;
  `occurrence1` / `occurrence2`; an edge projected before gives the
  sketch's curve; `at1` / `at2` in the edge component's coordinates, moved
  into the sketch, the nearer end joined, `[x, y]` for a sketch curve; one
  undo step `Blend Curve in <sketch>`, a refusal of either leaving the
  design as it was; the answer is the blend's) are in mitcad#5295's
  *Blend Curve in a sketch* (`sketch-geometry.md`), which this branch
  carries; this file links it.
- Sections of names other topics own stay here, cleaned of history, as
  the projection behaviour those names' entries link to:
  `sketch.clean_up_projections`, `sketch.clean_up_stale_projections`,
  `sketch.project_again`, `sketch.project`, `sketch.convert_projected`
  (`sketch-geometry.md`'s rows link here), `plane_geometry` (core) and
  `plane_geometry_key` (app-and-agents), the `profiles` query's measures
  and component (core). Those topics' rewrites may replace them with
  links; no other topic branch had done so when this branch was made.

## The entries of the topic's names

Each name has one main entry (a table row in a `Command` or `Query`
table, or a heading that lists a feature type); no other file has a row
for it (checked over all topic files, the carried `sketch-geometry.md`
included).

| Name | Main entry |
|---|---|
| `derive` | `Feature definitions > derive` |
| `reference_faces`, `reference_edges` | `Feature definitions > reference_faces, reference_edges` |
| `detach_reference`, `link_reference` | rows in `… > reference_faces, reference_edges > Linked and detached references` |
| `profile` (query) | row in `Profiles > Profile selections` (new: the query had no row before) |
| `autoselect_profiles` | row in `Profiles > Autoselect profile groups` (new) |
| `sketch.set_profile_boundary` | row in `Profiles > Profile Boundary` |
| `sketch.set_projection_link` | row in `Projections > Projection Link of projected geometry, and what a projection reused` (new) |
| `sketch.project_sketch_again` | row in `Projections > Project Sketch Again` (new) |
| `sketch.freeze_projection`, `update_assembly_projections` | rows in `Geometry of other components > Assembly projections and Freeze Projection` (new) |
| `assembly_projection_sources` | row there (new), beside `assembly_projections` (a file query outside the agents' vocabulary) |

Fragments of these names in other topics (`owners.tsv`):

- `derive` in `solid-features.md`: *Joins in a wall's plane beside another
  wall* names `derive`, a function of the sheet adapter, not the feature;
  *Weld* names `derive`'s links as the form of its own and links *Geometry
  of other components*. Nothing to merge; both stay.
- `profile` in `sheet-metal.md`, `build.md`, `assemblies.md`,
  `printing.md`, `manufacturing.md`, `linked-designs.md`: each is a field
  or a word named `profile` (a flange's, a belt's, a bit's, a print
  profile, a Flex item's), not the query. Nothing to merge.
- `sketch.set_profile_boundary` in `sketch-geometry.md` (*An outward
  offset of the automatic face outline bounds a band*): a mention with a
  link to *Profile Boundary*; stays.

## Completeness, section by section

Ticket and issue numbers were taken out of every heading and text (the
test files' names keep theirs: they are paths).

### Feature definitions (old `## Feature definitions`, a context heading)

Kept as the heading of `derive` and `reference_faces, reference_edges`.
The old subsections *Profile selections* and *Profile references after a
sketch change* moved under `## Profiles`.

### Profile selections

- The `profiles` of extrude, revolve, sweep and helix; same in preview and
  feature → kept.
- A region: a face of the planar arrangement with its holes; nested and
  overlapping shapes, the A/B/C example → kept.
- Face-bounded regions: the face's named boundary edges, transient, a line
  splits, an octagon in a circular face, construction curves, face holes,
  regions outside the face; `face_bounded`; `b{<edge>}` keys and the
  example; `b{O{…}}` for an open edge from a sketch profile, its example,
  what it names and is not, Patch one sketch only; intersection ends,
  face edges in a hole; ordinary references for every consumer; follow the
  body; redefine or offset removes them, `has no profile`; provenance
  through stored results and save/reopen; `O{...}` only for profile
  boundaries; no usable edge → own regions and a warning; merged or split
  provenance diagnosed; a key without a boundary curve means the region
  the curves bound by themselves, found exactly → kept (sub-bullets).
- Dropped: "Existing `b{E{...}}` names do not change" (history of the
  change that added `b{O{…}}`).
- Automatic boundaries and own curves/areas, keyed as without them, the
  examples, outside own areas, a line or a user projection splits, 3D
  sketch on a face, no preference → kept. A key with an automatic boundary
  inside an own area means that piece, found exactly → kept (worded
  without "the rule before" and the ticket). The face outline without the
  mark counts as the user's (by hand, or saved without the mark) → kept.
  `sketch.set_profile_boundary` curves are own curves → kept, link to the
  renamed *Profile Boundary*.
- XOR composition and examples; the list is a set, `no profiles
  selected` → kept.
- Toggling by the application, split pieces → kept; the `profile` query
  bullet → kept as the query's table row (fields `sketch`, `region`;
  answer `sketch`, `region`, `regions`, `exact`, null; `profile_shape`).
  Added from code: the answer's fields as `core/model-api/src/lib.rs`
  builds them (`Query::Profile`, about line 3037), and the reason the
  application asks it (the comment at the query's definition, about line
  1651).

### Profile references after a sketch change

- Keys of curve ids renamed by an edit; rules 1 to 3 with every example
  (the bar, the 40 x 20 plate, the hole rule, the letters on an arc, drawn
  curves first on a face, the tube's ring, a face edge that bounds no
  region, the piece left out, the features that do so, loft sections and
  Auto Fix; the error messages) → kept.
- Dropped: "(it used to be extruded as a flat bar beside the tube)"
  (history).
- The main region carries the key; the warning's text, notice, places,
  loft section, revert → kept.

### Sketch commands (old `## Sketch commands`, a context heading)

Replaced by `## Projections` with a short introduction (the fields are
`sketch-geometry.md`'s rows; the `projections` records are described
there, link to *Projections stored in a sketch*).

### Clean Up Projections, Clean Up Stale Projections

All bullets kept; only the ticket numbers left out. "two projections that
coincide now" became "coincide at one time"; "changed shape since"
became "changed shape after the projection was made".

### Project Again

- Every bullet kept.
- Following without Project Again: the order of the lists, nearest after
  the bounds are laid over, arcs of one circle coming back as one arc split
  at the same angles → kept. "(the kernel no longer splits a rounded end
  where it did, mitcad#1325)" became "(the kernel does not split such a
  rounded end)"; "an earlier version's" became "one in a file written
  without the field".
- `timeline`'s `project_again`, the application's places, the tests →
  kept.

### The face's outline in a sketch on a face

All four bullets kept (the outline's projection in the undo step,
`projected`, `warnings`, what gets nothing, the preference, the
`automatic` mark and what keeps or drops it, `sketch.redefine_plane`;
each piece counted once, `Layout::aliased`; `sketch.convert_projected`
with `profiles`; `"projected": true` in `regions`). Split into a sub-list
for the mark.

### Projected outlines and their offsets

- Dropped: the introduction "An edge projected again, or a face projected
  after one of its edges, used to add a second curve … Now:" (history);
  replaced by what the joining is for.
- `join_existing` (the same curve not added, warnings, shared ends; linked
  and unlinked joins; arcs' points; no three curves at a point; no record
  when nothing is added; half of 1e-7) → kept.
- Added here from *Project far from the sketch's origin*: a face's outline
  projected again is left out whole with a warning per curve, because the
  curves left out together are weighed together; a twin whose neighbours
  stay keeps its own line. (Its history, "one at a time, every curve
  counted them and the outline came in twice", dropped.)
- Added a line linking *Projected curves as construction geometry* for
  the kind rule (the fact is in that section).
- `sketch.offset`'s same-curve rule and message, the refusals, 0.01 mm,
  the inactive Coincident, the open-chain warning, the corner refusal;
  sweep and pipe paths; Chain Selection → kept.

### Projecting a curved face

- The outline (`Kernel::face_outline`, `face_outline.cpp`) → kept.
- Dropped: "a cylinder seen from the side was its two circles … so one
  long side of the rectangle was missing" (the bug the section fixed).
- Boundary edges without seams off the outline, silhouettes, seams once or
  not at all; cylinders and cones; other curved faces; `"outline": true`
  following; projections without it follow the boundary edges with the
  seam, no warning → kept ("files of earlier versions" became "files
  written without the field"; "as before" dropped).
- "Edges, vertices and section curves (`"section": true`) are unchanged"
  became "have no outline" (what "unchanged" meant: the outline is a
  face's).

### The face's outline as construction geometry

Every fact kept: `project_face_construction`, linked, `automatic`, the
undo step, the `construction` flag, points stay points, following,
profiles from the face's edges, no effect without `project_face`, the
application's Geometry Type, the code and the tests. Dropped: "as
before" twice, "(scripts, imports and older callers are unchanged)"
(history of the new field).

### A holed profile's taper and its resolved taper side by side

Moved verbatim to `manufacturing.md` (above).

### Projections of a part of an edge

Every fact kept (the field and example, the cut per curve type, parts
past the ends, what gives no curve, only edges, not followed onto a
successor edge, no 3D-sketch link; the `.f3d` import's search, corner
closing within 2e-6 mm, regions kept within the tolerance, the circle
through a fixed corner; tests), split into bullets. The successor-edge
rule's ticket number dropped.

### Deleting a projected point a curve uses

- The removal rule → kept ("no longer reference geometry, no longer fixed"
  became "not reference geometry, not fixed"; "as before" dropped).
- Second paragraph: "Such a curve is one drawn from a projected point
  before the application gave a curve drawn there a point of its own:
  since mitcad#3182 …" became the current behaviour (the application gives
  such a curve a point of its own held by a Coincident; removing the
  projected point takes it and the Coincident) and "a curve that uses the
  projected point itself comes from a script or a file that made it so;
  files are not changed on opening".
- Code and tests → kept.

### Portions of sketch curves and profiles assembled across sketches

- Curves cut at their joins, tolerances, portions left out, cut at every
  recompute, closed curves, end-to-end curves read whole ("as before"
  became "read whole") → kept.
- Portions to keep, the error and agents' detail, the example, `at`, the
  check's refusals → kept.
- Boundary Surface's loop → kept; "still fails as before, now in words for
  a person" became "fails in words for a person"; "A loop with a chain of
  edges is read as before" became "is not cut". The link to *A loop
  through several sketches* became a link to `sweeps-surfaces.md` naming
  the section (its anchor changes with that topic's rewrite).
- Profiles of curves: fields, example, the plane, regions, refusals,
  naming, surfaces, `profile_curves` alone, the loft section → kept (as
  bullets).
- Application: "since mitcad#3447" dropped; the two app sections named.
- Code and tests (both test lists, the 3447 one moved from the
  application paragraph to the tests) → kept.

### Reference Faces and Reference Edges; Reference Geometry collections; Reference Geometry: curves picked, a lone body's STEP part; Reference Geometry curves kept through Detach

Merged into `### reference_faces, reference_edges` with `####`
subsections:

- Example: the two old examples merged (the collection example of the
  second section with the `reference_edges` example of the first); the
  first section's two-faces-only example dropped as a duplicate of the
  `faces` source.
- Sources: one body per source with picks and link (a Derive's) → *Sources
  of a reference*; `whole`, `faces` (named `inst<j+1>(<F>:offset(…))`, as
  `offset_surface` at 0), `edges` (`Kernel::edge_copies`) → kept; a
  `reference_edges` source holds edges only → kept.
- What it makes: one body `<F>.b0`, compound, never sewn; a curves-only
  body (`body_kind` `empty`, `free_curve_count`); picks of its solids and
  faces; `rename_body` → *What a reference makes*; `reference_edges`'s
  curve, `feature_curves`, pieces `<F>:curve<n>` → kept.
- Curve names (`<F>:curve(<edge>)`, the instance wrap, the edge name
  example, `curve_edge`, any edge input takes it, stable through edits,
  kept by the kernel, the C++ names) → *Names of a reference's curves*.
- Linked and detached: linked default; detached form for faces (`brep`,
  `faces`, `curves`) and edges (`curves` of fixed curves); sources kept
  for `link_reference`; `curves`' order, `null`, left out, files without
  it; `free_curve_names`, `with_free_curve_names`, the refusal and its
  message; `link_reference` drops the kept shape, curves named as they
  were; the two commands' undo steps and table; `source_link` → *Linked
  and detached references*. "since mitcad#3475" and "as before" dropped.
  Added from code: the refusal messages of both commands.
- Refusals and unreadable sources: all messages kept, merged (the two
  fragments' "no sources" messages settled by the code, below).
- Export: name, formats, alone and with the design; STEP product holding
  `MANIFOLD_SOLID_BREP`, `SHELL_BASED_SURFACE_MODEL`, `GEOMETRIC_CURVE_SET`;
  faces only as surface bodies; the lone body in a component (curves,
  faces only, solids and faces), `body_product`, `is_part`; an ordinary
  lone body makes the component's part; mesh formats refused or left out
  → *Reference Geometry in exported files*. "as a body with curves already
  was" and "written as before" dropped (history); the latter's meaning (the
  rule is for a whole-design export of a component other than the design
  itself) kept.
- Code: the four sections' code lists merged. Tests: every test of the
  four sections kept, grouped by mock kernel and real kernel.

### Project far from the sketch's origin

- The rule (size of the geometry, not distance), the paths it covers, the
  tolerances `SAME`, `MATCH`, Project Again's supports, the allowance,
  `project::tolerance` → kept.
- Dropped: "Before, the tolerance was the relative one of that distance:
  215 km from the origin … it was 21.5 mm, so that …, and lines shorter
  than 0.2 mm were points. Now:" (history). Its cases are kept as what the
  rule gives 215 km from the origin.
- The four bullets → kept.
- The face's outline projected again → moved to *Projected outlines and
  their offsets* (above).
- Dropped: "For geometry around the origin the tolerances stay about what
  they were; for small geometry some way from the origin they are smaller
  than before" (a comparison with the earlier rule).
- Code and tests → kept.

### Assembly projections and Freeze Projection; Assembly projections: vertices, names by geometry, cycles through other designs

Merged into `### Assembly projections and Freeze Projection` (under
`## Geometry of other components`) with two `####` subsections:

- Introduction (Edit in Place, Link to Assembly, explicit update), the
  example → kept; "fixed where it is now" became "at that time"; the three
  update steps spelled out from the commands' text.
- `assembly_projections`, `assembly_projection_sources`: now table rows
  with every field and answer of the old bullets (`check_names` with its
  meaning from the code comment). Added from code: `design` and `base` of
  `assembly_projections` are optional (`lib.rs` about line 2275).
- `update_assembly_projections`, `sketch.freeze_projection`: table rows
  plus the old bullets; every fact kept (follow, `messages`, `kept`, the
  file, `repair` and its undo step and refusal; Freeze's entities fixed,
  answer, undo step, refusal). Added from code: `base` of
  `update_assembly_projections`, Freeze's refusal message.
- `begin_edit_in_place`'s `path`; `sketch.project` with `assembly_link`:
  the record's every field, fixed entities with stable ids, the refusals,
  Reference Others → kept. From the second section: vertices (a fixed
  reference point, moved by the update), sections and chains refused with
  the message → merged in. "(vertices since mitcad#3557)" and "fixed as
  before" dropped.
- Names by geometry → *The assembly's names, found by geometry* (all
  kept). Cycles → *Circular references through other designs* (all kept,
  as a list).
- Convert to Unlinked and Delete, the `sketch` query → kept.
- Code and tests of both sections → merged and kept.

### Sketch profiles of another component; Sketch profiles of other components through copies, moves, saves and replacements

- The first section → `### Sketch profiles of another component` (under
  `## Geometry of other components`): every fact kept; "as before" twice
  and "designs saved before read unchanged" dropped (the rule without
  `link` says it).
- The second → `#### Profile links through copies, moves, saves and
  replacements`: every bullet kept. Dropped: "Before, a Patch, an Emboss,
  a Helix, a Cell Grid, a Loft or a sheet feature with such a link refused
  the move, and an Extrude's link was left at the old path" (fixed bugs).
  The list of features is the first section's (Sheet Face's panel slots
  added to it from the second); "Regions bounded by the face the sketch
  lies on (mitcad#1182)" kept without the number.

### Project far from the origin: the application's matching and the shared paths

→ `#### The application's matching and the Intersection Curve far from
the origin` under *Project far from the sketch's origin*.

- The application's match, the tolerance → kept. Dropped: "It was 1e-6 of
  that distance: 215 mm 215 km from the origin …" and "Near the origin it
  is about what it was …" (history); the case is kept as what the rule
  gives.
- The Intersection Curve's joins by `curves::size_tolerance`,
  `chain_within`, closed and planar → kept. Dropped: "It was
  `curves::tolerance` … the feature failed with "the curve branches""
  (history). The other path features' `curves::join_tolerance` → kept,
  with links to `sketch-3d.md` (by name: its anchor changes with that
  topic's rewrite) and the carried *Sketch curves in loops and chains far
  from the origin*.
- All four tests → kept.

### A saved conversation kept outside the project (both sections)

Moved verbatim to `app-and-agents.md` (above).

### The sketch's component in the profiles query

`component` of each row → kept; the application's active-component rule
and Extrude's Sketch row → kept. Dropped: the GitHub issue's story
("Extrude started without a selection took the newest sketch of the whole
design …") and "Profile references and their links are unchanged".

### Exact profile measures

- Green's theorem, quadrature, pieces, holes, the Ø5 circle's 19.634954
  and the slot's 828.712870, agreement with the arrangement → kept.
  Dropped: "before, a 16-gon's 19.134172, 2.5 % short".
- `point` by winding number → kept. Dropped: "before, the 16 chords lost
  up to 1.9 % of the radius".
- "Unchanged: the sampled loops still decide …" → kept as current fact
  without "unchanged". Dropped: "Region keys, their order, the profile
  faces and the `hash` values are as before" (a statement about the
  change).
- Code and tests → kept.

### Projection Link of projected geometry, and what a projection reused

- Introduction, `unlinked_projections`, example → kept.
- `sketch.set_projection_link`: new table row (fields from the schema and
  the parser; result and undo steps from the old bullet) plus the old
  bullet's behaviour → kept.
- Refusals → kept; added from code the message for geometry linked to an
  assembly's file (`projection_link.rs` about line 131). "of this or an
  earlier version" dropped.
- `keep_source`, `reused`, deleting and converting, Save Component,
  reparenting, copies, the `sketch` query, points handed over → kept;
  "(default false, as before)", "records nothing, as before", "as before"
  dropped.
- Tests → kept.

### A curve touching another tangentially at a shared end

- Dropped: "Follow-up of mitcad#3850" and its link (history), "no longer
  cut a curve" phrasing (now "do not cut"), the account of how the false
  cut happened ("The intersections found a run of points … took it for a
  stretch … carried a straight piece"), kept only as the reason a run of
  points arises; "Where a design's regions had such a false cut, the region
  keys and the split faces' edges change" (a migration note).
- The rule (curvatures, separation, the touch point, ends kept), curves
  truly on each other keep both ends → kept.
- Code ("moved from the sketch, mitcad#4730" dropped) and tests → kept,
  with the End Radius limit of the reported design (a limit that holds).

### Project and Blend Curve take open edges of surface bodies

→ `### Projecting an open edge of a surface body`.

- "Follow-up of … GitHub …" dropped.
- `sketch.project` of an open edge: the example, `free_edges`, the body,
  the shared fields, the refusals, the stored form, following, a lost
  opening, copies, Reorient, a 3D sketch's Convert, `sketch_curve_ends`
  and the Blend Curve feature, `OpeningEdgesRef`'s bare point ("now also"
  dropped) → kept.
- `sketch.blend_curve` from a model edge → `sketch-geometry.md` (above),
  linked.

### A whole sketch text as one profile

- `r{t<n>}`, its meaning each evaluation, ink, counters, QR modules,
  pieces cut by other curves → kept. Dropped: "Before, the letters were
  picked one by one … lost letters it gained …" (history), kept as "A text
  that a parameter or a configuration changes keeps all its letters".
- Every bullet kept; "still … as before; designs saved before keep their
  keys and evaluate as before" became "means that region alone"; Explode
  Text's ticket number dropped.
- Tests → kept.

### Project Sketch Again: a whole sketch projected brought up to date

→ `### Project Sketch Again`. Every fact kept; the command's fields and
result are a table row (from the old bullets and the result paragraph);
"already" dropped; the GitHub number dropped.

### Geometry of other components

- The introduction, the four bullets → kept ("no longer leads" became
  "does not lead … any more"; "fails the sketch as before" became "fails
  the sketch").
- The list of other features that take geometry of other components →
  kept with the ticket numbers dropped; the Isoparametric Curve's link
  goes to `sketch-3d.md` by name (its anchor holds a ticket number that
  topic's rewrite removes). Added: links to `derive`, Reference Geometry
  and profile references, which take links the same way (facts of this
  file).
- Tests → kept.

### derive

Moved under `## Feature definitions` (it was under *Geometry of other
components*). Example, copies, `links`, naming, Paste New and moves, the
`.f3d` import → kept (the link to *Components of other documents* names
the section in `import-export.md`, whose rewrite renames it; "(mitcad#4185)"
dropped). Added from code: the refusals' messages (`derive.rs` about lines
76 to 88) and the code file.

### Autoselect profile groups

Every fact kept; the query has a table row; its example kept; "(mitcad#193)"
dropped.

### Body geometry in a sketch's plane; Out of the plane; Where the plane cuts the bodies; The key of a sketch's body geometry

- Every fact kept; *The key of a sketch's body geometry* moved from a
  `##` of its own to a `###` under *Body geometry in a sketch's plane*.
- Dropped: ticket numbers; "(`cli.plane_geometry_bodies` compares both
  forms with the answers before mitcad#1656)" became "compares both forms";
  "(mitcad#1702, GitHub #254: the Dimension tool hovered and picked edges
  of components Isolate hid)"; "no longer needs" became "does not need any
  more".
- The section bullet about a cancel was split in two bullets.

### Section curves in sketches; Projecting another sketch's curves and points

Every fact kept; ticket numbers dropped; "the app's Intersect" became "the
application's Intersect"; "as in every earlier version, so earlier files
open unchanged" dropped (history); a link to *Project Sketch Again* added.

### The outline set

Every fact kept; ticket and GitHub numbers dropped; "(before, Extrude
started with the face less the disc there, and Cut through the body left
a plug, Intersect a hole)" dropped (history).

### Profile Boundary

Every fact kept; "(mitcad#2051)", "(mitcad#2197)" dropped; "stays as it
was" became "stays as it is"; "on the reported design of GitHub #712
(mitcad#2596)" became "on a reported design".

### Projected curves as construction geometry

Every fact kept; "as before" twice and "(mitcad#741)" dropped (the join
links *Projected outlines and their offsets*).

## Contradictions settled by the code

1. **`reference_faces` / `reference_edges` without sources.** *Reference
   Faces and Reference Edges* gives "no edges selected" for both; *Reference
   Geometry collections* gives `nothing is selected: select bodies, faces or
   edges` for a `reference_faces`. The code: `check_sources`
   (`core/model/src/features/reference_geometry.rs:224-230`) gives the
   latter for a `reference_faces` and `no edges selected` for a
   `reference_edges`. Written so.
2. **What a `reference_faces` source holds.** The first section: a source
   is a body with `faces`; the refusal of "a `reference_edges` source …
   with faces or a whole body". The collections section: `whole`, `faces`,
   `edges` or faces and edges. The code (`ReferenceSource`,
   `reference_geometry.rs:75-92`; `check_sources`, `:248-273`): a faces
   reference takes `whole` alone or faces and/or edges, an edges reference
   edges only and no `whole`. Written so.
3. **`detach_reference` and `link_reference` refusals.** The old text gave
   the cases (another feature, already detached or linked, no result at
   the marker) and the words of two; the code
   (`core/model-commands/src/document/reference_links.rs:25-60` and `:90-115`,
   `:149`) has a message for each. Written with the code's messages.
4. **`sketch.set_projection_link`'s `linked`.** The MCP schema
   (`core/mcp/src/schemas/sketch.rs:1298-1307`) declares it with
   `"default": true` but lists it as required; the parser
   (`core/model-api/src/sketch.rs:1215-1219`, `linked: bool` without a
   default) refuses a command without it. Written: required. (The schema's
   default is misleading; see the report.)
5. **`update_assembly_projections`' fields.** The old text names
   `assembly`, `file`, `sources`, `repair`; the parser
   (`core/model-api/src/components.rs:611-624`) and the schema
   (`core/mcp/src/schemas/assembly.rs:389-400`) also take `base` (the
   design's folder). Written with `base`.
6. **`assembly_projections`' fields.** The example gives `base` and
   `design`; the parser (`core/model-api/src/lib.rs:2275-2282`) makes both
   optional. Written so.
7. **`sketch.freeze_projection`'s refusal.** The old text: "Refused when
   none of them follows a source"; the code
   (`core/sketch/src/assembly_projection.rs:145-176`) also refuses an
   entity that does not exist, with the message `nothing to freeze: none of
   the selected entities follows a source` for the first. Written so.
8. **`derive`'s refusals.** The old text: an empty list and a link for a
   body not listed are refused, a body is listed once; the code
   (`core/model/src/features/derive.rs:76-88`) gives `no bodies selected`,
   `body … is listed more than once`, `body … is linked but not derived`.
   Written with the messages.

## Old headings and their new places

| Old heading | New heading |
|---|---|
| Feature definitions (context) | Feature definitions |
| Profile selections | Profiles > Profile selections |
| Profile references after a sketch change | Profiles > Profile references after a sketch change |
| Sketch commands (context) | Projections |
| Clean Up Projections | Projections > Clean Up Projections |
| Clean Up Stale Projections | Projections > Clean Up Stale Projections |
| Project Again | Projections > Project Again |
| The face's outline in a sketch on a face | Projections > The face's outline in a sketch on a face |
| Projected outlines and their offsets | Projections > Projected outlines and their offsets |
| Projecting a curved face | Projections > Projecting a curved face |
| The face's outline as construction geometry (…) | Projections > The face's outline as construction geometry |
| A holed profile's taper and its resolved taper side by side (…) | `manufacturing.md`, unchanged |
| Projections of a part of an edge (…) | Projections > Projections of a part of an edge |
| Deleting a projected point a curve uses | Projections > Deleting a projected point a curve uses |
| Portions of sketch curves and profiles assembled across sketches (…) | Profiles > Portions of sketch curves and profiles assembled across sketches |
| Reference Faces and Reference Edges (…) | Feature definitions > reference_faces, reference_edges |
| Reference Geometry collections (…) | the same, *Sources of a reference*, *What a reference makes*, *Reference Geometry in exported files* |
| Reference Geometry: curves picked, a lone body's STEP part (…) | the same, *Names of a reference's curves*, *Reference Geometry in exported files* |
| Reference Geometry curves kept through Detach (…) | the same, *Linked and detached references* |
| Project far from the sketch's origin (…) | Projections > Project far from the sketch's origin |
| Assembly projections and Freeze Projection (…) | Geometry of other components > Assembly projections and Freeze Projection |
| Sketch profiles of another component (…) | Geometry of other components > Sketch profiles of another component |
| Project far from the origin: the application's matching and the shared paths (…) | … > Project far from the sketch's origin > The application's matching and the Intersection Curve far from the origin |
| Assembly projections: vertices, names by geometry, cycles through other designs (…) | … > Assembly projections and Freeze Projection, *The assembly's names, found by geometry*, *Circular references through other designs* |
| A saved conversation kept outside the project (…), and its MitCad Cloud section | `app-and-agents.md`, unchanged |
| Sketch profiles of other components through copies, moves, saves and replacements (…) | … > Sketch profiles of another component > Profile links through copies, moves, saves and replacements |
| The sketch's component in the profiles query (…) | Profiles > The sketch's component in the profiles query |
| Exact profile measures (…) | Profiles > Exact profile measures |
| Projection Link of projected geometry, and what a projection reused (…) | Projections > the same, without the number |
| A curve touching another tangentially at a shared end (…) | Profiles > the same, without the number |
| Project and Blend Curve take open edges of surface bodies (…) | Projections > Projecting an open edge of a surface body |
| A whole sketch text as one profile (…) | Profiles > A whole sketch text as one profile |
| Project Sketch Again: a whole sketch projected brought up to date (…) | Projections > Project Sketch Again |
| Geometry of other components | Geometry of other components |
| derive | Feature definitions > derive |
| Autoselect profile groups | Profiles > Autoselect profile groups |
| Body geometry in a sketch's plane | Body geometry in a sketch's plane |
| Out of the plane | Body geometry in a sketch's plane > Out of the plane |
| Where the plane cuts the bodies (…) | Body geometry in a sketch's plane > Where the plane cuts the bodies |
| Section curves in sketches | Projections > Section curves in sketches |
| Projecting another sketch's curves and points | Projections > Projecting another sketch's curves and points |
| The key of a sketch's body geometry (…) | Body geometry in a sketch's plane > The key of a sketch's body geometry |
| The outline set (…) | Profiles > The outline set |
| Profile Boundary (…) | Profiles > Profile Boundary |
| Projected curves as construction geometry (…) | Projections > Projected curves as construction geometry |

`anchors.tsv` gives each renamed heading's new anchor; every link to a
renamed heading (`core.md`, `dress-ups.md`, `sketch-geometry.md` with the
carried mitcad#5295 text, `app/COMMANDS.md`, `docs/architecture.md`,
`docs/user-guide.md`) follows it.
