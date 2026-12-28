# SPDX-License-Identifier: MIT
# Shell of a reporter's combined body, Inside 1 and 2 mm, Sharp: the walls
# that the port patches of the offsets with sharp joins build (mitcad#6531,
# port patches 6531 to 6798), each one valid solid of its volume, with its
# warnings and both openings clear. The design v5 of
# shell-combined-joint-reported.cmake, which has its Rounded walls, found by
# its content id in cloud-2038/ under MITCAD_MITCAD_REPORTED (skipped without
# it), with the real kernel.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.shell_offset_family_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/shell-offset-family-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/shell-offset-family-reported")
  set_tests_properties(cli.shell_offset_family_reported PROPERTIES TIMEOUT 1800
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "shell offset family reported: skipped")
  if(WIN32)
    set_property(TEST cli.shell_offset_family_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
