# SPDX-License-Identifier: MIT
# GitHub mitcad/Mitcad#1512's design (mitcad#4417), the archive under
# MITCAD_MITCAD_REPORTED in github-1512/: a cylinder cut flat through its
# side's seam; the edge between the top and the cut face rounded and
# chamfered, the body shelled with the top and with the cut face removed,
# with its Draft suppressed and back (cut-along-seam-reported-test.cmake;
# skipped without the design).
add_test(NAME cli.cut_along_seam_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/cut-along-seam-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/cut-along-seam-reported-test.cmake")
set_tests_properties(cli.cut_along_seam_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "cut along seam reported: skipped" TIMEOUT 600)
if(WIN32)
  set_property(TEST cli.cut_along_seam_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
