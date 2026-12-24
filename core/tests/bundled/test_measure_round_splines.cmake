# SPDX-License-Identifier: MIT
# Measure's circle of round edges and faces stored as splines (mitcad#6252):
# a B-spline circle, arcs, cylinder walls and a ball measure as their exact
# forms within 1e-6 mm; an ellipse, a straight spline, a cone and a flat
# spline face have no circle.
target_sources(test_core_bridge PRIVATE tests/test_measure_round_splines.cpp)
add_test(NAME core.measure_round_splines COMMAND test_core_bridge measure_round_splines)
set_tests_properties(core.measure_round_splines PROPERTIES TIMEOUT 100)
