# SPDX-License-Identifier: MIT
# A groove's floor narrower than the ball rounded in one face from tip to
# tip, and the groove's outline rounded along it in one face, with the
# port's patches 4776 and 6284 (mitcad#6284).
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_groove_floor_one_face.cpp)
target_link_libraries(test_geometry_fillet_f_n PRIVATE mitcad_geometry_analysis)
add_test(NAME geometry.fillet_groove_floor_one_face COMMAND test_geometry_fillet_f_n fillet_groove_floor_one_face)
set_tests_properties(geometry.fillet_groove_floor_one_face PROPERTIES TIMEOUT 300)
