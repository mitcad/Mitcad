#!/bin/sh
# SPDX-License-Identifier: MIT
# Every light check of tools/light-checks on a worktree (mitcad#5410):
#   tools/light-checks/run-all.sh WORKTREE [--base REF] [--only NAME,...] [--all]
#       [--compile-commands FILE [--from-tree DIR] (--compiler CMD | --build-root DIR)]
#   tools/light-checks/run-all.sh WORKTREE --merged [--head REV] [--base REF]     (a merged tree)
# See run-all.py and tools/light-checks/README.md.
exec python3 -I "$(dirname "$0")/run-all.py" "$@"
