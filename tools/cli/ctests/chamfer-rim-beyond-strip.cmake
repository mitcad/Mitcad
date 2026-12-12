# SPDX-License-Identifier: MIT
# A band's bottom edges bevelled across the whole narrow strip above a rim
# whose sharp corners stand nearer the band's rounded corners than the bevel
# reaches (mitcad#4420): the rim is the strip's far edge all along the
# bevelled chain, no boss in the band, so the bevel is built, the same body
# whether the corner arcs are listed or come with the tangent chain.
add_test(NAME cli.chamfer_rim_beyond_strip
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_rim_beyond_strip.json")
set_tests_properties(cli.chamfer_rim_beyond_strip PROPERTIES TIMEOUT 120)
