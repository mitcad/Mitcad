#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: core/model/src/features/combine.rs app/commands/MoveCommands.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/ModelMessages.cpp app/framework/ModelMessageTemplates.cpp
# check-all sources: app/translations/model_es.ts
# check-all sources: tools/ui-scripts/combine-intersect-surface-reported.mitcad-ui
# Combine > Intersect of a solid and a surface body (mitcad#7493) on the
# design of MitCad Cloud report 2645, when the private test files have it
# (MITCAD_MITCAD_REPORTED, cloud-2645/; never committed; the design, or the
# archive that holds it, found by its content id; without the folder the
# test exits 77, skipped, and it fails when the folder has neither): the
# panel said that the bodies do not intersect. Now it names the surface body
# and says that it has no volume, whichever of the two is the target, with
# Keep Tools off and on. The steps are
# tools/ui-scripts/combine-intersect-surface-reported.mitcad-ui, run in
# Spanish, the reporter's language, and in English, in the Floating layout
# and, as ui-combine-intersect-surface-reported-docked, in the Docked one.
#
# With MITCAD_UNTRANSLATED_ALLOWED=1 (a bundle checked before its texts are
# translated) the Spanish panel may give the message whole in English.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-combine-intersect-surface-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-combine-intersect-surface-reported.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

# The design: filed as it is (83e52894), or in the report's archive (fa3ac3a6).
reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/cloud-2645"
mkdir -p "$work/unpacked"
for candidate in "$reported"/*.zip; do
  if [ -f "$candidate" ] && [ "$(content_id "$candidate")" = fa3ac3a6 ]; then
    (cd "$work/unpacked" && cmake -E tar xf "$candidate") || ui_fail 'the reported archive was not unpacked'
    break
  fi
done
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 83e52894 ] && { design=$candidate; break; }
done < <(find "$work/unpacked" "$reported" -name '*.mitcad' 2> /dev/null | sort)
if [ -z "$design" ] && [ -n "$(find "$reported" -maxdepth 1 -type f \( -name '*.zip' -o -name '*.mitcad' \) 2> /dev/null)" ]; then
  ui_fail "the test files' folder of the report holds neither the archive fa3ac3a6 nor the design 83e52894"
fi
if [ -z "$design" ]; then
  echo "skipped: the reported design of the private test files is not here (MITCAD_MITCAD_REPORTED/cloud-2645)"
  exit 77
fi

english='Body1 is a surface body, which has no volume; Intersect needs solid bodies that overlap: '
export MITCAD_TEST_INPUT=$here/ui-scripts/combine-intersect-surface-reported.mitcad-ui
ui_start_display

# check_message variable language: the panel's box as it was shown.
check_message() {
  local shown
  shown=$(grep -a "^TestDriver: captured $1 = " "$UI_LOG" | tail -n 1)
  # The message alone: the variable's name has an English word in it.
  shown=${shown#*" = "}
  case $shown in *Body1*) ;; *) ui_fail "the message does not name the surface body ($1, $2): '$shown'" ;; esac
  case $shown in *Body2*) ui_fail "the message names the solid too ($1, $2): '$shown'" ;; esac
  if [ "$2" = en ] || [ "${MITCAD_UNTRANSLATED_ALLOWED:-}" = 1 ]; then
    case $shown in *"$english"*) return 0 ;; esac
  fi
  [ "$2" = en ] && ui_fail "the message does not say that a surface body has no volume ($1): '$shown'"
  # Translated: none of the English message's words left (whole words: the
  # Spanish "volumen" begins with "volume").
  if grep -qwE 'surface|volume|Intersect|overlap' <<< "$shown"; then
    ui_fail "the message is not wholly in the interface language ($1, $2): '$shown'"
  fi
}

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  for language in es en; do
    cp -f "$design" "$work/reported.mitcad"
    MITCAD_TEST_INTERSECT=Intersect
    [ "$language" = es ] && MITCAD_TEST_INTERSECT=Intersecar
    export MITCAD_TEST_INTERSECT
    ui_start_app --ui=qt --no-mcp --chrome=$layout --language=$language --open "$work/reported.mitcad"
    for _ in $(seq 1 900); do
      kill -0 "$UI_RUNNER" 2> /dev/null || break
      sleep 0.1
    done
    kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the Combine driver timed out ($layout, $language)"
    wait "$UI_RUNNER" ||
      ui_fail "the Combine driver failed ($layout, $language): $(grep -a 'TestDriver' "$UI_LOG" | tail -n 8)"
    UI_RUNNER=""
    ui_expect_log 'TestDriver: done' "both orders explained in the panel ($layout, $language)"
    check_message solid_target "$language"
    check_message surface_target "$language"
  done
done
ui_finish 'UI Combine Intersect of a solid and a surface body on the reported design'
