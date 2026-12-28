<!-- SPDX-License-Identifier: MIT -->
# Typed parameters and parameter forms (design note)

Design note for mitcad#2691's generic part: typed and published user
parameters, the form metadata of parameters and parameter groups, driven
defaults that the user may override, the `form` query, and one form panel
in the app. Status: **being implemented** on the ticket's branch; the
model, the API, the file and MCP are done (`reference/parameters.md`, "Typed
parameters and parameter forms"), the form panel follows. It
builds on parameter limits (mitcad#665), text parameters (mitcad#664),
configurations ([configurations.md](configurations.md)) and parameter
groups (mitcad#2180, [reference/parameters.md](../core/model-api/src/reference/parameters.md#parameter-groups)).

A configurable design has two audiences: the person who builds it and the
person who uses it. The builder writes parameters, expressions, options
and rules. The user should see a form: a few named fields in sections,
each with the right control, with help text, hiding what does not apply.
Everything here is data of the design. Nothing is specific to one kind of
design, and a design without any of it behaves as before.

## Types

A user parameter has a `type`:

| Type | What it holds | Default control |
|---|---|---|
| `number` | a number with a unit (or unitless) | number field |
| `integer` | a unitless whole number | number field with steps of 1 |
| `boolean` | a truth value, `1` or `0` | check box |
| `choice` | one of its `values` (numbers with a unit, or texts) | drop-down |
| `text` | a text | text field |

- **Derived when not set.** A parameter saved without a type gets it from
  what it is: a text with `values` is a `choice`, another text a `text`; a
  unitless number whose `step` is `1` is an `integer`; any other number a
  `number`. So no saved design changes, and the `type` is written to the
  file only when it was set explicitly.
- **Set explicitly** with `add_parameter`'s or `set_parameter`'s `type`
  (`null` or `""` returns to the derived type). A type that does not fit
  the parameter is refused with the reason: `boolean` and `integer` need a
  unitless number (`Holes is in mm: a boolean has no unit`), `choice`
  needs `values`, `text` the unit Text, and `number` a number.
- **An integer** has an implicit step of 1: a value that is not whole
  snaps to the nearest whole number (`limited: "step"`), or is refused when
  the parameter is strict. Its own `step`, `min` and `max` still apply.
- **A boolean** has the implicit allowed values `0` and `1`. Its
  expression is `1` or `0` (a formula such as `Width > 100 mm` is a driven
  boolean). `set_parameter` and `configure` also take the JSON `true` and
  `false` and write them as `1` and `0`. Expressions read a boolean as a
  truth value, as they read any number: `if(Magnets; 6.5 mm; 0 mm)`,
  `suppressed_when: "not(Magnets)"`.
- **A choice** keeps its `values` limit (a list or a table column,
  mitcad#798): a type adds no second options system. A configuration
  option is a typed parameter with a values set, and the rules, rows and
  cascade are unchanged.
- **The type is a limit.** It is kept with the parameter's limits (the
  expression table's `ParamLimits`), as it changes values: it is copied,
  compared and undone with them, and a change of type is a change of the
  limits (`Change Limits of Width`) that runs the cascade.

## Published parameters

`published` brings a user parameter onto the design's form. Parameters
that are not published stay internal helpers: they still evaluate, can be
edited in Edit Parameters, and drive what they drive.

- It can be set on a parameter (`set_parameter`'s `published`: `true`,
  `false`, or `null` to follow its group) and on a parameter group
  (`set_parameter_group_properties`' `published`). A parameter's own flag
  overrides its group's; a group without a flag follows its parent group;
  the top level is not published.
- Only user parameters are published; a dimension's or a feature's
  parameter is refused, as for groups. A feature's dimension reaches the
  form through a user parameter that drives it.
- **It replaces `favorite`.** A file's `"favorite": true` opens as
  `"published": true`, and the file is written with `published` from then
  on. The commands still take `favorite` as another name of `published`,
  and the `parameters` query still answers `favorite` (the same as
  `published`), so scripts keep working. The Published Parameters card
  (Favorite Parameters before) shows the design's form, compact (decided
  in the usability review of mitcad#2691: one presentation of the
  published parameters).
- **Decided in the implementation.** The `parameters` query answers
  `published` (the parameter's own flag or its group's) and, when set,
  `published_own` (its own flag). A dimension starred in an older file
  keeps its star (`favorite` and `published` true, the file keeps it), but
  it is not on the form, so neither on the Published Parameters card,
  which shows the form; a command may only unpublish it. The parameters CSV keeps its
  `favorite` column, read and written as `published`.

## Form properties of a parameter

Each is optional; a parameter without them shows its name and its type's
default control.

| Field | Meaning |
|---|---|
| `label` | the name the form shows (`Wall thickness`); default: the name with `_` as spaces |
| `help` | a sentence or two shown as the field's help |
| `widget` | `field`, `slider` (needs `min` and `max`), `checkbox` (a boolean), `dropdown` (a choice), `pictures` (a choice shown as pictures) |
| `value_labels` | for a choice: a label per value (`{"'flat'": "Flat base"}`, keyed by the value's expression as written in `values`) |
| `value_pictures` | for `pictures`: a picture per value, keyed like `value_labels`: an image file beside the design (relative path) or an icon name of the app |
| `visible_when` | a condition (expression); the field is shown only while it is true |
| `formula` | the default expression of a driven default, see below |
| `per_occurrence` | `true`: each occurrence of an inserted component of the design keeps its own value (a label's text), see [Per-occurrence options](#per-occurrence-options) |

`set_parameter` takes each of them (`""` or `null` clears it), in the
same undo step as its other fields; the `parameters` query answers them.
Renames rewrite `visible_when` and `formula` as they rewrite expressions,
and a parameter they use cannot be deleted (`used_by` names them).

Decided in the implementation: a widget that does not fit the type is
refused when it is set; one that stops fitting later (the type changed)
shows as the type's default, with a problem in the form. A condition that
cannot be worked out, or gives a text, is refused when it is set; one that
stops working counts as true, with a problem. `value_labels` and
`value_pictures` are matched to the allowed values by value (the key is
worked out in the parameter's unit), so `'flat'` and `"flat"`, or `300`
and `300 mm` in a millimetre parameter, are the same key.

## Driven defaults

A parameter may have a **formula**: its default, such as `Wall` =
`if(Height > 6; 1.2 mm; 0.95 mm)`. The user may type another value
instead, and clear it to get the formula back.

- `set_parameter`'s `formula` sets the default expression. A parameter
  whose `expression` is its `formula` is **by formula**; any other
  expression **overrides** it, and the formula is kept.
- `set_parameter` with `"reset": true` (and `configure` with the value
  `null`) puts the formula back as the expression.
- The `parameters` query answers `formula` and `overridden` (the
  expression is not the formula).
- Decided in the implementation: `set_parameter`'s `formula` without an
  `expression` or a `value` puts it as the expression too (the parameter
  is then by formula); with one, that expression stays (it may override
  the formula). A formula that uses the parameter itself is refused, and
  so is a reset of a parameter without a formula.
- In a configuration, an option by formula is driven, and an overridden
  one is a chosen constant, as configurations.md says of constants and
  formulas: the cascade moves an overridden option and never one by
  formula.

## Form properties of a group

Parameter groups are the form's structure: a group is a section, its
subgroups its subsections, in the groups' order. A group stays
organization only: none of this changes a value or recomputes.

| Field | Meaning |
|---|---|
| `label` | the section's title; default: the group's own name |
| `help` | a sentence shown under the title |
| `icon` | an icon name of the app's icon set |
| `collapsed` | the section starts collapsed (default open) |
| `visible_when` | a condition; the section and everything in it is shown only while it is true |
| `published` | see Published parameters |
| `order` | the names of the group's own parameters in form order; parameters not listed follow in the order they were made |

- `set_parameter_group_properties`: `group` and any of the fields above
  (`null` or `""` clears one). One undo step, `Edit Parameter Group
  <path>`; nothing recomputes.
- `order_parameter_group`: `group` (`""` for the top level), and
  `parameters` (its own parameters in the new order) and/or `subgroups`
  (its subgroups' own names in the new order). One undo step.
- The `parameter_groups` query answers the fields, and the design file
  keeps them in a group entry (`parameter_group_properties`, by path) next
  to `parameter_groups`. Renaming a group keeps them; deleting it drops
  them.
- Decided in the implementation: the top level's `order` is kept under
  the path `""`; a group's `published` is `null` in the query without its
  own flag. `set_parameter`'s parts (value, comment, group, form fields,
  reset) are one undo step named as its first part (`Change Width`,
  `Publish Width`, `Unpublish Width`, `Edit Form of Width`, `Reset Wall to
  its Formula`); `add_parameter`'s is `Add Parameter Width`, and a refused
  form field adds nothing. `export_script` writes the type, published and
  form fields on `add_parameter`, then the conditions and formulas once
  every parameter is there (with the expression when it overrides its
  formula), the groups' properties and the orders. Comparing two designs
  reports `published`, `type` and `form`.

## The `form` query

The form as data, for the app's form panel, MCP and the CLI alike:

```json
{"query": "form"}
```

```json
{"fields": [ … the published parameters of no group … ],
 "sections": [
   {"group": "Size", "label": "Size", "help": "", "icon": "", "collapsed": false,
    "visible": true,
    "fields": [
      {"name": "Width", "label": "Width", "help": "", "type": "integer",
       "unit": "", "widget": "field", "expression": "2", "value": 2,
       "text": "2", "formula": null, "overridden": false, "driven": false,
       "option": true, "allowed": {"min": 1, "max": 8, "step": 1},
       "restricted_by": [], "visible": true, "warnings": []}],
    "sections": []}],
 "rows": [{"name": "Standard", "designation": "…"}], "row": "Standard",
 "closed": false, "rows_by_options": false, "problems": [], "warnings": []}
```

- Sections and fields come in the groups' order and each group's `order`.
  A section is listed only when a published parameter is in it or in one
  of its subsections.
- `visible` is `visible_when` evaluated (true without one), and false for
  a field whose section is not visible. Hidden fields are listed, so that
  a client can animate them; a client that shows only visible ones reads
  `visible`.
- `allowed` comes from the configurations' `configure` query for an
  option (filtered by the rules, given the options before it): a list of
  `{"value", "text", "label", "picture"}`, or `min`, `max` and `step`. A
  parameter that is not an option answers its own limits the same way.
  Decided in the implementation: a list item also has its `expression`
  (the constant that chooses it), `label` is its text and `picture` `""`
  without one of their own; `min`, `max` and `step` are in mm or rad, null
  where there is no bound, with `min_text`, `max_text` and `step_text` in
  the field's unit. A row's `designation` is null without one. The query
  for a component and for a library's component (places 2 and 3) is
  [below](#inserted-configurable-components).
- `per_occurrence` is the field's own flag (false without it).
- `driven` is true for an expression that is a formula and not the
  parameter's `formula` default: such a field is read-only on the form.
- `rows` and `row` are the configuration rows and the one the
  current values match, when the design has rows. `closed` is *Only these
  rows*; `rows_by_options` (mitcad#2691, owner 29 November 2026) is true
  when the options' values choose the row: a closed table with options
  its rows choose (not only open ones), every row giving each of them a
  value and no two rows the same combination. The form panel then shows
  the row (its designation, else its name) and no chooser of its own; an
  open table's rows are presets ([The form panel in the
  app](#the-form-panel-in-the-app)).
- `warnings` (mitcad#2691) are the warnings of the rules that apply
  (`warn`, [configurations.md](configurations.md#rules)): the values are
  allowed but worth a warning, so they are apart from `problems`. Each is
  `{"rule", "message", "text", "parameters"}` as `configure` gives it.
  Decided to keep it simple: the form lists them all once at the top, and
  a field's own `warnings` are the messages of those whose `when` names
  it (a list of texts; a rule without a `when` is on no field). The form
  panel shows the top list as one Warning notice under the fields, and
  marks each field of a list of its own with the warning's icon and the
  messages as its tooltip.

The form is written with `configure`, which takes any published user
parameter beside the options, and runs the cascade after them: one undo
step, with its `moves` for a notice. `null` resets a driven default (the
`configure` query, which only tries values, refuses it).

The design's own form in other values (mitcad#6708), without changing the
design or computing any geometry:

```json
{"query": "form", "values": {"Width": 3, "Finish": "Gloss", "Hole_D": null}}
```

`values` are as the `configure` command takes them, `null` a formula back.
The answer is the form as that command would leave it: the conditions,
the allowed values, the driven defaults, the warnings and the row in those
values, with the cascade's `moves` and `refused` (the rule that refuses
them, or null; both as `configure` answers them, and only in an answer to
`values`). Refused values are shown as given, without moves, and the
refusal is not repeated in `problems`. What `configure` cannot take (a name
that is not on the form, a formula) is an error here too.

## The form panel in the app

One widget builds the form from the `form` query: a section per group
(a header with its icon and label, collapsible, its help under it), a
control per field by its `widget`, the help as the field's tooltip and a
small help mark, a reset button on an overridden field, the configuration
rows (below), the cascade's notice under them, and
the rules' warnings as a Warning notice under the fields and as a mark on
the fields they are about; one label column for the whole form, and one
width for every control, at most 560 px at the left. An edit
writes `configure` (a slider on release, a field on Enter or leaving it).
It follows [ui-conventions.md](ui-conventions.md).

**Several edits applied together** (mitcad#6708, GitHub
mitcad/Mitcad#1934). In a design that takes long to compute, ten changed
parameters were ten waits. On Edit Parameters' Form tab, the check box
**Update on each change** in the bottom row is on by default and keeps each
edit a command of its own; the choice is remembered. Off, an edit is *held*
(`forms/HeldEdits`):

- The form is asked again with every value held (`form` with `values`
  above), so that hidden fields, allowed values, driven defaults, the
  cascade's moves and the rules' warnings and refusals follow at once,
  while the design is not computed. A text that is no value is refused
  and not held; values a rule refuses stay held, the refusal in the form's
  notice.
- Every field that shows another value than the design has (an edited one,
  one a rule moved, a default that follows) has a dot of the accent color
  at the end of its label and *Not applied: the design has …* in its
  tooltip; the bottom row names the edited ones (*Not applied: Width,
  Finish*). A value typed back to the design's own is no change any more.
- **Apply Changes** sends one `configure` with all of them: one cascade, one
  computation, one undo step, so one Undo takes them all back. When a rule
  or the design refuses them, they stay held and the notice says why.
  **Revert Changes** drops them all.
- Another tab, closing Edit Parameters, turning **Update on each change** on, a
  preset (its values are one update already), Form Properties…, and a
  command that needs the design, saves it or closes it ask first: *Apply
  the changes to N parameters?* with **Apply**, **Discard** and **Cancel**.
  Cancel stays with the edits held, and so does Apply when they are
  refused; the command then does not run. Undo and Redo after Apply do not
  run either: they would take back what was just applied. View commands,
  Preferences and opening another design beside this one ask nothing, nor
  does Search, which keeps the Form tab meanwhile. While a sketch or a
  command is open, nothing can be applied, so its commands ask nothing and
  the edits stay held.
- A change of the design made elsewhere (the Published Parameters card, a
  rename in the Browser, an agent) keeps the edits held, tried on the
  design as it is then; one whose parameter left the form is dropped.

The Published Parameters card, the Configuration bar, Edit Options, Place
Component and Insert from Library keep their own ways, and the parameter
tables commit each cell.

The compact form (the Published Parameters card, Edit Options and Place
Component's cards) keeps its label column to 120 px on a narrow card; at
400 px and wider (a wide Docked card: a Command panel of 480 px gives it
about 418 px) it has the full column's 220 px, so that its sections stay
on their lines (mitcad#5869). Where the longest label beside the widest
control is a little wider than that card, a label or a check box's text
wraps at its words on its line, the control and the row's buttons on its
first line, and no section stacks (mitcad#6341). A **Preset** whose longest
name has no room even beside the wrapped labels has its label above it, alone
(mitcad#6592: the storage bin's on Edit Options, whose fx buttons take the
room).

**The rows** (the owner, 29 November 2026; `forms::RowChoice`):

- **An open table** (Only these rows off): a row is a preset that fills
  in the options. The **Preset** drop-down at the top chooses one
  (`apply_configuration`); a combination of no preset shows **Custom**.
- **A closed table** (Only these rows on) **whose options choose the
  row** (the `form` query's `rows_by_options`): no drop-down. Choosing the
  options chooses the row, whose parameter columns the model applies; the
  row is shown read-only under the fields, its designation, else its name
  (*Drawer front 550 mm*), and nothing while the values are no row.
- **A closed table whose options do not choose the row** (no option its
  rows choose, only open ones; a row that leaves an option out; two rows
  of one combination): the **Row** drop-down, **No row** for a combination
  of none.

The same holds in the Configuration bar and its panel (the configure
query's `rows_by_options`), in Edit Options… and Place Component (the
form), and Derived Component labels its chooser Preset or Row (its panel
offers a closed table's open options only, so the row is chosen there).
Decided to keep it simple: a design without rows shows no chooser, and
Edit Options… without a form (a linked design's options in choosers)
keeps a closed table's Row chooser, as its choosers do not set the row
the component starts from.

Its places:

1. **Edit Parameters**, a Form tab of the design itself beside its table
   (what the user of the design will see); the form properties of a
   parameter or group are edited in Form Properties… from its context menu.
   The Published Parameters card shows it too, and, one card rather than
   two (the owner, 29 November 2026), the Configuration panel of a design
   with options or rows shows it in place of its own choosers of the
   options on it, the Published Parameters card then not shown
   (`tools/ui-configuration-form-test.sh`, both layouts).
2. **An inserted configurable component's options** (Edit Options, a tool
   card from the Browser row's gear or Edit Options…, mitcad#2778).
3. **Place Component** for a configurable library design, where Insert
   from Library leads (mitcad#6923; the form was in Insert from Library's
   window before): the rows as above, the choosers filtered by the rules, a
   preview in the view. Insert from Library shows the form only when Replace
   Component opens it, as no card follows there.
4. **MCP and the CLI**: the `form` query is the same form as data.

Places 2 and 3 read the source design's form with the component's values
(the `form` query's `component`, or `library` and `values`); they follow
mitcad#2695's linked subassembly options.

## Inserted configurable components

A component inserted with options (a library part or a linked design
with `parameters` or `config`: a derived part, or a design linked with its
components, [configurations.md](configurations.md#inserted-components-decision-8))
is one **product** of its source: the source at its version with the
values its user parameters take after the row, the values given and the
cascade. Two components are the same product when they have the same
source (library, component and version, or the same file's text) and the
same values; a value **bound** to the inserting design's parameters is
compared by its expression (whitespace aside), so that a component that
follows `Shelf_W` is never shared with one that has its number now.

- **The form of a component.** `{"query": "form", "component": "Cable
  box"}` (or `"occurrence": "Cable box:2"`, its component) answers the
  source's form ([The `form` query](#the-form-query)) in the component's
  values, and `parameters` (its values as written), `config`, `row`,
  `designation`, `error` and `variants`. A field whose option is bound
  has `bound` true and `parameter` (its expression) and is `driven`; every
  field has `parameter` (its value as written, or null). The edits are
  written with `set_component_parameters` (`parameters` by option; `null`
  gives the row's value back; `true`/`false` for a boolean).
- **The form before inserting.** `{"query": "form", "library": {"id",
  "rev", "component", "config"}, "values": {…}}` answers the same for a
  library's component with the values tried as `insert_component`'s
  `parameters` take them (expressions of this design's parameters or
  constants, a text as `'Shelf A'`, `true`/`false`): the cascade moves
  constants as the insert would (`moves`), a bound value that breaks a
  rule is `refused`, and `library`, `rev` and `component` name what was
  read. Nothing changes; the client keeps the values and inserts with
  them.
- **Reuse.** An insert (`insert_component` with `library` and
  `parameters`, or with `path` and `parameters` or `config`) in the values
  of a component the design has places that component again: its answer
  has `reused` true, and the joints of a mount placement are made on its
  frames. With `name`, only a component of that name is reused, so a name
  of its own makes a new one. Replace Component always makes its own.
- **One occurrence in other values.** `set_component_parameters` changes
  every occurrence of the component in place, as before. With
  `occurrence` it changes that one only: the occurrence moves to the
  component of the new values (one the design has, `reused`, else one made
  as Replace Component makes it, from the library at the component's
  version or from the linked file), keeping its uid, placement and the
  joints on it; a component left without occurrences goes (`removed`).
  The only occurrence of a component with no other in the new values
  changes in place. One undo step, `Change Options of Cable box:2`.
- **Mount frames follow the values.** A derived part's mount frames are
  joint origins on the part's frames (`F7:mount(name)`): where they are
  follows the part at recompute, and after `set_component_parameters` (and
  `update_library_parts`) each takes the frame's values (a grid's `cells`
  and `pitch`) as the source evaluates them in the new values; a frame the
  source has now is added. A design linked with its components reads its
  frames again with the tree.
- **Warnings.** The `configure` query of a component and of a library's
  component answers the rules' `warnings` as the design's own does.
- **Bill of materials.** The parts list counts the occurrences of
  components with options by their source, their values (those kept per
  occurrence left out) and their designation, and by their material as
  before: two components of one source in the same values are one row,
  and a component of other values is a row of its own (a 2x1 and a 1x1
  box of one design are two rows).

## Per-occurrence options

Decided (mitcad#2691): **a value kept per occurrence is kept by a variant
component.** A user parameter of the source with `per_occurrence: true`
(`set_parameter`, a form property; a label's text, a serial number) may
have its own value in each occurrence of an inserted component of the
design:

- `{"cmd": "set_occurrence_parameters", "occurrence": "Cable box:2",
  "parameters": {"Label": "'Shelf A'"}}` takes only the source's
  per-occurrence parameters (another is refused: it is the component's,
  `set_component_parameters`); `null` gives the component's row's value
  back. The occurrence moves, as with `set_component_parameters`'
  `occurrence`, to the **variant** of its component in those values: a
  component of the design in the same values but for the per-occurrence
  ones, one the design has (`reused`) or a new one named after the values
  (`Cable box 60 (Shelf A)`). A component left without occurrences goes.
- **Why a variant.** A per-occurrence value may drive geometry (an
  embossed label, a hole that a flag suppresses): each occurrence with
  its own value then needs its own evaluation of the source, and a
  variant is exactly that, with everything a component has (its bodies,
  frames, materials, joints, undo, the file) and no new mechanism. Values
  that reach only texts would need less, but one rule for both keeps it
  simple, and occurrences with the same values share one variant.
- **One component to the user.** The variants of a component are one
  component to the user: `set_component_parameters` without `occurrence`
  changes the shared options of all of them, each keeping its own
  per-occurrence values (a per-occurrence option given there is set in all
  of them, and those then in the same values merge into one); the parts
  list counts them in one row when their designation is the same; the
  `form` query, `library_parts` and `parts_list` give a component's
  `variants`, so that the Browser can show them as one entry. The form
  marks a per-occurrence field `per_occurrence`; the form panel writes it
  with `set_occurrence_parameters` for the occurrence picked.
- A per-occurrence value should drive only what differs per occurrence:
  a user parameter that follows it (`Label_len = len(Label)`) makes the
  variants different products, which then count apart.
- **Names follow the values** (decided in the implementation). A name the
  model gave a component with options follows its values when they
  change: a library part's designation, else its source's name, and a
  variant's per-occurrence values after it (`Cable box 60 (Shelf A)` with
  Width 80 becomes `Cable box 80 (Shelf A)`, also with a free name's
  ` (k)`). `set_component_parameters` renames the component and each
  variant so; an occurrence moved alone to other values gives its new
  component the name of those. A name the user typed stays.
- **The Browser** shows a component with variants as one entry: among the
  occurrences of one folder (or of none), the family's occurrences, when
  two or more are there, go under one row named after it (the `components`
  query's `variants.name`: its first component's name without its
  per-occurrence values), where the first of them is, open when it first
  shows, its name followed by how many are under it (`Cable box 60 · 3`).
  Each occurrence's row, there or alone, is named after the family with
  its number among the family's occurrences of its parent while it keeps
  the name MitCad gave it (a name the user gave stays), and shows its
  component's per-occurrence values after the name and in its tooltip
  (`Cable box 60:2 — Label = Shelf A`); a rename in place renames the
  component and leaves the values out. The family's row has no eye, no
  Activate button and no commands of its own; its occurrences' rows keep
  theirs. A family has one color, its first component's, for every variant
  ([Browser variants](ui-reference/components.md)). The `components` query gives each such component
  `per_occurrence` ({parameter: text}) and, with variants, `variants`
  (`name`, `components`: the family in the design's order).
- **A design not saved yet** has no folder for relative link paths: an
  insert of a linked design with `base` records its path against that
  folder, and the model keeps the folder for that path while the design
  has none (runtime only), so that an occurrence moved to other values
  (and Update Link) reads the file where the insert did.

### Places 2 and 3 in the app

Decided in the implementation (the app's side; `app/library/ComponentForm.*`,
app/COMMANDS.md "Forms of inserted components"):

- **One panel, its edits tried.** Both places show the same form panel as
  the Form tab, but an edit there is tried first: the owner keeps the
  values and asks the form again with them. Place Component changes
  nothing in the design until Place. Edit Options is a tool card since
  mitcad#2778: what a try gives is applied as the card's preview, so that
  the view shows it, and OK keeps it as one undo step (as before
  mitcad#2691) while Cancel takes it back; the form's queries read the
  design without the preview. Place Component's card shows the inserted
  design's form too, starting from the picker's values, and its preview
  follows each try. A refused try is said in the panel's notice and taken
  back.
- **Edit Options…** asks `{"query": "form", "component": <uid>}`, then
  with `parameters` (the component's option expressions as they would be:
  its own, the values tried as constants of their fields, the bindings),
  `config` (another row chosen in the Preset or Row drop-down: the
  constants go, the bindings stay, as with mitcad#2695's row; with a
  closed table whose options choose the row, the row they chose, so that
  the component takes its parameter columns, `componentform::followRow`)
  and `occurrence` (only when the
  form has per-occurrence fields), as `configure` with `component` takes
  them. A design whose form has no fields (an older library part) keeps
  the choosers and expression fields.
- **The fx affordance.** The form panel offers an fx button on the fields
  its owner chooses (Edit Options…: the options, not the per-occurrence
  ones nor those the source drives); a bound field shows its expression
  in the bound style, typed in with the parameter suggestions. A formula
  binds the option to the parent's parameters, a constant chooses it,
  empty drops it (the row's value holds). The Form tab has no fx.
- **OK** sends what changed: `set_component_parameters` with the options
  whose expression changed (null for one dropped) and `config`; with
  several occurrences and **Only Cable box:1** (the occurrence by its
  Browser name) chosen, its
  `occurrence`. The per-occurrence fields' edits go to
  `set_occurrence_parameters` for the occurrence the dialog was opened on,
  in the same undo step; the form shows those fields under a heading of
  their own at its end that names that occurrence, **This occurrence
  (Cable box:1)**, whatever the scope chosen.
- **Place Component** asks `{"query": "form", "library": {"id",
  "rev", "component", "config"?}, "values": {…}}` on the open design's
  model; the Preset or Row drop-down sets `library.config` and clears the
  values.
  Place sends `insert_component` with the values as `parameters`
  (constants of their fields) and `library.config` the row they match,
  else the row chosen. When the answer says `reused`, the status line says
  that another occurrence of the existing component was placed. The view
  previews the configured design (`mount_preview`).

## Not in scope here

The other generic items of mitcad#2691 (mount frames by expression,
structured table rows, splitting a body for the print bed) have their own
sections in the ticket and their own notes.

## Commands and queries in brief

(Moved here from the API reference, which was at the gate's size limit.)

The form of a configurable design: its published user parameters as fields
in sections that are the parameter groups. The design note
this note has the whole design and the `form` query's JSON.

- **Types**: `type` is `number`, `integer` (unitless, an implicit step of
  1), `boolean` (unitless, the implicit values 0 and 1), `choice` (needs
  `values`) or `text`; set with `add_parameter`/`set_parameter` (`null`:
  derived from the unit and values again), refused with the reason when it
  does not fit (`Holes is in mm: a boolean has no unit.`). A boolean takes
  JSON `true`/`false` in `set_parameter`'s `value` and in `configure`.
- **Published**: `published` (`true`, `false`, `null`: as its group; a
  group's own flag follows its parent's; the top level is not). Only user
  parameters; `favorite` is another name of it, and a file's `favorite`
  opens as `published`. `parameters` answers `favorite` and `published`
  (its own or its group's) and `published_own`.
- **Form fields**: `label`, `help`, `widget` (`field`, `slider` with min
  and max, `checkbox`, `dropdown`, `pictures`), `value_labels` and
  `value_pictures` (`{"'flat'": "Flat face"}`, by value), `visible_when` (a
  condition), `formula` (the default expression: without `value` or
  `expression` it becomes the expression; another expression overrides it,
  `overridden`; `"reset": true` puts it back). `null` or `""` clears one;
  one that does not fit, a condition that gives a text and a formula of
  itself are refused. Renames rewrite conditions and formulas, and what
  they use cannot be deleted (`used_by`). `set_parameter`'s parts are one
  undo step named as the first (`Publish Width`, `Edit Form of Width`,
  `Reset Wall to its Formula`). `per_occurrence` (`true`/`false`) keeps a
  user parameter per occurrence of an inserted component
  ([Per-occurrence options](#per-occurrence-options)).
- **Groups**: `set_parameter_group_properties` (`label`, `help`, `icon`,
  `collapsed`, `visible_when`, `published`, `order`: its own parameters in
  form order) and `order_parameter_group` (`""` the top level;
  `parameters`, `subgroups`), each one undo step that recomputes nothing;
  a rename keeps them, a delete drops them; `parameter_groups` answers
  them.
- **`form` query**: `fields` (published parameters of no group),
  `sections` (`group`, `label`, `help`, `icon`, `collapsed`, `visible`,
  `fields`, `sections`) in the groups' order, `rows`, `row`, `problems`,
  `warnings` (the rules' `warn`, each `{rule, message, text, parameters}`). A
  field: `name`, `label`, `help`, `type`, `unit`, `widget`, `expression`,
  `value`, `text`, `formula`, `overridden`, `driven` (a formula that is not
  its default: read-only), `option`, `allowed` (a list of `{value, text,
  expression, label, picture}`, or `{min, max, step}` with their `_text`; an
  option's as `configure` allows it), `restricted_by`, `visible`,
  `warnings` (the messages of the rule warnings whose `when` names it),
  `per_occurrence`. Hidden fields and sections are listed with `visible`
  false. With `values` alone (mitcad#6708): the design's own form in those
  values, with `moves` and `refused`; nothing changes. With `component` (or
  `occurrence`), or `library` and `values`:
  the source's form in those values ([Inserted configurable
  components](#inserted-configurable-components)).
- **Inserted components**: `insert_component` answers `reused`;
  `set_component_parameters` takes `occurrence`; `set_occurrence_parameters`
  (`occurrence`, `parameters`) sets per-occurrence values.
- **`configure`** takes published parameters beside the options, `null` for
  a formula back; one undo step, the cascade after it; its `warnings` are
  the rules' warnings after it (the query's too). An option by formula
  is driven; an overridden one is a constant the cascade may move.
- **The file** keeps `type` when set, `published` when its own flag is
  set, the form fields, and `parameter_group_properties` by path.
  `export_script` writes them all.

Code: `core/model-leaves/src/parameter_forms.rs`,
`core/model/src/document/parameter_forms.rs`,
`core/model/src/document/component_reuse.rs` (inserted components),
`core/model/src/document/configurations.rs` (`form_trying`),
`core/model-api/src/parameter_forms.rs`. Tests:
`core/model-tests/api/src/parameter_forms_tests.rs`,
`core/model-tests/links/src/component_reuse_tests.rs`.
