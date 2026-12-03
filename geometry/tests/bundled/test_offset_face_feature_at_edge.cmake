# SPDX-License-Identifier: MIT
# Offset Face of a flat face with a feature at its outer edge (mitcad#2981):
# a cut sphere's flat with a boss overhanging its edge by 1e-6 mm, and a
# spline extrusion's top with a notch beside the spline's closing point,
# each moved out to its height with the feature kept.
target_sources(test_geometry_loft_shell PRIVATE tests/test_offset_face_feature_at_edge.cpp)
add_test(NAME geometry.offset_face_feature_at_edge COMMAND test_geometry_loft_shell offset_face_feature_at_edge)
set_tests_properties(geometry.offset_face_feature_at_edge PROPERTIES TIMEOUT 300)
