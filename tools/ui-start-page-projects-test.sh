#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartGroups.cpp app/files/StartBrowser.cpp app/MainWindowStart.cpp
# check-all sources: app/files/ProjectSettings.cpp app/projects/MainWindowProjectsPanel.cpp app/projects/ProjectPicker.cpp
# check-all sources: core/model/src/document/link_copies.rs core/vcs core/ffi/src/projects.rs tools/cli
# check-all sources: tools/ui-scripts/start-page.json tools/ui-scripts/start-page-projects.mitcad-ui
# Projects managed on the Start page (mitcad#6695, cloud report #2442)
# through the real UI, the input script
# tools/ui-scripts/start-page-projects.mitcad-ui, on two Local projects of
# the projects folder, Shop and Yard: a project's Rename… (the name shown,
# its folder unchanged), a folder's Rename… and Delete, and a design card's
# Move to Project…, which warns of the design that links it. Checked after
# it with the system's git: one version for each change, and one in each
# project for the move.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-start-page-projects-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-start-page-projects.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work

command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
author="Ada Tester <ada@example.invalid>"
export MITCAD_PROJECTS_DIR=$work/projects
shop=$MITCAD_PROJECTS_DIR/Shop
yard=$MITCAD_PROJECTS_DIR/Yard
mkdir -p "$shop/parts" "$shop/old/round" "$yard"
project_cli() {
  "$cli" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log" >&2; ui_fail "mitcad-cli $*"; exit 1; }
}
for design in "$shop/parts/gear" "$shop/old/spare" "$shop/old/round/wheel" "$yard/gate"; do
  project_cli run "$here/ui-scripts/start-page.json" --save "$design.mitcad"
done
printf '[{"cmd": "insert_component", "path": "parts/gear.mitcad"}]\n' > "$work/assembly.json"
(cd "$shop" && project_cli run "$work/assembly.json" --save "$shop/assembly.mitcad") || exit 1
project_cli project create "$shop" --author "$author"
project_cli project create "$yard" --author "$author"
shop_before=$(git -C "$shop" rev-list --count main)
yard_before=$(git -C "$yard" rev-list --count main)
echo "ok   the projects are made"
ui_start_display

export MITCAD_START_PAGE=1
export MITCAD_TEST_INPUT=$here/ui-scripts/start-page-projects.mitcad-ui
ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed"; }
ui_expect_log 'TestDriver: done' 'the steps'

# The folder's renames and delete, and the move out of Shop: a version each.
[[ $(git -C "$shop" log -4 --format=%s main) == $'Delete parts/gear.mitcad\nDelete stock\nMove spares to stock\nMove old to spares' &&
   $(git -C "$shop" rev-list --count main) -eq $((shop_before + 4)) ]] ||
  ui_fail "Shop's versions are $(git -C "$shop" log --format=%s main)"
[[ $(git -C "$yard" log -1 --format=%s main) == 'Add gear.mitcad: moved from another project' &&
   $(git -C "$yard" rev-list --count main) -eq $((yard_before + 1)) ]] ||
  ui_fail "Yard's versions are $(git -C "$yard" log --format=%s main)"
echo "ok   one version for each change, one in each project for the move"
[[ ! -e $shop/parts/gear.mitcad && -f $yard/gear.mitcad ]] || ui_fail 'the gear is not only in Yard'
[[ ! -e $shop/old && ! -e $shop/spares && ! -e $shop/stock ]] || ui_fail 'the deleted folder is still there'
[[ -z $(git -C "$yard" status --porcelain) ]] || ui_fail 'a file of the move is in no version of Yard'
echo "ok   the gear is only in Yard, the folder is gone"
"$cli" project settings "$shop" --json > "$work/settings.json" 2>> "$work/cli.log" ||
  ui_fail 'the settings of Shop cannot be read'
grep -qF '"Drill press"' "$work/settings.json" || ui_fail 'the display name is not in the settings of Shop'
echo "ok   the display name is Project Settings' own, the folder is still Shop"
ui_finish 'UI Start page: a project renamed, a folder renamed and deleted, a design moved to another project'
