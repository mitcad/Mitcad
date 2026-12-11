#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/commands/CommandSupport.cpp app/commands/SweepCommands.cpp
# check-all sources: core/model/src/features/boundary_surface.rs core/model/src/features/blend_curve.rs
# check-all sources: geometry/src/surface_fills.cpp geometry/src/curve_on_face.cpp tools/cli
# check-all sources: tools/ui-scripts/boundary-network-blend-curves.mitcad-ui tools/ui-scripts/boundary-network-blend-curves.json
# check-all sources: tools/ui-scripts/boundary-network-blend-curves-reported.mitcad-ui
# Boundary Surface's Network through Blend Curves (mitcad#3909, GitHub
# mitcad/Mitcad#1346) through the real UI, the input script
# tools/ui-scripts/boundary-network-blend-curves.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/boundary-network-blend-curves.json:
# two 3D sketch lines and two blends between their ends): the lines one
# way and the blends, clicked in the view, crossing them; previewed, added
# in click order, reopened with the blends in order, and made again when a
# blend changes.
# Then, when the private test files have it (MITCAD_MITCAD_REPORTED,
# github-1346/; never committed), the reported design
# (tools/ui-scripts/boundary-network-blend-curves-reported.mitcad-ui), its
# archive and design found by their content ids: Curve on Face through two
# clicks on the flat body's top; Offset Curve of the top's edge 2 mm along
# the top, each side with Flip, Chain Selection on and off (one side of
# each pair builds inside the face, the other is refused as running off
# it; the results are printed); the Network through the two bodies' edges
# and the two blends, added and reopened.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-boundary-network-blend-curves-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-boundary-network-blend-curves.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100 MITCAD_LOG_PICKS=1

# run_script script design: the input script on the design, to its end.
run_script() {
  export MITCAD_TEST_INPUT=$1
  ui_start_app --ui=qt --no-mcp --open "$2"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'boundary network blend curves driver timed out'; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

# offset_sides: each Chain Selection and Flip state of the reported Offset
# Curve with its last preview, "on off ok", "on on refused", ... (a
# preview that runs off the face "refused", anything else "other"). The
# patterns are anchored: the driver's echo of a script line
# ("TestDriver: line 77: wait-log '^Offset Curve: Flip = on$' 20") holds
# the same words and is not a state or a preview.
offset_sides() {
  awk '
    /^Offset Curve: Chain Selection = / { chain = $NF }
    /^Offset Curve: Flip = / { flip = $NF }
    /^Preview Offset Curve: / {
      line = $0
      sub(/^Preview Offset Curve: /, "", line)
      what = line ~ /^ok/ ? "ok" : (line ~ /runs off the face/ ? "refused" : "other")
      key = (chain == "" ? "on" : chain) " " (flip == "" ? "off" : flip)
      result[key] = what
    }
    END { for (key in result) print key, result[key] }
  ' "$UI_LOG" | sort
}

# expect_one_side chain: with Chain Selection `chain`, one side builds and
# the other is refused as running off the face.
expect_one_side() {
  local off on
  off=$(offset_sides | awk -v c="$1" '$1 == c && $2 == "off" { print $3 }')
  on=$(offset_sides | awk -v c="$1" '$1 == c && $2 == "on" { print $3 }')
  echo "note Offset Curve, Chain Selection $1: Flip off ${off:-none}, Flip on ${on:-none}"
  if [ "$off $on" = "ok refused" ] || [ "$off $on" = "refused ok" ]; then
    echo "ok   Offset Curve, Chain Selection $1: the side inside the face builds, the other is refused"
  else
    ui_fail "Offset Curve, Chain Selection $1: expected one side built and one refused, got '$off' and '$on'"
  fi
}

"$cli" run "$here/ui-scripts/boundary-network-blend-curves.json" --save "$work/bridge.mitcad" || exit 1
ui_start_display

echo "--- The Network through two blends, added, reopened and following a changed blend"
run_script "$here/ui-scripts/boundary-network-blend-curves.mitcad-ui" "$work/bridge.mitcad"
ui_expect_log 'Boundary Surface Crossing Curves: 2 features' 'both blends taken as crossing curves'
ui_expect_log 'Added boundary surface through 2 by 2 curves' 'the network through the blends added'
ui_expect_log 'Edited F5' 'the network reopened and kept'
ui_expect_log 'TestDriver: done' 'Boundary Surface Network through Blend Curves'

archive=""
for candidate in "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/github-1346/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = f936bec8 ] && { archive=$candidate; break; }
done
if [ -n "$archive" ]; then
  echo "--- The reported design: Curve on Face, Offset Curve and the Network"
  mkdir -p "$work/reported"
  (cd "$work/reported" && cmake -E tar xf "$archive") || { ui_fail 'the reported archive was not unpacked'; exit 1; }
  reported=""
  while IFS= read -r candidate; do
    [ "$(content_id "$candidate")" = 497a367e ] && { reported=$candidate; break; }
  done < <(find "$work/reported" -name '*.mitcad' | sort)
  [ -n "$reported" ] || { ui_fail 'the reported archive holds no design 497a367e'; exit 1; }
  run_script "$here/ui-scripts/boundary-network-blend-curves-reported.mitcad-ui" "$reported"
  ui_expect_log 'Curve on Face: point 2 at ' 'two clicks on the top give two points'
  ui_expect_log 'Preview Curve on Face: ok' 'the curve on the top previews through them'
  expect_one_side on
  expect_one_side off
  ui_expect_log 'Added boundary surface through 2 by 2 curves' 'the network through the bodies and the blends added'
  ui_expect_log 'TestDriver: done' 'the reported cases'
else
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/github-1346)"
fi

ui_finish 'UI Boundary Surface Network through Blend Curves'
