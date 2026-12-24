# SPDX-License-Identifier: MIT
# A simulation study of a component placed twice (mitcad#3896): one screw
# component with a modelled thread placed twice through two plates is two
# study bodies, each named with its placement, and Find Bolts finds two
# bolts, each with the study body's occurrence and its own section; a
# support on the screw's head is noted as applying in both placements; a
# bolt naming no placement, the same placement twice and an occurrence
# that does not place the body are refused in words.
add_test(NAME cli.simulation_placed_twice
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_placed_twice.json")
