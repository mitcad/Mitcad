# SPDX-License-Identifier: MIT
# Split Body with a chosen sketch curve whose region edges end inside the
# body (mitcad#6282), with the real kernel: the curve itself cuts where the
# edges leave the body whole and the curve goes on (drawn on, or lengthened
# by Extend Splitting Tool); edges that cross the body cut as before.
add_test(NAME cli.split_curves_past_their_regions
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/split_curves_past_their_regions.json")
