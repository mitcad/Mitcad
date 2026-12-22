This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Work with an agent through comments

A comment is a note pinned to the place it is about: a face, an edge, a
body, a point on a face, a feature, a sketch or a user parameter, or the
whole design. Pin
"make this hole an M6 thread" on the hole, "this fillet is too small" on
the fillet, and an AI agent (the chat panel's or one connected over MCP)
finds the open comments, does the work and marks each one addressed with
a note of what it did; you check it and resolve the comment. Comments are
saved with the design, so they wait for the next session.

1. **Add a comment.** **Add Comment** (Shift+N, the Solid tab's Inspect
   group, or the view's context menu on a face, edge, body or point)
   opens a small panel: click what the comment is about in **On** (a
   face, an edge, a vertex, a body, a shown sketch's curve or point, or a
   construction plane, axis or point), write the text in **Comment** and
   press Enter. **At the Point Clicked** pins it to the spot you clicked
   on a face or an edge instead of the whole face or edge. A feature's or
   a sketch's row in the browser or the timeline, a body's row, and a
   user parameter's row in **Edit Parameters…** have **Add Comment…** in
   their context menus too. For a request about the design as a whole
   ("plan a wall bracket for a 40 mm pipe"), check **Whole Design** in
   the panel instead of picking, or use **Add Comment…** in the menu of
   the browser's top row; this works in an empty design too. Such a
   comment has no pin.
2. **The agent addresses it.** Each comment has a numbered pin in the
   view: open ones in full color, addressed ones dimmed. The agent reads
   the open comments, makes the change and writes what it did as the
   comment's resolution, in the same undo step as the change.
3. **You resolve it.** **View › Comments…**, or a click on a pin, opens
   the Comments panel: the comments with their number, text, author,
   what they are on, status and the agent's resolution, and the replies
   under them. **Open**, **Addressed** and **Resolved** choose what it
   lists. A click on a row selects the comment's target and frames it.
   The pane under the list shows the selected row in full, its lines
   wrapped, to read and copy: a reply's row that reply, a comment's row
   the whole conversation with the resolution. Drag the divider to give
   it more room; it stays where you leave it.
   **Resolve** when the work is right (its pin goes), **Reopen** with a
   reply when it is not, **Reply…** to answer, **Edit…** to correct the
   selected comment or reply, **Delete** to remove
   it. Reply… shows the reply you answer above the text: the one you
   selected, or the latest one when the comment's row is selected. Every
   change is one undo step.

When the agent needs to know something before it starts, it asks in a
reply and leaves the comment open: its status reads **Open, waiting for
your answer** until you reply. An agent connected over MCP can work
this way in a loop: it takes the open comments, asks back where needed,
waits for your answer and then makes the change ([comments for
agents](../mcp.md#comments-for-agents)).

A picture often says it better. Add Comment's panel, **Add Comment…** and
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
with the comment or reply; the Comments panel shows them as small
pictures under its text, and a click opens one to fit, zoom, pan and
**Save Image As…**, or **Remove Image** to take that picture off its
comment or reply. An agent sees the same images, and can attach a
picture of its result to its reply.

To correct a comment or a reply later, select its row in the Comments
panel and click **Edit…**, whoever wrote it, you or an agent. The dialog
shows its text and each of its images on a row with its own **Remove
Image**; **Attach Image…** and **Capture and Annotate…** add more. To
replace a picture, remove it and add the new one. **OK** makes all of it
one undo step; **Cancel**, or OK without a change, changes nothing. The
author, the time and the status stay: an addressed comment stays
addressed until you reopen it.

A comment whose target is gone (the face was removed by a later change)
keeps its pin at its last place with a warning look; select a new target
and **Retarget** it. **View › Comment Pins** (or its button in the
navigation bar) hides or shows all pins.

By default only you resolve comments: an agent can add comments of its
own, reply and mark them addressed (with a note of what it did), but its
resolve is refused, so every change an agent makes waits for your check.
**Preferences › AI Assistants › Agents may resolve comments** lets an
agent resolve them itself, without marking them addressed first.
