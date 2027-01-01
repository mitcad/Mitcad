#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/MainWindowStart.cpp app/WindowManager.cpp app/files/VersionHistory.cpp
# check-all sources: app/files/MainWindowVersions.cpp app/projects/MainWindowProjectsPanel.cpp core/vcs tools/cli
# check-all sources: tools/ui-scripts/start-page.json tools/ui-scripts/start-page-version-history.mitcad-ui
# Version History of a design that is not open (mitcad#8207) through the
# real UI, the input script tools/ui-scripts/start-page-version-history.mitcad-ui:
# from a design's card on the Start page with no design open, and from the
# Projects panel. The design is not read for it; Open opens the version
# chosen alone, Restore opens the design and records the version again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-start-page-version-history-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-start-page-version-history.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work

command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
author="Ada Tester <ada@example.invalid>"
export MITCAD_PROJECTS_DIR=$work/projects
shop=$MITCAD_PROJECTS_DIR/Shop
mkdir -p "$MITCAD_PROJECTS_DIR"
project_cli() {
  "$cli" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log" >&2; ui_fail "mitcad-cli $*"; exit 1; }
}
project_cli project init "$shop" --author "$author"
for design in plate bracket; do
  project_cli run "$here/ui-scripts/start-page.json" --save "$shop/$design.mitcad"
  project_cli version save "$shop/$design.mitcad" -m "Add $design" --author "$author"
done
printf '%s\n' '[{"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},' \
  '"corner": [50, 0], "length": 2, "width": 2, "height": 2, "operation": "new_body"}}]' > "$work/second.json"
project_cli run "$work/second.json" --open "$shop/bracket.mitcad" --save "$shop/bracket.mitcad"
project_cli version save "$shop/bracket.mitcad" -m "A second body" --author "$author"
echo "ok   the project is made"
ui_start_display

export MITCAD_START_PAGE=1
export MITCAD_TEST_INPUT=$here/ui-scripts/start-page-version-history.mitcad-ui
ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed"; }
ui_expect_log 'TestDriver: done' 'the steps'
subjects=$(git -C "$shop" log --format=%s -- bracket.mitcad)
[[ $subjects == 'Restore v1 of bracket.mitcad ('*$')\nA second body\nAdd bracket' ]] ||
  ui_fail "bracket's versions are $subjects"
[[ -z $(git -C "$shop" status --porcelain) ]] || ui_fail 'the restore left something in no version'
ui_finish 'UI Version History of a design that is not open: from the Start page and the Projects panel'
