# SPDX-License-Identifier: MIT
# The Rounded closed shell of a spline block with a boss thinner than twice
# the wall touching its side at the side's closing point and a ball on top
# (mitcad#4918): no seam moved for the speck of the boss's foot circle at
# its seam's end, and one valid solid with the exact cavity.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_rounded_boss_beside_spline_side.cpp)
add_test(NAME geometry.shell_rounded_boss_beside_spline_side COMMAND test_geometry_loft_shell shell_rounded_boss_beside_spline_side)
set_tests_properties(geometry.shell_rounded_boss_beside_spline_side PROPERTIES TIMEOUT 300)
