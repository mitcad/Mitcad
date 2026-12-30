# Configurable designs

<!-- SPDX-License-Identifier: MIT -->

A configurable design is one design that stands for a family: a user
picks a few values on a form (Width, Holes, Finish) and the model follows.
Build it so that the person who uses it sees a short form and never needs
the timeline, and so that you can configure it again with `model_command`
alone. The commands and fields are in the reference (`model_reference`
with section "Parameter forms", "Configurations", "Options of inserted
components", "Mount frames").

## Parameters first

- Make every size that matters a **user parameter** before the features
  that use it, and drive the features' dimensions with them. A form shows
  user parameters only: a feature's dimension reaches it through the
  parameter that drives it.
- Give each parameter a **type** when the unit does not say it:
  `integer` for counts (`Cols`), `boolean` for on/off (`Holes`), `choice`
  for a fixed list (`values`), `text` for a label. Booleans are truth
  values in expressions: `if(Holes; 5 mm; 0 mm)`,
  `suppress_feature` with `"expression": "not(Holes)"`.
- **Derived sizes are formulas**, not options: `Inner_W = Width - 2 *
  Wall`. Keep them unpublished helpers.
- A size with a good rule but a user override is a **driven default**:
  `set_parameter` with `formula` (`if(Height > 60 mm; 2 mm; 1.2 mm)`).
  A value typed later overrides it; `"reset": true` (or `configure` with
  `null`) brings the formula back.
- Put limits on what the user may type (`min`, `max`, `step`, `values`),
  and **rules** in the configurations where one option limits another
  (`set_configurations`). Rules only narrow; computed values come from
  expressions.

## The form

- **Groups are the sections**: `set_parameter_group` puts parameters in a
  group (`Size`, `Holes`, `Size/Advanced`).
- **Publish** what the user sets: `set_parameter` `"published": true`, or
  `set_parameter_group_properties` `"published": true` for a whole group.
  Everything else stays internal.
- Give fields a `label` and a one-line `help`; give choices
  `value_labels`; hide what does not apply with `visible_when`
  (`Hole_D` only while `Holes`), on a parameter or a whole group.
- Order fields with `order_parameter_group`.
- Check the result with `model_query {"query": "form"}`: it is exactly
  what the user will see, with each field's allowed values after the
  rules.
- Saved **rows** (`set_configurations` rows) are named starting points; a
  row's designation pattern (`Box {Width}x{Depth}`) names each
  combination in the bill of materials.

## Repeating by values

- Counts that follow options: patterns whose `quantity` is an expression
  (`Cols`), with copies identical.
- Copies whose sizes differ per copy: a design **table** (rows of `X`,
  `Y`, `W`, `H`) and a `table_pattern` whose `variables` bind columns to
  parameters; adding a row adds a copy.
- Placing other components on a grid: a joint origin's **mount frame**
  (`kind` `grid`) whose `pitch` and `cells` are expressions (`["Cols";
  "Rows"]`), so the grid follows the options.

## Using a configurable design

- Find it with the `installed_libraries` query and `search` (each library's `id` and
  newest `rev`, its components, which are configurable, their rows).
- Insert it with `insert_component`, its `library`
  (`{"id", "rev", "component"}` of a library installed in MitCad; `rev`
  left out is the newest installed) and `parameters`
  (`{"Width": "120 mm", "Holes": true}`). Through
  MCP only an installed library is read: nothing is fetched and no design
  file is read, and a library that is not installed is refused; ask the
  user to install it in MitCad. Values may be expressions of the parent
  design's parameters so that the inserted component follows the parent.
  The answer's `moves` lists the values the rules changed, `refused` what
  they refused.
- Read its options before inserting it with the `configure` query and the
  same `library` (`values` to try); after it, with its `component`, or
  the source's `form`.
- Its form before inserting: `form` with `library` and `values` (as
  `insert_component`'s `parameters`); after it: `form` with `component`.
- Inserting it again in the same values places the same component
  (`reused` in the answer); other values make another component.
- Change it later with `set_component_parameters`; with `occurrence` only
  that occurrence changes, moving to the component of the new values.
- A value each occurrence keeps of its own (a label's text): mark the
  parameter `per_occurrence` in the design, and set it with
  `set_occurrence_parameters`.
- Place it on another design's mount frame with `insert_component`'s
  `mount`; the `mount_preview` query with the same fields shows the
  placement first. When it has several ends and you do not know which goes
  there, give `"frame_choice": "fit"` instead of `frame`: the answer says
  which end it took and why.
- A large printed result can be cut for the printer with
  `split_for_bed` ([3d-printing](3d-printing.md)).

## Check before handing it over

- Every published field changes the model as its label says: set each to
  its limits with `configure` and look (`ui_screenshot`, or `bodies` and
  `measure`).
- No field is published that only a modeler understands.
- The `check_rules` query reports no rule that never applies and no
  combination the cascade cannot repair.
