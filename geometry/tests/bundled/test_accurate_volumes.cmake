# SPDX-License-Identifier: MIT
# Reported volumes and areas of common bodies against exact values
# (mitcad#1200).
target_sources(test_geometry_surfaces PRIVATE tests/test_accurate_volumes.cpp)
add_test(NAME geometry.accurate_volumes COMMAND test_geometry_surfaces accurate_volumes)
set_tests_properties(geometry.accurate_volumes PROPERTIES TIMEOUT 300)
