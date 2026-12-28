<!-- SPDX-License-Identifier: MIT -->
# When components were made and copied (mitcad#6671)

The Timeline strip and the History list show, between the features, an
entry for each operation that placed a component without a feature of its
own: "New Component Block:1", "Paste Block:2", "Paste New Block (1):1",
"Move Features into …", "Move to Component …", "Insert Component …" and
"Insert from Library …", with the Browser's name of the occurrence and the
command's icon. The model keeps them
([its reference](../../core/model-api/src/reference/assemblies.md#when-components-were-made-and-copied)).

- **Items and places**: `DocumentSnapshot::timelineItems` lists the features
  and the entries in order; the strip, the History list and the AppKit
  history take their items from it. An entry is a `Feature` with
  `isEntry()`, its uid `entry:<occurrence>`. The positions in the
  Timeline's signals (`markerRequested`, `markerDragged`,
  `reorderRequested`) are places among those items;
  `BrowserController` turns them into what `set_marker` and
  `reorder_feature` take with `DocumentSnapshot::timelinePlace` and
  `reorderPlace` (features before, and `entries` of those that lie there).
- **Marker**: a drag, the playback buttons and **Roll Timeline Marker Here**
  stop on either side of an entry, so a feature goes between two copies
  pasted one after the other. An entry after the marker is shown rolled
  back; its component stays in the design, as its tooltip says.
- **Selection**: a click on an entry selects its occurrence, as its Browser
  row does; that row, picked alone, selects the entry (also of an empty
  component, which the view cannot pick). A pick in the view marks the
  picked occurrence's own entry (`BrowserController::showOwners`).
- **Its menu**: Roll Timeline Marker Here and Find in Browser. An entry is
  not dragged, renamed, edited, suppressed or deleted; Shift + click passes
  over it. It goes with its occurrence.
- **Filter, groups, search, counts**: the filter shows an entry with the
  component it is placed in and the one it placed; an entry between two
  features of a group is in the group and folds with it, also when the
  filter hides the feature before or after it (a folded cell then goes by
  its first feature, `TimelineStrip::cellItem`); the search finds it by its
  text. The counts ("4 of 8 features") are of features alone.
- **Log**: `Timeline entry clicked: Paste Block:2`, `Timeline entry
  selected: Paste Block:2`, `Marker at 3 of 5, after 2 of 4 entries there`
  (the suffix where entries lie), and in the owner marks
  `entry:O2 Paste Block:2`.
- **Tests**: ui-timeline-entries (Floating, then the saved design in
  Docked), ui-placement-marks, app.unit `timelineEntriesTests`, and the
  model's `timeline_entries_6671_tests`.
