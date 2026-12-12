# SPDX-License-Identifier: MIT
# A band's bottom edges bevelled across the whole narrow strip above a rim
# exactly as high as the bevel (mitcad#4440): the bevel reaches exactly to
# the strip's far edge and runs into the rim on no side, so every side of
# the rim is kept, the same body whether the corner arcs are listed or come
# with the tangent chain.
add_test(NAME cli.chamfer_rim_as_high_as_bevel
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_rim_as_high_as_bevel.json")
set_tests_properties(cli.chamfer_rim_as_high_as_bevel PROPERTIES TIMEOUT 120)
