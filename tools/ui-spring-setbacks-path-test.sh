#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp core/model/src/features/setback.rs
# check-all sources: core/model/src/features/composite_curve.rs tools/cli
# check-all sources: tools/ui-scripts/spring-setbacks-path.json tools/ui-scripts/spring-setbacks-path.mitcad-ui
# check-all sources: tools/ui-scripts/spring-setbacks-path-reopened.mitcad-ui
# Curves of several sources in Sweep's Path, and the setbacks of Coil and Helix
# Curve, through the real UI (mitcad#8169, W-646), on a design that mitcad-cli
# makes: in the Floating layout made in the panels, OK, edited again and saved
# (spring-setbacks-path.mitcad-ui); the saved design opened in the Docked one
# shows the same picks and values (spring-setbacks-path-reopened.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-spring-setbacks-path-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-spring-setbacks-path.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/spring-setbacks-path.json" --save "$work/spring.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }
ui_start_display

# run <script> <chrome> <what>: the input script once.
run() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1
  ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs "--chrome=$2" --open "$work/spring.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "setbacks and path driver timed out ($3)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'TestDriver: done' "$3"
  UI_RUNNER=""
}

run spring-setbacks-path.mitcad-ui floating 'the path and the setbacks made, edited and saved (Floating)'
run spring-setbacks-path-reopened.mitcad-ui docked 'the same picks and values after reopening (Docked)'
ui_finish 'UI setbacks of Coil and Helix Curve, and a Sweep path of several sources'
