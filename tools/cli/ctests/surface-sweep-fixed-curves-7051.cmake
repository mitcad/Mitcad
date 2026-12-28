# SPDX-License-Identifier: MIT
# A Surface Sweep of a fixed line whose first point lies beside the start of
# a bent path, with the real kernel (mitcad#7051): swept from the path's
# start, as the same line of a sketch is.
add_test(NAME cli.surface_sweep_fixed_curves_7051
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/surface_sweep_fixed_curves_7051.json")
