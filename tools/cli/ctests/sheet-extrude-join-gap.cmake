# SPDX-License-Identifier: MIT
# What an Extrude Join gives up to stay sheet metal (mitcad#5177) with the
# real kernel (tests/sheet_extrude_join_gap.json): a Join in a flange wall's
# plane that runs into another wall with no bend between them is ripped
# from it by the sheet's corner gap, recorded as a gap of the sheet, the
# rest of it kept; a Join that fills the rules' corner relief has the
# relief cut again; the Extrude says each in a remark, and the Flat Pattern
# of the whole part is valid.
add_test(NAME cli.sheet_extrude_join_gap
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_extrude_join_gap.json")
set_tests_properties(cli.sheet_extrude_join_gap PROPERTIES TIMEOUT 300)
