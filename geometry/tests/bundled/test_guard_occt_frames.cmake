# SPDX-License-Identifier: MIT
# Crashes inside OCCT's frames under an operation, as in a distance between
# two bodies: the operation's error, and the process goes on (mitcad#4095);
# broken spline definitions refused in words before the distance reads them.
target_sources(test_geometry_base PRIVATE tests/test_guard_occt_frames.cpp)
add_test(NAME geometry.guard_occt_frames_broken_spline COMMAND test_geometry_base guard_occt_frames broken-spline)
set_tests_properties(geometry.guard_occt_frames_broken_spline PROPERTIES
  PASS_REGULAR_EXPRESSION "refused: the distance cannot be measured: an edge's curve has a control point that is not finite.*valid: accepted.*refusals missing: 0")
# The recovery of Linux and macOS (guard.cpp; Windows' own is tested by
# geometry.guard_fault_*).
if(NOT WIN32)
  add_test(NAME geometry.guard_occt_frames_distance COMMAND test_geometry_base guard_occt_frames distance)
  set_tests_properties(geometry.guard_occt_frames_distance PROPERTIES
    PASS_REGULAR_EXPRESSION "error: distance between: SIGSEGV.*next distance: 10\\.000")
  foreach(mode noexcept abort)
    add_test(NAME geometry.guard_occt_frames_${mode} COMMAND test_geometry_base guard_occt_frames ${mode})
    set_tests_properties(geometry.guard_occt_frames_${mode} PROPERTIES
      PASS_REGULAR_EXPRESSION "error: probe: SIGSEGV.*next operation: done")
  endforeach()
endif()
