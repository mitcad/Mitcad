# SPDX-License-Identifier: MIT
# Faces of offset surfaces get boxes of their own that hold them, so that
# the lookups through a point pass over them (mitcad#5402).
target_sources(test_geometry_base PRIVATE tests/test_offset_face_boxes.cpp)
add_test(NAME geometry.offset_face_boxes COMMAND test_geometry_base offset_face_boxes)
