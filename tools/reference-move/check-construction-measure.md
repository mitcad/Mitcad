<!-- SPDX-License-Identifier: MIT -->
# Completeness check: construction-measure

The rewrite of `core/model-api/src/reference/construction-measure.md` into
one entry per name (mitcad#5297, phase B of mitcad#5290), checked against
the old fragments: the topic file as the move left it (commit
`b663164480`) and the fragments of this topic's names in other topics'
files that were moved here. For each old fragment: where its facts are
now, and what was dropped as history (ticket numbers, "now", "as before",
the story of a fixed bug).

How it was checked: every sentence of the old fragments was matched
against the new file (a sentence found whole, or its closest sentence by
similarity); each sentence below 0.75 similarity was read against the new
entry by hand. All of them are in the new text in other words or are
listed below as dropped.

## Entries

| Name | Kind | Entry (heading) |
|---|---|---|
| `construction_plane`, `construction_axis`, `construction_point` | feature | `### construction_plane, construction_axis, construction_point` |
| `coordinate_system` | feature | `### coordinate_system` |
| `measured_parameter` | feature | `### measured_parameter` |
| `add_construction_set`, `activate_construction_set`, `deactivate_construction_set`, `set_construction_set_members`, `rename_construction_set`, `delete_construction_set`, `construction_sets` | commands, query | `## Construction sets` (one table row each) |
| `add_selection_set`, `set_selection_set_members`, `rename_selection_set`, `delete_selection_set`, `selection_sets` | commands, query | `## Selection sets` |
| `datums`, `datum` | queries | `## Datum queries: datums and datum` |
| `set_datum_screen_size` | command | `#### Display size and Keep Screen Size` |
| `measure` | query | `## Measure` |
| `add_measurement`, `rename_measurement`, `set_measurement_color`, `set_measurement_visible`, `set_measurement_kind`, `delete_measurement` | commands | `## Measurement objects` |
| `properties` | query | `## Physical Properties` |
| `add_center_of_mass`, `set_center_of_mass_visible`, `delete_center_of_mass`, `center_of_mass` | commands, query | `## Center of Mass` |
| `add_analysis`, `edit_analysis`, `set_analysis_visible`, `rename_analysis`, `delete_analysis`, `analyses` | commands, query | `## Analyses` |
| `section_plane`, `section` | queries | `## Section Analysis` |
| `draft_analysis` | query | `## Draft analysis` |
| `min_radius_analysis` | query | `## Minimum radius analysis` |
| `minimum_distance` | query | `## Minimum distance` |
| `surface_analysis` | query | `## Surface quality analyses` |
| `accessibility_analysis` | query | `## Accessibility analysis` |
| `thickness_analysis` | query | `## Thickness analysis` |
| `symmetry_check` | query | `## Symmetry Check` |
| `curvature_comb` | query | `## Curvature comb` |
| `interference` | query | `## Interference` |
| `edge_continuity` | query | `## Continuity analysis` |
| `check_geometry` | query | `## Check geometry` |
| `compare_step` | query | `## Comparison of bodies by their surfaces` (no owner in `owners.tsv`; its row was in this file) |

Each command and query has exactly one table row in the reference (a
table whose first header is `Command` or `Query`). The rows of
`add_feature` and `edit_feature` that described `display_size` (names of
`core`) became prose under *Display size and Keep Screen Size*, so that
those two keep their one entry in `core.md`. `section_plane`,
`edge_continuity`, `check_geometry` and `analyses`, which had only prose
or field tables, have a row now.

## Old fragments of this file

| Old heading | Now | Dropped as history |
|---|---|---|
| construction_plane, construction_axis, construction_point (intro, links, datum_links, sketch links) | same heading; *Geometry of other components* | ticket numbers |
| the definitions table | same table, plus rows for `lying_along_path`, `normal_to_line`, `average`, `body_center` (defined in their own sections before); the path's forms moved to *Paths* | ticket numbers in rows |
| straight edges, flat faces, round faces | *How the references read edges and faces* | ticket numbers; "since mitcad#1863" (the `faces` and `edges` queries read them the same way); "still" |
| path ends, the plane's frame, failures, `preview` adds `datum` | the entry's intro and *Paths* | — |
| Plane Along Path's path limits in its preview; Plane Along Path's Distance handle; Point Along Path reports its path limits | *Path limits in the preview* (one text for planes and points) | GitHub numbers; "Both read 0 and `[0, 0, 0]` when absent (an older report)": the serde default of a stored preview without `at` and `tangent` (`PathLimits`, `core/model/src/features/construction/plane.rs:638`), no behaviour of the API |
| Plane Lying Along Path and Plane Normal to Line | same title; its "sketch paths along any curve" in *Paths* | "measured exactly as before" → "measured exactly"; "has no tool for them yet" → "has no tool for them" |
| Point at the Average of Points | same title | "yet" |
| Construction points offset from a face and at coordinates | *Points offset from a face and at coordinates* | GitHub number |
| Point at Body Center of Mass | same title | ticket number |
| A construction plane's or axis's display size with its feature, and Keep Screen Size | *Display size and Keep Screen Size*; the `add_feature`/`edit_feature` rows as prose | "It starts off for every feature" → "It is off for every feature until set" |
| Construction planes, axes and points as sketch references | same title (level 4 under the features) | ticket number |
| Construction planes moved into a component placed differently | same title (level 4) | "as before", "keep their refusal" → "are refused"; the link to the old file's section now goes to `assemblies.md`, *Choosing an existing or new destination* |
| Coordinate System | `### coordinate_system`, *Exports in a frame* | GitHub number; added: no path limits and no `drawn` (said in the path limits and `drawn` fragments) and a link to Move/Copy's coordinate system frames |
| Measured Parameter | `### measured_parameter` | GitHub number; "It follows the bound length's pattern (mitcad#375)" → "As a bound length's value"; "(mitcad#4787)" |
| Construction sets | same title | GitHub number; "a design saved before has none and keeps its Browser as it was" → "a design without them has none" |
| Selection sets | same title | ticket numbers |
| Commands › Analyses (intro, table, `def` forms, section def, occurrence, angle, the list of `def` types) | *Analyses* (the type table with default names and what the `analyses` query adds; the rules) and *Section Analysis* | the list of ticket numbers; "older analyses infer a component's unique placement" → the rule for every analysis (decision 5); "Analyses without an angle are written as before; a MitCad older than mitcad#823 refuses a design with these fields" |
| A section through a pick | same title | "A MitCad older than mitcad#1769 reads such an analysis but cannot find its plane, and refuses a design with one turned without an `axis`" |
| Queries › Analysis queries (table and bullets) | each query's own entry: `datums`/`datum` → *Datum queries*; `properties` → *Physical Properties*; `measure` → *Measure* (and its selections → *Selections by names and as entities*); `interference` → *Interference*; `section` → *The section query and the shapes*; `compare_step` → *Comparison of bodies by their surfaces*; units split between *Measure* and *Physical Properties*; `Document::analysis` in *Measure* (all six), and at `section` and `compare_step` | ticket numbers |
| `analysis_shape` table, mesh bodies, `world`, the shape requests' `occurrence` | *The section query and the shapes*; the datum shape also named in *Datum queries* | "preserving the original API" |
| Section Analysis of many bodies / off the UI thread / over a feature preview / past every body | same titles (level 3 under *Section Analysis*) | "is read since mitcad#2633; before, its failure was the error of every section of the body" → "is read like any other"; "the reported design of GitHub #764" → "a reported design" |
| Physical Properties' extent | *Placed bodies, boxes and topology* | ticket numbers |
| An assembly's Volume, Area and Mass as totals of its components | *Volume, Area and Mass of a component* | "Area is new on a component"; "`Thickness`, `Length` and `Kind` and a body's values are as before; a component without sub-components has the values it had, now with `Area`" → "A component without sub-components has its own bodies' values"; "as before" (rows and quantities; the title block's `{mass}`) |
| A comparison cut short measures both sides and every face | *Comparison of bodies by their surfaces* | the story of the fault (31 faces, 561 points, the corner faces 0.067 mm off read as within 0.00001 mm); "Now"; "still give no points (mitcad#5063)" → "give no points" |
| Measure: a toroidal face's ring | *A toroidal face's ring* | "as before" (the other picks' `circle` and `axis`; the tests' "unchanged" and "as before") |
| Check geometry | same title | GitHub and ticket numbers |
| Curvature comb: 3D sketch curves, tightest bends, a radius limit and a reading; Undefined curvature in the curvature comb; Curvature comb | *Curvature comb* (the row extended with `limit`, `read`, `undefined`, `tightest`, `smallest`, `reading`) | "Nothing else of the comb changes: its teeth, inflections, `tightest` and `smallest` are as before, and Curvature Comb draws as before" → "are read as on any curve, and Curvature Comb draws it" |
| Measure's live readout: boundary length and the click | *Boundary lengths of a face* (`boundary_length`, `sweep`) and *Where a pick was clicked* (`a_at`, `b_at`) | ticket numbers |
| Measure: a planar face's / a curved face's Outer and Inner boundary lengths | *Boundary lengths of a face* (one text) | "`boundary_length` and every other field are as before"; "Planar faces, bodies, edges and several faces are unchanged"; "(the reported case)" |
| Symmetry Check | same title | GitHub number |
| Measure in the design | same title | "(mitcad#981: a moved copy of a body with modelled threads took seconds, each time the selection card measured a face of it)" (why the rigid case measures without a copy); "as before" (root bodies); "existing callers do not lose the minimum" and "the raw Offset remains in the text output for callers that read that field" → "are always the finite shapes' closest-point measurement", "the text output keeps the Offset line" |
| Selections by names and as entities | same title; the selection forms of the old *Analysis queries* bullet joined it | ticket number |
| Bounded face separation | same title | "Without it the existing result is unchanged" → "Without it the result has no maximum"; "currently"; "Existing `offset` still means" → "`offset` means" |
| Measure with axes | same title | "as before" (the kernel's angles) |
| Measurement objects | same title | "since mitcad#702 they are" → "are"; ticket numbers; "(seconds for two walls with rows of holes)", the cost of the general distance that the parallel-faces rule avoids (the rule itself is in *Measure*, and Measurement objects refer to it) |
| Center of Mass | same title | ticket numbers; added: `volume` is of the bodies counted (decision 2) |
| How volumes and areas are computed | same title (level 3 under *Physical Properties*) | ticket numbers |
| Draft analysis | same title | ticket number; "Run inside a model job" → "It runs as a model job" (it is one of `JOB_QUERIES`, `core.md`, *Long live queries as model jobs*) |
| Minimum radius analysis | same title | as for Draft analysis |
| Minimum distance | same title; the cancel of one distance measurement (from *Long analyses bounded*) | ticket numbers |
| Surface quality analyses | same title | ticket number |
| Accessibility analysis | same title | ticket number |
| Thickness analysis | same title | ticket numbers |
| Long analyses bounded | split: the interference warning and the Interference command as a job → *Interference*; one distance measurement → *Minimum distance*; the assembly path and a summary → *Cancelling long analyses* | "what bounds them now"; "Outside a job nothing stops it, as before" → "outside a job nothing stops it" |

## Fragments moved here from other topics

| Old place | Now | Left there | Dropped as history |
|---|---|---|---|
| `assemblies.md`, *Interference checks kept in the document (mitcad#2664)* | *Interference checks kept in the document* (level 3 under *Interference*) | the heading and a link | ticket number |
| `assemblies.md`, *Interference where the design places the bodies (mitcad#2685)* | *Interference* | the heading and a link | "(the bodies the check took before, each where it is placed …)"; "so checks kept before read as they were"; "A design with only root bodies answers as before" → "a design with only root bodies has neither [`occurrences`, `occurrence_names`]"; "The minimum volume and a model job's Cancel work as before" (the row gives `min_volume`; the job is described); the tests' "(old and new form)", "answering as before" |
| `assemblies.md`, *Exploded views (mitcad#2113)*, the paragraph **Measure** | *Measure in an exploded view* | a sentence with a link | ticket number |
| `app-and-agents.md`, *Display size of construction planes and axes (mitcad#1748)*, the bullet *Where it is drawn* (the `drawn` table and its rules) | *Datum queries: datums and datum* | a shortened bullet with a link | ticket and GitHub numbers |
| `app-and-agents.md`, *Material properties*, the `material_properties` of `properties` | *Units, decimals and material values* | the sentence's start with a link; the parts list's columns stay there | ticket number |
| `parameters.md`, *Decimals of physical properties (mitcad#3189)*, the bullet *The `properties` query* | *Units, decimals and material values* (`decimals`) | the bullet's start with a link | — |
| `parameters.md`, *Physical Properties in metric or imperial units (mitcad#2905)* | *Units, decimals and material values* (`units`, `material_properties_by_units`, the values the model's) | the heading and a link | "as before" |
| `parameters.md`, *Property value formats*, `thousands_separator` in the `properties` answer | also in the `properties` row and *Units, decimals and material values* | the sentence (it is the setting's effect) | — |
| `sweeps-surfaces.md`, *Free edges as axes and along paths (mitcad#2889)*, the bullet *Along a path* | *Paths* | the bullet's start with a link | "Before mitcad#2889 such a path was refused there" |

Fragments that only mention a name (a field of another query that is
called `section` or `properties`, a drawing's datum label, the `measure`
of a weld, the model jobs of `core.md`, the print and point cloud
analyses' own sections) stay where they are: they describe their own
topic's names. *Long live queries as model jobs* (`core.md`) is linked
from the analyses that run as jobs.

## Decisions where fragments disagreed or were incomplete

1. **`add_analysis`'s default names.** The command row listed eight
   (`Section`, `Print`, `Draft`, `Deviation`, `MinRadius`, `MinDistance`,
   `Accessibility`, `Interference`); the kinds' own sections named
   `Zebra`, `Curvature`, `Isocurves`, `Environment`, `Thickness`,
   `CurvatureComb`, `Symmetry`. The code: `AnalysisDef::name_stem`,
   `core/model/src/document/analyses.rs:114-132`, has all fifteen; the
   *Analyses* type table lists them and the row points to it.
2. **Center of Mass against the `properties` total.** *Physical
   Properties' extent* said the total "over every body (…, every body of a
   material)" is the `center_of_mass` query's; *Center of Mass* said so
   "when every body has a material", and gave `volume` without saying
   which bodies. The code: `center_of_mass_json`,
   `core/model-api/src/center_of_mass.rs:44-60`, skips a placement without
   a material before it is added (`continue`), so its `volume` leaves those
   bodies out, while `properties` counts their volume. Written: equal when
   every body has a material; the Center of Mass `volume` is of the bodies
   counted.
3. **A comb's `max_curvature` and `min_radius`.** *Curvature comb* read
   them with the teeth (a walk of 8 per tooth, at least 400 steps);
   *Curvature comb: 3D sketch curves…* said they are the tightest bend's.
   The code: `core/model/src/curvature_comb.rs:834`
   (`max_curvature: tightest.map_or(most, |t| t.curvature.max(most))`) and
   `core/model-api/src/curvature_comb.rs:305-306` (`min_radius` its
   reciprocal): the tightest bend's. Both walks hold for what they place:
   the teeth `(teeth * 8).max(400)` (`curvature_comb.rs:760`), the
   tightest bend `WALK_STEPS` 512 and `SPAN_STEPS` 16
   (`curvature_comb.rs:283-284`).
4. **Which analyses are drawn.** The commands table said an interference
   check is never shown; the code: `AnalysisDef::is_drawn`,
   `core/model/src/document/analyses.rs:110-112`, is false for
   `Interference` only. Written so in *Analyses*.
5. **A section's reference without an `occurrence`.** *Analyses* said
   "older analyses infer a component's unique placement". The code
   (`core/model/src/document/analyses.rs:703`: "analyses without one
   resolve a component reference only if unique") does so for every
   analysis without the path. Written as the rule.
6. **`at` and `tangent` of `path_limits` when absent.** "Both read 0 and
   `[0, 0, 0]` when absent (an older report)": `#[serde(default)]` on
   `PathLimits::at` and `tangent`
   (`core/model/src/features/construction/plane.rs:638-641`), the reading
   of a stored preview; every preview the API gives has them
   (`PathLimits::standing_at`). Dropped.
7. **A kept interference check whose body's occurrence is gone.**
   *Interference checks kept in the document* said it is told apart,
   after the gone bodies ("the occurrence of one of its bodies is not in
   the design …", "the occurrences of 2 of its bodies …"); *Interference
   where the design places the bodies* said the body counts as gone ("one
   of its bodies is not in the design …"). The code:
   `Document::interference_check`,
   `core/model/src/document/analyses.rs:1285-1309`, counts a body whose
   kept occurrence no longer places its component among the gone bodies,
   with the one message ("one of its bodies …", "n of its bodies …"); the
   other message is nowhere in the code. Written so.
8. **`interference`'s `min_volume`.** The row's default 1e-6 mm³ agrees
   with the code (`min_volume`, `core/model-api/src/analysis.rs:225`).

## Links and citations changed outside the file

- Links to renamed headings: `core/import-solidcraft/docs/solidcraft.md`,
  `core/import/docs/f3d.md`, `core.md`, `import-export.md`,
  `parameters.md`, `sketch-geometry.md`.
- Citations of headings by name: `app/COMMANDS.md`, `app/COMMANDS-3.md`,
  `app/framework/Command.hpp`, `app/commands/ConstructCommands.cpp`,
  `app/commands/InspectCommands.cpp`, `core/model-api/src/physical_extent.rs`.
- New headings have rows in `manifest.tsv` (old file `-`).
