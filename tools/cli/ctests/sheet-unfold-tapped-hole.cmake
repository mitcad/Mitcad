# SPDX-License-Identifier: MIT
# A cosmetic tapped hole in a flange of the contract L on a body developed
# by Unfold and folded again by Refold (mitcad#5764): the threads query lists
# the thread on the hole's wall where the flange lies flat, from the side
# the hole was drilled from, and on the folded hole again after Refold.
add_test(NAME cli.sheet_unfold_tapped_hole
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_unfold_tapped_hole.json")
