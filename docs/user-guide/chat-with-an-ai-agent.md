This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Chat with an AI agent

**View › Chat** (Ctrl+Shift+L, ⌘⇧L on macOS, or its button beside the
assistant indicator) opens the chat panel: write what you want, for
example "a 30 × 20 × 10 mm box with the top edges rounded 2 mm", and your
own Claude Code or Codex changes the open design through MitCad's tools
while you watch. The panel finds an installed agent by itself; when it is
missing, **Install Claude Code** (**Install Codex**) opens its setup page,
and when it is not signed in, **Sign in to Claude** (**Sign in to
ChatGPT**) starts its own sign-in. In the Floating layout, drag the
panel's left edge to make it wider or narrower; MitCad keeps the width.

- With both agents installed, the header chooses between them; the other
  one starts a new conversation and stays chosen next time. **Model**
  below it sets the model the agent uses (**Default model**, the ones the
  agent names, or a name you type), from the next message on. **Effort**
  under it sets how much the agent reasons (**Default effort**, the
  agent's own, or one of its levels; Claude Code takes a typed level
  too), kept for each agent and model; beside it, dimmed, the level the
  agent reports. Higher effort can take more time and allowance and does
  not guarantee a better result. When the agent refuses a level,
  **Continue at Default** sends the message again in the same
  conversation (see [the chat panel](../ai-chat.md#choosing-the-model)).

- **Enter** sends, **Shift+Enter** starts a new line; **Selection** (on
  by default) and **View** say what goes with the message. While the
  agent works, the button is **Stop** (Esc).
- Type **@** or **[[** in the message to name an item of the design: a list
  offers its components, bodies, features, parameters, annotations, Named
  Places, to-dos, pages, drawings and attached files, and typing narrows
  it. The items named so go with the message, as in "Rework [[Rib 3]] to
  solve the problems in [[Test results]]". Text of a page or a to-do that
  you have not approved for AI assistants stays back.
- Pictures of your own (a photo of a part, a scanned drawing, a hand
  sketch, a screenshot of a data sheet) go with a message too: drop a PNG,
  JPEG, WebP, SVG or PDF file on the message field, paste a picture or a
  copied file, or choose **Attach File…** beside **View**. A WebP photo
  and an SVG drawing become a picture each, and of a PDF file of several
  pages you choose the pages, each a picture of its own named with its
  page number (mitcad#3550). They wait above the field as numbered
  thumbnails until you send (a click enlarges one, its cross removes it),
  and attaching changes nothing in the design. A picture may be 4 MB and
  8000 pixels wide and high at most, and a message carries at most 10
  pictures and 16 MB of them together, the view's picture counted; the
  panel names the limit a picture passes. The history keeps how many
  pictures went with a message, not the pictures
  ([the chat panel](../ai-chat.md#pictures-of-your-own)). Right-click a
  thumbnail to keep its picture in the design too: **Add To-do with
  Picture…** opens **Add To-do** with it among the to-do's images,
  **Insert as Image Reference…** opens **Image Reference** with it as the
  image; OK adds it as one undo step, and the picture stays with your
  message.
- With the end of the conversation in view, the answer stays in view as
  it streams in; scroll back to read and your place is kept, scroll down
  to the end and it follows again.
- The agent's calls are rows in the conversation; calls in a row between
  two of its sentences are one row (**3 calls (1 failed) · *the latest
  call***) that opens to them. Saving, opening,
  exporting and undoing what was there before the message ask first with
  a card: **Allow once**, **Always allow** or **Deny** (**Preferences › AI
  Assistants › Chat** sets what asks).
- Each message is one undo step, **AI: *its first words***: one **Undo**
  takes it back. If you change the design yourself meanwhile, the
  agent's changes stay separate steps.
- The agent can start a new design from the open one ("make a nipple
  with this thread at both ends"): it makes an empty design as **File ›
  New Design** does, in a tab of its own beside the open design (in the
  current project's top folder as **Design*N***, in a folder for designs
  under a name, or untitled), and builds in it; the open design stays as
  it is, and the conversation stays in its tab.
- The conversation is kept with the design in your own data folder (not
  in the design file) and shown again when you open the design.
- Without an agent program, the chat can use the **Anthropic API** with
  your own key, a local model in **Ollama** or **LM Studio**, or another
  OpenAI-compatible endpoint: check it under **Preferences › AI
  Assistants › Chat › API endpoints** and choose it in the panel's header.
  The key is kept in the system's keychain; a local server that is not
  running shows **Get Ollama** (**Get LM Studio**), and a model that
  cannot call tools is reported in the panel.
- An agent program of your own that speaks the Agent Client Protocol can
  be the chat's agent too: check **Custom command** under **Preferences ›
  AI Assistants › Chat › Custom agent**, give its program and arguments,
  and choose **Custom command** in the panel's header. MitCad starts it
  as it is (no adapter is installed); a command that does not answer the
  protocol's handshake is reported in the panel's state line.

If the account cannot use the service (organization restrictions, expired
sign-in, invalid API key or a credit/rate limit), the error stays in the
state line. **How to fix** opens help in the panel; after fixing the
account, **Check again** checks sign-in and one short request without your
design or conversation. **New conversation** (+) starts a fresh agent
process with the latest sign-in. For Claude Code and Codex, **Sign in
Again…** beside **Check again** opens a terminal window that signs the
agent out and in again with its own commands (`claude auth logout`, then
`claude auth login`; `codex logout`, then `codex login`). It first says
what will happen: signing Claude Code out also signs Claude Desktop out,
as they share one sign-in, and signing in again with an account whose
organization has disabled access does not fix that. When you are done in
the terminal, MitCad runs **Check again** by itself. Without a terminal
program, **How to fix** shows the commands with **Copy**.

See [the chat panel](../ai-chat.md) for the setup, the approvals, privacy
and the history.

**Taking a conversation to another computer.** **Save Conversation to
Model** in the chat panel's **…** menu saves the conversation since the
last New Conversation in the design file, so that the design opens with it
on another computer. Anyone who has the file can read it; sign-ins, keys
and account settings are not saved. A design in a project is saved as a
copy outside the project instead, and no project version, sync or MitCad
Cloud upload ever holds a saved conversation. When a folder of designs
becomes a project (also a MitCad Cloud project), or an older version is
restored over such a design, a design that holds a saved conversation
keeps it in a copy beside the project folder, `<name> with
conversation.mitcad`, and a notice names it. See [the chat
panel](../ai-chat.md#the-conversation-saved-in-the-design-file).

**Long checks by an agent.** When an agent checks a large design for
interference, or the path a body slides or turns along into place, the
check can take minutes. It runs as MitCad's own computations do: the
window keeps drawing and, after a moment, shows its progress with
**Cancel**. Cancel stops the check and the agent is told it was
canceled; the design does not change. Meanwhile other requests of
agents to the design are told to wait and try again. **Interference**
on the Inspect group checks the same way: on many bodies the window
keeps drawing and shows the progress with **Cancel**, and Cancel leaves
the panel open with the check canceled until you change a body to
check.

While you work in another application, the progress of an agent's step
shows over MitCad's window and leaves the keyboard where you type, also
when it closes. Click into MitCad to use its **Cancel** or Esc.
