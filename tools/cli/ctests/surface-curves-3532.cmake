# SPDX-License-Identifier: MIT
# The Surface tab's curve workflows with the real kernel (mitcad#3532,
# GitHub mitcad/Mitcad#1166): a freeform curve through points on a trimmed
# curved face and one refused across its hole, a signed offset along it
# either way and one the face cannot hold, a plane/body section and a
# face/face crossing, each a pipe's path, through Timeline edits
# (tests/surface_curves_3532.json, saved); reopened, the curves, their
# source links and the pipes as saved, and edited again
# (tests/surface_curves_3532_reopened.json).
set(mitcad_surface_curves "${CMAKE_CURRENT_BINARY_DIR}/surface-curves-3532")
file(MAKE_DIRECTORY "${mitcad_surface_curves}")
add_test(NAME cli.surface_curves_3532
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/surface_curves_3532.json"
          --save "${mitcad_surface_curves}/curves.mitcad")
set_tests_properties(cli.surface_curves_3532 PROPERTIES
  WORKING_DIRECTORY "${mitcad_surface_curves}"
  FIXTURES_SETUP cli_surface_curves_3532)
add_test(NAME cli.surface_curves_3532_reopened
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/surface_curves_3532_reopened.json"
          --open "${mitcad_surface_curves}/curves.mitcad")
set_tests_properties(cli.surface_curves_3532_reopened PROPERTIES
  WORKING_DIRECTORY "${mitcad_surface_curves}"
  FIXTURES_REQUIRED cli_surface_curves_3532)
