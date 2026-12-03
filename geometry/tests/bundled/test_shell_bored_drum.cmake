# SPDX-License-Identifier: MIT
# A drum with a ring of radial bores nearer to each other at their inner
# ends than twice the wall, and bosses thinner than twice the wall on its
# top, shelled 2 mm inside with no face removed (mitcad#2968): hollow at
# its centre, the walls of neighbouring bores merged where the kernel's
# offset tubes round them cross, the bosses solid.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_bored_drum.cpp)
add_test(NAME geometry.shell_bored_drum COMMAND test_geometry_loft_shell shell_bored_drum)
set_tests_properties(geometry.shell_bored_drum PROPERTIES TIMEOUT 300)
