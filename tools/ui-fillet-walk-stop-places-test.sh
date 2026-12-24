#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: geometry/src/dressup.cpp app/MainWindowNoticeHover.cpp app/MainWindow.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp app/framework/NoticePlaces.cpp
# check-all sources: tools/ui-scripts/fillet-walk-stop-places.mitcad-ui
# check-all sources: tools/ui-scripts/fillet-walk-stop-places.json tools/cli
# Where a fillet's walk stopped, painted (mitcad#5890), in the Floating and
# the Docked layout, on the design of MitCad Cloud report #2272 when the
# private test files have it (MITCAD_MITCAD_REPORTED, cloud-2272/; never
# committed; its archive and design found by their content ids, the test
# skipped without them). mitcad-cli adds the reporter's 2 mm fillet of the
# 14-edge tangent chain (tools/ui-scripts/fillet-walk-stop-places.json),
# which fails part of the way; the pointer over the command panel's error
# while it is edited paints the chain's edges, the two faces and the point
# where it stopped
# (tools/ui-scripts/fillet-walk-stop-places.mitcad-ui). The screenshots
# (fillet-walk-stop-*.png, a folder per layout) show them. Once the geometry
# kernel rounds that chain, this test needs another fillet that stops part
# of the way.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-fillet-walk-stop-places-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

archive=""
for candidate in "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/cloud-2272/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = bf227dca ] && { archive=$candidate; break; }
done
if [ -z "$archive" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/cloud-2272)"
  echo "PASS: UI where a fillet's walk stopped is painted (skipped)"
  exit 0
fi

mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-fillet-walk-stop-places.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
mkdir -p "$work/reported"
(cd "$work/reported" && cmake -E tar xf "$archive") || { ui_fail 'the reported archive was not unpacked'; exit 1; }
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 60d18363 ] && { design=$candidate; break; }
done < <(find "$work/reported" -name '*.mitcad' | sort)
[ -n "$design" ] || { ui_fail 'the reported archive holds no design 60d18363'; exit 1; }
"$cli" run "$here/ui-scripts/fillet-walk-stop-places.json" --open "$design" --save "$work/walk-stop.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail 'mitcad-cli'; exit 1; }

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
  # The window shows once the design is computed (6.5 s in a bundle check).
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

stop_places Floating --chrome=floating
stop_places Docked --chrome=docked
ui_finish "UI where a fillet's walk stopped is painted"
