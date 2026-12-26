<!-- SPDX-License-Identifier: MIT -->
# Completeness check: the import-export topic

The rewrite of `core/model-api/src/reference/import-export.md` into one
entry per name and current behaviour only. For every old section of the
topic (its old heading and its lines in the file as the move left it), each
fact and where it is in the new text, or why it was dropped. The decisions
on contradictions, settled by the code, are at the end.

## Part A1

#### ## Import and export (45-46)

- the heading itself → «## Import and export» (with a new own intro text)

#### ### Files (47-118)

- table rows `import_file`, `export`, `export_sketch` (all fields and results) → «Files» table
- `import_file` `.serp` path, `repeated_parts` field and result → «Files» table (from the code, see decisions)
- `export` row: `occurrences` "mitcad#4107", `printed` "mitcad#1052", `filament_changes` "mitcad#1596" → dropped: ticket number (the facts stay in «Files» table)
- link targets of the rows (old anchors with ticket numbers into this file) → new anchors (`#step-assemblies-as-components`, `#imports-into-a-component-of-their-own`, `#export-of-the-visible-bodies`, `#dxf-exports` for DXF units, construction geometry and points)
- import_file adds one base feature: body per STEP part/solid, IGES solid, BRep compound member, OBJ object; one mesh body for STL → «Files»
- STEP assembly as components unless `"structure": "base"` → «Files»
- wrap into a component named after the file into a design with content unless `"wrap": false` → «Files» (formats per decisions)
- bodies keep names and colours, body colour as appearance; faces coloured otherwise get face appearances → «Files» (link «Colours of STEP and IGES files»)
- `source` the file name; one undo step `Import bracket.step` → «Files»
- empty bodies left out with warning `body 1 (Screw) is empty: left out`, counted from 0; only empty bodies refused `… has only empty bodies (n): nothing to import` → «Files»
- shape API and importers' fallbacks "still" refuse an empty body (counted by index) → «Files»; "still" dropped: history
- stopping an import (mitcad#2032): monitor; parse not stoppable, transfer stoppable; `the computation was canceled`; memory guard message; nothing of the file in the design → «Files» (ticket dropped)
- STEP names in a code page (mitcad#1002): escapes and raw UTF-8 read as is; non-UTF-8 decoded with one page for the file, chosen as the 5274 section says; undecodable name stays as read → «STEP names in a code page» (ticket dropped; pointer in «Files»)
- log line `STEP names: GBK (12 of 40 names not ASCII)`, counts non-empty texts (names, ids, descriptions); `2 in UTF-8`, `1 not decoded, kept as read` after a semicolon; example → «The log line of STEP names» (comma form per decisions)
- Shift-JIS bytes that also make GBK characters read as GBK unless another name rules it out → «Choosing the code page of a file» step 2 (Japanese language added, decisions)
- Test `geometry.io` (`test_step_name_code_pages`) → «STEP names in a code page» Tests (as `geometry.io.step`, decisions)
- export writes display names and colours: 3MF `colors` else imported colours; STEP, IGES, OBJ `colors` else the view's look (link solid-features.md); USDZ appearances; STEP/IGES face appearances as face colours → «Files»
- mesh bodies only to STL, OBJ, BRep, 3MF, USDZ; changes nothing (no undo step, `recomputed` 0) → «Files»
- export_sketch: sketch coordinates, design unit (`$INSUNITS`; `units` another), each curve segment once; periodic splines not written; construction only with `construction`; points unless false; texts and QR codes as outlines (link) → «Files»

#### ### STEP assemblies as components (mitcad#1274) (193-265)

- heading ticket number → dropped: ticket number
- STEP with two placed parts or more comes in as components unless `"structure": "base"`; code paths `assembly_import.rs`, `read_step_structured`, `read_file_structure` → «STEP assemblies as components»
- each distinct part one component named after the product, bodies once in its own coordinates as one base feature (`source` file name); body per solid; instance = occurrence with placement; sub-assembly a component made once; top assembly is the design, instances into active component; several top shapes each placed once → «STEP assemblies as components»
- repeated parts share B-rep: `bodies` once, `instances` each copy, design file once, view meshes once → «STEP assemblies as components»
- colours of parts, solids, instances (instance first; same colour for all instances; else first an instance gives) → «STEP assemblies as components»
- mirror/scale instance gets its own component at the identity → «STEP assemblies as components»
- warnings `Pin: body 1 is empty: left out`, `Label is empty: left out`; only empty parts refused; self-placing assembly left out with warning → «STEP assemblies as components»
- one undo step `Import machine.step`; failure undoes → «STEP assemblies as components»
- result fields `uid`, `name`, `bodies`, `structure`, `components` (`uid`, `name`, `occurrences`, `feature`, `bodies`), `occurrences`, `warnings`; no structure / `base` give one base feature's result without `structure` → «STEP assemblies as components»
- IGES, BRep, STL, OBJ one base feature whatever `structure` → «STEP assemblies as components»
- moving what an import made (mitcad#1647): move of wrapper or occurrence moves it alone, also in a BUILD frame; move in a twice-placed component moves every placement; twice imported files independent; Test `core.model.build-frames` (`move_imported_tests`) → «STEP assemblies as components» (ticket dropped)
- `file_structure` query: `assembly` for two assembly usages or more, read as text; other files false; `wrap`; `content` (feature, sketch, component; empty Component1 none); Where to Import for `.ipt`, `.iam`, `.f3d`, `.FCStd` or several files (mitcad#1894 dropped: ticket number); unreadable file an error → «STEP assemblies as components» (STEP only, decisions)
- Tests `geometry.io` (`test_step_assembly_structure`), `core.exchange` (`test_step_assembly_import` details), `import_file_keeps_a_step_assembly_as_components` → «STEP assemblies as components» Tests (as `geometry.io.step`)

#### ### Imports into a component of their own (mitcad#1629) (267-304)

- heading ticket number → dropped: ticket number
- why (many parts mix with the design); JSON example `import_file` bracket.step → «Imports into a component of their own»
- wrap true: component named after the file without directories and extension, suffix `bracket (1)`, one occurrence at the identity in the active component, base feature or top instances inside; components "made as before" → «Imports into a component of their own» ("as before" rewritten as "as without the wrapping")
- one undo step `Import bracket.step`; failed import leaves nothing; unreadable file makes no component → «Imports into a component of their own»
- default true for STEP, IGES, BRep into a design with content (feature, sketch, component); empty design / new design with empty Component1 takes the file as it is; STL and OBJ "keep coming in" as mesh bodies of the active component; `"wrap": false` "as before"; `"wrap": true` wraps any file → «Imports into a component of their own» (formats per decisions; history wording dropped)
- result `component`: `uid`, `name`, `occurrence` → «Imports into a component of their own»
- `file_structure` answers `wrap` for Where to Import (`app/COMMANDS.md`) → «Imports into a component of their own»
- Tests `import_file_wraps_a_file_in_a_component_named_after_it`, `a_new_design_with_its_empty_component1_takes_a_gltf_file_as_it_is`, `core.exchange` (`test_step_assembly_import`) → «Imports into a component of their own»

#### ### Design files of other formats as components (mitcad#1894) (306-335)

- heading ticket number → dropped: ticket number
- `.ipt`, `.iam`, `.f3d`/`.f3z`, FreeCAD imported with history into a design of its own (`import_ipt`, `import_f3d`, `import_fcstd`); Where to Import makes it a component through existing commands → «Design files of other formats as components»
- `insert_component` `"link": false` of a temporary file named after the file (copy with history, parameters, materials, components; `.iam` as subassembly); project with versions `"link": true` and `base`, `.mitcad` next to the design; `transform` where dropped → «Design files of other formats as components»
- several files moved along X with `set_occurrence_transform`, boxes (`instances` `bbox`) 10 mm apart → «Design files of other formats as components»
- `merge_undo` one step `Import part.ipt` / `Import 3 files`; one undo removes all → «Design files of other formats as components»
- Test `cli.import_into_design` (`tools/cli/tests/import_into_design.json`, what it checks) → «Design files of other formats as components»

#### ### DXF into sketches (710-744)

- table rows `sketch.import_dxf`, `dxf_info` query → «DXF into sketches» table
- entities read (lines, arcs, circles, ellipses, elliptical arcs, splines with knots/weights or fit points, points, text; `mitcad-dxf`, polylines split, blocks expanded), in mm → «DXF into sketches»
- ends and centres within 1e-6 mm one point; nothing constrained → «DXF into sketches»
- loose ends within 1e-4 mm, each the other's nearest, one point (mitcad#4514 dropped: ticket number; the 1e-5 mm open corner example kept); line end moves; farther ends, ends beside joints, ends of one curve stay apart → «DXF into sketches»
- splines in the kernel's form, inner knot repeated more than degree: one or two splines (link mitcad#4682) → «Splines in the form the geometry kernel builds»
- `warnings`; a non-curve entity leaves the rest; nothing a sketch can hold refused → «DXF into sketches»
- block references expanded, never per cell (mitcad#926 dropped: ticket number); 100 000 cells `MAX_ARRAY_CELLS` first whole rows; million entities `READ_BUDGET`, counted per reference as `.dwg`; warnings; `dxf_info` reads the same → «Block references in DXF files»

#### ### SVG into sketches (746-798)

- table rows `sketch.import_svg`, `svg_info` query → «SVG into sketches» table
- elements read, attributes, style sheets warned, images/foreign objects left out; `sketch/svg.rs` (mitcad#473 dropped: ticket number) → «SVG into sketches»
- DOCTYPE (mitcad#1721 dropped: ticket number): SVG 1.1, internal subset, nothing fetched, external entity refused as not valid XML, 16 MiB / depth 10 refused, message; not valid XML refused, parser text as detail → «SVG into sketches» (messages quoted in full from `core/sketch/src/svg.rs:821-823`)
- geometry exactly (lines, Bézier as degree 2/3 splines, arcs/circles or elliptical where non-uniform), ends within 1e-6 mm → «SVG into sketches»
- units (viewBox with width/height, mm/cm/in/pt/pc/px 96 per inch, plain number mm, uniform unless `none`), `scale`, y flipped, lower left to `at` → «SVG into sketches»
- `filled` by `fill-rule` (`nonzero` default, `evenodd`), bands with `stroke_outline` → «SVG into sketches»
- `stroke_outline` bands (offset half width, round corners, square ends), stroke-only path loses middle line, failed band warned → «SVG into sketches»
- nothing a sketch can hold refused → «SVG into sketches»

#### ### Point files into sketches (800-850)

- table rows `sketch.import_points`, `points_info` query → «Point files into sketches» table
- `point_file.rs`, `point_fit.rs` (mitcad#2232 dropped: ticket number) → «Point files into sketches»
- point lines (two numbers, separators, decimal point forms), skipped lines, first as name, later counted in warning, third value warned, repeated point once, fewer than two refused → «Point files into sketches»
- airfoil Selig and Lednicer layouts, counts line, split by counts, Selig order, repeated leading edge dropped → «Point files into sketches»
- spline: up to 30 through (`fitted_spline`); more least squares fit, knot insertion "until" within `tolerance` (rewritten "as long as"), max 60 control points with warning, closed fit tangent; rationale for fitting → «Point files into sketches»
- airfoil one open spline, chord along +X, `chord` long, turned by `angle` about pivot, sharp vs blunt trailing edge, closing line, leading edge point → «Point files into sketches»
- `as: points`; MCP takes `text` only → «Point files into sketches»

#### ### Base features from shapes (852-883)

- Rust `add_base_feature(BaseInput …)`, `add_base_features(label, …)` one undo step, `face_colors`, kernel shapes stored as B-rep → «Base features from shapes»
- C++ `add_base_feature(const ShapeList&, json)` fields, by shape index → «Base features from shapes»
- `import_f3d(path, json)`: bodies without history, `history`, `owners`, `text` options; mesh bodies one base feature each with material and appearance (mitcad#1376 dropped: ticket number); `meshes` report fields; `mesh_gaps`; one undo step → «Base features from shapes» (link to «.f3d import with the timeline» added)
- `mitcad::bridge::f3d_bodies` (`core/cpp/bridge/exchange.hpp`) → «Base features from shapes»

#### ### Faces coloured on their own in STEP and IGES files (mitcad#2313) (2896-2937)

- heading ticket number → dropped: ticket number
- faces coloured otherwise than the body come in as face appearances, go out as face colours; XCAF formats STEP and IGES; STL/OBJ body colour only → «Colours of STEP and IGES files»
- import: body's colour "as before" (part's/instance's, else most faces') → «Body and face colours on import» ("as before" dropped: history)
- per body faces with differing colour by index (`ImportBody::face_colors`), IGES sewing keeps colours, body sewn from faces takes the majority colour → «Body and face colours on import»
- face naming `<feature>:import(<first_face + i>)`; appearance `Imported color <r> <g> <b>` made once, reused; one `set_face_appearance` per body and colour; face of the body's colour none; one undo step → «Body and face colours on import»
- warnings `Block: 1 faces of their own color not found …`, face appearance not set → «Body and face colours on import»
- export to STEP/IGES and component tree: face colours by kernel face order (`ExportBody::face_colors`) as surface colours; 3MF on triangles (mitcad#2385 link → «3MF»); others leave them out → «Face colours on export»
- Tests `files::face_colors_2313_tests` (what it checks; "a file without face colours as before" rewritten as "without face appearances") and `geometry.io` `test_face_colors` → «Face colours on export» Tests (as `geometry.io.face_colors`, decisions)

#### ### Bodies coloured in STEP and IGES files as their appearances (mitcad#2423) (2939-2985)

- heading ticket number → dropped: ticket number
- body colour "showed in nothing before. An import now gives" → dropped: history; rule kept: each coloured body gets the `Imported color …` appearance → «Body and face colours on import»
- one appearance per colour for bodies and faces, reused; made before the base features, set in the adding change, one undo step, `recomputed` counts the import's features ("not a later change that evaluates none" → dropped: fixed bug without a current rule beyond the count) → «Body and face colours on import»
- body without colour keeps its material's look → «Body and face colours on import»
- only imports do this; `add_base_feature` with `"color"` keeps the colour "as before" → «Body and face colours on import» and «Base features from shapes» ("as before" dropped)
- both STEP ways (base, components), IGES/BRep/STL/OBJ, wrapped or not; 3MF and glTF give appearances of their own "as before" → «Body and face colours on import» and section intro ("as before" dropped)
- `bodies` query `appearance`, `face_appearances`; base feature keeps colour, exports write it "as before" → «Body and face colours on import»
- warning `Board: its color: …` → «Body and face colours on import»
- circuit board example, warnings `<part>: body 0 is empty: left out`, `<part> is empty: left out`, `body <i> (<part>) is empty: left out` → «Colours of STEP and IGES files» (after the import list)
- Tests `files::body_colors_2423_tests` ("the reported colouring pattern" → "a circuit board's colouring"), `files::face_colors_2313_tests` (body colour beside faces'), `core.exchange` `test_base_features_from_shapes` → «Colours of STEP and IGES files» Tests

#### ## Insert DXF: splines the geometry kernel builds (mitcad#4682) (3031-3086)

- heading ticket number → dropped: ticket number
- applies to `sketch.import_dxf`, Insert DXF in sketch mode, Open of a `.dxf` → «DXF into sketches»
- the kernel takes inner knots ≤ degree, end knots ≤ degree + 1; drawings may hold Bézier chains / extra end knot → «Splines in the form the geometry kernel builds»
- the story: the sketch's solve took them, curves only through comb and control polygons, drawing gone after Finish Sketch → dropped: fixed bug without a current rule (rule kept: curves are there after Finish Sketch and when edited again)
- "now comes as the same curve in the kernel's form" (`dxf_spline.rs`, `kernel_pieces`) and the four rules (knots within a billionth, extra end knots, inner knot merge or split, degenerate piece left out) → «Splines in the form the geometry kernel builds»
- non-curve entities left out with reasons (`entity 3 (layer 0): …` messages), rest inserted → «Splines in the form the geometry kernel builds»
- two entities "the sketch refused the whole drawing for are taken too": fit point spline with repeated fit point (once), elliptical arc whose ends meet (ellipse; sliver `an elliptical arc too short to keep`) → «Splines in the form the geometry kernel builds» (history wording dropped)
- lines etc. the kernel takes as drawn → «Splines in the form the geometry kernel builds» ("Splines the kernel takes are kept as drawn")
- joining of ends (1e-6, 1e-4 mm, mitcad#4514), units, layers, placement "as before" → dropped: duplicate of «DXF into sketches» fact (joining) and history ("as before")
- Insert SVG makes each Bézier piece a spline of its own "and is unchanged" → «SVG into sketches» (geometry bullet; "unchanged" dropped: history)
- Tests `dxf_spline_4682_tests.rs`, `sketch_dxf_finish_4682_tests.rs` ("the reported steps" shortened) → «DXF into sketches» Tests

#### ## STEP names in Central European and other single-byte code pages (mitcad#5274) (3152-3202)

- heading ticket number; link "[STEP names in a code page](#files), mitcad#1002" → dropped: ticket number (subject merged)
- the nine code pages, one for the whole file → «STEP names in a code page»
- choice steps 1-4 (language page with its language list, app locale or `LC_ALL`/`LC_CTYPE`/`LANG`; GBK/Shift-JIS with the between-letters rules and `Zsámoly` example; single-byte points with examples; tie rule `Tõr`/`Tőr`; most names) → «Choosing the code page of a file»
- "Chinese and Japanese names decode as before" → «Choosing the code page of a file» ("as before" dropped)
- log line `STEP names: CP1250 (3 of 4 names not ASCII)` names the page → «The log line of STEP names»
- ASCII, UTF-8, escapes (`\X2\…\X0\`, `\S\`) "read exactly as before", as do geometry, colours, structure → «STEP names in a code page» (rule kept: read as written; only names change)
- Cyrillic/Greek file read as GBK unless the language names its page → «Choosing the code page of a file» step 2
- source encoding not chosen by hand → «STEP names in a code page»
- Code `recode_step_names`, `set_step_name_language`, `app/main.cpp`; Tests `geometry.io.step` (`test_step_name_recoding`, `test_step_name_central_european`) → «The log line of STEP names» (Code/Tests paragraph closing «STEP names in a code page»)

#### ## Mesh and CAD files over MCP (mitcad#4405) (4157-4183)

- heading ticket number → dropped: ticket number
- `import_file` a file command refused by `model_command`; `model_import` instead (`docs/mcp.md` section); file in the workspace or a folder for designs → «Imports over MCP»
- `data` base64 at most 4 MiB with `filename`; private file written, imported, removed; `source` and undo step `Import ramp.stl` → «Imports over MCP»
- `name`, `unit_mm`, `wrap` passed on; formats `import_file`'s, no history imports; answer holds `import_file`'s result; live one undo step labelled (agent) → «Imports over MCP»
- `model_command` refuses `{"cmd": "import_file", ...}` with a pointer to `model_import` → «Imports over MCP»
- Code and Tests lines → «Imports over MCP»

## Part A2

#### Construction geometry in a sketch's DXF (mitcad#1445) (old 119-137)

- heading ticket number: dropped: ticket number
- `export_sketch` writes the curves to cut on layer `0` → «Construction geometry in a sketch's DXF»
- construction curves and center lines (`centerline`) left out unless `"construction": true`, then on layer `construction` → «Construction geometry in a sketch's DXF»
- axis lines never written; result's `construction` → «Construction geometry in a sketch's DXF»
- JSON example `export_sketch` with `construction` → «Construction geometry in a sketch's DXF»
- Export dialog's Include construction geometry (off, `export/dxfConstruction`), CLI `export-sketch --construction`, MCP `model_export`'s `construction` with `sketch` → «Construction geometry in a sketch's DXF»
- sketch context-menu Export DXF opens the Export dialog on that sketch with the same check → «Construction geometry in a sketch's DXF»; "(mitcad#1963)" dropped: ticket number

#### Points in a sketch's DXF (mitcad#1963) (old 138-159)

- heading ticket number, "(mitcad#500)": dropped: ticket number
- free-standing points (not referred to by a curve: line ends, arc/circle centres, spline control points) as POINT on layer `POINTS`, hole marks → «Points in a sketch's DXF»
- each where the sketch solved it, sketch coordinates, file's unit → «Points in a sketch's DXF»
- construction points only with `construction`, on layer `construction`; origin point and axis ends never → «Points in a sketch's DXF»
- `"points": false` leaves all out; result's `points`; JSON example → «Points in a sketch's DXF»
- `entities` counts points; Insert DXF (`sketch.import_dxf`) reads POINT back as sketch points → «Points in a sketch's DXF»
- Export dialog's Include points (on, `export/dxfPoints`), CLI `--no-points`, MCP `points` with `sketch` → «Points in a sketch's DXF»

#### The length unit of DXF exports (mitcad#1408) (old 160-191)

- heading ticket number; "(mitcad#1452" in text: dropped: ticket number
- commands that write DXF (`export_sketch`, `export_flat_pattern_dxf`, `export_face_dxf`, `export_cut_sheet`, `export_drawing` as DXF) → «DXF exports» intro and «The length unit of DXF files»
- design's unit (`set_units`) unless `units`; the accepted units list; unknown refused → «The length unit of DXF files»
- `$INSUNITS` codes (1, 4, 5, …), `$MEASUREMENT` 0/1; inch design → inches (1, 0), mm design → mm → «The length unit of DXF files»; "as before": dropped: history (comparison wording)
- same geometry, coordinates/radii/text heights divided by the unit's length (25.4) → «The length unit of DXF files»
- drawing DXF: sheet in that unit (A3 16.54 x 11.69), 1:1 view in inches, texts scale, line widths not written (pen = layer) → «The length unit of DXF files»
- `sketch.import_dxf` and `dxf_info` read `$INSUNITS` back → «The length unit of DXF files»
- result `units`; `export_drawing`'s `file_units` → «The length unit of DXF files»
- same entities, layers, line types in mm and inches; test `a_sketch_s_dxf_holds_the_same_entities_in_millimetres_and_in_inches` → «The length unit of DXF files»
- readers that ignore `$INSUNITS`: 25.4 times larger/smaller; own unit is real size; too-small geometry stays too small → «The length unit of DXF files»

#### Coordinates and placements of exports (old 336-409)

- body placed by shown occurrences, all when none shown, root body once → «Coordinates and placements of exports»
- `coordinates: "component"` → «Coordinates and placements of exports»
- `coordinates: {"frame": …}` with link to Coordinate System → «Coordinates and placements of exports»; "(mitcad#1775)" dropped: ticket number (link anchor kept)
- `occurrence` (uids/names), listed bodies must be placed there (`Pin is not placed in Arm:1`), without `bodies` the bodies it places, hidden occurrence written → «Coordinates and placements of exports»
- `occurrences`: per body, paths, `""`, every format, one instance in STEP / one copy elsewhere, empty list, hidden listed written, refusals (`Part is not placed by Arm:1`, body not written, with component coordinates), Export…/File › Export Selected bodies send picked occurrences (link kept) → «Coordinates and placements of exports»; "(mitcad#4107; 3MF's since mitcad#856" dropped: ticket number / history
- `whole` 3MF only, message → «Coordinates and placements of exports»
- STL and 3MF: `Kernel::triangle_mesh` within `refinement`, shared vertices, outward triangles, mesh body as is; STL one solid named after the file, binary or `ascii` → «Coordinates and placements of exports»
- kernel formats: `Kernel::write_file`, `ExportBody::placements`, `geometry/io`, `io::Body::placements` as locations → «Coordinates and placements of exports»
- STEP: tree with occurrences (link) → «Coordinates and placements of exports» (link anchor updated to the new one); without occurrences / kernel without trees: assembly per placement named after occurrence path, root body unmoved instance, else parts alone → «Coordinates and placements of exports» (scope settled, see decisions)
- IGES, OBJ, BRep (kernel's STL): moved copy per placement, name `Pin (Arm:1/Pin:2)`; mesh body by location (OBJ, BRep) → «Coordinates and placements of exports»
- JSON examples (4) → «Coordinates and placements of exports»
- Tests line (`core.model` exchange_tests, `geometry.io` test_placements, `cli.exchange`, ui-import-test, ui-print-test, `export_picked_occurrences_4107_tests.rs`) → «Coordinates and placements of exports»

#### STEP files of the component tree (mitcad#1915) (old 411-496)

- heading ticket number; mitcad#2861, #2897, #2958 in text and tests: dropped: ticket number
- code: `step_tree.rs`, kernel's and `geometry/io` `write_step_tree` → «STEP files of the component tree»
- top assembly = design named after file; components written once, instanced per occurrence at placement in parent, named `Pin:2`; design's own bodies as parts → «STEP files of the component tree»
- placements as other formats (link); shared definitions; flexed joint → own component → «STEP files of the component tree»
- bodies-only component = part named after component; body's name on its solid not read by import; several one-solid bodies as solids of one part; other components assemblies (occurrences first, then a part per body) → «STEP files of the component tree»
- read back: same tree, 1e-6 mm, the two differences, one part placed once reads as its bodies → «STEP files of the component tree» (link anchor updated); "as before": dropped: history (comparison wording)
- design of own bodies only: one top-level part, no assembly usage, names, colours, face colours, a free face as open shell, moved within the part in a frame, part named after its one body or the file → «STEP files of the component tree»
- bodies that cannot share a part (same name, unnamed non-single-solid, edges outside faces) a part each → «STEP files of the component tree»; "as before": dropped: history
- read back of own bodies: closed solids, open sheets, pieces of one name one body, the import's splitting rules, component part names its solids only → «STEP files of the component tree»
- `coordinates: "component"` / kernel without trees: "written as before" → «STEP files of the component tree», written as the rule (`Kernel::write_file`, link to Coordinates)
- Tests: `step_export_writes_the_component_tree`, `test_step_tree`, `test_step_assembly_import`, `cli.step_tree_export` / `cli.step_tree_import`, `step_export_of_the_designs_own_bodies_is_the_design_alone`, `test_step_tree_design_bodies` (both groups of cases), `test_step_tree_design_sheets` (both groups of cases) → «STEP files of the component tree» (the two descriptions of each test merged under the test name)

#### 3MF (old 498-527)

- JSON example → «3MF»
- `format` `3mf` / `.3mf`, `core/3mf`, core specification, mm, one build item, object named after file, components place one mesh object per body → «3MF»
- mesh object named after body; base material per body colour in one `basematerials`; face appearances (link to own ####) ; component placed twice → two components → «3MF» (link anchor updated)
- sheet/empty bodies: listed → error message; else left out in `skipped` → «3MF»
- result `meshes` (`body`, `name`, `triangles`, `volume`, deviation bound) and `skipped` → «3MF»
- Tests (`core.3mf`, `core.model`, `geometry.io` indexed_mesh, `core.exchange`, `cli.export_3mf`) → «3MF»

#### USDZ (old 529-613)

- JSON example → «USDZ»
- "(mitcad#123" and "(mitcad#1874" dropped: ticket number
- format `usdz` / `.usdz`, `core/usdz`, spec link, purpose → «USDZ»
- Package: uncompressed zip, 64-byte alignment, `.usdc` layer first, textures, crate 0.8.0, `mitcad-usdz` no USD library → «USDZ»
- Units and axes: `metersPerUnit` 0.001, `upAxis` Y, root prim Xform `kind` component, `rotateX` -90, front faces +Z → «USDZ»
- Hierarchy: Mesh under Xforms per occurrence, `xformOp:transform`, root body, component coordinates, `occurrence`, placed twice twice, prim name rules → «USDZ»
- Hidden bodies: skipped reasons, listed bodies, hidden `occurrence` written → «USDZ»
- Meshes: `Kernel::face_meshes`, normals, sharp edges, counter-clockwise, `subdivisionScheme` none, `extent`, faceted mesh body, `doubleSided` sheet → «USDZ»
- Materials: `UsdPreviewSurface` inputs, opacity formula, colour fallback (`colors`, import `color_rrggbb`, `default_look`), `GeomSubset` per face appearance, no specular weight → «USDZ»
- Textures: image sources, `design_folder`, `UsdUVTexture`, `st`, projections, `uv` (UV nodes, `uvs`), box fallback, unreadable image warning text → «USDZ»
- result `materials`, `skipped`, `warnings` → «USDZ»
- OpenUSD validators → «USDZ»
- Tests (`core.usdz`, `core.model` incl. `gltf_tests`, `geometry.io` face_meshes, `core.exchange`, `cli.export_usdz`, ui-import-test) → «USDZ»

#### Animated USDZ (old 615-708)

- JSON examples (3) → «Animated USDZ»
- "mitcad#1597", "(mitcad#4338)": dropped: ticket number
- `animation` USDZ only, `usdz_animation.rs`, `timeSamples` on `xformOp:transform`, meshes and materials once → «Animated USDZ»
- without `animation` still → «Animated USDZ»; "as before": dropped: history
- Timing (`fps`, `timeCodesPerSecond`, `framesPerSecond`, `start`, `times`, start/end time codes, linear interpolation) → «Animated USDZ»
- tracks: occurrence/body, transforms per frame, matrix layouts, rotation+translation only, transposed refused with a hint → «Animated USDZ»
- Identity (independent placements, ambiguous body message, others stay, children follow) → «Animated USDZ»
- `space` `parent` / `design` → «Animated USDZ»
- study: `from`, `to`, `frames` defaults, keyed joints solved as `play_study`, contact sets, refusals → «Animated USDZ»
- explode: `explode`, link kept, `from`/`to`/`frames` defaults, exclusivity of `tracks`/`study`/`explode`, `space` for tracks only → «Animated USDZ»
- units and axes; document does not change → «Animated USDZ»
- Refused list, 100000 frames / 1000000 samples → «Animated USDZ»
- result `animation` (`fps`, `start`, `end`, `frames`, `moved`) → «Animated USDZ»
- MCP `model_export`'s `animation`, schema takes `tracks`, `study`, `explode` → «Animated USDZ»
- Tests (`core.usdz`, `usdz_animation_tests` cases, `cli.export_usdz_animation`, `check-animation.py`) → «Animated USDZ»; "unchanged" wording in the test cases rephrased (kept, without samples)

#### Mesh refinement (old 2745-2853)

- tickets mitcad#398, #438, #1732, #1568, #2954, #1612, #1569, #1275, #2892, #2920, #1567: dropped: ticket number
- `refinement` for STL, OBJ, 3MF, USDZ; preset or tolerances; presets table → «Mesh refinement» (URDF's meshes added from «URDF», which says it takes `refinement`)
- doubly curved faces: larger deviation `0.8 × ∫√|K| dA / triangles`, 1.1 mm example, dome of metres vs centimetres → «Mesh refinement»
- "at an absolute 0.03 mm, a 9 m dome took 1.5 million triangles and over a minute" → «Mesh refinement», as present tense of the absolute tolerance
- small faces (~15 cm, sphere ~50 mm), planes, extrusions at the preset's deviation; edges keep deviation, no gaps → «Mesh refinement»; "as before"/"still": dropped: history wording
- cylinders/cones: `triangles / 40` pieces (125, 500, 1 250; 500 in view), BRepMesh half deviation 1.4×, radii thresholds, `R (1 − cos(π / pieces))`, 2e-5, edge floor rules, shared edge, small face beside large cylinder → «Mesh refinement»; "as before" dropped: history wording
- explicit `{"deviation", "angle"}`, missing one from `medium` with examples, neither refused naming both (test name), `face_triangles` (0 default), `max_edge` (link) → «Mesh refinement»
- close edges of different boundaries: quarter of distance, ≥1e-7 mm, 0.18 µm ring example (about a thousand points vs fifty) → «Mesh refinement»
- same-boundary near edges cut alike; plane whose boundary returns within High deviation → «Mesh refinement», written as the rule (triangulated at High); the story "was left without triangles": dropped: fixed bug without a current rule (the failure itself)
- every mesh (export, view, `face_meshes`) → «Mesh refinement»
- untriangulated face fails, the two messages, `face 2` → «Mesh refinement»
- CLI `--refinement`, `--deviation --angle`; MCP `model_export` `refinement` with example, `docs/mcp.md`, `overwrite` → «Mesh refinement»
- 3D view: same algorithm, deviation by size (1/1000 diagonal, 0.01–0.5 mm), 12°/15°, 20 000 triangles, `ViewTessellation.hpp`, presets independent, worker thread, `mesh_all_in_place`, architecture link → «Mesh refinement»
- Tests (all `geometry.io` building-scale tests, `test_mesh_all_in_place`, `test_shape_deviation`, `test_held_face_triangles`, `test_close_wires`, `test_untriangulated_face_named`; `core.exchange` `test_mesh_on_bed`, `test_untriangulated_face_named`; `core.model` exchange_tests; `app.view_tessellation` incl. `checkTank`; ui-large-mesh-test.sh link) → «Mesh refinement»; "(at 0.01 mm the cone … took about 3.7 GB)" kept in present tense

#### Mesh files in a unit with a longest edge (old 2855-2894)

- "(mitcad#734" dropped: ticket number
- Save as Mesh (context menus, user guide link) writes STL, OBJ, 3MF with `export`; JSON example → «Mesh files in a unit with a longest edge»
- `unit`: STL vertices, 3MF `unit` attribute, volumes stay mm³, OBJ `ObjWriteOptions::unit`, BRep and USDZ ignore → «Mesh files in a unit with a longest edge»
- `max_edge`: midpoint splitting rounds, `edges.rs`, 1→2, 2→3, 3→4, shared edge alike, shape/deviation/volume kept, 20 000 000 limit message, negative refused, OBJ via `Kernel::triangle_body` → «Mesh files in a unit with a longest edge»; "the kernel meshes it as before" → written as the rule (the kernel's OBJ writer meshes the bodies)
- `on_bed` takes OBJ (link) → «Mesh files in a unit with a longest edge»
- a file per body → «Mesh files in a unit with a longest edge»
- Tests (`api::mesh_export_tests`, `exchange::edges`, `core.3mf`, `geometry.io` test_obj, `app.unit` save_as_mesh.cpp, the two UI scripts) → «Mesh files in a unit with a longest edge»

#### Faces coloured on their own in 3MF files (mitcad#2385) (old 2986-3029)

- heading ticket number; "Since mitcad#4348": dropped: ticket number / history
- body with own face appearances written in view colours; `pid`, `pindex`; triangle properties `pid` `p1` → «Faces coloured on their own in 3MF files»; "as before" dropped: history wording
- base materials order, `Color #RRGGBB`, face in body's own colour none → «Faces coloured on their own in 3MF files»
- body colour fallback chain; object with triangle properties needs its own → «Faces coloured on their own in 3MF files»
- `Kernel::triangle_mesh_faces`, `indexed_mesh`'s `faces`, `max_edge` keeps faces → «Faces coloured on their own in 3MF files»
- bodies without own-colour faces "meshed as before" → «Faces coloured on their own in 3MF files», written as the rule (`Kernel::triangle_mesh`, from the code)
- slicer projects (`dialect`); Bambu Studio family and PrusaSlicer paint filaments (link kept); Cura's and geometry-only one slot → «Faces coloured on their own in 3MF files»
- `mitcad_3mf::read`, import reader, `Mesh::triangle_colors`, import makes mesh bodies in part colours, no face appearances → «Faces coloured on their own in 3MF files» ("not yet" written as "does not")
- Tests (`threemf_face_colors_2385_tests`, `triangle_colors_are_written_as_base_materials_and_read_back`, `split_triangles_keep_their_faces`, `test_indexed_mesh`) → «Faces coloured on their own in 3MF files»

#### Export of the visible bodies (mitcad#3191) (old 3288-3341)

- heading ticket number; mitcad#4280, mitcad#3371: dropped: ticket number
- `"visible": true` without `bodies`: shown placements (`instances` `visible`, hidden Bodies folder), with `occurrence` → «Export of the visible bodies»
- design coordinates: shown placements; component coordinates once → «Export of the visible bodies»; "as without visible", "as before" dropped: history/comparison wording
- hidden alternatives left out; without `visible` every body → «Export of the visible bodies»
- JSON example → «Export of the visible bodies»
- answer `bodies`; 3MF `skipped`; listed sheet refused; nothing shown refused message; with `bodies` refused; with `plates`/`plate` refused → «Export of the visible bodies»
- Isolate: `set_isolation`, isolated placements only, refusal, without `visible` no effect; `instances` `"shown": true`, `Document::shown_instances`, File › Export, web page and glTF → «Export of the visible bodies»
- application: Visible bodies (n) for STL and 3MF without plates (`app/COMMANDS.md` reference) → «Export of the visible bodies»
- code: `ExportPlacement::visible`, `Document::export_bodies`, model-api `visible` → «Export of the visible bodies»
- Tests (`visible_export_3191_tests.rs`, `visible_export_isolated_4280_tests.rs`, `cli.visible_export_reported` with `MITCAD_MITCAD_REPORTED`) → «Export of the visible bodies»

#### URDF (old 5416-5503)

- "(mitcad#2100" dropped: ticket number
- `"format": "urdf"` / `.urdf`, ROS 2, `urdf.rs`, MCP `model_export`, Export dialog type → «URDF»
- Fields: `path`, `package` rules and default, `refinement`, `colors`, `effort` 100, `velocity` 1; refused fields → «URDF»
- Package folder: `urdf/…`, `meshes/<link>_<body>.stl` (binary, metres, link frame, `package://`), `package.xml` 3, `CMakeLists.txt` ament_cmake → «URDF»
- units (m, rad, kg, kg·m²) → «URDF»
- Links: units of rigidly joined top-level occurrences and rigid groups, `base_link`, fallback with warning, names, frames → «URDF»
- visuals/collisions, material colour, hidden/empty skipped; inertial, default density warning, 1e-6 kg / 1e-9 kg·m² → «URDF»
- Joints at the marker, names, value/zero mapping; mapping table (all rows) → «URDF»
- one-limit rule; Direction; Tree only (loops, unreachable units, constraint sets, inner joints) → «URDF»
- Result fields; `check_existing` with `existing_files`; Export dialog asks; JSON example → «URDF»

#### DXF R2000 files for strict readers (mitcad#2315) (old 5505-5552)

- heading ticket number: dropped: ticket number
- every DXF export through `mitcad_dxf::write_string` (list of commands) → «DXF exports» intro (`export_flat_pattern` corrected to `export_flat_pattern_dxf`, see decisions)
- "A Flat Pattern's R2000 file opened … but a strict reader refused it … the writer left out groups": dropped: fixed bug without a current rule (the story); its rule (R2000 files carry the groups strict readers expect at their place) → «DXF R2000 files for strict readers»
- dimension style subclass with group 71, DIMTXSTY 340 → «DXF R2000 files for strict readers»
- plot style 390 per layer, `ACAD_PLOTSTYLENAME`, `ACDBDICTIONARYWDFLT` (E), `ACDBPLACEHOLDER` (F), CLASSES, root dictionary beside `ACAD_GROUP`, reactor groups → «DXF R2000 files for strict readers»
- arc angles [0, 360) → «DXF R2000 files for strict readers»
- not written: layouts, `ACAD_LAYOUT`, block records' 340, `*Active` viewport → «DXF R2000 files for strict readers»
- "R12 files are as they were" → «DXF R2000 files for strict readers», written as "R12 files are written without the R2000 additions"
- `mitcad_dxf::check_r2000` and what it checks; returns problems with lines → «DXF R2000 files for strict readers»
- Tests `r2000_check.rs` (cases; "like the reported one" dropped: history; "the frame written before is refused … written now passes" written as a file with the four faults refused and the drawing as written passing) and `flat_dxf_tests.rs` `every_process_writes_a_file_strict_readers_take` → «DXF R2000 files for strict readers»

## Part A3

#### Export Drawing Pack (mitcad#3493) (old 3600-3700)

- heading ticket number: dropped: ticket number
- deliverables of several designs into one folder in one run; File › Project › Export Drawing Pack…, `mitcad-cli pack` → «Export Drawing Pack»
- not document commands: three functions of `mitcad_model_api` (`pack.rs`), JSON in/out, bridge `Document::pack_items`, `Document::export_pack_items`, `pack_file_names` → «Export Drawing Pack»
- the application reads each design without a window (`load_design` + `update_links`, `load_version`), recomputes, keeps the reading for the pack (`app/files/DrawingPack.cpp`) → «Export Drawing Pack»
- `pack_items` request `{"name"}`, computed design; answer `name`, `stem`, `part_number`, `units`, `rows` (design, components that place bodies or have drawings, bodies) → «What a design offers a pack: pack_items»
- row fields `row`, `name`, `stem`, `part_number`, `component`, `body` → «What a design offers a pack: pack_items»
- table rows `step`/`3mf`, `drawings`, `flat_patterns`, `face_stem`, `faces` (largest first, equal areas by name, index, area, stem rules, read without a window as in a window), `notes` (all messages) → «What a design offers a pack: pack_items» table
- `faces` row's "(mitcad#3531)": dropped: ticket number
- stem rules (Part number else name; body/drawing alone takes the component's stem; several add own name, `BR-100 Body2`, `BR-100 Drawing2`) → «What a design offers a pack: pack_items»
- `export_pack_items` request fields `items` (`kind`, `path`, kind fields, `replace`), `title`, `colors`, `schema` (`ap214`), `unit` (`mm`), `refinement` (`medium`), `units`, `folds` (false) → «Writing a design's pack items: export_pack_items»
- kind → command table rows `step`, `3mf`, `drawing`, `face_dxf`, `flat_dxf` → «Writing a design's pack items: export_pack_items» table
- file at path left as it is unless `replace` (message `kept.pdf is already in the folder; it was left as it is`); failing item's `error`, others still written; answer `items` (`kind`, `path`, `written`, `result`/`error`), `written`, `failed`; nothing added, no undo step; malformed request refused → «Writing a design's pack items: export_pack_items»
- `pack_file_names` fields `prefix`, `stamp`, `separator` (`_`), `existing`, `files` (`stem`, `extension`, `resolution`, `include` true); name joining; character replacement; trimming; `Unnamed`; device names get `_`; `duplicate`/`exists` case-insensitive; resolutions `number`, `skip`, `replace`; unresolved not written; answer `files` (`name`, `conflict`, `resolution`, `write`), `unresolved`, `count` → «The pack's file names: pack_file_names»
- `mitcad-cli pack <plan.json> [--json]`, plan fields `project`, `folder`, `prefix`, `stamp`, `schema`, `refinement`, `taken`, `designs` (`path`, `version`, `picks`, `faces`); output lines `Written`, `Failed`, `Skipped`, `Unavailable`; exit status 1 → «The pack from the command line: mitcad-cli pack»
- Tests: `pack.rs`'s own, `drawing_pack_3493_tests.rs`, `drawing_pack_3531_tests.rs`, ctest `cli.drawing_pack` (`tools/cli/drawing-pack-test.py`) with what each checks; the dialog link app/COMMANDS.md "Export Drawing Pack" → «Tests of the Drawing Pack»

#### Saving an assembly as a single body (mitcad#3421) (old 3702-3763)

- heading ticket number: dropped: ticket number
- Save as Single Body (`document/single_body.rs`) writes visible solids of the design or an occurrence as a design whose root holds one body; this design does not change → «Saving an assembly as a single body»
- command row `save_as_single_body` (fields `occurrence`, `path`, `name`; result `path`, `occurrence`, `name`, `solids`, `surfaces`, `meshes`, `left_out`) → «Saving an assembly as a single body» Command table
- query row `save_as_single_body` (`occurrence`; `name`, `solids`, `surfaces`, `meshes`, `left_out`, `blocked`) → «Saving an assembly as a single body» Query table
- What goes in: visible solids (`Document::instances`, light bulbs, Bodies folders), evaluated placements at the timeline marker, joints' pose (`play_study`, `drive_joint`), flexible occurrences; one solid per placement; `solids` counting → «Saving an assembly as a single body» ("placed as it is now" written as "as it is shown")
- One body not joined (`Kernel::compound`), exact geometry, several solids, one base feature, `source` label, named `name` → «Saving an assembly as a single body»
- Coordinates: occurrence's origin and axes (`Document::path_transform`), the design's for the root → «Saving an assembly as a single body»
- Left out: surfaces and meshes, `left_out` message, null; nothing else goes with the body (list); snapshot; units the source's → «Saving an assembly as a single body» (plural message added from `single_body.rs:52`)
- Refused: `no occurrence path …`, `the chosen occurrence is not in the design any more`, no solid body messages (occurrence/design), only surface or mesh bodies; no file written; query answers `blocked` for the menu → «Saving an assembly as a single body»
- The file: single-file design version 2, atomic, opens and inserts (`insert_component`) as one component and one body, drawn as any body → «Saving an assembly as a single body»
- Code `single_body.rs` (`Document::save_as_single_body`, `Document::single_body_plan`, `SingleBodyPlan`), `core/model-api/src/single_body.rs`; Tests `single_body_3421_tests.rs` with its checks ("the file unchanged after the source moves" kept as "the file the same after the source moves", a test fact); menu link → «Saving an assembly as a single body»

#### The same design, the same STEP file (mitcad#3747) (old 3765-3790)

- heading ticket number: dropped: ticket number
- every STEP file MitCad writes (export, Drawing Pack, component tree): same DATA section; only HEADER's time differs → «The same design, the same STEP file»
- colours: one presentation per part with a coloured body, every part has one (link to solid-features.md, link text without ticket number); in the order of the parts' representations in the file → «The same design, the same STEP file»
- writer's earlier memory-order and the Drawing Pack file differing from Export's: dropped: history (the old ordering bug); the rule kept as "never in an order that depends on where the shapes lie in memory" and "the Drawing Pack's STEP equals Export's" → «The same design, the same STEP file»
- occurrences (`NEXT_ASSEMBLY_USAGE_OCCURRENCE`) numbered 1, 2, … per file in file order → «The same design, the same STEP file»
- numbers ran on between exports in a session: dropped: history; rule kept "also for several exports in one session"
- a program naming unnamed instances by number reads the same names → «The same design, the same STEP file»
- contents, colours, names, units, structure "unchanged" → «The same design, the same STEP file» (as "only the order and the numbering are set this way")
- Code `geometry/io/src/step.cpp` (`order_presentations`, `number_occurrences`, `write_document`); Tests `geometry.step_colour_order` with its checks, `cli.drawing_pack` → «The same design, the same STEP file»

#### Export Face as DXF of cylindrical and conical faces (mitcad#4131) (old 3849-3916)

- heading ticket number: dropped: ticket number
- `export_face_dxf` also takes cylindrical or conical faces (stored so, spline within 1e-6 mm, oblique cone), laid flat at own surface and size, no material allowance; JSON example `tube.dxf` → «Cylindrical and conical faces laid flat»
- planar faces "as before" (outline along the face, `face_plane`); face the body does not have refused "as before" → «Export Face as DXF» (written as the rule for planar faces and the refusal)
- development: `face_development` (`kernel.rs`), chart of `sheet_face_development` (Convert to Sheet Metal's), neutral surface on the face; cylinder and cone charts; cone to its apex; apex more than once refused; lines/arcs from exact ends; B-splines within 1e-8 mm → «Cylindrical and conical faces laid flat»
- "(Convert to Sheet Metal's, mitcad#2435)": dropped: ticket number
- seam: opens at own seam (least angle, same place every export), no Corner Gap, hole across seam a notch at each end → «Cylindrical and conical faces laid flat»
- seen from outside, turned over for bore/outer cone face, again where mirrored (`developed_face_regions`, `core/model-commands/src/sheet/developed_face.rs`) → «Cylindrical and conical faces laid flat»
- file: `CUT_OUTER`/`CUT_INNER`, 1:1, lower left at origin, `units` (`developed_part_view`, `core/model-drawing/src/developed_face.rs`) → «Cylindrical and conical faces laid flat» and «Export Face as DXF» (the shared file rule)
- answer `laid_flat` true/false → «Export Face as DXF» (answer fields)
- refusals before writing: curved two ways (Gaussian curvature × size² > 1e-6, `face_bending`, message), development cannot follow (message); place and detail (`notice::placed`), painted on hover → «Cylindrical and conical faces laid flat»
- Convert to Sheet Metal + Export Flat Pattern is the neutral-surface blank with Corner Gap; this command the face's own size → «Cylindrical and conical faces laid flat»
- Tests: `developed_face_tests.rs` (model), `developed_face_tests.rs` (model-drawing), `face_dxf_curved_4131_tests.rs`, `geometry.face_development` (`test_face_development.cpp`), `tools/ui-face-dxf-curved-test.sh`, with their checks → «Tests of Export Face as DXF»

#### Export by occurrences (old 4449-4515)

- 3MF of the occurrences chosen; 3D Print sends only the placements picked, as its STL files; each on its bed face also when placed many times turned differently → «Export by occurrences»
- "(mitcad#856)", "since mitcad#4107": dropped: ticket number / history; `occurrences` every format kept with the link to «Coordinates and placements of exports»; `whole` 3MF only → «Export by occurrences»
- `occurrences` semantics (per body, paths, `""`, empty list = shown/all), body not listed written as without it ("as before"), refusal `Body1 is not placed by Nuts:1` → «Export by occurrences»
- `whole`: occurrences sent whole, one object as assembled → «Export by occurrences» (refusal messages added from code, see decisions)
- with `on_bed`: objects of `whole`; picked placements with usable bed face, two or more each own object named `Body1 (Nuts:1/Nut:2)`, turned, lowest point on bed, middle over centre; one alone stays with the rest (inlay turns with it); the rest the file's own object → «Export by occurrences» ("as before" wording dropped)
- side by side along X, centred; wraps into rows along Y; warning `the 10 pieces do not fit on the 256 x 256 mm bed …`, `… mm with their brims)`; overlaps left to the slicer; spacing link → «Export by occurrences»
- "mitcad#1316" after the warning: dropped: ticket number
- several objects = several build items (`mitcad_3mf::Model::objects`), components objects; Bambu `model_settings.config` names objects; one object "as before" → «Export by occurrences» (as "written as any 3MF export writes it")
- result `bed` (own object; null/empty when none), `objects` (`name`, `body`, `face`, `transform`, `kept`), `on_faces` (`3 bodies on their print bed faces`), `problems` lists each face once → «Export by occurrences»
- three JSON examples → «Export by occurrences»
- Tests `api::print_bed_tests`, `core.3mf`, `tools/ui-print-test.sh` with their checks → «Export by occurrences»

#### Export Face as DXF (old 4517-4569)

- "mitcad#1049": dropped: ticket number
- `cut_sheets.rs`; Make tab's Export Face as DXF; one body's outline for laser, waterjet, plasma, without a cut sheet; JSON example `plate.dxf` → «Export Face as DXF»
- seen square on to planar face from outside, in `occurrence` (uids or names; wherever shown when left out); outline as a cut sheet's part (link manufacturing.md#cut-sheets): silhouette along normal; `CUT_OUTER`/`CUT_INNER`; 1:1, lower left at origin; `units` (design's unit when left out) → «Export Face as DXF»
- "mitcad#1408" and the link `#the-length-unit-of-dxf-exports-mitcad1408`: dropped: ticket number; link pointed to «DXF exports» (`#dxf-exports`)
- nothing added, no undo step (class file IO); answer `path`, `body`, `name`, `face`, `outer`, `inner`, `width`, `height`, `units` → «Export Face as DXF»
- refusal: face the body does not have or body gone (`F7:top is no planar face of Body1`) → «Export Face as DXF»
- cylindrical/conical laid flat instead (link to the 4131 section) → «Export Face as DXF» (pointing to «Cylindrical and conical faces laid flat» below)
- Test `a_face_s_outline_is_written_at_full_size_from_the_origin` (`face_dxf_tests.rs`), unit `dxf_units_tests.rs` → «Tests of Export Face as DXF»
- ring's top: outer circle `CUT_OUTER`, hole `CUT_INNER`; `a_ring_is_one_outer_loop_and_one_inner_written_on_both_layers` (`cut_sheet_tests.rs`); ctest `cli.face_dxf_ring` (`face-dxf-ring-test.py`) with its checks → «Tests of Export Face as DXF»
- "(mitcad#4263, GitHub mitcad/Mitcad#1478)": dropped: ticket number
- material probes: segments along the normal 1 µm beside each loop (`Kernel::segments_crossings`), box from surface and edge curves, not a display mesh (a mesh's box ends at its nodes, up to the display deflection inside a circular rim) → «The outline's material probes»
- the window wrote the ring's top without its outer loop (`0 outer and 1 inner loops, 90 x 90 mm`) while `mitcad-cli` wrote both: dropped: fixed bug without a current rule beyond the one kept (window and `mitcad-cli` write the same outline, a ring's top both loops → «The outline's material probes»)
- window's case tested by `tools/ui-export-face-panel-test.sh` and `tools/ui-windows-export-face-panel-test.ps1` (ring's top after the window has shown it) → «Tests of Export Face as DXF»

## Part B1

#### .f3d import with the timeline (old 884-977)

- `import_f3d` command, C++ `Document::command`, `Document::import_f3d_timeline(path, json)` for the report alone → «.f3d import with the timeline»
- timeline replayed as features (parameters with expressions, sketches, construction geometry, features), checked against the ASM history; unreplayable item → base feature with the file's bodies; link core/import/README.md → «.f3d import with the timeline»
- components and occurrences come in; item goes into its component (whose bodies it changes, else owner; new-component operations are new bodies there) → «.f3d import with the timeline»
- occurrences take end-of-timeline placements; joints, as-built joints, joint origins, rigid groups, ground items as joint features where they hold, else as-built joints with a warning; other relationships skipped → «.f3d import with the timeline»
- fallbacks, partial, suppressed/failed items on the timeline with notes (link) → «.f3d import with the timeline»
- one undo step `Import part.f3d`; bridge handles it (`core/ffi/src/f3d_import.rs`) because of OCCT bodies → «.f3d import with the timeline»
- options rows `design`, `dump`, `no_fallback`, `no_compare`, `time_limit`, `text`, `report_path`, `list`, `reference_files`, `skipped_references`, `no_references`, `list_references` → «.f3d import with the timeline» options table
- option `no_verify` (no checks, no choices, first guesses, no own-state fallback, `history.not_used`, last sentence of `replay_message`) → options table; dropped: ticket number
- option `geometric_tolerance` (mm > 0, default 0.01, Preferences *Import tolerance*, lookups 0.001 mm then tolerance, uniqueness, `read`, `geometric_deviation`, history geometric check, sketch solved points else 1e-4 mm, volume/area relative) → options table; dropped: ticket numbers (3)
- option `retry_bodies` (`keep`/`replace`/`ask`, `JobControl::question`, `answer`, doc reference) → options table; dropped: ticket number
- option `last_item` (`mitcad-cli import-f3d --last-item`, as after a stop, `stopped`, volume only, for tests, not passed on) → options table; dropped: ticket number
- option `own_start_time_scale` (factor > 0, default 1, half of 60 s, debug build, CLI flag, thread sizing offset's 2 s, other routes, passed on) → options table; dropped: ticket numbers (2)
- option `hang_limit` (kernel-call hang, new document only, own thread, rerun with fallback, volume-only / stored bodies, warning, try given up stops after kernel call, result dropped) → options table; dropped: ticket numbers (2)
- option `memory_limit` (85 %, 50 % growth within 0.1 s, cut short, `low_memory` fields, warning, doc) → options table; dropped: ticket number
- option `threads` (default 1, app up to 8 cores, workers, rank order, bodies ahead, documents side by side, same result, docs) → options table; dropped: ticket numbers (3)
- option `learn` (dump, `MITCAD_IMPORT_LEARN`, doc) → options table; dropped: ticket number
- option `references` (folders, `<design> vN.refs`, see below) → options table, link to «Components of other documents in an .f3d design»; dropped: ticket number
- option `accept_deviations` (`true`/`"all"`, indices, `"88,93"`, default none, not passed on) → options table, link to «Deviating results kept at import»; dropped: ticket number
- option `count_items` (same options, counted once, result shape, order, progress dialog total, CLI flag) → options table; dropped: ticket number
- result `file`, `design`, `items`, `counts` (four outcomes) → «.f3d import with the timeline» result list
- report `parameters` → result list
- report `items` fields (`index`, `name`, `type`, `outcome`, `features`, `verified`, `note`, `note_message` plain words shown by import report, `component`, `geometric_deviation`, `exact_retry` with `state`, `bodies`, `kept`, `replaced`, `matched`) → result list; dropped: ticket numbers (#1741, #283)
- `retry_question` (`item`, `answer`), `geometric_tolerance` → result list
- `history` (`states`, `built`, `matched`, `reached_end`, `not_used`) → result list; dropped: ticket number
- `bodies` (`file_volume`, matched body, `volume_difference`, `max_deviation`, `relative_difference` and when missing, `file_faces`, `mitcad_faces`, `file_split_faces` definition) → result list; dropped: ticket numbers (#1175, #4832)
- `extra_bodies` → result list
- `warnings` incl. final bodies warning (stored body missing, volume beyond threshold, face count, `file_split_faces` allowance, extra body) → result list (threshold 0.01 % per code, see decisions); dropped: ticket number
- `components` (`components`, `occurrences`, `external`, `linked`, `placed_inside`, `items`) → result list
- `joints` (`joints`, `fixed_sides`, `inserted_sides`, `kept_as_built`, `as_built`, `origins`, `grounded`, `positions`, `skipped`, `ungrounded`) → result list; dropped: ticket number
- `references`, `appearances`, `stopped`, `low_memory`, `upright` → result list

#### #### The design's length unit and up direction (mitcad#1937) (old 978-1004)

- length units (`millimeter` … `foot`; `set_units`), parameters with own units → «An .f3d design's length unit and up direction»
- Y-up design turned after replay to Z up (Front/Top), Reorient Design 90° about X, part of undo step, stays parametric, sketches on turned planes, coordinates/exports of turned design → same
- `upright` fields `up`, `matrix`, `turned`, `error` + warning on refusal, lies as modelled → same
- Z up or no Front view along axes not turned; referred documents never turned → same
- not turned for unknown up direction / stop: `turned: false`, the three `error` texts, `up`/`matrix` where known (else no `up`, identity), warning → same; dropped: ticket number (#2898), "still" wording
- Z-up design has no `upright`; doc `core/import/docs/f3d.md` *Units and up direction* → same
- dropped: ticket number in heading

#### #### Appearances and materials of the file (mitcad#228) (old 1005-1057)

- applied after the replay, part of undo step → «Appearances and materials of an .f3d file»
- document appearance per asset: id `f3d_<name>`, `_2`, name or description, parameters (base colour sRGB/linear, roughness, metalness, IOR, transmission), reuse of same id and parameters → same
- body appearance from matched stored body (`set_body_appearance`), face appearances through stored face's point, every piece (`set_face_appearance`) → same
- occurrence override to bodies of its component and sub-components placed only there; root override covers design → same
- material match (`set_body_material`): name rules, grade, ABS, density within 2 %; every material listed → same
- mesh body gets material and appearance of presentation envelopes after overrides; counted with bodies → same; dropped: ticket numbers (#1366, #1376)
- `appearances` report fields (`bodies`, `bodies_set`, `faces`, `faces_set`, `materials`, `materials_set`, `overrides`, `overrides_set`, `not_in_design`, `hidden`, `hidden_set`, `appearances` with `id` … `texture`, `maps`, `physical_materials` fields, `gaps`), readable line, left out when none → same; dropped: ticket numbers (#1175, #313)
- dropped: ticket number in heading

#### #### Components of other documents (old 1058-1167)

- documents imported first with history and own references, 16 levels, no cycles, own time and hang limits → «Components of other documents in an .f3d design»
- empty components placed by occurrences, copies before first item, items replayed with them in place, joints etc. find frames on copies, inputs found in other document's history and copies' bodies → same
- `Document::bodies` leaves copies out during replay; captured positions inside as `capture_position` features at end → same
- `ExternalLink` keeps only bodies so copies are of designs, one component per document shared; one undo step; several placements one copy, disagreeing positions left out → same
- file lookup order (given file; `.f3z` `DesignDescription.json` incl. other version with note; `references.json` of reference folders incl. design's own folder when a reference folder, root `<design> vN.f3d` beside `vN.refs` for derive placement; other `.f3z` design by GUID in `Manifest.dat`, fewest GUIDs, never root or one being imported; `.f3d` by GUID `… v<version>.f3d` first, never own; last the design's folder file that is the document itself: GUID rules, superset rule, version-named preferred; several → missing with note; own and surrounding files never taken; at most 500 files) → same (list); dropped: ticket numbers (#229, #3120, #4004, #3539)
- listing and import find the same files; CLI never asks, app asks (link app/COMMANDS.md) → same
- `references` report fields (`document`, `name`, `version`, `file`, `found` values, `status` values, `note`, `components`, `occurrences`, `items`, `references`, `fallbacks`, `light_bulbs`, `joints`, `seconds` and when left out, `stored_bodies`, `matching_bodies` within 0.1 %, left out when 0, text line) → same; dropped: ticket numbers (#2449, #2966)
- package top design volume line sums linked documents, each once; no stored solid says so instead of `0 of the file's 0` → same
- warning names documents not imported; components stay empty → same; dropped: history ("as before")
- `references.json` example and key notes → same
- stopping under a job (no cancel, request to stop, cut short, fallbacks as after `time_limit`, note `the import was stopped`, sketches still come in, volume-only, succeeds; `report.stopped` `item`/`name`, no `item` after the last; warning; test delay; `import_f3d` without timeline not stopped) → «Stopping an .f3d import»

#### #### Deviating results kept at import (mitcad#379) (old 1168-1203)

- deviating item takes file's bodies, `deviation` entry; doc `core/import/docs/f3d-history.md` *Matching rules* → «Deviating results kept at import»; dropped: history ("as before")
- field table rows `volume_change` … `faces` (all 12 rows) → same table
- `accept_deviations` makes it parametric: definition added again, `outcome`, `verified` false, `accepted_deviation`, `accepted` true, timeline note text → same
- later items replay on its result, difference taken off, later item failing takes file's bodies with own `deviation`, final comparison does not replace → same
- text report line `deviating result (not kept): …` → same
- dropped: ticket number in heading

#### #### From the dump IR (old 1204-1259)

- IR mapping intro (cm × 10, rad, parameters by name, fingerprints resolved, `Path` entities → `{"sketch","curves"}` / `{"body","edges"}`, mixed unsupported, "Fallback" meaning, decoder's target/tools/points/objects first) → «Dump IR features and their MitCad definitions»; dropped: ticket number (#67)
- table rows `FilletFeature` … class-only items (all 39 rows) → same table; dropped: ticket numbers in rows (#3922 ×2, #3687, #2789, #1363, #96, #74, #733 ×5, #468 in text, #673, #469, #157, #161, #2794, #2790 ×2, #335, #3924, #719, #87, #81, #2706); reworded "no longer has" (ReplaceFace, SplitBody) to present wording; link anchor `#path-patterns-mitcad468` of another file kept

#### The import's outcomes on the timeline (old 2675-2744)

- import note in definition state and design file (`import_note`), shown on reopen → «The import's outcomes on the timeline»; dropped: ticket number (#170)
- fallback base feature note texts (`Stands in for …`, shared reason, after eight counted), other base features carry the warning → same
- partial: `Partly imported: ` + note → same
- suppressed/failed item → placeholder: note texts, definition `{"type": "placeholder", "item_type": "ExtrudeFeature"}`, suppressed, name rule `Placeholder<n>`, builds nothing, warns unsuppressed; no-geometry items get none → «Placeholders: placeholder» (no-geometry rule under «The import's outcomes on the timeline»)
- `.f3d` suppressed item whose definition translates comes in suppressed with note, builds unsuppressed with `warning` until edited; placeholder note when not; suppressed sketches; `(suppressed through an item it depends on)` → «The import's outcomes on the timeline» and «Placeholders: placeholder»; dropped: ticket number (#180)
- rolled-back items after timeline marker: status `rolled_back`, notes, marker before first such, placeholder note → «The import's outcomes on the timeline»
- status `warning` with note first in `error`; placeholder `suppressed` with note as `error`; failed shows error; `timeline`/`feature` give `import`; clearing rules; undo → same
- report texts are the source; notes made at end → same
- table rows `set_import_notes`, `add_import_placeholder`, `import_note`/`import_notes` → same table
- Tests line (core.model, core.import, ui-import-status-test.sh) → «Placeholders: placeholder»

#### ## Import reports: each item's time (mitcad#4796) (old 3087-3114)

- `seconds` per item, to the hundredth, import's clock without load, missing when not replayed one by one → «The time of each item»; dropped: ticket number (#874)
- ctests `f3d.corpus_designs.*` print three slowest items → same
- measured, may differ, tests comparing whole reports leave it out → same
- `MITCAD_IMPORT_TRACE` cuts of differing final bodies bounded, not counted against the minute, trace does not change which bodies are compared → same; dropped: ticket numbers (#2930, #4793)
- dropped: history (cuts had made imports minutes slower; 419-face cut 150 s and out of memory; 6736-face body 90 s)
- Code (`report.rs` `ItemReport::seconds`, `lib.rs` `replay_item`, `refs.rs` `compare_bodies`, `tools/cli/f3d-designs.cmake`), Tests (`item_seconds_4796_tests.rs`, `ahead_tests.rs` without it) → same
- dropped: ticket number in heading

#### ## Import reports: the definitions' part of an item's time (mitcad#5048) (old 3115-3151)

- `evaluated_seconds` (own document or waiting for worker, hundredth, same clock, missing when none or < 0.005 s), the rest of the time is translation/checks/fallback; left out like `seconds` in whole-report tests → «The time of each item»; dropped: history ("Follows the item times of mitcad#4796")
- `.sldprt` report `replay.items` fields, `step_seconds` (`stored_bodies`, `history`, `rest`) → same
- ctests `sldprt.corpus.*` print both for parts of 120 s or more; slow part rerun with trace `<content id>.trace.log`, prints gaps ≥ 2 s (at most 40, line before/after), last line, `<part>` replacement; trace changes no result → same
- Code (`ItemReport::evaluated_seconds`, `replay_item`, `try_candidate_for`, `ahead.rs` `evaluate`, `sldprt_import.rs` `import_part_report`, `sldprt_history.rs`, `tools/cli/sldprt-corpus.cmake`), Tests (`the_definitions_part_of_an_items_time_stays_within_it`, `ahead_tests.rs`) → same

#### ## Stored bodies' builds: step times in the reports, one check (mitcad#5286) (old 3203-3242)

- stored bodies built, healed, oriented, checked, measured (`geometry/src/brep_import.cpp`, `build_body`) → «Build steps of stored bodies»
- ASM converter (`core/asm`) makes offset-stored inner faces with approximations beyond tolerance exact offset surfaces; such bodies build several times slower → same; dropped: ticket numbers (#5236, #5259)
- dropped: history (`iam.corpus` more than twice as long, one part from under 50 s to about 278 s; stage times were not in any report)
- `BuildReport::steps` step names incl. `counted` with trace; trace prints per body, orientation and check apart from healing again → same; dropped: history ("as before", "now")
- `import_ipt` bodies `steps`; `import_iam` `part.build_steps` (empty for replayed part) → same (report fields kept in Import reports; .ipt/.iam sections may link here)
- healed valid body not checked again after measuring; invalid or unhealed checked after measuring with problems in report → same; dropped: history ("as before")
- `build_brep_body` (used by `.ipt`, `.sldprt`, `.3dm`, `.dwg` stored bodies and boundary bodies) makes no box (`BuildOptions::box`); model boxes itself → same; dropped: history ("no longer", "which nothing read there")
- Tests (`test_brep_import.cpp`, `test_exchange.cpp`) → same

#### ## The replay's result: matching, replaced, differing or not replayed (mitcad#3318) (old 3343-3397)

- final comparison after last fallback; compared bodies then match as the file's own → «The replay's result: matching, replaced, differing or not replayed»
- `replay_result` four values, `replay_message` with example, `replaced` fields, `stored: true` rows with warning text, verdict texts (one/several) → same; also the warning row added to the status table in «Row statuses and the verdict»; dropped: history ("now")
- `import_ipt` `replay_result`, `not_replayed`, `replayed` means with its timeline → same; dropped: history ("keeps its meaning")
- `import_iam` parts: `outcome` `replayed`, `replay_result`, `replay_message`, `parts.replayed`/`parts.replaced`, warning row text, notice text → same
- summary text first line, corpus runs count by it, docs references → same
- Tests (core.import-replay, core.import ×2, core.import-base ×2) → same
- dropped: ticket number in heading

#### ## The causes of a package's partial items in plain words (mitcad#3736) (old 3791-3826)

- link to linked-designs.md items of linked documents → «Notes in plain words» (link text without ticket number, anchor kept); dropped: history ("A follow-up of", "now also")
- reported package lists every partial item of linked documents with cause → «Notes in plain words»
- plain words: exponent distances, below a thousandth, radians to degrees (as-built joint gap); occurrence without name; inactive constraints/dimensions by kind, `2 × coincident`, "and others"; constraint type in words → same; dropped: ticket number (#1741)
- `note` keeps import's own words; holds for design's own items and timeline notes → same
- Code (`report_status.rs` `plain_words`), Tests (`the_causes_of_partial_items_are_said_in_plain_words`, `cli.f3d_reported_package_item_notes` with its cmake, script, `MITCAD_F3D_REPORTED`, what it checks, skipped without package) → same
- dropped: ticket number in heading

#### ## Import reports: row statuses and the verdict (mitcad#1893) (old 4570-4624)

- the nine import commands, `mitcad_import::report_status::annotate`, `core/import-base` → «Import reports»
- `row_status`, `row_status_message` for each row kind, example messages → «Row statuses and the verdict»
- replay `bodies` get `name`; `extra_body_rows` → same
- `verdict` per design and of the result, shape, status rule, example messages → same
- Status table rows `ok`, `warning`, `error` → same table
- final bodies' warning starts past 0.01 % → same (and in «.f3d import with the timeline» result list, see decisions); dropped: history ("rather than 1e-6"), ticket number (#1175)
- level of import's notices → same (rewritten from code, see decisions); dropped: history ("is unchanged"), ticket number (#1040)
- `note_message` plain words examples, `note` keeps words, timeline notes "Partly imported", "Stands in for" plainly → «Notes in plain words»; dropped: ticket number (#1741)
- Tests (core.import-base, core.import-replay, UI tests ×3, app/COMMANDS.md section name) → «Row statuses and the verdict»
- dropped: ticket number in heading

## Part B2

#### FreeCAD import (.FCStd) (old 1260-1528)

- command example, C++ `Document::command` / `Document::import_fcstd`, Rust `import_fcstd`, `import_fcstd_file` with a loader; imports bodies in structure with sketches, history, parameters; `core/import-fcstd/src/`, `core/freecad`; undo step `Import part.FCStd`; link to freecad.md → «FreeCAD import (.FCStd)»
- options rows `bodies_only`, `text`, `report_path`, `reference`, `set_parameters` → «FreeCAD import (.FCStd)» options table
- components: `App::Part`, `Assembly::AssemblyObject`, nested, hidden; Body with own placement / linked object → own component; `App::Link` arrays (`ElementCount`, `PlacementList`, `VisibilityList`, `LinkTransform`); links to other documents (missing: reported, left out); scaled link → scaled copy; grounded joint; other joints left out → «FreeCAD components, bodies and colours»
- stored bodies: Body and Part leaf objects, base feature per component (`FreeCAD bodies`, `FreeCAD bodies of <component>`), names, `<feature>:import(j)`, hidden, objects without faces left out → «FreeCAD components, bodies and colours»
- colours: 0.21 / 1.0 properties, appearance `FreeCAD colour <r> <g> <b>`, made once, `appearances`; body colour, default grey none; face colours via `set_face_appearance`, stored/rebuilt/fallback bodies, `Refine` faces counted in a warning; `appearance`, `face_appearances`; no physical materials → «FreeCAD components, bodies and colours»
- colours ticket number → dropped: ticket number
- `UnitSystem` sets the length unit → «FreeCAD components, bodies and colours»
- sketches: feature per `Sketcher::SketchObject`, label, component, visibility; plane choices (`"F4"`, face example), `frame`; root point, H/V axes → «FreeCAD sketches»
- sketch geometry, internal geometry, left-out items → «FreeCAD sketches»
- constraints list → «FreeCAD sketches»
- dimensions list (driven, DistanceX/Y order, angle rules) → «FreeCAD sketches»
- external geometry → «FreeCAD sketches»
- history: rebuilt objects, dependency order, checks, `fallback` (`replaces`), `skipped`, `Tip`, `Suppressed` (`partial`), bodies named/hidden/coloured → «FreeCAD history»
- binder sketch on the bound sketch's plane with `plane_link`; sketch on such a binder's face → «FreeCAD sketches» (last bullet)
- ticket numbers in the history text and in the table (539, 541, 542, 543, 547, 548, 793, 963, 1006, 2818, 3606) → dropped: ticket number
- table rows Pad/Pocket, Revolution/Groove, Fillet, Chamfer, Hole, Mirrored/LinearPattern/PolarPattern, MultiTransform, Scaled, Boolean, Draft, Thickness, Lofts, Pipes, Helixes, Additive/Subtractive primitives, datums, Part primitives, Part Extrusion (sketch, faces, edges), Part Face, Part Revolution, Part Sweep (three rows), several faces, Part booleans, Part Fillet/Chamfer, Part Mirroring, others → «FreeCAD history» table (row headings without ticket numbers)
- "(mitcad#542, measured)" → «FreeCAD history» table ("measured" kept, ticket dropped)
- profiles that are not a whole sketch: face profile, `profile_face`, extents (Length … UpToShape, Offset), TaperAngle(2) → `taper`, custom direction → `direction`, or by angles; chosen edges with `AllowMultiFace`; without it the whole sketch → «FreeCAD history» (profiles bullet)
- "Several faces, and faces of lofts and pipes, fall back" → dropped: superseded by the table rows (several faces per face; `face` sections, `profile_face`), see B2-decisions.md
- Part operand used later copied (`move` with `copy`) → «FreeCAD history»
- naming of helper features (all suffixes) → «FreeCAD history»
- parameters (`freecad/params.rs`) before the timeline: user parameters sources, names, translated expression else value, `skipped` → «FreeCAD parameters and expressions»
- bound expressions: carried values list, parameter adoption, attachment offsets (offset, angle, quarter turn), cone/partial cylinder dimensions, kept values → «FreeCAD parameters and expressions»
- translation: references, units, constants, operators, functions, precedence, unit added → «FreeCAD parameters and expressions»
- expression compared with stored value (1e-9, integer rounding), `mismatched` → «FreeCAD parameters and expressions»
- result fields `file`, `design`, `items`, `bodies`, `counts` (outcomes list) → «The FreeCAD import's result»
- report `program_version` … `objects_by_type`; `items`; `bodies`; `placed`; `components`, `occurrences`, `files`, `missing_files`, `stale`, `warnings`; `sketches`; `features` with `check`, `notes`, `fallback_group` (`missing`, `no_counterpart`, `other`, "not translated", `fallbacks by group: …`); `parameters`; `expressions`; `reference` tolerances; `placed[].fixed` and not-compared differences → «The FreeCAD import's result»
- "mitcad#539" (fallback_group), "mitcad#139" (B-spline integration) → dropped: ticket number (the facts kept)
- Tests line (parse.rs, sketch_corpus.rs, tests.rs, `cli.import_fcstd`, `freecad.corpus`, `tools/ui-import-test.sh`) → «The FreeCAD import's result» (Tests line at the section's end)

#### .ipt import (old 1529-1641)

- command example, C++ `Document::command` / `Document::import_ipt`, `core/ffi/src/ipt_import.rs`, reader `core/ipt` → «.ipt import»
- "(mitcad#60" → dropped: ticket number
- with history (default with features/parameters; stages 2 and 3): decoded into dump IR `mitcad_ipt::design`, replayed by the `.f3d` importer (link), checks against ASM history states, `fallback`, final bodies compared → «.ipt import»
- report additions `history`, `parameters` (`records`, `model`, `user`, `outside`, `internal`, `unread`), `expressions` (`translated`, `agree`, `differ`, `not_translated`, `computed`), `features`, `features_with_states`, `counts`, `design`, `design_text`, `replayed` (watchdog), `seconds` {`read`, `import`} → «Options and result of the .ipt import» (last paragraph)
- `imported` lists the bodies after the replay; `feature` the making feature, `feature_name` its name → «Options and result of the .ipt import» (result paragraph, `imported`)
- mitcad#507, mitcad#1741 → dropped: ticket number
- sheet metal: `sheet_rules` (`Sheet rules <style>`, before the first face), `sheet_face`, `sheet_flange`, `sheet_cut` → «Sheet metal and light bulbs of an .ipt history»
- the `.f3d` import's base and edge flanges likewise, open/flat hems as 180-degree flanges, rolled hems past 180 without wall, teardrop/rope/double hems with `hem` form, `core/import/docs/f3d-sheet-metal.md` → «.f3d import with the timeline» (part B1 should hold it; written as HANDOVER)
- mitcad#211, mitcad#1364, mitcad#1378 → dropped: ticket number
- light bulbs: shown/hidden as the browser, `mitcad_ipt::design::SHOWN`, kept where it differs from the default (defaults), `light_bulbs`, `light bulbs: …`, `hidden_by_file`, `hidden_by_default`, `.iam` components copy them → «Sheet metal and light bulbs of an .ipt history»
- mitcad#2649 → dropped: ticket number
- bodies only (`bodies_only`, files without definitions; stage 1): base feature per body (solids, sheet bodies), OCCT → «.ipt import»
- mesh features as mesh bodies (`source` `PmGraphicsSegment#<record>`, `mesh`, `closed`, `triangles`; after the replay) → «.ipt import»
- part without bodies and meshes opens empty with a warning why (none / listed not found) → «.ipt import» (warning texts quoted from the code)
- "(mitcad#1913; bodies that cannot be built are still an error)" → «.ipt import» as the rule with the code's error message; ticket dropped; see B2-decisions.md
- length unit from the part on a document without features (else warning); material from library by name or id, case-insensitive; undo step `Import part.ipt`; a job does not cancel it → «.ipt import»
- options rows `text`, `report_path`, `reference`, `max_relative` (default 1e-6), `deviation`, `bodies_only`, `no_verify`/`no_fallback`/`no_compare`, `time_limit`, `hang_limit`, `dump_path`, `design_path` → «Options and result of the .ipt import» options table
- result: `file`, `design`, `bodies`, report `format`, `part_number`, `material`, `mitcad_material`, `release`, `units`, `unit_code`, `records` (…), `imported` (…), `skipped`, `geometry` (`none`, `not found`), `warnings`, `seconds` {`read`, `build`}, `reference` (all its fields, `pass`) → «Options and result of the .ipt import»
- mitcad#1741, mitcad#1913 in the result → dropped: ticket number
- Tests line (`core.ipt`, `core.model.imports`, `ipt_design_tests.rs`, `core.exchange`, `cli.import_ipt*`, `cli.ipt_design_file`, `ipt.corpus`, link, `tools/ui-import-test.sh`) → «Options and result of the .ipt import» (Tests line)

#### .iam import (old 1642-1796)

- command example, also `import_ipt` with `.iam`, C++ `Document::command` / `Document::import_iam`, stage 4, `core/ffi/src/iam_import.rs`, reader link → «.iam import»
- "(mitcad#60" → dropped: ticket number
- part files once each, own document, stored bodies one base feature (shared shapes) or with `history` design copied (`Document::add_component_copy`); occurrence naming (`part:2`, label) → «.iam import»
- sub-assembly components, each file once → «.iam import»
- placements (cm → mm), hidden, grounded, suppressed (counted) → «.iam import»
- mirroring/scaling placements as copies, warning text, sub-assemblies copied, `copied` counted, checks on the file's placement → «.iam import»
- mitcad#1903 → dropped: ticket number
- file resolution order (`files`, as saved, relative, tail, folder tree, `search_paths`, tie-breaks), chosen file missing warned; `identity` check; missing file → empty component, `Document::set_component_missing_file`, `missing_file` in `components`, kept by the design file, for Locate Missing File, named in report; mirrored copy of missing file not marked → «.iam import»
- mitcad#2658 → dropped: ticket number
- checks: display transform, range box within 1 % of diagonal (≥ 0.05 mm), `box_slack` information, stored centre information only → «.iam import»
- with `history`: failed replay (also hang in every try) → stored bodies (not with `no_fallback`: fails); no design history / `replayed` false → stored bodies; watchdog items (`hangs`); outcome in the file's `part` → «.iam import»
- mitcad#507 → dropped: ticket number
- progress: files resolved first; `MITCAD_IMPORT_TRACE` lines (both formats), `<m>`, item traces between → «.iam import»
- length unit of the assembly on a document without features; undo step `Import assembly.iam`; a job does not cancel it → «.iam import»
- options rows `text`, `report_path`, `search_paths` (`search` alias), `files`, `list_files`, `history`, `no_verify`/`no_fallback`/`no_compare`/`time_limit`/`hang_limit` → «.iam import» options table (`search` wording: see B2-decisions.md)
- result: `file`, `occurrences`; report `format`, `release`, `units`, `unit_code`, `occurrences` counts (incl. `copied`, `not_rigid`), `parts` counts (incl. `copied_after_replay`, `without_geometry`, `without_geometry_reported`, `bodies_not_found`), `history`, `light_bulbs` (all fields), `assemblies`, `resolution`, `files` (all fields, `found` / `found_by` values, `translation`, `part` with all fields and `reason` values), `display`, `boxes`, `centers`, `pass`, `occurrence_list`, `warnings`, `seconds` → «.iam import» result paragraph
- mitcad#1913, mitcad#2658, mitcad#2709 in the result → dropped: ticket number
- Tests line (`core.ipt`, `core.model`, `cli.iam_files`, `cli.import_iam`, `cli.info_iam`, `cli.import_ipt_iam`, history tests and `MITCAD_TEST_IAM_REPLAY_FAIL`, mirrored tests, converted/listed tests, `iam.corpus` link) → «.iam import» (Tests line before «Sub-assemblies nested deeply»)

#### Missing files of an .iam import (old 1797-1821)

- "mitcad#2658" → dropped: ticket number
- `core/ffi/src/iam_import.rs`; `list_files` result (`file`, `format`, `missing`, `warnings`, `files` with fields, `occurrences` at most 50); sub-assemblies followed; Missing Files dialog (app/COMMANDS.md) → «Missing files of an .iam import»
- `locate_missing_file` example, `saved` alternative, `history` and part options; fills part or assembly; clears mark; undo step `Locate Missing File <name>`, taken back whole on failure; refusals; result fields → «Missing files of an .iam import»
- Tests (`core.model.assembly` `missing_file_tests`, `cli.import_iam_list_files`, `cli.import_iam_search_paths`, `cli.import_iam_files`, `cli.import_iam_locate`, `cli.info_iam_located`) → «Missing files of an .iam import»

#### Deep assemblies import on a stack of their own (mitcad#4325) (old 5554-5593)

- heading's ticket number → dropped: ticket number
- recursion (`iam_import.rs`), 32 levels, deeper → empty component, warning `sub-assemblies nested too deeply`, import goes on; part at the bottom on top of every level's frames → «Sub-assemblies nested deeply»
- main thread stack 1 MiB on Windows, 8 MiB on Linux and macOS → «Sub-assemblies nested deeply»
- a converted assembly with a part ten sub-assemblies deep overflowed it, process ended (EXCEPTION_STACK_OVERFLOW), assembly lost → dropped: fixed bug without a current rule (the crash; the rule "too little for that depth, so a 64 MiB thread" kept)
- the crash stack's shape (five frames, frames alternating eleven and ten times, occurrence path) → dropped: history (crash analysis)
- 64 MiB thread (`assembly_stack.rs`, `on_assembly_stack`), whatever thread calls, caller waits; covered calls `import_iam`, `import_ipt` with `.iam`, `Document::import_iam`, Missing Files listing, `locate_missing_file` → «Sub-assemblies nested deeply» (also a line in «Missing files of an .iam import»)
- `import_sldprt` (`.sldasm` sub-assemblies, `place_all` → `fill` → `follow`, same depth limit) → «Sub-assemblies nested deeply» (mention with link) and «.sldprt and .sldasm import» (part C2 should hold it; written as HANDOVER, with the `.sldasm` warning text from the code, see B2-decisions.md)
- imports started on that thread run there; each part's replay keeps its own thread with the full import stack → «Sub-assemblies nested deeply»
- no 64/16/8 MiB thread → caller's thread ("as before" dropped) → «Sub-assemblies nested deeply»
- depth limit, reports, Stop, Cancel, hang watchdog, listings' results "unchanged" → «Sub-assemblies nested deeply» as "the same on whichever thread it runs"
- "Now" → dropped: history (wording)
- Tests `cli.import_iam_nested`, `cli.import_iam_nested_list_files`, cmake link, chain of 41 assemblies, `write_nested_assemblies`, written by `cli.iam_files`, 1 MiB stack (shell limit / Windows default), 33 levels placed, warning below, part replayed at the deepest → «Sub-assemblies nested deeply» (its Tests line)

## Part C1

#### IFC import (old 1822-1925)

- `import_ifc` command, `path`, C++ `Document::command` / `Document::import_ifc(path, json)` → «IFC import»
- "(mitcad#273)" → dropped: ticket number
- IFC2X3, IFC4, IFC4X3; `.ifc` or `.ifczip` → «IFC import»
- reader core/ifc link, `core/import-ifc/` (generic over kernel, mock kernel), `core/ffi/src/ifc_import.rs` → «IFC import»
- Structure: sites, buildings, storeys, facilities (IFC4X3 bridges, roads, railways, parts) as components, named, placed; storey plane `<storey> level`; grid axes `<grid> <tag>`; spaces, annotations, ports, structural analysis model, virtual elements not imported → «IFC import»
- Elements: representation order `Body`/`Facetation`/other 3D/`Box`; target component; one command per element (`Document::add_features_with`) → «IFC import»
- swept solids and CSG as features (profile sketch, extrusion, slanted sweep `orientation: parallel`, revolve, ruled lofts, directrix sweep, pipe; blocks/cylinders/cones/spheres) → «IFC import»
- booleans (operation or `combine`; half space `cut`; polygonally bounded) → «IFC import»
- breps via `Kernel::boundary_body`, solids where shells close; face sets via `Kernel::triangle_body`; non-planar swept disks as kernel pipe base feature → «IFC import»
- openings (IfcRelVoidsElement) cut from solid bodies; mesh bodies not cut → «IFC import»
- Types: rigid use without openings = one component, occurrences; other uses copy items; scale/mirror applied; non-uniform scale → ellipses / rational B-splines; revolutions and curved brep faces uniform only → «IFC import»
- Names `<name> <GlobalId>`, ` (2)`; surface style colour → appearance per colour and transparency → «IFC import»
- Units: mm, radians; empty document takes file's unit (`mm`, `cm`, `m`, `ft`, `in`) → «IFC import»
- Report outcomes (`parametric`, `stored`, `mesh`, `mixed`, `occurrence`, `partial`, `component`, `axes`, `cut`, `not_imported`, `failed`); volume vs `NetVolume`/`GrossVolume`, 1e-3 relative; import note / suppressed placeholder, link → «IFC import»
- Memory guard stops before next element; remaining not imported (`low_memory`) → «IFC import»
- "(mitcad#80)" → dropped: ticket number
- One undo step `Import building.ifc`; a job does not cancel it → «IFC import»
- options rows `text`, `report_path`, `openings`, `occurrences`, `memory_limit` → «IFC import» options table
- result fields (`file`, `products`, `bodies`, `report` and all its fields through `text_report`) → «IFC import»
- Tests `core.ifc`, `core.import` (`ifc::`), `core.model` (`add_features_with`), `cli.ifc_file`, `cli.import_ifc`, `cli.info_ifc`, `ifc.corpus` (tools/cli/ifc-corpus.cmake, `MITCAD_IFC_CORPUS`, faceted twins) → «IFC import»

#### .rvt import (old 1926-2131)

- `import_rvt` command, C++ `Document::command` / `Document::import_rvt(path, json)`; `core/ffi/src/rvt_import.rs`, `mitcad_import_rvt`, reader core/rvt → «.rvt import»
- "(mitcad#274, mitcad#275, mitcad#333)" and other ticket numbers in the section (348, 345, 333, 385, 924, 80, 413, 4561) → dropped: ticket number
- `.rte` likewise; `.rfa`/`.rft` metadata and report only → «.rvt import»
- "(its forms are a later ticket)" → dropped: history (rewritten as the rule "its forms are not imported")
- One component per level, lowest first, `Elements` without levels; plane `<level> level`; grids `Grid <name>` on root; arc grid as sketch → «.rvt import» / #### Levels, grids and the elements' levels
- Walls, floors (pads), roofs, columns, beams, monolithic stair runs from parameters (footprint/boundary/roof/section/run details), insert cuts, cutting elements; bodies `Family:Type:Id`; material appearance → #### Elements built as features
- "one command per element (`mitcad_import_rvt::plan`)" → #### Elements built as features (contradiction settled: planned per element, built in batches of 64; see decisions)
- Attached walls: follows lower/upper surface, prism and half-space cuts, note `its top follows roof 44's lower surface (2 slopes)`, cut fixed, not-applied cases and note `its top's attachment to … is not applied: …`, both-way height check against stored box → #### Walls attached to roofs and floors
- Openings: cut by type cut loops / void geometry / reference IFC opening (`mitcad_import_rvt::reference_openings`); rectangular wall opening; `insert 47 is not cut: …`; which fallbacks hold openings; `walls' openings: N cut, M missing (…)`; `openings_cut`, `openings_missing`, `openings_missing_lines`; insert's own line; trims counted → #### Openings in walls
- Checks against `reference_ifc` / `<name>.ifc` next to project unless `no_reference_ifc`, GlobalId from creation episode, volume 1 %, box 5 mm; else stored box 5 mm; failing element undone, reason on line → #### Elements built as features
- Every other element as body of `<level> elements`, fallback order 1-4 (kept-geometry mesh with 5 mm / 1 % / tenth of extent; reference bodies; saved mesh; box with 0.01 ft; hidden unless structural, list) → #### Elements as meshes and boxes
- report line says which, box's line why; feet → mm → #### Elements as meshes and boxes / #### Levels, grids and the elements' levels
- Groups (`ElementGroup`, definitions placed nowhere, `group_copies`, group's level) → #### Groups, linked models and what is left out
- Built as features too: ceilings, curtain panels, mullions (trimmed ends), stair runs (spiral), landings, wall sweeps, slab edges, fascias, gutters, rails (spiral rail helix, mitred ends, cut by joined sweeps); curtain walls and railings `parts`, `curtain_walls`, `railings`; balusters and posts as family instances; link to core/rvt README anchor → #### Elements built as features
- batch of 64 elements per command; failing element left out of batch → #### Elements built as features (Batches)
- Element's level resolution; `by_elevation` → #### Levels, grids and the elements' levels
- Links: `RvtLinkInstance` component `<file> : <instance>`, search order (`link_files`, next to project, stored relative path, `link_folder`), own links not followed, bare file name / stored path below project folder only (no root, drive, `..`), empty component when not found, linked IFC from `<name>.ifc.RVT` else IFC import, application asks (`list_links`), command line never → #### Groups, linked models and what is left out
- Left out by reason (`left_out`) list → #### Groups, linked models and what is left out
- Memory guard watches reading and building, `memory_low`, warning → #### Groups, linked models and what is left out
- Base feature import note (yellow badge, link, meshes, boxes, hidden boxes, report says why) → #### Elements as meshes and boxes
- One undo step `Import project.rvt`; job does not cancel → #### Groups, linked models and what is left out (end of the subsections, before the result)
- options rows `text`, `report_path`, `report_only`, `reference_ifc`, `no_reference_ifc`, `link_files`, `link_folder`, `list_links` (with "lists them once"), `mesh_only`, `elements` (checking a few elements of a large project) → «.rvt import» options table
- result fields (`file`, `design`, `bodies`, `report` and all its fields incl. `import` sub-fields, `times` with its 16 steps and `TIME_STEPS`, `rvt.corpus` prints them, `elements` lines and outcomes, `warnings`, `seconds`) → #### The .rvt import's result
- Tests `core/rvt` (`core.rvt`, `MITCAD_RVT_CORPUS`), `core/import-rvt/src` (mock kernel test project, placed type mesh, house variant with gable roof, door opening, window type that cannot cut), `core.exchange` (`core/tests/test_exchange.cpp`), `cli.import_rvt`, `cli.import_rfa`, `cli.import_rvt_building`, `rvt.corpus`, `tools/ui-rvt-import-test.sh` → #### The .rvt import's result (Tests line)

#### .solidcraft import (old 2132-2255)

- `import_solidcraft` command; bridge document command like `import_fcstd`; `mitcad-cli import-solidcraft`, File › Open and Import, MCP `document_open`; with history; `core/solidcraft`, `mitcad_import::solidcraft`, `core/ffi/src/solidcraft_import.rs` → «.solidcraft import»
- "(mitcad#450)" and other ticket numbers (455, 4191, 2175, 1622, 1331, 1994, 2153, 2157) → dropped: ticket number
- options rows `text`, `report_path`, `expected` (all its keys, tolerances, `solidcraft-cli eval`, `"scope": "root"`), `set_parameters` → «.solidcraft import» options table
- result fields (`file`, `design`, `format`, `items`, `bodies`, `counts`, `report` contents incl. links, bodies measured, appearances, kinds without counterpart, notes, `check`) → «.solidcraft import»
- "`.sc`, as SolidCraft saves designs now" → «.solidcraft import» (rewritten as "the extension SolidCraft saves designs with"; "now" dropped: history)
- `.sc` detection by `format` within 64 KiB, container; refusal "Not a SolidCraft design: …" with reasons; File › Open, Import, drag and drop, system open refuse via `solidcraft_file_check` → «.solidcraft import»
- Formats up to 63, SolidCraft 0.45.0's, `format_pending`, upgrade steps `third_party/solidcraft/format.rs`; newer designs warning, `notices`, report `newer` fields; placeholders and left-out sections; drawing refused; container `solidcraft-container/1` with STEP and mesh blobs → «.solidcraft import»
- Parameters: names, `_` suffix, expressions via `mitcad_solidcraft::expr` (translated functions list), slot parameters (`d3 = height`), function-of slots, `d<n>` names → «.solidcraft import»
- References: persistent names (list), pick choosing, pick point 0.05 mm; body names, `<name> (k)`, ordering → «.solidcraft import»
- 3D curves and frame members: `spatial_sketch`, `<name> 3D`, ends meet, format 58 `sketch3d` relations, earlier designs fixed; `pipe` per line or `along_path` plane + section + `sweep`; body names; details link → «.solidcraft import»
- Colours: appearances of bodies, faces, components; naming incl. `Custom(204,51,51)`, `Custom(210,226,240,0.35)`, ` (2)`; body/component/face rules, 5 % nearness, topological name; no default colour; physical materials not mapped; report notes; part of the undo step → «.solidcraft import»
- What maps to what (docs link); unmapped and failed → suppressed `placeholder` with import note, link → «.solidcraft import»
- Tests `core.solidcraft` (`tests/read/sc_extension.rs`), `core.import-solidcraft` (`tests/import/sc_extension.rs`, `src/frames_tests.rs`, `src/appearances_tests.rs`), `core.import` (`solidcraft::tests`), `cli.import_solidcraft` (`tools/cli/solidcraft-test.cmake`, designs, parameter change, `frame-members` rail, container, MCP open), `solidcraft.corpus` (`MITCAD_SOLIDCRAFT_CORPUS`), `cli.solidcraft_pipe_network_reported` (cmake file, `MITCAD_MITCAD_REPORTED`, 3D sketches, pipes, parametric, valid, skipped without file), `tools/ui-import-test.sh` → «.solidcraft import» Tests line
- "GitHub #526's reduced pipe network" → «.solidcraft import» Tests line as "a user's reduced pipe network"; "#526" dropped: ticket number

#### ## The `.sc` import's offset outlines (mitcad#3985) (old 3827-3848)

- heading's "(mitcad#3985)" → dropped: ticket number
- "On top of the sketch offsets of mitcad#3980" → dropped: history / ticket number (the fact kept: sketch offsets as `offsets` records of the sketch definition, distance the file's parameter → #### Offset outlines in SolidCraft sketches)
- offset outline with corner roles (`topology`, none retired) read as an offset; closed outline → `offsets` record with `results` the roles' curves; outline that lost a corner arc left out with reason → #### Offset outlines in SolidCraft sketches
- profile selected by offset outline (`offset_boundaries`) = region it bounds (smallest region whose outer loop holds its curves) → #### Offset outlines in SolidCraft sketches
- sketch refused by solver retried without offsets, reason in record → #### Offset outlines in SolidCraft sketches
- docs `core/import-solidcraft/docs/solidcraft.md` (Sketch offsets) → #### Offset outlines in SolidCraft sketches
- Code `sketch_offsets.rs`, `sketch.rs` (`profiles`, retry in `sketch`) → #### Offset outlines in SolidCraft sketches
- Tests `sketch_offsets_tests`, design `sketch-offset-band.solidcraft.json` (ctest `solidcraft.designs`) → «.solidcraft import» Tests line

## Part C2

#### .dwg import (old 2256-2313)

- `import_dwg` command, `Document::command`, `Document::import_dwg(path, json)` for the report alone → «.dwg import»
- 3D content of `.dwg`, R13 to R2018; `core/ffi/src/dwg_import.rs`, reader core/dwg link → «.dwg import»
- ticket number of the import → dropped: ticket number
- bodies only, a drawing keeps no history → «.dwg import»
- Bodies: 3D solids/bodies/regions/surfaces with B-rep data via `.f3d` reader's ASM code and the imports' B-rep builder, one body per body of the record; 3D faces one mesh body per block, layer and colour; polyface/polygon/subdivision meshes (control mesh) a mesh body each → «.dwg import»
- coordinates scaled to mm by `$INSUNITS`; none: mm assumed with a warning → «.dwg import»
- Components: named block with 3D content a component, occurrence per insert (`MINSERT` per cell), nested blocks; anonymous blocks and non-rigid inserts copied, moved by `Kernel::transform_shape`; self-inserting block left out with a warning → «.dwg import»
- Features: `Layer <name>` / `<component> layer <name>`, source `<file>, layer <name>`; bodies `Solid n`, `Mesh n`, block's name for one body; colour by entity, layer, inserting entity (`BYBLOCK`, first insert's) → «.dwg import»
- drawing's units become the document's when empty; one undo step → «.dwg import»
- Options `text`, `report_path`, `expect` with `length_mm`, `chord_distance_mm`, `tube_diameter_mm`, `tube_wall_mm`, `mass_kg`/`density_kg_m3` (2700), `volume_mm3`, `solids`, `components` → «.dwg import»
- other checks: every body built and valid, every 3D entity taken, 3D entities gave bodies, bodies within extents (empty when never computed) → «.dwg import»
- Report fields `version` … `warnings` (all listed) → «.dwg import»
- result `file`, `bodies`, `components`, `report` → «.dwg import»
- Tests `core.dwg`, `cli.import_dwg_<version>`, `dwg.corpus` (`MITCAD_DWG_CORPUS`) → «.dwg import»

#### .3dm import (old 2314-2415)

- `import_3dm` command, `Document::command`, `Document::import_3dm` → «.3dm import»
- versions 5 to 8; `core/ffi/src/import_3dm.rs`, core/3dm link → «.3dm import»
- ticket numbers (1715, 1757 in text) → dropped: ticket number
- bodies only, no feature history; SubD becomes editable Form → «.3dm import»
- Bodies: B-reps, extrusions (segment side faces, caps), untrimmed NURBS and plane surfaces via neutral B-rep model; meshes as mesh bodies; render mesh fallback with warning (`render_mesh_fallbacks`); units to mm, no unit mm assumed → «.3dm import»
- Components: blocks, occurrences per instance, nested; non-rigid copied (`Kernel::transform_shape`); block definitions from version 6, older instances left out with warning; block inside itself left out (`a block placed inside itself`); limits 10,000 instances, 100,000 bodies → «.3dm import»
- Features: `Layer <path>` (`Parent::Child`), `<component> layer <path>`, source; body names; colours (own, layer, instance); black leaves MitCad's colour; unit (mm, cm, m, in, ft) becomes document's when empty; one undo step → «.3dm import»
- SubD objects: Form link (other topic anchor kept), naming `Form1`, cage = control net level 0 in mm, file's ids, counter-clockwise faces, creases, sharpness (v8, mean with warning), corners; vertices on no face left out with warning; no cage → `not_built`; not carried: symmetry, subdivided levels, per-face texture/material/colour, sector rules (Catmull-Clark limit); scaled/mirrored instance moves a cage copy; edited by `form.*` → «.3dm import»
- Left out: hidden objects/layers, curves, points, annotations, other classes (`design` true, no notice), unreadable objects (warning per kind); refused file (not .3dm, version before 2) an error; damaged object left out, rest imported → «.3dm import»
- Options `text`, `report_path` → «.3dm import»
- Report fields `format` … `notices`, result `file`, `bodies`, `components`, `notices`, `report` → «.3dm import»
- Words, not places: messages in words naming object by name, block, layer; examples; SubD note form; translated whole messages; kind by message; never index/offset/typecode/class id; `warning_details` with `detail` example; `not_built` `object`; log `import: .3dm: …` → «.3dm import»
- "(mitcad#3077)" → dropped: ticket number
- Tests `core.3dm`, `cli.import_3dm`, `cli.import_3dm_block_in_itself`, `3dm.corpus` (index.tsv, SubD model as editable Form), `cli.render_3dm_plane_surfaces` (plane surfaces facing up, lit from above), `cli.import_3dm_subd`, `cli.import_3dm_subd_edit` → «.3dm import»
- test ticket numbers 1810, 1738, 1757 → dropped: ticket number

#### glTF import (old 2416-2531)

- `import_file` with `.glb`/`.gltf`, glTF 2.0, embedded or beside buffers/images; reader core/gltf, `gltf_import.rs`; `triangle_body`, `textured_triangle_body` for texture coordinates; no history → «glTF import»
- ticket numbers 1826, 1862, 1874, 3712 → dropped: ticket number
- Components: node with children a component (names, `Node <n>`), occurrences; same subtrees one component; scaling/shearing/mirroring node no component (warning); single root without mesh is the design itself → «glTF import»
- Bodies: mesh body per node, per material `<node> (<material>)`; merged corners; mirrored turned to face out; base features per component and one in the component imported into (`name`) → «glTF import»
- texture coordinates kept (`texCoord`, `TEXCOORD_0`, `KHR_texture_transform`, v turned), seams; UV nodes in B-rep data and result store; kept by Move, Scale (non-uniform too), Mirror, patterns → «glTF import» (bullet "Texture coordinates")
- Units and axes: metres to mm, `unit_mm` not read, Y up to Z up ((x, -z, y)), root placement turned → «glTF import»
- Appearances: per material, naming, base colour sRGB, metalness, roughness, BLEND opacity, emission, transmission, IOR; base colour image texture, normal, occlusion (`red`), metalness/roughness image (`roughness` `green`, `metalness` `blue`), Texture map sets link; projection `uv` else `box`; factors; `factor` with map; `tint` (not white, sRGB); material without base colour image has no texture (warning); bodies keep base colour → «glTF import»
- Wrap: new component by default, link to Imports into a component of their own (new anchor), `file_structure` `wrap` true → «glTF import»
- Result fields; warnings list with message examples; one undo step `Import robot.glb`; failed import leaves nothing; refusal messages; log `import: glTF: …` → «glTF import»
- Untrusted files: checks, folder-only side files, 50 million triangles, 64 deep → «glTF import»
- query `gltf_file` and its fields (`generator`, `nodes` …, `note_details`) → «glTF import»
- Tests `core.gltf`, `gltf_tests`, `gltf_import.rs` unit tests, `cli.import_gltf` (`gltf_sample.json`), `tools/ui-gltf-test.sh`, `gltf.corpus` (`MITCAD_GLTF_CORPUS`, development.md link) → «glTF import»

#### .serp import (old 2532-2604)

- `import_file` with `.serp`, versions 1 to 9, forms; core/serp, `serp_import.rs`; bodies without history → «.serp import»
- ticket numbers 1870, 3077 → dropped: ticket number
- Bodies: B-rep via `import_brep`, meshes via `triangle_body`; names, colours; one base feature (`source`, `name`) → «.serp import»
- Layers: folders of the Bodies folder (link kept), hidden objects/layers come in hidden → «.serp import»
- Blocks: components, occurrences, `Kernel::rigid_copies` within 0.01 mm; non-copies and hidden as bodies (warning counts); unplaced block left out (warning) → «.serp import»
- Units: mm, cm, m, in, ft; `unit_mm` not read; design unit when no features; unknown/missing unit mm (warning for unknown) → «.serp import»
- Left out: kinds with counting warnings and examples; one whole message for one and several; unreadable object warning and log `import: .serp: …`; invalid body kept with warning → «.serp import»
- Refused: newer version message, not .serp/damaged container, no solids/surfaces/meshes message → «.serp import»
- Wrap, Result, one undo step `Import vase.serp`, failed import leaves nothing → «.serp import»
- Tests `core.serp`, `serp_tests`, `cli.import_serp` (`serp-test-file`, `serp_sample.json`), `cli.import_serp_newer`, `tools/ui-serp-test.sh`, `serp.corpus` (development.md link) → «.serp import»

#### 3MF import (old 2605-2674)

- `import_file` with `.3mf`: core specification and Production extension (`p:path`, `3D/Objects/object_1.model`); `mitcad_3mf::read_for_import`, `threemf_import.rs`, `triangle_body`; no history; print settings left alone (Import from Slicer, Print profiles link) → «3MF import»
- ticket number 2156 → dropped: ticket number
- Bodies: naming from `name`, `Metadata/model_settings.config`, `Metadata/Slic3r_PE_model.config`, `Object <id>`; once-placed parts moved into place, one base feature → «3MF import»
- Components: parts placed more than once, base feature of its own, occurrences; non-rigid placements as moved bodies (warning) → «3MF import»
- Units list; `unit_mm` not read → «3MF import»
- Appearances from `basematerials`, `3MF color #RRGGBB`, bodies keep colour → «3MF import»
- Open meshes: warning message, Convert Mesh refuses later; triangles using a vertex twice left out (warning) → «3MF import»
- Refusals with messages and cases → «3MF import»
- Wrap not by default, `wrap` true → «3MF import»
- Result, one undo step `Import plate.3mf`, nothing stays of a failed import → «3MF import»
- Tests `core.3mf`, `threemf_import_2156_tests` (file path kept), `3mf.corpus`, `tools/ui-3mf-import-test.sh`, `app.ui-windows-3mf-import` → «3MF import»

#### .sldprt and .sldasm import (mitcad#2929) (old 3917-3993)

- `import_sldprt` command, `Document::command`, `Document::import_sldprt`; `.sldprt` bodies or `.sldasm` components; `core/ffi/src/sldprt_import.rs`; readers core/sldprt, core/xt → «.sldprt and .sldasm import»
- heading ticket number → dropped: ticket number
- "Geometry and assembly structure only: the parts' feature history is not read yet (mitcad#2930)" → dropped: history (superseded: history is read; see decisions) — the current rule written as «.sldprt and .sldasm import» intro and «.sldprt feature history»
- A part: configuration (active or `configuration`, name or number), XT data, B-rep builder, base feature named after file, source `<file>, <configuration>`, body names, colours, face appearances, one undo step → «.sldprt and .sldasm import»
- An assembly: components per part file and configuration, sub-assemblies, occurrences (metres to mm; non-rigid at origin with warning), suppressed left out, hidden hidden, virtual left out with warning, one undo step → «.sldprt and .sldasm import»
- Referenced files: search order, `files`, `search_paths`; missing → empty component with saved path (as `.iam`, link to «.iam import»); "mitcad#2658" → dropped: ticket number; `list_files` fields → «.sldprt and .sldasm import»
- Checks: part (bodies stored, built, valid, box holds geometry 1 % / 0.05 mm); assembly (no file missing/failed, boxes `compared`, `agree`) → «.sldprt and .sldasm import»
- Report fields part / assembly / both; result `file`, `format`, `notices`, `report` → «.sldprt and .sldasm import»
- Options `text`, `report_path`, `configuration`, `search_paths` (`search`), `files`, `list_files` → «.sldprt and .sldasm import»
- CLI `mitcad-cli import-sldprt …`, `--write-test <folder>` (`sldprt_write_test_files`) → «.sldprt and .sldasm import»
- Tests `core.xt`, `core.sldprt`, `cli.import_sldprt_*`, `sldprt.corpus.1` to `.24` (shards, time limit, `MITCAD_SLDPRT_MIN_PASS`) → «.sldprt and .sldasm import»

#### .sldprt feature history (mitcad#2930) (old 3994-4079)

- heading ticket number, link anchor with ticket → dropped: ticket number (link to «.sldprt and .sldasm import» section itself replaced by the subsection's place)
- reads `Contents/Config-<id>-ResolvedFeatures` with `mitcad_sldprt::history` into the design dump, replays as `.f3d` (`core/ffi/src/sldprt_history.rs`) → «.sldprt and .sldasm import» (#### .sldprt feature history)
- Translated: sketches (points, lines, arcs, circles; "no constraints or dimensions yet" → written as "are not read"), extrusions (adding/cutting, blind, mid-plane, through all, normal/against, reverse flag), revolutions (angle, axis rules), on the sketch right before → «.sldprt feature history»
- "up to a face, a vertex or the next face not yet; a second side not yet" → «.sldprt feature history», settled from code (translated; only first side taken) — see decisions
- Hole wizard holes (types, sizes, drill angle, blind; centres on stored cylinders; into the sketch's face; on a cylinder: sketch plane, construction plane) → «.sldprt feature history»
- Fillets of one radius / chamfers of one distance on straight edges between planar faces, edges from stored bodies (tangent cylinder; planar strip), shared-size rule → «.sldprt feature history» (generalised to "fillets and chamfers", shared-size rule qualified, README link for the full rules; see decisions)
- sketches on plane or face; centre lines construction except revolution axis closing the profile → «.sldprt feature history»
- When it is replayed: every body-changing feature translated; list of features that change no body → «.sldprt feature history»
- "Any other feature (fillet, chamfer, hole, pattern, mirror, shell, draft, …) is listed as not translated yet" → «.sldprt feature history», rewritten as the rule without the wrong examples (see decisions)
- Kept only when it gives the stored bodies: last state; match criteria (tolerance, volumes 1e-6), no other body, no fallback; else undone, warning `the feature history is not used: …`; reasons and messages; `not_used_warning` → «.sldprt feature history»
- "(mitcad#4551)" → dropped: ticket number
- Report `report.history` fields; text report line; Import Report summary (history kept or why not, features by kind, up to ten not translated) → «.sldprt feature history»
- Classes of the tree's nodes: default names (English, Spanish, French, Russian), names alike (`Эскиз1`, `Эскиз6`), only one class possible → «.sldprt feature history»
- "a part with Russian default names had 84 nodes of an unknown type" → dropped: fixed bug without a current rule (the story; the rule is kept)
- Option `no_history` → «.sldprt feature history» and options list of «.sldprt and .sldasm import»
- Tests `core.sldprt` `history::tests` (list; "older and newer layout" → "both layouts"), `history_corpus` (ignored, over twenty minutes, `sldprt.corpus_reads.1` to `.12`, twelve shards, full check only) → «.sldprt feature history»

#### .sldasm mates as joints (mitcad#2930) (old 4080-4156)

- heading ticket number, link anchor with ticket, "mitcad#4444" → dropped: ticket number
- mates into joints after placing; `core/import-sldprt/src/mates.rs`, any kernel, unit tests in `core.import-sldprt`; reader `mitcad_sldprt::mates`, README link → «.sldprt and .sldasm import» (#### .sldasm mates as joints)
- root's and sub-assemblies' joints; Locate Missing File gives mates too → «.sldasm mates as joints»
- The sides: placement and name, chain of instance names, identity component ahead of the assembly's planes, assembly's own geometry; told apart by faces; suppressed listed; one pair of different occurrences, width mate two sides each → «.sldasm mates as joints»
- What a mate ties: geometry kinds, one-sided default plane (`Front Plane@<component>`, `Front@<component>`), list of mate kinds, 0.01 mm, kinds not mapped → «.sldasm mates as joints»
- One joint per pair: kinds list, planar with `rz` held (0 and 0), other sets not mapped, naming `Concentric1 + Coincident1` → «.sldasm mates as joints»
- Frames on faces: id attribute, point inside, `frame_override.relative`, `nearest`, `offset`, cylindrical/conical frames, `angle`/`offset`/`flip`, follows later edits; fixed plane (`"type": "plane"`); failing joint taken back → «.sldasm mates as joints»
- Report `report.mates` fields; text report line and per-mate lines → «.sldasm mates as joints»
- Not read: suppression and alignment flag, fixed components (none grounded) → «.sldasm mates as joints»
- Tests `core.sldprt` (`mates_read_with_their_kinds_placements_and_geometry`, `mates_corpus`), "`mitcad-ffi-bridges` unit tests" → named `core.import-sldprt` (see decisions), `cli.import_sldprt_mates` (`Mated.SLDASM` cases) → «.sldasm mates as joints»

## Part D1

#### # Import and export (old 1-4)

- title `# Import and export` → title (assembler)
- intro "The model API reference of file formats, imports, meshes, point clouds and exports. README.md lists every topic file." → title (assembler)

#### ## Feature definitions (old 5-6)

- the context heading → «Feature definitions» (line only)

#### ### Mesh bodies in surface operations (old 7-44)

- what a mesh body is (STL, OBJ, IFC face sets, other imported meshes; `kind` `mesh` in `bodies`); no surfaces for intersect/offset/round → «Mesh bodies in surface operations»
- mitcad#399, mitcad#392 → dropped: ticket number
- OCCT's boolean read a face's null surface and crashed on Windows → dropped: fixed bug without a current rule (the crash story; the rule "features refuse before the kernel" kept)
- features refuse before the kernel (`features/surface_bodies.rs`), error example `body F5.b0 (from Base1) is a mesh body …` → «Mesh bodies in surface operations»
- bullet "Refused where a feature names it" (full list of features and face uses) → «Mesh bodies in surface operations»
- bullet "Left out where an operation takes all bodies" → «Mesh bodies in surface operations»
- bullet "Taken as they are" (moves … Section Analysis cutting their triangles, export) → «Mesh bodies in surface operations» (mitcad#392 dropped: ticket number)
- geometry facade `detail::require_surfaces`, its operation list, message `join: a mesh body …` → «Mesh bodies in surface operations»
- tool contacts take a mesh body as apart; mesh face's `face_geometry` `mesh`; sketch section of a mesh face an error; `mesh_section` instead, link → «Mesh bodies in surface operations» (link retargeted to «Mesh sections into sketches»)

#### ## Faceted solid: common mesh faults accepted, refusals in words (mitcad#3085) (old 3243-3264)

- ticket number in heading → dropped: ticket number
- Faceted solid = `mesh_convert` with `"mode": "faceted"`, link → «Faceted solid» (the section itself)
- three faults accepted: triangles written twice (one stays) → «Faceted solid» (Duplicates bullet)
- wall of no thickness left out, parts joined → «Faceted solid» (Duplicates bullet)
- slivers of no area within the weld tolerance left out, neighbours split → «Faceted solid» (Slivers bullet)
- closed shell inside another is a cavity; hollow part converts into one solid that exports to STEP; crossing shells refused → «Faceted solid» (Cavities bullet)
- open mesh refused saying it is open (`the mesh is open (it has holes) …`), non-manifold with hint at the weld distance → «Faceted solid» (Closed and manifold bullet)
- invalid solid refused with the checker's findings in words (`Kernel::validity_problems`, `<sub-shape kind> <problem>` keys, `features/mesh_convert/validity.rs`) → «Faceted solid» (Refusals in words bullet)
- `boundary::BoundaryBody` has `cavities` (`[cavity, outer]` shell indices), OCCT kernel builds one solid per outer shell with its cavities → «Faceted solid» (Cavities bullet)
- Tests: `faceted_tests.rs` (`core.model`), `cli.mesh_convert_faceted` → dropped: duplicate of «### Faceted solid (mitcad#1082)» fact (same tests listed there; kept in «Faceted solid» Tests)

#### ## Faceted solid: faces that do not close, refused in words (mitcad#3166) (old 3266-3286)

- ticket numbers (heading, mitcad#3085 reference) → dropped: ticket number
- planar faces the builder (`Kernel::boundary_body`) does not build into a closed solid refused with why in words, no face/edge numbers; message `the 120 planar faces … no geometry was converted` → «Faceted solid» (Refusals in words bullet)
- reasons = checker's findings (`Kernel::validity_problems`) and builder's notes (`face <n>: …`, `edge <n>: …`, `curve <n>: …`, `surface <n>: …`), each phrase once, `validity.rs`, `notes_in_words` → «Faceted solid» (Refusals in words bullet)
- builder's first note is the failure's detail for agents only (`FeatureError::detail`, `… (the geometry kernel's first note: face 12: …)`) → «Faceted solid» (Refusals in words bullet)
- Tests: `faces_that_do_not_close_are_refused_in_words`, `builder_notes_are_said_in_words`, mock kernel's `boundary_left_out` → «Faceted solid» Tests

#### ## Mesh triangles picked one by one (mitcad#3366): the mesh_triangles query (old 3398-3431)

- ticket number in heading → dropped: ticket number
- two JSON examples (`point`, `triangles`) → «Mesh queries: mesh_stats, mesh_triangles»
- numbering as `mesh_remove`'s `triangles` (joined mesh, stored order, triangles without three corners left out) → «Mesh queries: mesh_stats, mesh_triangles» (also referred to in «Remove Region: mesh_remove»)
- `point` in the body's component coordinates, nearest triangle with `distance` (mm); `triangles` those numbers, a number past the end left out; one of the two, not both → «Mesh queries: mesh_stats, mesh_triangles» (table row and prose)
- result `body`, `count`, `triangles` [{`triangle`, `corners`, `distance` with `point` only}], empty for a mesh without triangles; refused for a non-mesh body → «Mesh queries: mesh_stats, mesh_triangles» table row
- code `core/model-api/src/mesh_tools.rs`, `mitcad_model::mesh_tools::region::triangle_at` → «Mesh queries: mesh_stats, mesh_triangles»
- Remove Region panel's Select With Triangles asks it per click, sends `mesh_remove`'s `triangles` (app/COMMANDS.md, "Remove Region's Triangles") → «Mesh queries: mesh_stats, mesh_triangles» (pointer in «Remove Region: mesh_remove»)
- "the feature itself is unchanged" → dropped: history (comparison with an earlier state)
- Tests: `mesh_triangles_by_a_point_and_by_numbers` (model-api) → «Mesh queries: mesh_stats, mesh_triangles»; `a_click_names_its_triangle_and_picked_triangles_go_by_number` (clicks in a noisy box, two removed by number, filled) → «Remove Region: mesh_remove» Tests (named again in «Mesh queries» Tests)

#### ## Convert Mesh (old 4184-4261)

- mitcad#462, mitcad#1082 → dropped: ticket number
- `features/mesh_convert.rs`, adapted from SolidCraft `third_party/solidcraft/mesh_convert.rs`; Convert Mesh panel and Insert Mesh's Convert to solid; Faceted solid mode takes any closed mesh → «Convert Mesh: mesh_convert»
- rebuilds a straight-extruded profile mesh as planar and cylindrical faces; `add_feature`/`edit_feature`, parameters, preview, Undo, persistence → «Convert Mesh: mesh_convert»
- JSON example → «Convert Mesh: mesh_convert»
- `body`, `tolerance` (mm, 0.000001 to 1, slot `tolerance`) → «Convert Mesh: mesh_convert»
- body keeps uid, name, appearance; mesh stays as earlier features left it (suppressed/deleted, mesh back); default name `ConvertMesh<n>` → «Convert Mesh: mesh_convert»
- bullet The mesh (weld ten-millionth, at most a hundredth of tolerance; closed, oriented, encloses volume, at most 50000 triangles) → «Convert Mesh: mesh_convert»
- bullet The direction (normals by area, at most 16 tried, caps, loops at most 50, 8192 corners, twisted/tapered/stepped no prism) → «Convert Mesh: mesh_convert»
- bullet The section (circle of 12+ corners, 30 degrees, arcs of 3+ chords, `outline.rs`, rounded corner/slot end one cylindrical face, arc through first/middle/last corners, no reach across another loop, volume check) → «Convert Mesh: mesh_convert» (mitcad#5013 dropped: ticket number)
- bullet The solid (extrusion face names `side`, `start`, `end`, curve numbering, examples, rounded rectangle `c1`…`c8`) → «Convert Mesh: mesh_convert»
- bullet Refused (non-mesh body message, tolerance out of range also on add/edit, open or inside-out, over budgets, no prism message) → «Convert Mesh: mesh_convert»
- `.solidcraft` import maps mesh conversions, link → «Convert Mesh: mesh_convert»
- `.f3d` import tries conversion within 0.01 mm then Faceted solid, confirmed by history; chords further than that from rounds stay chords → «Convert Mesh: mesh_convert» (mitcad#2899, mitcad#5013 dropped: ticket number)
- Tests: `mesh_convert/tests.rs`, `outline_tests.rs` (cases), `cli.f3d_reported_enclosure_meshes`, `cli.mesh_convert`, `cli.mesh_convert_reopen` (`mesh_convert.json`), `.solidcraft` design `mesh-convert` (`cli.import_solidcraft`), `solidcraft::tests` (`core.import`) → «Convert Mesh: mesh_convert» Tests

#### ### Faceted solid (mitcad#1082) (old 4263-4447)

- ticket number in heading and text (mitcad#1082, #3339, #3085, #4291, #5013, #3476, #3845, #809, #1157, #3229, GitHub #1309, GitHub #1119) → dropped: ticket number
- `"mode": "faceted"`, any closed mesh, new solid body of planar faces, `faceted.rs`, JSON example → «Faceted solid»
- `mode` values, default analytic, written only when faceted → «Convert Mesh: mesh_convert» (values) and «Faceted solid» (written only when faceted)
- "designs saved before keep their meaning" → dropped: history (rewritten as the rule "a definition without it is analytic")
- `tolerance` as weld tolerance; `angle` range, slot, default 0.5 degrees, refused in analytic; panel starts at 0.01 mm and 0.5 degrees → «Faceted solid»
- Weld bullet (nearest kept vertex, same-point vertices alike, degenerate triangles out, topology-keeping collapse rules, tolerance = most a vertex moves, open/non-manifold meshes keep nearest-vertex weld) → «Faceted solid»
- Duplicates bullet (one stays, wall of no thickness left out, two touching boxes one solid) → «Faceted solid»
- Closed and manifold bullet with both messages → «Faceted solid»
- Orientation bullet (shells outwards, one-sided and no-volume refused, message with edge count, shells apart one solid each) → «Faceted solid»
- Cavities bullet (innermost shell, turned inward, island solid again, `cavities`, one solid, crossing shells refused with message) → «Faceted solid»
- Slivers bullet (rule, exceptions incl. making another sliver; four corners near one line make a sliver either way round; surface moves at most sliver width) → «Faceted solid»
- "splitting them back and forth used up the step on one pair" → dropped: fixed bug without a current rule (kept as the rule "not split back and forth")
- Faces bullet: merge within `angle`/`tolerance`, planar only, no cylinder fitted, plane midway along the better normal → «Faceted solid»
- "the mean normal through the first triangle's corner left corners … off their plane" → dropped: history (the earlier plane placement)
- folded face rule (loops crossing/touching/nesting wrong way, folded over a turned triangle; causes: rounded 3MF/STL coordinates or weld; kernel messages it would give) and the split into faces, triangle without area stays → «Faceted solid»
- straight-edge run rule and its four exceptions (narrow face) → «Faceted solid»
- "such edges made faces' boundaries cross themselves, and a sliver alone as a face became two edges on one line …" → dropped: fixed bug without a current rule (the exceptions are the rule)
- invalid solid's refusal gives agents the kernel's findings by face and measures → «Faceted solid» (Refusals in words bullet)
- Limit 500000 (`MAX_TRIANGLES`) with message → «Faceted solid»
- The body bullet (`Kernel::boundary_body`, IFC builder, `import(<n>)` names, `<feature>.b0` `Body<n>`, failure conditions incl. volume vs tolerance × area) → «Faceted solid»
- invalid-solid message example `the faceted solid is not valid …` → «Faceted solid» (Refusals in words bullet); analytic `the rebuilt solid is not valid (…)` → «Convert Mesh: mesh_convert» refusal bullet
- The mesh body bullet (hidden in same undo step, `document/mesh_convert.rs`, refusal `ConvertMesh1: <the reason>`, later edits leave visibility, Show When kept, not followed while a faceted conversion is in the timeline, `warnings` text, follows again after delete or edit to analytic) → «Faceted solid»
- Tests: `faceted_tests.rs` (all listed cases) → «Faceted solid» Tests
- Tests: `cli.mesh_convert_faceted` (plate, torus, box in box, two boxes in one place, 0.1 mm, STEP round trip) → «Faceted solid» Tests
- Tests: `cli.mesh_convert_faceted_3mf` (block, 3MF and STL, defaults, open refusal) → «Faceted solid» Tests
- Tests: `cli.mesh_convert_corpus` (six OCCT STL files, `MITCAD_OCCT_TEST_DATA`, 0.1 mm, STEP, refusal in words, one line per file) → «Faceted solid» Tests
- Tests: `cli.mesh_weld_closed_reported` (five STL files, `MITCAD_MITCAD_REPORTED`, runs, criteria, stage per line, open/tent refusals) → «Faceted solid» Tests
- "(the two whose nearest-vertex weld opened them, and since mitcad#3476 the three the geometry kernel found invalid)" → two opened by a nearest-vertex weld → «Faceted solid» Tests; "since … the three the kernel found invalid" dropped: history

#### ## Mesh tools for reverse engineering (old 4625-4649)

- mitcad#1871 → dropped: ticket number
- tools turn a scanned/exported mesh (STL, OBJ, 3MF) into geometry; link to mesh bodies → «Mesh tools for reverse engineering»
- algorithms in `core/model/src/mesh_tools/`, pure Rust; features in `features/mesh_tools.rs` → «Mesh tools for reverse engineering»
- corners joined first (billionth of size, at least 1e-9 mm, `mesh_tools::joined`), Repair counts its own welding → «Mesh tools for reverse engineering»
- edits are timeline features as Faceted solid, new bodies, mesh left as it was, `add_feature` hides in same undo step, refuses failing feature, `document/mesh_convert.rs`, Show When kept and not followed → «Mesh tools for reverse engineering»
- non-mesh body refused in words ("Decimate works on mesh bodies …"), uid only in detail → «Mesh tools for reverse engineering»
- information is the feature's `infos`, in words; new mesh body's face `<feature>:import(<n>)` → «Mesh tools for reverse engineering»

#### ### Decimate (old 4651-4686)

- two JSON examples → «Decimate: mesh_decimate»
- `triangles` (at least 4) or `tolerance` (more than 0, at most 100 mm), whichever first, one needed → «Decimate: mesh_decimate»
- `keep` percent, worked out of the joined mesh, rounded, at least 4, Keep (%) → «Decimate: mesh_decimate» (mitcad#3528 dropped: ticket number)
- `keep` with `triangles` refused, message → «Decimate: mesh_decimate»
- collapse order, vertex onto neighbour, quadric error, tolerance meaning → «Decimate: mesh_decimate»
- outline and sharp edges kept (`sharp_angle` 30 degrees default, at most 180; vertex rules) → «Decimate: mesh_decimate»
- no collapse joins sheets, turns over or leaves no area → «Decimate: mesh_decimate»
- information text, default name `Decimate<n>` → «Decimate: mesh_decimate»

#### ### Repair (old 4688-4730)

- JSON example → «Repair: mesh_repair»
- steps 1-3 (weld 0 to 1 mm, 0 none; degenerate and duplicate triangles; manifold) → «Repair: mesh_repair»
- step 4 orient incl. one-sided pieces (largest triangle, smaller triangle removed, reoriented, holes filled in step 5, shells outwards, warning) → «Repair: mesh_repair» (mitcad#4291 dropped: ticket number)
- step 5 holes (`max_hole` box diagonal, ears or fan, at most 4096 edges, rim through a corner twice, no new triangle on an existing edge or its separated copies; none without `max_hole`) → «Repair: mesh_repair»
- "otherwise the mesh became non-manifold after a second Repair or in Convert Mesh" → «Repair: mesh_repair» as the guarantee "stays manifold after a second Repair and in Convert Mesh" (story dropped: history)
- information lines (whole messages for one and several), warning for unorientable pieces, default name `Repair<n>` → «Repair: mesh_repair» (whole-message rule stated once in «Mesh tools for reverse engineering»; mitcad#3077 dropped: ticket number)

#### ### Remove Region (old 4732-4757)

- JSON example → «Remove Region: mesh_remove»
- `lassos` (3+ points, normal, even-odd, 85 degrees, `through`), `brush` with `radius`, `triangles` (joined mesh numbering) → «Remove Region: mesh_remove»
- `fill` (any size; earlier holes stay) → «Remove Region: mesh_remove»
- refusals (nothing picked, everything picked, brush without radius, lasso under 3 points) with messages → «Remove Region: mesh_remove»
- information lines, default name `RemoveRegion<n>` → «Remove Region: mesh_remove»

#### ### Segment (old 4759-4780)

- JSON example; one mesh body per region, `.b0`… largest first, faces `import(<k>)` → «Segment: mesh_segment»
- steps 1-3 (angle up to 90 degrees, plane/cylinder, planes inside, twentieth of the area, free-form) → «Segment: mesh_segment»
- limits 500000 triangles, 1000 regions; information; default name `Segment<n>` → «Segment: mesh_segment»

#### ### Fit Surface (old 4782-4816)

- JSON example; new surface body via `Kernel::boundary_body`, `import(<n>)`; `surface` kinds, `auto` default written only otherwise → «Fit Surface: mesh_fit_surface»
- plane, cylinder (Levenberg-Marquardt), cone (tip not inside), sphere, bounds, 45 degree gap, half-turn pieces, sphere 89.4 degrees → «Fit Surface: mesh_fit_surface»
- B-spline (4 to 12 control points, smoothing, untrimmed, `the region folds over …`) → «Fit Surface: mesh_fit_surface»
- deviation; `auto` order and refusal message; chosen kind built with a warning → «Fit Surface: mesh_fit_surface»
- information, default name `FitSurface<n>` → «Fit Surface: mesh_fit_surface»

#### ### Mesh sections into sketches (old 4818-4861)

- what `mesh_section` does, `core/model/src/document/mesh_sections.rs`, series with `count` → «Mesh sections into sketches»
- JSON examples (two lines, `cmd` values kept) → «Mesh sections into sketches»
- `sketch` or `plane` (forms), one of the two → «Mesh sections into sketches» (table row and bullet)
- `tolerance` (more than 0, at most 10, 0.05), `count` (1 to 200, 1), `spacing` (mm, not 0) → «Mesh sections into sketches» table row
- further sketches on XY in a moved frame, `missed` → «Mesh sections into sketches»
- the cut and the fit rules → «Mesh sections into sketches»
- curves the sketch's own, shared ends, undo step names, rollback on failure, refusals with message → «Mesh sections into sketches»
- result fields → «Mesh sections into sketches» table row

#### ### The mesh_stats query (old 4863-4890)

- JSON example → «Mesh queries: mesh_stats, mesh_triangles»
- result fields `vertices` … `closed`, `volume` for a closed mesh; refused for non-mesh body → «Mesh queries: mesh_stats, mesh_triangles» table row (mitcad#2515 dropped: ticket number)
- Tests `mesh_tools/tests.rs` (noisy cylinder and box written by the test as a scanner gives them) → «Mesh tools for reverse engineering» (shared tests paragraph)
- its cases: sections (circle, four lines, slot) → «Mesh sections into sketches»; decimation → «Decimate: mesh_decimate»; repair → «Repair: mesh_repair»; lasso and brush removal → «Remove Region: mesh_remove»; planes and cylinders → «Segment: mesh_segment»; fits and boundaries → «Fit Surface: mesh_fit_surface»
- `features/mesh_tools_tests.rs` (each feature on mock kernel, mesh hidden in undo step, refusals, series of sections) → «Mesh tools for reverse engineering» (series of sections also «Mesh sections into sketches»)
- `core/model-api/src/mesh_tools.rs` (the command and the query) → «Mesh sections into sketches» and «Mesh queries: mesh_stats, mesh_triangles»
- `cli.mesh_tools` (`mesh_tools.json`), UI test `tools/ui-mesh-tools-test.sh`, `mesh-tools.mitcad-ui`, `app.ui-windows-mesh-tools`, `app.ui-macos-mesh-tools` → «Mesh tools for reverse engineering»

#### ## Mesh tools: Smooth, Combine, Offset and Shell, Align, Plane Cut (old 4892-4926)

- mitcad#2515 → dropped: ticket number
- algorithm files (`smooth.rs`, `offset.rs`, `align.rs`, `plane_cut.rs`, `check.rs`, `bvh.rs`), features in `features/mesh_shape_tools.rs` → «Mesh tools for reverse engineering»
- work as the other mesh edits: new mesh bodies, inputs hidden (Combine target and tools, Align the moved mesh, not the target), refusal with reason, corners joined, non-mesh refusal `Smooth works on mesh bodies …`, face `import(<n>)` → «Mesh tools for reverse engineering»
- a mesh a tool cannot work on: `places` painted; *open* (message, counts after a colon, `tool mesh 2`, box per hole, point per non-manifold edge) → «Mesh tools for reverse engineering» (mitcad#3148 dropped: ticket number)
- *crossing itself* (message, at most 24 points a tenth of the size apart, crossing definition) → «Mesh tools for reverse engineering»

#### ### Smooth (old 4928-4961)

- JSON example; Taubin, `passes` 1 to 1000, `amount` (0, 1], `mu` formula → «Smooth: mesh_smooth»
- `sharp_angle` (at most 180, none by default), vertex rules → «Smooth: mesh_smooth»
- rim and non-manifold vertices stay; `region` as Remove Region picks → «Smooth: mesh_smooth»
- `keep_volume` (default true, written only false; billionth/millionth; open mesh warning) → «Smooth: mesh_smooth»
- refusals with message → «Smooth: mesh_smooth»
- information lines (whole messages), default name `Smooth<n>` → «Smooth: mesh_smooth» (mitcad#3077 dropped: ticket number)

#### ### Combine (old 4963-4985)

- JSON example, `operation` values, `tools` rule → «Combine: mesh_combine»
- booleans via faceted solid (0.00001 mm, 0.5 degrees), `Kernel::boolean`, `Kernel::triangle_mesh` → «Combine: mesh_combine»
- refusals, information texts, open-result warning, default name `MeshCombine<n>` → «Combine: mesh_combine»

#### ### Offset and Shell (old 4987-5050)

- JSON examples; vertex move rule (least squares, angle weights, 2 percent, at most 4 times) → «Offset and Shell: mesh_offset»
- `mode` offset (`distance` up to 100000, `side` outward/inward/both) → «Offset and Shell: mesh_offset»
- `mode` shell (`openings`, rims joined, closed) → «Offset and Shell: mesh_offset»
- Trimmed bullet (turn-over cause, rebuild from distance field `offset_field.rs`, grid, dual contouring, sharpness, shell rims, information line) → «Offset and Shell: mesh_offset» (mitcad#2564 dropped: ticket number)
- refusals (closed mesh message and painting, open mesh message, crossing result, non-manifold for a wall) → «Offset and Shell: mesh_offset»
- information lines (whole messages; distance range measurement), default name `MeshOffset<n>` → «Offset and Shell: mesh_offset» (mitcad#3148 dropped: ticket number)

#### ### Align (old 5052-5085)

- JSON example; rigid move onto `target` (mesh, or solid/surface by triangles within 0.01 mm) as new mesh body → «Align: mesh_align»
- `pairs` (component coordinates, not the occurrence's; Horn) → «Align: mesh_align» (mitcad#2566 dropped: ticket number)
- `best_fit` (default true; ICP point to plane, 8000 samples, box tree, 3× median, billionth, 200 iterations warn) → «Align: mesh_align»
- refusals, deviation, information, default name `MeshAlign<n>` → «Align: mesh_align»
- point cloud alignment shares `mesh_tools::align::align` → «Align: mesh_align» (with a link to «Align a point cloud»)

#### ### Plane Cut (old 5087-5138)

- JSON example; `plane` kinds, above/below pieces `.b0`/`.b1`, faces, `keep` → «Plane Cut: mesh_plane_cut»
- vertex in plane rule, clipping, triangle in plane → «Plane Cut: mesh_plane_cut»
- `cap` (default true; nesting, bridges, ears; volumes add up; cut across an opening refused) → «Plane Cut: mesh_plane_cut»
- refusals, information (whole message per side), default name `PlaneCut<n>` → «Plane Cut: mesh_plane_cut» (mitcad#3148 dropped: ticket number)
- Tests `mesh_tools/shape_tests.rs`: smoothing cases → «Smooth: mesh_smooth»; offset/shell/torus cases → «Offset and Shell: mesh_offset»; align cases → «Align: mesh_align»; plane cut cases → «Plane Cut: mesh_plane_cut»; holes and crossings counted with places → «Mesh tools for reverse engineering»
- Tests `features/mesh_shape_tools_tests.rs` (mock kernel, bodies hidden, information, refusals, open and crossing meshes with places) → «Mesh tools for reverse engineering»
- Tests `cli.mesh_shape_tools` (`mesh_shape_tools.json`): join/cut/intersect 14000/6000/2000 → «Combine: mesh_combine»; plane cut 6000/2000 → «Plane Cut: mesh_plane_cut»; 24 mm cube, shells → «Offset and Shell: mesh_offset»; aligned back → «Align: mesh_align»; cylinder smoothed → «Smooth: mesh_smooth»
- UI test `tools/ui-mesh-shape-tools-test.sh`, `mesh-shape-tools.mitcad-ui`, `app.ui-windows-mesh-shape-tools`, `app.ui-macos-mesh-shape-tools` → «Mesh tools for reverse engineering»

## Part D2

#### ## Survey point clouds (mitcad#3363) (old 3433-3527)

- heading's ticket number → dropped: ticket number
- intro: a survey scan of many gigabytes comes in whole or thinned without being read into memory, keeps every point on disk, contours and volumes from every point → «Survey point clouds»
- `insert_point_cloud` with `path` streams in bounded batches (`point_cloud_files::read_cloud_file`); PLY once (header gives the count), XYZ, PTS, CSV twice (counted, then read) → «Point clouds» (Streamed files)
- PLY element and vertex counts held to the file's size → «Point clouds» (Streamed files); "as before" → dropped: history (comparison wording)
- 1 GiB limit for base64 `data` only → «Point clouds» (Streamed files); see decisions
- progress to the model job's monitor; Cancel or memory guard stops the read; a cancelled or refused insert changes nothing → «Point clouds» (Streamed files)
- `max_points` (2000000 default) thins while reading; "as before" → «Point clouds» (reading paragraph and insert row); "as before" dropped: history
- `all_points: true`, not with `max_points`, message "give the most points to keep or all points, not both" → «Point clouds» insert row; «Full imports of every point»
- point data file (`point_cloud_store`): chunks of 65536 points, own double-precision origin, f32, box; display sample of at most `display_points` (2000000, 1 to 5000000, only with `all_points`), every 2^k-th point → «Full imports of every point»; ranges in «Point clouds» insert row
- refused or cancelled import removes the file it was writing → «Full imports of every point»
- answer's `stored` is true → «Point clouds» insert row; «Full imports of every point»
- unsaved files in point data folder (user's cache, `MITCAD_POINT_DATA_DIR`, `point_cloud_store::set_data_dir`) → «Full imports of every point»
- design file: no `points`/`colors` but `data` `{"id","count","colored","bytes","low","high"}` → «Point data beside the design file»
- saving puts each file into `<design name>.points` beside the design file (hard link or copy) before the design file is written; opening finds it there else where last seen; opens after the scan file has gone → «Point data beside the design file»
- file found nowhere: cloud opened without points with warning "the points of point cloud <name> are missing: the folder <design name>.points is not beside the design file; …"; reading refused → «Point data beside the design file» (both messages from the code; see decisions)
- "A build before this field refuses such a design" → «Point data beside the design file» (as the rule: a build that does not know `data` refuses it)
- `point_clouds` query: full import's `count` (every point), `"stored": true`, `"missing": true` while not found → «Point clouds» query table
- `point_cloud_points`: full import's display sample; `max_points` thins any cloud further (`step`); `count` the points given, `cloud_count` the cloud's → «Point clouds» query table
- Align, Deviation and Reconstruct work on a full import's display sample within their own limits → «Point clouds» (tools paragraph); also «Align a point cloud», «Reconstruct a mesh from a point cloud»
- `filter_point_cloud` crop/lasso only: every point a chunk at a time (kept-inside box: only chunks meeting it), new full cloud; outliers/smoothing: even sample of at most 20000000 points, cloud in the design; `sampled` (0 otherwise) → «Filter a point cloud»
- `extract_contours` fields `name`, `interval`, `cell`, `base`?, `tolerance`?, `boundary`? (mm; polygon of `[x, y]` in the design's XY plane; whole cloud without it) → «Survey point clouds» command table
- every point at the marker, Z up, into a grid of `cell`; at most 8000000 cells, message "an analysis cell of … mm makes about … cells over the area, more than the 8000000 worked on: choose a larger cell" → «Survey point clouds» (The ground's grid)
- cell height = mean; empty cell with points in at least half its eight neighbours takes their mean, three rounds → «Survey point clouds» (The ground's grid)
- levels `base + k * interval` strictly between lowest and highest (at most 200); marching squares between cells' middles; thinned within `tolerance` (a quarter of the cell by default); sketch on a horizontal plane at the elevation in the root component, `Contour <elevation> mm`, lines the sketch's own → «Survey point clouds» (Extract Contours; default in table)
- one undo step `Extract Contours`; refusal or cancel takes everything back → «Survey point clouds» table and Extract Contours paragraph
- message "no contour elevation falls between the ground's lowest and highest heights: choose a smaller interval" → «Survey point clouds» (Extract Contours)
- answer `sketches` (`sketch`, `elevation_mm`), `lines`, `segments`, `low_mm`, `high_mm`, `points`, `cells`, `filled` → «Survey point clouds» command table
- `terrain_volume` fields `name`, `cell`, `datum`?, `boundary`?; a query, a model job for MCP → «Survey point clouds» query table and Terrain Volume paragraph (datum default 0 from the code)
- cells whose middle inside the boundary (every cell with a height without one); results `above_mm3` (cut), `below_mm3` (fill), `net_mm3`, `area_mm2`, `cells`, `empty_cells`, `filled_cells`, `low_mm`, `high_mm`, `points` → «Survey point clouds» query table and Terrain Volume paragraph
- grid keeps the whole cloud's cells from its box's lowest corner whatever the boundary; exact for ground flat within each cell; cell is the resolution, independent of the display sample → «Survey point clouds» (The ground's grid, Terrain Volume)
- refusals: cell not more than zero, boundary of fewer than three points, boundary missing the cloud ("the boundary does not meet the point cloud", "no cell inside the boundary has points: …") → «Survey point clouds» (Terrain Volume)
- tests `point_cloud_files.rs` (streamed from path, thinned, progress, cancel) → «Point clouds» tests
- tests `point_cloud_store.rs`, `point_cloud_tools/terrain.rs`, `document/point_cloud_terrain.rs`, `survey_point_cloud_tests.rs` (each with what they check) → «Tests of survey point clouds»

#### ## Survey point clouds: large files, boundaries and cleanup (mitcad#3434) (old 3529-3598)

- heading's ticket number → dropped: ticket number
- "Follow-up of "Survey point clouds" above." → dropped: history
- bounded memory: Most Points holds points kept, All Points one chunk and the display sample → «Point clouds» (Streamed files)
- progress counts megabytes read of the file's megabytes (text file twice), monitor feature `Megabytes read`, app shows "Megabytes read (120 of 10240)" → «Point clouds» (Streamed files)
- `RecomputeMonitor::set_test_delay` waits at each batch → «Point clouds» (Streamed files)
- `profiles: [{"sketch","region"}]` (as Extrude's) instead of `boundary`; message "give the boundary as points or as sketch profiles, not both" → «Boundaries of sketch profiles»; fields in «Survey point clouds» tables
- JSON example `terrain_volume` with profiles → «Boundaries of sketch profiles» (kept verbatim)
- loops through sketch frame and component's first placement, seen from above, curves within a twentieth of the cell; inside rule (outer loop, holes); several profiles add up → «Boundaries of sketch profiles»
- refusals: sketch not in design or no sketch; profile not found (incl. suppressed / after marker) "the boundary's sketch profile is not found: …"; "encloses no area seen from above"; closed spline message; others the polygon's → «Boundaries of sketch profiles» ("no longer has" in prose reworded to "does not have")
- every copy of `data` holds its file; shared lock while held → «Point data files no design needs»
- `point_cloud_store::sweep(recovery, grace)` rules (`<id>.mcpoints`, `<id>.mcpoints.partial`, no process holds, no recovery file names, released or older than `SWEEP_GRACE` one hour; beside a design never touched) → «Point data files no design needs»
- application sweeps at start, after a window's design replaced or closed, at end (`sweep_point_data`, recovery folder), log `Point data swept: 1 file(s), 3.6 MB removed`; CLI and MCP server leave released files to the next sweep after grace → «Point data files no design needs»
- project `.gitignore` lists `*.points/`; `Project::init` adds missing line; tree leaves out `*.points` folders (`core/vcs/src/projects/files.rs`, `is_point_data_folder`) → «Point data folders in projects»
- tests `survey_large_file_tests.rs` (10 million point PLY, 128 MiB cap, Most Points 500000 and All Points, read back; `survey_acceptance_of_a_large_file` ignored, about 10 GB) → «Tests of survey point clouds»
- tests `survey_point_cloud_tests.rs` (ring profile, refusals, sweep cases), `point_cloud_tools/terrain.rs` (hole, second region), `core/vcs` `point_data_folders_stay_out_of_the_project`, `tools/ui-survey-point-clouds-test.sh` → «Tests of survey point clouds»

#### ## Point clouds (old 5140-5197)

- "(mitcad#2240)" → dropped: ticket number
- a scan's points kept as a reference, to model from and check against the design with Point Cloud Deviation → «Point clouds» ("a made part" written "a made object": naming rule)
- not a body, no feature refers to it, never exported; tools align, filter into a new cloud, rebuild as a mesh body (base feature, not referring to the cloud) → «Point clouds» (link to the removed «Point cloud tools» anchor replaced by links to the three tool sections)
- insert/move/show/hide/rename/delete an undo step recomputing nothing → «Point clouds»
- points embedded (no path kept), single precision from own origin (double, middle of box), micrometre detail far out → «Point clouds» (with the full-import exception; see decisions)
- placed in a component (occurrence from root), rigid motion, point's place = occurrence transform after placement applied to origin plus point → «Point clouds»
- files table rows PLY, XYZ/PTS/TXT, CSV → «Point clouds» files table (PLY row's detection corrected; see decisions)
- point not three finite numbers left out and counted in a warning → «Point clouds»
- more than `max_points` thinned evenly, every n-th from the first, warning → «Point clouds»
- file over 1 GB refused → «Point clouds» (Streamed files: for `data` only; see decisions)
- no points, damaged PLY header, PLY element up to the vertices with more items than bytes or items but no properties refused at once; "(mitcad#2527)" → «Point clouds»; ticket dropped: ticket number
- command rows `insert_point_cloud`, `move_point_cloud`, `place_point_cloud`, `set_point_cloud_visible`, `rename_point_cloud`, `delete_point_cloud` → «Point clouds» command table (insert row merged with the survey fields)
- query rows `point_clouds`, `point_cloud_points`, `point_cloud_deviation` → «Point clouds» query table (merged with the survey fields)
- design file `point_clouds` (`file/mod.rs`); `.serp` and `.solidcraft` imports bring clouds (`core/import-solidcraft/docs/solidcraft.md`); Reorient turns placements → «Point clouds»
- occurrence moved to another parent: `occurrence` follows in the same undo step (`updated` names the cloud), stays in place, deviation measures the same points; link text's "mitcad#2265" → «Point clouds»; ticket dropped: ticket number

#### ### Point Cloud Deviation (old 5199-5276)

- distance from a body's faces (`body` uid; `faces` only), exact faces, edges, vertices, never a tessellation (`Kernel::boundary_distances`; with `faces` `Kernel::boundary_nearest`); body's coordinates where Print Analysis places it (first shown occurrence) → «Point Cloud Deviation»
- sign (`signed`): inside negative (`Kernel::points_inside`), outside positive; needs a closed solid, refused for open surface or mesh with message; left out: closed solid signed → «Point Cloud Deviation»
- larger than `max_samples` sampled every n-th; model job progress between kernel calls (4096 points), cancel; changes nothing → «Point Cloud Deviation»
- field table rows `cloud`, `body`, `faces`, `tolerance`, `max_samples`, `signed`, `worst`, `distances` → «Point Cloud Deviation» field table
- answer fields (`cloud` … `worst`, `distances`, `null` where failed); cloud or body gone refused → «Point Cloud Deviation»
- kept as an analysis `"type": "point_cloud_deviation"` (`Deviation1`), fields but `worst`/`distances`, plus `limit`; JSON example → «Point Cloud Deviation» (example verbatim)
- with `faces` (mitcad#2265) only those faces measured, analysis keeps them `"faces": ["F2:end(r{c1})"]`; sign "still" from the whole body; a face name the body "no longer has" fails in words → «Point Cloud Deviation» (ticket dropped: ticket number; wording "still"/"no longer" made a rule)
- `analyses` query gives `error` while cloud or body missing ("the point cloud Scan is gone") → «Point Cloud Deviation»
- in the application Inspect › Point Cloud Deviation (COMMANDS "Point Cloud Deviation") → «Point Cloud Deviation»; Insert › Point Cloud (COMMANDS "Point Clouds") → «Point clouds»
- Code: `point_cloud_files.rs`, `document/point_clouds.rs` (`PointCloud`), `core/model-api/src/point_clouds.rs` → «Point clouds»; `PointCloudDeviation`, `Document::point_cloud_deviation`, kernel's `boundary_nearest` (ffi, cpp) → «Point Cloud Deviation»
- Tests: readers' and cloud's own (`point_cloud_files.rs`, `document/point_clouds.rs` …), imports' (`serp_tests.rs`, `import-solidcraft/src/point_clouds.rs`) → «Point clouds»; `point_cloud_tests.rs`, `test_bridge.cpp` `test_point_cloud_deviation_of_a_block`, UI tests `tools/ui-point-cloud-deviation-test.sh`, `app.ui-windows-point-cloud-deviation`, `app.ui-macos-point-cloud-deviation` → «Point Cloud Deviation»

#### ## Point cloud tools (old 5278-5287)

- "(mitcad#2516" → dropped: ticket number
- code paths `core/model/src/point_cloud_tools`, `core/model-commands/src/document/point_cloud_tools.rs`, `api/point_clouds.rs` → «Point clouds» (tools paragraph)
- place, clean, mesh; each leaves the cloud except Align; places in design coordinates at the marker as `bounds`; model job progress and cancel; refusals in words → «Point clouds» (tools paragraph)

#### ### Align (old 5289-5340)

- targets: body (exact faces via `Kernel::boundary_nearest`, `faces`, Print Analysis placement; mesh body by stored triangles, box tree) or `target_cloud` (k-d tree) → «Align a point cloud»
- starts `placed` (default), `shape` (axes, 24 turns, 20 rounds on at most 1000 points, score), `pairs` (at least three, not on a line, Horn's closed form) → «Align a point cloud»
- best fit (`best_fit` true, ICP), `max_distance` default (mean + 3 sd, at least 1 µm, rationale vs the median), convergence 1e-7 or 1 µm (`converged`, "settled"), `max_iterations` 200 / 1000 → «Align a point cloud»
- `best_fit` false: only the start; placed with no best fit refused "nothing to align" → «Align a point cloud»
- `max_samples` 20 000 (3 to 1 000 000), every n-th, `region` `{"min","max"}` → «Align a point cloud»
- command row `align_point_cloud` → «Align a point cloud» command table
- query row `point_cloud_alignment` → «Align a point cloud» query table
- refusals (both/no target message, faces with cloud or mesh body, self, fewer than 3 points, pairs, no overlap message) → «Align a point cloud»

#### ### Filter (old 5342-5363)

- new cloud, same component and placement, colours, smoothing moves; `new_name` default `<name> Filtered` / `<name> Filtered (2)`; name taken refused; source hidden in the same step unless `keep_shown`; parts optional, at least one, in order → «Filter a point cloud»
- field rows `crop_box`, `lasso`, `statistical`, `radius`, `smooth` → «Filter a point cloud» field table
- command row `filter_point_cloud` → «Filter a point cloud» command table (with `sampled` from the survey section)
- no point or too few for neighbors refused → «Filter a point cloud»

#### ### Reconstruct (old 5365-5414)

- closed mesh as a new mesh body (base feature, `<name> Mesh`, `source`), in the cloud's component, component coordinates, over 500 000 points thinned evenly; mesh tools work on it → «Reconstruct a mesh from a point cloud»
- steps 1-5 (`point_cloud_tools/reconstruct.rs`) → «Reconstruct a mesh from a point cloud» (list verbatim)
- command row `reconstruct_point_cloud` → «Reconstruct a mesh from a point cloud» command table
- refusals (fewer than 20 points or not more than `neighbors`, one place, no volume message) → «Reconstruct a mesh from a point cloud»
- in the application Align Point Cloud, Filter Point Cloud, Reconstruct Mesh (COMMANDS "Point Cloud Tools"); MCP schemas `core/mcp/src/schemas/annotations.rs` → «Point clouds» (tools paragraph)
- tests `point_cloud_tools/tests.rs`: align cases → «Align a point cloud»; outliers, noise, crops → «Filter a point cloud»; sphere and box rebuilt within 0.1 / 0.6 mm → «Reconstruct a mesh from a point cloud»; the refusals → each of the three
- tests `point_cloud_tools_tests.rs` (mock kernel), UI tests `tools/ui-point-cloud-tools-test.sh`, `app.ui-windows-point-cloud-tools`, `app.ui-macos-point-cloud-tools` → «Point clouds»

## Carried from dev after the rewrite

#### Export Face as DXF: This face only (mitcad#5281; appended to `commands.md` on dev, and its line in old `commands-2.md` "Export Face as DXF")

- `outline` field (`body` default, `face`; another value refused; both mean laid flat for a cylindrical or conical face) → «Export Face as DXF» fields
- answer's `outline` (`face` for the face alone and a face laid flat, `body` otherwise) → «Export Face as DXF» answer
- example `export_face_dxf` with `"outline": "face"` → «A face's own outline»
- the face alone: `Kernel::face_boundary` (split face pieces without the edges between, holes), moved by the occurrence, seen along the normal in the body outline's frame (x along z × normal, else x), joined into closed loops (1 µm, more over a metre), `face_outline.rs` → «A face's own outline»
- exterior/hole by even nesting, `CUT_OUTER`/`CUT_INNER`, 1:1 in `units`, box corner at origin; lines, circles, arcs (mirrored turned), ellipse as rational B-spline, B-spline as B-spline → «A face's own outline»
- refusals in words with the face as place (face gone, not flat, edges unreadable, not closed loops, no edges, helix or unwritable curve), detail names face and body; nothing added, no undo step → «A face's own outline» (the last as the section's general rule)
- tests `face_outline_tests.rs`, `face_dxf_outline_5281_tests.rs`, `cli.face_dxf_outline` → «Tests of Export Face as DXF»; the panel's link to app/COMMANDS.md → «A face's own outline»
- "left out as before, so cut sheets, Drawing Pack's `face_dxf` items and every existing command keep their files" → dropped: history (the default `body` states it)
- GitHub report number and the story of the cube's six-sided silhouette → dropped: ticket number; the case kept as the example (a corner face is its triangle)

## Contradictions settled by the code

### Part A1

- `import_file` `wrap` default formats: «Files» (`import_file` row and
  first bullet) and «Imports into a component of their own (mitcad#1629)»
  say true for STEP, IGES and BRep only. Code: `wrapped_format`,
  `core/model/src/exchange/assembly_import.rs:82-93` (step, stp, iges,
  igs, brep, brp, glb, gltf, serp), used by `import_wraps_by_default`
  (`:247-249`). New text: STEP, IGES, BRep, glTF and .serp by default;
  STL, OBJ and 3MF go into the active component.
- `import_file` `path` formats: the «Files» row leaves out `.serp`; «Mesh
  and CAD files over MCP» says the formats are `import_file`'s. Code:
  `core/model/src/exchange/serp_import.rs:52` (import_file reads .serp),
  `core/mcp/src/model_import.rs:95-116` (model_import lists SERP among
  import_file's formats). New text: `.serp` added to the `path` list with
  a link to «.serp import».
- `import_file` `repeated_parts` field: no fragment of A1's ranges names
  it. Code: `core/model-api/src/exchange.rs:36-39` (field) and
  `:768-797` (Find Repeated Parts in the import's undo step, result
  `repeated_parts`). New text: field and result added to the row, linking
  to assemblies.md.
- GBK versus Shift-JIS: «Files» (STEP names bullet) says Shift-JIS bytes
  that also make GBK characters are read as GBK unless another name rules
  it out; «STEP names in Central European … (mitcad#5274)» step 1 puts
  the user's language's page first. Code:
  `geometry/io/src/step_names.cpp:723-735` (the language's page, when it
  decodes every name with no points, before GBK and Shift-JIS in order).
  New text: GBK unless another name rules it out or the user's language
  is Japanese.
- The log line of STEP names: «Files» says `2 in UTF-8` and `1 not
  decoded, kept as read` follow after a semicolon. Code:
  `geometry/io/src/step_names.cpp:779-795` (one semicolon, the two parts
  joined by a comma; the page named `ISO-8859-2` etc.). New text: after a
  semicolon, separated by a comma when both, with that example.
- Test target of the STEP name tests: «Files» says `geometry.io`
  (`test_step_name_code_pages`), «STEP names in Central European …» says
  `geometry.io.step`. Code: `geometry/io/tests/test_io.cpp:4283,4285,4319,
  4327-4328` (groups `step`, `face_colors`) and
  `geometry/io/CMakeLists.txt:62` (`geometry.io.${group}`). New text:
  `geometry.io.step` for the STEP name and assembly structure tests,
  `geometry.io.face_colors` for `test_face_colors`.
- `file_structure` on an unreadable file: «STEP assemblies as components
  (mitcad#1274)» says a file that cannot be read is an error. Code:
  `core/model/src/exchange/assembly_import.rs:115-124` (only a .step/.stp
  file is opened; other files answer false unread). New text: a STEP file
  that cannot be read is an error; a file of another format is not read.

### Part A2

- **The Flat Pattern DXF command's name.** «DXF R2000 files for strict
  readers (mitcad#2315)» lists `export_flat_pattern`; «The length unit of
  DXF exports (mitcad#1408)» lists `export_flat_pattern_dxf`. The code has
  only `export_flat_pattern_dxf` (`core/model-api/src/lib.rs:1280`,
  `core/model-api/src/classes.rs:51`). The new text («DXF exports») names
  `export_flat_pattern_dxf`.
- **STEP files without occurrences that place a body.** «Coordinates and
  placements of exports» says a STEP file whose bodies no occurrence
  places is an assembly of parts with an instance per placement when a
  body moves (e.g. in a coordinate system's frame), else the parts alone;
  «STEP files of the component tree (mitcad#1915)» says such a design is
  one top-level part holding every body, moved within that part in a
  frame. The code sends every STEP export in the design's coordinates (or
  a frame) to `write_step_tree` first and falls back to
  `Kernel::write_file` only when the kernel has no component trees or
  with `coordinates: component` (`core/model/src/exchange.rs:1288-1309`,
  `core/model/src/exchange/step_tree.rs:20-27`). The new text says: with
  a kernel of component trees, the tree, or the design alone; with
  `coordinates: component` or a kernel without trees, the assembly per
  placement when a body moves, else the parts alone.

### Part A3

- **`export`'s `occurrences`: which formats.** «Export by occurrences»
  says `occurrences` is taken in every format (and `whole` for 3MF only);
  the MCP catalog's description of `model_export` says "3MF: per body …".
  Code: the `export` command takes `occurrences` in every format and
  refuses `whole` outside 3MF (`core/model/src/exchange.rs:872-876`,
  `only 3MF files take the occurrences sent whole`); the MCP tool
  `model_export` lists `occurrences` and `whole` in `THREE_MF_FIELDS`
  (`core/mcp/src/export_plan.rs:303`) and refuses them for other formats
  (`export_plan.rs:192-199`). New text: `occurrences` every format for
  `export`, with the note that `model_export` passes it on for 3MF only;
  `whole` 3MF only, with the code's refusal messages (also `an occurrence
  sent whole is an occurrence, not the design` and `the occurrences to
  write are in the design's coordinates`, `exchange.rs:877-886`).
- **`export_face_dxf`: which faces.** «Export Face as DXF» says the body
  is seen square on to "its planar face" and a face it does not have is
  refused (`F7:top is no planar face of Body1`); «Export Face as DXF of
  cylindrical and conical faces» adds cylindrical and conical faces.
  Code: `developed_face_view` (`core/model-api/src/cut_sheets.rs:533-617`)
  lays flat a face that has no plane and that the body has; a planar face
  or a face the body does not have goes to `part_view`, which refuses the
  latter with `{face} is no planar face of {body}`
  (`cut_sheets.rs:711-713`); `laid_flat` in the answer
  (`cut_sheets.rs:1072,1114`). New text: one section, planar faces by the
  projection, cylindrical and conical laid flat, the refusal message as
  in the code.

### Part B1

### B1 decisions

- The final bodies' warning threshold (`the final bodies differ from those
  stored in the file`). «.f3d import with the timeline» (result `warnings`)
  says a volume more than 1e-6 relative; «Import reports: row statuses and
  the verdict» says it starts past 0.01 % rather than 1e-6. Code:
  `core/import-replay/src/report.rs:1266-1268` filters
  `volume_difference.abs() > BODY_VOLUME_TOLERANCE`, and
  `core/import-base/src/report_status.rs:49` sets
  `BODY_VOLUME_TOLERANCE = 1e-4` (0.01 %). New text: «a volume more than
  0.01 % (1e-4 relative) from the file's» in the `.f3d` result list, and
  «starts past 0.01 % of the volume, where the row turns a warning» under
  «Row statuses and the verdict».
- The level of the import's notices. «Import reports: row statuses and the
  verdict» says «The level of the import's notices is unchanged: a row's
  status is the report's» (unclear). Code:
  `core/import-replay/src/report.rs:53-60` (`Outcome::level`: parametric
  is information; partial, fallback, skipped a warning) and
  `report.rs:1218-1231` (`notices`: outcome notices, then each warning as a
  warning). New text: the notices keep their own levels by the items'
  outcomes (information for an item that came in as asked, a warning for
  one partial, a fallback or skipped, and for each of the report's
  warnings).

### Part B2

- Profiles of several faces, and face sections of lofts and pipes
  (FreeCAD import). «FreeCAD import (.FCStd)», the profiles bullet (old
  ~1399-1413), says "Several faces, and faces of lofts and pipes, fall
  back"; the table rows of the same section ("Pad, Pocket, Revolution,
  Groove of several faces (`AllowMultiFace`)", AdditiveLoft's `face`
  sections, AdditivePipe's `profile_face` and `face` sections) say they
  are translated. Code: `core/import-fcstd/src/profiles.rs:179-197`
  (`AllowMultiFace` → one `FaceProfile` per face, `Swept::Faces`),
  `core/import-fcstd/src/features.rs:3183-3184` and `:3253` (a face
  section → `profile_face` / `{"type": "face"}`); the module doc
  `profiles.rs:9-11` and `core/import-fcstd/docs/freecad.md:878-883`
  agree. New text: the table rows stand; the bullet says FreeCAD takes
  the first element unless `AllowMultiFace`, with it each face (as in the
  table); the "fall back" clause is dropped.
- A part none of whose bodies can be built (`.ipt` import). «.ipt
  import» says "bodies that cannot be built are still an error" next to
  "a part without bodies and meshes opens empty with a warning". Code:
  `core/ffi/src/ipt_import.rs:330-334` (no body built and at least one
  skipped → error `<file> has no bodies to import (<n> could not be
  built)`), `:343-368` (no bodies listed or found → the two warnings,
  `geometry` `none` / `not found`). New text: the empty part opens with
  the warning (both warning texts quoted); a file whose bodies all fail
  to build is that error.
- `search` as a name of `search_paths` («.iam import» options table:
  "`search` is the older name"). Code: `core/ffi/src/iam_import.rs:112`
  (`#[serde(default, alias = "search")]`): accepted today. New text:
  "`search` is accepted as another name".
- Fallback stacks of the assembly thread («Deep assemblies import on a
  stack of their own»: "When no thread with 64, 16 or 8 MiB can be
  started, the import runs on the caller's thread as before"). Code:
  `core/ffi/src/assembly_stack.rs:33-38` (`ASSEMBLY_STACK` 64 MiB, then
  `SMALLER_STACKS` 16 and 8 MiB), `:62-70` (on this thread when it is one
  already or when none starts). New text: 64 MiB, then 16 and 8 MiB
  tried, else the caller's thread.
- The `.sldasm` depth limit («Deep assemblies import on a stack of their
  own»: `import_sldprt`'s sub-assemblies have "the same depth limit",
  next to the `.iam` warning `sub-assemblies nested too deeply`). Code:
  `core/ffi/src/sldprt_import.rs:90` (`MAX_DEPTH` 32, as
  `iam_import.rs:126`) but `:779-782` warns `sub-assemblies nest too
  deep: the deepest are left out` (and `:698-699` returns silently).
  New text (handover to «.sldprt and .sldasm import»): the same 32
  levels, deeper ones left out with that `.sldasm` warning.

### Part C1

- `.rvt` import, how many elements one command builds: «.rvt import»'s
  walls/floors bullet says the elements are rebuilt "one command per
  element (`mitcad_import_rvt::plan`)"; the same section's "Built as
  features too" bullet says "The batch of elements built in one command
  is 64 elements". The code plans each element on its own
  (`core/import-rvt/src/plan.rs:159`, `pub fn plan(model, e)`) and adds
  the features of up to 64 elements per command
  (`core/import-rvt/src/lib.rs:740-741`, `const BATCH: usize = 64;`,
  used at `lib.rs:2393`). New text: each element is planned on its own
  (`mitcad_import_rvt::plan`); the features are added in batches of 64
  elements per command, an element that fails or disagrees left out of
  its batch (undone) and brought in as a mesh or box.

### Part C2

- **Whether `import_sldprt` reads a part's feature history.**
  «## .sldprt and .sldasm import (mitcad#2929)» says "the parts' feature
  history is not read yet"; «## .sldprt feature history (mitcad#2930)»
  says it reads and replays it. Code: `core/ffi/src/sldprt_import.rs:83`
  (`no_history` option: "without replaying its feature history") and
  `core/ffi/src/sldprt_history.rs` replays it. New text: the import reads
  the history and replays it where it gives the stored bodies; the
  "not read yet" sentence is dropped.
- **Which features the history translates (fillets, chamfers, holes and
  others).** «## .sldprt feature history», "Translated", lists hole
  wizard holes, fillets and chamfers as translated; its "When it is
  replayed" lists "fillet, chamfer, hole, pattern, mirror, shell, draft,
  …" as not translated. Code: `core/sldprt/src/history/design.rs:36`
  (`Kind::Hole`), `:3959` (fillets and chamfers translated), `:4534`
  (`moMirrorSolid_c`), `:4653` (linear and circular patterns), `:4959`
  (shells and drafts), `:4887` (sweeps), `:5016`/`:5089` (sheet metal);
  `core/sldprt/README.md` "The feature history" describes each. New text:
  the "Translated" list as given, a sentence that further kinds
  (patterns, mirrors, shells, drafts, sweeps, sheet metal, …) are
  translated as the reader's README describes, with a link; the "not
  translated" example list is replaced by the rule (a feature that
  changes the bodies and is not translated is listed with its notes and
  keeps the part at its stored bodies).
- **Extrusion end conditions.** «## .sldprt feature history» says "up to
  a face, a vertex or the next face not yet; a second side not yet".
  Code: `core/sldprt/src/history/design.rs:3559-3615` translates blind,
  mid-plane, through all (also both ways), up to a surface, up to the
  next and up to a vertex; other end conditions are refused with "its end
  condition (up to a face, a vertex or the next face) is not translated
  yet" only for unhandled kinds; `:3542` notes "its second direction or
  taper is not read: only its first side is taken". New text: blind,
  mid-plane, through all, up to a face, up to a vertex or up to the next
  face; only the first side taken, a second direction or taper noted.
- **Fillets and chamfers of a shared size.** «## .sldprt feature history»
  says a fillet or chamfer whose size another of its kind shares is not
  translated. Code: `core/sldprt/src/history/design.rs:1734-1776` refuses
  that only where the stored faces do not name their features (where
  they do, each blend takes its own faces' edges). New text: the rule
  with "where the stored faces do not name their features".
- **The kinds of `report.history.features[].kind`.** «## .sldprt feature
  history» lists `sketch`, `extrude`, `revolve` or the type of one not
  translated. Code: `core/sldprt/src/history/design.rs:42-50`
  (`Kind::name`: `sketch`, `extrude`, `revolve`, `hole`, else the type
  of `other_kind`, `:189-210`, e.g. `fillet`, `chamfer`, whether
  translated or not). New text: `sketch`, `extrude`, `revolve`, `hole`
  or the type of another feature, such as `fillet` or `chamfer`.
- **Where the mates' unit tests run.** «## .sldasm mates as joints
  (mitcad#2930)» says the code's unit tests are in `core.import-sldprt`,
  its Tests line names "`mitcad-ffi-bridges` unit tests". Code:
  `core/import-sldprt/src/mates.rs:1476-1655` (the tests: joint kinds,
  width/circle/line mates, a turn and a slide, chains of names, mates
  that do not hold), run by `core/CMakeLists.txt:1079`
  (`mitcad_cargo_test(core.import-sldprt …)`); `core/CMakeLists.txt:943`
  says the bridges' crate has no ctest and no test binary. New text: the
  Tests line names `core.import-sldprt` (the unit tests of `mates.rs`).

### Part D1

### D1 decisions

None.

The fragments that describe one subject twice (Faceted solid in «## Convert
Mesh / ### Faceted solid», «## Faceted solid: common mesh faults accepted …»
and «## Faceted solid: faces that do not close …»; the two mesh tool
introductions) agree with each other. Values checked against the code
while merging, all as the old text says:

- Convert Mesh `tolerance` 0.000001 to 1 mm, `angle` more than 0 and at
  most 30 degrees, 0.5 degrees by default
  (`core/model/src/features/mesh_convert.rs:83`, `:126`, `:136`); Faceted
  solid at most 500000 triangles
  (`core/model/src/features/mesh_convert/faceted.rs:80`, `:1053`).
- Combine's faceted solids welded within 0.00001 mm at 0.5 degrees
  (`core/model/src/features/mesh_shape_tools.rs:569`, `:637`).
- The mesh tools' corner join within a billionth of the size, at least
  1e-9 mm (`core/model/src/mesh_tools/mod.rs:225`).
- `mesh_section`: tolerance more than 0 and at most 10 mm, count 1 to 200
  (`core/model/src/document/mesh_sections.rs:26`, `:82`, `:87`); a spacing
  other than 0 is required only with a count above 1 (`:92`; schema
  `core/mcp/src/schemas/assembly.rs:510`): the table row says so.
- The meshes hidden by a new feature (Combine's target and tools, Align's
  moved mesh) and the Show When warning naming the feature
  (`core/model/src/document/mesh_convert.rs:22-33`,
  `core/model/src/document/bindings.rs:331`).

### Part D2

- **Size limit of a point cloud file.** «## Point clouds» (old 5168-5171): a
  file of more than 1 GB is refused at once. «## Survey point clouds
  (mitcad#3363)» (old 3439-3443): a `path` is streamed, the 1 GiB limit holds
  for base64 `data` only. Code: `core/model/src/point_cloud_files.rs:46-48`
  (`MAX_FILE_BYTES = 1 << 30`, "a file read from its path is streamed and has
  no limit") and `:179-192` (only `CloudFile::Bytes` is checked, message
  "… more than the 1024 MB a point cloud is read from in memory: give its
  path instead"). New text: only `data` has the 1 GiB limit, with that
  message; a path is streamed whatever its size.
- **How a PLY file is told.** «## Point clouds» files table: "PLY (any name
  starting `ply`)". Code: `core/model/src/point_cloud_files.rs:140` ("PLY by
  its first line whatever its name") and `:218-221` (the content starts with
  `ply`). New text: "a file whose first line starts `ply`, whatever its name".
- **`insert_point_cloud`'s result.** «## Point clouds» table: `name`, `count`,
  `file_points`, `warnings`. «## Survey point clouds (mitcad#3363)»: the
  answer's `stored` is true for All Points. Code:
  `core/model-api/src/point_clouds.rs:531-537` (always `stored`, from
  `cloud.is_stored()`). New text: `stored` (true for a full import) in the
  result cell.
- **`insert_point_cloud`'s fields.** «## Point clouds» table: no
  `all_points`, `display_points`. «## Survey point clouds (mitcad#3363)»:
  both, with their refusals. Code: `core/model-api/src/point_clouds.rs:75-83`,
  `:506-515`. New text: both in the row, with the two refusal messages.
- **`point_clouds` and `point_cloud_points` results.** «## Point clouds»
  tables: no `stored`, `missing`, `max_points`, `step`, `cloud_count`.
  «## Survey point clouds (mitcad#3363)»: these added. Code:
  `core/model/src/document/point_clouds.rs:1204-1234` (`stored` and
  `missing` only for a full import) and `:1269-1314` (`max_points`, refused
  when 0: "the points to draw must be at least 1"; `count`, `cloud_count`,
  `step`). New text: merged into the two rows.
- **Where the points are kept.** «## Point clouds»: "embedded in the design
  file (no path is kept)". «## Survey point clouds (mitcad#3363)»: a full
  import has `data`, its points in a point data file beside the design.
  Code: `core/model/src/file/mod.rs:258-272`. New text: embedded, except a
  full import's.
- **The refusal of reading a missing point data file.** «## Survey point
  clouds (mitcad#3363)»: refused "in the same words" as the opening warning.
  Code: the warning `core/model/src/file/mod.rs:1559-1563` ("… the folder
  <design name>.points is not beside the design file; the cloud is kept and
  shows its points again when the folder is back"), the refusal
  `core/model/src/document/point_clouds.rs:405-411` ("… the folder of the
  design's points (its name and .points) is not beside the design file").
  New text: both messages quoted, each where it applies.
- **`filter_point_cloud`'s result.** «### Filter» table: no `sampled`.
  «## Survey point clouds (mitcad#3363)»: `sampled` (a full import's sample,
  0 otherwise). Code: `core/model-commands/src/document/point_cloud_tools.rs:239-255`,
  `:653-664`. New text: `sampled` in the result cell; the full-import
  behaviour in «### Filter a point cloud».
- **Defaults of `base` and `datum`.** Not stated for `datum` in the old text
  («## Survey point clouds (mitcad#3363)»). Code:
  `core/model-api/src/point_clouds.rs:137-138` and `:156-157` (`#[serde(default)]`,
  0); `core/mcp/src/schemas/annotations.rs` ("0 when left out" for `base`).
  New text: both 0 mm.
