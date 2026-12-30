# Inputs, choices and narrow tabs

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

- **What an empty optional input gives** (mitcad#2691): an optional pick
  that has a default says the default while nothing is picked (*XY
  plane*, *Plane origin*), not *None*; *None* is for a choice that does
  nothing without a pick.
- **A choice of where the results go** (mitcad#3111: the **Placement** of
  Rectangular Pattern, Circular Pattern and Pattern on Path of Components):
  a drop-down in the command panel whose first choice, the default, is
  the command's own way, named by its rows (*Directions*, *Axis*, *Path*),
  and whose other choice takes the places from something already in the
  design (*Follow Pattern*). It shows only for the Pattern Type it applies
  to, right under that type's pick. The rows of the way not chosen hide,
  keeping their values for a switch back, and the pick of the chosen way
  (*Pattern to Follow*) shows in their place, its tooltip saying what it
  takes. Not a check box (it is not one option on or off), not tabs (the
  rows below it are one panel), and not a second Pattern Type (what is
  repeated stays the same).
- **A choice as a row of icon buttons** (`InputDef::withChoiceIcons`): a
  command panel's choice of **at most four options that are ways of
  working** is, by default, a row of icon buttons, not a drop-down
  (owner, mitcad#4784). Ways of working are what an icon can draw: where
  a thing starts or comes from, what a length runs to, which way it goes,
  what kind of hole is made and how deep it goes. Examples: Extrude's
  **Extent** (*Distance*, *To Object*, *All*, *To Next*; Extent 2 too),
  **Direction** (*One Side*, *Two Sides*, *Symmetric*) and **Start**
  (*Profile Plane*, *Offset*, *Object*), mitcad#4784; Mount Component's
  **Source** *In the design* / *From Library…* / *From Web…*, its
  **Profile Hole** and its **Depth**, mitcad#4533. Values stay drop-downs
  whatever their count: sizes, angles, standards, materials, named sides
  (a wall's *Side 1* / *Center* / *Side 2*, Weld sides, a Bend Table, a
  lid), and so does any choice of five or more options. An earlier,
  longer row of ways of working (Build's six Length modes, mitcad#427;
  Mount Component's six Profile Hole kinds) stays as it is. Rows of more
  than four options the owner named are kinds an icon draws better than a
  name says them: Gear's types, and Joint's and As-Built Joint's seven
  **Type**s (*Rigid* … *Ball*, owner 20.12.2026, mitcad#5789), with their
  **Slide Along** (*X*, *Y*, *Z*, drawn as the slides) and Joint's
  **Animate**: each free motion's button says its kind by its shape (a
  slide a straight arrow, a turn an arc) and its axis only as a second
  cue (the arrow's way and the axis' letter, never the axis colors), so
  that Planar's two slides and Ball's three turns are told apart; a type
  of one motion (*Revolute*, *Slider*) shows no button there, only Play
  after the row, whose tooltip names the motion it plays. A choice whose
  options are names of other things (Constraint Set's Animate, one option
  per row with limits) stays a drop-down. Each option
  has an icon of its own in `app/icons`, drawn by chapter 11, that says it
  at a glance on both themes. One button per option, the chosen one
  pressed, each button's tooltip its option's label (then the row's
  tooltip after a colon, with its "…" when it opens a window); no text
  beside the icons. The buttons sit in lines that wrap at the field's
  width (`IconFlowLayout`, mitcad#2990): the row stays beside its label
  while all its buttons fit there in one line, and goes under its label
  across the panel otherwise (mitcad#4845: Extrude's four Extent options
  went three beside the label and one alone under them in the 300 px
  Docked panel), where a row wider than the panel goes on in a second
  line instead of being cut (Gear's fourteen types). An option that
  opens a window (a library, the web browser) does its work and the row
  goes back to the option that stays chosen, so that the row always shows
  what the panel works on. Options that the state does not offer are
  hidden, never shown disabled: by `withChoiceOffered`, or by options that
  follow other inputs (`withChoices`: Extrude's Start has no *Object* for
  a body face or body edges, and shows it again for a sketch profile);
  when the chosen option is no longer offered, the command sets it back
  to the first one offered. A row keeps Right-click › Make Default, as a
  drop-down does. The icon row stays the default; the one opt-in exception
  (mitcad#5705, mitcad#7660) is Preferences › Design › *Use drop-down
  lists for command options* (sentence case, as every check box in
  Preferences, chapter 2), off by default: with it on, every command
  panel's row of icon buttons, and every choice shown as named tiles, is a
  drop-down of the same options, for people who need to read the options'
  names. A card with such a choice and no other setting of its own opens
  it from its title row's settings button. An open card follows a change
  at once and keeps its values. Such a drop-down shows the chosen option's
  name, is reached by Tab and named by its row's label for screen readers;
  a click on it leaves the keyboard where it was, as other drop-downs in a
  panel do. Where a label is a sentence that explains the icon, the
  drop-down shows a short name and the label is its tooltip. An option
  that a tile shows as refused is in the list, disabled, with the reason
  as its tooltip; an option the state does not offer is left out. A list
  with no options is hidden (Joint's Animate for a type of one motion
  shows only Play). The options, Make Default and the values they set stay
  the same.
  In both themes, at every Text size and Icon size and in the
  narrowest Docked panel or Floating card (mitcad#5716), such a
  drop-down shows its option whole in the theme's text color (no color
  of its own, chapter 4), beside its label while its longest option fits
  there and under it otherwise, as an icon row goes, never over the next
  row and never making the panel wider.
- **Tool buttons in a panel** (mitcad#5543): a group of icon buttons that
  each run a tool (the drawing panel's layer tools, its Quick Select and
  Select Objects above New Entities) sits packed to the left, the room after it empty, in
  lines that wrap at the panel's width only where the buttons do not all
  fit in one (`FlowLayout`): never a fixed count to a row, never spread
  across the panel, and never wider than the panel, so that it gives no
  sideways scroll bar.
- **A value field too narrow for its text** (an expression's long name,
  `connector_clearance`) ends it in "…" while it does not have the
  keyboard, and has its whole text in its tooltip, before what the field
  is (mitcad#2691); the value it gives stays under it. Typed in, it scrolls
  its text as any field.
- **An empty field says what empty means** where that is not nothing
  (mitcad#2691): its placeholder, short enough to show whole in a narrow
  panel (*None (click a dot)*, the rest in the tooltip), or *Auto (…)*
  where the model works the value out.
- **A value beside its label** (mitcad#2688): a command panel's value
  field stays beside its label only while it shows an ordinary value with
  its unit whole (`000.00 mm`) beside its own buttons (the step buttons,
  fx, a shown mark); otherwise it goes under its label across the panel
  (`ReadableFieldBox`). The panel is not made wider for it. A value it
  holds that is wider, such as a signed limit of -1234.56 mm, counts
  instead, up to `-0000.000 mm` (mitcad#2759; its digits measured as the
  font's widest digit, mitcad#2835): such a field goes under its label
  while it holds that value.
- **The drawing panel's rows** (the panel beside the sheet: a sheet's
  Drawing settings, a view's, an annotation's, mitcad#5501) keep their
  values whole at any width the panel has, its least 230 px too: a
  drop-down stays beside its label only while its longest choice fits
  there, and a value's text only while its whole line fits; otherwise it
  goes under its label across the panel. The panel is not made wider for
  it. The label column is at most 45 % of the panel's form and 220 px,
  as a parameter form's: a longer label wraps its words at that width
  (*Center Line Reach (mm)*, *New Sections Only Along the Line* beside
  its check box), so that the fields keep their room beside the labels
  and the panel does not grow past its window with every drop-down under
  its label. A value's text wider than the whole panel wraps its words
  too; nothing in the panel is elided. The workspace
  logs what is still narrower than its whole text or longest choice
  (`Drawing panel cut values: none` when nothing is).
- **Tabs in a narrow card** (mitcad#2083): a row of tabs in a card or
  panel (the pages it shows, or what its list lists) stays tabs only
  when every tab shows its whole name at the card's narrowest width (the
  Render cards' 240 px, a Docked panel's least width; Floating's cards
  are wider). Otherwise the choice is a drop-down as wide as the card,
  its entries the whole names (the Appearances panel's In Design,
  Library, Recent and Favorites): not chips (chapter 16), so that it
  stays apart from the filter chips under it and needs one row at any
  width. Filters that narrow the list are chips in rows that wrap at
  the card's width (the Appearances panel's Metal, Plastic, …). No tab
  is elided and no symbol stands for a name (★ for Favorites once did);
  the Render cards' check logs a cut tab as a cut field (Light's
  Environment | Lights is the list's choice there, not a tab row).
