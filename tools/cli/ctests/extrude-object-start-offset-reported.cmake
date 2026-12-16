# SPDX-License-Identifier: MIT
# Extrude from an object with Offset -8, 0 and 8 mm up to an object, joined,
# on the reported design of MitCad Cloud report #1927 (mitcad#4925), in
# cloud-1927/ under MITCAD_MITCAD_REPORTED
# (extrude-object-start-offset-reported-test.py): the preview and the
# extrusion build, Body1 stays one valid solid, the start moves along the
# sketch normal by Offset, the saved design computes the same opened again,
# the 3D view's meshing gives every face a triangulation, and the reported
# case's booleans keep their face merge (mitcad#5052; skipped without the
# design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.extrude_object_start_offset_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/extrude-object-start-offset-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/extrude-object-start-offset-reported")
  set_tests_properties(cli.extrude_object_start_offset_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "extrude object start offset reported: skipped")
  if(WIN32)
    set_property(TEST cli.extrude_object_start_offset_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
