# SPDX-License-Identifier: MIT
# Roundings of one fillet on one surface meeting along an edge are one
# face: a wall's two top edges rounded with half its thickness (a full
# round) and an edge in two pieces that continue each other; one piece
# alone or two radii join nothing (mitcad#4762).
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_fillet_one_surface_roundings.cpp)
add_test(NAME geometry.fillet_one_surface_roundings COMMAND test_geometry_fillet_o_s fillet_one_surface_roundings)
