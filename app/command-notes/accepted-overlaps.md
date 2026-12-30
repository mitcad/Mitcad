# Accepted overlaps in the Interference panel (mitcad#7242)

Inspect › Interference lists the overlaps the design accepts as meant apart
from the interferences, and accepts, edits and stops accepting them. The
model decides what is accepted and what has grown ([the API
reference](../../core/model-api/src/reference/construction-measure.md#accepted-overlaps));
the panel shows its answer.

**The result** (`interferenceInspection` in
`commands/InterferenceResult.cpp`):

- The group **Accepted (3)** is the first under the rows, folded until the
  user opens it, and stays as they left it while the panel is open
  (`Inspection::Group::folded` and `key`). A row is a pair with its volume
  now, or with what became of it: *No longer overlaps*, *Only its threads
  overlap*, *Not computed*, *Broken: a body is gone*. Its smaller line has
  the note, the limits, *every placement of both* and, for a linked
  design's own, *accepted in the design of Drive*. Accepted overlaps are not
  drawn in the view and not counted by Isolate.
- A pair that has grown is a row of the list with *Grown: accepted 400 mm³,
  now 600 mm³* under it, the depths and *at another place* when those are
  past the limits too. `grownDetail` and `acceptedDetail` have a whole text
  of the catalog for each combination (mitcad#7579), none joined from
  translated pieces; the user's note stands before the accepted pair's.
- In the smaller lines, the tooltips and the dialog's line about the pair a
  number stays with its unit at the end of a line (`keptOnOneLine`,
  `unitsJoined`). The log and Copy All have ordinary spaces.
- Without another pair the panel says *No interference. 3 overlaps
  accepted.* above the group (`Inspection::summary`), never only that there
  is none. A design that accepts none has the panel it had.

**The commands of the rows** are a part of the framework that any
inspection can use:

- `Inspection::rowCommands` are offered by the rows that name them in
  `Value::commands`: in the row's context menu, and as a button under the
  group with `group`, or beside the actions under the list. A button works
  on the chosen rows that offer it, on the only one that does when none is
  chosen, and is off otherwise with the next step in its tooltip.
- In an answer with row commands Ctrl or Shift with a click chooses a row
  beside those chosen before.
- From the keyboard (mitcad#7579, `ResultRows::tabStops`): Tab in the 3D
  view goes after the orientation cube's Home button and its handle to the
  title **Volume** and then to the list (`ResultRowsTab` in
  `MainWindowPanelHelp.cpp`), then to each group's
  header, an open group's rows, its buttons and the buttons under the list,
  and round with the panel's fields (`CommandPanel::stepFocus`). The rows of
  the list, and those of a group, are one stop; Up, Down, Home and End go
  through all rows and headers. Space on **Volume** sorts the other way
  (mitcad#7584) and the keyboard stays on the title; Down goes from it to the
  first row. Its accessible description is the order now, *Largest first* or
  *Smallest first*. On a row Space chooses as a click does, Shift+Space
  (Ctrl+Space too) beside the chosen rows, the Menu key or Shift+F10 opens
  the row's context menu, and Space on a header folds or unfolds its group.
  Enter stays OK's and Esc Cancel's. The accent ring around the row and its
  smaller line shows where the keyboard is; hover and chosen rows are filled.
  When the answer changes the keyboard stays at the same row, header or
  button, or goes to the row that took its place. A row is a list item for a
  screen reader, named with its pair, its value and its smaller line,
  selected while it is chosen. An answer without row commands takes no
  keyboard, as before.
- `CommandDef::rowCommand` runs one, given the chosen rows' `subject`
  objects. The model commands it runs are undo steps of their own, outside
  the inspection's undo range, so Esc keeps them.
- `Inspection::copyText` adds **Copy All** to the rows' context menu.

Interference has three (`overlapCommand` in
`commands/InspectCommands.cpp`):

| Row command | Rows | Does |
|---|---|---|
| **Accept Overlap…** (`accept_overlap`) | each pair of the list | the dialog, then `accept_overlap` with the pairs at their placements |
| **Edit…** (`edit_accepted_overlap`) | one accepted or grown pair of the design's own | the dialog with its note and limits |
| **Stop Accepting** (`remove_accepted_overlap`) | accepted or grown pairs of the design's own | at once, no question: it is undone with Undo |

**The dialog** (`commands/AcceptOverlapDialog.cpp`): **Note**, **Applies
to** (*This Placement*, *Every Placement of Both*; only where a component
places one of the bodies, and not when editing), **Volume may grow by** and
**Depth may grow by** in the design's unit. The field of a limit rounds what
it shows, so a limit left alone is sent as it was.

**Over a motion** (`interferenceMotionInspection` in
`commands/InterferenceMotion.cpp`): the accepted pairs are the last group,
folded, each with its largest overlap and where in the motion it is; a click
shows that position. Without a collision the first row adds *3 overlaps
accepted*. A pair that grows on the way has the *Grown* line under it, with
the position when it is not the pair's worst one. These rows have no
commands: overlaps are accepted and changed in the check of the design as it
is shown.

**Checked again:** after a row command only the rows' bodies are checked
(`checkRowsAgain`, `withPairChecked`), and their entries replaced in the
panel's last answer, as a check of a whole design can take minutes. The
answer keeps the order of a whole check, whatever was accepted before: the
pairs by the order the bodies are placed in (`checkedOrder`), the accepted
ones by their numbers, a linked design's after them. So pairs of the same
volume, which the rows' order by volume leaves as they are, do not change
places. When the design changed meanwhile or a body is gone, the whole check
runs.

**Log lines:** `Panel Interference result Accepted (1): Body1 × Body2 = 400
mm³ [H7/p6 press fit · may grow by 10 % and 0.01 mm in depth]`, `Panel
Interference result summary: …`, `Panel Interference result group 1 at x,y
(folded)`, `Panel Interference result rows chosen: …`, `Panel Interference
result command Accept Overlap…: Body1 × Body2`, `Accept overlap dialog:
Body1 × Body2: 400 mm³`, `Accept overlap dialog: cancelled`, `Interference:
1 pair(s) of bodies checked again`, `Panel Interference result copied all: 5
lines`, `Panel Interference Tab from the 3D View: header Volume`,
`Panel Interference Tab: result 1 Body1 × Body2 -> Edit…`, `Panel
Interference result Body1 × Body2 chosen with the keyboard`; `Inspect
Interference: none; accepted Body1 x Body2: 400` and
`Inspect Interference: Body1 x Body2: 600 (grown, accepted 400)`. The
smaller line in the brackets is marked for a report's masker
(`logname::text`), as it can hold a linked design's name.

**Tests:** `acceptedOverlapsTests`, over a motion
`interferenceMotionTests`, and for the keyboard `resultRowsKeyboardTests`
(app.unit); ui-accepted-overlaps
with `tools/ui-scripts/accepted-overlaps.mitcad-ui`: accepted and no
longer accepted from the keyboard alone, accepted by the
button with a note, the group, a second pair by its context menu, grown
after an edit, wider limits, Stop Accepting, in light and dark. The model's
own are named in the API reference.
