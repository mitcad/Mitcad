# Bottom bar and Timeline placement

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

## 15. The bottom bar

One bottom bar in every workspace: Design's timeline, Render's Shots bar.
With the History list (mitcad#2427) Design has none: the timeline is a
card or dock of the left column (chapter 14).
Both are one-row bars between the view margins, as high as the timeline
(its strip, its scroll bar while the features do not fit), with the bar
margins (16 px at the sides, 4 above and below) and the card radius. The
label, chips and buttons sit in one row on the bar's center line. Their
places in the log (`Floating cards: … timelineDock x,y WxH`,
`renderBarPanel x,y WxH`) are equal in the same window.

**The Timeline hidden** (View › Panels › Timeline, `Alt+Shift+T`, Option+Shift+T
on macOS; mitcad#3663, GitHub mitcad/Mitcad#1238): the same pattern as the
toolbar panel's ([chapter 13](workspace.md#13-the-toolbar-panel)) at the other edge. In
either layout the Timeline goes and the view takes its room (Docked: the
view grows; Floating: the message band, the navigation bar and the left
column's bottom move down). One setting for every window, new ones too,
kept between starts; shown at first. While it is hidden as the strip at
the bottom (not the History list, not in a window of its own), the pointer
resting about 300 ms on a band 4 px high at the view's bottom edge shows
the strip **over** the view at its usual place: nothing under it moves
(Floating: over the message band and the navigation bar, which are usable
again once it goes; Docked: over the view's bottom, on the window's color).
It goes again once the pointer has left it and no menu, pop-up, search
field or drag of a feature or the marker opened from it is in use; a held
mouse button shows nothing; a command started from it (a feature edited)
keeps it while its command panel is open. The way back is always there:
the View entry, the key, the edge; the first hide says it once
(Information), naming the edge only where it shows the strip. Search
Timeline shows a hidden Timeline for good.

**The Timeline in a window of its own** (View › Panels › Timeline in
Separate Window): a normal window with the system's title bar and borders
that the system moves, resizes, maximizes and tiles on any display, as the
Docked layout's floating panels (mitcad#3259). In the Docked layout, drag
the Timeline's left title strip out to float it. The strip becomes a row
above the Timeline with the design's dot and name. The Float button puts
it back in its dock and restores the strip (mitcad#4502). Floating:
dragging the strip by its edge (the bar's margins, not the
timeline, whose drags move features and the marker) out of its place, or
the entry; a strip at the window's left holds the entry's button, which
puts it back at the bottom. It is never hidden at the edge: it stays until
View › Panels › Timeline hides it or its close button closes it (the same
choice). Its place is kept between starts (Floating: in the first window
of a start, on a connected display, moved onto the design window's display
when its own is gone; Docked: with the docks' arrangement, back in its dock
when its display is gone, as every floating panel). Restore Default Layout
shows it at the bottom again.
