# SPDX-License-Identifier: MIT
# Symmetry Check (mitcad#3867): a centered box Symmetric about x = 0 and, about
# its face x = 10, Symmetric, Unique and Asymmetric faces; the plane moved
# within and past the tolerance (exactly at it matching); blind holes of
# radius 2 and 0.02 and a nearly flush bottom; a sphere centered and moved, a
# cylinder about its axis; a split face covered across the split; boxes apart
# from the plane Unique; the same classes after coarse and fine meshes;
# refused tolerances; face centroids; the yes-or-no test (mitcad#6117) against
# the classes, on a mounted bearing of seven bodies and within its limit.
target_sources(test_geometry_base PRIVATE tests/test_symmetry_check.cpp)
add_test(NAME geometry.symmetry_check COMMAND test_geometry_base symmetry_check)
set_tests_properties(geometry.symmetry_check PROPERTIES TIMEOUT 600)
