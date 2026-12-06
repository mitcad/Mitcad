# SPDX-License-Identifier: MIT
# Face Bend Edges over part of a sheet's edge and in several parts
# (mitcad#3381), with the real kernel: a tab narrower than the sheet's edge
# joined by a bend over the tab only, with the rules' bend reliefs beside its
# ends; a face wider than the edge, cut back beside the bend by the relief's
# depth; and two tabs along one edge joined in one feature by two bends,
# edited to one tab and back. Each sheet stays valid with the expected volume
# and a valid Flat Pattern of the expected area.
add_test(NAME cli.sheet_face_bend_edges_partial
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_face_bend_edges_partial.json")
