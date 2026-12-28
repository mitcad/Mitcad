# SPDX-License-Identifier: MIT
# Sweeps that follow a frame of their own (guide surfaces, the Frenet frame, an
# auxiliary curve, a fixed or constant binormal) past the center of a bend of
# their path (mitcad#7059): from pieces, in one with a warning, or refused; clear of
# the center as before. The trace says what the search for folds found.
target_sources(test_geometry_base PRIVATE tests/test_sweep_framed_folds.cpp)
add_test(NAME geometry.sweep_framed_folds COMMAND test_geometry_base sweep_framed_folds)
set_tests_properties(geometry.sweep_framed_folds PROPERTIES TIMEOUT 300
  ENVIRONMENT "MITCAD_TRACE_PIPE_FOLDS=1")
