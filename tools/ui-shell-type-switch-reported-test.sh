#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandSession.cpp app/framework/DocumentSession.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/commands/FaceCommands.cpp
# check-all sources: geometry/src/faceops.cpp geometry/src/shell_cavity.cpp tools/cli
# check-all sources: tools/ui-scripts/shell-type-switch-reported.mitcad-ui
# Shell Type switched from Sharp to Rounded while the Sharp preview computes
# (mitcad#7287), on the reported design of MitCad Cloud report #2563 when the
# private test files have it (MITCAD_MITCAD_REPORTED, cloud-2563/; never
# committed; its archive and design found by their content ids, the test
# skipped without them): the Sharp preview is cancelled, the Rounded one
# builds and OK makes it; Undo gives the body back; switched again and
# cancelled with Esc, the design is as it was (the input script
# tools/ui-scripts/shell-type-switch-reported.mitcad-ui). The bodies
# themselves are checked by cli.shell_mirrored_dome_reported.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-shell-type-switch-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

archive=""
for candidate in "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/cloud-2563/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = b784fcc2 ] && { archive=$candidate; break; }
done
if [ -z "$archive" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/cloud-2563)"
  echo "PASS: UI Shell Type switched while the preview computes (skipped)"
  exit 0
fi

mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-shell-type-switch-reported.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
mkdir -p "$work/reported"
(cd "$work/reported" && cmake -E tar xf "$archive") || ui_fail 'the reported archive was not unpacked'
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 43533003 ] && { design=$candidate; break; }
done < <(find "$work/reported" -name '*.mitcad' | sort)
[ -n "$design" ] || { ui_fail 'the reported archive holds no design 43533003'; exit 1; }
cp "$design" "$work/shell-type-switch.mitcad"

# The body's volume and the shell's (tools/cli/shell-mirrored-dome-reported-test.py).
export MITCAD_TEST_BODY=365973.305 MITCAD_TEST_WALL=45010.576
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/shell-type-switch-reported.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/shell-type-switch.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the Shell Type driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Shell: Shell Type = Rounded' 'Shell Type is switched while the Sharp preview computes'
ui_expect_log 'Computing preview cancelled after ' 'the Sharp preview is cancelled'
ui_expect_log 'Added shell removing 1 face' 'the Rounded shell previews and OK makes it'
ui_expect_log 'Command Shell cancelled' 'Esc stops the Rounded preview'
ui_expect_log 'TestDriver: done' 'every step ran'
# The previews' own times, for the check's log.
grep -E '^Computing preview (done|cancelled) ' "$UI_LOG" | sed 's/^/note: /'
ui_finish 'UI Shell Type switched while the preview computes'
