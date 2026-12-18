# SPDX-License-Identifier: MIT
# A Join that fills a bend's relief has the relief cut again (mitcad#5177)
# with the real kernel (tests/sheet_extrude_join_bend_relief.json): a
# Flange set in from both ends of its edge cuts the rules' bend relief
# beside each end of its bend; a Join over one of them adds nothing, the
# sheet stays valid, the Extrude says so in a remark, and the Flat
# Pattern's area is as before the Join.
add_test(NAME cli.sheet_extrude_join_bend_relief
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_extrude_join_bend_relief.json")
set_tests_properties(cli.sheet_extrude_join_bend_relief PROPERTIES TIMEOUT 300)
