# SPDX-License-Identifier: MIT
# A walked piece of a rounding exactly on the torus of the kernel's piece
# beside it goes on that torus through the walked faces' conversion, not
# left to the conversion within 1e-7 (mitcad#4927).
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_rounding_piece_on_its_torus.cpp)
add_test(NAME geometry.rounding_piece_on_its_torus COMMAND test_geometry_fillet_t_z rounding_piece_on_its_torus)
set_tests_properties(geometry.rounding_piece_on_its_torus PROPERTIES TIMEOUT 300)
