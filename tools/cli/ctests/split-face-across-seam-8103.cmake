# SPDX-License-Identifier: MIT
# Split Face along a Silhouette Curve on two cylinders and a cone with the real
# kernel (mitcad#8103, GitHub mitcad/Mitcad#2127): two faces with the seam inside
# one half and with a curve along the seam, as with the plane through the curves
# and with a sketch line; volume, areas, edges, end faces and validity.
add_test(NAME cli.split_face_across_seam_8103
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/split_face_across_seam_8103.json")
