# SPDX-License-Identifier: MIT
# A tab through a slot of another wall (mitcad#5004, MitCad Cloud report
# #1940): a lip whose 10 mm tab passes through the facing wall is refused
# naming both walls and saying to cut the slot in that wall first, also
# with the slot cut after it; with the cut moved before it the lip builds
# through the slot, the sheet is valid and its Flat Pattern develops.
add_test(NAME cli.sheet_flange_tab_slot
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_flange_tab_slot.json")
