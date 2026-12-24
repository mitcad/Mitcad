# SPDX-License-Identifier: MIT
# Measure's wall of a rim that is no circle (mitcad#6404): the 6.2 mm hole
# out of a ball and one out of a slanted plane give the hole's own radius,
# also where the wall is stored as a spline; two cylindrical faces, a rim
# that is a circle and a line that closes beside the axis give none.
target_sources(test_core_bridge PRIVATE tests/test_measure_rim_wall.cpp)
add_test(NAME core.measure_rim_wall COMMAND test_core_bridge measure_rim_wall)
set_tests_properties(core.measure_rim_wall PROPERTIES TIMEOUT 100)
