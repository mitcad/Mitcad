# SPDX-License-Identifier: MIT
# A band's bottom edges bevelled across the whole narrow strip above a rim
# exactly as high as the bevel, with the body going on below the rim
# (mitcad#5284): the rim taken away for the bevel no longer leaves the
# material below it apart, so the bevel is built, the rim and what is under
# it kept whole, the same body whether the eight edges are listed or the
# corner arcs come with the tangent chain.
add_test(NAME cli.chamfer_rim_on_deeper_base
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_rim_on_deeper_base.json")
set_tests_properties(cli.chamfer_rim_on_deeper_base PROPERTIES TIMEOUT 120)
