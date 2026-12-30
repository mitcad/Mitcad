#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/DesignPropertiesDialog.cpp app/browser/BrowserController.cpp
# check-all sources: app/browser/DocumentSnapshot.cpp app/files/MainWindowLinks.cpp
# check-all sources: core/model/src/document/linked_component_names.rs core/model/src/document/linked_policy.rs
# check-all sources: core/model/src/document/components.rs core/model/src/document/link_updates.rs
# check-all sources: core/model-commands/src/document/design_summary.rs core/model-api/src/design_properties.rs
# check-all sources: core/model-api/src/components.rs tools/cli tools/ui-scripts/linked-component-name.mitcad-ui
# A linked design's Component name (mitcad#7917, GitHub mitcad/Mitcad#2089)
# in the window: set in Design Properties, taken by the assembly that links
# the design with Update and on opening, a name given there kept until Use
# Source Name, in the Floating and the Docked layout
# (tools/ui-scripts/linked-component-name.mitcad-ui). mitcad-cli writes the
# designs.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-linked-component-name-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-linked-component-name.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/linked-component-name.mitcad-ui

# run_cli SCRIPT DESIGN: the design the commands make, in the folder it is in.
run_cli() {
  (cd "$(dirname "$2")" && "$cli" run "$1" --save "$2") > "$work/cli.log" 2>&1 ||
    { cat "$work/cli.log"; ui_fail "mitcad-cli: $(basename "$2")"; exit 1; }
}

box='{"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
  "corner": [0, 0], "length": 10, "width": 10, "height": 10, "operation": "new_body"}}'
printf '[%s]\n' "$box" > "$work/part.json"
printf '[%s, {"cmd": "set_design_summary", "component_name": "Reducer"}]\n' "$box" > "$work/reducer.json"
printf '[%s, %s]\n' '{"cmd": "insert_component", "path": "part.mitcad"}' \
  '{"cmd": "insert_component", "path": "part.mitcad", "transform": {"translation": [30, 0, 0]}}' \
  > "$work/holder.json"

ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  files=$work/$layout
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  for design in part reducer holder; do
    run_cli "$work/$design.json" "$files/$design.mitcad"
  done
  ui_start_app --ui=qt --no-mcp --no-recovery "--chrome=$layout" --open "$files/holder.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: quit' "$layout: named in Design Properties, followed, kept and reset"
  names=$(jq -c '[.linked_component_names[].source.given]' "$files/holder.mitcad")
  [[ $names == '["Gearbox","Gearbox"]' ]] || { ui_fail "$layout: the saved names follow $names"; exit 1; }
  echo "ok   $layout: Save wrote that both names follow the design"
done
ui_finish 'UI linked component name'
