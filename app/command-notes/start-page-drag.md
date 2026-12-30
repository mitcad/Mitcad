<!-- SPDX-License-Identifier: MIT -->
# A design's card dragged onto a folder of the Start page (mitcad#7379)

Cloud report #2580: a design is moved between the folders of its project
where it is listed.

- **What is dragged**: a design's card or list row while the page shows a
  place of a project and the search field is empty, when the design has
  Rename… and Move to Project… in its menu (`start::designEditable`: Local
  and git projects). Not from its star. The drag begins when the pointer has
  moved the system's drag distance; a shorter one is the click that opens
  the design, a drag is never one. In Tree also another file's card or row
  and a folder's row in the tree, not the project's top row
  (mitcad#7844, `start::folderCard`).
- **Where it is dropped**: a row of the folder tree (the project's top row
  too), a folder button, a part of the breadcrumb; in Cards the breadcrumb
  is the way back towards the project's top. The folder under the pointer is
  highlighted and the pointer is the move's while the folder takes the
  design. Elsewhere, on the folder the design is in, and for a folder on
  itself or a folder below it (`movesInto`, the Projects panel's rule too),
  the pointer says no and a drop changes nothing. Another project is no target: Move to
  Project… asks its place.
- **The move** is the Projects panel's (`MainWindow::moveInProject`, also
  Move to Project… with a place in the same project): the file name stays,
  one version `Move <path> to <path>`, the open windows follow, a design of
  that name in the folder is refused with the panel's message. The pin
  follows (`movePin`); with a folder the pins of its designs and the folder
  shown (`folderGone`).
- **The state** is `start::CardDrag` (`app/files/StartCardDrag.hpp`): the
  design as data, never its card. While a card is dragged the page is not
  made again (`rebuildList` waits for the drag's end), so that the folders
  stay under the pointer. The drag's end, with or without a drop, makes the
  refresh put off since the press, also one put off before the card was
  dragged (mitcad#7542, `HeldRows::letGo`). The drop is decided with the
  projects as read last (`start::movedPath`): a design or a folder
  that is gone moves nothing, and the page's notice says so.
- **Its end without a drop**: Escape, another mouse button, a dialog or
  another window, the page hidden. The rest of the press is the drag's, no
  click.
- **Log**: `Start page dragging <key>`; `Start page drag: <key> to <place>`
  and, once moved, `Start page moved: <key> to <new key>`; `Start page drop
  refused: <key>` (` on <place>`); `Start page drag ended without a drop:
  another button|Escape|another window|the page is hidden|the button is up`;
  `Start page kept as it was while a design was dragged`.
- **Tests**: `designEditTests` in `app/tests/start_browser.cpp` (the paths,
  what may be dragged, a refresh during the drag, one drop for one press),
  `heldCardDragTests` in `app/tests/held_rows.cpp` (the put-off refresh made
  once at the drag's end),
  and `tools/ui-scripts/start-page-drag.mitcad-ui` in
  `tools/ui-start-page-drag-test.sh` and `app.ui-windows-start-page-drag`,
  Floating and Docked; files and folders in
  `tools/ui-start-page-files-test.sh`.
