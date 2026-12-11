# SPDX-License-Identifier: MIT
# A plate of 4 with a wall along one side rounded by 2 where the corners'
# roundings meet, built exactly: the wall's foot rounded with its ends
# sharp (a mitre where it meets the bottom's rounding along the ends) and
# the wall's inner face, concave in the section, left alone (mitcad#4129).
target_sources(test_geometry_fillet_a_e PRIVATE tests/test_fillet_cored_l_prism.cpp)
add_test(NAME geometry.fillet_cored_l_prism COMMAND test_geometry_fillet_a_e fillet_cored_l_prism)
set_tests_properties(geometry.fillet_cored_l_prism PROPERTIES TIMEOUT 120)
