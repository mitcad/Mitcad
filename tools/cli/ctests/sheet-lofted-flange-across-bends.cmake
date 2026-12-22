# SPDX-License-Identifier: MIT
# A press brake lofted flange with bends (mitcad#5792, GitHub #1720): its
# Flat Pattern laid out in the plane of the picked face, and a developed
# Sheet Cut carried across its fold (Across Bends), the blank losing the
# profile exactly; a bend it does not have refused in words.
add_test(NAME cli.sheet_lofted_flange_across_bends
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_lofted_flange_across_bends.json")
