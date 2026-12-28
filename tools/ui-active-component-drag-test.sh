#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowJoints.cpp app/OcctViewer.cpp app/projects app/files/MainWindowFiles.cpp
# check-all sources: app/files/MainWindowArrivals.cpp app/framework/TestDriver.cpp
# check-all sources: app/framework/TestDriverOrbitCenter.cpp app/framework/TestDriverPointer.cpp
# check-all sources: core/model/src/document/assembly_poses.rs core/model-api/src/components.rs tools/cli
# check-all sources: tools/ui-scripts/active-component-drag.mitcad-ui
# check-all sources: tools/ui-scripts/insert-component-wait-open.json tools/ui-scripts/project-design-drop-part.json
# Designs dropped from the Projects panel into a new design's active
# Component1 drag one by one (mitcad#6692, cloud report 2450), through the
# real UI, the shared input script
# tools/ui-scripts/active-component-drag.mitcad-ui (also run by
# tools/ui-windows-active-component-drag-test.ps1): one design and then two
# at once dropped, the hint naming how many go in and only the dragged row
# left selected; a drag in the view poses the component inside Component1,
# also once Component1 was posed; with the root active it poses Component1
# whole. mitcad-cli makes the Local project Box here (three blocks and the
# open design). One layout: the drag and the drop are the same code in the
# Docked one, whose drops tools/ui-project-design-drop-test.sh runs.
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh).
# Usage: tools/ui-active-component-drag-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-active-component-drag.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }

cli() {
  "$cli" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "mitcad-cli $*"; exit 1; }
}

export MITCAD_PROJECTS_DIR=$work/projects
project=$MITCAD_PROJECTS_DIR/Box
mkdir -p "$project"
cli run "$here/ui-scripts/insert-component-wait-open.json" --save "$project/open.mitcad"
for design in bracket clip washer; do
  cli run "$here/ui-scripts/project-design-drop-part.json" --save "$project/$design.mitcad"
done
cli project create "$project" --author "Ada Tester <ada@example.invalid>"
echo "ok   the project Box is made"

# The panel shown at the start, as for a user who turned it on.
mkdir -p "$UI_CONFIG/Mitcad"
printf '[projects]\npanel=true\npanelTopBar=true\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"

export MITCAD_TEST_INPUT=$here/ui-scripts/active-component-drag.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs --chrome=floating --open "$project/open.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the driver failed'; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the dropped designs drag one by one, a drop says how many it takes"
ui_finish 'UI active component drag'
