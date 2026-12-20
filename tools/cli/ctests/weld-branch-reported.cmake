# SPDX-License-Identifier: MIT
# MitCad Cloud report #2198's design (mitcad#5720), the archive under
# MITCAD_MITCAD_REPORTED in cloud-2198/: a 3 mm fillet weld round a pipe
# branch meeting the main pipe at 30 degrees, refused before because a toe a
# leg along a tangent lies off the round pipe, is found on the outer seam (not
# the bore) and picked edge by edge, solid and cosmetic, its bead one valid
# solid touching both pipes, and kept when the design is saved and opened
# again (weld-branch-reported-test.cmake; skipped without the design; the
# synthetic case is cli.weld_pipe_branch).
add_test(NAME cli.weld_branch_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/weld-branch-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/weld-branch-reported-test.cmake")
set_tests_properties(cli.weld_branch_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "weld branch reported: skipped" TIMEOUT 600)
if(WIN32)
  set_property(TEST cli.weld_branch_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
