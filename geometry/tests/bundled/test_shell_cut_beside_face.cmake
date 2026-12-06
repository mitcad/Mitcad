# SPDX-License-Identifier: MIT
# Holes nearer than the wall to faces they do not meet (a hole biting into a
# pad's side, a notch 0.00001 from a corner), shelled 1.2 mm inside with no
# face removed (mitcad#2968): the cavity of the body with the cut filled
# less the cut's cylinder grown by the wall, the wall 1.2 round each cut.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_cut_beside_face.cpp)
add_test(NAME geometry.shell_cut_beside_face COMMAND test_geometry_loft_shell shell_cut_beside_face)
set_tests_properties(geometry.shell_cut_beside_face PROPERTIES TIMEOUT 300)
