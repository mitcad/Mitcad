<!-- SPDX-License-Identifier: MIT -->
# OK and Share with AI: a command panel's third button (mitcad#7113)

Add Comment's panel has **OK and Share with AI** beside **OK** and
**Cancel**: it adds the comment as OK does and approves it, with its images,
for the AI assistants on this computer. OK and Enter add it without: it
waits for the review
([AI assistant content](../../docs/mcp.md#ai-assistant-content-instructions-approvals-and-their-limits)). Retarget
Comment has no such button, and the comment dialogs keep their check box.

- **`CommandDef::okThen`** (optional, off without a `label`): `label`,
  `tooltip`, `keys` (its own, the first shown in the tooltip),
  `agentRefusal` (what an agent that clicks it or types its keys is told,
  after the label), `changedHint` (below) and `done(command, answer)`,
  called with the last of `build`'s commands and the model's answer to it,
  after the panel has closed and its "Done." is shown, so that a message of
  `done` (not shared, the approval could not be saved) stays. For a new `modelCommand` whose OK runs `build`'s commands;
  not for an edit, nor with `apply`, `accept`, `okBy` or `closeOnly`. It is
  no Apply: it finishes the command, in OK's one undo step.
- **The button** (`commandOkThen`) is enabled exactly when OK is, never the
  default and never has the keyboard focus. OK and Cancel stand together at
  the bottom right in the platform's order, where any panel has them, and
  this button before them (`framework/WrappingButtonBox`), so it is never
  where OK is expected. Where the panel is too narrow for the three, it has
  a line of its own above the others, and the Floating card grows by that
  line (`commandContentHeight`); in the Docked panel the inputs scroll in
  the rest. The lines are a `QLayout`'s: `QWidgetItem` asks a widget that
  has a layout for its height at a width through that layout, never through
  the widget's own `heightForWidth`.
- **Its keys** are Alt+Enter, Option+Return on macOS (`shareCommentKeys`);
  Ctrl+Enter is OK in a panel's text box of several lines. They are an
  action of the window (`CommandPanel::okThenKeys`) that goes with the panel
  and is enabled when the button is, and reserved
  (`command.accept_and_share` in `fixedShortcutBindings`), so no command
  takes them.
- **The press** is passed as an argument, `commitPress(then)`, never kept
  beside it: while a press waits for the model, `m_okThen` belongs to that
  waiting press (`waitToCommit` writes it with every request,
  `resumePendingCommit` takes it). OK, Enter, a refusal and Cancel leave
  nothing behind.
- **Only the user presses it.** `agent::markUserOnly` marks the button and
  the action of its keys. `mcpClick` and `mcpType` refuse a target with the
  mark (`agent::userOnlyRefusal`), and `mcpType` its keys wherever the
  keyboard is, also while the button is off (`agent::userOnlyKeyRefusal`),
  before anything is posted. `ui_command`'s OK calls `commit()`, the plain
  one.
- **Just after an agent changed the panel** the button takes no press: the
  user may not have read what stands there now, or the button just came
  under the pointer. Every MCP call that may change the window, and every
  input an agent fills in, calls `CommandSession::noteAgentChange`: a press
  that still waits for the model goes on as a plain OK, and for 500 ms after
  the change and its preview (`MITCAD_TEST_AGENT_HOLD_MS` for a test) a
  press only shows `changedHint`. Calls that read, and refused ones, do not
  count.
- **What is approved** (`MainWindow::shareAddedComment`): the comment with
  the id in `add_comment`'s answer, through `shareOwnComment`, and only
  while its text and its images' SHA-256 are the ones sent; else a warning
  says that it waits for the review.
- **Logs:** `Panel Add Comment third button at x,y, on one line` (`on its
  own line`), with `commandOk`, `commandCancel` or `commandOkThen` among
  `Panel Add Comment inputs clipped: …` when one is cut; `Add Comment: OK
  and Share with AI pressed` (`… not taken, an agent just changed the
  panel`, and `… takes a press again` when that time is over); `AI assistant
  content: approved one item`, then `Comment C3 shared with AI assistants as
  added`, only once it is approved (`Comment C3 not shared with AI
  assistants: it is not as it was added`); for an agent `MCP refused: OK and
  Share with AI is for the user alone: …`.
- **Tests:** `tools/ui-add-comment-share-test.sh` (Docked and Floating,
  light and dark, wide and narrow, its keys, an approval that cannot be
  saved), `tools/ui-agent-content-test.py` (what an agent tries, a press
  just after it changed the panel, and what it reads after the user's
  press),
  `tools/ui-scripts/comments-thread.mitcad-ui` (also Windows and macOS) and
  the unit test `wrapping_button_box` (each platform's order, the keys an
  agent may not type).
