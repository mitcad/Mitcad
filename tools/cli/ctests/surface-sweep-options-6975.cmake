# SPDX-License-Identifier: MIT
# A Surface Sweep of an open spline with a guide rail, a second rail, a guide
# surface, a twist and a taper with the real kernel (mitcad#6975, GitHub
# mitcad/Mitcad#1956): the report's own commands, the width following the
# rail.
add_test(NAME cli.surface_sweep_options_6975
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/surface_sweep_options_6975.json")
