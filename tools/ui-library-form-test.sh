#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/library/ComponentForm.cpp app/library/EditOptionsPanel.cpp app/files/LibraryDialogs.cpp
# check-all sources: app/library/PlacingOptions.cpp app/commands/MountCommands.cpp
# check-all sources: app/commands/EditOptionsCommand.cpp app/MainWindowComponentOptions.cpp
# check-all sources: app/files/MainWindowLibraries.cpp app/forms/ParameterForm.cpp app/forms/FormData.cpp
# check-all sources: app/browser/BrowserController.cpp app/framework/TestDriver.cpp core/vcs/src/library tools/cli
# check-all sources: tools/ui-scripts/library-form.mitcad-ui tools/ui-scripts/library-form.json
# check-all sources: tools/ui-scripts/library-form-cable-box.json
# check-all sources: core/model/src/document/component_options.rs core/model/src/document/replace_component.rs
# The form of a configurable library design in Place Component, where Insert
# from Library leads (mitcad#6923), and in Edit Options (mitcad#2691, docs/parameter-forms.md places 2 and 3) through the
# real UI, the shared input script tools/ui-scripts/library-form.mitcad-ui
# (also run by tools/ui-macos-library-form-test.sh), with a library of one
# synthetic cable box made here (mitcad-cli) and fetched from a local git
# repository: the form on the card and not in the window, Length typed and placed,
# the same values inserted again reusing the component, Edit Options
# changing one occurrence only, and a box placed unchanged named after its
# length by each Edit Options (mitcad#7601).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-library-form-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-library-form.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_LIBRARIES_DIR=$work/cache
lib=$work/test-forms
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }

# The library: the cable box with its form, tagged and fetched.
"$cli" library init "$lib" --id test-forms --name "Test forms" --license MIT > /dev/null || ui_fail 'library init'
"$cli" run "$here/ui-scripts/library-form-cable-box.json" --save "$work/cable-box.mitcad" \
  > "$work/cable-box.log" 2>&1 || { cat "$work/cable-box.log"; ui_fail 'mitcad-cli: the cable box'; }
"$cli" library add "$lib" "$work/cable-box.mitcad" --id cable-box --name "Cable box" --designation "Cable box {Length}" \
  --category boxes > /dev/null || ui_fail 'library add cable-box'
g "$lib" add -A
g "$lib" commit -q -m 'Test design'
g "$lib" tag v1.0.0
"$cli" library fetch "$lib" --libraries "$MITCAD_LIBRARIES_DIR" > /dev/null || ui_fail 'library fetch'
"$cli" run "$here/ui-scripts/library-form.json" --save "$work/library-form.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/library-form.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/library-form.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the library form driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the library form driver failed'; exit 1; }
ui_expect_log 'Placing options form of test-forms/cable-box' 'Place Component shows the form'
ui_expect_log 'Placing options tried: Length = 150 mm (no row)' 'Length typed is tried in the form'
ui_expect_log 'with options Length = 150 mm (no row)' 'inserted with the form values'
ui_expect_log ': reused' 'the same values again reuse the component'
ui_expect_log 'Edit Options scope: only ' 'Edit Options offers the scope of two occurrences'
ui_expect_log 'TestDriver: done' 'the form inserted, reused and changed one occurrence in one undo step each'
ui_finish 'UI Insert from Library form'
