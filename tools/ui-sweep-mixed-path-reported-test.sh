#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PathSources.cpp app/commands/CommandSupport.cpp app/commands/SweepCommands.cpp
# check-all sources: core/model/src/features/composite_curve.rs core/model/src/features/sweep.rs
# check-all sources: tools/ui-scripts/sweep-mixed-path-reported.mitcad-ui
# Sweep's Path of curves from different sources (mitcad#4568, MitCad Cloud
# feedback report 1802; app/COMMANDS.md "Paths of curves from different
# sources") on the reported design, when the private test files have it
# (MITCAD_MITCAD_REPORTED, cloud-1802/; never committed; its archive and
# design found by their content ids, the test skipped without the folder
# and failed when the folder has neither), through the real UI, the input
# script tools/ui-scripts/sweep-mixed-path-reported.mitcad-ui, once in the
# Floating and once in the Docked layout: a sketch arc, a Blend Curve and a
# Helix Curve picked into Path, the arc first with Chain Selection on and
# the curve features first with it off, give the same message naming
# Composite Curve and stay in Path; a Composite Curve of the three, then
# swept as the one Path pick, makes the spring.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sweep-mixed-path-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sweep-mixed-path-reported.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

# The design: in the reporter's archive (db6db57c), or filed unpacked.
reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/cloud-1802"
mkdir -p "$work/reported"
for candidate in "$reported"/*.zip; do
  if [ -f "$candidate" ] && [ "$(content_id "$candidate")" = db6db57c ]; then
    (cd "$work/reported" && cmake -E tar xf "$candidate") || ui_fail 'the reported archive was not unpacked'
    break
  fi
done
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 2bfc5eea ] && { design=$candidate; break; }
done < <(find "$work/reported" "$reported" -name '*.mitcad' 2> /dev/null | sort)
if [ -z "$design" ] && [ -n "$(find "$reported" -maxdepth 1 -type f \( -name '*.zip' -o -name '*.mitcad' \) 2> /dev/null)" ]; then
  ui_fail "the test files' folder of the report holds neither the archive db6db57c nor the design 2bfc5eea"
fi
if [ -z "$design" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/cloud-1802)"
  echo "PASS: Sweep's Path of curves from different sources on the reported design (skipped)"
  exit 0
fi
# A copy to open: the test files stay as they are.
cp "$design" "$work/spring.mitcad"

export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100 MITCAD_LOG_PICKS=1
export MITCAD_TEST_INPUT=$here/ui-scripts/sweep-mixed-path-reported.mitcad-ui
ui_start_display

message='Curves of different sketches, bodies or curve features are not one path: join them with Composite Curve'
for layout in floating docked; do
  cp -f "$design" "$work/spring.mitcad"
  ui_start_app --ui=qt --no-mcp --chrome=$layout --open "$work/spring.mitcad"
  for _ in $(seq 1 3000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the mixed Path driver timed out ($layout)"
  wait "$UI_RUNNER" || ui_fail "the mixed Path driver failed ($layout): $(grep -E 'TestDriver' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  ui_expect_log "Panel Sweep error: $message" "both pick orders name Composite Curve in the panel ($layout)"
  ui_expect_log 'Added composite curve of 3 pick(s)' "the arc, the blend and the helix joined ($layout)"
  ui_expect_log 'Added sweep (' "the spring swept along the one curve ($layout)"
  ui_expect_log 'TestDriver: done' "Sweep's Path of different sources ($layout)"
  cp -f "$UI_LOG" "$work/$layout.log"
done
ui_finish "UI Sweep's Path of curves from different sources on the reported design"
