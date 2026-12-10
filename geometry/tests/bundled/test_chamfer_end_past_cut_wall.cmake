# SPDX-License-Identifier: MIT
# A chamfer ending at a hole that breaks its edge's loop, the bevel wider
# than the hole reaches into the face: refused in words, with the port's
# patch 3972 (mitcad#3972).
target_sources(test_geometry_chamfer PRIVATE tests/test_chamfer_end_past_cut_wall.cpp)
add_test(NAME geometry.chamfer_end_past_cut_wall COMMAND test_geometry_chamfer chamfer_end_past_cut_wall)
set_tests_properties(geometry.chamfer_end_past_cut_wall PROPERTIES TIMEOUT 60)
