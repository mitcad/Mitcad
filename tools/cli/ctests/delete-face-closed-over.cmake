# SPDX-License-Identifier: MIT
# Delete Face of a region of a face split out by a sketch's circle
# (mitcad#3795, cloud report #1384): the face around, on the same plane,
# closes over it; the body is the block as before the split (its volume,
# six faces, the region no face of its own, one top face of the whole
# area), and the delete's remark says that the shape is unchanged.
add_test(NAME cli.delete_face_closed_over
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/delete_face_closed_over.json")
