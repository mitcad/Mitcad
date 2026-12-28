<!-- SPDX-License-Identifier: MIT -->
# Table Pattern

A `table_pattern` feature (mitcad#2691,
`core/model/src/features/table_pattern.rs`) repeats features once per row
of a design table ([table lookups](table-lookups.md)), each copy at the
row's place **and built with the row's own values**. A drawer organizer
keeps its compartments in a table `X, Y, W, H, Label`; a panel its
cut-outs in `X, Y, D`. Adding a row adds a compartment; changing a row's
width changes that compartment only.

The other patterns repeat identical (or uniformly scaled) copies; design
tables otherwise only feed lookups in parameter expressions.

## Definition

```json
{"type": "table_pattern",
 "objects": {"type": "features", "features": ["F4"]},
 "table": "Pockets",
 "placement": {"x": "X", "y": "Y", "angle": "A",
               "plane": "XY", "anchor": {"point": [0, 0, 0]}},
 "variables": {"W": "Pocket_W", "H": "Pocket_H"},
 "suppressed_elements": [2]}
```

| Field | Meaning |
| --- | --- |
| `objects` | Features (each copy built again with its row's values) or bodies (copied as they are, no `variables`), as a [pattern](../core/model-api/src/reference/solid-features.md#patterns)'s. Patterns of features among them place their copies as for the other patterns. |
| `table` | The name of a table of the design. |
| `placement.x`, `placement.y` | Columns of the places along the frame's x and y axes: lengths, or plain numbers in the design's length unit. Omitted: 0. |
| `placement.angle` | Column of a turn of the copy about the frame's normal at its place: angles, or plain numbers in degrees. Omitted: none. |
| `placement.plane` | The frame: an origin plane, a construction plane, a planar face or a fixed plane (as a sketch's or a mirror's plane). |
| `placement.sketch` | Or a sketch, whose frame (its origin and axes, its placement included) is the frame. Neither: the component's XY plane. |
| `placement.anchor` | The point of the originals that is put on each row's place, as Pattern at Points' anchor. Omitted: the frame's origin, so the original stands at the row (0, 0). |
| `variables` | Column → parameter. Each copy is built with these parameters set to its row's cells (a cell in the column's unit; a plain number in the parameter's unit; a text cell sets a text parameter; a boolean parameter takes 0 and 1, or the texts true and false), every other parameter as in the design. |
| `suppressed_elements` | Rows left out, by number (from 1). |
| `combine`, `combine_any` | Of bodies (mitcad#5483): each row's copy joined to its original where they touch, as a rectangular pattern's; the panel's Operation Join. A row added to the table is joined too. |

Element k is row k (from 1); element 0 is the original, which stays where
it is. The copies' faces are named `<pattern>:inst<k>(<face>)`, so a later
feature that names a row's copy (a fillet on a pocket's edge) keeps it while
other rows change. Inserting a row in the middle renumbers the rows after
it, as inserting an element of a pattern does.

**The original.** The pattern adds copies; the original feature stays. To
make the table the only source, let the original be row 1: its parameters
look row 1 up (`Pocket_W = INDEX(Pockets.W; 1)`), it stands at row 1's
place, and `"suppressed_elements": [1]` leaves out row 1's copy.

## How a copy is built

For each row the parameters are cloned and the row's cells set
(`Parameters::set_value`, or the text as an expression); the parameters
that depend on them are evaluated again. The sketches the features take
their profiles from (those of patterns among the features too) that use a
changed parameter are solved again with them. The features' tools are then
built again in the copy's place in that context: the patterns' Adjust
(`Evaluate::placed_tool`), with the context's `rebuild_tools`, which makes
an extrusion by distances build its tool again rather than move the
original's. The tools are combined with the bodies by the features'
operations, as a pattern does. No geometry is changed in place and no new
kernel operation is used.

What the copies read is recorded as the pattern's own reads with the
design's values (its parameters, its sketches) and the table's fingerprint
(`Read::Table`), so the pattern is evaluated again when the table, a
variable's parameter, a sketch or the features change.

A row's values can also come from other tables: with a column that sets
`Size`, the parameter `Head = XLOOKUP(Size; Screws.Size; Screws.dk)` is
worked out again for each row. The tables that the variables' parameters
and the parameters depending on them look values up in are read too, and so
are the other parameters those name (mitcad#6721). A changed cell of
`Screws` (an edit, an import of its CSV) then evaluates the pattern again in
the undo step of the table's edit, also when only a row uses the cell and
the design's own `Head` stays: the copies' sizes, the features their
conditions leave out, and the rows whose key the table lacked follow it. An
edit of a table that no row's values come from does not.

How a parameter is worked out counts as well as its value (mitcad#6729).
With Size 10 mm in the design, `Width = Size * 2` changed to
`Width = Size + 10 mm` keeps the design's 20 mm, but a row with Size 15 mm
goes from 30 to 25 mm. For every parameter that the copies take, and those
its value comes from, the pattern reads the formula by which it follows the
variables' parameters (`Read::Formula`: its expression, limits and unit
without the parameters' names, and the parameters they name), or that it
follows none of them. An edit of an expression or a limit that changes one
of these evaluates the pattern again in the edit's undo step, also when no
value of the design changes (`history_reuse::copies_follow_edit`): a
parameter's new formula, and a parameter that starts or stops following a
variable. A rename does not, nor does an edit of an expression that no
copy's values come from, unless it changes a body before the pattern: the
pattern takes in all of its component's, which its copies could reach.
Patterns with
[parameter steps](../core/model-api/src/reference/solid-features.md#pattern-increments-boundary-and-overrides)
read the same of the parameters they step, tables included.

Features that can build their tool again: extrusions (from sketches or
from a body's face), holes (their positions where the row's values put
them, their diameters, depths and counterbores the row's: a panel's
cut-outs `X, Y, D`), revolutions of sketch profiles by angles (the
profile and the axis as the row's values give them), boxes, cylinders and
the other primitives placed on a plane, ribs and webs. Holes and
revolutions rebuild only for a table pattern's rows; the other patterns
move their finished tools as before. Others (sweeps, lofts, a revolution
up to an object or of a face, holes and revolutions with a cut scope) are
moved as they are; when a row changes a value they use, a warning says
that their copies keep the original's sizes.

A hole callout on a row's copy of a hole writes the row's sizes: the values
are read again from the table and the design's parameters
(`table_pattern::row_parameters`, `Document::copied_hole`), so nothing more
is kept with the pattern's result. The `threads` query reads a tapped
hole's thread on the copy from the same values, and lists a cosmetic Thread
feature on each copy of it, or of its body, but for the rows whose values
leave the thread out (`document/copied_holes.rs`, `carry_thread`). A Thread
feature patterned alone is listed on the faces at the rows' places, which
the pattern keeps with its result (`placed_threads`).

## Rows that leave features out

A row can leave some of the copied features out of its copy. Each
feature's own suppression condition (`suppressed_when`, the feature's
Suppress When, a
[binding](configurations.md#bindings-appearance-material-suppression-visibility))
is evaluated with the row's values, so a condition on a parameter that a
column sets follows the row.

A compartment tray keeps its compartments in a table
`X, Y, W, H, Label, Scoop`, where `Label` and `Scoop` are columns of 0 and
1. Each compartment gets a pocket; a label shelf only where Label is 1 and
a scoop only where Scoop is 1:

- the boolean parameters `Has_label` and `Has_scoop`;
- the label shelf suppressed when `not(Has_label)`, the scoop when
  `not(Has_scoop)`;
- the pattern of the pocket, the shelf and the scoop with
  `"variables": {"W": "Pocket_W", "H": "Pocket_H", "Label": "Has_label",
  "Scoop": "Has_scoop"}`.

Rules:

- **The original keeps the design's value.** The features outside the
  pattern are suppressed or built by the design's own parameters
  (`Has_scoop` as the design sets it); only the copies follow their rows.
  A row whose condition does not hold builds its copy also where the
  design suppresses the original (its tool is built again at the row's
  place); a feature that cannot build its tool again, and a fillet, a
  chamfer, a pattern or a sheet metal feature, whose copies are made from
  the original's result, has no copy then, and the row's warning says so.
- **Suppressed outright** (no condition), a feature is in no copy; not
  suppressed and without a condition, it is in every copy.
- A condition that gives no value with a row's values (a parameter it
  names is gone, it gives a text) leaves that copy as the design has the
  feature, with a warning.
- **Boolean columns.** A boolean parameter takes a column of plain numbers
  0 and 1, or a text column of `true` and `false` (in any letter case). Any
  other cell (`2`, `maybe`) makes no copy of its row and says so:
  `row 2 (…) makes no copy: its Scoop cell is maybe: Has_scoop is a
  boolean, 0 or 1 (true or false)`.
- **Faces.** A left-out copy's faces are simply not there; the other
  copies keep their names (`<pattern>:inst<k>(<face>)`), so a later
  feature on another row's copy stays. A later feature that names a face
  or an edge of a copy a row now leaves out fails as for any missing
  reference, and works again when the row builds the copy again.
- Within a pattern of features among the objects, a row that leaves out
  the inner pattern leaves out the copies the inner pattern made, and one
  that leaves out a feature leaves out all its copies.
- Rows that leave out some copies of sheet metal features (but not all)
  are not supported yet: the pattern says so.
- The conditions are read as the pattern's own reads (`Read::Condition`,
  with the parameters they name), so editing a condition evaluates the
  pattern again.
- A condition can read a table itself, also another one than the pattern's:
  `Pocket_W < INDEX(Limits.Value; 1)`. That table is read too
  (`Read::Table`), so a changed cell of it evaluates the pattern again in
  the undo step of the table's edit, also when the condition gives the
  design the same value as before (mitcad#6715).

## Rows that make no copy

Each is a warning on the pattern, which otherwise succeeds:

- `row 3 is empty: it makes no copy`;
- `row 2 (200 mm) makes no copy: its W cell is empty` (a place's or a
  variable's cell);
- `row 2 (…) makes no copy: Pocket_W: …` (a value its parameter refuses,
  or a parameter that depends on it fails);
- `row 2 (…) makes no copy: its Scoop cell is 2: Has_scoop is a boolean,
  0 or 1 (true or false)`;
- `row 2 (…) makes no copy: Sketch2: …` (its sketch does not solve), or the
  feature's own error building the copy's tool;
- `table Pockets has no rows: the pattern makes no copies`.

The pattern fails when its table or one of its columns does not exist,
when a column holds the wrong kind of values (texts for a place, lengths
for an angle parameter), or when a variable names a parameter a sketch
measures.

## Frames for components

A frame `row<k>` at each copy's place (its origin the row's place, its x
axis the frame's turned by the row's angle, its z the frame's normal) is a
mount frame of the pattern: a joint origin placed by
`{"mount": "F9:mount(row2)"}` follows row 2, so a component (a label
holder, a divider) placed by it follows the row. Rows count from 1; a
name that is no row's (`row0`, `end`) is refused. A row that is not in the
table, is left out or has no place (an empty row, cells that do not fit)
has no frame, which the joint origin on it then says.

## The table and its users

- `tables`' `used_by` and `delete_table` name the table patterns that read
  a table: a table in use is not deleted.
- `set_table` that would remove a column a table pattern reads is refused,
  as for parameters; an edit recomputes the patterns that read the table.
- `rename_table` and `rename_table_column` rewrite the patterns'
  `table`, places' columns and `variables`.
- Variables are parameters of the feature (`parameters`' users, renames
  and deletes treat them as any feature's).
- Save, open and undo keep the definition as it is.

## Not yet

- Patterns and mirrors of a table pattern (it is not one of their
  objects).
- Sweeps, lofts and features with a cut scope built again with a row's
  values.
- A table picked by rows of a configuration.

Tests: `core/model-tests/features-patterns/src/table_pattern_tests.rs` (a
tray's pockets, blocks of the rows' sizes, a plate's holes of the rows'
diameters, a revolution of the row's radius, a joint origin on a row's
frame) and
`table_pattern_rows_tests.rs` (a compartment tray's scoops by a 0/1 and a
true/false column, the original by the design's value, a fillet on a
left-out copy, the file).
