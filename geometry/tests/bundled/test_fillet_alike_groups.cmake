# SPDX-License-Identifier: MIT
# A fillet whose edges lie in groups the geometry kernel rounds apart, most
# of them alike and failing at their exact size (a plate's six 2 wide ribs,
# whose tops a full round takes away, beside two 3 wide ones): one group of
# each kind tried alone first, the groups then built one by one without a
# try of all of them together (mitcad#3375): one valid solid, the wide
# ribs' material exact, the whole as the ribs rounded each alone.
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_alike_groups.cpp)
target_link_libraries(test_geometry_fillet_f_n PRIVATE mitcad_geometry_analysis)
add_test(NAME geometry.fillet_alike_groups COMMAND test_geometry_fillet_f_n fillet_alike_groups)
set_tests_properties(geometry.fillet_alike_groups PROPERTIES TIMEOUT 300)
