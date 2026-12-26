#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/TestDriver.cpp
# check-all sources: core/sketch core/model core/model-commands core/model-leaves core/model-cam core/model-api/src/sketch.rs tools/cli
# Offset (mitcad#2717): either end of a linked line-and-arc chain selects
# the whole chain. Explicit picks also work with Chain Selection off.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
source "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$here/../build"
work=$(mktemp -d "$here/../build/ui-sketch-offset-linked-projections.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$work/offset.mitcad-ui

cat > "$work/model.json" <<'EOF'
[
  {"cmd":"sketch.create","plane":"xy"},
  {"cmd":"sketch.add_line","sketch":"F1","start":[0,0],"end":[20,0]},
  {"cmd":"sketch.arc","sketch":"F1","mode":"three_point","start":"p3",
   "through":[27.071067811865476,2.9289321881345245],"end":[30,10]},
  {"cmd":"sketch.create","plane":"xy"},
  {"cmd":"sketch.project","sketch":"F2","source":{"sketch":"F1"},"linked":true},
  {"cmd":"sketch.create","plane":"xy"},
  {"cmd":"sketch.project","sketch":"F3","source":{"sketch":"F1","curve":"c1"},"linked":true},
  {"cmd":"sketch.project","sketch":"F3","source":{"sketch":"F1","curve":"c4"},"linked":true},
  {"cmd":"sketch.create","plane":"xy"},
  {"cmd":"sketch.project","sketch":"F4","source":{"sketch":"F1"},"linked":true}
]
EOF
"$cli" run "$work/model.json" --save "$work/links.mitcad" || exit 1

cat > "$MITCAD_TEST_INPUT" <<'EOF'
expect-ever 'View area' 30
wait-idle
EOF

offset_case() {
  local sketch=$1 pick=$2 picks=$3
  cat <<EOF
mark
dblclick-logged '^Timeline Sketch$sketch at '
wait-log '^Editing sketch F$sketch'
key F6
wait-idle
$pick
expect-selection $picks 0
mark
command sketch.offset
wait-log '^Command Offset started'
EOF
  if [ "$picks" -eq 2 ]; then
    cat <<'EOF'
click-logged '^Panel Offset input chain at '
wait-log '^Offset: Chain Selection = off'
wait-idle
EOF
  fi
  cat <<'EOF'
wait-log '^Preview Offset: ok$'
mark
key Return
wait-log '^Added Offset'
command sketch.finish
wait-log '^Sketch finished'
EOF
}

{
  offset_case 2 'sketch-click 27.071 2.929' 1
  offset_case 3 'sketch-click 10 0' 1
  offset_case 4 $'sketch-click 10 0\nsketch-click 27.071 2.929 ctrl' 2
  echo 'mark'
  echo 'command file.save'
  echo "wait-log '^Saved '"
} >> "$MITCAD_TEST_INPUT"

ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/links.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2>/dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2>/dev/null && { ui_fail 'linked sketch Offset driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'linked sketch Offset commits'
python3 - "$work/links.mitcad" <<'PY' || exit 1
import json
import sys

with open(sys.argv[1], encoding="utf-8") as file:
    features = {feature["uid"]: feature for feature in json.load(file)["features"]}
for sketch in ("F2", "F3", "F4"):
    offsets = features[sketch]["offsets"]
    assert len(offsets) == 1, (sketch, offsets)
    assert set(offsets[0]["curves"]) == {"c1", "c4"}, (sketch, offsets)
    assert len(offsets[0]["results"]) == 2, (sketch, offsets)
PY
ui_finish 'UI linked sketch Offset'
