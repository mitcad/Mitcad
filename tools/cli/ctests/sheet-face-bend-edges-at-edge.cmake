# SPDX-License-Identifier: MIT
# Face Bend Edges with a partial-width bend that starts right at the sheet's
# edge (mitcad#3570, follow-up of mitcad#3381), with the real kernel: an
# upright face one bend radius out from the edge, so the panel is not cut
# back and only the rules' bend reliefs are cut. A tab inside the edge (a
# relief beside each end) and a tab flush with an end of the edge (one
# relief); each sheet stays valid with the expected volume and a valid Flat
# Pattern of the expected area, also after a recompute.
add_test(NAME cli.sheet_face_bend_edges_at_edge
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_face_bend_edges_at_edge.json")
