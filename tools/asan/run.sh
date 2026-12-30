#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Runs a test in a build with AddressSanitizer and gathers the sanitizer's
# reports (mitcad#7809, docs/development.md "A build with AddressSanitizer").
#
#   tools/asan/run.sh <build folder> <command> [arguments...]
#   tools/asan/run.sh build/asan tools/ui-selection-card-esc-test.sh
#   tools/asan/run.sh build/asan ctest --test-dir build/asan --output-on-failure -R '^app[.]unit-2$'
#
# A Linux UI test takes the build's application and mitcad-cli. The program
# goes on after a report, so one run gives them all. Each run has a folder of
# its own, <build folder>/asan-reports/<command>-<time>-<process>: run.log is
# the command's output, report.<program>.<process> what the sanitizer wrote.
# Several runs may go on side by side.
#
# Exit status: 1 when the sanitizer reported something, else the command's
# own; 2 when the run cannot start.
# ASAN_OPTIONS from outside are added after this script's and win.
set -uo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)

if [ $# -lt 2 ]; then
  echo "usage: tools/asan/run.sh <build folder> <command> [arguments...]" >&2
  exit 2
fi
build=$(cd "$1" 2> /dev/null && pwd) || { echo "no build folder $1" >&2; exit 2; }
shift
if ! grep -qiE '^MITCAD_ADDRESS_SANITIZER:[A-Z]+=(ON|1|TRUE|YES)$' "$build/CMakeCache.txt" 2> /dev/null; then
  echo "$build is not configured with -DMITCAD_ADDRESS_SANITIZER=ON" >&2
  exit 2
fi

name=${1##*/}
reports=$build/asan-reports/${name%.sh}-$(date +%Y%m%d-%H%M%S)-$$
mkdir -p "$reports" || exit 2

export UI_APP=$build/app/mitcad UI_CLI=$build/tools/cli/mitcad-cli
# The programs are a few times slower than the ordinary build's.
export UI_WINDOW_WAIT=${UI_WINDOW_WAIT:-120}
options="halt_on_error=0:log_exe_name=1:log_path='$reports/report'"
options+=":suppressions='$root/tools/asan/suppressions.txt'"
export ASAN_OPTIONS=$options${ASAN_OPTIONS:+:$ASAN_OPTIONS}

"$@" 2>&1 | tee "$reports/run.log"
status=${PIPESTATUS[0]}

echo
echo "The command ended with status $status; its log: $reports/run.log"
found=()
for file in "$reports"/report.*; do
  # A file may also hold a warning alone.
  if [ -f "$file" ] && grep -qE 'ERROR: AddressSanitizer|AddressSanitizer: CHECK failed' "$file"; then
    found+=("$file")
  fi
done
if [ ${#found[@]} -eq 0 ]; then
  echo "AddressSanitizer: no report"
  exit "$status"
fi
echo "AddressSanitizer reported, each with how often:"
grep -hE '^SUMMARY: AddressSanitizer|AddressSanitizer: CHECK failed' "${found[@]}" | sort | uniq -c
printf '  %s\n' "${found[@]}"
exit 1
