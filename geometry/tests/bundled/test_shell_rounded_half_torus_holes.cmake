# SPDX-License-Identifier: MIT
# The Rounded closed shell of half a torus with holes in its flat face
# narrower than the wall and patterned so close that their walls cross: one
# valid solid with the exact cavity (the cavity fills the holes and takes
# them away grown by the wall, their floors' rims rounded, mitcad#4517).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_rounded_half_torus_holes.cpp)
add_test(NAME geometry.shell_rounded_half_torus_holes COMMAND test_geometry_loft_shell shell_rounded_half_torus_holes)
set_tests_properties(geometry.shell_rounded_half_torus_holes PROPERTIES TIMEOUT 300)
