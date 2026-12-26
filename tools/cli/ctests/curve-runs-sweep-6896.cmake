# SPDX-License-Identifier: MIT
# A Sweep of a circle round one loop of an Intersection Curve in two, the
# one a keep point keeps, with the real kernel (mitcad#6896).
# cli.curve_runs_sweep_6896: along both loops refused in words, then round
# the loop in one piece. cli.curve_runs_sweep_seam_6896: round the loop in
# two pieces. The pipes round the same loops are in curve-runs-6788.cmake.
foreach(runs IN ITEMS curve_runs_sweep_6896 curve_runs_sweep_seam_6896)
  add_test(NAME cli.${runs}
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/${runs}.json")
endforeach()
# What each try of the sweep gave, in the log.
set_tests_properties(cli.curve_runs_sweep_6896 cli.curve_runs_sweep_seam_6896 PROPERTIES
  ENVIRONMENT "MITCAD_TRACE_PIPE_CORNERS=1;MITCAD_TRACE_PIPE_FOLDS=1")
