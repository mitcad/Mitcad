# SPDX-License-Identifier: MIT
# A Draft of a body extruded up to a ball from two touching regions, on the
# reporter's design of MitCad Cloud report #2703 (mitcad#7819), found by its
# content id in cloud-2703/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (extrude-touching-regions-draft-reported-test.py): it gives the body the
# drafted extrusion of the one region beside it is (skipped without the
# design; the extents and the names are geometry.extrude_touching_regions').
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.extrude_touching_regions_draft_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/extrude-touching-regions-draft-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/extrude-touching-regions-draft-reported")
  set_tests_properties(cli.extrude_touching_regions_draft_reported PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "extrude touching regions draft reported: skipped")
  if(WIN32)
    set_property(TEST cli.extrude_touching_regions_draft_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
