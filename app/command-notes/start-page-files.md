<!-- SPDX-License-Identifier: MIT -->
# A project's other files and folders in the Start page's Tree (mitcad#7844)

- **The first view** of a project is Tree (`start::loadView`: no
  `start/browseView` stored, also after an upgrade). A stored `cards` or
  `tree` is kept, any other stored word is Cards as before; the synced
  default is `tree` (`core/cloud/src/settings/defaults.tsv`).
- **Tree and Cards** show their names beside their icons while the path and
  the names fit in the row (`StartPage::fitPlaceRow`, by the row's width
  alone), else their icons; a long path's parts are elided (`PlaceCrumb`).
  The accessible names are Tree and Cards either way.
- **Other files** (`BrowserEntry::Kind::File`, what the Projects panel lists
  as files) are cards or list rows after the folder's designs, in Tree only:
  the type's icon (`fileTypeIcon`), the whole name with its extension, the
  time of the last change; no preview, star or place in Recent, Pinned or
  the search. A click hands the file to the system's app
  (`MainWindow::openProjectFile`). Its menu: Open, Show in Folder and, where
  a design has Rename… and Delete, **Rename…** (the whole name; the part
  before the extension is selected) and **Delete**.
- **Add Files…** stands after New Folder… in the menu of a tree row, the
  project's top row too (`MainWindow::addFilesToProject`). The page then
  shows that folder.
- **Moves**: a file's card or row and a folder's row in the tree are dragged
  as a design's card is ([start-page-drag.md](start-page-drag.md)).
- Every change is the Projects panel's own command with its question, its
  refusal and its one version. MitCad Cloud working copies have none of
  these entries, as their designs have none.
- **Log**: `Start page file <key> at x,y`; `Start page cards: <key> (type
  icon)`; `Start page place: <key> (n folders, n designs, n files)` (the
  files only when there are any); `Start page browse choices: names|icons`;
  `Start page chosen: open file <key>` (`rename file`, `delete file`, `add
  files to <place>`); `Start page rename file dialog: <key>` (` (asked
  again)`), `Start page rename file refused: …`, `Start page rename file
  cancelled: <key>`, `Start page file renamed: <key> to <name>`; `Start page
  file deleted: <key>`; `Start page files added: <place>`.
- **Tests**: `browserTests` in `app/tests/project_files.cpp` (the cards of a
  mixed and of a file-only folder, where a file and a folder may go),
  `viewTests` in `app/tests/start_browser.cpp` (the first view), and
  `tools/ui-start-page-files-test.sh`
  (`tools/ui-scripts/start-page-files.mitcad-ui`: every entry, canceled and
  refused ones too, the versions in git, the names and icons of Tree and
  Cards).
