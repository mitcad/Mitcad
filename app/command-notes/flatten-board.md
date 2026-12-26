<!-- SPDX-License-Identifier: MIT -->
# Flatten Board and Bend Again (mitcad#6988)

**Flatten Board** (`solid.flatten_board`) and **Bend Again**
(`solid.bend_again`, both `commands/BoardSwitchCommands.cpp`; the model's
`switch_board` and `board_states`,
`core/model-api/src/reference/manufacturing.md` "Flatten Board and Bend
Again") switch one board that a Bend Board bent between its two shapes. They
are actions (`Kind::Action`, no panel, no preview) in the Solid tab's Modify
group, directly after Bend Board, not pinned; the search also finds them as
`unbend`, `unfold`, `flat`, `refold`, `bent`, `kerf` and `wood`. Their icons
`flatten_board` and `bend_again` are the timeline's too (`featureIcon`).

- **Which board**: the one body everything selected is on (the body, or its
  faces, edges and vertices, in any occurrence); with nothing selected the
  design's only board that has the other shape. Disabled otherwise, with the
  reason in the tooltip: `Select a board that Bend Board bent`, `Select only
  one board`, `The board is already flat`, `The board is already bent`. The
  shapes come from `board_states` alone, so a body it does not list has no
  switch, and a copy has its own.
- **The switch** (`switchBoard`): `switch_board` with the shape wanted, one
  undo step. Whether a Flatten Board or a Bend Again is added or the board's
  last switch taken away is the model's to decide; the log line comes from
  its answer. A refused switch shows the model's message as any refused
  command and changes nothing. The warnings of a switch that is made are said
  as a warning message, as Project Again's are, whichever way it was chosen:
  `Flatten Board on Body2: Box5 cuts only the wood stretched by the bend of
  KerfCuts2: there is nothing of it on the flat board` (several joined with
  `; `). They are its feature's too: the yellow timeline cell and the warnings
  badge.
- **The Browser's row**: **Flat** or **Bent** (`BrowserBoard.hpp`,
  `BrowserNode::boardShape`) after the name of a board, in the place, font
  and pill of the design policy's badge, which a body's row never has: Flat
  outlined, Bent on a faint fill. It gives way to the name: where the row
  would leave the name neither all its letters nor eight of average width
  (`kBoardNameRoom`; a narrow Browser, larger text), there is no badge and
  nothing to click. The wider of the two words decides for both, so that a
  click never takes the badge away. The row's tooltip always says the shape (`Board: Bent`),
  and the word is its accessible description. A click on the badge switches
  the board to the shape its tooltip promised, as a click on the Assembly Pose
  marker switches that, and selects nothing; a double-click's second press
  does nothing more. Tooltips: `Bent. Click to flatten the board`, `Flat.
  Click to bend the board again`.
- **Menus**: a board's row has the one command that applies, after Move/Copy
  (disabled with `Select only one board` while several bodies are selected
  with it); the view's context menu has it in its Solid submenu for a body, a
  face, an edge or a vertex of the board. The view's menu offers any action
  whose definition has `offeredFor`, where that holds.
- **The timeline's steps** (`FlattenBoard1`, `BendAgain1`) have no panel: a
  double-click gives the "no edit panel" notice, without Edit Parameters, as
  they have no values (*A feature without a panel*).
- Logged: `Board Body1: flat (added FlattenBoard1)`, `Board Body1: bent
  (removed FlattenBoard1)`, `Browser board Root/Bodies/Body1: Bent` when a
  row's shape changes (`none` when it is no such board any more), `Browser
  board badge Root/Bodies/Body1 at x,y`, `Browser board click
  Root/Bodies/Body1`.
- **Tests**: `tools/ui-flatten-board-test.sh` (Floating: the badge, the row's
  menu both ways, the view's menu, the Modify group with nothing selected, a
  step's double-click, a hole and a click on Flat, one Undo; Docked: disabled
  with three boards and none selected, a refused switch, a warning, two boards
  selected, a row of saw kerfs switched by its badge both ways), `app/tests/browser_board_badge.cpp` (the snapshot's reading, the
  words, the badge on the panel's rows in each layout, its click, how it
  gives way in a narrow Browser at 200 %, and at the same width for both
  words), `app/tests/parameter_locations.cpp`
  (which features have a value) and
  `tools/ui-solid-menus-test.sh` (`tools/ui-windows-solid-menus-test.ps1`). No
  Windows or macOS UI test of its own; the AppKit Browser does not draw the
  badge.
