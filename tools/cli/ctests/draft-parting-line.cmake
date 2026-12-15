# SPDX-License-Identifier: MIT
# A draft from a curved parting line in no plane (mitcad#4618, MitCad Cloud
# report #1749): a cylinder's side split by a projected sketch spline, the
# piece above drafted from the line, saved, opened, recomputed and edited
# (draft-parting-line-test.cmake; the geometry is geometry.draft_parting_line).
add_test(NAME cli.draft_parting_line
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/draft-parting-line"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/draft-parting-line-test.cmake")
set_tests_properties(cli.draft_parting_line PROPERTIES TIMEOUT 600)
if(WIN32)
  set_property(TEST cli.draft_parting_line APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
