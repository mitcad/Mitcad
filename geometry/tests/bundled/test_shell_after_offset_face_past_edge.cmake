# SPDX-License-Identifier: MIT
# Shell (a closed void) of a ball's flat or a frustum's top moved out with
# Offset Face past a pad near its edge (mitcad#4427): the pad twice the wall
# across stays solid, the cavity is the body's without it.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_after_offset_face_past_edge.cpp)
add_test(NAME geometry.shell_after_offset_face_past_edge COMMAND test_geometry_loft_shell shell_after_offset_face_past_edge)
set_tests_properties(geometry.shell_after_offset_face_past_edge PROPERTIES TIMEOUT 300)
