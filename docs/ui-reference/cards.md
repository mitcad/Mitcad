# Cards, columns and selection

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

> Proposed or unsettled choices here are local observations pending review.

## 14. Cards

A card (`GlassCard`) floats over the view: card material, card radius,
a soft shadow. The left column's cards (Browser, Drawings, Render's
stage list) start at the view margin's left and one card gap under the
toolbar panel; the right column's (Render's settings) likewise at the
right.

**The left column** holds, from the top, the Projects, Configuration,
Published Parameters and Browser cards and, with Preferences ›
Browser and Timeline › Timeline: History list (mitcad#2427), the
Timeline card under the Browser's: titled Timeline, with its chevron, as
wide as the Browser's
card, its content with the Browser card's margins. The cards share the
column's height; the boundary between two of them is dragged and the
split kept (`floating/leftSplit`). Docked, the same order is the docks of
the left area: the Timeline dock is split under the Browser's dock
(two fifths of the column at first), the separator between them dragged
and kept with the docks' arrangement. Back to Strip, the Timeline card or
dock returns to the bottom.

**The Command card's width** (mitcad#5423, Floating): at the upper right,
`commandPanelMinimumWidth()` wide at first (mitcad#1846), dragged wider by
its left edge, the edge toward the view, as the Chat card is
(mitcad#3197): the right edge stays, never narrower than that minimum, at
most two thirds of the view, and kept for the next start
(`floating/commandCardWidth`), as the Docked panel's dragged width is. One
width for every command's card.

**An inspection's rows** (mitcad#5423, `ResultRows`): a list of found
items (Interference's pairs) has a header line of bold column titles
above its rows; the column it sorts by is a flat button with an arrow,
down while the rows are largest first (the default), up while reversed;
a click reverses them, kept while the panel is open. A row whose item has
a place in the view draws it stronger while the pointer is over it, and a
click chooses the row (drawn in `HoverFill`, its items in the selection's
colours) until it is clicked again; the inputs keep their picks. What the
whole list can do (Isolate) is a plain button under the rows, never the
panel's default button.

**While the History list's marker is dragged** (mitcad#3799, Floating),
the left column's cards keep the places and sizes they had at the press:
the one exception to "as high as its content" below. The rollback adds
rows to the Browser or takes them away at each step; a card that followed
them would move the list under the pointer, and the next small move would
pick another boundary. The design, the Browser's rows and the list keep
updating (rows the Browser gains may lie below its card's edge until the
release), the list still scrolls at its edges, and the cards outside the
column are laid out as usual. When the drag ends (released inside or
outside the list, or taken by a modal dialog), the column is laid out once
for the contents as they are then. Docked, the docks keep their places
anyway.

- **One header per card**: its title (0.95, DemiBold) and at most a
  folding chevron and a small badge or button at its right. No second
  title inside it. A card that the user shows and hides (a tool card
  such as Published Parameters, mitcad#2203) may have two: a button that
  opens the card's full window (its command's icon, 18) and then the
  close mark last (16), both on the cards' flat 24 px button. Docked, its
  dock's title row has the same window button before the docks' own float
  and close buttons, and its content the card's margins (mitcad#2691).
- **A card that edits what a window shows shows it as the window does**
  (mitcad#2691, chapter 7's *One of each*): the Published Parameters card
  is the design's form, compact ([A parameter form](forms.md#a-parameter-form)),
  with the form's labels, choices' labels and widgets, not a list of its
  own of names and expressions.
- **Content** 8 px from the card's sides and bottom, 4 px under the
  header; the card is as high as its content and never higher than the
  room (no long empty area).
- **The selection card stays compact** (mitcad#4624, proposed for the
  maintainers to confirm): its totals are one line each after the items'
  blocks, without a heading of their own, and only for two or more picks
  that add up; the lines Preferences › Selection card leaves out
  (Component, Body, Area, Volume, Mass, Material, Totals) are left out,
  never dimmed or shown empty; Mass and Material are off by default.
- **The selection card's step arrows** (mitcad#5212, proposed for the
  maintainers to confirm): Select Parent's up arrow over Select Child's
  down arrow, in a column right of the card's text whose top is the
  heading's row, on the cards' flat 24 px button with a 16 px icon
  (`select-parent`, `select-child`). They show while something is
  selected outside commands and keep no room otherwise; an arrow whose
  step cannot be made is dimmed, never hidden alone. The tooltip names the
  command and its wheel gesture.
- **The selection card's button rows** (Create, Component; mitcad#5574):
  icon tiles with the name whole under the icon, never elided. The tiles
  share the card's width; where it is too narrow for one row, they go on
  more rows, spread evenly (five as three and two), rather than cut a
  name.
- **Sections** are flat folding headings in sentence case; no framed
  group boxes (`RenderWorkspace::flattenSections` turns them into
  headings).
- **No horizontal scroll**: a card's content is as wide as the card; long
  names elide ([Lists and trees](lists.md#6-lists-and-trees) rule 5).
- **Several fields on one line** (mitcad#2421): fields side by side in a
  card or panel (a command panel's list of values, Fillet's Mid Radii)
  stay on one line only when every field shows a short value whole (seven
  digits) beside its own buttons. Otherwise each field goes on a line of
  its own under the row's name, its label in a column beside it, and
  where even that is too narrow under its label across the card
  (`ListLineLayout`). A field is never squeezed below that width, and its
  error or hint under it is as wide as the field and as high as its text.
  A list whose rows pair one thing with another (Table Pattern's row
  values, a column that sets a parameter, mitcad#2691) is one line per
  row, `[Column ▾] → [Parameter ▾] [×]`: no frame and no row name, the
  fields' labels their tooltips and accessible names, an arrow between
  them; never a framed box of rows per item.
- **Options are a tool card, not a dialog** (mitcad#2778): an inserted
  component's options (Edit Options, from the Browser's gear or Edit
  Options…) open as a command's panel, the options' form or choosers its
  content (no title of their own: the card's header names the command),
  OK and Cancel its buttons. What the card would keep is shown in the view
  while it is open (its preview), OK keeps it as one undo step and Cancel
  (Esc) takes it back. A command whose step depends on a component's
  options (Place Component) shows them on its own card, under its inputs,
  where they start from what was chosen before and change the preview at
  once without starting the step again. A modal dialog of options is not
  used.
- **A list that opens on hover is a card** (mitcad#4578: the Build
  mount cell's list): a list shown while the pointer rests on something
  (a timeline cell) has the tool cards' template, never a tooltip's or a
  framed window's look: a `GlassCard` (the cards' material, radius and
  shadow; with native glass a window of its own as the other cards), its
  title the card's one header, its content with the cards' margins, as
  wide as a command panel, its rows the Browser card's (at least 26 px,
  the row under the pointer a band of HoverFill at the rows' radius). It
  is over the window the thing hovered is in.
- **The way into a list that opens on hover** (mitcad#5801, GitHub
  mitcad/Mitcad#1820: Sketch steps' item list): the list opens right
  above the thing hovered and over the whole of it, so that the pointer
  goes straight up into it, below it only where the window and the
  screen have no room above. It may lie over any panel of that window
  (the Browser above a timeline cell beneath it), is moved in from the
  window's and the screen's edges, and is no larger than the room there
  (its rows then scroll). It is never held inside the view or another
  panel: the pointer would have to go a long way round, over other
  things that open their own lists. The short gap between the thing and
  its list keeps the list open however long the pointer rests there, and
  something else hovered in that gap does not take over; off that path
  the list closes after its usual wait, and the pointer on another thing
  opens that one's list.
