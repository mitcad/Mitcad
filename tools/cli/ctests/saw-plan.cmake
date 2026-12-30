# SPDX-License-Identifier: MIT
# Convert Solids to Sheet Parts and a saw plan on real geometry: which solids
# are plates, one undo step, and the numbers of sheets worked out by hand.
add_test(NAME cli.saw_plan
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/saw_plan.json")
