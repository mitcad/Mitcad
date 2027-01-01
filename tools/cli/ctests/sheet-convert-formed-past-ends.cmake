# SPDX-License-Identifier: MIT
# Convert to Sheet Metal across a formed bend that runs on past the end of the
# flat faces beside it (mitcad#8124, GitHub mitcad/Mitcad#2150), with the real
# kernel, on a body MitCad makes itself
# (tests/sheet_convert_formed_past_ends.json): past both faces at one end,
# then past the base alone; each panel ends where its face does. A window that
# leaves the base touching one bend cylinder in two stretches stays refused.
add_test(NAME cli.sheet_convert_formed_past_ends
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_convert_formed_past_ends.json")
set_tests_properties(cli.sheet_convert_formed_past_ends PROPERTIES TIMEOUT 30)
