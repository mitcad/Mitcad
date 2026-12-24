# SPDX-License-Identifier: MIT
# What a previewed cut removes, with the real kernel (mitcad#6251): Extrude,
# Hole, Revolve and Combine cuts whose tool passes through the bodies of two
# touching components, and the volume their preview names for each body they
# cut; a component or a body left out is not named. The view marks those
# volumes red.
add_test(NAME cli.cut_preview_removed
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/cut_preview_removed.json")
