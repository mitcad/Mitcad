#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/f3d-package-memory-desktop.sh app/files core/import-replay core/import-base/src/memory_guard.rs
# check-all sources: core/ffi-imports/src/f3d_import.rs core/ffi-imports/src/f3d_references.rs core/tests/test_exchange.cpp
# The desktop diagnosis script of a large .f3z package
# (tools/f3d-package-memory-desktop.sh, mitcad#5976) on a small one
# (mitcad#6684): its real package takes hours and up to 20 GB, so a dialog
# it does not answer or a line it does not know would show only there.
#
# test_exchange writes the synthetic package (--write-f3d-package: an
# assembly of two documents), and MITCAD_TEST_IMPORT_QUESTION makes each
# import ask about its bodies, as a real retry does partway through. Then
# the script goes both ways, one start of the application each:
#   1. File > Open: the question answered Keep, the design open with its two
#      bodies.
#   2. File > Import into the demo design: Where to Import answered Into
#      This Design, the question answered Keep, the package in as a
#      component.
# For each it says the peak memory with its phase, and the import process's
# own: one try, no retry, its peak and phase.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-package-memory-desktop-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
export UI_APP=${UI_APP:-$root/build/dev/app/mitcad}
test_exchange=${UI_TEST_EXCHANGE:-$(cd "$(dirname "$UI_APP")/.." && pwd)/core/test_exchange}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-package-memory-desktop.XXXXXX") || exit 1
trap 'rm -rf -- "${work:?}"' EXIT
"$test_exchange" --write-f3d-package "$work" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log"; echo "FAIL: test_exchange: the test package"; exit 1; }

F3D_PACKAGE=$work/Package.f3z F3D_DESKTOP_WORK=$work DESKTOP_WAIT=120 DESKTOP_SAMPLE=2 \
  MITCAD_TEST_IMPORT_QUESTION=1 "$here/f3d-package-memory-desktop.sh" both 2>&1 | tee "$work/output.txt"
status=${PIPESTATUS[0]}
[ "$status" = 0 ] || { echo "FAIL: the diagnosis script ended with $status"; exit 1; }

# expect pattern what: a line of the script's output.
expect() {
  grep -qE -- "$1" "$work/output.txt" || { echo "FAIL: $2: no line '$1' in the output above"; exit 1; }
  echo "ok   $2"
}
for way in open import; do
  expect "^note $way: answered Keep: Import of Package\.f3z asks: " "$way: the import's question answered"
  expect "^note $way: [0-9]+ s; peak [0-9.]+ GiB .* while the log said: (Import|Computing) " \
    "$way: the peak memory with the phase the application logged"
  expect "^note $way: the import process: 1 tries, 0 retries; Import run of Package\.f3z: peak memory [0-9.]+ [MG]iB resident at .* in " \
    "$way: the import process's tries, peak and phase"
done
expect '^note import: Where to Import answered Into This Design' "import: Where to Import answered"
expect '^note open: Imported Package\.f3z: 2 bodies' "open: the design open with its bodies"
expect '^note import: Imported Package\.f3z into this design as component ' "import: the package in as a component"
expect '^ok   each way ended by itself' "both ways ended by themselves"
echo "PASS: UI package memory desktop test"
