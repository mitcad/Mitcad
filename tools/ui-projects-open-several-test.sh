#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/projects app/WindowManager.cpp app/files/MainWindowFiles.cpp tools/cli
# check-all sources: tools/ui-scripts/projects-open-several.mitcad-ui
# Several designs selected in the Projects panel and opened together
# (mitcad#8212, GitHub mitcad/Mitcad#2193) through the real UI, the input
# script tools/ui-scripts/projects-open-several.mitcad-ui: Return, Open of the
# context menu, a design open already, Open in the current window with its
# question cancelled and answered, and one row alone.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-projects-open-several-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-projects-open-several.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_PROJECTS_DIR=$work/projects
shop=$MITCAD_PROJECTS_DIR/Shop
mkdir -p "$shop"

cli() {
  "$cli" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log" >&2; ui_fail "mitcad-cli $*"; exit 1; }
}

command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
# Each design is one 10 x 10 mm block of a height of its own, so that its
# volume tells which design is in front.
height=1
for design in base cover lid pin tray visor washer; do
  printf '%s\n' '[{"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},' \
    "\"corner\": [0, 0], \"length\": 10, \"width\": 10, \"height\": $height, \"operation\": \"new_body\"}}]" \
    > "$work/$design.json"
  cli run "$work/$design.json" --save "$shop/$design.mitcad"
  height=$((height + 1))
done
cli project create "$shop" --author "Ada Tester <ada@example.invalid>"
echo "ok   the project is made"

mkdir -p "$UI_CONFIG/Mitcad"
printf '[projects]\npanel=true\npanelTopBar=true\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_display

export MITCAD_TEST_INPUT=$here/ui-scripts/projects-open-several.mitcad-ui
ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs --chrome=floating --open "$shop/base.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed"; }
ui_expect_log 'TestDriver: done' 'the steps'
ui_finish 'UI several designs of the Projects panel opened together'
