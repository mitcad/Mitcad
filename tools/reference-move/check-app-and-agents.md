<!-- SPDX-License-Identifier: MIT -->
# Completeness check: app-and-agents

The rewrite of `core/model-api/src/reference/app-and-agents.md` into one
entry per command and query (mitcad#5290, phase B). For each old fragment
of this topic's names (`owners.tsv`): where its facts are now, and what was
dropped as history. "Kept" means every fact of the old section is in the
named new section, reworded only to drop ticket numbers and history
wording. The reviewer compares the old text (`git show <base>:core/model-api/src/reference/app-and-agents.md`,
base: the branch's merge of `origin/fix-5291`) with the new.

## Dropped everywhere

- Every ticket number in headings and text (`mitcad#…`, `GitHub
  mitcad/Mitcad#…`, `Cloud #…`), and the dated attribution "(the
  maintainers, 3.12.2026: 1 mm by default)" (the 1 mm default is kept).
- History wording: "now", "as before", "since …", "before mitcad#…",
  "yet", "unchanged" where it compared with an earlier MitCad. Where such
  a sentence stated a rule that still holds, the rule is kept in present
  terms (listed below per section).

## The sections of this file

| Old section | New place | Dropped or changed |
|---|---|---|
| Commands › Visibility and display (table and bullets) | Visibility and display (table: `set_feature_visible`, `set_body_visible`, `set_origin_visible`, `set_isolation`; bullets); `set_body_material` and `set_body_appearance` rows moved to Materials and Appearances; the built-in materials list to Materials › Built-in materials; the used-sketch rules to Sketches hidden while features use them | `set_body_material`'s "null: its component's default, steel when none is set" corrected (contradiction 8) |
| Transparent bodies and occurrences | same heading | ticket number |
| Display size of construction planes and axes | same heading | "(mitcad#1827, GitHub …#321)" |
| Acknowledged warnings | `## Acknowledged warnings` (level 2) | ticket numbers; "no longer acknowledged" reworded "not acknowledged any more" |
| A sketch that stays shown when a feature uses it | Sketches hidden while features use them (*The preference*) | "(mitcad#7, see set_feature_visible)"; "works as before" → "works the same with every choice" |
| Named views | same heading | ticket number; Reorient Design turning them added (stated in Render shots before) |
| Appearances | Appearances (table, listing bullets), Appearance parameters, The library | "(their colours as before mitcad#46)", "since mitcad#2186", "`other` before"; "A library id taken since" reworded as a rule (no "later"); "Older versions (before mitcad#1102)…" → the *Older MitCad versions* bullet |
| Appearances of faces | same heading | ticket number; links to the imports and to the slicer painting added |
| Textures | Textures (projection, files, embedded, what draws it, `appearance_image`) | the projection rules moved here from the parameter table's `texture` row; "versions before it refuse `uv`/`grain`" → *Older MitCad versions* |
| Texture map sets | same heading (maps table with `displacement`, channels, factors, displacement, tint, no base colour image, embedding, source, listing, `appearance_image`, one copy per image, examples) | "keeps … as before", "Files without `images` and maps open as before, and a design with one embedded texture is written as before" (history; the rule "in `data` while no map image is embedded and no image is embedded twice" stays); "versions before it refuse `channel`/`factor`/`tint`", "Older versions of MitCad do not open a file with `images` or maps" → *Older MitCad versions* |
| Built-in wood and panel textures | same heading | "(mitcad#2218)", "(mitcad#2605)"; "Designs do not change … a copy made before … A copy made now" → *In designs* in present terms; "The colour stays" → *The colour* |
| Render settings | `## Render settings` (level 2) | "later sections are added the same way" (a plan, not behaviour); `lights` and `shots` named in the query bullet; the per-call file IO class added from core's *Classes of commands and queries* |
| Render lights | same heading | ticket number; Reorient Design turns lights (code: `document/reorient.rs`, `turn_lights`) added |
| Render output | same heading | "so files of mitcad#47 open with them" → "a file without it has the defaults" |
| Render shots | same heading | "opens in a MitCad older than mitcad#2013; an older MitCad refuses …" → "a MitCad that does not know shots refuses a design with them" |
| Optimize Design: unused resources (mitcad#5143), `unused_resources`, `remove_unused_resources` | Optimize Design: unused resources (one Query and one Command table instead of two headings) | "(mitcad#5142)"; "…and their refusals are unchanged" → "keep their own refusals" |
| Faces coloured on their own as a slicer's filament painting | Appearances › same heading | "the reporter's case" → "a body painted blue and red"; "Unchanged." → "Not painted:"; "`core/3mf` of mitcad#4406" → "`core/3mf`'s" |
| Surrounding bodies | same heading | the maintainers' dated note |
| A conversation saved with a design | same heading | "Builds before it ignore it" → "A build without conversations ignores it"; "a file without one as before" (tests) → "a file without one" |
| Selectable bodies and sketches | Selectable bodies, sketches and occurrences | the stale link `[commands-2.md](README.md)` → the sketch-projections section; the whole-occurrence form merged (below) |
| Material targets | Materials › Material targets | "mitcad#1921" |
| A sketch shown again hides with its next consumer | Sketches hidden while features use them (*A sketch shown again hides with its next consumer*, *The preference*) | "Unchanged: …" → stated as rules (hiding by hand is never undone, the last consumer, projections, 3D sketches) |
| Folder eyes of copied components and of imported designs | The eyes of a component's folders (*Copies*, *The `.f3d` import*, code and tests) | "Before, a reported assembly package showed …" (history) |
| Editing comments and replies | Comments (`edit_comment` row with every field, *Editing* paragraph with every refusal text, the example) | the field table merged into the row; ticket numbers |
| Displacement maps and sets without a base colour image | Texture map sets (maps table, *Displacement*, *No base colour image*, `appearance_image`, code and tests) | "Older versions refuse …; every other design is written as before" → *Older MitCad versions* |
| The appearances query with ids | Appearances (the `appearances` row's `ids`, the *`ids`* bullet) | "Without `ids` the query lists all, as before"; the measurement "about a millisecond of each step" (why the application asks so; history) |
| Materials | Materials (field table, command and query tables, bullets), Built-in materials, Classes, What a body is made of, A body's appearance and its material | "keep the ids bodies always had … now with an appearance each"; "as before, so library parts and scripts that name it are unchanged"; "(made from the dataset before)"; "a design saved before gets it on open" → "a design opened gives it"; "Older versions (before mitcad#1102) … versions before mitcad#1552" → "A MitCad that does not know a class value refuses …" |
| Image references | same heading | "Not yet: … Reorient Design" corrected (contradiction 7); the parent-move limit and the canvas limit kept |
| Material and process notes | same heading | ticket number |
| Comments | `## Comments` (kept at level 2: `mcp_reference_tests.rs` pins it) | "builds before mitcad#1132 refuse unknown top-level fields", "so older versions read it" (history); "A build before mitcad#2010 refuses …" → "A build that does not know comments on the whole design refuses …"; Reorient Design turning comments added (code: `document/reorient.rs`) |
| Material properties | same heading (kept: `model_reference {"section": "Material properties"}` names it) | "no analysis uses them yet" → "no analysis of the model uses them" (checked: only `material.rs`, `material_dataset.rs`, `material_exchange.rs`, `api/materials.rs` and the schema read `youngs_modulus`); "designs and library files from before have none and read as before" → "a file without them has none" |
| New designs from an agent: document_new | same heading | ticket number |
| View › Show of the whole design | Visibility and display › same heading | ticket number |
| Design review | same heading | ticket numbers; the link to *Modeling hints in MCP command results* added from core |
| The eyes of a component's folders | Visibility and display › same heading | "A design saved before it opens with every folder shown" → "A design without it opens with every folder shown, the Joints folders hidden" |
| The design packed for a report | same heading | ticket numbers |
| Folders of the Bodies folder | Visibility and display › same heading | ticket number |
| Line art of the design: model_render's SVG | same heading | ticket number |
| New content under hidden parents is shown | Visibility and display › New content under hidden parents and in an isolation | the GitHub and Cloud cases (the reports that led to it); "Component from Web keeps making … as documented" → present terms |
| In-app tutorials | same heading | ticket numbers |
| Decals | same heading | "do not write decals yet" → present terms; "There is no glTF export" corrected (contradiction 6) |
| Tutorial pages read the design | In-app tutorials › same heading | the table's first header cell `query` → `Request`, so that its rows (`sketch`, `feature`, `bodies`) are not taken for the API's query entries |
| Trace Image | Image references › same heading (the `Command / query` table split into a Command and a Query table) | ticket number; `tools/cli/tests/trace_image_profile.json` added to the tests |

## Fragments in other topics' files

| Fragment (file, section) | Name | Where its facts are now | Edit in that file |
|---|---|---|---|
| assemblies, Selectable of a whole occurrence | `set_selectable` | the `set_selectable` row (occurrence alone, `Make Part:1 Unselectable`, refusals) and the *A whole occurrence* bullet (picks nothing it places, `Unselectable::within`, no undo step when nothing changes, only its own entry when turned off), the file form, `plane_geometry`, code and tests | the section's text replaced by a link (heading kept) |
| assemblies, Joints drawn in the view by their eyes | `set_folder_visible` (`joints`) | `set_folder_visible` row (`joints`, `Show Joints`), the `joints` bullet (hidden until shown, `joints_shown` in the file), the `document` query's `joints` | the bullet replaced by a link; the JSON example stays there |
| assemblies, the same | `set_feature_visible` | "a joint origin has its light bulb": the `set_feature_visible` row | none (a mention) |
| linked-designs, Systems on mount frames …, *Origins of inserted components* | `set_folder_visible` (`origins`) | the `origins` bullet (not drawn or picked, placing and queries work, `show_origins` in the insert's step) | the parenthesis on the command replaced by a link; `show_origins` stays there |
| sketch-geometry, A sketch's own warnings in the sketch query | `acknowledge_warnings` | the row's `uids` and the sketch bullet; the refusals and the undo step as for features | the paragraph cut to one sentence with the link |
| sketch-geometry, Where a sketch of a component placed several times was made | `set_isolation` | none needed (it names the path form) | none |
| sketch-3d, 3D sketches | `set_feature_visible` | the row (`Hide 3DSketch1`, 3D sketches) and the *Sketches* bullet (3D sketches shown) | the clause cut to a link |
| sketch-3d, Intersection Curve | `set_feature_visible` | the row (curve features) | none (a mention) |
| construction-measure, Coordinate System | `set_feature_visible` | the row (coordinate systems) | none (a mention) |
| core, Bindings: values from expressions (table rows) | `set_body_appearance`, `set_face_appearance`, `set_body_material`, `set_body_visible` | each row's `expression` (what the text names, the `switch` example) and its undo step (`Show Body1 When` and the others) | the four rows' first cells made links to the entries, their cells "its entry" |
| core, Queries (row) | `appearances` | the `appearances` row | the row's first cell made a link |
| core, Classes of commands and queries | `create_appearance`, `edit_appearance`, `set_render_settings` | the *Classes* bullet of Appearances and the file IO bullet of Render settings | none (core's rule stays) |
| core, The reference in parts over MCP; Scripts from the timeline; Feature definitions; Modeling hints in MCP command results | several | mentions only; Design review links the hints section | none |
| printing, A filament's variants per printer and nozzle (rows) | `create_material`, `edit_material`, `body_material` | `variants`, `variant`, `slicer` in the material rows; `variant` in the `body_material` row; `variants` in the field table | the rows' first cells made links |
| printing, A filament's colour is its appearance (rows and bullets) | `create_material`, `edit_material`, `set_body_material`, `set_component_material`, `set_body_appearance`, `materials`, `material_conflicts` | `appearances`, `appearance_id` (refused with `appearance`), `component_appearances`, `{}` results, the list growing in the same step, *A body's appearance and its material* (a material's appearances, outside the list, a component's appearance, no colour of its own), `delete_appearance` taking it out of lists and choices | the rows' first cells made links; the filament rules (export slots, purge, library lists, the colour conversion) stay there |
| printing, Print profiles, *Items where they live* (table rows) | `create_material`, `edit_material`, `delete_material` | the `library` forms' fields and results in the three rows (`version`, `path`, `kept`, `removed`; `version` and `origin` refused) and the *Libraries* bullet | the rows' first cells name only the print profile commands, with a link for the material's |
| printing, Purge volumes | `delete_material` | its pairs go with it, in the row | none |
| printing, No material, no printer; Print profiles; Print jobs | `body_material`, `materials`, `set_body_material` … | `print_material` in the `body_material` row; the rest are print rules | none |
| solid-features, New bodies take their source's material and appearance; Copies of patterned features …; Bodies that differ from their component | `body_material`, `set_body_material`, `set_body_appearance` | `made_from` in the `body_material` row; *A body made from another body* bullet (clearing with no material) | none (their rules stay) |
| sheet-metal, Sheet process profiles; Marks, profile layers … | `create_material`, `edit_material` | `sheet_process` in the field table and both rows | none |
| sweeps-surfaces, Tapers, Emboss offsets and decals on general cones and cylinders | `decals` | the general faces, `general_cone`/`general_cylinder` surfaces, the development's origin, the 6-degree pieces, the refusals | none |
| linked-designs, Library textures … | `appearances`, `create_appearance` | `online_texture` named in the listing bullet with a link | none (`embed_library_texture` is that topic's) |
| linked-designs, Materials of inserted components | `set_body_material`, `set_component_material`, `set_face_appearance` | a link from *What a body is made of* | none (linked designs' rule) |
| face-features, Thicken hides its surfaces | `set_body_visible` | a link from the *Bodies* bullet | none |
| import-export (the imports' and exports' appearance and material sections) | `appearances`, `materials`, `set_*_appearance`, `set_body_material`, `set_isolation` | links from Appearances of faces; the rest describe the imports | none |
| build, construction-measure (mentions) | `set_face_appearance`, `body_material` | mentions only | none |
| sketch-projections, Body geometry in a sketch's plane; Out of the plane | `plane_geometry_key`, `set_isolation` | see below | none |

## Not moved: `plane_geometry_key`

`owners.tsv` gives `plane_geometry_key` to this topic (the vote of its
sections). Its description is sketch-projections' "The key of a sketch's
body geometry" (its example and its tests); this file only names it once.
It stays there, and this file links to the body geometry section. The
owner should be sketch-projections (with `plane_geometry`).

## Contradictions decided by the code

1. `set_feature_visible`'s features: the table said a sketch or a
   construction plane, axis or point; sketch-3d added 3D sketches and
   assemblies joint origins. Code: `core/model/src/document/browser.rs:41`
   (`has_visibility`: `joints::placed_geometry`, `makes_curve`,
   `SpatialSketch`), `core/model/src/joints.rs:1004`,
   `core/model/src/features/mod.rs:922`. Written: sketches (planar and
   3D), curve features, construction planes, axes and points, coordinate
   systems, joint origins, with the refusal text.
2. `set_selectable`: "exactly one" of `body` and `sketch` against
   assemblies' occurrence alone. Code:
   `core/model/src/document/selectable.rs:121`,
   `core/mcp/src/schemas/document.rs:1004`. Written: at most one; neither
   with a non-empty `occurrence` is the whole occurrence.
3. `set_folder_visible`'s folders: no `joints` here, `joints` in
   assemblies. Code: `core/model/src/document/display.rs:487-498`,
   `core/mcp/src/schemas/document.rs:674`; the `document` query's entry
   `core/model-api/src/lib.rs:2528-2545` (`joints` only while shown), the
   file's `joints_shown` `display.rs:120`. Written so.
4. An appearance's `class`: the parameter table without `wood`, the
   library's classes with it. Code: `core/model-base/src/material_class.rs:28,50`,
   `core/mcp/src/schemas/appearance.rs:126`. Written: `wood` included.
5. A decal's face: planar, cylindrical and conical here; general cones
   and cylinders in sweeps-surfaces. Code:
   `core/model/src/document/decals.rs:880-907` (`general`, line 1375) and
   its refusals at 1380-1410, the surfaces at 194. Written: every face
   that unrolls flat, with all refusal texts.
6. glTF and decals: "There is no glTF export" against the tint and grain
   texts that name the glTF export. Code: the `export` command warns for
   3MF and USDZ only (`core/model-api/src/exchange.rs:1001-1013`); the glTF
   export is the application's (`app/web/GltfExport`, `app/web/WebGlb.cpp`;
   app/COMMANDS-2.md "glTF files"). Written so.
7. Image references and Reorient Design: "does not follow … Reorient
   Design". Code: `core/model/src/document/reorient.rs:921-925`,
   `core/model/src/reorient.rs:1146-1150` (`turn_image_reference`).
   Written: Reorient Design turns its plane; a move to another parent is
   still not followed (`document/reparent.rs` has no image reference).
8. `set_body_material` with `material: null`: "its component's default,
   steel when none is set" against Materials' "that last steel is no
   body's material". Code: `core/model/src/document/materials.rs:711-735`
   (`body_material_json`: `default` gives the built-in default's fields
   with `print_material`). Written: null is none of its own; `default`
   is steel's fields standing for a density only.
9. `appearance_image`'s maps: core's Queries row lists five (no
   `displacement`), this file six. Code:
   `core/model-base/src/appearance.rs:206` (`MAPS`). Written here with
   `displacement`; core's row is core's topic (left for its rewrite).
10. A texture's `projection`: the model has `box`, `planar`, `uv` and
    `grain` (`core/model-base/src/appearance.rs:712-732`); the MCP schema
    offers `box`, `planar`, `uv` (`core/mcp/src/schemas/appearance.rs:96`).
    Written as the model does; the schema's gap is a follow-up
    (mitcad#5361).

## Review

A fresh reviewer compared the old text sentence by sentence with the new
(the first 557 old lines by a mechanical check of every code token and
code block, plus a read of their new sections) and checked the ten
contradictions against the code: all ten match. Its blockers, fixed in
the branch: the Trace Image table split so that each name has a Command
or a Query row; `set_body_material`'s "or the design's copy of it
reused"; the `appearances` query's `ids` example and code pointer; the
test name `print_files_tests`; the undo steps `Hide Origins` and `Hide
Joints`; "a file without them has none" for the materials and the
appearances of the design file. From its notes: the cross-links to View ›
Show and to Material properties are back, and the Reorient code pointers
are in the text.
