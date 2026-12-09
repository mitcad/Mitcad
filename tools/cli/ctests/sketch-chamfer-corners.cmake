# SPDX-License-Identifier: MIT
# Sketch Chamfer at several corners at once (mitcad#3942, GitHub
# mitcad/Mitcad#1362): a 40 x 30 rectangle chamfered at all four corners in
# one step, the first corner's distance driving the others through
# expressions (extruded, volumes from the areas); the size that does not fit,
# the mixed selection forms and a flip of a corner not chamfered refused with
# nothing changed; Undo and Redo; Distance and Distance at two corner points
# with Flip; Distance and Angle.
add_test(NAME cli.sketch_chamfer_corners
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sketch_chamfer_corners.json")
