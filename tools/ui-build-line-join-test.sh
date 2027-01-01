#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildCommands.cpp app/build/BuildModel.cpp app/build/BuildParts.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriver.cpp core/model-build/src/line_join.rs core/model-build/src/lines.rs
# check-all sources: core/model-build/src/conditions.rs core/model-build/src/end_meets.rs core/model-api/src/build.rs
# check-all sources: tools/ui-build-joints-fixture.sh tools/ui-scripts/build-line-join.mitcad-ui
# check-all sources: tools/ui-scripts/build-joints.json tools/ui-scripts/build-end-meets-profile.json
# check-all sources: tools/ui-scripts/build-end-meets-library.json
# Profile's Include Existing Profiles (mitcad#7751) through the real UI in the
# Floating and the Docked layout, the shared input script
# tools/ui-scripts/build-line-join.mitcad-ui, with the library and the design
# of tools/ui-build-joints-fixture.sh: a rail placed first, then the uprights
# on it: Corners joins them to the rail, which the preview draws changed and
# leaves out where it is now; an upright that cannot join says why, the
# pointer over the reason highlighting the rail (mitcad#7888).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-line-join-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-build-joints-fixture.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-build-line-join.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
make_build_joints_fixture "$cli" "$here/ui-scripts" "$work" > "$work/setup.log" 2>&1 || {
  cat "$work/setup.log" >&2
  ui_fail 'the library and the design'
  exit 1
}

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/build-line-join.mitcad-ui
ui_start_display

# joins NAME [app arguments]: the script's steps in one layout.
joins() {
  local name=$1
  shift
  echo "=== Build line join, $name"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "$@" --open "$work/build-joints.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the line join driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Occurrences left out for the preview: O1/O2' "$name: the preview draws the rail changed"
  ui_expect_log 'Notice hover highlighted: panel: occurrence O1/O2 (1 drawn)' \
    "$name: the reason a profile is not joined highlights the rail"
  ui_expect_log 'along sketch lines, joined to 1 existing' "$name: Place joined the uprights to the rail"
  ui_expect_log 'TestDriver: done' "$name: previewed, closed, placed, undone and redone"
}

for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  joins "$chrome" --chrome="$chrome"
done
ui_finish 'UI profiles joined to existing ones'
