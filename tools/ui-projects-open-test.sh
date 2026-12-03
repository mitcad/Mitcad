#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/projects app/files/MainWindowProjects.cpp app/MainWindowStart.cpp app/WindowManager.cpp
# check-all sources: tools/cli tools/ui-scripts/projects-open.mitcad-ui tools/ui-scripts/panel-message-top.json
# The Projects panel lists the open projects only (mitcad#2469) through the
# real UI, by the shared driver script tools/ui-scripts/projects-open.mitcad-ui
# (the Windows counterpart is tools/ui-windows-projects-open-test.ps1, the
# macOS one tools/ui-macos-projects-open-test.sh): two projects open in two
# tabs both listed in the order opened, a loose design adds nothing, the
# projects folder's project is not listed, the last design of a project
# closed and it leaves, and with none open the panel says so.
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh).
# Usage: tools/ui-projects-open-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"

# Outside the checkout: a folder inside a git repository is reported as a
# project "inside" it (mitcad#1574).
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-projects-open.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
author='Ada Tester <ada@example.invalid>'
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR"

echo "--- Two projects, one in the projects folder, a loose design"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
for folder in "$work/Alpha" "$work/Beta" "$MITCAD_PROJECTS_DIR/Shelf"; do
  "$cli" project create "$folder" --author "$author" --design base.mitcad >> "$work/setup.log" 2>&1 || {
    cat "$work/setup.log" >&2
    ui_fail "the project $folder was not made"
  }
done
"$cli" run "$here/ui-scripts/panel-message-top.json" --save "$work/loose.mitcad" >> "$work/setup.log" 2>&1 || {
  cat "$work/setup.log" >&2
  ui_fail "the loose design was not made"
}
echo "ok   Alpha, Beta, Shelf and loose.mitcad are made"

export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/projects-open.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/Alpha/base.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"
echo "ok   the panel lists the open projects only"

ui_finish "UI projects open test"
