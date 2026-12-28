# SPDX-License-Identifier: MIT
# A rounding of a thread's crest up to a groove's floor on a body with a
# trait of stored ones, with the port's patch 0803 (mitcad#343).
target_sources(test_geometry_fillet_a_e PRIVATE tests/test_fillet_crest_corners.cpp)
add_test(NAME geometry.fillet_crest_corners COMMAND test_geometry_fillet_a_e fillet_crest_corners)
