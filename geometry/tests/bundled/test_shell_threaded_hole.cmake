# SPDX-License-Identifier: MIT
# A modelled M6x1 thread in a blind hole of a block, shelled 1.2 mm inside
# with no face removed (mitcad#2968): the thread's teeth stay solid (the thin
# part grows only into faces no wider than twice the wall, not over the top
# face), the wall runs 1.2 round the roots.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_threaded_hole.cpp)
add_test(NAME geometry.shell_threaded_hole COMMAND test_geometry_loft_shell shell_threaded_hole)
set_tests_properties(geometry.shell_threaded_hole PROPERTIES TIMEOUT 300)
