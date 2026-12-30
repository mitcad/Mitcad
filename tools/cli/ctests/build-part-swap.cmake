# SPDX-License-Identifier: MIT
# Placed profiles made of another part with the real kernel (mitcad#7465):
# two posts and two rungs bound between them go from a 30 mm slot profile
# to a 40 mm one in one build_edit of the four components; the volumes and
# where each profile's ends are before and after, and one undo. On
# build_part_swap.mitcad's synthetic profiles.
add_test(NAME cli.build_part_swap
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_part_swap.json"
          --open "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_part_swap.mitcad")
