# SPDX-License-Identifier: MIT
# A Build panel nested on a sheet, as the cut list names it (mitcad#2604,
# step 5; Nest Parts, mitcad#3362): a sheet on a joist laid out by Nest
# Parts on a 2440 x 1220 stock; its cut list row's `nested` gives the copy's
# nest, sheet and key, and none before. On the synthetic board and sheet of
# build_panels.mitcad, on the geometry kernel (the mock kernel's faces of a
# panel are no planes to Nest Parts).
add_test(NAME cli.build_panel_nest
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_panel_nest.json"
          --open "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_panels.mitcad")
