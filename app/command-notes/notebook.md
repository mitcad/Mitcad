<!-- SPDX-License-Identifier: MIT -->
# Notebook (mitcad#8137)

The design's pages, links, Named Places and written to-dos. What they are and
what the commands take is in [the API
reference](../../core/model-api/src/reference/app-and-agents.md#notebook); the
to-dos' list, pins and dialogs are in [COMMANDS-3.md,
Comments](../COMMANDS-3.md#comments), a page on a sheet in
[notebook-page.md](notebook-page.md). The application never writes a page's
text by itself: each change is a command of the model.

- **Add To-do's quick entry** (`view/QuickTodo`,
  `MainWindow::startQuickTodo`): `comment.add` runs at once
  (`CommandDef::runsAtOnce`) as one line in the view (`quickTodoText`) at the
  place clicked, or in the view's middle for an item chosen elsewhere, always
  clear of the cards over the view (`quickTodoPlace`), also of one that comes
  later (`keepClear`). Enter
  sends `add_comment` (`add_component_todo` for a component), empties the
  selection and waits for the next pick; Esc ends it. Text that was not added
  stays in the line for the next time. **More…** opens the command's panel with
  the text. The panel opens at once in an empty design, in the AppKit window,
  for an agent's `ui_command` and for a chat's picture (`m_todoPanelWanted`).
  Alt+Enter is an action of the window while the line is open
  (`quickTodoShareKeys`), marked for the user alone.
- **The Browser's rows** (`browser/BrowserNotebook.*`, which has no window: the
  order of the rows, their menus and what each row stands for): the root's
  **Notebook** with **Open To-dos**, **Design Instructions**, the pages in
  their folders and **Named Places**; another component's when it has a page.
  An annotation has a row of its own under Annotations. The controller sends a
  chosen entry to `MainWindow::runNotebookAction`. A right click on the
  Notebook's, a page's and a Named Place's row keeps what is selected
  (`notebookMenuTakesSelection`, as a selection set's row): **Pin to…** and
  **New Named Place** take it.
- **The page's panel** (`notebook/PagePanel`: a dock, a card in the Floating
  layout, a window beside the AppKit one). `PageText` holds the page as the
  user sees it, without the to-dos' markers; what is shown formatted in each
  line comes from the model (`notebook_page` with `editor`), so no second
  Markdown reader is in the application. Only the cursor's line shows its
  signs. Tab pushes a list's line in, but not while the keyboard only passes
  through with Tab (`m_tabbedIn`). A stretch of writing is saved with
  `edit_page` (`continues` keeps it one undo step) when a to-do's line is left, when the keyboard leaves the
  page, and before a command, Undo, a save and a close
  (`MainWindow::flushNotebook`).
- **Links.** `LinkOffer` is the list behind `[[` and `@`, in the page and in
  the chat's field; it asks `link_items`. While a page is written, a selection
  in the view offers what is at that place (`PagePanel::offer`). A pick for a
  pin or a Named Place takes what is selected, else waits
  (`startNotebookPick`). An item chosen is for the one link it was chosen for:
  `PageText` follows that link through the writing (`chosenLinks`) and the save
  says its line and column, as the page read while it is written does. The same
  text with another item chosen is saved too.
- **Pins** (`CommentPinOverlay`, `notebook/NotebookPins`): a to-do's is round
  with its number, a page's has the form of a page, a Named Place's a label.
- **Plan** and **Run** (`MainWindowNotebookAssistant.cpp`) give the chat a
  message whose task is its context. Text that waits is shown first
  (`notebookApproval`, kept from agents). Before the chat's first message
  they can be pressed too: the chat shows its privacy notice, and
  `chatContinue` sends the request (`ChatPanel::ask`). **Share what I write with AI
  assistants** (`agentsShareWhatIWrite`, settings `ai/shareWhatIWrite`)
  approves exactly the pieces that one save of the user's added
  (`AgentContent::ownItems`), none when an agent clicked or typed in the
  window meanwhile.
- **For the user alone** (`agent::markUserOnly`): Plan, Run, the approval's
  button, Share with AI on the instructions' page, the preference and
  Alt+Enter. The page's text, the list of the search and a pin's first lines
  are kept out of agents' pictures.
- **Logged**, never with a page's words: `Quick to-do started`, `To-do field
  waits for a pick` (with `Pick places:` as a command's input logs them, again
  after a fit), `To-do field at x,y`, `Quick to-do finished`; `Notebook
  command: <cmd> <id>`; `Page opened: N1`, `Page saved: N1`, `Page closed`;
  `Page: an agent used the window` and, once Share with AI takes the user's
  press again, `Page: no agent used the window for a moment`;
  `Page line 2 at x,y`, `Page to-do 1 at line 4: open, pin none, box at x,y,
  margin at x,y`, `Page link 1 at x,y: found, value 20 mm`; `Page offers: 3
  item(s)`, `Page offer pageOffer1 at x,y`, `Link list: 5 item(s)`; `Page button
  pageRun at x,y`; `Link target shown: <item>`; `Notebook pins drawn: N1 page |
  P1 place`; `Notebook run started: N1`; `AI assistant content: 1 item(s)
  shared as written`.
- **Tests:** `tools/ui-notebook-test.sh`, `tools/ui-comments-test.sh` (quick
  entry), the page in `tools/ui-agent-content-test.py` and in
  `tools/ui-chat-test.py`, `browser_notebook`, `link_offer` and
  `page_text` of `app.unit`.
  Pictures: `tools/ui-notebook-look.sh`.
