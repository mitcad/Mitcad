#!/bin/bash
# SPDX-License-Identifier: MIT
# The commands nothing in the model calls into core/model-commands (mitcad#6410, README.md).
#   move-commands.sh WORKTREE [--check]
# WORKTREE: a clean worktree of the newest dev without the crate. --check only says whether the list
# (commands.piece) still fits it. Compiles nothing. When dev moved, run it again there instead of merging
# moved files by hand.
set -euo pipefail
here=$(dirname "$(readlink -f "$0")")
tree=${1:?worktree}
export PYTHONDONTWRITEBYTECODE=1
if [ "${2:-}" = --check ]; then
  exec python3 -I "$here/move.py" "$tree" "$here/commands.piece" --check
fi
if [ -n "$(git -C "$tree" status --porcelain --untracked-files=no)" ]; then
  echo "the worktree has changes: commit them first" >&2
  exit 2
fi
if [ -e "$tree/core/model-commands/src" ]; then
  echo "core/model-commands is there already" >&2
  exit 2
fi
python3 -I "$here/move.py" "$tree" "$here/commands.piece"
git -C "$tree" add -u
git -C "$tree" add core
git -C "$tree" diff --cached -M --shortstat
