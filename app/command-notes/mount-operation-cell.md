<!-- SPDX-License-Identifier: MIT -->
# The mounts of one operation in the timeline (mitcad#7328)

What one operation mounted is one cell of the strip and one row of the
History list, "Mount Bracket × 5": a Count set, a pattern's or a mirror's
copies with the mount they copy, and what one Mount Component panel mounted
with Shift + click on Mount. A mount alone, and each mount of an operation
shown open, is the cell of
[The timeline's mount cell](../COMMANDS.md#the-timelines-mount-cell-mitcad4578).

**What is one operation** the model says ([the API
reference](../../core/model-api/src/reference/linked-designs.md#the-mounts-of-one-operation)):
`build_mounts` gives each mount its `operation` (its first mount's component,
null for a mount alone), its `operation_kind` (`repeat`, `pattern`, `series`)
and `breaks_spacing`. The panel makes a series: it keeps the components it
mounted in its state (`mount_series` in `app/commands/BuildMountCommand.cpp`)
and gives the next `build_mount` or `build_mount_shaft` the first of them that
is still mounted (`series`; logged `Mount Component: C7 joined to the mounts of
C2`). So several shafts, and shafts and components on a profile, mounted from
one panel are one cell (mitcad#7457). Shift + click again on the same shaft
mounts that shaft again, without a copy: it stays one mount of the cell, and
is kept and logged once. Another component picked in the panel takes the last
one's hole out of the Hole input with its face. A panel opened again begins an
operation of its own, also one that edits a mount.

**One place for the words.** `app/browser/MountRows.*` reads the snapshot's
`buildMounts`: `mountOperation` (an operation's mounts, the first one first),
`mountItems` (a mount's joint, points, holes, component, setup and fasteners as
rows) and `mountRow` (a mounted component's row, by its occurrence:
"Bracket:1"). The strip, the History list and the list on hover take them from
there.

**The cell** (`TimelineStrip::MountSet`, `foldMountSets` in
`app/browser/TimelineWidget.cpp`) stands where its first mount's cell stands,
for the items of all of them; its state is the worst of theirs. An arrow
before it shows each mount's own cell under a band, as a group's; the arrow or
the band folds them again. A plain click edits a Count set
(`MountOperation::edited`); of the others it shows the mounts, as each is edited
alone. While a command takes components the click picks the first mount's.
With the marker between its mounts the later half of the icon is dimmed (logged
`Timeline cell Mount Bracket x5: …, partly rolled back`), and the tooltip and
the History row say how many are rolled back. The playback buttons stop between
its mounts; a drag of the marker does once they are shown.

**The History list** has the operation's row with an arrow, a row per mounted
component under it and, under one that is opened, its items
(`TimelineHistoryList::addMountItems`, made when it is opened). The operation's
fold is the strip's; both kinds are kept for the design's next opening
(`DesignFolds::openMountSets`, `openMounts`, mitcad#6572), folded at first. An
operation whose first mount was taken out stays open under its new first one
(`carryMountFolds`).

**The list on hover** (`MountCard::showTree`) has the components first, folded.
A click on an arrow opens that mount's items in the list, which stays as large
as it is and scrolls; the rows are made then, so that a hundred components open
at once. A click on a component's row edits its mount, a right click on any row
opens the mount's menu.

**The view.** The pointer on a cell or a row marks the components it stands for
with what their mounts made (`mountsHovered`,
`DocumentHost::previewOccurrences`, `OcctViewer::setBrowserHover` for several
occurrences; logged `Browser hover highlight: O2, O4 (2 bodies), …`).

**The menus.** In `BrowserController`:

| Entry | Where | What it runs |
|---|---|---|
| Take Out of Set | a mount's cell, its row in the History list and in the list on hover; a mounted component's Browser row and view menu | `build_mount_take_out`; a Warning first when `breaks_spacing` |
| Separate into Features | the same, and the whole cell | `build_mount_dissolve` with `set`; always a Warning |
| Delete | the whole cell, a mount's cell or row | `build_mount_remove` with `set` |
| Bring the Holes Along | a cell with a mount out of date | `build_mount_refresh` with `set` for a whole cell |
| Show Each Mount, Fold the Mounts | the whole cell, its arrow and band | the fold alone |

Suppress Features on the whole cell takes all its mounts' joints; Suppress
When…, Rename and Create Group, which take one feature, are not offered there.
*Edit on Its Own* of a row's item dissolves that mount alone (`set: false`), and
says what the others lose, or that they stay. Each is one undo step, named by
the component and the number of mounts.

**Logged for the UI tests** (`x5` for "× 5"): `Timeline mounts: Bracket x5 (74
features), Shelf (14 features)`, `Timeline mount Bracket x5 at x,y`, `Timeline
mount Bracket x5 arrow at x,y`, `Timeline mounts of Bracket x5 shown|folded`,
`Timeline mount Bracket x5 clicked: edit the mount|show each mount|its mounts
selected`; `History row Mount Bracket x5 at`, `History row Bracket:1 at`,
`History row Bracket:1 > Joint: Joint 1 at`, ` arrow at` for their arrows,
`History mount Bracket opened|folded`; `Mount list shown for Mount Bracket x5:
Bracket:1, …`, `Mount list arrow Bracket:1 at`, `Mount list Bracket:1 opened: …`;
`Take Bracket (2) out of its set: the spacing breaks?`, `Took Bracket (2) out of
its set`, `Separate the mount of Bracket x5 into features?`, `Separated the mount
of Bracket x5 into features`, `Removed the mount of Bracket x5`.

Tests: `mount_sets_7328_tests.rs` (core/model-tests/build-frames), app.unit's
`timelineMountSetsTests` (also 200 mounts in ten sets: ten cells and rows made)
and `designFoldsTests`; `tools/ui-timeline-mount-sets-test.sh`,
`tools/ui-timeline-mount-series-test.sh` and their Windows and macOS twins
(`app.ui-windows-timeline-mount-sets`, `-series`, `app.ui-macos-…`); pictures by
`tools/ui-timeline-mount-sets-looks-test.sh`. Shafts in a series:
`mount_shaft_series_7457_tests.rs` and `tools/ui-timeline-mount-shafts-test.sh`.
