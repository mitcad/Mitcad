# SPDX-License-Identifier: MIT
# The middle of a flat face, stored as a plane or as a spline, as the marks
# of Move/Copy's points show it (mitcad#5642).
target_sources(test_geometry_surfaces PRIVATE tests/test_flat_face_middle.cpp)
add_test(NAME geometry.flat_face_middle COMMAND test_geometry_surfaces flat_face_middle)
set_tests_properties(geometry.flat_face_middle PROPERTIES TIMEOUT 60)
