This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Files and projects

MitCad saves a design as a `.mitcad` file. A design is a single file, or
it is part of a project. A **project** is a folder whose designs keep
their versions. This chapter tells how MitCad saves and recovers
designs, how projects and versions work, and how you share a project
with other people.

### Saving and recovery

A design is a `.mitcad` file. Outside a project, the design is a
single-file design: MitCad stores its imported bodies inside the file.
In a project, MitCad stores the imported bodies in the project's folder
instead (refer to [Versions](#versions)).

A `*` in the window title shows that the design has unsaved changes,
and so does a `•` after the design's name on its tab when several designs
share a window. On a Mac, the title bar row shows **Edited** under the
design's name.
A design that has no file yet has the name of what it was made from on
its tab and in the window title: a version opened as a design of its own
("housing v1"), or an imported file opened as a new design. Only a new,
empty design is **Untitled**, or has the name that you set for new designs
(*Name of a new design* below).
**New**, **Open** and the close of a design ask about unsaved changes
first. If you open a file that is not a valid design, MitCad names the
place of the error.

**Save** is also on, without the `*`, when a design took changed linked
files as it opened. Save it to put them in its file, for example so that an
assembly that links it can take them. If you close it without saving, MitCad
does not ask, and takes them again the next time the design opens.

**Revert.** **File › Revert** drops your unsaved changes and opens the
design again as you last saved it, in the same tab and with the same view.
MitCad asks first, because Undo cannot bring the changes back: **Revert**
drops them, **Cancel** (the default) keeps them. After Revert the design
has no undo history, and MitCad does not offer the dropped changes for
recovery. If another program changed the file since you opened it, Revert
opens the file as it is now. If MitCad cannot read the file, for example
because it was moved or deleted, it says so, and your design stays open
with its changes. Revert is off when there are no unsaved changes, for a
design that you have not saved yet and for a design that is open
read-only. To go back to an older version of a design in a project, use
**Version History…** (refer to [Versions](#versions)).

**Save when the folder is gone.** If the folder of the open design was
renamed, moved or deleted outside MitCad, Save writes nothing and does not
make the folder again. MitCad says that it could not save the design, and
why. Your changes stay unsaved: the mark stays, MitCad still asks when you
close the design, and it keeps the recovery data. Use **Save As…** to save
the design in another folder, for example in the renamed one.

**Save when the file changed outside MitCad.** Another program or another
MitCad can change the file of a design while you have it open, for example
in a shared or a synced folder. MitCad then says so once: "part.mitcad
changed on disk since you opened it. Save asks before writing over it."
Your unsaved changes stay, and MitCad does not read the file again by
itself. When you save, MitCad compares the file with what you opened or
saved last. If it is different, MitCad asks first:

- **Overwrite** replaces the file, and the other changes in it, with your
  design. If the file changes again while the question is open, MitCad asks
  again.
- **Save As…** (the default) keeps both: your design goes to another file.
- **Cancel** saves nothing.

To see the other changes, save your design under another name and open the
file. In a project that keeps versions, Save asks with more choices (refer
to [Versions](#versions)). To keep two people from editing one design,
MitCad also locks it (*Designs outside projects* in
[Edit locks](#edit-locks)).

**Save of a new design.** When you have a Git project (refer to
[Sharing a project](#sharing-a-project)), **Save** (Ctrl+S) of a design
that has no file yet asks where to save it:

- **Save on This Computer…** opens the file dialog, as **Save As** does.
- **Save to Project…** opens the project picker of **File › Save to
  Project…**, so that every save of the design records a version.
- **Cancel** or Esc saves nothing.

Select **Remember my choice** to save new designs the same way from now
on, without the question. To get the question back, set **Save of a new
design** to **Ask** on the Files and Saving page of **Tools › Preferences**
(**MitCad › Settings** on macOS). There you can also choose **On this
computer** or **To a project** yourself. Without a Git project, Save
of a new design works as Save As. Save As, Save to Project and the Save
of a design that has a file do not change.

**Name of a new design.** On the Files and Saving page of **Tools ›
Preferences** (**MitCad › Settings** on macOS) you can give new designs a name
with the date and time. Type a pattern in **Name of a new design**:

| In the pattern | Becomes |
|---|---|
| `{YYYY}`, `{YY}` | The year with four or two digits |
| `{MM}`, `{DD}` | The month and the day |
| `{HH}`, `{mm}`, `{ss}` | The hour (0 to 23), the minute and the second |

Other text stays as you type it. With `{YY}{MM}{DD}_{HH}{mm}`, a design that
you make on 27 December 2026 at 15:30 is `261227_1530`. The field does not take
characters that a file name cannot have, for example `:`; a note under it says
so. An untitled design shows the name on its tab, in the window title and in
**Recover Unsaved Work**, and Save and Save As fill it in. In a project, New
Design proposes it. If the name is taken in the folder, MitCad adds `_2`, `_3`
and so on. Without a pattern, new designs are **Untitled**, and **Design1**,
**Design2** and so on in a project. Components keep their own names.

**Save new designs at once.** Select **Save new designs at once in** on the
same page and choose a folder with **Browse…**. **New Design** outside a
project then makes the design's file in that folder without a question. The
empty design that MitCad starts with gets its file when you first change
something in it. After that, the design is like any design you saved: **Save**
writes the file, and MitCad keeps the recovery data of later changes in the
recovery folder, not beside the file. To move the design to another place, use
**Save As…** or **Save to Project…**: MitCad goes on with the new file, and the
first file stays where it was. If the folder is gone or MitCad cannot write in
it, the design stays without a file, and MitCad says why. A design that you
begin on the Start page while it shows a project is not saved there: its first
save offers that project.

A new design that you began on the Start page while it showed one of
your projects (its **New Design**, or the empty design that waits under
the page) is offered that project and folder when it is saved to a
project. If the folder is gone or cannot be written, the project's top
folder is offered instead; if the project is gone or cannot be written,
MitCad asks where to save it as for any new design. A design that
already has a file is always saved to its own file and project.

### Open and Save As

**Open…** (Ctrl+O) opens one dialog for every place a design can come
from. The places are listed on the left:

- **This computer**: type the path of a design, or of a file that Open
  imports as a new design (STEP, an `.f3d` design and the other formats
  of [File formats](import-and-export.md#file-formats)), and press Enter. **Browse…** opens
  the system's file dialog instead. The list below shows the files that
  you opened last on this computer.
- **Projects**: your projects with their designs. Select a design and
  click **Open**, or select a project to open it with the design that
  you opened last in it. **Browse and Search…** opens the project
  browser of **File › Open from Project…**, with its folders, versions
  and search. **Another Folder…** opens a folder that is not listed as a
  project, or makes a folder of designs a project.
- **MitCad Cloud** (only while MitCad Cloud is on): **Continue** lists
  your MitCad Cloud projects and the files shared with you, as **Open
  from MitCad Cloud…** does. The one that you choose is downloaded and
  opens.
- **Git address**: paste the address of a project's git repository.
  **Open** then asks for its folder on this computer, and gets the
  project.

**Read-only** opens a design without its edit lock, so that you can look
at it while someone else edits it. It applies to This computer and to a
project's design. Open asks about the unsaved changes of the open design
first, when the design that you open replaces it.

**Open Recent** lists the designs that you opened or saved last, each
with its project, and below them the projects that you used last. Each
entry has the icon of its kind: a design, a Local project, a Git
project or a MitCad Cloud project. Its tooltip tells the kind and where
it is. A project opens with the design that you opened last in it.
**Clear Recent Files** empties the list of designs. **Recover
Designs…** is the last entry.

**Save As…** (Ctrl+Shift+S) asks where the design goes:

- **This computer**: the path of the file, with the design's name
  filled in. Type another name or path and press Enter, or click
  **Browse…** for the system's file dialog. If the file is there
  already, MitCad asks before it replaces it. The window opens wide
  enough to show the whole path with room for a longer name, as far as
  the screen allows; a longer path scrolls in the field.
- **A project**: **Continue** opens the project picker. In a project,
  the picker starts in the design's project and folder, and **Another
  Folder…** saves outside the projects. Else it is the picker of
  **File › Save to Project…**, with **New Project…**. Every save of the
  design in a project records a version.
- **MitCad Cloud** (only while MitCad Cloud is on): the design becomes a
  new MitCad Cloud project of its own, and every save of it goes there.
  **Continue** opens the Start page's form for the project's name,
  place, license and tags.

A design in a project starts at **A project**, other designs at **This
computer**. Save As always leaves the file that the design came from
where it was. **Open Project…**, **Open from Project…**, **Open
Read-Only…**, **Open from MitCad Cloud…** and **Save to Project…** stay
in the command search and keep their shortcuts. They go straight to
their own dialogs.

**Previews in Windows.** With MitCad installed by its installer, Explorer
and the system's file dialog (**Browse…**) show a design's picture: as its
thumbnail in the icon views, and larger in the preview pane (Alt+P). The
picture is the 3D view as it was when you last saved the design in MitCad.
A design that was saved without a picture shows the file type's icon and an
empty pane: open it in MitCad, change it and save it. Windows itself may not
preview a file that was downloaded from the internet. If you trust the file,
turn on **Unblock** in its **Properties**.

**Follow the initial folder.** Save As on this computer starts in the
folder that Open and Save As used last, and Export in the folder of the
last export. To keep the files of a design together, turn on **Follow the
initial folder** in **Tools › Preferences › Files and Saving**. Save As,
**File › Export** and the kinds of file that Export offers then start in
the folder where the design was first saved, also after you saved or
exported it somewhere else and after a restart. You can still choose any
other folder. MitCad remembers the first folder on this computer only; the
design does not contain it. A design that MitCad has not seen saved for
the first time starts in the folder that it is in. A new design that is
not saved yet, a design from MitCad Cloud and a design whose first folder
is gone start as if the preference were off.

### Export on Save

A design can write its STEP, STL or 3MF on each save. The file is then
never older than the design. This is off until you turn it on, for each
design by itself.

1. In the Browser, open **Design Settings** and double-click **Export on
   Save**, or select **Manage › Design › Export on Save…**.
2. Tick **STEP**, **STL** or **3MF**, one or more of them. **Options…**
   beside a format opens the same options as **File › Export**.
3. Click **OK**. The change is one undo step. The Browser's row shows the
   formats, or *Off*.

**What is written.** The bodies that the design shows, as **File › Export**
writes the visible bodies. The files have the design's name and the ending
of their format, for example `Bracket.step` beside `Bracket.mitcad`. When
the timeline is rolled back, the files have what you see, and the status bar
says that the timeline is rolled back.

**Where.** The files go beside the design. **Folder…** chooses another
folder, and **Beside the Design** goes back:

- A folder inside the design's own folder or its project is kept in the
  design. It goes with the design to other computers.
- Any other folder is kept on this computer only, for this design. On
  another computer, the design asks for a folder there. Thus a design that
  you got from somebody else never writes outside its own folder, unless you
  chose the folder yourself.
- A design in MitCad Cloud has no folder of its own to show, so the window
  asks for one. It offers the folder that you used last.

**When.** After **Save**, **Save As…**, **Save All** and the save when you
close a design. An autosave does not write the files, and a save that
changed nothing in the bodies, their looks or the options leaves them as
they are. The files are written in the background, and you can go on with
the design meanwhile. They have the state that you saved. If you save again
before they are done, MitCad finishes them and then writes the newest state.
When you close the design, MitCad waits for them; **Skip** closes at once
and leaves the older files.

**Edit in Place.** **Save Source** saves the source design without its
files. Open the source design and save it there to write them.

**A file that is there already.** If MitCad did not write a file of that name
for this design, the file stays. The status bar asks once: **Replace**
replaces it now and on later saves, **Folder…** chooses another folder.

**When a file cannot be written.** The design is saved, and the older file
stays whole. The status bar says why, for example that the disk is full or
that another program has the file open. **Details** shows each file and
why it was not written; **Folder…**, in the status bar and in Details,
chooses another place for them. The next save that changes the design
tries again; to try at once, click **Folder…** and then **OK**.

**Save As.** The copy keeps the setting and writes files under its own name.
A folder that is kept on this computer only is asked for again.

**In a project.** The files are not recorded as versions, and MitCad does
not send them with the project. The Projects panel shows them as `new`
among the project's other files; only **Record Changes** there records
them. To keep them out of the panel, of Record Changes and of other programs
that use git, add lines such as `*.step`, `*.stl` and `*.3mf`, or the
folder's name with `/` after it, to the project's `.gitignore`. Do not add a
line for a format of which the project keeps files on purpose. A program
that synchronizes folders does not read `.gitignore`: exclude the files or
their folder in its own settings, or choose a folder that it does not
synchronize.

`mitcad-cli` and agents write the files only when they are asked to:
[Command line](command-line.md).

### Optimize Design

A design keeps what you added to it also after nothing uses it any
more: the texture of a library appearance that only an unused material
names, an appearance or a material you no longer give to
anything, a print profile no one chooses, a sketch block without
instances, a property type, a CAM machine, a post or a tool holder that
nothing uses, a table nothing reads and a user parameter nothing refers
to. An appearance's texture can take megabytes of the file.

**Optimize Design…** (the **Manage** tab's **Design** group, and the
**File** menu after **Design Properties…**) lists these items by kind.
Each kind shows its total, each item its name and how much it adds to
the design file, in kB or MB. Check the items to remove; the line beside
the buttons says what they free (*Frees 24.3 MB*). **Remove** takes the
checked items out of the design in one step, **Optimize Design**, which
**Undo** takes back whole. Nothing is computed again and the view does
not change. **Cancel** changes nothing.

- At the start every item is checked except the user parameters and
  the tables, which you may keep for later use.
- An item counts as used when anything in the design names it: a body,
  a face, a component, a material's list of appearances, an expression
  (an appearance or a material that a parameter, a table cell or a
  configuration names), an occurrence, a linked design's body, a Flex
  item, a filament change, a plastic rule, a property, a CAM setup or a
  tool. The default material's appearance counts as used while a body
  shows it: a body without a material (of its own or of its component)
  and without an appearance of its own. When every body has another
  appearance or another material, its texture is no longer saved.
- An item that only another unused item uses (an appearance that only
  an unused material lists) is listed too. You can check it only while
  that item is checked; its tooltip says which one.
- When something uses a checked item by the time you click Remove,
  MitCad says so and removes nothing.
- A design with nothing unused shows *Nothing in this design is unused:
  there is nothing to remove.* and only **Close**.

### Several designs at once

New Design and Open keep your current design open and add another document.
A design that you made with New Design stays open too, even while it is
empty. Only the empty Untitled design that MitCad starts with, or that waits
under the Start page when no design is open, gives its place to the next
design. Opening a file already open brings its document forward. Every document keeps its
own selection, running command, undo history and save questions.

**Window › New Window** (Ctrl+Shift+N, Cmd+Shift+N on macOS) opens a separate
window. The Window menu also lists the open designs, checks the active
one and offers **Minimize**. **Close** (Ctrl+W, Cmd+W on macOS), a design
tab's × and the tab's Close close just that design. When it is the last
design, MitCad asks about unsaved changes and then shows the **Start page**
with no design open: the window stays, and New Design, Open or a design on
the Start page carries on from there. **Quit** asks about changed designs
one by one; Cancel stops quitting. Closing the window itself (its close
button, File › Exit) ends MitCad.

To quit MitCad when you close the last design, as closing its window does,
turn on **Quit MitCad when the last design is closed** in **Preferences ›
General** (on macOS, **Settings › General**). It is off by default.

In **Preferences › General**, **Open in the current window** restores the
previous replacement behavior. **Open designs in: Tabs / Windows** chooses
how new documents appear on Windows and Linux, with Tabs as the default.
The tab bar shows only while two or more designs share a window: with one
design the window looks as it does without tabs, the tabs appear below the
menu bar when a second design opens there, and they go again when one
design is left.

**Reaching every open design.** When many designs are open, the tabs in
the top bar narrow, and when even that is not enough, the first tabs
leave the row while the shown design's tab stays in sight.

- **The ˅ after the tabs** (shown while two or more designs share the
  window) and **Window › Open Designs…** (Ctrl+Shift+A) open a list of
  the window's designs in tab order, each with its color dot and name, a •
  when it has unsaved changes and a ✓ on the one shown. Designs of the
  same name show their folders. Below a line come the designs of your
  other MitCad windows, under each window's name. Type in the search field
  at the top to keep only the designs whose names contain the text (upper
  or lower case does not matter); move with the arrow keys and press
  Enter, or click a design, to show it: its whole tab comes into sight in
  the row. A design of another window brings that window forward. Esc
  closes the list and changes nothing.
- **Next Design** (Ctrl+Tab) and **Previous Design** (Ctrl+Shift+Tab) go
  through the window's designs in the order you last showed them.
  Ctrl+Tab pressed and released at once shows the design you showed
  before; press it again to go back. Keep Ctrl held after Ctrl+Tab and a
  list of the designs in that order appears, the current one first and
  the previous one selected: Tab moves down, Shift+Tab up (both wrap
  around), and so do the arrow keys. Releasing Ctrl shows the selected
  design; Esc, or a click outside the list, or another MitCad window
  activated, changes nothing; a click on a design shows it at once.
  Ctrl+Shift+Tab starts from the other end, at
  the design you showed least recently. Showing a design by its tab, the
  Window menu, the list or these keys counts, and so does opening it or
  moving it into the window. The keys work from the 3D view, the Browser,
  panels and text fields: a field's text and its selection stay as they
  were when you come back to its design, by these keys or by its tab, and
  after Esc the keyboard is back in the field. A dialog keeps its own
  Ctrl+Tab. A design closed while the list is open leaves it at once.
- **Next Tab** (Ctrl+PgDown) and **Previous Tab** (Ctrl+PgUp) show the
  tab to the right or to the left, wrapping at the ends.
- **Preferences › General › Ctrl+Tab switches** chooses **In recently used
  order** (the default for a new installation) or **In tab order**, where
  Next Design and Previous Design go one tab right or left, wrapping, with
  no list, as before. Settings kept from an earlier version start with
  **In tab order**; your choice is kept from then on.
- The five are commands: change their keys in **Keyboard Shortcuts**;
  **Help › Keyboard and Mouse Overview** lists them. A key for Next or
  Previous Design that has Ctrl holds the list until Ctrl is released;
  one with Alt (and no Ctrl), until Alt is released; one with neither
  switches at once. While the list is open, the key again moves on.

**A design from a newer MitCad.** A newer MitCad can save things into a
design that this MitCad does not know, for example a future note format.
MitCad opens such a design without them, and a warning names what it did
not read: "This design was written by a newer MitCad: future_notes, next_future_note
not read." MitCad cannot write these things back. So before **Save**
writes over the file, MitCad asks:

- **Save and Drop Them** saves over the file. The newer MitCad then no
  longer finds the things that this MitCad did not read.
- **Save As…** saves the design to a new file. The old file stays as it
  is, and the newer MitCad still finds everything in it.
- **Cancel** saves nothing. The file stays as it is.

A save to another file does not ask. `mitcad-cli` saves over such a file
without a question and writes a warning. An agent's `document_save`
(MCP) does not save over such a file: it is refused, and you save the
design in MitCad yourself.

**A design whose CAM cannot be read.** Sometimes this MitCad cannot read
the CAM of a design: another build or a newer MitCad wrote a value that
this one does not take, or the CAM data is damaged. MitCad then opens the
design without its CAM: the model, the drawings and everything else are
there, but no machines, setups or operations. A warning says what is
wrong with the CAM. Before **Save** writes over the file, MitCad asks as
above: **Save and Drop Them** writes the design without the CAM, **Save
As…** keeps the old file with its CAM as it is, and **Cancel** saves
nothing. **Save** while you edit a linked design in place asks the same,
without Save As. You can then set up the CAM again in this MitCad, or
open the old file in the MitCad that wrote it.

**A design with an occurrence number used twice.** In an older MitCad,
**Replace Component…** in all occurrences could leave two occurrences of
one component with the same number, for example **Plate:1** twice. MitCad
opens such a design and gives the later occurrence the next free number.
A warning says so. Save the design to keep the new number; it then opens
without the warning.

A design restored after a crash (see **Autosave** below) still knows what
its file has that this MitCad did not read, a newer MitCad's things or a
CAM it could not read: the warning shows again, and **Save** over the file
asks first in the same way.

**Autosave** writes the unsaved changes every 5 minutes to a recovery
folder in your user data. It never writes next to your design. The
settings are on the Files and Saving page of **Tools › Preferences**:

- Autosave on or off
- The interval, 1 to 60 minutes
- **Open Folder**, which opens the recovery folder

When you save, when you close the design and when MitCad ends normally,
MitCad removes the autosaved design. After a crash, MitCad offers the
autosaved designs at the next start. **Recover Unsaved Work** lists
the designs with the time that MitCad autosaved them. The dialog has
three buttons:

- **Restore** opens each selected design in its own document window, as
  the file it came from. All healthy designs are selected initially. Their
  changes are unsaved, and they have no undo history. An empty initial
  window is reused for the first design; an open design is kept.
- **Discard** deletes the selected designs.
- **Later** keeps the designs for the next start, or for **File ›
  Recover Designs**.

If you select **Discard**, MitCad deletes the selected autosaved
designs. You cannot get them back.

When the MitCad window stops responding for 5 seconds, MitCad writes each
modified design to the recovery folder, also when autosave is off. The
copy has your last finished change, not the values in an open command. If
you must end MitCad then, the next start offers the designs.

**When you sign out or shut down with unsaved changes.** When your
session ends (you sign out, shut down, or a remote desktop session
ends), MitCad does not ask whether to save. It immediately writes each
modified design to the recovery folder, also when autosave is off, and
then closes. MitCad never stops the sign-out. At the next start, MitCad
offers those designs in **Recover Unsaved Work**, as after a crash. On
Windows and on Linux, MitCad works this way. On macOS, the system asks
MitCad to quit as **Quit** does, so MitCad asks about unsaved changes as
usual. When you close a window or select **Quit** yourself, MitCad
always asks.

**Dialogs after a screen change.** When you add or remove a screen or
reconnect to a remote session, MitCad places the open dialogs again.
A dialog goes back to the middle of its window, inside the screen. A
dialog that you moved stays where it is while it is fully on a screen.
A window that is not on any screen moves to the nearest screen.

### Versions

A **project** is a folder whose designs keep their versions. Its
**storage** is **Local**, **Git** or **MitCad Cloud**. In a Local
project, the versions are on this computer. In a Git project, the
versions are also in a git repository that other people share (refer to
[Sharing a project](#sharing-a-project)). A MitCad Cloud project is kept
by the MitCad Cloud service (refer to [MitCad Cloud
projects](#mitcad-cloud-projects)). Older versions of MitCad called a Git
project a Cloud project.

Every **Save** (Ctrl+S) of a design in a project records a version.
MitCad names the version after what you did since the last save, for
example `Save bracket.mitcad: Add Fillet1, Change d3`. **File › Save
with Description…** (Ctrl+Alt+S) records a version with a description
that you type. A save without a change records no version. What is
hidden or shown is part of the design: the eyes, **View › Show**, the
folders' eyes and the hidden origins of a component. So a save after such
a change records a version, for example `Save bracket.mitcad: Hide
Sketches`, and the others in the project see the same. Only **Isolate** is
yours alone: it stays on this computer, and a save after it records no
version. Autosave never records a version.

**New Project.** **File › New Project…** makes a project. The Start
page's **Add Project** card asks for a new project's name and place;
its **More Options…** opens the New Project dialog. The dialog has these
fields:

- **Folder:** a full path. The default is Documents/Mitcad/Project1, or
  the first such folder that is free. If the folder is a project
  already, **Create** becomes **Open It**. Designs in the folder become
  the project's designs, in its first version. Other files stay in the
  folder, and MitCad does not version them. A folder inside another git
  repository gets a repository of its own, and a warning says so.
- If the folder already holds files or folders, a warning says that the
  folder and everything below it, its subfolders too, become the
  project. It also says how many designs go into the first version. To
  keep the folder as it is, use **Create in a New Subfolder** instead of
  Create. It makes the project in a new folder inside the chosen one,
  named in the **New subfolder** field (New Project by default).
- **Storage:** one choice of **Local**, **Git** with the Git Remote
  section (refer to [Sharing a project](#sharing-a-project)), or
  **MitCad Cloud**. MitCad Cloud is offered only while MitCad Cloud is on.
  With MitCad Cloud, the folder and the fields of this computer go away,
  and **Create** opens the card of a new MitCad Cloud project, which asks
  for its group, name, folder and license (refer to [MitCad Cloud
  projects](#mitcad-cloud-projects)).
- **Author:** the name and the email address that every version records.
  MitCad fills them in from git's settings, or else from Preferences ›
  Git. MitCad keeps them in the project's repository. The email
  address is part of every version.

**Create** makes the folder, its repository and the project's first
version. The project starts empty, or with the designs that its folder
had. MitCad shows the project in the **Projects panel**, ready for **New
Design** (refer to [The Projects panel](#the-projects-panel)). If you
cancel, the folder stays as it was.

**Open Project.** **Open Project** (File › Open…, the Projects place,
the Start page's Open Project…, the command search, or Open Project on
the Projects panel's menu of a project without versions) opens a folder. If
the folder is a project, MitCad shows it on the Start page with its
designs, at the folder you chose in it. It opens no design: click the
design that you want to open, and only that one opens. The design that is
open in the window stays as it is. An older project without versions gets
its versions at once. If the folder is a git repository, a folder of
designs or an empty folder, MitCad goes to New Project with the folder
filled in. A project inside another git repository opens without
versions, with its design.

To go back to the design that you worked on last, use **File › Open
Recent**: it opens the design, and its project with it.

**Open…** and **Open Recent** find the project of a design the same way.
Open Recent lists each design with its project, for example
`bracket.mitcad — Robot arm`.

**Open from Project.** **File › Open from Project…** (right after Open)
opens a design from your projects. You browse the projects as you browse
folders, in a window like a file dialog:

- On the left, the window lists your projects, Local and Git, with
  their icons, and their folders. On the
  right, it lists the folder's sub-folders first. Then it lists the
  folder's designs with their version, their edit lock, their last
  change and who made the change. A double-click (or Enter) goes into a
  folder or opens a design. Backspace goes up one folder. The path bar
  above (`Robot arm › parts › brackets`) takes you back to any folder
  on the way.
- **Search** finds designs by a part of their name as you type. It
  searches in all projects, or only in the project shown (**In**). The
  results show their project and folder. Enter opens the first design
  found.
- **Read-only** opens the design as **Open Read-Only…** does, without
  its edit lock. **Another File…** opens the system's file dialog
  instead.
- Only designs are listed. A project's own settings (`.mitcad/`) and
  other files are left out. The window starts where you left it last
  time.

**The project indicator.** The project indicator shows the current
project in the status bar, where the version was. On a Mac, it is beside
the design's name in the title bar row. It shows, for example, `Robot
arm · Local · v14`, `Robot arm · Git · ✓` or `Not in a project`. A
Git project also shows `↑2` for versions to send, `↓1` for newer
versions, or `Offline, ↑2 waiting`. A click on the indicator opens its
menu: **Sync Now**, **Check for Newer Versions**, **Version History**,
**Project Settings**, **Open in Browser** and **New Design**. For a
design in no project, the menu has **Save to Project…**. It is also in
the File menu, right after Save As.

**Save to Project.** **File › Save to Project…** saves the design in a
project, as Save As does. The window then shows the file in the project.
The file that the design came from stays where it was. A new, untitled
design is saved in the project the first time. A dialog lists your
projects, Local and Git, with their folders. Select a project and a
folder in it. Then type the design's name. If the folder already has
that name, the dialog shows it and waits for another name.

**New Folder** in the dialog makes a folder in the selected project or
folder. The new folder shows in the list with its name selected, as New
Folder in the Projects panel does. Type its name and press Enter. Esc
takes the new folder away. If the name is taken or cannot be a folder's
name, the dialog says so below the name and waits for another. The new
folder is then selected, and Save puts the design in it. The folder is
recorded as a version of its own, so it stays even if you cancel the
dialog. The same button is in every dialog that saves a design in a
project: Save As, Save Component as Design and Save Copy As.

**New Project…** in the dialog makes a project first. By default, the
new project is in the design's own folder, when that folder is no
project's and no repository's. Else the new project is in a new folder
named after the design. **Another Folder…** takes a project that the
list does not have. Every save of the design in a project records a
version. Version History and Project Settings offer Save to Project for
a design in no project. Save with Description is off for such a design,
because a version is kept only in a project.

Note: Older versions of MitCad had **File › Project › Move to a
Project…**. It moved the design out of its folder. A shortcut that you
gave it now starts Save to Project.

**Project Settings.** **File › Project › Project Settings…** has these
settings:

- The project's display name
- The project's folder
- The project's **Storage**: one choice of Local, Git and, while MitCad
  Cloud is on, MitCad Cloud
- On this computer: the author, if MitCad sends each version at once,
  and how often MitCad checks the remote. Preferences › Git gives the
  defaults.

If the screen is too low for all the settings, scroll them. **Close**
stays in view below them.

A change of the **Storage** changes where the versions are:

- **Local → Git** shows the Git Remote section and **Share** (refer to
  [Sharing a project](#sharing-a-project)). Nothing changes before Share.
- **Git → Local** asks first, then stops syncing. The versions stay here
  and in the repository.
- **Local or Git → MitCad Cloud** closes Project Settings and moves the
  project to MitCad Cloud, as **Move Project to MitCad Cloud…** does: the
  Start page's card asks for its group, name, folder, license and what to
  upload, and nothing changes before **Move** (refer to [MitCad Cloud
  projects](#mitcad-cloud-projects)).

The settings of a MitCad Cloud project show its folder, its Storage
(MitCad Cloud; it is not moved back from there, so Local and Git are off)
and where it is in MitCad Cloud. Its **Sharing** part has **Rights…**:
who has access to the project and why.

The **Display name** is the name that the Projects panel shows for the
project on this computer. It never renames the folder or the repository.
If you clear it, the default name comes back: a Git project's
repository address such as `github.com/acme/gripper`, or a Local
project's folder name.

**Save when the file changed outside MitCad.** If the file of a design in
a project changed outside MitCad since you opened it, Save asks first (for
a design outside a project, refer to
[Saving and recovery](#saving-and-recovery)). The change can come
from another program, another MitCad or git. Save offers **Save as New
Version**, **Save As** or **Compare**. Save as New Version records the
outside change as a version first. Thus both changes stay in the
history.

Sometimes MitCad cannot record the outside change: HEAD is detached, a
merge is in progress, or another program locked the repository's index.
Then Save stops with an error and leaves the file as it is. Save also
stops when MitCad cannot read the version status. Save As still keeps
your design in another file. If a design was renamed or moved in its
project outside MitCad, it keeps its view settings. Its next save
records the rename.

**Git.** A project is an ordinary git repository, so git tools work on
it. A design file that was moved out of its project folder has no
imported bodies. `mitcad-cli convert` makes a single-file design of it
again (refer to [Command line](command-line.md#command-line)). The internals are in
[architecture.md](../architecture.md).

**Version History.** **Version History** (File › Version History…,
Ctrl+Shift+H) lists the versions of the open design, newest first. Each
version shows when it was saved, who saved it, its description and what
it changed, for example `d3 20 mm -> 25 mm, 1 feature modified`. The
selected version shows its whole description, its id and a preview of
the view as it was saved on this computer. Below the list, MitCad
compares the selected version with the version before it, or with the
open design. The open design includes its unsaved changes. The
comparison lists parameters, timeline features, sketches, components and
bodies, and in one line what changed of what is hidden or shown. Under
**CNC** it lists the setups with the operations and the
toolpath patterns that changed, for example `Pocket 2: Feed 800 mm/min ->
1000 mm/min`, and the machines, tools and nests. Click a setup, an operation
or a pattern there to select it in the browser. New toolpaths and a posted
program are not changes. **Compare Geometry** also compares the volumes and the areas of
the bodies. The changes and the comparison are shown in the interface
language; names, values and the fields of a definition stay as they are.

You can also see the versions of a design that is not open. Right-click the
card of the design on the Start page, or its row in the Projects panel, and
choose **Version History…**. MitCad does not open the design for this, so
you do not wait for a large design. **Open** then loads only the version
that you select. The comparison with the open design is not available there,
and a setup or an operation under **CNC** is not a link. **Restore** opens
the design to make the version its latest. If the design is open in another
tab, that tab comes forward with its Version History.

Version History has these buttons:

- **Open** opens a version as a new, untitled design, for example
  "bracket v3". The file and its history stay as they are.
- **Restore** makes a version the latest again. It records the design of
  that version as a new version, for example `Restore v3 of
  bracket.mitcad (abc1234)`. The versions since then stay. MitCad never
  rewrites the history.
- **Save Copy As** writes a version to a file that you select. Its linked
  components stay linked to the same designs, also from another folder. In
  another project, MitCad asks about the linked designs, as for *Duplicate
  a design* below.
- **Mark as Release** marks the selected version as a release of the
  design, refer to *Releases* below.
- **Mark as Milestone** gives the selected version a name to find it by,
  refer to *Milestones* below.

**Releases.** A release is a saved version that you mark as the known
production state of a design, for example the version that a supplier
makes, while you go on working on the design. Select the version in
Version History and click **Mark as Release**. MitCad asks for the name
of the release and offers the next free name, `R1`, `R2` and so on. The
release becomes the **current release** of the design. The earlier
releases stay in the list. The **Release** column shows the release of
each version, and the current release is shown in bold and named above
the list. To see the exact design of a release, select its version and
click **Open**.

Marking a release does not change the design file, its versions or their
numbers. MitCad records the release in the project's history as a version
of its own, so the release stays when you save more versions, rename or
move the design in the project, or open the project again. Each design of
a project has its own releases. In a shared project, the others get the
releases with the next sync. To make an earlier release the current
release again, select its version and click **Mark as Release** again.
The release keeps its name.

A drawing shows the release in a title block field with the text
`{release}` (refer to *Edit Title Block*). The built-in templates do not
have this field: add it to your own template. The field shows the name of
the release only when the design is exactly the design of that release:
the saved design that you have not changed since, or a version that you
opened from Version History. Exported drawings show it too. Any change,
also a new revision of the drawing, makes the design a new design, and
the field is empty until you save a version and mark it as a release.
The release of a design stays its name when another release becomes the
current release. The drawing's own **Revision** field and its revision
table are separate from releases.

**Milestones.** A milestone is a saved version with a name, which marks a
point that you want to find again, for example `Before fillets`. Use it for
work in progress: a milestone is not a release, and it changes neither the
current release nor the `{release}` field of a drawing.

- To mark a version, select it in Version History and click **Mark as
  Milestone**. MitCad asks for the name and, if you want, a note. The latest
  version is the open design as you saved it. A version can be one
  milestone, and each milestone of a design has a name of its own.
- To mark the design while you save it, select **Mark as milestone** in
  **File › Save with Description…** and type the name. The description is
  also the note of the milestone. If nothing changed since the latest
  version, MitCad marks that version.
- The **Milestone** column shows the name, and the details of the selected
  version show the note. Select **Milestones only** above the list to see
  only the milestones. Open, Restore, Save Copy As and the comparison work on
  them as on every version.
- To rename or remove a milestone, right-click its version and choose
  **Rename Milestone…** or **Remove Milestone**. The version and the design
  file stay as they are.

A component linked from a milestone's version shows the name of the milestone
after its own name in the browser, for example `bracket:1 · Before fillets`.
The name stays while the linked file gets newer versions. Then the row also
shows that the file changed, and you decide when to update the link. In a
shared project, the others get the milestones with the next sync.

Before Restore records the new version, MitCad saves your unsaved
changes as a version, or drops them if you select that. MitCad also
records a change made to the file outside MitCad as a version first. If
MitCad cannot record one of these as a version, Restore stops with an
error that says why. Then Restore writes nothing over the file. Unsaved
changes that Restore already saved stay in the file, without a version
yet.

### The Projects panel

The **Projects panel** (View › Panels › Projects) lists your open
projects, their folders and their designs. It is on the left above the
Browser. It is hidden until you show it
(File › Open from Project opens a project's design without it).

To hide the panel, choose View › Panels › Projects again, or click the
close button (×):

- **Floating:** the × at the right of the card's title. The arrow at the
  left of the title only folds the card. Its title stays in sight.
- **Docked:** the × in the panel's title bar.

The Browser and the other panels stay. View › Panels › Projects shows the
panel again. MitCad
remembers whether you show or hide it with this command, its
close button or the menu of the panels; the window hiding it for a while
(the Start page, a drawing, the Render workspace) does not count. On
Windows and Linux both layouts share that choice (the top bar's); a choice
from before the Docked layout had the top bar is not read.

```
github.com/acme/gripper     (cloud) ↑2
  finger                     v4 (lock)
Robot arm
  parts
    bracket                  v3*
  base                       v12
```

`(cloud)` and `(lock)` stand for small icons.

**Which projects.** The panel lists only the projects that are open: a
project is open while one of its designs is open in a window or a tab of
MitCad. An empty project counts while it is open in a window. The
projects are in the order that you opened them. When you close the last
open design of a project, the project leaves the panel. A design outside
projects adds nothing. Each window's panel lists the same projects. With
no project open, the panel says so. To open a project, open one of its
designs, use **File › Open…** (the Projects place), or open it from the
Start page. **Add Existing Project Folder…** (in the panel's Projects
menu) opens a project from another place. The Start page and Open
Project still list all the projects that you made, opened or cloned on
this computer, and the projects in the projects folder (Documents/Mitcad).
**Remove from List** is on the Start page, in the menu of a project. It
takes the project off this list; its folder and designs stay on this
computer.

**Rename a project.** On the Start page, right-click a project on this
computer or a Git project and choose **Rename…**. Type the name in place
and press Enter. This changes the **Display name** in Project Settings:
the Start page and the Projects panel show the new name, and the folder
keeps its name. If you clear the name, the default name comes back. A
MitCad Cloud project is renamed in its group under MitCad Cloud. While you
are signed out, the project is listed with those on this computer, and its
**Rename…** is off. Its **Move Project to MitCad Cloud…** is off too, as the
project is in MitCad Cloud already.

**Remove Project.** **Remove Project…** makes a project's folder an
ordinary folder again. It is on the project's context menu, in the
panel's Projects menu and in Project Settings. Your designs and other
files stay in the folder, but the project's version history goes. First
a question tells you what happens:

- The folder and its designs stay.
- If MitCad made the project's git repository, the repository and its
  versions are deleted. Older versions and deleted designs cannot be
  brought back.
- If the folder was a git repository before the project, it keeps its
  history. A new version takes the project's files out.
- For a Git project, only this computer's copy stops being a project.
  The repository on the server does not change.
- A design that keeps data in the project is saved as a single file
  first, so it opens without the project.
- Open designs of the project close. MitCad asks you to save changes
  first.

MitCad removes only its own files: the `.mitcad` folder, its lines in
`.gitattributes` and `.gitignore` (the files too when nothing else is in
them), and the `.git` folder when MitCad made it. After that, you can
make a project in a subfolder, or in the same folder again.

**Rows.** Each project is a row of its own. Only its folders, designs and
other files are below it, sorted by name. A project shows the display name that you
gave it in Project Settings. Without a display name, a Git project
shows its repository's address, for example `github.com/acme/gripper`,
`gitlab.com/group/sub/part` or a shared folder's path. A Local project
shows its folder's name. The icon and the tooltip tell Local from Git.
The names get the width. The state beside them is in short marks, and
the tooltip says it in full. A Git project shows its sync state as a
cloud icon. The icon has a check when the project is in sync. It is
crossed out when the remote cannot be reached. `↑2` shows versions to
send, and `↓1` shows newer versions.

A design shows its latest version (`v3`). It shows a `*` when it differs
from that version (`v3*`). It shows `new` before its first version. It
shows a lock icon when someone edits it, you elsewhere included. It
shows a pencil when you edit it here. The open design is in bold. A name
too long for the panel is shortened in the middle (`mounting-br…rev-b`).
Its start and its end stay. Its tooltip has the whole name and the
path. Drag the panel's right edge to make the panel wider. MitCad
remembers the width in both layouts. The panel reads the projects again
after a save, after a sync and when MitCad gets the focus back. Thus
changes made with other programs show then.

**Previews.** To see a picture of each design in its row, turn on **Show
Previews** in the panel's Projects menu. The picture is the 3D view as it
was when you last saved the design on this computer, the same as on the
Start page. A design that you have not saved here yet, for example a
teammate's, keeps its icon. Its picture shows after you save it. The rows
of designs are higher with previews, so the option suits a large panel,
for example one that you moved to another screen in the Docked layout.
MitCad remembers the option. Turn off Show Previews to get the short rows
back.

**Folders and Collapse All.** Folders are open until you close them. A
folder that you close or open with its arrow stays so: also after the
panel reads the projects again, after you rename or move the folder in
MitCad, and after you restart MitCad. **Collapse
All** returns a deep tree to a short one:

- On a project's row, Collapse All opens the project and closes every
  folder in it. Its top-level folders and the designs and files at its
  top stay in sight. When you open a folder again, the folders in it are
  still closed.
- On a folder's row, Collapse All closes that folder and every folder in
  it, also folders that are hidden under a closed folder. The folders
  above it and next to it stay as they are.

Collapse All changes only what the panel shows. Your designs, files and
versions do not change. Other projects keep their open and closed
folders. MitCad keeps the closed folders on this computer only.

**Open.** Open a design with a double-click or with Enter. If the open
design has unsaved changes, MitCad asks about them as with Open.

To open several designs at once, select them with Ctrl+click or
Shift+click (Cmd+click on macOS). Then press Enter, or right-click one of
them and choose **Open**. Each design opens in a window or tab of its own,
and a design that is open already comes forward. The design that you
right-clicked, or that you clicked last before Enter, is in front at the
end. If **Open in the current window** is on in Preferences, that design
replaces the open design, and the others open in windows or tabs of their
own. If you cancel the question about unsaved changes, no design opens. A
double-click opens only the design that you double-click.

**New Design.** **New Design** adds a design to the selected folder of
the current project. It is in the toolbar, in the context menu, in
**File › New Design…** (Ctrl+N) and in the project indicator's menu.
With no current project, File › New Design opens an untitled design
instead. To add a design:

1. Select **New Design**.
2. Type the name of the design in the panel.
3. Press Enter.

MitCad records the design as a version (`Add parts/bracket.mitcad`) and
opens it. **New Folder** adds a folder the same way (`Add folder
parts`).

The panel proposes a free name, such as `Design4`, and selects it, so
that what you type replaces it. The proposed name is not used in the
folder, also not by a file that the panel does not list yet. If the
Projects panel is hidden or its card is collapsed, New Design shows it
while you type the name. After Enter or Esc, the panel is hidden or
collapsed again. If you hide the panel or collapse its card while the
name editor is open, MitCad does not take the name. When you start New
Design from the Start page while a project is open, MitCad first leaves
the Start page for the design view, so that the name editor in the
Projects panel is in sight. If you cancel the preset question, the Start
page stays.

If a name is not possible, for example because a design or a folder of
that name is there already, the name editor stays open. A message below
the row says why. Type another name and press Enter, or press Esc to
stop. Rename works the same way.

**Rename and move.** **Rename** (F2, or the context menu of a design or
a folder) renames a design or a folder in its project. A **drag** onto
another folder or onto the project moves a design or a folder in its
project. Each rename or move is one version, for example `Move
parts/a.mitcad to old/a.mitcad`. A design that is open follows its new
name. A folder stays in its project. While MitCad renames or moves, the
pointer shows that it is busy. A click that you make meanwhile counts
afterwards, on the renamed design.

**Move a design to another project.** Choose **Move to Project…** in the
context menu of a design in the Projects panel, or of a design's card on
the Start page. Select the project and the folder, and click **Move**. You
can also drag the design in the panel onto another project or onto one of
its folders. MitCad asks before it moves the design:

- The design leaves its project as a new version, and the history of that
  project keeps it. In the other project the design starts a version
  history of its own.
- If other designs in the project use the design, the question names them.
  After the move their components keep the bodies saved with them and do
  not update.
- If the design links designs that stay behind, MitCad asks what to do with
  them, as **Duplicate Design…** does (below).
- If the design is open, it closes. MitCad asks about unsaved changes first.
- If another person has the design locked, or a design of that name is in
  the folder already, MitCad tells you so and moves nothing.

**Duplicate a design.** **Duplicate Design…** (the context menu of a
design) makes a separate copy of the design. Select the project and the
folder for the copy, type its name and click **Duplicate**. MitCad proposes
the folder of the design and a free name, for example `bracket 2`. The copy
does not open; the panel selects it.

- The copy is made from the saved file. Changes that you did not save are
  not in it.
- The copy and the original are independent. If you change one, the other
  stays as it is. The copy starts its own version history.
- In the same project, linked components stay linked to the same designs.
- In another project, MitCad does not follow links to designs outside that
  project. Before it writes the copy, MitCad asks what to do with them:
  - **Copy into the Project and Link** copies the linked designs, and the
    designs that they link, into the `parts` folder of that project. The
    copy links these copies. The original designs do not change. If you
    copy the design into a folder without a project, the button is **Copy
    into the Parts Folder and Link**, and the `parts` folder is beside the
    copy.
  - **Keep Saved Bodies** copies only the design. The linked components keep
    the bodies that they had and do not update. A warning tells you so.
  - **Cancel** writes nothing.

**Drag a design into the open design.** Drag a design out of the panel
and drop it on the 3D view to insert it as a component of the active
component. While the pointer is over the view, it shows that a drop
inserts. MitCad asks as **Insert Component** does: **Linked** (Enter: the
whole design, or **Choose parts…**) or **Copy**. The component goes to
the point of the face under the pointer, with its Z axis along the
face's normal. Over empty space it goes to the origin. The insert is one
undo step. If a command is open, the design comes in when you finish or
cancel the command; the message band tells you so. You cannot insert the
open design into itself, or a design that links the open design: the
message band tells you why. The inserted component's row comes into the
Browser folded.

To insert several designs at once, select them with Ctrl+click or
Shift+click (Cmd+click on macOS) and drag any one of them onto the view.
While you drag over the view, a hint says how many designs the drop
inserts, for example "Drop to insert 3 designs". After the drop only the
design you dragged stays selected, so the next drag takes that one alone.
MitCad inserts them as **Insert from a Project** does with several
designs: it asks **Linked** or **Copy** once, the design you dragged goes
to the drop point, and the others go beside it. One progress window
shows the insert, and the whole insert is one undo step. If one of them
is the open design or links it, MitCad skips it and the message band
says why. Only designs can be selected together; folders and other files
are selected one at a time. Rename, Delete, New Design and a drag onto a
folder work on the row you clicked last.

**Delete.** **Delete** (Del) asks first. Then it removes a design or a
folder as a new version. The project's history keeps the design or the
folder. A design that is open closes. If no version holds some of its
changes, MitCad loses those changes, and the question says so.

**Other files.** A project can also keep other files that belong to the
work, for example a photo, a PDF datasheet, a spreadsheet or a zip
archive. MitCad keeps versions of them and syncs them as it does with
designs. MitCad does not read them. The panel shows them in their folder
after the designs, with the system's icon for their type. The tooltip
shows the size. A file shows `new` before its first version and `*` when
it differs from its latest version. The panel does not show hidden files
(names that start with a dot) and files that the project's `.gitignore`
leaves out.

- **Open** (a double-click, Enter or the context menu) opens the file
  with the app that your system uses for that type of file. If no app
  can open it, or if the file is no longer there, MitCad tells you.
- **Add Files…** (the context menu of a project or a folder, or the
  panel's Projects menu) copies the files that you select into that
  folder. You can also drag files from your file manager onto a project
  or a folder. Each add is one version, for example `Add datasheet.pdf`.
  If a file of that name is there already, MitCad tells you and replaces
  nothing.
- **Record Changes** records the changes that another app made to a file
  as one version. On a folder or a project, it records all the changed
  files in it. MitCad shows this command only when a file has changes.
  Save does not record these files, because MitCad does not change them.
- **Rename**, **Delete** and a drag work on these files as on designs.
  Each is one version.

Hosting services such as GitHub refuse files that are larger than
100 MiB, and the history keeps all copies of a file. For such a file,
MitCad asks before it records it.

**Project Settings.** **Project Settings…** (the settings button of the
toolbar) opens the settings of the selected project. For a selected
folder or design, it opens the settings of their project. A double-click
on a Git project also opens its settings. The settings of another
project open without that project. A MitCad Cloud project's settings have
its Rights….

**Other commands.** **Version History…**, **Show in Folder** and **Sync
Now** work on the selected design or project. **Version History…** does not
open the design (refer to [Versions](#versions)). For **Sync Now** of another
project, that project opens first. **Publish Design to MitCad Cloud…** in a design's menu
publishes a copy of that design as a MitCad Cloud project of its own. **New Project…** and **Open from Git…** are in
the panel too.

**Save.** **Save** of a new, untitled design in a project starts in the
folder that is selected in the panel.

You cannot move or delete a design that someone else locked. MitCad
refuses a name that is taken, and you can then type another one. MitCad
sends each change as it sends a saved version.

### Sharing a project

A **Git** project shares its versions through a git repository. The
repository is on a git service (GitHub, GitLab, Forgejo or Gitea, or any
server) or in a shared folder. This needs the git program (Git for
Windows on Windows). Older versions of MitCad called it a Cloud project;
the word *cloud* is MitCad Cloud's now (refer to [MitCad Cloud
projects](#mitcad-cloud-projects)).

You get a Git project in three ways:

- **New Project** with Storage **Git**
- **Project Settings** of a Local project, with Storage **Git** and
  **Share**. Share sends the whole history. The dialog lists the authors
  whose names and email addresses the versions carry.
- **Open from Git…**, which opens a Git project that exists

**The Git Remote section.** Paste the repository's address into **Repository
address**. MitCad accepts these forms:

- The address that your server's clone button shows:
  `https://git.example.org/team/robot-arm.git`,
  `git@git.example.org:team/robot-arm.git` or
  `ssh://git@git.example.org/team/robot-arm.git`
- The address of the repository's page in the browser:
  `https://git.example.org/team/robot-arm`, also with `/src/…` or
  `/tree/…` after it
- The `git clone …` line
- A folder

Any server works. MitCad reads an address on a host that it does not
know as `owner/repository` on a Forgejo / Gitea style server. MitCad
uses an address with a port, another SSH user or a deeper path as it is
(**Other address**). MitCad refuses a malformed address at once with
"This is not a valid repository address". It does not give the address
to git.

**Details** shows how MitCad read the address and lets you change it:

- The **Service**: GitHub, GitLab, Forgejo / Gitea with its server,
  Shared folder, or Other address
- The **Owner**: you or an organization. On GitLab, also a group with
  its subgroups, `group/sub`.
- The **Repository**: named after the project's folder until you type
  one
- **HTTPS** or **SSH**

The address follows what you change in Details. MitCad reads an address
pasted into the Server, Owner or Repository field like an address pasted
into Repository address. `https://gitlab.com/group/sub/robot-arm.git`
gives the owner `group/sub`. GitHub and Forgejo / Gitea have one owner
level. An address with a part that starts with `~` stays an Other
address. **Create Repository in Browser…** (under Details) opens the
service's page for a new repository. On GitHub, the form is filled in,
also for an organization. On GitLab and Forgejo, select the owner on the
page. MitCad makes an empty shared folder a repository.

**The check of the address.** MitCad checks the address as you type. It
checks the address again when the dialog gets the focus back, for
example after you made the repository in the browser. The result is one
of these:

- Empty and ready
- Files but no project, for example a README. The project goes beside
  the files, and its history after theirs.
- A MitCad project. **Open It Instead** opens it.
- Not found
- A problem of the sign-in or of the network

When MitCad cannot reach the server, **Create as Local for Now** makes a
Local project. You can share it later in Project Settings. For a folder
with files, it makes the project in the new subfolder, unless you
clicked Create for the whole folder before.

**Open from Git.** **Open from Git** clones a project into a new or
empty folder. The default folder is Documents/Mitcad/<repository>. The
dialog shows a summary of what the repository holds, for example
`Project "robot-arm": 14 versions, latest 2026-10-07 by Your Name`. An
empty repository gets a new, empty project (**Create Project Here**). A
repository with files but no project gets a project beside the files
(**Make It a Project**). A folder that holds a clone of the repository
opens as it is (**Open It**). The project shows in the Projects panel
with its repository's address. It opens the design that you opened last,
or else the newest design.

**The sign-in.** The sign-in is git's. MitCad never asks for, keeps or
passes a password or a token. It refuses an address that has one in it.
Over SSH, git uses your SSH key and its agent. If the server refuses the
key, **Copy Public Key** puts your key on the clipboard for the
service's **SSH Keys Page**. The key goes to your own user account, also
for an organization's repository. Over HTTPS, git uses a credential
helper. Git Credential Manager comes with Git for Windows.

**A project folder from someone else.** A project that you get as a zip
or from a shared drive brings its own git settings (`.git/config`). Some
settings start programs when git connects, for example `core.sshCommand`,
`credential.helper` or `remote.origin.uploadpack`. MitCad does not trust
these settings of a project. If the project's own settings contain such
a setting, MitCad runs no git in the project: it does not fetch, send,
sync or take edit locks there. The project indicator shows `Not synced:
untrusted git settings`, and its tooltip names the settings. Your
versions on this computer are not affected. If you made the setting
yourself, remove it from the project (`git config --local --unset
<setting>`) and keep it in your own git settings (`git config --global`),
which MitCad uses. MitCad also runs no git hooks, and it checks the
repository address that a project's settings give as it checks an
address that you type. When the project's remote is a folder (for
example a repository beside the project on the shared drive), MitCad
runs none of that repository's hooks when it sends to it, and it does
not use the remote if that repository's own settings start programs. Projects that MitCad makes or opens from a
remote do not have such settings.

If this computer does not know the identity of the server yet, MitCad
shows **Trust This Server…**. It shows the fingerprints of the server's
keys. MitCad checks them against the keys that GitHub, GitLab and
Codeberg publish. For another server, compare them with the fingerprints
that its administrator gives. If you trust the server, MitCad adds the
keys to your `~/.ssh/known_hosts`.

**In a Git project.** These rules apply in a Git project:

- MitCad sends every version that Save records at once. Project Settings
  can set that to off, with Preferences › Git as the default. Offline,
  versions wait, and the indicator shows them (`Offline, ↑2 waiting`).
  MitCad sends them when it can reach the repository again.
- MitCad never waits for the server while you work. Save, Save to
  Project, New Folder and New Design record the version on this computer
  at once. Sending it, checking for newer versions and the edit locks go
  on in the background, one after another for each project, while you
  save other designs, open them and edit. The indicator's tooltip and the
  project's row in the Projects panel say what happens in words:
  `Sending to the project's server…`, `Up to date, last sync 14:02`, or
  `Offline: changes are kept and sent later`. A failure also shows in the
  status bar with the reason. MitCad tries again later and never loses a
  version that it recorded.
- When you open another design, MitCad sends the versions of the design
  that you leave and releases its edit lock in the background. If those
  versions need your choice (a sync conflict) or the server cannot be
  reached, MitCad keeps that edit lock and says so in the status bar.
  When MitCad already knows that the sync needs your choice, or may need
  it because the server has newer versions beside the versions to send,
  it waits for that sync and asks first, as when you close a design.
  **Resolve Sync** then keeps the design open.
- When you close MitCad while versions are on their way, MitCad waits up
  to 10 seconds and says so (**Close Now** stops the wait). What it did
  not send then goes the next time the project opens.
- MitCad checks the repository for newer versions when a design opens,
  every 10 minutes and at the first change after the design opened.
  Project Settings sets how often, or never. The indicator shows newer
  versions (`↓1`). A newer version of the open design shows a notice
  under the toolbar with **Sync Now**.
- **Get newer versions automatically** (on by default; Project Settings,
  with Preferences › Git as the default) makes your projects follow
  the repository by themselves. You do not see a dialog:
  - The projects on the Start page that are not open are checked when
    the Start page shows, and then as often as each project checks. One
    after another, in the background. When nothing on this computer is
    in the way, MitCad takes their newer versions and sends the versions
    that wait. Their marks (`↓1`, `↑2`) then go away.
  - MitCad leaves a project as it is when its files have changes that no
    version records, when you and someone else both have new versions,
    or when the server refuses the sign-in. The project keeps its marks,
    and their tooltip says why. **Sync** then asks what it needs.
  - The open project takes newer versions after a check only when none
    of its open designs has unsaved changes and none of the files that
    the newer versions change is open. Otherwise the notice with **Sync
    Now** shows, as before.
  - With the setting off, only **Sync** takes newer versions. The marks
    still show them.
- **Sync** (File › Project › Sync, Ctrl+Alt+Y) saves the open design,
  takes the newer versions of the remote and sends your versions after
  them. Thus the history stays one line. If the file of the design
  changed, MitCad opens the design again.
- When you and someone else both changed a design, **Resolve Sync
  Conflicts** asks what to keep: **Keep mine**, **Take theirs** or
  **Save mine as a copy**. Save mine as a copy is the default: the file
  becomes theirs, and MitCad keeps yours next to it as `bracket
  (conflict copy Your Name 2026-10-05 14.03).mitcad`. **Compare** lists
  what differs. MitCad never merges designs, and nothing is lost. The
  versions that are left out stay in a backup of the history. When one of
  you changed only what is hidden or shown, MitCad does not ask: it takes
  the design of the other.
- **Project Settings** shows the address with **Change…** and **Open in
  Browser**. Change… accepts a new address of the same repository, when
  the repository moved. It refuses another repository. Project Settings
  shows the state with **Sync Now**. **Local** stops the sync: MitCad
  removes the remote, and the versions stay here and in the repository.
  Under **For everyone in this project** are the settings that the
  project's members share. MitCad records them as a version and sends
  them. The MitCad of the other members obeys them after its next sync.
- MitCad does not share designs that are linked from outside the
  project.
- A repository with **several remotes** (configured with git) syncs with
  the remote that its branch follows. Without one, it syncs with
  `origin`, or else with the only remote. When none of these applies,
  the indicator says `No remote chosen`. Then MitCad sends and fetches
  nothing, and Project Settings asks which remote to follow (**Remote**
  and **Follow**). `mitcad-cli remote follow` does the same.

### Live updates

**Live updates** make what other people do arrive at once instead of at
the next check: a version that someone sends, and who has a design open.
They go through an MQTT broker that the project names. Set the broker in
Project Settings › Live updates › Broker, with a topic prefix, `mitcad`
by default. Under Live updates here, **Another broker** or **Off**
changes the setting for this computer only. The versions stay in the git
repository. The broker only says that something changed.

**Trust.** The first time a project wants to connect to a broker, MitCad
asks: "Robot arm uses live updates through broker.example.com. Your name
and the designs you open are sent there." Select **Connect** or **Not
Now**. Anyone who can send versions to the project can change its
broker. Thus nothing connects before you answer. MitCad keeps the answer
for that address. Another address asks again. For a plain-text broker
(`mqtt://`), the question says so: anyone on the network can read its
messages.

**The sign-in.** If a broker wants a user name and a password, a notice
shows under the toolbar: "Live updates need you to sign in to
broker.example.com", with **Sign In** and **Not Now**. The design opens
meanwhile. MitCad keeps the user name and the password in the system's
keychain: Windows Credential Manager, the macOS Keychain, or the Secret
Service or KWallet on Linux. It never keeps them in the project or in
MitCad's settings. They go only to that broker's host and port, and only
over an encrypted connection (`mqtts://`). MitCad refuses a password for
`mqtt://`. Without a keychain, MitCad keeps them until it closes.

**The indicator.** The indicator says `· Live` while the connection is
up. It says `· Live offline (polling)` while the connection is down.
Then MitCad checks the repository on its own again. While live, a
version that someone sends shows at once: `↓1`, and the notice of a
newer version of the open design. While live, MitCad does not check the
repository on the timer.

**Test.** **Test** in Project Settings connects to the broker,
subscribes, publishes one message under the prefix and waits for it. It
lists the steps.

**Preferences › Git.** **Tools › Preferences › Git** has these
settings:

- The git program that sends and gets the versions of Git projects.
  MitCad finds it on `PATH`, on Windows also where Git for Windows
  installs itself, or you select it. The line under it names the git
  found, its version and git-lfs's. It says *Looking…* until git
  answers, and says so if git does not answer within a few seconds. The
  sign-in is git's own. Local projects need no git program.
- The default author, used when git has none
- The defaults of projects: if MitCad sends each version at once, if it
  gets newer versions automatically, and how often it checks for newer
  versions
- If live updates are permitted. When off, no project connects to a
  broker.
- The broker that New Project offers
- **Known brokers**: the brokers for which you answered the trust
  question, with the user that you signed in as. **Sign Out** removes a
  broker's user name and password from the keychain. **Forget** also
  removes the answer, so that the next connection asks again.

### Edit locks

In a Git project, a design has one editor at a time. When you open a
design, MitCad takes its **edit lock** on the remote. The lock is a
reference of the repository's own, outside its branches. Anyone else who
opens the design gets it **read-only** and can ask for the lock. Other
git tools do not see the locks. A remote that does not accept such
references has no locks, and Project Settings says so.

Locks are on by default. Project Settings sets them to off for everyone.
Project Settings also sets the idle time (1 to 120 minutes, 10 by
default) and how often MitCad reads the remote (5 s to 10 min, 10 s by
default). While live updates are connected, MitCad reads the remote
every 2 minutes, because live updates tell of every change at once.

**When you open a design.** While MitCad asks the remote for the lock,
the indicator says `Checking the lock…`, and you can already edit: a
slow server does not hold the window up. If the lock is free, the design
opens with the lock, and the indicator says `Editing`. If the remote has a newer
version of the design, MitCad takes that version first, as Sync does. If
someone else edits the design, it opens read-only with "part.mitcad is
being edited by Alex (since 13:40, last active 2 min ago)". Select
**Continue Read-Only** or **Request Edit Access…**. If you opened the
design elsewhere yourself, on another computer or in another window,
select **Take Over** or **Open Read-Only**. With Take Over, the other
window becomes read-only and keeps its changes.

MitCad takes a lock as free when its holder is gone, and tells you whose
it was. The holder is gone in these cases:

- Its MitCad ended and did not release the lock
- It did not answer
- With live updates, its connection was lost and you said so

When MitCad cannot reach the remote, the design opens with `Edit lock
not confirmed (offline)`, and you can edit it. MitCad takes the lock
when the remote answers. If someone else holds the lock by then, the
window becomes read-only. **File › Open Read-Only…** opens a design
without a lock. An older version opened from Version History takes no
lock either.

**Read-only windows.** A read-only window shows and inspects the design
but does not change it. It permits selection, measurement, sections,
Isolate, export, 3D printing, rendering, Version History and its
comparisons. It refuses commands, timeline edits, sketches and
parameters. The banner under the toolbar says why, with **Request Edit
Access…**, which sends a message of up to 200 characters. The banner
shows the holder's answer. With live updates, it also shows who else has
the design open.

When the holder sends a version, the read-only window shows it without a
change to your copy of the file: "Updated to Alex's version saved at
14:05." Your copy follows when you get the lock. **Save As** keeps a
copy. The copy opens with a lock of its own.

**While you hold a lock.** A command, an edit, a selection or a change
of the view keeps the lock active. After the idle time without any of
these, MitCad does one of these:

- With no unsaved changes, MitCad sends the versions of the design and
  releases the lock.
- With unsaved changes and autosave on (Preferences › Files and Saving), MitCad
  saves them as a version first ("Saved automatically before releasing
  the edit lock").
- With autosave off, the lock stays, marked idle. A request gets it at
  once, and your changes stay in your window.

The banner then says "Your edit lock was released after 10 minutes
without activity", and **Edit** takes the lock again. The indicator's
menu has **Release Edit Lock** and **Edit Lock Details…**. Edit Lock
Details shows the holder, since when, the requests, who else has the
design open, and the connection of the live updates.

**Requests.** When someone asks for your lock, your MitCad answers with
a receipt by itself. Then it asks you:

- **Release**: MitCad saves unsaved changes first. Or **Release Without
  Saving** keeps them in your read-only window. MitCad sends the
  versions, and the lock goes straight to the one who asked.
- **Keep 15 More Minutes**: MitCad asks you again after 15 minutes.
- **Decline…** with a message

Without an answer in the idle time, MitCad releases the lock as at the
idle time. Your MitCad does not answer at all when it ended or when the
computer is off. Then the one who asked takes the lock after two of its
polls. The other way round, the MitCad that asks renews its request
while it waits. If that MitCad ended, or if its window closed without a
withdrawal of the request, it no longer renews the request. After the
idle time and two polls, MitCad asks nobody about the request any more,
and the next MitCad that sees it removes it. A declined request goes the
same way unless you ask again.

**When you lose a lock.** If someone took your lock over, or took it
because your MitCad did not answer, the window becomes read-only and
says who took it. Unsaved changes stay. **Save as Copy…** or **Save as
New Version** keeps them. Sync then asks which version of the file to
keep.

**When you close a design.** When you close a design or quit, MitCad
sends the versions not sent yet and releases its lock and its requests.
When that sync needs your choice, select **Resolve Sync**, **Release
Without Sending** or **Keep Lock**. Offline, the lock stays until it is
stale. After a crash, the lock stays too. When you open the design
again, or restore its autosaved work, MitCad checks the lock as it does
when it opens a design.

**Sync.** Sync asks before it sends a version of a file whose lock
someone else holds: **Send Anyway** or **Cancel**.

**Locks set to off.** If you set edit locks to off, MitCad releases your
locks. The locks of other people stay. `mitcad-cli lock status` lists
them, and `mitcad-cli lock release --force` removes them.

**Designs outside projects.** While you edit a design that is not in a
project, MitCad keeps a small hidden file beside it, for example
`.part.mitcad.mitcad-lock` for `part.mitcad`. It says who edits the design,
on which computer, since when and when they were last active. MitCad
removes it when you close the design. Another MitCad that opens the design
finds the file and opens the design read-only. It says, for example,
"part.mitcad is being edited by Sam on OFFICE-PC (since 13:40, last active
2 min ago)":

- **Continue Read-Only** (or **Open Read-Only**, if you have the design
  open elsewhere yourself) leaves the design read-only.
- **Take Over** makes the design editable here. The other window becomes
  read-only, says who took the lock over, and keeps its unsaved changes:
  **Save as Copy…** in its banner saves them in another file.

The banner of the read-only window has **Take Over** too. When the other
one closes the design, the banner says that nobody is editing it now, and
**Edit** takes the lock. If the other one saved the design meanwhile, Take
Over and Edit first read it again, so that you continue from their version.
If MitCad ended on this computer without removing
the file, the lock is free. If it ended on another computer, MitCad cannot
tell: look at when the other one was last active, then take the lock over.

A synced folder (a cloud drive) passes the hidden file on only after it
syncs. If two computers open the design at nearly the same time, both can
edit it. Then the question before Save is what protects the design (refer
to [Saving and recovery](#saving-and-recovery)). MitCad asks it with and
without locks.

If you do not want the hidden file, for example in a folder that git
tracks, turn off **Lock designs outside projects while editing** in
**Preferences › Files and Saving** (on macOS, **Settings › Files and
Saving**). MitCad then neither writes such files nor looks for them. If MitCad cannot write the
file, for example in a folder that you may only read, it says that the
design is not locked, and you can edit it all the same. If a Take Over
cannot be written, the design stays read-only.

A linked design that another MitCad edits cannot be edited in place. Edit in
Place itself does not lock a linked design that is not open in a tab of its
own: open it in a tab first if others may edit it at the same time.

**The command line respects the hidden file.** `mitcad-cli` does not write
over a design that is open in a running MitCad: `run --save`, `convert`,
`version show --save`, `version restore`, the imports' `--save`, a script's
`save_as_single_body` and the MCP server's `document_save` read the hidden
file right before they replace the design. When that MitCad still runs, or
runs on another computer, nothing is written and `mitcad-cli` ends with the
exit status 6. The message names the design and a free file beside it, for
example `part-copy.mitcad`, to save to instead. A link to the design counts
as the design. `--force` writes over it all the same, with a warning; the
MitCad that has the design open then asks before it saves over that change.
A hidden file that cannot be read refuses the write even with `--force`. A
hidden file whose MitCad has ended is no obstacle. `mitcad-cli` never
changes or removes the hidden file. In a project with edit locks on its
remote, `mitcad-cli` writes a design only when nobody else holds its lock,
`--force` or not (take it with `mitcad-cli lock take`). The lock counts as
yours when `lock take` took it for the same author: `version restore
--author` writes as that author, the other commands as git's configured
author. A refused write leaves nothing new in the project.

### MitCad Cloud projects

**MitCad Cloud is offered in every MitCad.** A fresh MitCad shows the
MitCad Cloud card on the start page, the account indicator, the MitCad
Cloud commands and pages in Preferences, and the offer in Send Feedback;
it still contacts MitCad Cloud only after you turn it on (below). On a
computer where MitCad Cloud should not be offered at all, set
`cloud/available` to `false` in MitCad's settings file: MitCad then shows
none of what this section describes and never contacts MitCad Cloud.

MitCad uses https://cloud.mitcad.org unless it is started with
`--cloud-service <address>` (for a test build, for example
`--cloud-service https://cloud-staging.mitcad.org`). Then About and the
MitCad Cloud dialogs show the address in use. Sign-ins are kept per
address.

**MitCad Cloud is off until you turn it on.** While it is off, MitCad
never contacts MitCad Cloud: no sign-in, no upload, no report goes there,
and its commands are not in the menus. You turn it on in one step, from
the start page's MitCad Cloud card, from Help › Send Feedback, from Tools
› Preferences › MitCad Cloud or from **File › Turn on MitCad Cloud…**:
MitCad opens your browser to sign in (or, in Send Feedback, registers
this computer when you choose **Send Without an Account**). Connecting
accepts MitCad Cloud's Terms of Service; see its Privacy Notice (both are
linked in Preferences, which also shows when you accepted them). If you
cancel the sign-in, MitCad Cloud stays off. After that MitCad remembers
the connection and resumes it at each start.

Turning it off (Preferences › MitCad Cloud, or **Sign Out of MitCad
Cloud**) signs this computer out and stops every upload. Your cloud
projects stay on the service; their working copies stay on this
computer and open as local folders, with "Off" in the project indicator,
until you turn MitCad Cloud on again. If you are signed out from
elsewhere (for example the computer removed from your account on the
web), MitCad Cloud turns off and the status bar says so.

A **MitCad Cloud** project is kept by the MitCad Cloud service instead of
a git repository: your organization's or your own space online, with
rights per file. You need no git program.

- **File › Turn on MitCad Cloud…** (once it is on, **File › MitCad Cloud ›
  Sign In to MitCad Cloud…**) opens your browser to sign in; come back to
  MitCad after. MitCad keeps the sign-in in your
  system's keychain, so you sign in once per computer. If no browser
  opens, copy the address the dialog shows into one.
- **Open from MitCad Cloud…** lists your spaces (My projects and your
  organizations) and **Shared with you**. Open a project, or a file
  shared with you alone. MitCad fetches the files you can read into a
  folder of its own; a file you cannot read shows as **No access**, and
  a Restricted one is not listed at all.
- **Open in MitCad** on a project's page in MitCad Cloud (on the web)
  opens it here instead of downloading files: your browser hands the
  link (`mitcad://cloud/open?…`) to MitCad, which starts, or comes to
  the front when it runs already. A project of your own (or one you may
  edit) opens at once, without a question, as **Open from MitCad Cloud…**
  opens it: the **Projects** panel shows it with the link's design
  selected, and the design opens. A link to a version opens that version
  beside the newest as a design of its own ("housing v3"), which changes
  nothing in the project. A link to someone else's public project or
  design shows the **MitCad Cloud Link** panel (beside the **Projects**
  panel) before anything is fetched: the project's designs, the linked
  one selected, and its title, maker and license under them. Choose a
  design and **Open as Copy** opens it as a copy in a new tab, not saved
  yet: its license and attribution stay in its **Community** properties,
  as **Insert from Community…** keeps them, and **Save** asks where to
  keep it. **Cancel** opens nothing. A link names only the project, the design and the
  version: MitCad always fetches from the MitCad Cloud service of
  **Preferences › MitCad Cloud**, with your sign-in, and never from an
  address in the link; a link that is anything else is refused and
  fetches nothing. Links open only while MitCad Cloud is on;
  **Preferences › Links** turns them off (**Open MitCad Cloud links**);
  with **Ask before opening a MitCad Cloud link** off, someone else's
  linked design opens as a copy without the panel. The installers register the `mitcad://` links on Windows,
  macOS and Linux, and uninstalling removes them. A MitCad the links do
  not reach (a second installation, or one whose registration was
  removed) offers to take them when it starts, and **Preferences › Links ›
  Make This MitCad Open Links** does it at any time
  ([Preferences](preferences-and-diagnostics.md#preferences)).
- **Community** on the Start page ([The Start tab](the-window.md#the-start-tab))
  browses the community's publications (**Browse Community** on the Start
  page's MitCad Cloud card, or **Browse Community…** in Open Project…,
  takes you there); **Open** shows one read-only in a tab of its own
  without copying it, and **Copy to My Projects** copies one into your
  own space as a new project, under its license, and opens it.
- **Insert from Community…** opens the **Insert from Community** window,
  which finds parts others published in the Community and places one in
  your design. The components of the Community library are not here: they
  are in **Insert from Library** ([Community library](libraries.md#community-library)).
  Search by words, pick a category, and tick **Show drafts** to see projects their makers have not
  published yet (marked Draft; a draft shows the picture MitCad saved with
  it). A result can hold one design, several designs, or a component
  library: once you select it, its card says so (**3 designs**,
  **Component library**), and its details say at the top what it holds
  and name its designs. When it has several, choose the one to insert in
  **Design to insert** right under that line. A component library is
  inserted one design at a time, as a linked design, not as a library.
  The details also show its license and the credit it asks for. A
  picture that does not come at first is asked for again a little later.
  **Insert** copies the part into your MitCad Cloud
  projects (as the Community asks of every reuse), keeps it on this
  computer and places it in your design as a linked component; inserting
  it again takes it from this computer. Its component's properties (the
  **Community** set) keep the title, the maker, the license, the
  attribution to give when you share your work, and where it came from.
  Inserting needs a MitCad Cloud account (**Sign In…** in its place
  otherwise); parts come as MitCad designs only.
- **New Project…** with Storage **MitCad Cloud** (the command **New
  Project in MitCad Cloud…**) makes a project in your space or an
  organization's folder. A project in your own (free) space is public
  from its first save, under the license you choose; an organization's
  projects are private to it. **Project Settings…** of a Local or Git
  project with Storage **MitCad Cloud** (the command **Move Project to
  MitCad Cloud…**) moves the whole current local project to a new MitCad
  Cloud project (also in a local project's menu on the Start page);
  unsaved changes are asked about first. The Start page opens with the card of a new project in My
  public projects, titled after the project. The card lists the designs
  that go, with their folders and how many there are; only designs are
  uploaded, and every other file of the folder, such as `.gitignore` or
  notes, stays on this computer, as the card says. MitCad Cloud keeps no
  releases: a release that you marked in Version History stays marked only
  in the local project, and the card says how many there are. In the
  MitCad Cloud copy, a drawing's `{release}` field is empty. A project whose
  versions are also in a git remote (on github.com, say) is told that its
  copy in MitCad Cloud is public; a project without a design cannot be
  moved. You choose the group (My public projects, or an organization
  you can make projects in, where it is private to the organization),
  the name (the project's, at first), the folder, the license and the
  tags others find it by, as for a new project, then
  whether to upload the newest version of each design or all their saved
  history, and click **Move**. Afterwards MitCad works in the MitCad
  Cloud copy, and a notice says where the project went: in My public
  projects as a draft, public from its first save, and listed in the
  gallery once you publish it; **View on the Web** opens its page. The
  local folder stays as it is. If the upload of the saved history is
  interrupted (no connection, a full storage), the notice names the designs
  whose saved versions are not all in MitCad Cloud yet, and the project's
  next upload goes on with them: keep the local folder until then. If they
  cannot be read there any more, MitCad Cloud gets only the newest version
  of those designs, and MitCad names them. Enter in the card's **Tags** field never
  makes, moves or publishes anything: click the button (or press Enter
  in the name). The Projects panel lists MitCad Cloud projects with their space and
  the saves that wait.
- **Publish Design to MitCad Cloud…** puts one design into MitCad Cloud
  on its own: a copy of it becomes a project of its own at once, with no
  review, and the design
  stays where it is, unchanged and open. It works on the open design (in
  File › Share and the Manage tab's Share group) or on a design in the Projects panel (its
  menu), in any project or outside one; unsaved changes are asked about
  first, and the saved design goes. The Start page opens with the card
  of a new project in My public projects, titled after the design: you
  choose the name (the design's, at first), the folder, the license and
  the tags others find it by, as for a new project, and the description
  and the gallery's category of its publication, and click **Publish**;
  nothing else of the design's folder or project is uploaded. The copy
  is published in the Community gallery at once, with the design's
  picture and a 3D view of it.
  MitCad then goes back to your design, and
  a notice says the copy is in the gallery; **View on the Web** opens its
  page. If the gallery refuses it, the copy stays a draft and MitCad says
  why: **Publish…** on its card on the Start page tries again.
- **Folders and projects.** In MitCad Cloud a *folder* is your workspace
  and a *project* is one thing you share as one: one license, one
  history, one set of rights, one card in the Community gallery. Keep a
  workspace with many parts as a folder of projects. When you move a
  local project with top-level folders to MitCad Cloud, the card asks once:
  keep it **one project**, or make **a project per folder** inside a
  MitCad Cloud folder named after it (chosen first when it has more than
  three folders); each project takes the versions of its own designs.
- **What is public.** Everything in **My public projects** is public from
  its first save: anyone can see and download every version, under the
  license you chose. **My private projects** needs MitCad Cloud Pro;
  while MitCad Cloud offers no paid plans, every project in your own space
  is public and MitCad says so if you try to make one private. An
  organization's projects are private to the organization.
- **What the Community shows.** A public project is in MitCad Cloud's
  Community from its first save, with its name, owner, license, tags,
  the newest save and a picture. MitCad makes the picture when you save:
  the 3D view of the design you saved, as you see it, at 1200 × 900
  pixels on a transparent background, the same look as the designs'
  pictures on the Start page. It is kept in the project as
  `.mitcad/preview.png` and uploaded with the save, only when it changed,
  so a save that changes nothing in the view adds no new version of it.
  To choose the picture, turn the view the way you want it before you
  save. It goes with the project's downloads and copies. MitCad does
  this only for MitCad Cloud projects, never for local or git projects,
  and the `.mitcad` folder is not shown in MitCad's project lists.
- **Reorganize from the Start page** ([The Start tab](the-window.md#the-start-tab)):
  right-click a project or folder in a MitCad Cloud group to **Rename…** it
  (type the new name in place and press Enter), **Move to Folder…**, make a
  **New Folder**, **Make Private…** or **Make Public…** (with Pro), see
  **Rights…**, **View on the Web**, **Download a Copy…** as a plain local
  folder, **Remove from This Computer** (only the copy here) or **Delete
  from MitCad Cloud…**. Drag a project or folder onto a folder or the
  group's header to move it; Ctrl-click (Command-click on a Mac) or
  Shift-click to move several together. Moving keeps a project's history,
  rights and links, and its copy on this computer follows it. The notice
  at the top of the right column has **Undo** for the last move, rename
  or delete. Deleting asks once and says what happens: the copy on this
  computer stays as a local folder. A deleted project or folder goes to
  MitCad Cloud's trash first, so **Undo** in its notice brings it back
  with everything in it. A name already used in the same folder is asked
  again in place. A folder in your own space is only a place for your
  projects: it has no **Rights…** of its own; give access to the projects
  in it.
- **The project card.** A MitCad Cloud project's view on the Start page
  starts with a card for the project: its license, Public or Private, its
  tags, its description and whether it is a **Draft** (every project is
  one from its first save) or **Published**. Click a pencil to change the
  tags (press Enter to keep them) or the description (click **Save** or
  press Ctrl+Enter); press Escape to give up. The description is the one
  the project's page in the Community shows. **Publish…** opens the
  publication's title, description (the project's), tags, category and
  pictures in the card; **Publish** makes the publication with the
  designs' pictures and a 3D view of the designs for the web, and the
  project is then Published. A publication holds the MitCad project, its
  pictures and that 3D view: no STEP, 3MF, STL or drawing files. The
  pictures and the 3D view are made from the designs on this computer, so
  open the project here first to include them.
- **A design's tags.** On the Start page, a design of a MitCad Cloud
  project shows its tags after its type. Right-click the design and choose
  **Tags…** to change them in place (press Enter to keep them). A design's
  tags help people find the project in the Community.

Saving works as with local files. Each save is written on your computer
at once and uploaded in the background; the project indicator says
**Uploading…**, **Saved to MitCad Cloud 14:02** or **Offline: 3 saves
wait**. Offline, saves wait and upload when MitCad Cloud can be reached
again (**Retry Uploads Now** in the indicator's menu). When the storage
is full, the save stays on your computer and the bar under the toolbar
says so; if you cannot change the open design, the bar says why first. A
linked design that you save with **Edit in Place**, or change
in the project's **Bill of Materials**, is uploaded in the same way. So is
the design file that **New Component** with **In Its Own File**, **Save
Component as Design** or **Save as Single Body** writes into the project, so
that others who open your assembly have the files it links.

If someone else saved the same design first, MitCad asks what to do with
your whole file: keep yours as the newest version (theirs stays in the
history), take theirs (yours is kept as a copy), or save yours as a new
file "… (mine)". A new file is offered only where the project can take
one: not for the project's own settings file, a file shared with you alone
or a project you can only read. The status bar then says where your version
is kept. MitCad never merges two versions of a design. When one of you
changed only what is hidden or shown, MitCad takes the design of the other
without asking.

**Edit locks:** opening a design you may edit takes its edit lock, as in
a Git project. When someone else is editing it, the bar under the
toolbar says who; you can look and measure, **Ask to Edit**, or **Open a
Copy**. When they finish, the bar says so and **Start Editing** takes the
lock. **Edit in Place** takes the linked design's edit lock too and keeps
it until you finish; it does not start when someone else is editing that
design or you can only read it. When someone asks to edit it meanwhile, the
bar offers **Finish Edit in Place** and **Not Now**. With the Reader right
you can read a design but not change it. A
linked component from a file you cannot open is shown as it was saved;
you cannot update or open it.

**Rights…** (in **Project Settings…** of a MitCad Cloud project, its
Sharing part, or the indicator's menu) shows who has access and why: the
project's in Project Settings, the open design's in the indicator's menu.
A Manager adds a person by e-mail address with a role (Viewer, Reader,
Editor or Manager) or removes access given there.
