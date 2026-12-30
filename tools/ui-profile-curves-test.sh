#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/SweepCommands.cpp
# check-all sources: app/commands/SurfaceCommands.cpp app/commands/CommandSupport.cpp app/commands/ProfilePicks.cpp
# check-all sources: core/model/src/features/curve_loop.rs core/model/src/features/revolve.rs
# check-all sources: core/model/src/features/sweep.rs core/model/src/features/loft.rs
# check-all sources: core/model/src/features/extrude.rs core/model/src/features/boundary_surface.rs
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/profile-curves.mitcad-ui tools/ui-scripts/profile-curves.json
# Profiles of curves of several sketches and Boundary Surface's Portions to
# Keep (mitcad#3447, follow-up of mitcad#3212): the input script
# tools/ui-scripts/profile-curves.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/profile-curves.json), in the Floating and the
# Docked layout. A rectangle drawn half in one sketch and half in another,
# its top line running past the corner: Extrude, Revolve, Sweep and Loft
# take its four lines clicked in Profiles and build the same solid as the
# rectangle drawn in one sketch (2000, 25132.7, 8000 and 2000 mm3), the
# Extrude's distance arrow in the curves' middle, each edited with its
# curves. Boundary Surface's Fill a Loop of a circle and a chord across it
# asks for the portion to keep; the arc clicked above the chord fills the
# cap, the arc below after an edit the rest of the disc, kept when it is
# opened again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-profile-curves-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-profile-curves.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$WORK}
export MITCAD_TEST_INPUT=$here/ui-scripts/profile-curves.mitcad-ui
ui_start_display

# profiles NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design.
profiles() {
  local name=$1
  shift
  echo "=== Profiles of curves of several sketches, $name"
  "$CLI" run "$here/ui-scripts/profile-curves.json" --save "$WORK/profile-curves-$name.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$WORK/profile-curves-$name.mitcad"
  for _ in $(seq 1 3000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the profile curves driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Extrude Profiles: curves of several sketches, Type set to Extrude' \
    "$name: a curve of a second sketch makes the curves one profile"
  ui_expect_log 'Revolve Profiles: sketch curve taken, 1 other picks left out' \
    "$name: Revolve's first curve leaves the profile it took out"
  ui_expect_log 'Added sweep (New Body) along 1 curve(s), of sketch curves' "$name: the sweep of the curves"
  ui_expect_log 'Added loft (New Body) through 2 sections' "$name: the loft of the curves to a point"
  ui_expect_log 'Boundary Surface Portions to Keep: 1 sketch curve' "$name: the portion to keep"
  ui_expect_log 'TestDriver: done' "$name: the picks, the solids, the edits and the portions ran"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  profiles "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  profiles "Docked" --chrome=docked
fi
ui_finish 'UI profiles of curves of several sketches and Portions to Keep'
