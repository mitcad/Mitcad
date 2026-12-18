# SPDX-License-Identifier: MIT
# An extrusion started on a wall, its start face 3.9e-7 mm off the wall,
# joined within the import's tolerance: the start face and the wall are
# taken in, not kept on each other inside the body (mitcad#5072).
target_sources(test_geometry_booleans PRIVATE tests/test_start_face_on_wall_join.cpp)
add_test(NAME geometry.start_face_on_wall_join COMMAND test_geometry_booleans start_face_on_wall_join)
