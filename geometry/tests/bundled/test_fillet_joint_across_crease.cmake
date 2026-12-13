# SPDX-License-Identifier: MIT
# A block whose bottom rises past a slight crease running back from the
# wall, the wall's bottom edges rounded with 4 as one tangent chain (port
# patch 4460, mitcad#4460): the cylinder along the bottom and the one along
# the rising face meet on the ellipse where they cross, the second one cut
# by the bottom up to the crease; one valid solid, the joint's corners where
# they are worked out, nothing below the bottom, the joint's edges tight.
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_joint_across_crease.cpp)
add_test(NAME geometry.fillet_joint_across_crease COMMAND test_geometry_fillet_f_n fillet_joint_across_crease)
set_tests_properties(geometry.fillet_joint_across_crease PROPERTIES TIMEOUT 600)
