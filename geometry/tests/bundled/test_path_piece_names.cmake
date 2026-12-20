# SPDX-License-Identifier: MIT
# A Pipe's and a Sweep's faces and edges are named the same whatever their
# path's pieces are named (mitcad#5487): Save Component as Design's fixed
# curves (fixed1, ...) leave a later feature's picks of them found.
target_sources(test_geometry_loft_shell PRIVATE tests/test_path_piece_names.cpp)
add_test(NAME geometry.path_piece_names COMMAND test_geometry_loft_shell path_piece_names)
