# SPDX-License-Identifier: MIT
# Linear Dimension and Radial Dimension of a body's faces (mitcad#7919,
# GitHub #2101) with the real kernel. tests/face_dimensions.json: a modelled
# block's height 20 to 24 and back, its bore and its boss from radius 5 to 6,
# read back with Measure's query, over an upstream change, Undo and Redo, the
# picks reversed, a lost reference, refusals, and roundings beside the faces;
# and the distance from an edge's midpoint to an edge of one flat face
# (mitcad#8107), the target's midpoint to the side, its face square or leaning,
# or from an edge's midpoint or a vertex to a flat face (mitcad#8201).
# face-dimensions-imported-test.py: the same sizes on a solid read from a
# STEP file, saved and reopened.
add_test(NAME cli.face_dimensions
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/face_dimensions.json")
set_tests_properties(cli.face_dimensions PROPERTIES TIMEOUT 100)
if(WIN32)
  set_property(TEST cli.face_dimensions APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
mitcad_script_round_trip(face_dimensions)

find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.face_dimensions_imported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/face-dimensions-imported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/face-dimensions-imported")
  set_tests_properties(cli.face_dimensions_imported PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
