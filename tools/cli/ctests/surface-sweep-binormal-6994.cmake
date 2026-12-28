# SPDX-License-Identifier: MIT
# A Surface Sweep of a level line along a sloped arc with a fixed binormal and
# without one, with the real kernel (mitcad#6994): the binormal reaches it.
add_test(NAME cli.surface_sweep_binormal_6994
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/surface_sweep_binormal_6994.json")
