This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## The window

The window has the toolbar at the top, the Browser on the left, the
timeline at the bottom and the command panel on the right. The
orientation cube is in the top right corner of the view by default. The sections
that follow describe the layouts of the window, the view, selection,
the command panels and long computations. You can drag the orientation
cube anywhere in the view ([View and navigation](#view-and-navigation)).

MitCad's version shows in two places: in the window title (for
example `Robot.mitcad - MitCad 0.42.0`, so the taskbar and the window
switcher show it too) and in small, faint text at the lower right of the
view, just above the timeline. The text in the view does not take the
mouse: a click, a drag or the wheel there works in the view. It moves
up, or to the left of a panel along the right edge, so that it never
covers a card or a button, and it is hidden when there is no room. It
is not in pictures of the view (Export Snapshot, screenshots,
thumbnails, renders). To hide it, turn off **Show the version in the
view** in Preferences › 3D View; the window title keeps the version.

To make everything in the window larger, choose **Preferences › Appearance ›
Interface size**: 100% (the default), 125%, 150%, 175% or 200%. Icons,
texts, the toolbar, the panels, the floating cards, the dialogs and what
MitCad draws over the 3D view (the orientation cube, the navigation bar,
handles) grow together, and the 3D view draws at the higher resolution.
The size takes effect when MitCad starts again: after OK, MitCad asks
if you want to restart now (refer to
[Preferences](preferences-and-diagnostics.md#preferences)). It comes on top of the display scaling set
in your system.

To make only the texts or only the icons smaller or larger, move the
**Text size** and **Icon size** sliders under it: 80% to 200% in steps of
5%, on top of the Interface size. Icon size covers the toolbar, the
Browser and the panels, and also the icons in menus, drop-down lists and
text fields (on macOS the menu bar's menus keep the system's size). To make
only the icons in the command panel larger, for example Extrude's and
Joint's choices, and leave the toolbar as it is, clear **Same as Icon
size** under them and move the **Command panel icon size** slider: 80% to
200%. It then replaces the Icon size in the panels of all commands; the
color swatches and the pictures of materials there keep the Icon size. A
row of icons that no longer fits goes under its label and on to more
lines. Check **Same as Icon size** to go back. The
toolbar's and the timeline's icons fill most of their buttons and cells
and are drawn with a finer outline than elsewhere; at 100% on a screen
without display scaling the fine lines look lighter, at a higher
Interface size or display scaling they are sharp. **Font** chooses the interface's font:
**System** (the default) or any font installed on the computer, at the
Text size. These too take effect when MitCad starts again.

A larger text size set in the system itself (on Windows, Settings ›
Accessibility › Text size) makes MitCad's texts larger too, at any Text
size. The controls and the command panel grow with it as with the Text
size, and in Measure's panel a value that no longer fits beside its name
is shown whole on the line under it.

In the Floating layout on Windows and Linux every toolbar button shows a
short name under its icon; elsewhere the buttons show their icons only,
and the name of each is in its tooltip. **Preferences › Appearance ›
Toolbar labels** chooses **Labels under icons** or **Icons only** for
every layout; it applies at once. Long names are shortened
(Create Sketch shows Sketch, 2-Point Rectangle shows Rectangle, Edit
Parameters… shows Parameters), and the labels grow with the Icon size. The
toolbar becomes a little higher, and in a narrow window its groups still
fold to their names from the right.

On macOS, the keys that say Ctrl in this guide are Cmd keys (Cmd+N,
Cmd+S, Cmd+Z and so on). Refer to [Shortcuts](commands-and-shortcuts.md#shortcuts) for the
other keys that differ on macOS.

### The Start tab

**Start** is the first tab of the toolbar, before Solid, Surface, Sheet
Metal, Build, Make and Manage.
MitCad starts on it, and you can go back to it at any time. Its page
covers the view:

- **New Design** makes an empty design in the units for new designs
  (Preferences › Design). **Open…**, **Open Project…** and
  **Import…** are the File menu's commands of the same names and do what
  they do. Each card shows its keyboard shortcut. While MitCad Cloud is on,
  Open Project… also offers **Browse Community…**, which shows the
  Community below. While the page shows one of your projects, New Design
  makes the design for that project and its folder: in the project that
  is already open, you name it in the Projects panel; otherwise you get
  an untitled design, and its first **Save** offers that project and
  folder in the project picker. Choose **Save** to put it there,
  **Another Folder…** to save it somewhere else, or **Cancel** to save
  nothing.
- Below them, your designs in two columns. On the left, **Recent** and
  **Pinned**, then your projects grouped by where they live. While
  MitCad Cloud is on, its part has a heading of its own, **MitCad
  Cloud**: your groups in MitCad Cloud and, as its last row,
  **Community**. The row you chose is
  highlighted, and MitCad shows it again the next time it starts. Click a
  group's header to fold or unfold it; MitCad remembers which are folded.
  - **Projects**: the project folders on this computer. One icon says
    where each lives: a folder when it is only on this computer, a folder
    with a branch mark when its versions are also in a git remote (its
    tooltip names the remote's host and its address or folder). Versions
    waiting to be sent show as ↑2 beside the name. The name is the
    project's display name from Project Settings, else its folder's name,
    also for a project made from a git remote.
  - **My public projects** (while MitCad Cloud is on and you are signed in
    with an account): your projects in MitCad Cloud. Everything here is
    public: everyone can see every version you save. Folders come first;
    click one to open it in place. A project shows a cloud: with a tick
    when its copy on this computer is up to date, plain when it is only in
    MitCad Cloud (open it and it is downloaded). The header shows how much
    of your storage you use, in the warning color when it is nearly full.
  - **My private projects**, with MitCad Cloud Pro: your private projects.
  - An organization you belong to has a group of its own, named after it;
    its projects are private to it.
  - Each group ends with its own row for adding: **Add Project…** under
    Projects (a new project, a project folder you already have, or a copy
    of a git remote), **New Public Project…** under My public projects
    (inside an opened folder, the row there adds into that folder). The
    card it opens in the right column is set up for that group: a public
    project asks for its license. Press Enter to make it, Cancel to go
    back. **More Options…** in Add Project opens the New Project dialog,
    which can also make a new git remote.
- **Recent** shows the files of File › Open Recent as cards: the design's
  name across the top, then a preview of the design, its type, its folder
  and when you last opened or saved it. The name leaves out the file's
  extension when the type below it already shows it; point at the card to
  see the full file name and folder. Click a card to open the design. A
  design that is open already is not opened twice: its tab comes forward
  with the design and the Browser shown, also when you left that tab on
  Start; a double click opens it once too. The
  star at the top right of a card pins the design; **Pinned** shows only
  the pinned designs. A pinned design stays on the list when ten newer
  files have pushed it out of Open Recent. A file that is no longer where
  it was shows as missing, with the whole warning, its folder and
  **Remove** (below the warning icon), which takes it off the list.
  Right-click a card to open, pin or remove it, or choose **Show in
  Folder** to open the folder that holds the design in your file manager
  (off when the file is not on this computer). **Version History…** lists
  the [versions](files-and-projects.md#versions) of the design without
  opening it, so you can open an earlier version of a large design at once;
  it is off when the file is not on this computer or in no project with
  versions. Elsewhere on the Start
  page a right click shows no menu; the 3D view's menu is there again
  once a design is shown.
- Click a project to browse it: the path at the top (the project, then
  each folder; click a part to go back up), its folders as a tree, and
  beside it the designs of the folder you choose as cards with their
  preview, name, folder and when they last changed. Click a card to open the design; it then
  shows under Recent too. In a project on this computer or in a Git
  repository, right-click a design's card for **Open**, **Pin**, **Show
  in Folder**, **Version History…**, **Rename…**, **Move to Project…** and **Delete**. Rename… asks the new name; a name that
  cannot be used (it is taken, or holds a character a file name cannot
  have) is told in the same dialog, so you can type another. Delete asks
  first. Move to Project… moves the design to [another
  project](files-and-projects.md#the-projects-panel) after a question.
  They work as in the Projects panel: each change is a new version
  of the project, so its history keeps the old name or the deleted design,
  and a window with the design open follows the new name or closes. A
  pinned design keeps its pin when it is renamed. A design that has no preview on this computer
  shows the icon of its type: MitCad downloads nothing to make one.
- The two buttons at the right end of the path, **Tree** and **Cards**,
  switch how a project is shown; when there is little room they show their
  icons only. **Tree** is the first view: click a folder in the tree to
  show what is in it. With the keyboard, the arrow keys move in the tree
  and fold or unfold a folder, Enter goes to the folder's designs and
  Enter on a design opens it. **Cards** walks the project one folder at a
  time, without the tree: its folders are buttons, click one to go in.
  MitCad remembers your choice for every project.
- In Tree, the project's other files (a PDF, a picture, a text file) come
  after the folder's designs, each with the icon of its type and its whole
  name. Click one to open it with the app your system uses for it. In a
  project on this computer or in a Git repository, right-click it for
  **Open**, **Show in Folder**, **Rename…** and **Delete**, and right-click
  a folder in the tree, or the project's top row, for **Add Files…**, which
  copies files you choose into it. As in the Projects panel, each change is
  a new version of the project.
- To move a file to another folder of its project in Tree, drag its card
  or row onto the folder, as a design below. Drag a folder of the tree onto
  another folder, or onto the project's top row, to move it with everything
  in it; it cannot go into itself or a folder inside it. A window with a
  design of the folder open follows it.
- To move a design to another folder of its project, drag its card or row
  onto the folder: a folder in the tree or the project's top row there, a
  folder button, or a part of the path at the top (the project's name takes
  the design back to the top). The folder under the pointer is highlighted
  when the design can go there. The design keeps its name, the move is a new
  version of the project, a pinned design stays pinned, and a window with
  the design open follows it, so Save writes it in its new folder. When the
  folder has a design of that name already, MitCad says so and moves
  nothing. Press Esc, or let go anywhere else, to leave the design where it
  is. This works for the projects whose designs have Rename… in their menu,
  while the search field is empty; to another project, use **Move to
  Project…**.
- In a project on this computer or in a Git repository, right-click a
  folder (a folder button, a folder in the tree, or the project's top row
  in the tree) for **New Folder…**, which makes a folder inside it; a right
  click on the empty space beside the designs makes one in the folder
  shown. The **New Folder** button before the two view buttons does the
  same in the folder shown (in Tree, the folder selected). MitCad proposes
  a free name (New Folder, New Folder 2, …); a name that cannot be used is
  told in the same dialog, so you can type another. The folder is a new
  version of the project, as with the Projects panel's New Folder, and it
  shows at once (selected, in Tree). A folder's menu also has **Rename…**
  and **Delete**: Delete asks first and tells how many designs go. Each is
  one new version of the project, as in the Projects panel.
- Right-click a project on this computer or a Git project for **Rename…**,
  which changes the name shown and leaves the folder's name as it is, and
  **Remove from List**, which takes the project off this list; its folder
  and designs stay on this computer.
- Type in **Search designs, projects and folders** to find projects and
  MitCad Cloud folders by part of their name, and designs in every project
  and among the recent designs. Each design names its project and folder,
  so designs with the same name tell apart.
  Clear the field to go back to the row you chose. The two buttons beside
  the field show the designs as cards or as a compact list.
- When there are more designs than fit, the list of designs scrolls on its
  own, with the mouse wheel over it, its scroll bar or the keyboard; the
  rest of the page stays where it is.
- **Community** (only while MitCad Cloud is on, [MitCad Cloud
  projects](files-and-projects.md#mitcad-cloud-projects)) shows what people publish in the
  MitCad Cloud community: the categories as buttons at the top (click one
  to see only its publications, **All** for every one) and the
  publications as cards with a picture, the title, the license, the
  author, the category and the tags. Click a tag on a card to see only the
  publications that carry it: the tag appears next to the categories,
  and clicking it there shows the others again. Several tags (up to five)
  show what carries all of them. Scroll down for more. While Community is
  chosen, the search field searches the community instead of your designs.
  Click a card to see its pictures, description, tags and license, with
  what the license allows; a tag there shows the publications that carry
  it too. **Copy to My Projects** makes a copy of it in
  your own MitCad Cloud space and opens it: it is then one of your
  projects. **Open** just looks at it: its design opens read-only in a
  tab of its own, whose title says it is a Community publication (choose
  the design first when the publication has several). You can turn,
  measure and inspect it; a change is refused with **Copy to My
  Projects** in the message band, for when you want to change it. MitCad
  keeps its files on this computer, so opening it again is quick. Opening
  needs no account and adds nothing to your projects. **View on the
  Web** opens its page in your browser. Copying needs a MitCad Cloud
  account: connected without one, the button is **Sign In…**. A
  publication whose license does not allow changed copies has no Copy
  button, and a line says why. **Browse Community** on the MitCad Cloud
  card brings you here from anywhere on the page. If MitCad Cloud cannot
  be reached, the column says so with **Retry**. When MitCad Cloud is
  off, the row is not there and MitCad asks MitCad Cloud nothing.
- Drop a CAD file anywhere on the page to open it, or to import it into
  the design, as on the window.
- **Resources**, named as the same commands are in the menus: **Insert
  from Library** opens the component picker, **User Guide** this guide,
  **Tutorials…** the tutorials to start in the page's center
  ([Tutorials](tutorials.md#tutorials)), **Keyboard and Mouse Overview** every key and
  how the mouse moves the view, and **Connect AI Assistant…** the
  assistant's setup ([Connect an AI assistant](connect-an-ai-assistant.md#connect-an-ai-assistant)).
- **What's New in** and the version, at the top right, opens the release
  notes of your version in the web browser.
- The start page shows each time MitCad starts. Report a problem or a
  wish with Help › Send Feedback; with MitCad Cloud on, the MitCad Cloud
  card's title opens MitCad Cloud in your browser and **My Reports** your
  reports there.
- Signed in to MitCad Cloud with an account, the card shows your
  **Activity**: the newest things people did with your publications,
  projects and reports, such as a star, a comment, a remix, a reply from
  MitCad's team to your report or a new follower. New ones are in bold,
  and their number is beside the heading; once the page has shown them,
  they count as read. Click one to open its page in your browser, signed
  in; **Show All** opens all of your activity there. MitCad reads it when
  the start page shows and every few minutes while it shows, never while
  MitCad Cloud is off. Reports sent without an account have no activity.

A save makes the preview: a picture of the view as it is when you save.
MitCad keeps the previews in its own data folder, not in your designs or
their folders. A design that was never saved since this version, or a
file you only imported, shows the icon of its type instead.

When you open a design, create a new one, import a file or start a
command of the view (a key such as E for Extrude, a button of another
tab), MitCad goes to the Solid tab. When MitCad starts with a file (a
double-click on a design, `--open`), it opens on the Solid tab. If MitCad
ended without closing, the question about the unsaved designs comes
first, over the Start page ([Saving and recovery](files-and-projects.md#saving-and-recovery)).

**Start action** on the General page of **Tools › Preferences** (on
macOS, **Settings › General**) chooses what MitCad does when it starts
without a file to open; it takes effect at the next start:

- **Show Start page** (the default): the Start page, as described above.
- **New design**: a new design in the default units for new designs, as
  the Start page's New Design makes it.
- **Open last design**: the MitCad design you opened or saved last (the
  first design of File › Open Recent; imported files are passed over).
- **Browse for a file**: the file dialog of Open's This computer, to
  choose a design or a file to import.

When that cannot be done, the Start page stays: there is no recent
design, the last design was moved or deleted (the status line says it was
not found), you cancel the file dialog, or the file cannot be opened (its
usual message says why). A file or a link MitCad starts with, and the
question about unsaved designs after a crash, come first: the start
action does not run then.

When MitCad's last start took longer than a second, and at the first start
after you install it, a small splash screen says **Starting MitCad…** until
the window shows. **Show splash screen at startup**, under Start action, turns
it off. If you start MitCad from its icon again while it is still starting,
no second MitCad opens: the one that is starting comes to the front. Once its
window shows, starting MitCad again opens another one.

### Layouts

The **Layout** setting on the Appearance page of Preferences selects how
MitCad arranges the window:

- **Floating** (the default): the panels are cards over a full-window
  3D view.
- **Docked**: the panels are in docks around the 3D view. On Windows
  and Linux the window has the same top bar and the same toolbar panel
  as the Floating layout: the top bar at the window's top, the toolbar
  panel under it across the window, and the docks below them. A
  right-click on a dock's title or on the toolbar opens a menu that shows
  and hides the panels; the top bar and the toolbar always stay. As in
  the Floating layout, the workspace selector opens the
  [Render workspace](appearances-and-rendering.md#the-render-workspace) and a drawing; there is no
  Render tab among Design's tabs.

Tools › Preferences has a page for each kind of setting. Refer to
[Preferences](preferences-and-diagnostics.md#preferences).

The layout takes effect when MitCad starts. After a change, MitCad asks
if you want to restart now, in one question with the other settings that
wait for the next start. Restart Now closes the window as a quit
does and starts MitCad again with the design open. If the design has
unsaved changes, MitCad saves it or asks about it first. Cancel keeps
MitCad open. Later keeps the choice for the next start. On the command
line, `--chrome=docked|floating` overrides the setting for one run.

**On macOS.** MitCad has the same interface as on Windows and Linux.
The menus are in the menu bar at the top of the screen; **Show the menu
bar in the window** on the Appearance page of Settings shows them under
the title bar too (off by default).

**The menus (Windows and Linux, both layouts).** There is no menu bar
under the window's title bar: the title bar row has the menus.
**File** opens the File menu, **?** the Help menu, and the ☰ button at
the row's left has all the menus (File, Edit, View, Tools, Window and
Help) as submenus. Alt with a menu's underlined letter opens it there
(Alt+F File, Alt+E Edit, Alt+V View, Alt+T Tools, Alt+H Help), and Alt
alone opens the ☰ menu; the arrow keys and Enter go on from there. Alt
used with the mouse opens no menu: held through a click, a scroll or a
drag, or while a sketch or drawing tool places a point or you drag one
(where Alt places it without snapping). The
menus' shortcuts work as always. An open submenu stays open while the
pointer leaves the menus and comes back, whether it leaves through the
submenu or straight from the submenu's entry in the ☰ menu; another entry
of the menu, a command, Escape or a click outside closes it.

In the Floating layout nothing is above the 3D view on Windows and Linux
(on macOS the system's menu bar is at the top of the screen). On Windows
and Linux the title bar row is one flat bar across the top of the view,
and the toolbar is one panel below it, across the window. On a
Mac the title bar row floats over the top of the view without a card;
its controls each have a small box of their own, and a click, a drag or
the wheel between and beside them works in the view.

The other cards always start below the bar and the floating rows, at
any window size. The parts of the Floating layout are (the Docked layout
of Windows and Linux has the same title bar row and toolbar panel):

- **Title bar row (Windows and Linux):** the window's one top row, a flat
  bar. At the left one group of buttons: the ☰ of the menus, **Home**
  (shows the Start page), **File** (the File menu), New Design, Open,
  Save, Design Properties, Print (while something can be printed), Undo,
  Redo and the commands you added (see [Quick access](#quick-access)).
  Then the **design tabs**: each
  open design is a flat tab with its name (• marks unsaved changes) and
  its ×, the one shown on a block of the accent color, its name in
  bold; click a tab to show its
  design (also a design you left on the Start page with Home: one click
  shows the design, not the Start page), drag it to reorder or to another window, right-click it for
  Close, Close Others, Close All, Show in Folder and Move to New Window.
  At the right the project indicator and the
  assistant indicator as small icons with a ˅ (their text is in their
  tooltips and at the top of their menus), the chat panel's button, then
  **Preferences**, **?** (the Help menu) and the version. The window's
  title shows the design's name too.
- **Toolbar panel (Windows and Linux):** under the title bar row, across
  the window. At its left the **workspace selector**, a block with the
  workspace's icon, its name and *Workspace ˅*; beside it a card. The
  card's first row has the workspace's tabs as plain names, the one
  shown on a filled block of the accent color, the **+** of the tabs'
  menu, and at its right end the command search. Under them are the
  shown tab's groups side by side, divided by thin lines, each with its
  name and ˅ under it. A click on a group's name opens a menu of all its
  commands. When the pointer rests on a command's row in it (also in a
  split button's arrow menu and in the **»** menu), its tooltip shows,
  the same as its button's: what it does and its key, or why it cannot
  run now. Each button has a short label under its icon; **Toolbar
  labels** on the Appearance page of Preferences turns them off (**Icons
  only**). In a narrow window the groups at the right collapse, the last
  one first: each shows only its first command's icon over its name and
  ˅, and a click on either opens its menu. When even the collapsed groups
  do not fit, the last ones move into a **»** menu at the end of the row,
  each as a submenu of its commands. The Start page has no workspace: the
  toolbar panel is hidden over it, and a click on the design's tab in the
  title bar row goes back to the design, also when you switched to
  another design and back: one click on its tab shows the design.
- **Hiding the toolbar panel** for more room: **View › Toolbar Panel**
  or **Ctrl+F1** (**⌘F1** on a Mac; change the key in Tools › Keyboard
  Shortcuts, also to a single key) hides it in both layouts, and the view
  takes its height; the title bar row with its menus, quick-access
  buttons and design tabs stays. The choice holds for every window and
  design, new ones too, and after a restart. While it is hidden, rest
  the pointer for a moment at the top edge of the view, just under the
  title bar row: the panel shows over the view, which stays where it is.
  Use it as usual; it hides again when the pointer leaves it (not while
  one of its menus is open). A command you start from it keeps it shown
  while the command's panel is open, with the panels below it; once you
  click OK or Cancel or press Esc, it hides when the pointer is away from
  it. Dragging the view across the edge does not
  show it. The same entry or key shows it for good again. The first time
  you hide it, the window tells you how to get it back.
- **Hiding the Timeline** for more room: **View › Panels › Timeline**
  or **Alt+Shift+T** (**⌥⇧T** on a Mac; change the key in Tools ›
  Keyboard Shortcuts) hides the Timeline in both layouts, and the view
  takes its room. The choice holds for every window and after a restart.
  While it is hidden as the strip at the bottom, rest the pointer for a
  moment at the bottom edge of the view: the strip shows over the view,
  which stays where it is, and hides again when the pointer leaves it
  (not while one of its menus, its search or a drag in it is in use).
  The same entry or key shows it for good again; so does Search Timeline.
- **The Timeline in its own window**, for example on a second display:
  **View › Panels › Timeline in Separate Window**, or drag the strip out
  by its edge (in the Docked layout by its title strip at its left). If
  you drag the strip out by mistake, clear **Drag the Timeline out by its
  edge** in Preferences › Browser and Timeline: in the Floating layout the
  strip then stays at the bottom, and the menu entry still works. The
  system moves, resizes and tiles that window like any other. It stays
  shown until you hide it with View › Panels › Timeline or close it, and
  it comes back where you left it at the next start (on the design
  window's display when its own display is no longer connected). Its
  button at the left, the same entry, or the Float button in the Docked
  layout, puts it back at the bottom of the window. **Restore Default
  Layout** (Preferences › Appearance) puts it back too and shows it.
- **Full screen** for still more room: **View › Full Screen** or **F11**
  (Windows and Linux) shows the design's window over the whole screen,
  without its window frame and the desktop's taskbar or panels; the
  menus, toolbar panel and panels stay as they are. The same entry or key
  brings the window back as it was: a maximized window maximized, any
  other at its place and size. The entry's check mark shows whether the
  window is in full screen, however it got there. Closed in full screen,
  MitCad opens in full screen again at the next start, covering the
  screen, and the same entry or key then brings it back to the place it
  had before. If you had given F11 to
  another command in Tools › Keyboard Shortcuts, that command keeps it and
  Full Screen has no key until you change it there. On a Mac, use the
  system's own **⌃⌘F** or the window's green button; View › Full Screen
  does the same. On Windows the window keeps a one-pixel border in full
  screen, so that the drop-down menus, Command Search and the other
  pop-ups show over it.
- **Workspaces (Windows and Linux; the Docked layout everywhere):** a
  click on the workspace selector lists the workspaces, each with a line
  on what it is for and its tabs; click one to switch (or use the arrow keys and Enter). **Design** has
  the Solid, Surface, Mesh, Sheet Parts, Assembly, Build and Manage tabs.
  **Simulate**, right after Design, has a tab for each study type,
  **Static · Modal · Buckling · Thermal · Thermal Stress · Nonlinear ·
  Fatigue · Drop Test · Vibration · Topology · Print Strength · Aircraft ·
  Propeller · Wind Turbine · Fan · Pump · External Flow**, each with everything its type needs from a new study to the
  report ([Simulation](simulation.md#simulation)); it opens on Static, or on the study
  type you used last. **Make** has a
  tab for each manufacturing method, **3D Print · Laser · Saw · CNC**, each
  with materials, annotations and inspection; it opens on 3D Print, or on
  the Make tab you used last.
  **Render** has the Render tab: its stages **1 Look**, **2 Light**,
  **3 Frame** and **4 Output** with **Render** and **Cancel**, and the
  groups **Look** (Appearance and Edit Appearances), **Environment**
  (Render Environment), **View** (the Rendered view) and **Output** (Render
  Image); choosing it turns the Rendered view on, and leaving it brings
  back the view you had before ([The Render workspace](appearances-and-rendering.md#the-render-workspace)).
  **Drawing** opens the design's drawing: the only one at once, one of
  several from a menu (with **Create Drawing…** after them), and with
  none the Create Drawing dialog; while a drawing is open its tab is the
  only one, with **Sheet…** and **Add Revision…** in its Sheet group (Add
  Revision… in the group's menu) and
  **Print** beside its exports, and choosing Design, Make or Render
  closes it.
  Every workspace works on the same design; only the toolbar's tabs
  change. The selector is locked while
  you edit a sketch. Home shows the Start page from any workspace. Each
  workspace also has a command that you can give a key, such as Switch to
  Simulate ([Commands and shortcuts](commands-and-shortcuts.md#commands-and-shortcuts)).
- **Title bar row (macOS):** Undo and Redo, the workspace tabs as a
  segmented control, the quick-access group, the design's name in the
  middle and the command search. Under it the toolbar's groups are
  capsules.
- Finish Sketch and Cancel Sketch are in the toolbar and the Sketch
  Palette while editing a sketch.
- **Cards:** the Browser (upper left, collapsible), the Command panel
  (upper right, only while it has content to show) and the Timeline
  (along the bottom) float over the 3D view. The Projects panel, when
  shown, is a card above the Browser, and the Configuration panel, while
  the design has options, a card between them. View › Panels ›
  Browser, Timeline and Projects show and hide them. The navigation bar
  (Look At, Fit, Visual Style, Layout Grid, Snap to Grid; see
  [View and navigation](#view-and-navigation)) is a small card at the
  bottom center, above the Timeline. Fit and Home put the
  design in the area that the cards leave free. A click beside a card
  reaches the view.
- **The left cards** share the height down to the Timeline: each is as
  high as its content while there is room, and the others get the rest.
  Drag the gap between two cards up or down to give one of them more;
  MitCad keeps that split for the next start. Double-click the gap to go
  back to the automatic split. A collapsed card gives its height to the
  others.
- **Browser background** (Preferences › Browser and Timeline, in this layout only):
  **Card** puts the Browser on its card. **Rows** leaves the card out.
  Then each row, and the Browser's header, has a small box of its own,
  as wide as its content. The design shows between and beside the rows.
  A click, a drag or the wheel beside the rows works in the view
  (select, orbit, zoom).

  Only the boxes and the narrow gaps between them belong to the
  Browser: the wheel over a row or between two rows scrolls the rows,
  and at the top or the bottom of the list it does nothing, so the
  view does not zoom. Its scroll bar is at the left,
  beside the rows. The change applies at once. Rows is the default on
  every platform. A Card you chose stays Card, and **Restore Defaults**
  goes back to Rows.
- **The Browser's width.** With **Rows**, the Browser widens to show the
  longest name in sight in full, and narrows again. It grows up to
  **Rows at most** (Preferences › Browser and Timeline, beside Browser background, a percentage of the
  view's width, by default a third). A longer name is cut short. With
  **Card**, drag the card's right edge to make it wider or narrower;
  MitCad keeps the width for the next start. A name that is cut short
  shows in full in its tooltip. A collapsed Browser keeps its width, also
  after a restart, and so does the History list under it.
- **The Browser's height** follows its rows. The Browser grows as
  folders open, down to the Timeline, and only then scrolls. It shrinks
  as folders close.
- **Messages** show in a band right above the Timeline, as wide as it.
  Refer to [Messages and their history](#messages-and-their-history).
  Update and remote notices show in a card under the toolbar. MitCad does not show the remote's
  state. The project's commands are in File › Project (named after the
  project).
- **Settings** on macOS (MitCad › Settings, Cmd+,) is a window with the
  same pages as Preferences elsewhere, in the same list. Changes apply at
  once and are saved automatically. There is no OK. After each change the
  note *Changes are saved automatically* shows under the page for a few
  seconds. Typed cache budgets apply when editing finishes; arrow buttons
  apply immediately. Camera and background controls follow changes made
  through View while Settings is open. Cmd+W closes the active tool window;
  in the design window it closes the design. The background can follow
  the system's appearance.

In the Docked layout of Windows and Linux the top of the window is the
Floating layout's: the title bar row (the group of ☰, Home, File, New
Design, Open, Save, Design Properties, Print, Undo, Redo and your added
commands, then the design tabs; at the right Boost development, the Discord button, the
project and assistant indicators, the chat, Preferences, ? and the version), and under it the
toolbar panel across the window, with the workspace selector, the tabs
and the command search. Home shows the Start page, the toolbar panel is
hidden over it, and a click on the design's tab goes back to the design,
also with only one design open. The Start page's own guidance is under
its title: the hint of a new design, "Create a sketch to start
modeling…", shows only in the design itself, not at the bottom of the
Start page. A design left on the Start page while
you switched to another one shows its design again on the first click on
its tab. On a Mac, where the menus are in the
system's menu bar, the Docked toolbar starts with the same **workspace
selector**; its row of tabs starts with the Start tab and has the
quick-access group, with Undo and Redo first in it, and the command search
field at its right end. Over the Start page it keeps only its row of tabs
(with one design) or is hidden (with two or more, whose tabs lead back).

On a Mac the Docked toolbar's tabs stand in one row. When the window is
too narrow for all of them, the **Boost development** button first
shrinks to its rocket and its × (point at it for its name), and then the
last tabs fold into a **»** after the tabs in sight: click it and choose
the tab. Start and the tab you are on always stay in sight. The toolbar's
tabs elsewhere do the same when a workspace has more of them than the
window has room for, as **Simulate** has in a narrow window.

In the Docked layout the panels are docks: the Browser, the Timeline, the
Command panel and, when shown, the Projects, Configuration and Chat
panels. The Render workspace's own docks (its list, its settings and the
Shots bar) show only while that workspace is open, and only then are
they in the panels' menu. To hide a dock, click the × on its title row (it shows while the
pointer is over the row), or right-click a dock's title row and clear the
dock's name in the menu. A right-click on an empty part of the toolbar
panel opens the tabs' menu with the same panels after it. To show it again, choose it in the View menu's
Panels submenu: View › Panels › Browser, Timeline, Projects, Command or
Chat (To-dos… is there too). When you start a command with a panel
(Extrude, for example) while the Command panel is hidden, it shows again
for the command and hides again when you click OK or Cancel; if you show
or hide it yourself while the command is open, it stays as you left it.
The Configuration panel shows while the design has options
and cannot be hidden. The Command panel grows with the Text size and
Icon size, so the Sketch Palette fits it; to make it wider, drag its left
edge. MitCad remembers the width for the next start. In the Floating
layout the command card grows with the sizes the same way.

MitCad also remembers how you arranged the docks: a dock dragged to
another edge of the window, a dock made wider or taller, and a dock
floated as a window of its own, also on another monitor, are where you
left them at the next start. A floating panel whose monitor is no longer
connected, or that would lie partly off its screen, goes back into its
dock instead; the panels on the monitors still connected stay where they
are. A new window (Window › New Window, or a design opened in a window or
tab of its own) gets the same arrangement, its floating panels at the same
places, also on a second monitor: a Browser and a Command panel you keep on
a second monitor stay there for every new design. The design you work in
shows its floating panels; the floating panels of a design in another tab
are hidden, and those of a design in another window are hidden where the
active design's lie over them. Choosing that design's tab or window shows
its panels again where you left them. To go back
to the default arrangement, choose Preferences › Appearance › Restore
Default Layout: it puts the docks of every window back at once.

A floated Browser or Command panel is a window like any other, with your
system's own title bar and borders: you can resize it at its borders,
maximize it, and place it with your system's window tiling (for example
dragging it to a screen's edge, or the keyboard shortcuts and window
menu your system offers for halves and corners), also on a second
monitor. Selecting in the Browser, typing in a command's panel and the
main window's keyboard shortcuts work while it has the keyboard. To put
it back into its dock, click the float button on its title row inside
the window (it shows while the pointer is over the row), or drag that
row onto the main window; its × hides it as when docked. A panel tiled
or maximized by the system comes back at the same place at the next
start, as a normal window there.

### Messages and their history

What MitCad tells you (a step of a command, a fact, a warning, why
something failed) is a message. Each message has a level: an error, a
warning, information or a hint. An error and a warning have their icon
and their word (*Failed*, *Warning*) in their color.

In the Floating layout the messages show in the **message band** right
above the Timeline, as wide as the Timeline. The band shows the whole
text on up to two lines; the tooltip has the rest of a longer one.

- A hint or information shows for 6 seconds, a warning for 10 seconds.
  To have more time to read, set **Keep messages in the band** in
  Preferences › Appearance to **15 s (warnings 25 s)**, or to **Until
  closed**: a message then stays until you close it with **×** or a newer
  message takes its place.
- A message does not go while the pointer is over its text. Its time
  starts again when the pointer leaves.
- An error stays until you close it with **×** or start the next
  command (a command with a panel, a sketch tool, or an edit of a
  feature). An action such as Undo or a view leaves it.
- A hint does not replace an error or a warning that shows. The hint
  goes to the history.
- When a warning or an error goes away, a dimmed line with the latest
  message stays in the band's place, so the cards above the band do not
  move. Click it to open the history. A message with a button (such as
  **Update**) leaves the same line. Click the **×** at its end to remove
  the line: the band's room goes back to the view until the next message.
  **View › Message History** still lists the message, and its
  **Details…** still opens.
- A hint, information or a success (an export's confirmation, a
  command's *Done*) leaves nothing when it fades or you close it with
  **×**: the band's room goes back to the view, and the navigation bar
  moves down above the Timeline. **View › Message History** still lists
  it.
- A new or another design (New, Open, Open Recent) empties the band:
  the previous design's message, an error too, and its dimmed line go.
  The history still has them.
- A click that picks nothing, such as a click beside the edges of a
  drawing view, is a hint that fades, not an error.
- To keep hints (such as the tip that shows when you drag a sketch
  point) out of the band, clear **Show hints in the message band** in
  Preferences › Appearance; **View › Message History** still lists every
  hint, and warnings, errors and other messages still show in the band.

The **message history** lists this session's messages, the newest
first, with their time, the level's icon and the text. Click a message
about a feature (from the "n failed" summary, for example) to select
that feature on the Timeline and in the Browser. A message that ends
with **Details…** (the line of a **Send to Slicer** with warnings) opens
its details when you click it. A long history scrolls inside its panel,
the newest message at the top each time it opens. Esc or a click
elsewhere closes the history. MitCad keeps the history only while it
runs; it does not save it. **View › Message History** opens the history
in either layout, also when the band is empty or shows a message.
A message's tooltip in the history ends with its log entry number
("Log entry 12"). The debug log (**Help › Open Log Folder**) has the line
`Message log entry 12:` with the message as you read it, in the
interface language, among the log's own lines of what led to it, which
stay in English.

**Read and copy a whole message.** A message may be longer than the band,
the status bar or a line of the history. In the history, click such a
message to show all of it, and click it again to show it on one line. For
a message whose click does something else, right-click it and choose
**Show Whole Message**. The arrow keys move from message to message, and
Enter does what a click does. What you copy is always the whole message
with its level:

- **Copy Message**: right-click the message in the band, in the status bar
  or in the history. In the history, Ctrl+C copies the message you are at.
- **Copy All Messages**: right-click in the history. You get every message
  that it lists, one per line, with its time.
- **Copy File Path**: right-click a message about a file, such as the
  warning about a linked design that MitCad could not read or about a part
  that an import did not find. You get the full path of the file that
  MitCad looked for. When the message is about several files, **Copy File
  Paths** copies them one per line.

In the Docked layout the messages show in the status bar until the
next message, with the level's icon, or until another design is new or
opened. The history button at the right of the status bar opens the
same history. The right end of the status bar shows the OpenGL renderer
of the 3D view; **Help › Diagnostics** shows it in either layout.

**Warnings at the pointer.** The band and the status bar may be far from
where you work, or on another display. To see a warning where you are,
turn on **Warnings at cursor** on the Appearance page of **Tools ›
Preferences** (off by default):

- A warning, and an action that MitCad refuses because a command or a
  sketch is open (such as **Rename** from a Browser row or a Timeline
  item while you edit a sketch), then also shows in a small note beside
  the pointer that asked for it, with the same icon, word and text as in
  the band. It takes no clicks and does not take the keyboard.
- **Show for** sets how long the note stays, in milliseconds (1000 by
  default).
- **Position of warning**: **Close** puts the note as close to the
  pointer as it fits without covering it; **Auto** (the default) also
  keeps it clear of the row or item you used, so that you still see what
  you clicked. The note always stays on the display of the pointer. When
  there is no room for it there, or nothing points at where the message
  came from (a warning after a recompute that you did not start with the
  pointer), the message shows only in the band or the status bar.
- A warning shown at the pointer leaves the band its dimmed line at once.
  A refused action is an error: it stays in the band as an error does.
  The history lists every message once, as always.
- While the option is on, the context menus of the 3D view, the Browser
  and the Timeline end with **Show Warning History**. It opens a small
  list of this session's warnings and refused actions, the newest first,
  at the place you right-clicked, on that display (also for a Timeline in
  a window of its own). Drag its header to move it out of the way; Esc or
  a click elsewhere closes it. **View › Message History** still lists
  messages of every level.

### Quick access

The quick-access group holds one-click buttons for the commands you use
most. It stays on every tab, in sketch mode and while a drawing is open.
The tooltip of a button names the command and its shortcut. A command
that you cannot use now is shown dimmed, and its tooltip tells why. For
example, Save is dimmed while the design has nothing to save.

**On Windows and Linux** (the Floating and the Docked layout) the group
is the group of buttons at the left end of the title bar row, before the
design tabs. It starts with the ☰ of the menus and **Home**, which are
always there. Then, by default: **File** (the File menu), New Design,
Open, Save, Design Properties, Print, Undo and Redo. Print shows only
while there is something to print, such as an open drawing. After them
come the commands you add, in the order you added them.

- To change the order, right-click a button and choose **Move Button
  Left** or **Move Button Right**. The button moves one place. The first
  button has no Move Button Left, and the last one in sight has no Move
  Button Right. The ☰, Home and the ⋮ stay where they are.
- To take a button out, right-click it and choose **Remove from Quick
  Access**. The ☰ and Home cannot be removed.
- To add a command, right-click its toolbar button, or open the menu of
  its row in a group's menu (its ⋮, a right-click or the Menu key), or
  right-click it in the command search, and choose **Add to Quick
  Access**. It goes to the end of the group.
- The ⋮ at the end of the group opens a menu with **File Menu** and the
  commands of the File, Edit, View and Tools menus. Each item with a
  check mark is in the group; click one to add it or to take it out. A
  default button that you add back returns to its usual place.
- **Reset to Default** brings back the default buttons in their order.
- When the row is too narrow, the last buttons of the group go into the
  ⋮ menu, at its top. The ☰ and Home stay in sight, and so do the design
  tabs as far as they fit: with many designs open the first tabs leave
  the row, and the ˅ after the tabs lists every design (see [Several
  designs at once](files-and-projects.md#several-designs-at-once)).

MitCad keeps the group and its order for the next start. If you chose commands for the
group in an earlier version, they come after the default buttons the
first time you start this version. Preferences is not added there, as
the bar has its own Preferences button.

**On a Mac** the group is right after the workspace tabs, and in the
Docked layout at the right end of the toolbar's row of tabs, before the
command search field, with Undo and Redo first in it. It has New Design…,
Open…, Save, Design Properties…, Print… and Preferences… (MitCad ›
Settings… on macOS) by default, when your version of MitCad has them. The
⋮ at its end, or a right-click on the group, lists the commands of the
File, Edit, View and Tools menus and then the commands you added from the
toolbar or the search. A command you add goes to the end of the group.
When the row has no room for the group and the whole name of the
design, the group shows only its ⋮, whose menu then lists the group's
commands first.

If you do not need the commands you added, you can hide them. Choose
**Hide Quick-Access Toolbar** in the ⋮ menu, or clear **Show quick-access
toolbar** in Tools › Preferences › Appearance (MitCad › Settings… › Appearance
on macOS). On Windows and Linux only the commands you added go away; the
☰, Home and the default buttons stay. On a Mac the whole group goes away
(in its Docked layout Undo and Redo stay). To show them again, select
**Show quick-access toolbar**, or on Windows and Linux **Show Quick-Access
Toolbar** in the ⋮ menu. To find the setting, you can also search for
"quick access".

### Boost development

MitCad is free. If you want to support its development, click **Boost
development**, the pink button with a rocket at the right of the top
bar (left of the project indicator), in both layouts on Windows and
Linux. In the Docked layout of a Mac it is at the right of the toolbar's
row of tabs, after the quick-access group. It opens the MitCad page on
Ko-fi in your web browser.

The small **×** on the button hides it. To show it again, select **Show
the Boost development button** in Tools › Preferences › Appearance.
MitCad keeps your choice for the next start.

### MitCad on Discord

To ask questions, share designs and talk with other MitCad users, click
the blue button with the Discord logo right of **Boost development**, or
choose Help › **MitCad on Discord**. It opens MitCad's Discord server in
your web browser.

The small **×** on the Discord button hides it; hiding Boost development
leaves it, and hiding it leaves Boost development. To show it again,
select **Show the Discord button** in Tools › Preferences › Appearance.
MitCad keeps your choice for the next start.

### View and navigation

The mouse scheme sets how you pan, orbit and zoom. Choose it in
**Mouse mapping** on the Mouse and Trackpad tab of the Navigation page of
Tools › Preferences: a choice applies at once, and the bindings table
under it shows what each button does. The schemes are:

- Default: the middle mouse button + drag pans. Shift + the middle
  button orbits. The wheel zooms at the cursor. On Windows and Linux a
  two-finger scroll on a touchpad pans, as in the Trackpad scheme, when
  MitCad can tell the touchpad from a mouse wheel: a precision touchpad
  on Windows, a touchpad that the X11 session names as one, and the
  finger scroll of a Wayland session. A scroll it cannot tell from a
  wheel's zooms, as does a scroll with Shift, Ctrl or Alt held; a mouse
  wheel always zooms, also on a computer with both. Where your touchpad
  only zooms, drag the orientation cube's **Pan** button instead, or
  choose the Trackpad scheme.
- Alt with the left, middle or right button: orbit, pan and zoom.
- The middle button pans, and F4 + the left button orbits.
- The middle button orbits, Ctrl + the middle button pans and Shift +
  the middle button zooms.
- The right button orbits, and the middle button pans.
- **Trackpad** (the default on macOS): a two-finger scroll pans.
  Alt (Option) + scroll orbits. Shift or Ctrl (Cmd) + scroll zooms.
  Alt + left drag and the right button orbit. Shift + Alt + left drag
  and the middle button pan. A right click, or Control + click on a
  Mac, still opens the context menu.
- **Move without a click**: everything the Trackpad scheme does, and
  with every mouse button up (or one finger moved on a trackpad without
  pressing it) the keys alone move the view: Shift + moving the pointer
  pans, Alt (Option) + moving orbits, and Ctrl + Shift (Command + Shift)
  + moving up zooms in, moving down zooms out; moving sideways keeps the
  zoom. The view moves from where the pointer is as you press the keys,
  without a jump, and stops where it is when you release them, press
  another key, click, scroll, or move the pointer out of the view.
  Releasing Alt after Alt + moving the pointer navigated does not open
  the menus; Alt pressed and released alone still does.
  Moving without keys highlights what a click would select, as always,
  and Shift + click still selects. While a sketch tool draws, Shift and
  Alt keep their meaning for the tool and the pointer moves do not
  navigate, unless **Preferences › Sketch › Pause alignment hints with**
  is set to one key: then the gestures without that key navigate while
  a 2D sketch tool draws (with *Alt*, Shift pans and Ctrl + Shift zooms;
  with *Shift*, Alt orbits; see
  [Snaps and auto constraints](sketches.md#snaps-and-auto-constraints)).

After the schemes, the list has six named presets, each the default
mouse navigation of a program as its public documentation describes it.
Each shows its abbreviation and how it pans, orbits and zooms in a few
words, for example *SW (middle orbits, Ctrl pans, Shift zooms)*; a key
alone goes with the middle button. Point at one in the list for the rest
of what its buttons do. The wheel zooms in all of them, the way **Reverse the zoom
direction** sets it (also on a drawing's sheet, where a change applies at
once), and a drag that zooms comes closer as you move up.
The left button always stays for selection: where a program navigates
with the left button, the preset uses its other gesture or leaves it out.

- **SW**: the middle button orbits, Ctrl + the middle button pans and
  Shift + the middle button zooms (the same as the middle-orbit scheme
  above). A middle click on the model sets the orbit center there, as
  **Set Orbit Center Here** does. The program's roll (Alt + middle) is
  left out.
- **I**: the middle button pans, Shift + the middle button or F4 + the
  left button orbits (the same as the F4 scheme above). F2 and F3 with
  the left button are left out.
- **F**: the middle button pans, Shift + the middle button orbits and
  Ctrl + Shift + the middle button zooms. A middle double-click fits
  everything instead of showing the home view.
- **FC**: the middle button pans. Hold the middle button, press the right
  one too and drag to orbit (the program's middle + left is left out). A
  middle click centers the view on the point under the cursor.
- **BL**: the middle button orbits, Shift + the middle button pans and
  Ctrl + the middle button zooms.
- **CA**: the middle button pans. Hold the middle button, press the right
  one too and drag to orbit (the program's middle + left is left out).
  To zoom, hold the middle button, click the right one once, then drag
  up to zoom in or down to zoom out while the middle button stays down.
  A middle click centers the view on the point under the cursor and sets
  the orbit center there. A middle double-click in empty space of the 3D
  View fits everything shown, keeping the direction you look from (the
  first click still centers the view, and the fit follows); a middle
  double-click on the model shows the home view.

**Middle click accepts**, the check box beside **Mouse mapping** (off by
default, kept for the next start), makes a still middle click in the 3D
View accept what you are doing, as Enter does:

- While a command's panel is open (Extrude, Fillet and the others), the
  middle click is the panel's **OK**. When OK cannot be used yet, nothing
  is made and the panel says why, as for Enter.
- While a sketch tool draws, in a 2D or a 3D sketch, the middle click is
  Enter in that tool: it ends a Fit Point Spline or a line chain, or takes
  the value you typed. As Enter, a middle click in a tool that has nothing
  drawn yet ends the tool. It never finishes the sketch.
- With no command and no sketch tool, the middle click does what the
  mapping gives it, as before (in SW it sets the orbit center).

The click must stay still: a middle drag still pans or orbits, and keeps
the command or the tool going. A middle double-click whose first click
accepted does nothing more (no home view, no fit). The wheel and the right
button keep their meaning. With the option on, Help › Keyboard and Mouse
Overview lists the middle click among the mouse rows.

In FC and CA, a right button you press while you hold the middle one is
part of the gesture: its release opens no context menu. A right click on
its own still opens the menu. With a preset chosen, the bindings table
shows its rows; changing one makes the table **Custom**. Choosing a scheme
by its name again gives that scheme back.

In **Custom**, the bindings table has a **Pointer move** row for each set
of Shift, Ctrl and Alt, so that any of them can pan, orbit or zoom with
every button up; the row without keys is reserved for highlighting what
a click would select. **Start from** with **Move without a click** copies
the three gestures above.

To navigate with the mouse alone, without a key, set the **Left + right
drag** row of the bindings table to **Orbit**, **Pan** or **Zoom** (the
table becomes **Custom**). It is **None** in every scheme and preset.
Then hold the left and the right button together and drag: press them in
either order, as long as the first one has not started dragging yet. The
gesture ends as soon as you release either button; the button still held
then does nothing until you release it too. The gesture selects nothing,
moves no component, runs no mouse gesture and opens no context menu. A
left drag on its own still selects and moves components, a right click
on its own still opens the menu, and a drag already started with one
button stays that drag when the other one comes. The gesture does not
start on the orientation cube, with a key held, or while a sketch tool
uses the left button.

**Two-finger scroll** in the table is two fingers slid on a trackpad
(the scroll a mouse wheel does on a mouse); it is no mouse gesture. In
the Trackpad schemes, **Move without a click** and a **Custom** table,
each Two-finger scroll row does what the table says, with or without
keys; on Windows this needs a precision touchpad, which MitCad tells from
a mouse wheel. A mouse wheel zooms in every scheme, also on a computer
with both. The
short names in **Mouse mapping** and **Start from** (SW, I, F, FC, BL,
CA) are the named presets above: each entry says how it pans, orbits and
zooms, and its tooltip tells the rest.

On Linux, macOS, and Windows with a precision touchpad, the bindings table
also has a **Three-finger scroll** row: three fingers slid on the
trackpad. It is **None** in every scheme. Set it to
**Orbit** (the table becomes **Custom**) to navigate with one hand: a
pinch zooms, a two-finger scroll pans (in the Trackpad schemes, and in
the Default scheme where MitCad recognizes the touchpad) and three
fingers orbit. The three fingers use the trackpad speed and the Reverse
check boxes of the two-finger scroll, whatever keys are held. Many
desktops keep three-finger swipes for their own use (switching
workspaces, the overview); the desktop then gets them and the view does
not move, until you turn its gesture off or move it to four fingers in
the desktop's settings. Four fingers stay with the desktop.

On macOS, if a system swipe takes the gesture, open System Settings ›
Trackpad › More Gestures and move the conflicting swipe to four fingers
or turn it off. If **Three Finger Drag** is enabled in Accessibility ›
Pointer Control › Trackpad Options, macOS uses the three fingers to
drag. Choose a different dragging style to use them for navigation.

On Windows the row is shown only when a precision touchpad is attached.
Windows uses three-finger swipes for itself by default (switching apps,
the desktop), and then keeps them: the row reads **(used by Windows)** and
cannot be set. To use it, open Windows Settings › Bluetooth & devices ›
Touchpad › Three-finger gestures and set **Swipes** to **Nothing**; then
reopen Preferences. Taps and four-finger gestures stay with Windows.

In every scheme a pinch zooms about the fingers. A two-finger rotation
rolls the view (not with the Turntable orbit style). A two-finger double tap
fits everything. A two-finger orbit has a 1.3× motion gain. Pan, zoom
and mouse drags keep their own sensitivity. A two-finger orbit stops
when the fingers lift (a pan coasts on), and one taken up again at once
from the same place turns about the same center.

To turn the two-finger scroll the other way in MitCad only, and keep the
system's scroll direction for documents, use the check boxes beside
**Reverse the zoom direction** on the Navigation page's Mouse and
Trackpad tab: **Reverse horizontal pan** and **Reverse vertical pan**
each reverse one direction of the scroll pan, and **Reverse scroll
orbit** reverses the orbit with Alt or Shift + scroll. They are off by
default. Mouse drags, the wheel and a pinch keep their direction.

The mouse wheel zooms smoothly: each notch glides over a fifth of a
second instead of jumping, about the cursor when **Zoom about the
cursor** is on, and ends at the same zoom as the notches taken one by
one. Notches that come while the view glides add to the glide rather
than waiting behind it, so the view stops when the wheel stops, and a
notch the other way first takes off what is left, so the zoom turns
with the wheel. A fit, a view turn or
another camera move takes over from a glide under way; a notch that
comes right after **Fit** (F6) zooms the fitted view. Turn off
**Smooth view transitions** on the Navigation page's Mouse and Trackpad
tab, or turn on the system's reduced motion (Windows' animation
effects off, macOS's Reduce motion, the desktop's animations off on
Linux), and every notch zooms at once. A trackpad's scroll, a pinch and
the 3D mouse zoom as before.

**Smooth view transitions** (on by default) also makes the view glide to
its new place in 0.4 seconds instead of jumping: a click on the
orientation cube, a standard view, Home, Fit, Look At, and the turn to
a sketch's plane when you create or edit a sketch or click **Look At**
in the sketch palette. You see how the sketch's plane and its axes lie
in the design as the view turns to it. A click, a wheel notch, a key or
a move of the 3D mouse in the sketch while the view glides ends the
glide at the sketch's view,
and the click or key works there. Leaving the sketch puts back the view
you had at once. Turn the setting off and every one of these moves
jumps.

An orbit with the mouse or the cube goes on past the edge of the screen:
the cursor continues from the opposite edge of the same screen and the
view keeps turning, so a long orbit needs no second drag. With two
screens side by side the edge between them counts too: the cursor stays
on the screen the orbit began on. Where the system does not let an
application move the cursor (Wayland), or puts it back (some virtual
machines, remote desktops and pen tablets, and some Wayland desktops
running the app through XWayland), the orbit stops at the edge; on the
edge between two screens it goes on onto the next screen.

A drag on the orientation cube hides the pointer while you turn the
view, as if you turned the cube in your hand, and when you let go the
pointer is back on the cube where you pressed: a small turn one way and
back leaves it on the cube, not at the other edge of the screen. Where
the system does not let the application move the pointer (Wayland), or
puts it back, the pointer stays visible and the orbit stops at the edge.
Other orbits keep the pointer visible.

To roll the view with the mouse, turn on **Roll near the edge**, beside
**Orbit center** on the Navigation page's Mouse and Trackpad tab (off by
default). An orbit drag you start near the edge of the 3D view then
rolls the view about its center, the way the pointer goes round it:
start near the right edge and move down, and the view turns clockwise.
"Near the edge" is a band one fifth of the view's shorter side wide
along each edge; an orbit started inside it turns the view as before.
This works with every mouse mapping's orbit (the orbit button, F4 + left
drag, an orbit with keys and no button) and keeps the zoom and the
target. Where you started decides it for the whole drag, also when the
cursor continues from the other edge of the screen. It works with every
**Orbit style** but **Turntable (Z stays up)**, with which the setting
does nothing: the orbit keeps Z upright everywhere. A trackpad's
two-finger orbit and a drag of the orientation cube never roll; a
two-finger rotation and the cube's curved arrows still do.

**Orbit style** on the Navigation page's Mouse and Trackpad tab sets how
a mouse orbit drag (with every mouse mapping, F4 + left drag and an orbit
with keys and no button) and the trackpad's two-finger orbit turn the
view:

- **Free** (the default): the view turns by how far the pointer is from
  where the drag began: left and right about the screen's upright, up
  and down about its horizontal, as they were when you pressed. Back
  where the drag began, the view is as it was.
- **Turntable (Z stays up)**: left and right turn the view about the
  design's Z axis, up and down tilt it; Z stays upright and the view
  never rolls. Settings from before the orbit style with **Constrained
  orbit (Z stays up)** on open with this style.
- **Trackball Classic**: each move turns the view a little about the
  screen's horizontal and vertical axes as they are at that moment, as
  the classic trackball of many CAD programs does. A straight drag turns
  about the screen's axis across it; a drag round a circle leaves the
  view rolled.
- **Trackball**: the design follows the pointer on a ball in the middle
  of the view, as if you turned the ball in your hand: the point of the
  ball you grabbed stays under the pointer. Moved round outside the
  ball, the pointer rolls the view about its line of sight.
- **Rounded Arcball**: the same ball, but past its rim the turn eases
  off smoothly instead of rolling.

**Orbit speed** and **Orbit center** apply to every style. The
orientation cube's drag keeps its own turn (as Free, or with Z up with
Turntable) and the 3D mouse its own Navigation mode and **Lock horizon**.

**Orbit center** on the Navigation page of Tools › Preferences
(MitCad › Settings… on macOS) sets what an orbit turns about:

- **Model** (the default): the middle of what is shown.
- **Cursor**: the point of the model under the cursor where the orbit
  starts. Start the orbit over the part you want to look at, and that
  point stays where it is on the screen while the view turns. Over empty
  space the orbit turns about the middle of the model. A small orange
  ball shows the point while the view turns.

To turn the view about one point for a while, right-click the model
there and choose **Set Orbit Center Here**. An orange ball marks the
point. Every orbit then turns about it, whatever Orbit center says: the
mouse's and the trackpad's, a drag of the orientation cube and the arrow
keys. You can pan and zoom, for example to move the point to the side of
the screen, and the center stays. To go back, right-click anywhere in
the view and choose **Clear Orbit Center**. Opening another design
clears it too. The middle button keeps what your scheme gives it (pan or
orbit): a click of it never sets or moves the center, except in the SW
and CA presets, where a middle click on the model sets it there. A 3D
mouse keeps its own center.

**Keep zoom on cube turns and face views** on the Navigation page of
Tools › Preferences (MitCad › Settings… on macOS) sets what happens to
the zoom when you turn the view with the orientation cube (a face, an
edge or a corner) or straight onto a face with a standard face view
(Front, Back, Left, Right, Top, Bottom) or with Look At.

- Off (the default): the view fits the model, as Fit does.
- On: the view only turns, about the middle of the view, and the model
  stays as large as it was. Use it to look at the detail you work on
  close up from another side, straight or at an angle, without zooming
  and panning back. Press **Fit** (F6) when you want to see the whole
  model.

Isometric View (7) and the home view always fit. MitCad remembers the
setting.

**Anti-aliasing** in Preferences › Graphics (Settings
on macOS) sets how smoothly the 3D view draws the edges of bodies and
lines (multisampling):

- **Auto** (the default): four samples per pixel.
- **Off**: no smoothing. Edges look jagged, but the view draws fastest,
  which helps a slow graphics card on a large or high-resolution screen.
- **2x**, **4x**, **8x**: two, four or eight samples per pixel; more
  look smoother and take more of the graphics card. 8x is offered when
  the graphics driver allows eight samples; a choice above what the
  driver allows draws with the most it allows.

On Windows with Intel graphics the view always draws without smoothing,
because it made some computers freeze or show a white window. The row then
shows Off and cannot be changed (see [Diagnosing a window that does not
draw](installation.md#diagnosing-a-window-that-does-not-draw)).

Every open window's view shows a new choice at once, and Cancel puts the
old one back; OK keeps it on this computer, also for the next start. An
exported settings file does not carry it, as each computer's graphics
differ. **Restore Defaults** of the Graphics page sets Auto again.
While the environment variable `MITCAD_VIEWPORT_AA` is set it
decides instead: the row then shows its choice and cannot be changed.
The rendered view keeps its own smoothing.

**View › Camera** sets the camera's projection. MitCad remembers it, and
the same choice is **Camera** in Preferences › 3D View and in the
orientation cube's menu:

- **Orthographic** (the default): parallel lines stay parallel, and a
  part looks as large near the screen as far away. Good for measuring by
  eye and for flat views.
- **Perspective**: near parts look larger, as in a photo.
- **Perspective with Orthographic Faces**: orthographic throughout a 2D
  sketch edit, including when you orbit or use Look At. The direction rule
  resumes when you finish, cancel, or switch to 3D Sketch. Outside the 2D
  editor, this mode gives perspective except when the view looks straight
  at Top, Bottom, Front, Back, Left or Right. You get an orthographic view
  from a face of the orientation cube, a standard view, Look At on a
  parallel face, or a
  named view that looks along one. As soon as you orbit away, the view is
  in perspective again; the cube's edge and corner views are perspective.
  The model stays as large in the middle of the view at each switch.
  Outside the 2D editor, a 3D mouse movement that turns the view uses
  perspective so that its Fly and Camera modes turn as in Perspective. A
  movement that does not turn the view, such as a pan or a zoom with
  **Lock Rotation** on, keeps a face's orthographic view the whole time.
  When the mouse stops on a face, the view becomes orthographic.

A named view remembers the projection it was saved in, also Perspective
with Orthographic Faces, and going to it puts it back.

The named views are in the Browser, under **Named Views**, with Home,
Top, Front and Right. Click a named view to go to it; click it again to
go back to it after you orbit. A click with Ctrl or Shift only adds the
row to the selection, and the arrow keys only move the selection. Press
F2 or use the menu's **Rename** to rename one of the design's views.
Right-click a
named view for its menu: **Show View**, **Update with Current View**,
**Edit Named View…**, **Rename** and **Delete**. **Edit Named View…** sets
the view's direction as numbers, for example for standard drawing views
and image exports. The panel has three angles:

- **Pitch** is how far above the horizon the view looks from. 90° looks
  down from the top, -90° looks up from below.
- **Yaw** is the turn about the design's Z axis. 0° looks at the front,
  90° from the left, -90° from the right and 180° from the back. When
  Pitch is 90° or -90°, Yaw sets which way is up on the screen.
- **Roll** turns the view about the line of sight. A positive roll turns
  the model clockwise on the screen.

The panel opens with the view's own angles. The 3D view shows the view as
you change them. Yaw and Roll go from -180° to 180°, and Pitch from -90°
to 90°. A value can be an expression, as in other angle fields. OK
changes the named view in one undo step. The view keeps its center, its
distance, its zoom and its projection. Cancel puts back the view you had
before. Pitch 0°, Yaw 0°, Roll 0° is the orientation cube's Front, and
Pitch 90° its Top. A new Base View along the named view in a drawing,
and Render Image of the named view, use the new direction.

The **orientation cube** turns the view. A click on a face, an edge or
a corner of the cube turns the view there. The model is then fitted into
the part of the view the toolbar and the panels leave free. Drag the cube to orbit. The
house returns to the home view. The right button opens the cube's menu:
Home, Camera (Orthographic, Perspective, Perspective with Orthographic
Faces: the camera's projection, as in View › Camera), Cube Size (75 %, 100 %, 125 %, 150 %), Reset Cube
Position, Set Current View as Home, Reset Home, Fit.

A right-click on the house opens the same menu. To make your own home
view, turn and zoom the view as you want it, right-click the house and
choose **Set Current View as Home**; a click on the house then returns
there, and **Reset Home** in the same menu goes back to the home view of
the whole design. The design keeps its home view. From the keyboard, Tab
from the view reaches the house, and the Menu key or Shift+F10 opens its
menu.

Left of the cube, below its left arrow, are two small buttons: **Pan**
(the hand) and **Zoom** (the magnifier). Press one with the left mouse
button and drag: Pan moves the view in any direction, and Zoom zooms in as
you drag up and out as you drag down, about the middle of the part of the
view the panels leave free. The view keeps following until you let the
button go, wherever the pointer is then; a click without a drag leaves the
view where it is. They work the same in every mouse scheme, with the Pan
speed and Zoom speed set on the Navigation page, so they also help on a
touchpad that has no middle button. They grow and shrink with Cube Size
and move with the cube.

**Cube Size** makes the cube smaller or larger, with its arrows and the
house: 75 %, 100 % (the default), 125 % or 150 %. It applies at once and
MitCad remembers it. The same setting is **Size** after **Orientation
cube** on the Orientation cube row of Preferences › 3D View. It comes on top of
Interface size, which enlarges the cube with the rest of the window. In
the Floating layout the cards on the upper right move below a larger
cube.

**Label height**, after **Size** on the same row of Preferences › 3D View,
makes the names on the cube's faces (FRONT, TOP and the others) taller
without making the cube larger: 100 % (the default), 110 %, 125 % or
150 %. Only the letters' height changes; they keep their width, stay in
the middle of their faces and fit them at every cube size. At 150 % a
name is half as tall again as at 100 % and exactly as wide, so it looks
narrower rather than bigger; to make the whole cube with its names
larger, use **Size**. On a small cube (Size 75 %) the difference is a few
pixels. The view shows a new height at once, and Cancel puts the old one
back; OK keeps it, also for the next start.

In the Floating layout the cube sits below the toolbar panel at the
view's upper right, whatever the window's size. A tall Command panel or
selection details panel starts below the cube and its axes, with their X,
Y and Z letters in sight however the view is turned, and scrolls, so the
cube stays in the upper right corner; only in a window too short for that does
the panel take the room beside the cube, with the cube left of it.

To gain room on a small screen, turn on **Compact view** in Preferences ›
Appearance (off by default). It works only in the Floating
layout: **Command Search** then moves left in the toolbar panel's tab
row, and the cube with its house and arrows moves up into the panel's
upper right corner, beside the tabs; the panel leaves that corner to the
view, so clicks there reach the cube, and the Command panel and the
selection details start below the cube. The whole corner must fit right
of the tabs and above the toolbar's groups: when the tab row has no room
for Command Search beside the cube (a narrow window, a larger cube, a
tab with many groups) or the groups reach the corner, nothing moves and
the cube stays below the panel; Compact view never makes the search or
the groups smaller to make room. A wider window or a tab with fewer
groups (Assembly has fewer than Solid) often gives it the room. The
change applies at once in every window; resizing the window, changing
the tab or the cube's size moves the cube at once too. In the Docked
layout Compact view has no effect: the cube stays in the view's corner
and Command Search at the end of the tab row, and the check box's
tooltip says so. The setting is kept and applies when you switch to the
Floating layout. Compact view acts only while the cube is in its default
place, the upper right corner; with the cube elsewhere the toolbar panel
stays whole and Command Search stays at the end of the tab row.

**Hiding the cube.** Clear **Show the orientation cube** in Preferences ›
3D View (on by default) to hide the cube, for example when you turn the
view with a 3D mouse. Its whole corner goes with it: the house, the
arrows, the **Pan** and **Zoom** buttons and the handle. Clicks and the
pointer in that corner then reach the model, and nothing there takes the
keyboard. The corner takes no room: in the Floating layout the panels on
the upper right start right below the toolbar panel, Compact view does
not cut the panel's corner, and the version mark and the sketch's hints
no longer keep clear of it. The change applies at once in every window.
Without the cube the view still turns to Home with the Home key, to the
standard views with the keys 1 to 7 and View › Standard Views, and with
a 3D mouse, the mouse and the trackpad. Select the check box again to
bring the cube back at its place, size and style. The cube's own menu
has no entry to hide it, as a hidden cube could not bring itself back;
Restore Defaults on the 3D View page shows it again.

**Moving the cube.** The cube, with its house and its arrows, can be
placed anywhere in the 3D view, in both layouts:

- **Drag its handle.** Move the pointer over the cube: a small capsule
  with six dots shows at the lower right of the cube's corner. Drag it
  (the pointer shows a hand) and drop the cube where you want it. A click
  on the handle alone does nothing.
- **Hold Space and drag the cube.** While the 3D view has the keyboard
  (click in the view first) and the pointer is over the cube, hold Space
  and drag with the left button anywhere on the cube, the house or an
  arrow. While another control has the keyboard (a list, a button, a text
  field), Space stays that control's; use the handle then.
- **Use the keyboard.** With the 3D view active, press **Tab** to reach
  the cube's house, and **Tab** again to reach the handle, which shows
  with a ring around it. The **arrow keys** then move the cube a small
  step at a time, and **Delete** or **Backspace** puts it back in the
  upper right corner. **Tab** goes on to the next control; **Shift+Tab**
  goes back to the house.

A plain drag on the cube still turns the view, and a click on a face
still turns to it. While you drag, the cube snaps flush to an edge of the
view when it comes near it, and into the corner when it comes near two;
a thin line shows the edge it snaps to. **Esc** during the drag puts the
cube back where it was. Moving the cube changes no design and is no step
of Undo.

MitCad remembers the place for all windows and after a restart, as the
corner of the view nearest to the cube and the distance from that
corner's edges, so the cube stays in its corner when the window changes
size. The cube never covers a panel: in a smaller window, or when a panel
(the Browser, the Command panel, the selection details, the navigation
bar, a sketch's status) takes its place, it moves just far enough to be
clear and comes back as soon as there is room. The panels do not move for
the cube.

**Reset Cube Position** in the cube's menu, **Reset Position** after
**Size** on the Orientation cube row of Preferences › 3D View, or a double-click on
the handle puts the cube back in the upper right corner. Restore Defaults
(3D View) does too.

The cube is dark glass over a dark background and frosted light glass
over a light background. Its face names are printed on it. The edges and
corners are wide bevels between the faces, so that the edge and corner
views are easy to hit. The faces, edges and corners light up in the
accent color under the pointer. The
house is the small capsule above the upper left corner of the cube.

**A body as the orientation cube.** Right-click the cube (or the house)
and choose **Use Body as Orientation Cube…**, pick a body of the open
design in the list and click **OK** (Cancel changes nothing). The body
then takes the cube's place: it is drawn in the corner, small enough to
fit where the cube was, lined up with the design's axes and turning with
the view; a body of a moved or turned component lies as the design places
it. It has the colors of its appearances: a face with an appearance of its
own in that color, the others in the body's (gray for a body without an
appearance; textures are not drawn). It works like the cube: each part of
the body stands for the face, edge or corner of the cube that lies in the
same direction from its middle, lights up under the pointer, and a click
turns the view to that direction; a drag still orbits and a right-click
opens the same menu. The body in the corner never selects or changes
anything in the design.

The body stays the orientation cube in every design and after you restart
MitCad, until you choose **Restore Orientation Cube** in the same menu,
which brings the standard cube back in every window. While the design that
holds the body is open, the corner follows it: when you edit the body or
change its appearance, the corner shows the change. When you delete the
body, the corner keeps it as it last was. MitCad keeps its own copy of the
body on this computer; nothing is saved in your designs.

The **arrow keys** turn the view while the view has the keyboard: click
in the view first. Left and Right turn the view round to the left or
right side of the design, and Up and Down round to its top or bottom, as
the arrows of the orientation cube do, but by a step. The step is 15° by
default. Set it in **Arrow key step** on the Navigation page of Tools ›
Preferences. The view turns about the same center as a mouse orbit, and
the zoom does not change. The keys also turn the view in a sketch, except
Up while a tool of a 3D sketch that places points is active: there it
switches between On Plane and Normal ([3D sketches](sketches.md#3d-sketches)). While
the keyboard is in a value or text field, the Browser, a list, a panel or
a dialog, the arrow keys do what they always do there. To use other keys,
change **Turn View Left**, **Turn View Right**, **Turn View Up** and
**Turn View Down** in Tools › Keyboard Shortcuts.

**Turntable** (View › Turntable, and its button on the navigation bar)
turns the view on and on about the design's vertical Z axis, through the
middle of the shown bodies, as on a turntable: for example to show the
whole design while you record a tutorial. Components placed so far away
that Fit leaves them out do not move that middle. The turn starts from the
current view and keeps its zoom and projection. Click Turntable again to
stop it where it is; the button shows checked while the view turns. Any
navigation stops it too: an orbit, a pan or a zoom with the mouse, the
wheel or the trackpad, the arrow keys, a 3D mouse, the orientation cube,
Look At, Fit or another view. It also stops when the design changes or
you switch to another design or workspace. A click that only selects
leaves it turning, and so does a playback that moves the components:
Animate Joint, a joint panel's Animate, a motion study or an exploded
view played back. The view turns on while they play and when they put the
components back, and each stops only by its own controls. The turn moves only the camera: it does not change the
design and does not mark it as modified. Set how fast it turns in
**Turntable speed** on the Navigation page of Tools › Preferences: 30°
a second by default, one turn in 12 seconds. A change applies at once,
also while the view turns. Turntable has no key; to give it one, change
**Turntable** in Tools › Keyboard Shortcuts. In the Rendered visual style
the view does not render each step of the turn: it shows what it shows
while you navigate and renders again when the turn stops. For a rendered
video of a turn, use [Export Turntable](appearances-and-rendering.md#turntable-animation) with Style
Rendered.

The **Home** key shows the home view and the keys **1** to **7** the
standard views of View › Standard Views, while the view has the keyboard:
1 Front, 2 Back, 3 Left, 4 Right, 5 Top, 6 Bottom and 7 Isometric. They
work in a sketch and while a command's panel is open too. While the
keyboard is in a value field, a digit is typed into the field and Home
moves its text cursor; a number typed over the view while a value box
shows at the cursor goes into that box. To use other keys, change
**Home** and **Front View** to **Isometric View** in Tools › Keyboard
Shortcuts.

A **double-click of the middle mouse button** in the 3D view also shows
the home view, as Home does, in every mouse scheme (with the F preset it
fits everything instead; with the CA preset it fits everything when the
first click was in empty space, and shows the home view when it was on
the model). It is the middle
button alone, without Shift, Ctrl or Alt, and the mouse stays still on
both clicks: a single middle click, a middle drag and the middle button
with a key still pan, orbit or zoom as your scheme says, and moving the
mouse during the second click makes it a drag. The double-click selects
nothing and leaves the selection as it is. Help › Keyboard and Mouse
Overview lists it with the other mouse actions.

**Preferences › 3D View › Orientation cube** sets how the cube is drawn:

- **Follow the View** (the default): in the camera's projection. With a
  perspective camera the cube is drawn as with **Perspective**, as if you
  looked straight at it, and with an orthographic camera as with
  **Orthographic**. With **Perspective with Orthographic Faces** it is
  orthographic throughout a 2D sketch edit. Outside that editor it is
  orthographic at a face and uses perspective when you orbit away. With
  Anaglyph 3D on it follows the camera you go back to
  when you turn Anaglyph 3D off.
- **Orthographic**: always orthographic, so it keeps its square shape in
  the corner, also with a perspective camera.
- **Perspective**: always in a perspective of its own, as if you looked
  straight at it, also with an orthographic camera.

The cube keeps its size and place in the corner with each choice, and a
click on it turns the view to what you clicked.

**Style**, after it on the same row (the row below **Camera**), sets how
the cube looks:

- **Glass** (the default): see-through faces with a soft gradient and
  sheen, the edges and corners a shade apart from the faces.
- **Plain**: all six faces and the edges and corners in one solid neutral
  color, a light gray over a light background and a dark gray over a dark
  one, with thin lines along the faces' edges. The faces still shade with
  the light, the face under the pointer, an edge or a corner still lights
  up in the accent color, and the names, Label height, the axes and
  clicks work as with Glass.

The view shows a new style at once, and Cancel puts the old one back; OK
keeps it, also for the next start. **Size**, after it, sets
the cube's size (see the cube's menu above); the view shows a new size at
once, and Cancel puts the old one back. **Label height**, after it, makes
the names on the cube's faces taller (see above).

**View › Anaglyph 3D** shows the view in stereo for red/cyan 3D glasses
(the red filter over the left eye). It is off by default; select it
again to turn it off. While it is on, the camera is a perspective one;
when you turn it off, the camera goes back to Orthographic, Perspective
or Perspective with Orthographic Faces as it was before. Perspective
with Orthographic Faces keeps Anaglyph 3D on, as Perspective does: the
camera stays a stereo one at every direction, also at a face, until you
turn Anaglyph 3D off. Choosing **Orthographic** (View › Camera,
the cube's menu or Preferences) turns Anaglyph 3D off. Selecting,
highlights, handles and the orientation cube work as usual. The
**Rendered** visual style is not available while Anaglyph 3D is on:
turning Anaglyph 3D on leaves the rendered view. **Export Snapshot**
saves the normal perspective picture, without the red/cyan colors.
Anaglyph 3D is a user preference; it does not change the design.

Two settings in **Preferences › 3D View › Anaglyph 3D** set its depth.
The view shows a change at once:

- **Stereo depth** (1–20 %, default 5 %): how far apart the two eyes
  are. More gives more depth; too much is tiring to look at.
- **Convergence** (25–400 %, default 100 %): the distance that lies in
  the plane of the screen, in percent of the distance to the middle of
  the view. What is nearer than it stands out of the screen, and what is
  farther lies behind it.

**Preferences › 3D View › Focal length** sets how wide the perspective
camera sees, in millimeters as for a lens on 35 mm film: a short focal
length shows more around the model and makes near parts look larger; a
long one sees less and looks flatter. It has two values in one row,
each a slider with its value field, 20–70 mm:

- **Focal length** (default 29 mm, the picture of earlier versions):
  the perspective camera's.
- **Anaglyph 3D** (default 50 mm): the camera's while View › Anaglyph 3D
  is on. A longer lens than the perspective one keeps the model from
  looking rounded in stereo.

Turning Anaglyph 3D on switches to its focal length, and turning it off
switches back. The view shows a change at once, and the model stays as
large in the middle of the view: the camera moves closer or farther to
make up for the lens. Standard views, named views, Fit and a sketch's
view keep the focal length. Orthographic views and the orientation
cube's own projections do not change. Cancel in Preferences puts the
previous values back.

**Preferences › 3D View › Small circles** sets how finely the view draws
small holes, circles and arcs:

- **Adaptive** (the default): a small circle gets fewer segments, by its
  size compared with the body, but always at least 12 for a full circle,
  so that small holes still look round. Large circles are drawn as in
  Full Detail. A design with thousands of small holes has far fewer
  triangles to draw, so it opens faster and takes less memory. A face so
  long that its edges alone would take too many triangles, such as a
  thread running a hundred turns or more along a long screw, has its
  curved edges drawn the same way, so it is shaded quickly instead of
  being left unshaded.
- **Full Detail**: every circle as finely as a large one, as in earlier
  versions. Zoomed in close on a small hole, it looks smoother.

When you change it, MitCad draws the open designs again with the new
choice. It changes only what the view shows: exported meshes (STL, 3MF,
OBJ, Send to Slicer) and the model itself stay the same.

A curved face that MitCad cannot mesh as finely as the view asks is drawn
a little coarser instead of being left out. Only the view does this: an
STL, OBJ, 3MF or USDZ export stops and says that a face could not be
triangulated, and the web page and glTF give a warning.

The **File menu** keeps designs, projects and sharing apart:

- **New Design…** (Ctrl+N), **New Project…** (its Storage: Local, Git or
  MitCad Cloud), **Open…** (Ctrl+O), **Open Recent** (designs and
  projects; Recover Designs… last) and **Close** (Ctrl+W).
- **Save** (Ctrl+S), **Save As…** (a folder, a project or MitCad Cloud),
  **Revert** (drops the unsaved changes,
  [Saving and recovery](files-and-projects.md#saving-and-recovery)),
  **Save with Description…** (Ctrl+Alt+S, in a project only: it is off
  for a design in no project), **Version History…** (Ctrl+Shift+H) and
  **Design Properties…**.
- **Project** is named after the current project and its kind, for
  example **Project: Garden (MitCad Cloud)**, **Project: Bracket (Git)**
  or **Project: Rama (Local)**. The kind reads the same in the project
  indicator, the Projects panel and Project Settings. A repository with
  several remotes and none chosen is Git: choose its remote in Project
  Settings. A folder without versions is **No versions**. The submenu
  holds **Sync** (Ctrl+Alt+Y), **Open in Browser**, **Project
  Settings…** and **Close Project**. With no project
  it is **Project** with New Project… and Open… only.
  - **Sync** does what the project's kind needs. In a Git project it gets
    the remote's newer versions and sends yours (it checks for newer
    versions as it does). In a MitCad Cloud project it gets the newer
    versions others saved and uploads the saves that wait. A Local project
    has nothing to sync, so Sync is off there.
  - **Open in Browser** shows a Git project's repository on its service's
    web page, and a MitCad Cloud project's page. It is off for a Local
    project.
  - **Close Project** closes the project's designs, as Close does (it asks
    about unsaved changes), and the Projects panel no longer lists the
    project. The project stays on the disk and on the Start page.
- **Share** holds **Publish Design to MitCad Cloud…** (while MitCad Cloud
  is off, it turns it on first: you sign in in your browser), **Web Viewer…** and **Update Web Viewer**
  ([A project's viewer](outputs.md#a-projects-viewer)). The Manage tab's **Share**
  group has the same three ([The Manage tab](commands-and-shortcuts.md#the-manage-tab)).
- **Import…**, **Export…** and **Print…** (Ctrl+P). Export… also offers,
  after the model's file types, a **Snapshot of the view**, the **Timeline
  as a script** and, while a drawing is open, the drawing as **PDF**,
  **SVG**, **DXF** or **DWG** (its PDF first). Choose one of those, and the
  next window asks where the file goes.
- **Exit**.

Commands that are no longer in the File menu are still commands: the
command search finds them, and their keys work. They are Open from
Project, Open Read-Only, Open Project, Open from Git, Save to Project,
Check for Newer Versions (Sync does it), Export Snapshot, Export Timeline
as Script, Export Drawing, Get Newer Versions, Retry Uploads Now, Rights…,
Move Project to MitCad Cloud… and Open from MitCad Cloud. **Create
Drawing…** is in the drawing's Sheet group. If you changed the File menu
in an earlier version (Customize Toolbar), MitCad moves your changes to
this menu once: entries that left it go, and your own additions stay.

**The account indicator** beside the project indicator shows your MitCad
Cloud account: your name when you are signed in, **Not signed in**, or
**MitCad Cloud off**. Its menu has **Sign In to MitCad Cloud…**, **Sign Out
of MitCad Cloud** or **Turn on MitCad Cloud…**, as they apply, and **MitCad
Cloud Preferences…**. The project indicator shows a project's state: up to
date, newer versions on the remote, or saves that wait. Its menu offers
**Retry Uploads Now** only while a MitCad Cloud project's uploads fail.

The **View menu** has the standard views, **Multiple Viewports** for a 3D
sketch (see [3D sketches](sketches.md#3d-sketches)), Look At, Fit, the camera, the
display styles, the background, Grid and Snaps, and the named views. Its
**Panels** submenu shows and hides the panels: Projects, Browser,
Timeline, Command (Docked), Chat and To-dos…. A snapshot of the view and
a turntable ([Turntable animation](appearances-and-rendering.md#turntable-animation)) are types of
File › Export….
The display styles are Shaded, Shaded with Visible Edges Only, Shaded
with Hidden Edges, Shaded with Hidden Edges on Hover, Translucent,
Wireframe, Wireframe with Hidden Edges and Wireframe with Visible Edges
Only. **Shaded with Hidden Edges on Hover** draws the bodies as Shaded,
and the body under the pointer fainter in its own color with all its
edges: those in sight in the Body edge color, those behind its faces as
solid indigo lines, until the pointer leaves it or the view (to a panel
or the Browser, where a body row's hover shows its own body). Only the
face under the pointer takes the Hover color, and it is picked as in the
other styles.
**Translucent** draws every visible
body faint in its own color, as the bodies outside the active component
are drawn, so that you see how the bodies fit together and what lies
inside them, for example alongside Interference Analysis. A click takes
the edge or corner under the pointer also behind the faces, of the same
body or of another one, and the face in front where there is none; the
pointer over it highlights it first. Sketch mode picks as in the other
styles. Nothing in the design changes: hidden bodies stay hidden,
activating a component draws the others as usual, and a
transparent body is drawn at least as faint as the rest. Choose another
style and the bodies look as before, transparent ones with their own
level. Wireframe with Visible Edges Only is for clean line pictures of the
model: it draws only the edges in sight, with the faces in the
background's color hiding what lies behind them, and no dashed hidden
edges. In it and in Wireframe with Hidden Edges, the outlines of curved
faces are drawn too, such as the two sides of a cylinder seen from the
side (on solid bodies; a surface body and a body cut by Section Analysis
show their edges only). In the styles that draw the edges in sight
(Shaded with Visible Edges Only, Shaded with Hidden Edges, Wireframe with
Hidden Edges and Wireframe with Visible Edges Only), a body's faces hide the edges of the other
bodies behind them at any zoom: an edge of a stiffener behind a thin
plate stays hidden (or dashed) also when you zoom far out, until the
plate is thinner than about half a pixel on the screen. A body's own
edges stay whole on its faces; an edge of a body that touches another
body's face can look a little thinner there. In the two styles with Hidden Edges, the dashes
of the hidden edges stay where they are on the edges while you pan and
orbit, also on a component placed in an assembly; when you zoom, they are
laid again at their size on the screen once it has changed by about a
third. How those two styles draw the hidden edges is the **Hidden edge
style** setting on the 3D View page of Tools › Preferences: **Normal
Dashes** (the default), **Wide Dashes** and **Close Dashes**, whose dashes
and gaps are 15% longer or shorter than the normal ones at the same zoom,
or **Solid Line**, a continuous line in a muted indigo that stands apart
from the edges in sight and from the faces in front of it (lighter in
Wireframe with Hidden Edges on a dark background). A change shows at once
in every open window; drawings' hidden lines do not follow it. The
construction curves, such as a Curve on Face or an Offset Curve, are drawn
behind faces in the same way, moved ones too; a cosmetic weld's lines show
only in sight. While a curve is selected and **View › Selection Through
Bodies** is on, the selection's own line shows it behind the faces instead.
Named
views are stored in the design. MitCad
remembers the settings.

The edges in sight are drawn thin and blue-gray by default. If small
fillets, chamfers or edges close together are hard to tell apart, set
**Body edge color** and **Body edge width** on the 3D View page of
Tools › Preferences: click the color button to choose a darker (or any
other) color, and choose **Thin** (the default, one pixel of the screen),
**Medium** or **Thick**. Medium and Thick look equally wide on a 100 % and
a 200 % display, and stay thinner than a selected edge. They apply to
the edges in every display style that draws them: the face boundaries of
Shaded with Visible Edges Only, faces with colors of their own, the edges
in sight of the styles with Hidden Edges, the wireframe styles and a
transparent body's edges. In the wireframe styles a body whose
appearance has a color keeps its own darker color, with the chosen
width. If a body's color, darkened, is hard to see against the
background, turn on **Ignore body appearances in wireframe styles**
under the edge controls (off by default): Wireframe, Wireframe with
Hidden Edges and Wireframe with Visible Edges Only then draw every
body's edges, inner ones and the outlines of round faces included, in
the Body edge color, whatever the body's appearance or transparency.
The bodies' appearances stay as they are, and the shaded styles still
show them. While **View › Component Colors** is on, its colors still
decide the edges' colors; turning it off brings the Body edge color
back. The hidden edges, the selection and the hover keep their own
looks. While you edit a sketch, the bodies keep the default thin, lighter
edges, so that the sketch's lines stand out from them; leaving the sketch
shows the chosen edges again. A change shows at once in every open
window, MitCad remembers it, and **Restore Defaults** brings back the
default look. It changes only how the view draws: designs, drawings and
exports stay as they are.

In every display style the view draws the edges where the shape changes:
between two faces, also where they meet smoothly (a fillet and the face it
rounds), and where one face turns sharply. It does not draw a seam, the
line where a round face closes on itself (along a cylinder, rod or tube,
over a ball), nor the line between two pieces of one face on one surface,
where the surface runs on smoothly. Pieces of one face on different
surfaces keep their line: a circle swept along a line and an arc that
joins it smoothly shows the circle where its straight part (a cylinder)
turns into its curved part (a torus), on a mirrored or patterned copy as
on the original. Such a line is not highlighted under
the pointer and cannot be clicked either; the face on both sides of it can.
A profile with a sharp corner extruded as one face (a teardrop drawn as one
closed spline) keeps its line at the corner. The model keeps these edges:
a feature or an agent that names one still finds it, and a selected one is
highlighted. Pictures of the design that MitCad makes for agents leave
them out the same way, and drawings never draw a seam.

**View › Grid and Snaps › Grid Settings…** sets the spacing of the
layout grid. With **Automatic** (the default) the spacing follows the
zoom, in steps that suit the unit of the design:

- mm, cm or m: 1 or 5 times a power of ten mm. Every fifth line is a
  darker major line.
- in: 1/16, 1/8, 1/4, 1/2, 1, 2, 5, 10 in and on. Below an inch every
  fourth line is a major line, so the major lines fall on quarters,
  halves and whole inches.
- ft: the inch steps up to 10 in, then 1, 2, 5, 10 ft and on.

Type a **Fixed spacing** in the unit of the design, for example 0.25 in.
MitCad keeps it as a length, so a change of the design's unit does not
move the grid: 0.25 in shows as 6.35 mm in a design in mm. With Snap to
Grid, sketch points snap to the grid lines that the view shows.

View › Visual Style › Rendered shows the bodies path traced: refer to
[The rendered view](appearances-and-rendering.md#the-rendered-view) for the render environment, the
lights and Render Image.

To see the parts inside a body or a component, make it transparent:
**Transparent** in its context menu, in the view or in the Browser. In
the shaded styles it shows as a faint surface with its edges. A click on
one of its edges or corners selects that edge or corner; elsewhere the
click goes through it to the parts behind it. Refer to
[Browser](browser-timeline-and-parameters.md#browser).

The **navigation bar** at the bottom of the view holds the View menu's
commands you use all the time:

- **Look At** turns the view straight at the selected plane, planar
  face or sketch. A plane or a face comes out upright, as for a new sketch
  on it. In a sketch it looks at the sketch plane. It is also in
  the context menu of a planar face, a plane and a sketch: refer to [The
  context menu](commands-and-shortcuts.md#the-context-menu).
- **Fit** (F6) fits the design into the view.
- **Visual Style** opens a list of the display styles. The style in use
  is checked.
- **Layout Grid** shows or hides the grid.
- **Snap to Grid** turns grid snap in sketches on or off.
- **Edit Parameters**, after a line at the end of the bar, opens the
  parameter table in every workspace (Solid, Build, Make and the others)
  and in a sketch, so that you do not have to go to the Manage tab for
  it. Refer to [Parameters and expressions](browser-timeline-and-parameters.md#parameters-and-expressions).
  While a drawing is open, the same button is in the drawing's bar,
  after **Add Revision…**. It is the first of the commands pinned to the
  bar, and you can unpin it like the others.
- **Turntable**, after Edit Parameters, turns the view on and on about
  the design's Z axis until you click it again or move the view; it shows
  checked while the view turns. Refer to **Turntable** above. It is
  pinned to the bar too, and you can unpin it like the others; MitCad
  remembers it. To put it back, search for *turntable* in **Command
  Search** (S), right-click its result and choose **Pin to Navigation
  Bar**: it shows after your other pinned commands, which stay as they
  are.

**Your commands on the bar.** You can pin any command to the end of the
navigation bar, so that it is one click away in every workspace and in
sketches: for example **Measure** from Solid › Inspect while you work in
Build. Open the command's row menu in a group's menu (the ⋮ button at
the right of its row, a right-click on the row, or the Menu key) or
right-click a command you pinned to the toolbar, and choose **Pin to
Navigation Bar**. The command shows after the line at the end of the bar,
with its icon, its tooltip and its shortcut, and it is unavailable when
the command is. Drag a pinned command along the others to put it
elsewhere. Right-click it for **Unpin from Navigation Bar** and **Change
Keyboard Shortcut…**; the row menu has **Unpin from Navigation Bar**
too. The command search has both as well: right-click a result (or a
Recent Commands icon) for **Pin to Navigation Bar** or **Unpin from
Navigation Bar**, also for a command that has no place on the toolbar,
such as Turntable. MitCad keeps the pinned commands across sessions. Refer to
**Pinned commands** in [Commands and shortcuts](commands-and-shortcuts.md#commands-and-shortcuts) for the toolbar.

The view buttons are the View menu's own commands: a change in the bar shows in the
View menu, and a change in the View menu, by a shortcut or in the Sketch
Palette shows in the bar. Layout Grid and Snap to Grid show checked while
they are on. Hold the pointer over a button to see its command and its
shortcut.

In the Floating layout the bar is a small card at the bottom center of
the view, above the Timeline. In the Docked layout its buttons are at
the right end of the status bar, at the bottom of the window. It shows in every workspace and in sketches. While a drawing takes
the view, the bar is hidden with the other cards. To hide the bar, clear
**Show the navigation bar** on the 3D View page of Tools › Preferences.

#### Zoom to scale

**View › Zoom to Scale…** shows the design at a scale that you type, on
the screen itself: at 1:1 a 245 mm line in a sketch measures 245 mm with
a ruler held to the screen. Type the **Scale** as two numbers with a colon
between them, as in a drawing's scale field: *1:1* (the default), *2:1*
(twice the real size), *1:2* (half), *1:1.5* or *1:2,5*, or choose one
from the list, then click **OK**. The view zooms about the middle of the
part of the view that the cards leave free. It works in the 3D view and
in the sketch editor, also while a command's panel is open; the dialog
starts with the scale you chose last in the window. The command has no
key; find it in **Command Search** (S) with *zoom*, *scale*, *1:1*, *real
size* or *ruler*. In a perspective view, near things look larger and far
things smaller, so the scale holds at the target depth, the depth of the
point the view looks at in its middle. With **Show viewport size** on
(Tools › Preferences › Sketch), the size shown is then the view's size on
the screen divided by the scale.

To know how large the view is on the screen, MitCad needs the screen's
pixels per mm. It takes them from the size the system reports for the
screen, which is often not exact. The dialog says which it uses: *from
the system* or *calibrated*. For true sizes, calibrate the screen once:
click **Calibrate Screen…** in the dialog, or **Calibrate…** beside
**Screen size** on the 3D View page of Tools › Preferences. The **Screen
Calibration** dialog draws a line between two ticks; measure it with a
ruler, type the length in **Measured length** and click **OK**. MitCad
keeps one calibration for each screen (by its name and place), so a
window moved to another screen uses that screen's calibration the next
time you zoom to a scale. **Clear Calibration** goes back to the system's
size for the screen. **Restore Defaults** on the 3D View page clears
every calibration, and **Export Settings** carries them with the
preferences.

#### Mouse gestures

A mouse gesture runs a command of your choice: hold the right mouse
button, drag toward one of eight directions (right, up right, up, up
left, left, down left, down, down right) and release the button. Turn
them on with **Run commands with right-drag gestures** on the Mouse
Gestures tab of the Navigation page of Tools › Preferences, and choose a
command for each direction you want to use; the others stay at **None**.
At first every direction is None and gestures are off. Your choices are
kept for the next start.

Which drag is the gesture depends on the mouse scheme, and the tab says
it in its line under the switch:

- Where the right drag does not move the view (the default scheme and
  the others that leave the right button free), the right drag itself
  is the gesture.
- Where the right drag orbits (Right orbits, the Trackpad schemes, Move
  without a click), it still orbits, and **Ctrl + right drag** (Command
  + right drag on a Mac) is the gesture.
- Where a Custom scheme moves the view with both, there is no gesture:
  the view's own drags come first. Set one of them to None in the
  bindings table to use gestures.

Gestures work in the 3D view and in a sketch while no command, sketch
tool or 3D sketch tool is running. As soon as the drag goes farther than
a click, a guide shows around the place you pressed: each direction's
command by its name (a dot for a direction without one, dimmed when the
command cannot run now), and under the pointer the name of the command
the release will run. Release near where you pressed, press Escape or
another mouse button to run nothing. A short right click still opens the
context menu, and with gestures off the right button works as before.

#### 3D mouse

A 3D mouse (a 6-DOF device such as a SpaceMouse or a Space Navigator)
moves the view. Orbit, pan and zoom work together. The **Navigation
mode** sets what follows the cap:

- **Object** (the default): the design follows the cap. Push the cap to
  the side or lift it, and the design moves the same way. Pull the cap
  toward you, and the design comes closer; push it away to zoom out.
  Tilt, twist or roll the cap, and the design turns the same way, about
  the same center as the mouse's orbit.
- **Camera**: the camera follows the cap. Push the cap to the right, and
  the camera moves right (the design goes left). Push the cap away, and
  the camera moves forward: in perspective it moves toward the design, in
  orthographic it zooms in. Tilt or twist the cap, and the camera turns
  the same way about the orbit's center.
- **Fly**: the camera moves as in Camera mode but turns in place, as
  when you look around inside a building. In orthographic projection Fly
  works as Camera.

**Orbit center**, beside the Navigation mode, sets what the design turns
about in Object mode:

- **Model** (the default): the middle of what is shown, as described
  above.
- **Selection**: the geometry you selected, so that on a large design you
  can turn around the area you are working on. One selected point (a
  vertex, a sketch point or a construction point) is the center itself.
  For a face, an edge, a body, a component or a sketch curve, the center
  is the middle of its box; for several selected items, the middle of
  the box around all of them. An item in a component counts where the
  component is placed. When nothing selected has a place (nothing is
  selected, or only planes, axes, sketches or features), the design turns
  about the middle of what is shown, as with Model.

The center is taken when a turn of the cap begins and stays the same
until you let go of the cap, so the selected point keeps its place on
the screen during the whole motion; the next motion takes the selection
again. Camera and Fly keep their own center, so Orbit center is not
available while they are chosen. In a sketch and during a command the
selection is their input, and the design turns about the middle of what
is shown. Orbit center belongs to the 3D mouse alone; the Navigation
page's **Orbit center** for the mouse, **Set Orbit Center Here** and **Clear
Orbit Center** do not change it.

With **Lock horizon** on, Z stays upright and the view does not roll:
the roll axis does nothing. Lock horizon belongs to the 3D mouse alone;
the mouse's **Orbit style** does not change it.

In sketch mode the 3D mouse only pans and zooms, in the direction of its
Navigation mode, until you free its rotation with **Lock Rotation**
(below), unless **Lock rotation in sketches** is off. The first button fits everything and the second button goes to
the home view.

While a drawing is open, the 3D mouse pans and zooms the drawing's sheet
instead of the 3D view, which stays as it was. The sheet stays flat:
tilting or twisting the cap does nothing, unless you set that axis to pan
or zoom. The speed, the axes and their actions, the reversed directions
and the Navigation mode of the 3D Mouse tab apply:
in Object mode the sheet follows the cap (pull the cap toward you to zoom
in), in Camera and Fly mode it moves the other way. A button set to
**Fit** fits the sheet; the buttons that turn the view (Home, the
standard views, Look At) do nothing in a drawing. When you close the
drawing, the 3D mouse moves the 3D view again.

While the sheet pans or zooms (with the 3D mouse, the wheel or the
middle mouse button), it moves as one picture, so the motion stays smooth
even with shaded views; when you stop, the sheet is drawn sharp again at
its new place. A zoom of more than twice in one go, or a pan that brings
new parts of the sheet into sight, draws it again at once.

**Lock Rotation** locks and frees the 3D mouse's rotation at any time.
Give it a button of the device on the 3D Mouse tab (or find it with the
command search); the status bar says whether the rotation is now locked
or unlocked. Outside a sketch it turns **Lock rotation** on the tab on
or off. In a sketch the rotation is locked at first, so that the sketch
stays seen straight on; Lock Rotation frees it for that sketch, and you
can orbit around it while you keep editing. The next sketch starts
locked again. To keep sketches free, turn off **Lock rotation in
sketches** on the 3D Mouse tab: a sketch then starts with the rotation as
outside a sketch (free unless **Lock rotation** is on), so that you can
orbit to project a point or line from another plane without pressing
anything, and Lock Rotation locks it for that sketch. A 3D sketch always
follows **Lock rotation**. On Windows and macOS, a SpaceMouse Pro,
SpaceMouse Pro Wireless or SpaceMouse Enterprise gets its own rotation
lock key (on the Enterprise, **Rotation Toggle**) set to Lock Rotation
when it is first connected; for other devices, and on Linux, choose the
button on the tab. While the rotation is locked, tilting, twisting or
rolling the cap does nothing, but the cap still pans and zooms, and the
standard views and the other view commands still change the view; the
rotation stays locked until you toggle it off. With **Perspective with
Orthographic Faces**, a pan or a zoom that does not turn the view, as
with the rotation locked, keeps the orthographic view of a face while
you move: the view goes to perspective only once a movement turns it.

**QuickView keys of a SpaceMouse Enterprise.** When a SpaceMouse
Enterprise is first connected on Windows or macOS, its labeled view
keys get the standard views:

| Key | Tap | Hold (half a second) |
| --- | --- | --- |
| T / B | Top | Bottom |
| F / BK | Front | Back |
| R / L | Right | Left |

A tap runs its view when you let go of the key. A hold runs the
opposite view as soon as the key has been held for half a second, and
letting go then does nothing, so the tap's view never shows first. Each
view is the same as the View menu's command and the orientation cube's
face. The keys act on the design you are working in: a key that is still
held when you switch to another design or another application, or when
the device is unplugged, runs nothing. On the 3D Mouse tab these keys
are buttons 3 (T/B), 5 (R/L) and 6 (F/BK); give one another command and
it runs that command when pressed, without a hold, or set it to None.
Your own choices for these buttons are kept. Buttons 4, 7 and 8 get
Left, Bottom and Back, for a driver that sends those keys itself. Fit
and Isometric View are in the button table too. The Top, Bottom, Front,
Back, Right and Left commands also have keyboard shortcuts (Keyboard
Shortcuts lists them), with or without a 3D mouse.

The **3D Mouse** tab of Tools › Preferences › Navigation has the
settings:

- **Use a 3D mouse** turns it on or off.
- **3D mouse speed** sets how fast the view moves.
- **Navigation mode** is Object, Camera or Fly; **Orbit center** beside
  it is Model or Selection (Object mode only, above).
- For each axis of the cap, **Action** sets how it moves the view: Pan
  left and right, Pan up and down, Zoom (pull and push), Tilt forward and
  back, Spin or Roll sideways. At first each axis has the action it is
  named after. For example, set the Action of **Spin** to Pan left and
  right, and twisting the cap pans the view. Two axes with the same action
  both move the view that way, and their amounts add; an action that no
  axis has does not happen. **On** lets the axis move the view, and
  **Reverse** turns its direction around from what the Navigation mode
  does. The locks below act on the action: **Lock rotation** stops every
  axis set to tilt, spin or roll, but not a twist of the cap set to pan.
- **Lock rotation** and **Lock translation** stop all turning or all
  panning and zooming. **Lock rotation in sketches** (on by default)
  starts each 2D sketch with the rotation locked; off, a sketch starts as
  **Lock rotation** says. **Dominant axis only** uses only the axis that
  you push the most, and keeps using it until you let go of the 3D
  mouse, so that a 3D mouse that reports part of a push on other axes
  does not switch between axes during one motion; to move along another
  axis, let the cap come back to rest first. **Lock horizon** keeps Z
  upright. These work in every Navigation mode.
- **Ignore weaker axes** stops an axis that you move only a little from
  moving the view while you move another axis more: an axis moved less
  than the set share of the most moved axis does nothing. Some 3D mice
  report part of a push along one axis on the other axes too, so that
  every motion moves the view several ways at once. At the default, 50 %,
  you can still move two axes on purpose, for example pan diagonally.
  If your 3D mouse still moves the view along other axes, raise the
  share, or turn on **Dominant axis only**. **Off** uses every axis as
  the device reports it.
- With **Dominant axis only** off and **Ignore weaker axes** at **Off**,
  tilting, spinning and rolling the cap together turns the view by all
  of them at once, and a push with a turn pans and turns together. A
  blend turns the view in the same proportion as you tilt, spin and roll
  the cap: a spin a third as strong as the tilt turns the view a third as
  much, it is not damped more than the tilt. The
  3DxWare driver has a Dominant setting of its own that sends only the
  axis moved most; MitCad turns it off for itself when it connects
  through the driver. If the driver does not allow that, or still sends
  one axis at a time after you have moved the cap along several axes
  twice, the tab says so: turn off **Dominant** in the driver's settings
  for MitCad.
- The button table sets the command of each button: Fit, Home, a
  standard view, Look At, Orthographic, Perspective or Lock Rotation, or
  None. It lists buttons 1 and 2, every button that has a command or that
  you set to None, and every button you have pressed since MitCad
  started. To add another button, press it on the 3D mouse while the 3D
  Mouse tab is shown: its row appears and gets the focus, and the press
  runs nothing. You can also choose the button in the list beside
  **Ignore weaker axes** and click **Add Button**. Then choose its
  command. A row you add without choosing a command changes nothing.
  With a SpaceMouse Pro or SpaceMouse Enterprise, connected through a
  route that names the model (see below), each row also names the key:
  **Button 2 (Fit)**, **Button 13 (1)** for the numbered key 1, **Button
  27 (Rotation Toggle)**, **Button 3 (T/B)**. Each key is a button of its
  own, so you can give Rotation Toggle, Fit, the numbered keys and the
  QuickView keys their own commands in the same settings. T/B, F/BK and
  R/L keep their tap and hold while they run a standard view.
- A button that you set to None stays None: a device's defaults do not
  fill it in. A button that only shows None because a later button has a
  command does get a device's default. For example, a SpaceMouse
  Enterprise gets its QuickView views even after a SpaceMouse Pro gave
  button 27 Lock Rotation. To keep such a button empty, choose None for it
  in its list.

The tab shows whether MitCad found a 3D mouse and names the 3DxWare
route when it is in use.

- On Windows, MitCad uses the installed 3DxWare driver through SiApp
  when a driver device is available. Otherwise it reads HID through Raw
  Input. If the driver profile also sends wheel or keyboard commands,
  turn off those assignments for MitCad. While the driver runs, the tab
  says so: by default its profile sends wheel steps when you tilt the
  cap, and each step zooms the view, so that a zoom in jumps back
  smaller. In the driver's settings for MitCad, turn off **Tilt** or set
  it to send nothing.
- On Linux, MitCad tries the spacenavd socket first. If it is unavailable
  in an X11 session, MitCad can receive Magellan events from the installed
  3DxWare service. A Qt session using the native Wayland backend uses the
  spacenavd socket.
- On macOS, MitCad uses IOKit for direct HID input. If 3DxWare holds
  the device exclusively, MitCad tries the client framework installed
  with the driver. macOS library validation can block that framework in
  a hardened signed build. If the device still shows as in use, quit
  the driver and toggle **Use a 3D mouse** to reopen the device.

The device's keys have one owner: MitCad. On macOS, MitCad asks the
3DxWare driver for the device's keys, so the driver passes them to MitCad
instead of running its own action for them. On Windows, MitCad reads the
keys through SiApp or Raw Input, and the driver may run its own
assignment for a key too. In the driver's settings for MitCad, set the
view keys (T/B, F/BK, R/L), Rotation Toggle and any key that you bind on
the 3D Mouse tab to no action, not to a
keystroke, a driver view or the driver's own rotation lock. A key that
both the driver and MitCad act on would otherwise change the view twice
or lock and free the rotation at once. What each route covers:

- The QuickView tap and hold, and the default keys of a SpaceMouse Pro
  or Enterprise, need the device's model, which Raw Input, the 3DxWare
  routes and IOKit report. If a driver tells a hold from a tap itself and
  sends the held view's own key, MitCad runs that key's view (buttons 4,
  7 and 8) at once.
- On Linux, spacenavd does not name the device and numbers its buttons
  its own way: choose each button's command on the tab. A tap runs the
  button's command, and a hold does nothing more.
- MitCad does not switch the device's own Rotation Toggle light on or
  off; the status bar and the check mark of **Lock Rotation** show
  whether the rotation is locked.
- The table below shows which keys reach MitCad on each route, and
  whether a press on the 3D Mouse tab adds the key's row. A key that
  reaches MitCad as a button runs the command of its row. A key that the
  driver turns into a keystroke reaches MitCad only as that keystroke,
  and MitCad runs whatever that key or shortcut does. Give each key one
  of the two, so that a press runs one action:

  | Platform and route | Keys that reach MitCad as buttons | Key names, defaults, QuickView hold | Press on the 3D Mouse tab |
  | --- | --- | --- | --- |
  | Windows, Raw Input (no driver) | Every key of the device's report, up to button 32, while MitCad is the active application | Yes | Adds the row |
  | Windows, 3DxWare | The keys that the driver passes to MitCad; a key with its own action in the driver's settings for MitCad arrives as that action (a keystroke) or not at all | Yes | Adds the row |
  | macOS, IOKit HID (no driver) | Every key of the device's report, up to button 32, while MitCad is the active application | Yes | Adds the row |
  | macOS, 3DxWare | Every key up to button 32: MitCad takes the keys over from the driver | Yes | Adds the row |
  | Linux and the BSDs, spacenavd | Every key that spacenavd reports, numbered its own way | No: choose each button's command | Adds the row |
  | Linux, X11 with the vendor's driver | The keys that the driver sends to the design's window | No | Use the list and **Add Button**: on this route MitCad takes the keys only while a design's window has the focus |

  Keys numbered beyond 32, such as a SpaceMouse Enterprise's numbered
  keys 11 and 12, do not reach MitCad as buttons, and its V1 to V3 view
  keys are not supported yet.
  While the 3D Mouse tab waits for a press, moving the cap still moves
  the view of the design behind Preferences, except on the X11 driver
  route.
- These keys have been checked against the numbering that the
  SpaceMouse Pro uses, not yet with a SpaceMouse Enterprise on every
  route. If a key does nothing, turn on the [debug log](preferences-and-diagnostics.md#debug-log),
  press the key, and attach the log to your report: it names each
  button's number.

While you move the 3D mouse's cap, and for a moment after it comes to
rest, the mouse wheel does not zoom in the 3D view: a driver's emulated
wheel steps would otherwise zoom against the motion. This holds also
for an axis that you have switched off or locked. A wheel
turned at any other time zooms as usual.

If the view jumps or an axis moves it the wrong way, turn on the
[debug log](preferences-and-diagnostics.md#debug-log), move the cap along one axis at a time, and
attach the log to your report. After each motion the log says which
axis moved most and what the design does for it in Object mode, so you
can compare it with what you did with the cap. On Windows the Raw Input
route also logs the HID reports. Wheel steps and keys that arrive during
a motion are logged too, as they may come from the driver.

### Selection

A click selects. Ctrl or Shift adds to the selection or removes from
it. A drag from left to right selects what lies inside the window. A
drag from right to left also selects what the window crosses. While you
drag, the window shows which one you get: a solid outline while the
pointer is to the right of where you pressed, a dashed outline while it
is to the left, both in the Selection color over a faint fill. The
outline changes as soon as the pointer passes the starting point, in the
3D view, in sketch mode and on a drawing sheet alike. In a
design with components, a drag that starts on a body drags the
component, or MitCad says why it does not. Refer to
[Components](components-and-assemblies.md#components).

A click on a face picks that face, or one of its own edges or corners
near the pointer, at any zoom: an edge or face of another body that the
face hides, such as an edge or a side of a stiffener behind a thin plate,
is not picked through it, also when you zoom far out. In Wireframe, which draws no faces, the edges
behind are in sight and a click picks them. In Translucent, whose faces
are see-through, a click picks the edges and corners behind them too; to
pick a face behind another one, hold the button still for the list
described below. Once selected, such an edge
or face, and the faces of a timeline step under the pointer, stay hidden
behind the plate at every zoom where the style draws edges. Only their
faint copies show through it, on purpose: the selection's with
**View › Selection Through Bodies**, and the step's faces as a faint
x-ray with their outline in the hover color, so that you find a step
whose faces are hidden, as the pointer over a body's row in the Browser
finds a hidden body.

Your own geometry wins over an axis under it. Where a sketch curve or
point, or an edge or corner of a body, lies on an axis of the origin or on
a construction axis, the pointer highlights your own item and a click picks
it, also a construction line and also in a command's input that takes both,
such as Revolve's Axis. The same holds where you see such an item through
an origin or construction plane in front of it; beside the item a click
picks the plane. To pick the axis, click it where your own item does not
cover it, hold the button still for the list described below, or click the
axis's row in the Browser.

**Click adds to the selection in the 3D view** (Preferences › Design,
off by default) selects several items without Ctrl. While it is on, a
click adds an item to the selection, and a click on a selected item
removes it, as Ctrl+click does. A click on empty space or Esc clears the
selection, and the next click starts a new one. Ctrl+click (Command+click
on macOS) and Shift+click still add and remove. A right click on an item
that is not selected adds it, and the menu offers the commands for all
that is selected. A window, the inputs of a command panel and sketch mode
work as before; sketch mode has its own setting. Refer to
[Selection in sketch mode](sketches.md#selection-in-sketch-mode).

**Tooltips in the 3D view** never stand in the way of a click. The
tooltip of a sketch dimension or constraint, of a shown dimension, of a
measurement's value, of a to-do's pin, of the Center of Mass marker, of a
3D print check's colors and of a handle's arrow closes as soon as the
pointer leaves the item it belongs to. A click where a tooltip is still
shown goes to the view under it: one click selects the geometry there.
The tooltips of the Browser's rows likewise close when the pointer leaves
the row, and a click on the next row reaches it.

The filters of the Select group limit what you can select. Sketch mode
has its own filters. Refer to
[Selection in sketch mode](sketches.md#selection-in-sketch-mode). A selection that
you make before a command goes into the command's input.

Two rows at the top of the **Selection Filters** menu set the filters
quickly. **Unrestricted** turns every filter on. A click on a body then
still selects the face, edge or vertex under the pointer, not the whole
body. **Only** has a row for each kind: choose **Faces** there, for
example, and a click selects faces and nothing else. The filter rows
below still let you combine kinds as you like. The menu stays open while
you tick and untick its filter rows, Unrestricted and Select All
Filters, so you can set several filters at once; each change applies at
once. With the keyboard, Return, Enter or Space ticks or unticks the
highlighted row. A row of Only closes the menu, and so do Esc, a click
outside the menu and a second click on the Select group's button
(*Filters* under its icon). The same choices are
commands that you can give keys in **Tools › Keyboard Shortcuts**:
**Unrestricted Selection**, and **Select Only Bodies**, **Select Only
Faces** and so on. A command's own inputs keep their own filters.

**Select Parent** steps the selection up to what holds it. A selected
face, edge or vertex becomes its body; a body becomes the component that
holds it; a component becomes the component it is placed in, up to the
top of the design. A profile, sketch curve or sketch point becomes its
sketch, and a sketch its component. A body of a component that is placed
twice steps to the placement you picked it in. Each item steps up the
same way, and items that meet are selected once. When nothing holds the
selection any more (a body of the design itself, a component placed
directly in the design), the selection stays and the message band says it
is at the top. **Select Child** steps back down: it gives back the
selection that the last Select Parent replaced, step by step, as far as
you went up. Any other change of the selection ends that way back.

To step, turn the mouse wheel with Ctrl and Shift held (Command and Shift
on macOS) in the 3D view: up runs Select Parent, down Select Child, once
per notch. The wheel alone and the wheel with other keys still zoom, and
a trackpad's scroll keeps its own gestures. While something is selected,
the selection card has an up and a down arrow for the same two steps;
each is dimmed when there is nothing to step to. Both are also commands
in the command search, with no key of their own: give them keys in
**Tools › Keyboard Shortcuts**. They work outside commands and sketches;
a command's inputs and sketch mode keep their selection as it is, and the
selection filters stay as they are set.

**To pick a whole body or its component at once**, hold **Alt** (Option on
macOS) and click: the click selects the whole body under the pointer. Hold
**Alt+Shift** (Option+Shift) and it selects the component that holds the
body, in the placement you click; of components inside each other it takes
the innermost, and the wheel with Ctrl and Shift goes on up from there. A
body of the design itself, in no component, is selected as a body with both.
The highlight changes as soon as you press or release a key, also while the
pointer rests, and always shows what the click takes. With Ctrl (Command on
macOS) held as well, the click adds the body or component to the selection
or takes it out; Shift does not add here, it only chooses the component.

While Alt is held, MitCad looks for bodies only: a sketch curve or a plane
in front of a body is not in the way, and the selection filters are not
asked. A hidden body, and one whose **Selectable** is off, stays out of
reach. Only a click selects: where your mouse mapping orbits or pans with
Alt or Alt+Shift and the left button, a drag still does that. In **Move
without a click**, moving the pointer with Alt held still orbits, and a
click takes what is under the pointer then. After a click or a move with Alt
over the view, releasing Alt opens no menu; Alt pressed and released alone
still does.

The keys work in a command too: where the input that takes the clicks takes
bodies, Alt + click gives it the whole body, also when it would take the
face there, and where it takes components, Alt+Shift + click gives it the
component. In an input that does not take them, and in Flex, which has its
own use of Alt, a click is as without this. Sketch mode and drawings keep
their own meaning of Alt.

On Windows with several keyboard languages installed, Alt+Shift by itself
changes the language. MitCad refuses that change after an Alt+Shift + click
in the 3D view. If your language still changes, turn that shortcut off in
the Windows settings for the keyboard's input language hot keys.

MitCad highlights under the pointer what a click would select. A face
shows see-through in light blue, with its boundary drawn, so that its
shading still shows. In a command, the highlight has the color of the
command's input. An edge or a vertex shows in the same color. Geometry
in front of it hides the highlight.

Selected and highlighted edges, sketch curves and face boundaries are
drawn wider than a plain edge, so that you can see them on a body. They
are equally wide on a 100 % and a 200 % display. The **Colors** section
of **Preferences › Appearance** (MitCad › Settings… › Appearance on
macOS) has the settings that change how the selection looks. Every open window uses them when you click OK
(on macOS, at once):

- **Selection color**: the color of the selection in the view and in
  sketch mode. Click the button to choose a color. The default is the
  selection blue (#1f7aff).
- **Hover color**: the color of what the pointer is over: faces, edges,
  vertices and bodies in the view, and curves, points, constraints and
  dimensions in a sketch. Click the button to choose a color. The default
  is magenta (#e040e0), which stands apart from the selection blue and
  from the blue of unconstrained sketch curves on light and dark
  backgrounds. Changing it leaves Selection color as it is; in a command,
  the selection inputs keep their own colors under the pointer too.
- **Selected face color**: the color a
  selected face, a selected feature's faces, a profile, a plane, a body or
  a component is filled with. Their outlines, and selected edges, curves
  and points, stay in the Selection color, so you can pick a bright
  Selection color that makes edges easy to see and a quieter fill that
  does not wash out a selected body. The fill keeps the face's light and
  shadow, without shine: a selected round face still looks round, and no
  part of it turns brighter than the color you chose (the hover keeps one
  even color). Until you choose one it follows the
  Selection color (the button shows that color); **Restore Defaults** on
  the Appearance page makes it follow again.
- **Selected line width**: how wide selected and highlighted edges and
  curves are drawn. **Thin**, **Normal** (the default) or **Thick**.

In a command, the selection inputs keep their own colors. The
exception is a geometric constraint in a sketch, such as Tangent or
Parallel: the curves and points it has taken, clicked or selected before
you started it, are drawn in the Selection color, and the one under the
pointer in the Hover color, until the constraint is added or you press
Esc. Sketch Dimension's picks keep their own green. A whole body
or component picked in a command, such as the body an Extrude joins, is
tinted faintly and outlined in its input's color, so that it does not
hide the command's preview.

A selected item that a body hides still shows: its faces' boundaries,
its edges and its sketch curves are drawn faint and dashed in the
selection color through the bodies in front of them, a selected point
as a faint ball, and a selected body as a faint fill without its edges.
Thus you can see that a profile inside a body or a face on the far side
of a body is selected. The full highlight stays where nothing hides the
item, so you can still tell what is in front. A section analysis also
cuts these copies. To draw the selection as before, turn off
**View › Selection Through Bodies**; MitCad remembers the setting.

To select something that lies behind other geometry, press the left
mouse button over it and hold it still for about half a second. A list
opens beside the pointer with everything under it that the filters let
you select, nearest first, for example `Sketch1: Profile` and
`Body1: Face`. Release the button, then point at a row to highlight its
item in the view. The view draws the whole item in the hover color, also
the part that bodies hide: a hidden face shows with a lighter fill and its
outline. Click the row to select it as a click on it would:
Ctrl or Shift adds it, and in a command it goes into the command's
input. Esc or a click outside the list closes it. If the pointer moves
while you hold the button, the drag works as before. Each row shows its
whole name wherever it fits; only a name too long for the list's width or
for a narrow view is shortened in the middle.

While you edit a sketch, the same works on curves that lie on top of each
other, such as a construction line drawn along a projected edge: with no
drawing tool running, press on the place where they overlap and hold
still. The list shows each curve the selection filter lets you select,
for example `Line (projected)` and `Line (construction)`; point at a row
to highlight its curve and click the row to select that curve alone (Ctrl
or Shift adds it). A press on a single curve held still opens no list, so
you can still drag the curve after a pause. While a drawing tool runs,
its presses are the tool's.

Points that lie on top of each other work the same way: press on them and
hold still, for example where a line starts on a projected point. The
list shows each point, such as `Point (projected)` and `Line end`, and
then the curves there; click a row to select that point alone. A press on
a single point held still opens no list.

**Edit › Invert Selection** selects everything of the same kinds as the
selection that is shown and not selected, and clears what was selected.
For example, select one face of a body and invert the selection to select
all its other faces, or select a body to select every other body. It
takes only what you can see: hidden bodies and sketches, and what Isolate
hides, stay out. In sketch mode it inverts the sketch's selection within
the sketch's selection filter. In a command it inverts the picks of the
active selection input, and takes only what that input can use. With
nothing selected, it selects every shown body (in sketch mode, every
curve of the sketch). The command is also in the view's context menu. It
has no key of its own; to give it one, use **Tools › Keyboard
Shortcuts**.

The right mouse button opens the commands that fit the selection.
Refer to [The context menu](commands-and-shortcuts.md#the-context-menu).

The selection card also shows a Create row under the selection's text.
The row has up to four buttons. Each button starts its command with the
selection as its input, as the toolbar does. Extrude is always the first button when it
can take the selection. The other buttons depend on what you select:

| Selection | Buttons |
|---|---|
| Profiles | Extrude, Revolve, Sweep, Loft (two or more profiles only) |
| A planar face | Extrude, Create Sketch, Hole |
| A cylindrical face | Thread, Pulley, Gear, Bearing |
| Sketch curves or edges | Pipe |
| Bodies | Rectangular Pattern, Circular Pattern, Mirror, Combine (one body only) |
| A plane | Create Sketch |

A command is shown only when it can use all of the selection. When no
command can use it, for example a mix of a face and a profile, the row
is hidden. The Make tabs have no Create row: the card shows the selected
body's Make section there instead
([The selected body on the Make tabs](make.md#the-selected-body-on-the-make-tabs)).

When you select one or more placed components, in the browser or in the
view, the card shows a Component row instead of the Create row. Each
button works on all of the selected components, as the same entry of
their context menu does:

| Button | What it does |
|---|---|
| Copy | Copies the components. Paste places them again in this design ([Components](components-and-assemblies.md#components)) or brings in their bodies in another design |
| Move/Copy | Starts Move/Copy with the components |
| Material | Opens the Material menu for the bodies of the components. With several components, a pick asks first, once for all of them, as one component's Material menu does: when their bodies are made of different materials or a material binding drives one, the question lists the bodies it changes (**Assign to All**, **Choose Bodies…** or **Cancel**), and when a body has an appearance set by hand, whether to replace it. Under the Assembly policy, a linked component's material is set in its linked design: the menu says so, and a pick gives only the other components' bodies |
| Ground | Grounds the components. When all of them are grounded, the button is **Unground** and frees them. One step of Undo |
| Selectable | Checked while the view can pick everything in all of them, also the bodies, sketches and components inside them. Click it to turn it off for all of them, so that the view passes them by, and again to turn it back on: that makes everything inside them selectable again |

A selection that mixes components with faces, bodies or other items
shows neither row. The Make tabs have no Component row. Every button
shows its whole name: where the card is too narrow for all of them in
one row, the buttons go on two or more rows.

When the last item of the timeline is a sketch whose areas no feature
uses yet, for example right after you finish a sketch, the selection card
shows **Autoselect**. Its buttons (**Projections**, **Drawings**,
**Hybrid** and **All profiles**, each with its count) offer the sketch's
areas in groups. Nothing is selected until you click a button. A click
adds the group's areas to the selection, or takes them out when they are
already selected; **Clear selection** clears the whole selection. If you
do not want Autoselect, turn off **Show Autoselect after sketching** in
**Tools › Preferences › Sketch**. The card then leaves it out at once, in
the Floating and the Docked layout. Areas that you click in the view are
selected as before. Extrude still chooses its own start; to make it
start with no areas taken, use its **Manual Profile Selection**
([Extrude](create-features.md#extrude)).

### Command panels

A command's panel on the right shows the command's inputs. The view
shows the selections in the color of the input, and the preview
follows the inputs. Distances and angles also have handles in the view.
Rest the pointer on an arrow to see which field it changes: the field's
row in the panel is highlighted, and a tooltip beside the pointer shows
the field's name, for example **Distance** or the **Offset** under
**Start** in Extrude. If the row is in a folded section or scrolled out
of sight, the panel stays as it is and only the tooltip shows.
A press on a handle belongs to the handle: a click on it without a drag
does nothing, even where the handle is drawn over the orientation cube or
over an edge. While dragging, the blue handle follows the pointer continuously. The small
marker labeled **Snapped** and the value field show the rounded value that
will be kept on release. Dragging an Extrude's distance or start offset
also shows the extrusion at once in see-through amber with dashed edges:
a provisional shape, drawn while the exact preview of that value is still
computed, which replaces it when it is ready. The automatic operation and
the bodies it affects follow the exact preview; OK always keeps the exact
result of the last value. Dragging a handle of Move/Copy's Free Move,
Translate, Rotate (the ring about the axis) or Point to Position (an arrow
along each axis to the position) moves the bodies or components with the
pointer at once; the
exact preview is computed when you stop for a moment or release the
button, and OK keeps it. Typing a value keeps the precision you enter.
A preview that fails shows in red, and OK does not accept it. Enter is
OK, and Esc is Cancel. While you edit a feature, the timeline rolls
back to before the feature.

**Help in the panel.** Rest the pointer on a row's label or field to see
what it takes, for example Router Edge's **Radius**: the radius of the
profile's round. The **Help** button (the question mark at the right end
of the panel's title row) opens this guide in your web browser at the
command's section, for example [Router Edge](modify-features.md#router-edge); its tooltip
says which section it opens. For a command without a section of its own,
it opens the guide's start. The panel stays open, so you can read and go
on.

**Hide the preview while you pick.** Hold Ctrl (Cmd on macOS) alone to
hide a feature's preview, for example an Extrude's new bodies or a
Fillet's rounding. The view then shows the bodies as they are without
the command, or, while you edit a feature, as they are before it. The
tool and the handles are hidden too; the markers of your picks stay, and
so does the marker under the pointer that shows what a Ctrl+click there
would do. Picking still works: click faces,
edges or profiles in or out of the command's inputs, and use the
panel's fields. A click while Ctrl is down is a Ctrl+click, which adds
or removes an item as a plain click does in a command. Release Ctrl to
see the preview again, computed for the inputs as they are now. The
preview hides as soon as you press Ctrl. Another key pressed with Ctrl,
as in a shortcut such as Ctrl+Z or Ctrl+S, shows the preview again at
once, and the shortcut runs as usual. The wheel (a Ctrl+scroll zoom) and
the mouse buttons (a Ctrl + middle button pan) leave it hidden.
In a text field where you type, Ctrl does not hide the preview, so
Ctrl+A, Ctrl+C and Ctrl+V edit the text. A value field of the panel
that has the keyboard but in which you have typed nothing yet does not
count: the panel puts the keyboard there after the picks and as it
opens.

If you hold Ctrl to move the view (for example with Ctrl and a mouse
drag), turn off **Hold Ctrl to hide the preview** (Tools › Preferences ›
Design; **Hold ⌘ to hide the preview** on macOS). It is on by
default and kept for the next start. While it is off, Ctrl hides no
preview: Ctrl held alone, Ctrl with a click, a drag or the wheel all
leave the preview drawn, and a Ctrl+click still adds or removes an item
as a plain click does. A change applies the next time you press Ctrl,
also in a command that is open.

**Pick on the preview.** While the preview shows, you can click the
faces and edges it shows. A face or edge that the preview only changed
picks the face or edge of the part it comes from: for example, after a
Fillet's first two edges along the sides of a rib, the rib's foot edge
between them is shorter in the preview, and a click on it adds the foot
edge. So does an edge beside a face that the preview joined with a
face flush with it, such as the end of a plate joined level with the
side of a block: the edge picks the part's edge at the same place. The
faces and edges that the command itself makes, such as a fillet's
rounding, cannot be picked. A click on one tells you so in the
status bar, and that holding Ctrl (Cmd on macOS) shows the part's own
faces and edges to pick from.

**Click while the preview is computed.** While the preview is being
computed, the view does not highlight what is under the pointer. A
click on a face or an edge then is not lost: once the preview is ready,
the click is taken where you made it, as if you had clicked there then.
If you turn or zoom the view before the preview is ready, the click
picks nothing; click again.

**See what is picked.** A selection button shows how many items are
picked (`3 selected`), and its tooltip names them: `Body3`, `Face of
Body1`, the first ten and then how many more. The button of the input
that your next click in the view goes to is highlighted and says
`Selecting…`, with its count while it already has picks
(`Selecting… (1 selected)`); the other buttons say `Select`, `None` or
their count. Click another input's button to pick for that input
instead; when an input is full, the next one takes over. An input that takes
several items, such as Pattern on Path's Objects or a Fillet's Edges,
has a small arrow (▸) between the button and its ✕. Click it to list
the picks under the button, one row each (`1. Body1`, `2. Body2`).
Point at a row to highlight that pick in the view, in the color the
view uses for what the pointer is over, so that you can tell it apart
from the other picks of the input. To take one pick out, click its row
and then the ✕ beside the list. The arrow opens or closes the lists of
that command's panel only. Every panel opens with its lists closed,
also when you edit a feature again or restart MitCad: the panel keeps
its size, and you open a list when you need it. A pick that is gone
from the design opens the list by itself, marked `(missing)`.

**Which picks a button holds.** An item picked in two inputs is drawn
once, in the color of the first of them in the panel. Point at an
input's button to see its own picks: while the pointer stays there, the
view draws them in the color of the button's swatch, over the other
inputs' colors, and leaving the button draws them as before. A chain's
row, such as a Chain under Boundary Surface's Own Continuity, draws the
whole chain it is for.

**The bodies an operation acts on.** A Join, Cut or Intersect has a row
for the bodies it acts on: **Local Bodies** in Extrude and Revolve,
**Objects** in Sweep, Loft, the primitives, Rib, Web, Emboss and the
other solid commands, **Objects to Cut** in Hole. With no body picked
the button says `All eligible bodies`: the operation takes every body it
can, as the command decides. While a body is hidden, a new Join or
Intersect takes only the bodies that were shown when you opened the panel,
and the button says `All shown bodies` (Rib, Web and Emboss take hidden
bodies too). Click the button and pick bodies in the
view to limit the operation to them; the button then counts them (`1
selected`). The arrow (▸) beside it opens a list under this row only,
which names the picked bodies or, with none picked, says `All eligible
bodies` in gray; the lists of the other inputs, such as Profiles, stay
as they are. Click a row and the ✕ beside the list to take one body out,
or the button's own ✕ to clear them all and go back to every eligible
body. MitCad remembers whether this list is open, apart from the other
lists.

A value field takes an expression with units (`20`, `2 in`, `d1 * 2`).
The value of an expression, or an error, shows below the field; a
number, with or without its sign and unit (`-8 mm`), is its own value
and shows nothing there, so the panel does not move while you drag an
arrow past zero. Numbers take a decimal
comma or a decimal point: `1,5 mm` is `1.5 mm` and shows as `1.5 mm`.
A comma directly between two digits is a decimal comma. Any other comma
separates the arguments of a function, and `;` always does. Thus
`max(a, b)`, `max(1, 5)` and `max(1; 5)` have two arguments, but
`max(1,5)` is `max(1.5)`.

There are no thousands separators: `1,000` is 1, and `1 000` is an
error.

**Stepping a value.** In a value field of a panel, and in the value
fields of a sketch, Up and Down change a number by 1 in the unit that
the field shows: `10 mm` becomes `11 mm`, `0.5 in` becomes `1.5 in`,
`360 deg` becomes `361 deg` and a quantity of `4` becomes `5`. Hold
Shift for steps of 10, or Ctrl for steps of 0.1. On macOS, hold
Option for steps of 0.1. The mouse wheel does the same while the field
has the keyboard. Over a field that you are not editing, the wheel
scrolls the panel and does not change a value. The preview follows each
step, as it does when you type. A step down stops at the smallest value
that the field takes: a quantity stops at 1, and a size that must be
more than zero, such as a diameter or a thickness, stays above 0. A
signed value, such as an Extrude distance, can go below 0. A field that
holds an
expression or a parameter name, such as `d1 * 2`, is not stepped. The
field's tooltip shows these keys.

The small up and down arrows at the right end of these fields do the
same with the mouse: a click on the up arrow is Up, a click on the down
arrow is Down, also with Shift or Ctrl (Option on macOS). Hold an arrow
down to step again and again. The arrows show dimmed while the field
holds an expression. The boxes beside a command's handles in the 3D
view step too: click a box, then use Up, Down or the mouse wheel over
it. The view does not turn or zoom while you do so.

### Long computations

To open a large design, or to change it, can take a while. The window
continues to draw. After a moment a progress dialog shows the feature
that MitCad computes, how many features there are and the time so far.
**Cancel** (or Esc) stops the computation in a fraction of a second,
also inside a long feature. It also undoes what started the
computation: an open leaves the previous design. A command, a
parameter change, Undo or Redo leaves the design as it was.

A command's panel stays open, and OK tries again. While the progress
dialog shows, the window takes no other input.

**Generate** and **Simulate** on the Make tabs show a small card instead
of the dialog: the view still turns, pans and zooms, and everything else,
also in the design's other windows, waits ([CNC machining](make.md#cnc-machining)).

A fillet, chamfer, shell, offset, thicken, sweep, pipe, coil, loft or
Delete Face that the geometry kernel cannot finish stops too: Cancel
gives it up at once. Without Cancel, MitCad gives such a feature up
after 5 minutes. The feature then fails with "the geometry kernel did
not finish within 300 s", and the features after it are computed. Try
another size or fewer edges or faces. The environment variable
`MITCAD_KERNEL_TIME_LIMIT` sets another time in seconds (0: no limit).
