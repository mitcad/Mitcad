# SPDX-License-Identifier: MIT
# The body of geometry.fillet_bar_through_wall_end with its wall's edges
# rounded with 3 (rolled on past the chain's end, port patch 4314), then the
# rising underside's edges with the wall and with that rounding's end rounded
# with 5 (port patch 4353, mitcad#4353): the blend runs on past the end, both
# contacts end on edges away from the end vertex, and the faces at the end
# are found along the blend's cut; one valid solid, the corner removed, the
# volume removed as the geometry kernel's own rounding.
target_sources(test_geometry_fillet_a_e PRIVATE tests/test_fillet_chain_past_rolled_on_end.cpp)
add_test(NAME geometry.fillet_chain_past_rolled_on_end COMMAND test_geometry_fillet_a_e fillet_chain_past_rolled_on_end)
set_tests_properties(geometry.fillet_chain_past_rolled_on_end PROPERTIES TIMEOUT 600)
