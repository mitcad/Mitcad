<!-- SPDX-License-Identifier: MIT -->
# Taking the leaf commands out of `core/model`

`core/model` is the largest crate of the workspace, and its compile the
longest wait of most builds. The document's commands that nothing in it
calls are a crate of their own above it, `core/model-commands`
(mitcad#6410). The move is a script, not a hand edit: when dev moves on
before the branch is merged, the script runs again on the newest dev
instead of a merge of moved files.

```bash
bash tools/model-commands-move/move-commands.sh <worktree> --check   # does the list still fit?
bash tools/model-commands-move/move-commands.sh <worktree>           # the move, on a clean worktree
python3 -I tools/model-commands-move/check_move.py <tree before> <worktree>
```

| File | What it is |
|---|---|
| `commands.piece` | The files and test files that go, and the model's methods opened by name (`open`) |
| `move-commands.sh` | The move of that list |
| `move.py` | The files with `git`'s renames and the comments of their `mod` lines; `impl Document` blocks as extension traits (`…Commands` in the crate's `prelude`, `…Ops` its own); what they read of the model opened as `#[doc(hidden)] pub` and shown under `mitcad_model::internal::for_model_commands`; the paths, imports and manifests of the crates that call them; the ctest; the moved paths in documents and comments; the tests' source lists; `cargo fmt`. It refuses, with nothing written, when a listed file is gone or the model has grown a use of one |
| `check_set.py` | What stands in the way of moving a list of files |
| `check_move.py` | After a move, against the tree before it: paths that lead nowhere, shown items that are not `pub`, imports nothing reads any more, public items that show a less public type, callers without the prelude |
| `graph.py` | The modules, items and references of a crate, read from the text |

A file of another crate gets `use mitcad_model_commands::prelude::*;` where
it calls a moved method (`document.name(…)`, `Document::name(…)`), not where
it calls a plain function of the same name (`mitcad_ffi_commands::name(…)`,
mitcad#7012).

They read text and compile nothing. What they cannot see (inferred types,
macros, a method whose name several types have) the bundle's compile finds;
such a method gets an `open Type::method` line.
