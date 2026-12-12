# SPDX-License-Identifier: MIT
# Offset Face of a cone frustum's top with pads near its edge, moved out while
# the cone narrows (mitcad#4427): the moved top's edge comes in past the pads'
# outer corner, and the pads' sides run on down to the cone.
target_sources(test_geometry_loft_shell PRIVATE tests/test_offset_face_pad_past_narrowing_edge.cpp)
add_test(NAME geometry.offset_face_pad_past_narrowing_edge COMMAND test_geometry_loft_shell offset_face_pad_past_narrowing_edge)
set_tests_properties(geometry.offset_face_pad_past_narrowing_edge PROPERTIES TIMEOUT 300)
