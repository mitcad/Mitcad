# Groups, overflow and customization

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

- **The groups' row** under it: the shown tab's groups side by side,
  divided by a one-pixel line in the groups' spacing; each group
  its buttons with a short label under each icon (Preferences › Appearance ›
  Toolbar labels: Icons only turns the labels off; the toolbar panel
  shows them by default in both layouts; a long name's short label is a
  word or two of the name itself, so that the button and the panel it
  opens say the same: *Split* for Split for Print Bed, not *Bed Split*,
  mitcad#2691; never a word that reads as another button's of the same
  tab, as *Notes* beside *Note* did, and whole under its icon, the
  group's name completing it where needed: *Filters* in the Select group,
  mitcad#5574; *Add* for Add Annotation… in the Annotate group, mitcad#5919,
  where *Annotation* would read as the Annotations window's *Annotations*
  beside it; never the group's own name, which is no word of the
  command's) and its caption with ˅ under them, which opens
  the group's menu of all its commands. The buttons' icons are 30 px
  with 3 px around them and the thin outline ([Icons](icons.md#11-icons)); with
  Icons only the panel is lower than with labels, in every workspace and
  after a restart (mitcad#2092).
- **A tab's own content is groups too.** A workspace whose page is its
  own (the Render workspace's stage actions, mitcad#2013) builds it of
  the same parts (`Ribbon::createContentGroup`, `createContentButton`,
  `createContentSeparator`): icon buttons with their labels under them, a
  caption with ˅ under each group, the line between two groups, the
  groups' height. No plain text chips, no drop-down list and no free
  text in the row: a choice is an icon button with ˅ (its choices in its
  menu) or exclusive icon toggles (the chosen one checked), and a status
  is a group's caption (the Live group's "Live · 1717 × 1225 · 64/64"),
  as wide as its widest form so that nothing after it moves, its words in
  the caption's tooltip.
- **One height:** the tab row is as high as its tabs, the groups' row as
  high as the tallest group of any tab (`Ribbon::panelPageHeight`); a
  tab's own groups are that high as well.
- **Narrow windows:** the groups at the right collapse first (the first
  command's icon over the caption and ˅; with the labels shown, the
  command's label under its icon as on the row's buttons, mitcad#5503, so
  that no button of the row stands without one), then the last ones go
  into the » menu at the row's end.
- **Customize Toolbar:** each group's checkbox controls whether the toolbar
  shows the group. A hidden group takes no toolbar space and retains its
  button choices, pins and position. Its commands remain in command search.
  A visible group with no buttons still has a caption and menu. A submenu
  of several commands has its own **Show … button** checkbox before its
  commands: cleared, it has no toolbar button (neither split nor menu
  button) and stays in the group's menu; its commands' ticks keep the split
  button's choice for when it is shown again.
- **Buttons per group:** a group shows a button for each command where
  the tab has room and a few for the main commands where it has not, so
  that every tab fits a 1024 px window with labels; the rest are rows of
  the group's menu. The Make workspace's tabs are the pattern: every
  command of 3D Print's Slice, Printers and Prepare and of Laser's Export a
  button, CNC's groups one or two buttons each. The Assembly tab's
  Assemble group (mitcad#2859) has the room for nine buttons; the same
  group as a second place on the crowded Solid tab keeps three (New
  Component, Joint, Constraint). A wider group keeps every language's
  labels whole: a name too long under its icon gets a short label
  (`RibbonLabel`, translated in every catalog).
- **A tab's own groups first:** a workspace whose tabs share groups (the
  Make tabs' Materials, Annotate and Inspect) puts each tab's own groups
  first, the shared ones after them in the same order on every tab.

**Render in the Docked layout** opens from the workspace selector, as in
the Floating layout (mitcad#2082): the toolbar panel's on Windows and
Linux, the block at the macOS Docked toolbar's left. There is no Render
tab among Design's tabs in either layout (mitcad#2077 had one in the
Docked tab row before the selector came there).

- **The macOS Docked tabs in a narrow window** (mitcad#2079: the pill
  tabs of its tab row; the toolbar panel's narrow windows are above):
  each tab is its name with 8 px each side, as the title row's tabs. The
  row gives up room in this order:
  1. **Boost development shortens first**: when the tabs would not all fit
     beside its whole pill, it takes its compact form: the rocket and the
     × close together in its outlined pill (8 px before the rocket, 4
     between the rocket and the ×), its name and where it leads in the
     tooltip; the × still hides it. Its name is never cut, and the pill is
     never wider than the rocket and the × need. It takes its whole form
     back once every tab fits beside it. The Discord button after it
     (mitcad#2123) is its icon only, as compact as it gets: the row
     counts its width, and it neither shrinks nor squeezes the tabs.
  2. **Then the tabs fold**: the tabs at the row's right end go into a »
     right after the last tab in sight, and the + of the tabs' menu
     follows the » at the row's spacing, as it follows the last tab of a
     wide row (the tabs take only the room of the tabs in sight and the
     »; the rest is the row's free end). The »'s menu lists the folded
     tabs by name; the one chosen there is shown and comes into sight
     (another may fold for it). Start and the shown tab never fold, and
     the row never scrolls: every tab is in sight or in the »'s menu.

### The toolbar and the Tools menu

(The owner, 29.11.2026, mitcad#2774, refined in mitcad#2776.) **The
toolbar panel holds commands that start from the open design**,
including **managers that reach the user's libraries from the design**
(Edit Materials…, Printers…, Library Manager…): such a command works on
this design, picks for it from a library, or opens the user's libraries
on what the design uses. **Library sources and program-wide settings are
in the Tools menu** (and Preferences), not on the toolbar, because they
belong to the program and work with no design open; so is a command that
acts on a library rather than on the open design (Submit to Community
Library…).

- On the toolbar: Manage › Materials (**Edit Materials…**, **Edit
  Appearances…**), Manage › Libraries (**Components in This Design…**,
  **Publish to Library…**, **Library Manager…**), Manage › Share
  (**Publish Design to MitCad Cloud…**, **Web Viewer…**, **Update Web
  Viewer**: they publish the open design, mitcad#2777), 3D Print ›
  Printers (**Printers…**, **Processes…**), CNC › Setup (**Machines and
  Tools…**), Solid › Insert (**Insert from Library**), Assembly › Insert
  (**Insert from Library**, **Components in This Design…**, mitcad#2859).
  Tools › Libraries' **Insert from Library…** (Browse Components… until
  mitcad#4070) opens the same window as these buttons.
- In the Tools menu only: Tools › Libraries' **Submit to Community
  Library…**, **Material Library…**, **Printer
  Library…**, **Process Library…** and **Library Sources…**; **Tools ›
  Preferences…**, the shortcuts, the macros.
- A design-side command on the toolbar keeps its Tools menu entry when
  it has one (Components in This Design…, Publish to Library… and Library
  Manager… are in both, Manage › Share's three in File › Share too); an
  app-wide one does not get a toolbar button.

### Editing the toolbar

(The owner, 4.12.2026, mitcad#3396, GitHub #1005.) **The toolbar is
edited from the right-click menus of its buttons and group names, never
by a separate edit mode or by dragging the built-in buttons**, so that
nothing moves by accident:

- A group's name: **Move Group Left**, **Move Group Right**, **Show on
  Toolbar ▸**, **Reset This Group**, then the tab's **Customize
  Toolbar…** and **Reset Toolbar**.
- A button (a command's own button, a split button, a menu button or a
  pinned command's): **Move Button Left** and **Move Button Right**, the
  pair of the group's moves. Each is left out where the button has no
  neighbor that way (the first button has no Move Button Left, the last
  no Move Button Right), as nothing would happen; a pinned button folded
  out of sight is passed over. A split button moves as one unit, with
  every command of its submenu. The button's other entries follow (Pin
  to Toolbar, Remove from Toolbar, Move to Group…, …).
- An empty part of the toolbar panel (mitcad#5007, GitHub #1652): the tab
  row's free room (around the workspace selector and the command search),
  the page around and between the group cards, and a card's room that is
  no button or name open the tabs' menu of the tab shown, the same
  entries as the **+** after the last tab (the tabs with ticks, Customize
  Toolbar… and Reset Toolbar), in the Floating and the Docked layout. In
  the Docked layout a separator and the window's menu of its panels
  (Browser, Timeline, …) follow, so that the panels stay reachable from
  the toolbar; a dock's title row keeps the panels' menu alone. Controls
  with a menu of their own (the tabs, the buttons, the group names, the
  search field) keep theirs, and the workspace selector and the **+** open
  nothing on a right-click.
- A button's place in its group and the group's menu are separate: moving
  a button does not reorder the group's menu, which keeps the layout's
  order.
- A command moved or copied into another group (Move to Group…, Also Show
  in Group…), or pinned there, gets its button at the group's end; Move
  Button Left and Right then place it.
- What the user changes is kept in their layout layer, survives a
  restart, applies to every window and to both layouts (Floating and
  Docked), and Reset This Group (one group) and Reset Toolbar (the tab)
  take it back. A pinned button can still be dragged among the group's
  pinned buttons (mitcad#1084); a new way to change the toolbar is added
  to the right-click menus, not as a drag.
