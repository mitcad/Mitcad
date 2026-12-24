# SPDX-License-Identifier: MIT
# Booleans on stored faces that run many turns (threaded holes, mitcad#349),
# in three ctests that run beside each other (mitcad#5994; the entry points
# in tests/test_multi_turn_faces.cpp say which cases each runs).
target_sources(test_geometry_booleans PRIVATE tests/test_multi_turn_faces.cpp)
add_test(NAME geometry.multi_turn_faces COMMAND test_geometry_booleans multi_turn_faces)
add_test(NAME geometry.multi_turn_faces_cross_hole COMMAND test_geometry_booleans multi_turn_faces_cross_hole)
add_test(NAME geometry.multi_turn_faces_cone COMMAND test_geometry_booleans multi_turn_faces_cone)
