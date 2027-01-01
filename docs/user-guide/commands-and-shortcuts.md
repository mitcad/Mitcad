This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Commands and shortcuts

The shortcuts in this chapter are the defaults. You can change them in
Tools › Keyboard Shortcuts, in a shortcut set of your own (see *Shortcut
sets* below). Click a command's Shortcut cell (or select
its row and press Enter) and press the new key; Delete clears a
shortcut, and the row's right-click menu also has Reset to Default. A
shortcut can also be a sequence of up to three keys pressed one after
the other, such as G, L: press them in turn. The recording ends at the
third key or when you stop for a moment; Enter ends it at once and keeps
the keys pressed so far (G, L then Enter gives G, L), and Esc cancels it
and keeps the old key. In the 3D view G then does nothing until L
follows. The
search field filters by command or shortcut (Down goes to the first row
found), and the context list shows the keys of one context: 3D View
(outside sketches and drawings), Sketch, Command Panel (while a command's
panel is open), 3D Sketch Tool (while a 3D sketch's drawing tool is active)
or Drawing (while a drawing is open), each command as one row whose key works
in that context only. The window opens at the context you are in: 3D View,
or Sketch while a sketch is open. Choose **All Contexts** to give a command
of several contexts one key everywhere. The
selected command stays selected when you change the context. With all
contexts shown, the Context column says where each key works; commands of different contexts
can share a key: a sketch command and a model command for one, or a
drawing's command and one of the 3D view. D, for example, can start Dimension
both in a drawing and in the 3D view. A drawing's command that has the name of
another command says where it belongs: Dimension (Drawing), Line (Drafting).
A command that works in an open drawing too, such as Undo or Fit, needs a key
that neither uses. A command
that works in several contexts, such as Command Search, Undo or Extrude,
has a row with its contexts (All, or for example 3D View, Sketch) and
expands into a row per context. A key given on the command's row is its
key in every one of them; a key given on a context's row is its own
there, and the command's row then shows Varies. To make S draw a spline
in sketches, for example, give Command Search F3 in its Sketch row and S
to Fit Point Spline: S still opens the search in the 3D view. When two
commands that work in the same context get the same key, Apply and OK say so ("S
is used by both Command Search and Fit Point Spline in a sketch") and
selects the row to change. A single key that is the start of a three-key
sequence clashes too, since it would always run first and the sequence
never: E for Extrude and E, X, C for another command in the 3D view make
them say "E (Extrude) is the start of E, X, C (…) in the 3D view. Change one
of them." Saved keys that clash this way are disabled until you change
them, as other clashes are. A sequence just one key longer does not clash
(see *Shortcuts that start alike* below).

**Working with Keyboard Shortcuts open.** The window stays open while you
work in the design. **Apply** saves the shortcuts and keeps it open, so that
you can try a new key at once: click the view and press it. **OK** saves and
closes. **Cancel** and Esc drop only what you changed since you last chose
Apply. Look for a command on other toolbar tabs and in other workspaces
meanwhile: the window keeps its search, its set, the selected row and the
changes you have not saved. What you type in the window stays there and
starts no command.

To go to a command's row, hold Ctrl (Cmd on macOS) and click its toolbar
button or its row in a menu. The command does not start; Keyboard Shortcuts
opens at it, or comes to the front if it is open already, also when a filter
or a folded heading hid the row and for a command that is unavailable now.
Then press Enter and the new key. **Change Keyboard Shortcut…** in the
right-click menu of a button or a menu row does the same.

Each design's window has its own Keyboard Shortcuts, and it goes and comes
with the design's tab. What you save in one shows in the others too, beside
the changes you have not saved there. When both changed the same command,
MitCad asks before it replaces the other window's key. If you close a design
while its Keyboard Shortcuts has changes, MitCad asks whether to save them.

**Finding commands in Keyboard Shortcuts.** Four controls arrange the
list, and MitCad remembers them for the next time you open the window:

- **Command** (the column's header) sorts the commands: click it for A to
  Z, again for Z to A, and once more for the original order. From the
  keyboard, press Tab until the header has a frame around it (it comes
  after **Remember expanded rows**), then press Space for each next order.
- **Group by toolbar** lists the commands under the toolbar's tabs and
  groups, such as *Sketch › Create*, and the commands on no tab under
  **General**. The headings fold and unfold; the tab you are on is open
  when the window opens. A sorted list sorts the headings too.
- **Remember expanded rows** opens the window with the same tabs, groups and
  commands expanded and collapsed as you left them, also in another design
  and after a restart. Check it when the list is as you like it; what you
  expand or collapse later is remembered too, whether you choose OK or
  Cancel. A search or a conflict still opens the rows it finds, for that time
  only. Clear the check box to forget the arrangement: the next time the
  window opens with the tab you are on expanded.
- The list beside the contexts shows **All Commands**, only those **With
  Shortcuts** (what you can press now), or only those **Without
  Shortcuts** (what you can still give a key).

The search, the context, this list and Only conflicting shortcuts work
together: a command is listed when it matches all of them. To open the
window with one click, pin it to the navigation bar: press S, type
*keyboard*, right-click **Keyboard Shortcuts…** and choose **Pin to
Navigation Bar**.

**Shortcut sets.** Keep several sets of shortcuts and switch between them,
for example one for a full keyboard and one for a laptop. **Shortcut set**
at the top of Keyboard Shortcuts lists them. Choose one and the rows show
its keys; Apply or OK puts it to use at once in the shortcuts, the menus, the
tooltips and the Keyboard and Mouse Overview, and MitCad starts with it
from then on. **MitCad Default** has the built-in shortcuts and never
changes. To make a set of your own, choose the set to start from, choose
**Save As…** beside the list and type a name that no other set has. The
new set has the keys shown, the changes you have not saved yet included.
If you change a key in MitCad Default, MitCad asks for the name of a new
set first; Cancel leaves the key as it was.

You can go from set to set and change keys in each before you click Apply or
OK, which save them all. When a changed set has a conflict, they show that set
with the row to change and save nothing until you have put it right.
Cancel leaves every set and the keys in use as you last saved them. Restore Defaults
gives the set shown the built-in keys; the other sets keep theirs. If you
had changed shortcuts before MitCad had sets, they still work and are the
set **Custom**.

The sets stay on this computer. Preferences › Export Settings… and
[settings sync](preferences-and-diagnostics.md#settings-sync) carry the keys
in use, not the sets or their names. Keys that you import, or that come
from your other computers, show as a set of their own, **Imported** or
**Synced**, which you can change as any other, unless you have a set with
just those keys. None of your sets is replaced. A shortcut that your
organization has locked reads (locked) and is the same with every set.

**Finding and fixing conflicting shortcuts.** When saved keys clash (a
key you gave a command before a newer default took the same key, for
example), the key you saved is disabled until you change one of them;
when both are keys you saved, both are disabled. The command still works
from its menus. Keyboard Shortcuts lists the conflicts above the
commands, and **Only conflicting shortcuts** under the search shows
just the rows whose key clashes. Each such row shows its key in red with
an error icon, and its tooltip (also read by screen readers) says what
clashes: "A is used by both Hide/Show Constraints and Dimensions and
Origins in a sketch. Change one of them." The marks go as soon as you
change or clear one of the two keys, and Apply or OK saves the change. Press a
disabled key where it does nothing (A in the 3D view, for example), and
the message band says which keys clash, with **Open Keyboard Shortcuts**:
it opens the window on that key's conflicts in the context where they
meet. Nothing is said while you type in a field, while the keys started
so far are only the start of a disabled sequence, or when the key runs
another command.

**Shortcuts that start alike.** A shortcut may be the start of one that is
one key longer in the same context. In a sketch, for example, D for Sketch
Dimension beside D, F for Sketch Fillet, or G, R for 2-Point Rectangle
beside G, R, R for 2-Point Rounded Rectangle. After D MitCad then waits a
moment, about a second, the same pause that ends a recording. Press F
within it for Sketch Fillet; pause, and Sketch Dimension starts. Another
key within the pause starts Sketch Dimension at once and then does what it
does on its own; Esc starts neither. Holding D down starts Sketch
Dimension once. G, R waits for the third key in the same way. The pause
applies only where the longer command can run now: when the longer
sequence belongs to a command of another context (G, R in the 3D view,
G, R, R in a sketch), or no command has one, the shorter shortcut runs at
once. In a drawing D is Dimension: you can give D, F to Fillet, D, C to
Chamfer and D, S to Shell beside it, also with D for the Dimension of the 3D
view, and D in an open drawing still starts the drawing's Dimension at once.
Every other key and sequence runs at once when you
complete it, as before. Keys you have started are given up
when you leave the sketch, open or close a command's panel, click into a
text field, or go to another window or design.

**Shortcuts with a non-Latin keyboard layout.** Shortcuts are stored and
shown with the keys of the English layout (G, R, Ctrl+Z). With a layout
whose letters are not Latin, such as Russian, Ukrainian, Greek or Hebrew,
a key that types such a letter works as the English key at the same
place on the keyboard: the key printed G starts G, R and G, R, R in a
sketch, waits after G, R as described above, and the key printed L
starts Line. A command's own keys work the same way (F over the view
flips a connector), and a disabled key's message names the English key.
A key works by its place only when no shortcut has the letter it types.
Text and value fields, renames and the formula editor still type the
letters of your layout. Latin layouts (English, French AZERTY, German
QWERTZ, Dvorak and others) keep matching shortcuts by the letter a key
types, as before: on AZERTY the key that types A is A. If a key of your
layout does not work at its place, start MitCad with the environment
variable `MITCAD_LOG_KEYS=1` and press that key: the log (**Help › Open
Log Folder**) then has a line
`Key of another script: …` with the codes your system gives the key and
the English key MitCad took it for; include that line in your report.

A single key that starts
a three-key sequence (E and E, X, C) and the same keys twice still
clash, as do keys that start with a reserved key. The keys that cannot be changed are listed
in gray and marked (reserved): Ctrl+F under Search Timeline, and Enter
for OK, Esc for Cancel, Alt+Enter for OK and Share with AI and the
others after the commands. A command
cannot take them ("Ctrl+F is reserved for Search Timeline"). Ctrl+F, F2
(Rename) and Delete work while the Browser or the timeline has the
keyboard focus. Ctrl+C, Ctrl+X and Ctrl+V are reserved in the design and
in command panels. In the design Ctrl+C and Ctrl+V copy and paste the
selected components and bodies, or one selected sketch; in a sketch the three are Copy, Cut and
Paste of sketch geometry. In a text field they always work on its text.
Help › Keyboard and Mouse Overview lists all
shortcuts, your own keys and sequences included. Its **Save as PDF…**
saves the rows shown (all of them, or those its search leaves) as a
cheat sheet to print, `MitCad keyboard shortcuts.pdf` in your export
folder: under the title, the mouse scheme, the search when there is one
and the date, the rows by group (each under its tab and group as the
toolbar shows them, *Solid › Create*)
in the two columns Keys or mouse and Does, on A4 or Letter in portrait
(the paper File › Print… last used when it is one of them, otherwise the
one of your region). **Print…** prints the same pages. Commands without a
shortcut are in command search (S) and in the menus of the groups.
Preferences › Export Settings… carries the keys in use, sequences included.

**Command search.** Type a few letters of a command's name, of its English
name in another language, or of a keyword; Enter runs the selected command.
The better matches come first, and among equally good ones the commands
that can run now, then the commands you ran last (from a key, the toolbar,
a menu or the search; MitCad remembers the last ten), then by name: after
you have used Center Rectangle, "center" in a sketch selects it. Words separated by spaces are also matched one by one,
in any order, after the matches of the whole text: "rectangle center"
finds Center Rectangle, and in a language that writes the name as one
word, its parts typed apart find it too. When the best matches are sketch tools and no sketch is
open, a row above them says how to open one ("Open a sketch first: Create
Sketch (Alt+S)") and nothing is selected, so Enter does not start a weaker
match; in a sketch, the commands that need the sketch finished say so the
same way.

Each row shows the command's name in full, then where the command sits
in the toolbar or the menus, then its shortcut. A place that does not fit
ends with "…"; hover over it for the whole place. To make the popup wider
or narrower, drag its right edge; the width is kept for the next time you
open the search or Recent Commands, and a double-click on the edge gives
the default width back.

**Recent Commands (R).** Press R in the 3D view for two rows of icons
above the search field: **Pinned**, the commands you pinned, and
**Recent**, the last commands you started that are not pinned (up to
20), five icons to a row. Each section keeps room for two rows, so the
window keeps its size; an empty one says how it fills, and more than two
rows scroll. Under the search field the list shows your recent commands
until you type. The window's header has its title, **Recent Commands**,
the dots to move it, **Keep visible** and a Close button at its right
end.
Click an icon to start its command; its tooltip gives the command's name
and where it sits, for example *Extrude (Solid › Create)*, and a dimmed
icon says why its command cannot run now. To pin a command without
running it, right-click its icon in Recent, or type a few letters and
right-click its row, and choose **Pin to Recent Commands**; **Unpin from
Recent Commands** takes it out again, and a command still among your
last 20 shows in Recent again. Drag a pinned icon to another place, or
move it with Ctrl+Left and Ctrl+Right; your pins and their order are
kept after a restart and go with Export Settings (with the other pins).
The list next to Recent orders it **Newest first** (the default) or
**Most used**: the commands you started most often since this version
first, the newer first among equals. With the keyboard: the field has
the keyboard when the popup opens, Tab goes to Pinned and then Recent,
the arrow keys move between the icons (a frame marks the one the keys
are on), Enter starts one, the Menu key (Shift+F10) opens its menu and
Esc closes the popup. Typing lists the matching commands under the field
instead of the recent ones.

**Recent Commands in a sketch (Ctrl+R).** Ctrl+R (Cmd+R on macOS) opens
Recent Commands everywhere, in a 2D or 3D sketch too, where R stays
2-Point Rectangle; in the 3D view and over a command's panel R opens it
as well. In a sketch, and over the panel of a sketch command, Recent
lists the sketch tools you started last in sketches (Finish Sketch is
left out), kept apart from the commands you start outside sketches,
which come back when the sketch is finished. Pinned shows your pins as
everywhere; a pinned command that cannot run in the sketch is dimmed and
its tooltip says why. The view's right-click menu offers Recent Commands
in a sketch too.

**Pinned commands.** A command you use often can be pinned to the
toolbar, so that you need not look for it in a group's menu. In a group's
menu (Create, Modify, …, also in their submenus) each command's row shows
a ⋮ button at its right while the pointer is on the row; click it, or
right-click the row, or choose the row with the arrow keys and press the
Menu key (Shift+F10). Its menu has **Pin to Toolbar**, **Pin to
Navigation Bar** (the navigation bar in [View and navigation](the-window.md#view-and-navigation)) and
**Change Keyboard Shortcut…**, which opens Tools › Keyboard Shortcuts at
that command (press Enter and the new key), and last **Add to Quick
Access** (see [Quick access](the-window.md#quick-access)). A right-click on a toolbar
button opens the same menu. A command you pin shows as a
button in its own group, after the group's own buttons: Draft pinned from
the Modify menu is a button in the Modify group, Sweep a button in the
Create group. The group's menu still lists the command. The pinned
buttons of a group are in the order you pinned them; drag one along them
to put it elsewhere. A command that already has a button in its group
cannot be pinned again (its **Pin to Toolbar** is unavailable). To unpin
a command, choose **Unpin from Toolbar** in its row's menu or right-click
its pinned button. A command shown in more than one group (the row
menu's **Also Show in Group…**) is pinned in each group on its own: Pin to
Toolbar and Unpin from Toolbar act on the group whose menu or button you
opened them from. **Also Show in Group…** of a pinned command pins it in
the new group as well and keeps its pin where it was; of an unpinned one,
it adds it to the group's menu only. **Move to Group…** takes the pin
along, and **Remove from This Group** takes that group's pin away. The pins are kept across sessions; commands pinned in
an earlier version of MitCad, which showed them in a separate Pinned
group, now show in their own groups. In a narrow window the groups fold
to their names from the right, Create last; before a group folds, the
buttons you pinned in it go first, the last one first, so that pinning a
command never hides its group's own buttons. A folded pinned command is
still in the group's menu.

**Tabs and the toolbar's buttons.** Right-click a tab, or an empty part of
the toolbar panel (the free room in the row of tabs, or around and between
the groups), or click the **+**
after the last tab: the menu lists Solid, Surface, Mesh, Sheet Parts, Assembly, Build,
Make and Manage with ticks. Clear a tick to hide a tab you do not use (a
user who never makes surfaces hides Surface), and tick it again to bring
it back; every tab is shown at first, and Start and the tabs of a sketch
or a drawing are always there. **Customize Toolbar…** in the same menu
(and in each command row's menu, after Change Keyboard Shortcut…) lists
every command of the tab under its group, each with a check box: ticked,
the command has a button on the toolbar; clear the tick to take a button
away, tick it to give a command one. In a submenu one command is the
button (Rectangles shows the one ticked); with none ticked the submenu
is a button that opens its menu. Clear **Show Lines button** (each such
submenu has one above its commands) to take the submenu off the toolbar
altogether: its commands stay in the group's menu (Create › Lines), and
ticking it again brings the button back as it was. A **Show … group** tick above
each group's commands shows or hides the whole group: on the Solid tab,
clear **Show Assemble group** if you build assemblies only on the
Assembly tab. **Reset Toolbar** puts the tab
back as MitCad has it: its buttons, the commands you moved or added, the
groups you hid, the buttons you moved left or right and your pins on that
tab (it is available as soon as one of them differs from MitCad's, in the
menus and in Customize Toolbar… alike); the other tabs, the menus and the
hidden tabs stay. It asks first, as Undo
does not bring the changes back: choose **Reset**, or Cancel to keep them.
MitCad keeps the hidden tabs and the toolbar's changes with the rest of
your layout (Preferences › Appearance › Restore Default Layout undoes them
all).

**Removing a group's buttons and moving groups.** Right-click a button
of a group (Revolve in Create, say), or open its row's menu in the
group's menu, and choose **Remove from Toolbar**: the button goes, and
the command stays in the group's menu, where its row's menu then offers
**Show on Toolbar** to bring it back. A button's right-click menu opens
also while its command is unavailable (Revolve in an empty design).
Right-click a group's name for its own menu:
**Show on Toolbar ▸** lists the buttons you removed from that
group, or, when there is only one, the menu itself has for example **Show
Revolve on Toolbar** (on macOS this is the way back, as the group menus there have no
row menus), and **Move Group Left** and **Move Group Right** move the
group among the tab's groups: to have Inspect right after Modify on the
Solid tab, right-click Inspect's name and choose Move Group Left until it
is there. The menu bar keeps its order, and in a narrow window the groups
still collapse in their usual turn (by group, not by where you moved
them): a group you moved to the left collapses as early as before, and
Create stays the last. A group whose buttons are all removed
still shows its name, which opens its menu; a submenu whose button you
removed (Pattern, for example) shows as a button that opens the submenu.
The Select group's filters are not commands and stay. Removed buttons
and the groups' order are kept across sessions with the rest of your
layout, go with Preferences › Export Settings and Import Settings, and
**Reset Toolbar** of the tab or Restore Default Layout brings them back
as MitCad has them.

**Reordering a group's buttons.** Right-click a button and choose **Move
Button Left** or **Move Button Right** to move it one place among its
group's buttons: to have Arc right beside Line in a sketch's Create
group, right-click Arc and choose Move Button Left until it is there. A
split button (Line with its arrow) moves with its whole menu, and a
pinned button moves like the others. The first button has no Move Button
Left and the last no Move Button Right. A command you move or copy into
another group (Move to Group…, Also Show in Group…) or pin there gets its
button at the group's end; move it left from there to where you want it.
The group's menu keeps its order. The order is kept across sessions with
the rest of your layout; Reset This Group, Reset Toolbar or Restore
Default Layout gives the usual order back.

**Resetting one group.** To undo your changes to one group and keep
those of the others, right-click the group's name or any of its buttons
and choose **Reset This Group** (it is unavailable while the group has no
changes and no pins), then **Reset** in the question that follows; Cancel
keeps your changes.
The group gets back the commands, buttons and submenu buttons MitCad
gives it, and your pins in it are cleared; it stays where you moved it
among the tab's groups, and every other group keeps its changes and pins.
A command you moved between this group and another one is reset only
in this group: one you moved out of it is back in it and stays in the
group you moved it to as well, and one you moved into it from another
group leaves this group and stays out of the group it came from (you
reach it through the command search, or add it there again). Resetting
Sketch › Create, for example, leaves your changes to Sketch › Constraints
as they are. **Reset Toolbar** still resets the whole tab.

### Shortcuts

| Command | Key | Action |
|---|---|---|
| Command Search | S | Find a command by its name or by a keyword; each result shows where the command sits on the toolbar or in the menu bar |
| Recent Commands | Ctrl+R (Cmd+R on macOS); R outside sketches | Everywhere, in sketches too: your pinned commands and the last 20 commands you started (in a sketch the sketch tools you started last in sketches), as icons above the Command Search field (see Recent Commands and Recent Commands in a sketch above). Type to narrow the list: the recent commands that match come first, then the other commands Command Search finds. Drag the dots at its upper left, or its title, to move it anywhere, onto another display too (double-click them to center it again; with Keep visible on, MitCad run natively on Wayland hands the drag to the desktop, which places the window, and the double-click and the arrow keys then do not move it). Check **Keep visible** to keep it open while you work: the commands you run from it start in the design and it stays; clear the check box to close it after use again. Its Close button at the header's right end closes it. In a sketch R stays 2-Point Rectangle (Ctrl+R opens Recent Commands there), and a text or value field types the letter R |
| New Design, Open, Close | Ctrl+N, Ctrl+O, Ctrl+W | New Design makes a new design. In the current project, which the Projects panel names, the design belongs to that project ([Versions](files-and-projects.md#versions)). Outside projects it is an untitled design. Open opens a design, or imports a file as a new design. Close closes the design |
| New Project | | In the File menu, beside New Design. Make a Local, Git or MitCad Cloud project ([Versions](files-and-projects.md#versions)) |
| Project Settings, Close Project | | In File › Project (named after the current project). Configure the project, or close its designs ([The window](the-window.md#the-window)) |
| Projects | | Show or hide the Projects panel ([Versions](files-and-projects.md#versions)) |
| Save, Save As | Ctrl+S, Ctrl+Shift+S | Save a `.mitcad` design. In a project, Save also saves a version |
| Revert | | In the File menu. Drop the unsaved changes and open the design as you last saved it ([Saving and recovery](files-and-projects.md#saving-and-recovery)) |
| Save to Project | | Save the design in a project, as Save As does ([Versions](files-and-projects.md#versions)); by the command search |
| Save with Description | Ctrl+Alt+S | Save, and record a version with a description that you write |
| Version History | Ctrl+Shift+H | Show the versions of the design. Compare, open or restore a version, save a copy of it, or mark it as a release |
| Sync | Ctrl+Alt+Y | In File › Project. A Git project: get the newer versions of the remote and send your versions. A MitCad Cloud project: get the newer versions and upload the saves that wait. Off in a Local project |
| Print | Ctrl+P | Print the open drawing, the open sketch at 1:1 or fitted to a page, or the Cut List or Bill of Materials window ([Printing](outputs.md#printing)) |
| Undo, Redo | Ctrl+Z, Ctrl+Y | Undo or redo. This includes a dimension change and a drag of the timeline marker |
| Fit | F6 | Fit the design to the view. If something is selected, Fit shows the selection. If some bodies are isolated, Fit shows only the isolated bodies. Components placed so far away that the rest would be too small to see are left out; select one and use Fit to see it |
| Zoom to Scale… | | In the View menu: show the design at a typed scale on the screen, 1:1 at real size, from the screen's calibration or the size the system reports. No key until you give it one in Tools › Keyboard Shortcuts ([Zoom to scale](the-window.md#zoom-to-scale)) |
| Full Screen | F11 | In the View menu: show the window over the whole screen without its frame and the desktop's bars, and back as it was. On a Mac the system's ⌃⌘F instead. If another command has F11 as a key you gave it, it keeps it and Full Screen has none ([The window](the-window.md#the-window)) |
| Switch to Design, Switch to Simulate, Switch to Make, Switch to Render, Switch to Drawing | | Change the workspace as the workspace selector does: the tab you used last there, the Rendered view for Render, the design's drawing or Create Drawing for Drawing. Unavailable while you edit a sketch, on the Start page and for a workspace whose tabs are all hidden. No key until you give them one in Tools › Keyboard Shortcuts ([Layouts](the-window.md#layouts)) |
| Quick Snapshot | Ctrl+Alt+E (Cmd+Option+E on macOS) | In the View menu: save the view as it is, at its own size, as the next numbered image in the folder of the design (`Bracket_001.png`, `Bracket_002.png`, …), without a dialog, in every workspace; with a drawing open, its sheet as shown. On Windows AltGr+E is the same key: while you type in a text field it types its character (€ on many keyboards) and saves no picture. Preferences › Files and Saving › Quick Snapshot format chooses PNG or JPEG ([Inspect: Measure, Annotations and Section Analysis](modify-features.md#inspect-measure-annotations-and-section-analysis)) |
| OK, Cancel | Enter, Esc | Accept or cancel a command. Esc also clears the selection |
| OK and Share with AI | Alt+Enter (Option+Return on macOS) | In the Add To-do panel and in its line in the view: add the to-do and let the AI assistants on this computer read it, with its images ([Instructions for AI assistants and what they may read](work-with-an-agent-through-comments.md#instructions-for-ai-assistants-and-what-they-may-read)) |
| Repeat | Enter | With no command running and outside sketches, start the last command again, as Repeat in the context menu does. Its panel starts with the settings of that command's last OK (the appearance, operation, distance and so on); only the selections are empty. Not while you type in a field, rename a row or work in a list: there Enter keeps its own meaning. Repeat also has a row of its own in Tools › Keyboard Shortcuts, with no key (search for "last command" to find it): give it another key there, Space for example, in the 3D View and Sketch contexts. That key repeats the last command of what you are working in: in the 3D view the last model command you started (Extrude, Create Sketch and so on; not view, file, selection commands, Undo or Redo); in a sketch the last sketch tool or sketch command with a panel, once its tool has ended; in an open drawing the last drawing tool you started, such as Dimension, never a model command, so the drawing stays open. A field, a list, a check box or a button with the focus still gets the key as before. Enter repeats only in the 3D view |
| Hide/Show | V | Outside sketches: hide the selected bodies, components, sketches, construction geometry, joint origins and any other Browser rows with an eye. When the first of them is hidden, show them all. One Undo step undoes it ([Browser](browser-timeline-and-parameters.md#browser)) |
| Transparent | Ctrl+T (Cmd+T on macOS) | Outside sketches: make the selected bodies and components transparent, in the view or in the Browser. When all of them are transparent, make them opaque. One Undo step undoes it. If another command has this key as a key you gave it, it keeps it and Transparent has none ([Browser](browser-timeline-and-parameters.md#browser)) |
| Isolate, Unisolate | | Outside sketches: show only the selected bodies and components, or everything again. No key until you give them one in Tools › Keyboard Shortcuts ([Browser](browser-timeline-and-parameters.md#browser)) |
| Open Linked Design | | Outside sketches: open the linked design of the selected component, or of a body of it, in a tab of its own. No key until you give it one in Tools › Keyboard Shortcuts ([Components and assemblies](components-and-assemblies.md#components-and-assemblies)) |
| Invert Visibility | | Outside sketches: show the hidden bodies and components of the active component and hide the shown ones. Use it again to get back exactly what was shown before. No key until you give it one in Tools › Keyboard Shortcuts ([Browser](browser-timeline-and-parameters.md#browser)) |
| Unrestricted Selection, Select Only Bodies, Select Only Faces, … | | Outside sketches: let a click select every kind, or one kind only, as the Selection Filters menu's Unrestricted and Only rows do. No key until you give them one in Tools › Keyboard Shortcuts ([Selection](the-window.md#selection)) |
| Cycle Bodies, End Cycle | N | In the 3D view, outside sketches: select the next body that the view shows, and show it in the Browser. After the last body, N ends the cycle. View › Body Cycle has End Cycle and the choice of what each step shows ([Browser](browser-timeline-and-parameters.md#browser)) |
| Invert Selection | | Select everything shown of the selected kinds that is not selected, and clear the rest; in a sketch within the sketch, in a command within its active input. No key until you give it one in Tools › Keyboard Shortcuts ([Selection](the-window.md#selection)) |
| Hide the preview | Hold Ctrl (Cmd) | While a feature command's panel is open: hide its preview while you pick its inputs, and show it again on release; Preferences › Design turns it off ([Command panels](the-window.md#command-panels)) |
| Create Sketch | Alt+S (Option+S) | Select a plane or a planar face, or select it before the command. Available outside a sketch |
| Finish Sketch | Ctrl+Enter | Go back to the 3D view. Esc never leaves a sketch unless you turn on Esc leaves an unchanged sketch in Preferences › Sketch: then Esc does the same as Finish Sketch when it has nothing else to cancel and you changed nothing in the sketch, and a new sketch that is still empty is removed. Everything you did in the sketch becomes one undo step |
| Cancel Sketch | | Leave the sketch and take back everything you did in it since you opened it; a new sketch is removed. Redo brings the changes back ([Sketch mode](sketches.md#sketch-mode)) |
| Line | L | Draw lines one after another. Drag from the last point, or from the end of a line or an arc, for an arc: tangent when you drag along the curve, normal when you drag across it. Also Midpoint Line ([Sketch curve tools](sketches.md#sketch-curve-tools)) |
| 2-Point Rectangle | R | Also 3-Point Rectangle, Center Rectangle and the rounded rectangles |
| Center Diameter Circle | C | Also 2-Point, 3-Point, 2-Tangent and 3-Tangent circles and Printable Circle |
| Sketch Dimension | D | A length, a distance, an angle, a radius or a diameter, and the arc length or arc angle of an arc. A distance is horizontal, vertical or aligned. A horizontal or vertical distance can also be signed. The angle is the one on the side where you put the value. A dimension can also go to a body edge or corner, in the sketch plane or not, to the axes of the sketch and to its origin |
| Dimension (drawing) | D | With a drawing open: dimension the edges, circles and corners of a view. In a sketch D is Sketch Dimension |
| Trim | T | Remove the part of a curve between intersections; drag across several parts to remove them all at once (also Extend) |
| Offset, Project, Move/Copy | O, P, M | In a sketch: offset a curve, make a projection, move. Project is also in the context menu of a face, an edge or a vertex |
| Construction | X | Change the selected curves to construction geometry and back |
| Search Symbols | Y | In a sketch: find a symbol of the Symbol Library at the pointer and place it. On the drafting command line it is `SY` ([Symbol Library](libraries.md#symbol-library)) |
| Hide/Show Bodies | V | In a 2D sketch, also while a drawing tool runs or the panel of a sketch command is open: hide the bodies, whatever is selected; V again shows them as before. As the Sketch Palette's Hide Bodies ([Sketch mode](sketches.md#sketch-mode)) |
| Hide/Show Constraints and Dimensions | A | In a sketch: step through both hidden, only the dimensions, only the constraint symbols and both shown, then round again, as the Sketch Palette's *Constraints* and *Dimensions* (in Show) set them ([Sketch mode](sketches.md#sketch-mode)) |
| Sketch constraints | Shift+V, Shift+C, Shift+T, Shift+E, Shift+P, Shift+R, Shift+F, Shift+M, Shift+O, Shift+L, Shift+S, Shift+G | In a sketch: Horizontal/Vertical, Coincident, Tangent, Equal, Parallel, Perpendicular, Fix/Unfix, Midpoint, Concentric, Collinear, Symmetry, Curvature ([Constraints](sketches.md#constraints)) |
| Delete | Delete | Delete the selected sketch geometry, constraints and dimensions |
| Copy, Cut, Paste | Ctrl+C, Ctrl+X, Ctrl+V | In a sketch: copy or cut the selected sketch geometry with its constraints and dimensions, and paste it into this or another sketch ([Copy, Cut and Paste](sketches.md#copy-cut-and-paste)) |
| Copy, Paste | Ctrl+C, Ctrl+V (Cmd+C, Cmd+V) | Outside sketches: copy the selected components and bodies, and paste them into the active component of this or another open design. Move/Copy opens on the copy ([Components](components-and-assemblies.md#components)). Or copy one selected planar sketch and paste it into its own component ([Copy and Paste a sketch](sketches.md#copy-and-paste-a-sketch)) |
| Extrude | E | Extrude profiles, also directly from sketch mode, or one planar face of a body. Set the direction, the extent, the taper, a thin wall and the Operation ([Extrude](create-features.md#extrude), [Thin Extrude](create-features.md#thin-extrude)) |
| Hole | H | Click a face for the hole positions. Types: simple, counterbore, countersink, counterdrill, taper, thread, clearance for a screw size ([Hole](create-features.md#hole)) |
| Fillet | F | Round edges or faces, in several radius sets ([Fillet](modify-features.md#fillet)) |
| Press Pull | Q | Offset a face, fillet an edge or extrude a profile ([Press Pull](modify-features.md#press-pull)) |
| Move/Copy | M | Move bodies, feature curves or components: a free move with handles, a move along axes, a rotation, a move from point to point, or from one coordinate system onto another |
| Measure | I | Measure a distance, an angle, a length, an area or a position. Also whole bodies ([Inspect: Measure, Annotations and Section Analysis](modify-features.md#inspect-measure-annotations-and-section-analysis)) |
| Add To-do | Shift+N | Click places in the view and write at each one what has to change ([Work with an agent through to-dos](work-with-an-agent-through-comments.md#work-with-an-agent-through-to-dos)) |
| Rename | F2 | Rename a browser row or the selected timeline feature. After Enter the renamed row keeps the keyboard: Up and Down go on from it. A second click on a selected row or timeline feature after a moment renames it too |
| Send Feedback on a Region | F9 | Drag over the part of MitCad where the problem is: Send Feedback opens with that part as its screenshot. Press F9 and then drag, or hold F9 while you drag. Esc cancels. Also in the Help menu ([Feedback and error reports](preferences-and-diagnostics.md#feedback-and-error-reports)) |
| Search Timeline | Ctrl+F (Cmd+F) | Available when the timeline or the browser has the keyboard focus. Find features by name, type, component and status ([Timeline filter and search](browser-timeline-and-parameters.md#timeline-filter-and-search)). Also Edit › Search Timeline |

**Keys on macOS.** On macOS the shortcuts use these keys:

| On Windows and Linux | On macOS |
|---|---|
| Ctrl in a shortcut (Ctrl+N, Ctrl+S, Ctrl+Z, …) | Cmd (Cmd+N, Cmd+S, Cmd+Z, …) |
| Redo: Ctrl+Y and Ctrl+Shift+Z | Redo: Shift+Cmd+Z |
| Fit: F6 | Fit: F6 and Cmd+0 |
| Delete: the Delete key | Delete: the Delete key and the delete key (Backspace) |
| Create Sketch: Alt+S | Create Sketch: Option+S (⌥S in the menus) |
| Send Feedback on a Region: F9 | Send Feedback on a Region: F9 (fn+F9 on a laptop whose F keys control the Mac), or Help › Send Feedback on a Region |

On macOS, Cmd+, opens Settings and Cmd+Q quits MitCad. These two
commands and About are in the application menu. The Window menu has
Minimize (Cmd+M), Zoom and Bring All to Front.

### The Solid tab

The Solid tab holds the commands for solid modeling in groups. The
commands of the Build tab (frames of slot profiles) are in [Build
tab](build-tab.md#build-tab). The other commands of the Solid tab are listed below,
in menu order.

**Create:** the menu has sections with lines between them, and three
submenus.

- New Component ([Components and assemblies](components-and-assemblies.md#components-and-assemblies)) and
  Create Sketch
- From profiles:
  - Extrude ([Extrude](create-features.md#extrude), [Thin Extrude](create-features.md#thin-extrude))
  - Revolve
  - Sweep ([Sweep](create-features.md#sweep))
  - Loft ([Loft](create-features.md#loft))
  - Helix ([Helix](create-features.md#helix)): profiles turned about an axis while they
    rise along it, a body as Sweep makes one
  - Rib ([Rib](create-features.md#rib))
  - Web ([Web](create-features.md#web))
  - Emboss ([Emboss and Wrap Onto](create-features.md#emboss-and-wrap-onto))
- On the faces of a body:
  - Hole ([Hole](create-features.md#hole))
  - Thread ([Thread](create-features.md#thread))
- Primitives:
  - Box, Cylinder, Tube, Cone, Sphere, Torus, Coil ([Placing a feature](more-features.md#placing-a-feature))
  - Pipe
  - Wing ([Wing](create-features.md#wing))
  - Propeller ([Propeller](create-features.md#propeller))
  - Fan ([Fan](create-features.md#fan))
- Patterns ([Patterns](create-features.md#patterns)):
  - Pattern › Rectangular Pattern, Circular Pattern, Pattern on Path,
    Pattern at Points
  - Mirror
  - Thicken ([Surface modeling](more-features.md#surface-modeling))
  - Boundary Fill ([Boundary Fill](more-features.md#boundary-fill))
- Curves › (the same curve commands as the Surface tab's Curves group)
  - 3D Curves › Line, 3-Point Arc, Center Point Arc, Tangent Arc, Fit Point
    Spline, Control Point Spline: draw the curve in a new 3D sketch
    ([3D sketches](sketches.md#3d-sketches))
  - Intersection Curve ([Intersection Curve](create-features.md#intersection-curve))
  - Projected Curve ([Projected Curve](create-features.md#projected-curve))
  - Helix Curve ([Helix Curve](create-features.md#helix-curve))
  - 3D Equation Curve ([3D Equation Curve](create-features.md#3d-equation-curve))
  - Isoparametric Curve ([Isoparametric Curve](create-features.md#isoparametric-curve))
  - Blend Curve ([Blend Curve between sketch curves](create-features.md#blend-curve-between-sketch-curves))
  - Composite Curve ([Composite Curve](create-features.md#composite-curve))
  - Curve Through Points ([Curve Through Points](create-features.md#curve-through-points))
  - Point Along Path (also in Construct)
  - Curve on Face ([Curve on Face](create-features.md#curve-on-face))
  - Offset Curve ([Offset Curve](create-features.md#offset-curve))
  - Silhouette Curve ([Silhouette Curve](create-features.md#silhouette-curve))
- Other features:
  - Plastic Feature ([Plastic part features](more-features.md#plastic-part-features))
  - Envelope ([Envelope](more-features.md#envelope))
  - Form ([Form](more-features.md#form))
  - Flex ([Flex](create-features.md#flex))
- Machine Elements ›
  - Gear ([Gears](more-features.md#gears))
  - Gear Pair, Belt Drive ([Gear Pair and Belt Drive](more-features.md#gear-pair-and-belt-drive))
  - Pulley ([Pulleys](more-features.md#pulleys))
  - Bearing ([Printable bearings](more-features.md#printable-bearings))

The toolbar has buttons for Create Sketch, Extrude, Revolve and Hole. The
command search finds every command by its name, also the commands in the
submenus.

Some commands show in more than one place: New Component is also in
Assemble, Thicken and Boundary Fill also on the Surface tab, Material and Appearance also
on the Manage tab. It is the same command in each place, with the same
shortcut.

The other long menus have sections with lines between them too.

**Modify:**

- Changing the shape:
  - Press Pull ([Press Pull](modify-features.md#press-pull))
  - Fillet ([Fillet](modify-features.md#fillet))
  - Chamfer ([Chamfer](modify-features.md#chamfer))
  - Shell ([Shell](modify-features.md#shell))
  - Draft
- Faces:
  - Offset Face
  - Move Face ([Move Face](modify-features.md#move-face))
  - Replace Face
  - Fill Cavity ([Fill Cavity](modify-features.md#fill-cavity))
  - Split Face
  - Delete Face
  - Synchronous Modeling: Linear Dimension, Radial Dimension, Fillet Radius,
    and Move Face, Offset Face, Replace Face, Offset Surface and Delete Face
    again ([Synchronous Modeling](modify-features.md#synchronous-modeling))
- Bodies:
  - Combine
  - Split Body
  - Panelize ([Panelize](modify-features.md#panelize))
  - Scale
  - Convert Mesh ([Convert Mesh](more-features.md#convert-mesh))
  - Mesh › Mesh Section, Repair Mesh, Decimate Mesh, Remove Region,
    Segment Mesh, Fit Surface ([Mesh tools for reverse
    engineering](more-features.md#mesh-tools-for-reverse-engineering))
- Moving: Move/Copy, Clone Body ([Clone Body](modify-features.md#clone-body)), Align
- Kerf Cuts ([Kerf Cuts](modify-features.md#kerf-cuts))
- Bend Board ([Bend Board](modify-features.md#bend-board))
- Flatten Board, Bend Again ([Flatten Board and Bend
  Again](modify-features.md#flatten-board-and-bend-again))
- Living Hinge ([Living Hinge](modify-features.md#living-hinge))
- Joinery ›
  - Dogbone ([Dogbone](modify-features.md#dogbone))
  - Mortise and Tenon ([Mortise and Tenon](more-features.md#mortise-and-tenon))
- The look:
  - Material ([Materials](appearances-and-rendering.md#materials))
  - Appearance ([Appearances](appearances-and-rendering.md#appearances))

The toolbar has buttons for Press Pull, Fillet, Chamfer and Shell.

Fillet, Chamfer, Shell, Draft, Replace Face, Offset Face and Press Pull
on faces obey the *Tangent Chain* option ([Tangent Chain](modify-features.md#tangent-chain)).

**Replace Face** moves the faces you pick (the source) onto a target: a
plane, a face or a body. The faces next to them extend or shorten to
meet it. When the target is on the far side of the material, for example
a pocket's floor replaced onto the outside face under it or onto a plane
beyond that face, the material between them is removed and the pocket
becomes a hole through the body. When a face next to the source lies
wholly between the source and the target, it goes. For example, replace
a pocket's floor onto the top, and the pocket is filled. Or replace a
shell's inner face onto the rim below it, and the narrow wall between
them goes. The source joins the target's face.

**Combine** joins, cuts or intersects a **Target Body** with **Tool
Bodies**; the tools go unless **Keep Tools** is on. A **Join** gives one
body per separate piece: bodies that overlap or touch at a face become
one body, and bodies that do not touch stay separate bodies. The piece
that holds the target body keeps its name; each other piece is a new
body of the Combine, and later features that use it still find it after
you edit earlier features. With Keep Tools on, a tool that does not
touch the others stays as it was, beside its new piece. A Combine in an
imported design keeps the separate pieces in one body, as the file has
them; once you edit it in the Combine panel, it gives one body per piece.

Turn on **Keep Appearances** to keep the tools' looks on the faces they
leave in the result: cut a black sphere into a white cube and the recess
is black while the rest of the cube stays white, whether the sphere stays
(Keep Tools) or goes. A face of a tool that has an appearance of its own
keeps that one. Faces of the target keep the target's look, and so does a
face made of faces of tools with different looks. Paint a face of the
result with the Appearance tool to change it; turn Keep Appearances off
and the result shows the target's look alone, as before. The looks,
textures included, show in the preview, the shaded and rendered views,
and STEP, IGES, 3MF and OBJ files (the files take their colors).

The other tools that make one body of several have the same **Keep
Appearances** check box below their other options, off at the start:
**Split Body** with a face or a body as the splitting tool (the cut faces
take that tool face's look), **Boundary Fill** (a filled region's faces
take the looks of the tools that close it off), **Stitch** (the faces of
the bodies sewn into the first keep their looks), **Replace Face** with a
face or a body as the target (the new face takes the target's look),
**Pocket Insert** (the pocket takes the part's look) and **Extrude** with
Join (shown for Join only: where the extrusion joins several bodies into
one, the faces of the bodies joined into the first keep their looks).
**Revolve**, **Sweep**, **Loft**, **Pipe**, **Coil**, **Helix**, **Gear**,
**Pulley** and **Thicken** have it too below their Operation and Objects,
for Join only; **Emboss** for Raise; **Rib** and **Web**, which always
join, below Objects. Where such a join merges several bodies into one,
the faces of the bodies joined into the first keep their looks.

When a Join fuses some tool bodies and leaves others as separate bodies,
the panel says how many stayed apart and why, and paints them while the
pointer is over the message (bodies you did not pick as tools are not
painted). A tool that touches the target only along an edge, a line or at
a point stays apart, as a rib whose edge rests on a curved wall does:
bodies join only where they overlap or share a face, so make it reach a
little into the target. A tool that does not touch the target stays apart
too: move it onto the target, or leave it out of the tools. The Combine
does not bridge the gap for you.

When the result
leaves the solid geometry as it was, the panel says so, as information,
and says it again in the message area when you click OK (a recompute
later does not repeat it). The result is kept as it is:

- **Join** of bodies that do not touch: they stay separate bodies.
- **Cut** whose tools remove no material (they are beside the target, or
  only touch its face): the target is unchanged. With Keep Tools off,
  the tool bodies still go.
- **Intersect** whose target lies wholly inside the tools: the target is
  unchanged, and with Keep Tools off the tool bodies go. Bodies that do
  not meet at all cannot be intersected, as before.

**Intersect** keeps the volume that solid bodies share. A surface body,
such as a Loft or an Extrude made as a surface, has no volume, so an
Intersect whose target is one, or whose tools are all surface bodies,
fails and names it: "Body1 is a surface body, which has no volume". Pick a
solid body instead, or give the surface a thickness with **Thicken**
first. Your picks stay in the panel, so you can change just the one.

When a **Cut** or an **Intersect** of bodies that overlap cannot be
built, the Combine fails and says so rather than leave the target whole:
"the cut removes nothing though the bodies overlap: … move, turn or
resize the cutting shape a little and try again". No body changes: the
target stays as it was and the tool bodies stay too, whatever Keep Tools
says. A tool you pasted and turned into place with Move/Copy cuts where
you see it, as a body made there does.

A **Cut** parts a body only along the cutting shape. When the result would
come apart anywhere else, the cut fails and says so: "the cut takes the body
apart where the cutting shape does not reach: … move, turn or resize the
cutting shape a little and try again". The body stays as it was.

When a **Join** cannot keep a body, the Combine fails and names the
body and what it could not be joined to, for example "Body57 could not be
joined to Hemi_BOTTOM". Hover over the message to see where that body
is. This can happen where faces of the bodies touch or lie exactly on
each other: move the body by a small amount, or, when it is one of
several tool bodies, join it in a separate Combine. The model stays as it
was.

With **Operation** set to Cut, **Clearance** leaves a gap around each
tool, for parts that must fit together (a pin in a 3D-printed hole). The
cut uses copies of the tools grown by the clearance on every side, where
you picked them, so a 10 mm pin with a clearance of 0.15 mm cuts a
10.3 mm hole, 0.15 mm deeper than the pin reaches. The tools themselves
do not change: with Keep Tools on, the pin stays 10 mm. The edges of the
grown copy stay sharp. A clearance of 0 cuts with the tools as they are.
Edit the Combine to change the clearance. When a tool cannot be grown
(a surface body, or a shape whose faces do not close up at that size),
the Combine fails, says why, and the model stays as it was.

A Cut can also reach across the components of an assembly. In a
component that has components placed in it, a Cut has the row
**Targets**: **One Body** cuts the Target Body as before, and
**Components** cuts every component the tools reach with one solid tool,
such as a closed Form, a loft or a sweep. The **Affected components**
list, as an Extrude cut's, shows what the tools reach; check or uncheck
the components to cut, or open one to leave out a body. Each component is
cut where it is, in its own coordinates. A component placed once
changes in its own design. A linked component, or one placed more than
once, changes in this assembly only: its own design and its other
occurrences stay as they are. The tool bodies are never cut by their own
Combine. A weld's solid bead in the assembly is cut by the tools like
any body; a cosmetic bead has no material to cut.

To cut several bodies with one tool, choose **Bodies** in **Targets** (a
Cut offers it in an assembly, and wherever the component has more than
two bodies) and pick each body in **Target Bodies**: folded sheets at any
angle and ordinary solids together, in this component or in the
components placed in it. Two occurrences of the same component are two
targets: pick the one to cut, and the other stays as it is. The field
names each body with its occurrence, such as "Body1 (Bracket:2)". Each
body is cut where it is, as with Components; a body the tools reach that
you did not pick keeps its geometry. When the tools miss a picked body,
the Combine says so and leaves it as it was. When one target cannot be
cut, the preview says which and why, and nothing is cut until you change
the selection. A picked body that an earlier change removed shows in
**Target Bodies** as "Missing body" with its occurrence, such as
"Missing body (Bracket:2)". Bodies is the explicit choice; Components finds every body
the tools reach for you.

A Cut in a design with sheet metal has the row **Sheet Walls**, as an
Extrude cut does. **Square to Sheet** rebuilds the cut in each sheet it
reaches with walls square to that sheet's own faces, however the tools
meet it: two sheets welded at an angle each get walls square to
themselves, and each keeps its Flat Pattern. **Cutter's Walls** keeps the
walls the tools make; a sheet whose walls are then not square is no
longer sheet metal, and the feature says why. Where a body the cut
reaches is not sheet metal (a solid, an imported body without sheet
regions, or a weldment whose sheets were joined into one body), its row
in the Affected components says that the tools' own walls are cut
there, and for a weldment that lost its sheet the panel's warning says
why before you click OK.

**Split Face** and **Split Body** cut with a **Splitting Tool**: a plane,
a face, a body or sketch curves. Split Face also takes a curve feature's
curve that lies on the faces, such as an Offset Curve or a Curve on Face
([Surface modeling](more-features.md#surface-modeling), Trim). With **Extend Splitting Tool** (on by
default), a face is extended along its surface so that it cuts through
the whole body. A plane always cuts through the whole body. While the
option is on, the view shows the tool as the split uses it: an orange,
see-through surface across the bodies, a little past their edges. It
shows where the cut runs and which bodies it goes through. Turn the
option off, and the view shows only the face that you selected.

Sketch lines and arcs that do not close an area cut along themselves,
through the whole body. When such lines cross, each of them cuts: two
crossing lines across a plate cut it into four pieces.

With **Extend Splitting Tool** on, such lines and arcs also cut where
they would run if you drew them on. A short line beside a body cuts the
body where the line, carried on in its direction, goes through it. A
line that ends inside the body is carried on through it to the other
side. An arc goes on along its circle, and a spline goes on straight in
the direction of its end. Lines that already cut across the body, from
outside to outside, cut as you drew them. In Split Body the same goes for a
line that crosses a closed area of its sketch, such as a face's projected
outline, when the part inside the area is too short to cut the body. The
orange surface shows the lines as the split carries them on. Turn the option off, and the lines
cut only as you drew them.

Split Body's tool can be a face or a body of another component. Pick
it in the view where you see it. The split goes into the component of
the bodies that you split, and you do not have to activate the other
component. When you move either component, the cut follows the tool.

Split Body cuts surface bodies as it cuts solids. Select one or several
surface bodies in **Bodies to Split**. Each piece becomes a surface body
of its own. The pieces stay open at the cut: no face closes them. Faces
that meet in an edge stay together in one piece, unless the tool cuts
along that edge. The tool must cut every body that you select.

Split Body keeps every piece by default (**Keep: All Pieces**). To keep
only some of the pieces, set **Keep** to **Selected**. A dot shows in
each piece in the view. Click the dots of the pieces that you want to
keep. Their numbers show in **Pieces**, for example `1, 3`, and you can
also type the numbers there. Click a dot again to remove its piece from
the list. When you click OK, the split removes the other pieces. This is
one step: one Undo brings the whole body back. The first piece that you
keep keeps the body's name.

The split finds the kept pieces again after each change. When you split
one body with one plane, it keeps the side of the plane: move the plane,
and the same side is still kept. In other cases it keeps the piece that
holds the point where its dot was. The dot of a surface body's piece lies
on the surface. A change that moves the surface away from that point
loses the piece, and you pick it again. If a kept piece is no longer there,
the split shows a warning, for example `a piece to keep is gone (no
piece holds point 2 …)`, and keeps the other pieces. If no kept piece is
left, the split fails and asks you to pick the pieces again. When you
select other bodies or another tool after you chose pieces, Keep goes
back to All Pieces, because the pieces are new. If you set Keep to
Selected before you chose any piece, for example before you picked the
tool, Keep stays Selected and the dots of the new pieces show.

When a plane splits a body into one piece on each side, each piece stays
the same body after any change in size. For example, a box split into a
lid and a base keeps its lid when you make the box 2.5 times longer and
back in Parameters, so a Shell of the lid still finds the lid and its
open face. With more pieces on one side, or with a face, a body or
several tools as the Splitting Tool, a piece stays the same body while
its size changes by less than half or double. A design saved after an
earlier version gave the lid a new body after such a change can be
repaired: set the size back near the value at which the lid last had its
first body, and the lid takes that body again. The lid then keeps it at
every size.

The Splitting Tool is one plane, face or body, or sketch curves of one
sketch. Clicking the faces of the pieces that you want to keep does not
make a tool: for that, use **Separate Pieces** below.

Some bodies already hold pieces that lie apart. For example, an
imported STEP part can bring a reference sheet with its solid, or
several solids that the file keeps as one body. To keep only some of
these pieces without a splitting tool, set Split Body's **Type** to
**Separate Pieces**. Then click a face of each piece that you want to
keep, in **Pieces to Keep**. One face keeps its whole piece: the solid
that the face bounds, or the sheet that the face belongs to. The
preview shows only the kept pieces, and a dot shows in each piece. To
keep a piece that the preview no longer shows, click its dot. To remove
a kept piece, click its dot again. **Kept Pieces** lists the kept pieces
by number, for example `1, 3`.

When you click OK, the body keeps only those pieces, from this point of
the timeline on. It keeps its name, its color and its place, and the
features after it still find the faces of the kept pieces. One Undo
brings the whole body back, and the import still has all of its
geometry. Edit the feature to choose other pieces. If a face that you
picked is no longer there after a change, the feature shows a warning
that names the pick, for example `pick 2`, and keeps the other pieces.
If no picked piece is left, the feature fails and asks you to pick the
pieces again. A piece is a solid, or a group of faces that share
edges. Loose edges and points of a body are not kept.

**Assemble:** everything that builds an assembly ([Joints and
constraints](components-and-assemblies.md#joints-and-constraints), [Pocket Insert](components-and-assemblies.md#pocket-insert),
[Contact sets](components-and-assemblies.md#motion-studies-and-contact-sets), [Motion links](components-and-assemblies.md#motion-links)):

- New Component
- Joints:
  - Joint
  - As-Built Joint
  - Joint Origin
  - Rigid Group
  - Constraint
  - Constraint Set
  - Pocket Insert
- Motion:
  - Drive Joint
  - Motion Link
  - Contact Set
  - Pose Component
  - Let It Hang
  - Animate Joint

The toolbar has buttons for New Component, Joint and Assembly
Constraint.

**Construct:** a section for each kind. The Surface and Sheet Parts tabs
show the same group.

- Planes: Offset Plane, Plane at Angle, Tangent Plane, Midplane, Plane
  Through Two Edges / Three Points / Edge and Point, Plane Tangent to
  Face at Point, Plane Perpendicular to Face at Point, Plane Along Path,
  Plane Normal to Path at Point, Offset Plane Through Point, Coordinate
  System (a plane through a point with a direction as its normal, see
  below)
- Axes: through a cylinder, cone or torus, perpendicular at a point,
  through two planes, through two points, through an edge, parallel to a
  line through a point, normal to a face at a point
- Points: at a vertex, through two edges, through three planes, at the
  center of a circle or sphere, at an edge and a plane, along a path,
  offset from a plane or face, from coordinates, at a body's center of
  mass

A **Line** (Plane at Angle, Plane Through Two Edges, Plane Through Edge
and Point, Axis Through Edge, Axis Parallel Through Point, Point Through
Two Edges, Point at Edge and Plane) is an axis, a straight edge, a sketch line, or the curve of a
curve feature that is one straight line: a Curve Through Points of two
points made Straight, a Composite Curve or a Move of one line. Pick it in
the view, the Browser or the timeline. Two such curves from points driven
by parameters give a plane that follows the parameters. A curve of
several pieces or a curved one is no line: the panel says so.

**Point at Body Center of Mass** places a point at the center of mass of
one solid body: its balance point, with the density taken as even
throughout, so it is the same whether the body has a material or not.
Pick the body in the view or the Browser, also a body of another
component. The point is found again whenever the design changes: it
follows the body when its shape is edited, when a Move moves it and when
its component is moved in the assembly. Use it as any construction point:
project it into a sketch, or pick it for a plane or an axis (for example
a pivot through a plate's balance point). A surface body or a mesh body
has no center of mass here: the panel says that a solid body is needed.
Inspect › Center of Mass marks the center of the whole design instead,
and Physical Properties shows a body's center as numbers.

**Point Offset from Plane or Face** places a point the way Hole's By Pick
places a hole, then lifts it off the face. Click an origin plane, a
construction plane or a planar face where the point goes: the point is
measured from two of the face's edges (an origin plane's own axes, the
origin axes along a construction plane), with **Distance 1** and
**Distance 2** in the view; click another edge to measure from it. Then
type or drag **Offset**: the distance along the face's normal, 0 mm at
first, negative for the other side. On a curved face the point goes where
you click it, and Offset runs along the face's normal there. The point
follows the face, the edges and the values when the design changes.

**Points from Coordinates** makes several points at once from a table.
**Origin** is the active component's origin, or pick a coordinate system:
the values run along its axes. Type **X**, **Y** and **Z** for each
point, **Add Point** for the next row; the preview shows every point.
Three arrows at the point of the row you are editing (the row whose field
you clicked last, or the row just added) point along X, Y and Z in the
axes' colors: drag one to move the point along that axis, and its field
follows. OK
adds a point for each row, all of them one step for Undo; a row with an
empty or invalid value is named and nothing is added until it is fixed.
Each point stays a point of its own: edit it to change its values or its
origin, and it follows the coordinate system when that moves. These points
are made for routing: a Flex item's route goes through them, and a 3D
sketch's line drawn from or to one stays on it, so that a Pipe along the
3D sketch follows the point when it moves. While a 3D sketch tool runs,
the construction point under the pointer is highlighted and its badge
names it; click it to start or end the line there.

**Coordinate System** makes a frame of your own: a small triad with its
X, Y and Z in the axes' colors. Pick its **Origin** (a vertex, a point,
a sketch point, or the center of a circular edge or of a sketch circle
or arc, in a 2D or a 3D sketch), then its **Z Axis** and **X Axis** (an
edge, an axis, a sketch line, a circle for its axis, a plane for its
normal, a cylinder for its axis, a curve feature's straight curve such as
a Curve Through Points of two points made Straight, or a point). An edge
picked at the origin points away from it, along the edge, so three
clicks on a corner and two of its edges give a frame in that corner. A
point gives the direction from the origin to it, so no line has to be
drawn between the points: Origin at one point, Z Axis at a second and X
Axis at a third make a frame that follows the three points when they
move. A circle picked for Origin and for Z Axis puts the frame at its
center in the circle's plane; a vertex or point on the circle picked for
X Axis points X at it. X is turned square to Z. Left empty, an axis is
the component's. **Y Axis** takes what Z Axis and X Axis take and is
given instead of one of them: with X Axis and Y Axis and Z Axis empty, Y
is turned square to X and Z follows from them; with Z Axis and Y Axis,
X follows. Only two of the three can be picked. **Flip Z**, **Flip X**
and **Flip Y** turn an axis round, and the axis that follows with it;
the flip of the axis that follows is not shown. **Offset** moves the
origin along Z and **Angle** turns the frame about Z. Both have a handle
in the view: an arrow along Z from the origin you picked for Offset and a
ring about Z for Angle; drag them, and the fields follow. The frame follows
the geometry you picked when the design changes. It is listed with the
construction geometry, has its light bulb, and works as a plane with its
frame: create a sketch on it, use it as a joint's origin or in Align,
and export the bodies in it (File › Export, Coordinates).

A sketch on a Coordinate System keeps the frame's axes: its horizontal is
the frame's X and its vertical the frame's Y, not turned so that the
design's Z is up as on other planes. To sketch on the frame's other two
planes, click a line of its triad in Create Sketch: the Z line gives its
XY plane, the X line its YZ plane (horizontal along Y, vertical along Z)
and the Y line its XZ plane (horizontal along X, vertical along Z, seen
from the frame's -Y). The sketch moves and turns with the frame, and the
Sketch Palette's **On:** line names the plane ("YZ plane of
CoordinateSystem1"). A joint origin's frame is kept the same way.

**A plane through a point, normal to an edge, a line or an axis.**
Coordinate System is the plane tool for this: at 0 mm **Offset** its
plane passes through **Origin** with **Z Axis** as its normal, and the
two are picked independently. Pick the point for **Origin** (a vertex, a
construction point, a sketch point or a circle's center), then for **Z
Axis** what gives the normal: a straight edge of a body, a sketch line,
a construction or origin axis, or a plane or planar face for its normal.
Leave **X Axis** empty unless the sketch's X direction matters, and
create a sketch on the new coordinate system as on any plane. A straight
edge points away from the origin (from its end nearer the point), so
**Flip Z** turns the normal round when it should face the other way.
Searching for "plane through point" or "plane normal" finds the command.

**Plane Normal to Path at Point** works differently: **Path** gives both
the plane's location and its normal. The plane stands across the path at
the path point nearest to **Point**, its normal the path's direction
there; the point only chooses that place. Where that path point is the
point's projection onto the path, the plane passes through the point,
and on a straight path it is then the same plane as a Coordinate System
with the point as Origin and the path's edge as Z Axis (the normals may
point opposite ways; **Reverse Normal** or **Flip Z** matches them).
Where the projection falls beyond the end of a path, the nearest path
point is the end: on an edge from x = 0 to x = 60 mm, a point at x = 30
mm gives the plane x = 30 mm through the point, but a point at x = 70 mm
still gives the plane at the edge's end, x = 60 mm, which does not
contain the point. A plane that must pass through a point off the end
of the edge, or whose normal comes from a line that is no path to stand
on, is a Coordinate System's.

Tangent Plane and Plane Tangent to Face at Point have an **Offset** (0 mm
at first): the plane moves along its normal by that distance, away from
the face, or into it when the offset is negative. One feature then gives a
plane at a distance from a shaft or a cone, for example for a flat or a
pad. Drag the arrow in the view or type the distance; a parameter or an
expression works as in Offset Plane's Distance.

Offset Plane's **Distance** is measured along the normal of the plane or
face you pick and can be negative: type a negative distance, or drag the
arrow back through the face, to put the plane on the other side.
**Reverse Normal** on a construction plane turns its normal round and
leaves the plane where it is; while the panel is open, a small arrow
from the plane's origin shows which way the normal points.

**Plane Along Path** puts a plane across the **Path** at **Distance**, a
fraction of the path's length from its start (0.5, halfway, at first),
or with **Physical Distance** on at a **Length** along it. The Path is a
sketch curve, several curves of one sketch joined end to end, edges of
one body joined end to end, an intersection curve or a 3D sketch's
curves: click them in the view one after another. A path of several
sketch curves starts at the free end of the first curve you click, and
opening the plane for edit keeps its curves and the way it runs. While the
panel is open, the preview marks the path's two ends: **Distance 0**
where the path starts and **Distance 1** where it ends (with Physical
Distance on, **Length 0 mm** and the path's whole length in the design's
unit, for example **Length 100 mm**). At the seam of a closed path, such
as a circle, one mark says both (**Distance 0 and 1**). The marks follow
the path as it runs, the other way when it is reversed; they take no
click. An arrow starts where the plane stands on the path and points
along the plane's normal (**Reverse Normal** turns it round): drag it to
slide the plane along the path; the **Distance** (or with Physical
Distance the **Length**) follows in the panel, and the plane stays
between the path's two ends. Where the path bends, the plane follows the
bend as you drag on.

The other construction planes show their normal as a small arrow
captioned **Plane normal** that starts at the plane's origin; it only
shows which way the normal points and takes no click. Where the arrow you
drag already points along the normal from there (the **Distance** of an
Offset Plane, the **Offset** of a tangent plane), only that arrow shows.
A finished construction plane shows its **Plane normal** too: select the
plane, or point at it in the view or at its row in the Browser. The arrow
is dark on a light view background and light on a dark one.

**Point Along Path** puts a point on the **Path** at **Distance** (or
with **Physical Distance** at a **Length**), the path picked as for Plane
Along Path. The preview marks the path's ends the same way, and an arrow
starts at the point along the path's direction there: drag it to slide
the point along the path, the field following, while adding the point and
when you edit it. Points that have nothing to set (at a vertex, through
two edges or three planes, at a center, at an edge and a plane, at the
average of points, at a body's center of mass) show no handle.

**Plane Perpendicular to Face at Point** stands square on a face: pick
the **Face** (flat, cylindrical, conical, spherical, toroidal or
free-form) and a **Point** (a vertex, a construction point or a sketch
point). The plane goes through the face's point
nearest to it and contains the face's normal there. **Angle** turns it
about that normal; it starts from the optional **Reference** (an edge or
an axis along its line, a plane along its normal, or a cylinder along its
axis), else from the first of X, Y and Z that does not run along the
normal. On a cylinder, a reference along its axis gives the plane through
the axis. A reference that runs along the face's normal gives no
direction and is refused. Drag the ring in the view or type the angle.
With a face and a point selected, the view's right-click menu offers it
under Construct. The plane follows the face and the point when the design
changes.

The **Face** of Axis Perpendicular at Point, Axis Perpendicular to Face at
Point, Plane Tangent to Face at Point and Plane Perpendicular to Face at
Point can also be a plane: an origin plane or a construction plane, picked
in the view or the browser. A plane counts as a flat face that goes on
for ever: the point is dropped square onto it, and its normal is the
face's normal. So an axis perpendicular at a point of a plane goes
through the point's foot on the plane, along the plane's normal; Plane
Tangent to Face at Point on a plane lies on that plane, its Offset along
the plane's normal. With a plane and a point selected, the right-click
menu offers the perpendicular axis and plane as it does for a face.

**Axis Parallel Through Point** makes an axis through a **Point** (a
construction point, a vertex or a sketch point), parallel to a **Line**
(an axis, a straight edge or a sketch line), so no helper plane is
needed. A point already on the line gives the line itself, as Axis
Through Edge does. The axis follows when the point or the line moves.

**Several axes at once.** Axis Through Cylinder/Cone/Torus takes several
faces in its **Face** field: click each cylinder, cone or torus face (a
second click on a face takes it out again), or select them before you
start the command. OK then adds one axis through each face, all with the
panel's **Flip**, and the panel says how many it adds. The preview shows
the first face's axis. Each axis is a feature of its own that follows its
own face; editing one shows its one face. The axes are one undo step:
Undo takes them all back. If one of them cannot be made, none is added
and the panel stays open with your faces.

**Shift-click on OK** in every construction command that adds a plane,
an axis, a point or a coordinate system: those of one pick (Offset Plane,
Plane Along Path, Axis Through Cylinder/Cone/Torus, Axis Through Edge,
Point at Vertex, Point at Center of Circle/Sphere/Torus, Point Along
Path, Point at Body Center of Mass), those of two or more picks (Axis
Through Two Planes, Midplane, Plane Through Three Points, Point Through
Two Edges and the others), Point Offset from Plane or Face and
Coordinate System. It adds the feature as OK does and then opens the
same command again for the next one: its values, Flip and Reverse Normal
as you left them, its picks empty. OK's tooltip says so. Points from
Coordinates has no Shift-click: **Add Point** makes several points with
one OK.
Cancel in the next one keeps what you already added. Enter and a plain
click on OK end the command as before; a disabled OK does nothing. If
the feature cannot be added, the panel stays open with your picks.

A construction plane, axis or point goes into the active component. It
can use the faces, edges and vertices of another component, its
construction planes, axes and points, and its sketch curves and points:
pick them where an occurrence shows them. The construction feature is linked to
that occurrence, so it follows when the other component moves, and the
other component stays inactive. The preview shows the plane, axis or
point where the finished one will be, also when the active component is
moved or turned.

**How large construction planes and axes are drawn.** A plane made on
or from a face (Offset Plane, Plane at Angle, Tangent Plane, Midplane)
is drawn as a rectangle over that face, a little larger than the face
and along its longest straight edge, so a plane on a long narrow face is
long and narrow and a plane on a small face of a large plate is small. A
plane through edges or points is drawn as a square over the part of the
body it passes through, an axis along its edge or through the body. A
plane made through a point (Plane Through Three Points, Plane Tangent to
Face at Point and the others) is centered on that point, the first one
you picked when there are several. A
plane made from another construction plane is drawn over the same area.
When the model changes, the drawing follows. A plane or axis with nothing
to measure (offset from an origin plane, for example) is drawn 100 mm.

**Resize a construction plane or axis.** Select one construction plane
or axis in the view: small squares appear at the corners of the plane
(dots at the ends of the axis). Drag a corner to change the plane's width
and height: the opposite corner stays where it is. Drag an end of an axis
to make it longer or shorter. To move the plane's rectangle within the
plane, drag the round handle in its middle (zoom in if the plane is too
small to show it). It keeps its distance from the automatic position when
the model changes. Only the drawing changes: sketches and features that
use the plane or axis do not change. MitCad saves the size and position
with the design, and Undo takes each drag back.

**Go back to the automatic size and position.** Right-click the plane or
axis in the view, its row in the Browser or one of its handles and choose
**Reset Size and Position**. The entry is gray while the plane or axis has
its automatic size and position.

**Give a construction plane or axis a size in its panel.** Every
construction plane and axis panel has **Display Size**: type a
length (with units, or an expression) to draw the plane as a square of
that side or the axis as a line of that length, for example 5 m for a
house or 30 m for a tower. Left empty, the field shows the automatic size
in gray and the plane or axis keeps it. The preview shows the size you
type, OK makes the feature with its size in one undo step, and editing
the feature shows its size again (a size set with the corner squares
too, as width × height, which stays while you leave the field as it is);
empty the field to go back to the automatic size and position. Several axes made
at once (Axis Through Cylinder/Cone/Torus on several faces) each get the
size, and Shift + click on OK keeps it for the next one.

**Keep a construction plane or axis the same size on the screen.**
Right-click a construction plane or axis in the view or its row in the
Browser and choose **Keep Screen Size**, or check **Keep Screen Size** in
its panel, under Display Size: it is then drawn about as large
as the origin planes are with Size Screen, whatever the zoom, so a large
reference stays easy to see while detail references keep their sizes in
millimeters. Choose it again to switch it off: the plane or axis is drawn
at its size in millimeters again, as it was. MitCad saves the choice with
each plane or axis, and Undo takes it back. The handles are not shown
while it is on.

**Inspect:** Measure, Interference, Motion Study ([Motion studies and
contact
sets](components-and-assemblies.md#motion-studies-and-contact-sets)),
Tolerance Stack ([Tolerance
Stack](modify-features.md#tolerance-stack)), Manufacturing Check
([Manufacturing Check](modify-features.md#manufacturing-check)), Section
Analysis ([Inspect: Measure,
Annotations and Section
Analysis](modify-features.md#inspect-measure-annotations-and-section-analysis)), Print
Analysis ([Print Analysis](outputs.md#print-analysis), also on the 3D Print tab),
Draft Analysis ([Draft Analysis](modify-features.md#draft-analysis)), Symmetry Check
([Symmetry Check](modify-features.md#symmetry-check)), Point Cloud
Deviation ([Point clouds and Point Cloud
Deviation](modify-features.md#point-clouds-and-point-cloud-deviation)), Minimum Radius
([Minimum Radius](modify-features.md#minimum-radius)), Continuity Analysis ([Continuity
Analysis](modify-features.md#continuity-analysis)), Minimum Distance
([Minimum Distance](modify-features.md#minimum-distance)), Zebra, Curvature
Map, Isocurve Analysis, Environment Map ([Zebra, Curvature Map, Isocurve
Analysis and Environment Map](modify-features.md#zebra-curvature-map-isocurve-analysis-and-environment-map)),
Curvature Comb ([Curvature Comb](modify-features.md#curvature-comb)), Check Geometry
([Check Geometry](modify-features.md#check-geometry)),
Physical Properties, Center of Mass ([Physical Properties and Center of
Mass](modify-features.md#physical-properties-and-center-of-mass)), Add To-do. The Make
tabs show the same group without Motion Study, and Measure is in the
Inspect group of the Sketch tab too. The Assembly tab has an Inspect
group of its own with the commands that check an assembly: Measure and
Motion Study have buttons; Interference, Minimum Distance, Tolerance
Stack, Manufacturing Check, Section Analysis, Physical Properties, Center
of Mass and Add To-do are in its menu. To flip or hide a section you
made, right-click its row
under *Analysis* in the Browser: **Flip Section Analysis**, or **Hide**.

The results of these commands are in the design's length unit
(**Manage › Design › Units…**): the panel's numbers, the legend in the
lower left corner of the view, the labels at the markers and the text
when the pointer rests on a colored point or face. In an inch design a
Point Cloud Deviation's RMS reads *0.0138 in*, a Zebra's stripe areas
are in in² and a Curvature Map's curvature reads *5.08 1/in (radius
0.1969 in)*; a mm design reads as before. When you change the unit, a shown
analysis and an open panel show the new unit. The fields where you type
a value keep their own unit.

**Insert:** Insert from Library, Insert Component, From an Open
Design, Component from Web and Insert Board; then Import and Insert Mesh;
then Insert DXF, Insert SVG and Insert Points; then Image Reference and
Point Cloud ([Point clouds and Point Cloud
Deviation](modify-features.md#point-clouds-and-point-cloud-deviation)); and last Decal. The
toolbar has one button, Insert from Library; the others are in the
group's menu. To
calibrate an image reference, right-click its row in the Browser:
**Calibrate Image Reference**.

**Render:** Render Image ([Render Image](appearances-and-rendering.md#render-image)). Everything about
making the design, by manufacturing method, is on the Make tabs
([Make](make.md#make)).

### The Surface and Sheet Parts tabs

Surfaces and sheet parts have tabs of their own, after Solid. Each tab
starts with **Create Sketch** and ends with the Solid tab's **Construct**
and **Select** groups, so that you can make sketches and planes and
choose what to select without going back to Solid.

**Surface** ([Surface modeling](more-features.md#surface-modeling)):

- **Create:** Create Sketch; from profiles: Surface Extrude, Surface
  Revolve, Surface Sweep, Surface Loft, Surface Helix; from edges: Patch,
  Ruled Surface, Boundary Surface, Blend Surface; Offset Surface. Buttons:
  Create Sketch, Surface Extrude and Patch.
- **Modify:** Trim, Untrim, Extend; Stitch, Unstitch, Flatten, Reverse
  Normal;
  Match Surface, Fair Surface, Rebuild Surface; Thicken, Boundary Fill.
  Buttons: Trim and Thicken.
- **Curves:** 3D Curves (lines, arcs and splines drawn in a new 3D sketch,
  see [3D sketches](sketches.md#3d-sketches)); the curves that go with
  surfaces: Curve on Face, Isoparametric Curve; Blend Curve (a bridge
  between the ends of curves or edges), Intersection Curve (a curve from two sketches at an angle, where
  surfaces or bodies meet, or a plane's section), Silhouette Curve (where
  faces turn away from a direction), Projected Curve
  (curves projected onto faces); Offset Curve; Helix Curve, 3D
  Equation Curve, Composite Curve and Curve Through Points; Point Along
  Path (also in Construct). Buttons:
  Curve on Face, Blend Curve, Intersection Curve and Offset Curve. Both
  Curves menus, this group and the Solid tab's Create › Curves, list the
  same curve commands; each command is the same command in both, with its
  one shortcut.
  See [Curve on Face](create-features.md#curve-on-face), [Offset Curve](create-features.md#offset-curve)
  and [Silhouette Curve](create-features.md#silhouette-curve).

**Sheet Parts** ([Sheet metal](more-features.md#sheet-metal), [Sheet parts by material
and process](make.md#sheet-parts-by-material-and-process)): the parts made of
sheet metal, board (cardboard, corrugated board, folding carton) and
laser-cut sheet such as plywood. The part's material and process decide
its folds, joints and output. Earlier versions called this tab Sheet
Metal; the commands keep their names.

- **Create:** Create Sketch; Face, Flange, Contour Flange, Hem, Convert to
  Sheet Metal, Lofted Flange, Contour Roll, Swept Flange; Bend, Fold,
  Jog, Bump Bending.
  Buttons: Create Sketch, Face, Flange and Bend.
- **Modify:** Sheet Cut, Perforate, Bead, Extend, Punch; Corner Relief, Corner Round, Corner
  Chamfer, Corner Seam, Rip; Unfold, Refold, Flat Pattern, Show Flat Pattern, Bend Order;
  Export Flat Pattern and Export Bend Table (also on the Laser tab);
  Send to JLCCNC Sheet Metal.
  Buttons: Unfold and Flat Pattern.
- **Rules:** Sheet Rules (a button) and Edit Sheet Rules, also on the
  Manage tab.
- **Inspect:** Folding (a button).

### The Manage tab

The **Manage** tab, after Make's tabs, holds what belongs to the whole design
rather than to its shapes:

| Group | Commands |
|---|---|
| **Parameters** | **Edit Parameters…** ([Parameters and expressions](browser-timeline-and-parameters.md#parameters-and-expressions)) |
| **Configurations** | **Configurations…** ([Configurations](configurations.md#configurations)) |
| **Materials** | **Edit Materials…** ([Materials](appearances-and-rendering.md#materials)), **Edit Appearances…** ([Appearances](appearances-and-rendering.md#appearances)) |
| **Libraries** | **Components in This Design…** (the design's library components: versions, sizes, updates, bill of materials), **Publish to Library…** (the design added to a library of your own), **Library Manager…** (your libraries put together and sent to the Community library) ([Component libraries](libraries.md#component-libraries), [The Library Manager](libraries.md#the-library-manager)) |
| **Share** | **Publish Design to MitCad Cloud…** (a copy of the open design as a MitCad Cloud project of its own, [MitCad Cloud projects](files-and-projects.md#mitcad-cloud-projects)), **Web Viewer…** and **Update Web Viewer** (the project's web pages, [A project's viewer](outputs.md#a-projects-viewer)) |
| **Output** | **Bill of Materials…**, **Cut List…** and **Welds…**, the same lists as the Build tab's Output group |
| **Rules** | **Sheet Rules**, **Edit Sheet Rules** ([Sheet metal](more-features.md#sheet-metal)), **Plastic Rules** (Plastic Feature on its Plastic Rule type) |
| **Design** | **Recompute All** (every feature computed again), **Units…** (the design's length unit, its Sketch length decimal places, trailing zeros and angle decimal places, and how lengths are shown, [Units](browser-timeline-and-parameters.md#units)), **Export on Save…** (the STEP, STL and 3MF files each save of the design writes, [Export on Save](files-and-projects.md#export-on-save)), **Design Properties…** ([Properties](components-and-assemblies.md#properties)), **Optimize Design…** (what the design keeps that nothing uses, removed in one step, [Optimize Design](files-and-projects.md#optimize-design)) |

Every command of the tab has a button of its own (Edit Sheet Rules, which
opens the same panel as Sheet Rules on the selected sheet's rules, is in
the Rules menu, Web Viewer… and Update Web Viewer are in the Share
menu, and Cut List… and Welds… in the Output menu, under the group's
name). The **Material** and **Appearance** tools, which give
bodies a material or a look, are in Solid › Modify; Material is also on
the Make tabs.

Edit Parameters and Configurations are also in the Edit menu, Edit
Parameters on the navigation bar too, Design Properties and Optimize Design in the File
menu, the Libraries group's commands in **Tools › Libraries** (which
also has **Submit to Community Library…**), and the Share group's three
in **File › Share**. They are the same commands in both places, available
at the same times: Publish Design to MitCad Cloud… follows MitCad Cloud
being on or off and your sign-in, and the web viewer's two work in a
project that keeps versions. The libraries themselves (**Material Library…**, **Printer Library…**,
**Process Library…**) and **Library Sources…** are in **Tools ›
Libraries** only. Its **Insert from Library…** opens the same window as
**Insert from Library** on the toolbar.

Publish Design to MitCad Cloud… makes the copy a project at once, with no
review. That differs from **Submit to Community Library…**, which sends
a library of your own, not a design, and puts its new version through a
review before it is public. The card of Publish Design says this in a
line under its title.

### The context menu

The right mouse button opens the context menu. The menu holds the
commands that fit the selection, Edit (of a feature) and Repeat (the
last command, its panel with the settings of its last OK; the selections
are what you selected before, or empty). The commands are in submenus by kind: **Solid**, **Build**
(on Build components) and **Construct**. When only one command of a kind
fits, the menu itself shows it, with no submenu.

In a submenu, the first commands are the ones that the selection alone
completes. On a face these are Press Pull, Fillet, Chamfer, Shell,
Offset Face and Delete Face. Then **More** holds the commands that need
more selections: Draft, Hole, Joint and Loft. When there is only one of
these, or none before them, they are in the submenu itself. **More** also holds Box,
Cylinder and the other creation commands that would only stand on the
face. Commands for surface bodies (Untrim, Unstitch, Flatten, Reverse Normal and
others) show on surface bodies only.

**Move/Copy** is an entry of the menu itself, near Edit, when the
selection is bodies or components (not in Solid). It starts with them
selected. Select a body or a component in the Browser, then right-click
it in the view: the selection stays, and the menu is the one of the body
or the component. A face of a body that is not selected selects the
face, and a face has no Move/Copy.

A mesh body (an imported STL or OBJ file, or a mesh a mesh tool made) is
the exception: right-click its triangles, selected or not, and the menu
has **Move/Copy** near Edit. It starts with the whole mesh body, as the
body's row in the Browser does: a mesh body of a placed component moves
that component (Move Object: Components), and with Move Object set to
Bodies, **Create Copy** keeps the mesh where it is and moves a copy of
it. The other entries of the menu stay those of the triangles you
right-clicked.

**Look At** shows before Measure when you right-click a planar face, an
origin or construction plane, or a sketch. It turns the view to look
straight at what you right-clicked. This also works for a face of a
component, of a linked design or of an imported model. A curved face and
an edge have no Look At.

A planar face and a plane come out upright, as for a new sketch on them:
the design's Z axis points up, or the Y axis on a horizontal face or
plane. It does not matter how you had turned the view before. A sketch
shows as it does when you edit it.

**Delete** removes a whole thing, in one undo step. The thing is one
of these:

- A Build member, with what it added
- Its spacing set
- The body
- The component (its occurrence)
- The feature that made the face

**Show Surrounding Bodies** shows when you right-click a body, or a
face, an edge or a vertex of it. It shows the hidden bodies 1 mm or less
from that body, and chosen again it hides them again ([Browser](browser-timeline-and-parameters.md#browser)
says more).
