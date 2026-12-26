This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Connect an AI assistant

With a design open, choose **Help › Connect AI Assistant…**, click the
assistant indicator, or choose **Connect AI Assistant…** in
**Preferences › AI Assistants**.

1. Choose the assistant: **Claude Desktop**, **Claude Code**,
   **ChatGPT / Codex** or **Other**. The dialog starts with the one chosen
   last, or else the first one installed on this computer. In its lines
   ChatGPT / Codex is called Codex (**Ready to connect Codex**). It
   connects through Codex on this computer, the Codex CLI or the Codex
   app, which read the same settings; ChatGPT's chat window cannot
   connect to MitCad.
2. Press the button beside the state line. The line names the next step
   and the button does it:

   | State line | Button | What to do |
   |---|---|---|
   | *Assistant* was not found on this computer | **Get Claude Desktop** or **How to install** | Install it from the page that opens, then come back. If it is installed after all, press **Connect anyway** (Claude Desktop, ChatGPT / Codex) |
   | Ready to connect *assistant* | **Connect** | MitCad sets the connection up |
   | Approve MitCad in Claude Desktop, then start a new chat | **Open in Claude Desktop again** | Approve the extension in Claude Desktop; the button opens it again if needed |
   | Install Claude Desktop first, in red | **Get Claude Desktop** | No application on this computer took the extension and Claude Desktop was not found (also after **Open Claude Desktop** found it gone): install Claude Desktop, then choose it again |
   | Installed in Claude Desktop, not connected: turn the MitCad extension off and on in Claude Desktop, or start a new chat | **Open Claude Desktop** | The extension is installed in Claude Desktop, but Claude Desktop is not connected to MitCad now. In Claude Desktop, open **Extensions** in **Settings** (under **Desktop app** in newer versions), turn **MitCad** off and on again, or start a new chat; nothing needs to be installed again. When Claude Desktop's settings look different, Anthropic's article [Getting started with local MCP servers on Claude Desktop](https://support.claude.com/en/articles/10949351-getting-started-with-local-mcp-servers-on-claude-desktop) shows where the Extensions page is now |
   | Install the extension in Claude Desktop | **Show in Explorer** (**Show in Finder** on macOS), and **Open Claude Desktop** | Claude Desktop is installed but does not open the extension by itself (Claude Desktop from the Microsoft Store). The line below says where: **In Claude Desktop, open Extensions in Settings (under Desktop app in newer versions), then drag** the saved `mitcad-desktop.mcpb`, which the button shows selected, **onto that page or use Advanced settings › Install Extension…** (do not double-click the file). Both routes are on the Extensions page; when Claude Desktop's settings look different, Anthropic's article [Getting started with local MCP servers on Claude Desktop](https://support.claude.com/en/articles/10949351-getting-started-with-local-mcp-servers-on-claude-desktop) shows where that page is now. Approve and enable the extension, then start a new chat |
   | Start a new Claude Code session to use MitCad | none | Start a new conversation in Claude Code |
   | Start a new Codex session to use MitCad: run codex in a terminal or open the Codex app | none | Run `codex` in a terminal on this computer, or open the Codex app; the new session connects and the line becomes **✓ Connected: Codex**. ChatGPT's chat window does not read Codex's settings and cannot connect to MitCad, also when it is ChatGPT's desktop app |
   | Reconnect MitCad in Claude Code (/mcp › mitcad › Reconnect) or start a new session | none | After a disconnect, run `/mcp` in Claude Code, choose **mitcad**, then **Reconnect**, or start a new session |
   | Codex disconnected: run codex in a terminal or open the Codex app to start a new session | none | After the Codex session ended, run `codex` in a terminal again or open the Codex app |
   | *Assistant* is idle and connects again by itself when it uses MitCad | none | Nothing: go on in the assistant. MitCad gave its place to another assistant while it was idle |
   | ✓ Connected: *assistant* | **Disconnect** | Work with the assistant; **Disconnect** keeps its setup, the design and unsaved changes |
   | Blocked in the assistant menu | **Allow** | The assistant is unchecked under **Incoming connections** in the assistant indicator's menu, or you pressed **Disconnect**: MitCad refuses its connections, also after a restart. **Allow** (or checking it again in the menu) lets it connect again; then use the step shown |
   | A short message saying what went wrong, in red | **Try again** | Do what the message says, then try again |

   Connected shows for the assistant that is connected, by its name
   (**Claude Desktop (chat)** and **Claude Desktop (Code tab)**, both
   under **Claude Desktop**, **Claude Code**, **Codex**; another assistant
   by the name it gives itself). With another assistant chosen, a quiet line
   names it (**Also connected: …**), and **Disconnect** then ends only the
   chosen assistant's connection and names it (**Disconnect Claude Code**;
   with **Other**, the assistant's own name).
   For **Other**, **Copy configuration** copies the settings to paste into
   your assistant's settings.
3. The line **Folder for designs:** names the folder the assistant can
   open designs from and save them to (with its subfolders). **Connect**
   (or **Connect anyway**, **Copy configuration**) allows that folder;
   **Change…** picks another first. Without an allowed folder, the
   assistant can only save a design that already has a file. The allowed
   folders are listed in **Preferences › AI Assistants**.

**Advanced** shows what sets the connection up by hand: the
**Configuration** (the settings to paste) and the **Command** that
registers MitCad (**PowerShell command** on Windows), each with its own
**Copy** button, and the **Codex settings file** with **Change…** (for
ChatGPT / Codex; a file other than `config.toml` takes the configuration
only). When several MitCad windows are open, **Copy
Command for This Window** gives a command that connects to this window
only. Saved assistant setups connect to the MitCad window active last when
the connection starts. Switching to another window later keeps the existing
connection with its original design. With several windows open, the state
line says **in this window** or names the other connected design; only the
connected window's assistant indicator shows the agent. The dialog checks
the installations and the connection every second.

Connect never changes unrelated settings: it backs up the assistant's
settings first, changes only MitCad's entry, and asks before it replaces
a connection to another MitCad installation. Settings managed by an
administrator are not changed. See [the MCP guide](../mcp.md#connect-from-mitcad)
for the details of each assistant.

With the Linux AppImage, the assistant starts the AppImage file itself
(`MitCad.AppImage cli mcp --connect`). If you move or rename the AppImage
file afterwards, choose **Connect** again.

**The assistant indicator.** Beside the project indicator, the assistant
indicator shows whether AI assistants are connected to the window: **No
assistant** with a hollow dot (the window accepts them), **Claude Code
connected** with a colored dot (one assistant; **2 assistants connected**
with several), or **Assistants unavailable** with a struck-through dot
(the window cannot accept them, for example when MitCad was started with
`--no-mcp`). When you have blocked an assistant in its menu, the indicator
says so as well: **No assistant · 1 blocked** or **1 connected · 1
blocked**. On Windows and Linux it is in the top bar's title row in
both layouts, on a Mac in the title row of the Floating layout and in the
status bar of the Docked layout. In the title bar row of Windows and
Linux it is a small plug icon with the dot on its corner and a ˅; the text is in its
tooltip and at the top of its menu.
Its tooltip gives the details, with the window's instance id and port.

With no assistant connected, a click on the indicator opens **Connect AI
Assistant**; its arrow, or a right click, opens its menu. Otherwise a
click opens the menu. With assistants unavailable, the menu says why
first. The menu has two sections, with a checkmark and a state on each
row:

- **Incoming connections**: the assistants that work in MitCad, such as
  **Claude Desktop (chat)**, **Claude Desktop (Code tab)**, **Claude
  Code** and **Codex**: each one set up with **Connect AI Assistant**, and
  any other assistant that connected since MitCad started. Its state is
  **connected since** *time*, **not connected**, **idle, connects again by
  itself** or **blocked**. MitCad takes 8 assistants at once: when a ninth
  connects, the one idle the longest gives it its place and connects again
  by itself when you next use it. A checked assistant may connect. Uncheck
  it to disconnect it and refuse its connections; check it again to let it
  connect at once. The name and version the assistant gives itself are in
  the row's tooltip.
- **Outgoing connections**: the agents the chat panel can use (each
  Claude Code found, Codex, and the API agents and the custom command you
  turned on in **Preferences › AI Assistants**), with the state the chat
  panel shows. A checked agent is offered in the chat panel. Uncheck it to
  take it out of the panel's list: MitCad then never starts it.

The checkmarks are kept when MitCad restarts. Below them are **Connect AI
Assistant…**, with several MitCad windows open **Copy Command for This
Window** (a command that connects to this window only), and **Folders
Assistants May Use…** (**Preferences › AI Assistants**).
