#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/HoleCommands.cpp app/framework/ModelMessages.cpp app/framework/ModelMessageTemplates.cpp
# check-all sources: app/framework/CommandPanel.cpp app/browser/DocumentSnapshot.cpp app/translations/model_zh_CN.ts
# check-all sources: core/model/src/features/thread core/model-api/src/lib.rs tools/cli
# check-all sources: tools/ui-scripts/thread-fit-language.mitcad-ui tools/ui-scripts/thread-fit-language.json
# A thread that does not fit its shaft, said whole in Simplified Chinese
# (mitcad#7742, a report with an English warning in the Chinese Thread
# panel) through the real UI: the shared input script
# tools/ui-scripts/thread-fit-language.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/thread-fit-language.json). The panel's message, the
# saved feature's warning and the note of a fitted shaft, Floating and Docked.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-thread-fit-language-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-thread-fit-language.XXXXXX")
trap ui_cleanup EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/thread-fit-language.mitcad-ui
"$cli" run "$here/ui-scripts/thread-fit-language.json" --save "$work/thread-fit-language.mitcad" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli: the design'
}
ui_start_display

# check_shown variable text: the panel's message captured under the variable
# ends with the text, so nothing follows it.
check_shown() {
  local shown
  shown=$(grep -a "^TestDriver: captured $1 = " "$UI_LOG" | tail -n 1)
  shown=${shown#*" = "}
  shown=${shown%" (commandMessage.plainText)"}
  case $shown in
    *"$2") echo "ok   $layout: the panel's message ($1)" ;;
    *) ui_fail "$layout: the panel's message ($1) is '$shown', expected '$2'" ;;
  esac
}

larger='警告: M6x1 (Ø6 mm)，所在面 (Ø8 mm)：面的直径比螺纹大径大 2 mm'
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --language=zh_CN --open "$work/thread-fit-language.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: the thread's fit warnings and note in Chinese"
  check_shown byhand "${larger}；必须手动修改该轴（Sketch1 的尺寸均未设定该面的直径）"
  check_shown fixable "$larger"
done
ui_finish "UI Thread panel's fit warnings in Simplified Chinese"
