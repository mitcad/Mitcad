# SPDX-License-Identifier: MIT
# Offset of faces across seams on a rib between two pockets (mitcad#4826):
# the rib's walls and their corner roundings (and, on a second plate, the
# bevels at its corners) moved by -0.1 without the tangent chain; the body
# loses the cells, the distance times the moved faces' area, and the rib is
# thinner on each side while the pockets' side walls stay.
target_sources(test_geometry_booleans PRIVATE tests/test_offset_face_across_seams_rib.cpp)
add_test(NAME geometry.offset_face_across_seams_rib COMMAND test_geometry_booleans offset_face_across_seams_rib)
set_tests_properties(geometry.offset_face_across_seams_rib PROPERTIES TIMEOUT 300)
