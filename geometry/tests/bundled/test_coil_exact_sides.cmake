# SPDX-License-Identifier: MIT
# A square coil of six turns: its sides along the axis are exact cylinders
# about the axis, in pieces of a third of a turn (mitcad#4461; a coil's cut
# bored through, one face: geometry.join_coil_band).
target_sources(test_geometry_loft_shell PRIVATE tests/test_coil_exact_sides.cpp)
add_test(NAME geometry.coil_exact_sides COMMAND test_geometry_loft_shell coil_exact_sides)
set_tests_properties(geometry.coil_exact_sides PROPERTIES TIMEOUT 300)
