# SPDX-License-Identifier: MIT
# Previews of a Hole on an origin axis in a body with a knurl, kerf cuts, a
# chamfer and a revolved ring (mitcad#8156), with the material each removes:
# the report's diameters and depths, and the hole that meets no material. The
# timing lines say how the removed material was found: a line "share of the
# tool ... (gave 0 of" is a hole whose whole body was compared before and
# after the cut, all the knurl's faces with it.
add_test(NAME cli.hole_axis_dense_preview
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/hole_axis_dense_preview.json")
set_tests_properties(cli.hole_axis_dense_preview PROPERTIES TIMEOUT 120
  ENVIRONMENT "MITCAD_LOG_TIMING=1"
  FAIL_REGULAR_EXPRESSION "share of the tool [0-9.]+ ms [(]gave 0 of")
