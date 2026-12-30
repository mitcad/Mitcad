<!-- SPDX-License-Identifier: MIT -->
# Light checks

Scripts that read a branch's changed files and find, in seconds and
without a build or the app, slips that otherwise fail a scoped check
(`tools/check-all.sh`) an hour in (mitcad#5410). Each one came from a
bundle check that failed on such a slip.

```bash
tools/light-checks/run-all.sh <worktree> [--base REF] [--only NAME,...] [--all]
    [--compile-commands FILE [--from-tree DIR] (--compiler CMD | --build-root DIR)]
tools/light-checks/run-all.sh <worktree> --merged [--head REV] [--base REF]    # a merged tree
```

`run-all.sh` prints its own command line, then a line per check: `ok`,
`skip` with why, or `FAIL` with the check's findings and the command that
repeats it. It exits 1 when a check failed. A check whose findings are
warnings (`test-links`, a lookup by text) prints `WARN` with its findings
and the command instead, and does not fail.
A check that exits with warnings only (lclib's `WARNED`, such as
`api-schemas`) prints `WARN` with a check's warnings and that command too;
a WARN is no failure.
With `--merged` only the slip checks run, on a commit that merged several
branches ("The slip checks" below).

Every check also runs alone:

```bash
python3 -I tools/light-checks/<check>.py [WORKTREE] [--base REF] [--files F...] [--all]
```

- by default it reads the files the branch changed since its merge base
  with `--base` (`origin/dev`): committed, uncommitted and untracked
  ("What a branch changed" below);
- `--files` reads the given files whole, `--all` every file of its kind
  (the proof that the tree as it is has no finding);
- it prints a line per finding, `<file>:<line>: <what is wrong>`, and a
  last line; it exits 0 without a finding, 1 with one, 2 when it cannot
  run (a file it needs is missing, git fails), 3 when it has only
  warnings (`<file>:<line>: warning: ...`; a check that cannot be sure
  says so rather than fail).

## What a branch changed

`lclib.merge_base()` says which commit a worktree is compared with, for
every check here and for `tools/translations/check-contexts.py`:

- On a branch of dev it is the merge base of HEAD and `origin/dev`. While
  a merge is not committed yet, what is being merged counts too
  (`MERGE_HEAD`): dev's files in the open merge are dev's.
- On a branch of another line (`--base` names it) that has merged dev or
  main since, it is the commit of the line, dev or main that the fewest
  files differ from. Otherwise all that dev did since the line last took
  it would be the branch's change: 8321 files where 101 are its own.

A file left out so is byte for byte the one dev or main has, and it was
checked there. The line's own files differ from dev's, so they are read.
A slip between what dev brought and what the line had needs one of them.
M and N of `rust-slips.py` also read what the merge brought.

Not seen: a method (`.name(…)`, E) or a C++ function (E of `cpp-slips.py`)
whose arguments the merged dev changed, or that it took away, called in the
line's own files in the old way. On a branch of dev that is the same once
dev is merged in; the build finds it.

## The checks

| Check | What it finds | What it reads |
|---|---|---|
| `conflict-markers.py` | Lines starting with `<<<<<<< `, `>>>>>>> ` or `\|\|\|\|\|\|\| ` that a merge left. `--ref REF` checks a commit's whole tree as git has it (a bundle merge's result before its push, under a second). | The changed files; with `--ref` or `--all`, `git grep`. |
| `cli-script-keys.py` | A key a command of a CLI test script does not take: a step `{"cmd": …}` against its command's serde variant, a `{"preview": {…}}` against the preview's own enum (`PreviewCommand`, which takes no `uid`). A command whose variant takes any key (no `deny_unknown_fields`, a flattened field, a struct it cannot find) is not checked, nor are expected refusals (`{"expect": {"command": …}}`). | The changed `.json` scripts under `tools/` (the CLI tests', the UI tests' setups, the libraries'), every one when a Rust source of the enums changed; the command enums (`#[serde(tag = "cmd")]`, plain or through `named_enum!`) of `core/model-api/src`, `core/model/src` and `core/model-base/src` (`rustscan.py`). |
| `cpp-compiler-check.py` | Errors and warnings of the changed C and C++ files compiled `-fsyntax-only` with another compiler: the build root's GCC (`--build-root DIR`, through `tools/dev-env/build-root.sh run`) or any (`--compiler CMD`). | A configured build's `compile_commands.json` (`--compile-commands`, made in `--from-tree`): sources and include folders of that tree are read from the worktree, generated headers and the build's dependencies stay the build's. A changed header brings the source of its stem; a new file borrows its folder's command. |
| `reference-lint.py` | In the API reference (`core/model-api/src/reference/*.md`), as `model_reference` reads it (`reflint.py`, a port of `core/mcp/src/reference.rs`): a section name the MCP tools name that no heading carries (`sections`); a link into the reference to a missing file or heading, or into the old `commands*.md` stubs (`links`, slugs by `tools/reference-move/reflib.py`); a level-3 section or a feature type's section over core/mcp's `LIMIT` (`sizes`; the headings have no limit, mitcad#7889); a command an external client may run without a complete entry: table rows, or a section that shows it as `"cmd": "<name>"` or names it in backticks, not cut (`commands`); a heading of levels 2 to 6 outside code blocks whose (heading, level) has only rows of another topic in `tools/reference-move/manifest.tsv` unless it is a context heading; one without a row is new and no finding (`manifest`, core/mcp's `every_heading_with_a_row_is_in_its_topic`); an external query without an example on its page of the API reference: no code block or inline code of it as JSON (`{"query": "<name>", …}`), no `QUERY_EXAMPLES` entry, no table row with an empty Fields cell; a `QUERY_EXAMPLES` entry listed twice, of a name that is no external query, or no JSON request of its own query (`examples`, core/mcp's `no_name_is_without_an_example` and `query_examples.rs`'s test). `--parts` runs some. | The topic files in `tools/reference-move/topics.tsv`'s order; `core/mcp/src/catalog.rs`, `schemas.rs`, `schemas/*.rs`, `reference.rs` (`LIMIT`); `core/model-api/src/classes.rs`; the feature types; `tools/reference-move/manifest.tsv`; `core/mcp/src/query_examples.rs`; for links every text file once a topic file changed (a heading renamed), else the changed ones. |
| `query-purposes.py` | An external query without its purpose in `core/mcp/src/query_purposes.rs`, a purpose of a name that is no external query, a purpose listed twice. | `QUERIES` and `QUERY_MODEL_FORMS` of `classes.rs`; `QUERY_PURPOSES`. |
| `ui-window-sizes.py` | A `window-resize` or `native-resize` the UI test driver refuses. | The changed `*.mitcad-ui` scripts, whole; the limits from `app/framework/TestDriverDocumentWindows.cpp`. |
| `ui-windows-env.py` | A Windows UI test that sets, or removes, an environment variable which `Ui-StartApp` sets again whatever it was: the application never gets the test's value (mitcad#6347). The test sets the library's own variable instead (`$script:UiAutosave`, `$script:UiThumbnails`, …). Variables the library sets only where the test has not (`if (-not $env:X)`) are the test's to set. | The changed `tools/ui-windows-*.ps1`, whole; every one when the library changed; the variables from `Ui-StartApp` in `tools/ui-windows-lib.ps1`. Its ctest reads every one too. |
| `ribbon-labels.py` | A command of the default layout whose toolbar label the label test (`app/tests/ribbon_label_fit.cpp`) cannot find. An English label the test holds to the room under the icon (the short label table, the Select group's filters) wider than it; a `warning:` line within 3 px of it ("Label widths" below). | `app/resources/layout/default.json`; the commands' names and short labels as `tools/command-labels/command-labels.py` scans them; `kCommandTexts`; `kShortLabels` and `kOwnContextLabels` (`shortLabelIds()`); for the widths the table entries on the lines the branch changed, and `kWholeInEnglish`. |
| `design-rows.py` | A line `departure fails:` the branch added to a row of `tools/cli/f3d-designs/`: a row that fails on purpose. | The lines the branch added. |
| `ribbon-width.py` | A translated toolbar label wider than the room under its icon where its English label fits there, as the label test (`app/tests/ribbon_label_fit.cpp`) fails on it; a `warning:` line within 3 px of the room, and for a label over it whose English one may be whole in Windows' narrower font ("Label widths" below). Branches commit no catalogues: the check is for the bundle's translation step (`--base HEAD` over its uncommitted fill). | The changed `app/translations/mitcad_*.ts` (not `en`, `xx`), their messages whose lines changed (every one with `--files`, `--all`); the labels the test measures, found as it finds them (`labelwidth.ribbon_labels`: the short label table, the layout's commands by `shortLabelOf`'s order, `kCommandTexts`, the extras' commands, `kOwnButtons`). |
| `reference-tickets.py` | A heading or text of the API reference that names a ticket (`(mitcad#714)`, `GitHub #557`, a bare `#12` in prose; in code only a ticket with its repository; a link's target left out), as core/mcp's test `no_heading_or_text_of_the_reference_names_a_ticket` finds it (a port of it and of `api_reference/clean.rs`'s ticket rules; mitcad#5460: that test's log does not name the branch, and two bundle checks counted four branches' lines as a failure of dev). | The topic files `core/model-api/src/reference/*.md` (not its README); the lines the branch added. |
| `api-schemas.py` | A command an external client may run without a JSON Schema, as core.model.api's test `every_permitted_command_has_a_schema` finds it (a text port; also the test's `WITHOUT_SCHEMA` rules, a schema module `FAMILIES` does not name, a listed command without its `spec` arm). A WARN, on a branch's changes: a permitted command whose fields the branch changed without changing its schema's file, or (an arm with a literal `"properties"` object) a field added that the arm does not name or one taken away that it still names: the slip of the drift test `the_schemas_agree_with_the_fields_the_api_reads`, which needs the built API (mitcad#5807). `--ref REV` reads a branch or a bundle's merge from git, without its checkout. | `classes.rs`; `core/mcp/src/schemas.rs` and `schemas/*.rs`; the test's `WITHOUT_SCHEMA`; for the WARN the command enums as `rustscan.py` reads them, at the branch and at its merge base. |
| `ui-design-locks.py` | A Linux shell UI test (or a script it runs with its folder, as a look) that has a design in a folder under the build that is the same in every run, without `ui_clear_design_locks "$folder"` (or the folder removed whole) before it: the design lock of a stopped run fails the later ones (mitcad#6030, mitcad#6085). A design is a `.mitcad` path in the folder, what `--open` or `--save` names there, or a `.mitcad` path in the test's UI script through a variable the test exports. | The changed `tools/ui-*.sh` (not the macOS ones, which clear in `ui_init`) and those whose `*.mitcad-ui` script changed, whole; every one for which script a test runs with its folder. |
| `test-links.py` (WARN) | A call of a free function that a test's program does not build, so its link fails (mitcad#5806; bundles 1064 and 1065): the name defined at namespace scope by a .cpp of the program's folder (not static, inline or in an anonymous namespace; in the namespace the call names), declared but not defined by a header of that folder the test includes, not declared by a linked library's header nor by the test itself, and no .cpp defining it among the program's sources. Two programs: `test_app` (app/'s .cpp files) and the geometry's test bundles `test_geometry_<bundle>` (the shared test helpers of geometry/tests/, such as test_main.cpp). A registration that hands its program to another CMake command (`mitcad_keyboard_layout_input(test_app)`) adds sources it cannot see: its sources are not checked. Members, other test programs and the libraries' own links are not checked. | The sources of those programs the branch changed (the lines it added) and every source of a changed registration (`app/tests/unit/*.cmake`, `geometry/tests/bundled/*.cmake`), whole; the programs' sources as `target_sources`, `add_executable` and `set`/`list(APPEND)` of app/CMakeLists.txt, the geometry's CMakeLists.txt files and the registrations list them; the folder's .cpp files that name a called function; the headers the test includes, through the folder's own. |
| `slow-steps-cmake.py` | A CMake script that uses `IN_LIST` itself or includes `slow-steps.cmake`, whose functions use it, without a `cmake_minimum_required` before it: `IN_LIST` needs policy CMP0057, which the build root's CMake 3.28 leaves unset in such a script, so the test fails at once there; CMake 4 always has it, so a run there cannot show the fault (mitcad#6315, mitcad#6321). `slow-steps.cmake` itself is only included and needs no line. | The changed `.cmake` scripts under `tools/`, whole, their comments left out. |
| `settings-catalogue.py` | A settings key of the application without a class (synced, device, secret) in the settings catalogue, as core.cloud's test `every_settings_key_of_the_application_has_a_class` finds it (a text port of `core/cloud/src/tests/settings_catalogue.rs`: a change of its reading goes into both; mitcad#6395). On a branch only the keys its merge base has not: one it brought, or one whose row it took away; a key dev itself lacks a row for shows with `--all`. | The sources of `app/` (`.cpp`, `.hpp`, `.mm`, no `tests` folder), all of them once the branch changed one, the catalogue or the test; the rows of `core/cloud/src/settings/catalogue.rs`; the test's `NOT_SETTINGS`; the same at the merge base when a key has no row. |
| `ui-log-pipes.py` | A UI test's "this was not logged" check that can pass although the line is there (mitcad#6474): `tail … "$UI_LOG" \| grep -q … && ui_fail`, or the same as `if …; then ui_fail`, in a script with `pipefail`. `grep -q` ends at the first match, the writer before it dies of SIGPIPE when more of the log follows, and the pipeline's status skips `ui_fail`. `ui_expect_none` (`tools/ui-test-lib.sh`) or `grep -q … < <(…)` has no such pipeline. A writer of a few lines (`echo`, `tail -1`, `head`, `sed -n 2p`) is no finding. | The changed `tools/ui-*.sh` that set `pipefail`, whole. |
| `log-names.py` | A log line of the application (`qDebug`, `qInfo`, `qWarning`, `qCritical`) that writes a design's, project's or file's name without the mark a report's log is masked by, `logname::design(…)`, `project`, `file` (`app/mcp/LogNames.hpp`, mitcad#6885): a call that gives a name (`designCueName()`, `QFileInfo(…).fileName()`, a project list's `keyOf(row)`, whose mark is `loggedRowKey(…)`), a variable that got one before in the function, one called `design`, `projectName`, `m_file`. Also the words of an error or a refusal, `errorText(…)`, `errorMessageOf(…)`, `modelText(…)`, `agentErrorText(…)`, `agentText(…)` or `errorDetailOf(…)`, or a variable or member that got them before in the function, without `logname::text(…)`: they can begin with a path or quote a name (mitcad#7045, mitcad#7046); so too in the words of a command's `result.log`, which the panel logs. The same words given back by a function, a member or a parameter, known by its name (`error`, `refusal`, `why`, `m_lastError`, `lastError()`, `e.what()`, an answer's `"message"`), and whatever a line that ends in `refused: %1`, `not read: %1`, `notice: %1`, ... or names a dialog's buttons puts there under any name (mitcad#7048); not a number, an error's class or a `const char*`. Also a mark in a statement without `noquote()`, which would write it out. A name that is no user's, and an error's words that can hold no name, go into the script's `SAFE` with why, a reason that is fixed words at every caller into `FIXED`. | The lines the branch added in `app/`'s `.cpp`, `.hpp` and `.mm`, without its tests and the UI test driver. |
| `crate-reads.py` | A file or folder outside `core/` (and outside the crate) that a crate's tests open at run time through `CARGO_MANIFEST_DIR` and that `READS` of their `mitcad_cargo_test` does not name (mitcad#6474): a scoped check skips those tests when only that file changed. `include_str!` needs no declaration. A declared folder stands for its files without the Markdown documents, which `<folder>/*.md` names. `reference_files_tests.rs` of core/mcp, which reads every text file for links into the API reference, is left out: `reference-lint` reads the changed ones. | The changed `.rs` files of the workspace's crates, whole, every one when `core/CMakeLists.txt` changed; the registrations there; the members of `core/Cargo.toml`. |
| `geometry-test-headers.py` | A shared header of the geometry tests that brings too much of MitCad (mitcad#6631): the umbrella `mitcad/geometry/geometry.hpp` in a header of `geometry/tests`, itself or through another header (a change in any geometry header then compiles every test with it again); any header of MitCad's libraries in `check_core.hpp` or `port/port_test.hpp`, or in a header of the tests' own that they include (the port's tests test OCCT alone). A test's own includes are not checked: `tools/geometry-test-includes.py` puts them in. | The headers of `geometry/tests` and what they include, comments left out, once the branch changed a header under `geometry/` or `tools/test-bundle/`. |
| `rust-slips.py` | Rust that would not compile: a path or an import that leads nowhere, a struct's literal without one of its fields, a name twice, a call with another number of arguments, a missing `use`, `Eq` over a float, a `match` without a variant, a method on a number without a type, a field or tuple in the shape it had before a change elsewhere, a `#[path]` line without its module, a document's call without `DocumentApi` ("The slip checks" below, A to F, I, J, L to O and Y). | The changed `.rs` files, and those that name what the branch took away or changed; the modules, imports and items they lead to (`rustmap.py`), on the branch and at its merge base; for M and N also what the target has changed since the branch was cut (`rustshapes.py`). |
| `cpp-slips.py` | C++ that would not compile or link: one name for two values, a member or function twice, a call of what is gone or in the old way, a missing header, a function beside a namespace of its name or sought in the wrong one, a macro given too many arguments, a raw string too long for MSVC, the Rust bridge's headers in the unit test program (C to G and R to X there). | The changed C++ files and the headers they reach (`cppmap.py`), on both sides; `occt-headers.tsv`; for G the programs' sources as `test-links.py` reads them. |
| `name-slips.py` | Two tests of one CMake name, two port tests of one patch number, one key twice in a `.toml` or `.tsv` table, `set_tests_properties` of a test that nothing makes (H, K and P there). | The CMake files and `geometry/tests/port/`; the changed `.toml` and `.tsv` files, on both sides. |
| `unit-spaces.py` | A test's expected text with a plain space between a number and its unit where the program shows U+00A0; a UI script's `set nbsp ' '` with an ordinary space (Q there). | The lines the branch added to `app/tests/` and to the `*.mitcad-ui` scripts; once one of them has such a text, the literals of `app/` with U+00A0 and the CNC messages of `app/cam/CamMessages.cpp`, on the branch and on its target. |
| `unnamed-modules.py` | A `.rs` file below a crate's `src/` that no module names (mitcad#6796): cargo leaves it out without a word, so its code is dead and tests in it never run. `mod name;` counts at any level, inside `mod outer { … }`, with `#[path = "…"]` and under any `#[cfg(…)]`, as does `include!("….rs")`; a line in a comment or a string does not. | The crates of the changed `.rs` and `Cargo.toml` files, whole (a line taken out of `lib.rs` leaves a file the branch did not touch), from the roots cargo starts at: `lib.rs`, `main.rs`, `src/bin`, `build.rs`, `tests`, `examples`, `benches` and the paths in `Cargo.toml`. |
| `test-kernels.py` | A geometry kernel of a test's own (`impl Kernel for`) under `core/`, outside `core/ffi-kernel` (the OCCT kernel) and `core/model-testkit` (the mock kernel): the model, its api and the import are generic over the kernel, so every document made with it compiles them once more (mitcad#6630). The mock kernel gets a setting instead ([core/model-tests/README.md](../../core/model-tests/README.md)). Small kernels of one function's tests that make no document are listed by file and name (`LISTED`); an entry whose kernel is gone is a finding too. | The changed `.rs` files under `core/`, whole, their comments and strings left out. |
| `query-commands.py` | A query of the model API that runs a command (`doc.fork()…command(…)`): the crate that compiles the queries for a kernel (`core/ffi-queries`, `core/model-tests/support-queries`) then compiles every command too (mitcad#6633). The query calls the function that does the command's work. The calls are followed by name from `query` and from the methods of `AnalysisApi` and `ReportApi`: a bare name through the source's `use` lines, a method on `Document` and on the types that the functions reached name. | Every source of `core/model-api/src` but its tests, once the branch changed one. |
| `model-layers.py` | A CAM command written in `core/model` (a file `document/cam*`, or an `impl` of the document in `cam/`), and a dependency of `core/model`, or of its own tests, that leads to `core/model-cam` (mitcad#6409): either makes a change in a CAM command compile the model again. | The changed files of `core/model`'s CAM; every manifest of `core/` when one changed; with `--all` both, whole |
| `ui-work-folders.py` | A Linux shell UI test that has its work folder in the build folder (mitcad#7805): one made by `mktemp -d`, given to a variable `work` (or directly to a `…_WORK`), or the one a `--save` writes to. A check node has that folder over the network, and each step on a design there waits when the file server stalls. The work folder is `mktemp -d "${TMPDIR:-$root/build}/ui-<name>.XXXXXX"` ([Temporary folders](../testrun/README.md#temporary-folders)). One that stays says why in the comment right above the line that names it: `# Work folder in the build tree, large files: <why>` or `# Work folder in the build tree, read after the run: <why>`; such a comment above anything else is a finding too. Also a project or a component library that `mitcad-cli` makes there (`library init`, `add`, `index`, `fetch`; `project create`, `init`, `new-design`, `mkdir`, `add-files`), or the cache `library fetch` fills (mitcad#7593): `mitcad-cli` flushes each of their files to disk, and only large files excuse it. The folder is followed through variables, `for` lists, the arguments of functions, the files the test sources and the scripts it runs (a look) with what it exports to them. Not seen: a folder reached by `cd` alone, a script named only by a variable, a fixed folder under another name than `work` that no `--save` writes to. | The changed `tools/ui-*.sh` (not those of macOS and Windows) and every one that sources or runs a changed one, whole. Its ctest reads every one, whenever one of them changed. |
| `ui-layout-passes.py` | A UI test that reads, after a loop with `ui_layout_pass "$layout" \|\| continue`, what another run's pass left (mitcad#7620): each run makes one pass of such a loop, Floating in the test's own run, Docked in its `-docked` twin. An array's item beyond those one pass adds (`${kept[1]}`), an item or a file under a layout's name that the body names by the loop's variable (`${size[docked]}`, `"$work/docked-look.png"`). What one pass compares, it makes itself. A line under `if ui_layout_part …; then` is no finding. Not seen: a pass that opens a design which the other pass saved, a loop inside another loop, an array filled in a loop of the body. | The changed `tools/ui-*.sh`, whole. |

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
the repository has none. The fixtures go to the test's own temporary folder
from the test runner, on the machine the test runs on
([Temporary folders](../testrun/README.md#temporary-folders)), not to the
build folder, which a check node has over the network: a test with a
repository for each of its cases waited there several times as long as it
computed (mitcad#7518). Only the whole-tree tests' word index stays beside
the build, for the next run.

The fixtures (`lctest.py`) go into the folder the test runner gives each test
([temporary folders](../testrun/README.md#temporary-folders)), without the
runner into the build folder. A check node reaches the build folder over the
network, and a fixture's repository is hundreds of small files: in the build
folder `repo.light-checks-slips-merged` took 7 to 84 s on nodes for 2 to 6 s
of CPU time (mitcad#7523). Each check a test starts is a Python and
several gits of its own, so a test names the checks it is about (`--only`)
and one test runs all of them.

A test with many small fixtures runs its check in its own process
(`check_here()`), which reads and compiles the script once; one case runs it
as a program (`check()`), as `run-all.sh` does. `test_log_names.py` started a
Python for each of some 75 fixtures, and got slower with every other test on
its node (mitcad#7625).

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

## The slip checks

Twenty-five slips, most of which stopped merged bundles again and again, most
of them the build (mitcad#6777, mitcad#6881, mitcad#7158; W, X and Y came later). Four programs read them from the text,
without a compiler and without a build folder:

- **on a branch** (`run-all.sh <worktree>`): the worktree against its merge
  base with `--base`. A finding is a `FAIL`;
- **on a merged tree** (`run-all.sh <worktree> --merged [--head REV]
  [--base REF]`): the commit `--head` (`HEAD`), as git has it, against its
  merge base, after a bundle's last merge. A finding is a line for the
  merge's worker, `<file>:<line>: <letter>: <slip> [fix-A with fix-B]` with
  the branches whose merges brought the two places (`dev` for one that was
  there), printed as `WARN`; the command exits 0. This is the one command a
  bundle's merge calls, before the bundle's check.

A program whose every check was skipped has read nothing: it ends with
`nothing was read` and exit 4, `run-all.sh` prints `NONE` for it instead of
`ok`, and exits 4 with `--merged` (0 on a branch, which it never stops).

To bound the memory, read one bundle at a time. Do not use `ulimit -v`: git
maps its pack files into the address space and fails under it, so that
nothing is read.

**What a run costs.** The checks run at every hand-in, many worktrees at
once beside a build. `run-all.sh` therefore runs three checks at a time
(`--jobs`; they wait for the disk more than they compute), the long ones first,
at the lowest priority, and nothing here starts a search of
git's: `git grep` reads the whole tree for each pattern, on every core. A
tree's texts come through one `git cat-file --batch`, and an index of their
words (`treeindex.py`) says which files have a name. The index is kept in
`~/.cache/mitcad/light-checks` (`rust.index` and `cpp.index`, 10 to 60 MB
each; `MITCAD_LIGHT_CACHE` names another folder, `none` keeps nothing), by
git's names of the texts, for every worktree of the machine: a run reads
only the texts no run has read before. It is written over by a rename and
made anew when it holds three times a tree's files or cannot be read, so it
may be deleted at any time; the next run then takes some 10 s more. The
tests keep none, but the two that read this whole tree
(`test_rust_slips_tree.py`, `test_cpp_slips_tree.py`), which keep their own
in the build folder, as `test_unnamed_modules.py` keeps its answers about
this tree's files (`kept.py`, below).

A check that must read a whole tree for an answer a file gives alone keeps
that answer beside the index (`kept.py`: `links.kept`, `rust-leads.kept`,
`rust-structs.kept`, `rust-enums.kept`), by git's name of the file's text and
with the program that gave it: another text or another version of the program
is worked through anew. `MITCAD_LIGHT_CHECK_TIMES=FILE` makes `run-all.sh`
write each check's seconds there, by the clock and of the CPU, so that a
check that has grown is seen by its name.

| | Slip | Found on |
|---|---|---|
| A | An import or path of the workspace that leads to no item, or to one its place does not show, also a path from an imported module (`filaments::Entry`); a re-export wider than the item; a public function or field of a type other crates cannot see, also a field of a struct they get only from a function; a method of ours that is not shown there, of the type the value is written to be when several types have one. | both |
| B | A struct's or variant's literal or pattern without `..` that lacks a field or names one there is not, in every crate and test. | both |
| C | Two `let`s of one name in a function, brought by two branches, where a line of the one reads the other's value; a value that hides the function the same block calls, unless it is a function itself, or the list it then writes to (`let out = …; out.push(…)`); in C++ two values of one name in one block. | both, the two `let`s on a merged tree |
| D | A function, type, constant, method or import twice in one module or type; a C++ member twice in its class, a function twice in a file or in two sources of one program, a class in two headers that one file includes. A module under a `cfg` of its own is a module of its own. | both |
| E | A call with another number of arguments than the function takes; a call of a function, method or variant the change took away; a variable a function still uses and no longer declares; `&f(x)?` for a `&T` where `f` gives an `Arc<T>` (or `Rc`, `Box`), which the compiler does not open through a `?`. | both |
| F | A name of the workspace without its `use`; a C++ function or class of ours, or an OCCT class, without the header that declares it, also a class used whole with only its forward declaration; a forward declaration in the wrong namespace; an `#include` that leads nowhere. | both |
| G | A test's call of a function its program does not build: `test-links.py`'s rule on either side of a merge. `test-links.py` warns of the same on a branch; this one stops it. | both |
| H | Two tests of one CMake name; two files of `geometry/tests/port` with one patch number. | both |
| I | `Eq` or `Hash` derived on a type that holds an `f32` or `f64`, also inside another type of ours. | both |
| J | A `match` without a wildcard that lacks a variant of its enum. | both |
| K | One key twice in a `.toml` table, or in a `.tsv` whose first columns are a key. | both |
| L | A number's own method (`sqrt`, `checked_add`) on a number whose type nothing names yet: `let x = 2.0; x.sqrt()`. | both |
| M | A field read at the place it had before it moved into another struct: `output.measured`, now `output.extras.measured`. | both |
| N | A tuple whose number of values changed, taken apart or made in its old form: `\|(on, threaded)\|` over a `Vec` of three values, a `for`, a `let` or a `push`; a field's, or what a function gives. | both |
| O | A `#[path]` line without the `mod` it belongs to, or whose file is not there. | both |
| P | `set_tests_properties` for a test that nothing makes: the configure stops. Loops over a `file(GLOB)` are worked out as CMake does it, whose `REGEX REPLACE "^test_"` takes a repeated `test_` off twice. | both |
| Q | A number and its unit with a plain space in a test's expected text, where the program joins them with U+00A0; `set nbsp ' '` with an ordinary space. | both |
| R | A helper `cmd()` of a namespace without a name, called outside that, where the file sees a namespace `cmd` beside it through its includes: the call is ambiguous. Also a function in the same namespace as a namespace of its name. Told in a file the change leaves alone too, when the change brings the namespace. | both |
| S | `detail::f()` where `f` stands in a namespace around `detail` and not in it; also in a file the change leaves alone, when the change moves `f` out. | both |
| T | A macro given more arguments than it takes, as a comma in braces, `< >` or `[ ]` parts them: `CHECK(list == QJsonArray{a, b})`. The file's own `#define` decides how many it takes, else those of its headers. | both |
| U | A raw string literal over 16 380 bytes, which MSVC refuses (C2026; a `u` or `L` one counts two bytes a character). From 16 000 on a `warning`, which stops no branch. | both |
| V | A call of a free function of the same file with a number of arguments that no function of its name takes, there or in the headers: two branches brought the two, so the older side need not have the function (E needs it). | both |
| W | A source of `test_app` (`app/CMakeLists.txt`, `app/tests/unit/*.cmake`) that reaches `rust/cxx.h` or a generated `.rs.h` through its includes: that program is built without the bridge. Told at the source's own include, with the way. | both |
| X | A class of ours that a file of `app/` names while nothing it includes has the name (F tells of one that is only declared ahead). | both |
| Y | `doc.query()`, `doc.command()` or `doc.preview()` on a `Document` where the trait `DocumentApi` is not in scope. The value's type has to be written, or be what a function of the same file gives. | both |

M and N look back further than the others. A branch cut before dev moved a
field compiles alone and stops the bundle, so on a branch they read what the
target has changed since the branch was cut as well, and on a tree that
merged branches (with `--merged`, or a bundle's worktree) what changed since
the oldest of them was cut. The mend on a branch is to merge its target. Q
reads the target's texts for the same reason.

**What is not told.** What a reader of text cannot follow is no finding:
macros' output, names behind a glob of another workspace's crate, a method
whose name the standard library or two of our types share with other
parameters, types of values (a wrong type is the compiler's to find), C++
templates' members, overloads that differ only in types. M tells a value's
struct by its written type or by the other fields the same function reads of
it, and says nothing when another struct has them all; N says nothing of a
name that holds two kinds of tuple, or a map; P nothing of a name that a call
or list of another command has; Q nothing of a text without words around the
number (`"6.35 mm"`) or of the log's own lines, which keep plain spaces. R
says nothing when the function that calls, or its class, has a value or
member of the name; S nothing of a namespace's other name (`namespace a = b`),
of one with a `using` that may bring the function, or of what the Rust bridge
may have; T nothing of a macro that takes any number, or of a call with a
preprocessor line in it; V nothing of a name that a value, class or macro has
too, of `tr()` and other names of Qt's in a class, or of a call from which
the change only took a line. W follows no include under an `#if`, and no
source a CMake variable names; X says nothing outside `app/`, of a class
nested in another, or of one of `core/` where a generated `.rs.h` may bring
it; Y nothing of a document that another file's helper makes. A finding the
older side has too is not told either: it is no branch's slip. So a clean
run is no proof that the tree compiles.

**The type of a value (A).** When two types have a method of one name, one
shown and one not, the check has to know which of them a value is. It reads
only what is written: a parameter's or a `let`'s type, `self`, a field's
type, a struct's literal, and what a function of ours gives, through `?`,
`unwrap()`, references, `Arc`, `Rc` and `Box`. It stays silent on the rest:
a name that a loop, a closure or a pattern may have bound, generic and
`async` functions, other crates' functions, methods that a trait may give,
and types with a `Deref` of their own.

**A value that is a function (C).** `if let Some(step) = p.step { step(v)?; }`
beside a function `step()` is right when the field holds a function
(mitcad#6863). The check follows the pattern and the value to the type that
is written: a field's, a parameter's, a `let`'s, a constant's, or what a
function of ours gives, through `Option`, `Result`, lists, tuples,
references and aliases. It is silent when that is a `fn` pointer, a `Fn`,
`FnMut` or `FnOnce` (also in a `Box`, `Rc` or `Arc`), or a type parameter
bounded by one. Where the text does not say whose field it is, one struct
of the crate, or of those it needs, whose field of that name holds a
function is enough to be silent. A value whose type cannot be read at all is
told as before.

**Limits.** A check that fails, or needs over 20 s of processor time on a
branch or 60 s on a merged tree (read once a bundle, some 30 branches; by
the clock six times that, for a busy machine), is left out with a line
`<program>: <letter> skipped: <why>`, which `run-all.sh` prints under the
program's `ok`. It never stops a branch.

### The numbers

Measured on ten of the last bundles (1222, 1229, 1230, 1234, 1247, 1257,
1262, 1268, 1269, 1270): the merged tree of each after its last merge, and
223 of their branches against their merge base with dev, at most 25 a
bundle. A finding is true when the bundle's check or a later commit mended
it, false when the tree compiled with it. "Found" is the branches + merged
trees with a true finding, "false" those with a false one: as first
measured, and with the checks as they are, of which the changed ones ran
again on the same trees. Seconds are of processor time, git's too, the
middle tree and the slowest: of twenty for the branches, of the ten for the
merged trees. They are of the last pass, with the kept index: the merged
trees and every third branch, 80. It found what the passes before it had,
and L's case in 1269. The machine had up to six times the work it has
threads for, so an idle one needs less.

| | Found | False at first | False now | Seconds, a branch | Seconds, a merged tree | Switched on |
|---|---|---|---|---|---|---|
| A | 5 + 4 | 0 | 0 | 1.2 / 7.9 | 15 / 42 | both |
| B | 5 + 4 | 0 | 0 | 0 / 1.0 | 6.2 / 10 | both |
| C | 5 + 3 | 0 | 0 | 0.1 / 0.8 | 4.7 / 9.2 | both |
| D | 2 + 4 | 0 | 0 | 1.1 / 3.0 | 3.9 / 4.7 | both |
| E | 5 + 4 | 1 + 2 | 0 | 0.5 / 8.3 | 17 / 39 | both |
| F | 3 + 5 | 0 | 0 | 0.8 / 4.7 | 14 / 31 | both |
| G | 2 + 0 | 0 | 0 | 0.3 / 1.2 | 1.4 / 2.5 | both |
| H | 0 + 0 | 3 + 3 | 0 | 0.6 / 0.7 | 0.6 / 0.8 | both |
| I | 0 + 1 | 0 | 0 | 0 / 1.3 | 1.4 / 1.8 | both |
| J | 0 + 0 | 0 | 0 | 0 / 0.2 | 1.7 / 3.4 | both |
| K | 0 + 1 | 0 | 0 | 0 / 0.1 | 1.0 / 1.2 | both |
| L | 0 + 1 | 0 | 0 | 0 / 0 | 0.1 / 0.4 | both |

What was false on the way, each now a near miss in the tests: a
`std::function` member called like a function whose parameters changed, and
a name a `match` arm binds before `..` (E); a test's name that an `if` inside
a `foreach` sets, and port tests of one number where CMake makes one test of
them (H); a value made from the one it hides, `let own = more(own);` (C,
which first told every second `let` of another branch: ten on six merged
trees). On the whole dev tree, where a finding
would be false, the Rust checks B, C, D, E, F, I, J and L, the C++ checks C and
D, and H have none. A has one and the C++ check F one, both true: a test of
`core/model-tests/api` that names a crate dev lacks, and a header missing in
`app/MainWindowNative.cpp`, which no build compiles now. That run took out the
comma of a closure's return type and a private method of a crate the caller
does not know (E, A), a member name that two classes have for two types, and a
local value `Array<double> name(1, 5)` read as `name(2)` (F).

Four more false findings came from the merged trees of 1272 to 1274, and
are near misses in the tests too: modules of one name under different
`cfg`s, and `repr(C)` (D, F); an Objective-C `@property(...)`, and a
library's public `include/` folder named from a new folder (F). The whole
tree gave one more, a macro that `#[macro_export]` puts at its crate's root
(A). C had one there later, a function pointer in a vendored file that is
bound to be called (mitcad#6863); it tells nothing on the whole tree now, and
the ctest `repo.light-checks-rust-slips-tree` keeps it so.

The cases the checks are for, each found on its bundle's own tree before
the mend: A 1229, 1230, 1268 (a type shown past the crate, two types seen less
far than their field), 1269 (four of its types); B 1080, 1229, 1230, 1270; C
1221, 1229, 1269, 1270; D 1230, 1234, 1247, 1269; E 1222, 1229, 1247, 1268, 1269; F
1217, 1221, 1229, 1268, 1269, 1270; G 1064, 1065, 1167, 1178; H 1080, 1247; I 1268; J the
match of 1217's new variant, on the tree that joined its two branches; K
1257, 1262. The merged trees of 1272 to 1274 stopped on seven more kinds,
found there now: A, C (a list hidden), D (a class in two headers), E
(`&f(x)?` of an `Arc`) and F on 1272, F and L on 1274, and C on 1273.

What A finds in 1268 and 1269, all of it mended there by hand: in 1268
`TriangleMesh` shown past its crate, `TraceDepth` and `TurnComputed` seen
less far than their field, and `FrameInside`, a field's type of
`SourceMount`, which other crates get only from `Document::design_shapes()`,
through an alias. In 1269 `FeatureIndex` (twice), `InPlaceLinks`,
`HeldResults` and `PieceState` as fields' types, `ListEntry`, whose
function's own line alone had changed, `CopiedParameters::expression()`,
which a design parameter has too, and three paths from an imported module:
`filaments::Entry`, `filaments::Entry::of_preset` and
`material::SlicerKeys::new`. The last six and `FrameInside` came with
mitcad#6856. No place of the two is known that A does not tell. (An import
of `Document` missing in 1269 is F's.)

With those three kinds (mitcad#6856) A ran again on the merged trees of the
ten bundles and of 1272 to 1280, on 90 branches of the ten, and on every
Rust file of dev. New were, besides the above, `distance_at()`, a method
called outside the module that `pub(super)` shows it to (1272 and 1276), and
1268's three types once more in 1278: each mended in its bundle. None was
false. One was on the way and is a near miss in the tests: `rubber::problems`
in a test module with a function `rubber()` of its own, which hides no
module. On the whole dev tree A has no finding now; ten lines of a vendored
crate's tests, whose crates its manifest here leaves out, are not told. The
same run gave one false finding of C, in a vendored file (a function
pointer that is bound to be called, mitcad#6863), and a true one of B.

One run of the three programs on a branch takes 7 s of processor time in
the middle of those 80 and 27 s at the 95th of a hundred; the slowest took
44 s (17 s and 55 s in the middle and at most when git searched for each
pattern). With mitcad#6856, on 90 branches, 8.3 s and 29.6 s beside a busy
build, where the program before it took 8.6 s and 31.5 s in the same minutes;
A alone 2.2 s and 8.9 s against 2.1 s and 10.4 s, and at most 41 s on a
merged tree (1268). The largest process has 170 MB in the middle, 780 MB at most. A
merged tree takes 74 s in the middle, 156 s at most (1268), and 1.2 GB.

**The checks of mitcad#6881** were tried on ten later bundles (1277 to
1286): each merged tree before its mends, and 193 runs over their branches, each
against dev as it was then. "Found" and "false" count branches + merged trees;
the seconds are of processor time, the middle run and the slowest, D and L of
the first pass, the others of the last. G of the ticket is the part of A that
looks at methods; its seconds hold the load of the word index, 1 to 2 s, which
the program needs once.

| | Found | False at first | False now | Seconds, a branch | Seconds, a merged tree |
|---|---|---|---|---|---|
| A, methods not shown | 0 + 0 | 0 | 0 | 1.9 / 5.6 | 7.2 / 8.1 |
| D | 1 + 1 | 0 | 0 | 1.9 / 4.7 | 6.9 / 9.6 |
| L | 0 + 0 | 0 | 0 | 0 / 0.1 | 0.2 / 0.2 |
| M | 1 + 1 | 4 + 0 | 0 | 0.7 / 4.3 | 2.1 / 3.6 |
| N | 0 + 1 | 0 | 0 | 0 / 0.3 | 0 / 0.2 |
| O | 0 + 0 | 0 | 0 | 0 / 1.1 | 0.2 / 0.7 |
| P | 1 + 1 | 0 | 0 | 0.7 / 1.8 | 0.9 / 1.2 |
| Q | 8 + 1 | 0 | 0 | 0 / 1.1 | 0.7 / 1.0 |

Their cases, each found on its bundle's own tree: the methods of A 1276; D
1277; L 1269, 1274; M 1277; N 1280; O 1276 and 1269; P 1278; Q 1280, 1270,
1274 (the last by its `set nbsp`). Not told: 1267, whose test failed on a
`\u00a0` that the scan of the choice labels did not read, no expected text.
False at first and near misses in the tests now: a struct of the branch's own
that its target lacks, and lines a branch only moved to another file (M). The
methods of A took up to 21 s on a branch that moves a crate's files; it now
looks up only the names that can be hidden at all, with the same findings.

**The checks of mitcad#7158**, R to V, were tried on ten bundles (1286, 1288,
1291 to 1294, 1296, 1299, 1301, 1302): each merged tree after its last merge,
and all 337 runs over their branches, each against dev as it was then.
"Found" and "false" count branches + merged trees. The seconds are of
processor time, the middle run and the slowest, after C to G in the same
process, whose reading they share.

| | Found | False | Seconds, a branch | Seconds, a merged tree |
|---|---|---|---|---|
| R | 2 + 2 | 0 | 0.04 / 0.22 | 0.27 / 0.44 |
| S | 1 + 1 | 0 | 0 / 0.17 | 0.11 / 0.28 |
| T | 1 + 1 | 0 | 0 / 0.02 | 0.02 / 0.05 |
| U | 0 + 0 | 0 | 0 / 0.01 | 0.01 / 0.01 |
| V | 0 + 1 | 0 | 0.01 / 0.11 | 0.10 / 0.24 |
| all five | | | 0.05 / 0.42 | 0.52 / 1.00 |

Their cases, each found on its bundle's own tree: R 1294 and 1302, S 1288, T
1294, V 1286. U's was found by reading, before a Windows build (mitcad#7067).
On the whole tree they tell nothing, which the ctest
`repo.light-checks-cpp-slips-tree` keeps so. Four false kinds were found there
on the way: a character literal read as no argument (`f('x')`, a fault of E
too), a namespace after an Objective-C `@end` that was not seen, `tr()` in a
class of Qt's, and `qHash()`, which F took for ours.

R, S, T and V are taken out again when two weeks of branches and bundles have
shown nothing true from them.

**W, X and Y** were tried on ten branches of bundle 1329, each against dev as
it was then, on its merged tree and on the whole of dev, where the two
`…-slips-tree` ctests keep them silent: no false finding. Their cases, each
found on its branch before the mend: W 1321, X 1324, Y 1268 and 1324. On the
merged tree (47 merges), W and X take 0.2 s of processor time each and
Y 2.6 s, after the checks before them in the same process, which took 60 s
and 155 s; on a branch of 116 files each takes 0.2 s at most. The tree's test
of Y also asks what it tells when the trait is known nowhere (1 364 files):
its first form was silent for a wrong reason, a `query()` of another crate's
`Document`. They too are taken out when two weeks show nothing true.

Y made the tree's test read up to a quarter of the Rust files more, which took half
as much processor time again (mitcad#7503). A check that reads so many files looks for
what follows a name (`.query(`) and then reads the name before it
(`treelib.word_before`): an expression that begins with `\w+` is tried at every
word of every file. What is the same for the whole tree, such as who has a
method of a name or which files a crate's root names, is asked once.

### Why the earlier programs did not find the cases

- `test-links.py` (G) came with bundle 1167, after bundles 1064 and 1065,
  and reads a worktree: a helper that one branch moves and another branch's
  test calls is in neither worktree. It is now read on a merged tree too,
  through `cpp-slips.py`.
- `rustscan.py` (A, B, E) reads the command enums and their structs, the
  keys a CLI script may use, not modules, imports, literals or calls.
  `rustmap.py` reads those.
- `crate-reads.py` (A) reads the paths of files a test opens
  (`CARGO_MANIFEST_DIR`), not the paths of names.
- `cpp-compiler-check.py` (F) finds each of these, but only with a compiler
  and a configured build, and is skipped without them, as in a worker's
  run. `cppmap.py` follows the includes itself.
- The maintainers' program that compares two merged branches (C, D) reads
  Rust only: structs' fields and imports of functions that are gone, not
  methods, variables, variants, parameter counts or C++; and it was run
  before a publish, not after a bundle's merge.
- The maintainers' check of a moved crate (A) needs the tree before the move
  and knows one crate. Check A needs only the two sides and reads every one.

### Files

| File | What it is |
|---|---|
| `slipslib.py` | The two sides, what a change can have broken, a finding, the limits, the branches of a merged tree's finding. |
| `treelib.py` | A tree's files, from the worktree or a commit, read when asked. |
| `treeindex.py` | Which files of a tree have a word, a member, a class or a function other files can call: read once a text, kept for the next run. |
| `kept.py` | What a check found in a file, kept for the next run by git's name of the text (used by checks beside the slip checks too). |
| `rustmap.py`, `cppmap.py` | The readers of Rust and C++. |
| `rustshapes.py` | M, N and O of `rust-slips.py`: the declarations of two trees, and the places that read them in the old way. |
| `occt-headers.tsv` | OCCT's headers the sources reach, what each includes and which classes its functions give that it only declares. `python3 -I tools/light-checks/occt-table.py <include folder>` writes it from a build's installed headers. A class whose header has no row is not checked, so an old table makes no false finding; run it again when OCCT's version changes. |

Letters are switched on or off per side in `ENABLED` at the end of each
program; `--checks ABC` runs the ones named, switched on or not, `--times`
prints their seconds.
