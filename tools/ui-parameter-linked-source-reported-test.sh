#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParameterColumns.cpp app/browser/ParameterColumns.hpp
# check-all sources: core/model/src/document/link_parameter_names.rs core/model/src/document/link_references.rs
# check-all sources: core/model/src/document/components.rs core/model/src/assembly.rs core/model-api/src/lib.rs
# check-all sources: tools/ui-scripts/parameter-linked-source-reported.mitcad-ui
# check-all sources: app/framework/ParameterField.cpp app/framework/ParameterField.hpp app/framework/ParameterSuggest.cpp app/framework/ParameterSuggest.hpp
# Edit Parameters names the linked design's parameter beside a driven
# dimension of a linked projection (mitcad#5756) on the reporter's project
# of MitCad Cloud report 2206, when the private test files have it
# (MITCAD_MITCAD_REPORTED, cloud-2206/, the reporter's archive; never
# committed; the archive and its part found by their content ids, the test
# skipped without the folder and failed when the folder has neither): the
# part opened from the unpacked project, in the floating and the docked
# layout, shows the common diameter beside d1 and d4 and nothing beside the
# other rows, and the formula of d3 typed in its cell lists d1 and d4 with
# the common diameter beside their names (mitcad#5898). The model's side:
# core/model-tests/files-designs/src/
# linked_source_parameters_reported_5756_tests.rs (this project) and
# core/model-tests/links/src/skeleton_links_3537_tests.rs (renames, Update
# Link, reopening, Projection Link off and on, a lost circle, undo).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-parameter-linked-source-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-parameter-linked-source-reported.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

# unpack DIR: the reporter's archive (b23338f9) unpacked into DIR; its part
# (f073f544) printed, or nothing.
reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/cloud-2206"
unpack() {
  local dir=$1 candidate
  mkdir -p "$dir"
  for candidate in "$reported"/*.zip; do
    if [ -f "$candidate" ] && [ "$(content_id "$candidate")" = b23338f9 ]; then
      (cd "$dir" && cmake -E tar xf "$candidate") || ui_fail 'the reported archive was not unpacked'
      break
    fi
  done
  while IFS= read -r candidate; do
    [ "$(content_id "$candidate")" = f073f544 ] && { echo "$candidate"; return; }
  done < <(find "$dir" -name '*.mitcad' 2> /dev/null | sort)
}

part=$(unpack "$work/floating")
# The test files have the report's folder: a part not found there is a
# failure, not a skip, so the test cannot pass unseen when the filed
# archive is renamed or replaced.
if [ -z "$part" ] && [ -n "$(find "$reported" -maxdepth 1 -type f -name '*.zip' 2> /dev/null)" ]; then
  ui_fail "the test files' folder of the report holds no archive b23338f9 with the part f073f544"
fi
if [ -z "$part" ]; then
  echo "skip the reported project of the private test files (MITCAD_MITCAD_REPORTED/cloud-2206)"
  echo "PASS: Edit Parameters names the linked parameter in the reported project (skipped)"
  exit 0
fi
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/parameter-linked-source-reported.mitcad-ui
ui_start_display

# names NAME DESIGN [app arguments]: the script's steps in one layout, on a
# project unpacked for it.
names() {
  local name=$1 design=$2
  shift 2
  echo "=== Linked parameter names, $name"
  ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs "$@" --open "$design"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the linked parameter driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$name: the linked parameter driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Parameters tab shown: Model Parameters' "$name: Model Parameters shown"
  ui_expect_log 'TestDriver: quit' "$name: d1 and d4 name the common diameter, the other rows nothing"
}

names "Floating" "$part" --chrome=floating
names "Docked" "$(unpack "$work/docked")" --chrome=docked
ui_finish 'UI Edit Parameters: the linked parameter beside a driven dimension (reported project)'
