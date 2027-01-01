This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Notebook

Every design has a Notebook: pages of text that are saved in the design
and point into the model. Write there why the rib is 3 mm, what the test
showed and what still has to change. The Notebook works with no AI
assistant at all; an assistant can read the pages that you approve, and
write its plan into them.

| | It answers | In the view |
|---|---|---|
| **To-do** | What has to change? | A numbered pin, if it has a place |
| **Page** | Why is it like this? How does it work? | A pin, if you pin the page |
| **Named Place** | What do we call this face, edge or point? | A small label |
| **Annotation** | What must someone who reads the drawing know? | Drawn on the model |
| **Design Instructions** | How should an AI assistant work here? | Nothing |

To-dos have a chapter of their own: [Work with an agent through
to-dos](work-with-an-agent-through-comments.md#work-with-an-agent-through-to-dos).

### The pages in the Browser

The Browser shows a **Notebook** folder under the design's name. Another
component shows one when it has a page: right-click the component and
choose **New Page** to make the first. A component that you placed several
times has one Notebook, which each of its copies shows.

- Right-click the Notebook for **New Page**, **New Folder**, **New Named
  Place**, **Search Notebook…**, **Export Notebook…** and **Import
  Notebook…**.
- Double-click a page to open it. Right-click it to rename, move, pin or
  delete it. **Move Up** and **Move Down** change the order; **Move to
  Folder** puts it into a folder.
- **Open To-dos** is at the top. It lists the to-dos of all pages.
- **Design Instructions** is the first page of the design's own Notebook.
- To read the Notebook of a linked design, right-click its component in
  the Browser and choose **Link**, then **Read Notebook…**. **Open Design**
  on the page opens that design, where you can change it.

Each change is one undo step. Pages are part of the design: versions,
copies of a component and a component saved as a design have them too. The
**To-dos** page does not go with a copy, because it says what still has to
be done in the design that it came from.

When you delete a component, its pages go with it. To-dos about its geometry
stay, on the design's **To-dos** page. Undo brings everything back.

### Write a page

The page opens in a panel beside the view. You can turn and click the model
while the page is open. The text is shown formatted, and only the line that
you write in shows its signs. You do not have to know the signs: the buttons
over the page make headings, bold text, lists, to-dos, tables and links,
and put in pictures and files.

| You write | You get |
|---|---|
| `# Load test`, `## …`, `### …` | A heading |
| `**bold**` | Bold text |
| `- wood` or `1. first` | A list |
| `- [ ] Round the corner` | A to-do |
| `[[Rib 3]]` | A link to an item of the design |
| `![[width]]` | The value of the parameter, always up to date |
| `> [!note]` | A box around the lines that follow with `>` |
| Three backticks on a line of their own | A block of code, until the next three |
| `name: value` lines between two lines `---` at the top | Properties of the page |

- **Pictures.** Paste a picture or drop a PNG or JPEG file on the page. It is
  saved in the design. A picture over 4 MB is made smaller, and MitCad says
  so. A picture from the web is never loaded: the page shows its address.
- **Files.** Attach a file, such as the PDF of a data sheet, of at most 32
  MB. A click on its link asks before it opens in another program. MitCad
  never opens a program or a script; you can only save it.
- **Undo.** Ctrl+Z in the page takes back what you typed, as in any text
  field. For the design, one stretch of writing is one undo step. It ends
  when the keyboard leaves the page, and before a save or another command.
- **Tab.** In a list, Tab moves the line in and Shift+Tab moves it back. When
  you came to the page with Tab, Tab goes on to the next control until you
  press another key or click in the page.
- **Search Notebook…** finds text on all pages. A click on a line that it
  found opens the page there.

### Links and values

Type `[[` or `@`. A list offers the components, bodies, features,
parameters, annotations, Named Places, to-dos, pages, drawings and files of
the design. Type more letters to make it shorter, and press Enter. Or click
in the view while you write: under the page, **Link to:** offers what is at
that place, which is the feature that made the face, its body and its
component.

- A click on a link selects its item and shows it in the view.
- `![[…]]` shows the item in place: a picture, the value of a parameter, or a
  property such as `![[Mass]]` or `![[Part Number]]`.
- An item of another component has the component's name before it:
  `[[Bracket/Hole 1]]`. A name without one is looked up in the page's own
  component first.
- When you rename an item, all links to it change too, in the same undo
  step.
- When several items have the name, the link is marked. Click it and choose
  which one you mean. MitCad does not guess. The choice is for this link only.
  A link keeps its item when you write, move or delete lines around it. When
  MitCad cannot tell which of two equal links you deleted, it marks the one
  that is left.
- Links work the same in a to-do that you add in the view or in the list of
  to-dos.
- You can write a link to a page before you make the page. When a page gets
  that name, the link goes to it.
- A link to an item that was deleted is shown as broken. It does not take a
  new item of the same name. Undo mends it.

### Named Places

A Named Place is your name for a face, an edge, a vertex or a point, such as
*Bearing seat*. Choose **New Named Place** in the Notebook's menu and click
the place, or click it while you write a page and choose **New Named
Place…** under the page. A name is there once in a component. The Browser
lists the Named Places, each with an eye. The name follows the geometry
when the design changes. When the geometry is gone, the place is marked as
lost; **Choose Another Place…** gives it a new one.

### Pins

Right-click a page and choose **Pin to…**, then click a component, body,
face, edge, vertex or point, or select a feature first. **Pin Shows**
chooses what is beside the pin: the first lines, the title or only the pin.
A click on the pin opens the page. The page's pin has the form of a page and
a to-do's pin is round with a number.

- A page's pin stays until you choose **Remove Pin**, also when all of its
  to-dos are done.
- The pin of a component is on each copy of it.
- When the place of a pin is gone, the pin stays at its last place and is
  marked as lost.
- The eye of a Notebook hides the pins of that Notebook. **View › To-do
  Pins** hides all pins.

### To-dos on a page

Each line that begins with `- [ ]` is a to-do. It gets its number when you
leave the line, and it is in **Open To-dos** with the others. A click on its
box marks it done. The mark beside the line pins the to-do: MitCad takes the
first link on the line as its place, or asks you to click one. If you delete
the line, the to-do is deleted.

To keep checkboxes that are no to-dos, write `todos: off` in the properties
at the top of the page.

### Plan and Run

When the [chat](chat-with-an-ai-agent.md#chat-with-an-ai-agent) is set up,
each page has two buttons:

- **Plan**: the assistant reads the page and what it links to, and writes a
  list of to-dos under the heading *Plan*. Change the list as you like.
- **Run**: the assistant works through the open to-dos in their order. It
  leaves each one **To check** with a note of what it did. You accept it or
  send it back. **Open To-dos** has **Run** too, for the to-dos of all pages.

If the page has text that you have not approved for AI assistants, MitCad
shows that text and asks first. Text on linked pages that waits for your
review is left out, and MitCad says so. Before its first message the chat
shows what is sent to the assistant's service; **Continue** starts the work.
Only you can press these buttons.
What an assistant may read is in [Instructions for AI assistants and what
they may
read](work-with-an-agent-through-comments.md#instructions-for-ai-assistants-and-what-they-may-read).

### Export and import a Notebook

**Export Notebook…** writes a folder of Markdown files (`.md`) with the
pictures and files beside them, for any program that reads Markdown. A
to-do that is to be checked is written as an open box with *(To check)*, and
its replies are under it.

**Import Notebook…** reads such a folder, also one that another program
wrote. MitCad reads only what is inside the folder that you choose. Pictures
on the web are not loaded, and HTML is shown as text. What was left out is
listed. Imported text waits for your review before an AI assistant may read
it.

A page can also be placed on a drawing: [A page of the Notebook on a
sheet](outputs.md#dimensions-and-notes).
