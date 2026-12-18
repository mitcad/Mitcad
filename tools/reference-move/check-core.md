<!-- SPDX-License-Identifier: MIT -->
# Completeness check: the core topic

The rewrite of `core/model-api/src/reference/core.md` into one entry per
name and current behaviour only, checked fragment by fragment against the
file as the move left it (`git show 48528e890e:core/model-api/src/reference/core.md`
plus the section `dev` added since) and against the fragments of the core
topic's names in other topic files (`owners.tsv`). For each old fragment:
every fact is in the new entry, or it is listed below as dropped history.

## Method

- The sections were reordered by subject, not rewritten: every paragraph,
  list item, table row and example of the old file is in the new one, in
  its section or in the section it was merged into. `git diff
  --word-diff` of the two files, after the reorder, shows only the edits
  listed here.
- Ticket numbers were taken out of headings and text (a parenthesis of
  ticket numbers goes; a ticket number before a colon goes and the text
  after it stays). The links named by a ticket (`[mitcad#1855](…)`) keep
  their target with words.
- `build/ref5292/entries.py` (not committed) counted, for each name
  `owners.tsv` gives the core topic, the rows that name it in a table whose
  first header cell names its kind, as `core/mcp/src/reference.rs`
  (`row_lines`) reads them: each of the 59 commands and queries has exactly
  one, in `core.md`.

## Entries and the fragments merged into them

| Name | Entry | Merged from |
|---|---|---|
| `add_feature` | Commands › Timeline and parameters | construction-measure, *A construction plane's or axis's display size with its feature* (row): `display_size` in mm, construction planes and axes only, greater than 0 and at most 1 000 000, left out or null none, one undo step with the add's label; the refusal before anything is added |
| `edit_feature` | Commands › Timeline and parameters | the same section (row): `display_size` null clears, left out keeps, refused before the feature changes, one undo step with the edit's label, `Resize Plane1` when only the size changes |
| `suppress_feature` | Commands › Timeline and parameters | Bindings (row): `expression` a condition, suppressed while it holds (`Holes = 'No'`), undo step `Suppress Extrude2 When`; Bindings' bullet: `Unsuppress Extrude2`, `Clear Suppress When of Extrude2`. The Bindings table keeps a sentence linking to the row |
| `set_units` | Commands › Timeline and parameters | sketch-geometry, *Sketch length decimal places* and *New-design sketch display* (rows): every field, the four undo labels, the refusals' words, nothing changing on a refusal |
| `document` | Queries | sketch-geometry (the two sections' prose): `units` has `sketch_length_decimals`, `sketch_length_decimals_by_unit` (4 for a unit without a choice), `sketch_length_trim`, `sketch_angle_decimals`, `sketch_angle_trim`; core's Fractional inch section: `length_display`. The prose in sketch-geometry links to the row |
| `form` | Queries | parameters, *Options of inserted components* (two rows): `component` or `occurrence`, `library` and `values`, the answers' fields, nothing changes; and from the code (below) `parameters` and `config` |
| `tangent_chains` | Queries › Tangent chains | dress-ups, *Tangent chains* (the whole section): the three forms of the fields table are one row, the bullets as they were. dress-ups keeps its heading and a link |
| `discard_history` (command and query) | Discard History | rows written from the section's own example and bullets; the fields from `core/model-api/src/discard_history.rs:19-45` |
| `placement_features` | Queries › The features that insert, move or join picks | a row written from the section's example and bullets |
| `bodies`, `feature`, `sketch` | Queries | app-and-agents, *Tutorial pages read the design*: its table describes the tutorial bridge's cut answers, not the model's queries; its first header cell is *Tutorial read* now, so its rows are no entries of these names. Nothing moved |
| `form` (feature type) | sweeps-surfaces, *Form: subdivision surfaces…* | not moved: the feature type is a subdivision surface; core holds the `form` query only |

The other names (`add_parameter` … `ungroup`, `auto_fix`, `cache`,
`feature_inputs`, `policy`, `policies`, `project_policy`,
`set_length_display`, `set_policy`, `sketch_supports`) had their one row
in core already; their rows keep every field.

## Owners corrected

`owners.tsv` gave the core topic three names described only in prose, by
its rule for such names (the first section that mentions one). Their
descriptions are in other topics, and the core text only mentions them:

- `plane_geometry`: described whole in sketch-projections, *Body
  geometry in a sketch's plane* (with two subsections); core mentions it
  in Scripts (a spline compared by where it runs). Owner now
  `sketch-projections`.
- `measurements`: the same query as `annotations` (construction-measure,
  *Measurement objects*; drawing-annotations, *Annotations*). Owner now
  `drawing-annotations`, the owner of `annotations`.
- `tangent_chains` stays core's, and its section moved here (above).

## Reworded as current behaviour (the fact kept)

- Identities and names, rule 3: the tie of arcs of one circle, the
  renamed edge settled by where it was (wording only).
- A modelled thread's pieces: a number of the older numbering tells no
  end.
- A face sketch keeps its place: a sketch stored without `placed` (planar
  or 3D) keeps the default rule.
- An edge gone because its faces no longer meet; Tied edges: a design
  file without `edge_places` has no places.
- Values: a slot's own parameter made while the document had another
  unit; a design file holding a unitless slot's parameter in a length
  unit, and how it loads.
- Formulas: the plain syntax parses the same with the spreadsheet forms.
- Fractional inch display: decimals are the default, also for a file
  without the field.
- Feature names are not unique; Copied features keep their names (the
  other names' rules, without "as before"); Features that follow an
  operation change; Failed features in command results; Saved explicit cut
  scopes; Point coordinates as expressions (2D and 3D); command arrays.
- Errors: *Compatibility* became *The exact text*: a client reads
  `error_detail` where there is one, else `error`, the model's exact text;
  the model's own results keep their form.
- Notices: `error` carries only a failure, never the warnings or the
  import note; an import note or infos alone do not make `warning`.
- Design policy: `defaults` is an older name of `hybrid`; *Existing
  designs* became *Designs opened* (stored policies keep their values, an
  owner without one reads the general defaults, an attachment that broke
  older defaults is no violation); a design file keeps its first
  component's stored name; an older file without the first-sketch
  settings reads them as on.
- Design presets: the other Component layout of older designs opens as
  saved and is recognised as Component.
- Feature inputs: "Today a Fillet and a Chamfer" became "A Fillet and a
  Chamfer"; the code paths moved into the parenthesis.
- The `recompute` row: drawings of an older design file whose views were
  pinned to the bodies shown.
- The slow tests' section became *Step times in the logs of slow tests*,
  marked internal (it is about the tests, not the API).

## Dropped as history

- The intro's paragraph on the order of `commands.md`, `commands-3.md`
  and `commands-2.md` and that a new section goes at the end of this file
  (the reference's README holds the rule for the topic files).
- Every ticket number and GitHub issue number in headings and text, and
  "Follow-up of …" (Tied edges).
- The `bodies` row: `kind` "since …, before only with `properties`".
- The `threads` row: the time measuring modelled threads' faces took
  (0.3 to 0.6 s each time the window showed it); and "a result stored
  before … keeps only the walls left without any piece, and a part's wall
  in it is measured at the marker": a result store never reads results of
  another build (Caches › Result store, `build_id`), so no such result is
  read.
- Several queries from one run: that the tests ran over five minutes one
  after another (kept as the rule: such a test runs each case as a ctest
  of its own); "since …" of the rim test's parts.
- A query's answer from a run: the profile areas measured on sampled
  points before they were exact (up to 1.7 % off).
- Errors: that the MCP `error` was the exact text before.
- Notices: "for one release" (twice) and that `error` carried the
  warnings and the import note, joined with `; `, before.
- The slow tests' section: "Six tests … still ran over five minutes in
  the bundle checks after …", "it now does"; the taper's explanation
  "worked out twice (up to some 70 offsets each time)" and "a profile of
  some 300 segments measured all of its 45000 pairs", "the same result and
  message as before" (the rules kept: worked out once, far pairs not
  measured exactly).
- Progress and cancellation: the reported Cut whose preview held Cancel
  for 20 minutes.
- The reference in parts: `WITHOUT_SCHEMA` "(empty now)".
- "as before", "still", "yet", "no longer" where they compared with an
  earlier version (about 40 places); where they compare with an earlier
  state of the design ("a face no longer split", error texts such as `edge
  E{…} no longer exists after Chamfer1`) they stay.

## Contradictions decided by the code

| Name | Fragments | What the code does | Code |
|---|---|---|---|
| `set_units` | sketch-geometry's *Sketch length decimal places* row: any change but the unit's is `Sketch Length Decimal Places`; its *New-design sketch display* row: three labels | unit changed: `Change Units to <unit>`; neither angles nor the lengths' trim changed: `Sketch Length Decimal Places`; only angles' settings changed: `Sketch Angle Decimal Places`; otherwise `Sketch Decimal Places` (so a change of the lengths' trim alone is `Sketch Decimal Places`). Written as the second row | `core/model/src/document/sketch_length_decimals.rs:354` |
| `bodies` | the row: `kind` for every body, "before only with `properties`" | `kind` for every body, none when the kernel cannot tell | `core/model-api/src/lib.rs:5359` |
| `form` | core's row: no fields; parameters' rows: `component`/`occurrence`, `library`/`values` | also `parameters` (values to try, null the row's) and `config` (a row to try) with `component` | `core/model-api/src/parameter_forms.rs:30` |
| `tangent_chains` | dress-ups' table: `faces: true` | `faces` defaults to false; `edge` and `face` optional | `core/model-api/src/tangent_chains.rs:20` |
| `threads` | the row: a result stored before a format change read | results of another build are never used | `core/model/src/store.rs` (`build_id`, module comment) |
| Notices' `warnings` | "stays for one release" | `notice::add_notices` writes `notices` and keeps `warnings` | `core/model-base/src/notice.rs` |

## Headings

Renamed (ticket numbers taken out) or moved under another section; the
links to them were rewritten in the repository and in `anchors.tsv`, and
each has its manifest row: An edge gone because its faces no longer meet
and Tied edges and where they were (under Identities and names);
Fractional inch display and input and Refused expressions in words (under
Values); Recompute All, Suppressing with the dependents, Feature names are
not unique; Features that follow an operation change; Copied features keep
their names; Names by formulas; Discard History; Tangent chains and The
features that insert, move or join picks (under Queries); Long live
queries as model jobs; Several features in one preview (under Preview);
Scripts from the timeline and the three `mitcad-cli run` sections (under
Scripts); References between the entries of a command array; Point
coordinates as expressions (2D and 3D); Design presets of new and closed
designs and A project's design policy and own presets (under Design
policy); Saved explicit cut scopes read what they name; Step times in the
logs of slow tests. The headings the tools pin (Identities and names,
Values, References to geometry, Paths, Feature definitions, Commands,
Timeline and parameters, Queries, Preview, Errors: message, places and
detail, Errors, Adding to the API with its marker, Recompute workers,
Classes of commands and queries, The reference in parts over MCP,
Progress and cancellation, Caches with Memory cache and diagnostics and
Result store) are as they were.
