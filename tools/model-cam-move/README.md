# The move of CAM's commands into core/model-cam

mitcad#6409: the document's CAM commands left `core/model` for a crate of
their own above it ([core/model-cam](../../core/model-cam/README.md)). The
move is this script's output, never a hand edit, so that it can be made
again on a newer dev instead of being merged by hand:

```bash
bash tools/model-cam-move/move-cam.sh <worktree> --check   # do the lists still fit it?
bash tools/model-cam-move/move-cam.sh <worktree>           # on a clean worktree without the move
```

Making it again when dev has moved on: a fresh branch of dev, the branch's
commits before the move picked onto it, the script run and committed, the
commits after the move picked onto it.

- `files.txt` says what moves and what stays. A new file in
  `core/model/src/document/cam/` moves by itself; one in
  `core/model/src/cam/` stops the script until it is in one of the lists.
- `move.py` moves the files, turns their `impl Document` blocks into
  extension traits, opens what they read of the model
  (`#[doc(hidden)] pub`, or `mitcad_model::internal::model_cam`), writes the
  crate's `lib.rs` and manifest, and follows the moved paths through the
  other crates, the documents and the tests' `check-all sources` lines.
  It refuses, with the item and its users, when the model has grown a use
  of something that moves.
- `graph.py` and `check_set.py` read the model's text for it. Nothing is
  compiled: what the text does not show, the compile finds.

A branch from before the move that edits a CAM command: git follows the
renamed files. A method it adds to an `impl Document` block also needs its
signature in the trait above the block, and `self.state` is `self.state()`
there.
