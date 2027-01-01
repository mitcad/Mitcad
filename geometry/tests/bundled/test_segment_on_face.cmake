# SPDX-License-Identifier: MIT
# Whether a segment lies on a trimmed face (mitcad#8106): beside a hole and
# across it, to the boundary and past it, along a cylinder and as its chord.
target_sources(test_geometry_surfaces PRIVATE tests/test_segment_on_face.cpp)
add_test(NAME geometry.segment_on_face COMMAND test_geometry_surfaces segment_on_face)
