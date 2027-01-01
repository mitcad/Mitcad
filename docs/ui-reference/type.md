# Typography

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

## 10. Typography

The application font (the system's, or the one chosen in Preferences ›
Appearance) at Text size is the base. Every other size is a factor of it,
so Text size scales them all.

| Use | Size | Weight |
|---|---|---|
| Body, row names, button text, field text, the toolbar panel's tabs | 1.0 | Regular (the shown tab DemiBold) |
| Card header, the workspace block's name, the Shots label | 0.95 (card header), 1.0 | DemiBold |
| Toolbar group caption (with ˅), the Docked toolbar's pill tabs | 0.92 | Regular (pill tabs DemiBold) |
| Labels under icons, the workspace block's "Workspace ˅", the workspace list's lines under a name, section headings, dim secondary lines | 0.85 | Regular (headings DemiBold) |

- **Dim text** is the `TextSecondary` role, never a lowered opacity of
  `Text`; a hidden item's name is `TextHidden` (the Docked Browser's rows `TextHiddenDocked`; in the Browser its icon
  faded too, [Lists and trees](lists.md#6-lists-and-trees)).
- **Section headings** inside a card, a side panel or a dialog are flat
  headings with a folding arrow, no box around the section: the heading's
  own text in sentence case ([Text style](text.md#2-text-style), rule 1), at
  0.85, DemiBold, in `TextSecondary`. Never forced into capitals, by the
  text or by the font (no `toUpper`, no `QFont::AllUppercase`).
- **A command panel's sections** (mitcad#2691, `InputDef::heading`) are
  such headings, in every command's panel: a section runs from the input
  with the heading to the next heading, or to a list that shows its own
  title; a list with a heading shows the heading in place of its title. A
  click on the arrow or the text folds or opens it. A section of inputs
  that are rarely changed starts folded while they are as the command
  starts them (Split for Print Bed's Print bed while the printer's bed is
  used, Table Pattern's Placement by the columns X and Y on the XY plane;
  [Principles](principles.md#7-principles), task first), and then stays as the user
  leaves it. While folded, a line after the heading in `TextSecondary` at
  the same size always says what its inputs give (`256 × 256 mm, margin 5
  mm`), also before anything is picked, elided with "…" where its room
  ends and whole in its tooltip. The heading stands at the labels' left
  edge, with its line or without. An error under one of its inputs, or the
  keyboard sent to one, opens it. The panel's message leaves out a line
  the folded line already says (*No printer chosen: …* under *Print bed
  256 × 256 mm (no printer chosen), margin 5 mm*), and shows it again when
  the section opens.
- **A command panel's message** (its information, hint or problem) is as
  high as its text, never a box of a few lines that scrolls, up to its six
  lines (`CommandMessage::kMaxLines`, mitcad#2691).
- **Text is never cut in height.** The application font can be larger
  than Text size says: the system's own text size (Windows' Accessibility
  › Text size) enlarges it at Text size 100 %. A fixed height that holds a
  line of text (a button's, a field's) grows with the system's text size
  too (`uiRoomSize` reads Windows' setting) and is at least that line in
  the widget's own font plus its border and padding (`uiTextRoomSize`). A
  widget that places its own labels gives its real height for its width
  in its size hints, not only in `heightForWidth`, and a box with a height
  for width in a column that may be narrower than its minimum width has no
  minimum width there (`QSizePolicy::Ignored`), so that its height is the
  one for the real width (mitcad#2956, the Measure panel's selection
  buttons, Selection Filter and result rows, the Hole panel's fields).
- **Name and value rows keep their values on their lines.** Rows of a
  name and its value (an inspection's result rows) line their values up
  in one column after the widest name of the whole card, its groups'
  rows included (their indent counted), the numbers on one decimal axis
  (*18. Alignment*, mitcad#4540). Where the values' block leaves the
  column less room than the longest name, the column narrows and a longer
  name wraps at its spaces inside it, its value beside its first line.
  Where the card is too narrow even for its names wrapped at their widest
  words and its values' block, every value goes under its name, never
  some rows only, so that the column and the axis are never broken by
  one long name or value. (This replaces mitcad#3723's narrower column
  with a long name running past it.)
