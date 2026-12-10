# SPDX-License-Identifier: MIT
# A vertex chamfer among a mirror's and patterns' features (mitcad#4022) on
# the 40 x 30 x 20 box of cli.vertex_chamfer: the corner mirrored and
# patterned alone (found at its place, a copy off the box left out with a
# warning), the box patterned with its corner (a new body, found by name),
# Equal Distance and Three Distances, a parameter change and Undo
# (tests/vertex_chamfer_pattern.json).
add_test(NAME cli.vertex_chamfer_pattern
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/vertex_chamfer_pattern.json")
set_tests_properties(cli.vertex_chamfer_pattern PROPERTIES TIMEOUT 300)
