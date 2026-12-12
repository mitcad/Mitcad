# SPDX-License-Identifier: MIT
# The Rounded closed shell of half a torus with a ball hanging below its flat
# face: one valid solid with the exact cavity, the flat face's inside wall
# meeting the torus's along both its circles (port patch 4448, mitcad#4448).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_rounded_half_torus.cpp)
add_test(NAME geometry.shell_rounded_half_torus COMMAND test_geometry_loft_shell shell_rounded_half_torus)
set_tests_properties(geometry.shell_rounded_half_torus PROPERTIES TIMEOUT 300)
