#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: geometry/src/dressup.cpp app/MainWindowNoticeHover.cpp app/MainWindow.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp app/framework/NoticePlaces.cpp
# check-all sources: tools/ui-scripts/fillet-walk-stop-places.mitcad-ui
# check-all sources: tools/ui-scripts/fillet-walk-stop-places.json tools/cli
# Where a fillet's walk stopped, painted (mitcad#5890), in the Floating and
# the Docked layout. mitcad-cli builds a round bar of radius 10 with a slanted
# end, and a 17 mm fillet of that end's rim, which fails part of the way: the
# ball rolls round the rim's blunt tip and not on round the rest
# (tools/ui-scripts/fillet-walk-stop-places.json; the fillets this test used
# before, a reported one and 8 mm ones on bars a ball of 8 mm rolls all round,
# build since mitcad#6441, mitcad#6599 and mitcad#6748); the pointer over the
# command panel's error while the fillet is edited paints the rim's edge, the
# two faces at it and the point where the fillet stopped
# (tools/ui-scripts/fillet-walk-stop-places.mitcad-ui). The screenshots
# (fillet-walk-stop-*.png, a folder per layout) show them. mitcad-cli
# expects the error with the point already; where the fillet builds or fails
# otherwise, its output, printed then, tells each way it was tried
# (MITCAD_DRESSUP_TRACE) and how far the geometry kernel's first walks got
# (MITCAD_TRACE_FILLET_WALK).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-fillet-walk-stop-places-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-fillet-walk-stop-places.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
# mitcad-cli's output; of the kernel's many trace lines the first that say
# where a walk started, got to and failed.
cli_output() {
  grep -av '^fillet walk: ' "$work/cli.log"
  grep -aE '^fillet walk: (closed guide|start try|walked|compute data fails|path failed|stripe|the stripe)' \
    "$work/cli.log" | head -n 60
}
MITCAD_DRESSUP_TRACE=1 MITCAD_TRACE_FILLET_WALK=1 \
  "$cli" run "$here/ui-scripts/fillet-walk-stop-places.json" --save "$work/walk-stop.mitcad" \
  > "$work/cli.log" 2>&1 || { cli_output; ui_fail 'mitcad-cli'; exit 1; }

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/fillet-walk-stop-places.mitcad-ui
ui_start_display

# stop_places NAME [app arguments]: the script's steps in one layout.
stop_places() {
  local name=$1
  shift
  echo "=== Where a fillet's walk stopped, $name"
  export MITCAD_TEST_SHOTS=${MITCAD_UI_LOG_DIR:-$work}/fillet-walk-stop-places-shots/$name
  mkdir -p "$MITCAD_TEST_SHOTS"
  # The window shows once the design is computed, the failing fillet tried in
  # every way first.
  UI_WINDOW_WAIT=90 ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$work/walk-stop.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Notice hover highlighted: panel: edge ' "$name: the panel's error paints where the walk stopped"
  ui_expect_log 'TestDriver: done' "$name: every step ran"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7779).
if ui_layout_pass floating; then
  stop_places Floating --chrome=floating
fi
if ui_layout_part docked; then
  stop_places Docked --chrome=docked
fi
ui_finish "UI where a fillet's walk stopped is painted"
