# .iam import

Part of the [import documents](../README.md#documents).

mitcad#60, stage 4. [core/ipt](../../ipt/README.md#assemblies) reads the
assembly (referenced files, occurrences, placements, the range boxes and
display transforms the file stores); `core/ffi-imports/src/iam_import.rs` makes
MitCad's components and occurrences of them and imports each part with
the `.ipt` import above, in a document of its own: its bodies become a
base feature of a component, or with `--history` its replayed design is
copied into one (`Document::add_component_copy`). Entry points: `mitcad-cli
import-iam assembly.iam [--save out.mitcad] [--report report.json]
[--search folder]... [--file saved=file]... [--list-files]
[--locate saved=file]... [--history | --preserve-history] [--no-verify]
[--no-fallback] [--no-compare] [--time-limit S] [--json]` (`import-ipt` takes an `.iam`
too), the `import_iam` command
([reference/import-export.md](../../model-api/src/reference/import-export.md#iam-import)) and File › Open
or Import in the application (the import process, as for parts).

- Each part file comes in once, its stored bodies as base features (with
  `--history` its features as the `.ipt` import replays them), and each
  occurrence is an occurrence of its component;
  sub-assemblies are components with their own occurrences.
- Referenced files are taken from a file chosen for them (`files`, by
  the saved path or its file name, mitcad#2658), else found as saved,
  relative to the assembly as it was saved, by the saved path's tail, by
  name in the assembly's folder tree, or by name in the `search_paths`
  folders in order; a part found so is checked to be the referenced
  document by the version id both files store (among several of one
  name, the one that is the document wins in whichever folder). Files
  that are not found are empty components, placed, marked with the
  saved path (the components query's `missing_file`), and reported. The
  report says how each file was found (`found_by`: `saved`, `relative`,
  `tail`, `folder_tree`, `chosen`, `searched` with its `search_path`,
  `missing`); a chosen file of another name and a chosen file that is
  not there are warnings.
- `list_files` lists the referenced files and how each is found without
  importing anything (the application's Missing Files dialog asks for
  those missing before the import; sub-assemblies found are followed).
  `locate_missing_file` fills an empty component of a missing file later
  from a file chosen then (Locate Missing File…), as the import would
  have filled it, one undo step.
- The `.ipt` import reads no other file: a derived part comes in as the
  bodies its file stores, so nothing of it can be missing.
- A part without bodies says why (mitcad#1913): its file holds none, or
  its result lists bodies the import did not find. An assembly converted
  from another format (a building model) keeps the conversion's
  translation report; what it says of such a part (that no bodies were
  read from the source file) is on the part's line of the report and in
  a warning.
- Checks against the file: each placement against the transform the file
  displays the occurrence with, each part's bodies within the range box
  the file stores for it (parts saved again after the assembly only
  reported). Where the file keeps no display transforms, the report says
  that the placements could not be compared.
- Components placed absurdly far from the rest (mitcad#7093; an assembly
  from the field had ten 25 590 km away, where its file places them) stay
  where they are, and Fit leaves them out of the view. The import says so in
  one warning for the assembly, "10 components are placed very far from the
  rest of the assembly, as the file places them. Fit leaves them out of the
  view."; the components are the places of its notice, and their names,
  occurrences and distances are in the report's `far_components` and the
  log. Which ones they are is the rule Fit uses
  (`mitcad_model::far_groups`, for a view of 4000 pixels), counted by
  occurrence over the shown bodies (`mitcad_import::iam_far`).
- Not yet: constraints and joints (the stored placements are taken as
  they are), design views and positional representations, the model state
  an occurrence uses (the part comes in in its active state).

## .iam corpus test

`iam.corpus` ([tools/cli/iam-corpus.cmake](../../../tools/cli/iam-corpus.cmake))
imports every `.iam` under `MITCAD_IPT_CORPUS` with `mitcad-cli
import-iam`, the corpus folders searched by name, each in a child process
of its own, several at once (as `ipt.corpus`). Every occurrence that is
not suppressed must be placed, every part file found must import, every
placement must agree with the displayed one and every part's bodies must
lie within their stored range box, and every part whose result lists
bodies must bring them (a part without geometry is one whose file holds
none; the import says why, with what a converted assembly's translation
report says of it, mitcad#1913); files that are not in the corpus
(library parts, files of other projects) are reported, not failed.
The assemblies that take 20 to 70 s each in a bundle check have a test of
their own, `iam.corpus_assembly.<id>`, by content id (every copy of the
file in the corpus; the list is `iam_own_assemblies` in
[tools/cli/CMakeLists.txt](../../../tools/cli/CMakeLists.txt)), and
`iam.corpus` checks all the others but two long ones, which take the same
way as these (mitcad#6060); an assembly whose file
changes gets another id and is back in `iam.corpus`.

Results (dev build, 2026-10-09) on a private project tree of 166
assemblies: see [core/ipt/README.md](../../ipt/README.md#results-on-the-assemblies).

