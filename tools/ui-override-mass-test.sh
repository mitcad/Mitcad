#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/commands/PropertiesReport.cpp app/framework/ExpressionCheck.hpp
# check-all sources: core/model-api/src/mass_overrides.rs core/model/src/document/mass_overrides.rs
# check-all sources: tools/ui-scripts/override-mass.mitcad-ui tools/ui-scripts/override-mass.json
# The Override Mass Properties dialog (mitcad#6172) through the real UI, the
# input script tools/ui-scripts/override-mass.mitcad-ui on a steel cube that
# mitcad-cli makes (tools/ui-scripts/override-mass.json): a wrong mass, a
# coordinate that is no number and moments no object has keep OK disabled
# with the reason shown, right values are taken and shown as (manual), and
# Restore Automatic brings the calculated mass back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-override-mass-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-override-mass.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/override-mass.mitcad-ui
"$cli" run "$here/ui-scripts/override-mass.json" --save "$work/override-mass.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/override-mass.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Override Mass Properties driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'values checked while typed, taken when right, restored'
ui_finish 'UI Override Mass Properties'
