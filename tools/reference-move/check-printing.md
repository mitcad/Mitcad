<!-- SPDX-License-Identifier: MIT -->
# Completeness check: the printing topic (mitcad#5386)

The rewrite of `core/model-api/src/reference/printing.md` into one entry per
name, current behaviour only (mitcad#5290, phase B). Base: `origin/dev`
e085ef11a8. For each old fragment of this topic's names (`owners.tsv`, owner
`printing`, and the old sections of `printing.md`) this lists where each fact
went, what was dropped as history, and the contradictions the code decided.
Read with `git diff e085ef11a8 -- core/model-api/src/reference/printing.md`.

## How the file is arranged

The old sections keep their order and, where they had no ticket number, their
titles (the 60-odd links into the file keep working). Headings with a ticket
number are renamed; feature sections list their type.

| Old heading | New place |
|---|---|
| Support Regions (mitcad#4406) | `## Support Regions: support_regions` |
| Printable Circle (mitcad#3791) | `## Printable Circle: sketch.printable_circle` |
| Split for the print bed at a plane (mitcad#3779) | `## Split for the print bed: split_for_bed` (with solid-features' "Split for the print bed (mitcad#2691)" and the split bullet of "A body's print orientation") |
| Print Regions (mitcad#3837) | `## Print Regions: print_regions` |
| Slicer keys in print values | same title (level 2 kept: a test pins `also_in` of `edit_print_plate`) |
| Printable bearings | same title (its feature is found by its example) |
| Print analysis | same title |
| Print settings key map | same title |
| Print profiles | same title, split by four subsections: `### The Print property sets`, `### Print libraries`, `### Import from a slicer`, `### Export to a slicer` |
| Purge volumes | same title |
| Print bed faces | same title |
| Print bed face chosen | same title |
| Centered, dropped and oriented on the bed | same title |
| A filament's variants per printer and nozzle | same title |
| A filament's colour is its appearance | same title |
| A body's own print values from the Make tab | merged into "Print profiles" as the paragraph **A body's own values from the Make tab** (no command of its own) |
| Print plates | same title (a test pins its text) |
| Spacing beyond the brims | same title |
| Narrow gaps between bodies printed in place | same title |
| Filament changes at print heights | same title |
| ### Filament changes at planes and faces | same title; its field table merged into the `set_filament_changes` and `filament_changes` rows |
| ### A trial event (mitcad#1800) | merged into "Filament changes at print heights" (the `trial` field of the `filament_changes` row and the paragraph **A trial event**) |
| Print jobs: geometry only or a print project | same title |
| Print service check (mitcad#2214) | `## Print service check` |
| A body's print orientation | same title |
| holes-machine-elements: Printed fit parameters | moved whole to `## Printed fit parameters` (owner of `printed_fit_parameters`); holes-machine-elements.md's three links to it and app/COMMANDS-3.md's point at printing.md |
| solid-features: Bodies that differ from their component | moved whole to `## Bodies that differ from their component` (owner of `make_differences`) |
| solid-features: Split for the print bed (mitcad#2691) | merged into `## Split for the print bed: split_for_bed` |

`tools/reference-move/manifest.tsv` has rows for the new headings (source
`-`); the three moved sections' rows name `printing`. `anchors.tsv` sends the
old anchors of the renamed, merged and moved headings to their new anchors.

## One main entry per name

| Name | Kind | Entry |
|---|---|---|
| `bearing_sizes`, `bearing_values` | query | rows in "Printable bearings" |
| `build_volume`, `print_profiles`, `print_settings` | query | rows in "Print profiles" (`print_settings` was two rows; one now, with the plate, the appearance and the variant merged in) |
| `create_print_profile`, `edit_print_profile`, `delete_print_profile` | command | rows in "Print profiles" (each library form, a row of its own before, is in the same row) |
| `filament_changes`, `filament_change_preview`, `set_filament_changes` | query, command | rows in "Filament changes at print heights" (`filament_change_preview` was in the subsection's table; the subsection's field table and the trial event are in the rows) |
| `make_differences` | query | a row in "Bodies that differ from their component" (prose with an example before) |
| `merge_materials` | command | a row in "A filament's variants per printer and nozzle" |
| `print_estimate`, `print_overhangs`, `print_thickness` | query | rows in "Print analysis" |
| `print_job` | query | a row in "Print jobs: geometry only or a print project" |
| `print_keys` | query | a row in "Print settings key map" (the prose of "Slicer keys in print values" that listed its fields again is a link) |
| `print_min_gap` | query | a row in "Narrow gaps between bodies printed in place" |
| `print_service_check` | query | a row in "Print service check" |
| `printed_fit_parameters` | query | a row in "Printed fit parameters" (one prose sentence before) |
| `purge_defaults`, `purge_volumes`, `set_purge_volumes` | query, command | rows in "Purge volumes" |
| `set_print_bed_face` | command | a row in "Print bed faces" |
| `set_print_orientation` | command | a row in "A body's print orientation" |
| `add_print_plate`, `edit_print_plate`, `move_print_plate`, `delete_print_plate`, `place_on_plate`, `remove_from_plates`, `print_plates`, `plate_layout` | command, query | the prose section "Print plates" (examples and their paragraphs; `reference_tests.rs` `a_print_plate_command_gets_its_whole_section` pins this form) |
| `sketch.printable_circle` | command | the section "Printable Circle: sketch.printable_circle" |
| `print_regions`, `split_for_bed`, `support_regions` | feature | the sections whose headings list them |
| `printable_bearing` | feature | "Printable bearings" (its examples) |

The topic's names that are not external (class `file IO`: `import_print_profile`,
`import_slicer_presets`, `slicer_presets`, `library_items`, `print_library`,
`copy_from_print_library`, `update_from_print_library`,
`decline_print_library_update`, `save_to_print_library`) have one row each too:
`import_slicer_presets` and `slicer_presets` were two rows each ("Print
profiles" and the variants), and the review of updates was a paragraph of its
own.

## Fragments in other topics' files

| Name | Fragment | Done |
|---|---|---|
| `printed_fit_parameters`, `bearing_values` | holes-machine-elements "Printed fit parameters" | moved here whole (above) |
| `make_differences` | solid-features "Bodies that differ from their component" | moved here whole |
| `split_for_bed` | solid-features "Split for the print bed (mitcad#2691)" | merged into the feature's section |
| `bearing_values` | holes-machine-elements "Belt Drive" (`bearing_values` its fitting size) | a mention of the Belt Drive's own logic: kept |
| `build_volume` | app-and-agents "Design review" (the rule reads it) | a mention: kept |
| `delete_print_profile` | app-and-agents "`remove_unused_resources`" (listed among commands) | a mention: kept |
| `print_estimate` | app-and-agents "Materials" (density used by it) | a mention: kept |
| `print_settings` | app-and-agents "Material and process notes" | a mention: kept |
| `print_min_gap`, `print_overhangs`, `print_thickness` | core "Long live queries as model jobs" (the list of job queries) | a mention: kept; the entries say they run in a model job |
| `print_thickness` | construction-measure "Thickness analysis" (its pieces and regions) | a mention: kept |
| `set_print_bed_face` | holes-machine-elements "hole" (a link to Print bed faces) | a link: kept |
| `printable_bearing` | holes-machine-elements "The `at` placement" (it takes `at`) | a field row `at` with a link added to the bearing's table; the shared text stays there |

## Facts dropped as history

Every `mitcad#…` and `GitHub mitcad/Mitcad#…` reference (in text, headings and
parentheses) is gone; none carried a rule. Beyond them, these sentences or
words described a change rather than the behaviour, and were dropped or
rewritten to the behaviour:

- Support Regions: "written as before" (twice; now "get no support marks",
  "written without them"); "no longer there" (now "not there"); "the
  reporter's" (the quote stays as an example).
- Printable Circle: "the reported Ø12 mm, 120° outline" (now "a Ø12 mm …").
- Print Regions: "A body without faces of their own colour writes as before"
  (now "is written with its own material alone").
- Slicer keys: "refused as before" (now "refused as an unknown key").
- Print analysis: "so the thinnest wall is as before" (now "no wall a coarse
  sample finds is lost"); "still found next to edges" (now "found … too");
  "as before" in the orientation's −Z.
- Print profiles: "which no longer do" (now "and choose it no more");
  "`property_sets` is unchanged:" (now what it gives); "unless another design
  saved it since" (now "in the meantime"); "still take it" (now "take it all
  the same"); "a copy of a library item that is shadowed now" (now "a design
  copy of a library item that another item shadows"); the `class` of
  `library_items` "in a design or library file from before classes" (now "a
  material that stores no class"); "the existing package reader" (now "the
  package reader"); "from then on" in the import's colour; "a design imported
  before that keeps some: left out, which is how the export works and no
  warning" (now "left out silently"); "imported before the templates were
  read" (now "imported without its templates read"); "(a design imported
  before)" (now "from an earlier import"); "`meshes` still list" (now
  "list"); "since PrusaSlicer refuses" (now "as PrusaSlicer refuses").
- The Make tab's values: "at the value the body prints with now" (now "with").
- Purge volumes: none beyond the numbers.
- Print bed faces: "it can still be cleared" (now "all the same").
- Centered, dropped and oriented: "a body without a print bed face is no
  longer written where the design has it, off the plate" (now the rule:
  written on the plate); "which are still reported" (now "all the same");
  "a box from the origin lay at the bed's corner" (now "would lie").
- Variants: "Designs and libraries from before have one material per preset
  …; they load unchanged" (now "A design or library may hold one material per
  preset …; they load as they are"); "files from before have none and read as
  they were" (now "a material without them reads with its base alone").
- Colour: "replaces the default with another one as before"; "One from before
  becomes an appearance" (now "A `filament_colour` given to a material
  becomes …"); "still opens" (now "opens all the same"); "as before" twice in
  *A library's material* (now what is written); "from then on" (now
  "afterwards"); "Designs and library files from before load unchanged" (now
  the rule for a material without `appearances`); the test's "an old
  design's `filament_colour`" (now "a design's").
- Print plates: "so a hidden body put on a plate on purpose still prints"
  (now "prints"); "are still set apart" (now "all the same"); "a body's own
  value still wins" (now "wins"); "its count on the plate now" (now "after
  the move"); "`place_on_plate` takes an item … off it" (now said without
  naming the command, so that the command's entry stays the one section: the
  pinned test wants no `also_in` for it).
- Filament changes: "a material the design no longer has" (now "does not
  have"); "gone or no longer flat" (now "not flat"); "The slicers still write
  the tool change" (now "all the same"); the PrusaSlicer bullet "is not changed
  by these: it writes a colour change … and no second filament" (merged into
  the PrusaSlicer bullet above it).
- Print service check: "A future cloud print upload must ask" (now "MitCad has
  no print service upload; one must ask …", with a link to
  docs/print-service.md, which describes it as a future service).
- Print orientation: "else along the design's −Z as before" (now "else along
  the design's −Z"); "(as `print_bed_face`, which stays)" (now "beside
  `print_bed_face`").
- Printed fit parameters: "their existing JSON API defaults", "old files",
  "Plain Hole has no new clearance field" (now "their JSON API defaults",
  "files", "no clearance field of a fit").

Nothing else was dropped: every field, default, limit, refusal, message,
undo text, file form, test and code path of the old fragments is in the new
file (spot checks: the support painting's bit format, the bearing's section
formulas, the thin-wall rules, every Bambu-family file rule, the plates' grid
rules, the M600 and `G92 E0` rules, the print service messages).

## Facts merged from one place into another

- `print_settings`: the plate field and its `from: plate` (Print plates), the
  `appearance` (colour), `variant`, `variants` and a value's `variant`
  (variants) are in its one row.
- `import_slicer_presets`: `printers`, `merge_separate`, `merged` (variants),
  the `review`, `update_print_settings` and `updated` (the review paragraph)
  are in its one row; the review's rules are the paragraph **Reviewed updates
  of a library's filaments**.
- `slicer_presets`: the filament preset's `filament`, `printers`, `same` of a
  filament of several presets, a slicer's `printers` and `merge` (variants),
  and `review_updates` are in its one row.
- `library_items`: `appearances` and `carried_appearances` (colour section),
  `bare_name`, `name_nozzle`, `printer_names`, `variant_printer`, `nozzle`,
  `for_printer` and `printers` (named in its row; their rules stay in the
  paragraphs under it).
- `purge_volumes`: a slot's `appearance` and the naming of a material in two
  slots (colour section) are in its row and the slots bullet.
- `filament_changes`: `start`, `choices`, `source`, `place`, `at`, `body`,
  `places`, `left_out`, `warning`, `found_as`, `event` (the planes and faces
  table) and `trial` (the trial event) are in its row; the export's
  `filament_changes` gets `source`, `at` and `body`.
- `set_print_bed_face`: that its null takes a direction away too, and that it
  splits for the print bed again (print orientation, split sections).
- `bearing_values`: the prospective fit defaults and "changes nothing"
  (printed fits).
- The export's filament slot per material and appearance, and the warning
  counting those slots (colour section), are in **Export to a slicer**.
- Print Analysis' Bed face filled from a body's print bed face (Print bed
  faces) is in "Print analysis"; the `min_gap` default (narrow gaps) is in the
  analysis' field table.

## Contradictions, decided by the code

1. **The cancel message.** "Print analysis" said a canceled query is
   rejected with `the computation was cancelled`; "Narrow gaps" said
   `the computation was canceled`. The code: `ModelError::Cancelled`
   (`core/model-api/src/print.rs:386`, `:789`) displays
   `Cancelled::MESSAGE`, `"the computation was canceled"`
   (`core/model-base/src/monitor.rs:109`, `core/model-base/src/values.rs:59`).
   Both entries say `canceled`.
2. **What a print orientation change recomputes.** `set_print_bed_face`'s
   row said "nothing but print-shaped holes"; `set_print_orientation`'s said
   "print-shaped and print-bridged holes, as `set_print_bed_face`"; the split
   bullet said "Setting or clearing a body's orientation splits again". The
   code: both commands pass `print_shaped_holes()`, true for holes with a
   print shape or print bridging and for splits for the print bed
   (`core/model/src/document/print_bed.rs:253-262`, used at `:221` and
   `:350`). Both rows say print-shaped and print-bridged holes and splits for
   the print bed.
3. **A material's `filament_colour`.** "Print profiles" (Inheritance) said
   the filament takes "when it sets no colour, its appearance's colour as
   `filament_colour`" (a material's own colour first); the colour section
   said a material keeps no `filament_colour` and the appearance's colour is
   always written. The code: `filament_values` removes the material's
   `filament_colour` and inserts the appearance's display colour
   (`core/model/src/document/print_settings.rs:900-928`, "always that
   appearance's, never a colour of the material's own"). Inheritance says the
   colour of the appearance it prints with.
4. **The colour purge defaults come from.** "Purge volumes" said a material
   without values takes them from "its `filament_colour`, else its
   appearance's". The code: the slot's colour is the effective
   `filament_colour` (`core/model/src/document/purge_volumes.rs:218-222`,
   `print_purge.rs:135-137`), which is always the appearance's (item 3). The
   entry says "the colour of its appearance".

## Fragments of other topics' names left in printing.md

Their owners' workers move them (owners.tsv); this rewrite kept them as
fragments, cleaned of ticket numbers and history, in the same places:

- app-and-agents: `create_material`, `edit_material`, `delete_material` (the
  library forms table in "Print libraries"; the variant and appearance rows),
  `set_body_material`, `set_component_material`, `set_body_appearance`
  (colour), `body_material` (variants), `materials`, `material_conflicts`,
  `appearances` (colour prose).
- parameters: `set_property`, `remove_property` (Print property sets, Make
  tab); construction-measure: `add_analysis`, `edit_analysis`, `analyses`,
  `interference`, `measure`; core: `bodies`, `auto_fix`, `feature_inputs`,
  `add_feature`; linked-designs: `library_parts`, `parts_list`;
  import-export: `mesh_remove`; others as `owners.tsv` lists them (mentions).
