# SPDX-License-Identifier: MIT
# Lofts along a center line between their sections, and sweeps of a profile that
# leans to the path, that fold in a bend in the default frame (mitcad#7069): a
# sound solid built with a warning, one that the kernel's check calls invalid or
# does not make refused; clear of the fold as before. The trace says what the
# search for folds found in the sweeps.
target_sources(test_geometry_base PRIVATE tests/test_default_frame_folds.cpp)
add_test(NAME geometry.default_frame_folds COMMAND test_geometry_base default_frame_folds)
set_tests_properties(geometry.default_frame_folds PROPERTIES TIMEOUT 300
  ENVIRONMENT "MITCAD_TRACE_PIPE_FOLDS=1")
