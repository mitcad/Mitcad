# SPDX-License-Identifier: MIT
# The dressups' tangent chains beside a face with no normal at an edge's
# end (mitcad#5921, MitCad Cloud report #2276): a dome of revolution cut to
# a wedge, its pole on the axis; at the pole the dome's edges with the two
# sides form one chain from either of them, the axis between the sides
# stays alone, and neither the chain query nor a fillet of the chain fails
# with the normal's error.
target_sources(test_geometry_chamfer PRIVATE tests/test_dressup_chain_undefined_normal.cpp)
add_test(NAME geometry.dressup_chain_undefined_normal COMMAND test_geometry_chamfer dressup_chain_undefined_normal)
set_tests_properties(geometry.dressup_chain_undefined_normal PROPERTIES TIMEOUT 300)
