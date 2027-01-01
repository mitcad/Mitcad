<!-- SPDX-License-Identifier: MIT -->
# The refresh after a change of an assembly (mitcad#7018)

What the window makes again after a change, and what it keeps. Nothing in how
the Browser, the Timeline or the panels look depends on it.

- **Lookups** (`DocumentSnapshot::lookups`): the tables behind `component()`,
  `featuresOf()`, `joint()`, `jointDof()`, `occurrenceDof()` and
  `occurrencePath()` are made once per snapshot read, not searched for again
  for each row. They hold the lists they were made from, so that a list
  changed since (a test's) is noticed.
- **Browser** (`BrowserPanel::rebuild`): when the snapshot has the same items
  as the rows (`itemsOf`), the new rows are made beside the tree and the
  tree's rows take what differs (`takeRows`), each its text, icon, tooltip and
  roles. A light bulb changes the rows it touches, a moved component those
  that tell its joint's value. Other items, or an open rename, make every row
  again.
- **Timeline** (`TimelineWidget::refresh`): rebuilt only when
  `DocumentSnapshot::timelineKey` changed: the features without their light
  bulbs, the entries, groups and marker, the components' names and colors,
  which occurrences there are, what each joint joins, and the mounts. Else the
  cells stay and the History list's light bulbs are set
  (`TimelineHistoryList::updateEyes`). While a body's filter is on it is
  always rebuilt, as the model is asked for the body's steps.
- **The snapshot's answers** (`DocumentSnapshot::answers`,
  `MainWindow::m_refreshAnswers`): `components`, `bodies`, `joints`,
  `sheet_bodies` and `instances` as the snapshot read them, in the command's
  job when it has one. The rest of the same refresh (the view's bodies, the
  commands' availability) takes them while nothing may have changed the
  model (`CommandContext::modelState`).
- **What is asked for each body and row**: the components' colors are one
  table for all of them (`componentColorIndices`, `ComponentColors.hpp`), made
  once by the view's bodies, the Browser and the Timeline each.
  `componentColorIndex` searches the components and is for one question alone.
  Where the UI tests' places are logged, `BrowserPanel::logLayout` walks the
  rows in sight only: Qt's tree searches every row it has laid out for one in
  a folded folder.
- **Drags and playbacks** (`OcctViewer::poseBodies`, `view/PosedBodies.hpp`):
  a component's drag, Animate Joint and a motion study's playback name the
  bodies that stand elsewhere than when the motion began. The first frame
  shows the whole list (`setBodies`); each later one places only the bodies
  that moved now or in the frame before, as long as no other list was shown
  between them. Export Turntable reads the design's bodies for each step of
  its study, so each of its frames is a whole list.
- **Move/Copy's and Pose Component's handles** (mitcad#8055,
  `CommandSession::updateMotionProxy`): a drag places the bodies the shown
  exact preview moved, in the same way; an exact preview shown while the
  handle is held, and Cancel, show the whole list again. Copies are drawn by
  the whole list, as they are bodies of the preview's own.
- **What the handles stand on** (`CommandContext::handleFacts`): the middle of
  what moves and the `components` query's tree, worked out once for all
  handles. While a handle is held they stay from step to step, until
  `modelState()` or the shown bodies change. Before, each of Free Move's six
  handles read every shown body at each step.
- **The highlight of selected bodies** (`OcctViewer::moveSelectionShadows`):
  shadows of the bodies' drawings, which move with them; they are drawn again
  only when a body is, or where a section or the selection through the bodies
  drew copies. A component's highlight in Move/Copy is an object of its own at
  the component's old place, which a step leaves as it is.

With `MITCAD_LOG_TIMING=1` each refresh logs `Refresh: Browser 3 rows changed;
Timeline kept` (or `rebuilt`), and each later frame of a motion `Timing
display: 0.10 ms, 40 bodies, 0 new, 1 placed, 1 given`.

Tests: the app.unit tests `assemblyRefresh7018Tests` and `posedBodiesTests`,
`tools/ui-assembly-refresh-7018-test.sh` and, for Move/Copy,
`tools/ui-move-drag-test.sh` (`Timing moved middle: 0.40 ms`: the middle worked
out, `View selection shadows moved: 2`).
