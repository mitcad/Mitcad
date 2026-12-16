#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/browser/TimelineHistoryList.cpp
# check-all sources: app/browser/TimelineWidget.cpp app/MainWindowVisibility.cpp
# check-all sources: app/framework/TestDriver.cpp tools/ui-scripts/hide-renamed-bodies-reported.mitcad-ui
# Hiding and showing the bodies of an imported assembly whose items are
# renamed (mitcad#4110, GitHub mitcad/Mitcad#1430: 0.85.0 ended with
# std::bad_alloc at the first eye on Windows), through the real UI: the
# shared input script tools/ui-scripts/hide-renamed-bodies-reported.mitcad-ui
# (also run by tools/ui-windows-hide-renamed-bodies-reported-test.ps1) on the
# reported design of the private test files (MITCAD_MITCAD_REPORTED,
# github-1430/; never committed; found by its content id and copied into the
# test's own folder; the test skipped without it): its features renamed,
# each body hidden and shown again by its feature's eye in the History list,
# the log naming each as it is named, and the process's memory flat over two
# more rounds.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-hide-renamed-bodies-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

reported=""
for candidate in "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/github-1430/*.mitcad; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = ea05c23d ] && { reported=$candidate; break; }
done
if [ -z "$reported" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/github-1430)"
  echo "PASS: UI hiding and showing renamed bodies of the reported assembly (skipped)"
  exit 0
fi

mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-hide-renamed-bodies-reported.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
# The design in the test's folder: the run writes nothing next to the
# private test files.
design=$work/reported.mitcad
cp "$reported" "$design" || { ui_fail 'the reported design was not copied'; exit 1; }

export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/hide-renamed-bodies-reported.mitcad-ui
ui_start_display
UI_WINDOW_WAIT=180 ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'hide renamed bodies driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
grep -E '^TestDriver: footprint ' "$UI_LOG" | sed 's/^/note: /'
ui_expect_log 'Visibility History/Shelves (back) Đ: hidden' 'the last renamed feature hides its body'
ui_expect_log 'Visibility History/Shelves (back) Đ: shown' 'and shows it again'
ui_expect_log 'TestDriver: done' 'every body hidden and shown, the memory flat'
ui_finish 'UI hiding and showing renamed bodies of the reported assembly'
