# SPDX-License-Identifier: MIT
# Chamfer's vertex form (mitcad#3943) on a 40 x 30 x 20 box: Equal Distance
# and Three Distances with parameters and expressions, the triangle's
# corners, area and the volume; two corners in either order; the two ends of
# one edge; a hole beside the corner; edits, Undo and Redo; invalid edits
# refused and corners the geometry refuses leaving the body as it was
# (tests/vertex_chamfer.json).
add_test(NAME cli.vertex_chamfer
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/vertex_chamfer.json")
set_tests_properties(cli.vertex_chamfer PROPERTIES TIMEOUT 300)
