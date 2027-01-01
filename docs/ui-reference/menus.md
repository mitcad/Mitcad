# Context menus

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

### Context menus

How long a context menu may be (mitcad#5601). A menu taller than its
screen is never shown: Qt then wraps it into a second column beside a
large empty area and opens it from the screen's top over the window's top
bar.

- **At most 36 rows at its top level** for the items a person
  right-clicks most: a body or a face in the view, a component's or the
  root's row in the Browser. Entries and submenus count as rows,
  separators do not. 36 rows of the default font are about 960 px, so
  the menu opens in one column on a 1080 px screen with its task bar,
  with room left for the entries only some items add (a linked design's,
  a pattern copy's, Paste, Isolate Component).
- **Rarer entries go into a submenu named by their kind**, as the view's
  Solid, Construct, Make, Inspect, Delete and Hide and the Browser's
  Material, Color, Move to Folder, Sketches, Pose, Save As (W-864: Save
  Component as Design…, Save as Single Body…, Save as Fixture…) and a
  linked design's Link (mitcad#5640: Update Link, Update All Links,
  Choose Linked Parts…,
  Board Options…, Read Notebook… and the envelope's entries; Edit in
  Place and Open Linked Design stay at the top); never a *More…* at
  the end of the menu, and never a submenu of one entry: one entry alone
  is an entry of the menu itself. The entries a person reaches for most
  stay at the top level (Measure and Add To-do beside Inspect ▸; Edit,
  Move/Copy, Hide, Isolate, Delete).
- A submenu keeps its entries' own names (*Show All Sketches* in
  Sketches ▸, *Assembly Pose* in Pose ▸), so that the command search, the
  user guide and the menu say the same.
- **A sketch's lone line or placed dimension has a menu of its own**
  (mitcad#5781): right-clicked alone in a 2D sketch, only what applies to
  that item (its edits, the commands whose first input takes it alone as
  they start, Repeat when it applies); the drawing tools, the sketch's
  own entries (Finish Sketch, Hide Bodies), the view's and the common
  entries (Command Search, Recent Commands, Show Warning History) stay on
  the general menu of empty space and of several items. Checked by
  `tools/ui-sketch-context-menu-focus-test.sh`, 36 rows at most. The
  sketch repair commands that take the selection (Clean Up…, Join Open
  Ends…, Check Sketch and the rest) are one **Repair** submenu in the
  sketch's menus (mitcad#5935).
- Checked by `tools/ui-context-menu-fits-test.sh` (the view's menu on a
  body and the Browser's menu of a component and of a linked component
  placed twice and shown by its envelope, in a 1280 x 800 window on a
  1080 px tall screen, Floating and Docked: one column, inside the
  screen; the test driver's `expect-popup-fits`). A menu that grows
  is regrouped when it is changed, not when the test fails.
