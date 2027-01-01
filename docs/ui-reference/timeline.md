# Dragging, History and Timeline

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

**Dragging Browser rows** (mitcad#2103, mitcad#2104, mitcad#2532,
mitcad#3194). While rows are dragged, the Browser draws where they would
go on the row under the pointer: a 3 px line before or after the row when
they go among its siblings (before it in the row's upper half, after it in
the lower half; on a sibling component's row only its top and bottom
edges, 30 % each, its middle being a parent change), a frame around the
row when they go into it; both in `DropAllowed`, or in `DropRefused` with
the no-entry cursor where they may not go, and a refused drop changes
nothing. Component rows go into another component's row or the root's as
their new parent (mitcad#3194): the model decides, as it does for Move to
Component, and the target's name takes the frame's color too; where it
refuses, its reasons, in words, are in a note under the row (over it at
the view's bottom) while the rows are over it: a box in `Raised` framed
in `DropRefused`, the text in `Text`, wrapped to the view's width. A
dropped parent change that needs a choice (a rigid group's other
members) asks it before anything changes, as the dialog would. A drag moves rows only where their order
or their container means something to the model, and the line stands
for that place: component rows among their siblings and into folders,
bodies into body folders, a lathe setup's block of manual G-code among
its own setup's operations and blocks (the line under the setup's own row
being the program's start). A row whose place belongs to another owner is
refused there rather than moved with a second meaning: a block of manual
G-code is not dragged into another setup, whose operations it does not
follow. One drop is one undo step. (A CAM operation's drag, mitcad#1013,
still shows only the closed hand, onto the operation whose place it
takes or the setup it goes last in.) A selection set's row
(mitcad#3261) takes any rows a set takes, also of several kinds at once,
as links: the frame and the set's name in `DropAllowed` while the set
lacks one of their items; in `DropRefused` otherwise, with the note
saying why (the set has them all already, or they are no rows a set
takes). A set's own item rows are links and are not dragged.

**Dragging parameters in Edit Parameters** (mitcad#4501). User parameters
dragged in the Parameters table show the Browser's frame around the row
under the pointer, the rounded 2 px frame of a drag into a row, kept
inside the view: in `DropAllowed` where a release puts them in a group
(a group's row, a parameter's row in it, the User Parameters row), in
`DropRefused` with the no-entry cursor where it changes nothing (Model
Parameters, Published, the grouped views); a refused drop changes
nothing. No line between rows: the table's order is the sort's, not the
user's. The frame follows the row under the pointer while the view
scrolls or opens a group during the drag, and goes over blank space, when
the drag leaves or is canceled, on the drop and when the rows are built
again. Any other table that takes dragged rows into its rows follows the
same rule.

**The History list** (mitcad#2427, Preferences › Browser and Timeline ›
Timeline: History list) is the timeline as a tree of the left column, under the
Browser: a row per timeline item, the first at the top, painted by the
Browser's own row delegate (`browser/BrowserRows.hpp`: no second
painting of a row), so its selection band, owner's mark, component bar,
fx badge and eye are the Browser's, the eye where **Browser Show eye**
puts the Browser's. A feature's state is its name's color role and the
level's badge on its icon, as in the Browser (failed, warned); a
rolled-back or suppressed feature has the hidden rows' gray, a suppressed
one is struck through; a search match has a tint of the search's color.
A timeline group is a folder row (Tree indentation, its fold arrow) with
its features under it; a run of features the filter hides is one gray
row. The marker is a 2 px bar between two rows in the strip's marker
color, its handle at the bar's left end in the handles' color; a press
within 4 px of the bar takes it. Its buttons (playback, filter, search)
are one row above the list at its left, and the search's field a row of
its own under them, as wide as the panel.

**A cell that stands for several features** (mitcad#4578, mitcad#7328:
the Build mounts one operation of Mount Component made): one timeline
cell, and one History list row,
for features that need not be one run (a mount's joint, its points and
holes, its fasteners' parts and joints), read from what made them, never
a timeline group. The mounts of one operation are a single mount, a Count
set, the copies of a pattern or a mirror with the mount they copy, or all
that one panel mounted with Shift+click on Mount.
It is a container for what one operation did: besides
the features the operation made, it holds what it packed with them
because they came from it (a mount: the mounted component's mount setup
frames, made for the mount or carried by a copy it pasted, and the own
features of a copy the mount made), none of them left beside it. What
several such cells share is in the earliest one only. It stands where its leading feature is (the mount's
joint, of several mounts the first one's), with its tool's icon and its
text ("Mount Bracket", of several mounts "Mount Bracket × 5"); its members
have no cell or row of their own beside it. Its state is the worst of its
members', as a folded group's, and it is selected, marked or found when
one of them is. With the timeline marker between its mounts, the right
half of its icon is dimmed and its row says how many are rolled back
("Mount Bracket × 5 (2 rolled back)"); the playback buttons stop there, a
drag of the marker only while each mount is shown.
A click edits the whole (the tool's panel) and selects the cell, a
double-click does the same; where the mounts are edited each on its own
(a pattern's or a mirror's, those of Shift+click), the click shows each
mount instead. It is not dragged, and its context menu is
its leading feature's, with what a member's menu offers for the whole: a
mount whose points and holes are out of date shows their warning on the
cell, and the cell's menu offers **Bring the Holes Along**, for all its
mounts that are out of date. **Separate into Features** in the menu ends
the whole, after a Warning dialog: its features stay, and the tool no
longer edits them. A cell of several mounts has **Show Each Mount** there,
no Rename and no Suppress When…, and Edit Feature only for a Count set.
**Delete** on it deletes the whole, never its
leading feature alone (a mount: everything it made goes, the component
stays where it is; of several mounts, all of them), in one undo step,
without asking.
**The mounts inside a cell of several** are a tree, folded at first, its
folds kept with the design. In the strip an arrow before the cell shows
each mount's own cell, under a band as an open group's; a click on the
arrow or the band folds them again. In the History list the row's arrow
is the same fold: under the row is one for each mounted component, by its
occurrence's name ("Bracket:1"), and the arrow of each opens the mount's
items, as the list below names them. A click on the open row edits a
Count set, and selects all the mounts of another operation. One mount's
cell or row is that mount's alone: its Delete removes only that mount,
and its menu has **Take Out of Set** too, which makes it a mount of its
own and asks first (a Warning dialog) only when the others of a Count set
lose their even spacing by it. A mounted component's menu in the Browser
and in the view has Take Out of Set and Separate into Features for its
mount.
**The pointer resting on it** opens, instead of a tooltip, **a list of
what it contains** right above the cell (below it when there is no room
above): a card of the tool cards' template (*A list that opens on hover*
in [Cards](cards.md#14-cards)), its title the card's header, and a row per
member, icon then words, members of one kind together in a fixed order
(the joint, the points, the holes, the component, its setup frames, a
copy's own features, the fasteners). For several mounts it is their tree:
a row per mounted component, as in the History list, folded each time it
opens; a click on a row's arrow opens the mount's items under it, and the
list stays open and as large as it is, its rows scrolling. Each row says
what the item is and
its name ("Hole: Hole 2", "Mount setup: mount:base"), never an id, and
starts with the colour mark of the component it belongs to: the
timeline's component colour, as the Browser's bar (none for the root's
features, as the timeline's cells, and none while None is chosen in
Component colors), so that a row in the mounted component reads apart
from one in the profile. The
pointer on a row marks that item in the view as a timeline cell's hover
does (a mounted component's row: the component and what its mount made;
the cell of several mounts: all of them); a click on a row edits that item
(a mounted component's row: its mount, or the Count set it is in), and a
right-click on a row of the tree opens its mount's menu. Where editing an
item on its own
ends the whole, the click asks first (the Warning dialog above) and opens
the item's own panel on Continue; of several mounts it ends only the
item's own, and the others stay together. An item the whole holds but does not
write over (a setup frame, a copy's feature) is edited directly, without
asking, the whole kept. Delete on the cell leaves those items, loose
again. The list closes a moment after the
pointer has left both the cell and the list, on Esc and when a row is
clicked (not its arrow) or its menu opened.

**A sketch's work steps above the timeline** (mitcad#5214, Preferences ›
Browser and Timeline › Sketch steps: Above the timeline): while a sketch
is edited the timeline stays in its place, for reading only (hover and tooltips, no
click, drag or key taken), the edited sketch's cell drawn as a selected
one. The step list goes above it without changing the size of any panel,
card or the view: over the view in a capsule card of the bar's template
right above a strip in the design window, centered over the sketch's cell
and moved inward at the timeline's ends; at the top of the timeline's
place (over its buttons' row) for the History list and for a timeline in
a window of its own. Outside sketch mode a sketch's steps are a list that
opens on hover (*A list that opens on hover* in [Cards](cards.md#14-cards)) above
its cell, its title the sketch's name, for reading only: a click on a
step opens nothing. For the History list it is not placed by the row but
at the top of the list (mitcad#5817): right above the list's buttons' row,
as wide as the list, up to two rows of steps (more scroll), never over the
rows, the buttons or the marker; in the design window it lies over the
panel's title and what is above it, in a window of its own the window
grows upward by a room at the top of the timeline's place and gets its
place back when the card goes. Nothing under a resting pointer moves when
the card comes or goes, and a selection's card comes after a double-click's
time, so that a double-click that opens the sketch finds no card in its
way.
