# SPDX-License-Identifier: MIT
# Blocks with blind holes in their removed top, shelled inside (mitcad#2968):
# the faces left fall apart into groups once the top is gone; each group's
# wall is built on its own (port patch 3991), the walls joined within the
# body, the exact construction's volume; walls that do not meet are refused
# in words as separate pieces. Bosses standing on the removed face
# (mitcad#3991): a pin on a block's top beside its side, a pin in the middle
# (refused), a half torus with a boss on its flat face.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_kept_face_groups.cpp)
add_test(NAME geometry.shell_kept_face_groups COMMAND test_geometry_loft_shell shell_kept_face_groups)
set_tests_properties(geometry.shell_kept_face_groups PROPERTIES TIMEOUT 300)
