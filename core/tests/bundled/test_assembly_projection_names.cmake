# SPDX-License-Identifier: MIT
# Assembly projections with the real kernel (mitcad#3557): a part edited in
# place projects a plate's top face, its hole's edge and a corner vertex of
# the assembly with Link to Assembly; each record names the holder's face,
# edge or vertex at the same place, not the moved copy's.
target_sources(test_core_bridge PRIVATE tests/test_assembly_projection_names.cpp)
add_test(NAME core.assembly_projection_names COMMAND test_core_bridge assembly_projection_names)
set_tests_properties(core.assembly_projection_names PROPERTIES TIMEOUT 300)
