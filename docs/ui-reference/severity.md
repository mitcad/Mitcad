# Severity, confirmations, imports and repair

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

## Outcomes

| Level | Qualifies when | Examples | Word in the UI |
|---|---|---|---|
| **Error** | The result is missing: the work stopped, and the user must act to get it. | A feature that produces nothing; an export not written; a configuration change refused; a file that cannot be read; conflicting constraints; a sketch that did not converge. | *Failed* for features and commands, *Refused* for configuration changes, *Could not …* in messages |
| **Warning** | It ran, but something is wrong or left out; the user should check it. | A fillet that lost some of its edges (one that produces nothing is an error); a partial or fallback import; skipped import items; a broken annotation; geometry outside the build volume; overhangs; redundant constraints; an export that dropped textures. | *Warning*; *Broken* for annotations |
| **Information** | A neutral fact that needs no action. | "Done.", an option adjusted automatically to an allowed value, an import note, unmet inactive constraints. | none |
| **Success** | Only where the user asked for a check and the answer is yes. | "Connected", "fits", "up to date" after Check for Updates. | ✓ |
| **Hint** | The next step of a running command; not a severity. | "Pick a face", the mode banner. | none |
| **Progress** | Work in progress; not a severity. | "Computing inspection…"; a panel's preview being computed is its busy mark, not a message | none |

**A pick still to be made is a hint** (mitcad#4890, GitHub
mitcad/Mitcad#1648). A command panel that waits for a pick says so as a
Hint, plain gray text without the box, the icon or *Failed*, in the
command's own words ("Select edges of the face."), on the status line
too, with OK off; never as an Error. That holds whether the row needs
its picks (its `min`, which also makes it read *Select*, not *None
(all)*) or the command's build names the empty row in its message. A
row whose picks are of the wrong kind or body, a value the command
cannot take and a refusal by the model stay Errors at once, so that the
preview and the message agree before OK; errors are not held back until
OK is clicked. A click on an item the active row refuses, when the row
has no words of its own for it, puts what the row wants on the status
line again.

**States are not severities.** *Suppressed*, *rolled back*, *inactive*,
*hidden*, *pending*, *driven* (a dimension) and *By formula* (an option)
describe an object, not a problem; they are drawn as states (dimmed,
struck, dashed) and never with error or warning colors or icons.

**Where the levels come from.** A feature's level comes from one
function of the model (`feature_level`, `feature_notices`): failed an
error, built with warnings a warning, an import note alone information
(it no longer makes the feature a warning or counts as one). The
queries give a feature's `level` and `notices`, and its `error` carries
only a failure. Command and query results list their warnings as
`notices` (the old `warnings` key stays for one release). The importers
map their outcomes onto the levels: what came in as asked is
information, partial, fallback, skipped and not imported items are
warnings (with a count), an item of which nothing could be built is an
error; their own words stay in the report's rows. The import report's
rows each carry a status of their own (mitcad#1893,
`core/import-base/src/report_status.rs`), drawn as the success check, the
warning or the error badge with its meaning as the tooltip: an item
skipped for a reason other than the file's own (suppressed, rolled back,
without geometry) and a body missing or not valid are errors there, a
body within 0.01 % of the file's volume matches it. A broken annotation is
a warning; a sheet metal body's invalidation an error and its blockers
warnings; a sketch that did not solve an error, its redundant
constraints a warning, its unmet inactive constraints information.
`core/model-api/src/reference/core.md` ("Notices") has the JSON.

**One presentation per level** (`app/framework/NoticeLevel.hpp`, read by
the Qt chrome and the AppKit chrome alike):

| Level | Icon (Qt badge / AppKit SF Symbol) | Word | Color role | Message band | Command panel |
|---|---|---|---|---|---|
| Error | red circle with "!" / `exclamationmark.circle.fill` (the one error symbol) | *Failed* | error | icon, word and text, until closed or the next command | in a box of the error fill (#fbe3e3, dark #4a2025) with the icon and *Failed:* |
| Warning | yellow triangle with "!" / `exclamationmark.triangle.fill` | *Warning* | warning | icon, word and text, 10 s | in a box of the warning fill (#fff1c8, dark #4a3a14) with the icon and *Warning:* |
| Information | blue circle with "i" / `info.circle` (where an icon is needed: an import note's timeline badge) | none | secondary text | text, 6 s | plain gray text |
| Success | green check / `checkmark.circle.fill` | ✓ | success | icon and text, 6 s | plain text |
| Hint, Progress | none | none | secondary text | text, 6 s | plain gray text |

Presentation rules:

- Every error and warning carries an icon or a word as well as a color.
- A warning stays a warning on every surface (status line, Floating
  message band and its history (Qt and AppKit), command panel, Browser,
  Timeline, selection card, tooltips, the render view's messages, the
  Configurations window's cells and the Rules page's status line, the
  Annotations window); the issue buttons' reveal shows a feature at its
  own level.
- In the command panel an error or a warning sits in its highlight box
  the panel's width, kept while the problem lasts (until the value is
  fixed or the selection changes); hints and progress stay plain text.
- **The required-pick prompt above the fields** (mitcad#3467, Blend
  Curve; `CommandDef::pickPromptAbove`): a deliberate exception to the
  hints' secondary text for the Hint that says which selection input is
  still to be picked ("Select Curve 1."). It sits under the panel's
  title, 4 px below it, above the fields, in the window's primary text
  (`Text`, the theme's role in light and dark, never a literal white) at
  body size in DemiBold, wraps in a narrow panel and follows the picks:
  the next input's prompt once one is picked, gone once every input has
  its picks, back when a pick is cleared. Its words are the Hint's own and
  it is not shown again among the messages under the fields. The same in
  the Docked and the Floating layout; a frontend without the place keeps
  it with the messages. Only the commands that ask for it; every other
  hint stays plain gray text under the fields.
- A confirmation of something that cannot be undone (delete, discard
  changes) is a Warning dialog; any other question is a Question dialog
  (informational on macOS); an error (a file not read or not written) is
  a Critical dialog, shown once.
- A confirmation that ends what a tool keeps editing as one whole, so
  that the tool no longer edits it, is a Warning dialog too, even though
  Undo takes it back (mitcad#4578: editing one feature of a Build mount on
  its own turns the mount into separate features). It is asked every
  time, with no "do not ask again"; the title names the action ("Edit on
  Its Own"), the text the item, the informative text what is lost and
  what Undo does; its buttons are the action's word (**Continue**) and
  **Cancel**.
- **A design's file that someone else edits or changed** (mitcad#5170).
  A change of the open design's file on the disk is a Warning in the
  message band, once for each change, and nothing is read again unasked.
  A save that would write over such a change is a Warning dialog with
  **Overwrite**, **Save As…** (the default) and **Cancel**. A lock someone
  else holds opens the design read-only with the read-only window's banner
  and a dialog titled *Edit Lock* that names them, their computer, since
  when and when they were last active, whose default keeps the design
  read-only; **Take Over** is in the dialog and in the banner. A lock that
  cannot be taken never stops editing: an Information message says so.
- Every export and import reports its warnings the same way: a status
  line warning with the count, and the details in its report.
  Send to Slicer's report (mitcad#4397) is its last line with the count,
  *Sent 1 plate to Bambu Studio. 1 body on its print bed face. 2
  warnings.*, never the warnings themselves in the band or the status
  line, and **Send Details**, the import's Details view, with that line
  and the warnings one per line; the message history's row of the line
  opens it (the band's message itself has no Details… button: a button
  would keep it from fading, and a send's warnings are no question
  waiting for an answer). A warning about a slicer's settings names
  them by the key table's plain names and counts the rest (*Nozzle
  diameter and 3 other settings: …*, *3 settings: …*), never a raw key;
  a warning only says what is wrong with the result and what to do, not
  how the export left something out on purpose (the preset's
  bookkeeping it never writes).
- A drawing's fonts substituted or not found (mitcad#4903) are reported
  the same way, once when the drawing opens: one status line warning
  with their count, *4 fonts of the drawing substituted or not found.*,
  never a message per font, and nothing when every font is there; its
  row in the message history opens **Font Substitutions**, a line per
  font saying what it is drawn with and why (*simplex (text style
  Title): drawn with romans.shx, a font of its family.*), the fonts not
  drawn apart, then the font folders. File names of fonts are what the
  user looks for in the folders and appear there, not in the warning.
- A drawing's external references not found when it opens (mitcad#5192)
  are said the same way: one status line warning with their count, *1
  external reference of the drawing not found.*, a sentence of its own
  for those not loaded for a loop, nothing when every one was loaded;
  neither the references' names nor their paths are in it.
- Update and chat notices use the levels: an update that was not
  installed is an error, never shown as a success.
- The message band's times are its own (below), the same in the Qt and
  the AppKit chrome (mitcad#1098).
- **A drawing view out of date** (mitcad#3649: a whole design's or
  component's view that does not show placements added since, or whose
  recorded bodies are gone) is a Warning on each of its surfaces, the
  same words everywhere ("8 bodies not shown", "1 recorded body gone",
  counts with `%n`, never names): on the sheet a marker beside the view's
  box, a button with the warning's triangle and the words on the warning
  fill with the warning's text and ring (`WarningText`, `WarningFill`),
  the same size at any zoom, put clear of the other views, their labels
  and the annotations (above the box at its left first, then at its right,
  beside it at its top, below it), its accessible name the words; a click
  on it selects the view and scrolls its panel to *Update from Model*,
  which takes the keys. The view's panel says it in the warning's box; a
  view projected, cut or enlarged from it says so and offers *Select Base
  View*; the sheet's tab, the inactive ones too, and its row in the
  Drawings card carry the warning's triangle with the count in their
  tooltip and accessible name; the status line says it once. *Warn When
  View Is Out of Date* (on by default) turns all of these off for one
  view; the query still reports it. Exported files carry no marker unless
  *Include View Warnings* is checked (the Export menu, off by default and
  at every start), for review copies.

**An acknowledged warning where it is shown** (mitcad#1935, mitcad#3956):
a feature's warning the user acknowledged stays readable but no longer
claims attention. In a list or a menu it is dimmed (its icon grayed, the
words marked "acknowledged"); in a panel that shows the warning's text
(the Sketch Palette) the row keeps its place and its details: the words
"Acknowledged warning:" before the text, in the secondary text
(`InfoText`), the warning's triangle grayed, a link still a link, so the
level is never told by colour alone. Where a warning can be acknowledged
in a panel, a compact secondary button under the rows it covers, reached
with Tab, says so in the existing words (**Acknowledge Warning**, then
**Show Warning Again**), and each of those rows offers the same in its
right-click menu; the button's tooltip says how many warnings it takes
together. Warnings of the same panel that are not the feature's (a
sketch's redundant constraints) and errors keep their level and look.

### Repairing older designs: Auto Fix

The maintainers, 5.12.2026 (GitHub mitcad/Mitcad#1180). When a fix
changes what MitCad writes into a design, designs saved before the fix
can still hold what the older version wrote: a Mirror's repeated
symmetries, a reference a sketch change renamed. Their repair is always
**Auto Fix** (mitcad#1223; *Auto Fix* in `app/COMMANDS.md` and
`core/model-api/src/reference/README.md`):

- The design keeps a warning that says in words what is wrong, and the
  warning offers Auto Fix where every warning that Auto Fix can fix does
  (the feature's tooltip, its timeline and Browser menus, the warnings
  badge).
- Auto Fix writes the repair into the definition in one undo step and
  says what it changed; the design's shape and intent stay as they were.
  What it cannot change without changing the result stays, with its
  warning, and Auto Fix says what is left.
- No command, button or dialog of its own for one kind of older fault
  (no "Clean Up Mirror Constraints"), and no repair written into the
  definition unasked when the design opens or computes. Reading an older
  file format (defaults for fields it lacks) is not such a repair.
- A change that fixes what MitCad writes says in the same change how
  designs saved before it are repaired, by this rule.
