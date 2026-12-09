# SPDX-License-Identifier: MIT
# A pick on a preview next to a face the result joined with another on its
# surface (mitcad#3827): the edge, named between other faces in the result,
# is found on the body before by where it lies (item_origin, Modified);
# edges between faces not renamed stay Same, a name between faces that
# meet nowhere Lost.
target_sources(test_geometry_base PRIVATE tests/test_item_origin_joined_face.cpp)
add_test(NAME geometry.item_origin_joined_face COMMAND test_geometry_base item_origin_joined_face)
set_tests_properties(geometry.item_origin_joined_face PROPERTIES TIMEOUT 300)
