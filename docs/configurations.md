<!-- SPDX-License-Identifier: MIT -->
# Configurations and configuration rules (design note)

Design note for configurable designs (mitcad#797). Status: **agreed with
the owner on 2026-10-27**. The model of options, rows and rules (the
`values` limit, open and closed tables, the migration, the cascade,
`configure` and Check Rules) is implemented (mitcad#798, mitcad#799;
[reference/parameters.md](../core/model-api/src/reference/parameters.md#configurations-options-rows-and-rules)),
and so are the options of inserted components (mitcad#801,
[reference/parameters.md](../core/model-api/src/reference/parameters.md#options-of-inserted-components));
the rest is not yet. It builds on
the configuration tables (mitcad#64), text parameters (mitcad#664),
parameter limits (mitcad#665), the parameters CSV (mitcad#666) and the
table lookups (mitcad#667, [table-lookups.md](table-lookups.md), whose
recommendations the owner accepted on the same day).

A configurable design stands for a family of products. The user picks a
value for each **option** (Color, Length, Size), **rules** remove the
values and combinations that are not allowed, and named **rows** are
saved combinations of option values. The same choice is made in the
design itself, when a library component or another design is inserted,
and in BUILD.

**Words.** This note uses the model's words (domain, driven, open and
closed tables, the cascade and its moves). The UI and the user guide use
the words the owner approved on 2 November 2026 (mitcad#968,
[UI behavior](ui-reference/configurations.md#configurations)): **possible
values** for a domain, **allowed values** for what the rules leave of it,
**By formula** for a driven option, **Value** for an option's current
value, **row** (configuration row), **Only these rows** for a closed
table, and **adjust** for a move. Where a row is chosen, an open table's
row is a **preset** and a combination of none is **Custom**; a closed
table's options choose its row, which is shown rather than chosen (the
owner, 29 November 2026, partly reversing "not preset" of 2 November:
[UI behavior](ui-reference/configurations.md#configurations)).

```text
Options   Color  ∈ {'Black'; 'White'; 'Red'}
          Tables ∈ {0; 1}
          Power  ∈ {0; 1}
          Length   300 mm … 2000 mm, step 10 mm

Rule "Black is short"     when Color = 'Black'   then Length max 1000 mm
Rule "Power needs tables" when Tables = 0        then Power only 0

Row  "Standard"   Color 'White', Tables 1, Power 1, Length 1200 mm
```

## Decisions so far

Owner, 2026-10-27:

1. **Options and rules, not only listed rows.** The user picks option
   values. Rules filter what is allowed. Rows are optional presets. A
   table can still be **closed**, in which case only its rows are valid
   combinations. A closed table works like today's tables.
2. **Everything goes through parameters.** An option is a user
   parameter. A body's appearance and material, a feature's suppression
   and the visibility of a body or an occurrence can follow an
   expression of parameters. A configuration only ever sets parameters,
   so BUILD, tables, the CSV and rules all see one mechanism, and the
   bindings also work in a design without configurations.
3. **The first version configures** parameters (value and
   min/max/step), appearance and material, suppression, visibility, and
   the options of inserted components.
4. **Rules hold everywhere**: in the Configurations window, in Change
   Parameters, the CSV import, applying a row, inserting a part, BUILD and
   the commands (MCP, CLI).
5. **A broken rule is repaired and reported.** Options have an order.
   After a change, the later options that are no longer allowed move to
   the nearest allowed value, and a notice names the rule. A single
   allowed value is chosen by itself.
6. **The rule editor is a block editor** in the manner of Blockly and of
   the visual rule engines of commercial CAD tools, written natively in
   Qt (no QtWebEngine).
7. **The editing UI is its own Configurations window** with the tabs
   Options, Rows and Rules. The options of the active configuration can
   also be chosen without opening the window.
8. **Inserted components from outside** (library components, BUILD parts,
   linked designs) have options of their own. A design's own components
   follow the design's options.
9. **Tables and configurations meet** in three places. An option's
   values can be a table column. A rule can require that the combination
   is a row of a table. Rows can be generated from a table's key column.
10. **Rules only narrow.** They restrict options and reject combinations,
    and never set the value of a computed parameter. Computed values come
    from expressions (`if`, lookups).
11. **A bound option of an inserted component that breaks the
    component's rule** gives the component an error status. The parent's
    change is not refused.

Owner, 2026-10-31 (mitcad#1044, GitHub mitcad/Mitcad#88):

12. **The classic design table and the lookups live side by side.** A
    closed table's rows are filled whole, from a CSV file, from a table of
    the design or from a spreadsheet's block, with a column per parameter
    the row sets ([Filling a closed table](#filling-a-closed-table-decision-12)).
    The lookups of decision 9 stay the other way; the user guide leads
    with the classic way.

## Options

An option is a user parameter that the configuration names, in choice
order:

```json
"configurations": {
  "options": ["Size", "Color", "Length"],
  "closed": false,
  "default": "Standard",
  "rows": [...],
  "rules": [...]
}
```

- An option's expression is a constant: a number with a unit, `0` or `1`,
  or a text (`'Black'`). Choosing a value writes that constant. An option
  whose expression is a formula is **driven**. The Configurations window
  shows it as driven, and the cascade below does not move it.
- **Allowed values** are a new limit next to `min`, `max` and `step`
  (mitcad#665). `values` is a list of expressions (`["'Black'",
  "'White'"]`, `["300 mm", "500 mm", "800 mm"]`) or a table column
  (`"Colors.Name"`, mitcad#667). It is stored and treated like the other
  limits: in the design file, in the `limits` of the `parameters` query,
  in undo, in the CSV, and in renames. It can be used on any parameter,
  not only on an option.
  - For a number, a value outside the list snaps to the nearest listed
    value (`limited: "values"`), or is refused when the parameter is
    strict.
  - For a text, a value outside the list is always refused, since a text
    has no nearest value.
- **Domain**: what an option can be before rules. This is a list (its
  `values`), or a range (its `min`, `max`, `step`), or free.
- Options of a library component replace today's `selectors`. A
  selector was a text only the picker knew about. An option is a
  parameter that expressions can use. For example, `XLOOKUP(Size;
  Screws.Size; Screws.dk)` makes a row set only the key, as
  table-lookups.md proposes.

## Rows

A row is a named preset of option values. It keeps what rows have today:
`designation`, `part_number`, `supplier_url`, and a stable `name` that
BUILD (`build.rows`), `derived_part.config` and `insert_component`'s
`library.config` refer to.

- **Open table** (`closed: false`): a row sets options only. Any
  combination that the rules allow is valid. A combination that matches
  a row takes that row's designation and part number. Any other
  combination takes the library's designation pattern with the option
  values in braces (`ISO 4762 M{Size}x{Length}`), as BUILD writes `{L}`
  today.
- **Closed table** (`closed: true`): only the rows' combinations are
  valid, as in today's tables. A closed table's rows may also set other
  parameters (`parameters`, today's form), so that existing libraries
  keep working without tables.
- A row that breaks a rule is a problem of the table (the Rows tab marks
  it with the rule's name), as a row with a wrong unit is today.

**Migration.** A file whose table has `selectors` opens as a closed
table. Each selector becomes a text parameter of that name (the next
free name, such as `Size2`, if a parameter already has it, with a
warning). Each row's `select` becomes its values for those parameters.
Row names, the default and the other parameters stay as they are. The
file is written in the new form from then on. Library components keep
working without being republished.

## Rules

```json
"rules": [
  {"name": "Black is short", "enabled": true,
   "when": "Color = 'Black'",
   "then": [{"option": "Length", "max": "1000 mm"}]},
  {"name": "Power needs tables",
   "when": "Tables = 0",
   "then": [{"option": "Power", "values": ["0"]}]},
  {"name": "Made sizes",
   "then": [{"in_table": "Made", "columns": {"Color": "Color", "Length": "Length"}}]},
  {"name": "No red XL",
   "when": "and(Color = 'Red'; Size = 'XL')",
   "then": [{"forbid": "Red is not made in XL"}]},
  {"name": "Thin wall",
   "when": "Thickness < 1 mm",
   "then": [{"warn": "a wall this thin may break"}]}
]
```

- A rule has a `name` (unique), `enabled`, an optional `comment`, an
  optional `when` (a condition in the expression language, true when
  left out), `then` and an optional `else`.
- **Conditions** are expressions of the existing language (`=`, `<>`,
  `<`, `and`, `or`, `not`, `if`, text comparison, lookups). They may use
  any parameter, not only options. Renames rewrite them as they rewrite
  expressions.
- **Actions**:
  - `values` (allow only these) and `exclude` (not these) restrict an
    option to a list. A list may be a table column.
  - `min`, `max` and `step` restrict an option's range. They are
    expressions in the option's unit.
  - `require` (a condition that must hold) and `forbid` reject the
    combination. Both take a `message`.
  - `warn` (its text is the message, mitcad#2691) allows the combination
    but reports the message as a warning: a combination that is allowed
    but worth a second look (a wall thinner than two perimeters, a
    bracket without the screw holes its wall needs). It never narrows an
    option and never refuses, and the cascade ignores it. Where it shows:
    `configure` (the command and the query) answers `warnings`, each with
    the rule's name, its message, a `text` (`the rule Thin wall: …`) and
    the `parameters` its `when` names; the `form` query lists them at the
    top and on the fields its `when` names
    ([parameter-forms.md](parameter-forms.md)); the answers of
    `set_component_parameters`, `library_parts` and `parts_list` give an
    inserted component's warnings beside its options. Check Rules reports a
    warning rule that never applies as any other rule. A warning is an
    action of its own: an action with `warn` and another kind is a
    problem of the rule.
  - `in_table` requires the combination to be a row of a table. It names
    the table (mitcad#667) and maps options to columns.
- **Rules only narrow** (a `warn` narrows nothing). An option's allowed
  values are its domain intersected with every active restriction. The
  order of the rules therefore does not change the result, and two rules
  cannot fight over a value. When the intersection is empty, the problem names the rules
  (`Black is short and Long only leave Length no value when Color =
  'Black'`). Setting a value is the same as allowing only one value.
- **Rules do not take part in evaluation.** Options are chosen
  constants. Rules check the evaluated parameters and change only the
  constants of options, so rules can never form a dependency cycle. Two
  rules can point in opposite directions (Color restricts Length, and
  Length restricts Color).

### The cascade (decision 5)

After any change of a parameter (an option, a row, another parameter
that a condition uses, a CSV import, a table edit), the model goes
through the options in order:

1. An option keeps its value when that value is allowed, given the
   options before it and the parameters.
2. Otherwise it moves:
   - a number with a range: to the nearest allowed value, by the step
     rule of mitcad#665;
   - a list: to the nearest listed value (for a number), else to the
     default row's value when it is allowed, else to the first allowed
     value;
   - a single allowed value: to that value.
3. A driven option is not moved. A rule that it breaks stays broken.

When every rule then holds, the change and the moves are **one undo
step** (`Set Color to Black`). The answer lists the moves (`Length 1500 mm
→ 1000 mm: Black is short`), and the UI shows them as a notice. When a
rule still fails (a `require`, a `forbid`, an `in_table`, or a driven
option), the change is **refused** with the rule's name and message, as
a strict limit refuses a value.

**Allowed values for a chooser.** The `configure` query gives each option
its allowed values, given the options before it. For a list, a value is
allowed when the cascade from it ends with no broken rule. A range is the
intersection of the active `min`, `max` and `step`. Every chooser uses
this query: the Configurations window, the active configuration bar, the
part pickers and MCP. The final check of a whole combination is always
exact.

**Check rules.** For finite domains (up to 100 000 combinations), the
Rules tab can report the following: option values that are never
allowed, rules that never apply, empty intersections, rows that break a
rule, and combinations that the cascade cannot repair. Larger domains
are sampled, and the report says so.

## Bindings: appearance, material, suppression, visibility

Each of the following can follow an expression (decision 2):

| What | Field | Result of the expression |
|---|---|---|
| A body's appearance | `appearance_expr` | text: an appearance id, else a unique appearance name |
| A face's appearance | `appearance_expr` of a face assignment | as above |
| A body's material | `material_expr` | text: a material id or a unique name |
| A feature's suppression | `suppressed_when` | condition |
| A body's or an occurrence's visibility | `visible_when` | condition |

- The UI writes a mapping as `switch(Color; 'Black'; 'matte_black';
  'White'; 'gloss_white'; 'default')`. The Formula Editor edits any
  other form.
- A binding takes the place of the value set by hand. Setting the value
  by hand removes the binding, in one undo step.
- An appearance or a material that the result names but that does not
  exist gives a warning on the body, which then has the default look, as
  an unknown id has today.
- Suppression that follows an expression recomputes from that feature,
  as `suppress_feature` does. Appearance, material and visibility
  recompute nothing: a parameter edit or a configuration switch whose
  parameters no feature reads (only such bindings, name formulas or forms
  use them) evaluates no feature, also where features see geometry in
  saved Positions, and neither do its undo and redo (mitcad#5094,
  `core/model/src/document/history_reuse.rs`). A parameter that a feature
  reads still recomputes from the first feature that reads it.
- Parameters that a binding uses cannot be deleted, renames rewrite the
  binding, and `dependencies` lists them.
- Bindings are seen at a glance (mitcad#862): a bound browser row's fx
  badge counts its bound properties (`fx 3`) and shows a card of what they
  follow in words (`Color: Black → Black plastic, White → White plastic`,
  `when Holes = Yes · hidden now`), with Edit… per line; the Configurations
  window's Bindings tab lists every binding of the design, filtered by
  the option that drives it, and the Options tab says how many bindings
  use each option.

## Inserted components (decision 8)

A component inserted from a library or from a linked design, or derived
by BUILD, has `parameters`: its options' values, and other user
parameters of the source where a closed table allows it. A value is an
expression of the **parent** design's parameters:

```json
{"library": {"component": "shelf-board", "config": "Standard"},
 "parameters": {"Length": "Shelf_W - 2 * Wall", "Color": "Color"}}
```

- `config` (a row) gives the starting values, and `parameters`
  overrides them. `derived_part.parameters`, which BUILD's cut length
  `L` uses today, is the same field.
- In a closed table an option in `parameters` chooses the row, as the
  row's name does (mitcad#6281): the row's parameter columns and its
  standard come with it, also when the option is changed later. Values
  that no row has together, and a column's value that is not the chosen
  row's, are refused with the option's name.
- Options belong to the inserted **component**, not to an occurrence.
  All occurrences of the component share the options. A second
  configuration is a second component, which the component picker makes, as
  it does for a second row today. Components are shared by their values
  (mitcad#2691, [parameter-forms.md](parameter-forms.md#inserted-configurable-components)):
  an insert in the values of a component the design has places that
  component again, and `set_component_parameters` with `occurrence` moves
  one occurrence to the component of its new values. A parameter of the
  source marked `per_occurrence` is kept per occurrence by variant
  components that are one component to the user
  ([Per-occurrence options](parameter-forms.md#per-occurrence-options)).
- The source's rules hold. The cascade moves constant values of the
  component's options and reports the moves. A value bound to the parent
  that breaks a rule is not moved. Instead, the component gets an error
  status that names the rule, as a failed feature does, and the parent's
  change itself is not refused.
- The source's bindings follow the component's values, as they do in
  the source itself (mitcad#873). A row of a library component can thus
  suppress a feature that another row uses.
- The bill of materials and the designation take the combination's row, or
  else the pattern with option values (see Rows). The parts list counts
  the occurrences of components of one source by their values and
  designation (mitcad#2691): one row per product.
- A linked design with components (mitcad#2695) takes options the same
  way and keeps its components, joints and motion links: the design is
  kept as a source, configured in the row and values, and read as a
  linked tree. Its values follow the parent's parameters in the
  parent's undo step; a bound value the source's rules or closed table
  do not allow leaves the tree as it was and gives the component an
  error that names the rule, without refusing the parent's change. Two
  inserts in the same row and values share one component; other options
  make a second component, named after its row.

## Tables and configurations (decision 9)

- An option's `values` can be a table column (`Screws.Size`). A table
  edit changes the chooser and runs the cascade.
- The rule action `in_table` lists allowed combinations as rows of a
  table instead of a chain of rules.
- **Generate rows**: a command makes one row per value of a key column
  (`Screws.Size`). The rows are named by the key, and each row sets the
  option to that key. Existing rows of the same name are updated, not
  duplicated, in one undo step. The table's other columns can become the
  closed table's parameter columns too (decision 12, below).
- Tables and configurations otherwise stay separate, as in
  table-lookups.md: a row sets the key, and lookups do the rest.

## Filling a closed table (decision 12)

A closed table with parameter columns (mitcad#999) is the classic design
table: a row per size, a column per parameter the row sets. Its rows are
filled whole, not only cell by cell (mitcad#1044):

1. **Add Option…** gives each row of the table the parameter's current
   value for the new option, as Add Column… does, so a closed table with
   rows takes it. A parameter column chosen as the option moves to the
   options with its rows' values. One undo step.
2. **Generate rows with columns** (`generate_configuration_rows` with
   `columns`): the table's other columns become parameter columns, each
   row set from its key's first row; parameters the design lacks are made
   with the column's unit, at the value of the row the options choose now;
   the table becomes closed. Rows of the same name are updated, columns
   too. A parameter column chosen as the option moves to the options. The
   dialog lists the other columns with checks, all checked.
3. **Rows as CSV**: the query `configuration_rows_csv`, the preview
   `configuration_rows_csv_preview` and the command
   `import_configuration_rows_csv`, with the tables CSV reader (units in
   the header, decimal commas, inferred columns, free names, sizes). The
   first column is the key option, the others parameter columns (an
   option's values when the parameter is an option); `Name`,
   `Designation`, `Part Number` and `Supplier URL` fill the rows' fields.
   Rows of the same name are updated, others added, rows not in the file
   kept. A parameter column's formula cell is kept as its expression.
   Import CSV… and Export CSV… in the Rows tab, the import with a preview.
4. **Copy and paste in the Rows sheet**: range selection, Ctrl+C as
   tab-separated text, Ctrl+V of a spreadsheet's block at the current cell
   (rows added as needed), Delete empties; one undo step per paste, refused
   cells red with the reason.
5. In a closed table, a row without a value of an option takes the
   option's current value when the table is filled, so that every row
   keeps a value of every option.

The lookups (decision 9) remain the other way: the user guide's Only the
listed rows leads with filling from a CSV or a table, and names the
lookups after it.

## UI

**Configurations window** (`solid.configurations`, Configurations… beside
Edit Parameters in SOLID > MODIFY and the Edit menu; its own window,
decision 7):

- **Options**: the options in choice order (drag to reorder), and **Add
  Option** (an existing user parameter, or a new one). Each option has
  its domain (the Possible Values column, Edit Possible Values…): a list
  editor, or a table column, or min/max/step. Each option also shows its
  current Value (mitcad#968: not a stored default) and a comment. A
  driven option is shown as By Formula, its Value the evaluated one.
- **Rows**: a sheet with one row per saved combination and a column per
  option, plus Designation, Part Number and Supplier URL. It has the Only
  these rows check (`closed`), Generate Rows from Table…, Import CSV…
  and Export CSV…, Copy and Paste of blocks of cells (decision 12), and
  Apply. A cell or row that breaks a rule is marked with the rule's name
  in the tooltip.
- **Rules**: the list of rules (name, enabled check, a problem mark),
  the block editor for the selected rule, and Check Rules with its
  report.

**Block editor** (native Qt, `QGraphicsView`):

- The palette has these groups:
  - **Rule**: when / then / else.
  - **Logic**: and, or, not; compare (=, ≠, <, ≤, >, ≥); is one of.
  - **Values**: an option or a parameter, a number with a unit, a text,
    a table column.
  - **Actions**: allow only, exclude, min, max, step, require, forbid,
    combination in table.
  - **Warnings**: warn (its text line `then warn: <message>`): an action
    that allows the values, under a heading of its own so that it is told
    apart from the actions that take values away (mitcad#2691); the rules
    list's tooltip of a rule that warns gives its messages.
- Blocks snap together by shape, as in Blockly. A value block only fits
  a value socket, and an action block only fits a then or else slot.
- **Block colors** (mitcad#1041, the color roles of
  [the UI conventions](ui-reference/colors.md#4-colors)): a category hue per
  group that no status uses, the same on the light and the dark theme,
  each at least 4.5:1 under its white text. The palette shows each
  entry's swatch, so it is the legend.

  | Group | Blocks | Role | Fill |
  |---|---|---|---|
  | Rule | the frame: when, always, then, else | `RuleFrame` | #7b55bd purple |
  | Values: name | an option or a parameter | `RuleName` | #23766f teal |
  | Values: literals | a number, a text, a table column | `RuleLiteral` | #904a7c plum |
  | Values: formula | a formula | `RuleFormula` | #69707a gray |
  | Logic | compare, and, or, not, is one of | `RuleLogic` | #3d6bc2 blue |
  | Actions | allow only, exclude, min, max, step, require, forbid, combination in table, warn | `RuleAction` | #8b4f3a terracotta |

  A block's state never changes its fill. A rule that was refused
  (error) or is not complete yet (warning) gets a 2 px outline in the
  level's color and the level's badge on its frame, and its message in
  the status line under the canvas. The block that is wrong gets a 2 px
  outline on its edge in its problem's level color and the problem as its
  tooltip (mitcad#1064): each place a rule that is not complete waits for
  (warnings), the block a refusal names (an error), and what the design
  finds wrong with a saved rule: an error such as a value that does not
  evaluate or an option that is not one of the table's, or a warning for
  a value outside its option's domain (`Green` in an allow only of Color,
  whose values are Black and White), which refuses nothing. The model
  names the place in the `configurations` query's `rule_problems`
  (reference/parameters.md, "Where a rule problem is"). The frame keeps the rule's
  overall level. The focus and a drop target are a 2 px outline with an
  offset in the accent color, never a fill.
- A rule is stored as JSON with its conditions as expression text. The
  editor turns each expression into blocks. Any part that has no block
  is shown as a formula block, edited in the Formula Editor. Every rule
  therefore opens in the editor, and nothing is lost.
- **The rule as text** (mitcad#965) is always in sight under the blocks
  and is edited too: a line per part (`when Color == 'Black'`, `then
  Length max 1000 mm`), read back and saved as a block edit is, a line that
  does not read marked with its place and reason. **Add** (mitcad#966)
  offers templates, each a complete rule made from the design's options.
- Each edit is one undo step. Blocks can be focused and edited with the
  keyboard (arrows, Enter, Delete), as well as with the mouse.
- The editor works in the Floating and Docked layouts on Windows, Linux
  and macOS.

**Active configuration**:

- A **Configuration** panel has a chooser per option: a combo for a
  list, and a field and a slider for a range, on one row with the
  option's name. Above them a combo labelled Preset chooses an open
  table's preset (Custom for a combination of none); a closed table's row
  is chosen by its options and shown under them (its designation, else
  its name), a combo labelled Row choosing it only where the options do
  not (mitcad#2691, the `configure` query's `rows_by_options`); the Options tab
  shows a closed table's option free of its own as *the rows' values
  (7)*. Since mitcad#1020 it is a
  left panel of its own (it was the top of the browser): Projects,
  Configuration and Browser from the top, shown while the design has
  options or rows, collapsible (the state kept), and sharing the left
  column's height with the others, the boundaries between them dragged
  (Floating and Docked; the paused AppKit frontend's Configuration card is in
  `docs/native-macos-ui.md`).
- The choosers show only allowed values (from the `configure` query),
  and a notice lists the cascade's moves.
- In Edit Parameters, options carry an option mark, and the rules'
  restrictions are marked as limits are. The Tables tab of mitcad#667 is
  in Edit Parameters, as the design note proposes.

**Bindings**:

- The Material and Appearance tools (Solid › Modify; Appearance… and
  Material ▸ More… of a body's context menu) bind their value with the
  **fx** beside the picker button: Varies With an option, then a row per
  value of the option with its material or appearance, the picker's
  value for the rows left As above (the switch()'s default). OK writes
  switch(Option; value; result; …; default) to every picked body or face
  in one undo step (`set_body_material`, `set_body_appearance` or
  `set_face_appearance` with `expression`). A body that follows such a
  switch() opens the tool with its rows shown, also one written by the
  windows' assignment panel of mitcad#861, which the tools replaced
  (mitcad#1059); the Materials and Appearances windows only manage the
  libraries. A component's default material does not follow options.
- A feature's context menu has Suppress When….
- A body's or an occurrence's context menu has Show When….
- Each one is an expression field with the Formula Editor.

**Part pickers and BUILD**:

- The picker's size table (`PartPicker`, the BUILD pickers) shows a
  chooser per option in order, filtered by the rules, instead of only
  the rows.
- Free numeric options are fields within their allowed range.
- A closed table looks as it does today.

Profile planning and BUILD preview retain text constants and text
expressions bound to the parent design, and use source-declared units for
non-length numeric options. Lengths keep the existing millimetre fallback
for bare expressions, matching derived-part slots; explicitly unit-bearing
expressions retain their units. The source's configured geometry supplies
the preview's frames, bounds and designation. As with a committed derived
part, constants may move through the source's rule cascade; a conflicting
parent-bound expression is refused with the rule's reason. Every preview
validates that distinction before consulting its cache, whose key contains
the normalized typed values after the cascade. Text options are never
omitted from planning or read as length expressions.
The existing numeric-only source-state helper remains available to other
BUILD operations.

A repaired cut length is also the reported preview length, including an
automatic ray suggestion. The plan keeps moved constants in the shared
cascade's expression form, as component-option edits do, so the saved
component and bill of materials agree with its geometry. A geometry-bound length
uses the committed feature's exact target calculation, including Face,
Centre or Through and the added gap. Planning measures the target, then
rebuilds once at that measured length with its value pinned; a binding
that changes its own placement is refused. Preview configuration retains
that pin and never repairs the geometric measurement as a free constant.

## Commands and queries (for reference/parameters.md)

| Command / query | Change |
|---|---|
| `set_configurations` | The new form, with `options`, `closed`, `rows` and `rules`. It refuses the table with the first problem, as today. It reads the old form with the migration above. |
| `configure` (command) | `values` ({option: value}, partial). It runs the cascade and answers `changed`, `moves` (option, from, to, rule) and `refused` (rule, message). Undo step `Configure Color = Black`. |
| `apply_configuration` | A row. Its answer adds `moves`. |
| `configure` (query) | `values` (partial, optional; else the current values). For each option it answers `value`, `allowed` (a list, or `min`/`max`/`step`), `restricted_by` (rule names), `driven`, and `row` (the matching row or null). It also answers `problems`. Nothing changes. |
| `check_rules` (query) | The report of Check Rules. |
| `generate_configuration_rows` | `table`, `column`, `option`, and `columns` (decision 12). Undo step `Generate Rows from Screws`. |
| `configuration_rows_csv`, `configuration_rows_csv_preview` (queries), `import_configuration_rows_csv` | The rows as CSV (decision 12). Undo step `Import Configuration Rows`. |
| `set_body_appearance`, `set_body_material`, `set_face_appearance`, `suppress_feature`, `set_body_visible`, `set_occurrence_visible` | Each takes `expression` instead of the value. A value set by hand removes the expression. |
| `set_parameter`, `add_parameter` | `values` as a new limit. |
| `insert_component`, `derived_part` | `parameters` (expressions of the parent's parameters). |

MCP exposes the same commands. The reference tool gets a Configurations
section.

## Other CAD tools

- **Configuration tables with typed columns** (a common concept): rows
  are variants, and the columns are parameters, suppression, appearance,
  material, visibility, inserted configurations and properties.
- **Visual configuration rules** (a commercial CAD tool, 2026): a block
  engine with rule, logic, getter and setter blocks. Rules prevent
  invalid combinations, adjust dependent values, enable or suppress
  features, and set a minimum and a maximum. Values that break a rule
  are flagged and reverted, and options that are not allowed disappear
  from the driven columns.
- MitCad takes the block editor and the "repair and report" behaviour.
  MitCad differs in three ways:
  - Options rather than listed rows: an open table is the default.
  - Typed columns become bindings to parameters.
  - Rules only narrow, so their order never matters.
- The `.f3d` configuration table is described in
  `core/import/docs/f3d-learning.md`. No file of the census has one,
  so importing it is not in scope (see below).

## Not in scope

- Different configurations of a design's own component in two
  occurrences: each occurrence would need its own evaluation of the
  component. An inserted component has them (mitcad#2691): an occurrence
  in other values, or with values kept per occurrence, is placed by
  another component of the same source in those values, evaluated as its
  own, and the components that differ only in per-occurrence values are
  one component to the user
  ([parameter-forms.md](parameter-forms.md#per-occurrence-options)).
- Importing `.f3d` configuration tables and rules, until the corpus has
  a design with them.
- Rules that set values outside options (setters of computed
  parameters): use expressions with `if` and lookups.
- A general constraint solver: the cascade and Check Rules are
  deliberately simple and explainable.
- Configurable properties other than designation, part number and
  supplier URL. Text parameters can carry any other text.

## Implementation tickets

In dependency order. The #667 tickets are those of table-lookups.md.

1. **Model: configuration options, allowed values and the new table
   form.** Covers the `values` limit, options, open and closed tables,
   migration of `selectors`, `set_configurations`, the `configure`
   command and query without rules, docs and tests. Size l.
2. **Model: configuration rules.** Covers rules in the file, actions,
   the narrowing semantics, the cascade with moves and refusals,
   enforcement in every path that sets parameters, renames and deletes,
   `check_rules`, and undo. Size l. Needs 1.
3. **Model: appearance, material, suppression and visibility from
   expressions.** Covers the fields, commands, recompute, the file,
   queries, renames, and the dependency checks. Size l. Independent.
4. **Model: options of inserted components.** Covers `parameters` on
   library and linked inserts, the same field as `derived_part`
   overrides, the component's error status, and the bill of materials and
   designation. Size l. Needs 1 and 2.
5. **Expressions: `Table.Column`, XLOOKUP, MATCH, INDEX** (mitcad#667
   ticket 1). Size m.
6. **Model: tables in the design and the file** (mitcad#667 ticket 2).
   Size m. Needs 5.
7. **Tables as CSV** (mitcad#667 ticket 3). Size s. Needs 6.
8. **UI: the Tables tab in Edit Parameters** (mitcad#667 ticket 4).
   Size m. Needs 6.
9. **Model: tables in configurations.** Covers option values from a
   column, the `in_table` action, and generating rows. Size m. Needs 2
   and 6.
10. **UI: the Configurations window (Options, Rows) and the active
    configuration bar.** Size l. Needs 1, and 2 for the filtering.
11. **UI: the rule block editor** (native Qt, Rules tab, Check Rules).
    Size l. Needs 2 and 10.
12. **UI: Follow Option, Suppress When and Show When.** Size m. Needs
    3.
13. **UI: options in the part pickers and BUILD pickers.** Size m.
    Needs 4 and 10.
