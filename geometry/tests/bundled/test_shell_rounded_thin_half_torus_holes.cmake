# SPDX-License-Identifier: MIT
# The Rounded closed shell of a thin half torus (1000 across, tube 1) with a
# hole breaking out at its rim and a pattern of holes narrower than the wall
# whose walls cross: the geometry kernel's offset of such bodies gives its
# shells with no crash or exception (OCCT port patch 4644), and the shell is
# one valid solid with the exact cavity, the holes made in place and as
# turned pattern copies (mitcad#4644). Each part its own ctest: a shell of
# this body takes two to three minutes.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_rounded_thin_half_torus_holes.cpp)
add_test(NAME geometry.shell_rounded_thin_half_torus_holes
         COMMAND test_geometry_loft_shell shell_rounded_thin_half_torus_holes offset)
set_tests_properties(geometry.shell_rounded_thin_half_torus_holes PROPERTIES TIMEOUT 300)
add_test(NAME geometry.shell_rounded_thin_half_torus_holes_in_place
         COMMAND test_geometry_loft_shell shell_rounded_thin_half_torus_holes in-place)
set_tests_properties(geometry.shell_rounded_thin_half_torus_holes_in_place PROPERTIES TIMEOUT 600)
add_test(NAME geometry.shell_rounded_thin_half_torus_holes_turned
         COMMAND test_geometry_loft_shell shell_rounded_thin_half_torus_holes turned)
set_tests_properties(geometry.shell_rounded_thin_half_torus_holes_turned PROPERTIES TIMEOUT 600)
