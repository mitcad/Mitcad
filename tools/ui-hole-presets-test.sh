#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/HoleCommands.cpp app/commands/HoleSizes.cpp app/commands/HoleSizes.hpp
# check-all sources: app/commands/HolePresets.cpp app/commands/HolePresets.hpp app/framework/NoteRow.cpp
# check-all sources: core/model-leaves/data/hole_sizes.json core/model-leaves/src/features/hole_sizes.rs
# check-all sources: core/model/src/features/hole.rs core/model-api/src/hole_sizes.rs tools/cli app/OcctViewer.cpp
# check-all sources: tools/ui-scripts/hole-presets-a.mitcad-ui tools/ui-scripts/hole-presets-a.json
# check-all sources: tools/ui-scripts/hole-presets-b.mitcad-ui tools/ui-scripts/hole-presets-b.json
# Heat-set insert holes and user presets of the Hole panel (mitcad#3865)
# through the real UI, in two runs of the app that share one user profile:
# the first (Floating layout, tools/ui-scripts/hole-presets-a.mitcad-ui on
# hole-presets-a.json) previews an insert hole at every size of the series
# (M2 to M10, 1/4 and 3/8) with its fits, saves two presets, applies one
# (the face picked stays) and adds the hole, opens it again for editing,
# and renames a preset in a narrow window; the second (Docked, after the
# restart, tools/ui-scripts/hole-presets-b.mitcad-ui on hole-presets-b.json)
# finds both presets in another design, applies and deletes them at normal
# and narrow widths, and opens an insert hole saved before the fits with
# its own values. The settings file must hold no preset at the end.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-hole-presets-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-hole-presets.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/hole-presets-a.json" --save "$work/hole-presets-a.mitcad" || exit 1
"$cli" run "$here/ui-scripts/hole-presets-b.json" --save "$work/hole-presets-b.mitcad" || exit 1
ui_start_display

# One run of the app on a design with an input script; ends when the
# script is done.
run_script() {
  local script=$1 design=$2
  shift 2
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/$design"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "hole presets driver timed out in $script"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'TestDriver: done' "$script ran to its end"
  UI_RUNNER=""
}

# In the Docked twin too: its pass applies and deletes the presets that this one
# saved in the user's profile (mitcad#7779).
run_script hole-presets-a.mitcad-ui hole-presets-a.mitcad --chrome=floating
ui_expect_log 'Hole preset saved: Printed M3' 'a heat-set insert preset saved'
ui_expect_log 'Hole preset renamed: Clearance M6 to Screw M6' 'a preset renamed'
# The presets are in the user's profile, for the next start.
grep -q 'Printed M3' "$UI_CONFIG/Mitcad/Mitcad.conf" || { ui_fail 'the presets were not kept in the profile'; exit 1; }
if ui_layout_part docked; then
  run_script hole-presets-b.mitcad-ui hole-presets-b.mitcad --chrome=docked
  ui_expect_log 'Hole preset Printed M3 applied' 'a preset applied in another design after a restart'
  ui_expect_log 'Hole preset deleted: Printed M3' 'the presets deleted'
  if grep -q 'Printed M3\|Screw M6' "$UI_CONFIG/Mitcad/Mitcad.conf"; then
    ui_fail 'a deleted preset is still in the profile'
    exit 1
  fi
fi
ui_finish 'UI heat-set insert holes and Hole user presets'
