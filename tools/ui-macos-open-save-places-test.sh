#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/projects app/MainWindow.cpp app/framework/TestDriver.cpp
# check-all sources: core/vcs tools/cli tools/ui-scripts/open-save-places.mitcad-ui
# One Open and one Save As with their places (mitcad#2628) on macOS, in the
# Qt frontend, as tools/ui-open-save-places-test.sh on Linux, by the shared
# steps tools/ui-scripts/open-save-places.mitcad-ui: a Local project with
# two recorded designs and a loose design; Open... from This computer
# through the file dialog, Save As... into the project, Open... from
# Projects and with Read-only.
# Usage: tools/ui-macos-open-save-places-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-open-save-places}"
ui_fixture_documents
cli=$2
UI_TIMEOUT=240
# Outside any git checkout (mitcad#1574).
# macOS sets TMPDIR with a trailing slash: without it stripped the folder
# has a // that MitCad logs as one /, and the logged paths never match.
tmp=${TMPDIR:-/tmp}
work=$(mktemp -d "${tmp%/}/mitcad-ui-open-save-places.XXXXXX")
trap 'rm -rf -- "${work:?}"; ui_cleanup' EXIT
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Mac Tester\n\temail = mac@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
author="Mac Tester <mac@example.invalid>"
export MITCAD_PROJECTS_DIR=$work/projects
shop=$MITCAD_PROJECTS_DIR/Shop
loose=$work/loose
mkdir -p "$MITCAD_PROJECTS_DIR" "$loose"

run_cli() {
  "$cli" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log"; echo "FAIL: mitcad-cli $*" >&2; exit 1; }
}
run_cli project init "$shop" --author "$author"
printf '%s\n' '[{"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],' \
  '  "length": 10, "width": 20, "height": 5, "operation": "new_body"}}]' > "$work/block.json"
for name in plate bracket; do
  run_cli run "$work/block.json" --save "$shop/$name.mitcad"
  run_cli version save "$shop/$name.mitcad" -m "The $name" --author "$author"
done
run_cli run "$work/block.json" --save "$loose/gear.mitcad"

MITCAD_TEST_WORK=$work MITCAD_TEST_SHOP=$shop MITCAD_TEST_LOOSE=$loose MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/open-save-places.mitcad-ui \
  ui_run_app open-save-places --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log 'TestDriver: done' 'the shared steps ran to their end'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'

if [ -f "$shop/gear.mitcad" ] && [ -f "$loose/gear.mitcad" ]; then
  ui_pass 'Save As put the design in the project; the file it came from stays'
else
  ui_fail 'Save As did not put the design in the project'
fi
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Open and Save As places'
