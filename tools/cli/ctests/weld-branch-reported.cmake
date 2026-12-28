# SPDX-License-Identifier: MIT
# MitCad Cloud report #2198's design (mitcad#5720), the archive under
# MITCAD_MITCAD_REPORTED in cloud-2198/: a 3 mm fillet weld round a pipe
# branch meeting the main pipe at 30 degrees, refused before because a toe a
# leg along a tangent lies off the round pipe, picked on the outer seam's two
# edges as reported; found on the outer seam (not the bore), picked edge by
# edge, cosmetic and rebuilt (weld-branch-reported-test.cmake; skipped without
# the design; the synthetic case, in every check, is cli.weld_pipe_branch).
# Twice a day (tools/test-categories.tsv, mitcad#6052).
add_test(NAME cli.weld_branch_reported_kinds
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/weld-branch-reported-kinds"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/weld-branch-reported-test.cmake")
set_tests_properties(cli.weld_branch_reported_kinds PROPERTIES
  SKIP_REGULAR_EXPRESSION "weld branch reported: skipped" TIMEOUT 600)
if(WIN32)
  set_property(TEST cli.weld_branch_reported_kinds APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
