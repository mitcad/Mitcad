#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/framework/InactiveOpacity.hpp
# check-all sources: app/MainWindowInactiveOpacity.cpp app/browser/IndividualOpacity.cpp app/browser/BrowserController.cpp
# check-all sources: app/view/ViewController.cpp app/view/PreferencesRestore.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/inactive-opacity.json tools/ui-scripts/inactive-opacity.mitcad-ui
# The opacity of inactive components (mitcad#8085, GitHub
# mitcad/Mitcad#2128) through the real UI: the input script
# tools/ui-scripts/inactive-opacity.mitcad-ui, which says its steps, on the
# assembly mitcad-cli makes (tools/ui-scripts/inactive-opacity.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-inactive-opacity-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-inactive-opacity.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/inactive-opacity.json" --save "$work/inactive-opacity.mitcad" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli'
  exit 1
}
ui_start_display
export MITCAD_TEST_INPUT=$here/ui-scripts/inactive-opacity.mitcad-ui
ui_start_app --ui=qt --no-mcp --open "$work/inactive-opacity.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'inactive opacity: the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: quit' 'the global and the individual opacity of inactive components'
ui_finish 'UI opacity of inactive components'
