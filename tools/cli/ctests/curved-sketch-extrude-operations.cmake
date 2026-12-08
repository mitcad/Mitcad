# SPDX-License-Identifier: MIT
# Extrude of a sketch on a curved face with every operation (mitcad#3593,
# cloud report #1226): a rectangle on a pipe's cylindrical side cut 14 mm
# inward by a negative Distance and by a positive one with Flip, through its
# cut targets and through its Local Bodies; a New Body, a Join and an
# Intersect of it; Symmetric refused in words; a conical sketch cut inward
# the same two ways. Volumes from the wrapped areas, within 1e-5.
add_test(NAME cli.curved_sketch_extrude_operations
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/curved_sketch_extrude_operations.json")
