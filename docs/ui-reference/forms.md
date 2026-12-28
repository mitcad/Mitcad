# Parameter forms

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

### A parameter form

The form panel (`ParameterForm`, mitcad#2691; the Form tab of Edit
Parameters, an inserted component's Edit Options card, Place Component's
card and Insert from Library opened by Replace Component) is laid out the
same wherever it is shown:

- **From the top:** the owner's leading rows (*Version* in Replace
  Component's Insert from Library, `ParameterForm::addLeadingRow`), the
  *Row* drop-down when the
  design has rows, the notice of the last edit under it, the form's problems, then the
  published parameters of no group and the sections. The notice and the
  problems take no room while empty. An automatic adjustment of the
  values is Information (the `InfoText` role, plain text), a refused edit
  an Error (*… is refused: …*, the error's text), the form's problems a
  Warning; each is a level of [Messages and severity](severity.md#outcomes).
- **Under the fields** (mitcad#2691): the warnings of the configuration
  rules that apply (`warn`) as one Warning notice, in the warning's box
  (`WarningFill`) with its icon and *Warning:*, as wide as the form, a
  line per message, taking no room while there is none. The values are
  allowed: it is no refusal and stays until the values no longer warn.
  Each message is shown as a sentence ([Text style](text.md#2-text-style) rule
  5): its first letter in capitals and a period at its end, whatever case
  the rule's author wrote it in; the logs and the `form` query keep it as
  written.
- **The field a warning is about** (its `warnings`, the rules whose
  condition names it) carries the warning's icon (16) at the end of its
  label, beside its control, and the messages as the label's and the
  control's tooltip (*Warning: …*); the box under the fields stays. Every
  label counts the icon's room (16 and a 4 px gap) at its end in the label
  column (within its 220 px), shown or not, so that a warning that comes
  cuts no label and nothing moves when it comes or goes.
- **A section** is a parameter group: a flat heading with its folding
  arrow, the group's icon (16, `uiIconSize`) and its label at the section
  heading's size, weight and color ([Typography](type.md#10-typography)), as the
  designer wrote it; its help under the heading in `TextSecondary`,
  folded with it. A click on the arrow, the icon or the label folds it;
  the section starts as its group says and then stays as the user left it
  while the form is shown. The arrow is a fixed square (20), and a
  section's help, fields and subsections start where its icon (or its
  title, without one) starts, the arrow's width and the heading's 4 px in
  (mitcad#2691: the rows began left of the title they belong to); a
  subsection's rows that much further in. A section with a condition that
  is false is not shown.
- **A field row:** the label, the control, the reset button, the fx button
  (a form that offers it) and the help mark, on one center line, 8 px
  apart: the reset button beside the value it resets. The reset button and
  the help mark are their 16 px icon with 2 px around it, so that the 8 px
  is the gap the eye sees. A boolean's check
  box carries the label itself, and its label column stays empty, so that
  two texts never say the same. The buttons keep their room while they are
  hidden, so that every control ends at one x and nothing moves when a
  value overrides its formula.
- **The leading rows and *Row*** take the form's label column and the
  controls' column: their control ends where the fields' controls end,
  the room of the fields' reset, fx and help columns kept after it
  (mitcad#2691: they reached the form's right edge).
- **One label column for the whole form** (mitcad#2691): as wide as the
  longest label of any field (the owner's leading rows and *Row* too), at
  most 220 px (120 in the compact form), in a narrow form at most 45 % of
  its width ([A narrow form](forms.md#a-parameter-form) below says when); a
  section's labels are narrower by its rows' indentation, so that
  the controls of every section and depth start at one x. Hidden fields
  count: a field hidden or shown never moves the column.
- **A narrow form** (mitcad#2868: a tool card of 264 px): a row whose
  label is longer than the column may be, or whose control would not show
  its value whole in the room past the column (a field its text, a spin
  box its number and arrows, a drop-down its longest choice), puts its
  label above its control, 2 px over it, and the control takes the row's
  width; the column is then only as wide as the labels left on their lines
  need. A control's room counts at least its least width (64 px), so
  that a short value never takes the label's room (mitcad#5566: "W…"
  beside a spin box with room to spare). The decision is made once for
  a group of rows, laid out alike (mitcad#5566): the leading rows with
  *Preset* and *Row*, the fields of no group, and each section's own
  fields; never per row by a pixel or two. The column may first take its
  whole most (220 px, 120 compact), so that a room with space for every
  label and control (a dialog, a wide Docked card) stacks no row; it
  keeps to 45 % of the form's width instead where that leaves more rows
  on their lines. When a stacked row's value does not show whole even
  beside the row's buttons (a long choice in a narrow panel), every
  stacked row of the form has its reset, fx and help buttons on its
  label's line, at the row's end where the other rows have them, and its
  control takes the row's whole width. A value is never elided. A label
  is elided only as the last resort, where the row itself (less the
  buttons beside it, when they are above the control) is narrower than
  it, with its whole text first in its tooltip. *Preset* and *Row* and
  the leading rows do the same.
- **One width for every control:** the controls take the room between the
  label column and the buttons, whatever their kind and whatever they hold
  (a spin box, a drop-down, a field, a slider with its 90 px value field,
  the pictures at its left), so that a field hidden or shown, or a longer
  value, changes no other control's width (mitcad#2691: hiding a field
  narrowed the controls of another section). A control narrows to 64 px
  at least when the form does (a drop-down is not as wide as its longest
  choice at least); a slider keeps 96 px at least beside its value field's
  90 px (72 in the compact form), so that its handle has a way to go. Each control has the
  platform's normal size (`Qt::WA_MacNormalSize`): never the small or mini
  size a style picks by the room.
- **The controls** by the parameter's widget: a number's field with its
  value and unit (a bare number gets the unit), an integer's spin box (the
  platform's spin box arrows: it takes a whole number, no expression, so
  it is not a value field of chapter 16's step buttons), a slider with the
  value's field beside it (90 px), a check box, a drop-down of the choices'
  labels, the choices' pictures as checkable buttons (48, the label under
  each, four in a row). A field Enter or leaving it sends, Esc puts the
  value back; a slider sends when its handle is released or a key moves
  it; a check box, a choice, a picture and a spin box's arrow at once. On
  the Form tab each edit is one undo step; in Replace Component's Insert
  from Library an edit is tried in the form only and Insert keeps the
  values; in Edit Options
  (a tool card, mitcad#2778) an edit is tried in the form and then shown
  in the view as the card's preview, OK keeping it as one undo step and
  Cancel taking it back; on Place Component's card it changes what the
  preview places (below).
- **The help mark** (`help-mark`, 16): a flat button, the help as its
  tooltip and as the label's and the control's, shown at the mark when it
  is clicked (touch and the keyboard's reach). Not the information
  badge: help is no notice, and the mark has no status hue. Its disc is
  hollow (white on a light theme, a faint one on a dark theme under the
  light "?"), so that the "?" reads at least 3:1 on both.
- **The reset button** (`reset-formula`, 16, a turning arrow over an
  *f*, both in the icons' outline colour): a flat button shown only while
  the value overrides its formula, its tooltip *Back to the formula: …*;
  it takes the keyboard by Tab only, as the field before it keeps it on a
  click. Not in the accent (`Action`): a reset at rest is no chosen state
  ([Colors](colors.md#4-colors) rule 11).
- **A field driven by a formula** is read-only: a field read-only, any
  other control disabled, with *By formula: <expression>* as its tooltip;
  a state, drawn as the palette draws read-only and disabled controls.
- **A hidden field or section** (its condition false) takes no room.
- **Empty:** *No published parameters yet.* and where to publish them, in
  `TextSecondary` ([Lists and trees](lists.md#6-lists-and-trees): an empty list
  says how to fill it).
- **Width:** the form keeps a form's width, at most 560 px
  (`ParameterForm::kWidth`), at the left of whatever room its window gives
  it (the Form tab, Edit Options…, Replace Component's Insert from
  Library: the form does it, not each window), so that its fields stay
  near their labels; the Row
  drop-down and the warning box too. It scrolls up and down, never
  sideways, its scroll bar's room always kept, so that a field shown or
  hidden that makes the page scroll or not changes no control's width.
- **Compact** (`ParameterForm::setCompact`, the Published Parameters
  card): the same form, its rows 4 px apart and its label column at most
  120 px, for a narrow card. The card shows nothing of its own beside it
  (mitcad#2691, [Cards](cards.md#14-cards)), and is as wide as the form's whole
  row needs (its 250 px, or wider) with its margins and a scroll bar:
  it never clips the buttons' columns.
- **The fx button** (mitcad#2691; Edit Options… of an inserted
  component, not the Form tab): a flat button with *fx* (bold italic, as
  the command panel's fx toggle, `forms::fxButton`) after the reset button
  of each field that can be bound to the parent design's parameters,
  before the help mark; the other rows keep its room, so the controls line
  up. It takes the
  keyboard by Tab. A bound field shows its formula in a field of the one
  fx style (`BoundText` on `BoundFill`, the control radius) in place of
  the control, the fx button checked, its tooltip *Bound to …* (fx again
  unbinds); it is typed in with the parameter suggestions, and Enter or
  leaving it takes the formula. Clicking fx on a field that is not bound
  turns it into that field with the value selected, for a formula to be
  typed over it; left as it was, the control comes back. A constant typed
  there chooses the value; an empty field unbinds.
- **In a dialog that keeps its values at OK** (Insert from Library opened
  by Replace Component) **and on a tool card** (Edit Options, Place
  Component's options; mitcad#2778):
  no intro above the form (chapter 19: the scope says whom a change
  reaches, the fx buttons' tooltips what they do). On a tool card the form
  is compact (as the Published Parameters card's) and scrolls with the
  card's page as one, its OK and Cancel the panel's; nothing of it sizes
  the card. The card's own inputs above it (Place Component's Place On,
  Mount Frame, Rotate, Offset) share the form's label column and its
  controls' column (mitcad#5567): the column is as wide as the longest
  label of both, and the card's fields start where the form's controls
  start and end where they end, the room of the form's buttons kept after
  them (`CommandPanel::alignInputs`, `ParameterForm::controlsStart`); a
  field that does not fit there goes under its label as in any panel.
  Neither does a card show a text box above the form: Place Component's
  card before a pick shows none, the view's hint says where to click and
  what Enter does. Edit Options' scope, *Apply to* with *All N occurrences* and
  *Only Cable box:1* (radio buttons in one row, All first and chosen), is
  the form's first row (`ParameterForm::addLeadingRow`): its label in the
  form's label column, whole, the choices where the controls start
  ([Alignment](alignment.md#18-alignment)), side by side while they fit and one under
  the other in a narrow card (a row of choices asks no more width than its
  widest choice, so its label is never cut; stacked, the row is as high as
  its choices and *Apply to* stands on the first one's line, as every
  leading row's label stands on its control's first line). The
  per-occurrence fields go under a section of their own at the form's
  end, its heading naming the occurrence they change, *This occurrence
  (Cable box:1)*; no note elsewhere says it, and a section they leave
  empty goes. Insert from Library, opened by its own command, shows
  neither the form nor the size and the option choosers: Place
  Component's card, which opens after it for every component, has them
  (mitcad#6923). Opened by Replace Component, which no card follows, it
  shows the form in place of the size and the option choosers, in its
  details column. Its Version row is then the form's first row
  (`ParameterForm::addLeadingRow`): *Version* written as the form's labels
  are (no colon), in the form's label column; without a form it goes back
  to the size's rows as *Version:*. Its Tab order goes from Version
  through the form's controls to Linked. A refused try is the form's
  error notice, and the values go back. Whichever command opened it, its
  details column scrolls as one page up and down (its parts from the top,
  the room left after them), so that a low dialog moves whole rows out of
  sight and never cuts one; the column is never narrower than its page
  needs. At the dialog's smallest size its results show at least one
  whole tile, whatever the tiles' size.
- **A reused component** (Place Component, Only
  this occurrence): when the design already has a component of the same
  source and values, the status line says that another occurrence of it
  was placed, information level, since no new component shows in the
  Browser.
- **Form Properties…** (mitcad#2691): a parameter's and a group's dialog
  in one order: what the form shows (Label, Help, Widget or a group's Icon
  and Starts collapsed, Visible when), what the value is (a parameter's
  Type, Formula, By formula), where it is (Published, a parameter's Per
  occurrence), then a choice's values or a group's order lists. Its fields
  share one column at most 400 px wide, each followed by the fx button
  (Visible when, Formula) or that button's room, so that every field ends
  at one x and a drop-down is as wide as a field. Rows keep their height in
  a taller dialog: the room left goes under the last row (or to a choice's
  values), and OK and Cancel stay at the bottom ([Alignment](alignment.md#18-alignment)).
  A label is 12 px from its field.
  A choice that follows something says what that gives: *Automatic
  (Number)*, *Automatic (Check box)*, *As its group (published)*, *As its
  parent group (not published)*. An empty Visible when shows *Always
  shown*. A group's order lists show the labels the form shows, the names
  in their tooltips, each list with its Move Up and Move Down stacked
  beside it, enabled while a row that can move is selected; the list and
  its buttons end where the fields end, the list as high as its rows (six
  at most, more scroll) at the top of its row beside its label.
- **The Published column of Edit Parameters** (the ★): right after Name,
  so that it is in sight in a narrow window; its header is the favorite
  star in its yellow ([Colors](colors.md#4-colors) rule 2) with *Published: …* as
  its tooltip, its cells check boxes. The *Published* section at the top
  stays folded as the user folded it, for the design, for the session.
