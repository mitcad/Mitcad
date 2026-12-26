<!-- SPDX-License-Identifier: MIT -->
# Notes on newer commands

The developer notes on MitCad's UI commands, tools and panels, one file per
section. They go on where [COMMANDS.md](../COMMANDS.md),
[COMMANDS-2.md](../COMMANDS-2.md) and [COMMANDS-3.md](../COMMANDS-3.md) end:
those three keep their sections and get no new ones.

- A new section is a new file here, `<name>.md`, named after its subject
  (`edge-break-symbol.md`) and starting with its title as a `#` heading, the
  ticket in brackets after it. Two branches that each add a section then
  never meet in one file.
- No list names the files, this page neither: search the folder and the
  three `COMMANDS` files for a command's id, a title or a log line.
- A change of something an older section describes edits that section where
  it stands.
- Links: `../COMMANDS-3.md#a-feature-command` to an older section,
  `other-note.md` to a note, `../../core/model-api/src/reference/<topic>.md#…`
  to the API reference. Code and documents cite a note by its path,
  `app/command-notes/<name>.md`.
- The ctest `repo.ui-strings` reads every file here for the spelling, and
  the link checks for links into the API reference.
