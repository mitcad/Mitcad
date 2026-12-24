# SPDX-License-Identifier: MIT
# The case of feedback report #502 end to end (mitcad#5179): a cantilever
# solved, its length changed, its results and report marked out of date
# with the support and the load still on their faces, the same study solved
# again without a file in between, and the new largest displacement the
# longer beam's (beam theory, within 5 %), current again.
add_test(NAME cli.simulation_resolve
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_resolve.json")
