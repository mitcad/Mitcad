# SPDX-License-Identifier: MIT
# Runs one case of OCCT's tests for draw_cases.py's `occt`, with OCCT's own
# _run_test (its group's and grid's `begin` and `end` around it), in a
# DRAWEXE of its own per case.
fconfigure stdout -buffering line
# DRAWEXE in batch mode has no windows and lacks the commands of its views,
# until the first plugin with shapes adds them after all (Draw::Commands, called
# by DBRep): `view` then fails without a display. The cases call them for the
# pictures of a report; here they do nothing. TOPTEST, which every group's
# `begin` loads, comes first: a command is added once, so these stay.
pload TOPTEST
foreach mitcad_draw_name {
  view delete fit 2dfit zoom 2dzoom wzoom wclick color hcolor grid dflush dtext dfont hardcopy xwd
  mu md 2dmu 2dmd u d l r pu pd pl pr 2dpu 2dpd 2dpl 2dpr fu fd focal ptv dptv
} {
  proc $mitcad_draw_name args {}
}
unset mitcad_draw_name
proc checkview args { puts "checkview: no picture in batch mode" }

set imagedir $env(MITCAD_DRAW_FILES)
set test_image $env(MITCAD_DRAW_CASE)
_run_test $env(MITCAD_DRAW_TESTS) $env(MITCAD_DRAW_GROUP) $env(MITCAD_DRAW_GRID) $env(MITCAD_DRAW_SCRIPT) t
flush stdout
exit 0
