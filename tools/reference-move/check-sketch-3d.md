<!-- SPDX-License-Identifier: MIT -->
# Completeness check: sketch-3d

The rewrite of `core/model-api/src/reference/sketch-3d.md` (mitcad#5383)
against the old fragments, as `move.py` placed them (`origin/dev` at
5b63532da6). For each old fragment: every fact is in the new text, or it is
listed below as dropped (history, a ticket or report number, or a mention
of how things were before).

## The names this topic owns

`owners.tsv` gives the topic 43 names. Each has one main entry: a command's
or query's one table row (no other table of the reference has a row for
it), a feature type's `###` heading under `## Feature definitions`.

| Name | Old fragments (this file unless named) | New main entry |
|---|---|---|
| `spatial_sketch` (feature; no `TYPE` constant, so not in `owners.tsv`) | "3D sketches: `spatial_sketch` and `sketch3d`" | `### spatial_sketch` with its `####` subsections |
| `intersection_curve` | "Intersection Curve", "Curve tools" (faces and bodies), "Curves on faces, offset curves and plane sections" (plane sections), "Projected Curve" | `### intersection_curve` with "Two sketches' curves", "Projected Curve: sketch curves projected onto faces", "Faces and bodies that meet", "A plane's section" |
| `helix_curve` | "Curve tools"; sweeps-surfaces "Surface extrusions of a 3D sketch's reference curves" (example only) | `### helix_curve` |
| `equation_curve` | "3D Equation Curve", "A self-crossing 3D Equation Curve …", "A 3D Equation Curve through a Move …"; sketch-geometry "Equation curves in a sketch" names `sketch.equation_curve` only (a false match of `owners.tsv`) | `### equation_curve` with its two subsections |
| `curve_on_face` | "Curves on faces, …", "Curve on Face: held ends", "… ends at other components' curves", "… held ends in the preview", "… across several faces", "… over several faces through copies, …" | `### curve_on_face` with four subsections (the preview is in "Curve on Face's held ends") |
| `offset_curve` | "Curves on faces, offset curves and plane sections" | `### offset_curve` |
| `composite_curve` | "Composite Curve" | `### composite_curve` |
| `curve_through_points` | "Curve Through Points" | `### curve_through_points` |
| `isoparametric_curve` | "Isoparametric Curve" | `### isoparametric_curve` |
| `feature_curves` (query) | prose in "Intersection Curve" (Drawn), "Drawn curves follow their shape", "Isoparametric Curve", the curve features' sections; sketch-geometry "Blend Curve between sketch curve ends", sketch-projections "Reference Faces and Reference Edges", solid-features "Coordinate System to Coordinate System; moved feature curves", "Weld" | a new row under `### feature_curves` (it had no row): what it lists from `Document::feature_curves`, `polylines`, curves moved without a copy left out |
| `sketch3d` (query) | the query row of "3D sketches", prose in "3D relations", "Linked references", "Points on faces", "Pipe and Sweep along 3D sketch curves" (chains, routes), "Plane-bound shapes", "Profile regions", "Turning … back into 2D", "Curves … that grow walls", "Mirror and patterns"; construction-measure "Curvature comb" (an item form), import-export ".solidcraft import" (a mapping) | the row under `### sketch3d`, with `failure`, `chains` and `route` below it |
| `sketch3d.create`, `add_point`, `add_line`, `add_arc`, `add_circle`, `add_spline` | rows of "3D sketches"; core "Point coordinates as expressions in 3D sketches", core "A face sketch keeps its place when the face tilts" (`create`), construction-measure "Construction points offset from a face …" (`add_point` sources); "Linked references", "Points on faces", "Shapes and lines on a rotated plane" (prose) | rows of "Drawing in a 3D sketch" |
| `add_ellipse`, `add_rectangle`, `add_polygon`, `add_text` | rows of "Plane-bound shapes"; sketch-geometry "QR code module size …", "Text on a path across the curve" (`add_text`) | rows of "Drawing in a 3D sketch" |
| `add_constraint`, `add_dimension`, `set_dimension`, `set_driven`, `set_construction`, `fix`, `release_from_plane`, `release_plane` | rows of "3D sketches"; "3D relations and dimensions"; sketch-constraints "Constraints and dimensions on control polygon segments"; core "Values" (`set_dimension`); sketch-geometry "Make Driven and Make Driving …" (`set_driven`) | rows of "Relations and dimensions of 3D sketches" |
| `attach`, `include`, `replace_reference`, `detach` | rows of "Linked references" and "Points on faces" (`attach` and `replace_reference` had two rows each), the `detach` row of "3D sketches" | one row each under "Linked references of 3D sketches" |
| `remove`, `drag`, `fillet` | rows of "3D sketches" and "Fillet of 3D sketches"; core "Scripts" (`drag`'s `preview`) | rows of "Editing 3D sketches" |
| `mirror`, `rectangular_pattern`, `circular_pattern`, `edit_pattern` | "Mirror and patterns in a 3D sketch", "A 3D sketch's patterns: …" | rows of "Mirrors and patterns in a 3D sketch" |
| `paste` | "Copy and paste of 3D sketch geometry"; sketch-geometry "Copy and paste of sketch geometry" | the row of "Copy and paste of 3D sketch geometry" |
| `convert` | "Turning a planar sketch into a 3D sketch", "Convert to 3D Sketch with dimensions from a midpoint"; sketch-constraints "Symmetry about a center …", "… control polygon segments" | the row of "Turning a planar sketch into a 3D sketch" |
| `convert_to_2d` | "Turning a 3D sketch back into 2D"; the same sketch-constraints sections | the row of "Turning a 3D sketch back into 2D" |

Prose that only mentions a name in passing in another topic (core
"Scripts", core "Values", import-export ".solidcraft import", construction-measure
"Curvature comb", sketch-geometry "Blend Curve …", sketch-projections
"Reference Faces and Reference Edges", solid-features "Weld" and "moved
feature curves") describes that topic's own feature; it stays, and its
facts about this topic's names are in the entries above.

## Per old fragment

### 3D sketches: `spatial_sketch` and `sketch3d`

| Old fact | Where now |
|---|---|
| What a 3D sketch holds; its own commands and query; planar commands refuse it and back; code paths; architecture pointer | `### spatial_sketch` intro |
| Loops in the sketch plane bound regions | "Profile regions of a 3D sketch" |
| Frame and values; `position`, frame in the query | "Support, frame and values of a 3D sketch" |
| Ids and their two numberings | same section (patterns' `k` ids added from the 4707 fragment) |
| Results of a command, point inputs | "3D sketch commands" intro bullets |
| One edit, one undo step; refusal in words, detail with ids, `[placed: …]` | "3D sketch commands" intro |
| The query's `failure` fields | `### sketch3d`, `failure` bullet |
| Refused input list; redundant relations kept with a warning | "3D sketch commands" intro |
| The command table (16 rows) | rows split by family: "Drawing", "Relations and dimensions", "Linked references" (`detach`), "Editing" (`remove`, `drag`); each kept whole, undo step names added from the code (`core/model-api/src/sketch3d.rs`, `edit(…, "Add Line", …)` and the others) |
| The query row | `### sketch3d` row (fields added from the code, below) |
| Timeline and browser | "A 3D sketch in the timeline and the browser" |
| The definition example and its fields | `### spatial_sketch` example, "Curves, relations and dimensions of a 3D sketch" |
| Parameters, history and files | "Parameters, history and files of a 3D sketch" |
| Drawing tools of the app, its tests | "The application's drawing tools" |
| Editing in the app, its tests | "Editing in the application" |
| Copy and paste, paths, conversion pointers | the sections they point to |
| Tests | "Editing in the application", last paragraph |
| Dropped | "(mitcad#1522)", "(mitcad#1644)", "(mitcad#1912)", "(mitcad#1526)", "(mitcad#1550)", "(mitcad#1661)", "(mitcad#1524)", "(mitcad#1525)", "(mitcad#1527)", "(mitcad#1834)"; "the file format's version stays (a new feature type adds no field to the file), a planar sketch is read and written as before" (history of the type's introduction) |

### 3D relations and dimensions

| Old fact | Where now |
|---|---|
| The relation table, `plane` forms, planes followed, link cycle | "3D relations and dimensions" |
| Dimensions `angle`, `spline_length`, `tangent_magnitude` | the `add_dimension` row; spline length measuring in "3D relations and dimensions" |
| Driven dimensions used by driving ones | "Driven dimensions of a 3D sketch" |
| Errors in words, whole texts per relation | "3D relations and dimensions" |
| Tests | same |
| Dropped | "(mitcad#1661)", "(mitcad#231)", "(mitcad#1327)", "(mitcad#5100)" |

### Linked references of 3D sketches

| Old fact | Where now |
|---|---|
| Records: attachment, reference curve | "Linked references of 3D sketches" intro |
| Sources list | "Sources of linked references" (the face and `{"datum"}` sources added from "Points on faces" and construction-measure) |
| Timeline order, link cycle, other components, renamed names, lost source | "Sources of linked references", last paragraph |
| Modes | "Modes" paragraph |
| The three command rows | the `attach`, `include`, `replace_reference` rows (merged with "Points on faces"' rows) |
| Which commands take sources; Detach; a record goes with its last user | paragraph after the table, the `detach` row |
| The query's `references` | "In the query" |
| 3D sketch points and curves as sources of others | paragraph before the tests |
| Tests | same |
| Dropped | "(mitcad#1543)", "(mitcad#100)", "(mitcad#1549)", "(mitcad#1550, \"Every curve input\" below)" became a link |

### Points on faces of 3D sketches

| Old fact | Where now |
|---|---|
| On Face relation, one freedom | "Points on faces of 3D sketches" |
| Source form | "Sources of linked references" |
| Closed forms and projection rounds | "Points on faces …" |
| Redundancy, conflict, following, lost face | "Points on faces …"; the lost face in "Sources …" |
| The two rows | merged into the `attach` and `replace_reference` rows |
| Commands that put a point on a face; Detach; the query | paragraph after the linked references table, the `detach` row, "In the query" |
| Tests | "Points on faces …" |
| Dropped | "(mitcad#1549)" |

### Pipe and Sweep along 3D sketch curves

All bullets are in "3D sketch curves as paths" (Pieces, Closed paths,
Joints and order, Direction, Associativity and failures, Every other curve
input, Planar paths in a conversion) except: the query's chains and routes
(`### sketch3d`, `chains` and `route`), the browser and timeline ("A 3D
sketch in the timeline and the browser"). The typed path table is kept.
Tests are kept. Dropped: "(mitcad#1523)", "(mitcad#1550)", "(mitcad#1527)",
"(mitcad#1644)", "(mitcad#177)", "(mitcad#7)", "(mitcad#1544)".

### Fillet of 3D sketches

Row in "Editing 3D sketches"; the paragraphs in "Fillet of 3D sketches",
unchanged but for "now bent" → "bent". Dropped: "(mitcad#1548)".

### Plane-bound shapes; Shapes and lines on a rotated plane

The four rows in "Drawing in a 3D sketch" (with `plane` taking a rotated
frame, from the rotated-plane section); the store rules in "Shapes on a
frame plane"; the rotated plane in "Shapes and lines on a rotated plane"
with its table. Dropped: "(mitcad#1550)", "(mitcad#1661)".

### Turning a planar sketch into a 3D sketch

| Old fact | Where now |
|---|---|
| The command, undo, back to 2D, refused for a 3D sketch | intro |
| The row and the Result paragraph | merged into one row (the result fields, `planar` from the code, `sketch3d.rs` `value["planar"]`) |
| What is kept; the mapping table | kept; the spline row takes the own-tangent rule (sketch-geometry, the fit point spline section); the symmetry about a point from sketch-constraints |
| On Sketch Plane; Release from Plane; the query's flags | paragraph after the table |
| Linked projections; Consumers; Profiles; Kept in the plane | the same paragraphs (Profiles joined to Consumers) |
| Refused | "Refused" (the segment and midpoint refusals from sketch-constraints and the midpoint section; see the contradictions for the driven reference) |
| Example, app, tests | kept |
| Dropped | "(mitcad#1544)", "(mitcad#1550)", "(mitcad#4587)", "(mitcad#4724)" |

### Convert to 3D Sketch with dimensions from a midpoint

All bullets in "Dimensions from a midpoint in a conversion". Dropped:
"Follow-up of mitcad#4587", "which it used to refuse", "as before
(mitcad#3356)" (said as a present refusal), "sketches without them convert
as before".

### Profile regions of 3D sketches

"Profile regions of a 3D sketch". The pointer `commands.md "A 3D sketch's
loop in a plane of its own"` became the next section. Dropped:
"(mitcad#1550)", "(mitcad#4223)".

### Turning a 3D sketch back into 2D

All in "Turning a 3D sketch back into 2D"; added from sketch-constraints:
`segment_align` back as horizontal or vertical, the Z alignment and the
others left out; from the 4707 fragment: the 3D sketch's own patterns
leave unbound copies; from "Shapes and lines on a rotated plane": the
named refusals; from construction-measure: a construction point source
becomes its projection. Dropped: "(mitcad#1550)", "(mitcad#1644)".

### Curves of 3D sketches that grow walls and surfaces

"Curves of a 3D sketch that grow walls and surfaces", the refusals and the
app as bullets. Dropped: "(mitcad#1550)".

### Copy and paste of 3D sketch geometry

All in "Copy and paste of 3D sketch geometry"; the planar paste leaving out
segment relations added from sketch-constraints. Dropped: "(mitcad#1661)",
"(mitcad#1327)", "(mitcad#1543)".

### Mirror and patterns in a 3D sketch; A 3D sketch's patterns (…)

| Old fact | Where now |
|---|---|
| What they are, the example, the four rows, the references | "Mirrors and patterns in a 3D sketch" |
| Copies, Bindings | the same bullets |
| Arc copies ending at one point (5038) | "Arc copies" bullet (the arc copy's two rows from "Bindings" joined to it) |
| Deleting; deleted copies (5038) | "Deleting" bullet; the `edit_pattern` row says a deleted copy stays out |
| The query | "The query" (`redundant` added from the code, `sketch3d.rs` `value["redundant"]` of a pattern) |
| Reorient Design (5038) | "Reorient Design" bullet, whole |
| Copying features (5038) | "Copying features" |
| Convert to 2D | "Convert to 2D" ("no longer bound" → "not bound") |
| Definition, code, tests (both) | the closing paragraph |
| Dropped | "(mitcad#4707)", "(mitcad#5038)", "The follow-up of mitcad#4707", "which now takes 3D sketches too", "Before, a 3D sketch on an origin plane stayed where it was …", "(before, its copies came back at the next `edit_pattern`)", "Before, it had two rows across the first radius …", "older files have none" (as "left out when there are none") |

### Intersection Curve

| Old fact | Where now |
|---|---|
| The feature, its example, `first` and `second` | `### intersection_curve` intro and "Two sketches' curves" |
| Pieces from the kernel, joined, named | intro and "Two sketches' curves" |
| Follows both sketches | intro ("It follows its inputs") |
| No body, light bulb, not stored | "Curve features" |
| Refusals | intro (shared ones) and "Two sketches' curves" (parallel planes, no crossing); the full message of the one-sketch refusal added from the code (`intersection_curve.rs`) |
| As a path; measured along its length | intro and "Measured along its length" |
| Ribs and webs; in another component; projected into a sketch | the intro bullets |
| Drawn; Previewed | "Curve features" and `### feature_curves` |
| Tests | intro's tests |
| Dropped | "(mitcad#1405)", "(mitcad#1417)", "(mitcad#1496)", "(mitcad#3181)", "Since mitcad#1777", "where chords were some 2e-8 of the length off" (how it was before) |

### Projected Curve: sketch curves projected onto faces

All in "Projected Curve: sketch curves projected onto faces"; the name rule
in `### intersection_curve`'s "The name" bullet, the full messages of the
two refusals added from the code (`intersection_curve.rs`). Dropped:
"GitHub mitcad/Mitcad#1669", "before, that pair was refused", "Two
sketches' curves, two sets of faces and bodies, and a plane with faces or
bodies are taken as before, and saved designs read as they were" (the
modes table says what each pair is).

### Curve tools: Helix Curve, Intersection Curve of faces and bodies, Surface Helix

Helix Curve → `### helix_curve` (the fixed axis's form added from the
sweeps-surfaces example); Intersection Curve of faces and bodies → "Faces
and bodies that meet" (the full refusal message from the code); Surface
Helix → "Surface Helix" under `### helix_curve`, whole (a `helix`
fragment, owned by sweeps-surfaces; see "Left for the topics' branches").
Tests kept. Dropped: "GitHub mitcad/Mitcad#305", "(mitcad#1777)",
"(mitcad#1797)".

### Drawn curves follow their shape

"Drawn curves follow their shape" (for every curve feature, as the code
does). Dropped: "(mitcad#3181)", "Before, every piece other than a line
was cut in 64 steps …".

### 3D Equation Curve; A self-crossing …; A 3D Equation Curve through a Move …

`### equation_curve` and its two subsections, all facts; the pointer to
the sketch equation curve became a file link. Dropped: "GitHub
mitcad/Mitcad#1087", "(mitcad#2237, mitcad#2264)", "and its sweep failed"
(said as the reason: a Pipe's frame is not defined there), "since
mitcad#3579", "Follows the refusal …", "(mitcad#1497)", "since
mitcad#3590" (a file pointer to the Pipe's near pass), "piped once the
curve no longer crosses" → "does not cross".

### Path features far from the origin

"Path features far from the origin". Dropped: "Follows the Intersection
Curve's joining by size (mitcad#3555)", "where they joined within 1e-6 of
the largest coordinate (`curves::tolerance`): 215 mm 215 km from the
origin, where the ends of each 10 mm line became one point and the feature
failed …, and a U whose ends lie 10 mm apart counted as a closed path"
(the old rule; the present one keeps "each 10 mm line keeps its two ends
apart" there), "Within 10 m of the origin ends join at least as they did"
(as the present rule: within 1e-6 of their largest coordinate),
"(mitcad#741)".

### Curves on faces, offset curves and plane sections

Intro → "Curve features" (shared facts) and each entry; `curve_on_face` →
`### curve_on_face` (its `links` merged with the held ends' links, see the
contradictions); `offset_curve` → `### offset_curve`; plane sections → "A
plane's section"; code and tests split between the three. Dropped:
"GitHub mitcad/Mitcad#1166", "(the second round of mitcad#3532)" twice,
"(mitcad#2554)", "(mitcad#224)".

### Composite Curve; Curve Through Points; Isoparametric Curve

Whole, in `### composite_curve`, `### curve_through_points` and
`### isoparametric_curve`; the shared curve facts point to "Curve
features". Dropped: "GitHub mitcad/Mitcad#1327", "#1353", "(mitcad#3563)"
(a link), "(mitcad#3579)", "(mitcad#3904)", "(mitcad#2554)",
"(mitcad#2571)".

### Curve on Face: held ends; ends at other components' curves; held ends in the preview; across several faces; over several faces through copies …

Whole, in "Curve on Face's held ends" (the preview as its "In the preview"
paragraph), "Curve on Face's ends at other components' curves", "Curve on
Face across several faces" and "Curve on Face carried through copies,
moves, saves and replacements". Dropped: "GitHub mitcad/Mitcad#1380",
"#1515", "#1526", "(every file of before) reads and writes as it did" (as
"left out when free/empty"), "(new, …)", "as before" (several), "A curve
on one face is carried exactly as before", the ticket numbers.

### A 3D sketch's loop in a plane of its own

Whole. Dropped: "(mitcad#4223)", "as before" in the refusal.

## Fragments of other topics' files

| Fragment | Taken in | Left there |
|---|---|---|
| core "Point coordinates as expressions in 3D sketches" (3D part) | "Coordinates written as expressions", whole | yes, see below |
| core "A face sketch keeps its place …", the 3D sketch bullet | "Support, frame and values of a 3D sketch" | yes, see below |
| construction-measure "Construction points offset …", the 3D sketch source | "Sources of linked references" (`{"datum"}`), the tests | yes, see below |
| sketch-constraints "… control polygon segments" (3D relations, conversions, paste) | the `add_constraint` and `add_dimension` rows (names, file link), the conversions, the paste | yes: the segment relations are that topic's |
| sketch-constraints "Symmetry about a center …" (`convert`, `convert_to_2d`) | the conversions' mapping rows | yes: one bullet of that topic's section |
| sketch-geometry "QR code …", "Text on a path …" (`add_text`) | the `add_text` row, the drawing tools' Text Height | yes |
| sketch-geometry "Make Driven and Make Driving …" | the `set_driven` row (step names from the code) | yes |
| sketch-geometry "Copy and paste of sketch geometry" (3D bullet) | "Copy and paste of 3D sketch geometry" | yes: a pointer |
| solid-features "moved feature curves", "Weld" (`feature_curves`) | the `feature_curves` row | yes: their features' facts |
| sweeps-surfaces "Surface extrusions of a 3D sketch's reference curves" (`helix_curve` example) | the fixed axis form in `### helix_curve` | yes |

## Contradictions decided by the code

1. **Which features a 3D sketch's `{"feature": "F5"}` source takes.**
   "Linked references of 3D sketches": "an Intersection Curve's curve";
   sweeps-surfaces "Surface extrusions of a 3D sketch's reference curves":
   a reference curve of a `helix_curve`. The code takes any feature that
   makes a curve (`core/model/src/features/spatial_sketch.rs:505-512`,
   `SpatialSource::Curve` checked with `makes_curve`). Written: "the curve
   of a feature that makes one".
2. **An Intersection Curve of sketch curves and faces or bodies.** "Curve
   tools" (faces and bodies): refused (`one input is sketch curves and the
   other faces or bodies`); "Projected Curve": a Projected Curve. The code
   takes it as a projection (`core/model/src/features/intersection_curve.rs:386-398`,
   refusing only a plane as the faces). Written: the modes table.
3. **What `feature_curves` lists.** "Intersection Curve" (Drawn): the
   Intersection Curves' curves; the other fragments: each curve feature's.
   The code lists every feature with `makes_curve` before the marker that
   evaluated, without curves a Move moved without a copy
   (`core/model/src/document/datums.rs:71-84`, `FeatureDef::makes_curve` at
   `core/model/src/features/mod.rs:922`). Written: the `feature_curves`
   row (the doc comments of `datums.rs` and `feature_curves.rs` still say
   Intersection Curves; code comments are not this ticket's).
4. **Which bodies a Curve on Face links.** "Curves on faces, …": "only the
   face's body may be linked"; "Curve on Face: ends at other components'
   curves": also the bodies of the edges or vertex an end meets. The code
   refuses only a body that is neither (`core/model/src/features/curve_on_face.rs:565-572`).
   Written: the `links` bullet of `### curve_on_face`.
5. **Which path a feature's `{"feature": "F5"}` names.** "Intersection
   Curve": "must be an Intersection Curve before the feature, in the same
   component"; the curve features' sections: any curve feature. The code
   takes any `makes_curve` feature (`PathRef::FeatureCurve`'s check,
   `core/model/src/features/geom_ref.rs:1176-1187`; its refusal text still
   names only intersection and helix curves).
   Written: "Curve features", the path bullet (the details are core.md
   "Paths").
6. **Attaching a point that already has links.** "Linked references": "A
   point attached already is refused (Detach first)"; "Points on faces": "A
   point attached to a source point is refused" for a face. The code
   refuses any `attach` of a point with an attachment, whatever the new
   source, and an attachment to a source point of a point on a reference
   curve or a face; the same face or curve twice is refused
   (`core/sketch/src/spatial_edit.rs:659-712`). Written: the `attach` row.
7. **Driven dimensions in a conversion.** "Turning a planar sketch into a
   3D sketch": refused when something uses a driven dimension's reference,
   "a 3D sketch's driven dimensions have none"; "3D relations and
   dimensions": every 3D driven dimension has a reference parameter. The
   code keeps the reference in the conversion
   (`core/sketch/src/spatial_convert.rs:882`) but the model still refuses
   the conversion while a feature or parameter uses one
   (`core/model/src/document/sketch_conversion.rs:358-391`). Written: the
   refusal without the stale reason (mitcad#5389 asks whether the refusal
   is still wanted). mitcad#5389 dropped the refusal
   (`sketch_conversion.rs`: a driven dimension's reference that a feature
   or a parameter uses is no obstacle); the "Refused" paragraph says the
   reference and its uses are kept (checked again for mitcad#5390).
8. **The query's `texts`.** The query row: "a converted sketch's"; "Plane-bound
   shapes": every text with `id`, `plane`, `outline`. The code lists every
   text of the definition (`core/model-api/src/sketch3d.rs:2575-2611`).
   Written: the `sketch3d` row.
9. **The query's fields.** The row lacked `patterns`, `regions`, `flat`,
   `off_plane`, `off_plane_messages` and `planar`, which other fragments
   name. The code gives them, each only when it applies
   (`core/model-api/src/sketch3d.rs:2541-2656`). Written: the `sketch3d`
   row, with when each is present.

## Anchors renamed

`tools/reference-move/anchors.tsv` maps the old headings to the new
anchors. Links in `dev`'s other topic files are rewritten (core.md,
sketch-geometry.md, sketch-projections.md, sweeps-surfaces.md). Topic
branches not yet in `dev` still link the old anchors and need the same
rewrite at their merge:

| Old anchor in `sketch-3d.md` | New anchor |
|---|---|
| `intersection-curve-mitcad1405` | `intersection_curve` |
| `pipe-and-sweep-along-3d-sketch-curves-mitcad1523` | `3d-sketch-curves-as-paths` |
| `path-features-far-from-the-origin-mitcad3563` | `path-features-far-from-the-origin` |
| `copy-and-paste-of-3d-sketch-geometry-mitcad1661` | `copy-and-paste-of-3d-sketch-geometry` |
| `a-3d-equation-curve-through-a-move-or-a-projection-and-a-pipe-wider-than-its-near-pass-mitcad3579` | `an-equation-curve-through-a-move-or-a-projection-and-a-pipes-near-pass` |
| `curve-tools-helix-curve-intersection-curve-of-faces-and-bodies-surface-helix-mitcad1777` | `helix_curve` (`surface-helix` for the Surface Helix) |
| `isoparametric-curve-mitcad2522` | `isoparametric_curve` |

## Left for the topics' branches

Edits in files another topic branch rewrites now would conflict with it,
so these fragments stay until that branch is in `dev` (the ready follow-up
mitcad#5389 lists them):

- core.md "Point coordinates as expressions in 3D sketches" (the 3D part)
  and the 3D sketch bullet of "A face sketch keeps its place when the face
  tilts": both whole in this file; core.md's could become a link to
  "Coordinates written as expressions" and "Support, frame and values of a
  3D sketch" (core's branch moves those sections).
- construction-measure.md's 3D sketch source paragraph in "Construction
  points offset from a face and at coordinates": in "Sources of linked
  references" (that topic's branch moves the section).
- "Surface Helix" (a `helix` fragment) and the Reorient Design bullet of
  "Mirrors and patterns in a 3D sketch" (a `reorient_design` fragment) are
  kept whole here: `dev` has them nowhere else. The sweeps-surfaces and
  solid-features branches move them into their own entries; once those
  are in `dev`, "Surface Helix" goes (its link in sweeps-surfaces.md goes
  to that topic's own section) and the Reorient bullet becomes a link.

mitcad#5390 did them, with the topic branches together: core.md's 3D part
of "Point coordinates as expressions in 3D sketches" and the 3D sketch
bullet of "A face sketch keeps its place when the face tilts" are links to
"Coordinates written as expressions" and "Support, frame and values of a 3D
sketch" (both said nothing those two do not); construction-measure.md's
paragraph is a link to "Sources of linked references" (its conversion
sentence stays there, with its link); "Surface Helix" is gone (`### helix_curve`
links to sweeps-surfaces.md "Surface helices", and its manifest row went
with it); the Reorient Design bullet is a link to solid-features.md "What
Reorient Design rewrites", which says how a 3D sketch and its mirrors' and
patterns' references turn. The conversion's "Refused" paragraph and the
`feature_curves` row already said what the code does (contradictions 3
and 7).
