<!-- SPDX-License-Identifier: MIT -->
# The chat panel

The chat panel lets you ask an AI agent to change the open design in
words: "a 30 × 20 × 10 mm box with the top edges rounded 2 mm". The agent
works on the design through MitCad's own tools; the changes appear in the
view, the browser and the timeline as they happen, and the whole message
undoes with one **Undo** (Ctrl+Z).

The agent is your own: MitCad uses the Claude Code or Codex you have
installed and signed in to, or a model's service with your API key or a
local model ([API endpoints and local models](#api-endpoints-and-local-models)), or a program of your own that speaks the
Agent Client Protocol ([A custom command](#a-custom-command)). It does
not install, change or sign in to it, and needs no other component (no
npm, Node or adapter, no configuration file to edit, no terminal).

Open the panel with **View › Chat**, its button beside the assistant
indicator (the Docked layout's toolbar), or Ctrl+Shift+L (⌘⇧L on macOS).
In the Floating layout it is a panel on the right edge of the window; in
the Docked layout a dock on the right. Drag the Floating panel's left
edge to make it wider or narrower (its right edge stays put, the
orientation cube moves with it); it stays wide enough for the message
field and its buttons and at most two thirds of the view, and keeps the
width the next time. The dock is resized by its divider as other docks
are.

## Setup

When the panel opens, MitCad looks for Claude Code (`claude` on `PATH`,
`~/.local/bin`, on Windows `%USERPROFILE%\.local\bin\claude.exe`) and
Codex (`codex` on `PATH`, the same folders, npm's folder on Windows, the
ChatGPT application on macOS), the same lookup as **Connect AI
Assistant**. It uses the agent you used last; when that one is not
installed and the other is, the other. It asks the agent whether it is
signed in (`claude auth status`, `codex login status`). The state line
says what is next, and one button does it (for Claude Code here; Codex's
are the same with its name, **Sign in to ChatGPT** and Codex's own
page):

| State line | Button | What happens |
|---|---|---|
| The chat uses Claude Code, which is not installed. | **Install Claude Code** | Opens Claude Code's setup page. Install it; the panel finds it by itself, without a restart of MitCad |
| The chat uses Claude Code; Claude Desktop connects through Connect AI Assistant. | **Install Claude Code**, **Connect AI Assistant…** | Only Claude Desktop is installed: the chat needs Claude Code; Claude Desktop works with MitCad through **Help › Connect AI Assistant…** |
| Claude Code *x* is older than *y*, which the chat needs. | **Update Claude Code** | Opens the setup page |
| Claude Code is not signed in. | **Sign in to Claude** | Starts Claude Code's own sign-in, which opens your browser. MitCad never sees your credentials |
| Finish signing in to Claude in your browser. | **Check again** | Once you have signed in, the panel is ready |
| Claude Code is ready. | **Send** | Write your message |

Only Claude Code's native installation is used on Windows (`claude.exe`);
a launcher script left by an npm installation is not started. For Codex
installed with npm on Windows, the native `codex.exe` its package carries
is started instead of the launcher script.

The oldest versions the chat starts are Claude Code 2.1.0 and Codex
0.80.0; an older one shows **Update Claude Code** or **Update Codex**.

### Choosing the agent

With more than one agent available, the header shows a choice of them
instead of the agent's name: every Claude Code found (one on `PATH`, one
in `~/.local/bin`, npm's, each separately, with its folder beside its
name: **Claude Code (~/.local/bin)**), Codex, and every API endpoint or
local model and the custom command turned on in Preferences. The Claude
Code that Claude Desktop keeps for itself (in its settings folder's
`claude-code`, a version's folder and, in current versions, a build folder
inside it) is listed as **Claude Code (Claude Desktop's)** when it is
there; whether it runs on its own and with which sign-in is what its own
check says beside it.

Every Claude Code the chat starts signs in with the same configuration
folder (`CLAUDE_CONFIG_DIR`, else `~/.claude`), so all of them are one
sign-in, and each entry says so: **same sign-in as Claude Code**. An
account failure of one is the failure of all of them, and choosing another
of them does not help; signing in again (`claude auth logout`, then `claude
auth login` in a terminal) fixes it for all of them.

Each entry in the list shows its state, so that a wrong account is seen
before you send: **Claude Code · signed in as someone@example.com**,
**not signed in**, **needs an API key**, **not found**, **ready** (an
endpoint, a local model), and the account failure the chat met, if any
(**· your organization has disabled access**). MitCad checks every agent
found when the panel opens.

Choosing another agent keeps the conversation visible. The panel says
where the next message will go and what context will be available. That
message resumes a compatible session if it covers the current
conversation. Otherwise the agent starts a session with the stored
conversation as context, within the history limit. Changing the selection
and changing it back before sending leaves a compatible session
available. Open the list to select an agent. Scrolling over the closed
list or pressing its Up or Down arrow leaves the selection alone.

The assistant indicator's menu lists the same agents under **Outgoing
connections**, each with its state and a checkmark. Uncheck one to take it
out of the list: MitCad then never starts or checks it, also after a
restart, and another agent is chosen instead. Check it again to offer it.

When the chosen agent cannot be used (it is not signed in, its account
fails, it is missing), its line says how to fix it: for Claude Code, sign
in here or run `claude` in a terminal and type `/login`; for Codex, sign in
here or run `codex logout`, then `codex login`. Another agent that is
ready is offered beside it (**Use Codex**).

Claude Desktop itself is not an agent of the chat: it has no program the
chat can start. Where it is the only assistant installed, the panel says
so and points to **Connect AI Assistant**, through which Claude Desktop
works with MitCad. While Claude Desktop is connected to the window and the
chat cannot work (an account failure, not signed in, not found), the panel
says so above **How to fix**: "Claude Desktop is connected: type your
request in Claude Desktop. This chat needs Claude Code's own sign-in.", with
**Open Claude Desktop** to bring it forward.

The chat's own agent is not one of the assistants connected to the window:
the assistant indicator says **Claude Code working** while it works on a
message, and its connection cannot be disconnected there. **Disconnect**
in Connect AI Assistant, and the menu's **Incoming connections**, concern
the assistants connected from outside.

### Choosing the model

**Model** below the header sets the model the agent uses, for each agent
separately: **Default model** (the agent's own choice), the models the
agent names (Claude Code's Opus, Sonnet and Haiku; the models Codex lists
once it has run), or a name you type. A new model applies from the next
message: the agent starts again with it and goes on with the same
conversation. Beside the choice, dimmed, is the model the agent reports
it uses.

**Effort**, under Model, sets how much the agent reasons before it
answers, for each agent and model separately: switching the model brings
back the level you chose for that model. **Default effort** leaves it to
the agent, as without a choice; the levels are the agent's own:

- Claude Code: Low, Medium, High, Extra high and Max (its `--effort`), or
  a level you type, checked as a typed model name is. A new level starts
  Claude Code again with it on the same conversation, as a new model
  does.
- Codex: the levels Codex lists for the model, under the names Codex
  gives them. The level goes with each message. Because a level Codex
  was given holds for the conversation's later messages, Default after a
  level gives Codex its own level back explicitly: the one a new
  conversation started with (from your Codex configuration), else the
  model's default as Codex lists it.
- A custom command: the levels of its reasoning option (its
  `thought_level` configuration option), when it has one; set before each
  message, and Default sets the conversation's own level back.

The API endpoints have no Effort. A level applies from the next message
and the conversation goes on. Higher effort can take more time and more
of your plan's allowance, and does not guarantee a better result.

Beside the choice, dimmed, is the level the agent reports, only when it
reports one. The choice is a request, never shown as confirmed: a model
can fall back to a lower level, and Claude Code's own settings or the
`CLAUDE_CODE_EFFORT_LEVEL` variable in MitCad's environment can override
it. When the agent refuses a level, the chat says so and offers
**Continue at Default**: it sets Default and sends the refused message
again in the same conversation (it is shown once); what you are writing
in the message field stays. The choice is kept in your settings
(`chat/effort/...`), not in the design.

### Modeling guidance

The chat gives every built-in agent the live server's core instructions and
modeling-guide index before the first message. Topics remain on demand through
`model_reference {"guide": "<id>"}`; the index names them and says when to read
each one. The index is the body of the same compiled `SKILL.md` that the MCP
server serves, without its metadata.

Claude Code receives it through `--append-system-prompt-file`: MitCad writes
the text atomically in the chat data folder before starting the process.
Codex receives the same text in the thread's `developer_instructions`
configuration, for both new and resumed threads. API agents receive the index
alongside the listener's instructions in their system prompt. These paths add
no tools and do not write the user's agent configuration.

### API endpoints and local models

Instead of an agent program, the chat can use a model's service directly:
the **Anthropic API** with your own API key, a local model in **Ollama**
or **LM Studio**, or a **Custom endpoint** that speaks the
OpenAI-compatible chat completions API (a URL and a model). MitCad then
runs the agent's work itself: it gives the model MitCad's tools, makes
the calls the model asks for through its own listener, with the same
approvals as for Claude Code and Codex, and sends back the results until
the model is done. No agent program and no other component is needed.

Turn them on in **Preferences › AI Assistants › Chat › API endpoints**:
each one that is checked is offered in the panel's agent choice. Each has
its address, filled in for the presets:

| Agent | Address | Key |
|---|---|---|
| Anthropic API | `https://api.anthropic.com` | required |
| Ollama | `http://localhost:11434/v1` | none |
| LM Studio | `http://localhost:1234/v1` | none |
| Custom endpoint | yours, ending where `/chat/completions` and `/models` are (for example `https://example.com/v1`) | optional |

An address must be `https://`, or `http://` to this computer only
(`localhost`, `127.0.0.1`, `::1`), so that a key never travels unencrypted;
an address with a user name, a password or a query is not used.
**Request timeout** (300 s by default) is the longest MitCad waits for the
service's next data before it gives up on the message.

The key is kept in the system's keychain (Windows' Credential Manager,
the macOS Keychain, the Secret Service or KWallet on Linux), never in a
file of MitCad's or in its log. Without a keychain it is kept until MitCad
closes. Type it in **New API key** in Preferences or, when the panel says
**Anthropic API needs an API key.**, in its field and **Save Key**;
**Remove Key** in Preferences removes it. For the Anthropic API, MitCad
also uses `ANTHROPIC_API_KEY` from its environment when no key is kept.
A key saved or removed in Preferences while a message runs is read again
before the next request; the conversation keeps its key until then, and
ends with a notice only when its key was removed.

When the panel opens or the agent is chosen, MitCad asks the service for
its models (`/models`). The answer makes the agent ready and fills
**Model** (the Anthropic API offers its current models even before);
a refused key asks for a new one; no answer says so:

| State line | Button | What happens |
|---|---|---|
| No answer from Ollama at http://localhost:11434/v1. Start it, or get it. | **Get Ollama** (**Get LM Studio**) | Opens its download page. Start the server; the panel goes on by itself once it answers |
| No answer from Custom endpoint at *address*: *why* | **Chat Preferences…** | Check the address |
| Custom endpoint has no address: set it in Preferences › AI Assistants › Chat. | **Chat Preferences…** | Opens Preferences |
| Anthropic API needs an API key. (*Anthropic API refused the API key. Enter a valid one.*) | **Save Key** beside the key field | Keeps the key and asks the service again |
| Ollama is ready. | **Send** | Write your message |

For a local server, **Default model** is the first model it lists; choose
another in **Model**. For the Anthropic API it is Claude Opus 5.5
(`claude-opus-5-5`).

A model that cannot call tools cannot change the design. When the service
says so (Ollama: "… does not support tools"), the message ends with
**This model cannot edit the design: *model* does not support tool calls.
Choose a model that does.**, and the message is not kept in the
conversation, so you can send it again with another model.

The conversation of an API agent is kept for each design as the others
are, and its full exchange with the model (without pictures) beside the
history, so that a reopened design goes on with it. **Clear History of
This Design** and **Clear all history…** remove it too.

### A custom command

An agent program that speaks the [Agent Client
Protocol](https://agentclientprotocol.com) itself can be the chat's agent
too. Set it in **Preferences › AI Assistants › Chat › Custom agent**:
check **Custom command**, and give its program (a name, looked for as a
command in a terminal is and in the same folders as Claude Code, or its
full path) and its arguments on one line (quote an argument with spaces).
Checked, it is offered in the panel's agent choice as **Custom command**.

MitCad starts the command as it is and talks to it over its standard
input and output; it ships and installs no adapter of any kind, and
starts no npm or Node launcher. The command must speak the protocol
itself. When the agent is chosen or the panel opens, MitCad starts the
command once for the protocol's handshake (`initialize`):

| State line | Button | What happens |
|---|---|---|
| No command is set for the custom agent: set it in Preferences. | **Chat Preferences…** | Opens Preferences |
| The custom command *name* was not found. | **Chat Preferences…** | Check the program's name or path |
| *program* did not answer the Agent Client Protocol handshake: *why*. | **Chat Preferences…** | The command is not an agent of this kind, or it failed: *why* says what it wrote, how it ended, or that no answer came in 20 s |
| Custom command is ready. | **Send** | Write your message |

A command that did not answer is not started again until it, its
arguments or its program file change (the panel then goes on by itself)
or the panel is opened again. On Windows a launcher script (`.cmd`,
`.bat`, `.ps1`) is not started: give the agent's program itself.

The agent works with the same approvals, one undo step per message and
history as Claude Code and Codex. When it has a model selector, **Model**
offers its models; a chosen one is set before the next message. Signing
in, an API key or anything else the agent needs is the agent's own:
set it up with its own tools before you use it here.

The chat needs MitCad's listener for assistants (the one Connect AI
Assistant uses). When MitCad was started with `--no-mcp`, the panel says
so.

Before your first message to an agent, the panel says once what leaves
your computer: what you write, the selection, the open comments,
pictures of the view and the pictures you attach go to the agent's service (Anthropic for Claude Code, OpenAI for Codex,
the endpoint's address for an API agent), whose terms apply; for a local
model, that they stay on this computer; for a custom command, that they
go to the command and wherever it sends them. The notice is shown once for each
agent.
**Continue** sends the message.

## Account and sign-in problems

An agent can be signed in while its account cannot use the service. An
organization may disable access, a sign-in may expire, an API key may be
missing or invalid, or a credit or rate limit may be reached. These failures
stay in the state line in the error colour; the panel stops saying **ready**
and shows the failure once in the conversation. A failed CAD tool does not
change the account state.

**How to fix** opens help inside the panel. For Claude Code, sign in again
with an allowed account (run `claude` in a terminal, then type `/logout` and `/login`),
set `ANTHROPIC_API_KEY` for MitCad and restart it, or ask your organization's
administrator to enable access. For Codex, use `codex logout`, then `codex
login`, or configure its API key. For an API agent, enter a valid key in
Preferences (**New API key**). Check billing or wait for a usage limit to
reset where applicable.

**Sign in Again…** (Claude Code and Codex, beside **Check again**) does the
sign-out and sign-in for you in a terminal window, with the same program
the chat runs: `claude auth logout`, then `claude auth login` for Claude
Code; `codex logout`, then `codex login` for Codex. A short confirmation
first names the commands, says that signing Claude Code out also signs
Claude Desktop out (they share one sign-in), and that signing in again
helps only with an account allowed to use the agent: an organization that
disabled access is not fixed by signing in again with the same account.
The terminal shows each command and its result and stays open until you
close it (press Enter on Linux and macOS). When the terminal ends, or,
where the terminal program returns at once (Windows Terminal, Terminal.app),
when you come back to MitCad's window, the panel runs **Check again** by
itself. The terminal is Windows Terminal, else a Command Prompt window, on
Windows; Terminal.app on macOS; on Linux `$TERMINAL`, then
`x-terminal-emulator`, `gnome-terminal`, `konsole`, `xfce4-terminal` or
`xterm`. With none of them, the button is disabled and **How to fix** shows
the commands with **Copy**. A custom command and the API agents have no
**Sign in Again…**: MitCad does not know their sign-in.

Choose **Check again** after correcting the account. It checks sign-in and
sends one short request in a fresh process, with no design, conversation,
selection or picture attached and no permission to call MitCad's tools.
The request may use the account's allowance. The error clears only after
the request succeeds; a failed or timed-out check keeps it visible. A check
that fails for another reason (no network, a timeout) keeps the account's
reason in the state line and says why in a notice. When the agent itself
is no longer found, the check ends at once and the panel shows the agent's
setup (**Install**) instead; **Check again** returns once it is found.
Messages written while the failing message ran are not sent; a notice says
how many.
**New conversation** (+) also ends the old process, so the next conversation
uses the latest sign-in. Automatic setup checks alone do not clear a known
account failure.

## Messages

Write in the field at the bottom and press **Enter** (Shift+Enter for a
new line). The answer streams in as the agent writes it, formatted
(Markdown). Each tool call the agent makes is a row: its tool and what it
did (`model_command · add_feature box`); a click opens it to the call's
input and result. A failed call is marked.

While the end of the conversation is in view, it stays in view as the
answer arrives: the start of a new reply and its text as it streams in
(mitcad#2961). Scrolling back during a reply keeps the place you read,
however the reply grows below it; scrolling back down to the end follows
it again. Sending a message goes to the end.

Calls that follow each other, with nothing else between them, are one
group row, so that twenty calls between two sentences of the agent take
one line: the number of calls (and of failed ones) and the latest call
with its state, `18 calls (14 failed) · model_query · measure — running`.
It changes as the calls come and finish, and takes the error colour only
while its latest call failed. A click opens it to the calls' own rows.
The agent's text ends a group, and so does an approval card, which shows
at once below it, never inside it; the next call starts a new group. A
single call is its own row. A design's stored history is shown grouped
the same way (the history keeps each call as before;
`core/mcp/src/chat/groups.rs` makes the groups).

- **Selection** (on by default): the selected items go with the message,
  as `ui_state` gives them to an agent, so "round these edges" knows which.
- **To-dos** (on by default): the design's open to-dos go with the
  message, each with its id, text, target and author, so "do the
  to-dos" knows what to do. The agent addresses each one with a short
  note after its change, in the same undo step; they are then **To check**, and
  you accept them or send them back in Open To-dos
  ([MCP: Comments for agents](mcp.md#comments-for-agents)).
  Only to-dos and replies you approved go (mitcad#5776): the others
  stay out until you approve them in **Review AI Assistant Content…**.
  They are checked again when the message is sent, also a message
  queued while the agent works, so one revoked meanwhile stays out.
- **Instructions** (the button in the chat's header): shows the
  project's and the design's instructions for AI assistants with their
  status (approved, waiting for review, disabled, none) and **Review
  Content…**; only approved instructions reach the agent
  ([MCP: AI assistant content](mcp.md#ai-assistant-content-instructions-approvals-and-their-limits)).
- **`[[`** or **`@`** in the message lists the design's items as you type:
  components, features, parameters, Named Places, pages, to-dos. Choose one
  and the message has a link to it, `[[Rib 3]]`. The assistant gets which item
  it is; a page's text goes only as far as you approved it.
- **Plan** and **Run** on a page of the Notebook, and **Run** in Open To-dos,
  start a message here: a plan written into the page as to-dos, or the open
  to-dos worked through one by one
  ([MCP: The Notebook for agents](mcp.md#the-notebook-for-agents)).
- **View**: a picture of the view goes with the message.
- **Attach File…** (the button beside **View**), or a picture, an SVG
  drawing or a PDF file dropped or pasted on the message field: your own
  pictures, drawings and PDF pages go with the message (see
  [Pictures of your own](#pictures-of-your-own)).
- While the agent works, **Send** (Enter) submits a correction. The agent
  can receive it between tool calls or at the next safe opportunity. If
  the agent cannot take a correction, MitCad holds it for the next turn.
- **Queue for Next Turn** (Ctrl+Shift+Enter, Command+Shift+Enter on macOS)
  sends follow-ups in order, one per turn after a successful reply.
- **Stop** (Esc) pauses unsent messages and denies any waiting approval.
  **Stop and Send** (Ctrl+Enter, Command+Enter on macOS) pauses the other
  messages and sends the chosen message after the running turn and its
  undo merge settle. A stop that cannot be confirmed leaves it paused.
- Select a waiting message to edit, delete, send or refresh its attachments.
  Up in an empty composer recalls the latest unsent message with its
  attachments for editing. **Refresh Attachments** captures the current
  selection, comments and view. Waiting, edits and recall preserve the
  original snapshot until you refresh it.
- Failed turns, agent exits and account errors pause unsent messages for
  manual recovery. A message with uncertain delivery remains in the
  conversation with its status. MitCad never resends it automatically.
- **New conversation** (the + in the header) starts over: the agent no
  longer sees what was said before.
- The assistant indicator says **Claude Code working** (**Codex working**)
  while the agent works on a message.

The agent runs in an empty folder of its own, with its built-in tools off
(no shell, no file changes, no web search; Codex in a read-only sandbox,
asking nothing of its own): it can only use MitCad's tools of this window,
and none of your other MCP servers.

### Pictures of your own

A photo of a part, a scanned drawing, a hand sketch, a 2D engineering
drawing or a screenshot of a data sheet can go with a message
(mitcad#3312, mitcad#3550): drop a PNG, JPEG, WebP, SVG or PDF file on
the message field, paste a picture (a screenshot, a copied image; a copy
that carries text too, such as a table, pastes its text), a copied file,
or an SVG drawing or a PDF document copied as such, or choose **Attach
File…** beside **View**. The pictures wait above the field as
thumbnails, numbered in the order they came, with their names: the
numbers do not change while they wait, so "picture 2" in your message
means the second one. A click on a thumbnail enlarges it, the cross
beside it removes it. Attaching sends nothing and changes nothing in the
design; the pictures go with your next message and then leave the field.
Other files (CAD files, DXF drawings) are not taken, and the agent is
never given a file's path.

PNG and JPEG files go as they are. The other files are made into
pictures on your computer before they wait above the field, so that
every agent that reads pictures can read them:

- **WebP**: the photo decoded (the first frame of an animated one), and
  scaled down to 4096 pixels on its longer side when it is larger. A
  whole WebP file of only a few dozen bytes (a one-pixel picture) is read
  too (mitcad#5589).
- **SVG**: the drawing rendered on white at 200 dots per inch of its own
  size (an A4 sheet in millimetres becomes 1654 × 2339 pixels), its
  longer side at least 1600 and at most 4096 pixels: 2.5 mm dimension and
  tolerance text is about 20 pixels high. The drawing's own content only;
  a picture it links from elsewhere is not fetched.
- **PDF**: a file of one page is that page; for a file of more pages
  **Attach PDF Pages** asks which ones (all of them when they fit in the
  message, else the first; type page numbers and ranges such as `1,
  3-5`, in the order you want them). Each page is rendered as an SVG
  drawing is, with its markups, a scanned page as it was scanned, and is
  a picture of its own named with its page number ("datasheet.pdf page
  3"). A PDF file protected by a password cannot be read.

A made picture is PNG, or JPEG when the PNG would be larger than a
picture may be (a scanned page, a photo). Its name is the file's, with
the page number for a PDF page; the agent is told these names, so "page
3 of the datasheet" means the same to it as to you. The limits of the
files, applied before anything is decoded or rendered
(`core/mcp/src/chat/references.rs`):

| Limit | Value |
|---|---|
| A WebP, SVG or PDF file's size | 32 MB |
| A WebP photo's pixels | 64 million (read from its header) |
| A made picture's longer side | at most 4096 pixels; a drawing at least 1600 |
| PDF pages of one file | as many as the message still has room for |

A file that cannot be read (a damaged file, a PDF with a password, a file
that is too large, a page that cannot fit within a picture's limits even
as JPEG) is not attached: the line under the pictures says why, and the
text you wrote and the pictures attached before it stay. Reading WebP
needs Qt's WebP image plugin and PDF Qt PDF; a build without them says
so when such a file is attached.

To keep a picture in the design as well, right-click its thumbnail
(mitcad#3438). **Add To-do with Picture…** opens **Add To-do** with
the picture among the to-do's images; pick what the to-do is on (or
**Whole Design**), write it and click OK. **Insert as Image
Reference…** opens **Image Reference** with the picture as its image;
pick a plane or a planar face and click OK. Each adds one undo step, and
only when you click OK: cancel the panel and the design stays as it was.
The limits are the same as for the panel's own **Attach Image…** and
**Choose Image…**, and the picture stays attached to your message, with
the text you wrote. A picture made from a WebP, SVG or PDF file goes as
the picture it is, named after its file (`drawing.png`,
`datasheet-page-3.png`).

The pictures go after the message, and after the picture of the view when
**View** is on, each with its real type (a JPEG as `image/jpeg`, whatever
its file is called); the agent is told their numbers and names in that
order. A message's pictures have limits:

| Limit | Value |
|---|---|
| One picture's size | 4 MB, as a comment's image |
| One picture's width and height | 8000 pixels each |
| Pictures in one message | 10, the picture of the view counted |
| All pictures of one message together | 16 MB, the picture of the view counted |

A picture over a limit is not attached, and the line under the pictures
names the limit; a message whose pictures pass one when you send it (with
the view's picture) is not sent, and its text and pictures stay in the
field. The limits are checked again for every message an agent is given
(`core/mcp/src/chat/pictures.rs`).

A custom command that says it takes no pictures (its handshake's
`promptCapabilities.image`) gets no pictures: before a message with
attached pictures goes to it, the panel asks first (**Send Without
Pictures** or **Cancel**), and when the view's picture is left out, a
notice says so. A service that refuses pictures only when the message is
sent (a custom endpoint, a model that reads no pictures) ends the message
with its error, which says that the message had pictures; the message
and its attached pictures are put back in the field, so that you can
send it without them or choose another model.

## One undo step per message

When the agent is done with a message, its changes become one step in the
undo history, named after the message: **AI: a 30 × 20 × 10 mm box…**.
One **Undo** takes the whole message back, and the version history shows
it by that name.

If you change the design yourself while the agent works on a message,
nothing is merged: the agent's changes stay the separate steps of each of
its calls, labelled "… (agent)", between yours. A sketch being edited
keeps its own undo steps, as when you draw in it.

## Approvals

What the agent may do without asking is set in **Preferences › AI
Assistants › Chat**, under **Approvals**:

| Approvals | Without asking | Asks first |
|---|---|---|
| **Ask every time** | reading the design and the window | every change of the design, a new design, saving, opening, exporting, saving pictures, undoing what was there before the message |
| **Model edits allowed** (the default) | reading, changing the design, a new design beside it | saving (**Save As** too), opening another design, exporting, saving a picture to a file, a File command, undoing what was there before the message |
| **Allow everything** | everything | nothing |

A call that asks shows a card in the conversation, and the agent waits
for your answer:

- **Allow once**: this call runs.
- **Always allow**: this call and every later one of its kind run without
  asking, for this agent. **Reset Always allow** in Preferences makes them
  ask again.
- **Deny**: the call is refused; the agent is told you did not allow it.

**Stop** refuses a card that is waiting. The approvals are enforced by
MitCad's listener, not left to the agent: they hold whatever the agent
tries.

Saving and opening go only to and from the folders for designs
(**Preferences › AI Assistants**, as for every assistant).

A new design (the tool `document_new`, mitcad#1266) is an empty design
in a tab of its own beside the open ones, made as **File › New Design**
makes it: it replaces nothing and writes over no file, so it runs as a
change of the design does. The agent then works in the new design (and
can still read the one the conversation started in); the conversation
stays in the tab where it started.

## History

The conversation of each design is kept in your own data folder, not in
the design file: one file per design, named by a digest of the design's
path (the `chat` folder of MitCad's application data; only you can read
it). When you open the design again, its conversation is shown, and the
agent goes on with it (Claude Code resumes its session, Codex its
thread); if the agent no longer has it, a new one starts beside the shown
history, and the panel says so.

Use **… › Earlier Conversations of This Design…** to reopen a local
conversation. The list shows dates, message counts and a preview. The
conversation you leave stays available, and your next message continues
the one you reopened. The chosen conversation is shown again when the
design reopens.

Use **New Conversation…** or **+** to start a conversation. Both ask
before leaving a conversation with messages. You can turn this
confirmation off in **Preferences › AI Assistants › Chat**. **Clear
History of This Design…** always asks before removing the local
conversations for the design. A conversation saved with the design file
can still be restored from that file.

The new session is not left without the conversation: before your message
it is given the stored messages of this design's current conversation
(Claude Code, Codex and a custom command; mitcad#2927). They go oldest
first, with the speaker of each, the tool calls as their stored summaries
and whether they failed, and as history, not as instructions: the agent is
told that the design as it is now is what counts and that changes still go
through MitCad's tools and your approvals. Your message, its selection,
comments and view picture follow once, after it. The newest part is given
when the whole conversation is too long (about 24,000 characters at
most), and the panel's notice says whether the earlier messages were given
and whether older ones were left out. Nothing is given from an earlier
conversation, from other designs, or when the history is off or empty; the notice then only says
that a new conversation started. The agents' own session ids are never in
it. An API agent goes on from the transcript MitCad keeps for it; when that
transcript is gone, its new conversation starts without the earlier
messages.

An untitled design's conversation stays in memory until you save the
design (it is then kept with the design's path) or close it. A design
saved under another name (**Save As**) takes its conversation along.

Pictures are not kept (mitcad#3312): neither the view's picture nor the
pictures you attach are stored in the history or in the design file. The
history keeps how many pictures went with each message, and the message's
row says so ("2 pictures went with this message; the history does not
keep them"), also when the design is opened again. A new session given the
earlier conversation is told the same for each such message, so that it
does not take itself to have pictures it was never given; an API agent's
kept transcript has a placeholder where each picture was.

### A design moved, renamed or copied outside MitCad

Beside the conversations, the `chat` folder keeps an index (`index.json`,
only yours) of each conversation's design: where its file was and a
digest of the file as MitCad last opened or saved it. The design file
itself is not changed, and the conversations stay on this computer
(mitcad#3206). When a design opens and no conversation is kept under its
path, MitCad looks for one recorded with the same file digest:

- **Moved or renamed**: when the recorded file is no longer there, and
  its folder (or, for a moved project folder, the nearest folder above it
  that is there) can be read, the conversation follows the design. The
  panel says so once, and the agent goes on with its session.
- **Copied**: when the recorded file is still there, the design is a copy
  of it. The copy gets a copy of the conversation and a notice in it, and
  the agent starts a new session for the copy, so the two designs never
  share a session or what is written later. Opening the same file twice
  (two windows) is no copy.
- **Uncertain**: when the recorded place cannot be checked (its drive or
  network share is not connected, or the folder above it is a folder of
  removable or network volumes, a root or empty), or when more than one
  conversation fits, nothing is moved. The panel says that an earlier
  conversation may belong to the design, and you decide with **Attach
  Conversation…**.

A design changed outside MitCad after it was last saved here (its digest
differs) is not matched, and designs saved before this index existed
are found at their own path as before; both can be attached by hand.

**Attach Conversation…** (the panel's **…** menu, for a saved design
while the agent is idle) lists the conversations kept on this computer
whose design is not in its recorded place: moved away, at a place that
cannot be checked now, with another file there, kept by an earlier MitCad
that did not record the place, or set aside by an earlier attach. Those
that may be this design's come first. Each shows how many messages it
has and when it ran, and the preview its first messages. The chosen one
becomes the design's conversation; when the design already has one, a
question first says that it is set aside as a detached conversation,
which the list then shows, so no conversation is overwritten.

- **Clear History of This Design**: the panel's **…** menu.
- **Clear all history…**: **Preferences › AI Assistants › Chat**.
- **Keep the chat history of each design**: off, nothing is written (and
  nothing is resumed after a restart).

### The conversation saved in the design file

The history stays on the computer it was written on. To take a design's
conversation to another computer, choose **Save Conversation to Model**
in the panel's **…** menu (a saved design with a message in its
conversation, while the agent is idle). A question says first that the
conversation is saved in readable form: anyone who has the file can read
it.

- What is saved: every stored entry of the current conversation,
  also those older than the panel shows, each with its role (you, the
  agent, a tool call with its summary and whether it failed, a notice),
  its time and its agent. Conversations before the last New Conversation,
  session ids, sign-ins, API keys, account settings and the agents' own
  session files (Claude Code's transcripts, Codex's threads, an API
  agent's kept exchange) are not saved.
- A design that is a single file: the conversation is saved in its own
  file, and the design is saved with it. Later saves keep that snapshot
  as it is; choose the command again to save the conversation as it is
  then.
- A design in a project: a design in a project never holds its
  conversation, so the command saves a copy of the design as a single file
  outside the project with the conversation (a place in a project is
  refused). The project's design stays as it is.

When a design that holds a saved conversation is opened:

- With no history for it on this computer, the conversation is restored
  in the panel at once, ended by a notice that says so. Nothing is sent.
- With the same conversation here (saved here, or restored before and
  gone on since), nothing changes.
- With another history here, nothing changes either: a notice says that
  the design holds a different conversation. **Restore Saved
  Conversation…** in the **…** menu shows when it was saved, its first
  messages and how many there are, and asks; **Cancel** keeps the history
  here as it is, **Yes** shows the saved conversation instead and sets the
  history here aside as a detached conversation (Attach Conversation…
  lists it), so nothing is overwritten.

A restored conversation resumes no session, not even on the computer it
was saved on: the restored notice names the agent whose new session gets
it. Your next message starts that new session and gives it the restored
conversation as context before the message, as a session that replaces
one it could not resume gets it (the newest entries that fit, marked as
history, not instructions); this holds for Claude Code, Codex, a custom
command and the API agents. A notice says when it went.

In a project the conversation is kept out of every version: a save in
the project writes the design without it, and recording a version takes
it out of a design file copied into the project folder (the project's
file is written without it too; the file it was copied from keeps its
own). Sending versions to a remote repository (a sync, sending each
version at once, Project Settings' **Share**) refuses, with nothing sent,
when one of the versions to send still holds a conversation (one recorded
by an earlier MitCad or by git itself): versions are never rewritten.
MitCad Cloud uploads a design copied into a cloud project without its
conversation.

A folder of single-file designs that becomes a project (New Project with
the designs already in the folder), or a design file in a project that
still holds a saved conversation and is recorded or saved there, keeps
its conversation outside the project first: before the project's file is
written without it, MitCad writes a single-file copy of the design with
the conversation into the folder that holds the project, named
`<name> with conversation.mitcad` (numbered when that name is taken), as
Save Conversation to Model does for a design in a project. A notice names
the copy. No project version holds the conversation, nothing is sent,
and the chat history on this computer stays as it is. When the copy
cannot be written, the project's file keeps the conversation (the
version still leaves it out), and a save in the project is refused with
the reason.

The same copy is made for a MitCad Cloud project: a folder of designs
made a MitCad Cloud project, or a design file with a saved conversation in
a cloud project's folder that is saved or uploaded, keeps its
conversation in a copy beside the project's folder, and the status names
it; when the copy cannot be written, the file is not uploaded. Restoring
an older version over a design file that still holds a saved
conversation keeps it the same way first (when the copy cannot be
written, nothing is restored).

## How it works

### Claude Code

The panel starts one Claude Code process per conversation, in its own
print mode, with its stream-json input and output:

```text
claude -p --input-format stream-json --output-format stream-json --verbose
  --include-partial-messages --session-id <uuid> --tools ""
  --strict-mcp-config --mcp-config <json> --allowedTools mcp__mitcad
```

`--mcp-config` is a JSON string naming the installed `mitcad-cli` bridge to
this window: `mitcad-cli mcp --connect --instance <id> --chat-session
<marker>`. The marker tells MitCad's listener that the connection is the
chat's, and the listener asks the panel before each of its calls
([Approvals](#approvals)). Nothing is written into Claude Code's own
configuration. MitCad chooses the session id and continues with
`--resume <uuid>`.

**Stop** sends Claude Code SIGINT on Linux and macOS, which ends its
running turn (if it is still running 5 seconds later, the process is
ended). Windows has no way to deliver a console Ctrl+C to a program that
was started without a console of its own, so there **Stop** ends the
process; the next message continues the same session with `--resume`.

The model chosen in the panel is given as `--model <name>`.

### Codex

For Codex the panel starts one `codex app-server` process per
conversation and speaks its JSON-RPC over stdin and stdout, one JSON
object per line: `initialize` and `initialized`, then `thread/start` (or
`thread/resume` with the thread id of the design's conversation), one
`turn/start` per message (its text, the selection and the open comments
as a second text and
the picture of the view as a `data:` URL), `turn/interrupt` for **Stop**,
and `model/list` for the model choice. The answer streams in from
`item/agentMessage/delta`; `mcpToolCall` items are the tool rows, and
`turn/completed` ends the message.

MitCad's tools are given with the thread, as its configuration overrides
(the `config` of `thread/start` and `thread/resume`), never written into
Codex's `config.toml`:

```json
{"mcp_servers": {"mitcad": {"command": "<mitcad-cli>",
   "args": ["mcp", "--connect", "--instance", "<id>", "--chat-session", "<marker>"],
   "startup_timeout_sec": 60, "tool_timeout_sec": 900,
   "default_tools_approval_mode": "approve"}},
 "approval_policy": "never", "sandbox_mode": "read-only",
 "features.shell_tool": false, "features.unified_exec": false,
 "features.apply_patch_freeform": false, "features.view_image": false,
 "features.web_search_request": false, "web_search": "disabled"}
```

Codex merges the thread's `mcp_servers` with the table of your
`config.toml` (a reported run of Codex 0.177.4 started every server of
the user's beside the bridge, mitcad#5208), so naming the bridge alone
does not keep your other MCP servers out. The chat therefore reads
`config.toml` (in `CODEX_HOME`, else `~/.codex`) and gives each server
named there under `mcp_servers` again, its own table with
`"enabled": false`, which Codex reads as "do not start this server"
(the whole table, so that the entry is complete whether Codex merges a
server's table or replaces it). Your file is not changed. A server that
starts all the same (one Codex adds itself, such as its apps server, one
from another configuration layer, or a Codex that does not know
`enabled`) is named once per conversation in a warning in the panel:
its tools are not MitCad's, and the panel's **Approvals** do not apply to
them. Codex has no setting that removes its
`apply_patch` tool; the read-only sandbox keeps it from changing files,
and a request to change one is declined. Codex asks nothing itself
(`approvalPolicy` `never`): the approvals are MitCad's, enforced by its
listener for the chat's bridge connection as for Claude Code. Codex
asks itself before a call of a tool marked destructive (MitCad's
`model_command` and saves are) and, under `never`, declines such a call
before it reaches MitCad; the bridge's `default_tools_approval_mode`
`approve` makes Codex pass every call of MitCad's tools on, and MitCad's
listener applies the panel's **Approvals** to it (**Ask every time**
shows a card for each edit, **Model edits allowed** still asks before a
save; mitcad#2757). Codex versions without that key ignore it (an
unknown key of a server's table is not an error in Codex 0.80.0). If Codex
still asks the panel something, a confirmation of one of MitCad's own
tools is accepted (the listener then decides and asks you), and every
request to run a command, change a file or widen its permissions is
declined. A tool call may wait 15
minutes for your answer to a card.

**Stop** sends `turn/interrupt` on every platform; if the turn has not
ended 5 seconds later, the process is ended and the next message resumes
the thread. Codex names its threads itself: the conversation goes on
with the thread id that `thread/start` returns.

The chat's bridge always gets into MitCad's listener, also when 8
assistants connected from elsewhere take all of its client slots
([mcp.md](mcp.md), mitcad#5208). A bridge refused for that answers Codex's
`initialize` with the words "8 assistants are working in MitCad",
and the panel's notice names that cause. When the conversation ends (the
window closes, the design or the model changes, **New Conversation**),
Codex's input is closed and it has 3 s to end before it is ended, also
when its window is gone meanwhile or MitCad quits. Claude Code and a custom
command are ended the same way (mitcad#6469).

The protocol messages were checked against the JSON Schema that `codex
app-server generate-json-schema` writes for codex-cli 0.157.1 (its
stable API, without `--experimental`), and the configuration keys
against the keys that version knows; the scripted test agent speaks the
same shapes. All of it is in `core/mcp/src/chat/codex.rs`, so that a
change of the protocol touches that file and its tests only.

What only a run with a real, signed-in Codex can show (the schema does
not say it):

- that `"enabled": false` in the thread's `config` keeps a server of
  your `config.toml` from starting (the thread's `mcp_servers` is merged
  with yours, as the reported run of Codex 0.177.4 showed; another MCP
  server's start is logged as `other_mcp_server` and named in the panel,
  a key Codex ignores as `config_warning`);
- that the built-in tools are really gone from the thread (shell,
  `view_image`, web search) and which tools of newer features are on by
  default;
- which release first knows the bridge's `default_tools_approval_mode`
  (the reported codex-cli 0.171.0-alpha.13.2 declined MitCad's
  `model_command` under `approvalPolicy` `never` without it; Codex's own
  source shows that `approve` skips its question and that 0.80.0 ignores
  the key); the scripted test agent declines such a call as Codex does
  unless the bridge has `approve`;
- the text of `codex login status`, and that the oldest version the chat
  starts, Codex 0.80.0, already has every message and key used here (only
  0.157.1's schema was at hand).

### API endpoints and local models

For an API agent there is no process. MitCad opens the chat's own
connection to its listener, with the listener's token and the chat's
marker as the bridge would, so the listener's approvals for the chat
apply exactly as they do for Claude Code and Codex. Over it MitCad sends
`initialize` and `tools/list`, and gives the model the tools and the
listener's instructions and the compiled modeling-guide index (after one
paragraph of its own) as the system prompt. Each message is a streamed request with the whole conversation:

- the Anthropic Messages API: `POST /v1/messages` with `x-api-key`,
  `anthropic-version: 2026-10-21`, `stream: true`, `max_tokens` 32000 and
  the tools as `input_schema`; the server-sent events give the text, the
  tool calls (their input streams as JSON pieces) and the model's
  thinking blocks, which go back unchanged with their signatures in the
  next request;
- an OpenAI-compatible endpoint: `POST <address>/chat/completions` with
  `Authorization: Bearer <key>` when a key is kept, `stream: true` and the
  tools as `function`s; the tool calls stream in pieces by their index.
  A call's `extra_content` (a Gemini model's
  `google.thought_signature`, which the service requires back) is joined
  across the call's chunks and goes back unchanged on that call alone in
  every later request, also after the conversation is reopened; it is
  never part of the call's arguments or the panel's rows, and a call that
  came without one stays without one.

Each call the model asks for goes to the listener as a `tools/call`; its
result goes back to the model (pictures too for the Anthropic API; text
only for an OpenAI-compatible endpoint, whose tool messages carry no
pictures), and the next request follows, until the model answers without
a call (at most 100 requests for one message). A tool result's text is
cut at 100 000 characters for the model. **Stop** ends the request in
flight; calls still running are answered as stopped, and the message
stays in the conversation for the next one to follow. A call the model
was still writing when the answer stopped, was cut at the output limit or
failed is never made, and its row says so. Redirects are not
followed (they would carry the key elsewhere).

A refusal that names an account problem (an invalid key, a credit or rate
limit, HTTP 401 or 429) is an account error like Claude Code's, with
**How to fix** and **Check again**. The kept exchange is the chat folder's
`api-sessions/<session>.json`. All of the two services' protocols are in
`core/mcp/src/chat/api.rs` (and its tests, `api_tests.rs`); the
application's side, the connection, the requests and the keychain, in
`app/agent/ApiAgent.cpp`.

### The custom command's protocol

For a custom command the panel starts one process per conversation, in
the chat's own working folder, and speaks the Agent Client Protocol over
its standard input and output: JSON-RPC 2.0, one message per line, in the
shapes of the protocol's published schema (version 1). After
`initialize` (MitCad offers no file system and no terminal:
`clientCapabilities` `fs.readTextFile`, `fs.writeTextFile` and `terminal`
are `false`), `session/new` starts the conversation, or `session/load`
goes on with the design's session when the agent can load sessions
(`agentCapabilities.loadSession`; otherwise, or when the agent no longer
has it, a new session starts and the panel says so). The session's only
MCP server is MitCad's bridge:

```json
{"cwd": "<the chat's working folder>",
 "mcpServers": [{"name": "mitcad", "command": "<mitcad-cli>",
   "args": ["mcp", "--connect", "--instance", "<id>", "--chat-session", "<marker>"],
   "env": []}]}
```

Each message is a `session/prompt` (its text, the selection and the open
comments as a second text, and the picture of the view and the attached
pictures as `image` blocks when the agent takes pictures,
`promptCapabilities.image`; the handshake's answer already says it, and
the panel asks before attached pictures go to an agent that takes none). The
`session/update` notifications stream the answer
(`agent_message_chunk`) and the tool rows (`tool_call`,
`tool_call_update`); the prompt's answer ends the message with its stop
reason (`end_turn`; `max_tokens`, `max_turn_requests` and `refusal` end
it with an error). The updates with which an agent replays a loaded
session are not shown: MitCad shows its own history. **Stop** sends
`session/cancel`; the prompt ends `cancelled`, and if it has not ended 5
seconds later, the process is ended and the next message loads the
session again.

The agent asks MitCad before some of its calls
(`session/request_permission`): a call of MitCad's own tools is allowed
once, as the listener then decides and asks you by the approvals above;
every other call (the agent's own edits and commands) is rejected. A
request for a file or a terminal is refused. The agent's model is its
model selector (a `configOptions` entry of the category `model`), set with
`session/set_config_option`. An `auth_required` refusal is an account
error with **How to fix** and **Check again**.

All of the protocol is in `core/mcp/src/chat/acp.rs` (and its tests,
`acp_tests.rs`); the process and the handshake check in
`app/agent/AcpAgent.cpp`.

### The parts

The chat's own logic is in Rust (`core/mcp/src/chat.rs`): the agents'
streams as panel events, the command lines and messages, Codex's whole
JSON-RPC exchange, the approval policy, the undo merge, the history
format and the tool calls' group rows (`tool_groups`). The panel, the processes and the files are the application's
(`app/agent/`). Each agent is a class behind one interface
(`app/agent/ChatAgent.hpp`: `ClaudeCodeAgent`, `CodexAgent`, `ApiAgent`
for the API endpoints and local models and `AcpAgent` for a custom
command), so that the panel does not change with an agent's protocol.
What the three that are programs share is their base class, `ProgramAgent`
(mitcad#6469): the process started, its lines read into the chat logic's
stream, a turn that does not stop ended, and the program's time to end by
itself.
