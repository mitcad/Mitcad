#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ParameterField.cpp app/framework/ParameterField.hpp
# check-all sources: app/framework/ValueStep.cpp app/framework/ValueStep.hpp app/framework/CommandPanel.cpp
# check-all sources: tools/ui-scripts/parameter-fx-default.mitcad-ui tools/ui-scripts/parameter-fx-default.json
# The fx button on a new Extrude's Distance of 0 mm while Profiles takes the
# picks (mitcad#7365, cloud report #2620), through the real UI in the
# Floating and the Docked layout: fx selects the whole value, the parameter
# chosen replaces it, OK works and the parameter drives the extrusion. The
# steps are tools/ui-scripts/parameter-fx-default.mitcad-ui, on a design
# that mitcad-cli makes (tools/ui-scripts/parameter-fx-default.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-parameter-fx-default-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-parameter-fx-default.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/parameter-fx-default.mitcad-ui
"$cli" run "$here/ui-scripts/parameter-fx-default.json" --save "$work/fx.mitcad" || exit 1
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  ui_start_app --ui=qt --no-mcp --open "$work/fx.mitcad" "--chrome=$layout"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "fx on a plain value: the driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'TestDriver: done' "fx selects 0 mm and the parameter replaces it ($layout)"
  ui_stop_app
done
ui_finish 'UI fx on a plain value'
