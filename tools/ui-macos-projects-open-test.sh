#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/projects app/files/MainWindowProjects.cpp app/MainWindowStart.cpp app/WindowManager.cpp
# check-all sources: tools/cli tools/ui-scripts/projects-open.mitcad-ui tools/ui-scripts/panel-message-top.json
# The Projects panel lists the open projects only (mitcad#2469) on macOS, in
# the Qt frontend, the Linux and Windows tests' shared driver script
# tools/ui-scripts/projects-open.mitcad-ui: two projects open in two tabs
# both listed in the order opened, a loose design adds nothing, the projects
# folder's project is not listed, the last design of a project closed and
# it leaves, and with none open the panel says so.
# Usage: tools/ui-macos-projects-open-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-projects-open}"
UI_TIMEOUT=180
# Outside any git checkout (mitcad#1574).
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-projects-open.XXXXXX")
trap 'rm -rf -- "${work:?}"; ui_cleanup' EXIT
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Mac Tester\n\temail = mac@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR"
for folder in "$work/Alpha" "$work/Beta" "$MITCAD_PROJECTS_DIR/Shelf"; do
  "$2" project create "$folder" --author 'Mac Tester <mac@example.invalid>' --design base.mitcad \
    >> "$UI_OUT/setup.log" 2>&1 || {
    cat "$UI_OUT/setup.log" >&2
    exit 1
  }
done
"$2" run "$here/ui-scripts/panel-message-top.json" --save "$work/loose.mitcad" >> "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}

MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/projects-open.mitcad-ui \
  ui_run_app projects-open --ui=qt --no-recovery --no-mcp --open "$work/Alpha/base.mitcad"
ui_expect_log 'TestDriver: done' 'the shared steps ran to their end'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Projects panel lists the open projects only'
