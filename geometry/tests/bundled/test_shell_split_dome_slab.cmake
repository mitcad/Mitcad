# SPDX-License-Identifier: MIT
# A revolved dome cut to a slab, its dome holding the sphere's pole and a
# piece of its seam (mitcad#4498): Shell 3 mm inside with the cut and floor
# removed, and Offset Face of the dome by +1 and -1 with Tangent Chain, at
# their exact volumes.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_split_dome_slab.cpp)
add_test(NAME geometry.shell_split_dome_slab COMMAND test_geometry_loft_shell shell_split_dome_slab)
set_tests_properties(geometry.shell_split_dome_slab PROPERTIES TIMEOUT 600)
