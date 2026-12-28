#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowProjects.cpp app/MainWindowStart.cpp app/WindowManager.cpp
# check-all sources: app/cloud/MainWindowCloud.cpp app/cloud/MainWindowCloudLinks.cpp tools/cli
# check-all sources: tools/ui-scripts/project-keeps-design.mitcad-ui tools/ui-scripts/panel-message-top.json
# Making a project keeps the open design (mitcad#2461) on macOS, in the Qt
# frontend, the Linux and Windows tests' shared driver script
# tools/ui-scripts/project-keeps-design.mitcad-ui: a loose design open (as one
# dragged from Finder), New Project makes a project that opens in a new tab,
# and the design stays open.
# Usage: tools/ui-macos-project-keeps-design-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-project-keeps-design}"
UI_TIMEOUT=180
# Outside any git checkout (mitcad#1574).
# macOS sets TMPDIR with a trailing slash: without it stripped the folder
# has a // that MitCad logs as one /, and the logged paths never match.
tmp=${TMPDIR:-/tmp}
work=$(mktemp -d "${tmp%/}/mitcad-ui-project-keeps-design.XXXXXX")
trap 'rm -rf -- "${work:?}"; ui_cleanup' EXIT
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Mac Tester\n\temail = mac@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR"
"$2" run "$here/ui-scripts/panel-message-top.json" --save "$work/part.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}

MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/project-keeps-design.mitcad-ui \
  ui_run_app project-keeps-design --ui=qt --no-recovery --no-mcp --open "$work/part.mitcad"
ui_expect_log 'TestDriver: done' 'the shared steps ran to their end'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
if [ -f "$work/Kept/.mitcad/project.json" ]; then
  ui_pass 'the project is made, the design kept'
else
  ui_fail 'no project in Kept'
fi
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt making a project keeps the open design'
