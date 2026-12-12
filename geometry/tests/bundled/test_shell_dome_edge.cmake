# SPDX-License-Identifier: MIT
# A sharp closed shell of a frustum with a small dome joined on its top: the
# dome's inside wall never meets the top's, so the dome is left solid and
# the frustum hollowed (mitcad#4369); Rounded builds (mitcad#2968).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_dome_edge.cpp)
add_test(NAME geometry.shell_dome_edge COMMAND test_geometry_loft_shell shell_dome_edge)
set_tests_properties(geometry.shell_dome_edge PROPERTIES TIMEOUT 300)
