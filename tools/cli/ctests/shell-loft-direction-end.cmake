# SPDX-License-Identifier: MIT
# Shell of a loft with a Direction end at its wide section (mitcad#3457,
# GitHub #1167), the reported timeline rebuilt: the rectangle's end alone
# removed (the reported settings) and both ends (the saved Shell1) with the
# design's later features on the shell's side, every reference resolved
# (tests/shell_loft_direction_end.json).
add_test(NAME cli.shell_loft_direction_end
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_loft_direction_end.json")
set_tests_properties(cli.shell_loft_direction_end PROPERTIES TIMEOUT 600)
