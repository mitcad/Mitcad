# Toolbar and workspace layout

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

## 13. The toolbar panel

Under the top bar, across the view between the view margins (the
Docked layout: across the window, above the docks, as far from the
window's sides and from the bar as the Floating layout has it from the
view's), the same height in every workspace (logged `Ribbon panel height DESIGN: N`, equal
for Design, Make, Render and Drawing), unless the user hid it.

**Hidden** (View › Toolbar Panel, `Ctrl+F1`; mitcad#2426): in either
layout the panel goes and the view takes its height (Floating: the cards
and the view's free area move up under the top bar; Docked: the view and
the docks). The top bar stays. One setting for every window, new ones
too, kept between starts. While hidden, the pointer resting about 300 ms
on a band 4 px high under the top bar shows the panel **over** the view at
its usual place: nothing under it moves (Floating: over the cards; Docked:
over the view's top, on the window's color). It goes again once the
pointer has left it and no menu, pop-up, dialog or command panel opened
from it is open; a held mouse button (a drag of the view across the edge)
shows nothing. A command started from it keeps it while its command panel
is open (mitcad#2472); the panel then takes its room as when shown (the
cards and the docks below it), because over them it would cover the top
of that command panel, and gives it back when it goes after the command
ended. A command started otherwise (its key, the command search) while
the panel is hidden neither shows nor keeps it.
The way back is always there: the View entry, the key, the edge; the
first hide says it once (Information, in the message band or the status
bar). The Start page hides the panel in either case; leaving it gives the
user's state back. The panel is never moved to another edge of the window
or floated (declined on GitHub mitcad/Mitcad#571).

The workspaces: **Design** (the
Solid, Surface, Mesh, Sheet Parts, Assembly, Build and Manage tabs), **Make** (a tab per
manufacturing method: 3D Print, Laser and CNC; its entry in the list
reads "3D Print · Laser · CNC"), **Render** (its stages) and
**Drawing** (an open drawing's tab). A model workspace opens on the tab
shown last in it, at first on its first tab.

- **The workspace block** at its left: a block of its own (card material,
  card radius, no accent line), about 84 px wide: the workspace's icon,
  its name, "Workspace ˅" under it; one line where the panel is only its
  tab row. 8 px to the card beside it. Over the Start page (Home) the
  panel is hidden in either layout, the top bar's design tab leading
  back. The macOS Docked toolbar (no top bar) has the same block at its
  left, as high as the tab row and the groups' row together; its tab row
  starts with the Start tab (it has no Home button) and over the Start
  page shows the tab row alone, or nothing while the designs' tabs show.
- **The card** beside it: its first row the workspace's tabs as plain
  names (the shown one on a filled accent rectangle of the control
  radius), the + of the tabs' menu, and at the row's right end the
  command search field; a hairline under the row.
  While a design is edited in place, the labeled **Finish Edit in Place**
  button (the secondary capsule, as high as the tabs) stands right before
  the search field (mitcad#3617; the macOS Docked toolbar's tab row the
  same); it is the command's own and goes when the edit ends. Hidden with
  the panel, the other ways out stay: the message band's Finish, the root
  row's menu, the view's menu and Esc.
