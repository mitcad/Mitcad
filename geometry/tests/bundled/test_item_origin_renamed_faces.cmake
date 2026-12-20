# SPDX-License-Identifier: MIT
# A pick on a preview whose result named the body's faces anew (mitcad#5463:
# a sheet body's Chamfer preview names its walls by the sheet's curves): an
# edge left in place or cut short is found on the body before by where it
# lies (item_origin, Modified); an edge of the chamfer's own face stays Made.
target_sources(test_geometry_base PRIVATE tests/test_item_origin_renamed_faces.cpp)
add_test(NAME geometry.item_origin_renamed_faces COMMAND test_geometry_base item_origin_renamed_faces)
set_tests_properties(geometry.item_origin_renamed_faces PROPERTIES TIMEOUT 300)
