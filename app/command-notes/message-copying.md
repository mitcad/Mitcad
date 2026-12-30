<!-- SPDX-License-Identifier: MIT -->
# Messages copied and read whole (mitcad#7827)

The message band, the Docked status line and the message history (also the
warning history) share one context menu, `execMessageMenu`
(`app/framework/MessageMenu.hpp`); what it copies comes from
`app/framework/MessageText.hpp`, always from the entry's text, never from
what the widget shows. For the band and the history themselves:
[COMMANDS-2.md](../COMMANDS-2.md), "The message band and the message history".

- **Copy Message** (`messageWholeText`): the level's word, the whole text
  with its line breaks, `(×N)` for a repeated one and `(put right)`.
- **Copy All Messages** (`messagesText`): the rows the history lists, the
  warning history its own, newest first, one line each after its time.
- **Copy File Path**, or **Copy File Paths** (`messageFilesText`): only for
  a message with `MessageEntry::files`, one path per line in the system's
  form. The paths are data from whoever raises the message
  (`DocumentHost::showFileStatus`), never read from the text: Open Linked
  Design and Edit in Place on a file that is not there or cannot be
  opened; the lines of linked designs that were not read (`unread_files` of
  `update_links` and `update_link` in
  `core/model-api/src/reference/linked-designs.md`, through `linkLines`);
  Locate Missing File's result and refusal; an import's files not found
  (`missingFilePaths`, as the assembly saved them) and a drawing's external
  references not found (`xrefs.missing_files`).
- **Show Whole Message**: for a history row whose text does not fit,
  checked while it is unfolded.

**The history's keyboard.** The newest row is the current one as the history
opens and has the keyboard (`MessageHistory::setCurrent`); Up, Down, Home,
End, Page Up and Page Down move it, Enter and Space do what a click does.
The history takes its keys as `ShortcutOverride`, so that no shortcut of
the window runs, and the Copy key (or the key at its place in a non-Latin
layout) copies the current row, never the selected components. Closed, the
history gives the keyboard back to what had it.

A click on a row that is about no feature and has no details unfolds it to
its whole text, wrapped, and folds it again; the panel grows upward for it
within its usual height (`MessageHistory::refit`).

Logged: `Message menu: <entries>`, `Message copied: <n> characters`,
`<n> messages copied: <n> characters`, `Message file path copied: <n>
characters`, `Message history current row: <i>`, `Message history row <i>
unfolded: <n> lines`, `Message history row <i> folded` (then the rows'
places again) and, Docked, `Status message at x,y`. The AppKit frontend's
band has none of it.

Tests: `app/tests/message_text.cpp`, `app/tests/link_lines.cpp`,
`tools/ui-message-copy-test.sh` (Floating; its Docked twin the status line).
