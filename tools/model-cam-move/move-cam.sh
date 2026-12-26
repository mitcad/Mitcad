#!/bin/bash
# SPDX-License-Identifier: MIT
# Moves CAM's commands out of core/model into core/model-cam (mitcad#6409, README.md beside this file).
#   move-cam.sh WORKTREE [--check]
# WORKTREE: a clean worktree of the newest dev, without the move. --check only says whether the lists
# still fit it. Compiles nothing.
set -euo pipefail
export PYTHONDONTWRITEBYTECODE=1
here=$(dirname "$(readlink -f "$0")")
tree=${1:?worktree}
if [ "${2:-}" = --check ]; then
  exec python3 -I "$here/move.py" "$tree" "$here/files.txt" --check
fi
if [ -n "$(git -C "$tree" status --porcelain -- core)" ]; then
  echo "the worktree has changes under core/: commit them first" >&2
  exit 2
fi
python3 -I "$here/move.py" "$tree" "$here/files.txt"
git -C "$tree" add -u && git -C "$tree" add core
git -C "$tree" diff --cached -M --shortstat
