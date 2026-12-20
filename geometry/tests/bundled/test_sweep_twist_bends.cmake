# SPDX-License-Identifier: MIT
# A twisted sweep of a drop along a smooth path in no plane whose curves
# bend differently where they meet (mitcad#5468, a reported design
# rebuilt: a line, arcs of radius 250 and 100 in two planes, a line): its
# sections square to the path along it and its end cap are the drop
# carried along the path and turned by the twist so far, within 0.01 mm;
# the same with a narrowing taper and with an end scale. (In the base
# bundle, as the sweeps' other recent tests: the loft_shell bundle is past
# its size.)
target_sources(test_geometry_base PRIVATE tests/test_sweep_twist_bends.cpp)
add_test(NAME geometry.sweep_twist_bends COMMAND test_geometry_base sweep_twist_bends)
set_tests_properties(geometry.sweep_twist_bends PROPERTIES TIMEOUT 300)
