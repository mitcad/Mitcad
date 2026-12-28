# SPDX-License-Identifier: MIT
# A sweep along one arc whose profile reaches past the arc's axis
# (mitcad#7053): its start and its end each with its own name, and an
# extrusion of each end's face and a chamfer of both ends' edges that name
# them as designs were saved, both as numbered pieces of the start, find
# each its own, as do an axis and a plane, without a warning of a sketch
# change nobody made (mitcad#7258; tests/sweep_ends_past_bend_axis.json).
add_test(NAME cli.sweep_ends_past_bend_axis
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sweep_ends_past_bend_axis.json")
set_tests_properties(cli.sweep_ends_past_bend_axis PROPERTIES TIMEOUT 100)
