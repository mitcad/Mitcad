# SPDX-License-Identifier: MIT
# A sweep between a straight path and one guide rail from the profile's
# outline to a common end (mitcad#7388, GitHub #2018): an airfoil oblique to
# the path, the rail drawn from the tip back, swept whole to one vertex and
# to 0.9999 of the path to a small flat end, its sections on both curves and
# its volume exact; a rail that stops short of the path's end, one that
# crosses a plane parallel to the profile more than once and one that meets
# the path on the way stay refused.
target_sources(test_geometry_base PRIVATE tests/test_sweep_shared_tip.cpp)
add_test(NAME geometry.sweep_shared_tip COMMAND test_geometry_base sweep_shared_tip)
set_tests_properties(geometry.sweep_shared_tip PROPERTIES TIMEOUT 100)
