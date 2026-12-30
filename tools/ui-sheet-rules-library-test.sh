#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/SheetRulesLibraryDialog.cpp app/files/SheetRulesLibraryDialog.hpp
# check-all sources: app/files/SheetRulesForm.cpp app/files/SheetRulesForm.hpp app/files/MainWindowLibraries.cpp
# check-all sources: app/commands/SheetRulesChoices.cpp app/commands/SheetRulesChoices.hpp app/commands/SheetCommands.cpp
# check-all sources: app/commands/SheetRulesCopy.cpp app/commands/SheetRulesCopy.hpp
# check-all sources: core/model/src/sheet_rules_library.rs core/model/src/document/sheet_rules_library.rs
# check-all sources: core/model-api/src/sheet_rules_library.rs tools/cli app/framework/TestDriver.cpp
# check-all sources: app/framework/CommandSessionName.cpp core/model-api/src/default_feature_name.rs core/model/src/document/default_names.rs
# check-all sources: tools/ui-scripts/sheet-rules-library.mitcad-ui tools/ui-scripts/sheet-process.json
# Sheet rules kept in libraries (mitcad#6984, GitHub mitcad/Mitcad#1968)
# through the real UI, on the rectangle that mitcad-cli makes
# (tools/ui-scripts/sheet-process.json), saved in a project folder; My library
# is the test's own folder (MITCAD_PRINT_LIBRARY_DIR). The shared input script
# tools/ui-scripts/sheet-rules-library.mitcad-ui makes rules in the Sheet Rules
# Library window, duplicates a built-in one, picks library rules in Face, takes
# a change of them only on request, copies the design's rules from the Browser,
# exports, deletes and imports, and follows the name field of Sheet Rules as
# its library rules change (mitcad#7174); the files are checked here
# afterwards.
# The Windows test is tools/ui-windows-sheet-rules-library-test.ps1.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-rules-library-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-rules-library.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

# expect_json file filter description: the jq filter is true for the file.
expect_json() {
  [ -f "$1" ] || ui_fail "$3: no $1"
  jq -e "$2" "$1" > /dev/null || { cat "$1"; ui_fail "$3: $2 is not true for $1"; }
  echo "ok   $3"
}

mkdir -p "$work/project/.mitcad"
printf '%s\n' '{"format":"mitcad-project","version":1}' > "$work/project/.mitcad/project.json"
design=$work/project/sheet.mitcad
"$cli" run "$here/ui-scripts/sheet-process.json" --save "$design" > "$work/cli.log" 2>&1 \
  || { cat "$work/cli.log"; ui_fail "mitcad-cli: the design"; }
export MITCAD_TEST_WORK=$work MITCAD_PRINT_LIBRARY_DIR=$work/print-library
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-rules-library.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet-rules-library: the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'every step of the script'

user=$work/print-library/sheet-rules
project=$work/project/print-library/sheet-rules
shop='.format == "mitcad-sheet-rules" and .schema == 1 and (.rules | length) == 1
      and .rules[0].name == "Shop 1.5" and .rules[0].category == "Brake" and .rules[0].version == 2
      and .rules[0].rules.thickness == 2 and .rules[0].rules.bend_radius == 2
      and .rules[0].rules.allowance == {"type": "bend_deduction", "deduction": 2.9}
      and .rules[0].rules.bend_relief == {"type": "round", "width": 1, "depth": 2}'
expect_json "$user/shop-1-5.json" "$shop" "My library's Shop 1.5, imported again, has every value"
expect_json "$work/shop-export.json" "$shop" "the export has it as stored"
expect_json "$project/steel-1-mm.json" \
  '.rules[0].name == "Steel 1 mm" and .rules[0].category == "Steel" and .rules[0].version == 1
   and .rules[0].material.id == "steel" and (.rules[0].id | startswith("mitcad-") | not)' \
  "This project's copy of the built-in rule has an id of its own"
expect_json "$project/shop-1-5.json" \
  '.rules[0].name == "Shop 1.5" and .rules[0].version == 1 and .rules[0].rules.thickness == 2
   and (.rules[0].rules | has("origin") | not)' \
  "This project has the design's rules with their values"
ui_finish 'UI Sheet Rules Library window and library rules in Face'
