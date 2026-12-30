# SPDX-License-Identifier: MIT
# Uprights joined to the rail placed earlier (mitcad#7751) on the reported
# design of MitCad Cloud report #2682, found in cloud-2682/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (build-line-join-reported-test.py): Corners with the existing profiles for
# the upright at the rail's start and for all three, the preview against what
# is placed, undone, saved, opened again and its sketch made longer (skipped
# without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.build_line_join_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/build-line-join-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/build-line-join-reported")
  set_tests_properties(cli.build_line_join_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "build line join reported: skipped")
  if(WIN32)
    set_property(TEST cli.build_line_join_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
