# Preference links, field actions and Help

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

### A field's preference link

A command panel field or a Sketch Palette option whose value, or
starting value, a saved preference gives (mitcad#3246, GitHub
mitcad/Mitcad#857; `PreferenceLinkButton`, app/COMMANDS.md "A field's
preference link") has a settings button after it:

- **Look:** the `settings` icon at a row's size (16), a flat button (the
  cards' flat small button in Floating, `setFlatCardButton`), 4 px after
  the field on its line, vertically centred; never a text. A value
  field's minimum width counts it, so that the value stays whole beside
  it. Only a field a preference drives has one: an edit, which keeps its
  own values, and every other field none.
- **Words:** its tooltip's first line, which is also its accessible name,
  names the setting by the window, its page and the setting's own label
  as Preferences shows them (*Starting value: Preferences › General ›
  Extrude starts with*; *Settings* on macOS); *Starting value:* for a
  setting that gives the value a new feature or sketch starts with,
  *Current and starting value:* for one that also acts on what is open.
  The second line, also its accessible description, says when it applies
  in a sentence (*A new extrusion starts with it; an edit keeps its own.*).
- **Keys:** a Tab stop after its field (in a panel, in the panel's own Tab
  order); Space, Return and Enter press it, never the panel's OK.
- **What it does:** opens Preferences (Settings on macOS, raised where it
  is open on another page) on the setting's page and sub-tab, the setting
  in view, painted as a search match with its label and given the
  keyboard. The open command or sketch and its typed values stay as they
  are.

### A field's action button

A command panel drop-down or text field may have a button after it that
fills in fields from what the panel holds (`InputDef::withButtonEdit`;
mitcad#418's part picker beside a drop-down, mitcad#4503's *Suggest*
beside a custom thread's *Designation*):

- **Look:** a tool button with a short verb as its text (*Suggest*,
  *Calculate…*), 4 px after the field on its
  line; the field takes the rest of the row.
- **Words:** its tooltip names the action in full and says what it fills
  in (*Use Suggested Designation: a name from the basis, the major
  diameter and the pitch*).
- **State:** disabled while it has nothing to fill in
  (`withButtonEnabled`), never hidden for it.
- **What it does:** fills the fields once, as typed values (the panel
  evaluates and previews them); it never adds the feature, and the fields
  do not follow later changes of what it read.

### Command panels: the title row's Help and the rows' tooltips

Every command panel has a **Help** button (mitcad#4943, GitHub
mitcad/Mitcad#1648), in the Docked and the Floating layout and on every
platform alike:

- **Place:** the last button of the title row, at its right end, after
  the panel's other title row buttons (Edit Parameters, mitcad#564); the
  title keeps the rest of the row. It is in the title row also where the
  pick prompt shows under the title (`CommandDef::pickPromptAbove`).
- **Look:** a flat icon-only tool button (`commandHeader_help`) with the
  `help-mark` icon (a question mark in a circle, the icon of the parameter
  form's help), nothing painted until hovered, as the title row's other
  buttons; it takes no keyboard focus, which stays in the value fields.
- **Words:** its tooltip names what it opens: *Opens the User Guide at
  Router Edge in the web browser*, or *Opens the User Guide in the web
  browser* for a command the guide has no section of its own for.
- **What it opens:** the User Guide in the web browser at the command's
  section: the guide's heading for the command's id in
  `app/commands/GuideSections.cpp` (kept beside the commands; a command
  described inside a wider section names that section), as its anchor
  after the English guide's address (the translated guides have headings
  of their own and fall back to the English guide). A command not listed
  opens the guide's start in the interface language, as Help › User Guide
  does. The panel stays open.

**Every panel row has a tooltip** (`InputDef::tooltip`, mitcad#4943): a
short line, in the command's words, that says what the row takes or does
beyond its label: what is picked, what a value measures, what a choice's
options do, what an empty value means. The ctest `repo.panel-tooltips`
(`tools/panel-help/check-panel-tooltips.py`) lists the rows without one.
The exceptions: a Flip row (the panel's own *Flip the direction*), a
disclosure (*More*, whose label is what it does), an fx toggle (whose
label is its tooltip), an input picked in a window beside the panel
(`withWindowPick`, which has no row), an input never shown (its
`withVisible` always false), and a row whose label says it all,
marked with a
comment `// No tooltip: <why>` on the line above its call. An input a
helper function returns is not read there: the helper's callers give it
its tooltip. The section a
Help button opens is checked by the ctest `repo.guide-sections`: each
heading `GuideSections.cpp` names is a heading the guide has once.
