#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowPrintAppearance.cpp app/commands/PrintAppearanceView.cpp app/print/MakeBodyCard.cpp
# check-all sources: core/model/src/exchange/print_textures.rs core/model-leaves/src/mesh_tools/relief.rs
# check-all sources: core/model/src/document/print_appearance.rs core/model-api/src/print_appearances.rs
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/print-appearance.mitcad-ui tools/ui-scripts/print-appearance.json
# The Print Appearance card (mitcad#6169) through the real UI, the steps
# tools/ui-scripts/print-appearance.mitcad-ui on the design mitcad-cli makes
# (tools/ui-scripts/print-appearance.json), in the Floating layout on the
# light theme and the Docked one on the dark theme: a body picked, one face
# clicked off, Exclude and the depth changed, OK, the card opened again with
# the values, undo. The pictures of the card and of the relief go with the
# work folder, unless UI_PICTURES names a folder that keeps them and each
# run's log: tools/ui-print-appearance-look.sh does so, for a person's look
# at all four variants.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-print-appearance-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-print-appearance.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
pictures=${UI_PICTURES:-$work/pictures}
mkdir -p "$pictures"
pictures=$(cd "$pictures" && pwd)
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/print-appearance.mitcad-ui
"$cli" run "$here/ui-scripts/print-appearance.json" --save "$work/plate.mitcad" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail "mitcad-cli"
}
ui_start_display

for variant in ${UI_VARIANTS:-floating-light docked-dark}; do
  layout=${variant%-*}
  echo "--- $variant"
  mkdir -p "$UI_CONFIG/Mitcad"
  printf '[appearance]\ntheme=%s\n\n' "${variant#*-}" > "$UI_CONFIG/Mitcad/Mitcad.conf"
  # A copy each: the run leaves the design changed and unsaved.
  cp -f "$work/plate.mitcad" "$work/plate-$variant.mitcad"
  export MITCAD_TEST_PICTURE=$pictures/$variant
  ui_start_app --ui=qt --no-mcp --chrome="$layout" --open "$work/plate-$variant.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the Print Appearance driver timed out ($variant)"
  wait "$UI_RUNNER" || ui_fail "the Print Appearance driver failed ($variant): $(grep -E 'TestDriver' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  ui_expect_log 'Print appearance: depth 0.8 mm, detail 0.4 mm, F1.b0 all but 1 face(s)' "the setting on the body ($variant)"
  ui_expect_log 'Command Print Appearance cancelled' "opened again with its values and canceled ($variant)"
  ui_expect_log 'TestDriver: done' "the picks, the depth, Exclude and undo ($variant)"
  [ -z "${UI_PICTURES:-}" ] || cp -f "$UI_LOG" "$pictures/$variant.log"
done
ui_finish "UI Print Appearance${UI_PICTURES:+ (pictures in $pictures)}"
