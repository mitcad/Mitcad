# SPDX-License-Identifier: MIT
# The Rounded closed shell of a thin half torus with a hole a fraction of a
# micrometre inside its outer rim, on the torus's seam, and a groove along
# its tube (mitcad#4518, port patch 4518): one valid solid with the exact
# cavity.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_rounded_half_torus_rim_hole.cpp)
add_test(NAME geometry.shell_rounded_half_torus_rim_hole COMMAND test_geometry_loft_shell shell_rounded_half_torus_rim_hole)
set_tests_properties(geometry.shell_rounded_half_torus_rim_hole PROPERTIES TIMEOUT 300)
