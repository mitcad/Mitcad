# SPDX-License-Identifier: MIT
# The Surface tab's curve workflows with the real kernel (mitcad#3532,
# GitHub mitcad/Mitcad#1166): a freeform curve through points on a trimmed
# curved face and one refused across its hole, a signed offset along it
# either way and one the face cannot hold, a plane/body section and a
# face/face crossing, each a pipe's path, through Timeline edits
# (tests/surface_curves_3532.json).
set(mitcad_surface_curves "${CMAKE_CURRENT_BINARY_DIR}/surface-curves-3532")
file(MAKE_DIRECTORY "${mitcad_surface_curves}")
add_test(NAME cli.surface_curves_3532
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/surface_curves_3532.json"
          --save "${mitcad_surface_curves}/curves.mitcad")
set_tests_properties(cli.surface_curves_3532 PROPERTIES
  WORKING_DIRECTORY "${mitcad_surface_curves}")
