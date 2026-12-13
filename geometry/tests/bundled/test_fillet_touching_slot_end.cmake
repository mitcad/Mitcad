# SPDX-License-Identifier: MIT
# A slot whose end touches a rounded corner's band from inside, the band
# split there, and a rounding far from it: the band stays in two pieces
# (mitcad#4363, after mitcad#4111).
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_fillet_touching_slot_end.cpp)
add_test(NAME geometry.fillet_touching_slot_end COMMAND test_geometry_fillet_t_z fillet_touching_slot_end)
set_tests_properties(geometry.fillet_touching_slot_end PROPERTIES TIMEOUT 300)
