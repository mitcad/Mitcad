# SPDX-License-Identifier: MIT
# Convert to Sheet Metal across formed bends of bodies that are more than a
# plain sheet (mitcad#4088, cloud report 1473), each made by MitCad itself:
# a tray whose walls are joined at its corners (ripped there by the Corner
# Gap, the bends ending where the rips let them), a channel whose lip rests
# on its base (the lip ending the gap short of it), and an L with a nut and
# an embossed boss on it (set aside, the sheet keeping the holes they leave)
# and countersunk holes through it (developed at their smallest diameter,
# then their largest).
add_test(NAME cli.sheet_convert_formed_closed_corners
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_convert_formed_closed_corners.json")
add_test(NAME cli.sheet_convert_formed_touching
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_convert_formed_touching.json")
add_test(NAME cli.sheet_convert_formed_aside
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_convert_formed_aside.json")
