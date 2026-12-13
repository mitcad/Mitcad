# SPDX-License-Identifier: MIT
# Shell and Offset Face on the reporter's split dome slab of GitHub #1574
# (mitcad#4498), found by its content id in github-1574/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (shell-offset-split-dome-reported-test.py): the Shell with the cut and the
# split removed, 3 mm inside, Sharp, one valid solid of the exact volume
# with both openings clear; Offset Face of the dome +-1 mm with Tangent
# Chain on and off, and Press Pull with Continue set to Offset, each one
# valid solid of the exact volume (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.shell_offset_split_dome_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/shell-offset-split-dome-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/shell-offset-split-dome-reported")
  set_tests_properties(cli.shell_offset_split_dome_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "shell offset split dome reported: skipped")
  if(WIN32)
    set_property(TEST cli.shell_offset_split_dome_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
