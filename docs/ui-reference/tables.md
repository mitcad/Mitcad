# Editing rows, printed lists and grids

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

**An empty list says how to fill it** where the way is not in sight
(mitcad#2083): one short line, "No … yet." and the action, in the
placeholder text color at the view's top left (the Configurations
window's Options and Rows, the Render Appearances panel's Favorites:
*No favorites yet. Right-click an appearance to add it to Favorites.*;
the Projects panel, which lists the open projects only, with none open,
mitcad#2469: *No project is open. Open a project's design, or a project
with Open Project or from the Start page, and it is listed here.*).
A list that is empty only because a search or a filter matches nothing
needs no text.

**A table whose rows are typed adds them in an empty row** (mitcad#2202,
the Parameters window's User Parameters): the group ends in one empty
row whose first cell shows what it makes ("New parameter") in the
placeholder text color, last whatever the sort and hidden while a search
or a filter narrows the rows. Its cells are edited in place; Tab goes to
the cell typed next (the name, then the value) and Shift+Tab back; Enter
makes the row, which then takes its place, and a new empty row takes the
keyboard. What is refused stays typed in the row with the reason in the
window's message line; no button or dialog of its own adds a row.
The one exception to "last" (mitcad#4495, GitHub mitcad/Mitcad#1575): a
group of the user's own (a Parameters group) whose context menu's
**Add User Parameter** was chosen gets its empty row at the top of the
group, after its subgroups, so that it is typed where the user pointed;
the row made takes its place in the sort within that group. Each such
row keeps what was typed in it while another one is typed in, and one
with nothing typed goes away when another one takes the keyboard.

**A row's delete button** (mitcad#2202): a flat button with the `delete`
icon at the end of the row, in a narrow column of its own that sorts
nothing, on every row that can be deleted; the column's header is the
same icon, its tooltip saying when a button is dimmed (mitcad#5632). It
takes no focus. While the
row cannot be deleted it is disabled, its tooltip saying in words what
keeps it. Deleting asks nothing where Undo brings the row back. The
button is matched by **Delete** on the row's context menu and by the
Delete key (also Backspace on macOS) on the selected rows while the
table has the keyboard and no cell is edited (mitcad#3177): the same
delete, one undo step for all the rows, and while a row cannot be
deleted the menu's Delete is disabled with the button's reason as its
tooltip and the key says that reason in the window's message line.

**A model path in a list** (mitcad#3255, Edit Parameters grouped by
model location): the names of its places from child to parent (the
sketch, the feature, the body, the component's occurrences up to the top
one), joined by an en dash between spaces (`Sketch1 – Extrude1 – Body1 –
Peg:1 – Asm:1`); a place that does not apply is left out, never shown
empty. A right-click on one of the names offers that name's own entries
(Find in Browser, Find in Timeline) when it has the destination; a
right-click elsewhere on the row offers each name's in a submenu named
by it; a row without a model place offers none.

**A window of its own takes the design's Undo and Redo** (mitcad#3177):
a separate window that changes the design (Edit Parameters) handles the
main window's Undo and Redo keys, as configured, while its table or list
has the keyboard, and runs them as the main window would (an open
panel's own steps first); a cell's or a field's editor keeps the same
keys for its own text.

**A window's message line takes no room while it is empty**
(mitcad#2202): it is shown with its text and hidden again when the text
goes, so the rows above it and the buttons below it do not move apart
by an empty line.

**Columns: the name keeps its room** (mitcad#2096). In a list with
several columns, the name column (the command, the item) stretches and
takes the room left; every other column is as wide as the longest text
its rows show, never as wide as the longest text it could show (Keyboard
Shortcuts' Context once took the width of all four contexts joined and cut
the commands to "Ke…"). The view is never narrower than its name column's
longest name needs beside the other columns, so the window's smallest
size still shows whole names (`ShortcutDialog::fitColumns`).

**A list's header gives way to its rows** (mitcad#5158). A list in a
panel whose height follows the room the panel has (a drawing view's Shows,
with its Hidden and Tangent check boxes beside the names) shows its column
header only where the room has the header and the list's least rows
together; in less room the header is hidden and the rows keep the room, so
the list at its least shows as many rows as a list without columns and the
panel does not scroll because of it. The columns keep their widths with
the header hidden, and each box's tooltip names its column
(`DrawingWorkspace::addShows`). A panel with a box column beside its names
is no narrower than before, and the name keeps its room there too
(mitcad#5377): while the list is open, a panel whose width the user drags
is at least as wide as the list's longest name needs whole beside the box
columns (every row's, also under a folded one, so that unfolding a row
does not widen it; up to the panel's widest); the width the user chose is
kept and comes back when the list is folded or the panel shows something
else (`DrawingWorkspace::fitPanelWidth`). Each box of a row is reached
from the keyboard: a click on a row makes its name's cell current, Right
and Left move the current cell between the name and the boxes, Up and
Down keep its column, and Space checks or clears the current cell's box
(`ShowsTree`). On a row with rows under it, Right on the name keeps the
tree's own meaning (unfold, then into the first row); that row's boxes
are reached by Up and Down from the boxes beside them.

**On paper the name keeps its room too** (mitcad#2116). A printed list
(the Cut List, Bill of Materials and Sheet Metal PDFs and prints, the
Keyboard and Mouse Overview's cheat sheet; `app/build/ListPages.cpp`)
has the page's fixed width, so when its columns are too wide together:

1. The other columns close up: each keeps its longest text and its gap
   after it shrinks from two average characters to one.
2. The name column (`ListTable::nameColumn`: the component, the command)
   takes the room left, and a name longer than that wraps whole onto a
   second line, broken after a word; the other cells of its row stay on
   its first line.
3. Only when the page still cannot hold the table is anything cut, with
   "…": a name longer than two lines at the end of its second line, and,
   when the other columns do not fit beside a name column of its header
   and a third of the page, the widest of the other columns, narrowed to
   one width. A short column and a header are cut only then.

A table that goes on to the next page repeats its caption there with
"(continued)", and its column header and rule under it (one shared
header at the top of each page where the tables share their columns).
The pages are laid out and painted in a fixed 1200 dpi reference scaled
to the device, with the fonts sized in its pixels (`kReferenceDpi`), so
that the saved PDF (300 dpi) and every printer give the same rows on each
page, the same column widths and the same lines; the rule under a header
is 0.25 pt on every device (`kRuleWidth`).

The ctest `repo.tree-indentation` (`tools/tree-indentation-check`) reads
the sources of `app/` (comments and strings left out) and fails on a
`QTreeView` or `QTreeWidget` made without the helper, counted per file
name (`Name.hpp`, `Name.cpp` and `Name.mm` together), and on any
`setIndentation(` or a number given to `indentationPerLevel` outside
`PanelTree.hpp`. A view that must differ is a recorded exception with its
reason (`kAllowed` in `check-tree-indentation.cpp`): today only a UI
test's fixture in `platform/macos/NativeTestInput.mm`.
`repo.tree-indentation-self-test` checks the scan on planted sources,
among them a view made without the helper.

**A grid's tile** (mitcad#5613; the component picker, Insert from
Library). A tile is its picture, its name under it and a dim line (its
sizes, system or library) under the name. The name shows whole in up to
two lines, centred, broken between words (inside a word only when the word
alone is wider than the tile); only what is left after the second line is
elided, at its end. The designs of one library often share a leading word,
so the words after it, which tell them apart, are the ones that must show:
at the default tile size and the default text the names of a library's
designs read whole without hovering. The tile is as high as two name lines
and the dim line, whatever the name, so that the rows line up; its text
width is the picture's and a little more, and at least about 17 characters
of the text's font, so that a larger text size widens the tiles rather
than cutting the names (`tileBox`, `tileTextWidth`, `tileNameLines` in
`library/PartGridLook`). A design without a picture shows the component
icon in its theme's colours, muted (0.7 opacity, its outline still at
least 3:1 on the tile) and centred at half the picture's size
(`paintNoPicture`), so that it reads as "no picture" on both themes; only a
picture still being read is the plain faint rounded square
(`paintLoadingPicture`). A component of a library not fetched yet has no
picture until it is fetched and shows the component icon too. Every tile
is a component (or one row of one): a whole library is never a tile, as
Insert from Library lists a library's components before it is fetched
(mitcad#4070), so the grid has no group of libraries to get (mitcad#5879).
The Gridfinity look run pictures the loading square beside a design
without a picture (mitcad#5850).
`part_grid_look` in app.unit checks the names' lines at several text
sizes, and the placeholders on both themes.
