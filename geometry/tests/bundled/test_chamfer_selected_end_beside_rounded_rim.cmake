# SPDX-License-Identifier: MIT
# A chamfer of a rounded top's rim and a notch's sides, Tangent Chain off,
# the sides' bevels meeting the rim's at the rounding's tangent edge (port
# patch 3780, mitcad#3780).
target_sources(test_geometry_chamfer PRIVATE tests/test_chamfer_selected_end_beside_rounded_rim.cpp)
add_test(NAME geometry.chamfer_selected_end_beside_rounded_rim COMMAND test_geometry_chamfer
                                                                       chamfer_selected_end_beside_rounded_rim)
set_tests_properties(geometry.chamfer_selected_end_beside_rounded_rim PROPERTIES TIMEOUT 300)
