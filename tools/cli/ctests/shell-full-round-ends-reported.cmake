# SPDX-License-Identifier: MIT
# Shell of the patterned full-round plate of MitCad Cloud report #1368
# (mitcad#3740), the design under MITCAD_MITCAD_REPORTED in cloud-1368/: all
# four round ends open builds, Sharp and Rounded, previewed and committed;
# with an end kept the shell refuses in words, saying that a kept face meets
# another only at a point (shell-full-round-ends-reported-test.cmake;
# skipped without the design).
add_test(NAME cli.shell_full_round_ends_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/shell-full-round-ends-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/shell-full-round-ends-reported-test.cmake")
set_tests_properties(cli.shell_full_round_ends_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "shell full round ends reported: skipped" TIMEOUT 900)
if(WIN32)
  set_property(TEST cli.shell_full_round_ends_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
