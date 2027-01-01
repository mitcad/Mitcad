# SPDX-License-Identifier: MIT
# Curves and profiles turned or sized along a spline that bends more tightly
# than they reach (mitcad#8093, GitHub mitcad/Mitcad#2140): the walls follow the
# curves' exact copies, sampled, and say where they pass through themselves.
target_sources(test_geometry_base PRIVATE tests/test_sweep_tight_bends.cpp)
add_test(NAME geometry.sweep_tight_bends COMMAND test_geometry_base sweep_tight_bends)
set_tests_properties(geometry.sweep_tight_bends PROPERTIES TIMEOUT 300)
