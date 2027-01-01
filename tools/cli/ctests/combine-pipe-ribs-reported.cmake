# SPDX-License-Identifier: MIT
# Twelve pipe ribs joined to two half-round pipe rails by two Combines
# (mitcad#8088, MitCad Cloud report 2779), on the reporter's design found by its
# archive's content id in cloud-2779/ under MITCAD_MITCAD_REPORTED, with the
# real kernel (combine-pipe-ribs-reported-test.py): each Combine leaves one
# valid closed solid with every rib in it and a mesh that covers it, as opened,
# after Recompute All and reopened (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.combine_pipe_ribs_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/combine-pipe-ribs-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/combine-pipe-ribs-reported")
  set_tests_properties(cli.combine_pipe_ribs_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "combine pipe ribs reported: skipped")
  if(WIN32)
    set_property(TEST cli.combine_pipe_ribs_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
