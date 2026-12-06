# SPDX-License-Identifier: MIT
# An unequal chamfer whose measured face is named as another piece of a
# face a step before split: measured on the piece the edge borders
# (mitcad#3385).
target_sources(test_geometry_chamfer PRIVATE tests/test_chamfer_reference_piece.cpp)
add_test(NAME geometry.chamfer_reference_piece COMMAND test_geometry_chamfer chamfer_reference_piece)
