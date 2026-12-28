<!-- SPDX-License-Identifier: MIT -->
# Folding (mitcad#6759)

`sheet.folding` (Sheet Parts › Inspect, an Action with its own button) shows
a sheet part between its flat pattern and its finished shape. It works on
the selected sheet body, or on the design's only one, and is disabled with
its reason without one.

- **The panel** is a dock under the view (`sheet/FoldingDock`), built as
  CNC's Simulate player is: flat pattern, previous fold, Play or Pause, next
  fold, finished part, each an icon (`player-to-start`, `player-step-back`,
  `render-resume` or `render-pause`, `player-step-on`, `player-to-end`;
  mitcad#7256) with its name for assistive technology; the slider from 0 to 100 % in tenths; the
  percentage; *Fold all at once*. Under them the fold under way with its
  number and angle, **Find Collision** with what it found, and what the
  stages do not show, once, in words (the query's `notes`). It opens at the
  finished part, so the view does not change on opening.
- **Keys** while the panel has the focus: Space plays and pauses, Left and
  Right step a fold, Home and End go to the ends, Escape closes it. The
  wheel moves the slider only while the slider has the focus.
- **Play** takes a second and a quarter a fold, 2 s at least and 30 s at
  most; 3 s for all folds at once. It stops at the finished part and starts
  over from the flat pattern there.
- **The view** (`view/SheetStageOverlay.cpp`, `OcctViewer::setSheetStage`)
  draws the query's triangles and edges in place of the body, which
  `MainWindow::foldBodies` takes out of the bodies to show, once for each
  occurrence shown. The bends the fold under way turns are in the
  selection's color, the two walls of a collision in Interference's from the
  stage they meet at. The stage is not picked and a Section Analysis does
  not cut it. The first answer has the whole drawing (`"mesh": "packed"`),
  a move of the slider only the points (`"moved"`).
- **Find Collision** runs as a model job with its progress and Cancel, goes
  to the stage it finds and names the fold, its angle and the two features.
- **Nothing in the design changes**: no undo step, nothing saved. A change
  of the design (Undo, an edit by an agent) draws the sheet anew at the same
  place, or closes the panel with the reason when it can no longer be
  folded. A command, a sketch, a motion study and another design in the
  window close it.
- **Logged** for tests: `Folding opened: …`, `Folding at 25.0 %: Fold 1 of
  4: 90.0° of 90.0°`, `Sheet stage: … triangles, 1 turning, 0 meeting, 1
  place(s)`, `Folding slider 50 % at x,y`, `Folding plays`, `Folding pauses
  at …`, `Folding collision: …`, `Folding closed`.
- **Tests**: the Linux UI test ui-sheet-folding
  (`tools/ui-scripts/sheet-folding.mitcad-ui`), the app.unit test
  `sheetFoldingStageTests` (its texts each one lookup in the catalogs, a
  list of fold numbers joined as the interface's language does it); the
  button in ui-solid-menus and `app.ui-windows-solid-menus`.
