#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/build/BuildLists.cpp app/build/BomSortFilter.cpp app/browser/NameMatcher.cpp
# check-all sources: app/build/ProjectBom.cpp app/files/MainWindowProjectBom.cpp app/framework/TestDriver.cpp
# check-all sources: tools/cli tools/ui-scripts/bom-sort-filter.mitcad-ui
# check-all sources: app/framework/TestDriverWidgets.cpp
# check-all sources: tools/ui-scripts/bom-edit-assembly.json tools/ui-scripts/bom-edit-bracket.json
# Sorting and quick filters of the Bill of Materials window (mitcad#4627)
# through the real UI, by the steps tools/ui-scripts/bom-sort-filter.mitcad-ui,
# on the project Bench of tools/ui-bom-edit-test.sh that mitcad-cli makes:
# assembly.mitcad (open; Base, Rail twice) and parts/bracket.mitcad (another
# Base and Bracket):
#   - a header's clicks: A-Z, Z-A and the list's own order, by Quantity and
#     by Component;
#   - a Supplier typed in a sorted list set on its own part;
#   - a column's filter with a wildcard, Copy as CSV with the rows shown,
#     Clear Filters;
#   - the Project scope sorted and filtered by its Design column, a cell of
#     the design that is not open set on its own part in its file.
#
# git's configuration and HOME are the test's own; the project is outside
# the checkout (a folder inside a git repository is a project "inside" it,
# mitcad#1574). Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-bom-sort-filter-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-bom-sort-filter.XXXXXX")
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
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/bom-sort-filter.mitcad-ui

# The project Bench of the two designs, its first version recorded.
bench=$work/Bench
mkdir -p "$bench/parts"
{ "$cli" run "$here/ui-scripts/bom-edit-assembly.json" --save "$bench/assembly.mitcad" &&
  "$cli" run "$here/ui-scripts/bom-edit-bracket.json" --save "$bench/parts/bracket.mitcad" &&
  "$cli" project create "$bench" --author "Ada Tester <ada@example.invalid>"; } > "$work/setup.log" 2>&1 || {
  cat "$work/setup.log" >&2
  echo "FAIL: the project was not made" >&2
  exit 1
}
echo "ok   the project is made"
export MITCAD_TEST_WORK=$work

ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$bench/assembly.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER"
status=$?
UI_RUNNER=""
if grep -Eq '^TestDriver: FAIL([[:space:]]|$)' "$UI_LOG"; then
  grep -E '^TestDriver: FAIL' "$UI_LOG"
  ui_fail "a step failed"
fi
[ "$status" = 0 ] || ui_fail "the app did not end cleanly (status $status)"
ui_expect_log 'Build BOM shown: 2 of 2 row(s), sort Quantity Z-A, filters none' 'a header sorts Z-A'
ui_expect_log 'Build BOM cell set: Base Supplier: Acme' 'a cell of a sorted list set on its own part'
ui_expect_log 'Build BOM order: Rail' 'a filter with a wildcard'
ui_expect_log 'Build BOM cell set: parts/bracket.mitcad/Bracket Supplier: Bolt Co' \
  'a cell of the Project scope, sorted and filtered, set in its design'
ui_expect_log 'TestDriver: done' 'every step of sorting and filtering passed'
ui_finish 'UI Bill of Materials sorting and filtering'
