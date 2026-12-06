#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/projects app/MainWindow.cpp app/framework/TestDriver.cpp
# check-all sources: app/framework/AppSettings.cpp core/vcs core/ffi/src/vcs.rs core/ffi/src/projects.rs tools/cli
# check-all sources: tools/ui-scripts/open-save-places.mitcad-ui
# One Open and one Save As with their places (mitcad#2628) through the real
# UI, by the shared driver script tools/ui-scripts/open-save-places.mitcad-ui
# (the Windows counterpart is tools/ui-windows-open-save-places-test.ps1,
# the macOS one tools/ui-macos-open-save-places-test.sh). A Local project of
# the projects folder with two recorded designs, and a loose design in no
# project; MitCad starts on an untitled design:
#   1. Open… from This computer: Browse… hands over to the file dialog,
#      where the loose design's path is typed.
#   2. Save As… into a project: A project, Continue, the project picker's
#      Shop and Save; the file it came from stays.
#   3. Open… from Projects: plate.mitcad chosen in the project's list.
#   4. Open… with Read-only: bracket.mitcad opens without its edit lock.
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh).
# Usage: tools/ui-open-save-places-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-open-save-places.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
author="Ada Tester <ada@example.invalid>"
# The projects folder: Open's Projects place and the picker list its projects.
export MITCAD_PROJECTS_DIR=$work/projects
shop=$MITCAD_PROJECTS_DIR/Shop
loose=$work/loose

cli() {
  "$CLI" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "mitcad-cli $*"; }
}

echo "--- A Local project with plate.mitcad and bracket.mitcad recorded, a loose design"
mkdir -p "$MITCAD_PROJECTS_DIR" "$loose"
cli project init "$shop" --author "$author"
printf '%s\n' '[{"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],' \
  '  "length": 10, "width": 20, "height": 5, "operation": "new_body"}}]' > "$work/block.json"
cli run "$work/block.json" --save "$shop/plate.mitcad"
cli version save "$shop/plate.mitcad" -m "The plate" --author "$author"
cli run "$work/block.json" --save "$shop/bracket.mitcad"
cli version save "$shop/bracket.mitcad" -m "The bracket" --author "$author"
cli run "$work/block.json" --save "$loose/gear.mitcad"
echo "ok   the designs are made"

export MITCAD_TEST_WORK=$work MITCAD_TEST_SHOP=$shop MITCAD_TEST_LOOSE=$loose MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/open-save-places.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"

[ -f "$shop/gear.mitcad" ] || ui_fail "gear.mitcad is not in the project"
[ -f "$loose/gear.mitcad" ] || ui_fail "the file the design came from is gone"
# The log is read whole before it is matched: piped straight into grep -q,
# grep stops at the first matching line (the newest commit), git dies of
# SIGPIPE writing the older ones and pipefail turns that into a failure
# whenever git writes after grep has quit (mitcad#3630).
history=$(git -C "$shop" log --format=%s) || ui_fail "the project's history cannot be read"
grep -qE '^Save .*gear\.mitcad' <<< "$history" ||
  ui_fail "no version of gear.mitcad: $history"
echo "ok   Save As put the design in the project as a version"

ui_finish "UI Open and Save As places test"
