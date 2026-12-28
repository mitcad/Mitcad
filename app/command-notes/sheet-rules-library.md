<!-- SPDX-License-Identifier: MIT -->
# Sheet Rules Library (mitcad#6984)

GitHub mitcad/Mitcad#1968. Sheet rules kept in libraries, picked in the
sheet commands. The model, its item files, commands and queries:
[The Sheet Rules Library](../../core/model-api/src/reference/sheet-metal.md#the-sheet-rules-library).

## The window

**Tools › Libraries › Sheet Rules Library…** (`tools.sheet_rules_library`,
after Thread Library…; Sheet Rules *L*ibrary… in the menu) opens one window
(`app/files/SheetRulesLibraryDialog.cpp`): a search and a tree of the places
This design, This project (in a project), My library and Built-in, each with
its count, its rules grouped by category. The columns: Name, Thickness, Bend
Radius, Allowance, Material, Version, Status (where a design's rules came
from, a newer version, or read only; built-in rows have a lock).

- **New…** and **Import…** go to the selected place, or ask for it by a menu
  when it is not one that can be written; **Duplicate** likewise for a
  built-in rule. **Copy to ▾** lists the other places.
- **Edit…** opens the form (`app/files/SheetRulesForm.cpp`), on a design's
  rules the panel Edit Sheet Rules. **Rename…** (F2) asks for the name.
  Neither is enabled for a built-in rule.
- The form has a field for every value of `SheetRulesDef` (the ones the
  chosen allowance and process use), Category (with the categories in use as
  suggestions) and Material. A bend table is edited as rows and read from or
  written to a CSV file; the item keeps the rows. The corner relief's depth
  is kept but has no field, as in the Sheet Rules panel: no geometry uses it.
- Selecting a design's rules with a newer version asks once **Use the
  Changes** or **Keep This Design's Settings**. *Newer library rules for this
  design* lists them all with **Update**, **Update All** and **Keep These**.
- Every change is a `sheet_rules_library.*` model command, one undo step; the
  window reads the folders again after each.

## In the sheet commands

**Rules** of Face, Convert to Sheet Metal, Lofted Flange, Contour Roll,
Contour Flange and Bump Bending lists New Rules, the design's rules, then
library rules under a heading for their place (`libraryRulesChoices`,
`app/commands/SheetRulesChoices.cpp`). The libraries are read when the panel
opens and when Convert's body changes: rules for the sheet's material are
first in their place. The choice's value is `library:<place>:<id>`; the
definition gets `"rules": {"library_rules": …}`. An edit lists only the
design's rules.

**Sheet Rules** has **Start From**: Own Values, or library rules, which fill
the fields. Unchanged, they are added as a copy with its origin; with a value
changed, as the design's own rules without a link, which the note under the
choice says. The name field in the title row follows it (mitcad#7174): the
library rules' name for a copy, `SheetRules2` for the design's own; a name
typed there stays. **Edit Sheet Rules** on rules from a library shows in that note
where they came from, that changed values detach them, and a newer version
with the two answers of the window; the answer is made by OK.

## In the Browser

The rules row under a sheet metal body has **Copy to › My library** and
**This project** (one entry, **Copy to My Library**, outside a project) and,
with an origin, **Detach from Library**. A standard box's rules have none of
them. What the row needs is in `app/commands/SheetRulesCopy.cpp`, outside the
namespace `cmd`: the Browser has a helper function of that name.

## Logs and tests

- `Sheet rules library: This design: Shop 1.5 from user v1 | This project:
  none | My library: Brake [Shop 1.5 v2] | Built-in: 12 rules | 1 update(s)`
  after each reading and search; `… | 1 not loaded` for files left out.
- `Sheet rules library selected: My library / Brake / Shop 1.5` (or `none`);
  `Sheet rules library changed: <name>` as it asks about a newer version;
  `Sheet rules library <command>: done` or `refused`; `Sheet rules library
  import asked: 1 clash(es)`.
- `Sheet rules copied to project: <name>` from the Browser;
  `Added sheet face of 1 profile(s), library rules Shop 1.5` from Face;
  `Sheet rules changed in the library: use` or `keep` from the panel's note.

The UI test `tools/ui-sheet-rules-library-test.sh` and the ctest
`app.ui-windows-sheet-rules-library` run
`tools/ui-scripts/sheet-rules-library.mitcad-ui`; the menu's entries are in
`tools/ui-libraries-menu-test.sh` and
`tools/ui-windows-libraries-menu-test.ps1`.
