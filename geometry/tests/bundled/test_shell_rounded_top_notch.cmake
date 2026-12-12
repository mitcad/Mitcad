# SPDX-License-Identifier: MIT
# A block whose top edges are rounded, a square notch across one rounded edge
# with its back wall inside the rounding's reach, shelled inside with the top
# removed (mitcad#4166, port patch 4166): one valid solid, the exact volume,
# the wall over the notch reaching the top's plane.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_rounded_top_notch.cpp)
add_test(NAME geometry.shell_rounded_top_notch COMMAND test_geometry_loft_shell shell_rounded_top_notch)
set_tests_properties(geometry.shell_rounded_top_notch PROPERTIES TIMEOUT 300)
