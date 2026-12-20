# SPDX-License-Identifier: MIT
# A Combine Join on the reporter's funnel of mitcad#5701 (GitHub #1786),
# the design found by its content id in github-1786/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (combine-partial-join-reported-test.py): the saved case's contacts, solid
# counts, volumes and closure recorded; the saved four-tool selection and the
# five-tool one say which ribs touch the funnel only along a line, in the
# preview and with their places; nothing lost, every body valid and closed;
# recompute, reopening and Undo; the ribs alone, the tab alone, an
# overlapping and a disjoint control (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.combine_partial_join_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/combine-partial-join-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/combine-partial-join-reported")
  set_tests_properties(cli.combine_partial_join_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "combine partial join reported: skipped")
  if(WIN32)
    set_property(TEST cli.combine_partial_join_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
