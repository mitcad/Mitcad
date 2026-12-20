# SPDX-License-Identifier: MIT
# A full round on a lip round an axis: its two quarter tori, each closed
# round the axis and meeting along the torus's outer equator, joined into
# one half torus (mitcad#5255).
target_sources(test_geometry_booleans PRIVATE tests/test_join_full_round_ring.cpp)
add_test(NAME geometry.join_full_round_ring COMMAND test_geometry_booleans join_full_round_ring)
