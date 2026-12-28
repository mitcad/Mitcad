<!-- SPDX-License-Identifier: MIT -->
# CNC Libraries (mitcad#7226)

One window for tools, machines, holders, fixtures, templates and cutting
data, by the place each lives in, and one Tool choice in the design
commands that ask for a cutter. The places, the commands and the queries:
[CNC library items and their places](../../core/model-api/src/reference/manufacturing.md#cnc-library-items-and-their-places)
and [docs/cam.md](../../docs/cam.md#where-cnc-items-live).

## The window

`CamLibrariesDialog` (*CNC Libraries*, modal) has the tabs Tools, Machines,
Holders, Fixtures, Templates and Cutting Data; a tab is read when it is
shown. The commands keep their names and shortcuts and open it on their
tab: Tool Library… (`tools.cam_tool_library`, labeled CNC Libraries in the
ribbon) on Tools; Machines and Tools… (`make.cam_machines`) and Machine
Library… (`tools.cam_machine_library`) on Machines; a setup's Insert
Fixture… on Fixtures. Without a design (or over a sketch or a command) a
model of the window's own that holds no design answers
(`LibraryItemsHost`), and This design is no group.

Every tab is a `CamLibraryPanel`: on the left a search and the list by
place, on the right the item's header (name, Built-in with Duplicate, Copy
to ▾), the line that says where it is edited, and the tab's own page; under
them New, Duplicate, Delete or Hide. The list, the marks, the header, the
places' menu, the delete's question and Hide are the print managers' code
(`print/LibraryPlaceList.cpp`, `print/LibraryChangesBar.cpp`,
`print/PrintLibrary.cpp`), and the items are their `LibraryItem`
(`cam/CamLibraryItems.cpp` makes them of the answers).

| Tab | This design | Its own ways |
|---|---|---|
| Tools | its machines' tools | tool libraries and tool cribs as sub-groups; a crib is made, named, copied and deleted as its machine, in Machines |
| Machines | its machines | the page is `CamMachinesDialog` (one on the design, one on the libraries); Copy to ▾ › This design is `cam_machine_from_library`, from This design `cam_machine_to_library` |
| Holders | the holders its tools name | a design's holder goes with the tool that names it, so it is copied, not deleted; the common ones by taper |
| Fixtures, Templates | none: an inserted one is a copy | Insert in Design; what the template brings |
| Cutting Data | none | Milling and Router a place, MitCad's Numbers to read; copied over, never named or deleted |

**What a copy has changed** (mitcad#7111's marks) is shown for the tools: a
crib's own values against its library tool (`cam_crib_changes`' `own`) and
a design's tools against their crib (`cam_design_tool_changes`). The tool's
name is bold with its `*`; under the table each changed value's name is bold
with ↺; the line on top counts them and has Reset All; Changed only filters
both the table and the values. A design's holder that differs from the
library's of its name says so in words: it is one value, and no command
gives it back.

**Saves** name the revision or the version read; a refusal is said under the
tab and the list is read again. Save as Holder…, Save as Fixture… and Save
as Template… ask **Save In** (`cam/CamSavePlace.cpp`) in a project, My
library first.

**The pickers** of the setup, operation and tool panels (`CamLibraryPick`,
`CamTemplateDialog`, the holder menu of `CamToolEditor`) list by the same
places in the same order.

## The Tool choice

`addCutterChoice` (`commands/CutterChoice.cpp`) puts **Tool** (`cutter`)
above the sizes of Router Edge, Kerf Cuts, Dogbone and Mortise and Tenon
(the last for rounded corners). Those are the design commands that ask for a
cutter: Kerf Bend's kerf is a laser's, Minimum Radius is an analysis, and
the wood joints and the sheet reliefs ask for no tool.

- *Sizes Typed Here* first, then the suitable tools of the design's machines,
  the project's and My library's under their places (`cam_cutters`). The
  design's are read with the panel; the libraries' files aside
  (`CommandContext::readAside`), so that a slow folder never holds its
  opening.
- A tool fills the sizes, and its name, key, kind and sizes go into the
  feature's `cutter`. A size typed after it makes them one's own again.
- The note under it (`cutter_note`) says when the tool has other sizes now,
  with **Take the New Sizes**; when it is not among the tools; and when its
  flutes are shorter than the cut (the preview report's `cut_depth`), which
  the list marks too.

## Logs and tests

- `CAM libraries opened on tools`, `CAM libraries tab: holders`; each panel
  under its own name (`CNC Tools`, `CNC Machines`, `CNC Holders`, `CNC
  Fixtures`, `CNC Templates`, `CNC Cutting Data`): `… groups: This design 1 |
  This project 0 | My library 2 | Built-in 2`, `… folded:`, `… grayed:`, `…
  changed copies:`, `… selected: Shop Router (user)`, `… editing: …`, `…
  copied to project: …`, `… duplicated as: …`, `… renamed: … to …`, `…
  delete: <the question>`, `… deleted: … (project)`, `… hidden: …`, `… show
  hidden: on`.
- `CNC Tools changed values: T1 2` (or `none`), `CNC Tools reset: T1
  diameter` (`all`), `CNC Tools changed only: on`.
- `CAM cutting data shown: project mill_materials, 8 materials, 1 of its own,
  3 from user`, `CAM cutting data saved: version 2, project`.
- `Cutters of dogbone: 2 in the design`, `… 5 in the libraries`, `Cutter
  chosen for dogbone: T1 6 mm flat`.
- The controls' object names are the panel's (`camMachines`, `camHolders`,
  `camTools`, `camFixtures`, `camTemplates`, `camCuttingData`) with `Search`,
  `New`, `Duplicate`, `Delete`, `Hide`, `ShowHidden`, `Name`, `CopyTo`; the
  lists keep `camMachineList`, `camToolLibraryTree`, `camHolderTree`,
  `camFixtureList` and `camTemplateList`. A tool's values are
  `camToolValue_<field>`, their ↺ `camToolReset_<field>` and, with Changed
  only, the library's value under them `camToolNote_<field>`.

`tools/ui-cam-libraries-test.sh`, `tools/ui-cam-libraries-no-design-test.sh`
and `tools/ui-cutter-choice-test.sh`, with the ctests
`app.ui-windows-cam-libraries`, `app.ui-windows-cam-libraries-no-design` and
`app.ui-windows-cutter-choice` and their macOS twins; the unit test
`cutter_choice`; the older CNC library tests run in the same window.
