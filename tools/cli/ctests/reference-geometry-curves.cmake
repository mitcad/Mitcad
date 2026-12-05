# SPDX-License-Identifier: MIT
# A curve of a Reference Geometry body as a sweep's path and a Project source
# with the real kernel (mitcad#3475, after mitcad#3441): a box's edge copied
# as the one curve of a body of curves only; a sweep along it and a pipe along
# its linked projection follow an edit of the box, undo and redo
# (tests/reference_geometry_curves.json, saved linked); reopened, they follow
# again, and after Detach from Source the kept curve keeps its name, so both
# keep it while the box changes, through undo and redo
# (tests/reference_geometry_curves_reopened.json, saved detached); reopened
# detached, the curve read back from the kept B-rep data has its name, and
# Link to Source makes both follow the box again
# (tests/reference_geometry_curves_detached_reopened.json).
set(mitcad_reference_curves "${CMAKE_CURRENT_BINARY_DIR}/reference-geometry-curves")
file(MAKE_DIRECTORY "${mitcad_reference_curves}")
add_test(NAME cli.reference_geometry_curves
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/reference_geometry_curves.json"
          --save "${mitcad_reference_curves}/linked.mitcad")
set_tests_properties(cli.reference_geometry_curves PROPERTIES
  WORKING_DIRECTORY "${mitcad_reference_curves}"
  FIXTURES_SETUP cli_reference_geometry_curves)
add_test(NAME cli.reference_geometry_curves_reopened
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/reference_geometry_curves_reopened.json"
          --open "${mitcad_reference_curves}/linked.mitcad"
          --save "${mitcad_reference_curves}/detached.mitcad")
set_tests_properties(cli.reference_geometry_curves_reopened PROPERTIES
  WORKING_DIRECTORY "${mitcad_reference_curves}"
  FIXTURES_REQUIRED cli_reference_geometry_curves
  FIXTURES_SETUP cli_reference_geometry_curves_detached)
add_test(NAME cli.reference_geometry_curves_detached_reopened
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/reference_geometry_curves_detached_reopened.json"
          --open "${mitcad_reference_curves}/detached.mitcad")
set_tests_properties(cli.reference_geometry_curves_detached_reopened PROPERTIES
  WORKING_DIRECTORY "${mitcad_reference_curves}"
  FIXTURES_REQUIRED cli_reference_geometry_curves_detached)
