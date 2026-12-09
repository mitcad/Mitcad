# SPDX-License-Identifier: MIT
# Convert to Sheet Metal of formed bends that are not cut square to the
# sheet (mitcad#3886, GitHub #1329), on bodies made by MitCad itself: an L
# angle with a blind hole drilled into its bend (cut through the bend square
# to the material, the blank less the hole developed at the neutral radius,
# with a warning, picked on either side; exact again with the hole
# suppressed), and the same angle with both ends cut 2 degrees off square to
# its base (cut square along the picked side's edges, the blank the ends'
# true angle gives, with a warning; ends 10 degrees off square refused).
add_test(NAME cli.sheet_convert_formed_bend_hole
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_convert_formed_bend_hole.json")
add_test(NAME cli.sheet_convert_formed_lean
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_convert_formed_lean.json")
