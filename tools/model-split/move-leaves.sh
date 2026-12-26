#!/bin/bash
# SPDX-License-Identifier: MIT
# The model's lowest layer into core/model-leaves (mitcad#6408, README.md).
#   move-leaves.sh WORKTREE [--check]
# WORKTREE: a clean worktree of the newest dev without the crate. --check only
# says whether the list (leaves.piece) still fits it. Compiles nothing. When
# dev moved, run it again there instead of merging moved files by hand.
set -euo pipefail
here=$(dirname "$(readlink -f "$0")")
tree=${1:?worktree}
if [ "${2:-}" = --check ]; then
  exec python3 -I "$here/move.py" "$tree" "$here/leaves.piece" --check
fi
if [ -n "$(git -C "$tree" status --porcelain -- core)" ]; then
  echo "the worktree has changes under core/: commit them first" >&2
  exit 2
fi
if [ -e "$tree/core/model-leaves/src" ]; then
  echo "core/model-leaves is there already" >&2
  exit 2
fi
python3 -I "$here/move.py" "$tree" "$here/leaves.piece"
git -C "$tree" add -u
python3 -I "$here/check_paths.py" "$tree" model-leaves
git -C "$tree" diff --cached -M --shortstat
