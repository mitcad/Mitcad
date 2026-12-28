# SPDX-License-Identifier: MIT
# A plate, a loft of one face from its top to a circle and a tube on that
# circle, shelled inside Rounded with the plate's bottom and the tube's end
# open (mitcad#5367): along the plate's long edges and the loft's circle the
# faces meet at an inside angle on a part of the edge and at an outside one on
# the rest, which the geometry kernel's offset takes edge by edge. The
# kernel's input and result go into shell-loft-foot-changing-kind-dump/ in the
# build folder (MITCAD_SHELL_DUMP), for the OCCT lab.
set(mitcad_shell_loft_foot_dump "${CMAKE_CURRENT_BINARY_DIR}/shell-loft-foot-changing-kind-dump")
file(MAKE_DIRECTORY "${mitcad_shell_loft_foot_dump}")
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_loft_foot_changing_kind.cpp)
add_test(NAME geometry.shell_loft_foot_changing_kind
         COMMAND test_geometry_loft_shell shell_loft_foot_changing_kind)
set_tests_properties(geometry.shell_loft_foot_changing_kind PROPERTIES TIMEOUT 300
  ENVIRONMENT "MITCAD_SHELL_DUMP=${mitcad_shell_loft_foot_dump}")
# The same body shelled outside (mitcad#6339).
add_test(NAME geometry.shell_loft_foot_changing_kind_outside
         COMMAND test_geometry_loft_shell shell_loft_foot_changing_kind_outside)
set_tests_properties(geometry.shell_loft_foot_changing_kind_outside PROPERTIES TIMEOUT 300)
