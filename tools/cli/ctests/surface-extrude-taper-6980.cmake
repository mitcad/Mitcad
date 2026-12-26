# SPDX-License-Identifier: MIT
# A taper on a surface extrusion of curves with the real kernel (mitcad#6980,
# GitHub mitcad/Mitcad#1960): the report's own steps first (an open spline
# extruded 20 mm at 3 degrees in one feature), then a line and an arc, two
# sides, a closed curve as its profile, a curve feature's curve along a
# direction, and a fold refused in words.
add_test(NAME cli.surface_extrude_taper_6980
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/surface_extrude_taper_6980.json")
