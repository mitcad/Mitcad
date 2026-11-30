# SPDX-License-Identifier: MIT
# A block's top edge rounded up to where a block joined beside it begins,
# its front set back or its top lower by less than the radius (GitHub #722,
# mitcad#2545), and the other placements: the rounding ends in the plane
# where the other block begins and leaves that block whole, the volume lost
# and the bare wedge beside the rounding's end exact.
target_sources(test_geometry_fillet_a_e PRIVATE tests/test_fillet_end_beside_block.cpp)
add_test(NAME geometry.fillet_end_beside_block COMMAND test_geometry_fillet_a_e fillet_end_beside_block)
set_tests_properties(geometry.fillet_end_beside_block PROPERTIES TIMEOUT 300)
