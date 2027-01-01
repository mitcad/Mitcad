<!-- SPDX-License-Identifier: MIT -->
# Section Analysis on large assemblies: a stand-in while a cut is late (mitcad#8164, GitHub mitcad/Mitcad#2167)

What the section worker's rounds do is in
[Section Analysis keeps up with a drag](../COMMANDS-3.md#section-analysis-keeps-up-with-a-drag-mitcad3662).
This note is on what the view shows before a round lands, and on what a round
no longer does twice.

- **The stand-in** (`MainWindow::showSectionStandIn`,
  `OcctViewer::setSectionStandIn`). When the cut at a new plane has not come
  80 ms after the plane changed (200 ms while a handle is dragged, counted
  from the drag's last frame), the view clips the bodies it has drawn with a
  clip plane of the graphics card. Nothing is worked out for it: the bodies
  are open at the plane, without caps and hatch, and the panel's numbers still
  wait. The rings of cosmetic threads are clipped with them (mitcad#8186).
  Each newer plane only moves the clip plane. It lies over the last cut
  where that holds all the new plane keeps, else over the bodies whole, which
  are drawn once for it. The round's clips replace it when they land.
- **During a drag** the frames of planes the drag has passed are drawn as
  before while the rounds are quick. Once the stand-in shows, they are not: it
  is at the newest plane already. The cut comes where the handle rests or is
  let go.
- **Never clipped**: sheets shown flat, copies nested on a stock sheet, and
  anything while an explode view or a motion's position is shown, whose bodies
  are not where the section cuts them.
- **Once per body and plane** (`core/cpp/bridge/analysis.cpp`,
  `first_alike`). Placements of one body that the plane meets alike, a row of
  screws, share one clip, one mesh and one measurement. The copy a round reads
  is made once per body; the first section of an assembly made one for each
  placement. A body's largest tolerance is kept with it, and all bodies taken
  away are one empty shape, which the view does not draw anew.

| Log line | Meaning |
|---|---|
| `Section stand-in at {"plane":…}: shown in 92 ms, over the bodies whole` | the view follows the plane, that long after it changed; `over the last cut` when the kept clips hold all of it |
| `Section round view at {"plane":…} not drawn: the stand-in follows the drag` | a passed plane's round landed under the stand-in |
| `Section clips at …: 53 bodies, 41 new, 4 meshed in …` | `meshed` counts the shapes, `new` the placements that have them |

`MITCAD_TEST_SECTION_STAND_IN_MS` sets both waits, for a UI test that holds
the rounds back to look at a drag's frames.

Tests: `core.bridge` (`test_repeated_bodies_cut_once`),
`tools/ui-section-large-assembly-test.sh` and the many bodies of
`tools/ui-section-drag-follow-test.sh`. They hold the rounds back and check
what is shown in which order. None of them tells how long a cut takes on a
given design.
