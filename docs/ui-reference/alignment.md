# Alignment and numeric results

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

## 18. Alignment

- Every row's items stand on one center line: icons, text, fields and
  buttons of a row share its vertical center (`Qt::AlignVCenter`).
- A row whose text wraps to several lines beside a control (a command
  panel's check box with `InputDef::withWrappedTextBeside`) centers the
  control on the text's first line, not on the whole wrapped block and
  not at its top (mitcad#5437).
- A list beside buttons that act on it (a command panel's list of picks
  and its ✕, and ▲▼ for an ordered input) has its top level with the
  first button's top; the list never stands in the middle of a taller
  row, and the row takes no spare height of the panel (mitcad#5437).
- A panel's section of rows (Measure's checks and History under its
  result) is as high as its rows in every state: a list in it that sets
  its own height has a fixed vertical size policy, so unfolding it never
  spreads the panel's spare height between the section's rows
  (mitcad#5666).
- Cards line up on the view margins and with each other: a column's
  cards share their left (or right) edge, the bottom bar's ends line up
  with the side cards above it.
- Switching modes keeps bars stable. An expanding form may reflow.
- **Numbers on a decimal axis** (mitcad#4540). Numbers stacked in a
  column, or in the rows of one card or table, align on their decimal
  axis: the integer part ends at the axis (an integer's axis is its end,
  so `5` and `770` share their ones digit), a sign stands left of the
  digits without pushing them, the separator and the fraction follow,
  and the unit starts in a column of its own after the longest fraction;
  `°` and `%` stay against their number. Digits are tabular (one width,
  the font's `tnum`). One column holds one unit; a column whose unit
  changes row by row is not given an axis that would mislead. Text that
  is not one number with a unit (a point `(x, y, z)`, a word, a share in
  parentheses) starts at the block's left edge. A value in a larger type
  (a card's main value) stands on the same axis, measured in its own type.
  A long name wraps in its column before the block gives way; where the
  card is too narrow for the aligned block even so, the whole card falls
  back to values under their names, never row by row. The decimal
  separator is `.`. A lone number in a field or a sentence is not
  affected. Code: `framework/AlignedValues` (Measure's result card and
  callouts), `browser/DecimalAlignDelegate` (any item view: Parameters,
  Design Tables' numeric columns, right-aligned there); a column with one
  unit and fixed decimals (Properties' Mass, Purge Volumes) needs only
  tabular digits.
