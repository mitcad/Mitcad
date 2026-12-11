# SPDX-License-Identifier: MIT
# A removed face with a step (mitcad#2968, OCCT port patch 4194): a block
# whose left half is raised, the lower top removed, a pad in a corner of a
# block's removed top, the same pad flush with the block's side and a disc
# whose half is raised, the lower half's top removed (mitcad#4194), shelled
# 2 mm inside by MitCad's shell: one valid solid of the exact construction's
# volume, the riser keeping its name, the wall's end past the step facing
# the other way.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_step_of_removed_face.cpp)
add_test(NAME geometry.shell_step_of_removed_face COMMAND test_geometry_loft_shell shell_step_of_removed_face)
set_tests_properties(geometry.shell_step_of_removed_face PROPERTIES TIMEOUT 300)
