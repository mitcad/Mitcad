# SPDX-License-Identifier: MIT
# Pipes along the open edges of a twisted ribbon (mitcad#8171, MitCad Cloud
# report 2858) with the real kernel (pipe-open-edge-reported-test.py): 2 mm
# along one edge and round a whole boundary is one valid solid, also reopened,
# and 8 mm, wider than the edge's bends, is refused naming the Section Size
# that fits. On the reporter's design, found by its archive's content id in
# cloud-2858/ under MITCAD_MITCAD_REPORTED; where it is not there the test
# makes the same ribbon itself, so it is skipped nowhere.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.pipe_open_edge_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/pipe-open-edge-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/pipe-open-edge-reported")
  set_tests_properties(cli.pipe_open_edge_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.pipe_open_edge_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
