# SPDX-License-Identifier: MIT
# Bolt connectors on the real kernel against hand calculations
# (mitcad#sim-mend-joints; tests/simulation_joints.json): a connector's own
# material when none is given, its growth with its joint's heat, and bolts
# picked by their holes' walls.
add_test(NAME cli.simulation_joints
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_joints.json")
