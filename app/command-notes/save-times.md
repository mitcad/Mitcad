<!-- SPDX-License-Identifier: MIT -->
# The times of a save (mitcad#7379)

Every finished Save logs one line (`MainWindow::writeFile`, `SaveTimes`):

`Save times <file> (standalone|versioned, <n> components): <total> ms:
checks <ms> ms, sync wait <ms> ms, preview <ms> ms, write <ms> ms, version
<ms> ms, refresh <ms> ms, results <ms> ms, after <ms> ms`

- The components are the design's own and the inserted ones, with the root.
- **checks**: the questions (author, a file changed meanwhile, the edit
  lock) and the comparison with the file, a question's time included.
- **sync wait**: a background sync that is moving the project's branch.
- **preview**: the 3D view drawn and packed as the design's preview.
- **write**: the design's text made, compared and written.
- **version**: the project's web viewer page and the version.
- **refresh**: `afterSaved` without the next one: the title, the recent
  designs, the watch of the file.
- **results**: the computed results stored for the next open.
- **after**: the project's state, the version's preview, the edit lock,
  MitCad Cloud and the other tabs.

What a save does once: the design's text (the comparison and the write share
it, `FileText` in `core/model/src/file/mod.rs`), the picture of the view
(the file's preview, the Start page's and the version's), and the walk of the
project's history (`core/vcs/src/history.rs` keeps what it read, so that only
the versions since are walked).

`tools/ui-save-times-test.sh` prints the lines for an assembly of 6 linked
components and one of 40, in a plain folder and in a project, two saves each,
and opens them again with their links. It has no limit on a time: the
machines differ. That the work is done once is checked by counting it, in
`a_save_makes_the_designs_text_once` (`core/model/src/file/project_tests.rs`)
and `a_history_read_again_walks_only_the_versions_since`
(`core/vcs/src/tests/kept_history_7379.rs`).
