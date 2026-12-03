#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowProjects.cpp app/MainWindowStart.cpp app/WindowManager.cpp
# check-all sources: app/cloud/MainWindowCloud.cpp app/cloud/MainWindowCloudLinks.cpp tools/cli
# check-all sources: tools/ui-scripts/project-keeps-design.mitcad-ui tools/ui-scripts/panel-message-top.json
# Making a project keeps the open design (mitcad#2461) through the real UI,
# by the shared driver script tools/ui-scripts/project-keeps-design.mitcad-ui
# (the Windows counterpart is tools/ui-windows-project-keeps-design-test.ps1,
# the macOS one tools/ui-macos-project-keeps-design-test.sh): a loose design
# open, New Project makes a project that opens in a new tab, and the design's
# tab stays.
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh).
# Usage: tools/ui-project-keeps-design-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"

# Outside the checkout: a folder inside a git repository is reported as a
# project "inside" it (mitcad#1574).
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-project-keeps-design.XXXXXX")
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

echo "--- A loose design"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
"$cli" run "$here/ui-scripts/panel-message-top.json" --save "$work/part.mitcad" > "$work/setup.log" 2>&1 || {
  cat "$work/setup.log" >&2
  ui_fail "the design was not made"
}
echo "ok   part.mitcad is made"

export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/project-keeps-design.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/part.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"
[ -f "$work/Kept/.mitcad/project.json" ] || ui_fail "no project in Kept"
echo "ok   the project is made, the design's tab kept"

ui_finish "UI project keeps design test"
