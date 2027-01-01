<!-- SPDX-License-Identifier: MIT -->
# Move to Project, and the Start page's folder and project menus (mitcad#6695)

Cloud report #2442: designs, folders and local projects are managed where
they are listed. Local and git projects only; the MitCad Cloud groups' menus
and drags are as they were.

- **Move to Project…** (a design's context menu in the Projects panel after
  Duplicate Design…, and a project design's card on the Start page after
  Rename…; `MainWindow::moveDesignToProject`). The [project
  picker](../COMMANDS-2.md#project-picker) asks the place, another project
  selected at first (`ProjectPickerOptions::lastRoot`). A design dragged in
  the panel onto another project, its folder or a design there asks no
  place (`ProjectsPanel::dropTarget`, `dropped`, `moveToProjectRequested`).
  Folders and other files stay in their project: such a drop is refused.
  A place in the design's own project is the panel's `move`.
- **Its order**: `delete` with `dry_run` in the source says at once when
  the design may not leave (someone else's edit lock, no version possible
  now). A design of that name at the target is refused. Then one question
  (`moveToProject`): what happens to the histories, the designs of the
  project that use it (`designs_linking`, up to eight named; then a warning
  with Cancel the default) and that an open design closes. Then the open
  windows' unsaved changes, and Duplicate Design's question about the
  designs it links (`askBringLinked`). Nothing is written before the last
  answer.
- **What is written**: the copy, as Duplicate Design writes it, and its
  version `Add <path>: moved from another project` (the other project is
  not named, as the history may be shared); then `delete` in the source,
  `Delete <path>`. When the copy's version cannot be recorded, the original
  stays and the message says so. A pin on the Start page follows.
- **A folder of the Start page** (a folder button, a tree row) has
  **Rename…** and **Delete** after New Folder…; the project's top row has
  neither. In Tree **Add Files…** follows New Folder…
  ([start-page-files.md](start-page-files.md)). Rename… asks the name as New Folder… does
  (`askFolderName`, a refused name asked again) and runs the panel's `move`.
  Delete is `deleteInProject`, the panel's question and version, with the
  page's own row of the project for the count (the panel lists open projects
  only). Pins and the folder shown follow.
- **A project of the Start page** has **Rename…** after Open, in place
  (`StartGroups::startProjectRename`). It writes Project Settings' Display
  name (`setProjectDisplayName`); empty brings the default name back. The
  folder keeps its name. For a MitCad Cloud project, listed there only
  while its cloud group is not shown (`StartGroups::inCloudGroup`; nobody
  signed in, or an account without it), Rename… is off and its tooltip says
  where the project is renamed (mitcad#7019). **Move Project to MitCad
  Cloud…** is off for it too, and its tooltip says that the project is in
  MitCad Cloud already; for a Local or Git project it is off only while
  MitCad Cloud is off or nobody is signed in, and says that (mitcad#7029).
  **Remove from List** has the tooltip "Takes the project off this list; its
  folder and designs stay on this computer".
- **Log**: `Move to Project dialog: <path> to <file>; linked by
  none|<designs>` (`; open`), `Move to Project outside the project: …`,
  `Move to Project cancelled`, `Move to Project refused: <file> is there
  already`, `Move to Project: closed <file>`, `Projects panel: drag <row>
  to <row> of another project`, `Projects panel: move <file> to <file>`,
  `Projects panel: moved <file> to <file>`, `Projects panel: move to
  project failed: <why>`; `Start page moved: <key> to <file>`; `Start page
  rename folder dialog: <key>` (` (asked again)`), `Start page rename folder
  refused: …`, `Start page folder renamed: <key> to <name>`, `Start page
  folder deleted: <key>`; `Start page name field: <name>`, `Start page
  project renamed: <name>`, `Start page: display name of <folder>:
  <name>|(default)`, `Context menu tooltip: Remove from List: <words>` (and
  `Rename…: <words>`; `Move Project to MitCad Cloud…: <words>` while it is
  off).
- **Tests**: `tools/ui-start-page-projects-test.sh`
  (`tools/ui-scripts/start-page-projects.mitcad-ui`: the project's and the
  folder's entries, a folded folder renamed in Tree, and a card's move,
  with the versions in git),
  `tools/ui-projects-move-test.sh`
  (`tools/ui-scripts/projects-move.mitcad-ui`: drags between two open
  projects, a linked design brought along, the open design closed), the
  menus in `tools/ui-start-page-test.sh` and `tools/ui-projects-test.sh`,
  Rename… off and on and Move Project to MitCad Cloud… off, with their
  tooltips, `core/vcs/src/tests/folders.rs` (`dry_run`) and
  `core/model-commands/src/file/design_copy_tests.rs` (`designs_linking`).
