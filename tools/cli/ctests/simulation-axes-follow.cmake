# SPDX-License-Identifier: MIT
# Axes of supports and loads that follow the design, on the real kernel: a
# block turning about its own edge keeps its centrifugal force when it is
# moved, one about a typed line does not and Check says so; a pin whose hole
# has moved off its typed axis.
add_test(NAME cli.simulation_axes_follow
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_axes_follow.json")
