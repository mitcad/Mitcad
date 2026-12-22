# SPDX-License-Identifier: MIT
# A U section rolled about an axis (mitcad#5792, GitHub #1720): its Flat
# Pattern laid out in the plane of the picked face, and a developed Sheet
# Cut on its flat bottom carried across an arc of its profile (Across
# Bends), the blank following by the roll's map; an arc not listed and one
# it does not have refused in words.
add_test(NAME cli.sheet_contour_roll_across_bends
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_contour_roll_across_bends.json")
