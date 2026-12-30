#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartPage.hpp app/files/StartGroups.cpp app/framework/HeldRows.hpp
# check-all sources: app/files/BackgroundSync.cpp app/files/MainWindowVersions.cpp tools/cli
# check-all sources: tools/ui-scripts/start-page.json tools/ui-scripts/start-page-held.mitcad-ui
# A click on the Start page's list counts when a read of the projects ends
# between its press and its release (mitcad#7274), through the real UI, the
# input script tools/ui-scripts/start-page-held.mitcad-ui: a folder button, a
# part of the breadcrumb, a project the search found and a design's card,
# each held while the background sync of the git project Team ends (every
# second here) and the projects are read again. While the card is held a
# design is put into the project: the card's release opens its design, once,
# and the new list, with the new design, shows after it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-start-page-held-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-start-page-held.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work

# Team, its versions also in a bare repository beside it; the other designs
# are copies of the one that mitcad-cli makes.
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
author="Ada Tester <ada@example.invalid>"
export MITCAD_PROJECTS_DIR=$work/projects
team=$MITCAD_PROJECTS_DIR/Team
mkdir -p "$MITCAD_PROJECTS_DIR"
project_cli() {
  "$cli" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log" >&2; ui_fail "mitcad-cli $*"; exit 1; }
}
git init -q --bare "$work/team.git" || ui_fail "git init --bare"
project_cli project create "$team" --author "$author" --url "$work/team.git"
project_cli project settings "$team" --set '{"local": {"name": "Team"}}' --author "$author"
project_cli run "$here/ui-scripts/start-page.json" --save "$work/nut.mitcad"
mkdir -p "$team/parts"
for design in bolt washer parts/gear; do
  cp "$work/nut.mitcad" "$team/$design.mitcad" || ui_fail "the design $design"
done
project_cli version save "$team/bolt.mitcad" "$team/washer.mitcad" "$team/parts/gear.mitcad" -m "Add the designs" \
  --author "$author"
echo "ok   the project is made"

export MITCAD_START_PAGE=1 MITCAD_TEST_BACKGROUND_SYNC_SECONDS=1
export MITCAD_TEST_INPUT=$here/ui-scripts/start-page-held.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp
added=""
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  # The card is held: the new design, whole at once (a read never sees half
  # a file).
  if [ -z "$added" ] && grep -q '^TestDriver: process time held: ' "$UI_LOG"; then
    mv "$work/nut.mitcad" "$team/nut.mitcad" || ui_fail "the design nut"
    added=yes
  fi
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed"; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the held folder, breadcrumb, found project and card took their clicks'
opened=$(grep -c '^Start page chosen: open ' "$UI_LOG")
[ "$opened" -eq 1 ] || ui_fail "a design was chosen $opened times, not once"
echo "ok   the held card opened its design once"
ui_finish 'UI Start page: a click counts when a read of the projects ends in it'
