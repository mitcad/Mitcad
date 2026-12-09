# SPDX-License-Identifier: MIT
# Convert to Sheet Metal across formed bends the earlier conversion refused
# (mitcad#3830, GitHub #1329), on bodies made by MitCad itself: a bend whose
# two flat faces run along it over different lengths (a fold across oblique
# edges converted again: one bend of the body's radius, the trapezoid blank,
# another K-factor developing the same strip by its own), and a return fold
# (a flange folded back 180 degrees, inside radius 1: the open hem's bend
# and allowance, picked outside and inside; a hole drilled through the fold
# cut through the bend square to the material with a warning, mitcad#3886).
add_test(NAME cli.sheet_convert_formed_trimmed
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_convert_formed_trimmed.json")
add_test(NAME cli.sheet_convert_formed_hem
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_convert_formed_hem.json")
