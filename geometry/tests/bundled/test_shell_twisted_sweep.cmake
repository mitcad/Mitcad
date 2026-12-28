# SPDX-License-Identifier: MIT
# A hexagon swept 90 mm, turned 120 degrees and scaled to 2, its side edges
# rounded 4 and its bottom rim 2 (the reported design, mitcad#3527, GitHub
# #1187), shelled 2 and 1 mm inside, Sharp, with its top open: one valid
# solid, the top open, the floor and sides as thick as the wall (OCCT port
# patch 3527).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_twisted_sweep.cpp)
add_test(NAME geometry.shell_twisted_sweep COMMAND test_geometry_loft_shell shell_twisted_sweep)
set_tests_properties(geometry.shell_twisted_sweep PROPERTIES TIMEOUT 1200)
