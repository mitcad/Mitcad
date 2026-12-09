# SPDX-License-Identifier: MIT
# Shell with a face's own wall exactly as thick as the body is high there,
# reaching the plane of a removed face (mitcad#2698, GitHub mitcad/Mitcad#800,
# port patch 2698): a revolved vase's and a plate's flange top at 7.99 and
# 8 mm with their bottoms open, exact volumes, the inside of the flange top's
# wall, no note at 8 where the flange top's wall fills the flange (mitcad#3891);
# at 8.01 refused in words, the wall reaching 0.01 mm through the
# opening, and the vase with its flange's top corner chamfered, two faces
# vanishing in a row (mitcad#2914), and the vase with that corner rounded,
# its flange top turned inside out (mitcad#2936).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_own_thickness_to_opening.cpp)
add_test(NAME geometry.shell_own_thickness_to_opening COMMAND test_geometry_loft_shell shell_own_thickness_to_opening)
set_tests_properties(geometry.shell_own_thickness_to_opening PROPERTIES TIMEOUT 300)
