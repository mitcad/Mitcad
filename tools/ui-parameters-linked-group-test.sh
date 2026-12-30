#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParameterColumns.cpp app/browser/ParameterColumns.hpp
# check-all sources: app/framework/ParameterField.cpp app/framework/ParameterSuggest.cpp app/framework/ParameterSuggest.hpp
# check-all sources: core/model/src/document/linked_parameters.rs core/model-api/src/lib.rs tools/cli
# check-all sources: tools/ui-scripts/parameters-linked-group.mitcad-ui
# check-all sources: tools/ui-scripts/parameters-linked-group-skeleton.json tools/ui-scripts/parameters-linked-group-part.json
# The user parameters of a linked skeleton in Edit Parameters (mitcad#6566):
# in the floating and the docked layout, a read-only group named after the
# linked component, its rows not edited, renamed or deleted, and suggested
# with their component in a formula, on two designs that mitcad-cli makes.
# The model's side: core/model-tests/links/src/
# skeleton_parameters_6566_tests.rs.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-parameters-linked-group-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-parameters-linked-group.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/parameters-linked-group.mitcad-ui
"$cli" run "$here/ui-scripts/parameters-linked-group-skeleton.json" --save "$work/Common.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the skeleton"; exit 1; }
# The part made in the skeleton's folder: the link is Common.mitcad.
(cd "$work" && "$cli" run "$here/ui-scripts/parameters-linked-group-part.json" --save "$work/part.mitcad") > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the part"; exit 1; }
ui_start_display

# group NAME [app arguments]: the script's steps in one layout.
group() {
  local name=$1
  shift
  echo "=== Linked parameters, $name"
  ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs "$@" --open "$work/part.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the linked group driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$name: the linked group driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: quit' "$name: the linked skeleton's parameters are a read-only group"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  group "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  group "Docked" --chrome=docked
fi
ui_finish 'UI Edit Parameters: the read-only group of a linked skeleton'
