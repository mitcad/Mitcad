#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowFiles.cpp app/MainWindow.cpp app/MainWindowJobs.cpp
# check-all sources: app/framework/ComputeProgress.cpp app/framework/DisplayMeshes.cpp
# check-all sources: geometry/src/pattern.cpp geometry/src/union_groups.cpp
# check-all sources: tools/ui-scripts/wrapped-ring-open-reported.mitcad-ui
# The reported design of a ring joined of eleven wrapped tiles (MitCad
# Cloud report 2249, mitcad#6112) opened in the application, when the
# private test files have it (MITCAD_MITCAD_REPORTED, cloud-2249/, the
# reporter's archive; never committed; the archive and its design found by
# their content ids, the test skipped without the folder and failed when
# the folder has neither). Its open takes long, most of it the join:
# - the window paints meanwhile: two pictures of the progress dialog taken
#   two seconds apart differ (its seconds run), and the hang watchdog says
#   nothing;
# - the open's stages are printed: reading, the recompute, the display
#   meshes, the view and the first frame (the "Open ring.mitcad" lines),
#   and the features that took half a second or more (MITCAD_LOG_TIMING).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-wrapped-ring-open-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-wrapped-ring-open-reported.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

# The design: in the reporter's archive (afe81895), or filed unpacked.
reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/cloud-2249"
mkdir -p "$work/unpacked"
for candidate in "$reported"/*.zip; do
  if [ -f "$candidate" ] && [ "$(content_id "$candidate")" = afe81895 ]; then
    (cd "$work/unpacked" && cmake -E tar xf "$candidate") || ui_fail 'the reported archive was not unpacked'
    break
  fi
done
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 34cebc7f ] && { design=$candidate; break; }
done < <(find "$work/unpacked" "$reported" -name '*.mitcad' 2> /dev/null | sort)
if [ -z "$design" ] && [ -n "$(find "$reported" -maxdepth 1 -type f \( -name '*.zip' -o -name '*.mitcad' \) 2> /dev/null)" ]; then
  ui_fail "the test files' folder of the report holds neither the archive afe81895 nor the design 34cebc7f"
fi
if [ -z "$design" ]; then
  echo "skipped: the reported design of the private test files is not here (MITCAD_MITCAD_REPORTED/cloud-2249)"
  exit 77
fi
cp "$design" "$work/ring.mitcad"

# The hang watchdog is off in a scripted run unless it is given its time.
export MITCAD_TEST_WORK=$work MITCAD_LOG_TIMING=1 MITCAD_HANG_WATCHDOG_MS=15000
export MITCAD_TEST_INPUT=$here/ui-scripts/wrapped-ring-open-reported.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs

echo "--- The window paints while the design opens"
for _ in $(seq 1 600); do
  grep -q '^Progress dialog shown: ring\.mitcad$' "$UI_LOG" && break
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.1
done
ui_expect_log 'Progress dialog shown: ring.mitcad' "the open's progress dialog"
# The dialog's own window, not the screen: a dump of the whole screen
# (ui_capture, xwd -root) has a dialog's window as a black block, painted
# or not. Searched for until the design is open, not for a fixed five
# seconds: on a loaded check machine a search can take long, or end on a
# window that went away while it listed them (mitcad#5993, bundle-dev-1243:
# not found in five seconds of an open of 27 s). The last search's errors
# are shown when no window is found.
dialog=""
for _ in $(seq 1 600); do
  dialog=$(xdotool search --onlyvisible --name '^Computing$' 2> "$work/xdotool-search.err" | head -1)
  [ -n "$dialog" ] && break
  grep -q '^Opened .*/ring\.mitcad$' "$UI_LOG" && break
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.1
done
if [ -z "$dialog" ]; then
  cat "$work/xdotool-search.err" >&2
  ui_fail "no window of the progress dialog on the screen"
fi

# dialog_picture file.png: what the progress dialog's window shows now.
dialog_picture() {
  xwd -id "$dialog" -silent > "$work/dialog.xwd" 2> /dev/null &&
    python3 -I "$here/xwd2png.py" "$work/dialog.xwd" "$1"
}
sleep 1
dialog_picture "$work/opening-1.png"
sleep 2
dialog_picture "$work/opening-2.png"
grep -q '^Opened .*/ring\.mitcad$' "$UI_LOG" &&
  ui_fail "the design was open before the second picture: take the pictures sooner"
[ -s "$work/opening-1.png" ] && [ -s "$work/opening-2.png" ] ||
  ui_fail "no picture of the progress dialog while the design opens"
if cmp -s "$work/opening-1.png" "$work/opening-2.png"; then
  # The picture of the failure has the dialog black: the dialog's own too.
  if [ -n "${MITCAD_TEST_FAILURE_PICTURE:-}" ]; then
    cp "$work/opening-2.png" "$MITCAD_TEST_FAILURE_PICTURE.progress-dialog.png" &&
      echo "the progress dialog: $MITCAD_TEST_FAILURE_PICTURE.progress-dialog.png"
  fi
  ui_fail "the progress dialog was not painted in two seconds of the open"
fi
echo "ok   the progress dialog painted between two pictures"

for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: quit' "every step ran"

echo "--- The open's stages"
grep -E '^Open ring\.mitcad: |^Timing open|^Event loop during ' "$UI_LOG" | cut -c1-600
sed -nE 's/^Timing evaluate (.*): ([0-9]+)\.[0-9]+ ms$/\2 ms \1/p' "$UI_LOG" | sort -rn | awk '$1 >= 500' | head -8

ui_finish "UI open of the reported wrapped ring"
