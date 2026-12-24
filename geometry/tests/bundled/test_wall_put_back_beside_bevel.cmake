# SPDX-License-Identifier: MIT
# A wall put back beside a bevel that ends 0.00009 mm from it, the bevel's
# end vertices with the geometry kernel's tolerance of 1e-4 mm: the wall ends
# on the bevel all along, or leaves a strip as wide at both ends
# (mitcad#6087).
target_sources(test_geometry_chamfer PRIVATE tests/test_wall_put_back_beside_bevel.cpp)
add_test(NAME geometry.wall_put_back_beside_bevel COMMAND test_geometry_chamfer wall_put_back_beside_bevel)
