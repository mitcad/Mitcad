This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Work with an agent through to-dos

A to-do says what has to change, at the place where it has to change: a
face, an edge, a body, a component, a point on a face, a feature, a sketch
or a user parameter, or the whole design. Pin "make this hole an M6 thread"
on the hole and "this fillet is too small" on the fillet. You can do the
work yourself, or an AI agent (the chat panel's or one connected over MCP)
takes the open to-dos, does the work and leaves each one **To check** with a
note of what it did. To-dos are saved with the design, so they wait for the
next session. (They were called comments before, and [MCP](../mcp.md#comments-for-agents)
still calls them so.)

1. **Add to-dos.** Choose **Add To-do** (Shift+N, the Solid tab's Inspect
   group, the **To-do** button of the selection card, or the context menu of
   the view) and click the place. A line opens there: type what has to
   change and press Enter. The to-do has its pin, and the next click takes
   the next place, until you press Esc. Alt+Enter (Option+Return on macOS)
   adds the to-do and also lets the AI assistants on this computer read it.
   Choose a component in the Browser first for a to-do about the whole
   component; its pin is on each copy.

   **More…** in the line opens the full panel. There you find **Whole
   Design** for a request about the design as a whole ("plan a wall bracket
   for a 40 mm pipe"), also in an empty design, **At the Point Clicked**,
   which pins the to-do to that spot instead of the whole face or edge, and
   images. **OK and Share with AI** adds the to-do and approves it for the
   AI assistants at once.

   A feature's, a sketch's and a body's row in the browser or the timeline,
   and a user parameter's row in **Edit Parameters…**, have **Add To-do…**
   in their context menus too; so have a setup's, an operation's and a
   toolpath pattern's row under **CAM**. A to-do on a parameter, on a row
   under **CAM** or on the whole design has no pin.

   You can also write to-dos as lines of a page: [To-dos on a
   page](notebook.md#to-dos-on-a-page). A to-do that you add in the view goes
   on the **To-dos** page of the component that you clicked. MitCad makes
   that page when it is first needed.
2. **The agent does the work.** Open to-dos have a pin in full color, the
   ones to check a dimmed one. The agent reads the open to-dos, makes the
   change and writes what it did, in the same undo step as the change.
3. **You check it.** **View › To-dos…**, **Open To-dos** at the top of the
   Notebook, or a click on a pin opens the list of all to-dos: their number,
   text, author, what they are on, their page, status and the agent's note,
   with the replies under them. **Open**, **To check** and **Done** choose
   what it lists. A click on a row selects the to-do's place and frames it,
   and shows its line on the page.
   The pane under the list shows the selected row in full, its lines
   wrapped, to read and copy: a reply's row that reply, a to-do's row
   the whole conversation with the note. Drag the divider to give
   it more room; it stays where you leave it.
   **Accept** when the work is right (its pin goes). **Send Back…** when it
   is not: the to-do is open again, with your reason as a reply if you give
   one. **Reply…** answers, **Edit…** corrects the
   selected to-do or reply, **Delete** removes
   it. Reply… shows the reply you answer above the text: the one you
   selected, or the latest one when the to-do's row is selected. **Run** has
   the chat's assistant work through all open to-dos. Every
   change is one undo step.

When the agent needs to know something before it starts, it asks in a
reply and leaves the to-do open: its status reads **Open, waiting for
your answer** until you reply. An agent connected over MCP can work
this way in a loop: it takes the open to-dos, asks back where needed,
waits for your answer and then makes the change ([comments for
agents](../mcp.md#comments-for-agents)).

A picture often says it better. Add To-do's panel, **Add To-do…** and
**Reply…** have **Attach Image…** (a PNG or JPEG file of at most 4 MB)
and **Capture and Annotate…**: the view is shown as it is, drag a
rectangle over the part to capture (or take the **Whole View**), and mark
it up with **Freehand**, **Line**, **Polyline** (click its corners,
double-click or Enter to end), **Arc** (a half circle over your drag),
**Rectangle**, **Parallelogram**, **Arrow** and **Text**, in a choice of
colors and three line widths. With **Select** you move a shape, drag its
points (an arc's middle point bends it) or delete it; Ctrl+Z and the undo
and redo buttons take back and redo each change. **Attach** keeps the
picture with its shapes as one image. The images are saved in the design
with the to-do or reply; the list shows them as small
pictures under its text, and a click opens one to fit, zoom, pan and
**Save Image As…**, or **Remove Image** to take that picture off its
to-do or reply. An agent sees the same images, and can attach a
picture of its result to its reply.

To correct a to-do or a reply later, select its row in the list
and click **Edit…**, whoever wrote it, you or an agent. The dialog
shows its text and each of its images on a row with its own **Remove
Image**; **Attach Image…** and **Capture and Annotate…** add more. To
replace a picture, remove it and add the new one. **OK** makes all of it
one undo step; **Cancel**, or OK without a change, changes nothing. The
author, the time and the status stay: a to-do that is to be checked stays so
until you accept it or send it back.

A to-do whose target is gone (the face was removed by a later change)
keeps its pin at its last place with a warning look; select a new target
and **Retarget** it. **View › To-do Pins** (or its button in the
navigation bar) hides or shows all pins.

By default only you mark to-dos done: an agent can add to-dos of its
own, reply and leave them to check (with a note of what it did), but it
cannot accept them, so every change an agent makes waits for your check.
**Preferences › AI Assistants › Agents may mark to-dos done** lets an
agent do it itself.

## Instructions for AI assistants and what they may read

Write down once how AI assistants should work on your designs, the way a
software project keeps notes for its agents: conventions, design intent,
working practices ("use metric fasteners, M6 where possible", "keep a
draft of at least 2 degrees").

- **Project Instructions** apply to every design of a project: Project
  Settings › *Project instructions for AI assistants* › **Edit
  Instructions…**. They are saved as a version of the project, so
  everyone working on it sees them.
- **Design Instructions** go with one design, also one in no project:
  **File › Design Instructions…** opens them, the first page of the design's
  [Notebook](notebook.md#notebook). **Share with AI** on that page approves
  the text for the AI assistants on this computer. Undo takes an edit back.

Both are Markdown. They guide an assistant; your request in the chat or the
to-dos you ask it to handle say what to do. The other pages of the Notebook
tell an assistant about the design, not how to work.

**Nothing is read before you approve it.** Instructions, pages,
to-dos, replies, notes and images can come from anyone who worked
on the design, and text can try to steer an assistant. MitCad gives an
assistant (the chat panel's or one connected over MCP) only what you
approved on this computer, piece by piece:

1. When something waits, the message band says **AI assistant content
   waiting for your review: …** with what it is: instructions, to-dos,
   replies, notes, pages and images. **Review Content…** opens the review;
   **Ignore** hides the notice until something else waits.
2. **File › Review AI Assistant Content…** lists every piece with its
   status and its text. A to-do's or a reply's images are shown under
   the text; click one to see it whole. They are shared with the text, so
   look at them before you approve. Check the ones you want an assistant
   to read and **Approve Checked**; **Revoke Checked** takes an approval
   back. Changed text waits for review again and shows what you approved
   before. Moving or editing geometry keeps your approvals. A page is
   reviewed in pieces: each paragraph, list, table, picture and to-do is one,
   so a new line does not send the rest of the page back.
3. When you write a to-do or a reply yourself, **Share
   with AI assistants** approves it as you save it. In the **Add To-do**
   panel the **OK and Share with AI** button does the same with one click,
   and in the line in the view Alt+Enter (Option+Return on macOS);
   **OK** and Enter add the to-do without approving it. Only you can
   press that button: an assistant's click on it, or its keys, are
   refused. If an assistant has just changed the panel, MitCad asks you to
   look at the to-do and press again.

   **Preferences › AI Assistants › Share what I write with AI assistants**
   (off at first) approves everything that you type or paste in to-dos and
   pages on this computer as it is saved. Text of other people, of
   assistants, and imported or downloaded text still waits for your review.
   A paragraph that has such text in it waits also after you changed it.
4. The chat's **Instructions** button shows which instructions the agent
   gets.

Your approvals stay on this computer, for you alone: they are never
saved in the design or the project, and never published. A revocation
stops what MitCad sends from then on, but cannot take back what an
assistant already read. An assistant that reads your files itself (with
a shell or file tool) sees everything in them, approved or not.

**MitCad Cloud.** Publish Design to MitCad Cloud offers **Include the
project's instructions**, **Include the design's instructions** and
**Include the design's Notebook**, all unchecked, with **Preview…** of
exactly what goes; what you leave out is not in the copy. Your to-dos go
with every copy. When you open a MitCad Cloud project or design whose
instructions were written elsewhere, also from a link, MitCad asks first:

- **Preview Instructions…** shows the texts.
- **Open Without AI Instructions** keeps the project's instructions and
  the design's own from AI assistants in the design you open, also when
  you approved them before. Other designs of the project stay as they
  are. When you open a whole project, it does so in each of its designs
  that is not open already; the dialog says so. The files do not change.
  Choose **Enable Instructions** in the review to allow them again in a
  design.
- **Open** opens it as it is: the instructions still wait for your
  review.
- **Cancel** opens nothing.

**Without the application.** On a computer without a screen, `mitcad-cli
ai-content` lists, shows, approves and revokes the same pieces at a
terminal ([the command line](command-line.md)).
