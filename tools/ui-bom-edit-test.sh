#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/build/BuildLists.cpp app/build/ProjectBom.cpp app/files/MainWindowProjectBom.cpp
# check-all sources: app/files/ProjectSettings.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model/src/document/bom.rs core/model/src/document/properties.rs
# check-all sources: core/model/src/document/library_parts.rs core/model-leaves/src/file/part_numbering.rs
# check-all sources: core/model-api/src/libraries.rs core/model-api/src/drawing_tables.rs
# check-all sources: core/vcs/src/projects/part_numbers.rs core/vcs/src/projects/settings.rs
# check-all sources: tools/ui-scripts/bom-edit.mitcad-ui tools/ui-scripts/bom-edit-assembly.json
# check-all sources: tools/ui-scripts/bom-edit-bracket.json
# Editing the Bill of Materials (mitcad#3538; its UI test mitcad#3601)
# through the real UI, Docked and Floating, by the shared steps
# tools/ui-scripts/bom-edit.mitcad-ui (also run by
# tools/ui-windows-bom-edit-test.ps1) on a project Bench that mitcad-cli
# makes for each run: assembly.mitcad (open; Base, Rail twice and a drawing
# with a Bill of Materials and its balloons) and parts/bracket.mitcad
# (another Base and Bracket):
#   - Part Number, Supplier and a property column typed in their cells,
#     one undo step each; the drawing's table shows the number, its
#     balloons keep their items;
#   - Project Settings' Part numbering section turned on, with a prefix and
#     a suffix;
#   - the Project scope: both designs' rows, a number another part has
#     refused, a cell of the design that is not open set in its file, and
#     Assign Missing Part Numbers giving three distinct numbers.
#
# git's configuration and HOME are the test's own; the project is outside
# the checkout (a folder inside a git repository is a project "inside" it,
# mitcad#1574). Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-bom-edit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-bom-edit.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR"
export MITCAD_TEST_INPUT=$here/ui-scripts/bom-edit.mitcad-ui

# make_project folder: the project Bench of the two designs, its first
# version recorded.
make_project() {
  local bench=$1/Bench
  mkdir -p "$bench/parts"
  { "$cli" run "$here/ui-scripts/bom-edit-assembly.json" --save "$bench/assembly.mitcad" &&
    "$cli" run "$here/ui-scripts/bom-edit-bracket.json" --save "$bench/parts/bracket.mitcad" &&
    "$cli" project create "$bench" --author "Ada Tester <ada@example.invalid>"; } > "$1/setup.log" 2>&1 || {
    cat "$1/setup.log" >&2
    ui_fail "the project was not made"
  }
}

# last_number name: the number the last "Build BOM part number" line gives
# the row.
last_number() {
  grep -E "^Build BOM part number: $1: " "$UI_LOG" | tail -n 1 | sed 's/^.*: //'
}

# run layout: the shared steps in a new copy of the project, the window
# Docked or Floating, until the app exits.
run() {
  local layout=$1 dir=$work/$1 status numbers
  mkdir -p "$dir"
  make_project "$dir"
  echo "ok   $layout: the project is made"
  export MITCAD_TEST_WORK=$dir
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome="$layout" --open "$dir/Bench/assembly.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$layout: the driver timed out"
  wait "$UI_RUNNER"
  status=$?
  UI_RUNNER=""
  if grep -Eq '^TestDriver: FAIL([[:space:]]|$)' "$UI_LOG"; then
    grep -E '^TestDriver: FAIL' "$UI_LOG"
    ui_fail "$layout: a step failed"
  fi
  [ "$status" = 0 ] || ui_fail "$layout: the app did not end cleanly (status $status)"
  grep -Eq '^TestDriver: done' "$UI_LOG" || ui_fail "$layout: the steps did not all run"
  grep -qxF 'Build BOM cell set: Base Part Number: BASE-1' "$UI_LOG" ||
    ui_fail "$layout: Base's Part Number was not set in its cell"
  grep -qxF 'Build BOM cell refused: Base Part Number: BASE-1 is taken' "$UI_LOG" ||
    ui_fail "$layout: a number another part has was not refused"
  # The three parts numbered, each with its own number.
  numbers=$(printf '%s\n' "$(last_number assembly/Rail)" "$(last_number bracket/Base)" \
    "$(last_number bracket/Bracket)" | grep -E '^BN-000[123]-A$' | sort -u | wc -l)
  [ "$numbers" = 3 ] || ui_fail "$layout: the parts were not given three distinct numbers"
  echo "ok   $layout: cells set, a taken number refused, three distinct numbers assigned"
}

ui_start_display
if ui_layout_part docked; then
  run docked
fi
run floating
ui_finish 'UI Bill of Materials editing'
