# SPDX-License-Identifier: MIT
# A Rectangular Pattern's Boundary on a floor face with rounded corners with
# the real kernel (mitcad#5454, tests/pattern_boundary_rounded_floor_5454.json):
# a grid of pegs over a tray whose upright edges are rounded by 40 makes a
# copy exactly at the places inside the floor face's outline (its lines and
# quarter circles, read from the kernel), none at the corners outside it, and
# a Mirror of that pattern repeats only the copies it made.
add_test(NAME cli.pattern_boundary_rounded_floor_5454
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/pattern_boundary_rounded_floor_5454.json")
