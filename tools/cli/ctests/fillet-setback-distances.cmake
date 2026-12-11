# SPDX-License-Identifier: MIT
# Setback distances per corner (mitcad#3952, GitHub #1364): a box's twelve
# 3 mm roundings with setback corners, one corner listed at its worked-out
# setback (the same body), at a parameter and an expression (recomputed,
# Undo and Redo), refused with nothing changed (0, -1, twice, another field,
# rolling ball corners; and by the geometry, mitcad#4000: too small, an
# edge's two ends, no blend corner there);
# a chamfer's blend corner and a G2 corner listed; saved, then opened again
# with the lists kept (tests/fillet_setback_distances.json and
# tests/fillet_setback_distances_reopened.json).
set(setback_distances "${CMAKE_CURRENT_BINARY_DIR}/fillet-setback-distances.mitcad")
add_test(NAME cli.fillet_setback_distances
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_setback_distances.json"
          --save "${setback_distances}")
set_tests_properties(cli.fillet_setback_distances PROPERTIES TIMEOUT 300
  FIXTURES_SETUP cli_fillet_setback_distances)
add_test(NAME cli.fillet_setback_distances_reopened
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_setback_distances_reopened.json"
          --open "${setback_distances}")
set_tests_properties(cli.fillet_setback_distances_reopened PROPERTIES TIMEOUT 300
  FIXTURES_REQUIRED cli_fillet_setback_distances)
