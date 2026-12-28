# SPDX-License-Identifier: MIT
# A shell's built wall whose faces cross or cannot be drawn (mitcad#6761): the
# check alone on crossing, broken and touching faces, and the reported body of
# blended plates, boundary surfaces and a neck, shelled 2 mm: a sound wall or
# a refusal that paints its faces or edges.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_wall_crossing.cpp)
add_test(NAME geometry.shell_wall_crossing COMMAND test_geometry_loft_shell shell_wall_crossing)
set_tests_properties(geometry.shell_wall_crossing PROPERTIES TIMEOUT 300)
