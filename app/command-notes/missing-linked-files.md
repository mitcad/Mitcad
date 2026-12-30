<!-- SPDX-License-Identifier: MIT -->
# Linked designs whose files are missing (mitcad#7826)

A linked design's file renamed or moved outside MitCad: the component shows
the bodies saved with the design, and its link names a file that is not
there. `files/MainWindowMissingLinks.cpp`, `files/MissingLinks.*`,
`files/MissingLinksDialog.*`; the model's side is in [the API
reference](../../core/model-api/src/reference/linked-designs.md#a-linked-file-that-is-not-there).

- **The mark.** After each reading of the snapshot
  `MainWindow::markMissingLinks` asks the model's `missing_links` and puts
  the expected file into `DocumentSnapshot::Component::missingLinkFile`; it
  is part of the snapshot's `key`, so the Browser is built again when it
  changes. `BrowserPanel::markMissingLink` gives the row the warning's badge
  and color, as a source's failed features do, and a tooltip with the
  expected path. An error or another warning of the row stays, and the
  tooltip says both. Nothing is saved in the design: it is looked up again
  when the design opens. `LinkWatcher` tells when a file goes or comes back,
  also with its folder. Not marked: library parts, a link out of the
  project, and a MitCad Cloud file the user cannot read (mitcad#1957).
- **Locate Missing File…** (the Browser row's menu and the view's, only
  while the component is marked): the file dialog *Locate <file>, expected
  in <folder>* starts in the nearest folder that is there. The file is
  checked with `link_path_check`; a refusal is a message with the reason.
  When other components here, or other designs of the project (`repair_links`
  with `dry_run`), link the same missing file, a question offers **Repair
  All** and **Only This One**. Then `set_link_path`, with Update Link's
  question about broken items (`MainWindow::runLinkUpdate`, which Update Link
  uses too).
- **Resolve Missing Links…** (`assemble.resolve_missing_links`: the root
  row's menu while a component is marked, and the command search): a row for
  each marked component with its file, expected location, the designs that
  link the file (`used_by`) and what is found. **Locate…** on a row gives
  the file to the rows of the same missing file too. **Search a Folder…**
  looks for every row without a file by name (`findMovedFiles`): of several
  files of one name the one whose folders are called most like the missing
  file's. **Repair** is one undo step.
- **The project's other designs.** `repair_links` rewrites their links and
  records one version; the open design is in `skip`. It refuses as a move in
  the Projects panel does and names the design; this design's repair stays.
  Undo does not take the version back.

Log lines: `Missing links: Pin, Plate` (`none`), `Browser linked file of
Root/Pin:1: missing` (`found`), `Locate Missing File of Pin: pin.mitcad`,
`… cancelled`, `… refused: <reason>`, `Locate Missing File: other links: 0
component(s), 1 design(s)`, `Locate Missing File of Pin: 0 updated; Pin is
linked to stock/bolt.mitcad now`, `Resolve Missing Links dialog opened: 2
missing: Plate (plate.mitcad), Nut (nut.mitcad)`, `Missing links: searched
<folder>: 2 of 2 found`, `Missing links: chose bolt.mitcad for Pin and 0
other(s)`, `Resolve Missing Links: 0 updated; …`, `Resolve Missing Links:
none missing`, `Project links repaired: shelf.mitcad`.

Tests: `tools/ui-missing-links-test.sh`; the app.unit tests `missing_links`
(the folder search) and `browser_source_failures` (the row).
