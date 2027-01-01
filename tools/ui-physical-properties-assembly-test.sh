#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/commands/PropertiesReport.cpp tools/cli
# The Physical Properties window of an assembly of 250 different parts in five
# sub-assemblies (mitcad#8051), on a design mitcad-cli makes: a row for each,
# and how long measuring and building the window take, first opened and
# opened again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-physical-properties-assembly-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-properties-assembly.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

{
  echo '[{"cmd": "set_component_material", "component": "C0", "material": "steel"}'
  for unit in 0 1 2 3 4; do
    echo ',{"cmd": "activate_component", "component": "C0"}'
    echo ",{\"cmd\": \"create_component\", \"name\": \"Unit$unit\", \"transform\": {\"translation\": [0, $((unit * 50)), 0]}}"
    for part in $(seq 0 49); do
      echo ",{\"cmd\": \"activate_component\", \"component\": \"Unit$unit\"}"
      echo ",{\"cmd\": \"create_component\", \"name\": \"Unit${unit}Part$part\", \"transform\": {\"translation\": [$((part * 30)), 0, 0]}}"
      echo ",{\"cmd\": \"add_feature\", \"def\": {\"type\": \"box\", \"plane\": \"xy\", \"corner\": [0, 0],"
      echo "  \"length\": 20, \"width\": 20, \"height\": $((unit * 50 + part + 1)), \"operation\": \"new_body\"}}"
    done
  done
  echo ',{"cmd": "activate_component", "component": "C0"}]'
} > "$WORK/assembly.json"
"$CLI" run "$WORK/assembly.json" --save "$WORK/assembly.mitcad" > "$WORK/cli.log" 2>&1 ||
  { tail -20 "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --open "$WORK/assembly.mitcad"
ui_step "fit (F6)"                       ui_key F6
for opened in first again; do
  ui_wait_idle
  ui_mark
  ui_step "physical properties ($opened)" ui_command "Physical Properties"
  ui_expect_new "Properties row 250: " "a row for each of the 250 parts"
  ui_expect_new "Properties measured in " "the window is built"
  grep "^Properties measured in " "$UI_LOG" | tail -1
  ui_focus_dialog "Properties"
  ui_step "close the dialog (Esc)"       ui_key Escape
  ui_focus_main
done

ui_finish "UI Physical Properties of an assembly test"
