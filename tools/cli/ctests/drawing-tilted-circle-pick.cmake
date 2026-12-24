# SPDX-License-Identifier: MIT
# A circle seen tilted through OCCT (mitcad#6148): a hole's rim of radius 20
# mm on paper on an isometric view is picked all the way round the ellipse
# the view draws and marked by it, not along its long axis; a click on it
# makes the hole's diameter.
add_test(NAME cli.drawing_tilted_circle_pick
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/drawing_tilted_circle_pick.json")
