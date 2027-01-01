# Message band and actions

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

### The message band

Where the window's messages are shown and kept (mitcad#1042,
`app/framework/MessageLog.hpp`, `MessageBand.hpp`):

- **Place.** In the Floating layout, a band right above the timeline,
  as wide as it and at least as high, room for two lines of text. The
  other cards end above its row while the band shows a message or a
  stub; with neither, the row is free (mitcad#3203). No message box appears under the
  button or the field that was used: a command panel shows its own
  errors in its own message box.
- **Content.** The level's icon and word (*Failed:*, *Warning:*), the
  text in the level's color role, wrapped to two lines and only then
  elided at the end (the whole text in the tooltip), and a close button:
  the shared close mark (Icons, "The close mark") on the cards' flat
  small button, in the middle of the row as the icon and the text are, for
  a message on one line or on two (mitcad#2182). The stub has the same
  close button at the row's end (mitcad#5787): a click on the stub opens
  the history, a click on its × dismisses it (Stub, below).
- **Lifetime by level.** A hint, progress, information or a success
  shows for 6 s, a warning for 10 s. An error stays until the user
  closes it or starts the next command: a command with a panel, a tool,
  or an edit of a feature; an action (Undo, a view, Save) leaves it, but
  another design clears it (below). A
  message of a lower level does not replace an error or a warning that
  shows; it goes to the history only. A newer message of the same or a
  higher level replaces it.
- **An error goes with its source.** An error raised by something that is
  open only for a while, a sketch's inline value editor, a sketch tool, the
  sketch itself or a command panel, goes when that closes (mitcad#1621):
  the editor closed or its value taken, the tool ended or another one
  chosen, the sketch finished, the panel's OK or Cancel. It turns into the
  stub, and the Docked status line is cleared too; the history keeps it.
  An error that the closing itself raised (a tool that ends on its own
  failure) stays, as it says why. Errors from elsewhere (a failed feature,
  an import, a refused file) keep the rule above.
- **An error put right goes** (mitcad#2181). When the cause of a shown
  error has been fixed, the band does not keep showing it, neither in
  full nor as the stub (the band shows nothing until the next message),
  and the Docked status line is cleared of it; the history keeps it,
  marked *(put right)*. A refused command on a parameter (add, set,
  rename, delete, from Edit Parameters or a field) is put right by the
  next successful command of the Parameters dialog or of a parameter
  field; a failed feature's error by the feature computing again (an
  undo, a changed parameter, an edit). Any other refused model command
  (mitcad#3715: Reorient Design, from its dialog or an agent's MCP call)
  is put right when the same command next succeeds on the same target:
  the same feature, object or component it acts on, or the whole design
  for a command on the design. Its success on another target, another
  command, Save or another action leaves the error, by the lifetime rule
  above. A dialog that previews a command (Reorient Design) shows a
  refused preview in its own details, not in the band, and only its OK
  counts as the command's success; Cancel leaves no error behind.
- **What an agent sees of it** (mitcad#4286). An AI assistant reads what
  the band shows, in full or as the stub, with its text and level
  (live MCP's `ui_state` `message_band`, [docs/mcp.md](../mcp.md#the-message-band)),
  apart from the status line, which a later message replaces while an
  error stays. An assistant may close the message shown in full as the
  close button does (`ui_close_message`): the same stub, the same
  history, the log naming the agent; nothing else about the band is
  open to it.
- **Checked before, not refused after** (mitcad#2181). A dialog that adds
  or changes what the model checks (Add User Parameter's expression)
  checks it while it is typed: the problem in words under the field, the
  part it is about marked in the field (the wavy underline in the error
  colour that Edit Formula marks its error with), and OK disabled while
  it is wrong, so the dialog does not close on something the design
  refuses. Expression errors say what is wrong and where in words ("The
  expression of cabinet_lenght uses table_lenght, which is not a
  parameter. Did you mean table_length?"), never a parser's byte offset,
  and a refusal that names its parameter is not prefixed with the name
  again.
- **A hint about the design view stays in the design view** (mitcad#3542).
  The Start page has its own guidance under its title; a hint that tells
  what to do in the 3D view (the new design's "Create a sketch to start
  modeling…") does not show in the band or the Docked status line over
  the page: the page takes it away when it shows (the history keeps it),
  and it comes back when the page is left for the same empty design.
  Notices about the window itself (conflicting saved shortcuts), warnings
  and errors stay.
- **Hints can be kept out of the band** (mitcad#4535). Preferences ›
  Appearance › *Show hints in the message band*, on by default; off, a hint
  (the Hint level: a tool's or a drag's prompt, a command's *Done*) goes
  to the history only and the band goes on showing what it showed (in
  full, its stub, or nothing). It is decided once, where the band takes a
  message (`MessageLog::add`), never per caller. Every other level, a
  message with a button and a sketch's notice (what an action did, at
  whatever level it was raised) still show; the Docked status line, which
  does not cover the view, shows every hint as before. View › Message
  History is where the hints kept out are seen; no second list of them
  is made.
- **A message's button.** A message carries one button at most (Update,
  Open Linked Design, a sketch refusal's Replace, mitcad#2090): beside
  the close button in the Floating band, after the message in the Docked
  status bar. What it does is one undo step, and it checks first that what
  the message was about is still as it was. A message with a button does
  not fade; one raised by a source goes with that source, as its error
  does, and its button with it.
  **A message with details** (mitcad#4397: a send's warnings behind
  their count) is no message with a button: it keeps its level's
  lifetime and stub, and its row in the message history, in both
  layouts, ends with *Details…*, which stays whole while the text gives
  way to it, and opens the details when clicked (the row's tooltip says
  so; the history closes). Where the details are only a list of what an
  export or an import says, they go there rather than onto the band.
  **One exception: the linked-source notice** (mitcad#3617). The notice
  of an edit refused on a linked component (*part is linked from
  part.mitcad*) carries two buttons where its linked design can be edited
  here: **Edit in Place** before **Open Linked Design**, the same kind of
  button side by side, in the same places in both layouts (the second
  button the message's own, the first right before it); the text gives
  way to them in a narrow window, so that both stay whole and reachable.
  Edit in Place shows only where the context menus offer it (a linked
  design, not a library part, a file the user can read, a window that is
  not read-only) and for a linked design known for sure (its uid, or the
  one component the refusal's name and path match); it checks the
  component and the window again when pressed. Every other message keeps
  one button.
