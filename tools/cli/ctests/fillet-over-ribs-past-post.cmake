# SPDX-License-Identifier: MIT
# A cap's bottom rim rounded past ribs on the post under it, short of the
# post's side (mitcad#3959): the ribs' parts standing out of the post are
# taken away on their own and joined again after the rounding, their sides
# grown up to meet it; one closed body with the volume of a plain rounding
# round the rim, no longer refused as material standing in its band.
add_test(NAME cli.fillet_over_ribs_past_post
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_over_ribs_past_post.json")
set_tests_properties(cli.fillet_over_ribs_past_post PROPERTIES TIMEOUT 120)
