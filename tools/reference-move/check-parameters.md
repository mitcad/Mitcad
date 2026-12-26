<!-- SPDX-License-Identifier: MIT -->
# Completeness check: the parameters topic

The rewrite of `core/model-api/src/reference/parameters.md` into one entry
per name (mitcad#5294, phase B of mitcad#5290). For each old fragment of
the topic's names (`owners.tsv`, owner `parameters`) and each old section
of the file: where its facts are now, what was dropped as history, and
the contradictions the code settled. "Old" is the file as phase A moved
it (`git show 48528e890e:core/model-api/src/reference/parameters.md`).

## Entries

Every name the topic owns has exactly one table row in a `Command` or
`Query` table of the topic files:

| Section | Names |
|---|---|
| Parameters › Formula assistance | `formula_help` |
| Parameter commands and queries › Move to User Parameters | `move_to_user_parameters` |
| › Where Used of a parameter | `parameter_uses` |
| › Parameters by model location | `parameter_locations` |
| › A parameter's range tried on a copy | `parameter_range` |
| › Parameters as CSV | `parameters_csv`, `parameters_csv_preview`, `import_parameters_csv` |
| Tables | `set_table`, `rename_table`, `rename_table_column`, `delete_table`, `tables` |
| Tables › Tables as CSV | `table_csv`, `table_csv_preview`, `import_table_csv` |
| Configurations › Commands and queries | `set_configurations`, `apply_configuration`, `configure` (command and query), `configurations`, `check_rules` |
| Configurations › Configurations and tables | `generate_configuration_rows` |
| Configurations › Filling a closed table | `configuration_rows_csv`, `configuration_rows_csv_preview`, `import_configuration_rows_csv` |
| Options of inserted components | `set_component_parameters`, `set_occurrence_parameters`, `library_source` |
| Properties | `set_property`, `remove_property`, `define_property_type`, `edit_property_type`, `remove_property_type`, `property_sets`, `property_types`, `property_search` |
| Properties › Property value formats | `set_physical_decimals`, `set_thousands_separator`, `physical_decimals` |
| Properties › Property forms | `save_property_form`, `remove_property_form`, `apply_property_form`, `import_property_forms`, `property_forms`, `property_form` |
| Properties › Design properties | `set_design_summary`, `design_properties` |

`build_place` is listed in `owners.tsv` under this topic (its first row
was in "Options of inserted components"), but it is a BUILD command whose
entry is the row of [BUILD's Commands](../../core/model-api/src/reference/build.md#commands).
Its row here became a line of the "What options add to other commands
and queries" table, which is no `Command` table, so that the name has one
entry. The fact of that line (`part.parameters` beside `part.config`, the
command's own `parameters` win, the cut length is `length`'s) is for the
build topic (mitcad#5308) to merge into its entry.

Rows of other topics' names that were in a `Command` or `Query` table here
(`insert_component`, `form`, `components`, `library_parts`, `parts_list`,
`update_library_parts`) became lines of that same non-entry table, every
fact kept, so that each keeps one entry in its own topic.

## Old sections, fact by fact

- **Move to User Parameters: a model parameter of a feature or a sketch
  (mitcad#4788)** and its `### move_to_user_parameters`: the fields,
  result, undo step names, the twice-given name, every refusal with its
  words, the application's menu, code and tests are in the entry. The
  opening ("Follow-up of Values: … a feature's value had no such step")
  is reworded to the rule that holds: `sketch.set_dimension` with the bare
  name moves a dimension's parameter, a feature's value has only this
  command. Dropped: "Follow-up of", "now by its name" (history wording).
- **Property value formats (mitcad#4791)**: own decimals (types, 0 to 6,
  file field, refusals of the file, `set_property`'s `decimals`, the undo
  step `Decimals of <key>`, the three refusal texts, the answer's
  `decimals`), `shown_decimals`' order, computed values taking the
  design's, the Thousands separator (command row, query field,
  `properties` answer, file, the grouping rule and its examples, what is
  not grouped), where both apply (the places list, `value_text`), the
  ungrouped `edit_text` and `properties_plain`, code and tests: all in
  "Property value formats". Merged with "Decimals of physical properties"
  below into one section. Dropped: "now takes the design's decimals too"
  (kept as a plain fact), "absent in older files", "as before" (twice),
  "off in older files".
- **Which components have options (mitcad#2865)**: whole, under "Options
  of inserted components".
- **Properties in drawings' notes and texts (mitcad#5049)**: whole, under
  "Parameters and properties in drawings' texts"; the sheet's values and
  empty values (mitcad#5145) as bullets; the "Unchanged" bullet as "The
  parameters" (what it named keeps its meaning, with a link). The
  `add_drawing_annotation` `type` details of the opening are in the
  sibling section "Parameters in drawings' texts" ("Where"). Dropped:
  "(as before)" twice.
- **Where Used of a parameter (mitcad#3112)**: whole. Dropped: the
  reporter's issue number (GitHub mitcad/Mitcad#955); the purpose stays.
  The "component" field's ticket (mitcad#3308) dropped from the text and
  the tests' list.
- **Decimals of physical properties (mitcad#3189)**: the command and the
  query rows (the query's row has `thousands_separator` from mitcad#4791),
  the file field, the rounding rule and examples, the `properties` query,
  title blocks, a title block's design parameters (mitcad#3370), a
  drawing's parts list, the automatic texts, the exported script, code and
  tests: in "Property value formats". Dropped: "those of before" (the
  automatic texts are listed as they are), "still" (a stored Mass is
  preferred), and the sentence "the `parts_list` query (the Bill of
  Materials) keeps its texts" (contradiction 5 below).
- **Parameters by model location (mitcad#3255)**: whole. Dropped: the
  reporter's issue number (GitHub mitcad/Mitcad#957).
- **Property forms (mitcad#3247)**: whole.
- **Property values that refer to other values, and linked designs'
  properties (mitcad#4504)**: split into "Values that refer to other
  values" (every fact, as bullets), the `Thickness` paragraph (into
  "Properties": the table's body and component rows and the paragraph
  after it; "at the marker" kept) and "Linked designs' properties"
  (whole). Reworded: "A circle in an older file stays as written where it
  closes" as "A file that holds such a circle opens, and the value stays
  as written where the circle closes"; "a value the design no longer
  gives" as "a value the design stops giving"; "a design saved before
  opens with the values it had" as "a design opens with the values it was
  saved with"; "Chosen parts …, Copy inserts … and a linked board's
  properties … are unchanged" as "Chosen parts of a design do not take
  them so; a Copy insert copies the properties as they are; a linked
  board's properties follow its file". Dropped: "Additions to
  Properties", "as before" (twice), "now of source `linked`".
- **Configurations: options, rows and rules**, **The table**, **Open
  options of a closed table**, **Rules**, **The cascade**, **Commands and
  queries**: whole, headings kept (anchors in docs and the app). The
  table's fields list `open` (from "Open options"). The rows bullet says a
  closed table's row gives every option a value "but its open options"
  (from "Open options"). The cascade's trigger list adds "a table edit"
  (from "Configurations and tables"). The old-table bullet is titled "The
  old form"; its rule holds. The `configure` command row and the four
  `configure` query rows are merged (contradictions 2 and 6). Dropped:
  "(before mitcad#798)", "as tables did before mitcad#798", "as before
  mitcad#799", the ticket numbers of the UI's words, rules, rule
  problems' places and the Rust list.
- **Allowed values**: moved under "Parameters" (it is a parameter limit;
  the anchor `#allowed-values` stays); the column form (from
  "Configurations and tables") is named in its first paragraph and in the
  commands' bullet.
- **Options of inserted components**: the opening, the example, "How it
  is made", "Options belong to the component", "The source's rules hold",
  "Parts list and designation", the rows of `set_component_parameters`
  (three rows merged into one: fields `component`/`occurrence`,
  `parameters` with `true`/`false` and `null`, `config`; result with
  `occurrence`, `reused`, `removed`; the naming rule and the unsaved
  design's folder as the "Names" bullet; "variants change too" in "Options
  belong to the component"), `set_occurrence_parameters`, the
  `configure` query's component and library forms (paragraphs after the
  non-entry table), "A part's rows" (into the component form's
  paragraph), "A library source's design" (`library_source`'s row and a
  paragraph), the library commands table, "A design with components"
  (with the fact from linked-designs that `set_component_parameters`
  configures the kept source again and updates the tree in place, and a
  link), Rust and tests. Dropped: the ticket numbers.
- **Configurations and tables**: whole, as a subsection of
  "Configurations". "`set_table`'s answer lists every move …, and so does
  `import_table_csv`'s" reads "the command's answer lists every move".
  `delete_table`'s refusals are merged into its row (contradiction 1).
- **Properties**: the levels, owners, types, values, sources, worked-out
  values (table), library overrides, the command and query rows, the
  `properties` query note, the file, copies, the imports (as "Imports"),
  tests. The `set_property` row takes the facts of mitcad#4791
  (`decimals`, the undo step names), mitcad#4504 (the filled-in answer,
  the refused circle), mitcad#2138 (the blank Part number and Description;
  moved to a bullet after the table) and the print fields of the schema
  (`library`, `project`, linked to Print profiles). `property_sets` gains
  `edit_text` (from mitcad#4791). The file entry lists `decimals`.
  Reworded: "set back to the source's value it is no longer edited" as "a
  value set back to the source's is not edited". Dropped: the hypothetical
  ".rvt … were the import to make a component per element type, they
  would go on it" (no current behaviour), the ticket numbers.
- **Parameter limits**: whole, as a subsection of "Parameters". `limited`
  lists `values` too, and the `limits` list names `values`,
  `values_value`, `values_text` (from "Allowed values"). The sentence of
  "Formula assistance" on limits ("Limits continue to use `set_parameter`
  …; setting a formula and its limits together remains one undoable
  parameter command") is here: "Edit Formula sets a formula and its
  limits the same way, in one undo step". Text parameters' limits:
  contradiction 4.
- **Parameters as CSV**: whole; the tables are split into a `Query` and a
  `Command` table so that each name has a row the reference tool reads.
  The command's row gains `moves` (from "The cascade"), and a
  "Configurations" bullet says the cascade runs after an import (from
  "The cascade"). The `skip` action: contradiction 3.
- **Text parameters**: whole. "every expression that parsed before parses
  and evaluates the same" reads "an expression without texts parses and
  evaluates as there"; "as older designs keep it" reads "as some designs
  keep it".
- **Formula assistance**: the query's fields and answer are in its row
  and bullets; every fact kept (the catalog, `signature`, `result`,
  `selection`, `LET` bindings, actual dimensions, errors with message and
  range, read-only, `units`, `tokens` and their kinds, `tokens_only`, the
  equation curve's variable, `variable_unit`, the templates). From core's
  "Refused expressions in words": `error`'s `message`, `detail`, `start`,
  `end`, a `selection`'s `error`, and the `unit` field with Add User
  Parameter's use of it (core's bullet now links here). `tables` (from
  "Tables") is in the answer.
- **Tables**: whole; the labelled rows (`command \`set_table\``) became
  `Command` and `Query` tables (the pin in `core/mcp/src/reference_tests.rs`
  follows). `rename_table` names the rules too (from "Configurations and
  tables": renaming a table rewrites `in_table` actions); the edit's
  option moves are linked.
- **Tables as CSV**: whole; split into `Query` and `Command` tables. "An
  import creates the table `name` or replaces it whole; a table it
  replaces keeps its comment" is in the command's row.
- **Filling a closed table**: whole, as a subsection of "Configurations";
  the undo step of the generated rows moved to `generate_configuration_rows`'
  row; split into `Query` and `Command` tables.
- **Design properties**: whole. "A design whose file was saved before
  MitCad kept statistics" reads "A design file without statistics"; the
  test's "an old file" reads "a file without statistics".
- **A parameter's range tried on a copy**: whole. "now" (the current
  value) reads "at the current value".
- **Parameter groups (mitcad#2180)**: whole, as a subsection of
  "Parameters", with a link to the commands' rows in core. "A design
  saved before groups" reads "A file without them".
- **Parameters in drawings' texts (mitcad#2483)**: whole. "`{title}` shows
  the title block's title since mitcad#5145" and the pointer to
  "commands.md" read as a link to the sibling section; the area and volume
  parameters of a title block (from mitcad#3370) are named in "The value".
- **Typed parameters and parameter forms (mitcad#2691)**: whole (a link to
  docs/parameter-forms.md), with links to the commands in core and to the
  component form.
- **Physical Properties in metric or imperial units (mitcad#2905)**:
  whole; "are the model's as before" reads "are in the model's units".
  The `properties` query is the construction-measure topic's
  (mitcad#5297); this section is a fragment for its entry.

## Fragments in other topics

| Topic, section | Name | Done |
|---|---|---|
| core, Refused expressions in words | `formula_help` | merged into the entry (error fields, `unit`); the bullet links here |
| core, Values | `move_to_user_parameters` | a link to the entry already; anchor updated |
| core, Discard History | `set_property` | a use (a body's properties kept); left |
| build, Commands and others | `build_place` | the BUILD entry; see "Entries" |
| build, Sources; construction-measure, An assembly's Volume, Area and Mass; drawing-annotations, Bill of Materials editing, kinds, BOM Structure; printing, Print profiles, A body's own print values; assemblies, Find Repeated Parts | `property_sets`, `set_property`, `remove_property`, `property_search` | uses of the property commands in those topics' own behaviour; left. The print keys and `library`/`project` of `set_property` are linked from its row |
| linked-designs, Configuration tables | `configurations`, `configure`, `check_rules` | a summary with a link here; left |
| linked-designs, A whole design linked with its components | `set_component_parameters`, `configure` | the linked design's own behaviour; its main fact is in the entry with a link |
| linked-designs, others (cut to length, preset, library designs, materials, one part alone, lines read again); assemblies, Joints of library parts; documents, Save targets; sheet-metal, Punch; app-and-agents, `remove_unused_resources`; import-export, `.sldprt`; sketch-projections, A whole sketch text; sketch-geometry, Equation curves | `set_component_parameters`, `set_occurrence_parameters`, `configure`, `configurations`, `apply_configuration`, `delete_table`, `remove_property_type`, `formula_help` | uses in those topics' behaviour (the equation curve's `formula_help` fields are in the entry already); left |

## Contradictions settled by the code

1. **`delete_table`'s refusals.** "Tables": refused while a parameter or a
   configuration row uses it. "Configurations and tables": refused while
   an option's values or a rule uses it. The schema says "a parameter or
   a configuration row". The code refuses for all of them and for table
   patterns: `DocState::delete_table` (`core/model/src/document/tables.rs:224-236`)
   joins `table_users` (parameters and table patterns, `:46-55`),
   `configuration_table_users` (rows, `:80-92`) and the rules'
   `Configurations::table_users` (`core/model-base/src/configurations/from_tables.rs:667-683`:
   `in_table` and lists of its column). The row lists them all.
2. **`configure`'s values.** The command's row: `null` gives the formula
   back. The schema (`core/mcp/src/schemas/data.rs:414`) allows a number
   or a string. The code (`option_values`,
   `core/model-api/src/configurations.rs:203-237`) takes a number, a text,
   an expression, `true`/`false` (1/0) and `null` (the formula back); the
   query refuses `null` (`:291-295`) and the command answers `warnings`
   too (`:253`). The row says all of it. The schema is left as it is (a
   follow-up may widen it).
3. **The parameters CSV's `skip`.** "no row is skipped since mitcad#664;
   kept for clients". The code's `CsvAction::Skip`
   (`core/model-commands/src/document/parameters_csv.rs:59`, its comment says a text
   parameter) is never made: it is only matched and counted (`:419`,
   `:450`). The row says no row is skipped and `skip` and `skipped` stay
   for clients.
4. **A text parameter's limits.** "Text parameters": "A text parameter has
   no limits". "Allowed values": "`values` is the only limit a text
   parameter can have". The code refuses only `min`, `max` and `step`
   (`core/expr/src/limits.rs:483`) and snaps or refuses by `values`
   (`Limited::Values`, `:43`). Both sections say a text parameter has
   `values` and no `min`, `max` or `step`.
5. **The `parts_list` query and the design's decimals.** "Decimals of
   physical properties": the `parts_list` query keeps its texts.
   "Property value formats" and "Property values that refer to other
   values": the `parts_list` query's property columns take the design's
   decimals. The code writes them through `component_property_text`
   (`core/model-api/src/libraries.rs:388`,
   `core/model/src/document/properties.rs:1580`), which reaches
   `DocState::value_text` (`core/model/src/document/physical_decimals.rs:117-139`):
   own decimals, else the design's for a mass, area or volume
   (`shown_decimals`). The sentence that it keeps its texts is dropped.
6. **The `configure` query's forms.** Four rows (the design's, with
   `component`, with `library`, and "also `warnings`" for the last two).
   The code (`configure_json`, `core/model-api/src/configurations.rs:257-306`)
   takes exactly one form: `library` refuses `component` and
   `parameters`, `component` refuses `values`, `config` without
   `component` is refused, and the design's own answer has `warnings` too
   (`:305`). One row with the three forms; the refusals in a paragraph.
