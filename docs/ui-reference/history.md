# Message history, hints and dismissal

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

- **No empty start.** A message built from what was typed names the typed
  text only when there is some: an empty value says *Enter a value.*, never
  *: Enter a value.*
- **Stub.** When the message fades or is closed, a dimmed one-line stub
  of the latest message (its icon, word and text) stays in the band's
  place, which keeps its height, so the cards above do not move. A click
  on the stub opens the history. Only a problem (a warning or an error)
  or a message that came with a button leaves a stub: a routine notice (a
  hint, progress, information or a success without a button, such as an
  export's confirmation or a command's *Done*) leaves nothing when it
  fades or is closed, and the band frees its row and gap for the cards
  above it, the navigation bar moving down above the timeline
  (mitcad#3203). Its way to the history is View › Message History (below),
  which does not depend on the band or on the navigation bar.
  **The stub's ×** (mitcad#5787) dismisses it: the band shows nothing and
  frees its row and gap as after a routine notice, until the next message
  the band shows (a hint kept out of the band brings no stub back). The
  history keeps the message, and a row with *Details…* still opens them;
  a later warning shows in full as before. Its tooltip says where the
  message stays.
- **History.** The session's messages, newest first, each with its time,
  its level's icon and its text (a message repeated at once is one row
  with a count), at most 500, in memory only. A message about a feature
  selects the feature when its row is clicked, without saying its error
  again. Esc or a click elsewhere closes it. In the Docked layout the
  status bar keeps its line (the level's icon and the text, until the
  next message) and its history button opens the same history.
  **View › Message History** opens it in either layout whatever the band
  shows: a message in full, the stub or nothing (mitcad#2864); a way to
  the history never depends on what the band shows.
  **Its list scrolls inside the panel** (mitcad#5787): the panel stays
  within the window's part of its display, never lower than its title and
  the list's least height, and opens at its top, the newest message; a row
  never makes the list wider than the panel (its text gives way to the
  vertical scroll bar's room, measured in the style in use, macOS's
  transient bar too), so the whole bar is drawn within the panel's frame
  and drags through the list, also in a short window.
- **Warnings at the pointer: the one opt-in exception to Place**
  (mitcad#4510, GitHub mitcad/Mitcad#1576; `framework/PointerNotice.hpp`,
  `MainWindowPointerNotice.cpp`). With **Preferences › Appearance › Warnings
  at cursor** on (off by default; **Show for** a duration in ms, 1000 by
  default; **Position of warning** Close or Auto, Auto by default; both
  enabled only while it is on), a warning the window posts, and an action
  the edit guard refuses (an error whose text is the window's
  `changeBlockedReason` or `readOnlyReason`: Rename from a Browser row or
  a timeline item while a sketch or a command is open), also shows in a
  notice beside the pointer that asked for it: the same text, level, icon
  and word as the band (`noticeLevelText`), on the level's fill
  (`noticeFill`) with its color as the border, `kControlRadius` corners,
  in the app's theme, read out as an alert; a tool-tip window that takes
  neither the focus nor clicks and closes after its time. The pointer's
  origin is captured before the action runs: the press or the context
  menu that asked for it (a menu's entry counts from the right click that
  opened the menu; a floating panel's button from its press), with the
  row or item under it; else the pointer over one of the window's own
  windows while the application is active. **Close** puts the notice as
  near the pointer as it fits, clear of the pointer (an arrow down and
  right of its hot spot, a cross around it); **Auto** also keeps it clear
  of a protected region, the row or item the action was for with a
  margin and a zone of 96 × 48 px around the click. The nearest place
  above, below, right or left wins, moved along its edge to stay within
  the usable area of the pointer's display (a second display, another
  scale). Without an origin or without room the notice is not shown and
  the message keeps its usual place only. A warning shown at the pointer
  leaves the band its stub at once (logged `(at pointer)`); an error, a
  refusal too, keeps its persistent presentation in the band and the
  Docked status line, and a message with a button never goes to the
  pointer. The history records each message once, under the same rules
  (a refusal is marked, `MessageEntry::refusal`). A command panel's own
  message box is unchanged. While the option is on, the 3D view's, the
  Browser's and the Timeline's context menus end with **Show Warning
  History** after a separator (not the sketch's menu of a lone line or a
  placed dimension, which holds only that item's entries, mitcad#5781):
  the warning history, the history's rows
  limited to warnings and refused actions, newest first, titled
  *Warnings*, in a frameless tool window of its own (not a popup) at the
  right click on its display, at most 520 px wide (as Command Search),
  as high as its rows up to 60 % of the display; its header drags it
  within the display; Esc, a click outside it or another application
  closes it.
- **What the Docked status bar shows has a place in Floating**
  (mitcad#2864). The summary of a recompute the user asked for
  (Recompute All: the count and the time) is a hint in the band and the
  history, under the rules above; the summary after every other command
  stays on the Docked line only, as it would fill the history. The
  OpenGL renderer of the Docked readout is in Help › Diagnostics.
- **Another design.** Starting, opening or otherwise replacing the
  window's design (New, Open, Open Recent, a file from the system,
  recovery, an import into a new design) clears the band: its message,
  an error too, and its stub go, and the band shows nothing until the
  next message (mitcad#1174). The Docked status line is cleared the same
  way. The history keeps the messages.
- **A missed click is a hint.** A click that picks nothing (a drawing
  pick off the views or away from their edges, a light aimed at no face)
  says what to click as a hint, which fades: it is no error and shows no
  *Failed:*.
