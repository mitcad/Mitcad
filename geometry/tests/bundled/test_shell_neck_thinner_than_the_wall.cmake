# SPDX-License-Identifier: MIT
# A sharp closed shell of a plate with a lofted neck thinner than twice the
# wall: built by the cavity, the neck left solid, never a crash
# (mitcad#3384, port patch 3384).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_neck_thinner_than_the_wall.cpp)
add_test(NAME geometry.shell_neck_thinner_than_the_wall COMMAND test_geometry_loft_shell shell_neck_thinner_than_the_wall)
set_tests_properties(geometry.shell_neck_thinner_than_the_wall PROPERTIES TIMEOUT 300)
