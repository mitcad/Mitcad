#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParametersDialog.hpp
# check-all sources: core/model-leaves/src/parameters_csv.rs core/model-commands/src/document/parameters_csv.rs
# check-all sources: core/model-api/src/parameters_csv.rs app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/parameters-export-user.mitcad-ui tools/ui-scripts/parameters-export-user.json
# check-all sources: tools/ui-scripts/parameters-import-user.mitcad-ui tools/ui-scripts/parameters-import-user.json
# The user parameters alone exported from one design and imported into
# another (mitcad#6294, GitHub mitcad/Mitcad#1891) through the real UI, on
# two designs that mitcad-cli makes:
#   - parameters-export-user.mitcad-ui: Edit Parameters' Export… menu on
#     User Parameters and Model Parameters, not on Tables; the user-only
#     file has the header and the four user rows with their limits, comment
#     and star, nothing else; the file of all parameters is the model's
#     whole table, byte for byte.
#   - parameters-import-user.mitcad-ui (another design, a second start):
#     the import adds and changes only user parameters.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-parameters-export-user-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-parameters-export-user.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
echo '{"query": "parameters_csv"}' > "$work/query.json"
"$cli" run "$here/ui-scripts/parameters-export-user.json" --save "$work/parameters-export-user.mitcad" \
  --query "$work/query.json" "$work/answer.json" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the design exported from"; exit 1; }
"$cli" run "$here/ui-scripts/parameters-import-user.json" --save "$work/parameters-import-user.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the design imported into"; exit 1; }
ui_start_display

# run_script <script>: the input script of that name on its design, to its
# end.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/$1.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed ($1)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the steps of $1"
}

echo "--- Export… on User Parameters and Model Parameters"
run_script parameters-export-user
printf '%s\r\n' \
  'name,kind,unit,expression,value,comment,favorite,min,max,step,strict,values' \
  'Width,user,mm,30 mm,30,"Outer width, nominal",true,,80,,false,' \
  'Half,user,mm,Width / 2,15,,false,,,,false,' \
  'Deep,user,mm,d1 + 5 mm,65,,false,,,,false,' \
  'Seen,user,mm,d3 * 2,120,,false,,,,false,' > "$work/expected.csv"
cmp "$work/expected.csv" "$work/user-parameters.csv" ||
  { cat "$work/user-parameters.csv"; ui_fail "the user-only file is not the header and the four user rows"; exit 1; }
echo "ok   the user-only file has the header and the four user rows"
python3 -I -c '
import json, sys
with open(sys.argv[1], encoding="utf-8") as answer, open(sys.argv[2], "rb") as written:
    table = json.load(answer)
    data = written.read()
kinds = {line.split(",")[1] for line in table["csv"].splitlines()[1:]}
if kinds != {"user", "model", "reference"}:
    sys.exit("the design has the kinds " + ", ".join(sorted(kinds)))
if data != table["csv"].encode("utf-8"):
    sys.exit("the file is not the whole table of the model")
' "$work/answer.json" "$work/parameters.csv" || { cat "$work/parameters.csv"; ui_fail "the file of all parameters"; exit 1; }
echo "ok   the file of all parameters is the model's whole table"

echo "--- Import… of the user-only file into another design"
run_script parameters-import-user
ui_finish 'UI Edit Parameters: export of the user parameters'
