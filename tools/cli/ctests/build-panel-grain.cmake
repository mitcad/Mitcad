# SPDX-License-Identifier: MIT
# A Build panel's own grain for the views (mitcad#2604, step 4): the bodies
# query gives a sheet's body the way its grain runs once build_edit sets it
# (width: x, height: y of its design), none along its longer side, never
# for a joist; undone in one step, refusals in words. On the synthetic
# board and sheet of build_panels.mitcad.
add_test(NAME cli.build_panel_grain
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_panel_grain.json"
          --open "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_panels.mitcad")
