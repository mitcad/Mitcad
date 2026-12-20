# SPDX-License-Identifier: MIT
# Offset Face and Press Pull's Offset on the wavy inner wall of a closed band
# with rounded detail fused round its outside (mitcad#5729): one pick with
# Tangent Chain on and the wall's faces listed give the same body, moved by
# the distance at every measured point, one valid solid without free
# edges; an offset that would fold the wall is refused in words.
target_sources(test_geometry_loft_shell PRIVATE tests/test_offset_face_wavy_band.cpp)
add_test(NAME geometry.offset_face_wavy_band COMMAND test_geometry_loft_shell offset_face_wavy_band)
set_tests_properties(geometry.offset_face_wavy_band PROPERTIES TIMEOUT 300)
