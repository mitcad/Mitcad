#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/PropertySetsDialog.cpp app/commands/InspectCommands.cpp app/commands/PropertiesReport.cpp
# check-all sources: core/model/src/document/physical_decimals.rs core/model/src/document/properties.rs core/model-api/src/physical_decimals.rs core/model-api/src/properties.rs tools/cli
# check-all sources: tools/ui-scripts/property-formats.mitcad-ui tools/ui-scripts/property-formats.json
# Number formats of property values (mitcad#4791) through the real UI, the
# input script tools/ui-scripts/property-formats.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/property-formats.json: a steel plate
# whose stored Mass is 1234.5 kg and Gauge 12.46 mm): Property Sets'
# Decimals and Thousands separator (the mass reads 1,234.500 kg), a row's
# Decimals… (the gauge reads 12.5 mm), a grouped value edited as its value,
# and Physical Properties showing and changing the same two settings.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-property-formats-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-property-formats.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/property-formats.mitcad-ui
"$cli" run "$here/ui-scripts/property-formats.json" --save "$work/property-formats.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/property-formats.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Property formats driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Decimals, Thousands separator, a row'"'"'s Decimals… and Physical Properties'
ui_finish 'UI property formats'
