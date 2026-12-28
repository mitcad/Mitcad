# SPDX-License-Identifier: MIT
# Propeller studies (mitcad#6074) on the real kernel: a lofted two-bladed
# propeller read off its bodies (chord and twist by radius, the axis from
# its hub, the direction of rotation), its thrust, torque and shaft power
# standing and in flight against values worked out apart, its results out
# of date with the operating point; its load and its rotation on one blade
# held at the root; and what is refused in words.
add_test(NAME cli.simulation_propeller
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_propeller.json")
