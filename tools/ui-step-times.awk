# SPDX-License-Identifier: MIT
# Where a UI test's time goes (mitcad#7550), for the log of a passed run too:
# reads the application's log of a run with MITCAD_TEST_STEP_TIMES=1 and
# prints each driver step of 0.1 s or more, in the script's order, then the
# sum of all the steps. A step's time ends where the next step starts, so
# the wait for the work it set going counts to it, as in the slow steps
# (docs/development.md, "Slow steps").
# Usage: awk -f tools/ui-step-times.awk "$UI_LOG"
/^TestDriver: time [0-9.]+ s$/ {
  if (step != "") {
    took = $3 - before
    sum += took
    ++count
    if (took >= 0.1) printf "step time %.2f s: %s\n", took, step
  }
  step = ""
  before = $3
  next
}
/^TestDriver: line [0-9]+: / { step = substr($0, length("TestDriver: ") + 1) }
END { printf "step times: %.2f s in %d steps\n", sum, count }
