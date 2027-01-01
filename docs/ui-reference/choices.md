# Windows, toggles, tiles and chips

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

- **A window's bottom row** (mitcad#2202, the Parameters window): one
  row on the window's margins, the shown tab's actions on the left and
  the closing button (OK) on the right; a tab's actions are hidden while
  another tab is shown, never offered for it.
- **A window that removes chosen items** (the owner, 15.12.2026,
  mitcad#5143, Optimize Design…): the items in sections, each with its
  total, every item a check box with its name and, where a size matters,
  its size at the right, dim. The bottom row says on its left what the
  checked items amount to (*Frees 24.3 MB*; *Nothing is checked.* with
  the action off), then the action's word as the primary button
  (**Remove**) and **Cancel**. What the user may well want to keep starts
  unchecked (Optimize Design: the user parameters and the tables), the
  rest checked. An item that can go only with others is checkable only
  while they are checked, and its tooltip names them. No confirmation
  when the action is one undo step (named after the command: *Optimize
  Design*); nothing to remove is a plain line and **Close** alone, no
  empty list. A size in such a list is kB or MB with one decimal
  (`QLocale::formattedDataSize`, SI units).
- **A window's tabs and their search** (mitcad#4492, the Parameters
  window): tabs the user works in by turns can be dragged into an order
  of their own, kept per user by the pages' own names (not their
  places), so that a page's actions, keys and search follow it. A search
  that is the window's, not one tab's, sits at the end of the tab row,
  there on every tab; it marks the title of every tab with a match in
  the search's color (`SearchMatch`), keeps the tab shown when it
  matches, else opens the first matching tab in the tabs' order and
  brings its first match into view, and leaves the keyboard in the
  field. No match leaves the tab shown; clearing the field takes the
  marks away and shows every row again. Each tab has its own Alt letter
  on Windows and Linux, unique together with the letters of its page.
- **Toggles**: a checked toggle has an accent outline, not a fill.
- **Icon tiles** (mitcad#2322, Send Feedback's kind and Attach,
  `report::ChoiceTile`): a choice of a few kinds, or a few things to
  include, shown as tiles in one row or in two columns: the icon (24 for
  a kind, 18 for a toggle), the name, and one dim line under it that
  says what it means (0.85, `TextSecondary`). A tile is a box of the
  control radius on the fields' colour (`Window`) with a `Line`
  hairline; under the pointer `HoverFill`. Checked, the accent's outline
  (1.5 px), never a filled accent: a kind also takes `HoverFill`, a
  toggle shows the accent's check mark at its right. Kinds are an
  exclusive group (the arrow keys move the choice, each name has its Alt
  key) and replace a drop-down of two to four entries that are worth
  explaining; the names of kinds are Title Case, a toggle's name sentence
  case like a check box. Where the form has more to show (Send Feedback
  to MitCad Cloud), the kinds go compact (the icon beside the name, no
  line) and the toggles keep only a line that says something new.
- **Choice tiles** (mitcad#427, mitcad#3104, a command panel's chosen
  component, material or appearance, `ChoiceTileButton`): the picture,
  the name and a dim line under it (0.85 of the tile's font, following it
  as Text size changes). The picture is 40 px for a component's picture
  and a line high (24 px) for a material's or an appearance's swatch,
  whose name must stay readable beside it. The name and its line wrap at
  their words and are never elided (no cut name with a tooltip): the
  tile's height follows its width, and its least width holds the longest
  word beside the picture, so that a narrow form puts the tile, with an
  fx beside it, under its label instead.
- **Step buttons** (mitcad#2327): a value field that steps (a command
  panel's, a sketch tool's, the sketch's dimension editor) has a small
  up and down arrow pair inside it at its right end, after its fx button
  and any mark, one trailing button wide (the line edit's icon size and
  6 px) and in the field's height, the up arrow above the down one. The
  arrows are filled triangles in the field's text colour (70 %, as the
  fx); a hovered half takes the hover tint and a pressed half the press
  tint ([States](states.md#17-states)) of the control radius, never more than
  half its height; disabled (the field's text is an expression or a
  parameter's name) they take the palette's disabled text colour and no
  tint. They take no keyboard focus. A press held repeats only while
  that press lasts: a click is one step, and the repeats end with the
  release, also when a busy preview delays it or a dialog takes the
  mouse (mitcad#2873). A field narrow enough that its
  value would not show beside them (a slider's field, a field beside a
  reference, a sketch tool's field) is wider by their room
  (`ParameterField::stepButtonsRoom`). No step buttons in a table's
  cells or in the 3D view's value boxes, whose keys and wheel step them.
- **Chips** (Render's shots, choices in a row of a card or bar):
  secondary buttons in a row 4 px apart; the chosen one is checked. Not
  in the toolbar panel, whose choices are icon buttons (chapter 13).
- **Pills** in the top bar: a pill groups related buttons (Undo and
  Redo) or stands for a call (Boost development, outlined; the Discord
  pill, filled with Discord's blurple, mitcad#2159); not a frame around a
  single flat button. A call's pill has a × that hides it, each pill
  apart, and a check in Preferences › Appearance that shows it again.
