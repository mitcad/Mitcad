# SPDX-License-Identifier: MIT
# A closed path that crosses a plane where it closes, its two ends on either
# side of the plane by a rounding, crosses at its start (mitcad#6896): a
# Sweep's profile lies there, and was taken to lie at the loop's other
# crossing.
target_sources(test_geometry_loft_shell PRIVATE tests/test_path_crossings_closing.cpp)
add_test(NAME geometry.path_crossings_closing COMMAND test_geometry_loft_shell path_crossings_closing)
set_tests_properties(geometry.path_crossings_closing PROPERTIES TIMEOUT 60)
