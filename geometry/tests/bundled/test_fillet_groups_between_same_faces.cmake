# SPDX-License-Identifier: MIT
# A fillet built group by group whose groups have edges between the same
# two faces, numbered by their place among them (mitcad#4450): each later
# group's edge found where it lies on the body the earlier groups made, not
# by its number, which they shifted; each of three concave edges rounded
# once, none missed, the body also turned half round.
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_groups_between_same_faces.cpp)
add_test(NAME geometry.fillet_groups_between_same_faces COMMAND test_geometry_fillet_f_n fillet_groups_between_same_faces)
set_tests_properties(geometry.fillet_groups_between_same_faces PROPERTIES TIMEOUT 300)
