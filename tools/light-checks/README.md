<!-- SPDX-License-Identifier: MIT -->
# Light checks

Scripts that read a branch's changed files and find, in seconds and
without a build or the app, slips that otherwise fail a scoped check
(`tools/check-all.sh`) an hour in (mitcad#5410). Each one came from a
bundle check that failed on such a slip.

```bash
tools/light-checks/run-all.sh <worktree> [--base REF] [--only NAME,...] [--all]
    [--compile-commands FILE [--from-tree DIR] (--compiler CMD | --build-root DIR)]
```

`run-all.sh` prints its own command line, then a line per check: `ok`,
`skip` with why, or `FAIL` with the check's findings and the command that
repeats it. It exits 1 when a check failed. A check whose findings are
warnings (`test-links`, a lookup by text) prints `WARN` with its findings
and the command instead, and does not fail.
A check that exits with warnings only (lclib's `WARNED`, such as
`api-schemas`) prints `WARN` with a check's warnings and that command too;
a WARN is no failure.

Every check also runs alone:

```bash
python3 -I tools/light-checks/<check>.py [WORKTREE] [--base REF] [--files F...] [--all]
```

- by default it reads the files the branch changed since its merge base
  with `--base` (`origin/dev`): committed, uncommitted and untracked;
- `--files` reads the given files whole, `--all` every file of its kind
  (the proof that the tree as it is has no finding);
- it prints a line per finding, `<file>:<line>: <what is wrong>`, and a
  last line; it exits 0 without a finding, 1 with one, 2 when it cannot
  run (a file it needs is missing, git fails), 3 when it has only
  warnings (`<file>:<line>: warning: ...`; a check that cannot be sure
  says so rather than fail).

## The checks

| Check | What it finds | What it reads |
|---|---|---|
| `conflict-markers.py` | Lines starting with `<<<<<<< `, `>>>>>>> ` or `\|\|\|\|\|\|\| ` that a merge left. `--ref REF` checks a commit's whole tree as git has it (a bundle merge's result before its push, under a second). | The changed files; with `--ref` or `--all`, `git grep`. |
| `cli-script-keys.py` | A key a command of a CLI test script does not take: a step `{"cmd": …}` against its command's serde variant, a `{"preview": {…}}` against the preview's own enum (`PreviewCommand`, which takes no `uid`). A command whose variant takes any key (no `deny_unknown_fields`, a flattened field, a struct it cannot find) is not checked, nor are expected refusals (`{"expect": {"command": …}}`). | The changed `.json` scripts under `tools/` (the CLI tests', the UI tests' setups, the libraries'), every one when a Rust source of the enums changed; the command enums (`#[serde(tag = "cmd")]`, plain or through `named_enum!`) of `core/model-api/src`, `core/model/src` and `core/model-base/src` (`rustscan.py`). |
| `cpp-compiler-check.py` | Errors and warnings of the changed C and C++ files compiled `-fsyntax-only` with another compiler: the build root's GCC (`--build-root DIR`, through `tools/dev-env/build-root.sh run`) or any (`--compiler CMD`). | A configured build's `compile_commands.json` (`--compile-commands`, made in `--from-tree`): sources and include folders of that tree are read from the worktree, generated headers and the build's dependencies stay the build's. A changed header brings the source of its stem; a new file borrows its folder's command. |
| `reference-lint.py` | In the API reference (`core/model-api/src/reference/*.md`), as `model_reference` reads it (`reflint.py`, a port of `core/mcp/src/reference.rs`): a section name the MCP tools name that no heading carries (`sections`); a link into the reference to a missing file or heading, or into the old `commands*.md` stubs (`links`, slugs by `tools/reference-move/reflib.py`); a level-3 section or a feature type's section over core/mcp's `LIMIT`, or a contents outline over its cut (`sizes`); a command an external client may run without a complete entry: table rows, or a section that shows it as `"cmd": "<name>"` or names it in backticks, not cut (`commands`); a heading of levels 2 to 6 outside code blocks whose (heading, level) has no row in `tools/reference-move/manifest.tsv`, or only rows of another topic unless it is a context heading, with the row's level when only the level differs (`manifest`, core/mcp's `every_heading_of_the_topic_files_is_in_the_manifest`); an external query without an example on its page of the API reference: no code block or inline code of it as JSON (`{"query": "<name>", …}`), no `QUERY_EXAMPLES` entry, no table row with an empty Fields cell; a `QUERY_EXAMPLES` entry listed twice, of a name that is no external query, or no JSON request of its own query (`examples`, core/mcp's `no_name_is_without_an_example` and `query_examples.rs`'s test). `--parts` runs some. | The topic files in `tools/reference-move/topics.tsv`'s order; `core/mcp/src/catalog.rs`, `schemas.rs`, `schemas/*.rs`, `reference.rs` (`LIMIT`), the guides' index; `core/model-api/src/classes.rs`; the feature types; `tools/reference-move/manifest.tsv`; `core/mcp/src/query_examples.rs`; for links every text file once a topic file changed (a heading renamed), else the changed ones. |
| `query-purposes.py` | An external query without its purpose in `core/mcp/src/query_purposes.rs`, a purpose of a name that is no external query, a purpose listed twice. | `QUERIES` and `QUERY_MODEL_FORMS` of `classes.rs`; `QUERY_PURPOSES`. |
| `ui-window-sizes.py` | A `window-resize` or `native-resize` the UI test driver refuses. | The changed `*.mitcad-ui` scripts, whole; the limits from `app/framework/TestDriverDocumentWindows.cpp`. |
| `ui-windows-env.py` | A Windows UI test that sets, or removes, an environment variable which `Ui-StartApp` sets again whatever it was: the application never gets the test's value (mitcad#6347). The test sets the library's own variable instead (`$script:UiAutosave`, `$script:UiThumbnails`, …). Variables the library sets only where the test has not (`if (-not $env:X)`) are the test's to set. | The changed `tools/ui-windows-*.ps1`, whole; every one when the library changed; the variables from `Ui-StartApp` in `tools/ui-windows-lib.ps1`. Its ctest reads every one too. |
| `ribbon-labels.py` | A command of the default layout whose toolbar label the label test (`app/tests/ribbon_label_fit.cpp`) cannot find. An English label the test holds to the room under the icon (the short label table, the Select group's filters) wider than it; a `warning:` line within 3 px of it ("Label widths" below). | `app/resources/layout/default.json`; the commands' names and short labels as `tools/command-labels/command-labels.py` scans them; `kCommandTexts`; `kShortLabels` and `kOwnContextLabels` (`shortLabelIds()`); for the widths the table entries on the lines the branch changed, and `kWholeInEnglish`. |
| `design-rows.py` | A line `departure fails:` the branch added to a row of `tools/cli/f3d-designs/`: a row that fails on purpose. | The lines the branch added. |
| `ribbon-width.py` | A translated toolbar label wider than the room under its icon where its English label fits there, as the label test (`app/tests/ribbon_label_fit.cpp`) fails on it; a `warning:` line within 3 px of the room, and for a label over it whose English one may be whole in Windows' narrower font ("Label widths" below). Branches commit no catalogues: the check is for the bundle's translation step (`--base HEAD` over its uncommitted fill). | The changed `app/translations/mitcad_*.ts` (not `en`, `xx`), their messages whose lines changed (every one with `--files`, `--all`); the labels the test measures, found as it finds them (`labelwidth.ribbon_labels`: the short label table, the layout's commands by `shortLabelOf`'s order, `kCommandTexts`, the extras' commands, `kOwnButtons`). |
| `reference-tickets.py` | A heading or text of the API reference that names a ticket (`(mitcad#714)`, `GitHub #557`, a bare `#12` in prose; in code only a ticket with its repository; a link's target left out), as core/mcp's test `no_heading_or_text_of_the_reference_names_a_ticket` finds it (a port of it and of `api_reference/clean.rs`'s ticket rules; mitcad#5460: that test's log does not name the branch, and two bundle checks counted four branches' lines as a failure of dev). | The topic files `core/model-api/src/reference/*.md` (not its README); the lines the branch added. |
| `api-schemas.py` | A command an external client may run without a JSON Schema, as core.model.api's test `every_permitted_command_has_a_schema_or_a_listed_reason` finds it (a text port; also the test's `WITHOUT_SCHEMA` rules, a schema module `FAMILIES` does not name, a listed command without its `spec` arm). A WARN, on a branch's changes: a permitted command whose fields the branch changed without changing its schema's file, or (an arm with a literal `"properties"` object) a field added that the arm does not name or one taken away that it still names: the slip of the drift test `the_schemas_agree_with_the_fields_the_api_reads`, which needs the built API (mitcad#5807). `--ref REV` reads a branch or a bundle's merge from git, without its checkout. | `classes.rs`; `core/mcp/src/schemas.rs` and `schemas/*.rs`; the test's `WITHOUT_SCHEMA`; for the WARN the command enums as `rustscan.py` reads them, at the branch and at its merge base. |
| `ui-design-locks.py` | A Linux shell UI test (or a script it runs with its folder, as a look) that has a design in a folder under the build that is the same in every run, without `ui_clear_design_locks "$folder"` (or the folder removed whole) before it: the design lock of a stopped run fails the later ones (mitcad#6030, mitcad#6085). A design is a `.mitcad` path in the folder, what `--open` or `--save` names there, or a `.mitcad` path in the test's UI script through a variable the test exports. | The changed `tools/ui-*.sh` (not the macOS ones, which clear in `ui_init`) and those whose `*.mitcad-ui` script changed, whole; every one for which script a test runs with its folder. |
| `test-links.py` (WARN) | A call of a free function that a test's program does not build, so its link fails (mitcad#5806; bundles 1064 and 1065): the name defined at namespace scope by a .cpp of the program's folder (not static, inline or in an anonymous namespace; in the namespace the call names), declared but not defined by a header of that folder the test includes, not declared by a linked library's header nor by the test itself, and no .cpp defining it among the program's sources. Two programs: `test_app` (app/'s .cpp files) and the geometry's test bundles `test_geometry_<bundle>` (the shared test helpers of geometry/tests/, such as test_main.cpp). A registration that hands its program to another CMake command (`mitcad_keyboard_layout_input(test_app)`) adds sources it cannot see: its sources are not checked. Members, other test programs and the libraries' own links are not checked. | The sources of those programs the branch changed (the lines it added) and every source of a changed registration (`app/tests/unit/*.cmake`, `geometry/tests/bundled/*.cmake`), whole; the programs' sources as `target_sources`, `add_executable` and `set`/`list(APPEND)` of app/CMakeLists.txt, the geometry's CMakeLists.txt files and the registrations list them; the folder's .cpp files that name a called function; the headers the test includes, through the folder's own. |
| `slow-steps-cmake.py` | A CMake script that uses `IN_LIST` itself or includes `slow-steps.cmake`, whose functions use it, without a `cmake_minimum_required` before it: `IN_LIST` needs policy CMP0057, which the build root's CMake 3.28 leaves unset in such a script, so the test fails at once there; CMake 4 always has it, so a run there cannot show the fault (mitcad#6315, mitcad#6321). `slow-steps.cmake` itself is only included and needs no line. | The changed `.cmake` scripts under `tools/`, whole, their comments left out. |
| `settings-catalogue.py` | A settings key of the application without a class (synced, device, secret) in the settings catalogue, as core.cloud's test `every_settings_key_of_the_application_has_a_class` finds it (a text port of `core/cloud/src/tests/settings_catalogue.rs`: a change of its reading goes into both; mitcad#6395). On a branch only the keys its merge base has not: one it brought, or one whose row it took away; a key dev itself lacks a row for shows with `--all`. | The sources of `app/` (`.cpp`, `.hpp`, `.mm`, no `tests` folder), all of them once the branch changed one, the catalogue or the test; the rows of `core/cloud/src/settings/catalogue.rs`; the test's `NOT_SETTINGS`; the same at the merge base when a key has no row. |
| `ui-log-pipes.py` | A UI test's "this was not logged" check that can pass although the line is there (mitcad#6474): `tail … "$UI_LOG" \| grep -q … && ui_fail`, or the same as `if …; then ui_fail`, in a script with `pipefail`. `grep -q` ends at the first match, the writer before it dies of SIGPIPE when more of the log follows, and the pipeline's status skips `ui_fail`. `ui_expect_none` (`tools/ui-test-lib.sh`) or `grep -q … < <(…)` has no such pipeline. A writer of a few lines (`echo`, `tail -1`, `head`, `sed -n 2p`) is no finding. | The changed `tools/ui-*.sh` that set `pipefail`, whole. |
| `crate-reads.py` | A file or folder outside `core/` (and outside the crate) that a crate's tests open at run time through `CARGO_MANIFEST_DIR` and that `READS` of their `mitcad_cargo_test` does not name (mitcad#6474): a scoped check skips those tests when only that file changed. `include_str!` needs no declaration. A declared folder stands for its files without the Markdown documents, which `<folder>/*.md` names. `reference_files_tests.rs` of core/mcp, which reads every text file for links into the API reference, is left out: `reference-lint` reads the changed ones. | The changed `.rs` files of the workspace's crates, whole, every one when `core/CMakeLists.txt` changed; the registrations there; the members of `core/Cargo.toml`. |

Not checked on purpose: level-2 sections of the reference, which are
larger than `LIMIT` by design and answered in brief or in parts.

## The C++ check and the build root

The release builds with the build root's GCC (`tools/dev-env/build-root.sh`,
Ubuntu 24.04's GCC 13), which refuses code a newer host GCC accepts. On a
machine with a build root and a warm build:

```bash
python3 -I tools/light-checks/cpp-compiler-check.py <worktree> \
    --compile-commands <checkout>/build/dev/compile_commands.json --from-tree <checkout> \
    --build-root <root>
```

(`tools/check-root-compile.py` is check-all's step for the same, on the
checkout's own build.)

## Tests

`test_<name>.py` beside the scripts runs them on fixtures it writes (a git
repository where the branch's changes matter, a stand-in compiler); each
is the ctest `repo.light-checks-<name>` (`CMakeLists.txt` registers every
`test_*.py`). Conflict markers in the tests are made at run time, so that
the repository has none.

## Label widths

`labelwidth.py` measures a toolbar label as the label test does on Linux
(20 bundle checks failed on such labels, bundle-dev-1156 the last): one
line, in 0.85 of the 9 pt interface font at the offscreen platform's 96 dots to the inch, which Qt draws at a whole 10 px;
the room is `ribbonLabelWidthLimit` of the Floating layout's 30 px icon, 75
px. The labels are never split over two lines: a label wider than the
room is elided. The fonts are fontconfig's (`fc-match sans-serif`, then
its Japanese, Chinese and Korean fallbacks for the characters it lacks),
read from their own tables without a font library; `--font FILE[:INDEX]`
gives others (the tests use the repository's Liberation Sans). Without
fontconfig and `--font` the measuring is skipped.

As Qt does it: each glyph's advance is cut to 1/64 px, the interface
font's pair kerning (GPOS `kern`) is added, the printed px are the sum
rounded, and a label is whole when the unrounded sum is within the room
(`QFontMetrics::elidedText`), so a label of 75 px may be elided.

Calibrated against the 460 labels the test printed as too wide in the
bundle checks' logs (Noto Sans and Noto Sans CJK): 456 of the printed
widths agree to the pixel, four Japanese and Korean labels by 1 px; all
460 are not whole by the measure; the dev tree's catalogues (`--all`)
have no label over the room. The warning band of 3 px is thus three
times the largest error. `test_ribbon_width.py`'s `Calibration` repeats
it on some of those labels where the interface font is Noto Sans.

**Names at the edge of the room.** The test holds a language only where the
English label is whole, and Windows' interface font (Segoe UI) is narrower:
31 labels the test printed there took 0.91 to 0.98 of their width in Noto
Sans, 0.93 on average. Thermal Settings (80 px) and Heat Generation (77 px)
were over the room here, so `ribbon-width.py` passed over them, and whole on
Windows, where the test failed on their translations. It now warns of a
translation over 81 px (`labelwidth.EDGE`) whose English label is over the
room but not over 81 px. It is a warning, not a finding: the factor differs
from text to text, and Windows' font is not here to measure in.
