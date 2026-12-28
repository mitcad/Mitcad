# SPDX-License-Identifier: MIT
# Offset Face, Move Face, Delete Face and Thicken tell the failure they stand
# at while they try another way (mitcad#7098), and take it back when they end.
target_sources(test_geometry_loft_shell PRIVATE tests/test_failure_so_far.cpp)
add_test(NAME geometry.failure_so_far COMMAND test_geometry_loft_shell failure_so_far)
set_tests_properties(geometry.failure_so_far PROPERTIES TIMEOUT 120)
