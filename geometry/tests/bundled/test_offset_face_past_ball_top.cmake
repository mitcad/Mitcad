# SPDX-License-Identifier: MIT
# Offset Face of a ball's flat cap moved out past the ball's top: refused in
# words; moved below the top: built (mitcad#2968).
target_sources(test_geometry_loft_shell PRIVATE tests/test_offset_face_past_ball_top.cpp)
add_test(NAME geometry.offset_face_past_ball_top COMMAND test_geometry_loft_shell offset_face_past_ball_top)
set_tests_properties(geometry.offset_face_past_ball_top PROPERTIES TIMEOUT 300)
