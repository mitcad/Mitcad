# SPDX-License-Identifier: MIT
# Physical Properties of 250 heavy curved bodies in nested sub-assemblies
# with the real kernel (the review of mitcad#8051): lofted knobs of 200
# spline faces and threaded rods, all different and repeated, moved and
# turned; each integrated once and boxed once for each way it is turned.
# Prints the times of the query and of its parts.
target_sources(test_core_bridge PRIVATE tests/test_physical_properties_heavy.cpp)
add_test(NAME core.physical_properties_heavy COMMAND test_core_bridge physical_properties_heavy)
set_tests_properties(core.physical_properties_heavy PROPERTIES TIMEOUT 600)
