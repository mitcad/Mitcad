#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Ordinary macOS merge/release checks through the profiling test runner.
# Usage: tools/test-macos.sh --build build/macos-release [-R REGEX ...]
# The runner leaves out the ctests labelled extra-slow unless given
# --extra-slow or --only-extra-slow (mitcad#5264).
set -euo pipefail
build=""
mode=--schedule
defaults=(--memory-budget free --corpus-children)
args=("$@")
while [ "$#" -gt 0 ]; do
  case $1 in
    --build) build=${2:?--build needs a directory}; shift ;;
    --measure) mode=--measure; defaults=(-j 1 --memory-budget 85%) ;;
  esac
  shift
done
[ -n "$build" ] || { echo 'test-macos: --build DIR is required' >&2; exit 2; }
runner=$build/core/mitcad-testrun
[ -x "$runner" ] || { echo "test-macos: build $runner first" >&2; exit 2; }
# Aqua GUI tests hold macos_desktop: one GUI at a time, while independent
# tests may overlap. The shell harness also locks across separate runs.
# Schedule mode uses the runner's history-based concurrency ceiling and
# available memory less its desktop reserve, re-read before each start.
# Measure mode defaults to one test at a time and records only.
# macOS rusage records CPU and the largest process's RSS, without a hard
# per-test memory limit. Profiles live outside the disposable build tree.
# Desktop-launched supervisors can pass their macOS privacy identity to
# subprocesses. Run the same tests as an Aqua login job when requested.
command=("$runner" "$mode" "${defaults[@]}" --cpu-gate 0.9
  --sensitive 'app.ui-*' --sensitive-max 1 --sensitive-load 0.7
  --limit-factor 0 "${args[@]}")
if [ "${MITCAD_TEST_MACOS_AQUA:-0}" = 1 ]; then
  tools=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
  exec python3 -I "$tools/dev-env/macos-aqua-test-job.py" "${command[@]}"
fi
exec "${command[@]}"
