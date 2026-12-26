# SPDX-License-Identifier: MIT
# An Intersection Curve in several separate runs with the real kernel
# (mitcad#6788, GitHub mitcad/Mitcad#1950). cli.curve_runs_6788: the
# report's tube through a tube (two closed loops), Trim by every run and by
# the run a keep point keeps, a pipe along both refused in words.
# cli.curve_runs_pipe_6788 and cli.curve_runs_pipe_seam_6788: a pipe round
# the loop a keep point keeps, away from the big tube's seam (one piece)
# and across it (two pieces, solid and hollow).
# cli.curve_runs_plane_6788: a plane lengthwise through a tube (two lines).
# A circle projected through both sides of a cylinder is in
# cli.projected_curve_4962.
foreach(runs IN ITEMS curve_runs_6788 curve_runs_pipe_6788 curve_runs_pipe_seam_6788 curve_runs_plane_6788)
  add_test(NAME cli.${runs}
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/${runs}.json")
endforeach()
# What each try of the pipe gave, in the log.
set_tests_properties(cli.curve_runs_pipe_6788 cli.curve_runs_pipe_seam_6788 PROPERTIES
  ENVIRONMENT "MITCAD_TRACE_PIPE_CORNERS=1;MITCAD_TRACE_PIPE_FOLDS=1")
