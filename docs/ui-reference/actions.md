# Buttons, acceptance and repetition

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

## 16. Buttons, pills, chips and toggles

- **Primary** (`CapsuleButton` prominent): accent fill, `AccentText`
  label (`accentTextColor`, never the palette's highlighted text, which
  the platform keeps white); one per card or dialog, for the action the
  task ends with. A dialog's push button is primary when
  `mac::styleDialogButtons` marks it (`markPrimaryButton`, on every
  platform, also where Return does not press it), else when it is the
  default button; under Qt's portable style `IconSizeStyle` draws it with
  the accent fill (mitcad#2727).
- **Secondary** (`CapsuleButton`): a hairline outline and a faint gray
  fill, `Text` label.
- **Accept and cancel pairs** (a command panel's OK and Cancel, the
  Sketch Palette's Finish Sketch and Cancel Sketch, mitcad#2225): in a
  `QDialogButtonBox` with the accept and reject roles, so that their order
  is the platform's (OK first on Windows and KDE, Cancel first on macOS
  and GNOME); the accept is the primary button, the cancel a secondary.
  Both are text only: no platform icon on a standard button (OK, Cancel,
  Apply, Close, Yes, No), as Qt's GTK platform theme would give its red
  cross and green check; `IconSizeStyle` answers
  `SH_DialogButtonBox_ButtonsHaveIcons` with 0 for every dialog and
  message box (mitcad#5569). A panel lays the pair out by this rule, never as rows of its own in a
  form or in an order of its own. The sketch's pair, whose cancel takes
  back a whole sketch edit, keeps the *Kept apart* space of chapter 8
  between the two (mitcad#4622), still in one row in the same order.
- **No Apply on a command panel** (the maintainers, 2.12.2026,
  mitcad#3027): a command panel has OK and Cancel only (Close alone where
  it only shows something), never an Apply or another button that adds
  and keeps the panel open. Making several in a row is Shift-click on OK:
  it adds the feature as OK does and starts the same command again with
  the settings just used (`CommandDef::okAgain`, mitcad#2670; OK's tooltip
  says so). A command whose accept itself places one more and stays open
  (Place, `CommandDef::repeats`) names its accept by what it does and its
  cancel Close; it adds no third button.
- **OK and Cancel in their place** (the maintainers, 2.12.2026,
  mitcad#3027): in every panel the pair is one row at the bottom, under
  the content, at its right end. The row follows the content's height (it
  moves down when a row or a message shows above it); it never changes
  its place otherwise: OK and Cancel do not swap places, split apart, have
  another button between them, stack as rows or sit elsewhere in the
  card.
- **Flat buttons** (toolbar, card headers, `setFlatCardButton`): nothing
  painted until hovered.
- **A button with variants in a grid of buttons** (mitcad#3202, the
  Sketch Palette's family buttons, `sketch::PaletteFamilyButton`): the
  grid's size, no split arrow taking width from the icon. A small filled
  triangle in the lower right corner (`ButtonText`, the accent while the
  pointer is on that corner) says it has a menu; the button runs the
  variant it shows, the corner opens the menu of variants on a click and
  on a rest of the pointer (about a third of a second, once until the
  pointer leaves the corner), a press held on the button opens it too.
  Tab reaches the button (a click does not take the focus) and Down, F4
  or the Menu key open the menu. A variant chosen there becomes the
  button's icon and action. The toolbar keeps its split buttons.
- **A grid of buttons with more commands than buttons** (mitcad#5482,
  the Sketch Palette's Create, Modify and Constraints,
  `sketch::PaletteMoreButton`): one more button, "…" (U+2026, drawn at
  the Icon size, its text for screen readers) with the family buttons'
  corner triangle, in the last column of the grid's last row, alone in
  the last column of a new row when that row is full; the grid's columns
  keep a button's width and the empty cells before it hold an empty
  widget each (a column without one gets no spacing or extra room), so
  it sits at the right end under the rows above in every layout. A click (or Tab, then Down, Alt+Down, F4, the Menu key, Space or
  Enter) opens a menu of the commands without a button, A to Z by their
  shown names in the UI language, each the command's text, icon, state,
  tooltip and shortcut; a variant a shown family button reaches is not
  repeated. Its tooltip says what it holds in words ("More Create
  commands"). No button when every command has one. The Ellipsis rule of
  [2. Text style](text.md#2-text-style) is for labels and stays as it is.
