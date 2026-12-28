# SPDX-License-Identifier: MIT
# Closed Sharp shells of two cylinders with three holes nearer each other
# than twice the wall (mitcad#2968: one was refused with the geometry
# kernel's own text, the other as a body that nothing can be hollowed out
# of): each is one valid solid with one void of the exact volume.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_hole_walls_crossing_closed.cpp)
add_test(NAME geometry.shell_hole_walls_crossing_closed
         COMMAND test_geometry_loft_shell shell_hole_walls_crossing_closed)
set_tests_properties(geometry.shell_hole_walls_crossing_closed PROPERTIES TIMEOUT 300)
