# SPDX-License-Identifier: MIT
# Mount Component from End B with Count on each of the four sides of a tube
# joined from the other rail, with the real kernel (mitcad#7306): on
# build_hss_tube.mitcad's HSS 2x2x1/8, the bracket lies centred on the side
# picked, its copies go towards End A, and every hole goes through the near
# wall with Depth First wall (the copies ran off End B: "the hole meets no
# wall").
add_test(NAME cli.build_mount_end_b_sides
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_mount_end_b_sides.json"
          --open "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_hss_tube.mitcad")
