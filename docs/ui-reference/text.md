# Text style and localization

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

## 2. Text style

1. **Capitalization.** Title Case: command labels, menu items, push
   buttons, dialog and window titles, tabs, groups, command-panel input
   labels (a check box in a command panel or a palette is such an input:
   *Repeat Finishing Pass*, *Holding Tabs*; the maintainers, 4.12.2026),
   column headers. Sentence case: checkboxes and radio buttons in dialogs,
   Preferences and cards (*Use a 3D mouse*), form-row labels, section headings (inside dialogs, cards and side
   panels alike: *Ready to render*, *Saved views*, *Image*), tooltips,
   messages, placeholder text. A section heading is never forced into
   capitals, neither in its text nor by its font
   ([Typography](type.md#10-typography)). One label is spelled one way everywhere it appears:
   a state or place a list, filter or tooltip names is in sentence case
   in every one of them, also as a menu entry (*Rolled back*, *Import
   notes*, *This design*, *My library*); inside a Title Case label it
   takes that label's case (*Components in This Design…*).
   Title Case keeps articles, conjunctions and short prepositions in
   lower case inside a label (*a, an, the, and, but, or, nor, as, at, by,
   for, from, in, into, of, on, onto, per, to, via, with*): *Save as
   Mesh…*, *Save as Copy…*, *Insert from Library*, *Move to Component…*,
   *Pitch from Walls*. The first and the last word are capitalised
   (*Save As…*, *Look At*).
2. **Ellipsis.** "…" (U+2026) on every command, menu item and button
   that needs more input before it acts (a dialog, a file chooser, a
   picker); never "...". The label is the same in the `CommandDef`, the
   menus and both frontends.
3. **Spelling.** American English in all user-facing text, labels and
   prose, the user guide and the README included: *color*, *center*,
   *meter*, *license*, *canceled*, *modeling*, *favorite*, *miter*,
   *gray*, *analyze*. A UK/US choice can come with localization. Stored
   ids keep their spelling (`centre`, `mitre`, `licence` in a library's
   manifest); search keywords may list both.
4. **Verbs.** *New* creates an empty object of its kind (New Component,
   New Design…); *Create* derives objects from others (Create Components
   from Bodies, Create Drawing…); *Add* puts an item into a list or set;
   *Insert* brings something from outside (a file, a library component);
   *Place* positions a component. *Delete* removes design objects,
   *Remove* list rows, *Clear* selections and contents. *Edit* opens an
   object for change (*Edit Parameters…*). *Export* writes another format
   (*Export DXF…*). *Reset to Defaults*.
5. **Messages.** A failure starts with *Could not …* and says what was
   not done and why ("Could not write %1: %2"); *Cannot …* only for
   something that is never possible. Full sentences with a period in
   status lines, panel messages and dialogs; tooltips without a period.
   `CommandDef` tooltips describe in the third person ("Starts a
   sketch…"); widget tooltips may be imperative. No "please", no
   apologies.
6. **Names in messages** are unquoted; a name that could be misread
   (empty, with spaces at its ends) gets curly quotes “ ”. Core messages
   follow the same rule once they reach the user. A visible name of a
   parameter, feature, component, body, table, material, library item or
   version stands unquoted (`unknown parameter d9`); a value the user
   typed that may be empty or misread, such as a text, a character, an
   operator, an expression or a word that is not one of the choices, gets
   curly quotes (`unexpected character “,”`, `unknown axis “q” (x, y or
   origin)`). Quotes that belong to a syntax stay as the syntax writes
   them: an expression's text literal (`'Black'`), a STEP string.
7. **Units and symbols.** A space before a unit ("12 mm"), "°" for
   angles shown to the user ("deg" only in expressions), "×" in sizes
   and counts ("200 × 300 mm", "3 × Wood screw"), "Ø" for diameters, the
   decimal point. A size in a message or a panel's line never breaks
   inside: its spaces are no-break spaces (U+00A0), in the model's
   messages too (mitcad#2691: "246 × 246 mm" broke after "246 ×"). A line
   that names a room smaller than what it is cut from says so ("within 246
   × 246 mm (the bed less the margin)"), not the bed's own name. A designation keeps its own form ("M10x1.5",
   "608 (8x22x7)" as a stored name).
8. **Menu paths and pages.** "›" between levels; a page as *the
   Diagnostics page of Tools › Preferences*. Shortcuts through
   `QKeySequence::NativeText`, never a hard-coded "Ctrl". A key sequence
   (keys pressed one after the other, mitcad#2095) is written as that
   text writes it, its keys separated by a comma and a space (*G, L*);
   where one command's several keys are listed and one of them is a
   sequence, the keys are separated by "; " (*G, L; F3*), else by ", ". A
   key that is the start of another is named with its command in brackets
   (*E (Extrude) is the start of E, X (Line) in the 3D view. Change one of
   them.*).
9. **The program's name.** MitCad in every message, window title and
   log line (see [The program's name](terms.md#the-programs-name)).
10. **One source per string.** The AppKit frontend takes labels from the
    `CommandDef` or a shared `tr()` source; no `@"…"` user-facing
    literals outside system menu items.
11. **Tooltips** say in one short line what the control is or does; the
    limits and the ctest `repo.tooltips` are in
    [the code conventions](../development.md#code-conventions). A command
    disabled by a condition of its own says why in its tooltip while it
    is (`CommandDef::disabledReason`, mitcad#2446): "Flat Pattern View:
    the design has no sheet-metal body", a lowercase reason after the
    name. A menu whose rows are commands shows their tooltips
    (`QMenu::setToolTipsVisible`, mitcad#5524): the toolbar groups'
    menus, their submenus and split buttons' arrow menus show the same
    text as the command's button; a row that is no command sets no
    tooltip of its own and shows none. A tab's own groups
    (`Ribbon::createContentGroup`, the Render workspace's, mitcad#5582)
    show their menus' and submenus' row tooltips likewise.
12. **Counts** (mitcad#1758). A count goes into its text as `%n`, with the
    count given to `tr()` (`tr("%n face(s)", nullptr, faces)`), so that
    every language shows its own forms ("1 face", "3 faces";
    [translations](../translations.md)); never with `.arg()` before a word
    whose plural is in brackets ("%1 face(s)"), which shows the brackets
    in every language. A text with two counts is made of parts, each
    with its own `%n`, joined by a text of its own. The model's messages
    (Rust, `core/`) have no `%n`: they write one whole message for one
    and for several (`a key of the new scan was not shown`, `{n} keys of
    the new scan were not shown`) or put the count after a colon (`files
    written: {}`); `repo.model-messages` refuses a count before a
    bracketed plural in them (mitcad#1759,
    [translations](../translations.md#the-models-messages)).
13. **Mnemonics** (mitcad#2727). Labels and buttons keep their `&` for
    Windows and Linux, where the letter is underlined as the style shows
    it; on macOS, which has no mnemonic convention and where Qt takes no
    Alt shortcuts, no letter is underlined (the application's style
    answers `SH_UnderlineShortcut` with 0). A letter is used once on what
    is shown together (a dialog, a page of Preferences): Alt then goes to
    one control, not to two in turn (mitcad#3068). A label for which every
    letter is taken goes without one, with a comment saying so; a new
    control may move another's letter to free one. The test-driver step
    `expect-mnemonics-unique` checks a dialog, and
    `tools/ui-preferences-mnemonics-test.sh` every page of Preferences in
    both layouts.
14. **A field's established terms** (the maintainers, 3.12.2026). Where a
    trade has a settled word for a thing, MitCad uses that word, so that
    people who know the trade find it under the name they know: in CAM
    *stepover*, *stepdown*, *feedrate*, *finishing pass*, *lead-in*,
    *ramp*, *adaptive clearing*, *work zero*; in sheet metal *K-factor*,
    *bend allowance*, *relief*; in drawings *datum*, *section view*. A
    settled word is one the trade's literature or more than one tool uses,
    not one program's own feature name or brand: those are not copied, and
    other programs are not named in user-facing text. The word keeps this
    page's text style (rule 1, capitals and ellipsis), and where it sits
    (group, panel, order of inputs) follows this page, not another
    program's layout. Report a conflict with a shared term separately.
