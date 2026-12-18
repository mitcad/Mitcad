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
repeats it. It exits 1 when a check failed.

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
  run (a file it needs is missing, git fails).

## The checks

| Check | What it finds | What it reads |
|---|---|---|
| `conflict-markers.py` | Lines starting with `<<<<<<< `, `>>>>>>> ` or `\|\|\|\|\|\|\| ` that a merge left. `--ref REF` checks a commit's whole tree as git has it (a bundle merge's result before its push, under a second). | The changed files; with `--ref` or `--all`, `git grep`. |
| `cli-script-keys.py` | A key a command of a CLI test script does not take: a step `{"cmd": …}` against its command's serde variant, a `{"preview": {…}}` against the preview's own enum (`PreviewCommand`, which takes no `uid`). A command whose variant takes any key (no `deny_unknown_fields`, a flattened field, a struct it cannot find) is not checked, nor are expected refusals (`{"expect": {"command": …}}`). | The changed `.json` scripts under `tools/` (the CLI tests', the UI tests' setups, the libraries'), every one when a Rust source of the enums changed; the command enums (`#[serde(tag = "cmd")]`, plain or through `named_enum!`) of `core/model-api/src`, `core/model/src` and `core/model-base/src` (`rustscan.py`). |
| `cpp-compiler-check.py` | Errors and warnings of the changed C and C++ files compiled `-fsyntax-only` with another compiler: the build root's GCC (`--build-root DIR`, through `tools/dev-env/build-root.sh run`) or any (`--compiler CMD`). | A configured build's `compile_commands.json` (`--compile-commands`, made in `--from-tree`): sources and include folders of that tree are read from the worktree, generated headers and the build's dependencies stay the build's. A changed header brings the source of its stem; a new file borrows its folder's command. |
| `reference-lint.py` | In the API reference (`core/model-api/src/reference/*.md`), as `model_reference` reads it (`reflint.py`, a port of `core/mcp/src/reference.rs`): a section name the MCP tools name that no heading carries (`sections`); a link into the reference to a missing file or heading, or into the old `commands*.md` stubs (`links`, slugs by `tools/reference-move/reflib.py`); a level-3 section or a feature type's section over core/mcp's `LIMIT`, or a contents outline over its cut (`sizes`); a command an external client may run without a complete entry: table rows, or a section that shows it as `"cmd": "<name>"` or names it in backticks, not cut (`commands`). `--parts` runs some. | The topic files in `tools/reference-move/topics.tsv`'s order; `core/mcp/src/catalog.rs`, `schemas.rs`, `schemas/*.rs`, `reference.rs` (`LIMIT`), the guides' index; `core/model-api/src/classes.rs`; the feature types; for links every text file once a topic file changed (a heading renamed), else the changed ones. |
| `query-purposes.py` | An external query without its purpose in `core/mcp/src/query_purposes.rs`, a purpose of a name that is no external query, a purpose listed twice. | `QUERIES` and `QUERY_MODEL_FORMS` of `classes.rs`; `QUERY_PURPOSES`. |
| `ui-window-sizes.py` | A `window-resize` or `native-resize` the UI test driver refuses. | The changed `*.mitcad-ui` scripts, whole; the limits from `app/framework/TestDriverDocumentWindows.cpp`. |
| `ribbon-labels.py` | A command of the default layout whose toolbar label the label test (`app/tests/ribbon_label_fit.cpp`) cannot find. | `app/resources/layout/default.json`; the commands' names and short labels as `tools/command-labels/command-labels.py` scans them; `kCommandTexts`; `kShortLabels` and `kOwnContextLabels` (`shortLabelIds()`). |
| `design-rows.py` | A line `departure fails:` the branch added to a row of `tools/cli/f3d-designs/`: a row that fails on purpose. | The lines the branch added. |
| `reference-tickets.py` | A heading or text of the API reference that names a ticket (`(mitcad#714)`, `GitHub #557`, a bare `#12` in prose; in code only a ticket with its repository; a link's target left out), as core/mcp's test `no_heading_or_text_of_the_reference_names_a_ticket` finds it (a port of it and of `api_reference/clean.rs`'s ticket rules; mitcad#5460: that test's log does not name the branch, and two bundle checks counted four branches' lines as a failure of dev). | The topic files `core/model-api/src/reference/*.md` (not its README); the lines the branch added. |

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
