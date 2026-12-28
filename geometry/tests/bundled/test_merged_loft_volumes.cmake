# SPDX-License-Identifier: MIT
# The reported volume and area of a loft with Tangent Edges Merge (one side
# face on a periodic surface joined C1) and of its 2 mm shells against OCCT's
# Gauss-Kronrod integration of a copy split at its C1 lines within 1e-4 and a
# mesh of 5e-3 mm within 5e-3 (mitcad#2309): a circle of radius 50 to a slot.
# It prints what its measures cost.
target_sources(test_geometry_loft_shell PRIVATE tests/test_merged_loft_volumes.cpp)
target_link_libraries(test_geometry_loft_shell PRIVATE mitcad_geometry_analysis TKMesh)
add_test(NAME geometry.merged_loft_volumes.circle_slot_r50 COMMAND test_geometry_loft_shell merged_loft_volumes)
set_tests_properties(geometry.merged_loft_volumes.circle_slot_r50 PROPERTIES TIMEOUT 300)
