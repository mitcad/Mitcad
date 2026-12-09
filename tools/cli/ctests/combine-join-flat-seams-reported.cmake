# SPDX-License-Identifier: MIT
# The flat faces of GitHub mitcad/Mitcad#1333's folding stand after Combine
# Join (mitcad#3825), the design under MITCAD_MITCAD_REPORTED in
# github-1333/: built again from the start, the yellow body's bottom is one
# face, without the lines the report marks across it (its top until
# mitcad#3880), the material and the hinge clearance as designed
# (combine-join-flat-seams-reported-test.cmake; skipped without the design).
add_test(NAME cli.combine_join_flat_seams_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/combine-join-flat-seams-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/combine-join-flat-seams-reported-test.cmake")
set_tests_properties(cli.combine_join_flat_seams_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "combine join flat seams reported: skipped" TIMEOUT 600)
if(WIN32)
  set_property(TEST cli.combine_join_flat_seams_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
