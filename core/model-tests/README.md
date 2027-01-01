# The model's tests through the JSON api

The tests that drive the MitCad model through its JSON api
(`command`, `preview`, `query`) live here, in small crates by area
(mitcad#777). They sit above `mitcad-model` and `mitcad-model-api`, so
that a test added to one area recompiles only that area's crate, not the
model, the api or the other tests. Each crate is a library whose only
content is its tests (`#![cfg(test)]`); its ctest is `core.model.<area>`.
A test that changes the state of the process (My Library's folder) is a
group of its own in the crate's `tests/<group>/main.rs`
(`api/tests/my_library`), run in a process of its own.

| Crate folder | ctest | What it tests |
|---|---|---|
| `api` | `core.model.api` | Commands and queries in general: the document query, the browser, named views and DXF insert, small UI gaps and metric defaults, failed features, inserting at a timeline position, autoselected profiles, faces and edges, text parameters, parameter limits, the result caches and store, cancelling recomputes, preview placement, tables, the rolled-back features evaluated beside the document (mitcad#1267) |
| `appearance` | `core.model.appearance` | Appearances, texture maps, render settings, mesh export, typed properties, materials |
| `analysis` | `core.model.analysis` | Section analyses, Measure, plane geometry, measurement objects and annotations, image references and decals, also in `model_render`'s pictures (mitcad#7204) |
| `sketch` | `core.model.sketch` | The general sketch: entities, constraints and dimensions, the sketch's axes and plane, inactive constraints, one solve per edit |
| `sketch-offset` | `core.model.sketch-offset` | Sketch offsets: tangent corners, vanishing curves, several outlines, open chains, offsets freed from their source, round corners, points on derived offsets (mitcad#2867) |
| `sketch-edit` | `core.model.sketch-edit` | Editing sketches: copy and paste, selections dragged, Sketch Scale, Mirror, Trim, Move/Copy, Extend to Meet, placed dimension values that move and turn (mitcad#2867) |
| `sketch-constraints` | `core.model.sketch-constraints` | Sketch constraints and dimensions: Symmetry, automatic constraints and Auto Constrain, tangent and perpendicular cases, conflicts and refusals in words, Show Unconstrained, driven dimensions, geometry tied to projections (mitcad#2867) |
| `sketch-curves` | `core.model.sketch-curves` | Sketch curves: splines, their points and tangent handles, rounded rectangles and Sketch Fillet, the line tool's arcs, Blend Curve, conics, Equation Curve (mitcad#2867) |
| `sketch-patterns` | `core.model.sketch-patterns` | Sketch patterns bound to their originals, offsets of ellipses and splines, text profiles, the patterns' directions, freed and emptied patterns (mitcad#2867) |
| `sketch-points` | `core.model.sketch-points` | Sketch points: point inputs and ids, creation order and work steps, the loop a double-click selects, coordinates as expressions, Insert Points (mitcad#2867) |
| `sketch-text` | `core.model.sketch-text` | Sketch texts and QR codes, SVG drawings, texts moved, Explode Text, sketches on curved faces (mitcad#2867) |
| `sketch-refs` | `core.model.sketch-refs` | Regular polygons, equal spacing, driven references, dimension names, projections and their offsets, Convert to Unlinked Sketch Geometry, assembly constraints, section curves, selected profile areas |
| `features-profile` | `core.model.features-profile` | Profile features (extrude options, revolve, hole, thread), extents up to a point, Extrude To Next |
| `features-extrude` | `core.model.features-extrude` | Extrude scopes, extrudes from faces, the scopes of automatic and inserted cuts (mitcad#2867), profile offsets of Extrude and Revolve (mitcad#3211) |
| `features-sweep` | `core.model.features-sweep` | Sweeps, lofts, pipes, coils, ribs and webs, thin walls along splines (mitcad#2867) |
| `features-curves` | `core.model.features-curves` | The curve tools: Intersection Curve, Helix Curve, Isoparametric Curve (mitcad#2867), Blend Curve (mitcad#3116), Silhouette Curve (mitcad#7003) |
| `features-holes` | `core.model.features-holes` | Holes (clearance holes by screw size, press-fit holes, print shapes, nut pockets and inserts, print bridging) and threads (fit, Auto Fix, mirrored taps and threads) (mitcad#2867) |
| `features-solid` | `core.model.features-solid` | Patterns, mirrors, combine, moves, alignments, scales and primitives, dressups' picked edges, Dogbone, thread ends |
| `features-patterns` | `core.model.features-patterns` | Renamed references, automatic operations and Auto Fix, patterns about two axes, of a pattern's element and of identical copies, mirrors that rebuild, runs of cuts (mitcad#2867) |
| `features-construction` | `core.model.features-construction` | Construction geometry, Coordinate System, Cone, Point to Point along an axis (mitcad#2867) |
| `features-flex` | `core.model.features-flex` | Flex items, gravity, a Flex item let hang (mitcad#2867) |
| `features-surface` | `core.model.features-surface` | Surface modelling, Boundary Surface's guides, Midsurface, Panelize, Fill Cavity, Press Pull, Split Body keeping pieces, Cell Grid (mitcad#2867) |
| `parts` | `core.model.parts` | Place At, plastic part features, printable bearings, pulleys, gears, seats, point patterns |
| `sheet` | `core.model.sheet` | Sheet metal |
| `assembly` | `core.model.assembly` | Components and occurrences, reparenting, Move Features into a Component, body transfer, the design policy |
| `joints` | `core.model.joints` | Joints, the joint solver, motion studies, motion links, mount frames |
| `links` | `core.model.links` | Geometry of other components in sketches, sketch profiles of other components (mitcad#3553), component libraries |
| `drawing` | `core.model.drawing` | Drawings: the sheet, stored drawings, templates and revisions, tables, the .dwg export |
| `drawing-views` | `core.model.drawing-views` | Drawing views: features, following the model, picks, annotations on views |
| `print` | `core.model.print` | Slicers' print settings files, purge volumes, printed fits, the print library and profiles, Print Analysis, the print bed face, Infill Zones (and the ignored `3mf.corpus` test) |
| `files` | `core.model.files` | The design file: its summary and preview, unknown fields, hostile sizes, occurrence placements, the design packed for a report, recovered work, import notes, stopped imports |
| `files-exchange` | `core.model.files-exchange` | Import and export, colours of faces and bodies in STEP, IGES and 3MF files, 3MF files as mesh bodies (mitcad#2867) |
| `files-formats` | `core.model.files-formats` | glTF and .serp files, animated USDZ and its explode views, URDF (mitcad#2867) |
| `files-designs` | `core.model.files-designs` | Design comparison and tables in it, Reorient Design, a sketch's points in its DXF, the reporters' designs (mitcad#2867) |
| `build-frames` | `core.model.build-frames` | BUILD: frames, placement, closing, sides and ends, junctions |
| `build-timber` | `core.model.build-timber` | BUILD: timber, wall bearings and splices, fasteners, profiled boards, the cut list, bound lengths, library sources; single functions of all of BUILD's planning (`planning_tests/`) |
| `imports` | `core.model.imports` | The imports' tests that need the api (mitcad#831): the `.ipt` reader's test designs replayed by the import, the IFC import's property set levels, the `.solidcraft` import's contact sets, motion studies and motion links |
| `cam` | `core.model.cam` | CAM (mitcad#1013): setups, operations, machines and tool libraries, toolpaths from faces, profiles and points, out-of-date marks, G-code in millimetres and inches, the design file's `cam` section, the machine library's files |
| `lightest` | `core.fea.lightest.*` | The search for the lightest shape and print (mitcad#6645) against closed solutions: it solves studies through the model, so it is not among the solver's own tests (`core/fea`), and it needs no api |
| `support` | — | Not tests: the api's commands compiled once for the mock kernel and shared by every crate here (`api.rs`, mitcad#2867) and by the unit tests of `core/model-api`, `core/vcs` and `core/import` (mitcad#3741), BUILD's test library of synthetic parts, shared by the BUILD crates, and a library of valves with a joint (`valves.rs`, mitcad#7319) |
| `support-queries` | — | Not tests: the api's queries compiled once for the mock kernel, below `support`, which links them (its commands reach them) and re-exports `query` (mitcad#3741) |
| `support-import` | — | Not tests: the design import's replay compiled once for the mock kernel, shared by `imports` and the unit tests of `core/import` (mitcad#3741) |

## Where a new test goes

- Through the api: into the crate of its area; a file of its own is a
  `mod` line in the crate's `lib.rs`. Keep a crate at a few thousand
  lines: an area that grows past that splits into two crates by topic,
  each file whole into one of them, so that the test names stay
  (`<file>::<test>`). rustc compiles a crate mostly on one core, and the
  Rust test build waits for its largest crate (mitcad#2867,
  [docs/development.md](../../docs/development.md)).
- A new area: a new folder here with a `Cargo.toml` like its neighbours'
  (with `mitcad-model-tests-support` among its dev-dependencies and
  `use mitcad_model_tests_support as _;` in its `lib.rs`, so that it links
  the api compiled for the mock kernel there instead of compiling it
  again), a member in `core/Cargo.toml` and a
  `mitcad_cargo_test(core.model.<area> mitcad-model-tests-<area>)` line in
  `core/CMakeLists.txt`.
- A test that opens a file outside `core/` (`CARGO_MANIFEST_DIR`): the path
  after `READS` in that line, or a check skips the test when only that file
  changed (mitcad#6474).
- No kernel of a test's own: a new `impl Kernel for` in a test crate is
  not allowed, as the whole api (and for the import the replay) would be
  compiled once more for that kernel (mitcad#6630). Extend the mock kernel
  (`core/model-testkit`) with a setting that is off by default, so that no
  other test's result changes: volumes and areas of the bounding boxes
  (`measures`), the geometry of extruded rectangles and circles
  (`prism_geometry`), the import's measures by history with their hooks
  (`replays`). The light check `test-kernels` refuses another kernel; the
  few it lists make no document.
- Helpers that the tests of two crates share go into `support`, not
  copied.
- A test that changes the process's state (an environment variable, the
  working folder, My library by `set_user_library`): not into a crate's
  `src`, whose tests run in one process, but into a group of its own,
  `tests/<group>/main.rs` with its files as modules (`print`'s
  `my_library`), whose tests get a process each
  ([docs/development.md](../../docs/development.md), "Adding a Rust test").
- Without the api (a module's own logic): beside the code in
  `core/model` (`core.model`); the drawing layout's beside its code in
  `core/model-drawing` (`core.model_drawing`); the CAM commands' beside
  their code in `core/model-cam` (`core.model_cam`); the sketch's beside its
  code in `core/sketch` (`core.sketch`).
- BUILD: through the api into `build-frames` or `build-timber`; BUILD's
  planning itself lives in `core/model-build`, which has no test binary
  (import `mitcad_model_build::prelude::*` for `part_info`,
  `build_junctions` and the other BUILD methods). A test of one of its
  functions without a document: into `build-timber/src/planning_tests/`,
  piping's and mounts' too, in the file of the function's module; what is
  private there comes from `mitcad_model_build::internal`.
- An import's test: beside the import (its crate under `core/import-*`,
  `core/ipt`) when it checks what the import made through the model's
  own types (the report, `Document`'s features, parameters, bodies and
  properties), so that the import's tests need neither the api nor, for a
  reader that does not depend on the model, the model; into `imports`
  when it needs the api's commands or queries (mitcad#831). An import
  crate keeps `mitcad-model-api` out of its `[dev-dependencies]`: a
  change in the api then rebuilds `imports` alone, not each import's
  tests. (`core/import` and `core/vcs` keep it: the replay runs the api's
  commands its callers pass in, and the version history's tests make
  their designs with the api's commands.)
- Unit tests of a crate below or beside these that make documents of the
  mock kernel (`core/model-api`, `core/vcs`, `core/import`) take the
  same shared instances (mitcad#3741): `mitcad-model-tests-support` (and
  `mitcad-model-tests-support-import` for the replay) among their
  `[dev-dependencies]` and a `use … as _;` in the test module. A crate
  compiled as a test is a crate of its own, so this shares only what lies
  in the crates below it: the api's tests still compile the api, the
  import's tests the import's own functions above the replay, but none of
  them the model (and the api, the replay) for the mock kernel again. A
  dev-dependency on a crate that depends on the tested crate is allowed by
  cargo; the tests use the tested crate's own items as before. The
  model's own unit tests (`core.model`) cannot share anything this way:
  they compile the model's types themselves. Their build is kept small
  by the `test` profile instead (`core/Cargo.toml`): the model without
  debug information (mitcad#3741) and without optimisation (mitcad#3754),
  which also applies to the model's library in this folder's test builds;
  the generic document code these crates run is compiled here, at their
  own opt-level.
- What is compiled once for the mock kernel goes into a chain of small
  crates rather than one: `support-queries` (the api's queries), then
  `support` (the commands, which reach the queries and link them from
  there), then `support-import` (the replay). Each depends on the one
  before it and names it, so that it compiles only what is new; a new
  shared instance goes into a crate of its own in that chain when it is
  large, so that no single crate needs much memory to compile.
- A crate without tests of its own sets `test = false` in its `[lib]`
  and has no ctest, so that a change in the model does not build and
  link an empty test binary for it (mitcad#831); its first test removes
  that line and adds its `mitcad_cargo_test` line. (Not
  `core/model-build`: its tests go into the crates here, as above.)

The tests name the model as `mitcad_model::…`, the drawing crate as
`mitcad_model_drawing::…` and the api as `mitcad_model_api::…`
(import `DocumentApi` or `mitcad_model_api::prelude::*` for `command`,
`preview` and `query`; `mitcad_model_drawing::DrawingCache` for the
document's projection cache). Shared fixtures: the mock kernel
(`mitcad_model::testing`, the crate `core/model-testkit`) and `mitcad_model::test_support` (the block
document, feature definitions, face and edge names, `allow_attachments`),
both under the model's `testing` feature; model items that only tests use
are public there and hidden from the docs.
