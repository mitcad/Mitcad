<!-- SPDX-License-Identifier: MIT -->
# Stock Material and a material's Machining (mitcad#7215)

A CAM setup's stock is a material of the design. What it means, the speeds
and the designs of before: `docs/cam.md`, "The stock's material"; the
commands: [CAM: the stock is a material of the
design](../../core/model-api/src/reference/manufacturing.md#cam-the-stock-is-a-material-of-the-design).

## New Setup and Edit Setup

**Stock Material** (`stock_material`, on a mill) is a choice with the Material
tool's picker (`withChoicePicker`, swatches with `withChoiceImages`). Its
values are texts of the panel only (`app/cam/CamStockMaterials.hpp`):

| Value | Row |
|---|---|
| empty | **Not given**, first: clears the material (`null`, in a new setup too) |
| `from_body` | **From Body (Aluminum)**; **From Body** without a material, and while Not given is chosen |
| `design/<id>`, `mitcad/<id>`, `user/<id>`, `project/<id>` | the machined materials under their places' headings; the list of the machine's kind in the shop's cutting data first, under *Your shop's materials for mills* or *… for routers* |

- Materials without a cutting group are left out of the picker (glass, a
  material whose Machining is Not Set); From Body may still give one, with its
  warning.
- **The note under it** (`stock_material_note`) is one line of the model's
  `stock_material_now` (`cam::stockLine`), its warning in the warning's box,
  and a button for what helps: **From Body**, or **Set Cutting Values…**, which
  opens Material Library on the material (`editMaterialsOn`) while the panel
  stays open and reads the material again when that closes.
- **The start of a new setup** is asked of the model (`cam_setup_work`) each
  time the bodies, the fixtures, the stock or the machine change, until the
  user picks one (`stock_material_picked`). The made default comes only where
  the model has none.
- A library's material goes with the command as `library` and `project`; the
  model copies it in within the same undo step.
- Logs: `CAM setup panel: stock material from_body`, `CAM setup panel: stock
  material mitcad/steel_1040 picked`, `… not_given picked`, and the note as every note's:
  `Panel New Setup note stock_material_note: Steel 1040, picked by hand [From
  Body] (warning: The stock is Steel 1040, but the body is Titanium.)`.

**The Browser** marks a setup with such a warning in the warning's color with
the text in its tooltip; logged `Browser CAM stock material: Setup 1 (The body
has no material. …)` or `none`, written when it changes.

**A milling operation's Feeds and speeds** picks its material for Calculate…
with the same picker; it starts with the setup's.

## Material Library: Machining

The **Machining** group stands beside Mechanical and Thermal in the General tab
(`MachiningBox`, `app/print/MachiningProperties.cpp`): **Cuts Like**
(`machiningGroup`: Not Set, then the cutting groups by name) and nine numbers
(`machining_<key>`), shown once a group is chosen or the material has one of
them. An empty number's placeholder says what applies and from where: `120
from your shop`, `300 from MitCad`. The units are m/min and mm, or ft/min and
in in a design in inches or feet; the stored values stay metric. A built-in
material shows its values read only.

Logged when it changes: `Material machining: Aluminum 6061: carbide_vc 120
m/min | carbide_fz10 (0.07 from MitCad) mm | …`; the fields' places with the
window's others, `Materials machining group at x,y`.

## Where the cutting groups are named

Only where a value holds for every material of a group: Material Library's Cuts
Like, the CNC libraries' **Cutting Data** tab, Edit Tool's **Speeds per Cutting
Group** (with a row for each material of the design that has numbers of its
own) and its calculator's **Cutting Group**. The names are
`cuttingGroupName` (`app/cam/CuttingGroups.cpp`), in the interface language.
Everything else (setup, operation, setup sheet, Simulate, Make Hole Operations,
messages) names the design's material.

## Tests

`app/tests/cam_stock_materials.cpp` (the rows, values and lines),
`app/tests/cam_stock.cpp` (Simulate's looks), and one input script for the
three platforms, `tools/ui-scripts/cam-stock-material.mitcad-ui`, in the
Floating and the Docked layout: `tools/ui-cam-stock-material-test.sh`,
`app.ui-windows-cam-stock-material`, `app.ui-macos-cam-stock-material`.
Pictures: `tools/ui-cam-stock-material-look.sh <dir>`.
