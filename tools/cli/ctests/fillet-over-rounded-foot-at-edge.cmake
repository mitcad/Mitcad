# SPDX-License-Identifier: MIT
# A block's top edge rounded where a boss's rounded foot touches it at one
# point (mitcad#3944): the ball rolls on from the top onto the foot's
# rounding, the kernel's own rolling ball, one closed body with the volume
# of the rounding's section along the edge; no longer refused as material
# standing in the rounding's band.
add_test(NAME cli.fillet_over_rounded_foot_at_edge
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_over_rounded_foot_at_edge.json")
set_tests_properties(cli.fillet_over_rounded_foot_at_edge PROPERTIES TIMEOUT 120)
