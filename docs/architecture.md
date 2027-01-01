# MitCad architecture

Three layers: a Rust model that knows the document, timeline and features
but no geometry; a thin C++ facade over Open CASCADE Technology (OCCT)
that does the geometry; and a Qt application that talks to the model with
JSON commands.

Sketch drawing tools attach their live value editors to dimension
previews built from temporary geometry. The overlay uses the placed
dimension renderer for their extension lines, arrows and sectors; typed
values continue to reach the model through the existing sketch commands.

The shared Qt viewer keeps Perspective with Orthographic Faces
orthographic throughout 2D sketch editing. It saves the opening camera
before applying the sketch rule and restores the direction-based rule for
the model and 3D sketch editor. Projection switches preserve the height
at the camera target.

The chat's Rust protocol adapter classifies account failures separately
from failed model tools. The application keeps a known account failure
until an explicit sign-in check and a bounded, context-free probe succeed;
the probe cannot use the document's tools or replace its conversation.

## Layers

| Part | Language | Responsibility |
|---|---|---|
| `core/model` (`mitcad-model`) | Rust | Document, timeline, features, parameters and expressions, units, sketches, topological naming, cached recompute, undo, design file, design comparison. No OCCT. Its `testing` feature gives other crates' tests the mock kernel (`testing`, the crate `mitcad-model-testkit`) and the shared fixtures (`test_support`). |
| `core/solver` (`mitcad-solver`) | Rust | 2D constraint solver, the spatial point/line solver of 3D sketches and the joint solver of assemblies behind a narrow API ([README](../core/solver/README.md)). |
| `core/vec3` (`mitcad-vec3`) | Rust | The `[f64; 3]` helpers (`add`, `sub`, `dot`, `cross`, `norm`, the unit-vector variants) that the model, the solver and the readers share, and the same for `[f64; 2]` in its `vec2` module; no dependencies, no vector type. |
| `core/reading` (`mitcad-reading`) | Rust | The steps and the stop of a long read of a file: the readers' loops call `step` or `tick`, which counts progress and ends a read that was asked to stop by unwinding to where it was started; no dependencies. The `.f3d` import watches its reading with it (`core/import/docs/f3d-performance.md`, *The reading of a large package*). |
| `core/f3d` (`mitcad-f3d`) | Rust | The `.f3d` reader's facade: re-exports the crates below under their old paths (`mitcad_f3d::design::ir`, `mitcad_f3d::asm`, ...), reads a document's body blobs, and has the test references, `mitcad-f3d-inspect` and the corpus tests. |
| `core/dump` (`mitcad-dump`) | Rust | The design dump IR of [SCHEMA.md](../core/import/SCHEMA.md) as Rust types, with the items' file states; written by the `.f3d` and `.ipt` readers, replayed by the import ([README](../core/dump/README.md)). |
| `core/asm` (`mitcad-asm`) | Rust | The ASM B-rep data of `.f3d` body blobs, `.ipt` B-rep records and `.dwg` solids (binary and text form, the history), a neutral B-rep model in millimetres with checks, and the conversion to it ([README](../core/asm/README.md)). |
| `core/f3d-names` (`mitcad-f3d-names`) | Rust | The names that faces and bodies of `.f3d` body blobs carry, and the faces, edges and vertices of a history state that feature inputs name by them ([README](../core/f3d-names/README.md)). |
| `core/f3d-file` (`mitcad-f3d-file`) | Rust | The document inside an `.f3d` file's zip container (segments, body blobs, `.f3z` packages), its display meshes and its appearance asset packages ([README](../core/f3d-file/README.md)). |
| `core/f3d-design` (`mitcad-f3d-design`) | Rust | The design segment of `.f3d` files (timeline, parameters, sketches, features, components) built into the dump IR from the decoded streams, with the feature inputs found in the bodies' ASM history; re-exports `mitcad-f3d-decode`'s modules under their old paths ([README](../core/f3d-design/README.md)). |
| `core/f3d-decode` (`mitcad-f3d-decode`) | Rust | The streams, object records, sketches, recipes and stored curves of the `.f3d` design segment decoded, below the feature building of `mitcad-f3d-design` (mitcad#779; [README](../core/f3d-decode/README.md)). |
| `core/expr` (`mitcad-expr`) | Rust | Parameter expressions with units: lexer, parser, evaluation, formatting, units and dimensions, parameter limits, the parameter table and the `.f3d` expression checks ([README](../core/expr/README.md)). No dependencies; the model re-exports it as `mitcad_model::expr`. |
| `core/print-keys` (`mitcad-print-keys`) | Rust | The print settings' key map: MitCad's printer, process and filament keys with their types, units, form places and, per slicer dialect, the slicer's key and value conversion ([README](../core/print-keys/README.md)). Re-exported as `mitcad_model::print_keys`. |
| `core/model-api` (`mitcad-model-api`) | Rust | The JSON command, query and preview API of a document, with its reference [reference/README.md](../core/model-api/src/reference/README.md) ([README](../core/model-api/README.md)). Above the model (mitcad#777): the document's api methods are extension traits (`DocumentApi`, `prelude`). |
| `core/model-commands` (`mitcad-model-commands`) | Rust | The document's commands that nothing in the model calls (mitcad#6410): CSV of parameters, tables and configuration rows, Auto Fix and fitted threads, dependencies, sketch blocks and symbols, projections, Trace Image, point cloud tools and terrain, slicer presets and material import, occurrence folders and order, Discard History, Convert to Features, copies of a design file, URDF ([README](../core/model-commands/README.md)). Above the model, below the api, so that a change in one does not compile the model again: the document's methods are extension traits (`prelude`). What it reads of the model's insides is under `mitcad_model::internal::for_model_commands`. A new command that needs no private part of the document is written here. |
| `core/model-build` (`mitcad-model-build`) | Rust | The BUILD tab's planning: placing and editing parts, connectors, panels, timber members, joinery, spacing sets, frames, fasteners, the junctions and the cut list ([README](../core/model-build/README.md)). Above the model, below the api (mitcad#777); what the design file keeps of BUILD stays in `mitcad_model::build` and is re-exported. The document's BUILD methods are extension traits (`prelude`). |
| `core/model-cam` (`mitcad-model-cam`) | Rust | CAM on a document: the commands for machines, tools, setups and operations, hole finding, turning, the playback, the stock, nests, fixtures, the setup sheet and the programs posted, over the toolpaths of `mitcad-cam` ([README](../core/model-cam/README.md)). Above the model, below the api (mitcad#6409), so that a change in a CAM command does not compile the model; what the design file keeps of CAM (`CamState`) stays in `mitcad_model::cam` and is re-exported. The document's CAM methods are extension traits (`prelude`). |
| `core/model-diff` (`mitcad-model-diff`) | Rust | Comparison of two designs or versions in the model's terms, for the version history ([README](../core/model-diff/README.md)). Above the model (mitcad#777); used by `vcs` and `ffi`. |
| `core/model-tests/<area>` (`mitcad-model-tests-<area>`) | Rust | The model's tests through the JSON api, a small crate per area (sketch, features, parts, assembly, joints, drawing, print, BUILD, the imports' tests that need the api, ...; ctest `core.model.<area>`), so that a new test recompiles only its own crate ([README](../core/model-tests/README.md)); `support` holds the api compiled once for the mock kernel, shared by them all (mitcad#2867) and by the unit tests of `model-api`, `vcs` and `import`, with its queries one crate lower in `support-queries` and the design import's replay for the mock kernel above it in `support-import` (mitcad#3741), and BUILD's test library. |
| `core/model-base` (`mitcad-model-base`) | Rust | Below the model's core (mitcad#777): the `Kernel` trait with the data it takes and gives (exchange options and meshes, drawing views, sheet metal charts, named segments), and the base data that needs nothing of the core: ids, topological names, profiles, datums, transforms, sweep and surface specifications, parameters, properties, configurations, appearances, render settings, the recompute monitor, fingerprints, hashes ([README](../core/model-base/README.md)). The model re-exports every module at its old path (`mitcad_model::kernel`, `mitcad_model::topo`, ...). |
| `core/model-leaves` (`mitcad-model-leaves`) | Rust | The model's lowest layer, between `mitcad-model-base` and the model's core (mitcad#6408): the mesh tools, point cloud files and tools, materials with their data sets and files, print profiles, print and thread libraries, print analysis, stored tables and parameter tables, the tables and tooth profiles of gears, belts, shafts, threads, holes and bearings, sheet metal's bead, punch and allowance tables and the curvature comb ([README](../core/model-leaves/README.md)). What belongs here: calculations, tables and stored types that know no document, no feature list and no `GeomRef`; a command on the document, a feature's evaluation or anything that takes a `DocState` stays in the model. It does not depend on `mitcad-sketch` (plane curves come from `mitcad-geom2d`), so that the two compile side by side. The model re-exports every module at its old path (`mitcad_model::mesh_tools`, `mitcad_model::material`, ...). |
| `core/model-testkit` (`mitcad-model-testkit`) | Rust | The mock geometry kernel of the model's tests (`MockKernel`, `MockShape`) on `mitcad-model-base` alone, so that an edit in it rebuilds only test binaries ([README](../core/model-testkit/README.md)). The model's own tests use it as a dev-dependency; its `testing` feature re-exports it as `mitcad_model::testing`. |
| `core/model-drawing` (`mitcad-model-drawing`) | Rust | The drawing layout and writers above the model (mitcad#777): sheets laid out with their views, dimensions, annotations, hole tables, bills of materials, frame and title block from a sheet template, written as PDF, SVG, DXF and DWG; the built-in templates and the template libraries; the projection cache (`DrawingCache`, in the document's side cache). What a design file keeps of a drawing stays in the model (`core/model/src/drawing`: `def.rs`, `annotate_def.rs`, `tables_def.rs`, `template_def.rs`), which this crate re-exports under the same paths ([README](../core/model-drawing/README.md)). |
| `core/sketch` (`mitcad-sketch`) | Rust | The general sketch below the model's core (mitcad#780): 2D geometry, entities, constraints and dimensions, the solve, profile regions, projections, offsets, patterns, equal spacing, texts, fonts, QR codes, SVG and DXF drawings, the sketch edits (`SketchEdit`) and the sketch feature's definition (`def.rs`: `SketchDef`, `SketchOutput`), on `mitcad-model-base`, `mitcad-expr`, `mitcad-solver`, `mitcad-dxf` and `mitcad-geom2d` ([README](../core/sketch/README.md)). The model re-exports it as `mitcad_model::sketch` and the definition as `mitcad_model::features::sketch`, where the feature's references, checks against the timeline and evaluation stay. |
| `core/geom2d` (`mitcad-geom2d`) | Rust | The plain 2D geometry below the sketch (mitcad#4730): `Curve2` and `Nurbs` with evaluation, closest points, bounds and pieces, intersections, conics, where two lines or arcs extended meet, offsets of chains of curves, the circle that rounds a corner and polygons cut into triangles (the IFC and `.dwg` readers' too, mitcad#6466); no sketch ids, constraints or solving, no OCCT, on `mitcad-vec3` and `mitcad-model-base` only ([README](../core/geom2d/README.md)). The sketch re-exports its modules under their old paths (`mitcad_sketch::geometry`, `intersect`, `conic`, `offset`); the coming 2D drafting builds on it too. |
| `core/drafting` (`mitcad-drafting`) | Rust | The 2D drafting of the Drawing workspace (mitcad#4729), pure 2D on `mitcad-geom2d`, no OCCT: the entity store of a drafting space in copy-on-write chunks with a content token each and a spatial index per chunk on `rstar`, with the pick, window, crossing and view queries (mitcad#4732; the store adapted from CADCraft, `third_party/cadcraft`); DXF's entity types and groups with what each takes on the plane, the layer, line type, text style, dimension style and block tables, a drawing of a model space and paper spaces, and its saved form: a manifest in the design and the entities in chunk files `.mitcad/drafting/<aa>/<sha256>.json` named by their content, a save writing only the chunks edited (mitcad#4733); the command state machine every drafting command runs through, with the command line's typed coordinates, options, Back, Cancel and Repeat, a finished command one undo step (mitcad#4735); a DXF reader into a drawing that keeps block references and polylines' widths, on `mitcad-dxf`'s tokenizer (mitcad#4736); an entity's properties resolved by layer and by block, the layer states and tools, and a selection's properties and geometry for the Properties palette (mitcad#4743); optional geometric and dimensional constraints solved group by group through `mitcad-solver` and kept through edits, their expressions read with `mitcad-expr` (mitcad#4753); a sketch's curves as a drafting clip and a clip as a DXF drawing for the sketch's own DXF import, the only way between a sketch and a drawing (mitcad#4754); Insert's block of a DXF, DWG or MitCad file copied into a drawing merged by name, a design's drawings read through the model's reader as the crate reads no design file (mitcad#5810); Sketch Mode's Dimension, an annotational dimensional constraint made by the sketch's picks (mitcad#5926); a PDF underlay's page made into entities (mitcad#8119); the Symbol Library's symbols, a block with an id, a version and search words, their placing, update, search and pictures, and the MitCad set as text files (mitcad#6225) ([README](../core/drafting/README.md)). |
| `core/import` (`mitcad-import`) | Rust | Replays `.f3d` dumps (also those `core/ipt` makes of `.ipt` parts) as MitCad commands, checked against the file's stored results ([README](../core/import/README.md)): the replay's core (`mitcad-import-replay`) with its families (`mitcad-import-joints`, `mitcad-import-sheet`, `mitcad-import-primitives`, `mitcad-import-appearances`) put together, and the replay's tests (mitcad#785); `.solidcraft` designs through `mitcad-import-solidcraft`. Above `core/model`, not the api (mitcad#778): it asks the model for sheet states, joint frames and constraint rows directly, and runs the JSON commands a cut and paste needs through `Options::commands`, which `core/ffi` fills with the api's `command` (`mitcad_import::Commands`). |
| `core/import-base` (`mitcad-import-base`) | Rust | What the imports share: the import's `Progress` (one per process, for the watchdog, the memory guard and the kernel's cancel check), vector helpers, the bodies of one replay, planar faces, the candidate core, the notes' texts, the sketch helpers ([README](../core/import-base/README.md)). No reader. |
| `core/import-ifc` (`mitcad-import-ifc`) | Rust | The IFC import: the building model as components, features and bodies ([README](../core/import-ifc/README.md)). |
| `core/import-rvt` (`mitcad-import-rvt`) | Rust | The `.rvt` import: building elements as features and bodies, one component per level, with the IFC import's builder ([README](../core/import-rvt/README.md)). |
| `core/import-fcstd` (`mitcad-import-fcstd`) | Rust | The FreeCAD import: structure, stored bodies, sketches, history and parameters, checked against FreeCAD's per-feature shapes ([README](../core/import-fcstd/README.md)). |
| `core/import-solidcraft` (`mitcad-import-solidcraft`) | Rust | The `.solidcraft` import: designs with their history built again as MitCad features, with an importer of its own (mitcad#785; `mitcad-import` re-exports it as `solidcraft`) ([README](../core/import-solidcraft/README.md)). |
| `core/import-replay` (`mitcad-import-replay`) | Rust | The core of the `.f3d` dump replay: `Importer`'s state, the timeline walk, references, the history check, fallbacks and the report (mitcad#785; `mitcad-import` re-exports its public paths). Reaches the families above it through its `Families` trait ([README](../core/import-replay/README.md)). |
| `core/import-joints` (`mitcad-import-joints`) | Rust | The replay's joints family above its core: joints, joint origins, captured positions, ground items and assembly relationships, as extension traits on the core's `Importer` (mitcad#785; [README](../core/import-joints/README.md)). |
| `core/import-sheet` (`mitcad-import-sheet`) | Rust | The replay's sheet-metal family above its core: sheet items as native sheet features, roundings and chamfers as sheet corners (mitcad#785; [README](../core/import-sheet/README.md)). |
| `core/import-primitives` (`mitcad-import-primitives`) | Rust | The replay's primitives family above its core: boxes, cylinders, spheres, tori and coils placed on a plane (mitcad#785; [README](../core/import-primitives/README.md)). |
| `core/import-appearances` (`mitcad-import-appearances`) | Rust | The replay's appearances family above its core: the file's appearances and physical materials on the replay's bodies, faces and occurrences, as an extension trait on the core's `Importer`; the report's types stay in the core (mitcad#791; [README](../core/import-appearances/README.md)). |
| `core/freecad` (`mitcad-freecad`) | Rust | `.FCStd` reader: typed objects and properties, placements, links, sketches, spreadsheets, expressions. No geometry. |
| `core/zip` (`mitcad-zip`) | Rust | Zip container for `.f3d` and `.FCStd` (stored, deflate, zstd; a writer, whose deflated entries can also come in pieces, mitcad#5116). An entry inflates to at most 256 MiB unless the caller opts in to up to 4 GiB (body blobs, `.f3z` documents, large meshes, design streams of `.f3d` files, mitcad#5136), and never to more than 1032 bytes per compressed byte (mitcad#923). |
| `core/ipt` (`mitcad-ipt`) | Rust | `.ipt` part files: compound file container (MS-CFB), property sets (MS-OLEPS), the segment database, the B-rep record converted by `core/asm`, the meshes of mesh features, the definitions segment (parameters, sketches, features) and the bodies' and faces' appearances (the `Protein` package, read by `core/f3d-file`, mitcad#1367) as the import's dump IR, and `.iam` assemblies (referenced files, occurrences, placements; [README](../core/ipt/README.md)). No geometry. |
| `core/ifc` (`mitcad-ifc`) | Rust | IFC files (IFC2X3, IFC4, IFC4X3; `.ifczip`): an own ISO 10303-21 reader, units, the spatial structure, products and their placements, relationships, styles, and the shapes' representation items decoded (profiles, swept solids, booleans, breps, face sets, mapped items; [README](../core/ifc/README.md)). No geometry. |
| `core/solidcraft` (`mitcad-solidcraft`) | Rust | `.solidcraft` designs: the JSON document or its container, upgraded from any file format to one by SolidCraft's own steps (`third_party/solidcraft`), typed sketches and feature kinds, expressions in MitCad's language. No geometry. |
| `core/dxf` | Rust | DXF read and write, and a structure check of written R2000 text against the DXF reference (`check_r2000`, mitcad#2315). |
| `core/dwg` (`mitcad-dwg`) | Rust | `.dwg` drawings, R13 to R2018: the containers and their compression, header variables, classes, the object map, objects, the data storage; the 3D content (B-rep records parsed by `core/asm`, meshes, blocks and inserts) and the plan of components; the writer of 2D drawings in R2000 for the drawing export (mitcad#728), and of 2D drafting drawings from their DXF groups in R2000 to R2018 (mitcad#4877) ([README](../core/dwg/README.md)). No geometry. |
| `core/3dm` (`mitcad-3dm`) | Rust | `.3dm` models, format versions 5 to 8 (mitcad#1715): the chunks, the settings (units, tolerance), layers, block definitions and the object table with attributes; B-reps, extrusions, NURBS, plane, revolution and sum surfaces, the curve classes, meshes and block instances, SubD objects' control nets (as Form cages, mitcad#1757); their conversion to the neutral B-rep model of `core/asm` in millimetres; a writer of sample models for the tests ([README](../core/3dm/README.md)). No geometry. |
| `core/3mf` (`mitcad-3mf`) | Rust | 3MF writer (one object of parts), a checking reader, and the reader of the 3MF import (mitcad#2156: slicer projects whose meshes are in other model parts, open meshes kept with a warning). The writer compresses the model part as it writes it (mitcad#5116: thousands of bodies never held as text) and refuses meshes beyond its 4 GB, and a file the memory cannot hold, in words. The model imports triangle colours as face appearances on a single mesh body per part. The slicers' per-triangle painting (mitcad#4406, `paint`): support and colour states written and read as the triangles' attributes. |
| `core/gltf` (`mitcad-gltf`) | Rust | glTF 2.0 reader (mitcad#1826): the binary and JSON forms with their buffers and images embedded or beside them, the node tree, triangles with the texture coordinates of their images (mitcad#1862), metallic-roughness materials and their images, confined external resource paths, and in words what the import does not take; the model makes the mesh bodies and components (`exchange/gltf_import.rs`). MitCad's own glTF files come from the application's web page writer (`app/web/WebGlb`) ([README](../core/gltf/README.md)). No geometry. |
| `core/serp` (`mitcad-serp`) | Rust | `.serp` files, format versions 1 to 9 (mitcad#1870): the bare JSON scene or its zip, units, layers with their paths and colours, objects with their B-rep data (OCCT's binary format, read by the kernel's `import_brep`) or meshes, blocks, and the kinds the import leaves out, counted; a newer version refused in words. The model makes the bodies, folders and block components (`exchange/serp_import.rs`) ([README](../core/serp/README.md)). No geometry. |
| `core/xt` (`mitcad-xt`) | Rust | XT data in its neutral binary form (mitcad#2929) and its text form (mitcad#5979): the schemas (the base schema and the differences files embed), the nodes, and the conversion of bodies to the neutral B-rep model of `core/asm` with their colours, an assembly transmit's parts, instances and names ([README](../core/xt/README.md)). No geometry. |
| `core/par` (`mitcad-par`) | Rust | `.par` and `.psm` components and `.asm` assemblies (mitcad#6766): the kind and release of the compound file, the streams that hold the present bodies (read by `core/xt`) with their names, colours and visibility, the object store with an assembly's references, placements and links ([README](../core/par/README.md)). No geometry. |
| `core/sldprt` (`mitcad-sldprt`) | Rust | `.sldprt` parts and `.sldasm` assemblies (mitcad#2929): the compound-file and record containers, configurations and the XT bodies each keeps (read by `core/xt`), the assembly's instance tree with its placements ([README](../core/sldprt/README.md)). No geometry. |
| `core/import-sldprt` (`mitcad-import-sldprt`) | Rust | The `.sldasm` import's mates as joints of the model (mitcad#2930), on any kernel of the model: the bridges' import runs it on OCCT, its unit tests run without one (`core.import-sldprt`, mitcad#4444). |
| `core/pcb` (`mitcad-pcb`) | Rust | Printed circuit boards from `.kicad_pcb` files (mitcad#2648): the S-expressions, the board's outline joined into loops and areas, its thickness, the holes a choice drills, the footprints with their placements (the bottom side turned over), properties, 3D models and courtyards, each outer side's copper, silkscreen and solder mask artwork with their texts, knockout texts and text boxes laid out from a font's outlines as the board program lays them out (mitcad#2847, mitcad#3141, mitcad#3192), the footprints that are only artwork, the fonts the file embeds (Zstandard, `ruzstd`), the project file's text variables put in, and where a 3D model's path leads; the model builds the linked board's design from it (`document/board_design.rs`, `board_link.rs`) ([README](../core/pcb/README.md)). No geometry. |
| `core/usdz` (`mitcad-usdz`) | Rust | USDZ writer: the binary USD layer (crate format 0.8.0, LZ4 and USD's integer coding written here, no USD library) of a scene of meshes, `Xform`s and `UsdPreviewSurface` materials, packed with its textures 64-byte aligned; time-sampled transforms of an animated scene (mitcad#1597); a checking reader for tests (mitcad#123). |
| `core/vcs` (`mitcad-vcs`) | Rust | Version history of projects in git (gitoxide, only here); remotes through the system's git; component libraries in git repositories ([libraries.md](libraries.md)), a library of one's own edited for the Library Manager and a Community library's version kept as a clone (mitcad#2776), and a library's index of what the lists read from its designs (`library/index.rs`, mitcad#6102). |
| `core/cloud` (`mitcad-cloud`) | Rust | MitCad Cloud projects (mitcad#1957): the REST client of the MitCad Cloud service (blocking reqwest with rustls, as `core/vcs`), written against a copy of the service's OpenAPI document; OAuth sign-in with PKCE and a loopback redirect; working copies with their upload queue; edit locks, rights and the live events' WebSocket (tungstenite frames over rustls); feedback reports (mitcad#1961); the installed app as an identity (mitcad-cloud#36: an Ed25519 key of this computer signing the service's challenges, `ring`); the community's gallery and forks (mitcad#2335) and Insert from Community's cache of Community parts (mitcad#2360); the Community library's tree, catalogue, versions sent for review and fetched into the library cache (mitcad#2776); the spaces with their plan and storage, and moving, renaming, deleting and making projects private (mitcad#2336); the app's version and platform on every request (`X-MitCad-App`, mitcad#2354); JSON commands for the app; an in-process stand-in for the service for tests (`fake`). |
| `core/update` (`mitcad-update`) | Rust | Release manifest, signatures, version selection; the trial versions' manifest and what a channel offers (mitcad#5973); the `mitcad-release` tool. No network ([updates.md](updates.md)). |
| `core/appinfo` (`mitcad-appinfo`) | Rust | The running MitCad's version and stored name for every crate that writes either, a trial package's identity file (mitcad#5973, [updates.md](updates.md#trial-versions)), and the list of unfinished features that only `--experimental` shows (mitcad#7998, [experimental.md](experimental.md)). |
| `core/mcp` (`mitcad-mcp`) | Rust | MCP lifecycle, JSON-RPC envelopes, tool schemas, the command-reference resource and `model_reference`, the reference in sections (mitcad#714); the guides for agents (`core/mcp/guide/`, Agent Skills layout, behind `model_reference {"guide": …}` and `mitcad://guide/<id>`, mitcad#1508); headless stdio and live application profiles. No geometry dependency; its tests read the model API's permitted names ([mcp.md](mcp.md)). |
| `core/preview` (`mitcad-preview`) | Rust | Preview images without a GPU or a display (mitcad#1486): `model_render`'s arguments, its camera (shared by every quality), a software rasterizer over the bodies' display meshes (with a section's caps and highlighted edges, mitcad#1487, and the overlay of an analysis' triangles over them, mitcad#1488), the image references and decals on their planes and faces (mitcad#7204, `raster/images.rs`) and a PNG writer, and the display normals of mesh bodies that keep their sharp edges, which the application's view takes through `core/ffi/src/mesh_shading.rs` (mitcad#2795, `shading.rs`) and its own pictures face by face (mitcad#2852), and the lines that outline a mesh (mitcad#6849, `mesh_outline.rs`, through the same bridge); deterministic on one platform. The live server draws the same pictures through `Document::mcp_render`. The model builds the scene (`core/model/src/preview.rs`) ([mcp.md](mcp.md), Preview images); its line art as SVG (mitcad#1736, `format: "svg"`) is a drawing view's projection along the camera (`core/model/src/preview/lines.rs`). |
| `core/cam` (`mitcad-cam`) | Rust | CAM for CNC milling (mitcad#1013, [cam.md](cam.md)): tools and the tool library, planar outlines of lines and arcs, toolpaths, the 2.5-axis operations (facing, contour with the tool radius compensation, offset pocketing with islands, drilling), the machine model with its keep-out zones and tool changers and the check of a program against it, including same-tool rapids between operations (mitcad#2701), and the post-processors (one `PostProcessor` trait; grbl, grblHAL, RepRapFirmware, MillenniumOS, Mach3, Mach4, LinuxCNC, Makera Carvera and Carvera Air, Estlcam, Haas pre-NGC, MASSO G3, RichAuto DSP, the TwoTrees TTC6050, Centroid CNC12); turning on a 2-axis lathe in `turning/` (mitcad#1869: the lathe, turning tools, the revolved profile, facing, roughing, finishing, grooving, parting off, threading, the Fanuc turning dialect with G71/G70/G76 and the LinuxCNC one longhand (mitcad#2425), the program check, the turned section's simulation; live tools on the C axis in `turning/live.rs`, mitcad#2067: milling and drilling on the face and the diameter, polar and cylindrical interpolation; mitcad#2319: planes with the Y axis and tilted by a B head, the sub-spindle's hand-over, the whole program cut in 3D in `turning/solid.rs`; mitcad#2375: live tools on the sub-spindle with its own C axis, its speeds, travel and chuck in the lathe check; mitcad#2392: its body and moving zones in the lathe check and the simulation, a control that mirrors only Z on it; mitcad#2405: its own revolved profile, the turret's body against it, its outline and place per operation for Simulate; mitcad#2412: the turret's body against the main chuck and the fixed zones in `turning/turret.rs`, a body per station, the zones' Y on a lathe with a Y axis, the zones and the turret per operation for Simulate in `turning/drawn.rs`); posts of the user's own in `my_post/` (mitcad#2838: a built-in dialect copied into data and written by the module's own code, so that later revisions of the dialect never change it, and the changed lines of a repeat post). No model, no OCCT; offsets by cavalier_contours; V-Carve's medial axis by boostvoronoi's segment Voronoi diagram (mitcad#5828). |
| `core/subdiv` (`mitcad-subdiv`) | Rust | Forms (mitcad#1757): control cages, their edits, Catmull-Clark subdivision with creases and boundaries and the limit surface as bicubic patches, below the model (re-exported as `mitcad_model::subdiv`); no OCCT ([Forms](#forms-subdivision-surfaces)). |
| `core/fea` (`mitcad-fea`) | Rust | Finite element analysis of solid bodies (mitcad#1335, phase 1's solver core): the tet10 element, isotropic linear elastic materials, supports in any direction as node bases with the prescribed components eliminated, loads as consistent nodal forces, the rigid-body pre-check naming the free motions, a direct (envelope LDLᵀ, reverse Cuthill–McKee) and an iterative (Jacobi-preconditioned conjugate gradients) solver chosen by memory, linear static results with load cases and reactions; modal analysis (consistent mass, the N lowest modes or a frequency range, rigid modes of free bodies, prestress, effective masses) and linear buckling (geometric stiffness, load multipliers) by shift-invert block Lanczos with the Sturm check (mitcad#3276); steady-state heat conduction (fixed temperatures, heat flux, heat generation, convection, radiation by Newton's method) and thermal stress (mitcad#3277); heat conduction over time (an L-stable diagonally implicit scheme of second order, steps chosen by an error estimate, conditions by tables of time and factor, mitcad#6152); contacts that open, close and slide (separating, frictionless, Coulomb friction: mortar-type weighted gaps, augmented Lagrange, Newton iterations in load steps) and bolt preload (a bolt body cut at a pretension section, or a bolt connector; preloaded, then locked) (mitcad#3278); nonlinear analysis: large displacements (total Lagrangian, follower pressure) and von Mises plasticity with isotropic hardening (bilinear or a stress–strain curve, radial return, consistent tangent), Newton–Raphson in load steps halved on divergence, results per step with the convergence history (mitcad#3279); topology optimisation (`topology/`, mitcad#3281): SIMP on a structured voxel grid over the design space with the study's loads and supports carried from its tet10 mesh, a density filter, Heaviside projection, symmetry, extrusion, milling and overhang constraints (in any direction, milling from one side or both, mitcad#4810), the optimality criteria update or, with a stress constraint (a minimum safety factor, adjoint sensitivities), the method of moving asymptotes (mitcad#4810), every iteration solved matrix-free by Galerkin-multigrid-preconditioned flexible conjugate gradients started from the last one, stopping that keeps the design reached, and the densities' smoothed iso-surface (the model checks it as a body with a static analysis and makes it a body through Convert Mesh's Faceted solid); a printed part's infill density and wall loops optimised for its loads at its mass, in printable zones (`topology/infill.rs`, mitcad#6068); the lightest shape and the lightest print that hold a wanted safety factor and displacement, each design's own body or print analysed and deciding (`topology/lightest.rs`, `topology/lightest_shape.rs`, `topology/infill/lightest.rs`, mitcad#6645); elastic supports, point masses, liquid pressure and loads on a part of a face (`foundation.rs`, `point_mass.rs`, `face_part.rs`, mitcad#6151); the life under loads that repeat, from a static analysis (`fatigue/`, mitcad#6150: S-N curve, mean stress, rainflow counting, damage added up); the vibration response by the modes, to swinging loads, shaken supports and random shaking (`modal/vibration.rs`, mitcad#6433); falls and knocks solved in time with explicit steps (`impact/`, mitcad#6432); compute backends (mitcad#3282): the iterative solver's products and multigrid, and topology optimisation's matrix-free voxel solver, on the CPU or on the GPU through wgpu (Vulkan, Metal, DX12) in f32 inside an f64 outer method on the CPU, for large models when a GPU is there and the preference allows it; cancel and progress; the results file of the model's results cache, probes at points, section views of results (a plane through the drawn surface and the elements, mitcad#3881) and the VTK (`.vtu`) file. Meshes come in as plain data; no OCCT, no kernel, no model types ([README](../core/fea/README.md)). The model's simulation studies (`core/model/src/simulation`: the study kept with the design, its check, the problem built from the bodies' meshes, the results key and folder, the library fasteners and modelled threads found as bolts, mitcad#3355) solve through it; the commands are in `reference/simulation.md`, "Simulation studies", "Modal and buckling studies", "Thermal simulation studies", "Simulation: sliding contacts, bolt preload", "Nonlinear simulation studies", "Simulation: bolts found on the design", "Topology studies (mitcad#3281)", "Simulation: fatigue", "Simulation: vibration" and "Simulation: drop". |
| `core/flight` (`mitcad-flight`) | Rust | Test flight of a model aircraft (mitcad#6077): a rigid body with six degrees of freedom at a fixed 480 steps a second (fourth-order Runge–Kutta, quaternion attitude), air forces summed over wing strips with section data and a lagging downwash (a surface's own part implicit, a smoothing term past stall), a propeller's thrust, torque and spin, steady wind by height, the trimmed state (Newton's method, refusals in words), the slow and fast motions as roots of the linearised equations with their shapes for a moving picture, a flight session (clock, pause, reset, stall and ground events) and flights by a script of control inputs. The strips, their section data, the propeller and the mass come in as plain data or behind traits; no OCCT, no kernel, no model types ([README](../core/flight/README.md)). The study's flight settings are in `core/model/src/simulation/flight.rs`, the queries in `reference/simulation.md`, "Simulation: test flight". |
| `core/tetmesh` (`mitcad-tetmesh`) | Rust | The analysis mesher of simulation studies (mitcad#1335 section 7.1, mitcad#2630): a body's closed, named surface triangulation in (`SurfaceMesh`: each triangle's face, the faces' exact surfaces, a finer triangulation for free-form faces, the body's volume), a tet10 mesh for `mitcad-fea` out, with the body's edges and vertices found in it, the mid-edge nodes on the true geometry and the checks after meshing (volume, node distance, faces present, quality distribution), held to stored reference meshes of another mesher by `cli.mesher_reference` (mitcad#3881, `core/model/src/simulation/reference.rs`). The volume mesher is FieldCraft's (`third_party/fieldcraft`, vendored at a pinned commit, MIT OR Apache-2.0 used under MIT) behind the `VolumeMesher` trait. **Decision (owner, 27.11.2026):** the tet meshing no longer waits for the own kernel (mitcad#1767); the model makes the surface from today's OCCT bodies (`core/model/src/simulation/mesher.rs`, `analysis_body`), and the own kernel will supply the same surface without touching the volume mesher or the studies. No OCCT, no kernel, no model types ([README](../core/tetmesh/README.md)). |
| `core/airfoil` (`mitcad-airfoil`) | Rust | Airfoil sections of the flow studies (mitcad#6074, mitcad#6073): a closed triangulation cut into loops, a section's outline with its chord, camber and thickness, lift, drag and moment over ±180° by Reynolds number (`Polar`, the one type every source of section data fills), from the outline by a trained model whose numbers are in `third_party/airfoil-model` (`trained.rs`, mitcad#6077) or by an estimate fitted to NACA Report 586, and the air by height and temperature. No OCCT, no kernel, no model types ([README](../core/airfoil/README.md)). |
| `core/wing` (`mitcad-wing`) | Rust | The evaluated wing (mitcad#7196): the surface of a wing of several panels at any point, its outer shape with a wingtip as B-spline patches and plane caps for the kernel, the outline of a rib in any plane inside the skin, the ribs' places and keys, the spars' axes and sections, their openings through a rib's thickness and the findings. No kernel, no parameters ([README](../core/wing/README.md), [wings.md](wings.md)). |
| `core/propeller` (`mitcad-propeller`) | Rust | Propeller performance (mitcad#6074): thrust, torque and power by blade element momentum theory with tip and hub losses, standing and in flight, the curves over the flight speed, the blades read off a modelled propeller's triangles, and their load as strips for a strength analysis. No OCCT, no kernel, no model types ([README](../core/propeller/README.md)). The study (kind `propeller`) is `core/model/src/simulation/propeller.rs` with the bodies' surface and the lines they may turn about in `blades.rs`; it is calculated by a job of its own (`document/simulation_propeller.rs`), and its results, which have no finite element mesh, are a JSON file in the results folder (`simulation/light_results.rs`, for every such kind of study). A strength study takes its load and the rotation's as loads (`LoadSpec::Propeller`, `LoadSpec::Rotation`; `mitcad_fea::LoadKind::Along`, `Rotation`). API: `reference/simulation.md`, "Simulation: propeller performance". The same rotor in the wind (mitcad#8139, `turbine.rs`) gives the study of the kind `wind_turbine` (`simulation/wind_turbine.rs`, `document/simulation_wind_turbine.rs`), whose blades, job and results go the propeller study's way by the trait `RotorStudy` (`simulation/rotor_study.rs`); API: "Simulation: wind turbine performance". A rotor in a duct (mitcad#8138, `ducted.rs`, its duct read by `reader/duct.rs`) and `core/pump`'s wheel in air give the study of the kind `fan` (`simulation/fan.rs`, `document/simulation_fan.rs`) in the same way; which body turns and what stands round it is told there, and a cooling study's fan can take its curve (`Document::with_fan_curves`); API: "Simulation: fan performance". |
| `core/flow` (`mitcad-flow`) | Rust | The flow of air, water or another fluid around still bodies (mitcad#6076, External Flow in the app): a lattice Boltzmann solver (27 directions, the cumulant collision, one copy of the data) on four boxes of cells nested around the bodies' closed triangle surfaces, on the CPU's cores or on the GPU through wgpu; drag, lift and side force averaged until they settle, whether they lie where published cases hold the solver, vortex shedding, the pressure on the surface, streamlines (through any velocity), vortices, planes, the pressure around the bodies in one (`around.rs`) and along a path (`along.rs`), the results' file and VTK files. The model's airflow studies (`core/model/src/simulation/airflow.rs`, `document/simulation_airflow.rs`) solve through it. With heat in the same cells (mitcad#6431) it gives the temperatures of bodies in still or moving air: conduction in the bodies, buoyancy, radiation to the surroundings, fans on their curves and vents (`simulation/cooling.rs`, `document/simulation_cooling.rs`; `reference/simulation.md`, "Simulation: cooling"). No OCCT, no kernel, no model types ([README](../core/flow/README.md)). |
| `core/pump` (`mitcad-pump`) | Rust | What a centrifugal pump impeller does (mitcad#6075), by a mean-line calculation: Euler's equation with Wiesner's slip, friction, incidence, mixing, volute, leakage and disk friction at the design flow, NASA's off-design shapes for the curves, the suction head as a range; and the reader that takes an impeller's numbers (blade count, diameters, widths, angles, thickness, direction of rotation) off its bodies' triangles by circles around the axis. Checked against ten measured pumps, the deviations in its [README](../core/pump/README.md). The same wheel in air, with or without a spiral housing read by `spiral.rs`, is a blower (`blower.rs`, mitcad#8138), checked against two measured ones. The model's pump studies solve through it (`core/model/src/simulation/pump.rs`; `reference/simulation.md`, "Simulation: pump performance"). No OCCT, no kernel, no model types. |
| `core/pipe-flow` (`mitcad-pipe-flow`) | Rust | What flows through pipework, from the flow data of its components (mitcad#7193): a reader of evaluated blocks ([docs/libraries.md](libraries.md#flow-data)) and a reference calculation (Newton's method on flows and pressures; pipe friction, bends, valves, tees, pumps with their settings, check valves, tanks; water, glycol and air) that proves the format holds what a calculation needs. It refuses to give a number where data are missing ([README](../core/pipe-flow/README.md)). The model reads blocks through it to say what is not calculated (`core/model/src/flow_data.rs`) and `library check` for the drops it prints. No OCCT, no kernel, no model types, no command. |
| `core/gpu` (`mitcad-gpu`) | Rust | The GPU as the solvers use it (mitcad#6076, out of `core/fea`'s backend): the best adapter opened over Vulkan, Metal or DX12, kernels compiled and work submitted in error scopes that tell a system too large from a device that stopped, buffers read back (also by several threads at once), batches sized by the time they take; a device that stopped, or whose memory was full, keeps its own error for the log. A buffer the device refuses is an error before its memory is touched, a system counts as copied once its copies are carried out, and a device that stopped is opened again for the next solve (mitcad#7295). The copies are carried out in parts of about 256 MiB, so that wgpu's own copies do not take the system's memory a second time (mitcad#7313). Buffers are filled in parts, none mapped as it is made (mitcad#7364). On Windows a GPU whose Vulkan driver would end the program is opened over DX12 (mitcad#7746). |
| `core/acoustics` (`mitcad-acoustics`) | Rust | The acoustics of a loudspeaker (mitcad#7998): a driver's values completed from each other and its measured files read, the box's response at once as a circuit (closed, vented, passive radiator, chambers behind each other, losses, damping material), the air inside by finite elements together with the walls' modes, the sound around the box by boundary elements, on the CPU or through `mitcad-gpu`, and the crossover: its filters, their parts in sold values and their fit to a target. Meshes come in as plain arrays with a group for each face. No OCCT, no kernel, no model types ([README](../core/acoustics/README.md)). The model's loudspeaker studies solve through it ([Loudspeaker studies](#loudspeaker-studies)). |
| `core/voxel` (`mitcad-voxel`) | Rust | Grids of cells over triangle surfaces (mitcad#6076, out of `core/fea`'s topology optimisation): the cells inside a closed surface, triangles near a place, trilinear values, and a smoothed iso-surface of cell values. |
| `core/aero` (`mitcad-aero`) | Rust | Aerodynamics of a model aircraft (mitcad#6073): a vortex lattice over wing, tail and fin, factorised once, its strips corrected to their own section's lift, drag and moment at their Reynolds number, so that profile drag, stall, trim, the neutral point and the control surfaces' effect come out of one model; the wing's sections by the trained model, the tail's by the estimate, or as a surface names it, and the neutral point by both; a fuselage's drag and turning moment; the solved aircraft at any angle, sideslip, speed and deflection from the kept matrix (`live.rs`, the `simulation_air_forces` query) and which added mass to move for a wanted stability margin (`advice.rs`, both mitcad#6077); the surfaces read off the bodies' triangles; the strips and their influence on each other for the test flight. No OCCT, no kernel, no model types ([README](../core/aero/README.md)). The study (kind `aerodynamics`) is `core/model/src/simulation/aerodynamics.rs`: its data, the aircraft read with the values typed over it, the balance from the bodies' materials and the added masses, the calculation. It is calculated by a job of its own (`document/simulation_aerodynamics.rs`), its results a JSON file as the propeller's; `Document::simulation_aircraft_model` gives the model that the test flight (mitcad#6077) flies. A strength study takes its strips' forces and moments as a load (`LoadSpec::Aircraft`, `simulation/aircraft_load.rs`, mitcad#8144); API: "Simulation: aircraft loads". |
| `core/image-trace` (`mitcad-image-trace`) | Rust | Trace Image (mitcad#2674): image references' PNG, BMP and JPEG (baseline and progressive) files decoded to brightness by our own decoders (and to their colours for `model_render`'s pictures, mitcad#7204), and traced into paths in the image's pixels: Canny edges, outlines at an Otsu level by marching squares, middle lines by Zhang-Suen thinning, the live wire (least-cost paths over the edge strength) and brushed corridors. Below the sketch and the model (re-exported as `mitcad_model::image_trace`); the fit of the paths into sketch curves is the sketch crate's `trace_fit`; no OCCT ([reference/app-and-agents.md, "Trace Image"](../core/model-api/src/reference/app-and-agents.md#trace-image)). |
| `core/ffi` (`mitcad-ffi-bridges`), `core/cpp` | Rust, C++ | CXX bridges: the document API for C++, over the crates below ([The bridges' crates](#the-bridges-crates)). An rlib (mitcad#792), so that Cargo starts it on its dependencies' metadata. |
| `core/ffi-kernel` (`mitcad-ffi-kernel`) | Rust | The `Kernel` on OCCT (`OcctKernel`) with its CXX bridges (mitcad#6633). |
| `core/ffi-parts` (`mitcad-ffi-parts`, `mitcad-ffi-engine`, `mitcad-ffi-part-<subject>`) | Rust | The model and its API compiled for `OcctKernel`, shared out over crates that stand side by side (W-156). |
| `core/ffi-queries` (`mitcad-ffi-queries`), `core/ffi-commands` (`mitcad-ffi-commands`) | Rust | What reads and what changes a document of `OcctKernel`, as plain functions compiled in those parts (mitcad#6633). |
| `core/ffi-imports` (`mitcad-ffi-imports`) | Rust | The file imports that build their bodies with OCCT: the `.f3d` replay's stored bodies and every other format's entry points (mitcad#6633). |
| `core/ffi-staticlib` (`mitcad-ffi`) | Rust | The static library the application links (CMake target `mitcad_ffi`): `mitcad-ffi-bridges` with every Rust library it uses, no code of its own ([README](../core/ffi-staticlib/README.md)). In a Linux debug build it is linked once with the bridge and the geometry layers into the shared library `libmitcad-core.so`, which `mitcad-cli` and the test programs use; the application links it statically in every build, and so does everything in a release ([the shared core](development.md#the-shared-core-of-the-linux-debug-builds), mitcad#2042). |
| `geometry` (`mitcad_geometry`) | C++ | OCCT facade: profiles, features, booleans, name transfer, queries, file formats, ASM bodies, analyses. No Qt. |
| `tools/cli` (`mitcad-cli`) | C++ | Headless open/import, recompute, properties, export; kernel and import tests run through it. Also `render` (the final render through the render worker), which links Qt Core and Gui for the application's scene and job code, and `export` to `.glb`/`.gltf` (mitcad#2210), which builds File › Export's glTF writer (`app/web/GltfExport`, `WebBodies`, `WebGlb`, `DocumentContext`) to write the same file. |
| `app` | C++/Qt, Objective-C++/AppKit | Shared document and command orchestration; the Qt desktop UI on every platform (macOS: [macos-shared-qt.md](macos-shared-qt.md)); the paused AppKit frontend. |
| `tools/freecad-export` | Python, Bash | FreeCAD macros that make the FreeCAD import's reference models and dumps. |

Dependencies point one way: `app` → `core/ffi` → `core/ffi-imports` → `core/ffi-commands` and `core/ffi-queries` → `core/ffi-parts` → `core/ffi-kernel` and `core/model-api` → `core/model-build`, `core/model-cam`, `core/model-commands`, `core/model-drawing` → `core/model` (with
`model-diff`, `solver`, `vec3`, `subdiv`, `image-trace`, `f3d` (over `f3d-design`, `f3d-decode`, `f3d-file`, `f3d-names`, `asm`, `dump`), `import`, `freecad`, `zip`, `3mf`, `usdz`, `vcs`, `ipt`, `ifc`, `solidcraft`, `dwg`, `expr`, `print-keys`, `import-base`, `import-ifc`, `import-rvt`, `import-fcstd`, `model-base`, `model-leaves`, `sketch`, `pcb`; `update`
stands alone) and `core/ffi-kernel` → `geometry` → OCCT. The model reaches geometry only
through the `Kernel` trait, so model tests run on a mock kernel.

For milling Contour and Drill, the model resolves Auto Bottom in the
setup's work frame before passing depths to the CAM engine. Generate,
preview and posting share that calculation. The saved operation records
whether Auto uses the selection so older toolpaths keep their depth
behavior when regenerated.

## Terms

Each term has one meaning in the code, the UI and the docs:

| Term | Meaning | In the code |
|---|---|---|
| **Design** | One `.mitcad` file (a part or an assembly) | `Document::load_design`, `save_design` (bridge), `is_design_file`, `FileKind::Design` |
| **Project** | A folder that is one git repository and holds designs and folders; Local or Cloud | `Project`, `ProjectRepo`, `open_project`, `find_project`, `create_project` |
| **Folder** | A folder inside a project | relative paths with `/` |
| **Version** | A recorded state of a design: one commit | `commit`, `history`, `load_version` |
| **Owner** | A user or an organisation on a git service (the first part of a Cloud address) | `CloudAddress::owner` |
| **Projects panel** | The panel of projects, folders and designs; the **Browser** is the design's feature tree | |
| **Projects folder** | The default parent of new projects (Documents/Mitcad) | `projectsDirectory()` (`framework/AppSettings`) |

JSON command and field names and the file formats' keys stay as they
are; the autosave metadata's `project` key names the snapshot's design
file, and the format `"project"` of `save_design` means version 3, a
design in a project.

## Identifiers

- **Feature:** `FeatureUid(u64)`, stored as `F<n>`. Timeline order is a
  separate list; an index is not an id.
- **Sketch entity:** `EntityUid(u32)` within its sketch: `c<n>` curves,
  `p<n>` points, `t<n>` texts (one number space); constraints and
  dimensions `k<n>`.
- **Body:** `BodyUid` = creating feature + ordinal (`F7.b0`). The display
  name (`Body1`) is separate.
- **Component / occurrence:** `C<n>` (root `C0`) and `O<n>`; an
  occurrence is named `<component>:<n>`.
- **Parameter:** referenced by a persistent `ParamId`, so it can be
  renamed. A model parameter's `owner` is the feature whose dimension it
  is and is deleted with it.

## The model

- `Document`: parameters, timeline (`Vec<FeatureUid>` + features), the
  timeline marker (roll-back point), components and occurrences, settings.
  Between the features lie the timeline's entries (mitcad#6671,
  `document/timeline_entries.rs`): when an occurrence was made or copied by
  an operation no feature stands for. They are places, not features: keyed
  by the occurrence, outside `features` and its counts, and settled in one
  place after every command (`DocState::settle_timeline_entries`), which
  keeps them between the features they were between, drops those whose
  occurrence went and keeps the marker's side of them. A command that
  places an occurrence without a feature of its own calls
  `DocState::record_timeline_entry`; an import makes none.
- **Tables** (mitcad#667, `core/model-leaves/src/tables.rs`,
  [table-lookups.md](table-lookups.md)): named tables of constant cells
  beside the parameters, which expressions read with `Table.Column` and
  `XLOOKUP`, `MATCH`, `INDEX`. The parameter table evaluates with the
  document's tables (`TableSource`); a table edit re-evaluates the
  parameters that use it in one atomic step, so features recompute only
  where a value changed. Table patterns and equation curves read a table
  themselves (`Read::Table`), and linked designs' options may be bound to
  one: they follow its edit in the same step (mitcad#6696).
- `FeatureEntry { uid, name, suppressed, component, def: FeatureDef }`.
  Each `FeatureDef` variant has its own module in
  `core/model/src/features/` giving dependencies, validation and
  evaluation.
- **Body state:** each feature maps the previous `BodyUid → Shape` state
  to a new one (New Body, Join, Cut, Intersect). A failed feature is
  skipped. State is per component; a feature sees only its component's
  bodies.
- **One feature, several components** (mitcad#7513): an Extrude or a Revolve
  with New Bodies or New Components makes a body, or a component with its
  body, of each selected area (`features/areas.rs`, shared by the two). An
  area has a number that the document gives and keeps in the definition
  (`document/made_areas.rs`); the body's index is made of it and
  `ComponentDef::created_for` has it beside `created_by`, so neither depends
  on the order or the number of the profiles. Whatever asks for the component
  of a feature goes through `Assembly::all_created_by` or, for one body,
  `created_for_body`.
- **Recompute cache:** keyed by the feature's definition, the values of
  the parameters it uses and the versions of its inputs; reads of other
  features' results are recorded in the key (`Read::Output`,
  `Read::Datum`). An extrusion reads the regions its profiles find in the
  sketch and the sketch's frame (`Read::Profiles`,
  `features/extrude/profile_read.rs`, mitcad#6080), not the sketch as a
  whole: a change of another text or curve of the sketch leaves its result,
  and the features after it, as they are. The read also has the sketch's
  linked projections that do not follow their sources: a lost projection
  keeps its geometry, yet the extrusion and the features after it are
  evaluated again. A sketch on a curved face, one of
  another component and a reference found under another key are read whole
  (`Read::Sketch`), as other features read a sketch. A result's version is a 128-bit fingerprint of uid,
  definition and inputs (`core/model-base/src/fingerprint.rs`), stable across
  documents and processes.
- **Appending to a long timeline** (mitcad#841): a command's recompute
  goes on after the document's last results when the new state begins
  with the same feature entries and nothing they read of the state
  changed (parameter values, join tolerance, library sources, split
  memory, the assembly; with joints see "Going on with joints"): it takes their results as they are
  and goes through only the features after them
  (`recompute::recompute_after`), with the result a recompute from the
  start gives. An importer's batches of features (`FeatureBatch`) thus
  cost what they add, not the timeline before them. Features are looked
  up by uid through an index (`core/model/src/feature_index.rs`) that
  checks every position it gives against the timeline, so it needs no
  upkeep when the timeline changes. Adding a feature reads no other
  feature's definition (mitcad#4561): the parameters the other features
  use are gathered only when an edited slot uses its own parameter
  (mitcad#1536), not for every feature added, which made a large
  building import's batches quadratic in its features.
- **Steps that change nothing evaluation reads** (mitcad#3631,
  `core/model/src/document/history_reuse.rs`): New Component recomputes
  only when a feature read the assembly's structure (`Read::Structure`,
  which components are placed where, without names or what the joints
  move, mitcad#7018: an Envelope, a component Move; `Read::Assembly`, all
  of it: a cut scope; `Read::CutScope`, a saved explicit cut scope's
  places, mitcad#4588); undo and redo keep the results when the
  restored state differs only in names, the active component, colors or
  empty components and no feature read what differs of the assembly, and
  otherwise go on after the unchanged features as above. A command that
  recomputes nothing in that way moves the last results to the new
  assembly, so the next command still goes on after them. A parameter
  edit or configuration switch (and its undo and redo) that changes only
  parameters no feature's last evaluation read (every read of the
  results, `recompute::read_holds`, still holds, and so do the reads of
  the saved Positions' evaluations, `Recomputed::position_reads`) and the
  looks bindings settle from them (appearances, materials, body and
  occurrence visibility) keeps the results too: no feature is evaluated
  (mitcad#5094). A recompute that does run goes on after the features
  whose reads in saved Positions still hold against the Positions it
  evaluated first (`Read::InPosition`, `Read::PositionProblem`). The other
  way round, a parameter or table edit that changes no value of the design
  recomputes where a pattern's copies have values of their own (a table
  pattern's rows, parameter steps) that it works out otherwise:
  `Read::Formula` records how each parameter they take follows the ones
  they set (mitcad#6729, `history_reuse::copies_follow_edit`,
  [table-patterns.md](table-patterns.md)).
- **What a feature type does** (`core/model/src/features/effects.rs`,
  mitcad#6462): each type says in its `FeatureInfo` which bodies it changes
  (`changed_bodies`) and whether the result store takes its results
  (`stored`), both without a default, so a new type does not compile
  without them; `role` and `names_its_bodies` tell the recompute's workers.
  The sheets a failed feature blocks, the bodies displayed before a
  recompute ends, a body's own timeline and the store read these answers
  instead of lists of types of their own.
- **A result's values** (`recompute::Output`, mitcad#6462): what one
  feature type gives besides bodies (frames, a curve, measured lengths) is
  a field of `features::Extras`, carried whole from the feature's
  `FeatureOutput` to its cached result. A new value is a field there and
  its answer in `Extras::is_stored`; both that and the store's
  `held_whole` name every field, so a value without an answer does not
  compile. Whoever makes an `Output` names what it sets over
  `Output::empty`.
- **Result store** (`core/model/src/store.rs`): costly results are also
  kept on disk under the same key, so reopening a design or an older
  version reuses them. Shapes are stored with their face names and the
  edge and vertex names derived from them, which a shape read back takes
  instead of deriving them again
  (`geometry/include/mitcad/geometry/persist.hpp`); results of another
  build are ignored; a result with a value the store does not hold (a moved
  curve) is not stored, and the frames of gears, pulleys, bearings and
  splines are stored with their bodies (mitcad#6462); sketches and
  construction features are not stored
  (base features are, also those that only bring in bodies: a stored body
  keeps the edge and vertex names that bringing it in derives,
  mitcad#887). An import's worker hands every result a store takes over
  to the window in a store of the import's own (mitcad#413). A linked
  design read again (`update_links`, `update_link`, an insert) is evaluated
  in a cache of its own with the reading document's store behind it, and
  what it evaluated is written there at once under the linked file's name
  (`document/linked_results.rs`, mitcad#6131). A result
  found keeps the shapes of the bodies it sets packed until something may
  read them (mitcad#858): the body states hold a stand-in under the stored
  version, an evaluation unpacks those it reads as it reads them
  (mitcad#886: the others stay packed), a joint unpacks them first, the
  bodies left at the end are unpacked, and
  a state the next restored result replaces is never unpacked (its result
  unpacks itself if the timeline's history is read later). What is
  unpacked together is unpacked on the machine's threads, a result's
  several shapes too (mitcad#887). The store also
  keeps the shown bodies' display triangulations under each body's
  version and the meshing options (see the display meshes below). The memory
  cache has a byte budget (the app gives a quarter
  of RAM) and evicts least recently used results not held by the current
  document. The `cache` query reports both caches.
- **Edge diagnostics**: evaluations remember their resolved edges, including
  edges used as path curves. A save keeps the earlier observation of an
  edge a feature still names and reported gone because its faces no longer
  meet (mitcad#3694). Reopening can explain the same refusal. Rolling the
  timeline back or suppressing a feature leaves that evidence intact;
  finding the edge again clears it. A result restored from the store
  contributes the edges that its evaluation found.
- **Sheet material state:** `sheet_rules` publishes resolved versioned fabrication
  rules; `sheet_face` constructs exact named planar material domains through
  `Kernel::sheet_shape`. A body shape and its sheet delta are applied atomically,
  with final component ownership and matching shape generation. Rule and sheet
  reads participate in cache keys, including missing inputs and failed-operation
  blockers. Arbitrary body replacements invalidate existing material semantics;
  rigid moves transform them. The result store persists paired shape/domain
  outputs under a sheet protocol version. Native files store definitions and
  settled panel provenance; Paste New copies external rule dependencies and
  their parameter closure. `sheet_unfold`/`sheet_refold` (and `sheet_cut` and
  `sheet_corner_relief`, which cut the developed material) develop and refold
  chosen bends by traversing the labelled panel/bend graph from a fixed panel
  in the model (`core/model/src/sheet/folded/develop.rs`); charts keep their
  material coordinates and only their embeddings change, so the kernel only
  reconstructs. The stages between the flat pattern and the part (Folding,
  mitcad#6759, `core/model/src/sheet/folding.rs`) move the same charts'
  points without the kernel and store nothing. A cut that disconnects the material publishes every piece as
  a body with its own sheet state (the first in geometric order keeps the id,
  the others are the cutting feature's bodies). Sheet Cut to a plane,
  Corner Seam and Rip (`folded/plane_trim.rs`, `folded/seam.rs`,
  mitcad#3123) edit flat panels' charts in place, cut square to the
  material, without developing. A Flat Pattern is a document
  item (`flat_patterns`, saved in the design file), evaluated on demand at
  the marker from the body's sheet state with its own cache; it is never a
  body. Copies of components copy the items of their bodies, and design
  diffs list them. A sheet laid flat approximately by triangulation
  (Convert to Sheet Metal's `development: triangulated`, mitcad#2442) is
  the one exception to "the kernel only reconstructs": its state's one
  chart is the pattern (with `approximation`: its deviations and fold
  lines), its folded body the body as it was, and sheet features refuse it
  (`folded::read`). See
  [sheet-metal.md](sheet-metal.md).
- **Cancellation:** a recompute reports progress to a `RecomputeMonitor`
  and stops between features when cancelled. Commands, undo, redo and
  previews compute the new state before committing it, so a cancelled one
  changes nothing. Inside a feature, long OCCT operations (booleans,
  fillets, sweeps, lofts, offsets, splits, sewing) poll the monitor
  through a progress range (`Kernel::interruptible`,
  `geometry/include/mitcad/geometry/cancel.hpp`) and throw `Cancelled`.
  OCCT's fillet and chamfer do not look at their progress range
  everywhere, so a call of theirs that does not return would hold the
  recompute and its Cancel for good: the OCCT kernel runs each fillet's and
  chamfer's call on a thread of its own (`core/ffi-kernel/src/kernel/abandon.rs`,
  mitcad#1917; the time limit, the cancel and the count of calls given up
  are `mitcad_model::abandon`, `core/model-base/src/abandon.rs`, with the
  OCCT kernel's part given as hooks, mitcad#4444) while the evaluation's
  thread waits. So do the other calls
  seen to run on without returning (mitcad#1922): shells and offsets
  (Shell, Offset Face, Thicken, Offset Surface: OCCT's offset looks at
  the range only between its steps), sweeps (Sweep, Pipe, Coil, Helix,
  Loft, solid and surface: OCCT's pipe shell, pipe and loft ignore the
  range, our helical sweeps have none; a pipe along a tight helix ran for
  minutes, mitcad#1788), modelled threads (their grooves are OCCT's pipe
  shell along the helix; a Cancel during the sweep waited for the whole
  call, mitcad#2887) and healing (Delete Face's defeaturing, which ran
  300 s in a fillet's retry, mitcad#1337, and the ShapeFix healing of a
  body built from its boundary, whose repair of intersecting wires once
  never returned, mitcad#495), and drawings' views (OCCT's hidden-line
  removal has no range; a large view's ran for over a minute, mitcad#1997:
  a drawing command's job and the `drawing` query drawn in a job of its
  own run it under their monitor), and tapered extrusions' tools (an
  Extrude of sketch profiles or of a body's face whose side leans: the
  profile offset in its plane where leaned walls meet or vanish, the
  draft and the sewing of the leaned walls have no range; a Cut's preview
  ran for 20 minutes and held its Cancel, mitcad#4673, its draft leaning
  walls past their meeting, now resolved before the draft, mitcad#4778,
  as are walls meeting across the profile or a hole, mitcad#4825; the profile
  features' shapes go to the call's thread as shapes, `Bodies`, and its
  list of the bridge is made there; these are given up on a cancel only,
  `abandonable_on_cancel`, never at the time limit: a tapered outline of
  hundreds of segments whose walls meet takes minutes and still computes,
  mitcad#2881), and Move Face (the rebuild of the moved faces and the
  checker have no range; a preview held its Cancel for 14 minutes,
  mitcad#8153; given up on a cancel only too, and its geometry asks for the
  cancel before each further way it tries),
  and booleans (Join, Cut, Intersect, unions and the joins
  of a pattern's copies: OCCT's boolean asks its range before each pair of
  faces, not while one pair is intersected, and the face merge, the naming
  and the checker after it have none; a cut of two nearly coincident
  bodies ran on for 110 s, mitcad#6181; given up on a cancel only too,
  `abandonable_boolean`, and not started under a monitor cancelled
  already), and Check Geometry's calls (a complex body's check ran on for
  over 20 minutes after its Cancel, mitcad#7139; given up on a cancel
  only. OCCT's checks inside stop by themselves too, on all their threads,
  so that a check given up soon computes nothing: port patch 7907,
  mitcad#7907). It gives the call up
  within 10 ms of the monitor's cancel (the call fails as cancelled), or
  once the call has run for the kernel's time limit (300 s by default,
  `MITCAD_KERNEL_TIME_LIMIT`, 0 for none; on the wall clock): the
  feature then fails "the geometry kernel did not finish within N s; the
  operation was given up", and the recompute goes on. Where the geometry had
  failed one way by then and was trying another, it has told so
  (`geometry::note_failure`, the call's `RecomputeMonitor::note_failure`),
  and the feature fails with that failure, its places kept and the time in
  its detail (mitcad#7098). The call given up
  goes on on its thread with its geometry cancelled (OCCT's algorithms
  that look at a progress range stop there), sharing its input shapes as
  the import's parallel definitions do (mitcad#95), and drops its result
  when it returns; the process ends without its static destructors
  meanwhile (*Hangs* below).
  A monitor can be part of others (`RecomputeMonitor::within`): cancelled
  with any of them or at its deadline. The `.f3d` import tries each
  definition under one, with the user's stop, the hang watchdog's
  give-up of the try, its memory guard and the item's time as its reasons
  to stop (mitcad#69, mitcad#71, mitcad#80), and the definition's share
  of that time, at which it gives way to the next ones and waits for what
  is left (mitcad#78). Without a monitor (`mitcad-cli`) nothing stops
  early. A monitor can also name features that must build
  (`RecomputeMonitor::stop_at_failure_of`, mitcad#4795): the recompute
  stops at the first of them that fails, cancelled with the reason
  `MUST_BUILD_FAILED`, so the command is refused and the document stays
  as it was; the `.f3d` import's retry of a suppressed item with the runs
  suppressed before it built again gives up so (a feature of the item's
  own run, suppressed in the file and not named by the item, that fails
  there is left suppressed for that retry instead, mitcad#5883;
  `RecomputeMonitor::failed_must_build` names the one that failed). It can give features a
  time of their own (`RecomputeMonitor::limit_evaluations`, mitcad#4929):
  an evaluation of one of them that runs longer is cut short inside, as
  by a cancel (the kernel's long operations ask the monitor), and the
  monitor is cancelled with the reason `EVALUATION_TOO_LONG`; that retry
  gives each feature that built ten times the time it took then, at least
  5 s, as one chamfer's evaluation there went through over a hundred tries
  without failing.
- **Parallel evaluation:** `Document::fork` copies a document for another
  thread (definition, cached results and last recompute shared; a kernel
  of its own from `Kernel::fork`, None where a kernel cannot work on
  another thread), and `Document::adopt_results` takes a fork's results
  into the document's cache. The `.f3d` import evaluates the definitions
  ranked after the one it tries on such forks, with `threads` workers,
  and takes their results in rank order, so the import is the one of a
  single thread (mitcad#95, `core/import/docs/f3d-performance.md`, *Definitions
  evaluated in parallel*). Its kernels must be `ImportKernel`s: `Send`,
  with shapes that threads may share (`Send + Sync`). Within the same
  `threads` (`Progress::helper`) the import reads the file's bodies
  on several threads, heals the large bodies of each history's first
  state, and of the first states the replay asks for, while the rest is
  read (mitcad#245, mitcad#676), and builds the history's
  bodies ahead of the replay (mitcad#103, *Work beside the replay*); the
  timeline items
  themselves are replayed one after another. Every `Kernel` is `Send`
  with `Send + Sync` shapes, since forks go to other threads.
- **Components evaluated in parallel** (mitcad#842,
  `core/model/src/recompute/ahead.rs`): with recompute workers
  (`Document::set_recompute_workers`, 1 by default; the environment
  variable `MITCAD_RECOMPUTE_WORKERS`, which the ctest
  `core.model.assembly.workers` sets), the recompute cuts the timeline into
  windows that end at barriers: joints and the other features that move
  or make occurrences, sketches with driven dimensions and Bound Length
  (they write parameters), and features that change other components'
  bodies. In a window each component's features run ahead on a worker
  with a kernel of its own (`Kernel::fork`, `Kernel::worker_thread`);
  a feature that reads other components (links, or reads of their
  bodies, placements or results in its last result) is left to the
  recompute; one whose last result changed a body of its own component
  runs ahead (mitcad#6231). The recompute itself goes through the
  timeline in order as with one thread and takes a worker's result only
  where it would take a cached one (the same definition, every recorded
  read holding where the
  recompute is, the definition's parameter values the same) and the
  evaluation succeeded; otherwise it evaluates the feature and cancels
  the rest of that worker's job. Results, versions, topological names,
  statuses, warnings, the memory cache and the monitor's progress are
  therefore those of one thread; a stop cancels every worker and keeps
  nothing they returned. Results not yet taken count against the memory
  cache's budget, and the workers are stopped (and waited for) before the
  cache drops results for its budget, since the cache keeps what a worker
  still holds. The `.f3d` import fills the components of other documents
  with them (mitcad#5920, `core/import-replay/src/prefill.rs`): on the
  threads its budget has free then, given back before the first item.
- **A copied design's results taken for its copy** (mitcad#6081,
  `core/model/src/recompute/copied.rs`): while `fill_component_copy`
  recomputes, the cache holds the results of the design being copied. A
  feature all of whose recorded reads hold, told in the copy's uids and
  versions, takes its source's result instead of being evaluated: the same
  B-reps with their faces named by the copies (`Kernel::copied_shape`),
  with the uids, names and versions an evaluation gives. Kinds the result
  store does not keep (sketches, construction features) are evaluated, as
  are features whose reads do not hold and those after them. A design kept
  only for its copies (`Document::keep_for_copies`) keeps its results for
  this. A copy of a component within the design that shares components with
  it (`fill_component_sharing`, `make_unique_sharing`) takes the design's own
  results by the same rule (mitcad#5920); a feature that reads something
  outside the copied component is evaluated. A copied sketch that reads a
  shared neighbour's body in a later state than its source did stands for the
  source all the same when a feature takes the same from both: names, kinds
  and counts equal, positions within 1e-8 mm, a tenth of what the geometry
  kernel tells apart (`SketchOutput::difference`,
  `core/sketch/src/gives_same.rs`).
  Asked to (`Document::set_split_components`, off by default,
  mitcad#6084), the workers also share out the independent chains of one
  component's features, those that name none of each other's features nor
  the same earlier body: the `.rvt` import evaluates the elements of a
  level side by side this way, batch by batch.
- **Rolled-back features evaluated beside the document** (mitcad#1267,
  `core/model-commands/src/document/rolled_back.rs`): `Document::rolled_back_run`
  forks the document with the marker at the end, `RolledBackRun::run`
  recomputes the fork (on another thread; its monitor cancels it), and
  `Document::adopt_rolled_back` takes the results it evaluated into the
  cache when the document's definition is still the run's (the marker
  aside), the nearest the marker first and within the budget beside what
  the document's results hold (`Cache::adopt_new`, `Cache::held_bytes`);
  the next marker move then evaluates nothing. The application runs it
  at its idle points (*Background evaluation* under Application).
- **Rolled-back results held** (mitcad#4952,
  `core/model/src/document/held_results.rs`): Edit Sketch moves the
  marker to just after the sketch with `set_marker`'s `hold_results`
  (`Document::set_marker_holding`), which keeps the results from before
  the move held (the cache cannot drop them for its budget, and the
  shapes keep their display meshes) until a recompute brings the marker
  back to where it was or past it: Finish Sketch, Cancel Sketch and
  Undo at the edit's start then take every feature the sketch does not
  reach from them, also when the results exceed the memory budget. The
  release trims the cache to its budget at once; Recompute All releases
  them too. A marker moved by hand holds nothing.
- **Where a sketch edit shows the components** (mitcad#6125,
  `core/model/src/document/held_placements.rs`): Edit Sketch's
  `set_marker` also has `hold_placements`
  (`Document::set_marker_holding_placements`), so a component that only a
  feature after the sketch places (a joint, a Move) stays where the
  assembly had it while the sketch is edited. `Document::placement`,
  `path_transform` and `instances`, and so every query that places
  something in the design, read the held placements; evaluation reads those
  at the marker (`Document::evaluated_placement`, the recompute's own), so
  the hold changes no result. It ends with the recompute that moves the
  marker off the sketch. Geometry of another component that a rolled-back
  feature moves relative to the sketch's (mitcad#6140,
  `Document::moved_link_transform`) is picked and projected where it is
  shown, without a link: a linked projection of it is refused, or made
  unlinked with a note when the command has `unlink_if_moved`.
- **Memory:** an allocation that fails ends the process (Rust's cannot be
  caught; OCCT's `Standard_OutOfMemory` and `std::bad_alloc` inside a
  kernel operation become its error "<operation>: out of memory",
  `KernelError::OUT_OF_MEMORY`). The `.f3d` import therefore measures the
  process against its tightest limit (`core/ffi-kernel/src/memory.rs`: an
  address-space or data limit, a Windows job's limit or the commit left,
  the memory the system has left) and gives up definitions before an
  allocation can fail (`core/import/docs/f3d-performance.md`, *Memory*). OCCT's own
  allocator throws instead of returning null (a patch of the port,
  mitcad#132) and counts its failures per process and per thread, the
  jobs of OCCT's thread pool counted for the thread that ran them
  (`geometry::failed_allocations`, `failed_allocations_in_thread`):
  OCCT's checker and healing catch failures inside and go on, so an
  operation, the checks and the build of a body from B-rep data compare
  their thread's count before and after and fail "out of memory" when it
  moved. The steps of a fillet or chamfer round the kernel's own (the choice
  of a way, the checks of the result, its warnings) are watched the same way
  (`detail::run_whole`, W-1024), and so are the shell's moves of seams before
  the kernel's offset (W-1030): that feature fails by its name, and a
  command under the memory guard is refused (*Application* below). Only a step
  whose result stands without it may pass over a failed allocation
  (`detail::done_without_failed_allocation`, which takes the failure out of
  the thread's count and the process's): the join of faces on one surface,
  whose body then keeps its edges unjoined (`face_join.cpp`). The import's
  memory guard takes a moved process count as low memory, and the model
  commands' guard refuses the command for it (*Application* below).
- **Hangs:** a kernel call cannot be interrupted, so the `.f3d` import's
  watchdog gives up a try that makes no progress for its hang limit and
  runs the import again, or takes the design the try kept when its bodies
  were in already (`KeepDesign`, mitcad#6827). The import ticks it between kernel calls, also
  in its own long loops (building and measuring a history state's bodies,
  finding faces and edges) and as OCCT's algorithms report progress (the
  healing of a body built from the file, and the interruptible ones above:
  `CancelSource::progressed`), so only a kernel call that does not return
  counts (mitcad#82). A try given up keeps its thread until the call
  returns; a process that ends meanwhile ends with `std::_Exit` once its
  output is written (`abandoned_imports()`: `mitcad-cli`, the import
  worker, the application), as the shared libraries' static destructors
  would tear down OCCT's state under that thread. The kernel calls a
  Cancel or the time limit gave up (fillets, chamfers, shells, offsets,
  sweeps, healing) count there too (mitcad#1917, mitcad#1922,
  *Cancellation* above); with them, the import's try given up inside one
  of those calls returns at once.
- **Undo:** the definition state (parameters, features, marker, body
  attributes, assembly, visibility, named views, analyses) is cheap to
  clone and pushed on a stack; several commands can merge into one step
  (`merge_undo`). Each state has a revision number, so `mark_saved` and
  the `document` query's `modified` work without comparing files. The
  app makes a sketch edit one step at Finish Sketch, and Cancel Sketch
  merges it the same way (a rolled-back marker's roll-forward included,
  mitcad#2263) and undoes that step, so Redo brings it back as Finish
  Sketch leaves it (mitcad#2225, `app/MainWindowSketchCancel.cpp`; no model command of
  its own). An action of the app that fails or is cancelled halfway drops
  its steps, so that Redo never offers them (`app/framework/UndoSteps.hpp`,
  mitcad#6469).
- **Selection sets** (mitcad#2192, `document/selection_sets.rs`): named
  lists of links to bodies, occurrences and features in the definition
  state, kept by reference (uid and occurrence path, never by name); their
  commands are undo steps that recompute nothing, and every edit drops the
  members whose items it deleted (`DocState::prune_selection_sets`, in the
  same step); the moves of features, bodies and occurrences into other
  components take their members' paths along (mitcad#2219,
  `follow_set_members`, `follow_set_paths`). The Browser shows a member as
  a row of its item's own type marked with the set's name, so that it acts
  as the item's row, except that Delete there removes the link.
- **Drawing book** (mitcad#2448, `document/drawing_book.rs`): a print set
  of existing drawings kept with a main design, as references (the linked
  design's file as its link saves it, the drawing's id there, its name);
  its command is an undo step that recomputes nothing. The linked designs'
  drawings are listed from their files as they are now (read only), and
  their sheets are drawn for printing on each design read from its file
  and evaluated on a forked kernel (`core/model-api/src/drawing_book.rs`),
  so the book never copies a drawing and printing changes no design.
- **Construction sets** (mitcad#2514, `document/construction_sets.rs`):
  named Browser groups of a component's sketches, construction features
  and bodies in the definition state, by uid, at most one of them active
  and only in the active component. Their commands are undo steps that
  recompute nothing. After every edit, in the same step,
  `DocState::prune_construction_sets` drops what was deleted or moved to
  another component, and `DocState::gather_into_active_set` adds to the
  active set the sketches and construction features the edit made in its
  component and the surface bodies (by `Kernel::body_kind`) that appeared
  at the marker from a feature the edit added or changed, so that undo
  and redo take an item and its membership together. The Browser lists the
  items' own rows under their set instead of their usual folders.
- **Parameters:** name, expression (`d1 * 2 + 5 mm`), unit, comment,
  kind (model or user), evaluated in dependency order; cycles and unit
  mismatches are errors. Internal units are mm and radians. Input accepts
  a decimal comma (`core/expr/src/lib.rs`); stored expressions
  always use points. The language is a superset of `.f3d` expressions
  with the functions and syntax of spreadsheet formulas (mitcad#663):
  case-insensitive function names, `=` comparing inside parentheses,
  `let`, `value(x; "mm")`; `let` names are `NodeKind::Local`, never
  parameter references.
  Printed fit suggestions (`print_fits.rs`) are a table of ordinary user
  parameters, created only by explicit feature-field references during
  definition-state resolution. They share the feature's transaction and
  undo step. The UI reads their names from the model; expression hints
  and generator reports evaluate prospective defaults on parameter copies,
  while previews use the usual private definition-state copy.
  Limits (mitcad#665, `core/expr/src/limits.rs`): a parameter's optional `min`,
  `max` (expressions that join the dependency graph) and `step` clamp and
  snap its value, or refuse it when `strict`; the table keeps the result
  before them and which limit took effect.
  Text parameters (mitcad#664): the unit `Unit::TEXT` (`Text`) gives a
  parameter a text instead of a number. An expression's value is
  `expr::Value` (a `Quantity` or a text); the evaluator's numeric path
  refuses a text and the text path a number, so the two never mix.
  `Lookup::lookup_text` gives text parameters to expressions. A sketch
  text follows one through the sketch's `text_values` (slot
  `texts[t5].text`, a `ParamId` like any slot, so renames, ownership and
  dependencies are the usual ones); the recompute records a text
  parameter's read as a hash of its text (`Parameters::read_bits`).
- **Construction geometry:** planes, axes and points are features that
  make a datum, not bodies. Features refer to geometry through `GeomRef`
  (origin datum, construction feature, a body face/edge/vertex, sketch
  geometry, fixed geometry, a mount frame, or a curve feature's straight
  curve as a line, `GeomRef::FeatureCurve`, mitcad#5478) and to paths
  through `PathRef`.
- **Body attributes** (visibility, material, appearance; steel by
  default) live in the definition state.
- **Materials** (mitcad#640, `core/model-leaves/src/material.rs`,
  `document/materials.rs`): objects with a density, an appearance and an
  optional filament (`Print Filament` values), `based_on`, a version and
  an origin. The built-in ones keep the old ids (`steel`, `pla`, ...); a
  design keeps materials of its own in the definition state and the
  design file (one with a built-in's id takes its place), and default
  materials of components. A body is made of its own material, else the
  nearest component's default up the occurrence path, else the root's,
  else steel. Setting a body's material sets its appearance too, unless
  the body's was set by hand.
- **Material properties** (mitcad#1213): a material's optional
  mechanical and thermal values (`MaterialProperties`, in MPa, °C and
  µm/(m·°C)) and its `reference`; data only, no analysis uses them.
  A rubber's law, its fit and its Shore A estimate are
  `material_rubber.rs` (mitcad#6434), which nonlinear studies calculate by.
  `material_units.rs` converts the model's units into a design's system
  (its length unit's: metric or inch) and the temperature unit the
  application passes, as scale and offset, which the application applies
  (`material_units` query). `material_exchange.rs` writes and reads
  materials as JSON and CSV that state their units
  ([material-files.md](material-files.md)), each row checked on its own;
  `document/material_import.rs` imports into the design or a library as
  one undo step. The bundled material dataset (`material_dataset.rs`,
  third-party data under Apache-2.0 in `third_party/material-properties`,
  and MitCad's own woods and panels of the class Wood, mitcad#1552, in
  `core/model-leaves/data/wood_materials.json`, and its European grades,
  mitcad#7235, `european_materials.rs` and
  `core/model-leaves/data/european_materials.json`, with each value's source
  and what it is beside the exchange format's fields)
  is compiled in and read through the same import; a material made from
  it is the user's own copy that remembers the entry.
- **Print settings key map** (mitcad#640, `core/print-keys`):
  one Rust table of MitCad's printer, process and filament keys, each
  with its type, unit, choices, plain name and, per slicer dialect (the
  Bambu Studio family, PrusaSlicer, Cura), the slicer's key and the
  conversion of values; built from the slicers' option definitions by
  meaning (the module documentation names the slicers). Export and import of
  print settings convert through it. Each key also has its place in the
  settings form (mitcad#655: a category, a group, advanced or common), in
  the table's display order, so the application keeps no list of its own.
- **Print profiles** (mitcad#640, `core/model-leaves/src/print_profile.rs`,
  `document/print_settings.rs`): the design keeps printer and process
  profiles in its definition state and file; components, occurrences and
  bodies choose one and override values in the `Print Printer` and
  `Print Process` property sets, typed by the key map. What a body prints
  with is resolved root, components down the occurrence path, occurrence,
  body (nearest wins; a level's own values before its profile's), with
  the material's filament (`print_settings`, `build_volume`).
- **Print libraries** (`core/model-leaves/src/print_library.rs`,
  `document/print_library.rs`): materials and profiles are JSON items of
  the base library (the component library's manifest lists them; read through
  the library resolver, `LinkResolver::print_library`), the user's folder
  and the project's folder; the design keeps complete copies with their
  origin and takes a newer version only on request.
  `document/library_items.rs` (mitcad#655) lists the choosable items where
  they live (`library_items`: built-in, base, user, project, the design's
  own), edits an item in its library file with the design's copy taking
  the same change in one undo step, and copies a library's item in within
  the undo step that chooses it;
  `document/library_changes.rs` (mitcad#7111) compares a design's copy with
  its library item (`changes` in `library_items`).
- **Slicers' files** (`core/model/src/print_files/`, `core/3mf`): the
  import reads a slicer's settings (Bambu Studio family JSON, PrusaSlicer
  INI, Cura stacks; presets and bundles) into profiles and materials, never
  geometry; the 3MF export writes each body's effective settings in a
  slicer's dialect (`core/3mf` carries more metadata, per-object
  metadata and files; `read_package` reads them without the geometry,
  within a budget checked against the declared sizes before reading: at
  most 4096 entries and a 256 MiB model part, other files over 64 MiB
  left out and 256 MiB for the files read in all, mitcad#927).
  Nozzles assigned by hand (mitcad#6676, `print_nozzles.rs`) are kept by
  filament (material and appearance), not by slot, on a print plate or on
  the one build of a design without plates, in a field of the design file
  of their own; the export writes them into the plate's block of a Bambu
  Studio project, with a plate for the one build only when it has some.
  Support Regions (mitcad#4406, `features/support_regions.rs`,
  `mesh_tools/support_marks.rs`, `exchange/support_marks.rs`) mark a
  body's faces and projected sketch profiles as support enforcers or
  blockers without changing it; the export for the Bambu family and
  PrusaSlicer writes them on the mesh's triangles as the slicers'
  per-triangle painting (`mitcad_3mf::paint`, `Mesh::triangle_paint`:
  `paint_supports`, `slic3rpe:custom_supports`).
  Print appearances (mitcad#6169, `document/print_appearance.rs`,
  `exchange/print_textures.rs`, `mesh_tools/relief.rs`) are a body
  attribute, no feature: a 3MF or STL export with `print_textures` splits
  and lifts the triangles of the faces with relief by their appearance's
  height image, before colors and support painting are written on the
  mesh; the kernel's shape is never touched. A modelled thread's crests may
  be one face with the plain part of its shaft: that face's triangles are
  divided where the thread's grooves end, found by their edges' helices on
  the mesh (`mesh_tools/thread_crests.rs`, mitcad#6749). A face that a
  feature's own face lies flush with is the body's, not of the feature's
  kind (`shared_kinds`, mitcad#6871). The application's
  card asks the `print_appearance` query for a coarser mesh in the background
  (`DocumentSession::queriesAsync`) and draws it as an analysis overlay,
  then with `check` whether the print can have it; its OK waits for both
  (`Inspection::waits`, mitcad#6519).
- **Filament changes at print heights** (mitcad#1596,
  `core/model/src/print_changes.rs`, `document/filament_changes.rs`,
  `print_files/layer_events.rs`): a schedule of heights and what happens
  there on a single extruder (a manual change to a filament, a material
  with its appearance; or a pause), kept in the design file
  (`filament_changes`) and set as one undo step (`set_filament_changes`).
  The design's geometry is never cut or changed for it. Decisions:
  - *Scope: a plate, never a body.* A manual change swaps the one filament
    loaded, so it changes the whole layer of every object on the plate.
    The design's own schedule is that of an export of bodies and of every
    print plate without its own; a print plate may have its own, which
    goes with it when it is deleted. Below the first event every part on
    the plate must print with one filament (material and appearance):
    parts of several filaments on a plate are a conflict, a warning of
    the export, and none of that plate's events is written. Several
    filaments at once are a multi-material print, which the filament
    slots already write.
  - *Coordinates.* Heights are millimetres above the print bed, whatever
    the design's unit: the bed's Z after the export's turn (a print bed
    face, the automatic orientation) and drop. In a 3MF each build object
    is measured from its own lowest point (where the slicer lays it); a
    plate's top is its tallest object's. `model_render` and USDZ measure
    each placement along its print direction (away from its print bed
    face, else +Z) from its own lowest point.
  - *Layers.* An event happens at a layer boundary: its height moves to
    the nearest top of a layer (`first_layer_height`, then `layer_height`
    of the plate's process, 0.2 mm each when unset; a tie upwards), never
    within the first layer, which always prints the plate's own filament.
    It is written at the top of the first layer printed after it, which
    every supported slicer assigns to that very layer. An event at or
    above the plate's top, the earlier of two events on one boundary, and
    a change to a material the design no longer has are left out with a
    warning. Heights are above 0 and at most 2000 mm, one event per
    height, at most 64 events; variable layer heights are the slicer's.
  - *Filaments and dialects; no printer G-code in the model.* The design
    keeps the material and appearance; each slicer gets its own per-layer
    event file, and emits its printer profile's own change or pause
    G-code. PrusaSlicer (release 2.9.7: `type` 0 is a colour change, 1 a
    pause; it gives an event
    the lowest layer whose `print_z` is at or above it, and
    emits a colour change of a single extruder only for
    `extruder >= 1`) gets
    `Metadata/Prusa_Slicer_custom_gcode_per_print_z.xml`: a
    `custom_gcodes_per_print_z` element per bed (`bed_idx`, bed 0
    always), a `code` per event (`print_z`, `type`, `extruder`, `color`,
    `extra`, the pause's message) and the `mode` (`SingleExtruder` for a
    project of one filament; `MultiExtruder`, or `MultiAsSingle` with
    `single_extruder_multi_material`, for more, which PrusaSlicer compares
    with its printer before taking a change). A change is a colour change
    (M600) of the plate's extruder: the filament's settings stay the first
    one's, a warning when the two differ in type or temperatures. The
    Bambu family (Bambu Studio release v02.09.01.70, OrcaSlicer v2.5.0 and
    QIDI Studio) gets
    `Metadata/custom_gcode_per_layer.xml`: `custom_gcodes_per_layer`, a
    `plate` per plate (`plate_info id` from 1), a `layer` per event
    (`top_z`, `type`, `extruder` from 1, `color`, `extra`) and the
    `mode`. Their G-code export leaves a colour change (type 0) out,
    so a change is a
    filament change (type 2, ToolChange) to the filament's own slot in
    `MultiAsSingle` mode, the slot the export adds for each filament
    changed to; they take the nearest layer,
    which a `top_z` at a layer's own top is. No printer G-code is written
    (the readers take the legacy `gcode` attribute only without `type`).
    When every plate's parts print with one filament, the slot a change
    adds is only the manual change's, and the project's
    `enable_prime_tower` is written off: the slicers would otherwise
    build a tower at their default `wipe_tower_x`/`wipe_tower_y`, which
    fell outside a 256 mm bed in real runs (Bambu Studio and QIDI Studio
    stop with -104), and a manual change purges in the printer's own
    filament-change code. Every family export also keeps relative
    extrusion valid: with `use_relative_e_distances` on (their default)
    and no `G92 E0` line in the layer change G-code, `G92 E0` is added to
    `before_layer_change_gcode` (OrcaSlicer refuses the project
    otherwise), but only where that G-code is the file's (mitcad#2211):
    the printer names no system preset of the export's own slicer, or
    its block lists a layer change G-code as differing; a preset of the
    slicer's own keeps its layer G-code and relative E. The slicers count filaments by `filament_diameter`
    (its number of entries), and with one entry a change becomes a
    colour change, whose G-code their export leaves out: a project of
    several slots always has an entry per slot. For a manual change on a
    printer without `change_filament_gcode`, the export writes M600
    there, guarded by `previous_extruder` so that the print's first
    filament does not stop, by the same rule as the layer reset
    (mitcad#2235): a printer naming a preset of the slicer's own keeps
    its change G-code unless its block lists it. A slicer's 3MF not put on the bed
    (`on_bed`) is centred on the plate as a whole (`center`), as the
    slicers take a project's positions as bed coordinates.
    Cura keeps such events only as post-processing scripts of the
    machine's settings, not in what its 3MF export writes per object: the
    export warns with each event's layer number to add there. A 3MF
    without a slicer warns that the events go with one. Object height
    ranges (per-object layer settings) are not filament changes and are
    not used for them.
  - *Preview.* `model_render`'s `print_colors` and the USDZ export's
    `print_colors` (opt in) cut the drawn or written triangles at the
    boundaries of the changes (`print_changes::band_mesh`: a triangle
    across a cut becomes a convex piece per band, new vertices on the
    cut, normals interpolated) and colour each band with its filament's
    colour, in place of the face appearances, which stay the design's
    for every other picture and file. Both take the same placement's
    schedule, layers and direction (`Document::print_colors`), so they
    agree; USDZ writes the first band as the mesh's material and each
    other band as a subset. Pauses change no colour.
  - *At planes and faces* (mitcad#1643). An event's place is a height or
    a reference (`at`: a construction or origin plane, a planar face) by
    the model's usual references, so it follows edits; its height is
    worked out each time it is needed, never stored: along the print
    direction from the lowest point of the body it is measured from (the
    face's own, the one named, else the plate's first) to the plane. The
    export measures in the 3MF's own placements (the turn onto the bed
    applied, each object from its own lowest point), the query and the
    print colours in the design's placement of the body; a plane not
    level in that orientation, gone, or of another component gives no
    height and the event is left out with a warning in words, never
    moved. Objects of one plate that stood at other levels in the design
    are said once per plate, as the conflicts are. The app's Send to
    Slicer edits the schedule in its Filament changes section and draws
    the bands and rings over the view from `filament_change_preview`.
- **Split for the print bed** (mitcad#2691,
  `core/model/src/features/split_for_bed.rs`, `document/bed_split.rs`): a
  feature that cuts a body larger than the printer's bed into pieces that
  fit it, joined by pins (parts of their own) or dovetails, built from the
  kernel's plane splits, primitives, extrusions and booleans; no kernel
  operation of its own. The printer's bed reaches the feature as the
  layer height reaches print-bridged holes: a value of the evaluation's
  environment (`Env::print_volume`) recorded as a read
  (`Read::PrintVolume`), so that a change of the printer splits again and
  the cache keeps the rest. Alike pieces are found by `rigid_copies` when
  plates are laid out, never stored: what no plate item names prints the
  first of them as many times as there are. By Plane (mitcad#3779,
  `split_for_bed/plane.rs`) cuts once at a plane reference instead,
  whether or not the body fits, and does not read the bed; its connectors
  stand at the user's point references along the plane's normal, and a
  point without material is left out with a warning placed at it, not
  moved.
- **Appearances** (mitcad#46, `core/model-base/src/appearance.rs`): physically
  based parameter sets (base colour, metalness, roughness, specular,
  transmission, IOR, coat, emission, opacity, and a texture for the base
  colour: an image file or one embedded in the design file, mitcad#53,
  with normal, roughness, metalness and occlusion maps and the set's
  source, mitcad#313, and a tint that multiplies the base colour image,
  mitcad#3712, applied by every view and export that draws the image;
  an embedded image is kept once per design by its
  SHA-256, shared in memory and in the file), and a class, the
  materials' (`core/model-base/src/material_class.rs`, mitcad#1102:
  Metal, General Plastic, FDM Plastic, Resin, Wood (mitcad#1552), Other; a library
  appearance's from its id, never written), by which the pickers offer a
  material's class first.
  The library is built into the model, the woods' and panels' texture
  sets with it (mitcad#2186: MitCad's own JPEG images, shipped once as
  files that the model reads when it first builds the library, mitcad#2218:
  `bin/textures`, `share/mitcad/textures` or `Contents/Resources/textures`
  beside the program, else the source tree's; listed as embedded images, laid by the `grain`
  projection along each face's longest side, `appearance::grain_axes`,
  which `app/render/GrainProjection.hpp` follows), and the metals'
  finishes (mitcad#8222: images the model makes itself, the turned ones
  laid around an axis by the `rings` projection, `appearance::ring_faces`,
  which `app/render/RingProjection.hpp` follows); a document's own appearances are
  in the definition state and the design file, changed by undoable
  commands that recompute nothing. Bodies refer to one by id, and so do
  single faces by topological name (a body attribute; the face's
  appearance overrides the body's and follows the face as other face
  references do). The shaded view uses the display colour (the base
  colour) of bodies and faces and draws a texture's base colour image
  with texture coordinates of its own (`app/view/TexturedBody.hpp`,
  mitcad#2186), the rendered view every parameter and the
  texture with all its maps (mitcad#314). View > Component Colors
  temporarily overrides body and face colours in the shaded and wireframe
  views with a stable colour per owning component (shared by its
  occurrences). This user preference does not
  change appearances, exports or the document. Enabling it leaves the
  rendered view; entering the rendered view turns component colours off.
  The colour is a slot of the component palette (mitcad#3134): the
  application's palette (Preferences › Appearance › Component colors: Default,
  pre-made ones for colour vision deficiencies, Custom) is a user
  preference, while the slot chosen for a component in the Browser is part
  of the design (`ComponentDef::color`, `set_component_color`, undoable,
  recomputing nothing); without a choice the slot is the component's place
  among the components. The Browser's bars, the timeline and its History
  list and search, Component Colors and the section caps all read it
  through `componentColorIndex` (`app/browser/ComponentColors.hpp`).
  Component Colors' grouping (mitcad#5523, a view setting:
  `ComponentColorGroups` there) can give each occurrence, top-level
  component or top-level occurrence a color instead.
- **Render settings** (mitcad#47, `core/model-base/src/render_settings.rs`):
  how the rendered view lights and shows the design, per document: the
  environment (a built-in studio or outdoor setup, or an HDR image), the
  background, the ground and the film (exposure, view transform), and
  the final render's output (mitcad#48: size, samples, time limit,
  denoising, transparency, file format), as sections of fields with
  defaults, so that more sections can be added and older files open;
  and the user's lights (mitcad#54: point, spot, area and sun lights,
  placed in the design or relative to the camera), a list changed by
  commands of their own and compared light by light. They are in the definition
  state and the design file (left out while they are the defaults),
  changed by undoable commands that recompute nothing, and compared field
  by field in the comparison of versions.
- **Analyses** (`core/model/src/document/analyses.rs`): section analyses
  kept in the definition state with a name, a plane reference, an offset,
  a flip and a light bulb; their commands are undo steps that recompute
  nothing. The plane is resolved at the marker when asked for (the
  `analyses` query), so a face's section follows the model by its name.
  One is shown at a time, so one plane cuts the bodies; the app cuts the
  view where the shown one says (`MainWindow::followAnalyses`), except
  while Section Analysis' panel previews its own. Print analyses
  (mitcad#620) are kept the same way with their bodies, a bed face and
  their settings; their overhangs, thin walls and estimate are worked out
  in Rust (`core/model-leaves/src/print_analysis.rs`, the `print_*` queries) on
  the bodies' `Kernel::triangle_mesh_faces` and `physical_properties`, with
  a bounding volume hierarchy of their own for the wall rays. On curved
  faces the mesh's rays only find the walls: those near a limit and the
  thinnest are measured on the exact faces (`Kernel::wall_measure`,
  `print_analysis/exact.rs`, `core/cpp/bridge/wall_rays.cpp`,
  mitcad#8036); Thickness Analysis and the Manufacturing Check use the
  same measure. The results are kept in memory by the bodies'
  shape versions and the settings. Their narrow gaps between bodies
  printed in place (mitcad#1519, `print_min_gap`) are a box test in Rust
  and the kernel's exact `measure_between` for the pairs left; for bodies
  that touch, the kernel's `face_separations` (the faces within the gap,
  pair by pair, with their normals, mitcad#1672) and Rust's choice of the
  faces that face each other across air. Draft analyses (mitcad#2166) are
  kept the same way with their bodies, a pull reference (a plane's normal
  or a line's direction, resolved at the marker through its occurrence as
  a section's plane), an angle and a mesh refinement (mitcad#6673; medium,
  the same meshes, when none is given); each triangle is
  classed by its draft in Rust (`print_analysis::drafts`, the
  `draft_analysis` query), and the app draws the classes with Print
  Analysis' overlay, shaded by their faces' normals and without a trace in
  the depth buffer, so that the bodies' edges draw over them as over the
  bodies (`DraftTriangles` in `app/view/PrintOverlay.cpp`,
  `app/view/DepthWrite.hpp`). The `draft_silhouette` query names the pull in
  the bodies' component for a Silhouette Curve that goes on from the analysis
  (`Document::draft_silhouette`, mitcad#8108). Minimum radius analyses (mitcad#2518) are kept the
  same way with their bodies, faces and a radius limit; each face's
  largest principal curvature and its place come from the kernel on the
  exact surface (`Kernel::face_curvatures`, OCCT's `BRepLProp_SLProps` on
  a refined grid inside the face, `core/cpp/bridge/min_radius.cpp`), the
  smallest radius and the faces under the limit are chosen in Rust (the
  `min_radius_analysis` query), and the app draws them with Print
  Analysis' marker and thin-wall triangles. Minimum distances
  (mitcad#2519) are kept the same way with two selections of picks (bodies, their faces, edges and vertices by
  name, components by their occurrences) and an optional clearance; the
  `minimum_distance` query (`api/min_distance.rs`) orders the pairs of
  picks by their placed boxes in Rust and measures them with the kernel's
  exact `measure_between` (through `AnalysisOps::pick_separation`, as the
  `measure` query places two selections) until no box is nearer than the
  distance found, keeping each pair's result by the picks' key of the
  measurement objects; the app draws the line between the closest points
  with Print Analysis' overlay. No kernel method of its own.
  Accessibility analyses (mitcad#2638,
  `document/accessibility_analyses.rs`) are kept the same way with their
  bodies, a direction or a plane (resolved at the marker as Draft
  Analysis' pull and a section's plane), a tool radius and the obstacles
  (every shown placement, or picked bodies and components); the faces are
  classed in Rust (`core/model-leaves/src/accessibility.rs`, the
  `accessibility_analysis` query) by rays, or with a tool radius balls
  swept along the approach, tested through a bounding volume hierarchy
  against the triangle meshes of the analysed bodies and of the obstacles
  placed in the design. The samples of a triangle share their work: the
  triangle that blocked the one before is tried first, and those near the
  ways of all its balls are looked for once (mitcad#7292). No kernel method of its own: the meshes
  (`Kernel::triangle_mesh_faces`, `Kernel::triangle_mesh`) suffice; the
  app draws the classes with Print Analysis' overlay. Interference
  checks (mitcad#2664) are kept the same way with their bodies (none:
  every body at the marker), but they are not drawn
  (`AnalysisDef::is_drawn`): never shown, leaving the shown analysis
  shown; the app runs one again when it is opened from the Analysis
  folder, through the `interference` query (the kernel's
  `interference_check`), as Inspect › Interference runs it
  (`CommandDef::keepsAnalysis`). Over a joint's range or a motion study
  (mitcad#7238) the bodies are placed as a study's playback places them
  (`document/checked_motion.rs`), the positions to measure are decided
  without a kernel in `core/model-leaves/src/motion_search.rs` (a span
  is ruled out by how far the pair can move in it, else halved; what is
  left is told; bodies that touch and only slide on each other all the way
  are told at once, mitcad#7642), and `core/model-api/src/interference_motion.rs` measures
  the exact shapes, pair beside pair. A kept check over a motion holds the
  design's state it was run on (`Document::checked_state`), which is the
  same after saving and opening (mitcad#7382: placements as the file gives
  them back, `assembly::reopened_placement`).
  The overlaps the design accepts as
  meant (mitcad#7242, `document/accepted_overlaps.rs`) are no part of a check:
  they are kept once in the design state, with a linked design's own on
  its link, and `model-api/src/accepted_overlaps.rs` judges each pair of
  any check by them (`judge`). An overlap's place is in the coordinates
  each body was made in; a linked body with one records how those lie in
  its own (`LinkedSource::made_at`, `LinkLook::made_at`), taken from the
  evaluation its shape comes from. Tolerance stacks (mitcad#7237,
  `document/tolerance_stack.rs`) are kept in the design as analyses too,
  not drawn: a chain of dimensions, picked (their picks follow renames and
  moves, and are marked gone where they are deleted) or typed as
  expressions, calculated by the `tolerance_stack` query. The query gives
  each row its nominal value and tolerance
  (`core/model-api/src/tolerance_stack.rs`), and a pure function the gap by
  worst case, root sum of squares and simulation
  (`core/model-base/src/tolerance_stack.rs`; the general tolerances in
  `iso2768.rs`, the fits in `iso286.rs`). Manufacturing checks
  (mitcad#7292, `document/manufacturing_analysis.rs`) are kept so too, with
  their bodies, the user's limits and a mold's pull: the
  `manufacturing_check` query checks each component by its Manufacturing
  Method
  (`document/manufacturing_method.rs`, a property kept beside BOM
  Structure, worked out where it is not chosen). The checks of a method
  are in `core/model-api/src/manufacturing_check/`, over measuring in
  Rust on the bodies' triangles, faces and flat patterns
  (`core/model-leaves/src/manufacturing/`) and the analyses there are
  already: Print Analysis' rays for walls, `design_review`'s print checks
  (`print_checks.rs`, one code for both), Draft Analysis' pull, the
  Accessibility Analysis' rays and the sheet folding's collisions. No
  kernel method of its own. The findings of a component are kept by the
  fingerprint of all they depend on, so that only what changed is worked
  out again; the application asks for one component at a time, each a
  model job. Thickness
  analyses (mitcad#2639, `document/thickness_analysis.rs`) are kept the
  same way with their bodies, a minimum, a maximum (left out: the
  Plastic Rules' `min_thickness` and `max_thickness`, read from the
  `plastic_rule` features before the marker) and a colour scale; the walls
  are Print Analysis' thin-wall rays with every ray kept
  (`print_analysis::thickness_map`: each triangle's shortest ray, and the
  surface in pieces each with its wall, finer where a triangle's samples
  differ), kept in the print cache per minimum so a new maximum casts no
  ray; the `thickness_analysis` query and `model_render`'s
  `thickness_analysis` overlay share them, and the app draws the pieces
  in their colours with Print Analysis' overlay, its thin walls, two
  markers and a hover that reads a piece's wall. No kernel method of its
  own. Symmetry checks (mitcad#3867, `document/symmetry_analysis.rs`) are
  kept the same way with their solid bodies, a plane mode (one plane
  reference, two parallel planar faces, two points) with every reference
  it needs and their occurrences, and a tolerance; unlike Draft Analysis
  the classes (symmetric, asymmetric, unique) are decided per face on the
  exact B-rep by a kernel method of its own (`Kernel::symmetry_faces`,
  `geometry/src/symmetry_check.cpp`: the mirror image's exact distance to
  the body, a free-form image matched with a body face of the same
  control net in another parameter order (mitcad#3950: the nets' point
  distances bound the surfaces' gap, the face's whole parameter rectangle
  or matching boundary curves bound the region), the coincident-face
  Boolean for what lies on the body, and
  parameter cells bounded by their control nets for the rest; a face it
  cannot certify is a failure in words), with `Kernel::face_centroid` for
  the two-face plane. A Mirror of components asks the same rules for a yes
  or no per plane within a limit of work (`Kernel::symmetric_plane`,
  mitcad#6117) and keeps the answers in the recompute's cache
  (`Cache::symmetry`), as mirrors of components are evaluated by every
  recompute. The classes are kept in the print cache by body
  version, placement, plane and tolerance, so the `analyses` query also
  reports a failed computation; the `symmetry_check` query groups the
  faces' triangles by class for the areas and the overlay. Surface type
  analyses (mitcad#5960, `document/surface_type_analysis.rs`) are kept the
  same way with their bodies and faces; each face's class (planar,
  cylindrical, conical, spherical, toroidal, spline, other) comes from a
  kernel method of its own (`Kernel::face_surface_types`,
  `geometry/src/surface_type.cpp`: the stored surface's type and, for a
  B-spline or Bézier face, the analytic surface within 1e-7 mm that the
  canonical surfaces' recognition of `geometry/src/canonical.cpp` finds),
  and the `surface_type_analysis` query (`api/surface_types.rs`) sums the
  exact face areas per class and groups the faces' triangles for the
  overlay; Measure titles its picks with the same types.
- **Point clouds and Point Cloud Deviation** (mitcad#2240;
  `core/model-leaves/src/point_cloud_files.rs`,
  `core/model/src/document/point_clouds.rs`, `api/point_clouds.rs`): a
  scan's points kept in the definition state as a reference item, not a
  body: a name, a light bulb, the occurrence it is placed in and a rigid
  placement there, a double-precision origin and the points from it as
  single-precision floats with optional colours (shared `Arc` slices, so
  undo copies nothing; base64 in the design file). The readers (PLY ASCII
  and binary, XYZ/PTS, CSV, even thinning) are Rust of our own. Point
  Cloud Deviation is a fourth analysis type kept as Draft Analysis is: the
  sampled points are taken into the body's coordinates and measured by
  the kernel on the exact faces (`Kernel::boundary_distances`, signed by
  `Kernel::points_inside` for a closed solid; with some faces or for the
  worst points' nearest points the new `Kernel::boundary_nearest`, OCCT's
  `BRepExtrema_DistShapeShape` against a compound of the faces), the
  statistics computed in Rust, in chunks that report progress and stop on
  a cancel. The app draws the clouds as OCCT point arrays placed by their
  transform (`view/PointCloudView.cpp`) and a deviation's coloured points
  with Print Analysis' overlay and legend; the points a deviation did not
  measure stay drawn, dimmed (mitcad#2265). A cloud's occurrence path
  follows its component to another parent (`DocState::follow`). The
  `.serp` and `.solidcraft` imports map their files' clouds to these
  items. The point cloud tools (mitcad#2516;
  `core/model-leaves/src/point_cloud_tools`, `document/point_cloud_tools.rs`)
  are Rust of our own on plain points: a k-d tree, rigid matching (Horn's
  closed form for point pairs, a rough start by the main axes, iterative
  closest points against a `Target`: another cloud, a mesh's triangles in
  a tree of their boxes, or a body's exact faces through
  `Kernel::boundary_nearest`; the matching a mesh Align shares), the
  filters, and the reconstruction (normals by local covariance oriented
  along a minimum spanning tree, a signed distance from their tangent
  planes on a grid, marching tetrahedra). Align changes the cloud's
  placement, Filter adds a cloud, Reconstruct adds a base feature holding
  the mesh body (`Kernel::triangle_body`). Survey-scale clouds
  (mitcad#3363; `core/model-leaves/src/point_cloud_store.rs`,
  `point_cloud_tools/terrain.rs`, `document/point_cloud_terrain.rs`): the
  readers stream a file from its path in bounded batches (a PLY once, a
  text file twice), thinning while they read or, with All Points, writing
  every valid point into a point data file of the cloud's own: chunks of
  65536 points, each from its own double-precision origin as f32 with its
  box, and a display sample (every 2^k-th point) beside them. The design
  file records the file (`data`: id, count, size, box), saving links or
  copies it into `<design name>.points` beside the design before the
  design file is written, and opening finds it there. The view and the
  sampled tools (Align, Deviation, Reconstruct) work on the display
  sample; a crop-only Filter, Extract Contours and Terrain Volume read
  the chunks one at a time (only those whose box meets their region), so
  nothing holds the whole scan in memory. The terrain is a height grid of
  the user's cell (mean elevation per cell, small gaps filled from their
  neighbours): marching squares between the cells' middles give the
  contours, which go into sketches on horizontal planes as lines; the
  volumes above and below a datum are the cells' heights times their
  area inside a polygon boundary, or inside closed sketch profiles seen
  from above (mitcad#3434: the profiles' loops through their sketches'
  frames into the design, holes left out). Every copy of a cloud's
  `data` record holds its file in the process, the file in the point data
  folder open with a shared lock (`std::fs::File::try_lock_shared`, hence
  `rust-version` 1.89); `point_cloud_store::sweep` removes the folder's
  files that no process holds, no autosave of the recovery folder names
  and that this process released or are older than an hour, and the
  application sweeps at its start, after a design closes or is replaced
  and at its end, so an unsaved survey scan leaves no gigabytes behind.
- **Continuity Analysis** (mitcad#2521; `api/continuity.rs`,
  `geometry/src/edge_continuity.cpp`): an inspection that keeps nothing.
  The `edge_continuity` query takes each body where it is placed and asks
  the new `Kernel::edge_continuity` family, which samples each edge on
  the exact geometry through its curves on both faces (OCCT's
  `BRepLProp_SLProps`): the gap, the angle between the normals and the
  difference of the normal curvatures across, and the class each edge
  reaches (G0, G1, G2) within the tolerances. The answer carries each
  edge's sampled points in design coordinates; the app draws them as
  polylines in the classes' colour roles beside the command's preview
  (`OcctViewer::setPreviewEdges`).
- **Check Geometry** (mitcad#3113; `api/check_geometry.rs`,
  `geometry/src/geometry_check.cpp`): an inspection that keeps nothing.
  The `check_geometry` query asks the new `Kernel::check_geometry` family
  for each placed body: OCCT's checker (`BRepCheck_Analyzer`, its
  statuses kept per sub-shape, not only counted as the import's check
  does), its non-destructive self-interference check
  (`BOPAlgo_ArgumentAnalyzer`; a cancel stops both on all their threads,
  and the distances of the gaps, mitcad#7907) and the geometry's own
  passes (free-edge loops as the surface features find them, gaps between
  free edges, fans of faces at a vertex, edge and face sizes, edge use
  across faces, signed volumes, and folds of a face's surface sampled
  over its parameter range, which OCCT's checker does not look at,
  mitcad#3307; the faces' areas are the ones the body keeps, and the
  volumes the analysis library's, each on all cores, mitcad#7461). With
  several bodies, `Kernel::check_gaps_between` measures
  the gaps between free edges of different bodies, each placed by its
  placement (by location, or a mapped copy of the edge), by the same
  sweep as the gaps within a body (mitcad#3307). Each finding names what it is about:
  faces, edges and vertices by their topological names, and free edges,
  which have none, by their opening as Patch and the view name them
  (`OpeningName`, `FreeEdgeName`), so the answer's notice `places` paint
  them; the app lists the findings as result rows that paint their places
  and frame their boxes (`commands/CheckGeometry.cpp`), the query running
  as a model job, whose Cancel stops the body's check or the gaps' that
  runs and starts no other (mitcad#7139).
- **Surface quality analyses** (mitcad#2517;
  `core/model/src/document/surface_analyses.rs`,
  `core/model-leaves/src/surface_analysis.rs`, `api/surface_quality.rs`): Zebra,
  Curvature Map, Isocurve Analysis and Environment Map are four more
  analysis types kept as Draft Analysis is, on bodies or on faces of
  bodies (face references that follow the model). The kernel gives the
  faces' mesh with each vertex's outward normal and exact principal
  curvatures from the fundamental forms (`Kernel::surface_samples`) and
  their u and v iso curves trimmed to the faces with the normal curvature
  along them (`Kernel::face_isocurves`; `cpp/bridge/surface_quality.cpp`);
  Rust works out the Zebra's stripes (isophotes from a direction, each
  triangle cut along the stripes' borders) and the curvature values, in
  the `surface_analysis` query, kept in the print cache. The app draws
  them with Print Analysis' overlay and legend: the stripes and the
  vertex-colored triangles unlit, the curves as lines; an Environment
  Map's faces go in a layer of their own, the only one that takes the
  view's environment texture (OCCT's sphere-mapped reflection by the
  camera's direction), set to the picture only while one is shown.
- **Image references** (mitcad#782;
  `core/model/src/document/image_references.rs`,
  `core/model-base/src/image_header.rs`, `api/image_references.rs`):
  pictures kept in the definition state with a name, a plane reference
  resolved at the marker as an analysis' is, a centre, angle and flip in
  the plane's frame, the size of a pixel, an opacity, a light bulb and
  the image file's bytes (an `ImageData`, saved base64 in the design
  file). The model reads only the files' headers (size and resolution;
  a HEIF file's size as shown, after its rotation and crop, mitcad#850);
  the app decodes the pictures (`view/ImageFile.*`: Qt's readers, HEIF
  through the operating system's decoder, `view/HeifDecoder.*` behind
  `platform/PlatformHeif.hpp`: ImageIO on macOS, WIC on Windows, the
  distribution's libheif loaded at run time on Linux, looked for only
  when a HEIF file is decoded, mitcad#1304; libheif and libde265 from
  vcpkg instead in builds with `MITCAD_HEIF`), embeds a HEIF file it
  inserts as a PNG file of the upright image, and draws them as textured
  quads by the
  corners the `image_references` query gives
  (`MainWindowImageReferences.cpp`, `view/ImageReferenceView.cpp`).
  `model_render` draws them, and the decals, with the core's own
  decoders and renderer (mitcad#7204, `preview/images.rs`).
  Their commands are undo steps that recompute nothing.
- **Decals** (mitcad#2244; `core/model/src/document/decals.rs`,
  `api/decals.rs`): images on faces, kept in the definition state beside
  the image references with the same embedded image storage, a face
  reference followed by its topological name at the marker, a centre,
  angle and flip in the face's coordinates (a planar face's plane frame
  with its normal out of the material, a cylindrical or conical face's
  development, `mitcad_model::developed`, as sketches on curved faces
  have it), a width and height (Lock Aspect), an opacity and a light
  bulb. The model works out each decal's grid on its face (points,
  normals and the image's coordinates, the `decals` query's `mesh`) and
  the triangles of it on the face, cut at the face's edges (mitcad#2266,
  `decals/cut.rs`); the app draws those triangles as a lit, blended,
  depth-tested textured surface
  (`MainWindowDecals.cpp`, `view/DecalView.cpp`) and hands the same
  triangles to the renderer as a body of its own with the image as its base colour
  by texture coordinates and its alpha as the surface's
  (`render/RenderDecals.*`, `MaterialData::textureAlpha`). Their commands
  are undo steps that recompute nothing.
- **Annotations** (mitcad#702, grown from the measurement objects of
  mitcad#649; `core/model/src/document/annotations.rs`,
  `api/measurements.rs`, `api/annotations.rs`, `iso286.rs`): dimensions,
  leader notes, datum labels and feature control frames kept in the
  definition state with a name, a colour, a light bulb, a group, a kind
  (distance, angle, offset, axis or centre distance, radius, diameter;
  the leaders note, datum and frame: a letter, an ISO 1101 tolerance whose
  rules Rust checks, a frame under a dimension), one or two picks as the
  `measure` query's selections (topological names with their
  occurrences; a note's pick also a sketch's curve or point with its
  place along the curve, resolved where the sketch solves without the
  kernel, `api/annotation_sketch_picks.rs`, mitcad#5780), the
  plane they lie in (a direction or a picked plane), the dimension line's
  and the text's places relative to the picks, a format and a tolerance
  (ISO 286 fit codes computed in Rust); their commands are undo steps
  that recompute nothing. Each is measured at the marker whenever the
  `annotations` query asks (the kernel's measures and
  `mitcad_model::measure_axes`), and laid out in Rust in its plane: extension and
  dimension lines, arcs, arrows, the text's place and direction, the
  value in words ISO 129 style; a pick that is gone gives an error
  instead, and the annotation stays. Since mitcad#894 the texts' height is
  the design's, in millimetres (set, or Auto from the ISO 3098 series by
  the size of what is annotated), a new annotation's colour is `auto`
  (the background tone's annotation colour; the old rotating defaults read
  as Auto), and a length's automatic dimension line lies outside its
  bodies' extent in its plane, stacked outside parallel lines, all worked
  out in Rust from the picks' bodies' boxes and planar faces kept with
  the measured picks. The app projects the layout, keeps
  the text readable within its plane (ISO 129-1), sizes the text and
  arrowheads by the model's height on screen and paints it with QPainter
  (`app/view/MeasurementDrawing`, `MeasurementOverlay`, which also takes
  clicks and drags on the texts and lines), in snapshots rendered
  offscreen at a larger size (`OcctViewer::snapshot`, OCCT's
  `V3d_View::ToPixMap`; all, or one group; File › Export Turntable's frames,
  mitcad#2523, through a turned camera by `OcctViewer::snapshotFrom`,
  without annotations, made into a video by the user's FFmpeg program;
  since mitcad#3840 its frames can also play an exploded view or a motion
  study, the window posing the shown bodies before each frame through
  `TurntableContentHost`, `view/TurntableAnimation.hpp`, as their playbacks
  pose them, and framing them by `turntableFramingAt` between fits at
  several places, widened where a frame's posed bodies need more
  (`turntableWidened`, mitcad#4581); its dialog's Preview, mitcad#5433,
  runs the same job in preview mode, putting each frame's camera on the
  live view at the frame rate (`view/TurntablePreviewView.cpp`) and the
  start camera back, and its Quality sets each encoder's arguments;
  View › Turntable, mitcad#3249, turns the live view by the same camera,
  `turntableCamera`, at each frame, `view/LiveTurntableView.cpp`)
  and over Render Image's image;
  the Annotations window lists and edits them (`app/view/AnnotationsWindow`).
  Since mitcad#902 hole callouts (`api/hole_callouts.rs`) are annotations
  whose text the model writes from the hole's feature with the exported
  drawing's engine (`compose::hole_callout`, in ISO 129-1's symbols),
  counting the copies patterns made of the hole on its body by their faces'
  names, with the circle their axes lie on for a drawing's callout
  (mitcad#6706, `mitcad_model_drawing::hole_words`), a copy of another size
  with the sizes its pattern, or its table's row, built it with
  (mitcad#6723, mitcad#6730, `Document::copied_hole`, which also tells the
  `threads` query where a copy's thread was scaled whole and which values
  it was built with, mitcad#6736; a pattern keeps the faces it cuts a
  tapering cosmetic thread's cone into in its `threaded_walls`, as a tapped
  hole does, whose bore before its thread, and its copies',
  `Document::threaded_bores` gives CAM, mitcad#7246; so do a Thread feature
  and a pattern or mirror that repeats one with the walls of holes any thread
  took, and the bores follow their bodies' moves and derives, mitcad#7247,
  and the scales after the thread, `FeatureOutput::moved` keeping a Scale's
  too, mitcad#7248 (`body_history.rs` follows a wall through them, and
  through joins and copies, and gives the one size a thread has in a body
  scaled after it, mitcad#7249; the bores take every way a wall came to its
  body by, one from each body that had a piece of it before a join,
  `BodyHistory::ways`, a Combine keeping where it read the tools of other
  components, mitcad#7251, and Find Bolts of a simulation follows the shanks
  of modelled threads by them too, `document/simulation_bolt_finder.rs`,
  mitcad#7252),
  `Document::wall_threads` giving CAM each wall's thread at its copy's size;
  a thread feature it repeats is cut at the size each copy takes,
  `ThreadScale`, mitcad#6741; the faces it puts a cosmetic thread on by their
  places are in its `placed_threads`, mitcad#6742, each with what its copy
  was scaled by, mitcad#7129, which print appearances read too, mitcad#6744; the faces a repeated thread makes at a copy they
  know by the thread's role in the names the pattern gives them,
  mitcad#6746);
  leaders report which end of their text the leader meets and end in a
  dot on a face; a plane's extension line starts at the picked face's
  own outline (`MeasuredPicks::outlines`); default places are in text
  heights. The app paints the reference look: the bundled technical
  lettering (an ISO 3098 type B style font, a file loaded at run time, LGPL-3.0 with the font
  exception), crisp lines on the pixel grid, arrowheads in the
  annotation's plane, the text to the design's scale above a floor on screen
  (no ceiling since mitcad#1168; a leader's landing in proportion to
  its text as drawn),
  selection and hover as a recolouring only (since mitcad#6677 with the
  selected one's picks outlined in the view, no face filled), Auto's ink chosen over what
  lies behind (the view's frame grabbed once the camera rests,
  `MeasurementBackdrop`; lines and terminators piece by piece, text and
  frames one ink each; no casing or halo), and
  pictures in the tone of their own background. Since mitcad#1097
  `add_annotation` with `"preview": true` returns the annotation as the
  `annotations` query will list it once added, laid out after the others
  by the same code (`Document::annotation_to_add`, `laid_out` with the
  annotation to add), and stores nothing; the Make tabs' Annotate panels
  draw it dimmed before Add (`CommandDef::acceptPreview`,
  `OcctViewer::setMeasurementPreview`).
- **Drawings in the design** (mitcad#707, `core/model/src/drawing/def.rs`,
  `document/drawings.rs`, `api/drawings.rs`): drawings kept in the
  definition state in the root's and components' Drawings folders, each
  sheets of views (base, projected, section, detail, auxiliary (mitcad#5184); breaks on any) with
  their places, scales, styles and subjects, and nothing computed. The
  state holds them shared (mitcad#4731, `drawing/shared.rs`,
  `SharedDrawing`: a reference-counted pointer, changed copy-on-write), so
  an undo step, undo, redo and a clone of the state copy pointers, and a
  command on one drawing leaves the others shared with the undo step;
  state equality takes the same pointer as the same drawing without
  reading it (drawings held apart, such as a design read again, are
  compared by content). `Document::set_drawing` takes the drawing held as
  it is as no change, finds what else changed part by part
  (`Drawing::changes_from`: each sheet, and the rest) and checks only those
  parts with the rules over the whole drawing (`Drawing::check_changes`);
  the design file stores the drawing itself, as before. A drawing holds
  its sheets shared too (mitcad#4828, `SharedSheet`; both are
  `Shared<T>`), so a command clones a drawing by pointers and copies only
  the sheet it changes: the pointer is the sheet's content token, and
  `set_drawing` neither compares nor checks again (nor copies for the
  local sections' relink) a sheet that is still the old one's pointer.
  The undo, redo and Recompute All paths compare the drawings by pointer
  only (`DocState::same_with_drawings_held`, `evaluates_alike`), never by
  content. The model-wide passes (a parameter's rename, the body paths'
  follow, Replace Component, Reparent Occurrence; Convert to Derived's
  rewrite keeps a drawing it does not change) change a drawing, and a
  sheet of one, on a copy kept only when something changed
  (`Shared::change`, `Drawing::change_sheets`), so what they leave alone
  stays the pointer it was. Those that rewrite what a drawing names of
  the model (a body, the occurrence that places it, a face, an edge, a
  feature), and the copy of a component's drawings, go through one list of
  those places, `core/model/src/drawing/model_refs.rs` (mitcad#6460:
  views and their picks, local section depths, hatching, links between
  views, cut sheet parts and their marks; `Drawing::change_model_refs`),
  whose functions take the definitions apart without `..`, so that a new
  field does not compile until it is said there whether it names the
  model. Their
  commands are undo steps that recompute nothing; the design file and the
  comparison of versions keep and list them; a component's drawings are
  copied with it (`DocState::copy_drawings` in `copy_component_mapped`),
  with the parameters and tables their dimensional constraints, texts and
  drawing sketches read (`DocState::copy_parameters`, mitcad#6726,
  mitcad#6731), and go with it. The `drawing` query works a sheet out at the marker: each
  base view's subject in the drawing's component's coordinates, projected
  by `Kernel::project_view` (no kernel method of their own) and kept in
  the document's projection cache (`mitcad_model_drawing::ProjectionCache`, by shape
  versions, placements and the view's spec; a projection that failed is
  remembered there too and not asked again until that changes, and
  `drawing_pick` keeps each view's pick candidates there by its bodies,
  spec and projection, its hidden and tangent lines near a pick projected
  from the bodies there alone, `api/drawing_annotations/pick_cache.rs`,
  mitcad#4888, kept with their grid, and a build a cancel stopped kept
  for the next to go on from, mitcad#5041); details and breaks are cut
  in Rust in the view's plane (`core/model-drawing/src/clip.rs`), shaded views from
  `Kernel::face_meshes`, their triangles painted in a visible order worked
  out in Rust (`core/model-drawing/src/shade_order.rs`, mitcad#5141: each
  pair that overlaps on paper compared where it overlaps, pieces cut where
  the order runs in a circle); a view's hidden and tangent edges chosen per
  body (`DrawingView::body_edges`, mitcad#5158) project the view with them
  where any body wants them and keep each body's own by the lines' `source`
  (`compose::BodyLines`); the bodies and occurrences a view alone hides
  (`DrawingView::hidden_placements`, mitcad#6258) are taken out before it is
  projected and kept beside it (`Evaluated::view_listed`) for its Bill of
  Materials and its annotations; a view at the sheet's scale
  (`DrawingView::sheet_scale`, mitcad#6965) follows
  `DrawingSheet::title_scale_view`'s, which `settle_sheet_scale` also writes
  into its own `scale`, and a view at another says it in its label
  (`off_sheet_scale`); a scale chosen for the sheet itself
  (`DrawingSheet::chosen_scale`, mitcad#8198) stands in for that view while
  the sheet has none and is given to it by `choose_scale`; threads are drawn by ISO 6410 before that (in
  each view whose own `DrawingView::thread_symbols` is on: off by default
  in new isometric and shaded views, which keep the kernel's lines,
  mitcad#4690) and
  details smaller than the pen simplified when the view is drawn
  (`core/model-drawing/src/convention.rs`, mitcad#1112; a thread's crest
  and end lines carry its body's `source`, so a view's line style for the
  body draws them, its roots none, mitcad#4573; a dimension picks a
  thread's lines as `Drawn::Thread` on its threaded face, resolved from
  the `threads` query on every draw, `api/drawing_annotations/thread_picks.rs`;
  a cosmetic thread the convention leaves out because its face does not fit
  it is a `convention::ThreadMiss`, said as the view's warning where its
  lines still show after a detail's circle and the breaks, mitcad#4628); the sheet is drawn by the export's
  `compose::render` (`core/model-drawing`), its pens' widths the drawing's
  Line Widths (`sheet::LineWidths` from `DrawingDefaults::line_widths`,
  carried on `Sheet::widths` to every writer and the query's `pens`,
  mitcad#4683). At full-sheet zoom, `DrawingSheetView::sheetPen` preserves
  a center mark's weight relative to its outline (mitcad#4258). A base view's subject can be
  a sheet-metal body's Flat Pattern (mitcad#2280, `Subject::FlatPattern`,
  `api/drawing_flat.rs`): the view projects the pattern's developed solid
  (`Document::developed_flat_pattern`, its evaluations kept per body in
  the document's flat cache, each side apart; a flipped view, mitcad#4696,
  `flipped`, takes the other side of the body's Seen From through
  `Document::developed_flat_pattern_seen`; a view turned to its other side,
  by Flip or by the body's Seen From, mirrors its details' circles, breaks
  and annotations' places with the projection, mitcad#4781,
  `FlatFlipOps` in `api/drawing_annotations/flat_flip.rs` and
  `annotate::mirrored_with_view`, and what is drawn in it and its local
  sections, mitcad#4827, `SketchItem::mirrored`, `LocalSection::mirrored`;
  another fixed panel turns and moves the blank in the view, or lays it
  mirrored where its frame sees the other side of its chart, worked out
  from the new fixed panel's place before and after,
  `Document::flat_pattern_with`, and its details, breaks, annotations,
  drawn items and local sections follow, `FlatFlipOps::fixed_panel_moves`;
  the pattern's frame looks at the surface Seen From names from outside the
  sheet, mitcad#4967, `FlatPatternDef::seen_side`, an item saved before
  given that frame by its next edit with its views' contents carried
  mirrored; a Flat Pattern view has no projected, auxiliary or section
  views, so its details alone share its coordinates; an auxiliary view of
  it is refused before an edge is picked on it, mitcad#5235)
  in place of the body, its direction taken
  from the pattern's frame whenever the sheet is worked out
  (`DrawingFlatOps::current_sheet`; in the body's own component's
  coordinates for one placed with its occurrence, mitcad#7661,
  `ViewFrame::Component` and `DrawingFlatOps::flat_shown`, so that neither
  a flip nor a moved occurrence shifts the blank on the sheet), and adds
  the bend lines as edges of
  their own kind (`ViewEdgeKind::Bend`, thin in two patterns) with their
  notes (`PlacedView::notes`); its picks, holes and line styles are of the
  developed solid (`Shown::flat`), a bend line a pick of its own
  (`ViewPick::bend`). A view's place is where the component's
  origin lies on the sheet, so views in line share a coordinate. The
  application paints the query's groups with the query's pens (the
  writers' line widths) in a sheet view of its own
  ([app/COMMANDS.md](../app/COMMANDS.md), "Drawings"), each text
  stretched to the `width` the layout measures it (Helvetica's advances,
  `sheet::text_width`, mitcad#4412), whatever font the platform gives for
  Helvetica, so that texts laid out one after another (a value and its
  tolerance stack) stand on the screen as in the PDF. Annotations on
  views (phase 2, stored in `core/model/src/drawing/annotate_def.rs`,
  laid out by `core/model-drawing/src/annotate.rs`,
  `api/drawing_annotations.rs`)
  keep picks of model topology (a body, its occurrence, an edge or a round
  face by its topological name): a click is matched in Rust against the
  bodies' named edges and faces as the view projects them
  (`Kernel::edge_geometries`, `Kernel::face_geometries`, kept per shape
  version in the same cache), and each pick is found again by its name
  whenever the sheet is drawn, so the annotation follows the model or is
  marked broken. Where two edges a view draws cross is a pick of both
  (`ViewPick::crossing`, mitcad#4626: the second edge and which of their
  meetings, by the way one crosses the other), worked out in the view's
  plane from both edges whenever the sheet is drawn
  (`api/drawing_annotations/edge_crossings.rs`). A circle or an arc drawn in a view is a pick of a
  dimension by its id (`Drawn::ViewArc`, mitcad#6705), found again where
  its own references take it (`api/drawing_annotations/view_arcs.rs`). A
  line's or an arc's points drawn in a view keep such
  picks too, those their clicks snapped to (`SketchItem`'s `refs`,
  mitcad#3323), and are drawn where the picks are found again; a hatch
  drawn in a view is the area of the view's visible edges and its own
  lines and arcs around its point, found by the sketches' region finder
  (`api/drawing_view_sketch.rs`). Their values are written by the model annotations'
  engine (`api/annotations.rs`, mitcad#702) and laid out on the sheet in
  paper millimetres relative to their picks. Weld symbols (mitcad#2350)
  are such annotations, laid out by `core/model-drawing/src/weld.rs` by
  ISO 2553 or AWS A2.4 as the drawing's standard says;
  `api/drawing_welds.rs` proposes them from BUILD's joints
  (`build_junctions`), finding each joint's edge among the bodies the
  view shows (members side by side: the runs of each one's edges on the
  other, mitcad#2379). Edge break symbols (ISO 13715, mitcad#3793) are
  such annotations too, kept as signed limits in the drawing's length
  unit (`core/model-leaves/src/drawing/edge_break_def.rs`) and laid out by
  `core/model-drawing/src/edge_break.rs` whatever the drawing's standard.
  A view sees what it shows
  (mitcad#717): a section what lies behind its plane, and the planar faces
  its plane cuts (their cut edges, matched in Rust against the projection's
  cut faces); a detail and a broken view the parts of edges they show; of
  picks as near, the one the projection draws visible, then the one nearest
  the eye; a pictorial view measures aligned dimensions in 3D and refuses
  foreshortened ones. The silhouettes of curved faces (mitcad#1909,
  `Kernel::face_silhouettes`, kept per body version and view direction,
  `api/drawing_silhouettes.rs`) are picks too, kept as the face and a
  point of the outline in its body's coordinates, found again as the
  face's outline nearest that point; a pick's `extreme` direction makes
  it the point of its curve furthest that way, so an overall size to the
  top of a curved outline follows the model. A view may also bring in the model's own
  annotations it sees square on (mitcad#1406, `model_annotations`): the
  model lays them out (`api/annotations.rs`, `model_items`), and the view
  draws each, once per sheet, as an annotation of the drawing's engine
  made from the model's measured points and words, not stored; one kept
  as the drawing's own becomes a stored annotation with picks of its own
  (`kept_from`). Tables (phase 3, `drawing/tables_def.rs`,
  `core/model-drawing/src/tables.rs`,
  `api/drawing_tables.rs`) are annotations of a view too: a hole table
  (`Kernel::round_holes` of the bodies it shows, seen end on) and a parts
  list (the view's occurrences counted per component, the `parts_list`
  rows' and properties' words) are worked out whenever the sheet is drawn
  and drawn in Rust; balloons take their numbers from the sheet's parts
  lists. Sheet templates (phase 4, `drawing/template_def.rs`,
  `core/model-drawing/src/template.rs`,
  `api/drawing_templates.rs`) are data: a frame, a title block's lines
  and fields with names in braces, a revision table (its columns' headings
  and widths its own or MitCad's, mitcad#5159; above the title block or in
  the frame's upper right corner, mitcad#6259), the frame's zones when it
  has them (mitcad#6959, `drawing/zones.rs`: ISO 5457's or ASME Y14.1's
  fields by the sheet's size); built in (JSON files
  compiled in), or files in the user's and the project's library folders
  (beside the materials and print profiles), read and written by the
  model; a sheet keeps a copy of its template, and its fields are filled
  in from the design (properties, materials, the mass from the bodies'
  volumes) whenever it is drawn. A drawing's revisions are rows of the
  drawing itself. Its notes, texts and title block fields may refer to
  the design's parameters as `{param:Name}` (mitcad#2483,
  `drawing/parameter_text.rs`): only the reference is stored, the value
  is filled in whenever the sheet is drawn, a rename rewrites the
  references with the configurations' (`Document::apply_inner`), and a
  reference to a parameter the design lacks stays as written with a
  warning. A cut sheet (mitcad#853, `drawing/cut_sheet_def.rs`,
  `core/model-drawing/src/cut_sheet.rs`, `api/cut_sheets.rs`) is a
  drawing of its own kind: its parts are bodies seen along a planar
  face's normal at 1:1, their outlines the bodies' silhouettes worked out
  in Rust from the kernel's hidden-line projection, its visible and
  hidden lines alike (the regions they bound classified by segment
  crossings through the body, mitcad#4235), written as
  DXF and SVG for cutting; B-spline edges come through the projection
  as B-splines (`ViewCurve::Spline`) and are written as the curves they
  are (`core/model-drawing/src/bspline.rs`). Its plasma program
  (mitcad#2553, `api/cut_sheets/cutting.rs`, `core/cam/src/sheet_cut.rs`)
  takes the parts' loops moved half the kerf off the material once, as
  the exports do, orders them in the `mitcad-cam` crate (each loop after
  the loops inside it), adds lead-ins in the scrap and writes grbl 1.1
  G-code for a plasma torch; the layout's problems are found first and
  refuse the program. A nest (mitcad#3362, `cam/nest.rs`,
  `document/cam/nest.rs`, `api/cut_sheets/nest.rs`,
  `core/model-drawing/src/nesting.rs`, `docs/cam.md` "Nest Parts") lays
  parts out on stock sheets for a router: the parts' outlines as a cut
  sheet's, their thickness and grain read in the api, the packing on the
  true outlines in Rust; the layout is kept with the design's CAM, not
  worked out again on reading, and each sheet's milling setup machines the
  copies where the layout places them (an input picked on a part's source
  moved to each copy on the sheet). The job's PDF has a page per sheet.
  A cut sheet is nested by the same packing engine (mitcad#7222,
  `api/cut_sheets/packing.rs`), on the paths of its cuts and into the holes
  of other parts, and what does not fit goes on to further cut sheets in the
  same undo step. Each part's kerf comes from one place
  (`api/cut_sheets/kerf.rs`): its own Sheet Rules' or the sheet's own value.
- **Parameters as CSV** (mitcad#666, `core/model-leaves/src/parameters_csv.rs`,
  `document/parameters_csv.rs`, `api/parameters_csv.rs`): MitCad's
  parameter table and the `.f3d` application's parameter table CSV are
  read and written in Rust; the queries and the command carry the CSV
  text, and the app only reads and writes the file (Edit Parameters'
  Import and Export). An import works on a copy of the definition state
  row by row in dependency order, as the `.f3d` import does, and is one
  undo step; its preview runs the same rows on a copy that is dropped.
- **Parameter groups** (mitcad#2180, `core/model-leaves/src/parameter_groups.rs`,
  `document/parameter_groups.rs`, `api/parameter_groups.rs`): user
  parameters are organized in groups nested by path (`Cabinet/Doors`),
  kept in the definition state beside the parameters' form properties
  (the paths, also of empty groups, and each grouped parameter's), saved
  with the design and undone like it; no group command recomputes. Edit
  Parameters builds its group rows from the `parameter_groups` query.
- **Typed parameters and parameter forms** (mitcad#2691,
  `docs/parameter-forms.md`, `core/model-leaves/src/parameter_forms.rs`,
  `document/parameter_forms.rs`, `api/parameter_forms.rs`): a parameter's
  type is a limit of the expression table (`ParamType` in `core/expr`),
  as it changes values; published flags, labels, help, widgets, value
  labels and pictures, conditions and formulas are the definition state's
  `parameter_forms` (replacing the favourites) and the parameter groups'
  properties. The `form` query works the design's form out of a state
  only, so that a component's form can be made from its source design.
- **Components** (`core/model/src/assembly.rs`): structure is in the
  definition state, not on the timeline, though features can create
  components. Occurrences belong to a component, so sub-assemblies are
  shared and world placements are paths from the root. One timeline;
  occurrence moves on it are placement changes. Lookups grow with the
  occurrences, not with their square (mitcad#3721, a component pattern
  of thousands of copies): `Assembly::occurrence` goes through an index
  of the occurrences' places by uid. That index checks each place it
  gives, because `Assembly::occurrences` is a public list that commands
  change in place, and it is made again when it is out of date. A walk
  through the whole tree (`instances_at`, `links::first_path`) takes
  every component's occurrences at once (`children_by_parent`). A
  pattern's sync and evaluation find the copies by source and step
  (`pattern_copies`), a Pattern at Points' by source and target
  (`point_copies`, mitcad#3760: a map whose hash equal point references
  share). `Document::component_bodies` reads the result's
  bodies by component (`Recomputed::owned`, kept with `owners` by
  `own`/`disown`). A preview's and a drag's moved occurrences
  (`Document::moved_placements`) and an explode's walk
  (`Document::bodies_below`, one for both parts of a played frame,
  `explode_frame`) do the same (mitcad#6623), as they are asked for at
  every mouse move and frame. In the same way a body's stored name is one
  lookup (`Document::body_name`), and what a delete reads of the
  parameters in use is gathered once for all it deletes
  (`DocState::remove_features`). Move/Copy stores a move
  of a picked occurrence in its parent, wherever that parent is: the
  active component, an ancestor of it, or a component in another branch
  (mitcad#3196), the active component staying active (`MoveTarget.cpp`).
  A feature refers only to
  geometry of its own component, except joints (below) and a sketch's
  plane and projections, which may name another component's geometry
  through an `OccurrenceLink` (mitcad#100, `core/model/src/links.rs`):
  the occurrence paths from the root to both components, resolved at the
  sketch's point of the timeline (`placement(target)⁻¹ ·
  placement(source)`; the cache keys on those placements and the other
  component's bodies, `Read::Placement`, `Read::BodyIn`). A profile
  reference may carry one too (mitcad#3553, `ProfileRef::link`): a
  feature then takes the closed regions of another component's sketch,
  the sketch evaluated in its own component and its frame moved into the
  feature's coordinates (`EvalContext::linked_sketch`); the feature and
  its bodies stay in their component, and the link counts as a reference
  for the design policy (`FeatureDef::profile_links`). A Sweep's or a
  Loft's region of a linked sketch given without one gets the link its
  path has for the sketch, when it is added, edited or opened
  (`document/profile_links.rs`, mitcad#7083). A feature's direct
  references through such links, each the used feature with both
  occurrence paths (`core/model-commands/src/geometry_links.rs`, mitcad#3288), are
  the timeline's `geometry_links`, which the Browser marks on both ends'
  rows. The `dependencies` query (`core/model-commands/src/document/dependencies.rs`,
  mitcad#5752) builds on them a graph of every direct dependency of the
  design, local and indirect too (feature inputs, projections, parameters,
  cut scopes, positioning features, placements, linked files, the
  assembly around a design edited in place), and follows it both ways
  for the Dependencies… window, stopping at cycles; it reads no file and
  changes nothing. A branch also names the geometry its child uses on the
  parent, with the occurrence it was picked at
  (`core/model-commands/src/document/dependency_geometry.rs`,
  mitcad#7005), read from the definition's saved form, so that a new
  feature type needs nothing of its own. The `.f3d` import
  makes them for sketches on other components' faces and for linked
  sketch curves that follow one edge of the replay (mitcad#225,
  `core/import-replay/src/linked.rs`). A linked
  external component is read-only; its bodies are stored in a base
  feature refreshed on open. Since a feature's component is only its
  `FeatureEntry::component`, features made in the root can later move
  into a new component placed at the identity (mitcad#171,
  `document/move_features.rs`): their uids and topological names stay,
  the occurrence paths that reach their geometry (links, joint origins)
  take the new occurrence, and which features must go together follows
  from what the last recompute read and changed. Bodies alone move into
  an existing component at a point of the timeline by a `body_transfer`
  feature of the destination (mitcad#465, `features/body_transfer.rs`):
  the same body ids, converted once into the destination's coordinates
  (by the placements there along an `OccurrenceLink`, or a fixed rigid
  transform an import keeps), owned by the destination from then on
  (`FeatureOutput::owners`). A `remove_component` feature of the root
  (mitcad#8216, `features/remove_component.rs`) ends one occurrence path
  from its point on. It changes no state that evaluation reads: the
  occurrence stays in `Assembly::occurrences` and keeps its placement, and
  which paths are ended is worked out from the unsuppressed features before
  a point (`ended_placements.rs`), so rollback, undo and the design file
  need nothing of their own. What shows, counts or offers placements goes
  through `DocState::live_assembly` or `DocState::placed_assembly`, whose
  walks leave the ended paths out; what evaluates through a placement (a
  link, a joint, a transfer) takes the state's own assembly. Faces or an
  edge chain of bodies of any component are reused in another by a `reference_faces` (one unsewn
  surface body) or `reference_edges` (a curve feature) of that component
  (mitcad#3200, `features/reference_geometry.rs`), each source body with
  its own `OccurrenceLink` as a Derive's; detached
  (`document/reference_links.rs`), the definition keeps the shape it had
  (B-rep data with its face names, or fixed curves) and refers to
  nothing, and linking it again is refused while a source cannot be read.
  Since mitcad#3360 (the UI's Reference Geometry) a `reference_faces`
  source may also be a body taken whole or hold edges, copied as free
  curves (`Kernel::edge_copies`): one body, a compound of solids, faces
  and curves never sewn or fused, also of curves only; the export writes
  a body of curves only to STEP, IGES and BRep and keeps it out of the
  mesh formats (`Document::curves_only`). Since mitcad#3441 each such
  curve carries a name of its own (`<F>:curve(<edge>)`, kept by the
  kernel among the edge's open names and carried as they are), and its
  edge name is the pair of it (`E{<curve>|<curve>}`), so later features
  pick it as any edge. Since mitcad#3475 a detached one keeps those names
  beside its face names (`Kernel::free_curve_names`, set again on the
  body read back by `Kernel::with_free_curve_names`).
- **Joints** (mitcad#55, `core/model/src/joints.rs`, phases 1 to 3):
  timeline features of a component (`joint`, `as_built_joint`,
  `joint_origin`, `rigid_group`) that connect its occurrences. The one
  cross-component reference: a joint origin is an occurrence path from
  the joint's component plus a `GeomRef` resolved in the component that
  path ends in (that component's bodies, sketches and construction
  geometry at that point of the timeline) and moved into the joint's
  component by the path's placements. A joint's evaluation only reads its
  values (cached); recompute then applies it after the cache, like
  `place` applies placement changes, because it reads other components'
  bodies and the placements so far: it resolves its frames and the joint
  solver (`mitcad_solver::RigidSystem`, `core/solver/src/rigid.rs`, on
  the sketch solver's iteration, factorization and rank analysis) solves
  it with the joints before it that share moving occurrences, a body per
  unit (an occurrence with what its rigid groups join to it; grounded
  ones fixed), moving them as little as possible. The units that moved
  get `PlacementChange::Set`s of the joint feature; the occurrences'
  stored transforms stay the starting placements. Contradicting joints
  fail the feature. Motions are driven by a stored position (else the
  rest value) or free within limits; degrees of freedom are the rank of
  the joint equations; a drag query and command move occurrences while
  the joints hold. A BUILD carriage that a Rigid joint or Rigid Group
  joins to another carriage follows it (mitcad#2274,
  `build/follow.rs`): from that feature's point its slide's driven
  motions are released in `JointsState::active`, `Document::apply`
  rewrites its stored offset from the solved value after the recompute,
  and an edit of one carriage's offset moves the others through a solve
  of the joints (`joints::coupled_values`). A joint moves only top-level occurrences of its
  component (a sub-assembly as a whole), except inside a flexible
  occurrence (mitcad#1793): its component's joints, constraint rows and
  links are brought into the parent's solve for it alone (paths through
  it, its own values; `ActiveJoint::under`), the occurrences they move
  inside it are units of their own, and their placements for that
  occurrence are kept apart from the shared ones (`JointsState::flexed`,
  read by `path_placement`, the instances and the drags). Flexible
  occurrences nest (mitcad#1805): what one brings into its parent is
  brought on into the parents of that parent's flexible occurrences, under
  the chain of them (`ActiveJoint::under` and the `flexed` keys are
  chains), and linked geometry reads those placements as recorded reads
  (`Read::Flexed`). Any occurrence of a component with components in it
  can be flexible (mitcad#2016): with `Flex::free_parts` (set for every
  occurrence made flexible since; older files have none and keep their
  positions) the parts its component's joints, rigid groups and grounding
  do not place are units of their own in the parent too (`flex_unit`),
  and where drags leave them is kept per occurrence (`Flex::placements`,
  seeded into `flexed` at the start of a recompute, `kept_flexed`).
  Commands and queries:
  [reference/README.md](../core/model-api/src/reference/README.md) ("Joints"). In the
  application (phase 3) the ASSEMBLE group's panels add and edit them, a
  preview reports the placements it changes so that panels show the
  moved bodies, components are dragged in the view through the drag
  query, and joints are animated as previews of driven positions
  ([app/COMMANDS.md](../app/COMMANDS.md), "Joints"). The `.f3d` import
  (phase 4, `core/import-joints/src/joints.rs`) maps the file's joints to these
  features (*Imports with history* below). The degrees of freedom (the
  rank analysis of a component's joint equations, seconds in a large
  assembly) are kept per component with what they were worked out from
  (`document/dof_reports.rs`, `Document::joint_dof`, mitcad#6427): the
  joints and rows in effect, motion links, rigid groups, grounding,
  flexible occurrences and the places of the joints' sides, compared
  by value at each question, so that a change of none of them (showing,
  hiding, renaming, colours) and its undo analyse nothing. What
  `dof_report` starts to read goes into `DofInputs` too. Assembly Pose (mitcad#3494,
  `assembly_pose.rs`, `document/assembly_poses.rs`) keeps poses of
  occurrences for the session in `Assembly::poses`, which compares equal
  in every state, is never saved and is carried over by Undo and Redo: a
  posed occurrence whose Assembly Pose is on starts a recompute at its
  pose instead of its own transform, so that queries, picks and previews
  see it where the view shows it, and joints move it from there; a joined
  occurrence whose Assembly Pose is off is shown where it was before the
  first joint-family feature moved it (`Recomputed::as_built`, applied in
  `Document::set_result`). No undo step, no timeline feature. The poses
  that drags gave have a history beside the design's undo
  (`document/pose_history.rs`, mitcad#7378): each step knows how many
  steps of the design are older, so that the app's Undo and Redo take the
  newest of both, and holds the poses before and after it. A step of the
  design that takes a pose away itself brings it back with its undo
  (`Step::poses`). A pose
  changes no shape (mitcad#4340): only the features that place
  occurrences (`assembly_pose::reads_pose`: Move of components, captured
  positions, the joint family) read the posed placements; every other
  feature's `Env::placements` holds each posed occurrence where it is
  built (`assembly_pose::Unposed`, kept by the walk in
  `Recomputed::unposed`: its own placement moved by the same Moves until
  a feature puts it somewhere), so cuts, linked geometry and patterns
  from a posed occurrence come out as built and the pose moves the
  result rigidly.
- **The joint index** (mitcad#7018, `core/model/src/joints/index.rs`): a
  solve finds the joints, rows, rigid groups and motion links around what
  it moves by looking them up by occurrence path, member and joint, and
  goes on from there breadth first, so its work is that of the joints it
  takes and not of the assembly. The index holds places in the lists of
  `JointsState`, which stay the truth and in timeline order, and follows
  them by itself. The units that rigid joints hold to something fixed are
  kept from solve to solve: a solve moves none of them, so it can only add
  to them; any other feature that places occurrences makes them found
  anew. The units that hang on the rest by one joint come from one search
  for the graph's bridges (`cuts`). `Document::joint_work` counts the
  lookups, the joints read and the solver's runs for the tests.
- **The `components` query** (mitcad#7018) configures each component with
  options once (`document/component_reuse.rs`, `OptionsOnce`) and goes
  through the features, occurrences and linked components once for all
  rows; `Assembly::component` looks up by an index that checks itself, as
  the occurrences' does.
- **Kept solves** (mitcad#7018, `core/model/src/joints/kept.rs`): joints
  are applied by every recompute, as they read the placements and bodies of
  the whole assembly, but the solver runs only where something around a
  joint changed. Its answer (the placements) is kept in the recompute's
  cache under the fingerprint of all the solve reads, bit for bit: the
  joints, rows and links it takes, the units on their sides with their
  grounding and members, and the placements along their paths. Undo, redo
  and an edit elsewhere so solve nothing; everything else a joint leaves
  behind is made from the answer as from a new one. A solve that fails is
  not kept, and Recompute All asks everything again. What a solve reads
  anew must go into `Asked::key`.
- **Going on with joints** (mitcad#7018,
  `core/model/src/recompute/stops.rs`): joints are applied on what the
  walk through the timeline holds, so a recompute with joints keeps the
  walk itself (placements, bodies and the whole `JointsState`) before the
  first joint, at intervals from there on (16 features, or an eighth of a
  longer timeline), where the last edit began and at the marker. The next
  recompute, a preview's too, goes on from the last of these places before
  which nothing changed: the same entries, assembly and reads as for a
  timeline without joints, and what joints read past their recorded reads
  (their parameters' values where they are, connection points, and later
  Moves and captured positions, which their warnings name). An automatic
  cut leaves alone what moves against it through any joint of the design,
  also a later one: a place after such a cut, and the results of a timeline
  without joints, serve only while the joints move the same against each
  other (`moves_alike`). A joint that
  reads something new of the design state must have it compared in
  `Stops::last_for`. A saved Position in use is evaluated from its own
  last places in the same way, and the samples of a contact sweep from the
  design's, with a copy of the cache, so that the poses on the way push
  none of the design's results out. Nothing is kept past a pattern or mirror of
  components, which every recompute evaluates anew.
- **Which bodies of a linkage move** (`RigidSystem::analyze`,
  mitcad#7018): a body with no motion of its own moves when holding it
  takes a motion from its linkage. One factorization of the linkage's rows
  gives every body's share in the motions they leave
  (`analysis::free_shares`); a clear share settles it, bodies clearly
  without one are asked about together, and only those in between, near a
  singular place, one by one. The answers are those of asking each alone.
- **Assembly constraints** (mitcad#148, `core/model/src/constraints.rs`,
  `features/constraint_set.rs`): a `constraint_set` feature's rows (align,
  angle, center, tangent, insert, axis insert) each hold geometry of one
  occurrence against another's, referenced as joint origins, with only
  some of a joint's equations (`mitcad_solver::RigidConstraint`, partial
  equations in frame b's coordinates, optionally with a value between
  limits). Recompute treats the rows like joints (`joints::apply`): they
  are `ActiveJoint`s with their parts, solved in the same runs, rank
  analysis, degrees of freedom and drags; conflicts name rows
  (`Constraint1 row 2 (insert)`). The application's Constraint Set command
  edits the rows in one panel, the type inferred from the picks by the
  `constraint_row` query ([reference/assemblies.md](../core/model-api/src/reference/assemblies.md),
  "Assembly constraints"); its Constraint command (mitcad#2293) adds one
  constraint at a time, each a set of one row (Shift + click on OK for the
  next one, `CommandDef::okAgain`, mitcad#3027: each its own feature and
  undo step), and edits such a set; no new feature type.
- **Motion studies and contact sets** (mitcad#454, `core/model/src/motion.rs`,
  `contact.rs`, `document/motion.rs`): definition state beside the
  timeline, saved in the design file. A study keys joints' free motions
  along steps; a contact set names occurrences whose bodies stop each
  other. Motions that should stop at contact (Drive Joint, drags,
  `play_study` and the previews of a study's playback and of Animate
  Joint's frames) are sampled from where they start, each sample the
  state with the joints driven there and recomputed (`sweep_joints`; a
  drag runs the joint solver's drag instead), checked pair by pair
  (boxes first, then `Kernel::overlap_volumes`, OCCT's fuzzy boolean
  common of the placed bodies, `geometry/src/motion_contact.cpp`), and
  the step before the first contact bisected; recompute itself never
  checks contact. The application plays a study in a panel of previews
  (`app/motion/MotionStudyDialog`), the document unchanged until Keep
  ([reference/assemblies.md](../core/model-api/src/reference/assemblies.md), "Motion studies and
  contact sets"). The `.solidcraft` import maps the file's onto them.
- **Motion links** (mitcad#466, `features/motion_link.rs`,
  `core/model/src/motion_links.rs`): `motion_link` timeline features that
  make one joint's free motion follow another's: a ratio, gears, a rack
  and pinion, a screw (sizes as values or radii of picked round geometry,
  found again on every recompute) or a cam (a table of the follower's
  values over a turn, worked out from the profile, the follower and its
  tip; the contact geometry adapted from SolidCraft,
  `third_party/solidcraft/cam.rs`). Recompute applies a link like a joint
  (`joints::apply`): its joints and every joint, constraint and link
  sharing moving occurrences with them are solved together, the joint
  solver holding one coupling row per link (`mitcad_solver::RigidCoupling`,
  linear or a periodic table); the rank, drags and the contact-stopped
  motions of motion studies take the links in, so linked joints move
  together. A follower whose driver is driven lets go of its own
  position; Drive Joint and studies take the positions of linked motions
  away, so the last driven one drives ([reference/assemblies.md](../core/model-api/src/reference/assemblies.md),
  "Motion links"). The application adds them with ASSEMBLE › Motion Link
  and lists them in each component's Motion Links folder; the
  `.solidcraft` import maps the file's.
- **Positions** (mitcad#3395, `core/model/src/assembly_positions.rs`,
  `document/assembly_positions.rs`, `recompute/positions.rs`): definition
  state beside the timeline, saved in the design file: named states of
  the joints' free motions and of chosen parameters. A linked projection's
  `OccurrenceLink` may name one (`position`, by an id never reused): its
  source is then seen as the design has it in that Position. Before a
  recompute goes through the timeline it evaluates each Position a
  feature before the marker uses as the design's own definition with the
  Position's values (`driven` joints, parameters set), through the whole
  timeline, the features that use Positions suppressed, with the same
  cache; the features read placements and the source component's bodies
  of that result through `EvalContext::linked`, recorded as
  `Read::InPosition`, so the cache keys on the Position's result too. An
  edit of an expression, a limit or a table that keeps every value of the
  design recomputes when it changes one that a used Position's evaluation
  read, or whether the Position can be made (mitcad#6732,
  `history_reuse::positions_follow_edit` against
  `Recomputed::position_reads`, with what the driven dimensions measured
  there). One assembly definition serves every Position: no component is
  copied. A
  Position that cannot be evaluated leaves its projections at their last
  geometry with a warning in words
  ([reference/assemblies.md](../core/model-api/src/reference/assemblies.md), "Positions of an
  assembly"). The application captures and shows them in the Assemble
  group and picks one in Project and Intersect. Since mitcad#3705 a
  Position also keeps the joints' values inside flexible occurrences
  (`PositionJoint::occurrence`, set as the occurrence's own
  `Flex::position` when it is evaluated or shown). The parameters a
  Position sets are kept by name and follow their renames in the rename's
  undo step (mitcad#6737, `AssemblyPosition::follow_renames` from
  `Document::apply_inner`). The Browser lists the
  Positions in a folder of the root (show, capture again, rename,
  delete), and a sketch's Projection Position picks the Position of
  projections already made (`set_projection_position`).
- **Assembly instructions** (mitcad#7285): a drawing made of an exploded
  view, a page for each step. Its pages are ordinary sheets with ordinary
  views and notes; `Drawing::instructions` keeps what it was made with and
  each sheet's `page` what was made on it as it was made last
  (`core/model/src/drawing/instructions_def.rs`). After every command that
  changed the document the api plans the pages again
  (`core/model-api/src/assembly_instructions/plan.rs`) and brings the sheets
  up to the plan (`pages.rs`, `PagesBefore::hold`) within the command's own
  undo step: what differs from what was made last is the user's and stays.
  Steps are told apart by an identity of their own (`ExplodeStep::id`),
  which a drawing view of one step keeps too (`explode_step_id`,
  `core/model-api/src/drawing_explode_step.rs`).
- **Exploded views** (mitcad#2113, `core/model/src/explode.rs`,
  `document/explode.rs`): view state of an assembly component, not
  timeline features: named lists of steps that move occurrences (and the
  component's own bodies) along a direction and/or turn them about an
  axis, values as expressions of the parameters, directions as vectors or
  geometry resolved as joint origins' frames. Nothing is stored of the
  result: `Document::explode_state` works the offsets, trail lines and
  animation fractions out from the recompute's placements whenever they
  are asked for, so an explode follows the design and never changes its
  placements, joints or timeline. Deleting an occurrence prunes it from
  the steps after every edit (`DocState::prune_explode_views`; the api
  says so in the command's warnings); an occurrence moved to another
  parent, or bodies moved into a new component, are followed in the same
  undo step (`DocState::follow_explode_moved` from `DocState::follow`,
  `follow_explode_into`, mitcad#2328; bodies moved to an explicit
  destination by `follow_explode_destination`, mitcad#2572; a step of only
  some of the bodies, or of bodies that went to a component with more in
  it, moves those as `ExplodeStep::placed_bodies`, mitcad#6660,
  mitcad#6668), pruned only when they leave the view's component. Drawing views apply an explode's offsets to their
  `Shown` bodies before projecting and add its trail lines as
  `ViewEdgeKind::Trail` edges (thin phantom); the animated USDZ export
  samples it as a study's placements plus the view component's own body
  motions (`AnimationPoses::Explode`, a view of any component); the
  `measure` query moves its picks by `Document::explode_motion` when given
  the view shown; the application shows it by placing the shown bodies at
  the query's design placements, with an overlay of its trail lines, and
  keeps it shown during Measure (`CommandDef::keepsExplode`,
  `CommandContext::shownExplode`)
  ([reference/assemblies.md](../core/model-api/src/reference/assemblies.md), "Exploded views").
- **Design policy** (mitcad#220, `core/model/src/policy.rs`,
  `document/policy.rs`): the root and each component have nine local
  settings (sketches, features, components; sketch attachment to and from
  other components, and of a component's first sketch, mitcad#293;
  references to and from them), in the definition state
  and the design file. The general defaults (the Hybrid preset,
  mitcad#421) allow everything; the Part and Assembly presets are the
  stricter choices. A new design (`Document::new_design`) has the root and
  an empty, active Component1 (named as any new component, mitcad#711),
  both with the general defaults, as have
  `Document::new`, new components and owners without a stored policy (a
  stored one keeps its values; the file format is unchanged). Every change a JSON
  command or preview makes goes through one check before it is computed
  (`apply_with`, `apply_move`, previews): the next state's violations are
  compared with the current ones, counted per owner, setting, object and
  other owner, and a change that adds one is refused with the reason.
  Existing violations stay and are reported (the `policy` query); a policy
  change modifies no content. Importers that call the model directly are
  not checked. Later move and reparent operations get the check by building
  their next state through `apply`/`apply_move`
  ([reference/core.md](../core/model-api/src/reference/core.md), "Design policy").
  A project's design policy (mitcad#4973, `core/model/src/project_policy.rs`)
  is a shared project setting (`design_policy` in the marker): a default
  preset for new designs, soft or enforced with allowed presets, and the
  own presets it uses stored by value. The model knows no project: the
  document holds the policy as runtime context (`Document::set_project_policy`;
  opening a file reads the marker of the project it is in), and the same
  check refuses a root policy change that loosens it beyond every allowed
  preset (or, for a design that does not match yet, one that is not toward
  them), also while the design policy's own checks are off, except for
  importers. Own presets of the user are process-wide model state set by
  the application (`project_policy::set_own_presets`), like the temperature
  unit.
  The one redirection: a new component (New Component, a feature's
  new-component operation) that an owner's policy refuses is placed in the
  nearest owner above that takes components, at the same place, and the
  reply says so (`Document::component_parent_beside`, mitcad#292).
  Containment (`policy::containment`) counts only modelling features under
  `features`: construction planes, axes and points, patterns and mirrors
  of components and the base feature that holds a linked design's bodies
  are not, so an Assembly owner has datums and patterns of its own and
  links designs whose root or sub-assemblies are Assemblies too
  (mitcad#3657). A pattern's copy released from it
  (`Document::release_pattern_copy`) is keyed in the feature's `released`
  list by source and step (Pattern at Points: source and target), so that
  the copy allocation (`sync_component_patterns`) and the placement
  (`component_pattern::place_copies`) leave it out whatever the quantities
  become; Freeze in Place of a datum (`Document::freeze_datum`) reuses Save
  Component as Design's freezing (`freeze_features`).
- **Plastic part features** (mitcad#459, `core/model/src/features/plastic.rs`):
  Boss, Snap Fit and Rest are built in the model from the kernel's
  extrusions, booleans and fillets; Lip and Groove from the band along a
  rim face's loop (`Kernel::rim_band`, `geometry/src/plastic.cpp`). Since
  mitcad#2511 the band's wall along the loop can follow the faces beside
  it (a ruled loft between the loop moved along their tangents at its two
  ends) and its other wall can lean (the existing tapered prism of the
  loop's offset); the band is then the one wall's solid less the other's.
  A boss's ribs up to a wall are the kernel's rib (`Kernel::rib`, Extend
  Ends and End Offset), stopped at the post by its run-on copy. A
  Snap Fit (mitcad#6982) measures the wall under its foot by lines crossed
  with the body (`plastic/foot.rs`), and with a mating face it changes two
  bodies: its window is cut into the other one, once the kernel has
  measured that the face reaches the place where its plane crosses the
  catch (`catch_section`, mitcad#8061). A
  plastic rule is a timeline feature that changes no body; the features
  that name it read its parameters and its result (`Read::Output`), so
  an edit of the rule computes them again
  ([reference/holes-machine-elements.md](../core/model-api/src/reference/holes-machine-elements.md), "Plastic part
  features").
- **Gears** (mitcad#472, `core/model/src/features/gear.rs`): the teeth
  are worked out in the model (`gear_profile.rs`: involute flanks fitted
  as B-splines, the generating rack's root fillet and undercut, ring
  spaces, racks, Tredgold bevel sections; mitcad#2607 its submodules for
  cycloidal teeth, worms, crown and lantern gears and hypocycloid discs,
  whose outline is the parallel curve of the pins' epitrochoid path) and
  handed to the kernel as
  loops of named curves: `Kernel::gear_sweep` sweeps them straight
  (a prism) or along a screw motion in steps (helical, herringbone; faces
  built from each curve's poles moved along the motion and sewn,
  `geometry/src/gear.cpp`), `Kernel::gear_cone` rules a bevel gear's
  section to its apex within its blank of revolution (mitcad#2607:
  spherical involute sections from `gear_profile/spherical.rs` beside the
  Tredgold ones; a spiral bevel gear's turned sections are lofted by
  `Kernel::gear_loft` and cut by that blank). Bores, hubs and
  grooves are further sweeps joined or cut. A gear meshed with another
  reads that gear's definition and parameters (and its result,
  `Read::Output`) to place itself; its result keeps its frame as the
  mount `gear`, which `link_gears` reads to couple the gears' joints with
  a motion link ([reference/holes-machine-elements.md](../core/model-api/src/reference/holes-machine-elements.md),
  "Gears").
- **Pulleys** (mitcad#562, `core/model/src/features/pulley.rs`): the
  grooves of the timing belt profiles are worked out in the model
  (`pulley_profile.rs`: lines and arcs of a fixed groove per profile) and
  swept by `Kernel::gear_sweep` as a gear's teeth are; flanges, hub, bore
  and set screws are further sweeps joined or cut. A pulley with
  `belt_with` reads the other pulley's definition and parameters (and its
  result, `Read::Output`) to place itself; the belt's length is a derived
  value of the `pulley_values` query. Its result keeps its frame as the
  mount `bore` ([reference/holes-machine-elements.md](../core/model-api/src/reference/holes-machine-elements.md),
  "Pulleys").
- **Printable bearings** (mitcad#577,
  `core/model/src/features/printable_bearing.rs`): no kernel method of
  their own. The model works out the bearing's section (one function of
  the distance from the pitch circle bounds both races, so they mirror
  each other), builds the races and the first element as regions in code
  revolved by `Kernel::revolve` (an airsoft ball a sphere of
  `Kernel::primitive`), places the other elements by `transform_shape`
  with instance names, and cuts the cage's pockets and a raceway in a
  picked body with booleans. The printability checks are part of the
  section's layout, so the panel's `bearing_values` and the evaluation
  give the same errors. A feature may name the component its
  new-component operation makes (`FeatureInfo::component_name`, used by
  the document when it makes the component; an edit that changes a
  feature's operation to or from New Component takes the later features
  on its geometry along, `document/operation_follow.rs`, mitcad#2185; an
  edit that changes an Extrude or a Revolve between one side and two swaps
  `start(` and `end(` of its cap names in what refers to them, so each
  keeps its face, `document/cap_sides.rs`, mitcad#4560); an airsoft bearing's balls
  are purchased rows of `parts_list` (`api/bearings.rs`), not components
  ([reference/printing.md](../core/model-api/src/reference/printing.md), "Printable
  bearings"). The seat on a shaft or in a hole is the shared seat
  resolver's (mitcad#578).
- **Seats on shafts** (mitcad#578, `core/model/src/features/seat.rs`): a
  pulley, a gear with a bore and the printable bearing take a `seat`
  instead of a plane: one resolver turns a circular edge or a cylindrical
  face (`Kernel::edge_geometry`, `Kernel::face_cylinder`; another
  component's body read in its component and moved by the seat's
  occurrence link, as a sweep's `body_links`) into the end measured from,
  the axis and the diameter, which the part's frame and its plain bore
  follow. The app's panels place a part on a shaft through Place On
  (`app/commands/PlaceInputs.hpp`, mitcad#656): `at.axis` resolved as a
  seat, `seat` with its link for another component's shaft.
- **Placement by picked geometry** (mitcad#656,
  `core/model/src/features/place_at.rs`): pulleys, gears, bearings, coils,
  primitives and holes take `at`, one placement of three forms (on an
  axis: a seat, or an axis of its own; at a point with its sketch's or a
  plane's normal; on a face at offsets from two edges), kept as references
  and resolved into a frame by one resolver at each recompute, so the part
  follows what it was placed by. A gear placed so and meshed is only
  turned by its mesh. `features/drives.rs` works out Gear Pair (modules
  and tooth counts that fit two axes: exact, by profile shifts, by a helix
  angle) and Belt Drive (tooth counts, catalogue belts and their tension
  travel); `api/drives.rs` serves them as queries and makes both parts in
  one undo step. The app's shared input is `app/commands/PlaceInputs.hpp`;
  Gear Pair and Belt Drive are `app/commands/DriveCommands.cpp`. The
  panels show distances as dimensions in the view, a value box on each
  handle (`Manipulator::valueBox`).
- **Numeric handles and their fields** (mitcad#3828,
  `app/framework/CommandSession.cpp`, `ManipulatorOverlay.cpp`): shared by
  every value input with an arrow or a ring, no command defines anything.
  A drag released by the mouse gives the input's panel field the keyboard
  with its text selected through `CommandPresenter::focusValue`, once the
  drag's last value is in it (after a value queued by
  `numericInputAction`), unless the keyboard moved on meanwhile. A click
  without a drag opens the value box's editor at the knob
  (`openValueBox`, placed by `ManipulatorOverlay::editorPlace`), with the
  panel field's `ParameterField` tools; the panel highlights the input's
  label meanwhile (`CommandPresenter::setInputEditedInView`). The editor
  types into the same input as the panel (`Actions::textEdited`), so
  validation, units and preview are the panel's; a press in the 3D View
  outside it commits and is taken by the session's filter on the view.
  A value or a commit that waited for the model does not disturb what is
  typed meanwhile (mitcad#6850, `app/framework/ValueFieldText.hpp`): a
  field's whole selection stays as its text is set, and a commit is void
  once its input is typed into again.
  The click editor is Qt only (`asynchronousCommands` frontends skip it).
  Both go only to a field that may take the keyboard
  (`CommandSession::fieldTakesKeyboard`: shown by its conditions, enabled
  by its definition's `InputDef::enabled` and by the presenter,
  mitcad#3917); a handle kept in the view while its field is hidden (a
  placement's Offset folded under More) opens no editor and hands nothing
  over. A value field given the keyboard rather than chosen
  (`CommandPanel::focusFirstValue`, `CommandPresenter::focusValueGiven`
  after a drag) opens the same editor at its arrow or ring on its first
  typing key (mitcad#4142): the panel calls `Actions::givenValueTyped`,
  `CommandSession::typeAtHandle` opens the editor where
  `ManipulatorOverlay::editorAnchor` finds a handle drawn and puts the key
  in it; otherwise the field types the key. While an arrow or a ring
  without a value box of its own is dragged and its field may take the
  keyboard (`ManipulatorOverlay::Handle::dragBox`, set by
  `updateManipulators`; mitcad#4638), the overlay draws the value in a
  read-only box where `editorPlace` would put the editor. A press on the
  open editor's own handle (`ManipulatorOverlay::pressedValueKey`) keeps
  the editor (`CommandSession::m_valueBoxHeld`): its text follows
  `manipulatorDragged` through `QLineEdit::setText` (no `textEdited`), it
  follows the knob (`ManipulatorOverlay::dragMoved`, `followHandle`; when
  the handles are made again after a typed value, an open editor stays
  under the pointer unless the knob now lies under it, `keepKnobClear`,
  so the knob stays clear to be grabbed), the
  overlay draws no box of its own for it (`setEditorKey`), and the
  release gives it the keyboard with its text selected (`dragReleased`)
  instead of handing it to the panel's field. Tab and Shift+Tab in the
  editor (`CommandSession::stepValueBox`, mitcad#5623) keep what was typed
  as Enter does and go on in the panel's own Tab order, the list that
  `CommandPanel::stepFocus` steps through, which the presenter gives as
  `CommandPresenter::tabStops` (every stop, hidden and disabled ones marked
  as not shown): the next stop whose input has a value box in the view
  (`ManipulatorOverlay::boxKeys`) and may take the keyboard opens the
  editor there; else the next shown stop gets the keyboard in the panel
  (`CommandPresenter::focusTabStop`), a value field given
  (`focusValueGiven`), so that its first typed key opens the editor at its
  own arrow or ring. A frontend without that order (an empty `tabStops`)
  steps from value box to value box as before.
- **Extrude's automatic operation** (mitcad#289, mitcad#575,
  `core/model-commands/src/document/auto_operation.rs`): a preview asked for it
  evaluates the extrusion as a new body, tries its tool against the
  visible bodies of its owning component (boxes first, then
  `Kernel::tool_contacts`, Join's contact test) and reports Join, Cut or
  New Body with the bodies. Cut is decided at the tool's start
  (mitcad#4284): for each side, the same extrusion 0.000002 mm long from where
  that side begins is evaluated in place of the feature in the preview's
  state, kept when `tool_contacts` finds it inside the tool, and tested
  against the touched bodies, so a tool dragged through a body stays a
  Cut. Added previews consider bodies at the marker;
  edited previews compute a temporary state strictly before the edited
  feature, excluding its result and all later geometry regardless of the
  marker. The report and retained geometry remain the supplied definition's
  ordinary preview, including any Cut scope, without changing the document
  or its undo history. A tool made from profiles and distances alone is made
  once for these evaluations and for the next preview of the same distance
  (mitcad#6402, `core/model/src/features/extrude/previewed_tools.rs`: the
  last two, compared by all the kernel makes them from, let go with the
  preview). The app decides when to take the answer into the
  panel ([reference/solid-features.md](../core/model-api/src/reference/solid-features.md),
  "Extrude's automatic operation"). Contact preparation (mitcad#638) retains
  geometry-only face bounds, edge counts and eligible planes on the immutable
  `Shape`, keyed also by contact tolerance. A changed BRep, orientation or location has a
  fresh index; display mesh quality does not affect it. Each query still
  evaluates its current tool and the model's current visible participants.
  Of the answers only the last suggested operation is kept
  (`LastOperation`, mitcad#6402), by the versions of the tool's result and
  of the bodies: the preview that takes the suggestion has them all the
  same and asks for no contact. For planar
  faces with many edges, up to four tool vertices can prove contact using
  plane distance and OCCT's trimmed-face classification. A point in a hole,
  on a trim boundary or away from that plane uses the existing checks.
- **Extrude target conversion** (mitcad#570): only Cut activates its
  `cut_scope`; other solid operations may retain that scope as dormant
  editor data, with no geometry or dependency effect. A new boss stores
  `initialize_on_cut: true` in that scope to distinguish automatic Join
  participants from explicit local body choices. Its editor initializes
  targets and snapshots visibility when the user chooses Cut. Previously
  chosen scopes retain exclusions through operation changes and file
  round trips. Legacy Cuts and explicit local participants remain local;
  opening an editor never expands targets. The scope's context is the
  feature's component seen at the profile's occurrence only where that
  occurrence places it (mitcad#5413, `cmd::cutContextPath`): a root
  feature on a linked design's sketch, or on a placed sub-component's,
  is seen at the root's empty path, a sub-component's at the start of
  the profile's path that places it, else where the feature's links lead,
  its component's first shown occurrence for a new one
  (`cmd::seenOccurrencePath`, mitcad#6471). A stored context whose occurrence places another component (as Extrude
  and Revolve saved it before) is repaired when its editor opens
  (`cmd::repairCutContext` in `loadCutScope`), explicit own targets
  with it; the model's check (`extrude_scope::resolve`) is unchanged.
- **Assembly cuts** (mitcad#2131, `core/model-leaves/src/assembly_cut.rs`): a
  scoped Cut (Extrude, Revolve, Hole; `FeatureDef::active_cut_scope`) that
  includes an occurrence of a linked or multiply placed component machines
  that occurrence only. Its pieces are bodies of the cut's own, kept in the
  recompute's component body states under the reserved key
  `MACHINED_HOLDER`, which no component has, so no feature of the machined
  component sees them and the result store, caches, unpacking and final
  bodies handle them as any body; `Recomputed::machined` maps each
  machined occurrence (its path from the root) to the definition bodies
  its pieces stand for. `Document::instances` shows the pieces in their
  place, so every consumer of the instances (view, drawings, exports,
  mass properties, interference, contact sets) gets the machined geometry
  without code of its own; `bodies` and `component_bodies` stay the
  definitions'. The scope keeps the cut's frame against each machined
  occurrence (`CutScope::frames`, filled by `add_feature`/`edit_feature`),
  so placements changed later (joints, drags) do not move the removed
  material on the part. The `extrude_scope::assembly_key` read covers the
  machined map, so a cut is evaluated again when an earlier one machines
  differently. A saved explicit scope reads only what it names instead
  (mitcad#4588, `Read::CutScope` with `extrude_scope::ScopePlaces` and
  `scope_key`): the included components' bodies, its places' identity,
  availability and machining, and where each included occurrence of
  another component lies against the context; the open command's preview
  of the feature (`Env::lists_targets`) still discovers every candidate
  for the Affected components list, its result marked with
  `Read::ListsTargets` so that only that preview takes it (mitcad#5464:
  a recompute that took it kept its placement reads, and every drag of
  the part evaluated the cut and the features after it again), and a side To Next or a Hole reads
  every candidate (`CutScope::discover_every`). Copies (copy and paste, Save Component as Design) rewrite
  the scope of any of the three through `FeatureDef::stored_cut_scope` and
  `cut_scope_mut`, frames included (`CopyReferences::cut_scope`,
  mitcad#2160); the app's panels share one set of scope state helpers
  (`app/commands/CommandSupport.cpp`). A Combine Cut takes a scope too
  (mitcad#3176, `CombineDef::cut_scope` in place of its target): its
  tools, united, are the cutter, left out of the targets
  (`Discovery::leave_out`). The sheet-domain adapter re-derives the sheets
  a scoped cut reaches where they are: another component's sheet in that
  component (`folded::read_owned`), a machined piece from the body it cut
  at its occurrence, its sheet state then the piece's own. An explicit
  scope may name the bodies it cuts (`TargetScope::Explicit::bodies`,
  mitcad#3230: a Combine Cut's Target Bodies, each where it was picked);
  the discovery keeps them per occurrence (`Candidate::picked`) and every
  use of the scope takes only those (`CutScope::takes`).
- **Extrude of a body face** (mitcad#535, `features/extrude.rs`): an
  extrusion's profile may be a planar face of a body (`profile_face`)
  instead of sketch regions: the face is found by its topological name on
  every recompute and `Kernel::extrude_face` sweeps a copy of it, holes
  kept, along its outward normal (`geometry/src/face_extrude.cpp`); the
  side faces are named after the face's edges, the caps after the face
  ([reference/solid-features.md](../core/model-api/src/reference/solid-features.md), "extrude"). Its
  extents are a sketch profile's (mitcad#2033): a side up to a target
  goes to the kernel as a `SideEnd::Target` (the face's prism past it,
  trimmed there, `detail::target_side` shared with sketch profiles; one
  side of a planar face turns round towards a target wholly behind it),
  and through all as a distance the model measures from the face's plane. A
  revolution takes one the same way (mitcad#539, `features/revolve.rs`,
  `Kernel::revolve_face`, `geometry/src/face_revolve.cpp`; the FreeCAD
  import's face profiles), by angles and up to an object (mitcad#5751). A profile or face across the
  axis line is parted there by `detail::split_across_axis`
  (`geometry/src/revolve.cpp`, declared in `sweep.hpp`), shared by both
  revolutions (mitcad#5888), for a turn under half and up to an object.
- **Press Pull continued** (mitcad#1850, `features/press_pull.rs`): Press
  Pull on a face makes `offset_face` (Offset) or `press_pull` (Straight,
  Along the walls): `Kernel::press_pull` builds the new piece from the
  face as an extrusion or a revolution of a body face does
  (`geometry/src/press_pull.cpp` calls `extrude_face` and `revolve_face`,
  so a Draft taper goes through Extrude's own taper path) and joins it to
  the body or cuts it; the walls beside the face decide Along's run
  (`Kernel::face_run`, the `face_run` query: one axis of revolution or one
  direction), and a Scale taper or a taper along a turn is a loft or a
  sweep between the face and its end section. The moved end keeps the
  face's names.
- **BUILD** (mitcad#375, `core/model/src/build/` for what the design
  file keeps, the planning in the crate `core/model-build/`): the library components the
  BUILD tab places are kept once as the design's **library sources**
  (`library_sources`: the library record, the design's text, inside a
  single file or in a project's store, the rows' standards and suppliers'
  articles, and the manifest's `build` block). A source can also be a closed region of a sketch of the
  design (mitcad#5762, Profile's Custom Sketch Profile,
  `build/sketch_section.rs`): its `section` names the sketch and the
  region, its design is made by the model (the sketch's solved curves,
  fixed, the region extruded by `L`, a library profile's end frames),
  and the document's `apply` makes it again from the sketch after each
  edit's recompute and recomputes, so its members follow the sketch,
  with the sections the joints along sketch lines keep of them
  (`build/section_joints.rs`, mitcad#6248);
  a member's derived part reads the sketch and fails in words when the
  region is gone, so a member given the section of a sketch drawn after
  it takes that sketch before it in the timeline
  (`DocState::section_sketch_before`). A placed part is a component whose first body is a
  `derived_part` (`features/derived_part.rs`): the source's design
  evaluated inside the feature with its row and values (a recompute of
  its own, with the document's kernel), its visible bodies copied and
  renamed `<F>:part(<source face>)` (`Kernel::rename_faces`; in a
  component linked with options each keeps the number its link records,
  `Assembly::part_numbers`, while values take others away, mitcad#6305),
  its ends cut at their long points (the plane through the section's outer edge
  on the long side: the length is the outer length) by booleans with a
  box (`<F>:end_a`, `<F>:end_b`), and its `mount:<name>` joint origins
  published as frames that joints and other features name
  (`{"mount": "F7:mount(end_b)"}`,
  `Resolver::mount`). A `bound_length` measures a ray from one part's
  frame to another's face or frame and sets its reference parameter as
  driven dimensions do, before the derived part that takes it as its
  length. The derived part's source is the part's one truth (mitcad#7465,
  `DocState::settle_build_sources`): the record follows it at every edit
  and on opening. Placed profiles take another source in their places
  (`core/model-build/src/part_swap.rs`): the derived parts change in one
  edit, what named the old section's faces and mount frames follows
  (`Document::follow_swapped_parts`,
  `document/replace_component/swapped_part.rs`), and each profile is seated
  again as it stood. An `edge_frame` (mitcad#1814, `features/edge_frame.rs`) publishes
  two frames along a straight edge on a face, offsets kept as values: a
  member along an edge has its joint on one and its bound length to the
  other's plane, so it follows the body the edge is on. Along a sketch
  line, an end may keep the joint it is in with another member along a
  line (mitcad#2200, `start_meets`/`end_meets`): the end is worked out
  from both lines and the two sections at every evaluation, so joints of
  members along sketch lines follow the sketch without binding one member
  to another (BUILD's `conditions.rs`); a shared miter's cut angle is
  measured from the lines too, into the edge frame's own reference
  parameters (`start_angle`/`end_angle`, mitcad#2234) that the derived
  part's end cut names, as a bound length's measured length. The
  sections are not read at evaluation (the other member may come later in
  the timeline): `build_edit` keeps an edited member's section anew in
  the joints it is in, an edit of the sketch a member's section is a
  region of does the same, and `build_remove` leaves the ends that met a
  removed member square. Profile Frame resolves a member's implicit size
  to the default row of its saved component source. The current row
  leaves Change disabled. An end cap (mitcad#2243,
  `features/end_cap.rs`) is a component of its own whose `end_cap`
  feature reads its member's derived part body in another component
  (`EvalContext::body_in`) and its end frame (`mount`), takes the section
  from the body's box across the frame and its circular edges, and makes
  the plate in the end frame's coordinates; a rigid joint, flipped, puts
  its `seat` frame on the end frame, and an inward cap's thickness is the
  member's `cut_back` parameter. A frame's plate (mitcad#7286,
  `features/frame_plate.rs`, its outlines and holes in
  `frame_plate/shape.rs`) is made the same way from the two members it
  joins: base, end and splice plates and gussets. What a plate and a
  neighbour take from a member are features of the member after the joints,
  since they need the members' places: a `plate_cut` (its bolt holes, and
  its end cut to a level base plate) and a `cope` (its end cut to the outer
  surface of the members it meets, by OCCT's booleans through the `Kernel`
  trait); the end keeps its frame and its face's name. An end trimmed to a
  face (mitcad#8196, `features/end_trim.rs`) is no feature of its own: the
  feature that gives the member its length (its `edge_frame` or its
  `bound_length`) measures the cut with it, into reference parameters the
  member's derived part takes. How the member lies it reads from the
  definition of the joint that places it, which is later in the timeline
  (`Read::Placing`); never from a placement, so nothing goes round in a
  circle. The rules that
  place, mitre, connect, size panels and list cuts
  plan everything against the document and make it in one undo step;
  components record what BUILD made (`build`). They work in the **BUILD
  host** (mitcad#394, `Document::build_host`): the active component when
  its policy takes components, else the nearest one up that does (in a
  new design Component1 itself, mitcad#421), so the design policy never
  refuses where a part goes; bound lengths count as assembly features
  there, as joints do. Everything else treats
  them as ordinary components, features, joints and parameters
  ([reference/build.md](../core/model-api/src/reference/build.md), "BUILD: profile
  assemblies").
- **Timber frames** (mitcad#479, `core/model-build/src/frames.rs`): a
  wall, floor or roof frame is a set of ordinary BUILD members (grounded
  members by two points, with plumb end cuts and `birdsmouth` cuts in
  their derived parts) whose definition the lead member's record keeps
  (`framing`; each member's `frame` and `member`, its place in the
  frame). Laying a frame out is geometry from definitions only: a wall
  reads the walls it butts against and those that butt against it, a
  roof its two walls; an edit plans the frame and the frames that depend
  on it, keeps the members whose place stays (`replace_member`), makes
  and removes the others in one `apply`, drives all the fasteners in a
  second one, planned as `build_connect` plans them (`connect_wood_at` in
  `wood.rs`, mitcad#6088: a design with joints is computed from its start
  at each `apply`, so one per junction was slow; and a recompute evaluates
  a library source once for all the parts that take it in the same row with
  the same values, `SourceEvaluations` in
  `core/model/src/features/derived_part.rs`: a wall's screws share one
  shape, each with face names of its own), and merges both into one
  undo step (`merge_undo`); cancelled in the second, it takes the first
  back ([reference/build.md](../core/model-api/src/reference/build.md), "BUILD: timber
  frames"). Since mitcad#522 each frame is a component of its own in the
  BUILD host (`framing.component`), its definition in that component's
  coordinates: its members are made there, and its fasteners are driven
  with that component as the BUILD host (`Document::set_build_host_override`)
  so their joints are inside it; frames saved before stay flat. The
  junction search reads a timber member's material as its box clipped by
  its end cuts (mitcad#521, `build/junctions.rs`), so cut ends meet sides
  by their cut faces and boxes overlapping where no material is make no
  junction. A wall's plate longer than its timber's longest is laid out
  as pieces over the studs (mitcad#536, `Splicing` in `frames.rs`): the
  studs are planned first, the plates' joints chosen over them (a backing
  stud added where none is in reach), and the pieces are ordinary members.
- **Timber fastener seating** (mitcad#512, `build/wood.rs`): the library's
  `wood.seat` selects a head-top or bearing frame. Legacy axis-aligned
  wood screws and nails infer the head-top plane from evaluated body
  bounds; pan/hex/washer heads keep the bearing frame. A joint override
  moves only the fastener's own frame, leaving the member's entry frame
  fixed. Swap recomputes it from the replacement's row. Boards are not
  machined for the intentional overlap; `build_parts.seating` reports
  physical head-top and tip distances for inspection and UI acceptance.
- **Parts on a plane or a face follow it** (mitcad#2286): a joint
  origin's `FrameOverride` may give its origin and axes in the resolved
  frame's own axes (`relative`, a `RelativeFrame`) instead of the
  component's; `joints::apply_override` resolves that form first
  (`absolute_override`), so every reader of a joint frame follows the
  plane or face when it moves or turns. BUILD's `plan_on_geometry`
  writes it for origin planes, construction geometry and planar faces
  (`relative_form`); on a planar face it is measured from the point of
  the face's plane nearest to the component's origin (`nearest`), as the
  face's frame is at its middle, which moves when the face grows. The
  absolute form keeps its meaning (old designs open unchanged);
  `build_edit` rewrites it in the relative form on the part's next
  placement edit.
- **Boundary Fill** (mitcad#457, `features/boundary_fill.rs`): a
  `boundary_fill` feature fills the cells its tool bodies enclose, each
  picked by a point inside it (a cell: inside every tool that holds the
  point, outside the others). `Kernel::boundary_cells` divides space by
  the tools' faces once (OCCT's `BOPAlgo_CellsBuilder`,
  `geometry/src/boundary_fill.cpp`) and gives each point's cell with the
  tools that hold it; the cells become new bodies or one tool that joins,
  cuts or intersects participants as an extrusion's does
  ([reference/sweeps-surfaces.md](../core/model-api/src/reference/sweeps-surfaces.md), "Boundary Fill").
- **Fill Cavity** (mitcad#1818, `features/fill_cavity.rs`): a
  `fill_cavity` feature fills a closed pocket of a body up to a cap plane
  with two booleans and no flood: `Kernel::cavity_pieces` gives the empty
  spaces of a box below the cap (the box less the body,
  `geometry/src/fill_cavity.cpp`), whose faces' names tell the model what
  each touches (the cap, a side or the bottom of the box, a seed face);
  the model chooses the closed ones, refuses one that opens out in words
  with its places, and joins them to the body
  ([reference/solid-features.md](../core/model-api/src/reference/solid-features.md), "fill_cavity").
- **Cell Grid** (mitcad#2238, `features/cell_grid.rs`): a `cell_grid`
  feature fills the nested loops of sketch profiles with cells of one
  shape. The planning is plain Rust without the kernel
  (`features/cell_grid/plan.rs`: the field's loops, the lattice, whole,
  snapped and trimmed edge cells, at most 1000 cells since mitcad#4775;
  explicit keep-out profiles of one sketch in the field's plane, mapped
  into the field's coordinates, with an edge mode of their own, their
  areas measured strip by strip where they cross the field's edges); the planned
  outlines become profile regions whose segment curves carry the cell's
  lattice index, swept by the existing `Kernel::extrude_feature` as one
  tool that cuts the targets once (trimmed cells first intersected with
  the field's prism). No new `Kernel` method
  ([reference/build.md](../core/model-api/src/reference/build.md), "Cell Grid").
- **Living Hinge** (mitcad#7214, `features/living_hinge.rs`): a
  `living_hinge` feature cuts staggered slits through a flat plate inside
  sketch profiles, with Cell Grid's reading of the area, its names, its
  sweep and its one cut. The lattice and the rules at the plate's edge are
  planned without the kernel (`features/living_hinge/plan.rs` in
  `core/model-leaves`, on the planner adapted in
  `third_party/solidcraft/living_hinge/`); the feature gives it the plate's
  outline, the section halfway between the plate's flat faces
  (`Kernel::face_geometries`, `Kernel::section_curves`). In a sheet metal
  part it calls the sheet adapter itself and refuses a hinge that would
  leave no Flat Pattern. No new `Kernel` method
  ([reference/build.md](../core/model-api/src/reference/build.md), "Living Hinge").
- **Linear Dimension and Radial Dimension** (mitcad#7919,
  `features/face_dimension.rs`): `linear_dimension` and `radial_dimension`
  set the distance between two parallel flat faces of a body, from an edge's
  midpoint or a vertex to a flat face (mitcad#8201), or from an edge's
  midpoint to a second edge of one flat face (mitcad#8107), or a bore's or a
  boss's radius. The feature stores the size and its two references;
  each recompute reads the size the body has, offsets the face (between
  edges the one beside the second edge) by the difference
  (`Kernel::offset_faces_keeping_rounds`: Offset Face with the roundings
  beside the face made again at their radius) and reads it back
  ([reference/face-features.md](../core/model-api/src/reference/face-features.md),
  "Linear and radial dimension of a body's faces").
- **Fillet Radius** (mitcad#8202, `features/rounding_radius.rs`):
  `rounding_radius` sets the radius of roundings the body has, also of an
  imported one. The geometry tells what a rounding is (`Kernel::rounding`,
  `geometry/src/rounding_radius.cpp`), so the panel and the model agree. The
  rounding is taken away and its edge rounded again between the same faces
  (`Kernel::set_rounding_radius`), with the roundings that roll along it or
  meet it in a corner, every face under the name it had
  ([reference/face-features.md](../core/model-api/src/reference/face-features.md),
  "Radius of a body's rounding").
- **Surface modelling** (mitcad#455, beside Patch, Stitch and Thicken of
  mitcad#456): surface (sheet) bodies are ordinary bodies whose shape is
  open shells; `Kernel::body_kind` tells them from solids. Extrude,
  Revolve, Sweep and Loft make them with `surface` set
  (`features/surface_sweeps.rs`): the walls of profiles are the solid
  feature's result without its caps (`Kernel::open_faces`), so the solid
  feature's options and names apply, and sketch curves are swept by the
  kernel's sheet methods (`geometry/src/surface_sweeps.cpp`). The
  families of surface features that change surface bodies follow the
  same pattern: a feature module, a block of `Kernel` methods with a
  default `Unsupported`, and a geometry file of their own
  (`surface_offsets.cpp`, `surface_edits.cpp`, `surface_fills.cpp`;
  [reference/sweeps-surfaces.md](../core/model-api/src/reference/sweeps-surfaces.md), "Surface
  modelling"); the application has them in the SOLID tab's SURFACE group.
  Free edges (of one face only) have no names: features take them as
  openings of the body, narrowed by faces and points
  (`features/sheet_edges.rs`).
- **Properties** (mitcad#496, `core/model-base/src/properties.rs`,
  `document/properties.rs`): typed key/value properties in named sets on
  components (the definition's), occurrences (their own values over their
  component's) and bodies, with the design's own types (allowed values,
  unit, default). The `PropertyStore` is part of the definition state
  (each owner's sets shared between undo steps until changed) and the
  design file (`property_types`, `properties`); its commands are undo
  steps that recompute nothing. Values keep canonical units and their
  source (`user`, an import, `library`, `computed`); computed values
  (volume, area, mass, a BUILD member's length; a component's volume, area
  and mass totals with its sub-components', mitcad#4789) and a library component's data
  are worked out at query time and never stored, so a recompute never
  changes the file. Importers add theirs with `Document::import_properties`
  (one step, merged into the import's); copies of components take theirs
  along ([reference/parameters.md](../core/model-api/src/reference/parameters.md), "Properties").
  The Bill of Materials sets them in place (mitcad#3538): each
  `parts_list` row names its owner (a component, or a body listed on its
  own) and the `{set, key}` each editable cell is set as, and the
  application runs plain `set_property` commands on it, in the design that
  owns it (its window's, or its saved file saved as a version under its
  edit lock); a project's part numbering is a shared project setting whose
  reservations are versions of the marker (`core/vcs/src/projects/part_numbers.rs`)
  ([reference/drawing-annotations.md](../core/model-api/src/reference/drawing-annotations.md), "Bill of Materials
  editing"). Its window sorts and filters the rows in the application
  only (mitcad#4627, `app/build/BomSortFilter.hpp`): the rows stay in the
  model's order and the table shows a list of their indices, so that an
  edit, a product link or a refresh always reaches the listed row, and
  Copy, Save and Print take the rows as shown; `parts_list` and item
  numbering are unchanged.
- **Design properties** (mitcad#1088, `document/design_summary.rs`,
  `file/statistics.rs`): the design's summary is the root's property set
  `Summary` (no state of its own); its statistics (created, last saved,
  by whom, with which MitCad) are kept beside the definition state, not
  in it (as the preview, below) (`Document::statistics`, read
  apart from the definition in `file::load_parts`): undo, design
  comparisons and plain saves leave them, and only a stamped save
  (`Document::save_file_stamped`, the application's Save) that changes
  the file sets them ([reference/parameters.md](../core/model-api/src/reference/parameters.md),
  "Design properties"). The same save adds the open session's Open time
  and Active time to the totals there (mitcad#6378): the application
  counts them (`app/files/WorkTime.hpp`, `files/MainWindowWorkTime.cpp`)
  and gives the document the session's times, never the totals; the
  document knows how much of the session it has added already.
- **The design's preview** (mitcad#1539, `model-base/src/design_preview.rs`):
  the application's Save puts the 3D view's picture (a PNG, 256 px at
  most a side) into the file's top-level `preview`, kept beside the
  definition like the statistics and changed with them
  (`Document::save_file_previewed`: only when the file changes otherwise
  too). The command line tool's saves (mitcad#5009, `mitcad-cli`'s
  `--save` and `convert`, `Document::save_file_drawing_preview` in
  `model/src/file/drawn_preview.rs`) keep a preview the design has and
  draw one where it has none with the model's software renderer
  (`Document::render_preview`): the bodies it shows from the isometric
  view, 256 x 192 px; a design with no body to draw is saved without one,
  with a warning. The file managers' thumbnailer `mitcad-thumbnailer`
  (`core/thumbnailer`: model-base and the PNG writer of `core/preview`,
  no model, Qt or OCCT) reads only that field and scales it to the size
  asked for ([app/COMMANDS.md](../app/COMMANDS.md), "The preview in the
  design's file"). On Linux the command-line thumbnailer reads at most
  64 MiB of design input, with one extra byte to detect excess input.
  Windows Explorer's thumbnail and preview handlers in
  `mitcad-thumbnails.dll` (mitcad#1695, mitcad#7908, `app/thumbnails`, a C++ COM DLL)
  and the Finder's Quick Look extension `MitCadThumbnails.appex`
  (mitcad#1696, `app/platform/macos/QuickLookThumbnailProvider.mm`, in the
  bundle's `Contents/PlugIns`, `cmake/MacQuickLook.cmake`) read it through
  the same crate's C ABI (`thumbnailer/src/capi.rs`, linked as the static
  library `mitcad_thumbnailer_capi` of `core/thumbnailer-capi`, Windows
  and macOS).
- **Reorient Design** (mitcad#502, `core/model/src/reorient.rs`,
  `document/reorient.rs`): the whole design turned by quarter turns as a
  rewrite of its definition, every component but linked ones in its own
  coordinates. A turn is a signed permutation of the axes, so nothing is
  rounded. References and paths turn wherever a definition holds them
  through their JSON form (`geom_ref::to_turned_value`: an origin datum
  becomes the one the turn takes it onto, else the fixed plane or axis
  there), positions and directions outside references per feature type,
  sketches on origin planes get their own frame, sketches whose plane's
  frame follows the model axes get one from the turned design's
  evaluation (3D sketches too, mitcad#5038, and their patterns'
  references kept as JSON are read and turned as references), base
  features a Move, occurrences `R · T · R⁻¹`. The
  command computes the result and refuses it unless every body and
  occurrence is where the turn takes it. Faces and edges named by number
  are renumbered after the turned design, which is therefore built up to
  one such feature at a time (`turn_stops`, mitcad#7278), so that what
  follows is built once, with the right names
  ([reorient_design](../core/model-api/src/reference/solid-features.md#reorient_design)).
- **Mortise and Tenon** (mitcad#1012,
  `core/model/src/features/mortise_tenon.rs`): no kernel method of its
  own. The model places the tenon on the end face from the face's plane
  and edges (`Kernel::face_plane`, `Kernel::curves_of`: the width along
  the longest straight edge, the face's extent for the centring and the
  fit), builds the tenon and the mortise (the tenon grown by the
  clearance, its corners round by the tool's radius) as regions in code
  extruded by `Kernel::extrude_feature`, and changes two bodies in one
  feature: the mortise cut first (a tenon that reaches nothing is refused
  as such), then the tenon joined. A through tenon's length is where the
  mortise body ends along the tenon's middle (`Kernel::segment_crossings`).
  A count of tenons (mitcad#1063) spaces them along the face's long
  direction: their regions go into one extrusion per run of equal
  lengths (a compound of the runs for through tenons of different
  lengths), so the feature still cuts once and joins once
  ([reference/build.md](../core/model-api/src/reference/build.md), "Mortise and
  Tenon").
- **Wood Joint** (mitcad#2604, `core/model/src/features/wood_joint.rs`):
  Mortise and Tenon's model for woodworking joints, no kernel method of
  its own. Each kind (dado, rabbet, tongue and groove, bridle, box joint,
  loose tenon, dowel) is a plan of pieces on the end face (rectangles or
  circles, their middles, how much the holes are larger, blind or
  through, loose or grown), and one pipeline shared with
  `mortise_tenon.rs` (`EndFace`, `rectangle`, `extrude`,
  `through_length`) cuts the holes into the other part and joins what
  grows to the first, or cuts both parts and makes each loose piece a
  new body ([reference/build.md](../core/model-api/src/reference/build.md), "Wood
  Joint"). Not the assembly joints of `features/joint.rs`. The kinds whose
  shapes do not lie on the end face (dovetails, cross lap, biscuit, miter
  key, pocket hole, scarf) are prisms of their own in
  `wood_joint/shapes.rs`: a profile across the end face or along it in a
  frame of the face's axes, extruded along the face or across it, and
  sorted into what joins the first part, what is cut from either part and
  the loose pieces (a miter key trimmed to the parts by an intersection);
  measurements come from `Kernel::segment_crossings` and bounding boxes.
  Its parts and Mortise and Tenon's may be members placed as components
  of their own (mitcad#2825, `mortise_tenon/placed.rs`): each read by its
  occurrence path from the feature's component and moved into the
  feature's coordinates, its results moved back and owned by its
  component (`FeatureOutput::owners`, as an assembly cut of a component
  placed once); such a feature is a barrier of the recompute's ahead
  window (`recompute/ahead.rs`).
  Between BUILD parts of two components (panels, each its own component)
  the joint is BUILD's, not a feature (`core/model-build/src/panel_joint.rs`,
  `build_panel_joint`, reference/build.md "Panel joints"): the other part's cut is
  a box in its derived part's `cuts`, as timber joinery's housings are,
  and the panel's size parameter grows by the depth with its placing
  joint's shift moving it so that only the joined edge moves. The
  application's Wood Joint sends it for a dado, rabbet or tongue and groove
  from a BUILD panel's end face into a BUILD part of another occurrence
  (`CommandDef::modelCommandWhen`: a
  feature command that is a model command for some inputs).
  **Casework** (mitcad#2604, step 3, `core/model-api/src/casework.rs`,
  `add_casework`, reference/build.md "Casework") is a command of the api, not a
  feature: a cabinet, a box or a drawer made of ordinary features in one
  undo step, as Standard Box makes a box of board. Its plan (pure Rust,
  unit-tested) gives the casework's parameters, checks on their values,
  the panels as Box features placed by expressions of the parameters (on
  hidden construction planes offset from XY), the Wood Joints between a
  panel's end face and the part it goes into, Box cuts for the grooves of
  a panel held on all four edges (drawn at its size in them, so that no
  joint's end face is one a joint before it touched), and a cabinet's
  shelf-pin cylinders patterned up its sides. Parametric through the
  parameters: a size changed recomputes every panel and joint.
  **Router Edge** (mitcad#2604, step 6,
  `core/model/src/features/router_edge.rs`, reference/manufacturing.md "Router Edge and
  router bits"): no kernel method of its own. The router bit is the CAM
  crate's `RouterBit` (`core/cam/src/router.rs`, also a tool kind of the
  tool library), whose cutting edge is a half profile of lines and arcs.
  The feature works in the router face's plane in Rust: the picked edges
  (lines and arcs, their material side found with `points_inside`) are
  chained, split into runs at corners, run out past outside corners and
  stopped at inside ones where the bearing touches the next side (the
  face's outline gives the sides beyond free ends); a path's sketch lines
  and arcs the same way, run out through the body or stopped. Each run is
  one `sweep` of a section (the cutting edge less the bearing's radius
  for an edge, the bit's whole section for a path) with a fixed binormal
  along the bit's axis; each stop and corner is the bit's half section
  `revolve`d about its axis; they are joined and cut from the body. The
  same plan gives the bit's centre lines (step 7): the edges moved out by
  the bearing's radius, rolling round outside corners, stopped at inside
  ones, run on past free ends; a path as it is. They are the feature's
  output (`Extras::router`, a `RouterRun` with the bit, the face's
  plane and the depth; Router Edges are therefore not kept in the result
  store) and `Document::router_run` gives them to Router Edge milling
  (`document/cam/router.rs`), which places them in the setup's work
  coordinates and runs them with the engine's `ops::router_edge` and the
  matching cutting profile. Its cutting tip can be dimensioned separately
  from the modelled guide bearing, so the CNC bit follows the feature's
  original lines and arcs even without a bearing
  (`CamTool::engine_router`; the engine's `ToolShape::Router` is
  the cutter seen from below for the stock simulation). An inside corner
  onto a round edge stops the bearing where the edges moved out by its
  radius cross (`crossing`: line and circle, or two circles); a custom
  profile drawn in a sketch (`profile_sketch`) is read from the sketch's
  solved lines at evaluation. Wood Joint's sliding dovetail builds its
  groove with the same plan and tool (`routed_groove`: one path line,
  both ends stopped with the bit's round).
- **Shaft Spline** (mitcad#2646, `core/model/src/features/shaft_spline.rs`,
  `shaft_spline/profile.rs`): no kernel method of its own. The standards'
  sizes (ISO 4156, DIN 5480, ISO 14, ISO 286's deviations for the fit) and
  the closed outline of named segments (involute flanks fitted as
  B-splines with the gear profile's `fit`, circular root fillets solved
  tangent to flank and root circle) are worked out in Rust; the face is
  read as a seat (`seat.rs`: axis, end, diameter, hole), and Gear's
  `gear_sweep` sweeps the outline (in a ring for a shaft) into the tool
  the body is cut by, a run-out trimmed by a `primitive` cone. A mating
  spline reads its mate's definition and values, as a meshed gear does
  ([reference/holes-machine-elements.md](../core/model-api/src/reference/holes-machine-elements.md), "Shaft splines"); a
  mate in another component (mitcad#2708) through `mate_link`, an
  `OccurrenceLink`: every spline keeps tooth 1's frame as its mount
  `spline`, which the mating spline moves into its component
  (`EvalContext::linked`, recording the placements it reads) and measures
  about its bore's axis. The link is registered where the other links are
  (`policy.rs`, `joints.rs`, `reparent.rs`, `move_features.rs`,
  `save_component.rs`, `replace_component/picks.rs`); a hub saved as a
  design takes its mate's sizes and angle as its own values
  (`document/spline_mate.rs`, mitcad#6486).
- **Shaft Groove** (mitcad#6397, `core/model/src/features/shaft_groove.rs`,
  `core/model-leaves/src/features/shaft_groove/tables.rs`): no kernel
  method of its own. The standards' sizes are data (`core/model-leaves/data/shaft_grooves.json`, which
  `gear_profile::keyway` reads too); the face is read as a seat, as Shaft
  Spline's, and Gear's `gear_sweep` sweeps a ring or a keyway's outline
  into the tool the body is cut by. By Diameter looks the size up at each
  recompute and fails, naming the nearest sizes, when there is none. The
  size found and a keyway's length are reference parameters the feature
  owns (`settle_parameters`, set through `FeatureOutput::measured`), and
  the result keeps the frame `groove` as a mount. A library part whose
  mount frame names a groove's standard (`MountSpec::groove`) is placed on
  that frame, and its options are bound to those parameters
  (`document/grooves.rs`), so that a ring or a key follows the shaft
  through the ordinary parameters of a linked component. A hub's keyway
  reads its shaft's as a mating spline does, its `mate_link` registered in
  `policy.rs`, `joints.rs`, `reparent.rs`, `move_features.rs`,
  `save_component.rs` and `replace_component/picks.rs`, and is frozen in a
  hub saved as a design as a spline's is (`document/spline_mate.rs`,
  mitcad#6886)
  ([reference/holes-machine-elements.md](../core/model-api/src/reference/holes-machine-elements.md), "Shaft grooves").
- **Midsurface** (mitcad#2643, `core/model/src/features/midsurface.rs`,
  `Kernel::midsurface`, `geometry/src/midsurface.cpp`): the geometry
  finds the walls (lines into the material from points of each face,
  the pairs checked as offsets or planes at a small angle and thinner
  than they are wide), makes each wall's mid-surface, extends it through
  the material that is no other wall's slab and splits all patches by
  each other (OCCT's general fuse), keeping the pieces that hold part of
  their own footprint. The patches' thicknesses travel with the result
  (`Output::midsurface`, kept in the result store) to the
  `midsurface_patches` query; faces left out are a warning whose places
  are on the solid ([reference/sweeps-surfaces.md](../core/model-api/src/reference/sweeps-surfaces.md),
  "Midsurface").
- **Weld** (mitcad#2644, `core/model/src/features/weld.rs`): welds in the
  3D model with no kernel method of their own. The joint edges are found
  (or checked) with the kernel's queries: the first part's edges
  (`edges`, `edge_geometry`) on the second part (`boundary_distances`
  within 0.01 mm), the contact face by which of the edge's two faces has
  the other part's material beyond it (`face_point_normal`,
  `points_inside`), a tube's bore left out by a ray from the toe
  (`segment_crossings`). Each kind's section (a fillet's triangle, a
  groove's V, a stake weld's slab) is a sketch region in a frame square
  to the edge at its start, extruded along a straight edge, revolved
  about a circle's axis (`extrude_feature`, `revolve`) or swept along
  any other curve's own curve (`sweep`; mitcad#2745: the edge read at
  points at most 1 mm apart with `path_point` and its curve with
  `curves_of`, the section turned with the tangent without twisting
  about it); a spot is a
  circle extruded across the faying face; a continuous fillet's convex
  corners are its section revolved about the corner. A fillet's bead laid
  on curved faces is lofted a little into the parts, and the parts are cut
  from it where the weld leaves no flat-place gap (`wedge` and `fitted`,
  mitcad#7449), so that its legs lie on the
  parts' own faces and it joins with them. It is cut by copies of the parts
  on surfaces of their own (the kernel's `own_surfaces`): an edge holds one
  curve on a surface, so a boolean of two bodies whose faces share a surface
  object can take one's curve for the other's (mitcad#5992). That is a
  precaution: what refused the bead's join with its branch was the union's
  face merge (`UnmergedCurves`, below), not a shared surface. The pieces are
  united into one new body (a solid bead), or kept as the feature's
  curves (a cosmetic bead: `FeatureDef::makes_curve`). A solid groove
  weld cuts its preparation from both parts (`apply_tool`), opened by a
  bevel and a root gap of each side's own (`root_gap1`, `root_gap2`; one
  `root_gap` is half on each side, mitcad#6702), a solid fillet
  weld with a penetration (mitcad#6571) its bead from the first part. What is
  cut is a section of its own where the bead is not all of it
  (`features/weld/contour.rs`, mitcad#8210: a gap left empty, a groove's cap, a
  fillet's bevel that ends below its leg); a contour makes one side of the
  bead's section an arc. The
  bead's body is named `WeldBody<n>` (`display_names` in `document.rs`). A
  groove also runs along a seam (mitcad#6562, `features/weld/seam.rs`): two
  faces that look at each other across a gap, of two parts or of one part
  named as both, found by a ray across it (`segment_crossings`), its section
  midway between them and as wide as they are apart; a square groove without
  a root gap so follows the gap (mitcad#7511). Parts of other
  components are read through `links`, the second of two copies of one
  component, which are one body, through `other_link`, their points and normals moved
  between their coordinates and the weld's. A fillet along a curved edge
  leaves out the places where the parts' faces lie too flat to each other
  for it and warns of them (mitcad#7373, `features/weld/stretches.rs`): each
  stretch between them is a piece of its own, its legs bent with the faces
  instead of in straight steps. The result's
  `FeatureInputs::weld` (`WeldRuns`: the joint edges, the pieces, length,
  section, filler volume, the gaps, all around, a cosmetic bead's outline) is what
  the `welds` query
  (`core/model-api/src/welds.rs`), the lists' `welds`, BUILD's Welds tab
  and `propose_drawing_welds`' `from_model` read, and drawing views draw
  a cosmetic bead's outline from it, hidden by the kernel's segment
  crossings (`core/model-api/src/drawing_weld_beads.rs`); welds are not kept in
  the result store ([reference/solid-features.md](../core/model-api/src/reference/solid-features.md),
  "weld").
- **Save as Single Body** (mitcad#3421, `core/model/src/document/single_body.rs`):
  no kernel method of its own and no new state. It walks the evaluated
  instances (`Document::instances`), moves each visible solid into the
  chosen occurrence's coordinates (`Kernel::transform_shape`), puts them
  in one compound (`Kernel::compound`, not a union, so exact holes, gaps
  and apart solids stay) and writes a fresh `DocState` whose root holds
  one base feature with that body. The source document is only read; the
  new design keeps no link to it.
- **Discard History** (mitcad#3720, `core/model-commands/src/document/discard_history.rs`):
  no kernel method of its own and no new state. One `Document::apply`
  inserts a base feature of the component's bodies at the marker (shapes
  adopted through `with_written_from`, not read back), removes the
  features that made them (`DocState::remove_features`, their parameters
  made user parameters first) and re-points what stays with Replace with a
  Link's `Renames`, `relink` and `edit_def` (`save_component.rs`) and
  `DocState::follow`. Every rewrite of a definition through its JSON form
  (a copy, a rename, a repair, Explode Text, Reorient Design) shares
  `core/model/src/def_json.rs` (mitcad#6460): the parameters ride along as
  markers, and `Place` says which strings are texts and which references (a
  `source` is a text in a base feature and a reference in a sketch's
  projection). The features left alone (BUILD parts, sheet metal
  bodies and their setters, a kept joint's sketches and datums) are a
  fixpoint over the results' change heads (`ChangeHead::Set`) and the
  features' references. Flatten places each visible instance by
  `Kernel::move_shape` and keys its renames by the occurrences below the
  component, so a reference reads its path and its names together
  (`Pointing`): one body placed three times becomes three bodies, each
  followed by the references through its own placement. A feature outside
  that set a flattened body stays: where `Pointing` takes its picks to the new
  body, that one is `Document::body_before` the feature, which sets it again;
  else Flatten is refused (mitcad#7759, `discard_history/outside.rs`; whether a
  part was moved since is told by the placements the feature read,
  `Output::placement_read`). A body that a feature outside removed (a
  Combine's tool) goes the same way, the component's own too: it is not at
  the marker, so it is found in the results' change heads
  (`outside::bodies_at`, mitcad#7767). A hidden occurrence is not flattened,
  but for the bodies that a feature that stays names: `outside::hidden_in_use`
  lets `Pointing` rename every hidden body, and its faces for what names one
  without the body, and reads what each definition names then (mitcad#7773).
  Refused where a Derive copies by a component that goes (`from_component`). A
  feature outside that only reads a body, of any part or the component's own,
  has to read the same in the new one (`discard_history/readers.rs`,
  mitcad#7776): `Outside::read_otherwise` refuses where a feature set the body
  after the reader, or the reader's `Output::placement_read` differs from where
  the part is now. For a sketch, a datum and a joint a changed body will do
  where the faces, edges and vertices they name have the same surfaces and
  curves on `Document::body_before` the reader; a joint, whose reads are not
  kept, has to hold at the marker (`joints::relation_holds`) where a part was
  placed after it. The assembly features that the component keeps (without
  Flatten) are asked the same about its own bodies (mitcad#7786), and with
  Flatten the features left alone in it (a sheet metal body's setters) about
  the bodies inside (mitcad#7792). The bodies of a part that stays placed
  (`Taken::stays`) keep their features and are asked for their place alone, as
  the moves that the component made of it go, a used up one as it was before
  that (mitcad#7795, `discard_history/places.rs`): only down to the occurrence that stays, as its
  own features go on moving what is in it. A reader in such a part goes along
  with it (`Outside::seat`), so what it names is compared relative to it, and
  what is in no part inside did not go along. A cut with a scope that cut such a
  part, or names it, has to lie on it as it did (`Outside::cut_elsewhere`); one
  that an automatic cut did not reach and that was moved since is excluded by
  name. A body
  that a feature inside used up has no new one: `Outside::loses_a_body` refuses
  where a feature that stays named it before that, with Flatten or without. The
  cut scopes that stay are not renamed but planned (`discard_history/cut_scopes.rs`): they name components
  and find targets by themselves, so each new body is asked for whether the
  cut took it, and is left out where the cut left it alone or had it
  otherwise. An explicit cut that machined a placement outside
  (`Output::machined`) which would be its component's only one where the cut
  comes is refused, as it would change the definition then
  (`leave_placed_once`, mitcad#7774). A `context` beside
  them (a Combine's tool, a Move) is where the feature itself is seen: it is
  rewritten, but does not say where the names are from. A pick with a path
  of its own beside it (`to` and `to_occurrence`; `def_json::path_field`,
  mitcad#7756) is read by that path, and the other picks of the object are
  not. Names are read
  beside their body too (`def_json::body_beside`, `Renames::text_beside`;
  mitcad#7689), as Replace with a Link reads them: two bodies may have a
  face of the same name (both halves of a split the cut face). A store that
  names faces apart from their body hands them to the rename in an object
  with the field `body`. A body that Create Components from Bodies or a body
  transfer brought in had the same id outside: `CameIn`
  (`save_component.rs`, mitcad#7787) keeps the Remove Body that takes it out
  there, and both commands leave its names alone in every feature up to that
  one. After it every face named beside the body is the new body's, also one
  of a feature outside that stays, and so is one a sketch names without a
  body (`Renames::follow_bodiless`, mitcad#7791). Discard History, where sheet
  metal bodies stay, asks instead which body the feature found the name on
  (`discard_history/bodiless.rs`, mitcad#7869, mitcad#7873): on one that stays,
  the faces that the body's own features made keep their names, also those of a
  feature outside, though a body joined with it has them too. A feature outside
  that made the component with a sheet metal body in it stays with that body,
  as a body transfer does. A transfer that did not
  run brought nothing in and gets no Remove Body. The components inside that
  go with the component are read as it is itself (Flatten's
  `gone_components`, the link's `only_held`, mitcad#7796), and the design
  that Save Component as Design writes has the bodies that features outside
  made in them (`freeze_made_bodies`). A body that a feature
  outside made from a renamed one (a Derive's copy, a Combine's result) has
  the old names in its own faces': `Document::made_names` (`document/made_names.rs`, mitcad#7702)
  computes the changed design before it is taken, only where something
  names such a face, and finds each face of the body again by its surface,
  area and box. The commands' edits are closures for it, made again from the
  start with the names found; what such an edit does must depend on nothing
  but the state it is given. The settings that such a body keeps by its
  faces' names (`BodyAttributes`) follow by the same names
  (`DocState::follow_made_settings`, mitcad#7708); a setting whose name finds
  several faces is on each of them afterwards. What stays placed
  (linked, library, BUILD and sheet metal components) has an occurrence for
  each path that led to it (`StandIns`, `document/kept_placements.rs`,
  mitcad#6654), as an occurrence in a sub-assembly is one however often that
  is placed; what is kept by an occurrence's id alone is copied there: a new
  store of that kind is added to it. A body's
  `PropertyStore` entry (`PropertyOwner::Body`) is copied to each new body
  made from it in the same step and dropped for the removed body
  (mitcad#3764, `carry_properties`).
- **Clone Body** (mitcad#3834, `core/model-commands/src/document/body_clone.rs`):
  no kernel method, no new feature type and no new state. One
  `Document::apply_checked` adds an existing `move` with `copy` and the
  identity and a `component_from_bodies` on its copy at the marker in
  the body's component (refused, nothing kept, when the copy did not
  build); a second, recompute-free step names the component after the
  new body and is merged into the first (`merge_undo`). A body's own
  timeline (`Document::body_timeline`, the `body_timeline` query of the
  application's body filter) reuses the final-bodies classification of
  what each feature may change (`recompute::writes`, re-exported
  `pub(crate)`), walked forward from the body's creator and following it
  into the component a `component_from_bodies` makes, plus a worklist
  backwards over `FeatureInfo::references` (a referenced feature that
  makes bodies brings its bodies' steps before the referencing one).
- **Envelope** (mitcad#1271, `core/model/src/features/envelope.rs`,
  `features/envelope/wrap.rs`, `document/envelope.rs`): no kernel method
  of its own. The kernel tessellates the source (`Kernel::triangle_mesh`);
  the wrap is plain Rust on a voxel grid of half the detail size (mark,
  close by one cell with the outside flood-filled between, make
  well-composed, take the surface in runs of flat faces), so it is tested
  without OCCT; Convert Mesh's `faceted_solid` merges the surface into
  planar faces and `Kernel::boundary_body` builds the solid. Its Box
  shape (mitcad#5019) needs no kernel method of its own either: the tight
  box of the bodies (`Kernel::bounding_box`, a body turned into the
  chosen frame first by `Kernel::transform_shape`) and of picked faces,
  edges and points (mitcad#7911, `features/envelope/picked.rs`:
  `Kernel::face_bounding_boxes`, `Kernel::edge_bounding_boxes`), grown and
  rounded in plain Rust (`sized_box`), built by `Kernel::primitive` as a
  box. The
  same `build` serves a linked component shown by its envelope
  (`Document::set_link_envelope`): its base feature then holds the one
  envelope body instead of the design's bodies, and the link records the
  detail size (`ExternalLink::envelope`), which `update_links` uses
  ([reference/solid-features.md](../core/model-api/src/reference/solid-features.md), "envelope").
  Each occurrence chooses (mitcad#1276): one shown otherwise than its
  component goes into another component linking the same file (made for
  it when none is shown so), so a component holds either the design's
  bodies or one envelope and the renderer needs nothing of its own. Joint
  origins on the design's faces resolve in the component that shows it in
  full, or, when the component itself is switched, from the frames they
  had in full (`ExternalLink::frames`, `joints::envelope_side`). Both
  `link` fields make a build before them refuse the design file.

### Units

The default is metric wherever a unit is chosen: document (mm), import and
export units, thread and hole tables (ISO first), materials and mass
properties, grid and settings. Inches only by choice. An imported file's
own units are kept. New designs start in the user's default units for new
designs (Preferences › Design, mm by default, mitcad#1036): the unit is
the new document's initial state (`Document::new_design_in`, a project's
`new_design` with `units`), with no undo step and no modified mark.
The DXF exports (a sketch's, a Flat Pattern's, a face's, a cut sheet's and
a drawing's) write the design's own length unit unless the export names
another (`units`, mitcad#1408): an inch design's DXF is in inches
(`$INSUNITS` 1, `$MEASUREMENT` 0), a millimetre design's in millimetres;
`mitcad_model::exchange::dxf_in_unit` scales the millimetre drawing.
A face's DXF (`export_face_dxf`) of a planar face is the body's outline
seen along it, or with `outline` `face` (mitcad#5281) the face's own
boundary (`Kernel::face_boundary`) moved by its occurrence and seen in the
same frame, joined into loops whose nesting tells exteriors from holes
(`model-drawing/src/face_outline.rs`); of a cylindrical or conical face, the face laid flat at its
own surface and size (mitcad#4131): the kernel's `face_development` (the
curved-sheet development of `Kernel::sheet_face_development` with the
neutral surface on the face, a cone's apex allowed), its edges made into
regions as seen from outside the body (`sheet/developed_face.rs`) and
written as a cut sheet's part (`model-drawing/src/developed_face.rs`).
The application offers the command for the faces that development takes
by their surface (mitcad#4205): the pick's `plane`, `cylinder` and `cone`
kinds, and a face of another stored surface that the geometry library's
`develops_flat` takes by the same test `face_development` makes (an oblique
cone, mitcad#2491), read in the UI from the body's shape.
Flatten (mitcad#6260, `geometry/src/flatten.cpp`) lays several faces flat as
one surface body with the same development: `detail::flat_face`
(`face_flat.hpp`) tells one face's outline edge by edge and opens a closed
face along the straight line through a point, the faces are placed beside
each other across the edges they share, and the body is built from the flat
outlines, a fold one edge of both faces. The folds and their angles are part
of the feature's output (`Extras::folds`), which the result store
does not keep, so a Flatten is evaluated again when a design is opened;
`Document::flat_folds` finds them on the body for `export_face_dxf`'s bend
lines.
Rebuild Surface (mitcad#6976, `geometry/src/rebuild_surface.cpp`) fits a
B-spline face again over its own parameters by least squares, one way and
then the other, with the rows of control points at its edges held by the
derivatives there; a fit counts only when the comparison of the two faces
says that it is within the tolerance and keeps its edges. What became of
each face is part of the feature's output (`Extras::rebuilt`), which the
result store keeps, so that the panel's readout is there when a design is
opened again and the feature edited; the preview reports it as
`rebuilt_faces`.

## Geometry kernel

The `Kernel` trait (`core/model-base/src/kernel.rs`) is grouped by feature
family. New methods default to `Err(Unsupported)`, so the mock kernel
implements only what tests use. Bridges are split per family
(`core/ffi-kernel/src/kernel/<family>.rs`, `geometry/src/<family>.cpp`) and share
the `Shape` type.

- Inputs are plain structures: profile regions as loops of named segments
  (`Line`, `Arc`, `Circle`, `Ellipse`, `EllipseArc`, `BSpline`) plus a
  `SketchFrame`. Results are `Shape` handles whose faces carry names.
- Query results are kernel-independent descriptions: a planar face's
  origin is the projection of the model origin; a surface of revolution's
  axis points along its largest component.
- Volumes and areas are integrated per face, span by span with fixed
  Gauss rules (`geometry/analysis/src/face_integral.cpp`, mitcad#140). The
  integral over the face's domain in the parameter space becomes one along
  its boundary curves (Green's theorem, as in OCCT's `BRepGProp`) of an
  integral across the surface. Both are split where the integrand is not
  smooth or a piece would be too long for a fixed rule: across the surface
  at its knots (B-spline surfaces, the curves of extrusions and
  revolutions, the basis of offsets, also of an extruded or revolved offset
  curve, for which OCCT reports no intervals, mitcad#7155) and every eighth
  of a turn of an angle parameter; along a curve at its knots, where it crosses a knot line of
  the surface, and the same angle steps. Each piece gets Gauss points exact
  for a polynomial piece's second moments (8 for cubics), more for
  rational and offset geometry, and rational spans are taken in quarters
  (an area's square root has branch points near them). The number of
  points depends on the geometry only, so a face always measures the
  same; faces of every kind come within 1e-9 of their exact values in the
  tests. Which way round a solid is, is told by this volume too
  (`oriented_solids`, for the interference check, contacts, sections and
  comparisons): OCCT's fixed rule, at most 61 points along a whole boundary
  curve, gave the long thin bead of a fillet weld round a slanted pipe
  branch -10 232.6 mm³ for 1 697.6, and turned inside out it had the whole
  of each pipe in common with it (mitcad#7449). A B-spline face of many spans whose boundary curves have many
  pieces is not integrated across anew for each boundary point
  (`condense`, mitcad#7336): the points of one span along are put onto
  twice its Gauss points as nodes, which hold the same sum (exactly for the
  volume), and the whole pieces across are evaluated there only: 1.1
  million surface points instead of 20 million on a face of 45 x 97 spans.
  A piece the nodes do not resolve is integrated at every point as before,
  as are all smaller faces. The integral of a B-spline face of at least 16
  spans that takes 10 000 surface points is kept
  (`geometry/analysis/src/kept_integrals.hpp`) for the next body with the
  same face, as a join leaves most of a body's faces: found by the numbers
  of its surface and boundary curves, not by its address nor, where a rigid
  motion took the face from its surface (a pattern's copies share the
  source's surfaces), by its place (`face_sums`, mitcad#8151). It is taken about a
  point of its own and moved to the one asked for, so that it is the same
  to the last bit kept or made anew. At most 4096 faces and 32 MB of keys
  are kept, those not asked for the longest go first. A join keeps the volume it checks its result by
  with the body's area and centre, from one pass
  (`encloses_negative_volume`). OCCT's rules do not follow spans: the fixed one takes at most 61
  points across a face and along a boundary curve (a hole bounded by a
  cubic of 132 spans, an intersection curve stored in a file, took 141 mm²
  off its face, mitcad#139), and the adaptive one never refines across the
  face (its error estimate there starts at zero and is never set) and
  drops one span of a boundary curve of more than 1953 spans (a stored
  thread's crest bounded by helices of 2574 spans lost 1.4 % of its area).
  Where a boundary curve ends short of the vertex it shares with the next
  one, a gap the vertex's tolerance bridges in a valid shape, the loop in
  the parameter space is closed by a straight segment (mitcad#325: a
  fillet's blend face whose curve stopped 0.36 mm short of a vertex of
  0.74 mm tolerance measured 4.38 mm² instead of 6.64, and the body 3.5 mm³
  off the file's). The one side face of a loft with Tangent Edges Merge, a
  periodic surface joined only C1 inside it, and its offsets are split at
  their knots like any face: OCCT's fixed rule measured such a loft 11 %
  low and the inside wall of its shell negative, the reported measures
  are held within 1e-4 of OCCT's Gauss-Kronrod rule on a copy split at
  the C1 lines and within 5e-3 of a mesh (mitcad#2309,
  `geometry.merged_loft_volumes`). The integrals across the face are
  taken piece by piece for a chunk of the boundary's points at once,
  ordered by their outer parameter, each point's sum still adding its
  pieces in order: a B-spline surface (or a swept surface's curve) keeps
  the polynomial of the span it last evaluated, and point after point
  every piece across was a new span (mitcad#4882). The volume and the
  area come from one pass over the points
  (`analysis::volume_and_surface_properties`, the bodies query), and an
  import's built body is measured before and after its solids are
  oriented in one pass too (`analysis::body_measures`: a reversed face's
  volume integral is the other's negated), each to the last bit as the
  integrals on their own; the build keeps the measures with the body's
  `Shape`, so the replay's comparisons do not integrate it again. With
  `MITCAD_IMPORT_TRACE` set, a sum of over a second names its slowest
  faces (surface kind, pieces across and along, boundary points, points
  evaluated), and the stored body builder prints each body's steps (built,
  healed, checked, measured, with the edges healing projects onto each
  kind of surface, closed and periodic ones apart; and of the build before
  healing, the time its curves, its surfaces, the rolling-ball blends walked
  for them, and its faces' loops took, mitcad#4954; the same text is in
  the build's report, `BuildReport::build_steps`, trace or not, and the
  `.sldprt` report's bodies carry it, which `sldprt.corpus.*` prints for a
  slow part's large bodies). A measured body that
  OCCT's checker accepted once healed is not checked again before it is
  returned (mitcad#4954). Healing starts the projection of each edge end onto a
  B-spline, Bezier, extruded or offset surface with a search of a grid
  over the whole surface; the builder gives such faces' edges their curves
  first by walking each loop from one search, each point found from its
  neighbour as healing steps along an edge, and keeps a curve through the
  points where it stays within the build's tolerance of the points' own
  curve on the surface (mitcad#4954, `BuildReport::walked_curves`; faces
  on closed, periodic or singular surfaces stay healing's). Only FreeCAD's reference check measures with OCCT's fixed rule
  (`fixed_point_properties`), as FreeCAD does. `Shape` caches its measured properties and bounding box
  behind a lock. Operations may read the same input shapes on several
  threads at once (the `.f3d` import's workers, mitcad#95): they never
  modify their inputs, and those whose OCCT algorithms write into their
  inputs' sub-shapes work on copies (below). A shape must still not be
  triangulated while another thread computes with it (OCCT stores the
  triangulation in its faces).
- Whether a surface closes on itself is asked with `ends_meet`
  (`geometry/src/surface_ends.hpp`) where an operation continues a face's
  surface past its ends (Replace Face, a parting line's drafted surface, a
  shell's cavity, the space under a cut-out) or asks whether it has an end
  there (a draft's refusal): OCCT's `IsUClosed` and `IsVClosed` compare the
  end weights of a B-spline to the last digit, and the rounding round a whole
  rim, closed to 1e-14 mm, does not say so. Continued, it would run over
  itself. `say_closed` then gives the copy one seam (W-355, W-492). A curve
  whose side is continued along it (`along_curves`) is measured the same way,
  by its two ends (W-494).
- Boolean results get coplanar faces and collinear edges merged, unless
  the merge breaks a result OCCT's checker accepted or fails on it (OCCT's
  merge of B-spline faces trims a surface that closes on itself past its
  bounds, mitcad#2538); the result then keeps the faces as the operation
  left them. Edges the operation
  leaves inside a face of its result, bounding no face (an edge of one
  operand lying on a face of the other, which OCCT's fuse keeps as an
  internal edge), are taken out of it (mitcad#1371): a later fillet over
  such a face gave self-intersecting wires. An edge whose two curves on a
  face's surface lie on each other (a seam of no width) keeps one of them
  (mitcad#3982, `single_curve_seams` in `geometry/src/boolean.cpp`): OCCT's
  merge leaves such an edge where a face on a periodic surface is bounded
  along its seam line from one side only (a tube's cylinder with a web
  joined along its seam line, the web's flat face tangent to it there),
  and OCCT then takes the edge for the face's seam; the face's sections
  with other faces were lost along it, and every later cut of the tube
  removed nothing. An edge a face uses once but stores two curves on, a
  period apart, keeps the one curve of its use (mitcad#4417, the same
  function), unless another face on the same surface uses it too: a
  cylinder or a drafted cylinder's cone cut flat along the line of its
  seam down to a step keeps the piece of the seam line above the step,
  which bounds the side from one side only, with both of the seam's
  curves. The checker passes that, but OCCT's rounding took the piece for
  a seam, and a fillet of the edge between the top and the cut face came
  out invalid at any radius. Where the face has another edge at the same
  place (a seam split into one edge for each side), or where the two faces
  meet tangentially along the edge (normals within a degree), the edge
  stays as the boolean made it: bosses joined by a web whose arc sides run
  tangentially into them leave such edges, and with one curve each the
  rounding of the web's top strips went another way, one case past the
  kernel's time limit instead of refused (core.fillet_web_reported.strips).
  The edge of mitcad#4417 is sharp (the cut face meets the side at a right
  angle). A tangent edge whose two curves lie on each other is still a
  seam of no width and gets one curve (mitcad#4024): the edge of
  mitcad#3982 is tangent (the web's flat face on the tube's cylinder), and
  leaving it as the boolean made it brought back the cut that removed
  nothing. `MITCAD_BOOLEAN_TRACE` lists each such edge with its angle.
  The same body's shell failed with either face at the cut removed: the
  seam below the step, the cut's edge above it, the step's and the cut
  face's edges share a vertex, and the offsets of the step and the cut
  face move their corner off the seam's line. Shell first turns the seam
  of a face round an axis that has an edge used once along its seam's
  line away from that edge (`detail::seams_moved_from_lone_edges` in
  `geometry/src/moved_seams.cpp`, as Cut, Join and Intersect move a seam
  from a tool body, mitcad#3678); no other body is changed. Draft moves
  the seam of a drafted wall that ends at a corner of the wall's outline
  to between two corners where the kernel's draft of the body as it is
  fails (`detail::seams_moved_off_corners`, mitcad#6375): the corner of a
  side plane beside the axis turns round the axis as the wall leans, the
  seam does not, and the corner left on the seam's line made the result
  invalid. Fillet and Chamfer move a seam that ends where a selected chain
  ends on a lower rim (two extrusions from one sketch of crossing circles)
  away from that chain before they build
  (`detail::seams_moved_off_edges_beside`, mitcad#6955). The edge of
  mitcad#4417 runs
  along the line, more than ten times as far along the axis as its points
  may lie off it (mitcad#4918): a boss joined on a spline block, its rim
  touching the side at the side's closing point, keeps of its foot circle
  an arc under a tenth of a micrometre long between its seam's end and that
  point, all of it within the bound of the line; its seam was turned to the
  far side for it, and the kernel's Rounded wall of that body came out
  invalid (a shell of two faces as its solid), while the body as it is gets
  the exact wall (`geometry.shell_rounded_boss_beside_spline_side`).
  A half torus whose notch, cut into its flat face's rim, lies within the
  wall's thickness of the torus's seam (or crosses it by a fraction of a
  micrometre, splitting the seam in two), with the flat face moved out by
  Offset Face, failed its closed shell ("the offset faces do not close
  up", mitcad#4662): the kernel's offset stopped where the notch's wall,
  offset, grows across the seam. The same body with the seam a quarter
  turn away was shelled. Where the shell fails, it is built once more on
  the body with the seam of each face round an axis whose own edges come
  within the wall of the seam turned to the free angle nearest a quarter
  turn from those edges (`detail::seams_moved_from_near_edges`; the faces'
  names kept), and with the edges that meet at the old seam's vertices
  joined where two between the same two faces continue each other there
  (OCCT's `ShapeUpgrade_UnifySameDomain` on edges, every other vertex
  kept): the old seam's end on the rim leaves a rim edge shorter than the
  wall between it and the notch's corner, which the offset of the notch's
  wall would swallow; with the seam moved alone the shell still failed. Where that fails
  too, the first failure stands. A seam in pieces is moved too: the face's
  other edges then close into its two loops end to end (`layout_of`).
  A seam is an edge the face uses twice, once each way, on p-curves a
  turn apart (`is_seam`): Offset Face's added cell leaves its torus faces
  on the body's torus surface itself, and OCCT keeps the two p-curves of
  a rim edge between two faces on one surface as a pair, so
  `BRep_Tool::IsClosed` alone takes that rim for a seam (the move was
  refused on it: "its outline is not two loops round the axis"). The
  moves from a tool body and from lone edges along the seam's line
  (mitcad#4417) keep `BRep_Tool::IsClosed` (`seam_edge`): with the
  stricter test the half-raised disc's shell with its lower top removed
  failed. The move alone still left the shell failing: the cell's band, cut through
  by the notch, is split at the surface's line at u = 0 into a face and a
  strip between the notch and the line (0.1 mm wide, narrower than the
  wall). So before the seams move, two faces on one surface round an
  axis, without seams, that meet only along that line are made one
  (`merged_at_seam_line`: rebuilt on the surface turned to an angle
  neither reaches, the rim edges at the line's ends joined, both faces'
  names on it). Of an edge that comes within the wall of the seam only
  at one of its ends, that end alone counts as near (`edges_near_seam`):
  with the notch across the seam, the rim edge from the notch's corner
  just beside the seam runs round the whole axis to its other corner, and
  its whole length left the moved seam no free angle. Where the shell after a seam moved off a lone edge
  (mitcad#4417) fails, the shell goes on to this retry; the first failure
  stands where all fail. Only the try whose failure stands puts it in
  words (`shell_built`'s `worded`, mitcad#5467): the tries after it pass
  their failures on as they are, without the steps that only word them
  (whether the Rounded shell type builds the wall, which ran the kernel's
  offset and every way of the cavity once more per try, and the checks of
  corners and edges); the shell's result and its message are the same.
  What that one try works out serves its later steps (mitcad#6070): while
  a shell is built, `ShellMemory` (`geometry/src/faceops.cpp`) keeps each
  moved corner, and with `CavityMemory` (`geometry/src/shell_cavity.hpp`)
  the body the Sharp cavity worked on, each body with faces taken away
  and how much that changed it, for the Rounded cavity asked after it
  (never within one cavity: an offset widens its body's tolerances, and
  faces that did not come away before it may after it). The question
  whether Rounded builds the wall, which took 9 to 22 s of a refused Sharp
  shell, then runs little more of its own than the kernel's Rounded
  offsets; a "yes" is still a wall built and checked.
  Within one cavity, the body without its roundings nowhere wider than the
  wall goes from the cavity of the body as it is to the cavity with the
  cuts along cylinders filled (`WithoutRoundings`, mitcad#6327): a copy
  made before that body's own offset, whose cuts are filled first. The
  offset has failed on those roundings already, and taking them away again
  from the filled body took as long as the first time. The cavity still
  keeps the wall from them, and where nothing valid comes of it the cuts
  are filled on the body with its roundings. Test:
  `geometry.shell_twisted_tower` (the roundings taken away once).
  After an inward offset that crashed the next cavity works on a fresh
  copy. Whether taking faces away changes the body too much
  (`measured_change`) is settled at the first pieces that hold more than
  allowed. Faces taken away together are of use only when all of them go,
  so the removal ends at the first group that stays (port patch 6070,
  `SetStopAtFirstFailure`): on the reported joint's sixth body, one of
  whose slivers cannot go, the kernel went on with the other groups and the merge of their
  faces, and the result was dropped. Whether only the narrow parts went is
  measured (two booleans of the whole body) once the kernel's wall without
  them stands (`narrow_parts_gone`): on its fifth body that wall fails, and
  the measure had no use. This last way starts from the body as it came to
  the cavity (`CavityBody::untouched`, a copy of its own), not from the one
  the cavity's offsets have widened the tolerances of; the Rounded question
  gets the same copy, and with it the parts already taken away.
  Where the ways that offset the body fail on an open sharp shell whose
  kept faces meet along sharp convex edges only, the cavity is what lies on
  the inside of every moved surface, each intersected with every other
  (`cavity_between_moved_faces`, mitcad#7296): the inside of a face that
  narrows towards one end may stop before the wall does, and the insides of
  its neighbours then meet along an edge the body has not. The pairs of
  moved faces are intersected, and their distances from the kept faces
  measured, beside each other on all cores; so is the cut of that cavity.
  The search of every hollowed body for solid where the void belongs
  (`solid_where_void_belongs`) takes the layers of its grid of points
  beside each other too, and asks the body before the result. Test:
  `geometry.shell_loft_blunt_to_sharp_edge`.
  No refusal comes earlier than the ways it follows: a corner
  whose moved surfaces do not meet does not prove that none of them
  builds the wall. Tests: `geometry.shell_combined_sphere_loft_plate_narrow_parts_kept`,
  `cli.shell_combined_joint_reported_v5` and `_v6`.
  Where no other way builds the cavity, the parts of the faces narrower
  than the wall beside a concave edge are left solid. With sharp joins only
  those the inside of the wall runs past whole go first
  (`detail::passed_by_sharp_wall`, mitcad#6807): along a convex edge with a
  kept face the inside draws back by the wall times the tangent of half the
  angle between the normals, along a concave edge or a removed face it runs
  on past the edge. A sliver of a loft's end beside a ball goes; the side of
  a plate as thick as the wall, between a loft leaning out over it and the
  removed bottom, keeps its inside. The cavity so built must keep the wall
  from the narrow faces not left solid; else all of them are left solid, as
  with rounded joins. It is built on a copy of the body made before the
  first offset, as an offset widens the tolerances of the body it runs on,
  also where it fails. On `_v5`'s body the 2 mm wall was 1.08 mm beside the
  plate's sides while they went with the slivers. Tests:
  `geometry.shell_combined_sphere_loft_plate_passed_by_sharp_wall` and
  `cli.shell_offset_family_reported`.
  Test: `geometry.shell_cylinder_tangent_cut` (a cylinder with a cut
  whose arc is tangent to the side and to the cut's line, each shell
  ending within 30 s; its part `reported`, a cup with a notch through its
  side, shelled Sharp with the top, the notch's round alone, the pocket's
  floor or the bottom removed, and closed, each held to its volume, OCCT
  port patch 6287, mitcad#6287). Test: `geometry.shell_half_torus_notch_at_seam`
  (the stress item's body rebuilt in the geometry library, mitcad#4921: the
  notch across the seam, Offset Face then the closed Shell, its wall that
  of the same body with the seam a quarter turn away).
- Trim Surface of faces across a seam line
  (mitcad#5417, GitHub mitcad/Mitcad#1743). A cap cut out of a cone over
  the cone's seam line (a cone intersected with a cylinder standing on
  that line, its conical face taken by Reference Faces) is one face with
  one closed edge and no seam edge: the merge after the boolean
  (`SimplifyResult`, the kernel's unify of same-domain faces) takes the
  seam edge out and puts the face on the cone trimmed to one turn around
  it, a surface no longer periodic, so that the cap's curves run from one
  side of the cone's line to the other. The split places the tool's edge
  on such a trimmed cone at angles in [0, a turn), jumping a turn where
  the edge crosses the line inside the face. Such a large cap trimmed by a smaller
  one on the same cone gave the ring when the small cap's closed edge
  started on the line, and an invalid result (its two loops crossing,
  the face left uncut) when that edge started beside the line and crossed
  it partway along: the cut depended on where the tool's closed edge
  starts, not on the faces. Trim (`trim_surface` in
  `geometry/src/surface_edits.cpp`) makes a trim that fails or whose
  result is invalid again (`detail::with_patches_turned_on_failure`) on the body
  and the tool body with each face that lies on a surface round an axis
  (or on such a surface trimmed, taken for the whole surface) across its
  line at a whole turn, without going round the axis, rebuilt on that
  surface, periodic again and turned about the axis so that the line lies
  opposite the face's middle (`detail::patches_turned_off_seams` in
  `geometry/src/moved_seams.cpp`: the same edges and vertices, each
  edge's curve on the face moved by the turn, the faces' and open edges'
  names kept); the face is the same set of points. With the line away
  from both caps neither closed edge crosses it. The first trim stays
  wherever it is valid, so every trim that worked keeps its result; the
  first failure stands where nothing turns or the second trim fails
  too. Split Body of a surface body does the same (below) and divides the
  face in both sets. Split Face is not affected by where the edge starts:
  it cuts a face where the section with the tool crosses it, which a tool
  face lying on the face's own cone does nowhere, and refuses the same in
  both sets. Test:
  `cli.trim_cone_cap_beside_seam_reported` (the reporter's two sets, the
  small cap's cylinder turned to five more angles, and both sets' faces
  given to Split Body and Split Face).
- Trim's Keep All Pieces (`TrimInput::keep_all`, mitcad#8120) copies the
  topology of every piece (`detail::InputCopy`), so that each has the cut
  as an open edge of its own, as a piece kept alone has it. The pieces of
  the cut share its edges, and sheets on shared edges are one piece to
  `connected_pieces` (Separate Pieces). What is a piece, and that a tool
  must divide a sheet, is decided as for Split Body below
  (`detail::divided_sheets`). Pieces kept by points are grouped by the
  distance from the whole tool and stay on shared edges, as older designs
  have them.
- Split Body divides a solid into the result's solids (`split_body`,
  `FaceNamer::pieces`) and a surface body into sheets (`split_sheet` in
  `geometry/src/split_sheet.cpp`, `Kernel::split_sheet`, mitcad#8127); the
  feature asks for the one or the other by `Kernel::body_kind`, and every
  other user of `split_body` gets solids only. The cutter and the split are
  the same. A sheet is a group of the result's faces joined through shared
  edges that are no cut (`detail::divided_sheets`, `detail::own_sheet` in
  `geometry/src/surface_groups.hpp`, which Trim's Keep All Pieces uses
  too), copied so that
  the cut is its own boundary; nothing caps it. An edge is a cut when it
  lies on a face of the tool, but where the tool lies on the faces on both
  sides of the edge only when another tool face crosses there: a sheet on
  the body's own surface cuts along its boundary and leaves the joints under
  it. The distances are measured from the tool's faces, as every edge inside
  a tool solid is at no distance from the solid. Sheets a body held apart
  before count as no division: the faces of each are grouped on their own,
  also where the tool runs along two that touch. A split that fails is made again with the
  faces turned off their seam lines, as Trim's. Tests: `test_split_sheet`
  (`geometry/tests/test_split.cpp`), `cli.split_surface_bodies`,
  `cli.trim_cone_cap_beside_seam_reported`.
- A Cut whose target has no solid and whose tool has one (mitcad#8126) goes
  to `detail::cut_sheet` (`geometry/src/sheet_cut.cpp`) from
  `merged_boolean`, before the pieces are taken as solids: an extrusion's,
  and every other cut's that uses the shared calculation. It splits the
  sheet by the tool's solids and classifies points inside every split face
  against them: a face inside goes, a face outside or on the boundary
  stays, and points of one face on both sides are an error, never a guess.
  So "not touched" (no face inside), "trimmed" and "wholly removed" (every
  face inside) are told apart by the faces and not by an empty result. Face
  names come through the split's history; a split that took nothing away
  beside a face is merged again. The pieces are the groups of joined faces
  (`detail::joined_faces`); the first piece of every sheet the body held
  apart stays in the body. A cut that fails is made again with the seam
  lines moved away from the tool. `removed_material` shows what such a cut
  took by `detail::sheet_without`. Tests: `geometry.sheet_cut`,
  `cli.cut_surface_8126`, `cli.cut_surface_reopened_8126`,
  `cli.cut_surface_scope_8126`.
- A sweep up to a body `through` it (to its far side; `detail::trimmed` in
  `geometry/src/sweep.cpp`) is split by the body into pieces, in columns
  over the parts of the profile where the profile starts on or in the
  body, and keeps each column's pieces up to its last piece inside the
  body. A piece is inside where its one point is, or else where any point
  just inside one of its faces is (mitcad#4068, `holds_any_of`): the split
  can leave the body's material and the empty space beside it in one
  piece (a ring profile across a groove in the body's top, its column
  walls along the groove's top edges, the groove's faces not parting the
  column), and the one point of such a ring (its centre lies outside it)
  fell in the groove, so that column was left out. OCCT's common of such a
  piece with the body is empty (their faces coincide), so the piece is
  not measured by volume. A piece that reaches the sweep's far end is not
  looked at again: the sweep runs past the body's whole length.
- Touching regions as one (mitcad#7819, `extrude_sides` in
  `geometry/src/extrude.cpp`): the extents that sweep each region of the
  profile on its own (up to an object, from a curved face or a slanting
  plane, two sides of different shape) also sweep the regions that share a
  piece of a sketch curve as the one region of their outline
  (`touching_joined` in `geometry/src/touching_profiles.hpp`, as an emboss
  does), and take that solid where it is as large as the regions' own
  parts together: it has the faces and edges of an extrusion of the outline
  alone, a cap or a side in one piece under the names of all its pieces.
  The caps take their names from the parts' caps that lie on them
  (`named_by_region`): up to an object with a step, each end face is named
  after the regions that end there, not after all of them.
  Fused from the parts, the pieces of a cap on the object's surface were
  put together by the kernel's face merge, and a Draft of such a body
  failed (a ball whose pole and seam lay on the profile's edge). Where the
  outline's sweep is another solid (an object that ends one region's sweep
  before the other's), has caps the parts' do not cover, or cannot be made (an
  outline that touches itself at a point), the regions' parts are fused as before. A Distance extrusion
  sweeps one prism a region and fuses them; a taper merges touching regions
  first (`merged`).
- Faces on one surface (mitcad#1261, `join_same_surfaces` in
  `geometry/src/face_join.hpp`): OCCT's merge after a boolean takes its
  linear tolerance from the fuzzy value, none for an exact operation, so
  pieces of one plane, cylinder, cone, sphere or torus whose surfaces lie
  more than a few 1e-8 mm apart stay separate faces with an edge between
  them (the arcs of a solved sketch's circle as a cut's wall, the wall
  going on from a rim), as do all faces where the merge broke the result.
  After Join, Cut and Intersect, fillets, chamfers and extrusions of
  several profiles, faces whose surfaces agree within 1e-6 mm and 1e-9 rad
  (whatever their frames; two planes without an angle limit, by how far
  each face lies from the other's plane at the corners of its bounds,
  within 1e-6 mm, the merge then given the group's angle and the joined
  face's edges their distance from its plane as tolerance, mitcad#5727;
  faces that are only sides of two different sketch curves also need their
  planes within 1e-9 rad, as a sketch's lines at a hair's angle are the
  file's own and the stored bodies keep their sides apart, mitcad#5840),
  that face the same way and meet along an edge
  are joined: OCCT's merge with that tolerance, on a copy of the body,
  allowed to remove only the edges between them and to join only the edges
  along them. Before it, each piece of a cylinder, cone, sphere or torus is
  put on its group's first piece's surface (its edges' curves moved by the
  map between the two surfaces' parameters, u' = ±u + b, v' = ±v + d, the
  periods taken from an edge they share, whose two curves must agree there
  within twice its tolerance, at least 1e-5 mm, mitcad#4850): OCCT's own
  move of curves onto another frame's surface is right only for cylinders
  (a torus or cone whose axis points the other way stayed apart), and
  where the first piece's seam runs along the shared edge it makes that
  edge a seam and the joined face invalid. Pieces of one surface
  closed round in u whose spans of u cross its seam are moved into one
  span first (`across_the_seam`, mitcad#2930); the same move joins pieces
  that lie a whole period apart (mitcad#4313: a lid's rim joined onto the
  corner holders below it, each rounded corner one cylinder, the holder's
  wall at the parameters -90 to 0 degrees and the rim's at 270 to 360; the
  edge between them held two curves on the one surface, as a seam does,
  and OCCT's merge left the two faces apart). Pieces of one cylinder or
  cone that do not go round it together and whose area ends on its seam,
  or within 1e-3 rad of it, are then put on their surface turned about its
  axis so that the seam lies in the middle of the angle none of them
  covers (`seam_into_gap`, mitcad#5207: a wall joined onto a band whose
  arc a projection had trimmed 10 µm short of the seam was drawn dented
  across its chord). An edge of a piece that
  goes nowhere (flagged degenerated, both its ends one vertex, its curve
  within that vertex's tolerance of one point of the parameters, as a
  rounding leaves at a corner) is left out of the piece's wire before the
  merge (`without_edges_going_nowhere`, mitcad#4850): OCCT's merge takes a
  tenth of its shortest edge in the parameters as its tolerance where one
  edge goes on to the next, and with such an edge did not go on from one
  quarter cylinder of a full round to the other where their curves end
  6e-7 apart, or left the edge as a wire of its own; a degenerated edge at
  a pole runs along the pole in the parameters and stays. A face closed
  round its axis whose seam is in pieces at several angles (pieces joined with their
  seams apart, OCCT's merge included, which leaves the rim between two
  seams as an edge) is made anew with one seam by OCCT's shape healing.
  A torus' own second seam, where its tube closes (`closes_the_tube`), is
  no such piece, and a torus face closed both ways that the healing gives
  seams elsewhere than where the surface closes is not taken
  (`seam_off_the_torus_seams`, mitcad#6097): a ring joined with a collar
  got its seams at the eye that way, and the booleans and the interference
  check of the valid body missed a pin up to 0.15 mm into it all round. A
  band of a torus between two rims (a rounded rim) is taken with its seam
  where the healing puts it, at the rims' vertex nearest u = 0: refused, it
  kept the slanted line its pieces were joined at as its seam, and the next
  boolean beside it left its outline open (mitcad#5992). The kernel's fault
  behind that: a piece cut out of a body lies on the same surface objects
  as the rest, an edge holds one curve on a surface, and where the join of
  the rest's faces moved its curves by a whole turn, the piece put back took
  such a curve for its own edge, a turn away from its others. Cut, Join and
  Intersect make an operation whose result is refused once more with the
  tool body on surfaces of its own, exact copies, where it shares a closed
  surface with the body (`on_surfaces_of_targets`, `on_own_surfaces` in
  `geometry/src/boolean.cpp`; `MITCAD_BOOLEAN_TRACE` says so). A body that has such seams
  already (healed by an import, or saved by an earlier version) is cut,
  joined and intersected rightly since port patch 6103: the healed seam is
  a curve up to 1e-5 mm off the torus, and OCCT did not join the seam's
  crossing with the pin to the faces' section curve a few of the seam's
  tolerances along it.
  The joined face holds all its pieces' names, so a reference to any of
  them finds it. A group whose joined faces would not be valid stays
  apart, with an info of the result naming it; a group that would make a
  face winding round its axis more than once (the turns of a thread's
  root, a face each) stays apart without one. OCCT's merge leaves a face
  closed round its surface apart from an open piece of it that meets it
  where the closed face's seam runs on along the piece's edge (a pin
  extruded from two regions, its side one face with its seam where the
  regions met, on a plate's end of the pin's radius): such groups are
  joined again with every closed face cut in two first
  (`ShapeUpgrade_ShapeDivideClosed`), which the merge joins with the open
  pieces into one face closed round the axis (mitcad#1336). Pieces of one
  plane that a line where the body touches itself runs between (an edge
  of more than two faces: two triangular prisms joined onto a block,
  their shared corner on the block's end face, the walls meeting in the
  corner touching the end face along the corner's line) are refused by
  OCCT's merge, every face beside such an edge with them; they are joined
  into one face (`touching_lines_inside`), its outline the pieces'
  outline and the touching line kept inside it as an internal edge that
  bounds the walls, as the operation itself keeps a line where two bodies
  touch (mitcad#4111). Fillets and chamfers work on the body with such
  internal edges left out of the faces that hold them (OCCT's dressup
  takes an edge of more than two faces for none it can round,
  "only 2 faces"), the walls meeting in an edge of their own; what is
  left of the lines goes back into their faces afterwards
  (`geometry/src/touching_lines.hpp`). Only a dressup that reaches such
  a line works so: one of its edges ends at a line or is one, or OCCT's
  contours from its edges, laid out as its dressup does
  (`BRepFilletAPI_MakeFillet::Add`, nothing built), meet an edge of more
  than two faces (`contours_meet_touching_lines`); any other works on the
  body as it is. Taken apart, a body whose line bounds two pieces of one
  surface (a slot's end touching a rounded corner's band from inside, the
  band split at the line) had them joined into one face by the fillet's
  join afterwards, far from its edges, and the line lost (mitcad#4363).
  B-spline pieces (a thread's
  flanks) are `join_surface_pieces`' and are not joined here; the fillet
  joins those along its edges before it rounds, but no two pieces beside
  which an edge is smooth along one and sharp along the next
  (`sharp_beside_one_piece` in `geometry/src/dressup.cpp`, mitcad#7254: the
  contour would stop at the edge's smooth end). The shared
  union (`unite` in `geometry/src/pattern.cpp`: Combine Join, the copies a
  pattern or a mirror joins, unions of tools) joins them too (mitcad#3825),
  only the groups holding a face the union made or changed
  (`join_same_surfaces_near` with the faces of its inputs' copies as the
  kept ones): its exact merge left a line across a flat face where a body
  met a body extruded against it. Two pieces of one rounding (faces named
  `…:fillet(…)` of the same feature) stay apart where, at an end of the edge
  between them, two other faces meet that do not lie on one surface
  (mitcad#4542): the rounding's contact passes from one face of the body
  onto another there, and OCCT's fillet starts a new face of the rounding
  there, as the bodies stored in `.f3d` files do. A rail's end rounded
  where the contact on its end face runs onto the wall it stands on was
  one torus face in the replay and two in the file; a later rounding along
  it then walked one face where the file's walks two, and made one face
  where the file has two. Not where the contact runs on past that vertex
  (`contact_runs_on`, mitcad#4927): each piece's other edge from it lies
  on the surface of the face beyond the other piece's, both elementary,
  so the rounding rolls on one surface on both sides and a face is only
  cut short there. A ring's rounding at a wall's foot, under a slot cut
  through the wall down to its contact circle, ends on the slot's floor
  there and on the wall beside it; the file has it as one torus face, and
  the walked faces' conversion uses the same test. Nor where the new face
  at that vertex is the one the rounding runs beside on both pieces, met at
  an angle there (mitcad#6284): a groove's floor narrower than the ball,
  whose rounding rolls on the floor's rim beside the handle's side and,
  past the groove's lips, is cut by that side on the wall's side too. The
  geometry kernel makes it in three pieces on surfaces that go on from one
  another (port patch 6284), and the file has one face. That holds only for an edge across the
  rounding (mitcad#4762, mitcad#4702; `along_the_rounding`): a full
  round's halves on one cylinder are joined, and two chains that round a
  rib's arm away whole
  meet along its middle, the edge between their halves of each piece
  running along the rounding (a line along a cylinder's axis, a circle
  about a torus's), and the file keeps each piece one face though the
  arm's corners, its foot or the corner roundings at the rib's centre meet
  the ends of that line. Nor where, of the two other faces at that end,
  one is the face the rounding touches there and the other, at an angle
  to it, goes on tangentially along an edge from one of the faces the
  rounding was made between (by the rounding's name `…:fillet(E{A|B}…)`;
  mitcad#5070, `goes_on_from_rounded_face`): the rounding then meets the
  smooth continuation of its own face, not another face of the body. A
  plate's rounding along a boss's side ends where the boss's earlier
  corner rounding, going on smoothly from that side, stands on the plate:
  the file has one torus face there. The rail's wall does not go on from
  the rail's faces, so the rail's end stays in two. Roundings of two features on one surface are
  joined as before: a round head's rim rounded by two features, which meet
  at the stem's wall, kept apart there left a vertex where a later rounding
  up the stem's walls has to end, and that rounding failed on the replay's
  body while it builds on the file's state (the keyhole design, mitcad#4317).
  Nor where the two other faces are elementary, tangent at the vertex
  (`kTangentAtVertex`), and one of them a face of the same rounding feature
  (mitcad#5334, `within_the_rounding`): the import rounds a feature's sets
  of edges in turn, and a later set's contact then passes onto an earlier
  set's rounding, where the file's feature, made at once, has one face (a
  web's side rounded along a tube, going on over the rounding of the web's
  end).
- Walked roundings and bevels on their analytic surfaces (mitcad#4834,
  `canonical_walked` in `geometry/src/canonical.hpp`, called by the
  dressup's `canonical` in `geometry/src/dressup.cpp`). Where OCCT has no
  analytic construction for a blend (a rounding between a cylinder and a
  torus about one axis, a closed rim walked in several pieces, a piece of
  a rim between two cut-outs, a chamfer's arc in a chain, a corner) it
  walks it and stores a B-spline surface within its 3D approximation
  tolerance (1e-4 at its defaults). The dressup took such faces as planes,
  cylinders, cones, spheres or tori only within 1e-7 (mitcad#328), so a
  rounding along a circle stayed a spline where the bodies stored in the
  files have a torus, and later offsets, roundings and measures on it were
  approximate. On the outermost fillet's or chamfer's result (inner tries
  are built on further by the kernel and keep its faces), each B-spline
  face the dressup made (not an input face it only trimmed, such as a
  thread's flank: a face on none of the input's surfaces), closed on no
  more than one seam, now takes the surface of revolution about the axis
  of a cylinder, cone or torus beside it that it lies on nearest
  (`revolution_on_axis`: a line or circle fitted to the face's points in
  that axis's meridian), or the cylinder along such an axis or a straight
  edge of the face (`cylinder_along`, mitcad#4927: a rounding of a straight
  edge between two cylinders side by side is a cylinder parallel to theirs,
  about neither's axis), at the smallest of 1e-6, 1e-5 and 1e-4 that holds
  it. How far it lies off is measured in every knot span of the face, at
  twice as many steps as the spline's degree, and so is how far its edges
  move, in every span an edge runs through (mitcad#6818: a bulge between
  points spread evenly over the whole face was not seen). A ring, a
  rounding all round a circle that the kernel walked as one
  face closed on a seam (mitcad#4927), takes its torus with the torus's
  seam along its own, each of the seam's two pcurves on the side of the
  period where the face lies beside it. The conversion runs on the
  outermost fillet's result whichever way it was built: also where an inner
  fillet builds it on a body split at the edges' corners or where it
  touches itself, with chains ended, as full rounds, or by a groove's end
  balls and the ways past a chain's end, whose inner fillets leave the
  walked faces as they are (mitcad#4927: a rounding's piece stayed a spline
  beside its torus). Not on the rolling ball fillet a weighted fillet
  re-cuts with its conics (`t_walked_kept`, mitcad#5133): the re-cut reads
  each blend's walk from its B-spline, and a ring's blend put on its torus
  first was refused as no walked blend. OCCT's own
  recognition builds a torus from three of the surface's circles and is
  thrown off by an approximation's few 1e-5. A face whose made neighbour
  lies on a surface of the same kind within that tolerance (the kernel's
  exact piece of the rim, or a piece converted before it) takes that
  surface, so that the join of faces on one surface above makes the pieces
  one face. A face lying on the surface of an input face beside it (a
  sliver along a bore's edge) is left as it is, and no face takes an input
  face's surface: the join would merge it into that face, and the names of
  the face and of its edges with it. Pieces the kernel started anew where
  the blend's contact passes from one face onto another (two other faces
  that do not lie on one surface meet at an end of the edge between them:
  a chamfer along a bore's edge crossing the pieces of a thread's flank)
  stay apart as the files keep them: where two such pieces would lie on
  one surface, both keep the kernel's surfaces, since the join would make
  them one face and rename the edges round it (a later rounding along the
  bore's edge is named after that edge). Pieces of one chamfer stay apart
  wherever they meet (a rim's bevel in two pieces at the cylinder's seam,
  each named after the contour's first edge, mitcad#3780): only a
  rounding's pieces are joined. Such pieces of one chamfer are put on one
  surface all the same (the piece converted later on the surface of the
  one beside it) and stay two faces with the chamfer's names: the
  converted body marks them (`Shape::keep_apart`, carried with the notes)
  and the join of faces on one surface leaves marked faces apart; the
  kernel's own exact bevels, unmarked, are joined as before (mitcad#4927:
  the rim's bevel stayed two B-splines where the file has its cone). A
  walked face of a rounding that is exact within 1e-7 on a surface of its
  own and lies within 1e-6 on the exact surface of the kernel's piece of
  the blend beside it is put on that piece's surface by this conversion,
  not left to the one within 1e-7, so that the join makes the pieces one
  face (mitcad#4927: the torus recognized from such a piece alone did not
  check valid on it, and the piece stayed a B-spline between the two
  pieces of its torus where the file has one torus face). With
  `MITCAD_DRESSUP_TRACE` set it prints a `dressup-trace:` line for each
  face it converts or leaves, why it leaves it (no axis beside it, how far
  the nearest surface lies, a seam off the surface's), and the face and
  the validity check's problems where the converted body does not check
  valid (mitcad#4927).
  Its edges become lines and circles within the faces' tolerance, their
  tolerances covering how far they lie from their faces, and the vertices
  the conversion makes anew cover how far the new curves and pcurves end
  from them: within the walk's tolerance they end up to 1e-4 from the
  vertex the kernel put there, and with the kernel's vertex tolerance the
  converted body did not check valid (mitcad#4927: the bevels of an
  outline's arcs and a rounding's ball corners stayed splines). Nor
  farther than the kernel's tolerances there and three times the walk's:
  past that, and where the conversion moves the boundary of a face it
  touches farther than twice what the fits explain at that point (the
  walk's tolerance, how far the face's pcurve lay off the edge's curve
  before, and how far the edge's new curve lies off its old one), it is
  refused (`boundary_moved`, mitcad#5202). A pcurve projected elsewhere on
  the new surface, or a new curve ending away from its corner, still
  checks valid with the tolerances grown over it, and along a narrow face
  it moves the face's area and the solid's volume by too little for those
  checks to see: a rounding of three edges at a fin's crest came out 0.31
  mm off the file's, its area and the volume all but kept, and two later
  roundings over the fins failed on the replay's body. With the trace, a
  line for each converted face says how far its boundary moved at most,
  where, and how far it might have. The new
  surface's seam lies opposite the middle of the turn the face's edges
  cover (the middle of the widest stretch of the turn they leave free), not
  opposite its parameters' middle: a rounding round a rim but for a notch,
  or round a loop of edges, covers most of the turn, and with the seam
  through the face an edge beside the notch got its pcurve a turn away; the
  body checked valid with its volume hundreds of mm³ off (mitcad#4927). A
  face whose edges cover the whole turn without a seam is not converted,
  and a walked conversion that changes the area of a face it converts, or
  of a face beside one, by more than a hundredth is refused, as is one that
  moves a solid's volume by more than twice the sum of each converted
  face's fit tolerance times its area plus 1e-5 of the volume: where the
  edges stay up to the fit's tolerance off the new surface along a long
  rim far from the origin, the faces no longer close the volume exactly
  (a bevel round a rim 500 mm out, fitted as a cone within 1e-5, moved
  the volume by 9e-5 of the whole; mitcad#4927). The areas and the volume
  are integrated knot span by knot span, the volume closed along the edges'
  own curves (`analysis::surface_properties`, `analysis::closed_volume`;
  `volume_change` leaves out the faces nothing changed in): one Gauss rule
  over each whole edge measured a rim's rounding whose contacts run through
  three spans at another speed each 2.8 mm³ off, and its right torus was
  refused (mitcad#7186). So that the faces do
  close it, an edge where the new surface and a cylinder, cone, sphere or
  torus about the same axis (or a plane square to it) cross becomes the
  circle where their meridians cross nearest the edge, which both surfaces
  hold exactly (`coaxial_circle`; also a closed rim, round the whole turn
  from its vertex), and a ring's seam goes on the new surface's own seam
  line, its two pcurves the lines u = 0 and u = the period (`ring_seam`:
  projected, the walked seam's points came out on either side of the
  period, and a ring round a boss's foot rounding did not check valid, its
  seam's curves not a period apart and its wire open). An
  edge where the two touch (a rounding's contact) becomes the circle where
  their meridians touch, where it follows that circle within three times
  the faces' tolerance (`touching`, mitcad#6647). A circle fitted through
  three points of a short contact lies beside the axis: one 3.4 mm long on a
  radius of 15.5, within 0.000002 mm of its own circle, got one with its
  centre 0.00046 mm off the axis. Taken as a line round the torus it lay
  0.00006 mm off at the contact's end, the face's boundary moved farther
  than its fit explains, and the last piece of a rim's rounding stayed a
  B-spline beside its torus. Other tangent edges keep the fitted line or
  circle. A pcurve that
  GeomProjLib cannot project is projected as the shape healing does
  (point by point, the periodic parameters followed): a chamfer's cone
  piece had an edge without a curve on its cone. The refusals go a face at
  a time (mitcad#4927): a face the converted body is refused for (it does
  not check valid, its area, its boundary or its own share of the volume
  moves more than its fit explains, a corner of it lies too far off its new
  edges' ends, a face beside it no longer checks valid) keeps
  the kernel's surface and the others are converted again (a boundary or a
  corner named no face until mitcad#6647: one ring's rounding, its boundary
  moved 0.00004 mm where 0.00002 is explained, kept every walked face of
  the body from its surface; of refused faces that share no edge, all are
  left in one round), up to six
  rounds; before, one cone piece of a chamfer whose edge had no curve left
  the chamfer's other pieces and every other face as splines. Where that
  converts nothing beyond 1e-7, or none beyond it is left, the faces exact
  within 1e-7 alone are converted, as before, also a face at a time on a
  fillet's or chamfer's result: a face refused with the recognized
  surface's own seam is tried once more with the seam opposite its middle,
  then keeps the kernel's surface. Before, that conversion was refused
  whole without a word in the trace (a rounding's walked piece beside its
  torus, and roundings between two arcs' sides that are cylinders in the
  file, stayed splines and the trace named neither). The trace now says
  `dressup-trace: walked faces: none taken beyond 1e-7` where only exact
  ones were found, and has a line for each face left as the kernel built
  it or tried again with its seam moved.
  A face taken as a sphere keeps the sphere's poles off it (mitcad#5099,
  `poles_off`): every line through the centre is an axis of the sphere,
  but the fit takes the axis of a face beside it, and a pole on an edge
  leaves that edge without a pcurve (its u jumps half a turn there). A
  full round's corner over an earlier full round of the same radius, a
  quarter sphere between a cylinder of each, had a pole in the middle of
  the other cylinder's edge about either cylinder's axis, and the
  converted body did not check valid. Where a pole lies on the face or
  within a twentieth of the radius of it, the axis is turned square to
  the direction of the face's middle, the way that keeps the nearer pole
  farthest from the face. A degenerated edge of a converted face (a
  walked side shrunk to a point, where the rounding touches a face in one
  point) where the new surface is regular is taken out of its wire, as
  OCCT keeps such edges only where a surface folds; at a pole it stays
  (spheres only: other surfaces' conversions with such an edge stay
  refused). The offset that carries the tangent chain (mitcad#4531) leaves
  such a sphere out of the roundings beside the chain where it is a corner
  patch a later feature made between earlier roundings (it meets two of
  them smoothly, all made by features before its own; the earlier
  roundings it meets stay among them): it is taken away as a corner
  patch (mitcad#4687), as its B-spline was, and does not make its
  feature's corner rounding one to be made again (mitcad#4843).
  Pieces of one surface of revolution are joined too (mitcad#4831): faces
  on surfaces of revolution whose axes lie on one line (either way along
  it) and whose points lie on each other's surface with its meridian made
  the whole curve it was trimmed from (a profile arc's circle or ellipse),
  within 1e-6 mm. OCCT's revolution and sweeps make each such surface with
  its meridian trimmed to its own edge, and its merge takes surfaces of
  revolution as one only where they are one object, so a mirror's copy of
  an arc swept round a path's arc stayed beside the arc's own sweep as two
  halves of the face the bodies stored in files keep whole. Their first
  piece is put on its surface with the whole meridian (the same
  parameters), the others on it by the map of parameters as above (the
  meridian's parameter by projection, its period the curve's). A revolve
  joins its faces on one surface as an extrusion does: a profile side along
  two sketch lines, one running on past the other's end, was two pieces of
  one plane. Under the import's trace (`MITCAD_IMPORT_TRACE`) the join
  says why two faces that may be pieces of one surface stay apart
  (`geometry: … left apart …`): surfaces of one kind within 0.01 mm but not
  within its tolerance, faces facing other ways, a rounding's contact
  passing onto another face (with the two other faces), pieces of one face
  an operation made on surfaces it does not join (B-splines: one surface,
  copies of one or other surfaces), a group a union kept as it was, and a
  group OCCT's merge left in pieces.
  Pieces of one rounding face (`…:fillet(…)#k`) an operation made on
  B-spline surfaces of their own
  are joined too where their surfaces go on from one another along v
  (mitcad#4936, `spline_goes_on` and `on_joined_spline_surface`; rounding
  faces only, `pieces_of_one_rounding_face`, mitcad#5037: a modelled
  thread's faces, each on a piece of its screw surface of its own, stay as
  the thread made them, and the merge after a cut into a threaded rod
  leaves them apart, locally as on the whole body; the name's own
  operation is the rounding, so a thread cut into a rounding's face,
  `T:thread(F9:fillet(…))#k`, stays apart too, mitcad#5036): of one
  degree and the same knots along u, the next one's first row along v on
  the one before's last within 1e-6 mm, u the same way (the knots along u
  compared over each piece's range of u, the ranges mapped linearly onto
  each other, and each later piece's knots and edges' curves mapped onto
  the first's range: OCCT may give two pieces of one rounding ranges of u
  of their own, mitcad#5267; 0..1.61 and 0..5.23 in a reported design,
  mitcad#5334). OCCT's fillet may
  make one rounding's face in such pieces, each its own approximation of
  the rolling ball's sweep (a housing's rounding in two halves where the
  file has one face). The pieces' surfaces are joined end to end (each
  raised to the highest degree along v and moved along v to start where
  the one before ends, the joint's knot of full multiplicity), each piece
  is put on the joined surface with its edges' curves moved along v as its
  surface was (and along u by the same linear map as its surface, the
  curves then as B-splines with their poles mapped), and the continuities
  its edges store with its neighbours (the rounding's G1 along the faces
  it rounds, which the drawings read its tangent edges by) kept for the
  joined surface (mitcad#5396), and the merge joins them. The merge
  leaves the joined face's boundary edges in their pieces' B-spline
  pieces, the end of each joint between pieces a vertex of two edges
  between the same two faces; such edges are then joined into one
  (`with_whole_edges_at_joint_ends`, mitcad#5884: tangent within 1e-5 at
  the vertex, rational curves too, with the continuity the pieces had),
  as a rounding's corner beside such a vertex found no face to go on to
  round it (a valley rounding between two tubes could not end at the
  plate where their foot roundings meet). The rule of
  mitcad#4542 holds for
  them too: where the contact passes onto another face at an end of the
  edge between them, they stay apart. The trace now also says how two
  B-spline pieces' ends meet, the normals at a contact change, rounding
  faces of one surface left in other groups and the pieces of a group the
  merge leaves apart or refuses.
  (A housing's rounding in two halves whose u runs over 16.0903 on one and
  16.0929 on the other, their rows meeting within 1e-14 mm with u so
  mapped, is such a case, mitcad#5044; the import's trace names each
  piece's range of u taken onto the first's.)
  Pieces of one rounding face are also the roundings along two pieces of
  one edge, whose names differ in the edge's piece number
  (`F12:fillet(E{…|…}#0)#1` and `…}#1)#1`; `one_face_key`, mitcad#5070):
  an earlier operation left the edge in two where a cylinder's seam
  crosses it, and OCCT's fillet made a face along each piece where the file
  has one face along the whole edge (a knob's rounding in two halves of
  7.26 mm2 against the file's 14.52; a later rounding along that cylinder
  then met the halves as two faces and was kept in two by the rule of
  mitcad#4542 as well). Not where the faces of that name close a ring,
  linked by the edges between two of them (`rounding_rings`): a hole's rim
  that a seam cuts in pieces, rounded all round, joined in one face would
  not be valid, and its pieces stay as the rounding made them, without a
  note (a nozzle on a dome, a radial hole in a rod and its pattern's
  copies, the bundle check of 15.12.2026).
  Pieces on a surface closed round in u or v (a cylinder's, a cone's, a
  sphere's, a torus's, a revolution's) whose edges' curves on it lie whole
  periods apart are brought onto one period before the merge (mitcad#5044,
  `periods_aligned`, after `across_the_seam`, which does this only for
  pieces lying in less than a turn together): the uses of the pieces'
  edges that go on from one another in their wires' order, and two pieces'
  uses of an edge between them, are linked; each run of uses that already
  meet stays as one, the largest where it is, the others moved by the whole
  periods their links give. A piece with a seam of its own (closed round
  the surface) keeps all its curves and is where the others are moved to:
  the wires' order does not follow through a seam's one vertex, and moving
  one of a seam's two curves made it no seam (a rim continued by a cut's
  wall, both closed round, stayed in two faces). The geometry kernel can leave a piece whose
  wire jumps a turn and back (a rounding's quarter cylinder: joined with
  the quarter beside it, its wire did not close and the join was refused),
  and pieces that each have their own curve for the edge between them a
  period apart (pattern copies' strips in notches of a face closed round
  the cylinder, an extrusion's band beside such a face): OCCT's merge took
  such an edge for the surface's seam and kept it. Only curves move, by
  whole periods; nothing changes where all uses meet, and a group is left
  as it is where a moved edge's curve is also a face's of that surface
  outside the group. After the merge, a face's wire of one edge of no
  length whose ends are one vertex is put into the face's other wire
  through that vertex (`with_loose_loops_in_wires`): the merge builds the
  joined face's wires by the edges' vertices, and such an edge at a
  rounding's corner closed a wire of its own (wires nested wrongly).
  The refused join's trace gives such a wire's length and vertices.
  The pieces of an extruded spline's side, put on the extrusion of their
  curves joined into one (mitcad#2930), keep their edges' continuities for
  the joined surface as a rounding's pieces do (mitcad#5401: a side that
  goes on smoothly into the next side of the profile keeps its G1 edge
  there).
  A group of faces each closed round one cylinder (each with its seam, a
  whole turn), stacked along the whole circles between them, that the
  merge leaves in pieces or would join into a face that does not check
  valid is made one face from its outer rims as a coil's band is
  (`band_joined`, mitcad#5098): on the first piece's surface, the rims'
  edges as they were, the seam put in by OCCT's shape healing, taken where
  it is one face closed round the axis of one turn with the pieces' area
  and the body stays valid. An extrusion's side joined to a body imported
  as a whole, on the same cylinder as the body's face closed round a hole,
  its own surface's parameters starting half a turn from the face's: the
  merge made a face of wires of one edge and a seam without its curve on
  the surface, where the file has one face. A modelled thread's faces stay
  as the thread made them. The refused join's trace names each edge of the
  joined face without its curve on the surface (its length, kind and
  whether it was a piece's seam). The stacking is checked
  (`stacked_along_circles`, mitcad#5644): every edge two of the pieces
  share lies at one height along the axis (an arc of a circle round it);
  pieces closed round the cylinder that meet along a helix's edges or along
  lines of the cylinder (the cuts of helical sweeps whose turns meet) stay
  as the merge left them, but for the sectors of one plain ring
  (`ring_of_sectors`, mitcad#6194): pieces bounded by lines of the cylinder
  and arcs of the same two circles, whose turns make one whole turn, are one
  face, made the same way.
  All such stacks and rings of a body are made in one pass
  (`bands_joined`, mitcad#6506): one copy of the body, one healing, one
  check. Where that body is not valid, the rings the checker's findings
  point at (`groups_at_fault`) are left apart and the others made again;
  where they point at none, each half of the rings is tried on its own. Ring
  by ring, each took a copy and a check of the whole body, and rebuilding a
  stairs whose steps are grates of flat bars and round rods took three times
  as long. `band_join_counts` counts the rings and the passes, which
  `geometry.suite.far_features` and `geometry.join_closed_bands` cap.
  After a boolean of a whole body, faces
  on spindle tori (a surface of revolution of a circle about an axis in
  its plane nearer its centre than its radius, which OCCT builds as a
  surface of revolution, not a torus) are joined too where two faces on
  surfaces of revolution meet along an edge (mitcad#4392,
  `spindle_tori_joined` in `geometry/src/boolean.cpp`): each such face is
  put on its torus (`spindle_tori`), the faces on one torus are joined as
  above, and the faces are put back on surfaces of revolution of the same
  parameters (`spindle_revolutions`, `geometry/src/canonical.hpp`), since
  OCCT's projection of a point onto a spindle torus misses the nearest
  point of its outer part. A sweep along an arc tighter than its profile
  is deep and its mirror image joined to it kept both halves of each such
  side apart, where the file has one face.
- Local booleans (`geometry/src/local_boolean.hpp`, modelled threads):
  OCCT's booleans rebuild the whole shell of a solid whose faces they
  split, and its checker visits every face, both quadratic in the faces.
  A small tool on a large body is fused or cut with only the body's faces
  whose boxes reach the tool's; the pieces are classified group by group
  (pieces joined across edges that are not section edges) by the faces
  around a section edge of any piece of the group, and only where none
  tells by a point (for a tool's piece a point in the whole body, a ray
  through all its faces: mitcad#3081, a minute a batch on a long thread
  when only the group's first piece was tried); with
  `MITCAD_BOOLEAN_TRACE` each prints a `local-boolean-trace:` line (the
  near faces, the time of each phase, the groups classified by a point).
  The shell is the far
  faces with the kept pieces, and the checker sees only the faces that
  changed. A solid of several shells (a hollow body's cavities) keeps
  them, each a shell of the result holding the far faces of one shell of
  the body (mitcad#3081); shells the tools join (a cavity opened to the
  outside or to another, as the last batch of a thread on a hollow body
  does) are one shell of the result (mitcad#3167). Anything unusual
  (several solids, a result that falls apart, a piece that cannot be
  classified) runs the ordinary boolean. Several tools, each one solid and with boxes apart from each
  other's, go into one local boolean (`local_boolean_all`), else each in
  turn. `boolean()`'s exact cut of a body of at least 2000 faces
  (`local_cut_faces`) tries it first (`local_boolean_named`, mitcad#3167:
  a hole, or a pattern's holes, cut into a rod threaded over a metre went
  through all its 16 000 faces, OCCT's face merge and a volume of every
  face): each tool solid one tool, the pieces of a tool's face named as
  that face, split names numbered, the changed faces checked; where it
  cannot be done locally, or keeps no piece of the tool, the ordinary cut
  runs. The face merge after such a cut (`join_same_surfaces_near`,
  mitcad#3628) joins only the groups of faces on one surface that hold a
  face the cut changed, and makes anew only such faces' seams: the faces
  it kept stay as the body had them (over the whole body the merge took
  18 to 24 s after every hole of a pattern into the threaded rod). A Move by a translation of a body moved as a location keeps its
  edges' and vertices' names (`Shape::derived_names`) instead of working
  them out again. A modelled thread of several faces (mitcad#843,
  `geometry/src/thread_options.hpp`) reads every face from the body it is
  given; the tools of the faces whose reach (a box round all their tools
  can change) meets no other face's are built at once on OCCT's thread
  pool, each job an operation of its own under the caller's cancel source
  and from shapes of its own, and applied stage by stage (bands,
  chamfers, beyond the crest, grooves), a stage's tools in one local
  boolean; faces whose reaches meet follow one by one, each read from the
  body the one before left. `MITCAD_THREAD_SEQUENTIAL=1` threads every
  face so, `MITCAD_THREAD_PARALLEL=0` builds the tools on the calling
  thread, `MITCAD_THREAD_MERGE=0` applies them one by one,
  `MITCAD_THREAD_WHOLE=0` leaves the pieces of a thread that asks for
  whole faces a face a turn (mitcad#4987, for measuring); with
  `MITCAD_BOOLEAN_TRACE` each thread prints `thread-trace:` lines (per
  face its tools', booleans' and checks' time, per thread its phases).
  Of those faces ahead, the ones alike up to a rigid move (mitcad#3682:
  the same thread numbers, part, ends and steps on another axis, as a
  hole feature's holes of one size and depth) build their tools once: the
  first such face builds them, the others take moved copies of its tools
  and of its grooves' screw surfaces (each face's band, read from its own
  pieces, stays its own), in the same stage booleans; the trace shows
  `alike=`, `copied-faces=`, `copied-tools=` and a `copies` phase,
  `ThreadCounts` counts them, `MITCAD_THREAD_SHARE=0` has every face build
  its own. Of grooves cut in batches (below) the later batches are shared
  too (mitcad#3750): each of the first face's later batches is built once
  and applied to it and to every face alike with it before the next one
  is built (the trace's `grooves-copied-batches=`,
  `ThreadCounts::copied_batches`). Alike faces' tools are not intersected
  with the body either (mitcad#6079; `local_boolean_placed`,
  `geometry/src/local_placed.cpp`): on a body of many holes the stage's
  merged boolean never ran (more than half of the faces are near the
  tools), so each hole's grooves were cut on their own. The stage's
  boolean now runs for the first face's tool,
  and the faces it made are moved to each alike face, in place of the
  body's faces they were made from. Every face the boolean took must have
  its counterpart there, on the same surface with the same edges running
  the same way round, and any other face in the copy's reach must be the
  counterpart of one the tool left alone, bounded by the hole's rim or
  the whole face moved. A face the holes share (the block's top or bottom
  where grooves run out through it, mitcad#6091) has no such counterpart:
  where the boolean changed only some of a face's wires, the alike face,
  the same one or another on its surface, keeps the rest and gets the
  changed wires, moved, in place of its own there, all copies' in one new
  face; its edges near the copy must be those near the tool, moved. At
  the rim the moved faces' edges replace the body's: they get the curves
  those had on the faces that stay, which are made anew with them
  (`BRepTools_ReShape`; the input is not changed). The result must be
  closed and the faces along the rims valid. A face whose surroundings
  differ (a cross hole through its wall, a rim of another shape, a pocket
  beside it in the tool's reach) is cut as before. So is every one of
  the alike faces on a small body (one the ordinary boolean takes) where
  the tool ends on a face of the body, as a boss's grooves do on the block
  it stands on: the ordinary boolean names the piece both share after
  both. The later batches of long grooves are placed the same way, each
  before the next is built, or cut for the same reasons
  (`<stage>-placed-batches=`, `<stage>-batches-not-placed=`,
  `ThreadCounts::placed_batches`). The trace shows
  `<stage>-placed=` and, where a copy was not, why
  (`<stage>-not-placed=`), `ThreadCounts::placed_tools` counts them;
  `MITCAD_THREAD_PLACE=0` cuts every face. The checks past the faces' ends
  (the trace's `prepare`) ask one `PointSide` of the body for all the faces.
  The ctest `cli.thread_alike_reported`
  checks 16 alike holes of a reported design (15 copied and placed, the same faces,
  names and volume as with `MITCAD_THREAD_SHARE=0`). The grooves' pieces are put on
  the screw surfaces of the thread
  they are named after only (tried on every thread's before, a hundred
  holes' pieces took a time growing with the square of the holes).
  Grooves of more than 128 turns over all their starts (mitcad#2973) are
  built and cut in batches of whole turns, at least 16 of each start, the
  later batches built two at a time (mitcad#3081) when the ones before
  have been cut: a boolean keeps a
  projection grid of about half a megabyte for each groove face it touches
  on each core, and an M1x0.25 thread a metre long (16000 faces) ran out
  of memory in one cut. Consecutive batches meet in the groove's section
  where the one sweep's turns meet, so the faces and names are those of
  the grooves in one piece and the volume agrees within the sweeps'
  accuracy (each batch's sweep is an approximation of its own, within
  1e-6 mm); only the first batch is built ahead,
  the later ones follow its stage (the trace's `grooves-later-batches=`,
  and a `thread-trace: batch` line per batch: its tool's and cut's time,
  the body's faces and whether the cut stayed local). Every cut of the
  thread, the last batch's too, and its numbering of the turns and
  pieces put on their screw surfaces give their results the faces' names
  only (`FaceNamer::shape_with_face_names`): nothing in the thread reads
  more, and the edges' and vertices' names, which took 2 to 5 s on a
  thread a metre long each time, are worked out once, for its result
  (mitcad#3167). Each piece's place for the numbering and its legacy key
  come from one surface integral (`shape_place`). The threads' pieces are
  put on their screw surfaces side by side on all cores (mitcad#6165: a
  hundred holes' took 21 s one after another), a thread's own one after
  another, since each piece's map starts from the one before. That writes
  into the pieces' edges and vertices, so threads whose pieces share a
  vertex, or a piece, go into one job (the trace's `screw-groups=`,
  `ThreadCounts::screw_groups`); what OCCT keeps in a surface or curve on
  first use is worked out beforehand for those that edges of several jobs
  lie on (`ready_shared_geometry`). The local boolean gives
  the general fuse each tool as its faces, not its solid: only the face
  pieces are used, and a solid argument has the fuse build the tool's
  split solid besides (classifying the near faces' pieces in it, joining a
  batch's hundreds of tool pieces into shells). `boolean()` traces its
  work after the operation (`boolean-trace: after-…`: the face join and
  the volume check of each piece). The tools' faces that can meet no near
  face of the body stay out of the general fuse's intersection
  (`leave_out_clear_faces`, mitcad#3167): their boxes apart from every
  near face's, or, at a near face on a cylinder, the face wholly inside or
  wholly outside that cylinder by its surface's poles (a B-spline lies in
  its poles' convex hull: the farthest pole bounds its distance from the
  axis from above, each Bezier patch's poles from below), with knots
  inserted a 32nd of the face's parameters apart first (a sweep's surface
  spans a turn in a few spans of high degree, its poles far off it); a
  face with points on both sides is not bounded. A thread
  batch's groove roots and tops are such faces, up to half of its 500,
  which were each intersected with the rod's side. Such a face stays as it is,
  as the fuse leaves a face it finds nothing on, and shares its edges
  with its neighbours' pieces; the result is the same (the trace's
  `left-out=`, and `kept-…=` why the others went in).
- Booleans on perforated bodies (`geometry/src/far_features.hpp`,
  mitcad#72): OCCT's boolean, the face merge after it and its checker go
  through every wire of a face they touch, some once per wire or per pair
  of wires, so a small cut into a plate with thousands of holes took
  minutes. A single target's holes away from the tool (far faces bounded
  by whole inner wires of other faces, such as the wall of a hole) are
  taken out first; the boolean, the merge and the checker run on the rest
  (a closed solid with those holes filled), and the holes go back into
  the faces that took their faces' place. Holes the merge could change
  stay (a neighbour in the same surface, a vertex between two edges along
  the same faces), unless the body is itself a merged boolean result
  (`Shape::unified`). So do far faces that hold parts of the body together
  (mitcad#7895: a flanged pipe's outside and its bore, bounded by inner
  wires of the flanges' faces like a bolt hole's wall; without them the
  flanges came out as bodies of their own): the rest is one closed solid.
  Where a cut parts the rest and a hole's faces reach into both pieces
  (pillars between two plates whose wall is cut away), it runs again on
  the whole body. A cut with many solids apart from each other (a
  pattern's copies) runs region by region, about 300 solids at a time,
  each cut seeing only the holes near it; when a face of the target splits
  into pieces or the target falls apart, it is one cut after all, so that
  the pieces' numbers are those of one cut. Results are the same faces,
  edges, names and volumes as without (`geometry/tests/
  test_far_features.cpp`); `MITCAD_NO_FAR_FEATURES=1` turns both off for
  comparisons.
- Extrusions of detailed profiles (mitcad#2719, an imported outline of a
  few hundred segments): a profile's face stores its edges' curves on its
  plane before it is checked (`geometry/src/profile.cpp`), since OCCT
  otherwise projects an edge's curve anew each time it asks for it and
  the checker asks once per pair of edges of the outline and its holes.
  The prisms of profiles apart from each other (boxes round them, with
  their tolerances, that do not meet) are left apart without the fuse,
  its face merge and the naming of its result (`joined` in
  `geometry/src/extrude.cpp`): separate bodies with the names each
  profile alone gives; prisms that may touch are fused as before. A body
  `finished` without a name to number, and the display's copy of a body
  (`working_copy`), take the edge and vertex names worked out before
  (`Shape::derived_names`) instead of working them out again
  (`geometry/tests/test_extrude_profiles_apart.cpp`). Nested profiles
  (mitcad#5889, a detailed drawing: an outline round the artwork, islands
  in its holes) defeat the boxes, as the outer profile's box holds every
  other one: when the walls run along the direction alone (no taper, no
  thin walls), each prism lies over its own region, so two prisms whose
  boxes meet are fused only when the boxes of their edges meet too
  (`extrude_part_groups`, `geometry/tests/test_extrude_nested_apart.cpp`).
  Emboss on a planar face makes its tool the same way.
- One more cut, hole or stud on a body of many holes (mitcad#8037: a plate's
  600 holes cut one by one, each slower than the one before) measures what it
  changes, not the body:
  - Whether a cut changed its target (`target_changed`,
    `geometry/src/boolean.cpp`) is asked first of the faces the tool made, on
    the surface of no face the target lost (mitcad#8151), then of the other
    small ones: a point of one that lies off the target's faces is a change.
    The volume between the two, then the large faces and the lost ones are
    asked only where no such point is found.
  - The volume between a body and a piece of an operation's result
    (`detail::volume_added`, `geometry/src/face_change.cpp`) is integrated
    over the faces that are not in both, and of a plane face over the outlines
    that are not in both: the holes a plate's top keeps cancel. A join's
    `loses_volume` uses it too.
  - What is known of the target is handed on to the piece (`hand_on`): the
    boxes of the faces it keeps, of which the boxes of the body, the choice of
    the holes away from the next tool (`far_features.hpp`) and the depth of a
    hole through all are made, and the volume its changes add up to
    (`Shape::volume_by_changes`). With that surely positive the piece is not
    turned inside out (`encloses_negative_volume`) and is not measured; it is
    given to nobody as the body's volume, which `mass_properties` measures when
    it is asked for.
  - `geometry.cut_cost_many_holes` counts the boundary curves integrated
    (`analysis::curves_integrated`): as few with 500 holes as with 100.
    `cli.many_cuts_one_by_one` cuts 600 within its time.
- Raising a dense nested drawing on a plate (mitcad#6127: 271 profiles of
  28 167 vertices, 28 622 faces in the end, the plate's top face alone
  20 121 edges in 263 outlines). What each step reads grew with the square
  of a face's edges, or went through all the parts for a few of them:
  - The integral of a face (`close_gaps` in
    `geometry/analysis/src/face_integral.cpp`) finds the curve that
    follows a boundary curve by the vertex they share, not among all of
    the face's curves. A join asks two things of volumes: whether the
    result holds less than the body it joined (`loses_volume`), and
    whether it is turned inside out (`encloses_negative_volume`).
  - Two straight edges of an extrusion's parts are compared by the
    distance between them where their boxes meet (`may_meet` in
    `geometry/src/extrude.cpp`): slanting outlines beside each other are
    not fused for the empty halves of their edges' boxes. Curved edges
    keep the comparison of their boxes.
  - The profiles' faces and prisms, which share nothing, are made beside
    each other (`region_faces`, `extrude_feature`).
  - The join of faces on one surface after an extrusion works on the parts
    that hold such faces (`join_same_surfaces_of_parts`); the others stay
    the shapes they were.
  - Port patch 6127: the check that a face's outlines do not cross lists
    the edges of the one near the other once for each pair of outlines.
  With `MITCAD_BOOLEAN_TRACE` the `extrude-trace:` line gives the time of
  the profiles apart from the prisms (`profiles`, `made`), and the
  `whole-join` line that of its checks (`lost-volume`, `lost-reach`).
  Tests: `geometry.face_integral_many_edges`,
  `geometry.extrude_slanted_apart`, `geometry.port.6127`; the whole raise:
  `cli.dense_dxf_raise_timing_reported`.
- Faces named after long outlines (mitcad#5608): an extrusion's end faces
  are named after their region, 13 kB for an outline of a few hundred
  curves, and every edge and vertex round them is named after it. A
  shape works its edges' and vertices' names out by numbers of its faces'
  first names (`PrimaryNames` in `geometry/src/shape.cpp`, each name
  hashed and looked up once), not by comparing, hashing and copying the
  names for each edge and vertex, which on a body of 800 faces was most
  of a rounding's try and a third of a boolean. The names are the same
  (`test_long_face_names_name_edges_and_vertices_as_their_names` in
  `geometry/tests/test_naming.cpp` works them out by the names, as
  before, and compares). A rounding's or bevel's check for edges that ran
  far off their faces reads the result with its faces' names only
  (`name_result` in `geometry/src/dressup.cpp`), so the edge and vertex
  names are worked out once, for the shape it returns.
- Profiles that taper to a cusp (mitcad#4691): where two curves of one
  loop leave their vertex in the same direction (an arc that touches a
  circle from inside, and the circle), OCCT's wire check finds them
  within its intersection tolerance, or crossing where the sketch's values
  put one a hair outside the other, up to some 1e-4 mm from the vertex,
  and takes the wire for self-intersecting. Only there (the check reports
  the two edges crossing, and they leave their shared vertex together),
  the vertex's tolerance is widened to the distance up to which the two
  stay within 1e-9 mm of each other, at most 1e-3 mm
  (`widen_crossing_cusps` in `geometry/src/profile.cpp`; a hole that
  touches the outer boundary shares its vertex in the same way,
  mitcad#235). A cusp the check takes as it is keeps its vertex: a line
  that ends where it touches an arc tangentially is one, and a wider
  vertex there changes what later joins and fillets of the body make of
  it.
- The material a near copy of a body lacks
  (`geometry/include/mitcad/geometry/removed.hpp`, mitcad#85; the import's
  history-based hole guess: a replayed body minus the body stored for its
  next state). Where the faces of two bodies nearly coincide, OCCT's
  boolean walks along every such pair of free-form faces, seconds each,
  and its result is often wrong. The cut runs only in boxes around the
  faces where the two differ by more than a slack (new faces with a point
  farther than that from the other body's faces; faces gone with every
  point that far): both bodies are cut down to the boxes first. A piece
  that reaches the side of its box grows the boxes; boxes taking half the
  body's run the whole cut.
- The join of a body with a near copy (same header, mitcad#88; a
  mirror's `combine` of a nearly symmetric body with its image): where at
  most half the faces of each differ from the other's by more than 0.1 mm,
  only what the copy adds there is joined to the body (the copy minus the
  body in boxes around those faces, as above, slivers between
  near-coincident faces left out); no such face, the body itself. Other
  copies are joined whole.
- Joins with several bodies near the tool first find the bodies it
  touches (`touches` in `geometry/src/boolean.cpp`) and fuse only those.
- A union of several bodies (`unite`, a `combine` join with several
  tools; mitcad#400) joins the bodies whose faces are all elementary
  (planes, cylinders, cones, spheres, tori) first and the bodies with
  free-form faces then with their union, its faces merged. OCCT's boolean
  intersects every pair of faces that meet: a spiral stair's slabs and
  treads, whose rims a sketch's lines split into hundreds of faces on one
  cylinder, met its helical stringers lying on that cylinder piece by
  piece (5 664 face pairs for seven slabs, eight treads and two stringers
  in `geometry/tests/test_helical_joins.cpp`, 309 joined first). OCCT's
  face merge builds a ring of cylinder pieces cut through from end to end
  (the stringer's band along the rim, the treads rising on it) as one face
  without a seam (port patch 0680); before, it built such rings with
  seams, the result was invalid, and the union was computed again
  without the merge, keeping every piece. The `interference` query's
  booleans of pairs of bodies run on all cores, as the model's do (such a
  slab against the stringer took 2 s on one). A pair whose boolean comes
  out empty is asked again by points (mitcad#6097,
  `geometry/analysis/src/shared_room.cpp`: beside the section edges, under
  the split faces' inner points and a few points of the whole ones): where
  one lies inside both bodies, the pair is one whose overlap could not be
  computed, as a pair whose boolean fails is: `Kernel::interference_check`
  gives those pairs beside the overlaps (mitcad#6392), and the query and
  the Interference panel name them; `Kernel::interferences`, for callers
  that need every pair's answer, fails. A point counts when a line through
  it and the nearest place of each body's boundary both say it is inside (a
  line's intersection with a free-form face can miss a crossing), more
  than 0.002 mm deep: a weld bead laid on a pipe in straight steps (as
  imported ones are) dips 0.001 mm into it and touches it. The line runs through the whole body and
  tells only where its crossings enter and leave the body in turn; each
  face's search for them is set up once for all points. A solid classifier
  (where no line tells) and the nearest place (where the lines put the
  point inside both bodies) are asked of few points: both sample the whole
  of a free-form surface again for every point, and asked of every point
  beside a weld's bead they took minutes.
- A union of several bodies (mitcad#1273, `geometry/src/union_groups.cpp`)
  first groups them by their boxes: bodies whose boxes meet, directly or
  through others, are one group (a union within a tolerance widens the
  boxes by it). Each group of several is united on its own, the groups
  beside each other on OCCT's threads, and the groups' results, which
  share nothing, are put together as one compound without a boolean
  operation; a union of bodies all apart is a compound at once, as
  before. A union that lost material of its bodies (no solid where they
  have some, or, where OCCT warned, less volume than the largest of them)
  or whose pieces OCCT left unused (`BOPAlgo_AlertFaceBuilderUnusedEdges`,
  `BOPAlgo_AlertSolidBuilderUnusedFaces`), or where sub-shapes of one body
  came to meet (`BOPAlgo_AlertAcquiredSelfIntersection`: a mount whose
  stud stands coaxially in a carriage's threaded hole stayed a solid of its
  own), is wrong whatever the tolerance. The bodies whose boxes reach those
  places are united first, place by place, and the union of all is made
  again, exactly, with those unions in their places; a union of a few
  bodies, or one whose places reach all of them, tries fuzzy values from
  1e-4 mm up to 1e-3 mm (or its tolerance) and takes the first sound one
  (with 1e-5 mm the carriage and the mount gave one solid that missed most
  of their common volume, without a warning). Where the exact union is
  empty (mitcad#5744), a fuzzy union that OCCT warned of pieces left
  unused is taken as made when it is a single valid solid holding every
  body and their material, as an exact union so warned stands (below):
  two sections of a ring of 17 wrapped copies, each copy overlapping the
  next by a wedge of 7.6e-5 rad, gave no solid exactly and at 1e-4 mm and
  one at 3e-4 mm, warned of acquired self-intersections and of edges a
  face builder left unused, as was each exact union of the copies that
  made the sections. OCCT's union of such shapes depends on their order
  (the first its argument, the others its tools): with the smaller
  section first it gave nothing at 3e-4 mm and an invalid solid at
  1e-3 mm, so a union whose exact result is empty is made again with its
  shapes the larger first, by volume, where that is another order, and
  tries the fuzzy values of its own order only where that fails
  (mitcad#6055). An exact union that OCCT ends with an error counts as an
  empty one (mitcad#6829: the error ended the union before, and a reported
  Join of two neighbours of a ring of 76 wrapped copies failed with nothing
  else tried; what made OCCT err there is mended in port patch 7122,
  mitcad#7122). Of more than two bodies such an error does not say where it
  is: the union is then made of the unions of its two halves, cut in the
  order in which the bodies meet, one after the other, each made exactly
  only and halved again where that fails, so that only the two bodies OCCT
  cannot join take the larger first and the fuzzy values. What follows an
  error is bounded: at most 24 further unions in one call
  (`kUnionsAfterError`), each following error's one at a time and never of
  more bodies than the union that failed, fuzzy values only for two bodies
  of at most 1000 faces together (`kRetriedFaces`) and in one order only;
  the first two that cannot be joined, or the 24th union, end it, and the
  error names the bodies. An exact union that stands after no fuzzy value gave a
  sound one is finished as it was made, not made a second time (of fewer
  than eight bodies, or of bodies of at most 1000 faces together,
  mitcad#6112; of more it is let go meanwhile, for its memory). Finishing
  a union names its faces as made, merges them (OCCT's `SimplifyResult`)
  and names the merged ones; one that misses a body or came out empty is
  not finished, as nothing takes it, and the pieces of split faces are numbered only in the
  one of the two that is taken, as each is measured for that (mitcad#7342).
  The faces that share names are measured together, each once however many
  names it holds, on several threads (`piece_measures`, mitcad#7386): the
  area integral of a B-spline face of a high degree reads its surface at up
  to 3721 points for each of its edges, and one after the other that took
  longer than the union. A measure is kept by the bytes of the face alone
  (`face_bytes`), without its neighbours' surfaces, so that a joined body's
  faces are not measured again in the next union. With `MITCAD_UNION_TRACE`
  a line says how many were measured and what their bytes, areas and boxes
  took.
  A fuzzy
  union of all is not made where two of the bodies tell that it is wrong
  (mitcad#6112): of two that meet where no face of a third reaches
  (`detail::lone_seams`, by boxes), OCCT's intersection alone
  (`BOPAlgo_PaveFiller`, `detail::acquires_self_intersection`) is made at
  that fuzzy value, and where sub-shapes of one come to meet in it, they do
  in the union of all, which is then never taken. This is asked where the
  exact union of four bodies or more is not empty and acquired such a
  meeting, of at most two pairs at each fuzzy value, those at most of the
  exact union's wrong places. Before them, whatever the number of bodies,
  the few faces at the places where the exact union acquired such a meeting
  are asked (mitcad#7337, `detail::meeting_faces`: what the boxes of the
  sub-shapes that met have in common, and every face of the bodies whose box
  reaches it), at most three groups of them at each fuzzy value and only
  meetings at those places counting; a place that more than half of all
  faces reach is not asked. The join of the eleven wrapped tiles of a
  ring, each overlapping the next by a thin wedge, made three such unions
  for nothing before its exact one stood. The
  seams of such copies have no slits
  since port patch 5793 (mitcad#5793): two B-spline faces that lie on
  each other within their tolerances wherever both are, their section
  lines all ending inside both faces, are tangent faces for OCCT's
  face/face intersection, so the halves of a pipe crossing a seam are one
  face in the overlap, where before one was split along a line where
  their difference of micrometres changed sign and the other not (a loop
  of free edges on each such pipe); the pipes' tangent contact with the
  band stays, as non-manifold edges across the overlap. Where none is,
  a union that lost material fails (`the union of the shapes gave an
  empty result`, `the union lost material of the shapes it joins`),
  one that OCCT could make with none of them fails (`the union failed`),
  each listing in its detail the inputs it lost or could not join, and
  one that only left pieces unused stands as before. Every union it would
  return, warned or not, must also hold each of its bodies (mitcad#2053,
  `detail::points_inside` and `missing_inputs`): a point inside each
  body's solids, classified by `BRepClass3d_SolidClassifier`, lies in or
  on it; a union that misses bodies is made again of the bodies it holds
  and those it misses, each united on its own, then fuzzy, and fails
  where nothing holds them all (a reported join of 31 bodies had kept the
  hub and the six blades on it, more volume than the largest). Before
  that, a wrong union leaves out the bodies that lie wholly inside
  another (`detail::contained_inputs`, `lies_inside`: its inside points,
  vertices and points along its edges and across its faces classified in
  or on the other by `BRepClass3d_SolidClassifier`) and is made again of
  the rest, taken where it holds every body. Its cause: five bare rods,
  each inside a body of the same rod with thin fins two of which touch at
  their tips (an edge on four faces); OCCT's `BRepAlgoAPI_Fuse` of such a
  pair gave nothing of either (its common was empty, its general fuse lost
  a piece of the rod), and the union of all nothing of everything they
  touch, without a warning. Without the rods OCCT's union holds every
  body; it was not valid until OCCT port patch 2170 (mitcad#2170): the
  finned rods' side faces, cylinders without a seam, meet themselves
  across the period at one vertex with an inner wire touching them there,
  and the boolean's wire splitter closed loops from one side of that
  vertex to the other. Where the union made again without the bodies
  lying inside others fails, its reason is the union's message (`the
  union produced an invalid shape`), not the empty union of the bodies
  the first union missed, which the mends after it come to. OCCT's exact union of
  a nut lying inside a threaded carriage, its bore's seam a few
  micrometres from the vertices of the thread's faces, came out with no
  solid, a result its checker finds valid; two copies of a plate whose
  sides lie 1e-4 mm apart joined to the lower plate alone. A join
  (`boolean`) of targets the tool touches that gives no solid is retried
  with the fuzzy values of a join that loses volume and fails when it
  stays empty.
  It also looks whether a body of its result lies inside another
  (mitcad#8033, `without_nested` in `boolean.cpp`, `detail::holders`): where the
  exact union is not one piece of both and the target or the tool lies in the
  other, the join is the outer one as it is, and a piece inside another piece
  goes into it. `holders` asks both ways: points of the inner body lie in or on
  the outer one (`lies_inside`), and no point of the outer one's vertices,
  edges and faces lies inside the inner one (`enters`, W-599), as a bore of the
  outer one that runs through the inner one would. Its lines are asked in every
  part between two crossings of the inner one's faces. Where no piece holds a target together with a tool
  of several solids, the join is made without the tool's solids that lie inside
  a target (`without_held_solids`): the target holds them. Where the boxes of
  the target and of the tool's other solids are all apart, these bodies as
  they are, are that join (`as_they_are`), and the kernel is not asked.
  A join or a union that is refused more than 10 m from the origin is made
  again of the same bodies moved to the origin, and moved back
  (`detail::at_the_origin`, near_origin.hpp, in `boolean_anywhere` and
  `unite`): 50 m and more away the kernel's union of a cone and a cylinder
  0.001 mm narrower than its base lost the cylinder above the cone, and at
  the origin it holds both.
  A join's pieces are checked as a union by `whole_join`
  (boolean.cpp, mitcad#8094), with or without a tolerance: two pieces that
  hold material in common (`overlaps`), or a solid of the tool that no piece
  holds (`detail::leaves_out`, held_solids.hpp: points just below the solid's
  faces, outside every target) or holds only a part of (`detail::loses_part`,
  the points a target holds not counted as lost), make the join again with the fuzzy values
  from `kUnusedStart`, and it fails in words where none mends it. The
  `join-check` line of `MITCAD_BOOLEAN_TRACE` says for each value what refused
  it, and for a lost part two points that no piece holds. `unite`
  asks the same of its unions (`MaterialCheck::left_out`, `left_apart` in
  pattern.cpp) and names the bodies. These checks and the one for a lost part
  of a body (`detail::loses_part`) look at some dozens of points of each body,
  as made and again with the faces merged. Lines through a point tell where it
  lies (`analysis::SolidLines`, solid_lines.hpp, as for the interference
  check), and a long B-spline face that winds more than two turns, such as a
  spring's side of 46.5, is searched for their crossings stretch by stretch, the
  searches of 32 stretches of a solid kept at most (mitcad#8169). OCCT's solid
  classifier, which searches the whole of each free-form face again for every
  point, is asked only where they do not say that the
  point is held, and before a point counts against a union. A join within an importer's tolerance
  (`join_within`) whose result leaves out a solid of its tool is retried the same way. Left out
  means that a point inside the tool solid, outside every target, lies
  outside the result. The retry takes the smallest fuzzy value whose
  result holds every tool solid (mitcad#5621: the exact union dropped one
  block of an extrusion whole, its side 1.8e-4 mm off a wall of the body).
  A join of one target whose exact union has a corner the stretched-corner
  check refuses is made again by gluing (the glued join, as for solids
  that only touch) and the glued result taken where it is their union:
  one valid piece of both volumes, the tool overlapping no target
  (mitcad#5717: a spout extruded from a lofted funnel's start face, its
  side meeting the loft's B-spline side only along the start circle, got
  a section curve 18 mm off that circle from the kernel's face/face
  intersection, and the curve's closing vertex grew to 13.9 mm). That
  case's section is right since port patch 5788 (mitcad#5788: the line's
  end where the spout's side, closed without being periodic, closes took
  the far end of its range), and the exact join builds it; the glued
  join stays for other corners the check refuses.
  Combine fails a join, cut or intersection of bodies with
  material whose result holds no solid ("the join of 257 bodies gave an
  empty result"), keeping the target and the tools, for any kernel. The
  face merge after a union of thousands of faces spent most of its time in
  ShapeFix's orientation of the shell's faces, which went through the
  whole shell after every face (port patch 1270); the union's own
  single-threaded parts, the stick vertices of each pair of faces and the
  solid classifier that places the result's cavities and checks its
  shells, are faster with port patches 1280 to 1284 (mitcad#1279: the
  union of 257 bodies 17 s → 12.9 s, the same result). The union is made once
  and named both before and after its faces are merged (the merge works on
  copies, `SetSafeInputMode`): where the merge breaks it, the union as
  OCCT left it is taken without making it again. The merge does move some
  curves in place, though: it heals a face whose edges it joined, and on a
  periodic surface that moves each outline by whole turns on its own, on
  edges the union as made shares. The bead of a fillet weld round a pipe
  branch has a ring on the main pipe over the line where the pipe's surface
  closes; its outer outline was moved a turn from its inner one, and both
  unions were refused. The edges' curves are therefore kept before the merge
  and put back where the merged union is not taken (`UnmergedCurves` in
  `unmerged_curves.hpp`, mitcad#7449, `geometry.union_ring_over_seam`). The reported join's
  merged union (7 458 faces) was taken for broken so, and kept as OCCT
  left it (8 721): OCCT's solid classifier, in the checker's test that
  each cavity lies outside the others, gave up on a point of a cavity in
  the plane of two far cavities' bottom faces and counted it as outside;
  such a point is now classified along fixed lines through the shape's
  box (port patch 1285, mitcad#1280). The bodies with
  free-form faces are joined after the elementary ones (mitcad#400) only
  when there are a few of them (at most 4): a machine's 30 such bodies
  among 257, each meeting a few others, took two unions of most of the
  bodies so, and a fault between a body of the first union and one joined
  after it could only be mended in the union of all.
- Near misses before a union of many (mitcad#1278, `near_misses` in
  `geometry/src/union_groups.cpp`): before the union of a group of 8 or
  more bodies, every pair whose boxes meet is looked at, on all cores,
  for a vertex of one that lies near a face of the other but not on it:
  farther from the face than their tolerances together (which an exact
  boolean takes as touching), no farther than 1e-3 mm. The pairs found,
  and those linked through each other, are united first, beside each
  other, each exactly where that is sound and else with the fuzzy values
  above; the union of all is then made once, exactly, with those unions in
  their places. Found only in the union of all, those places took a
  second union of all: the reported 257 bodies' join took two unions of
  some 10 s each (35 s in all), and now takes one (25 s, 1.7 GB at most). The
  vertices' distances to the faces near them took 0.3 s for the design's
  709 pairs and found the 7 pairs whose exact union OCCT gets wrong, no
  more; uniting each of the 709 pairs to find them took about 100 s of
  CPU time. A place the near misses miss is still found by the union of
  all and mended as above. A checked union's result is marked as found
  valid (`Shape::checked_valid`), so that operations on it check only
  what they change. A cut or an intersection of a target with a tool
  (`boolean`) that OCCT left pieces of unused, or where sub-shapes of one
  operand came to meet, is wrong as such a union is: it is made again
  with the smallest fuzzy value from 1e-4 mm up to 1e-3 mm (or the
  caller's tolerance) that leaves nothing unused, and where none does the
  exact result stands. Two copies of a plate whose side walls lie
  1e-4 mm apart, one cut by the other, came out whole and as nothing, and
  their intersection empty. A cut that lost the section of a face pair
  (faces its solids could not be built with, or faces or edges inside the
  result that its operands did not have, as the importer's cut within a
  tolerance checks, mitcad#2094) is made again the same way, taking the
  first fuzzy value that neither leaves pieces unused nor loses a section
  (mitcad#2756: a Circular Pattern of two crossing triangular coil cuts
  of a knurl, whose groove bottoms touch tangentially where they cross,
  kept a diagonal segment of a groove in the body without a word). So is
  a cut whose result has a face it made that bounds no material (it lies
  on another face of its solid turned the other way: at the points tried
  on it the face behind is no farther than the two faces' tolerances and
  1e-6 mm, the distance within which shapes touch, or the operation's
  fuzzy value where that is more, at one at least, and nowhere more than
  eight times the tolerances and the kernel's own 1e-7 mm or the fuzzy
  value, as far as a wall that opens from nothing at its edge
  can; `bounds_no_material`, mitcad#4015, W-168): a cut
  of the wall between two pockets whose profile's side lies 1.3 µm off a
  pocket's wall at one end kept the wall's faces as a wall of no
  thickness in the space it cut away, or a piece of the wall as a solid
  of its own, with the right volume. Only made faces on planes,
  cylinders, cones, spheres and tori are looked at (where operands' faces
  lie on each other; a thread's helical faces are not), and only the
  faces whose boxes come that near a point are measured (the point's foot
  on their surfaces, inside the face); elsewhere it lies in the face's
  material without more, so a cut of a threaded rod's thousand faces
  costs no more than a box search. A wall that is thin but has a
  thickness is kept (mitcad#8038: a floor of 2e-5 mm was taken for one
  of none by a point a fixed 1e-4 mm behind it, and the fuzzy cut
  swallowed it). `keeps_inside_of_tool` and the other users of
  `detail::interior_point` get a point the classifier found inside the
  solid (its centre of mass, a small step behind a face, or halfway from a
  face to the next one behind it) or none, never the centre of mass of a
  ring it lies outside of. So is a cut or a join
  whose result has a vertex whose tolerance is out of all proportion to
  the operands (`detail::stretched_vertex`, mitcad#4249: above a tenth
  of the smallest operand's size, 1e-3 mm, ten times the operands'
  largest tolerance and ten times the fuzzy value): corners far apart
  joined into one, which OCCT's checker passes (a box notch flush with
  the top of an extruded spline merged its four top corners into one
  vertex of 150 mm tolerance until OCCT port patch 4249). Where no retry
  mends it, `boolean` refuses such a body in words rather than pass it
  on. Where
  no fuzzy value helps either, the exact operation is made once more on
  the target with its faces near the tool that lie on a surface closed
  round an axis, have no seam edge and still reach across the surface's
  seam turned about that axis, their seam opposite the tool's middle and
  their pcurves moved along u to match (`seams_turned_from`, mitcad#2849:
  a rod's side that a groove from end to end left without its seam edge;
  OCCT's cut of a half-turn coil crossing that seam halfway along lost a
  piece of the section curves there and removed nothing, and found them
  on the turned face).
- Large bodies (mitcad#181): OCCT's checker runs on OCCT's thread pool
  (its jobs count their failed allocations as the calling thread's,
  mitcad#132), where it checks whole bodies (operation results, the
  bodies built from files); on one thread checking a stored body of
  23 000 faces took 37 s. A cut whose tool passes a body by (no face of
  it modified or removed) is not checked: its result is the body as it
  was, which the caller leaves alone (before, such a body that the
  checker rejected, a stored body invalid already, failed the whole cut).
  Booleans do not check their solids for being inverted
  (`SetCheckInverted(false)`: the check built a point classifier of all
  of a solid's faces on one thread, every operation). The `.f3d` import
  heals a stored body of 256 faces or more only where it differs from
  its build in the history state before (`brep::Healed`; that base is
  fixed by the file, not by the order of the builds, mitcad#243;
  `core/import/docs/f3d-performance.md`). A shape of 64 faces or more finds
  its faces by a reference through an index of its face names, made the
  first time it is asked (`Shape::find_faces`); before, each lookup read
  every face's names, and finding the faces of a large body one by one
  was quadratic in its faces.
  Measuring the distance of a tool face to a face with thousands of holes
  classifies points against all of its edges for every pair, so when the
  target's faces near a tool solid have 1,000 edges or more, up to 32 of
  the solid's vertices are classified first: one inside the target, or on
  its boundary within 1e-6 (measured), shows the touch; otherwise the
  faces are measured as before, so the answer is the same (mitcad#77).
- Patterns leave out of a cut (and of Adjust's join, which skips copies
  that reach no body) the groups of copies whose boxes stay more than
  0.1 mm from the boxes of all participants, before the copies are
  united: they change no body, and a large pattern of holes over a round
  plate had most of its copies off the plate. Copies whose boxes come
  that near each other are kept or left out together.
- Patterns leave out a copy that is the same solid at the same place as
  its original or as a copy kept before it (mitcad#1588,
  `coincident_copies` in `core/model/src/features/pattern.rs`): a body of
  revolution turned about its own axis, or two products of a circular
  pattern about two axes on one place. A join of two equal solids whose
  surfaces are parametrized differently (two spheres with their poles
  elsewhere) goes through faces that lie on each other, where the kernel's
  booleans are least reliable; such a copy adds nothing, so no boolean is
  made. Only copies that turn or mirror their object are compared, first
  by their centres of mass and tight boxes, then by points on the faces of each against
  the faces of the other (`Kernel::face_points`,
  `Kernel::boundary_distances`); a kernel that cannot measure makes every
  copy as before.
- A copy of which only a part lies on another is joined: a ball turned
  about an axis through its centre together with the rods on it lands on
  itself, the rods do not. The copies' ball faces are then one sphere,
  each closed along a line round its own rod, and such a line can run
  through another copy's rod; the kernel's join left pieces of the lines
  on the sphere, a joint of rod and ball in two edges, and a fillet of
  the joints did not close (mitcad#7156). The union, the booleans and
  Boundary Fill (`unite`, `boolean`, `boundary_cells`,
  `boundary_regions`) therefore first put coincident spheres that are
  closed along different lines on one common axis
  (`detail::coincident_spheres_on_one_axis` in
  `geometry/src/sphere_poles.cpp`): the same faces on the same sphere,
  every other edge and every name kept, the common seam and both poles
  inside each of the faces and at least three degrees off every edge on
  the sphere. A shape whose own seam is about as far off as the best one
  stays as it is. Where no common axis suits every face (a half ball
  holds no whole seam), or the operation on the bodies so changed fails,
  it is made on the bodies as they are given. Test:
  `geometry.coincident_spheres`; the whole lattice cube with its 40
  joints rounded: `cli.mcp_selections`.
- A ball whose pole a surface of another body passes beside is turned to
  another axis before a Join, Cut or Intersect (mitcad#8039,
  `detail::spheres_turned_off_passing_faces` in
  `geometry/src/sphere_poles.cpp`, called by `boolean_from` in
  `geometry/src/boolean.cpp`). A cylinder of half the ball's radius that
  nearly touches it from inside has the ball's axis almost on its side:
  the section passes both poles by a hair, where the longitude turns by
  half a turn at once, and the kernel's curve on the sphere was off by up
  to 0.07 mm on a ball of radius 10. Beside is within a hundredth of the
  radius, and not through the pole; planes, other spheres and surfaces
  round an axis through the centre meet the ball in circles and turn
  nothing. The new axis and seam are the ones of a fixed set, given by the
  sphere's own frame, that lie farthest off the other bodies. A whole ball
  is made anew, another face rebuilt round its other edges; names stay.
  A half ball holds no whole seam and stays as it is. Where the operation
  fails so, it is made on the bodies as they are given. `unite` does not
  turn balls so. Test: `geometry.coincident_spheres`.
- The edges a boolean makes have the rounding of coordinates, 1e-9 mm, to
  spare in their tolerances (mitcad#8039, `spare_the_rounding` in
  `geometry/src/boolean.cpp`). The kernel gives an edge the largest distance
  of its curves as tolerance, with next to nothing over; far from the origin,
  or under a location, the checker's points come out some 1e-11 mm
  elsewhere, and a sound edge could be found off its face. A distance beyond
  the tolerance by more than that is still a fault. Test:
  `geometry.coincident_spheres` (two balls intersected 160 m away).
- A pattern's copies with free-form faces (a sweep's, a coil's, a
  thread's) are cut out of the bodies one after another, each on its own
  and none united, where one of them comes near (its box within 0.1 mm)
  a free-form face of a body it cuts or another such copy, also of
  another feature in a run of cuts (mitcad#2756, mitcad#2849,
  `crosses_free_form` in `core/model/src/features/pattern.rs`, decided
  from `Kernel::enclosing_box`, `Kernel::faces` and `Kernel::face_boxes`
  before any operation). One operation for all of them (Adjust's copies at
  once, Identical's union of a feature's copies, a run of cuts or
  `Copying::together`'s run) can lose a section where free-form faces of
  the tool and the body cross: the copies of a knurl's coil cut at once,
  crossing the other coil's grooves where the groove bottoms touch
  tangentially, kept a diagonal groove segment (1.5 mm³) that the copies
  cut one by one take out, and the union of the two coils' copies was
  refused after a long try. Checking points spread over the copies' faces
  against the result after the cut, as mitcad#2756 first did (some 5 000
  points a coil's copies, each classified against the knurled body), took
  most of the pattern's minutes; deciding from the boxes beforehand costs
  next to nothing, and the copies one by one are what the same cutters cut
  one by one give. Copies with only planes, cylinders, cones, spheres and
  tori, and free-form copies apart from every other free-form face
  (threaded holes over a plate), are cut at once as before. Where the
  kernel cannot unite a run of cuts' tools otherwise, the features are cut
  one after another.
- A coil of less than a turn without growth has the sides that its
  section's straight edges along the axis sweep on exact cylinders about
  the axis (mitcad#2849, `exact_axial_sides` in
  `geometry/src/path_sweep.cpp`, `exact_surfaces` in
  `geometry/src/canonical.hpp`): the triangle's flat side, a square's
  inner and outer sides. The sweep builds them as B-spline surfaces within
  1e-6 mm of their cylinders; where two coil cuts of one diameter cross (a
  knurl, every groove bottom on one cylinder), the booleans met two such
  approximations lying on each other and rounding decided each crossing,
  on arm64 otherwise than on x86-64 (the cuts kept groove material at some
  crossings). On the exact cylinder both bottoms are one surface. The faces
  keep their names and edges (only their surfaces and their pcurves, lines
  on the unrolled cylinder, change). A coil of a turn or more without
  growth and without flat ends whose section has such a side (mitcad#4461,
  `has_axial_side` and `coil` in `geometry/src/path_sweep.cpp`) is built
  as the helix feature's B-rep (`detail::screwed_brep`): each edge of the
  section sweeps its own surface over all the turns, a side along the axis
  its exact cylinder, the faces split every third of a turn into pieces
  that share the surface (`side<i>#k`), which the merge after a boolean
  joins again. Swept, such a side stayed a B-spline (on its cylinder the
  face would close round the axis), and a later cut's exact cylinder of
  the same radius stayed a face of its own beside it, one face more than
  the bodies stored in files have (a hook's ring threaded by a square
  coil cut, then cut through). Such a later cut's wall and the groove's
  bottom are one cylinder, and the groove's bottom winds round the axis
  (the cut's seam cuts it into whole turns), which the join of faces on
  one surface leaves apart (`winds_round`: a thread's turns stay faces of
  their own), and OCCT's face merge alone makes an invalid body of strips
  over several periods. A join of its own (mitcad#4611, `joined_bands` in
  `geometry/src/face_join.cpp`, after the merge in `join_same_surfaces`)
  takes the pieces on one cylinder that meet along edges, face the same
  way and hold a face winding round the axis: where their outer edges
  (those of one piece only) make two loops that each go once round the
  axis without running round and back (and any other loops, holes, none),
  one face is made on the first piece's surface from those loops, its seam
  put in by OCCT's shape healing, and taken where it is one face closed
  round the axis over one turn with the pieces' area (within 1e-6, or
  within a strip of the import's geometric tolerance, 0.01 mm, along the
  outer edges, `band_area_matches`, mitcad#5334: the face's edges get
  their curves on it anew, which put a tube's wall of 3807.75 mm2 0.016
  mm2 smaller, the area the file stores for it) and the body stays valid;
  it holds all the pieces' names. Pieces whose outer
  loops none go round the axis tile a patch of the cylinder instead
  (mitcad#4692: a coil's side that runs into a later cut's wall over part
  of a turn, as a hook's ring cut by a ring sector, where the bodies stored
  in files have one face): they are made one face the same way, taken where
  the healing puts in no seam (the face may run more than a turn round the
  axis, as the coil's side does) and it has the pieces' area and the body
  stays valid. A modelled thread's turns (pieces named `…:thread(…)`,
  `…:low_thread(…)` or `…:high_thread(…)`, one outer loop that goes round
  no time) stay faces of their own, as the thread makes them, and so does
  a band with a groove's bottom running on beyond it (a rim that runs
  round and back). The trace (`MITCAD_IMPORT_TRACE`) says for each band or
  patch tried whether it was joined and why not (a patch's loops with how
  far each runs round the axis), and names by their areas two pieces of
  one B-spline surface that meet and stay apart. The same join takes
  pieces on one torus that each close round its axis (mitcad#5255,
  `closed_round`): a full round on a lip round an axis is two quarter
  tori meeting along the middle of the lip's end; on a lip reaching
  outwards that is the torus's outer equator, the circle where its
  parameter round the tube starts again, and OCCT's merge leaves them
  apart even with the closed faces cut in two first; the healing takes
  the torus's side from the rims' directions, and the face must have the
  pieces' area.
- A solid Helix that keeps its radius and has no flat ends, of one profile
  of corners with a straight side along the axis, has that side on its
  exact cylinder too (mitcad#7894, `helix_sweep` in
  `geometry/src/path_sweep.cpp`), also where no body lies on the cylinder
  yet: it is built by `detail::screwed_brep`, each side one face over all
  the turns, with the names and the number of faces the sweep gave it (not
  in pieces as the coil's, whose saved references had to be mended,
  mitcad#7056). Swept, the side was a B-spline weaving about the cylinder
  by up to 1e-6 mm, more than the faces' tolerance of 1e-7 mm: a flat ring
  of the same radii joined later to the end of a rectangular-wire spring
  crossed it at every wave, its edges were split into dozens of pieces and
  the join was refused. A profile with an edge on the axis itself is swept
  as before. Where a body the helix is joined
  to or cut from has that cylinder, the faces are in pieces of a third of
  a turn as before (`helix_brep`). The section along such a whole side
  needs OCCT port patch 7894, which splits it at the cylinder's seam also
  where the other body does not reach. Tests: `geometry.helical_joins`,
  `geometry.port.7894`.
- A Helix or Coil with flat ends that keeps its radius has those sides on
  their exact cylinders as well (mitcad#7961), for the same join of a ring
  to its end. Where its turns do not overlap, each outline of corners is
  built by `detail::screwed_brep` with the rise law (`detail::RiseLaw` in
  `geometry/src/helix_brep.hpp`; `brep_with_ends` in
  `geometry/src/path_sweep.cpp`), one face a side over all the turns: the
  helices have knots where the flat part, the transition and the full pitch
  meet, so the rise, a parabola over a transition, is exact, and the
  cylinders' curves are such parabolas on the unrolled cylinder. Flat ends
  that overlap the turn beside them are still swept in pieces of a third of
  a turn and fused, and their sides are then put on the cylinders
  (`with_axial_sides`, by `exact_surfaces`), the names and the number of
  the faces kept; where the kernel does not take them there, they stay as
  swept, and `MITCAD_SWEEP_TRACE` says why. A flat part without a
  transition, whose slope jumps, is swept as before. Test: `geometry.helical_joins`.
- A pattern of several features (mitcad#855,
  `Copying::together` in `core/model/src/features/pattern.rs`) applies
  a run of consecutive features that all join, or all cut, the same one
  body in one boolean: each feature's copies united as before, the
  features' tools as one compound. The cost of a join or cut follows the
  target, not the tool (a 6-face tool into a body of 3 000 faces took
  1.5 s), and a pattern of a dozen join features made a dozen such
  joins. The run is taken only where it is the same as the features one
  after another: the boxes of the copies of different features stay more
  than 0.1 mm apart, so each feature acts on a part of the body the
  others do not touch; it made no body; every feature's copies have
  faces in the result; and a face of the body split into pieces (named
  `#k` in their order) has one feature's copies near its box only, so the
  pieces are numbered as that feature alone numbers them. Otherwise the
  body is restored and the rest of the pattern goes one feature by one,
  so a pattern wastes at most one boolean. The last condition is foreseen
  from boxes before the boolean: a run ends before a feature whose copies
  come near a face of the body (`Kernel::face_boxes`) that another
  feature's copies come near too, unless all those copies stand inside
  the face (a flat face whose box holds them across it: bosses and holes
  on one face). `MITCAD_BOOLEAN_TRACE` says for each run why it was not
  taken or kept.
  `MITCAD_NO_PATTERN_RUNS=1` turns it off, for comparisons. A cut run
  counts as many passes over the body as its features (the split pieces'
  memory, mitcad#408).
- A pattern's optimized compute option with fillets or chamfers among the
  features copies the faces they made instead of rounding at each copy:
  `Kernel::feature_changes` gives the material the features added and
  removed (`geometry/src/face_copy.cpp`, on `removed_material`), the
  copies are moved and joined or cut in one operation each, and
  `Kernel::supported_copies` cuts off the material of a copy over a part
  of its seam that no face of the body lies under (a rounding that fails
  on the 146th of 1,078 copies is never worked out again there). A face
  the features made that lies partly in the added and partly in the
  removed material (a rounding at a wall's foot running over a face of
  the body before them) is in a piece in each solid, each piece named as
  the face; after the cut and the join, `Kernel::join_copied_pieces`
  joins the copies' pieces of one face (B-spline faces holding a name the
  copies hold more than once, meeting on one surface, rational ones too)
  into the one face the features made (mitcad#5153).
- A rectangular, circular or path pattern of features with fillets or
  chamfers among them, compute `adjust` or `identical`, is built once
  where its copies are identical (mitcad#2694,
  `core/model/src/features/copy_once.rs`): the material the features
  removed and added (`Kernel::feature_changes`, as the optimized option
  takes it), or the body they made, is moved to every element and renamed
  (`Kernel::rename_faces`) as the copy-by-copy build names its faces
  (`dressup_copies::CopyNames`; the pieces of split faces numbered in each
  copy's own order, `Kernel::piece_order` on the body as the feature that
  split them left it, moved to the element, mitcad#3751), and the copies are cut from and joined to
  the body in one boolean each whose tool is their compound (their union
  where boxes meet); a failing boolean is retried in halves. The added
  material is the features' own faces closed by a face over the hole they
  left in the body's face (`feature_changes` keeps it where it matches
  the cut of the two bodies to that cut's noise), and its copies are glued
  onto the body first (`Kernel::glued_join`: edges intersected with
  faces, no face with face; kept only where it is the union of the two),
  so a rounding that leaves the body's face tangentially keeps the area
  the features gave it (mitcad#3815). Instead of
  foreseeing whether a copy's surroundings differ, the result is checked
  against what the copy-by-copy build gives where the copies are
  identical: Adjust's tools rebuilt at every element equal the moved
  original; every copy's made faces are in the result with the original's
  areas; faces, volume and area grow by the elements times the original
  change (`Kernel::mass_properties`, within a millionth of all the
  whole-body measures that sum adds up, mitcad#3815); no body split, made or reached
  besides the changed one. A result that fails a check is dropped and the
  features are repeated copy by copy, the reason on the boolean trace. A
  grid pattern with `cell_names` names its copies off the first row by
  their cells (`transform::Cell`, `<pattern>:copy2.1(…)`), so that
  references to a copy's faces stay through a change of the counts; it is
  opt-in, as designs and scripts refer to copies by element number. The
  app's Pattern commands ask for it in the patterns of features and faces
  they add, and keep what an edited pattern had (mitcad#2815); a path
  pattern names the copies before its original by their steps. Adjust's
  check compares only the tools it rebuilds (a moved tool is the moved
  original), and the trace line gives each stage's seconds.
- Transforms check their input once (`Shape::checked_valid`) instead of
  every copy: a rigid motion, mirror or uniform scale keeps a valid shape
  valid, and checking each of a pattern's copies was four fifths of their
  time. A shape and its rigid copies share their volume, area and centre
  (`Shape::share_measures`, mitcad#6594): the first of them measured
  answers for all, the centre moved along. A copy that only renames faces (a tool a pattern rebuilt in
  place) shares the input's B-rep.
- A general affine map (a non-uniform scale) of a body maps it exactly
  where it can (mitcad#1504, `geometry/src/transform.cpp`): a
  sphere whose axes stay at right angles, the two about its axis equally
  long, becomes the ellipsoid of revolution with the sphere's parameters
  (a surface of revolution of half an ellipse), its circles circles or
  ellipses, B-splines their moved poles. Planes stay planes and lines
  lines (mitcad#2963, extruded lettering scaled 0.9 along X): a plane's
  parameters and the lines, B-splines and Beziers on it are mapped by a
  linear map of the plane's (u, v), and a line's parameter is scaled by
  its stretch, its edge's range, vertices and p-curves alike. Cylinders and
  cones whose axis stays at right angles to two directions scaled alike stay
  cylinders and cones (`mapped_axis`, mitcad#5710, mitcad#7355), their v
  scaled by the axis's or the slant's stretch. A p-curve that the map would
  run at another pace than its edge (a thread's helix, a line in its wall's
  angle and height whose edge is a B-spline) is written over the edge's
  parameters as a B-spline (`retimed_pcurve`), so a plate with drill points
  and modelled threads keeps its faces when it is scaled more along the
  holes than across them. A body whose
  faces, edges and p-curves all map so is mapped exactly; other bodies go
  through OCCT's `BRepBuilderAPI_GTransform`, which converts every face to a B-spline
  (a sphere flattened by 0.1 came out with an unorientable face). It runs
  on a copy of the body without the meshes of its B-rep faces
  (mitcad#3047, `gtransform_input`): its conversion left a B-spline face
  that carried a triangulation (any body the view had drawn) as that
  triangulation alone, without its surface, its edges' p-curves stored
  on no surface, and the view crashed on the result (a Scale preview,
  GitHub #1038). A mesh face keeps its triangles. A
  face the checker calls unorientable names the problem of its edge or
  wire in it that made it so (`util.cpp`, `first_finding`), in the
  error's detail only: a person reads "… produced an invalid shape"
  (mitcad#1851, `require_valid`'s placed error). A fillet or chamfer whose
  result the checker rejects adds what is wrong in words from the finding
  alone (mitcad#4417, `invalid_result_cause`: "fillet produced an invalid
  shape: the outline of a face of the result does not close up"), the
  face painted. A boolean adds why in
  words (mitcad#3157, `geometry/src/invalid_result.hpp`, through
  `require_valid_where_changed`'s `explain`): a target that came with an
  edge far off its faces (its tolerance above 1 mm, an earlier step's
  doing) where the tool body reaches within that tolerance ("a step before
  this one left an edge of the body far off its faces …"), the tool body
  running along a face's seam within 2e-6 mm over at least one of 32
  steps of the seam ("… runs along a curved face of the body right on its
  seam …": OCCT takes the seam for an edge on the tool's face; the same
  cut with the seam turned away works; since port patch 3382, mitcad#3382,
  a hole leaving a 1e-7 mm wall on a rounded cylinder's seam and a notch
  across a spline plate's closing point are built instead; a notch whose
  side crosses the plate's side 1e-6 mm past the closing point, where
  OCCT's face/face step found no section line beside the seam and which was
  refused with these words since mitcad#3620, is built since port patch
  3638, mitcad#3638), edges of the result widened
  far beyond the operands' tolerance and the fuzzy value ("the tool body
  meets the body so closely or at so shallow an angle that the geometry
  kernel widened the edges where they meet …"), a face closing on itself
  whose seam the tool body meets or comes within 0.01 mm of ("… meets a
  curved face on or right beside its seam … and the face's outline does
  not close up there", or its outlines cross), or else what the checker
  found in words (a face's outline that does not close, two outlines that
  cross, a closed surface facing the wrong way). The checker's status, the
  widened tolerance and the distance go to the detail, the place is
  painted. `first_finding` also reads the statuses the checker keeps only
  in the context of a shape holding the faulty one (a shell turned the
  wrong way in its solid, " (shell in its solid: …)"), which a refusal
  missed before and gave no words for.
- A taper whose walls meet or vanish within the extrusion (mitcad#1851,
  `geometry/src/taper_events.cpp`, called by `sweep.cpp`'s `tapered`)
  where OCCT's draft fails, comes out invalid, or (a valid draft) the
  profile's offset at the far end (`BRepOffsetAPI_MakeOffset`) shows walls
  meeting or vanishing on the way: the prism with (widening) or without
  (narrowing) the wedge each wall sweeps (a line's a polyhedron, an arc's
  its section revolved, ending at the centre where the arc vanishes, any
  other curve's ruled to its offset curve and sewn) and a pyramid at
  each corner whose offsets part, its sides in the two leaned planes.
  The booleans resolve the topology events: no slicing at the event
  heights, whose sections are degenerate (zero-width slits). A
  narrowing cut is tried with the wedges as many tools, then as their
  union; each result must be valid and hold the wedges as it should,
  checked with a point well inside each line's or arc's wedge (none
  left inside a narrowed solid, none missing from a widened one,
  mitcad#3000: a cut by many tools gave back the prism unchanged and
  valid). Results
  without such an event are the draft's as before. A one-loop profile
  whose edge shrinks to nothing between its neighbours on the way up is
  resolved before the draft, not after it (mitcad#4778): OCCT's draft
  leans such walls past their meeting and may never return there (a
  5 mm Cut leaning 30 degrees in, of a ring's region less two circles
  cutting into it, ran for over 40 minutes: the hole's wall met a
  circle's 0.98 mm up, an arc between the two circles vanished 1.1 mm
  up, and the ring closed 1.95 mm up, where it now ends in its ridge).
  A holed profile whose loops meet on the way up under a narrowing
  taper (`loops_meet_on_the_way`: the offset reaches half the shortest
  distance between two loops, which is exact, so without the offset
  check), or that has such an edge, skips the draft and goes on as where
  the draft fails: the outline's taper less the holes' (`holed_taper`,
  a ring ending in its ridge, mitcad#235), else resolved. `edge_vanishes_on_the_way` looks for that without
  the kernel's offset (whose check on every taper once crashed a run):
  the cap's lines and circles moved in its plane in 64 steps, each
  corner followed where its two moved curves meet, a line's length or
  an arc's angle running through zero (or a corner's curves parting);
  the offset check (`event_inside`) must agree, and where the resolved
  taper builds nothing the draft runs as before. Walls of one loop
  meeting across the profile, not next to each other, and holes that
  close under a widening taper are seen before the draft too
  (mitcad#4825): `walls_meet_across` samples the cap's edges at most a
  quarter of the far end's offset apart, each sample moving with its
  wall, and pairs walls that face each other (a neck a narrowing taper
  closes, a slot or a hole a widening one closes), not walls next to
  each other; two samples meet at the offset where each has passed the
  other's front, compared with the far end's. With the offset check
  agreeing, a one-loop profile is resolved before the draft and a holed
  one skips the draft as above. Walls meeting only at a corner's mitre
  (mitcad#5144: the tips of two notches across a neck, a notch's tip and
  the wall it points at) are seen by the same function from the corners
  whose walls open away from the way they move (a notch's tip under a
  narrowing taper, an outline's corner under a widening one): the mitre
  moves by the offset over the sine of half the corner's angle, and is
  compared with each line not next to it, moved between its moved
  corners (a facing tip is one of those), and with other curves' moved
  samples; a mitre that reaches one within the far end's offset means
  the moved loop runs through itself there, which the offset check then
  confirms (`geometry.taper_mitres_across`). Emboss's projected
  taper on a plane parallel to the sketch along its normal, and a taper
  alone along a straight sweep path, fall back to the same extrusion
  taper where their own offsets lose edges (`emboss_projection.cpp`
  `planar_tapered`, `path_sweep.cpp` `straight_taper_sweep`).
  With MITCAD_TAPER_TRACE set, the resolved taper names in the trace
  each place where three or more straight walls' offsets at the far end,
  two of them facing each other, pass within the geometric tolerance
  (0.01 mm, at most a tenth of the shortest wall and of the offset) of one
  point but not through it (`crowded_far_end`, mitcad#5995): its far end
  then has edges and faces smaller than the tolerance. That alone does
  not make the fuse fail (a slot closing 0.1 % before the far end, its
  three walls within 0.004 mm, is built exactly), so nothing is refused
  for it. A reported outline's corner reliefs, arcs of 1.745 mm drawn
  as 12 degree segments with vertices micrometres off the arc, met a
  widening taper's offset of 1.7455 mm at 100 mm; 14 walls' offsets of
  a relief passed within 0.009 mm of its centre. The exact fuse of some
  1300 bands and mitres gave, after 43 s, a face of 1e-11 mm2 whose
  wires lay wrongly in each other, the fuse within 1e-4 mm 165 invalid
  solids and the one within 0.01 mm 28. Walls meeting in one point and
  neighbours that turn a little are not counted.
- Such a taper of a profile of lines alone is built without a boolean
  (`front_taper`, `geometry/src/taper_front.cpp`, mitcad#5995), before the
  draft and the fuse above: the profile's outline is followed up the prism
  as a front whose lines all move at the same speed, each corner along the
  line where the leaned planes of its walls meet. An event is a line
  shrinking to nothing or a corner reaching a wall across the open side
  (the earliest is found from the corners' speeds, exactly, not sampled).
  There the front's points within 1e-9 mm become one, stretches where two
  walls lie on each other end in the ridge between them, and the rest is
  joined again so that the open side stays between a line and the next.
  The corners' ways, the ridges and the far end's lines are the solid's
  edges, two faces to each, one planar face for each wall; edges no longer
  than 1e-6 mm become a point. Walls of one line that come to meet (both
  sides of a slot's mouth) are one face with the names of both. A wall's
  surface has its U up the slope, along the path a sweep bends the solid
  to (`space_map.hpp`). The solid is taken only when the checker
  finds it valid and its volume is the section's area integrated between
  the events. It gives null, and the tapers above go on as before, for a
  profile with a curve, a taper nothing meets in, an event on the far end
  itself, a profile that closes whole, and any front or solid that does
  not come out so (`front taper: not built: <why>` in the trace). Where a
  sharp corner's mitre reaches a thin part of the profile across a gap, it
  ends at the wall it meets, as the offset profile does; the fused pyramid
  went on through the part and out on its other side. The reported outline
  above, 660 walls with its holes, is built so
  (`cli.taper_many_edges_reported.upper`, `.both`, `geometry.taper_front`).
- A narrowing taper that closes the whole profile before the end ends
  the solid where it closes (a point or a ridge) for a circle
  (`closing_cone`), a convex polygon (`closing_taper`) and, since
  mitcad#4080, a profile of lines and arcs that is the common part of its
  lines' half-planes and its arcs' whole circles (a circle cut by lines, a
  lens; `closing_round_taper` in `sweep.cpp`): erosion distributes over a
  common part, so the solid is the common of each arc's leaned cone (to
  its apex, or a frustum to the far end) and each line's leaned
  half-space (a block far larger than the solid), each face named by the
  side whose leaned surface it lies on. The profile qualifies when every
  sample of its outline lies in every side's half-plane and circle (a
  slot does not: its straight part lies outside its arcs' circles). It
  is taken only when it ends before the far end; otherwise the draft, as
  before. Other profiles a narrowing taper closes fail in words
  (`taper_events.cpp`). The stored designs' extrusions end so: six such
  segments of a design leaning in by 0.3 degrees add the volume the
  file's history keeps, to 1e-3 mm3.
- A wrapped Emboss's taper and a taper alone along a smooth curved sweep
  path whose walls meet or vanish (mitcad#1854) are that extrusion taper
  built straight and flat, then bent through a smooth map of space
  (`geometry/src/space_map.cpp`, `mapped_solid`): the emboss's profile
  laid out on the top's development and a point h up taken h / depth of
  the way from the foot to the top at its parameters (`emboss.cpp`
  `wrapped_events`); the sweep's straight taper along the profile's
  tangent and each place a along it taken to the path's frame a further
  on (`path_sweep.cpp` `curved_taper_sweep`, its frames as the lofted
  sweep's). `BRepTools_Modifier` carries the shape face for face: each
  surface replaced by OCCT's approximation (`GeomConvert_ApproxSurface`,
  C1, within 1e-7 of the shape's size) of the map of it over the face's
  own parameters, so that the curves on surfaces stay; each edge's curve
  likewise (`GeomConvert_ApproxCurve`); the map's derivative by central
  differences. Caps the map takes onto known surfaces (the foot and top
  cylinders or cones, the sweep's planes moved rigidly) are laid on them
  exactly, their curves on the surface refitted, so that a boolean with
  the body meets them as before. A path of several curves is bent slab by
  slab (split where the curves meet, where the bend's derivative jumps)
  and the slabs fused. Where the old construction fails and this one
  cannot build either, the error says so in words (`the taper closes part
  of the profile on its way, …`; `taper_events.cpp`).
  Wrap Body (mitcad#5024, `geometry/src/wrap_body.cpp`) carries a user's
  body through the same map of space: a point s across the axis, t along
  it and h off the neutral plane to the angle s / R at the radius R + h.
  Its planar faces parallel to the neutral plane are laid on exact
  cylinders, those across the axis on their own planes and those at one
  s moved rigidly; `mapped_solid` also takes exact images of edge curves
  with the same parameters (`LaidCurves`: the lines along the axis, the
  curves at one s moved rigidly), so that only the other faces and edges
  are approximated. The input is read only, as the emboss's straight
  taper is. The body's extent across, along and off the plane is its
  `trimmed_box` in the wrap's frame, and with `MITCAD_LOG_TIMING` the bend's
  steps are timed (`space map: step …`, mitcad#6594). `mapped_solid` fits
  the faces, then the edges, on all cores, so a map and its `LaidFaces` and
  `LaidCurves` must keep nothing between their calls; the `Shape` keeps its
  last wrap (`kept_wrap`: the extent and the wrapped body), so the model's
  `Kernel::wrap_extent` and the bend measure once and OK after a preview of
  the same wrap bends nothing again (mitcad#7461). A solid that goes once round (mitcad#5420, Bend By Angle at
  360 degrees, `WrapBodySpec::full_turn`) is cut across in two halves
  (`split_body`), each wrapped, and the halves joined (`boolean` Join,
  whose merge makes the faces the cut and the ends parted one again): one
  closed ring without coincident end faces.
- A sweep's taper along a path whose edges meet at corners (mitcad#4681;
  a turn of the tangent above 1e-4 rad, the pipe's mitre threshold) is
  swept run by run (`path_sweep.cpp` `cornered_taper_sweep`): each smooth
  run between corners by the varied sweep from a copy of the profile at
  its start, offset by the taper so far (`Variation::carried`); at a
  corner the copy's frame turns about the axis square to both tangents,
  and the mitre is the corner's section run straight on along each
  tangent to the plane halving the corner (two prisms cut by a half-space,
  their sides named after the profile's edges), as the plain sweep's
  mitred corners; the runs and the mitres are fused (exactly, then within
  1e-6 of the size). The runs' caps where they meet carry no names
  (`Range::first_cap`, `last_cap`). The closing-taper retries
  (`straight_taper_sweep`, `curved_taper_sweep`) run only from the
  profile itself, not on a carried taper. With the profile inside the
  path a taper is swept each way from it and the sides fused, as an end
  scale is, instead of one loft through the crease at the profile. The
  refusals are in words naming the Taper Angle (listed in
  `KernelError` for the translations): with the Parallel orientation;
  a narrowing taper closing the profile N mm along the path from it (the
  distance where the profile's offset first fails, by bisection,
  `closing_run`); a widening one closing a hole or a notch likewise; and
  a corner where the path turns back.
- A sweep whose one guide rail ends with its straight path (mitcad#7388, a
  wing's tip) is not lofted through copies: where the plane rule refuses
  the rail (`RailNotBesidePath` in `path_sweep.cpp`), `shared_tip_sweep.cpp`
  carries the profile in planes parallel to its own. Each section is linear
  in the path's and the rail's points there, so a side is one exact B-spline
  surface on the rail's knots, its last row of poles the tip. Whether each
  plane meets the rail once is told from its Bezier arcs' poles, not from
  samples ([A rail that ends with the
  path](../core/model-api/src/reference/sweeps-surfaces.md#a-rail-that-ends-with-the-path)).
- Taper Edges (mitcad#3910): an extrusion's side may lean only listed
  walls, each by its own angle (`ExtrudeSide::walls`,
  `FaceExtrudeSpec::walls1`/`walls2`, whole face names with their
  angles; the model makes them from the feature's `taper_edges`, sketch
  curves' `side`/`outer`/`inner` walls or a body face's `side(<edge>)`).
  `geometry/src/wall_taper.cpp` `tapered_walls` drafts each listed wall
  about its line on the start plane (`BRepOffsetAPI_DraftAngle`, one
  angle per face) and leaves the others straight, the draft meeting them
  where the leaned planes cross them; walls that all lean alike go to
  `tapered` (the taper of all walls, its events and fallbacks unchanged).
  Planes, cylinders and cones only; a failed or invalid draft is refused
  in words (`KernelError::TAPER_EDGES_*`), never built otherwise.
  Thin Extrude of body geometry and along sketch curves, and a profile
  offset (mitcad#4001): the model maps a picked body edge to the wall
  curve `c<k>` it stands for (the face's boundary order or the listed
  edges' order, `taper_edges::body_picks`) and lists that curve's
  `outer`/`inner` walls; chain walls are named `outer(<curve>)` and
  `inner(<curve>)` by the geometry, offset segments keep their source
  keys. The kernel side is unchanged.
- Checks where a boolean changed the body (mitcad#121, `geometry/src/
  util.hpp`, `is_valid_where_changed`): a shape the checker found valid
  says so (`Shape::checked_valid`: boolean results, roundings and
  chamfers, the bodies built from files). A boolean whose targets are all
  such gives the checker only the result's faces it does not share with
  them and the faces that meet those at a vertex, and counts over the
  whole result that each shell is connected, holds no face twice and has
  one face on each side of each edge running along it in opposite
  directions. A face the result shares, and whatever only such faces use,
  is as it was checked (the non-destructive boolean leaves its inputs'
  sub-shapes alone, and the face merge changes only what the faces it
  merges use), so the answer is the checker's on the whole shape. One
  exception (mitcad#4925, `detail::FaceCurves`): the merge writes the
  curves of edges on their faces in place, also on faces it then leaves
  as they were (trying to join two faces of one cylinder that meet along
  its seam line, it swaps the two curves of a seam on it, and the face
  left no longer closes on its surface: a Join on a tube whose side a
  flange's footprint had split at the seam left the side unmeshed). The
  boolean and the same-surface join therefore record each face's edge
  curves before the merge and check a face whose curves changed as a
  changed face; a boolean result the merge broke so is taken as the
  operation made it, the merge undone (`run_operation`,
  `KeepingOperation::undo_simplify`, W-367), its faces on one surface joined
  afterwards on a copy (`join_same_surfaces`). Port patch 5052
  (mitcad#5052) makes the merge put back the curves of the edges of a
  group of faces it gives up, so such a result keeps the merge's other
  joins (on the reported design it was the merge after the join itself:
  the pillar's side met at the seam's vertex by the flange's footprint,
  two faces, grouped, the seam swapped, the wire not built). Port patch
  5092 (mitcad#5092) gives up a group whose merged face would be pinched
  to a point (its wire, along a seam of the surface, reaching one vertex
  twice at one point of the 2D space) where a wire explorer, as the
  validity check and the mesher use it, does not follow the wire round
  through all its edges: in the other orientations of that
  pillar and flange the merge made such a face, not closed, and the
  boolean remade the join without the merge; the boolean
  traces a merge it undoes as "the merge broke the result", and as "made
  again without the merge" an operation it makes a second time because the
  result with the merge undone is refused too. Port patch 8367
  (W-367) keeps the seam of a side whose surface goes on past its full
  turn, where the merge dropped it. Where edges end on such a seam (its
  surface's ends lie apart, so OCCT does not call it closed) the merge
  would also give the one edge it makes of two spline edges a curve in u
  and v that ends a full turn off, and break the side: `run_operation`
  names the far ends of those edges as vertices to keep
  (`detail::vertices_beside_open_seams`, `open_seams.cpp`, W-367), so
  they stay in pieces there and all else merges. The checks after
  other in-place writes (the shape healing and the edge merge of
  `face_join.cpp`'s single seams and bands, the lines where a body
  touches itself in `face_join.cpp` and `touching_lines.cpp`, the split
  of `vanishing_split.cpp`, the patches sewn in by `remnant_patch.cpp`)
  pass by only the faces whose curves `detail::FaceCurves` finds as they
  were too. Where
  the result is not solids of shells, any of that does not hold,
  or most faces changed, the whole shape is checked; a solid of several
  shells (a body with a void) is also checked as a solid, how its shells
  lie in each other (`BRepCheck_Solid`, mitcad#855). A solid of a shape
  found valid is valid (`geometry::solids`). On bodies of 5 000
  faces the whole check took seconds after every join and cut. A result
  the checker rejects only for faults its targets had (a stored body of
  an imported design with slivers of its own, mitcad#4512;
  `detail::inherited_faults_only`: faces and edges of a target, unchanged,
  rejected there too, an edge with only the targets' faces beside it; a
  face's own faults do not depend on its neighbours, mitcad#5263) is taken
  and kept as not found valid, as roundings and chamfers already were
  (mitcad#107); a fault of a face the operation made or changed, or of a
  shell or solid as a whole, still refuses it. (mitcad#5491) A face the
  result shares that the checker sees only because it meets a changed
  face at a vertex is checked without testing whether its outlines cross
  themselves (`BRepCheck_Wire::SelfIntersect`): the input's check found
  its outlines, which are unchanged, not crossing. Those faces and the
  changed ones are checked apart (the changed ones in full; the others by
  the checker without its geometric controls, and each of their edges'
  curves on them by the geometric control of edges). The checker checks
  face by face, so this leaves out only that one test. A thread's crest
  whole over all its turns (two long helices that run diagonally across
  its parameters) took about a second at every cut into the face it
  starts from. A tool the checker found valid gives the boolean its faces
  as kept too, turned over in a cut (a pattern's copies of a tapped hole,
  united, then cut). A union whose shapes were all found valid
  (`geometry::unite`) checks itself where it changed in the same way.
- A shape keeps its faces' kinds and areas once measured
  (`Shape::face_measures`, `face_infos` measures them on all cores), and
  its tight bounding box is its faces' boxes found on all cores, a face
  whose quick box (its edges' and its surface's poles, the edges' alone
  where the surface is ruled, without tolerances; then a closer one, the
  edges' own and the surface's poles split finer) lies inside the
  box found so far left out, as it cannot widen it (`trimmed_box`,
  mitcad#6594): the
  `.f3d` import asked for the faces of the same large body dozens of times
  an extrusion. Each face's box is the trimmed face's
  (`geometry::trimmed_face_box`, mitcad#2020): its edges' optimal box,
  widened only to interior points where the surface has an extreme along
  an axis, searched from a grid of points inside the face; a face ruled
  along a parameter (a plane, cylinder, cone, extrusion, a spline of one
  straight span) has none and gets its edges' box without the search,
  which took seconds on a gear's planar face of 120 edges. Nor is an
  axis searched where the surface provably has no extreme along it
  inside the face's parameter rectangle (a torus or sphere whose extremes
  along the axis lie outside it, a surface of revolution of a planar
  meridian clear of its axis turning outside the face's angles,
  mitcad#2023). The search classifies its points by a polygon of the
  face's parameter curves built once per face (OCCT's classifier only
  near the polygon, a bounded number of times), and its climbs are
  bounded per face; a search cut short keeps OCCT's box on its sides. OCCT's
  `BRepBndLib::AddOptimal` boxes the surface over the parameter rectangle
  the boundary spans (the whole surface on a face flagged as its natural
  restriction), so a fillet's corner plate trimmed from a larger surface
  read millimetres larger than the body. Sampling that rectangle beyond
  the face, OCCT's box fails on a surface with no value there (mitcad#2633,
  which left Section Analysis unable to cut a shelled body; an offset
  surface, as a shell's inner faces have, has no value where the surface
  it is offset from has no normal):
  OCCT's box from the surface's own bounds stands in for it (an offset
  surface's from its basis surface's poles), or, when that fails too,
  every side is searched inside the face; a point inside the face where
  the surface has no value makes the search untrusted like one cut short,
  and without any OCCT box the failure stands. These boxes are made in
  the analysis library (`geometry/analysis/src/trimmed_box.cpp`,
  mitcad#2668; the geometry library's `trimmed_box.hpp` names them), so
  that the analysis library's own box, `analysis::bounds` (Physical
  Properties' box, the box Section Analysis' section, clip and measure
  size their cover plane from, the STEP comparison's bounds), keeps OCCT's
  optimal box of each face but boxes a face it fails on by the trimmed
  face's box: before, a shelled body's Physical Properties and Section
  Analysis' measure failed there although its view was cut. On the
  reported shelled bottle of GitHub #764 (never committed)
  `cli.section_bounds_reported` checks each face's own area, the body's
  box at its own sides and Section Analysis' cuts and misses.
  The looser, quicker box that holds a shape is `enclosing_box`.
- A shape also keeps its edges' middles and curves once worked out
  (`edge_middles`, `edge_geometries`) and a box that holds each face
  (`face_boxes`, `Kernel::face_boxes`, on all cores; faces of linear
  extrusions and of offsets of B-spline, Bezier, analytic and extruded
  surfaces get boxes of their own, mitcad#311 and mitcad#5402; swept and
  other surfaces unbounded ones): the `.f3d` import's
  lookups of a face through a point pass over the faces whose box lies
  farther than the tolerance, instead of measuring the point's distance
  from each of a body's 23 000 faces (mitcad#119, [performance.md](performance.md)).
- **Operations must not modify their inputs.** Several OCCT algorithms
  write into input sub-shapes (p-curves, tolerances), which made a feature
  give a different B-rep depending on what ran before. Merged booleans,
  fillets, chamfers, shells, lofts from faces and shape healing therefore
  work on copies (`detail::InputCopy`, `detail::working_copy` in
  `geometry/src/history.hpp`). `MITCAD_CHECK_INPUTS=1` fingerprints inputs
  before and after every operation and reports changes on stderr
  (`geometry/include/mitcad/geometry/input_check.hpp`); geometry tests run
  with it.
- OCCT crashes become errors where possible (`catch_occt_crashes`; on
  Linux and macOS needs `OCC_CONVERT_SIGNALS`, defined in the root
  `CMakeLists.txt`; on macOS a fault is SIGSEGV or SIGBUS).
  Handlers are installed on the app's model worker thread, on its section
  worker's thread (mitcad#438), on its UI thread at start (`app/main.cpp`),
  in `mitcad-cli`'s `main` and on the import's threads. The analyses the app asks for run as operations too
  (mitcad#392): the analysis bridge (`core/cpp/bridge/analysis.cpp`) runs
  section, clip, measure, distance, interference and physical properties
  through `geometry::run_operation` (`guard.hpp`, the public form of
  `run`), so a crash in Section Analysis' booleans is an error: the body
  is shown whole and the panel shows the error. Section Analysis clips and
  sections the bodies shown together on OCCT's thread pool, each body its
  own operation there (`analysis_clip_all`, `analysis_section_all`,
  mitcad#438), and skips the booleans of bodies the plane does not reach
  (from their kept boxes); the calling thread's cancel source
  (`geometry::cancel_source`) reaches each task, and the tasks not started
  once it is set fail as cancelled. For Section Analysis off the UI
  thread, `analysis_detach_all` (`Kernel::detach_all`) detaches the bodies
  first, on the thread that owns them: a copy that shares no sub-shape
  with a body the plane may reach (`geometry::independent_copy`, with the
  same names, its box, its mesh faces' triangles), and of a body the plane
  passes only its kept box. A boolean of a section or a clip that lost the
  curve where the plane crosses a face is an error too (mitcad#6115,
  `geometry/analysis/src/failed_pairs.cpp`): OCCT only warns that the pair
  of faces failed and goes on, and the section came out empty; a failed
  pair that only touches is let through, told from the extent of the faces
  themselves, not of their surfaces beyond their boundaries (mitcad#6330;
  `f3d.corpus_sections` and `core.sections_reported.*` count both on stored
  designs and check each refusal against the body's mesh). A clip's boolean
  may also give the body back whole and report nothing; what it leaves is
  looked at for points of its faces beyond the plane, and any make that cut
  a failed one (mitcad#6830, `geometry/analysis/src/left_beyond.cpp`), so
  that Section Analysis never shows a body uncut without its warning. The
  crash that was reported came from mesh bodies: OCCT's booleans need surfaces
  and read a null handle on a face without one, so the analysis sections
  and clips mesh bodies on their triangles instead
  (`geometry/analysis/src/mesh_section.cpp`).
  The import's queries in the same bridge (the comparisons, boundary
  distances, face point, points inside, segment crossings, edge middles,
  face points and boxes, new faces, changed volume) run as operations too
  (mitcad#2294): a crash inside OCCT is the query's error, which the
  replay's geometric checks already take as a failed check, instead of the
  end of the import process. The boundary distances' index, kept with the
  shape, is locked outside the operation (a crash on Linux and macOS does
  not unwind the frames between) and its probes are set up so that a
  crash halfway leaves them to be set up again. A face without a surface
  (a mesh body's triangles) has no probe and an edge without a curve is
  left out: the other faces measure, and a point only such a face could
  measure has the infinite distance ("could not be measured").
  The points inside keep the last eight solids' classifiers, rays and boxes
  on each thread, and the segment crossings the last four shapes' faces
  with their boxes and intersectors (an import's replay tests points and
  segments against the same stored bodies item after item, and the set-up
  is the expensive part, mitcad#2929); one a crash left halfway is marked
  busy and set up again. A plane face also keeps its boundary in pieces
  (`PlaneBoundary`, mitcad#5048): every edge's curve in the plane, its ends
  at its vertices, each piece within a known distance of its curve, in
  rows across the plane. Where a line meets the plane farther than that
  distance and the face's largest tolerance from every piece, the parity
  of the pieces a ray from the point crosses tells inside (a crossing,
  its side from the face's orientation) or outside (none), and OCCT's
  intersector is not asked; nearer, it settles the point as before. The
  intersector classifies with a classifier of the face's wires, which
  gives up on a wire it cannot walk as one chain (one through a vertex
  twice, as a cut of touching outlines leaves) and then classifies every
  point against every edge, and on a face of mixed edge tolerances sets
  itself up anew for a point outside: on the floor a cut left around a
  sketch's lettering it took 138 s of one body's region check.
  Many segments cross the faces on all cores, each face with one thread
  (`cross_face`, mitcad#7336), and their crossings are gathered in the
  faces' order, as one face after another finds them. Two threads never
  ask one face: OCCT's classifier of a face's wires changes itself also
  when it is asked. A comparison's set-up (`analysis::compare`: the points
  sampled on each face, the other body's projections) does the same.
  The points inside a closed solid whose faces all have surfaces are
  settled by rays first (mitcad#4853, `RayClassifier` in
  `core/cpp/bridge/analysis.cpp`): a ray from the point crosses the faces
  (`IntCurvesFace_Intersector`), an odd number of crossings is inside
  (even for a solid turned inside out, which holds the point at infinity),
  a face within 1e-7 mm of the point is on it; a ray is used only when no
  hit is on a face's boundary or tangent and no two hits are within the
  solid's largest tolerance of each other, and two clean rays in different
  directions must agree. OCCT's solid classifier, which checks every ray
  against the edges its line passes by an extremum per edge (a global
  search on a B-spline edge, milliseconds a point), takes the points the
  rays leave and the other solids (`core.points_inside_rays`: the
  classifier's answers on a block whose holes meet in B-spline edges).
  Whether a solid is closed is told by its shells; a solid's own flag is
  seldom set, and by it the rays hardly ever ran (mitcad#7499). The
  classifier also takes the points where it could answer otherwise than a
  count: on a face's boundary or beside it on its surface, nearer a face
  than the solid's tolerances (within an edge's tolerance it finds a point
  on the solid; not on a solid with free-form faces), and where the first
  crossing's side does not agree with the count (overlapping or wrongly
  turned shells).
  The answers are kept with the solid's classifier, by the points' exact
  coordinates (mitcad#7239, `KeptSolid::answers`), so CAM's search of
  threaded holes does not ask the rays again after every change to a setup.
  On a solid with free-form faces a point is told first by the crossings
  of short segments to the nearest points told before (mitcad#7456), by
  the same rules as a ray: a line through the whole solid is looked for
  among the triangles of the net over each such face it passes, which
  beside modelled threads took milliseconds, a segment on the few faces
  beside it.
  `MITCAD_TEST_OCCT_CRASH=<operation>` forces a crash (`cli.occt_crash`,
  `cli.occt_crash_section`, `core.analysis_crash_*`,
  `tools/ui-section-crash-test.sh` with `clip` and `section`).
  On Linux and macOS OCCT's handlers are the process's; a crash outside
  an operation that catches it (`Standard_ErrorHandler::IsInTryBlock`)
  goes to the handler installed before them, the application's crash
  report (below), instead of OCCT's "no catch was found" exit
  (`geometry/src/guard.cpp`, `geometry.guard_*`). On Windows OCCT's
  handlers (the unhandled exception filter, the C runtime's signals) turn
  a fault into an exception only on a thread running an operation
  (`run` in `geometry/src/util.hpp`) and on OCCT's own threads while one
  runs; any other fault goes to the filter installed before them, the
  crash report, with the stack from the fault.
  A crash deep inside OCCT's frames (mitcad#4095: a distance between two
  bodies faulted in the knot search of an edge's curve under the
  classification of a point in a solid, and 0.84.0 aborted) is the
  operation's error on Linux and macOS too, also where the exception
  OCCT's handler makes of it cannot reach the operation:
  `detail::call_recoverable` sets an error handler of OCCT's where the
  operation's work starts and a recovery point (`sigsetjmp`), and the
  terminate handler and the SIGABRT handler `catch_occt_crashes` puts in
  front of the crash report's take the thread back there when a crash was
  being turned into an exception in the operation (OCCT's handlers in the
  frames left behind are unlinked first); every other termination and
  abort goes to the crash report as before (`geometry.guard_occt_frames_*`
  fault in an edge's curve under the distance, under a noexcept frame,
  and abort after a converted crash). The distance between two bodies
  first refuses broken spline definitions in words
  (`analysis::require_evaluable`: knots not finite and increasing, a
  number of knots that does not fit, control points or weights not
  finite), read from the stored curves and surfaces without computing
  any. Whether a body lies partly inside the other's solid
  (`analysis::min_distance`, mitcad#6055) is looked for only among its
  vertices in the solid's box, and OCCT's extrema then measure between the
  solids' shells: given the solids, they classify every vertex of each in
  the other, however far apart the two are, which took over 20 s for two
  bent panels of 440 faces.
- C++ exceptions never cross the bridge (mitcad#937). Every
  `#[cxx::bridge]` with an `extern "C++"` block includes
  `core/cpp/bridge/trycatch.hpp` (`include!("bridge/trycatch.hpp")`; a
  new bridge does the same), which overrides cxx's
  `rust::behavior::trycatch`: the shim of each C++ function returning
  `Result` catches `Standard_Failure` (its message, or "OCCT exception
  <type>" without one), `std::exception` and anything else ("unknown C++
  exception"), and Rust gets an `Err` that becomes `KernelError::Failed`.
  cxx's own `trycatch` catches only `std::exception`, so an exception of
  another type, thrown by a bridge function that calls OCCT or the
  geometry's helpers outside `run_operation`, would have reached the
  shim's `noexcept` and ended the process. OCCT 8.0.1's `Standard_Failure`
  derives from `std::exception`, but the boundary does not rely on it.
  `core.bridge` (`test_exceptions_across_the_bridge`, through
  `core/ffi-kernel/src/kernel/exception_probe.rs`) throws each kind.
- Where OCCT cannot impose what a feature asks, the geometry builds the
  surfaces itself (`geometry/src/skin.hpp`: interpolation with end
  derivatives, Gordon surfaces). Lofts with end conditions or rails
  (`loft_skin.cpp`), asymmetric and curvature-continuous fillets
  (`blend.cpp`), setback/blend corners (`corner.cpp`) and the
  curvature-continuous corners where G2 roundings meet (`g2_corner.cpp`,
  mitcad#2332: polynomial Boolean-sum patches from the faces' and the
  roundings' second-order data, fitted exactly as B-splines) are built so;
  free lofts stay OCCT's through-sections, except two sections (ruled
  or smooth, mitcad#2191) that both run on smoothly through matched
  vertices where OCCT's faces would meet at a crease: their faces' edges are eased so that the faces are tangent
  there, the faces joined so pieces of one surface (`match_seams` in
  `loft_skin.cpp`, mitcad#2141), which offsets (Shell, Thicken) need.
  Two sections merged into one smooth closed edge each (Tangent Edges:
  Merge, mitcad#2162) are skinned as they are too (mitcad#2271): OCCT's
  through-sections would make their one side face a clamped surface that
  only closes on itself, which the kernel's offset does not take. A side
  that is one surface all round the sections is made periodic where it
  closes smoothly (`periodic_where_closed`), and a merged section's curve
  (`joined_curve` in `loft_merge.cpp`) is continuous in its second
  derivative along each former edge, only in its first across the former
  joins. A symmetric Thicken splits the half offset of such a face at
  those joins (`split_at_creases` in `surfaces.cpp`). Where the half-way
  sheet cannot be cut so (a loft from a trimmed edge and its mirrored copy
  meeting at an angle: the kernel lengthens their offsets to the meeting
  line, with a knot on the face's boundary), or its pieces give no sound
  wall, the solid is built from the sheet itself, half the wall to each side
  joined along it (`thick_from_the_middle`, mitcad#8125). Where a sheet's free
  edges cross a sharp crease at an angle the kernel's intersection join runs
  their offsets past the crease to points apart, a fin; `crease_ends.cpp` ends
  the walls on the normals there and closes the corner with a flat face
  (mitcad#8161). Where several creases end at one corner of the outline that
  join gives no sound solid; over flat faces `flat_wall` in the same file
  makes the solid face by face, without the kernel's offset (W-676). A
  symmetric Thicken of such a sheet joins its two sides at the sheet's own
  edges (`joined_sides`), without a boolean: both stand on copies of one sheet
  with the same numbers. Two sections of one
  closed edge each with Tangent Edges: Keep (a circle and an ellipse or a
  closed spline) keep OCCT's through-sections surface, put on the same
  surface made periodic where it closes smoothly, its edges' curves
  carried over (`periodic_closed_sides` in `loft_skin.cpp`): the geometry
  and topology unchanged, the side offset outward as Merge's is. Where a
  side is continuous in its second derivative where it closes (a merged
  circle or spline outline), `periodic_where_closed` keeps that there
  too, and `smooth_where_c2` does the same at the knot where a merged
  ring was cut to start and joined again (mitcad#2308): kept C1, the
  side's offset (a symmetric Thicken's half wall) was C0 along those
  lines, which the kernel's offset refuses and which can neither be split
  at nor cut out of the face. A join where the curvature jumps (a slot's
  line and arc) stays C1.
- Import of STEP assemblies (mitcad#1274): `Kernel::read_file_structure`
  reads the file once (`geometry/io` `read_step_structured`) and gives
  each distinct part's bodies once, in the part's coordinates, with the
  instances that place parts and sub-assemblies; the model
  (`core/model/src/exchange/assembly_import.rs`) makes a component per
  part (its bodies one base feature) and an occurrence per instance, so
  repeated parts share one B-rep in memory, in the design file and in
  the display meshes. Files without an assembly come as bodies, as
  `Kernel::read_file` reads them. Into a design with content, the import
  is wrapped in a component named after the file (mitcad#1629,
  `Document::import_file_wrapped`, `import_file`'s `wrap`).
- Faces coloured on their own in STEP and IGES files (mitcad#2313): the
  XCAF collector (`geometry/io/src/xcaf.cpp`) gives each body, beside its
  one colour, the faces whose own colour (on a face sub-shape of its part)
  differs from it, by the face's index in `TopExp::MapShapes` order
  (`io::Body::face_colors`; IGES sewing carries them to the sewn faces).
  They cross the bridge in `BodyInfo`/`StructureBody` and reach the model
  as `ImportBody::face_colors`; `Document::add_base_features` turns them
  into document appearances and face appearances on the base feature's
  `<feature>:import(<i>)` faces in the import's undo step
  (`core/model/src/exchange/face_colors.rs`). On export the faces' own
  appearances go out as `ExportBody::face_colors` and the writer sets them
  as surface colours on face sub-shapes (`add_face_colors`). 3MF writes
  them on the faces' triangles (mitcad#2385: `Kernel::triangle_mesh_faces`
  gives each triangle's face, `mitcad_3mf::Mesh::triangle_colors` the
  triangles' `pid` and `p1`); STL and OBJ ignore them.
- Annotations in STEP AP242 files (mitcad#7236): `geometry/io` makes and
  reads the entities itself with OCCT's STEP classes
  (`step_annotations_write.cpp`, `step_annotations_read.cpp`), not with the
  GD&T mode of OCCT's translators, around the same transfer of the bodies.
  `io::StepAnnotation` is the file's own terms: a kind, a value, a
  tolerance, picks as a body and the index of a face or an edge in
  `TopExp::MapShapes` order, and the picture's lines; the bridge's
  `step_annotations.cpp` carries them to
  `core/model-base/src/step_annotations.rs`. The model puts each on the
  definition of its component (`core/model/src/exchange/step_annotations.rs`:
  an occurrence with annotations of its own is a definition of its own) and
  an import's on the base features' faces; what a design's annotation is in
  a file and back, and every word about it, is
  `core/model-api/src/step_annotations.rs`, its picture
  `annotation_pictures.rs` with the bundled single-line font
  ([reference](../core/model-api/src/reference/import-export.md#annotations-in-step-ap242-files)).
- Export: 3MF and STL are written by the model from
  `Kernel::triangle_mesh` (one closed, outward-facing mesh per body,
  placed by its occurrences). STEP, IGES, OBJ and BRep go through
  `Kernel::write_file` with each body's placements (`ExportBody::placements`;
  STEP as an assembly, the others as moved copies); STEP in the design's
  coordinates goes through `Kernel::write_step_tree` instead
  (mitcad#1915, `core/model/src/exchange/step_tree.rs`): the design's
  component tree, each distinct component once as a part or an assembly
  instanced by its occurrences, as the import reads it back; a design of
  its own bodies only is the design alone, one top-level part holding its
  solids (mitcad#2861) and sheets (mitcad#2897), also those of bodies of
  several pieces, grouped back by name on reading (mitcad#2958). USDZ is written by
  the model from `Kernel::face_meshes` (each face its own vertices with
  the surface's normals, in the order `Kernel::faces` lists them, so
  face appearances find their triangles; a mesh body's texture
  coordinates, its UV nodes, as `FaceMeshes::uvs`, mitcad#1874): a mesh per placement under
  `Xform`s of the occurrences, materials from the appearances
  (`core/model/src/exchange/usdz.rs`, `core/usdz`); with `animation`
  (mitcad#1597, `exchange/usdz_animation.rs`) the occurrences' and bodies'
  placements are time-sampled, from poses given or from a motion study's
  steps evaluated apart from the document (`Document::study_placements`),
  the meshes written once. URDF (mitcad#2100, `exchange/urdf.rs`) is
  written by the model too: a ROS 2 package folder whose links are the
  root component's units that move as one (grounded occurrences and the
  root's bodies the base, rigid joints and rigid groups joined), whose
  joints are the joint solver's joints walked as a tree from the base
  (multi-motion kinds as chains of single-axis joints, loop-closing ones
  left out), with a binary STL per body from `Kernel::triangle_mesh` in
  its link's frame and inertials from `Kernel::physical_properties`.
  Mesh names are unique even when the volume ignores case. The URDF
  model export and text glTF writer check their actual output paths so
  the Export dialog can confirm replacement before any files are written.
  MCP's `model_export` gives the URDF export a check of each file
  (`export_urdf_checked`, `core/mcp/src/package_export.rs`, mitcad#6158),
  so that no link leads the package out of the server's folders.
  Drawings (mitcad#471,
  `export_drawing`): `Kernel::project_view` gives a view's edges with
  hidden lines removed (OCCT's `HLRBRep_Algo`, lines and circles exact,
  other curves as polylines; where two shapes overlap, the seen stretches
  of one's lines inside the other hidden where a face of the other lies in
  front of them by a line along the view, as the algorithm hides only
  where projected lines cross, mitcad#5771; a round edge's seen or hidden
  part of no length, left where the edge runs along the boundary of the face
  hiding it, joined to the part beside it before the lines are extracted, as
  OCCT makes a whole circle of it, `geometry/src/hlr_short_parts.cpp`,
  mitcad#6790; `HLRBRep_PolyAlgo` on a triangulated copy
  when asked or when the exact one fails, for mesh bodies, and for a
  drawing's views of bodies with free-form faces, where the exact one
  took half a minute a view, or with many B-spline edges against many
  faces (mitcad#1033), or with many pairs of B-spline edges whose lines
  lie on each other in the view (mitcad#2871) (`ViewSpec::quick`, mitcad#962; its segments
  fitted back into lines and arcs, each round edge's run drawn as that
  edge's own projected curve, an arc or a B-spline, mitcad#4961, a run
  over two copies of an edge as the part it covers, pieces of a chord
  shorter than a millionth of a millimetre joined into its end,
  mitcad#6790, a closed edge that covers only part of a circle as that
  arc, mitcad#6952; an
  outline the triangles hid past where it ends in the open drawn seen as
  far as nothing lies in front of it, tested just beside the points of
  the true outline on its face (where the face's normal is square to the
  view), on the side the face does not cover (a face in front counts
  where its edges bound it, not out to their tolerance), mitcad#5633,
  `docs/performance.md`) and a
  section's cut faces (Section Analysis' `analysis::clip` and
  `analysis::section`; a view's local sections, mitcad#3519, cut by
  `analysis::clip_in_region` and `analysis::section_in_region` with the
  boundary as a region of the plane at their depth behind the front the
  kernel measures, or through the edge, axis or hole centre picked for
  its depth on a view across it (mitcad#3854: `LocalCut::level`, found
  again by its names whenever the views are worked out), along the
  boundary's own lines, arcs and Bézier
  curves when it is freehand, a spline or sketched (mitcad#3589; the
  drawing draws the boundary as a thin line over the view),
  `ViewSpec::local`; a cross-section, mitcad#3892, `CutPlane::cross_section`:
  the sides of the cut faces alone, no hidden-line removal, along a line
  of more than one leg each leg's (mitcad#4013), a revolved one in narrow
  lines (`LinePens::narrow`); an offset or angled section, mitcad#3954, cut by
  `ViewSpec::section_path`: an offset section's legs each by
  `analysis::clip_within` within their stretch at their own depth, an
  angled section's legs each cut what lies between the planes halving
  their bends, turned about the bends into the first leg's plane,
  the lines its jogs or bends leave across the cut dropped; a section's
  depth, mitcad#6983, `CutPlane::depth`: what lies farther behind each
  leg's plane clipped away; what the drawing works out itself (shading,
  picks, threads, weld beads) goes by the same legs, mitcad#6999, a
  straight section's its plane, each triangle and line cut exactly there,
  mitcad#7142 (a local section's shading along its boundary,
  `core/model-api/src/drawing_local_shading.rs`), and shades and picks a
  body any section leaves whole whole, mitcad#7007, with the weld beads, weld
  symbols and model annotations on it, mitcad#7008,
  `core/model-base/src/section_legs.rs`,
  `geometry/src/drawing_section_path.cpp`), `Kernel::round_holes` the holes (coaxial
  cylinders with the material outside, a counterbore or countersink
  beside them); the drawing crate (`core/model-drawing`, no geometry library)
  lays the sheet out (views by the projection method, sizes, callouts,
  the hole table with the `threads` query's threads, the title block)
  and writes PDF and SVG itself and DXF through `core/dxf`. An export
  lays out a temporary drawing and draws it as a drawing kept in the
  design is drawn (below, *Drawings in the design*).
- A mesh body (STL, OBJ) is a face with a triangulation and no surface.
  `geometry::transform_shape` moves a copy of the triangulation, and the
  validity check skips such faces. Surface operations do not take one
  (mitcad#399): the features refuse a mesh body they name, with its
  name, and leave mesh bodies out of all bodies
  (`core/model/src/features/surface_bodies.rs`, through
  `Kernel::body_kind`); the geometry facade refuses faces without
  surfaces before OCCT's booleans, dressups and face operations get them
  (`detail::require_surfaces`, `geometry/src/util.cpp`); and the app's
  inputs of those features do not offer them (`InputDef::withoutMeshes`,
  the pick item's geometry `mesh`). Convert Mesh (mitcad#462,
  `features/mesh_convert.rs`) rebuilds a mesh body of one profile
  extruded straight as a solid: the section is found in Rust from
  `Kernel::triangle_mesh` (adapted from SolidCraft,
  `third_party/solidcraft/mesh_convert.rs`; arcs inside a loop, a rounded
  corner or a slot's round end, are MitCad's own `mesh_convert/outline.rs`,
  mitcad#5013) and built by `Kernel::extrude`,
  so the faces are named as an extrusion's; no kernel function of its own.
  Its Faceted solid mode (mitcad#1082, `features/mesh_convert/faceted.rs`)
  takes any closed mesh: welding (a mesh closed as it is keeps its
  topology, only its short edges collapsed, mitcad#3339), the repair of
  duplicates, walls of no thickness and slivers, orientation, cavities (shells inside others, the
  boundary's `cavities`, mitcad#3085) and the merge into planar
  faces are Rust, the solid is `Kernel::boundary_body` (the IFC import's
  builder) adopted under the feature's face names, a new body; an invalid
  one is refused with `Kernel::validity_problems` said in words
  (`features/mesh_convert/validity.rs`); adding the
  feature hides the mesh body in the same undo step
  (`document/mesh_convert.rs`), keeping a Show When condition of the body,
  which it holds back while the conversion is in the timeline
  (mitcad#1157). The view shades a mesh body from a copy of its
  triangles (mitcad#2795, `app/view/MeshShading`): OCCT would shade
  the face with one normal per shared node, the average of the triangles
  around it, which rounded off every hard edge; the copy has each node
  once per smooth group of the triangles around it (neighbors parting
  by less than 40°), with a normal each, and leaves out triangles
  without area. The groups and normals are Rust
  (`core/preview/src/shading.rs`, through the bridge
  `core/ffi/src/mesh_shading.rs`); the body, its selection and its
  picking stay the model's. A mesh body with face colors
  (`ColoredMeshBody`) or a texture (`TexturedBody`) is drawn from the
  same copy, and `model_render`'s pictures shade its display mesh face by
  face the same way (mitcad#2852, `crease_shading_by_face`). The app's
  panel and Insert Mesh's Convert to solid make it.
- A solid the model knows face by face in closed form is assembled by
  `Kernel::exact_body` (`core/model-base/src/exact_body.rs`,
  `geometry/src/exact_body.cpp`; mitcad#6787): vertices, edges with their
  curves on each face, surfaces and names are given, nothing is sewn, fitted
  or intersected, and an edge off its faces, an open shell or a solid OCCT's
  checker refuses is an error. A board sheet folded along a curved line is
  made so ([docs/sheet-metal.md](sheet-metal.md#fold-along-a-curved-line-mitcad6787)).

## Topological naming

References to faces and edges are names derived from how faces came to
be; edges and vertices are named by their faces. Face names travel through
OCCT's history (`Modified`/`Generated`), and edge names are rebuilt from
neighbouring faces, so a reference survives a rebuild with new dimensions.
Grammar: `core/model-base/src/topo.rs`. C++ treats names as strings, carries
them through operations and derives edge names.

**Face name:** `<feature uid>:<role>[(<key>)]`, e.g. `F3:side(c1[c4,c2])`.

| Feature | Roles |
|---|---|
| Extrude, revolve, sweep, loft | `side(<segment>)`, `start(<region>)`, `end(<region>)`; a parallel sweep turning back `turn(<region>)` |
| Thin extrude | `outer(<segment>)`, `inner(<segment>)`, `mid(<region>)`; along curves (mitcad#463) `outer(<curve>)`, `inner(<curve>)`, `tip0(<curve>)`, `tip1(<curve>)`, caps `start(r{<curves>})`, `end(r{<curves>})` |
| Extrude of a body face (mitcad#535) | `side(<edge of the face>)`, `start(<face>)`, `end(<face>)` |
| Fillet, chamfer | `fillet(<edge>)`, `chamfer(<edge>)`, `corner(<vertex>)`; a chamfer's vertex form (mitcad#3943) `vertex(<vertex>)` |
| Hole | `hole<i>.wall`, `.tip`, `.cbore_wall`, `.cbore_floor`, `.csink`, `.top`; thread `thread(<face>)` |
| Shell | `offset(<face>)`, `offset_cap(<removed face>)` |
| Replace face, split | `replace(<face>)`, `split`, `split(<tool face>)` |
| Pattern, mirror, copy | `inst<i>(<original face name>)`; a pattern of a pattern nests: `F6:inst1(F5:inst2(F4:side(c1)))`; a fillet or chamfer among the objects, repeated on the copies' edges (mitcad#105): `fillet(<copy's edge>)`, `chamfer(…)`, `corner(…)` |
| Pipe, coil | `side<i>`, `inner<i>`, `start`, `end` |
| Sweep, pipe turned about the axis of its one arc (mitcad#7053) | beside `start` and `end`: `was_start(<region>)#k`, `was_end(<region>)#k` (a pipe's without a key), the numbers both ends had under one name; read only, never a face's first name; where the path runs on beyond the arc, `was_start(<region>)#k` or `was_end(<region>)#k` alone names the arc's cap at the joint |
| Primitives, bounding solid | `top`, `bottom`, `side<i>` |
| Wing (mitcad#7196) | `upper`, `lower`, `trailing_edge`, `root`, `tip`; other panels' `upper(p2)`, the mirrored half's `upper(m)`, `upper(p2,m)`; a wingtip's `wingtip_…` ([wings.md](wings.md)) |
| Imported body | `import(<i>)` |
| Boundary fill | none of its own: a cell's faces keep the names of the tool faces they are pieces of |
| Fill cavity | `fill(<cap face>)` (`fill` for a plane cap) on the filled top; the box's `fill_side(<k>)` and `fill_bottom` only on the empty spaces it chooses from |
| Cell grid | an extrusion's: `side(c<n>[…])` with `n = 2^30 + side + 128 (2048 I + J)` from the cell's lattice index (mitcad#2238), `end(r{…})`; trimmed cells' cut faces the field prism's `side(<segment>)` |

- **Segment:** the part of a sketch curve in a profile,
  `<curve>[<start>,<end>]`, bounded by the curves it ends on in the
  curve's direction: `c3[c2,c4]`. Several curves at one point: `c2+c5`;
  free end: `-`; whole circle: `c5`. In a profile of curves assembled
  from several sketches (`profile_curves`, mitcad#3212,
  `core/model/src/features/curve_loop.rs`) the first entry's sketch's
  curves are `c<n>`, another sketch's `s<sketch>.c<n>`: `s3.c4[c5,s3.c5]`.
- **Region:** sorted set of the outer loop's segments,
  `r{c1[c4,c2],c2[c1,c3],…}`. A key that no longer exists is traced on
  the current curves (`sketch::regions::Layout`, mitcad#407): its segments
  as stretches of their curves between the same neighbours; when they close
  a loop, the regions inside it are its pieces (a region an edit split stays
  selected whole), less a hole the edit took across the outline (an area
  the other curves bound alone, holding no corner of the loop and lying
  mostly inside it, mitcad#1740); else the region with the most curves in
  common. The main
  piece keeps the old key, and the feature warns.
- **Renamed faces** (mitcad#272, `core/model/src/features/renamed.rs`):
  a sketch edit that gives a segment another neighbour renames its side
  face. A face reference that finds no face takes the face of the same
  feature and role whose key has the most curves in common (a side face:
  the same own curve, then the most end curves in place; names in keys
  alike), only when that face is unique: a tie fails with the candidates.
  An edge finds its two faces so and takes the edges between them (one
  with `#k`, all without); a vertex its faces. A tie of edges is settled
  by geometry for a joint origin (`joints::origin_frame`,
  `renamed::find_edge_on_one_circle`, mitcad#4490): arcs of one circle
  give it one centre and axis, and the first is taken, without a warning
  (mitcad#4547). A feature's edge reference (`EvalContext::edge_on`)
  keeps the middle of the edge its name last found
  (`recompute::Cache::edge_places`, saved in the design file as
  `edge_places`, mitcad#4547) and settles a later tie by the candidate
  nearest to it (`renamed::find_edge_near`); equally near stays a tie.
  The reference keeps its
  stored name and the feature warns (`… found as … after a change in
  Sketch1`). The finder tells the warning why the name was lost
  (`renamed::Cause`, mitcad#7261): a sketch is named only where a sketch
  key changed. A piece of a face that is whole again (`whole_again`)
  warns `… after an earlier change joined its pieces` (also for a vertex on
  such a piece, where the whole face has one vertex with the vertex's other
  faces, `vertex_again`, mitcad#8151; else the vertex the name meant before
  the join merged faces of its bodies, below), an edge on a piece
  numbered otherwise (`piece_edge`) `… after an earlier change renumbered
  the pieces of its face`: which earlier change it was is not known there.
  A tie reads `… is ambiguous after a sketch change: …` where no candidate
  has the reference's sketch keys (`sketch_key_changed`), else `… after an
  earlier change: …`. `notice::found_after` is the one reader of the
  reasons, for the notices (`merge_found_again`) and Auto Fix; what a tie
  says before its reason is `notice::AMBIGUOUS_AFTER`, which Auto Fix and
  `needs_edge_place` (the places of tied edges to save) look for. Every feature that resolves a face, edge or vertex on a body
  goes through this one resolver; face appearances use the same likeness
  but take every tied face. A command on the look of a renamed face acts on
  the entry the face shows, by the name it was assigned by or the one it has
  now; an entry that several faces share is taken from the given one only
  (`core/model/src/document/face_look_entries.rs`, mitcad#7455).
  An edge found by none of these still fails; its error lists at most five existing edges that share one of its found
  faces, best first, as suggestions that nothing takes (mitcad#1187,
  `with_edge_suggestions`).
- **Names before a join's merge** (mitcad#8151, W-663, W-768). A join, and the
  union of a pattern's copies, makes one face of the faces of its bodies that
  lie in one surface, and one edge of their edges along it. A design saved while
  the kernel could not, or whose bodies only touch since, names a face, an edge
  or a corner by pieces that are none now, and today's names can fit two
  places. So the shape keeps what the faces, edges and vertices at the merged
  faces were called in the solids that the merge began from
  (`Shape::former_names`, a layer for each such merge, the oldest first;
  `geometry/src/former_names.cpp`; made by `FaceNamer::keep_former_names` and
  `united_shapes`, stored with the shape). Each is known with the place that
  holds it now, and with which part of that place it is where the merge made one
  of several. Later operations carry the layers on (`take_former_names`): a
  place that is still there between the same faces keeps its former name, one
  that the operation changed loses it. A body moved keeps them; a copy whose
  faces get new names does not.
  `core/model/src/features/renamed.rs` (rule 7 there) asks them for a name that
  finds nothing, for an edge name without `#k` that finds several edges, and for
  a vertex as above. The place is what the name meant alone in the newest layer
  that knows it; none where it meant several there, and none where it is gone:
  - The same edge, face or vertex as then is taken, with the warning that an
    earlier change joined the pieces.
  - An edge that is only a part of a longer edge now, or a face of a larger
    face, is taken where a feature lists every part (without a warning:
    `listed_parts`), where a fillet or chamfer takes the edge's tangent chain,
    and where the reference reads only the surface, plane, line or circle (a
    sketch plane, an extent to a face, an axis, a joint origin's circle).
  - Any other such reference stays lost, as the whole would take more than was
    meant (mitcad#1794); the error says which one to pick again (`Lost::Part`).

  A piece of a vertex's name that was none before the merge either is read as
  the whole face there; the other faces keep their numbers, which tell the
  corners apart. What today's names find by themselves is never compared with
  what they meant before: a numbered name that finds another piece now is not
  told from a new name. Bodies so far apart that a join leaves features of them
  out (`FarFeatures`) keep no former names.
- A face may carry several names. When a boolean splits a face, pieces get
  `#k` in geometric order; a reference without `#k` means all pieces.
  The order (`piece_order`, `geometry/src/util.hpp`) compares the pieces'
  centres of mass in X, Y and Z, then the lower corners of their boxes,
  their areas and the upper corners, each only where two pieces differ by
  more than 1e-4 mm: pieces within that of each other in one component
  are ordered by the next. So pieces lying symmetrically (alike in X,
  apart in Y) are not numbered by the nanometres of noise an upstream
  change leaves in X (mitcad#895: a chamfer lost its edge when a frame's
  two start pieces swapped `#0` and `#1`). Pieces whose deciding
  components differ by more than 1e-4 mm keep the order of the rounded
  centres used before, so existing designs keep their numbers. A
  reference that matches several faces lists them in this order too.
  An upstream change that moves the pieces may still number them
  otherwise: an edge name between a piece and another face, both on the
  body but meeting nowhere, finds the edge between another piece of the
  same split (another last `#k`) and that face where exactly one such edge
  exists, and the feature warns that an earlier change renumbered the
  pieces of its face (mitcad#3768: a hole's wall the spring wall of a knob cut into, on a
  larger shaft; mitcad#3771: a face made wider around the island left
  inside a letter cut into it; `piece_edge`,
  `core/model/src/features/renamed.rs`). A piece no longer on the body
  keeps its edges lost (mitcad#1794). Where the split itself is made no
  more, so that the pieces are one face again (the name without the last
  piece number; no face is a piece of it), the edges a feature lists
  between two or more of those pieces and one other face are that face's
  edge with the other face, where it is one edge, found without a warning
  as the list still means all of it (mitcad#5129: port patch 5107 makes
  whole an edge on which OCCT left a vertex at a rounding's end, and an
  end face that was in two pieces there is one face again; a rounding of
  both pieces' edges with a side rounds that face's one edge;
  `joined_piece_edges`). A single piece's edge stays lost as above, but
  in a fillet's or chamfer's set with Tangent Chain on (mitcad#7604): the
  chain of any piece of an edge holds the whole edge, so the set dresses
  the whole face's edge and warns that an earlier change joined the pieces
  (`chained_edges_on`). So a design saved with a rounding on piece `#0` of
  a slot's ceiling keeps it where an earlier rounding no longer leaves the
  spur that had split the ceiling.
  A face a fillet or chamfer consumes, where the blend runs along the
  face's far edge (a face as wide as the blend or narrower, mitcad#121),
  gives its names to the blend's face, so its edges keep their names.
  The face a Full Round rounds away (mitcad#2279) gives its names to the
  rounding's faces (`fillet(<edge>)` of the round's edges), so that what
  referred to it finds the rounding; its radius is worked out on the
  body on every build (`geometry/src/full_round.hpp`). A picked face's
  edges (Topology) and the radii of a taper along it are worked out on
  every build too, before anything is rounded
  (`geometry/src/face_sets.hpp`, mitcad#8064).
- The wall of a hole an ordinary feature cuts into a sheet has the cut's
  name (`F5:side(c1)`) until a sheet feature builds the sheet again from its
  regions, which names it by the region's curve
  (`F3:sheet_side0(F5:sheet_curve(0))`). The adapter that re-derives the
  sheet from the cut (`keep_cut_walls`, `core/model/src/sheet/rederive.rs`)
  records in the sheet's state which wall each new curve was read from
  (`SheetState::cut_walls`), and a face name that finds no face is compared
  with the body's names after both are written by the cuts' own ones
  (`core/model/src/features/cut_walls.rs`, mitcad#7447): either name finds
  the wall under the other, also in keys, without a warning. Curves alone
  would not do: with one of a cut's two holes deleted, the reference to it
  would take the other. What a body keeps by a face's name (colours,
  filament materials, print settings) and the threads read the records too
  (`FaceFinder`, `core/model/src/document/cut_wall_faces.rs`, mitcad#7450),
  a body frozen for Save Component as Design too, one whose sheet was used up
  since from the records of all sheets there were (`copied_faces`,
  `core/model/src/document/frozen_faces.rs`, mitcad#7884), and so do the
  bodies made in the saved component from such a one (`FrozenWalls` in the
  same file, mitcad#7885: a sheet and its copy have walls of the same names,
  so the frozen body that a body was made from is asked first);
  a colour, a material or a print appearance is kept by the cut's own name
  whichever it was set by, as the curves are numbered anew when a hole of
  the cut goes. What became of a wall with a thread through joins and scales
  (`BodyHistory`, `core/model/src/body_history.rs`, mitcad#7782) is told by
  the cut's own name too, from the records of all sheets there were
  (`BodyHistory::cut_walls_on`), as a join uses up the sheet it takes; a join of
  two sheets into one takes the records of both along (`joined`,
  `core/model/src/sheet/body_copy.rs`). A copy of a sheet, once built
  again, has the original's names of its faces and walls
  (`F3:sheet_side0(F5:sheet_curve(0))` for `F6:inst1(F5:side(c1))`), so names
  are read for the body they are on (`CutWalls::on`, `OwnNames::on`,
  mitcad#7797): the copy's state tells the copier's name of each wall
  (`CutWall::copy`) and the copiers (`SheetState::copiers`), and the wall is
  known by that name on the copy and in a sheet the copy was joined into. The
  original's name of a wall means the copy's on the copy itself
  (`OwnNames::meant`), as designs made before kept it. Every resolver of a
  reference takes the body with the shape (`renamed.rs`). A print appearance
  reads the face of a cosmetic thread for the body the thread was put on
  (`name_kinds`, `core/model/src/document/print_appearance.rs`, mitcad#7886).
  The threads list a
  tapped hole's on such a copy from where the hole started, taken along with
  the copy (`copied_start`). Read for no body, the names of two joined sheets
  are the target's (`named_walls`), and each record of a wall that the join
  brought names the body it was on (`CutWall::of`, mitcad#7790): by it the
  threads are listed on their own holes (`BodyHistory::brought_to`, read by
  `Document::faces_taken`), a tapped hole's from the side it started on
  (`taken_start`). The callouts read which thread or hole a picked wall has
  by either name (`core/model/src/document/threads/picked_walls.rs`), and an
  annotation's or measurement's pick by one name is measured under the other
  (`pick_named_now`, `core/model-api/src/analysis.rs`). Resolvers without the
  sheets at hand (`Resolver::sheets`, `CutWalls::NONE`: a derived part's own
  names) find the names as before.
  The curves of a cut across a bend come from several
  charts' outlines joined and cut again in the developed plane, so there the
  finished charts are compared with the cut's edges
  (`core/model/src/sheet/rederive_bend_walls.rs`, mitcad#7766): a curve is
  the one wall that runs along it, on the front and on the back where the body
  becomes the rebuilt sheet. One wall of the cut is then several of the sheet,
  one in each panel and bend, and a name of one never finds another.
  A sheet metal command stores no wall's name but its boundary (the panel and
  the curve), which a rebuild keeps: a pick on a wall that still has the
  cut's or a Join's name is told by where it runs along the panel's outline
  (`core/model/src/sheet/pick_walls.rs`, mitcad#7820), by the records where a
  rounding took its rim, and an edit asks for the name the body has for a
  stored boundary the same way.
- A sweep or pipe along one arc whose profile reaches past the arc's axis
  is turned about it (`turned`, `geometry/src/pipe_folds.cpp`). Until
  mitcad#7053 the faces at both ends got the first end's name, as pieces:
  `start(r1)#0`, `start(r1)#1`. Each end now has its own, and the faces
  keep the numbers they had as `was_start(r1)#k`
  (`with_former_end_names`). A reference by such a number that finds no
  face, also in a key, finds the face that carries it under its name now,
  before the likeness of a renamed face is tried
  (`core/model/src/features/turned_ends.rs`). It warns of nothing: the
  name stands for exactly one face, and MitCad renamed it, not a sketch
  change. The finders say whose face a change of the design renamed
  (`Again::cause`, `renamed.rs`), none for a face, edge or vertex found by
  former names alone; where a sketch edit renamed another face of the
  edge or vertex too, the warning names that face's sketch (mitcad#7258).
  A sketch edit that changes the profile's region leaves these names as they
  are while the sweep holds the old key (`FoundRegions::profiles`: the
  faces are named by it). Once the sweep takes the new one (Auto Fix, or
  the profile picked again), no number has the region of such a
  reference: the likeness of a renamed face then compares
  it with what the ends would have been called too (`FormerEnds::then`),
  also in keys, and it finds the end with its number, with the warning,
  only where one is most like it; of faces equally like it one that has the
  name now comes before one that had it (mitcad#7259).
  Where the first end is in
  several pieces itself, they are numbered from the count of the former
  numbers on, so that no former name finds another face.
  Where the path runs on beyond an arc turned so at its start or end, the
  arc's cap at the joint had the end's name too, and it shows where the
  profile's far side turns backwards. The end there keeps its number
  (`end(r1)#0`), so what a design refers to it by finds it as it is, and
  the cap at the joint has the other one, `was_end(r1)#1`
  (`with_joint_caps_numbered`).
- A modelled thread numbers its pieces (a crest, two flanks and a root a
  turn) by their place along its axis, comparing centres and areas only
  where they differ by more than 1e-4 mm, so that rounding noise, which
  differs between platforms, decides no number (mitcad#490). The numbers
  start at the pieces' count; the pieces whose number of the earlier
  order (centres of mass in X, Y, Z) held on every platform keep that name
  too, and the old names of the other pieces find no face. Each piece is
  also named by its place from the nearer end of the face,
  `low_thread(<face>)#k` or `high_thread(<face>)#k` (mitcad#1231); these
  names sort first, so the edges at the thread's ends keep their names
  when its piece count changes, and an edge saved with a number along the
  thread finds the end's edge again (`core/model/src/features/renamed.rs`).
  A flat ring at the thread's end that lies on the body's end face is one
  face with it after a join and in the thread itself (mitcad#3554,
  mitcad#4599), and that face keeps the body face's names alone. A plane
  named by the ring (`high_thread(<face>)#0`, only a flat end is planar) is
  found as the plane face square to the thread's axis that the pieces of
  that end meet, where there is one, and the feature warns that it found it
  under another name (mitcad#7056, `core/model/src/features/thread_ends.rs`).
- **A coil's whole faces** (mitcad#7056). A coil of a square or triangular
  section has its sides in pieces of a third of a turn (`F2:side0#4`,
  mitcad#4461); before, each was one face, and in a design saved then
  `F2:side0#1` is the second piece that a later cut left. So a coil has the
  choice `whole_names`: false on every coil added now, true on one of a
  design saved without it. True gives each piece a second name with the old
  meaning, `F2:side0_whole` (`geometry/src/coil_names.hpp`), which goes
  along through the later operations, also into the names of faces made on
  it (`F3:chamfer(E{F2:side0_whole|F2:side2_whole})`), and is numbered as
  the whole face was: pieces that touch count as one, and a face in one
  piece has no number (`WholeFaces`; pieces of a chamfer or a fillet only
  across an edge that the thirds alone made, `made_by_the_thirds`). It
  sorts after the piece's own names, so new edges and references are named
  as before.
  What the names in such a design mean is settled once, when it is opened
  (`core/model/src/file/coil_names.rs`), by the program that saved it last
  (`statistics.last_saved_with`), as the next save writes its own:
  - before 0.89.0, the first release with the pieces: every numbered name of
    the coil's sides in the file, of references, appearances and the rest,
    is written as the whole face's, `F2:side0_whole#1`;
  - else (0.89.0 or later, whose designs can hold names and copied features
    of both times; no statistics, as `mitcad-cli` writes none; a development
    build, which all call themselves 0.48.0, from the day the pieces came
    on; or an older stamp in a file with a field that only later programs
    write): the names stay and mean what they find, and those with a number
    are listed on the coil with the feature that holds them (`unsure_names`;
    the coil itself for what no feature holds).

  Names of another design's geometry (a sketch's `assembly_projections`, the
  sources of a base feature, a derived part's faces) are left as they are.
  A limit: a design stamped before 0.89.0 and saved again by `mitcad-cli`
  0.89.0 or later keeps the old stamp. Where no later field tells, a name
  that this program picked is read as a whole face's, and can become another
  face without a warning: on a square coil with a notch, `side3#0` was the
  face of 1198 mm² on one side of the notch, and `side3_whole#0` is the one
  of 595 mm² on the other.

  The listed names are read both ways, and a warning says only where they
  find different faces, or where an edge's number can have changed
  (`core/model/src/features/coil_sides.rs`): a feature's on the bodies it
  read, after it is evaluated (`tell_unsure`); a joint's, a constraint set's
  or a motion link's on the bodies it names, when it is applied
  (`unsure_joined`); what no feature holds on the bodies at the marker, and
  the coil warns (`tell_elsewhere`). Auto Fix takes the names off the list
  and so keeps what they find; a name picked instead is not on it. A name
  that finds nothing as it is stored but a whole face when read so is used
  as that, with the warning of a renamed reference, which Auto Fix writes
  into the feature.
  A pattern's or a mirror's copies of a coil added now share their moved
  B-spline surfaces (`SharedSurfaces`, `geometry/src/transform.cpp`), so
  that the merge after a boolean makes their faces whole as it does the
  original's (OCCT's copy gives each face a surface of its own); the copies
  of a coil with `whole_names` stay in the pieces their references may name.
- **An older design's extrusions up to an object** (mitcad#7491). Which way
  a one-sided one goes was decided with its offset counted in until 0.97,
  and by the object alone since (mitcad#6978). Opening a design settles it
  once, as a coil's names (`core/model/src/file/extrude_directions.rs`): one
  stamped before 0.97 marks its extrusions (`direction_by_offset`); one of an
  unknown time marks those that a sketch placed on their end shows to have
  ended the older way. The mark goes to the kernel
  (`ExtrudeFeatureSpec::direction_by_offset`, and
  `FaceExtrudeSpec::direction_by_offset` of a body face's own sweep, which
  never turned before 0.97 and with it does not, mitcad#7495; a sketch on
  that one's end tells nothing), stays through edits, and is
  saved as the list `directions_by_offset` at the file's top level. A design
  with an extrusion the offset had a say in is saved with the list also when
  it is empty, so that a new one is not taken for an old one. A limit: the
  text of a library part's design that a design kept before 0.97 has neither
  stamp nor list, so its extrusions are of an unknown time.
- **An older design's whole face named by a piece** (W-847). Where OCCT's
  merge after a join leaves faces on one plane apart, or breaks the result
  and is undone, the pieces get their numbers, and `join_same_surfaces` then
  makes them one face that keeps all their names: a whole face called
  `F2:side(c1)#0` and `#1`, after a second such join `#0#0`, `#0#1`, …. A pick
  stores the first of them. (In the reported design two Extrude joins in a row
  each make the face of the pieces `#0` and `#1`, and the pick after them has
  `#0#0`.) Where OCCT's merge makes the face today it has no
  number, and an extrusion of it (`profile_face`) was lost as a part's (above).
  Opening a design without the list `whole_profile_faces` marks its extrusions
  whose face is named with zeros only, as the first name is, and was whole by
  the programs that had the design (`ExtrudeDef::whole_profile_face`,
  `core/model/src/file/whole_profile_faces.rs`, W-1010): a program that did not
  join the pieces left `#0` a face of its own, and an extrusion of it must not
  raise the whole one. By the statistics (`DesignStatistics::only_since`),
  - made since 2026-12-12 and last saved by 0.89 or later: every join and union
    made one face of them, and all such extrusions are marked;
  - made since 2026-11-30 and last saved by 0.78 or later: the joins of
    features did (mitcad#1261), the union of a Combine, a pattern or a mirror
    not yet in all of them (mitcad#3825). Marked where only features that do not
    use the union on the body are between the one that made the face and the
    extrusion (`joins_as_a_feature`);
  - any other, or no statistics (`mitcad-cli` writes none): none is marked. The
    extrusion is in error and says to pick the face again.

  A marked name that finds nothing is the whole face where the kernel knows that
  a join made that face of pieces (`whole_since_join`, `renamed.rs`), with the
  warning that an earlier change joined the pieces; Auto Fix writes the whole
  face's name. The mark stays through edits that keep the face and is saved as
  that list, an empty one too where a face is named so. Limits: no file tells
  that the older program gave the join of the faces up (its result would not
  have been valid) or that the extrusion was in error when it was saved, so a
  real piece `#0` can be marked in these two cases, and takes the larger face,
  with the warning, once a join makes it a part of one; a Revolve's or a Sweep's
  profile face named so stays lost, with the message to pick it again.
- **An older design's sweeps round closed paths** (mitcad#7741). A path that
  closes at the profile ends on the other side of the profile's plane than it
  starts, by a rounding. Until 0.97 the crossing there was missed and the
  swept part started at the next one: the path was cut half way round, and
  each side was two faces. Since mitcad#6896 a side is one face; the solid is
  the same, but the pieces a later cut or join leaves have other numbers.
  Opening a design stamped before 0.97 marks its solid sweeps
  (`SweepDef::older_start`, `core/model/src/file/sweep_starts.rs`), and the
  geometry cuts their paths where they were cut (`older_range`,
  `geometry/src/path_sweep.cpp`). The mark stays through edits and is saved
  as the list `sweeps_with_older_start` at the file's top level, an empty one
  too where the design has solid sweeps. A limit: a design made before 0.97
  and saved since by 0.97 or 0.98 is not told from theirs, and has one face
  to a side.
- **Edge:** `E{<face A>|<face B>}` (sorted), `#k` when the same faces meet
  more than once; a seam has the same face twice. **Vertex:** the set of
  faces meeting at it, `#k` likewise. Sorting is byte-wise in both
  languages. The `#k` of edges and vertices follow the same tie-tolerant
  order as a face's pieces (`edge_order`, `vertex_order`,
  `geometry/src/util.hpp`, mitcad#896): an edge by the point in its middle
  in X, Y and Z, then its centre of mass, its length and its box; a vertex
  by its point. Each component tells two apart only where they differ by
  more than 1e-4 mm, so two symmetric edges between the same two faces
  (alike in X, apart in Z) are not numbered by nanometres of noise in X;
  where the deciding components differ by more, the order is the earlier
  one of the rounded keys, so existing references keep their edges and
  vertices. A reference without `#k` lists them in this order.
- Splitting a body: the first time, the first piece in geometric order
  keeps the body id and the others get ids of the splitting feature. The
  feature remembers each piece's volume (a sheet's area, mitcad#8127) and
  centre of mass (saved with it
  as `split_pieces`), and later evaluations give the ids by matching the
  pieces with the remembered ones, so an upstream edit that reorders or
  changes the pieces keeps later features on the same pieces; a body that
  becomes another piece warns where it is named, and a piece no longer
  made is passed by (remove body) or fails its readers, its id given to no
  other piece (mitcad#408, `core/model/src/features/pieces.rs`). A split by
  a single plane (Split Body's) also matches by side: a piece alone on its
  side continues the remembered piece made on that side whatever its
  volume did, unless it matches an older id gone on that side
  (mitcad#3846, `piece_ids_by_sides`). The memory
  is a cache read of the feature (`Read::Pieces`) that fits both the memory
  evaluated with and the one left, so taking it into the document costs no
  second evaluation. The result's version tells the one left only, so a
  design opened again has the versions it was saved with (mitcad#7382).
- Imports resolve the source file's references geometrically against the
  replayed body and store MitCad names.

## Sketch and solver

A sketch definition (`SketchDef`, `core/sketch/src/def.rs`; the sketch code
is the crate `core/sketch`, mitcad#780) is stored; its evaluation
(`core/model/src/features/sketch.rs`) is not.

- **Plane:** origin plane, construction plane or planar face, with an
  optional frame relative to it (imports keep the source's exact frame),
  and an optional placement after that frame: an offset along the
  normal, a move, a rotation and a flip, each value a parameter of the
  sketch (`sketch/placement.rs`; Redefine Sketch Plane moves a sketch to
  another plane and places it there, `sketch.redefine_plane`,
  mitcad#787). An optional origin chosen on the plane before both (a
  planar face's centre, a vertex, an edge's centre or a construction
  point, found again at every evaluation; `sketch/origin.rs`,
  mitcad#3204) moves the plane's frame there first.
  Or a cylindrical or conical face in its developed coordinates
  (`SketchPlane::Developed`, mitcad#1768): the arc length around a
  cylinder and the distance along its axis, a cone's development. The
  development (`core/model-base/src/developed.rs`) is worked out from the
  face at every evaluation (`features/developed.rs`) and kept in
  `SketchOutput::developed`; the sketch itself is solved and cut into
  regions on a *carrier plane* parallel to the axis (`SketchOutput::frame`),
  and every way onto the face is the emboss wrap's map of that plane: the
  kernel's wrap of profiles (Extrude, Emboss), the sketch's curves as curves
  on the face (paths, projections into other sketches: lines, circles and
  helices exactly, other curves as fitted B-splines), Split Face's bands
  (`Kernel::wrapped_curves`), and back, edges projected into the sketch as
  their developments and the `sketch_surface` query's rays and points.
  Features that take profiles or curves in their plane refuse such a
  sketch.
- **Entities:** point, line, circle, arc (centre/start/end, CCW), ellipse,
  elliptical arc, spline (fit or control points, degree, weights, knots; a
  fit point spline may be closed: periodic, C2 through its first point,
  mitcad#783; its fit points may have tangents of their own, Bezier-style
  handles: `dC/ds` in the chord length, solved as a doubled knot (C1) at
  an inner point and in place of the natural end condition at an end,
  mitcad#2627, `mitcad_sketch::spline_tangents`), text, projections (optionally linked). Flags `construction` and `fixed`.
  Points are entities and curves refer to them, so a shared point is a
  real connection. An equation curve (mitcad#2237, `mitcad_sketch::equation`)
  is a fit point spline whose formulas of the design's parameters the
  sketch keeps beside it (`SketchDef::equations`): its points are fixed,
  and every solve (the evaluation's, each edit's) places them again from
  the formulas with the parameter values, reading those parameters, so
  the recompute follows a changed one; a renamed parameter is renamed in
  the formulas (`document/equation_curves.rs`), and so is a renamed table
  or column (`document/table_readers.rs`); a parameter they use is not
  deleted (`document/parameter_readers.rs`). After a parameter changed
  without a sketch edit, the stored points are the last edit's:
  `Document::followed_sketch` gives the definition as the evaluation drew
  it (`SketchOutput::retrimmed`, as for airfoils and offsets made again),
  and copies, links and edits start from that (mitcad#6210). A copy of the
  feature into another design brings the parameters and tables that the
  formulas name (`DocState::copy_parameters`), and the copy's formulas take
  the names these have there (`CopiedParameters::equation_curves`,
  mitcad#6905) and keep the default units they were written in
  (`EquationCurve::expression_units`, as a copied parameter's expression
  context, mitcad#6908). Its variable is a plain
  number, or a length or an angle (`variable_unit`, mitcad#2264).
- **Airfoil sections** (mitcad#6183, `mitcad_sketch::airfoil`): the
  definition, the parameters, the presets and the curves that the sketch's
  airfoil and the wing share, without the kernel or sketch entities:
  [airfoils.md](airfoils.md). A profile is generated or a coordinate file's
  section kept in the design (mitcad#6186). Its ratios are entered and shown as
  percentages (`mitcad_model_base::ratio`): a value slot whose name ends in
  `_ratio` is unitless and takes `12 %` as `0.12`.
- **Wing** (mitcad#6185, `core/model/src/features/wing.rs`): a solid panel
  from a root and a tip airfoil, placed and operated through the
  primitives' code (`primitive::Common`), its solid the kernel's loft
  through parallel sections matched at the leading and the trailing edge.
  How many sections it takes is worked out from the loft's own
  interpolation against the shared airfoil tolerance, and the solid is
  checked by its faces and volume
  ([solid-features.md](../core/model-api/src/reference/solid-features.md#implementation-of-the-wing)).
- **Propeller** (mitcad#7254, `core/model/src/features/propeller.rs` with
  `propeller/`): a hub and equal blades from sections at stations along the
  radius. The blade is worked out in Rust (`propeller/blade.rs`: chord, twist
  and shape by the radius, the tip, the end of the blade from the swept
  diameter, the clearance between blades) as a net of control points, which
  the kernel's `patch_body` makes a solid of; hub, joining, blend and bore are
  the kernel's own operations. Slots are named after the stations' ids
  (`stations[s4].chord`), so that a station put in or taken out leaves the
  others' parameters as they are
  ([solid-features.md](../core/model-api/src/reference/solid-features.md#implementation-of-the-propeller)).
- **Fan** (mitcad#8138, `core/model/src/features/fan.rs` with `fan/`): an
  axial fan in its frame, a ducted fan or a blower, as up to three bodies. The
  blades of the first two and a duct's stator are the propeller's code; the
  wheel, the frame, the duct and the spiral are prisms, revolutions and
  Booleans with named faces. Every value is held against the others before the
  kernel makes anything (`Plan`), and the values a type and a size begin with
  are the model's too (`fan/start.rs`, the query `fan_start`), so that the
  panel and an agent begin with the same fan
  ([solid-features.md](../core/model-api/src/reference/solid-features.md#implementation-of-the-fan)).
- **Convert to Curve end conditions** (mitcad#4301): the panel runs the
  path in the first picked piece's direction, as Measure does, and sends
  each explicit Start or End condition with its original point ID. The
  model handles the spline fit and path direction. An omitted condition
  leaves the model to infer Position or Tangent at that point.
- **Simplify Spline** (mitcad#5550, `mitcad_sketch::simplify_spline`):
  a spline's points removed one at a time by Remove Point's own operation
  while the result stays within a tolerance of the spline as it was,
  measured both ways by sampling. The trials of a fit point spline use the
  solve's own interpolation without a solve
  (`mitcad_solver::fitted_spline_2d`); the sketch is solved after each
  removal and once more at the end. `sketch.simplify_spline` works it out
  on a copy first (`Document::check_sketch_edit`), so a spline with
  nothing to remove leaves no undo step.
- **Ellipse axes** (mitcad#3684): the sketch's major and minor dimensions
  follow its first and second axes, respectively. If the second radius
  grows past the first, `Curve2::piece` and `whole` turn the axes a quarter
  for profiles, sheet curves and DXF. Arc parameters turn back a quarter,
  preserving the ends and the sweep. The view orders the axes when it
  builds its OCCT edge, so the sketch query can retain the dimensions'
  axis order for editing and display.
- **Ellipse rim drag** (mitcad#3899): sketch mode sends a single drag of
  an ellipse's or elliptical arc's rim as `sketch.drag` with the grabbed
  point (`from`) and the pointer (`to`); `SketchEdit::drag_ellipse_rim`
  first pulls the curve's points by the offset, as any curve's, then,
  where the centre or major point is held, solves again in the same
  command with a minor radius goal (`DragGoal::Radius`, which the solver
  takes for an ellipse's minor radius and holds an elliptical arc's end
  parameters with) and the major point along its axis, so the grabbed
  ellipse parameter follows the pointer. When the first pull left the
  ellipse itself in place it is dropped, so an arc's ends do not slide.
- **Constraints:** coincident, horizontal, vertical, parallel,
  perpendicular, tangent, equal, fix, midpoint, concentric, collinear,
  symmetric, smooth; a tangent or smooth may name the point (an end of the
  curves) it applies at (mitcad#783). **Dimensions:** distance (aligned, horizontal,
  vertical), length, angle, radius, diameter, arc length. A driving
  dimension is bound to a parameter (`d<n>`); a driven one only measures,
  into a read-only reference parameter that features after the sketch
  can use (mitcad#231), and the sketch's own driving dimensions that
  cannot move what it measures: the sketch then solves in stages, the
  users of unknown references left out until those are measured, and a
  dependency cycle (by constraint connectivity through entities not
  already fully constrained without the users) is refused
  (mitcad#1116, `mitcad_sketch::driven`). A pattern's spacings and angle
  may use them too, as users of their own (mitcad#2057): a held pattern is
  taken out of the stage's definition, its copies free, and what it can
  move is its copies (its own binding joins no originals for that). A definition may name a user parameter as a
  driven dimension's reference, which the sketch then takes over: the
  importers map a source file's parameter of a driven dimension so
  (mitcad#250). A constraint or dimension can be **inactive**: kept and
  shown, left out of the solve until it is activated; the importers make
  those the source file's own geometry does not meet inactive instead of
  dropping the sketch's constraints (mitcad#721).
- **Stored positions** are the last solution and the next solve's start,
  so the same definition always gives the same geometry.
- **Implied constraints:** a new constraint the others imply in full (it
  raises the redundant count and takes no degree of freedom away) is
  refused; one they imply only in part replaces the older geometric
  constraints it makes redundant (never a dimension, a fixed entity or a
  constraint on projected geometry), in one undo step (mitcad#287,
  `SketchEdit::drop_implied`), else it is kept with its redundant part
  listed (mitcad#1774, `SketchEdit::require_needed`, `edit::Freedom`).
- **Line distances between lines that are not parallel** are listed in
  the status (`not_parallel`) and warned about (mitcad#1774).
- **Conflicts in words** (mitcad#1566, `sketch/conflict.rs`): a conflict
  is told by constraint types, the entities they are on and dimension
  values, never by ids; fixed geometry summarised. An edit refused for a
  conflict names the user's constraints and dimensions that block it
  (`SketchEdit::refusal`: each left out in turn, those that let the sketch
  solve with the least movement) and lists their ids on a last line
  (`[conflicts: k5]`) that the application takes off and paints.

A sketch on a planar face keeps the frame it had when it was placed
(`SketchPlane::Face`'s `placed`, mitcad#2409): the edit that places it
stores the frame its recompute found (`frame_to_keep`, in
`Document::apply`'s step), and every later evaluation carries that frame
onto the face as it is (`DatumPlane::carry`: turned about the line where
the old and new planes meet, moved along the normal for a parallel one),
so a face an earlier edit tilts takes the sketch with it. A face plane
without one (a design saved before) keeps the default face frame. A 3D
sketch's face support keeps its frame the same way (mitcad#2465).

Evaluation: resolve the frame; compute projections (linked ones follow
their sources by topological name); solve from the stored positions;
report DOF, fully constrained entities, conflicting and redundant
constraints (a conflict is an error, the last geometry is still shown);
cut profile regions from the planar arrangement of non-construction
curves (half-edge structure, leftmost turn; islands are separate regions;
overlapping pieces and curves on each other, such as a circle drawn twice,
count once, as the curve with the lower id; of two lines turned apart, as
the one that goes on past the piece, mitcad#6087). The search stays near linear in the curves, as an inserted
drawing of tens of thousands of polyline segments needs (mitcad#4885):
the pairs of curves to intersect are those whose bounds come near each
other, found by a sweep along x; dangling pieces go from the free ends
inwards, each once; a bridge's twin half-edge and a cycle's repeated
vertex are looked up, not searched along the cycle. The arrangement's
tolerance follows its extent; curves more than a kilometre apart are
therefore arranged in groups whose bounds lie apart, each group with its
own tolerance (`far_apart`, `regions.rs`, mitcad#6194): a text thousands
of kilometres from an outline does not swallow the outline. A region key's
segments are shared between copies, so the cap faces' and edges' names
of an extrusion of a long outline do not copy them. Where two curves meet nearly parallel and the pair has no
closed form (an ellipse with a circle, a line or a spline), the
intersection finds the point where their tangents are parallel
(`intersect.rs`, `near_contact`, mitcad#3744): within the arrangement's
tolerance of each other there they touch, one vertex at that point with
both curves leaving it in the same direction, so that the pieces about it
sort by curvature; farther apart, the crossings on both sides of it are
each refined, so two shallow crossings on one pair of sampled pieces are
two vertices.

For a sketch on a planar body face, evaluation additionally obtains the
face's named boundary curves (`Kernel::face_boundary`) and projects them
into the current sketch frame, including the plane's occurrence link.
These transient curves never enter `SketchDef`, its entities or its solve.
The same arrangement splits the face by the sketch's non-construction
curves; adjacency and boundary-crossing parity retain the face's material
(excluding holes) and the sketch's own closed regions outside it.
Coincident pieces keep both face-boundary and stored-sketch provenance;
their identity stays that of the stored curve, so a closed sketch region
sharing an edge with the face also survives removing that face support.
`CurveId::FaceEdge` holds a `FaceBoundaryRef`: a normal topological edge
(`Named`, spelled `b{E{…}}`) or an eligible one-sided profile boundary
(`Profile`, spelled `b{O{<source face>|<source segment>}}`). The latter
uses the actual `ProfileFace::edges` construction mapping when a planar
Patch is made, not a geometric match, transient edge index or fabricated
adjacent face. A profile Patch's references come from one sketch, so its
creating face and source segment together identify that sketch namespace.
Geometry stores this provenance separately from ordinary two-face edge
names, carries it through explicit OCCT history and transformations, and
persists it with cached shape metadata. Ordinary edge/face selection
grammars and existing `b{E{…}}` keys remain unchanged. Face edges in hole loops also
belong to a face-bounded region's key, so removing the supporting face
cannot accidentally select the sketch's whole former outer region.
The other way round, a key without face edges that the face's edges now
cut (saved before they bounded profiles, or a face that changed under the
sketch) is found among the regions of the sketch's own curves alone
(`SketchOutput::own`, computed on first use): it keeps its whole region,
not the face-bounded piece most like it (mitcad#1182).
Since mitcad#2197 the face's edges and the outline that `sketch.create`
projected (`Projection::automatic`) are automatic boundaries that do not
split an own area, a region of the sketch's other curves alone
(`regions::own_area_regions`): the regions of all curves are found as
before (`face_bounded_regions`), and every piece that lies inside an own
area (a point deep inside it, `deep_point`, is inside the area) is
replaced by that area, keyed by the own curves; the layout's sides are
renumbered to match. The pieces replaced are kept with the output
(`OwnRegions::earlier`), so that a stored key of one still resolves to it
exactly.
When a change of the face takes its edges off the own curves a stored
piece's key names (a face shortened past a ring its long edges cut), the
key traces no outline and is found by likeness among the regions
(`Layout::best_matches`, mitcad#4410): the key's own curves on a region's
boundary, its holes included, count before the automatic boundaries
(`Layout::is_automatic`), so that the
piece is found in the own area it lay in, not in the face's leftover that
holds the same face edges and a piece of the area's rim.
A face edge inside an own area bounds no region but is still the face's:
the check that a key's face edges are still there asks the layout
(`Layout::has_curve`), not only the regions' loops, so that a face lying
wholly inside an own area still finds the area. A stored piece found
exactly that lies in a region another reference finds
(`SketchOutput::piece_within`) is left out of the feature's regions
(`found_regions`), as the regions compose odd/even; every consumer that
takes several references of one sketch together uses the same rule
(`extrude::without_pieces_within`, mitcad#4490): the sheet's Face and
Flange (`sheet_profile_regions`) and the folded sheet's cuts and
perforation outline (`cut::found_profiles_of`). A loft section is one
reference and Auto Fix rewrites keys only, so neither needs it.
Component/design copies remap the feature owners in bare profile region
keys as well as nested face, boundary and source-segment references,
rebuilding canonical edge and segment-neighbour order. Curve and glyph
ids stay local to the copied sketch, and derived-part source names keep
their original document's namespace.
Both profile queries mark these regions with `face_bounded: true`; normal
profile features, profile shapes, shading, hashing and picking use the
evaluated regions. An off-face placement or a new non-face plane leaves
out the boundary curves, and a reference requiring a lost boundary fails
as a missing profile. Boundary extraction requires a named edge or
unambiguous source-profile provenance. Missing provenance, distinct
references merged onto one edge, or a source split into ambiguous pieces
warns and retains only the sketch's own regions; no guessed piece number
is used. This does not exclude surface bodies whose boundaries have
usable references.

A profile feature's `profiles` are a set of these regions: the area they
select is the odd/even composition of the selected regions, which never
overlap, so each region once whatever the order or repetition of the list
(`extrude::selected_regions`, shared by preview and evaluation; references
that find the same region count once). Toggling a region is the
application's: a click on a selected region takes its entry out
(mitcad#199; [reference/sketch-projections.md, Profile
selections](../core/model-api/src/reference/sketch-projections.md#profile-selections)).

Solid mode's Autoselect groups come from the model's `autoselect_profiles`
query (`document/autoselect.rs`, mitcad#193). Only the final unused sketch
at the end of the timeline qualifies. Projected, drawn and hybrid groups
classify every boundary segment, including holes, by stored provenance:
`Entity::reference` covers unlinked projections too, independently of the
solver's `fixed` flag. A projected rectangle around drawn circles has a
hybrid surrounding region and separate drawn circle interiors. Region
keys come from the current evaluation, so edits and undo cannot leave
cached candidates. The application owns per-item toggles and hover
previews, and passes normal profile preselection to commands. Offering the
groups never selects anything, and commands do not read them: a profile
command's own start (Extrude's `newestOutline`, or its Manual Profile
Selection) is separate. Preferences › Sketch › Show Autoselect after
sketching (mitcad#3797, `sketch/showAutoselectAfterSketching`, on by
default) gates the panel in the window: `MainWindow` passes Solid idle
mode and the preference to `AutoselectPanel::setActive`, and
`SketchPreferenceNotifier::autoselectChanged` applies a change at once.

A sketch's outline set (mitcad#2194, `core/sketch/src/outlines.rs`;
[reference/sketch-projections.md](../core/model-api/src/reference/sketch-projections.md#the-outline-set))
is computed from the evaluated regions and their layout when a query asks
for it, not stored: the regions its own curves bound at an even nesting
depth (the holes of other such regions a point inside it lies in), or none
when the arrangement recorded a crossing (`Layout::crossings`: two of the
sketch's own curves passing through each other, their pieces alternating
about a vertex, with an area about it outside every region or in a hole).
The `profiles` and `sketch` queries carry it (`outline`, `curves_cross`,
`outline_set`); the application's Extrude and Revolve start with it, take
it for a whole sketch picked in the Browser or timeline, and Show profiles
leaves the regions outside it unfilled.

A linked projection that moved is solved as if dragged from where the
stored definition has it (`project::solve_followed`): the solver system is
built at the stored positions, where each constraint takes its orientation
choices (the side of a signed distance or tangency, an angle's quadrant),
and then moved to the followed positions to start the solve
(`SketchDef::solve_oriented`, `solve::Extra::oriented`; mitcad#1047). So
geometry constrained to the projection keeps the side it has in the stored
sketch whatever the size of the move; before, the sides came from the moved
start, and a point dimensioned 0.5 mm from a projected edge that moved
0.5 mm lay on the edge and took a side by chance. The move takes the
points, circle radii and ellipse minor radii, and an elliptical arc's end
parameters follow its moved ends (`System::seat_elliptical_arc_ends`,
mitcad#2408): a projected arc's fix holds them, and left where the arc was
built they contradicted its moved fixed ends (a section of a cone on a
face a draft turned failed with "the projected geometry contradicts
itself"). A large move is also
solved in steps (as the solver's continuation does for a dimension
change): first one per tenth of the sketch's size the farthest point
moves (`project::FollowSteps::by_size`, as up to 0.84), and finer ones,
each less than half the shortest driving aligned distance between two
points (`by_reach`, mitcad#3766), only when those turn such a distance
round or do not solve (mitcad#4248, `project::distance_turned`). A solve
whose fixed geometry is not exact ends a few millionths of a millimetre
elsewhere after other steps, and a design saved by 0.84 whose sketch on a
face followed a 5 mm move with a 0.2 mm distance in it came out so after
the 16 finer steps: a sweep of its profile joined a 0.2 mm side face into
the plane beside it, a later sketch's projection of that face no longer
followed, and nine features failed. The stored definition
keeps the positions of the last edit; the evaluation's moved entities
(`SketchOutput::moved`) are what the `sketch` query shows and what the
next edit starts from (and then stores).
Each entity of a linked projection follows the fresh curve of its kind most
like it (by points and sizes; in the kernel's order when that is as
good), so a projection of some of a face's edges, or of edges listed in
another order, follows; one that finds none, and a projection whose
source is gone, keeps its last geometry and is a warning on the sketch
(`SketchOutput::follow`, mitcad#232). Projecting leaves out curves the
same as another of the source; Clean Up Projections
(`sketch/cleanup.rs`) removes repeats across projections and lines on
another on request. The evaluation also lists, per projection that did not
follow, its stale curves (`ProjectionFollow::stale`: matching none of the
source's current curves); Clean Up Stale Projections (`sketch/stale.rs`,
mitcad#252) removes those nothing uses, trims stale lines to the regions
later features use (only when those keep their names and areas) and
unlinks the projections that still cannot follow; it never links one
again by geometry, as following would move its curves. Project Again
(`sketch/again.rs`, mitcad#1303) is the repair the user asks for: the
evaluation also keeps, per projection that did not follow, its source's
curves as they are now (`ProjectionFollow::current`), and the command
makes the projection anew from them, moving each old curve's constraints
and dimensions to the new curve of its kind that covers it once the old
outline is laid over the new one; new curves take the old ids, and what
does not map stays on the old curves, kept as construction references.
A projection that only moved or was resized follows without it: when the
nearest-first pairing would tear its arcs, the order of the lists or the
nearest once the outline's bounds are laid over the new ones is tried
(`project.rs`, `aligned_pairs`). The same when it would put an end its
lines share in two places, as for a square turned 90 degrees about its
corner: the order of the lists is then tried with each curve in its listed
direction too, and the first pairing stands when none keeps the shared
ends together (mitcad#7154). So does one whose run of arcs of one
circle the source now lists as one arc of their sweep: when the pairing
leaves anything over, that arc is split as the projection's run is, at
the same angles (`split_like`, mitcad#1325).
An edge that runs on a line or a circle within 1e-6 mm but is stored as a
B-spline (a rebuilt sheet's rims) is projected as that line, circle or arc
(mitcad#7442): `Kernel::curves_of` and its kin keep giving the stored curve,
`Kernel::recognised_curves` reads it, and `project::read_curves` picks for
each entity of a projection the form of its own kind, so that a spline an
earlier version stored follows the stored spline as before.
A whole sketch projected is one projection per curve, so evaluation
cannot know a curve added to the source later. Project Sketch Again
(`document/sketch_again.rs` and `sketch/whole_again.rs`, mitcad#4678)
compares the projections of one source sketch, through one occurrence
link, with that sketch's curves: unchanged ones stay, those that no longer
follow are made anew as Project Again makes them, curves without a
projection are projected through the same link, and projections of gone
curves are taken out as Project Again takes out old curves that map to
nothing. Another earlier sketch of the same component can take the
source's place: its curves are mapped onto the projections with Project
Again's laid-over outline (`match_projections`), one to one or not at
all, so that matched curves keep their ids. One undo step; a later
source, the sketch itself and one that uses it are refused.
A projection of one edge whose source was merged with, or split from,
edges on the same curve (mitcad#1784, `sketch/successor.rs`) follows the
edges on that carrier: for a lost source the model lists the edges
between the faces it lay between, as the shape names them now
(`features/projection_successors.rs`, through `Kernel::edges` and
`Kernel::curves_of`; no kernel method of its own), and for a name that now
finds pieces of nothing like its curve those pieces; they must lie on one
circle or one line of its curve's kind, and its used points must have one
place among them. It keeps its entities' kinds but one: an arc of what is
now one whole circle, nothing on its ends and nothing on it that needs an
arc, becomes that circle (mitcad#1794); the evaluated definition keeps the
arc's ends as loose points so that it pairs entity for entity with the
stored one, and `project::with_moved` (the sketch as it evaluated, which
queries show and edits start from) takes the kind change and leaves the
ends out. It says so as information (`ProjectionFollow::successor`), and
otherwise stays lost with the edges listed for Project Again
(`ProjectionFollow::candidates`, `sketch.project_again` with `successor`,
which the application's Project Again offers as a list, mitcad#1794). A 3D
sketch's kept projections follow the same way, and its linked reference
records take the one line or round edge between a gone edge's faces
(`spatial_sketch.rs`, `successor_edge`).
Two kinds of linked record share this machinery (mitcad#389): section
curves (`Projection::section`, `sketch.project` with `section`), where
the sketch's plane cuts a face, computed by the kernel
(`Kernel::section_curves`: each face cut by itself, B-spline pieces that
meet end to end joined into one), with the plane moved into the source
component's coordinates by the link; Intersect (mitcad#736) adds an
edge's crossing points with the plane (`Kernel::section_points`) and a
whole body's section, one section record per face its pieces lie on
(`sketch::project::section_groups`); and a projection of a chain of edges
(`Projection::chain`, made by the `.f3d` import for a curve the model
splits into pieces, a thread's helix of an edge per turn), the edges'
curves joined end to end into one B-spline in the model
(`sketch::project::join_curves`) before they are projected.

Editing operations (trim, extend, offset, mirror, patterns, project,
move/copy, fillet, chamfer, slots, polygons) are model commands producing
entities and constraints, shared by the UI and the imports.

- **Text** (`sketch/text.rs`): glyph outlines from `Kernel::font_glyphs`
  (OCCT font manager; bundled Droid Sans as fallback), laid out in Rust;
  each outline is a region curve `t<n>.g<k>.c<j>`. A glyph whose
  contours overlap (strokes drawn over each other) is first merged into
  the outline of the area the font fills by the nonzero rule
  (`sketch/text_overlap.rs`, mitcad#3465): exact cuts of its lines and
  Bézier pieces, the cut pieces with ink on one side kept and joined into
  loops. Curves that double back at a corner and cross again a hair beyond
  it, nearer than the intersection tells from a touch, are cut there too,
  the crossing found from the corner itself (mitcad#8065), and the loop
  between the two is left out where it is smaller than a font's grid can
  draw (`SPECK`); contours left whole keep their names, and a reference to a
  region of the unmerged contours (`OwnRegions::unmerged`) finds the
  merged region it lies in. A text may carry the
  outlines a file stores for it (`glyphs`, mitcad#416), laid out instead
  of the fallback font's while its font is missing and its string and
  font are unchanged. Font files and shaping (mitcad#473,
  `sketch/fonts.rs`): a text's font may come from a file the model reads
  itself (skrifa; WOFF and WOFF2 decoded by wuff), its outlines stored
  with the text. Only a file chosen in the session is read again
  (`FontFile::chosen`, not saved, mitcad#929): a path that came with a
  design needs the stored outlines, so a design file never makes the
  model read a file it names; text in a font file, and right-to-left or joined
  scripts in an installed font (its file through `Kernel::font_source`),
  is shaped by harfrust in runs of one direction (unicode-bidi), the
  C++ side giving only the installed fonts' outlines and files; every
  line is laid out in its visual order. QR codes (`sketch/code.rs`) are
  texts whose `code` turns their content into module contours.
- **SVG drawings** (`sketch/svg.rs`, mitcad#473): read with roxmltree and
  svgtypes into exact sketch geometry (lines, Bézier splines, circular or
  elliptical arcs), texts as sketch texts, the regions a drawing fills
  found by its fill rules after the insert.
- **Point files** (`sketch/point_file.rs`, `sketch/point_fit.rs`,
  mitcad#2232): x y coordinates of `.csv`, `.txt` and `.dat` files, an
  airfoil's Selig or Lednicer layout detected, into the sketch as points,
  as one Fit Point Spline through up to 30 points, or as one cubic spline
  by control points fitted by least squares (chord-length parameters
  corrected to the nearest points, knots added where the deviation is
  largest, at most 60 control points). The fit is the sketch crate's own
  Rust routine, not a kernel call: sketch curves are solved without the
  kernel, and the `Kernel` trait has no point approximation. Its cubic
  B-spline basis (`core/geom2d/src/bspline.rs`) is shared with the mesh tools'
  surface fit.
- **Patterns** (`sketch/pattern.rs`): copies are tied to originals by
  solver constraints (`Translated`, `Rotated`, `TurnedDirection`,
  `EqualSize`), so they add no DOF and keep ids when the count changes.
  A rectangular pattern's guide curve binds each copy's guided point by
  `Slid` (moved by the pitch, then along the second direction) and
  `PointOnCurve`, and its size increment binds the sized circle's copies
  by `RadiusStep` (mitcad#3525). A rectangular direction's Distance Type
  (`sketch/pattern_fit.rs`, mitcad#3957) turns its value into the step
  the bindings use: the value (Spacing), the value over the count minus
  one (Extent), or the originals' width in the placement basis plus the
  Minimum Gap (Fit to Extent), whose count the sync computes from the
  geometry and stores. The width comes from the positions before the
  solve, so an edit whose solve changes it syncs and solves again, and an
  evaluation with other parameter values remakes the definition for that
  evaluation (as an offset is retrimmed) when the count or the width
  changed.
- **Offsets** (`sketch/offset.rs`): lines, arcs and circles are offset
  exactly with constraints. Chains with ellipses or splines are derived
  after each solve as a C1 cubic B-spline within 1e-4 mm; they are not
  solver unknowns, and dragging them moves the source chain. A
  `coincident` of a point of the sketch with one of their curves or ends
  (`sketch/offset_hold.rs`, mitcad#2278) is solved as the exact offset of
  the source curve, `S(t) + d n(t)` (the solver's `PointOnOffset` and
  `PointOnOffsetCorner`, `d` a known value), in the same solve as the
  source; drawing tools given a computed point make a point of their own
  held there. A `tangent` of a circle or an arc of the sketch with one of
  their curves (mitcad#3847) is solved the same way: the circle's centre
  on the exact offset of the source by `d ± r` (the solver's
  `TangentToOffset`), the side the circle is on (against the offset as
  last stored, so a changed distance carries the circle along) and the
  contact taken where the circle is nearest the curve when the solve
  starts, the
  contact kept within the part of the source the curve shows; a round
  corner arc, a line, an ellipse or a spline tangent to such a curve is
  refused in words. For linked projections, evaluation gives Offset the joins
  inherited from shared source sketch points and body vertices (mitcad#2717).
  The projected geometry and its point ids stay as followed by each link.
  An active point-to-point `coincident` between ends of two curves that
  keep a point each (it stays a constraint at a projected, pattern, block,
  computed or doubly fixed point) joins them too
  (`offset_joins::with_coincident_joins`, mitcad#3832): evaluation adds it
  to the same aliases, so chain selection, the offset, its rebuild and
  Edit Offset see one end; an inactive one or ends that only coincide do
  not join. Where an inactive one holds the ends, the refusal says to turn
  it on instead of suggesting a Coincident
  (`SketchEdit::inactive_coincident_end`, mitcad#3873). Every chain
  refusal carries the branch point or the two ends it is about as point
  places in the sketch's component (`SketchEdit::point_place`, through the
  frame `Document::edit_sketch` gives with `SketchEdit::set_space`,
  mitcad#3907).
  Corners:
  Round (mitcad#1774, `SketchOffset::round`) puts an arc about the
  source's corner at each outer corner of an exact offset where lines or
  arcs meet at an angle (mitcad#1786), held tangent by the offset's own
  bindings.
- **Equal spacing** (`sketch/spacing.rs`, mitcad#221): one constraint on
  independent objects' anchors (points, circle and arc centres, line
  midpoints) in a stored order; the solver's `EqualSpacing` makes each
  successive interval (x, y, along a line, or a distance) equal to the
  next, and an optional `spacing` dimension (`Spacing`, on the first
  interval) drives them all. No copies, no alignment, no sizes bound.
- **Copy and paste** (`sketch/clipboard.rs`, mitcad#788): a fragment is
  plain data (entities, texts, constraints and dimensions with the
  source's ids, values with the expressions and parameter names they
  use, and the ids that stood for the origin and axes), so it goes
  between sketches and designs through the clipboard; a paste maps every
  id anew and the origin and axes to the target's own.
- **Sketch blocks** (`sketch/block.rs`, mitcad#2110): a block is a
  fragment in its own frame kept by the design (`DocState::sketch_blocks`);
  an instance in a sketch is ordinary entities with a copy of the block's
  shape, so a sketch still solves on its own: its points are bound rigidly
  to a base point and a direction line (`Distance`, `TurnedDirection`,
  `Radius` and `MinorRadius` bindings), three degrees of freedom. An edit
  of a block remakes every instance where it is
  (`core/model-commands/src/document/sketch_blocks.rs`), keeping the ids of what
  stays. An equation curve in a closed instance loses its formulas and its
  points are free (`equation::follow_formulas`, mitcad#6907). The block
  commands' edits of sketches (`DocState::edit_sketch_in`) start from the
  sketches as the last evaluation drew them (`Document::drawn_sketches`,
  `SketchOutput::drawn`, mitcad#6905).
- **Conics** (`sketch/conic.rs`, mitcad#2236): a `conic` entity of two
  ends, the shoulder point where its end tangents meet and Rho; the solver
  sees exactly its rational quadratic B-spline (control points start,
  apex, end; middle weight `rho / (1 - rho)`, fixed while solving), so
  tangents, regions, offsets, projections and the DXF export treat it as
  that spline. Rho is a number of the entity or follows a parameter
  (`SketchDef::conic_rhos`, applied before each solve); a pattern's copies
  and a mirror image (`SketchDef::conic_links`) take their original's in
  the same place (mitcad#6468). Trim, Break,
  Split and Extend replace a conic by the conic of its piece (a new
  shoulder and Rho from the blossom of the curve's homogeneous points).

The solver works on its own ids; the sketch model maps entity ids to them.

A sketch edit solves each state of the sketch once (mitcad#6627,
`mitcad_sketch::known_solve`): adding a constraint or a dimension is two
solves, the sketch before it and with it. `SketchEdit` keeps its last solve
with the definition and the parameter values it read (`KnownSolve`), and
`solved`, `require_needed` and the finish answer from it while both are the
same, compared and not told; a drag's solve is kept in the same place
(mitcad#679). `finish_with_solve` hands the solve whose solution it stored
on, `Document::edit_sketch` puts it where the recompute of the same command
sees it (`Cache::edit_solve`), and the sketch's evaluation takes it when the
definition with its source joins and the values are those it was made for,
recording the values as read. It solves anew when a linked projection moved,
when a driving dimension uses the sketch's own driven one, after a drag of a
sketch with offsets, where the solve's start would move an offset's end, and
when a linked Convert to Curve spline got other control points. The tests
count solves with `solve::solves_made`.

3D sketches (mitcad#1501, first stage mitcad#1520) get a solver system of
their own, separate from the planar one: `mitcad_solver::SpatialSystem`
(`core/solver/src/spatial.rs`) with three coordinates per point in the
sketch's local frame, lines that refer to their end point ids (shared
identity) and explicit coincidence, fix, target attachment, axis
alignment with a sense, signed axis offsets and true lengths, all as
millimetre residuals on the planar solver's iteration, drag, sparse
factorization and rank analysis. It accepts a solve at an absolute
1e-6 mm, refuses collapsed lines (`SPATIAL_MIN_SEGMENT`) and aligned
lines pointing against their sense, tells conflicts from singular rows
and non-convergence, and restores every point when a solve or drag
fails. The frame and source vertices are the caller's (a vertex becomes
a local attachment target); the spatial sketch feature, its commands and
the Qt editor are later stages, so nothing in the model uses it yet
([solver README](../core/solver/README.md#spatial-points-and-lines-3d-sketches)).
mitcad#1542 adds arcs (a free unit normal or a plane-bound frame axis),
circles, control-point and fit-point splines (the planar spline basis,
generalized to three coordinates), constant reference curves (source
edges) and their relations: point on curve with a bounded parameter,
midpoints, tangency with a validated sense, equal, radius, diameter, arc
length, normal alignment and sketch-plane membership. A converted
sketch's planar relations are compiled by the planar row compilation
(`prepare::compile_mapped`, extracted from `prepare`) onto the spatial
x and y columns through a shadow planar system.

The 3D sketch feature (`spatial_sketch`, mitcad#1521) is the solver's
user in the model. Its definition, the adapter to `SpatialSystem` and the
evaluated output are in `core/sketch/src/spatial.rs`
(`SpatialSketchDef`), its edits in `core/sketch/src/spatial_edit.rs`
(`SpatialEdit`); the model evaluates it in
`core/model/src/features/spatial_sketch.rs` and edits it in
`core/model/src/document/spatial_sketches.rs`. Planar sketches, their
regions and commands are unchanged.

- **Definition:** a support (an origin plane, a construction plane or a
  planar face of the sketch's component, found as a planar sketch finds
  its plane), points `p<n>` with three local coordinates (the last solved
  positions, the next solve's start: never a relation), curves `c<n>` by
  the points that define them (`SpatialCurveKind`: lines, arcs with a
  stored unit normal that is free or bound to a frame axis, circles,
  control-point and fit-point splines whose hidden control points are the
  solver's, plane-bound ellipses and elliptical arcs kept from a
  converted planar sketch, and reference curves whose constant geometry
  is supplied when the sketch is built, `SpatialInputs`), texts
  `t<n>` kept from a converted sketch, relations `k<n>` (coincident, fix,
  attach, align with an axis and a sense, point on curve, midpoint,
  tangency with the sense it was made with, equal, normal alignment, On
  Sketch Plane with one representative per elevation group, and in-plane
  planar constraints and fixed entities of a converted sketch, mapped by
  the planar sketch's own `solve::planar_constraint`) and dimensions
  `k<n>` (true length, signed axis offset, radius, diameter, arc length,
  spline length (driven only), in-plane planar dimensions; driving with a
  parameter, or driven and measured only, without a parameter, so no
  measured value drives its own sketch). Linked reference records
  (mitcad#1543) follow their sources: an attachment (Attach, to a source
  point) and a reference curve (one per source and occurrence, reused by
  every point put on it with a Point on Curve or Midpoint relation), each
  with a `SpatialSource` (the origin, a vertex, an edge, an edge's start,
  end or middle, another sketch's point or curve, planar or 3D, an
  Intersection Curve's curve, or a point of such a curve, a construction
  point (`SpatialSource::Datum`, mitcad#3953: its datum read on every
  evaluation, so that a route through it follows it); with an
  `OccurrenceLink` for another component's geometry, as a planar
  projection's) and a mode: included in true 3D, or projected along the
  sketch's normal onto its plane (`projected`, through `project.rs` as a
  planar sketch's Project). A point on a face of a body (mitcad#1549) is
  an On Face relation with a `SpatialSource::Face` (body, face name, link),
  the face's record: before each solve the face is found by its name (in
  another component through the link), the kernel's `face_geometry` gives
  its surface, and a plane, cylinder, cone, sphere or torus becomes a
  `SpatialSurface` in the local frame, solved in closed form (one row, the
  signed distance); any other surface is solved through the kernel's
  `face_point_normal` (closest-point projection): the point lies on the
  plane touching the face at its projection, and `solve_on_faces` solves
  again from the projection of the solved point until it lies on the face
  (16 rounds, 1e-6 mm; a drag between solves uses the last touching plane,
  the evaluation that takes it puts the point back on the face). No new
  kernel methods; the mock kernel's `projected_faces` stands in for a
  free-form face. A plane-bound ellipse (mitcad#1550) is a curve of the
  solver (`SpatialSystem::add_ellipse`): its centre, its major point in
  the plane through the centre square to a frame axis, a minor radius
  column solved like a circle's radius, an elliptical arc's ends held on
  it (`OnEllipse` rows), `PointOn` and the `EllipseRadius` dimensions;
  in-plane relations take a full ellipse. In-plane relations have a plane
  (mitcad#1550): the shadow keeps one planar stand-in of a point, line or
  curve per frame plane, on that plane's two coordinate columns
  (`spatial/plane.rs`), so a rectangle or polygon drawn on the YZ or ZX
  plane keeps the planar tools' relations there; its points are held in
  the plane by a `plane_bound` relation (offset rows along the axis). The
  plane-bound drawing tools of the app (`sketch/Sketch3dShapes.cpp`) send
  `sketch3d.add_circle` with `plane`, `add_ellipse`, `add_rectangle`,
  `add_polygon` and `add_text`; texts are laid out by the planar layout in
  their plane at query time (`SpatialSketchDef::text_outlines`).
- **Evaluation:** the support's frame made orthonormal (`O`, `R`), every
  record's source found in one place (`source_geometry`: a vertex or edge
  by its topological name, renamed by a sketch change found again when
  that is unambiguous, never replaced by a nearby point, a name of several
  edges refused; another sketch's entity from its output; another
  component's geometry in its component, moved by the link's placements)
  and moved into the frame (`R^T (V - O)`; an attachment's target the
  source point or the start, end or middle of the source curve,
  `local_source_point`; a reference curve by `local_reference_curve`),
  then one solve. A lost source fails the sketch as a reference failure:
  no silent detach, no last geometry kept. The checks before the solve
  refuse sources that do not come before the sketch, and name a later
  source that uses the sketch as a link cycle. A 3D sketch's points and
  curves are themselves sources: of later 3D sketches and of planar
  sketches' Project (`sketch_entity_geometry`, read as the 3D sketch's
  output).
  Reads are recorded as for any feature, so a moved support or source
  evaluates the sketch again and the frame is applied once. A failure
  (support, reference, value, conflict, no convergence, invalid geometry:
  `SpatialFailure`) fails the feature and keeps its definition; the
  output (`Extras::spatial`, `Document::spatial_sketch`) then has the
  frame and the failure but no geometry. A solved output maps each curve
  once to a `Curve3` in the component: a line, an arc as a conic
  (`major = minor = radius`, `x_axis` toward its start, `normal` its
  normal, from 0 to its sweep), a circle as a closed conic, a spline as a
  B-spline (a fit-point spline by its solved control net), a plane-bound
  ellipse as a conic. A solved 3D sketch's output also has a planar
  `SketchOutput` of its sketch plane (mitcad#1550,
  `core/sketch/src/spatial_planar.rs`, `planar_view`): its points, curves
  and texts within 1e-6 mm of the plane as a planar sketch with the same
  ids, whose closed loops bound profile regions under the keys a planar
  sketch's same curves have (with the supporting face's edges, texts and
  derived offsets); profile features take it through
  `CheckContext::profile_sketch`, and `Document::profiles` lists it.
- **Edits:** `Document::edit_spatial_sketch` runs a `SpatialEdit` on a copy
  of the whole state (definition, parameters, ids), evaluates the copy up
  to and with the sketch, and takes it as one undo step only when the
  sketch solves, storing the solved positions; anything else changes
  nothing and returns the failure with its relations and entities
  (`SpatialEditError`). A route segment with its new end point,
  attachments, axis and dimensions is one such edit, and so is an arc
  (Three-Point, Centre or Tangent, with its new centre and end, radius and
  arc length) or a spline with its new points; the solved normals, radii
  and tangency senses are stored with the positions. Drags pull points
  with temporary soft goals (`preview_spatial_drag` changes nothing,
  `drag_spatial_sketch` is one undo step). Before a solve or a drag the
  fit-point splines' hidden control points are fitted to their fit points
  with the fit points held (temporary Fix rows): made by natural-end
  interpolation at each build, they would otherwise pull free fit points
  along when a tangency takes an end (mitcad#1522).
- **API and files** (mitcad#1522, `core/model-api/src/sketch3d.rs`): the
  `sketch3d.*` command family (its own `CommandFamily` with the prefix
  `sketch3d.`) and the `sketch3d` query, classified as the model's own so
  MCP permits them; each command is one `edit_spatial_sketch` and returns
  the ids it made. Points are `[x, y, z]` or point ids; the planar
  `sketch.*` commands, the `sketch` query and the clipboard refuse a 3D
  sketch by name instead of reading its points as planar ones. The design
  file stores the definition under the feature type `spatial_sketch`
  (`FeatureDef` serialization, no new file version); a reader without the
  type refuses the design with `unknown variant`. Linked references
  (mitcad#1543) add `sketch3d.attach`, `sketch3d.include` and
  `sketch3d.replace_reference`, extend `sketch3d.detach` to Point on Curve
  relations with reference curves, take another component's source with
  the `occurrence` that shows it (made into the record's link), and list
  the records in the query's `references`. A face source
  (`{"body", "face"}`, mitcad#1549) makes `sketch3d.attach` (and the
  sources of `add_point`, `add_line` and `add_arc`) add an `on_face`
  relation, listed with `kind` `face`; Replace Reference keeps it a face.
- **Paths** (mitcad#1523, `core/model/src/features/spatial_path.rs`): a
  Pipe or Sweep runs along curves of a 3D sketch through the typed path
  `SpatialPath` (`{"spatial_sketch", "curves", "reversed", "chain"}`), a
  third form of the sweep family's `CurvePath` beside the planar sketch
  curves and `PathRef`. It is not baked into fixed curves: every recompute
  reads the sketch's output (a recorded read) and the definition's joints.
  The order comes from topology, not positions (`route`): curves join at
  shared points and at points made coincident (union of Coincident
  relations, and of a converted sketch's in-plane point coincidences, whose
  ends are then checked to meet); a node where three or more picked curves
  meet is a branch, a loop is a closed path (mitcad#1550: from the first
  listed curve round to it again; a curve without ends is one by itself),
  and ends that only lie close never join. The path runs through its first
  listed curve along that curve's own direction (against it when
  `reversed`), and `pieces` takes each curve's `Curve3` from the output
  once, turned round by `curves::reversed` where the path runs against it,
  so the planar `chain`'s geometric joining is not used. The check before
  evaluation covers only the selection (ids, kinds, a 3D sketch of the
  component before the feature), so a sketch edit that breaks a chain is
  taken and fails the consumer; a failed sketch fails it with no last
  geometry. `chains` lists what chain selection finds (the `sketch3d`
  query's `chains`), and `path::spatial_rewrite` /
  `rewrite_spatial_paths` turn a planar path into the typed one with the
  same ids and direction for the in-place conversion (mitcad#1544), for
  every path a feature holds (`path::for_each_path`). Every curve input
  takes it (mitcad#1550): a loft's centre line and rails are `CurvePath`s;
  `PathRef::Spatial` is the same typed form for path patterns and the
  construction features along a path, resolved through
  `Resolver::spatial_path` and measured as an Intersection Curve is
  (`CurveChain`); axis, line and point references (`GeomRef::SketchCurves`,
  `SketchPoint`) naming a 3D sketch resolve through
  `Resolver::spatial_entity`; Intersection Curve, boundary surfaces and
  surface lofts take a 3D sketch's curves as a set
  (`SketchCurves::check_any` and `curves`, `spatial_path::curve_set`).
  Inputs that grow from their sketch's plane (ribs, webs, thin walls,
  surface sweeps of curves) take a 3D sketch's curves in its sketch plane
  in the planar form (`SketchCurves::check_in_plane` and `in_plane`): the
  planar output of its sketch plane, which also bounds its profiles,
  has them under their ids, and `curves_on` refuses a curve it lacks,
  naming the sketch (mitcad#1550). Tools of sketch curves keep planar
  sketches, and a path's planar form naming a 3D sketch is refused
  (`not_spatial`).
- **Editing context** (mitcad#1524, app/COMMANDS.md "3D sketches"): the
  shared Qt UI only. Create Sketch asks for the kind (2D or 3D) before the
  plane and sends `sketch3d.create`; Edit Sketch of a `spatial_sketch`
  enters sketch mode with `sketch::Sketch3dController` in place of the
  planar `SketchController`, which stays inactive. The controller reads
  the `sketch3d` query (`Sketch3dModel`) after each change; the view draws
  the points and curves through its sketch display
  (`spatialSketchEntities`: local coordinates mapped by the frame, the
  occurrence's placement applied once), so picks and highlights carry the
  stable point and curve ids; reference curves come with their geometry
  in the query (`geometry.kind` line, conic, bspline or helix). The
  overlay adds the frame, control polygons, tangent handles, `In plane`
  badges (one per shape: the points joined by curves and in-plane
  relations, mitcad#1592) and the hover, every badge kept inside the
  view's uncovered area; the 3D Sketch Palette the status. Leaving a
  3D sketch keeps the camera (`OcctViewer::keepCamera`), also for one
  converted from 2D; leaving a 2D sketch restores it. The 2D tools
  and profile features are disabled with a reason; Finish Sketch, undo and
  a rolled-back Timeline are sketch mode's for either kind. The timeline
  gives a 3D sketch's `dof`, and it has a light bulb of its own
  (`set_feature_visible`).
- **Multiple Viewports** (mitcad#7663,
  app/command-notes/multiple-viewports.md): the 3D view stands in an area
  (`ViewPanes`, the central widget in Docked, under the cards in
  Floating), which it fills or, while a 3D sketch is edited, divides into
  Top, Front, Right and Isometric. There is still one `OcctViewer` with
  one scene, one selection and one tool: it lies over the active pane with
  that pane's camera (`takePaneCamera`, `showPaneCamera`), so its picks,
  snaps, drags and navigation need no other path. The other panes show a
  picture of the scene by their own cameras (`panePicture`), drawn again
  at `sceneContentChanged`, with the sketch's overlay over it placed by
  `Sketch3dPane`.
- **Drawing tools** (mitcad#1525, app/COMMANDS.md "3D sketch drawing
  tools"): the SKETCH tab's Point, Line, arcs and splines start the
  controller's own tools in a 3D sketch. What is placed, snapped and typed
  is the editor's state only (`Sketch3dDraw.hpp`: plain geometry, unit
  tested; the temporary plane, the anchor and a pending point are never
  stored). A curve commits as its `sketch3d.add_*` command with what the
  command takes (point ids, sources, offsets, axis, length, radius, arc
  length, Keep Plane's normal axis), and what it does not (an attachment
  of a spline point or an arc's centre, a relation with this sketch's own
  curve, an offset typed for an arc's or a spline's point) follows as
  further commands merged into one undo step (`merge_undo`); a refused
  follow-up undoes the step's commands, so nothing of it stays. No model
  command was added for the tools. A line that runs on past its two points
  (mitcad#8106) is one line whose clicked points lie on it, with a driving
  `extension` dimension from each point to the line's end
  (`SpatialDimensionKind::Extension`); Limit to Face is the editor's check
  while drawing (`mitcad::geometry::segment_on_face`) and is not stored.
- **Editing** (mitcad#1526, app/COMMANDS.md "3D sketch editing"): the
  relations and dimensions a selection takes, their list, Fix, Detach,
  Attach, Replace Reference and Delete send the existing `sketch3d.*`
  commands (`Sketch3dEdit.hpp`, plain and unit tested). A drag of a
  point, a curve or a fit-point spline's tangent handle previews
  `sketch3d.drag` with `preview` on every move and commits it once on
  release; the drag plane is the editor's only. The one model addition is
  the tangent handle: `sketch3d.drag`'s `tangents` are soft goals on the
  hidden control point next to an end (the solver's `drag_with`), and an
  open fit-point spline stores the end tangents of its free and tangent
  ends (`tangents`), which the next solve starts from, since the
  interpolation that seeds its hidden control points has natural ends.
- **Conversion in place** (mitcad#1544, reference/sketch-3d.md "Planar sketch to
  3D sketch"): `core/sketch/src/spatial_convert.rs` maps a
  planar `SketchDef` to a `SpatialSketchDef` without the document (ids
  kept; the planar sketch's own frame kept as the 3D sketch's `frame` in
  its support; Coincident of two points a 3D coincidence, fixed entities
  in-plane fixes, every other constraint and dimension an in-plane one
  through #1542's adapter; one On Sketch Plane row per elevation group that
  nothing else holds, so DOF and redundancy are the planar sketch's;
  linked projections as projected attachments and reference curves).
  `Document::convert_sketch_to_spatial` (`document/sketch_conversion.rs`)
  puts it in the feature's place in a copied state, rewrites later paths
  with `rewrite_spatial_paths`, checks every later feature against the 3D
  sketch (naming each one in the way), matches projected line ends to
  their sources' ends from a probe evaluation, solves it, and takes it as
  one undo step only when no evaluated feature fails that did not. An
  in-plane dimension's value slot is its planar one's
  (`dimensions[k5].angle`), so its parameter keeps its unit. The app
  switches editors (`switchSketchEditor`) within the same sketch edit, and
  back on Undo (`followSketchKind`). What 3D sketches have no own form for
  (mitcad#1550) is kept in the definition's `planar` records
  (`PlanarRecords`): patterns and offsets bind in the plane as in-plane
  solver rows (`SpatialSketchDef::in_plane_bindings`, the planar
  `pattern.bindings`, `offset::tangent_corners` and `offset::independent`
  through `solve::planar_binding`), derived offsets' curves are planar only
  and made again in the planar view, the placement and a plane of another
  component make the frame with the origin chosen on the plane, parameters
  fill the texts and their numbers (mitcad#6467), inactive items
  are skipped by the build, and linked projections that no reference
  record can stand for keep their planar records, followed
  (`project::follow_links` on a planar shell) before each solve with their
  entities held by in-plane fixes. Back to 2D,
  `spatial_planar::planar_from_spatial` maps a 3D sketch that all lies in
  its plane to a planar `SketchDef` (in-plane items and records back, 3D
  relations as planar equivalents, attachments and reference curves as
  linked projections whose curves a probe evaluation finds) and
  `Document::convert_sketch_to_planar` rewrites later paths
  (`path::for_each_path`) and checks the features after it as one undo
  step.
- **Fillet** (mitcad#1548, app/COMMANDS.md "3D sketch Fillet"): the model
  edit `SpatialEdit::fillets` (`sketch3d.fillet`) rounds corners of lines
  with relations of the existing kinds only, no new solver row: the lines
  are trimmed to new tangent points keeping their ids, the arc gets two
  Tangent relations and a radius dimension, and the corner point stays
  where the lines' extensions meet through two construction lines to it,
  the first Tangent to the first line (collinear) and both Equal. That
  holds the corner with no redundant row: a Tangent of the second line to
  its construction line as well would tie the lines' common plane twice,
  which the arc's tangencies already fix. A line's Length, Equal, Point On
  Curve and Midpoint move to a construction line from its other end to
  the corner, so they keep measuring to it. The edit report's `rounded`
  lets `edit_spatial_sketch` add each arc, in the same undo step, to a
  Pipe's or Sweep's path that lists both of its lines
  (`path::take_fillet_arcs`). The Qt tool (`Sketch3dFilletTool.cpp`, the
  plain geometry in `Sketch3dFillet.hpp`) sends one command per corner,
  with a typed radius as typed or a dragged one along the bisector in
  millimetres.
- **Trim, Extend, Break and Offset** (mitcad#6979,
  app/command-notes/sketch3d-curve-tools.md): `mitcad_sketch::space_curve`
  gives a 3D sketch's curves one form (`SpaceCurve`: a line, a round one, a
  NURBS) with their nearest points and the places where two meet within the
  sketch's tolerance; `spatial_edit::cut` cuts, lengthens and splits a curve
  of the sketch as last solved, the first piece keeping the id, and adds a
  relation at a new end only where the sketch solves with it and none is
  redundant. An Extend to a plane or face finds its place on the surface that
  the On Plane or On Face relation of the new end uses
  (`document/spatial_cuts.rs`). `spatial_edit::offset` puts a chain that lies
  in one plane into a planar sketch there and takes that sketch's Offset back
  as plain curves. After a Break `features::broken_curves` gives the pieces to
  the paths and curve lists of later features, in the same undo step.
- **Path selection** (mitcad#1527, app/COMMANDS.md "Pipe and Sweep along
  3D sketches"): the Pipe and Sweep panels keep their inputs; a pick of a
  3D sketch's curves (`SketchCurve` items of the sketch, as the view draws
  them) is written as the typed `SpatialPath` by `cmd::pathOf` with the
  context, and read back by `pathItems`; a Loft's rails and centre line are
  written so too, so that the model refuses them in its own words. A whole
  3D sketch (its Browser row or timeline entry) stands for its one open
  route, from the query's `chains`. The panel lists a pick's route from the
  `sketch3d` query's `route` (`spatial_path::route` on the definition, the
  joints deciding as in the recompute), so the app does not order curves
  itself; `commands/SpatialPaths.hpp` (plain, unit tested) holds the JSON
  forms. The direction is the model's: the first listed curve and
  `reversed`, which an edit keeps (Pipe's Reverse shows it). The timeline's
  `sketches` of a feature include the 3D sketches it uses (the Browser lists
  a Pipe under its route; its edit shows the route), while a used 3D sketch
  is not hidden (`used_sketches` stays planar). The planar sketch-curve
  forms naming a 3D sketch outside Pipe, Sweep and Loft are refused by
  `path::not_spatial`.

### Flex items

A Flex item (`flex`, mitcad#1713) is a flexible item laid through the
model: a wire, a cable, a hose, a flat cable, a strip. The command
reference's section "Flex" (`core/model-api/src/reference/assemblies.md`) is the
contract of all its layers.

- **Stored and derived.** The definition
  (`core/model/src/features/flex.rs`, `FlexDef`) stores the item (a
  `FlexType`, `core/model-base/src/flex.rs`: section, wall, bend radii,
  twist limit, mass per length; a copy of a library type, so a design
  needs no library to open), the nodes in order (each free in space, on a
  face, an edge or a point through a `GeomRef`, or on an end port) and the
  item's own values. The route between the nodes is never stored: every
  evaluation asks the kernel for it.
- **The kernel.** Three `Kernel` methods, unsupported by default:
  `flex_route` (the obstacles, the nodes and the section's reaches in; the
  route's curve, its samples with the section's orientation and its
  problems out), `flex_solid` (a section that is not round swept along the
  route; a round one is the existing `pipe`) and `end_port` (the position,
  direction and orientation of a cap face of a Pipe or of a Flex item).
  The obstacles are every solid of the design at the feature's point of
  the timeline: the bodies of its component, and those of every other
  component where its occurrences place them, moved into the feature's
  component (shown or hidden alike). The OCCT side is
  `core/ffi-kernel/src/kernel/flex.rs`, `core/cpp/bridge/flex.{hpp,cpp}` and
  `geometry/include/mitcad/geometry/flex.hpp`, whose comments say what
  each function must do; the mock kernel routes straight through the
  nodes.
- **Warnings, not failures.** A route that passes through a body, bends
  too tightly or twists too much, and a node whose face, edge, point or
  port is gone (it stays at its last place), are warnings with their
  places; the item is still built. The messages are plain words
  (`FlexProblemKind::message`); the detail for agents is the `flex`
  query's `problems`.
- **Results.** What the evaluation found (`FlexOutput`: the nodes where
  they are, the route's curve and samples, its length, the faces it runs
  on, its problems) is kept with the feature's result (`Extras::flex`),
  also when the solid then failed, so the nodes stay movable; it is not
  kept in the result store. `Document::flex_output` and
  `Document::preview_flex` read it; the `flex` query and the handles in
  the view come from it.
- **Edits.** `Document::edit_flex` (`core/model/src/document/flex.rs`)
  runs one change of the definition as one `edit_feature`, so each
  `flex.*` command (`core/model-api/src/flex.rs`: a node added, moved,
  attached again, deleted or twisted, the item or its values set) is one
  undo step and keeps the feature's parameters. A drag in the view
  previews the edited definition and sends one command when it ends.
- **End ports.** `Document::end_ports` lists the cap faces of pipes and
  Flex items that a body still has, each with its port; a node's `port`
  stores the cap face as a face reference, so an item that begins at a
  pipe's end follows the pipe. `Document::end_ports_seen` gives those
  of one body, and of a component picked at an occurrence in the
  coordinates of the item's component.
- **What the document keeps up to date.** After a recompute the places
  of the attached nodes go into the definitions
  (`DocState::take_flex_places`), so a node whose attachment is lost
  later stays where it last was. The route's length is measured into
  the item's own reference parameter (`FlexDef::length`,
  `settle_length`, as a bound length's), and the item's material and
  appearance go to its body when the item is made or names others
  (`DocState::settle_flex_look`). The links of nodes on other
  components' geometry (`links`, `datum_links`) are rewritten where a
  construction plane's are: copies, moved features, reparented
  components, components saved as designs.
- **The library of types.** `core/model/src/flex_library.rs`: the
  built-in types in code, the user's and the project's as files
  (`flex-types/<id>.json`) beside the materials of those libraries;
  the document's commands write them as undo steps that put the file
  back (`Document::save_flex_type` and its siblings).
- **Gravity and hanging cables.** The design's direction of gravity
  (`core/model/src/gravity.rs`, stored in the design file) is for Flex
  items only: a fixed length's slack hangs toward it in every evaluation
  (`features/flex.rs`, `hang_slack`), and an item can be let hang
  interactively (`core/model/src/document/flex_hang.rs`, the `flex.hang*`
  commands in `core/model-api/src/flex_hang.rs`; contract: "Hanging
  cables" in `reference/assemblies.md`). While it hangs, its centre line is a chain
  of short segments kept in the document's runtime state, beside the
  design (as a preview is): position-based dynamics in the geometry
  kernel (`Kernel::flex_drape_step`, `geometry/src/flex_drape.cpp`: the
  segments' lengths, bending as stiff as the bend radius says and never
  tighter, collisions with the router's triangles of the obstacles,
  friction, pins, the pointer's grab), one step per frame of the view. A
  lock turns the resting chain into the item's nodes
  (`Kernel::flex_drape_nodes`: the fewest points through which the
  router gives the chain's shape, on the faces they lie on) as one
  `edit_feature`; no simulation ever runs in a recompute, so a design
  recomputes the same on every platform. Any change of the design ends
  the hanging but a new direction of gravity, toward which it settles
  again: the app sets the direction in the Let It Hang panel while the
  item hangs (its tool card; there is no gravity tool of its own), and
  the panel's whole session is one undo step on OK. The rigid parts that
  fell and were dragged under gravity (a Rapier engine in `core/physics`) were
  taken out on 15.11.2026 (owner's decision: gravity is for cables only);
  that code is kept on the branch `archive/flex-rigid-gravity` (at
  60881670f) of the repository.

## Application

The window's Fit command frames an open drawing or cut sheet through
`DrawingWorkspace::fitSheet` (mitcad#4945). The drawing bar reuses the
command's action, and a 3D mouse button mapped to Fit uses the same window
method. The sheet's Home key and middle-button double-click reach
`DrawingSheetView::fit` directly.

Formula assistance lives in the Rust expression layer: its existing tokenizer
and AST provide partial-call signatures, source ranges, lexical `LET` context
and sub-expression evaluation through the read-only `formula_help` query.
The Qt `FormulaEditor` shares this query with value fields and returns ordinary
formula text and normal parameter-limit edits; it stores no additional design
state. Its errors, and a refused parameter command's, are in words without the
parser's byte offsets (`ParseError::message`, `EvalError::message`,
`TableError::message`, with the near miss of an unknown name), the offset kept
in the agents' detail (mitcad#2181); Add User Parameter checks its expression
with the same query before OK (`app/framework/ExpressionCheck.hpp`). Both the fx browser and Edit Parameters open the same editor.

A design's parameter form ([parameter-forms.md](parameter-forms.md),
mitcad#2691) is one widget, `app/forms/ParameterForm`, built from the
model's `form` query and given a sink for the `configure` commands its
edits make; it knows nothing of the main window, so that Edit Parameters'
Form tab, an inserted component's options and Place Component can each
show it with their own query and their own way of running the command.
`app/forms/FormData` reads the query into plain structs (Qt Core, unit
tested without a model), and a refresh keeps every control whose shape is
unchanged, so the keyboard stays where it is. With **Update on each
change** off on the Form tab (mitcad#6708) the edits are held
(`app/forms/HeldEdits`, Qt Core), the `form` query tries them on a copy of the parameters
(`Document::form_trying`), and one `configure` applies them all; before a
command that needs the design, `MainWindow::settleHeldParameters` asks
about them. Form Properties…
(`app/forms/FormPropertiesDialog`) writes `set_parameter`'s form fields,
`set_parameter_group_properties` and `order_parameter_group`.

The app uses the model only through JSON commands and queries
([reference/README.md](../core/model-api/src/reference/README.md)); geometry comes back as
`SharedPtr<Shape>` handles, so new commands need no bridge changes.
A `preview` computes on a copy and leaves results in the cache, so OK does
not recompute.

Because every change is a JSON command, a sequence of them is a script
(mitcad#2245, [Scripts from the
timeline](../core/model-api/src/reference/core.md#scripts-from-the-timeline)):
the macro recorder keeps the commands `DocumentSession` sends while it
records (`app/framework/MacroRecorder.hpp`), Run Script sends a file's
steps as one `run_script` (one undo step, nothing kept when a step fails),
and `export_script` writes a design's timeline as the commands that build
it again on an empty one, each feature by `add_feature` with the uid it has
in the design so that topological names and references hold in the replay
(`Document::with_feature_uid`) and with what it remembers of its splits'
pieces so that they keep their ids (`Document::with_feature_pieces`,
mitcad#2268); `mitcad-cli export-script --check` replays
it and compares the two.

- **Commands** ([app/COMMANDS.md](../app/COMMANDS.md)): a UI command is a
  declarative definition; the framework builds the panel, selections,
  preview and add/edit. Editing rolls back to before the feature,
  previews there, and on OK runs `edit_feature` as one undo step. The
  joints, rigid groups and other features that only place occurrences
  right after the edited one are previewed with it (`edit_feature`'s
  `through`, mitcad#1860), and a preview that cannot be shown while a
  value is typed, or an edit's that fails after one that placed
  occurrences, leaves the last good one drawn, so an assembly does not
  come apart in the view while it is edited.
  A feature's preview draws the design as the view shows it with the
  command's result (`app/framework/PreviewBodies.hpp`, mitcad#266): shown
  bodies keep their occurrences' placements, what the command makes comes
  at the placements the report's `instances` give, and a body the view
  hides stays hidden. A body the command consumes as a tool stays drawn,
  see-through and pickable, where other occurrences show it while its
  input is active (`InputDef::toolOverlays`, mitcad#561).
- **Viewport picks** (`app/PickContext.*`): nearby edges and vertices
  precede the face or edge they bound. Selection overlays resolve to the
  original body's local topology and exact occurrence before this ranking,
  so selected faces leave their edges available while remaining pickable
  for removal. While a command's preview shows the body changed, an
  overlay hit no farther than the preview's first hit ranks before the
  preview's items (`setPickCovers`), so a face of the same name on the
  preview does not take the click meant for the selected face or its
  edges (mitcad#672). Opposing edges of a narrow face win only where one is
  clearly nearer the cursor; only edges on opposite sides of the cursor
  count as opposing, so an edge that meets the nearest one at a corner on
  screen does not make the face win (a thin sheet's thickness edge, a few
  pixels long, before its side face, mitcad#5463). Where an edge comes
  first, the edges of the face in front that it bounds are ranked by their
  distance from the cursor, not by OCCT's depth order
  (`nearestEdgeOfFaceFirst`, mitcad#5463), so a thickness edge at a notch's
  back corner comes before the side face's top edge, which lies nearer the
  eye; an edge that meets the first edge at a vertex is ranked so too where
  no surface under the cursor, the body's own included, hides it (a slot's
  inner corner seen from above the sheet); hover and clicks use the same
  ordering. Where
  an input takes faces and bodies (Unstitch, Reverse Normal, Shell, Fair
  Surface), a body's face under the cursor ranks before the body picked as
  a whole (`facesBeforeTheirBody`, mitcad#4102): OCCT gives a whole shell
  (a surface body) the same selection priority as a face, and with the
  same triangles hit the two tied, so a click on some faces took the
  whole body. The body is picked where the input refuses its face, or by
  its Browser row. Before those rules, a body's face, edge or vertex that
  another body's face under the cursor hides goes behind the first surface
  there in sight
  (`hiddenBehindSurface`, `setPickOccluders`, mitcad#5209): OCCT's depth
  tolerance is a pick width in model units, so zoomed out an edge or a
  side face behind a thin plate came first and was picked through it. Whether it is hidden is
  told along the exact line of sight through its own point, against the
  triangles of the opaque bodies' faces found under the cursor (section
  planes honoured, each face's triangles in a bounding volume tree kept
  between picks), so it does not depend on the zoom; plain Wireframe and
  bodies see-through by their display state hide nothing, those clear by their
  appearance alone hide as opaque ones (mitcad#8199), and a body's own faces
  leave its far side to the rules above (a thin sheet's far side face stays
  pickable).
  Next, a sketch's curve or point and a body's edge or vertex go before an
  axis they lie on (`ownBeforeAxes`, `setPickAxes`, mitcad#7716;
  `app/command-notes/own-geometry-over-axes.md`): told by the picked
  points, as OCCT's order at one depth fell to rounding. They also go
  before the see-through planes right in front of them.
  In the Translucent style, outside sketch mode, a see-through face that is
  still first after those rules goes behind the edges and vertices of any
  body found within their pick widths (`behindSeeThroughFirst`,
  `setPickThrough`, mitcad#7397), so one click takes an edge or corner
  behind the faces. A Transparent body's items go behind everything else
  (`lastBehind`, mitcad#1093), but in the styles that draw faces, outside
  sketch mode and the rendered view, its edges and vertices then come back
  ahead of the faces, its own and those behind, unless an opaque face hides
  them (`transparentPartsFirst`, `setPickTransparent`, mitcad#7452). The
  pick places UI tests click (`OcctViewer::pickPoints`) are the camera's
  projection rounded to the nearest logical pixel. If a selected source
  face's projected centre misses after a preview, adjacent pixels are
  probed too. Every returned pixel must pick the named item.
- **Sketch mode** (`app/sketch/`): the app keeps the sketch in the form of
  the `sketch` query and does snapping, inference and hit testing itself;
  every change is a `sketch.*` command, one undo step per user action.
  Drawing tools turn typed sizes into driving dimensions in that same
  step; a polygon's typed radius dimensions the construction circle it
  measures, and Edge Polygon's typed length dimensions the clicked edge.
  A polygon's side count is its geometry, not a dimension.
  Constraint symbols are laid out in screen space beside their points or
  curves. Painting and picking share the layout. In a crowded area the
  layout keeps symbols and dimension text separate, even when curves
  leave no room for the usual placement.
  What sketch mode draws over the view (constraint symbols, dimensions,
  previews, the badge; `SketchOverlay`) and the dimensions shown outside
  sketch mode (`ShownDimensions`) are painted with QPainter into a
  picture of the view's size in the frame that moves the camera and drawn
  by OCCT in the view's overlay layer (`app/view/ViewPaintLayer`,
  mitcad#2296), not by widgets over the view: Qt repaints such a widget
  after every frame and composes the window under the view again, which
  capped sketch mode near 30 frames a second. A layer keeps one texture
  while it is shown and OCCT updates its pixels for each picture
  (mitcad#2406; before, each picture was a texture of its own); a paint
  clears, converts and uploads only the tiles of 64 x 64 pixels that hold
  something and changed, found by comparing the
  canvas with the one painted before (`app/view/PictureTiles.hpp`),
  at a pointer move (mitcad#2997: the whole view-sized picture at each one
  let a Line's preview trail fast moves) and at a step of the camera
  (mitcad#8170: the whole picture at each step took time by the view's
  pixels, whatever the sketch held). `PictureCanvases` keeps the one
  painted before also when a paint needs a new canvas (mitcad#4322). The
  whole picture goes up when the layer is shown and at a new size.
  The changed tiles are written into
  the picture's own pixels only after checks (`writeTiles`, mitcad#4675):
  the conversion gave an image (a conversion that cannot allocate gives
  a null image with null rows, and the copy from them was an access
  violation inside the repaint), and the pixels are not shared and are
  the memory OCCT's texture reads. Otherwise the whole picture goes up.
  A canvas or whole picture that cannot be allocated leaves the picture
  drawn before in place, logs "View paint layer '…': no memory for a
  picture of W x H pixels; …" once, and is painted again, whole, in a
  later frame. OCCT lets
  a texture go only at the second full frame after it, and a frame in
  which only the picture changed is an immediate one, so the view draws a
  full frame once a layer let two textures go since the last one
  (`app/view/ReplacedPictures.hpp`, mitcad#2437: while Sketch Dimension's
  value followed the pointer, the per-picture textures took gigabytes,
  which on Apple silicon count in the process's footprint, and the memory
  guard refused the dimension). The texture's upload and draw are checked
  for GL errors and timed in OCCT's frame; where they fail (a GL error, a
  refused texture, a view larger than the driver's largest texture, more
  than a second), every layer is drawn as a widget over its view for the
  rest of the session, as before 0.72, and the log says why (mitcad#2406,
  old Intel graphics on Windows stopped refreshing the window; the logs
  and the fallback: `app/COMMANDS.md`). The rule holds
  for every repaint, also those of a sketch left alone: nothing repaints
  an idle sketch, but each pointer move shows another place over the
  badge and paints the overlay again (mitcad#2453,
  `tools/ui-sketch-idle-memory-test.sh`). Native Wayland
  (`MITCAD_WAYLAND=1`) behaves the same (mitcad#2489,
  `tools/ui-sketch-idle-memory-wayland-test.sh` in a headless Weston:
  no frame while the sketch is left alone, one overlay paint per move
  that shows another place, the RSS flat at rest).
  Tools use a custom cursor (`app/framework/Cursors`). A sketch command's
  panel may take the pointer in the view itself (`CommandDef::sketchPointer`,
  mitcad#2674, Trace Image's clicks, drags and brush strokes): sketch mode
  hands it each mouse event and key in the sketch's coordinates
  (`SketchController::commandPointerEvent`), the command changes its inputs
  as the panel would (so its preview follows), and the overlay draws the
  guides it gives (`SketchGuide`). Body edges and
  vertices in the sketch plane, which the Dimension tool picks and the
  drawing tools snap to (mitcad#1967), come from the model's `plane_geometry` query (the
  coplanarity test is the model's, on the kernel's curves); they are
  projected, linked, only by the action that makes something from them
  (mitcad#256, mitcad#258). The same query with `out_of_plane` also gives
  the other edges and vertices, as what they project to along the plane's
  normal and with where they are, so that the Dimension tool picks them
  where the view shows them and projects them the same way (mitcad#866).
  The application reads them again only when the model's
  `plane_geometry_key` changes (the sketch's frame and the bodies before
  it), not after each edit of the sketch itself (mitcad#1646). A tool
  waits for the items in the plane, read on the model's worker with the
  window's events running (mitcad#7744, `SketchHost::queryKeepingWindow`).
  The items out of the plane are read as a model job of their own
  that gives way to the user's next action (mitcad#1656): cancelled, it
  stops between bodies and between the edges and vertices of one, and a
  worker that takes longer than 50 ms to stop is waited for with the
  window's events running, as a synchronous job is, the action done once
  afterwards (mitcad#3826, `DocumentSession::yieldBackgroundJob`). The drawing
  tools read those too, for the centers of round edges out of the plane,
  and the same query's `section` form, the curves where the plane cuts
  the visible bodies by face, read off the UI thread likewise once per key
  (mitcad#2324): a click on a center or a section projects the edge or the
  face's section (linked) in the click's undo step. A cancel stops that
  section read inside a body's section too (between its faces and inside
  OCCT's section of one, mitcad#4098), and the model keeps each body's
  section once made, so the read the next edit cancels is continued, not
  started over, by the next one. Since OCCT's face/face intersection takes
  no progress range, a body's section runs as a call that goes on past the
  cancel (mitcad#4163, `Kernel::continued_section_curves`,
  `mitcad_model_base::abandon::continued`): over a detached copy of the
  body, on a thread of its own; the read gives way within milliseconds,
  and the next read of the same body and plane takes the section when it
  is done. A component's sketch is edited where one of
  its occurrences shows it (mitcad#505): the `sketch` query's frame is in
  the component's coordinates, and sketch mode places it in the design by
  that occurrence once (`SketchHost::sketchPlacement`): the plane link's
  target for a plane of another component, else the occurrence its face
  was picked at, else the component's first. The view's sketch plane, Look
  At, the grid, Hide Above Sketch and the sketch's curves and profiles all
  use that one placement; outside sketch mode a component's sketch is
  shown at its component's first occurrence. During a geometry drag, the
  edited sketch's filled profiles are removed from display and picking;
  curves and points stay live. Profile queries and face rebuilding wait
  until release or interruption, including a drag the solver refused.
  Dimension-text drags keep their profiles. A sketch on a cylindrical or
  conical face (mitcad#1768, `sketch/SketchSurface`) keeps all of this in
  the face's developed coordinates: only the view's picture of it lies on
  the face. Points, highlights and previews go onto the face by the
  model's own map (the `sketch` query's `surface`), its curves are the
  `sketch_surface` query's polylines, its profiles the flat regions laid
  onto the face as triangles, its dimensions' lines bent onto the face by
  the same map (mitcad#1853), the layout grid not drawn (its layer lies
  under the bodies), and the pointer comes back into the sketch
  through the same query's rays, so the app never inverts the map itself.
  The bodies' look while a 2D sketch is edited (mitcad#3236,
  `SketchController::BodyLook`: usual, hidden or faded) is display state of
  the edit, no model command: `MainWindow::displayBodies` leaves every body
  out while it is hidden (and with them their section caps and the view's
  picks; the sketch's own body picks and snaps check it too), or gives each
  `BodyDisplay::fade` from Preferences › Sketch, which the view draws as a
  see-through, still pickable body. Entering and leaving a sketch reset it.
- **Navigation settings** (`app/view/Navigation.hpp`): stable preset ids
  share a canonical input table with Custom bindings. Reserved selection
  drags and the orientation cube remain separate. The viewer applies
  orbit acceleration through OCCT, scales pan deltas with fractional
  carry, and scales wheel/drag zoom; a drag zoom follows the vertical
  motion only, up zooming in (OCCT's vertical zoom gesture, turned for a
  drag's steps in `OcctViewer::UpdateZoom`, mitcad#1867); trackpad
  scrolling has its own multiplier. Settings and the visual guide use the same binding table.
- **Mouse gestures** (mitcad#3225, `app/view/MouseGestures.hpp`): the
  right drag released in one of eight directions runs the command the
  navigation settings give that direction. `mouseGestureKeys` derives the
  gesture's keys from the binding table in effect (the plain right drag
  where it is free, Ctrl where it moves the camera, none where both do),
  so the camera's bindings always come first. `OcctViewer` follows the
  press with `MouseGestureTracker` beside OCCT's own input (nothing is
  bound to the gesture), draws `MouseGestureGuide` over the view during
  the drag and emits `mouseGestureCommand`; MainWindow's hooks say when
  the view is idle and whether a command is available, and run it as its
  action.
- **3D mice** (mitcad#951): `app/platform/SpaceMouseDevice.hpp` is the
  small backend interface for six axes in the view's frame, buttons and
  connection changes. Windows uses the installed SiApp runtime when it
  can open a 3DxWare device, with Raw Input as fallback; the driver is
  given only the shown top-level window's existing handle, never one made
  for the design (mitcad#2152), and a start before the design sits in its
  shown frame is tried again when it does (`SpaceMouseBackend::windowPlaced`).
  The SiApp runtime is loaded and initialized once for the process and
  kept until the application ends (mitcad#5138): a session closed for
  another window, a driver that stopped or a device that went leave it
  loaded, and a session the driver dropped is forgotten, never closed.
  Linux prefers
  spacenavd's socket and accepts Magellan client messages on X11 when
  the socket is unavailable; the Magellan driver is looked for on the
  screens' root windows, and MitCad's window is asked for (never created)
  only once the driver is there (mitcad#2059: a design window made native
  before it sat in its frame painted the Floating cards' margins black).
  The BSDs use the socket. On macOS the IOKit
  backend tries the installed 3DxWare client framework if HID access is
  exclusive. The driver libraries are loaded at runtime and installed
  independently of MitCad. Both 3DxWare clients ask the driver for every
  axis and turn its own Dominant off once connected (mitcad#5095:
  SiApp's `SiSyncSetFilter`, the client framework's
  `kConnexionCtlSetSwitches`; `platform/SpaceMouseDriverReports.hpp`), so
  that MitCad's own filters alone decide; a driver that refuses sets
  `spaceMouseDriverDominantKept()`, which the 3D Mouse tab shows as a
  hint. A driver that accepts the call and still sends one axis at a
  time is told from the device's own motions
  (`SpaceMouseOneAxisEvidence`: two motions along several axes, never two
  in one frame) and shows the same hint; the debug log's `3D mouse axes
  at once` line says how many axes came in one frame and how many moved
  the view. `view/SpaceMouseController` maps the axes to the
  camera's rates (`view/SpaceMouseNavigation.hpp`: speed, dead zone,
  the response curve's gain taken from each kind's whole deflection so
  that a blend of axes keeps its direction (`spaceMouseBlendedResponse`,
  mitcad#5095), the motion each axis drives (`SpaceMouseSettings::actions`,
  mitcad#6563), reversed axes, locks, the dominant axis held until the cap is at rest,
  the cross-talk filter and the device's reach of mitcad#1720, kept in
  the controller's `SpaceMouseMemory`; pan and zoom only in sketch mode)
  and runs the buttons' view commands through their actions;
  `OcctViewer` moves the camera by the rates at each frame in the 3D
  mouse's Navigation mode (mitcad#978: Object and Camera about the mouse
  orbit's centre, `AIS_ViewController::GravityPoint`, the one opposite to
  the other; Fly about the eye in perspective) and with its own Lock
  horizon, not the mouse's Orbit style. The settings are part of
  `NavigationSettings`.
- **Timeline inspection** (`app/browser/FeaturePresentation.hpp`): hover
  previews are independent of selection and exclude failed, suppressed
  and rolled-back features. A nonpickable dashed boundary on the Topmost
  layer locates enclosed geometry alongside the normal shaded highlight.
  Tooltips and feature cards share command labels, loaded dimension text
  and component names; they do not expose internal identifiers.
- **Browser, timeline, view** (`app/browser/`, `app/view/`): the model is
  read once per change; the view keeps AIS objects that did not change.
  Visibility is the model's: an unset sketch light bulb follows "hidden
  while a feature uses it" (`document/browser.rs`). The browser lists each
  feature under the sketches it uses (the `timeline` query's `sketches`,
  from the same references), and its selection and the timeline's follow
  each other (mitcad#177). The light bulbs of bodies, sketches,
  construction geometry, components and their folders work in every mode,
  and so do a kept analysis's and an image reference's (mitcad#1263: a
  section turned on clips the open command's preview, which no longer
  covers the cut and is computed again);
  during a command they run outside its undo range (a cancelled command
  leaves them, a committed one is an undo step of its own after them;
  `CommandSession::runVisibility`, mitcad#295). Edit Parameters works
  the same way while a panel is open (`CommandSession::runParameter`,
  mitcad#564): the panel's values are evaluated again and its preview
  computed again, and an edited feature's own parameters stay the
  panel's; in sketch mode a change is a sketch action's undo step and the
  sketch is read again. Create Sketch shows the
  origin planes for its pick in every design, behind the model's faces
  for picking, without touching the Origin folder's light bulb
  (mitcad#844, replacing mitcad#294); the origin's own planes are drawn
  over the bodies in a layer without depth while the pick lasts and taken
  before the faces in front of them (`OcctViewer::setOriginPlanesOver`,
  mitcad#4299), construction planes staying behind; a command's input that takes
  construction geometry shows the origin only as the light bulb does,
  its rows in the browser picked instead (mitcad#1030). A command shows
  the sketches it uses for its time, as if their light bulbs were on (an
  edited feature's `sketches`, a new command's starting profiles; a view
  state of the window, `view/CommandSketches.hpp`, never a model command:
  mitcad#546).
  In the native macOS Browser, Return/Enter activates the selected row
  before document confirmation; a row's text editor keeps Return while
  renaming. Command-W dismisses command and timeline search popovers,
  preserving the document and restoring timeline search's saved selection.
- **Background computation** (`app/framework/ModelWorker`): the model runs
  on one long-lived worker thread (256 MB stack, OCCT crash handlers) as
  jobs, one at a time; opening, every model command, undo/redo and every
  panel preview is a job. The document belongs to one thread at a time.
  The `profiles` read with each region's hash, which a refresh made twice
  (the snapshot and the profiles shown), is kept by the session for the
  model as it is (`DocumentSession::keptRead`, mitcad#5649) until anything
  may change the document (the start of a job that does more than read,
  mitcad#7018, an adoption of a background evaluation's results, a cleared
  preview, another document); the job of a
  roll of the timeline (`set_marker`, undo, redo) and of an edit
  (mitcad#6624, `DocumentSession::AfterCommand`) reads it on a thread of its
  own while it meshes the bodies and makes their edge copies, which read
  no document, so that the refresh after it reads none. The same job reads
  the rest of that refresh (mitcad#5714, `app/framework/RollReads.hpp`):
  the faces of the shown profiles beside the meshing, from the regions'
  numbers, and, once the meshing has ended (it writes into the bodies'
  shapes, which these queries may measure), the document's snapshot and
  each shown 2D sketch with its entities' shapes. The window takes them in
  the refresh right after the command, only while nothing may have changed
  the document since (`DocumentSession::refreshReadsCurrent`). The job also
  works out the Flat Patterns the command changed
  (`Document::keep_flat_patterns`, mitcad#6624; a cancelled one keeps none),
  so that the refresh's `sheet_bodies` query unfolds nothing on the window's
  thread. A held sketch drag's steps read no snapshot, in a sketch of the
  design or of a drawing's sheet (mitcad#6875): they change the edited
  sketch only, and the last one stays until the release; nor do a design
  sketch's steps refresh what is made from it
  (`MainWindow::refreshHeldSketchDrag`, mitcad#4899). The hashes
  themselves are kept in the model per sketch evaluation
  (`Document::kept_profile_hash`, mitcad#5714): a sketch's output is the
  same while its version (the fingerprint of what made it) is, so a
  region's hash is worked out once and given again at every roll, undo
  and refresh that holds the same output. A region key's own hash is
  worked out once, when the key is made (`RegionKey` in
  `core/model-base/src/topo.rs`): a region bounded by a face's edges names
  each edge by its faces, a cap's name holds the cap's own region key, and
  hashing such a key went through the cap's every segment for each of
  its own (0.15 s for a dense design's 6 profiles, and as long for a
  lookup of a kept hash by the key).
  The view keeps drawing what it built earlier but must not read or
  triangulate shapes while a job runs (OCCT writes flags and
  triangulations into shared sub-shapes). Explicit Qt commands stay synchronous:
  50 ms blocked, then input queued, after 400 ms a modal progress dialog
  (without the keyboard while another application has it, mitcad#8091,
  `app/framework/JobDialogFocus.hpp`; for Generate and Simulate a card that
  leaves the 3D view free, `app/framework/ViewWait.hpp`)
  whose Cancel goes to the job's `RecomputeMonitor` (`JobControl` in the
  bridge). Edit Sketch reads and loads the sketch in such a job before
  anything changes, and its dialog goes on through the change to sketch
  mode (mitcad#6364, `app/MainWindowSketchEntry.cpp`). The memory guard of model commands (mitcad#1480,
  `core/ffi/src/command_memory.rs`, with the process's reading and the
  limit of `core/ffi-kernel/src/guard_reading.rs`, over
  `mitcad_model::monitor::memory_guard`) measures the process every 0.02 s
  while a model command (not one of the bridge's imports, nor one of
  `memory_guard::UNGUARDED_COMMANDS`: undo and redo, the file's
  bookkeeping `mark_saved` and `set_version_release`, and
  `restore_command`, `discard_command` and `clear_cache`, which take no
  memory, take work back or free it, mitcad#4281) computes and, at 85 % of its
  tightest memory limit, when the memory grows so fast that it would
  get there within 0.1 s (a boolean's threads can add gigabytes a second,
  mitcad#1493), or after a failed allocation in the kernel,
  cancels the same monitor with its reason (`cancel_because`): the
  command fails with "the operation ran out of memory …" and changes
  nothing, and the job counts as failed, not cancelled
  (`JobControl::cancel_reason`). `import_file` (STEP, IGES, BRep, STL,
  OBJ, glTF) is a model command under this guard (mitcad#2032): the model
  reads the file under the command's monitor (`Kernel::interruptible`),
  the STEP and IGES reads give OCCT's transfer a progress range whose user
  break asks the monitor (`geometry::CancelRange`; the parsing before it
  takes none and cannot be stopped), and the guard's reason says that the
  file could not be imported because it needs more memory than the system
  has left (`GuardedWork::Import`), not to join bodies. A command refused
  before it started (the memory low when it came) is not run at all
  (`memory_guard::guarded_command`; a sketch edit checks no monitor before
  it changes the sketch) and says that the memory was in use before it and
  how to free it, not to work in smaller steps; a sketch edit's error
  (`GuardedWork::Sketch`, the `sketch.` and `sketch3d.` commands) advises
  freeing memory (mitcad#2437), and so does that of a command of a
  design's open (`GuardedWork::Open`, mitcad#7468: the commands a thread
  gives while a `bridge::OpeningDesign` lives there, `bridge/memory.hpp`).
  The count of failed allocations is the process's, and any that failed since
  the command started refuses it, also with ample memory and also one of
  other work, such as the view's meshes of bodies beside an open's recompute
  (`RecomputeMeshing`): nothing tells every one of the command's own, and a
  result that lacks something is not kept unseen (W-1034). The command's own
  operations tell theirs besides as they end (`detail::run`,
  `CancelSource::allocation_failed`, `RecomputeMonitor::allocation_failed`),
  a file's read among them (`io::read_step`, `io::read_iges`), as OCCT may
  catch the failure and go on with a part missing:
  the monitor is cancelled at once, also for an evaluation on a worker, and
  with ample memory the error says that the system is not short of memory
  (`refusal_of_failed_allocation`). A failure outside the operations (the
  checks round a fillet, a measurement) is told as the scope of the monitor
  ends (`geometry::CancelScope`, entered by `Kernel::interruptible`), wherever
  it was caught, and refuses the command the same way (W-1030). Only a step
  that stands without it takes it out of the thread's count and the
  process's: the join of faces on one surface, which then leaves the faces
  apart (*The model*, *Memory*) and stops nothing. While such a step runs the
  process's count stays as it was, and a failure of other work meanwhile
  counts once none runs (`detail::ApartFromCount`). A step whose thread was
  asked to stop, as that of a kernel call given up by a cancel or the time
  limit, holds the count no longer, however long it runs on; its own failures
  may then refuse a command that runs beside it, as those of any other work
  (W-1035). Two failures stop nothing when no operation and no scope tells
  them: one after the guard's last look (up to 20 ms before the command's
  end), and one while a join that nobody stopped runs on another thread
  (another design's, a preview's) and outlasts the command. The log's
  `went_on` line counts both: it is written from a look of its own after the
  command, at the count that no join holds
  (`geometry::failed_allocations_so_far`), in which a join that still runs
  may have failures of its own.
  Growth stops a command only when 0.1 s more of it would leave less than
  512 MiB of the limit (`MEMORY_ROOM`), so that a small step is not
  refused because the process held much before. On Windows the limit is
  the commit limit with the page files grown to their maximum and their
  disks' free space (`commit_room`, `page_file_growth`); as an allocation
  beyond the present limit can fail while Windows extends a page file,
  growth of 4 GiB a second or more must still fit in what is left now
  (`MEMORY_FAST`; the Windows ctest `core.commit_past_limit_windows`
  prints how such allocations fare at several rates). Each refusal
  writes its figures to the log (`log_memory_refusal`). The mesh exports (STL, OBJ, 3MF, also
  of the print plates) ask the monitor before each body they mesh, and
  the kernel's formats (STEP, IGES, BRep, an OBJ file the kernel meshes)
  before each body they hand it
  (`Document::export_stopped`, mitcad#5116): a design of thousands of
  bodies is stopped with the guard's reason before the process runs out
  of memory, and no file is written; an STL file is written from each
  body's mesh at its placements as it goes, and the bed's settling reads
  the placed vertices one after another, never gathered. The application,
  the headless MCP server
  (`--memory-limit` for a lower limit) and `mitcad-cli info`/`run` turn it
  on (`guard_command_memory`); the bridge's imports run under a guard of
  their own in every process, the import process and `mitcad-cli import-*`
  too. The imports that cannot give single items up (`.dwg`, `.3dm`,
  `.sldprt` and `.sldasm`, XT, `.par`, `.psm` and `.asm`, FreeCAD's and
  SolidCraft's designs, an `.iam` assembly around its parts) and
  `locate_missing_file`, which runs
  in the application itself beside the unsaved work, stop as a whole
  (mitcad#6464, `mitcad_import_base::whole_import`,
  `Document::guarded_import` in `core/ffi-imports/src/guarded_import.rs`):
  the guard cancels the monitor the document
  has during the import, the import's loops end at their next step
  (`whole_import::stopped`), its undo steps are taken back as one, not kept
  for Redo, which offers again what it did before the import
  (`Document::set_redo_aside` and `put_redo_back`, mitcad#6674: also after
  an import that takes itself back or brings nothing in; `import_file`
  and the model's own file imports do both by
  `Document::taken_back_if_failed`, mitcad#6775, as do the other commands
  of several steps that take themselves back when a later step fails:
  Mesh Section, a copy of chosen parts, Extract Contours, Insert Fixture,
  a study's infill used in Print Settings, a projection linked to the
  assembly, Convert to Unlinked Sketch Geometry, a paste with sketch
  blocks, BUILD's members along lines, frames and spacing sets, and the
  commands that show the new content they added, mitcad#6778; BUILD's
  edit of a part and its swap of fasteners, and each command of a design
  edited in place with the freezing after it, mitcad#6784; Convert Threads,
  the sheet parts' source sketch and a drawing inserted with a sketch for
  each layer, mitcad#6786; Make Body of a topology study, mitcad#6792;
  `Document::all_or_nothing`, which the sheet parts themselves, Standard
  Box, Projection Link and others run under, puts the whole state before
  the command back and computes it without the cancelled monitor too, as
  does a script run as one step, `run_script`, by
  `Document::abandon_command`, mitcad#6795), and
  the error
  says that the file needs more memory than the
  system has left. The other entries of a command array with an import run
  under the commands' guard. The replays (`import_f3d`, `import_ipt`, a
  `.sldprt` part's history), IFC and `.rvt` keep a guard that gives items up
  (mitcad#80, `mitcad_import_base::memory_guard`), which measures as often
  and looks ahead with the same code (`MemoryGrowth`, `low_ahead`;
  mitcad#1505), only from 50 % of the limit and at growth kept up over two
  measurements (for both guards, growth of memory the process holds:
  stacks only reserved count against `ulimit -d` and `-v` but are no
  growth, mitcad#7110), and cuts the definition being evaluated short instead of
  failing the import. A refusal of a model command that Open runs on the
  UI thread around its job (a new window's untitled design, the Save asked
  before the design is replaced, the window shown, the steps after the
  design is installed, a design open already shown again) is caught where
  Open asks for it (`framework/OpenSteps.hpp`, `runOpenStep`; mitcad#4335):
  the open fails as any failed open does, a window made for it is closed,
  and a refusal after the design is open is said in its message band;
  `Application::notify`'s last resort (mitcad#4281) is not reached. The
  UI test driver's `command-memory-limit <MiB>` gives the guard a limit of
  its own at a step (1 refuses every guarded command). The wait cursor is a guard of the wait
  (`app/framework/WaitCursor`, mitcad#268): restored once, by the dialog
  or at the end, logged; one left on is cleared when the window is idle.
  An open holds one guard from the file chosen until its design is shown
  (mitcad#5211): `openChosenFile` (Open…, the Projects panel, a file
  given to MitCad), `WindowManager::openFile` and `openFileBeside`,
  `MainWindow::openFile` and `installDocument` each hold it, the inner
  ones joined to the outer (`WaitCursor::Nesting::Join`: nothing of their
  own while a guard holds), so a recovery, a version, an import, a link
  or a lock handover that reaches `installDocument` alone is covered too.
  It spans the UI-thread part after the open's job (the edit lock, the
  scene, the Browser, the first fit), where no job's wait holds a cursor.
  A modal window shown while a guard holds (the job's progress dialog, a
  question) gets the arrow over it while it shows ("Wait cursor yields to
  a dialog: <class> (depth N)", "Wait cursor back after a dialog (depth
  N)"); a job's wait therefore releases its own cursor before it shows its
  dialog. The guard ends once, at the open's return, also on a failure or
  a cancel, before a failure is said.
  A change of a project (`MainWindow::projectWrite`, mitcad#8188) holds one
  in the same way until the version is recorded or refused.
  That UI-thread part lets the event loop turn (mitcad#5372,
  `app/framework/BusyTurns`): a large design's scene took seconds there,
  and Windows marks a window whose loop has not turned for 5 s Not
  Responding. From the
  old design's edit lock released until the first fit, `installDocument`
  holds a `BusyTurns::Scope`; at points where its state is whole (between
  `refreshScene`'s parts, between the bodies listed and drawn, after each
  body `OcctViewer::setBodies` draws, between the Browser's tree and its
  timeline) `BusyTurns::turnIfDue()` turns the loop once every 500 ms of
  work (`MITCAD_BUSY_TURN_MS` for tests), without the user's input and the
  sockets, as a job's wait does before its dialog: the input is handled
  after the open, in its order. Inside a turn no job starts
  (`DocumentSession::runJob` throws `ModelBusy`, the asynchronous starts
  refuse), `modelBusy()` is true (a close is refused), the session's idle
  calls, a second `refreshScene` and the in-process test driver's steps
  wait for the scope's end (`BusyTurns::afterScope`), and a body list the
  view gets is drawn after the one it is drawing, not inside it. While the
  scope holds, the 3D view draws no frame of its own and makes no pending
  fit (`requestFrame` waits for the scope's end), so the open's own fit or
  home view comes first. The Browser's first fit (`fitOpenedDesign`, the
  rows folded when they would not fit, mitcad#426) waits for the scope's
  end too: queued by `designOpened`, a turn would run it on the design
  before's rows, and the opened design would stay unfolded. Other work
  queued for "after the rebuild" that decides once must do the same. A
  turn also runs the timers that hand the window what comes from outside:
  a file or a link the system sends (`FileOpenFilter`, on macOS) and a
  later start's link (`LinkReceiver`) wait while a scope holds, a modal
  dialog shows or `WindowManager::openMustWait()` says that a design opens
  or imports or that the active window computes with no command to cancel
  (`app/framework/DeliveryWait`, mitcad#6763), and then open one at a time
  in the order they came. The scope's end logs "Event loop during open
  <name>: turned N times, at most M ms between turns" when it turned.
  The project lists' file rows ask the system's icon once per file type
  (`app/projects/FileTypeIcon`), and the Projects panel says "Reading the
  projects…" while its first read runs.
  Hover, clicks and candidate-point enumeration all suspend while a job
  owns the document; candidate probes also call model-backed command filters.
  Queries run on the UI thread between jobs; reads during a job
  are refused (`ModelBusy`), and deferred work waits for idle
  (`MainWindow::whenIdle`). Command availability refreshes requested during
  a job that owns the document are coalesced until it is idle, including
  Cloud account signals delivered during a design load (mitcad#3640).
  A user's sketch edit that comes during a job
  (Delete, Make Driven from a menu open as the job began) waits for it
  and checks its sketch, selection and dimension again
  (`SketchController::waitForModel`), and a sketch action (`SketchOp`)
  refuses rather than let `ModelBusy` out of a menu's or a key's handler,
  which ends the application on macOS (mitcad#2500). Every step of an open
  (`runOpenStep`) and each such delivery drops a `ModelBusy` in MitCad's own
  frame, before Qt's (`app/framework/ModelBusyDrop.hpp`, mitcad#6763): Qt's
  macOS frameworks are built without exception support, so the throw would
  not reach `Application::notify` there. The left button and
  Esc that come while a sketch tool's own handler waits for its job are
  taken after that handler, in their order (`app/sketch/ToolTurn.hpp`,
  mitcad#6161). A press in a sketch,
  its moves and its release (`sketch::WaitingPresses`, asked by both sketch
  controllers), and an input or a click of the drafting command line
  (`DrawingWorkspace::draftInputWaits`) wait for the job in their order and
  are taken once each; Esc or another tool drops the presses, and so does a
  view that moved meanwhile. Queued calls and timers that read the document
  go through `afterEventWhenReadable` or `onceReadable`
  (`app/framework/InputTurn.hpp`; in the drawing workspace always
  `DrawingWorkspace::afterEvent`), as a zero timer fires in a job's wait
  too, and a read that may be refused through `refuseWhileHeld` (mitcad#6114).
  What comes from outside waits so as well (mitcad#6319): the end of an
  import's process (`F3dImport::setDelivery`: the import counts as running
  and its results folder stays until the job has ended), what the Projects
  panel asks for, and the answers of a MitCad Cloud link's tasks.
  They ask `modelHeld()`, true only while a job runs that does not give way
  to a read. An entry of the
  Browser's or the Timeline's context menu chosen during a job (a
  command run while the menu was open, whose wait runs the menu's choice
  in its own event loop) waits for it too and runs once the model is idle,
  logged "Menu entry <text> waits until the model is idle" (the `Menu`
  class in `app/browser/BrowserController.cpp`, mitcad#5106): Save
  Component as Design… read the document there while a delete computed.
  A query the model
  refuses (an item no longer there) has no net in `Application::notify`:
  its reader catches the refusal or reads through
  `MainWindow::queryOrError` (mitcad#4144, mitcad#4158). What the UI must know at once during a job it
  takes from what it showed last instead: the length unit a value box
  gives a typed number when Enter closes it while a preview computes
  (`MainWindow::lengthUnit`, from the snapshot, mitcad#888), whether the
  design is modified (the title's mark). A job's wait runs the timers (a
  synchronous command's event loop, an asynchronous preview's), so a call
  put off "until after this event" that reads or changes the model goes
  through `afterEventWhenIdle` (`app/framework/IdleCall.hpp`): at once
  when no job runs, else at the job's end; a change of the edit lock waits
  so too. `MITCAD_COMPUTE_INLINE=1` runs jobs on the UI thread for
  debugging. A step of a command's end or of a tab's change that throws
  leaves none of the others undone (`endingStep`,
  `app/framework/EndingStep.hpp`, mitcad#8175), and a call at the idle point
  that throws none of those behind it. Feature previews use asynchronous jobs on both
  frontends (mitcad#634), without modal progress. So does Send to
  Slicer's bed plan while its panel is open (mitcad#1121:
  `DocumentSession::commandTaskAsync`, the job `bed plan`): keys typed
  into the opening panel stay the panel's, and its Send waits for the
  plan (`CommandDef::okWhileBusy`). A background job that gives way ends
  cancelled for its owner, also when its work had just ended
  (mitcad#7183): its completion runs while the job that took its place
  computes, so it reads nothing and asks again through `whenIdle`. The
  selection card's measurements
  outside a command are read so too (mitcad#4944:
  `DocumentSession::queriesAsync`, the job `selection card`, several reads
  in one job that gives way to any use of the document and is not counted
  by a window's `modelBusy` until it is giving way,
  `DocumentSession::readsGiveWay` and `holdsModel`; `DocumentSession::readAsync`
  is the same for a read that also gives shapes to mesh, mitcad#7715;
  the kernel's `measure` and `physical_properties` ask the job's cancel
  between a body's faces and inside them, and the faces done stay with the
  body's `Shape`, so that the read asked again goes on with the others:
  `analysis::BodyIntegrals`, mitcad#7910; all of them done, the body's
  rigid copies take them, moved, and `placed_bounding_box` keeps the box of
  each rotation a body is placed in, mitcad#8051;
  `SelectionCardReads`
  keeps the answers and drops an older selection's; what loops over the
  selection and reads the model on the way loops over a copy,
  `SelectionPasses`, mitcad#7748), the card shown at
  once with its lines' room kept and a busy mark. The window waits for them
  without a progress dialog (mitcad#6488): a modal dialog drops the keys and
  clicks on their way to the window, which wait in Qt's queue without one.
  For another job that gives way the dialog comes once the wait itself, not
  the job, has taken 400 ms. The completion of a job that gave way comes
  after the work it gave way to; when that work is a job, whose wait runs
  the event loop, at the model's idle point (`DocumentSession::finishAsync`,
  mitcad#7052). A read that stops such a
  job waits for it with the window's events running, so no read waits
  inside Qt's opening of a menu: a submenu that fills itself from the
  model as it opens (the context menus' Material ▸ and Appearance ▸) reads
  then only while no job computes the model
  (`DocumentHost::modelReadsWithoutWaiting`), else right after it has
  opened (`fillMenuWhenShown`, `app/framework/MenuFill.cpp`, mitcad#5273:
  an event loop inside the opening closed the submenu under Qt, a crash).
  A command that changes only the
  document's runtime state, never the design (a hanging Flex item's
  step, `flex.hang_step`, many times a second; mitcad#1713), is a
  runtime command (`DocumentSession::runtimeCommandAsync`,
  `CommandHost::modelRuntimeCommandAsync`): a job on the worker with
  nothing shown or done around it (no wait, progress, busy state shown,
  meshing, refresh or document query; the model runs it without a design
  change's checks). It gives way to any other job and to the UI thread's
  reads by being waited for, a few milliseconds (`yieldRuntimeJob`),
  never by a refusal. The first pending input
  starts a bounded 150 ms timer; further input does not restart it, except
  the picks of an input with `InputDef::previewOnPause` (Hole's Sketch
  Points, mitcad#7526), previewed together 500 ms after the last one, a
  click stopping the preview that computes meanwhile. While
  a job owns the document, numeric edits replace one pending action per
  field, evaluated only on idle. Structural edits form ordering barriers
  and invalidate/cancel old work; a typed (or stepped) value cancels a
  feature preview that has computed for two seconds or more (mitcad#1788),
  a quicker one and a drag's are kept. A completed numeric preview may display
  intermediate geometry, but only the latest input's result may update
  operation/target controls or enable OK. Pending values drain before the
  next job, without another debounce delay; a value of the same field
  taken at once (the model idle before the drain) empties them, so none
  puts an older value back (mitcad#636); release requests an immediate
  preview and OK waits for the latest exact result. `MITCAD_LOG_TIMING=1`
  also logs numeric queue replacement/drain counts and solid installation
  during a drag. `ManipulatorOverlay` keeps a separate continuous pointer
  value for local drawing (mitcad#637). Its snapped value alone emits a
  command input change; the marked snap position and field remain the
  committed value. An unchanged snap interval updates only the overlay,
  including while the worker is busy. A form refresh preserves pointer
  feedback for the same handle geometry; a changed placement/kind or a
  removed handle invalidates its grab. Opt-in feedback counters distinguish
  delivered moves, semantic changes, visual updates and overlay paints. A
  value sent again, after a preview of the value before it made the handles
  again, is no semantic change (mitcad#7805).
  The jobs that change what the view draws
  (opening, model commands but a sketch's own, previews) end with the
  view's meshes of the shown bodies, the previewed ones and the tool
  (`app/framework/DisplayMeshes`, mitcad#398): made on the worker as the
  view makes them, so that the view only finds and keeps them, and a
  design of large curved faces keeps the window (and live MCP, which then
  answers busy) responsive; the job's Cancel stops that meshing only, and
  the view meshes what is left (of a preview nothing, below). A face whose triangulation does not end
  does not hold the Cancel (mitcad#846): with a job's stop, the faces are
  triangulated on the meshing's own detached threads, each on a private
  copy of its face whose triangulation is moved into the face when it
  ends; once stopped, the meshing waits `MeshOptions::abandon_seconds`
  (`io::kMeshAbandonSeconds`, 2 s; 0.25 s for the triangle meshes that
  queries and jobs measure, mitcad#7292) for the faces under way and then abandons the rest, whose results are
  discarded whenever they end (`MeshReport::abandoned`). The bodies are
  then drawn with the faces meshed by then, and the view never meshes
  them itself. Such a face's thread counts in `io::abandoned_faces()`
  until it ends; a process that quits meanwhile (the application once its
  window and session are gone, `mitcad-cli`, `mitcad-geomtool`) ends with
  `std::_Exit`, as for the imports' given-up tries (mitcad#936,
  `app/framework/ProcessEnd`). Nor does such a face hold the job without
  a Cancel (mitcad#3031, GitHub #1066: a fillet preview waited 78 s for
  one): the view's meshes give each face `io::MeshOptions::face_seconds`
  (`kPreviewFaceSeconds`, 5 s, in a preview's interactive tier,
  `kViewFaceSeconds`, 60 s, in the final tier, `view/ViewTessellation.hpp`).
  A face still under way after that is late: another thread takes the
  faces not taken yet, and once only late faces are left they are given
  up as after a stop, without one (`MeshReport::overdue`), and left without
  a triangulation, as faces the mesher fails on. Such a face counts as
  failed in the meshing's status flags without its own being read, which
  its thread may still write (mitcad#3066: `BoundedMesh` does BRepMesh's
  last step, the faces' flags gathered, itself). A preview with such a face
  is computed, only not drawn whole: the last complete result stays in the
  view, with the panel's busy mark, until the refinement has the face
  (`CommandSession::awaitFaces`, mitcad#8169). Only when the refinement gives
  it up too, or is stopped by hand, is the result drawn without it and the panel
  says so ("A face of the result could not be drawn in time and is left out of
  the preview; …"). Its body is not taken for one
  meshed to the end (mitcad#7825: a solid Helix lost its side for good
  so): it stays unmarked (`Shape::display_unfinished`), drawn through its
  stand-in, and the preview's refinement, a job that any input cancels,
  gives the face the final tier's limit once. The panel's warning goes
  when that has drawn every face (`dropFacesLeftOut`). OK uses the
  refinement's meshes, waits for one under way, or meshes the face in its
  own job when none ran. A face the final tier gives up too is not tried
  again: the body is marked and drawn without it. A preview stopped
  before or in its meshing, as by the next typed value, is likewise drawn
  through stand-ins with the faces meshed by then, never meshed by the
  view on the UI thread; a stopped refinement marks only the bodies it
  finished (`DisplayUse`);
  meshes with a face given up are not stored in the result store, and a
  refinement of the meshes shown that gives one up keeps the old ones. A
  face whose triangulation throws, whatever
  the exception, is left failed and the others are meshed; an allocation
  that failed in one makes the meshing throw "triangulation: out of
  memory" (mitcad#936). All the bodies of a job are meshed
  together, in one compound per deviation they mesh with (by their sizes,
  mitcad#1275: few steps, so few compounds) (`io::mesh_all_in_place`,
  mitcad#438), so that
  OCCT meshes the faces of all of them in parallel on every core (one body
  at a time, a design of many small bodies used a core or two) and a face
  that bodies share is meshed once; should that throw, the bodies are
  meshed one by one and one OCCT fails on is left to the view. Two tiers
  (mitcad#635): a preview's bodies are drawn through stand-ins, copies
  sharing no face, edge or vertex with them (`geometry::independent_copy`),
  meshed in the interactive tier (`previewMeshOptions`: the view's
  deviation, planes through OCCT's Delabella base triangulation, about ten
  times faster on planes with many holes for the same nodes); the bodies
  themselves keep no triangulation until a job meshes them in the final
  tier: the command that commits the preview, or a refinement job (no
  model change, no undo step) once a drag ends and the inputs rest, and
  opening a design (`viewMeshOptions`: planes by the default insertion;
  mitcad#644's checked Delabella, `checkedPlaneMeshOptions`, where a plane
  Delabella leaves without a triangulation or whose triangles' area is off
  its boundary's is triangulated again by the default, was the final tier
  until a design hung in it, mitcad#846). An edit's first preview meshes
  its bodies in the final tier at once, in its own job, with no stand-ins
  and no refinement after it (mitcad#5492: the view drew a dense design's
  body twice, about 1 s each); later previews keep the stand-ins, but for
  bodies with 5000 or more faces left to mesh (`previewTier`, mitcad#6402:
  there the copies took as long as the final meshes). So a
  committed body never keeps a preview's meshes, and no job writes into a
  shape the view draws. Both tiers first take the triangulations of the
  faces a command or preview left untouched from the bodies as shown
  (`io::reuse_triangulations`: the same surface, curves, parameter curves,
  ranges and end points; nothing cached between jobs), so only the changed
  faces are meshed. A copied triangulation's nodes are moved into the new
  face's frame (a prism's top is its base's face placed by the face's
  location, a boolean's rebuilt top by its surface's, mitcad#1243), and a
  copy that does not then lie on the face (`io::triangulation_on_face`) is
  not taken: the face is meshed. Neighbouring faces meet along every edge
  (mitcad#3490, `io::torn_edges`): a meshing triangulates again a face it
  would keep whose polygon for an edge is not the edge's points as the
  meshing cut them in the end (OCCT's healer cuts the edges of a face
  whose wires cross more finely, or takes points out at a cusp, without
  outdating the faces beside them, `separate_close_wires` cuts edges after
  the healer by how far apart they are (`io::edges_apart`: a pair that
  cannot be measured counts as touching, and curves of very many pieces
  are measured by their near pieces only, mitcad#6833), and a reused
  face's polygon may be finer than its neighbour's); a restore leaves without a triangulation a face whose
  stored polygon would not meet a face the body has already (one shared
  with a body meshed in another meshing), and the meshing that follows
  triangulates it on that face's points. A committed Circular Pattern's
  fins joined to a revolved base had shown gaps at their roots, which a
  render and the exported mesh did not have; `app.fan_fin_meshes`
  (mitcad#3522) rebuilds that case with the model's commands and finds
  no torn edge after each command, the pattern's preview and its
  refinement, a fresh open, Recompute All, commits of the pattern and a
  reopen with the display cache. Opening a design with the result store
  (`meshOpenedForDisplay`, mitcad#858) first gives each shown body whose
  shape's version has display triangulations stored with the final
  tier's options its faces' triangulations and edge polygons back
  (`io::restore_triangulations`, every face checked against the stored
  one before anything is written), so a warm open meshes no face; the
  bodies meshed instead go to the store once meshed to the end
  (`io::triangulation_bytes`). A changed body, other options or another
  build of the program find none (`MITCAD_DISPLAY_MESH_STORE=0`: never).
  The open does not wait for that write (mitcad#880; a large design's
  600 MB took 11 s of its first open): its job only takes the bodies'
  triangulations and edge polygons by their handles
  (`io::capture_triangulations`, which later meshings, changes and the
  document's close leave as they were) with the bodies' versions
  (`Document::display_mesh_write`), and the window's writer
  (`DisplayMeshWrites`) turns them into bytes and stores them on a thread
  of its own after the open, a body at a time, each file whole or not at
  all. The design opened again waits for what is still queued for it;
  clearing the store or quitting drops what is queued (the next open
  meshes and stores those bodies again). `MITCAD_DISPLAY_MESH_WRITER=0`
  stores them in the open's job as before.
  A cold open meshes bodies while its recompute still goes on (mitcad#881,
  `RecomputeMeshing`; a large design meshed 23 s after a 12 s recompute
  that used one core). The open's recompute puts each shown body into a
  feed once no later feature can change it (`Document::feed_final_bodies`,
  `core/model/src/recompute/final_bodies.rs`): every feature says
  (`FeatureInfo::changed_bodies`) that it changes no body (sketches,
  construction geometry, joints and the other features that only place
  occurrences or write parameters), the bodies it names (participants, a
  fillet's, shell's or chamfer's body, a combine's target and tools, the
  bodies of a move, transfer or pattern, what the features a pattern
  repeats change), every body of its component (an operation on all
  bodies) or any body (a cut across components); a feature that made a
  component counts as changing any body; a body is final
  after the last feature that may change it, and bodies a feature makes
  are new. A body whose display meshes the store keeps is left to the
  store. A thread of the open meshes what comes in batches, each body
  through a copy that shares no sub-shape with it
  (`geometry::independent_copy`; the body may still be read by later
  features, which a triangulation in its faces would change), and hands
  the copies' triangulations over by their handles
  (`io::capture_triangulations`). After the recompute no batch begins; the
  open meshes the other bodies while the last batch goes on, and the model
  thread alone then gives each body whose shape is still the one meshed
  its copy's triangulations and edge polygons
  (`io::restore_triangulations` of a capture, checked face by face). A body
  changed after all, a batch cut short and the bodies not taken are meshed
  as before; the triangles are the same. The open's summary line counts
  the bodies meshed during the recompute, the time and the part after it.
  `MITCAD_MESH_DURING_RECOMPUTE=0` turns it off.
  A body meshed to the end by a job or given its stored meshes is drawn
  with them as they are: its drawers do not mesh (`drawerMeshes`,
  mitcad#878), where they ran OCCT's mesher over a body again on the UI
  thread whenever a face's deviation was coarser than theirs (a large
  face's bound, a large cylinder's), only to keep every face.
  `MITCAD_MESH_TRACE=1` logs each meshing's faces, phases
  and slowest faces. While a handle is dragged, Extrude also shows a
  provisional tool at once (mitcad#636; `framework/DragProxy`,
  `framework/CommandSessionProxy.cpp`, `CommandDef::dragProxy`,
  `commands/ExtrudeDragProxy`): when an exact preview is installed, its
  tool's interactive-tier triangulation is copied on the UI thread into an
  owned, immutable `ProxyMesh` (the job that made it is over and nothing
  writes into a stand-in), with the inputs it was computed from and the
  tool's placements in the design (the report's `tool_instances`, which
  also place the exact tool now). Each dragged value then changes a copy
  of that mesh on the UI thread: Extrude stretches it along the dragged
  arrow about its start (one side), its middle (symmetric) or the profile
  plane (two sides, one side only), or moves it for the start offset; only
  for distances without a taper, from the profile plane or an offset, not
  wrapped, and only while every other input is as the exact preview had
  it. The arrow's direction is taken into the tool's coordinates through
  each placement and must give the length the values say, or nothing is
  shown. `OcctViewer::setProvisional` draws it see-through amber with
  dashed edges, unpickable, hiding the exact tool meanwhile; no model
  query, no job and no worker-owned shape is involved, and the bounded
  scheduler of mitcad#634 computes the exact previews as before. An exact
  preview of the value dragged to replaces the proxy; a structural change,
  a typed value, a failed, cancelled or cleared preview, OK, Cancel and
  the session's end remove it. The automatic operation and the targets
  still follow the exact previews only. `MITCAD_LOG_TIMING=1` logs each
  update; every drag logs its inputs, proxy updates, exact previews and
  frames drawn (`OcctViewer::framesDrawn`) apart.
  Move/Copy's handles drive a provisional motion instead (mitcad#838;
  `CommandDef::dragMotion`, `commands/MoveDragMotion`): when an exact
  preview is asked for (the model idle), the command works out what its
  motion needs of the model (Free Move's pivot, the placement of the
  component the move works in) and keeps it with the preview as a function
  of the inputs. Rotate's axis and the points of Point to Point and Point
  to Position are taken from the exact preview itself: the model reports
  what `MoveSpec::resolve` worked the motion out of (the preview's
  `motion`), and `DragMotion::resolve` makes the function of the inputs
  from it, so a drag turns about the very axis the result turns about.
  Rotate's ring runs about that reported axis too (`previewReported`
  keeps it with the Axis pick it is of; `keptRotateAxis`): the model takes
  a circle's axis in its canonical direction, which may be against the
  circle's own, so the ring's sense, the proxy and the result agree.
  Move Face shares the ring (`rotateRingAxis`) and keeps its preview's
  reported axis the same way (mitcad#854: `move_face` resolves its motion
  through `MoveSpec::resolve` and reports `motion`, also when the preview
  fails); it has no provisional drag motion, since its body is not moved
  rigidly. Each dragged value then draws the exact preview's bodies
  where it puts them: a body the move moved or copied at its placement
  times the change, a body of an occurrence it places with the change
  taken into the design before its placement (`draggedPlacement`). The
  view keeps a body that is only placed elsewhere and moves its drawn
  objects (`OcctViewer::placeBody`, `AIS_InteractiveContext::SetLocation`),
  so a drag costs no model query, no presentation and no meshing. A body
  slow to draw that a change replaces is set aside rather than removed
  (`OcctViewer::parkOrRemoveBody`, mitcad#5397: erased from the context
  with its presentations and picks), and shown again from them when the
  same shape returns in the same look (a feature's edit rolled back and
  left with Esc gets the model cache's result back). While
  the handle is held and the bodies follow, the exact preview waits until
  the pointer rests for 250 ms or the button goes up; it then replaces the
  provisional placements and stays what OK commits. The exact result reuses
  the meshes too: a rigid motion of a Move or an Align places the body as a
  location on its own B-rep (`geometry::move_shape`, `Kernel::move_shape`)
  instead of a transformed copy, so its faces keep their surfaces and
  triangulations and both tiers find them meshed (the input is not changed;
  it shares its sub-shapes with the result). Mirrors, scales and mesh
  bodies are copied as before.
- **Background evaluation** of the rolled-back features (mitcad#1267,
  `DocumentSession`, `core/ffi/src/background.rs`,
  `core/model-commands/src/document/rolled_back.rs`; the log lines in
  [app/COMMANDS.md](../app/COMMANDS-3.md#background-evaluation-of-the-rolled-back-features-mitcad1267)).
  An edit before the marker gives every rolled-back feature new inputs,
  so none of their cached results fits and a marker moved forward
  evaluates each as it passes it. At the session's idle point after a
  job (no timer), with the mode idle (no command panel, no sketch), the
  marker before the end and a state no run went through yet, the session
  makes a fork of the idle document on its own thread
  (`Document::rolled_back_run`: `Document::fork` with the marker at the
  end, reporting to a monitor of its own) and runs it on a second
  `ModelWorker` at `QThread::IdlePriority` (the Utility quality on
  macOS), never on the model worker, so the user's jobs do not queue
  behind it; one run at a time. The fork shares no mutable state with the
  document: its definition and cache are copies whose results are shared
  read-only, its kernel is `Kernel::fork`'s, and the shapes both hold are
  only read by its evaluations, as by the import's forks and the
  recompute's workers. What could write into them is kept apart: every
  job first cancels the run and waits for it to stop
  (`stopBackgroundEvaluation`: the run's monitor, the kernel's long
  operations stop inside an evaluation, P7e), since a job may mesh new
  bodies that share their faces; and no run starts after a job that was
  asked to stop, whose meshing may have left bodies the view meshes on
  its own thread. The view itself, which goes on while a run reads the
  bodies, never meshes a model shape (mitcad#1553): faces are drawn from
  the meshes the jobs made (a face a job's display meshing left without a
  triangulation, one OCCT's mesher fails on, stays undrawn in its body and
  unfilled in every highlight of it, the timeline's hover and the hover
  chain included: `unmeshableHighlightFaces` in
  `app/view/ViewTessellation.hpp`, mitcad#4562, where a highlight's
  presentation had meshed it on the UI thread until the memory ran out;
  also once the body is hidden, as the view keeps the bodies that left it
  with such faces, weakly, in `UnmeshableBodies`, mitcad#4652; the
  hover's highlight of one face or edge meshes only what its object may,
  `limitPartMeshing`, mitcad#6083),
  and every line (a body's edges in every visual
  style, highlights, the hover, the hover chain) from detached copies of
  the edges (`app/view/ViewEdges.hpp`, mitcad#1633): new edges on the same
  curves, made when a body is shown and dropped with it, each with its
  polyline cut at 0.001 mm and at most 4° a step, whatever the body's
  size; another place of the same shape (an occurrence, a pattern's copy)
  shares them, a new shape takes the copies of the edges it shares with
  the bodies set aside (mitcad#5492: a feature's edit rolled back and
  previewed keeps most edges), and the copies of the edges on the same
  curve, frame and range that a body still kept has, from any thread
  (`ViewEdges::forBody`, mitcad#5609: a model's operation works on a copy
  of its input's topology that keeps its curves, so each state's body has
  edges of its own on the curves of the state before, which found by their
  data matched none); the bodies a command's or an edit's first preview's
  job meshed get their copies in that job, after the meshing
  (`prepareEdgeCopies`, `app/framework/DisplayMeshes.hpp`), and the view
  takes them instead of making them on the window's thread
  (`ViewEdges::takeForBody`); a body's smooth seams are judged edge by
  edge on all cores, and each step of its copies (smooth seams, the walk
  with the copies found by their curves, the copies made, the compound
  drawn) is timed in the log (mitcad#5649), and a mesh body's display copy, found by the shape's data
  in an index that keeps none of them alive (`app/view/SharedByShape.hpp`,
  mitcad#4664: a walk over every body shown for each body drawn made
  showing a design of about 12,600 bodies quadratic); a highlight of a body's edge takes the body's copy, so that it
  lies on the line it highlights, and the hover's owners draw their face
  or edge so too. The dashed lines a selected feature's hidden faces are
  drawn with are drawn once ahead, a segment far below a pixel for one
  frame after the view's first frame (`OcctViewer::warmLooks`,
  mitcad#5714): a look drawn for the first time makes its shader program
  in that frame (about 0.13 s with a software renderer), which fell on
  the double-click that edits a feature from the timeline. Smooth seams (mitcad#1773,
  `geometry/include/mitcad/geometry/smooth_seams.hpp`: an edge with the
  same face on both sides, or between two pieces of one face on one
  surface, by OCCT's surface or the faces' names without their `#k`
  wherever these stand, where the normals agree within 0.01 rad; pieces
  on provably different analytic surfaces, a sweep's cylinder and torus,
  are not one surface, mitcad#2148, nor an analytic piece beside a
  free-form one or two free-form pieces whose curvatures across the edge
  differ (a sweep along a line and a tangent spline, mitcad#5959,
  `different_piece_surfaces`);
  an edge of a face without a surface is
  never one, mitcad#3047, as OCCT's continuity test reads both surfaces
  unchecked) keep their copies but are left out of
  the drawn lines in every style and out of the edge selection
  (`dropSmoothSeams`), so no line is hovered where none is drawn;
  `model_render`'s raster leaves them out by the same rule
  (`Mesh::face_surfaces` from `Kernel::face_surface_groups`, the
  geometry's `smooth_surface_groups`, and the seam copies' normals).
  Plates draw bodies no job meshed through a copy, and the
  section clips made on the UI thread clip detached copies
  (`prepare_clips`); an edge highlight that meshed the body's own edge
  there damaged the heap under a run's join
  (`tools/ui-view-mesh-writes-test.sh`). What the view does mesh on its
  thread is its own: sketch profiles, sketch curves and datums are built
  there anew from the model's numbers (`Document::profile_shape`, the
  sketch and datums queries) and handed to no model thread (mitcad#1586,
  the test's driver check `expect-view-own-shapes`). The profile faces a
  refresh has not kept are built on all cores from copies of those
  numbers (`Document::prepare_profile`, `PreparedProfile::build`, which
  read no document; mitcad#5257) and taken by the UI thread once all are
  built. A shown sketch's entities stay one pickable object each, displayed
  in a mode that draws nothing (`SketchEntityShape::kBatchedMode`); a few
  batch objects per layer draw their lines and markers, and those of their
  copies through the bodies, grouped by look (`app/view/SketchEntityBatch`,
  mitcad#5257). The UI thread also uses all cores for the view's own
  sketch shapes, waiting for them: new entities' objects, polylines, curve
  styles, point marker images and picks, and their copies through the
  bodies (`OcctViewer::setSketchEntities`), new profiles' meshes
  (`OcctViewer::setProfiles`), the lines the batches draw
  (`SketchEntityShape::prepare`) and the changed batches' groups
  (`SketchEntityBatch::build`, mitcad#5392), each task writing its own
  edge or object only. New entities, and copies, drawn alike share one
  style in blocks of 128, a block being one task's
  (`SketchEntityShape::shareStyle`, mitcad#6489); one restyled later first
  gets a style of its own (`SketchEntityShape::SetColor`, `SetWidth`), so a
  change of an entity's aspects goes through those. A pass over every object's picks
  (`OcctViewer::activateAllPicking`) leaves the sketch entities as they
  are while the kinds it takes include sketch curves and points as at its
  last pass and the pixel ratio is the same; only those whose picks carry
  a priority of their own (construction curves, text outlines) go
  through it again (mitcad#5392). The view's maps by object (pick info,
  sketch entity looks, copies through the bodies, halos) and the sketch
  entities' keys are hashed (mitcad#5392); none is read in an order of its
  own. A sketch picked whole is highlighted from the shapes the
  view shows of it (`MainWindow::m_sketchDisplay`) while the document's
  revision is the one `showSketches` read them at (a component's sketch
  too, at the occurrence and placement it was drawn at, its shapes placed
  already: `MainWindow::shownWholeSketch`, mitcad#5833), its lines and picks
  made on all cores (`WholeSketchShape`, mitcad#6489), and sketch mode reads
  and loads the edited sketch once for its entry and its refresh
  (mitcad#5335), a dense one from the last refresh's answer
  (`DocumentSession::keptRead`, mitcad#6489). No whole definition of a sketch is read on its way into
  sketch mode (mitcad#5910): the selection card's and the tooltips' "On: …"
  line reads the `sketch_plane_def` query (where the sketch lies, without
  its entities) once per change of the design, the card's summary of a
  sketch reads no definition (no panel edits a sketch), and a double-click
  on its row takes its type from the snapshot; with `MITCAD_LOG_TIMING`,
  a `feature` query of a sketch is logged ("Timing sketch definition
  read"). A sketch whose inputs are the last build's (uid, frame,
  face, entities, texts) takes that build's entities whole from its
  `SketchShapeCache`, and an object whose active pick modes are already
  the ones wanted keeps them (`OcctViewer::activatePicking`). A new
  sketch entity whose kind is picked takes its pick width and a
  construction curve's pick rank with its picks on all cores, as
  `activatePicking` would give them, and is then displayed with its one
  pick mode without going through `activatePicking` (mitcad#5636). The
  Browser's datum
  hover reuses that query's geometry even for hidden datums, drawing only
  the hovered plane, axis or point as primitives in the immediate Browser
  hover layer, without a model read, meshing or a selectable item
  (mitcad#4506). A selected profile's
  face (`MainWindow::itemShape`) is kept and given again while the
  model's stamp of what it is built from (`Document::profile_stamp`: the
  sketch's frame and the region's pieces, hashed) and the sketch's surface
  stay the same, so that a command's arrow, highlights and Cut Targets do
  not build and check a detailed profile anew on every typed value
  (mitcad#2719); the stamp is kept in the model per sketch evaluation as
  the `profiles` hashes are, and a reference that means one region
  stamps it with that region's `profiles` hash, which the roll's job
  kept (mitcad#5714); sketch curves and
  projected curves get their polylines with the same parameters as the
  bodies' lines, so that a projected curve lies on the edge under it
  (`tools/ui-edge-mesh-test.sh`). A command or a sketch that
  opens cancels it at once
  without waiting (`cancelBackgroundEvaluation`). When it ends (or a job
  stops it), the document adopts what it evaluated on the session's
  thread while no job runs (`Document::adopt_rolled_back`): only when its
  definition is still the run's (the marker aside), the features nearest
  the marker first, and no more than the memory cache's budget leaves
  beside what the document's results hold; the fork goes before the cache
  is trimmed, since it holds every result it was made with. Versions are
  fingerprints, so an adopted result of another state could never be
  taken wrongly; the check only keeps memory from results never used. A
  feature that fails in the run is not reported (failures are not
  cached), and each run logs one line at its end (and one as it starts).
  `MITCAD_BACKGROUND_EVALUATION=0` turns it off. Not yet: the fork has no
  result store, so it
  evaluates what a marker move could have read from the store, and OCCT's
  own thread pool inside an operation is not lowered with the thread.
- **Export on Save** (`app/files/ExportOnSaveWriter`, mitcad#7241): the STEP,
  STL and 3MF files of a save are written on a third `ModelWorker`, so
  neither the save nor the next model job waits for them. The UI thread
  takes the copy right after the design file was written:
  `Document::fork_for_export`, a fork whose bodies are copied with their
  geometry (`independent_copies`), since an export meshes the shapes
  it writes and the view and later jobs read the document's. One run at a
  time and one save waiting, the newest; a run is stopped by its monitor at
  closing (Skip). A document whose saves write nothing never makes the
  writer.
- **macOS computation scheduling** (`app/platform/macos/MacWork.mm`,
  through `MacChrome.hpp`, mitcad#556): model and section workers set
  `QOS_CLASS_USER_INITIATED` on entering their thread loops. Before either
  worker starts, the application explicitly sets that class on every
  thread of OCCT's default pool through a launcher job, so display meshing
  and parallel sections use it too. This starts the existing pool earlier,
  without changing its size or the calling UI thread's class; it does not
  depend on pthread QoS inheritance. Autosave writes, texture-folder scans
  and result-store garbage collection use `QOS_CLASS_UTILITY` for each
  task, restoring the shared thread's class when the task returns or
  throws. Result-store writes remain synchronous model work, with the
  model worker's class.
  Each model job and section round holds an `NSProcessInfo` activity;
  rendered-view and final-render clients hold one while their render
  session runs, and the windowless render worker holds its own until its
  renderer is destroyed. RAII and process-exit/error handlers end them on
  completion, cancellation and worker failure. The activity option is
  `NSActivityUserInitiatedAllowingIdleSystemSleep`: it prevents App Nap
  while permitting normal system idle sleep. `NSActivityLatencyCritical`
  is deliberately omitted because it requests high-priority I/O intended
  for audio/video recording, without evidence rendering needs it. Native
  tokens and scheduling calls stay in `platform/macos/`; other platforms
  use inline no-ops. Qt remains the default macOS UI.
- **Section Analysis off the UI thread** (`app/framework/SectionWorker`,
  `app/MainWindowSection.cpp`, mitcad#438): the clips of the bodies shown,
  their meshes for the view and the panel's area and length run as rounds
  on a thread of the section worker's own, not as model jobs: the model
  prepares what a round needs while the document is idle
  (`Document::prepare_clips`, `prepare_query`: the bodies' shapes, the
  planes in their coordinates) and the round works it out without the
  document, so the window stays responsive (no progress dialog, input
  taken, the view drawing what it showed) and the result is shown on the
  UI thread when it is ready. One round runs at a time: a newer plane
  stops the running round through the geometry's cancel and replaces those
  waiting, so no stale result is shown and nothing piles up; the
  measurement waits behind the view's round (since mitcad#3408 it is
  prepared and queued at once, and the worker starts it before the
  view's result is drawn on the UI thread, so the numbers no longer wait
  for the redraw; they still arrive after the view's update). During a
  drag of the panel's handles (mitcad#3662) a newer plane does not stop
  the View round that runs: it lands as the drag's frame and the newest
  plane is cut next, and the measurement waits until the view has caught
  up; when the handle is let go, a round of a plane the drag passed gives
  way to the plane dragged to and is never drawn (mitcad#4530), also one
  that lands before the panel's answer for that plane (the release ends
  the drag at once, `CommandHost::endSectionDrag`, mitcad#5028). A round's
  new clips are marked as meshed for display once its meshing has run to
  its end (mitcad#4530, as a job's bodies), so the view draws them and
  their caps from those meshes and never meshes them on the UI thread, a
  face the round's meshing failed on left undrawn; the bodies' section
  copies go when no section is shown any more. A round
  never reads a sub-shape
  of a body the UI thread draws: what it works on is detached when it is
  prepared (`Kernel::detach_all`: copies that share no face, edge or
  vertex with the bodies the plane may reach, and of the others only the
  box they keep), so the view's meshes, a clip the UI thread makes itself
  (Hide Above Sketch only) and a model job, which write into the bodies'
  sub-shapes, may run beside a round. The clips of the plane last clipped
  are kept (by body, shape and placement), so the bodies shown again at
  that plane are not clipped again. The panel's measurement is an
  inspection's `laterQuery`, answered through `CommandHost::measureLater`
  (at once, as a query, for other hosts).
  Since mitcad#3086 the UI thread never clips or meshes for Section
  Analysis: a body the kept clips lack (a new plane, a body changed or
  shown) is drawn as the kept clips have it (an older plane's clip) or
  whole, and `MainWindow::catchUpSection` starts the round that brings it
  once the model is idle; a round that cannot be prepared leaves the
  bodies whole with its error. A View round also works out each body's
  caps, their area and their hatch at both angles with its clips
  (`framework/SectionPreview.hpp`'s `sectionCapsOf`), so the view only
  puts them together by component. A model job runs beside the rounds
  instead of stopping them: a View round's clips are kept by the shapes
  they cut, and a measurement whose design revision changed meanwhile is
  made again. The detached copy of each body is made once and kept with
  it (`geometry::Shape::kept_section_copy`, with copies of the body's
  display meshes), and each round clips a copy of its own of it on the
  worker, so the faces the plane leaves keep their meshes; the clip takes
  the body's kept box (`analysis::clip_in_box`) instead of measuring the
  optimal box of every face again. Placements of one body that the plane
  meets alike share one clip, one mesh and one section (mitcad#8164,
  `first_alike` in `core/cpp/bridge/analysis.cpp`). Until a late round
  lands, the view clips the bodies drawn at the section's plane with a clip
  plane of the graphics card, without caps (`OcctViewer::setSectionStandIn`,
  `MainWindow::showSectionStandIn`;
  `app/command-notes/section-stand-in.md`). The faces, edges and vertices a clip
  leaves have the names of the body's own they are pieces of, taken from the
  boolean's history (`name_as_pieces`, `Shape::set_clipped_names`,
  mitcad#6991), not names derived anew from the clip's faces, whose numbers
  would count the pieces.
- **Insert an open design** (`app/files/MainWindowOpenDesign.cpp`, mitcad#1172):
  `insert.open_design` lists the other live `WindowManager` documents by stable
  window handle. The shared Qt combo and dialog also use the native macOS
  adapters. A modified or unnamed source asks to save through its own controller
  before `insertComponent(path)` reads the saved file and asks Linked/Copy. The
  original destination is retained through source activation and save dialogs;
  QPointer and registry checks reject closed owners. Self references are excluded
  by document identity and `sameFilePath`, including aliases. No document model
  or undo history is transferred between windows.
- **Document windows** (`app/WindowManager`, mitcad#1172): one process owns
  several `MainWindow`s, each retaining its own `DocumentSession`, worker,
  command, selection and undo history. The manager assigns stable UI window
  handles, tracks the active document, canonicalizes open paths to avoid
  duplicates, and routes New/Open either to the empty Untitled window that
  MitCad made itself (at launch, or after the last design closed) or to a new
  document; an empty design made with New Design is kept (`reusable`,
  mitcad#6295). The optional current-window preference retains replacement.
  Frontends subscribe to `windowAdded` and provide presentation through
  `setPresenter`; document frames never move model state between owners.
  Accepted closes unregister the document before deferred widget deletion;
  Quit applies each document's existing save and lock guards in order, and
  a cancellation stops it. The last closed document ends the process.
  Closing a design rather than its window (a tab's ×, File › Close,
  `closeDesign`, mitcad#2142) closes the last design to the Start page:
  the window keeps an empty untitled document marked as no design
  (`MainWindow::hasDesign`), which New and Open reuse. Launching on the Start
  page begins in the same no-design state (mitcad#5671). With the
  `documents/quitOnLastClose` preference it closes the window and so
  ends the process. While another window shows the Start page with no
  design, closing the last design closes its window instead, so that no
  second Start page is left in a tab (mitcad#3821). `openFile` brings a
  design that is open already forward with its Start page left, opens a
  design that is being opened only once (a double click), lets a window
  with no design or an empty untitled one that is busy finish before it is
  reused rather than opening a new tab beside it, and after a failed or
  canceled open in a new tab presents the window it was asked in.
  Devices that a process can hold only once are the
  application's, not a window's: the 3D mouse has one
  `SpaceMouseConnection` for the process (mitcad#2297), shared by every
  design's `SpaceMouseController`, its input going to the design that
  `activeWindowChanged` made active last (app/COMMANDS.md, 3D mouse).
- **Document owner** (`app/framework/DocumentSession`): owns the Rust
  document, model worker, active command, selection, mode and file/recovery
  state. `MainWindow` retains reference aliases for existing workflows.
  Queries are allowed only while idle; a cached snapshot remains available
  during computation. The native command presenter uses asynchronous jobs
  and callbacks on the UI thread. Input changes invalidate pending previews;
  cancel waits for the worker, restores the native command checkpoint's
  definition, saved state and exact undo/redo history, then releases it
  before the session finishes. Legacy workflows keep their existing
  synchronous wait presentation through an injected handler.
- **Assistant setup** (`app/mcp/ConnectAssistantDialog`): one discoverable
  dialog configures local clients without owning a model or changing undo.
  A Rust TOML planner preserves unrelated config and comments; supported CLI
  registration runs on a private copy before an atomic, backed-up update.
  MCP Bundles contain a standalone native launcher for the installed bridge.
  Initialized client labels are UI metadata, never authentication identities.
- **MCP** (`core/mcp`, `core/ffi/src/mcp.rs`, `app/mcp`): the live
  application profile exposes `document_list`, `model_query`,
  `model_command`, `model_export`, `model_reference`, `document_save`, `document_open`, `document_new` and the application's
  own `ui_state`, `ui_log`, `ui_screenshot`, `ui_select`, `ui_command` and
  `ui_camera` against the
  target window's actual `DocumentSession`; `cloud_publish_suggest`
  (mitcad#2609) fills the Start page's open MitCad Cloud publish form, not
  the document (`app/cloud/PublishSuggest.*`, `StartPage::fillPublishSuggestion`), and `feedback_refine`
  (mitcad#2626) Help › Send Feedback's open form with a refined wish
  (`app/report/FeedbackRefine.*`, `ReportCenter::refineFeedback`; the
  form is not modal so that the chat takes input beside it, and the
  agent's instruction is the guide `feature-request` of `core/mcp/guide`). One process listener routes
  optional document handles through `WindowManager`; omitted handles use
  its active window, while chat markers retain their owning document
  (mitcad#1172; mitcad#265, `app/MainWindowMcp.cpp`,
  `app/MainWindowMcpUi.cpp`). Save As (`document_save` with a path) and
  Open reach only the folders for designs (`app/mcp/AgentFolders`:
  Preferences › AI Assistants, `--mcp-folder`; none by default, mitcad#402), live
  mode's counterpart of headless mode's workspace. `document_new`
  (mitcad#1266) makes an empty design there, in the current project (its
  `new_design`) or untitled, in a new `MainWindow` beside the caller's,
  never in place of one; the listener then sends the client's omitted
  handles to it, and a chat agent may use the designs it made beside its
  own. Replies that move the
  view (`ui_camera`, `ui_select`'s reveal, `view.*` commands) end the
  view's animation and any pending fit first (`OcctViewer::settleCamera`,
  mitcad#405), so their camera and the next screenshot agree. Each
  connection has a Rust `LiveSession` for protocol state and a pending request; it owns no detached document. The
  FFI prepares a validated tool and wraps its completed result. What MCP
  allows follows each command's and query's class in the model's API
  (`core/model-api/src/classes.rs`: model, file IO, remote, internal),
  with a narrow headless exception: `import_print_profile` and
  `import_slicer_presets` remain file-IO commands, but the workspace backend
  permits their design-only form. It snapshots every selected and inherited
  source through the workspace's canonical path checks before any array
  entry runs. A caller-supplied Rust reader then feeds the ordinary import
  logic from memory; installed slicer discovery and print-library reads are
  excluded. Preparation shares the command memory guard and one call-wide
  limit of 4,096 file reads, 4,096 directory entries and 64 MiB of source
  bytes plus expanded preset snapshots. Document-aware stored-font checks
  still apply. Live mode keeps the file-IO refusal.
  The read-only `design_review` query lives in the
  Rust model API and reports stable rules with guide topic/anchor links.
  Print checks reuse the existing analyses and the effective printer of
  the selected body's shown placement. Both MCP profiles collect direct
  command targets and reuse the same query for at most three short hints;
  `hints: false` avoids that query. No new geometry or undo step is created.
  Commands follow the ordinary window workflow and run
  on the same model worker; in an open sketch its own commands go through
  `SketchOp` as the user's would, and an agent's undo steps are labelled
  "(agent)". Queries are refused only while the model computes (a busy
  result with when to retry); a command panel, drags, dialogs and edit
  locks guard model commands, and replacing the document invalidates its
  handle. `ui_command` runs registry commands through the panel's own
  actions (`CommandSession::scriptInputs`) and closes any modal dialog it
  opens (`mcp::ModalGuard`); a dialog already open waits for the user, and
  the refusals and `ui_state`'s `dialog` name it (`mcp::dialogRefusal`,
  mitcad#1725); `ui_log` reads a ring of the application's log
  lines (`mcp/LogRing`). The agent indicator (`mcp/AgentIndicator`,
  mitcad#710), beside the project indicator, names the initialized sessions
  and can disconnect them. A listener binds only
  to IPv4 loopback on an allocated port; a private per-user discovery
  record supplies an instance ID, the process id and authentication token;
  records of processes no longer running are skipped and removed
  (`mcp::processRunning`, mitcad#437).
  `mitcad-cli mcp --connect` discovers and authenticates a running instance,
  then bridges standard MCP stdio to its JSON-lines socket without exposing
  the token on stdout. Bridge EOF leaves the GUI and unsaved document open.
  `--no-mcp` disables the listener. The separate headless `--workspace`
  mode retains its own documents and confined file tools ([mcp.md](mcp.md)).
  In both, a `model_command` is an error only when it is refused or a
  feature it added or edited fails; the model's `failed_features` (each
  failed feature, `edited`, `new`; `core/model-commands/src/document/command_outcome.rs`)
  go to the top of the result, and `mitcad_mcp::command_outcome` decides
  for both profiles (mitcad#401). A `model_command` takes an array of
  commands (one undo step; a refused entry undoes the earlier ones; an
  entry takes what an earlier one made by name, `"as"` and `{"ref"}`,
  checked and replaced by `core/mcp/src/array_refs.rs` for both profiles,
  mitcad#1897) and answers with what it changed, compared in Rust
  (`core/mcp/src/changes.rs`: snapshots before and after, the shape
  versions of the `bodies` query, `recompute_times`); the live
  `model_export` writes into the folders for designs with the headless
  server's command and checks (`Document::mcp_export_plan`), and
  `ui_screenshot` returns an MCP image block (mitcad#689) within a
  caller-selectable encoded-image budget, `max_bytes`
  (`app/mcp/ScreenshotBudget.cpp`, mitcad#1188).
- **Chat panel** (`app/agent`, `core/mcp/src/chat.rs`, mitcad#947,
  [ai-chat.md](ai-chat.md)): the user's own agent through its own native
  interface, one class per agent behind `agent::ChatAgent` (Claude Code's
  print mode with stream-json, `agent::ClaudeCodeAgent`; Codex's app server
  with JSON-RPC, `agent::CodexAgent`, the bridge given as the thread's
  configuration overrides); the process, its lines and its ending are
  their base class's, `agent::ProgramAgent`. The built-in agents receive the live server's
  instructions and the compiled guide index before the first message:
  Claude Code through an atomically written file in the chat data folder
  and `--append-system-prompt-file`, Codex through the thread's
  `developer_instructions` configuration, and API agents in their system
  prompt. The guide index comes from `core/mcp/src/guide.rs`, so changes to
  its topics reach all three paths from one source. The agent's
  only tool source is the live server of its window, through the installed
  bridge with the chat's marker (`mitcad-cli mcp --connect --chat-session`);
  the listener asks the panel (`mcp::ChatGate`, `agent::ChatController`)
  before each call of that connection and holds it, and that connection's
  next requests, while a card waits for the user. The conversation reads
  the undo depth and the document's revision around the agent's calls and
  merges a message's steps into one (`merge_undo`) unless the user changed
  the design meanwhile. The history is a JSON Lines file per design in the
  user's data folder (a message's pictures are counted, never stored).
  Pictures the user attaches (mitcad#3312) wait in the panel and go
  through `ChatController::send` as `ChatAgent::Picture`s with their real
  media types; their limits and types are Rust (`chat/pictures.rs`, the op
  `pictures_check`), checked when attached and again in each stream.
  WebP, SVG and PDF references (mitcad#3550) are made into PNG or JPEG
  pictures in the panel before that (`agent/ChatReferences.cpp`: Qt's
  WebP plugin, Qt SVG, Qt PDF where the build has it), within the limits
  and the PDF page choice of `chat/references.rs`. Qt's WebP plugin reads
  40 bytes before it accepts a file, so a whole WebP file shorter than
  that (by its RIFF size) is given to it followed by zero bytes, which
  libwebp never reads (`webpForPlugin`, mitcad#5589). Save
  Conversation to Model (mitcad#3289) copies the current conversation
  into a single-file design's `conversation` field
  (`mitcad_model::file::conversation`), which the model keeps beside the
  definition like the preview and never writes in a project's form; the
  version history (`core/vcs` recording, `ProjectRepo::push`) and MitCad
  Cloud's uploads (`core/cloud/src/workcopy.rs`) take it out of a design
  file's text or refuse to send a version that holds one. A
  thumbnail's menu (mitcad#3438) hands a picture to the window, which
  opens Add To-do or Image Reference with it; the panel's OK is the
  model command and its one undo step, as for a file chosen there. What
  does not need Qt (the agents' streams as panel
  events, command lines, the approval policy, the undo merge, the history
  format, the tool calls' group rows, Codex's whole JSON-RPC exchange) is
  Rust, reached through
  `agent_chat` requests and `ChatStream` (`feed_line`, and `control` for a
  protocol with state of its own: its events include the lines to write).
  The panel is Qt in both layouts (a `FloatingLayout::Anchor::Right` card,
  a dock). The AppKit frontend (mitcad#1075) shows the same panel, its Qt
  widget hidden, through the presenter bridge in a card of its own
  (`platform/macos/NativeChatCard.mm`, placed by `NativeMacWindow`): the
  panel says when it changed (`ChatPanel::contentChanged`) and is told
  when it is shown (`setPresented`); its message field's keys come from
  the AppKit text view (`NativeTextEditorCommands`).
- **Logging** (`app/mcp/LogRing`, `app/framework/DebugLog`, mitcad#269):
  one message handler for the whole run, installed by `main()` after the
  UI test driver's and passing every message on to it: a ring of the
  newest 5000 lines (live MCP's `ui_log`, the problem reports) whose sink
  is the debug log. That writes the lines to a file while it is switched
  on (Preferences' Diagnostics page, `--debug-log [FILE]`, `MITCAD_DEBUG_LOG`),
  with a header (version, build, system, graphics, command line, design,
  switches), flushed every second and at each warning, rolled over at
  20 MB, the folder kept to 10 files and 200 MB.
- **Imports** run in a separate process (`mitcad --import-worker`) so a
  kernel crash or hang only kills that process. Nothing of an imported
  file is read in the application's process (mitcad#922): the listings
  asked before the import (the documents an `.f3d`/`.f3z` design refers
  to, a building project's linked models) run in that process too
  (`--list-references`, `--list-links`), behind the progress dialog, and
  a reader's fault there fails the import with "the import process
  stopped" instead of ending the session. A design file of another
  format imported into the open design as a component (mitcad#1894)
  goes the same way: the worker writes the imported design, and the
  application inserts that design file with `insert_component` (a copy,
  or a linked file saved in the project), so the open design never runs
  a reader either. The parsing queries that do
  run in the application (`dxf_info`, `svg_info`, the DXF and SVG
  inserts, the print settings' read) run their reader through
  `reader_guard::catch_panic` (core/model-base), which turns a panic into
  the query's or command's error instead of an abort at the bridge. The worker hands the
  import's evaluation back in a result store of the import's own (every
  result a store takes, `hand_off_results`); the window reads the
  imported design with it, restoring those results rather than
  evaluating every feature a second time (mitcad#413). Stop keeps what was
  imported (the worker reads `stop` on stdin); Cancel kills the process.
  The `.f3d` import's one question (keep the imported bodies that match
  the file's on a retry on its stored bodies, or replace them; mitcad#283)
  goes through the job (`RecomputeMonitor::ask`): the worker prints it
  (`import-ask`), the window asks the user and writes the answer to its
  stdin. Items whose results deviate from the file's (mitcad#379) are
  asked about after the import, with the design in the window (so that a
  row can select its faces): the items the user keeps parametric make the
  window run the worker again with the same options and
  `accept_deviations`, and the new document replaces the first.
  Inside it, the `.f3d` and `.ipt` imports guard their memory themselves
  (mitcad#80, mitcad#60): low on memory, they give up definitions and
  finish with the file's bodies rather than end the process. The IFC
  import (mitcad#273) stops before its next element and reports the rest
  as not imported.
- **Rendering** (`app/render/`, in every build since mitcad#141; the
  configure stops without the prebuilt Cycles and Open Image Denoise):
  View > Rendered shows the visible bodies path traced by Cycles in the
  render worker `mitcad-render`, an executable of its own next to
  `mitcad`. Only the worker links Cycles and its libraries (Embree, Open
  Image Denoise, OpenImageIO, OpenColorIO); the application links none of
  them and offers View > Rendered when the worker is installed. A worker
  the user built (an OptiX one, which MitCad never ships, mitcad#1332)
  can be picked in Preferences; the shipped one is its fallback. Commands
  go over its stdin and stdout as JSON lines (its first line names its
  protocol version, which the application checks); frames come back
  through anonymous shared memory (a `memfd` whose file descriptor goes
  over a Unix socket; a named `QSharedMemory` on Windows), which cannot
  outlive the two processes, and become the 3D view's background, under
  OCCT's overlays, which the bodies' depth hides as in the shaded view
  (the image is a layer over the bodies, under the overlays). The worker
  follows the view's camera and size and gets scene updates written while
  the model is idle: every body by id with its mesh's content hash,
  placement and material, and only the meshes it does not hold (glTF), so
  that a change sends only what changed; and the document's render
  settings: the environment, the background's visibility, the ground and
  the user's lights as an `environment` command; the exposure, the view
  transform and a background colour are applied by the application when
  it shows a frame. Frames have two planes: the bodies' light over a
  transparent ground, and the ground's shadow catcher factors per colour,
  which multiply the background behind it (shadows, coloured reflections;
  mitcad#54). Only `CyclesRenderer.cpp` includes Cycles (C++20); the rest is
  C++17 ([rendering.md](rendering.md)). The worker renders on the CPU or
  a GPU (mitcad#50: Cycles' CUDA, HIP and oneAPI devices, which the Linux
  and Windows releases ship, mitcad#202, mitcad#7165; Metal on macOS): the
  device is a per-machine setting
  (Preferences > Graphics, the user's settings), sent as the worker's
  first command; a device that is not there or fails hands over to the
  CPU, which renders the same scene and says why (`RenderDevices.cpp`).
  If the Automatic choice's executable worker exits after its protocol
  handshake, the application tries a new CPU worker once and shows a warning.
  It sends the current camera, frame memory, environment and scene again so
  the view renders without further input (mitcad#2686).
  An exception that escapes one of the renderer's threads ends the worker
  with words (`RenderThreadGuard`); its log line records the render device,
  the stage Cycles reached, Cycles' memory in use and the computer's free
  memory, and Help > Send Feedback's diagnostics carry the last one.
  The final render (Render Image, `mitcad-cli render`, mitcad#48)
  runs the same worker in a batch mode on a job file (scene, environment,
  camera, output settings): it writes the image file itself (PNG and
  JPEG with the view's exposure and view transform, OpenEXR as linear
  light) and reports progress and previews on stdout; the application
  stays usable and can cancel it.
- **Sheet metal** (mitcad#210, `app/commands/SheetCommands.cpp`): the SHEET
  METAL group's commands keep no sheet model of their own. A pick on a sheet
  body is a face or edge named by its material domain; the model's
  `sheet_reference` and `sheet_seam` queries turn it into the semantic
  panel, bend, boundary or corner the definition stores. The browser lists a
  sheet metal body's rules and Flat Pattern from `sheet_bodies`; a Flat Pattern
  shown flat replaces the body's display with its developed solid
  (`analysis_shape` `flat_pattern`), and its DXF is written by the model from
  the evaluated outline (`export_flat_pattern_dxf`, [sheet-metal.md](sheet-metal.md)).
  Bend relief authoring supports Rectangular, Round and Tear (the model's
  `slit`, mitcad#4052: a slit of the smallest clearance a sound body
  holds, one cut line in the Flat Pattern). The model still evaluates
  saved Tear bend reliefs (`tear`) as legacy slots with their existing
  curve references. The Corner Relief feature has its own Tear shape.
- **Updates** (`app/update/`): see [updates.md](updates.md).
- **Web pages** (`app/web/`, mitcad#423): a design as one self-contained
  HTML file, since browsers block module scripts and `fetch()` from
  `file://`. `WebGlb` writes the visible bodies as a binary glTF file in
  the design's unit and frame (Z up, as the model; the viewer turns the
  data's `up` itself): one node per placed body (`n1`, `n2`, …; the
  component tree in the page's data names them), each body meshed once on
  a copy of its shape (`io::triangulate`, the export's tolerances), the
  appearances as metallic-roughness materials with their texture images
  inside and texture coordinates by the rendered view's projection (a
  mesh's own where its appearance lays the image by them, mitcad#1862).
  `WebPage` adds the data (units, tree, named views, Home) and inlines it,
  with the viewer's `viewer.js` and its modules as `data:` URLs of an
  import map, into the viewer's `template.html`; the viewer's files are Qt
  resources (`:/web-viewer/<repository path>`). `writePage` reads the open
  design through `CommandContext` (Export › Web page, on the UI thread
  while the model is idle); `writePageOfFile` loads a design file without
  a window (`load_design`, links followed, computed with the result
  store) and may run on any thread.
- **Component from Web** (`app/webbrowser/`, mitcad#1579): the only part
  of the application on a web engine, the Chromium Embedded Framework, in
  the web browser component: a package of its own (the module
  `mitcad-webbrowser`, CEF's subprocess helper and runtime) that MitCad
  downloads on first use, verifies against the signed update manifest
  (`BrowserComponentInstall`, the bridge's `update_browser_check` and
  `update_verify_browser_download` in `core/update`), installs in the
  user's application data (on the thread pool, `installDownloadedPackage`,
  mitcad#6292) and loads at run time; never in the installers.
  The module links Qt and CEF only and asks the application for the rest
  through `ComponentBrowserHost` (the import, the bridge's zip reader,
  dialogs, menus, sizes, colors, folders), whose `kComponentBrowserAbi`
  both sides check. CEF runs windowless, its loop pumped from Qt's (when
  CEF asks, and besides every 30 ms while it works, slowing to once a
  second while nothing happens, so that a page at rest and a closed
  window's hidden browser cost almost nothing; on Linux the engine's idle
  glib source, which kept Qt's main loop from ever waiting, is taken off
  the main context after the engine starts, `webbrowser/cef/CefMainLoop.cpp`;
  mitcad#5745), each
  page painted from its software buffer into a widget (`CefView`) that
  forwards input; its helper processes run in Chromium's sandbox where the platform and the system give one (Linux: user namespaces or the setuid helper, decided before CEF starts; mitcad#2679, `webbrowser/BrowserSandbox.hpp`, docs/development.md), and a tutorial of another source than MitCad's own opens there, or without it from a source the user trusts after a warning (docs/tutorials.md "Trusted sources"); its GPU process draws WebGL on the GPU, or in software
  (SwiftShader) where there is none and CEF was started for Component from Web, never for a tutorial (mitcad#1861, mitcad#2679, app/COMMANDS.md), and in software only from the next start after the GPU path failed, with the browser's WebGL, GPU and page errors in the feedback diagnostics through a property of the application object (mitcad#1906, `webbrowser/BrowserDiagnostics.hpp`); CEF is given the view in physical pixels at a scale of 1
  and the page's zoom is the display's scale, as CEF paints windowless
  frames at 1 whatever it is told (mitcad#1657, app/COMMANDS.md). `ComponentBrowser` is a window of its own with
  one browsing profile for the application; its downloads go into
  temporary folders (`WebDownloadFolders`, one locked folder per run) and
  pass the format filter (`ComponentWebFiles`, plain Qt Core, by name and
  first bytes); of CEF's download reports only those of a download the
  window started reach the import, its end once (`WebDownloadReports`,
  mitcad#2289), and a zip's files are listed and unpacked through the
  host and the bridge (`zip_list`, `zip_web_extract`, `mitcad-zip`); the
  component's own package is unpacked from one opened archive (`zip_open`,
  mitcad#6299). The design side
  (`MainWindowComponentWeb.cpp`) is ordinary JSON commands:
  `create_component`, `import_file`, `set_property` (the part number) and
  `merge_undo` into one step, then Move/Copy
  ([app/COMMANDS.md](../app/COMMANDS-3.md#component-from-web-mitcad1579)).
  A download, like a file dropped on the window, that arrives while a
  command is open goes through one gate (`files/MainWindowArrivals.cpp`,
  mitcad#2281): at once beside a command marked `CommandDef::changesNoDesign`
  (the inspections), which then checks its picks again
  (`CommandSession::designChangedBeside`), else queued with a kept copy
  and brought in when the mode is back to Idle (`updateModeBanner` calls
  `followArrivals` after every change of mode); the host tells the module
  `Waiting` (`WebImportResult`, interface 4) and sets its note later
  through the window's invokable `showHostNote`.
- **In-app tutorials** (`app/tutorials/`, mitcad#2012,
  [tutorials.md](tutorials.md)): one guide-step engine
  (`TutorialGuide`, the step's JSON in `GuideStep`, plain Qt Core) for
  a tutorial page's bridge and live MCP's `ui_guide`: it outlines the
  target the step names (a command's button, an open panel's input, a
  Browser row, the view; the toolbar's workspace selector, a workspace of
  its list and a tab, through `Ribbon`'s places for the guide, and the
  timeline, mitcad#2370), holds back the window's other input through an
  application event filter and `MainWindow::trigger`'s check (a step with
  `hold` keeps both after it is done, mitcad#2368, until the next step,
  `release_hold`, or the tutorial left or closed; a step with
  `holdCommit` holds the open panel's OK through
  `CommandHost::commitHeld`, asked at the top of `CommandSession::commit`,
  the one path of OK, Enter and the AppKit form's OK, until the page's
  `release_hold`, mitcad#3862, and the page reads the panel's inputs
  through `CommandSession::tutorialState`, the inputs `scriptState`
  lists reduced to quantities and the command's own choice ids), and reports
  what completed the step as an event (to the page, and as the resource
  `mitcad://ui-guide`, `core/mcp/src/ui_guide.rs`), input it held back
  too (`held`, mitcad#2366). Sketch input steps (mitcad#2440) check one
  interaction at a time where it happens: the plane in
  `MainWindow::createSketchOnPick`, a 2D drawing tool's click and Enter
  through `SketchController::setGuideCheck` (its snap named by
  `sketch::snapPlaces`, its value boxes), holding back what misses as a
  `mismatch` event. A page's input demonstration
  (`GuideDemonstration`: its own pictures and timing, plain Qt Gui and
  Svg) is played by the engine on a layer of the window that takes no
  input, over the step's target read again every frame; the learner's
  keys and navigation gestures come from `GuideBindings`. The pane is the web
  browser component's module (`webbrowser/TutorialPageView`, the
  component's interface 3) docked at the left; its bridge `window.mitcad`
  rides on CEF's message router (`cef/CefBridge*`): the subprocess
  helper's renderer side makes it only in the frames of the tutorial
  package's own folder (the browser's extra information) and the browser
  side checks each call's frame again; calls are answered from the event
  loop, never inside CEF's callback. The router is used on CEF's UI
  thread only, so the view lets its bridge go (handler removed, pending
  queries cancelled) when it closes its browser: as it goes, or at CEF's
  shutdown when its window outlives CEF (mitcad#2394). Tutorials repositories are fetched
  as libraries are (`RepoKind::Tutorials`,
  `core/vcs/src/library/tutorials.rs`: `tutorial_list`,
  `tutorial_install` into the user's data folder, `tutorial_picture`);
  courses from MitCad Cloud are installed beside them by the cloud crate
  (mitcad#2401, see MitCad Cloud's links) and listed with them.
  They are chosen on the Start page (mitcad#2346): `TutorialChoice`, made
  by the page's host (`StartPage::Host::tutorials`) so that `app/files`
  needs nothing of `app/tutorials`, shows a card per tutorial in the
  page's center; a tutorial's progress, which its pages report through the
  bridge's `set_progress`, is a setting per tutorial id
  (`TutorialSources`); Continue goes on in the window whose design the
  tutorial is open in or was left in, while that window shows the same
  design (mitcad#2610). The bridge's `query` (mitcad#2371) reads the
  window's design through the model's allow-list of read-only queries
  (`tutorial_query`, `core/model-api/src/tutorial_bridge.rs`: `sketch`,
  `feature`, `bodies`, each answer cut to what a lesson checks); commands,
  other queries and other designs are refused in words. Every tutorial
  page is treated as someone else's (mitcad#2615, docs/tutorials.md
  "What a page cannot do"): a tutorial's browser (`CefView` with a
  bridge folder) loads nothing outside the folder and navigates nowhere
  else, opens no popup, file, script or permission dialog, has no WebGL
  and no WebRTC, and runs in a request context of its own in memory. The
  close order (mitcad#5139, `cef/CefEngine.hpp`): a browser whose view
  went while it was being made (another tutorial replaced it, or it was
  left while its page loaded) is closed from a CEF task of its own after
  `OnAfterCreated` has returned, never from within it; a closed tutorial
  browser's private context has its connections closed and is then let go
  in a task of its own (never from within the context's own reply that
  they closed), at the latest after 5 s; and CEF ends at the quit only
  after every browser asked for has been made and closed and every such
  context let go (each wait at most 5 s). Help › Send Feedback's
  browser state also goes into a crash report (its `browser:` line,
  `crash::setBrowser`), and a crash whose stack has a frame of CEF's
  library carries the last lines of CEF's log (`cef.log` in the browsing
  profile, where Chromium writes the check that failed; not when a later
  run changed it) in its Diagnostics. A
  web link the user clicked reaches the application through the page
  widget's dynamic property (`webbrowser/TutorialPageRules.hpp`, so the
  component's interface stays as it is) and opens in the system's
  browser after a question naming the site. The bridge limits a page's
  calls (`BridgeLimiter`: 20 a second, 4 of each in flight, 4 MB), a
  page's texts are escaped and cut in the log, and the module's scripted
  clicks (the UI tests' `clickLink`) need a test run and a one-off key,
  and wait until the page is laid out for the view's present size
  (`LinkClick`, mitcad#3423).
  The application records the tutorial's own document (its
  `m_mcpDocumentId`) and closes the pane when another design is installed
  in its window; `open_design` opens only the manifest's `designs`, into
  that window; a step of a tutorial from another source than the public
  repository (a course from MitCad Cloud too, told apart by its folder
  under the store's `_cloud`) shows no outward command. A module without
  these rules (no
  `mitcad_tutorial_page_guards`) shows no tutorials.
- **Texture sources** (`app/materials/`, mitcad#315): where Edit
  Appearances finds sets of texture maps. Each source is one class behind
  `TextureSource` (asynchronous categories, search, thumbnails and fetch;
  answers delivered on the GUI thread, dropped when the asking object is
  gone) and one line in `textureSourceRegistry()`; `FolderTextureSource`
  scans the folders of Preferences › Textures on a worker thread. Its
  thumbnails have a pool of threads of their own, which on Windows is never
  destroyed (mitcad#7977), for the reason given at `sharedLoopPool()`
  (`app/framework/SharedLoop.hpp`). The
  browser (`TextureBrowser`, a `QListView` grid with thumbnails asked for
  as they come into sight) sits in `AppearanceDialog`; Use turns the
  fetched files into one `create_appearance` with every image embedded
  (`textureUseCommand`), so the model never sees a source, the network or
  the cache (`textures/<source>/<asset>/<resolution>/` in the local data
  folder, `MITCAD_TEXTURES_DIR`), and a design never needs them to open.
  `PolyHavenTextureSource` (mitcad#313) is the online one: Poly Haven's
  public API, the list of textures, each texture's list of files and the
  thumbnails kept in the cache (so the service is not asked again and
  again), the chosen resolution's maps downloaded and checked. Its
  requests go through a `TextureFetcher` given to it (`TextureFetcher.hpp`):
  Qt Network in the application (HTTPS only, User-Agent
  `Mitcad/<version>`, nothing while Preferences does not allow the
  network), fixture files for UI tests (`MITCAD_TEXTURE_FIXTURES`), a fake
  with recorded answers in the unit tests, so no test uses the network.
  The library looks' textures (mitcad#4092): the model's table
  (`core/model-base/src/appearance/online_textures.rs`) names a CC0 set of
  Poly Haven or ambientCG for each library look whose surface shows, and
  the `appearances` query lists it (`online_texture`). `LibraryTextures`
  (`app/materials/LibraryTextures.hpp`, driven by `displayBodies` through
  `MainWindowLibraryTextures.cpp`) notes the looks the open design shows
  and, for a look that becomes used (not one a design is opened with),
  takes the set from the cache (a note per set fetched whole) or fetches
  it with the source of its id (`PolyHavenTextureSource`, or
  `AmbientCgTextureSource`, which unpacks ambientCG's zip, opened once for
  all its maps, with the bridge's zip reader (`zip_open`, mitcad#6302),
  keeps only sets unpacked whole, noted in `unpacked-set.json`
  (mitcad#6307; whether their height image was looked for too,
  mitcad#6169), and is not in the registry), after one question per machine
  (`textures/libraryAsked`; none in a UI test run), and sends
  `embed_library_texture`: the model keeps the set in the definition
  (`library_looks`, the file's `library_textures`) without an undo step,
  in every state undo, redo and an open command can bring back, so the
  design opens with it anywhere and the model still never sees the
  network. The file writes only the sets of looks the design uses
  (mitcad#5142, `DocState::library_looks_in_use`, with Optimize Design's
  use finder: whatever the file otherwise keeps names the look, or a
  body shows it as its material's look (mitcad#6411,
  `Document::looks_shown`); a material that is only named uses no look);
  an unused set stays in the open design for undo. Optimize Design
  (mitcad#5143, below) does not list such a set, as the file does not
  hold it; a set that only unused items use is in the file and is listed
  with them. The save and Optimize Design share that one finder
  (mitcad#5156, `unused_resources.rs`): the save with the looks' sets
  alone as candidates, so a use from inside an item that is unused
  itself still keeps the set.
- **Optimize Design** (mitcad#5143,
  `core/model/src/document/unused_resources.rs`, `OptimizeDesignDialog`):
  the `unused_resources` query finds, per kind, the resources nothing in
  the design uses (library looks' sets, appearances, materials, print
  profiles, sketch blocks, property types, CAM machines, posts and
  holders, tables, user parameters) by reading the design's own file form
  (`file::single_file`) for every text that names an item, so that a new
  place that names one counts without a change here, together with the
  model's own checks where a use is no name (block instances, property
  uses, parameter users); a use from inside another unused item frees the
  item with it. Sizes are the items' entries as the file writes them and
  the images only they use. `remove_unused_resources` removes the chosen
  ones as one undo step without a recompute.
- **Feedback and error reports** (`app/report/`, mitcad#61, mitcad#62):
  Help › Send Feedback and the reports offered after a crash or an
  internal error share one path: a `report::Report` of sections, masked
  (home folder, other absolute paths, user and host names) before the
  preview, where the user edits, leaves out or cancels; then the issue
  tracker's form, filled in through its address and opened in the
  browser. MitCad holds no token and sends nothing itself; a relay
  service could take the delivery's place later. The tracker is a build
  setting (`MITCAD_ISSUE_URL`) with a user setting over it. Crash capture
  is plain C++ (`CrashHandler.cpp`) in the application, the import worker
  and `mitcad-render`: signal handlers (Linux, macOS) or an unhandled
  exception filter (Windows), `std::terminate`, and a Rust panic hook
  that leaves the panic's message (`core/ffi/src/panic_note.rs`); each
  writes a text report (header, stack, recent actions) into the crash
  folder and lets the process die as before. The stack comes from
  `backtrace_symbols_fd` on Linux and macOS; on Windows it is walked from
  the exception's context (`StackWalk64`, on a thread of its own), so it
  starts at the faulting function, and dbghelp names the frames from the
  PDB file next to the executable where there is one (module and offset
  otherwise). A fail-fast exit and a corrupt heap call no handler of the
  process on Windows, and after a fault under the heap's lock the process
  cannot write: there `mitcad-crash.dll` (`CrashModule.cpp`), which
  Windows Error Reporting loads into its own process, writes the same
  report and the minidump from outside (mitcad#7060,
  [process-ends.md](../app/command-notes/process-ends.md)).
  On Linux the executables export MitCad's own symbols
  (`app/report/crash-symbols.list`) so that stacks name its functions. The application offers a worker's report at once (it watches
  the folder; `MITCAD_CRASH_PARENT` tells its workers' from others') and
  its own at the next start. The duplicate key is a hash of the signal and
  the top frames as module and function, with the handlers' own frames
  and addresses left out, so the same crash in another run, folder or
  machine gives the same key; an internal error's is a hash of its
  message with numbers and paths replaced. Send Feedback's Include the
  design (mitcad#1795) adds no delivery of its own: the model's
  `design_package` query (`core/model-commands/src/document/design_package.rs`)
  writes a zip of the open design and the files it refers to inside its
  project, with the report, the screenshot and the log, into `reports`.
  Both preview and final packages leave local paths out of the
  automatically bundled run log (mitcad#2797), and the names of designs,
  files, projects and components become `<file>`, `<project>` and
  `<component>` (mitcad#3072, mitcad#6885), as in the report's section
  Recent log. The names are marked where they are logged
  (`app/mcp/LogNames.hpp`); the log ring takes the marks out and keeps the
  names' places beside each line for `report::LogMasker`
  ([log-names.md](../app/command-notes/log-names.md)). The web browser module
  is told where the application's switch for the marks is
  (`mitcad_browser_log_marks`, mitcad#7048); one without that entry point
  loads as before.
  The separately selected session logs are copies of the files on disk.
  The user attaches the ZIP to the issue or e-mails it, and the body only
  names it. The imported file (mitcad#4670): the window keeps the file an
  import opened as its document came from and whether that import had
  errors (`MainWindow::noteImportedFrom`, `report::importHadErrors`: it
  stopped early, a verdict or a notice is an error), in memory for the
  session and through saves in that window, cleared when another design
  is installed; Send Feedback offers it beside the design (both on after
  errors), in the zip as an `extra` at `mitcad-report/imported/<name>`,
  or to MitCad Cloud as an unowned attachment of the `design` section
  (private always). Logs name it by its kind and size only. An assembly's
  import read other files too (mitcad#7096): to MitCad Cloud they go with
  it as one zip, which the core packs on the send's thread
  (`core/cloud/src/feedback/pack.rs`) with paths from the files' nearest
  common folder on, never one above a user's folder. Files for a report
  already sent (My Reports' Add Files…) go through
  `core/cloud/src/feedback/add.rs`, resumable as a report's
  ([report-files.md](../app/command-notes/report-files.md)). A signed-in MitCad Cloud user's reports (mitcad#1961,
  `app/report/ReportCloud.cpp`, `core/cloud/src/feedback.rs`) take the
  same path up to the preview, which adds a visibility per part (the
  text, which is the report's own, the diagnostics, the screenshot, the
  logs, the design's zip — always private —, added files), preselected by the service's
  feedback policy (an organisation can force private); the delivery is
  then the service: the core writes the report into an outbox folder,
  creates it, uploads the attachments resumably and submits it, so a
  report that cannot go now waits and goes later. The duplicate key goes
  with it, and the service groups reports by it. Without an account
  (mitcad-cloud#36, `core/cloud/src/identity.rs`), Send Without an
  Account takes the same path. Opening the form reads the Community
  report limit without a token (mitcad#5194), with a 512 MiB fallback.
  At the first send the core makes an Ed25519 key, solves the service's bot check and registers the public
  key, and every later sign-in signs a challenge with it (the key in the
  system keychain per service address, never sent). The replies come
  back as the account's notices, read at the start and in My Reports.
  Send Feedback on a Region (F9, mitcad#2616) only changes the
  screenshot and the form's start: an overlay of its own windows
  (`RegionPicker`, holding the mouse and the keyboard) picks the region,
  and its picture comes from the screens (`QScreen::grabWindow`) once the
  overlay is hidden, so that separate windows and the OpenGL view are in
  it; where the system does not give the screen (macOS without the Screen
  Recording permission, Wayland) or gives it blank (mitcad#3961), from the
  main window's own picture with the 3D view's frame in it; a picture
  blank even then is not attached, and the form offers Try Again.
  The form (`FeedbackDialog`) holds everything above Preview… and Cancel
  in a `FittingScrollArea` (mitcad#3968) and sizes itself with
  `fitWindowToSize` (`app/framework/FitToScreen.hpp`) to its contents'
  minimum height at its width, at most the screen's available area beside
  the window frame, again whenever its contents change (the crop view
  shown, similar reports, the route's strip) and once shown: on a low
  screen the body scrolls, the buttons stay in sight and the window moves
  up into the screen.
- **3D view** (`app/OcctViewer`): an OCCT `V3d_View` in a
  `QOpenGLWidget`; OCCT renders into FBOs and needs a native drawable to
  make Qt's context current on. Linux (mitcad#2031): OCCT's port is built
  without Xlib, so its OpenGL driver uses EGL (`OpenCASCADE_WITH_EGL` in
  its config, `MITCAD_OCCT_EGL` in the app): a 4.5 compatibility context
  of Qt's through EGL, desktop OpenGL by name (Qt's default type is
  OpenGL ES on NVIDIA's EGL, where a 4.5 ES context fails), on Wayland or on X11 with Qt's `xcb_egl`
  integration. The view's driver names Qt's EGL context (OCCT attaches
  only to the context its driver names) without a configuration of its
  own, and OCCT takes the surface Qt made current: Qt's offscreen surface,
  usually surfaceless on Mesa, where OCCT then makes a framebuffer of its
  own at each resize, which `paintGL()` replaces with its wrapper of Qt's.
  Where Qt's context is not an EGL one (Qt's GLX integration, set by the
  user or by the start-up's restart below), the view draws in an EGL
  context of its own (`ViewEglContext` in `framework/GraphicsStart.hpp`:
  EGL's default display, every EGL device and Mesa's surfaceless platform
  tried in that order, the first graphics card's renderer winning over a
  software one such as llvmpipe, the first software one used where no
  graphics card answers (`framework/ViewRendererChoice.hpp`, mitcad#3052),
  and the card that a launch's render offload asks for (`prime-run`,
  `DRI_PRIME`) before any other (mitcad#8180);
  current without a surface, else on a 1x1 pbuffer), which
  the driver names instead of Qt's. OCCT draws there into a framebuffer of
  the view's at the size of Qt's, wrapped as Qt's is; `paintGL()` reads
  it back (`glReadPixels`) and paints it into Qt's framebuffer, which Qt
  composes with GLX (mitcad#2292). libglvnd makes no EGL context current
  while a GLX one is, so `OcctViewer::ViewGlCurrent` releases Qt's context
  around everything OCCT draws or releases (each frame, the attach, a
  snapshot, the view's end) and makes it current again after, with the
  framebuffer it had bound. Nothing Qt made in its own context is released
  while the view's is current (mitcad#3343): Qt keeps such a deletion for
  the next `makeCurrent()` of its context, the switch back from EGL to GLX,
  where a 0.79 session ended in the graphics driver. The frame is
  therefore read into a buffer of the view's and copied into the image
  `paintGL()` paints (whose texture Qt's paint engine keeps) only with
  Qt's context current again (`takeViewEglFrame`); the log's
  `3D view: the frame painted into the window changed while the view's
  own EGL context was current` warning says when that image changes in
  the view's context. Where that context cannot be made either, the
  attach fails as any other graphics failure does (mitcad#2125): the
  log's `3D view: no graphics:` line gives the reason, the user sees the
  single graphics message, and each frame tries again.
  A window holding the view is composed by Qt with OpenGL, so a failing
  context or window surface leaves the whole window black (mitcad#2292).
  Before the first window `framework/GraphicsStart.hpp` checks a context
  of the viewport's format made current on a window that is never shown,
  with its EGL surface (with GLX, the view's own EGL context too); where
  the driver refuses the 4.5 compatibility format, the driver's highest
  compatibility version (a 2.0 request) becomes the default, shared and
  viewport format; where none works, MitCad starts again in the same
  process (exec of its own file, `framework/ProgramFile.hpp`: after one of
  `/proc/self/exe` Qt takes `/proc/self` for the program's folder,
  mitcad#7064) on the next platform of `graphicsFallback()` not tried
  yet: X11 with `xcb_egl`, then X11 with GLX (the window composed as up
  to 0.69, the view in its own EGL context: the reported black or missing
  windows, NVIDIA's drivers under XWayland, had working EGL contexts but
  no EGL surface for their X11 window, while 0.69's GLX window drew), then
  in a Wayland session native Wayland (opt-in otherwise, mitcad#2031);
  where nothing is left, the window draws and the view says it cannot
  start. In the view's own EGL context the view's framebuffer is read back
  into Qt's at each frame; OCCT takes the view's size from the viewport
  when it wraps that framebuffer, so `bindViewEglFramebuffer` sets the
  viewport to it as Qt does in its own context (mitcad#2422: without it a
  resized window kept the old picture size and picks). The
  log's `Graphics check:` lines name each attempt and the EGL call that failed
  ([app/COMMANDS.md](../app/COMMANDS-3.md#the-window-when-opengl-fails-at-start-mitcad2292)).
  With a render offload the program's own `eglGetProcAddress`
  (`framework/X11WindowSurface.hpp`, mitcad#8180) gives EGL the X11 window's id
  as the 64-bit `Window` that NVIDIA's EGL reads, where Qt passes 32 bits, so
  that start needs no GLX.
  Qt's platform is chosen before the application object
  (`framework/DisplayPlatform.hpp`): `xcb` (XWayland) in a Wayland session
  until the toolbar panel shows on Wayland (mitcad#2031), `wayland;xcb` there
  only with `MITCAD_WAYLAND=1`, `xcb` elsewhere, the user's `QT_QPA_PLATFORM`
  first, `QT_XCB_GL_INTEGRATION=xcb_egl` wherever X11 may run; the log's
  `Display platform:` line says which runs and why, and so does the
  Diagnostics section of every report, a crash report's as the crashed run
  wrote it in the report's `display:` line (mitcad#4344). On native
  Wayland with NVIDIA's EGL (Qt's EGL display's vendor) a document frame
  whose last design left it is kept hidden and used again for the next
  document window (`DocumentFrame::make`, `retire`) instead of deleted:
  destroying its Wayland EGL window crashed in NVIDIA's egl-wayland2
  (GitHub mitcad/Mitcad#1509). Such a run ends after the window manager
  and the session log's clean end without QApplication's teardown, which
  would destroy the kept windows (`endWithKeptDocumentWindows`,
  `framework/DisplayPlatform.hpp`; a staged restart or update starts first,
  `framework/EndRoutines.hpp`); the `Display platform:` line then ends
  "emptied document windows are kept for reuse". X11, XWayland, Mesa,
  Windows and macOS delete emptied frames as before. Every design's view
  has an OpenGL context of its own, and all share their objects
  (`Qt::AA_ShareOpenGLContexts`); closing a design's tab destroys its view
  and context while the other designs' views stay (mitcad#5171, a report
  of the remaining view black or garbled on NVIDIA under XWayland with
  `xcb_egl`). `~OcctViewer` makes Qt's context of the view current through
  Qt before OCCT lets go of its resources (OCCT's view removal makes it
  current behind Qt's back), logs `3D view N: closed after … frames, its
  OpenGL resources let go in its own context` (or that another context
  was current), and tells the other views alive (`liveViews`), as does a
  view whose working context Qt destroys (a move to another window). Each
  is drawn in full, its window composed anew, and its first frame after
  that reads what it left (`checkAfterOtherViewGone`,
  `view/ViewGlState.hpp`): the context OCCT drew in current or not, the
  framebuffer bound and its status, in a core profile the vertex array
  OCCT binds at every frame, the queued GL errors, in one line `3D view N:
  first frame after 3D view M let go of its OpenGL context: …`. A state it
  cannot draw with (another context current, an incomplete framebuffer,
  no vertex array in a core profile; GL errors alone do not count) makes
  the view let go of OCCT's resources and attach again through the
  graphics reset's path (`noteGlReset`, mitcad#3319), and the status line
  says "Closing another design left this 3D view unable to draw; MitCad
  drew it again." The first frame after a view is shown (its design opened,
  its tab chosen) is read in the same way and logged as `3D view N: first
  frame after it was shown: …, axis letters as text` (or `pictures`,
  `view/AxisLetters.hpp`), and `3D view N first frame` is among a crash
  report's recent actions before it is drawn (mitcad#7300,
  `app/command-notes/axis-letters.md`). (`MITCAD_TEST_GL_OTHER_VIEW_GONE` counts the state as
  broken, for `tools/ui-document-tab-close-view-test.sh`, which closes the
  tabs once with Qt's EGL integration and once on X11 with GLX, where each
  view draws in an EGL context of its own and is read back). The report's
  `Display platform: xcb (QT_QPA_PLATFORM xcb)` named no integration,
  which only one set before the start leaves out (the graphics check's
  start again on `xcb_glx` after `xcb_egl` failed it is the usual case on
  NVIDIA under XWayland): the line now names such an integration with its
  variable (`OpenGL through xcb_glx (QT_XCB_GL_INTEGRATION)`) and a start
  again of the graphics check with the options that failed (`started again
  after the graphics check failed on xcb_egl`, or `started again to draw the
  3D view on the graphics card`: the window on a software renderer while a
  card has an EGL device, `graphicsCardFound`, mitcad#8086), so a report's Diagnostics
  tell which path drew. A report's screenshot is Qt's own picture of the
  window (`QWidget::grab`), which draws the view again into its
  framebuffer: the reported garbling was in the view's own frame, not only
  in the window's composition. The tab-close test checks both after each
  close: the view's own frame against its picture from before
  (`expect-view-image`) and the screen as the X server shows it against
  the view's own frame wherever no other widget covers the view (the test
  driver's `expect-screen-shows-view`, which saves the window's picture). The script also moves a design to a
  new window and drops it back, closes it there, and closes the last
  design to the Start page and opens it again, each with the same checks
  (every path that takes a view out of a window that keeps others). A
  design opened from the Start page is fitted as at the application's
  start, so that step compares two pictures taken after the same Fit,
  allowing 200 clearly different pixels (`expect-view-image … same 200`;
  the step's line gives the box around the different ones). The view is a texture
  Qt composes with the widgets over it (the Start page, the Floating
  rows and cards); the first frame after an attach logs `View composition:`
  with the platform, the top-level window's surface type and format (its
  alpha decides whether the widgets over the view can show), the view's
  context and the surface it draws into, and the widgets shown over the
  view (mitcad#2031, for a session whose widgets over the view did not
  show). Whether they reach the screen is logged too
  (`framework/PaintWatch.hpp`, Linux and Windows, mitcad#3565, whose last
  round, by widget names, a report's diagnostics give): when the window first shows and when
  the Start page is left, the toolbar panel, the title row, the Start page
  and the Floating layout's rows and cards that are shown are repainted;
  each one's first paint (`Painted:`, its place and device pixel ratio),
  the next frame the window presents with them (the view's
  `QOpenGLWidget::frameSwapped`, `Frame presented with:`) and the round's
  result (`Paint check …: painted and presented: …; not painted: …`) go to
  the log, for a native Wayland desktop that allows no screenshot of the
  window. The window's own request for a frame (`QWindow::requestUpdate`:
  on native Wayland the title bar's buttons, which Qt draws, ask for one on
  hover, and Qt repaints the whole window for it) starts a round of its own,
  `after a repaint of the whole window`, that forces no paint, once per set
  of widgets shown (mitcad#4349). A widget that tells Qt it paints all of
  itself opaque (`Qt::WA_OpaquePaintEvent`, an opaque auto-filled
  background) is kept as drawn by such a repaint, so no widget over or
  around the view may declare that when it can cover the whole window: Qt
  then clears the whole window of the view's texture on such a repaint
  (the window's format has alpha on Wayland) and paints none of those
  widgets again, and the view showed through a blank Start page. The
  Start page paints all of itself without declaring it; a round names
  such widgets (`opaque widgets cover the whole window: …`,
  `PaintWatch::opaqueCover`). `tools/ui-start-page-wayland-repaint-test.sh`
  runs that repaint on native Wayland in a headless Weston (mitcad#4388):
  the test driver's `window-repaint` step asks the window for the frame
  (`PaintWatch::requestWindowRepaint`, which also starts the round again
  for widgets already checked so), in both layouts at scale 1 and 1.5,
  with the Start page and with a design open, and once with the page
  declared opaque again (`start-page-opaque on`), which the round must
  name. The start-up's `Graphics environment:` line
  (`framework/GraphicsEnvironment.hpp`) names the session, the graphics
  cards the kernel lists and the render offload and Qt scaling variables
  set (a hybrid laptop's NVIDIA offload). After the graphics check, a
  `Graphics driver:` warning says when NVIDIA's kernel module
  (`/sys/module/nvidia/version`) and the NVIDIA libraries the process
  loaded (their versions read from their file names, `dl_iterate_phdr`)
  differ: a driver updated without a restart, whose libraries list no EGL
  device and make no GLX context, so the view draws on llvmpipe
  (mitcad#3155). The view's own EGL context names each EGL device by its
  DRM device file where it has one (`EGL device 1 of 2 (/dev/dri/card1)`),
  as Mesa lists a device for an NVIDIA card too. An OCCT built for
  GLX keeps the earlier way: X11 everywhere, a GLX context with a hidden
  helper window (a core profile makes OCCT read Qt's pbuffer and crash).
  Windows: WGL, the window of Qt's offscreen surface (mitcad#3418, GitHub
  #1113): an attach without that window fails as a graphics failure
  instead of giving OCCT the screen's device context; after every attach
  Qt's context is made current again where WGL has another or none
  current (a `wglMakeCurrent` that fails inside OCCT releases the thread's
  context while Qt still counts its own as current, and Qt makes the
  view's framebuffer right after the first attach), logged `3D view: the
  attach left …`; and the first frame after each attach or resize checks
  that the framebuffer bound is Qt's own and complete, so that OCCT never
  draws where the window does not show it (a `3D view: no graphics:`
  failure otherwise, checked again at each frame). macOS: a
  4.1 core context, the highest Apple offers. `viewportSurfaceFormat()` sets
  the existing platform format as the default before `QApplication` exists,
  so the global share context and viewports have compatible profiles.
  `Qt::AA_ShareOpenGLContexts` is also selected before the application:
  Qt retains each viewport's same context when a document moves between
  top-level frames, preserving its OCCT shaders, meshes and selection.
  This follows Qt's documented [QOpenGLWidget context-sharing lifecycle](https://doc.qt.io/qt-6/qopenglwidget.html#resource-initialization-and-cleanup).
  A native drawable change still replaces OCCT's context wrapper. During
  `SetWindow`, the old wrapper stays alive until the shared shader manager
  points at the new wrapper; otherwise releasing the old owner can clear
  that pointer even though Qt's native context remains valid. Each paint
  binds the manager to the view's current OCCT wrapper after Qt activates
  the native context. `MITCAD_LOG_GL_BINDINGS=1` logs the Qt/current/OCCT
  wrapper and shader-manager identities and the explicit ownership check.
  The macOS drawable is the
  top-level window's `NSView`. The GL assumptions stay in the surface
  format and `occtDrawable()`, so that another backend stays local (OCCT
  has no Metal one). The orientation cube and pick widths scale with the
  device pixel ratio. The view meshes each body at an absolute deviation
  by its size (mitcad#1275): a thousandth of its bounding box's diagonal,
  at least 0.01 mm (parts under 10 mm across) and at most 0.5 mm, in steps
  of the square root of 2 (`io::shape_deviation`); its edges with 12° (cut
  in steps of 6°), its faces' insides with 15°. Those are the faces'
  meshes; the lines drawn over them are cut apart, finely and the same for
  every shape (mitcad#1633, `app/view/ViewEdges.hpp`). Small circles and arcs
  (Preferences › 3D View › Small circles, Adaptive by default, mitcad#879)
  are cut by that deviation alone where it allows fewer pieces than the
  angle, in at least 12 a turn: their edges' angular deflection widened
  and the edges discretized again, cones, tori and spheres of such a
  radius with their angles widened as far
  (`MeshOptions::small_circle_segments`); Full Detail keeps the angle
  for every circle. The choice keys the stored display meshes, and a
  change re-meshes the shown bodies on copies and gives them the new
  triangulations once the job ends (`remeshForDisplay`, `giveRemeshed`).
  The exports' presets do not take it. A machine of 257 bodies
  took 5.3 million triangles at 0.01 mm everywhere. Every face that is not
  a plane is held within 20 000 triangles, a small face within a quarter
  of a triangle per square of its deviation in its area: one that comes
  out with more is
  triangulated again with a larger deviation
  (`MeshOptions::hold_face_triangles`; a small part's B-spline faces took
  56 000 each). The hold keeps the edges, so a face whose boundary alone
  has more points than half the bound gets, with Adaptive small circles,
  its curved edges other than lines and circles cut by their size as small
  circles are, and its inside alike (`bound_long_boundaries`,
  `BoundaryFaceAlgo` in `geometry/io/src/mesh.cpp`, mitcad#4726): a screw's
  thread of five helical B-spline faces of 150 turns each had 18 000
  boundary points a face at the 12° angle, which the hold's up to four
  triangulations cannot bring within the bound, and the thread was left
  unshaded after the final tier's 60 s for a face; at its 0.5 mm deviation a helix takes
  12 to 14 pieces a turn. Faces within the bound, every face of an
  ordinary body, keep their edges as before.
  Within that hold, and in the exports alike, a freeform face's triangles are
  measured against its surface when OCCT's mesher is done with it, and split
  onto it where some of it lies more than twice the face's deviation from
  them (`OnSurfaceAlgo` in `geometry/io/src/mesh.cpp`, `surface_left` and
  `hold_deviation` in `mesh_hold.hpp`, mitcad#8095: a thin pipe along a
  Projected Curve was drawn and exported pinched almost shut); a face that
  holds keeps OCCT's triangles.
  A face that is not a plane and whose base triangulation fails is
  triangulated by OCCT's other base algorithm (Delabella's, or the default
  insertion for the tori) with the same boundary, deviation and angles; the
  result is kept when it covers the face's boundary and lies within twice the
  deviation of the surface, else the face is left without triangles as before
  (`OtherBaseAlgo` in `geometry/io/src/mesh.cpp`, `MeshReport::faces_redone`,
  mitcad#8122). A face that OCCT's healer has already failed, because its
  wires' polygons cross, reaches no algorithm; `MITCAD_MESH_TRACE=1` prints a
  line for each of either kind. The 45° cone of a ring read from a file was such a
  face: OCCT gave the two sides of its seam each other's points (port patch 8122).
  A face that neither base algorithm triangulates is a hole in the view, so
  the view alone (`MeshOptions::coarser_on_failure`, set by
  `viewMeshOptionsWith`) draws it coarser: up to three more attempts, each at
  twice the deviation before and with angles wider by the square root of two,
  at most 30°, checked the same way against their own deviation
  (`CoarserFaceAlgo`, `MeshReport::faces_coarser`). The edges keep their
  points, so the face still meets its neighbours, and its triangulation
  records the deviation it was made at, so a meshing in place that asks for
  the finer one does not take it over. The exports and the measurements of
  surfaces mesh copies without that option: they fail with the face's name
  (`untriangulated_face`), or, for the web page and glTF
  (`app/web/WebBodies.cpp`), warn that the face is coarser or missing.
  The faces whose deviation only the size raised record
  0.01 mm, the drawers' deviation, so the drawers keep them; their edges'
  polygons keep the deviation they were cut at. And each doubly curved
  face is meshed within about 20 000 triangles beforehand
  (`app/view/ViewTessellation.hpp`, mitcad#398): a face that would take
  more (a sphere of metres took millions) meshes with a deviation that
  grows with its size (`geometry/io` `mesh.hpp`, `face_deviation_floor`).
  Cylinders and cones mesh at most as finely as a turn in 500 straight
  pieces (mitcad#438): their triangles are mostly their edges' points (a
  circle of 6.8 m radius took 2 600 at 0.01 mm), so those of radii over
  about half a metre, and the edges that bound them (at the smallest floor
  of their faces, planes having no say, and no more than their own
  curve's), mesh with a deviation of 2e-5 of the radius (about 700 points
  a turn, as BRepMesh cuts edges at half their deviation); smaller ones,
  and edges shared with small faces, at the body's deviation.
  OCCT's presentations mesh through that algorithm
  (`use_bounded_presentation_meshes`, BRepMesh's default for the process);
  the model's worker makes the same meshes beforehand (`mesh_in_place`,
  for all the bodies of a job at once `mesh_all_in_place`, one meshing per
  deviation), and the exports' presets bound their faces the same way
  ([reference/import-export.md](../core/model-api/src/reference/import-export.md), Mesh refinement), at
  their own deviations (not by size, not held). At an apex of a surface (a
  cone's tip, the Cone primitive's with a top radius of 0, a revolved
  profile's end on the axis) the view's meshes have a node for each
  triangle there, and the bodies' presentations give it the surface's
  normal beside the apex at the triangle's place round it, the
  generator's on a cone (`geometry/io` `apex_mesh.hpp`, mitcad#5624):
  OCCT's mesher gives an apex only the two ends of its degenerated edge as
  nodes, each a corner of half a turn of triangles, and the averaged
  normals OCCT's presentations gave them creased the shading from the tip.
  `face_meshes` does the same on its copy; the exports' meshes
  (`triangulate`) keep OCCT's nodes. A pattern of bodies moves
  its copies as locations on the body's shape (`Kernel::move_shape`, as a
  Move's copy, mitcad#838), so their faces are the body's and the view
  draws every copy from the body's meshes. The copies of a component's
  body in one look are drawn instanced (mitcad#3742,
  `app/view/InstancedCopies.hpp`): once eight or more occurrences show the
  same B-rep in the same colours, as see-through (`OcctViewer::instanceLook`), the view
  makes the body's objects once as shared objects (its presentation, its
  vertex buffers and lines, the edge layers of the hidden-edge styles),
  and each copy is an `InstancedCopy` whose presentation is connected to
  the shared one (OCCT's connected presentations: the copy has no groups
  of its own and draws the shared ones with its placement). The copies are
  the children of one `InstancedSet` per body and look, the one object the
  context displays for them, so a pattern of 2000 copies is one displayed
  object with one set of buffers, not 2000. A copy is an `AIS_Shape` of
  the body's shape with its own pick structures and owners (as the body's
  own object makes them), so a pick names the copy's occurrence, and the
  selection's and the Browser hover's shadows of its presentation draw the
  shared groups where the copy is. A copy that is hidden leaves its set
  (removed from the context and the set's children); one that is ghosted,
  inactive, transparent, faded, sectioned, textured or in a colour of its
  own is drawn by objects of its own; highlights and the hover are drawn
  over the set. Fewer copies are drawn as before, one object each; a set
  keeps its copies when fewer are left, and goes with its last one. The
  view logs the objects drawn for the bodies (`View body objects: …`).
  **Edges against other bodies' faces** (mitcad#5232,
  `app/view/BodyStencil.hpp`): in Shaded with Visible Edges Only, Shaded
  with Hidden Edges and the two paper Wireframe styles a body's edges in
  sight are an object of their own in the visible edges' layer
  (`drawsEdgeLayers`; Shaded with Visible Edges Only drew them as its
  faces' boundaries before). The faces keep OCCT's fill offset (a pixel's
  slope), which keeps a body's own edges whole on its faces; zoomed far
  out that offset grew longer than a thin plate is thick, and a
  stiffener's edges behind the plate showed through it. The view's OCCT
  driver (`BodyStencilDriver`) makes every structure a
  `BodyStencilStructure`; before each frame the view names each such
  body's face and edge structures with a number from 1 to 255
  (`OcctViewer::markBodyStencil`, an instanced copy by its own
  structures). Its faces write the number into the stencil where they
  are the nearest; its edges are drawn where the number is their own,
  against the faces' depth with the offset, as before. The numbers and the
  faces' colors go by the faces' own depth, without the offset
  (mitcad#7104, mitcad#7106, `BodyStencilFrame::drawLayerFaces`): before
  the first structure of a layer that holds bodies' faces is drawn, the
  depth buffer is copied aside and those faces are drawn with their colors
  and numbers and no slope offset (`kCentreFactor`); that depth is kept,
  the copied one is put back, and the faces are drawn once more with their
  offset into the depth alone, so that everything after them (their own
  edges, sketches on them) meets the depth it always met. The frame draws
  them first itself, the bodies' own turns in the layer then draw nothing;
  a lower display priority would change OCCT's picks, which compare it.
  So it is in the shaded styles without edges too, where the bodies' faces
  take part alone (Shaded, Shaded with Hidden Edges on Hover; see-through
  bodies never do). Logged: `View body faces against other bodies: at the
  faces' own depth`. By the depth with the offsets a face turned
  toward the viewer won over a plate seen at a shallow angle in front of
  it, which is pushed back further: along (-0.457, 0.785, -0.419) at 10 mm
  per pixel a stiffener's side face was the nearest in a band 0.2 of a
  pixel tall along its top edge under a 5 mm plate, and its color, its
  edges and a selected face's boundary showed there through the plate. All of it happens
  only inside a full redraw of the driver's view (`BodyStencilView`
  numbers each): a frame never outlives its redraw, so a structure listed
  in it is never used after it is removed, and OCCT's redraws of the
  immediate layers alone (a hover's highlight) draw no bodies.
  Last in that layer `BodyStencilFinisher` (an infinite object without
  bounds: OCCT's fit would take the middle of an infinite object's box;
  its presentation is made infinite in its `Compute`, since the object's
  infinite state reaches only presentations it already has, and as a
  finite structure without bounds it was culled in some views, the
  second pass with it, until mitcad#5450)
  copies the depth buffer aside (a framebuffer of
  the drawn one's depth format and samples), draws the named faces into
  the depth alone nearer by 0.3 of a pixel's slope than without an
  offset, with its smallest depth step (`kOtherFactor`; OpenGL's polygon
  offset set under OCCT's record of the faces' own), draws the edges where
  the number is another body's or none against that depth, and puts the
  copied depth back, so that what is drawn later (sketches on faces,
  highlights, the immediate layers) meets the faces as before. On Linux with
  NVIDIA's driver 470 or older each depth put back in the frame is drawn
  from a texture and not copied (mitcad#8086, `view/ViewportDepth.hpp`,
  [the note](../app/command-notes/viewport-depth.md)). A line one
  pixel wide has its own depth across its width while the face's depth
  changes there by half a pixel's slope, or, where the renderer takes a
  multisampled line's depth along its major axis alone, by half the width
  over the cosine of its angle to that axis (0.58 of the slope for the
  isometric view's lines 30 degrees to the horizontal). An edge behind
  another body's face is hidden whole where it lies deeper than that
  less 0.3 behind it (the stiffener 5 mm behind a plate turned 55 degrees
  to the view, 0.61 of the slope at 10 mm per pixel, 0.28 needed: up to
  about 22 mm per pixel). With 0.1 of the slope kept in the second pass
  one sample in four of its edges showed through with one renderer
  (0.92.0's release check, in perspective), with 0.35 their far side; with
  none (a margin of 0.03 of the slope, under half a millimetre there, eaten
  by the perspective depth's steps and the samples' places) one sample in
  four or five still did at some of the camera's sub-pixel places (0.93.0's
  release check, dev bundle checks). An edge lying on another body's face
  keeps its half over its own faces, nothing more on the side where the
  other face comes nearer and its part beyond 0.3 of a pixel where that
  face goes away; so does an edge in front of another body's face by less
  than 0.3 of the slope: thinner there with multisampling; without it, a
  pixel of a line one pixel wide whose centre falls on the side where the
  face comes nearer is left out, so the line can show gaps
  (mitcad#5393). That is the second
  pass without the test at the lines' center. The cause of the thinner
  edge is the comparison, not the offset (mitcad#5450): each fragment
  meets the face at the fragment, while the line has its centre's depth
  across its width. Where OpenGL 4.0 is there (Linux and Windows draw a
  4.5 compatibility profile, macOS 4.1 core), the faces' own depth that
  numbered the bodies is copied into a texture (2D, or multisample with the
  frame's samples), and the finisher draws no faces before the edges but
  tests them against it with OCCT's test of a line at its centre (port patch 1840, `OpenGl_ShaderManager::SetLineFacesDepth`;
  `third_party/vcpkg-ports/docs/view-lines-1840.md`): the line programs
  then run for each sample and compare the line's depth at the sample's
  projection on its centre with the faces' depth at that point, carried
  from the sample along the face's slope (measured over the next two
  pixels away from the line, where it changes evenly), and hide the
  sample where the line lies behind by more than the depths' rounding
  (1.5 depth steps, and half a step more for each pixel the faces' depth
  is carried; a fixed 8 steps let edges 9 steps behind a plate show in
  part in perspective, where OCCT's near plane can make a step about
  0.1 mm per metre of distance). The lines keep their rasterization
  (`glLineWidth` in a compatibility profile, the wide line quads in a
  core one). An edge on a plate is drawn across its whole width over the
  plate, an edge behind it hidden across its whole width; within two
  pixels of a face's edge the sample meets the face at the sample along
  that axis. The highlights' kept depth (below) is drawn after the edges
  as without the test, and the faces' depth is put back after it (logged
  once: `View body edges against other bodies: at the lines' center`).
  Without OpenGL 4.0, or where a texture of the depth's format or OCCT's
  line program with the test cannot be made, the edges meet the faces
  brought nearer as above. Two bodies with the same number (more than
  255) treat each
  other's faces as their own. The colors, the numbers and the second pass
  cost a depth-only drawing of the faces beside the one in color and five
  depth copies per full frame (two such drawings without the test at the
  lines' center; three copies in a style without edges; none for the
  immediate layers' redraws), and
  its edges are shaded for each sample. While the camera of a slow view
  moves, the frame stays closed (`BodyStencilFrame::setMotionLook`,
  mitcad#7385): each body's faces and edges are drawn once without the depth
  copies, or with many bodies the faces alone, and the first frame after the
  motion is a full one
  ([the note](../app/command-notes/lighter-frames-in-motion.md)). Ground shadows
  and Ambient occlusion (`ShadingEffects`, mitcad#8209) are the frame's too: the
  shadow is drawn with the layout grid, the occlusion over the faces before their
  edges, from the depth kept for them
  ([the note](../app/command-notes/ground-shadows.md)). How the
  frames keep up with the pointer, the graphics card's queue and a sketch's
  drag included: [the note](../app/command-notes/pointer-frames.md)
  (mitcad#8159).
  Without a stencil buffer the edges are drawn
  once as before; where the depth cannot be copied, their second pass
  meets the faces with the offset, as before. The view logs which
  (`View body edges against other bodies: …`). A selected body's
  shadows (`OcctViewer::drawHighlightShadows`, mitcad#5393) follow the
  same rule: OCCT makes a shadow of a body's structure through the
  structure (`BodyStencilStructure::ShadowLink`), a `BodyStencilShadow`;
  the shadow of its edges, drawn in their layer, takes part as those
  edges, with their number in both passes, drawn after them and in the
  second pass at the depth they wrote, so that it covers them where they
  are drawn and is hidden where they are (logged once a selection's
  shadow takes part: `View selected body edges against other bodies:
  …`). The shadow of its faces is a fill (below): OCCT draws a shadow's
  triangles with their own groups' fill offset (the highlight look gives
  only colours), so it lies at its body's faces' depth. The Browser's
  hover takes the edges' object with the faces (its outline through the
  other bodies, opaque, at every zoom on purpose); its shadows in sight are
  hovers (below). Highlights drawn as objects of
  their own in the top layer (`OcctViewer::drawHighlight`, mitcad#5399: a
  selected face's, feature's, edge's or vertex's, a whole body's not drawn
  by shadows, a timeline hover's faces) on one body (`highlightBody`: a
  feature's faces only when all of them are on one body) follow it too.
  Their faces are filled with that body's own fill offset less 0.1 of a
  pixel's slope and 4 depth steps (a slope in front before, which let a
  stiffener's face show through a plate zoomed out), so they lie just in
  front of its faces, under the edges drawn over those. That offset alone
  let them out in front of a plate seen at a shallow angle as it did the
  faces, so since mitcad#7104 a selection's fills, a selected body's face
  shadows and a timeline hover's faces (`Role::Fill`, or a
  `Role::Highlight` that fills) are drawn only where they are in sight by
  the faces' own depth, which every full frame keeps (`keepOwnDepth`,
  below): before the first fill of a redraw's see-through parts draws, all of
  them are drawn against a copy of it in a framebuffer of the marks' own
  (`m_marks`), 0.1 of a pixel's slope in front of their faces, each with a
  mark of its own in its stencil, and the marks are copied into the view's
  stencil (`markFills`, one depth and one stencil copy); each is then drawn
  where its mark is. The view's own depth is never changed for them
  (mitcad#7913): it was swapped for the kept one and put back before, and
  in a reported multisampled frame a selected cylinder's fill was missing in
  every other square of 16 x 16 pixels in one part of the face, a pattern of
  the graphics card's and not of the facets; the kept depth left in such a
  square hides the fill (read from the picture, not reproduced). The highlights' nearer faces (below) are likewise
  drawn into their copy and not into the view's depth. A fill over several
  bodies (a feature's faces, a component's bodies: `fillsBodyFaces`,
  `app/view/BodyFills.hpp`) takes part so too; its lines are an
  object for each body, with that body's number (mitcad#7107,
  `OcctViewer::facesByBody`). Logged: `View fills
  against other bodies: at the faces' own depth`. The hovers in the
  immediate layers go by that depth too (mitcad#7106, `Role::Hover`): the
  view's own (OCCT's shadows in the top layer, of the item
  `OcctViewer::markHoveredItem` names before each frame: a body's part, a
  whole body, a plane, a row's of the pick list), the Browser's in sight, a
  hovered chain, the revealed body's edges in sight and the mark of a
  hovered plane. A hover starts without a full frame, so every full frame
  keeps what they need, its faces' own depth with the bodies' numbers: with
  the test at the lines' center that is the texture it reads anyway
  (`copyFacesDepth`), no copy more; without it one depth copy more
  (`m_own`). Their faces are fills like the ones above, the view's own hover
  and a hover drawn as an object each with a stencil bit of its own
  (`kShadowHoverMark`, `kObjectHoverMark`; the fills' marks take the other
  six), as the two may lie in one place, blended (a hovered plane and its
  mark). Their lines are
  drawn where the number is their body's against the faces' depth with the
  offset, elsewhere against that and, by the test at the lines' center, the
  faces' own (`drawHoverLines`; without the test as before); a plane is on
  no body and meets all of them so, with six depth steps allowed. The
  first hover of a redraw copies the numbers into the stencil (one stencil
  copy), the first fill marks (one depth and one stencil copy). Logged per hovered
  item: `View hover fills against other bodies: at the faces' own depth`
  and `View hover lines against other bodies: …`. In a stereo picture
  (Anaglyph 3D) fills and hovers meet the faces with the offset: what is
  kept is one eye's. What lies on no body goes by that depth too
  (mitcad#7107, `Role::Free`, named by `OcctViewer::markFreeStructures`
  after each change of the scene): the sketches' curves with their halos and
  their regions, planes and axes, the previews (a tool, an extended tool, a
  datum, a cut's removed material, guides and colored edges), a drag's
  stand-in (`app/view/ProvisionalMesh.cpp`), and the highlights and hovers of
  these; not those in a layer over or through the bodies. A region 5 mm
  behind a plate's face showed over all of it at 10 mm per pixel, its fill
  pulled a slope to the eye and the plate pushed a slope back. They are
  hidden unless they lie nearer to a body's face than this, by the faces' own
  depth: a flat fill 0.1 of a pixel's slope and 4 depth steps (rounding, as a
  fill over a body's faces); a preview's curved faces besides as far as two
  display meshes of one surface lie apart (0.5 mm, or the preview's own
  deviation if that is more) along the surface's normal, as a tool shares a
  hole's wall with the body but not its triangles, and so do a sketch's regions
  on a cylinder, a cone or a bore's wall with their highlights and hovers
  (`sketch::wrappedFace` lays them on it as triangles of their own and records
  how far those lie from it); a line 1.5 mm along the
  line of sight and 6 depth steps, as a curve on a round face lies off its
  facets. In millimetres (`BodyStencilFrame::allowance`), so that zooming out
  does not widen it; a line's and a marker's are worked out in the shader at its
  own distance from the eye (`BodyStencilFrame::freeReach`, W-352), as a sketch
  may reach from behind the eye to far away in perspective. Their lines are drawn once, by the test at the lines'
  center (`drawFreeLines`; as before without it). Their fills are blended
  over one another, so each group has a bit of the stencil instead of an
  exclusive mark, a sketch's regions and their highlights together; the marks
  are written in rounds, one for the bodies' fills and one for each eight
  groups (`giveMarks`: one depth and one stencil copy for each round). The
  markers of a sketch's points, of construction points and of the origin go by
  that depth too, with their highlights and hovers
  (mitcad#7897; the points' own layer, `m_sketchPointLayer`, counts with the
  others, `BodyStencilFrame::setPointLayer`). A marker has one depth across its
  whole size, so it is tested once, at its center, with a line's allowance, in
  the vertex stage of OCCT's point program (port patch 1840): hidden whole
  where a face hides its center, else drawn whole, brought in front of the
  faces under it. With its center's depth alone the half of a marker on a
  slanting face was cut off where the face comes nearer, and a point 5 mm
  behind the plate above showed the other half. At a face's edge the deepest of
  the faces at the center's pixel counts. Hovers of what lies on no body are
  drawn once, as what they are of, not in two parts by the bodies' numbers.
  Where the driver cannot make the point program, the markers go by the depth
  with the offset (logged). Logged: `View sketch and preview fills against
  bodies: at the faces' own depth` and `View sketch and preview lines against
  bodies: …`. Since mitcad#5809 a
  selection's fills (a face's, a feature's faces', a body's, a
  component's; not a timeline hover's or a light tint's) and a selected
  body's face shadows are drawn by objects of their own, without lines or
  picks, in the layer `selection fills` (`m_selectionFillLayer`), the last
  that is not immediate: blended once with the full frame, against the
  same depth (the frame's finish puts it back) and offset; the object in
  the top layer keeps the boundaries and the picks, its faces unfilled
  (`Aspect_IS_EMPTY`). A cut body's selected faces are filled from the
  section's clipped copy (mitcad#6956), and so are a timeline hover's faces,
  in the top layer (mitcad#6985); the lines of its cut edges are the copy's
  polylines too (mitcad#7648). In the top layer the fill was blended again in each
  redraw of the immediate layers over OCCT's copy of the frame, and one
  driver's frame showed it blended twice in 8 x 8 pixel blocks along the
  face's triangle edges. A fill is compared with its face, the same
  triangles drawn by another GLSL program, at 0.1 of a pixel's slope and 4
  depth steps, both when it is marked and when it is drawn; that is 5 to 6
  steps in perspective when something shown (a large sketch) reaches behind
  the eye. So every program computes its positions alike (`invariant
  gl_Position`, port patch 7905), and the fill of a feature's or a
  component's faces on a placed body is drawn from the body's own points with
  its placement (`facesAsDrawn`), not from placed ones (mitcad#7905: a
  graphics card showed gaps in 16 x 16 pixel blocks). Their lines (an edge,
  the faces' boundaries) are named `Role::Highlight` with the body's
  number by `markBodyStencil`. The top layer is immediate: OCCT draws it
  over a copy of the frame's colour and depth without the stencil, also
  alone for a hover. So while any highlight takes part, the frame's finish,
  after its second pass's edges, draws the faces once more into the depth
  alone, nearer by 0.71 of a pixel's slope for each pixel of the
  highlights' widest line beyond one (`kHighlightReach`) more than the
  second pass's faces (2.43 for a line 4 pixels wide), and keeps that
  depth with the bodies' numbers (one more depth-only drawing of the faces
  and one depth and stencil copy per full frame, `keepForHighlights`; the
  view asks for a full redraw when that starts or the widest line
  changes). A line one pixel wide so meets the other bodies' faces as the
  plain edges do; a selected edge 4 pixels wide reaches 2.3 of a pixel's
  slope from its centre in the isometric view, and against the second
  pass's depth alone its far side showed through the plate test's plate at
  10 mm per pixel (0.61 of the slope in front). A highlight's line lying on
  another body's face, or in front of it by less than that reach, keeps
  only its part over its own faces on that side. In each redraw of the immediate layers
  (`BodyStencilView` numbers those too, `pass`), the first highlight copies
  the numbers back into the stencil and is drawn where the number is its
  body's. The highlights' finisher (a second `BodyStencilFinisher`, last in
  the top layer, shown only while one takes part) swaps the kept depth in,
  draws them where it is another body's or none, and puts the depth back:
  three depth copies and one stencil copy per redraw of the immediate
  layers. A copy kept by an earlier full redraw than the view's last one
  is never used, and in a style without the frame they are drawn as
  before. Logged: `View highlights on bodies: …`, `View highlight lines'
  depth: 4 px wide, the faces 2.13 of a pixel's slope nearer` and `View
  highlight lines against other bodies: …`. Their faint copies through the bodies
  (Selection Through Bodies, a timeline hover's x-ray: its faces at a
  quarter of the hover colour and their boundaries opaque, without depth)
  show through on purpose (docs/ui-conventions.md, "A hover of something
  hidden", mitcad#5486; `tools/ui-edges-behind-plate-test.sh` checks both
  by pixels in the four edge styles in the isometric view,
  `tools/ui-selection-behind-plate-test.sh` and, for the bodies' colors and
  the hovers, `tools/ui-hover-behind-plate-test.sh` at a shallow angle; sketches and
  previews `tools/ui-sketch-behind-plate-test.sh`). A hover's faces in sight log how
  they are drawn, `View hover faces in sight: on <body> (its faces
  <factor>/<units>), fill offset <factor>/<units>, 50% see-through, <n> of
  <m> faces meshed`, when that changes; `tools/ui-hover-after-style-test.sh`
  checks the plate's hover tint in sight first, after a change of the
  visual style and back, and after another step was hovered in another
  style (the plate test once lost the tint in sight there). The macOS view draws through the same OpenGL path; the Metal
  render service draws the rendered style's image and no edges.
  A window selection of whole
  bodies decides by the bodies' boxes first (`OcctViewer::
  decideWindowByBounds`): a body whose box the window holds is taken, one
  it misses is not, both without OCCT's pick, which tests their
  triangles; only the bodies it crosses are left to OCCT. Only where the
  view picks bodies alone, as in a command's input of bodies: with no
  command it also picks features (mitcad#3075, `MainWindow::
  updateIdleView`), so OCCT picks every body there, with Only Bodies too.
  OCCT's apply of the window (`AIS_ViewController::handleSelectionPoly`)
  sets the selector's overlap detection itself, from the band's vertical
  direction (dragged up: crossing); `OcctViewer::orderWindowCorners` gives
  the band's first and last corners the heights from which OCCT reads the
  horizontal direction chosen at the release (to the left: crossing), the
  rectangle the same, and the view logs `3D view window selection applied:
  window|crossing` (mitcad#5997, `tools/ui-sketch-window-crossing-test.sh`:
  both directions, up and down, in the 3D view and in sketch mode;
  mitcad#6111, `tools/ui-window-selection-directions-test.sh`: the items
  taken by name in all four directions, with the default filters, with Only
  Bodies and, decided by the boxes, in a command's input of bodies).
  A left press that comes after a window's release but before the frame that
  picks it (a large design's frame takes long) has the window applied first
  (`OcctViewer::applyPendingWindow`, mitcad#6244), in the view it was drawn
  over and with its own direction and keys, and acts as usual after it: the
  press sets that state for its own click or drag. Logged `Window selection
  applied before the next press: its frame had not come yet`; the same
  test's part 4 (its driver step `drag-view-points-then-click`).
  The window's own pick (mitcad#5721, `OcctViewer::handleSelectionPoly`)
  runs with OCCT's automatic highlight off: OCCT would build a highlight
  presentation of each face, edge and vertex it selects and keep it with
  the owner, while `OnSelectionChanged` clears OCCT's selection at once and
  the view draws the selection itself (`setHighlights`). Each owner is named
  once per window (`itemFor` keeps its answers for the filter and for
  `OnSelectionChanged`). A window that keeps one kind (the main window's
  outside commands and sketch mode, `setWindowKeepsOneKind`; `onPicked`
  keeps the first kind of `preferredKindOrder()`) lets the filter take each
  owner of a picked kind untested, by its kind alone (`ownerKind`), and
  `windowItemsOfOneKind` tests and names the owners kind by kind in that
  order, stopping at the first kind with items: the faces, edges and
  vertices of a dense assembly are not named when its bodies are kept.
  Logged: `Window pick named: <n> of <m> owner(s), <k> item(s)[, one kind]`.
  Esc that clears the selection drops the picks not taken yet
  (`MainWindow::dropPendingPicks`): a window released whose pick waits for
  the next frame (`OcctViewer::dropPendingWindow`, logged `Window selection
  dropped: Esc before its pick`), a pick the view made that is still queued
  to `onPicked` (the `picked` connection is queued; logged `Pick dropped:
  Esc cleared the selection before it was taken`), and a pick `onPicked` holds until a job
  ends (logged `Pick while the model computed: dropped, Esc cleared the
  selection`), so what Esc cleared does not come back after the job.
  The frame that applies a window's pick draws only the immediate layers
  over the kept scene (`BodyStencilView::keepScene`, logged `Window pick: the
  scene kept, not drawn again`): the pick takes the rubber band away and
  highlights nothing, and the scene is drawn once the selection is applied.
  A slice of a large selection's highlights works as long as the last frame
  of the whole scene took, 30 to 200 ms (`view/HighlightSlice.hpp`), as each
  slice is shown by such a frame; where that frame takes longer, a quarter of
  it, up to a second (mitcad#6488).
  What a selection's frames cost (mitcad#6488): with `MITCAD_LOG_TIMING` the
  view logs what the bodies drawn hold (`View scene cost: <n> bodies of <m>
  shapes, <t> triangles and <e> edges; repeated bodies draw <p>% of the
  triangles and <q>% of the edges`), and each frame says whether it drew the
  `whole scene` or only the immediate layers over the `kept scene`. The faces
  or edges of one body are merged into one highlight by the values of their
  placement (`mergedHighlights`, `sameTransformation`; logged `View highlights
  merged: <n> asked, <m> drawn`): OCCT's `TopLoc_Location::IsEqual` compares
  the location objects, which differ for each item of an occurrence. A
  selected whole body's faint faces through the bodies are shadows of the
  body's own presentation, in a layer after the selection's fills that is not
  immediate (`m_selectionThroughFillLayer`): nothing is computed or uploaded
  for them, and a hover or a pointer move does not draw them again. The
  selection card's reads change nothing shown, so picking stops and starts
  again for them without a frame where no hover changes
  (`OcctViewer::setPickingSuspended`).
  What a large selection's highlights take is given back to the system once
  they are gone (mitcad#6488): a copy of each edge, its picks and its line
  buffers, and what a software renderer holds for the frames that show them,
  hundreds of megabytes over a large assembly. It is freed with the
  selection, but glibc's allocator kept it resident, so that the application
  stayed at the largest selection's peak; a loaded machine's was higher, as
  its slower frames cut the highlights into more slices. After the frame that
  no longer shows 100 highlights or more, `OcctViewer::returnSelectionMemory`
  asks the core (`give_back_selection_memory`, `core/ffi/src/selection_memory.rs`),
  which gives the free memory back where the process has grown by 64 MB since
  the last time, and the first time (`FreeMemoryRelease::with_step`; Linux
  with glibc only). Logged: `Memory after a large selection: <n> MB, <m> MB
  with the free memory given back (<t> ms)`: the first number less the second
  was free, the second is in use.
  A pick at a point (the hover, a click, a press, `itemAt`, `itemsAt`;
  mitcad#5721, mitcad#6083) costs by what lies under the pointer, not by
  what is shown: its ranking (`PickContext.cpp`) asks for the body behind
  each object once (`view/PickAnswers.hpp`, mitcad#6227; the answer looks
  through every body shown), each owner is tested once (`OcctViewer::PixelAccepts`), an
  edge's curve type is kept while its body is shown (`PickInfo::curveTypes`),
  and a face's triangle tree is made only when a line of sight passes
  through the face's box (mitcad#5877; the faces of a body share one box
  around them, so a line that passes beside the body tries none of them).
  Whether an object's hits go first or last or hide others is asked once for
  the object, and the narrow test under the cursor (`nearestOnRayFirst`)
  finds a surface's own triangles without going through its body's other
  faces and edges (`view/PickOwnParts.hpp`).
  OCCT builds the search tree of each face and edge at the first pick that
  meets it; the view builds them ahead (`OcctViewer::startPickTrees`,
  `buildPickTrees` in `PickContext.hpp`, mitcad#5877): from 50 ms after the
  frame that shows a change, in slices of 5 ms between events, not while the
  view turns, a button is held or the model computes. A pick before its turn
  builds what it meets, as does one that meets a face or edge of more than
  20 000 triangles or segments, too large for a slice.
  `itemAt` and `itemsAt` make no highlight. With
  `MITCAD_LOG_TIMING`: `Timing hover: <t> ms, <n> item(s) under the pointer,
  <m> object(s) looked up`.
- **Theme and icons** (`app/framework/Theme`, `Icons`): dark mode is read
  from the application palette (`isDarkPalette`), and the error, warning
  and accent colours and the `set*StyleSheet` helpers follow palette
  changes. The palette is the platform's, except on Windows 10, whose
  default style keeps a light palette in the dark app mode: there, while
  the app mode is dark, Qt's own style (QFusionStyle) with a dark palette
  of the neutral roles (`app/platform/WindowsTheme`, mitcad#1282).
  Preferences › Appearance › Theme (`app/framework/AppTheme`, mitcad#1330)
  asks the platform for a light or a dark scheme whatever the desktop's
  (`QStyleHints::setColorScheme`; System: the platform's own), and where
  the platform keeps its palette, sets the same palette of the neutral
  roles itself (`themePalette`), light or dark. The SVG icons are rendered on demand at the asked size and
  device pixel ratio. Their colours are roles (`IconRole`): each source
  `#rrggbb` stands for one role (outline, lit top, side and far faces, pale
  surface, hollow, construction, action, sketch, pencil, muted, the sketches'
  violet pencil of mitcad#2785 and mitcad#2869, status), and
  each role has one colour and opacity per theme, written as
  `fill-opacity`/`stroke-opacity`/`stop-opacity`; the same on every
  platform. Amber is for construction and inspection only. A disabled icon
  draws every role in the outline colour and the whole icon at 34 %.
- **Interface languages** (mitcad#1460, [translations.md](translations.md)):
  English is the source language of every `tr()` text. Each other language
  is a Qt Linguist file `app/translations/mitcad_<code>.ts` and a line of
  `languages.txt`; the build compiles it (`cmake/Translations.cmake`, the
  tool `tools/translations`) and the packages carry the `.qm` files with
  Qt's own `qtbase_<code>.qm`. `framework/Language` installs them in
  `main()` before any window or command definition takes its texts
  (`--language`, `MITCAD_LANGUAGE`, Preferences › General › Language,
  else the system's first language when MitCad has it), with a
  context-free part of the catalogue for texts whose context at run time
  differs from the source's, and keeps the English source of every
  translated text (the command search matches English names). A language
  is data: no code lists languages. The model's messages (mitcad#1284)
  stay English in the model, the JSON API, MCP and the command line; the
  application translates what it shows (`framework/ModelMessages`): a
  message is matched to its template, the English text of its Rust source
  with the values as `%1`, `%2`, ... (its id), and the template's
  translation (context `ModelMessage`, `app/translations/model_<code>.ts`)
  gets the values back, a value that is a message translated in turn. The
  templates are generated from `core/` (`tools/translations`, `messages`;
  `app/framework/ModelMessageTemplates.cpp`, checked by the ctest
  `repo.model-messages`), so the model needs no change to make a message
  translatable: a new message is a new template.

## Window layouts and the macOS layer

The Qt idle selection card uses the model's single-item `measure` query for
up to eight selected faces, edges or bodies, and the same query with `a` and
`b` for what lies between exactly two picks (mitcad#6968,
`app/framework/SelectionPair.*`). Results are cached until the
selection changes or the scene refreshes, so edits and undo invalidate them.
Full topological references remain in the tooltip. Floating cards size their
active page independently of the hidden sketch palette. The palette sits in
a scroll area in both layouts: in the floating command card it keeps its
rows at their size hint and scrolls when the card (limited by the view's
height) is shorter, instead of being squeezed below its hint (mitcad#470).
The idle page (the selection's card, the Autoselect rows) scrolls the same
way in both layouts: in the Docked layout a dock's minimum height is its
content's, so content that grows with the selection or with rows would make
the main window taller, up to past the screen (mitcad#412, mitcad#560). No
dock's content may raise its minimum height with what it shows; the window
logs its layout again whenever its size changes after it shows.

**The AppKit frontend is paused (owner 6.11.2026):** it is not built and
macOS uses the shared Qt UI ([macos-shared-qt.md](macos-shared-qt.md)).
What follows describes it as it was, for when native UI work resumes.

With `MITCAD_MACOS_NATIVE_UI=ON` (the macOS presets and releases until
6.11.2026), macOS builds carried both frontends and started Qt by default (mitcad#1056). The
preference `appearance/nativeMacInterface` (Settings › Appearance) starts the
AppKit frontend; `main()` reads it before the application object exists.
`--ui=native|qt` overrides it for one run; `--chrome` without `--ui` also
selects Qt. `--ui=native` requires the native build option. The start-up's
`Frontend:` line names the frontend and what chose it. The native frontend keeps
the single-document workflow and the macOS 14.4 deployment target.

`NativeMacWindow` owns an `NSWindow`, configurable `NSToolbar`, model
`NSOutlineView`, inspector, and collapsible horizontal feature history with
coloured icons and an in-row marker. Timeline filtering uses the shared
component filter while preserving model indices; playback skips boundaries
inside hidden feature runs. The native toolbar presents the shared project,
live-update and edit-lock status and opens the shared project menu.
Saved toolbars receive the Project item once when upgrading an older layout;
later status changes and application restarts preserve its explicit removal.
The menu bar, application delegate, Finder open requests, document edited
indicator, Services, text editing and window actions are AppKit's. The
application delegate forwards methods it does not override to Qt's previous
delegate, preserving application-state signals, activation hover updates and
secure state restoration. Startup disables Qt's native menu bar rather than
using plugin mode, so the Cocoa integration still installs Qt's delegate.
Dock reopen runs Qt's handler before presenting the
native document; termination and file-open requests keep the shell's policy.
The saved document frame restores both its origin and size; only a window
without a saved frame starts centred with the default content size. System
controls, semantic colours, fonts and sidebar material follow the running
macOS version and accessibility settings. The toolbar changes in sketch
mode; command definitions and saved shortcuts remain shared.

Where each command sits on the toolbar and in the menus is data, not part
of its definition (mitcad#1951): one JSON file,
`app/resources/layout/default.json`, lists the tabs, their groups with
their menus' commands, separators, submenus and buttons, the menu bar's
menus, and the commands on no toolbar, by command id and with keys only
(captions are translated in code). A command may show in several places
(mitcad#1975: the Surface, Sheet Metal and Manage tabs repeat Create
Sketch, Construct, Select, Material and the sheet rules); a place marked
`repeat` is never its home, the place its pins and its kind follow.
`CommandLayoutStore` reads it with the
user's layer (a difference from the default kept in the settings) at the
start and again only when the layout changes; the ribbon, both chromes'
menu bars and the macOS frontend build from the layout held in memory.
User-hidden groups remain in the layout for command lookup and customization.
The ribbon omits their widgets when constructing the toolbar.
`app.layout_coverage` checks it against the registered commands (app/
COMMANDS.md, *The layout file*).

The shared command registry validates shortcut proposals against commands
which can be available together, fixed application/menu keys and effective
alternate bindings. Profile-accepting model features also run in sketch
mode; other Model/Sketch pairs can share keys. A command of several
contexts can have its own key in each (mitcad#720; `shortcuts.<context>/<id>`
beside the all-context `shortcuts/<id>`); the window sets the current
context from its mode, and the actions carry that context's keys. Alternates apply only while
the proposed primary remains its default. Conflicting legacy custom
bindings remain saved for repair in Keyboard Shortcuts, but are disabled
at runtime with a diagnostic; their menu actions remain available. The
registry exposes the same effective keys for Qt actions, native dispatch,
NativeText hints and the shortcut overview.

The user's named sets of shortcuts (mitcad#7316, `ShortcutSets`) are one
setting of this computer, `shortcutSets/state`, with the name of the one in
use. The `shortcuts` groups go on holding the keys in use, so everything
that reads, exports or syncs them is as without sets; keys that come there
from elsewhere become a set of their own at the next start or reload
([app/command-notes/shortcut-sets.md](../app/command-notes/shortcut-sets.md)).

Keys are stored as the US layout's. MitCad's own key handlers beside Qt's
shortcut map (`ShortcutSequenceWait`, `DisabledShortcutNotice`,
`CommandSession`'s in-command keys, a few fixed Ctrl keys) match a key by
what it types first; a key that types a letter of a non-Latin script and
matches nothing is matched again as the Latin key at the same place, read
from the native code (`framework/KeyPosition.hpp`, mitcad#5001). Latin
layouts and text fields are not touched. A key that types a character with
AltGr, which Windows reports as Ctrl+Alt, is the focused text field's and
never a shortcut's (`framework/TextFieldKeys.hpp`, mitcad#5457). The
tables of native codes are checked against each system's own layout data by the unit test
`keyboard_layout_input` and the UI script step `key-layout`
(`platform/KeyboardLayoutInput.hpp`: Windows' layout files, macOS's
`UCKeyTranslate` data, X11 and Wayland's XKB data through xkbcommon).

`CommandPresenter` separates command-session actions and displayed state
from controls. `NativeForms` builds real AppKit inputs from `InputDef`;
`CommandPanel` remains the Qt presenter. Active selection rows keep the
text supplied by `InputDef::emptyShows` in the *Selecting…* caption or
show that text on its own when the frame does not fit (mitcad#4892).
`CommandPresenter` refreshes its selection colors through the common
`commandInputColors` allocator when the command state or the view's
background tone changes. Both form swatches and viewport highlights take
those colors from the presenter.
Only one presenter is attached to a command. A preview being computed goes
to `setBusy` (the Qt panel's busy mark beside OK and Cancel, which changes
no size, mitcad#1907), not to the
message. The AppKit form lays its captions and controls out as the
shared form does and hands its OK and Cancel to the window as a footer
under the scrolling inputs; its value fields run the shared
`ParameterField` expression tools on hidden Qt proxies
(`NativeControls`, mitcad#815). Secondary dialogs and Settings use `NativeDialogs`, which binds
the existing hidden Qt presenter models and signals to AppKit controls.
Those widgets initialize their existing workflows but are never drawn.
Presenter-tree events and control/model/selection signals coalesce into one
queued native refresh; unchanged AppKit properties are left alone. A 500 ms
safety net covers Qt properties without notify signals, including model
replacement, row hiding and index-widget changes. Its model check hashes
visibility and widget identities without reading model data or allocating
description strings; nodes and selection are rebuilt only when dirty.
Sketch inline editors follow presenter/ancestor geometry events and their
host's move, resize, screen and backing-property notifications.
File and colour panels use explicit AppKit sheet hosts. File presenters
select widget-backed storage before setting their initial file and filter,
so AppKit can read them without showing a Qt chooser. Native alerts and
secondary modal sheets preserve existing synchronous result semantics;
native command previews, inspections and commits use the asynchronous model API.
Physical Properties carries ordered section and label/value rows through
`Inspection::report` into a shared `QFormLayout`. Each value is a plain,
selectable label and only body/Total section headings are emphasized. This
keeps both frontends' two-column report semantics without flattening an
HTML table or drawing interactive widgets as images.

The Comments window uses the same bridge for its six-column native outline,
reply hierarchy, status filters and actions. Its shared presenter retains
selection and scroll state while model commands refresh the rows; selecting
a comment selects and frames its target. Model accessibility roles carry
the full comment and reply content into AppKit rows. Comment pins remain
shared viewport overlays, and the native navigation bar and chat panel use
the shared To-do Pins action and To-dos attachment toggle.

Child windows of a presenter (context menus, message boxes) are not part of
its native structure, so they never rebuild its controls or move their
keyboard focus. A presenter can opt its outline into row drags
(`setNativeRowMoves`): it keeps the rules, the outline carries the drag. The
Projects panel uses that and gives the native window its tree keys
(`ProjectsPanel::treeKey`) and a visible row name editor
(`ProjectsPanel::setNativeEditor`, `platform/macos/NativeProjects.mm`), so
the native outline drives the same project actions (mitcad#816).

The viewport alone remains Qt/OCCT content. A standalone viewport host is
embedded as a native sibling of the AppKit panes through the public
`QWindow::fromWinId(NSView*)` and `QWindow::setParent` APIs. No private Qt
platform API or replacement geometry/rendering kernel is used. AppKit owns
the outer window and resizes the embedded drawable; general Qt overlay
buttons are suppressed. A failed native attachment is reported at startup
instead of leaving an unusable canvas. OpenGL focus, frame pacing, fullscreen,
display changes and hardware rendering require the manual checks in
[native-macos-ui.md](native-macos-ui.md).

The following layouts describe the retained Qt frontend.

`chromeStyle()` (`app/framework/ChromeStyle`) picks the layout at start-up:
**Docked** (the ribbon in a toolbar, the panels in docks) or **Floating**
(the default everywhere since mitcad#429; the Browser's Rows background by
default on every platform, mitcad#2144). Preferences › Appearance › Layout chooses
one for the next starts (`appearance/layout`, `layoutPreference()`; a change
offers to restart, `framework/Restart`), and `--chrome=docked|floating`
overrides both for a run (mitcad#419). `MainWindow` builds either from the
same panels, so object names and the positions the UI tests click are
the same in both. The ribbon's workspace tabs are Solid and Build
(mitcad#375: slot-profile assemblies, whose commands call only the
model's BUILD commands and queries; app/COMMANDS.md, *BUILD*), with Sketch
after them while a sketch is edited; while a drawing is open the Drawing
tab alone (Cut Sheet for a cut sheet) holds the drawing's tools and the
drawing covers the whole 3D view (mitcad#1008; app/COMMANDS.md,
*Drawings*); the AppKit frontend lists BUILD's commands in a menu and
shows the Drawing and Cut Sheet tabs the same way (mitcad#1073). Before
them all is the Start tab (mitcad#1258; app/COMMANDS.md, *The Start
tab*): a page without groups, for which the window shows the Start page,
a child of the 3D view covering it as a drawing does, the cards and docks
hidden meanwhile; the AppKit frontend shows the same page over its
embedded view and hides its cards (`NativeMacWindow::setStartPageShown`).
Its designs' browser (mitcad#1301, `app/files/StartBrowser`) lists the
recent designs and the projects as File › Open from Project's data does
(`app/projects/ProjectBrowserData`, `readProjects` on a thread), with one
search over every project and the recent list.

Docked has a look of its own, `WindowStyle` (`app/framework/WindowStyle`,
mitcad#251), the same on every platform and in both themes: the docks and
the ribbon's toolbar are raised surfaces (slightly lighter than the window,
rounded, 6 px apart: the main window's separators are the gap and paint
nothing); each dock's title bar is a `PanelTitleBar` with its title in
small grey text, preserving its spelling, and float and close buttons that
show while the mouse is over it (the timeline's is a strip at its left); one accent colour, the
icons' action blue (`actionColor`), is the palette's Highlight and Accent,
the selected rows' rounded bands (28 px rows, `stylePanelTree`), the
timeline's selection and its marker's handle, and the ribbon's selected
tab's pill; the Command panel's Autoselect has a section title instead of a
group box. The colours (`windowColors`) follow the platform palette's theme
and are set again when it changes. On Windows 11 the title bar takes the
menu bar's colour, with Mica and rounded corners, and the font is Segoe UI
Variable (`app/platform/WindowsFrame.hpp`).

Floating is a full-window 3D view with the panels over it:

- `TitleBar`: one toolbar-high row under the native title bar (the content
  extends under it; empty parts move the window): Undo and Redo, the
  ribbon's tabs as a segmented control, the document name with the project
  indicator beside it and the command search. Finish Sketch stays in the
  ribbon's Finish Sketch group and the Sketch Palette.
  Under it the ribbon in
  `Presentation::Mac` (capsule groups whose name opens a menu of all their
  commands), and the update and remote notices. That is macOS's header
  above the view; on Windows and Linux (`floatingTopCards()`, mitcad#425)
  only the menu bar is above the view, and the title bar row (a `GlassCard`,
  `titleCard`), the ribbon's groups (`Ribbon::setGroupCards`: each group a
  card, the ribbon masked to them) and the notices (`noticeCard`) are rows
  of cards over the view's top (`FloatingLayout::addTopRow`). View ›
  Toolbar Panel (mitcad#2426, `MainWindowToolbarPanel.cpp`) hides the
  toolbar panel's row by one application setting for every window
  (`FloatingLayout::setRowHidden`; Docked: the panel under the top bar);
  `ToolbarPanelReveal` keeps a thin band under the top bar whose pointer
  rest shows the row over the view without moving the cards (Docked: the
  panel taken out of the top bar over the view's top) until the pointer
  has left it and nothing opened from it is open.
- `GlassCard`: the rounded Browser, Command and Timeline cards and the
  message band's card. The Command card shows only while it has something
  to say. There is no status bar; messages go to the message band right
  above the timeline (mitcad#1042: `MessageCenter` keeps the session's
  messages and what the band shows, by `MessageLog`'s rules; `MessageBand`
  is the band's content, `MessageHistory` the history over the window,
  and with `Scope::Warnings` the warning history of Show Warning History;
  `PointerNotice` shows a warning or a refused action beside the pointer
  while Preferences › Appearance › Warnings at cursor is on, mitcad#4510;
  `FloatingLayout::setMessageBand` keeps the band's row below the other
  cards; the stub's × is `MessageCenter::dismissStub`, `MessageLog::dismiss`,
  which frees the row until the next shown message, mitcad#5787). Docked
  keeps its status bar, with a button for the same history.
  An error carries what it is about (`MessageEntry::subject`, mitcad#2181:
  `parameter/<name>` for a refused parameter command, `feature/<uid>` for
  a failed feature, `command/<cmd>/<target>` for another refused model
  command, mitcad#3715, or `command/<cmd>/unreadable` for one the model
  could not read, mitcad#7729); `MainWindow::resolveMessages` takes it from
  the band and the status line when that is put right (a successful
  parameter command, the feature computing again after `refreshScene`, the
  same model command's success, `MainWindow::resolveCommand`).
- `FloatingLayout`, the central widget, owns all card geometry: cards are
  anchored to the view's corners (Browser upper left, Command upper right
  under the orientation cube, Timeline along the bottom), sized by their
  content up to a share of the view, laid out in one queued pass. A
  Command card taller than the room under the cube grows up to the top
  first, the cube moving to its left (the right inset), before it scrolls
  (mitcad#655). The upper left cards (Projects, Configuration, Favorite
  Parameters when the user shows it (mitcad#2203), Browser)
  are one column (mitcad#1020): they share its height, each at most its
  content's, the rest evenly or by the user's split, which a drag of the
  gap between two of them sets (`shareColumn`, `floating/leftSplit`). It gives
  the view the free margins (`OcctViewer::setOverlayInsets`) and covered
  rectangles (`setCoveredRects`): the cube and its buttons stay clear of
  cards (a cube the user moved, mitcad#3347, by its own resolution against
  the room and the cards `setCubeRoom` gives, `view/CubePlace.hpp`; the
  cards never move for it; the cube's Pan and Zoom drag controls,
  mitcad#3794, `OcctViewerCubeNavigate.cpp`, lie inside the same square,
  so its footprint holds them), picks and logged click positions avoid them, and Fit, Home, the
  named views, the standard views, Look At and the orientation cube's
  turns (`setViewCubeFit`, mitcad#2684) fit the model into the free area
  (`fitToFreeArea`, also with the top rows alone); with Keep zoom on cube
  turns and face views a cube turn (a face, an edge or a corner,
  mitcad#3096) or a turn straight onto a face keeps the zoom instead. Cards
  take the mouse only inside their rounded rectangle. No card starts above
  the bottom of the header (the title bar row, the ribbon, the notices),
  whose size and place the layout follows too (mitcad#419), or above the
  last row of top cards (mitcad#425), whose cards the view gets as well
  (`OcctViewer::setTopCards`: the free area starts below them, picks are
  refused inside them only, so that the view picks between them). The
  Browser's card is as high as its rows down to the card below it, then
  scrolls (`maximumContentHeight`).

**Why the cards are windows.** With `glassActive()` (macOS 26+, Floating,
no `--no-glass`) a card's material is the system's Liquid Glass
(`NSGlassEffectView`). Qt's OpenGL content covers any native view inside the
main window, so each card is then a frameless top-level window of its own
(`GlassCard::setWindowed`), attached as a child window of the main window
(`mac::attachGlassWindow`), and the window server composes the glass over the
real 3D view. Without glass the cards are child widgets that paint their own
material. `GlassCard` and `FloatingLayout` hide the difference: card places
are slots in parent coordinates mapped to the screen and kept there when the
main window moves, resizes, minimizes or goes full screen; card windows stay
out of the Window menu, the window cycle and other Spaces; a card window
without a focused widget forwards keys to the main window's focus widget
(`GlassCard::forwardKey`); a command panel that focuses a value field
activates its card window first when another window of the same main window
has the keys (`focusField` in `CommandPanel.cpp`); logged positions are in
host window coordinates (`GlassCard::mapToHost`). Their visibility follows the
owning `FloatingLayout` page as well as the physical window: switching document
tabs hides every native card, and background message updates only change its
requested state. Returning to the page restores that state. Moving the document
to another frame also replaces the layout's physical-window event filter.

Dialogs modal to the main window are sheets on macOS (`app/framework/Dialogs`:
`prepareModal`, `sheetWarning`, `sheetInformation`, `sheetQuestion`). On
macOS Preferences is `SettingsWindow`, a pane per Preferences page whose
changes apply as they are made, and About is the standard About panel.

Preferences' pages are tables in `app/view/PreferencePages.cpp`
(mitcad#5812): `allPreferencePages()` lists the pages under their groups
(Look, Work, Files, Input, Connect) with their ids, names, one-line
descriptions and search keywords, `preferenceSections()` their sections,
and `preferenceRowPlaces()` the page and section of every row of the
forms that `ViewController::showPreferences` builds, by a control's
object name; `composePreferencePages` moves the rows there at run time.
The Preferences dialog, the macOS Settings window and Restore Defaults
(`app/view/PreferencesRestore.cpp`) take their pages from these tables,
and an old page id such as `display` opens the page that holds the
setting asked for (`resolvePreferencePage`). Where a new setting goes:
[app/COMMANDS.md](../app/COMMANDS.md#preferences-pages-and-where-a-setting-goes-mitcad5812).

A field whose value or starting value a preference gives has a settings
button after it (mitcad#3246, `app/framework/PreferenceLinks`): one table
maps the fields to their settings by the Preferences page's id and the
setting's control's object name, which stay the same in every interface
language, and each design window's `ViewController` registers the opener
that its command panels and Sketch Palette call
(`ViewController::showPreferences(page, query, control)`: the Preferences
dialog, or the macOS Settings window also when already open, on the page
with the control shown, painted and focused). The panels and the palette
know only the link's id, not the view.

The default Qt frontend also uses macOS presentation for Command Search
and Edit Parameters. Their platform helpers use the system font, SF
Symbols, native search fields and buttons, and palette-derived table and
selection colours. Layout dimensions are logical pixels, so the controls
and their icons follow the display's backing scale. Parameter editing and
command dispatch stay in the shared widgets; the appearance does not
change which frontend is selected.

The shared `MacDialogs.hpp` extends those conventions to library/part,
browser/project/settings and render/build dialogs (mitcad#645): native search
fields and SF Symbols, source lists, unframed sections and readable tables.
Unchecked table cells have an explicit palette-derived checkbox outline;
checked/mixed cells retain native painting, and the model/delegate keeps
mouse and Space editing. Library tiles use rounded image selection and a
separate caption highlight. Role-based `QDialogButtonBox` layouts follow the
platform's button order; explicit primary defaults prevent auxiliary actions
from taking Return. Escape follows each dialog's close/cancel path, including
stopping an active or queued final render. Icon-only controls retain their
accessible names and tooltips. Shared UI labels use the single ellipsis
character; menu/log-name normalization accepts both forms.

The AppKit print managers use the shared `MaterialsPanel` and
`ProfilesPanel` controllers, including own-place library editing and
no-design operation. The platform bridge preserves their outlines,
swatches, settings and destination menus. Explicit field-focus requests
carry F2 and newly created items' focus/selection to AppKit; opted-in
appearance-list keys call the shared removal handler. Native divider
sizes survive presenter rebuilds through the retained splitter.

**The platform layer.** `app/platform/MacChrome.hpp` declares the
AppKit-only functions in `mitcad::mac`: SF Symbols as icons in the palette's
colours (`symbolIcon`), menu images hidden in the menu bar and shown in the
ribbon's menus, the hidden native title, the glass child windows, the About
panel and `captureOwnWindows` (the application's own windows as the window
server shows them, for tests). `app/platform/macos/MacChrome.mm` implements
them (Objective-C++, ARC); elsewhere they are inline stubs in the header, so
portable code calls them without `#ifdef`. `app/platform/WindowsFrame.hpp`
does the same for Windows (`mitcad::win`): the Docked window's Windows 11
frame through `DwmSetWindowAttribute` (skipped before build 22000, decided
at run time) and the Segoe UI Variable font, implemented in
`app/platform/windows/WindowsFrame.cpp`. `app/platform/PrecisionTouchpad.hpp`
is the same for a Windows precision touchpad's three-finger slide
(mitcad#3624): Raw Input and the HID parser in
`app/platform/windows/PrecisionTouchpadWindows.cpp`, the reports' frames
and slide in the plain C++ `PrecisionTouchpadReports.hpp`, the slide handed
to the view as the pan gestures Linux's platforms give. The Cocoa Qt
backend delivers raw touchpad contacts to the 3D View (mitcad#3622).
`OcctViewer::macTrackpadTouch` sends their movement through the same
contact tracker and three-finger action mapping. `Q_OS_MACOS`
branches in portable files are for Qt-level behaviour only (the GL format,
shortcuts).

## Design file

A design is one `.mitcad` file. **Single-file design** (format 2):
`{"format": "mitcad", "version": 2, "units", "parameters", "features":
[{"uid": "F3", "type": "extrude", ...}], "bodies", "marker"}`, plus
`components`, `occurrences`, `active_component`, `root_component`, a
feature's `component` when present, named `views` and `analyses`. Version 1 files
are converted on open. Parametric geometry is not stored; a feature that
split bodies keeps the volume and centre of each piece (`split_pieces`,
mitcad#408) so the pieces keep their ids. Imported bodies
live in base features as OCCT binary BRep, zlib + base64
(`{"format": "occt", "compression": "zlib", "size": n, "data": "…"}`,
`core/model/src/features/base.rs`); their faces are named
`<feature>:import(<j>)`. A base feature added from shapes (an import, the
`.f3d` import's fallbacks) is evaluated from those shapes the first time
(`Kernel::adopt_shape`, mitcad#244): the body its data reads as, without
reading the data back, sharing the shape's B-rep and keeping what was
measured of it that does not depend on face names. Later evaluations read
the data. A body whose bodies before it were taken out of its base
feature (Find Repeated Parts, mitcad#1277: copies made occurrences of one
component) keeps its id and face names by its entry's `number` and
`first_face`.

**Design in a project** (format 3): a project is a folder with the
marker `.mitcad/project.json`. Designs inside keep base-feature B-rep
data in a content-addressed store, `.mitcad/brep/<aa>/<sha256>.brep.zlib`,
referenced as
`{"format": "occt", "compression": "zlib", "size": n, "sha256": "…"}`.
Store files are written once, before the design file, so the JSON stays
small and diffable. A file is version 3 only when it has such references.
Opening resolves them from the nearest enclosing project and checks size
and hash; missing data fails its base feature with a message. The
display (the Origin folder, View › Show's hidden
kinds, also those of occurrences, mitcad#5530, the folders' eyes, the
bodies and sketches whose Selectable is off, mitcad#3244, and the rest of
`DisplayState`) is the design's and versioned with it (`display`,
mitcad#7679); only Isolate is per user, kept out of versioned files in
`.mitcad/local/display/<path>.json`. Before, the whole display was there:
a design without a `display` takes the local file's when it is opened,
unmodified, and its next save writes it into the design; one with a
`display` (an empty one too, `Document::own_display`) wins over it. A
change of the display alone is therefore a change of the design with an
undo label that names the version (`Document::changes_since_saved` leaves
out Isolate's steps), but not one to those who link it
(`document/design_digest.rs`: the digest of a link leaves out the
display, the statistics and the preview) nor to a sync that finds the
other side changed more (`same_but_display`, below). The origins of a
component from a library are hidden without an entry
(`document/library_origins.rs`). The Display States
(mitcad#5530, `document/display_states.rs`), the display saved under
names, are the design's: they stay in the design file (`display_states`)
and are versioned with it. A render shot, a drawing view (its
`display_state` subject) and an export can name one without applying it
(mitcad#5538): `Document::display_state_instances` puts the state into
copies of the display, the bodies' attributes and the assembly and lists
the placements it shows (`instances_with`), so the document, its undo
history and its own display stay as they are. The application chooses
them in the Render workspace, a base view's panel and File › Export
(mitcad#5547); a render of a shot with a state makes its scene from the
model (`app/render/DocumentScene.cpp`, the scene `mitcad-cli render`
shares) rather than from the bodies the 3D view draws. Autosave and the import
process always write single-file designs (format 2).

**Size limits on reading** (mitcad#928): a design file and its project's
store come from other people too (git, cloud sync, zip), so sizes are
checked before anything is inflated (`features/base.rs`,
`build/sources.rs`). A B-rep's `size` is at most 512 MiB (`MAX_SIZE`)
and at most 64 times its zlib data plus 1 MiB (`max_inflated`); all the
B-rep data one file decodes, inside it or from the store, is at most
2 GiB (`MAX_FILE_SIZE`, a per-thread `FileBudget` while `load_state`
reads). A library source's design text in the store is inflated to at
most 512 MiB and `max_inflated` of its store file, and the sources'
texts together to at most 2 GiB; a store file that decodes to more is
"damaged" and leaves the source a reference with a warning.

**Id numbers on reading** (mitcad#929, mitcad#944): a session hands out
new ids by counting on from the largest its design holds: components
(`C<n>`), occurrences (`O<n>`) and their numbers, features (`F<n>`),
sketch points, curves and texts (`p<n>`, `c<n>`, `t<n>`) and constraints
(`k<n>`), library sources (`S<n>`), drawings (`D<n>`), their views,
annotations, cut-sheet parts and export counts. A file chooses those
numbers, so reading refuses any of them in the top `ID_RESERVE` = 2^20
numbers of its type (`core/model-base/src/ids.rs`: at most
`LARGEST_U32_ID` = 4293918719, a feature at most `LARGEST_U64_ID` =
18446744073708503039; `file/id_reserve.rs`), in the words of a malformed
id: `components[0]: invalid component id C4293918720 (at most
C4293918719: …)`. The id text forms themselves still refuse only the
type's largest number, so commands name the ids a session handed out.
This reserve was chosen over allocation that can fail at every counting
site: one rule on reading covers them all, and every session keeps about
a million ids of each kind, far more than it makes, so counting on never
overflows (a panic in Debug, a wrap to duplicate ids in release before).
A design that came in just below the bound and was saved with ids in the
reserve is refused on reading like any other such file.

Autosave publishes immutable snapshots named
`<session UUID>.<generation UUID>.mitcad` in the user's recovery folder.
An atomic replacement of `<session UUID>.json` (autosave metadata version
2) points to the completed snapshot. The prior snapshot remains until that
replacement succeeds, so failed or interrupted updates preserve the last
completed generation. Recovery still accepts metadata version 1 with its
fixed `<session UUID>.mitcad` snapshot. Snapshot names are validated before
recovery reads them; obsolete generations are removed after publication or
when the session is discarded. Every document window owns its own UUID,
manager, write pool and lock, so a normal close removes only that
window's records. Recovery selects all healthy records and restores each
into a separate document owner, reusing an initial empty window once.
Live/lock/remote controllers remain document-owned; their session comes
from that document's autosave UUID. Library updates, favourites, broker
credentials/notices and the debug log remain process services. The debug
log's design fact lists all open document paths.

`DocumentSession` divides the configured process model-cache budget among
live document owners, returning shares when an owner closes. A busy model
receives the current share through `whenIdle`, after its worker releases
it. Loading a replacement uses that owner's share, rather than the full
process budget. The on-disk result store remains shared.

Code: `Document::save_file` (atomic: temp file renamed over),
`load_design`, `from_json_at`, `from_json_in` with a `BlobStore`
(`core/model/src/file/project.rs`: `FsStore`, `MemoryStore`; `core/vcs`
adds `GitTreeStore`). `mitcad-cli project init` and
`convert --format v2|v3`. `project init` writes:

```
# .gitattributes
*.mitcad text eol=lf merge=binary
.mitcad/brep/** binary
# .gitignore
.mitcad/cache/
.mitcad/local/
.*.tmp
*.points/
```

`*.points/` keeps the point data folders of survey scans beside their
designs (`<design>.points`, mitcad#3434) out of a project's versions; the
project's listings leave such folders out also where an older project's
`.gitignore` lacks the line (`core/vcs/src/projects/files.rs`,
`is_point_data_folder`).

`eol=lf` protects files from `core.autocrlf`; `merge=binary` makes git's
own merge treat a design file changed on both sides as a whole-file
conflict instead of producing valid JSON of a broken design. Temp files
of an interrupted save are `.<name>.<process>.<n>.tmp`. A save creates
its temporary file exclusively. On Unix the temporary file is private
to its owner and a regular file's permission bits are restored before
replacement. On Windows the temporary file's create, the rename and a
design save's check that its file can be written are retried for up to
10 s while another program holds the file or its folder (a sync client
or a virus scanner on a network share: access denied, sharing and lock
violations; `file::rename_retrying`, mitcad#4218), and a file marked
read-only is refused at once. A failed write names its step and the
cause in plain words ("could not replace it with the temporary file
written beside it: access was denied for more than 10 seconds: …"), and
a design save's error shows the path with Windows' own separators
(`file::shown_path`). The application keeps a save's failure in the
recent actions of a report sent after it ("save failed: Could not save
…", in English as the model wrote it; `MainWindow::noteSaveFailure`,
tested through the UI by `tools/ui-save-failure-report-test.sh`). On the
real file system, `core/model`'s `file::share_tests` save, save again and
save as through a share path in Qt's form (`//localhost/C$/...` on
Windows: the drive's loopback share, so the SMB server's sharing rules
apply; `MITCAD_TEST_SHARE_DIR` names another share folder) while a
stand-in for a sync client reads the file letting others only read it,
and the Windows UI test `app.ui-windows-share-save` does the same through
the application, with a refused Save As whose message shows the share's
path as `\\localhost\...` and the feedback report sent after it.

### Version history

`core/vcs`, gitoxide (`gix =0.88.0`, default features off: only `sha1`,
`index` and `blocking-http-transport-reqwest` for libraries over HTTPS,
mitcad#1224; a default feature pulls in an MPL-2.0 crate). No gix types
in the crate's API. JSON commands: [reference/README.md](../core/model-api/src/reference/README.md)
("Version history").

- MitCad commits only when the project folder is the root of a git
  repository, so a user's enclosing repository is never touched.
- A version is a commit built from HEAD's tree plus the saved paths (like
  `git commit --only`), adding the B-rep files they reference and removing
  unreferenced ones. `index.lock` is held for the round and only committed
  entries change, so the user's staged changes survive and `git status`
  stays clean. No commit when nothing changed, HEAD is detached, or a
  merge/rebase is in progress. Before deleting unused working-tree B-rep
  files, the scan includes hidden design backups. Project metadata and
  nested projects are outside that scan.
- Store reads and version recording refuse symbolic links in the metadata
  directory, store, shard directories and files. Before adding a store file,
  recording checks its complete zlib stream and SHA-256 of the uncompressed
  data with bounded streaming memory. Project clones persist
  `core.symlinks=false` before checkout, so remote links become plain text.
- Author: the repository's own `user.name` and `user.email` (New Project
  and Project Settings write them), else git's configured user, else
  Preferences' default author. Messages end with trailers
  `Mitcad-Version` and `Mitcad-Format: 3`.
- A file's history is HEAD's first-parent chain, following content-
  preserving renames. Open, Restore and Compare follow that lineage even
  when another design previously used the current filename. Explicit
  versions outside the first-parent chain use the requested path. Older
  versions are read from the commit tree with `GitTreeStore`, no checkout.
  Restore writes the old content back as a new version; history is never
  rewritten.
- **Comparison** (the crate `core/model-diff/`): two document snapshots are
  compared in model terms without computing them (parameters by name,
  features by uid with moves, definition fields, sketch elements,
  components, bodies, views; optionally computed volumes and areas). The
  model has no git: the vcs `diff` command reads texts from trees, the
  bridge's `diff_documents` compares open documents.

In the app (`app/files/MainWindowVersions.cpp`): Save in a project with
history writes the file, then commits on the UI thread (it reads saved
files, not the document); a failed commit leaves the file saved. A save
makes the design's text once (`core/model/src/file/mod.rs`, `FileText`:
the comparison with the file and the file written share it), and the
version's number and status walk only the commits made since the
repository's history was read last (`core/vcs/src/history.rs`, kept in
memory by HEAD's commit; mitcad#7379). The log's `Save times` line has the
parts of each save ([command note](../app/command-notes/save-times.md)). The
message is the undo labels since the saved state
(`changes_since_saved`), excluding Isolate's. Before
overwriting, Save compares the file's blob ids in the folder and HEAD
(`status`) with those at open/save and asks on a mismatch. A file renamed
outside MitCad (`status`'s `renamed_from`) takes what is isolated along
(`follow_rename`), and the next save records the rename first. Projects
are made by the core's `create_project` (below); an older project without
history gets it from `init_project_history`. Autosave never records a
version. Saving a recovered design over its original asks for
confirmation if the original cannot be compared. Save with Description
during Edit in Place records a version of the linked design through the
same path as Save in that mode. In that mode Save As (its places, Save As
to MitCad Cloud) and Save to Project refuse before any dialog: the
window's document is the linked source with the assembly around it, and
the source keeps its file (mitcad#4278). The source save records the
source's path only, and a holder's save records the holder's paths only,
so a holder never gives a shared source a version
(`tools/ui-edit-in-place-versions-test.sh`).

The Version History window (`app/files/VersionHistory.cpp`) reads history
on its own thread with its own `Project` (a project is single-threaded):
the list first, then per-version summaries. Geometry comparison runs as a
job on the model worker. Open loads a version as a new untitled design;
Restore saves or drops unsaved changes first. The window works from the
file's path alone, so the Start page and the Projects panel show it for a
design that is not open without reading the design; only the comparison with
the open design and the links to its Browser need the open one. Each Save keeps a 256 px
preview in the user's local app data, `thumbnails/<blob id>.png`.

**Releases** (mitcad#3548, `core/vcs/src/releases.rs`): Mark as Release
records one small JSON file per release, `.mitcad/releases/<id>.json`
(the persistent id, the name, the version's commit, the design's path and
blob there, who and when, and an order), as a version of its own, so a
design's file, its version numbers and its comparisons do not change, and
two working copies that mark releases meanwhile never conflict in a sync
(new files on each side). A design's releases are the records whose
commit and path are one of its history's versions, or, for a commit a sync
replayed, whose path and blob are; the history follows renames, so do the
releases, and each design has its own. The current release is the one
marked last (the highest order, then the time). The model has no git: the
application asks the vcs `release_of` for the release whose content the
open design's saved file (or an opened version) is and gives its name to
the document (`set_version_release`), which keeps it with that revision
only, so the title block's `{release}` field is blank after any change
and for content no release has.

**Milestones** (mitcad#8118, `core/vcs/src/milestones.rs`): a version named
as a point to find again, recorded as a release is, one file each in
`.mitcad/milestones/`, and apart from the releases. Renaming and removing
change that file alone. A linked component shows the milestone it took: the
model's `links` query gives the digest that the link records of the design,
and the application asks the vcs `milestone_of` with it which milestone's
design file has that digest, so the name stays right once the file has moved
on. It asks when the links or their files change and when a milestone or a
sync did (`MainWindow::markChangedLinks`, `showMilestonesOfLinks`).

### Remote repositories

gix has no push or checkout, so the network operations of projects run
the system's git (component libraries over `https://` excepted, below)
(`core/vcs/src/remote/cli.rs`; the program chosen in Preferences, else
`MITCAD_GIT`, else `PATH`, on Windows also Git for Windows' usual folders;
2.34+): `ls-remote`, `fetch`, `push`,
`clone`, `merge --ff-only`. Preferences' program reaches remote work
through `set_git_program` (`GitChoice`, held under a lock): the
application never writes it to the process environment, since git is
looked up on other threads and a `setenv` while another thread reads the
environment is undefined behaviour; a run going on keeps the program it
was started with (mitcad#6034). TLS, SSH and credentials are git's (SSH
agent, credential helpers). git runs non-interactively (no stdin,
`GIT_TERMINAL_PROMPT=0`, `setsid` outside Windows), with `LC_ALL=C` so
failures can be classified (`errors.rs`), `GIT_ALLOW_PROTOCOL` limited to
ssh/https/http/file, and `-c core.autocrlf=false -c core.eol=lf`. Runs
are cancellable and time out after 5 minutes without output. MitCad never
handles passwords: URLs with credentials and `ext::` helpers are refused,
and credentials are hidden in output.

A repository's own git configuration is untrusted input (mitcad#920,
`core/vcs/src/remote/trust.rs`): a project folder may arrive from
anywhere with its `.git`, and git runs on open without a question (the
edit lock, the quiet fetch). Before every run, `GitCli::run` reads the
configuration of the repository git would use there (`config` of the
common git folder, `config.worktree`; no includes followed) and refuses
(class `untrusted_config`, git not started) when it sets a key that starts
a program, sends the sign-in or traffic elsewhere or moves the work tree:
`core.sshCommand`, `core.gitProxy`, `core.askPass`, `core.worktree`,
`remote.*.uploadpack/receivepack/vcs/proxy`, `credential.*helper`,
`url.*.insteadOf/pushInsteadOf`, `http.*` (but transfer sizes),
`protocol.*`, `filter.*`, diff and merge drivers, `gpg.*`,
`push.gpgSign`, `include`/`includeIf`, `init.templateDir`, git-lfs's
transfer agents. These are refused rather than overridden because their
safe value is the user's own configuration (an SSH command or credential
helper that signing in needs). What has one safe value is overridden on
every run instead: `core.hooksPath=/dev/null` (no hooks, also none from
`.git/hooks`), `core.fsmonitor` off, no submodule recursion; so a team's
`core.hooksPath` does not refuse a project. A `fetch`, `push` or
`ls-remote` addressed to a configured remote checks its `url` and
`pushurl` with `check_url` first. Projects MitCad created or cloned set
none of the refused keys. `remote_info` names the refusal
(`untrusted_config`), which the project indicator shows.

A remote in a folder (a path or `file://`) is untrusted too (mitcad#940):
git runs that repository's own git on this computer for a push
(`receive-pack`, with its `pre-receive`, `update`, `post-receive` and
`reference-transaction` hooks) and a fetch or listing (`upload-pack`),
and the `-c` overrides above do not reach it (git clears them for a local
remote). So `check_run` finds the address a network command reaches (the
named remote's `pushurl`s for a push, else its `url`s, also from the
legacy `remotes/` and `branches/` files; else the operand itself) and, for
a folder, puts `--receive-pack='git -c core.hooksPath=/dev/null -c
core.fsmonitor= receive-pack'` (`--upload-pack=…` for `fetch`,
`ls-remote`, `pull`, `clone`) right after the command, and refuses
(`untrusted_config`) when the configuration of that folder's repository
sets a refused key (`core.alternateRefsCommand`, filters or
`core.worktree` for a push that updates its work tree). Remotes on a
server get no such option: their hooks are the server's. Tests that need
a remote that refuses lock refs hide them by its configuration
(`receive.hideRefs=refs/mitcad`) instead of a hook.

- Ahead/behind counts come from local refs (`HEAD` vs.
  `refs/remotes/origin/<branch>`), so status needs no network.
- Connecting refuses an unrelated history, sets `origin` and upstream,
  commits `.gitattributes`, then pushes or fetches. Pushes are never
  forced; files over 100 MiB are held back. Clone refuses a repository
  without a project at its root.
- **Sync** (`core/vcs/src/remote/sync.rs`) fetches, then replays the
  project's unpublished versions on top of the remote's with gix, keeping
  history linear. Whole files are the unit: a path changed on both sides
  is a conflict resolved as keep mine, take theirs or save mine as a copy;
  file contents are never merged. A design in which one side changed only
  the display is no conflict (mitcad#7679, `settled`): the other side's is
  taken, as MitCad Cloud's uploads do (`taken_unasked`). Nothing changes until every conflict has
  a choice; the old history is kept in `refs/mitcad/sync-backup/<time>`
  (pruned after 30 days, newest 5 kept), then `git reset --keep` moves the
  branch and folder. `git gc --auto` runs afterwards since gix writes
  loose objects.
- Per-user remote state: `.mitcad/local/remote.json`.

In the app (`app/files/RemoteController.cpp`) remote work runs one task
at a time on its own thread (`RemoteTask` with its own `Project` and a
cancellable `SyncControl`), never on the UI thread or the model worker;
`remote_info` and `incoming` (no network) run on the UI thread. Saves push
immediately, retrying with exponential backoff from one minute; the remote
is fetched on open, every 10 minutes and at the first change (both per
project in Project Settings, Preferences' Cloud page giving the defaults).
Save and Restore wait for a running sync.

Every `RemoteTask` of a project (the remote controller's, the lock
controller's, the Projects panel's pushes, Project Settings' Share) waits
in that project's queue (`app/files/VersionQueue`, mitcad#1895), so two
never run on one repository at once while other projects' run beside
them. Commands that need no network but write the repository (Save's
`commit`, `create_folder`, `new_design`, `move`, `delete`) run aside on a
thread of their own while the UI thread keeps painting without taking
input, and never wait for the queue. A design leaving the window has its
versions synced and its edit lock released as one task in its project's
queue instead of a modal progress; only closing the window waits, at most
10 s.

Git projects follow their remote by themselves (mitcad#2348). One
`BackgroundSync` for the application (`app/files/BackgroundSync`) takes
the git projects the Start page lists, minus those a window has as its
current project, and runs the version history's `background_sync`
(`core/vcs/src/remote/follow.rs`: a fetch, then a fast-forward or a push
only when the folder has no changes no version holds and the histories
have not diverged) for each at the page's show and then at its check
interval, one at a time, each a `RemoteTask` in its project's queue. Its
answers go to the log and to the rows' marks (`backgroundMarks`), never
to a dialog. The open project's `RemoteController` runs the same command
after a check found newer versions, when `incoming`'s `changed_paths`
touch no open design and no open design of the project has unsaved
changes (`Host::takeBlocked`, asked of every window). Both follow the
local setting `sync.take_newer` (Get newer versions automatically, on by
default).

### Projects

Local and Cloud projects (mitcad#89, `core/vcs/src/projects/`; the Cloud
kind is **Git** in every text a person reads since mitcad#2628, the word
cloud being MitCad Cloud's, while code, JSON and logs keep `cloud`). A
project is Local when its folder is the root of a git repository without a
remote and Cloud when the repository has one. The kind is never stored:
`inspect_folder` reads it (and what else a folder is: missing, empty, a
repository, designs, inside a project, inside another repository) without
the network or writes, so a project cloned with any git tool is Cloud.
JSON commands without a project go through the bridge's
`projects_command` with a `SyncControl`; a project's own are `Project`
commands ([reference/documents.md](../core/model-api/src/reference/documents.md), "Projects").

- **Made in one step** (`create_project`): the folder, the repository, the
  marker, `.gitattributes`, `.gitignore`, the author in the repository's
  own configuration and the first version; for Cloud the remote is
  checked first (nothing changes on a failure), an empty one gets the
  versions, one with files but no project is cloned and the project made
  beside its files, then a push. A failure before the first version puts
  the folder back as it was; a failed push leaves the versions waiting.
  `clone_project` with `adopt` makes a repository with files a project;
  `init_bare` makes a shared folder a remote. The repository's own
  configuration says who made it (`mitcad.repository`: `created` or
  `existing`).
- **Removed in one step** (`remove_project`, mitcad#1562,
  `core/vcs/src/projects/remove.rs`): the folder stops being a project and
  keeps its designs. Everything is checked before anything changes (a
  `dry_run` gives the plan the confirmation shows); designs that refer to
  the B-rep store are written as single files first
  (`mitcad_model::file::single_file_text`), the others stay byte for
  byte; then MitCad's lines of `.gitattributes` and `.gitignore`, `.git`
  only when MitCad made the repository (its mark, else a history whose
  first versions hold the marker), and `.mitcad`. The designs are found
  by a walk of its own, not the discovery scan: dot folders count, and a
  folder it cannot read or a link to a folder refuses the removal
  (mitcad#1598). A repository that was there before keeps its history
  and records a version without the project's files; a design of the
  latest version that still refers to the store and is not rewritten in
  the folder goes into that version as a single file made from its blob
  (`commit_with_contents`, mitcad#1607); a remote is never touched.
- **Onto a repository's files** (`connect` with `onto_files`, Local →
  Cloud): the sync's replay (`remote/sync.rs`) puts all of the project's
  versions after the remote's, with `.gitignore` and `.gitattributes`
  merged by lines and other paths on both sides as conflicts; a replay
  that stops before it changed the project removes the remote again.
- **Settings**: the shared ones (edit locks, the MQTT broker) are typed
  fields of the marker (`core/model/src/file/settings.rs`, read
  defensively), and a change is recorded as a version; this computer's
  are in `.mitcad/local/`. The author of versions is the repository's own
  `user.name` and `user.email` first.
- **Remotes**: a branch without an upstream follows `origin`, else the only
  remote; with several and none followed nothing syncs until one is
  chosen: the window's project is Local with the remotes' names
  (`ProjectState::unfollowedRemotes`; the indicator says "No remote
  chosen"), and Project Settings asks which, `remote_follow` setting the
  branch's upstream (no network).
- **Folders and designs** (mitcad#144, `projects/listing.rs`,
  `projects/operations.rs`; other files, mitcad#2204, `projects/files.rs`):
  `project_tree` lists a project's folders, designs and other files
  without the network or writes, each design with its latest
  version (counted in one walk of HEAD's first-parent history, renames
  followed as `history` follows them), whether it changed since, and its
  edit lock from the local copies of the last lock poll. What an earlier
  read found and still holds is kept (`projects/reads.rs`, mitcad#6128:
  the history's walk and the counts ahead and behind by their commits, the
  files' digests by size and modification time; a MitCad Cloud working
  copy's digests too), in memory and, where the application names a folder
  (`keep_project_reads_in`), in one file per project for the next runs of
  the same version. `create_folder`,
  `new_design`, `move` and `delete` are each one version with Save's rules
  (`ProjectRepo::commit`: only their paths, the index locked, nothing
  while HEAD is detached or a merge is in progress), and a Cloud project
  pushes it as a Save does (the application passes `push: false` and
  pushes itself). git records files, not folders, so a folder keeps an
  empty `.gitkeep`, never listed; a move or delete that would empty a
  folder's versions adds one. A move records old and new paths in one
  version, so the B-rep store stays consistent (the commit keeps what the
  new paths refer to) and the history follows the rename; what the user
  isolated and the design opened last follow too. Refusals (a target
  that is there, a path outside the project, hidden or not portable, a
  design locked by another person, a delete that would lose unrecorded
  work) change nothing and are answers' `error`s. The listing and the
  commit's walk both skip every dot-folder.
- **What a remote or a server sends is untrusted**: a check of a remote
  without a project clones it without file contents into a temporary
  repository that is removed, and names shown are cleaned of control and
  invisible characters. SSH host keys come from `ssh-keyscan` (the git
  installation's or the system's, no terminal, 20 s, 64 KiB) parsed in
  Rust: only the asked host's lines of known key types with well-formed
  keys, fingerprints computed here and compared with those GitHub, GitLab
  and Codeberg publish (built in) and with `known_hosts` (hashed names
  too). Trusting appends to `~/.ssh/known_hosts` only a key a new scan
  still gives and, for those services, one they publish.

### MitCad Cloud projects

A third kind of project (mitcad#1957, `core/cloud`, `app/cloud`): kept
by the MitCad Cloud service, a REST API with its own rights, versions and
edit locks, not git. Its contract is the service's OpenAPI document; the
public repository holds a copy (`core/cloud/api/openapi.yaml`) and the
client, never the service's code; the service's address is a preference
(`cloud/service`).

- **Off until turned on** (mitcad#2322, `app/cloud/CloudConsent.hpp`):
  the preference `cloud/enabled` is off by default. While off,
  `CloudController` can read Send Feedback's public report limit
  (mitcad#5194). It resumes no sign-in, the cloud commands are hidden,
  and a working copy opens as a local folder with a note.
  Turning it on is the one step that connects: the sign-in
  (or the app's own identity registered from Send Feedback), which
  accepts the service's terms (their version and date kept in
  `cloud/termsVersion` and `cloud/termsAccepted`); a sign-in that does
  not finish leaves it off. Signing out is turning off; a sign-in the
  service ends (`sign_in_ended`) turns it off. On the first start where
  `cloud/enabled` was never written, the keychain is asked (read only)
  whether a sign-in or the app's key is kept: one turns it on, so the
  cloud's earlier test builds keep it. The app's key stays in the
  keychain when it turns off, and resumes only once it is on again.
  `CloudConsent::enabledChanged` tells the start page, Send Feedback,
  Preferences › MitCad Cloud and every window.
- **Available unless hidden on the computer** (mitcad#2988,
  `cloudAvailable()` in `app/cloud/CloudConsent.hpp`): available by
  default since mitcad#3094 (the preference `cloud/available`, default
  true); `cloud/available=false` or, for one run,
  `MITCAD_CLOUD_AVAILABLE=0` hides it (`=1` shows it over the
  preference); a UI test that sets `MITCAD_TEST_CLOUD_ENABLED` has it
  unless the variable says `0`. Available is not on: `cloud/enabled`
  stays the person's consent, off until turned on. Read once per run. Not
  available, `cloudEnabled()` is false whatever `cloud/enabled` says (so
  nothing reaches the service), and nothing offers to turn it on: the
  cloud's commands, Help › My Reports…, Library Manager… and Submit to
  Community Library… are not there at all
  (`MainWindow::hideUnavailableCloudCommands`, `setCommandUnavailable`:
  hidden, no ribbon button, not in the command search), and there is no
  start page card, Send Feedback strip offer, account indicator,
  Preferences page (MitCad Cloud, Sync, Links) or Publish in Publish to
  Library; a `mitcad://` link is refused without naming a setting.
- **Settings sync** (mitcad#1959, `core/cloud/src/settings`,
  `app/cloud/SettingsSync.hpp`): the application's settings through the
  service's sync profiles, off until turned on in Preferences › Sync on
  each computer; a sign-in never turns it on. The core holds the catalogue
  of every settings key (synced, this computer's own, a secret; a test
  scans `app/` for keys without a row), the three-way merge by key, the
  profile's whole-document versions saved by compare-and-swap, and this
  computer's state file; a setting stored at its default counts as none
  (`defaults.tsv`; earlier defaults in `CHANGED_DEFAULTS`, for the bases
  synced with them), since Preferences' OK stores whole pages; the app reads
  the synced keys and applies what arrives as Import Settings does. An organization's profile under the
  user's own may lock settings, which the app shows as locked and puts
  back.
- **Working copy:** a project opened from the service is a folder in the
  application's data folder laid out as any project, so the model, its
  relative links and the stores (`.mitcad/brep`, `.mitcad/drafting`) work
  unchanged. Its
  state (`.mitcad/local/cloud.json`, per user, never uploaded) holds the
  files' ids and versions, the files listed without access, the upload
  queue and the service's hash of each stored file. Every change of it is
  one short read, change and write (`WorkingCopy::update`), never held over
  a request, so a save beside a running transfer is not lost; the app runs
  the transfers of one working copy one after another, those a closed
  window left to end included (mitcad#6484). A choice about a held save
  replaces the folder's file only while it is still the save the user was
  asked about; a later one stays and is asked about next (mitcad#6838).
  The app writes a design's file before it queues the save, so an update
  takes a design that is not the version recorded for a save of the user's:
  it stays, with its entry, and its upload asks. Update and choice both
  exchange the file through `file::FileExchange` (`core/model`), which
  leaves it when a `write_atomically` of it began since it was compared; a
  save waits for one rename at most (mitcad#6889).
  An update that replaced the file after the window compared it and before
  the write is found when the save is queued: the window tells `save` the
  SHA-256 of what it compared (`from`), the state remembers what a design's
  file was before (`State::earlier`), and the save goes on that version, so
  that its upload asks (mitcad#6895). Where the file was missing, the window
  tells what it opened or last saved (`AutosaveManager::baseSha256`,
  mitcad#7035). A linked design written without a tab
  of its own (Edit in Place, the project's Bill of Materials) is queued the
  same way, and the edit lock its upload took is released after it, as no
  window holds it (mitcad#6898); so is a component's design file that New
  Component in its own file, Save Component as Design or Save as Single Body
  writes (`MainWindow::uploadWrittenDesign`). The window that writes it takes the
  design's edit lock first and holds it, for the whole of Edit in Place or
  for the change from the list; neither starts when someone else has it or
  the user can only read the design (`CloudController::holdLock`,
  mitcad#6900). A design not uploaded yet has no lock to take: the one its first
  upload takes is held then.
  What the other commands keep
  here (a Community part, a library's clone, a course, the app's identity)
  is written by one thread at a time, which takes its name (`turns.rs`), and
  a waiting report is sent by whoever holds its lock file, so work that a
  closed window left and the same asked for in another window never meet
  (mitcad#6498). A key or a renewed sign-in that such work brings while
  MitCad quits still reaches the keychain: `RemoteTask::finishOwn` turns the
  event loop for it, within the time it gives that work (mitcad#6839).
  `inspect_folder`
  reports it (`mitcad_cloud`); `ProjectState::Kind::MitCadCloud` in the
  app. It has no git history: the versions are the service's. The
  Projects panel's row comes from the core's cloud `project_tree` (the
  shape of a git project's). Move Project to MitCad Cloud copies a local
  project's designs (`*.mitcad`, with its marker, its picture and its
  stores; every other file stays, mitcad#2467,
  `workcopy::is_moved_path`) and, when asked, uploads every saved version
  of each design from its git history, oldest first, before its unsaved
  changes; a project without a design is refused. Only files the service
  takes are ever queued (`core/cloud/src/project_files.rs`, mitcad#6480),
  since a refused one stops the uploads behind it: the marks of a project's
  releases and milestones (`.mitcad/releases/`, `.mitcad/milestones/`) name
  versions of its git history, so they stay in the local project and the add
  card says so. A working copy whose
  upload an earlier MitCad stopped at such a file is mended when it is read
  (`WorkingCopy::load`); the designs a move with all saved history left
  behind are queued once (`move_mended` in the state, mitcad#6664), also
  when one was saved there since. Its details are asked by
  the Start page's add card in its move form (mitcad#2486,
  `StartAddCard::showMove`), which moves it through `CloudSpaces::moveLocal`
  (one project, or a project per top-level folder) and then sets the tags
  on each project made; `CloudController::projectMoved` opens the working
  copy and says where it went. Publish Design to MitCad Cloud
  (mitcad#2470) makes a project of its own from one design: `create_project`
  with `design` copies that file as it is saved, with the stored files it
  names from its project's stores (`workcopy::read_design`), into the
  new working copy and uploads it; the design and its project are only
  read, and the app does not open the copy over the design. Its details
  are asked by the Start page's add card in its publish form
  (mitcad#2480, `StartAddCard::showPublish`), which sends that command
  through `CloudSpaces::publishDesign` and then the tags (`resource_tags`)
  as for a new project, then publishes the copy in the gallery at once
  (mitcad#2487, `CloudSpaces::publish` with the design's preview and a 3D
  view; `files/PublicationFiles.*` makes them for it and for the project
  card's Publish…). A project's licence
  (an SPDX id) is the service's field `licence`; a Restricted file the
  user cannot read is not listed.
- **An interrupted move goes on** (mitcad#6491, `core/cloud/src/history.rs`):
  with all saved history the folder's files are queued before the first
  saved version goes, and the versions still to go are noted in the working
  copy's state, updated with each one stored. After a lost connection, a
  full storage, a cancel or a closed MitCad the project is made, so
  `create_project` answers with its working copy, and every upload first
  goes on with those versions (read again from the local project) and only
  then sends the queue, since a design's older versions cannot follow its
  newest. Versions that cannot go any more (the local project gone,
  someone else saved the design) are left out. The app names the designs
  in both cases (`moving::savedVersionsText`).
- **A version is a whole file:** a design file is its content blob, the
  B-rep files it refers to are its blob references (the service hashes
  their stored bytes; a B-rep file is named by its decompressed data's
  hash, so a download names it by decompressing). Its drawings' 2D
  drafting files go the same way (mitcad#6461, `core/cloud/src/stores.rs`,
  the one list of the files a design names): as zlib data of their JSON,
  since the service takes no such file as a file of a project, names a
  reference by its decompressed data in a publication's package, and an
  earlier MitCad reads every reference as a B-rep file (it keeps the
  drafting in the B-rep store, from where the next pull of a newer one
  puts it into its place). Save writes the file
  and queues it; the upload sends missing blobs first, then the version
  on the version it started from (compare-and-swap). A lost race, a file
  deleted or no longer editable waits for the user's whole-file choice;
  offline saves and a full storage wait and are retried.
- **The project's picture** (mitcad#2357, `app/cloud/CloudPreview.hpp`):
  the service has no CAD kernel, so each save of a design in a working
  copy also writes `.mitcad/preview.png`, the picture the Community shows
  on the project's card (mitcad-cloud#54). The 3D view is rendered
  offscreen at 1200 × 900 on the UI thread (`OcctViewer::snapshot`, as
  the Start page's previews come from the view: the OpenGL context is
  the view's); the PNG (at most about 300 kB), its hash compared with the
  file there and the write run on a thread. A changed picture is queued
  and goes in the save's upload as an ordinary file version, before the
  design (`workcopy::PREVIEW_FILE`); as the newest save's picture it never
  waits for a choice (a lost race goes on the newest version, a held or
  removed file is left to the other save, its lock is let go after each
  version). Only for MitCad Cloud projects while MitCad Cloud is on.
- **Sign-in:** OAuth 2.0 with PKCE and a loopback redirect (RFC 8252);
  the access token lives in the core's memory, the rotating refresh token
  in the system keychain through QtKeychain (the app already used it for
  brokers' passwords and the chat's keys, on all three platforms, so the
  core adds no keychain crate); each rotated token comes back to the app
  with a generation, so the newest one is kept.
- **Locks and live events:** the service's edit locks with today's
  semantics (one editor, requests, stale locks taken over by a Manager);
  a design releases its lock when it leaves its window, also when the
  window stays open (mitcad#6925);
  the WebSocket's events are queued by a thread of the core and polled by
  the app every 2 s.
- **The community** (mitcad#2335, `core/cloud/src/community.rs`,
  `app/cloud/CloudCommunity.*`, `app/files/StartCommunity.*`): the
  gallery's categories and licenses, the search over the current
  publications (text, category, and tags a card's pill chooses,
  mitcad#2386), a publication's page and pictures, and the fork into the
  user's own space, as JSON commands. The gallery's calls are public:
  anonymous, or with the account's token when signed in with one (the
  app's own identity browses as anonymous); the fork needs an account and
  is refused in the core before anything is sent. In the app the Start
  page's Community row shows only while the cloud is on; its calls go
  through the window's `CloudController` (nothing while off), the
  pictures are kept with the Start page's previews, and a copy is opened
  as a working copy (`open`) and the window's project. The `community`
  scenario of `cloud test-server` serves the stand-in's gallery. Every
  project of a personal space is there from its first save, a draft or
  published (mitcad-cloud#54): Explore over projects (`community_projects`,
  `GET /projects`) lists the published ones unless it asks for drafts
  (`include_drafts`), each card with its `state`; a draft has no
  publication.
- **Insert from Community** (mitcad#2360,
  `core/cloud/src/community_parts.rs`, `app/cloud/CommunityPicker.*`,
  `app/cloud/CommunityPart.*`, `app/cloud/MainWindowCommunityInsert.cpp`):
  a window of its own, Insert from Community (a tab of Browse Components,
  `LibraryBrowser`, until mitcad#4070, which keeps Insert from Library to
  library components), while the cloud is on: the Community's published
  projects from Explore over projects (Show drafts for the drafts; a published one's details are its
  publication's, a draft's its public page's). Insert is a fork, as every
  import of a Community part is: the core's `publication_part` forks the
  publication (a draft: the project, `POST /projects/{id}/fork`) with
  `reuse` into the account's own space and downloads the fork's files as a
  plain folder into this computer's cache of Community parts
  (`<app data>/community-parts/<service key>/<publication id>`, a draft's
  `draft-<project id>`), with a record of where it came from
  (`community-part.json`: the publication, its license, attribution, the
  original project and the designs' versions) and `ATTRIBUTION.txt`; a part
  is taken from the cache again without a call while its designs are at the
  same versions. The window inserts the design linked as
  Insert Component does (copied into the project's `parts` folder first
  when a link to the cache would not be followed), and keeps the origin,
  license and attribution in the component's property set `Community`, in
  the same undo step (`merge_undo`). No model change: the properties are
  ordinary stored text properties, so the design keeps them in its file
  and an older MitCad reads it.
- **Open from the Community** (mitcad#2978, mitcad#2983,
  `core/cloud/src/community_open.rs`,
  `app/cloud/MainWindowCommunityOpen.cpp`): a publication looked at
  read-only makes no fork and needs no account. The core's
  `publication_open` asks the service for the publication's MitCad files
  (`requestPublicationDownload` with `open`, mitcad-cloud#100), follows the
  answered address only on the service itself, and unpacks the zip (the
  designs, the project's marker, the B-rep store, `ATTRIBUTION.txt`) into
  the same cache of Community parts with the same record, its `fork`
  empty; paths out of the folder, links and more than the limits are
  refused before anything is written. Insert from Community stays a fork: it
  does not take a part Open fetched for its own, while Open takes either.
- **Spaces and reorganizing** (mitcad#2336, `core/cloud/src/spaces.rs`,
  `app/cloud/CloudSpaces.*`, `app/cloud/SpaceData.*`,
  `app/files/StartGroups.*`, `app/files/StartAddCard.*`): the Start
  page's projects grouped by where they live. The core's `spaces` command
  gives the account's spaces with its plan (`getAccountUsage`) and each
  space's storage; a space's top level and a folder come from `children`;
  `folder_create`, `resource_rename`, `resource_move` (several at once, the
  first refusal reported with what moved), `resource_private`,
  `resource_delete` and `download_copy` make the changes, and
  `create_project` takes `private` and, for Move to MitCad Cloud as a
  project per folder, `part`. A project's privacy is the resource's
  `private` (public when a service does not send it). In the app
  `CloudSpaces` (made by the window's `CloudController`, its commands run
  there, nothing while off or without an account, everything forgotten
  when the cloud turns off) keeps what was fetched: the spaces and top
  levels once per show of the Start page, a folder's contents when it is
  first opened, and each change applied from its own answer, so hundreds
  of projects never mean hundreds of requests; it keeps the last move,
  rename or delete for its Undo (a delete goes to the service's trash:
  its Undo is `resource_restore`, what was fetched of it kept to put back,
  mitcad#2386). `SpaceData` (plain Qt Core) decides the groups
  (Projects; My public projects; My private projects with a paid plan; one
  per organization space), the icon per project and the words of every
  failure. A working copy's `project_tree` names its space and project
  ids, so the Start page shows it on its project's row. The `groups` and
  `groups-pro` scenarios of `cloud test-server` serve folders and projects
  in Ada's space (personal spaces take folders there).
- **The project card and publishing** (mitcad#2363, mitcad#2387,
  `core/cloud/src/publish.rs`, `app/files/StartProjectCard.*`): a cloud
  project's view starts with a card that edits the project's tags and
  description (`resource_tags`, `resource_description`; mitcad-cloud#55)
  and publishes it. A project is a draft from its first save and published
  by its first publication (`project_public`'s `state`). A publication
  carries the MitCad project, its pictures and the web's 3D view only: the
  app writes each design of the working copy as a `.glb` file on a worker
  thread (`web::writeGltfOfFile`, the design loaded without a window as the
  web viewer's pages are), and `publish` joins them into one binary glTF
  file (`mitcad_gltf::join_glb`, `core/gltf/src/join.rs`) uploaded as a
  blob with the pictures before `createPublication`. The card also reads
  the designs' tags from the project's public page and gives them to the
  design cards, whose Tags… sets a design's tags by its file id.
- **The activity** (mitcad#2347, `core/cloud/src/activity.rs`,
  `app/cloud/CloudActivity.*`, `app/files/StartActivity.*`): the account's
  activity on its own things (votes, comments, remixes, replies to its
  reports, followers; the service's `/activity`, a view of its in-app
  notices) on the Start page's MitCad Cloud card. The core's `activity`
  and `activity_read` are refused before anything is sent without an
  account's own sign-in (`no_account` for the app's own identity, as the
  service answers it). In the app `CloudActivity` (made by the window's
  `CloudController`, its commands run there, cleared when the cloud turns
  off or the account signs out) keeps the five newest entries and the
  unread count; `StartActivity` reads it at each show of the page, every
  three minutes while it shows and when the controller hears
  `notification.created` on the live events, marks the entries it showed
  read once, and opens an entry's page or the activity page on the web
  through the one-time link. The `activity` scenario of `cloud
  test-server` serves Ada's feed.
- **Links** (mitcad#2403, `core/cloud/src/link.rs`, `app/cloud/CloudLinks.*`,
  `app/cloud/MainWindowCloudLinks.cpp`): **Open in MitCad** on the web
  (mitcad-cloud#59) hands `mitcad://cloud/open?project=<id>[&file=<id>[&version=<n>]]`
  to the app through the system: the installers register the scheme
  (Windows' per-installation `Software\Classes\mitcad`, macOS'
  `CFBundleURLTypes`, the Linux desktop file's `x-scheme-handler/mitcad`),
  the link after `--`. Windows and Linux start MitCad with it, and a start
  with a link first hands it to a running MitCad of the same user and
  settings through a local socket (`QLocalServer` with the user's access
  only; one bounded link per connection) and ends; macOS sends it to the
  app as an open request. Every link goes through the core's strict
  parser (ids only, no host; anything else refused with one message),
  then the policy (MitCad Cloud on; Preferences › Links' `links/openCloud`
  and `links/askCloud`), then `link_target` reads the title and author
  from the configured service. A project the account may edit opens as its
  working copy without a question (a version beside it, written as a
  folder of its own by `link_version`), shown in the Projects panel with
  the design selected (mitcad#2459). Someone else's public project shows
  its designs in a panel of its own (a card beside the Projects card, a
  dock in Docked; `app/cloud/CloudLinkPanel.*`), the linked one selected,
  before anything of a design is fetched; Open as Copy opens the chosen
  one as an unsaved copy in a new tab, fetched and attributed as Insert
  from Community does. The
  parser's table of forms has a second row, the tutorials' links, and a
  third, the Community library's `mitcad://library/insert` (mitcad#6182):
  Insert from Library opens on the link's component at its version, with
  Linked or Copy; the link's size is where Place Component starts. Nothing
  is fetched before Download or inserted before Place. The first two forms take the "Opening … in MitCad" page's one-off hand-over id
  (`&handoff=<id>`, 22 base64url characters, mitcad#2460): the app reports
  `received`, then `opened`, `cancelled` or `failed` to
  `PUT /link-handoffs/{id}` without a sign-in (`link_handoff`), so that the
  page can go back to the project's page; a failed report is only logged.
  Whether the links reach this MitCad (mitcad#2450,
  `app/cloud/LinkScheme.*`): the scheme's handler is checked (Windows'
  HKCU then HKLM `Software\Classes\mitcad`, Linux's `xdg-mime` and the
  desktop file's Exec, macOS' `NSWorkspace` behind `platform/MacChrome.hpp`)
  and registered for the user alone, without administrator rights; a
  question at start while MitCad Cloud is on, and Preferences › Links'
  status line and button. Its location is a parameter (`SchemeLocation`),
  so that tests use a scratch key, scratch XDG folders or a stand-in.
- **Tutorial courses** (mitcad#2401, `core/cloud/src/tutorial.rs`,
  `app/cloud/MainWindowCloudTutorials.cpp`; the service's mitcad-cloud#60):
  tutorials are shared through MitCad Cloud, not by links to git:
  `mitcad://cloud/tutorial?publication=<id>[&lesson=<id>]` goes through the
  same parser, policy and question (the lesson's title and the course's
  author from `GET /tutorials/{id}`), then the course is installed into
  the tutorial store's `_cloud/<id>` from the service's package (an
  account's download; its SHA-256 checked; unpacked by the core's own
  checks into a new folder beside it, no path out of it, no links, the
  service's limits) and the lesson starts in an empty design of its own.
  The Start page's tutorials (`TutorialChoice`) list installed courses
  beside the git sources (their lessons read by `app/cloud/CloudCourses`,
  apart from any list that shows them); Sources › Update updates them or
  removes those the service no longer serves. No
  link makes the app fetch from an address of its own.

### Projects in the application

In the app (`app/files/MainWindowProjects.cpp`) the window keeps the
**current project** (`ProjectState`: kind, root, remote; `files/Projects`)
as state of its own, independent of the open design's file. New Project,
Open from Cloud, Save to Project, Open Recent's projects and opening or
saving a design set it (`setCurrentProject`, `followFileProject`); an
untitled design keeps it. Open Project… does not (mitcad#5750,
`browseProjectFolder`): it is browsing, the project shown on the Start
page with its designs, and the design chosen there sets it as any open
does; New Design from the page and the untitled design left from it keep
the page's project and folder (`m_newWorkPlace`) as the place their first
save offers. `RemoteController`, the indicator and Project Settings
use its root, never the design's path (before mitcad#89 the remote looked
for the project through the design's file and could not find a project
just made).

- Dialogs (`files/ProjectDialogs`, `files/ProjectSettings`): New Project,
  Open from Git (Open from Cloud before mitcad#2628), Change Address and
  Project Settings. New Project's and Project Settings' Storage is one
  control of Local, Git and, while MitCad Cloud is on, MitCad Cloud
  (`files/ProjectStorage`, mitcad#2628): MitCad Cloud hands New Project
  over to New Project in MitCad Cloud and Project Settings over to the move
  to MitCad Cloud; a MitCad Cloud project's Project Settings
  (`showMitCadCloudProjectSettings`) hold its Rights…. Save to Project
  (mitcad#503, File menu after Save As) uses the project picker
  (`projects/ProjectPicker`) with its New Project... button, and saves
  as Save As does. Save of a design that has no file yet
  (`MainWindow::saveNewDesign`, `files/NewDesignSave`, mitcad#2183)
  follows the preference `documents/newDesignSave`: Ask (the default)
  asks On this computer or To a project when a Cloud project is known
  (`anyRemoteProject` in `projects/ProjectsTree`, no network), else
  Save As as before; the answers open Save As's file dialog
  (`saveAsFile`) or Save to Project's picker, and Remember my choice
  stores the answer as the preference. The preferences Name of a new design
  and Save new designs at once in (mitcad#8218, `framework/NewDesignName`,
  `files/MainWindowNewDesign.cpp`,
  [new-design-names.md](../app/command-notes/new-design-names.md)) name an
  untitled design by the date and time, and give one outside projects its file
  in a folder without a question. Open from Project (mitcad#530, File menu after Open)
  is a file-dialog-like window on the same data (`projects/ProjectBrowser`;
  its listing and search `projects/ProjectBrowserData`): folders left,
  contents right, a path bar, a search across the projects, Read-only;
  only what `project_tree` lists, never the raw folders. New Project and Create Project Here make an empty
  project (`create_project` without a design; mitcad#145), and Open
  Project opens the design opened last (`last_design`), else the newest,
  none for an empty project. The first two and Change Address
  share `CloudSection` (`files/CloudSection`): the service, the address
  composed of owner (a user or an organisation; on GitLab also a group
  with subgroups, `group/sub`), repository and HTTPS or SSH
  (`files/CloudAddress`,
  plain Qt Core, unit-tested; the address field comes first and a typed or
  pasted address of any common form (https, `git@host:owner/repo.git`,
  `ssh://`, a browser page's address, `git clone …`) fills the fields back,
  an unknown host as `owner/repository` on a generic server; an address
  that is none is refused before the check, `repositoryAddressProblem`), and
  the check of the address while typing (after a pause), again when the
  dialog gets the focus back, on a thread of its own; its failures get
  their fixes (Copy Public Key and the SSH keys page, a credential helper's
  hint, Trust This Server's host key dialog). Folders are inspected on a
  thread too; a project is made (`create_project`) with its progress and
  Cancel in the dialog, and a cancel or a failure leaves the folder as it
  was.
- The **project indicator** (`files/ProjectIndicator`) replaces the
  status bar's version and remote labels: in the docked layout's status
  bar, in the floating layout's title bar row beside the document's name.
  It shows the project, its kind, the open design's version and the
  remote's state (`RemoteController::indicatorState`), and has the
  project's menu.
- The AppKit frontend observes the same indicator state and opens its menu
  through the native menu presenter. Native asynchronous model commands
  enforce the shared edit-lock policy; checkpoint bookkeeping remains
  available to finish inspections and cancel an in-flight edit after a lock
  is lost.
- Hooks for the edit locks and live updates (the lock controller, below):
  `ProjectIndicator::setLockText`, `setLiveText`, `setLockActions`;
  `ProjectSettingsHost::stoppingSync`, `settingsChanged`, `probeLocks`,
  `testBroker`; `MainWindow::m_openingReadOnly` while Open Read-Only
  opens a design.
- The **Projects panel** (mitcad#145, `app/projects/`) shows the projects,
  their folders and designs: project → folders → designs (mitcad#173: a
  project row is its repository's root, nothing groups the projects),
  with the sync state, versions, edit locks and changes `project_tree`
  gives (no network). It lists the open projects only (mitcad#2469):
  `projects/OpenProjects` keeps one list for the process, the projects
  with a design open in any window or tab in the order they were opened,
  which every window updates with its current project while it has a
  design (`MainWindow::updateOpenProjects`, also on
  `WindowManager::windowsChanged`) and whose change every window's panel
  follows. `ProjectsTree::readProjects` reads those projects (the known
  ones, `ProjectsSettings` in the application settings, remembered by
  `setCurrentProject`, and the projects folder's stay for the Start page
  and the project picker) on a `RemoteTask` thread, each with a `Project`
  of the thread's own, up to four projects at once and one read of a
  project at a time (mitcad#6128: the Start page's own read of the project
  it shows and the whole read beside it do not both read its files); every
  read remembers each project's entry
  (`projects/ProjectsReadCache.cpp`, mitcad#5090), with which the project
  picker opens at once and then reads again behind the rows it shows. The
  entries are kept on disk (mitcad#6128: `rows.json`, with the designs'
  presets and without the edit locks, beside the core's files in
  `project-reads` of the user's cache folder; `MITCAD_PROJECT_READS` names
  another folder, `off` none), and the Start page shows them at once at the
  next start; the
  panel reads again after Save (`updateVersionStatus`), a sync or a push,
  a change of its own and when the application gets the focus back, and
  only while it is shown. The panel only shows and asks; the window
  (`projects/MainWindowProjectsPanel.cpp`) runs `new_design`,
  `create_folder`, `move` and `delete` on the UI thread as Save records a
  version (after `RemoteController::waitForBranch`, with the project's
  author and `push: false`), then sends the current project's versions
  through `RemoteController::versionRecorded` and another Cloud project's
  with a `push` task. Duplicate Design (mitcad#6254) writes a copy of a
  design's saved file with the bridge's `duplicate_design`
  (`core/model-commands/src/file/design_copy.rs`: links kept at their targets, the
  write Version History's Save Copy As shares) and records it as Save
  does. Into another project both ask first about the linked designs
  outside it (`designs_to_bring`, `files/MainWindowDesignCopy.cpp`,
  mitcad#6383) and can bring copies of them along (`LinkedCopies`, below).
  Move to Project… and a design dragged onto another project
  (`moveDesignToProject`, mitcad#6695) are that copy, recorded in the
  target, and then `delete` in the source; the source's refusals are
  found first by `delete` with `dry_run`, and the designs that link the
  moved one by the bridge's `designs_linking`. A move of the open design takes the window's file,
  version base and edit lock along (`openDesignMoved`, the lock through
  `LockController::designSaved`); deleting it closes it. Renames and new
  names are typed in place (`QTreeWidget` editors), drags are the tree's
  own mouse handling (no system drag and drop; only files dropped from the
  file manager come in, below). The tree keeps the mouse while its button
  is down, so a design row dragged out of the panel and let go over the 3D
  view is the window's drop there (mitcad#2428, the Host's
  `viewTakesDesign` and `designDroppedOnView`): `MainWindow::dropProjectDesigns`
  refuses the open design and a design linking it (the `link_check`
  query's `back`) and otherwise inserts it through Insert Component at the
  face under the drop, waiting as a dropped file does while a command is
  open (`Arrival::project`). Several designs selected in the tree (its
  `ExtendedSelection` kept to designs, mitcad#5418) go together, the
  dragged one first, through `insertComponents` with the drop's place for
  the first (app/COMMANDS.md, "Inserting components: rows folded, several
  designs dropped, several components dragged"). Open of the context menu
  and Return hand all of them to `MainWindow::openPanelDesigns`
  (mitcad#8212), the current row's last, which ends up in front.
  A project's **other files** (mitcad#2204: pictures, PDFs, spreadsheets,
  archives; `projects/files.rs` in the core) are `project_tree`'s `files`,
  rows after their folder's designs with the system's icon; the core lists
  what is no design, no dot-name and not ignored by the project's
  `.gitignore` (gix's exclude stack, the `excludes` feature), tells
  `changed` by size, the index's file times and a streamed hash, and never
  reads them otherwise. `add_files` copies files in and `record` records
  the changes their own apps made, each one version like the folder
  commands (a file over 100 MiB only with `allow_large`, after the
  window's question); `move` and `delete` take them as designs. Open hands
  one to the system's app (`QDesktopServices`), not to MitCad.
  In the Docked layout it is a dock split above the Configuration dock and
  the browser's (the view keeps its width); in the Floating one a card,
  which `FloatingLayout` stacks above the Configuration and browser cards
  (upper left cards stack in the order added; mitcad#1020). It starts
  hidden until the user shows it. The rows give the names the width (mitcad#529): the state as
  compact marks (`projects/ProjectRowText`), a name that does not fit
  elided in the middle by the rows' delegate, and the width dragged by the
  panel's edge and remembered (the card's grip,
  `GlassCard::setWidthAdjustable` with `FloatingLayout::setCardWidth`; the
  dock's edge; the Chat card on the right edge has the grip on its left
  edge, `Qt::LeftEdge`, mitcad#3197). Folders closed by hand or by Collapse All (mitcad#2619)
  are kept per project and folder path in the settings
  (`projects/ProjectFolds`), applied at each read and after a restart, and
  taken along when MitCad renames or moves a folder;
  Collapse All changes only the view. The AppKit frontend presents the shared Projects panel through
  `NativeDialogs`, in a bounded native outline above Browser. Its header
  disclosure collapses the content; View > Projects controls whole-panel
  visibility. The native bridge must preserve the panel's workflow capabilities;
  generic model binding alone does not establish keyboard/editing/move parity.
  Shown or hidden at the start (mitcad#151): the
  user's last choice (`ProjectsSettings::panelShown`, written only by a
  show or hide), else shown when `anyProjectConfigured` finds a project
  (folder entries only, nothing opened). A project row shows a display
  name (mitcad#152; the project's `local.name`, `.mitcad/local/name.json`,
  per computer and never versioned), else a Cloud project's repository
  address without the scheme (`repositoryAddressOf`:
  `github.com/owner/repository`), else the folder's name (the projects in
  the order they were opened, mitcad#2469), Local and Cloud told apart by the icon and the tooltip; row keys keep
  the folder's name. Project Settings from the panel
  (the settings button for the selected row's project, mitcad#153; a
  double-click on a Cloud project) is the current
  project's `file.project_settings`, or the same dialog for another project
  without opening it (`panelProjectSettings`: its host refreshes the
  panel, pushes a recorded version in the background, and has no lock
  probe or remote work to settle, as the window runs none for it).

### Edit locks

In a Cloud project a design has one editor at a time (mitcad#89,
`core/vcs/src/remote/locks.rs`). The lock is a git ref on the remote
outside the branches, so it works with any git host that accepts such
refs; it is advisory (MitCad honours it, other git tools do not see it).

- `refs/mitcad/locks/<sha256 of the path>` points to a parentless commit
  whose tree holds `lock.json` (holder, session, times, idle time and
  poll interval, state, receipts and answers); requests are refs of
  their own, `refs/mitcad/lock-requests/<id>/<session>`, so a requester
  never races the holder.
- Every write is a compare-and-swap push (`--force-with-lease` with the
  expected commit, empty for "must not exist"): of two takers one wins,
  a takeover fails when the holder refreshed meanwhile, and a hand-over
  writes the requester as the owner in one step. A rejected push is told
  apart from a remote that refuses such refs by listing the ref again;
  `lock_probe` checks a remote once (create, list, delete).
- One `ls-remote` per poll lists the lock refs, the requests and the
  branch head; changed refs are fetched into `refs/mitcad/remote-locks/`
  and read with gix under size limits, every field checked, texts
  cleaned and numbers clamped (`locks/format.rs`; fuzz targets in
  `core/vcs/fuzz`). Branch fetches, pushes and Sync never carry lock refs.
- Staleness never compares two computers' clocks: a ref seen unchanged
  for the idle time and two polls, a request without a receipt within two
  of the holder's polls, or a receipt without an answer, all on this
  process's monotonic clock. The observations are kept per project folder
  in the process, shared by every `Project` of it, since the application
  opens one per task.
- Requests go stale the same way, so that a requester whose MitCad was
  killed is not asked about for ever: the requester's polls write a
  waiting request again every half idle time as a refresh of itself (its
  id, the commit it was first written as, stays, and with it the
  receipt, the answer and its place in the order); another session's
  request seen unchanged for the idle time and two of the requester's
  polls gets no receipt, is passed by in a hand-over and is removed by
  the next poll of whoever sees it, with a compare-and-swap deletion that
  a refresh in between defeats.

In the app (`app/files/LockController`, `files/MainWindowLocks.cpp`) one
lock controller per window keeps the open design's lock:

- Its lock commands run as `RemoteTask`s one at a time, each with a
  `Project` of its own; taking the lock when a design opens, polls, the
  refresh, requests and answers do not wait, while releasing, handing over
  and the sync before them run with a progress dialog (closing,
  quitting, the idle time). Polls come every `poll_seconds` (2 minutes
  while live updates are connected), the refresh every half idle time,
  and an idle timer restarts on activity: commands, model commands that
  ran, selections and the camera that came to rest (not frames drawn for
  a highlight under the mouse). That activity comes from one place, the
  window's `DesignActivity` (`files/DesignActivity.hpp`, mitcad#6378):
  its `worked` goes to the lock and to the design's Active time, its
  `input` (plain key presses and clicks) to the Active time only, its
  `viewSettled` (the view at rest again without a move of the camera, as
  when a message over it fades) to the lock only.
  `MITCAD_LOCK_TIME_SCALE` divides the
  timers as it speeds up the core's clock, for the UI tests. A request
  the window waits on is kept alive by its polls (they pass the poll
  interval); the holder is asked only about requests that are not stale
  and not declined, in the order served.
- The window is editable while its first take runs, and while the remote
  cannot be reached ("Edit lock not confirmed"); the lock is then taken
  when the remote answers, or the window turns read-only as for a lost
  lock. Saving, the designs' versions and Sync stay `RemoteController`'s:
  it asks the lock controller before Sync sends files someone else holds
  (`sync_plan`'s `locked` from the last listing, no network), leaves the
  newer-version notice of a design with a lock to it (a read-only window
  shows the editor's version, read with `load_version` from the fetched
  commit without touching the file; a design whose lock was just taken
  is brought up to date with a sync when the remote has a newer version
  of it, not when only other files are newer), and runs the sync before a release
  (`syncNow`).
- **Read-only windows** refuse edits where they pass rather than in each
  widget: the commands' availability (`MainWindow::isAvailable`: only
  the view's, inspections, exports, files, projects and versions), every
  model command (`MainWindow::command`, which the browser, the timeline,
  the parameters, sketches and drags all go through, throws
  `ReadOnlyError` for all but the display state, section analyses and
  exports), the design's file (`writeFile`; Save as New Version of a lost
  lock's changes is the one exception) and sketch mode and command panels.
  Unsaved changes from before the window turned read-only are kept for
  Save as Copy or Save as New Version; other changes in a read-only window
  (isolation, analyses) are never saved over the file.
- What others should learn at once goes to the live controller through
  `LiveLink` (`files/LiveLink.hpp`: locks, requests, receipts, answers;
  the open design of a Cloud project, editing or read-only, also with
  edit locks off; the versions sent are the live controller's own, from
  `RemoteController::versionsSent`); its events come back through
  `LockEvents` (`files/MainWindowLive.cpp` joins the two): a lock,
  request or version event polls at once, open events say who else has
  the design open, and a holder's offline will offers to take the lock
  after a question.

### Live updates

An optional MQTT broker tells the open projects at once about edit locks,
requests for them, pushed versions and who has a design open (mitcad#89;
commands and events: [reference/documents.md](../core/model-api/src/reference/documents.md#live-updates)).
It only speeds things up: a message makes the application poll git at
once, and only the lock refs on the remote grant a lock.

- **All in Rust** (`core/vcs/src/remote/mqtt.rs`, `mqtt/`), so that
  nothing a broker or another user sends is parsed by C or C++: the
  socket (`std::net`, blocking with timeouts, one thread per connection,
  no async runtime), TLS (rustls with ring as its crypto; the broker's
  certificate checked by rustls-webpki against the system's root
  certificates from rustls-native-certs, and a certificate authority file
  the user names), MQTT 3.1.1 (`packet.rs`: CONNECT with a will, user name
  and password, SUBSCRIBE, UNSUBSCRIBE, PUBLISH QoS 0 and 1 with PUBACK
  and resending, retained messages, keep-alive 30 s), reconnecting with an
  exponential back-off. Qt MQTT (GPL-3.0 or commercial) is not used.
- **One connection per broker, user and prefix** (`hub.rs`), shared by
  the open projects on it; each subscribes to `<prefix>/<project id>/#`
  (the project id is the repository's first commit) and unsubscribes when
  it closes. The connection's will marks the session `offline` at
  `<prefix>/sessions/<session>`: one will per connection is why presence
  is not under a project and why the prefix is part of the key.
- **Credentials**: the application passes the user name and password of
  the keychain for the broker it connects to; a password goes only over
  TLS (`mqtt://` with a password is refused before anything is sent;
  without one it works, with a warning).
- **Untrusted input** (`check.rs`, `messages.rs`): the decoder refuses a
  remaining length over 64 KiB before reading the packet; more than 200
  messages a second end the connection; topics only of the known forms
  under the prefix, of subscribed projects; payloads read with serde into
  typed structures of a known format and version, fields checked (ids,
  UUIDs, RFC 3339 times, paths, branch names, numbers clamped to the
  settings' bounds), text for people cleaned of control, bidirectional
  and invisible characters; at most 64 retained messages per file. A bad
  message is dropped and counted, never an error. The application shows
  names and messages as plain text only.
- **State over reconnects**: the session's own retained state (its lock
  summaries and open entries) is published again after each reconnect;
  QoS 1 messages are sent again until acknowledged; a session that goes
  offline has its open entries cleared by the sessions that follow it
  (reported once the broker acknowledged the clearing). Another session's
  open entry is given only once its presence says it is online, so that a
  newcomer never shows the entry of a session whose will is already on the
  broker; it clears such an entry instead.

In the app the `LiveHub` of the bridge (`core/ffi/src/live.rs`) takes JSON
commands on the UI thread and gives checked events through a blocking
`events(timeout_ms)` on a worker thread, as remote tasks run; it never
sees MQTT's bytes. `mitcad-cli live test` is Project Settings' Test
button.

The application's side is the live controller (`app/files/LiveController`,
wired in `files/MainWindowLive.cpp`):

- **One hub** for the application; its events are read on a thread of the
  controller's own and handled on the UI thread. The window's current
  Cloud project subscribes with what `project_settings`' `live_updates`
  says this computer uses, under its id (`project_id`: the first commit of
  HEAD's first-parent chain), and unsubscribes when another project opens,
  its live settings change, it stops syncing or Preferences turns live
  updates off. Quitting closes the hub with `wait_ms`, so that the others
  see a clean leave rather than the will.
- **Trust** (`files/LiveBrokers`): the trust question's answer per broker
  address in the application settings (`live/brokers`), Connect or Not
  Now; nothing connects before it, and another address asks again.
- **Credentials** (`files/Keychain`): QtKeychain (BSD-3-Clause, built from
  its pinned source as a static library, `cmake/Keychain.cmake`) keeps a
  broker's user name and password in the system's keychain, one entry per
  host and port; on Linux it loads libsecret at run time (not linked) or
  talks to KWallet over D-Bus, and without either the credentials are kept
  for the session. A broker that refuses shows a notice under the toolbar
  with Sign In, never blocking an open; a password goes only over TLS.
- **The rest of the window:** the indicator's `Live` / `Live offline
  (polling)`; `RemoteController::setLive` stops the remote's check timer
  while live, a `version` event of another session (or a connection back
  after a loss) checks the remote at once, and `versionsSent` (a push, a
  sync that pushed) publishes a `version`. The lock controller meets it
  through `files/LiveLink.hpp`: it publishes locks, requests and windows
  through `LiveLink`, and gets every event and the connection's state
  through `LockEvents`; while there is none, the controller publishes the
  open design (`open`) itself. Tests run against a broker in the test process and against
mosquitto (a test tool from the dev-env setup scripts, not shipped) when
it is installed; fuzz targets for the decoder and the readers are in
`core/vcs/fuzz` (nightly, by hand), those of the file readers in
`core/fuzz` ([development.md](development.md#fuzz-targets-of-the-file-readers)).

### Component libraries

Libraries of parts (mitcad#64) and the community library (mitcad#63) are
git repositories with a manifest (`mitcad-library.json`) whose components
are ordinary designs, usually with a **configuration table**
(`core/model-base/src/configurations.rs`: named rows of parameter expressions
with selectors such as Size and Length; applying a row only changes
expressions). Formats: [libraries.md](libraries.md).

- **The model knows no git.** A `LinkResolver` (`core/model/src/library.rs`)
  gives a library component's text and B-rep data at a version;
  `mitcad-vcs`'s `LibraryResolver` reads them from the cache, the bridge
  installs it for the process (`configure_libraries`), tests give a
  document one in memory. A library component is a component with a
  `LibraryRef` (library, URL, commit, tag, component, path, row, licence,
  authors, designation); linked, its bodies are a base feature as for a
  linked file (`document/library_parts.rs`), copied, it is the design's
  history in the row. The table is a top-level field of the file and of
  the definition state (undoable, compared row by row); both are
  optional, so files without them are as before. A library may mark
  components not for print services (mitcad#2214, the manifest's
  `non_printable`): the `LibraryRef` keeps the flag, and
  `document/print_service.rs` decides per body and occurrence path which
  bodies a print service may take (the `print_service_check` query); the
  design itself is never non-printable.
- **Linked files stay in the project** (mitcad#929,
  `document/components.rs` `followed_link`): `update_links` reads a
  linked file only when its path, taken lexically against the design's
  folder, stays in the design's project (its folder without one);
  anything else is reported and not read, so a design file does not
  choose files outside its project for the model to open. A new link
  records a file in the project relative to the design's folder. Save
  As in another folder rebases these paths when the design is written
  and updates the open design's edit history after the save. The usual
  project boundary still applies to following links. Before linking,
  the application asks `link_check`, and a file outside can be
  copied into the project's `parts/` folder with the designs it links
  outside too, the copies relinked and made single files
  (`insert_component`'s `copy_into_project`, `document/link_copies.rs`,
  mitcad#1719). `LinkedCopies` there finds the files, makes every text and
  only then writes, so that a design that cannot be copied leaves nothing
  behind; a copied design's links keep the digest that says they are up to
  date.
- **Linked faces keep their references** (mitcad#3087, mitcad#3643,
  `document/linked_faces.rs`): a linked body's faces are named by their
  places, `<feature>:import(<j>)`, and each body records the names its
  faces have in the source design (`BaseBody::source`, a record outside
  evaluation). When a file is read again, every reference to a face of a
  changed body is found in the new body by those names first, then by
  geometry, and renamed in features, annotations and the stores beside the
  timeline. The wall of a rebuilt sheet's hole is named by a number that only
  counts, so it is found by its place, and by the number only where no
  neighbour can have it (mitcad#7443, `linked_faces/counted.rs`). A pick on a body whose id is gone (the feature that made it
  there was replaced) goes as a whole to the one new body of the same
  occurrence that holds it, by names, or, where a rebuilt sheet named its
  faces anew, by the feature that made each and its place (mitcad#7366,
  `linked_faces/owner.rs`); the walls and sides of a rebuilt sheet, stored as
  splines, are read as the cylinders and planes they are. A face found by neither is marked gone, with the
  face at its place proposed for Re-attach. `update_link` can hold an update
  that would leave items broken (Update Link's preview), using the same
  following. Library parts taken to another version or row and components
  linked with their options go the same way (`update_library_parts`,
  `set_component_parameters`; mitcad#7934): a derived part's faces, named
  after its design's, are compared as evaluated before and after the edit
  (`linked_faces/parts.rs`), and a component's first change of options
  matches by the names in the design (`replace_component/own_options.rs`).
  A component that does not build after an edit is kept as it last built
  (`DocState::built_parts`, the file's top-level `last_built_parts`, with its
  source), and followed from there when it builds again (mitcad#7978,
  `linked_faces/built.rs`).
  What a joint left broken by any of these updates placed stays where it is,
  with what is joined to it (`linked_faces/held.rs`, mitcad#7945; what is
  joined to what is read in `joined.rs`, which the deletes of components and
  features use the same way through `DocState::hold_sides`, mitcad#7950, and
  the edits of a spacing set or a timber frame that take members away, for
  all but the members they place themselves, mitcad#7954); an
  opening,
  which reads the links before anything is evaluated, evaluates the design as
  its file has it first when that is needed.
- **Mating threads** (mitcad#6575, `document/cosmetic_threads.rs`,
  `thread_mates.rs`; with one modelled thread and the cones at their ends
  mitcad#6703, `document/thread_ends.rs`): the `interference` query asks
  the document for the threads of the bodies that overlap, those the `threads` query
  lists (`document/threads.rs`) and those of linked designs, which each
  linked body records beside its faces' names, in its own coordinates
  (those of the design's one component when it is linked as that,
  mitcad#7255), so that they need no file and no second evaluation. A
  modelled thread of the design is measured as its feature made it and taken
  to where its wall's history puts it (`BodyHistory::ways`, mitcad#7416):
  with the moves and scales of each body the wall was on, through joins and
  copies, at the size a scaled body gives it. So is any thread of a linked
  design and of a part made with options, cosmetic ones too, from the body as
  it came in (mitcad#7418): on that body, on the bodies it was joined into or
  split into, and on the copies of its faces. A cosmetic one, whose face is on
  the body, has to be on a face as wide there, and ends where that was cut
  shorter. Where its faces are elsewhere (a feature moved them on their body)
  or a feature kept no motion, a thread is followed by its faces instead,
  measured before and after each feature. A Thread feature's thread is listed
  on the bodies its own was joined into or split into by the same history
  (`Document::faces_taken`, mitcad#7420), a cosmetic one as long as what is
  left of its face there; so is a tapped hole's, measured on its wall as the
  hole left it, and a tapering thread that the span of a copy is taken from
  (`ThreadsLocal::cut_there`, mitcad#7421). A straight one on a part of its
  face is measured on that face as it was cut also on the body that others
  were joined into, and so is a copy of it, on the face it is the image of
  (`Document::copies_as_cut`, `document/threads/joined_copies.rs`,
  mitcad#7425): what is left of the face tells only how much of the thread a
  join closed. So is one whose face a feature changed on its own body, as an
  Extrude does over an end of it (`Document::kept_on`), and any copy with an
  undercut, whose groove took the end its part counts from (mitcad#7427). A
  cosmetic tapering thread takes its face along its part, so what is left of
  it is read on its cone (`document/threads/cone_left.rs`, mitcad#7638): how far
  that reaches from its apex (`Kernel::faces_along`) on the body as the thread's
  feature left it and at the marker. How far any thread reaches into
  a countersink or a chamfer is read on the body itself
  (`Kernel::end_cones`, `Kernel::faces_along` of the grooves), whichever
  feature made the cone.
  A Thread feature's thread on a part of its face is measured from the ends
  the face had before a join, on its own body too when others were joined into
  that (`ThreadsLocal::came_with_join`, mitcad#7420). A linked thread, modelled
  or tapering too, goes on to the copies that patterns, mirrors, Derives and
  copying Moves here made of its faces, found by their names
  (`F7:inst1(F3:import(5))`, mitcad#6615). On a copy that the copier scaled
  it is followed copy by copy, by the copier's own transform; a cosmetic one
  takes the size the design's own takes there
  (`scaled_thread_size`), from the size it was given, which the record
  keeps (`GivenSize`, mitcad#7033). A
  modelled thread of the design itself is on such copies too (mitcad#7036),
  from where the copier took it: the body as it was
  before a pattern of bodies, or the hole as its own feature made it for a
  pattern of features. A copying Move and a Derive take it along by their
  own motion too (`Document::copy_step`, mitcad#7246), so a thread that took
  its whole face, with nothing left to measure, is on their copies as well.
  Two states of a body do not tell where a face went that was both moved
  and cut between them; it is then followed feature by feature.
  `thread_mates` decides, without a kernel,
  whether two threads mate and gives the ring they share;
  `Kernel::without_rings` takes the rings off the overlap and refuses one
  it cannot split exactly, and the whole overlap is then listed with why.
  CAM reads the threads of its holes and shafts from the same resolver, by
  body and face, without the cones at their ends (`threads_on_bodies`,
  mitcad#7221). It leaves out modelled threads of copies at another size and
  those a pattern put on faces by their places: there CAM asks
  `Document::wall_threads`, which knows the thread by the wall's name
  (mitcad#7247, mitcad#7251).
- **Threaded ends** (mitcad#6756, `features/mount_thread.rs`,
  `thread_seat.rs`): a joint origin's mount frame may say that it is on a
  thread, with its size, usable length, shoulder or rim and default gap.
  `joints::apply` asks `thread_seat::seat` for a joint of an outside and an
  inside end where the shoulder stands (rim plus gap) at each recompute, so
  nothing of the depth is stored; what does not fit becomes the joint's
  warnings. `thread_mates::differing` judges the fit here as in the
  interference check. In a hole or on a round end of an ordinary body
  (mitcad#6920) the side's `frame_override.thread_end` asks
  `thread_bore::body_end` for such an end at each recompute: the wall's
  thread, which it finds from the timeline's features by the face's name
  (also through links, copies and derived parts), else its diameter, and
  the rim from the walls and cones around the axis.
- **A design linked with its components** (mitcad#2209,
  `document/link_tree.rs`): a linked design that has components comes in
  as read-only components of its own (`ExternalLink::tree` records what
  was made for which of the design's uids), with its joints, as-built
  joints, rigid groups and supported constraints and motion links on
  fixed geometry and number values, so that the
  linked occurrence can be flexible like a copy. A new linked occurrence
  of such a design (Insert Component, configured or not, and a reused
  component's new placement) starts flexible when that mechanism can
  move (mitcad#3608, `document/flexible_default.rs`:
  `DocState::flexible_by_default` in the insert's undo step).
  `DocState::editable`
  refuses those components (`Assembly::linked_in`); `update_links`
  updates them in place, keeping the joints' uids. The joints and the other
  relationships take their names in the design with their definitions, unless
  they were renamed here (mitcad#7367, `document/linked_feature_names.rs`:
  `LinkedFeature::name` records the name the design gave, saved as the
  file's top-level `linked_feature_names`). An opening that replaced names
  of a file without that record leaves the design modified until it is
  saved (mitcad#7823, `LinksUpdated::names_replaced`,
  `Document::mark_opened`). The linked component itself is named after the
  design's root component, else its file, and follows that name unless it
  was named here (mitcad#7917, `document/linked_component_names.rs`:
  `ExternalLink::naming` records which, saved as the file's top-level
  `linked_component_names`; the name comes with the design's policy,
  `linked_policy.rs`). What failed in a source while
  other bodies of it were built is a warning of the feature that holds them
  (mitcad#7658, `source_failures.rs`): a derived part warns as it is
  evaluated, a plain link keeps the failures of its last reading
  (`ExternalLink::failures`, the file's top-level `linked_failures`) and
  the end of every recompute warns of them. Update Link, Update All Links and
  an opening take a linked design with its own links updated in memory, the
  deepest first (mitcad#8165, mitcad#8206, `document/link_rebuilds.rs`: `LinkWalk` follows them, each file read once
  and none written, and `DocState::linked_through`, the file's top-level
  `linked_through`, records what a component took beyond its design's file);
  `Files::outlook` tells from the digests alone what a linked design would
  take, for `Document::link_states`; Locate Missing File reads the files as
  they are saved. Parts chosen on a link
  that has a tree prune that tree. Per-occurrence envelopes override the
  traversal's shown bodies and keep the assembly graph intact
  (mitcad#2252). Designs without components, links initially inserted
  with chosen parts and links saved before keep the flat form.
  A design without bodies (a skeleton of sketches and construction
  geometry, mitcad#3537, `document/link_references.rs`) links whole as a
  component whose base feature holds no bodies, followed by the design's
  sketches and construction planes, axes and points as fixed features
  (`ExternalLink::references` maps them to the design's uids); reading the
  file again updates them in place and keeps those still used when the
  design loses them. Its 3D sketches and Curve Through Points curves come
  in the same way (mitcad#5436): a 3D sketch with its solved points and
  curves and no relations, a curve through fixed points with its form and
  corner radii (owned parameters of the linked feature), its spline ends
  against fixed planes touching the supports where the ends met them, the
  places read from the design's evaluation (`ReadResolver`); no new kind
  or field is stored. The skeleton's user parameters come as parameters of
  the kind `ParamKind::Linked` (mitcad#6566,
  `document/linked_parameters.rs`): `DocState::linked_parameters` records
  the component, the number and the name each follows (the number first,
  mitcad#6874), every read of the file gives them with its geometry in one
  step, and
  `DocState::settle_linked_parameters` runs after each edit, so a link that
  goes by any way leaves the used ones as user parameters. The numbers a
  saved file has had are given to no other parameter after an undo
  (mitcad#6876, `document/parameter_numbers.rs`: `Document` notes them
  outside the state that undo changes), nor after an older version is
  restored or saved over the design (mitcad#6878,
  `file/parameter_numbers.rs`: a save and `ProjectRepo::restore` read them
  from the file they replace). Nor are the numbers of its features and
  occurrences (mitcad#6877) or its components (mitcad#6879, the file's
  `next_component`) given to others after an undo or a restore
  (mitcad#6880). A design that was never in a file takes none from the one
  it is saved over: it is no version of that design. An edit that makes a
  state of its own to put in place takes it from
  `Document::state_to_edit`, not from a copy of the state, when it adds any
  of them.
  Linked options can use parameters of the parent design. Their expressions
  follow parameter renames, and a successful evaluation clears the option's
  stored error even when it recovers the previous value (mitcad#2754).
  A design whose root holds nothing but one component (a new design's
  root and Component1, mitcad#2429) is inserted, copied or linked, as that
  component: `link_tree::single_component` finds it, a copy copies it by
  its path, and a link reads the design with it standing for the root
  (`LinkTree::top`, its placement composed into the occurrence's); once
  the file has more, Update Link brings the whole structure back:
  `DocState::open_top` gives Component1 a component of its own that
  takes its base feature and joints as they are, and the holder's
  references follow with the rewrites of Reparent Occurrence
  (`reparent::follow_moved_down`) and Move History into Component
  (`move_features::follow_into`), mitcad#2441; the read finds what was
  made for Component1's parts in the linked component itself
  (`PriorOccurrences::opened`). Such a link's chosen parts keep their
  paths from the design's root (the selection starts below the one
  component), and its envelopes are made in that component's
  coordinates.
  A linked library part whose design has components joined by a joint
  (a box with a hinged lid, mitcad#2911) takes the same tree
  (`link_tree::library_keeps_components`, `Document::library_tree` in
  `document/library_parts.rs`, the appearances' images read through
  `CopySource::Library`); `update_library_parts` and `update_links`
  update it in place with `DocState::update_link_tree`. Library parts
  without joints stay flat. A drive in a flexible occurrence keeps the
  joint's limits (`Document::drive_flexible_joint`). Inserted with
  options (mitcad#2948), such a part takes the tree of a design file
  linked with options (`TreeOptions`, its library source kept in
  `library_sources`; `insert_library_tree_with_options` and
  `update_library_tree_options` in `document/link_tree_options.rs`).
  The parts of a library design of several parts, each made by a derived
  part, are joined by the design's joints between them: joints of the
  host component on frames the derived parts give at the joints'
  origins (`derived_part::joint_frame_name`,
  `design_parts::part_joints`).
- **A circuit board linked from its `.kicad_pcb` file** (mitcad#2648,
  `document/board_design.rs`, `document/board_link.rs`, the reader
  `core/pcb`): the board file is not a design, so the link builds a
  design from it each time it is read (a `DocState` of the board's
  outline sketch, its extrusion and drill cuts, kernel-built thin copper
  and silkscreen bodies, and a component per footprint holding its STEP
  models' bodies or a courtyard box) and takes it as a design linked with
  its components (the tree above). `ExternalLink::board` keeps the options
  it is read with; its digest covers the file's text, the options, the project file beside
  it (`<board>.kicad_pro`, whose text variables the texts take; mitcad#3141) and the
  3D model files' sizes and times (`board_link::current_digest`, used by
  the `links` query and `update_links`). The footprints' properties (source
  `pcb`) come with the tree's components (`ReadComponent::properties`,
  `DocState::follow_board_properties`); a design file's tree has none.
  Edit in Place and chosen parts refuse a board.
- **A linked design's properties** (mitcad#4504,
  `document/linked_properties.rs`): the component linking a whole design
  takes the stored properties of the design's root (or its one
  component), source `linked`, at insert and whenever the changed file is
  read again (`file_link_updates` collects them, the callers apply them
  after the bodies; Edit in Place likewise); `follow_source_properties`
  is the board's rule shared, a user's value kept with the design's as its
  source value. Property values may refer to parameters and other
  properties (`document/property_references.rs`): stored as written,
  filled in by `ShownProperty::filled` wherever they are read; a copied
  component's bring the parameters they name and take their names in the
  copy (`DocState::copy_parameters`, mitcad#6735).
- **A linked design's policy** (mitcad#6600,
  `document/linked_policy.rs`): the linked component has the policy of
  what it stands for in the design (the root, or the one component).
  Whatever takes a file's new digest, or a library part's new version,
  asks `policy_to_take` and applies it with `take_linked_policies` in the
  same state. `ExternalLink::policy` records that the link took it; one
  without it takes its unchanged file's once. The features of a linked
  component and the occurrences of its tree are no containment violations
  (`policy::violations`): they come as their design holds them. The mass
  overrides in effect in the design come with the same step (mitcad#8185,
  `document/linked_masses.rs`, `ExternalLink::masses`): kept in the linked
  design's names and looked up by the link's records of what was made for
  what, never copied into this design's own. Code that copies components
  out of their links takes them from `Document::unlinked` or
  `unlinked_source`, where they are the design's own overrides.
- **A linked file that is not there** (mitcad#7826,
  `document/link_paths.rs`): `set_link_paths` changes the paths of links in
  place and plans the reading of the files as Update Link does
  (`link_updates.rs`'s `plan_links`), one undo step. The links of the
  project's other designs are rewritten in their files by
  `core/vcs/src/projects/links.rs`, which a move in the project uses too
  (`LinkWork`).
- **Edit in Place** (mitcad#2321, `document/edit_in_place.rs`,
  `app/files/MainWindowEditInPlace.cpp`): a linked component's design is
  edited in its own document inside the holder's window. The window's
  document becomes the linked design's (its tab lends it, so one file is
  never edited in two documents; the lending window disables its content
  but not the document tabs the frame hosts in its top row nor its
  notice's Show action, and takes no command, mitcad#3411) while the
  holder's waits; the holder's
  other bodies are shown in it as a read-only component that is runtime
  only (`ComponentDef::in_place`: no save, no undo step goes past it), and
  what a command picks on it is frozen as Save Component as Design freezes
  outside references (`save_component.rs`'s `freeze_scoped`). An automatic
  cut scope leaves that component out, and what cut scopes name of it is
  dropped after each command, from what is saved and when the mode ends
  (`CutScope::drop_places_at`, mitcad#6250). Finish
  gives the holder back, which takes the design's bodies through the same
  reading as Update Link (`link_updates.rs`'s `read_linked_design`) as one
  undo step. A component inside a design linked with its components
  (mitcad#3657) is edited through that design: the context is computed
  for the linked design's component (`in_place_holder`), the design's own
  component it stands for is active in the mode (`InPlaceContext::inner`),
  and Finish updates the whole linked design. One that the linked design
  links in turn (mitcad#7205, `document/in_place_chain.rs`) is edited in the
  file it is linked from: `in_place_target` follows the links through the
  designs' files, as a link tree does not tell a linked component from the
  design's own; the context is computed for the component that stands for
  that design in the holder; and Finish updates the designs between in
  memory (`Document::outer_design_with_edit`, each a document of its own on
  a fork of the kernel) and gives the holder the outermost one, so that the
  holder shows the edit at once while no file between is written. The start
  and the end are
  functions of both documents
  (`mitcad_model_api::begin_edit_in_place`, `finish_edit_in_place`), not
  JSON commands of one. The assembly's base feature is first in the
  design's features and left out of the timeline the API gives
  (mitcad#2353, `Document::in_place_leading`: the timeline query and the
  positions commands take are the design's own), and the view draws its
  occurrence faded (`OcctViewer::ActiveScope::outside`). The linked design
  is written as from its own tab: a project version, and the project's
  edit lock taken for the write (`LockController::takeForWrite`) or held
  by the tab that lent it. The mode itself holds the design's edit lock
  from its start to its end (mitcad#2389): the lending tab's, kept active
  while lent (`LockController::setLent`), or one the holder's window takes
  with its session, refreshes every half idle time and releases at the end
  (`LockController::holdLock`, `releaseHeld`); held by someone else, the
  mode does not start. A lock the mode takes brings the design up to date
  first, as its tab's would (`RemoteController::bringUpToDate`: a fetch,
  and a sync when the remote's version of that design is newer; refused
  in words when that needs a choice), and a request for the held or lent
  lock is answered as a tab's: releasing ends the mode
  (`LockController::Host::endInPlace`) and hands the lock over
  (mitcad#2397).
- **Assembly projections** (mitcad#3496, `document/assembly_projections.rs`,
  `mitcad_sketch::assembly_projection`): a projection of the assembly made
  in the mode with Link to Assembly is not frozen but kept in the sketch's
  `assembly_projections`, linked to the assembly's file (recorded as a
  link path, rebased by Save As) by the assembly's own names: the mode
  keeps, for each body it shows, where the body is in the holder and the
  holder's shape (`InPlaceSource`), and a face, edge or vertex of the
  shown copy is the holder's item with its geometry moved back (its kind,
  size and curves; the one in the same place in the kernel's list only
  among several alike, mitcad#3557). Circular references are refused,
  directly (another placement of the design) and through other designs
  (`document/assembly_projection_cycles.rs`: a placement of the design
  inside a linked design, read from that design's file, or a design whose
  own assembly projections come back to it).
  The entities are fixed reference geometry that keeps its last place at
  every evaluation, so the design opens on its own; nothing follows
  automatically. An update takes two documents as Update Link takes a
  file, through queries and a command: the design lists its requests
  (`assembly_projections`), the assembly's document gives the curves in
  the design's coordinates relative to the recorded placement of the
  design, or a problem in words (`assembly_projection_sources`), and
  `update_assembly_projections` moves the entities as a linked projection
  follows its source (`project::follow_links`), one undo step; a repair
  binds another file only when every source is there under the same
  names. The application reads the assembly's file without a tab
  (`MainWindow::updateAssemblyProjections`). Freeze Projection
  (`sketch.freeze_projection`) drops a linked or assembly projection and
  fixes its entities.
- **Projection Link** (mitcad#3836, `document/projection_link.rs`,
  `mitcad_sketch::projection_link`): a Project result's record moves
  between the sketch's `projections` (followed) and
  `unlinked_projections` (kept, not followed), its entities and their ids
  staying; `sketch.project` with `keep_source` makes an unlinked one with
  a record. Turning the link on runs in `Document::all_or_nothing` and is
  refused when the evaluation after it finds the source lost. The
  application's Project applies each pick at once
  (`CommandDef::appliesEachPick`): a command session that runs `build`
  for each new pick alone as its own undo step and takes a pick back with
  `takeBackPick`, using `sketch.project`'s `reused` so that what later
  picks share stays. Intersect does the same since mitcad#4128 (its
  `sketch.project` with `section` per pick, the same take-back); the
  batch panels are Project with Options… and Intersect with Options….
  A double-click on another sketch's curve in Project or Project with
  Options… takes its loop or chain (mitcad#5278,
  `InputDef::doubleClickPicks`): the session keeps the first click's
  pick, adds the loop's curves, and Project applies them as one undo
  step joined to the first click's, each still a pick of its own for the
  take-back.
- **Versions per part.** A part records the commit the user chose when
  inserting it; `update_links` reads that commit, never a newer one, and
  only `update_library_parts` (an undo step) moves a part to another
  version or row. Nothing checks for newer versions on its own.
  Revision names follow Git's tag/branch naming rules, including Unicode;
  invalid names are reported as errors. Only full hexadecimal commit ids
  are shortened in missing-version messages.
- **Cache** (`core/vcs/src/library/`): bare clones in the user's data
  folder, one per URL (`<name>-<8 hex of the URL's SHA-256>.git`), made
  and updated only on request: `https://` and `http://` by gix's own
  client without the git program (`core/vcs/src/remote/https.rs`,
  mitcad#1224: reqwest with rustls, ring installed as the process's
  crypto provider, the system's roots through rustls-platform-verifier;
  no credentials, no helpers; the fetch on a thread of its own, its
  progress and Cancel through `Control`), folders, `file://` and, with
  the setting Use the installed git program (`use_git`), every address
  by the system's git (`clone --bare`, `fetch` of branches and tags;
  `transfer.fsckObjects`, `gc.auto=0` so versions designs use stay); SSH
  addresses need that setting; read with gix's isolated options (no user or
  system git configuration). A part is read from the clone of its URL,
  else from any clone that has its commit with the library's id. A
  version's manifest is read and checked once in the process and kept by
  its commit, the last eight versions asked for (`library/kept.rs`,
  mitcad#6629), so a design with many parts of a library and the part
  picker's pictures do not each read it; what the lists read of its designs
  (table, options, threads, mount frames, the index) is kept with it by
  component (`library/kept_designs.rs`, mitcad#7269), without the user's own
  part numbers; the folder of a library being
  made is read from its files every time. Library
  content is data: no hooks or filters run, manifests and files have
  size limits, paths stay inside the repository, symbolic links are
  refused.
  The application and CLI share `LibraryCache::default_root()` through the
  bridge: `Mitcad/Mitcad/libraries` in the platform's data folder. Defaults
  also read the older CLI `mitcad/libraries` cache as an extra source;
  explicit root overrides do not. Existing caches are never moved or deleted
  during configuration.
- **Search:** runs over the fetched libraries locally, in one
  implementation for the commands and the application's pickers
  (`library/search.rs`, mitcad#7929), with a licence filter; the commands
  leave items without a licence out unless asked for. The git
  community index (`mitcad-index.json`) was removed in mitcad#4070: the
  Community library of MitCad Cloud takes its place, its catalogue read
  from the service and a library fetched only when one of its components
  is inserted.
- **Publishing:** a library of one's own is a MitCad project folder with
  version history; the library commands write its manifest and items, and
  the version history and remote commands record and push it.
- **BUILD parts** (mitcad#375, `core/vcs/src/library/build.rs`): a
  component's `build` block (role, slot systems, length, mount frames,
  connector, panel and linear data) and its supplier fields are kept in
  the manifest as written; `library check` holds them and the design
  against the rules of [libraries.md](libraries.md#build-components)
  (a slot connector's hole frames on its holes with the geometry kernel,
  `core/ffi/src/libraries.rs` over `core/model-commands/src/build/hole_frames.rs`,
  mitcad#3653: the library crate itself reads no geometry), and
  `library_build_candidates` fits connectors to a junction the model
  found (`build_junctions`) and parts to a picker's role and system. A
  manifest's `connections` (mitcad#7472, `core/vcs/src/library/connections.rs`)
  are ways of joining two profiles with parts and holes; the model gets the
  chosen one's definition through `LinkResolver::library_connection` and
  keeps it in the leading component's record, so that a design needs no
  library to change. The
  model never reads a library for this: the app asks the library side for
  candidates and passes the chosen part to the BUILD commands.
- **Suppliers' shops** (mitcad#950, `core/model-leaves/src/supplier_shops.rs`):
  libraries store their suppliers' part numbers only; MitCad's own list
  of the suppliers' shops by region (each supplier's part number form
  and product address patterns) makes the product links when articles
  are shown (`supplier_links`), for the region the user chose in
  Preferences. The list is MitCad's data and not a library's, since a
  design keeps its library version and the links must follow the shops.
  Nothing about shops is stored in a design.
- **Order lists** (mitcad#6166, `core/model-leaves/src/order_list.rs`): one
  supplier's order from a Bill of Materials' rows, a pure function of the
  rows' `order_parts` (`core/model-commands/src/document/order_parts.rs`), so that
  the `order_list` query, the library command of the same name and the
  Bill of Materials window (which gives it the rows it shows, of several
  designs in the Project scope) make the same list. An article chosen
  among several is a property of the component, so undo, saving and the
  project-wide edit need nothing of their own. The suppliers' upload forms
  are data beside their shops, and so is whether a supplier's part number
  means a pack (mitcad#6313): the libraries record no pack sizes, so the
  packs are given with the request, or worked out from the Pieces in Pack
  of the user's own part numbers (mitcad#6391), and a line without either
  is unresolved rather than ordered by its pieces.
- **My Part Numbers** (mitcad#6168, `core/model/src/part_numbers.rs`,
  `core/vcs/src/library/numbers.rs`): the user's own list of suppliers'
  part numbers is a file of the user's library folder, not of a library
  or a design. The model owns the file, the CSV and the import; the
  library side tells it which sizes have a designation
  (`LinkResolver::library_sizes`, from each component's rows and naming
  pattern, kept per library commit for the process and read only when
  the list has numbers or is imported into). `parts_list` and the library
  commands put the numbers beside the library's articles when they
  answer, so a design never keeps them.
- **Mount frames** (mitcad#525, `core/model/src/document/mounts.rs`,
  `core/vcs/src/library/mounts.rs`): any part's joint origins with a
  `mount` (face, shaft, hole, grid, foot; the joint a placement makes).
  The design is what counts: an insert keeps them as joint origins of the
  new component (a linked part's on fixed planes, read again with its
  bodies), and `insert_component`'s `mount` places the part by one with
  its joint, grids by their cells, a pin's frame on a hole's frame and in
  the size of the hole (mitcad#6398, mitcad#6920:
  `document/mount_size.rs` looks through the part's sizes,
  `document/hole_way.rs` reads what the hole asks for, its thread or its
  diameter, and follows a screw's way through the holes in line); the
  manifest's `mounts`, which
  `library_add` writes from the design and `library check` holds against
  it, tells the app which parts have frames before it reads a design.
- **Piping** (mitcad#7161): a mount frame may have a `port`, what a pipe end
  is (`core/model/src/features/mount_port.rs`), and a component a `piping`
  block (shape, material, standard); the library's index keeps both for
  every size (`core/vcs/src/library/piping.rs`), so choosing a component
  reads no design. Three layers, each used by the next: which two ends go
  together and how deep (`core/model/src/pipe_fit.rs`), what the user's
  choices come to among all libraries' components
  (`core/model-build/src/piping_choice.rs`), and placing, editing, flange
  sets and weld seams (`piping.rs`, `piping_set.rs`) as ordinary library
  components, joints, bound lengths and welds. Libraries that MitCad Cloud
  offers but this computer lacks are listed from a file in the cache
  (`core/cloud/src/piping.rs`). The panel
  ([app/command-notes/piping.md](../app/command-notes/piping.md)) only asks
  `build_piping_choices`.

In the app (`app/files/MainWindowLibraries.cpp`, `LibraryDialogs.cpp`)
fetches run as `RemoteTask`s on their own thread with Cancel; the other
library commands are local and run on the UI thread; inserts and updates
are model commands (jobs on the model worker). The component picker
(`app/library/`, mitcad#418) shows the library's parts as pictures for
Insert from Library and the part-choosing commands: previews are read a
few at a time while the UI is idle, only for tiles in sight; the user's
favourites are app settings, not design data; the design's library components
come from the model's `library_usage` query. Its groups are a tree
(mitcad#527): the libraries' answers give each component its groups'
names from the top (`groups`, from the categories' `parent` and path
names), and the app merges groups of the same names across libraries
(`PartGroupTree`). A part with mount frames is placed by Place Component
(`app/commands/MountCommands.cpp`), a panel of the framework whose
preview is the model's `mount_preview`, drawn in the part's own appearances
(its `looks`, mitcad#6717), with Modeled Threads the bodies with their
grooves, read and meshed in the background once for a size
(`library/ModeledThreadsPreview.*`, mitcad#7715); the selection made before Insert
from Library is its preselection, so a hole's rim selected first is its
Place On (mitcad#1197).

A body's grain direction and its direction down onto the print bed are
kept as the body lay before the features that move it and keep its id
(Move without a copy, Align, body transfer; mitcad#7673,
`document/body_directions.rs`). They are given turned by those features'
`Output::moved`, up to the marker for the queries and up to a feature for
its evaluation, so an edited, suppressed or deleted move needs nothing to
follow it. Whoever copies a body's shape as it lies into a body of its own
takes the directions through `body_attributes_made_own`,
`body_own_grain` or `print_orientation`, not from the attributes, and
turns them with `BodyAttributes::turn_directions` where it moves the shape
into other coordinates (mitcad#7678); a command that builds the same bodies
in other coordinates turns them with `DocState::rebase_directions`. A print
bed face that the new body has no name for becomes its direction down
(`Document::print_bed_face_down`, mitcad#7680).

Bodies go from one open design to another without a file (mitcad#4094):
the `copy_bodies` query (`core/model/src/document/body_paste.rs`) answers
plain data, each body's B-rep placed in the copied design's coordinates
with its name, the definitions of its material and appearances and of its
painted faces' filament materials, and its
grain direction and print orientation (mitcad#7670), which
the application keeps on the system clipboard
(`application/x-mitcad-bodies`, `BrowserController::copyItems`), so any
design window of the process pastes it; `paste_bodies` makes one base
feature of it in the active component, bringing the definitions in as a
link's looks are (`linked_looks.rs`), and refers to nothing of the source.
Components go likewise with their history (mitcad#8101,
`document/component_paste.rs`): `copy_components` answers the chosen ones as
a design of their own, a clone of the state without the rest, on the
clipboard as `application/x-mitcad-components`, and `paste_components`
copies that design as an insert does and takes its components out into the
active one.
A Build part's bodies follow their source's looks in the part's row and
options the same way (`document/build_looks.rs`, mitcad#6280): `apply`
compares each Build part with the state before the step, evaluates a
source that binds its bodies' looks in the part's combination, and gives
a body the new look where it still has the one its source gave before.
Insert as a Copy of chosen parts copies the whole design with its history
and then deletes the occurrences and removes the root bodies not chosen in
the same undo step (`document/copy_parts.rs`), refusing a component whose
placements are ticked differently, since a copy shares a component's
contents among its placements. What a copied component keeps besides its
features (mitcad#6935: body names and formulas of names, split pieces,
sketch blocks, image references, decals, annotations, mass overrides,
construction sets, timeline groups) is in `document/copy/kept.rs` (the
blocks' numbers here in `document/brought_blocks.rs`, which a paste of a
sketch uses too), run by
`copy_component_sharing` for every copy with its history; Make Unique
leaves the drawn items to `beside.rs`. Every field of `DocState` is in one
of the three lists of `document/copy/fates_tests.rs` (copied, left behind
on purpose, not a component's), which fails for a field in none of them.
The join tolerance is the design's with an exception per component
(mitcad#7119): `ComponentDef::join_tolerance`, set by a copy from a design
with another one, read through `DocState::join_tolerance_in`; a result's
`Read::JoinTolerance` names the component whose it was.

### Live assistant window selection

Each document window's live MCP listener publishes its authenticated
endpoint and a separate token-free, owner-only window state beside it
(`app/mcp/LocalEndpoint.*`). The state contains the latest UTC activation
time, the design title (`TitleBar::documentTitleOf`: without Qt's `[*]`
placeholder and the application's name, mitcad#1149) and initialized
client names. The CLI authenticates the live endpoints before choosing the one active last; an explicit `--instance`
chooses that instance only. The bridge holds that socket for the entire
session. Connect AI Assistant reads the window states to name local and
other-window connections; the assistant indicator retains only local
clients. Stale endpoint cleanup and ordinary shutdown remove both files.

### Live working context

The live resource `mitcad://ui-context` (mitcad#4989, docs/mcp.md
"Working context for controllers") is the working context of the design
that a connection uses: its handle, its workspace, the toolbar tab shown
(`Ribbon::currentTab`) and whether a 2D or 3D sketch is open
(`MainWindow::mcpUiContext`). `app/mcp/LiveServer.cpp` gives each
authenticated session the context of its design (`contextWindow`: the one
it uses, else the active one, else none) before each of its messages, and
again once a window's `Ribbon::tabChanged`, `sketchModeChanged` or
`drawingModeChanged` has settled, or the windows or the active one change.
The Rust session (`core/mcp/src/ui_context.rs`, `set_ui_context`) keeps
the last context and returns a `notifications/resources/updated` only for
a different one to a subscribed client. The resource is read-only and has
no design content.

### Autosave

Autosave writes unsaved work as a single-file design (format 2) with a
metadata file and a session lock to a recovery folder in the user's local
app data, never into the project (format: [app/COMMANDS.md](../app/COMMANDS.md),
Files). It writes only when the revision changed. While the selection card's
values are read its timer waits and looks again soon (`AutosaveManager::waits`,
mitcad#6488), as its look at the document would stop them. On start the app offers
sessions whose lock is stale; a recovered document keeps its file path
but is modified and has no undo history. With the design, each autosave
writes the results computed since the last save to the result store
(mitcad#1796): taken on the UI thread with the snapshot (their shapes'
bytes, `Document::take_results_to_write`), compressed and written on the
autosave's thread, so that a recovered design opens from the store.

The digest autosave keeps of the design's file as opened or last saved is
also what Save compares the file with where no version history does, and
what the watch of the file tells changes by (mitcad#5170,
`app/files/DiskChange.hpp`, `DesignFileWatch.hpp`).

The end of the user's session asks nothing (mitcad#5442,
`app/framework/SessionEnd.hpp`). On Windows the system's question
(`WM_QUERYENDSESSION`) and Qt's `commitDataRequest`, which X11 session
management also sends, write every modified design's recovery copy
synchronously on the UI thread (`AutosaveManager::writeNow`, also with
autosave off). `WM_ENDSESSION` with wParam TRUE, or a quit after such a
request, ends the session. Then `MainWindow::closeEvent` closes without
the save question: the copy stays for the next start, the edit lock is
released without a sync or a progress dialog
(`LockController::sessionEnding`), and remote and live work stop without
waiting. A cancelled end (`WM_ENDSESSION` FALSE) goes back to the normal
close. macOS asks the application to quit as Quit does, so nothing of this
applies there. Open dialogs follow screen changes
(`app/framework/ScreenChanges.hpp`): when a screen is added or removed or
its available area changes, each visible dialog that the user has not
moved, or that is off the screens, is centred on its parent again and kept
inside the screen. A main window off every screen goes to the nearest
one.

A window that does not answer still leaves its designs' recovery copies
(mitcad#5863). After each finished change `MainWindow::holdRecoveryState`
takes the model's `RecoveryState` (`core/model/src/file/recovery_state.rs`):
the definition state with its features and B-rep data shared, as an undo
step holds it, and nothing serialized. `RecoveryFiles`
(`app/files/RecoveryFiles.hpp`) keeps the newest of each design; none is
taken while a command is open or a job has the document. At a hang a
thread of the watchdog's serializes and publishes them
(`RecoveryFiles::writeAllHeld`), so it never reads a document in the middle
of a change. `AutosaveManager::writeNow` does the same on the UI thread
where the document cannot be read. The autosave's thread, the UI thread
and the watchdog's write through the same object: each state has a ticket
from when it was taken, an older one never replaces a newer one, and files
removed at a save are not written again.

### Locks of designs outside projects

A design outside projects is locked by an owner file beside it
(mitcad#5170, `.<file name>.mitcad-lock`, `app/files/DesignOwner.hpp`),
while the setting `documents/lockDesigns` is on. It is advisory and needs
no service: who edits the design, the computer, the process with its start
time, since when and last active. An owner whose process on this computer
is gone is none; another computer's is shown and can be taken over. Each
write replaces the whole file and the last one holds, so two that take it
at once end with one owner, the other one's window read-only. A synced
folder brings the file late, therefore Save never relies on it. The file is
read and written on one worker thread for all windows
(`app/files/FileWorker.hpp`); the read-only mode, the banner and the dialogs
are the edit locks' (`LockController`). Details: app/COMMANDS.md, "Designs
outside projects".

`mitcad-cli` respects the owner file (mitcad#5703). The model has one guard
per process (`core/model/src/file/write_guard.rs`), which every design
writer asks immediately before it replaces the file, after the long work
(recompute, preview, compressing the B-rep data): `Document::save_file` and
the saves built on it, `save_as_single_body`, `ProjectRepo::restore` (before
the store, the file and the commit) and the headless MCP server's
`document_save`. A save into a project holds its new B-rep and drafting
chunk files in memory (`HeldStore`, `core/model/src/file/held_store.rs`)
and writes them only once the guard lets it through, before the design
file: a refused save leaves nothing in the store (mitcad#5718). The
application registers none. `mitcad-cli` registers one at start through the
bridge (`guard_design_writes`, `core/cpp/bridge/design_write_guard.hpp`):
the Rust side asks a project's edit lock on its remote
(`ProjectRepo::edit_lock_refusal`, the command line's session: that of the
write's author when it names one, `version restore --author`
(`check_design_write_by`, mitcad#5718), else git's configured author's, as
`lock take` makes it), and the C++
side (`tools/cli/write-guard.cpp`) reads the owner file with the
application's own code (`DesignOwner.cpp`, with `OpenToRead.cpp` and
`ProcessStart.cpp`, Qt Core only). A running owner, another computer's or
an unreadable file refuse the write (exit status 6); `--force` passes only
a running standalone owner; the file is never written or removed.

## Imports with history

`.f3d` designs and FreeCAD documents are replayed as MitCad features,
each step checked against what the file stores (the `.f3d` ASM history;
FreeCAD's per-feature shapes). What cannot be translated or does not match
falls back to a base feature of the stored bodies, and the replay
continues on it. What the report says stays on the timeline as import
notes in the definition state (mitcad#170, `core/model/src/document/import_notes.rs`):
the fallbacks' base features and partial items show as warnings, and an
item the file had suppressed or failed becomes a suppressed `placeholder`
feature at its place. An `.f3d` item suppressed in the file comes in as
its own feature, suppressed, where its definition translates
(mitcad#180, `core/import-replay/src/suppressed.rs`). The `.f3d` history is matched by its solids; its surface
bodies come in with the fallbacks as stored bodies, which joins and cuts
without participants then leave alone. Both run over the `Kernel` trait,
so they are testable on the mock kernel; the app runs them in the import
process.

With *Preserve parametric history* (`preserve_history`, mitcad#7372; asked
for by File › Open and Import, off by default) nothing falls back: a
feature that does not build or does not match stays with its definition,
those after it too, and a placeholder stands for one that cannot be
translated. The stored bodies are then only compared with and tell what
the picks are, in trials that are undone
(`core/import-replay/src/preserve.rs`; `preserve.rs` of
`core/import-fcstd` and `core/import-solidcraft` for theirs).

The replay's geometry differs from the file's by the kernels' noise (an
earlier feature built a micrometre otherwise). The `.f3d` import's
geometric tolerance (`import_f3d`'s `geometric_tolerance`, 0.01 mm by
default; Preferences, Design) is the distance within which the replay's
geometry is taken as the file's where no exact match is: the lookups of
decoded edges, faces and vertices look within 1e-3 mm first and then
within it, and an item's new faces must lie on the file's within it
(mitcad#224, `core/import/docs/f3d-fallbacks.md`). Fillets and chamfers with a tangent
chain follow MitCad's own chain (edges that meet end to end in the same
direction), not only the kernel's (`reference/dress-ups.md`, fillet).

- `.f3d`: the design streams are decoded into the dump IR
  ([SCHEMA.md](../core/import/SCHEMA.md)), which external dumps (route A)
  also use; formats in [ASM_FORMAT.md](../core/f3d/ASM_FORMAT.md) and
  [OGS_FORMAT.md](../core/f3d/OGS_FORMAT.md). The file's single timeline
  is split by component: each item goes into the component whose bodies
  it changes, else the one that owns it (an item that changes the bodies
  of several components has a feature of its own in each other one,
  replayed there, mitcad#169), and a feature that uses another
  component's sketch gets a copy moved by the occurrences' placements at
  its point of the timeline (features work only on their component's
  bodies). Occurrences take the placements the file gives them at the end
  of its timeline (where the timeline's items put them last, which the
  decoder reads per item, mitcad#81; else the last captured positions,
  else the stored transforms), and the file's captured positions come in
  as `capture_position` features at their points of the timeline;
  occurrences of components of other documents (inserted parts,
  fasteners) are occurrences of empty components during the replay, which
  the import then fills (mitcad#196, `core/ffi-imports/src/f3d_references.rs`,
  `core/import-replay/src/references.rs`): each document the design refers to
  is imported from its own file (the reference folder next to the design,
  folders and files given, the GUID the file's manifest lists; the
  application asks for each one not found, the command line never) with
  its history and its own references, and copied into its component
  (`Document::fill_component_copy`), the captured positions inside it
  coming in as `capture_position` features of it; one undo step with the
  import. A document's final bodies are compared with its file's by volume
  only (the design takes no more from them), and the occurrences inside the
  copies are placed in one step (`Document::set_occurrence_transforms`,
  mitcad#4857). A document not found leaves its components empty, the report
  naming it. The file's joints come
  in as joint features only where they hold where the file places the
  occurrences (nothing the import adds moves an occurrence elsewhere),
  else as as-built joints of the placements; whether a joint holds is
  computed from its frames before it is added, so a joint item costs one
  recompute (mitcad#87). Rigid groups come in as rigid groups. Mesh
  bodies (mitcad#1366) are no part of the ASM history: their containers
  (`mitcad_f3d_file::paramesh`, raw LZMA streams of their own decoder)
  are placed by the design's mesh body records
  (`mitcad_f3d_decode::mesh`), the import's geometry gives them to the
  replay (`StoredGeometry::take_meshes`), and the item that made them
  (`MeshFeature`) comes in as a base feature of mesh bodies
  (`Kernel::triangle_body`) in its component
  (`core/import-replay/src/meshes.rs`); the history's comparisons leave
  mesh bodies out. Later undecoded steps on a mesh body (mitcad#2899,
  the decoder's `steps`) say what they are; a conversion into a solid is
  tried as Convert Mesh on the mesh body (analytic within 0.05 mm, so
  that chords across a round become one arc, then analytic and faceted
  within the geometric tolerance 0.01 mm, mitcad#5013, mitcad#5072),
  checked against the history,
  and where the stored bodies stand in, the mesh body is hidden after
  the replay; a step that moved the mesh body (the decoder's `moves`) is
  a Move of it, the body brought in where it stood before its moves,
  taken as the file stores it (no history state holds a mesh body).
  Their physical materials and appearances
  (`_f3d.appearance.meshes`) come in with the appearances family, joined
  by their mesh body records (`Importer::mesh_bodies`,
  `core/import-appearances/src/meshes.rs`, mitcad#1376); the import of
  the stored bodies alone (`import_f3d`, `core/ffi-imports/src/exchange.rs`)
  brings the mesh bodies in too.
- FreeCAD: `core/freecad` reads the archive and XML (`roxmltree`, DTDs
  refused, nesting, expressions and B-splines bounded against hostile
  files, mitcad#932); enumerations are indices, mapped per FreeCAD version
  through `core/freecad/data/enums.json`.

How both work, their limits and corpus tests:
[core/import/README.md](../core/import/README.md) and, for FreeCAD
documents, [core/import-fcstd/docs/freecad.md](../core/import-fcstd/docs/freecad.md).
Real files are kept
outside the repository (`MITCAD_F3D_CORPUS`, `MITCAD_F3D_MODELS`,
`MITCAD_FCSTD_CORPUS`, `MITCAD_IPT_CORPUS`;
[development.md](development.md#freecad-reference-models-and-corpus)).

`.ipt` parts (mitcad#60) come in with their history: `core/ipt` decodes
the part's parameters, sketches, work planes and features from the
definitions segment into the `.f3d` import's dump IR, and `mitcad-import`
replays it against the ASM history of the B-rep record
(`core/ffi-imports/src/ipt_history.rs`), with the same checks and fallbacks as an
`.f3d` design (`core/ffi-imports/src/ipt_import.rs`; the `import_ipt` command), in
the import process like the others; or only the bodies stored in the file
as base features (`bodies_only`). The triangles of mesh features (kept in
the graphics segment, not the B-rep record) come in as mesh bodies, base
features after the replay; a part without bodies opens empty, with a
warning.

`.iam` assemblies (`core/ffi-imports/src/iam_import.rs`; the `import_iam`
command, also `import_ipt` with an assembly) import each distinct part
file once into a document of its own with the `.ipt` import, and place it
as a component: its stored bodies shared as one base feature, or with
`history` its replayed design copied in (`Document::add_component_copy`).
With `history`, a part whose replay fails comes in as its stored bodies,
and the report gives each part's outcome. The light bulb totals count
sketches and work features once per replayed part definition, including
how many the file or the import's default hid. The referenced files are
resolved before the first part is imported, so that the worker's trace
counts the parts (`part <n> of <m>`) for the application's progress
(mitcad#507). File › Open and Import ask for the history (**Parts with
their design history**, remembered; `app/files/IamImport.*`).

IFC building models (mitcad#273) come in through `core/ifc` (the reader:
no geometry) and `core/import-ifc` (`mitcad-import-ifc`) on the `Kernel` trait
(`core/ffi-imports/src/ifc_import.rs`; the `import_ifc` command): the spatial
structure as components (storey planes, grid axes), each element's swept
solids and booleans as features and its breps and face sets as bodies
the kernel builds from their faces and triangles (`Kernel::boundary_body`,
`Kernel::triangle_body`; the OCCT side reuses the B-rep builder of the
other imports), all of one element in one command
(`Document::add_features_with`: a building of thousands of elements is
thousands of commands, not tens of thousands), types' shapes as
components with occurrences, openings cut from their elements. The
report accounts for every product of the file.

`.dwg` drawings (mitcad#453) hold no history: `core/dwg` reads the
drawing and plans its components (each named block with 3D content a
component, each rigid insert an occurrence; anonymous blocks and scaling
or mirroring inserts copied in place), the B-rep records of its solids
are converted by `core/asm` (the text form of older drawings
through `asm::text`) and built by the imports' B-rep builder, its 3D
faces and meshes become mesh bodies, one base feature per component and
layer (`core/ffi-imports/src/dwg_import.rs`; the `import_dwg` command), in the
import process like the others. What the drawing hides (layers off or
frozen, invisible entities, layer `0` in blocks by the insert's layer) is
planned there too and comes in as hidden bodies and occurrences.

`.3dm` models (mitcad#1715) hold no history either: `core/3dm` reads the
archive and converts its B-reps (their topology kept, an edge on a
polycurve split into one edge per segment, the trim curves left to OCCT),
extrusions and untrimmed surfaces to the neutral B-rep model, which the
imports' B-rep builder builds; a B-rep it cannot build comes in as its
saved render mesh. Each block is a component, each rigid instance an
occurrence, scaling or mirroring instances copied in place; one base
feature per component and layer (`core/ffi-imports/src/import_3dm.rs`; the
`import_3dm` command), in the import process. The reader checks every
length and count of the untrusted file against its chunk, nests chunks
64 deep at most and checks the values the B-spline code relies on
([its README](../core/3dm/README.md#untrusted-files)).
A SubD object's control net (level 0, `core/3dm/src/subd.rs`) becomes
the cage of a Form feature in its component (mitcad#1757): the one place
an import makes a parametric feature of a `.3dm` model. A control cage
kept with an `.f3d` Form body maps onto a Form's cage where it is uniform
(`ControlCage::form_cage`) and opens as a Form on request (`form.create`,
primitive `kept_cage`); the imported body stays, since the Form's
Catmull-Clark surface is not the stored faces exactly.

`.sldprt` parts and `.sldasm` assemblies (mitcad#2929) come in as their
geometry and structure; the feature history is mitcad#2930. `core/sldprt`
reads both containers, a part's configurations and the XT transmits that
keep each one's bodies (its partition, else its imported features'),
`core/xt` reads the XT data against the schema the file embeds and
converts its bodies to the neutral B-rep model, which the imports' B-rep
builder builds (each body's build given up after the kernel's time limit,
`kernel::abandon`). A part is one base feature; an assembly's instance
tree gives a component per part file and configuration and per
sub-assembly, and an occurrence per reference with the file's placement.
Referenced files are found as the `.iam` import finds them, with the same
Missing Files dialog and Locate Missing File (`locate_missing_file` hands
these files to `core/ffi-imports/src/sldprt_import.rs`; the `import_sldprt`
command), in the import process.

XT files, `.x_t` (the text form) and `.x_b` (neutral binary), come in
the same way (mitcad#5979, `FileKind::Xt`, the `import_xt` command in
`core/ffi-imports/src/xt_import.rs`): `core/xt` reads either form through one node
reading (`XtFile::read`: the text form's and neutral binary's primitives
behind the same schema differences and nodes, the files' block of
`**`-lines passed over), and the bodies are built by the function the
`.sldprt` import uses (`build_xt_bodies`). A file whose root is a body is
one base feature; an assembly transmit (`core/xt/src/assembly.rs`) gives a
component per part it instances and an occurrence per instance at its
transform, metres converted to mm; names come from the file's name
attributes, else its stem.

`.par` and `.psm` components and `.asm` assemblies come in as their
geometry and structure too (mitcad#6766, `FileKind::Par`, the `import_par`
command in `core/ffi-imports/src/par_import.rs`): `core/par` reads the compound
file, `core/xt` its bodies, and `build_xt_bodies` builds them. A component
is one base feature with its bodies' names, colours and visibility; an
assembly gives a component per linked file, a sub-assembly's inside it,
and an occurrence per reference. The files are found by the `.sldasm`
import's search (`find_saved`), with the same Missing Files dialog and
Locate Missing File. What does not come in is a warning each, said once;
bodies that would be an older state than the last one are refused.

`.rvt` projects and `.rfa` families (mitcad#274, mitcad#275, mitcad#333): `core/rvt`
reads the container (the compound file module shared with `core/ipt` as
the `mitcad-cfb` crate), the paged gzip streams, the metadata and the
file's own serialisation schema, and walks the element records by that
schema; its `building` module reads the building elements' parameters
(location curves, joins, layers, boundary loops, sections, cut loops,
grids, links), and its `brep` module the geometry the file keeps of its
elements (winged-edge B-reps in their faces' parameters, types placed by
transforms) from the partitions' geometry chains. `core/import-rvt` (`mitcad_import_rvt`)
brings a project in through the model's kernel, one component per level
with its construction plane: walls, floors, roofs, ceilings, columns,
beams and stair runs rebuilt as features
(the IFC import's feature builder, a command per batch of elements, which
are evaluated on several threads), each checked
against the IFC export of the same project when one is given (by
GlobalId) or else its stored box and undone when it disagrees; every other
element a body: a mesh of the geometry the file keeps (triangulated in
`mitcad_import_rvt::geometry`), else the reference's body, its saved
mesh or its box (hidden unless structural); linked models (projects, IFC
files) in components of their own (`core/ffi-imports/src/rvt_import.rs`; the
`import_rvt` command), in the import process like the others, under the
memory guard.

SolidCraft designs (`.sc` or `.solidcraft`, mitcad#450; a `.sc` file
only when its format key is SolidCraft's, as other programs use `.sc` too,
mitcad#1622) come in with their history through `core/solidcraft` (the reader: the JSON document or its container,
every file format upgraded to one by SolidCraft's own steps, adapted in
`third_party/solidcraft`; no geometry) and `mitcad-import-solidcraft`
module on the `Kernel` trait (`core/ffi-imports/src/solidcraft_import.rs`; the
`import_solidcraft` command, also the headless MCP server's
`document_open`), in the import process like the others. The file keeps
definitions, not bodies, so every feature is MitCad's own evaluation:
parameters keep their names and expressions, sketches their constraints
and dimensions, and faces and edges are found by SolidCraft's persistent
names and pick points on the rebuilt bodies, then followed by MitCad's
topological names. Components, occurrences, joints, motion links, contact sets, motion studies and sheet
metal map to MitCad's; a feature without a counterpart, or one that fails, is a
suppressed placeholder with the reason, and the report lists it
([core/import-solidcraft/docs/solidcraft.md](../core/import-solidcraft/docs/solidcraft.md#solidcraft-import)).

## Forms: subdivision surfaces

A Form (mitcad#1757, the feature type `form`) is a body whose surface is
the Catmull-Clark limit surface of a control cage, made an exact B-rep, so
that fillets, booleans, holes and exports work on it as on any body. The
cage is the feature's stored data: vertices and faces with ids of their
own (a face is the loop of its vertices, counter-clockwise from outside),
creases with a sharpness, corners and an optional symmetry plane, whose
cage stores one half and mirrors the other. Its edits are JSON commands
(`form.*`, [reference/core.md](../core/model-api/src/reference/core.md), "Form"), each
one edit of the definition and one undo step
(`core/model-commands/src/document/forms.rs`); the features after it recompute.

The work is split as everywhere else:

- `core/subdiv` (`mitcad-subdiv`, Rust, no OCCT): the cage and its checks,
  the edits (a symmetric cage's topological edits are made on the whole
  cage with their mirror images, and the stored half is cut from the
  result again), the slide of an edge, chain or loop over the faces beside
  it (`slide.rs`, mitcad#7440: each vertex along the one edge that leads
  away on that side, from the cage as it was, so nothing but positions
  changes), the subdivision (the rules of Catmull and Clark;
  semi-sharp creases as DeRose, Kass and Truong give them; boundaries as
  sharp creases), the limit positions of vertices, the limit surface as
  patches and a preview mesh for editors.
- `core/model` (`features/form.rs`): the feature evaluates the patches and
  asks the kernel for the body (`Kernel::patch_body`), then joins, cuts or
  intersects it like a primitive; an open cage gives a surface body.
- `geometry/src/form.cpp`: each patch a `Geom_BSplineSurface` and a face,
  sewn (`BRepBuilderAPI_Sewing`, 1e-6 mm) and, for a closed cage, made a
  solid with its material inside; each face named by its patch.

**The limit surface as patches.** The cage is subdivided once, so that
every face is a quad (a cage face of `n` corners gives `n`); each quad is
one patch, its parameters running from its cage corner, u towards the next
corner's edge and v towards the previous one's, so that its normal points
out of the cage. Faces are named per cage face and corner,
`<feature>:cage(<face id>)#<corner>` (`mirror(...)` on a symmetric cage's
mirrored half): a reference to `F7:cage(3)` finds all of a cage face's
patches, and the names stay while the cage is edited.

- A **regular** quad (each corner inside the cage with four edges and four
  quads, no crease or corner there) has a limit surface that is exactly
  the uniform bicubic B-spline of the 4 x 4 control points around it. Its
  patch is that surface, converted to a bicubic Bézier patch.
- **Other** quads (at an extraordinary vertex, a crease, a corner or the
  cage's boundary) have no polynomial limit surface. The mesh is
  subdivided three more times and the exact limit points of the vertices
  on the quad (an even 9 x 9 grid of the quad's parameters) are
  interpolated by a clamped bicubic B-spline whose inner knots are the
  means of successive parameters.

Neighbouring patches meet without a gap, with no tolerance to tune: a
tensor-product interpolant's boundary curve is the curve through its
boundary points alone, and the patch across the boundary has the same
points there. Where that neighbour is regular, its boundary is a cubic,
which the interpolation gives back exactly (every cubic is in the spline
space, and the interpolant is unique), so the boundaries agree to
rounding, far below the sewing's 1e-6 mm. Across a smooth boundary the
interpolated patches are tangent within the interpolation's error (the
tests ask less than 8° and find far less); along a crease or the cage's
boundary both sides follow the crease's limit curve and meet at an angle,
so a creased edge stays sharp.

## Pocket Insert

`core/model/src/features/pocket_insert.rs` resolves the picked part and
target in their own components at the feature's place on the timeline.
It uses the same relative transform to place the pocket tool and prepare
the rigid joint's two frames. Consequently a change to the part, its
seat or the target moves the joint and rebuilds the cut together. The
normal solver receives the prepared frames during recompute. A failed
solve leaves the body changes unapplied.

Combine Cut's tool growth supplies clearance and its explicit target
scope keeps the cut with the selected body or machined occurrence. The
kernel builds the sideways sweep from the part's silhouette. The seated
part's body and occurrence identity are retained.

## Names by formulas

A component's or a body's name can be the value of a text formula of the
design's parameters (mitcad#3861, `core/model/src/document/name_formulas.rs`).
The formulas are part of the definition state (`DocState::name_formulas`,
saved as `name_formulas`); the names stay stored as they are, so a design
opens, renders and is referenced by them without evaluating anything.
`Document::apply_inner` lets every name follow its formula in the undo
step of the edit that changed what it reads (a parameter edit, a
configuration applied, a table edit), after the recompute, with the
usual checks of the name: a value that cannot be the name keeps the last
valid one, and the `components` and `bodies` queries say why. Names are
not read by evaluation, so a component's rename by a formula recomputes
nothing (`history_reuse` treats the formulas as it treats names), and the uids
that references use do not change. A parameter a formula uses is not deleted,
and a feature's own one stays as a user parameter when the feature goes
(mitcad#6697, `document/parameter_readers.rs`, with the Equation Curves and
the linked designs' options): `DocState::stored_parameter_users` names the
users for the refusal, the Parameters window and Where Used,
`stored_parameter_ids` gives `release_params` what to keep.

## Drafting read with its project's design

A project's design keeps its drawings' 2D drafting in chunk files of the
project's `.mitcad/drafting` (mitcad#4734); the design file names them
(`drafting_references`). Opening a design from its project
(`load_parts_at`, and `load_state_in` for a library's design) reads them
whenever the design needs its store (`needs_store`: B-rep data, library
sources or a drawing whose drafting is unread), also when the drafting is
its only stored data (mitcad#5929: such a design opened with its drawings
unread, and every edit was refused). The check is kept apart from
`has_references`, which also chooses the version a file is written in, so
a version 2 file whose drawings name chunk files reads as it is.

A drawing whose chunk files cannot be read stays unread: its references are
kept, saving writes them again, and `DrawingDrafting::make_mut` refuses
every edit with words that say what to do (`drafting_def::UNREAD`). The
opening's warning names the drawing and tells an absent project (the
design opened outside its project) from files missing from or damaged in
the project; the file and the error go to standard error, the log.

What moves a design out of its store checks the same: a linked design's
copy into another project (`relinked_text`), Remove Project
(`single_file_text`, chosen by `refers_to_store`) and keeping a chat
outside the project read the drafting and write it into the single file,
or refuse in words when it cannot be read; a report package
(`Packer::drafting_data`) takes the chunk files the designs still name and
lists the missing ones. Tests:
`core/model-tests/files-designs/src/drafting_only_store_reported_5929_tests.rs`,
`core/vcs/src/tests/drafting_4734.rs`.

## Exact sweep sides along lines and arcs

Along a smooth path in no plane that runs straight somewhere, Sweep and
Pipe carry their frames along the path (`carried_mode` in
`geometry/src/spine.cpp`, mitcad#3489), handed to OCCT's pipe shell as an
auxiliary curve; the shell then approximates every side as a B-spline
surface, also along the path's lines and arcs, where its own special cases
(a translation along a line, a rotation about an arc's axis) build
cylinders and tori only for the other frame modes. After the build,
`exact_piece_sides` (`geometry/src/exact_pipe_sides.cpp`, mitcad#5958)
moves each profile edge by the frames carried to the start of each
straight or circular piece (`follow_frames`) and puts the side it swept
there on that edge's extrusion along the line or revolution about the
arc's axis, as a plane, cylinder, cone or torus where it is one
(`exact_surfaces` in `canonical.cpp`, which now also takes a side closed
round its profile's circle: its seam on the new surface's iso line, its
pcurves in the period from there). A side stays as built where it lies
farther than twice the sweep's tolerance from that surface, spans more
than one piece, or the body does not check valid with it; spline pieces
keep their B-splines. Surface Sweep puts its open sheets' sides on the
same surfaces (mitcad#5971,
[Exact Surface Sweep sides along lines and arcs](#exact-surface-sweep-sides-along-lines-and-arcs)).

The auxiliary curve is built a piece of the path at a time, each piece
starting where the one before ends: beside a line the parallel line,
beside an arc the circle the point beside it turns on about the arc's
axis, beside any other curve a cubic spline interpolated through the
carried frames with their own tangents at its ends. One spline fitted
through the frames along the whole path (C2) wavered where a line meets
an arc, where the path's curvature jumps, and turned the frames along the
line by about 1.5e-4 rad: a square profile's sides lay 4.6e-4 mm off
their planes. A side's edge that is straight within the tolerance is taken
as a line even where OCCT's conversion finds a circle a little nearer
(`analytic_edge`: a circle of radius 7.9e6 mm on an edge some tens of mm long put its ends
millions of mm from its vertices).

## The first inserted occurrence grounded

An interactive insert asks for its occurrence to be grounded as the base
when it is the first in an empty component (mitcad#5831,
`core/model-commands/src/document/first_ground.rs`): `insert_component`'s
`ground_first`, sent by the application's insert paths only, so scripts,
agents, mounts and New Component place as before and
`Assembly::place_numbered` stays neutral. The API takes a
`FirstPlacement` (the active component when it has no occurrences of its
own, and the undo depth) before the insert, and after a free placement
grounds the insert's own occurrence with `set_occurrence_grounded` and
merges that step into the insert's (`merge_undo_with`), so undo, redo
and the label stay one step. The grounding is ordinary state: saved as
`grounded`, nothing happens on load. Component from Web grounds its
download itself after Move/Copy has placed it (the answer's `first`,
`MainWindow::groundWebBase`), so the placement still folds into the
insert's step; the message is `MainWindow::showGroundedBase`. With the
preference Ground first component on, the insert's own edit has grounded
the root's first occurrence already (`DocState::ground_first_placed`):
`ground_first_placement` then only reports it, so the message is the same
(mitcad#6175), and Component from Web frees its download in the insert's
step before Move starts (`MainWindow::freeWebBase`).

## Exact Surface Sweep sides along lines and arcs

Surface Sweep's pipe shells (`pipe_of` in `geometry/src/surface_sweeps.cpp`)
use the carried and corrected Frenet modes as a solid sweep's do, and got
B-spline sides along a 3D path's lines and arcs the same way. Since
mitcad#5971 each pipe shell along a spine in no plane (not a plane's, not a
straight one) is named face by face (`FaceNamer`, the names not yet
numbered) and handed to `exact_piece_sides` with its chain as the one
profile loop, the section at the spine's start; the converted sheet's faces
carry their names into `SheetParts`, which numbers the pieces as before.
`exact_surfaces`' checks hold for an open sheet as they are: every changed
face and every face beside one checks valid, keeps its area and its
boundary (which covers the sheet's open edges); the volume check runs only
where the shape has a solid. The parallel orientation, the binormal mode
of a planar or helical path and a straight path are not touched.

With a rail, guide surfaces, a twist, a taper or an end scale
(mitcad#6975) `sweep_sheet` goes to `swept_walls` in
`geometry/src/path_sweep.cpp`, so that solid and surface sweeps share one
set of laws (`placed_copies`). A closed chain that bounds an area is swept
as a profile by the solid sweep and loses its caps (`open_faces`). An open
chain's copies are lofted without a solid (`open_walls`), run by run, and
the runs sewn; its taper offsets the chain in its plane (`offset_chain`),
to the side `leans_left` finds.

The copies' places (mitcad#8093): `run_ends` cuts the part where the path's
curvature jumps, between two curves or at a knot inside one (`bend_jumps`), and
`bend_stations` crowds the copies of a run that bends by the bend's curvature
and the profile's reach. A run along arcs of circles alone keeps even copies
(`turn_along_arcs`): they follow it at any reach, and more of them change the
solid of a sweep that folds in the bend, which designs hold. The number of
copies in a bend is one for which OCCT's smooth loft runs a cubic from copy to
copy (`lofted_cubically`; up to 8 steps along an arc are taken as they are): it
takes the first spline of
degree up to 8 with as many poles as there are sections, and one of a high
degree swings between them. A solid that folds in a bend is sewn from its runs'
walls and caps, as the union of runs that cross themselves can lose one. The
walls of an open chain are looked at for folds with the same copies
(`fold_in_bend`) and, as triangles between them, for walls that cross
(`WallTriangles`).

A taper alone of an open chain round the corners of the path (mitcad#7216)
goes run by run as the solid's (`cornered_part` gives both their runs, frames
and corners), but walls have no volume to fuse (`add_cornered_walls`). The
corner's section is run on along each tangent (`chain_mitre`), sewn to the
run, and the run's walls are split by the plane that halves the corner
(`trimmed`): the pieces joined to the walls' far end are past it and go. The
plane is split along the lines where the sections' planes meet it, so that
both sides' cut edges end at the same points. Outside the corner the two
cuts are one curve. Inside it they lie apart, as the walls have leaned less
before the corner and more after it, and `add_steps` fills the plane between
them with a planar face for each curve, named after it. All of it is sewn, and
a result that is not one valid shell is refused (`require_one_sheet`) in the
solid sweep's words.

## Designs saved by trial versions

A trial version (mitcad#5973, [updates.md](updates.md#trial-versions))
writes one more field at the top of a design file:
`"written_by": {"version": "0.95.0-simulation.20261221.1", "channel":
"simulation"}` (`core/model/src/file/origin.rs`). A release never writes
it, and drops it when it saves a design that a trial wrote.

- **The copy.** Before a trial saves over a design whose `written_by` is
  not of its own channel, or that has none, it writes the file as it was
  to `<name> (before trial).mitcad` beside it, never over a file that is
  there (then `(before trial 2)`). When the copy cannot be written, the
  design is not saved over. `Document::take_before_trial_copy` tells the
  save's caller, and the application's message band says it.
- **Reading.** A release that cannot read such a design (a newer format, a
  feature type or a field it does not know) answers `FileError::Trial`:
  the design was saved by a trial version and uses features this version
  does not know. Releases from before mitcad#5973 say what they say of any
  unknown field.

## Flow studies: kept results and ranges

What the propeller, wind turbine, fan, pump, external flow and aerodynamics studies share to change the
design and compare results (mitcad#6123) is one implementation:

- `core/model/src/simulation/kept.rs`: a `Snapshot` is a result as it is
  compared: the values of the design's parameters the study lists, its
  settings, and numbers and curves by name with units. A kind of study gives
  its numbers and curves by its `Compared`; a new number is one line there, and
  the API, the design file and a range follow. The settings are read off the
  study's own serialized values, so a new setting needs only its unit in
  `UNITS`. Kept results are saved with the study and shared by the undo steps
  through `Arc`; they are no part of the key a study's results are current by.
- `core/model/src/document/simulation_kept.rs`: the commands on the document:
  parameters listed and changed (the ordinary parameter edit), Keep Result,
  Use These Values.
- `core/model/src/document/simulation_range.rs`: a parameter's range. The job
  holds a copy of the document (`Document::fork`) and makes each step on a
  copy of its own, solved by the study's own solve job, one after another. The
  document, its undo history and the study's results are not touched; each
  finished step goes into the session's last range of the study at once. A step
  whose airflow key is that of the study's result in the session takes that
  result.
- `core/model-api/src/simulation_kept.rs`: the commands and queries, a
  comparison and a range in the same columns; `core/ffi/src/simulation_range.rs`
  gives the application a range prepared on the document's thread and run,
  asked for its progress and cancelled from others.

## Strength studies: load directions, load cases and the mesh before the solve

What a strength study works out from the design before it solves (mitcad#6149):

- `core/model/src/simulation/load_direction.rs`: a load's `direction` names
  geometry (its own flat faces, or an edge, an axis or a face) and the length
  of its force vector is the force's size.
  `core/model/src/document/simulation_directions.rs` resolves it at the end of
  `simulation_study_in_design`, which the key, the solve and the glyphs all
  read, so a design that turns the geometry makes the results out of date. An
  edit is refused only for the loads it changes; what is gone is the check's.
- `core/model/src/simulation/load_cases.rs`: an edit that changes the loads and
  not the cases renames and removes them in the cases (`follow`), in the same
  undo step.
- `core/fea/src/applied.rs`: the force and moment a case's loads apply, summed
  from the load vector the solve uses, beside the reactions.
- `core/model/src/document/simulation_mesh.rs`: a mesh made without a solve is
  kept for the session per study. Each body's mesh has a key of the body's
  version, its placement, the study's sizes on it and the areas its loads act
  on (mitcad#6151, meshed finer in the solve, here and in the estimate); the solve takes the
  bodies whose key still fits and meshes the others. The estimate counts the
  elements of the size field on copies of the bodies (`Kernel::detach_all`), so
  it runs on any thread; `core/fea/src/memory_estimate.rs` turns the count into
  the solver's memory.
- `core/ffi/src/simulation_mesh.rs` gives the application both as jobs prepared
  on the document's thread.

## The Symbol Library's three libraries

A symbol (mitcad#6225) is one stored form, `mitcad_drafting::symbols::Symbol`,
whatever it is made in or placed in. This Design's are part of the design
(`core/model-commands/src/document/symbols.rs`), so they are saved, undone and copied
with it; My Library's are files of the user library folder, one per symbol
(`core/model/src/symbol_library.rs`); MitCad's are compiled in and cannot be
changed. In a drawing a symbol becomes a block whose mark names its library,
id and version; in a sketch, a sketch block with the same mark. The mark is
what Update from Library follows, and nothing else reads the library of a
placed symbol: a design opens and draws without any library. The application
(`app/symbols/`) reaches all of it through the `symbol.*` commands and
queries.

## Links between components

A feature that reads geometry of another component keeps an
`OccurrenceLink` beside it (`core/model/src/links.rs`): the occurrence paths
from the root at which the geometry and the feature's own component are
seen. `core/model/src/features/feature_links.rs` (mitcad#6459) lists them
for every feature type in one match without a wildcard arm, so that a new
type says where it keeps its links before it compiles: `FeatureDef::links`
to read them, each with its kind and what it links, `links_mut` to rewrite
their paths and `link_places_mut` for what re-keys or removes them. The
dependencies (`joints.rs`), the design policy (`policy.rs`), the reference
checks, both ways of moving features, reparenting, Save Component as Design
and discarding history go through it; a copy also renames what the links
name (`document/copy.rs`). Replace Component has its own exhaustive list
(`document/replace_component/picks.rs`), since it finds the picks again on
other geometry. Paths that are no links, such as those of joints and of
patterns and mirrors of components, are in `joints.rs` and
`features/component_pattern.rs`; a copy maps the latter in
`document/copy/patterns.rs`. Make Unique changes an occurrence that
features outside it refer into: `document/copy/unique.rs` (mitcad#6485)
finds those (links, joints, patterns and mirrors of components, and what
refers to the copies these made) and rewrites them with the same code as a
copied feature, `CopyReferences`, told which occurrences place a copy now.
Names tell nothing of the placement a face came through, so
`document/copy/brought.rs` (mitcad#6502) notes it feature by feature for
the bodies and names that carry them, and later features and the bodies'
looks are renamed by that. The component that the occurrence placed before
is `document/copy/elsewhere.rs`: its features' paths from the root lead
through another of its placements from then on. What is kept beside
the timeline (analyses, annotations, comments, decals, selection sets, print
plates, point clouds, contact sets, Isolate, explode views, drawings)
follows the copy in `document/copy/beside.rs` (mitcad#6505): a new store
that names an occurrence, a body, a face or an edge is added
there, and to `document/follow_paths.rs` for the moves and renames. What the
analyses name is in one match, `document/analysis_references.rs`
(mitcad#6512), which Make Unique, the renames and Move Features into a
Component (mitcad#6520) share: a new analysis says
there what it names. One that takes more than geometry from its
component's axes (where a section through a round face starts its turn, the
sense of an axis) is held in place by `document/held_analyses.rs` when the
destination is placed otherwise. Simulation studies are walked in
`document/follow_studies.rs`, the same for copies, moves and renames: its
`Following` takes the study and the parts of it that name the model apart
without `..`, so a new field does not compile until it is said there whether
it names a body, a face or an occurrence (mitcad#7701). A store that keeps
geometry with the occurrence it was picked at (image references, the
direction of gravity, the CAM's setups, operations and nests; mitcad#6507)
lists it as a `PlacedReference` (`placed_references.rs`,
`cam/references.rs`), which both follow. Mass overrides, View › Show per
occurrence and the values joints have in flexible occurrences, in motion
studies and in Assembly Positions have code of their own in
`document/copy/beside.rs`, `document/copy/beside/joints.rs` and
`document/follow_placed.rs`. All of them follow renames of bodies, faces and
paths too (`Follow::Renamed`, mitcad#6508). Replace with a Link and Discard
History with Flatten also take in the occurrences placed in the component:
a renamed path would then be the component's, so `document/taken_in.rs`
first rewrites what depends on the occurrence itself (coordinates, origin
planes, a choice for all of its bodies, geometry of features that go, the
light bulbs under a closed Bodies folder, and since mitcad#6653 an explode
step of some of its parts, which moves single placed bodies from then on, and
a study load's area, which keeps the outline of its sketch), and
`document/taken_in/picks.rs`
fixes images, gravity's source and the CAM's work zeros and axes on sketches
and construction geometry where they were (mitcad#6669), and the single
points of the CAM's operations (mitcad#6681), which keep the bodies their part
gave (`copies_of`) for the copies on a nest's sheet. Unselectable items and the shown
origins of occurrences (mitcad#6520) follow all of these in
`document/selectable.rs` and `document/occurrence_origins.rs`. The places
where sketches were made (`document/sketch_places.rs`) follow Make Unique and
the moves, and annotations follow Move Features into a Component as the
analyses do, with what they keep in their component's coordinates rewritten
in `document/follow_placed.rs` (mitcad#6523). A
store of such a kind is added
there as well.

## Drop studies

A fall or a knock (mitcad#6432) is a study like the others, with the same
bodies, materials, mesh, contacts, results key and results file:

- `core/fea/src/impact/`: the solver, explicit in time, on the study's
  quadratic mesh cut into linear tetrahedra. Sums run over blocks of a fixed
  size, so the number of threads changes no digit. `estimate.rs` finds the time
  to solve and tells the steps and seconds; `results.rs` is what the results
  file keeps (`StoredResults::impact`): the moments as they moved, the curves,
  each body's highest values and the energies.
- `core/model/src/simulation/drop.rs`: the study's `drop` in the file, its
  checks and notes in words, each body's law from its material (put into the
  study before it is keyed, so that a changed curve makes the results out of
  date), the way down from what hits first, and the ball's place, where the
  mesh is made finer.
- `core/model-api/src/simulation_drop.rs`: the answers and the report. The two
  load cases, `Highest stress` and `End`, are ordinary ones, so the field, the
  probes and the VTK file read them as every study's; a chosen moment is made
  into a load case of its own when it is asked for.

- `app/simulate/MainWindowSimulateDrop.cpp`: the Drop Test tab's commands, the
  picture of a moment and the solve's time told; `DropResults.cpp` has the
  words, the tables and the charts, and `DropPlayerDock.cpp` the player under
  the view, which asks for a picture for each moment and keeps those drawn
  ([the notes](../app/command-notes/drop.md)).

## Loudspeaker studies

A box with its drivers (mitcad#7998) is a study of the design's own bodies.
What it takes from the design is found each time, not typed: the air from the
bodies, the drivers from their components' driver data, the walls' mass,
stiffness and loss factor from the materials.

- `core/model/src/driver_data.rs`: driver data of a component, kept in the
  design file and carried by links, copies and libraries as flow data are
  (the format: [libraries.md](libraries.md), "Driver data").
- `core/model/src/simulation/loudspeaker.rs`: the study's `loudspeaker` in the
  file, with its checks. `loudspeaker_box.rs` and `loudspeaker_air.rs` find
  chambers, ports, leaks and what is on each side of a driver;
  `loudspeaker_response.rs` is Box Response, worked out at once.
- `loudspeaker_mesh.rs`, `loudspeaker_walls.rs`, `loudspeaker_inside.rs` and
  `loudspeaker_outside.rs`: the longer solves, Air and Walls and Radiation.
  `document/simulation_loudspeaker_solve.rs` runs them as one job on copies of
  the bodies. Each part has a key and a results file of its own, and the
  radiation keeps every frequency it has solved, so that a stopped solve goes
  on where it was.
- `loudspeaker_results.rs`: the kept results through the study's crossover.
  Every cone, port and panel is solved by itself, so that a changed filter
  needs no new solve.
- `core/model-api/src/simulation_loudspeaker.rs`: the queries, the commands and
  the report
  ([reference/simulation.md](../core/model-api/src/reference/simulation.md)).
- `app/simulate/MainWindowSimulateLoudspeaker*.cpp`: the Loudspeaker tab's
  panels ([the notes](../app/command-notes/simulate-loudspeaker.md)).

They are an unfinished feature, shown only by `mitcad --experimental`
([experimental.md](experimental.md)).

## The Notebook

Pages of Markdown in the design with to-dos, links and pins (mitcad#8137;
[reference](../core/model-api/src/reference/app-and-agents.md#notebook),
[the application's notes](../app/command-notes/notebook.md)).

- `core/model/src/notebook.rs` and `notebook/`: what a page is, without a
  document: its to-dos' lines, its blocks for display, its sections, its
  links' words, a folder of Markdown read and written. The only reader of a
  page's Markdown: the application and the drawings ask it.
- `core/model/src/document/notebook.rs`: the commands on the document. A
  to-do is one record in two places, a comment (`document/comments.rs`) and a
  line of a page tied by the marker `^C12`. Every change of either goes through
  one function that brings the other along in the same undo step, so that no
  caller has to. A comment without a line gets one on the To-dos page.
- A link keeps its target beside the text (`Page::links`), a target of the
  comments' form or a component, a page and so on. A rename of an item rewrites
  the words from the target; a name is looked up only when a link is new, and
  one that fits several items stays unresolved. Which links of an edited text
  are those it had is told by lines and words that stayed
  (`notebook/ties.rs`), never by the name's order: of all best ways to lay the
  two texts side by side, those that disagree leave a link without a target.
- Pins and Named Places are found as a comment's target is, after each
  command at the timeline marker, with the last place kept when it is gone.
- `core/model-api/src/notebook.rs` is the JSON of it,
  `core/model-drawing/src/notebook_page.rs` the layout of a page on a sheet.
- `core/mcp/src/agent_content.rs` cuts a page into pieces and gives an
  assistant the approved ones. A piece is known by the digest of its content, so
  a new line leaves the others approved. Every way out (queries, drawings,
  exports, pictures, the chat's message) is guarded there or by the window's
  private widgets, never by the model, which does not know who asks.
- `app/notebook/`: the page's panel, the list of links and the assistant's Plan
  and Run; `app/browser/BrowserNotebook.*` the rows of the Browser.

## The bridges' crates

The model and its JSON api are generic over the kernel, so the machine code
of the application's model is made where `Document<OcctKernel>` is used.
That is shared out over crates (mitcad#6633, W-156), so that no single
compile holds the whole model and each fits a cluster node:

| Crate | What belongs in it |
| --- | --- |
| `mitcad-ffi-kernel` (`core/ffi-kernel`) | `OcctKernel` and a CXX bridge per kernel family (`src/kernel/<family>.rs`), the bridges of the `.f3d` bodies (`brep_import.rs`) and of the process's memory (`memory.rs`), what the memory guards read of it (`guard_reading.rs`), the progress of a body's build. Nothing that knows the JSON api or a `Document`. |
| `mitcad-ffi-engine` (`core/ffi-parts/engine`) | The recompute with every feature's evaluation, what follows an edit, the list of threads; designs read from their files. |
| `mitcad-ffi-part-queries`, `mitcad-ffi-part-model` (`core/ffi-parts/queries`, `model`) | The queries, and the commands, of the design itself and of everything without a part of its own; reports and analyses, previews and scripts. |
| `mitcad-ffi-part-assembly`, `-cam`, `-drawing`, `-simulation` (`core/ffi-parts/<subject>`) | A subject's queries and commands together, since they share most of their code: assemblies with the BUILD tab; CAM; drawings with the 2D drafting, cut sheets, symbols and the Notebook; simulation studies with wings, propellers and fans. |
| `mitcad-ffi-parts` (`core/ffi-parts`) | The parts put together: it keeps their tables. No generic code. |
| `mitcad-ffi-queries` (`core/ffi-queries`), `mitcad-ffi-commands` (`core/ffi-commands`) | The plain functions by which the crates above read a document (queries, reports, analyses, the preparation of clips, solves and meshes) and change one (commands, previews, scripts, exports, designs read from their files). They name the parts' functions and compile next to nothing. |
| `mitcad-ffi-imports` (`core/ffi-imports`) | Each format's import into a document (`import_ipt`, `import_ipt_command`, …), its test files and its report's text, the memory guard of the imports that stop as a whole. Its `Document` wraps the model's and has the imports as methods. |
| `mitcad-ffi-bridges` (`core/ffi`) | What C++ calls: the CXX surface (`lib.rs`), jobs, the commands' memory guard, the MCP tools, projects, libraries, the cloud. Its `Document` wraps the imports'. |

The engine and the parts stand side by side: none depends on another, and
they compile at the same time. What one needs of another it calls through a
table of function pointers (`core/model-base/src/instances.rs`):

- `ModelTable` (`core/model/src/model_table.rs`): the recompute, a feature's
  evaluation, what follows an edit, the list of threads.
- `QueryTable` and `CommandTable` (`core/model-api/src/parts.rs`): the entries
  of the api and each subject's queries and families of commands. A command
  run or a query asked inside another goes through them.

`Kernel::Instances` says where a kernel's tables come from. The mock kernel's
is `Here`: the functions are compiled where they are used. `OcctKernel`'s is
`Elsewhere`: the tables that `mitcad-ffi-parts` keeps. The type decides, so a
crate that calls a document of `OcctKernel` compiles none of what is behind a
table. The kernel has the tables kept when one is first asked for, through
the function `mitcad_ffi_keep_instances`, which `mitcad-ffi-parts` defines: a
program without the parts does not link.

Times on a cluster node, development profile, 31 December 2026: five builds
that each compiled every crate from `mitcad-model-base` up, read from the times
of Cargo's files. From the metadata of `mitcad-model-api` to the static library
they took between 45 and 496 s:

| Build | Whole | Until the library's own crate (`mitcad-ffi`) started | That crate | Latest metadata of the parts, from their start |
| --- | --- | --- | --- | --- |
| 1 | 45 s | 17 s | 28 s | drawing 7 s |
| 2 | 322 s | 292 s | 30 s | assembly 226 s, model 59 s |
| 3 | 454 s | 402 s | 52 s | model 275 s, queries 149 s |
| 4 | 88 s | 56 s | 32 s | model 11 s |
| 5 | 496 s | 437 s | 59 s | queries 341 s, model 253 s |

| Crate | From its start to its rlib, build 1 | Builds 2 to 5 |
| --- | --- | --- |
| `mitcad-ffi-engine` | 6 s | 20 to 76 s |
| `mitcad-ffi-part-queries` | 11 s | 40 to 401 s |
| `mitcad-ffi-part-model` | 11 s | 56 to 364 s |
| `mitcad-ffi-part-assembly` | 10 s | 48 to 264 s |
| `mitcad-ffi-part-cam` | 8 s | 25 to 59 s |
| `mitcad-ffi-part-drawing` | 13 s | 33 to 65 s |
| `mitcad-ffi-part-simulation` | 7 s | 15 to 52 s |

Two things are in the difference, and the files' times do not tell how much
each of them is:

- Probably waits at the compile gate, where a rustc waits for its memory before
  it starts. In builds 2, 3 and 5 one or two parts had their metadata minutes
  late, while the parts beside them needed 3 to 13 s, and `mitcad-ffi-commands`
  and `mitcad-ffi-queries`, which compile next to nothing, took 37 to 88 s
  (about 1 s in build 1). The files show the delay, not its cause.
- Slower compiles. From its metadata to its rlib, where no such wait can be, a
  crate of the table took 3 to 6 s in build 1 and 11 to 102 s in the others.

Before the split, W-156 gives 189 to 357 s, without the way it was measured.
The last build of the old crates in the folder of build 1 took 412 s from the
start of `mitcad-ffi-queries` (208 s to its rlib, `mitcad-ffi-commands` 254 s),
on a slow machine too: `mitcad-ffi-imports` took 141 s there, and 8 s in build 1
and 25 to 33 s in the others for an rlib of nearly the same size.

So these times show no sure gain: one build of the five is inside the range from
before and two are above it, and 45 s is what the quickest took, not what to
expect. What the split surely gives is the memory below. A comparison of the
times needs old and new crates built under the same load, with the gate's
waits recorded apart.

Memory of each crate's rustc in the optimised build, from the records of the
compile gate of 30 and 31 December 2026 (24 compiles of the engine, 29 of each
part): the highest peak, and what the gate booked for the newest compile.

| Crate | Peak, MiB | Booked, MiB |
| --- | --- | --- |
| `mitcad-ffi-engine` | 4667 | 5377 |
| `mitcad-ffi-part-queries` | 6432 | 7271 |
| `mitcad-ffi-part-model` | 6713 | 7619 |
| `mitcad-ffi-part-assembly` | 6454 | 7321 |
| `mitcad-ffi-part-cam` | 3744 | 4365 |
| `mitcad-ffi-part-drawing` | 5605 | 6383 |
| `mitcad-ffi-part-simulation` | 2745 | 3233 |

Before the split, W-156 gives peaks of 9.5 to 10.8 GB for `mitcad-ffi-queries`
and 7.7 to 9.7 GB for `mitcad-ffi-commands`. The limit is a booking of 10,240
MiB; every crate is under it. The aim was a peak of at most about 6 GB: the
model's part (6.6 GiB), the assembly's and the queries' (6.3 GiB each) are a
little over it. When one of the three grows, it is the next to be cut, as a
new subject in `core/model-api/src/parts/` with a crate of its own.

Rules that keep it so:

- The bridges and the imports call the functions of `mitcad-ffi-queries` and
  `mitcad-ffi-commands`, not the api's other traits and generic functions
  (`AnalysisApi`, `ScriptApi`, `export_pack_items` and the rest): such a call
  there compiles them a second time in an optimised build, where the
  compiler does not share generic code between crates.
- A new query or family of commands goes to the subject whose code it calls
  (`core/model-api/src/parts/<subject>.rs`): what a part calls of another
  subject's code without a table is compiled in both.
- A function of the model generic over the kernel alone, that several parts
  reach and that brings much code with it, belongs in `ModelTable`. One that
  takes a closure is compiled for each of its closures: keep it short and
  give the rest to a function without one, as `Document::apply_inner` does.
- A query runs no command. A query that needs what a command computes calls
  the function under the command (the drawing book's sheets call the
  export's own, the parameter range the one that sets a parameter on a
  copy); otherwise the test crate that holds the queries for the mock kernel
  (`core/model-tests/support-queries`) compiles every command too. The light
  check `query-commands` (`tools/light-checks/query-commands.py`) names a
  query from which a command can be reached.
- A new kernel family goes into `core/ffi-kernel/src/kernel/` and the second
  list of `core/CMakeLists.txt`. The C++ side includes its generated header
  as `mitcad_bridge/kernel/<family>.h`, whichever crate the bridge is in.
