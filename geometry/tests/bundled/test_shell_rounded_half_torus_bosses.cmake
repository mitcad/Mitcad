# SPDX-License-Identifier: MIT
# The Rounded closed shell of half a torus with bosses under its flat face
# narrower than twice the wall, near its outer rim: one valid solid, the
# bosses kept solid and the cavity of the body without them (the boss's
# sliver top past the rim and a hole's floor over a boss taken away with
# it, mitcad#4579).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_rounded_half_torus_bosses.cpp)
add_test(NAME geometry.shell_rounded_half_torus_bosses COMMAND test_geometry_loft_shell shell_rounded_half_torus_bosses)
set_tests_properties(geometry.shell_rounded_half_torus_bosses PROPERTIES TIMEOUT 300)
