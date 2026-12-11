# SPDX-License-Identifier: MIT
# A Tear bend relief's slit as one cut line in the Flat Pattern's cut sheet
# output and in a drawing view of it (mitcad#4188), with the real kernel:
# the Flange of cli.sheet_tear_relief_flange with a Tear at both ends gives
# a cut sheet part of one outer loop of 8 pieces (none of the slit's) and
# two open cut lines, the plasma check's Tear problem in words, and a Flat
# Pattern view with two tear lines; Rectangular reliefs none
# (tests/sheet_tear_relief_outputs.json).
add_test(NAME cli.sheet_tear_relief_outputs
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_tear_relief_outputs.json")
set_tests_properties(cli.sheet_tear_relief_outputs PROPERTIES TIMEOUT 180)
