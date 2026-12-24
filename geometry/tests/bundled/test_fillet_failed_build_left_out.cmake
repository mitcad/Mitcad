# SPDX-License-Identifier: MIT
# A kernel rounding that failed along its contour, asked for again in the
# same fillet: left out, the result and the error as when it is made again
# (mitcad#6069, mitcad#6179). Each try is traced, so that a failure's log
# says how the kernel's builds ended.
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_failed_build_left_out.cpp)
add_test(NAME geometry.fillet_failed_build_left_out COMMAND test_geometry_fillet_f_n fillet_failed_build_left_out)
set_tests_properties(geometry.fillet_failed_build_left_out PROPERTIES TIMEOUT 600
  ENVIRONMENT "MITCAD_DRESSUP_TRIES=1")
