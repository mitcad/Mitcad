# SPDX-License-Identifier: MIT
# Lofts along a center line in a frame of their own, and sweeps along a tight
# spline, an ellipse or a helix, whose section folds in a bend (mitcad#7065): a
# sound solid with a warning or refused; clear of the center as before. The trace says what the search for
# folds found.
target_sources(test_geometry_base PRIVATE tests/test_framed_loft_folds.cpp)
add_test(NAME geometry.framed_loft_folds COMMAND test_geometry_base framed_loft_folds)
set_tests_properties(geometry.framed_loft_folds PROPERTIES TIMEOUT 300
  ENVIRONMENT "MITCAD_TRACE_PIPE_FOLDS=1")
