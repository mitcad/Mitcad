# Preference links, field actions and Help

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

### A card's settings button

A command card whose command has settings in Preferences (the saved
preference a field's value or starting value comes from, mitcad#3246,
GitHub mitcad/Mitcad#857) has one settings button in its title row
(mitcad#5827; `PreferenceLinkButton`, app/COMMANDS.md "A card's settings
button"), for a new feature and an edit alike, and none after its fields.
The Sketch Palette and the 3D Sketch Palette have one too (mitcad#5804;
`PreferencePageButton`):

- **Place:** between Edit Parameters and Help, which stays last; in the
  palettes, which have no Help, at the title row's right end.
- **Look:** the `settings` icon, a flat icon-only button as the title
  row's other buttons; never a text.
- **Words:** its tooltip's first line, which is also its accessible name,
  names the setting by the window, its page and the setting's own label
  as Preferences shows them (*Settings: Preferences › General › Extrude
  starts with*; the window is *Settings* on macOS). The second line, also
  in its accessible description, says what the setting does in a sentence
  that fits an edit too (*The operation a new extrusion starts with; the
  open card keeps its own choices.*). The palettes' says the page: *Opens
  Preferences › Sketch*.
- **Keys:** the last Tab stop of the card, after its fields (mitcad#6317);
  Space, Return and Enter press it, never the card's OK. In the palettes
  Tab reaches it and Space presses it. A click leaves the keyboard where
  it was.
- **What it does:** opens Preferences (Settings on macOS, raised where it
  is open on another page) on the setting's page and sub-tab, the setting
  in view, painted as a search match with its label and given the
  keyboard; from the palettes, the whole Sketch page. The open command or
  sketch and its typed values stay as they are.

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
  the panel's other title row buttons (Edit Parameters, mitcad#564, then
  the settings button above); the title keeps the rest of the row. It is
  in the title row also where the pick prompt shows under the title
  (`CommandDef::pickPromptAbove`).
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
