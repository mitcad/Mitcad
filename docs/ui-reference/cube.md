# Orientation cube and navigation

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

- **The orientation cube's corner** (Floating, mitcad#2872, mitcad#3093):
  by default the cube's whole corner (the cube, its house and arrows) is
  below the panel at the view's right edge, at every window size, and the
  panel is never cut. A tall card on the upper right starts below the
  cube, below the lowest its axis triad's ends and letters reach whichever
  way the view turns (mitcad#5669; the triad reaches below the corner's
  square, the X axis in the default view), so that no card covers them,
  and scrolls rather than push it toward the view's middle, as long
  as that leaves the card at least half its room from the panel down (in
  a shorter window the card goes up and the cube left of it). With
  **Compact view** on (chapter 7; Preferences › Display, beside the
  cube's settings, no size limit), the command search moves left in the
  tab row, a gap from the cube's corner, and the corner takes the panel's
  upper right corner beside the tabs: the card leaves that corner to the
  view from its top edge down and ends a gap left of the cube (its
  corners rounded, the hairline ending there), and clicks in the corner
  reach the cube; the cards on the upper right start below the cube and
  never push it into the view. When the tab row has no room for the
  search beside the cube, or the groups reach into the corner, nothing
  moves and the cube stays below the panel. Neither the groups nor the
  search fold or shrink to make room for the cube. The Docked layout
  keeps its cube in the view's corner in either case. Compact view's
  tooltip says where it acts (mitcad#3290): in the Floating layout that
  it moves Command Search and the cube when the tab row has room and the
  cube is at its default place, in a layout where it does nothing that
  only the Floating layout moves them; the check box stays available
  there, its setting kept for the Floating layout.
  **The free place** (mitcad#3347): the user can move the corner anywhere
  in the view, in both layouts, by its handle or with Space held (chapter
  3, "Space held over an overlay that can be moved"); a plain drag on the
  cube still orbits. The place is an anchor corner of the view's free area
  and an offset from it, kept once for the application; the default is
  the upper right with no offset, which is the place described above.
  Each layout resolves the place against the free area (Floating: below
  the rows, above the bottom cards, inside the right edge's panels) and
  the cards over the view: the corner is clamped inside and moved off any
  card it would overlap by the shortest way, and comes back to its place
  as soon as there is room; the cards never move for a moved corner. Only
  at the default place do the upper right cards start below the cube and
  does Compact view nest it; elsewhere the toolbar panel stays whole and
  the search stays at the tab row's end. While dragged, the corner snaps
  flush with an edge of the free area within 16 px (at the cube's size),
  into a corner within 16 px of two edges, and the snapped edges show as
  thin lines in the `Handle` role; Esc puts it back. **The handle** is a
  small glass capsule as the house is (the same glass, its six dots,
  `cube-grip`, in the names' color, the accent on hover), at the corner's
  lower right where no arrow is, scaled with the cube; it shows only while
  the pointer is over the corner, during a move and with focus, so the
  corner otherwise looks as before. A double-click on it, the cube menu's
  Reset Cube Position and Reset Position on Preferences › Display put the
  corner back at the default place. **From the keyboard** (mitcad#3453):
  Tab from the 3D view goes to the cube's Home button, then to the handle
  (shown while it has the keyboard, even with the pointer away), then on;
  both draw the accent's focus ring and take Tab focus only (a click
  leaves the keyboard where it was). On the focused handle the arrow keys
  move the corner one step of the snap distance (16 px at the cube's
  size) that way, kept in the free area and saved as a drop is; Delete or
  Backspace puts it back at the default place; these keys are the
  handle's, never a shortcut's (Delete deletes no selection there). Space
  on a focused Home button or handle is that button's, as on any focused
  control (chapter 3, "Space held over an overlay that can be moved").
  Any overlay the user can move gets the same: a handle in the Tab order
  after the overlay's own buttons, the arrow keys in steps of its snap
  distance, Delete or Backspace back to its default place. A small window
  the user can move over the design (Recent Commands, mitcad#3849) takes
  the same handle at the left of a header that looks like a panel's title
  row (mitcad#4104, GitHub mitcad/Mitcad#1413): the handle, the window's
  title in the panels' title font and color (`SectionTitle`; a drag on it
  moves the window as the handle does), then at the right its check boxes
  and the panels' Close button (`newPanelCloseButton`) at the right end.
  It keeps its place for its design window's session, may go onto
  another screen, and is fitted back onto the connected screens' work
  areas as the design window's place is. Its size does not follow what it
  shows: every section keeps its room (an empty one its "No … yet." line),
  the window is exactly as high as its sections, and no heading takes
  more height than its text. An icon grid in it marks the icon the keys
  are on with the focus frame around its cell, never with a selection bar
  under the icon.
  **Pan and Zoom** (mitcad#3794, GitHub mitcad/Mitcad#1307): the
  orientation cube's own drag controls, two glass capsules of the house's
  kind with MitCad's hand (`view-pan`) and magnifier (`view-zoom`), one
  above the other in the corner's lower left (below the left arrow, left
  of the down arrow), 22 px at 100 % and scaled with the cube, shown in
  face and oblique views, inside the corner's square, so the corner's
  footprint (its hover, clamping, the cards' clearance, Compact view's
  nest) holds them with nothing added. A left drag from one pans or zooms
  (up in, down out) in every mouse scheme; a click does nothing; the
  press is never a pick, an orbit or, with Space held, a move of the
  corner. Their tooltip and accessible name start with the Navigation
  page's own word (Pan, Zoom); the user-facing name of the cube is
  "orientation cube" (never another program's word for it). They take
  no keyboard focus: the keys pan and zoom with the view's own shortcuts.
  A drag control over the view follows this: a capsule in its overlay's
  glass, drawn by MitCad, its hit area scaled with the overlay.
  **Hidden** (mitcad#5428): **Show the orientation cube** on Preferences ›
  Display (on by default, beside Compact view; `view/orientationCube`)
  hides the whole corner in every window: the cube, the house, the arrows
  (the native ones too), Pan and Zoom and the handle, with no hover,
  press or Tab stop left there. A hidden corner takes no room: the upper
  right cards start below the rows as for a moved corner, Compact view
  does not nest it, and the overlays that keep clear of it (the version
  mark, the view's hints, the sketch overlay) use the corner. The cube's
  own menu offers no Hide, as a hidden overlay could not bring itself
  back: an overlay the user can hide is shown again from Preferences.
