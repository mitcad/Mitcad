#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandSession.cpp app/framework/DocumentSession.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/commands/FilletCommands.cpp
# check-all sources: core/ffi-kernel/src/kernel/abandon.rs core/ffi-kernel/src/kernel/cancel.rs core/ffi-kernel/src/kernel/mod.rs
# check-all sources: tools/ui-scripts/fillet-preview-kernel-hang.mitcad-ui tools/ui-scripts/fillet-wheel-busy.json
# check-all sources: tools/cli
# Esc and the panel's Cancel during a Fillet preview whose geometry kernel
# call does not return (mitcad#3813, a follow-up of mitcad#3708) through the
# real UI, the input script
# tools/ui-scripts/fillet-preview-kernel-hang.mitcad-ui on a cylinder that
# mitcad-cli makes (tools/ui-scripts/fillet-wheel-busy.json). The app runs
# with MITCAD_TEST_KERNEL_HANG=60 (core/ffi-kernel/src/kernel/abandon.rs): every
# fillet's kernel call first waits a minute deaf to any cancel. Each
# preview stops within seconds of the Esc or the Cancel, the command ends,
# and the design is as it was.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-fillet-preview-kernel-hang-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-fillet-preview-kernel-hang.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/fillet-wheel-busy.json" --save "$work/fillet-preview-kernel-hang.mitcad" || exit 1
# (Set after the design is made: only the app's fillets hang.)
export MITCAD_TEST_WORK=$work MITCAD_TEST_KERNEL_HANG=60
export MITCAD_TEST_INPUT=$here/ui-scripts/fillet-preview-kernel-hang.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/fillet-preview-kernel-hang.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'fillet preview kernel hang driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Computing preview cancelled after ' 'Esc and Cancel stop the Fillet preview inside the kernel call'
ui_expect_log 'Command Fillet cancelled' 'Esc and Cancel end the Fillet command'
ui_expect_log 'TestDriver: done' 'Cancel during a Fillet preview whose kernel call does not return'
ui_finish 'UI Cancel during a Fillet preview whose kernel call does not return'
