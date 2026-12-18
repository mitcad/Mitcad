# SPDX-License-Identifier: MIT
# Contour Roll along a path (mitcad#5243) on the real kernel: a U channel
# carried along a line, a tangent quarter arc and a line into one sheet
# (the body's volume by Pappus, its box); the blank one rectangle whose
# length is the lines plus the arc at the neutral radius of Section
# K-Factor 0.85, the K-factor and a developed length; the section's bends
# and the arc's roll as bend lines in the Flat Pattern, its DXF export and
# a drawing's flat pattern view; an S path of two arcs.
add_test(NAME cli.sheet_contour_roll_path
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_contour_roll_path.json")
