# SPDX-License-Identifier: MIT
# One of the two arcs of a boss's foot across the ridge of a symmetric draft
# rounded and chamfered, the dressup ending over the ridge, with the port's
# patch 7037 (mitcad#7037).
target_sources(test_geometry_fillet_a_e PRIVATE tests/test_fillet_one_arc_at_ridge.cpp)
add_test(NAME geometry.fillet_one_arc_at_ridge COMMAND test_geometry_fillet_a_e fillet_one_arc_at_ridge)
set_tests_properties(geometry.fillet_one_arc_at_ridge PROPERTIES TIMEOUT 120)
