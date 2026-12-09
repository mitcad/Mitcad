# SPDX-License-Identifier: MIT
# A hexagon swept 90 mm, turned 120 degrees and scaled to 2, its side edges
# rounded 4, shelled 2 mm inside, Sharp, with its top open (mitcad#3527,
# GitHub #1187): one valid solid, the top open, the floor and sides 2 thick
# (OCCT port patch 3527). With its bottom rim rounded 2 too (the reported
# design), and with Tangent Chain off: the wall built, checked the same, or
# refused in words.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_twisted_sweep.cpp)
add_test(NAME geometry.shell_twisted_sweep COMMAND test_geometry_loft_shell shell_twisted_sweep)
set_tests_properties(geometry.shell_twisted_sweep PROPERTIES TIMEOUT 1200)
