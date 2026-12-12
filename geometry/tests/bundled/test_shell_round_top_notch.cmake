# SPDX-License-Identifier: MIT
# A cylinder whose top edge is rounded, a square notch across the rounded
# edge with its back wall inside the rounding's reach, shelled inside with
# the top removed (mitcad#4372, port patch 4372): one valid solid, the
# volume of the body less the cavity, the wall over the notch reaching the
# top's plane.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_round_top_notch.cpp)
add_test(NAME geometry.shell_round_top_notch COMMAND test_geometry_loft_shell shell_round_top_notch)
set_tests_properties(geometry.shell_round_top_notch PROPERTIES TIMEOUT 300)
