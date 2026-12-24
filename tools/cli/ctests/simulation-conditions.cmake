# SPDX-License-Identifier: MIT
# Elastic supports, point masses, liquids and loads on a sketch's area
# (mitcad#6151) on the real kernel, each against its hand calculation: a
# block on a support of a total and of a per area stiffness, a cantilever
# with a mass at its tip (its frequency and its deflection), a tank's wall
# under water to its top and to half its height, a force on a round area of
# a plate that follows its sketch; what is refused, in words.
add_test(NAME cli.simulation_conditions
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_conditions.json")
