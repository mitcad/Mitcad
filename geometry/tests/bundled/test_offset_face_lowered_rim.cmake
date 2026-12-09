# SPDX-License-Identifier: MIT
# Offset Face lowering the rim of a hollow cylinder with blocks on its side:
# the ring under the rim removed, one valid solid, the rim 2 mm lower with
# its name, every face name kept (mitcad#3852).
target_sources(test_geometry_loft_shell PRIVATE tests/test_offset_face_lowered_rim.cpp)
add_test(NAME geometry.offset_face_lowered_rim COMMAND test_geometry_loft_shell offset_face_lowered_rim)
set_tests_properties(geometry.offset_face_lowered_rim PROPERTIES TIMEOUT 300)
