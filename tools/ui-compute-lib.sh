# SPDX-License-Identifier: MIT
# What the UI tests of background computation share:
# tools/ui-compute-test.sh and tools/ui-compute-kernel-test.sh; each declares
# this file in its "check-all sources" lines. Sourced after ui-test-lib.sh.

# wait_cursor_balanced description: in this run's log, every "Wait cursor
# on: <job> (depth N)" has its "Wait cursor off: <job> (depth N)" after it,
# no wait cursor was left on, and the idle check after them found none
# (mitcad#268).
wait_cursor_balanced() {
  local unbalanced
  grep -q '^Wait cursor on: ' "$UI_LOG" || ui_fail "$1: no wait cursor logged"
  unbalanced=$(awk '
    /^Wait cursor on: / { key = substr($0, 17); open[key]++ }
    /^Wait cursor off: / { key = substr($0, 18); if (--open[key] < 0) { print "off before on: " key; exit } }
    END { for (key in open) if (open[key] != 0) print open[key] " unbalanced: " key }' "$UI_LOG")
  [ -z "$unbalanced" ] || ui_fail "$1: $unbalanced"
  grep -q "Wait cursor left on after" "$UI_LOG" && ui_fail "$1: $(grep "Wait cursor left on after" "$UI_LOG" | head -1)"
  local idle=""
  for _ in $(seq 1 15); do
    idle=$(awk '/^Wait cursor off: / { seen = 0 } /^Wait cursor at idle: none set$/ { seen = 1 } END { print seen + 0 }' "$UI_LOG")
    [ "$idle" = 1 ] && break
    sleep 0.2
  done
  [ "$idle" = 1 ] || ui_fail "$1: no idle check found the cursor gone after the last wait"
  echo "ok   $1: $(grep -c '^Wait cursor on: ' "$UI_LOG") wait cursors, each restored once"
}

# no_new "text" description: the text was not logged since the mark.
no_new() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF -- "$1" && ui_fail "$2"
  echo "ok   $2"
}
