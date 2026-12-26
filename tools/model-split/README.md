<!-- SPDX-License-Identifier: MIT -->
# Taking a layer out of `core/model`

`core/model` is the largest crate of the workspace, and its compile the
longest wait of most builds. Pieces of it that nothing in it needs from
above can be crates of their own. The move is a script, not a hand edit:
when dev moves on before the branch is merged, the script runs again on the
newest dev instead of a merge of moved files.

```bash
bash tools/model-split/move-leaves.sh <worktree> --check   # does the list still fit?
bash tools/model-split/move-leaves.sh <worktree>           # the move, on a clean worktree
```

| File | What it is |
|---|---|
| `leaves.piece` | The lowest layer (`core/model-leaves`, mitcad#6408): the files, tests and data that go, the small items taken out of files that stay, the crate's dependencies |
| `move-leaves.sh` | The move of that piece, then the path check |
| `move.py` | Moves a piece: the files with `git`'s renames, re-exports at the old paths, the new crate's root and manifest, the ctest, the moved paths in documents, comments, scripts (also joined from their parts, `"core", "model", "data"`) and the UI tests' source lists, `cargo fmt`. It refuses, with nothing written, when a listed file is gone or dev has grown a reference from the piece to what stays |
| `check_set.py` | What stands in the way of moving a list of files |
| `check_paths.py` | After a move: each path between the two crates leads to an item that is visible there |
| `graph.py` | The modules, items and references of a crate, read from the text |

They read text and compile nothing. What they cannot see (inferred types,
fields, methods, macros) the bundle's compile finds.

A piece's lines: `crate`, `way` (`lower`: the model depends on the new crate;
`upper`: the new crate depends on the model, its `impl Document` blocks become
extension traits), `describe`, `doc`, `file`, `test` (a test file declared
outside the piece), `data` (a file of `core/model/data`), `extract` (items of a
file that stays), `replace` (a path in the moved files), `free` (a match by name
only, looked at by a person), `dep`, `dev` and `reads` (what the tests open
outside `core/`).
