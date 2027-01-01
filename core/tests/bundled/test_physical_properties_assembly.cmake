# SPDX-License-Identifier: MIT
# Physical Properties of 250 places of 50 bodies in nested sub-assemblies
# with the real kernel (mitcad#8051): each body integrated once, boxed once
# for each way it is turned, nothing again when asked again, and the totals
# of measuring every place on its own. Prints the times of both ways.
target_sources(test_core_bridge PRIVATE tests/test_physical_properties_assembly.cpp)
add_test(NAME core.physical_properties_assembly COMMAND test_core_bridge physical_properties_assembly)
