# SPDX-License-Identifier: MIT
# What the UI tests of the wheel zoom's glide on a dense design share
# (mitcad#3487): tools/ui-wheel-zoom-glide-test.sh (a made design) and
# tools/ui-wheel-zoom-glide-reported-test.sh (the reported one); each
# declares this file in its "check-all sources" lines. Sourced after
# ui-test-lib.sh, called with the display started; `here` is the tools
# folder.

# glide_on_dense_design DESIGN: wheel-zoom-glide-dense.mitcad-ui on the
# design, with the glide's own clock and reduced motion off.
glide_on_dense_design() {
  local script=wheel-zoom-glide-dense
  export MITCAD_REDUCED_MOTION=0
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script.mitcad-ui
  unset MITCAD_TEST_WHEEL_GLIDE_FRAME_MS
  echo "=== $script"
  # ui_start_app starts the application's log afresh: this run's lines are
  # all of it (no mark from the runs before).
  UI_WINDOW_WAIT=180 ui_start_app --ui=qt --no-mcp --open "$1"
  for _ in $(seq 1 3000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$script: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { grep -E 'TestDriver|View wheel' "$UI_LOG" | tail -20 >&2; ui_fail "$script: the driver failed"; exit 1; }
  UI_RUNNER=""
  # The glides' frames on the dense design, for the record (none asserted:
  # they follow how slowly the machine draws).
  grep -E '^View wheel zoom glided: ' "$UI_LOG" | sed 's/^/     /'
  ui_expect_log 'TestDriver: done' "$script: the same zooms, the cursor's point kept, the reversal undone"
}
