# SPDX-License-Identifier: MIT
# Bend reliefs beside a bend past its Tear slit (mitcad#4484), with the real
# kernel: a Flange with relieve_ends set in beside an At Edge flange's Tear,
# a Fold along an Inside flange's bend start and Face Bend Edges beside one,
# each refused in words where its relief would cut into the neighbour's bend
# and built where it stops short of it; each sheet valid with both bends and
# a valid Flat Pattern (tests/sheet_relief_beside_tear_bend.json).
add_test(NAME cli.sheet_relief_beside_tear_bend
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_relief_beside_tear_bend.json")
set_tests_properties(cli.sheet_relief_beside_tear_bend PROPERTIES TIMEOUT 180)
