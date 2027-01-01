# Parameters, configurations and properties

The model API reference of parameters and their groups, configurable designs, forms, published parameters and design properties. [README.md](README.md) lists every topic file.

The commands that add, change, rename and delete parameters and their
groups (`add_parameter`, `set_parameter`, `add_parameter_group`, …) and
the `parameters`, `parameter_groups`, `form` and `evaluate` queries are in
[Timeline and parameters](core.md#timeline-and-parameters) and
[Values](core.md#values); this file describes what their fields mean
(limits, allowed values, text parameters, groups) and the commands and
queries of tables, configurations, component options and properties.

## Parameters

### Parameter limits

Any user or model parameter can have limits, so that a value with a real
minimum and maximum needs no `min(max(…))` formula; a driven dimension's
reference parameter cannot have them.

- `min` and `max` are expressions in the parameter's unit (a bare number
  is read in it, as in its expression) and may use other parameters
  (`"min": "Wall * 2"`); they take part in the dependency order and the
  cycle check like the expression (`dependencies` lists their parameters
  too; a limit that uses the parameter itself, or closes a circle through
  others, is refused as a circular reference; a parameter a limit uses is
  not deleted, and a rename rewrites the limit).
- `step` is a positive value in the parameter's unit (`1` for whole
  numbers, `0.2 mm`; it may be an expression too).
- `strict` (default false).
- `values`, the allowed values: [Allowed values](#allowed-values).

`add_parameter` and `set_parameter` take `min`, `max` and `step` as an
expression text or a number (in the parameter's unit), `null` or `""`
removing one in `set_parameter`, and `strict` as a boolean; fields left out
keep what the parameter has. `set_parameter` with limits and an
`expression` (or `value`, `unit`) changes them in one undo step (`Change
Limits of Width`), so that a new expression is checked against the new
limits; the same limits and expression again are no command. Edit Formula
sets a formula and its limits the same way, in one undo step.

**The value.** The expression's result is clamped to [min, max] and
snapped to the step; the parameter records which limit took effect
(`limited`). The step rule: steps are counted from the minimum (from zero
when there is none), and a result goes to the nearest step; one halfway
between two steps goes to the upper one (`33.5` with steps of 1 from 8
gives 34). A step above the maximum is replaced by the step below it
(never below the minimum), so a snapped value always stays within [min,
max]. A result within a billionth (relative, at least 1e-9 in mm or rad) of
a bound or a step is not limited. When a limit clamps the value, `limited`
is `min` or `max` even if the step also moved it.

A **strict** parameter refuses a result outside [min, max] or off its steps
instead, as it refuses a wrong unit: `parameter count: 12 is above the
maximum 10`, `… 0 is below the minimum 1`, `… 2.5 is not on a step of 1`.
Limits that are wrong are refused for every parameter: a limit that does
not parse or evaluate, or of another kind (`parameter b: minimum: …`), a
minimum above the maximum (`the minimum 20 mm is above the maximum 10
mm`), a step that is not positive. A [text parameter](#text-parameters)
has no `min`, `max` or `step`.

**The `parameters` query.** A parameter with limits also has:

- `limits`: `min`, `max`, `step` (the expressions as written, or null),
  `strict`, and for each of `min`, `max`, `step`: `<limit>_value`
  (evaluated, mm or rad, or null), `<limit>_text` (in the parameter's unit,
  `"300 mm"`) and `<limit>_number` (the number in the parameter's unit);
  `values`, `values_value` and `values_text` ([Allowed
  values](#allowed-values));
- `unclamped` (the expression's result before the limits, mm or rad) and
  `unclamped_text`; `value` and `text` are the limited value;
- `limited`: `min`, `max`, `step`, `values` or null;
- `limit_message`: what the limit did, in words (`Width is limited to its
  maximum 300 mm (its expression gives 372 mm)`, `Width is rounded to its
  step of 1 mm: 33 mm (its expression gives 33.3 mm)`), or null;
- `limit_references`: the parameters its limits use.

A parameter without limits has none of these fields. The names `min`,
`max`, `step` and `strict` are the same in the commands, the query's
`limits` and the design file, for clients that read or write parameter
tables (such as the [parameters CSV](#parameters-as-csv)).

**A feature's own limits** of the slots a parameter gives its value to are
reported in the same form, as fixed, read-only limits, so that a client
can show them before the feature fails: `intrinsic`, a list of `feature`
(uid), `feature_name`, `slot`, `fixed` (true), `describe` (`1 to 10000,
whole`) and the `<limit>_value`, `_text` and `_number` fields. They are
not applied to the parameter (the feature refuses the value). Known ones
(`parameters::slot_limits`): a pattern's `quantity` (also
`direction1.quantity`), a pattern's or mirror's `scale_copies` and
`scales[i].copies` (1 to 10000, whole), a gear's `teeth` (at least 5,
whole), `pressure_angle` (10 to 35 degrees) and `profile_shift` (-1 to
0.8), and an airfoil profile's values ([their
ranges](sketch-geometry.md#an-airfoils-profile-values)).

**Elsewhere.** The `document` query lists the parameters a limit changed in
`limited_parameters` (`name`, `limited`, `text`, `unclamped_text`,
`message`; left out when there are none). The `sketch` query's dimensions
have `limited` and `limit_message` when their parameter's value is
limited. The `evaluate` query with `"parameter": "Width"` evaluates the
expression as that parameter's new expression, in its unit, and adds
`limited`, `limited_value` (mm or rad) and `limited_text`; for a strict
parameter a result outside its limits rejects the query with the reason,
so a client can say at once that a typed value will be clamped or
refused.

**Files, undo and configurations.** The design file stores `min`, `max`
and `step` (each only when set) and `"strict": true` with the parameter;
a file whose strict parameter's result is outside its limits is refused
(`parameters[1]: …`). Limits are part of the parameter, so undo and redo
restore them, a copied feature's parameters keep them (with renamed
references), and a configuration row, which sets only expressions, is
clamped by them (or refused when strict, as the table's `problems` say).

Tests: `api::parameter_limits_tests` (clamping at the minimum and the
maximum, step snapping, limits as expressions of other parameters, cycles
through limits refused, strict errors, the `evaluate` query, save, load,
undo and redo, configurations, a feature's own limits, a limited sketch
dimension), `expr::limits::tests` (the clamp and step rule);
`tools/ui-parameter-limits-test.sh` (the mark and the tooltip in Change
Parameters, the warning while typing, the strict refusal, the slider, the
"Only limited" filter).

### Allowed values

`values` is a parameter limit next to `min`, `max` and `step`, on any
parameter: a list of expressions in the parameter's unit (`["'Black'",
"'White'"]`, `["300 mm", "500 mm", "800 mm"]`; they may use other
parameters, which then take part in the dependency order like the other
limits), or a table column ([Configurations and
tables](#configurations-and-tables)). For a configuration option it is
the option's list domain ([The table](#the-table)).

- A **number** whose result is not in the list snaps to the nearest
  listed value (the lower one of two as near), and `limited` is `values`
  (`Length is limited to its allowed value 500 mm (its expression gives
  520 mm)`); a **strict** parameter refuses it instead (`parameter
  Length: 520 mm is not one of its allowed values 300 mm, 500 mm, 800
  mm`). With `min`, `max` or `step` as well, the result is clamped and
  snapped first, then snapped to the list.
- A **text** whose result is not in the list is always refused (`parameter
  Color: 'Green' is not one of its allowed values 'Black', 'White'`): a
  text has no nearest value. `values` is the only limit a text parameter
  can have.
- `add_parameter` and `set_parameter` take `values` as a list of
  expression texts or numbers (in the parameter's unit), or a column
  (`"Screws.Size"`); `null` or `[]` removes it in `set_parameter`. The
  `parameters` query's `limits` has `values` (as written, or null),
  `values_value` (evaluated: mm or rad for a number, the texts for a text)
  and `values_text` (`["300 mm", …]`). The design file stores `values`
  with the parameter; undo, copies and renames treat it as the other
  limits; the parameters CSV has a `values` column (the list as a JSON
  array of expression texts, `["300 mm","500 mm"]`; empty for none).

### Text parameters

A parameter whose unit is `Text` has a text as its value instead of a
number, such as the label of a lid. Its expression is a text expression;
the full rules are in `core/expr/src/lib.rs` (grammar, rules 23 to 30), as
a superset of [Values](core.md#values): an expression without texts parses
and evaluates as there.

- **Texts in expressions.** A text is in single quotes, as `.f3d` designs
  write it (`'6qt'`), or in double quotes (`"Box "`). A quote of the same
  kind inside is doubled (`'It''s'`, `"say ""hi"""`); the other kind is an
  ordinary character (`"It's"`). The quoted unit of `value(x; "mm")` is
  still a unit.
- **Joining.** `a & b` joins its operands as text: `"Box " & GridX & "x" &
  GridY` is `Box 6x4`. A number is written as `text(x)` writes it: in the
  document's unit of its dimension with at most six decimals (`15 mm`,
  `30 deg`, `6` for a unitless one). `&` binds less tightly than `+` and
  `-` and more tightly than comparisons.
- **Functions.** `concat(a; b; …)` joins as `&` does. `text(x; [format])`
  writes a number; the format is a pattern of zeros and `#`s with at most
  one decimal point (`"0.00"`, `"0.0#"`, `"000"`), optionally followed by
  a unit (`"0.0 in"`, or only `"in"`) that the value is written in (a
  unitless value is read in it); without a unit the document's unit of the
  value's dimension follows the number, and halves round away from zero
  (`text(Width; "0.00")` is `15.00 mm`; `text(value(Width; "mm"); "0")` is
  `15`). `left(t; [n])` and `right(t; [n])` give the first and last `n`
  characters (one by default), `len(t)` the number of characters
  (unitless). Function names are case-insensitive; the names of these
  five are functions only before `(`, so parameters named `Text`, `Left`
  or `len` keep their names.
- **Choices and comparisons.** `if`, `ifs`, `switch`, `choose`, `iferror`
  and `let` take texts as values (the values of one choice are all texts
  or all numbers); `==` (and `=` in parentheses) and `<>` compare two
  texts, case included.
- **Never mixed.** A text is never accepted where a number is expected,
  nor a number where a text is: `'5' + 1`, `sin(Label)`, a text parameter
  as a feature's length or count, `left(5; 1)`, a text compared with a
  number, and a number as a text parameter's value are refused ("text
  where a number is expected", "a number where text is expected: make text
  of it with text(…) or &"). Only `&`, `concat` and `text` make text of
  numbers.
- **Commands.** `add_parameter` with a text expression and no `unit` makes
  a text parameter (`{"cmd": "add_parameter", "name": "Label",
  "expression": "'6qt'"}`), as does `"unit": "Text"`. `set_parameter` with
  `unit` `Text` makes a parameter a text one (its expression must give a
  text), and another unit a number again; a parameter a sketch text
  follows keeps its unit (`… Sketch1 uses it as a text`). A text
  parameter has no limits but `values`: `min`, `max` or `step` for one is
  refused ("a text parameter has no minimum, maximum or step").
- **The `parameters` query** gives a text parameter `"unit": "Text"`,
  `"text"` its text and `"value"` 0. The `evaluate` query takes `"kind":
  "text"` (or a text parameter's name as `parameter`) and answers `text`,
  `references` and `expression`, no `value`.
- **Sketch text.** A sketch text can follow a text parameter: the sketch
  definition's `text_values`, or `value` in `sketch.add_text` and
  `sketch.edit_text`: a text parameter's name (`"value": "Label"`), or a
  text expression (`"value": "'Box ' & GridX"`), which becomes the
  sketch's own text parameter of the text (the next free `d<n>`, comment
  `Sketch1 t9 text`, deleted with the sketch; a new expression changes
  it). `""` in `sketch.edit_text` stops the text following one; it keeps
  its string. A number parameter or a number expression there is refused.
  The text is laid out with the parameter's text, and so is an emboss or
  an extrusion of it: a change of the parameter (or of what its expression
  uses) lays the sketch out again and recomputes what uses it, and a
  change that leaves its text as it was recomputes nothing. The `sketch`
  query gives such a text its parameter's `text` and `value`:
  `{"parameter": "Label", "expression": "'6qt'", "own": false}` (`own`:
  the sketch's own parameter).
- **Files, undo, CSV.** The design file stores a text parameter with
  `"unit": "Text"` and its expression, and the sketch's `text_values` by
  parameter name; undo, redo, renames, copies and configurations treat it
  as any parameter. The [CSV](#parameters-as-csv) export writes its unit
  `Text` and its text as its value, and the import reads text rows of
  both tables.
- **The `.f3d` import** creates the file's text parameters (unit `Text`)
  with their expressions (`'6qt'`, `Label & ' lid'`); an expression that
  does not evaluate (a text without quotes, as some designs keep it) is
  taken as the text itself and reported with the parameters taken as
  values. The text parameter a design keeps for each sketch text (role
  `Text1-Text`, the sketch's model parameter) becomes the sketch's own,
  and the sketch's text follows it when its string is the parameter's
  text: the text of that number, or the only one with that string; a text
  is never changed by the link. A link the model refuses leaves the texts
  as they are.

Tests: `expr::tests` (`text_literals_and_their_quotes`,
`ampersand_joins_texts_and_numbers`, `text_functions`,
`texts_and_numbers_do_not_mix`, `choices_and_comparisons_of_texts`,
`lookup_function_names_stay_parameter_names`, `texts_have_a_length_limit`,
`text_parameters_in_a_table`), `parameters::tests`,
`api::text_parameter_tests` (a sketch text following a text parameter
and an expression of its own, its recompute on a change and only then,
the type errors both ways, no limits, save and load),
`api::evaluate::tests::evaluates_texts`, `parameters_csv_tests`
(`text_parameters_go_out_and_come_back`), and the import's
`text_parameters_are_imported_and_sketch_texts_follow_them` (a synthetic
design).

### Parameter groups

User parameters can be put in groups, so that a design with many of them
lists them by what they belong to (`Table`, `Cabinet`, `Material`). A
group is organization only, like a comment: no value, expression or
feature changes with it, and no group command recomputes. The commands
(`add_parameter_group`, `rename_parameter_group`,
`delete_parameter_group`, `set_parameter_group`) and the
`parameter_groups` query are in [Timeline and
parameters](core.md#timeline-and-parameters).

- **A path.** A group is a path of names nested with `/`:
  `Cabinet/Doors` is the group Doors in the group Cabinet. Each name is
  written trimmed (`" Cabinet / Doors "` is `Cabinet/Doors`); an empty
  name in a path (`Cabinet//Doors`, `/Cabinet`) is refused. A group's
  parent groups always exist: making `Cabinet/Doors` makes `Cabinet` too.
- **A parameter is in at most one group.** `add_parameter` takes `group`
  (in the same undo step; the group is made when it does not exist), and
  `set_parameter`'s `group` moves a parameter (`""` takes it out of its
  group). `set_parameter_group` moves several in one undo step
  (`{"cmd": "set_parameter_group", "names": ["width", "depth"], "group":
  "Cabinet"}`, `Move 2 Parameters to Group Cabinet`). Only user
  parameters have groups: a dimension's or a feature's parameter is
  refused (`d1 is not a user parameter: only user parameters go in
  groups`). A parameter that is deleted, or that a feature adopts, leaves
  its group; a renamed one keeps it.
- **Groups without parameters are kept.** `add_parameter_group` makes a
  group before anything is in it (`Add Parameter Group Cabinet`); a
  group whose parameters all moved away stays.
- **Rename.** `rename_parameter_group` gives a group a whole new path
  (`{"group": "Cabinet", "new_group": "Table"}`, `Rename Parameter Group
  Cabinet to Table`): its subgroups and every parameter in them follow
  (`Cabinet/Doors` becomes `Table/Doors`). A new path may put the group
  under another one (`Material/Fronts`); the parents it lacks are made.
  Refused: a group that does not exist, a path another group has, and a
  path within the group itself. The same path is no undo step.
- **Delete.** `delete_parameter_group` never deletes a parameter: the
  group's own parameters move to its parent group (out of any group when
  it is at the top), and its subgroups with their parameters move up a
  level, merged with a group of the same path there (`Delete Parameter
  Group Cabinet`). The result's `moved` lists the parameters that were in
  the group itself.
- **Undo.** Each command is one undo step; a command that changes nothing
  (a parameter already in the group) is none.
- **Queries.** The `parameters` query gives a grouped parameter's `group`
  (none for an ungrouped one); the `parameter_groups` query lists every
  group with its `path`, its own `name`, its `parent` and the `parameters`
  in it, a parent before its subgroups, in the order the groups were made.
- **The design file.** A grouped user parameter is saved with
  `"group": "Cabinet/Doors"`, and the top-level `parameter_groups` lists
  every group's path (also of a group that holds no parameter) in order. A
  file without them opens with every parameter ungrouped. Comparing two
  designs reports a parameter whose group changed (`group`).

Edit Parameters shows the groups under User Parameters (`app/COMMANDS.md`,
"Edit Parameters, groups").

Code: `core/model-leaves/src/parameter_groups.rs` (`ParameterGroups`, the paths),
`core/model-commands/src/document/parameter_groups.rs` (the commands),
`core/model-api/src/parameter_groups.rs` (the commands and the query).
Tests: `core.model` (`parameter_groups.rs`' own), `core.model.api`
(`core/model-tests/api/src/parameter_groups_tests.rs`: nested paths,
moves, rename and delete with parameters, undo, the file round trip and a
file without groups), and the UI tests
`tools/ui-parameter-groups-test.sh`.

### Typed parameters and parameter forms

Typed and published user parameters, their form properties, the parameter
groups' form properties and the `form` query: see
[parameter-forms.md](../../../../docs/parameter-forms.md). The commands
and the `form` query are in [Timeline and
parameters](core.md#timeline-and-parameters); a component's form is in
[Options of inserted components](#options-of-inserted-components).

### Formula assistance

| Query | Fields | Result |
|---|---|---|
| `formula_help` | `expression`, `cursor` and optional `selection_end` (UTF-8 byte positions), `kind` (`length`, the default, `angle`, `unitless` or `text`), optional `unit` (`"mm"`, `"deg"`, `"mm^2"`, `""` for a number, `"Text"`: checks the value in that unit, in place of `kind`'s), `parameter` (evaluates in that existing parameter's unit), `tokens_only`, and for an equation curve's formula `variable`, `variable_value`, `variable_unit`, `expression_units` (below) | `functions`, and as the formula allows `signature`, `result`, `selection`, `error`, `units`, `tokens`, `tables` (below); with `tokens_only` only `tokens`. Read-only: it never changes the formula, parameters or limits |

```json
{"query":"formula_help","expression":"FLOOR(length / pitch)","cursor":6,"selection_end":20,"kind":"unitless"}
```

- **The answer.** `functions` is always there: the supported function
  catalog with argument labels, descriptions and examples. An unfinished
  call can return `signature` with its current zero-based argument. A
  complete formula returns `result` (`{"text": …}` for `kind` `text`, and
  then no selection is inspected); `selection` describes the smallest
  AST node containing the cursor or selection, its byte range and
  evaluated text. It keeps lexical `LET` bindings and reports actual
  dimensions rather than promoting a selected ratio to the field's length
  unit. A piece that gives a text is told as its text, without `value`
  (`'Black'` and `Color` in `Color == 'Black'`, beside the comparison's
  number in `result`); a formula that as a whole gives a text where a
  number is wanted keeps its error. `tables` gives each table's `name` and `columns` (`name`,
  `unit`), for completion ([Tables](#tables)).
- **Errors.** `error` has `message` in the words of a refused parameter
  command (`table_lenght is not a parameter. Did you mean
  table_length?`, [Refused expressions in
  words](core.md#refused-expressions-in-words)), `detail` with
  the offset, and `start` and `end`, the UTF-8 byte range a field marks; a
  `selection`'s `error` is in words with its `detail` beside it. Add User
  Parameter checks a new parameter's expression with `unit` before OK.
- **Colours and completion.** `units` lists the unit names a value may
  take (`mm`, `deg`, `in`, …), and `tokens` the formula's pieces in order,
  `{kind, start, end}` with UTF-8 byte ranges (white space is in none),
  from the parser's own tokenizer (`expr::assistance::tokens`): `number`,
  `unit`, `name` (a parameter of the design), `unknown` (a name no
  parameter has, or a table the design has none of), `local` (a name a
  `LET` binds), `table` and `column` (`Screws.dk`), `function`, `keyword`
  (`LET`, `PI`, `E`), `operator` (also the `.` of a column), `bracket`,
  `separator` (`;`, `,`), `text` (quoted, also one not closed yet) and
  `error` (a character the tokenizer refuses, a name after a value that is
  no unit, an unknown function). An unfinished or wrong formula keeps its
  pieces: after a refused character the rest is cut again. With
  `"tokens_only": true` the response is only `{"tokens": […]}` (nothing is
  evaluated), for colouring the text on each key.
- **An equation curve's formula** gives `variable` (`x`, `t`) and
  optionally `variable_value` (1 when left out): the variable's tokens are
  `local`, and the formula is evaluated as the curve evaluates it (see
  [Equation curves in a
  sketch](sketch-geometry.md#equation-curves-in-a-sketch)).
  `variable_unit` (`length` or `angle`) makes the variable that quantity,
  `variable_value` in the design's length or angle unit. A copied curve's
  `expression_units` (its record's) are read instead of the design's units;
  `result`'s `text` stays in the design's length unit.

The editor's templates are ordinary expression text; limits are set with
`set_parameter` ([Parameter limits](#parameter-limits)).

## Parameter commands and queries

### Move to User Parameters

| Command | Fields | Result |
|---|---|---|
| `move_to_user_parameters` | `names`: model parameters (kind `model` in the `parameters` query) | `user_parameters`: for each moved parameter its `name`, the `feature` that owned it (uid) with its `feature_name` (absent for a model parameter no feature owned) and the `slot` of that feature that uses it (`extent.distance`; empty when none does); one undo step `Move depth to User Parameters` (`Move 2 Parameters to User Parameters`) |

```json
{"cmd": "move_to_user_parameters", "names": ["depth", "ring_od"]}
```

Moves any model parameter, a feature's or a sketch dimension's, to the
user parameters as it is. A sketch dimension's own parameter also moves
with `sketch.set_dimension` and its bare name; a feature's value has only
this command (`edit_feature` with the bare own name leaves the slot as it
is; [Values](core.md#values)).

- Each parameter becomes a user parameter, in no group, with its name,
  expression, value, unit, limits and comment; its feature or sketch goes
  on using it (features refer to parameters by id), by its name as a user
  parameter, so nothing recomputes and the shape stays as it is.
  Expressions, configurations, bindings and comments that name it keep
  it. The result is what `sketch.set_dimension` with the bare own name
  makes of a dimension's parameter.
- A name given twice counts once.
- Refused, with nothing moved, in words: an unknown name; a user
  parameter (`gap is a user parameter already`); a measured value (a
  driven dimension's reference, a bound length's, a measured
  parameter's: `… is a value the design measures, not one it is given:
  only a value that is set can be a user parameter`); a parameter more
  than one value uses, two slots of its feature (two dimensions of a
  sketch) or another feature's value as well (`depth is used by more
  than one value (Extrude1; Extrude2): only a parameter that one value
  uses moves to User Parameters`, a feature using it in several values
  as `Sketch1: 2 values`); an empty list.
- The application runs it from the context menu of a model parameter's
  row in Edit Parameters (app/COMMANDS.md, "Edit Parameters: Move to User
  Parameters").

Code: `Document::move_to_user_parameters` in
`core/model-commands/src/document/parameter_moves.rs`;
`core/model-api/src/parameter_moves.rs`. Tests:
`core/model-tests/api/src/move_to_user_parameters_4788_tests.rs`; the UI
test `tools/ui-move-to-user-parameters-test.sh`.

### Where Used of a parameter

| Query | Fields | Result |
|---|---|---|
| `parameter_uses` | `name` (the parameter), or without it `expression` (a field's value) and `own` (the field's own parameter), both optional | for `name`: `{name, kind, expression, uses}`; without it: `{parameters}`, the parameters the value refers to that the design has, each once in order of first appearance, `own` last when the design has it (none for neither, or for a value that does not parse). Read-only: no undo step, no recompute |

Every use of one parameter in the design, to see what it controls before
changing it: a user parameter, a feature's or a dimension's model
parameter (automatic as `d4` or named), or a driven dimension's
reference parameter. Each use is an object with `kind`, `direct` and
`via`:

- `dimension`: a sketch dimension's value; `field` is the dimension's kind
  in words (`length`, `horizontal distance`, `radius`);
- `field`: a feature's field (a sketch's pattern, offset, text or conic
  value too); `field` in words, its last part of the definition without
  ids (`distance`, `taper angle`, `pattern spacing`);
- `formula`: the formula of another parameter that reaches it (a user
  parameter, also one a field holds directly); a field's own parameter
  has none, its formula is that field's value;
- `other`: another stored use, in `text` as the model names it when it
  refuses a delete (`the CAM setup Setup 1`, `the nest Nest 1`, `the cut
  sheet CutSheet1`, `the suppression of
  Extrude2`, `the condition of the field Hole_size`, `the name of the
  component Panel Oak`, `an Equation Curve of Sketch1`, `EquationCurve1`,
  `the option Length of slide`, `the explode view Explode1`, `a sketch
  dimension of the drawing Drawing1`, `a dimensional constraint of the
  drawing Drawing1`, `the rule Rule1`, `the configurations`).

A `dimension` or `field` use has `owner` (the feature's name),
`owner_type`, `slot` (its place in the definition, for agents and logs:
`extent.distance`, `dimensions[k3].length`), `parameter` (the parameter
the field holds), `own` (true when that is the feature's own parameter)
and `expression`: the field's value, its own parameter's formula, or the
name of the parameter it holds directly. A `formula` use has `parameter`
and `expression`, and `owner` and `owner_type` when a feature owns the
parameter. `suppressed` is true for a suppressed feature's use.
`component` is the name of the owner's component when that is not the
design's root (`"component": "Bracket"`); a use in the root has none.
`field` is the field in English words for agents and logs (`distance`,
`taper angle`, `pattern spacing`); a second side's field says so
(`distance of side 2` for an Extrude's `extent.side2.distance`,
`thickness of side 2` for `thin.side2.thickness`), apart from the first
side's. The application words the field from `slot` in the interface
language.

`direct` is true when the use refers to the inspected parameter itself;
otherwise `via` names the parameters between them, from the inspected one
outwards: with `depth = width / 2` and an Extrude whose distance is
`depth`, the extrusion's distance is a use of `width` with `via`
`["depth"]`, and `depth`'s formula is a direct use. Each parameter is
reached once, by its shortest chain of formulas. A driven dimension's own
reference parameter is no use of it. The order: the dimensions and fields
in timeline order, then the formulas, then the other uses.

```json
{"query": "parameter_uses", "name": "width"}
{"query": "parameter_uses", "expression": "width + gap", "own": "d4"}
```

An unknown name is refused (`unknown parameter w`); an unused parameter
has an empty `uses`. The application's **Where Used…** shows the answer
(app/COMMANDS.md, "Where Used of a parameter").

Code: `core/model-commands/src/document/parameter_uses.rs` (`parameter_uses`,
`expression_parameter_names`), `core/model-api/src/parameter_uses.rs`.
Tests: `core/model-tests/api/src/parameter_uses_3112_tests.rs` (a direct
sketch dimension, an Extrude's distance through a formula, the formula
and a suppression condition as another use, an expression's parameters
to choose from, an unused and an unknown parameter, a dimension's model
parameter, and nothing changed; an Extrude's two sides as two uses told
apart, a use inside a component with its name) and
`core/model-tests/links/src/parameter_readers_6697_tests.rs` (the formulas
of names, Equation Curves and a linked design's option).

### Parameters by model location

| Query | Fields | Result |
|---|---|---|
| `parameter_locations` | | `{parameters}`: one per parameter in the parameters' order, `{name, references}`. Read-only: no undo step, no recompute |

Every parameter's direct references at once, each dimension's and field's
with the model paths it is in, to follow shared parameters through a
design from a place of the model or from a parameter: Edit Parameters'
two grouped views (app/COMMANDS.md, "Parameters grouped by model location
or by name") are built from one answer.

A reference is a `parameter_uses` use ([Where Used of a
parameter](#where-used-of-a-parameter)) without `direct` and `via`, every
one being direct: `kind` (`dimension`, `field`, `formula`, `other`), and
as there `owner`, `owner_type`, `component`, `field`, `slot`, `parameter`,
`own`, `expression`, `suppressed` and `text`; with `paths`, empty for a
formula and another use. A field's own parameter (`d4` of an Extrude's
distance, a driven dimension's measured value) has its own place as a
reference (`own` true), and the parameters its formula refers to have the
same place; a parameter held directly by a field has it too. A parameter
nothing refers to has no reference. The references: the dimensions and
fields in timeline order, then the other parameters' formulas, then the
other stored uses.

A path is the list of its places from child to parent, each `{kind,
uid, name, occurrence, feature}`:

- `sketch`: the sketch whose dimension or value it is, or the sketch a
  feature uses (one path per sketch the feature uses);
- `feature`: the feature whose field it is, or each feature (not a
  sketch) that uses the sketch (one path each);
- `body`: each body at the marker the feature made or changed (one path
  each), `feature` its creating feature;
- `component`: the occurrences of the component the body (else the
  feature or sketch) is in, from its own up to the one placed in the
  root, `uid` the occurrence's component and `name` the occurrence's
  (`Peg:1`); a component placed twice gives two paths, told apart by
  their occurrences even when the names match; a component placed
  nowhere is one place with its own name and no occurrence.

Places that do not apply are left out: a feature without a sketch starts
with the feature, a sketch no feature uses has no feature, a feature with
no body at the marker (a construction plane, one after the marker or
suppressed) has none, and a place in the root has no component.
`occurrence` is the placement a place is seen in (`O1/O3`, empty in the
root): a sketch's, feature's and body's the occurrence of its component
on this path, a component's its own. `feature` is the timeline's
feature: a sketch's or a feature's own uid, a body's creating feature;
none for a component.

```json
{"query": "parameter_locations"}
→ {"parameters": [{"name": "width", "references": [
     {"kind": "dimension", "owner": "Sketch1", "owner_type": "sketch",
      "field": "length", "slot": "dimensions[k3].length", "parameter": "d1",
      "own": true, "expression": "width", "component": "Peg",
      "paths": [[{"kind": "sketch", "uid": "F1", "name": "Sketch1", "occurrence": "O1/O2", "feature": "F1"},
                 {"kind": "feature", "uid": "F2", "name": "Extrude1", "occurrence": "O1/O2", "feature": "F2"},
                 {"kind": "body", "uid": "F2.b0", "name": "Pin", "occurrence": "O1/O2", "feature": "F2"},
                 {"kind": "component", "uid": "C2", "name": "Peg:1", "occurrence": "O1/O2"},
                 {"kind": "component", "uid": "C1", "name": "Asm:1", "occurrence": "O1"}]]},
     {"kind": "formula", "parameter": "depth", "expression": "width / 2", "paths": []}]},
   {"name": "free", "references": []}]}
```

Code: `core/model-commands/src/document/parameter_locations.rs`
(`Document::parameter_locations`, the paths from
`DocState::sketches_used_by`, the results' change heads and
`Assembly::paths_to`; the uses' words shared with `parameter_uses.rs`),
`core/model-api/src/parameter_locations.rs`. Tests:
`core/model-tests/api/src/parameter_locations_3255_tests.rs` (a nested
design: a sketch dimension in a component placed under two parents, a
field on another component's body, a construction plane without a sketch
or a body, a formula, a parameter used only by another formula, an unused
one, a model parameter's own place and its use in a formula, nothing
changed).

### A parameter's range tried on a copy

| Query | Fields | Result |
|---|---|---|
| `parameter_range` | `parameter` (name); optional `values` (1 to 50 numbers in mm, radians or plain numbers, as `set_parameter`'s `value`) or `steps` (2 to 50 values evenly from its min to its max, both included; 2 when neither is given), `time_limit_s` (1 to 600 seconds for all values together, default 30) | `parameter`; `current` (`value`, `text`, `body_count`, `bodies`, `failed_features`, `feature_warnings`); `values`, one per value: `value`, `text`, then `changed`, `body_count`, `body_count_change`, `bodies` (`uid`, `name`, `volume`, `bbox` {`min`, `max`}, and `volume_change` and `bbox_change` {`min`, `max`} against the same body at the current value, or `new`; `changed`), `removed_bodies` (`uid`, `name`), `failed_features` (`feature`, `name`, `error`, `new` when it does not fail at the current value), `new_warnings` (`feature`, `name`, `warning` as the feature gives it, `message` as a person reads it), `applied`, `applied_text` and `limited` when the limits held the parameter at another value; or `error` when `set_parameter` refused the value; or `timed_out`; `timing_ms` each; `timed_out`, `timing_ms` and `time_limit_s` of the whole query; changes nothing |

```json
{"query": "parameter_range", "parameter": "HoleOffset", "steps": 3}
```

Evaluates the design at values of one parameter, by default its min and
its max ([Parameter limits](#parameter-limits)), without changing the
document: each value is set with `set_parameter` on a copy of the
document that recomputes from its cached results, and the answer
compares the design there with the design at the current value. The
document, its undo history, its results and its revision stay as they
were. One parameter at a time.

- A value is set as `set_parameter`'s `value` sets it: limits that are
  not strict hold it at the min, the max or the step (`applied`,
  `limited`), a strict limit refuses it (`error`), and the
  configurations' rules follow it.
- `changed` is true when the body count differs, a body is new or gone,
  a volume differs by more than a millionth of it, a box corner moves
  more than 0.000 001 mm, a feature fails or stops failing, or a feature
  warns of something it does not warn of at the current value (a region found as two
  regions after a sketch change, `region r{…} found as r{…} + r{…} after
  a change in Sketch1`). Bodies are those at the timeline marker, in
  their component's coordinates, as the `bodies` query gives them;
  without measurements from the geometry kernel a body has no `volume`.
- The time limit covers all values: a value whose recompute is still
  running when it passes is stopped and, with the values after it, has
  `timed_out` instead of a result; what was evaluated before is kept in
  the answer. A cancel of the document's running job rejects the query.
- A text parameter, an unknown name, a parameter without the min or the
  max (when no `values` are given), `values` and `steps` together, and a
  time limit out of its range refuse the query.

Code: `core/model-api/src/parameter_range.rs` (with `Document::fork`).
Tests: `core/model-tests/api/src/parameter_range_tests.rs` and the
module's own tests (the time limit).

### Parameters as CSV

The parameters are exported to and imported from CSV
(`parameters_csv.rs`, `document/parameters_csv.rs`,
`api/parameters_csv.rs`). The CSV is the text of the query or the
command: the application reads and writes the file.

| Query | Fields | Result |
|---|---|---|
| `parameters_csv` | `kinds` (optional: a list of `user`, `model`, `reference` and `linked`; only the parameters of these kinds, all when left out) | `csv`: MitCad's table of the parameters, `parameters`: the number of rows written; with `kinds` also `use_left_out`: how many of the written parameters use, in their expression or limits, a parameter the table leaves out |
| `parameters_csv_preview` | `csv` | what `import_parameters_csv` would do (the answer below); nothing changes |

| Command | Fields | Result |
|---|---|---|
| `import_parameters_csv` | `csv`: MitCad's table or the `.f3d` application's parameter table | what it did, as the preview, and `moves` (the configuration options the [cascade](#the-cascade) moved; left out when there are none); one undo step `Import Parameters`, none when nothing changes |

Both formats are UTF-8 (a byte order mark is skipped) with RFC 4180
quoting: a field with a comma, a quote, `;`, a line break or leading or
trailing space is quoted, a quote in it doubled. Numbers have decimal
points. MitCad writes CRLF after each row and reads any line break. A
header with semicolons and no comma is read with `;` between fields.
Columns are found by their names in the header (any case, any order);
`name` and `expression` are needed, the others are optional.

- **MitCad's table**, header
  `name,kind,unit,expression,value,comment,favorite,min,max,step,strict`:
  one row per parameter in creation order, its kind (`user`, `model`,
  `reference`, `linked`), its unit as the `parameters` query gives it (`""` for
  unitless, `Text` for a [text parameter](#text-parameters), whose value
  column is its text as it is), its expression, its value as a number in
  its unit (the shortest decimal that gives the value back: `12.5`, `90`
  for `90 deg`; the limited value), its comment, `true` or `false` for a
  favourite, and its [limits](#parameter-limits): `min`, `max` and `step`
  as written (`10`, `count * 20 mm`, `0.5 mm`; empty when not set) and
  `true` or `false` for `strict`.
- **The parameter table CSV of the `.f3d` application**, header
  `Name,Unit,Expression,Value,Comments,Favorite` exactly: an empty unit
  for unitless parameters, `°` for degrees, `Text` for text parameters
  (with expressions such as `'6qt'`). The import reads it directly; MitCad
  does not write it. Its expressions are in the language of
  [Values](core.md#values), which reads those of `.f3d` designs.

To take the shared values of one design to another without the parameters
of its features, export the user parameters alone:

```json
{"query": "parameters_csv", "kinds": ["user"]}
```

The header, the columns and the rows are those of the whole table, so the
import reads the text as any other. A parameter counted in `use_left_out`
uses a name the other design may lack (the import then takes its `value`)
or have as its own parameter (the import then uses that one).

An import takes the rows as the `.f3d` import takes a design's
parameters (`core/import-replay/src/params.rs`):

- **Names.** A name MitCad cannot use (a unit such as `mil`, a function,
  other characters) gets a free one as the `.f3d` import gives it
  (`mil_1`, `a b` as `a_b`, `2nd` as `p_2nd`), chosen among the table's
  other names so that importing the same table again finds it; the
  expressions that use it follow (whole names). A second row of a name and
  a row without a name are refused.
- **Existing names change, new ones are added** as user parameters (a
  `model` or `reference` row of a name the design lacks too, noted). A
  user parameter takes the row's expression, unit, comment and
  favourite; a new unit is refused where a feature uses the parameter as
  another kind of value. A model parameter (a feature's) changes only its
  expression and limits: its unit, comment and favourite stay, and the
  row notes what it kept. A reference parameter (a driven dimension's) is
  read-only and has no limits: a row with another expression or with
  limits is refused. So is a row that changes a [linked skeleton's
  parameter](linked-designs.md#a-linked-skeletons-parameters).
- **Limits** ([Parameter limits](#parameter-limits)). The `min`, `max`,
  `step` and `strict` columns the table has replace the parameter's
  limits: an empty cell removes that limit, an empty or missing `strict`
  keeps what the parameter has, and a column the table lacks keeps the
  parameter's limit (the `.f3d` application's table has none). Their
  names follow renames as the expressions do. A limit that is wrong (one
  that does not parse or evaluate, a minimum above the maximum, a step that
  is not positive, a circular reference) refuses the row with the reason;
  a strict parameter whose result is outside its limits takes its `value`
  instead, or is refused. A new value is clamped and snapped as the limits
  say, and the row's `limited` says which limit took effect.
- **Order.** Rows are taken in dependency order (of their expressions and
  limits), so an expression or a limit may use a parameter of a later
  row. Rows in a circular reference, or that use one, take their `value`.
- **The `value` column** is used only where the expression does not
  evaluate (an unknown name, a wrong unit, a cycle): a number read in
  the row's unit, or a value with its unit, kept as the expression
  (`7.5 mm`) with `from_value` and the expression's `reason`. Without a
  value that evaluates, the row is refused with the reason.
- **Units.** The `unit` column's unit (`mm`, `in`, `deg`, `°`, `""` for
  unitless, any unit the [Values](core.md#values) take); one that does
  not parse refuses the row. Without a unit column a new parameter gets
  the unit of its expression's value, as `add_parameter` gives it.
- **Text parameters** (unit `Text`, or kind `text`) are [text
  parameters](#text-parameters): their expressions are text expressions
  (`'6qt'`, `'Box ' & GridX`); a `value` cell, used where the expression
  does not evaluate, is the text itself (`plain words`, kept as `'plain
  words'`) or a quoted text (`'6qt'`). Without a unit column, a new
  parameter whose expression gives a text is a text parameter.
- **Configurations.** An import is a change of parameters: the options
  of the configuration table go through [the cascade](#the-cascade)
  after it, in the same undo step.

A table that is not a parameter CSV (no `name` or `expression` column, a
quoted field not closed, nothing at all) refuses the query or the command
with the reason.

The preview and the import answer: `format` (`mitcad` or
`parameter_table`), the counts `added`, `changed`, `renamed` (rows added
or changed under a name of MitCad's own), `unchanged`, `refused`,
`skipped`, `summary` (`5 to add, 1 to change, 1 renamed, 1 refused, 1
skipped`, the nought counts left out; `nothing` when all are) and `rows`
in the file's order:

| Field | |
|---|---|
| `line` | the line the row starts on (the header is line 1) |
| `name` | the name in the file |
| `renamed` | the MitCad name, when the file's cannot be used |
| `action` | `add`, `change`, `unchanged`, `refuse` or `skip` (no row is skipped: every kind of row is imported or refused; `skip` and `skipped` stay for clients) |
| `changes` | of a `change`: `expression`, `unit`, `limits`, `comment`, `favorite` |
| `expression`, `unit` | after the import (the file's for a refused or skipped row) |
| `value`, `text` | after the whole import (mm or rad; `"35 mm"`; the limited value), not for a refused or skipped row; a text parameter has only `text`, its text |
| `limits` | `min`, `max`, `step` (as written, or null) and `strict` after the import (the file's for a refused row); left out when there are none |
| `limited` | `min`, `max` or `step`: the limit that changed the value after the import; left out when none did |
| `from_value` | true when the `value` column was used |
| `reason` | why the row is refused or skipped, or why its expression was not used |
| `notes` | what else stayed (`a model parameter keeps its unit mm, its comment`) |

Tests: `parameters_csv::tests` (quoting, lines, the header's format,
free names), `parameters_csv_tests` (a design exported and imported
into itself, nothing changing, and into a new design, the same
parameters with their limits, also one using a later parameter and a
strict one; a synthetic parameter table of the `.f3d` application with
unitless counts, `floor` and `round` of length ratios, `°`, quoted
comments with commas, a text parameter, a unit's name, forward
references, a cycle and unknown names; existing parameters changed as
their rows say, limits given to a model and a user parameter, a new one
clamped, a wrong limit refused; tables refused; a text row exported and
imported again, a text row taking its value, type errors refused),
`api::parameters_csv::tests` (the query, the preview and the command; the
user parameters alone taken to another design);
`tools/ui-parameters-csv-test.sh` (Change Parameters' Export and Import
with its preview, a maximum that clamps a dimension).

## Tables

A design keeps named tables of data (screw sizes, standard dimensions)
that parameter expressions look values up in with `Table.Column` and the
lookup functions `XLOOKUP`, `MATCH` and `INDEX` (the design is
[docs/table-lookups.md](../../../../docs/table-lookups.md); `tables.rs`,
`document/tables.rs`, `api/tables.rs`):

```text
Size    = 'M5'
HeadDia = XLOOKUP(Size; Screws.Size; Screws.dk)   → 8.5 mm
```

| Command | Fields | Result |
|---|---|---|
| `set_table` | `name`, `table`: `comment`, `columns` [{`name`, `unit`}], `rows` (arrays of cells: numbers in the column's unit, texts, null) | `changed`: the parameters whose values changed; `moves`: the configuration options it moved ([Configurations and tables](#configurations-and-tables)); creates the table or replaces it; one undo step `Edit Table <name>`, none for the same table |
| `rename_table` | `name`, `new_name` | `{}`; the expressions, limits, configuration values and rules that use it follow, and so do the distances and angles of explode steps and the values of CAM setups and operations; undo step `Rename Table <name> to <new_name>` |
| `rename_table_column` | `table`, `name`, `new_name` | `{}`; the same; undo step `Rename Column <table>.<name> to <new_name>` |
| `delete_table` | `name` | `{}`; refused while something uses it, naming each (`table Made is used by the rule Made sizes`): a parameter (its expression, a limit, or a column as its allowed values), a table pattern, a configuration row, a rule (`in_table`, or a list of its column), an explode view with a step that reads it (`the explode view Explode1`), a CAM setup or operation with a value that does (`the CAM operation Pocket 1 of Setup 1`), or a dimension of a drawing sketch (`table Sizes is used by a sketch dimension of the drawing Drawing1`); undo step `Delete Table <name>` |

| Query | Fields | Result |
|---|---|---|
| `tables` | `name` (optional: only that table) | `tables`: each with `name`, `comment`, `columns`, `rows`, `used_by` (the parameters that use it, also by a column as their allowed values), `problems` (first cells more than one row has: lookups find the first) |

- **Names.** A table's name follows the parameter name rules
  (case-sensitive, not a unit, function or constant) and the tables share
  the parameters' namespace: a table cannot take a parameter's name, nor a
  parameter (added, renamed, copied) a table's. Column names use the same
  characters, are unique in their table and may be reserved words (`in`,
  `Max`): a column is only ever written after `Table.`.
- **Cells** are constants. A column's `unit` is any unit a parameter
  takes (`mm`, `in`, `deg`, `mm^2`), `""` for unitless, or `Text`; a
  number cell is in the column's unit (`5.5` in an `mm` column is 5.5 mm),
  a text cell a string, an empty cell `null`. A row has a cell per column;
  a text in a number column, a number in a `Text` column, a number that is
  not finite or a text over the text limit is refused with its row and
  column. At most 10 000 rows and 100 columns.
- **Edits re-evaluate.** `set_table` re-evaluates every parameter that
  uses the table, and the parameters that depend on them, in one step.
  When one of them would fail (a key the table does not have, a column of another
  kind) the command is refused with that parameter and its error, and
  nothing changes; a column that a parameter, a table pattern, an explode
  step, a CAM value or a dimension of a drawing sketch uses cannot be left
  out (`column Screws.dk is used by HeadDia`). The features then recompute by
  the usual rule: only those whose parameters changed value, so an edit
  that changes no used value recomputes nothing. What reads the table
  itself, without a parameter between, follows in the same undo step: table
  patterns, Equation Curves of sketches and 3D Equation Curves (their
  formulas and ranges) with the features after them, and the options of a
  linked design (`link_messages` in the answer, as for a parameter edit); an
  edit of another table evaluates none of them. A pattern whose rows or
  parameter steps give copies values of their own is made again when
  those are looked up in the table. An edit that takes an
  option's value out of its column moves the option ([Configurations and
  tables](#configurations-and-tables)).
- **Renames** rewrite every expression and limit that uses the table or
  the column, keeping the rest of their text, and the configuration rows'
  values, the rules' actions, the distances and angles of explode steps,
  the values of CAM setups and operations (a toolpath pattern's spacings
  too) and the drawing sketches' dimensions; values do not change, and
  toolpaths stay up to date.
- **Copies.** Copying parameters into another design (Paste New, inserting
  a design's copy) brings the tables they use: the same table there is
  used as it is, a different one of the same name gets a free name
  (`Screws_1`), and the copied expressions follow. So do the tables that
  the dimensional constraints and the drawing sketches of the copied
  components' drawings read.
- **Formulas beside the parameters** count as uses too
  (`document/table_readers.rs`): the expressions of bindings (appearance,
  material, visibility, suppression), of purchased items and of the form,
  the formulas of names, the formulas and ranges of Equation Curves in
  sketches and of 3D Equation Curves, and the options of linked designs
  bound to this design's values. A rename rewrites them in its undo step.
  `delete_table`, and `set_table` without a column they read, are refused
  naming each in words (`table Looks is used by the appearance of Body1`,
  `… by the formula of Wall`, `… by the name of the component Panel Oak`,
  `… by an Equation Curve of Sketch1`, `… by EquationCurve1`, `… by the
  option Length of slide`).
- **Configurations** stay separate otherwise: a row can set only the key
  (`Size = 'M5'`), and the lookups follow when it is applied.
- **Drawings.** The expression of a 2D drafting's dimensional constraint
  can look a value up itself. A rename of the table or the column is
  written into it in the same undo step, a changed cell gives the
  constraint its new size in that step, and `delete_table`, and
  `set_table` without the column, are refused with the drawing (`table
  Sizes is used by a dimensional constraint of the drawing Drawing1`; one
  of another component than the root: `… Drawing1 in Bracket`).

The other queries:

- `parameters`: each parameter's `table_dependencies`, the columns it
  looks values up in (`["Screws.Size", "Screws.dk"]`).
- `evaluate`: `table_references`, the same for the expression, beside
  `references`.
- `formula_help`: `tables`, each table's `name` and `columns` (`name`,
  `unit`), for completion.
- `diff`: a `tables` section (the "Tables" lines of the text), by name:
  tables added, deleted, renamed (the same content under another name),
  and changed ones by their comment, columns (`column Pitch added`,
  `column dk mm -> in`) and rows (`table Screws row 3 (M5): dk 8.5 mm ->
  8.7 mm`); rows are matched by their first cell when it tells them apart.

The design file keeps them as `"tables"`, left out when there are none,
each `{name, comment, columns, rows}` (`comment` left out when empty); a
table with a problem, a name twice or a parameter's name is refused.

Classes: all of them are the model's own. Tests: `tables::tests` (the
file form, refused tables), `tables_tests` in the model (recompute only
what a changed value reaches, refused edits, renames, deletes, undo,
copies, configurations), `api::tables_tests` in `core.model.api` (the
commands and queries), `table_steps_and_cam_6682_tests` there (explode
steps and CAM values) and `tables_tests` in `core.model.files-designs`
(saved and read back, the diff's rows).

### Tables as CSV

A table of the design is exported to and imported from CSV, one file per
table (`tables_csv.rs`, `document/tables_csv.rs`, `api/tables_csv.rs`).
It is separate from the [parameters CSV](#parameters-as-csv). The CSV is
the text of the query or the command: the application reads and writes
the file.

| Query | Fields | Result |
|---|---|---|
| `table_csv` | `name` | `csv`: the table as CSV, `rows`: its number of rows |
| `table_csv_preview` | `name`, `csv` | what `import_table_csv` would do (the answer below, without `moves`); nothing changes |

| Command | Fields | Result |
|---|---|---|
| `import_table_csv` | `name`, `csv` | what it did, as the preview, and `moves`: the configuration options it moved, as `set_table`'s ([Configurations and tables](#configurations-and-tables); empty when the table is already as the file has it); creates the table `name` or replaces it whole (a table it replaces keeps its comment); one undo step `Import Table <name>`, none when the table is already as the file has it |

```json
{"query": "table_csv", "name": "Screws"}
{"query": "table_csv_preview", "name": "Screws", "csv": "Size [Text];d [mm]\r\nM5;5\r\n"}
{"cmd": "import_table_csv", "name": "Screws", "csv": "Size [Text],d [mm]\r\nM5,5\r\n"}
```

The file is UTF-8 (a byte order mark is skipped) with RFC 4180 quoting
and CRLF, read and written as the parameters CSV is; a header with
semicolons and no comma is read with `;` between fields.

- **The header** has a field per column: its name with its unit in
  brackets, `Size [Text],d [mm],dk [mm],Pitch [mm]`, `[]` for unitless,
  any unit a parameter takes (`mm`, `in`, `deg`, `mm^2`). A unit that is
  not one refuses the file.
- **Cells.** A cell of a number column is read as a constant expression
  in the column's unit: `5,5` (a decimal comma) is 5.5, a plain `5` in an
  `mm` column is 5 mm, `0.25 in` there is kept as 6.35. A cell that is not
  a number of the column's kind (`abc`, `5 deg` in an `mm` column, a
  parameter's name: cells are constants) is refused with the reason. A
  `Text` column takes its cells as they are, numbers too (`8`). White
  space around a cell is dropped; an empty cell is empty (null). Rows of
  empty cells at the end of the file are left out; one in the middle stays.
- **Inferred columns.** A header without brackets is a `Text` column when
  any of its cells is not a number; else a column of the unit of its first
  cell with a unit, in the design's default units (`10 mm` makes an `mm`
  column, and a plain `12` in it is 12 mm), and a unitless one when no cell
  has a unit.
- **Names.** A column name the model cannot use gets a free one, as the
  parameters CSV renames: other characters as `_` (`Head diameter` as
  `Head_diameter`), `c_` before one that does not start with a letter
  (`2nd` as `c_2nd`), `column_<n>` for an empty one, and `_1`, `_2`, ...
  for a name already taken (a second `d` as `d_1`). Reserved words (`in`,
  `Max`) name columns as they are. A column without a name and without
  cells (a separator too many) is left out.
- **Sizes**: at most 10 000 rows and 100 columns, a text cell at most
  `MAX_TEXT_BYTES`; a larger file is refused.
- **Export** writes every unit in brackets (`[Text]` too) and numbers with
  decimal points, the shortest decimal that gives the value back (`5.5`,
  `1e-12`), so export and import give the same table.

An import goes through the same atomic check as a table edit: the
parameters that name the table, and their dependents, are evaluated again
with the new one in one step, and features recompute only when a value
changed or they read the table themselves. It is refused, and nothing
changes, while a cell of the file is refused, while a parameter would fail
with the new table (a key the table does not have, a column gone or of
another kind), and for a name no table can have (a parameter's, a reserved
one).

The preview and the import answer:

| Field | |
|---|---|
| `name` | the table's |
| `created` | the import makes the table (else it replaces the one of its name) |
| `unchanged` | the table is already as the file has it |
| `columns` | in the file's order: `name` (the file's), `renamed` (the table's, when the file's cannot be used; left out otherwise), `unit` (`mm`, `""`, `Text`), `inferred` (the header had no unit) |
| `rows` | the cells as the table keeps them: numbers in their column's unit, texts, null for an empty or refused cell |
| `refused` | cells: `line` (the header is line 1), `column` (the table's name; empty for a cell beyond the last column), `text`, `reason` |
| `changed` | parameters whose values change: `name`, `from`, `to` (`8.5 mm`, a text as it is) |
| `failing` | parameters that would fail: `name`, `error` |
| `summary` | `new table Screws: 5 columns, 3 rows, 1 renamed, 2 inferred, 1 cell refused, 2 parameters change, 1 parameter fails` (the nought counts after the rows left out); `Screws replaced: …`, `Screws unchanged: …` |
| `moves` | the import only: the configuration options it moved (`option`, `from`, `to`, `from_expression`, `to_expression`, `rule`, `text`), as `set_table`'s; the preview does not move anything and has no `moves` |

Tests: `tables_csv::tests` (names and units of the header, semicolons and
decimal commas, units in cells, inferred columns, refused cells, files
that are no table, export and import of every unit kind, free names),
`tables_csv_tests` (in the model: a round trip with every unit kind into
the same and another design, a `;`-separated file, units in cells,
inferred and renamed columns, refused cells refusing the import, a
changed cell changing its parameter in one undo step, a key in use that
disappears refusing the import with both failing parameters, a table
with a parameter's name), `api::tables_csv::tests` (the queries and the
command).

## Configurations: options, rows and rules

A configurable design stands for a family of products (the design note is
[docs/configurations.md](../../../../docs/configurations.md)). The user
picks a value for each **option** (Color, Length, Size), **rules** remove
the values and combinations that are not allowed, and named **rows** are
presets of option values. A configuration only ever sets parameters. The
model is `core/model-base/src/configurations.rs` (the table, the rules
and the cascade, without a kernel) and
`core/model/src/document/configurations.rs` (the commands); the api is
`core/model-api/src/configurations.rs`.

### The table

`configurations` in the design file (left out when empty) and in
`set_configurations`:

| Field | |
|---|---|
| `options` | names of user parameters, in choice order: the order in which the cascade repairs them and the choosers show them |
| `closed` | default false. An **open** table allows every combination the rules allow; a **closed** table allows only its rows' combinations |
| `open` | a closed table's open options ([Open options of a closed table](#open-options-of-a-closed-table)); default empty |
| `parameters` | other parameters the rows set (a closed table only) |
| `default` | a row's name; the first row when left out |
| `rows` | presets: `name` (unique; what `apply_configuration`, `library.config`, BUILD's `build.rows` and `derived_part.config` name), `values` ({parameter: expression}: the options' constants and a closed table's `parameters`), and optional `designation`, `part_number`, `supplier_url` |
| `rules` | see [Rules](#rules) |

- **The UI's words** (docs/ui-conventions.md "Configurations"): the JSON
  keeps its names, and the window, the Configuration bar and the user
  guide say **Possible values** for a domain, **Allowed values** for
  `allowed`, **By formula** for a driven option, **row** (configuration
  row) for a row and **Only these rows** for `closed`; a closed table's
  restriction is named `Only these rows` in `moves`, `refused` and
  `restricted_by`.
- **Options.** An option is a user parameter. Its expression is a
  constant (`'Black'`, `1200 mm`, `1`); choosing a value writes that
  constant. An option whose expression is a formula is **driven**: it is
  shown as driven (By formula), it is never moved, and a rule it breaks
  refuses the change that made it so.
- **Domain.** What an option can be before rules: a **list** (its
  parameter's `values` limit, [Allowed values](#allowed-values), or a
  table column, [Configurations and tables](#configurations-and-tables)),
  else a **range** (its `min`, `max` and `step`, [Parameter
  limits](#parameter-limits)), else **free**.
- **Rows.** In an open table a row sets options only; an option a row
  leaves out keeps its value. In a closed table each row gives every
  option a value (but its open options), and no two rows the same
  combination. A row's option values are constants.
- **The row of a combination.** The row whose option values the
  parameters have (all its values in a table without options) is the
  combination's row; it gives the designation, the part number and the
  supplier URL. Where no row sets an option (a board's rows C16 and C24
  beside its length, the option a part cut to length has or is read with),
  the row is the one chosen by its name, while the parameters have the
  values it sets, if any. Any other combination of an open
  table takes the library's designation pattern with the option values in
  braces (`ISO 4762 M{Size}x{Length}`: a text option's text, a number
  option's number in its unit without the unit, `16`), as BUILD writes `{L}`. A closed
  table refuses a combination that is no row, and a command that chooses
  its options (`configure`, `set_parameter` of an option, the cascade)
  also sets the row's other `parameters`, except those the command sets
  itself.
- **Problems** (`problems` of the queries; `set_configurations` and
  opening a file refuse the table with the first): an option or parameter
  that does not exist, is not a user parameter, or is listed twice; a
  parameter that is both; an option of an open table among `parameters`
  of rows (an open table's rows set options only); a row without a name,
  two rows with the same name, a value for a parameter not in the table, a
  row option value that is not a constant, a closed table's row without a
  value for an option (`A: no value for Size`), two rows of a closed table
  with the same combination (`B: another row has the same Size and
  Length`), a value its parameter refuses (unit, cycle, syntax, a strict
  limit: `A: d = 1 deg: …`), a default that is no row, the open options'
  problems ([Open options of a closed
  table](#open-options-of-a-closed-table)) and the rules' problems
  ([Rules](#rules)).
- **The old form.** A table with `selectors` opens as a closed table:
  each selector becomes a text parameter of its name (the next free name,
  `Size2`, when a parameter already has it, with a warning), each row's
  `select` becomes its values of those options (as texts: `"Size":
  "'M5'"`), and the new options take the values of the row the
  parameters have (else of the default row). Row names, the default,
  `parameters` and their values stay. A table without selectors whose
  rows are chosen by name (`parameters` and no `options`) is always read
  as closed. The file is written in the new form from then on;
  `set_configurations` reads the old form the same way (the new
  parameters and the table are one undo step).

### Open options of a closed table

`open` (a list of option names, default empty): the options of a
**closed** table that its rows do not restrict, such as a timber board's
or a steel tube's length L beside the rows of its sizes in the parts
library. Each is listed in `options` too; migrating an old table's
selectors puts them after the selectors' options.

- A row leaves an open option out (a value it gives is a starting value
  only); the rows' combinations, the closed table's restriction (`Only
  these rows`), a combination that is no row and the row of a combination
  count the other options only. An open option is chosen within its
  domain (its limits) and the rules, like an open table's.
- Problems: `open` in a table that is not closed (`option L is open, but
  only a table with Only these rows (closed) has open options`), a name
  that is no option (`the open option L is not an option of the table`)
  or listed twice.
- `library_show` gives `open`, and its `selectors` and `selector_values`
  (for the pickers that choose by rows) leave the open options out; the
  pickers offer them beside the rows (app/COMMANDS.md, "Options of
  library components"). The `configure` query with `component` gives
  `open`.

### Rules

`rules` of the table: each rule has `name` (unique), `enabled` (default
true), an optional `comment`, an optional `when` (a condition in the
expression language, true when left out), `then` and an optional `else`
(lists of actions).

```json
"rules": [
  {"name": "Black is short", "when": "Color == 'Black'",
   "then": [{"option": "Length", "max": "1000 mm"}]},
  {"name": "Power needs tables", "when": "Tables == 0",
   "then": [{"option": "Power", "values": ["0"]}]},
  {"name": "No red XL", "when": "and(Color == 'Red'; Size == 'XL')",
   "then": [{"forbid": "Red is not made in XL"}]},
  {"name": "Deep enough", "then": [{"require": "Depth >= Length / 4",
   "message": "the shelf is too shallow for its length"}]}
]
```

- **Conditions** (`when`, `require`) are expressions of the language of
  [Values](core.md#values) that give a number: zero is false, anything
  else true (`==`, `<>`, `<`, `and`, `or`, `not`, `if`, text comparison; a
  condition is read in parentheses, so a single `=` compares too: `Color
  = 'Black'`). They may use any parameter. A condition that does not
  evaluate is a problem of the table.
- **Actions**:
  - `{"option": "Length", "values": [...]}` allows only these values, and
    `{"option": "Color", "exclude": [...]}` not these (expressions in the
    option's unit; a text option's are texts);
  - `{"option": "Length", "min": "…", "max": "…", "step": "…"}` restricts
    a number option's range (any of the three; expressions in its unit;
    they may be given with `values` or `exclude` in one action);
  - `{"require": "<condition>", "message": "…"}` and `{"forbid":
    "<message>"}` reject the combination;
  - `{"warn": "<message>"}` allows it with a warning: `warnings` of
    `configure` (the command and the query) and of the `form` query
    (docs/configurations.md);
  - `{"in_table": "Made", "columns": {"Color": "Color"}}` requires
    the combination to be a row of a table: [Configurations and
    tables](#configurations-and-tables).
- **Rules only narrow.** An option's allowed values are its domain
  intersected with every active restriction (the actions of the `then` of
  each enabled rule whose `when` holds, and of the `else` of each whose
  `when` does not). Their order does not matter, and a rule never sets a
  computed parameter. When an intersection is empty, the problem names the
  rules (`Black is short and Long only leave Length no value`).
- **Rules do not take part in evaluation.** They check the evaluated
  parameters and change only the constants of options. They add no
  dependency edges, so they cannot form a cycle: two rules may point in
  opposite directions (Color restricts Length, and Length restricts
  Color).
- **Renames and deletes.** Renaming a parameter rewrites the rules'
  conditions and action expressions and `option` names; a parameter that
  a rule uses cannot be deleted (`parameter Wall is used by the rule
  Thick walls`), nor an option or a row's parameter (`configurations:
  option Color of the table does not exist`). The rules are checked
  first: an option that a rule uses is refused with the rule's name. The
  `parameters` query gives each parameter `option` (true for an option of
  the table) and `rules` (the names of the rules that use it).

**Rule problems:** a rule without a name, two rules of one name, an
action of no kind or of two (`values` with `require`), an option that is
not an option of the table, a range action on a text option, a step
that is not positive, an expression that does not parse or evaluate. An
empty intersection depends on the values: it is a broken rule (the
`configure` query's `problems`, a refusal), not a problem of the table.

**Where a rule problem is.** The `configurations` query's `rule_problems`
gives each rule problem as `index` (the rule's index in `rules`), `rule`
(its name), `place`, `level` and `message` (the words of `problems`).
`place` is `when`; an action of the then or else as `then.0` or `else.1`
(an action of two kinds or of none, an action that names no option, an
`in_table` problem); or the part of an action: `then.0.option` (no option
of the table), `then.0.values.2` and `then.0.exclude.0` (a listed value,
by its index), `then.0.min`, `then.0.max`, `then.0.step`,
`then.0.require`. It is null for the rule itself (no name, a name another
rule has). `level` is `error` for the problems above, and `warning` for a
value outside its option's domain, which is no problem of the table and
refuses nothing: a value of `values` or `exclude` that is no value of the
option (`the rule Colors: values: Green is not one of the values of
Color`), a `min` above all of its values or a `max` below all of them. The
rule editor marks the block at the place. With `rules`, the query checks
rules that are not set yet, as `set_configurations` would (the editor asks
it where a refused rule is wrong).

### The cascade

After every change of parameters (`set_parameter`, `apply_configuration`,
`configure`, the parameters CSV import, `set_configurations`, a table
edit, and so MCP and the CLI, which send those commands), the model goes
through the options in order:

1. An option keeps its value when it is allowed.
2. Otherwise it **moves**: a number with a range to the nearest allowed
   value by the step rule of [Parameter limits](#parameter-limits); a list
   to the nearest listed value (a number), else to the default row's value
   when it is allowed, else to the first allowed value; a single allowed
   value is chosen by itself.
3. An option the change itself set, an option before the first of those
   (only the later options move; all may when the change set no option),
   and a driven option, is never moved.

When every rule then holds, the change and the moves are **one undo
step**, and the answer lists the moves: `moves`, a list of `option`,
`from` and `to` (the values as text, `1500 mm`, `Black`),
`from_expression`, `to_expression` and `rule` (the rule that moved it),
and `text` (`Length 1500 mm → 1000 mm: Black is short`). When a rule that
held before the change is broken after it (a `require`, a `forbid`, a
restriction of an option the change set or of a driven one, a closed
table's combination that is no row), the change is **refused** with the
rule's name and message (`the rule Black is short: does not allow Length
= 1500 mm`, `the rule No red XL: Red is not made in XL`, `Only these
rows: Size M6 and Length 99 is no row`), and nothing changes. A rule
already broken before the change (a file opened so, a table just edited)
does not refuse it: the `configure` query reports it.

`set_parameter`, `apply_configuration` and `import_parameters_csv` add
`moves` to their answers (left out when empty for the first and the
last). Rust: `Document::configuration_moves()` gives the moves of the
last command.

### Commands and queries

| Command | Fields | Result |
|---|---|---|
| `set_configurations` | `configurations` (the table, new or old form; null or an empty table removes it) | `rows` (count), `options` (names, after any migration), `added` (parameters the migration made), `warnings`; refused with the first problem; undo step `Edit Configurations` |
| `apply_configuration` | `name` (a row) | `changed` (parameters whose values changed), `moves`; undo step `Apply M5x16` |
| `configure` | `values` ({option: value}, any of the options and published parameters; a value is a text option's text, a number in mm or rad, a constant expression, `true`/`false` for 1/0, or `null`: the parameter's formula back, [Typed parameters and parameter forms](#typed-parameters-and-parameter-forms)) | `changed`, `moves`, `row` (the combination's row or null), `refused` (null, or `{"rule", "message", "text"}` when the cascade cannot repair the change: then nothing changed), `warnings` (the `warn` actions that hold); undo step `Configure Color = Black` (`Configure Color = Black, Length = 800 mm` for more). Refused without values |

A **value** in `configure` and in the `configure` query is a text
option's text (`"Black"`), or for a number option a number in mm or rad
(as `set_parameter`'s `value`) or a constant expression (`"800 mm"`);
`configure` writes the constant (`'Black'`, `800 mm`). An expression with
parameter references, a driven option and a parameter that is no option
are refused. `null` is for the command only: the query refuses it.

| Query | Fields | Result |
|---|---|---|
| `configurations` | `rules` (optional: rules to check in place of the table's; the answer is the table's with them, and nothing changes) | `configurations` (the table or null), `selector_values` ({option: the rows' values as texts in natural order: `M2.5`, `M3`, `M10`}), `current` (the row the parameters have, or null), `problems`, `rule_problems` (each rule problem with its place, [Rules](#rules)) |
| `configure` | the design's own options: `values` (optional: values to try, as `configure`'s, without `null`); an inserted component's: `component` with optional `parameters` and `config`; a library's component before it is inserted: `library` with `values` ([Options of inserted components](#options-of-inserted-components)) | the design's: `options` (each option in order, after the cascade of `values`: `name`, `kind` (`number` or `text`), `unit`, `value` (mm or rad, or the text), `text`, `expression`, `driven`, `domain`, `allowed`, `restricted_by` (the rules that narrow it)), `row` (the combination's row, or null), `rows_by_options` (true when the options' values choose the row: a closed table whose rows each give its options, but for open ones, a combination of their own; the Configuration bar then shows the row instead of a chooser), `designation_values` ({option: text} as a designation pattern takes them), `moves`, `refused` (as `configure`'s), `problems`, `warnings`. Nothing changes |
| `check_rules` | `limit` (optional, default 100000) | the report below |

`domain` and `allowed` are `{"kind": "list", "values": [{"value",
"text", "expression"}, …]}`, `{"kind": "range", "min", "max", "step"}`
(mm or rad, or null, with `min_text`, `max_text`, `step_text`) or
`{"kind": "free"}`. For a list each value is tested through the cascade
from it: it is allowed when the cascade from it, given the options before
it, ends with no broken rule. A range is the intersection of the active
`min`, `max` and `step`. A closed table's allowed values are those of its
rows that match the options before. Every chooser uses this query (the
Configurations window, the active configuration bar, the part pickers,
MCP); the final check of a whole combination is always exact.

The `configure` query takes one of its three forms: `library` with
`component` or `parameters` is refused, `component` with `values` too
(its values to try are `parameters`), and `config` without `component`
(the design's own rows are applied with `apply_configuration`).

**Check Rules** (`check_rules`) goes through every combination of the
options' finite domains (lists, and ranges with a step, a minimum and a
maximum) up to `limit` combinations; above it, it samples `limit` of them
evenly and says so. The report: `combinations` (how many there are, or
null when a domain is not finite), `checked`, `sampled`, `never_allowed`
([{`option`, `text`}]: values the cascade never keeps), `never_applies`
(rules whose `when` never holds), `empty` ([{`option`, `rules`,
`values`}]: combinations of earlier options that leave an option no
value), `rows` ([{`row`, `rule`, `message`}]: rows that break a rule),
`unrepairable` ([{`values`, `rule`, `message`}], at most 20: combinations
the cascade cannot repair), `problems` and `lines` (the report in words).

Rust (for the application's and the inserted components' use):
`mitcad_model::configurations::{Configurations, ConfigurationRow,
ConfigurationRule, RuleAction, OptionValue, ConfigurationMove,
RuleViolation, Cascade, Domain, DomainValue, OptionReport, RulesReport,
cascade}`; `Document::{configurations, set_configurations,
apply_configuration, configure, configure_report, check_rules,
configuration_moves}`.

Tests: `core/model-tests/api/src/configurations_tests.rs` (`values` on
numbers and texts with save, load, undo, renames and the CSV; the
`configure` query on list, range and driven options; `configure`; open
and closed tables; an old table opened and written new; the design
note's rules and moves, opposite rules, an empty intersection, refusals
of `set_parameter`, driven options and the CSV, renames and deletes,
Check Rules), `expr::limits::tests` (snapping to the allowed values),
`library::tests` (the designation of a combination that is no row),
`core/model-tests/links/src/library_tests.rs` (old tables through
`set_configurations` and library parts).

### Configurations and tables

The design's tables ([Tables](#tables)) meet its configurations in three
places (the design note is
[docs/configurations.md](../../../../docs/configurations.md), "Tables and
configurations"). Otherwise they stay separate: a row sets a key, and
lookups (`XLOOKUP(Size; Screws.Size; Screws.dk)`) do the rest.

**Option values from a column.** A parameter's `values` limit
([Allowed values](#allowed-values)) can be a table column instead of a
list: `"values": "Screws.Size"` in `add_parameter`, `set_parameter`, the
`parameters` query and the design file (which also reads the list of that
one entry, `["Screws.Size"]`; a column is a whole list, never mixed with
listed values).

- The domain is the column's distinct non-empty cells, in the table's
  order (`values_value`, `values_text` and the `configure` query's
  `domain` list them). A text option takes a text column; a number option
  a number column of its dimension (an `in` column gives `0.25 in`, the
  cell kept exact) or a unitless one, whose numbers are in the option's
  unit (`16` in an option in mm is `16 mm`). Another kind is a problem
  (`Screws.Size is a text column, and option Length is a number`).
- **A table edit** (`set_table`, `import_table_csv`) that takes an
  option's value out of its column moves the option before the parameters
  are evaluated with the new table: to the nearest value for a number (the
  lower of two as near), else to the default row's value when the column
  still has it, else to the column's first value. The cascade then runs as
  after any change, and the command's answer lists every move in `moves`
  (`Size M7 → M6: its possible values Screws.Size`; Rust:
  `Document::configuration_moves`). A driven option is not moved: the
  edit is refused when its value would fail, as for any parameter. The
  edit and the moves are one undo step.
- A column as allowed values makes its parameter a user of the table
  (`used_by` of the `tables` query): a table or column rename rewrites
  the reference, and `delete_table` is refused while an option's values
  or a rule (`in_table`, a list of its column) uses it (`table Made is
  used by the rule Made sizes`).

**Combinations in a table.** The rule action `in_table` requires the
values of some options to be a row of a table:

```json
{"name": "Made sizes",
 "then": [{"in_table": "Made", "columns": {"Color": "Color", "Length": "Length"}}]}
```

- `columns` maps options (keys) to columns of the table (values); each
  option's column is of its kind, as above. An action with `in_table` has
  no other kind of action.
- For the choosers and the cascade, each mapped option is narrowed to its
  column's cells in the rows that match the mapped options before it in
  option order (the first is narrowed by none): with `Color = 'Black'`,
  `Length` may be only the lengths of the Black rows. A row with an empty
  cell in a mapped column takes part in nothing.
- The final check is exact: the combination of every mapped option must
  be a row. A change that leaves it none is refused with the rule's name
  (`the rule Made sizes: Color Black and Length 1200 mm is no row of
  Made`), as a `forbid` is.
- Renaming an option renames its key; renaming the table or a column
  rewrites the action. `rules` of the `parameters` query names the rule
  for each mapped option.

**Rows generated from a table.**

| Command | Fields | Result |
|---|---|---|
| `generate_configuration_rows` | `table`, `column`, `option` (a user parameter), `columns` (optional: other columns of the table as parameter columns, [Filling a closed table](#filling-a-closed-table)) | `rows` (the rows of the column's keys, in the table's order), `added`, `updated` (row names), `created` (the parameters the columns made), `moves`; one undo step `Generate Rows from Screws` (the parameters made, the rows and the table; undo takes the parameters made back too), nothing recomputed |

One row per distinct non-empty key of the column, named by the key (a
text's text, `M5`; a number in its column's unit without the unit, `16`),
whose `values` set the option to it (`'M5'`, `16 mm`). A row of the same
name is updated, not duplicated: it keeps its other values, designation,
part number and supplier URL, and is listed in `updated` only when its
value changed. The option becomes an option of the table when it is not
one; a closed table's parameter column chosen as the option moves to the
options with its rows' values. Refused when the option is not a user
parameter, when the column cannot give it values, when the column has
none, and with the table's first problem afterwards. With `columns`, the
rows set more parameters: [Filling a closed
table](#filling-a-closed-table).

Rust: `mitcad_model::configurations::{TableColumns, TableColumn, Cell,
InTable, GeneratedRows, ColumnMove, column_domain, column_reference,
values_column, tables_of, columns_of}` (`tables_of` reads the tables the
parameters evaluate with), `Configurations::{generate_rows,
in_table_allowed, in_table_violation, in_table_problems, column_moves,
table_users, rename_table, rename_table_column}`;
`Document::generate_configuration_rows`.

Tests: `core/model-base/src/configurations/from_tables.rs` (column
domains, `in_table`, generated rows, moves) and
`core/model-tests/api/src/configuration_tables_tests.rs` (the commands
with tables; `import_table_csv`'s moves).

### Filling a closed table

A closed table with parameter columns is the classic design table: a row
per size, a column per parameter the row sets. Its rows are filled whole
from a table of the design or from a CSV file
([docs/configurations.md](../../../../docs/configurations.md), "Filling a
closed table", decision 12). The logic is
`mitcad_model::configurations::{RowSource, RowFields, NewParameter}` and
`Configurations::fill_rows` (`core/model-base/src/configurations/fill.rs`);
the CSV is `document/configuration_rows_csv.rs` and
`api/configuration_rows_csv.rs`.

**Generated rows with columns.** `generate_configuration_rows` takes
`columns`, other columns of the table:

```json
{"cmd": "generate_configuration_rows", "table": "Screws", "column": "Size",
 "option": "Size", "columns": ["d", "k"]}
```

- Each column sets the parameter of its name in every row, from the first
  row of the table with the row's key (a column of the option's kind and
  dimension, or a unitless one read in the parameter's unit, as for the
  key). A parameter that is an option of the table takes it as the
  option's value; any other becomes a parameter column of the table
  (`parameters`), and the table becomes closed. An empty cell takes the
  row's value of that parameter out.
- A parameter the design lacks is made with the column's unit (`Text` for
  a text column, none for a unitless one), its expression the value of the
  row the options choose at the time, else of the first row; `created` lists them.
  A column whose name no parameter can have (`in`, `m`) is refused.
- A row of the same name is updated (listed in `updated` when a value
  changed), the others added. In a closed table, a row without a value of
  an option takes the option's current value (its constant expression).

**The rows as CSV.**

| Query | Fields | Result |
|---|---|---|
| `configuration_rows_csv` | none | `csv`: the rows as CSV, `rows`: their number |
| `configuration_rows_csv_preview` | `csv` | what `import_configuration_rows_csv` would do (the answer below); nothing changes |

| Command | Fields | Result |
|---|---|---|
| `import_configuration_rows_csv` | `csv` | what it did, as the preview, and `moves` (the cascade's, as `generate_configuration_rows`'s; empty when nothing changed); one undo step `Import Configuration Rows`, none when the table is already as the file has it; nothing recomputed |

```json
{"query": "configuration_rows_csv"}
{"query": "configuration_rows_csv_preview", "csv": "size,d [mm],k [mm]\r\nM3,3,1.86\r\n"}
{"cmd": "import_configuration_rows_csv", "csv": "size,d [mm],k [mm]\r\nM3,3,1.86\r\n"}
```

The file is read as a table CSV is ([Tables as CSV](#tables-as-csv): UTF-8,
RFC 4180 quoting, semicolons, units in the header's brackets, decimal
commas, inferred columns, free names, at most 10 000 rows and 100
columns).

- `Name`, `Designation`, `Part Number` and `Supplier URL` (in any case,
  with or without spaces, `_` or `-`) fill the rows' fields; an empty cell
  clears a field. A row without a name is named by its key. A field
  twice is refused.
- The first other column is the **key option** (made with its column's
  unit when the design lacks it); every other column sets the parameter of
  its name (its free name when the file's cannot be used), as the columns
  of a generated row do, one row per line. A row twice in the file is
  refused (`the row M4 is in the file twice`); a file without a column of
  values too.
- A cell of a number column that is a formula (`d * 0.6`; the tables CSV
  reader refuses it as a cell) is kept as the row's expression of a
  parameter column. Any other refused cell refuses the import.
- Rows of the same name are updated, others added, and the table's rows
  the file does not have are kept (`kept`). The import is refused, and
  nothing changes, with the table's first problem afterwards (`problem`).
- **Export** writes the options' and the parameter columns' values in
  their parameters' units (a text without quotes, a formula as its text),
  then `Name`, then `Designation`, `Part Number` and `Supplier URL` when a
  row has one: `size [Text],d [mm],k [mm],Name [Text]`. Export and import
  give the same rows.

The preview and the import answer:

| Field | |
|---|---|
| `key` | the key option |
| `columns` | in the file's order: `name` (the file's), `renamed` (the parameter's, when the file's cannot be used), `unit`, `inferred`, `role` (`key`, `option`, `parameter`, `name`, `designation`, `part_number`, `supplier_url`) |
| `rows` | the cells as the file has them (numbers in their column's unit, texts, a formula as its text, null for an empty or refused cell) |
| `refused` | cells, as a table CSV's: `line`, `column`, `text`, `reason` |
| `added`, `updated`, `kept` | row names |
| `created` | the parameters the import makes |
| `closed` | the table is closed after the import |
| `unchanged` | the table is already as the file has it |
| `problem` | the table's first problem afterwards, which refuses the import (left out when none) |
| `summary` | `3 rows from the file: added M3, M4, M5; updated M2; made the parameters size, d; kept Old; 1 cell refused` (`all up to date` when nothing changes) |

**Add Option on a closed table with rows** is `set_configurations` with
the option in `options` and every row's value of it (the application gives
each row the parameter's current value, a parameter column keeps its
rows' values): a closed table refuses an option that a row has no value of
(`M3: no value for Color`).

Tests: `core/model-base/src/configurations/fill.rs` (generated rows with
columns, a parameter column as the option, a new option's current value
in a closed table, a file's names, fields and formulas, refusals),
`core/model-tests/api/src/closed_table_fill_tests.rs` (the commands: rows
generated with columns and undone, the rows CSV's round trip, preview,
update and refusals, an option added to a closed table with rows),
`app/tests/configurations_data.cpp` (Add Option's candidates and rows'
values, a pasted block), `tools/ui-configuration-rows-test.sh`.

## Options of inserted components

A library part, a linked design and a BUILD part have options of their
own ([docs/configurations.md](../../../../docs/configurations.md),
"Inserted components", decisions 8 and 11): `parameters`, values of the
source's options (and other user parameters), each an expression of
**this** design's parameters. The model is
`core/model/src/part_options.rs` (the source's rules, the combination,
the choosers' JSON) and `core/model/src/document/component_options.rs`
(the commands).

```json
{"cmd": "insert_component",
 "library": {"id": "shelves", "url": "...", "rev": "v1.0.0", "component": "shelf-board", "config": "Standard"},
 "parameters": {"Length": "Shelf_W - 2 * Wall", "Color": "Color"}}
```

| Command | Fields | Result |
|---|---|---|
| `set_component_parameters` | `component` (an inserted component with options), or `occurrence` (uid, name or path; `component` may then be left out, and an occurrence of another component than the one given is refused, with nothing changed); `parameters` ({option: expression or number, or `true`/`false` for 1/0; null removes the component's own value, so that the row's holds, and is no error when there is none}); `config` (another row to start from; not for a BUILD part, whose row is `build_edit`'s); `modeled_threads` (a library component's threads modeled or not, [Modeled Threads](linked-designs.md#modeled-threads-of-a-library-component); left out: as they are) | `component`, `name`, `part`, `moves`, `refused` and the component's options as `library_parts` gives them; with its threads modeled `cosmetic_threads` and `cosmetic_threads_message`; with `occurrence` also `occurrence`, `reused`, `removed`. Undo step `Change Options of Shelf board` |
| `set_occurrence_parameters` | `occurrence`, `parameters` (only the source's `per_occurrence` user parameters; null: the row's value) | as `set_component_parameters` with `occurrence`: the occurrence moves to the variant of those values |

| Query | Fields | Result |
|---|---|---|
| `library_source` | `source` (`S1`, a derived part's `source`) | `source`, `name`, `library` (its id), `version` (`v1.0.0 (3f9a2c1)`), `sha256` and `text`: the source's design file as the design keeps it, at the version its parts are pinned to (null while it is a reference into the project's store not read yet); an unknown source is refused. Class `model` |

- **How it is made.** A component inserted with `parameters` (with
  `library` or with `path`, linked; a copy has the design's own
  parameters and is refused) is made by a `derived_part` feature, the
  feature BUILD's parts have: the design keeps the source's design in
  `library_sources` (a linked file's as a source with an empty `library`
  and its `path`), and the part evaluates it in the row `config` (else the
  default row) with the `parameters` at recompute. A change of a parameter
  the values use recomputes that part only; the design needs no library to
  open. The component is linked (read only, `link.feature` is the derived
  part) and has the source's mount frames as joint origins on the part's
  frames (`F7:mount(name)`), so that they follow its options;
  `insert_component` with `parameters: {}` gives a component that can take
  options later. `derived_part.parameters` is the same field: a value may
  be a number (mm or rad), a text (a text option's, `'Black'`) or any
  expression, in the source's parameter's unit.
- **Options belong to the component.** All of its occurrences share them;
  a second configuration is a second component (both use one source).
  `set_component_parameters` with `occurrence` moves that occurrence to
  the component of the new values (one the design has, else a new one),
  and a component left without occurrences goes; without it, the
  component's variants change too. A component made this way for one
  occurrence of a linked design, and those inside it, have their origins
  hidden or shown (`set_folder_visible` with `origins`) as those they came
  from; one the design has keeps its own setting. The stored properties of
  the component it came from are given to a component made this way, not to
  one the design has. A source that keeps values per
  occurrence (`per_occurrence` user parameters) takes them with
  `set_occurrence_parameters`.
- **Names.** A name the model gave follows the values (`Cable box 60
  (A)` with Width 80: `Cable box 80 (A)`); a name typed stays. A
  component whose name was its designation, or that with a free name's
  number (`ISO 4017 M10x20 (1)`), is renamed with it, to a free name: from
  the first change of a library part placed unchanged on, and also when a
  parameter of this design that a value uses changes. The library record
  and the name of a library part's only body follow with it, in the edit's
  undo step; while the source's rules refuse the values, all three stay as
  they were. In a
  design not saved yet a linked file is read from the folder its insert's
  `base` gave.
- **The source's rules hold.** A **bound** value (its expression names
  this design's parameters, or it is one) is never moved; a **constant**
  is. The cascade runs when the options are set (insert,
  `set_component_parameters`, `update_library_parts`, `update_links`):
  the constants it moves are written into the part and listed in `moves`
  (`option`, `from`, `to`, `from_expression`, `to_expression`, `rule`,
  `text`: `Length 1500 mm → 1000 mm: Black is short`). When a bound value
  breaks a rule, the part fails with the rule (`the rule Black is short:
  …`): the component has the error status of a failed feature, the answers
  give it as `refused` (`rule`, `message`, `text`), and the design's own
  change (`set_parameter` of the bound parameter) goes through. A constant
  that a later change of a bound value does not allow is moved in the
  evaluation, with a warning on the part.
- **The rows of a closed table** (**Only these rows**; not its open
  options). An option in `parameters` chooses the row as the row's name in
  `config` does: the row sets its other parameters too (a pin's Size
  brings its diameter and length), at the insert, at a later change and
  when a bound value changes. Without `config` the values may name only
  some of the options: when one row alone has them, it gives the others
  (listed in `moves`).
  - Refused in words, with nothing changed: values that no row has
    together (`Pin: no row of its table has Size M9 (its rows have M6, M8,
    M10)`, `… has Length 40 mm with Size M6 (its rows have 20 mm there)`),
    and a value of a parameter that the row sets otherwise, given with the
    option (`D 7 mm does not go with Size M8: that row has D 8 mm`). The
    `configure` and `form` queries refuse neither: they answer the values
    moved to a row, with the `moves`.
  - A change to another row, by its option or its `config`, lets go of the
    component's own constants that go with a row: the parameters the row
    sets, and with `config` also the options. A value given in the same
    command, one bound to this design's parameters, an open option and the
    cut length stay. A `config` that an option bound to this design's
    parameters does not allow is refused (`Size follows a parameter of this
    design, so the row M6 cannot be chosen: …`).
  - A parameter that the row sets may still be given a value of its own in
    a command without an option of the rows.
- **Parts list and designation.** A library part's record (`library`:
  `config`, `designation`, `part_number`, `supplier_url`,
  `supplier_parts`) follows its
  combination: the row whose option values it has (the row it starts from
  first) gives its own designation, part number, page and suppliers'
  articles, as when the row is chosen by its name; any other combination
  has no articles and takes the library's pattern with the option values in
  braces (`Board {Color} {Length}` → `Board Black 800`), else the name and
  standard followed by the option values. `{standard}` is the row's own
  standard, whichever way the row was chosen (the source keeps the rows'
  standards and articles, [Sources](build.md#sources)); a row with several is named by
  the one the component was inserted with, else its first. A BUILD part's designation is
  BUILD's, with its options and `{L}`.
- **A changed dimension of the row.** A parameter beside the options that the
  row sets (a screw's head height `k`), given another value than the row's,
  makes the component a changed part (compared as values: `3.5 mm` and
  `0.35 cm` are the same). `parts_list`, a drawing's parts list and the order
  data then name it `modified from ISO 4017 M5x20` and give no `part_number`,
  `supplier_url` or `supplier_parts` of the row; a `Part number` of the
  component's own stays. The row has `modified`: `from` (the row's part's
  designation) and `values` ({parameter: its value now, in mm or rad, or a
  text; null when a copy's parameter is gone}); it is left out of other rows.
  Only components changed alike are equal, in the lists, with
  `group_identical` and in `equal_parts`. The options, open ones too, the cut
  length, Modeled Threads and a parameter that the row leaves free change
  nothing here. A bound value counts while it differs, and the part is the
  row's again once all its values are. The component's name and its
  `library` record (`library_parts`) stay the row's. A copy has its own
  parameters: it keeps which of them its row set, with their values (the
  file's `library_row_dimensions`), so it is compared without the library;
  one saved without them is not compared. BUILD's parts are not marked.
  Code: `core/model/src/document/modified_parts.rs`; tests:
  `core/model-tests/links/src/modified_library_parts_8163_tests.rs`.
- **A design with components.** A design with components inserted linked
  with `parameters` or `config` keeps its components, joints and motion
  links and is read in its options; `set_component_parameters` configures
  the kept source again and updates the tree in place ([A design linked
  with its components](linked-designs.md#a-design-linked-with-its-components),
  "Options"). A design without components is a derived part as above.

**What options add to other commands and queries.** These are described
in their own entries; with options they take or give (`insert_component`'s `parameters`, `config`, `moves`, `refused` and `reused`: [Component commands and queries](assemblies.md#component-commands-and-queries)):

| Elsewhere | With options |
|---|---|
| `update_library_parts` | a part with options: its `rev` and `config` as for other parts, which can be in the same command; `changes` |
| `build_place` | `part.parameters` ({option: expression}) beside `part.config`; the command's own `parameters` win for a name in both, and the cut length is `length`'s ([BUILD's commands](build.md#commands)) |
| `form` | with `component` (or `occurrence`): the source's form in the component's values, a bound field `driven` with `bound` and `parameter`; `parameters`, `config`, `row`, `designation`, `error`, `variants`. With `library` and `values` (as `insert_component`'s `parameters`): the form before it is inserted, with `moves`, `refused`, `library`, `rev`, `component`; nothing changes |
| `components` | `has_options` ([Which components have options](#which-components-have-options)); a component whose source keeps values per occurrence: `per_occurrence` ({parameter: text}); one with variants: `variants` (`name`, the Browser entry's; `components`, the family in the design's order) |
| `library_parts`, `parts_list` | a component with options has `options`: `part`, `source`, `config`, `parameters` (its values as written: the part's own expression, or the name of the design's parameter), `row`, `designation`, `error` (the rule a bound value breaks, or why the source cannot be made; null) and `options` (as the `configure` query's). `parts_list` counts components with options in one row by source, values (per-occurrence ones left out) and designation |

**The `configure` query of a component.** With `component` (an inserted
component, a BUILD part or a design linked with its components and
options) and optional `parameters` (values to try, by option, as
`set_component_parameters` takes them) and `config` (a row to try instead
of its own; an unknown row is refused with the rows), the `configure`
query answers as for the design ([Commands and
queries](#commands-and-queries): `options`, `row`, `rows_by_options`,
`designation_values`, `moves`, `refused`, `problems`, `warnings`) for that
component's source with its values, and `designation`, `parameters` (its
values as written) and `error` (as `library_parts` gives them); its bound
options are `driven` and have `bound` true and `parameter` (the
expression). The tried constants may move; nothing changes. For the edit
panel it also gives the rows a derived part may take: `rows` (the
source's configuration rows' names, in the table's order; empty for a
source without rows), `config` (the part's own row, null when it takes
the source's default), `default_row` (that default, null without rows),
`closed` (whether the source's table is closed, so that the panel offers
an open table's options beside its rows, a part cut to length's L beside
its stock rows, and a closed table's by its rows only) and `open` (a
closed table's open options, which the panel offers beside the rows).
With `rows_by_options` true Edit Options offers no row chooser beside the
options. A BUILD part changes its row with `build_edit`'s `config`,
another component with `set_component_parameters`' `config`.

With `library` (as `insert_component`'s) and `values` (to try), the
`configure` query answers as `library_configure` does, read from the
library on this computer; nothing changes.

**A library source's design.** `library_source` gives the design a
derived part is made from; the application's Open Source Design writes
the `text` to a file of its cache and opens that read-only.

**Library commands** (`core/vcs/src/library/api.rs`, [Library
commands](linked-designs.md#library-commands)):

| Command | Fields | Result |
|---|---|---|
| `library_show`, `library_build_candidates` | | a component whose design has options also has `options` (as the `configure` query's, in its default row): a chooser per option for the pickers |
| `library_configure` | `url` or `id`, `rev` (default the newest version), `component`, `config` (default the default row), `values` ({option: a text option's text, a number in mm or rad, or a constant expression}) | the `configure` answer on the component's design with the values tried, and `designation`, `component`, `library`, `rev`: what Insert from Library and the BUILD pickers show before inserting. A value tried is not moved; one that breaks a rule is `refused`, and the later options move |

Rust: `mitcad_model::part_options::{PartValue, OptionMove, BrokenRule,
ConfiguredSource, Naming, Combination, configure, configure_state,
combination, options_json, configure_json, command_value, is_bound,
part_values, check_given, check_row, released, length_parameter}`; `Document::{set_component_parameters, component_options,
component_configure_json, component_configure_json_in}` with
`OptionsChange`, `OptionsChanged` and `ComponentOptions`;
`InsertOptions::{parameters, config}`; a closed table's row by its
options is `Configurations::{take_row_columns, take_only_row, no_row_text,
column_conflict}`
(`core/model-base/src/configurations/rules/closed_rows.rs`).

Tests: `core/model-tests/links/src/component_options_tests.rs` (library
parts bound and constant, the cascade's moves, a bound value that breaks
a rule, two components of one source, the parts list's designation, the
`configure` query, a linked design with options),
`core/model-tests/links/src/insert_row_options_6281_tests.rs` (a closed
table's row by its name and by its option: the same box, volume and
designation, inserted and changed; the refusals; a bound option),
`core/model-tests/build-frames/src/options_tests.rs` (a BUILD part's cut
length through `parameters`) and
`core/model-tests/build-frames/src/row_options_6281_tests.rs` (the same
for `build_place`, `build_edit` and a member by two points).

### Which components have options

The `components` query gives `"has_options": true` on a component with
options to change: a library part or a linked design inserted with
options (a derived part made with `parameters`, a BUILD part, or a
design linked with its components and options) whose source design has a
published parameter (a field of its `form`) or a configuration option.
Left out on any other component: one inserted without options, a linked
design whose source has neither, a component of the design's own and the
design itself. These are the components whose `form` query (with
`component`) has fields or whose `configure` query (with `component`)
lists options; the app shows the Browser's gear on their rows only
(docs/ui-conventions.md, "A configurable component's gear"). The source
is read as the design keeps it and nothing is configured: a component
whose values its source cannot be made in still has its options, and its
card says what is wrong.

A library part whose design has options, linked without `parameters`
(placed in its row unchanged: Place Component's card left as it opened),
is linked as its bodies in its row as before (its name, designation and
body names, its version and row with `update_library_parts`), and its
library record says it has options (`"options": true`). It has them all
the same: `"has_options": true`, and the `configure` and `form` queries
with `component` answer its library design's options in its row, with no
values of its own (`parameters` empty). `set_component_parameters` on it
replaces it, in every place (or in the one `occurrence`), by the same
library part inserted with the values and the row given, as
`replace_component` does (its occurrences, the joints on them and its
origins, hidden or shown, stay), in one undo step `Change Options of …`; from
then on it is a component with options. Its stored properties (a typed
`Part number`, `Supplier`, `BOM Structure`) stay too, which
`replace_component` itself does not keep, and so do those of the
components inside it. In every place (its only
`occurrence` is that too) its name follows as **Names** above says:
`ISO 4017 M6x20` with Size M10 is `ISO 4017 M10x20`, a name typed stays.
What is on its faces stays on them in the new size, and what is on one the
new options leave out is marked and named in `link_messages`
([Linked faces followed on a
reread](linked-designs.md#linked-faces-followed-on-a-reread),
"Components with options").
`replace_component` itself keeps the old name, or takes the one it is given.
A copy (`"link": false`) has the design's own parameters and no options.

Code: `Document::component_has_options`, `design_has_options` and
`Document::linked_library_options` in
`core/model/src/document/component_options.rs`, the record in
`Document::insert_library_reusing` and `update_library_parts`
(`library_parts.rs`). Tests: `core/model-tests/links`
(`component_options_tests.rs`,
`a_library_part_inserted_unchanged_keeps_its_options_5555`: the board
inserted without `parameters`, its `configure` answer, a change of its
length, and a copy; `library_names_7601_tests.rs`: a screw's name, record,
body and parts list after each change of its size, by `parameters`, by
`config` and by a parameter of the design).

## Properties

Typed property sets (`core/model-base/src/properties.rs` the types,
values and the store, `document/properties.rs` the commands, what the
document works out and the answers, `api/properties.rs` the JSON). A
property is a key in a named set with a typed value and its source:
`Identity / Mark = W-12`, `Pset_WallCommon / FireRating = EI60`, as IFC
groups them, so that an export can map them directly. Properties are on
three levels:

- a **component** (`C2`, `C0` the root): the definition's, shared by its
  occurrences;
- an **occurrence** (`O3`): its own values; it shows its component's as
  inherited, and its own value of a set and key overrides the
  component's for it only;
- a **body** (`F7.b0`).

An owner is given by its id or by its name (a component's, an
occurrence's `Wall:2` or path from the root `O1/O4`, a body's at the
marker). Set names and keys compare without regard to case; a key has no
`/` (it separates a set from a key in searches; an import writes one as
`∕`).

**Types.** The standard types are `text`, `integer`, `number` (a plain
number, optionally with a `unit` label of its own that is shown and not
converted, `W/(m²·K)`), `length` (kept in mm), `area` (mm²), `volume`
(mm³), `mass` (kg), `angle` (radians), `boolean` (yes/no; `yes/no` and
`bool` name it too) and `date` (`YYYY-MM-DD`). An **own type** is defined
in the design: a `name` (not a standard type's), a `base` standard type,
optional allowed `values` (a property of the type is then edited as a
choice and refuses any other value), an optional `unit` (a quantity's
shown unit, `m`, `deg`, `g`; a number's label) and `default`, and a
`description`.

**Values in commands.** A JSON number of a quantity is canonical (mm,
mm², mm³, kg, radians); text is read in the type's unit, else the
design's (`set_units`: a bare `1.2` in a metre design is 1.2 m), unless
it names its own (`1.2 m`, `2 m^2`, `500 g`, `30 deg`; a decimal comma
works). `yes`/`no`, `true`/`false`, `1`/`0` for yes/no; integers and
numbers as text too. A value of another dimension or kind is refused.

**Sources.** Every value records where it came from: `user`, `rvt`,
`ifc`, `ipt`, `f3d` (the imports), `3mf` (a slicer's print settings,
[Print profiles](printing.md#print-profiles)), `library` (a library or
BUILD part's data), `pcb` (a linked board's file), `linked` (a linked
design's, [Linked designs' properties](#linked-designs-properties)) or
`computed`. A user's value set over an imported one keeps its source and
the value the source gave (`imported` in the file), so the property shows
that it differs (`edited`, `source_value`); a value set back to the
source's is not edited.

**Worked out, never stored.** `computed` values (the set `Computed`) and
`library` values (the set `Library`) are worked out when asked for and
never written to the design file, so a recompute leaves the file as it
was:

| Level | Computed (only with `computed`) | Library |
|---|---|---|
| body | `Volume`, `Area`, `Mass` (its material's density), `Material`, `Thickness` (a sheet metal body's at the marker: its Sheet Rules' thickness), `File name` (its component's, [A design's file name as a value](#a-designs-file-name-as-a-value)) | |
| component | `Volume`, `Area`, `Mass` (its own bodies and those of every occurrence below it, each placement counted, [An assembly's Volume, Area and Mass](construction-measure.md#volume-area-and-mass-of-a-component)), `Length` (a BUILD member's), `Kind` ([Bill of Materials kinds](drawing-annotations.md#bills-of-materials)), `Thickness` (its own sheet metal bodies' when they all have the same; none when they differ or it has none), `File name` (the root's the design file's, a linked component's its linked file's, none for a component kept in the design; [A design's file name as a value](#a-designs-file-name-as-a-value)) | `Designation`, `Supplier`, `Part number`, `Library`, `Version`; a BUILD part's `Material`, `Grade`, `Finish` |
| occurrence | its component's, inherited | its component's, inherited |

A stored value of the same set and key as a library value overrides it
(and shows the library's as its source value); the `Computed` set cannot
hold stored values. A component's `Bill of Materials / BOM Structure` is
worked out and overridden likewise ([BOM Structure and the Bill of
Materials' views](drawing-annotations.md#bills-of-materials)).

A component's `Bill of Materials / Manufacturing Method` says how it is
made: `Automatic` (the default, never stored), `Sheet Metal`, `Milling`,
`Turning`, `3D Printing`, `Injection Molding`, `Cut to Length` or `Other`;
another value is refused with the choices. Only a component has it, not an
occurrence of its own; it goes with the component into copies, linked
designs and other designs. `Automatic` is shown with what the design
knows, `Milling (automatic)`: `Sheet Metal` for a sheet part; else `Cut to
Length` for a Build profile; else, when just one of these holds, `Milling`
or `Turning` (a body of it in a CNC setup, by the setup's kind), `3D
Printing` (a print bed face, a print plate or a printer or process of its
own) or `Injection Molding` (a Plastic Rule or a plastic part feature in
it); else empty. A component whose BOM Structure is `Purchased` or
`Reference` has no method: the property is not listed, and setting it is
refused. The [Manufacturing
check](construction-measure.md#manufacturing-check) goes by it
(`core/model/src/document/manufacturing_method.rs`).

`Thickness` (`length`, read-only, never stored) is a key the
`parts_list` query and a drawing's parts list take as a column, a title
block field's `{Thickness}`, a search's `Thickness > 1 mm`, and a value a
property refers to. The Sheet Rules' thickness stays a parameter slot: a
property that shows it refers to the parameter typed there
(`{param:Name}`); properties never drive the model.

| Command | Fields | Result |
|---|---|---|
| `set_property` | `owner`, `set`, `key`, `value` (optional with a type that has a default, for an existing property, or with `decimals` alone), `type` (a standard or own type; the property's, else what the value is: text, integer, number, yes/no), `unit` (a quantity's: the unit a number or bare text is in; a number's label), `source` (default `user`; never `computed`), `decimals` (0 to 6, its own decimals; `null` takes them away; [Property value formats](#property-value-formats)), and for the `profile` of `Print Printer` or `Print Process` `library` (`base`, `user`, `project`) and `project` ([Print profiles](printing.md#print-profiles)) | `owner`, `set`, `key`, `type`, `value` (as stored), `edited`, `decimals` when the property has them; a value that refers to other values ([Values that refer to other values](#values-that-refer-to-other-values)) also `text` (filled in) and, where it names something that is not there, `missing` and `warning`; `warnings` where bodies then print 100 % infill in a pattern that does not work at it ([100 % infill](printing.md#100--infill-and-its-patterns)). One undo step `Set <key>` (`Decimals of <key>` for decimals alone), nothing recomputed |
| `remove_property` | `owner`, `set`, `key` | `{}`; an occurrence's component value shows again. Refused when there is none |
| `define_property_type` | `name`, `base`, `values`, `unit`, `default`, `description` | `name`. Refused for a standard type's name, a name taken, a unit of another dimension, values not of the base, a default not among the values |
| `edit_property_type` | `name`, and what changes: `new_name` (its properties follow), `base` (only while no property uses it), `values` (each property's value must stay allowed), `unit` and `default` (`null` removes them), `description` | `name` |
| `remove_property_type` | `name` | `converted`: how many properties keep their values under its base type |

- `set_property`: an empty or blank text for a component's (not the
  root's) `Part number` or `Description` removes the stored property
  instead (its standing row shows again; no undo step when none is
  stored). A value that would refer back to itself is refused ([Values
  that refer to other values](#values-that-refer-to-other-values)). A
  value set over a `linked` one is the user's
  ([Linked designs' properties](#linked-designs-properties)). The
  `Print` sets take MitCad's print keys ([Print
  profiles](printing.md#print-profiles)).

| Query | Fields | Result |
|---|---|---|
| `property_sets` | `body`, `occurrence`, `component` (at least one; the component follows from the occurrence or the body), `computed` (also the computed values) | `levels`, the given ones most specific first: `level` (`body`, `occurrence`, `component`), `owner`, `name`, an occurrence's `component`, `sets`: `name`, `properties`: `set`, `key`, `type`, `base`, `value` (as stored), `text` (in the shown unit, `1.2 m`, written as [Property value formats](#property-value-formats) say; a value that refers to other values filled in, with `written`, the value as stored, and `missing` and `warning` where it names something that is not there), `edit_text` (where `text` is rounded or grouped), `unit`, `source`, `read_only` (computed), `inherited`, `overrides`, `edited`, `source_value` (the source's value as text, where it differs), `choices` (an own type's values as text), `standing` (true on a component's empty `Identity/Part number` and `Identity/Description` rows: listed while the component stores no property of that key in any set, never stored, not on the root, an occurrence or a body) |
| `property_types` | | `standard` (the standard types' names), `types`: `name`, `base`, `values` (`value`, `text`), `unit`, `default`, `description`, `uses` |
| `property_search` | `text`: `Key` or `Set/Key`, with a comparison `=`, `!=`, `<`, `<=`, `>`, `>=` (numbers and dates in order, quantities in units: `Mass > 10 kg`) or `~` (contains), or without one (the key is there) | `matches`: every component, occurrence (with its inherited values) and body at the marker with a matching property, in that order: `level`, `owner`, `name`, `component`, `set`, `key`, `text`, `inherited`. Computed values only when the search names one; a value that refers to other values is compared as it is filled in |

The `properties` query of this API is a different one: the bodies'
physical properties ([Analysis
queries](construction-measure.md#physical-properties)).

The design file keeps the own types as `property_types` and the stored
properties as `properties`, one entry per owner (`owner`, `sets`: `name`,
`properties`: `key`, `type`, `value`, `source` unless `user`, `imported`,
`unit`, `decimals`), only for owners the design has (a deleted
component's are left out). Copies of components, and a design placed as a
component, bring their components', occurrences' and bodies' properties
(another design's root's become the new component's) with the own types
they use. A component that `paste_new` copies as its bodies keeps them
too, each body's on the body that stands for it, and its values refer to
the same parameters.

Code: `core/model/src/document/properties.rs` (`Thickness`, the
filled-in values in `property_json`, the searches and the lists).
Tests: `core/model-tests/appearance/src/properties_tests.rs`,
`core/model-tests/assembly/src/pasted_properties_6739_tests.rs`,
`core/model-tests/sheet/src/sheet_thickness_4504_tests.rs`,
`tools/ui-property-sets-test.sh`.

### Values that refer to other values

A `text` value may name, in braces as a title block field does, a
parameter (`{param:Length}`, a user or a model parameter) or another
property of the same owner (`{Key}`, a key in any set, the first stored
one; `{Set/Key}`), the computed ones included (`{Mass}`, `{Volume}`,
`{Area}`, `{Length}`, `{Thickness}`, `{File name}`; a body's `{Material}`, a
component's `{Kind}`; a component's `{Mass}`, `{Volume}` and `{Area}` the totals with
its sub-components'). An occurrence's reference reads its own values,
then its component's; its computed ones are its component's. Only a
`text` value refers: a value of another type is read as that type.

- **Stored as written** (`set_property`'s `value`), filled in wherever it
  is read: the `property_sets` answer's `text` (its `written` the value as
  stored), `property_search` (compared as filled in), the `parts_list`
  query's property columns (and so the Build tab's Bill of Materials with
  its CSV and PDF), a drawing's parts list columns and its `part_number`
  and `description` cells, title block fields (`{Weight}`), and a parts
  list row's `part_number` when the Part number refers.
- **The numbers.** A filled-in mass, area or volume, of a property or a
  computed value, takes the design's decimals of physical quantities
  (`set_physical_decimals`) as `format_value_with_decimals` gives it; an
  area or volume parameter too; another parameter as a title block shows
  it (an angle with `°`); a number with a drawing's decimal separator
  where the drawing has one, and a parameter's number grouped by three
  while the design's Thousands separator is on ([Property
  value formats](#property-value-formats)).
- **A number written as one parameter**. A value of a
  number or quantity type (`number`, `length`, `area`, `volume`,
  `angle`, and own types based on them) may be exactly one parameter
  reference, `{param:Name}` and nothing else: stored as written (the
  file's value is the text; `PropertyValue::conform_stored`), it reads
  as the parameter's value would as a number typed in: with the
  property's own decimals (else the design's for an area or volume), in
  its type's unit, grouped while the Thousands separator is on
  (`{param:total_length1}` of 12345.6789 mm in a `length` with 3
  decimals: `12,345.679 mm`), wherever the property is shown, through
  `{Key}` on a drawing too; `property_search` compares the parameter's
  value. The parameter's unit must fit the type: a length for a
  `length`, an area for an `area`, a volume for a `volume`, an angle
  for an `angle`, a unitless number for a `number` (its label stays the
  property's); `set_property` refuses another in words (`the parameter
  is a length, not an area`, `the parameter is a text, not a length`),
  and a `mass` takes none (no parameter has a mass unit). A parameter
  the design lacks is accepted and shows as written with `missing` and
  the warning below; one whose unit changed since shows as written with
  a `warning` (`The parameter it refers to is a length, not an area;
  shown as written`). An own type with listed values checks the
  parameter's value when it is set. A component linked from the design
  takes the parameter's value as its number. A whole number, a yes/no
  and a date take no reference.
- **Names that name nothing** (`{param:Finish}` in a design without
  Finish, `{Coating}` without such a property) stay as written and are
  listed in `missing` (each once, as written inside its braces) with a
  `warning` for a person (`Refers to nothing in this design:
  {param:Finish}; shown as written`); the `set_property` answer has
  `text`, `missing` and `warning` likewise. Braces with nothing in them
  stay as they are.
- **No circles.** A value that would refer back to itself, directly (`A`
  = `x{A}`) or through other stored values (`A` = `{B}`, `B` = `{A}`), is
  refused: `B refers to itself through C, A: a value cannot refer back to
  itself`. A file that holds such a circle opens, and the value stays as
  written where the circle closes.
- **Renames.** `rename_parameter` (and a value slot's `name =
  expression`) renames the references to the parameter in every stored
  property value, in the same undo step, as in drawings' texts.
- **Copies.** A component copied into another design (`insert_component`
  with `link` false, `save_component_as_design`) brings the parameters
  that its properties, its occurrences' and its bodies' refer to, also
  those nothing else reads. One whose name that design has for another
  parameter takes a free name (`Length_1`), and the copied values refer to
  it. In a copy within the design (`paste_new`, making an occurrence
  unique) a reference to a dimension of the component names the copy's
  own dimension, and a user parameter is shared as before; the
  occurrence made unique follows with its own values too.

Code: `core/model/src/document/property_references.rs`
(`fill_property_text`, `check_reference_circle`,
`rename_parameter_in_properties`, `property_reference_text`;
`number_reference_text`, `parameter_as_value` for a number written as
one parameter; `parameters_in_properties`, `follow_copied_parameters` for
copies, with `DocState::copy_parameters` and `DocState::copy_properties`),
`parameter_reference` in
`core/model-base/src/properties.rs`. Tests:
`core/model-tests/drawing/src/property_references_4504_tests.rs`,
`core/model-tests/drawing/src/parameter_formats_5434_tests.rs`,
`core/model-tests/appearance/src/copied_properties_6735_tests.rs` and the
unit tests of `property_references.rs`.

### Linked designs' properties

A component inserted as Linked (`insert_component` with `link`, the whole
design, not chosen parts) takes the stored properties of its component in
the linked design: its root's, or its one component's when the design
comes in as that component (`single_component`). Every set but the print
settings' comes along; each property's source is `linked`, an own type's
value under its base type (a number keeping its type's unit label), a
value that refers to the design's parameters or stored properties filled
in as the design shows it, one that refers to a computed value (`{Mass}`)
kept as written, so that the linked component fills it in from its own
bodies. A `Part number` and `Description` among them fill the linked
component's Identity rows, so the assembly's `parts_list` (`part_number`
and its property columns) and a drawing's parts list show them.

When the linked file is read again after it changed (`update_link`,
`update_links`, opening, Edit in Place's taking of an edit), the
component follows the design: a value the user changed (`set_property`
over a `linked` one) stays, the design's kept as its `source_value`
(`edited`); a value the user gave the component before the design gave
one of the same set and key stays too, of source `linked` with the
design's as its source value (the same value: the design's); a value the
design stops giving goes unless the user changed it. An
unchanged file is not read for them, so a design opens with the values it
was saved with. Chosen parts of a design do not take them so; a Copy insert copies
the properties as they are written, with the parameters they refer to
(`copy_properties`, [Values that refer to other
values](#values-that-refer-to-other-values)); a linked board's
properties (`pcb`) follow its file.

Code: `core/model/src/document/linked_properties.rs`
(`design_properties`, `follow_source_properties`,
`take_linked_properties`), the link paths in `components.rs`,
`link_updates.rs` and `edit_in_place.rs`,
`core/model-base/src/properties.rs` (`Source::Linked`). Tests:
`core/model-tests/links/src/linked_properties_4504_tests.rs`, the unit
tests of `linked_properties.rs`, and `tools/ui-property-sets-test.sh`.

### Imports

Each import gives the values its file holds with its source; values
MitCad does not otherwise use come in as well:

- `.rvt`: each element's bodies get `Identity` (`ElementId`, `GlobalId`,
  `Category`, `Class`, `Family`, `Type`, `TypeId`, `Level`), `Instance
  Parameters` (the record's text, number and element id parameters) and
  `Type Parameters` (its family type's; a wall's type its `Width`, the
  total of its layers). Parameters are named and typed by their
  definitions: a project, shared or family parameter by its definition in
  the file (name, and spec or class), a built-in one by the reader's
  table of the common ones (`Height`, `Width`, `Thickness`, `Base
  Offset`, `Mark`, `Type Mark`, ...), else `Parameter <id>`. Lengths,
  areas, volumes, angles and masses come in as `length`, `area`,
  `volume`, `angle` and `mass` in the model's units (mm, mm², mm³,
  radians, kg, converted from the file's feet, square and cubic feet,
  radians and kilograms), so they show in the design's units; yes/no
  parameters as `boolean`, integer ones as `integer`, numbers, counts and
  currencies as `number`. A number of a kind not known or not converted
  (electrical, mechanical and structural quantities, built-in parameters
  not in the table, files before the 2021 release, which keep no spec)
  stays in the file's internal units as a `number` with the unit label
  `internal units`. An element comes in as bodies of its level's
  component, with no component of its type, so its type's values are on
  its bodies too.
- IFC: an element's `Identity` (`GlobalId`, `Class`, `Name`,
  `ObjectType`), its property sets (single and enumerated values) and
  element quantities (lengths, areas, volumes, counts, weights, times) in
  MitCad's units, on its bodies and the occurrences of its type's shape;
  its type object's property sets (and `Identity / Type`) on the
  component its type's shape became, and on its own bodies.
- `.ipt` and `.iam`: the summary's (`Title`, `Subject`, `Author`,
  `Keywords`, `Comments`, `Last Saved By`), the document summary's
  (`Category`, `Manager`, `Company`), the design tracking set's (`Part
  Number`, `Material`, `Release`) and the user's own named properties
  (`User Defined`) on the root; an assembly's parts' on their components.
- `.f3d` dumps that give them: a component's `Part Number` and
  `Description` (set `Component`).

Tests: `core/ifc/src/properties.rs`, `core/import-ifc/src/tests.rs`
(`property_sets_land_on_their_levels`),
`core/import/src/tests/property_tests.rs`, `core/ipt/src/lib.rs` and
`core/import-rvt/tests/corpus/rvt_corpus.rs` (corpus files by content id).

### Property value formats

How property values' numbers are written where they are shown: the
design's decimals of physical quantities, a stored value's own decimals,
and the design's Thousands separator. Only the texts change: the stored
values, the values typed and every calculation stay as they are.

| Command | Fields | Result |
|---|---|---|
| `set_physical_decimals` | `decimals`: 0 to 6, or `null` (left out) for the automatic texts | `{"decimals"}`; undo step `Physical Properties Precision` (nothing to recompute), none when nothing changes; more than 6 refused (`masses, areas and volumes are shown with 0 to 6 decimals, not 7`) |
| `set_thousands_separator` | `on`: `true` or `false` | `{"decimals", "thousands_separator"}` as the `physical_decimals` query; undo step `Thousands Separator` (nothing to recompute), none when nothing changes |

| Query | Fields | Result |
|---|---|---|
| `physical_decimals` | none | `decimals`: the number of decimals of masses, areas and volumes, or `null` for the automatic texts; `thousands_separator` |

**Decimals of physical quantities.** A design keeps how many decimals
masses, areas and volumes are shown with: 0 to 6, or none for the
automatic texts (a new design's, and a file without the field). It is
saved with the design (file field `physical_decimals`, left out for the
automatic texts), so everyone who opens the design, and its exported
drawings, read the same texts.

- **Rounded where the text is made**, in the unit it is shown in, with
  exactly that many decimals: with 2, 1.23648 kg reads `1.24 kg` and
  1.2 kg `1.20 kg`; in grams 1236.48 g reads `1236.48 g`.
- **The `properties` query** (Physical Properties) answers `decimals`
  when the design has them ([Units, decimals and material
  values](construction-measure.md#units-decimals-and-material-values)).
- **Drawings' title blocks**: `{mass}` (a stored `Mass` number, else the
  mass of the bodies the drawing shows) and a field naming a property of
  the drawing's component whose value is a mass, area or volume number
  (the computed `Volume` and `Area` too) take them, in the design's mass
  unit or the property's unit. A stored `Mass` is preferred to the
  worked-out mass, and one stored as text (a weighed note) is shown as
  written. An empty field stays empty; the drawing's own Decimals (its
  dimensions and annotations) is a setting of its own. Exported drawings
  draw the sheet's texts.
- **A title block's design parameters**: `{param:Name}` whose parameter
  is an area or a volume (its unit `mm^2`, `cm^3`, …) takes them, rounded
  in the parameter's unit: with 2, a volume of 1.23648 cm^3 reads `1.24
  cm^3`. Other parameters (lengths, angles, unitless numbers, texts) keep
  their text. The sheet's notes and texts show a parameter as a title
  block field does (an area or volume with these decimals
  there too). Code: `title_parameter_text` in
  `core/model-api/src/drawing_templates.rs`, which takes
  `Document::parameter_shown_text`, the text a property's reference
  fills in.
- **A drawing's parts list**: a column naming a property of a row's
  component whose value is a mass, area or volume number (its `Mass`
  column, stored or computed) takes them, as a title block does: a mass
  of 1.2 kg reads `1.20 kg`; a `Mass` stored as text is reproduced as
  written. Exported drawings draw the same cells. Code:
  `Document::component_property_text_for_list`, used by the parts list's
  cells in `core/model-api/src/drawing_tables.rs`.
- **The automatic texts**: Physical Properties' mass with 3 decimals,
  volumes and areas with at most 3; a title block's mass with at most 6;
  a property value up to 6 decimals, trailing zeros cut.
- An exported script does not set it (it is listed among what the
  script does not make).

**Own decimals.** A stored property of a number or quantity type
(`number`, `length`, `area`, `volume`, `mass`, `angle`, and own types
based on them) or of a text type (`text` and own types based on it)
may have `decimals` of its own, 0 to 6: an optional field
of the property in the file (`properties[].sets[].properties[].decimals`),
left out when it has none; a file with more than 6, or with decimals on a
whole number, yes/no or date value, is refused. A text's decimals are
those of the numbers its `{param:Name}` references fill in (`Length:
{param:total_length1}` with 2 reads `Length: 359.63 mm`). `set_property`
takes `decimals`: a number gives them, `null` takes them away, left out
keeps the property's (a new value of an occurrence over its component's
takes the component's). Given without a `value`, the value stays as it is
and the undo step is named `Decimals of <key>`. Refused in words: `only
numbers, quantities and texts have decimals of their own, not a date
value`, `a property is shown with 0 to 6 decimals, not 7`, `print
settings have no decimals of their own`. The answer has `decimals` when
the property has them.

Which decimals a value is shown with: a stored property's
(`stored_decimals` in `core/model-base/src/properties.rs`,
`DocState::property_decimals`) its own, else the design's
Decimals, for a number, a length and an angle as for a mass, an area and
a volume (a text: its parameter references' numbers), else the automatic
text (up to 6 decimals, trailing zeros cut). So with the design's
Decimals 3 a length on Automatic reads `359.629 mm`; with its own 1,
`359.6 mm`; with the design's Automatic, as before (`359.629258 mm`).
Computed values are never stored (`shown_decimals`): the computed Mass,
Area and Volume take the design's, the computed Length and Thickness
the automatic text. A number written as one parameter reference ([Values
that refer to other values](#values-that-refer-to-other-values)) takes
the property's decimals as a number typed in does. A parameter written
directly in a drawing's text, a note or a title block field (not a
property) has no decimals of its own: an area or volume takes the
design's, every other number keeps its automatic text, so that existing
title blocks and notes read as before.

**Thousands separator.** The file keeps `thousands_separator: true`,
left out while off; any other value is refused as damaged. The `properties` answer (Physical Properties) has
`thousands_separator: true` while it is on. While it is on, a property
value's number of 1000 and more has the digits of its whole part grouped
by three: `1,234.500 kg` with a decimal point, `1.234,500 kg` in a
drawing with a decimal comma (the group mark is never the decimal one:
`DecimalSeparator::group` after `DecimalSeparator::write`). A
parameter's number filled in by `{param:Name}` is grouped the same way
(`12,345.6789 mm`, `12.345,6789 mm` with a decimal comma)
in property values, title block fields and drawings' notes and texts
(`DocState::parameter_value_text` with its `ValueStyle`). Whole numbers
(`integer`), texts, text parameters and dates are not grouped.

**Where.** The own decimals and the separator apply wherever a stored or
computed property value is filled in: the `property_sets` query's `text`
(Property Sets; a mass, area or volume there takes the design's decimals
too), `{Key}` references in other values, `property_search`'s `text`,
the `parts_list` query's `properties` (the Build tab's bill of materials,
its CSV and PDF), a drawing's parts list columns, title block fields and
the title block's mass; the separator also the parameters in drawings'
notes and texts. One function writes them all:
`DocState::value_text` in `core/model/src/document/physical_decimals.rs`,
so the design's decimals of physical quantities reach the same places.

**Edited and exported ungrouped.** A `property_sets` entry whose `text`
is rounded or grouped has `edit_text`: the value as `format_value` writes
it (`1234.5 kg`), what Property Sets edits. While the separator is on,
each `parts_list` row with `properties` has `properties_plain`: the same
texts never grouped, which the bill of materials' CSV writes so that a
spreadsheet reads them as numbers. Typed values are read with a decimal
comma or point and no group marks.

Code: `core/model/src/document/physical_decimals.rs`
(`set_thousands_separator`, `ValueStyle`, `value_text`),
`core/model-api/src/physical_decimals.rs`; `Property::decimals`,
`takes_own_decimals`, `shown_decimals`, `format_value_fixed`,
`group_thousands`, `check_own_decimals` in
`core/model-base/src/properties.rs`; `set_property`, `shown_text`,
`component_property_text_plain` and `owner_property_text_plain` in
`core/model/src/document/properties.rs`;
`core/model-api/src/properties.rs`, `core/model-api/src/libraries.rs`.
Tests: `core/model-tests/drawing/src/physical_decimals_tests.rs` (the
command, its query, undo, the file, the `properties` answer, the title
block's worked-out and stored mass, a weighed note, a computed volume
field, the exported sheet; area and volume parameters in a title field
beside lengths, a parts list's Mass column, both exported),
`core/model-base/src/properties.rs` (`physical_decimals_tests`, and
`own_decimals_4791_tests`),
`core/model-tests/drawing/src/property_formats_4791_tests.rs`. The window:
[app/COMMANDS.md](../../../../app/COMMANDS-3.md#decimals-of-physical-properties-mitcad3189).

### Property forms

A property form is a named, ordered list of fields that fills in typed
properties ([Properties](#properties)) the same way on every component:
consistent keys, types and allowed values without typing them each time.
Each field writes one property, named by its `set` and `key`, with an
`editor`: `text` (kept as typed, leading zeros too), `number` (in the
property's unit when it is a quantity), `yes_no`, or `choice` (one of its
`choices`); or, the types Add Property offers, `integer`,
`length`, `area`, `volume`, `mass`, `angle`, `date`, or `own_type` with
the design's own type in `own_type`. A field of one of these makes a
property of that type when the owner has none (one of the same base it
has keeps its type) and reads its value as `set_property` does: a number
in the type's unit, a value with its unit (`359.6 mm`), or
`{param:Name}` of a parameter that fits (an `area` field refuses a length
parameter: `Face: the parameter is a length, not an area`). A `number`
field on an existing length still writes the length. A field may have a
`label` (shown instead of the key), a `default` (shown when the owner has
no value yet) and be `required`. The design keeps its forms (file field
`property_forms`, in the order they were saved); a forms file takes them
to another design. A forms file is written as version 2 when a field
has an editor other than `text`, `number`, `yes_no` and `choice`, else as version 1 (older MitCad
versions read it as before); files of both versions are read.

| Command | Fields | Result |
|---|---|---|
| `save_property_form` | `name`, `fields`: each `set`, `key`, `editor`, and optionally `label`, `own_type` (an `own_type` field's type, only there), `choices` (a `choice` field's, at least one, none twice), `default` (text; a number or numeric text; `true`/`false` or `yes`/`no`; one of the choices), `required` | `name`, `fields` (how many). A new form, or the form of that name (case does not matter) replaced in its place; undo step `Save Property Form <name>` (nothing to recompute), none when nothing changes. Refused: no name, no fields, a set and key twice, the `Computed` set or a print settings set, a `choice` field without choices or another field with them, a default its editor does not take |
| `remove_property_form` | `name` | `{}`; undo step `Remove Property Form <name>`. The properties it filled in stay |
| `apply_property_form` | `name`, `owner` (a component, occurrence or body by id or name), `values`: one per field in the form's order (text, a number, `true`/`false`; `null` or blank text for an empty field) | `owner`, `changed` (how many properties changed). Every field is checked first; a blank required field or a value that does not fit refuses the whole form, its message naming each field (`Material number needs a value; Weight needs a number, not “12x”`). Then each value that differs from the one the owner shows is set as an ordinary typed property (`set_property` underneath: the existing property's type when the editor fits it, an own type's allowed values checked, else the editor's type: `text`, `number`, `boolean`, or the type the editor names; a parameter reference that does not fit says why), and a blank field removes the owner's own value; all as one undo step `Apply <form>`, none when nothing changes |
| `import_property_forms` | `text`: a forms file's text (the `property_forms` query's `file`) | `names`: its forms, in the file's order, each one new or replacing the design's form of its name. Every form is checked first: one that cannot be kept, or a text that is no forms file, refuses the file. One undo step `Import Property Forms`, none when nothing changes |

| Query | Fields | Result |
|---|---|---|
| `property_forms` | `names` (optional: only these forms) | `forms`: `name`, `fields` as saved; `file`: the text of a forms file with them (`{"format": "mitcad-property-forms", "version": 1, "forms": [...]}`; version 2 when a field has an editor other than `text`, `number`, `yes_no` and `choice`) |
| `property_form` | `name`, `owner`, `values` (optional, as `apply_property_form` takes them) | `name`, `owner`, `fields`: each field's definition with `index`, `label` (the key when none is set), `required`, `value` (the value the owner shows, for `yes_no` true or false, a plain number without its label, a quantity with its unit; else the default; else null), `from` (`value`: the owner's own; `inherited`: its component's on an occurrence, or a library's; `default`; `empty`), `type` (the shown property's); a value that refers to others as written and a number shown rounded as its value, so that the form applied unchanged keeps them; an `own_type` field also `base` (its type's) and `values` (the texts of the values its type allows, when it lists them). With `values`, also `problems`: `field` (its index), `label`, `message`; empty when the values can be applied |

- **Required is the form's rule.** `set_property` and Property Sets
  never ask for a required field; only applying the form does.
- **Only what changed is written.** A value equal to the one shown
  (also an occurrence's inherited one, or a library's) is kept as it is,
  so applying a form to an occurrence stores only the values that differ
  from its component's.
- **The keys are ordinary properties**: Property Sets lists them, the
  search finds them, and a parts list takes them as property columns
  (`Purchasing/Material number`).
- An exported script does not make the forms (they are listed among
  what the script does not make). Copying a component or placing a
  design as a component does not bring its forms; import them with a
  forms file.

```json
{"cmd": "save_property_form", "name": "Purchasing", "fields": [
  {"set": "Purchasing", "key": "Material number", "editor": "text", "required": true},
  {"set": "Purchasing", "key": "Supplier", "editor": "choice",
   "choices": ["Acme Steel", "Nordic Metals"], "default": "Acme Steel"},
  {"set": "Purchasing", "key": "Weight", "editor": "number"},
  {"set": "Purchasing", "key": "Stocked", "editor": "yes_no", "default": false}]}
{"cmd": "apply_property_form", "name": "Purchasing", "owner": "C1",
 "values": ["000123", "Nordic Metals", "2.5", true]}
→ {"owner": "C1", "changed": 4}
```

Code: `core/model/src/document/property_forms.rs` (`PropertyForm`,
`Document::apply_property_form` and the rest),
`core/model-api/src/property_forms.rs`. Tests:
`core/model-tests/appearance/src/property_forms_tests.rs` (two forms
saved, switched and kept by the file; one form applied to two components
and imported into another design; blank required and invalid values
refusing the whole form by field; one undo step; a populated form
reopened with a material number's leading zeros and a yes/no; an
occurrence's inherited values; a quantity and an own type; refused
definitions). The window:
[app/COMMANDS.md](../../../../app/COMMANDS-3.md#property-forms-mitcad3247).

### Design properties

The design's summary and statistics (File › Design Properties…,
`api/design_properties.rs`, `document/design_summary.rs`,
`file/statistics.rs`).

| Command | Fields | Result |
|---|---|---|
| `set_design_summary` | `title`, `subject`, `author`, `keywords`, `comments` (each optional: a field left out keeps its value; an empty or blank text removes the property), `component_name` (optional: the root component's name, as `rename_component` gives it, also in place of a formula; empty: the default again) | `changed` (how many changed), `summary` and `component_name` as the query's. A component name another component has refuses the whole command. One undo step, `Design Properties`; none when nothing changes. A user's text over an imported one keeps the import's value beside it (`edited` in `property_sets`) |

| Query | Fields | Result |
|---|---|---|
| `design_properties` | | `set` (`Summary`), `summary`: `title`, `subject`, `author`, `keywords`, `comments` (empty where not set), `component_name`: `name` (the root component's; empty while it has the default name), `formula` (the one it follows, null for a name typed), `file_name` (the design's file without its extension, null while it has none), `statistics`: `created`, `last_saved`, `last_saved_by`, `last_saved_with` (null where not known), `open_seconds`, `active_seconds` (the totals up to the last save; 0 where the file has none); `session_counted`: `open_seconds`, `active_seconds` (what of the session open now those totals hold) |

**Summary.** Title, Subject, Author, Keywords and Comments are the root
component's property set `Summary` (keys `Title`, `Subject`, `Author`,
`Keywords`, `Comments`): the set and keys the `.ipt` import fills
([Imports](#imports)), so an imported summary shows in Design
Properties… and a summary set there shows in Property Sets…, Find in
Design and the title blocks like any property. A drawing's title block
falls back to them ([Drawing templates and
revisions](drawing-views.md#drawing-templates-and-revisions)): `title` to
the root's `Title` (a component's drawing keeps its own `Title` or its
name), `author` to `Summary/Author`, `description` to `Summary/Comments`,
where the sheet and the component give none. A version's description
(Save with Description) is no part of it.

**Component name.** The name of the root component is what a design that
links this one calls the component ([The names of linked
components](linked-designs.md#the-names-of-linked-components)). It is no
property and separate from the title. Without one the linking design uses
the file's name.

**Statistics.** When the design was created and last saved, by whom and
with which MitCad, written by the application's Save into the design
file's `statistics` (`created`, `last_saved` as UTC
`YYYY-MM-DDTHH:MM:SSZ`; `last_saved_by`, the operating system's user
name; `last_saved_with`, `MitCad 0.18.0`); each left out while unknown.
They are kept beside the design's definition, not in it: undo leaves
them, a design comparison does not see them, and the commands do not
change them.

- A save changes them only when the file changes: one that would write
  the bytes the file holds (nothing changed, or only what is isolated
  in a design in a project) leaves them and the file as they were, so it
  records no version.
- `created` is set by a new design's first save (also of a design an
  import made, recovered unsaved work, or a project's new empty design).
  A design file without statistics has it unknown, and keeps it unknown
  when saved again.
- `mitcad-cli` and the MCP server's `document_save` write the
  statistics as the design has them, without stamping them.
- `open_seconds` and `active_seconds` are how long the design has been
  open and worked on, all sessions together, in seconds; left out of the
  file while 0. The application counts the open session
  and tells the document (`Document::set_session_time`); a stamped save
  that changes the file adds what the totals do not hold yet, which the
  query gives as `session_counted`. Time alone is no change of the
  design, and a design closed without saving keeps its old totals. A
  design read from its file again in the same window (Revert) goes on
  with its session (`Document::continue_session`). An earlier MitCad
  ignores the two fields, and drops them when it saves the design.

Tests: `core/model-tests/files/src/design_properties_tests.rs` (the
summary saved and read back, one undo step, an imported value kept; the
statistics written by a stamped save, kept by a save that changes
nothing, a file without statistics read with `created` unknown, an empty
design's file created at its first save; the totals added to by each
session once, across a failed save, Revert and reopening; statistics
with fields of another version; the component name set with the summary
or refused with it),
`template_tests::a_title_block_falls_back_to_the_design_summary`
(`core/model-tests/drawing`), `file::statistics::tests`;
`tools/ui-property-sets-test.sh` (Design Properties… sets Title and Author,
Property Sets shows them on the root); `app/tests/work_time.cpp` and
`tools/ui-work-time-test.sh` (the application's count, the totals through Save
and reopening).

## Parameters and properties in drawings

### Parameters in drawings' texts

A drawing's texts may show the design's parameters, so that a sheet, its
title block and its exports follow Edit Parameters.

- **The reference.** `{param:Name}` in a text stands for the value of the
  parameter `Name` (the `parameters` query's names: user parameters and
  the features' own alike). The prefix may be in any case and spaces
  around the name are left out (`{ PARAM: Length }`); Insert Parameter
  writes `{param:Length}`. It may stand anywhere among other words:
  `L={param:Length} BY {param:Maker}`.
- **Where.** A text note on the sheet (`add_drawing_annotation` `type`
  `text` without a view), a text drawn in a view (`text` with a view), a
  leader note (`note`) and a title block field's `text` (as
  `edit_drawing_title_block` and a template give it). In a note or a text
  the references are filled in, and its other names in braces where they
  name a property or a value a title block field takes ([Properties in
  drawings' notes and texts](#properties-in-drawings-notes-and-texts));
  other braces are its own words (`{own words}` stays as written). In a
  title block field the reference is one more of the names in braces
  beside `{title}`, `{material}` and the properties
  (`drawing_templates.rs`).
- **The value**, whenever the sheet is drawn (the `drawing` query, PDF,
  SVG, DXF and DWG exports, Print): a number in its unit as Edit
  Parameters shows it (`120 mm`, an angle's degrees as `15°`, a unitless
  number alone), a text parameter's text (`ACME`); an area or volume
  parameter with the design's decimals of physical quantities, in a title
  block field, a note and a text alike, and a number grouped
  by three while the design's Thousands separator is on, as a property's
  reference fills it in ([Property value formats](#property-value-formats)). Nothing
  is stored but the reference, so each drawing shows the parameters its
  own texts name, and a change of a parameter changes every sheet that
  shows it.
- **Kept as written.** The design file, `save_drawing_template` and a
  template's file keep the references; the `drawing` query's entry of a
  note or a text has its `text` as written (what its editor edits) and its
  `label` with the values.
- **A parameter the design lacks** (a template from another design, a
  parameter deleted): the reference stands on the sheet as written,
  `{param:Finish}`, nothing is refused, and the sheet's `warnings` say so:
  `text 3: the design has no parameter Finish: its reference is shown as
  written` (a note's: `annotation 2 on view 1: …`; several: `the design
  has no parameters Finish, Coat: their references are shown as
  written`), and for the title block `title block: the design has no
  parameter Finish: …`. The note's or text's entry has the same `warning`,
  a warning notice and `missing_parameters` (the names).
- **Renamed** (`rename_parameter`, a value slot's `name = expression`,
  Remove Name): the references in every drawing's notes, texts and title
  block fields follow in the same undo step, written `{param:NewName}`.
- **Copied** with the drawing's component into another design
  (`insert_component` with `link` false, `save_component_as_design`): the
  parameters the texts name come along. One whose name that design has for
  another takes a free name (`Length_1`), and the copied texts name it. In
  a copy within the design (`paste_new`, `make_unique`) they name the
  copied features' own parameters, and the shared ones as before.

Code: `core/model/src/drawing/parameter_text.rs` (`fill_references`,
`references`, `rename_references`, `Drawing::rename_parameter`, called
from `Document::apply_inner` with the configurations' renames),
`core/model/src/drawing/design_names.rs` (a copy's, called from
`DocState::copy_parameters` and `DocState::copy_drawings`),
`Document::parameter_shown_text` (`property_references.rs`), `with_parameters` and
`missing_title_parameters` and the title block's `param:` names
(`core/model-api/src/drawing_templates.rs`), the notes and texts laid out
with their values in `annotate_sheet` (`drawing_annotations.rs`) and the
title block's warning in `draw_sheet` (`drawings.rs`). Tests:
`core.model.drawing` (`core/model-tests/drawing/src/parameter_reference_tests.rs`):
a text note, a leader note, a text in a view and a title block field show
a number with its unit, an angle in degrees and a text parameter, follow
`set_parameter` on the sheet and in the PDF, SVG, DXF and DWG files and a
rename; two drawings follow their own parameters and keep them through
saving and opening; a template saved with references opens in a design
that lacks one, shows it as written with the warning and can be edited;
the copies in `core/model-tests/drawing/src/drawing_names_6731_tests.rs`;
and the reading rules in `parameter_text.rs`'s own tests.

### Properties in drawings' notes and texts

A drawing's text note on the sheet, its text in a view and its leader
note fill in, besides their parameter references, the property names a
title block field takes, whenever the sheet is drawn (the `drawing`
query, PDF, SVG, DXF and DWG exports, Print):

- **The names.** Any other name in braces, `{Key}` or `{Set/Key}`, is a
  property of the text's component as a title block field reads it
  (`Document::component_property_for_title`): the computed values
  (`{Mass}`, `{Volume}`, `{Area}`, `{Length}`, `{Thickness}`, `{Kind}`; a
  component's `{Mass}`, `{Volume}` and `{Area}` the totals with its
  sub-components), stored and library properties, a value that refers to
  others filled in ([Values that refer to other
  values](#values-that-refer-to-other-values)). A mass, area or volume
  with the design's decimals of physical quantities and the drawing's
  decimal separator: the same text a title block field `{Mass}` of the
  same component shows. Each name is worked out once per text.
- **The sheet's values.** The other names a title block field takes are
  filled in too, with the same text as the sheet's title block field
  shows (`DrawingTemplatesLocal::title_lookup`, which the fields read as
  well): the template's own properties (`{Checked By}`: the sheet's value
  from Sheet…, else the template's default) and any value the sheet
  keeps, and the names the block fills in by itself (`{title}`, `{name}`,
  `{drawing}`, `{number}`, `{part_number}`, `{part_name}`, `{sheet_part_number}`,
  `{description}`, `{author}`,
  `{date}`, `{scale}`, `{sheet}`, `{sheet_number}`, `{sheets}`, `{size}`,
  `{units}`, `{projection}`, `{revision}`, `{release}`, `{material}`,
  `{mass}`; the table of [Drawing templates and
  revisions](drawing-views.md#drawing-templates-and-revisions)). For a
  text about the drawing's component (on the sheet, or in a view of the
  whole design) the order is the field's: a fixed name, else the sheet's
  value, else the template's default, else the component's property. A
  text about another component (a view of one occurrence) takes that
  component's property first, then the field's order with that component
  in place of the drawing's; its `{material}` and `{mass}` do not fall
  back to the bodies the whole sheet shows, and the drawing's component's
  properties are not its.
- **Empty values.** A name whose value is empty (a property stored with
  an empty value, a template property without a default nor a value, a
  sheet's `{number}` without one) shows empty, as the field does; the
  first value that is not empty along the field's order wins.
- **Whose.** A text note on the sheet: the drawing's component (the root
  for a drawing of the design), as the title block's fields. A text in a
  view and a leader note on it: what the view shows. A view of the whole
  design or component (`Subject::Design`): the drawing's component; of
  one occurrence: that occurrence's component; of chosen bodies or a Flat
  Pattern: the component of the deepest occurrence holding every body
  the view draws (one body's own component; bodies of several components
  side by side: the drawing's component). A view of chosen bodies that
  cannot be drawn fills in no component's names, only the sheet's.
- **Kept as written.** A name that names nothing, or a computed value
  with nothing to show (a `Mass` while a body has no material), stays as
  written, braces and all, without a warning: braces that are no
  reference are a note's own words. Empty braces (`{}`), `{param:}` and a
  brace not closed stay as they are. The entry's `text` keeps the text as
  written, its `label` and the drawn text have the values; nothing is
  stored.
- **The parameters.** `{param:Name}` references, their values, the
  missing parameters' warnings and their renaming are those of
  [Parameters in drawings' texts](#parameters-in-drawings-texts); the
  title block's own fields (`{title}`, `{mass}`: a stored `Mass`, else the
  bodies the views show) keep their meaning.

Code: `parameter_text::fill_names` and `Named`
(`core/model/src/drawing/parameter_text.rs`; `fill_references` reads the
parameters through it), `DrawingTemplatesOps::with_parameters` with the
text's `component` (`drawing_templates.rs`), `view_component` and the
notes and texts in `annotate_sheet` (`drawing_annotations.rs`);
`TitleContext` (the sheet, its file title, scale and units;
`annotate_sheet` takes the file `title`), `note_value` and `title_lookup`
(`drawing_templates.rs`). Tests:
`core/model-tests/drawing/src/note_properties_5049_tests.rs` (an assembly
of two components: `Mass: {Mass}` on the sheet equals the title block's
`{Mass}` field, the root's total; a leader note and a text on a view of
one occurrence show its `{Mass}`, `{Area}`, `{Volume}` and
`{Identity/Customer}`, a text on the view of the design the root's; an
unknown name stays as written without a warning; a changed property is
followed), `parameter_text.rs`'s own tests (the names read, unknown ones
kept, the parameters' filling) and
`core/model-tests/drawing/src/note_sheet_values_5145_tests.rs`
(`Checked: {Checked By}` on the sheet shows the template's default and
then the sheet's value as the field does; the drawing's own names give
the same text as the TITLE field; a property stored empty and a template
property without a value show empty as their fields do, an unknown name
as written; a text on a view of one occurrence shows the sheet's value
with that component's `{Mass}` and its empty property; the parameters and
their warnings).

## Physical Properties' units

The `properties` query's `units` and `material_properties_by_units` are
described in [Units, decimals and material
values](construction-measure.md#units-decimals-and-material-values).

## A design's file name as a value

`File name` (`text`, read-only, source `computed`, never stored) is the
last key of the `Computed` set ([Properties](#properties)):

| Owner | `File name` |
|---|---|
| the root component and its bodies | the design's file name: what `set_file_name` gave last; a design read from a file (`Document::from_json_at`, `load_design`) and one saved by a stamped save or Save As (`save_file_stamped`, `save_file_previewed`, `save_file_as_previewed`) take their file's name, without the folder and the last extension, by the path rules of the platform MitCad runs on (`\` is a character of a name on Linux and macOS); none while nothing gave one (a new document of the API) |
| a linked component, its occurrences (inherited) and its bodies | its linked file's name (`ExternalLink::path`, `/` or `\` between folders on every platform), without the last extension |
| a component kept in the design, its occurrences and bodies | none |

The name is the file's name on disk with every character kept: spaces,
those at its start and end too, dots and symbols. Only the last extension
is left out, so the file `A.mitcad.mitcad` has the File name `A.mitcad`.
A name that is empty or spaces only counts as none. A Part number, a
Supplier or a Designation that refers to it (`{File name}`) keeps the
spaces in a parts list too, as in `property_sets`.

It is read wherever the other computed keys are: `property_sets` with
`computed`, `{File name}` and `{Computed/File name}` in a property's value
([Values that refer to other values](#values-that-refer-to-other-values):
a stored property named `File name` comes first, as any stored value
does), a `parts_list` column and a drawing's parts list column
`File name`, a parts list row's `part_number` when the Part number refers
to it, a title block field or a drawing's note `{File name}` (the
drawing's component's; `{name}` and the other title block names give what
they gave), and `property_search` (`File name = BR-100`). A linked
design's own value that refers to `{File name}` comes into the linking
design as written ([Linked designs' properties](#linked-designs-properties))
and is filled in there with the linked file's name. A plain `save_file`
(a copy, a version) leaves the name; no file name is written into the
design file.

| Command | Fields | Result |
|---|---|---|
| `set_file_name` | `name`: the design file's name without its folder and `.mitcad`, or the name the window shows for a design never saved. It is kept as given: the extension is the caller's to leave out (a `.mitcad` still at its end belongs to the name). `null`, empty, spaces only or left out: none | `file_name` (the name it has now, or `null`); no undo step, not saved, the design unchanged. Internal: given by the application, refused to external clients |

```json
{"cmd": "set_file_name", "name": "BR-100 bracket"}
→ {"file_name": "BR-100 bracket"}
```

The application gives it the name its root drawing's `{name}` shows
(`MainWindow::drawingTitle`: the file's name without the last extension, a
design never saved its window's name) whenever that name changes (open,
save, Save As, a rename or a move of the file) and to each new document,
so the two always agree.

Code: `core/model/src/document/file_names.rs` (`set_file_name`,
`component_file_name`, `body_file_name`, `own_file_stem` for the design's
own file, `file_stem` for a linked one), the computed values
in `core/model/src/document/properties.rs` (`COMPUTED_KEYS`,
`derived_properties`, `component_computed_values`), the names taken on
open and save in `core/model/src/file/mod.rs`,
`core/model-api/src/file_names.rs`; the application's
`MainWindow::tellModelFileName` (`app/drawings/MainWindowDrawings.cpp`).
Tests: `core/model-tests/links/src/file_name_6006_tests.rs` (the root
told, saved, saved as and opened; a component kept in the design; a stored
`File name`; a linked component's Property Sets, Bill of Materials,
drawing parts list, and the title block of a drawing made in the linked
file itself),
`core/model-tests/links/src/file_name_exact_6155_tests.rs` (names with
spaces at their ends, several dots and symbols, given, saved, saved as,
opened and linked; a file renamed on disk) and the unit tests
of `file_names.rs`.


## Ratios in percent

A slot whose name ends in `_ratio` (an airfoil's `thickness_ratio`, its
pivot's `pivot_ratio`) holds a share as an ordinary unitless parameter,
0.12 for 12 %. Commands take `"12 %"`, `"Thick = 12 %"`, `0.12` or a
formula (`"Thick / 2"`) there. The percent sign follows a plain number
only: in a formula `%` is the remainder, and `"Thick %"` is refused with
how to write it. A bare number is never taken for a percentage: 12 is
1200 %. The `parameters` query gives the fraction.

`evaluate` and `formula_help` read and show a value as such a slot does
with `"kind": "ratio"`: `value` is the fraction, `text` the percentage, and
`evaluate`'s `expression` a plain number in percent (`0.12` comes back as
`12 %`), a formula as it was given.

```json
{"query": "evaluate", "expression": "12,5 %", "kind": "ratio"}
→ {"value": 0.125, "text": "12.5 %", "expression": "12.5 %", "references": [], "table_references": []}
```

Code: `core/model-base/src/ratio.rs`, `core/model-api/src/evaluate.rs`,
`formula_help.rs`. Tests: their own unit tests.


## Several values with one rebuild

`set_parameters_together` sets several parameters to plain values as one undo
step and evaluates the features once, after the last. It is internal: both
MCP servers make it from the `set_parameter` entries next to each other in a
command array (`docs/mcp.md`, "Command arrays"), and external clients are
refused it. Each `value` is a number in millimeters or radians or a text, as
`set_parameter` takes it.

The values are set in their order, so `changed` lists for each the parameters
whose values it changed, as its own `set_parameter` would. With
`"together": false` nothing was set and the entries have to be set one by one:

- a parameter is named twice, does not exist or is a text
- a value changes another one of the parameters, or its text refers to a
  parameter or a table
- a value is refused, for example by a strict limit: the parameter's own
  `set_parameter` then says why
- the design has configurations, features suppressed by a condition, joints or
  assembly constraints

The command fails only where the evaluation was canceled or ran out of memory;
the design then stays as it was.

```json
{"cmd": "set_parameters_together", "values": [{"name": "L", "value": 60}, {"name": "W", "value": "55 mm"}]}
→ {"together": true, "changed": [["L", "Half"], ["W"]], "recomputed": 7, "error": null}
```

Code: `core/model/src/document/parameters_together.rs`,
`core/model-api/src/parameters_together.rs`,
`core/mcp/src/parameter_runs.rs`. Tests:
`core/model-tests/api/src/parameters_together_7909_tests.rs`,
`tools/cli/mcp-fillet-foot-test.py`, `tools/ui-mcp-live.py`.
