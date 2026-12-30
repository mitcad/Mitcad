<!-- SPDX-License-Identifier: MIT -->
# Wing Structure's parts and Wing Parts (mitcad#7785)

What a wing has round its ribs and spars, in the panel of
`solid.wing_structure` ([wing-structure.md](wing-structure.md)): edge stock,
skins, lightening openings, joints and control surfaces; and the command that
lists, writes and nests what the structure is cut from. The fields, the query
and the commands are in
[the API reference](../../core/model-api/src/reference/solid-features.md#wing-edges-skins-joints),
the geometry in [docs/wings.md](../../docs/wings.md).

**The files** in `app/commands/`:

- `WingStructureParts.hpp`, `.cpp`: `WingStructureParts`, a member of
  `WingStructurePanel`: the five lists, their inputs and their actions.
- `WingStructurePartsDefinition.cpp`: the lists written into the definition
  and loaded back.
- `WingStructureRows.hpp`: what the inputs of the ribs, the spars and the
  parts share.

**The lists.** Each is rows edited one at a time, with a table and Add,
Duplicate and Remove under it, as the spars' is. An input starts with its
list's word:

| List | Ids | Inputs | Mark |
| --- | --- | --- | --- |
| `edges` | e1 | `edge_` | E1 |
| `skins` | k1 | `cover_` | K1 |
| `lightening` | l1 | `light_` | L1 |
| `joints` | j1 | `joint_` | J1 |
| `controls` | c1 | `control_`, hinges `control_hinge_` | C1 |

`skin_upper` and `skin_lower` are the ribs' allowances and older than the
skins, so the skins' word is `cover_`.

- The sections are folded while their list is empty, so the panel of a
  structure of ribs and spars has five more headings and nothing else.
- A section's type shows its own sizes only. The others keep what was typed
  while the panel is open and are not written.
- A new entry fits what is there: the second edge stock is on the trailing
  edge, a joint is at the first place between two panels without one, a
  control surface is in the outer panel, a skin's limit At a Spar takes the
  first spar.
- A removed rib group goes from the openings' groups and whole ribs, removed
  openings go from the single ribs' own openings.
- A choice that says no more than the definition means without it is left
  out, unless the stored entry has it (`<word>given`). A rib group's stored
  `grain` of `chord` is left out, as it means the same.
- A sketch profile has to be in the wing's own component; one from another is
  refused with that reason (`WingStructurePaths::refusesProfile`).

**What is told of a part.** A refusal's `parts` (else its `spars`) names the
entry: the note starts with its mark and name, and the row is selected once.
A finding's `parts` do the same for its line, beside its rib and spars, and
choosing the line highlights the part.

**View** has Without Skins once there is a skin. It hides the skins' bodies in
the preview and changes nothing that OK makes.

**Logged**, beside the lines of [wing-structure.md](wing-structure.md): `Wing
Structure parts: 1 edge stock, 1 joints; 3 bodies, 0 openings` after each
check of a structure that has any, and `Wing Structure highlighted part:e1: 8
lines`.

## Wing Parts

`solid.wing_parts` (Solid › Create, after Wing Structure) opens a dialog on
the structure that is selected, else the design's first; without one a hint
says to make it first. `app/files/WingPartsDialog.hpp`, `.cpp` is the dialog
and knows no model: it asks a `WingPartsHost`. `MainWindowWingParts.cpp` is
that host.

- The list is the query `wing_production`, read when the dialog opens and when
  another structure is chosen. Nothing is kept.
- Export is `export_wing_production`. It is asked without `replace` first; the
  model refuses before it writes anything when a file is there. The dialog
  then looks in the folder for the files by the names the model gives them,
  warns that they are lost and Undo does not bring them back, and repeats the
  command with `replace` after Replace. Cancel is the default and writes
  nothing. A refusal without such a file is shown as it is.
  Files of parts that are gone stay, and the model's warning names them.
- With an empty Folder a hint asks for one, and Export is off with the reason
  in its tooltip.
- Nest… asks for the sheets and runs `nest_wing_production`, one undo step.
  The sizes typed are offered again until MitCad closes; they are no setting.
- In a design that is open read-only the list and Export work, and Nest… is
  off with the reason in its tooltip.
- Lengths are in the design's unit, rounded to a hundredth of a millimeter.

**Logged**: `Wing Parts listed: 18 parts, 3 sheets, 5 stock, 1 left out`, a
`Wing Parts part: K1-P1-L, Sheet 1 mm, STEP` for each, `Wing Parts exported:
19 files, 0 stale`, `Wing Parts not exported: canceled` (or why), and `Wing
Parts nested: 3 nests, 4 sheets, 0 warnings, 0 removed`.

**Tests**: `app/tests/wing_structure_parts.cpp`,
`app/tests/wing_parts_dialog.cpp`; `tools/ui-wing-production-test.sh` with
`tools/ui-scripts/wing-production.mitcad-ui` (Floating: made, canceled,
listed, written, nested, undone, saved and opened) and
`wing-production-edit.mitcad-ui` (Docked: stored ones edited and undone), and
their twins `app.ui-windows-wing-production` and
`app.ui-macos-wing-production`.
