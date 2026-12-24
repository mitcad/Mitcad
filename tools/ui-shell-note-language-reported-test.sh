#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ModelMessages.cpp app/framework/ModelMessageTemplates.cpp
# check-all sources: app/framework/ModelMessagePluralTemplates.h app/translations/model_ja.ts
# check-all sources: app/browser/DocumentSnapshot.cpp app/browser/BrowserController.cpp app/browser/TimelineWidget.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/features/shell.rs geometry/src/shell_cavity.cpp
# check-all sources: tools/ui-scripts/shell-note-language-reported.mitcad-ui
# The Shell's note in the interface language (mitcad#6141) on the design of
# MitCad Cloud report 2355, when the private test files have it
# (MITCAD_MITCAD_REPORTED, cloud-2355/; never committed; the design, or the
# archive that holds it, found by its content id; without the folder the
# test exits 77, which the check counts as skipped, not passed (mitcad#6245),
# and it fails when the folder has neither): MitCad started with
# --language ja opens it and runs
# tools/ui-scripts/shell-note-language-reported.mitcad-ui, which reads the
# note that a rounding closes up under the wall on the warnings badge, the
# Timeline and the Shell panel, each wholly in Japanese. One start: the
# other languages take the same way through the catalogue, which app.unit
# checks for this very note (app/tests/model_messages.cpp).
#
# With MITCAD_UNTRANSLATED_ALLOWED=1 (a bundle checked before its texts are
# translated) the note may also be whole in English, never mixed.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-shell-note-language-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-shell-note-language-reported.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

# The design: filed as it is (1738036a), or in the report's archive (2e30881e).
reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/cloud-2355"
mkdir -p "$work/unpacked"
for candidate in "$reported"/*.zip; do
  if [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 2e30881e ]; then
    (cd "$work/unpacked" && cmake -E tar xf "$candidate") || ui_fail 'the reported archive was not unpacked'
    break
  fi
done
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 1738036a ] && { design=$candidate; break; }
done < <(find "$work/unpacked" "$reported" -name '*.mitcad' 2> /dev/null | sort)
if [ -z "$design" ] && [ -n "$(find "$reported" -maxdepth 1 -type f \( -name '*.zip' -o -name '*.mitcad' \) 2> /dev/null)" ]; then
  ui_fail "the test files' folder of the report holds neither the archive 2e30881e nor the design 1738036a"
fi
if [ -z "$design" ]; then
  echo "skipped: the reported design of the private test files is not here (MITCAD_MITCAD_REPORTED/cloud-2355)"
  exit 77
fi
cp "$design" "$work/reported.mitcad"

# What the note may read: no English letter in it.
note='[^A-Za-z]+'
if [ "${MITCAD_UNTRANSLATED_ALLOWED:-}" = 1 ]; then
  note="($note|a rounding closes up at this wall thickness, which is not less than its radius; the inside of the wall meets in an edge there)"
fi
export MITCAD_TEST_NOTE=$note
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60
export MITCAD_TEST_INPUT=$here/ui-scripts/shell-note-language-reported.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --language=ja --open "$work/reported.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.1
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the Shell note driver timed out'
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
# The panel's box as it was shown: the warning's icon and word, the note (a
# line under it, if any, ends the captured line before the widget's name).
panel=$(grep -a '^TestDriver: captured panel_note = ' "$UI_LOG" | tail -n 1)
grep -qaE -- "^TestDriver: captured panel_note = [^A-Za-z]*警告: $note( [(]commandMessage[.]plainText[)])?\$" <<< "$panel" ||
  ui_fail "the Shell panel's note is not wholly in Japanese: '$panel'"
ui_expect_log 'TestDriver: done' 'the note wholly in Japanese on the badge, the Timeline and the Shell panel'
ui_finish 'UI Shell note in Japanese'
