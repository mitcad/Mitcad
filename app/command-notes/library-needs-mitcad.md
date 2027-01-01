<!-- SPDX-License-Identifier: MIT -->
# Libraries for a newer MitCad (mitcad#7272)

A library's version may name the oldest MitCad that can use it
(`min_mitcad`, [the API reference](../../core/model-api/src/reference/linked-designs.md#libraries-for-a-newer-mitcad)).
The core compares it and answers `needs_mitcad` and `newer_needs_mitcad`;
the application only shows them. The words are the tutorials' message
(`cloudlibrary::needsMitcadText`, looked up in `MainWindow`'s context), and
name the library and the MitCad alone.

- **Insert from Library** (`LibraryBrowser`):
  - Version chooses the newest version that works here
    (`cloudlibrary::preferredVersion`, `versionShown`) and marks the others
    `1.2.0 (needs MitCad 0.97.0)`. The details say that a newer version waits
    (`newerWaits`).
  - Of a library without a version that works, the components are listed. The
    details have the reason under the component's name, and Insert or Download
    is off with it as the tooltip (`neededMitcad`, `setPrimary`), so a
    double-click and Return do nothing either.
  - A link to such a version shows it with the reason; the versions that work
    are in Version.
  - When the older version downloaded lacks the component of the catalog, a
    message says so.
- **Update** never downloads one and does not count one that a git fetch
  brought as an update. Its report has a line for each library whose newer
  version waits (`UpdateReport::waiting`); that is no failure. Auto-update
  likewise tells of versions that work only.
- **Library Sources**: the row has the sentence under the library's name,
  wrapped, and the marks in Versions.
- **Components in This Design**: Status says that a newer version waits, or
  that the component's own version needs a newer MitCad and keeps its saved
  bodies. Such a version chosen in Version is not taken: Version goes back
  and the reason stands in the changes' field (`keepVersion`).
- **The Build tab's pickers** list a part that would fit grayed with the
  reason (`PickerPart::refusedVersion`), Connection's and Connector's a
  connection too; the screws and the casework's hinges
  and slides leave such libraries out.

## Logs

`Library browser button: Insert (off): <reason>`; `Library browser: <what a
newer version waits for>`; `Library browser update: <id> <version> needs
MitCad <version>, not downloaded`; `Library source <url>: <sentence>`;
`Library part <name> keeps its version: <reason>`; `Library note: <a
min_mitcad that is no version>`, once per run (`logLibraryNotes`).

## Tests

- `app.unit`: `cloud_library_data` (`needsMitcadTests`).
- `tools/ui-library-needs-mitcad-test.sh`: a Community library and a folder
  without a version that works, one of each with an older one, Update, Insert
  and the rows, in Floating, light and English and in Docked, dark and
  Finnish; `UI_PICTURES=<folder>` keeps the pictures.
