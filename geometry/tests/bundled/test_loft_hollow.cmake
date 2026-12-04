# SPDX-License-Identifier: MIT
# A hollow loft (mitcad#3207): two sketch regions of one hole each, rings
# of circles and of squares with different gaps at the two ends, make one
# valid solid open at both ends, the outside's frustum less the opening's,
# each cap a ring of both outlines; a ring with a filled region, two holes
# and end conditions are refused. In the booleans bundle (the opening is
# cut out of the outside), the loft_shell bundle being full.
target_sources(test_geometry_booleans PRIVATE tests/test_loft_hollow.cpp)
add_test(NAME geometry.loft_hollow COMMAND test_geometry_booleans loft_hollow)
set_tests_properties(geometry.loft_hollow PROPERTIES TIMEOUT 300)
