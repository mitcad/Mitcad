# Top bar and quick access

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

## 12. The top bar

One flat bar across the window, 36 px high (`kFloatingRowHeight`),
controls 30 px high, 12 px between its groups and at its ends. Nothing is
painted behind it but the window; its groups are pills of the card
radius only where they are a pair or a menu.

From the left: **one left group** (mitcad#2129), then the open
documents' tabs and their list button ˅; at the right Boost development (while shown), the
Discord pill (mitcad#2123, mitcad#2159: Discord's mark on its blurple
and a ×, as high as the Boost pill; while shown, whether Boost is or
not), the
project and assistant indicators (compact icon buttons with a ˅, their
text in the tooltip), the chat, Preferences, ? (Help) and the version.

**The bar's caret ˅** (mitcad#5008) is one mark, drawn by one helper
(`app/framework/CompactCaret.hpp`), never a character of the font: a thin
˅ 6 × 3 px, a 1.5 px round pen in the window text at alpha 190 (90 on a
disabled button), no fill. The compact indicators draw it in a 12 px room
after their icon, the open designs' list button at its middle. A new
button of the bar that shows a ˅ draws it the same way.

**The left group** is the quick-access group (`QuickAccessGroup::
setTopBar`), flat on the bar, its buttons the command buttons' size and
2 px apart, a hairline after Home and before its add button:

- **Fixed:** ☰ (the menus) and Home. They are always shown, never fold
  and have no remove entry; their right-click gives the group's menu.
- **Default items**, in this order until the user moves them: File ˅ (the
  File menu, a text button), New Design, Open, Save, Design Properties,
  Print, Undo, Redo. Each can be removed (Remove from Quick Access in its
  right-click menu, or its check cleared in the add button's menu) and
  added back, which puts it at its default place again. Print shows only
  while something prints (a drawing or the rendered view), as in the File
  menu.
- **Added commands** (Add to Quick Access from a toolbar button or a
  command search result, or a check in the add button's menu) go to the
  group's end, in the order added.
- **Moves** (mitcad#6694): an item's right-click menu has **Move Button
  Left** and **Move Button Right** before Remove from Quick Access, as a
  toolbar button's has. Each moves the item one place among the items in
  sight, and is left out where none is on that side. Items folded into the
  add button's menu, and Print while nothing prints, are passed over. ☰,
  Home and the add button never move, and there is no edit mode and no
  drag. The order is kept after a restart and is the same in every window
  and in both layouts. Reset to Default gives the default order back.
- **The add button** (⋮) at the group's end: the File Menu check, the File,
  Edit, View and Tools menus' commands as checks, Reset to Default and
  Hide Quick-Access Toolbar. Hiding hides only the added commands: ☰,
  Home and the default items stay.
- **Narrow windows:** the items fold from the group's end into the add
  button's menu, first in it; the document tabs and their ˅ keep their
  room.
- What the bar shows itself (Preferences) is never a button of the group
  as well.

The Docked layout has the same top bar on Windows and Linux (mitcad#2082):
the same class (`TitleBar`), controls, order, flatness and fonts, at the
window's top above the toolbar panel and the docks, with the window's
own title bar as in the Floating layout, the same left group. Neither
layout has a menu bar row there: ☰ holds the menus, File and ? drop from
the bar (File from the ☰ while the user removed File ˅), and the
menus' keys open them from it. The two layouts differ only in cards
(Floating) against docks (Docked) and in the toolbar panel spanning the
window (Docked) instead of floating between the view's margins. Where
the system shows the menu bar (macOS) the Docked layout keeps its own
toolbar without this bar: Undo, Redo, the quick-access group, Boost
development, the Discord button and the command search at its tab row's
right end.

A document tab in the top bar is as wide as its name in the wider of the
two weights it is drawn in (Regular, and DemiBold on the shown design's
tab), so it keeps its width when it is shown, plus its × and padding, up
to 240 px for the name: a short name ("Untitled", "Bracket") is always
whole, only a longer one is elided in the middle (mitcad#2060,
mitcad#2082). The row narrows the tabs to their elided names only when it
has no room for them. The tab measures its name again whenever the name,
the font, the theme or the bar's place changes (the first design opened
in a window, the bar moved into the top bar), and the row gives it that
width: a tab never keeps a width taken in an earlier font or style
(mitcad#5570).

**The open designs' list button** (mitcad#4515): a button with the
indicators' caret ˅ (mitcad#5008, "The bar's caret" above), as high and
as wide as the row's text buttons, right after the last tab, shown
whenever two or more designs share the window, not only when the tabs
overflow. Its width is its own, taken before the tabs are laid out: it
never leaves the row, also at the narrowest window. Where even the
narrowed tabs do not fit, the first ones leave the bar (no scroll
arrows) while the shown design's tab stays in sight; the ˅ lists every
design. Its list (also **Window › Open Designs…**) is a pop-up under the
button, its right edge at the button's: a search field that takes the
keyboard, then the window's designs in tab order, one line each (a ✓ on
the shown one, the color dot, the name, • while edited, the folder of a
design whose name another one has too, in the quieter text), a hairline,
and the other windows' designs under each window's name in the quieter
DemiBold. The selected line has the chosen tab's look (a block of the
accent, its text in `AccentText`), a hovered one `HoverFill`. Next
Design's list (held Ctrl+Tab) is the same pop-up without the search
field, centered on the window.

**The active design's tab** has the chosen tab's look, as the toolbar
panel's shown tab (mitcad#2426): a block of the accent (`accentColor`) of
the control radius, its name in DemiBold and its × in the color for text
on the accent (`AccentText`) — white on the light theme's blue, dark on
the dark theme's lighter blue. The other tabs are flat on the bar, their
names in the quieter text, a hovered one on `HoverFill`. Never a faint
tint of the text for the active tab: beside the hover fill it did not
tell which design is active, in either theme.

**The tabs stay usable** whatever the shown design's state (mitcad#3411):
a design that takes no input for a while (one lent to Edit in Place)
disables its content, never the row's document tabs and their ×, and
its notice offers the way to where it is edited (**Show holder.mitcad**).
