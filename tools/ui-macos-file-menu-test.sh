#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/resources/layout/default.json app/files/MainWindowProjectMenu.cpp app/files/ProjectMenu.cpp
# check-all sources: app/cloud/AccountIndicator.cpp app/cloud/MainWindowCloud.cpp app/files/MainWindowFiles.cpp
# check-all sources: core/cloud tools/cli tools/ui-scripts/file-menu.mitcad-ui
# The File menu of mitcad#2628 on macOS, in the Qt frontend, as
# tools/ui-file-menu-test.sh on Linux, by the shared steps
# tools/ui-scripts/file-menu.mitcad-ui against the stand-in for MitCad Cloud
# that mitcad-cli serves: with no project, in a MitCad Cloud project and in
# a Local project.
# Usage: tools/ui-macos-file-menu-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-file-menu}"
cli=$2
UI_TIMEOUT=240
# Outside any git checkout (mitcad#1574).
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-file-menu.XXXXXX")
server=""
trap '[ -n "$server" ] && kill "$server" 2> /dev/null; rm -rf -- "${work:?}"' EXIT
mkdir -p "$work/shots" "$work/local"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Mac Tester\n\temail = mac@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR"

echo '[{"comment": "A design of the Local project."}]' > "$work/plate.json"
"$cli" project init "$work/local/Rama" --author 'Mac Tester <mac@example.invalid>' > "$work/cli.log" 2>&1 &&
  "$cli" run "$work/plate.json" --save "$work/local/Rama/plate.mitcad" >> "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo 'FAIL: the Local project Rama was not made' >&2; exit 1; }

rm -f "$work/address"
"$cli" cloud test-server --address-file "$work/address" --scenario groups > "$work/server.log" 2>&1 &
server=$!
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; echo 'FAIL: the stand-in service did not start' >&2; exit 1; }
export MITCAD_CLOUD_SERVICE
MITCAD_CLOUD_SERVICE=$(cat "$work/address")

export MITCAD_TEST_KEYCHAIN=off MITCAD_TEST_CLOUD_ENABLED=1 MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_CLOUD_SHOTS=$work/shots
MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/file-menu.mitcad-ui \
  ui_run_app file-menu --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log 'TestDriver: done' 'the shared steps ran to their end'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt File menu'
